//! What has changed since the game was last committed.
//!
//! Every committed game is settled: no work is queued and every
//! reconciliation is at its fixed point. A commit keeps the committed game,
//! the transaction's base, and the actor and item mutation ledgers'
//! positions, so a reconciliation pass in the next transaction needs to
//! revisit only what was touched since. Reading that reads only its regions,
//! where sweeping every actor would read the world. Changes made between
//! transactions, such as scenario setup, count as touched by the next one.
//! The mark is derived: never saved, compared or written. The base shares its
//! storage with the committed game, so keeping it copies nothing.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::actor_store::ActorMutation;
use crate::item_store::ItemMutation;
use crate::mutation::MutationCursor;
use crate::{ActorId, Game, ItemId, ItemLocation};
use tor_world::Location;

/// The last commit, if the game has committed.
#[derive(Clone, Default)]
pub(crate) struct TransactionStart(Option<Start>);

#[derive(Clone)]
struct Start {
    actors: MutationCursor<ActorId, ActorMutation>,
    items: MutationCursor<ItemId, ItemMutation>,
    /// The committed game, with no start of its own.
    base: Arc<Game>,
}

impl std::fmt::Debug for TransactionStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "TransactionStart(committed)"
        } else {
            "TransactionStart(none)"
        })
    }
}

impl Game {
    /// Commit this game: check, in debug builds, that it is settled, and
    /// measure later [`Game::touched_actors`] calls from here. Hosts call
    /// this where they commit; see [`Game::debug_assert_settled`].
    pub fn commit_settled(&mut self) {
        self.debug_assert_settled();
        let mut base = crate::diagnostics::uncounted(|| self.clone());
        *base.transaction = TransactionStart(None);
        *self.transaction = TransactionStart(Some(Start {
            actors: self.actors.mutation_cursor(),
            items: self.items.mutation_cursor(),
            base: Arc::new(base),
        }));
    }

    /// The game as last committed: the state this transaction started from.
    /// `None` before the first commit.
    pub(crate) fn transaction_base(&self) -> Option<&Game> {
        self.transaction.0.as_ref().map(|start| &*start.base)
    }

    /// The cells where a changed actor's body or a changed ground item stood
    /// at the last commit or stands now. `None` before the first commit, or
    /// when the ledgers no longer reach it. Geometry is read as it is now.
    pub(crate) fn changed_places(&self) -> Option<BTreeSet<Location>> {
        let start = self.transaction.0.as_ref()?;
        let mut places = BTreeSet::new();
        for (id, change) in self.actors.changes_since(&start.actors)? {
            let before = change
                .before
                .map(|placed| (placed.location, placed.orientation, placed.body));
            let now = self
                .actors
                .get(&id)
                .map(|actor| (actor.location, actor.orientation, actor.body.clone()));
            for (location, orientation, body) in [before, now].into_iter().flatten() {
                match self.body_cells(location, orientation, &body) {
                    Some(cells) => places.extend(cells.into_iter().map(|(cell, _)| cell)),
                    None => {
                        places.insert(location);
                    }
                }
            }
        }
        for change in self.items.changes_since(&start.items)?.into_values() {
            for location in [change.before, change.after].into_iter().flatten() {
                if let ItemLocation::Ground(at) = location {
                    places.insert(at);
                }
            }
        }
        Some(places)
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
