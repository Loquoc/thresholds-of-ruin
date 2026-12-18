//! Independent witnesses for the recording memo: a moving observer's map is
//! exactly what full recording produces, and per-step work follows what
//! changed in view rather than the size of the view.
use super::*;
use std::num::NonZeroU64;

const SIZE: i32 = 40;

fn at(x: i32, y: i32) -> Location {
    Location {
        region: RegionId(1),
        position: Position { x, y, z: 0 },
    }
}

fn appearance(x: i32, y: i32) -> MapAppearance {
    MapAppearance {
        object_presentation: None,
        wall: (x + y) % 5 == 0,
        material: format!("stone {}", (x * 7 + y) % 3),
        asset: None,
        place_hint: false,
        stairs_up: false,
        stairs_down: false,
        trap: None,
        door: None,
        ground_items: Vec::new(),
    }
}

fn game() -> (Game, ActorId) {
    let mut world = tor_world::World::new(vec![], vec![]).unwrap();
    world
        .add_region(tor_world::Region {
            id: RegionId(1),
            name: "memo witness".into(),
            bounds: tor_world::Extent::new(SIZE, SIZE, 1).unwrap(),
        })
        .unwrap();
    let mut game = Game::new(world, 7, crate::test_creatures::content());
    let actor = game
        .spawn_actor(at(1, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    (game, actor)
}

/// A square view of `radius` around `eye`, as an unrotated observer frame.
fn view(eye: (i32, i32), radius: i32) -> Vec<SightCell> {
    let mut cells = Vec::new();
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let (x, y) = (eye.0 + dx, eye.1 + dy);
            if (0..SIZE).contains(&x) && (0..SIZE).contains(&y) {
                cells.push(SightCell {
                    physical: true,
                    location: at(x, y),
                    offset: Position { x: dx, y: dy, z: 0 },
                    rotation: 0,
                    wall: (x + y) % 5 == 0,
                    visible_faces: 0,
                });
            }
        }
    }
    cells
}

fn inputs(scene: &[SightCell]) -> Vec<MapCellInput> {
    let mut seen = BTreeSet::new();
    scene
        .iter()
        .filter(|cell| seen.insert(cell.location))
        .map(|cell| MapCellInput {
            location: cell.location,
            appearance: appearance(cell.location.position.x, cell.location.position.y),
        })
        .collect()
}

/// Record `scene` in both games: `memo` keeps its recording memo, `cold`
/// forgets it first, so it always runs full recording. Returns the work of
/// each.
fn record_both(
    memo: &mut Game,
    cold: &mut Game,
    actor: ActorId,
    scene: &[SightCell],
) -> (MapWorkCounts, MapWorkCounts) {
    let cells = inputs(scene);
    reset_map_work_counts();
    memo.record_explored_observation(actor, &cells, scene)
        .unwrap();
    let warm = map_work_counts();
    *cold.map_scenes = MapSceneMemo::default();
    reset_map_work_counts();
    cold.record_explored_observation(actor, &cells, scene)
        .unwrap();
    let full = map_work_counts();
    assert_eq!(
        memo.explored_maps.get(&actor),
        cold.explored_maps.get(&actor),
        "the memo must store exactly what full recording stores"
    );
    (warm, full)
}

#[test]
fn a_moving_view_records_exactly_what_full_recording_records() {
    let (mut memo, actor) = game();
    let (mut cold, _) = game();
    let mut eye = (8, 8);
    let mut reused = 0;
    for step in 0..24 {
        // Walk a loop with diagonal and reversing steps.
        eye = match step % 8 {
            0..=2 => (eye.0 + 1, eye.1),
            3 | 4 => (eye.0 + 1, eye.1 + 1),
            5 => (eye.0, eye.1 - 1),
            _ => (eye.0 - 1, eye.1),
        };
        let (warm, full) = record_both(&mut memo, &mut cold, actor, &view(eye, 5));
        reused += warm.placement_proposals_reused;
        assert_eq!(
            full.placement_proposals_reused, 0,
            "the oracle never reuses"
        );
        assert_eq!(
            (
                warm.appearance_changes,
                warm.neighbor_changes,
                warm.witness_changes
            ),
            (
                full.appearance_changes,
                full.neighbor_changes,
                full.witness_changes
            ),
            "the same facts change at step {step}"
        );
    }
    assert!(
        reused > 0,
        "positive fixture: unchanged neighbor facts are reused"
    );
}

