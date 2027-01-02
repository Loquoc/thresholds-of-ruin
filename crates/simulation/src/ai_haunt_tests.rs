//! Home range, patrols, packs and wariness, run through ordinary AI choices
//! in the judgment arena. The hero is walled into the room's corner at
//! (8, 0), out of every creature's sight, unless a test says otherwise.
//! Expected cells are written out from the room's geometry.

use super::tests::{arena_with_rules, kill, raised, Arena};
use crate::ai::haunt::{Haunting, PACK_RANGE, WARY_DISTANCE, WARY_FRIGHT_TICKS};
use crate::ai::State;
use crate::behavior::{Patrol, MAX_PATROL_POINTS};
use crate::combat::FactionRelations;
use crate::{test_creatures, Action, ActorId, Game};
use std::collections::{BTreeMap, BTreeSet};
use tor_world::{Direction, Location};

fn at(x: i32, y: i32) -> Location {
    raised(x, y)
}

/// The hero's corner: (8, 0) behind walls at (7, 0), (7, 1) and (8, 1).
const CORNER: [(i32, i32); 3] = [(7, 0), (7, 1), (8, 1)];

/// A room whose creatures stand at `creatures`, in order of identity, with
/// the hero out of sight. Walls besides the corner's are `walls`.
fn room(
    species: crate::creatures::Species,
    walls: &[(i32, i32)],
    creatures: &[(i32, i32)],
) -> Arena {
    let walls: Vec<_> = CORNER.iter().chain(walls).copied().collect();
    arena_with_rules(
        species,
        test_creatures::ruleset(),
        true,
        &walls,
        &[],
        &[(8, 0)],
        creatures,
    )
}

fn species_with(
    edit: impl FnOnce(&mut crate::behavior::BehaviorPolicy),
) -> crate::creatures::Species {
    let mut species = test_creatures::species();
    edit(&mut species.behavior);
    species
}

/// Play turns until `creature` has taken one; heroes wait and other
/// creatures take their own turns.
fn ai_turn(game: &mut Game, creature: ActorId) {
    for _ in 0..40 {
        let next = game.next_actor().unwrap();
        if game.combat.ai.contains_key(&next) {
            game.admit_ai_intention(next).unwrap();
            game.execute_next_intention().unwrap().outcome.unwrap();
        } else {
            game.act(next, Action::Wait).unwrap();
        }
        if next == creature {
            return;
        }
    }
    panic!("the creature never had a turn");
}

fn king_moves(a: Location, b: Location) -> u32 {
    a.position
        .x
        .abs_diff(b.position.x)
        .max(a.position.y.abs_diff(b.position.y))
}

fn set_faction(game: &mut Game, actor: ActorId, faction: &str) {
    game.actors
        .get_mut(&actor)
        .unwrap()
        .combat
        .as_mut()
        .unwrap()
        .identity
        .faction = faction.into();
}

/// What the haunt stage decides for `actor` now.
fn haunt(game: &Game, actor: ActorId) -> Haunting {
    let mut ai = game.combat.ai[&actor].clone();
    let mut behavior = game.actors[&actor].behavior.clone();
    let policy = game.actors[&actor].behavior_policy().unwrap();
    let view = game.observe(actor).unwrap();
    let mut search = game.route_search(actor).unwrap();
    game.choose_haunt(
        actor,
        &mut ai,
        &mut behavior,
        &policy,
        false,
        &view,
        Some(&mut search),
    )
}

#[test]
fn a_spawned_creature_is_at_home_where_it_was_spawned() {
    let Arena { game, foes, .. } = room(test_creatures::species(), &[], &[(2, 4)]);
    assert_eq!(game.actors[&foes[0]].behavior.haunt.home, Some(at(2, 4)));
    assert_eq!(game.actors[&foes[0]].behavior.haunt.pack, None);
    assert_eq!(game.actors[&foes[0]].behavior.haunt.patrol, None);
}

