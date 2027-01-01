//! Selection of cosmetic recipes, separate from mesh construction.
use std::sync::OnceLock;
use tor_client_common::{AssetTable, Palette};
use tor_protocol::livery::Livery;
use tor_protocol::{
    ActorView, ItemClass, ItemView, ObjectPresentation, ObjectPresentationKind, WornView,
};

/// Cosmetic creature recipe chosen from a palette-approved asset.
/// A recipe is not a species identifier or a source of gameplay capabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CreatureModel {
    Placeholder,
    Humanoid,
    Human,
    Sentinel,
    RedSentinel,
    BlueSentinel,
    Mage,
    RedMage,
    Scout,
    Guardian,
    Hobgoblin,
    Zombie,
    Vampire,
    Yeti,
    Troll,
    Bird,
    Emu,
    Equine,
    Quagga,
    Unicorn,
    BlackUnicorn,
    Centaur,
    Serpent,
    Snake,
    Wisp,
    Ice,
    Orc,
    Leprechaun,
    Nymph,
    Medusa,
    Phantom,
    Ghost,
    SolidGhost,
    Wraith,
    Bat,
    Kestrel,
    Griffin,
    Dragon,
    Jabberwock,
    Aquator,
    Xeroc,
    Flytrap,
    Rattlesnake,
    Beetle,
    BileDemon,
    DarkAngel,
    DarkElf,
    DragonWhelp,
    Drider,
    Fairy,
    Firefly,
    Fly,
    Giant,
    Goblin,
    Hellhound,
    HornedReaper,
    Imp,
    MagicColossus,
    MagicEye,
    Salamander,
    Skeleton,
    Spider,
    Tentacle,
}

/// Cosmetic object recipe, with disclosed item class as the shape fallback.
/// Recipe names do not reveal an unidentified item's effect or true identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemModel {
    Stairs,
    Placeholder,
    Mace,
    Greatsword,
    Scythe,
    Crossbow,
    ShortSword,
    LongSword,
    Dagger,
    Shortbow,
    Arrow,
    Spear,
    Dart,
    Shuriken,
    Fruit,
    Torch,
    Staff,
    Shield,
    LeatherArmor,
    StuddedLeather,
    RingMail,
    ScaleMail,
    ChainMail,
    SplintMail,
    BandedMail,
    PlateMail,
    Bandage,
    Ration,
    Corpse,
    Seal,
    Coins,
    Tablet,
    Potion,
    Ring,
    Amulet,
    Scroll,
    Spellbook,
    Wand,
    Gem,
    Pick,
    Pouch,
}

/// Public, persistent cosmetic appearance; never an item's true identity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ItemSurface {
    #[default]
    Neutral,
    Potion(u8),
    Scroll(u8),
    Wand(u8),
    Staff(u8),
    Ring(u8),
    Shield(Livery),
    Uniform(Livery),
    Wearable(crate::WearableLook),
    Gear(Livery),
    FinishedWearable(crate::WearableLook, Livery),
    FinishedWand(u8, Livery),
    FinishedStaff(u8, Livery),
    FinishedRing(u8, Livery),
}

impl ItemSurface {
    pub fn finish(self) -> Option<Livery> {
        match self {
            Self::Shield(f)
            | Self::Uniform(f)
            | Self::Gear(f)
            | Self::FinishedWearable(_, f)
            | Self::FinishedWand(_, f)
            | Self::FinishedStaff(_, f)
            | Self::FinishedRing(_, f) => Some(f),
            _ => None,
        }
    }

    pub fn base(self) -> Self {
        match self {
            Self::Shield(_) | Self::Uniform(_) | Self::Gear(_) => Self::Neutral,
            Self::FinishedWearable(look, _) => Self::Wearable(look),
            Self::FinishedWand(i, _) => Self::Wand(i),
            Self::FinishedStaff(i, _) => Self::Staff(i),
            Self::FinishedRing(i, _) => Self::Ring(i),
            other => other,
        }
    }

    pub fn wearable(self) -> Option<crate::WearableLook> {
        match self.base() {
            Self::Wearable(look) => Some(look),
            _ => None,
        }
    }

    /// Add the public trim without losing a device's or garment's shape.
    pub fn with_finish(self, finish: Livery) -> Self {
        match self {
            Self::Shield(_) => Self::Shield(finish),
            Self::Uniform(_) => Self::Uniform(finish),
            Self::Neutral | Self::Gear(_) => Self::Gear(finish),
            Self::Wearable(look) | Self::FinishedWearable(look, _) => {
                Self::FinishedWearable(look, finish)
            }
            Self::Wand(i) | Self::FinishedWand(i, _) => Self::FinishedWand(i, finish),
            Self::Staff(i) | Self::FinishedStaff(i, _) => Self::FinishedStaff(i, finish),
            Self::Ring(i) | Self::FinishedRing(i, _) => Self::FinishedRing(i, finish),
            Self::Scroll(_) | Self::Potion(_) => self,
        }
    }
}

/// Resolve a hierarchical public appearance asset within its model family.
pub fn item_surface(kind: ItemModel, asset: &str) -> ItemSurface {
    if let Some((base, finish)) = Livery::split_asset(asset) {
        if items().get(base) != Some(&kind) {
            return ItemSurface::Neutral;
        }
        if kind == ItemModel::Shield {
            return ItemSurface::Shield(finish);
        }
        return base_surface(kind, base).with_finish(finish);
    }
    base_surface(kind, asset)
}

