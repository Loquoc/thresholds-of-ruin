use super::*;
use crate::Action;
use std::num::NonZeroU64;
use tor_world::{Direction, Location, Position};

/// A five-region corridor with neutral actors at `(region, x)`, each with a
/// footprint noted, so later transitions start from a current index.
fn corridor(places: &[(u64, i32)]) -> (Game, Vec<ActorId>) {
    let mut game = Game::region_corridor(42, 5, crate::test_creatures::content());
    let mut actors = Vec::new();
    for &(region, x) in places {
        let actor = game
            .spawn_actor(
                Location {
                    region: RegionId(region),
                    position: Position { x, y: 1, z: 0 },
                },
                NonZeroU64::new(100).unwrap(),
            )
            .unwrap();
        crate::test_creatures::configure(
            &mut game,
            actor,
            "neutral",
            crate::test_creatures::species(),
        );
        actors.push(actor);
    }
    (game, actors)
}

fn note_all(game: &Game, observers: &[ActorId]) {
    game.note_observer_footprints(observers.iter().copied())
        .unwrap();
}

fn scene_regions(game: &Game, observer: ActorId) -> BTreeSet<RegionId> {
    let (cells, sight) = game.scene_snapshot(observer).unwrap();
    cells
        .iter()
        .chain(&sight)
        .map(|cell| cell.location.region)
        .collect()
}

#[test]
fn an_observer_outside_every_changed_region_is_skipped() {
    let (mut game, actors) = corridor(&[(1, 2), (1, 6), (5, 6)]);
    let (mover, near, far) = (actors[0], actors[1], actors[2]);
    assert!(!scene_regions(&game, far).contains(&RegionId(1)));
    let before = game.clone();
    game.act(mover, Action::Move(Direction::East)).unwrap();
    // Without footprints nothing is proven, so every observer is affected.
    assert_eq!(game.affected_observers(&before, &actors), actors);
    note_all(&before, &actors);
    assert_eq!(game.affected_observers(&before, &actors), vec![mover, near]);
    // An unchanged branch affects nobody.
    assert_eq!(before.clone().affected_observers(&before, &actors), vec![]);
}

#[test]
fn a_body_that_left_is_localized_where_it_stood_and_where_it_went() {
    let (mut game, actors) = corridor(&[(1, 2), (1, 6), (5, 6)]);
    let (mover, stays, far) = (actors[0], actors[1], actors[2]);
    let base = game.change_base();
    game.actors.get_mut(&mover).unwrap().location = Location {
        region: RegionId(5),
        position: Position { x: 2, y: 1, z: 0 },
    };
    let scope = game.changes_since_base(&base, []).unwrap();
    assert_eq!(scope.observers, BTreeSet::from([mover]));
    assert_eq!(scope.regions, BTreeSet::from([RegionId(1), RegionId(5)]));
    assert!(!scope.observers.contains(&stays) && !scope.observers.contains(&far));
}

#[test]
fn a_held_change_base_never_makes_later_writes_copy_actors() {
    let (mut game, actors) = corridor(&[(1, 2), (1, 6)]);
    let base = game.change_base();
    let before = crate::diagnostics::work_counts();
    game.actors.get_mut(&actors[0]).unwrap().ready_at += 1;
    let after = crate::diagnostics::work_counts();
    assert_eq!(after.actor_table_copies, before.actor_table_copies);
    assert_eq!(
        after.actor_table_entries_copied,
        before.actor_table_entries_copied
    );
    let scope = game.changes_since_base(&base, []).unwrap();
    assert_eq!(scope.observers, BTreeSet::from([actors[0]]));
}

#[test]
fn a_restored_game_has_no_footprints_and_processes_everyone() {
    let (game, actors) = corridor(&[(1, 2), (5, 6)]);
    note_all(&game, &actors);
    assert_eq!(game.clone().affected_observers(&game, &actors), vec![]);
    let mut shared = crate::checkpoint::SharedState::default();
    let saved = game.checkpoint(&mut shared);
    let restored = Game::restore_checkpoint(saved, &shared, game.content().clone()).unwrap();
    assert_eq!(
        restored.clone().affected_observers(&restored, &actors),
        actors
    );
}

#[test]
fn an_observer_seeing_through_a_portal_is_affected() {
    let (mut game, actors) = corridor(&[(1, 9), (2, 1), (5, 6)]);
    let (mover, watcher, far) = (actors[0], actors[1], actors[2]);
    // The watcher stands in region 2 and sees the mover's region through the
    // joined faces.
    assert!(scene_regions(&game, watcher).contains(&RegionId(1)));
    note_all(&game, &actors);
    let before = game.clone();
    game.act(mover, Action::Move(Direction::West)).unwrap();
    assert_eq!(
        game.affected_observers(&before, &actors),
        vec![mover, watcher]
    );
    assert!(!game.affected_observers(&before, &actors).contains(&far));
}

