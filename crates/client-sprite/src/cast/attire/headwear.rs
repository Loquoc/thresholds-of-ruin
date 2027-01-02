//! Authored head replacement layers and equipment shapes share the cast's
//! animation clock. A native decorative helm or cap yields only when an
//! actual worn head slot is present. Neutral bodies and gear stay native.
use super::{Piece, Pose, Tile, slot_art::SlotPatch};
use crate::cast::EDGE;
use std::{io::Cursor, sync::OnceLock};
use tor_client_3d_model::WearableLook;

/// Underlying presentation, independent of gear eligibility and grips.
#[derive(Clone, Copy)]
pub(super) enum HeadBase {
    Native,
    Uniform,
    Scout,
}

pub(super) fn apply_base(base: HeadBase, target: &mut Tile, frame: Pose) {
    static UNIFORM: SlotPatch =
        SlotPatch::new(include_bytes!("../../../assets/head-base-uniform.png"));
    static SCOUT: SlotPatch = SlotPatch::new(include_bytes!("../../../assets/head-base-scout.png"));
    match base {
        HeadBase::Native => {}
        HeadBase::Uniform => UNIFORM.apply(target, frame),
        HeadBase::Scout => SCOUT.apply(target, frame),
    }
}

const FACINGS: usize = 5;
const STYLES: usize = 2;

fn forms() -> &'static [Tile] {
    static FORMS: OnceLock<Vec<Tile>> = OnceLock::new();
    FORMS.get_or_init(|| {
        let mut reader = png::Decoder::new(Cursor::new(
            include_bytes!("../../../assets/headwear-forms.png").as_slice(),
        ))
        .read_info()
        .expect("headwear forms");
        let mut pixels = vec![0; FACINGS * STYLES * EDGE * EDGE * 4];
        let info = reader.next_frame(&mut pixels).expect("headwear pixels");
        assert_eq!(
            (info.width as usize, info.height as usize),
            (FACINGS * EDGE, STYLES * EDGE)
        );
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(info.bit_depth, png::BitDepth::Eight);
        let width = FACINGS * EDGE;
        let mut tiles = vec![Tile::default(); FACINGS * STYLES];
        for (i, &[r, g, b, a]) in pixels.as_chunks::<4>().0.iter().enumerate() {
            if a != 0 {
                let x = i % width;
                let y = i / width;
                tiles[(y / EDGE) * FACINGS + x / EDGE].0[(y % EDGE) * EDGE + x % EDGE] =
                    u32::from_be_bytes([0, r, g, b]);
            }
        }
        tiles
    })
}

fn anchor(tile: &Tile) -> Option<(i32, i32)> {
    tile.0
        .iter()
        .position(|&pixel| pixel != 0)
        .map(|i| ((i % EDGE) as i32, (i / EDGE) as i32))
}

/// The authored gear cutout already tracks each direction, reach and stride.
/// Read its anchor instead of duplicating all 42 translated poses for every
/// equipment shape. An absent or incompatible style retains the generic art.
pub(super) fn form(
    look: Option<WearableLook>,
    piece: Piece,
    frame: Pose,
    ordinary: &Tile,
) -> Option<Tile> {
    let row = match look? {
        WearableLook::IronSkullCap => 0,
        WearableLook::VisoredHelmet => 1,
        _ => return None,
    };
    if piece != Piece::Helm {
        return None;
    }
    static HELM_ANCHORS: OnceLock<[(i32, i32); FACINGS]> = OnceLock::new();
    let references = HELM_ANCHORS.get_or_init(|| {
        std::array::from_fn(|facing| {
            anchor(&Pose::reference_gear(piece as usize, facing)).expect("authored helmet anchor")
        })
    });
    let facing = frame.facing_index();
    let (x, y) = anchor(ordinary)?;
    let (reference_x, reference_y) = references[facing];
    let (dx, dy) = (x - reference_x, y - reference_y);
    let mut result = Tile::default();
    for (i, &color) in forms()[row * FACINGS + facing].0.iter().enumerate() {
        if color == 0 {
            continue;
        }
        let x = (i % EDGE) as i32 + dx;
        let y = (i / EDGE) as i32 + dy;
        if !(0..EDGE as i32).contains(&x) || !(0..EDGE as i32).contains(&y) {
            return None;
        }
        result.put(x, y, color);
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authored_headwear_forms_fit_every_directional_motion_anchor() {
        use crate::cast::motion::review_equipment_poses;
        review_equipment_poses(|frame| {
            let ordinary = frame.gear(Piece::Helm as usize, false);
            let skull = form(
                Some(WearableLook::IronSkullCap),
                Piece::Helm,
                frame,
                &ordinary,
            )
            .expect("skullcap must not fall back");
            let visor = form(
                Some(WearableLook::VisoredHelmet),
                Piece::Helm,
                frame,
                &ordinary,
            )
            .expect("visor must not fall back");
            assert!(skull != visor && skull != ordinary && visor != ordinary);
        });
    }
}
