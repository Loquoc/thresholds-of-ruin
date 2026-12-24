//! Durable execution of work selected by the simulation-owned scheduler.
use super::*;

#[cfg(test)]
thread_local! {
    /// Makes the simulation refuse every AI turn, as a defect in it would.
    pub(crate) static REFUSE_AI_TURNS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// An automatic admission must immediately follow the named, resolved,
/// player-controlled movement, with the exact physical destination.
pub(super) fn valid_pickup_link<'a>(
    previous: &Record,
    actor: ActorId,
    branch: &BranchId,
    movement: &EntryId,
    destination: tor_world::Location,
    root: impl FnOnce(tor_simulation::IntentionId) -> Option<&'a Record>,
) -> bool {
    let JournalContent::IntentionStarted {
        intention,
        action: Action::Move { .. },
        event: crate::journal::Event::Moved { from, to },
        ..
    } = &previous.entry.content
    else {
        return false;
    };
    &previous.entry.id == movement
        && previous.entry.actor == actor
        && &previous.entry.branch == branch
        && from != to
        && adapt::location(*to) == destination
        && root(*intention).is_some_and(|root| {
            &root.entry.branch == branch
                && matches!(
                    root.entry.admission(),
                    Some((
                        _,
                        crate::journal::AdmittedWork::Human(_)
                            | crate::journal::AdmittedWork::Travel(_, _)
                    ))
                )
                && previous.valid_resolution(root)
        })
}

pub(super) fn stage_pickup_admission(
    game: &mut Game,
    actor: ActorId,
    action: &Action,
    destination: tor_world::Location,
) -> Result<tor_simulation::IntentionId, Failure> {
    let tor_simulation::Action::TransferBatch(batch) = adapt::action(action) else {
        return Err(invalid_archive());
    };
    game.admit_landing_pickup(SimActor(actor.0), destination, batch)
        .map_err(|error| {
            Failure::simulation_failure(error).unwrap_or_else(|| {
                Failure::new(ErrorCode::InvalidAction, "Automatic pickup is unavailable")
            })
        })
}

pub(super) fn admitted_work_matches(work: tor_simulation::IntentionWork, action: &Action) -> bool {
    crate::journal::AdmittedWork::Human(action).matches(work)
}

/// Private lifecycle work can change disclosed preparation/readiness without a turn.
/// Use the same comparison during execution and recovery, retaining the new views.
pub(super) fn validate_preparation_observers(
    before: &Game,
    after: &Game,
    actor: ActorId,
) -> Result<(), Failure> {
    if before.preparation(SimActor(actor.0)) == after.preparation(SimActor(actor.0)) {
        return Ok(());
    }
    for observer in before.loaded_actor_ids().filter(|id| after.has_actor(*id)) {
        before
            .validate_observer_projection(observer)
            .map_err(|_| invalid_archive())?;
        after
            .validate_observer_projection(observer)
            .map_err(|_| invalid_archive())?;
    }
    Ok(())
}
use crate::journal::{IntentionChange, IntentionEnd, IntentionEndKind};

pub(super) fn apply_intention_change(
    game: &mut Game,
    actor: ActorId,
    intention: tor_simulation::IntentionId,
    change: IntentionChange,
) -> Result<(), Failure> {
    match change {
        IntentionChange::Suspended => game.suspend_intention(SimActor(actor.0), intention),
        IntentionChange::Resumed => game.resume_intention(SimActor(actor.0), intention),
        IntentionChange::Cancelled => game.cancel_intention(SimActor(actor.0), intention),
        IntentionChange::Escaped { direction } => game.cancel_intention_with_step(
            SimActor(actor.0),
            intention,
            Some(adapt::simulation_direction(direction)),
        ),
    }
    .map_err(|_| Failure::new(ErrorCode::InvalidAction, "Intention is unavailable"))
}

/// One boundary-owned derivation; no retained cache or change to journal ordering.
#[derive(Default)]
pub(super) struct IntentionChanges {
    pub suspensions: Vec<crate::journal::IntentionSuspension>,
    pub ends: Vec<IntentionEnd>,
    pub actor_visits: usize,
    pub candidate_visits: usize,
    pub event_visits: usize,
}

