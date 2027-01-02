//! Ordered scheduling uses frozen plans and actor-local lifecycle publication.
use crate::abilities::{PlannedEffect, ResolvedEffect};
use crate::attributes::Attribute;
use crate::combat::{CombatEvent, SequenceEnd};
use crate::perceived::Perceived;
use crate::preparation_validity::Candidate;
use crate::{Game, GameError, ScheduleError, Work};

impl Game {
    /// Caller owns the outer transaction. Actor IDs and authored ordinals break ties.
    ///
    /// Visits owners with work in actor order. An actor without work has
    /// nothing to visit, and an owner the skip proof covers would change
    /// nothing; see [`crate::preparation_validity`].
    pub(crate) fn resolve_preparations(&mut self) -> Result<(), GameError> {
        let _diagnostic_span = crate::diagnostics::spans::span("preparations");
        let mut skips = self.begin_preparation_pass();
        if self.region_transition_pending() {
            // The first visit stops the pass, whoever it visits.
            let first = self
                .actors
                .keys()
                .copied()
                .find(|id| !self.actor_frozen(*id));
            if let (Some(id), false) = (first, self.run_outcome().terminal) {
                self.visit_preparation(id)?;
            }
            skips.note_stopped();
            self.finish_preparation_pass(skips);
            return Ok(());
        }
        let mut candidates = self.preparation_candidates(&skips, None);
        crate::diagnostics::preparation_candidates(candidates.len());
        let mut next = 0;
        while let Some(&Candidate { owner, skip }) = candidates.get(next) {
            next += 1;
            if self.run_outcome().terminal {
                skips.note_stopped();
                break;
            }
            if self.actor_frozen(owner) {
                skips.note_frozen(owner);
                continue;
            }
            if let Some(waiting) = skip {
                crate::diagnostics::preparation_owner_unaffected();
                // The replay reads what a visit would; the skip reads nothing.
                #[cfg(debug_assertions)]
                crate::read_set::unrecorded(|| self.assert_preparation_visit_unneeded(owner));
                skips.note_skipped(owner, waiting);
                continue;
            }
            crate::read_set::unit(crate::read_set::UnitKind::Visit, self);
            match self.visit_preparation(owner)? {
                PreparationVisit::Unchanged => self.note_preparation_unchanged(&mut skips, owner),
                PreparationVisit::Changed => {
                    skips.note_changed(owner);
                    if self.region_transition_pending() {
                        skips.note_stopped();
                        break;
                    }
                    // The change may reach later owners, or give them work.
                    candidates = self.preparation_candidates(&skips, Some(owner));
                    next = 0;
                }
            }
        }
        self.finish_preparation_pass(skips);
        Ok(())
    }

    /// Check one actor's preparation at this instant, through every strike
    /// boundary it reaches. A visit that finds a region transition pending
    /// counts as a change, and the pass stops after it.
    fn visit_preparation(&mut self, id: crate::ActorId) -> Result<PreparationVisit, GameError> {
        if self.preparation(id).is_some() {
            crate::diagnostics::preparation_owner_visit();
        }
        {
            let _span = crate::diagnostics::spans::span("preparation_residency");
            self.ensure_preparation_residency(id)?;
        }
        if self.region_transition_pending() {
            return Ok(PreparationVisit::Changed);
        }
        // Includes equal-offset rows without rescanning every actor per rider.
        for strike in 0..=crate::limits::STRIKES {
            match self.advance_or_abandon_preparation(id)? {
                PreparationStep::Again => {}
                // A later boundary follows a change, so only a first one
                // leaves the whole visit unchanged.
                PreparationStep::Unchanged if strike == 0 => {
                    return Ok(PreparationVisit::Unchanged)
                }
                PreparationStep::Unchanged | PreparationStep::NextActor => {
                    return Ok(PreparationVisit::Changed)
                }
                PreparationStep::Stop => return Ok(PreparationVisit::Changed),
            }
        }
        Ok(PreparationVisit::Changed)
    }