#[test]
fn idle_wandering_keeps_within_the_home_range() {
    // Range 2 about (1, 3) is columns 0 to 3; the room runs to column 8.
    let wander = |range: u32| {
        let Arena { mut game, foes, .. } = room(
            species_with(|policy| policy.home_range = range),
            &[],
            &[(1, 3)],
        );
        let creature = foes[0];
        (0..40)
            .map(|_| {
                ai_turn(&mut game, creature);
                game.actors[&creature].location.position.x
            })
            .max()
            .unwrap()
    };
    assert!(wander(2) <= 3, "it strayed to column {}", wander(2));
    // Unbounded, the same creature explores the far side of the room.
    assert!(wander(0) > 3);
}

#[test]
fn a_creature_beyond_its_range_walks_home_and_settles_there() {
    let Arena { mut game, foes, .. } =
        room(species_with(|policy| policy.home_range = 1), &[], &[(1, 3)]);
    let creature = foes[0];
    // As after a chase: it stands six columns from home.
    game.teleport(creature, at(7, 3)).unwrap();
    assert_eq!(
        game.choose_ai(creature).unwrap().action,
        Action::Move(Direction::West)
    );
    for _ in 0..5 {
        ai_turn(&mut game, creature);
    }
    assert!(king_moves(game.actors[&creature].location, at(1, 3)) <= 1);
    for _ in 0..20 {
        ai_turn(&mut game, creature);
        assert!(king_moves(game.actors[&creature].location, at(1, 3)) <= 1);
    }
}

#[test]
fn without_a_home_range_a_distant_creature_does_not_walk_home() {
    let Arena { mut game, foes, .. } =
        room(species_with(|policy| policy.home_range = 0), &[], &[(1, 3)]);
    let creature = foes[0];
    game.teleport(creature, at(7, 3)).unwrap();
    assert!(matches!(haunt(&game, creature), Haunting::Wander(None)));
}

#[test]
fn a_patrol_loops_and_pauses_at_each_point() {
    // A corridor along row 3: walls above and below.
    let walls: Vec<_> = (0..9).flat_map(|x| [(x, 2), (x, 4)]).collect();
    let Arena { mut game, foes, .. } = room(test_creatures::species(), &walls, &[(1, 3)]);
    let creature = foes[0];
    game.configure_haunt(creature, None, None, vec![at(1, 3), at(4, 3)])
        .unwrap();
    let columns: Vec<_> = (0..9)
        .map(|_| {
            ai_turn(&mut game, creature);
            game.actors[&creature].location.position.x
        })
        .collect();
    // A pause at the first point, three steps, a pause, three steps back.
    assert_eq!(columns, [1, 2, 3, 4, 4, 3, 2, 1, 1]);
}

#[test]
fn an_interrupted_patrol_resumes_at_its_nearest_point() {
    let walls: Vec<_> = (0..9).flat_map(|x| [(x, 2), (x, 4)]).collect();
    let Arena { mut game, foes, .. } = room(test_creatures::species(), &walls, &[(1, 3)]);
    let creature = foes[0];
    game.configure_haunt(creature, None, None, vec![at(0, 3), at(3, 3), at(6, 3)])
        .unwrap();
    // Walking to the first point, it is called away to column 5.
    let patrol = |game: &Game| {
        game.actors[&creature]
            .behavior
            .haunt
            .patrol
            .clone()
            .unwrap()
    };
    game.teleport(creature, at(5, 3)).unwrap();
    // Still walking: it carries on to the point it was making for.
    let mut walking = patrol(&game);
    walking.walking = true;
    game.actors
        .get_mut(&creature)
        .unwrap()
        .behavior
        .haunt
        .patrol = Some(walking);
    let decision = game.choose_ai(creature).unwrap();
    assert_eq!(decision.action, Action::Move(Direction::West));
    assert_eq!(decision.behavior.haunt.patrol.unwrap().next, 0);
    // Interrupted: it resumes at its nearest point, (6, 3).
    let mut interrupted = patrol(&game);
    interrupted.walking = false;
    game.actors
        .get_mut(&creature)
        .unwrap()
        .behavior
        .haunt
        .patrol = Some(interrupted);
    let decision = game.choose_ai(creature).unwrap();
    assert_eq!(decision.action, Action::Move(Direction::East));
    let resumed = decision.behavior.haunt.patrol.unwrap();
    assert_eq!((resumed.next, resumed.walking), (2, true));
}

