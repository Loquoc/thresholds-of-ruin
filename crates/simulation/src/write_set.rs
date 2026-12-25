//! What a transition wrote, derived from the game it started from.
//!
//! A candidate is a copy of its base game, and every large part of the game is
//! copy-on-write, so the parts a transition left alone still share storage
//! with the base. [`Game::write_set_since`] compares the two, part by part, and
//! names what changed:
//!
//! - **Regions.** Actors, items, the per-actor tables, actor and region draw
//!   streams, and identity counters belong to a region. A changed actor or
//!   item writes the regions it was in before and is in after.
//! - **World-wide state.** Everything else, such as the tick, the event
//!   history, the intention queue, geometry and scripts. A change to any of it
//!   is a write that every region can observe.
//!
//! Derived caches and host-facing outputs are not state and are never writes.
//!
//! The comparison is by value, so a part that was detached and changed back
//! is not a write. Because `Game` is destructured without a rest pattern, a new
//! field does not compile until it is classified here.

use crate::{ActorId, Game, ItemId, ItemLocation};
use std::collections::{BTreeMap, BTreeSet};
use tor_world::RegionId;

/// World-wide state, grouped by the owner that would partition or serialize
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WorldState {
    /// Creature and item content.
    Content,
    /// The selected actor, player characters and faction hostility.
    Combat,
    /// The world draw stream.
    Draws,
    /// The combat event log, observer receipts and event origins.
    Events,
    /// Impacts, displacement and fall episodes.
    Physics,
    /// Regions, cells, doors and links.
    Geometry,
    /// The spatial-scope registry.
    SpatialScopes,
    /// The game clock.
    Tick,
    /// Identities issued in the setup namespace.
    SetupIdentities,
    /// The actors' world-wide perception and visibility revisions.
    ActorRevisions,
    /// How many intentions are queued, which bounds admission. The entries
    /// and their identities belong to their actors' regions.
    IntentionCount,
    /// Which actors recover by context.
    ContextualRecoveryOwners,
    /// Which actors wear a guise.
    GuiseOwners,
    /// Which actors carry a hallucination clock.
    HallucinationClockOwners,
    /// Which items carry fuel.
    FuelledItems,
    /// Which items are active ground scares.
    GroundScares,
    /// Which actors have recorded preparation work.
    PreparationOwners,
    /// Whether the latest preparation pass, at this tick or before, left
    /// every owner with work accounted for, with nothing changed since. A
    /// later pass then visits only what its own changes and the clock
    /// reach.
    PreparationSettlement,
    /// Whether the latest awareness reconciliation at this tick is unchanged
    /// since. A later one at the same tick then visits only what its own
    /// changes reach.
    AwarenessSettlement,
    /// Region streaming: frozen and detached regions.
    Lifecycle,
    /// Scenario policy, floor activation and retrieval objectives.
    Scenario,
    /// A transaction's pending continuations and boundaries.
    Continuations,
    /// Plane rules and stays.
    Planes,
    /// Script values, timers, bindings and hooks.
    Script,
}

impl WorldState {
    /// Whether reads of this state are recorded ([`crate::read_set::ReadSet::world`]),
    /// so a write to it conflicts only with the transitions that read it.
    pub fn reads_recorded(self) -> bool {
        matches!(
            self,
            Self::IntentionCount
                | Self::ContextualRecoveryOwners
                | Self::GuiseOwners
                | Self::HallucinationClockOwners
                | Self::FuelledItems
                | Self::GroundScares
                | Self::PreparationOwners
                | Self::PreparationSettlement
                | Self::AwarenessSettlement
        )
    }
}

/// The regions and world-wide state a transition changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriteSet {
    pub regions: BTreeSet<RegionId>,
    pub world: BTreeSet<WorldState>,
}

impl WriteSet {
    pub fn is_empty(&self) -> bool {
        self.regions.is_empty() && self.world.is_empty()
    }

    /// Whether a transition that read `regions` (and world-wide state, when
    /// `world`) could have read something this one wrote.
    pub fn conflicts_with(&self, regions: &BTreeSet<RegionId>, world: bool) -> bool {
        !self.world.is_empty()
            || (world && !self.regions.is_empty())
            || !self.regions.is_disjoint(regions)
    }
}

/// Keys whose values differ between two maps, in key order.
pub(crate) fn changed_keys<K: Ord + Clone, V: PartialEq>(
    now: &BTreeMap<K, V>,
    base: &BTreeMap<K, V>,
) -> Vec<K> {
    outer_join(now, base)
        .filter(|(_, now, base)| now != base)
        .map(|(key, _, _)| key.clone())
        .collect()
}