    /// Work that finishes during another actor's turn belongs to its owner. If
    /// it cannot finish, refusing that turn leaves it due, and every later turn
    /// is refused too. A turn retried for that reason interrupts it instead.
    fn advance_or_abandon_preparation(
        &mut self,
        id: crate::ActorId,
    ) -> Result<PreparationStep, GameError> {
        if self.abandoning_work_during.is_none_or(|turn| turn == id) {
            return self.advance_preparation(id);
        }
        let before = self.clone();
        self.advance_preparation(id).or_else(|refusal| {
            *self = before;
            let mut outcome = self.actor_outcome(id)?;
            outcome.interrupt(crate::lifecycle::Interruption::Discard, self.tick)?;
            self.apply_outcome(outcome).map_err(|_| refusal)?;
            Ok(PreparationStep::NextActor)
        })
    }

    #[cfg(debug_assertions)]
    fn assert_preparation_visit_unneeded(&self, id: crate::ActorId) {
        let mut shadow = self.clone();
        let visit = crate::diagnostics::uncounted(|| shadow.visit_preparation(id))
            .expect("shadow preparation visit");
        assert!(
            matches!(visit, PreparationVisit::Unchanged) && shadow == *self,
            "a preparation visit skipped as unneeded would change the game for {id:?}"
        );
    }

    /// Give equip work its own singleton unit before it resolves. Only this
    /// local resolved work names the extracted unit; the admitted/persisted
    /// plan continues to name its source. Other work is left unchanged.
    fn isolate_equipped_unit(
        &mut self,
        id: crate::ActorId,
        resolved: &mut crate::combat::Preparation,
        completion: &mut crate::lifecycle::ActorOutcome,
    ) -> Result<(), GameError> {
        let crate::abilities::Plan::Equip {
            item,
            slot,
            allocation,
            ..
        } = &resolved.plan
        else {
            return Ok(());
        };
        if !self.frozen_equip_available(id, *item, *slot, allocation) {
            return Err(GameError::ItemUnavailable);
        }
        completion.spent_items = resolved.item_lineage();
        let unit = self.extract_reserved_item_unit(resolved)?;
        if let Some(facts) = completion.state.known_equipment.inherited_transfer(
            unit.knowledge_source,
            None,
            unit.id,
        ) {
            completion.state.known_equipment.remember_inherited(facts);
        }
        let singleton = unit.id;
        self.items.insert(singleton, unit.item);
        let crate::abilities::Plan::Equip { item, .. } = &mut resolved.plan else {
            unreachable!("equip work remains equip work");
        };
        *item = singleton;
        Ok(())
    }

