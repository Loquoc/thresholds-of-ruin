//! One phase selects the body, both grips and every worn layer together,
//! including when the clock skips ahead.
//!
//! Each row holds four eight-frame motion strips or sixteen pairs of
//! resting poses. Motion sheets add the delver's four extra views after
//! the cast. The smaller resting sheet only needs the five delver views.
//! Both end with cutouts in attire::Piece order and alternate grips from
//! Mace to Pouch for each view.
use super::{Actor, Cursor, DELVER, EDGE, OnceLock, Tile, actor, atlas, attire, body, body_art};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Melee,
    Bow,
    Toss,
    Brace,
    Cast,
    Reach,
}

/// Authored pose cycles shared by body art and equipment attachments.
/// Idle has two poses; the other cycles each have eight.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PoseCycle {
    Idle,
    Walk,
    Melee,
    Bow,
    Spell,
    Reach,
}

impl PoseCycle {
    pub(super) fn atlas_index(self, phase: usize) -> usize {
        let (row, count) = match self {
            Self::Idle => (0, 2),
            Self::Walk => (1, 8),
            Self::Melee => (2, 8),
            Self::Bow => (3, 8),
            Self::Spell => (4, 8),
            Self::Reach => (5, 8),
        };
        row * 8 + phase % count
    }
}

const FRAMES: usize = 8;
const ACROSS: usize = 32;
const WIDTH: usize = ACROSS * EDGE;
const BODIES: usize = 64;
const FACINGS: usize = 5;
const GEAR: usize = BODIES + FACINGS - 1;
const PIECES: usize = 24;
const FIRST_GRIP: usize = 8;
const GRIPS: usize = 15;
const PER_FACING: usize = PIECES + GRIPS;

/// Keep an indexed image in memory. Only the visible cutouts expand to RGB.
pub(super) struct Sheet {
    frames: usize,
    gear: usize,
    colors: [u32; 256],
    pixels: Vec<u8>,
}

impl Sheet {
    fn read(bytes: &'static [u8]) -> Self {
        Self::decode(bytes, FRAMES, GEAR)
    }

    fn decode(bytes: &'static [u8], frames: usize, gear: usize) -> Self {
        let height = ((gear + FACINGS * PER_FACING) * frames).div_ceil(ACROSS) * EDGE;
        let mut reader = png::Decoder::new(Cursor::new(bytes))
            .read_info()
            .expect("motion atlas");
        let mut pixels = vec![0; WIDTH * height];
        let info = reader.next_frame(&mut pixels).expect("motion pixels");
        assert_eq!((info.width as usize, info.height as usize), (WIDTH, height));
        assert_eq!(info.color_type, png::ColorType::Indexed);
        assert_eq!(info.bit_depth, png::BitDepth::Eight);
        let palette = reader.info().palette.as_deref().expect("motion colors");
        let mut colors = [0; 256];
        for (i, &[r, g, b]) in palette.as_chunks::<3>().0.iter().enumerate().skip(1) {
            colors[i] = u32::from_be_bytes([0, r, g, b]);
        }
        Self {
            frames,
            gear,
            pixels,
            colors,
        }
    }

    fn tile(&self, strip: usize, phase: usize) -> Tile {
        let cell = strip * self.frames + phase;
        let x = cell % ACROSS * EDGE;
        let y = cell / ACROSS * EDGE;
        let mut tile = Tile::default();
        for (i, row) in tile.0.as_chunks_mut::<EDGE>().0.iter_mut().enumerate() {
            let start = (y + i) * WIDTH + x;
            for (out, &index) in row.iter_mut().zip(&self.pixels[start..start + EDGE]) {
                *out = self.colors[index as usize];
            }
        }
        tile
    }
}

fn mirror(tile: &mut Tile) {
    for row in tile.0.as_chunks_mut::<EDGE>().0 {
        row.reverse();
    }
}

#[derive(Clone, Copy)]
pub(super) enum Pose {
    Idle(u8),
    Directional {
        sheet: &'static Sheet,
        facing: usize,
        phase: usize,
        cycle: PoseCycle,
    },
}

impl Pose {
    pub(super) fn cycle_phase(self) -> (PoseCycle, usize) {
        match self {
            Self::Idle(frame) => (PoseCycle::Idle, usize::from(frame) % 2),
            Self::Directional { cycle, phase, .. } => (cycle, phase),
        }
    }

    /// Unlike a helmet's translated anchor, a replacement body patch
    /// depends on its source raster. Plain idle and directional east rest
    /// share an orientation but are independently authored.
    pub(super) fn underlay_view(self) -> usize {
        match self {
            Self::Idle(_) => FACINGS,
            Self::Directional { facing, .. } => facing,
        }
    }

    pub(super) fn facing_index(self) -> usize {
        match self {
            Self::Idle(_) => 0,
            Self::Directional { facing, .. } => facing,
        }
    }

    pub(super) fn reference_gear(piece: usize, facing: usize) -> Tile {
        Self::Directional {
            sheet: rest_sheet(),
            facing,
            phase: 0,
            cycle: PoseCycle::Idle,
        }
        .gear(piece, false)
    }

    pub(super) fn gear(self, piece: usize, offhand: bool) -> Tile {
        match self {
            Self::Idle(frame) => {
                let mut item = atlas(piece, frame).clone();
                if offhand {
                    mirror(&mut item);
                }
                item
            }
            Self::Directional {
                sheet,
                facing,
                phase,
                ..
            } => {
                // Opposite hands move out of phase. Offhand cutouts have
                // their own grip angles and follow the other wrist.
                let slot = piece - BODIES;
                let slot = if offhand {
                    PIECES + slot - FIRST_GRIP
                } else {
                    slot
                };
                sheet.tile(sheet.gear + facing * PER_FACING + slot, phase)
            }
        }
    }
}

