//! Internal action boundary shared by every actor and command source.
//!
//! Validation is read-only and includes recovery-time overflow checks. Effects
//! and scheduling run immediately afterward, with no callback, yield, or external
//! mutation between them. A prepared action is transient, never a saved job or a
//! client-visible promise. Persisted attack progress revalidates at each boundary.

use crate::{Action, ActionOutcome, ActorId, Game, GameError, ItemId, OutcomeKind};

use crate::item_transfer::MAX_TRANSFER_ITEMS;

/// Valid only inside uninterrupted ordinary or queued AI action execution.
/// Kept private so callers cannot retain an action across world changes.
struct PreparedAction {
    intention: Option<crate::IntentionId>,
    human_operands: Option<crate::HumanOperandBinding>,
    actor: ActorId,
    at_tick: u64,
    kind: OutcomeKind,
    new_orientation: u8,
    ordinary_movement: Option<tor_world::Direction>,
    squeeze_dc: Option<i32>,
    requested_destination: Option<(tor_world::Location, u8)>,
    bear_trap_struggle: bool,
    stair_landings: Vec<(tor_world::Location, u8)>,
    touches: Vec<ActorId>,
    ready_at: u64,
    plan: Option<crate::abilities::Plan>,
    transfer: Option<crate::items::PreparedTransfer>,
    transfer_tail: Vec<TransferStock>,
}

#[derive(Clone, Copy)]
struct TransferStock {
    item: ItemId,
    quantity: Option<u64>,
    recovery_only: bool,
}

impl TransferStock {
    fn prepare(
        self,
        game: &Game,
        actor: ActorId,
        taking: bool,
    ) -> Result<crate::items::PreparedTransfer, GameError> {
        game.prepare_transfer(actor, self.item, self.quantity, taking)
            .map(|transfer| transfer.with_recovery_only(self.recovery_only))
    }
}

/// Fresh actions never inherit paused respec progress. Only the separately
/// validated ResumePreparation queue variant enters through the resume boundary.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionEntry {
    Fresh,
    Travel(tor_world::Location),
    ReplayFailed,
    ResumePreparation,
}

fn validate_additional_transfers(
    first: &OutcomeKind,
    additional: &[TransferStock],
) -> Result<(), GameError> {
    if additional.is_empty() {
        return Ok(());
    }
    if additional.len() >= MAX_TRANSFER_ITEMS {
        return Err(GameError::InvalidQuantity);
    }
    let (OutcomeKind::Taken { item, .. }
    | OutcomeKind::Dropped { item, .. }
    | OutcomeKind::Crumbled { item, .. }) = first
    else {
        return Err(GameError::ItemUnavailable);
    };
    let mut seen = std::collections::BTreeSet::from([*item]);
    for &TransferStock { item, quantity, .. } in additional {
        if quantity == Some(0) {
            return Err(GameError::InvalidQuantity);
        }
        if !seen.insert(item) {
            return Err(GameError::ItemUnavailable);
        }
    }
    Ok(())
}

impl PreparedAction {
    fn validate_movement_context(
        &self,
        actor: &crate::Actor,
        context: Option<crate::MovementContext>,
    ) -> Result<(), GameError> {
        if let Some(context) = context {
            let matches = if let Some((to, orientation)) = self.requested_destination {
                context.matches(actor.location, actor.orientation, to, orientation)
            } else {
                match self.kind {
                    OutcomeKind::Moved { from, to } => {
                        context.matches(from, actor.orientation, to, self.new_orientation)
                    }
                    _ => self
                        .plan
                        .as_ref()
                        .and_then(|plan| plan.as_ability())
                        .and_then(|plan| plan.step)
                        .is_some_and(|step| step.context == context),
                }
            };
            if !matches {
                return Err(GameError::InvalidLocation);
            }
        }
        Ok(())
    }
}

/// Which AI actions a unit test makes the simulation refuse.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum RefusedAiActions {
    None,
    AllButWait,
    All,
}
#[cfg(test)]
impl RefusedAiActions {
    fn refuses(self, action: &Action) -> bool {
        self == Self::All || (self == Self::AllButWait && *action != Action::Wait)
    }
}
#[cfg(test)]
thread_local! {
    pub(crate) static REFUSED_AI_ACTIONS: std::cell::Cell<RefusedAiActions> =
        const { std::cell::Cell::new(RefusedAiActions::None) };
}

impl Game {
    /// Apply one valid action atomically. Invalid original requests are free;
    /// a confused stay or obstructed sample pays the validated movement cost.
    /// Immediate actions apply effects before recovery; attacks commit
    /// wind-up progress. Recovery is not partially completed work and cannot resume.
    ///
    /// This low-level API does not issue an intention identity. Resource-paid
    /// abilities and finite-item work (including Drink) require `admit_intention`
    /// followed by `execute_next_intention`; direct attempts reject atomically.
    pub fn act(&mut self, id: ActorId, action: Action) -> Result<ActionOutcome, GameError> {
        self.act_with_intention(id, action, None)
    }

    pub(crate) fn act_with_intention(
        &mut self,
        id: ActorId,
        action: Action,
        intention: Option<crate::IntentionId>,
    ) -> Result<ActionOutcome, GameError> {
        self.act_with_context(id, action, intention, None, true)
    }

    pub(crate) fn act_with_context(
        &mut self,
        id: ActorId,
        action: Action,
        intention: Option<crate::IntentionId>,
        movement_context: Option<crate::MovementContext>,
        allow_stair_fallback: bool,
    ) -> Result<ActionOutcome, GameError> {
        let entry = if allow_stair_fallback {
            ActionEntry::Fresh
        } else {
            ActionEntry::ReplayFailed
        };
        self.act_at_entry(id, action, intention, movement_context, entry)
    }

    pub(crate) fn resume_preparation_with_intention(
        &mut self,
        id: ActorId,
        work: crate::Work,
        intention: crate::IntentionId,
    ) -> Result<ActionOutcome, GameError> {
        if self.is_ai(id)
            || !self.preparation(id).is_some_and(|pending| {
                pending.intention == Some(intention)
                    && pending.plan.work() == work
                    && !pending.active
            })
        {
            return Err(GameError::Schedule(crate::ScheduleError::InvalidIntention));
        }
        self.act_at_entry(
            id,
            work.action(),
            Some(intention),
            None,
            ActionEntry::ResumePreparation,
        )
    }

