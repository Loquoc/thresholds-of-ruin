//! Group tactics run through ordinary AI choices on small maps. Expected
//! cells are written out from each map's geometry, not recomputed.
use super::*;
use crate::ai::{AiProfile, State};
use crate::behavior::Engagement;
use crate::perception::ActorReferenceKind;
use crate::test_creatures;
use std::num::NonZeroU64;
use tor_world::{Extent, Position, Region, RegionId, World};

fn at(x: i32, y: i32) -> Location {
    Location {
        region: RegionId(1),
        position: Position { x, y, z: 0 },
    }
}

/// A 9x7 room with `walls`, the hero at `hero` and creatures allied to one
/// another at `foes`, in that order of identity. Every foe runs the general
/// AI profile.
fn room(
    walls: &[(i32, i32)],
    hero: (i32, i32),
    foes: &[(i32, i32)],
) -> (Game, ActorId, Vec<ActorId>) {
    room_with(test_creatures::species(), walls, hero, foes)
}

/// [`room`] with every creature of `species`.
fn room_with(
    species: crate::creatures::Species,
    walls: &[(i32, i32)],
    hero: (i32, i32),
    foes: &[(i32, i32)],
) -> (Game, ActorId, Vec<ActorId>) {
    let mut world = World::new(vec![], vec![]).unwrap();
    world
        .add_region(Region {
            id: RegionId(1),
            name: "room".into(),
            bounds: Extent::new(9, 7, 1).unwrap(),
        })
        .unwrap();
    let mut game = Game::new(
        world,
        42,
        test_creatures::content_with(species.clone(), vec![]),
    );
    for (x, y) in walls {
        game.set_wall(at(*x, *y), true).unwrap();
    }
    let spawn = |game: &mut Game, (x, y): (i32, i32), faction: &str| {
        let id = game
            .spawn_actor(at(x, y), NonZeroU64::new(100).unwrap())
            .unwrap();
        test_creatures::configure(game, id, faction, species.clone());
        id
    };
    let hero = spawn(&mut game, hero, "hero");
    let foes: Vec<_> = foes
        .iter()
        .map(|foe| spawn(&mut game, *foe, "foe"))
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

fn plan(game: &Game, actor: ActorId, target: ActorId) -> Option<SidePlan> {
    let view = game.observe(actor).unwrap();
    game.side_plan(actor, target, &view)
}

fn king_moves(a: Location, b: Location) -> u32 {
    a.position
        .x
        .abs_diff(b.position.x)
        .max(a.position.y.abs_diff(b.position.y))
}

/// A one-cell corridor along y = 3 from x = 5 east, opening on a 5x7 room.
fn corridor_walls() -> Vec<(i32, i32)> {
    (5..9)
        .flat_map(|x| (0..7).filter(|y| *y != 3).map(move |y| (x, y)))
        .collect()
}

#[test]
fn foes_from_one_corridor_take_different_sides_and_all_reach_the_target() {
    let (mut game, hero, foes) = room(&corridor_walls(), (2, 3), &[(5, 3), (6, 3), (7, 3)]);
    // Nearest pair first: the front foe takes the side straight ahead, and
    // the foes behind it the two diagonal sides left, in cell order.
    assert_eq!(plan(&game, foes[0], hero), Some(SidePlan::Take(at(3, 3))));
    assert_eq!(plan(&game, foes[1], hero), Some(SidePlan::Take(at(3, 2))));
    assert_eq!(plan(&game, foes[2], hero), Some(SidePlan::Take(at(3, 4))));
    let before = crate::diagnostics::work_counts();
    let mut most_beside = 0;
    for _ in 0..60 {
        let Some(actor) = game.next_actor() else {
            break;
        };
        if actor == hero {
            game.act(hero, Action::Wait).unwrap();
        } else {
            game.admit_ai_intention(actor).unwrap();
            game.execute_next_intention().unwrap().outcome.unwrap();
        }
        let hero_at = game.actors[&hero].location;
        let beside: BTreeSet<_> = foes
            .iter()
            .map(|foe| game.actors[foe].location)
            .filter(|foe| king_moves(*foe, hero_at) == 1)
            .collect();
        most_beside = most_beside.max(beside.len());
        if most_beside == foes.len() {
            break;
        }
    }
    assert_eq!(most_beside, foes.len(), "every foe reaches its own side");
    let after = crate::diagnostics::work_counts();
    assert!(after.ai_side_approaches > before.ai_side_approaches);
}

#[test]
fn allies_that_share_a_view_never_claim_the_same_side() {
    // A fixed pseudo-random walk over placements in an open room.
    let mut seed = 0x2545_f491_u32;
    let mut next = |bound: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % bound
    };
    let hero = (4, 3);
    for _ in 0..24 {
        let count = 2 + next(3) as usize;
        let mut foes = Vec::new();
        while foes.len() < count {
            let cell = (next(9) as i32, next(7) as i32);
            let away = (cell.0 - hero.0).abs().max((cell.1 - hero.1).abs());
            if away >= 2 && !foes.contains(&cell) {
                foes.push(cell);
            }
        }
        let (game, hero_id, ids) = room(&[], hero, &foes);
        let mut sides = BTreeSet::new();
        for id in &ids {
            let Some(SidePlan::Take(side)) = plan(&game, *id, hero_id) else {
                panic!("{foes:?}: eight free sides cover at most four foes");
            };
            assert_eq!(king_moves(side, at(hero.0, hero.1)), 1);
            assert!(sides.insert(side), "{foes:?}: side {side:?} claimed twice");
        }
    }
}

