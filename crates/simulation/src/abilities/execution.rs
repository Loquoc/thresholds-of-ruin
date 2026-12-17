use super::*;
use crate::combat::{contact::MeleeContact, AttackReach, StrikeUnavailableReason};
use crate::{ActorId, Game, GameError};

/// Live execution witnesses, separate from the immutable paid plan operands.
struct BatchExecutionFacts<'a> {
    contact: Option<&'a crate::combat::contact::MeleeContact>,
    hold_damage: Option<super::HoldDamageExecution>,
    disclosure_origin: &'a mut Option<crate::event_history::EventOrigin>,
}

/// One immutable validation scope owns at most one projected owner creature.
/// Construction is lazy: invalid payment/progress or weapon checks retain their
/// original short-circuit behavior. This value never survives a game mutation.
struct PreparationOwner<'a> {
    game: &'a Game,
    actor: crate::ActorId,
    creature: std::cell::OnceCell<Option<std::borrow::Cow<'a, crate::creatures::CreatureState>>>,
}

impl<'a> PreparationOwner<'a> {
    fn new(game: &'a Game, actor: crate::ActorId) -> Self {
        Self {
            game,
            actor,
            creature: std::cell::OnceCell::new(),
        }
    }

    fn creature(&self) -> Option<&crate::creatures::CreatureState> {
        crate::diagnostics::preparation_owner_projection_request();
        self.creature
            .get_or_init(|| {
                let _span = crate::diagnostics::spans::span("preparation_owner_projection");
                let creature = self.game.creature(self.actor);
                crate::diagnostics::preparation_owner_projection(matches!(
                    creature,
                    Some(std::borrow::Cow::Owned(_))
                ));
                creature
            })
            .as_deref()
    }
}

