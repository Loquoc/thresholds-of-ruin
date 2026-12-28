//! Threat targeting, morale, foe memory and ground use, run through ordinary
//! AI choices on small maps. Expected cells and scores are written out from
//! each map's geometry and the documented weights, not recomputed.
use super::*;
use crate::ai::{AiProfile, State};
use crate::behavior::{Engagement, WITNESSED_DEATH_FEAR};
use crate::perception::ActorReferenceKind;
use crate::test_creatures;
use std::collections::BTreeMap;
use std::num::NonZeroU64;
use tor_world::{Extent, Position, Region, RegionId, World};

fn at(x: i32, y: i32) -> Location {
    Location {
        region: RegionId(1),
        position: Position { x, y, z: 0 },
    }
}

/// A 9x7 room with `walls`, open doors at `doors`, heroes at `heroes` and
/// creatures allied to one another at `foes`, each list in order of
/// identity. Every foe runs the general AI profile.
pub(super) struct Arena {
    pub game: Game,
    pub heroes: Vec<ActorId>,
    pub foes: Vec<ActorId>,
}

fn arena(
    species: crate::creatures::Species,
    walls: &[(i32, i32)],
    doors: &[(i32, i32)],
    heroes: &[(i32, i32)],
    foes: &[(i32, i32)],
) -> Arena {
    arena_with_rules(
        species,
        test_creatures::ruleset(),
        false,
        walls,
        doors,
        heroes,
        foes,
    )
}

/// With `floored`, the room stands on a level of solid floor and every
/// position given is one level up, at z = 1.
pub(super) fn arena_with_rules(
    species: crate::creatures::Species,
    rules: std::sync::Arc<crate::rules::Ruleset>,
    floored: bool,
    walls: &[(i32, i32)],
    doors: &[(i32, i32)],
    heroes: &[(i32, i32)],
    foes: &[(i32, i32)],
) -> Arena {
    let level = i32::from(floored);
    let at = |x: i32, y: i32| Location {
        region: RegionId(1),
        position: Position { x, y, z: level },
    };
    let mut world = World::new(vec![], vec![]).unwrap();
    world
        .add_region(Region {
            id: RegionId(1),
            name: "room".into(),
            bounds: Extent::new(9, 7, 1 + level).unwrap(),
        })
        .unwrap();
    let content = crate::creatures::Content::new(
        rules,
        crate::creatures::ScenarioCatalog {
            species: BTreeMap::from([(species.id.clone(), species.clone())]),
            templates: BTreeMap::new(),
        },
    )
    .unwrap();
    let mut game = Game::new(world, 42, content.clone());
    if floored {
        for x in 0..9 {
            for y in 0..7 {
                game.set_wall(self::at(x, y), true).unwrap();
            }
        }
    }
    for (x, y) in walls {
        game.set_wall(at(*x, *y), true).unwrap();
    }
    for (x, y) in doors {
        game.place_door(at(*x, *y), true, 1).unwrap();
    }
    // Builds come from this arena's own content, so species may use its rules.
    let spawn = |game: &mut Game, (x, y): (i32, i32), faction: &str| {
        use crate::progression::{HdLedger, HdSource, HitDie};
        let id = game
            .spawn_actor(at(x, y), NonZeroU64::new(100).unwrap())
            .unwrap();
        let build = crate::creatures::CreatureBuild::new(
            content.clone(),
            species.id.clone(),
            HdLedger::new(vec![HitDie::new(HdSource::Racial, 42)]).unwrap(),
            crate::attributes::ManaBinding::Intellect,
            [
                crate::attributes::Skill::Deception,
                crate::attributes::Skill::Persuasion,
            ],
        )
        .unwrap();
        game.configure_creature(
            id,
            crate::CreatureIdentity {
                corpse_identity: "item.corpse.test.figure".parse().unwrap(),
                name: "figure".into(),
                faction: faction.into(),
            },
            build,
        )
        .unwrap();
        id
    };
    let heroes: Vec<_> = heroes
        .iter()
        .map(|hero| spawn(&mut game, *hero, "hero"))
        .collect();
    let foes: Vec<_> = foes
        .iter()
        .map(|foe| spawn(&mut game, *foe, "foe"))
        .collect();
    game.configure_run(
        heroes[0],
        heroes.iter().copied().collect(),
        BTreeMap::from([("foe".into(), BTreeSet::from(["hero".into()]))]),
    )
    .unwrap();
    for foe in &foes {
        game.configure_ai(*foe, AiProfile::general()).unwrap();
    }
    game.refresh_navigation();
    Arena { game, heroes, foes }
}