#[test]
fn twice_disclosed_and_turned_cells_are_proposed_again() {
    // A location seen through two offsets (a portal-like repeat) can propose
    // conflicting facts, and a turned cell changes its facts: neither may be
    // assumed unchanged, so both games keep identical ambiguity.
    let (mut memo, actor) = game();
    let (mut cold, _) = game();
    let mut scene = view((10, 10), 3);
    record_both(&mut memo, &mut cold, actor, &scene);
    let repeat = SightCell {
        offset: Position { x: 4, y: 0, z: 0 },
        ..scene[0]
    };
    scene.push(repeat);
    let (warm, _) = record_both(&mut memo, &mut cold, actor, &scene);
    assert!(warm.placement_proposals > 0);
    let turned = scene
        .iter_mut()
        .find(|cell| cell.offset == Position { x: 1, y: 1, z: 0 })
        .unwrap();
    turned.rotation = 6;
    record_both(&mut memo, &mut cold, actor, &scene);
    scene.pop();
    record_both(&mut memo, &mut cold, actor, &scene);
}

#[test]
fn a_map_replaced_by_another_path_is_not_trusted() {
    let (mut memo, actor) = game();
    let (mut cold, _) = game();
    record_both(&mut memo, &mut cold, actor, &view((10, 10), 4));
    // Checkpoint restore and region streaming replace the shared map; a fresh
    // value, even with equal content, carries no recording evidence.
    let replaced = Shared::new(ExploredMap::default());
    memo.explored_maps.insert(actor, replaced.clone());
    cold.explored_maps.insert(actor, replaced);
    let (warm, _) = record_both(&mut memo, &mut cold, actor, &view((11, 10), 4));
    assert_eq!(
        warm.placement_proposals_reused, 0,
        "a replaced map is recorded in full"
    );
}

#[test]
fn per_step_proposals_follow_the_changed_edge_not_the_view_area() {
    // One step east re-sees all but one column. Work after the first step
    // must grow with the view's edge, while full recording grows with its area.
    let step_work = |radius: i32| {
        let (mut memo, actor) = game();
        let (mut cold, _) = game();
        record_both(&mut memo, &mut cold, actor, &view((15, 15), radius));
        record_both(&mut memo, &mut cold, actor, &view((16, 15), radius))
    };
    let (small_warm, small_full) = step_work(1);
    let (large_warm, large_full) = step_work(7);
    let (small_edge, large_edge) = (3, 15);
    assert!(
        large_warm.placement_proposals <= 16 * large_edge,
        "memo work follows the edge: {} proposals for a 15-cell edge",
        large_warm.placement_proposals
    );
    // Facts are proposed along the four level directions: every ordered pair
    // of side-adjacent cells in a 15 by 15 single-level view.
    assert_eq!(
        large_full.placement_proposals,
        2 * (2 * 15 * 14),
        "the oracle re-proposes the whole area"
    );
    let warm_growth = large_warm.placement_proposals as f64 / small_warm.placement_proposals as f64;
    let full_growth = large_full.placement_proposals as f64 / small_full.placement_proposals as f64;
    assert!(
        warm_growth <= 2.0 * (large_edge as f64 / small_edge as f64),
        "memo growth {warm_growth:.1} must be about edge growth"
    );
    assert!(
        full_growth > 2.0 * warm_growth,
        "full {full_growth:.1} vs memo {warm_growth:.1}"
    );
}