/// The hero stands at the dead end (1, 3) of a corridor along y = 3 that
/// opens at x = 5 onto a room. Only (2, 3) touches the hero.
fn alcove_walls() -> Vec<(i32, i32)> {
    let mut walls: Vec<_> = (0..7).map(|y| (0, y)).collect();
    walls.extend((1..5).flat_map(|x| (0..7).filter(|y| *y != 3).map(move |y| (x, y))));
    walls
}

/// A 3x5 room (x 0..=2) whose east wall at x = 3 has a doorway at (3, 2),
/// leading to a corridor along y = 2. The hero stands in the room's
/// north-west corner, which only (1, 0), (0, 1) and (1, 1) touch.
fn doorway_walls() -> Vec<(i32, i32)> {
    let mut walls: Vec<_> = (0..7).filter(|y| *y != 2).map(|y| (3, y)).collect();
    walls.extend((4..9).flat_map(|x| (0..7).filter(|y| *y != 2).map(move |y| (x, y))));
    walls.extend((0..3).flat_map(|x| [(x, 5), (x, 6)]));
    walls
}

#[test]
fn with_every_side_taken_a_creature_steps_out_of_the_doorway_and_waits() {
    let foes = [(1, 0), (0, 1), (1, 1), (3, 2)];
    let (mut game, hero, foes) = room(&doorway_walls(), (0, 0), &foes);
    let late = foes[3];
    assert_eq!(plan(&game, late, hero), Some(SidePlan::HoldBack));
    // (2, 2) is the doorway's mouth; (2, 1) is nearer the hero than (2, 3)
    // and still in plain view of it.
    let decision = game.choose_ai(late).unwrap();
    assert_eq!(decision.action, Action::Move(Direction::NorthWest));
    assert_eq!(decision.tactic, Some(Tactic::HoldBack));
    assert_eq!(decision.ai.state, State::Attack);
    game.teleport(late, at(2, 1)).unwrap();
    let decision = game.choose_ai(late).unwrap();
    assert_eq!(decision.action, Action::Wait);
    assert_eq!(decision.tactic, Some(Tactic::HoldBack));
    // Once (1, 0) frees, the waiting creature takes it.
    game.teleport(foes[0], at(2, 4)).unwrap();
    let decision = game.choose_ai(late).unwrap();
    assert_eq!(decision.tactic, Some(Tactic::SideApproach));
    assert_eq!(decision.action, Action::Move(Direction::NorthWest));
}

