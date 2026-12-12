//! Hold one ordered message slot per disclosed shot, not one per combat fact.
use super::Messages;
use tor_client_common::{
    compositor::{Flight, FlightSource, Timeline},
    narration::{Line, Topic},
    ClientState,
};
use tor_protocol::{
    AbilityOutcome, Action, ActorTarget, CombatEventView, DisclosedActorName, EffectDelivery,
    Event, Observation, OutcomeUnderfoot,
};

const MAX_PENDING_SHOTS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Message {
    Text(String, usize),
    Shot(Box<Shot>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shot {
    frame: u64,
    source: FlightSource,
    subject: String,
    own: bool,
    verb: Verb,
    object: String,
    target: Option<(String, AbilityOutcome)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verb {
    Fire,
    Throw,
}

impl Verb {
    fn of(ability: &str) -> Option<Self> {
        match ability {
            "rogue.launch" => Some(Self::Fire),
            "rogue.throw" => Some(Self::Throw),
            _ => None,
        }
    }

    fn word(self, own: bool) -> &'static str {
        match (self, own) {
            (Self::Fire, true) => "fire",
            (Self::Fire, false) => "fires",
            (Self::Throw, true) => "throw",
            (Self::Throw, false) => "throws",
        }
    }
}

impl Shot {
    fn sentence(&self) -> String {
        let mut sentence = format!(
            "{} {} {}",
            self.subject,
            self.verb.word(self.own),
            crate::item_phrase(&self.object, 1)
        );
        if let Some((target, outcome)) = &self.target {
            sentence.push_str(" at ");
            sentence.push_str(target);
            sentence.push_str(match (outcome, self.own) {
                (AbilityOutcome::Applied, true) => " and hit",
                (AbilityOutcome::Applied, false) => " and hits",
                (AbilityOutcome::Miss, true) => ", but miss",
                (AbilityOutcome::Miss, false) => ", but misses",
                (AbilityOutcome::Unaffected, _) => ", but it has no effect",
            });
        }
        sentence.push('.');
        sentence
    }
}

pub(super) struct ProjectileContext<'a> {
    flights: std::slice::Iter<'a, Flight>,
    view: &'a Observation,
    names: &'a [DisclosedActorName],
    tick: u64,
}

impl ProjectileContext<'_> {
    fn name(&self, actor: ActorTarget) -> Option<String> {
        // Prefer the disclosed names at the boundary. Do not fill a hidden
        // target from a later picture or an identity dictionary.
        let name = self.names.iter().find(|name| name.actor == actor)?;
        let name: String = name.name.chars().filter(|c| !c.is_control()).collect();
        (!name.trim().is_empty()).then_some(name)
    }

    pub(super) fn compose(&mut self, messages: &mut Messages, line: &Line) -> bool {
        match &line.topic {
            Topic::Own(Event::AbilityStarted { ability, .. }) => Verb::of(&ability.id).is_some(),
            Topic::Own(Event::ItemStarted {
                action: Action::UseAbility { id, .. },
            }) => Verb::of(id).is_some(),
            Topic::Combat(CombatEventView::Effect {
                delivery,
                caster,
                ability,
                tick,
                ..
            }) => {
                // Shared narration omits some ray lines. Only the ordered
                // projectile subset is consumed here, not those ray slots.
                if *delivery != EffectDelivery::Projectile {
                    return false;
                }
                let Some(flight) = self
                    .flights
                    .find(|flight| flight.delivery == EffectDelivery::Projectile)
                else {
                    return false;
                };
                if flight.caster != *caster || flight.ability != *ability || flight.tick != *tick {
                    return false;
                }
                let Some(source) = flight.source() else {
                    return false;
                };
                let Some(verb) = Verb::of(&source.ability) else {
                    return false;
                };
                let Some(object) = flight.presentation.object.as_ref() else {
                    return false;
                };
                let own = source.caster == self.view.self_target;
                let subject = if own {
                    "You".into()
                } else if let Some(name) = self.name(source.caster) {
                    format!("The {name}")
                } else {
                    return false;
                };
                messages.defer_shot(Shot {
                    frame: flight.frame,
                    source,
                    subject,
                    own,
                    verb,
                    object: tor_client_common::items::object_name(object).to_owned(),
                    target: None,
                });
                true
            }
            Topic::Combat(CombatEventView::Ability {
                caster,
                target: Some(target),
                ability,
                outcome,
                ..
            }) if Verb::of(&ability.id).is_some() => {
                let target = if *target == self.view.self_target {
                    "you".to_owned()
                } else {
                    let Some(name) = self.name(*target) else {
                        return false;
                    };
                    format!("the {name}")
                };
                let shot = messages.turn.iter_mut().rev().find_map(|row| match row {
                    Message::Shot(shot) if shot.source.matches(*caster, ability, self.tick) => {
                        Some(shot)
                    }
                    _ => None,
                });
                let Some(shot) = shot.filter(|shot| shot.target.is_none()) else {
                    return false;
                };
                shot.target = Some((target, *outcome));
                true
            }
            _ => false,
        }
    }
}

