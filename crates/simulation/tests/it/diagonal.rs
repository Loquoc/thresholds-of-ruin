use std::num::NonZeroU64;
use tor_simulation::{Action, Game, GameError};
use tor_world::{Direction, Extent, Location, Position, Region, RegionId, World};

fn cell(x: i32, y: i32) -> Location {
    Location {
        region: RegionId(1),
        position: Position { x, y, z: 0 },
    }
}
fn game(cost: u64) -> (Game, tor_simulation::ActorId) {
    let world = World::new(
        vec![Region {
            id: RegionId(1),
            name: "room".into(),
            bounds: Extent::new(5, 5, 1).unwrap(),
        }],
        vec![],
    )
    .unwrap();
    let mut game = Game::new(world, 42, super::creature_fixture::content());
    let actor = game
        .spawn_actor(cell(2, 2), NonZeroU64::new(cost).unwrap())
        .unwrap();
    (game, actor)
}

#[test]
fn diagonal_cost_and_one_clear_side() {
    for (cost, expected) in [(1, 2), (2, 3), (75, 107), (100, 142)] {
        let (mut game, actor) = game(cost);
        game.set_wall(cell(2, 1), true).unwrap();
        game.act(actor, Action::Move(Direction::NorthEast)).unwrap();
        assert_eq!(game.tick(), expected);
        assert_eq!(game.observe(actor).unwrap().location, cell(3, 1));
    }
}

#[test]
fn diagonal_steps_past_a_non_hostile_when_the_other_side_is_a_wall() {
    let (mut game, actor) = game(100);
    let neighbor = game
        .spawn_actor(cell(1, 2), NonZeroU64::new(200).unwrap())
        .unwrap();
    assert!(!game.hostile(actor, neighbor));
    game.set_wall(cell(2, 1), true).unwrap();

    game.act(actor, Action::Move(Direction::NorthWest)).unwrap();

    game.act(neighbor, Action::Wait).unwrap();
    assert_eq!(game.tick(), 142);
    assert_eq!(game.observe(actor).unwrap().location, cell(1, 1));
    assert_eq!(game.observe(neighbor).unwrap().location, cell(1, 2));
}

#[test]
fn a_squeeze_cannot_enter_an_occupied_destination() {
    let (mut game, actor) = game(100);
    for at in [cell(1, 2), cell(1, 1)] {
        game.spawn_actor(at, NonZeroU64::new(100).unwrap()).unwrap();
    }
    game.set_wall(cell(2, 1), true).unwrap();
    let before = game.clone();
    assert!(game.act(actor, Action::Move(Direction::NorthWest)).is_err());
    assert_eq!(game, before);
}

fn hostile_squeeze(seed: u64) -> (Game, tor_simulation::ActorId, tor_simulation::ActorId) {
    use std::collections::{BTreeMap, BTreeSet};
    use tor_simulation::{
        attributes::{ManaBinding, Skill},
        creatures::{Content, CreatureBuild, CreatureSize, DisplacementProfile, ScenarioCatalog},
        progression::{HdLedger, HdSource},
        CreatureIdentity,
    };

    let mut mover = super::creature_fixture::species();
    mover.id = tor_simulation::content_ids::SpeciesId::new("squeeze_mover").unwrap();
    let mut yeti = mover.clone();
    yeti.id = tor_simulation::content_ids::SpeciesId::new("squeeze_yeti").unwrap();
    yeti.displacement = Some(DisplacementProfile {
        size: CreatureSize::Large,
        anchored: false,
    });
    let content = Content::new(
        super::creature_fixture::ruleset(),
        ScenarioCatalog {
            species: BTreeMap::from([
                (mover.id.clone(), mover.clone()),
                (yeti.id.clone(), yeti.clone()),
            ]),
            templates: Default::default(),
        },
    )
    .unwrap();
    let world = World::new(
        vec![Region {
            id: RegionId(1),
            name: "room".into(),
            bounds: Extent::new(5, 5, 1).unwrap(),
        }],
        vec![],
    )
    .unwrap();
    let mut game = Game::new(world, seed, content.clone());
    let player = game
        .spawn_actor(cell(2, 2), NonZeroU64::new(100).unwrap())
        .unwrap();
    let blocker = game
        .spawn_actor(cell(1, 2), NonZeroU64::new(200).unwrap())
        .unwrap();
    for (id, species, faction) in [(player, mover, "delver"), (blocker, yeti, "yeti")] {
        let build = CreatureBuild::new(
            content.clone(),
            species.id,
            HdLedger::seeded(vec![HdSource::Racial], 42).unwrap(),
            ManaBinding::Intellect,
            [Skill::Deception, Skill::Persuasion],
        )
        .unwrap();
        game.configure_creature(
            id,
            CreatureIdentity {
                corpse_identity: "item.corpse.test.figure".parse().unwrap(),
                name: faction.into(),
                faction: faction.into(),
            },
            build,
        )
        .unwrap();
    }
    game.configure_run(
        player,
        BTreeSet::from([player]),
        BTreeMap::from([("delver".into(), BTreeSet::from(["yeti".into()]))]),
    )
    .unwrap();
    game.set_wall(cell(2, 1), true).unwrap();
    assert!(game.hostile(player, blocker));
    (game, player, blocker)
}

