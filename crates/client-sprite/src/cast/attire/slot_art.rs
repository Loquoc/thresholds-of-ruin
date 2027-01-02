//! Sparse authored replacement cells. Native outfit slots share the same
//! compact pose clock as the body atlas; each slot is decoded once.
use super::{Pose, Tile};
use crate::cast::EDGE;
use std::{io::Cursor, sync::OnceLock};

// A tile has only 1,024 pixels. Keep cached slot edits compact even
// when the same authored layer supplies every directional motion panel.
type FramePatch = Box<[(u16, u32)]>;

pub(super) struct SlotPatch {
    bytes: &'static [u8],
    views: usize,
    frames: OnceLock<Vec<FramePatch>>,
}

impl SlotPatch {
    pub(super) const fn new(bytes: &'static [u8]) -> Self {
        Self {
            bytes,
            views: 1,
            frames: OnceLock::new(),
        }
    }

    /// Five directional panels, then the distinct two legacy idle cells.
    pub(super) const fn directional(bytes: &'static [u8]) -> Self {
        Self {
            bytes,
            views: 6,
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
        let view = if self.views == 1 {
            0
        } else {
            frame.underlay_view()
        };
        let index = view * 48 + cycle.atlas_index(phase);
        let frames = self
            .frames
            .get_or_init(|| read_patches(self.bytes, self.views));
        for &(pixel, color) in &frames[index] {
            tile.0[usize::from(pixel)] = if color == 0 { 0 } else { color_map(color) };
        }
    }
}

/// A patch is not an ordinary sprite tile. Index zero leaves the original
/// pixel alone, one erases the replaced native layer, and higher indices paint
/// the authored replacement layer. The sparse edits are decoded once.
fn read_patches(bytes: &'static [u8], views: usize) -> Vec<FramePatch> {
    let width = views * 8 * EDGE;
    const HEIGHT: usize = 6 * EDGE;
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .expect("slot patch");
    let mut pixels = vec![0; width * HEIGHT];
    let info = reader.next_frame(&mut pixels).expect("slot patch pixels");
    assert_eq!((info.width as usize, info.height as usize), (width, HEIGHT));
    assert_eq!(info.color_type, png::ColorType::Indexed);
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let palette = reader.info().palette.as_deref().expect("slot patch colors");
    let colors = palette.as_chunks::<3>().0;
    let mut frames = vec![Vec::new(); views * 48];
    for (index, &pixel) in pixels.iter().enumerate() {
        if pixel == 0 {
            continue;
        }
        let x = index % width;
        let y = index / width;
        let color = if pixel == 1 {
            0
        } else {
            let [r, g, b] = colors[pixel as usize];
            u32::from_be_bytes([0, r, g, b])
        };
        let panel = x / (8 * EDGE);
        let phase = (x / EDGE) % 8;
        let pixel = u16::try_from((y % EDGE) * EDGE + x % EDGE).expect("slot patch tile extent");
        frames[panel * 48 + (y / EDGE) * 8 + phase].push((pixel, color));
    }
    frames.into_iter().map(Vec::into_boxed_slice).collect()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directional_slot_patch_keeps_legacy_and_authored_motion_cells_separate() {
        let frames = read_patches(include_bytes!("../../../assets/head-base-delver.png"), 6);
        assert_eq!(frames.len(), 6 * 48);
        assert_eq!(frames.iter().filter(|frame| !frame.is_empty()).count(), 212);
        // Canonical legacy idle and east directional rest have different
        // actual body art. Both decoded entries must remain available.
        assert_ne!(frames[0], frames[5 * 48]);
        assert_ne!(frames[1], frames[5 * 48 + 1]);
        for frame in frames {
            assert!(
                frame
                    .iter()
                    .all(|&(pixel, _)| usize::from(pixel) < EDGE * EDGE)
            );
            assert!(frame.windows(2).all(|pair| pair[0].0 < pair[1].0));
        }
        assert!(std::mem::size_of::<(u16, u32)>() <= 8);
    }
}
