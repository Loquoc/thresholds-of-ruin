//! Equipment shares its wearer's canvas. The same livery and slot rules
//! apply to the resting cutouts and to the moving hand and boot anchors.
use super::{motion::Pose, Actor, CreatureModel, Tile, EDGE};
use tor_client_3d_model::{ItemModel, WearableLook, Wearing};
use tor_protocol::livery::{Emblem, Livery, Metal, Rgb};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Piece {
    Helm = 64,
    Leather,
    Mail,
    Plate,
    Shield,
    Cloak,
    Gloves,
    Boots,
    Mace,
    Blade,
    Dagger,
    Greatsword,
    Spear,
    Bow,
    Crossbow,
    Wand,
    Staff,
    Torch,
    Scythe,
    Pick,
    Book,
    Shirt,
    Pouch,
    Hat,
}

fn grip(model: ItemModel) -> Option<Piece> {
    use ItemModel::*;
    Some(match model {
        ShortSword | LongSword => Piece::Blade,
        Greatsword => Piece::Greatsword,
        Dagger => Piece::Dagger,
        Mace => Piece::Mace,
        Scythe => Piece::Scythe,
        Shortbow => Piece::Bow,
        Crossbow => Piece::Crossbow,
        Spear => Piece::Spear,
        Wand => Piece::Wand,
        Staff => Piece::Staff,
        Pick => Piece::Pick,
        Torch => Piece::Torch,
        Spellbook => Piece::Book,
        Pouch => Piece::Pouch,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Anchors {
    Clothes,
    Uniform,
    Robe,
    Hands,
}

fn anchors(actor: &Actor) -> Option<Anchors> {
    use CreatureModel::*;
    Some(match actor.model {
        Human | Humanoid | Scout | DarkElf => Anchors::Clothes,
        Placeholder if actor.is_self => Anchors::Clothes,
        Sentinel | RedSentinel | BlueSentinel => Anchors::Uniform,
        Mage | RedMage => Anchors::Robe,
        Goblin | Hobgoblin | Orc | Troll | Giant | HornedReaper | Skeleton | Zombie | Vampire
        | Leprechaun | Nymph | Medusa | DarkAngel => Anchors::Hands,
        // A biped's anchors do not fit the other body plans.
        _ => return None,
    })
}

fn shown_grips(who: &Actor) -> [Option<(Piece, Option<Livery>)>; 2] {
    if anchors(who).is_none() {
        return [None; 2];
    }
    who.wearing.held_grips().map(|held| {
        let (kind, surface) = held?;
        Some((grip(kind)?, surface.finish()))
    })
}

pub(super) fn has_bow(who: &Actor) -> bool {
    shown_grips(who)
        .into_iter()
        .flatten()
        .any(|(piece, _)| matches!(piece, Piece::Bow | Piece::Crossbow))
}

/// The silhouette of a melee stroke, independent of whether it connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swing {
    Crescent,
    Claw,
    Blunt,
    Bite,
}

pub fn swing(who: &Actor) -> Swing {
    use CreatureModel::*;
    if let Some((piece, _)) = shown_grips(who).into_iter().flatten().next() {
        return match piece {
            Piece::Blade | Piece::Dagger | Piece::Greatsword | Piece::Scythe => Swing::Crescent,
            _ => Swing::Blunt,
        };
    }
    match who.model {
        Troll | Yeti | Zombie | Wraith | Kestrel | Griffin | Jabberwock | HornedReaper | Imp
        | Drider => Swing::Claw,
        Vampire | Serpent | Snake | Rattlesnake | Bat | Bird | Emu | Dragon | DragonWhelp
        | Hellhound | Salamander | Beetle | Spider | Aquator | Flytrap | Xeroc => Swing::Bite,
        _ => Swing::Blunt,
    }
}

pub(super) fn dress(tile: &mut Tile, actor: &Actor, frame: Pose) {
    use CreatureModel::*;
    let model = actor.model;
    let wearing = &actor.wearing;
    let Some(shape) = anchors(actor) else { return };
    if shape != Anchors::Hands {
        if let Some(livery) = wearing.guard_livery {
            let cloth = match model {
                RedSentinel | RedMage => RED,
                BlueSentinel => BLUE,
                Mage | DarkElf => VIOLET,
                Scout => GREEN,
                _ => TEAL,
            };
            dye(tile, cloth, livery.primary);
            if shape == Anchors::Uniform {
                dye(tile, STEEL, livery.metal.map(metal));
                dye(tile, GOLD, livery.trim);
            }
        }
        if shape != Anchors::Robe {
            clothes(tile, wearing, frame);
        }
    }

    for (hand, held) in shown_grips(actor).into_iter().enumerate() {
        if let Some((piece, finish)) = held {
            layer(tile, piece, frame, finish, hand != 0);
        }
    }
    if wearing.shield.is_some() {
        // A shield keeps its own markings, even after changing hands.
        layer(tile, Piece::Shield, frame, wearing.shield_livery, false);
    }
}

fn clothes(tile: &mut Tile, worn: &Wearing, frame: Pose) {
    let finish = &worn.finishes;
    if worn.back.is_some() {
        layer(tile, Piece::Cloak, frame, finish.back, false);
    }
    if worn.head.is_some() {
        let piece = match worn.head_look {
            Some(WearableLook::LeatherHat | WearableLook::Fedora | WearableLook::ConicalHat) => {
                Piece::Hat
            }
            _ => Piece::Helm,
        };
        layer(tile, piece, frame, finish.head, false);
    }
    if let Some(body) = worn.body {
        let piece = match body {
            ItemModel::LeatherArmor | ItemModel::StuddedLeather => Piece::Leather,
            ItemModel::PlateMail | ItemModel::BandedMail | ItemModel::SplintMail => Piece::Plate,
            _ => Piece::Mail,
        };
        layer(tile, piece, frame, finish.body, false);
    } else if worn.shirt_look.is_some() {
        layer(tile, Piece::Shirt, frame, finish.shirt, false);
    }
    if worn.feet.is_some() {
        layer(tile, Piece::Boots, frame, finish.feet, false);
    }
    if worn.hands.is_some() {
        layer(tile, Piece::Gloves, frame, finish.hands, false);
    }
}

fn layer(target: &mut Tile, piece: Piece, frame: Pose, livery: Option<Livery>, offhand: bool) {
    let mut art = frame.gear(piece as usize, offhand);
    if let Some(finish) = livery {
        dye(&mut art, TEAL, finish.primary);
        dye(&mut art, STEEL, finish.metal.map(metal));
        dye(&mut art, GOLD, finish.trim);
        if piece == Piece::Shield {
            if let Some(mark) = finish.emblem {
                emblem(&mut art, mark, finish);
            }
        } else {
            dye(&mut art, HIDE, finish.leather);
        }
    }
    for (pixel, &stamp) in target.0.iter_mut().zip(art.0.iter()) {
        if stamp != 0 {
            *pixel = stamp;
        }
    }
}

// Five painted values from deep shade to rim light. Replacing only the
// selected ramp preserves the eyes, outline and material shading.
type Ramp = [u32; 5];
const TEAL: Ramp = [0x163552, 0x12606d, 0x1b9291, 0x53d5b7, 0xaff4d1];
const RED: Ramp = [0x541937, 0x95203e, 0xcf333d, 0xf36e3b, 0xffa641];
const BLUE: Ramp = [0x243675, 0x355fc0, 0x6097e0, 0x92daf0, 0xd3f5fb];
const VIOLET: Ramp = [0x21203a, 0x412765, 0x7346a3, 0xab71dc, 0xd59bfb];
const GREEN: Ramp = [0x1c4337, 0x326643, 0x5b9943, 0x95c84d, 0xc4df62];
const GOLD: Ramp = [0xc27342, 0xffa641, 0xffcf54, 0xffed98, 0xfff7da];
const HIDE: Ramp = [0x3f2230, 0x6e3437, 0x96513a, 0xc27342, 0xe69858];
const STEEL: Ramp = [0x343453, 0x465575, 0x748cb2, 0xa8c8d2, 0xdce6d7];

fn metal(value: Metal) -> Rgb {
    use Metal::*;
    Rgb::hex(match value {
        DarkSteel => 0x485267,
        PolishedSteel => 0x92abc6,
        Bronze => 0xc78c43,
        Iron => 0x696981,
        SilveredSteel => 0xbfced6,
        BlackenedSteel => 0x333245,
        WeatheredIron => 0x8e746b,
        AgedBronze => 0x916543,
        FrostedSteel => 0x84bacd,
    })
}

fn shade(base: Rgb, other: Rgb, parts: u16) -> u32 {
    let [r, g, b] = std::array::from_fn(|i| {
        ((u16::from(base.0[i]) * (4 - parts) + u16::from(other.0[i]) * parts) / 4) as u8
    });
    u32::from_be_bytes([0, r, g, b]).max(1)
}

fn dye(tile: &mut Tile, source: Ramp, color: Option<Rgb>) {
    let Some(base) = color else { return };
    let dark = Rgb::hex(0x111327);
    let light = Rgb::hex(0xfff7da);
    let target = [
        shade(base, dark, 3),
        shade(base, dark, 1),
        shade(base, light, 0),
        shade(base, light, 1),
        shade(base, light, 3),
    ];
    for pixel in &mut tile.0 {
        if let Some(i) = source.iter().position(|&ink| ink == *pixel) {
            *pixel = target[i];
        }
    }
}

fn emblem(tile: &mut Tile, mark: Emblem, finish: Livery) {
    use Emblem::*;
    let rows = match mark {
        Lion => [0b11011, 0b11111, 0b10101, 0b11111, 0b01110],
        FleurDeLis => [0b00100, 0b01110, 0b10101, 0b01110, 0b00100],
        OakLeaf => [0b00100, 0b01110, 0b11111, 0b01110, 0b01000],
        Crown => [0b00100, 0b10101, 0b11111, 0b01110, 0b01110],
        Sun => [0b10101, 0b01110, 0b11111, 0b01110, 0b10101],
        Star => [0b00100, 0b11111, 0b01110, 0b01010, 0b10001],
        Raven => [0b11011, 0b10101, 0b01110, 0b00100, 0b00110],
        Anvil => [0b00011, 0b11111, 0b01110, 0b00100, 0b01110],
        Antlers => [0b10001, 0b10101, 0b10001, 0b01110, 0b00100],
        Snowflake => [0b10101, 0b01010, 0b11111, 0b01010, 0b10101],
    };
    let field = finish.primary.unwrap_or(Rgb::hex(TEAL[2]));
    let motif = finish
        .secondary
        .or(finish.trim)
        .unwrap_or(Rgb::hex(GOLD[3]));
    // The upper edge of the shield moves with its bearer's arm. Its first
    // outlined pixel is four rows above the top left of the device.
    let top = tile.0.iter().position(|&ink| ink != 0).expect("shield rim");
    for (y, bits) in rows.into_iter().enumerate() {
        for x in 0..5 {
            let ink = if bits & (1 << x) == 0 { field } else { motif };
            tile.put(
                (top % EDGE) as i32 + x,
                (top / EDGE + y + 4) as i32,
                shade(ink, field, 0),
            );
        }
    }
}
