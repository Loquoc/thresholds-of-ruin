//! Authored head replacement layers and equipment shapes share the cast's
//! animation clock. A native decorative helm or cap yields only when an
//! actual worn head slot is present. Neutral bodies and gear stay native.
use super::{
    BLUE, GOLD, HIDE, Piece, Pose, Ramp, STEEL, Tile, finish_gear, metal, paint_dyes,
    slot_art::SlotPatch,
};
use crate::cast::EDGE;
use std::{io::Cursor, sync::OnceLock};
use tor_client_3d_model::WearableLook;
use tor_protocol::livery::Livery;
mod crown;
use crown::{CompactForm, CrownCoverage, CrownSeat};

/// Underlying presentation, independent of gear eligibility and grips.
#[derive(Clone, Copy)]
pub(super) enum HeadBase {
    Native,
    Uniform,
    Scout,
    /// The authored robed humanoids share a separate tracked cranium.
    Robe,
    /// Tall native hair and lateral ears use a higher, slightly rearward hat seat.
    HighCrown,
    /// The broad tapered goblinoid crown has a separate authored seat and
    /// native hair underlay for each body art.
    Hobgoblin { female: bool },
    /// The rendered delver has a removable ornamental hood.
    Delver,
}

pub(super) fn apply_base(base: HeadBase, target: &mut Tile, frame: Pose) {
    static UNIFORM: SlotPatch =
        SlotPatch::new(include_bytes!("../../../assets/head-base-uniform.png"));
    static SCOUT: SlotPatch = SlotPatch::new(include_bytes!("../../../assets/head-base-scout.png"));
    static ROBE: SlotPatch =
        SlotPatch::new(include_bytes!("../../../assets/head-base-robe.png"));
    static HOBGOBLIN_MALE: SlotPatch =
        SlotPatch::new(include_bytes!("../../../assets/head-base-hobgoblin-male.png"));
    static HOBGOBLIN_FEMALE: SlotPatch =
        SlotPatch::new(include_bytes!("../../../assets/head-base-hobgoblin-female.png"));
    match base {
        HeadBase::Robe => ROBE.apply(target, frame),
        HeadBase::Hobgoblin { female } => {
            let underlay = if female { &HOBGOBLIN_FEMALE } else { &HOBGOBLIN_MALE };
            underlay.apply(target, frame);
        }
        HeadBase::Native | HeadBase::HighCrown | HeadBase::Delver => {}
        HeadBase::Uniform => UNIFORM.apply(target, frame),
        HeadBase::Scout => SCOUT.apply(target, frame),
    }
}

/// Each headwear cut follows the body's actual head seat. The robed
/// humanoids have a different authored carriage than the Delver, shared
/// across both robe pigments and each motion cycle. These are measured
/// reference-head translations, not guesses from live garment colors.
pub(super) fn ordinary_at_seat(base: HeadBase, frame: Pose, piece: Piece) -> Tile {
    if let Some(seat) = base.compact_seat(frame) {
        static HELM: OnceLock<CompactForm> = OnceLock::new();
        static HAT: OnceLock<CompactForm> = OnceLock::new();
        let form = match piece {
            Piece::Helm => HELM.get_or_init(|| {
                CompactForm::from_art(&Pose::reference_gear(Piece::Helm as usize, 0), CrownCoverage::Guarded)
            }),
            Piece::Hat => HAT.get_or_init(|| {
                CompactForm::from_art(&Pose::reference_gear(Piece::Hat as usize, 0), CrownCoverage::Open)
            }),
            _ => return frame.gear(piece as usize, false),
        };
        return form.at(seat);
    }
    if !matches!(base, HeadBase::Robe) {
        return frame.gear(piece as usize, false);
    }
    const ROBE_SEATS: [(i32, i32); 48] = [
    (-2, 0), (-2, 1), (-2, 0), (-2, 1), (-2, 0), (-2, 1), (-2, 0), (-2, 1),
    (-1, 0), (-1, 1), (-1, 0), (-1, -1), (-1, 0), (-1, 1), (-1, 0), (-1, -1),
    (-1, 0), (-2, 1), (-3, 0), (-1, 0), (-1, 1), (0, 2), (0, 1), (-1, 0),
    (-1, 0), (-2, 0), (-2, -1), (-1, 0), (0, 0), (0, 0), (-1, 1), (-1, 0),
    (-1, 1), (-1, 0), (-2, -1), (-1, -1), (0, 0), (0, 1), (-1, 1), (-1, 0),
    (-1, 0), (0, 2), (0, 4), (1, 4), (1, 4), (0, 4), (0, 2), (-1, 0),
    ];
    let (cycle, phase) = frame.cycle_phase();
    let (dx, dy) = ROBE_SEATS[cycle.atlas_index(phase)];
    let source = Pose::reference_gear(piece as usize, frame.facing_index());
    let mut seated = Tile::default();
    for (i, &color) in source.0.iter().enumerate() {
        if color != 0 {
            seated.put((i % EDGE) as i32 + dx, (i / EDGE) as i32 + dy, color);
        }
    }
    seated
}