    fn act_at_entry(
        &mut self,
        id: ActorId,
        action: Action,
        intention: Option<crate::IntentionId>,
        movement_context: Option<crate::MovementContext>,
        entry: ActionEntry,
    ) -> Result<ActionOutcome, GameError> {
        let decision = self.choose_executable_ai(id)?;
        if decision
            .as_ref()
            .is_some_and(|decision| decision.action != action)
        {
            return Err(GameError::Rule(crate::abilities::RuleError::InvalidPlan));
        }
        let (ai, plan, numeric_budget_refusal, enter_lair_sleep) =
            decision.map_or((None, None, false, false), |decision| {
                (
                    Some((decision.ai, decision.behavior)),
                    decision.plan,
                    decision.numeric_budget_refusal,
                    decision.enter_lair_sleep,
                )
            });
        if self.chosen_ai_escape(id, &action, ai.as_ref().map(|(ai, _)| ai)) {
            if self.next_actor() != Some(id) {
                return Err(GameError::NotActorsTurn);
            }
            let Action::Move(direction) = action else {
                unreachable!("chosen escape")
            };
            let old = self
                .preparation(id)
                .expect("chosen escape prefix")
                .intention;
            return self.cancel_preparation_with_step(id, old, direction, movement_context, ai);
        }
        let mut prepared = self.prepare_action(id, action, plan, entry)?;
        if let Some(queued) = self.pending_intention(id).filter(|queued| {
            Some(queued.id) == intention
                && queued.origin == crate::IntentionOrigin::Human
                && matches!(queued.work, crate::IntentionWork::Action(_))
        }) {
            prepared.human_operands = Some(
                queued
                    .human_operands
                    .clone()
                    .ok_or(GameError::Schedule(crate::ScheduleError::InvalidIntention))?,
            );
        }
        prepared.validate_movement_context(&self.actors[&id], movement_context)?;
        self.bind_preparation_owner(&mut prepared, intention)?;
        let outcome = self.commit_action(prepared, ai, enter_lair_sleep)?;
        self.record_projectile_numeric_refusal(id, numeric_budget_refusal);
        Ok(outcome)
    }

    /// Choose and execute an admitted AI decision in one uninterrupted call.
    /// Every paid preparation receives its issued admission identity. Replay
    /// validates recorded actions through the same ordinary action boundary.
    ///
    /// A refused action spends no time and changes nothing, so the same actor
    /// would choose it again forever. The actor waits instead, which keeps the
    /// clock moving. Only a turn that cannot even wait is refused.
    /// Verifying a recorded failure keeps the rule it was recorded under.
    pub(crate) fn act_ai_with_intention(
        &mut self,
        id: ActorId,
        intention: crate::IntentionId,
    ) -> Result<(Action, ActionOutcome), GameError> {
        if self.next_actor() != Some(id) {
            return Err(GameError::NotActorsTurn);
        }
        let ordinary_scenes = crate::diagnostics::work_counts().ordinary_scenes;
        let decision = self
            .choose_executable_ai(id)?
            .ok_or(GameError::Rule(crate::abilities::RuleError::InvalidPlan))?;
        if self.replaying_intention_failure || decision.action == Action::Wait {
            return self.execute_ai_decision(id, intention, decision, ordinary_scenes);
        }
        self.execute_ai_decision(id, intention, decision, ordinary_scenes)
            .or_else(|refusal| {
                // The refusal changed nothing, so this is the same decision.
                let mut wait = self.choose_executable_ai(id)?.ok_or(refusal)?;
                wait.action = Action::Wait;
                wait.plan = None;
                wait.numeric_budget_refusal = false;
                wait.enter_lair_sleep = false;
                wait.blocked = true;
                wait.tactic = None;
                self.execute_ai_decision(id, intention, wait, ordinary_scenes)
                    .map_err(|_| refusal)
            })
    }

    fn execute_ai_decision(
        &mut self,
        id: ActorId,
        intention: crate::IntentionId,
        decision: crate::ai::AiDecision,
        ordinary_scenes: usize,
    ) -> Result<(Action, ActionOutcome), GameError> {
        #[cfg(test)]
        if REFUSED_AI_ACTIONS.with(|refused| refused.get().refuses(&decision.action)) {
            return Err(GameError::InvalidLocation);
        }
        let crate::ai::AiDecision {
            action,
            ai,
            behavior,
            plan,
            numeric_budget_refusal,
            enter_lair_sleep,
            blocked,
            tactic,
        } = decision;
        let committed = self.classify_ai_decision(id, &action, &ai, &behavior, blocked, tactic);
        if self.chosen_ai_escape(id, &action, Some(&ai)) {
            let Action::Move(direction) = action else {
                unreachable!("chosen escape")
            };
            let old = self
                .preparation(id)
                .expect("chosen escape prefix")
                .intention;
            crate::diagnostics::ai_precommit_ordinary_scenes(
                crate::diagnostics::work_counts().ordinary_scenes - ordinary_scenes,
            );
            let outcome =
                self.cancel_preparation_with_step(id, old, direction, None, Some((ai, behavior)))?;
            crate::diagnostics::ai_committed(committed);
            return Ok((action, outcome));
        }
        let mut prepared = self.prepare_action(id, action.clone(), plan, ActionEntry::Fresh)?;
        self.bind_preparation_owner(&mut prepared, Some(intention))?;
        crate::diagnostics::ai_precommit_ordinary_scenes(
            crate::diagnostics::work_counts().ordinary_scenes - ordinary_scenes,
        );
        let outcome = self.commit_action(prepared, Some((ai, behavior)), enter_lair_sleep)?;
        self.record_projectile_numeric_refusal(id, numeric_budget_refusal);
        crate::diagnostics::ai_committed(committed);
        Ok((action, outcome))
    }

    /// Classify a chosen decision for the behavior counts, comparing the
    /// proposed state with the actor's current one. Nothing here is a
    /// decision input.
    fn classify_ai_decision(
        &self,
        id: ActorId,
        action: &Action,
        ai: &crate::ai::Ai,
        behavior: &crate::behavior::Behavior,
        blocked: bool,
        tactic: Option<crate::diagnostics::Tactic>,
    ) -> crate::diagnostics::AiCommitted {
        use crate::ai::State;
        let was_flee = self
            .combat
            .ai
            .get(&id)
            .is_some_and(|current| current.state == State::Flee);
        let engaged = self
            .actors
            .get(&id)
            .and_then(|actor| actor.engagement_at(self.actor_clock(id)));
        let was_engaged = engaged.is_some();
        let flee_percent = self
            .combat
            .ai
            .get(&id)
            .map_or(0, |ai| ai.profile.flee_percent);
        let morale_flight = ai.state == State::Flee
            && self.forced_flee_location(id).is_none()
            && behavior.fright_at(self.actor_clock(id)).is_none()
            && self.health(id).is_some_and(|(hp, max)| {
                !(self.scenario_capabilities().low_health_flight
                    && crate::ai::low_health(hp, max, flee_percent))
            });
        crate::diagnostics::AiCommitted {
            attack: ai.state == State::Attack,
            flee: ai.state == State::Flee,
            ability: matches!(action, Action::UseAbility { .. }),
            moved: matches!(action, Action::Move(_)),
            waited: matches!(action, Action::Wait),
            blocked,
            escaped: was_flee && ai.state != State::Flee,
            engagement_started: !was_engaged && behavior.engagement.is_some(),
            target_changed: engaged
                .zip(behavior.engagement)
                .is_some_and(|(before, after)| {
                    (before.target, before.reference) != (after.target, after.reference)
                }),
            morale_flight,
            tactic,
        }
    }