/// Fixed vital damage, through the ordinary damage boundary.
fn hurt(game: &mut Game, actor: ActorId, amount: u64) {
    let damage = crate::damage::DamageSpec::new(
        vec![crate::damage::DamageComponent::fixed(
            crate::combat::DamageType::Vital,
            None,
            u32::try_from(amount).unwrap(),
        )],
        None,
    )
    .unwrap();
    game.apply_damage(actor, &damage).unwrap();
}

/// Leave `actor` with `percent` of its maximum health.
fn wound_to(game: &mut Game, actor: ActorId, percent: u64) {
    let (hp, max) = game.health(actor).unwrap();
    hurt(game, actor, hp - max * percent / 100);
    assert_eq!(game.health(actor).unwrap().0, max * percent / 100);
}

pub(super) fn kill(game: &mut Game, actor: ActorId) {
    let (hp, _) = game.health(actor).unwrap();
    hurt(game, actor, hp);
    assert!(!game.alive(actor));
}

pub(super) fn engage(game: &mut Game, actor: ActorId, target: ActorId) {
    let location = game.actors[&target].location;
    game.actors.get_mut(&actor).unwrap().behavior.engagement = Some(Engagement {
        target,
        reference: ActorReferenceKind::Creature,
        location,
        last_seen: game.actor_clock(actor),
    });
}

fn struck_by(game: &mut Game, actor: ActorId, foe: ActorId, damage: u64) {
    let clock = game.actor_clock(actor);
    game.actors.get_mut(&actor).unwrap().behavior.record_strike(
        foe,
        ActorReferenceKind::Creature,
        damage,
        clock,
    );
}

fn target_of(decision: &crate::ai::AiDecision) -> Option<ActorId> {
    decision.behavior.engagement.map(|entry| entry.target)
}

#[test]
fn a_creature_turns_to_the_foe_that_struck_it_and_does_not_turn_back() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(
        test_creatures::species(),
        &[],
        &[],
        &[(8, 3), (1, 3)],
        &[(5, 3)],
    );
    let foe = foes[0];
    // Nearer first: three steps against four.
    let first = game.choose_ai(foe).unwrap();
    assert_eq!(target_of(&first), Some(heroes[0]));
    game.actors.get_mut(&foe).unwrap().behavior = first.behavior;
    // The far hero strikes. Unprovoked near hero: 3 * 2 + 3 + 8 = 17;
    // provoking far hero: 4 * 2 + 3 = 11, at least the margin of 4 better.
    struck_by(&mut game, foe, heroes[1], 1);
    let turned = game.choose_ai(foe).unwrap();
    assert_eq!(target_of(&turned), Some(heroes[1]));
    game.actors.get_mut(&foe).unwrap().behavior = turned.behavior;
    // Now the near hero strikes too: 3 * 2 + 3 = 9 against 11 is better,
    // but by less than the margin, so the creature keeps its foe.
    struck_by(&mut game, foe, heroes[0], 1);
    let kept = game.choose_ai(foe).unwrap();
    assert_eq!(target_of(&kept), Some(heroes[1]));
}

