//! Original 32-pixel object and command art. One sheet, 16 tiles per row,
//! starting at the upper left. Slot numbers describe this PNG only. The model
//! has already resolved appearances against the observer's palette. No names,
//! effects, hidden identities, or permissions participate here.
use std::{io::Cursor, sync::OnceLock};

use tor_client_3d_model::{ItemModel, ItemSurface, WearableLook};
use tor_protocol::livery::{Emblem, Livery, Metal, Rgb};

use crate::art::Tile;

fn atlas() -> &'static [Tile] {
    static TILES: OnceLock<Vec<Tile>> = OnceLock::new();
    TILES.get_or_init(|| {
        let source = include_bytes!("../assets/icons.png");
        let mut decoder = png::Decoder::new(Cursor::new(source.as_slice()))
            .read_info()
            .expect("embedded icon sheet");
        let mut bytes = vec![0; 512 * 384 * 4];
        let frame = decoder.next_frame(&mut bytes).expect("icon pixels");
        assert_eq!((frame.width, frame.height), (512, 384));
        assert_eq!(frame.color_type, png::ColorType::Rgba);
        assert_eq!(frame.bit_depth, png::BitDepth::Eight);
        let mut tiles = vec![Tile::default(); 192];
        for (n, pixel) in bytes.as_chunks::<4>().0.iter().enumerate() {
            let x = n % 512;
            let y = n / 512;
            if pixel[3] != 0 {
                tiles[(y / 32) * 16 + x / 32].0[(y % 32) * 32 + x % 32] =
                    u32::from_be_bytes([0, pixel[0], pixel[1], pixel[2]]);
            }
        }
        tiles
    })
}

/// Bind the neutral shape and the art viewer's label in the same entry.
/// Newly added models must be explicitly painted or assigned a fallback.
macro_rules! drawings {
    ($($model:ident = $slot:literal, $label:literal;)+) => {
        fn shape(model: ItemModel) -> usize {
            match model {
                $(ItemModel::$model => $slot,)+
            }
        }

        pub fn gallery() -> Vec<(&'static str, Tile)> {
            [$(($label, ItemModel::$model),)+]
                .into_iter()
                .map(|(label, model)| (label, item(model)))
                .collect()
        }
    };
}

drawings! {
    Stairs = 0, "Stairs";
    Placeholder = 1, "Object";
    Mace = 2, "Mace";
    Greatsword = 3, "Greatsword";
    Scythe = 4, "Scythe";
    Crossbow = 5, "Crossbow";
    ShortSword = 6, "Short sword";
    LongSword = 7, "Long sword";
    Dagger = 8, "Dagger";
    Shortbow = 9, "Shortbow";
    Arrow = 10, "Arrow";
    Spear = 11, "Spear";
    Dart = 12, "Dart";
    Shuriken = 13, "Shuriken";
    Fruit = 14, "Fruit";
    Torch = 15, "Torch";
    Staff = 16, "Staff";
    Shield = 17, "Shield";
    LeatherArmor = 18, "Leather armor";
    StuddedLeather = 19, "Studded leather";
    RingMail = 20, "Ring mail";
    ScaleMail = 21, "Scale mail";
    ChainMail = 22, "Chain mail";
    SplintMail = 23, "Splint mail";
    BandedMail = 24, "Banded mail";
    PlateMail = 25, "Plate mail";
    Bandage = 26, "Bandage";
    Ration = 27, "Ration";
    Corpse = 28, "Remains";
    Seal = 29, "Seal";
    Coins = 30, "Coins";
    Tablet = 31, "Tablet";
    Potion = 32, "Potion";
    Ring = 33, "Ring";
    Amulet = 34, "Amulet";
    Scroll = 35, "Scroll";
    Spellbook = 36, "Spellbook";
    Wand = 37, "Wand";
    Gem = 38, "Gem";
    Pick = 39, "Pick";
    Pouch = 40, "Pouch";
}

pub fn item(model: ItemModel) -> Tile {
    atlas()[shape(model)].clone()
}

