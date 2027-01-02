//! Authored footwear forms remain in the foot slot, following the same
//! pose and facing selection as other worn gear. Material finishes are
//! independent of the disclosed form and of the wearer's clothing.
use super::{
    FootwearFit, HIDE, Piece, Pose, Ramp, STEEL, Tile, finish_gear, paint_dyes, remap_color,
    slot_art::SlotPatch, stamp,
};
use crate::cast::body_art::PoseArt;
use tor_client_3d_model::WearableLook;
use tor_protocol::livery::Livery;

const RIDING_LEATHER: Ramp = [0x20232d, 0x343947, 0x4d5560, 0x6a737a, 0x859092];
const RIDING_CUFF: Ramp = [0x463324, 0x62452c, 0x8c6943, 0xb38a54, 0xd7b074];

struct Form {
    art: &'static SlotPatch,
    leather: Ramp,
    cuff: Option<Ramp>,
}

fn form(look: Option<WearableLook>) -> Option<Form> {
    static WALKING: SlotPatch =
        SlotPatch::directional(include_bytes!("../../../assets/footwear-walking-shoes.png"));
    static RIDING: SlotPatch =
        SlotPatch::directional(include_bytes!("../../../assets/footwear-riding-boots.png"));
    match look? {
        WearableLook::WalkingShoes => Some(Form {
            art: &WALKING,
            leather: HIDE,
            cuff: None,
        }),
        WearableLook::RidingBoots => Some(Form {
            art: &RIDING,
            leather: RIDING_LEATHER,
            cuff: Some(RIDING_CUFF),
        }),
        _ => None,
    }
}

pub(super) fn apply(
    target: &mut Tile,
    fit: FootwearFit,
    frame: Pose,
    look: Option<WearableLook>,
    finish: Option<Livery>,
) {
    let named = form(look);
    let mut art = match fit {
        FootwearFit::Ordinary => {
            if let Some(form) = &named {
                let mut tile = Tile::default();
                form.art.apply(&mut tile, frame);
                tile
            } else {
                frame.gear(Piece::Boots as usize, false)
            }
        }
        FootwearFit::Robe => {
            // The native skirt covers the shafts and sometimes the whole
            // foot. Only the authored visible toe can show a named material;
            // a covered cuff never appears through the hem.
            static COVERED: PoseArt =
                PoseArt::new(include_bytes!("../../../assets/robe-footwear.png"));
            let (cycle, phase) = frame.cycle_phase();
            let mut tile = COVERED.frame(cycle, phase);
            if let Some(form) = &named {
                for pixel in &mut tile.0 {
                    *pixel = remap_color(*pixel, STEEL, form.leather);
                }
            }
            tile
        }
    };
    if let Some(form) = named {
        if let Some(finish) = finish {
            // Match the native footwear material ownership: the leather
            // accepts its own color first; a riding cuff has separate trim.
            paint_dyes(
                &mut art,
                [
                    (form.leather, finish.leather.or(finish.primary)),
                    form.cuff.map_or(([0; 5], None), |cuff| {
                        (cuff, finish.primary.or(finish.trim))
                    }),
                ],
            );
        }
    } else {
        finish_gear(&mut art, Piece::Boots, finish);
    }
    stamp(target, &art);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_protocol::livery::{Metal, Rgb};

    fn cutout(fit: FootwearFit, look: Option<WearableLook>, finish: Option<Livery>) -> Tile {
        let mut art = Tile::default();
        apply(&mut art, fit, Pose::Idle(0), look, finish);
        art
    }

    #[test]
    fn leather_and_riding_cuff_have_separate_finish_owners() {
        use WearableLook::*;
        let natural = Livery::default();
        let metal = Livery {
            metal: Some(Metal::Bronze),
            ..natural
        };
        let leather = Livery {
            leather: Some(Rgb([60, 90, 110])),
            ..metal
        };
        let trim = Livery {
            trim: Some(Rgb([190, 50, 70])),
            ..leather
        };
        let primary = Livery {
            primary: Some(Rgb([24, 180, 52])),
            ..trim
        };
        for fit in [FootwearFit::Ordinary, FootwearFit::Robe] {
            for look in [WalkingShoes, RidingBoots] {
                let art = |f| cutout(fit, Some(look), Some(f));
                assert_eq!(art(natural), art(metal), "leather is not metal");
                assert_ne!(art(natural), art(leather));
                let a = art(leather);
                let b = art(trim);
                if look == RidingBoots && matches!(fit, FootwearFit::Ordinary) {
                    assert_ne!(a, b);
                    assert_ne!(b, art(primary));
                    let source = art(natural);
                    for ((base, before), after) in source.0.iter().zip(a.0.iter()).zip(b.0.iter()) {
                        assert_eq!(*before != *after, RIDING_CUFF.contains(base));
                    }
                } else {
                    assert_eq!(a, b, "hidden or absent cuff cannot acquire trim");
                    assert_eq!(b, art(primary), "explicit leather owns its material");
                }
            }
            assert_eq!(
                cutout(fit, None, Some(metal)),
                cutout(fit, Some(HardShoes), Some(metal)),
                "an unauthored form keeps the generic fit"
            );
        }
        assert_eq!(
            cutout(FootwearFit::Robe, Some(WalkingShoes), Some(leather)),
            cutout(FootwearFit::Robe, Some(RidingBoots), Some(leather)),
            "covered shafts cannot appear through the robe"
        );
    }
}