#[test]
fn a_fight_suspends_a_patrol() {
    // The hero stands in the open at (8, 3) in sight of the corridor.
    let walls: Vec<_> = (0..8).flat_map(|x| [(x, 2), (x, 4)]).collect();
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena_with_rules(
        test_creatures::species(),
        test_creatures::ruleset(),
        true,
        &walls,
        &[],
        &[(8, 3)],
        &[(1, 3)],
    );
    let creature = foes[0];
    game.configure_haunt(creature, None, None, vec![at(1, 3), at(0, 3)])
        .unwrap();
    let decision = game.choose_ai(creature).unwrap();
    assert_eq!(
        decision.behavior.engagement.map(|e| e.target),
        Some(heroes[0])
    );
    assert_eq!(decision.action, Action::Move(Direction::East));
    assert!(!decision.behavior.haunt.patrol.unwrap().walking);
}

#[test]
fn a_pack_member_follows_its_leader_and_the_pack_reforms_when_it_dies() {
    let Arena { mut game, foes, .. } =
        room(test_creatures::species(), &[], &[(1, 3), (6, 3), (6, 6)]);
    let [leader, second, third] = [foes[0], foes[1], foes[2]];
    for foe in &foes {
        game.configure_haunt(*foe, None, Some(7), vec![]).unwrap();
    }
    // The leader has no lower-numbered pack-mate: it keeps about its home.
    assert!(matches!(
        haunt(&game, leader),
        Haunting::Wander(Some(area)) if area.anchor == at(1, 3) && area.range == 12
    ));
    // Five columns from its leader, the second walks toward it.
    assert_eq!(
        game.choose_ai(second).unwrap().action,
        Action::Move(Direction::West)
    );
    // The third follows the lowest-numbered member it sees, the leader.
    let Haunting::Act(Action::Move(direction)) = haunt(&game, third) else {
        panic!("the third should walk toward the leader");
    };
    assert!(matches!(direction, Direction::West | Direction::NorthWest));
    // Within range of its leader it wanders about the leader.
    game.teleport(second, at(4, 3)).unwrap();
    assert!(matches!(
        haunt(&game, second),
        Haunting::Wander(Some(area)) if area.anchor == at(1, 3) && area.range == PACK_RANGE
    ));
    // With the leader dead the second leads, and the third follows it.
    kill(&mut game, leader);
    assert!(matches!(
        haunt(&game, second),
        Haunting::Wander(Some(area)) if area.anchor == at(6, 3) && area.range == 12
    ));
    // Three steps from it, the third wanders about the new leader.
    assert!(matches!(
        haunt(&game, third),
        Haunting::Wander(Some(area)) if area.anchor == at(4, 3) && area.range == PACK_RANGE
    ));
}

#[test]
fn only_a_visible_lower_numbered_ally_of_the_same_pack_leads() {
    // A wall across column 4 hides the left of the room from the right.
    let wall: Vec<_> = (0..7).map(|y| (4, y)).collect();
    let Arena { mut game, foes, .. } =
        room(test_creatures::species(), &wall, &[(1, 3), (2, 3), (7, 3)]);
    let [first, other_pack, hidden] = [foes[0], foes[1], foes[2]];
    game.configure_haunt(first, None, Some(1), vec![]).unwrap();
    game.configure_haunt(other_pack, None, Some(2), vec![])
        .unwrap();
    game.configure_haunt(hidden, None, Some(1), vec![]).unwrap();
    // Another pack's member is no leader; nor is an unseen pack-mate.
    assert!(matches!(
        haunt(&game, other_pack),
        Haunting::Wander(Some(area)) if area.anchor == at(2, 3) && area.range == 12
    ));
    assert!(matches!(
        haunt(&game, hidden),
        Haunting::Wander(Some(area)) if area.anchor == at(7, 3) && area.range == 12
    ));
    // A pack-mate of another faction is no ally, so no leader.
    game.configure_haunt(other_pack, None, Some(1), vec![])
        .unwrap();
    set_faction(&mut game, first, "rival");
    assert!(matches!(
        haunt(&game, other_pack),
        Haunting::Wander(Some(area)) if area.anchor == at(2, 3) && area.range == 12
    ));
}