/// Pictograms paired with player-facing labels on the toolbar and in menus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Pack = 41,
    Map = 42,
    Journal = 43,
    Look = 44,
    Wait = 45,
    Search = 46,
    Take = 47,
    Door = 48,
    Up = 49,
    Down = 50,
    Sword = 51,
    Bow = 52,
    Spell = 53,
    Character = 54,
    Gear = 55,
    Menu = 56,
    Back = 57,
    Close = 58,
    Plus = 59,
    Minus = 60,
    Heart = 61,
    Food = 62,
    Coin = 63,
    Save = 64,
    Play = 65,
    Help = 66,
    Travel = 67,
    Stop = 68,
    Drop = 69,
    Use = 70,
    Shield = 71,
    Scroll = 72,
    Dice = 73,
    Compass = 74,
    Star = 75,
    Eye = 76,
    Skull = 77,
}

pub fn icon(kind: Icon) -> Tile {
    atlas()[kind as usize].clone()
}

fn apparel(look: WearableLook) -> usize {
    use WearableLook::*;
    match look {
        TShirt => 78,
        HawaiianShirt => 79,
        OldGloves => 80,
        PaddedGloves => 81,
        RidingGloves => 82,
        FencingGloves => 83,
        MummyWrapping => 84,
        FadedPall => 85,
        CoarseMantelet => 86,
        HoodedCloak => 87,
        SlipperyCloak => 88,
        LeatherCloak => 89,
        Robe => 90,
        Apron => 91,
        TatteredCape => 92,
        OperaCloak => 93,
        OrnamentalCope => 94,
        PieceOfCloth => 95,
        LeatherHat => 96,
        IronSkullCap => 97,
        HardHat => 98,
        Fedora => 99,
        ConicalHat => 100,
        DentedPot => 101,
        CrystalHelmet => 102,
        PlumedHelmet => 103,
        EtchedHelmet => 104,
        CrestedHelmet => 105,
        VisoredHelmet => 106,
        WalkingShoes => 107,
        HardShoes => 108,
        Jackboots => 109,
        CombatBoots => 110,
        JungleBoots => 111,
        HikingBoots => 112,
        MudBoots => 113,
        BuckledBoots => 114,
        RidingBoots => 115,
        SnowBoots => 116,
    }
}

/// Appearance indices belong to *one* model family. An unfamiliar index
/// falls back to the plain object, never into the next family's artwork.
pub fn finished(model: ItemModel, surface: ItemSurface) -> Tile {
    use ItemModel::*;
    let finish = surface.finish();
    let slot = match (model, surface.base()) {
        (RingMail, ItemSurface::Wearable(look)) => apparel(look),
        (Potion, ItemSurface::Potion(id @ 0..=13)) => 117 + usize::from(id),
        (Scroll, ItemSurface::Scroll(id @ 0..=17)) => 131 + usize::from(id),
        (Wand, ItemSurface::Wand(id @ 0..=13)) => 149 + usize::from(id),
        (Staff, ItemSurface::Staff(id @ 0..=13)) => 163 + usize::from(id),
        (Ring, ItemSurface::Ring(id @ 0..=13)) => 177 + usize::from(id),
        // This version leaves room for the disclosed emblem.
        (Shield, ItemSurface::Neutral) if finish.is_some_and(|coat| coat.emblem.is_some()) => 191,
        (_, ItemSurface::Neutral) => shape(model),
        _ => return item(model),
    };
    let mut tile = atlas()[slot].clone();
    if let Some(coat) = finish {
        recolor(&mut tile, coat);
        if let (Shield, Some(emblem)) = (model, coat.emblem) {
            crest(&mut tile, emblem, coat.trim.unwrap_or(Rgb::hex(0xffdb65)));
        }
    }
    tile
}

/// A swatch is a six-step ramp in the sheet, from the deepest crease
/// through a coloured midtone to a reflected highlight. Ink is never dyed.
const GOLD: [u32; 6] = [0x532e2c, 0x955128, 0xcd7b30, 0xf5af40, 0xffdb65, 0xfff4b3];
const LEATHER: [u32; 6] = [0x382135, 0x603035, 0x904436, 0xbc6734, 0xde934d, 0xf9c673];
const BLUE: [u32; 6] = [0x222042, 0x283e80, 0x3769bd, 0x549dea, 0x8aceff, 0xd9fcff];
const RED: [u32; 6] = [0x3c1a32, 0x711e3b, 0xa92b43, 0xdc4050, 0xf46c59, 0xffb277];
const STEEL: [u32; 6] = [0x272842, 0x3b5278, 0x668db2, 0x91c5d9, 0xc3e6e8, 0xf5fff1];
const IRON: [u32; 6] = [0x272842, 0x444665, 0x637599, 0x91a9bf, 0xc8deda, 0xf0fff2];