fn base_surface(kind: ItemModel, asset: &str) -> ItemSurface {
    if kind == ItemModel::RingMail {
        if let Some(look) = crate::wearables::from_asset(asset) {
            return ItemSurface::Wearable(look);
        }
    }
    let mut key = asset;
    loop {
        let surface = match (kind, key) {
            (ItemModel::Potion, "item.consumable.potion.amber") => Some(ItemSurface::Potion(0)),
            (ItemModel::Potion, "item.consumable.potion.smoky") => Some(ItemSurface::Potion(1)),
            (ItemModel::Potion, "item.consumable.potion.violet") => Some(ItemSurface::Potion(2)),
            (ItemModel::Potion, "item.consumable.potion.azure") => Some(ItemSurface::Potion(3)),
            (ItemModel::Potion, "item.consumable.potion.crimson") => Some(ItemSurface::Potion(4)),
            (ItemModel::Potion, "item.consumable.potion.silver") => Some(ItemSurface::Potion(5)),
            (ItemModel::Potion, "item.consumable.potion.pearl") => Some(ItemSurface::Potion(6)),
            (ItemModel::Potion, "item.consumable.potion.teal") => Some(ItemSurface::Potion(7)),
            (ItemModel::Potion, "item.consumable.potion.ochre") => Some(ItemSurface::Potion(8)),
            (ItemModel::Potion, "item.consumable.potion.indigo") => Some(ItemSurface::Potion(9)),
            (ItemModel::Potion, "item.consumable.potion.copper") => Some(ItemSurface::Potion(10)),
            (ItemModel::Potion, "item.consumable.potion.chartreuse") => {
                Some(ItemSurface::Potion(11))
            }
            (ItemModel::Potion, "item.consumable.potion.saffron") => Some(ItemSurface::Potion(12)),
            (ItemModel::Potion, "item.consumable.potion.cerulean") => Some(ItemSurface::Potion(13)),
            (ItemModel::Scroll, "item.writing.scroll.vel-mor") => Some(ItemSurface::Scroll(0)),
            (ItemModel::Scroll, "item.writing.scroll.elam-tor") => Some(ItemSurface::Scroll(1)),
            (ItemModel::Scroll, "item.writing.scroll.nar-shen") => Some(ItemSurface::Scroll(2)),
            (ItemModel::Scroll, "item.writing.scroll.heth-ara") => Some(ItemSurface::Scroll(3)),
            (ItemModel::Scroll, "item.writing.scroll.tal-ion") => Some(ItemSurface::Scroll(4)),
            (ItemModel::Scroll, "item.writing.scroll.ur-sek") => Some(ItemSurface::Scroll(5)),
            (ItemModel::Scroll, "item.writing.scroll.kel-ran") => Some(ItemSurface::Scroll(6)),
            (ItemModel::Scroll, "item.writing.scroll.an-dor") => Some(ItemSurface::Scroll(7)),
            (ItemModel::Scroll, "item.writing.scroll.iv-mem") => Some(ItemSurface::Scroll(8)),
            (ItemModel::Scroll, "item.writing.scroll.os-thal") => Some(ItemSurface::Scroll(9)),
            (ItemModel::Scroll, "item.writing.scroll.vel-tor") => Some(ItemSurface::Scroll(10)),
            (ItemModel::Scroll, "item.writing.scroll.sah-ren") => Some(ItemSurface::Scroll(11)),
            (ItemModel::Scroll, "item.writing.scroll.or-veth") => Some(ItemSurface::Scroll(12)),
            (ItemModel::Scroll, "item.writing.scroll.nem-al") => Some(ItemSurface::Scroll(13)),
            (ItemModel::Scroll, "item.writing.scroll.tir-os") => Some(ItemSurface::Scroll(14)),
            (ItemModel::Scroll, "item.writing.scroll.kha-mer") => Some(ItemSurface::Scroll(15)),
            (ItemModel::Scroll, "item.writing.scroll.lor-nev") => Some(ItemSurface::Scroll(16)),
            (ItemModel::Scroll, "item.writing.scroll.mir-vel") => Some(ItemSurface::Scroll(17)),
            (ItemModel::Wand, "item.focus.wand.aluminum") => Some(ItemSurface::Wand(0)),
            (ItemModel::Wand, "item.focus.wand.bronze") => Some(ItemSurface::Wand(1)),
            (ItemModel::Wand, "item.focus.wand.copper") => Some(ItemSurface::Wand(2)),
            (ItemModel::Wand, "item.focus.wand.electrum") => Some(ItemSurface::Wand(3)),
            (ItemModel::Wand, "item.focus.wand.gold") => Some(ItemSurface::Wand(4)),
            (ItemModel::Wand, "item.focus.wand.iron") => Some(ItemSurface::Wand(5)),
            (ItemModel::Wand, "item.focus.wand.lead") => Some(ItemSurface::Wand(6)),
            (ItemModel::Wand, "item.focus.wand.magnesium") => Some(ItemSurface::Wand(7)),
            (ItemModel::Wand, "item.focus.wand.nickel") => Some(ItemSurface::Wand(8)),
            (ItemModel::Wand, "item.focus.wand.platinum") => Some(ItemSurface::Wand(9)),
            (ItemModel::Wand, "item.focus.wand.silver") => Some(ItemSurface::Wand(10)),
            (ItemModel::Wand, "item.focus.wand.steel") => Some(ItemSurface::Wand(11)),
            (ItemModel::Wand, "item.focus.wand.tin") => Some(ItemSurface::Wand(12)),
            (ItemModel::Wand, "item.focus.wand.zinc") => Some(ItemSurface::Wand(13)),
            (ItemModel::Staff, "item.focus.staff.ash") => Some(ItemSurface::Staff(0)),
            (ItemModel::Staff, "item.focus.staff.birch") => Some(ItemSurface::Staff(1)),
            (ItemModel::Staff, "item.focus.staff.cedar") => Some(ItemSurface::Staff(2)),
            (ItemModel::Staff, "item.focus.staff.cherry") => Some(ItemSurface::Staff(3)),
            (ItemModel::Staff, "item.focus.staff.elm") => Some(ItemSurface::Staff(4)),
            (ItemModel::Staff, "item.focus.staff.hazel") => Some(ItemSurface::Staff(5)),
            (ItemModel::Staff, "item.focus.staff.mahogany") => Some(ItemSurface::Staff(6)),
            (ItemModel::Staff, "item.focus.staff.maple") => Some(ItemSurface::Staff(7)),
            (ItemModel::Staff, "item.focus.staff.oak") => Some(ItemSurface::Staff(8)),
            (ItemModel::Staff, "item.focus.staff.pine") => Some(ItemSurface::Staff(9)),
            (ItemModel::Staff, "item.focus.staff.teak") => Some(ItemSurface::Staff(10)),
            (ItemModel::Staff, "item.focus.staff.walnut") => Some(ItemSurface::Staff(11)),
            (ItemModel::Staff, "item.focus.staff.willow") => Some(ItemSurface::Staff(12)),
            (ItemModel::Staff, "item.focus.staff.yew") => Some(ItemSurface::Staff(13)),
            (ItemModel::Ring, "item.jewelry.ring.agate") => Some(ItemSurface::Ring(0)),
            (ItemModel::Ring, "item.jewelry.ring.bronze") => Some(ItemSurface::Ring(1)),
            (ItemModel::Ring, "item.jewelry.ring.coral") => Some(ItemSurface::Ring(2)),
            (ItemModel::Ring, "item.jewelry.ring.diamond") => Some(ItemSurface::Ring(3)),
            (ItemModel::Ring, "item.jewelry.ring.emerald") => Some(ItemSurface::Ring(4)),
            (ItemModel::Ring, "item.jewelry.ring.ivory") => Some(ItemSurface::Ring(5)),
            (ItemModel::Ring, "item.jewelry.ring.jade") => Some(ItemSurface::Ring(6)),
            (ItemModel::Ring, "item.jewelry.ring.opal") => Some(ItemSurface::Ring(7)),
            (ItemModel::Ring, "item.jewelry.ring.ruby") => Some(ItemSurface::Ring(8)),
            (ItemModel::Ring, "item.jewelry.ring.sapphire") => Some(ItemSurface::Ring(9)),
            (ItemModel::Ring, "item.jewelry.ring.topaz") => Some(ItemSurface::Ring(10)),
            (ItemModel::Ring, "item.jewelry.ring.amethyst") => Some(ItemSurface::Ring(11)),
            (ItemModel::Ring, "item.jewelry.ring.garnet") => Some(ItemSurface::Ring(12)),
            (ItemModel::Ring, "item.jewelry.ring.quartz") => Some(ItemSurface::Ring(13)),
            _ => None,
        };
        if let Some(surface) = surface {
            return surface;
        }
        let Some((parent, _)) = key.rsplit_once('.') else {
            return ItemSurface::Neutral;
        };
        key = parent;
    }
}