    /// Execution-only contention gate. The public decision preview sees physical
    /// candidates; a failed finite preflight changes nothing. An ordinary Wait
    /// is then validated and recorded through the same action boundary. Replay
    /// repeats this exact gate before comparing the recorded action.
    fn choose_executable_ai(
        &self,
        actor: ActorId,
    ) -> Result<Option<crate::ai::AiDecision>, GameError> {
        let _diagnostic_span = crate::diagnostics::spans::span("ai_choice");
        let Some(mut decision) = self.choose_ai(actor) else {
            return Ok(None);
        };
        if self.condition_blocks_action(actor, &decision.action) {
            decision.action = Action::Wait;
            decision.plan = None;
            decision.enter_lair_sleep = false;
            return Ok(Some(decision));
        }
        if decision.plan.is_none() {
            if let Action::UseAbility {
                id,
                invocation,
                supplies,
            } = &decision.action
            {
                if matches!(
                    invocation.aim,
                    crate::abilities::AbilityAim::DirectionalProjectile { .. }
                        | crate::abilities::AbilityAim::CellProjectile { .. }
                ) {
                    // This is the one request already selected from disclosed
                    // structure. Never probe another unknown item after refusal.
                    match self.ability_plan_with_supplies(actor, id, *invocation, supplies.clone())
                    {
                        Ok(plan) => decision.plan = Some(plan),
                        Err(GameError::Rule(crate::abilities::RuleError::NumericBudget)) => {
                            decision.action = Action::Wait;
                            decision.numeric_budget_refusal = true;
                        }
                        Err(error) => return Err(error),
                    }
                }
            }
        }
        let unavailable = if let Some(plan) = decision
            .plan
            .as_ref()
            .filter(|plan| plan.needs_item_payment())
        {
            let resuming = self
                .preparation(actor)
                .is_some_and(|pending| pending.plan == *plan);
            !resuming && self.item_allocation(plan) == Err(GameError::ItemUnavailable)
        } else if let Action::SetDoor { door, open: false } = decision.action {
            self.ai_door_close_obstructed(door)
        } else if let Action::Take { item, quantity } = &decision.action {
            // Loot selection sees physical items only. A privately held source
            // may be temporarily unavailable at this actual execution boundary.
            // Overflow and other invariant errors are never converted to Wait.
            self.prepare_transfer(actor, *item, *quantity, true) == Err(GameError::ItemUnavailable)
        } else {
            false
        };
        if unavailable {
            decision.action = Action::Wait;
            decision.plan = None;
            decision.enter_lair_sleep = false;
        }
        Ok(Some(decision))
    }

    /// A fleeing creature closes only a door with no disclosed body in it;
    /// something it cannot perceive may still block the door here, and the
    /// choice then becomes a Wait.
    pub(crate) fn ai_door_close_obstructed(&self, door: u64) -> bool {
        self.world.door_location(door).is_some_and(|location| {
            self.world
                .door(location)
                .is_some_and(|current| self.door_obstructed(location, current.height))
        })
    }

    fn record_projectile_numeric_refusal(&mut self, actor: ActorId, refused: bool) {
        if refused {
            self.record_survival(
                actor,
                &crate::survival_diagnostics::SurvivalFlows {
                    projectile_numeric_budget_refusals: 1,
                    ..Default::default()
                },
            );
        }
    }

    fn chosen_ai_escape(
        &self,
        actor: ActorId,
        action: &Action,
        ai: Option<&crate::ai::Ai>,
    ) -> bool {
        matches!(action, Action::Move(_))
            && ai.is_some_and(|ai| ai.state == crate::ai::State::Flee)
            && self
                .preparation(actor)
                .is_some_and(|pending| !pending.active && pending.has_prefix())
    }

    fn commit_action(
        &mut self,
        mut prepared: PreparedAction,
        ai: Option<(crate::ai::Ai, crate::behavior::Behavior)>,
        enter_lair_sleep: bool,
    ) -> Result<ActionOutcome, GameError> {
        let tail = std::mem::take(&mut prepared.transfer_tail);
        let (mut action, additional) =
            self.commit_action_with_transfers(prepared, ai, enter_lair_sleep, &tail)?;
        action.additional_transfers = additional;
        Ok(action)
    }

    /// The first row fixes the ordinary action cost. Validate each additional
    /// row against the same unpublished transaction, not the original stacks.
    fn commit_action_with_transfers(
        &mut self,
        mut prepared: PreparedAction,
        ai: Option<(crate::ai::Ai, crate::behavior::Behavior)>,
        enter_lair_sleep: bool,
        additional: &[TransferStock],
    ) -> Result<(ActionOutcome, Vec<OutcomeKind>), GameError> {
        let _diagnostic_span = crate::diagnostics::spans::span("commit_action");
        validate_additional_transfers(&prepared.kind, additional)?;
        let mut candidate = self.clone();
        candidate.initialize_discovery()?;
        let id = prepared.actor;
        candidate.begin_action_boundary(id)?;
        candidate.redirect_confused_movement(&mut prepared);
        candidate.check_plane_glide(&mut prepared)?;
        candidate.check_diagonal_squeeze(&mut prepared)?;
        candidate.select_stair_landing(&mut prepared);
        candidate.on_action_committed()?;
        if let Some(binding) = &prepared.human_operands {
            candidate.validate_human_operands(id, prepared.plan.as_ref(), binding)?;
        }
        let mut additional_outcomes = Vec::with_capacity(additional.len());
        candidate.apply_action_effect(&prepared, additional, &mut additional_outcomes)?;
        let mut shout = false;
        if let Some((ai, behavior)) = ai {
            let was_engaged = candidate.install_ai_decision(id, ai, behavior)?;
            candidate.reconcile_recovery_contexts()?;
            shout = !was_engaged
                && candidate.engaged(id)
                && candidate.actors[&id]
                    .behavior_policy()
                    .is_some_and(|policy| policy.alarm);
        }
        if enter_lair_sleep {
            candidate.commit_lair_sleep(id)?;
        }
        candidate.sync_actor_lifecycle(id)?;
        candidate.emit_action_sounds(id, &prepared.kind, &additional_outcomes, shout)?;
        let outcome = candidate.finish_action(prepared, &additional_outcomes)?;
        candidate.reconcile_passive_discovery()?;
        candidate.reconcile_awareness()?;
        candidate.reconcile_control_contacts()?;
        candidate.settle_aggravation()?;
        candidate.settle_periodic_searches()?;
        candidate.seal_participant_events()?;
        candidate.commit_settled();
        *self = candidate;
        Ok((outcome, additional_outcomes))
    }