    /// Advance one actor's preparation by one strike boundary: interrupt it if
    /// it is no longer available, or complete it when due.
    fn advance_preparation(&mut self, id: crate::ActorId) -> Result<PreparationStep, GameError> {
        // An ordinary effect may relocate this actor into a frozen
        // load-only region. Preserve the paid tail, even at equal offsets.
        if self.actor_frozen(id) {
            return Ok(PreparationStep::Unchanged);
        }
        let Some(preparation) = self.preparation(id) else {
            return Ok(PreparationStep::Unchanged);
        };
        let due = preparation
            .started
            .checked_add(preparation.remaining)
            .ok_or(GameError::Schedule(ScheduleError::TimeExhausted))?;
        let completion_due = preparation.active && due <= self.tick;
        // Only due work crosses time-settling mutations. Ordinary and
        // paused checks borrow their frozen plan; they still validate
        // at every boundary and interrupt in the original actor order.
        let snapshot = completion_due.then(|| {
            crate::diagnostics::preparation_snapshot();
            preparation.clone()
        });
        if let Some(preparation) = snapshot.as_ref() {
            {
                let _span = crate::diagnostics::spans::span("preparation_due_settlement");
                self.settle_actor_time(id)?;
                let target = preparation.plan.target();
                if self.actors.contains_key(&target) && !self.actor_frozen(target) {
                    self.settle_actor_time(target)?;
                }
            }
            if self.run_outcome().terminal {
                return Ok(PreparationStep::NextActor);
            }
            if self.preparation(id) != Some(preparation) {
                return Ok(PreparationStep::Again);
            }
            // Health recovery can cross Drain's weak threshold during
            // this paid interval. Recheck dependencies after settling,
            // before charge settlement or an area census.
            if preparation
                .plan
                .on_success()
                .iter()
                .any(|effect| matches!(effect, crate::abilities::PlannedEffect::DrainLife))
                || preparation
                    .plan
                    .as_ray()
                    .is_some_and(|ray| ray.traversal == crate::abilities::RayTraversal::FirstBody)
            {
                {
                    let _span = crate::diagnostics::spans::span("preparation_residency");
                    self.ensure_preparation_residency(id)?;
                }
                if self.region_transition_pending() {
                    return Ok(PreparationStep::Stop);
                }
            }
        }
        let preparation = snapshot
            .as_ref()
            .or_else(|| self.preparation(id))
            .expect("borrowed work has not crossed a mutation");
        crate::diagnostics::preparation_validation_evaluation();
        crate::diagnostics::preparation_validation_kind(preparation.active, completion_due);
        use crate::abilities::PreparationAvailability;
        let availability = {
            let _span = crate::diagnostics::spans::span("preparation_live_validation");
            self.witnessed_preparation_availability(id, preparation)
        };
        let displaced = self.physics.displaced.contains(&id);
        if availability != PreparationAvailability::Available || displaced {
            // Read disclosure only when retiring work with a proven unmet
            // requirement. An undisclosed target keeps the generic outcome.
            let feedback = match (availability, preparation.intention) {
                (
                    PreparationAvailability::TargetUnavailable { aim, requirement },
                    Some(intention),
                ) if !displaced => self
                    .disclosed_target_interruption(id, aim, requirement)
                    .map(|reason| (intention, reason)),
                _ => None,
            };
            let mut outcome = self.actor_outcome(id)?;
            outcome.interrupt(crate::lifecycle::Interruption::Discard, self.tick)?;
            self.apply_outcome(outcome)?;
            if let Some((intention, reason)) = feedback {
                self.record_action_interruption(id, intention, reason);
            }
            return Ok(PreparationStep::NextActor);
        }
        if !preparation.active {
            return Ok(PreparationStep::Unchanged);
        }
        if preparation.plan.work().item().is_some()
            && !self.visible_threats(id).is_subset(&preparation.threats)
        {
            let mut outcome = self.actor_outcome(id)?;
            outcome.interrupt(crate::lifecycle::Interruption::Suspend, self.tick)?;
            self.apply_outcome(outcome)?;
            return Ok(PreparationStep::NextActor);
        }
        if !completion_due {
            return Ok(PreparationStep::Unchanged);
        }
        // This guard ends with this strike iteration, including every
        // early break/continue/error; it never covers the next owner.
        let _completion_span = crate::diagnostics::spans::span("preparation_due_completion");
        let preparation = snapshot.expect("due work owns its pre-settlement snapshot");
        if matches!(preparation.plan, crate::abilities::Plan::Escape(_)) {
            self.complete_escape(preparation, due)?;
            return Ok(PreparationStep::NextActor);
        }
        if matches!(preparation.plan, crate::abilities::Plan::Respec(_)) {
            self.complete_respec(preparation, due)?;
            return Ok(PreparationStep::NextActor);
        }
        let diagnostic = preparation
            .plan
            .as_ability()
            .map(|plan| plan.target)
            .and_then(|target| self.begin_combat_diagnostic(id, target, &preparation));
        let mut completion = self.actor_outcome(id)?;
        // A resolution hold is settled once, at the first due strike.
        let paid = preparation.hold.and_then(|owner| {
            completion
                .state
                .combat
                .as_ref()?
                .creature()
                .costs()
                .reservation(owner)
        });
        let Some(mut resolved) = completion.state.complete_preparation()? else {
            return Ok(PreparationStep::NextActor);
        };
        if self.survival_diagnostics.is_some() {
            if let Some(cost) = paid {
                for cost in cost.entries() {
                    crate::survival_diagnostics::checked_add(
                        completion.survival.paid_resolution.get_mut(cost.resource),
                        u64::from(cost.resolution),
                        &mut completion.survival.incomplete,
                    );
                }
            }
        }
        if resolved.plan.as_projectile().is_some() {
            self.complete_projectile_release(resolved, completion, due)?;
            return Ok(PreparationStep::NextActor);
        }
        self.isolate_equipped_unit(id, &mut resolved, &mut completion)?;
        // Only a sole self-restoration payload proves that the drink had no
        // other consequences. Do not generalize this evidence to mixed effects.
        let strength_dose = matches!(resolved.plan, crate::abilities::Plan::Drink { .. })
            && matches!(
                resolved.plan.on_success(),
                [PlannedEffect::RestoreAttribute {
                    attribute: Attribute::Strength,
                    ..
                }]
            );
        let strength_before = strength_dose
            .then(|| {
                self.creature(id)
                    .map(|owner| owner.derived().attributes.get(Attribute::Strength))
            })
            .flatten();
        // Capture identity and the exact source's curse before its last
        // unit can disappear. Effects may also kill the consumer.
        let (source, source_cursed) = match &resolved.plan {
            crate::abilities::Plan::Read { item, .. }
            | crate::abilities::Plan::Zap { item, .. }
            | crate::abilities::Plan::Drink { item, .. }
            | crate::abilities::Plan::Eat { item, .. } => {
                let source = self.items.get(item).ok_or(GameError::ItemUnavailable)?;
                let concealed_use_name =
                    ((matches!(resolved.plan, crate::abilities::Plan::Read { .. })
                        || strength_dose)
                        && source.spec.concealed
                        && !self.knows_item_identity(id, &source.spec.identity))
                    .then(|| source.spec.name.clone());
                (
                    Some(crate::interactions::ItemWorkSource {
                        identity: source.spec.identity.clone(),
                        concealed_use_name,
                    }),
                    source.condition.cursed,
                )
            }
            _ => (None, false),
        };
        let drain_refused = matches!(&resolved.plan, crate::abilities::Plan::Zap { charges, .. } if *charges > 0)
            && resolved
                .plan
                .on_success()
                .iter()
                .any(|effect| matches!(effect, crate::abilities::PlannedEffect::DrainLife))
            && self.health(id).is_some_and(|(health, _)| health < 2);
        if matches!(
            resolved.item_payment,
            crate::supplies::ItemPayment::Held { .. }
        ) {
            completion.spent_items = resolved.item_lineage();
            if drain_refused {
                self.release_item_payment(&resolved)?;
                resolved.item_payment = crate::supplies::ItemPayment::Settled;
            } else {
                self.spend_item_payment(&mut resolved)?;
            }
        }
        let next = schedule_after_strike(&resolved, &mut completion, due)?;
        resolved.hold = None;
        self.apply_outcome(completion)?;
        if let crate::abilities::Plan::Zap { item, charges, .. } = &resolved.plan {
            if !drain_refused {
                self.charge_payment_observed(id, *item, *charges);
            }
        }
        match resolved.plan.work() {
            Work::Escape { .. } => unreachable!("Escape has a distinct atomic completion"),
            Work::Respec { .. } => unreachable!("respec has a distinct atomic completion"),
            Work::UseAbility { .. } => {
                let used_at = self.actors[&id].location;
                if let Some(ray) = resolved.plan.as_ray() {
                    self.resolve_prepared_ray(&resolved)?;
                    self.emit_ability_sound(id, used_at, &ray.ability)?;
                    self.push_event(
                        CombatEvent::SequenceEnded {
                            actor: id,
                            intention: resolved.intention,
                            reason: SequenceEnd::Completed,
                        },
                        None,
                    )?;
                    return Ok(PreparationStep::NextActor);
                }
                let plan = resolved
                    .plan
                    .as_ability()
                    .ok_or(GameError::Rule(crate::abilities::RuleError::InvalidPlan))?;
                let index = resolved
                    .next_strike()
                    .ok_or(GameError::Rule(crate::abilities::RuleError::InvalidPlan))?;
                let expected = resolved.progress.advanced();
                let mut progress = expected;
                let outcome =
                    self.resolve_strike(plan, index, resolved.intention, &mut progress)?;
                if next.is_some() && progress != expected {
                    let mut update = self.actor_outcome(id)?;
                    if let Some(pending) = update.state.pending.as_mut().filter(|pending| {
                        pending.plan == resolved.plan
                            && pending.intention == resolved.intention
                            && pending.origin == resolved.origin
                            && pending.progress == expected
                    }) {
                        // Publish only history. Effects may have suspended or retired
                        // the paid tail; never reinstall a stale preparation clone.
                        pending.progress = progress;
                        self.apply_outcome(update)?;
                    }
                }
                self.finish_combat_diagnostic(diagnostic, outcome);
                if !resolved.has_prefix() {
                    self.emit_ability_sound(id, used_at, &plan.ability)?;
                }
                if next.is_none() {
                    self.push_event(
                        CombatEvent::SequenceEnded {
                            actor: id,
                            intention: resolved.intention,
                            reason: SequenceEnd::Completed,
                        },
                        None,
                    )?;
                }
            }
            Work::Zap { .. } => {
                if drain_refused {
                    self.push_event(
                        CombatEvent::ItemRefused {
                            actor: id,
                            work: resolved.plan.work(),
                            intention: resolved.intention,
                            reason: crate::ItemRefusal::TooWeak,
                        },
                        None,
                    )?;
                    return Ok(PreparationStep::NextActor);
                }
                let crate::abilities::Plan::Zap {
                    charges, discovery, ..
                } = &resolved.plan
                else {
                    unreachable!("zap owns captured device delivery")
                };
                let launched = *charges > 0;
                // Only a charged room-light device needs a before/after optical
                // comparison. This is presentation evidence, not a success or
                // identity test, and lives only across the synchronous release.
                let before_light = (launched
                    && resolved
                        .plan
                        .on_success()
                        .contains(&PlannedEffect::RoomLight)
                    && self.actor_perception(id).is_some_and(|senses| senses.sight))
                .then(|| {
                    self.scene_snapshot_shared(id)
                        .ok()
                        .map(|scene| (self.world.clone(), scene))
                })
                .flatten();
                // This witness exists only across this synchronous release.
                // It cannot identify a blocked change on a later return.
                let discernible =
                    if launched && *discovery == crate::ItemDiscovery::DiscernibleEffect {
                        Some(self.capture_discernible_device_release(id)?)
                    } else {
                        None
                    };
                let self_outcome = if launched {
                    if let Some(ray) = resolved.plan.as_ray() {
                        let used_at = self.actors[&id].location;
                        self.resolve_prepared_ray(&resolved)?;
                        self.emit_ability_sound(id, used_at, &ray.ability)?;
                        None
                    } else {
                        // The shared charge transaction is already settled.
                        // Resolve only the captured item payload, never a new
                        // generic ability or a newly inferred target/aim.
                        Some(self.resolve_consumed_item(&resolved)?)
                    }
                } else {
                    None
                };
                let change = discernible.as_ref().and_then(|witness| {
                    if let Some(completion) = &self_outcome {
                        (completion.identifies()
                            && completion.outcome.effects.iter().any(|effect| {
                                matches!(
                                    effect,
                                    crate::abilities::ResolvedEffect::BalefulPolymorph {
                                        changed: true,
                                        ..
                                    }
                                )
                            }))
                        .then_some(DiscerniblePolymorph::OwnBody)
                    } else {
                        self.discernible_device_release(id, resolved.intention, witness)
                    }
                });
                let sees_new_light = before_light.is_some_and(|(world, scene)| {
                    self_outcome.as_ref().is_some_and(|completion| {
                        completion
                            .outcome
                            .effects
                            .contains(&ResolvedEffect::RoomLight { changed: true })
                    }) && self.scene_snapshot_shared(id).is_ok_and(|after| {
                        after.reveals_new_ambient_light(&scene, &world, &self.world)
                    })
                });
                self.finish_item_work(
                    id,
                    &resolved.plan,
                    resolved.intention,
                    launched && (*discovery == crate::ItemDiscovery::OnUse || change.is_some()),
                    source,
                )?;
                if sees_new_light {
                    self.perceive(id, Perceived::RoomLit);
                }
                if change == Some(DiscerniblePolymorph::VisibleFigure)
                    && discernible
                        .as_ref()
                        .is_some_and(|witness| witness.reliable_sight)
                {
                    self.perceive(id, Perceived::FigureChanged);
                }
            }
            Work::Read { .. }
                if matches!(
                    &resolved.plan,
                    crate::abilities::Plan::Read {
                        control: Some(_),
                        ..
                    }
                ) =>
            {
                let crate::abilities::Plan::Read {
                    control: Some(control),
                    discovery,
                    ..
                } = &resolved.plan
                else {
                    unreachable!("control read")
                };
                let effective = self.resolve_control_read(id, control, source_cursed)?;
                self.finish_item_work(
                    id,
                    &resolved.plan,
                    resolved.intention,
                    *discovery == crate::ItemDiscovery::OnUse
                        || (effective && *discovery == crate::ItemDiscovery::SelfEffect),
                    source,
                )?;
            }
            Work::Read { .. }
                if matches!(
                    &resolved.plan,
                    crate::abilities::Plan::Read {
                        identify: Some(_),
                        ..
                    }
                ) =>
            {
                self.finish_item_work(id, &resolved.plan, resolved.intention, true, source)?;
                let crate::abilities::Plan::Read {
                    identify: Some(classes),
                    ..
                } = &resolved.plan
                else {
                    unreachable!("identify source")
                };
                if self.alive(id) {
                    let mut outcome = self.actor_outcome(id)?;
                    if outcome.state.identification.is_some() {
                        return Err(GameError::ItemUnavailable);
                    }
                    outcome.state.identification = Some(crate::magic_items::IdentificationChoice {
                        choice: resolved.origin.ok_or(GameError::ItemUnavailable)?,
                        classes: classes.clone(),
                    });
                    self.apply_outcome(outcome)?;
                }
            }
            Work::Drink { .. } if resolved.plan.on_success().is_empty() => {
                self.finish_item_work(id, &resolved.plan, resolved.intention, false, source)?;
            }
            Work::Read { .. } | Work::Drink { .. } | Work::Eat { .. } => {
                // A removed condition does not prove usable sight was restored:
                // another source can still suppress it. Read effective sight
                // around the committed self-effect, without projecting a scene.
                let could_restore_sight =
                    matches!(resolved.plan, crate::abilities::Plan::Drink { .. })
                        && resolved
                            .plan
                            .on_success()
                            .iter()
                            .any(|effect| matches!(effect, PlannedEffect::RemoveCondition { .. }))
                        && self
                            .creature(id)
                            .is_some_and(|owner| !owner.derived().perception.sight);
                let outcome = self.resolve_consumed_item(&resolved)?;
                let restored_sight = could_restore_sight
                    && outcome.outcome.actor == id
                    && outcome.outcome.target == id
                    && outcome
                        .outcome
                        .effects
                        .iter()
                        .any(|effect| matches!(effect, ResolvedEffect::RemoveCondition { .. }))
                    && self
                        .creature(id)
                        .is_some_and(|owner| owner.derived().perception.sight);
                self.finish_item_work(
                    id,
                    &resolved.plan,
                    resolved.intention,
                    matches!(
                        &resolved.plan,
                        crate::abilities::Plan::Read {
                            discovery: crate::ItemDiscovery::OnUse,
                            ..
                        } | crate::abilities::Plan::Drink {
                            discovery: crate::ItemDiscovery::OnUse,
                            ..
                        }
                    ) || (outcome.identifies()
                        && (!matches!(&resolved.plan, crate::abilities::Plan::Read { .. })
                            || self.discerns_read_effect(id, &outcome.outcome))
                        && !matches!(
                            &resolved.plan,
                            crate::abilities::Plan::Read {
                                discovery: crate::ItemDiscovery::Never,
                                ..
                            } | crate::abilities::Plan::Drink {
                                discovery: crate::ItemDiscovery::Never,
                                ..
                            }
                        )),
                    source,
                )?;
                if matches!(&resolved.plan, crate::abilities::Plan::Read { .. }) {
                    self.perceive_read_effects(id, &outcome.outcome)?;
                } else if let Some(before) = strength_before {
                    self.perceive_strength_dose(id, before, &outcome.outcome);
                } else if restored_sight {
                    self.perceive(id, Perceived::SightReturned);
                }
            }
            Work::Equip { .. }
            | Work::Unequip { .. }
            | Work::Ignite { .. }
            | Work::Extinguish { .. } => {
                self.finish_item_work(id, &resolved.plan, resolved.intention, false, source)?;
            }
        }
        if next.is_none() || self.run_outcome().terminal {
            return Ok(PreparationStep::NextActor);
        }
        Ok(PreparationStep::Again)
    }

