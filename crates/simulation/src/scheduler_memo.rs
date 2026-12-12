//! Derived reuse of the scheduler's next actor. Never saved, compared or
//! ordered as gameplay; a missing or reset entry only costs a fresh scan.
use crate::mutation::MutationStamp;
use crate::{ActorId, Game};
use tor_world::CacheCell;

/// The last scheduler answer and everything it read besides the run outcome,
/// which the scheduler checks before consulting the memo.
#[derive(Clone, Default)]
pub(crate) struct SchedulerMemo(CacheCell<Option<SchedulerRecord>>);

#[derive(Clone)]
struct SchedulerRecord {
    /// Every actor field the scheduler reads is published under this head.
    actors: MutationStamp,
    /// Readiness and condition expiry depend on the clock alone.
    tick: u64,
    /// Frozen actors; freezing and thawing need not publish the actor.
    frozen: Vec<ActorId>,
    /// Actors waiting at an input boundary, checked first.
    boundaries: Vec<ActorId>,
    next: Option<ActorId>,
}

impl SchedulerRecord {
    fn reads_as(&self, game: &Game, actors: MutationStamp) -> bool {
        self.actors == actors
            && self.tick == game.tick
            && game
                .lifecycle
                .frozen_actors()
                .eq(self.frozen.iter().copied())
            && game
                .combat
                .input_boundaries
                .keys()
                .copied()
                .eq(self.boundaries.iter().copied())
    }
}

impl Game {
    /// The scheduler's answer for an unfinished run, reused while every input
    /// it read is unchanged. Debug builds compare each reuse with a fresh scan.
    pub(crate) fn memoized_next_scheduled_actor(&self) -> Option<ActorId> {
        let head = self.actors.publication_head();
        if let Some(actors) = head {
            let reused = self
                .lifecycle
                .scheduled
                .0
                .lock()
                .as_ref()
                .filter(|record| record.reads_as(self, actors))
                .map(|record| record.next);
            if let Some(next) = reused {
                crate::diagnostics::scheduler_reuse();
                #[cfg(debug_assertions)]
                {
                    let fresh = crate::diagnostics::uncounted(|| self.scan_next_scheduled_actor());
                    debug_assert_eq!(next, fresh, "reused scheduler answer is canonical");
                }
                return next;
            }
        }
        let next = self.scan_next_scheduled_actor();
        *self.lifecycle.scheduled.0.lock() = head.map(|actors| SchedulerRecord {
            actors,
            tick: self.tick,
            frozen: self.lifecycle.frozen_actors().collect(),
            boundaries: self.combat.input_boundaries.keys().copied().collect(),
            next,
        });
        next
    }
}

#[cfg(test)]
#[path = "scheduler_memo_tests.rs"]
mod tests;
