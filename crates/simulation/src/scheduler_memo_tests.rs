//! The scheduler reuses its answer only while every input it reads matches.
use super::*;
use std::num::NonZeroU64;
use tor_world::{Location, Position, RegionId};

fn at(region: u64, x: i32) -> Location {
    Location {
        region: RegionId(region),
        position: Position { x, y: 1, z: 0 },
    }
}

/// Two actors in region 1 and one in region 3, ready at ticks 10, 20 and 30.
fn fixture() -> (Game, [ActorId; 3]) {
    let mut game = Game::region_corridor(42, 3, crate::test_creatures::content());
    let ids = [(at(1, 2), 10), (at(1, 4), 20), (at(3, 2), 30)].map(|(location, ready)| {
        let id = game
            .spawn_actor(location, NonZeroU64::new(100).unwrap())
            .unwrap();
        set_ready(&mut game, id, ready);
        id
    });
    (game, ids)
}

fn set_ready(game: &mut Game, id: ActorId, ready_at: u64) {
    game.actors.get_mut(&id).unwrap().ready_at = ready_at;
}

/// The scheduler's answer, checked against the canonical scan, and whether it
/// was reused.
fn next(game: &Game) -> (Option<ActorId>, bool) {
    let before = crate::diagnostics::work_counts().scheduler_reuses;
    let next = game.next_scheduled_actor();
    let reused = crate::diagnostics::work_counts().scheduler_reuses > before;
    let fresh = crate::diagnostics::uncounted(|| game.scan_next_scheduled_actor());
    assert_eq!(next, fresh, "the scheduler answers canonically");
    (next, reused)
}

#[test]
fn the_scheduler_reuses_its_answer_until_an_actor_publishes() {
    let (mut game, [first, second, third]) = fixture();
    assert_eq!(next(&game).0, Some(first));
    assert_eq!(next(&game), (Some(first), true));

    set_ready(&mut game, second, 5);
    assert_eq!(next(&game), (Some(second), false));
    assert_eq!(next(&game), (Some(second), true));

    // An edit that changes no value still publishes, and is not trusted.
    drop(game.actors.get_mut(&third));
    assert_eq!(next(&game), (Some(second), false));
}

#[test]
fn the_scheduler_rereads_the_clock_input_boundaries_and_frozen_actors() {
    let (mut game, [first, second, third]) = fixture();
    set_ready(&mut game, second, 5);
    for id in [first, second] {
        game.settle_actor_time(id).unwrap();
    }
    assert_eq!(next(&game).0, Some(second));
    let head = game.actors.publication_head();

    // A waiting boundary is taken first once its actor is ready.
    game.combat
        .input_boundaries
        .insert(third, crate::combat::InputEligibility::Permitted);
    assert_eq!(next(&game), (Some(second), false), "not ready yet");
    game.tick = 30;
    assert_eq!(next(&game), (Some(third), false), "ready with time alone");
    assert_eq!(next(&game), (Some(third), true));
    game.combat.input_boundaries.remove(&third);
    assert_eq!(next(&game), (Some(second), false));
    assert_eq!(game.actors.publication_head(), head, "no actor published");

    // Freezing settled actors at the current tick publishes none of them.
    for id in [first, second] {
        game.settle_actor_time(id).unwrap();
    }
    assert_eq!(next(&game).0, Some(second));
    let head = game.actors.publication_head();
    game.freeze_region_for_body_return_test(RegionId(1))
        .unwrap();
    assert_eq!(game.actors.publication_head(), head, "freezing published");
    assert_eq!(next(&game), (Some(third), false));
    game.thaw_region_for_test(RegionId(1)).unwrap();
    assert_eq!(next(&game), (Some(second), false));
}

#[test]
fn copies_and_rewinds_keep_answers_for_their_own_state() {
    let (mut game, [first, second, _]) = fixture();
    assert_eq!(next(&game).0, Some(first));
    let snapshot = game.clone();
    assert_eq!(
        next(&snapshot),
        (Some(first), true),
        "a copy keeps the entry"
    );

    set_ready(&mut game, second, 5);
    assert_eq!(next(&game), (Some(second), false));
    assert_eq!(next(&snapshot), (Some(first), true));

    // Equal values published on another branch are a different state.
    let mut fork = snapshot.clone();
    set_ready(&mut fork, second, 5);
    assert_eq!(next(&fork), (Some(second), false));

    game = snapshot.clone();
    assert_eq!(next(&game), (Some(first), true), "a rewind restores both");
}

#[test]
fn predicted_turns_follow_the_schedule_after_the_next_actor() {
    let (mut game, [first, second, third]) = fixture();
    assert_eq!(game.predicted_turns(3), [first, second, third]);
    assert_eq!(game.predicted_turns(2), [first, second]);
    assert!(game.predicted_turns(0).is_empty());
    // The first prediction is always the scheduler's own answer.
    set_ready(&mut game, third, 5);
    assert_eq!(game.predicted_turns(3)[0], next(&game).0.unwrap());
    assert_eq!(game.predicted_turns(3), [third, first, second]);
    // Ties in ready time fall back to identity, as the scheduler's do.
    set_ready(&mut game, second, 5);
    let expected = if second < third {
        [second, third]
    } else {
        [third, second]
    };
    assert_eq!(game.predicted_turns(2), expected);
    assert_eq!(game.predicted_turns(1)[0], next(&game).0.unwrap());
}
