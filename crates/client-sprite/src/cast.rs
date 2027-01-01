//! Original 32 × 32 pixel art. The two halves of the resting sheet hold
//! alternate poses. The motion strips follow the same roster order.
//! `Actor` already resolves approved appearances (including disguises) and
//! visible equipment. Names, combat data and interaction state never pick art.
use crate::art::Tile;
use std::io::Cursor;
use std::sync::OnceLock;
use tor_client_3d_model::{Actor, CreatureModel};

mod attire;
mod body_art;
mod fall;
mod grip_layout;
mod individual;
mod motion;
pub use attire::{swing, Swing};
pub use motion::{action, resting, walking, Motion};
#[cfg(test)]
mod tests;

const EDGE: usize = 32;
const ACROSS: usize = 8;
const ROWS: usize = 11;
const COUNT: usize = ACROSS * ROWS;
const DELVER: usize = 0;

/// An unadorned design from the artist's roster, independent of a live actor.
#[derive(Clone, Copy)]
pub(crate) struct Portrait {
    pub name: &'static str,
    strip: usize,
    fall: fall::Layout,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) enum Cycle {
    #[default]
    Idle,
    Walk,
    Attack,
}

impl Portrait {
    pub fn frame(self, cycle: Cycle, phase: u8) -> Tile {
        motion::preview(self.strip, cycle, phase)
    }
}

/// Keep this match exhaustive. Adding a model to the shared presentation
/// vocabulary must also give it a sprite. The numbers are the artist's sheet
/// order, independent of how the other client arranges its models.
macro_rules! roster {
    ($($cell:literal $model:ident $name:literal $layout:ident),+ $(,)?) => {
        #[cfg(test)]
        const MODELS: &[CreatureModel] = &[$(CreatureModel::$model,)+];

        fn card(model: CreatureModel) -> usize {
            match model {
                $(CreatureModel::$model => $cell,)+
            }
        }

        fn fall_layout(model: CreatureModel) -> fall::Layout {
            match model {
                $(CreatureModel::$model => fall::Layout::$layout,)+
            }
        }

        pub(crate) const PORTRAITS: &[Portrait] = &[
            Portrait { name: "Delver", strip: DELVER, fall: fall::Layout::Upright },
            $(Portrait { name: $name, strip: $cell, fall: fall::Layout::$layout },)+
        ];

        /// All local designs for art review, independent of a live game.
        pub fn gallery() -> Vec<(&'static str, Tile)> {
            PORTRAITS.iter().map(|p| (p.name, p.frame(Cycle::Idle, 0))).collect()
        }
    }
}

roster! {
    1 Human "Human" Upright, 2 Humanoid "Wanderer" Upright, 3 Scout "Scout" Upright,
    4 Sentinel "Sentinel" Upright, 5 RedSentinel "Red sentinel" Upright, 6 BlueSentinel "Blue sentinel" Upright, 7 Mage "Mage" Upright,
    8 RedMage "Red mage" Upright, 9 DarkElf "Dark elf" Upright, 10 Leprechaun "Leprechaun" Upright, 11 Nymph "Nymph" Upright,
    12 Medusa "Medusa" Upright, 13 Fairy "Fairy" Trailing, 14 DarkAngel "Dark angel" Upright, 15 Centaur "Centaur" Broad,
    16 Goblin "Goblin" Upright, 17 Hobgoblin "Hobgoblin" Upright, 18 Orc "Orc" Upright, 19 Troll "Troll" Upright,
    20 Giant "Giant" Upright, 21 Yeti "Yeti" Upright, 22 Guardian "Guardian" Upright, 23 MagicColossus "Magic colossus" Upright,
    24 Skeleton "Skeleton" Upright, 25 Zombie "Zombie" Upright, 26 Vampire "Vampire" Upright, 27 Ghost "Ghost" Trailing,
    28 SolidGhost "Solid ghost" Trailing, 29 Phantom "Phantom" Trailing, 30 Wraith "Wraith" Trailing, 31 Wisp "Wisp" Trailing,
    32 Bird "Bird" Upright, 33 Emu "Emu" Upright, 34 Kestrel "Kestrel" Trailing, 35 Bat "Bat" Trailing,
    36 Equine "Horse" Broad, 37 Quagga "Quagga" Broad, 38 Unicorn "Unicorn" Broad, 39 BlackUnicorn "Black unicorn" Broad,
    40 Griffin "Griffin" Broad, 41 Dragon "Dragon" Broad, 42 DragonWhelp "Dragon whelp" Broad, 43 Jabberwock "Jabberwock" Upright,
    44 Hellhound "Hellhound" Broad, 45 Salamander "Salamander" Broad, 46 Ice "Ice monster" Shards, 47 Aquator "Aquator" Broad,
    48 Beetle "Beetle" Broad, 49 Firefly "Firefly" Trailing, 50 Fly "Fly" Trailing, 51 Spider "Spider" Broad,
    52 Drider "Drider" Broad, 53 Serpent "Serpent" Trailing, 54 Snake "Snake" Trailing, 55 Rattlesnake "Rattlesnake" Trailing,
    56 HornedReaper "Horned reaper" Upright, 57 Imp "Imp" Upright, 58 BileDemon "Bile demon" Broad, 59 MagicEye "Magic eye" Trailing,
    60 Tentacle "Tentacle" Trailing, 61 Flytrap "Venus flytrap" Trailing, 62 Xeroc "Xeroc" Trailing, 63 Placeholder "Unknown figure" Upright,
}

