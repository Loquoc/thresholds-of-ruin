//! A creature cannot rest on another: gravity carries it to the nearest ground.
use crate::{Action, ActorId, BodySpec, CreatureIdentity, Game, GameError};
use std::{collections::BTreeMap, num::NonZeroU64};
use tor_world::{Direction, Extent, Location, Position, Region, RegionId, Trap, TrapKind, World};

const TALL: [[i32; 3]; 2] = [[0, 0, 0], [0, 0, 1]];

fn at(region: u64, x: i32, y: i32, z: i32) -> Location {
    Location {
        region: RegionId(region),
        position: Position { x, y, z },
    }
}

/// One gravity-bound chamber, with or without the rule.
fn chamber(slides: bool, size: (i32, i32, i32)) -> Game {
    let mut document = crate::test_creatures::ruleset().document().clone();
    document.constants.creatures_slide_off_creatures = slides;
    document.conditions.push(
        serde_json::from_value(serde_json::json!({
            "id":"hover","family":"hover","name":"Hovering","lifecycle":"timed",
            "modifiers":[{"scope":"always","op":{"kind":"locomotion","value":{"kind":"levitating","enabled":true}}}],
            "stacking":{"kind":"extend"},"source_scoped":false,"descriptors":[],"capacity":"reject",
            "timing":{"kind":"actor_active","on_expiry":{"kind":"remove"}},"restrictions":[],"preparation":"preserve"
        }))
        .unwrap(),
    );
    let species = crate::test_creatures::species();
    let content = crate::creatures::Content::new(
        crate::rules::Ruleset::validate(document).unwrap(),
        crate::creatures::ScenarioCatalog {
            species: BTreeMap::from([(species.id.clone(), species)]),
            templates: BTreeMap::new(),
        },
    )
    .unwrap();
    let mut game = Game::new(World::new(vec![], vec![]).unwrap(), 43, content);
    room(&mut game, 1, size);
    game
}

fn room(game: &mut Game, id: u64, (width, depth, height): (i32, i32, i32)) {
    game.add_chamber(Region {
        id: RegionId(id),
        name: format!("room {id}"),
        bounds: Extent::new(width, depth, height).unwrap(),
    })
    .unwrap();
    game.set_gravity(RegionId(id), [0, 0, -1]).unwrap();
}

fn creature(game: &mut Game, at: Location, cells: &[[i32; 3]]) -> ActorId {
    let actor = game.spawn_actor(at, NonZeroU64::new(100).unwrap()).unwrap();
    let content = game.content().clone();
    let species = crate::test_creatures::species().id;
    let build = crate::creatures::CreatureBuild::new(
        content,
        species,
        crate::progression::HdLedger::new(vec![crate::progression::HitDie::new(
            crate::progression::HdSource::Racial,
            42,
        )])
        .unwrap(),
        crate::attributes::ManaBinding::Intellect,
        [
            crate::attributes::Skill::Deception,
            crate::attributes::Skill::Persuasion,
        ],
    )
    .unwrap();
    game.configure_creature(
        actor,
        CreatureIdentity {
            corpse_identity: "item.corpse.test.creature".parse().unwrap(),
            name: "creature".into(),
            faction: "test".into(),
        },
        build,
    )
    .unwrap();
    game.set_body(
        actor,
        BodySpec {
            cells: cells.to_vec(),
            eye: *cells.last().unwrap(),
            mass: 80,
        },
    )
    .unwrap();
    actor
}

/// Let every creature wait until `ticks` more have passed.
fn pass(game: &mut Game, ticks: u64) {
    let until = game.tick + ticks;
    while game.tick < until {
        let id = game.next_actor().unwrap();
        game.act(id, Action::Wait).unwrap();
    }
}

/// Let the others wait until this creature may act.
fn until_turn_of(game: &mut Game, id: ActorId) {
    while game.next_actor() != Some(id) {
        let other = game.next_actor().unwrap();
        game.act(other, Action::Wait).unwrap();
    }
}

fn place_of(game: &Game, id: ActorId) -> Location {
    game.actors[&id].location
}

/// Whether two places are one level step apart, in any of four directions.
fn beside(a: Location, b: Location) -> bool {
    let (p, q) = (a.position, b.position);
    a.region == b.region && p.z == q.z && (p.x - q.x).abs() + (p.y - q.y).abs() == 1
}

/// Drop a two-cell creature through a trapdoor onto another creature.
fn drop_onto(slides: bool, below: &[[i32; 3]]) -> (Game, ActorId, ActorId) {
    let mut game = chamber(slides, (6, 4, 2));
    room(&mut game, 2, (6, 4, 2));
    let landing = at(2, 3, 1, 1);
    game.register_named_anchors(
        landing.region,
        BTreeMap::from([("landing".into(), landing.position)]),
    )
    .unwrap();
    let trap = Trap {
        id: 1,
        dc: 99,
        avoidance_dc: None,
        kind: TrapKind::TrapDoor {
            destination: tor_world::NamedAnchor {
                region: landing.region,
                name: "landing".into(),
            },
            open: false,
        },
    };
    game.place_trap(at(1, 2, 1, 0), trap).unwrap();
    let faller = creature(&mut game, at(1, 0, 1, 0), &TALL);
    let lower = creature(&mut game, at(2, 3, 1, 0), below);
    game.teleport(faller, at(1, 2, 1, 0)).unwrap();
    pass(&mut game, 400);
    (game, faller, lower)
}