pub(super) fn derive_intention_changes(
    before: &Game,
    after: &Game,
    entry: &JournalEntry,
    same_branch: bool,
) -> IntentionChanges {
    let _span = tor_simulation::diagnostics::spans::span("intention_derivation");
    let mut changes = IntentionChanges::default();
    if !same_branch {
        return changes;
    }
    // A scanned owner whose payload is unchanged keeps the same preparation in
    // `after`, which yields neither a suspension nor an end. Only intentions
    // some changed actor held can produce either; the entry's own row is
    // seeded with its actor below.
    let relevant: Option<BTreeSet<_>> = after.actors_changed_since(before).map(|changed| {
        changed
            .into_iter()
            .filter_map(|actor| before.preparation(actor)?.intention)
            .collect()
    });
    // Keep independent owners for the two rules: even malformed/reused IDs must
    // retain each old ordered-map insertion/overwrite behavior during recovery,
    // so a relevant row still follows every holder in identity order.
    let mut candidates = BTreeMap::new();
    for (actor, preparation) in before.preparations() {
        let Some(intention) = preparation.intention else {
            continue;
        };
        if relevant
            .as_ref()
            .is_some_and(|relevant| !relevant.contains(&intention))
        {
            continue;
        }
        changes.actor_visits += 1;
        let row = candidates.entry(intention).or_insert((None, None));
        row.1 = Some(actor);
        if preparation.active {
            row.0 = Some(actor);
        }
    }
    let current = entry_intention(&entry.content);
    if let Some(intention) = current {
        let actor = SimActor(entry.actor.0);
        if matches!(
            entry.content,
            JournalContent::IntentionStarted { .. } | JournalContent::IntentionContinued { .. }
        ) {
            // A successful start or continuation owns both rules.
            candidates.insert(intention, (Some(actor), Some(actor)));
        } else {
            candidates.entry(intention).or_insert((None, None)).1 = Some(actor);
        }
    }
    for (intention, (suspension_owner, end_owner)) in candidates {
        changes.candidate_visits += 1;
        if let Some(actor) = suspension_owner {
            if after.preparation(actor).is_some_and(|preparation| {
                !preparation.active && preparation.intention == Some(intention)
            }) && !matches!(entry.content, JournalContent::IntentionChanged {
                intention: changed, change: IntentionChange::Suspended, ..
            } if changed == intention)
            {
                changes
                    .suspensions
                    .push(crate::journal::IntentionSuspension {
                        actor: ActorId(actor.0),
                        intention,
                    });
            }
        }
        if let Some(actor) = end_owner {
            // Ordinary queued work has no same-identity preparation in a detached
            // record. Its explicit cancellation is terminal even while unloaded.
            let cancelled_queue = matches!(&entry.content, JournalContent::IntentionChanged {
                intention: id, change: IntentionChange::Cancelled | IntentionChange::Escaped { .. }, .. } if *id == intention)
                && before.pending_intention(actor).is_some_and(|queued| {
                    queued.id == intention
                        && !matches!(
                            queued.work,
                            tor_simulation::IntentionWork::ResumePreparation { .. }
                        )
                })
                && after.pending_intention(actor).is_none();
            // An immediate start resolves in its own record, even when the
            // same record detaches its actor: only held work waits for return.
            let immediate = current == Some(intention)
                && matches!(&entry.content,
                JournalContent::IntentionStarted { action, .. } if !action.is_prepared());
            if after
                .preparation(actor)
                .is_some_and(|p| p.intention == Some(intention))
                || (!cancelled_queue
                    && !immediate
                    && !after.has_actor(actor)
                    && after.known_actor_region(actor).is_some())
            {
                continue;
            }
            let resolved = after.combat_events().iter().any(|event| {
                changes.event_visits += 1;
                match event {
                    tor_simulation::combat::CombatEvent::EscapeResolved {
                        actor: owner,
                        intention: Some(id),
                        ..
                    }
                    | tor_simulation::combat::CombatEvent::RespecCompleted {
                        actor: owner,
                        intention: Some(id),
                        ..
                    } => *owner == actor && *id == intention,
                    tor_simulation::combat::CombatEvent::EscapeResolved {
                        intention: None, ..
                    } => false,
                    tor_simulation::combat::CombatEvent::RespecCompleted {
                        intention: None,
                        ..
                    } => false,
                    tor_simulation::combat::CombatEvent::SequenceEnded {
                        actor: owner,
                        intention: Some(id),
                        reason: tor_simulation::combat::SequenceEnd::Completed,
                    } => *owner == actor && *id == intention,
                    tor_simulation::combat::CombatEvent::Resolved { .. }
                    | tor_simulation::combat::CombatEvent::SequenceEnded { .. } => false,
                    tor_simulation::combat::CombatEvent::ItemRefused {
                        actor: owner,
                        intention: Some(id),
                        ..
                    }
                    | tor_simulation::combat::CombatEvent::ItemCurseBlocked {
                        actor: owner,
                        intention: Some(id),
                        ..
                    }
                    | tor_simulation::combat::CombatEvent::ItemCompleted {
                        actor: owner,
                        intention: Some(id),
                        ..
                    } => *owner == actor && *id == intention,
                    tor_simulation::combat::CombatEvent::ItemRefused {
                        intention: None, ..
                    }
                    | tor_simulation::combat::CombatEvent::ItemCurseBlocked {
                        intention: None,
                        ..
                    }
                    | tor_simulation::combat::CombatEvent::ItemCompleted {
                        intention: None, ..
                    }
                    | tor_simulation::combat::CombatEvent::Interrupted { .. }
                    | tor_simulation::combat::CombatEvent::Effect { .. }
                    | tor_simulation::combat::CombatEvent::Died { .. } => false,
                }
            });
            let replaced = current != Some(intention)
                && entry.actor.0 == actor.0
                && matches!(&entry.content, JournalContent::Action { action, .. }
                    | JournalContent::IntentionStarted { action, .. } if !matches!(action, Action::Wait));
            changes.ends.push(IntentionEnd { actor: ActorId(actor.0), intention, kind: if resolved || immediate {
                IntentionEndKind::Resolved
            } else if replaced || matches!(&entry.content, JournalContent::IntentionChanged {
                intention: id, change: IntentionChange::Cancelled | IntentionChange::Escaped { .. }, .. } if *id == intention) {
                IntentionEndKind::Cancelled
            } else { IntentionEndKind::Failed } });
        }
    }
    // Existing gameplay/replay tests also exercise an independent pre-refactor
    // oracle. Production performs only the fused derivation.
    #[cfg(test)]
    {
        assert_eq!(
            changes.suspensions,
            derive_intention_suspensions(before, after, entry, same_branch)
        );
        assert_eq!(
            changes.ends,
            derive_intention_ends(before, after, entry, same_branch)
        );
    }
    changes
}

/// The intention an entry starts, continues, fails or cancels.
fn entry_intention(content: &JournalContent) -> Option<tor_simulation::IntentionId> {
    match content {
        JournalContent::IntentionStarted { intention, .. }
        | JournalContent::IntentionContinued { intention, .. }
        | JournalContent::IntentionFailed { intention, .. }
        | JournalContent::IntentionContinuationFailed { intention, .. }
        | JournalContent::IntentionChanged {
            intention,
            change: IntentionChange::Cancelled | IntentionChange::Escaped { .. },
            ..
        } => Some(*intention),
        _ => None,
    }
}

#[cfg(test)]
pub(super) fn derive_intention_suspensions(
    before: &Game,
    after: &Game,
    entry: &JournalEntry,
    same_branch: bool,
) -> Vec<crate::journal::IntentionSuspension> {
    if !same_branch {
        return Vec::new();
    }
    let mut active: BTreeMap<_, _> = before
        .loaded_actor_ids()
        .filter_map(|actor| {
            let preparation = before.preparation(actor)?;
            preparation
                .active
                .then_some((preparation.intention?, actor))
        })
        .collect();
    // A successful start or continuation becomes active within this boundary.
    // Another scheduled effect can interrupt it before the boundary publishes.
    if let JournalContent::IntentionStarted { intention, .. }
    | JournalContent::IntentionContinued { intention, .. } = entry.content
    {
        active.insert(intention, SimActor(entry.actor.0));
    }
    active
        .into_iter()
        .filter_map(|(intention, actor)| {
            let current = after.preparation(actor)?;
            if current.active
                || current.intention != Some(intention)
                || matches!(entry.content, JournalContent::IntentionChanged {
                    intention: changed, change: IntentionChange::Suspended, ..
                } if changed == intention)
            {
                return None;
            }
            Some(crate::journal::IntentionSuspension {
                actor: ActorId(actor.0),
                intention,
            })
        })
        .collect()
}

