use super::*;
use crate::streaming::{PinCache, RecordId, RecordStore, RegionRecord, RegionTransition};
use crate::ActorId;
use crate::{ReferencePoint, ReferenceTarget};
use std::num::NonZeroU64;
use tor_world::{Direction, Location, Passage, Position};

/// A planning source that prepares every optional region, or none.
struct Source(bool);
impl RecordStore for Source {
    fn can_prepare(&self, _: RegionId) -> bool {
        self.0
    }
    fn put(&mut self, _: RecordId, _: Shared<RegionRecord>) {}
    fn get(&mut self, _: RecordId) -> Option<Shared<RegionRecord>> {
        None
    }
}

fn at(region: u64, x: i32) -> Location {
    Location {
        region: RegionId(region),
        position: Position { x, y: 1, z: 0 },
    }
}

fn sets(active: &[u64], loaded: &[u64]) -> RegionTransition {
    let only = |ids: &[u64]| ids.iter().map(|id| RegionId(*id)).collect();
    RegionTransition {
        active: only(active),
        loaded: only(loaded),
    }
}

/// A corridor of `count` regions with one living creature in region 2, far
/// enough from both exits that a step within the region moves no pin. Its
/// view reads regions 1 to 4, so region 6 is pinned by nothing.
fn corridor(count: u64) -> (Game, ActorId) {
    let mut game = Game::region_corridor(42, count, crate::test_creatures::content());
    let actor = game
        .spawn_actor(at(2, 5), NonZeroU64::new(100).unwrap())
        .unwrap();
    crate::test_creatures::configure(
        &mut game,
        actor,
        "neutral",
        crate::test_creatures::species(),
    );
    (game, actor)
}

/// A new one-way portal from the north edge of `from` into `to`.
fn connect_portal(game: &mut Game, from: u64, to: u64) {
    let cell = |region, y| Location {
        region: RegionId(region),
        position: Position { x: 5, y, z: 0 },
    };
    game.connect_portal_area(
        Passage {
            from: cell(from, 0),
            direction: Direction::North,
            to: cell(to, 2),
        },
        0,
        1,
        1,
    )
    .unwrap();
}

/// A new portal from region 2 into the far region 6.
fn connect_far_portal(game: &mut Game) {
    connect_portal(game, 2, 6);
}

/// Plan `proposed` from `source` and check it against an independent cold
/// settlement, which reads no contribution index, under the same policy.
fn plan(game: &Game, proposed: &RegionTransition, source: &Source) -> RegionTransition {
    let (planned, _) = game.settle_counted_from_source(proposed, source);
    let (cold, _) = game.settle_counted_in(proposed, &mut PinCache::cold(), &|region| {
        source.can_prepare(region)
    });
    assert_eq!(planned, cold, "a planned settlement equals a cold one");
    planned
}

#[test]
fn planning_after_a_step_that_moves_no_pin_settles_as_before() {
    let (mut game, actor) = corridor(6);
    let proposed = sets(&[2], &[2]);
    let source = Source(true);
    let first = plan(&game, &proposed, &source);
    assert!(first.active.contains(&RegionId(2)));
    let again = plan(&game, &proposed, &source);
    assert_eq!(again, first);
    game.actors.get_mut(&actor).unwrap().location = at(2, 6);
    let stepped = plan(&game, &proposed, &source);
    assert_eq!(stepped, first);
    // An ordinary actor without creature stats keeps the same contract.
    let ordinary = game
        .spawn_actor(at(2, 4), NonZeroU64::new(100).unwrap())
        .unwrap();
    let joined = plan(&game, &proposed, &source);
    game.actors.get_mut(&ordinary).unwrap().location = at(2, 3);
    let moved = plan(&game, &proposed, &source);
    assert_eq!(moved, joined);
}