#[test]
fn without_threat_targeting_a_strike_from_afar_changes_nothing_at_decision() {
    let mut species = test_creatures::species();
    species.behavior.threat_targeting = false;
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(species, &[], &[], &[(8, 3), (1, 3)], &[(5, 3)]);
    let foe = foes[0];
    let first = game.choose_ai(foe).unwrap();
    game.actors.get_mut(&foe).unwrap().behavior = first.behavior;
    struck_by(&mut game, foe, heroes[1], 1);
    assert_eq!(target_of(&game.choose_ai(foe).unwrap()), Some(heroes[0]));
}

#[test]
fn a_threat_score_reads_only_disclosed_injury_and_weapons() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(test_creatures::species(), &[], &[], &[(1, 3)], &[(5, 3)]);
    wound_to(&mut game, heroes[0], 20);
    let view = game.observe(foes[0]).unwrap();
    let row = view
        .visible_actors
        .iter()
        .find(|row| row.id == heroes[0])
        .unwrap();
    let behavior = &game.actors[&foes[0]].behavior;
    let clock = game.actor_clock(foes[0]);
    // Near death scores 0 for injury: 4 * 2 + 0 + 8 + 4 for holding nothing
    // that shoots.
    assert_eq!(game.threat_score(behavior, clock, &view, row, Some(4)), 20);
    // A bow in its hands makes it as pressing as a foe two steps nearer.
    let mut archer = row.clone();
    archer.worn.push(crate::WornView {
        slot: crate::content_ids::EquipmentSlot::new("weapon").unwrap(),
        occurrence: 0,
        class: crate::ItemClass::Weapon,
        appearance: "curved stave".into(),
        asset: None,
        ranged: true,
    });
    assert_eq!(
        game.threat_score(behavior, clock, &view, &archer, Some(4)),
        16
    );
    // A weapon that does not shoot earns nothing.
    archer.worn[0].ranged = false;
    assert_eq!(
        game.threat_score(behavior, clock, &view, &archer, Some(4)),
        20
    );
    // Without its disclosed injury row the hero counts as healthy, whatever
    // its real health: 4 * 2 + 3 + 8 + 4.
    let mut hidden = view.clone();
    hidden
        .combat
        .as_mut()
        .unwrap()
        .actors
        .retain(|row| row.0 != heroes[0]);
    assert_eq!(
        game.threat_score(behavior, clock, &hidden, row, Some(4)),
        23
    );
}

/// A creature at 40% health facing one hero, with an ally beside it.
fn wounded_pair(
    species: crate::creatures::Species,
    walls: &[(i32, i32)],
    ally: (i32, i32),
) -> Arena {
    let mut arena = arena(species, walls, &[], &[(1, 3)], &[(4, 3), ally]);
    wound_to(&mut arena.game, arena.foes[0], 40);
    arena
}

#[test]
fn seeing_an_ally_die_frightens_a_moderately_brave_creature_into_flight() {
    let Arena { mut game, foes, .. } = wounded_pair(test_creatures::species(), &[], (5, 3));
    // Even odds with its ally: 25 - 15 * 50 / 100 leaves it fighting at 40%.
    assert_eq!(game.choose_ai(foes[0]).unwrap().ai.state, State::Attack);
    let before = crate::diagnostics::work_counts();
    kill(&mut game, foes[1]);
    let after = crate::diagnostics::work_counts();
    assert_eq!(after.ai_deaths_witnessed - before.ai_deaths_witnessed, 1);
    let clock = game.actor_clock(foes[0]);
    assert_eq!(
        game.actors[&foes[0]].behavior.fear_at(clock),
        WITNESSED_DEATH_FEAR
    );
    // Alone now, 25 + 40 * 50 / 100 = 45 is above its 40%.
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(decision.ai.state, State::Flee);
    // Fear fades: one point per 50 ticks of its own time.
    assert_eq!(
        game.actors[&foes[0]].behavior.fear_at(clock + 50 * 10),
        WITNESSED_DEATH_FEAR - 10
    );
}