#[test]
fn hostile_squeeze_spends_one_move_on_success_or_failure_and_prefers_the_open_side() {
    let mut success = false;
    let mut failure = false;
    for seed in 1..=32 {
        let (mut game, player, blocker) = hostile_squeeze(seed);
        let mut clear = game.clone();
        clear
            .act(player, Action::Move(Direction::SouthWest))
            .unwrap();
        assert_eq!(clear.observe(player).unwrap().location, cell(1, 3));
        clear.act(blocker, Action::Wait).unwrap();

        game.act(player, Action::Move(Direction::NorthWest))
            .unwrap();
        match game.observe(player).unwrap().location {
            at if at == cell(1, 1) => success = true,
            at if at == cell(2, 2) => failure = true,
            unexpected => panic!("unexpected squeeze position: {unexpected:?}"),
        }
        game.act(blocker, Action::Wait).unwrap();
        assert_eq!(game.tick(), clear.tick());
        assert!(game.tick() > 0);
        assert_eq!(game.observe(blocker).unwrap().location, cell(1, 2));
    }
    assert!(
        success && failure,
        "the fixed seed cohort exercises both outcomes"
    );
}

#[test]
fn blocked_corners_and_overflow_are_atomic() {
    let (mut game, actor) = game(100);
    game.set_wall(cell(2, 1), true).unwrap();
    game.set_wall(cell(3, 2), true).unwrap();
    let before = game.clone();
    assert_eq!(
        game.act(actor, Action::Move(Direction::NorthEast)),
        Err(GameError::Blocked)
    );
    assert_eq!(game, before);
    let (mut game, actor) = self::game(u64::MAX);
    let before = game.clone();
    assert_eq!(
        game.act(actor, Action::Move(Direction::NorthEast)),
        Err(GameError::Schedule(
            tor_simulation::ScheduleError::TimeExhausted
        ))
    );
    assert_eq!(game, before);
}

#[test]
fn diagonal_door_reach_uses_normal_cost_and_corner_clearance() {
    let (mut game, actor) = game(100);
    let door = game
        .place_door(cell(3, 1), false, game.door_clearance(cell(3, 1)))
        .unwrap();
    game.set_wall(cell(2, 1), true).unwrap();
    game.act(actor, Action::SetDoor { door, open: true })
        .unwrap();
    assert_eq!(game.tick(), 100);
    game.act(actor, Action::SetDoor { door, open: false })
        .unwrap();
    game.set_wall(cell(3, 2), true).unwrap();
    assert_eq!(
        game.act(actor, Action::SetDoor { door, open: true }),
        Err(GameError::DoorUnavailable)
    );
}

#[test]
fn travel_uses_diagonals() {
    let (mut game, actor) = game(100);
    game.refresh_navigation();
    let route = game.travel_route(actor, cell(4, 0)).unwrap();
    assert_eq!(route.len(), 2);
    assert!(route.iter().all(|s| s.direction == Direction::NorthEast));
}