    /// Install a decided AI state and behavior, noting the hooks the change
    /// means and frightening followers that see their leader take flight. Returns whether the creature was engaged before.
    pub(crate) fn install_ai_decision(
        &mut self,
        id: ActorId,
        ai: crate::ai::Ai,
        behavior: crate::behavior::Behavior,
    ) -> Result<bool, GameError> {
        let actor = self.actors.get(&id).ok_or(GameError::UnknownActor)?;
        let held = actor
            .engagement_at(self.actor_clock(id))
            .map(|entry| entry.target);
        let stored = actor.behavior.engagement.map(|entry| entry.target);
        let after = behavior.engagement.map(|entry| entry.target);
        let starts_fleeing = ai.state == crate::ai::State::Flee
            && self
                .combat
                .ai
                .get(&id)
                .is_none_or(|current| current.state != crate::ai::State::Flee);
        self.combat.ai.insert(id, ai);
        self.install_behavior(id, behavior)?;
        self.note_engagement_change(id, held, stored, after);
        if starts_fleeing {
            let at = self.actors[&id].location;
            self.note_ai_hook(
                crate::scripting::HookKind::Fled,
                id,
                crate::scripting::FactSubject::Fled { at },
            );
            self.witness_flight(id)?;
        }
        Ok(held.is_some())
    }

    /// Whether `id` holds an engagement at its own clock.
    fn engaged(&self, id: ActorId) -> bool {
        self.actors
            .get(&id)
            .is_some_and(|actor| actor.engagement_at(self.actor_clock(id)).is_some())
    }

    /// The sounds a committed action makes: an alarm shout when the actor
    /// first engaged a foe, footsteps into the cell it moved to, a door it
    /// opened or closed, and an item that crumbled as it picked it up. Attacks
    /// and abilities make their sound as they resolve.
    fn emit_action_sounds(
        &mut self,
        id: ActorId,
        kind: &OutcomeKind,
        additional: &[OutcomeKind],
        shout: bool,
    ) -> Result<(), GameError> {
        let Some(actor) = self.actors.get(&id).filter(|actor| actor.alive()) else {
            return Ok(());
        };
        let at = actor.location;
        let silent = actor.moves_silently();
        let loudness = actor.footstep_loudness();
        if shout {
            self.emit_sound(id, at, crate::sound::Sound::Shout)?;
        }
        let crumbled = |kind: &OutcomeKind| matches!(kind, OutcomeKind::Crumbled { .. });
        if crumbled(kind) || additional.iter().any(crumbled) {
            self.emit_sound(id, at, crate::sound::Sound::Crumbling)?;
        }
        match *kind {
            OutcomeKind::Moved { from, to } if to == at && !silent => {
                self.emit_sound(id, to, crate::sound::Sound::Footsteps { loudness, from })
            }
            OutcomeKind::DoorChanged { door, open } => {
                let door_at = self
                    .world
                    .door_location(door)
                    .ok_or(GameError::DoorUnavailable)?;
                self.emit_sound(id, door_at, crate::sound::Sound::Door { open })
            }
            _ => Ok(()),
        }
    }

    fn select_stair_landing(&mut self, prepared: &mut PreparedAction) {
        let choices = &prepared.stair_landings;
        if !choices.is_empty() {
            let index = if choices.len() == 1 {
                0
            } else {
                self.draws
                    .with(crate::DrawOwner::Actor(prepared.actor), |rng| {
                        crate::dice::uniform_below(rng, choices.len() as u64) as usize
                    })
            };
            let (to, orientation) = choices[index];
            let from = self.actors[&prepared.actor].location;
            prepared.kind = OutcomeKind::Moved { from, to };
            prepared.new_orientation = orientation;
        }
    }

    /// Roll a plane movement mode's check for an admitted ordinary move, on
    /// the transaction candidate. A failure spends the move's time and leaves
    /// the actor in place, like a confused stay.
    fn check_plane_glide(&mut self, prepared: &mut PreparedAction) -> Result<(), GameError> {
        if prepared.ordinary_movement.is_none()
            || !matches!(prepared.kind, OutcomeKind::Moved { .. })
        {
            return Ok(());
        }
        let Some(rule) = self.glide_rule(prepared.actor) else {
            return Ok(());
        };
        crate::diagnostics::plane_glide_check();
        if self.creature(prepared.actor).is_none()
            || self.resolve_hazard_skill_check_in_transaction(
                prepared.actor,
                rule.skill,
                rule.dc,
            )?
        {
            return Ok(());
        }
        prepared.kind = OutcomeKind::Waited;
        prepared.new_orientation = self.actors[&prepared.actor].orientation;
        prepared.requested_destination = None;
        prepared.touches.clear();
        Ok(())
    }

    fn check_diagonal_squeeze(&mut self, prepared: &mut PreparedAction) -> Result<(), GameError> {
        let Some(dc) = prepared
            .squeeze_dc
            .filter(|_| matches!(prepared.kind, OutcomeKind::Moved { .. }))
        else {
            return Ok(());
        };
        if self.resolve_hazard_skill_check_in_transaction(
            prepared.actor,
            crate::attributes::Skill::Agility,
            dc,
        )? {
            return Ok(());
        }
        prepared.kind = OutcomeKind::Waited;
        prepared.new_orientation = self.actors[&prepared.actor].orientation;
        prepared.requested_destination = None;
        Ok(())
    }

    /// The original action and its admitted movement context have already been
    /// validated. Draw only on the transaction candidate: any later failure
    /// rolls back the sample together with the movement, time and other effects.
    fn redirect_confused_movement(&mut self, prepared: &mut PreparedAction) {
        use tor_world::Direction;
        let Some(requested) = prepared.ordinary_movement else {
            return;
        };
        if requested.delta().2 != 0 {
            return;
        }
        let actor = &self.actors[&prepared.actor];
        if self
            .world
            .is_stair(actor.location, requested.rotated(actor.orientation))
        {
            return;
        }
        let Some(chance) = actor
            .locomotion()
            .confused
            .filter(|chance| chance.numerator > 0)
        else {
            return;
        };
        let owner = crate::DrawOwner::Actor(prepared.actor);
        if self
            .draws
            .with(owner, |rng| crate::dice::die(rng, chance.denominator))
            > chance.numerator
        {
            return;
        }
        // Fixed row-major actor-local 3x3, including stay. Geometry never changes
        // this distribution, and a blocked sample receives no replacement draw.
        const SAMPLES: [Option<Direction>; 9] = [
            Some(Direction::NorthWest),
            Some(Direction::North),
            Some(Direction::NorthEast),
            Some(Direction::West),
            None,
            Some(Direction::East),
            Some(Direction::SouthWest),
            Some(Direction::South),
            Some(Direction::SouthEast),
        ];
        let selected =
            SAMPLES[usize::from(self.draws.with(owner, |rng| crate::dice::die(rng, 9)) - 1)];
        prepared.touches.clear();
        let actor = &self.actors[&prepared.actor];
        let from = actor.location;
        let orientation = actor.orientation;
        prepared.squeeze_dc = None;
        if let Some(movement) =
            selected.and_then(|direction| self.movement_candidate(prepared.actor, direction, false))
        {
            let (to, orientation) = movement.destination;
            prepared.squeeze_dc = movement.squeeze_dc;
            prepared.kind = OutcomeKind::Moved { from, to };
            prepared.new_orientation = orientation;
        } else {
            prepared.kind = OutcomeKind::Waited;
            prepared.new_orientation = orientation;
            if let Some((_, contacts)) = selected
                .and_then(|direction| self.movement_guise_contacts(prepared.actor, direction))
            {
                prepared.touches = contacts;
            }
        }
        // ready_at retains the requested normal move's cost, including its
        // diagonal cost, even when the sample stays or cannot be traversed.
    }