pub(crate) fn surface_for_asset(
    palette: &Palette,
    kind: ItemModel,
    asset: Option<&str>,
) -> ItemSurface {
    if palette.resolve(items(), asset).is_some() {
        asset.map_or(ItemSurface::Neutral, |key| item_surface(kind, key))
    } else {
        ItemSurface::Neutral
    }
}

// Also used by offline reviews. Public assets may alias the same visual form.
const CREATURE_RECIPES: &[(&str, CreatureModel)] = &[
    ("creature", CreatureModel::Placeholder),
    ("creature.aberration", CreatureModel::MagicEye),
    ("creature.aberration.appendage", CreatureModel::Tentacle),
    (
        "creature.aberration.appendage.tentacle",
        CreatureModel::Tentacle,
    ),
    ("creature.aberration.arachnid", CreatureModel::Drider),
    ("creature.aberration.arachnid.drider", CreatureModel::Drider),
    ("creature.aberration.mimic", CreatureModel::Xeroc),
    ("creature.aberration.mimic.xeroc", CreatureModel::Xeroc),
    ("creature.aberration.ocular", CreatureModel::MagicEye),
    (
        "creature.aberration.ocular.magic-eye",
        CreatureModel::MagicEye,
    ),
    ("creature.aberration.rust", CreatureModel::Aquator),
    ("creature.aberration.rust.aquator", CreatureModel::Aquator),
    ("creature.animal", CreatureModel::Equine),
    ("creature.animal.bat", CreatureModel::Bat),
    ("creature.animal.bat.common", CreatureModel::Bat),
    ("creature.animal.bird", CreatureModel::Bird),
    ("creature.animal.bird.common", CreatureModel::Bird),
    ("creature.animal.bird.emu", CreatureModel::Emu),
    ("creature.animal.bird.kestrel", CreatureModel::Kestrel),
    ("creature.animal.equine", CreatureModel::Equine),
    ("creature.animal.equine.horse", CreatureModel::Equine),
    ("creature.animal.equine.quagga", CreatureModel::Quagga),
    ("creature.animal.rodent", CreatureModel::Placeholder),
    ("creature.animal.rodent.rat", CreatureModel::Placeholder),
    ("creature.animal.serpent", CreatureModel::Serpent),
    ("creature.animal.serpent.common", CreatureModel::Serpent),
    (
        "creature.animal.serpent.rattlesnake",
        CreatureModel::Rattlesnake,
    ),
    ("creature.animal.serpent.snake", CreatureModel::Snake),
    ("creature.construct", CreatureModel::Guardian),
    ("creature.construct.colossus", CreatureModel::MagicColossus),
    (
        "creature.construct.colossus.magic",
        CreatureModel::MagicColossus,
    ),
    ("creature.construct.guardian", CreatureModel::Guardian),
    ("creature.construct.guardian.stone", CreatureModel::Guardian),
    ("creature.dragon", CreatureModel::DragonWhelp),
    ("creature.dragon.fantastic", CreatureModel::Jabberwock),
    (
        "creature.dragon.fantastic.jabberwock",
        CreatureModel::Jabberwock,
    ),
    ("creature.dragon.true", CreatureModel::DragonWhelp),
    ("creature.dragon.true.adult", CreatureModel::Dragon),
    ("creature.dragon.true.whelp", CreatureModel::DragonWhelp),
    ("creature.elemental", CreatureModel::Wisp),
    ("creature.elemental.cold", CreatureModel::Ice),
    ("creature.elemental.cold.ice-monster", CreatureModel::Ice),
    ("creature.elemental.fire", CreatureModel::Wisp),
    ("creature.elemental.fire.ember", CreatureModel::Wisp),
    ("creature.fey", CreatureModel::Fairy),
    ("creature.fey.spirit", CreatureModel::Nymph),
    ("creature.fey.spirit.nymph", CreatureModel::Nymph),
    ("creature.fey.sprite", CreatureModel::Fairy),
    ("creature.fey.sprite.fairy", CreatureModel::Fairy),
    ("creature.fey.sprite.leprechaun", CreatureModel::Leprechaun),
    ("creature.giant", CreatureModel::Giant),
    ("creature.giant.troll", CreatureModel::Troll),
    ("creature.giant.troll.common", CreatureModel::Troll),
    ("creature.giant.true", CreatureModel::Giant),
    ("creature.giant.true.common", CreatureModel::Giant),
    ("creature.humanoid", CreatureModel::Humanoid),
    ("creature.humanoid.elf", CreatureModel::DarkElf),
    ("creature.humanoid.elf.dark-elf", CreatureModel::DarkElf),
    ("creature.humanoid.goblinoid", CreatureModel::Goblin),
    ("creature.humanoid.goblinoid.goblin", CreatureModel::Goblin),
    (
        "creature.humanoid.goblinoid.hobgoblin",
        CreatureModel::Hobgoblin,
    ),
    ("creature.humanoid.human", CreatureModel::Human),
    ("creature.humanoid.human.common", CreatureModel::Human),
    ("creature.humanoid.human.delver", CreatureModel::Human),
    ("creature.humanoid.human.mage", CreatureModel::Mage),
    ("creature.humanoid.human.mage.red", CreatureModel::RedMage),
    ("creature.humanoid.human.scout", CreatureModel::Scout),
    ("creature.humanoid.human.sentinel", CreatureModel::Sentinel),
    (
        "creature.humanoid.human.sentinel.blue",
        CreatureModel::BlueSentinel,
    ),
    (
        "creature.humanoid.human.sentinel.red",
        CreatureModel::RedSentinel,
    ),
    ("creature.humanoid.human.warrior", CreatureModel::Human),
    ("creature.humanoid.orc", CreatureModel::Orc),
    ("creature.humanoid.orc.common", CreatureModel::Orc),
    ("creature.humanoid.person", CreatureModel::Humanoid),
    ("creature.humanoid.person.common", CreatureModel::Humanoid),
    ("creature.magical-beast", CreatureModel::Unicorn),
    ("creature.magical-beast.avian", CreatureModel::Griffin),
    (
        "creature.magical-beast.avian.griffin",
        CreatureModel::Griffin,
    ),
    ("creature.magical-beast.equine", CreatureModel::Unicorn),
    (
        "creature.magical-beast.equine.unicorn",
        CreatureModel::Unicorn,
    ),
    (
        "creature.magical-beast.equine.unicorn.black",
        CreatureModel::BlackUnicorn,
    ),
    ("creature.monstrous-humanoid", CreatureModel::Yeti),
    ("creature.monstrous-humanoid.ape", CreatureModel::Yeti),
    ("creature.monstrous-humanoid.ape.yeti", CreatureModel::Yeti),
    ("creature.monstrous-humanoid.equine", CreatureModel::Centaur),
    (
        "creature.monstrous-humanoid.equine.centaur",
        CreatureModel::Centaur,
    ),
    ("creature.monstrous-humanoid.gorgon", CreatureModel::Medusa),
    (
        "creature.monstrous-humanoid.gorgon.medusa",
        CreatureModel::Medusa,
    ),
    ("creature.outsider", CreatureModel::Humanoid),
    ("creature.outsider.canine", CreatureModel::Hellhound),
    (
        "creature.outsider.canine.hellhound",
        CreatureModel::Hellhound,
    ),
    ("creature.outsider.celestial", CreatureModel::DarkAngel),
    (
        "creature.outsider.celestial.dark-angel",
        CreatureModel::DarkAngel,
    ),
    ("creature.outsider.demon", CreatureModel::BileDemon),
    (
        "creature.outsider.demon.bile-demon",
        CreatureModel::BileDemon,
    ),
    (
        "creature.outsider.demon.horned-reaper",
        CreatureModel::HornedReaper,
    ),
    ("creature.outsider.devil", CreatureModel::Imp),
    ("creature.outsider.devil.imp", CreatureModel::Imp),
    ("creature.outsider.fire", CreatureModel::Salamander),
    (
        "creature.outsider.fire.salamander",
        CreatureModel::Salamander,
    ),
    ("creature.plant", CreatureModel::Flytrap),
    ("creature.plant.carnivorous", CreatureModel::Flytrap),
    (
        "creature.plant.carnivorous.venus-flytrap",
        CreatureModel::Flytrap,
    ),
    ("creature.undead", CreatureModel::Skeleton),
    ("creature.undead.corporeal", CreatureModel::Skeleton),
    (
        "creature.undead.corporeal.skeleton",
        CreatureModel::Skeleton,
    ),
    ("creature.undead.corporeal.vampire", CreatureModel::Vampire),
    ("creature.undead.corporeal.zombie", CreatureModel::Zombie),
    ("creature.undead.incorporeal", CreatureModel::Ghost),
    ("creature.undead.incorporeal.ghost", CreatureModel::Ghost),
    (
        "creature.undead.incorporeal.ghost.chapel",
        CreatureModel::Ghost,
    ),
    (
        "creature.undead.incorporeal.ghost.solid",
        CreatureModel::SolidGhost,
    ),
    (
        "creature.undead.incorporeal.phantom",
        CreatureModel::Phantom,
    ),
    ("creature.undead.incorporeal.wraith", CreatureModel::Wraith),
    ("creature.vermin", CreatureModel::Beetle),
    ("creature.vermin.arachnid", CreatureModel::Spider),
    ("creature.vermin.arachnid.spider", CreatureModel::Spider),
    ("creature.vermin.insect", CreatureModel::Beetle),
    ("creature.vermin.insect.beetle", CreatureModel::Beetle),
    ("creature.vermin.insect.firefly", CreatureModel::Firefly),
    ("creature.vermin.insect.fly", CreatureModel::Fly),
];

