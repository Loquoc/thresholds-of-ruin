//! Small, static tabletop silhouettes for loose clothing. Use the disclosed
//! cut, never the item's effects, and keep the same material roles as worn.
use super::*;
use tor_client_3d_model::WearableLook::{self, *};

pub(super) fn folded(look: WearableLook, dye: Finish) -> Parts {
    let mut p = Parts::default();
    match look {
        OldGloves | PaddedGloves | RidingGloves | FencingGloves => gloves(&mut p, look, dye),
        WalkingShoes | HardShoes | Jackboots | CombatBoots | JungleBoots | HikingBoots
        | MudBoots | BuckledBoots | RidingBoots | SnowBoots => shoes(&mut p, look, dye),
        LeatherHat | IronSkullCap | HardHat | Fedora | ConicalHat | DentedPot | CrystalHelmet
        | PlumedHelmet | EtchedHelmet | CrestedHelmet | VisoredHelmet => hat(&mut p, look, dye),
        TShirt | HawaiianShirt | MummyWrapping | FadedPall | CoarseMantelet | HoodedCloak
        | SlipperyCloak | LeatherCloak | Robe | Apron | TatteredCape | OperaCloak
        | OrnamentalCope | PieceOfCloth => fabric(&mut p, look, dye),
    }
    p
}

fn gloves(p: &mut Parts, look: WearableLook, dye: Finish) {
    let (length, color) = match look {
        PaddedGloves => (0.081, LINEN),
        FencingGloves => (0.134, CLOTH),
        RidingGloves => (0.108, LEATHER),
        _ => (0.055, LEATHER * 0.78),
    };
    let leather = crate::creatures::GloveAppearance::parse(look.name())
        .expect("glove recipe")
        .dyed_color_or(dye.0, color);
    for sign in [-1., 1.] {
        let center = Vec3::new(sign * 0.103, 0.033, 0.);
        let palm = &mut p.satin;
        palm.blob(center, Vec3::new(0.073, 0.032, 0.091), 0, 0., leather);
        for (i, length) in [0.083, 0.107, 0.098, 0.072].into_iter().enumerate() {
            let at = center + Vec3::new((i as f32 - 1.5) * 0.032, -0.01, 0.044);
            palm.prism(at, at + Vec3::Z * length, 0.017, 0.013, 6, leather, 0.);
        }
        palm.prism(
            center,
            center + Vec3::new(-sign * 0.088, -0.012, 0.068),
            0.03,
            0.018,
            6,
            leather,
            0.,
        );
        let wrist = center - Vec3::Z * 0.056;
        let end = wrist - Vec3::Z * length;
        palm.cuboid(
            wrist.lerp(end, 0.5),
            Vec3::new(0.069, 0.026, length * 0.5),
            Quat::IDENTITY,
            leather,
        );
        palm.cuboid(
            end,
            Vec3::new(0.072, 0.029, 0.012),
            Quat::IDENTITY,
            dye.trim(TWINE),
        );
    }
}