impl HeadBase {
    fn compact_seat(self, frame: Pose) -> Option<CrownSeat> {
        match self {
            Self::Hobgoblin { .. } => Some(CrownSeat::hobgoblin(frame)),
            _ => None,
        }
    }
}

const FACINGS: usize = 5;
const STYLES: usize = 9;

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
    /// Keep the covered native crown above this fitted brim; the
    /// existing cutout is the authored slot mask, not a color guess.
    covered_crown_end: Option<usize>,
    finish: FormFinish,
}

#[derive(Clone, Copy)]
enum FormFinish {
    Ordinary,
    Channels(&'static [(Ramp, FinishChannel)]),
}

#[derive(Clone, Copy)]
enum FinishChannel {
    Primary,
    Secondary,
    Trim,
    Metal,
    Leather,
}

impl FinishChannel {
    fn color(self, finish: Livery) -> Option<tor_protocol::livery::Rgb> {
        match self {
            Self::Primary => finish.primary,
            Self::Secondary => finish.secondary,
            Self::Trim => finish.trim,
            Self::Metal => finish.metal.map(metal),
            Self::Leather => finish.leather,
        }
    }
}

const PLUME_COVERTS: Ramp = [0x594649, 0x96827c, 0xc9bda7, 0xe7dfc3, 0xfff4df];
const CREST_BRUSH: Ramp = [0x4a202b, 0x7a2833, 0xad363a, 0xd85842, 0xf08b62];
const ETCHED_PATINA: Ramp = [0x17383a, 0x245b57, 0x428077, 0x7eb1a0, 0xc5d9b5];
const FEDORA_BAND: Ramp = [0x25202c, 0x41323b, 0x5b454e, 0x78606a, 0xa0828c];

impl Form {
    pub(super) fn apply_base(&self, tile: &mut Tile, frame: Pose, ordinary: &Tile) {
        if self.replace_delver_hood {
            apply_delver_base(tile, frame);
        }
        if let Some(end) = self.covered_crown_end {
            for (pixel, &covered) in tile.0.iter_mut().zip(&ordinary.0).take(end * EDGE) {
                if covered != 0 {
                    *pixel = 0;
                }
            }
        }
    }

