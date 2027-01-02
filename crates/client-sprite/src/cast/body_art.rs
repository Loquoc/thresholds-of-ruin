//! Optional authored body variants selected only by disclosed appearance.
//! The compact sheet shares the same six animation cycles and 32-pixel
//! pose dimensions as the base cast; equipment remains separately owned.
use super::{motion::PoseCycle, CreatureModel, Cursor, OnceLock, Tile, EDGE};
use tor_protocol::AppearanceGender;

const COLUMNS: usize = 8;
const ROWS: usize = 6;
const WIDTH: usize = COLUMNS * EDGE;
const HEIGHT: usize = ROWS * EDGE;

/// Unlike the ordinary roster, this sheet is one independently authored
/// body or equipment layer, one row per cycle.
/// Unused idle cells are transparent. Expand once, when the art is used.
fn decode(bytes: &'static [u8]) -> Vec<Tile> {
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .expect("pose art atlas");
    let mut pixels = vec![0; WIDTH * HEIGHT];
    let info = reader.next_frame(&mut pixels).expect("pose art pixels");
    assert_eq!((info.width as usize, info.height as usize), (WIDTH, HEIGHT));
    assert_eq!(info.color_type, png::ColorType::Indexed);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let palette = reader.info().palette.as_deref().expect("pose art colors");
    let mut colors = [0; 256];
    for (i, &[r, g, b]) in palette.as_chunks::<3>().0.iter().enumerate().skip(1) {
        colors[i] = u32::from_be_bytes([0, r, g, b]);
    }
    let mut tiles = vec![Tile::default(); ROWS * COLUMNS];
    for (i, tile) in tiles.iter_mut().enumerate() {
        let x = i % COLUMNS * EDGE;
        let y = i / COLUMNS * EDGE;
        for (row, out) in tile.0.as_chunks_mut::<EDGE>().0.iter_mut().enumerate() {
            let start = (y + row) * WIDTH + x;
            for (value, &index) in out.iter_mut().zip(&pixels[start..start + EDGE]) {
                *value = colors[index as usize];
            }
        }
    }
    tiles
}

/// One authored body, equipment or optics layer; cache the decoded frames
/// only when that presentation is actually disclosed.
pub(super) struct PoseArt {
    bytes: &'static [u8],
    frames: OnceLock<Vec<Tile>>,
}

impl PoseArt {
    pub(super) const fn new(bytes: &'static [u8]) -> Self {
        Self {
            bytes,
            frames: OnceLock::new(),
        }
    }

    pub(super) fn frame(&self, cycle: PoseCycle, phase: usize) -> Tile {
        let frames = self.frames.get_or_init(|| decode(self.bytes));
        frames[cycle.atlas_index(phase)].clone()
    }
}

pub(super) fn variant(
    model: CreatureModel,
    gender: Option<AppearanceGender>,
    cycle: PoseCycle,
    phase: usize,
) -> Option<Tile> {
    use AppearanceGender::{Female, Male};
    use CreatureModel::{
        DarkAngel, DarkElf, Fairy, Ghost, Giant, Hobgoblin, HornedReaper, Orc, SolidGhost, Troll,
        Vampire,
    };

    static HOBGOBLIN_FEMALE: PoseArt =
        PoseArt::new(include_bytes!("../../assets/hobgoblin-female.png"));
    static VAMPIRE_FEMALE: PoseArt =
        PoseArt::new(include_bytes!("../../assets/vampire-female.png"));
    static GHOST_MALE: PoseArt = PoseArt::new(include_bytes!("../../assets/ghost-male.png"));
    static GHOST_FEMALE: PoseArt = PoseArt::new(include_bytes!("../../assets/ghost-female.png"));
    static SOLID_GHOST_MALE: PoseArt =
        PoseArt::new(include_bytes!("../../assets/solid-ghost-male.png"));
    static SOLID_GHOST_FEMALE: PoseArt =
        PoseArt::new(include_bytes!("../../assets/solid-ghost-female.png"));
    static DARKANGEL_MALE: PoseArt =
        PoseArt::new(include_bytes!("../../assets/darkangel-male.png"));
    static DARKANGEL_FEMALE: PoseArt =
        PoseArt::new(include_bytes!("../../assets/darkangel-female.png"));
    static FAIRY_MALE: PoseArt = PoseArt::new(include_bytes!("../../assets/fairy-male.png"));
    static FAIRY_FEMALE: PoseArt = PoseArt::new(include_bytes!("../../assets/fairy-female.png"));
    static REAPER_MALE: PoseArt = PoseArt::new(include_bytes!("../../assets/reaper-male.png"));
    static REAPER_FEMALE: PoseArt = PoseArt::new(include_bytes!("../../assets/reaper-female.png"));
    static GIANT_MALE: PoseArt = PoseArt::new(include_bytes!("../../assets/giant-male.png"));
    static GIANT_FEMALE: PoseArt = PoseArt::new(include_bytes!("../../assets/giant-female.png"));
    static DARKELF_MALE: PoseArt = PoseArt::new(include_bytes!("../../assets/darkelf-male.png"));
    static DARKELF_FEMALE: PoseArt =
        PoseArt::new(include_bytes!("../../assets/darkelf-female.png"));
    static ORC_MALE: PoseArt = PoseArt::new(include_bytes!("../../assets/orc-male.png"));
    static ORC_FEMALE: PoseArt = PoseArt::new(include_bytes!("../../assets/orc-female.png"));
    static TROLL_MALE: PoseArt = PoseArt::new(include_bytes!("../../assets/troll-male.png"));
    static TROLL_FEMALE: PoseArt = PoseArt::new(include_bytes!("../../assets/troll-female.png"));
    let art = match (model, gender) {
        (Orc, Some(Male)) => &ORC_MALE,
        (Orc, Some(Female)) => &ORC_FEMALE,
        (Troll, Some(Male)) => &TROLL_MALE,
        (Troll, Some(Female)) => &TROLL_FEMALE,
        (DarkElf, Some(Male)) => &DARKELF_MALE,
        (DarkElf, Some(Female)) => &DARKELF_FEMALE,
        (Giant, Some(Male)) => &GIANT_MALE,
        (Giant, Some(Female)) => &GIANT_FEMALE,
        (HornedReaper, Some(Male)) => &REAPER_MALE,
        (HornedReaper, Some(Female)) => &REAPER_FEMALE,
        (Fairy, Some(Male)) => &FAIRY_MALE,
        (Fairy, Some(Female)) => &FAIRY_FEMALE,
        (DarkAngel, Some(Male)) => &DARKANGEL_MALE,
        (DarkAngel, Some(Female)) => &DARKANGEL_FEMALE,
        (Hobgoblin, Some(Female)) => &HOBGOBLIN_FEMALE,
        (Vampire, Some(Female)) => &VAMPIRE_FEMALE,
        (Ghost, Some(Male)) => &GHOST_MALE,
        (Ghost, Some(Female)) => &GHOST_FEMALE,
        (SolidGhost, Some(Male)) => &SOLID_GHOST_MALE,
        (SolidGhost, Some(Female)) => &SOLID_GHOST_FEMALE,
        // Unknown and explicit Neither never acquire invented body detail.
        _ => return None,
    };
    Some(art.frame(cycle, phase))
}