fn shoes(p: &mut Parts, look: WearableLook, dye: Finish) {
    let height = match look {
        WalkingShoes | HardShoes => 0.111,
        HikingBoots | BuckledBoots => 0.164,
        CombatBoots | JungleBoots | SnowBoots => 0.203,
        _ => 0.247,
    };
    let hide = match look {
        MudBoots => WOOD_DARK,
        JungleBoots => Vec3::new(0.26, 0.27, 0.14),
        Jackboots | CombatBoots => LEATHER * 0.52,
        _ => LEATHER,
    };
    let binding = if look == SnowBoots {
        CLOTH
    } else {
        LEATHER * 1.22
    };
    let (leather, edge) = crate::creatures::FootwearAppearance::parse(look.name())
        .expect("footwear recipe")
        .colors_or(dye.0, (hide, binding));
    for sign in [-1., 1.] {
        let center = Vec3::X * (sign * 0.096);
        let toe = center + Vec3::new(sign * 0.02, 0.065, 0.132);
        let heel = center + Vec3::new(0., 0.067, -0.116);
        p.satin.prism(heel, toe, 0.063, 0.061, 8, leather, 0.);
        p.satin
            .blob(toe, Vec3::new(0.070, 0.059, 0.071), 0, 0., leather);
        p.satin.cuboid(
            center + Vec3::new(0.012 * sign, 0.015, 0.015),
            Vec3::new(0.064, 0.015, 0.159),
            Quat::from_rotation_y(sign * 0.08),
            leather * 0.51,
        );
        let ankle = heel + Vec3::Z * 0.046;
        let cuff = ankle.with_y(height);
        p.satin.prism(ankle, cuff, 0.065, 0.074, 9, leather, 0.);
        p.satin.prism(
            cuff,
            cuff + Vec3::Y * 0.014,
            0.074,
            0.074,
            9,
            leather * 0.34,
            0.,
        );
        p.satin.torus(cuff, Vec3::Y, 0.069, 0.014, 9, 4, edge);
        if matches!(look, BuckledBoots | RidingBoots | CombatBoots) {
            p.metal.cuboid(
                ankle + Vec3::new(0., 0.061, 0.066),
                Vec3::new(0.029, 0.018, 0.008),
                Quat::IDENTITY,
                dye.trim(BRONZE),
            );
        }
        if look == HardShoes {
            p.metal
                .torus(toe, Vec3::Z, 0.060, 0.004, 8, 4, dye.metal(IRON));
        }
    }
}

fn hat(p: &mut Parts, look: WearableLook, dye: Finish) {
    let (body, base, brim, height, top) = match look {
        ConicalHat => (
            &mut p.matte,
            dye.primary(Vec3::new(0.32, 0.23, 0.4)),
            0.211,
            0.291,
            0.009,
        ),
        Fedora => (&mut p.matte, dye.primary(LINEN), 0.224, 0.144, 0.113),
        LeatherHat => (&mut p.satin, dye.leather(LEATHER), 0.196, 0.155, 0.092),
        CrystalHelmet => (
            &mut p.satin,
            Vec3::new(0.59, 0.79, 0.86),
            0.148,
            0.192,
            0.049,
        ),
        DentedPot | HardHat => (&mut p.metal, dye.metal(IRON), 0.173, 0.142, 0.098),
        _ => (&mut p.metal, dye.metal(STEEL), 0.145, 0.173, 0.061),
    };
    let y = |h| Vec3::Y * h;
    body.prism(Vec3::ZERO, y(0.018), brim, brim * 0.96, 12, base, 0.);
    body.prism(y(0.018), y(height), 0.137, top, 12, base, 0.);
    body.prism(
        y(0.022),
        y(0.05),
        0.142,
        0.135,
        12,
        dye.primary(WOOD_DARK),
        0.,
    );
    body.torus(y(0.049), Vec3::Y, 0.134, 0.006, 12, 4, dye.trim(BRONZE));
    match look {
        PlumedHelmet | CrestedHelmet => {
            let color = if look == PlumedHelmet {
                dye.primary(Vec3::new(0.67, 0.12, 0.09))
            } else {
                dye.primary(BRONZE)
            };
            body.blob(
                y(height + 0.027),
                Vec3::new(0.027, 0.069, 0.127),
                0,
                0.,
                color,
            );
        }
        VisoredHelmet => {
            for side in [-1., 1.] {
                body.cuboid(
                    Vec3::new(side * 0.054, 0.072, 0.111),
                    Vec3::new(0.045, 0.011, 0.012),
                    Quat::from_rotation_y(side * 0.39),
                    WOOD_DARK * 0.33,
                );
            }
        }
        EtchedHelmet => body.torus(y(0.094), Vec3::Y, 0.101, 0.005, 12, 4, dye.trim(GOLD)),
        _ => {}
    }
}

