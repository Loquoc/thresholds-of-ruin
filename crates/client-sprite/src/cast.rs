//! Original 32 × 32 pixel art. The two halves of the resting sheet hold
//! alternate poses. The motion strips follow the same roster order.
//! `Actor` already resolves approved appearances (including disguises) and
//! visible equipment. Names, combat data and interaction state never pick art.
use crate::art::Tile;
use std::io::Cursor;
use std::sync::OnceLock;
use tor_client_3d_model::{Actor, CreatureModel};

mod attire;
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
    ($($cell:literal $model:ident $name:literal),+ $(,)?) => {
        #[cfg(test)]
        const MODELS: &[CreatureModel] = &[$(CreatureModel::$model,)+];

        fn card(model: CreatureModel) -> usize {
            match model {
                $(CreatureModel::$model => $cell,)+
            }
        }

        pub(crate) const PORTRAITS: &[Portrait] = &[
            Portrait { name: "Delver", strip: DELVER },
            $(Portrait { name: $name, strip: $cell },)+
        ];

        /// All local designs for art review, independent of a live game.
        pub fn gallery() -> Vec<(&'static str, Tile)> {
            PORTRAITS.iter().map(|p| (p.name, p.frame(Cycle::Idle, 0))).collect()
        }
    }
}

roster! {
    1 Human "Human", 2 Humanoid "Wanderer", 3 Scout "Scout",
    4 Sentinel "Sentinel", 5 RedSentinel "Red sentinel", 6 BlueSentinel "Blue sentinel", 7 Mage "Mage",
    8 RedMage "Red mage", 9 DarkElf "Dark elf", 10 Leprechaun "Leprechaun", 11 Nymph "Nymph",
    12 Medusa "Medusa", 13 Fairy "Fairy", 14 DarkAngel "Dark angel", 15 Centaur "Centaur",
    16 Goblin "Goblin", 17 Hobgoblin "Hobgoblin", 18 Orc "Orc", 19 Troll "Troll",
    20 Giant "Giant", 21 Yeti "Yeti", 22 Guardian "Guardian", 23 MagicColossus "Magic colossus",
    24 Skeleton "Skeleton", 25 Zombie "Zombie", 26 Vampire "Vampire", 27 Ghost "Ghost",
    28 SolidGhost "Solid ghost", 29 Phantom "Phantom", 30 Wraith "Wraith", 31 Wisp "Wisp",
    32 Bird "Bird", 33 Emu "Emu", 34 Kestrel "Kestrel", 35 Bat "Bat",
    36 Equine "Horse", 37 Quagga "Quagga", 38 Unicorn "Unicorn", 39 BlackUnicorn "Black unicorn",
    40 Griffin "Griffin", 41 Dragon "Dragon", 42 DragonWhelp "Dragon whelp", 43 Jabberwock "Jabberwock",
    44 Hellhound "Hellhound", 45 Salamander "Salamander", 46 Ice "Ice monster", 47 Aquator "Aquator",
    48 Beetle "Beetle", 49 Firefly "Firefly", 50 Fly "Fly", 51 Spider "Spider",
    52 Drider "Drider", 53 Serpent "Serpent", 54 Snake "Snake", 55 Rattlesnake "Rattlesnake",
    56 HornedReaper "Horned reaper", 57 Imp "Imp", 58 BileDemon "Bile demon", 59 MagicEye "Magic eye",
    60 Tentacle "Tentacle", 61 Flytrap "Venus flytrap", 62 Xeroc "Xeroc", 63 Placeholder "Unknown figure",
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
    let mut tile = sprite(actor.model, actor.is_self, frame);
    individual::paint(&mut tile, actor);
    if !actor.wearing.is_empty() {
        attire::dress(&mut tile, actor, motion::Pose::Idle(frame));
    }
    tile
}