/// How the local artwork supports cosmetic movement above its actual cell.
/// This classification neither authorizes nor prohibits server movement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MotionSupport {
    /// A stalk or tentacle bends above an immobile base.
    Planted,
    /// A body glides along the ground rather than hopping between steps.
    Sliding,
    /// Preserve ordinary anticipation, recoil and lift.
    Free,
}

impl CreatureModel {
    /// Motion support is determined by visible anatomy, not private
    /// game state. Every disclosed cell change still moves the model.
    pub const fn motion_support(self) -> MotionSupport {
        match self {
            Self::Flytrap | Self::Tentacle => MotionSupport::Planted,
            Self::Serpent | Self::Snake | Self::Rattlesnake => MotionSupport::Sliding,
            _ => MotionSupport::Free,
        }
    }

    /// Exact local authoring vocabulary. Live play must use the observer palette.
    pub fn named_recipe(name: &str) -> Option<Self> {
        CREATURE_RECIPES
            .iter()
            .map(|&(_, model)| model)
            .find(|model| format!("{model:?}") == name)
    }
}

fn creatures() -> &'static AssetTable<CreatureModel> {
    static TABLE: OnceLock<AssetTable<CreatureModel>> = OnceLock::new();
    TABLE.get_or_init(|| AssetTable::new(CREATURE_RECIPES.iter().copied()))
}

