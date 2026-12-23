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
        .sound_field(actor.location, crate::sound::ATTACK_LOUDNESS)
        .regions()
        .clone();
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

fn regions(ids: &[u64]) -> BTreeSet<RegionId> {
    ids.iter().copied().map(RegionId).collect()
}

#[test]
fn the_region_index_follows_refreshed_removed_and_cleared_footprints() {
    let (game, actors) = corridor(&[(1, 2), (1, 6)]);
    let (a, b) = (actors[0], actors[1]);
    let stamp = game.actors.mutation_stamp(&a).unwrap();
    let footprint = |ids: &[u64]| Footprint {
        stamp,
        selected: false,
        regions: Arc::new(regions(ids)),
        home: RegionId(ids[0]),
    };
    let mut index = FootprintIndex::default();
    index.insert(a, footprint(&[1, 2]));
    index.insert(b, footprint(&[2, 3]));
    index.assert_inverse();
    assert_eq!(index.touching(&regions(&[2])), vec![a, b]);
    assert_eq!(index.touching(&regions(&[3, 4])), vec![b]);
    assert_eq!(index.touching(&regions(&[1, 3])), vec![a, b], "once each");

    // A refresh over the same regions keeps the index and takes the new stamp.
    let renewed = game.actors.mutation_stamp(&b).unwrap();
    assert_ne!(renewed, stamp);
    index.insert(
        a,
        Footprint {
            stamp: renewed,
            selected: true,
            regions: Arc::new(regions(&[1, 2])),
            home: RegionId(1),
        },
    );
    index.assert_inverse();
    assert_eq!(index.entries[&a].stamp, renewed);
    assert!(index.entries[&a].selected);
    assert_eq!(index.touching(&regions(&[1])), vec![a]);

    // A refreshed footprint leaves its old regions and joins its new ones.
    index.insert(a, footprint(&[3]));
    index.assert_inverse();
    assert_eq!(index.touching(&regions(&[1])), vec![]);
    assert_eq!(index.touching(&regions(&[3])), vec![a, b]);

    index.remove(b);
    index.assert_inverse();
    assert_eq!(index.touching(&regions(&[2, 3])), vec![a]);
    assert!(!index.by_region.contains_key(&RegionId(2)), "no empty sets");

    index.clear();
    index.assert_inverse();
    assert_eq!(index.touching(&regions(&[3])), vec![]);
}

#[test]
fn an_ordered_probe_finds_dense_and_sparse_keys() {
    let map: BTreeMap<ActorId, u64> = (0..40).step_by(2).map(|n| (ActorId(n), n)).collect();
    let mut dense = OrderedProbe::new(&map);
    for n in 0..40 {
        assert_eq!(dense.get(ActorId(n)), (n % 2 == 0).then_some(&n), "key {n}");
    }
    // Gaps far beyond the forward steps seek afresh.
    let mut sparse = OrderedProbe::new(&map);
    for (n, expected) in [
        (0, Some(&0)),
        (21, None),
        (30, Some(&30)),
        (38, Some(&38)),
        (99, None),
    ] {
        assert_eq!(sparse.get(ActorId(n)), expected, "key {n}");
    }
}

#[test]
fn batched_exclusion_matches_each_check_in_any_candidate_order() {
    let places: Vec<_> = (0..12)
        .map(|n| (if n < 4 { 1 } else { 5 }, 1 + n % 8))
        .collect();
    let (mut game, actors) = corridor(&places);
    // Only some observers have footprints; the others are never excluded.
    note_all(&game, &actors[..10]);
    let changed = regions(&[1]);
    let check = |game: &Game, candidates: &[ActorId]| {
        let view = game.footprint_view();
        let excluded = view.excluded(candidates.iter().copied(), &changed);
        let expected: BTreeSet<ActorId> = candidates
            .iter()
            .copied()
            .filter(|id| view.excludes(*id, &changed))
            .collect();
        assert_eq!(excluded.iter().collect::<BTreeSet<_>>(), expected);
        for id in candidates {
            assert_eq!(excluded.contains(*id), expected.contains(id));
        }
        expected
    };
    let far: BTreeSet<_> = actors[4..10].iter().copied().collect();
    assert_eq!(
        check(&game, &actors),
        far,
        "near and unnoted observers stay"
    );
    let mut shuffled: Vec<_> = actors.iter().rev().copied().collect();
    shuffled.extend([actors[5], actors[5], ActorId(9_999)]);
    assert_eq!(check(&game, &shuffled), far, "order, repeats and strangers");
    let sparse = [actors[0], actors[4], actors[9], actors[11]];
    assert_eq!(
        check(&game, &sparse),
        BTreeSet::from([actors[4], actors[9]])
    );

    // A republished observer no longer matches its footprint's stamp.
    drop(game.actors.get_mut(&actors[6]));
    let mut expected = far.clone();
    expected.remove(&actors[6]);
    assert_eq!(check(&game, &actors), expected);
    // Selection is part of the footprint.
    game.combat.selected = Some(actors[7]);
    expected.remove(&actors[7]);
    assert_eq!(check(&game, &actors), expected);
}

