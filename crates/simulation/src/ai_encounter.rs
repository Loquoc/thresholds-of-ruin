//! Encounter bookkeeping and engagement proposals at explicit coordinator stages.
//! Inputs borrow the decision's one snapshot. Only copied Ai/Behavior drafts may
//! change here; actions are proposals, never executed work or persistent caches.
use super::decision_stages::GoldChoiceCache;
use super::group_tactics::SidePlan;
use super::{low_health, Ai, AiChoice, State, TRANSITIONS};
use crate::behavior::{Behavior, BehaviorPolicy};
use crate::observation::DecisionSnapshot;
use crate::{Action, ActorId, Game, TravelStep};
use tor_world::Location;

pub(super) struct EncounterInputs<'a> {
    pub actor: ActorId,
    pub policy: BehaviorPolicy,
    pub has_retained: bool,
    pub snapshot: &'a DecisionSnapshot,
}

/// Facts valid only during this immutable decision. A sensed target permits
/// defense; remembered engagement or an anonymous cue alone never does.
#[derive(Clone, Copy)]
pub(super) struct EncounterFacts {
    pub sensed_target: Option<ActorId>,
    /// The sensed target came nearer since it was last seen.
    pub approaching: bool,
    pub threat: Option<Location>,
    pub alert: Option<Location>,
    pub health: (u64, u64),
}

