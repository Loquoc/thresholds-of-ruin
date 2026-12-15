//! Derived region edges owned by certified entity mutation history.
//! Policy-dependent points/links and fixed-point ordering remain in streaming.
use crate::chunked_map::{ChunkKey, ChunkedMap};
use crate::{ActorId, EntityMutationIdentity, Game, ItemId, ItemLocation};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use tor_world::{CacheCell, Derived, RegionId, Shared};

// First-red gate. Enable only after the unchanged-reconstruction test fails.
pub(crate) const ENABLED: bool = true;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Actor(ActorId),
    Item(ItemId),
}
/// Actors before items, as `Owner`'s order has them.
impl ChunkKey for Owner {
    fn chunk(&self) -> u64 {
        match self {
            Self::Actor(actor) => actor.chunk(),
            Self::Item(item) => (1 << 59) + item.chunk(),
        }
    }
}
#[derive(Clone, Default, PartialEq)]
#[cfg_attr(test, derive(Debug))]
struct Row {
    source: Option<RegionId>,
    has_reach: bool,
    loaded: BTreeSet<RegionId>,
    active: BTreeSet<RegionId>,
    active_loaded: BTreeSet<RegionId>,
    actors: BTreeSet<ActorId>,
    items: BTreeSet<ItemId>,
}
impl Row {
    /// Whether this row's pins hold in `current`: a resident source, its
    /// loaded edges loaded and, where the source is active, its active
    /// edges and the owner's reach active and view loaded.
    fn resident(&self, game: &Game, owner: Owner, current: &crate::RegionTransition) -> bool {
        let Some(source) = self.source else {
            return true;
        };
        let resident = |r: &RegionId| current.loaded.contains(r) || current.active.contains(r);
        if !current.active.contains(&source) {
            return current.loaded.contains(&source) && self.loaded.iter().all(resident);
        }
        self.active.is_subset(&current.active)
            && self.loaded.iter().all(resident)
            && self.active_loaded.iter().all(resident)
            && match owner {
                Owner::Actor(id) if self.has_reach => {
                    let (reach, view) = game.streaming_actor_regions(id);
                    reach.is_subset(&current.active) && view.iter().all(resident)
                }
                _ => true,
            }
    }
}

/// Geometry is valid for the same certified lifetime as the actor's row.
type ActorGeometry = Shared<Derived<OnceLock<(BTreeSet<RegionId>, Vec<RegionId>)>>>;

#[derive(Clone, Default)]
#[cfg_attr(test, derive(Debug, PartialEq))]
struct Edges {
    // Source ownership is independent of whether its current edge set is empty.
    contributors: usize,
    actors: usize,
    geometry: BTreeMap<ActorId, ActorGeometry>,
    loaded: BTreeMap<RegionId, usize>,
    active: BTreeMap<RegionId, usize>,
    active_loaded: BTreeMap<RegionId, usize>,
}
#[derive(Clone, Default)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct RegionContributions {
    rows: ChunkedMap<Owner, Shared<Row>>,
    buckets: Shared<BTreeMap<RegionId, Shared<Edges>>>,
    actor_users: ChunkedMap<ActorId, Shared<BTreeSet<Owner>>>,
    item_users: ChunkedMap<ItemId, Shared<BTreeSet<Owner>>>,
}
#[derive(Clone)]
struct Snapshot {
    identity: EntityMutationIdentity,
    index: RegionContributions,
}
#[derive(Clone, Default)]
pub(crate) struct ContributionCache(CacheCell<Option<Snapshot>>);

