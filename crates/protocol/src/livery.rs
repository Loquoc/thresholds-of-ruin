//! Public appearance vocabulary. A dotted child of a base asset carries only
//! visible colors, finish and emblem. It has no owner, faction or preset key.
//! Older renderers resolve the base through ordinary asset prefix fallback.
use serde::{Deserialize, Serialize};
use std::fmt::Write;

pub const GUARD: &str = "creature.humanoid.human.sentinel";
pub const SHIELD: &str = "item.armor.shield";
const TAG: &str = ".liv1-";

/// Only body art and equippable item families can carry an optional finish.
/// A second tag would make provenance ambiguous after capture.
fn eligible(base: &str) -> bool {
    let mut components = base.split('.');
    let family = match components.next() {
        Some("creature") => base.contains('.'),
        Some("item") => match components.next() {
            Some("armor" | "weapon" | "tool" | "focus" | "jewelry") => true,
            Some("writing") => components.next() == Some("spellbook"),
            Some("container") => components.next() == Some("pouch"),
            _ => false,
        },
        _ => false,
    };
    family
        && !base.contains(TAG)
        && components.all(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Metal {
    DarkSteel,
    PolishedSteel,
    Bronze,
    Iron,
    SilveredSteel,
    BlackenedSteel,
    WeatheredIron,
    AgedBronze,
    FrostedSteel,
}
impl Metal {
    pub const ALL: [Self; 9] = [
        Self::DarkSteel,
        Self::PolishedSteel,
        Self::Bronze,
        Self::Iron,
        Self::SilveredSteel,
        Self::BlackenedSteel,
        Self::WeatheredIron,
        Self::AgedBronze,
        Self::FrostedSteel,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::DarkSteel => "dark steel",
            Self::PolishedSteel => "polished steel",
            Self::Bronze => "bronze",
            Self::Iron => "iron",
            Self::SilveredSteel => "silvered steel",
            Self::BlackenedSteel => "blackened steel",
            Self::WeatheredIron => "weathered iron",
            Self::AgedBronze => "aged bronze",
            Self::FrostedSteel => "frosted steel",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Emblem {
    Lion,
    FleurDeLis,
    OakLeaf,
    Crown,
    Sun,
    Star,
    Raven,
    Anvil,
    Antlers,
    Snowflake,
}
impl Emblem {
    pub const ALL: [Self; 10] = [
        Self::Lion,
        Self::FleurDeLis,
        Self::OakLeaf,
        Self::Crown,
        Self::Sun,
        Self::Star,
        Self::Raven,
        Self::Anvil,
        Self::Antlers,
        Self::Snowflake,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Lion => "lion",
            Self::FleurDeLis => "fleur-de-lis",
            Self::OakLeaf => "oak leaf",
            Self::Crown => "crown",
            Self::Sun => "sun",
            Self::Star => "star",
            Self::Raven => "raven",
            Self::Anvil => "anvil",
            Self::Antlers => "antlers",
            Self::Snowflake => "snowflake",
        }
    }
    pub fn symbol(self) -> char {
        match self {
            Self::Lion => 'L',
            Self::FleurDeLis => 'F',
            Self::OakLeaf => 'O',
            Self::Crown => 'C',
            Self::Sun => 'S',
            Self::Star => '*',
            Self::Raven => 'R',
            Self::Anvil => 'A',
            Self::Antlers => 'Y',
            Self::Snowflake => '#',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgb(pub [u8; 3]);
impl Rgb {
    pub const fn hex(n: u32) -> Self {
        Self([(n >> 16) as u8, (n >> 8) as u8, n as u8])
    }
    pub fn description(self) -> &'static str {
        let [r, g, b] = self.0;
        let n = u32::from_be_bytes([0, r, g, b]);
        match n {
            0xaa162c => "crimson",
            0x201d23 => "black",
            0xefbf56 => "gold",
            0x224aa7 => "royal blue",
            0xfaf8ee => "white",
            0xd7e0e8 => "silver",
            0x814427 => "chestnut",
            0x215637 => "forest green",
            0xeee1bd => "cream",
            0xc59849 => "brass",
            0x60351f => "brown",
            0x552269 => "deep purple",
            0xf5ead2 => "ivory",
            0x602538 => "burgundy",
            0xf2b515 => "golden yellow",
            0x40281c => "dark brown",
            0xf8f7ef => "white",
            0x91b6df => "pale blue",
            0x676970 => "gray",
            0x1e1d24 => "black",
            0xad212e => "deep red",
            0xcd7540 => "copper",
            0xd75016 => "burnt orange",
            0x343136 => "charcoal",
            0x904225 => "russet",
            0xb77c2c => "ochre",
            0x626336 => "olive",
            0xf2dfb9 => "bone",
            0xb78452 => "tan",
            0x008e9f => "turquoise",
            0x192944 => "navy",
            _ if r.max(g).max(b) - r.min(g).min(b) < 24 => match r {
                0..=50 => "black",
                210.. => "white",
                _ => "gray",
            },
            _ if b > r && b > g => {
                if r > g {
                    "purple"
                } else {
                    "blue"
                }
            }
            _ if g > r => {
                if b > r {
                    "teal"
                } else {
                    "green"
                }
            }
            _ if b > g => "pink",
            _ if g > r / 2 => "orange",
            _ => "red",
        }
    }
}

/// Only slots present in both the surface recipe and this value participate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Livery {
    pub primary: Option<Rgb>,
    pub secondary: Option<Rgb>,
    pub metal: Option<Metal>,
    pub trim: Option<Rgb>,
    pub leather: Option<Rgb>,
    pub emblem: Option<Emblem>,
}

impl Livery {
    const fn full(p: u32, s: u32, m: Metal, t: u32, l: u32, e: Emblem) -> Self {
        Self {
            primary: Some(Rgb::hex(p)),
            secondary: Some(Rgb::hex(s)),
            metal: Some(m),
            trim: Some(Rgb::hex(t)),
            leather: Some(Rgb::hex(l)),
            emblem: Some(e),
        }
    }
    pub const CRIMSON: Self = Self::full(
        0xaa162c,
        0x201d23,
        Metal::DarkSteel,
        0xefbf56,
        0x201d23,
        Emblem::Lion,
    );
    pub const ROYAL: Self = Self::full(
        0x224aa7,
        0xfaf8ee,
        Metal::PolishedSteel,
        0xd7e0e8,
        0x814427,
        Emblem::FleurDeLis,
    );
    pub const VERDANT: Self = Self::full(
        0x215637,
        0xeee1bd,
        Metal::Bronze,
        0xc59849,
        0x60351f,
        Emblem::OakLeaf,
    );
    pub const IMPERIAL: Self = Self::full(
        0x552269,
        0xf5ead2,
        Metal::PolishedSteel,
        0xefbf56,
        0x602538,
        Emblem::Crown,
    );
    pub const SOLAR: Self = Self::full(
        0xf2b515,
        0x201d23,
        Metal::Iron,
        0xc59849,
        0x40281c,
        Emblem::Sun,
    );
    pub const ARGENT: Self = Self::full(
        0xf8f7ef,
        0x91b6df,
        Metal::SilveredSteel,
        0xd7e0e8,
        0x676970,
        Emblem::Star,
    );
    pub const OBSIDIAN: Self = Self::full(
        0x1e1d24,
        0xad212e,
        Metal::BlackenedSteel,
        0xcd7540,
        0x201d23,
        Emblem::Raven,
    );
    pub const EMBER: Self = Self::full(
        0xd75016,
        0x343136,
        Metal::WeatheredIron,
        0xcd7540,
        0x904225,
        Emblem::Anvil,
    );
    pub const EARTHEN: Self = Self::full(
        0xb77c2c,
        0x626336,
        Metal::AgedBronze,
        0xf2dfb9,
        0xb78452,
        Emblem::Antlers,
    );
    pub const GLACIAL: Self = Self::full(
        0x008e9f,
        0xfaf8ee,
        Metal::FrostedSteel,
        0xd7e0e8,
        0x192944,
        Emblem::Snowflake,
    );
    pub const PRESETS: [(&'static str, Self); 10] = [
        ("crimson", Self::CRIMSON),
        ("royal", Self::ROYAL),
        ("verdant", Self::VERDANT),
        ("imperial", Self::IMPERIAL),
        ("solar", Self::SOLAR),
        ("argent", Self::ARGENT),
        ("obsidian", Self::OBSIDIAN),
        ("ember", Self::EMBER),
        ("earthen", Self::EARTHEN),
        ("glacial", Self::GLACIAL),
    ];

    pub fn overlay(self, over: Self) -> Self {
        Self {
            primary: over.primary.or(self.primary),
            secondary: over.secondary.or(self.secondary),
            metal: over.metal.or(self.metal),
            trim: over.trim.or(self.trim),
            leather: over.leather.or(self.leather),
            emblem: over.emblem.or(self.emblem),
        }
    }

    pub fn description(self) -> String {
        let mut text = self
            .primary
            .map(Rgb::description)
            .unwrap_or("decorated")
            .to_owned();
        if let Some(mark) = self.emblem {
            let article = match mark {
                Emblem::OakLeaf | Emblem::Anvil => "an",
                Emblem::Antlers => "",
                _ => "a",
            };
            if article.is_empty() {
                text.push_str(" with ");
            } else {
                write!(text, " with {article} ").unwrap();
            }
            text.push_str(mark.name());
        }
        text
    }

    /// Six positional slots. A zero denotes an unused slot, distinct from
    /// six-digit black. Codes follow the published ALL tables (one-based).
    pub fn asset(self, base: &str) -> Option<String> {
        if base.len() > 80 || !eligible(base) || self == Self::default() {
            return None;
        }
        let mut out = String::with_capacity(base.len() + 40);
        out.push_str(base);
        out.push_str(TAG);
        let rgb = |out: &mut String, c: Option<Rgb>| match c {
            Some(Rgb([r, g, b])) => write!(out, "{r:02x}{g:02x}{b:02x}").unwrap(),
            None => out.push('0'),
        };
        rgb(&mut out, self.primary);
        out.push('-');
        rgb(&mut out, self.secondary);
        write!(out, "-{}-", self.metal.map_or(0, |m| m as u8 + 1)).unwrap();
        rgb(&mut out, self.trim);
        out.push('-');
        rgb(&mut out, self.leather);
        write!(out, "-{}", self.emblem.map_or(0, |m| m as u8 + 1)).unwrap();
        (out.len() <= 80).then_some(out)
    }

    pub fn from_asset(asset: &str) -> Option<Self> {
        Self::split_asset(asset).map(|(_, finish)| finish)
    }

    /// Recover both the authored shape and its visible finish.
    pub fn split_asset(asset: &str) -> Option<(&str, Self)> {
        let (base, fields) = asset.split_once(TAG)?;
        if asset.len() > 80 || !eligible(base) {
            return None;
        }
        let rgb = |s: &str| match s {
            "0" => Some(None),
            _ if s.len() == 6
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) =>
            {
                Some(Some(Rgb::hex(u32::from_str_radix(s, 16).ok()?)))
            }
            _ => None,
        };
        fn code<T: Copy>(s: &str, table: &[T]) -> Option<Option<T>> {
            if s == "0" {
                return Some(None);
            }
            if s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            Some(Some(*table.get(s.parse::<usize>().ok()?.checked_sub(1)?)?))
        }
        let mut f = fields.split('-');
        let value = Self {
            primary: rgb(f.next()?)?,
            secondary: rgb(f.next()?)?,
            metal: code(f.next()?, &Metal::ALL)?,
            trim: rgb(f.next()?)?,
            leather: rgb(f.next()?)?,
            emblem: code(f.next()?, &Emblem::ALL)?,
        };
        (f.next().is_none() && value != Self::default()).then_some((base, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn livery_assets_are_bounded_public_and_distinct() {
        let mut symbols = std::collections::BTreeSet::new();
        for (_, livery) in Livery::PRESETS {
            assert!(symbols.insert(livery.emblem.unwrap().symbol()));
            for base in [GUARD, SHIELD] {
                let id = livery.asset(base).unwrap();
                assert!(id.len() <= 80);
                assert_eq!(Livery::from_asset(&id), Some(livery));
            }
        }
        assert_eq!(
            Livery::CRIMSON.asset(SHIELD).unwrap(),
            "item.armor.shield.liv1-aa162c-201d23-1-efbf56-201d23-1"
        );
        assert_eq!(
            Livery::ROYAL.description(),
            "royal blue with a fleur-de-lis"
        );
    }
    #[test]
    fn partial_finish_preserves_black_and_rejects_ambiguous_or_unrelated_assets() {
        let dye = Livery {
            primary: Some(Rgb([0; 3])),
            ..Default::default()
        };
        assert_eq!(Livery::from_asset(&dye.asset(GUARD).unwrap()), Some(dye));
        assert_eq!(Livery::ROYAL.overlay(dye).emblem, Some(Emblem::FleurDeLis));
        for base in [
            "item.weapon.sword",
            "item.armor.cloak.robe",
            "item.focus.staff.oak",
            "item.focus.wand.gold",
            "item.jewelry.ring.ruby",
            "item.jewelry.amulet",
            "item.writing.spellbook",
            "item.container.pouch",
            "creature.monstrous-humanoid.equine.centaur",
            "creature.humanoid.human.scout",
            "creature.undead.incorporeal.ghost.chapel",
        ] {
            let asset = dye.asset(base).unwrap();
            assert_eq!(Livery::from_asset(&asset), Some(dye));
            assert!(dye.asset(&asset).is_none());
        }
        for base in [
            "item.consumable.potion.amber",
            "item.remains.corpse",
            "item.writing.scroll.vel-mor",
            "item.container.chest",
            "item.weaponry",
            "item.weapon.",
            "item.armor..plate",
            "item.weapon.Æ",
            "terrain.cave",
        ] {
            assert!(dye.asset(base).is_none(), "{base}");
            assert!(Livery::from_asset(&format!("{base}{TAG}ffffff-0-0-0-0-1")).is_none());
        }
        assert!(Livery::ROYAL
            .asset(&format!("item.weapon.{}", "a".repeat(60)))
            .is_none());
        for suffix in [
            "0-0-0-0-0-0",
            "0-0-0-0-0-01",
            "ffffff-0-0-0-0-11",
            "0-0-10-0-0-1",
            "0-0-0-0-0-1-extra",
            "0-0-0-0-0",
            "aaaaaz-0-0-0-0-1",
        ] {
            assert!(Livery::from_asset(&format!("{GUARD}{TAG}{suffix}")).is_none());
        }
    }
}