#[test]
fn a_species_without_packs_ignores_its_pack() {
    let Arena { mut game, foes, .. } = room(
        species_with(|policy| policy.pack = false),
        &[],
        &[(1, 3), (6, 3)],
    );
    for foe in &foes {
        game.configure_haunt(*foe, None, Some(1), vec![]).unwrap();
    }
    assert!(matches!(
        haunt(&game, foes[1]),
        Haunting::Wander(Some(area)) if area.anchor == at(6, 3) && area.range == 12
    ));
}

fn wary_of_predators(game: &mut Game) {
    game.configure_faction_relations(FactionRelations {
        allies: BTreeMap::new(),
        wary: BTreeMap::from([("prey".into(), BTreeSet::from(["predator".into()]))]),
    })
    .unwrap();
}

#[test]
fn prey_flees_from_a_predator_it_sees_near() {
    let Arena { mut game, foes, .. } = room(test_creatures::species(), &[], &[(3, 3), (6, 3)]);
    let [prey, predator] = [foes[0], foes[1]];
    set_faction(&mut game, prey, "prey");
    set_faction(&mut game, predator, "predator");
    // Without a relation, neither minds the other.
    assert_ne!(game.choose_ai(prey).unwrap().ai.state, State::Flee);
    wary_of_predators(&mut game);
    let decision = game.choose_ai(prey).unwrap();
    assert_eq!(decision.ai.state, State::Flee);
    let fright = decision.behavior.fright.unwrap();
    assert_eq!(fright.from, at(6, 3));
    assert_eq!(fright.until, game.actor_clock(prey) + WARY_FRIGHT_TICKS);
    ai_turn(&mut game, prey);
    assert!(
        game.actors[&prey].location.position.x < 3,
        "it stepped away"
    );
    // Wariness runs one way: the predator is not frightened.
    assert_ne!(game.choose_ai(predator).unwrap().ai.state, State::Flee);
}

#[test]
fn prey_ignores_a_predator_beyond_the_wary_distance() {
    let Arena { mut game, foes, .. } = room(test_creatures::species(), &[], &[(1, 3), (6, 3)]);
    let [prey, predator] = [foes[0], foes[1]];
    set_faction(&mut game, prey, "prey");
    set_faction(&mut game, predator, "predator");
    wary_of_predators(&mut game);
    assert!(king_moves(at(1, 3), at(6, 3)) > WARY_DISTANCE);
    let decision = game.choose_ai(prey).unwrap();
    assert_ne!(decision.ai.state, State::Flee);
    assert_eq!(decision.behavior.fright, None);
    // A dead predator frightens no one.
    game.teleport(predator, at(4, 3)).unwrap();
    assert_eq!(game.choose_ai(prey).unwrap().ai.state, State::Flee);
    kill(&mut game, predator);
    assert_ne!(game.choose_ai(prey).unwrap().ai.state, State::Flee);
}

#[test]
fn declared_allies_are_allied_and_others_are_not() {
    let Arena { mut game, foes, .. } = room(test_creatures::species(), &[], &[(1, 3), (3, 3)]);
    let [wolf, raven] = [foes[0], foes[1]];
    set_faction(&mut game, wolf, "wolves");
    set_faction(&mut game, raven, "ravens");
    assert!(!game.allied(wolf, raven));
    game.configure_faction_relations(FactionRelations {
        allies: BTreeMap::from([("wolves".into(), BTreeSet::from(["ravens".into()]))]),
        wary: BTreeMap::new(),
    })
    .unwrap();
    assert!(game.allied(wolf, raven));
    // Alliance is declared one way.
    assert!(!game.allied(raven, wolf));
}