#[test]
fn a_creature_holding_back_in_a_dead_end_corridor_waits_in_view() {
    // Every cell beside the corridor is out of the hero's line, so the rear
    // foe stays where it can still see the fight.
    let (game, hero, foes) = room(&alcove_walls(), (1, 3), &[(3, 3), (4, 3)]);
    assert_eq!(plan(&game, foes[0], hero), Some(SidePlan::Take(at(2, 3))));
    assert_eq!(plan(&game, foes[1], hero), Some(SidePlan::HoldBack));
    let decision = game.choose_ai(foes[1]).unwrap();
    assert_eq!(decision.action, Action::Wait);
    assert_eq!(decision.tactic, Some(Tactic::HoldBack));
}

#[test]
fn far_from_a_crowded_target_a_creature_keeps_approaching() {
    let (game, hero, foes) = room(&alcove_walls(), (1, 3), &[(3, 3), (7, 3)]);
    assert_eq!(plan(&game, foes[1], hero), Some(SidePlan::HoldBack));
    let decision = game.choose_ai(foes[1]).unwrap();
    assert_eq!(decision.tactic, None);
    assert_eq!(decision.action, Action::Move(Direction::West));
}

#[test]
fn no_assignment_counts_an_ally_the_creature_cannot_see() {
    // An ally walled off at (2, 5) is nearer the only side than the foe at
    // (5, 3), but nothing discloses it to that foe.
    let mut walls = alcove_walls();
    walls.retain(|cell| *cell != (2, 5));
    let (game, hero, foes) = room(&walls, (1, 3), &[(5, 3), (2, 5)]);
    let (seer, hidden) = (foes[0], foes[1]);
    let view = game.observe(seer).unwrap();
    assert!(view.visible_actors.iter().all(|row| row.id != hidden));
    assert_eq!(plan(&game, seer, hero), Some(SidePlan::Take(at(2, 3))));
    // Disclosed in the corridor instead, the same ally would take the side.
    let (game, hero, foes) = room(&alcove_walls(), (1, 3), &[(5, 3), (3, 3)]);
    assert_eq!(plan(&game, foes[0], hero), Some(SidePlan::HoldBack));
}

#[test]
fn a_multi_cell_or_adjacent_creature_uses_ordinary_pursuit() {
    let (mut game, hero, foes) = room(&[], (4, 3), &[(4, 1), (4, 6)]);
    assert!(matches!(
        plan(&game, foes[0], hero),
        Some(SidePlan::Take(_))
    ));
    game.teleport(foes[0], at(4, 2)).unwrap();
    assert_eq!(
        plan(&game, foes[0], hero),
        None,
        "already beside the target"
    );
    let mut body = (*game.actors[&foes[1]].body).clone();
    body.cells.push([1, 0, 0]);
    game.set_body(foes[1], body).unwrap();
    assert_eq!(plan(&game, foes[1], hero), None, "spans two cells");
}

/// The ray fixture's caster at the west end (0, 1) of its room, an ally of it
/// at (1, 1) and the hero four cells east at (4, 1). Every bearing from
/// (0, 1) crosses the ally.
fn blocked_caster() -> (Game, ActorId, ActorId) {
    blocked_caster_with(true)
}

fn blocked_caster_with(group_tactics: bool) -> (Game, ActorId, ActorId) {
    let (mut game, blocker, _) =
        super::super::ray_tests::disclosed_blocker_fixture_with(false, "foe", group_tactics);
    let caster = ActorId(2);
    game.teleport(blocker, at(1, 1)).unwrap();
    game.teleport(caster, at(0, 1)).unwrap();
    assert_eq!(game.actors[&ActorId(1)].location, at(4, 1));
    (game, caster, ActorId(1))
}

#[test]
fn a_ranged_creature_steps_clear_of_an_ally_in_its_line() {
    let (game, caster, _) = blocked_caster();
    let decision = game.choose_ai(caster).unwrap();
    assert_eq!(decision.tactic, Some(Tactic::LineSidestep));
    let Action::Move(direction) = decision.action else {
        panic!("expected a sidestep, got {:?}", decision.action);
    };
    let (landing, _) = game.actor_translation(caster, direction).unwrap();
    let mut moved = game.clone();
    moved.teleport(caster, landing).unwrap();
    let view = moved.observe(caster).unwrap();
    assert!(
        view.visible_cells
            .iter()
            .any(|cell| cell.location == moved.actors[&caster].location && !cell.wall),
        "the sidestep lands on disclosed open floor"
    );
    assert!(matches!(
        moved.choose_ai(caster).unwrap().action,
        Action::UseAbility { .. }
    ));
}