/// Authoritative reason from the existing preparation validation pass.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PreparationAvailability {
    Available,
    Unavailable,
    TargetUnavailable {
        aim: AbilityAim,
        requirement: TargetRequirement,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TargetRequirement {
    MeleeReach,
    MutualSight,
}

impl Game {
    /// Capture a proven unmet target requirement, but only in the reference
    /// domain the actor selected. The same rule covers losing reach before
    /// execution and interruption after a preparation has started.
    pub(crate) fn disclosed_target_interruption(
        &self,
        actor: ActorId,
        aim: crate::abilities::AbilityAim,
        requirement: crate::abilities::TargetRequirement,
    ) -> Option<crate::scripting::ActionInterruptionReason> {
        use crate::abilities::{AbilityAim, TargetRequirement};
        use crate::scripting::ActionInterruptionReason;

        let target = aim.target(actor);
        if target == actor || self.is_ai(actor) {
            return None;
        }
        let reference = self.actor_disclosure(actor, target).ok()?.reference();
        if reference != Some(aim.reference()) {
            return None;
        }
        Some(match requirement {
            TargetRequirement::MeleeReach => {
                let target_name = if matches!(aim, AbilityAim::ActorTarget { .. }) {
                    let observer = self.actors.get(&actor)?;
                    let subject = self.actors.get(&target)?;
                    if crate::hallucination_clock::hallucination_instance(observer).is_some() {
                        None
                    } else {
                        let name = crate::observation::projected_actor_name(observer, subject);
                        (!name.trim().is_empty()
                            && name.len() <= crate::CreatureIdentity::MAX_NAME_BYTES
                            && !name.chars().any(char::is_control))
                        .then(|| name.to_owned())
                    }
                } else {
                    None
                };
                ActionInterruptionReason::MeleeOutOfReach { target_name }
            }
            TargetRequirement::MutualSight => ActionInterruptionReason::MutualSightUnavailable,
        })
    }

    /// Consume exactly the available outgoing sources captured by a performed
    /// resistance check, never recompute selection after primary publication.
    pub(super) fn consume_resistance_tokens(
        &mut self,
        tokens: &[crate::conditions::TokenReservation],
    ) -> Result<(), GameError> {
        let mut holders = std::collections::BTreeMap::<crate::ActorId, Vec<_>>::new();
        for token in tokens {
            holders.entry(token.holder).or_default().push(token.clone());
        }
        for (holder, selected) in holders {
            let mut outcome = self.actor_outcome(holder)?;
            let combat = outcome
                .state
                .combat
                .as_mut()
                .ok_or(GameError::UnknownActor)?;
            combat.reserve_tokens(&selected, holder)?;
            combat.consume_tokens(&selected, holder);
            self.apply_outcome(outcome)?;
        }
        Ok(())
    }
    pub(crate) fn plan_actor_available(&self, plan: &Plan) -> bool {
        self.plan_actor_available_with_owner(plan, &PreparationOwner::new(self, plan.actor()))
    }
    fn plan_actor_available_with_owner(&self, plan: &Plan, owner: &PreparationOwner<'_>) -> bool {
        (match plan {
            Plan::Projectile(plan) => plan.source.available(self, plan.actor),
            Plan::Equip {
                actor,
                item,
                slot,
                allocation,
                ..
            } => self.frozen_equip_available(*actor, *item, *slot, allocation),
            _ => true,
        }) && plan
            .as_ability()
            .is_none_or(|ability| self.frozen_weapon_available(ability.actor, &ability.weapon))
            && self
                .actors
                .get(&plan.actor())
                .is_some_and(|actor| actor.alive())
            && owner.creature().map_or_else(
                || {
                    matches!(
                        plan,
                        Plan::Equip { .. }
                            | Plan::Unequip { .. }
                            | Plan::Ignite { .. }
                            | Plan::Extinguish { .. }
                    ) || matches!(plan, Plan::Drink { effects, .. } if effects.is_empty())
                },
                |creature| {
                    !creature.health().dead()
                        && match plan {
                            Plan::Respec(plan) => plan.basis.build_epoch == creature.build_epoch(),
                            _ => true,
                        }
                        && plan
                            .ability_id()
                            .is_none_or(|ability| creature.derived().abilities.contains(ability))
                },
            )
    }
    pub(crate) fn preparation_still_available(
        &self,
        preparation: &crate::combat::Preparation,
        sight: Option<&[tor_world::SightCell]>,
    ) -> bool {
        self.preparation_availability(preparation, sight) == PreparationAvailability::Available
    }

    /// A paid prefix owns its frozen tail even if its old target has left reach.
    /// Funding is progress-aware: the first strike settles the only cost hold.
    pub(crate) fn preparation_availability(
        &self,
        preparation: &crate::combat::Preparation,
        sight: Option<&[tor_world::SightCell]>,
    ) -> PreparationAvailability {
        use PreparationAvailability::{Available, TargetUnavailable, Unavailable};
        let plan = &preparation.plan;
        let owner = PreparationOwner::new(self, plan.actor());
        let paid_prefix = preparation.has_prefix();
        if !preparation.progress_valid()
            || !self.preparation_items_valid_after_shape(preparation, false)
            || (!paid_prefix
                && !plan.cost().is_none_or(|cost| {
                    preparation.hold.is_some_and(|hold| {
                        owner
                            .creature()
                            .is_some_and(|creature| creature.validate_cost(hold, cost).is_ok())
                    })
                }))
            || !self.plan_actor_available_with_owner(plan, &owner)
        {
            return Unavailable;
        }
        if paid_prefix {
            return Available;
        }
        let available = match plan {
            Plan::Escape(plan) => self.escape_plan_available(plan),
            Plan::Respec(plan) => self.respec_environment_safe(plan.basis.actor),
            Plan::Ray(_) | Plan::Projectile(_) => true,
            Plan::Ability(ability) => {
                let in_reach = self.target_in_reach_snapshot(
                    ability.actor,
                    ability.target,
                    &ability.reach,
                    sight,
                );
                if !in_reach && ability.actor != ability.target {
                    let requirement = match ability.reach {
                        crate::rules::Reach::Melee
                            if !self.actor_frozen(ability.target)
                                && self
                                    .actors
                                    .get(&ability.target)
                                    .and_then(|state| state.combat.as_ref())
                                    .is_some_and(|target| target.hp() != 0) =>
                        {
                            Some(TargetRequirement::MeleeReach)
                        }
                        crate::rules::Reach::MutualSight { .. }
                            if self.reach_participants_available(ability.actor, ability.target) =>
                        {
                            Some(TargetRequirement::MutualSight)
                        }
                        _ => None,
                    };
                    if let Some(requirement) = requirement {
                        return TargetUnavailable {
                            aim: ability.invocation.aim,
                            requirement,
                        };
                    }
                }
                in_reach
            }
            Plan::Equip { .. }
            | Plan::Unequip { .. }
            | Plan::Ignite { .. }
            | Plan::Extinguish { .. }
            | Plan::Read { .. }
            | Plan::Zap { .. }
            | Plan::Drink { .. }
            | Plan::Eat { .. } => {
                self.item_work_available(plan.actor(), &plan.work())
                    && (plan.on_success().is_empty()
                        || self.target_in_reach_snapshot(
                            plan.actor(),
                            plan.actor(),
                            &crate::rules::Reach::SelfOnly,
                            sight,
                        ))
            }
        };
        if available {
            Available
        } else {
            Unavailable
        }
    }
    #[cfg(test)]
    fn cold_plan_actor_available(&self, plan: &Plan) -> bool {
        (match plan {
            Plan::Projectile(plan) => plan.source.available(self, plan.actor),
            Plan::Equip {
                actor,
                item,
                slot,
                allocation,
                ..
            } => self.frozen_equip_available(*actor, *item, *slot, allocation),
            _ => true,
        }) && plan
            .as_ability()
            .is_none_or(|ability| self.frozen_weapon_available(ability.actor, &ability.weapon))
            && self
                .actors
                .get(&plan.actor())
                .is_some_and(|actor| actor.alive())
            && self.creature(plan.actor()).map_or_else(
                || {
                    matches!(
                        plan,
                        Plan::Equip { .. }
                            | Plan::Unequip { .. }
                            | Plan::Ignite { .. }
                            | Plan::Extinguish { .. }
                    ) || matches!(plan, Plan::Drink { effects, .. } if effects.is_empty())
                },
                |creature| {
                    !creature.health().dead()
                        && match plan {
                            Plan::Respec(plan) => plan.basis.build_epoch == creature.build_epoch(),
                            _ => true,
                        }
                        && plan
                            .ability_id()
                            .is_none_or(|ability| creature.derived().abilities.contains(ability))
                },
            )
    }
    #[cfg(test)]
    fn cold_plan_available(&self, plan: &Plan, sight: Option<&[tor_world::SightCell]>) -> bool {
        self.cold_plan_actor_available(plan)
            && match plan {
                Plan::Escape(plan) => self.escape_plan_available(plan),
                Plan::Respec(plan) => self.respec_environment_safe(plan.basis.actor),
                Plan::Ray(_) | Plan::Projectile(_) => true,
                Plan::Ability(ability) => self.target_in_reach_snapshot(
                    ability.actor,
                    ability.target,
                    &ability.reach,
                    sight,
                ),
                Plan::Equip { .. }
                | Plan::Unequip { .. }
                | Plan::Ignite { .. }
                | Plan::Extinguish { .. }
                | Plan::Read { .. }
                | Plan::Zap { .. }
                | Plan::Drink { .. }
                | Plan::Eat { .. } => {
                    self.item_work_available(plan.actor(), &plan.work())
                        && (plan.on_success().is_empty()
                            || self.target_in_reach_snapshot(
                                plan.actor(),
                                plan.actor(),
                                &crate::rules::Reach::SelfOnly,
                                sight,
                            ))
                }
            }
    }
    /// A paid prefix owns its frozen tail even if its old target has left reach.
    /// Funding is progress-aware: the first strike settles the only cost hold.
    #[cfg(test)]
    fn cold_preparation_still_available(
        &self,
        preparation: &crate::combat::Preparation,
        sight: Option<&[tor_world::SightCell]>,
    ) -> bool {
        preparation.progress_valid()
            && self.preparation_items_valid(preparation, false)
            && (preparation.has_prefix()
                || preparation.plan.cost().is_none_or(|cost| {
                    preparation.hold.is_some_and(|owner| {
                        self.creature(preparation.plan.actor())
                            .is_some_and(|creature| creature.validate_cost(owner, cost).is_ok())
                    })
                }))
            && if preparation.has_prefix() {
                self.cold_plan_actor_available(&preparation.plan)
            } else {
                self.cold_plan_available(&preparation.plan, sight)
            }
    }
    /// Resolve one due strike and its ordered riders with one residual damage budget.
    /// The caller has already advanced progress, so self-effects see the new cursor.
    pub(crate) fn resolve_strike(
        &mut self,
        ability: &AbilityPlan,
        index: usize,
        intention: Option<crate::IntentionId>,
        progress: &mut crate::combat::PreparationProgress,
    ) -> Result<Outcome, GameError> {
        let strike = ability
            .strikes
            .get(index)
            .ok_or(GameError::Rule(RuleError::InvalidPlan))?;
        let effective = self.effective_cancelled_strike(ability, strike)?;
        let strike = effective.strike.as_ref();
        crate::diagnostics::strike_resolution();
        let needs_contact = strike
            .on_success
            .iter()
            .chain(&strike.on_failure)
            .chain(strike.riders.iter().flat_map(|rider| &rider.effects))
            .any(|effect| matches!(effect, PlannedEffect::PushTargetOneCell { .. }));
        // Each primary owns one actual hit witness. Ordered riders borrow that
        // witness; later primaries select a new live one. This is not a plan operand.
        let contact = needs_contact.then(|| {
            if self.actor_frozen(ability.actor) || self.actor_frozen(ability.target) {
                return crate::combat::contact::MeleeContact::Unreachable;
            }
            self.scene(ability.actor)
                .ok()
                .map_or(crate::combat::contact::MeleeContact::Unreachable, |scene| {
                    self.melee_contact_in_scene(ability.actor, ability.target, &scene)
                })
        });
        let reach = contact.as_ref().map_or_else(
            || {
                if matches!(ability.reach, crate::rules::Reach::Melee) {
                    if self.reach_participants_available(ability.actor, ability.target) {
                        self.attack_reach(ability.actor, ability.target)
                    } else {
                        AttackReach::Unavailable
                    }
                } else if self.target_in_reach_snapshot(
                    ability.actor,
                    ability.target,
                    &ability.reach,
                    None,
                ) {
                    AttackReach::Reachable
                } else {
                    AttackReach::Unavailable
                }
            },
            MeleeContact::reach,
        );
        if reach != AttackReach::Reachable {
            let outcome = Outcome {
                resistance: None,
                actor: ability.actor,
                target: ability.target,
                ability: Some(ability.ability.clone()),
                intention,
                result: OutcomeStatus::Miss,
                check: None,
                participation: super::AttemptedParticipation::blocked(
                    None,
                    super::UnselectedReason::UnavailableTarget,
                ),
                target_rider_participated: false,
                effects: vec![],
            };
            // The unavailable/dead/detached target has no application or check.
            // The committed offensive source still emits its ordinary cue.
            let mut origin = self.capture_event_origin(outcome.actor, outcome.target);
            if matches!(
                ability.invocation.aim,
                super::AbilityAim::ContactTarget { .. }
            ) {
                origin.cap_contact_target();
            }
            let awareness =
                self.capture_unavailable_attack_awareness(outcome.actor, outcome.target)?;
            let reason = (reach == AttackReach::NoDisclosedEndpoint
                && matches!(ability.reach, crate::rules::Reach::Melee)
                && matches!(
                    ability.invocation.aim,
                    AbilityAim::ActorTarget { target } if target == ability.target
                )
                && origin.identified_target())
            .then_some(StrikeUnavailableReason::MeleeOutOfReach);
            let receipt =
                self.publish_unavailable_primary(outcome.clone(), index as u16, origin, reason)?;
            self.seal_participant_events()?;
            self.provoke_from_strike(&outcome, receipt, awareness)?;
            return Ok(outcome);
        }
        let definition = self.content.rules().ability(&ability.ability);
        let narrate_bite = ability.actor != ability.target
            && self.combat.characters.contains(&ability.target)
            && definition.is_some_and(super::contact_narration::is_natural_bite);
        if definition.is_some_and(|definition| {
            definition.interaction == crate::rules::Interaction::HostileToTarget
        }) {
            self.release_control_hold(ability.target)?;
        }
        let hold_damage = progress.hold_binding().and_then(|binding| {
            (ability.hold_damage_increment > 0
                && strike
                    .on_success
                    .iter()
                    .any(|effect| matches!(effect, PlannedEffect::HoldDamage { .. }))
                && self.valid_linked_hold(ability.actor, ability.target, binding.id))
            .then(|| self.linked_hold(ability.target, binding.id))
            .flatten()
            .and_then(|link| link.escalation.checked_add(ability.hold_damage_increment))
            .filter(|bonus| *bonus <= crate::linked_hold::HOLD_ESCALATION_MAX)
            .map(|bonus| super::HoldDamageExecution {
                id: binding.id,
                bonus,
            })
        });
        if progress.hold_binding().is_some_and(|binding| {
            self.valid_linked_hold(ability.actor, ability.target, binding.id)
        }) && ability.hold_damage_increment > 0
            && strike
                .on_success
                .iter()
                .any(|effect| matches!(effect, PlannedEffect::HoldDamage { .. }))
            && hold_damage.is_none()
        {
            return Err(GameError::Rule(RuleError::InvalidPlan));
        }
        let awareness = self.capture_attack_awareness(ability.actor, ability.target)?;
        let mut budget = resolve::StrikeBudget::new(strike);
        let mut activity = crate::lifecycle::DamageActivityGuard::default();
        let mut disclosure_origin = None;
        let (mut primary, primary_receipt) = self.resolve_batch_in_transaction(
            ResolutionPlan::Strike { ability, strike },
            &mut budget,
            &mut activity,
            intention,
            crate::lifecycle::ResolutionPublication::Primary {
                strike: index as u16,
            },
            BatchExecutionFacts {
                contact: contact.as_ref(),
                hold_damage,
                disclosure_origin: &mut disclosure_origin,
            },
        )?;
        if strike.qualifying_primary_check()
            && primary.selected_branch == Some(crate::rules::RiderTrigger::Success)
            && primary
                .outcome
                .check
                .is_some_and(|check| check.actor == crate::rules::CheckActor::User && check.success)
        {
            progress.record_successful_primary(index);
        }
        let felt_bite =
            narrate_bite && primary.selected_branch == Some(crate::rules::RiderTrigger::Success);
        let mut contact_feedback = felt_bite.then(|| {
            let mut feedback = super::contact_narration::ContactFeedback::default();
            feedback.record(&primary.outcome);
            feedback
        });
        if let Some(branch) = primary.selected_branch {
            if let Some(execution) = hold_damage {
                self.advance_linked_hold(
                    ability.actor,
                    ability.target,
                    execution.id,
                    ability.hold_damage_increment,
                )?;
            }
            let primary_success = branch == crate::rules::RiderTrigger::Success;
            progress.record_created_hold(
                primary_receipt.created_hold(),
                crate::sequence::HoldCreationSite {
                    strike: index as u16,
                    rider: None,
                    primary_success,
                },
            );
            for (ordinal, rider) in strike.riders.iter().enumerate() {
                if effective.suppressed_riders.binary_search(&ordinal).is_ok() {
                    continue;
                }
                if rider.trigger != branch {
                    continue;
                }
                if !self.creature(ability.actor).is_some_and(|actor| {
                    !actor.health().dead() && actor.derived().abilities.contains(&ability.ability)
                }) || !self
                    .creature(ability.target)
                    .is_some_and(|target| !target.health().dead())
                {
                    break;
                }
                if !progress.attempt_conditional_rider(ability, index, ordinal) {
                    continue;
                }
                crate::diagnostics::rider_resolution();
                let (rider_result, rider_receipt) = self.resolve_batch_in_transaction(
                    ResolutionPlan::Rider {
                        ability,
                        rider,
                        ordinal: ordinal as u16,
                    },
                    &mut budget,
                    &mut activity,
                    intention,
                    crate::lifecycle::ResolutionPublication::Rider {
                        primary: primary_receipt,
                        strike: index as u16,
                        ordinal: ordinal as u16,
                    },
                    BatchExecutionFacts {
                        contact: contact.as_ref(),
                        hold_damage: None,
                        disclosure_origin: &mut disclosure_origin,
                    },
                )?;
                if let Some(feedback) = &mut contact_feedback {
                    feedback.record(&rider_result.outcome);
                }
                progress.record_created_hold(
                    rider_receipt.created_hold(),
                    crate::sequence::HoldCreationSite {
                        strike: index as u16,
                        rider: Some(ordinal as u16),
                        primary_success,
                    },
                );
                primary.outcome.target_rider_participated =
                    self.merge_committed_rider_participation(primary_receipt, rider_receipt)?;
            }
        }
        if felt_bite {
            self.mark_primary_contact_cue(
                primary_receipt,
                &primary.outcome,
                crate::combat::ContactCue::Bite,
            )?;
        }
        self.seal_participant_events()?;
        if let Some(feedback) = contact_feedback {
            self.narrate_felt_bite(primary_receipt, &primary.outcome, feedback)?;
        }
        self.provoke_from_strike(&primary.outcome, primary_receipt, awareness)?;
        Ok(primary.outcome)
    }
    fn resolve_batch_in_transaction(
        &mut self,
        plan: ResolutionPlan<'_>,
        budget: &mut resolve::StrikeBudget,
        activity: &mut crate::lifecycle::DamageActivityGuard,
        intention: Option<crate::IntentionId>,
        site: crate::lifecycle::ResolutionPublication,
        facts: BatchExecutionFacts<'_>,
    ) -> Result<
        (
            resolve::BatchResolution,
            crate::lifecycle::PublishedResolution,
        ),
        GameError,
    > {
        let (actor, target) = match plan {
            ResolutionPlan::Ability(ability)
            | ResolutionPlan::Strike { ability, .. }
            | ResolutionPlan::Rider { ability, .. } => (ability.actor, ability.target),
            ResolutionPlan::RayEncounter { ray, target, .. } => (ray.actor, target),
            ResolutionPlan::ProjectileEncounter {
                projectile, target, ..
            } => (projectile.actor, target),
            ResolutionPlan::Effects { actor, target, .. }
            | ResolutionPlan::Exposure { actor, target, .. } => (actor, target),
            ResolutionPlan::Environment { target, .. } => (target, target),
        };
        let mut disclosure_origin =
            self.reuse_event_origin(actor, target, facts.disclosure_origin.as_ref());
        if matches!(plan,
            ResolutionPlan::Ability(ability) | ResolutionPlan::Strike { ability, .. } | ResolutionPlan::Rider { ability, .. }
                if matches!(ability.invocation.aim, super::AbilityAim::ContactTarget { .. }))
        {
            disclosure_origin.cap_contact_target();
        }
        *facts.disclosure_origin = Some(disclosure_origin.clone());
        let creature = self.creature(target).ok_or(GameError::UnknownActor)?;
        let mut context = self.resolution_context(plan, actor, target)?;
        context.spatial = self.spatial_resolution_input(plan, facts.contact);
        context.hold_damage = facts.hold_damage;
        if plan.contextual_conditions(EffectRecipient::Target, &self.content.rules) {
            let placement = context
                .spatial
                .map(|input| match input.result {
                    MovementResult::Moved { to, .. } => to,
                    _ => input.placement,
                })
                .or_else(|| Placement::capture(self, target))
                .ok_or(GameError::UnknownActor)?;
            context.target_recovery_context =
                Some(self.recovery_context_at_placement(target, placement)?);
        }
        let snapshot = Snapshot::capture(&creature).with_context(context);
        let mut rng = self.draws.stream(crate::DrawOwner::Actor(actor));
        let mut result = if let Some(observer) = self
            .combat_diagnostics
            .as_mut()
            .and_then(|d| d.active.as_mut())
        {
            resolve::resolve_batch(plan, &snapshot, &mut rng, observer, budget)
        } else {
            resolve::resolve_batch(plan, &snapshot, &mut rng, &mut (), budget)
        }?;
        result.outcome.intention = intention;
        self.draws.store(crate::DrawOwner::Actor(actor), rng);
        self.consume_resistance_tokens(&result.resistance_tokens)?;
        let receipt = if let Some(theft) = result.deferred_theft.take() {
            let transfer = self.transfer_theft(actor, target, &theft.selection, &mut rng)?;
            if let Some(transfer) = transfer {
                let event_start = self.event_log.len();
                let relocation = theft
                    .relocation
                    .as_ref()
                    .map(|policy| self.relocate_after_theft(actor, policy, &transfer, &mut rng))
                    .transpose()?
                    .flatten();
                let consequences = self.take_event_suffix(event_start)?;
                result.outcome.effects.push(ResolvedEffect::Theft {
                    quantity: transfer.quantity(),
                    relocation,
                });
                result.outcome.result = result.outcome.canonical_result();
                self.draws.store(crate::DrawOwner::Actor(actor), rng);
                let receipt = self.apply_resolved_theft(
                    result.outcome.clone(),
                    site,
                    activity,
                    transfer,
                    disclosure_origin,
                )?;
                self.append_event_suffix(consequences.0, consequences.1)?;
                receipt
            } else {
                self.draws.store(crate::DrawOwner::Actor(actor), rng);
                self.apply_resolved_with_disclosure(
                    result.outcome.clone(),
                    site,
                    activity,
                    disclosure_origin,
                )?
            }
        } else {
            self.apply_resolved_with_disclosure(
                result.outcome.clone(),
                site,
                activity,
                disclosure_origin,
            )?
        };
        // Live effects can refine a pure placeholder (for example room light
        // or Drain). Downstream receipt checks and rider accounting must use
        // the committed outcome, while preserving branch/check budget metadata.
        result.outcome = self.published_resolution(receipt)?.clone();
        if let Some(shift) = result.deferred_plane_shift.take() {
            self.apply_planned_plane_shift(target, &shift)?;
        }
        Ok((result, receipt))
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_ray_encounter(
        &mut self,
        ray: &RayPlan,
        target: crate::ActorId,
        previous_checks: u16,
        threshold: i64,
        first_actual_check: bool,
        intention: Option<crate::IntentionId>,
        disclosure: crate::event_history::SourceAbilityDisclosure,
        budget: &mut resolve::StrikeBudget,
        activity: &mut crate::lifecycle::DamageActivityGuard,
    ) -> Result<Outcome, GameError> {
        let super::contact_policy::RayResolution::Opposed {
            incoming,
            target_skill,
            ..
        } = &ray.resolution
        else {
            return Err(GameError::Rule(RuleError::InvalidPlan));
        };
        crate::diagnostics::strike_resolution();
        if self
            .content
            .rules()
            .ability(&ray.ability)
            .is_some_and(|definition| {
                definition.interaction == crate::rules::Interaction::HostileToTarget
            })
        {
            self.release_control_hold(target)?;
        }
        let awareness = self.capture_attack_awareness(ray.actor, target)?;
        self.settle_actor_time(target)?;
        let creature = self.creature(target).ok_or(GameError::UnknownActor)?;
        let rules = &self.content.rules;
        let selected = creature
            .conditions()
            .qualifying_tokens(rules, target, false);
        let edge = creature
            .derived()
            .ray_recipient_edge(
                rules,
                target,
                ray.actor,
                &ray.ability,
                incoming,
                first_actual_check,
                &selected,
            )
            .map_err(|_| GameError::Rule(RuleError::InvalidPlan))?
            .checked_sub(i64::from(previous_checks))
            .ok_or(GameError::Rule(RuleError::InvalidPlan))?;
        let check = PlannedCheck {
            actor: crate::rules::CheckActor::Target,
            target_participates: true,
            bonus: super::ray::named_bonus(creature.derived(), *target_skill),
            threshold: CheckThreshold::Fixed { value: threshold },
            edge,
        };
        let plan = ResolutionPlan::RayEncounter {
            ray,
            target,
            check: &check,
        };
        let snapshot = Snapshot::capture(&creature)
            .with_claimed_check_tokens(&selected)
            .with_context(self.resolution_context(plan, ray.actor, target)?);
        let mut rng = self.draws.stream(crate::DrawOwner::Actor(ray.actor));
        let mut result = if let Some(observer) = self
            .combat_diagnostics
            .as_mut()
            .and_then(|d| d.active.as_mut())
        {
            resolve::resolve_batch(plan, &snapshot, &mut rng, observer, budget)
        } else {
            resolve::resolve_batch(plan, &snapshot, &mut rng, &mut (), budget)
        }?;
        result.outcome.intention = intention;
        // Publish resolution draws before ordinary contacts can consume more.
        self.draws.store(crate::DrawOwner::Actor(ray.actor), rng);
        // Whole-payload immunity does not perform a check and cannot spend a
        // recipient's next-check token or increase this ray's repeat count.
        if result.outcome.check.is_some() && !selected.is_empty() {
            let mut holder = self.actor_outcome(target)?;
            let combat = holder
                .state
                .combat
                .as_mut()
                .ok_or(GameError::UnknownActor)?;
            combat.reserve_tokens(&selected, ray.actor)?;
            combat.consume_tokens(&selected, ray.actor);
            self.apply_outcome(holder)?;
        }
        self.consume_resistance_tokens(&result.resistance_tokens)?;
        let origin = self
            .capture_event_origin(ray.actor, target)
            .with_ability_disclosure(disclosure);
        let receipt = self.apply_resolved_with_disclosure(
            result.outcome.clone(),
            crate::lifecycle::ResolutionPublication::Primary { strike: 0 },
            activity,
            origin,
        )?;
        // Publication finalizes staged effects (including Polymorph) before
        // receipt consumers compare the authoritative outcome.
        let outcome = self.published_resolution(receipt)?.clone();
        if let Some(shift) = result.deferred_plane_shift.take() {
            self.apply_planned_plane_shift(target, &shift)?;
        }
        self.seal_participant_events()?;
        self.provoke_from_strike(&outcome, receipt, awareness)?;
        Ok(outcome)
    }
    pub(crate) fn resolution_context(
        &self,
        plan: ResolutionPlan<'_>,
        actor: crate::ActorId,
        target: crate::ActorId,
    ) -> Result<ResolutionContext, GameError> {
        self.resolution_context_for_source(plan, actor, target, false)
    }

    fn resolution_context_for_source(
        &self,
        plan: ResolutionPlan<'_>,
        actor: crate::ActorId,
        target: crate::ActorId,
        reading: bool,
    ) -> Result<ResolutionContext, GameError> {
        let intangible = match plan {
            ResolutionPlan::Ability(ability)
            | ResolutionPlan::Strike { ability, .. }
            | ResolutionPlan::Rider { ability, .. } => {
                self.strike_intangible(actor, target, &ability.weapon)
            }
            _ => false,
        };
        Ok(ResolutionContext {
            intangible,
            hold_damage: None,
            spatial: None,
            relocation: self.relocation_resolution_input(plan, target, reading)?,
            target_recovery_context: if plan
                .contextual_conditions(EffectRecipient::Target, &self.content.rules)
            {
                Some(self.recovery_source_context(target)?)
            } else {
                None
            },
            source_recovery_context: if plan
                .contextual_conditions(EffectRecipient::Source, &self.content.rules)
            {
                Some(self.recovery_source_context(actor)?)
            } else {
                None
            },
            observation: plan
                .observes_public_plan()
                .then(|| self.capture_public_plan_observation(actor, target))
                .flatten()
                .map(tor_world::Shared::new),
            source: if plan.source_effects() {
                Some(ApplicationSnapshot {
                    creature: self
                        .creature(actor)
                        .ok_or(GameError::UnknownActor)?
                        .into_owned(),
                    observed_plan: self
                        .actors
                        .get(&actor)
                        .ok_or(GameError::UnknownActor)?
                        .public_plan
                        .clone(),
                })
            } else {
                None
            },
        })
    }
    fn relocation_resolution_input(
        &self,
        plan: ResolutionPlan<'_>,
        target: crate::ActorId,
        reading: bool,
    ) -> Result<Option<RelocationInput>, GameError> {
        let Some(effect @ (PlannedEffect::TeleportRandom | PlannedEffect::TeleportToRayOrigin)) =
            plan.spatial_effect()
        else {
            return Ok(None);
        };
        let from = Placement::capture(self, target).ok_or(GameError::UnknownActor)?;
        let destinations = match effect {
            PlannedEffect::TeleportRandom if reading => self.scroll_teleport_candidates(target)?,
            PlannedEffect::TeleportRandom => self.random_relocation_candidates(target)?,
            PlannedEffect::TeleportToRayOrigin => match plan {
                ResolutionPlan::RayEncounter { ray, .. } => self
                    .ray_relocation_destination(target, ray.origin, ray.aim)?
                    .into_iter()
                    .collect(),
                _ => return Err(GameError::Rule(RuleError::InvalidPlan)),
            },
            _ => unreachable!(),
        };
        Ok(Some(RelocationInput {
            from,
            destinations,
            mode: MovementMode::Forced,
        }))
    }
    pub(crate) fn spatial_resolution_input(
        &self,
        plan: ResolutionPlan<'_>,
        contact: Option<&crate::combat::contact::MeleeContact>,
    ) -> Option<SpatialInput> {
        let ability = match plan {
            ResolutionPlan::Ability(ability)
            | ResolutionPlan::Strike { ability, .. }
            | ResolutionPlan::Rider { ability, .. } => Some(ability),
            ResolutionPlan::RayEncounter { .. }
            | ResolutionPlan::ProjectileEncounter { .. }
            | ResolutionPlan::Effects { .. }
            | ResolutionPlan::Exposure { .. }
            | ResolutionPlan::Environment { .. } => None,
        };
        let spatial = ability.and_then(|ability| match plan.spatial_effect()? {
            PlannedEffect::StepSelfOneCell => self.step_input(ability),
            PlannedEffect::PushTargetOneCell { direction } => {
                self.push_input(ability, *direction, contact)
            }
            _ => None,
        });
        spatial
    }
    /// One environmental check uses authored accuracy and the live recipient's
    /// ordinary Physical defense/protection, without a fabricated ability or caster.
    pub(crate) fn resolve_environmental_attack_in_transaction(
        &mut self,
        target: crate::ActorId,
        bonus: i32,
        effects: &[crate::rules::Effect],
        descriptors: &[crate::content_ids::DescriptorId],
    ) -> Result<bool, GameError> {
        if i64::from(bonus).unsigned_abs() > crate::limits::NUMERIC as u64 {
            return Err(GameError::Rule(RuleError::InvalidDefinition));
        }
        self.content
            .rules()
            .validate_effects(effects)
            .and_then(|_| {
                self.content
                    .rules()
                    .validate_payload_descriptors(descriptors)
            })
            .map_err(|_| GameError::Rule(RuleError::InvalidDefinition))?;
        self.settle_actor_time(target)?;
        let creature = self.creature(target).ok_or(GameError::UnknownActor)?;
        if creature.health().dead() {
            return Ok(false);
        }
        let selected = creature
            .conditions()
            .qualifying_tokens(self.content.rules(), target, true);
        let edge = creature
            .derived()
            .environmental_incoming_edge(
                self.content.rules(),
                target,
                crate::rules::DefenseKind::Physical,
                &selected,
            )
            .map_err(|_| GameError::Rule(RuleError::InvalidDefinition))?;
        let check = PlannedCheck {
            actor: crate::rules::CheckActor::User,
            target_participates: true,
            bonus: i64::from(bonus),
            threshold: CheckThreshold::Fixed {
                value: i64::from(creature.derived().defenses.physical),
            },
            edge,
        };
        let effects = self.effect_plan(target, effects)?;
        let plan = ResolutionPlan::Environment {
            target,
            check: &check,
            effects: &effects,
            descriptors,
        };
        let snapshot = Snapshot::capture(&creature)
            .with_context(self.resolution_context(plan, target, target)?);
        let mut rng = self.draws.stream(crate::DrawOwner::Actor(target));
        let resolved = resolve::resolve_receipt(plan, &snapshot, &mut rng, &mut (), true)?;
        let outcome = resolved.outcome;
        let hit = outcome.check.is_some_and(|check| check.success);
        self.draws.store(crate::DrawOwner::Actor(target), rng);
        if outcome.check.is_some() {
            // Actual environmental attack participation breaks a disguise on
            // hit or miss, without inventing a caster or an ability identity.
            self.reveal_guise(target)?;
        }
        if outcome.check.is_some() && !selected.is_empty() {
            let mut holder = self.actor_outcome(target)?;
            let combat = holder
                .state
                .combat
                .as_mut()
                .ok_or(GameError::UnknownActor)?;
            combat.reserve_tokens(&selected, target)?;
            combat.consume_tokens(&selected, target);
            self.apply_outcome(holder)?;
        }
        self.consume_resistance_tokens(&resolved.resistance_tokens)?;
        self.apply_outcome(outcome)?;
        if let Some(shift) = &resolved.deferred_plane_shift {
            self.apply_planned_plane_shift(target, shift)?;
        }
        Ok(hit)
    }
    /// No fabricated delivery attack: the payload has already reached this actor.
    pub(crate) fn apply_exposure_in_transaction(
        &mut self,
        actor: crate::ActorId,
        effects: &[crate::rules::Effect],
        descriptors: &[crate::content_ids::DescriptorId],
    ) -> Result<bool, GameError> {
        if effects.is_empty() {
            return Err(GameError::Rule(RuleError::InvalidDefinition));
        }
        self.content
            .rules()
            .validate_effects(effects)
            .and_then(|_| {
                self.content
                    .rules()
                    .validate_payload_descriptors(descriptors)
            })
            .map_err(|_| GameError::Rule(RuleError::InvalidDefinition))?;
        self.settle_actor_time(actor)?;
        let effects = self.effect_plan(actor, effects)?;
        self.resolve_settled_exposure(actor, &effects, descriptors)
    }

    /// Resolve an already validated and settled payload. Resistance precedes all payload rolls.
    pub(crate) fn resolve_settled_exposure(
        &mut self,
        actor: crate::ActorId,
        effects: &[PlannedEffect],
        descriptors: &[crate::content_ids::DescriptorId],
    ) -> Result<bool, GameError> {
        let creature = self.creature(actor).ok_or(GameError::UnknownActor)?;
        let plan = ResolutionPlan::Exposure {
            actor,
            target: actor,
            effects,
            descriptors,
        };
        let snapshot =
            Snapshot::capture(&creature).with_context(self.resolution_context(plan, actor, actor)?);
        let mut rng = self.draws.stream(crate::DrawOwner::Actor(actor));
        let resolved = resolve::resolve_receipt(plan, &snapshot, &mut rng, &mut (), true)?;
        self.draws.store(crate::DrawOwner::Actor(actor), rng);
        self.consume_resistance_tokens(&resolved.resistance_tokens)?;
        let receipt = self.apply_resolved_outcome(
            resolved.outcome,
            crate::lifecycle::ResolutionPublication::Standalone,
            &mut crate::lifecycle::DamageActivityGuard::default(),
        )?;
        let applied = self.published_resolution(receipt)?.result == OutcomeStatus::Applied;
        if let Some(shift) = &resolved.deferred_plane_shift {
            self.apply_planned_plane_shift(actor, shift)?;
        }
        Ok(applied)
    }
    /// The caller has validated and spent the exact finite source in this same
    /// transaction. The frozen effects do not depend on that deleted item.
    pub(crate) fn resolve_consumed_item(
        &mut self,
        preparation: &crate::combat::Preparation,
    ) -> Result<crate::detection_lifecycle::ItemCompletion, GameError> {
        let plan = &preparation.plan;
        let intention = preparation.intention;
        if !matches!(
            plan,
            Plan::Read { .. }
                | Plan::Drink { .. }
                | Plan::Eat { .. }
                | Plan::Zap {
                    delivery: super::DeviceDeliveryPlan::SelfEffect { .. },
                    ..
                }
        ) || matches!(plan, Plan::Zap { charges: 0, .. })
            || !matches!(
                preparation.item_payment,
                crate::supplies::ItemPayment::Settled
            )
            || !self.plan_actor_available(plan)
        {
            return Err(GameError::Rule(RuleError::InvalidPlan));
        }
        let target = self
            .creature(plan.target())
            .ok_or(GameError::UnknownActor)?;
        let resolution = plan
            .resolution()
            .ok_or(GameError::Rule(RuleError::InvalidPlan))?;
        let reading = matches!(plan, Plan::Read { .. });
        let mut context =
            self.resolution_context_for_source(resolution, plan.actor(), plan.target(), reading)?;
        if reading {
            if let Some(input) = context.relocation.as_mut() {
                input.mode = MovementMode::Voluntary;
            }
        }
        let snapshot = Snapshot::capture(&target).with_context(context);
        // Paid item work has no creature-ability capture of its own. Trace
        // effects on a combatant, not room lighting or perception alone.
        let diagnostic = if plan.on_success().iter().any(|effect| {
            effect.recipient() == crate::rules::EffectRecipient::Target
                || matches!(
                    effect,
                    PlannedEffect::DrainLife
                        | PlannedEffect::AlterEquipment { .. }
                        | PlannedEffect::ApplyQualifiedConditionToSource { .. }
                )
        }) {
            self.begin_combat_diagnostic(plan.actor(), plan.target(), preparation)
        } else {
            None
        };
        let mut rng = self.draws.stream(crate::DrawOwner::Actor(plan.actor()));
        let mut ignored = ();
        let next: &mut dyn crate::resolution_diagnostics::ResolutionObserver = self
            .combat_diagnostics
            .as_mut()
            .and_then(|d| d.active.as_mut())
            .map_or(
                &mut ignored as &mut dyn crate::resolution_diagnostics::ResolutionObserver,
                |observer| observer,
            );
        let mut observer = crate::survival_diagnostics::NourishmentObserver {
            next,
            enabled: self.survival_diagnostics.is_some(),
            incomplete: false,
            offered: 0,
            wasted: 0,
        };
        let resolved = resolve::resolve_receipt(
            resolution,
            &snapshot,
            &mut rng,
            &mut observer,
            plan.on_success()
                .iter()
                .any(|effect| matches!(effect, PlannedEffect::ArrestDescent)),
        )?;
        let mut outcome = resolved.outcome.clone();
        let flow = crate::survival_diagnostics::SurvivalFlows {
            incomplete: observer.incomplete,
            nourishment_offered: observer.offered,
            nourishment_wasted: observer.wasted,
            ..Default::default()
        };
        outcome.intention = intention;
        self.draws.store(crate::DrawOwner::Actor(plan.actor()), rng);
        self.consume_resistance_tokens(&resolved.resistance_tokens)?;
        let receipt = self.apply_resolved_outcome(
            outcome,
            crate::lifecycle::ResolutionPublication::Standalone,
            &mut crate::lifecycle::DamageActivityGuard::default(),
        )?;
        let outcome = self.published_resolution(receipt)?.clone();
        self.record_survival(plan.target(), &flow);
        if let Some(shift) = &resolved.deferred_plane_shift {
            self.apply_planned_plane_shift(plan.target(), shift)?;
        }
        let completion =
            crate::detection_lifecycle::ItemCompletion::new(outcome, receipt.chart_completion())?;
        if diagnostic.is_some() {
            self.finish_combat_diagnostic(diagnostic, completion.outcome.clone());
        }
        Ok(completion)
    }
}

#[cfg(test)]
mod preparation_fact_tests {
    use crate::{ActorId, Game};

    fn game() -> Game {
        let (mut game, _) =
            super::super::strike_tests::sequence_game_custom(&[0, 10], |_| {}, |_, _| {});
        game.preparation_facts = Default::default();
        game
    }
    fn funded_game() -> Game {
        super::super::strike_tests::sequence_game_custom(
            &[0, 10],
            |ability| {
                ability.cost = Some(crate::rules::Cost {
                    resource: crate::resources::Resource::Stamina,
                    start: 1,
                    resolution: 1,
                });
            },
            |_, _| {},
        )
        .0
    }

    #[test]
    fn preparation_owner_context_matches_cold_validation_and_preserves_state() {
        let owner = ActorId(1);
        for variant in 0..6 {
            let mut game = funded_game();
            match variant {
                1 => {
                    game.tick = 1;
                }
                2 => {
                    game.pause_preparation(owner).unwrap();
                }
                3 => {
                    game.tick = 10;
                    game.resolve_preparations().unwrap();
                    assert!(game.preparation(owner).unwrap().has_prefix());
                }
                _ => {}
            }
            let mut preparation = game.preparation(owner).unwrap().clone();
            match variant {
                4 => preparation.remaining = u64::MAX,
                5 => {
                    game.actors.remove(&owner);
                }
                _ => {}
            }
            let before = game.clone();
            assert_eq!(
                game.preparation_still_available(&preparation, None),
                game.cold_preparation_still_available(&preparation, None),
                "live validation agrees with original cold checks: variant {variant}"
            );
            assert_eq!(
                game, before,
                "validation must not settle, publish, or draw RNG"
            );
        }
    }

    #[test]
    fn preparation_owner_context_is_lazy_and_shared_by_funding_and_eligibility() {
        let mut game = funded_game();
        game.tick = 1;
        let pending = game.preparation(ActorId(1)).unwrap();
        assert!(pending.hold.is_some());
        let projected_owned = matches!(game.creature(ActorId(1)), Some(std::borrow::Cow::Owned(_)));
        assert!(
            projected_owned,
            "spent Stamina at tick one must exercise owned time projection"
        );
        let counts = crate::diagnostics::work_counts();
        assert!(game.preparation_still_available(pending, None));
        let after = crate::diagnostics::work_counts();
        assert_eq!(
            after.preparation_owner_projection_requests
                - counts.preparation_owner_projection_requests,
            2
        );
        assert_eq!(
            after.preparation_owner_projections - counts.preparation_owner_projections,
            1,
            "funding and eligibility must share one owner projection"
        );
        assert_eq!(
            after.preparation_owner_owned_projections - counts.preparation_owner_owned_projections,
            usize::from(projected_owned),
            "owned projections match canonical creature-time projection"
        );
        let mut invalid = pending.clone();
        invalid.remaining = u64::MAX;
        assert!(!game.preparation_still_available(&invalid, None));
        let rejected = crate::diagnostics::work_counts();
        assert_eq!(
            rejected.preparation_owner_projection_requests,
            after.preparation_owner_projection_requests,
            "invalid progress must reject before requesting an owner projection"
        );
    }

    #[test]
    fn preparation_residency_descriptor_skips_only_proven_empty_policy() {
        let mut game = game();
        let owner = ActorId(1);
        let count = crate::diagnostics::work_counts().preparation_residency_proof_hits;
        game.ensure_preparation_residency(owner).unwrap();
        assert_eq!(
            crate::diagnostics::work_counts().preparation_residency_proof_hits,
            count + 1
        );
        let mut actor = game.actors.get_mut(&owner).unwrap();
        let crate::abilities::Plan::Ability(plan) = &mut actor.pending.as_mut().unwrap().plan
        else {
            panic!("ability")
        };
        plan.strikes[0]
            .on_success
            .push(crate::abilities::PlannedEffect::RoomLight);
        drop(actor);
        assert!(
            !game.preparation_has_no_supplemental_regions(owner),
            "new dynamic effect invalidates the descriptor"
        );
    }
}