fn animate(
    who: &Actor,
    sheet: &'static Sheet,
    cycle: PoseCycle,
    phase: u8,
    dx: i32,
    dy: i32,
) -> Tile {
    let index = body(who.model, who.is_self);
    // The delver has five views (E, SE, S, NE, N), mirrored after dressing.
    // Other bodies have a single three-quarter view with the first set of grips.
    let facing = if index != DELVER || dy == 0 {
        0
    } else {
        match (dx == 0, dy > 0) {
            (false, true) => 1,
            (true, true) => 2,
            (false, false) => 3,
            (true, false) => 4,
        }
    };
    let strip = if facing == 0 {
        index
    } else {
        sheet.gear - FACINGS + facing
    };
    let phase = usize::from(phase) % sheet.frames;
    let mut tile = body_art::variant(who.model, who.gender, cycle, phase)
        .unwrap_or_else(|| sheet.tile(strip, phase));
    super::individual::paint(&mut tile, who);
    if !who.wearing.is_empty() {
        attire::dress(
            &mut tile,
            who,
            Pose::Directional {
                sheet,
                facing,
                phase,
                cycle,
            },
        );
    }
    if dx < 0 {
        mirror(&mut tile);
    }
    tile
}

/// Keep the last observed heading when the feet plant. A creature with one
/// view keeps its own idle frames, mirrored just like the end of its stride.
pub fn resting(who: &Actor, beat: u8, dx: i32, dy: i32) -> Tile {
    if (dx == 0 && dy == 0) || body(who.model, who.is_self) != DELVER {
        let mut tile = actor(who, beat);
        if dx < 0 {
            mirror(&mut tile);
        }
        return tile;
    }
    animate(who, rest_sheet(), PoseCycle::Idle, beat, dx, dy)
}

fn rest_sheet() -> &'static Sheet {
    static REST: OnceLock<Sheet> = OnceLock::new();
    REST.get_or_init(|| Sheet::decode(include_bytes!("../../assets/cast-rest.png"), 2, FACINGS))
}

fn walk_sheet() -> &'static Sheet {
    static WALK: OnceLock<Sheet> = OnceLock::new();
    WALK.get_or_init(|| Sheet::read(include_bytes!("../../assets/cast-walk.png")))
}

fn melee_sheet() -> &'static Sheet {
    static MELEE: OnceLock<Sheet> = OnceLock::new();
    MELEE.get_or_init(|| Sheet::read(include_bytes!("../../assets/cast-melee.png")))
}

pub(super) fn preview(strip: usize, cycle: super::Cycle, phase: u8) -> Tile {
    let sheet = match cycle {
        super::Cycle::Idle => return atlas(strip, phase).clone(),
        super::Cycle::Walk => walk_sheet(),
        super::Cycle::Attack => melee_sheet(),
    };
    sheet.tile(strip, usize::from(phase) % sheet.frames)
}

fn bow_sheet() -> &'static Sheet {
    static BOW: OnceLock<Sheet> = OnceLock::new();
    BOW.get_or_init(|| Sheet::read(include_bytes!("../../assets/cast-bow.png")))
}

fn spell_sheet() -> &'static Sheet {
    static SPELL: OnceLock<Sheet> = OnceLock::new();
    SPELL.get_or_init(|| Sheet::read(include_bytes!("../../assets/cast-spell.png")))
}

fn reach_sheet() -> &'static Sheet {
    static REACH: OnceLock<Sheet> = OnceLock::new();
    REACH.get_or_init(|| Sheet::read(include_bytes!("../../assets/cast-reach.png")))
}

#[cfg(test)]
pub(super) fn review_equipment_poses(mut check: impl FnMut(Pose)) {
    for (sheet, cycle) in [
        (rest_sheet(), PoseCycle::Idle),
        (walk_sheet(), PoseCycle::Walk),
        (melee_sheet(), PoseCycle::Melee),
        (bow_sheet(), PoseCycle::Bow),
        (spell_sheet(), PoseCycle::Spell),
        (reach_sheet(), PoseCycle::Reach),
    ] {
        for facing in 0..FACINGS {
            for phase in 0..sheet.frames {
                check(Pose::Directional {
                    sheet,
                    facing,
                    phase,
                    cycle,
                });
            }
        }
    }
    for phase in 0..2 {
        check(Pose::Idle(phase));
    }
}

/// A complete cycle has two footfalls, at phases zero and four.
pub fn walking(who: &Actor, phase: u8, dx: i32, dy: i32) -> Tile {
    if dx == 0 && dy == 0 {
        return actor(who, phase);
    }
    animate(who, walk_sheet(), PoseCycle::Walk, phase, dx, dy)
}

/// Wind up through phase two, make contact at three and four, then recover.
pub fn action(who: &Actor, pose: Motion, phase: u8, dx: i32, dy: i32) -> Tile {
    let (sheet, cycle) = match pose {
        Motion::Melee => (melee_sheet(), PoseCycle::Melee),
        Motion::Bow if attire::has_bow(who) => (bow_sheet(), PoseCycle::Bow),
        // Thrown objects share the open-handed release. A bow and its arrow
        // only appear when a visible grip supplies the corresponding item.
        Motion::Bow | Motion::Toss | Motion::Brace | Motion::Cast => {
            (spell_sheet(), PoseCycle::Spell)
        }
        Motion::Reach => (reach_sheet(), PoseCycle::Reach),
    };
    animate(who, sheet, cycle, phase, dx, dy)
}