#[test]
fn a_fall_onto_a_low_creature_ends_on_the_floor_beside_it() {
    // Only the creature that slides perceives it, once.
    let slid = |game: &mut Game| -> Vec<ActorId> {
        game.take_script_report()
            .perceived
            .into_iter()
            .filter(|fact| fact.perceived == crate::perceived::Perceived::SlidOffCreature)
            .map(|fact| fact.actor)
            .collect()
    };
    let (mut game, faller, lower) = drop_onto(true, &[[0, 0, 0]]);
    assert_eq!(slid(&mut game), [faller]);
    assert_eq!(
        place_of(&game, lower),
        at(2, 3, 1, 0),
        "the lower one stays"
    );
    let landed = place_of(&game, faller);
    assert!(beside(landed, at(2, 3, 1, 0)), "{landed:?}");
    // Every square beside the lower creature has open floor past it to the east or west.
    let sideways = if landed.position.x > 3 {
        Direction::East
    } else {
        Direction::West
    };
    until_turn_of(&mut game, faller);
    game.act(faller, Action::Move(sideways)).unwrap();
    assert_ne!(place_of(&game, faller), landed);
    let mut shared = crate::checkpoint::SharedState::default();
    let saved = game.checkpoint(&mut shared);
    let restored = Game::restore_checkpoint(saved, &shared, game.content().clone()).unwrap();
    assert_eq!(restored, game);

    let (mut old, faller, _) = drop_onto(false, &[[0, 0, 0]]);
    assert!(slid(&mut old).is_empty());
    assert_eq!(place_of(&old, faller), at(2, 3, 1, 1), "held in the shaft");
    until_turn_of(&mut old, faller);
    let refusal = old.act(faller, Action::Move(Direction::East)).unwrap_err();
    assert_ne!(refusal, GameError::HeldUpByCreature);
}

#[test]
fn a_tall_creature_under_a_trapdoor_does_not_hold_the_faller_upstairs() {
    let (game, faller, lower) = drop_onto(true, &TALL);
    assert_eq!(place_of(&game, lower), at(2, 3, 1, 0));
    assert!(beside(place_of(&game, faller), at(2, 3, 1, 0)));

    let (old, faller, _) = drop_onto(false, &TALL);
    assert_eq!(place_of(&old, faller), at(1, 2, 1, 0));
}

#[test]
fn lost_levitation_over_a_creature_slides_to_the_floor() {
    let mut game = chamber(true, (5, 5, 4));
    let hovering = creature(&mut game, at(1, 0, 0, 0), &TALL);
    let lower = creature(&mut game, at(1, 2, 2, 0), &[[0, 0, 0]]);
    game.apply_effects(
        hovering,
        &[crate::rules::Effect::ApplyCondition {
            condition: crate::content_ids::ConditionId::new("hover").unwrap(),
            duration: 500,
        }],
    )
    .unwrap();
    game.teleport(hovering, at(1, 2, 2, 1)).unwrap();
    pass(&mut game, 300);
    assert_eq!(
        place_of(&game, hovering),
        at(1, 2, 2, 1),
        "nothing pulls a hovering creature down"
    );
    pass(&mut game, 400);
    assert_eq!(place_of(&game, lower), at(1, 2, 2, 0));
    assert!(beside(place_of(&game, hovering), at(1, 2, 2, 0)));
}

#[test]
fn a_step_off_a_ledge_onto_a_creature_reaches_the_ground() {
    let mut game = chamber(true, (5, 3, 4));
    for y in 0..3 {
        game.set_wall(at(1, 0, y, 0), true).unwrap();
    }
    let walker = creature(&mut game, at(1, 0, 1, 1), &TALL);
    creature(&mut game, at(1, 1, 1, 0), &[[0, 0, 0]]);
    game.act(walker, Action::Move(Direction::East)).unwrap();
    pass(&mut game, 200);
    assert!(beside(place_of(&game, walker), at(1, 1, 1, 0)));
}

#[test]
fn a_creature_partly_on_solid_ground_stays_there() {
    let mut game = chamber(true, (5, 3, 4));
    game.set_wall(at(1, 1, 1, 0), true).unwrap();
    creature(&mut game, at(1, 2, 1, 0), &[[0, 0, 0]]);
    let wide = creature(&mut game, at(1, 1, 1, 1), &[[0, 0, 0]]);
    game.set_body(
        wide,
        BodySpec {
            cells: vec![[0, 0, 0], [1, 0, 0]],
            eye: [0, 0, 0],
            mass: 200,
        },
    )
    .unwrap();
    pass(&mut game, 300);
    assert_eq!(place_of(&game, wide), at(1, 1, 1, 1));
}

#[test]
fn with_no_free_ground_a_creature_waits_on_top_and_drops_once_there_is_room() {
    let mut game = chamber(true, (2, 1, 4));
    let lower = creature(&mut game, at(1, 0, 0, 0), &[[0, 0, 0]]);
    let other = creature(&mut game, at(1, 1, 0, 0), &TALL);
    let upper = creature(&mut game, at(1, 0, 0, 1), &TALL);
    pass(&mut game, 300);
    assert_eq!(place_of(&game, upper), at(1, 0, 0, 1));
    until_turn_of(&mut game, upper);
    assert_eq!(
        game.act(upper, Action::Move(Direction::East)),
        Err(GameError::HeldUpByCreature)
    );
    room(&mut game, 2, (2, 1, 2));
    game.teleport(other, at(2, 0, 0, 0)).unwrap();
    pass(&mut game, 200);
    assert_eq!(place_of(&game, upper), at(1, 1, 0, 0));
    assert_eq!(place_of(&game, lower), at(1, 0, 0, 0));
}
