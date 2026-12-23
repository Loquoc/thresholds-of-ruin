//! Small, built-in presentation vocabulary shared by clients.
//!
//! These are cosmetic defaults, not rules or scenario overrides. Assets resolve
//! only through the connection's current palette. Disclosed names remain the
//! authority for identity and commands; nouns are for otherwise unnamed things.
use std::sync::OnceLock;

use crate::{AssetTable, Palette};

/// A keyed English noun message with explicit grammatical forms. The stable
/// key identifies the whole group for a future locale; assets are never prose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NounForms {
    pub message_key: &'static str,
    pub singular: &'static str,
    pub plural: &'static str,
    pub indefinite: &'static str,
}

/// A client's cosmetic ASCII default. It never determines a gameplay fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AsciiAppearance {
    pub glyph: char,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub noun: NounForms,
    pub ascii: AsciiAppearance,
}

/// The vocabulary rows, one per asset: singular, plural and indefinite noun
/// forms, then the ASCII glyph and colour. Every message key is
/// `presentation.<asset>.noun`, so keys cannot drift from their assets.
macro_rules! vocabulary_rows {
    ($($asset:literal => $singular:literal, $plural:literal, $indefinite:literal, $glyph:literal, $color:literal;)*) => {
        [$((
            $asset,
            Presentation {
                noun: NounForms {
                    message_key: concat!("presentation.", $asset, ".noun"),
                    singular: $singular,
                    plural: $plural,
                    indefinite: $indefinite,
                },
                ascii: AsciiAppearance { glyph: $glyph, color: $color },
            },
        )),*]
    };
}

