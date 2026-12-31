//! Simulation-owned admitted work. Admission is distinct from execution, and
//! execution rebuilds transient preparation against the current authoritative state.
use crate::{Action, ActionOutcome, ActorId, Game, GameError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_QUEUED_INTENTIONS: usize = 4096;

pub(crate) mod checkpoint;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IntentionId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntentionOrigin {
    Human,
    Autonomous,
    Travel,
    /// Internal, independently scheduled pickup following committed movement.
    AutomaticPickup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntentionState {
    Queued,
    Suspended,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "action",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum IntentionWork {
    Action(Action),
    AiDecision,
    ResumePreparation { work: crate::Work },
}

/// Region-local movement meaning at admission, including portal frame changes.
/// This is a guard, not a prepared action or cached permission to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MovementContext {
    from: tor_world::Location,
    orientation: u8,
    to: tor_world::Location,
    next_orientation: u8,
}
impl<'de> Deserialize<'de> for MovementContext {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(deserialize_with = "crate::bounded::location")]
            from: tor_world::Location,
            orientation: u8,
            #[serde(deserialize_with = "crate::bounded::location")]
            to: tor_world::Location,
            next_orientation: u8,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        let value = Self {
            from: fields.from,
            orientation: fields.orientation,
            to: fields.to,
            next_orientation: fields.next_orientation,
        };
        if !value.valid() {
            return Err(serde::de::Error::custom("invalid movement context"));
        }
        Ok(value)
    }
}

impl MovementContext {
    pub(crate) fn valid(&self) -> bool {
        self.from.region.0 != 0
            && self.to.region.0 != 0
            && self.orientation < 24
            && self.next_orientation < 24
    }
    /// Backend audit checks compare the saved region-local destination.
    pub fn destination(&self) -> tor_world::Location {
        self.to
    }
    pub(crate) fn destination_orientation(&self) -> u8 {
        self.next_orientation
    }

    pub(crate) fn matches(
        &self,
        from: tor_world::Location,
        orientation: u8,
        to: tor_world::Location,
        next_orientation: u8,
    ) -> bool {
        (self.from, self.orientation, self.to, self.next_orientation)
            == (from, orientation, to, next_orientation)
    }
}

/// An intentional terminal action has an endpoint, never a fabricated
/// movement destination. It is rechecked at execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TerminalExitContext {
    at: tor_world::Location,
    direction: tor_world::Direction,
}
impl<'de> Deserialize<'de> for TerminalExitContext {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(deserialize_with = "crate::bounded::location")]
            at: tor_world::Location,
            direction: tor_world::Direction,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        if fields.at.region.0 == 0 || fields.direction != tor_world::Direction::Up {
            return Err(serde::de::Error::custom("invalid terminal exit context"));
        }
        Ok(Self {
            at: fields.at,
            direction: fields.direction,
        })
    }
}
impl TerminalExitContext {
    fn policy_matches(self, game: &Game, actor: ActorId, action: &Action) -> bool {
        matches!(action, Action::Move(direction) if *direction == self.direction)
            && game.is_terminal_exit(actor, self.at, self.direction)
    }
    fn live_matches(self, game: &Game, actor: ActorId, action: &Action) -> bool {
        self.policy_matches(game, actor, action)
            && game
                .actors
                .get(&actor)
                .is_some_and(|state| state.location == self.at)
    }
}

fn deserialize_movement_context<'de, D>(
    deserializer: D,
) -> Result<Option<MovementContext>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<MovementContext>::deserialize(deserializer)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueuedIntention {
    pub id: IntentionId,
    pub actor: ActorId,
    pub work: IntentionWork,
    pub origin: IntentionOrigin,
    pub state: IntentionState,
    #[serde(deserialize_with = "deserialize_movement_context")]
    pub movement_context: Option<MovementContext>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub terminal_exit_context: Option<TerminalExitContext>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub human_operands: Option<crate::HumanOperandBinding>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntentionExecution {
    pub intention: QueuedIntention,
    /// A concrete action is selected only at execution for deferred AI work.
    pub action: Option<Action>,
    pub outcome: Result<ActionOutcome, GameError>,
}

/// Derived queue capacity and existing-work controls. Backend-only identities
/// and availability are never authority to act: attachment, actor validity,
/// targets and timing must still be checked at the appropriate boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntentionInput {
    pub slot_available: bool,
    controls: [Option<IntentionControl>; 2],
}

