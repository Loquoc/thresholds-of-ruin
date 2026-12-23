//! Rogue 5.4 prices keyed by this scenario's stable item identities.
//! Keep numbers keyed by stable content identity and original appearance asset,
//! not displayed names or class guesses. Formula input stays frozen.
use super::appraisal::Appraisal;

#[derive(Clone, Copy)]
enum Rule {
    Food,
    Weapon(u32),
    Armor(u32, i32),
    Consumable(u32),
    Ring(u32, bool),
    Device(u32),
    Amulet,
    AlreadyGold,
    Unpriced,
}

fn rule(identity: &str) -> Option<Rule> {
    use Rule::*;
    Some(match identity {
        "item.amulet.amulet-of-yendor" => Amulet,
        "item.coin.gold" => AlreadyGold,
        "item.food.fruit" | "item.food.ration" => Food,
        "item.misc.clean-bandage" | "item.tool.torch" => Unpriced,
        "item.armor.banded-mail" => Armor(90, 4),
        "item.armor.chain-mail" => Armor(75, 5),
        "item.armor.leather-armor" => Armor(20, 8),
        "item.armor.plate-mail" => Armor(150, 3),
        "item.armor.ring-mail" => Armor(25, 7),
        "item.armor.scale-mail" => Armor(30, 6),
        "item.armor.splint-mail" => Armor(80, 4),
        "item.armor.studded-leather" => Armor(20, 7),
        "item.potion.blindness" => Consumable(5),
        "item.potion.confusion" => Consumable(5),
        "item.potion.extra-healing" => Consumable(200),
        "item.potion.gain-strength" => Consumable(150),
        "item.potion.hallucination" => Consumable(5),
        "item.potion.haste" => Consumable(190),
        "item.potion.healing" => Consumable(130),
        "item.potion.levitation" => Consumable(75),
        "item.potion.magic-detection" => Consumable(105),
        "item.potion.monster-detection" => Consumable(130),
        "item.potion.poison" => Consumable(5),
        "item.potion.raise-level" => Consumable(250),
        "item.potion.restore-strength" => Consumable(130),
        "item.potion.see-invisible" => Consumable(100),
        "item.ring.ring-add-strength" => Ring(400, true),
        "item.ring.ring-adornment" => Ring(10, false),
        "item.ring.ring-aggravation" => Ring(10, false),
        "item.ring.ring-dexterity" => Ring(440, true),
        "item.ring.ring-increase-damage" => Ring(400, true),
        "item.ring.ring-maintain-armor" => Ring(380, false),
        "item.ring.ring-protection" => Ring(400, true),
        "item.ring.ring-regeneration" => Ring(460, false),
        "item.ring.ring-searching" => Ring(420, false),
        "item.ring.ring-see-invisible" => Ring(310, false),
        "item.ring.ring-slow-digestion" => Ring(240, false),
        "item.ring.ring-stealth" => Ring(470, false),
        "item.ring.ring-sustain-strength" => Ring(280, false),
        "item.ring.ring-teleportation" => Ring(30, false),
        "item.scroll.aggravate-monster" => Consumable(20),
        "item.scroll.create-monster" => Consumable(75),
        "item.scroll.enchant-armor" => Consumable(160),
        "item.scroll.enchant-weapon" => Consumable(150),
        "item.scroll.food-detection" => Consumable(60),
        "item.scroll.hold-monster" => Consumable(180),
        "item.scroll.identify-armor" => Consumable(100),
        "item.scroll.identify-potion" => Consumable(80),
        "item.scroll.identify-scroll" => Consumable(80),
        "item.scroll.identify-wand" => Consumable(115),
        "item.scroll.identify-weapon" => Consumable(80),
        "item.scroll.magic-mapping" => Consumable(150),
        "item.scroll.monster-confusion" => Consumable(140),
        "item.scroll.protect-armor" => Consumable(250),
        "item.scroll.remove-curse" => Consumable(105),
        "item.scroll.scare-monster" => Consumable(200),
        "item.scroll.sleep" => Consumable(5),
        "item.scroll.teleportation" => Consumable(165),
        "item.wand.wand-cancellation" => Device(280),
        "item.wand.wand-cold" => Device(330),
        "item.wand.wand-drain-life" => Device(300),
        "item.wand.wand-fire" => Device(330),
        "item.wand.wand-haste" => Device(5),
        "item.wand.wand-invisibility" => Device(5),
        "item.wand.wand-light" => Device(250),
        "item.wand.wand-lightning" => Device(330),
        "item.wand.wand-magic-missile" => Device(170),
        "item.wand.wand-nothing" => Device(5),
        "item.wand.wand-polymorph" => Device(310),
        "item.wand.wand-slow" => Device(350),
        "item.wand.wand-teleport-away" => Device(340),
        "item.wand.wand-teleport-to" => Device(50),
        "item.weapon.arrow" => Weapon(1),
        "item.weapon.dagger" => Weapon(3),
        "item.weapon.dart" => Weapon(2),
        "item.weapon.long-sword" => Weapon(15),
        "item.weapon.mace" => Weapon(8),
        "item.weapon.shortbow" => Weapon(15),
        "item.weapon.shuriken" => Weapon(5),
        "item.weapon.spear" => Weapon(5),
        "item.weapon.two-handed-sword" => Weapon(75),
        _ => return None,
    })
}