/// An actor leaving a loaded region that another actor still keeps in its bucket
/// changes no edge key, but it changes the actors a settlement follows.
#[test]
fn planning_resettles_when_a_loaded_bucket_loses_an_actor() {
    let (mut game, _) = corridor(6);
    let proposed = sets(&[2], &[2]);
    let source = Source(true);
    let first = plan(&game, &proposed, &source);
    let region = *first
        .loaded
        .difference(&first.active)
        .next()
        .expect("a loaded region that is not active");
    let stay = game
        .spawn_actor(at(region.0, 4), NonZeroU64::new(100).unwrap())
        .unwrap();
    let leave = game
        .spawn_actor(at(region.0, 6), NonZeroU64::new(100).unwrap())
        .unwrap();
    let joined = plan(&game, &proposed, &source);
    assert!(game.actors.remove(&leave).is_some());
    let left = plan(&game, &proposed, &source);
    assert_eq!(left, joined, "the remaining actor pins the same regions");
    assert!(game.actors.get(&stay).is_some());
}

#[test]
fn planning_resettles_when_an_actor_crosses_into_another_region() {
    let (mut game, actor) = corridor(6);
    let proposed = sets(&[2], &[2]);
    let source = Source(true);
    let first = plan(&game, &proposed, &source);
    assert!(!first.loaded.contains(&RegionId(6)));
    // Region 3 is a required link of region 2, so the moved actor is still read.
    game.actors.get_mut(&actor).unwrap().location = at(3, 5);
    let crossed = plan(&game, &proposed, &source);
    assert_ne!(crossed, first, "the actor's new view pins other regions");
}

#[test]
fn planning_rereads_proposed_sets_and_the_prepare_policy() {
    let (mut game, _) = corridor(6);
    let narrow = sets(&[2], &[2]);
    let first = plan(&game, &narrow, &Source(true));
    let wide = sets(&[3], &[3]);
    let widened = plan(&game, &wide, &Source(true));
    assert_ne!(widened, first);
    // Region 6 becomes an unresolved stair destination of region 2: optional.
    let stairs = Location {
        region: RegionId(2),
        position: Position { x: 5, y: 2, z: 0 },
    };
    game.connect_named_stair(
        stairs,
        Direction::Down,
        tor_world::NamedAnchor {
            region: RegionId(6),
            name: "up".into(),
        },
    )
    .unwrap();
    let prepared = plan(&game, &narrow, &Source(true));
    assert!(prepared.loaded.contains(&RegionId(6)));
    let declined = plan(&game, &narrow, &Source(false));
    assert!(!declined.loaded.contains(&RegionId(6)));
    let again = plan(&game, &narrow, &Source(true));
    assert_eq!(again, prepared);
}

#[test]
fn planning_resettles_after_a_world_change() {
    let (mut game, _) = corridor(6);
    let proposed = sets(&[2], &[2]);
    let source = Source(true);
    let first = plan(&game, &proposed, &source);
    assert!(!first.loaded.contains(&RegionId(6)));
    connect_far_portal(&mut game);
    let linked = plan(&game, &proposed, &source);
    assert!(linked.loaded.contains(&RegionId(6)));
}

#[test]
fn planning_resettles_after_a_world_change_that_no_actor_sees() {
    let (mut game, _) = corridor(6);
    // Region 5 is far from the only actor, so no contribution reads the edit.
    let proposed = sets(&[5], &[5]);
    let source = Source(true);
    let first = plan(&game, &proposed, &source);
    assert!(!first.loaded.contains(&RegionId(1)));
    connect_portal(&mut game, 5, 1);
    let linked = plan(&game, &proposed, &source);
    assert!(linked.loaded.contains(&RegionId(1)));
}

#[test]
fn planning_rechecks_reference_points_outside_the_mutation_ledger() {
    let (mut game, _) = corridor(6);
    let proposed = sets(&[2], &[2]);
    let source = Source(true);
    let first = plan(&game, &proposed, &source);
    assert!(!first.active.contains(&RegionId(6)));
    let point = game
        .add_reference_point(ReferencePoint {
            target: ReferenceTarget::Location(at(6, 5)),
            active_radius: Some(0),
            load_radius: Some(0),
            observes: false,
        })
        .unwrap();
    let pinned = plan(&game, &proposed, &source);
    assert!(pinned.active.contains(&RegionId(6)));
    assert!(game.remove_reference_point(point));
    let released = plan(&game, &proposed, &source);
    assert_eq!(released, first);
}