fn change_counts(counts: &mut BTreeMap<RegionId, usize>, members: &BTreeSet<RegionId>, add: bool) {
    for &region in members {
        if add {
            *counts.entry(region).or_default() += 1;
        } else {
            let count = counts.get_mut(&region).expect("owned region edge");
            *count -= 1;
            if *count == 0 {
                counts.remove(&region);
            }
        }
    }
}
fn remove_user<K: ChunkKey + Copy>(
    map: &mut ChunkedMap<K, Shared<BTreeSet<Owner>>>,
    key: K,
    owner: Owner,
) {
    let users = map.get_mut(&key).expect("owned reverse dependency");
    users.remove(&owner);
    if users.is_empty() {
        map.remove(&key);
    }
}
impl RegionContributions {
    fn remove(&mut self, owner: Owner) {
        let Some(row) = self.rows.remove(&owner) else {
            return;
        };
        for &id in &row.actors {
            remove_user(&mut self.actor_users, id, owner);
        }
        for &id in &row.items {
            remove_user(&mut self.item_users, id, owner);
        }
        if let Some(source) = row.source {
            let edges = self.buckets.get_mut(&source).expect("owned source region");
            edges.contributors -= 1;
            if let Owner::Actor(id) = owner {
                edges.actors -= 1;
                edges.geometry.remove(&id);
            }
            change_counts(&mut edges.loaded, &row.loaded, false);
            change_counts(&mut edges.active, &row.active, false);
            change_counts(&mut edges.active_loaded, &row.active_loaded, false);
            if edges.contributors == 0 {
                self.buckets.remove(&source);
            }
        }
    }
    fn insert(&mut self, owner: Owner, row: Row) {
        for &id in &row.actors {
            self.actor_users
                .get_or_insert_with(id, Default::default)
                .insert(owner);
        }
        for &id in &row.items {
            self.item_users
                .get_or_insert_with(id, Default::default)
                .insert(owner);
        }
        if let Some(source) = row.source {
            let edges = self.buckets.entry(source).or_default();
            edges.contributors += 1;
            if let Owner::Actor(id) = owner {
                edges.actors += 1;
                if row.has_reach {
                    edges.geometry.insert(id, ActorGeometry::default());
                }
            }
            change_counts(&mut edges.loaded, &row.loaded, true);
            change_counts(&mut edges.active, &row.active, true);
            change_counts(&mut edges.active_loaded, &row.active_loaded, true);
        }
        self.rows.insert(owner, Shared::new(row));
    }
    /// Recompute `owner`'s row. An unchanged row leaves the index, and the
    /// storage it shares with earlier snapshots, untouched. Only an actor
    /// whose own record `changed` can have new sight geometry, so only its
    /// computed geometry is cleared.
    fn refresh(&mut self, game: &Game, owner: Owner, changed: bool) {
        let row = match owner {
            Owner::Actor(id) => game.actor_region_contribution(id),
            Owner::Item(id) => game.item_region_contribution(id),
        };
        if row.as_ref() == self.rows.get(&owner).map(|row| &**row) {
            if let (Owner::Actor(id), true, Some(source)) =
                (owner, changed, row.as_ref().and_then(|row| row.source))
            {
                self.forget_geometry(source, id);
            }
            return;
        }
        self.remove(owner);
        if let Some(row) = row {
            self.insert(owner, row);
        }
    }
    /// Clear `actor`'s computed sight geometry in its source bucket, if any
    /// was computed, so the next active walk recomputes it.
    fn forget_geometry(&mut self, source: RegionId, actor: ActorId) {
        let computed = self
            .buckets
            .get(&source)
            .and_then(|edges| edges.geometry.get(&actor))
            .is_some_and(|geometry| geometry.get().is_some());
        if computed {
            let edges = self.buckets.get_mut(&source).expect("owned source region");
            edges.geometry.insert(actor, ActorGeometry::default());
        }
    }
    /// Whether both indexes are one unchanged copy.
    #[cfg(test)]
    pub(crate) fn shares_storage(&self, other: &Self) -> bool {
        self.rows.shares_storage(&other.rows) && self.buckets.shares_storage(&other.buckets)
    }
    pub(crate) fn coverage(
        &self,
        active: &BTreeSet<RegionId>,
        loaded: &BTreeSet<RegionId>,
    ) -> (usize, usize) {
        loaded
            .union(active)
            .filter_map(|region| self.buckets.get(region).map(|edges| (region, edges)))
            .fold((0, 0), |(actors, reaches), (region, edges)| {
                (
                    actors + edges.actors,
                    reaches
                        + if active.contains(region) {
                            edges.geometry.len()
                        } else {
                            0
                        },
                )
            })
    }
    #[cfg(test)]
    pub(crate) fn requirements(
        &self,
        game: &Game,
        active: &BTreeSet<RegionId>,
        loaded: &BTreeSet<RegionId>,
    ) -> crate::RegionTransition {
        let mut walk = Walk::default();
        self.extend_requirements(game, active, loaded, &mut walk);
        walk.need
    }