    fn perceive_strength_dose(
        &mut self,
        actor: crate::ActorId,
        before: u16,
        result: &crate::abilities::Outcome,
    ) {
        // The sole self-target payload tells us a zero receipt is a true
        // no-op, not an effect the drinker happened to miss.
        let [ResolvedEffect::RestoreAttribute {
            attribute: Attribute::Strength,
            amount,
        }] = result.effects.as_slice()
        else {
            return;
        };
        if result.actor != actor || result.target != actor {
            return;
        }
        let cue = if *amount == 0 {
            Some(Perceived::NothingHappened)
        } else {
            // A lost-point refund can be masked by a derived modifier.
            // Felt recovery requires a change and needs no visual evidence.
            self.creature(actor)
                .is_some_and(|owner| owner.derived().attributes.get(Attribute::Strength) > before)
                .then_some(Perceived::StrengthReturned)
        };
        if let Some(cue) = cue {
            self.perceive(actor, cue);
        }
    }
}

/// What one actor's preparation loop does after a strike boundary.
enum PreparationStep {
    /// Check this actor's preparation again at the same instant.
    Again,
    /// This actor is done for now, and its check changed nothing.
    Unchanged,
    /// This actor is done for now, possibly having changed the game.
    NextActor,
    /// Stop resolving preparations: a region transition is pending.
    Stop,
}