fn fabric(p: &mut Parts, look: WearableLook, dye: Finish) {
    let (cloth, length, base) = match look {
        TShirt => (&mut p.matte, 0.183, CLOTH),
        HawaiianShirt => (&mut p.matte, 0.183, Vec3::new(0.22, 0.48, 0.53)),
        LeatherCloak => (&mut p.satin, 0.233, dye.leather(LEATHER)),
        OperaCloak => (&mut p.satin, 0.236, Vec3::new(0.37, 0.09, 0.16)),
        SlipperyCloak => (&mut p.satin, 0.225, Vec3::new(0.18, 0.36, 0.29)),
        OrnamentalCope => (&mut p.satin, 0.205, Vec3::new(0.37, 0.18, 0.47)),
        Robe => (&mut p.matte, 0.25, Vec3::new(0.21, 0.27, 0.49)),
        HoodedCloak => (&mut p.matte, 0.221, Vec3::new(0.16, 0.27, 0.2)),
        FadedPall => (&mut p.matte, 0.209, STONE),
        TatteredCape => (&mut p.matte, 0.211, WOOD_DARK),
        Apron => (&mut p.matte, 0.23, CLOTH),
        CoarseMantelet => (&mut p.matte, 0.187, TWINE),
        _ => (&mut p.matte, 0.176, LINEN),
    };
    let field = if look == LeatherCloak {
        base
    } else {
        dye.primary(base)
    };
    let border = dye.secondary(if look == LeatherCloak {
        dye.primary(TWINE)
    } else {
        LINEN
    });
    let panel = |cloth: &mut Builder, x, y, z, w, h, d, color| {
        cloth.cuboid(
            Vec3::new(x, y, z),
            Vec3::new(w, h, d),
            Quat::IDENTITY,
            color,
        )
    };
    panel(cloth, 0., 0.025, 0., 0.165, 0.025, length, border);
    panel(
        cloth,
        0.,
        0.069,
        -0.009,
        0.165,
        0.022,
        length - 0.015,
        field,
    );
    panel(
        cloth,
        0.,
        0.092,
        length - 0.047,
        0.165,
        0.003,
        0.009,
        dye.trim(TWINE),
    );
    match look {
        HoodedCloak => cloth.blob(
            Vec3::new(0., 0.096, -0.155),
            Vec3::new(0.12, 0.061, 0.087),
            0,
            0.,
            field,
        ),
        Robe | Apron => {
            panel(
                cloth,
                0.,
                0.095,
                0.077,
                0.166,
                0.005,
                0.021,
                dye.leather(LEATHER),
            );
            panel(
                cloth,
                0.087,
                0.102,
                0.077,
                0.022,
                0.004,
                0.024,
                dye.trim(BRONZE),
            );
        }
        TShirt | HawaiianShirt | OperaCloak | OrnamentalCope => {
            cloth.torus(
                Vec3::new(0., 0.093, -0.117),
                Vec3::Y,
                0.057,
                0.01,
                10,
                4,
                border,
            );
            for side in [-1., 1.] {
                panel(
                    cloth,
                    side * 0.185,
                    0.061,
                    -0.093,
                    0.038,
                    0.025,
                    0.071,
                    field,
                );
                if look == HawaiianShirt {
                    for z in [-0.11, 0., 0.081] {
                        cloth.torus(
                            Vec3::new(side * 0.116, 0.093, z),
                            Vec3::Y,
                            0.021,
                            0.009,
                            6,
                            3,
                            border,
                        );
                    }
                }
            }
        }
        MummyWrapping => {
            for i in -2..=2 {
                panel(
                    cloth,
                    0.,
                    0.093,
                    i as f32 * 0.05,
                    0.164,
                    0.004,
                    0.003,
                    border,
                );
            }
        }
        TatteredCape => {
            for i in -3..=3 {
                panel(
                    cloth,
                    i as f32 * 0.046,
                    0.062,
                    length - 0.022,
                    0.018,
                    0.019,
                    0.041,
                    field,
                );
            }
        }
        _ => {}
    }
    dye.badge(cloth, Vec3::new(0., 0.099, 0.), 0.058, field);
}
