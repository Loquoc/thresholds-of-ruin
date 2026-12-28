//! Tactical fixtures: small maps run through ordinary admitted AI turns, judged
//! by the behavior counts. They pin today's behavior as a baseline; later
//! behavior steps tighten the bounds they improve.
use super::*;
use crate::diagnostics::{work_counts, WorkCounts};
use crate::test_creatures;
use std::collections::BTreeSet;
use std::num::NonZeroU64;
use tor_world::{Extent, Position, Region, RegionId, World};

fn at(x: i32, y: i32) -> Location {
    Location {
        region: RegionId(1),
        position: Position { x, y, z: 0 },
    }
}

/// A 3x5 room (x 0..=2) opening on a one-cell corridor along y = 2 (x 3..=9).
/// The hero waits in the room; `foes` stand in the corridor, nearest first.
fn corridor_fixture(foes: &[i32]) -> (Game, ActorId, Vec<ActorId>) {
    let mut world = World::new(vec![], vec![]).unwrap();
    world
        .add_region(Region {
            id: RegionId(1),
            name: "corridor".into(),
            bounds: Extent::new(10, 5, 1).unwrap(),
        })
        .unwrap();
    let mut game = Game::new(world, 42, test_creatures::content());
    for x in 3..=9 {
        for y in [0, 1, 3, 4] {
            game.set_wall(at(x, y), true).unwrap();
        }
    }
    let hero = game
        .spawn_actor(at(1, 2), NonZeroU64::new(100).unwrap())
        .unwrap();
    test_creatures::configure(&mut game, hero, "hero", test_creatures::species());
    let foes: Vec<_> = foes
        .iter()
        .map(|x| {
            let foe = game
                .spawn_actor(at(*x, 2), NonZeroU64::new(100).unwrap())
                .unwrap();
            test_creatures::configure(&mut game, foe, "foe", test_creatures::species());
            foe
        })
        .collect();
    game.configure_run(
        hero,
        BTreeSet::from([hero]),
        BTreeMap::from([("foe".into(), BTreeSet::from(["hero".into()]))]),
    )
    .unwrap();
    for foe in &foes {
        game.configure_ai(*foe, AiProfile::general()).unwrap();
    }
    game.refresh_navigation();
    (game, hero, foes)
}

/// Run `turns` actions in scheduler order: the hero waits, AI actors take
/// ordinary admitted turns. Returns the change in the work counts.
fn run_turns(game: &mut Game, hero: ActorId, turns: usize) -> WorkCounts {
    let before = work_counts();
    for _ in 0..turns {
        let Some(actor) = game.next_actor() else {
            break;
        };
        if actor == hero {
            game.act(hero, Action::Wait).unwrap();
            continue;
        }
        game.admit_ai_intention(actor).unwrap();
        game.execute_next_intention().unwrap().outcome.unwrap();
    }
    let after = work_counts();
    let mut delta = WorkCounts::default();
    macro_rules! diff { ($($field:ident),+) => { $(delta.$field = after.$field - before.$field;)+ }; }
    diff!(
        ai_decisions,
        ai_attack_decisions,
        ai_attack_abilities,
        ai_attack_waits,
        ai_blocked_waits,
        ai_engagements_started,
        ai_side_approaches
    );
    delta
}

#[test]
fn a_corridor_of_foes_engages_the_hero_and_the_rear_queues() {
    let (mut game, hero, foes) = corridor_fixture(&[4, 5, 6]);
    assert!(foes.iter().all(|foe| game.combat.ai.contains_key(foe)));
    let counts = run_turns(&mut game, hero, 40);
    assert!(counts.ai_decisions > 0);
    assert_eq!(counts.ai_engagements_started, foes.len());
    assert!(counts.ai_attack_abilities > 0, "the front foe must strike");
    // In a one-cell corridor the rear foes wait behind the front one: a foe
    // still inside it has nowhere else to go. Once out, each foe heads for
    // its own free side of the hero rather than the hero's cell.
    assert!(counts.ai_blocked_waits > 0);
    assert!(counts.ai_blocked_waits <= counts.ai_attack_waits);
    assert!(counts.ai_side_approaches > 0);
}