#[test]
fn a_fearless_creature_and_rogue_flight_rules_ignore_a_witnessed_death() {
    let mut species = test_creatures::species();
    species.behavior.bravery = 100;
    let Arena { mut game, foes, .. } = wounded_pair(species, &[], (5, 3));
    kill(&mut game, foes[1]);
    assert_eq!(game.actors[&foes[0]].behavior.morale, None);
    assert_eq!(game.choose_ai(foes[0]).unwrap().ai.state, State::Attack);

    let Arena { mut game, foes, .. } = wounded_pair(test_creatures::species(), &[], (5, 3));
    game.scenario_capabilities_mut().low_health_flight = false;
    kill(&mut game, foes[1]);
    assert_eq!(game.actors[&foes[0]].behavior.morale, None);
    assert_eq!(game.choose_ai(foes[0]).unwrap().ai.state, State::Attack);
}

#[test]
fn a_death_out_of_sight_frightens_no_one() {
    // A wall across the room hides the ally at (7, 3).
    let wall: Vec<_> = (0..7).map(|y| (6, y)).collect();
    let Arena { mut game, foes, .. } = wounded_pair(test_creatures::species(), &wall, (7, 3));
    assert!(!game
        .observe(foes[0])
        .unwrap()
        .visible_cells
        .iter()
        .any(|cell| cell.location == at(7, 3)));
    kill(&mut game, foes[1]);
    assert_eq!(game.actors[&foes[0]].behavior.morale, None);
}

#[test]
fn odds_in_view_move_the_flee_threshold_and_hidden_foes_do_not() {
    // Two heroes, the creature alone: one foe beyond even odds adds
    // 15 * 50 / 100 = 7 to its 25.
    let wall: Vec<_> = (0..7).map(|y| (7, y)).collect();
    let Arena { game, foes, .. } = arena(
        test_creatures::species(),
        &wall,
        &[],
        &[(1, 2), (1, 4), (8, 3)],
        &[(5, 3)],
    );
    let threshold = |game: &Game, foe: ActorId| {
        let view = game.observe(foe).unwrap();
        let policy = game.actors[&foe].behavior_policy().unwrap();
        let (_, max) = game.health(foe).unwrap();
        game.flee_threshold(foe, &policy, &game.actors[&foe].behavior, &view, max, 25)
    };
    // The third hero behind the wall at x = 7 is not counted.
    assert_eq!(threshold(&game, foes[0]), 32);
    // With an ally the odds are even.
    let Arena { game, foes, .. } = arena(
        test_creatures::species(),
        &wall,
        &[],
        &[(1, 2), (1, 4)],
        &[(5, 3), (6, 3)],
    );
    assert_eq!(threshold(&game, foes[0]), 25);
}

#[test]
fn a_foe_that_takes_a_large_share_is_remembered_as_dangerous() {
    let mut species = test_creatures::species();
    species.behavior.danger_percent = 1;
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(species, &[], &[], &[(3, 3)], &[(4, 3)]);
    let (hero, foe) = (heroes[0], foes[0]);
    let start = game.health(foe).unwrap().0;
    let before = crate::diagnostics::work_counts();
    for _ in 0..40 {
        if game.health(foe).unwrap().0 < start {
            break;
        }
        let Some(next) = game.next_actor() else {
            break;
        };
        if next == hero {
            game.act(hero, crate::ai::tests::basic(foe)).unwrap();
        } else {
            game.admit_ai_intention(next).unwrap();
            game.execute_next_intention().unwrap().outcome.unwrap();
        }
    }
    let lost = start - game.health(foe).unwrap().0;
    assert!(lost > 0, "the hero landed a blow");
    let clock = game.actor_clock(foe);
    let memory = game.actors[&foe]
        .behavior
        .foe(hero, ActorReferenceKind::Creature, clock)
        .copied()
        .unwrap();
    assert_eq!(memory.damage, lost);
    let after = crate::diagnostics::work_counts();
    assert_eq!(after.ai_dangerous_foes - before.ai_dangerous_foes, 1);
    let policy = game.actors[&foe].behavior_policy().unwrap();
    let (_, max) = game.health(foe).unwrap();
    assert!(Game::engaged_foe_dangerous(
        &policy,
        &game.actors[&foe].behavior,
        clock,
        max
    ));
}

