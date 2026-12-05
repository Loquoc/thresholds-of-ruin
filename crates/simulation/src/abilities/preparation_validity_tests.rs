//! Witnessed ordered availability: reuse only under a complete unchanged witness.
use crate::{ActorId, Game};
use tor_world::{Location, Position, RegionId};

const OWNER: ActorId = ActorId(1);
const TARGET: ActorId = ActorId(2);

type Change = Box<dyn Fn(&mut Game)>;

fn game() -> Game {
    super::strike_tests::sequence_game_custom(&[0, 10, 20], |_| {}, |_, _| {}).0
}

/// One ordered-resolution check: its result, whether it reused a stored
/// result, and the independent canonical answer for the same state.
fn check(game: &Game) -> (bool, bool, bool) {
    let before = crate::diagnostics::work_counts().preparation_validation_reuses;
    let preparation = game.preparation(OWNER).expect("pending work");
    let witnessed = game.witnessed_preparation_still_available(OWNER, preparation);
    let reused = crate::diagnostics::work_counts().preparation_validation_reuses > before;
    let canonical = game.preparation_still_available(preparation, None);
    (witnessed, reused, canonical)
}

fn cell(x: i32, y: i32) -> Location {
    Location {
        region: RegionId(1),
        position: Position { x, y, z: 0 },
    }
}

fn walkable_away_from(game: &Game, from: Location) -> Location {
    (0..12)
        .flat_map(|x| (0..12).map(move |y| cell(x, y)))
        .filter(|at| game.world.walkable(*at))
        .find(|at| {
            (at.position.x - from.position.x).abs() + (at.position.y - from.position.y).abs() > 3
        })
        .expect("a distant walkable cell")
}

fn wall(game: &Game) -> Location {
    (0..12)
        .flat_map(|x| (0..12).map(move |y| cell(x, y)))
        .find(|at| game.world.is_wall(*at))
        .expect("a wall cell")
}

#[test]
fn ordinary_melee_work_reuses_an_unchanged_witness() {
    let game = game();
    assert_eq!(
        check(&game),
        (true, false, true),
        "first check is canonical"
    );
    assert_eq!(check(&game), (true, true, true), "unchanged inputs reuse");
}

#[test]
fn each_witness_component_alone_forces_a_canonical_check() {
    let warmed = game();
    check(&warmed);
    let far = walkable_away_from(&warmed, warmed.actors[&OWNER].location);
    let wall = wall(&warmed);
    let changes: Vec<(&str, Change)> = vec![
        (
            "owner publication",
            Box::new(|game| drop(game.actors.get_mut(&OWNER))),
        ),
        (
            "target publication",
            Box::new(|game| drop(game.actors.get_mut(&TARGET))),
        ),
        (
            "owner value restored (ABA)",
            Box::new(|game| {
                let ready = game.actors[&OWNER].ready_at;
                game.actors.get_mut(&OWNER).unwrap().ready_at = ready + 1;
                game.actors.get_mut(&OWNER).unwrap().ready_at = ready;
            }),
        ),
        ("actor clock", Box::new(|game| game.tick += 1)),
        (
            "World allocation",
            Box::new(move |game| game.world.set_wall(wall, true).unwrap()),
        ),
        (
            "visibility epoch",
            Box::new(move |game| {
                game.spawn_actor(far, std::num::NonZeroU64::new(100).unwrap())
                    .unwrap();
            }),
        ),
        (
            "selected combat actor",
            Box::new(|game| game.combat.selected = Some(TARGET)),
        ),
        (
            "rules content allocation",
            Box::new(|game| game.content = std::sync::Arc::new((*game.content).clone())),
        ),
        (
            "region freeze",
            Box::new(|game| {
                game.freeze_region_for_body_return_test(RegionId(1))
                    .unwrap()
            }),
        ),
        (
            "target leaves reach",
            Box::new(move |game| game.actors.get_mut(&TARGET).unwrap().location = far),
        ),
    ];
    for (name, change) in changes {
        let mut game = warmed.clone();
        assert!(
            check(&game).1,
            "{name}: the clone inherits the warmed entry"
        );
        change(&mut game);
        let (witnessed, reused, canonical) = check(&game);
        assert!(!reused, "{name}: changed witness must not reuse");
        assert_eq!(witnessed, canonical, "{name}");
        // Unavailable work is interrupted, so only available results are kept.
        assert_eq!(
            check(&game),
            (canonical, canonical, canonical),
            "{name}: re-recorded"
        );
    }
}

#[test]
fn unrelated_hostility_does_not_enter_a_noncontextual_witness() {
    let mut game = game();
    check(&game);
    game.combat
        .hostility
        .entry("neutral".into())
        .or_default()
        .insert("other".into());
    assert_eq!(check(&game), (true, true, true));
}

#[test]
fn clones_rewinds_and_discarded_candidates_keep_their_own_results() {
    let mut game = game();
    check(&game);
    let snapshot = game.clone();
    let far = walkable_away_from(&game, game.actors[&OWNER].location);

    let mut candidate = game.clone();
    candidate.actors.get_mut(&TARGET).unwrap().location = far;
    assert_eq!(check(&candidate), (false, false, false));
    assert_eq!(check(&candidate), (false, false, false), "never recorded");
    drop(candidate);
    assert_eq!(check(&game), (true, true, true), "discarded candidate");

    game.actors.get_mut(&TARGET).unwrap().location = far;
    assert_eq!(check(&game), (false, false, false));
    game = snapshot.clone();
    assert_eq!(
        check(&game),
        (true, true, true),
        "rewind restores its own entry"
    );
    assert_eq!(check(&snapshot), (true, true, true));
}

#[test]
fn ineligible_work_always_runs_the_canonical_check() {
    let (game, _) = super::strike_tests::sequence_game_custom(
        &[0, 10],
        |ability| ability.reach = crate::rules::Reach::Sight { range: 8 },
        |_, _| {},
    );
    for _ in 0..2 {
        let (witnessed, reused, canonical) = check(&game);
        assert!(!reused, "sight reach keeps its canonical path");
        assert_eq!(witnessed, canonical);
    }
}

#[test]
fn ordered_resolution_interrupts_at_the_canonical_boundary() {
    let mut witnessed = game();
    let mut canonical = witnessed.clone();
    let far = walkable_away_from(&witnessed, witnessed.actors[&OWNER].location);
    let start = witnessed.tick;
    let mut reuses = 0;
    for step in 0..40 {
        for game in [&mut witnessed, &mut canonical] {
            game.tick = start + step;
            if step == 13 {
                // Between strike boundaries: the next boundary must interrupt.
                game.actors.get_mut(&TARGET).unwrap().location = far;
            }
        }
        // Several ordered passes share one tick, as later actions do.
        for pass in 0..2 {
            canonical.preparation_validity = Default::default();
            let before = crate::diagnostics::work_counts().preparation_validation_reuses;
            witnessed.resolve_preparations().unwrap();
            reuses += crate::diagnostics::work_counts().preparation_validation_reuses - before;
            canonical.resolve_preparations().unwrap();
            assert_eq!(witnessed, canonical, "step {step} pass {pass}");
            assert_eq!(
                witnessed.event_log, canonical.event_log,
                "step {step} pass {pass}"
            );
        }
    }
    assert!(reuses > 0, "the witnessed run reused unchanged boundaries");
    assert!(
        witnessed.preparation(OWNER).is_none(),
        "the moved target interrupts the work"
    );
}
