//! Private Rogue payout arithmetic. Reference: Rogue 5.4, rip.c (total_winner).
//! This module does not reveal items, identify anything, or mutate a run.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Appraisal {
    Food {
        units: u64,
    },
    Weapon {
        base: u32,
        units: u64,
        hit: i32,
        damage: i32,
    },
    Armor {
        base: u32,
        original_class: i32,
        effective_class: i32,
    },
    Consumable {
        base: u32,
        units: u64,
        identity_known: bool,
    },
    Ring {
        base: u32,
        adjustable_bonus: Option<i32>,
        instance_known: bool,
    },
    Device {
        base: u32,
        charges: u16,
        instance_known: bool,
    },
    Amulet,
    Unpriced,
}

impl Appraisal {
    pub fn worth(self) -> Result<u64, Overflow> {
        fn price(undiscounted: i128, known: bool) -> i128 {
            if known {
                undiscounted
            } else {
                undiscounted / 2
            }
        }

        let value = match self {
            Self::Food { units } => i128::from(units) * 2,
            Self::Weapon {
                base,
                units,
                hit,
                damage,
            } => {
                let modifier = i128::from(hit) + i128::from(damage);
                i128::from(base) * (i128::from(units) + 3 * modifier)
            }
            Self::Armor {
                base,
                original_class,
                effective_class,
            } => {
                let effective = i128::from(effective_class);
                i128::from(base)
                    + 100 * (9 - effective)
                    + 10 * (i128::from(original_class) - effective)
            }
            Self::Consumable {
                base,
                units,
                identity_known,
            } => price(i128::from(base) * i128::from(units), identity_known),
            Self::Ring {
                base,
                adjustable_bonus,
                instance_known,
            } => {
                let undiscounted = match adjustable_bonus {
                    Some(bonus) if bonus > 0 => i128::from(base) + 100 * i128::from(bonus),
                    Some(_) => 10,
                    None => i128::from(base),
                };
                price(undiscounted, instance_known)
            }
            Self::Device {
                base,
                charges,
                instance_known,
            } => price(i128::from(base) + 20 * i128::from(charges), instance_known),
            Self::Amulet => 1_000,
            Self::Unpriced => 0,
        };
        u64::try_from(value.max(0)).map_err(|_| Overflow)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Payout {
    pub death_tax: u64,
    // Positional correspondence with the frozen inventory's sorted item rows.
    #[serde(deserialize_with = "read_sales")]
    pub carried_sales: Vec<u64>,
    pub final_score: u64,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Overflow;

fn read_sales<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<u64>, D::Error> {
    Ok(crate::bounded::Bounded::<u64, { super::MAX_REPORT_ITEMS }>::deserialize(d)?.0)
}

pub(super) fn payout(
    gold: u64,
    death: bool,
    carried: impl IntoIterator<Item = Appraisal>,
) -> Result<Payout, Overflow> {
    let death_tax = if death { gold / 10 } else { 0 };
    let carried_sales = carried
        .into_iter()
        .map(Appraisal::worth)
        .collect::<Result<Vec<_>, _>>()?;
    let final_score = carried_sales
        .iter()
        .try_fold(gold - death_tax, |score, &row| {
            score.checked_add(row).ok_or(Overflow)
        })?;
    Ok(Payout {
        death_tax,
        carried_sales,
        final_score,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn death_rounds_tax_down_and_quit_does_not_sell_inventory() {
        for (gold, tax) in [(0, 0), (9, 0), (10, 1), (19, 1), (123, 12)] {
            let dead = payout(gold, true, []).unwrap();
            assert_eq!((dead.death_tax, dead.final_score), (tax, gold - tax));
            assert!(dead.carried_sales.is_empty());
            let quit = payout(gold, false, []).unwrap();
            assert_eq!((quit.death_tax, quit.final_score), (0, gold));
            assert!(quit.carried_sales.is_empty());
        }
    }

    #[test]
    fn every_price_category_and_signed_equipment_adjustment() {
        let carried = [
            Appraisal::Food { units: 3 },
            Appraisal::Weapon {
                base: 15,
                units: 6,
                hit: 1,
                damage: -2,
            },
            Appraisal::Weapon {
                base: 15,
                units: 1,
                hit: -2,
                damage: -2,
            },
            Appraisal::Armor {
                base: 100,
                original_class: 6,
                effective_class: 4,
            },
            Appraisal::Armor {
                base: 5,
                original_class: 9,
                effective_class: 10,
            },
            Appraisal::Ring {
                base: 205,
                adjustable_bonus: Some(2),
                instance_known: true,
            },
            Appraisal::Ring {
                base: 205,
                adjustable_bonus: Some(-2),
                instance_known: true,
            },
            Appraisal::Ring {
                base: 205,
                adjustable_bonus: None,
                instance_known: false,
            },
            Appraisal::Device {
                base: 45,
                charges: 3,
                instance_known: false,
            },
            Appraisal::Amulet,
            Appraisal::Unpriced,
        ];
        let report = payout(123, false, carried).unwrap();
        assert_eq!(
            report.carried_sales,
            [6, 45, 0, 620, 0, 405, 10, 102, 52, 1000, 0]
        );
        assert_eq!(report.final_score, 2363);
    }

    #[test]
    fn discount_after_stack_multiplication_and_never_reveal_later_rows() {
        let unknown = Appraisal::Consumable {
            base: 31,
            units: 3,
            identity_known: false,
        };
        let known = Appraisal::Consumable {
            base: 31,
            units: 3,
            identity_known: true,
        };
        let before_display = [unknown, unknown, known, Appraisal::Amulet];
        let report = payout(10, false, before_display).unwrap();
        assert_eq!(report.carried_sales, [46, 46, 93, 1000]);
        let after_display = [known, known, known, Appraisal::Amulet];
        assert_eq!(payout(10, false, after_display).unwrap().final_score, 1289);
        assert_eq!(report.final_score, 1195);
        assert_eq!(before_display[0], unknown);
    }

    #[test]
    fn an_overflowing_total_is_not_wrapped() {
        let too_large = [Appraisal::Consumable {
            base: u32::MAX,
            units: u64::from(u32::MAX),
            identity_known: true,
        }; 2];
        assert_eq!(too_large[0].worth(), Ok(u64::from(u32::MAX).pow(2)));
        assert_eq!(payout(0, false, too_large), Err(Overflow));
        let oversized_weapon = Appraisal::Weapon {
            base: u32::MAX,
            units: u64::MAX,
            hit: i32::MAX,
            damage: i32::MAX,
        };
        assert_eq!(oversized_weapon.worth(), Err(Overflow));
    }
}
