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
    /// Tall native hair and lateral ears use a higher, slightly rearward hat seat.
    HighCrown,
    /// The rendered delver has a removable ornamental hood.
    Delver,
}

pub(super) fn apply_base(base: HeadBase, target: &mut Tile, frame: Pose) {
    static UNIFORM: SlotPatch =
        SlotPatch::new(include_bytes!("../../../assets/head-base-uniform.png"));
    static SCOUT: SlotPatch = SlotPatch::new(include_bytes!("../../../assets/head-base-scout.png"));
    match base {
        HeadBase::Native | HeadBase::HighCrown | HeadBase::Delver => {}
        HeadBase::Uniform => UNIFORM.apply(target, frame),
        HeadBase::Scout => SCOUT.apply(target, frame),
    }
}

const FACINGS: usize = 5;
const STYLES: usize = 3;

/// The rendered adventurer's ornamental hood yields to a narrow hat.
/// The same authored underlay works across hat forms and motion cues.
fn apply_delver_base(target: &mut Tile, frame: Pose) {
    static DELVER: SlotPatch =
        SlotPatch::directional(include_bytes!("../../../assets/head-base-delver.png"));
    DELVER.apply(target, frame);
}

struct FormArt {
    tile: Tile,
    min: (i32, i32),
}

fn forms() -> &'static [FormArt] {
    static FORMS: OnceLock<Vec<FormArt>> = OnceLock::new();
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
            .into_iter()
            .map(|tile| {
                let min = tile
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_, color)| **color != 0)
                    .fold((EDGE as i32, EDGE as i32), |(x, y), (i, _)| {
                        (x.min((i % EDGE) as i32), y.min((i / EDGE) as i32))
                    });
                FormArt { tile, min }
            })
            .collect()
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
pub(super) struct Form {
    pub art: Tile,
    replace_delver_hood: bool,
}

impl Form {
    pub(super) fn apply_base(&self, tile: &mut Tile, frame: Pose) {
        if self.replace_delver_hood {
            apply_delver_base(tile, frame);
        }
    }
}

pub(super) fn form(
    look: Option<WearableLook>,
    piece: Piece,
    frame: Pose,
    ordinary: &Tile,
    base: HeadBase,
) -> Option<Form> {
    let row = match look? {
        WearableLook::IronSkullCap if piece == Piece::Helm => 0,
        WearableLook::VisoredHelmet if piece == Piece::Helm => 1,
        WearableLook::Fedora if piece == Piece::Hat => 2,
        _ => return None,
    };
    static HELM_ANCHORS: OnceLock<[(i32, i32); FACINGS]> = OnceLock::new();
    static HAT_ANCHORS: OnceLock<[(i32, i32); FACINGS]> = OnceLock::new();
    let anchors = match piece {
        Piece::Helm => &HELM_ANCHORS,
        Piece::Hat => &HAT_ANCHORS,
        _ => return None,
    };
    let references = anchors.get_or_init(|| {
        std::array::from_fn(|facing| {
            anchor(&Pose::reference_gear(piece as usize, facing)).expect("authored headwear anchor")
        })
    });
    let facing = frame.facing_index();
    let (x, y) = anchor(ordinary)?;
    let (reference_x, reference_y) = references[facing];
    let (mut dx, mut dy) = (x - reference_x, y - reference_y);
    let source = &forms()[row * FACINGS + facing];
    if piece == Piece::Hat && matches!(base, HeadBase::HighCrown) {
        // The broad crown sits higher and farther back. Keep the entire
        // authored brim, even when a tall motion reaches the tile edge.
        dx += (-1).max(-source.min.0 - dx);
        dy += (-2).max(-source.min.1 - dy);
    }
    let mut result = Tile::default();
    for (i, &color) in source.tile.0.iter().enumerate() {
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
    Some(Form {
        art: result,
        replace_delver_hood: piece == Piece::Hat && matches!(base, HeadBase::Delver),
    })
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
                HeadBase::Native,
            )
            .expect("skullcap must not fall back")
            .art;
            let visor = form(
                Some(WearableLook::VisoredHelmet),
                Piece::Helm,
                frame,
                &ordinary,
                HeadBase::Native,
            )
            .expect("visor must not fall back")
            .art;
            assert!(skull != visor && skull != ordinary && visor != ordinary);
        });
    }

    #[test]
    fn hat_and_helm_reference_anchors_are_independently_keyed_for_every_pose() {
        use crate::cast::motion::review_equipment_poses;
        review_equipment_poses(|frame| {
            let hat = frame.gear(Piece::Hat as usize, false);
            let helm = frame.gear(Piece::Helm as usize, false);
            let fedora = form(
                Some(WearableLook::Fedora),
                Piece::Hat,
                frame,
                &hat,
                HeadBase::Native,
            )
            .expect("every Fedora pose has an authored form")
            .art;
            let visor = form(
                Some(WearableLook::VisoredHelmet),
                Piece::Helm,
                frame,
                &helm,
                HeadBase::Native,
            )
            .expect("every visor pose still fits")
            .art;
            assert!(fedora != hat && visor != helm);
            let raised = form(
                Some(WearableLook::Fedora),
                Piece::Hat,
                frame,
                &hat,
                HeadBase::HighCrown,
            )
            .expect("the high crown keeps the whole authored fedora");
            assert_eq!(
                fedora.0.iter().filter(|&&p| p != 0).count(),
                raised.art.0.iter().filter(|&&p| p != 0).count()
            );
            assert!(!raised.replace_delver_hood);
            assert!(
                form(
                    Some(WearableLook::Fedora),
                    Piece::Hat,
                    frame,
                    &hat,
                    HeadBase::Delver
                )
                .unwrap()
                .replace_delver_hood
            );
            assert_eq!(
                fedora,
                form(
                    Some(WearableLook::Fedora),
                    Piece::Hat,
                    frame,
                    &hat,
                    HeadBase::Native
                )
                .unwrap()
                .art
            );
            assert!(
                form(
                    Some(WearableLook::Fedora),
                    Piece::Helm,
                    frame,
                    &helm,
                    HeadBase::Native
                )
                .is_none()
            );
            assert!(
                form(
                    Some(WearableLook::VisoredHelmet),
                    Piece::Hat,
                    frame,
                    &hat,
                    HeadBase::Native
                )
                .is_none()
            );
        });
    }
}
