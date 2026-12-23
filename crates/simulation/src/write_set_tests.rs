use super::*;
use crate::Action;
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

#[test]
fn an_unchanged_copy_writes_nothing() {
    let (game, _) = corridor(&[(1, 2), (3, 4)]);
    let copy = game.clone();
    assert!(copy.write_set_since(&game).is_empty());
}

#[test]
fn editing_an_actor_writes_only_its_region() {
    let (game, actors) = corridor(&[(1, 2), (3, 4), (5, 6)]);
    let mut candidate = game.clone();
    candidate.actors.get_mut(&actors[1]).unwrap().ready_at += 1;
    assert_eq!(
        candidate.write_set_since(&game),
        WriteSet {
            regions: regions(&[3]),
            world: BTreeSet::new(),
        }
    );
}

#[test]
fn crossing_into_the_next_region_writes_both_regions() {
    let (game, actors) = corridor(&[(2, 11), (4, 4)]);
    let mut candidate = game.clone();
    candidate
        .act(actors[0], Action::Move(Direction::East))
        .unwrap();
    assert_eq!(candidate.actors[&actors[0]].location.region, RegionId(3));
    let writes = candidate.write_set_since(&game);
    assert_eq!(writes.regions, regions(&[2, 3]), "{writes:?}");
}

#[test]
fn creating_an_actor_in_play_writes_its_region_and_identity_namespace() {
    let (game, _) = corridor(&[(1, 2)]);
    let mut candidate = game.clone();
    let spawned = candidate
        .spawn_actor_in_region(at(4, 5), NonZeroU64::new(100).unwrap())
        .unwrap();
    assert!(crate::identity::IdentitySpace::born_in(
        spawned.0,
        RegionId(4)
    ));
    let writes = candidate.write_set_since(&game);
    assert_eq!(writes.regions, regions(&[4]), "{writes:?}");
    assert!(!writes.world.contains(&WorldState::SetupIdentities));
}

#[test]
fn setup_identities_and_ground_items_are_attributed() {
    let (game, _) = corridor(&[(1, 2)]);
    let mut candidate = game.clone();
    candidate
        .place_item(at(5, 3), "item.test.token".parse().unwrap(), "token".into())
        .unwrap();
    let writes = candidate.write_set_since(&game);
    assert_eq!(writes.regions, regions(&[5]), "{writes:?}");
    assert!(writes.world.contains(&WorldState::SetupIdentities));
}

#[test]
fn world_wide_changes_are_named_and_detaching_alone_is_not_a_write() {
    let (game, actors) = corridor(&[(1, 2), (2, 2)]);
    let mut candidate = game.clone();
    let _ = std::ops::DerefMut::deref_mut(&mut candidate.world);
    let _ = std::ops::DerefMut::deref_mut(&mut candidate.intentions);
    assert!(
        candidate.write_set_since(&game).is_empty(),
        "an equal detached copy changes nothing a later reader can see"
    );

    candidate.combat.selected = Some(actors[1]);
    candidate.tick += 1;
    let writes = candidate.write_set_since(&game);
    assert_eq!(
        writes.world,
        BTreeSet::from([WorldState::Combat, WorldState::Tick])
    );
    assert!(writes.regions.is_empty());
}

#[test]
fn a_conflict_needs_a_shared_region_or_a_world_wide_write() {
    let region = WriteSet {
        regions: regions(&[2]),
        world: BTreeSet::new(),
    };
    assert!(region.conflicts_with(&regions(&[2, 3]), false));
    assert!(!region.conflicts_with(&regions(&[3]), false));
    assert!(
        region.conflicts_with(&regions(&[3]), true),
        "a reader of world-wide state sees every region's writes"
    );
    let world = WriteSet {
        regions: BTreeSet::new(),
        world: BTreeSet::from([WorldState::Geometry]),
    };
    assert!(world.conflicts_with(&BTreeSet::new(), false));
    assert!(!WriteSet::default().conflicts_with(&regions(&[1]), true));
}

