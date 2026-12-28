//! The lookahead's arithmetic: check odds, mean damage and the horizon
//! comparison, each against values worked out by hand.
use super::*;

fn check(
    actor: CheckActor,
    participates: bool,
    bonus: i64,
    threshold: CheckThreshold,
) -> PlannedCheck {
    PlannedCheck {
        actor,
        target_participates: participates,
        bonus,
        threshold,
        edge: 0,
    }
}

#[test]
fn three_d6_odds_count_every_roll() {
    assert_eq!(THREE_D6.iter().sum::<u128>(), 216);
    assert_eq!(rolls_at_least(3), 216);
    assert_eq!(rolls_at_least(-40), 216);
    assert_eq!(rolls_at_least(11), 108);
    assert_eq!(rolls_at_least(18), 1);
    assert_eq!(rolls_at_least(19), 0);
}

#[test]
fn a_defense_the_target_takes_part_in_is_assumed_to_be_the_base() {
    // The plan froze the target's real defense, 99; the estimate ignores it.
    let against_target = check(
        CheckActor::User,
        true,
        2,
        CheckThreshold::Fixed { value: 99 },
    );
    assert_eq!(
        success_ways(&against_target, 10),
        Some(rolls_at_least(8) * 216)
    );
    assert_eq!(rolls_at_least(8), 216 - 1 - 3 - 6 - 10 - 15);
    // A difficulty of the creature's own keeps its value.
    let own = check(
        CheckActor::User,
        false,
        2,
        CheckThreshold::Fixed { value: 15 },
    );
    assert_eq!(success_ways(&own, 10), Some(rolls_at_least(13) * 216));
}

#[test]
fn an_opposed_check_is_assumed_against_no_bonus() {
    // Two equal 3d6 rolls: the roller wins every tie and half the rest.
    let ties: u128 = THREE_D6.iter().map(|ways| ways * ways).sum();
    let even = check(
        CheckActor::User,
        true,
        0,
        CheckThreshold::Opposed { bonus: 40, edge: 3 },
    );
    assert_eq!(success_ways(&even, 10), Some((CHECK_PAIRS + ties) / 2));
    let sure = check(
        CheckActor::User,
        true,
        15,
        CheckThreshold::Opposed { bonus: 0, edge: 0 },
    );
    assert_eq!(success_ways(&sure, 10), Some(CHECK_PAIRS));
}

#[test]
fn a_check_the_target_rolls_is_not_estimated() {
    let saving = check(
        CheckActor::Target,
        true,
        0,
        CheckThreshold::Fixed { value: 10 },
    );
    assert_eq!(success_ways(&saving, 10), None);
}

#[test]
fn mean_damage_is_doubled_to_stay_whole() {
    use crate::combat::DamageType;
    use crate::damage::{DamageComponent, DamageSpec};
    use crate::dice::DicePool;
    let damage = |components: Vec<DamageComponent>| PlannedEffect::Damage {
        damage: DamageSpec::new(components, None).unwrap(),
    };
    let mut effects = vec![
        damage(vec![
            DamageComponent::fixed(DamageType::Impact, None, 3),
            DamageComponent::rolled(DamageType::Impact, None, DicePool::new(2, 6, 1).unwrap()),
        ]),
        // A pool whose bonus outweighs its dice counts nothing, not less.
        damage(vec![DamageComponent::rolled(
            DamageType::Energy,
            None,
            DicePool::new(1, 4, -9).unwrap(),
        )]),
    ];
    // 3 + (2 × 3.5 + 1) = 11, doubled.
    assert_eq!(doubled_damage(&effects), Some(22));
    assert_eq!(doubled_damage(&[]), Some(0));
    // Any effect other than damage makes the strike one it cannot weigh.
    effects.push(PlannedEffect::RoomLight);
    assert_eq!(doubled_damage(&effects), None);
}

#[test]
fn the_horizon_weighs_travel_against_the_better_attack() {
    let slow_weak = Estimate {
        damage: 10,
        ticks: 100,
    };
    let quick_strong = Estimate {
        damage: 40,
        ticks: 100,
    };
    // 100 ticks of travel, then three uses: 120 against 10 × 400 / 100 = 40.
    assert!(slow_weak.worse_than_moving(100, quick_strong));
    assert!(!quick_strong.worse_than_moving(100, slow_weak));
    // Equal value keeps the attack usable now.
    let now = Estimate {
        damage: 30,
        ticks: 100,
    };
    let then = Estimate {
        damage: 40,
        ticks: 100,
    };
    assert_eq!(30 * (100 + 3 * 100) / 100, 3 * 40);
    assert!(!now.worse_than_moving(100, then));
}