    /// Add the edges of sources `walk` has not visited yet. Each source's
    /// loaded edges depend only on it being loaded or active, and its active
    /// edges only on it being active, so while the sets only grow the union
    /// over every visited source equals a walk over all of them.
    pub(crate) fn extend_requirements(
        &self,
        game: &Game,
        active: &BTreeSet<RegionId>,
        loaded: &BTreeSet<RegionId>,
        walk: &mut Walk,
    ) {
        for source in loaded.union(active) {
            let Some(edges) = self.buckets.get(source) else {
                continue;
            };
            let first_loaded = walk.loaded_sources.insert(*source);
            let first_active = active.contains(source) && walk.active_sources.insert(*source);
            if !first_loaded && !first_active {
                continue;
            }
            crate::diagnostics::region_contribution_bucket_visit();
            let need = &mut walk.need;
            if first_loaded {
                need.loaded.extend(edges.loaded.keys().copied());
            }
            if first_active {
                for (&actor, geometry) in &edges.geometry {
                    let (reach, view) =
                        geometry.get_or_init(|| game.streaming_actor_regions(actor));
                    need.active.extend(reach);
                    need.loaded.extend(view);
                }
                need.active.extend(edges.active.keys().copied());
                need.loaded.extend(edges.active_loaded.keys().copied());
            }
        }
    }

    /// Whether every owner whose row reads one of `actors` or `items` has
    /// its pins resident in `current`, as a settled game's pins are. The
    /// index must be current.
    pub(crate) fn users_resident<'a>(
        &self,
        game: &Game,
        actors: impl IntoIterator<Item = &'a ActorId>,
        items: impl IntoIterator<Item = &'a ItemId>,
        current: &crate::RegionTransition,
    ) -> bool {
        let mut owners = BTreeSet::new();
        for id in actors {
            owners.extend(
                self.actor_users
                    .get(id)
                    .into_iter()
                    .flat_map(|u| u.iter().copied()),
            );
        }
        for id in items {
            owners.insert(Owner::Item(*id));
            owners.extend(
                self.item_users
                    .get(id)
                    .into_iter()
                    .flat_map(|u| u.iter().copied()),
            );
        }
        owners.iter().all(|owner| {
            self.rows
                .get(owner)
                .is_none_or(|row| row.resident(game, *owner, current))
        })
    }

    /// Whether settling `settled` reads the same edges from this index as from
    /// `earlier`, which settled it. Only replaced buckets are compared; a
    /// replaced actor's geometry is recomputed only where an active source
    /// reads it. Equal edge counts also keep [`Self::coverage`] equal.
    pub(crate) fn reads_as(
        &self,
        earlier: &Self,
        game: &Game,
        settled: &crate::RegionTransition,
    ) -> bool {
        if self.buckets.shares_storage(&earlier.buckets) {
            return true;
        }
        if self.buckets.len() != earlier.buckets.len() {
            return false;
        }
        self.buckets
            .iter()
            .zip(earlier.buckets.iter())
            .all(|((source, now), (was_source, was))| {
                source == was_source
                    && (now.shares_storage(was)
                        || same_edges(
                            now,
                            was,
                            game,
                            settled.active.contains(source),
                            settled.loaded.contains(source) || settled.active.contains(source),
                        ))
            })
    }
}

/// Whether a requirement walk reads the same from both buckets: the keys of
/// each edge map and, where the source is active, every actor's geometry.
/// Where the source is settled, its actor count is the settlement's reported
/// work ([`RegionContributions::coverage`]), so that must match too. Edge
/// multiplicities are bookkeeping the walk never reads, and an actor id
/// matters only for geometry the walk has yet to compute.
fn same_edges(now: &Edges, was: &Edges, game: &Game, read_geometry: bool, counted: bool) -> bool {
    (!counted || now.actors == was.actors)
        && now.loaded.keys().eq(was.loaded.keys())
        && now.active.keys().eq(was.active.keys())
        && now.active_loaded.keys().eq(was.active_loaded.keys())
        && (!read_geometry
            || now.geometry.len() == was.geometry.len()
                && now
                    .geometry
                    .iter()
                    .zip(was.geometry.values())
                    .all(|((actor, now), was)| {
                        now.shares_storage(was)
                            || was.get().is_some_and(|was| {
                                now.get_or_init(|| game.streaming_actor_regions(*actor)) == was
                            })
                    }))
}