#[cfg(test)]
pub(super) fn derive_intention_ends(
    before: &Game,
    after: &Game,
    entry: &JournalEntry,
    same_branch: bool,
) -> Vec<IntentionEnd> {
    // Rewind restores another branch's progress; it does not conclude that
    // branch's unfinished work in the restored timeline.
    if !same_branch {
        return Vec::new();
    }
    let mut active: BTreeMap<_, _> = before
        .loaded_actor_ids()
        .filter_map(|actor| Some((before.preparation(actor)?.intention?, actor)))
        .collect();
    let current = match &entry.content {
        JournalContent::IntentionStarted { intention, .. }
        | JournalContent::IntentionFailed { intention, .. }
        | JournalContent::IntentionContinued { intention, .. }
        | JournalContent::IntentionContinuationFailed { intention, .. } => {
            active.insert(*intention, SimActor(entry.actor.0));
            Some(*intention)
        }
        JournalContent::IntentionChanged {
            intention,
            change: IntentionChange::Cancelled | IntentionChange::Escaped { .. },
            ..
        } => {
            active.insert(*intention, SimActor(entry.actor.0));
            Some(*intention)
        }
        _ => None,
    };
    let loaded: std::collections::BTreeSet<_> = after.loaded_actor_ids().collect();
    active.into_iter().filter_map(|(intention, actor)| {
            // Ordinary queued work has no same-identity preparation in a detached
            // record. Its explicit cancellation is terminal even while unloaded.
            let cancelled_queue = matches!(&entry.content, JournalContent::IntentionChanged {
                intention: id, change: IntentionChange::Cancelled | IntentionChange::Escaped { .. }, .. } if *id == intention)
                && before.pending_intention(actor).is_some_and(|queued| {
                    queued.id == intention && !matches!(queued.work, tor_simulation::IntentionWork::ResumePreparation { .. })
                }) && after.pending_intention(actor).is_none();
            let immediate = current == Some(intention) && matches!(&entry.content,
                JournalContent::IntentionStarted { action, .. } if !action.is_prepared());
            if after.preparation(actor).is_some_and(|p| p.intention == Some(intention))
                || (!cancelled_queue && !immediate && !loaded.contains(&actor)
                    && after.known_actor_region(actor).is_some()) {
                return None;
            }
            let resolved = after.combat_events().iter().any(|event| match event {
                tor_simulation::combat::CombatEvent::EscapeResolved { actor: owner, intention: Some(id), .. }
                | tor_simulation::combat::CombatEvent::RespecCompleted { actor: owner, intention: Some(id), .. } => *owner == actor && *id == intention,
                tor_simulation::combat::CombatEvent::EscapeResolved { intention: None, .. } => false,
                tor_simulation::combat::CombatEvent::RespecCompleted { intention: None, .. } => false,
                tor_simulation::combat::CombatEvent::SequenceEnded { actor: owner, intention: Some(id), reason: tor_simulation::combat::SequenceEnd::Completed } => *owner == actor && *id == intention,
                tor_simulation::combat::CombatEvent::Resolved { .. }
                | tor_simulation::combat::CombatEvent::SequenceEnded { .. } => false,
                tor_simulation::combat::CombatEvent::ItemRefused {actor:owner,intention:Some(id),..} | tor_simulation::combat::CombatEvent::ItemCurseBlocked {actor:owner,intention:Some(id),..} | tor_simulation::combat::CombatEvent::ItemCompleted {actor:owner,intention:Some(id),..} => *owner==actor && *id==intention,
                tor_simulation::combat::CombatEvent::ItemRefused {intention:None,..}|tor_simulation::combat::CombatEvent::ItemCurseBlocked {intention:None,..}|tor_simulation::combat::CombatEvent::ItemCompleted {intention:None,..}|tor_simulation::combat::CombatEvent::Interrupted{..}|tor_simulation::combat::CombatEvent::Effect{..}|tor_simulation::combat::CombatEvent::Died{..}=>false,
            });
            let replaced = current != Some(intention) && entry.actor.0 == actor.0
                && matches!(&entry.content, JournalContent::Action { action, .. }
                    | JournalContent::IntentionStarted { action, .. } if !matches!(action, Action::Wait));
            Some(IntentionEnd { actor: ActorId(actor.0), intention, kind: if resolved || immediate {
                IntentionEndKind::Resolved
            } else if replaced || matches!(&entry.content, JournalContent::IntentionChanged {
                intention: id, change: IntentionChange::Cancelled | IntentionChange::Escaped { .. }, .. } if *id == intention) {
                IntentionEndKind::Cancelled
            } else { IntentionEndKind::Failed } })
        }).collect()
}

/// One linkage rule serves live indexed admission and chronological recovery.
pub(super) fn valid_travel_link(
    root: &JournalEntry,
    previous: Option<(&JournalEntry, &JournalEntry)>,
    actor: ActorId,
    branch: &BranchId,
    ordinal: u64,
) -> bool {
    if root.actor != actor
        || &root.branch != branch
        || !matches!(root.content, JournalContent::Travel { .. })
    {
        return false;
    }
    let Some((admitted, resolved)) = previous else {
        return ordinal == 1;
    };
    let JournalContent::TravelIntentionAdmitted {
        intention,
        journey,
        step,
        destination,
        ..
    } = &admitted.content
    else {
        return false;
    };
    journey == &root.id
        && admitted.actor == actor
        && &admitted.branch == branch
        && step.checked_add(1) == Some(ordinal)
        && resolved.actor == actor
        && &resolved.branch == branch
        && matches!(&resolved.content, JournalContent::IntentionStarted {
            admission, intention: id, event: crate::journal::Event::Moved { to, .. }, ..
        } if admission == &admitted.id && id == intention && *to == crate::adapt::position(*destination))
        && resolved.intention_ends.iter().any(|end| {
            end.actor == actor
                && end.intention == *intention
                && end.kind == IntentionEndKind::Resolved
        })
}

impl Engine {
    /// One AI turn: admit the actor's decision and execute it in a single
    /// candidate, committed as one record that is its own admission.
    pub(super) fn execute_ai_turn(
        &mut self,
        actor: ActorId,
        recorded_id: Option<EntryId>,
        profile: Option<&mut CommandProfile>,
        replaying_failure: bool,
    ) -> Result<CommandResult, Failure> {
        if !self.is_ai(actor)
            || self.next_actor() != Some(actor)
            || self.next_intention_actor().is_some()
        {
            return Err(Failure::new(
                ErrorCode::InvalidAction,
                "Scenario AI is not ready",
            ));
        }
        self.try_execute_intention(recorded_id, profile, replaying_failure, Some(actor))?
            .ok_or_else(invalid_archive)
    }

    pub(crate) fn admit_travel(
        &mut self,
        actor: ActorId,
        journey: &EntryId,
        ordinal: u64,
        step: tor_simulation::TravelStep,
    ) -> Result<CommandResult, Failure> {
        self.admit_travel_inner(actor, journey, ordinal, step, None)
    }

