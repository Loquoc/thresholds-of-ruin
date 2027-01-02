//! Equipment shares its wearer's canvas. The same livery and slot rules
//! apply to the resting cutouts and to the moving hand and boot anchors.
use super::{Actor, CreatureModel, EDGE, Tile, grip_layout::GripLayout, motion::Pose};
use tor_client_3d_model::{ItemModel, ItemSurface, WearableLook, Wearing};
use tor_protocol::livery::{Emblem, Livery, Metal, Rgb};
mod footwear;
mod headwear;
mod slot_art;
mod torso;
use headwear::HeadBase;
use torso::TorsoBase;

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
enum ClothingLayout {
    Clothes,
    Uniform,
    Robe,
    HeadAndTorso,
    TorsoOnly,
    None,
}

/// Each compatible outfit declares its visible slots and their compositing
/// order. Fitted silhouettes are slot-specific, not a separate dressing path.
#[derive(Clone, Copy)]
enum ClothingLayer {
    Back,
    Head,
    Torso,
    Feet(FootwearFit),
    Hands,
}

#[derive(Clone, Copy)]
enum FootwearFit {
    Ordinary,
    Robe,
}

impl ClothingLayout {
    fn has_torso(self) -> bool {
        self.layers()
            .iter()
            .any(|layer| matches!(layer, ClothingLayer::Torso))
    }

    fn has_head(self) -> bool {
        self.layers()
            .iter()
            .any(|layer| matches!(layer, ClothingLayer::Head))
    }

    fn has_native_livery(self) -> bool {
        matches!(self, Self::Clothes | Self::Uniform | Self::Robe)
    }

    fn layers(self) -> &'static [ClothingLayer] {
        use ClothingLayer::*;
        match self {
            Self::Clothes | Self::Uniform => {
                &[Back, Head, Torso, Feet(FootwearFit::Ordinary), Hands]
            }
            Self::Robe => &[Torso, Head, Feet(FootwearFit::Robe)],
            Self::HeadAndTorso => &[Head, Torso],
            Self::TorsoOnly => &[Torso],
            Self::None => &[],
        }
    }
}

/// Clothing coverage and grasping attachments are independent. A
/// creature with a non-biped lower body can have two visible grips even
/// though the delver's trousers, boots and armor do not fit it.
#[derive(Clone, Copy)]
struct Presentation {
    clothing: ClothingLayout,
    grips: GripLayout,
    head_base: HeadBase,
    torso_base: TorsoBase,
}

fn presentation(actor: &Actor) -> Option<Presentation> {
    use CreatureModel::*;
    let (clothing, grips, head_base, torso_base) = match actor.model {
        Human | Humanoid => (
            ClothingLayout::Clothes,
            GripLayout::STANDARD,
            HeadBase::Native,
            TorsoBase::Native,
        ),
        DarkElf => (
            ClothingLayout::Clothes,
            GripLayout::STANDARD,
            HeadBase::HighCrown,
            TorsoBase::Native,
        ),
        Scout => (
            ClothingLayout::Clothes,
            GripLayout::STANDARD,
            HeadBase::Scout,
            TorsoBase::Native,
        ),
        Placeholder if actor.is_self => (
            ClothingLayout::Clothes,
            GripLayout::STANDARD,
            HeadBase::Native,
            TorsoBase::Native,
        ),
        Sentinel | RedSentinel | BlueSentinel => (
            ClothingLayout::Uniform,
            GripLayout::STANDARD,
            HeadBase::Uniform,
            TorsoBase::Uniform,
        ),
        Mage | RedMage => (
            ClothingLayout::Robe,
            GripLayout::STANDARD,
            HeadBase::Robe,
            TorsoBase::Robe,
        ),
        Hobgoblin => (
            ClothingLayout::HeadAndTorso,
            GripLayout::STANDARD,
            HeadBase::Hobgoblin {
                female: actor.gender == Some(tor_protocol::AppearanceGender::Female),
            },
            TorsoBase::Hobgoblin,
        ),
        Orc => (
            ClothingLayout::TorsoOnly,
            GripLayout::STANDARD,
            HeadBase::Native,
            TorsoBase::Orc,
        ),
        Troll => (
            ClothingLayout::TorsoOnly,
            GripLayout::STANDARD,
            HeadBase::Native,
            TorsoBase::Troll,
        ),
        Goblin | Giant | HornedReaper | Skeleton | Zombie | Vampire | Leprechaun | Nymph
        | Medusa | DarkAngel => (
            ClothingLayout::None,
            GripLayout::STANDARD,
            HeadBase::Native,
            TorsoBase::Native,
        ),
        Centaur => (
            ClothingLayout::None,
            GripLayout::MOUNTED,
            HeadBase::Native,
            TorsoBase::Native,
        ),
        Drider => (
            ClothingLayout::None,
            GripLayout::ARACHNID_UPPER,
            HeadBase::Native,
            TorsoBase::Native,
        ),
        // Do not draw a grasping attachment where the body art does not
        // yet declare one (e.g. a snake's head).
        _ => return None,
    };
    let head_base = if super::body(actor.model, actor.is_self) == super::DELVER {
        HeadBase::Delver
    } else {
        head_base
    };
    Some(Presentation {
        clothing,
        grips,
        head_base,
        torso_base,
    })
}