    /// Shared publication boundary for an ordinary action or one atomic escape.
    pub(crate) fn begin_action_boundary(&mut self, actor: ActorId) -> Result<(), GameError> {
        if !self.host_region_continuation {
            self.begin_retrieval_transaction();
        }
        self.physics.impacts.clear();
        self.combat.input_boundaries.remove(&actor);
        self.physics.displaced.clear();
        self.begin_event_batch()
    }

    /// Caller owns the cancellation transaction. Admission and effects are the
    /// ordinary movement path; only readiness adds previously committed work.
    pub(crate) fn escape_step_in_transaction(
        &mut self,
        actor: ActorId,
        direction: tor_world::Direction,
        movement_context: Option<crate::MovementContext>,
    ) -> Result<ActionOutcome, GameError> {
        let state = self.validate_action_actor(actor)?;
        let debt = state.ready_at.saturating_sub(self.tick);
        let mut prepared = self.prepare_available_action(
            actor,
            state,
            Action::Move(direction),
            None,
            ActionEntry::Fresh,
        )?;
        prepared.validate_movement_context(state, movement_context)?;
        prepared.ready_at = prepared
            .ready_at
            .checked_add(debt)
            .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
        self.check_diagonal_squeeze(&mut prepared)?;
        self.select_stair_landing(&mut prepared);
        self.on_action_committed()?;
        self.apply_action_effect(&prepared, &[], &mut Vec::new())?;
        self.sync_actor_lifecycle(actor)?;
        self.finish_action(prepared, &[])
    }

    fn bind_preparation_owner(
        &self,
        prepared: &mut PreparedAction,
        intention: Option<crate::IntentionId>,
    ) -> Result<(), GameError> {
        if let Some(plan) = &prepared.plan {
            if (plan.needs_item_payment()
                || plan
                    .as_ability()
                    .is_some_and(|ability| ability.ambush.is_some()))
                && intention.is_none_or(|id| !self.intention_issued(id))
            {
                return Err(GameError::Schedule(crate::ScheduleError::InvalidIntention));
            }
            if let Some(charge) = plan.cost() {
                let admission =
                    intention.ok_or(GameError::Schedule(crate::ScheduleError::InvalidIntention))?;
                let existing = self
                    .preparation(prepared.actor)
                    .filter(|p| p.plan.work() == plan.work());
                if existing.is_some_and(|pending| pending.has_prefix()) {
                    prepared.intention = intention;
                    return Ok(());
                }
                let owner = existing.and_then(|p| p.hold).unwrap_or(admission);
                let creature = self
                    .creature(prepared.actor)
                    .ok_or(GameError::UnknownActor)?;
                let mut costs = creature.costs().clone();
                if let Some(previous) = self
                    .preparation(prepared.actor)
                    .filter(|p| p.plan.work() != plan.work())
                    .and_then(|p| p.hold)
                {
                    costs.cancel(previous);
                }
                costs
                    .validate_start(owner, charge)
                    .map_err(|_| GameError::Rule(crate::abilities::RuleError::Unfunded))?;
            }
        }
        prepared.intention = intention;
        Ok(())
    }

    /// Action-specific validity and timing are settled before any mutation.
    fn prepare_action(
        &self,
        id: ActorId,
        action: Action,
        plan: Option<crate::abilities::Plan>,
        entry: ActionEntry,
    ) -> Result<PreparedAction, GameError> {
        let actor = self.validate_action_actor(id)?;
        if self.next_actor() != Some(id) {
            return Err(GameError::NotActorsTurn);
        }
        self.prepare_available_action(id, actor, action, plan, entry)
    }

    pub(crate) fn validate_intention_action(
        &self,
        id: ActorId,
        action: Action,
        travel_destination: Option<tor_world::Location>,
    ) -> Result<(), GameError> {
        let actor = self.validate_action_actor(id)?;
        let entry = travel_destination.map_or(ActionEntry::Fresh, ActionEntry::Travel);
        self.prepare_available_action(id, actor, action, None, entry)
            .map(|_| ())
    }

    pub(crate) fn prepare_human_intention(
        &self,
        id: ActorId,
        action: Action,
    ) -> Result<crate::HumanOperandBinding, GameError> {
        let actor = self.validate_action_actor(id)?;
        let prepared =
            self.prepare_available_action(id, actor, action, None, ActionEntry::Fresh)?;
        let binding = self.capture_human_operands(id, prepared.plan.as_ref())?;
        self.validate_human_operands(id, prepared.plan.as_ref(), &binding)?;
        Ok(binding)
    }

    fn validate_action_actor(&self, id: ActorId) -> Result<&crate::Actor, GameError> {
        let actor = self.actors.get(&id).ok_or(GameError::UnknownActor)?;
        // An action can leave remains where it happens; refuse it up front
        // once that region can issue no more items.
        self.item_ids.next(actor.location.region)?;
        if actor.combat.as_ref().is_some_and(|c| c.hp() == 0) {
            return Err(GameError::UnknownActor);
        }
        Ok(actor)
    }

    /// Plan prepared work, or adopt the plan captured at admission, and fix
    /// its preparation duration and started outcome.
    fn plan_prepared_work(
        &self,
        id: ActorId,
        actor: &crate::Actor,
        work: crate::Work,
        captured_plan: Option<crate::abilities::Plan>,
    ) -> Result<(OutcomeKind, u64, crate::abilities::Plan), GameError> {
        let plan = match captured_plan {
            Some(plan) if plan.actor() == id && plan.work() == work => plan,
            Some(_) => {
                return Err(GameError::Rule(crate::abilities::RuleError::InvalidPlan));
            }
            None => self.plan_work(id, work.clone())?,
        };
        let duration = actor
            .pending
            .as_ref()
            .filter(|p| p.plan.work() == work)
            .map_or(plan.preparation(), |p| p.remaining);
        let commitment = if let Some(pending) = actor
            .pending
            .as_ref()
            .filter(|pending| pending.plan.work() == work)
        {
            pending.completion_delay(self.tick)?
        } else {
            duration
                .checked_add(
                    plan.as_ability()
                        .and_then(|plan| plan.strikes.last())
                        .map_or(0, |strike| strike.offset),
                )
                .and_then(|value| value.checked_add(plan.recovery()))
                .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?
        };
        self.tick
            .checked_add(commitment)
            .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
        let kind = match &work {
            crate::Work::Escape { hold } => OutcomeKind::EscapeStarted { hold: *hold },
            crate::Work::Respec {
                basis, replacement, ..
            } => OutcomeKind::RespecStarted {
                basis: basis.clone(),
                replacement: replacement.clone(),
            },
            crate::Work::UseAbility {
                id: ability,
                invocation,
                ..
            } if invocation.kind() == crate::abilities::InvocationKind::ActorTarget => {
                OutcomeKind::AbilityStarted {
                    reference: invocation.reference(),
                    id: ability.clone(),
                    name: self
                        .content
                        .rules
                        .ability(ability)
                        .ok_or(GameError::Rule(crate::abilities::RuleError::UnknownAbility))?
                        .name
                        .clone(),
                    target: invocation.target(id),
                }
            }
            _ => OutcomeKind::ItemStarted { work: work.clone() },
        };
        Ok((kind, duration, plan))
    }