fn alloy(metal: Metal) -> Rgb {
    Rgb::hex(match metal {
        Metal::DarkSteel => 0x474e65,
        Metal::PolishedSteel => 0x9eaec5,
        Metal::Bronze => 0xc4894f,
        Metal::Iron => 0x767785,
        Metal::SilveredSteel => 0xc6d6e2,
        Metal::BlackenedSteel => 0x303346,
        Metal::WeatheredIron => 0x8e7569,
        Metal::AgedBronze => 0x877748,
        Metal::FrostedSteel => 0xa7d6de,
    })
}

fn shade(Rgb(channels): Rgb, step: usize) -> u32 {
    let (weight, light) = [(26, 20), (52, 23), (76, 28), (100, 0), (64, 243), (24, 252)][step];
    let [r, g, b] =
        channels.map(|c| ((u32::from(c) * weight + light * (100 - weight)) / 100) as u8);
    // Zero is the transparent pixel in Tile, even on all-black cloth.
    u32::from_be_bytes([0, r, g, b]).max(1)
}

// The staff's original shaft has its own authored six-value wood ramp,
// independent of its metal head and the surrounding leather/blue details.
const FOCUS_WOOD: [u32; 6] = [0x2b1e32, 0x4a2930, 0x6e3e32, 0x95552d, 0xc28549, 0xf4ba78];

/// Reuse the actual inventory/floor artwork as the source of held material
/// colors. Device variants share the neutral outline and painted shade slots,
/// so the held cutout can retain its own pose and grip without duplicating a
/// second appearance catalog. Cache the two bounded families once.
pub(crate) fn focus_material_ramp(model: ItemModel, surface: ItemSurface) -> Option<[u32; 6]> {
    type Ramps = [[u32; 6]; 14];
    static METALS: OnceLock<Ramps> = OnceLock::new();
    static WOODS: OnceLock<Ramps> = OnceLock::new();

    let prepare = |model, variant: fn(u8) -> ItemSurface, source: [u32; 6]| {
        let neutral = &atlas()[shape(model)];
        let positions = source.map(|color| {
            neutral
                .0
                .iter()
                .position(|&at| at == color)
                .expect("authored device shade")
        });
        std::array::from_fn(|i| {
            let tile = finished(model, variant(i as u8));
            positions.map(|at| tile.0[at])
        })
    };
    let mut ramp = match (model, surface.base()) {
        (ItemModel::Wand, ItemSurface::Wand(i @ 0..=13)) => METALS
            .get_or_init(|| prepare(ItemModel::Wand, ItemSurface::Wand, STEEL))[usize::from(i)],
        (ItemModel::Staff, ItemSurface::Staff(i @ 0..=13)) => WOODS
            .get_or_init(|| prepare(ItemModel::Staff, ItemSurface::Staff, FOCUS_WOOD))
            [usize::from(i)],
        _ => return None,
    };
    if let Some(coat) = surface.finish() {
        recolor_pixels(&mut ramp, coat);
    }
    Some(ramp)
}

fn recolor(tile: &mut Tile, coat: Livery) {
    recolor_pixels(&mut tile.0, coat);
}

fn recolor_pixels(pixels: &mut [u32], coat: Livery) {
    let metal = coat.metal.map(alloy);
    let slots = [
        (BLUE, coat.primary),
        (RED, coat.secondary.or(coat.primary)),
        (GOLD, coat.trim),
        (LEATHER, coat.leather),
        (STEEL, metal),
        (IRON, metal),
    ];
    for pixel in pixels {
        if *pixel == 0 {
            continue;
        }
        for (swatch, color) in &slots {
            if let Some(rgb) = color {
                if let Some(step) = swatch.iter().position(|c| *c == *pixel) {
                    *pixel = shade(*rgb, step);
                    break;
                }
            }
        }
    }
}