fn items() -> &'static AssetTable<ItemModel> {
    static TABLE: OnceLock<AssetTable<ItemModel>> = OnceLock::new();
    TABLE.get_or_init(|| {
        AssetTable::new([
            ("item.weapon", ItemModel::ShortSword),
            ("item.weapon.sword", ItemModel::ShortSword),
            ("item.weapon.sword.short", ItemModel::ShortSword),
            ("item.weapon.bow", ItemModel::Shortbow),
            ("item.weapon.mace", ItemModel::Mace),
            ("item.weapon.scythe", ItemModel::Scythe),
            ("item.weapon.bow.crossbow", ItemModel::Crossbow),
            ("item.weapon.sword.long", ItemModel::LongSword),
            ("item.weapon.bow.short", ItemModel::Shortbow),
            ("item.weapon.arrow", ItemModel::Arrow),
            ("item.weapon.spear", ItemModel::Spear),
            ("item.weapon.dart", ItemModel::Dart),
            ("item.weapon.shuriken", ItemModel::Shuriken),
            ("item.food.ration", ItemModel::Ration),
            ("item.food.fruit", ItemModel::Fruit),
            ("item.tool.pick", ItemModel::Pick),
            ("item.gem", ItemModel::Gem),
            ("item.currency", ItemModel::Coins),
            ("item.container", ItemModel::Pouch),
            ("item.remains", ItemModel::Corpse),
            ("item.focus", ItemModel::Wand),
            ("item.writing", ItemModel::Scroll),
            ("item.consumable", ItemModel::Potion),
            ("item.jewelry", ItemModel::Amulet),
            ("item.tool.torch", ItemModel::Torch),
            ("item.focus.staff", ItemModel::Staff),
            ("item.weapon.sword.great", ItemModel::Greatsword),
            ("item.weapon.dagger", ItemModel::Dagger),
            (tor_protocol::livery::SHIELD, ItemModel::Shield),
            ("item.armor", ItemModel::RingMail),
            ("item.armor.leather", ItemModel::LeatherArmor),
            ("item.armor.leather.studded", ItemModel::StuddedLeather),
            ("item.armor.mail", ItemModel::RingMail),
            ("item.armor.mail.ring", ItemModel::RingMail),
            ("item.armor.mail.scale", ItemModel::ScaleMail),
            ("item.armor.mail.chain", ItemModel::ChainMail),
            ("item.armor.plate", ItemModel::PlateMail),
            ("item.armor.plate.splint", ItemModel::SplintMail),
            ("item.armor.plate.banded", ItemModel::BandedMail),
            ("item.consumable.bandage", ItemModel::Bandage),
            ("item.food", ItemModel::Ration),
            ("item.remains.corpse", ItemModel::Corpse),
            ("item.writing.seal", ItemModel::Seal),
            ("item.currency.coin", ItemModel::Coins),
            ("item.writing.tablet", ItemModel::Tablet),
            ("item.consumable.potion", ItemModel::Potion),
            ("item.jewelry.ring", ItemModel::Ring),
            ("item.jewelry.amulet", ItemModel::Amulet),
            ("item.writing.scroll", ItemModel::Scroll),
            ("item.writing.spellbook", ItemModel::Spellbook),
            ("item.focus.wand", ItemModel::Wand),
            ("item.gem.common", ItemModel::Gem),
            ("item.tool", ItemModel::Pick),
            ("item.container.pouch", ItemModel::Pouch),
        ])
    })
}

/// Resolve only palette-approved appearance, with dotted-prefix inheritance.
pub fn actor_model(palette: &Palette, actor: &ActorView) -> CreatureModel {
    creature_model(palette, actor.asset.as_deref())
}

/// Resolve an approved asset through dotted parents, otherwise use a placeholder.
/// The display name never participates in this lookup.
pub fn creature_model(palette: &Palette, asset: Option<&str>) -> CreatureModel {
    palette
        .resolve(creatures(), asset)
        .copied()
        .unwrap_or(CreatureModel::Placeholder)
}

/// Distinct non-placeholder creature archetypes currently approved by `palette`.
pub(crate) fn palette_creatures(palette: &Palette, chapel_ethereal: bool) -> Vec<CreatureModel> {
    if palette.stale() {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    let mut models = Vec::new();
    for asset in palette.assets() {
        let Some(&base) = creatures().get(asset) else {
            continue;
        };
        let model = if chapel_ethereal
            && Livery::split_asset(asset).map_or(asset, |(base, _)| base)
                == "creature.undead.incorporeal.ghost.chapel"
            && base == CreatureModel::Ghost
        {
            CreatureModel::SolidGhost
        } else {
            base
        };
        if model != CreatureModel::Placeholder && seen.insert(model) {
            models.push(model);
        }
    }
    models
}

/// Class is a disclosed shape fallback; display text never identifies a model.
pub fn item_model(palette: &Palette, item: &ItemView) -> ItemModel {
    item_shape(palette, item.class, item.asset.as_deref())
}

/// Use only the sampled visual recipe, never the real item's class or corpse.
pub fn object_model(palette: &Palette, presentation: &ObjectPresentation) -> ItemModel {
    match presentation.kind {
        ObjectPresentationKind::Item { class } => {
            item_shape(palette, class, presentation.asset.as_deref())
        }
        ObjectPresentationKind::Stairs => ItemModel::Stairs,
    }
}

/// Effects never substitute a plausible-but-unknown weapon silhouette.
pub fn effect_object_model(palette: &Palette, object: &ObjectPresentation) -> Option<ItemModel> {
    palette
        .resolve(items(), object.asset.as_deref())
        .copied()
        .filter(|model| *model != ItemModel::ShortSword)
}

fn item_shape(palette: &Palette, class: ItemClass, asset: Option<&str>) -> ItemModel {
    if let Some(model) = palette.resolve(items(), asset) {
        return *model;
    }
    match class {
        ItemClass::Weapon => ItemModel::ShortSword,
        ItemClass::Armor => ItemModel::RingMail,
        ItemClass::Potion => ItemModel::Potion,
        ItemClass::Food => ItemModel::Ration,
        ItemClass::Corpse => ItemModel::Corpse,
        ItemClass::Tool => ItemModel::Pick,
        ItemClass::Amulet => ItemModel::Amulet,
        ItemClass::Ring => ItemModel::Ring,
        ItemClass::Scroll => ItemModel::Scroll,
        ItemClass::Spellbook => ItemModel::Spellbook,
        ItemClass::Wand => ItemModel::Wand,
        ItemClass::Coin => ItemModel::Coins,
        ItemClass::Gem => ItemModel::Gem,
        ItemClass::Misc => ItemModel::Placeholder,
    }
}

/// Each occupied slot keeps its own public paint after transfer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WearFinishes {
    pub shirt: Option<Livery>,
    pub head: Option<Livery>,
    pub hands: Option<Livery>,
    pub feet: Option<Livery>,
    pub back: Option<Livery>,
    pub body: Option<Livery>,
}

/// Visible equipment as the renderer places it on a body, from the disclosed
/// worn list. Slots the renderer cannot place are ignored, never moved to
/// another part of the body; an empty list leaves the body's own costume.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Wearing {
    pub finishes: WearFinishes,
    pub shirt_look: Option<crate::WearableLook>,
    pub hands_look: Option<crate::WearableLook>,
    pub back_look: Option<crate::WearableLook>,
    /// Palette-approved physical looks, independent of item effects.
    pub head_look: Option<crate::WearableLook>,
    pub feet_look: Option<crate::WearableLook>,
    pub head: Option<ItemModel>,
    pub body: Option<ItemModel>,
    pub hands: Option<ItemModel>,
    pub feet: Option<ItemModel>,
    pub back: Option<ItemModel>,
    pub shield: Option<ItemModel>,
    pub shield_livery: Option<tor_protocol::livery::Livery>,
    pub guard_livery: Option<tor_protocol::livery::Livery>,
    /// Main and off hand, by weapon socket occurrence.
    pub weapons: [Option<ItemModel>; 2],
    pub weapon_surfaces: [ItemSurface; 2],
}