// Legacy ring base includes a seeded appearance's gemstone price. These
// values cover exact matches. The four TOR-only stones use a zero
// gemstone premium: they still receive the ring's identity price and discount.
fn stone_value(asset: &str) -> Option<u32> {
    Some(match asset {
        "item.jewelry.ring.agate" => 25,
        "item.jewelry.ring.amethyst" | "item.jewelry.ring.garnet" => 50,
        "item.jewelry.ring.diamond" | "item.jewelry.ring.emerald" => 300,
        "item.jewelry.ring.jade" => 150,
        "item.jewelry.ring.opal" => 200,
        "item.jewelry.ring.ruby" => 350,
        "item.jewelry.ring.sapphire" => 285,
        "item.jewelry.ring.topaz" => 60,
        "item.jewelry.ring.bronze"
        | "item.jewelry.ring.coral"
        | "item.jewelry.ring.ivory"
        | "item.jewelry.ring.quartz" => 0,
        _ => return None,
    })
}

#[derive(Clone, Copy, Default)]
pub(super) struct FrozenFacts<'a> {
    pub units: u64,
    pub appearance_asset: &'a str,
    pub identity_known: bool,
    pub instance_known: bool,
    pub hit_enchantment: i32,
    pub damage_enchantment: i32,
    pub effective_armor: Option<u32>,
    pub ring_potency: i32,
    pub charges: Option<u16>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum AppraisalInputError {
    UnmappedIdentity,
    UnmappedRingAppearance,
    MissingArmor,
    MissingCharges,
}