    /// Use the same ordinary pickup/drop or paid apparent-object touch as the
    /// first row. Every disclosed target is validated before a guise may react.
    fn prepare_transfer_batch(
        &self,
        id: ActorId,
        actor: &crate::Actor,
        batch: &crate::TransferBatch,
        entry: ActionEntry,
    ) -> Result<PreparedAction, GameError> {
        use crate::TransferTarget;
        let taking = batch.taking();
        let mut items = Vec::new();
        let mut first_touch = None;
        for (index, row) in batch.rows().iter().enumerate() {
            match row.target {
                TransferTarget::Item(item) => {
                    let stock = TransferStock {
                        item,
                        quantity: row.quantity,
                        recovery_only: batch.requires_projectile_claim(index),
                    };
                    stock.prepare(self, id, taking)?;
                    items.push(stock);
                }
                TransferTarget::ApparentObject(subject) => {
                    self.validate_apparent_touch(id, subject, row.quantity)?;
                    first_touch.get_or_insert((subject, row.quantity));
                }
            }
        }
        if let Some((subject, quantity)) = first_touch {
            // A touch interrupts the batch without moving any actual stock.
            // Check the stock together on a scratch copy so a failed merge
            // cannot turn a refused action into a paid touch/discovery.
            if !items.is_empty() {
                let mut scratch = self.clone();
                for row in items {
                    let transfer = row.prepare(&scratch, id, taking)?;
                    scratch.apply_action_transfer(id, &transfer, taking)?;
                }
            }
            return self.prepare_available_action(
                id,
                actor,
                Action::TouchApparentObject { subject, quantity },
                None,
                entry,
            );
        }
        let Some((
            &TransferStock {
                item,
                quantity,
                recovery_only,
            },
            tail,
        )) = items.split_first()
        else {
            return Err(GameError::ItemUnavailable);
        };
        let action = if taking {
            Action::Take { item, quantity }
        } else {
            Action::Drop { item, quantity }
        };
        let mut prepared = self.prepare_available_action(id, actor, action, None, entry)?;
        prepared.transfer = prepared
            .transfer
            .map(|transfer| transfer.with_recovery_only(recovery_only));
        prepared.transfer_tail.extend_from_slice(tail);
        Ok(prepared)
    }