impl Wearing {
    /// Physical hand presentation in right, left order. Weapon socket
    /// occurrences retain their preferred hands; the shield reserves the
    /// left. If the first socket is empty, a shield wearer may hold the
    /// second weapon in the free right hand. This is visual placement only,
    /// not the character's designated default attack or equip permission.
    pub fn held_grips(&self) -> [Option<(ItemModel, ItemSurface)>; 2] {
        let mut grips =
            std::array::from_fn(|i| self.weapons[i].map(|model| (model, self.weapon_surfaces[i])));
        if self.shield.is_some() {
            let secondary = grips[1].take();
            if grips[0].is_none() {
                grips[0] = secondary;
            }
        }
        grips
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Resolve each disclosed piece through the palette, as ground items are.
pub fn wearing(palette: &Palette, worn: &[WornView]) -> Wearing {
    let mut result = Wearing::default();
    for piece in worn {
        let model = palette
            .resolve(items(), piece.asset.as_deref())
            .copied()
            .unwrap_or(match piece.class {
                // An unfamiliar weapon still shows whether it shoots.
                ItemClass::Weapon if piece.ranged => ItemModel::Shortbow,
                ItemClass::Weapon => ItemModel::ShortSword,
                _ => ItemModel::RingMail,
            });
        let asset = piece.asset.as_deref();
        let look = || crate::wearables::resolve(palette, asset, &piece.slot);
        let finish = || {
            let key = asset.filter(|key| key.starts_with("item.armor."))?;
            if crate::wearables::from_asset(key).is_some_and(|style| style.slot() != piece.slot) {
                return None;
            }
            palette.livery(Some(key))
        };
        match (piece.slot.as_str(), piece.occurrence) {
            ("shirt", 0) => {
                result.shirt_look = look();
                result.finishes.shirt = result.shirt_look.and_then(|_| finish());
            }
            ("head_armor", 0) => {
                result.head = Some(model);
                result.head_look = look();
                result.finishes.head = finish();
            }
            ("body_armor", 0) => {
                result.body = Some(model);
                result.finishes.body = finish();
            }
            ("hands_armor", 0) => {
                result.hands = Some(model);
                result.hands_look = look();
                result.finishes.hands = finish();
            }
            ("feet_armor", 0) => {
                result.feet = Some(model);
                result.feet_look = look();
                result.finishes.feet = finish();
            }
            ("cloak", 0) => {
                result.back = Some(model);
                result.back_look = look();
                result.finishes.back = finish();
            }
            ("shield", 0) => {
                result.shield = Some(model);
                if model == ItemModel::Shield {
                    result.shield_livery = finish();
                }
            }
            ("weapon", n @ (0 | 1)) => {
                result.weapons[usize::from(n)] = Some(model);
                result.weapon_surfaces[usize::from(n)] = surface_for_asset(palette, model, asset);
            }
            _ => {}
        }
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn held_grips_resolve_the_shield_conflict_without_losing_socket_priority() {
        let mut worn = Wearing {
            weapons: [Some(ItemModel::Mace), Some(ItemModel::Wand)],
            weapon_surfaces: [ItemSurface::Neutral, ItemSurface::Wand(2)],
            ..Default::default()
        };
        let mace = Some((ItemModel::Mace, ItemSurface::Neutral));
        let wand = Some((ItemModel::Wand, ItemSurface::Wand(2)));
        assert_eq!(worn.held_grips(), [mace, wand]);
        worn.weapons[0] = None;
        assert_eq!(worn.held_grips(), [None, wand]);
        worn.shield = Some(ItemModel::Shield);
        assert_eq!(worn.held_grips(), [wand, None]);
        worn.weapons[0] = Some(ItemModel::Mace);
        assert_eq!(worn.held_grips(), [mace, None]);
    }

    #[test]
    fn flying_objects_require_admitted_nonplaceholder_recipes() {
        use tor_protocol::{
            ItemClass, ObjectPresentation, ObjectPresentationKind, PaletteBody, PaletteUpdate,
        };
        let mut palette = Palette::default();
        let mut object = ObjectPresentation {
            name: "not a model selector".into(),
            asset: Some("item.weapon.arrow".into()),
            kind: ObjectPresentationKind::Item {
                class: ItemClass::Weapon,
            },
        };
        assert_eq!(effect_object_model(&palette, &object), None);
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: ["item.weapon.arrow".into(), "item.weapon.unknown".into()]
                    .into_iter()
                    .collect(),
            },
        });
        assert_eq!(
            effect_object_model(&palette, &object),
            Some(ItemModel::Arrow)
        );
        object.asset = Some("item.weapon.unknown".into());
        assert_eq!(effect_object_model(&palette, &object), None);
        object.asset = Some("item.weapon.arrow".into());
        palette.apply(&PaletteUpdate {
            revision: 2,
            body: PaletteBody::Full {
                assets: Default::default(),
            },
        });
        assert_eq!(effect_object_model(&palette, &object), None);
    }

    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use tor_protocol::{PaletteBody, PaletteUpdate};

    #[test]
    fn item_variants_inherit_the_nearest_public_shape() {
        for (asset, shape) in [
            ("item.weapon.bow.unfamiliar", ItemModel::Shortbow),
            ("item.weapon.sword.great.unfamiliar", ItemModel::Greatsword),
            ("item.focus.staff.obsidian", ItemModel::Staff),
            ("item.focus.unfamiliar", ItemModel::Wand),
            ("item.writing.unfamiliar", ItemModel::Scroll),
            ("item.consumable.potion.unfamiliar", ItemModel::Potion),
            ("item.jewelry.ring.unfamiliar", ItemModel::Ring),
        ] {
            assert_eq!(items().get(asset), Some(&shape), "{asset}");
        }
        assert_eq!(items().get("item.unfamiliar"), None);
    }