#[test]
fn foe_memory_is_bounded_and_forgets_with_time() {
    let mut behavior = crate::behavior::Behavior::new(0, ActorId(9));
    let reference = ActorReferenceKind::Creature;
    for (foe, clock) in [(1, 0), (2, 10), (3, 20), (4, 30), (5, 40)] {
        behavior.record_strike(ActorId(foe), reference, 1, clock);
    }
    let remembered: Vec<_> = behavior.foes.iter().map(|foe| foe.target.0).collect();
    assert_eq!(remembered, vec![2, 3, 4, 5], "the oldest is dropped");
    // Strikes within a bout add up; after a pause a new bout starts.
    assert_eq!(behavior.record_strike(ActorId(5), reference, 2, 500), 3);
    assert_eq!(
        behavior.record_strike(
            ActorId(5),
            reference,
            4,
            500 + crate::behavior::RECENT_STRIKE_TICKS
        ),
        4
    );
    let late = 40 + crate::behavior::DANGER_TICKS;
    assert!(behavior.foe(ActorId(2), reference, late).is_none());
    assert!(behavior.foe(ActorId(5), reference, late).is_some());
}

/// A wall across x = 4 with an open door at (4, 3); the hero is west of it
/// and the creature has just come through, at (5, 3).
fn fleeing_past_a_door(species: crate::creatures::Species, doors: bool) -> Arena {
    let wall: Vec<_> = (0..7).filter(|y| *y != 3).map(|y| (4, y)).collect();
    let mut arena = arena(species, &wall, &[(4, 3)], &[(1, 3)], &[(5, 3)]);
    let foe = arena.foes[0];
    arena
        .game
        .configure_ai(
            foe,
            AiProfile {
                flee_percent: 100,
                doors,
                ..AiProfile::general()
            },
        )
        .unwrap();
    let hero = arena.heroes[0];
    hurt(&mut arena.game, foe, 1);
    engage(&mut arena.game, foe, hero);
    arena
}

#[test]
fn a_fleeing_creature_closes_the_door_behind_it() {
    let Arena { mut game, foes, .. } = fleeing_past_a_door(test_creatures::species(), true);
    let door = game.world.door(at(4, 3)).unwrap();
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(decision.ai.state, State::Flee);
    assert_eq!(
        decision.action,
        Action::SetDoor {
            door: door.id,
            open: false
        }
    );
    assert_eq!(decision.tactic, Some(Tactic::DoorClose));
    while game.next_actor() != Some(foes[0]) {
        let hero = game.next_actor().unwrap();
        game.act(hero, Action::Wait).unwrap();
    }
    let before = crate::diagnostics::work_counts();
    game.admit_ai_intention(foes[0]).unwrap();
    game.execute_next_intention().unwrap().outcome.unwrap();
    assert!(!game.world.door(at(4, 3)).unwrap().open);
    let after = crate::diagnostics::work_counts();
    assert_eq!(after.ai_doors_closed - before.ai_doors_closed, 1);
}

#[test]
fn only_a_creature_allowed_doors_and_ground_closes_one() {
    let Arena { game, foes, .. } = fleeing_past_a_door(test_creatures::species(), false);
    let decision = game.choose_ai(foes[0]).unwrap();
    assert!(
        matches!(decision.action, Action::Move(_)),
        "{:?}",
        decision.action
    );

    let mut species = test_creatures::species();
    species.behavior.use_ground = false;
    let Arena { game, foes, .. } = fleeing_past_a_door(species, true);
    let decision = game.choose_ai(foes[0]).unwrap();
    assert!(
        matches!(decision.action, Action::Move(_)),
        "{:?}",
        decision.action
    );
}

