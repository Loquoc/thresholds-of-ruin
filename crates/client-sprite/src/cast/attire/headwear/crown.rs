//! A compact crown fit resamples each authored form once and seats its
//! brim on the actual pose. Materials retain their source ink identities.
use super::{EDGE, Pose, Tile};

#[derive(Clone, Copy)]
pub(super) enum CrownCoverage {
    Open,
    Guarded,
}

#[derive(Clone, Copy)]
pub(super) struct CrownSeat {
    center: i32,
    brow: i32,
}

impl CrownSeat {
    pub(super) fn hobgoblin(frame: Pose) -> Self {
        // Measured native brow locations across the shared male and female
        // body poses. The lower face and ear silhouettes are not moved.
        const HOBGOBLIN_SEATS: [(i32, i32); 48] = [
            (15, 10),
            (15, 9),
            (15, 10),
            (15, 9),
            (15, 10),
            (15, 9),
            (15, 10),
            (15, 9),
            (16, 10),
            (16, 11),
            (16, 10),
            (16, 9),
            (16, 10),
            (16, 11),
            (16, 10),
            (16, 9),
            (16, 10),
            (15, 11),
            (15, 10),
            (16, 10),
            (16, 11),
            (16, 12),
            (16, 11),
            (16, 10),
            (16, 10),
            (15, 10),
            (15, 9),
            (16, 10),
            (16, 10),
            (16, 10),
            (16, 11),
            (16, 10),
            (16, 11),
            (16, 10),
            (15, 9),
            (16, 9),
            (16, 10),
            (16, 11),
            (16, 11),
            (16, 10),
            (16, 10),
            (16, 12),
            (16, 14),
            (18, 14),
            (18, 14),
            (16, 14),
            (16, 12),
            (16, 10),
        ];
        let (cycle, phase) = frame.cycle_phase();
        let (center, brow) = HOBGOBLIN_SEATS[cycle.atlas_index(phase)];
        Self { center, brow }
    }
}

pub(super) struct CompactForm {
    pixels: Tile,
    width: i32,
    brow_offset: i32,
}

impl CompactForm {
    pub(super) fn from_art(source: &Tile, coverage: CrownCoverage) -> Self {
        let (mut left, mut top, mut right, mut bottom) = (EDGE, EDGE, 0, 0);
        for (i, _) in source.0.iter().enumerate().filter(|(_, c)| **c != 0) {
            let (x, y) = (i % EDGE, i / EDGE);
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1);
        }
        assert!(right > left && bottom > top, "authored headwear art");
        let (sw, sh) = (right - left, bottom - top);
        let width = (sw * 15 + 9) / 18;
        let height = (sh * 4 + 2) / 5;
        let brim = match coverage {
            CrownCoverage::Open => sh,
            // Guarded forms share the original helm's brow at row eleven.
            // Keep the colored cheek/visor art below that anatomical seat.
            CrownCoverage::Guarded => 11usize.saturating_sub(top).clamp(1, sh),
        };
        let mut pixels = Tile::default();
        for y in 0..height {
            for x in 0..width {
                let sx = left + (2 * x + 1) * sw / (2 * width);
                let sy = top + (2 * y + 1) * sh / (2 * height);
                let color = source.0[sy * EDGE + sx];
                if color != 0 {
                    pixels.put(x as i32, y as i32, color);
                }
            }
        }
        Self {
            pixels,
            width: width as i32,
            brow_offset: ((brim * 4 + 2) / 5) as i32,
        }
    }

    pub(super) fn at(&self, seat: CrownSeat) -> Tile {
        let (x, y) = (
            seat.center - self.width / 2,
            seat.brow + 1 - self.brow_offset,
        );
        let mut out = Tile::default();
        for (i, &color) in self.pixels.0.iter().enumerate() {
            if color != 0 {
                out.put(x + (i % EDGE) as i32, y + (i / EDGE) as i32, color);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::Piece;
    use super::super::{HeadBase, form, ordinary_at_seat};
    use super::*;
    use crate::cast::motion::review_equipment_poses;
    use tor_client_3d_model::WearableLook;
    use tor_protocol::livery::{Livery, Metal};

    #[test]
    fn compact_open_forms_stop_at_brow_and_guarded_shapes_keep_distinct_trim() {
        use WearableLook::*;
        review_equipment_poses(|frame| {
            if frame.facing_index() != 0 {
                return;
            }
            let seat = CrownSeat::hobgoblin(frame);
            let base = HeadBase::Hobgoblin { female: false };
            let mut forms = Vec::new();
            for (look, piece, open) in [
                (IronSkullCap, Piece::Helm, true),
                (VisoredHelmet, Piece::Helm, false),
                (Fedora, Piece::Hat, true),
                (ConicalHat, Piece::Hat, true),
                (DentedPot, Piece::Helm, true),
                (HardHat, Piece::Helm, true),
                (EtchedHelmet, Piece::Helm, false),
                (CrestedHelmet, Piece::Helm, false),
                (PlumedHelmet, Piece::Helm, false),
            ] {
                let ordinary = ordinary_at_seat(base, frame, piece);
                let authored =
                    form(Some(look), piece, frame, &ordinary, base).expect("compact named form");
                let original = authored.art.clone();
                assert!(!forms.contains(&original), "distinct named shape {look:?}");
                if open {
                    assert!(
                        original.0[(seat.brow as usize + 1) * EDGE..]
                            .iter()
                            .all(|&px| px == 0),
                        "open {look:?} cannot cover eyes"
                    );
                }
                if look == HardHat {
                    assert!(
                        original
                            .0
                            .iter()
                            .any(|p| matches!(p, 0xdca54a | 0xffdf77 | 0xfff4b9)),
                        "compact lamp remains visible"
                    );
                }
                if look == IronSkullCap {
                    assert_ne!(
                        original,
                        authored.finished(
                            piece,
                            Some(Livery {
                                metal: Some(Metal::Bronze),
                                ..Livery::default()
                            })
                        )
                    );
                }
                forms.push(original);
            }
            let hat = ordinary_at_seat(base, frame, Piece::Hat);
            assert!(
                hat.0[(seat.brow as usize + 1) * EDGE..]
                    .iter()
                    .all(|&px| px == 0)
            );
        });
    }
}