#[test]
fn authored_haunts_need_an_ai_creature_and_known_cells() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = room(test_creatures::species(), &[], &[(1, 3)]);
    let unknown = Location {
        region: tor_world::RegionId(99),
        position: tor_world::Position { x: 0, y: 0, z: 0 },
    };
    let creature = foes[0];
    assert!(game
        .configure_haunt(heroes[0], None, Some(1), vec![])
        .is_err());
    assert!(game
        .configure_haunt(creature, Some(unknown), None, vec![])
        .is_err());
    assert!(game
        .configure_haunt(creature, None, None, vec![at(1, 3), unknown])
        .is_err());
    assert!(game
        .configure_haunt(creature, None, None, vec![at(1, 3); MAX_PATROL_POINTS + 1])
        .is_err());
    assert_eq!(game.actors[&creature].behavior.haunt.home, Some(at(1, 3)));
    game.configure_haunt(
        creature,
        Some(at(2, 2)),
        Some(3),
        vec![at(1, 3); MAX_PATROL_POINTS],
    )
    .unwrap();
    let haunt = &game.actors[&creature].behavior.haunt;
    assert_eq!(haunt.home, Some(at(2, 2)));
    assert_eq!(haunt.pack, Some(3));
    assert_eq!(
        haunt.patrol.as_ref().unwrap().points.len(),
        MAX_PATROL_POINTS
    );
}

#[test]
fn a_saved_haunt_must_name_known_cells_and_a_patrol_point_in_range() {
    let Arena { game, foes, .. } = room(test_creatures::species(), &[], &[(1, 3)]);
    let creature = foes[0];
    let unknown = Location {
        region: tor_world::RegionId(99),
        position: tor_world::Position { x: 0, y: 0, z: 0 },
    };
    let with = |edit: &dyn Fn(&mut crate::behavior::Haunt)| {
        let mut actor = game.actors[&creature].clone();
        edit(&mut actor.behavior.haunt);
        game.behavior_valid(creature, &actor)
    };
    let patrol = |points: Vec<Location>, next| {
        let mut patrol = Patrol::new(points.clone()).unwrap_or(Patrol {
            points,
            next: 0,
            walking: false,
        });
        patrol.next = next;
        patrol
    };
    assert!(with(
        &|haunt| haunt.patrol = Some(patrol(vec![at(1, 3), at(4, 3)], 1))
    ));
    assert!(!with(&|haunt| haunt.home = Some(unknown)));
    assert!(!with(
        &|haunt| haunt.patrol = Some(patrol(vec![at(1, 3), unknown], 0))
    ));
    assert!(!with(
        &|haunt| haunt.patrol = Some(patrol(vec![at(1, 3)], 1))
    ));
    assert!(!with(&|haunt| haunt.patrol = Some(patrol(vec![], 0))));
    assert!(!with(
        &|haunt| haunt.patrol = Some(patrol(vec![at(1, 3); MAX_PATROL_POINTS + 1], 0))
    ));
}

#[test]
fn a_haunt_is_saved_by_name_and_its_bounds_are_read_back() {
    let mut behavior = crate::behavior::Behavior::new(7, ActorId(2));
    behavior.haunt.home = Some(at(1, 3));
    behavior.haunt.pack = Some(4);
    behavior.haunt.patrol = Some(Patrol {
        points: vec![at(1, 3), at(4, 3)],
        next: 1,
        walking: true,
    });
    let json = serde_json::to_value(&behavior).unwrap();
    assert_eq!(
        serde_json::from_value::<crate::behavior::Behavior>(json.clone()).unwrap(),
        behavior
    );
    let read = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut value = json.clone();
        edit(&mut value);
        serde_json::from_value::<crate::behavior::Behavior>(value)
    };
    assert!(read(&|value| value["haunt"]["extra"] = 1.into()).is_err());
    assert!(read(&|value| value["haunt"]["patrol"]["next"] = 2.into()).is_err());
    assert!(read(&|value| value["haunt"]["patrol"]["points"] = serde_json::json!([])).is_err());
    let point = json["haunt"]["patrol"]["points"][0].clone();
    assert!(read(&|value| {
        value["haunt"]["patrol"]["points"] =
            serde_json::Value::Array(vec![point.clone(); MAX_PATROL_POINTS + 1])
    })
    .is_err());
    // An empty haunt is left out, so a creature without one saves as before.
    let plain = crate::behavior::Behavior::new(7, ActorId(2));
    assert!(serde_json::to_value(&plain).unwrap().get("haunt").is_none());
}