#[test]
fn a_door_something_stands_in_is_obstructed_at_execution() {
    let Arena {
        mut game, heroes, ..
    } = fleeing_past_a_door(test_creatures::species(), true);
    let door = game.world.door(at(4, 3)).unwrap().id;
    assert!(!game.ai_door_close_obstructed(door));
    game.teleport(heroes[0], at(4, 3)).unwrap();
    assert!(game.ai_door_close_obstructed(door));
}

/// A one-cell corridor along y = 3 from x = 5 east, opening on a 5x7 room.
fn corridor_walls() -> Vec<(i32, i32)> {
    (5..9)
        .flat_map(|x| (0..7).filter(|y| *y != 3).map(move |y| (x, y)))
        .collect()
}

#[test]
fn an_outnumbered_creature_holds_a_corridor() {
    let walls = corridor_walls();
    let heroes = [(1, 2), (1, 4)];
    let Arena { game, foes, .. } =
        arena(test_creatures::species(), &walls, &[], &heroes, &[(6, 3)]);
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(
        (decision.action, decision.tactic),
        (Action::Wait, Some(Tactic::ChokeHold))
    );
    // From the open room it steps back into the corridor's mouth.
    let Arena { game, foes, .. } =
        arena(test_creatures::species(), &walls, &[], &heroes, &[(4, 3)]);
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(
        (decision.action, decision.tactic),
        (Action::Move(Direction::East), Some(Tactic::ChokeHold))
    );
}

#[test]
fn a_creature_with_even_odds_or_no_ground_sense_advances() {
    let walls = corridor_walls();
    let Arena { game, foes, .. } =
        arena(test_creatures::species(), &walls, &[], &[(1, 3)], &[(6, 3)]);
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(decision.action, Action::Move(Direction::West));
    assert_ne!(decision.tactic, Some(Tactic::ChokeHold));

    let mut species = test_creatures::species();
    species.behavior.use_ground = false;
    let Arena { game, foes, .. } = arena(species, &walls, &[], &[(1, 2), (1, 4)], &[(6, 3)]);
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(decision.action, Action::Move(Direction::West));
}

/// A wall across x = 4 with a closed door at (4, 3). The hero, out of
/// sight, made a sound at (1, 3); the creature is at `foe`.
fn alerted_behind_a_door(ambush: bool, foe: (i32, i32)) -> Arena {
    let mut species = test_creatures::species();
    species.behavior.ambush = ambush;
    let wall: Vec<_> = (0..7).filter(|y| *y != 3).map(|y| (4, y)).collect();
    let mut arena = arena(species, &wall, &[(4, 3)], &[(1, 3)], &[foe]);
    arena.game.world.set_door(at(4, 3), false);
    arena.game.refresh_navigation();
    arena
        .game
        .install_location_alert(arena.foes[0], at(1, 3))
        .unwrap();
    arena
}

#[test]
fn an_ambusher_waits_beside_the_door_on_the_sound_side() {
    let Arena { game, foes, .. } = alerted_behind_a_door(true, (7, 3));
    // Approach cells east of the door are a step farther from the sound
    // than the door; the nearest to the creature, by cell order on ties,
    // is (5, 2).
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(decision.tactic, Some(Tactic::Ambush));
    assert!(
        matches!(decision.action, Action::Move(_)),
        "{:?}",
        decision.action
    );

    let Arena { game, foes, .. } = alerted_behind_a_door(true, (5, 2));
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(
        (decision.action, decision.tactic),
        (Action::Wait, Some(Tactic::Ambush))
    );
}

#[test]
fn without_the_ambush_trait_a_creature_investigates() {
    let Arena { game, foes, .. } = alerted_behind_a_door(false, (5, 2));
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(decision.tactic, None);
    assert_ne!(decision.action, Action::Wait);
}