    pub(super) fn finished(mut self, piece: Piece, livery: Option<Livery>) -> Tile {
        match self.finish {
            FormFinish::Ordinary => finish_gear(&mut self.art, piece, livery),
            FormFinish::Channels(channels) => {
                if let Some(finish) = livery {
                    // Each form declares only the finish channels its art uses.
                    // Resolve the five available Livery fields without a heap
                    // allocation, then classify each original pixel once.
                    assert!(channels.len() <= 5);
                    let dyes: [(Ramp, Option<tor_protocol::livery::Rgb>); 5] =
                        std::array::from_fn(|i| {
                            channels.get(i).map_or(([0; 5], None), |&(source, channel)| {
                                (source, channel.color(finish))
                            })
                        });
                    paint_dyes(&mut self.art, dyes);
                }
            }
        }
        self.art
    }
}

pub(super) fn form(
    look: Option<WearableLook>,
    piece: Piece,
    frame: Pose,
    ordinary: &Tile,
    base: HeadBase,
) -> Option<Form> {
    let (row, crown, finish) = match look? {
        WearableLook::IronSkullCap if piece == Piece::Helm => (0, None, FormFinish::Ordinary),
        WearableLook::VisoredHelmet if piece == Piece::Helm => (1, None, FormFinish::Ordinary),
        WearableLook::Fedora if piece == Piece::Hat => (
            2,
            None,
            FormFinish::Channels(&[
                (HIDE, FinishChannel::Primary),
                (FEDORA_BAND, FinishChannel::Secondary),
            ]),
        ),
        WearableLook::ConicalHat if piece == Piece::Hat => (
            3,
            Some(9),
            FormFinish::Channels(&[(BLUE, FinishChannel::Primary), (GOLD, FinishChannel::Trim)]),
        ),
        WearableLook::DentedPot if piece == Piece::Helm => (
            4,
            Some(10),
            FormFinish::Channels(&[
                (STEEL, FinishChannel::Metal),
                (HIDE, FinishChannel::Leather),
            ]),
        ),
        WearableLook::HardHat if piece == Piece::Helm => (
            5,
            Some(11),
            FormFinish::Channels(&[
                (STEEL, FinishChannel::Metal),
                (GOLD, FinishChannel::Trim),
            ]),
        ),
        WearableLook::EtchedHelmet if piece == Piece::Helm => (
            6,
            None,
            FormFinish::Channels(&[
                (ETCHED_PATINA, FinishChannel::Metal),
                (GOLD, FinishChannel::Trim),
            ]),
        ),
        WearableLook::CrestedHelmet if piece == Piece::Helm => (
            7,
            None,
            FormFinish::Channels(&[
                (STEEL, FinishChannel::Metal),
                (CREST_BRUSH, FinishChannel::Primary),
                (GOLD, FinishChannel::Trim),
            ]),
        ),
        WearableLook::PlumedHelmet if piece == Piece::Helm => (
            8,
            None,
            FormFinish::Channels(&[
                (STEEL, FinishChannel::Metal),
                (CREST_BRUSH, FinishChannel::Primary),
                (PLUME_COVERTS, FinishChannel::Secondary),
                (GOLD, FinishChannel::Trim),
            ]),
        ),
        _ => return None,
    };
    if let Some(seat) = base.compact_seat(frame) {
        // The same nine disclosed forms are fitted to the compact crown.
        // Coverage remains authored per form: guards wrap the cheeks,
        // while open caps and brimmed hats stop above the eyes.
        static COMPACT: OnceLock<Vec<CompactForm>> = OnceLock::new();
        const COVERAGE: [CrownCoverage; STYLES] = [
            CrownCoverage::Open,
            CrownCoverage::Guarded,
            CrownCoverage::Open,
            CrownCoverage::Open,
            CrownCoverage::Open,
            CrownCoverage::Open,
            CrownCoverage::Guarded,
            CrownCoverage::Guarded,
            CrownCoverage::Guarded,
        ];
        let art = COMPACT.get_or_init(|| {
            (0..STYLES)
                .map(|i| CompactForm::from_art(&forms()[i * FACINGS].tile, COVERAGE[i]))
                .collect()
        });
        return Some(Form {
            art: art[row].at(seat),
            replace_delver_hood: false,
            covered_crown_end: None,
            finish,
        });
    }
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
    if (piece == Piece::Hat || crown.is_some()) && matches!(base, HeadBase::HighCrown) {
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
        replace_delver_hood: (piece == Piece::Hat || crown.is_some())
            && matches!(base, HeadBase::Delver),
        covered_crown_end: crown
            .map(|height| (source.min.1 + dy + height).clamp(0, EDGE as i32) as usize),
        finish,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{dyed_ramp, remap_color};
    #[test]
    fn hard_hat_has_directional_brim_lamp_and_native_finish_channels() {
        use crate::cast::motion::review_equipment_poses;
        use tor_protocol::livery::{Metal, Rgb};
        const LENS: [u32; 3] = [0xdca54a, 0xffdf77, 0xfff4b9];

        review_equipment_poses(|frame| {
            let ordinary = frame.gear(Piece::Helm as usize, false);
            for base in [HeadBase::Native, HeadBase::HighCrown, HeadBase::Delver] {
                let hat = form(
                    Some(WearableLook::HardHat),
                    Piece::Helm,
                    frame,
                    &ordinary,
                    base,
                )
                .expect("the hard hat has an independent authored form");
                let original = hat.art.clone();
                assert_ne!(original, ordinary);
                assert!(hat.covered_crown_end.is_some());
                assert_eq!(hat.replace_delver_hood, matches!(base, HeadBase::Delver));
                assert!(original.0.iter().any(|p| STEEL.contains(p)));
                assert!(original.0.iter().any(|p| GOLD.contains(p)));
                assert_eq!(
                    original.0.iter().any(|p| LENS.contains(p)),
                    frame.facing_index() <= 2,
                    "only the forward-facing lamps show their lens"
                );
                let finish = Livery {
                    metal: Some(Metal::Bronze),
                    trim: Some(Rgb::hex(STEEL[2])),
                    primary: Some(Rgb::hex(0x49a58a)),
                    leather: Some(Rgb::hex(0xb040a0)),
                    ..Livery::default()
                };
                let painted = hat.finished(Piece::Helm, Some(finish));
                let steel = dyed_ramp(metal(finish.metal.unwrap()));
                let trim = dyed_ramp(finish.trim.unwrap());
                for (actual, source) in painted.0.into_iter().zip(original.0) {
                    let expected = if STEEL.contains(&source) {
                        remap_color(source, STEEL, steel)
                    } else {
                        remap_color(source, GOLD, trim)
                    };
                    assert_eq!(actual, expected, "material once; lens remains luminous");
                }
            }
        });
    }

    #[test]
    fn dented_pot_has_its_own_shallow_metal_form_at_every_motion_anchor() {
        use crate::cast::motion::review_equipment_poses;
        use tor_protocol::livery::{Metal, Rgb};
        review_equipment_poses(|frame| {
            let ordinary = frame.gear(Piece::Helm as usize, false);
            let pot = form(
                Some(WearableLook::DentedPot),
                Piece::Helm,
                frame,
                &ordinary,
                HeadBase::Native,
            )
            .expect("the dented pot has an independent authored form");
            let original = pot.art.clone();
            assert_ne!(original, ordinary);
            assert!(pot.covered_crown_end.is_some());
            assert!(original.0.iter().any(|p| HIDE.contains(p)));
            assert!(original.0.iter().any(|p| STEEL.contains(p)));
            let finish = Livery {
                metal: Some(Metal::Bronze),
                leather: Some(Rgb::hex(STEEL[2])),
                primary: Some(Rgb::hex(0x56aa8f)),
                trim: Some(Rgb::hex(HIDE[2])),
                ..Livery::default()
            };
            let painted = pot.finished(Piece::Helm, Some(finish));
            let steel = dyed_ramp(metal(finish.metal.unwrap()));
            let leather = dyed_ramp(finish.leather.unwrap());
            for (actual, source) in painted.0.into_iter().zip(original.0) {
                let expected = if STEEL.contains(&source) {
                    remap_color(source, STEEL, steel)
                } else {
                    remap_color(source, HIDE, leather)
                };
                assert_eq!(actual, expected, "paint original material exactly once");
            }
            assert!(
                form(
                    Some(WearableLook::DentedPot),
                    Piece::Helm,
                    frame,
                    &ordinary,
                    HeadBase::Delver,
                )
                .unwrap()
                .replace_delver_hood
            );
        });
    }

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

    #[test]
    fn conical_hat_has_its_own_shape_at_every_motion_anchor() {
        use crate::cast::motion::review_equipment_poses;
        review_equipment_poses(|frame| {
            let ordinary = frame.gear(Piece::Hat as usize, false);
            let cone = form(
                Some(WearableLook::ConicalHat),
                Piece::Hat,
                frame,
                &ordinary,
                HeadBase::Native,
            )
            .expect("the conical hat must not fall back to the generic leather hat");
            let fedora = form(
                Some(WearableLook::Fedora),
                Piece::Hat,
                frame,
                &ordinary,
                HeadBase::Native,
            )
            .expect("authored Fedora control");
            assert!(cone.art != ordinary && cone.art != fedora.art);
        });
    }

    #[test]
    fn fitted_hat_coverage_and_finish_use_the_authored_slot_and_materials() {
        use crate::cast::motion::review_equipment_poses;
        use tor_protocol::livery::Rgb;
        review_equipment_poses(|frame| {
            let ordinary = frame.gear(Piece::Hat as usize, false);
            for base in [HeadBase::Native, HeadBase::HighCrown] {
                let cone = form(
                    Some(WearableLook::ConicalHat),
                    Piece::Hat,
                    frame,
                    &ordinary,
                    base,
                )
                .expect("whole conical hat must fit");
                let end = cone.covered_crown_end.expect("covered crown end") * EDGE;
                let original = cone.art.clone();
                let mut body = Tile([0xffffff; EDGE * EDGE]);
                cone.apply_base(&mut body, frame, &ordinary);
                for (i, &color) in body.0.iter().enumerate() {
                    assert_eq!(color == 0, i < end && ordinary.0[i] != 0);
                }
                let finish = Livery {
                    primary: Some(Rgb::hex(GOLD[2])),
                    trim: Some(Rgb::hex(0x42ac70)),
                    leather: Some(Rgb::hex(0x9734d2)),
                    ..Livery::default()
                };
                let painted = cone.finished(Piece::Hat, Some(finish));
                let fabric = dyed_ramp(finish.primary.unwrap());
                let trim = dyed_ramp(finish.trim.unwrap());
                for (actual, source) in painted.0.into_iter().zip(original.0) {
                    let expected = if BLUE.contains(&source) {
                        remap_color(source, BLUE, fabric)
                    } else {
                        remap_color(source, GOLD, trim)
                    };
                    assert_eq!(
                        actual, expected,
                        "native material must not be painted twice"
                    );
                }
            }
        });
    }

    #[test]
    fn fedora_uses_primary_and_secondary_instead_of_the_generic_leather_finish() {
        use crate::cast::motion::review_equipment_poses;
        use tor_protocol::livery::Rgb;
        review_equipment_poses(|frame| {
            let ordinary = frame.gear(Piece::Hat as usize, false);
            let make = || {
                form(
                    Some(WearableLook::Fedora),
                    Piece::Hat,
                    frame,
                    &ordinary,
                    HeadBase::Native,
                )
                .unwrap()
            };
            let neutral = make().art;
            let primary = make().finished(
                Piece::Hat,
                Some(Livery {
                    primary: Some(Rgb::hex(0x3269b8)),
                    ..Livery::default()
                }),
            );
            let secondary = make().finished(
                Piece::Hat,
                Some(Livery {
                    secondary: Some(Rgb::hex(0xc3b491)),
                    ..Livery::default()
                }),
            );
            let leather = make().finished(
                Piece::Hat,
                Some(Livery {
                    leather: Some(Rgb::hex(0xb13999)),
                    ..Livery::default()
                }),
            );
            assert!(
                neutral != primary && neutral != secondary && neutral == leather,
                "Fedora crown and band must follow their actual source channels"
            );
            let accent_alias = Rgb::hex(FEDORA_BAND[2]);
            let fabric_alias = Rgb::hex(HIDE[2]);
            let crossed = make().finished(
                Piece::Hat,
                Some(Livery {
                    primary: Some(accent_alias),
                    secondary: Some(fabric_alias),
                    ..Livery::default()
                }),
            );
            let primary_ramp = dyed_ramp(Rgb::hex(0x3269b8));
            let secondary_ramp = dyed_ramp(Rgb::hex(0xc3b491));
            let alias_primary_ramp = dyed_ramp(accent_alias);
            let alias_secondary_ramp = dyed_ramp(fabric_alias);
            for (i, &pixel) in neutral.0.iter().enumerate() {
                assert_eq!(primary.0[i], remap_color(pixel, HIDE, primary_ramp));
                assert_eq!(
                    secondary.0[i],
                    remap_color(pixel, FEDORA_BAND, secondary_ramp)
                );
                let expected = if HIDE.contains(&pixel) {
                    remap_color(pixel, HIDE, alias_primary_ramp)
                } else {
                    remap_color(pixel, FEDORA_BAND, alias_secondary_ramp)
                };
                assert_eq!(crossed.0[i], expected, "finish channels must not cascade");
            }
        });
    }

    #[test]
    fn etched_helmet_keeps_its_native_metal_and_ornament_on_all_motion_anchors() {
        use crate::cast::motion::review_equipment_poses;
        use tor_protocol::livery::{Metal, Rgb};
        const PATINA: Ramp = [0x17383a, 0x245b57, 0x428077, 0x7eb1a0, 0xc5d9b5];

        review_equipment_poses(|frame| {
            let ordinary = frame.gear(Piece::Helm as usize, false);
            for base in [HeadBase::Native, HeadBase::HighCrown, HeadBase::Delver] {
                let etched = form(
                    Some(WearableLook::EtchedHelmet),
                    Piece::Helm,
                    frame,
                    &ordinary,
                    base,
                )
                .expect("the etched helmet has separately authored metal and trim");
                let original = etched.art.clone();
                assert_ne!(original, ordinary);
                assert!(original.0.iter().any(|p| PATINA.contains(p)));
                assert!(original.0.iter().any(|p| GOLD.contains(p)));
                let finish = Livery {
                    metal: Some(Metal::Iron),
                    trim: Some(Rgb::hex(PATINA[2])),
                    primary: Some(Rgb::hex(0x49a58a)),
                    ..Livery::default()
                };
                let painted = etched.finished(Piece::Helm, Some(finish));
                let metal = dyed_ramp(metal(finish.metal.unwrap()));
                let trim = dyed_ramp(finish.trim.unwrap());
                for (actual, source) in painted.0.into_iter().zip(original.0) {
                    let expected = if PATINA.contains(&source) {
                        remap_color(source, PATINA, metal)
                    } else {
                        remap_color(source, GOLD, trim)
                    };
                    assert_eq!(actual, expected, "independent metal and etched ornament");
                }
            }
        });
    }

    #[test]
    fn crested_helmet_retains_its_brush_metal_and_trim_at_every_motion_anchor() {
        use crate::cast::motion::review_equipment_poses;
        use tor_protocol::livery::{Metal, Rgb};
        const BRUSH: Ramp = [0x4a202b, 0x7a2833, 0xad363a, 0xd85842, 0xf08b62];

        review_equipment_poses(|frame| {
            let ordinary = frame.gear(Piece::Helm as usize, false);
            for base in [HeadBase::Native, HeadBase::HighCrown, HeadBase::Delver] {
                let crest = form(
                    Some(WearableLook::CrestedHelmet),
                    Piece::Helm,
                    frame,
                    &ordinary,
                    base,
                )
                .expect("crested helmet retains authored brush in every pose");
                let original = crest.art.clone();
                assert!(original.0.iter().filter(|p| BRUSH.contains(p)).count() >= 4);
                assert!(original.0.iter().any(|p| STEEL.contains(p)));
                assert!(original.0.iter().any(|p| GOLD.contains(p)));
                let finish = Livery {
                    primary: Some(Rgb::hex(STEEL[2])),
                    trim: Some(Rgb::hex(BRUSH[2])),
                    metal: Some(Metal::Bronze),
                    ..Livery::default()
                };
                let painted = crest.finished(Piece::Helm, Some(finish));
                let brush = dyed_ramp(finish.primary.unwrap());
                let metal = dyed_ramp(metal(finish.metal.unwrap()));
                let trim = dyed_ramp(finish.trim.unwrap());
                for (actual, source) in painted.0.into_iter().zip(original.0) {
                    let expected = if BRUSH.contains(&source) {
                        remap_color(source, BRUSH, brush)
                    } else if STEEL.contains(&source) {
                        remap_color(source, STEEL, metal)
                    } else {
                        remap_color(source, GOLD, trim)
                    };
                    assert_eq!(actual, expected, "independent brush, metal and trim");
                }
            }
        });
    }

    #[test]
    fn plumed_helmet_preserves_independent_feather_layers_through_every_pose() {
        use crate::cast::motion::review_equipment_poses;
        use tor_protocol::livery::{Metal, Rgb};
        const COVERTS: Ramp = [0x594649, 0x96827c, 0xc9bda7, 0xe7dfc3, 0xfff4df];

        review_equipment_poses(|frame| {
            let ordinary = frame.gear(Piece::Helm as usize, false);
            for base in [HeadBase::Native, HeadBase::HighCrown, HeadBase::Delver] {
                let plume = form(
                    Some(WearableLook::PlumedHelmet),
                    Piece::Helm,
                    frame,
                    &ordinary,
                    base,
                )
                .expect("plumed helmet keeps its broad feather form in every pose");
                let original = plume.art.clone();
                for ramp in [CREST_BRUSH, COVERTS, STEEL, GOLD] {
                    assert!(original.0.iter().any(|p| ramp.contains(p)));
                }
                let finish = Livery {
                    primary: Some(Rgb::hex(COVERTS[2])),
                    secondary: Some(Rgb::hex(STEEL[2])),
                    trim: Some(Rgb::hex(CREST_BRUSH[2])),
                    metal: Some(Metal::Bronze),
                    ..Livery::default()
                };
                let painted = plume.finished(Piece::Helm, Some(finish));
                let feathers = dyed_ramp(finish.primary.unwrap());
                let coverts = dyed_ramp(finish.secondary.unwrap());
                let metal = dyed_ramp(metal(finish.metal.unwrap()));
                let trim = dyed_ramp(finish.trim.unwrap());
                for (actual, source) in painted.0.into_iter().zip(original.0) {
                    let expected = if CREST_BRUSH.contains(&source) {
                        remap_color(source, CREST_BRUSH, feathers)
                    } else if COVERTS.contains(&source) {
                        remap_color(source, COVERTS, coverts)
                    } else if STEEL.contains(&source) {
                        remap_color(source, STEEL, metal)
                    } else {
                        remap_color(source, GOLD, trim)
                    };
                    assert_eq!(
                        actual, expected,
                        "independent feather, covert, metal and trim"
                    );
                }
            }
        });
    }
}