/// What visiting one actor's preparation did.
enum PreparationVisit {
    /// Nothing changed: the actor has no work to resolve now.
    Unchanged,
    /// The visit may have changed anything, or found a region transition
    /// pending.
    Changed,
}

/// Event-time visual eligibility, never a saved identity or selected-form receipt.
struct DiscernibleDeviceRelease {
    first_event: usize,
    visible: std::collections::BTreeSet<crate::ActorId>,
    reliable_sight: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiscerniblePolymorph {
    OwnBody,
    VisibleFigure,
}
impl Game {
    fn capture_discernible_device_release(
        &self,
        actor: crate::ActorId,
    ) -> Result<DiscernibleDeviceRelease, GameError> {
        let (_, sight) = self.scene_snapshot(actor)?;
        let visible = self
            .actors
            .keys()
            .copied()
            .filter(|target| {
                *target == actor || self.actor_visible_in_sight(actor, *target, &sight)
            })
            .collect();
        Ok(DiscernibleDeviceRelease {
            first_event: self.event_log.len(),
            visible,
            reliable_sight: self
                .projected_hallucination(actor)
                .is_ok_and(|hallucination| hallucination.is_none()),
        })
    }
    fn discernible_device_release(
        &self,
        actor: crate::ActorId,
        intention: Option<crate::IntentionId>,
        witness: &DiscernibleDeviceRelease,
    ) -> Option<DiscerniblePolymorph> {
        self.event_log[witness.first_event..]
            .iter()
            .find_map(|event| {
                let CombatEvent::Resolved { outcome, .. } = event else {
                    return None;
                };
                // Use the committed outcome, never the pure resolver's provisional
                // selected form. Unfit, resisted, missed and unsupported bodies do
                // not become successful identification witnesses.
                (outcome.actor == actor
                    && outcome.intention == intention
                    && witness.visible.contains(&outcome.target)
                    && outcome.effects.iter().any(|effect| {
                        matches!(
                            effect,
                            crate::abilities::ResolvedEffect::BalefulPolymorph {
                                changed: true,
                                ..
                            }
                        )
                    }))
                .then_some(if outcome.target == actor {
                    DiscerniblePolymorph::OwnBody
                } else {
                    DiscerniblePolymorph::VisibleFigure
                })
            })
    }
}

/// Queue the next strike of resolved work, or start its recovery when it has
/// no further strike. Returns the next strike's index and gap, if any.
fn schedule_after_strike(
    resolved: &crate::combat::Preparation,
    completion: &mut crate::lifecycle::ActorOutcome,
    due: u64,
) -> Result<Option<(usize, u64)>, GameError> {
    let next = resolved.next_strike().and_then(|index| {
        resolved.plan.as_ability().and_then(|plan| {
            plan.strikes
                .get(index + 1)
                .map(|strike| (index + 1, strike.offset - plan.strikes[index].offset))
        })
    });
    if let Some((_, gap)) = next {
        let mut pending = resolved.clone();
        pending.hold = None;
        pending.progress = resolved.progress.advanced();
        pending.remaining = gap;
        pending.started = due;
        completion.state.pending = Some(pending);
        completion.state.ready_at = due
            .checked_add(gap)
            .ok_or(GameError::Schedule(ScheduleError::TimeExhausted))?;
    } else {
        completion.state.ready_at = due
            .checked_add(resolved.plan.recovery())
            .ok_or(GameError::Schedule(ScheduleError::TimeExhausted))?;
    }
    Ok(next)
}

#[cfg(test)]
mod discernible_device_tests {
    use super::*;
    use crate::abilities::{AttemptedParticipation, Outcome, OutcomeStatus, ResolvedEffect};
    use crate::content_ids::BodyFormId;
    use std::num::NonZeroU64;
    #[test]
    fn release_witness_is_immediate_visual_changed_only_and_survives_fatal_result() {
        let mut game = Game::two_room_in_stone(42, crate::test_creatures::content());
        let at = tor_world::Location {
            region: tor_world::RegionId(1),
            position: tor_world::Position { x: 1, y: 1, z: 0 },
        };
        let actor = game.spawn_actor(at, NonZeroU64::new(100).unwrap()).unwrap();
        let mut target_at = at;
        target_at.position.x += 1;
        let target = game
            .spawn_actor(target_at, NonZeroU64::new(100).unwrap())
            .unwrap();
        game.configure_creature(
            target,
            crate::CreatureIdentity {
                corpse_identity: "item.corpse.test.target".parse().unwrap(),
                name: "target".into(),
                faction: "fixture".into(),
            },
            crate::test_creatures::build(crate::test_creatures::species()),
        )
        .unwrap();
        game.world.set_region_light(at.region, true).unwrap();
        let witness = game.capture_discernible_device_release(actor).unwrap();
        assert!(witness.visible.contains(&target));
        let mut outcome = Outcome {
            actor,
            target,
            ability: None,
            intention: None,
            result: OutcomeStatus::Unaffected,
            check: None,
            resistance: None,
            participation: AttemptedParticipation::target(),
            target_rider_participated: false,
            effects: vec![ResolvedEffect::BalefulPolymorph {
                form: Some(BodyFormId::new("private_form").unwrap()),
                changed: false,
            }],
        };
        // These are synthetic committed receipts, not raw unchecked history:
        // keep canonical effect status and the abilityless public-source contract.
        let publish = |game: &mut Game, outcome: Outcome| {
            assert!(outcome.valid(), "positive committed-receipt fixture");
            let origin = game.capture_event_origin(outcome.actor, outcome.target);
            game.push_event(
                CombatEvent::Resolved {
                    outcome,
                    strike: None,
                    source_disclosure: crate::event_history::SourceAbilityDisclosure::Public,
                    contact_cue: None,
                    unavailable_reason: None,
                },
                Some(origin),
            )
            .unwrap();
        };
        publish(&mut game, outcome.clone());
        assert!(
            game.discernible_device_release(actor, None, &witness)
                .is_none(),
            "blocked form is private, not discovery"
        );
        outcome.effects.clear();
        outcome.result = OutcomeStatus::Unaffected;
        publish(&mut game, outcome.clone());
        assert!(game
            .discernible_device_release(actor, None, &witness)
            .is_none());
        outcome.result = OutcomeStatus::Applied;
        outcome.effects = vec![ResolvedEffect::BalefulPolymorph {
            form: Some(BodyFormId::new("private_form").unwrap()),
            changed: true,
        }];
        publish(&mut game, outcome.clone());
        assert!(game
            .discernible_device_release(actor, None, &witness)
            .is_some());
        crate::test_creatures::injure(&mut game, target, 1000).unwrap();
        assert!(!game.alive(target));
        assert_eq!(
            game.discernible_device_release(actor, None, &witness),
            Some(DiscerniblePolymorph::VisibleFigure),
            "visible fatal transformation is still discernible"
        );
        let later = game.capture_discernible_device_release(actor).unwrap();
        assert!(
            game.discernible_device_release(actor, None, &later)
                .is_none(),
            "never rediscover from prior history"
        );
        let unseen = DiscernibleDeviceRelease {
            first_event: 0,
            visible: [actor].into_iter().collect(),
            reliable_sight: true,
        };
        assert!(
            game.discernible_device_release(actor, None, &unseen)
                .is_none(),
            "unseen changed form grants no identity"
        );
        outcome.target = actor;
        publish(&mut game, outcome);
        assert_eq!(
            game.discernible_device_release(actor, None, &later),
            Some(DiscerniblePolymorph::OwnBody),
            "self owns its immediate change witness"
        );
    }
}