/// A caster with a ranged ray that prefers to stay out of melee, two cells
/// east of the hero, which was last seen three cells away.
fn ranged_caster(style: crate::behavior::RangedStyle) -> Arena {
    use crate::content_ids::{AbilityId, FlagId};
    use crate::rules::{Modifier, ModifierOp, Scope};
    let mut species = test_creatures::species();
    species.behavior.ranged_style = style;
    // The ray deals less than the melee attack; these tests pin the style's
    // step, not the combat lookahead's choice to close in.
    species.behavior.lookahead = false;
    for op in [
        ModifierOp::GrantAbility {
            ability: AbilityId::new("fixture_mana_ray").unwrap(),
        },
        ModifierOp::Flag {
            flag: FlagId::new("magical").unwrap(),
        },
    ] {
        species.modifiers.push(Modifier {
            cancellable: false,
            scope: Scope::Always,
            op,
        });
    }
    let mut document = test_creatures::ruleset().document().clone();
    document.abilities.push(test_creatures::mana_ray());
    let rules = crate::rules::Ruleset::validate(document).unwrap();
    let mut arena = arena_with_rules(species, rules, true, &[], &[], &[(2, 3)], &[(4, 3)]);
    let (hero, foe) = (arena.heroes[0], arena.foes[0]);
    engage(&mut arena.game, foe, hero);
    arena
        .game
        .actors
        .get_mut(&foe)
        .unwrap()
        .behavior
        .engagement
        .as_mut()
        .unwrap()
        .location = raised(1, 3);
    arena
}

/// A cell on the floored room's walking level.
pub(super) fn raised(x: i32, y: i32) -> Location {
    Location {
        position: Position {
            z: 1,
            ..at(x, y).position
        },
        ..at(x, y)
    }
}

#[test]
fn a_keep_distance_caster_backs_away_from_an_approaching_target() {
    let Arena { game, foes, .. } = ranged_caster(crate::behavior::RangedStyle::KeepDistance);
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(decision.tactic, Some(Tactic::KeepDistance));
    let Action::Move(direction) = decision.action else {
        panic!("{:?}", decision.action);
    };
    let (to, _) = game.actor_translation(foes[0], direction).unwrap();
    assert!(to.position.x - 2 > 2, "farther than two cells: {to:?}");

    let Arena { game, foes, .. } = ranged_caster(crate::behavior::RangedStyle::Default);
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_ne!(decision.tactic, Some(Tactic::KeepDistance));
    assert!(
        !matches!(decision.action, Action::Move(_)),
        "a default caster shoots: {:?}",
        decision.action
    );
}

#[test]
fn a_keep_distance_caster_holds_still_for_a_target_that_is_not_closing() {
    let Arena { mut game, foes, .. } = ranged_caster(crate::behavior::RangedStyle::KeepDistance);
    game.actors
        .get_mut(&foes[0])
        .unwrap()
        .behavior
        .engagement
        .as_mut()
        .unwrap()
        .location = raised(2, 3);
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_ne!(decision.tactic, Some(Tactic::KeepDistance));
    assert!(
        !matches!(decision.action, Action::Move(_)),
        "{:?}",
        decision.action
    );
}

#[test]
fn saved_morale_and_foe_memory_round_trip_and_bad_values_are_rejected() {
    let mut behavior = crate::behavior::Behavior::new(0, ActorId(9));
    behavior.add_fear(100, 30);
    behavior.record_strike(ActorId(1), ActorReferenceKind::Creature, 5, 120);
    let json = serde_json::to_value(&behavior).unwrap();
    assert_eq!(
        json["morale"],
        serde_json::json!({"fear": 30, "since": 100})
    );
    assert_eq!(
        serde_json::from_value::<crate::behavior::Behavior>(json.clone()).unwrap(),
        behavior
    );
    // A calm creature with no memories saves neither field.
    let calm = serde_json::to_value(crate::behavior::Behavior::new(0, ActorId(9))).unwrap();
    assert!(calm.get("morale").is_none() && calm.get("foes").is_none());
    let mut zero = json.clone();
    zero["morale"]["fear"] = serde_json::json!(0);
    assert!(serde_json::from_value::<crate::behavior::Behavior>(zero).is_err());
    let mut crowded = json;
    let row = crowded["foes"][0].clone();
    crowded["foes"] = serde_json::json!([row, row, row, row, row]);
    assert!(serde_json::from_value::<crate::behavior::Behavior>(crowded).is_err());
}