#[test]
fn a_haunt_is_restored_and_the_game_plays_on_identically() {
    let Arena { mut game, foes, .. } = room(test_creatures::species(), &[], &[(1, 3), (5, 5)]);
    let [walker, follower] = [foes[0], foes[1]];
    game.configure_haunt(walker, Some(at(2, 3)), Some(1), vec![at(1, 3), at(5, 2)])
        .unwrap();
    game.configure_haunt(follower, None, Some(1), vec![])
        .unwrap();
    for _ in 0..3 {
        ai_turn(&mut game, walker);
    }
    let mut restored = super::script_tests::restore(&game);
    for actor in [walker, follower] {
        assert_eq!(
            restored.actors[&actor].behavior.haunt,
            game.actors[&actor].behavior.haunt
        );
    }
    for _ in 0..6 {
        for actor in [walker, follower] {
            ai_turn(&mut game, actor);
            ai_turn(&mut restored, actor);
            assert_eq!(
                restored.actors[&actor].location,
                game.actors[&actor].location
            );
            assert_eq!(
                restored.actors[&actor].behavior,
                game.actors[&actor].behavior
            );
        }
    }
}

/// Two heroes at (1, 2) and (1, 4) and a pack of two at (5, 3) and (6, 3),
/// so the odds are even.
fn pack_at_even_odds(species: crate::creatures::Species) -> Arena {
    let mut arena = arena_with_rules(
        species,
        test_creatures::ruleset(),
        true,
        &[],
        &[],
        &[(1, 2), (1, 4)],
        &[(5, 3), (6, 3)],
    );
    for foe in arena.foes.clone() {
        arena
            .game
            .configure_haunt(foe, None, Some(1), vec![])
            .unwrap();
    }
    arena
}

fn threshold(game: &Game, foe: ActorId) -> u32 {
    let view = game.observe(foe).unwrap();
    let policy = game.actors[&foe].behavior_policy().unwrap();
    let (_, max) = game.health(foe).unwrap();
    game.flee_threshold(foe, &policy, &game.actors[&foe].behavior, &view, max, 25)
}

#[test]
fn standing_near_its_pack_leader_steadies_a_creature() {
    let Arena { game, foes, .. } = pack_at_even_odds(test_creatures::species());
    // Even odds leave 25; its leader beside it takes 10 * 50 / 100 = 5.
    assert_eq!(threshold(&game, foes[1]), 20);
    // The leader has no leader of its own.
    assert_eq!(threshold(&game, foes[0]), 25);
    let Arena { game, foes, .. } = pack_at_even_odds(species_with(|policy| policy.pack = false));
    assert_eq!(threshold(&game, foes[1]), 25);
}

#[test]
fn seeing_its_pack_leader_die_frightens_a_creature_more() {
    let Arena { mut game, foes, .. } = pack_at_even_odds(test_creatures::species());
    kill(&mut game, foes[0]);
    let clock = game.actor_clock(foes[1]);
    assert_eq!(
        game.actors[&foes[1]].behavior.fear_at(clock),
        crate::behavior::WITNESSED_DEATH_FEAR + crate::behavior::LEADER_DEATH_FEAR
    );
    // A follower's death is an ordinary death to its leader.
    let Arena { mut game, foes, .. } = pack_at_even_odds(test_creatures::species());
    kill(&mut game, foes[1]);
    let clock = game.actor_clock(foes[0]);
    assert_eq!(
        game.actors[&foes[0]].behavior.fear_at(clock),
        crate::behavior::WITNESSED_DEATH_FEAR
    );
}