#[test]
fn membership_since_a_base_names_births_and_removals_without_reads() {
    let (base, actors) = corridor(&[(1, 2), (1, 6), (5, 6)]);
    let mut game = base.clone();
    assert_eq!(game.actor_membership_since(&base), (vec![], vec![]));
    game.act(actors[0], Action::Move(Direction::East)).unwrap();
    let born = game
        .spawn_actor_in_region(
            Location {
                region: RegionId(3),
                position: Position { x: 4, y: 1, z: 0 },
            },
            NonZeroU64::new(100).unwrap(),
        )
        .unwrap();
    game.actors.remove(&actors[2]);
    let recording = crate::read_set::Recording::start();
    let changes = game.actor_membership_since(&base);
    let reads = recording.finish();
    // The mover changed but stayed, so only the birth and the removal count.
    assert_eq!(changes, (vec![born], vec![actors[2]]));
    assert!(reads.regions.is_empty() && !reads.scanned(), "{reads:?}");
    assert_eq!(
        base.actor_membership_since(&game),
        (vec![actors[2]], vec![born])
    );
}

#[test]
fn disjointness_probes_the_smaller_set_either_way() {
    for (a, b) in [
        (vec![], vec![]),
        (vec![1], vec![]),
        (vec![2], vec![1, 3, 5, 7]),
        (vec![5], vec![1, 3, 5, 7]),
        (vec![1, 3], vec![3, 4]),
        (vec![0, 9], vec![1, 2, 3]),
    ] {
        let (a, b): (BTreeSet<u64>, BTreeSet<u64>) =
            (a.into_iter().collect(), b.into_iter().collect());
        assert_eq!(disjoint(&a, &b), a.is_disjoint(&b), "{a:?} {b:?}");
        assert_eq!(disjoint(&b, &a), a.is_disjoint(&b), "{b:?} {a:?}");
    }
}

#[test]
fn ascending_footprint_proofs_match_each_check() {
    let places: Vec<_> = (0..12)
        .map(|n| (if n < 4 { 1 } else { 5 }, 1 + n % 8))
        .collect();
    let (mut game, actors) = corridor(&places);
    // Only some observers have footprints; the others are never proven.
    note_all(&game, &actors[..10]);
    let changed = regions(&[1]);
    let any_stamp = game.actors.mutation_stamp(&actors[0]).unwrap();
    let check = |game: &Game, observers: &[ActorId]| {
        let view = game.footprint_view();
        let mut ascending = view.ascending();
        let mut proven = BTreeSet::new();
        for &observer in observers {
            let stamp = game.actors.mutation_stamp(&observer).unwrap_or(any_stamp);
            let unseen = view.unreached(observer, stamp, &changed);
            assert_eq!(ascending.unreached(observer, stamp, &changed), unseen);
            if unseen {
                proven.insert(observer);
            }
        }
        proven
    };
    let far: BTreeSet<_> = actors[4..10].iter().copied().collect();
    assert_eq!(
        check(&game, &actors),
        far,
        "near and unnoted observers stay"
    );
    let sparse = [
        actors[0],
        actors[4],
        actors[9],
        actors[11],
        ActorId(u64::MAX),
    ];
    assert_eq!(
        check(&game, &sparse),
        BTreeSet::from([actors[4], actors[9]])
    );
    // A republished observer no longer matches its footprint's stamp, and
    // selection is part of the footprint.
    drop(game.actors.get_mut(&actors[6]));
    game.combat.selected = Some(actors[7]);
    let mut expected = far;
    expected.remove(&actors[6]);
    expected.remove(&actors[7]);
    assert_eq!(check(&game, &actors), expected);
}

#[test]
fn a_sound_reaches_listeners_standing_where_it_is_heard_or_seeing_its_makers() {
    let (game, actors) = corridor(&[(1, 2), (5, 6)]);
    let (west, east) = (actors[0], actors[1]);
    note_all(&game, &actors);
    let beside = *scene_regions(&game, east)
        .iter()
        .find(|region| **region != RegionId(5))
        .expect("the east listener sees into a neighboring region");
    assert!(!scene_regions(&game, west).contains(&beside));
    let beside = regions(&[beside.0]);
    let view = game.footprint_view();
    let stamp = |id| game.actors.mutation_stamp(&id).unwrap();
    // Seeing where a sound is heard is not hearing it, though seeing a
    // change there is perceiving it.
    assert!(view.unreached(east, stamp(east), Reach::heard(&beside)));
    assert!(!view.unreached(east, stamp(east), &beside));
    assert!(!view.unreached(east, stamp(east), Reach::heard(&regions(&[5]))));
    // Seeing the bodies that made it reaches the listener wherever it is heard.
    let nowhere_near = regions(&[1]);
    assert!(!view.unreached(east, stamp(east), Reach::sound(&nowhere_near, &beside)));
    assert!(!view.unreached(west, stamp(west), Reach::heard(&nowhere_near)));
    let mut ascending = view.ascending();
    for (id, reach, expected) in [
        (west, Reach::sound(&nowhere_near, &beside), false),
        (east, Reach::heard(&beside), true),
    ] {
        assert_eq!(ascending.unreached(id, stamp(id), reach), expected);
    }
    for reach in [
        Reach::heard(&beside),
        Reach::heard(&nowhere_near),
        Reach::sound(&nowhere_near, &beside),
        Reach::from(&beside),
    ] {
        let excluded = view.excluded(actors.iter().copied(), reach);
        for id in &actors {
            assert_eq!(excluded.contains(*id), view.excludes(*id, reach));
            assert_eq!(
                excluded.contains(*id),
                view.unreached(*id, stamp(*id), reach)
            );
        }
    }
}