impl IntentionInput {
    /// Queue first, then independent preparation. No intermediate list allocates.
    pub fn controls(&self) -> impl Iterator<Item = IntentionControl> + '_ {
        self.controls.iter().flatten().copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentionControlState {
    Queued,
    Suspended,
    Started,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntentionControl {
    pub intention: IntentionId,
    pub state: IntentionControlState,
    pub can_resume: bool,
    pub can_cancel: bool,
}

/// The validated resume operation determines its mutation without rechecking
/// a second policy. Existing queue work never allocates another identity.
enum ResumeIntention {
    Queue,
    Preparation { work: crate::Work },
}

enum CancelIntention {
    Queue,
    Preparation,
}

/// Queued work, at most one entry per actor.
///
/// An intention's identity comes from the namespace of the region its actor
/// is in when it is issued, as actor and item identities do, so issuing work
/// in one region never writes another's counter. Entries are chunked by
/// actor, so a commit copies and writes only the entries of the actors it
/// queued for. Identity order is admission order within one region only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct IntentionQueue {
    ids: crate::identity::IdentitySpace,
    entries: crate::chunked_map::ChunkedMap<ActorId, QueuedIntention>,
}

impl IntentionQueue {
    /// What this queue issued and holds that `base` didn't: the actors whose
    /// entries differ, the identity counters, and whether the number of
    /// entries, which bounds admission, changed.
    pub(crate) fn changed_actors(&self, base: &Self) -> Vec<ActorId> {
        self.entries.changed_keys(&base.entries)
    }