    fn prepare_available_action(
        &self,
        id: ActorId,
        actor: &crate::Actor,
        action: Action,
        captured_plan: Option<crate::abilities::Plan>,
        entry: ActionEntry,
    ) -> Result<PreparedAction, GameError> {
        if matches!(
            &action,
            Action::Purchase { .. }
                | Action::ChooseGrowthSource { .. }
                | Action::ChooseIntellectExpertise { .. }
                | Action::Respec { .. }
        ) {
            self.require_owner_advancement()?;
        }
        let struggling = matches!(action, Action::Move(_)) && self.bear_trap_struggle(id);
        let action = if struggling { Action::Wait } else { action };
        if self.condition_blocks_action(id, &action) {
            return Err(GameError::ActorBusy);
        }
        if matches!(
            &action,
            Action::Purchase { .. }
                | Action::ChooseGrowthSource { .. }
                | Action::ChooseIntellectExpertise { .. }
        ) && !self.player_advancement_ready(id)
        {
            return Err(GameError::ActorBusy);
        }
        if let Action::Respec { .. } = &action {
            if actor.ready_at > self.tick
                || self.actor_frozen(id)
                || actor.pending.as_ref().is_some_and(|pending| {
                    entry != ActionEntry::ResumePreparation
                        || pending.active
                        || pending.plan.work().action() != action
                        || !matches!(pending.plan, crate::abilities::Plan::Respec(_))
                })
            {
                return Err(GameError::ActorBusy);
            }
        }
        if actor.pending.as_ref().is_some_and(|pending| {
            pending.has_prefix()
                && !matches!(action, Action::Wait)
                && pending.plan.work().action() != action
        }) {
            return Err(GameError::Rule(crate::abilities::RuleError::InvalidPlan));
        }
        let mut planned = None;
        let mut transfer = None;
        let mut touches = Vec::new();
        let mut squeeze_dc = None;
        let mut requested_destination = struggling.then_some((actor.location, actor.orientation));
        let mut stair_landings = Vec::new();
        let (kind, duration) = match action.clone() {
            Action::TransferBatch(batch) => {
                return self.prepare_transfer_batch(id, actor, &batch, entry);
            }
            Action::ExamineTrap { trap } => {
                let location = self
                    .world
                    .trap_location(trap)
                    .ok_or(GameError::ItemUnavailable)?;
                if actor.pending.is_some()
                    || !self.feature_known(id, tor_world::ConcealedFeatureId::Trap(trap))
                    || !self.trap_reachable(id, location)
                {
                    return Err(GameError::ItemUnavailable);
                }
                (OutcomeKind::TrapExamined { trap }, 0)
            }
            Action::Identify { choice, item } => {
                self.validate_identification(id, choice, item)?;
                (OutcomeKind::IdentificationResolved { choice, item }, 0)
            }
            Action::ChooseGrowthSource { basis, source } => {
                self.preview_player_growth_source(id, &basis, &source)?;
                (
                    OutcomeKind::GrowthSourceChosen { basis, source },
                    actor
                        .action_duration()
                        .apply_bounded(self.content.rules.document().growth.recovery)
                        .map_err(GameError::Build)?,
                )
            }
            Action::ChooseIntellectExpertise { basis, choice } => {
                self.preview_player_intellect_expertise(id, &basis, &choice)?;
                (
                    OutcomeKind::IntellectExpertiseChosen { basis, choice },
                    actor
                        .action_duration()
                        .apply_bounded(self.content.rules.document().advancement.purchase_recovery)
                        .map_err(GameError::Build)?,
                )
            }
            Action::Purchase { basis, purchase } => {
                self.preview_player_purchase(id, &basis, &purchase)?;
                (
                    OutcomeKind::Purchased { basis, purchase },
                    actor
                        .action_duration()
                        .apply_bounded(self.content.rules.document().advancement.purchase_recovery)
                        .map_err(GameError::Build)?,
                )
            }
            Action::Escape { .. }
            | Action::Respec { .. }
            | Action::UseAbility { .. }
            | Action::Equip { .. }
            | Action::Unequip { .. }
            | Action::Ignite { .. }
            | Action::Extinguish { .. }
            | Action::Read { .. }
            | Action::Zap { .. }
            | Action::Drink { .. }
            | Action::Eat { .. } => {
                let work = crate::Work::from_action(action.clone())
                    .ok_or(GameError::Schedule(crate::ScheduleError::InvalidIntention))?;
                let (kind, duration, plan) =
                    self.plan_prepared_work(id, actor, work, captured_plan)?;
                planned = Some(plan);
                (kind, duration)
            }
            Action::SetDoor { door, open } => {
                let location = self
                    .world
                    .door_location(door)
                    .ok_or(GameError::DoorUnavailable)?;
                let current = self
                    .world
                    .door(location)
                    .ok_or(GameError::DoorUnavailable)?;
                let cells: Vec<_> = self.world.door_cells(location).collect();
                if !self.door_reachable_from(actor.location, location)
                    || !self.observe(id)?.visible_cells.iter().any(|c| {
                        cells.contains(&c.location)
                            && c.door.is_some_and(|visible| visible.id == door)
                    })
                {
                    return Err(GameError::DoorUnavailable);
                }
                if current.open == open {
                    return Err(GameError::DisclosedDoorAlreadyInState);
                }
                if !open && self.door_obstructed(location, current.height) {
                    return Err(GameError::DoorUnavailable);
                }
                (
                    OutcomeKind::DoorChanged { door, open },
                    actor.action_duration_ticks(actor.turn_ticks.get())?,
                )
            }
            Action::Move(direction) if self.is_terminal_exit(id, actor.location, direction) => {
                self.prepare_terminal_escape(id, direction)?;
                (
                    OutcomeKind::Escaped,
                    actor.action_duration_ticks(actor.turn_ticks.get())?,
                )
            }
            Action::Move(direction) => {
                let attempt = self.movement_attempt(id, direction, true);
                let movement = attempt.ok();
                squeeze_dc = movement.and_then(|movement| movement.squeeze_dc);
                let mut destination = movement.map(|movement| movement.destination);
                if let Some((landing, orientation)) = (destination.is_none()
                    && entry != ActionEntry::ReplayFailed)
                    .then(|| self.abstract_stair_destination(id, direction))
                    .flatten()
                {
                    stair_landings = self.occupied_stair_landings(id, landing, orientation);
                    if !stair_landings.is_empty() {
                        destination = Some((landing, orientation));
                    }
                }
                if let Some((to, orientation)) = destination {
                    requested_destination = Some((to, orientation));
                    (
                        OutcomeKind::Moved {
                            from: actor.location,
                            to,
                        },
                        actor.movement_duration(direction)?,
                    )
                } else if let Some((destination, contacts)) =
                    self.movement_guise_contacts(id, direction)
                {
                    requested_destination = Some(destination);
                    touches = contacts;
                    (OutcomeKind::Waited, actor.movement_duration(direction)?)
                } else {
                    let refusal = self.step_refusal(id, direction);
                    if let (
                        GameError::Blocked,
                        ActionEntry::Travel(planned),
                        Err(crate::physics::MovementObstruction::Terrain(obstacle)),
                    ) = (refusal, entry, attempt)
                    {
                        if self.travel_step_door_is_disclosed(id, direction, planned, obstacle) {
                            return Err(GameError::TravelBlockedByClosedDoor);
                        }
                    }
                    return Err(refusal);
                }
            }
            Action::TouchApparentObject { subject, quantity } => {
                self.validate_apparent_touch(id, subject, quantity)?;
                (
                    OutcomeKind::ApparentObjectTouched { subject },
                    actor.action_duration_ticks(actor.turn_ticks.get().div_ceil(2))?,
                )
            }
            Action::Take { item, quantity } | Action::Drop { item, quantity } => {
                let taking = matches!(action, Action::Take { .. });
                let captured = self.prepare_transfer(id, item, quantity, taking)?;
                let outcome = captured.outcome(taking);
                transfer = Some(captured);
                (
                    outcome,
                    actor.action_duration_ticks(actor.turn_ticks.get().div_ceil(2))?,
                )
            }
            Action::Wait => (
                OutcomeKind::Waited,
                actor.action_duration_ticks(actor.turn_ticks.get())?,
            ),
            Action::ReturnPlane => {
                let destination = self.plane_return_destination(id)?;
                (
                    OutcomeKind::PlaneReturned {
                        from: actor.location,
                        to: destination.location,
                    },
                    actor.action_duration_ticks(actor.turn_ticks.get())?,
                )
            }
        };
        let at_tick = self.tick;
        let new_orientation = match action {
            Action::Move(_) if !matches!(kind, OutcomeKind::Moved { .. }) => actor.orientation,
            Action::Move(_) => requested_destination.ok_or(GameError::Blocked)?.1,
            _ => actor.orientation,
        };
        let ready_at = at_tick
            .checked_add(duration)
            .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;

        let ordinary_movement = match action {
            Action::Move(direction) if !matches!(kind, OutcomeKind::Escaped) => Some(direction),
            _ => None,
        };
        Ok(PreparedAction {
            intention: None,
            human_operands: None,
            actor: id,
            at_tick,
            kind,
            new_orientation,
            ready_at,
            plan: planned,
            transfer,
            transfer_tail: Vec::new(),
            ordinary_movement,
            squeeze_dc,
            requested_destination,
            bear_trap_struggle: struggling,
            stair_landings,
            touches,
        })
    }

