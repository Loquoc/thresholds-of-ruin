//! What has changed since the game was last committed.
//!
//! Every committed game is settled: no work is queued and every
//! reconciliation is at its fixed point. A commit records the actor and item
//! mutation ledgers' positions and the few world-wide facts every pass reads,
//! so a reconciliation pass in the next transaction needs to revisit only
//! what was touched since. Reading that reads only its regions, where
//! sweeping every actor would read the world. Changes made between
//! transactions, such as scenario setup, count as touched by the next one.
//! The mark is derived: never saved, compared or written. It holds no strong
//! reference to game state, so in-place writes after a commit copy nothing.

use std::collections::BTreeSet;

use crate::actor_store::ActorMutation;
use crate::item_store::ItemMutation;
use crate::mutation::MutationCursor;
use crate::{ActorId, Game, ItemId, ItemLocation};
use tor_world::{Location, SharedIdentity, World};

/// The last commit, if the game has committed.
#[derive(Clone, Default)]
pub(crate) struct TransactionStart(Option<Start>);

#[derive(Clone)]
struct Start {
    actors: MutationCursor<ActorId, ActorMutation>,
    items: MutationCursor<ItemId, ItemMutation>,
    facts: CommitFacts,
}

impl Start {
    fn now(game: &Game) -> Self {
        Self {
            actors: game.actors.mutation_cursor(),
            items: game.items.mutation_cursor(),
            facts: CommitFacts::of(game),
        }
    }
}

/// World-wide state every reconciliation reads, as committed. Identities are
/// weak, so they keep nothing alive and any replacement changes them.
#[derive(Clone)]
struct CommitFacts {
    tick: u64,
    world: SharedIdentity<World>,
    hostility: SharedIdentity<std::collections::BTreeMap<String, BTreeSet<String>>>,
    lifecycle: crate::streaming::LifecycleFacts,
    activation: Option<crate::floor_activation::ActivationClosureWitness>,
}

impl CommitFacts {
    fn of(game: &Game) -> Self {
        Self {
            tick: game.tick,
            world: game.world.weak_identity(),
            hostility: game.combat.hostility.weak_identity(),
            lifecycle: game.lifecycle.facts(),
            activation: game.activation_closure_witness(),
        }
    }

    fn hold(&self, game: &Game) -> bool {
        self.tick == game.tick && self.hold_apart_from_time(game)
    }

    fn hold_apart_from_time(&self, game: &Game) -> bool {
        self.world.matches(&game.world)
            && self.hostility.matches(&game.combat.hostility)
            && self.lifecycle == game.lifecycle.facts()
            && game.activation_closure_matches(&self.activation)
    }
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
        *self.transaction = TransactionStart(Some(Start::now(self)));
    }

    /// Mark residency settled here: [`Game::residency_may_grow`] then reads
    /// only what changes after. Hosts call this after each region transition,
    /// which may come before the command commits.
    pub fn mark_residency_settled(&mut self) {
        *self.residency_mark = TransactionStart(Some(Start::now(self)));
    }

    /// Every actor and item changed since residency was last settled, if the
    /// geometry, faction hostility, lifecycle and floor activation are as they
    /// were then. Region pins never read the clock, so time may have passed.
    /// `None` otherwise, or before the first mark, or when the ledgers no
    /// longer reach it.
    pub(crate) fn changes_since_residency(
        &self,
    ) -> Option<(
        std::collections::BTreeMap<ActorId, ActorMutation>,
        std::collections::BTreeMap<ItemId, ItemMutation>,
    )> {
        let start = self.residency_mark.0.as_ref()?;
        if !start.facts.hold_apart_from_time(self) {
            return None;
        }
        Some((
            self.actors.changes_since(&start.actors)?,
            self.items.changes_since(&start.items)?,
        ))
    }

    /// Whether the game has committed and the clock, geometry, faction
    /// hostility, frozen regions, reference points and floor activation are
    /// as committed. Reconciliations read those, so a change to any is a
    /// reason to sweep.
    pub(crate) fn world_as_committed(&self) -> bool {
        self.transaction
            .0
            .as_ref()
            .is_some_and(|start| start.facts.hold(self))
    }

    /// Every item changed, created or removed since the last commit. `None`
    /// before the first commit, or when the ledger no longer reaches it.
    pub(crate) fn changed_items(&self) -> Option<std::collections::BTreeMap<ItemId, ItemMutation>> {
        let start = self.transaction.0.as_ref()?;
        self.items.changes_since(&start.items)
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