#[test]
fn a_write_set_is_empty_exactly_when_the_games_are_equal() {
    // A run of real transitions, each checked against the game's own
    // equality, so a change no field comparison reports would fail here.
    let (mut game, _) = corridor(&[(1, 2), (1, 6), (2, 3), (3, 8), (4, 1), (5, 10)]);
    for _ in 0..40 {
        let base = game.clone();
        let Some(next) = game.next_actor() else { break };
        let action = if game.actors[&next].location.position.x < 6 {
            Action::Move(Direction::East)
        } else {
            Action::Move(Direction::West)
        };
        if game.act(next, action).is_err() {
            game.act(next, Action::Wait).unwrap();
        }
        let writes = game.write_set_since(&base);
        assert_eq!(writes.is_empty(), game == base, "{writes:?}");
        assert!(writes.regions.contains(&base.actors[&next].location.region));
        assert_eq!(game.clone().write_set_since(&game), WriteSet::default());
    }
}

#[test]
fn queued_work_writes_its_actors_region_and_only_a_changed_count_is_world_wide() {
    use crate::intention::IntentionOrigin;
    let (game, actors) = corridor(&[(2, 3), (4, 4)]);
    let mut candidate = game.clone();
    let recording = crate::read_set::Recording::start();
    let id = candidate
        .admit_intention(actors[1], Action::Wait, IntentionOrigin::Human)
        .unwrap();
    let reads = recording.finish();
    assert!(crate::identity::IdentitySpace::born_in(id.0, RegionId(4)));
    assert!(
        reads.world.contains(&WorldState::IntentionCount),
        "admission reads the queue's occupancy: {reads:?}"
    );
    let writes = candidate.write_set_since(&game);
    assert_eq!(writes.regions, regions(&[4]), "{writes:?}");
    assert_eq!(writes.world, BTreeSet::from([WorldState::IntentionCount]));

    // Work admitted and run in one transaction leaves the count as it was:
    // only the actor's region, which holds its namespace, is written.
    let mut turn = game.clone();
    let id = turn
        .admit_intention(actors[0], Action::Wait, IntentionOrigin::Human)
        .unwrap();
    let executed = turn.execute_next_intention().unwrap();
    assert_eq!(executed.intention.id, id);
    executed.outcome.unwrap();
    let writes = turn.write_set_since(&game);
    assert_eq!(writes.regions, regions(&[2]), "{writes:?}");
    assert!(
        !writes.world.contains(&WorldState::IntentionCount),
        "{writes:?}"
    );
}

#[test]
fn owner_indexes_are_keyed_reads_written_only_when_their_members_change() {
    use crate::read_set::Recording;
    let (game, actors) = corridor(&[(2, 3), (4, 4)]);
    // An empty index is read as its key alone: no scan, no region.
    let recording = Recording::start();
    assert!(!game.actors.has_guises());
    assert!(!game.actors.has_contextual_recovery());
    assert_eq!(game.actors.hallucination_clock_owners().count(), 0);
    assert_eq!(game.items.fuel_candidates().count(), 0);
    assert!(!game.items.has_ground_scares());
    assert_eq!(game.actors.preparation_owners().count(), 0);
    let reads = recording.finish();
    assert!(!reads.scanned() && reads.regions.is_empty(), "{reads:?}");
    assert_eq!(
        reads.world,
        BTreeSet::from([
            WorldState::GuiseOwners,
            WorldState::ContextualRecoveryOwners,
            WorldState::HallucinationClockOwners,
            WorldState::FuelledItems,
            WorldState::GroundScares,
            WorldState::PreparationOwners,
        ])
    );

    // Gaining a member writes the index and the member's region.
    let mut candidate = game.clone();
    let clock =
        crate::hallucination_clock::HallucinationCadence::new(1, NonZeroU64::new(3).unwrap());
    candidate.actors.get_mut(&actors[1]).unwrap().hallucination = Some(clock);
    let writes = candidate.write_set_since(&game);
    assert_eq!(writes.regions, regions(&[4]), "{writes:?}");
    assert_eq!(
        writes.world,
        BTreeSet::from([WorldState::HallucinationClockOwners])
    );
    // Its members are read where they are, and no other region.
    let recording = Recording::start();
    let owners: Vec<_> = candidate.actors.hallucination_clock_owners().collect();
    let reads = recording.finish();
    assert_eq!(owners, [actors[1]]);
    assert_eq!(reads.regions, regions(&[4]));
    // An edit that keeps every index's membership writes its region only.
    let mut later = candidate.clone();
    later.actors.get_mut(&actors[1]).unwrap().ready_at += 1;
    assert!(later.write_set_since(&candidate).world.is_empty());

    // Fuel follows the item, wherever it lies.
    let mut lit = game.clone();
    let token = lit
        .place_item(at(5, 3), "item.test.token".parse().unwrap(), "token".into())
        .unwrap();
    let placed = lit.clone();
    lit.items.edit(token, |item| {
        item.fuel = Some(crate::portable_light::FuelState {
            remaining: 10,
            lit: true,
        })
    });
    let writes = lit.write_set_since(&placed);
    assert_eq!(writes.regions, regions(&[5]), "{writes:?}");
    assert_eq!(writes.world, BTreeSet::from([WorldState::FuelledItems]));
    let recording = Recording::start();
    assert_eq!(lit.items.fuel_candidates().count(), 1);
    assert_eq!(recording.finish().regions, regions(&[5]));

    // A ground scare is active only while it lies on the ground.
    let mut scared = placed.clone();
    scared.items.edit(token, |item| {
        let mut spec = (*item.spec).clone();
        spec.ground_scare = Some(crate::control_scrolls::ScareSpec {
            condition: crate::content_ids::ConditionId::new("fixture.scared").unwrap(),
            duration: 10,
        });
        item.spec = tor_world::Shared::new(spec);
    });
    let writes = scared.write_set_since(&placed);
    assert_eq!(writes.regions, regions(&[5]), "{writes:?}");
    assert_eq!(writes.world, BTreeSet::from([WorldState::GroundScares]));
    let mut lifted = scared.clone();
    lifted.items.edit(token, |item| {
        item.location = ItemLocation::Carried(actors[0])
    });
    assert_eq!(
        lifted.write_set_since(&scared).world,
        BTreeSet::from([WorldState::GroundScares])
    );
}