/// Version-one common entries. Dotted-prefix inheritance uses `AssetTable`;
/// scenario-specific client overrides and appearance traits are not implemented.
pub fn vocabulary() -> &'static AssetTable<Presentation> {
    static TABLE: OnceLock<AssetTable<Presentation>> = OnceLock::new();
    TABLE.get_or_init(|| {
        AssetTable::new(vocabulary_rows! {
            "terrain.floor" => "flagstone", "flagstones", "flagstone", '.', 0x7890a2;
            "terrain.floor.cave" => "packed earth", "packed earth", "packed earth", '.', 0xa58f6c;
            "terrain.floor.marble" => "polished marble", "polished marble", "polished marble", '.', 0xc9cbd4;
            "terrain.wall" => "dressed stone", "dressed stone", "dressed stone", '#', 0x7890a2;
            "terrain.wall.cave" => "rough cave rock", "rough cave rock", "rough cave rock", '#', 0xa58f6c;
            "terrain.wall.marble" => "polished marble", "polished marble", "polished marble", '#', 0xc9cbd4;
            "terrain.door" => "door", "doors", "a door", '+', 0xc9a46a;
            "creature" => "creature", "creatures", "a creature", '&', 0xef958c;
            "creature.aberration" => "aberration", "aberrations", "an aberration", '&', 0xb0579c;
            "creature.aberration.appendage" => "appendage", "appendages", "an appendage", 't', 0x81983a;
            "creature.aberration.appendage.tentacle" => "tentacle", "tentacles", "a tentacle", 't', 0x81983a;
            "creature.aberration.arachnid" => "spider-like aberration", "spider-like aberrations", "a spider-like aberration", 'D', 0x995333;
            "creature.aberration.arachnid.drider" => "drider", "driders", "a drider", 'D', 0x995333;
            "creature.aberration.mimic" => "mimic", "mimics", "a mimic", 'X', 0xae8f6d;
            "creature.aberration.mimic.xeroc" => "xeroc", "xerocs", "a xeroc", 'X', 0xae8f6d;
            "creature.aberration.ocular" => "floating eye", "floating eyes", "a floating eye", 'E', 0xd9578c;
            "creature.aberration.ocular.magic-eye" => "magic eye", "magic eyes", "a magic eye", 'E', 0xd9578c;
            "creature.aberration.rust" => "rust beast", "rust beasts", "a rust beast", 'A', 0x7fd4f0;
            "creature.aberration.rust.aquator" => "aquator", "aquators", "an aquator", 'A', 0x7fd4f0;
            "creature.animal" => "animal", "animals", "an animal", 'a', 0xa58f6c;
            "creature.animal.bat" => "bat", "bats", "a bat", 'B', 0xa58f6c;
            "creature.animal.bat.common" => "bat", "bats", "a bat", 'B', 0xa58f6c;
            "creature.animal.bird" => "bird", "birds", "a bird", 'B', 0xf2c14e;
            "creature.animal.bird.common" => "bird", "birds", "a bird", 'B', 0xf2c14e;
            "creature.animal.bird.emu" => "emu", "emus", "an emu", 'E', 0xa58f6c;
            "creature.animal.bird.kestrel" => "kestrel", "kestrels", "a kestrel", 'K', 0xc9a46a;
            "creature.animal.equine" => "horse-like beast", "horse-like beasts", "a horse-like beast", 'u', 0xa58f6c;
            "creature.animal.equine.horse" => "horse", "horses", "a horse", 'u', 0xa58f6c;
            "creature.animal.equine.quagga" => "quagga", "quaggas", "a quagga", 'Q', 0xa58f6c;
            "creature.animal.rodent" => "rodent", "rodents", "a rodent", 'r', 0xa58f6c;
            "creature.animal.rodent.rat" => "rat", "rats", "a rat", 'r', 0xa58f6c;
            "creature.animal.serpent" => "serpent", "serpents", "a serpent", 'S', 0xa6e07a;
            "creature.animal.serpent.common" => "serpent", "serpents", "a serpent", 'S', 0xa6e07a;
            "creature.animal.serpent.rattlesnake" => "rattlesnake", "rattlesnakes", "a rattlesnake", 'R', 0xf2c14e;
            "creature.animal.serpent.snake" => "snake", "snakes", "a snake", 'S', 0xa6e07a;
            "creature.construct" => "construct", "constructs", "a construct", 'C', 0xb3aaa1;
            "creature.construct.colossus" => "colossus", "colossi", "a colossus", 'C', 0xb99974;
            "creature.construct.colossus.magic" => "magic colossus", "magic colossi", "a magic colossus", 'C', 0xb99974;
            "creature.construct.guardian" => "guardian", "guardians", "a guardian", 'G', 0xb3aaa1;
            "creature.construct.guardian.stone" => "stone guardian", "stone guardians", "a stone guardian", 'G', 0xb3aaa1;
            "creature.dragon" => "dragon", "dragons", "a dragon", 'D', 0xf09b5b;
            "creature.dragon.fantastic" => "fantastic dragon", "fantastic dragons", "a fantastic dragon", 'J', 0xd98cf0;
            "creature.dragon.fantastic.jabberwock" => "jabberwock", "jabberwocks", "a jabberwock", 'J', 0xd98cf0;
            "creature.dragon.true" => "dragon", "dragons", "a dragon", 'D', 0xf09b5b;
            "creature.dragon.true.adult" => "dragon", "dragons", "a dragon", 'D', 0xf09b5b;
            "creature.dragon.true.whelp" => "dragon whelp", "dragon whelps", "a dragon whelp", 'd', 0xf58438;
            "creature.elemental" => "elemental", "elementals", "an elemental", 'E', 0x7fd4f0;
            "creature.elemental.cold" => "frost elemental", "frost elementals", "a frost elemental", 'I', 0x8cbafa;
            "creature.elemental.cold.ice-monster" => "ice creature", "ice creatures", "an ice creature", 'I', 0x8cbafa;
            "creature.elemental.fire" => "fire elemental", "fire elementals", "a fire elemental", 'E', 0xf09b5b;
            "creature.elemental.fire.ember" => "ember wisp", "ember wisps", "an ember wisp", 'E', 0xf09b5b;
            "creature.fey" => "fey creature", "fey creatures", "a fey creature", 'f', 0x67d8bd;
            "creature.fey.spirit" => "nature spirit", "nature spirits", "a nature spirit", 'N', 0xf2a8c1;
            "creature.fey.spirit.nymph" => "nymph", "nymphs", "a nymph", 'N', 0xf2a8c1;
            "creature.fey.sprite" => "sprite", "sprites", "a sprite", 'f', 0xb6da69;
            "creature.fey.sprite.fairy" => "fairy", "fairies", "a fairy", 'f', 0xb6da69;
            "creature.fey.sprite.leprechaun" => "leprechaun", "leprechauns", "a leprechaun", 'L', 0x67d8bd;
            "creature.giant" => "giant", "giants", "a giant", 'G', 0xd68243;
            "creature.giant.troll" => "troll", "trolls", "a troll", 'T', 0xa6e07a;
            "creature.giant.troll.common" => "troll", "trolls", "a troll", 'T', 0xa6e07a;
            "creature.giant.true" => "giant", "giants", "a giant", 'G', 0xd68243;
            "creature.giant.true.common" => "giant", "giants", "a giant", 'G', 0xd68243;
            "creature.humanoid" => "humanoid", "humanoids", "a humanoid", '@', 0xef958c;
            "creature.humanoid.elf" => "elf", "elves", "an elf", 'e', 0xb5a49c;
            "creature.humanoid.elf.dark-elf" => "dark elf", "dark elves", "a dark elf", 'e', 0xb5a49c;
            "creature.humanoid.goblinoid" => "goblinoid", "goblinoids", "a goblinoid", 'o', 0xa6e07a;
            "creature.humanoid.goblinoid.goblin" => "goblin", "goblins", "a goblin", 'g', 0x95bc42;
            "creature.humanoid.goblinoid.hobgoblin" => "hobgoblin", "hobgoblins", "a hobgoblin", 'H', 0xef958c;
            "creature.humanoid.human" => "human", "humans", "a human", '@', 0x67d8bd;
            "creature.humanoid.human.common" => "human", "humans", "a human", '@', 0x67d8bd;
            "creature.humanoid.human.delver" => "delver", "delvers", "a delver", '@', 0x67d8bd;
            "creature.humanoid.human.mage" => "mage", "mages", "a mage", '@', 0xb58ade;
            "creature.humanoid.human.mage.red" => "red mage", "red mages", "a red mage", '@', 0xd95a50;
            "creature.humanoid.human.scout" => "scout", "scouts", "a scout", '@', 0x75b584;
            "creature.humanoid.human.sentinel" => "sentinel", "sentinels", "a sentinel", '@', 0xa8bfd8;
            "creature.humanoid.human.sentinel.blue" => "blue sentinel", "blue sentinels", "a blue sentinel", '@', 0x5c8ad9;
            "creature.humanoid.human.sentinel.red" => "red sentinel", "red sentinels", "a red sentinel", '@', 0xd95a50;
            "creature.humanoid.human.warrior" => "warrior", "warriors", "a warrior", '@', 0x67d8bd;
            "creature.humanoid.orc" => "orc", "orcs", "an orc", 'O', 0xa6e07a;
            "creature.humanoid.orc.common" => "orc", "orcs", "an orc", 'O', 0xa6e07a;
            "creature.humanoid.person" => "humanoid", "humanoids", "a humanoid", '@', 0xef958c;
            "creature.humanoid.person.common" => "humanoid", "humanoids", "a humanoid", '@', 0xef958c;
            "creature.magical-beast" => "magical beast", "magical beasts", "a magical beast", 'u', 0xc9cbd4;
            "creature.magical-beast.avian" => "winged beast", "winged beasts", "a winged beast", 'G', 0xd9c77a;
            "creature.magical-beast.avian.griffin" => "griffin", "griffins", "a griffin", 'G', 0xd9c77a;
            "creature.magical-beast.equine" => "enchanted steed", "enchanted steeds", "an enchanted steed", 'u', 0xc9cbd4;
            "creature.magical-beast.equine.unicorn" => "unicorn", "unicorns", "a unicorn", 'u', 0xc9cbd4;
            "creature.magical-beast.equine.unicorn.black" => "black unicorn", "black unicorns", "a black unicorn", 'U', 0x869ba9;
            "creature.monstrous-humanoid" => "monstrous humanoid", "monstrous humanoids", "a monstrous humanoid", 'M', 0x8fb84f;
            "creature.monstrous-humanoid.ape" => "ape", "apes", "an ape", 'Y', 0xa58f6c;
            "creature.monstrous-humanoid.ape.yeti" => "yeti", "yetis", "a yeti", 'Y', 0xc9cbd4;
            "creature.monstrous-humanoid.equine" => "centaur", "centaurs", "a centaur", 'C', 0xa58f6c;
            "creature.monstrous-humanoid.equine.centaur" => "centaur", "centaurs", "a centaur", 'C', 0xa58f6c;
            "creature.monstrous-humanoid.gorgon" => "gorgon", "gorgons", "a gorgon", 'M', 0x8fb84f;
            "creature.monstrous-humanoid.gorgon.medusa" => "medusa", "medusas", "a medusa", 'M', 0x8fb84f;
            "creature.outsider" => "outsider", "outsiders", "an outsider", '&', 0xd9633a;
            "creature.outsider.canine" => "otherworldly hound", "otherworldly hounds", "an otherworldly hound", 'h', 0x973831;
            "creature.outsider.canine.hellhound" => "hellhound", "hellhounds", "a hellhound", 'h', 0x973831;
            "creature.outsider.celestial" => "celestial", "celestials", "a celestial", 'A', 0x695177;
            "creature.outsider.celestial.dark-angel" => "dark angel", "dark angels", "a dark angel", 'A', 0x695177;
            "creature.outsider.demon" => "demon", "demons", "a demon", '&', 0xd93320;
            "creature.outsider.demon.bile-demon" => "bile demon", "bile demons", "a bile demon", 'B', 0xd9633a;
            "creature.outsider.demon.horned-reaper" => "horned reaper", "horned reapers", "a horned reaper", 'R', 0xd93320;
            "creature.outsider.devil" => "devil", "devils", "a devil", 'i', 0xb96236;
            "creature.outsider.devil.imp" => "imp", "imps", "an imp", 'i', 0xb96236;
            "creature.outsider.fire" => "fire creature", "fire creatures", "a fire creature", 's', 0xaa5631;
            "creature.outsider.fire.salamander" => "salamander", "salamanders", "a salamander", 's', 0xaa5631;
            "creature.plant" => "plant", "plants", "a plant", 'F', 0x67d8bd;
            "creature.plant.carnivorous" => "carnivorous plant", "carnivorous plants", "a carnivorous plant", 'F', 0x67d8bd;
            "creature.plant.carnivorous.venus-flytrap" => "venus flytrap", "venus flytraps", "a venus flytrap", 'F', 0x67d8bd;
            "creature.undead" => "undead creature", "undead creatures", "an undead creature", '&', 0x869ba9;
            "creature.undead.corporeal" => "walking corpse", "walking corpses", "a walking corpse", 'Z', 0xa6e07a;
            "creature.undead.corporeal.skeleton" => "skeleton", "skeletons", "a skeleton", 'S', 0xf3d4a3;
            "creature.undead.corporeal.vampire" => "vampire", "vampires", "a vampire", 'V', 0xd98cf0;
            "creature.undead.corporeal.zombie" => "zombie", "zombies", "a zombie", 'Z', 0xa6e07a;
            "creature.undead.incorporeal" => "spirit", "spirits", "a spirit", 'G', 0xaab9ca;
            "creature.undead.incorporeal.ghost" => "ghost", "ghosts", "a ghost", 'G', 0xb5cbdf;
            "creature.undead.incorporeal.ghost.solid" => "solid ghost", "solid ghosts", "a solid ghost", 'G', 0xafbdcf;
            "creature.undead.incorporeal.phantom" => "phantom", "phantoms", "a phantom", 'P', 0xaab9ca;
            "creature.undead.incorporeal.wraith" => "wraith", "wraiths", "a wraith", 'W', 0x869ba9;
            "creature.vermin" => "vermin", "vermin", "some vermin", 'v', 0x995333;
            "creature.vermin.arachnid" => "arachnid", "arachnids", "an arachnid", 's', 0x995333;
            "creature.vermin.arachnid.spider" => "spider", "spiders", "a spider", 'x', 0x603c2b;
            "creature.vermin.insect" => "insect", "insects", "an insect", 'v', 0x87735b;
            "creature.vermin.insect.beetle" => "beetle", "beetles", "a beetle", 'b', 0x583629;
            "creature.vermin.insect.firefly" => "firefly", "fireflies", "a firefly", 'F', 0xffb338;
            "creature.vermin.insect.fly" => "fly", "flies", "a fly", 'v', 0x416068;
            "item.weapon.bow" => "bow", "bows", "a bow", ')', 0xc9cbd4;
            "item.weapon.bow.short" => "shortbow", "shortbows", "a shortbow", ')', 0xc9cbd4;
            "item.weapon.sword" => "sword", "swords", "a sword", ')', 0xc9cbd4;
            "item.weapon.sword.short" => "short sword", "short swords", "a short sword", ')', 0xc9cbd4;
            "item.weapon.sword.long" => "long sword", "long swords", "a long sword", ')', 0xc9cbd4;
            "item.weapon.sword.great" => "greatsword", "greatswords", "a greatsword", ')', 0xc9cbd4;
            "item.weapon.arrow" => "arrow", "arrows", "an arrow", ')', 0xc9cbd4;
            "item.weapon.spear" => "spear", "spears", "a spear", ')', 0xc9cbd4;
            "item.weapon.dart" => "dart", "darts", "a dart", ')', 0xc9cbd4;
            "item.weapon.dagger" => "dagger", "daggers", "a dagger", ')', 0xc9cbd4;
            "item.weapon.shuriken" => "shuriken", "shuriken", "a shuriken", ')', 0xc9cbd4;
            "item.armor.shield" => "shield", "shields", "a shield", '[', 0xc9cbd4;
            "item.armor.leather" => "leather armor", "leather armor", "leather armor", '[', 0xc9cbd4;
            "item.armor.plate" => "plate armor", "plate armor", "plate armor", '[', 0xc9cbd4;
            "item.tool" => "tool", "tools", "a tool", '(', 0xedc579;
            "item.tool.pick" => "pick", "picks", "a pick", '(', 0xedc579;
            "item.tool.torch" => "torch", "torches", "a torch", '(', 0xedc579;
            "item.food.fruit" => "fruit", "fruit", "some fruit", '%', 0xedc579;
            "item.gem" => "gem", "gems", "a gem", '*', 0xedc579;
            "item.consumable" => "consumable", "consumables", "a consumable", '!', 0xedc579;
            "item.focus" => "magic focus", "magic foci", "a magic focus", '/', 0xedc579;
            "item.focus.wand" => "wand", "wands", "a wand", '/', 0xedc579;
            "item.focus.staff" => "staff", "staves", "a staff", '/', 0xedc579;
            "item.jewelry" => "piece of jewelry", "pieces of jewelry", "a piece of jewelry", '"', 0xedc579;
            "item.jewelry.ring" => "ring", "rings", "a ring", '=', 0xedc579;
            "item.remains" => "remains", "remains", "remains", '%', 0xedc579;
            "item.remains.corpse" => "corpse", "corpses", "a corpse", '%', 0xedc579;
            "item.writing" => "document", "documents", "a document", '?', 0xedc579;
            "item.writing.scroll" => "scroll", "scrolls", "a scroll", '?', 0xffffff;
            "item.writing.spellbook" => "spellbook", "spellbooks", "a spellbook", '+', 0xedc579;
            "item.writing.tablet" => "tablet", "tablets", "a tablet", '(', 0xedc579;
            "item.writing.seal" => "seal", "seals", "a seal", '(', 0xedc579;
            "item.currency" => "money", "money", "some money", '$', 0xf2c14e;
            "item.container" => "container", "containers", "a container", '(', 0xedc579;
            "item.container.pouch" => "pouch", "pouches", "a pouch", '(', 0xedc579;
            "item.weapon.bow.crossbow" => "crossbow", "crossbows", "a crossbow", ')', 0xb27e51;
            "item.weapon.scythe" => "scythe", "scythes", "a scythe", ')', 0xb2b7cf;
            "item" => "object", "objects", "an object", '*', 0xedc579;
            "item.weapon" => "weapon", "weapons", "a weapon", ')', 0xc9cbd4;
            "item.weapon.mace" => "mace", "maces", "a mace", ')', 0xc9cbd4;
            "item.armor" => "armor", "armor", "armor", '[', 0xc9cbd4;
            "item.armor.mail" => "mail", "mail", "mail", '[', 0xc9cbd4;
            "item.consumable.bandage" => "bandage", "bandages", "a bandage", '*', 0xc9cbd4;
            "item.food" => "food", "food", "food", '%', 0xedc579;
            "item.food.ration" => "food ration", "food rations", "a food ration", '%', 0xedc579;
            "item.jewelry.amulet" => "amulet", "amulets", "an amulet", '"', 0xf2c14e;
            "item.consumable.potion" => "potion", "potions", "a potion", '!', 0xd98cf0;
            "item.currency.coin" => "coin", "coins", "a coin", '$', 0xf2c14e;
        })
    })
}