/// Record `scene` as a projection, omitting every cell the game says its stored
/// map still stands for. Returns how many inputs were omitted.
fn record_projection(game: &mut Game, actor: ActorId, scene: &[SightCell]) -> usize {
    let cells = inputs(scene);
    let kept: Vec<_> = match game.map_appearance_reuse(actor) {
        Some(reuse) => {
            assert!(
                reuse.agrees(&cells),
                "covered cells equal their stored appearance"
            );
            cells
                .iter()
                .filter(|cell| !reuse.covers(cell.location))
                .cloned()
                .collect()
        }
        None => cells.clone(),
    };
    reset_map_work_counts();
    game.record_explored_projection(actor, &kept, scene)
        .unwrap();
    assert_eq!(
        map_work_counts().appearances_reused,
        cells.len() - kept.len()
    );
    cells.len() - kept.len()
}

/// Whether a projection recording of `scene` may omit `location` now.
fn omission_accepted(game: &Game, actor: ActorId, scene: &[SightCell], location: Location) -> bool {
    let cells: Vec<_> = inputs(scene)
        .into_iter()
        .filter(|cell| cell.location != location)
        .collect();
    game.clone()
        .record_explored_projection(actor, &cells, scene)
        .is_ok()
}

#[test]
fn projection_recordings_omit_unchanged_cells_and_store_what_full_recording_stores() {
    let (mut reuse, actor) = game();
    let (mut cold, _) = game();
    let mut eye = (8, 8);
    let mut omitted = 0;
    for step in 0..16 {
        eye = match step % 4 {
            0 | 1 => (eye.0 + 1, eye.1),
            2 => (eye.0 + 1, eye.1 + 1),
            _ => (eye.0, eye.1 - 1),
        };
        let scene = view(eye, 5);
        omitted += record_projection(&mut reuse, actor, &scene);
        *cold.map_scenes = MapSceneMemo::default();
        cold.record_explored_observation(actor, &inputs(&scene), &scene)
            .unwrap();
        assert_eq!(
            reuse.explored_maps.get(&actor),
            cold.explored_maps.get(&actor),
            "omitting covered cells stores exactly what full recording stores (step {step})"
        );
    }
    // Every step after the first re-sees all but the newly disclosed edge.
    assert!(
        omitted > 15 * 80,
        "positive fixture: {omitted} cells were omitted"
    );
}

#[test]
fn only_projection_recordings_of_unchanged_inputs_grant_omission() {
    let scene = view((10, 10), 3);
    let kept = at(10, 10);
    // Arbitrary observations prove nothing about the current projection.
    let (mut game, actor) = game();
    game.record_explored_observation(actor, &inputs(&scene), &scene)
        .unwrap();
    assert!(game.map_appearance_reuse(actor).is_none());
    assert!(!omission_accepted(&game, actor, &scene, kept));
    // A cell never recorded before is never covered.
    let (mut game, actor) = game_with_projection(&scene);
    assert!(omission_accepted(&game, actor, &scene, kept));
    let wider = view((10, 10), 4);
    assert!(!omission_accepted(&game, actor, &wider, at(14, 14)));
    // A map changed by any other path invalidates the recording's evidence.
    game.explored_maps
        .insert(actor, Shared::new(ExploredMap::default()));
    assert!(!omission_accepted(&game, actor, &scene, kept));
}

fn game_with_projection(scene: &[SightCell]) -> (Game, ActorId) {
    let (mut game, actor) = game();
    record_projection(&mut game, actor, scene);
    assert!(game.map_appearance_reuse(actor).is_some());
    (game, actor)
}