/// Every key of `a` or `b` once, ascending, with its value in each: one
/// step through both maps rather than a lookup per key.
pub(crate) fn outer_join<'m, K: Ord, V>(
    a: &'m BTreeMap<K, V>,
    b: &'m BTreeMap<K, V>,
) -> impl Iterator<Item = (&'m K, Option<&'m V>, Option<&'m V>)> {
    let (mut a, mut b) = (a.iter().peekable(), b.iter().peekable());
    std::iter::from_fn(move || {
        let order = match (a.peek(), b.peek()) {
            (None, None) => return None,
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some((x, _)), Some((y, _))) => x.cmp(y),
        };
        Some(match order {
            std::cmp::Ordering::Less => a.next().map(|(key, value)| (key, Some(value), None))?,
            std::cmp::Ordering::Greater => b.next().map(|(key, value)| (key, None, Some(value)))?,
            std::cmp::Ordering::Equal => {
                let (key, value) = a.next()?;
                (key, Some(value), b.next().map(|(_, value)| value))
            }
        })
    })
}

struct Recorder<'a> {
    now: &'a Game,
    base: &'a Game,
    writes: WriteSet,
}

impl Recorder<'_> {
    fn world(&mut self, state: WorldState, changed: bool) {
        if changed {
            self.writes.world.insert(state);
        }
    }

    /// The regions `actor` occupies in either game.
    fn actor(&mut self, actor: ActorId) {
        for game in [self.now, self.base] {
            if let Some(found) = game.actors.get(&actor) {
                self.writes.regions.insert(found.location.region);
            }
        }
    }

    fn actors(&mut self, actors: impl IntoIterator<Item = ActorId>) {
        for actor in actors {
            self.actor(actor);
        }
    }

    fn item_location(&mut self, location: ItemLocation) {
        match location {
            ItemLocation::Ground(at) => {
                self.writes.regions.insert(at.region);
            }
            ItemLocation::Carried(carrier) => self.actor(carrier),
        }
    }

    fn item(&mut self, item: ItemId) {
        for game in [self.now, self.base] {
            if let Some(found) = game.items.get(&item) {
                self.item_location(found.location);
            }
        }
    }

    /// Identity namespaces whose counter moved: a region's own, or setup.
    fn identities(
        &mut self,
        now: &crate::identity::IdentitySpace,
        base: &crate::identity::IdentitySpace,
    ) {
        if now == base {
            return;
        }
        for namespace in changed_keys(now.counters(), base.counters()) {
            if namespace == 0 {
                self.writes.world.insert(WorldState::SetupIdentities);
            } else {
                self.writes.regions.insert(RegionId(u64::from(namespace)));
            }
        }
    }
}