/// Resolve only disclosed, currently forecast assets. Unknown assets may use a
/// known dotted parent; absent, unforecast or stale assets use caller fallbacks.
pub fn resolve(palette: &Palette, asset: Option<&str>) -> Option<&'static Presentation> {
    palette.resolve(vocabulary(), asset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_protocol::{PaletteBody, PaletteUpdate};

    #[test]
    fn item_variants_keep_public_nouns_and_glyphs() {
        for (asset, noun, glyph) in [
            ("item.weapon.bow.unfamiliar", "bow", ')'),
            ("item.weapon.sword.great.etched", "greatsword", ')'),
            ("item.writing.scroll.vel-mor", "scroll", '?'),
            ("item.jewelry.ring.ruby", "ring", '='),
            ("item.focus.staff.oak", "staff", '/'),
            ("item.focus.unfamiliar", "magic focus", '/'),
            ("item.unfamiliar", "object", '*'),
        ] {
            let entry = vocabulary().get(asset).unwrap();
            assert_eq!(
                (entry.noun.singular, entry.ascii.glyph),
                (noun, glyph),
                "{asset}"
            );
        }
    }

    #[test]
    fn dungeon_forms_keep_nouns_and_glyphs_under_issued_finishes() {
        for (base, plural, glyph) in [
            ("creature.vermin.insect.firefly", "fireflies", 'F'),
            ("creature.humanoid.elf.dark-elf", "dark elves", 'e'),
            ("creature.giant.true.common", "giants", 'G'),
            ("creature.fey.sprite.fairy", "fairies", 'f'),
            ("creature.humanoid.goblinoid.goblin", "goblins", 'g'),
        ] {
            let asset = tor_protocol::livery::Livery::ROYAL.asset(base).unwrap();
            let mut palette = Palette::default();
            assert!(resolve(&palette, Some(&asset)).is_none());
            palette.apply(&PaletteUpdate {
                revision: 1,
                body: PaletteBody::Full {
                    assets: [asset.clone()].into(),
                },
            });
            let value = resolve(&palette, Some(&asset)).unwrap();
            assert_eq!((value.noun.plural, value.ascii.glyph), (plural, glyph));
        }
    }

    #[test]
    fn aquator_and_dragon_use_shared_keyed_presentations_only_when_forecast() {
        let mut palette = Palette::default();
        for (asset, glyph, noun) in [
            ("creature.aberration.rust.aquator", 'A', "aquator"),
            ("creature.dragon.true.adult", 'D', "dragon"),
        ] {
            assert!(resolve(&palette, Some(asset)).is_none());
            palette.apply(&PaletteUpdate {
                revision: 1,
                body: PaletteBody::Full {
                    assets: [asset.to_owned()].into(),
                },
            });
            let entry = resolve(&palette, Some(asset)).unwrap();
            assert_eq!(entry.ascii.glyph, glyph);
            assert_eq!(entry.noun.singular, noun);
            assert_eq!(entry.noun.message_key, format!("presentation.{asset}.noun"));
            palette = Palette::default();
        }
    }

    #[test]
    fn rogue_roster_assets_have_distinct_classic_letters() {
        let assets = [
            ("creature.rogue.emu", 'E'),
            ("creature.rogue.snake", 'S'),
            ("creature.rogue.rattlesnake", 'R'),
            ("creature.rogue.hobgoblin", 'H'),
            ("creature.rogue.zombie", 'Z'),
            ("creature.rogue.quagga", 'Q'),
            ("creature.rogue.centaur", 'C'),
            ("creature.rogue.yeti", 'Y'),
            ("creature.rogue.troll", 'T'),
            ("creature.rogue.black-unicorn", 'U'),
            ("creature.rogue.ice-monster", 'I'),
            ("creature.rogue.vampire", 'V'),
            ("creature.rogue.wraith", 'W'),
            ("creature.rogue.jabberwock", 'J'),
            ("creature.rogue.bat", 'B'),
            ("creature.rogue.kestrel", 'K'),
            ("creature.rogue.venus-flytrap", 'F'),
            ("creature.rogue.griffin", 'G'),
            ("creature.rogue.leprechaun", 'L'),
            ("creature.rogue.nymph", 'N'),
            ("creature.rogue.orc", 'O'),
            ("creature.rogue.medusa", 'M'),
            ("creature.rogue.phantom", 'P'),
            ("creature.rogue.xeroc", 'X'),
            ("creature.rogue.aquator", 'A'),
            ("creature.rogue.dragon", 'D'),
        ];
        let mut palette = Palette::default();
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: assets.iter().map(|(asset, _)| (*asset).into()).collect(),
            },
        });
        for (asset, glyph) in assets {
            assert_eq!(
                resolve(&palette, Some(asset)).unwrap().ascii.glyph,
                glyph,
                "{asset}"
            );
        }
    }

    #[test]
    fn creature_fallbacks_keep_the_nearest_named_appearance() {
        for (id, noun, glyph) in [
            ("creature.humanoid.elf.dark-elf.winter", "dark elf", 'e'),
            ("creature.humanoid.elf.unfamiliar", "elf", 'e'),
            ("creature.outsider.demon.unfamiliar", "demon", '&'),
            ("creature.outsider.unfamiliar.stranger", "outsider", '&'),
            ("creature.vermin.insect.unfamiliar", "insect", 'v'),
            ("creature.unknown.unfamiliar.stranger", "creature", '&'),
        ] {
            let entry = vocabulary().get(id).unwrap();
            assert_eq!(
                (entry.noun.singular, entry.ascii.glyph),
                (noun, glyph),
                "{id}"
            );
        }
        assert_eq!(
            vocabulary()
                .get("creature.rogue.jabberwock")
                .unwrap()
                .noun
                .message_key,
            "presentation.creature.dragon.fantastic.jabberwock.noun"
        );
    }

    #[test]
    fn vocabulary_is_shared_keyed_and_falls_back_only_inside_a_current_palette() {
        let asset = "creature.animal.equine.quagga.unfamiliar";
        let mut palette = Palette::default();
        assert!(resolve(&palette, Some(asset)).is_none());
        assert!(resolve(&palette, Some("creature.dragon.fantastic.jabberwock")).is_none());
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: [
                    asset.to_owned(),
                    "unknown.thing".into(),
                    "creature.dragon.fantastic.jabberwock".into(),
                ]
                .into(),
            },
        });
        let entry = resolve(&palette, Some(asset)).unwrap();
        let jabberwock = resolve(&palette, Some("creature.dragon.fantastic.jabberwock")).unwrap();
        assert_eq!(jabberwock.ascii.glyph, 'J');
        assert_eq!(jabberwock.noun.singular, "jabberwock");
        assert_eq!(jabberwock.noun.plural, "jabberwocks");
        assert_eq!(jabberwock.noun.indefinite, "a jabberwock");
        assert_eq!(
            jabberwock.noun.message_key,
            "presentation.creature.dragon.fantastic.jabberwock.noun"
        );
        assert_eq!(entry.ascii.glyph, 'Q');
        assert_eq!(entry.noun.singular, "quagga");
        assert_eq!(entry.noun.plural, "quaggas");
        assert_eq!(entry.noun.indefinite, "a quagga");
        assert_eq!(
            entry.noun.message_key,
            "presentation.creature.animal.equine.quagga.noun"
        );
        assert!(resolve(&palette, None).is_none());
        assert!(resolve(&palette, Some("creature.animal.equine.horse")).is_none());
        assert!(resolve(&palette, Some("unknown.thing")).is_none());
        assert!(palette.apply(&PaletteUpdate {
            revision: 3,
            body: PaletteBody::Delta {
                base: 2,
                added: Default::default(),
                removed: Default::default(),
            }
        }));
        assert!(resolve(&palette, Some(asset)).is_none());
        palette.apply(&PaletteUpdate {
            revision: 4,
            body: PaletteBody::Full {
                assets: [asset.to_owned()].into(),
            },
        });
        assert_eq!(resolve(&palette, Some(asset)).unwrap().ascii.glyph, 'Q');
        assert!(resolve(&palette, Some("creature.dragon.fantastic.jabberwock")).is_none());
    }
}