/// Sources an index walk has already added, while the settled sets grow.
#[derive(Default)]
pub(crate) struct Walk {
    loaded_sources: BTreeSet<RegionId>,
    active_sources: BTreeSet<RegionId>,
    pub(crate) need: crate::RegionTransition,
}
impl Game {
    fn actor_region_contribution(&self, id: ActorId) -> Option<Row> {
        self.actors.get(&id)?;
        crate::diagnostics::region_contribution_actor_rebuild();
        self.actor_row(id)
    }
    /// Whether `id`'s own pins are resident in `current`. Builds its row
    /// alone, without the index.
    pub(crate) fn actor_pins_resident(
        &self,
        id: ActorId,
        current: &crate::RegionTransition,
    ) -> bool {
        self.actor_row(id)
            .is_none_or(|row| row.resident(self, Owner::Actor(id), current))
    }
    fn actor_row(&self, id: ActorId) -> Option<Row> {
        let actor = self.actors.get(&id)?;
        let mut row = Row {
            source: Some(actor.location.region),
            ..Row::default()
        };
        row.actors.insert(id);
        row.loaded = self.live_regions(id);
        row.active = row.loaded.clone();
        row.has_reach = actor.alive();
        if let Some(fall) = actor.motion.active_fall {
            row.actors.insert(fall.owner);
            row.active_loaded
                .extend(self.known_actor_region(fall.owner));
        }
        if let Some(pending) = &actor.pending {
            row.actors.extend(pending.plan.work().target());
            for reference in pending.item_payment.refs() {
                row.items.insert(reference.item);
                if let Some(ItemLocation::Carried(carrier)) =
                    self.items.get(&reference.item).map(|item| item.location)
                {
                    row.actors.insert(carrier);
                }
            }
        }
        if let Some(combat) = &actor.combat {
            row.actors.extend(
                combat
                    .creature()
                    .conditions()
                    .instances()
                    .filter_map(|entry| entry.reserved_by),
            );
        }
        Some(row)
    }
    fn item_region_contribution(&self, id: ItemId) -> Option<Row> {
        let item = self.items.get(&id).filter(|item| !item.holds.is_empty())?;
        crate::diagnostics::region_contribution_item_rebuild();
        let mut row = Row::default();
        row.items.insert(id);
        row.source = match item.location {
            ItemLocation::Ground(at) => Some(at.region),
            ItemLocation::Carried(carrier) => {
                row.actors.insert(carrier);
                self.known_actor_region(carrier)
            }
        };
        for hold in item.holds.iter() {
            let owner = hold.key.lineage.actor;
            row.actors.insert(owner);
            row.loaded.extend(self.known_actor_region(owner));
        }
        row.active = row.loaded.clone();
        Some(row)
    }
    /// Every actor and claimed item, each of which may own a row.
    fn contribution_owners(&self) -> BTreeSet<Owner> {
        let actors = self.actors.keys().copied().map(Owner::Actor);
        let items = self.items.claimed().map(|(id, _)| Owner::Item(id));
        actors.chain(items).collect()
    }
    pub(crate) fn region_contributions(&self) -> RegionContributions {
        // No lock is held while canonical scene/body helpers compute contributions.
        let prior = self.lifecycle.region_contributions.0.lock().clone();
        let frame = prior
            .as_ref()
            .and_then(|prior| self.mutation_frame_since(&prior.identity));
        // No contribution reads the clock: time alone never invalidates rows.
        let reusable = frame.as_ref().is_some_and(|frame| {
            let g = &frame.globals;
            !g.world_changed
                && !g.content_changed
                && !g.spatial_registry_changed
                && !g.residency_changed
                && !g.light_changed
        });
        let mut index = if reusable {
            prior.as_ref().expect("certified predecessor").index.clone()
        } else {
            RegionContributions::default()
        };
        let mut dirty = BTreeSet::new();
        // Owners whose own record changed, as opposed to their dependents.
        let mut changed = BTreeSet::new();
        if reusable {
            let frame = frame.as_ref().expect("certified mutation frame");
            for &id in &frame.actors {
                dirty.insert(Owner::Actor(id));
                changed.insert(Owner::Actor(id));
                if let Some(users) = index.actor_users.get(&id) {
                    dirty.extend(users.iter().copied());
                }
            }
            for (&id, change) in &frame.items {
                dirty.insert(Owner::Item(id));
                // A transfer changes both carrier buckets even when neither
                // actor payload was edited. Refresh their reverse dependents
                // as well as direct users of the transferred item.
                if change.before != change.after {
                    for location in [change.before, change.after].into_iter().flatten() {
                        if let ItemLocation::Carried(carrier) = location {
                            dirty.insert(Owner::Actor(carrier));
                            if let Some(users) = index.actor_users.get(&carrier) {
                                dirty.extend(users.iter().copied());
                            }
                        }
                    }
                }
                if let Some(users) = index.item_users.get(&id) {
                    dirty.extend(users.iter().copied());
                }
            }
        } else {
            crate::diagnostics::region_contribution_cold_refresh();
            dirty = self.contribution_owners();
        }
        for owner in dirty {
            index.refresh(self, owner, changed.contains(&owner));
        }
        #[cfg(test)]
        if reusable {
            let cold = crate::diagnostics::uncounted(|| {
                let mut cold = RegionContributions::default();
                for owner in self.contribution_owners() {
                    cold.refresh(self, owner, true);
                }
                cold
            });
            assert_eq!(
                index, cold,
                "a refreshed contribution index must equal a cold rebuild"
            );
        }
        *self.lifecycle.region_contributions.0.lock() = Some(Snapshot {
            identity: frame
                .map(|frame| frame.to)
                .unwrap_or_else(|| self.mutation_identity()),
            index: index.clone(),
        });
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroU64;
    use tor_world::{Location, Position};
    fn at(region: u64, x: i32) -> Location {
        Location {
            region: RegionId(region),
            position: Position { x, y: 1, z: 0 },
        }
    }
    fn fixture() -> (Game, ActorId, ActorId) {
        let mut game = Game::region_corridor(42, 3, crate::test_creatures::content());
        let owner = game
            .spawn_actor(at(1, 1), NonZeroU64::new(100).unwrap())
            .unwrap();
        let target = game
            .spawn_actor(at(1, 2), NonZeroU64::new(100).unwrap())
            .unwrap();
        for actor in [owner, target] {
            crate::test_creatures::configure(
                &mut game,
                actor,
                "neutral",
                crate::test_creatures::species(),
            );
        }
        (game, owner, target)
    }
    fn frontier() -> crate::RegionTransition {
        crate::RegionTransition {
            active: BTreeSet::from([RegionId(1)]),
            loaded: BTreeSet::from([RegionId(1)]),
        }
    }
    #[test]
    fn indexing_inactive_actors_skips_sight_geometry() {
        let (game, _, _) = fixture();
        let before = crate::diagnostics::work_counts().streaming_actor_region_queries;
        let index = game.region_contributions();
        let loaded = BTreeSet::from([RegionId(1)]);
        index.requirements(&game, &BTreeSet::new(), &loaded);
        assert_eq!(
            crate::diagnostics::work_counts().streaming_actor_region_queries,
            before
        );
        index.requirements(&game, &loaded, &loaded);
        let warm = crate::diagnostics::work_counts().streaming_actor_region_queries;
        assert!(warm > before);
        index.requirements(&game, &loaded, &loaded);
        assert_eq!(
            crate::diagnostics::work_counts().streaming_actor_region_queries,
            warm
        );
    }
    #[test]
    fn contribution_query_matches_cold_before_unchanged_reuse_assertion() {
        let (game, _, _) = fixture();
        let wanted = frontier();
        let cold = game.settle_region_transition_cold(&wanted);
        let before = crate::diagnostics::work_counts();
        let actual = game.settle_region_transition(&wanted);
        assert_eq!(actual, cold);
        assert!(actual.active.contains(&RegionId(1)));
        let warm = crate::diagnostics::work_counts();
        assert_eq!(game.settle_region_transition(&wanted), cold);
        let after = crate::diagnostics::work_counts();
        assert!(
            warm.region_contribution_bucket_visits > before.region_contribution_bucket_visits,
            "first-red: ordinary settlement must actually use the contribution index"
        );
        assert_eq!(
            after.region_contribution_actor_rebuilds,
            warm.region_contribution_actor_rebuilds
        );
        assert_eq!(
            after.region_contribution_item_rebuilds,
            warm.region_contribution_item_rebuilds
        );
        assert!(after.region_contribution_bucket_visits > warm.region_contribution_bucket_visits);
    }
    #[test]
    fn time_alone_reuses_every_contribution_row() {
        let (mut game, _, _) = fixture();
        let wanted = frontier();
        let settled = game.settle_region_transition(&wanted);
        game.tick += 1;
        let before = crate::diagnostics::work_counts();
        assert_eq!(game.settle_region_transition(&wanted), settled);
        let after = crate::diagnostics::work_counts();
        assert_eq!(
            after.region_contribution_cold_refreshes, before.region_contribution_cold_refreshes,
            "no contribution reads the clock"
        );
        assert_eq!(
            after.region_contribution_actor_rebuilds,
            before.region_contribution_actor_rebuilds
        );
        assert!(after.region_contribution_bucket_visits > before.region_contribution_bucket_visits);
        assert_eq!(game.settle_region_transition_cold(&wanted), settled);
    }
    #[test]
    fn contribution_target_only_mutation_and_candidate_rollback_match_cold() {
        let (mut game, owner, target) = fixture();
        game.admit_intention(
            owner,
            crate::Action::UseAbility {
                id: crate::content_ids::AbilityId::new("basic_melee").unwrap(),
                invocation: crate::abilities::AbilityInvocation::actor_target(target),
                supplies: crate::supplies::SupplySelection::Carried,
            },
            crate::IntentionOrigin::Human,
        )
        .unwrap();
        game.execute_next_intention().unwrap().outcome.unwrap();
        assert!(
            game.preparation(owner).is_some(),
            "positive live target dependency"
        );
        let original = game.region_contributions();
        assert!(original.rows[&Owner::Actor(owner)].actors.contains(&target));
        let before_owner = game.actor_mutation_stamp(owner);
        let mut candidate = game.clone();
        candidate.actors.get_mut(&target).unwrap().location = at(3, 2);
        assert_eq!(candidate.actor_mutation_stamp(owner), before_owner);
        let changed = candidate.region_contributions();
        assert!(
            changed.rows[&Owner::Actor(owner)]
                .loaded
                .contains(&RegionId(3)),
            "unchanged owner must follow its changed target"
        );
        let wanted = frontier();
        // The direct indexed contribution union agrees with the unmodified live helper.
        assert_eq!(
            changed.rows[&Owner::Actor(owner)].loaded,
            candidate.live_regions(owner)
        );
        assert_eq!(
            candidate.settle_region_transition_indexed(&wanted),
            candidate.settle_region_transition_cold(&wanted)
        );
        drop(candidate);
        let retained = game.region_contributions();
        assert_eq!(
            retained.rows[&Owner::Actor(owner)].loaded,
            original.rows[&Owner::Actor(owner)].loaded
        );
        assert!(!retained.rows[&Owner::Actor(owner)]
            .loaded
            .contains(&RegionId(3)));
    }
    #[test]
    fn an_unchanged_row_keeps_the_index_storage_shared() {
        let (mut game, owner, _) = fixture();
        let before = game.region_contributions();
        let rebuilds = crate::diagnostics::work_counts().region_contribution_actor_rebuilds;
        game.actors.get_mut(&owner).unwrap().location = at(1, 3);
        let after = game.region_contributions();
        assert!(
            crate::diagnostics::work_counts().region_contribution_actor_rebuilds > rebuilds,
            "positive: the moved actor's row is recomputed"
        );
        assert_eq!(
            after.rows[&Owner::Actor(owner)],
            before.rows[&Owner::Actor(owner)]
        );
        assert!(
            after.rows.shares_storage(&before.rows)
                && after.buckets.shares_storage(&before.buckets),
            "first-red: an equal row must not copy the index"
        );
    }
    #[test]
    fn a_moved_actor_with_an_unchanged_row_gets_fresh_sight_geometry() {
        let (mut game, owner, _) = fixture();
        let wanted = frontier();
        let near = game.settle_region_transition_indexed(&wanted);
        assert!(!near.active.contains(&RegionId(2)));
        let before = game.region_contributions();
        // Three steps from the exit to region 2, still inside region 1.
        game.actors.get_mut(&owner).unwrap().location = at(1, 9);
        let after = game.region_contributions();
        assert_eq!(
            after.rows[&Owner::Actor(owner)],
            before.rows[&Owner::Actor(owner)]
        );
        let indexed = game.settle_region_transition_indexed(&wanted);
        assert!(
            indexed.active.contains(&RegionId(2)),
            "first-red: the walk must not reuse the actor's earlier geometry"
        );
        assert_eq!(indexed, game.settle_region_transition_cold(&wanted));
    }
    #[test]
    fn contribution_claimed_item_follows_carrier_without_item_mutation() {
        let (mut game, owner, _) = fixture();
        let mut spec =
            crate::ItemSpec::ordinary("item.test.bandage".parse().unwrap(), "bandage".into());
        spec.supply = Some(crate::content_ids::SupplyId::new("bandage").unwrap());
        let item = game
            .place_item_stack(10, at(1, 1), Some(owner), 1, spec)
            .unwrap();
        game.admit_intention(
            owner,
            crate::Action::UseAbility {
                id: crate::content_ids::AbilityId::new("bind_wounds").unwrap(),
                invocation: crate::abilities::AbilityInvocation::actor_target(owner),
                supplies: crate::supplies::SupplySelection::Explicit {
                    items: vec![crate::supplies::SelectedSupply {
                        cost_ordinal: 0,
                        item,
                    }],
                },
            },
            crate::IntentionOrigin::Human,
        )
        .unwrap();
        game.execute_next_intention().unwrap().outcome.unwrap();
        assert!(
            !game.items[&item].holds.is_empty(),
            "positive live item claim"
        );
        let original = game.region_contributions();
        assert_eq!(original.rows[&Owner::Item(item)].source, Some(RegionId(1)));
        let stamp = game.item_mutation_stamp(item);
        let mut candidate = game.clone();
        candidate.actors.get_mut(&owner).unwrap().location = at(3, 2);
        assert_eq!(candidate.item_mutation_stamp(item), stamp);
        let changed = candidate.region_contributions();
        assert_eq!(changed.rows[&Owner::Item(item)].source, Some(RegionId(3)));
        assert_eq!(
            changed.rows[&Owner::Item(item)].loaded,
            BTreeSet::from([RegionId(3)])
        );
        let wanted = frontier();
        assert_eq!(
            candidate.settle_region_transition_indexed(&wanted),
            candidate.settle_region_transition_cold(&wanted)
        );
        assert_eq!(
            game.region_contributions().rows[&Owner::Item(item)].source,
            Some(RegionId(1))
        );
    }

    #[test]
    fn edge_empty_contributors_keep_shared_source_bucket_until_last_removal() {
        // Internal index invariant, not a claim that a published valid Game
        // currently produces unresolved item-claim owners.
        let mut index = RegionContributions::default();
        let source = RegionId(1);
        let row = Row {
            source: Some(source),
            ..Row::default()
        };
        let first = Owner::Item(ItemId(10));
        let second = Owner::Item(ItemId(11));
        index.insert(first, row.clone());
        index.insert(second, row);
        assert_eq!(index.rows.len(), 2);
        assert_eq!(index.buckets.len(), 1);
        let loaded = BTreeSet::from([source]);
        let (game, _, _) = fixture();
        let requirements = index.requirements(&game, &loaded, &loaded);
        assert!(
            requirements.active.is_empty() && requirements.loaded.is_empty(),
            "positive fixture: source owners exist without destination edges"
        );
        index.remove(first);
        assert!(index.rows.contains_key(&second));
        assert!(
            index.buckets.contains_key(&source),
            "a remaining edge-empty contributor still owns its source bucket"
        );
        index.remove(second);
        assert!(index.rows.is_empty());
        assert!(index.buckets.is_empty());
    }

    #[test]
    fn contribution_reference_counts_preserve_other_owners_and_load_only_edges() {
        let mut index = RegionContributions::default();
        let mut first = Row {
            source: Some(RegionId(1)),
            ..Row::default()
        };
        first.loaded.insert(RegionId(2));
        first.active.insert(RegionId(2));
        first.active_loaded.insert(RegionId(3));
        index.insert(Owner::Actor(ActorId(1)), first.clone());
        index.insert(Owner::Actor(ActorId(2)), first);
        index.remove(Owner::Actor(ActorId(1)));
        let loaded = BTreeSet::from([RegionId(1)]);
        let (game, _, _) = fixture();
        let frozen = index.requirements(&game, &BTreeSet::new(), &loaded);
        assert_eq!(frozen.loaded, BTreeSet::from([RegionId(2)]));
        assert!(frozen.active.is_empty());
        let active = index.requirements(&game, &loaded, &loaded);
        assert_eq!(active.active, BTreeSet::from([RegionId(2)]));
        assert!(active.loaded.contains(&RegionId(3)));
        assert!(
            !active.active.contains(&RegionId(3)),
            "fall/view edges are load-only"
        );
    }

    fn geometry(view: &[u64]) -> ActorGeometry {
        let view: Vec<_> = view.iter().copied().map(RegionId).collect();
        let reach = BTreeSet::from([view[0]]);
        Shared::new(Derived::new(OnceLock::from((reach, view))))
    }
    fn counts(regions: &[u64], count: usize) -> BTreeMap<RegionId, usize> {
        regions
            .iter()
            .map(|&region| (RegionId(region), count))
            .collect()
    }
    #[test]
    fn requirement_reads_compare_edge_keys_and_geometry_only_where_read() {
        let (game, owner, _) = fixture();
        let bucket = |count| Edges {
            contributors: count,
            actors: count,
            geometry: BTreeMap::from([(owner, geometry(&[1, 2]))]),
            loaded: counts(&[1], count),
            active: counts(&[2], count),
            active_loaded: counts(&[3], count),
        };
        let was = bucket(1);
        let same = |now: &Edges, read| same_edges(now, &was, &game, read, true);
        assert!(
            same(&bucket(1), true),
            "a rebuilt equal bucket reads the same"
        );
        let mut multiplied = bucket(2);
        multiplied.actors = 1;
        assert!(
            same(&multiplied, true),
            "contributor and edge multiplicities are not read"
        );
        assert!(
            !same(&bucket(2), true),
            "a settled source's actor count is its reported work"
        );
        assert!(
            same_edges(&bucket(2), &was, &game, true, false),
            "an unsettled source's actor count is not reported"
        );
        let mut loaded = bucket(1);
        loaded.loaded = counts(&[1, 4], 1);
        let mut active = bucket(1);
        active.active = counts(&[2, 4], 1);
        let mut active_loaded = bucket(1);
        active_loaded.active_loaded = counts(&[3, 4], 1);
        for changed in [&loaded, &active, &active_loaded] {
            assert!(!same(changed, false), "every edge map's regions are read");
        }
        let mut view = bucket(1);
        view.geometry = BTreeMap::from([(owner, geometry(&[1, 2, 3]))]);
        let mut owners = bucket(1);
        owners
            .geometry
            .insert(ActorId(owner.0 + 100), geometry(&[1, 2]));
        let mut unread = bucket(1);
        unread.geometry = BTreeMap::from([(owner, Shared::new(Derived::new(OnceLock::new())))]);
        for changed in [&view, &owners] {
            assert!(!same(changed, true), "an active source reads geometry");
            assert!(same(changed, false), "a loaded-only source does not");
        }
        let mut never = bucket(1);
        never.geometry = BTreeMap::from([(owner, Shared::new(Derived::new(OnceLock::new())))]);
        assert!(
            !same_edges(&bucket(1), &never, &game, true, true),
            "geometry the earlier walk never computed is not known to match"
        );
        assert!(same(&unread, false));
    }
}