/// Send `creature` into flight as its own decision would, and report the fear
/// `witness` then feels.
fn fear_at_flight_of(game: &mut Game, creature: ActorId, witness: ActorId) -> u32 {
    let mut ai = game.combat.ai[&creature].clone();
    ai.state = State::Flee;
    let behavior = game.actors[&creature].behavior.clone();
    game.install_ai_decision(creature, ai, behavior).unwrap();
    game.actors[&witness]
        .behavior
        .fear_at(game.actor_clock(witness))
}

#[test]
fn seeing_its_pack_leader_take_flight_frightens_a_follower_once() {
    let Arena { mut game, foes, .. } = pack_at_even_odds(test_creatures::species());
    let (leader, follower) = (foes[0], foes[1]);
    assert_eq!(fear_at_flight_of(&mut game, leader, follower), 20);
    // Still fleeing: the flight that goes on frightens no further.
    assert_eq!(fear_at_flight_of(&mut game, leader, follower), 20);
    // Even odds leave 25; fear 20 adds 10 and the leader near takes 5.
    assert_eq!(threshold(&game, follower), 30);
    // A follower's flight says nothing to its leader.
    let Arena { mut game, foes, .. } = pack_at_even_odds(test_creatures::species());
    assert_eq!(fear_at_flight_of(&mut game, foes[1], foes[0]), 0);
}

#[test]
fn flight_frightens_only_a_seeing_pack_member_that_can_fear() {
    for species in [
        species_with(|policy| policy.pack = false),
        species_with(|policy| policy.bravery = 100),
    ] {
        let Arena { mut game, foes, .. } = pack_at_even_odds(species);
        assert_eq!(fear_at_flight_of(&mut game, foes[0], foes[1]), 0);
    }
    // Another pack.
    let Arena { mut game, foes, .. } = pack_at_even_odds(test_creatures::species());
    game.configure_haunt(foes[1], None, Some(2), vec![])
        .unwrap();
    assert_eq!(fear_at_flight_of(&mut game, foes[0], foes[1]), 0);
    // A wall between them.
    let walls: Vec<_> = (0..7).map(|y| (4, y)).collect();
    let Arena { mut game, foes, .. } = room(test_creatures::species(), &walls, &[(2, 3), (6, 3)]);
    for foe in &foes {
        game.configure_haunt(*foe, None, Some(1), vec![]).unwrap();
    }
    assert!(!game
        .observe(foes[1])
        .unwrap()
        .visible_actors
        .iter()
        .any(|row| row.id == foes[0]));
    assert_eq!(fear_at_flight_of(&mut game, foes[0], foes[1]), 0);
}

#[test]
fn beyond_a_portal_the_home_range_is_measured_by_the_route() {
    // Two rooms joined by a portal; the creature starts in the first.
    let measure = |range: u32| {
        let species = species_with(|policy| policy.home_range = range);
        let mut game = crate::ai::tests::configured_game(
            test_creatures::species(),
            species,
            test_creatures::ruleset(),
        );
        let creature = ActorId(2);
        let home = game.actors[&creature].location;
        game.teleport(creature, crate::ai::tests::at(2, 2, 2))
            .unwrap();
        game.refresh_navigation();
        let route = game.route_search(creature).unwrap().route(home).unwrap();
        (haunt(&game, creature), home, route)
    };
    let (haunting, home, route) = measure(12);
    let away = u32::try_from(route.len()).unwrap();
    assert!((2..=12).contains(&away));
    let Haunting::Wander(Some(area)) = haunting else {
        panic!("within its range by route, it wanders");
    };
    assert_eq!((area.anchor, area.range, area.away), (home, 12, away));
    // A cell beyond the portal holds when its route fits what is left.
    let beyond = crate::ai::tests::at(2, 4, 2);
    assert!(area.holds(beyond, (12 - away) as usize));
    assert!(!area.holds(beyond, (12 - away + 1) as usize));
    // With a shorter range it heads back along that route.
    let (haunting, _, route) = measure(away - 1);
    assert!(matches!(
        haunting,
        Haunting::Act(Action::Move(direction)) if direction == route[0].direction
    ));
}