#[test]
fn only_world_state_with_recorded_readers_is_keyed() {
    for state in [
        WorldState::IntentionCount,
        WorldState::ContextualRecoveryOwners,
        WorldState::GuiseOwners,
        WorldState::HallucinationClockOwners,
        WorldState::FuelledItems,
        WorldState::GroundScares,
        WorldState::PreparationOwners,
        WorldState::PreparationSettlement,
    ] {
        assert!(state.reads_recorded(), "{state:?}");
    }
    for state in [
        WorldState::Geometry,
        WorldState::Tick,
        WorldState::Events,
        WorldState::Content,
    ] {
        assert!(!state.reads_recorded(), "{state:?}");
    }
}

#[test]
fn an_outer_join_visits_each_key_once_with_its_value_on_each_side() {
    let a = BTreeMap::from([(1, "a1"), (3, "a3"), (4, "a4")]);
    let b = BTreeMap::from([(0, "b0"), (3, "b3"), (5, "b5")]);
    let joined: Vec<_> = super::outer_join(&a, &b)
        .map(|(key, a, b)| (*key, a.copied(), b.copied()))
        .collect();
    assert_eq!(
        joined,
        [
            (0, None, Some("b0")),
            (1, Some("a1"), None),
            (3, Some("a3"), Some("b3")),
            (4, Some("a4"), None),
            (5, None, Some("b5")),
        ]
    );
    let empty = BTreeMap::new();
    assert_eq!(super::outer_join(&empty, &empty).count(), 0);
    assert_eq!(super::outer_join(&a, &empty).count(), 3);
    assert_eq!(super::outer_join(&empty, &b).count(), 3);
}

#[test]
fn changed_keys_are_the_keys_whose_values_differ_in_key_order() {
    let base = BTreeMap::from([(1, 10), (2, 20), (3, 30), (7, 70)]);
    let now = BTreeMap::from([(0, 0), (2, 20), (3, 31), (8, 80)]);
    // The canonical answer: look every key of either map up in both.
    let keys: BTreeSet<_> = now.keys().chain(base.keys()).copied().collect();
    let canonical: Vec<_> = keys
        .into_iter()
        .filter(|key| now.get(key) != base.get(key))
        .collect();
    assert_eq!(super::changed_keys(&now, &base), [0, 1, 3, 7, 8]);
    assert_eq!(super::changed_keys(&now, &base), canonical);
    assert!(super::changed_keys(&now, &now.clone()).is_empty());
}