pub(crate) fn is_projectile_ability(id: &str) -> bool {
    Verb::of(id).is_some()
}

impl Messages {
    pub(crate) fn absorb_playback(
        &mut self,
        state: &ClientState,
        timeline: Option<&Timeline>,
        names: &[DisclosedActorName],
        underfoot: Option<&OutcomeUnderfoot>,
    ) {
        let flights = timeline.map(Timeline::flights).unwrap_or_default();
        let tick = state.cursor().tick;
        let context = ProjectileContext {
            flights: flights.iter(),
            view: &state.state().observation,
            names,
            tick,
        };
        self.absorb_outcome_inner(
            state.narration_lines(),
            tick,
            state.outcome_status(),
            underfoot,
            Some(context),
        );
    }

    fn defer_shot(&mut self, shot: Shot) {
        // The underlying playback is itself bounded. If an extreme burst
        // exceeds this separate prose bound, retain wording without waiting.
        if self.pending_shots == MAX_PENDING_SHOTS {
            self.release_projectiles(u64::MAX, true, |_| false);
        }
        self.pending_shots += 1;
        self.turn.push(Message::Shot(Box::new(shot)));
    }

    /// Reveal only results that have reached their playback boundary. A shot
    /// with no result can accept a later same-tick outcome until the observation
    /// has settled or the ordered clock advances. Fast-forward uses this same
    /// queue, not a second copy of the narration.
    pub(crate) fn release_projectiles(
        &mut self,
        tick: u64,
        observation_current: bool,
        active: impl Fn(u64) -> bool,
    ) -> bool {
        if self.pending_shots == 0 {
            return false;
        }
        let mut changed = false;
        for message in &mut self.turn {
            let Message::Shot(shot) = message else {
                continue;
            };
            if active(shot.frame)
                || (shot.target.is_none()
                    && (tick < shot.source.outcome_tick
                        || (tick == shot.source.outcome_tick && !observation_current)))
            {
                continue;
            }
            *message = Message::Text(shot.sentence(), 1);
            self.pending_shots -= 1;
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_client_common::{narration::outcome_lines, test_support};
    use tor_protocol::*;

    fn actor(n: u8) -> ActorTarget {
        ActorTarget::from_digest([n; 32])
    }

    fn named(actor: ActorTarget, name: &str) -> DisclosedActorName {
        DisclosedActorName {
            actor,
            name: name.into(),
            asset: None,
            current_disclosed_appearance: None,
        }
    }

    fn flight(caster: Option<ActorTarget>, ability: &str) -> CombatEventView {
        CombatEventView::Effect {
            caster,
            ability: caster.map(|_| test_support::content(ability)),
            tick: 43,
            timing: EffectTiming::Instant,
            presentation: EffectPresentation {
                object: Some(ObjectPresentation {
                    name: if ability == "rogue.throw" {
                        "dagger"
                    } else {
                        "arrow"
                    }
                    .into(),
                    asset: None,
                    kind: ObjectPresentationKind::Item {
                        class: ItemClass::Weapon,
                    },
                }),
                ..EffectPresentation::neutral(EffectAppearance::Missile)
            },
            anchors: vec![],
            delivery: EffectDelivery::Projectile,
            cue: EffectCue::Physical,
            segments: vec![vec![Position { x: 1, y: 0, z: 0 }]],
        }
    }

    fn result(
        caster: ActorTarget,
        target: ActorTarget,
        ability: &str,
        outcome: AbilityOutcome,
    ) -> CombatEventView {
        CombatEventView::Ability {
            caster: Some(caster),
            target: Some(target),
            ability: test_support::content(ability),
            outcome,
            strike: None,
            prose: None,
        }
    }

    fn combat(event: CombatEventView) -> OutcomeFact {
        OutcomeFact::Combat {
            event,
            basic_attack: false,
        }
    }

    fn absorb(messages: &mut Messages, sequence: u64, facts: Vec<OutcomeFact>) {
        let mut view = test_support::observation();
        view.self_target = actor(1);
        let outcomes = OutcomeFacts {
            self_target: view.self_target,
            facts,
            actor_names: vec![named(actor(2), "kestrel"), named(actor(3), "goblin")],
            status: None,
        };
        let lines = outcome_lines(&outcomes);
        let names = outcomes.actor_names.clone();
        let mut timeline = Timeline::default();
        timeline.push(&StreamUpdate {
            context: StreamContext {
                stream: StreamId("test-projectiles".into()),
                epoch: 0,
            },
            actor: view.actor,
            branch: BranchId("test-projectiles".into()),
            cursor: StreamCursor { sequence, tick: 70 },
            body: UpdateBody::Outcome {
                facts: outcomes,
                event: None,
                visual_changed: false,
            },
        });
        messages.absorb_outcome_inner(
            &lines,
            70,
            None,
            None,
            Some(ProjectileContext {
                flights: timeline.flights().iter(),
                view: &view,
                names: &names,
                tick: 70,
            }),
        );
    }

    #[test]
    fn separate_actor_shots_keep_their_order_across_split_outcomes_and_fast_forward() {
        let mut m = Messages::default();
        absorb(
            &mut m,
            1,
            vec![combat(flight(Some(actor(1)), "rogue.launch"))],
        );
        m.push("You feel dizzy.");
        absorb(
            &mut m,
            2,
            vec![
                combat(flight(Some(actor(3)), "rogue.throw")),
                combat(result(
                    actor(3),
                    actor(1),
                    "rogue.throw",
                    AbilityOutcome::Applied,
                )),
            ],
        );
        // A pacing clock tick or animation finishing is not enough to
        // invent an empty shot while the same-tick outcome is still open.
        assert!(!m.release_projectiles(70, false, |f| f == 2));
        absorb(
            &mut m,
            3,
            vec![combat(result(
                actor(1),
                actor(2),
                "rogue.launch",
                AbilityOutcome::Miss,
            ))],
        );
        assert!(m.release_projectiles(70, false, |f| f == 2));
        assert_eq!(
            m.text(),
            "You fire an arrow at the kestrel, but miss.  You feel dizzy."
        );
        assert!(m.release_projectiles(70, false, |_| false));
        let expected = "You fire an arrow at the kestrel, but miss.  You feel dizzy.  The goblin throws a dagger at you and hits.";
        assert_eq!(m.text(), expected);
        assert!(!m.release_projectiles(70, true, |_| false));
        m.begin_turn();
        assert_eq!(m.log().collect::<Vec<_>>(), [expected]);
    }

    #[test]
    fn concealed_source_remains_an_independent_flight_and_unrelated_preparation_reports() {
        let mut m = Messages::default();
        absorb(
            &mut m,
            1,
            vec![
                OutcomeFact::OwnAction {
                    event: Event::AbilityStarted {
                        ability: test_support::content("rogue.launch"),
                        target: actor(2),
                    },
                    name: None,
                    basic_attack: false,
                    underfoot: None,
                },
                combat(CombatEventView::Interrupted { actor: actor(1) }),
                combat(flight(None, "rogue.launch")),
            ],
        );
        let before = m.text();
        assert!(!before.contains("You begin preparing"));
        assert!(before.contains("interrupt"), "{before}");
        assert!(before.contains("An arrow briefly appears."), "{before}");
        assert!(!before.contains("kestrel"), "{before}");
        assert!(!m.release_projectiles(70, true, |_| false));
    }
}
