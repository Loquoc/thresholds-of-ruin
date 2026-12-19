use super::*;
use crate::{Action, ActorId, Game, ItemLocation};
use std::num::NonZeroU64;
use tor_world::{Direction, Location, Position};

fn at(region: u64, x: i32) -> Location {
    Location {
        region: RegionId(region),
        position: Position { x, y: 1, z: 0 },
    }
}

/// A five-region corridor with neutral actors at `(region, x)`.
fn corridor(places: &[(u64, i32)]) -> (Game, Vec<ActorId>) {
    let mut game = Game::region_corridor(42, 5, crate::test_creatures::content());
    let mut actors = Vec::new();
    for &(region, x) in places {
        let actor = game
            .spawn_actor(at(region, x), NonZeroU64::new(100).unwrap())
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

fn regions(ids: &[u64]) -> BTreeSet<RegionId> {
    ids.iter().copied().map(RegionId).collect()
}

fn record(read: impl FnOnce()) -> ReadSet {
    let recording = Recording::start();
    read();
    recording.finish()
}

#[test]
fn reading_an_actor_reads_only_its_region() {
    let (game, actors) = corridor(&[(1, 2), (3, 4), (5, 6)]);
    let reads = record(|| {
        assert!(game.actors.get(&actors[1]).is_some());
        assert!(game.actors.contains_key(&actors[1]));
        let _ = &game.actors[&actors[1]];
    });
    assert_eq!(reads.regions, regions(&[3]));
    assert!(!reads.scanned(), "{reads:?}");
}

#[test]
fn iterating_every_actor_is_a_scan_named_by_its_caller() {
    let (game, _) = corridor(&[(1, 2), (3, 4)]);
    let line = line!() + 2;
    let reads = record(|| {
        assert_eq!(game.actors.iter().count(), 2);
    });
    let site = format!("{}:{line}", file!());
    assert_eq!(reads.scans, BTreeMap::from([(site, 1)]), "{reads:?}");
    assert!(reads.scanned());
}

#[test]
fn a_missing_identity_reads_the_region_that_would_create_it() {
    let (game, _) = corridor(&[(1, 2)]);
    let unborn = ActorId((4 << crate::identity::SEQUENCE_BITS) | 0xFFFF);
    let reads = record(|| {
        assert!(game.actors.get(&unborn).is_none());
        assert!(game.items.get(&crate::ItemId(unborn.0)).is_none());
    });
    assert_eq!(reads.regions, regions(&[4]));

    // Only scenario setup issues namespace 0, never a transition.
    let setup = ActorId(0xFFFF);
    let reads = record(|| assert!(game.actors.get(&setup).is_none()));
    assert_eq!(reads, ReadSet::default());
}

#[test]
fn location_lookups_read_the_location_region() {
    let (game, _) = corridor(&[(2, 3)]);
    let reads = record(|| {
        let _ = game.actors.at(&game.world, at(2, 3));
        let _ = game.actors.in_region(RegionId(4)).count();
        let _ = game.items.at(ItemLocation::Ground(at(5, 1))).count();
    });
    assert_eq!(reads.regions, regions(&[2, 4, 5]));
    assert!(!reads.scanned(), "{reads:?}");
}

#[test]
fn carried_items_resolve_to_their_carriers_region() {
    let (mut game, actors) = corridor(&[(1, 2), (4, 6)]);
    let token = "item.test.token".parse().unwrap();
    let item = game.place_item(at(1, 2), token, "token".into()).unwrap();
    game.items
        .edit(item, |item| {
            item.location = ItemLocation::Carried(actors[1])
        })
        .unwrap();
    let reads = record(|| {
        assert!(game.items.get(&item).is_some());
    });
    assert!(reads.regions.is_empty(), "{reads:?}");
    assert_eq!(reads.carriers, BTreeSet::from([actors[1]]));
    let resolved = reads.resolve(&[&game]);
    assert_eq!(resolved.regions, regions(&[4]));
    assert!(resolved.carriers.is_empty());

    // A carrier that moved between base and result is read in both regions.
    let mut moved = game.clone();
    moved.actors.get_mut(&actors[1]).unwrap().location = at(5, 1);
    let reads = record(|| {
        let _ = game.items.at(ItemLocation::Carried(actors[1])).count();
    });
    assert_eq!(reads.resolve(&[&game, &moved]).regions, regions(&[4, 5]));
}

#[test]
fn an_action_reads_the_regions_it_moves_between() {
    let (game, actors) = corridor(&[(2, 11), (4, 4)]);
    let mut candidate = game.clone();
    let reads = record(|| {
        candidate
            .act(actors[0], Action::Move(Direction::East))
            .unwrap();
    })
    .resolve(&[&game, &candidate]);
    assert_eq!(candidate.actors[&actors[0]].location.region, RegionId(3));
    assert!(reads.regions.is_superset(&regions(&[2, 3])), "{reads:?}");
    let writes = candidate.write_set_since(&game);
    assert!(
        reads.scanned() || reads.regions.is_superset(&writes.regions),
        "every written region was read: {reads:?} {writes:?}"
    );
}

#[test]
fn only_a_running_recording_records() {
    let (game, actors) = corridor(&[(1, 2)]);
    assert!(Recording::available());
    let _ = game.actors.get(&actors[0]);
    let reads = record(|| {});
    assert_eq!(reads, ReadSet::default(), "reads before start are not kept");

    let recording = Recording::start();
    let _ = game.actors.get(&actors[0]);
    drop(recording);
    let reads = record(|| {});
    assert_eq!(reads, ReadSet::default(), "a dropped recording stops");
}

#[test]
#[should_panic(expected = "one read recording per thread")]
fn recordings_do_not_nest() {
    let _outer = Recording::start();
    let _inner = Recording::start();
}

fn queue_aggravation_trial(game: &mut Game, actor: ActorId, denominator: u32) {
    let mut awareness = game.actors.awareness_mut(&actor).unwrap();
    awareness.advance(500, denominator).unwrap();
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "a transaction committed with queued work")]
fn a_committed_game_holds_no_queued_work() {
    let (mut game, actors) = corridor(&[(2, 3)]);
    game.debug_assert_settled();
    queue_aggravation_trial(&mut game, actors[0], 1);
    game.debug_assert_settled();
}

#[test]
fn draining_a_queue_reads_only_what_was_queued() {
    let (mut game, actors) = corridor(&[(1, 2), (3, 4), (5, 6)]);
    queue_aggravation_trial(&mut game, actors[1], 1);
    assert!(!game.actors.drained());
    let reads = record(|| game.settle_aggravation().unwrap());
    assert!(game.actors.drained());
    assert!(!reads.scanned(), "{reads:?}");
    assert!(reads.regions.contains(&RegionId(3)), "{reads:?}");
    assert!(
        !reads.regions.contains(&RegionId(1)) && !reads.regions.contains(&RegionId(5)),
        "{reads:?}"
    );
}

#[test]
fn scheduler_queries_are_not_reads_of_the_transaction() {
    let (game, actors) = corridor(&[(1, 2), (3, 4)]);
    let reads = record(|| {
        let _ = game.next_actor();
        let _ = game.next_decision_ready_at();
        let _ = game.next_creature_event_tick();
        let _ = game.next_attack_tick();
        // Recording resumes after each query.
        let _ = game.actors.get(&actors[1]);
    });
    assert_eq!(reads.regions, regions(&[3]));
    assert!(!reads.scanned(), "{reads:?}");
}

#[test]
fn settling_at_a_ready_actor_reads_no_other_region() {
    // The scheduler's next actor stands in region 1. Settling finds it ready
    // at the current tick without reading its record into the transaction.
    let (mut game, actors) = corridor(&[(1, 2), (3, 4)]);
    let next = game.next_actor().expect("a scheduled actor");
    assert_eq!(game.actors[&next].location.region, RegionId(1));
    let ready_at = game.actors[&next].ready_at;
    game.tick = ready_at;
    // Before the first commit the hunger pass reads every loaded region.
    game.commit_settled();
    let reads = record(|| {
        game.advance_to_next_decision().unwrap();
        let _ = game.actors.get(&actors[1]);
    });
    assert_eq!(game.tick, ready_at, "the ready actor decides now");
    assert!(!reads.regions.contains(&RegionId(1)), "{reads:?}");
    assert!(!reads.scanned(), "{reads:?}");
}

#[test]
fn a_clock_advance_reads_every_loaded_region_without_scanning() {
    // Without gravity the advance only settles due work; with it, every
    // loaded actor and item is integrated each tick.
    for gravity in [false, true] {
        let (mut game, _) = corridor(&[(1, 2), (3, 4)]);
        if gravity {
            for region in 1..=5 {
                game.set_gravity(RegionId(region), [0, 0, -1]).unwrap();
            }
        }
        let start = game.tick();
        let reads = record(|| {
            assert_eq!(game.advance_physics(start).unwrap(), start);
        });
        assert_eq!(
            reads.clock_advances, 0,
            "staying at the same tick is a query: {reads:?}"
        );
        let reads = record(|| {
            assert!(game.advance_physics(start + 50).unwrap() > start);
        });
        assert_eq!(reads.clock_advances, 1, "{reads:?}");
        assert!(!reads.scanned(), "gravity {gravity}: {:?}", reads.scans);
        assert_eq!(reads.regions, regions(&[1, 2, 3, 4, 5]), "{reads:?}");
    }
}

#[test]
fn a_clock_advance_is_its_own_unit_of_the_transition() {
    let (mut game, _) = corridor(&[(1, 2), (3, 4)]);
    // Both are ready at the start; once one has waited, the other's wait
    // leaves nobody ready, so the clock moves.
    let first = game.next_actor().expect("a scheduled actor");
    game.act(first, Action::Wait).unwrap();
    let second = game.next_actor().expect("the other actor");
    assert_ne!(first, second);
    let before = game.tick();
    let recording = Recording::start();
    game.act(second, Action::Wait).unwrap();
    let (reads, units) = recording.finish_units();
    assert!(game.tick() > before, "the wait moves the clock");
    let kinds: Vec<UnitKind> = units.iter().map(|unit| unit.kind).collect();
    assert_eq!(kinds, [UnitKind::Transition, UnitKind::Clock]);
    // The first unit starts at the base; the clock unit at the game the
    // action left, before the clock moved.
    assert!(units[0].start.is_none());
    let clock = units[1].start.as_ref().expect("a snapshot");
    assert_eq!(clock.tick(), before);
    // Every read belongs to some unit, and no unit reads beyond the whole.
    let mut union = ReadSet::default();
    for unit in &units {
        union.regions.extend(unit.reads.regions.iter().copied());
        union.clock_advances += unit.reads.clock_advances;
        for (site, count) in &unit.reads.scans {
            *union.scans.entry(site.clone()).or_default() += count;
        }
    }
    assert_eq!(union.regions, reads.regions);
    assert_eq!(union.scans, reads.scans);
    assert_eq!(
        (units[0].reads.clock_advances, units[1].reads.clock_advances),
        (0, 1)
    );
}

#[test]
fn without_a_recording_a_unit_boundary_keeps_nothing() {
    let (game, _) = corridor(&[(1, 2)]);
    unit(UnitKind::Clock, &game);
    let recording = Recording::start();
    let (_, units) = recording.finish_units();
    assert_eq!(units.len(), 1, "only the transition itself");
    assert_eq!(units[0].kind, UnitKind::Transition);
}

#[test]
fn a_host_transactions_opening_and_closing_are_units_of_their_own() {
    let (mut game, _) = corridor(&[(1, 2), (3, 4)]);
    let actor = game.next_actor().expect("a scheduled actor");
    let recording = Recording::start();
    game.act_for_host(actor, Action::Wait).unwrap();
    let (_, units) = recording.finish_units();
    let kinds: Vec<UnitKind> = units.iter().map(|unit| unit.kind).collect();
    assert_eq!(
        kinds,
        [UnitKind::Framing, UnitKind::Transition, UnitKind::Framing]
    );
    // The action runs with the transaction open, and the closing unit
    // starts before it closes.
    let action = units[1].start.as_ref().expect("a snapshot");
    let closing = units[2].start.as_ref().expect("a snapshot");
    assert!(action.host_region_continuation && closing.host_region_continuation);
    assert!(!game.host_region_continuation);
}