    pub(super) fn admit_travel_inner(
        &mut self,
        actor: ActorId,
        journey: &EntryId,
        ordinal: u64,
        step: tor_simulation::TravelStep,
        recorded_id: Option<EntryId>,
    ) -> Result<CommandResult, Failure> {
        let unavailable = || Failure::new(ErrorCode::InvalidAction, "Journey step is unavailable");
        let source = self.history_index.find(journey).ok_or_else(unavailable)?;
        let root = &self.archive.records[source].entry;
        let previous = match self.history_index.latest_travel_boundary(journey) {
            None => None,
            Some(position) => {
                let admitted = &self.archive.records[position].entry;
                let (id, _) = admitted.content.admission().ok_or_else(unavailable)?;
                let resolved = self
                    .history_index
                    .intention_resolution(self.branch(), id)
                    .ok_or_else(unavailable)?;
                Some((admitted, &self.archive.records[resolved].entry))
            }
        };
        if !valid_travel_link(root, previous, actor, self.branch(), ordinal)
            || self.next_actor() != Some(actor)
        {
            return Err(unavailable());
        }
        let mut candidate = self.capture_command_candidate(None);
        let Some(Action::Move { direction }) =
            adapt::recorded_action(tor_simulation::Action::Move(step.direction))
        else {
            return Err(unavailable());
        };
        let content = match candidate
            .game
            .admit_travel_intention(SimActor(actor.0), step)
        {
            Ok(intention) => JournalContent::TravelIntentionAdmitted {
                intention,
                journey: journey.clone(),
                step: ordinal,
                action: Action::Move { direction },
                destination: step.destination,
            },
            Err(tor_simulation::GameError::TravelBlockedByClosedDoor) => {
                JournalContent::TravelStopped {
                    journey: journey.clone(),
                    step: ordinal,
                    direction,
                    destination: step.destination,
                    obstruction: tor_protocol::TravelObstruction::ClosedDoor,
                }
            }
            Err(_) => return Err(unavailable()),
        };
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id: recorded_id.unwrap_or_else(|| self.next_entry_id()),
            branch: candidate.branch().clone(),
            actor,
            tick: self.game.tick(),
            author: Author::Backend {
                component: "scheduler".into(),
            },
            audience: Audience::Private,
            content,
        };
        self.commit_candidate(candidate, entry, None, None)
    }

    /// Settle a pending journey step without permitting manual human resumption.
    pub(crate) fn cancel_travel(
        &mut self,
        actor: ActorId,
    ) -> Result<Option<CommandResult>, Failure> {
        self.cancel_travel_inner(actor, None)
    }

    pub(super) fn cancel_travel_inner(
        &mut self,
        actor: ActorId,
        recorded_id: Option<EntryId>,
    ) -> Result<Option<CommandResult>, Failure> {
        let Some(queued) = self.game.pending_intention(SimActor(actor.0)) else {
            return Ok(None);
        };
        if queued.origin != tor_simulation::IntentionOrigin::Travel {
            return Ok(None);
        }
        let intention = queued.id;
        let source = self
            .history_index
            .intention_admission(intention)
            .ok_or_else(invalid_archive)?;
        let root = &self.archive.records[source].entry;
        if root.actor != actor
            || !root
                .admission()
                .is_some_and(|(_, work)| work.matches_intention(queued))
        {
            return Err(invalid_archive());
        }
        let admission = root.id.clone();
        let mut candidate = self.capture_command_candidate(None);
        apply_intention_change(
            &mut candidate.game,
            actor,
            intention,
            IntentionChange::Cancelled,
        )?;
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id: recorded_id.unwrap_or_else(|| self.next_entry_id()),
            branch: candidate.branch().clone(),
            actor,
            tick: self.game.tick(),
            author: Author::Backend {
                component: "scheduler".into(),
            },
            audience: Audience::Actor,
            content: JournalContent::IntentionChanged {
                admission,
                intention,
                change: IntentionChange::Cancelled,
            },
        };
        self.commit_candidate(candidate, entry, None, None)
            .map(Some)
    }

    /// Existing admission identity for scoped retryable execution notices.
    pub(crate) fn queued_intention_admission(&self, actor: ActorId) -> Option<&EntryId> {
        let queued = self.game.pending_intention(SimActor(actor.0))?;
        let source = self.history_index.intention_admission(queued.id)?;
        Some(&self.archive.records[source].entry.id)
    }

    pub(crate) fn queued_travel_admission(&self, actor: ActorId) -> Option<&EntryId> {
        let queued = self.game.pending_intention(SimActor(actor.0))?;
        if queued.origin != tor_simulation::IntentionOrigin::Travel {
            return None;
        }
        let source = self.history_index.intention_admission(queued.id)?;
        Some(&self.archive.records[source].entry.id)
    }

    pub(crate) fn next_intention_origin(&self) -> Option<tor_simulation::IntentionOrigin> {
        let actor = self.game.next_intention_actor()?;
        Some(self.game.pending_intention(actor)?.origin)
    }
    pub(crate) fn queued_human_actors(&self) -> Vec<ActorId> {
        self.queued_actors(tor_simulation::IntentionOrigin::Human)
    }
    pub(crate) fn queued_travel_actors(&self) -> Vec<ActorId> {
        self.queued_actors(tor_simulation::IntentionOrigin::Travel)
    }
    fn queued_actors(&self, origin: tor_simulation::IntentionOrigin) -> Vec<ActorId> {
        self.game
            .queued_intentions()
            .filter(|queued| queued.origin == origin)
            .map(|queued| ActorId(queued.actor.0))
            .collect()
    }

    pub(crate) fn suspend_queued_intention(
        &mut self,
        actor: ActorId,
    ) -> Result<Option<CommandResult>, Failure> {
        self.suspend_queued_intention_inner(actor, None)
    }

    pub(super) fn suspend_queued_intention_inner(
        &mut self,
        actor: ActorId,
        recorded_id: Option<EntryId>,
    ) -> Result<Option<CommandResult>, Failure> {
        let Some(queued) = self.game.pending_intention(SimActor(actor.0)) else {
            return Ok(None);
        };
        if queued.origin != tor_simulation::IntentionOrigin::Human
            || queued.state == tor_simulation::IntentionState::Suspended
        {
            return Ok(None);
        }
        let source = self
            .history_index
            .intention_admission(queued.id)
            .ok_or_else(invalid_archive)?;
        let admission = self.archive.records[source].entry.id.clone();
        self.suspend_intention_admission(actor, &admission, recorded_id)
            .map(Some)
    }

    pub(super) fn suspend_intention_admission(
        &mut self,
        actor: ActorId,
        admission: &EntryId,
        recorded_id: Option<EntryId>,
    ) -> Result<CommandResult, Failure> {
        let mut candidate = self.capture_command_candidate(None);
        let content = self.prepare_intention_change(
            &mut candidate,
            actor,
            admission,
            IntentionChange::Suspended,
        )?;
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id: recorded_id.unwrap_or_else(|| self.next_entry_id()),
            branch: candidate.branch().clone(),
            actor,
            tick: self.game.tick(),
            author: Author::Backend {
                component: "scheduler".into(),
            },
            audience: Audience::Actor,
            content,
        };
        self.commit_candidate(candidate, entry, None, None)
    }

    pub(super) fn prepare_intention_change(
        &mut self,
        candidate: &mut Candidate,
        actor: ActorId,
        admission: &EntryId,
        change: IntentionChange,
    ) -> Result<JournalContent, Failure> {
        let unavailable = || Failure::new(ErrorCode::InvalidAction, "Intention is unavailable");
        let source = self.history_index.find(admission).ok_or_else(unavailable)?;
        let admitted = &self.archive.records[source].entry;
        let JournalContent::IntentionAdmitted {
            intention,
            action,
            human_operands,
        } = &admitted.content
        else {
            return Err(unavailable());
        };
        let original = adapt::action(action);
        let queued_matches = candidate
            .game
            .pending_intention(SimActor(actor.0))
            .is_some_and(|queued| {
                queued.id == *intention
                    && queued.origin == tor_simulation::IntentionOrigin::Human
                    && queued.human_operands.as_ref() == Some(human_operands)
                    && admitted_work_matches(queued.work.clone(), action)
            });
        let preparation_matches = candidate
            .game
            .preparation(SimActor(actor.0))
            .is_some_and(|p| {
                p.intention == Some(*intention)
                    && p.plan.work().action() == original
                    && !candidate.game.is_ai(SimActor(actor.0))
            });
        if admitted.actor != actor || !(queued_matches || preparation_matches) {
            return Err(unavailable());
        }
        let intention = *intention;
        if let IntentionChange::Escaped { direction } = change {
            match candidate
                .game
                .cancel_intention_with_step_for_host(
                    SimActor(actor.0),
                    intention,
                    Some(adapt::simulation_direction(direction)),
                )
                .map_err(|_| unavailable())?
            {
                CandidateStep::Settled(()) => {}
                CandidateStep::AwaitingRegions(()) => {
                    candidate.settle_action_entry(self.regions.as_mut(), None)?;
                }
            }
        } else {
            apply_intention_change(&mut candidate.game, actor, intention, change)?;
        }
        validate_preparation_observers(&self.game, &candidate.game, actor)?;
        Ok(JournalContent::IntentionChanged {
            admission: admission.clone(),
            intention,
            change,
        })
    }
    fn status_for_intention(
        &self,
        id: tor_simulation::IntentionId,
        branch: &BranchId,
        phase: IntentionPhase,
    ) -> Option<IntentionStatus> {
        self.status_for_intention_at(id, branch, phase, None)
    }

    fn status_for_intention_at(
        &self,
        id: tor_simulation::IntentionId,
        branch: &BranchId,
        phase: IntentionPhase,
        incoming: Option<&JournalEntry>,
    ) -> Option<IntentionStatus> {
        let entry = if let Some(entry) = incoming.filter(|entry| {
            matches!(
                &entry.content,
                JournalContent::IntentionAdmitted { intention, .. } if *intention == id
            )
        }) {
            entry
        } else {
            &self.archive.records[self.history_index.intention_admission(id)?].entry
        };
        if !matches!(entry.content, JournalContent::IntentionAdmitted { .. }) {
            return None;
        }
        Some(IntentionStatus {
            actor: entry.actor,
            branch: branch.clone(),
            intention: IntentionId(entry.id.0.clone()),
            entry_id: entry.id.clone(),
            phase,
        })
    }

    /// Derived actor permissions contain only journal-filtered opaque identities;
    /// Session applies controller/role policy and assigns the transport revision.
    pub(crate) fn input_readiness(&self, actor: ActorId) -> tor_protocol::Readiness {
        self.input_readiness_at(&self.game, self.branch(), actor, None)
    }

    pub(super) fn input_readiness_at(
        &self,
        game: &Game,
        branch: &BranchId,
        actor: ActorId,
        incoming: Option<&JournalEntry>,
    ) -> tor_protocol::Readiness {
        let input = game.intention_input(SimActor(actor.0));
        let terminal = game.run_outcome().terminal;
        let mut readiness = tor_protocol::Readiness {
            revision: 0,
            admission: input.slot_available
                && game.alive(SimActor(actor.0))
                && !game.is_ai(SimActor(actor.0))
                && !terminal,
            resume: Vec::new(),
            cancel: Vec::new(),
        };
        for control in input.controls() {
            let Some(status) = self.status_for_intention_at(
                control.intention,
                branch,
                IntentionPhase::Queued,
                incoming,
            ) else {
                continue;
            };
            if control.can_resume && !terminal {
                readiness.resume.push(status.intention.clone());
            }
            if control.can_cancel {
                readiness.cancel.push(status.intention);
            }
        }
        readiness
    }

    pub(crate) fn pending_intentions(&self, actor: ActorId) -> Vec<IntentionStatus> {
        self.pending_intentions_at(&self.game, self.branch(), actor, None)
    }

    pub(super) fn pending_intentions_at(
        &self,
        game: &Game,
        branch: &BranchId,
        actor: ActorId,
        incoming: Option<&JournalEntry>,
    ) -> Vec<IntentionStatus> {
        game.intention_input(SimActor(actor.0))
            .controls()
            .filter_map(|control| {
                let phase = match control.state {
                    tor_simulation::IntentionControlState::Queued => IntentionPhase::Queued,
                    tor_simulation::IntentionControlState::Suspended => IntentionPhase::Suspended,
                    tor_simulation::IntentionControlState::Started => IntentionPhase::Started,
                    tor_simulation::IntentionControlState::Paused => IntentionPhase::Paused,
                };
                self.status_for_intention_at(control.intention, branch, phase, incoming)
            })
            .collect()
    }

    fn end_phase(kind: IntentionEndKind) -> IntentionPhase {
        match kind {
            IntentionEndKind::Resolved => IntentionPhase::Resolved,
            IntentionEndKind::Failed => IntentionPhase::Failed,
            IntentionEndKind::Cancelled => IntentionPhase::Cancelled,
        }
    }

    pub(crate) fn outcome_work_changes(
        &self,
        result: &CommandResult,
        actor: ActorId,
        before: &tor_protocol::OutcomeObservation,
    ) -> Vec<tor_protocol::OutcomeFact> {
        use tor_protocol::{ItemWorkKind, OutcomeFact, OutcomeWork, OutcomeWorkChange};

        let entry = &result.entry;
        let admission = |id| {
            let root = &self.archive.records[self.history_index.intention_admission(id)?].entry;
            match &root.content {
                JournalContent::IntentionAdmitted { action, .. }
                    if root.actor == actor && action.advancement_basis().is_none() =>
                {
                    Some((IntentionId(root.id.0.clone()), action))
                }
                _ => None,
            }
        };
        let replacement = match &entry.content {
            JournalContent::IntentionStarted { intention, .. } if entry.actor == actor => {
                admission(*intention).map(|(id, _)| id)
            }
            _ => None,
        };
        let subject = |action: &Action| {
            if let Some((work, item)) =
                ItemWorkKind::from_action(&self.encode_action(actor, action))
            {
                let name = before
                    .inventory
                    .iter()
                    .find(|row| row.id == item)
                    .map(|row| row.name.text.clone())
                    .filter(|name| {
                        !name.trim().is_empty()
                            && name.len() <= 256
                            && !name.chars().any(char::is_control)
                    });
                return OutcomeWork::Item { work, name };
            }
            if let Action::UseAbility { id, .. } = action {
                if let Some(owner) = self.game.creature(SimActor(actor.0)) {
                    if let Some(definition) = owner.build().ruleset().ability(id) {
                        return if definition.basic_attack {
                            OutcomeWork::Attack
                        } else {
                            OutcomeWork::Ability {
                                name: definition.name.clone(),
                            }
                        };
                    }
                }
            }
            OutcomeWork::Action
        };
        let changes = entry.intention_ends.iter().filter(|end| end.actor == actor).filter_map(|end| {
            let (intention, action) = admission(end.intention)?;
            let change = match end.kind {
                IntentionEndKind::Resolved => return None,
                IntentionEndKind::Failed => OutcomeWorkChange::Failed,
                IntentionEndKind::Cancelled => match &replacement {
                    Some(next) if next != &intention => {
                        // Re-admitting identical paid work continues the same preparation.
                        if matches!(&entry.content, JournalContent::IntentionStarted { action: next_action, .. } if next_action == action) {
                            return None;
                        }
                        OutcomeWorkChange::Replaced { replacement: next.clone() }
                    }
                    _ => OutcomeWorkChange::Cancelled,
                },
            };
            Some(OutcomeFact::OwnWorkChanged { intention, work: subject(action), change })
        });
        let pauses = entry
            .intention_suspensions
            .iter()
            .filter(|pause| pause.actor == actor)
            .filter_map(|pause| {
                let (intention, action) = admission(pause.intention)?;
                Some(OutcomeFact::OwnWorkChanged {
                    intention,
                    work: subject(action),
                    change: OutcomeWorkChange::Paused,
                })
            });
        changes.chain(pauses).collect()
    }

    pub(crate) fn intention_updates(&self, result: &CommandResult) -> Vec<IntentionStatus> {
        let mut updates: Vec<_> = result
            .entry
            .intention_ends
            .iter()
            .filter_map(|end| {
                self.status_for_intention(
                    end.intention,
                    &result.entry.branch,
                    Self::end_phase(end.kind),
                )
            })
            .collect();
        updates.extend(
            result
                .entry
                .intention_suspensions
                .iter()
                .filter_map(|suspension| {
                    self.status_for_intention(
                        suspension.intention,
                        &result.entry.branch,
                        IntentionPhase::Paused,
                    )
                }),
        );
        if let Some(status) = self.intention_status(result) {
            if !updates
                .iter()
                .any(|update| update.intention == status.intention)
            {
                updates.push(status);
            }
        }
        updates
    }

    pub(crate) fn intention_status(&self, result: &CommandResult) -> Option<IntentionStatus> {
        if let JournalContent::IntentionStarted { admission, .. }
        | JournalContent::IntentionFailed { admission, .. }
        | JournalContent::IntentionContinued { admission, .. }
        | JournalContent::IntentionContinuationFailed { admission, .. } = &result.entry.content
        {
            let root = &self.archive.records[self.history_index.find(admission)?].entry;
            if !matches!(root.content, JournalContent::IntentionAdmitted { .. }) {
                return None;
            }
        }
        match &result.entry.content {
            JournalContent::IntentionChanged {
                intention, change, ..
            } => self.status_for_intention(
                *intention,
                &result.entry.branch,
                match change {
                    IntentionChange::Suspended => {
                        if self
                            .game
                            .pending_intention(SimActor(result.entry.actor.0))
                            .is_some_and(|queued| queued.id == *intention)
                        {
                            IntentionPhase::Suspended
                        } else {
                            IntentionPhase::Paused
                        }
                    }
                    IntentionChange::Resumed => IntentionPhase::Queued,
                    IntentionChange::Cancelled | IntentionChange::Escaped { .. } => {
                        IntentionPhase::Cancelled
                    }
                },
            ),
            JournalContent::IntentionAdmitted { .. } => {
                let RequestReceipt::Admitted {
                    actor,
                    branch,
                    intention,
                    entry_id,
                    phase,
                } = self.request_receipt(result)
                else {
                    unreachable!("admission receipt");
                };
                Some(IntentionStatus {
                    actor,
                    branch,
                    intention,
                    entry_id,
                    phase,
                })
            }
            JournalContent::IntentionStarted {
                admission,
                intention,
                event,
                ..
            }
            | JournalContent::IntentionContinued {
                admission,
                intention,
                event,
                ..
            } => Some(IntentionStatus {
                actor: result.entry.actor,
                branch: result.entry.branch.clone(),
                intention: IntentionId(admission.0.clone()),
                entry_id: admission.clone(),
                phase: if let Some(end) = result
                    .entry
                    .intention_ends
                    .iter()
                    .find(|end| end.intention == *intention)
                {
                    Self::end_phase(end.kind)
                } else if matches!(
                    event,
                    crate::journal::Event::AbilityStarted { .. }
                        | crate::journal::Event::EscapeStarted { .. }
                        | crate::journal::Event::ItemStarted { .. }
                        | crate::journal::Event::RespecStarted
                ) {
                    IntentionPhase::Started
                } else {
                    IntentionPhase::Resolved
                },
            }),
            JournalContent::IntentionFailed { admission, .. }
            | JournalContent::IntentionContinuationFailed { admission, .. } => {
                Some(IntentionStatus {
                    actor: result.entry.actor,
                    branch: result.entry.branch.clone(),
                    intention: IntentionId(admission.0.clone()),
                    entry_id: admission.clone(),
                    phase: IntentionPhase::Failed,
                })
            }
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn has_pending_intention(&self, actor: ActorId) -> bool {
        self.game.pending_intention(SimActor(actor.0)).is_some()
    }

    pub(crate) fn next_intention_actor(&self) -> Option<ActorId> {
        self.game
            .next_intention_actor()
            .map(|actor| ActorId(actor.0))
    }

    pub(crate) fn request_receipt(&self, result: &CommandResult) -> RequestReceipt {
        self.request_receipt_for_entry(&result.entry)
    }

    pub(crate) fn request_receipt_for_entry(
        &self,
        entry: &crate::journal::JournalEntry,
    ) -> RequestReceipt {
        let JournalContent::IntentionAdmitted { intention, .. } = entry.content else {
            return RequestReceipt::Immediate {
                actor: entry.actor,
                branch: entry.branch.clone(),
                entry_id: Some(entry.id.clone()),
            };
        };
        let phase = if let Some(index) = self.history_index.intention_end(&entry.branch, intention)
        {
            let end = self.archive.records[index]
                .entry
                .intention_ends
                .iter()
                .find(|end| end.intention == intention)
                .expect("derived conclusion index");
            Self::end_phase(end.kind)
        } else if let Some(phase) = (self.branch() == &entry.branch)
            .then(|| {
                self.pending_intentions(entry.actor)
                    .into_iter()
                    .find(|status| status.entry_id == entry.id)
                    .map(|status| status.phase)
            })
            .flatten()
        {
            phase
        } else {
            self.history_index
                .intention_resolution(&entry.branch, intention)
                .map(|index| match self.archive.records[index].entry.content {
                    JournalContent::IntentionStarted {
                        event:
                            crate::journal::Event::AbilityStarted { .. }
                            | crate::journal::Event::EscapeStarted { .. }
                            | crate::journal::Event::ItemStarted { .. }
                            | crate::journal::Event::RespecStarted,
                        ..
                    }
                    | JournalContent::IntentionContinued {
                        event:
                            crate::journal::Event::AbilityStarted { .. }
                            | crate::journal::Event::EscapeStarted { .. }
                            | crate::journal::Event::ItemStarted { .. }
                            | crate::journal::Event::RespecStarted,
                        ..
                    } => IntentionPhase::Started,
                    JournalContent::IntentionStarted { .. } => IntentionPhase::Resolved,
                    JournalContent::IntentionContinued { .. } => IntentionPhase::Resolved,
                    JournalContent::IntentionFailed { .. }
                    | JournalContent::IntentionContinuationFailed { .. } => IntentionPhase::Failed,
                    _ => unreachable!("resolution index contains lifecycle records"),
                })
                .unwrap_or_else(|| {
                    if self.branch() != &entry.branch {
                        IntentionPhase::Cancelled
                    } else if self
                        .game
                        .pending_intention(SimActor(entry.actor.0))
                        .is_some_and(|pending| {
                            pending.id == intention
                                && pending.state == tor_simulation::IntentionState::Suspended
                        })
                    {
                        IntentionPhase::Suspended
                    } else {
                        IntentionPhase::Queued
                    }
                })
        };
        RequestReceipt::Admitted {
            actor: entry.actor,
            branch: entry.branch.clone(),
            intention: IntentionId(entry.id.0.clone()),
            entry_id: entry.id.clone(),
            phase,
        }
    }

    /// Live selection only. The caller still owns opt-in, control authority and admission.
    pub(crate) fn plan_pickup_after_move(
        &self,
        movement: &CommandResult,
        categories: &[tor_simulation::ItemClass],
        recover_own: bool,
    ) -> Result<Option<tor_simulation::TransferBatch>, tor_simulation::GameError> {
        let Some(landing) = movement.pickup_landing else {
            return Ok(None);
        };
        if movement.duplicate
            || &movement.entry.branch != self.branch()
            || !self
                .archive
                .records
                .last()
                .is_some_and(|record| record.entry == movement.entry)
        {
            return Ok(None);
        }
        self.game
            .plan_landing_pickup(landing, categories, recover_own)
    }

    pub(crate) fn admit_planned_landing_pickup(
        &mut self,
        movement: &CommandResult,
        batch: tor_simulation::TransferBatch,
    ) -> Result<CommandResult, Failure> {
        let JournalContent::IntentionStarted {
            event: crate::journal::Event::Moved { to, .. },
            ..
        } = &movement.entry.content
        else {
            return Err(invalid_archive());
        };
        let action = adapt::recorded_action(tor_simulation::Action::TransferBatch(batch))
            .ok_or_else(invalid_archive)?;
        self.admit_pickup_inner(
            movement.entry.actor,
            &movement.entry.id,
            action,
            adapt::location(*to),
            None,
        )
    }

    pub(super) fn admit_pickup_inner(
        &mut self,
        actor: ActorId,
        movement: &EntryId,
        action: Action,
        destination: tor_world::Location,
        recorded_id: Option<EntryId>,
    ) -> Result<CommandResult, Failure> {
        let unavailable =
            || Failure::new(ErrorCode::InvalidAction, "Automatic pickup is unavailable");
        let previous = self.archive.records.last().ok_or_else(unavailable)?;
        if !valid_pickup_link(
            previous,
            actor,
            self.branch(),
            movement,
            destination,
            |id| {
                self.history_index
                    .intention_admission(id)
                    .map(|i| &self.archive.records[i])
            },
        ) {
            return Err(unavailable());
        }
        let mut candidate = self.capture_command_candidate(None);
        let intention = stage_pickup_admission(&mut candidate.game, actor, &action, destination)?;
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id: recorded_id.unwrap_or_else(|| self.next_entry_id()),
            branch: candidate.branch().clone(),
            actor,
            tick: self.game.tick(),
            author: Author::Backend {
                component: "scheduler".into(),
            },
            audience: Audience::Private,
            content: JournalContent::AutomaticPickupAdmitted {
                intention,
                movement: movement.clone(),
                action,
                destination,
            },
        };
        self.commit_candidate(candidate, entry, None, None)
    }

    pub fn execute_next_intention(&mut self) -> Result<Option<CommandResult>, Failure> {
        self.execute_intention(None)
    }

    pub(super) fn execute_intention(
        &mut self,
        recorded_id: Option<EntryId>,
    ) -> Result<Option<CommandResult>, Failure> {
        self.execute_intention_profiled(recorded_id, None, false)
    }

    pub(super) fn execute_intention_profiled(
        &mut self,
        recorded_id: Option<EntryId>,
        profile: Option<&mut CommandProfile>,
        replaying_failure: bool,
    ) -> Result<Option<CommandResult>, Failure> {
        let live = recorded_id.is_none();
        match self.try_execute_intention(recorded_id, profile, replaying_failure, None) {
            Err(error)
                if live
                    && error.rollback_error.is_some()
                    && self.next_intention_origin()
                        == Some(tor_simulation::IntentionOrigin::Human) =>
            {
                let actor = self.next_intention_actor().ok_or_else(invalid_archive)?;
                self.retire_rolled_back_intention(actor, None, error.rollback_error)
                    .map(Some)
            }
            result => result,
        }
    }

    /// Start again from the committed world. The failed execution's candidate,
    /// including its RNG, time, inventory and staged region writes, was discarded.
    pub(super) fn retire_rolled_back_intention(
        &mut self,
        actor: ActorId,
        recorded_id: Option<EntryId>,
        reason: Option<tor_simulation::GameError>,
    ) -> Result<CommandResult, Failure> {
        let mut candidate = self.capture_command_candidate(None);
        let (intention, continuation) =
            retire_selected_human_intention(&mut candidate.game, actor)?;
        let index = self
            .history_index
            .intention_admission(intention)
            .ok_or_else(invalid_archive)?;
        let admitted = &self.archive.records[index].entry;
        let JournalContent::IntentionAdmitted { action, .. } = &admitted.content else {
            return Err(invalid_archive());
        };
        let kind = action.rollback_action();
        let admission = admitted.id.clone();
        let cause = crate::journal::FailureCause::HostRollback;
        let content = if continuation {
            JournalContent::IntentionContinuationFailed {
                admission: admission.clone(),
                intention,
                cause,
            }
        } else {
            JournalContent::IntentionFailed {
                admission: admission.clone(),
                intention,
                cause,
                refusal: None,
            }
        };
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id: recorded_id.unwrap_or_else(|| self.next_entry_id()),
            branch: candidate.branch().clone(),
            actor,
            tick: self.game.tick(),
            author: Author::Backend {
                component: "scheduler".into(),
            },
            audience: Audience::Actor,
            content,
        };
        validate_preparation_observers(&self.game, &candidate.game, actor)?;
        let mut result = self.commit_candidate(candidate, entry, None, None)?;
        result.intention_failure =
            reason.map(|failure| (admission, OwnerIntentionFailure::RolledBack(kind, failure)));
        Ok(result)
    }

    /// Execute the selected queued intention, or with `ai_turn`, first admit
    /// that AI actor's decision in the same candidate.
    fn try_execute_intention(
        &mut self,
        recorded_id: Option<EntryId>,
        mut profile: Option<&mut CommandProfile>,
        replaying_failure: bool,
        ai_turn: Option<ActorId>,
    ) -> Result<Option<CommandResult>, Failure> {
        let mut candidate = self.capture_command_candidate(profile.as_deref_mut());
        let turn = ai_turn
            .map(|actor| {
                candidate
                    .game
                    .admit_ai_intention(SimActor(actor.0))
                    .map_err(|_| {
                        Failure::new(ErrorCode::InvalidAction, "Scenario AI has no queue slot")
                    })
            })
            .transpose()?;
        let started = Instant::now();
        let execution = if replaying_failure {
            candidate.game.replay_failed_intention_for_host()
        } else {
            candidate.game.execute_next_intention_for_host()
        };
        #[cfg(feature = "read-sets")]
        crate::access_log::host_phase();
        let Some(execution) = execution else {
            return Ok(None);
        };
        if let Some(profile) = profile.as_deref_mut() {
            profile.simulation_transition += started.elapsed();
            profile.simulation_transitions += 1;
        }
        let execution = match execution {
            CandidateStep::Settled(execution) => execution,
            CandidateStep::AwaitingRegions(execution) => {
                candidate.settle_action_entry(self.regions.as_mut(), profile.as_deref_mut())?;
                execution
            }
        };
        #[cfg(test)]
        let execution = if ai_turn.is_some() && REFUSE_AI_TURNS.with(std::cell::Cell::get) {
            candidate = self.capture_command_candidate(None);
            let actor = execution.intention.actor;
            let id = candidate.game.admit_ai_intention(actor).unwrap();
            candidate.game.cancel_intention(actor, id).unwrap();
            tor_simulation::IntentionExecution {
                outcome: Err(tor_simulation::GameError::InvalidLocation),
                action: None,
                ..execution
            }
        } else {
            execution
        };
        let actor = ActorId(execution.intention.actor.0);
        let intention = execution.intention.id;
        let id = recorded_id.clone().unwrap_or_else(|| self.next_entry_id());
        let (admission, admitted_work) = match turn {
            // The turn's record is its own admission.
            Some(turn) => {
                let work = crate::journal::AdmittedWork::AutonomousDecision;
                if turn != intention
                    || ai_turn != Some(actor)
                    || !work.matches_intention(&execution.intention)
                {
                    return Err(invalid_archive());
                }
                (id.clone(), work)
            }
            None => {
                let source = self
                    .history_index
                    .intention_admission(intention)
                    .ok_or_else(invalid_archive)?;
                let admitted = &self.archive.records[source].entry;
                let Some((admitted_id, admitted_work)) = admitted.admission() else {
                    return Err(invalid_archive());
                };
                if admitted.actor != actor
                    || admitted_id != intention
                    || !admitted_work.matches_intention(&execution.intention)
                {
                    return Err(invalid_archive());
                }
                (admitted.id.clone(), admitted_work)
            }
        };
        let continuation = matches!(
            execution.intention.work,
            tor_simulation::IntentionWork::ResumePreparation { .. }
        );
        let mut intention_failure = None;
        let mut pickup_landing = None;
        let content = match execution.outcome {
            Ok(outcome) => {
                let action = execution
                    .action
                    .and_then(adapt::recorded_action)
                    .ok_or_else(invalid_archive)?;
                let outcome = self.resolve_action_transition(
                    &mut candidate,
                    actor,
                    &action,
                    Some(outcome),
                    profile.as_deref_mut(),
                )?;
                if recorded_id.is_none()
                    && !continuation
                    && execution.intention.origin != tor_simulation::IntentionOrigin::Autonomous
                    && matches!(action, Action::Move { .. })
                {
                    pickup_landing = tor_simulation::PickupLanding::from_outcome(&outcome);
                }
                let residency = self.residency_for(&candidate);
                candidate.transition(self.regions.as_mut(), profile.as_deref_mut(), residency)?;
                if continuation {
                    JournalContent::IntentionContinued {
                        admission,
                        intention,
                        action,
                        event: adapt::action_event(outcome).ok_or_else(invalid_archive)?,
                    }
                } else {
                    JournalContent::IntentionStarted {
                        admission,
                        intention,
                        action,
                        event: adapt::action_event(outcome).ok_or_else(invalid_archive)?,
                    }
                }
            }
            Err(error) => {
                if let Some(failure) = Failure::simulation_failure(error) {
                    return Err(failure);
                }
                use crate::journal::RecordedRefusal;
                let ability_refusal = RecordedRefusal::for_ability_error(error);
                let refusal = ability_refusal
                    .or_else(|| RecordedRefusal::for_transfer_error(error))
                    .filter(|detail| !continuation && detail.applies_to(admitted_work));
                // Fresh executions use the committed refusal. Unrecorded legacy
                // feedback stays on the existing controller-only channel.
                if refusal.is_none()
                    && matches!(
                        execution.intention.origin,
                        tor_simulation::IntentionOrigin::Human
                            | tor_simulation::IntentionOrigin::AutomaticPickup
                    )
                {
                    let reason = ability_refusal
                        .and_then(RecordedRefusal::intention_status)
                        .or_else(|| {
                            (error == tor_simulation::GameError::Rule(
                                tor_simulation::abilities::RuleError::CoolingDown,
                            ))
                            .then_some(tor_protocol::IntentionFailure::CoolingDown)
                        })
                        .map(OwnerIntentionFailure::Status)
                        .or_else(|| {
                            Failure::disclosed_action_refusal(error)
                                .or_else(|| {
                                    (execution.intention.origin
                                        == tor_simulation::IntentionOrigin::AutomaticPickup)
                                        .then(|| {
                                            Failure::new(
                                                ErrorCode::InvalidAction,
                                                "Automatic pickup could not take the selected items.",
                                            )
                                        })
                                })
                                .map(OwnerIntentionFailure::Requirement)
                        });
                    intention_failure = reason.map(|reason| (admission.clone(), reason));
                }
                validate_preparation_observers(&self.game, &candidate.game, actor)?;
                if continuation {
                    JournalContent::IntentionContinuationFailed {
                        admission,
                        intention,
                        cause: crate::journal::FailureCause::Simulation,
                    }
                } else {
                    JournalContent::IntentionFailed {
                        admission,
                        intention,
                        cause: crate::journal::FailureCause::Simulation,
                        refusal,
                    }
                }
            }
        };
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id,
            branch: candidate.branch().clone(),
            actor,
            tick: self.game.tick(),
            author: Author::Backend {
                component: "scheduler".into(),
            },
            audience: Audience::Actor,
            content,
        };
        let mut result = self.commit_candidate(candidate, entry, None, profile)?;
        result.intention_failure = intention_failure;
        if result.entry.intention_ends.iter().any(|end| {
            end.actor == actor
                && end.intention == intention
                && end.kind == IntentionEndKind::Resolved
        }) {
            result.pickup_landing = pickup_landing;
        }
        Ok(Some(result))
    }
}

/// Live rollback and checkpoint replay must agree on actor, queue selection and phase.
pub(super) fn retire_selected_human_intention(
    game: &mut Game,
    actor: ActorId,
) -> Result<(tor_simulation::IntentionId, bool), Failure> {
    let actor = SimActor(actor.0);
    let queued = game
        .pending_intention(actor)
        .filter(|q| {
            q.origin == tor_simulation::IntentionOrigin::Human
                && game.next_intention_actor() == Some(actor)
        })
        .ok_or_else(invalid_archive)?;
    let id = queued.id;
    let continuation = matches!(
        queued.work,
        tor_simulation::IntentionWork::ResumePreparation { .. }
    );
    game.cancel_intention(actor, id)
        .map_err(|_| invalid_archive())?;
    Ok((id, continuation))
}
