//! Retained melee contact endpoints survive visibility changes they do not read.
use super::*;
use std::num::NonZeroU64;
use tor_world::{Position, RegionId};

fn at(region: u64, x: i32, y: i32) -> Location {
    Location {
        region: RegionId(region),
        position: Position { x, y, z: 0 },
    }
}

/// A source at (5, 1) in a 12 by 3 corridor region, a bystander far away in
/// region 3, and two creatures that can stand beside the source.
fn fixture() -> (Game, [ActorId; 4]) {
    let mut game = Game::region_corridor(42, 3, crate::test_creatures::content());
    let ids = [at(1, 5, 1), at(3, 5, 1), at(1, 9, 1), at(1, 9, 2)].map(|location| {
        let id = game
            .spawn_actor(location, NonZeroU64::new(100).unwrap())
            .unwrap();
        crate::test_creatures::configure(
            &mut game,
            id,
            "neutral",
            crate::test_creatures::species(),
        );
        id
    });
    (game, ids)
}

fn reuses() -> usize {
    crate::diagnostics::work_counts().contact_neighborhood_reuses
}

/// The retained scene's endpoints, checked against a fresh computation over
/// the same scene, and whether they were reused.
fn endpoints(game: &Game, scene: &CachedScene, source: ActorId) -> (BTreeSet<Location>, bool) {
    let before = reuses();
    let locations = scene.contact_locations(game, source);
    assert_eq!(
        *locations,
        game.melee_contact_locations_in_scene(source, &scene.cells, None)
    );
    ((*locations).clone(), reuses() > before)
}

#[test]
fn contact_endpoints_survive_visibility_changes_away_from_the_source() {
    let (mut game, [source, far, _, _]) = fixture();
    let scene = game.scene_snapshot_shared(source).unwrap();
    let (first, _) = endpoints(&game, &scene, source);
    assert!(first.contains(&at(1, 6, 2)), "a clear diagonal is in reach");
    let epoch = game.actors.visibility_epoch();
    game.teleport(far, at(3, 8, 1)).unwrap();
    assert_ne!(game.actors.visibility_epoch(), epoch);
    let (moved, reused) = endpoints(&game, &scene, source);
    assert!(reused, "a body far from the source is not read");
    assert_eq!(moved, first);
}

#[test]
fn contact_endpoints_reread_bodies_that_arrive_beside_leave_or_move_around_the_source() {
    let (mut game, [source, _, east, north]) = fixture();
    let scene = game.scene_snapshot_shared(source).unwrap();
    let (open, _) = endpoints(&game, &scene, source);
    // Both sides of the (6, 2) diagonal become occupied.
    game.teleport(north, at(1, 5, 2)).unwrap();
    let (half, _) = endpoints(&game, &scene, source);
    assert!(half.contains(&at(1, 6, 2)), "one clear side still passes");
    game.teleport(east, at(1, 6, 1)).unwrap();
    let (blocked, reused) = endpoints(&game, &scene, source);
    assert!(
        !reused,
        "first-red: a body arriving beside the source is reread"
    );
    assert!(!blocked.contains(&at(1, 6, 2)));
    // The same two bodies stay beside the source; one moves to its other side.
    game.teleport(north, at(1, 5, 0)).unwrap();
    let (turned, reused) = endpoints(&game, &scene, source);
    assert!(!reused, "first-red: a side occupant that moves is reread");
    assert!(turned.contains(&at(1, 6, 2)) && !turned.contains(&at(1, 6, 0)));
    game.teleport(east, at(1, 9, 1)).unwrap();
    let (left, reused) = endpoints(&game, &scene, source);
    assert!(!reused, "a body leaving the source's side is reread");
    assert_eq!(left, open);
}

#[test]
fn contact_endpoints_reread_the_source_body() {
    let (mut game, [source, _, _, _]) = fixture();
    let scene = game.scene_snapshot_shared(source).unwrap();
    let (first, _) = endpoints(&game, &scene, source);
    game.teleport(source, at(1, 4, 1)).unwrap();
    let (moved, reused) = endpoints(&game, &scene, source);
    assert!(!reused, "first-red: the source's own body is reread");
    assert_ne!(moved, first);
}