#[test]
fn planning_rechecks_supplemental_pins_that_expire_with_time_alone() {
    use crate::detection_lifecycle::tests::{dose, finish, fixture, potion, start};
    use crate::perception::contract_fixtures::OWNER;
    use crate::spatial_scope::registry::{Budget, Scope};
    let mut game = fixture();
    let item = potion(&mut game, crate::ItemDiscovery::SelfEffect, dose());
    let due = start(&mut game, item);
    game.register_spatial_scope(
        Scope {
            id: "fixture.chart.scope".into(),
            members: vec![RegionId(1), RegionId(2)],
            primary: vec![],
            rooms: vec![],
            mapping: crate::spatial_scope::mapping::MappingCertification::Uncertified,
        },
        &Budget {
            scopes: 1,
            members: 2,
            rooms: 0,
            passages: 0,
            runs: 0,
            expanded_refs: 0,
            label_bytes: 64,
        },
    )
    .unwrap();
    finish(&mut game, due);
    assert!(game.monster_detection_active(OWNER), "positive capability");
    let proposed = sets(&[1], &[1]);
    let source = Source(true);
    let sensing = plan(&game, &proposed, &source);
    assert!(sensing.loaded.contains(&RegionId(2)), "the scope is pinned");
    // Expiry reads the clock; no actor or global changes.
    game.tick += 1_000_000;
    assert!(!game.monster_detection_active(OWNER));
    let expired = plan(&game, &proposed, &source);
    assert!(!expired.loaded.contains(&RegionId(2)));
}

#[test]
fn planning_rechecks_the_floor_activation_closure() {
    use crate::floor_activation::{
        PopulationPlan, PopulationProfile, PreparedScope, ScenarioCapabilities,
    };
    let (mut game, actor) = corridor(6);
    game.configure_scenario_policy(ScenarioCapabilities::default(), Some(actor))
        .unwrap();
    game.configure_population(PopulationPlan {
        protagonist: actor,
        carried_item_pools: BTreeMap::new(),
        profiles: BTreeMap::from([(
            "plain".into(),
            PopulationProfile {
                naturally_resting: Vec::new(),
                version: 1,
                stages: vec![],
            },
        )]),
    })
    .unwrap();
    let proposed = sets(&[2], &[2]);
    let source = Source(true);
    let first = plan(&game, &proposed, &source);
    assert!(!first.loaded.contains(&RegionId(6)));
    game.register_activation_scope(PreparedScope {
        rooms: vec![],
        scope: "dungeon/2".into(),
        depth: 2,
        profile: "plain".into(),
        members: BTreeSet::from([RegionId(2), RegionId(6)]),
        cells: vec![at(2, 1), at(6, 1)],
        protected: BTreeSet::new(),
    })
    .unwrap();
    let activated = plan(&game, &proposed, &source);
    assert!(activated.loaded.contains(&RegionId(6)));
}

#[test]
fn linked_regions_are_computed_once_per_world_and_filtered_per_use() {
    let (mut game, _) = corridor(6);
    let builds = || crate::diagnostics::work_counts().linked_region_builds;
    let proposed = sets(&[2], &[2]);
    let before = builds();
    let first = game.settle_region_transition(&proposed);
    let built = builds();
    assert!(built > before, "first-red: links are built from the world");
    let copy = game.clone();
    assert_eq!(copy.settle_region_transition(&proposed), first);
    assert_eq!(builds(), built, "every copy of the game shares the links");
    connect_far_portal(&mut game);
    let changed = game.settle_region_transition(&proposed);
    assert!(builds() > built, "a changed world rebuilds its links");
    assert!(changed.loaded.contains(&RegionId(6)));
    assert!(
        !copy
            .settle_region_transition(&proposed)
            .loaded
            .contains(&RegionId(6)),
        "the unchanged copy keeps its own world's links"
    );
}