fn shown_grips(who: &Actor) -> [Option<(Piece, ItemSurface)>; 2] {
    if presentation(who).is_none() {
        return [None; 2];
    }
    grip_pieces(&who.wearing)
}

fn grip_pieces(wearing: &Wearing) -> [Option<(Piece, ItemSurface)>; 2] {
    wearing.held_grips().map(|held| {
        let (kind, surface) = held?;
        Some((grip(kind)?, surface))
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
    let Some(Presentation {
        clothing,
        grips,
        head_base,
        torso_base,
    }) = presentation(actor)
    else {
        return;
    };
    if clothing != ClothingLayout::None {
        let cloth = match model {
            RedSentinel | RedMage => RED,
            BlueSentinel => BLUE,
            Mage | DarkElf => VIOLET,
            Scout => GREEN,
            _ => TEAL,
        };
        // A real torso slot selects its authored underlay. Its shirt
        // fabric and separately owned native head/boots use their own
        // material channels, rather than tinting the flattened result.
        if !clothing.has_torso() || !torso::replace_base(torso_base, tile, wearing, frame, cloth) {
            if let Some(livery) = wearing
                .guard_livery
                .filter(|_| clothing.has_native_livery())
            {
                let (metal, trim) = if clothing == ClothingLayout::Uniform {
                    (livery.metal.map(metal), livery.trim)
                } else {
                    (None, None)
                };
                paint_dyes(
                    tile,
                    [(cloth, livery.primary), (STEEL, metal), (GOLD, trim)],
                );
            }
            if clothing.has_head() && wearing.head.is_some() {
                headwear::apply_base(head_base, tile, frame);
            }
        }
        clothes(tile, wearing, frame, head_base, torso_base, clothing);
    }

    for (hand, held) in grip_pieces(wearing).into_iter().enumerate() {
        if let Some((piece, surface)) = held {
            let art = held_art(piece, frame, surface, hand != 0);
            stamp(tile, &grips.retarget(art, frame, hand));
        }
    }
    if wearing.shield.is_some() {
        // A shield keeps its own markings, even after changing hands.
        let art = gear_art(Piece::Shield, frame, wearing.shield_livery, false);
        stamp(tile, &grips.retarget(art, frame, 1));
    }
}

fn head_art(tile: &mut Tile, worn: &Wearing, frame: Pose, head_base: HeadBase) -> Option<Tile> {
    let finish = &worn.finishes;
    // Select the head's actual authored fit before any outer gear.
    worn.head.map(|_| {
        let piece = match worn.head_look {
            Some(WearableLook::LeatherHat | WearableLook::Fedora | WearableLook::ConicalHat) => {
                Piece::Hat
            }
            _ => Piece::Helm,
        };
        let ordinary = headwear::ordinary_at_seat(head_base, frame, piece);
        if let Some(form) = headwear::form(worn.head_look, piece, frame, &ordinary, head_base) {
            form.apply_base(tile, frame, &ordinary);
            form.finished(piece, finish.head)
        } else {
            let mut art = ordinary;
            finish_gear(&mut art, piece, finish.head);
            art
        }
    })
}

fn clothes(
    tile: &mut Tile,
    worn: &Wearing,
    frame: Pose,
    head_base: HeadBase,
    torso_base: TorsoBase,
    clothing: ClothingLayout,
) {
    let finish = &worn.finishes;
    // Prepare the native crown before stamping any outer slots. The
    // layout controls the order in which independently owned art is drawn.
    let head = if clothing.has_head() {
        head_art(tile, worn, frame, head_base)
    } else {
        None
    };
    for &slot in clothing.layers() {
        match slot {
            ClothingLayer::Back if worn.back.is_some() => {
                layer(tile, Piece::Cloak, frame, finish.back, false);
            }
            ClothingLayer::Head => {
                if let Some(art) = &head {
                    stamp(tile, art);
                }
            }
            ClothingLayer::Torso => torso::apply_layer(torso_base, tile, worn, frame),
            ClothingLayer::Feet(fit) if worn.feet.is_some() => {
                footwear::apply(tile, fit, frame, worn.feet_look, finish.feet);
            }
            ClothingLayer::Hands if worn.hands.is_some() => {
                layer(tile, Piece::Gloves, frame, finish.hands, false);
            }
            _ => {}
        }
    }
}

fn layer(target: &mut Tile, piece: Piece, frame: Pose, livery: Option<Livery>, offhand: bool) {
    stamp(target, &gear_art(piece, frame, livery, offhand));
}

fn gear_art(piece: Piece, frame: Pose, livery: Option<Livery>, offhand: bool) -> Tile {
    let mut art = frame.gear(piece as usize, offhand);
    finish_gear(&mut art, piece, livery);
    art
}

fn finish_gear(art: &mut Tile, piece: Piece, livery: Option<Livery>) {
    if let Some(finish) = livery {
        // Indexed legacy equipment shares one trim/leather ink. Keep its
        // existing first-enabled material order, but never classify a
        // freshly dyed result as an original pixel in another channel.
        let leather = if piece == Piece::Shield {
            None
        } else {
            finish.leather
        };
        paint_dyes(
            art,
            [
                (TEAL, finish.primary),
                (STEEL, finish.metal.map(metal)),
                (GOLD, finish.trim),
                (HIDE, leather),
            ],
        );
        if piece == Piece::Shield {
            if let Some(mark) = finish.emblem {
                emblem(art, mark, finish);
            }
        }
    }
}

fn held_art(piece: Piece, frame: Pose, surface: ItemSurface, offhand: bool) -> Tile {
    let model = match piece {
        Piece::Wand => ItemModel::Wand,
        Piece::Staff => ItemModel::Staff,
        _ => return gear_art(piece, frame, surface.finish(), offhand),
    };
    let Some(ramp) = crate::icons::focus_material_ramp(model, surface) else {
        return gear_art(piece, frame, surface.finish(), offhand);
    };
    let source = frame.gear(piece as usize, offhand);
    let mut art = source.clone();
    finish_gear(&mut art, piece, surface.finish());

    // Assign only existing material-paint channels, based on original
    // cutout pixels. Staff wood and wand head/metal never change silhouette,
    // grip, highlight bands, or the remaining explicitly finished details.
    const STEPS: [usize; 5] = [0, 1, 2, 4, 5];
    for (pixel, &original) in art.0.iter_mut().zip(&source.0) {
        let step = match piece {
            Piece::Staff => HIDE.iter().position(|&color| color == original),
            Piece::Wand => [TEAL, STEEL, BLUE]
                .iter()
                .find_map(|colors| colors.iter().position(|&color| color == original))
                .or_else(|| (original == GREEN[0]).then_some(0)),
            _ => None,
        };
        if let Some(step) = step {
            *pixel = ramp[STEPS[step]];
        }
    }
    art
}

fn stamp(target: &mut Tile, art: &Tile) {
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

fn dyed_ramp(base: Rgb) -> Ramp {
    let dark = Rgb::hex(0x111327);
    let light = Rgb::hex(0xfff7da);
    [
        shade(base, dark, 3),
        shade(base, dark, 1),
        shade(base, light, 0),
        shade(base, light, 1),
        shade(base, light, 3),
    ]
}

/// Each original pixel belongs to at most one enabled source ramp.
/// Earlier enabled channels resolve shared inks in legacy indexed art;
/// explicit authored channels can instead use disjoint source ramps.
fn paint_ramps<const N: usize>(tile: &mut Tile, channels: [(Ramp, Option<Ramp>); N]) {
    let channels = channels.map(|(source, target)| target.map(|target| (source, target)));
    if channels.iter().all(Option::is_none) {
        return;
    }
    for pixel in &mut tile.0 {
        if *pixel == 0 {
            continue;
        }
        for (source, target) in channels.iter().flatten() {
            if let Some(step) = source.iter().position(|&ink| ink == *pixel) {
                *pixel = target[step];
                break;
            }
        }
    }
}

fn paint_dyes<const N: usize>(tile: &mut Tile, channels: [(Ramp, Option<Rgb>); N]) {
    paint_ramps(
        tile,
        channels.map(|(source, color)| (source, color.map(dyed_ramp))),
    );
}

fn remap_color(color: u32, source: Ramp, target: Ramp) -> u32 {
    source
        .iter()
        .position(|&ink| ink == color)
        .map_or(color, |i| target[i])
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

#[cfg(test)]
mod material_tests {
    use super::*;

    #[test]
    fn ordinary_gear_finish_reads_only_original_material_channels() {
        let finish = Livery {
            primary: Some(Rgb::hex(STEEL[2])),
            metal: Some(Metal::Bronze),
            trim: Some(Rgb::hex(HIDE[2])),
            leather: Some(Rgb::hex(0x684ca0)),
            ..Livery::default()
        };
        let palette = [
            (TEAL, dyed_ramp(finish.primary.unwrap())),
            (STEEL, dyed_ramp(metal(finish.metal.unwrap()))),
            (GOLD, dyed_ramp(finish.trim.unwrap())),
            (HIDE, dyed_ramp(finish.leather.unwrap())),
        ];
        for facing in 0..5 {
            for piece in [
                Piece::Shield,
                Piece::Blade,
                Piece::Leather,
                Piece::Book,
                Piece::Hat,
            ] {
                let original = Pose::reference_gear(piece as usize, facing);
                let mut finished = original.clone();
                finish_gear(&mut finished, piece, Some(finish));
                let count = if piece == Piece::Shield { 3 } else { 4 };
                for (&actual, &source) in finished.0.iter().zip(&original.0) {
                    let expected = palette[..count]
                        .iter()
                        .find_map(|(from, to)| {
                            from.iter().position(|&p| p == source).map(|i| to[i])
                        })
                        .unwrap_or(source);
                    assert_eq!(
                        actual, expected,
                        "piece {} facing {facing}, source {source:06x}",
                        piece as usize
                    );
                }
            }
        }
        // Historical indexed assets share one leather midtone and trim shade.
        // Keep precedence when trim is explicit, but let leather-only finishes
        // still paint the source when the trim channel was not supplied.
        let mut overlap = Tile::default();
        overlap.0[0] = GOLD[0];
        finish_gear(
            &mut overlap,
            Piece::Leather,
            Some(Livery {
                leather: finish.leather,
                ..Livery::default()
            }),
        );
        assert_eq!(overlap.0[0], palette[3].1[3]);
    }

    #[test]
    fn native_uniform_and_replacement_shirt_do_not_repaint_custom_cloth_as_metal() {
        use crate::cast::{actor, tests::figure};
        let custom = Livery {
            primary: Some(Rgb::hex(STEEL[2])),
            metal: Some(Metal::Bronze),
            ..Livery::default()
        };
        let mut guard = figure(CreatureModel::Sentinel);
        let neutral = actor(&guard, 0);
        guard.wearing.guard_livery = Some(custom);
        let painted = actor(&guard, 0);
        let cloth = dyed_ramp(custom.primary.unwrap());
        let steel = dyed_ramp(metal(custom.metal.unwrap()));
        let mut witness = 0;
        for (&source, &actual) in neutral.0.iter().zip(&painted.0) {
            if let Some(i) = TEAL.iter().position(|&p| p == source) {
                assert_eq!(actual, cloth[i], "native cloth reinterpreted as metal");
                witness += 1;
            } else if let Some(i) = STEEL.iter().position(|&p| p == source) {
                assert_eq!(actual, steel[i], "native metal channel changed");
            }
        }
        assert!(witness > 12);

        guard.wearing.guard_livery = None;
        guard.wearing.shirt_look = Some(WearableLook::TShirt);
        let neutral = actor(&guard, 0);
        guard.wearing.guard_livery = Some(Livery {
            metal: custom.metal,
            ..Livery::default()
        });
        guard.wearing.finishes.shirt = Some(Livery {
            primary: custom.primary,
            ..Livery::default()
        });
        let painted = actor(&guard, 0);
        let side = (18..22).flat_map(|y| (5..10).chain(23..27).map(move |x| y * EDGE + x));
        let mut witness = 0;
        for i in side {
            if let Some(step) = TEAL.iter().position(|&p| p == neutral.0[i]) {
                assert_eq!(
                    painted.0[i], cloth[step],
                    "shirt sleeve reinterpreted as metal"
                );
                witness += 1;
            }
        }
        assert!(
            witness > 3,
            "fixture must sample independently owned shirt sleeves"
        );
    }

    #[test]
    fn ordinary_material_pass_preserves_every_built_in_finish_on_authored_gear() {
        for (_, finish) in Livery::PRESETS {
            for facing in 0..5 {
                for piece in [
                    Piece::Helm,
                    Piece::Leather,
                    Piece::Mail,
                    Piece::Plate,
                    Piece::Shield,
                    Piece::Cloak,
                    Piece::Gloves,
                    Piece::Boots,
                    Piece::Mace,
                    Piece::Blade,
                    Piece::Dagger,
                    Piece::Greatsword,
                    Piece::Spear,
                    Piece::Bow,
                    Piece::Crossbow,
                    Piece::Wand,
                    Piece::Staff,
                    Piece::Torch,
                    Piece::Scythe,
                    Piece::Pick,
                    Piece::Book,
                    Piece::Shirt,
                    Piece::Pouch,
                    Piece::Hat,
                ] {
                    let source = Pose::reference_gear(piece as usize, facing);
                    let mut old = source.clone();
                    for (from, color) in [
                        (TEAL, finish.primary),
                        (STEEL, finish.metal.map(metal)),
                        (GOLD, finish.trim),
                        (
                            HIDE,
                            if piece == Piece::Shield {
                                None
                            } else {
                                finish.leather
                            },
                        ),
                    ] {
                        if let Some(color) = color {
                            let to = dyed_ramp(color);
                            for pixel in &mut old.0 {
                                *pixel = remap_color(*pixel, from, to);
                            }
                        }
                    }
                    if piece == Piece::Shield {
                        if let Some(mark) = finish.emblem {
                            emblem(&mut old, mark, finish);
                        }
                    }
                    let mut painted = source;
                    finish_gear(&mut painted, piece, Some(finish));
                    assert_eq!(
                        painted, old,
                        "piece {} facing {facing} finish {finish:?}",
                        piece as usize
                    );
                }
            }
        }
    }
}