    pub(crate) fn ids(&self) -> &crate::identity::IdentitySpace {
        &self.ids
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

/// A host-origin pickup records exact physical rows, never apparent objects or
/// the eventually available quantity denoted by an unspecified operand.
fn automatic_pickup_work(action: &Action) -> bool {
    matches!(
        action,
        Action::TransferBatch(batch) if batch.is_exact_physical_take()
    )
}

impl Game {
    /// Validate currently available work without moving time or applying effects.
    /// A later execution can still fail if the actor, target or topology changes.
    pub fn admit_intention(
        &mut self,
        actor: ActorId,
        action: Action,
        origin: IntentionOrigin,
    ) -> Result<IntentionId, GameError> {
        self.admit_action_intention(actor, action, origin, None)
    }

    /// Admit one planned region-local step without moving time or applying effects.
    /// The ordinary movement context also protects its portal frame at execution.
    pub fn admit_travel_intention(
        &mut self,
        actor: ActorId,
        step: crate::TravelStep,
    ) -> Result<IntentionId, GameError> {
        self.admit_action_intention(
            actor,
            Action::Move(step.direction),
            IntentionOrigin::Travel,
            Some(step.destination),
        )
    }

    fn admit_action_intention(
        &mut self,
        actor: ActorId,
        action: Action,
        origin: IntentionOrigin,
        destination: Option<tor_world::Location>,
    ) -> Result<IntentionId, GameError> {
        if self.has_confirmed_rogue_quit() {
            return Err(GameError::Run(crate::run_policy::RunError::Finished));
        }
        let next = self.check_intention_slot(actor)?;
        if (origin == IntentionOrigin::Travel && !matches!(action, Action::Move(_)))
            || (origin == IntentionOrigin::AutomaticPickup && !automatic_pickup_work(&action))
        {
            return Err(GameError::Schedule(crate::ScheduleError::InvalidIntention));
        }
        let human_operands = if origin == IntentionOrigin::Human {
            Some(self.prepare_human_intention(actor, action.clone())?)
        } else {
            self.validate_intention_action(actor, action.clone(), destination)?;
            None
        };
        let movement_context = if self.terminal_exit_context(actor, &action).is_some() {
            None
        } else {
            action.selected_step().and_then(|direction| {
                if let Some((to, next_orientation)) = matches!(action, Action::Move(_))
                    .then(|| self.abstract_stair_destination(actor, direction))
                    .flatten()
                {
                    let state = &self.actors[&actor];
                    return Some(MovementContext {
                        from: state.location,
                        orientation: state.orientation,
                        to,
                        next_orientation,
                    });
                }
                self.movement_context(actor, direction)
            })
        };
        if destination.is_some_and(|destination| {
            movement_context.is_none_or(|context| context.to != destination)
        }) {
            return Err(GameError::InvalidLocation);
        }
        Ok(self.insert_intention(
            actor,
            IntentionWork::Action(action),
            origin,
            next,
            movement_context,
            human_operands,
        ))
    }

    /// Queue the decision itself; no observation, search or RNG work runs here.
    pub fn admit_ai_intention(&mut self, actor: ActorId) -> Result<IntentionId, GameError> {
        let next = self.check_intention_slot(actor)?;
        if self.run_outcome().terminal
            || !self.is_ai(actor)
            || self.health(actor).is_none_or(|(hp, _)| hp == 0)
        {
            return Err(GameError::UnknownActor);
        }
        Ok(self.insert_intention(
            actor,
            IntentionWork::AiDecision,
            IntentionOrigin::Autonomous,
            next,
            None,
            None,
        ))
    }

    /// Observe input-related queue state without preparing an action, observing
    /// the world, allocating an identity, changing time or consuming randomness.
    /// Slot availability is the shared capacity/identity check, not a claim that
    /// any particular actor, action or target is valid.
    pub fn intention_input(&self, actor: ActorId) -> IntentionInput {
        let queued = self.pending_intention(actor);
        let queue_control = queued.map(|queued| {
            self.intention_control(
                actor,
                queued.id,
                match queued.state {
                    IntentionState::Queued => IntentionControlState::Queued,
                    IntentionState::Suspended => IntentionControlState::Suspended,
                },
            )
        });
        let preparation_control = self.preparation(actor).and_then(|preparation| {
            let id = preparation
                .intention
                .filter(|id| queued.is_none_or(|queued| queued.id != *id))?;
            Some(self.intention_control(
                actor,
                id,
                if preparation.active {
                    IntentionControlState::Started
                } else {
                    IntentionControlState::Paused
                },
            ))
        });
        IntentionInput {
            slot_available: self.check_intention_slot(actor).is_ok(),
            controls: [queue_control, preparation_control],
        }
    }

    fn intention_control(
        &self,
        actor: ActorId,
        intention: IntentionId,
        state: IntentionControlState,
    ) -> IntentionControl {
        IntentionControl {
            intention,
            state,
            can_resume: self.validate_resume_intention(actor, intention).is_ok(),
            can_cancel: self.validate_cancel_intention(actor, intention).is_ok(),
        }
    }

    /// The identity a new intention for `actor` would receive: from the
    /// namespace of the region the actor is in.
    fn check_intention_slot(&self, actor: ActorId) -> Result<IntentionId, GameError> {
        if self.intentions.entries.contains_key(&actor) {
            return Err(GameError::ActorBusy);
        }
        if self.queued_intention_count() >= MAX_QUEUED_INTENTIONS {
            return Err(GameError::Schedule(crate::ScheduleError::QueueFull));
        }
        self.next_intention_id(actor)
    }

    /// How many entries the queue holds: a read of the queue's occupancy,
    /// which only a commit that changes the count conflicts with.
    fn queued_intention_count(&self) -> usize {
        crate::read_set::world(crate::WorldState::IntentionCount);
        self.intentions.entries.len()
    }

    fn next_intention_id(&self, actor: ActorId) -> Result<IntentionId, GameError> {
        let region = self
            .known_actor_region(actor)
            .ok_or(GameError::UnknownActor)?;
        self.intentions.ids.next(region).map(IntentionId)
    }

    fn insert_intention(
        &mut self,
        actor: ActorId,
        work: IntentionWork,
        origin: IntentionOrigin,
        id: IntentionId,
        movement_context: Option<MovementContext>,
        human_operands: Option<crate::HumanOperandBinding>,
    ) -> IntentionId {
        let terminal_exit_context = match &work {
            IntentionWork::Action(action) => self.terminal_exit_context(actor, action),
            _ => None,
        };
        self.intentions.entries.insert(
            actor,
            QueuedIntention {
                id,
                actor,
                work,
                origin,
                state: IntentionState::Queued,
                movement_context,
                terminal_exit_context,
                human_operands,
            },
        );
        self.intentions
            .ids
            .reserve(id.0)
            .expect("a checked identity is representable");
        id
    }

    pub fn pending_intention(&self, actor: ActorId) -> Option<&QueuedIntention> {
        self.intentions.entries.get(&actor)
    }

    fn terminal_exit_context(
        &self,
        actor: ActorId,
        action: &Action,
    ) -> Option<TerminalExitContext> {
        let Action::Move(direction) = action else {
            return None;
        };
        if self.bear_trap_struggle(actor) {
            return None;
        }
        self.prepare_terminal_escape(actor, *direction).ok()?;
        Some(TerminalExitContext {
            at: self.actors.get(&actor)?.location,
            direction: *direction,
        })
    }

    pub(crate) fn movement_context(
        &self,
        actor: ActorId,
        direction: tor_world::Direction,
    ) -> Option<MovementContext> {
        let state = self.actors.get(&actor)?;
        let (to, next_orientation) = if self.bear_trap_struggle(actor) {
            (state.location, state.orientation)
        } else {
            self.actor_translation(actor, direction).or_else(|| {
                self.movement_guise_contacts(actor, direction)
                    .map(|(goal, _)| goal)
            })?
        };
        Some(MovementContext {
            from: state.location,
            orientation: state.orientation,
            to,
            next_orientation,
        })
    }

    /// Backend recovery inspects only the bounded admitted work, including
    /// unavailable actors whose work still requires a terminal scheduler result.
    pub fn queued_intentions(&self) -> impl Iterator<Item = &QueuedIntention> {
        self.intentions.entries.values()
    }

    fn intention_actor_unavailable(&self, actor: ActorId) -> bool {
        self.known_actor_region(actor).is_none()
            || self.actors.get(&actor).is_some_and(|actor| !actor.alive())
    }

    fn selected_intention(&self) -> Option<&QueuedIntention> {
        if !self.arena_execution_enabled() {
            return None;
        }
        // Unavailable actors cannot become due. Resolve their work in stable
        // admission order, while preserving unloaded actors in the identity directory.
        let unavailable = self
            .intentions
            .entries
            .values()
            .filter(|entry| self.intention_actor_unavailable(entry.actor))
            .min_by_key(|entry| entry.id);
        unavailable.or_else(|| {
            self.intentions
                .entries
                .get(&self.next_actor()?)
                .filter(|entry| entry.state == IntentionState::Queued)
        })
    }

    /// Host scheduling uses the same selection as execution, including terminal
    /// work whose actor can never become due. Selection has no simulation effects.
    pub fn next_intention_actor(&self) -> Option<ActorId> {
        self.selected_intention().map(|entry| entry.actor)
    }

    /// Preserve the actor scheduler's ordering, including waiting human boundaries.
    /// A failed execution consumes the intention but never substitutes another target.
    pub fn execute_next_intention(&mut self) -> Option<IntentionExecution> {
        self.execute_next_intention_with_stair_fallback(true)
    }

    pub(crate) fn execute_next_intention_with_stair_fallback(
        &mut self,
        allow_stair_fallback: bool,
    ) -> Option<IntentionExecution> {
        let intention = self.selected_intention()?.clone();
        let actor = intention.actor;
        if self.intention_actor_unavailable(actor) {
            self.intentions.entries.remove(&intention.actor);
            let action = match intention.work.clone() {
                IntentionWork::Action(action) => Some(action),
                IntentionWork::AiDecision => None,
                IntentionWork::ResumePreparation { work } => Some(work.action()),
            };
            return Some(IntentionExecution {
                intention,
                action,
                outcome: Err(GameError::UnknownActor),
            });
        }
        let (action, outcome) = match intention.work.clone() {
            IntentionWork::Action(action) => (
                Some(action.clone()),
                if intention.terminal_exit_context.is_some_and(|context| {
                    intention.movement_context.is_some()
                        || !context.live_matches(self, actor, &action)
                }) || (action.selected_step().is_some()
                    && intention.movement_context.is_none()
                    && intention.terminal_exit_context.is_none())
                {
                    Err(GameError::InvalidLocation)
                } else {
                    self.retry_without_unfinishable_work(actor, |game| {
                        game.act_with_context(
                            actor,
                            action.clone(),
                            Some(intention.id),
                            intention.movement_context,
                            allow_stair_fallback,
                        )
                    })
                },
            ),
            IntentionWork::AiDecision => match self.retry_without_unfinishable_work(actor, |game| {
                game.act_ai_with_intention(actor, intention.id)
            }) {
                Ok((action, outcome)) => (Some(action), Ok(outcome)),
                Err(error) => (None, Err(error)),
            },
            IntentionWork::ResumePreparation { work } => {
                let action = work.action();
                let mut outcome = self.retry_without_unfinishable_work(actor, |game| {
                    game.resume_preparation_with_intention(actor, work.clone(), intention.id)
                });
                if outcome.is_err() {
                    if let Err(error) = self.discard_intention_preparation(actor, intention.id) {
                        outcome = Err(error);
                    }
                }
                (Some(action), outcome)
            }
        };
        if intention.origin == IntentionOrigin::Human {
            match (&action, &outcome) {
                (Some(Action::Move(direction)), Err(GameError::Blocked)) => {
                    if let Some(context) = intention.movement_context {
                        self.explain_blocked_step(actor, *direction, context);
                    }
                }
                (
                    Some(Action::SetDoor { open, .. }),
                    Err(GameError::DisclosedDoorAlreadyInState),
                ) => {
                    use crate::scripting::ActionInterruptionReason;
                    let reason = if *open {
                        ActionInterruptionReason::DoorAlreadyOpen
                    } else {
                        ActionInterruptionReason::DoorAlreadyClosed
                    };
                    self.record_action_interruption(actor, intention.id, reason);
                }
                (
                    Some(Action::UseAbility { invocation, .. }),
                    Err(GameError::Rule(crate::abilities::RuleError::MeleeOutOfReach)),
                ) => {
                    use crate::abilities::TargetRequirement;
                    if let Some(reason) = self.disclosed_target_interruption(
                        actor,
                        invocation.aim,
                        TargetRequirement::MeleeReach,
                    ) {
                        self.record_action_interruption(actor, intention.id, reason);
                    }
                }
                _ => {}
            }
        }
        self.intentions.entries.remove(&actor);
        Some(IntentionExecution {
            intention,
            action,
            outcome,
        })
    }

    /// Take a turn. If it is refused while another actor has work under way,
    /// take it again, interrupting any of that work which cannot finish. A
    /// refusal changes nothing, so the same work would otherwise refuse every
    /// turn that reaches it and stop the clock. The refusal stands if the retry
    /// fails too. Verifying a recorded failure keeps the rule it was recorded
    /// under.
    fn retry_without_unfinishable_work<T>(
        &mut self,
        actor: ActorId,
        mut turn: impl FnMut(&mut Self) -> Result<T, GameError>,
    ) -> Result<T, GameError> {
        turn(self).or_else(|refusal| {
            let others_working = self.actors.iter().any(|(id, other)| {
                *id != actor && other.pending.as_ref().is_some_and(|work| work.active)
            });
            if self.replaying_intention_failure || !others_working {
                return Err(refusal);
            }
            self.abandoning_work_during = Some(actor);
            let retried = turn(self);
            self.abandoning_work_during = None;
            retried.map_err(|_| refusal)
        })
    }

    /// Name only a disclosed obstacle on the exact admitted one-cell step.
    /// Diagonals, body contacts and crossings retain their generic refusal.
    fn explain_blocked_step(
        &mut self,
        actor: ActorId,
        direction: tor_world::Direction,
        context: MovementContext,
    ) {
        use crate::perceived::{Perceived, StepObstacle};
        use tor_world::Direction::{East, North, South, West};

        let Some(state) = self.actors.get(&actor) else {
            return;
        };
        if (state.location, state.orientation) != (context.from, context.orientation) {
            // A stale intention may fail beside a real wall after displacement.
            // That wall was not on its admitted path and cannot explain it.
            return;
        }
        let direction = direction.rotated(state.orientation);
        if !matches!(direction, North | East | South | West) {
            return;
        }
        let from = state.location;
        if self.world.passage(from, direction).is_some() {
            return;
        }
        let Some((to, rotation)) = self.world.movement_neighbor(from, direction) else {
            return;
        };
        if rotation != 0
            || from.region != to.region
            || !context.matches(from, state.orientation, to, state.orientation)
        {
            return;
        }
        let by = if self.world.is_wall(to) {
            StepObstacle::Wall
        } else if self
            .disclosed_door_at(actor, to)
            .is_some_and(|door| !door.open)
        {
            StepObstacle::ClosedDoor
        } else {
            return;
        };
        if self.scene_contains(actor, to).unwrap_or(false) {
            self.perceive(actor, Perceived::StepBlocked { by });
        }
    }

    fn validate_cancel_intention(
        &self,
        actor: ActorId,
        id: IntentionId,
    ) -> Result<CancelIntention, GameError> {
        if self
            .preparation(actor)
            .is_some_and(|p| p.intention == Some(id) && p.plan.work().item().is_some())
        {
            return Err(GameError::Schedule(crate::ScheduleError::InvalidIntention));
        }
        if self
            .pending_intention(actor)
            .is_some_and(|queued| queued.id == id)
        {
            Ok(CancelIntention::Queue)
        } else if self
            .preparation(actor)
            .is_some_and(|preparation| preparation.intention == Some(id))
        {
            Ok(CancelIntention::Preparation)
        } else {
            Err(GameError::Schedule(crate::ScheduleError::InvalidIntention))
        }
    }

    pub fn cancel_intention(&mut self, actor: ActorId, id: IntentionId) -> Result<(), GameError> {
        self.cancel_intention_with_step(actor, id, None)
    }

    /// Cancel the exact admitted work and optionally make one ordinary step.
    /// Everything, including queue retirement, token consumption and RNG, commits
    /// together only after movement and schedule admission succeed.
    pub fn cancel_intention_with_step(
        &mut self,
        actor: ActorId,
        id: IntentionId,
        step: Option<tor_world::Direction>,
    ) -> Result<(), GameError> {
        let kind = self.validate_cancel_intention(actor, id)?;
        if let Some(direction) = step {
            return self
                .cancel_preparation_with_step(actor, Some(id), direction, None, None)
                .map(|_| ());
        }
        let mut candidate = self.clone();
        if matches!(kind, CancelIntention::Queue) {
            candidate.intentions.entries.remove(&actor);
        }
        candidate.discard_intention_preparation(actor, id)?;
        candidate.seal_participant_events()?;
        *self = candidate;
        Ok(())
    }

    /// One atomic cancellation-and-movement boundary for human and AI actors.
    /// `expected` names the old preparation; a new AI decision keeps its own queue.
    pub(crate) fn cancel_preparation_with_step(
        &mut self,
        actor: ActorId,
        expected: Option<IntentionId>,
        direction: tor_world::Direction,
        movement_context: Option<MovementContext>,
        ai: Option<(crate::ai::Ai, crate::behavior::Behavior)>,
    ) -> Result<crate::ActionOutcome, GameError> {
        if self.actor_frozen(actor)
            || !self.preparation(actor).is_some_and(|pending| {
                pending.intention == expected && pending.plan.ability_id().is_some()
            })
        {
            return Err(GameError::Schedule(crate::ScheduleError::InvalidIntention));
        }
        let mut candidate = self.clone();
        candidate.begin_action_boundary(actor)?;
        if candidate
            .pending_intention(actor)
            .is_some_and(|queued| Some(queued.id) == expected)
        {
            candidate.intentions.entries.remove(&actor);
        }
        let mut discarded = candidate.actor_outcome(actor)?;
        discarded.discard(candidate.actor_clock(actor))?;
        candidate.apply_outcome(discarded)?;
        if let Some((ai, behavior)) = ai {
            candidate.install_ai_decision(actor, ai, behavior)?;
            candidate.reconcile_recovery_contexts()?;
        }
        let outcome = candidate.escape_step_in_transaction(actor, direction, movement_context)?;
        candidate.seal_participant_events()?;
        *self = candidate;
        Ok(outcome)
    }

    fn discard_intention_preparation(
        &mut self,
        actor: ActorId,
        id: IntentionId,
    ) -> Result<bool, GameError> {
        // Queued work can belong to a detached actor without any preparation.
        // Retire that queue without loading or deriving an actor outcome. Escape
        // steps use their separate ordinary loaded-movement admission above.
        if !self
            .preparation(actor)
            .is_some_and(|pending| pending.intention == Some(id))
        {
            return Ok(false);
        }
        let mut outcome = self.actor_outcome(actor)?;
        outcome.discard(self.actor_clock(actor))?;
        self.apply_outcome(outcome)?;
        Ok(true)
    }

    pub fn suspend_human_intentions(&mut self) {
        // Only the entries that change are written, so other chunks stay shared.
        let human: Vec<ActorId> = self
            .intentions
            .entries
            .values()
            .filter(|intention| {
                intention.origin == IntentionOrigin::Human
                    && intention.state != IntentionState::Suspended
            })
            .map(|intention| intention.actor)
            .collect();
        for actor in human {
            if let Some(intention) = self.intentions.entries.get_mut(&actor) {
                intention.state = IntentionState::Suspended;
            }
        }
    }

    pub fn suspend_intention(&mut self, actor: ActorId, id: IntentionId) -> Result<(), GameError> {
        if !self.is_ai(actor)
            && self
                .preparation(actor)
                .is_some_and(|p| p.intention == Some(id) && p.active)
        {
            self.pause_preparation(actor)
                .ok_or(GameError::Schedule(crate::ScheduleError::InvalidIntention))?;
            return Ok(());
        }
        if self.pending_intention(actor).is_none_or(|entry| {
            entry.id != id
                || entry.origin != IntentionOrigin::Human
                || entry.state != IntentionState::Queued
        }) {
            return Err(GameError::Schedule(crate::ScheduleError::InvalidIntention));
        }
        self.intentions
            .entries
            .get_mut(&actor)
            .expect("checked intention")
            .state = IntentionState::Suspended;
        Ok(())
    }

    fn validate_resume_intention(
        &self,
        actor: ActorId,
        id: IntentionId,
    ) -> Result<ResumeIntention, GameError> {
        if !self.condition_allows_voluntary_input(actor) {
            return Err(GameError::ActorBusy);
        }
        if let Some(queued) = self.pending_intention(actor) {
            if queued.id == id
                && queued.origin == IntentionOrigin::Human
                && queued.state == IntentionState::Suspended
            {
                let action = match &queued.work {
                    IntentionWork::Action(action) => Some(action.clone()),
                    IntentionWork::ResumePreparation { work } => Some(work.action()),
                    IntentionWork::AiDecision => None,
                };
                if action.is_some_and(|action| self.condition_blocks_action(actor, &action)) {
                    return Err(GameError::ActorBusy);
                }
                return Ok(ResumeIntention::Queue);
            }
            return Err(GameError::Schedule(crate::ScheduleError::InvalidIntention));
        }
        let preparation = self
            .preparation(actor)
            .ok_or(GameError::Schedule(crate::ScheduleError::InvalidIntention))?;
        if preparation.intention != Some(id) || preparation.active || self.is_ai(actor) {
            return Err(GameError::Schedule(crate::ScheduleError::InvalidIntention));
        }
        if self.condition_blocks_action(actor, &preparation.plan.work().action()) {
            return Err(GameError::ActorBusy);
        }
        if self.queued_intention_count() >= MAX_QUEUED_INTENTIONS {
            return Err(GameError::Schedule(crate::ScheduleError::QueueFull));
        }
        Ok(ResumeIntention::Preparation {
            work: preparation.plan.work(),
        })
    }

    pub fn resume_intention(&mut self, actor: ActorId, id: IntentionId) -> Result<(), GameError> {
        match self.validate_resume_intention(actor, id)? {
            ResumeIntention::Queue => {
                self.intentions
                    .entries
                    .get_mut(&actor)
                    .expect("checked intention")
                    .state = IntentionState::Queued;
            }
            ResumeIntention::Preparation { work } => {
                self.intentions.entries.insert(
                    actor,
                    QueuedIntention {
                        id,
                        actor,
                        work: IntentionWork::ResumePreparation { work },
                        origin: IntentionOrigin::Human,
                        state: IntentionState::Queued,
                        movement_context: None,
                        terminal_exit_context: None,
                        human_operands: None,
                    },
                );
            }
        }
        Ok(())
    }

    /// An ordinary matching Action also resumes the captured plan, potentially
    /// under a newer queue identity. Deferred AI decisions and genuinely fresh
    /// actions have not selected that existing work and remain ordinary queued work.
    fn condition_pauses_queued_continuation(&self, queued: &QueuedIntention) -> bool {
        self.actors.get(&queued.actor).is_some_and(|state| {
            let Some(pending) = &state.pending else {
                return false;
            };
            let work = pending.plan.work();
            let continues = match &queued.work {
                IntentionWork::ResumePreparation { work: selected } => {
                    pending.intention == Some(queued.id) && work == *selected
                }
                IntentionWork::Action(action) => work.action() == *action,
                IntentionWork::AiDecision => false,
            };
            continues
                && state.combat.as_ref().is_some_and(|combat| {
                    combat
                        .creature()
                        .condition_pauses_preparation(&work.action())
                })
        })
    }

    /// Previously queued continuations cannot silently thaw work. Preserve both
    /// queue and paid-plan identities until a fresh ordinary Resume control.
    pub(crate) fn suspend_condition_denied_continuation(&mut self, actor: ActorId) {
        let suspend = self.pending_intention(actor).is_some_and(|queued| {
            queued.state == IntentionState::Queued
                && self.condition_pauses_queued_continuation(queued)
        });
        if suspend {
            self.intentions
                .entries
                .get_mut(&actor)
                .expect("matched queued resume")
                .state = IntentionState::Suspended;
        }
    }

    pub fn continue_intention_ids(&mut self, later: &Game) {
        self.intentions.ids.continue_from(&later.intentions.ids);
    }

    pub(crate) fn intentions_valid(&self) -> bool {
        let mut ids = BTreeSet::new();
        let owners: BTreeMap<_, _> =
            self.intentions
                .entries
                .values()
                .map(|entry| (entry.id, entry.actor))
                .chain(self.actors.iter().filter_map(|(&actor, state)| {
                    Some((state.pending.as_ref()?.intention?, actor))
                }))
                .collect();
        let mut origins = BTreeSet::new();
        self.intentions.entries.len() <= MAX_QUEUED_INTENTIONS
            && self.intentions.entries.iter().all(|(actor, entry)| {
                actor.0 != 0
                    && *actor == entry.actor
                    && self.intention_issued(entry.id)
                    && ids.insert(entry.id)
                    && match (&entry.work, entry.origin, &entry.human_operands) {
                        (IntentionWork::Action(action), IntentionOrigin::Human, Some(binding)) =>
                            self.human_operands_checkpoint_valid(binding, action),
                        (IntentionWork::Action(_), IntentionOrigin::Human, None) => false,
                        (_, _, None) => true,
                        _ => false,
                    }
                    && (entry.state != IntentionState::Queued
                        || !self.condition_pauses_queued_continuation(entry))
                    && (entry.origin != IntentionOrigin::Travel
                        || (entry.state == IntentionState::Queued
                            && matches!(entry.work, IntentionWork::Action(Action::Move(_)))))
                    && (entry.origin != IntentionOrigin::AutomaticPickup
                        || (entry.state == IntentionState::Queued
                            && matches!(&entry.work, IntentionWork::Action(action) if automatic_pickup_work(action))))
                    && match (&entry.work, entry.movement_context, entry.terminal_exit_context) {
                        (IntentionWork::Action(action), None, Some(context)) => {
                            entry.origin != IntentionOrigin::Travel && context.policy_matches(self, *actor, action)
                        }
                        (IntentionWork::Action(action), Some(context), None) if action.selected_step().is_some() => context.valid(),
                        (work, None, None) => !matches!(work, IntentionWork::Action(action) if action.selected_step().is_some()),
                        _ => false,
                    }
                    && match entry.work.clone() {
                        IntentionWork::Action(Action::ChooseGrowthSource { basis, source }) => {
                            basis.valid()
                                && basis.actor == *actor
                                && source.valid(&self.content.rules)
                        }
                        IntentionWork::Action(Action::Respec {
                            basis,
                            replacement,
                            supplies,
                        }) => {
                            basis.valid()
                                && basis.actor == *actor
                                && replacement.structural_valid(&self.content.rules)
                                && supplies.valid(1)
                        }
                        IntentionWork::Action(Action::ChooseIntellectExpertise { basis, choice }) => {
                            basis.valid() && basis.actor == *actor && choice.structural_valid(&self.content.rules)
                        }
                        IntentionWork::Action(Action::Purchase { basis, purchase }) => {
                            // Stale permanent builds remain queued until execution
                            // reports their ordinary terminal failure. Restore checks
                            // shape, catalog references and owner binding only.
                            basis.valid()
                                && basis.actor == *actor
                                && purchase.structural_valid(&self.content.rules)
                        }
                        IntentionWork::Action(Action::UseAbility {
                            id,
                            invocation,
                            supplies,
                        }) => {
                            self.content.rules.ability(&id).is_some_and(|definition| {
                                    if !definition.invocation.accepts(invocation.kind())
                                        || !supplies.valid(definition.supply_costs.len())
                                    {
                                        return false;
                                    }
                                    if matches!(invocation.aim, crate::abilities::AbilityAim::DirectionalRay { .. } | crate::abilities::AbilityAim::CellRay { .. }) {
                                        return invocation.valid() && matches!(definition.reach, crate::rules::Reach::Sight { .. } | crate::rules::Reach::UntilObstruction);
                                    }
                                    if matches!(invocation.aim, crate::abilities::AbilityAim::DirectionalProjectile { .. } | crate::abilities::AbilityAim::CellProjectile { .. }) {
                                        return invocation.valid() && matches!(definition.reach, crate::rules::Reach::Projectile);
                                    }
                                    let target = invocation.target(*actor);
                                    if !self.actor_issued(target) {
                                        return false;
                                    }
                                    match definition.reach {
                                        crate::rules::Reach::Projectile | crate::rules::Reach::UntilObstruction => false,
                                        crate::rules::Reach::SelfOnly => target == *actor,
                                        crate::rules::Reach::SelfOrAlly { .. } => true,
                                        crate::rules::Reach::Melee
                                        | crate::rules::Reach::Sight { .. }
                                        | crate::rules::Reach::MutualSight { .. } => target != *actor,
                                    }
                                })
                        }
                        IntentionWork::Action(Action::TouchApparentObject { subject, quantity }) => self.actor_issued(subject) && quantity.is_none_or(|n| n == 1),
                        IntentionWork::Action(Action::Escape { hold }) => self.hold_issued(hold),
                        IntentionWork::Action(Action::ExamineTrap { trap }) => trap != 0,
                        IntentionWork::Action(Action::SetDoor { door, .. }) => door != 0,
                        IntentionWork::Action(Action::Identify {choice,item})=>self.intention_issued(choice)&&item.is_none_or(|id|self.item_issued(id)),
                        IntentionWork::Action(Action::Equip { item, slot }) => {
                            item.0 > 0 && slot.0 < 64
                        }
                        IntentionWork::Action(
                            Action::Unequip { item } | Action::Ignite { item } | Action::Extinguish { item }
                            | Action::Read {item}
                            | Action::Zap {item,..}
                            | Action::Drink { item }
                            | Action::Eat { item },
                        ) => item.0 > 0,
                        IntentionWork::Action(
                            Action::Take { item, quantity } | Action::Drop { item, quantity },
                        ) => item.0 != 0 && quantity.is_none_or(|quantity| quantity != 0),
                        IntentionWork::Action(Action::TransferBatch(batch)) => {
                            batch.issued_operands(self)
                        }
                        IntentionWork::Action(Action::Move(_) | Action::Wait | Action::ReturnPlane) => true,
                        IntentionWork::AiDecision => entry.origin == IntentionOrigin::Autonomous,
                        IntentionWork::ResumePreparation { work } => {
                            work.structural_valid(*actor)
                                && entry.origin == IntentionOrigin::Human
                                && if self.actors.contains_key(actor) {
                                    self.preparation(*actor).is_some_and(|preparation| {
                                        preparation.intention == Some(entry.id)
                                            && preparation.plan.work() == work
                                            && !preparation.active
                                    })
                                } else {
                                    self.known_actor_region(*actor).is_some()
                                }
                        }
                    }
            })
            && self
                .actors
                .iter()
                .filter_map(|(actor, state)| Some((*actor, state.pending.as_ref()?)))
                .all(|(actor, preparation)| {
                    (!preparation.plan.needs_item_payment()
                        || preparation.origin_intention().is_some())
                        && preparation.origin_intention().is_none_or(|origin| {
                            self.intention_issued(origin)
                                && preparation
                                    .intention
                                    .is_none_or(|latest| intention_not_before(origin, latest))
                                && origins.insert(origin)
                                && owners.get(&origin).is_none_or(|owner| *owner == actor)
                        })
                        && preparation.intention.is_none_or(|id| {
                            self.intention_issued(id)
                                && (ids.insert(id)
                                    || self.pending_intention(actor).is_some_and(|queued| {
                                        queued.id == id
                                            && queued.work
                                                == IntentionWork::ResumePreparation {
                                                    work: preparation.plan.work(),
                                                }
                                    }))
                        })
                })
    }

    /// A deterministic reaction receives provenance without creating a second
    /// user/AI queue entry or replacing the toucher's current intention.
    pub(crate) fn issue_reaction_intention(
        &mut self,
        actor: ActorId,
    ) -> Result<IntentionId, GameError> {
        let id = self.next_intention_id(actor)?;
        self.intentions.ids.reserve(id.0)?;
        Ok(id)
    }

    pub(crate) fn intention_issued(&self, id: IntentionId) -> bool {
        self.intentions.ids.issued(id.0)
    }
}

/// Whether `latest` could have been issued no earlier than `origin`. Order
/// is admission order only within one namespace: work issued in different
/// regions has no order to check.
pub(crate) fn intention_not_before(origin: IntentionId, latest: IntentionId) -> bool {
    let namespace = |id: IntentionId| id.0 >> crate::identity::SEQUENCE_BITS;
    namespace(origin) != namespace(latest) || origin <= latest
}

#[cfg(test)]
#[path = "intention_tests.rs"]
mod tests;