/// Let `attacker` strike `target` once with a basic melee attack. Until it
/// is the attacker's turn heroes wait, and a creature that acts is put back
/// where it stood, so the attacker stays in reach.
pub(super) fn strike(game: &mut Game, attacker: ActorId, target: ActorId) {
    for _ in 0..20 {
        let next = game.next_actor().unwrap();
        if next == attacker {
            game.act(attacker, crate::ai::tests::basic(target)).unwrap();
            return;
        }
        if game.combat.ai.contains_key(&next) {
            let stood = game.actors[&next].location;
            game.admit_ai_intention(next).unwrap();
            game.execute_next_intention().unwrap().outcome.unwrap();
            if game.actors[&next].location != stood {
                game.teleport(next, stood).unwrap();
            }
        } else {
            game.act(next, Action::Wait).unwrap();
        }
    }
    panic!("the attacker never had a turn");
}

/// A creature fighting the hero at (2, 3), which struck it, when a second
/// hero beside it at (5, 3) strikes it.
fn struck_by_a_second_hero(threat_targeting: bool) -> (Game, Vec<ActorId>, ActorId) {
    let mut species = test_creatures::species();
    species.behavior.threat_targeting = threat_targeting;
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(species, &[], &[], &[(2, 3), (5, 3)], &[(4, 3)]);
    let foe = foes[0];
    engage(&mut game, foe, heroes[0]);
    struck_by(&mut game, foe, heroes[0], 1);
    // Strike until a blow lands and the creature remembers it.
    for _ in 0..20 {
        let clock = game.actor_clock(foe);
        if game.actors[&foe]
            .behavior
            .foe(heroes[1], ActorReferenceKind::Creature, clock)
            .is_some()
        {
            return (game, heroes, foe);
        }
        // Keep the first hero's blow fresh, as if it were still trading them.
        struck_by(&mut game, foe, heroes[0], 0);
        strike(&mut game, heroes[1], foe);
    }
    panic!("the second hero never landed a blow");
}

#[test]
fn a_strike_from_a_second_foe_does_not_pull_a_creature_off_one_that_struck_it() {
    let (game, heroes, foe) = struck_by_a_second_hero(true);
    let engagement = game.actors[&foe].behavior.engagement.unwrap();
    assert_eq!(engagement.target, heroes[0]);

    // Without threat targeting the latest striker takes over, as before.
    let (game, heroes, foe) = struck_by_a_second_hero(false);
    assert_eq!(
        game.actors[&foe].behavior.engagement.unwrap().target,
        heroes[1]
    );
}

#[test]
fn saved_foe_memory_must_name_other_actors_once_and_in_the_past() {
    let Arena {
        mut game,
        heroes,
        foes,
    } = arena(test_creatures::species(), &[], &[], &[(1, 3)], &[(5, 3)]);
    let foe = foes[0];
    struck_by(&mut game, foe, heroes[0], 1);
    assert!(game.behavior_valid(foe, &game.actors[&foe]));
    let mut duplicate = game.actors[&foe].clone();
    let row = duplicate.behavior.foes[0];
    duplicate.behavior.foes.push(row);
    assert!(!game.behavior_valid(foe, &duplicate));
    let mut future = game.actors[&foe].clone();
    future.behavior.foes[0].last_struck = game.actor_clock(foe) + 1;
    assert!(!game.behavior_valid(foe, &future));
    let mut itself = game.actors[&foe].clone();
    itself.behavior.foes[0].target = foe;
    assert!(!game.behavior_valid(foe, &itself));
}
