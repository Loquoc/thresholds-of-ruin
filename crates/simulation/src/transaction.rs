//! What has changed since the game was last committed.
//!
//! Every committed game is settled: no work is queued and every
//! reconciliation is at its fixed point. A commit records the actor and item
//! mutation ledgers' positions, so a reconciliation pass in the next
//! transaction needs to revisit only the actors touched since. Reading them
//! reads only their regions, where sweeping every actor would read the world.
//! Changes made between transactions, such as scenario setup, count as
//! touched by the next one. The mark is derived: never saved, compared or
//! written.

use std::collections::BTreeSet;

use crate::actor_store::ActorMutation;
use crate::item_store::ItemMutation;
use crate::mutation::MutationCursor;
use crate::{ActorId, Game, ItemId, ItemLocation};

/// The ledger positions at the last commit, if the game has committed.
#[derive(Clone, Debug, Default)]
pub(crate) struct TransactionStart(Option<Cursors>);

#[derive(Clone, Debug)]
struct Cursors {
    actors: MutationCursor<ActorId, ActorMutation>,
    items: MutationCursor<ItemId, ItemMutation>,
}

impl Game {
    /// Commit this game: check, in debug builds, that it is settled, and
    /// measure later [`Game::touched_actors`] calls from here. Hosts call
    /// this where they commit; see [`Game::debug_assert_settled`].
    pub fn commit_settled(&mut self) {
        self.debug_assert_settled();
        *self.transaction = TransactionStart(Some(Cursors {
            actors: self.actors.mutation_cursor(),
            items: self.items.mutation_cursor(),
        }));
    }

    /// Every actor changed, created or removed since the last commit, and
    /// every actor that carried an item changed since, before or after.
    /// `None` before the first commit, or when the ledgers no longer reach
    /// it: the caller must then visit every actor.
    pub(crate) fn touched_actors(&self) -> Option<BTreeSet<ActorId>> {
        let start = self.transaction.0.as_ref()?;
        let mut touched: BTreeSet<ActorId> = self
            .actors
            .changed_since(&start.actors)?
            .into_iter()
            .collect();
        for change in self.items.changes_since(&start.items)?.into_values() {
            for location in [change.before, change.after].into_iter().flatten() {
                if let ItemLocation::Carried(owner) = location {
                    touched.insert(owner);
                }
            }
        }
        Some(touched)
    }
}

#[cfg(test)]
#[path = "transaction_tests.rs"]
mod tests;