fn atlas(index: usize, frame: u8) -> &'static Tile {
    static SHEET: OnceLock<Vec<Tile>> = OnceLock::new();
    &SHEET.get_or_init(decode)[index + COUNT * usize::from(frame % 2)]
}

fn decode() -> Vec<Tile> {
    let input = Cursor::new(include_bytes!("../assets/cast.png"));
    let mut reader = png::Decoder::new(input).read_info().expect("cast atlas");
    let mut data = vec![0; reader.output_buffer_size().expect("cast dimensions")];
    let info = reader.next_frame(&mut data).expect("cast pixels");
    let width = 2 * ACROSS * EDGE;
    assert_eq!(info.width as usize, width);
    assert_eq!(info.height as usize, ROWS * EDGE);
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let mut tiles = vec![Tile::default(); 2 * COUNT];
    for (i, rgba) in data.as_chunks::<4>().0.iter().enumerate() {
        if rgba[3] != 0 {
            let (x, y) = (i % width, i / width);
            let column = x / EDGE;
            let pose = column / ACROSS;
            let tile = pose * COUNT + (y / EDGE) * ACROSS + column % ACROSS;
            tiles[tile].0[(y % EDGE) * EDGE + x % EDGE] =
                u32::from_be_bytes([0, rgba[0], rgba[1], rgba[2]]);
        }
    }
    tiles
}

/// The default adventurer has a distinctive silhouette. A transformed
/// adventurer retains the disclosed body just like any other creature.
fn body(model: CreatureModel, is_player: bool) -> usize {
    use CreatureModel::{Human, Humanoid, Placeholder};
    if is_player && matches!(model, Human | Humanoid | Placeholder) {
        DELVER
    } else {
        card(model)
    }
}

pub fn sprite(model: CreatureModel, is_player: bool, frame: u8) -> Tile {
    atlas(body(model, is_player), frame).clone()
}

pub fn actor(actor: &Actor, frame: u8) -> Tile {
    let mut tile = body_art::variant(
        actor.model,
        actor.gender,
        motion::PoseCycle::Idle,
        usize::from(frame),
    )
    .unwrap_or_else(|| sprite(actor.model, actor.is_self, frame));
    individual::paint(&mut tile, actor);
    if !actor.wearing.is_empty() {
        attire::dress(&mut tile, actor, motion::Pose::Idle(frame));
    }
    tile
}

/// The last settled fall sample is shared by the board and art review.
pub(crate) const FALL_SETTLED: u8 = fall::LAST;
pub(crate) const FALL_FLOOR_ROW: i32 = fall::FLOOR;

fn fall_left(seed: Option<tor_protocol::AppearanceSeed>) -> bool {
    seed.is_some_and(|seed| individual::design(seed) & 1 != 0)
}

/// Reuse the already disclosed body and equipment, without inventing a
/// corpse or changing any living artwork.
pub(crate) fn falling(who: &Actor, phase: u8) -> Tile {
    fall::pose(
        &actor(who, 0),
        fall_layout(who.model),
        phase,
        fall_left(who.appearance_seed),
    )
}

/// Settled artwork for an actual observed corpse item. The disclosed
/// appearance seed and body variant may preserve its identity; no prior
/// equipment is inferred.
pub(crate) fn corpse(
    model: CreatureModel,
    seed: Option<tor_protocol::AppearanceSeed>,
    gender: Option<tor_protocol::AppearanceGender>,
) -> Tile {
    let mut tile = body_art::variant(model, gender, motion::PoseCycle::Idle, 0)
        .unwrap_or_else(|| sprite(model, false, 0));
    individual::paint_body(&mut tile, model, seed);
    fall::pose(&tile, fall_layout(model), FALL_SETTLED, fall_left(seed))
}

/// A sample of the shared fall for independent pixel-art review.
pub fn death_gallery(phase: u8) -> Vec<(&'static str, Tile)> {
    PORTRAITS
        .iter()
        .map(|p| {
            (
                p.name,
                fall::pose(&p.frame(Cycle::Idle, 0), p.fall, phase, false),
            )
        })
        .collect()
}