#[test]
fn every_projection_source_revokes_omission() {
    let scene = view((10, 10), 3);
    let kept = at(10, 10);
    let identity: crate::ItemIdentity = "item.test.memo-witness".parse().unwrap();
    type Change = Box<dyn Fn(&mut Game, ActorId)>;
    let changes: Vec<(&str, Change)> = vec![
        (
            "world",
            Box::new(|game, _| {
                game.world
                    .add_region(tor_world::Region {
                        id: RegionId(2),
                        name: "elsewhere".into(),
                        bounds: tor_world::Extent::new(2, 2, 1).unwrap(),
                    })
                    .unwrap();
            }),
        ),
        (
            "ground items",
            Box::new(|game, _| {
                game.place_item(
                    at(30, 30),
                    "item.test.far-away".parse().unwrap(),
                    "far".into(),
                )
                .unwrap();
            }),
        ),
        (
            "item identities",
            Box::new({
                let identity = identity.clone();
                move |game, actor| {
                    game.actors
                        .get_mut(&actor)
                        .unwrap()
                        .knowledge
                        .insert(identity.clone());
                }
            }),
        ),
        (
            "feature discovery",
            Box::new(|game, actor| {
                game.actors
                    .get_mut(&actor)
                    .unwrap()
                    .discovery
                    .learn_for_test(tor_world::ConcealedFeatureId::Door(1));
            }),
        ),
        (
            "content",
            Box::new(|game, _| {
                game.content = std::sync::Arc::new((*game.content).clone());
            }),
        ),
        (
            "retrieval exit",
            Box::new(|game, actor| {
                game.unique_retrieval = Some(crate::unique_retrieval::UniqueRetrievalState {
                    policy: Shared::new(crate::unique_retrieval::UniqueRetrievalPolicy {
                        version: 1,
                        protagonist: actor,
                        family: "dungeon".into(),
                        minimum_depth: 1,
                        item: crate::ItemSpec::ordinary(
                            "item.test.memo-relic".parse().unwrap(),
                            "relic".into(),
                        )
                        .into(),
                        exit: crate::unique_retrieval::TerminalExit {
                            at: at(10, 10),
                            direction: Direction::Up,
                        },
                    }),
                    initialized: true,
                    item: None,
                    entry_count: 0,
                    placement_count: 0,
                    entries: vec![],
                });
            }),
        ),
    ];
    for (source, change) in &changes {
        let (mut game, actor) = game_with_projection(&scene);
        let before = game.clone();
        change(&mut game, actor);
        // A replaced catalog is compared by allocation, not by value.
        assert!(
            *source == "content" || game != before,
            "{source}: the fixture really changes the game"
        );
        assert!(
            game.map_appearance_reuse(actor).is_none(),
            "{source}: a changed projection source revokes reuse"
        );
        assert!(
            !omission_accepted(&game, actor, &scene, kept),
            "{source}: an omitted cell is rejected"
        );
        // The next projection recording of the changed game grants it again.
        record_projection(&mut game, actor, &scene);
        assert!(omission_accepted(&game, actor, &scene, kept), "{source}");
    }
}

#[test]
fn cells_recorded_with_ground_items_are_always_projected_again() {
    // Corpse identity depends on direct sight, which the memo does not keep.
    let scene = view((10, 10), 3);
    let pile = at(11, 10);
    let mut cells = inputs(&scene);
    cells
        .iter_mut()
        .find(|cell| cell.location == pile)
        .unwrap()
        .appearance
        .ground_items
        .push(MapItemAppearance {
            knowledge: Default::default(),
            last_known_charges: None,
            presentation: None,
            class: ItemClass::Misc,
            description: "a corpse".into(),
            name: "corpse".into(),
            appearance: "corpse".into(),
            identified: false,
            quantity: 1,
            asset: None,
        });
    let (mut game, actor) = game();
    game.record_explored_projection(actor, &cells, &scene)
        .unwrap();
    let reuse = game.map_appearance_reuse(actor).unwrap();
    assert!(
        reuse.covers(at(10, 10)),
        "positive witness: a bare cell is covered"
    );
    assert!(!reuse.covers(pile));
    let without: Vec<_> = cells
        .iter()
        .filter(|c| c.location != pile)
        .cloned()
        .collect();
    assert_eq!(
        game.clone()
            .record_explored_projection(actor, &without, &scene),
        Err(GameError::InvalidLocation)
    );
}
