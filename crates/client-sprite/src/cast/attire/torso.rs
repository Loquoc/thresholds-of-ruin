//! The underlying animated cloth torso is selected by real torso ownership.
//! A native decorative breastplate yields to either an actual shirt or
//! armor, without removing the separately owned native head and footwear.
use super::{
    dyed_ramp, finish_gear, gear_art, metal, paint_ramps, remap_color, slot_art::SlotPatch, stamp,
    ItemModel, Piece, Pose, Ramp, Tile, Wearing, GOLD, STEEL, TEAL,
};
use crate::cast::body_art::PoseArt;

#[derive(Clone, Copy)]
pub(super) enum TorsoBase {
    Native,
    Uniform,
    /// The native beard and lower robe are already authored independently.
    Robe,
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
    let art = if matches!(base, TorsoBase::Robe) {
        // Transparent authored layers follow each mage pose. The foreground
        // beard, hands, hat and skirt do not belong to this equipment slot.
        // Both native robe pigments share these exact fitted cells.
        static LEATHER: PoseArt =
            PoseArt::new(include_bytes!("../../../assets/robe-torso-leather.png"));
        static MAIL: PoseArt = PoseArt::new(include_bytes!("../../../assets/robe-torso-mail.png"));
        static PLATE: PoseArt =
            PoseArt::new(include_bytes!("../../../assets/robe-torso-plate.png"));
        static SHIRT: PoseArt =
            PoseArt::new(include_bytes!("../../../assets/robe-torso-shirt.png"));
        let source = match piece {
            Piece::Leather => &LEATHER,
            Piece::Mail => &MAIL,
            Piece::Plate => &PLATE,
            Piece::Shirt => &SHIRT,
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