impl Game {
    /// What this game changed since `base`, the game it was copied from. See
    /// the `write_set` module documentation.
    pub fn write_set_since(&self, base: &Game) -> WriteSet {
        let mut record = Recorder {
            now: self,
            base,
            writes: WriteSet::default(),
        };
        let Game {
            content,
            combat,
            draws,
            event_log,
            event_receipts,
            event_origins,
            combat_diagnostics: _,
            survival_diagnostics: _,
            physics,
            navigation,
            explored_maps,
            chart_history,
            map_validation: _,
            map_scenes: _,
            spatial_registry,
            world,
            seed,
            tick,
            actors,
            items,
            actor_ids,
            item_ids,
            door_ids,
            hold_ids,
            intentions,
            lifecycle,
            scenario_policy,
            authored_teleport_levels,
            floor_activation,
            unique_retrieval,
            population_entry_boundary,
            preparation_region_boundary,
            preparation_facts: _,
            preparation_validity: _,
            transaction: _,
            residency_mark: _,
            trap_region_boundary,
            light_region_boundary,
            light_settled,
            trap_resolution,
            body_return_finalization,
            host_region_continuation,
            replaying_intention_failure,
            abandoning_work_during,
            planes,
            script,
            hook_mask,
            hook_port: _,
            script_report: _,
        } = self;

        // Region-partitioned state.
        record.actors(actors.changed_actors(&base.actors));
        for index in actors.changed_owner_indexes(&base.actors) {
            record.writes.world.insert(index);
        }
        record.world(WorldState::FuelledItems, items.fuel_changed(&base.items));
        record.world(
            WorldState::GroundScares,
            items.ground_scares_changed(&base.items),
        );
        for item in items.changed_items(&base.items) {
            record.item(item);
        }
        record.actors(combat.ai.changed_keys(&base.combat.ai));
        record.actors(changed_keys(
            &combat.input_boundaries,
            &base.combat.input_boundaries,
        ));
        if !navigation.shares_storage(&base.navigation) {
            record.actors(changed_keys(navigation, &base.navigation));
        }
        if !explored_maps.shares_storage(&base.explored_maps) {
            record.actors(changed_keys(explored_maps, &base.explored_maps));
        }
        if !chart_history.shares_storage(&base.chart_history) {
            record.actors(changed_keys(chart_history, &base.chart_history));
        }
        for owner in draws.changed_owners(&base.draws) {
            match owner {
                crate::draws::DrawOwner::Actor(actor) => record.actor(actor),
                crate::draws::DrawOwner::Region(region) => {
                    record.writes.regions.insert(region);
                }
                crate::draws::DrawOwner::World => {
                    record.writes.world.insert(WorldState::Draws);
                }
            }
        }
        for (now, then) in [
            (actor_ids, &base.actor_ids),
            (item_ids, &base.item_ids),
            (door_ids, &base.door_ids),
            (hold_ids, &base.hold_ids),
        ] {
            record.identities(now, then);
        }

        // World-wide state.
        record.world(
            WorldState::Content,
            !std::sync::Arc::ptr_eq(content, &base.content) && **content != *base.content,
        );
        record.world(
            WorldState::Combat,
            combat.run != base.combat.run
                || combat.selected != base.combat.selected
                || combat.characters != base.combat.characters
                || combat.hostility != base.combat.hostility,
        );
        record.world(
            WorldState::Events,
            *event_log != base.event_log
                || *event_receipts != base.event_receipts
                || *event_origins != base.event_origins,
        );
        record.world(WorldState::Physics, *physics != base.physics);
        record.world(
            WorldState::Geometry,
            !world.shares_storage(&base.world) && **world != *base.world,
        );
        record.world(
            WorldState::SpatialScopes,
            !spatial_registry.shares_storage(&base.spatial_registry)
                && **spatial_registry != *base.spatial_registry,
        );
        record.world(WorldState::Tick, *tick != base.tick || *seed != base.seed);
        record.world(
            WorldState::ActorRevisions,
            actors.revisions() != base.actors.revisions(),
        );
        if !intentions.shares_storage(&base.intentions) {
            record.actors(intentions.changed_actors(&base.intentions));
            record.identities(intentions.ids(), base.intentions.ids());
            record.world(
                WorldState::IntentionCount,
                intentions.len() != base.intentions.len(),
            );
        }
        record.world(WorldState::Lifecycle, *lifecycle != base.lifecycle);
        record.world(
            WorldState::Scenario,
            *scenario_policy != base.scenario_policy
                || *authored_teleport_levels != base.authored_teleport_levels
                || *floor_activation != base.floor_activation
                || *unique_retrieval != base.unique_retrieval,
        );
        record.world(
            WorldState::Continuations,
            *population_entry_boundary != base.population_entry_boundary
                || *preparation_region_boundary != base.preparation_region_boundary
                || *trap_region_boundary != base.trap_region_boundary
                || *light_region_boundary != base.light_region_boundary
                || *light_settled != base.light_settled
                || *trap_resolution != base.trap_resolution
                || *body_return_finalization != base.body_return_finalization
                || *host_region_continuation != base.host_region_continuation
                || *replaying_intention_failure != base.replaying_intention_failure
                || *abandoning_work_during != base.abandoning_work_during,
        );
        record.world(WorldState::Planes, *planes != base.planes);
        record.world(
            WorldState::Script,
            *script != base.script || *hook_mask != base.hook_mask,
        );
        // A later pass skips owners only while every one was left settled; a
        // transition that unsettles them, or changes the game while they are
        // unsettled, orders the passes that relied on it. Without a record
        // no later than this tick, a later pass relies on none.
        let settled = self.preparations_settled();
        record.world(
            WorldState::PreparationSettlement,
            settled.is_some_and(|now| {
                Some(now) != base.preparations_settled() || (!now && !record.writes.is_empty())
            }),
        );
        let settled = self.awareness_settled();
        record.world(
            WorldState::AwarenessSettlement,
            settled.is_some_and(|now| {
                Some(now) != base.awareness_settled() || (!now && !record.writes.is_empty())
            }),
        );
        record.writes
    }
}

#[cfg(test)]
#[path = "write_set_tests.rs"]
mod tests;