    /// Apply captured effects on the transaction candidate; reject stale references.
    fn apply_action_effect(
        &mut self,
        prepared: &PreparedAction,
        additional: &[TransferStock],
        additional_outcomes: &mut Vec<OutcomeKind>,
    ) -> Result<(), GameError> {
        let _diagnostic_span = crate::diagnostics::spans::span("action_effect");
        let id = prepared.actor;
        let kind = prepared.kind.clone();
        if prepared.bear_trap_struggle {
            self.resolve_bear_trap_struggle_in_transaction(id)?;
        }
        if let OutcomeKind::Escaped = kind {
            self.prepare_terminal_escape(id, tor_world::Direction::Up)?;
        }
        if let OutcomeKind::GrowthSourceChosen { basis, source } = &kind {
            let (_, outcome) = self.prepare_player_growth_source(id, basis, source)?;
            return self.publish_actor_outcome(outcome);
        }
        if let OutcomeKind::TrapExamined { trap } = kind {
            return self.reveal_feature_family(id, tor_world::ConcealedFeatureId::Trap(trap));
        }
        if let OutcomeKind::PlaneReturned { .. } = kind {
            return self.apply_plane_return(id);
        }
        if let OutcomeKind::IdentificationResolved { choice, item } = kind {
            return self.resolve_identification(id, choice, item);
        }
        if let OutcomeKind::IntellectExpertiseChosen { basis, choice } = &kind {
            let (_, outcome) = self.prepare_player_intellect_expertise(id, basis, choice)?;
            return self.publish_actor_outcome(outcome);
        }
        if let OutcomeKind::Purchased { basis, purchase } = &kind {
            // Recheck the frozen proposal inside the current action transaction.
            // No saved full-state preview can overwrite earned runtime changes.
            let (_, outcome) = self.prepare_player_purchase(id, basis, purchase)?;
            return self.publish_actor_outcome(outcome);
        }
        // Compare and move only already-free units before our own cancellation
        // releases claims. The enclosing action candidate rolls back both phases.
        // Capture the actor outcome afterward so inherited memory is retained.
        let taking = !matches!(kind, OutcomeKind::Dropped { .. });
        if matches!(
            kind,
            OutcomeKind::Taken { .. } | OutcomeKind::Dropped { .. } | OutcomeKind::Crumbled { .. }
        ) {
            self.apply_action_transfer(
                id,
                prepared
                    .transfer
                    .as_ref()
                    .ok_or(GameError::ItemUnavailable)?,
                taking,
            )?;
        }
        for row in additional {
            let row = row.prepare(self, id, taking)?;
            additional_outcomes.push(self.apply_action_transfer(id, &row, taking)?);
        }
        let new_orientation = prepared.new_orientation;
        let mut outcome = self.actor_outcome(id)?;
        let actor = &mut outcome.state;
        if !matches!(kind, OutcomeKind::Waited) {
            actor.readied_ambush.retire();
        }
        actor.orientation = new_orientation;
        if prepared.ordinary_movement.is_some()
            || !matches!(
                kind,
                OutcomeKind::Waited
                    | OutcomeKind::AbilityStarted { .. }
                    | OutcomeKind::ItemStarted { .. }
                    | OutcomeKind::RespecStarted { .. }
                    | OutcomeKind::EscapeStarted { .. }
            )
        {
            actor.cancel_preparation();
        }
        let mut first_visit = None;
        if let OutcomeKind::Moved { to, .. } = kind {
            actor.motion.active_fall = None;
            actor.location = to;
            if actor.visited.insert(to.region) {
                first_visit = Some(to.region);
            }
        }
        self.apply_outcome(outcome)?;
        if let Some(region) = first_visit {
            self.note_first_visit(id, region);
        }
        match kind {
            OutcomeKind::GrowthSourceChosen { .. } => {
                unreachable!("growth source uses one actor publication")
            }
            OutcomeKind::IntellectExpertiseChosen { .. } => {
                unreachable!("Intellect expertise uses one actor publication")
            }
            OutcomeKind::Purchased { .. } => unreachable!("purchase uses one actor publication"),
            OutcomeKind::TrapExamined { .. } => {
                unreachable!("trap examination uses one actor publication")
            }
            OutcomeKind::PlaneReturned { .. } => {
                unreachable!("a plane return uses one relocation")
            }
            OutcomeKind::IdentificationResolved { .. } => {
                unreachable!("identification uses one actor publication")
            }
            OutcomeKind::AbilityStarted { .. }
            | OutcomeKind::ItemStarted { .. }
            | OutcomeKind::EscapeStarted { .. }
            | OutcomeKind::RespecStarted { .. } => {
                let plan = prepared
                    .plan
                    .clone()
                    .ok_or(GameError::Rule(crate::abilities::RuleError::InvalidPlan))?;
                self.start_work(plan, prepared.intention)?;
            }
            OutcomeKind::DoorChanged { door, open } => {
                let location = self
                    .world
                    .door_location(door)
                    .ok_or(GameError::DoorUnavailable)?;
                let affected = self.hold_geometry_candidates(self.world.door_cells(location));
                self.world.set_door(location, open);
                self.reconcile_holds_for_actors(affected)?;
            }
            OutcomeKind::ApparentObjectTouched { subject } => {
                self.touch_readied_ambush(subject, id)?;
            }
            OutcomeKind::Moved { .. } => {}
            OutcomeKind::Escaped => {}
            OutcomeKind::Taken { .. }
            | OutcomeKind::Dropped { .. }
            | OutcomeKind::Crumbled { .. } => {}
            OutcomeKind::Waited => {}
        }
        self.refresh_light_boundary();
        for subject in &prepared.touches {
            self.touch_readied_ambush(*subject, id)?;
        }
        Ok(())
    }

    fn apply_action_transfer(
        &mut self,
        actor: ActorId,
        row: &crate::items::PreparedTransfer,
        taking: bool,
    ) -> Result<OutcomeKind, GameError> {
        self.apply_prepared_transfer(row)?;
        let outcome = row.outcome(taking);
        if let OutcomeKind::Dropped { result, .. } = outcome {
            self.arm_dropped_ward(result, actor)?;
        }
        Ok(outcome)
    }

    /// Commit recovery and select the next actor with the shared stable scheduler.
    fn finish_action(
        &mut self,
        prepared: PreparedAction,
        additional_outcomes: &[OutcomeKind],
    ) -> Result<ActionOutcome, GameError> {
        let _diagnostic_span = crate::diagnostics::spans::span("finish_action");
        let PreparedAction {
            actor: id,
            at_tick,
            kind,
            ready_at,
            ..
        } = prepared;
        self.actors
            .get_mut(&id)
            .ok_or(GameError::UnknownActor)?
            .ready_at = ready_at;
        // No handler sees a partial transfer. Successful pickup/drop rows
        // offer the same hooks in request order at this one action boundary.
        for outcome in std::iter::once(&kind).chain(additional_outcomes) {
            self.note_action_hooks(id, outcome);
        }
        self.close_glimpses_of(id);
        self.settle_plane_expiry(id)?;
        if !self.region_transition_pending() {
            self.resolve_preparations()?;
            self.settle_script_hooks()?;
            self.check_run_policy()?;
            self.advance_to_next_decision()?;
        }
        let next_actor = self.next_actor();
        Ok(ActionOutcome {
            actor: id,
            at_tick,
            kind,
            additional_transfers: Vec::new(),
            next_actor,
            next_tick: self.tick,
        })
    }

    /// Advance through timer changes, physics and attacks until an actor decides.
    pub(crate) fn advance_to_next_decision(&mut self) -> Result<(), GameError> {
        loop {
            if self.region_transition_pending() {
                break;
            }
            self.reconcile_carried_hunger()?;
            self.reconcile_recovery_contexts()?;
            if self.run_outcome().terminal || !self.arena_execution_enabled() {
                break;
            }
            let next_tick = self
                .next_decision_ready_at()
                .into_iter()
                .chain(self.next_attack_tick())
                .chain(self.next_creature_event_tick())
                .chain(self.run_deadline())
                .chain(self.next_script_timer_tick())
                .min()
                .unwrap_or(self.tick);
            let previous_tick = self.tick;
            if next_tick != previous_tick {
                crate::read_set::unit(crate::read_set::UnitKind::Clock, self);
            }
            self.tick = self.advance_physics(next_tick)?;
            if self.region_transition_pending() {
                break;
            }
            if self.tick != previous_tick {
                self.resolve_preparations()?;
                self.settle_script_hooks()?;
                self.check_run_policy()?;
            } else if self
                .next_script_timer_tick()
                .is_some_and(|due| due <= self.tick)
            {
                self.settle_script_hooks()?;
                self.check_run_policy()?;
            }
            if self.next_decision_ready_at().map_or_else(
                // Timer wakes do not create a controller decision. When
                // everyone is preparing, continue to the next completion.
                || {
                    self.next_attack_tick().is_none()
                        && self.next_creature_event_tick().is_none()
                        && self.next_script_timer_tick().is_none()
                },
                |ready_at| ready_at <= self.tick,
            ) {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "action_transfer_tests.rs"]
mod transfer_batch_tests;
