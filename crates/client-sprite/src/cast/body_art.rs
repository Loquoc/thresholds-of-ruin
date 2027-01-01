//! Optional authored body variants selected only by disclosed appearance.
//! The compact sheet shares the same six animation cycles and 32-pixel
//! pose dimensions as the base cast; equipment remains separately owned.
use super::{motion::PoseCycle, CreatureModel, Cursor, OnceLock, Tile, EDGE};
use tor_protocol::AppearanceGender;

const COLUMNS: usize = 8;
const ROWS: usize = 6;
const WIDTH: usize = COLUMNS * EDGE;
const HEIGHT: usize = ROWS * EDGE;

/// Unlike the ordinary roster, this sheet is one body, one row per cycle.
/// Unused idle cells are transparent. Expand once, when the art is used.
fn decode(bytes: &'static [u8]) -> Vec<Tile> {
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .expect("body variant atlas");
    let mut pixels = vec![0; WIDTH * HEIGHT];
    let info = reader.next_frame(&mut pixels).expect("body variant pixels");
    assert_eq!((info.width as usize, info.height as usize), (WIDTH, HEIGHT));
    assert_eq!(info.color_type, png::ColorType::Indexed);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let palette = reader.info().palette.as_deref().expect("variant colors");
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

pub(super) fn variant(
    model: CreatureModel,
    gender: Option<AppearanceGender>,
    cycle: PoseCycle,
    phase: usize,
) -> Option<Tile> {
    static HOBGOBLIN_FEMALE: OnceLock<Vec<Tile>> = OnceLock::new();
    static VAMPIRE_FEMALE: OnceLock<Vec<Tile>> = OnceLock::new();
    let frames = match (model, gender) {
        (CreatureModel::Hobgoblin, Some(AppearanceGender::Female)) => HOBGOBLIN_FEMALE
            .get_or_init(|| decode(include_bytes!("../../assets/hobgoblin-female.png"))),
        (CreatureModel::Vampire, Some(AppearanceGender::Female)) => {
            VAMPIRE_FEMALE.get_or_init(|| decode(include_bytes!("../../assets/vampire-female.png")))
        }
        // Unknown and explicit Neither never acquire invented body detail.
        _ => return None,
    };
    let (row, count) = match cycle {
        PoseCycle::Idle => (0, 2),
        PoseCycle::Walk => (1, 8),
        PoseCycle::Melee => (2, 8),
        PoseCycle::Bow => (3, 8),
        PoseCycle::Spell => (4, 8),
        PoseCycle::Reach => (5, 8),
    };
    Some(frames[row * COLUMNS + phase % count].clone())
}