#[test]
fn ground_and_carried_items_affect_observers_where_they_change() {
    let (game, actors) = corridor(&[(1, 2), (3, 6), (5, 6)]);
    let (west, middle, east) = (actors[0], actors[1], actors[2]);
    note_all(&game, &actors);
    // A ground item changes only its region, without publishing any actor.
    let mut ground = game.clone();
    let spec = crate::ItemSpec::ordinary("item.test.pebble".parse().unwrap(), "pebble".into());
    let at = Location {
        region: RegionId(5),
        position: Position { x: 8, y: 1, z: 0 },
    };
    ground.place_item_stack(900, at, None, 1, spec).unwrap();
    assert!(ground.actors.shares_actor_payload(&game.actors, east));
    assert_eq!(ground.affected_observers(&game, &actors), vec![east]);
    // A carried item changes what its owner presents.
    let mut carried = game.clone();
    crate::test_support::place_carried_cloak(&mut carried, middle, 901);
    assert!(carried.actors.shares_actor_payload(&game.actors, middle));
    assert_eq!(carried.affected_observers(&game, &actors), vec![middle]);
    let _ = west;
}

#[test]
fn selection_affects_the_old_and_new_selected_observer() {
    let (game, actors) = corridor(&[(1, 2), (3, 6), (5, 6)]);
    note_all(&game, &actors);
    let mut selected = game.clone();
    selected.combat.selected = Some(actors[2]);
    assert_eq!(selected.affected_observers(&game, &actors), vec![actors[2]]);
    let mut moved = selected.clone();
    moved.combat.selected = Some(actors[0]);
    assert_eq!(
        moved.affected_observers(&selected, &actors),
        vec![actors[0], actors[2]]
    );
}

#[test]
fn a_world_change_affects_everyone_even_with_footprints_from_that_world() {
    let (game, actors) = corridor(&[(1, 2), (3, 6), (5, 6)]);
    note_all(&game, &actors);
    let mut dark = game.clone();
    dark.world.set_region_light(RegionId(3), false).unwrap();
    assert_ne!(
        dark.world.perception_snapshot(),
        game.world.perception_snapshot()
    );
    assert_eq!(dark.affected_observers(&game, &actors), actors);
    // Footprints from an older World are not trusted in the newer one, even
    // for a transition that changes nothing.
    assert_eq!(dark.clone().affected_observers(&dark, &actors), actors);
    // Footprints recorded in the changed World, as a rejected candidate
    // would leave them, do not hide the change from a later candidate.
    note_all(&dark, &actors);
    assert_eq!(dark.clone().affected_observers(&dark, &actors), vec![]);
    assert_eq!(dark.affected_observers(&game, &actors), actors);
}

#[test]
fn a_hallucinating_observer_is_affected_by_its_clock_alone() {
    use crate::hallucination_clock::integration_tests::{dose, finish, fixture, potion, start};
    use crate::perception::contract_fixtures::{OWNER, SUBJECT};
    let mut game = fixture();
    let item = potion(&mut game, "item.test.fixture-footprint", vec![dose()]);
    let due = start(&mut game, item);
    finish(&mut game, due);
    let observers = [OWNER, SUBJECT];
    note_all(&game, &observers);
    let mut later = game.clone();
    later.tick += crate::appearance_state::HALLUCINATION_TICK_UNIT;
    assert!(later.actors.shares_actor_payload(&game.actors, OWNER));
    assert_eq!(later.affected_observers(&game, &observers), vec![OWNER]);
}

#[test]
fn an_observer_seeing_beyond_hearing_is_affected() {
    use tor_world::{Extent, Passage, Region, World};
    // One-cell-wide regions let sight cross more portals than hearing and
    // its linked regions reach.
    let mut world = World::new(vec![], vec![]).unwrap();
    let count = 12;
    for id in 1..=count {
        world
            .add_region(Region {
                id: RegionId(id),
                name: format!("Slit {id}"),
                bounds: Extent::new(1, 3, 1).unwrap(),
            })
            .unwrap();
    }
    let at = |region, y| Location {
        region: RegionId(region),
        position: Position { x: 0, y, z: 0 },
    };
    for id in 1..count {
        for (from, direction, to) in [
            (at(id, 0), Direction::East, at(id + 1, 0)),
            (at(id + 1, 0), Direction::West, at(id, 0)),
        ] {
            world
                .connect_area(
                    Passage {
                        from,
                        direction,
                        to,
                    },
                    0,
                    3,
                    1,
                )
                .unwrap();
        }
    }
    let mut game = Game::new(world, 42, crate::test_creatures::content());
    let watcher = game
        .spawn_actor(at(1, 1), NonZeroU64::new(100).unwrap())
        .unwrap();
    crate::test_creatures::configure(
        &mut game,
        watcher,
        "neutral",
        crate::test_creatures::species(),
    );
    let actor = game.actors[&watcher].clone();
    let mut unseen: BTreeSet<RegionId> = game
        .world
        .eye_scene_regions(
            actor.location,
            actor.orientation,
            crate::observation::HEARING_RANGE,
        )
        .unwrap()
        .into_iter()
        .collect();
    unseen.extend(
        game.local_awareness_at(actor.location, actor.orientation, &actor.body)
            .iter()
            .map(|cell| cell.location.region),
    );
    let sight_only: Vec<_> = scene_regions(&game, watcher)
        .difference(&unseen)
        .copied()
        .collect();
    let Some(&region) = sight_only.first() else {
        panic!("sight must reach beyond hearing in this fixture");
    };
    note_all(&game, &[watcher]);
    let mut later = game.clone();
    let spec = crate::ItemSpec::ordinary("item.test.pebble".parse().unwrap(), "pebble".into());
    later
        .place_item_stack(900, at(region.0, 1), None, 1, spec)
        .unwrap();
    assert_eq!(later.affected_observers(&game, &[watcher]), vec![watcher]);
}