impl Game {
    /// Candidate routing precedes the retained/voluntary refresh gate exactly as
    /// in the coordinator. Gold retains its decision-local lazy negative cache.
    pub(super) fn refresh_ai_encounter(
        &self,
        inputs: EncounterInputs<'_>,
        ai: &mut Ai,
        behavior: &mut Behavior,
        route: &mut impl FnMut(Location) -> Option<Vec<TravelStep>>,
        gold_choice: &mut GoldChoiceCache,
    ) -> Option<EncounterFacts> {
        let EncounterInputs {
            actor: id,
            policy,
            has_retained,
            snapshot,
        } = inputs;
        let actor = self.actors.get(&id)?;
        let view = &snapshot.view;
        let eligible = |other: &&crate::observation::ActorView| {
            other.id != id
                && self.awareness_allows_target(id, other.id)
                && self.perceived_hostile(id, other.id, other.disclosure)
        };
        let refresh = !has_retained && self.condition_allows_voluntary_input(id);
        // A periodic wanderer acquires the protagonist on sight, independent
        // of its species disposition or its anonymous spawn-time lead.
        let wandering_target = if refresh && policy.memory_ticks > 0 {
            self.wandering_pursuit_target(id)
                .filter(|target| {
                    behavior
                        .engagement
                        .is_none_or(|entry| entry.target != *target)
                })
                .and_then(|target| {
                    view.visible_actors.iter().find(|other| {
                        other.id == target
                            && eligible(other)
                            && self.actor_visible_in_sight(id, target, &snapshot.sight)
                    })
                })
        } else {
            None
        };
        let clock = self.actor_clock(id);
        let threat_targeting = policy.threat_targeting;
        let engaged = behavior.engagement;
        // The engaged foe's score, when it is among the visible candidates.
        let mut engaged_score = None;
        let scored = wandering_target.map(|target| (target, 0)).or_else(|| {
            view.visible_actors
                .iter()
                .filter(eligible)
                .map(|other| {
                    let steps = route(other.location).map(|r| r.len());
                    let score = if threat_targeting {
                        self.threat_score(behavior, clock, view, other, steps)
                    } else {
                        steps.map_or(u64::MAX, |steps| steps as u64)
                    };
                    if engaged.is_some_and(|entry| {
                        entry.target == other.id
                            && other.disclosure.reference() == Some(entry.reference)
                    }) {
                        engaged_score =
                            Some(engaged_score.map_or(score, |known: u64| known.min(score)));
                    }
                    (other, score)
                })
                .min_by_key(|(other, score)| {
                    (
                        // Rooted creatures cannot rank foes by pursuit distance:
                        // every off-cell route is unavailable. Prefer disclosed
                        // contact before the existing route/identity tie-breaks.
                        !has_retained
                            && actor.locomotion().stationary
                            && !self.attack_available_in_scene(id, other.id, &snapshot.sight),
                        *score,
                        other.id,
                    )
                })
        });
        let candidate = scored.map(|(other, _)| other);
        let mut target = behavior.engagement.and_then(|entry| {
            view.visible_actors.iter().find(|other| {
                other.id == entry.target
                    && self.awareness_allows_target(id, other.id)
                    && other.disclosure.reference() == Some(entry.reference)
            })
        });
        // Whether the engaged foe came nearer since it was last seen.
        let approaching = behavior
            .engagement
            .zip(target)
            .is_some_and(|(entry, visible)| {
                let distance = |at| super::group_tactics::chebyshev(view.location, at);
                distance(visible.location)
                    .zip(distance(entry.location))
                    .is_some_and(|(now, before)| now < before)
            });
        // Search also covers idle exploration. Require evidence that the
        // last sighting was visited before continuing a sweep away from it.
        let sweeping = behavior.engagement.is_some_and(|entry| {
            view.location == entry.location
                || (ai.state == State::Search && ai.visits.get(&entry.location).is_some())
        });
        // Retained work resumes frozen operands without refreshing memory.
        if refresh {
            if let (Some(engagement), Some(visible)) = (&mut behavior.engagement, target) {
                engagement.location = visible.location;
                engagement.last_seen = clock;
                // Turn to a clearly more pressing foe, never back and forth
                // between two that score about the same.
                if let (Some((better, score)), Some(current)) = (scored, engaged_score) {
                    if threat_targeting
                        && wandering_target.is_none()
                        && better.id != visible.id
                        && score.saturating_add(super::judgment::SWITCH_MARGIN) <= current
                    {
                        *engagement = crate::behavior::Engagement {
                            target: better.id,
                            reference: better.disclosure.reference().expect("disclosed foe"),
                            location: better.location,
                            last_seen: clock,
                        };
                        target = Some(better);
                    }
                }
            }
            // A greedy species pursues known Gold it can safely collect and
            // acquires a visible hostile only when there is none.
            let acquires = wandering_target.is_some()
                || match policy.disposition {
                    // An awake lair resident can engage until it actually
                    // sleeps again, even after its minimum awake time expires.
                    crate::behavior::Disposition::Passive => actor
                        .natural_rest
                        .is_some_and(|rest| !rest.phase.sleeping()),
                    crate::behavior::Disposition::Mean => true,
                    crate::behavior::Disposition::Greedy => {
                        self.exposed_to_visible_hostile(id, view.location, view)
                            || candidate.is_some_and(|foe| self.near_hoard(id, foe.location))
                            || !gold_choice.has_action_or_choose(|| {
                                self.choose_known_gold(id, view, &ai.profile, route)
                            })
                    }
                };
            // A bystander cannot erase a live lead. Replace it only when
            // the actor would actually acquire the newly disclosed foe.
            let can_switch = sweeping && target.is_none();
            if (behavior.engagement.is_none() || can_switch) && policy.memory_ticks > 0 && acquires
            {
                if let Some(visible) = candidate {
                    target = Some(visible);
                    behavior.engagement = Some(crate::behavior::Engagement {
                        target: visible.id,
                        reference: visible.disclosure.reference().expect("disclosed foe"),
                        location: visible.location,
                        last_seen: self.actor_clock(id),
                    });
                }
            }
        }
        // A control scroll's forced flight comes first, then a fright while
        // it lasts; a spent fright is dropped. Seeing a member of a faction
        // it is wary of near frightens a creature for a short while, unless
        // a fright already drives it.
        let clock = self.actor_clock(id);
        if behavior.fright.is_some() && behavior.fright_at(clock).is_none() {
            behavior.fright = None;
        }
        if behavior.fright.is_none() {
            if let Some(from) = self.wary_source(id, view) {
                behavior.fright = clock
                    .checked_add(super::haunt::WARY_FRIGHT_TICKS)
                    .map(|until| crate::behavior::Fright { until, from });
            }
        }
        let forced_flee = self
            .forced_flee_location(id)
            .or_else(|| behavior.fright_at(clock));
        let alert = actor.awareness.alert_at(self.actor_clock(id));
        let threat = forced_flee
            .or_else(|| {
                behavior.engagement.map(|entry| entry.location).or_else(|| {
                    has_retained
                        .then_some(candidate)
                        .flatten()
                        .map(|other| other.location)
                })
            })
            .or(alert);
        let (hp, max) = self.health(id)?;
        // At full health no threshold below 100 can frighten, so morale is
        // only worked out for a hurt creature that can feel fear.
        let flee_percent = if hp < max && self.feels_fear(id) {
            self.flee_threshold(id, &policy, behavior, view, max, ai.profile.flee_percent)
        } else {
            ai.profile.flee_percent
        };
        let frightened = forced_flee.is_some()
            || (self.scenario_capabilities().low_health_flight
                && low_health(hp, max, flee_percent));
        ai.state = TRANSITIONS
            .iter()
            .find(|(low, known, _)| *low == frightened && *known == threat.is_some())
            .unwrap()
            .2;
        if ai.state == State::Attack && target.is_none() && sweeping {
            ai.state = State::Search;
        }
        Some(EncounterFacts {
            sensed_target: target.map(|target| target.id),
            approaching,
            threat,
            alert,
            health: (hp, max),
        })
    }

