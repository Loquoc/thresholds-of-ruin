//! Sparse authored replacement cells. Native outfit slots share the same
//! compact pose clock as the body atlas; each slot is decoded once.
use super::{Pose, Tile};
use crate::cast::EDGE;
use std::{io::Cursor, sync::OnceLock};

pub(super) struct SlotPatch {
    bytes: &'static [u8],
    frames: OnceLock<Vec<Vec<(usize, u32)>>>,
}

impl SlotPatch {
    pub(super) const fn new(bytes: &'static [u8]) -> Self {
        Self {
            bytes,
            frames: OnceLock::new(),
        }
    }

    pub(super) fn apply(&self, tile: &mut Tile, frame: Pose) {
        self.apply_mapped(tile, frame, |color| color);
    }

    /// Map only painted pixels; erasure always stays transparent.
    pub(super) fn apply_mapped(
        &self,
        tile: &mut Tile,
        frame: Pose,
        color_map: impl Fn(u32) -> u32,
    ) {
        let (cycle, phase) = frame.cycle_phase();
        let index = cycle.atlas_index(phase);
        let frames = self.frames.get_or_init(|| read_patches(self.bytes));
        for &(pixel, color) in &frames[index] {
            tile.0[pixel] = if color == 0 { 0 } else { color_map(color) };
        }
    }
}

/// A patch is not an ordinary sprite tile. Index zero leaves the original
/// pixel alone, one erases the replaced native layer, and higher indices paint
/// the authored replacement layer. The sparse edits are decoded once.
fn read_patches(bytes: &'static [u8]) -> Vec<Vec<(usize, u32)>> {
    const WIDTH: usize = 8 * EDGE;
    const HEIGHT: usize = 6 * EDGE;
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .expect("slot patch");
    let mut pixels = vec![0; WIDTH * HEIGHT];
    let info = reader.next_frame(&mut pixels).expect("slot patch pixels");
    assert_eq!((info.width as usize, info.height as usize), (WIDTH, HEIGHT));
    assert_eq!(info.color_type, png::ColorType::Indexed);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let palette = reader.info().palette.as_deref().expect("slot patch colors");
    let colors = palette.as_chunks::<3>().0;
    let mut frames = vec![Vec::new(); 48];
    for (index, &pixel) in pixels.iter().enumerate() {
        if pixel == 0 {
            continue;
        }
        let x = index % WIDTH;
        let y = index / WIDTH;
        let color = if pixel == 1 {
            0
        } else {
            let [r, g, b] = colors[pixel as usize];
            u32::from_be_bytes([0, r, g, b])
        };
        frames[(y / EDGE) * 8 + x / EDGE].push(((y % EDGE) * EDGE + x % EDGE, color));
    }
    frames
}
