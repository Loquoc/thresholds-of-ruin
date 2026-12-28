//! The combat lookahead in the judgment arena: a caster whose ray is weaker
//! than its melee attack closes in and keeps fighting hand to hand, and one
//! whose ray outdoes the melee attack keeps its distance to fire. The arena's
//! basic melee hits for a fixed 4 with a +2 check in 100 ticks; its mana ray
//! hits for 1d6+1 with no bonus in 200 ticks, or in 20 for the quick ray.
use super::tests::{arena_with_rules, engage, raised, Arena};
use crate::diagnostics::Tactic;
use crate::{test_creatures, Action, ActorId, Game};
use tor_world::Location;

/// A hero and a ray-casting creature at the given cells, the creature
/// engaged with the hero and not seeing it come nearer.
fn duel(quick_ray: bool, lookahead: bool, hero: (i32, i32), caster: (i32, i32)) -> Arena {
    armored_duel(quick_ray, lookahead, hero, caster, 0)
}

/// A duel in which everyone's physical and cognitive defenses are raised
/// by `defense`.
fn armored_duel(
    quick_ray: bool,
    lookahead: bool,
    hero: (i32, i32),
    caster: (i32, i32),
    defense: i64,
) -> Arena {
    let mut ray = test_creatures::mana_ray();
    if quick_ray {
        ray.timing.source = crate::rules::TimingSource::Fixed {
            prepare: 10,
            recover: 10,
        };
    }
    duel_granting(ray, lookahead, hero, caster, defense)
}

/// A duel in which the creature's ranged ability is `ranged`.
fn duel_granting(
    ranged: crate::rules::AbilityDef,
    lookahead: bool,
    hero: (i32, i32),
    caster: (i32, i32),
    defense: i64,
) -> Arena {
    use crate::content_ids::FlagId;
    use crate::rules::{DefenseKind, Modifier, ModifierOp, Scope, Stat};
    let mut species = test_creatures::species();
    for defense_kind in [DefenseKind::Physical, DefenseKind::Cognitive] {
        if defense != 0 {
            species.modifiers.push(Modifier {
                cancellable: false,
                scope: Scope::Always,
                op: ModifierOp::Add {
                    stat: Stat::Defense {
                        defense: defense_kind,
                    },
                    value: defense,
                },
            });
        }
    }
    species.behavior.ranged_style = crate::behavior::RangedStyle::Default;
    species.behavior.lookahead = lookahead;
    for op in [
        ModifierOp::GrantAbility {
            ability: ranged.id.clone(),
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
    document.abilities.push(ranged);
    let rules = crate::rules::Ruleset::validate(document).unwrap();
    let mut arena = arena_with_rules(species, rules, true, &[], &[], &[hero], &[caster]);
    let (hero, foe) = (arena.heroes[0], arena.foes[0]);
    engage(&mut arena.game, foe, hero);
    arena
}

fn ray_or_melee(game: &Game, decision: &crate::ai::AiDecision) -> &'static str {
    match &decision.action {
        Action::UseAbility { id, .. } if id.as_str() == "fixture_mana_ray" => "ray",
        Action::UseAbility { id, .. } if id.as_str() == "basic_melee" => "melee",
        Action::UseAbility { id, .. } if id.as_str() == "fixture_focus_fear" => "fear",
        Action::Move(_) => "move",
        other => panic!("unexpected decision {other:?} in {:?}", game.actors.len()),
    }
}

fn moved_to(game: &Game, actor: ActorId, action: &Action) -> Location {
    let Action::Move(direction) = action else {
        panic!("not a move: {action:?}");
    };
    game.actor_translation(actor, *direction).unwrap().0
}

#[test]
fn a_caster_closes_in_when_its_melee_attack_outdoes_its_ray() {
    let Arena { game, foes, .. } = duel(false, true, (2, 3), (5, 3));
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(decision.tactic, Some(Tactic::CloseIn));
    assert_eq!(ray_or_melee(&game, &decision), "move");
    assert_eq!(moved_to(&game, foes[0], &decision.action), raised(4, 3));

    // Without the lookahead it fires from where it stands.
    let Arena { game, foes, .. } = duel(false, false, (2, 3), (5, 3));
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(ray_or_melee(&game, &decision), "ray");
    assert_eq!(decision.tactic, None);
}

#[test]
fn a_caster_fires_when_its_ray_outdoes_closing_in() {
    let Arena { game, foes, .. } = duel(true, true, (2, 3), (5, 3));
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(ray_or_melee(&game, &decision), "ray");
    assert_eq!(decision.tactic, None);
}

#[test]
fn a_caster_in_melee_keeps_a_melee_attack_that_outdoes_its_ray() {
    let Arena { game, foes, .. } = duel(false, true, (2, 3), (3, 3));
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(ray_or_melee(&game, &decision), "melee");
    assert_eq!(decision.tactic, Some(Tactic::MeleeHold));

    // Without the lookahead it steps out to fire, as before.
    let Arena { game, foes, .. } = duel(false, false, (2, 3), (3, 3));
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(ray_or_melee(&game, &decision), "move");
    assert_eq!(decision.tactic, None);
}

#[test]
fn a_caster_in_melee_steps_out_for_a_ray_that_pays_for_the_step() {
    let Arena { game, foes, .. } = duel(true, true, (2, 3), (3, 3));
    let decision = game.choose_ai(foes[0]).unwrap();
    assert_eq!(ray_or_melee(&game, &decision), "move");
    assert_eq!(decision.tactic, None);
    let to = moved_to(&game, foes[0], &decision.action);
    assert_eq!(to.position.x.abs_diff(2).max(to.position.y.abs_diff(3)), 2);
}

#[test]
fn the_lookahead_ignores_the_targets_real_defense() {
    // The hero's defenses become nearly unbeatable. The caster cannot know
    // that, so it chooses exactly as it does against an ordinary hero, in
    // melee and at range.
    for (hero, caster) in [((2, 3), (3, 3)), ((2, 3), (5, 3))] {
        let choose = |defense| {
            let Arena { game, heroes, foes } = armored_duel(false, true, hero, caster, defense);
            let attack = game
                .ability_plan(
                    foes[0],
                    &crate::content_ids::AbilityId::new("basic_melee").unwrap(),
                    heroes[0],
                )
                .ok()
                .and_then(|plan| plan.as_ability().map(|plan| plan.strikes[0].check.clone()));
            let decision = game.choose_ai(foes[0]).unwrap();
            (decision.action, decision.tactic, attack)
        };
        let (plain, armored) = (choose(0), choose(50));
        assert_eq!((&plain.0, plain.1), (&armored.0, armored.1));
        if let (Some(Some(plain)), Some(Some(armored))) = (plain.2, armored.2) {
            assert_ne!(
                plain.threshold, armored.threshold,
                "the plan sees the real defense"
            );
        }
    }
}

#[test]
fn a_caster_keeps_a_fright_the_estimate_cannot_weigh() {
    // A fright deals no damage. Valued as nothing, it would always lose to
    // closing in; the lookahead leaves an attack it cannot weigh alone.
    for lookahead in [true, false] {
        let Arena { game, foes, .. } =
            duel_granting(test_creatures::focus_fear(), lookahead, (2, 3), (5, 3), 0);
        let decision = game.choose_ai(foes[0]).unwrap();
        assert_eq!(
            ray_or_melee(&game, &decision),
            "fear",
            "lookahead {lookahead}"
        );
        assert_eq!(decision.tactic, None, "lookahead {lookahead}");
    }
}