    /// After care, erratic movement, escape and frozen-prefix fallback: defense,
    /// tactical attack/reposition, then remembered pursuit. Temporary occupancy
    /// leaves the exact lead intact. Lost mobile targets warrant a local search.
    pub(super) fn choose_ai_engagement(
        &self,
        id: ActorId,
        ai: &mut Ai,
        behavior: &mut Behavior,
        snapshot: &DecisionSnapshot,
        mut search: Option<&mut crate::travel::RouteSearch<'_>>,
        facts: &EncounterFacts,
    ) -> Option<AiChoice> {
        let EncounterFacts {
            sensed_target,
            approaching,
            ..
        } = *facts;
        let view = &snapshot.view;
        // Only a presently sensed threat warrants proactive self-defense.
        // Healing, an admissible escape and paid strike prefixes retain priority.
        if let Some(threat) = sensed_target {
            if let Some(plan) = self.choose_ai_defense(id, threat, &snapshot.sight, view) {
                return Some(AiChoice::Frozen(plan));
            }
        }
        if let Some(crate::behavior::Engagement {
            target,
            location: at,
            ..
        }) = behavior.engagement
        {
            if ai.state == State::Search && sensed_target.is_none() {
                return Some(self.lost_target_choice(id, ai, view, at, search.as_deref()));
            }
            // Remembered positions support pursuit, but only a currently
            // disclosed target can prompt a paid technique.
            if ai.state != State::Flee && sensed_target == Some(target) {
                // Keep away from a target closing in, by style or because it
                // has proved dangerous.
                let keep = approaching
                    && self.actors[&id].behavior_policy().is_some_and(|policy| {
                        policy.ranged_style == crate::behavior::RangedStyle::KeepDistance
                            || self.health(id).is_some_and(|(_, maximum)| {
                                Self::engaged_foe_dangerous(
                                    &policy,
                                    behavior,
                                    self.actor_clock(id),
                                    maximum,
                                )
                            })
                    });
                let lookahead = self.actors[&id]
                    .behavior_policy()
                    .is_some_and(|policy| policy.lookahead);
                if let Some((direction, kept)) = self.ai_ranged_reposition(
                    id,
                    target,
                    &snapshot.sight,
                    &snapshot.scene,
                    view,
                    keep,
                ) {
                    // A step out of melee only for a ranged attack that pays
                    // for the step; kiting a closing foe is the style's call.
                    if lookahead && !kept {
                        if let Some(AiChoice::Frozen(plan)) = self.lookahead_melee_instead(
                            id,
                            target,
                            direction,
                            &snapshot.sight,
                            view,
                        ) {
                            return Some(AiChoice::TacticFrozen(
                                plan,
                                crate::diagnostics::Tactic::MeleeHold,
                            ));
                        }
                    }
                    return Some(if kept {
                        AiChoice::Tactic(
                            Action::Move(direction),
                            crate::diagnostics::Tactic::KeepDistance,
                        )
                    } else {
                        AiChoice::Request(Action::Move(direction))
                    });
                }
                if let Some(ability) = self.choose_ai_ability(
                    id,
                    target,
                    &snapshot.sight,
                    view,
                    super::AttackSelectionMode::Engage,
                ) {
                    if lookahead && !keep {
                        if let Some(step) = self.lookahead_close_in(
                            id,
                            ai,
                            target,
                            &ability,
                            view,
                            search.as_deref_mut(),
                        ) {
                            return Some(step);
                        }
                    }
                    return Some(ability);
                }
                if let Some(direction) =
                    self.ai_line_clearing_step(id, target, &snapshot.sight, view)
                {
                    return Some(AiChoice::Tactic(
                        Action::Move(direction),
                        crate::diagnostics::Tactic::LineSidestep,
                    ));
                }
            }
            if ai.state == State::Flee && sensed_target == Some(target) {
                if let Some(ability) = self.choose_ai_ability(
                    id,
                    target,
                    &snapshot.sight,
                    view,
                    super::AttackSelectionMode::CorneredBasic,
                ) {
                    return Some(ability);
                }
            }
            if ai.state != State::Flee && sensed_target == Some(target) {
                if self.uses_ground(id) {
                    if let Some(choice) = self.hold_chokepoint(id, target, view) {
                        return Some(choice);
                    }
                }
                let choice = match self.side_plan(id, target, view) {
                    Some(SidePlan::Take(side)) => {
                        self.approach_side(id, ai, view, side, search.as_deref_mut())
                    }
                    Some(SidePlan::HoldBack) => self.hold_back(id, target, view),
                    None => None,
                };
                if choice.is_some() {
                    return choice;
                }
            }
            if ai.state != State::Flee {
                // A disclosed bystander at the destination cannot be routed around.
                // The currently perceived target itself is not such a bystander.
                let goal_blocked = view.visible_actors.iter().any(|row| {
                    row.id != id
                        && row.id != target
                        && row.location == at
                        && row.disclosure == crate::perception::ActorDisclosure::Creature
                });
                if goal_blocked {
                    return Some(AiChoice::Blocked);
                }
                if let Some(step) = search
                    .as_mut()
                    .and_then(|map| map.route(at).ok())
                    .and_then(|r| r.first().copied())
                {
                    if self.actor_translation(id, step.direction).is_some() {
                        ai.note_visit(view.location);
                        return Some(AiChoice::Request(Action::Move(step.direction)));
                    }
                    if self.step_refusal(id, step.direction) == crate::GameError::Occupied {
                        let mut occupied = crate::ai_approach::disclosed_bodies(id, view);
                        // Failed admission is the only current-state witness to an
                        // undisclosed occupant. Do not inspect occupancy further ahead.
                        occupied.insert(step.destination);
                        let next = self.pursuit_detour(id, at, &occupied);
                        return Some(next.map_or(AiChoice::Blocked, |direction| {
                            AiChoice::Request(Action::Move(direction))
                        }));
                    }
                }
                ai.state = State::Search;
                if sensed_target.is_none() && !self.actors[&id].locomotion().stationary {
                    return Some(self.lost_target_choice(id, ai, view, at, search.as_deref()));
                }
                behavior.engagement = None;
            }
        }
        None
    }
}