pub(super) fn row(
    identity: &str,
    facts: FrozenFacts<'_>,
) -> Result<Option<Appraisal>, AppraisalInputError> {
    use AppraisalInputError::*;
    let row = match rule(identity).ok_or(UnmappedIdentity)? {
        Rule::Food => Appraisal::Food { units: facts.units },
        Rule::Weapon(base) => Appraisal::Weapon {
            base,
            units: facts.units,
            hit: facts.hit_enchantment,
            damage: facts.damage_enchantment,
        },
        Rule::Armor(base, original_class) => Appraisal::Armor {
            base,
            original_class,
            effective_class: 9 - i32::try_from(facts.effective_armor.ok_or(MissingArmor)?)
                .map_err(|_| MissingArmor)?,
        },
        Rule::Consumable(base) => Appraisal::Consumable {
            base,
            units: facts.units,
            identity_known: facts.identity_known,
        },
        Rule::Ring(base, has_bonus) => {
            // The historical weak/negative adjustable ring price replaces
            // the complete base (including the stone). No appearance input
            // is relevant in that branch.
            let stone = if has_bonus && facts.ring_potency <= 0 {
                0
            } else {
                stone_value(facts.appearance_asset).ok_or(UnmappedRingAppearance)?
            };
            Appraisal::Ring {
                base: base + stone,
                adjustable_bonus: has_bonus.then_some(facts.ring_potency),
                instance_known: facts.instance_known,
            }
        }
        Rule::Device(base) => Appraisal::Device {
            base,
            charges: facts.charges.ok_or(MissingCharges)?,
            instance_known: facts.instance_known,
        },
        Rule::Amulet => Appraisal::Amulet,
        Rule::AlreadyGold => return Ok(None),
        Rule::Unpriced => Appraisal::Unpriced,
    };
    Ok(Some(row))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn authored_catalog() -> toml::Table {
        toml::from_str(include_str!("../../../scenarios/rogue/catalog/items.toml")).unwrap()
    }

    fn assert_price(identity: &str, facts: FrozenFacts<'_>, expected: u64) {
        assert_eq!(row(identity, facts).unwrap().unwrap().worth(), Ok(expected));
    }

    #[test]
    fn catalog_uses_explicit_stable_identities() {
        let mut identities = std::collections::BTreeSet::new();
        let catalog = authored_catalog();
        for item in catalog["items"].as_table().unwrap().values() {
            let identity = item["identity"].as_str().unwrap();
            identities.insert(identity);
            assert!(rule(identity).is_some(), "{identity} is not covered");
        }
        assert_eq!(identities.len(), 83);
        assert_eq!(row("item.coin.gold", FrozenFacts::default()), Ok(None));
        assert_price("item.misc.clean-bandage", FrozenFacts::default(), 0);
        assert_price("item.tool.torch", FrozenFacts::default(), 0);
        assert_eq!(
            row("item.weapon.rogue-sword", FrozenFacts::default()),
            Err(AppraisalInputError::UnmappedIdentity)
        );
    }

    #[test]
    fn ring_gem_prices_are_per_game_and_discount_is_per_instance() {
        let mut facts = FrozenFacts {
            units: 1,
            appearance_asset: "item.jewelry.ring.diamond",
            identity_known: true,
            instance_known: false,
            ring_potency: 1,
            ..FrozenFacts::default()
        };
        assert_price("item.ring.ring-protection", facts, 400);
        facts.appearance_asset = "item.jewelry.ring.agate";
        assert_price("item.ring.ring-protection", facts, 262);
        facts.instance_known = true;
        assert_price("item.ring.ring-protection", facts, 525);
        facts.appearance_asset = "item.jewelry.ring.quartz";
        assert_price("item.ring.ring-protection", facts, 500);
        assert_eq!(
            row(
                "item.ring.ring-protection",
                FrozenFacts {
                    appearance_asset: "item.jewelry.ring.imaginary",
                    ..facts
                }
            ),
            Err(AppraisalInputError::UnmappedRingAppearance)
        );
        facts.ring_potency = -1;
        assert_price("item.ring.ring-protection", facts, 10);
    }

    #[test]
    fn all_authored_ring_combinations_can_be_appraised_once() {
        let catalog = authored_catalog();
        let identities: std::collections::BTreeSet<_> = catalog["items"]
            .as_table()
            .unwrap()
            .values()
            .filter_map(|item| item["identity"].as_str())
            .filter(|identity| identity.starts_with("item.ring."))
            .collect();
        let assets: std::collections::BTreeSet<_> = catalog["appearance_pools"]["rogue.rings"]
            ["appearances"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["asset"].as_str().unwrap())
            .collect();
        assert_eq!((identities.len(), assets.len()), (14, 14));
        for identity in identities {
            for &appearance_asset in &assets {
                for ring_potency in [-1, 0, 2] {
                    let mut facts = FrozenFacts {
                        units: 1,
                        appearance_asset,
                        ring_potency,
                        ..FrozenFacts::default()
                    };
                    let unknown = row(identity, facts).unwrap().unwrap().worth().unwrap();
                    facts.instance_known = true;
                    let known = row(identity, facts).unwrap().unwrap().worth().unwrap();
                    assert!(
                        known > 0 && unknown == known / 2,
                        "{identity} {appearance_asset}"
                    );
                }
            }
        }
        for (identity, appearance_asset, base) in [
            ("item.ring.ring-aggravation", "item.jewelry.ring.coral", 10),
            (
                "item.ring.ring-teleportation",
                "item.jewelry.ring.bronze",
                30,
            ),
            ("item.ring.ring-adornment", "item.jewelry.ring.ivory", 10),
            (
                "item.ring.ring-slow-digestion",
                "item.jewelry.ring.quartz",
                240,
            ),
        ] {
            let facts = FrozenFacts {
                units: 1,
                appearance_asset,
                ..FrozenFacts::default()
            };
            assert_price(identity, facts, base / 2);
            assert_price(
                identity,
                FrozenFacts {
                    instance_known: true,
                    ..facts
                },
                base,
            );
        }
    }

    #[test]
    fn device_and_consumable_discounts_use_different_knowledge() {
        let mut facts = FrozenFacts {
            units: 3,
            charges: Some(0),
            identity_known: true,
            ..FrozenFacts::default()
        };
        assert_price("item.potion.healing", facts, 390);
        assert_price("item.wand.wand-haste", facts, 2);
        facts.instance_known = true;
        assert_price("item.wand.wand-haste", facts, 5);
        facts.identity_known = false;
        assert_price("item.potion.healing", facts, 195);
        facts.charges = None;
        assert_eq!(
            row("item.wand.wand-haste", facts),
            Err(AppraisalInputError::MissingCharges)
        );
    }

    #[test]
    fn current_armor_effectiveness_and_large_owned_numbers_do_not_truncate() {
        let mut facts = FrozenFacts {
            effective_armor: Some(3),
            ..FrozenFacts::default()
        };
        assert_price("item.armor.ring-mail", facts, 335);
        facts.effective_armor = Some(0);
        assert_price("item.armor.ring-mail", facts, 5);
        let large = FrozenFacts {
            units: u64::from(u32::MAX) + 1,
            hit_enchantment: 70_000,
            ..FrozenFacts::default()
        };
        assert_price("item.weapon.arrow", large, 4_295_177_296);
    }
}