#[test]
fn closed_doors_and_walls_block_diagonal_sides_but_items_do_not() {
    let (mut game, actor) = game(100);
    game.set_wall(cell(2, 1), true).unwrap();
    game.place_door(cell(3, 2), false, game.door_clearance(cell(3, 2)))
        .unwrap();
    let before = game.clone();
    assert_eq!(
        game.act(actor, Action::Move(Direction::NorthEast)),
        Err(GameError::Blocked)
    );
    assert_eq!(game, before);
    let (mut game, actor) = self::game(100);
    game.set_wall(cell(2, 1), true).unwrap();
    game.place_item(
        cell(3, 2),
        "item.test.token".parse().unwrap(),
        "token".into(),
    )
    .unwrap();
    game.act(actor, Action::Move(Direction::NorthEast)).unwrap();
}

#[test]
fn weighted_travel_prefers_cardinal_route_over_equal_step_zigzag() {
    let (mut game, actor) = game(100);
    game.refresh_navigation();
    let route = game.travel_route(actor, cell(4, 2)).unwrap();
    assert_eq!(route.len(), 2);
    assert!(route.iter().all(|s| s.direction == Direction::East));
    // Hidden/current changes must not rewrite remembered plans before disclosure.
    game.set_wall(cell(3, 2), true).unwrap();
    assert_eq!(game.travel_route(actor, cell(4, 2)).unwrap(), route);
    assert_eq!(
        game.act(actor, Action::Move(route[0].direction)),
        Err(GameError::Blocked)
    );
    game.refresh_navigation();
    let route = game.travel_route(actor, cell(4, 2)).unwrap();
    assert_eq!(route.len(), 2);
    assert!(route.iter().all(|s| s.direction.components().is_some()));
}

#[test]
fn minimum_ticks_can_require_more_steps() {
    let mut world = World::new(
        vec![Region {
            id: RegionId(1),
            name: "weighted routes".into(),
            bounds: Extent::new(7, 7, 1).unwrap(),
        }],
        vec![],
    )
    .unwrap();
    let walls = [
        (6, 0),
        (3, 1),
        (1, 4),
        (2, 3),
        (4, 5),
        (5, 6),
        (2, 2),
        (6, 6),
    ];
    for (x, y) in walls {
        world.set_wall(cell(x, y), true).unwrap();
    }
    let mut game = Game::new(world, 42, super::creature_fixture::content());
    let actor = game
        .spawn_actor(cell(0, 3), NonZeroU64::new(100).unwrap())
        .unwrap();
    // Explicitly disclose the map; the planner must not read undiscovered edges.
    for x in 0..7 {
        for y in 0..7 {
            if !walls.contains(&(x, y)) {
                game.teleport(actor, cell(x, y)).unwrap();
                game.refresh_navigation();
            }
        }
    }
    game.teleport(actor, cell(0, 3)).unwrap();
    let route = game.travel_route(actor, cell(6, 3)).unwrap();
    assert_eq!(route.len(), 7);
    for step in route {
        game.act(actor, Action::Move(step.direction)).unwrap();
    }
    // Six diagonal steps cost 852; seven mixed steps cost only 826.
    assert_eq!(game.tick(), 826);
}

#[test]
fn door_approaches_do_not_disclose_hidden_corner_clearance() {
    let world = World::new(
        vec![Region {
            id: RegionId(1),
            name: "sight edge".into(),
            bounds: Extent::new(10, 10, 1).unwrap(),
        }],
        vec![],
    )
    .unwrap();
    let mut game = Game::new(world, 42, super::creature_fixture::content());
    let actor = game
        .spawn_actor(cell(0, 0), NonZeroU64::new(100).unwrap())
        .unwrap();
    game.place_door(cell(4, 4), false, game.door_clearance(cell(4, 4)))
        .unwrap();
    game.set_wall(cell(4, 3), true).unwrap();
    let before = game.observe(actor).unwrap();
    assert!(before
        .visible_cells
        .iter()
        .any(|c| c.location == cell(5, 3)));
    let door = before
        .visible_cells
        .iter()
        .find(|c| c.location == cell(4, 4))
        .unwrap();
    assert!(!door.door_approaches.contains(&cell(5, 3)));
    assert!(!before
        .visible_cells
        .iter()
        .any(|c| c.location == cell(5, 4)));
    game.set_wall(cell(5, 4), true).unwrap();
    assert_eq!(game.observe(actor).unwrap(), before);
}