/// Nine-pixel shield charges, leftmost pixel first. A cast shadow keeps
/// even a pale crest visible against a pale field.
fn crest(tile: &mut Tile, emblem: Emblem, trim: Rgb) {
    let rows: [u16; 9] = match emblem {
        Emblem::Lion => [
            0b011000110,
            0b111111111,
            0b011111110,
            0b111010111,
            0b111111111,
            0b011101110,
            0b001010100,
            0b000111000,
            0b000010000,
        ],
        Emblem::FleurDeLis => [
            0b000010000,
            0b000111000,
            0b010111010,
            0b111010111,
            0b101010101,
            0b001111100,
            0b000010000,
            0b001010100,
            0b000010000,
        ],
        Emblem::OakLeaf => [
            0b000010000,
            0b000111000,
            0b010111010,
            0b011111110,
            0b001111100,
            0b011111110,
            0b001111100,
            0b000010000,
            0b000010000,
        ],
        Emblem::Crown => [
            0b000010000,
            0b000111000,
            0b100010001,
            0b110111011,
            0b111111111,
            0b011010110,
            0b011111110,
            0b000000000,
            0b011111110,
        ],
        Emblem::Sun => [
            0b000010000,
            0b010010010,
            0b001101100,
            0b001111100,
            0b110111011,
            0b001111100,
            0b001101100,
            0b010010010,
            0b000010000,
        ],
        Emblem::Star => [
            0b000010000,
            0b000010000,
            0b000111000,
            0b111111111,
            0b011111110,
            0b001111100,
            0b001101100,
            0b010000010,
            0b010000010,
        ],
        Emblem::Raven => [
            0b100000001,
            0b110111011,
            0b111110111,
            0b111111111,
            0b011111110,
            0b001111100,
            0b000111000,
            0b001111100,
            0b010010010,
        ],
        Emblem::Anvil => [
            0b000000000,
            0b111111111,
            0b011111111,
            0b001111110,
            0b000011100,
            0b000011100,
            0b000111110,
            0b001111111,
            0b000000000,
        ],
        Emblem::Antlers => [
            0b100000001,
            0b101000101,
            0b101000101,
            0b111010111,
            0b001010100,
            0b001111100,
            0b000111000,
            0b000010000,
            0b000010000,
        ],
        Emblem::Snowflake => [
            0b000010000,
            0b010111010,
            0b001010100,
            0b010111010,
            0b111111111,
            0b010111010,
            0b001010100,
            0b010111010,
            0b000010000,
        ],
    };
    for (dy, tone) in [(1, 0), (0, 4)] {
        for (y, row) in rows.into_iter().enumerate() {
            for x in 0..9 {
                if row & (0x100 >> x) != 0 {
                    tile.put(11 + x, 10 + y as i32 + dy, shade(trim, tone));
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use tor_protocol::livery::{Emblem, Livery};

    #[test]
    fn each_item_action_and_public_appearance_has_a_distinct_unclipped_drawing() {
        use ItemModel::*;
        let mut tiles = gallery()
            .into_iter()
            .map(|(_, tile)| tile)
            .collect::<Vec<_>>();
        assert_eq!(tiles.len(), 41);
        tiles.extend(
            [
                Icon::Pack,
                Icon::Map,
                Icon::Journal,
                Icon::Look,
                Icon::Wait,
                Icon::Search,
                Icon::Take,
                Icon::Door,
                Icon::Up,
                Icon::Down,
                Icon::Sword,
                Icon::Bow,
                Icon::Spell,
                Icon::Character,
                Icon::Gear,
                Icon::Menu,
                Icon::Back,
                Icon::Close,
                Icon::Plus,
                Icon::Minus,
                Icon::Heart,
                Icon::Food,
                Icon::Coin,
                Icon::Save,
                Icon::Play,
                Icon::Help,
                Icon::Travel,
                Icon::Stop,
                Icon::Drop,
                Icon::Use,
                Icon::Shield,
                Icon::Scroll,
                Icon::Dice,
                Icon::Compass,
                Icon::Star,
                Icon::Eye,
                Icon::Skull,
            ]
            .into_iter()
            .map(icon),
        );
        tiles.extend(
            WearableLook::ALL
                .into_iter()
                .map(|look| finished(RingMail, ItemSurface::Wearable(look))),
        );
        for id in 0..14 {
            tiles.extend([
                finished(Potion, ItemSurface::Potion(id)),
                finished(Wand, ItemSurface::Wand(id)),
                finished(Staff, ItemSurface::Staff(id)),
                finished(Ring, ItemSurface::Ring(id)),
            ]);
        }
        tiles.extend((0..18).map(|id| finished(Scroll, ItemSurface::Scroll(id))));
        let mut seen = HashSet::new();
        for (index, tile) in tiles.iter().enumerate() {
            assert!(seen.insert(&tile.0[..]), "duplicate drawing at {index}");
            let painted = tile.0.iter().filter(|&&c| c != 0).count();
            assert!(
                (76..=786).contains(&painted),
                "blank or overfilled drawing at {index}"
            );
            for i in 0..32 {
                assert_eq!(
                    tile.0[i] | tile.0[i + 31 * 32] | tile.0[i * 32] | tile.0[i * 32 + 31],
                    0,
                    "clipped drawing at {index}"
                );
            }
        }
    }

    #[test]
    fn absent_mismatched_or_unfamiliar_appearances_keep_the_disclosed_shape() {
        use ItemModel::*;
        for unknown in [
            ItemSurface::Neutral,
            ItemSurface::Potion(14),
            ItemSurface::Potion(255),
            ItemSurface::Scroll(3),
            ItemSurface::FinishedStaff(2, Livery::ROYAL),
            ItemSurface::Wearable(WearableLook::HardHat),
        ] {
            assert_eq!(finished(Potion, unknown), item(Potion));
        }
        assert_eq!(finished(Scroll, ItemSurface::Scroll(18)), item(Scroll));
        assert_eq!(
            finished(Shield, ItemSurface::Shield(Livery::default())),
            item(Shield)
        );
    }

    #[test]
    fn a_known_crimson_and_an_azure_flask_share_the_glass_but_show_different_liquids() {
        use ItemModel::Potion;
        let crimson = finished(Potion, ItemSurface::Potion(4));
        let azure = finished(Potion, ItemSurface::Potion(3));
        let channel = |color: u32| ((color >> 16) & 255) as i32 - (color & 255) as i32;
        let mut liquid = 0;
        for (&red, &blue) in crimson.0.iter().zip(&azure.0) {
            assert_eq!(red == 0, blue == 0, "bottle silhouettes differ");
            if red != blue && channel(red) > 60 && channel(blue) < -60 {
                liquid += 1;
            }
        }
        assert!(
            liquid > 40,
            "the disclosed colours must be easy to tell apart"
        );
    }

    #[test]
    fn visible_finishes_keep_equipment_recognizable() {
        use ItemModel::*;
        let blue = ItemSurface::Shield(Livery::ROYAL);
        let red = ItemSurface::Shield(Livery::CRIMSON);
        assert_ne!(finished(Shield, blue), finished(Shield, red));
        let crests: HashSet<_> = Emblem::ALL
            .into_iter()
            .map(|emblem| {
                let coat = Livery {
                    emblem: Some(emblem),
                    ..Livery::ROYAL
                };
                finished(Shield, ItemSurface::Shield(coat)).0
            })
            .collect();
        assert_eq!(crests.len(), Emblem::ALL.len());
        for (kind, surface) in [
            (Staff, ItemSurface::Staff(3)),
            (Ring, ItemSurface::Ring(7)),
            (Wand, ItemSurface::Wand(1)),
            (RingMail, ItemSurface::Wearable(WearableLook::RidingBoots)),
        ] {
            let base = finished(kind, surface);
            let dressed = finished(kind, surface.with_finish(Livery::CRIMSON));
            assert_ne!(dressed, base);
            assert_ne!(dressed, item(kind));
            assert!(
                base.0
                    .iter()
                    .zip(dressed.0)
                    .all(|(&a, b)| (a == 0) == (b == 0))
            );
        }
    }

    #[test]
    fn held_focus_ramps_match_every_authored_icon_material_pixel() {
        type Variant = fn(u8) -> ItemSurface;
        for (model, variant, source) in [
            (ItemModel::Wand, ItemSurface::Wand as Variant, STEEL),
            (ItemModel::Staff, ItemSurface::Staff as Variant, FOCUS_WOOD),
        ] {
            let neutral = item(model);
            let coat = Livery {
                trim: Some(Rgb::hex(0x8cc8ff)),
                metal: Some(Metal::Bronze),
                ..Livery::default()
            };
            for id in 0..14 {
                for surface in [variant(id), variant(id).with_finish(coat)] {
                    let actual = finished(model, surface);
                    let ramp = focus_material_ramp(model, surface).unwrap();
                    for (step, shade) in source.iter().enumerate() {
                        let samples = neutral
                            .0
                            .iter()
                            .enumerate()
                            .filter(|(_, pixel)| *pixel == shade);
                        let mut count = 0;
                        for (at, _) in samples {
                            assert_eq!(actual.0[at], ramp[step]);
                            count += 1;
                        }
                        assert!(count > 0);
                    }
                }
            }
        }
    }
}
