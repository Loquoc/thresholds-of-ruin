//! The underlying animated cloth torso is selected by real torso ownership.
//! A native decorative breastplate yields to either an actual shirt or
//! armor, without removing the separately owned native head and footwear.
use super::{
    GOLD, ItemModel, Piece, Pose, Ramp, STEEL, TEAL, Tile, Wearing, dyed_ramp, finish_gear,
    gear_art, metal, paint_ramps, remap_color, slot_art::SlotPatch, stamp,
};
use crate::cast::body_art::PoseArt;

#[derive(Clone, Copy)]
pub(super) enum TorsoBase {
    Native,
    Uniform,
    /// The native beard and lower robe are already authored independently.
    Robe,
    /// Both native silhouettes share the articulated vest seat.
    Hobgoblin,
    /// Disclosed and legacy Orc body art share the compact garment seat.
    Orc,
    /// Broader Troll native body art uses a wider tapered garment fit.
    Troll,
}

pub(super) fn replace_base(
    base: TorsoBase,
    tile: &mut Tile,
    worn: &Wearing,
    frame: Pose,
    native_cloth: Ramp,
) -> bool {
    if !matches!(base, TorsoBase::Uniform) || (worn.body.is_none() && worn.shirt_look.is_none()) {
        return false;
    }
    static CLOTH: PoseArt = PoseArt::new(include_bytes!("../../../assets/uniform-torso-base.png"));
    static NATIVE_HEAD: SlotPatch = SlotPatch::new(include_bytes!(
        "../../../assets/uniform-torso-native-head.png"
    ));
    let (cycle, phase) = frame.cycle_phase();
    *tile = CLOTH.frame(cycle, phase);

    let guard = worn.guard_livery.unwrap_or_default();
    let native = guard.primary.map_or(native_cloth, dyed_ramp);
    let fabric = if worn.shirt_look.is_some() {
        worn.finishes
            .shirt
            .and_then(|finish| finish.primary)
            .map_or(TEAL, dyed_ramp)
    } else {
        native
    };
    // The authored steel here belongs to the native footwear; skin and
    // trousers have independent colors and cannot acquire this metal.
    paint_ramps(
        tile,
        [
            (TEAL, Some(fabric)),
            (STEEL, guard.metal.map(metal).map(dyed_ramp)),
        ],
    );
    if worn.head.is_none() {
        let trim = guard.trim.map_or(GOLD, dyed_ramp);
        let steel = guard.metal.map(metal).map_or(STEEL, dyed_ramp);
        NATIVE_HEAD.apply_mapped(tile, frame, |color| {
            if TEAL.contains(&color) {
                remap_color(color, TEAL, native)
            } else if STEEL.contains(&color) {
                remap_color(color, STEEL, steel)
            } else {
                remap_color(color, GOLD, trim)
            }
        });
    }
    true
}

/// A real torso slot chooses the outer garment; the shirt is visible only
/// when armor is absent. All supported body fits use this same ownership.
pub(super) fn apply_layer(base: TorsoBase, target: &mut Tile, worn: &Wearing, frame: Pose) {
    let (piece, finish) = if let Some(body) = worn.body {
        let piece = match body {
            ItemModel::LeatherArmor | ItemModel::StuddedLeather => Piece::Leather,
            ItemModel::PlateMail | ItemModel::BandedMail | ItemModel::SplintMail => Piece::Plate,
            _ => Piece::Mail,
        };
        (piece, worn.finishes.body)
    } else if worn.shirt_look.is_some() {
        (Piece::Shirt, worn.finishes.shirt)
    } else {
        return;
    };
    let art = if let Some(fitted) = fitted_art(base) {
        let source = match piece {
            Piece::Leather => fitted.leather,
            Piece::Mail => fitted.mail,
            Piece::Plate => fitted.plate,
            Piece::Shirt => fitted.shirt,
            _ => unreachable!("torso slot selects only torso art"),
        };
        let (cycle, phase) = frame.cycle_phase();
        let mut art = source.frame(cycle, phase);
        finish_gear(&mut art, piece, finish);
        art
    } else {
        gear_art(piece, frame, finish, false)
    };
    stamp(target, &art);
}

/// Authored per-pose overlays retain native foreground anatomy and other
/// clothing slots. Fitted bodies share the same form/finish selection.
struct FittedTorso {
    leather: &'static PoseArt,
    mail: &'static PoseArt,
    plate: &'static PoseArt,
    shirt: &'static PoseArt,
}

fn fitted_art(base: TorsoBase) -> Option<FittedTorso> {
    static ROBE_LEATHER: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/robe-torso-leather.png"));
    static ROBE_MAIL: PoseArt = PoseArt::new(include_bytes!("../../../assets/robe-torso-mail.png"));
    static ROBE_PLATE: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/robe-torso-plate.png"));
    static ROBE_SHIRT: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/robe-torso-shirt.png"));
    static HOBGOBLIN_LEATHER: PoseArt = PoseArt::new(include_bytes!(
        "../../../assets/hobgoblin-torso-leather.png"
    ));
    static HOBGOBLIN_MAIL: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/hobgoblin-torso-mail.png"));
    static HOBGOBLIN_PLATE: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/hobgoblin-torso-plate.png"));
    static HOBGOBLIN_SHIRT: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/hobgoblin-torso-shirt.png"));
    static ORC_LEATHER: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/orc-torso-leather.png"));
    static ORC_MAIL: PoseArt = PoseArt::new(include_bytes!("../../../assets/orc-torso-mail.png"));
    static ORC_PLATE: PoseArt = PoseArt::new(include_bytes!("../../../assets/orc-torso-plate.png"));
    static ORC_SHIRT: PoseArt = PoseArt::new(include_bytes!("../../../assets/orc-torso-shirt.png"));
    static TROLL_LEATHER: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/troll-torso-leather.png"));
    static TROLL_MAIL: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/troll-torso-mail.png"));
    static TROLL_PLATE: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/troll-torso-plate.png"));
    static TROLL_SHIRT: PoseArt =
        PoseArt::new(include_bytes!("../../../assets/troll-torso-shirt.png"));
    Some(match base {
        TorsoBase::Robe => FittedTorso {
            leather: &ROBE_LEATHER,
            mail: &ROBE_MAIL,
            plate: &ROBE_PLATE,
            shirt: &ROBE_SHIRT,
        },
        TorsoBase::Hobgoblin => FittedTorso {
            leather: &HOBGOBLIN_LEATHER,
            mail: &HOBGOBLIN_MAIL,
            plate: &HOBGOBLIN_PLATE,
            shirt: &HOBGOBLIN_SHIRT,
        },
        TorsoBase::Orc => FittedTorso {
            leather: &ORC_LEATHER,
            mail: &ORC_MAIL,
            plate: &ORC_PLATE,
            shirt: &ORC_SHIRT,
        },
        TorsoBase::Troll => FittedTorso {
            leather: &TROLL_LEATHER,
            mail: &TROLL_MAIL,
            plate: &TROLL_PLATE,
            shirt: &TROLL_SHIRT,
        },
        _ => return None,
    })
}