    #[test]
    fn rogue_distinct_physical_shapes_resolve_without_names_or_identity() {
        let cases = [
            (
                "item.weapon.sword.long",
                ItemClass::Weapon,
                ItemModel::LongSword,
            ),
            ("item.weapon.dagger", ItemClass::Weapon, ItemModel::Dagger),
            ("item.weapon.scythe", ItemClass::Weapon, ItemModel::Scythe),
            (
                "item.weapon.bow.crossbow",
                ItemClass::Weapon,
                ItemModel::Crossbow,
            ),
            (
                "item.weapon.bow.short",
                ItemClass::Weapon,
                ItemModel::Shortbow,
            ),
            ("item.weapon.arrow", ItemClass::Weapon, ItemModel::Arrow),
            (
                "item.weapon.sword.great",
                ItemClass::Weapon,
                ItemModel::Greatsword,
            ),
            ("item.weapon.spear", ItemClass::Weapon, ItemModel::Spear),
            ("item.weapon.dart", ItemClass::Weapon, ItemModel::Dart),
            (
                "item.weapon.shuriken",
                ItemClass::Weapon,
                ItemModel::Shuriken,
            ),
            ("item.food.fruit", ItemClass::Food, ItemModel::Fruit),
            ("item.tool.torch", ItemClass::Tool, ItemModel::Torch),
            ("item.focus.staff", ItemClass::Wand, ItemModel::Staff),
            ("item.focus.wand", ItemClass::Wand, ItemModel::Wand),
        ];
        let mut palette = Palette::default();
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: cases.iter().map(|(asset, _, _)| (*asset).into()).collect(),
            },
        });
        for (asset, class, expected) in cases {
            assert_eq!(
                item_shape(&palette, class, Some(asset)),
                expected,
                "{asset}"
            );
            // The worn path must use the same public cosmetic asset, including
            // devices whose disclosed class is Wand rather than Weapon.
            if matches!(class, ItemClass::Weapon | ItemClass::Wand) {
                assert_eq!(
                    wearing(&palette, &[piece("weapon", 0, class, asset)]).weapons[0],
                    Some(expected),
                    "{asset}"
                );
            }
        }
        // Absence from a current palette still obeys the disclosed class
        // fallback; new precise recipes cannot bypass palette authority.
        assert_eq!(
            item_shape(
                &Palette::default(),
                ItemClass::Weapon,
                Some("item.weapon.bow.short")
            ),
            ItemModel::ShortSword
        );
    }

    #[test]
    fn hierarchical_surfaces_are_family_bounded_and_worn_devices_use_public_assets() {
        assert_eq!(
            item_surface(ItemModel::Potion, "item.consumable.potion.amber"),
            ItemSurface::Potion(0)
        );
        assert_eq!(
            item_surface(ItemModel::Potion, "item.consumable.potion.amber.cloudy"),
            ItemSurface::Potion(0)
        );
        assert_eq!(
            item_surface(ItemModel::Ring, "item.jewelry.ring.ruby"),
            ItemSurface::Ring(8)
        );
        assert_eq!(
            item_surface(ItemModel::Potion, "item.jewelry.ring.ruby"),
            ItemSurface::Neutral
        );
        assert_eq!(
            item_surface(ItemModel::Potion, "item.consumable.potion.unknown"),
            ItemSurface::Neutral
        );
        assert_eq!(
            item_surface(ItemModel::Potion, "potion of healing"),
            ItemSurface::Neutral
        );
        let mut palette = Palette::default();
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: [
                    "item.focus.wand.silver".into(),
                    "item.focus.staff.oak".into(),
                ]
                .into_iter()
                .collect(),
            },
        });
        let mut wand = piece("weapon", 0, ItemClass::Wand, "item.focus.wand.silver");
        wand.appearance = "arbitrary translated public label".into();
        let mut staff = piece("weapon", 1, ItemClass::Wand, "item.focus.staff.oak");
        staff.appearance = "unrelated display label".into();
        let result = wearing(&palette, &[wand, staff]);
        assert_eq!(
            result.weapon_surfaces,
            [ItemSurface::Wand(10), ItemSurface::Staff(8)]
        );
        assert_eq!(
            result.weapons,
            [Some(ItemModel::Wand), Some(ItemModel::Staff)]
        );
        assert_eq!(
            surface_for_asset(
                &Palette::default(),
                ItemModel::Potion,
                Some("item.consumable.potion.amber")
            ),
            ItemSurface::Neutral
        );
    }

    /// The monsters the Rogue scenario names in its dungeon asset list; the
    /// player's own body is named elsewhere in the manifest.
    fn rogue_creature_assets() -> BTreeSet<String> {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../scenarios/rogue-exploration/scenario.toml");
        let text = std::fs::read_to_string(&manifest).expect("rogue scenario manifest");
        let dungeon = text
            .split("dungeon = [")
            .nth(1)
            .and_then(|rest| rest.split(']').next())
            .expect("dungeon asset list");
        dungeon
            .split('"')
            .filter(|token| token.starts_with("creature."))
            .map(str::to_owned)
            .collect()
    }

    fn piece(slot: &str, occurrence: u8, class: ItemClass, asset: &str) -> WornView {
        WornView {
            slot: slot.into(),
            occurrence,
            class,
            appearance: "seen".into(),
            asset: Some(asset.into()),
            ranged: false,
        }
    }

    #[test]
    fn an_unfamiliar_weapon_that_shoots_is_drawn_as_a_bow() {
        let palette = Palette::default();
        let mut bow = piece("weapon", 0, ItemClass::Weapon, "item.weapon.unknown");
        bow.ranged = true;
        let blade = piece("weapon", 1, ItemClass::Weapon, "item.weapon.unknown");
        assert_eq!(
            wearing(&palette, &[bow, blade]).weapons,
            [Some(ItemModel::Shortbow), Some(ItemModel::ShortSword)]
        );
    }

    #[test]
    fn livery_follows_each_wearable_and_both_weapons_independently() {
        let mut worn = vec![
            piece("body_armor", 0, ItemClass::Armor, "item.armor.plate"),
            piece(
                "shirt",
                0,
                ItemClass::Armor,
                "item.armor.shirt.hawaiian-shirt",
            ),
            piece("head_armor", 0, ItemClass::Armor, "item.armor.head.fedora"),
            piece(
                "hands_armor",
                0,
                ItemClass::Armor,
                "item.armor.hands.riding-gloves",
            ),
            piece(
                "feet_armor",
                0,
                ItemClass::Armor,
                "item.armor.feet.jackboots",
            ),
            piece("cloak", 0, ItemClass::Armor, "item.armor.cloak.robe"),
            piece("weapon", 0, ItemClass::Weapon, "item.weapon.mace"),
            piece("weapon", 1, ItemClass::Wand, "item.focus.staff.oak"),
        ];
        let mut palette = Palette::default();
        for (piece, (_, finish)) in worn.iter_mut().zip(Livery::PRESETS) {
            piece.asset = Some(finish.asset(piece.asset.as_deref().unwrap()).unwrap());
        }
        assert_eq!(wearing(&palette, &worn).finishes, WearFinishes::default());
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: worn.iter().filter_map(|p| p.asset.clone()).collect(),
            },
        });
        let result = wearing(&palette, &worn);
        let f = result.finishes;
        for (i, finish) in [f.body, f.shirt, f.head, f.hands, f.feet, f.back]
            .into_iter()
            .enumerate()
        {
            assert_eq!(finish, Some(Livery::PRESETS[i].1));
            let ground = surface_for_asset(
                &palette,
                item_shape(&palette, worn[i].class, worn[i].asset.as_deref()),
                worn[i].asset.as_deref(),
            );
            assert_eq!(ground.finish(), finish);
            if i != 0 {
                assert_eq!(ground.wearable().unwrap().slot(), worn[i].slot);
            }
        }
        assert_eq!(result.shirt_look, Some(crate::WearableLook::HawaiianShirt));
        assert_eq!(result.back_look, Some(crate::WearableLook::Robe));
        for (i, surface) in result.weapon_surfaces.into_iter().enumerate() {
            assert_eq!(surface.finish(), Some(Livery::PRESETS[i + 6].1));
            assert_eq!(
                surface,
                surface_for_asset(
                    &palette,
                    result.weapons[i].unwrap(),
                    worn[i + 6].asset.as_deref()
                )
            );
        }
        assert_eq!(result.weapon_surfaces[1].base(), ItemSurface::Staff(8));
        assert_eq!(
            item_surface(ItemModel::Mace, worn[0].asset.as_deref().unwrap()),
            ItemSurface::Neutral
        );
        assert!(wearing(&palette, &[]).is_empty());
    }

    #[test]
    fn livery_on_captured_shield_survives_removal_and_requires_palette_approval() {
        use tor_protocol::livery::SHIELD;
        let id = Livery::CRIMSON.asset(SHIELD).unwrap();
        let piece = piece("shield", 0, ItemClass::Armor, &id);
        let mut palette = Palette::default();
        assert!(wearing(&palette, std::slice::from_ref(&piece))
            .shield_livery
            .is_none());
        palette.apply(&tor_protocol::PaletteUpdate {
            revision: 1,
            body: tor_protocol::PaletteBody::Full {
                assets: [id.clone()].into(),
            },
        });
        let worn = wearing(&palette, &[piece]);
        assert_eq!(worn.shield, Some(ItemModel::Shield));
        assert_eq!(worn.shield_livery, Some(Livery::CRIMSON));
        assert_eq!(
            surface_for_asset(&palette, ItemModel::Shield, Some(&id)),
            ItemSurface::Shield(Livery::CRIMSON)
        );
        assert!(wearing(&palette, &[]).is_empty());
    }

    #[test]
    fn worn_pieces_resolve_by_slot_and_unplaceable_ones_are_ignored() {
        let mut palette = Palette::default();
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: ["item.armor", "item.weapon"].map(String::from).into(),
            },
        });
        let worn = [
            piece("body_armor", 0, ItemClass::Armor, "item.armor.mail"),
            piece("weapon", 0, ItemClass::Weapon, "item.weapon.mace"),
            piece("weapon", 1, ItemClass::Weapon, "item.weapon"),
            piece("weapon", 2, ItemClass::Weapon, "item.weapon"),
            piece("tail_armor", 0, ItemClass::Armor, "item.armor"),
        ];
        let resolved = wearing(&palette, &worn);
        assert_eq!(
            resolved,
            Wearing {
                body: Some(ItemModel::RingMail),
                // The palette approves only "item.weapon": the mace asset falls
                // back by prefix, never past what the palette allows.
                weapons: [Some(ItemModel::ShortSword), Some(ItemModel::ShortSword)],
                ..Wearing::default()
            },
            "a third weapon socket and an unknown slot are not moved elsewhere"
        );
        assert!(
            wearing(&palette, &[]).is_empty(),
            "nothing disclosed, nothing worn"
        );
    }

    #[test]
    fn ghost_optics_are_explicit_disclosed_appearances() {
        let mut palette = Palette::default();
        let assets = [
            "creature.undead.incorporeal.ghost",
            "creature.undead.incorporeal.ghost.solid",
        ];
        assert_eq!(
            creature_model(&palette, Some(assets[0])),
            CreatureModel::Placeholder
        );
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: assets.into_iter().map(str::to_owned).collect(),
            },
        });
        assert_eq!(
            creature_model(&palette, Some(assets[0])),
            CreatureModel::Ghost
        );
        assert_eq!(
            creature_model(&palette, Some(assets[1])),
            CreatureModel::SolidGhost
        );
    }

    #[test]
    fn canonical_models_have_unique_keys_and_explicit_parent_fallbacks() {
        let keys: BTreeSet<_> = CREATURE_RECIPES.iter().map(|&(key, _)| key).collect();
        assert_eq!(keys.len(), CREATURE_RECIPES.len());
        for key in &keys {
            if let Some((parent, _)) = key.rsplit_once('.') {
                assert!(keys.contains(parent), "missing parent of {key}");
            }
        }
        let aliases = tor_client_common::ROGUE_CREATURE_ALIASES;
        assert_eq!(aliases.len(), 26);
        let assets = rogue_creature_assets();
        for &(alias, key) in aliases {
            assert!(
                assets.contains(alias) && keys.contains(key),
                "{alias} -> {key}"
            );
            assert_eq!(creatures().get(alias), creatures().get(key));
        }
        for (key, expected) in [
            ("creature.humanoid.goblinoid.unknown", CreatureModel::Goblin),
            ("creature.giant.unknown.guard", CreatureModel::Giant),
            ("creature.unknown", CreatureModel::Placeholder),
        ] {
            assert_eq!(creatures().get(key), Some(&expected));
        }
    }

    #[test]
    fn every_rogue_monster_resolves_to_its_own_model() {
        let assets = rogue_creature_assets();
        assert_eq!(assets.len(), 26, "one asset per Rogue monster: {assets:?}");
        let mut palette = Palette::default();
        palette.apply(&PaletteUpdate {
            revision: 1,
            body: PaletteBody::Full {
                assets: assets.clone(),
            },
        });
        let mut owners: BTreeMap<String, &str> = BTreeMap::new();
        for asset in &assets {
            let model = creature_model(&palette, Some(asset));
            assert!(
                !matches!(model, CreatureModel::Placeholder | CreatureModel::Humanoid),
                "{asset} has no model of its own: {model:?}"
            );
            if let Some(other) = owners.insert(format!("{model:?}"), asset) {
                panic!("{asset} and {other} share the {model:?} model");
            }
        }
    }
}