#[test]
fn a_sidestep_needs_its_new_line_disclosed() {
    let (game, caster, target) = blocked_caster();
    let (_, sight) = game.scene_snapshot(caster).unwrap();
    let view = game.observe(caster).unwrap();
    assert!(game
        .ai_line_clearing_step(caster, target, &sight, &view)
        .is_some());
    // With the first cells of the new lines undisclosed, though the blocked
    // line and the cells north and south to step to stay disclosed, no new
    // line can be proven, whatever the world holds there.
    let mut hidden = view.clone();
    hidden
        .visible_cells
        .retain(|cell| cell.location.position.y == 1 || cell.location.position.x == 0);
    assert_eq!(
        game.ai_line_clearing_step(caster, target, &sight, &hidden),
        None
    );
}

/// A creature fleeing a threat two cells north in an open room, with an ally
/// on one side. Three steps south are equally good retreats.
fn retreat(ally: (i32, i32)) -> crate::ai::AiDecision {
    let (mut game, hero, foes) = room(&[], (4, 0), &[(4, 2), ally]);
    let actor = foes[0];
    game.configure_ai(
        actor,
        AiProfile {
            flee_percent: 100,
            ..AiProfile::default()
        },
    )
    .unwrap();
    game.actors.get_mut(&actor).unwrap().behavior.engagement = Some(Engagement {
        target: hero,
        reference: ActorReferenceKind::Creature,
        location: at(4, 0),
        last_seen: 0,
    });
    let decision = game.choose_ai(actor).unwrap();
    assert_eq!(decision.ai.state, State::Flee);
    decision
}

#[test]
fn a_fleeing_creature_retreats_toward_its_allies_among_equal_steps() {
    let west = retreat((0, 5));
    assert_eq!(west.action, Action::Move(Direction::SouthWest));
    let east = retreat((8, 5));
    assert_eq!(east.action, Action::Move(Direction::SouthEast));
    // Without the ally one of the two would have been chosen anyway; the
    // other is the tactic's doing.
    assert!([west.tactic, east.tactic].contains(&Some(Tactic::AllyRetreat)));
    assert!([west.tactic, east.tactic].contains(&None));
}

#[test]
fn content_can_switch_group_tactics_off() {
    let mut species = test_creatures::species();
    species.behavior.group_tactics = false;
    let (game, hero, foes) = room_with(species, &alcove_walls(), (1, 3), &[(3, 3), (4, 3)]);
    assert_eq!(plan(&game, foes[1], hero), None);
    let decision = game.choose_ai(foes[1]).unwrap();
    assert_eq!(decision.tactic, None);
    assert_eq!(decision.action, Action::Wait, "ordinary pursuit queues");
    assert!(decision.blocked);

    let (game, caster, target) = blocked_caster_with(false);
    assert!(!game.uses_group_tactics(caster));
    let (_, sight) = game.scene_snapshot(caster).unwrap();
    let view = game.observe(caster).unwrap();
    assert_eq!(
        game.ai_line_clearing_step(caster, target, &sight, &view),
        None
    );
}

#[test]
fn a_sleeping_ally_claims_no_side() {
    let foes = [(1, 0), (0, 1), (1, 3), (3, 2)];
    let (mut game, hero, foes) = room(&doorway_walls(), (0, 0), &foes);
    // The ally at (1, 3) is nearer the last free side (1, 1) than the
    // creature in the doorway, so awake it claims that side.
    assert_eq!(plan(&game, foes[3], hero), Some(SidePlan::HoldBack));
    let anchor = game.actors[&foes[2]].location;
    game.actors.get_mut(&foes[2]).unwrap().natural_rest =
        Some(crate::natural_rest::LairRest::new(anchor, 1, 42));
    assert!(game.naturally_asleep(foes[2]));
    assert_eq!(plan(&game, foes[3], hero), Some(SidePlan::Take(at(1, 1))));
}
