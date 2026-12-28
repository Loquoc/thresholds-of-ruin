//! Adapt shared equipment geometry in the joint frame. The forward pitch of
//! the ribcage and the raised heel are properties of the wearer, not the item.
use super::*;

fn fit(p: &mut Parts, map: impl Fn(V) -> V + Copy) {
    for surface in [
        &mut p.matte,
        &mut p.satin,
        &mut p.metal,
        &mut p.skin,
        &mut p.wood,
        &mut p.chitin,
        &mut p.steel,
        &mut p.gold,
        &mut p.stone,
        &mut p.glass,
        &mut p.glow,
        &mut p.ghost,
        &mut p.sheer,
    ] {
        let source = std::mem::take(surface);
        surface.absorb_fitted(source, map);
    }
}

pub(super) fn crown(p: &mut Parts, f: &Figure) {
    let e = &f.look.equipment;
    if let Some(kind) = e.headwear() {
        equipment_headwear::emit_dyed(p, kind, e.finishes.head);
        // Leave the snout and forward-facing eye exposed below the brim.
        fit(p, |v| V::new(v.x * 1.13, v.y - 0.122, v.z * 1.09 - 0.046));
    } else if let Headwear::Hood { color, .. } = f.outfit.head {
        tube(
            &mut p.matte,
            &[
                V::new(0., -0.023, -0.179),
                V::ZERO,
                V::new(0., 0.016, 0.047),
            ],
            &[(0.146, 0.133), (0.155, 0.14), (0.152, 0.127)],
            color,
        );
    }
}

pub(super) fn coat(p: &mut Parts, f: &Figure, mass: f32) -> bool {
    let e = &f.look.equipment;
    let dressed = f.look.wardrobe != Wardrobe::Native
        || e.shirt.is_some()
        || e.body.is_some()
        || (e.back.is_some() && f.outfit.cloak.is_none());
    if dressed {
        torso_parts(p, f);
        let pitch = Quat::from_rotation_x(0.62);
        fit(p, |v| {
            pitch * V::new(v.x * mass, v.y * 0.82, v.z * 1.17) + V::new(0., -0.022, 0.012)
        });
    }
    if let Some(cloak) = f.outfit.cloak {
        let recipe = e.outerwear().map(|kind| kind.recipe_dyed(e.finishes.back));
        let cloth = recipe.map_or(cloak.exterior, |r| r.cloth);
        let trim = recipe.map_or(GILT, |r| r.trim);
        // Split around the tail root and ride along the back of the haunch.
        let at = |i: usize, j: usize| {
            let u = i as f32 / 10. - 1.;
            let t = j as f32 / 12.;
            let top = V::new(0.169 * u, 0.418 - 0.065 * u * u, 0.148 + 0.053 * u * u);
            let end = V::new(
                0.248 * u,
                0.142 - 0.331 * u.abs(),
                -0.331 + 0.11 * (1. - u.abs()).powi(3),
            );
            top.lerp(end, t)
                + V::new(0.073 * u, 0.07, -0.084) * (t * PI).sin()
                + V::Z * 0.012 * (u * 17.).sin()
        };
        for i in 0..20 {
            for k in 0..12 {
                p.matte.quad_out(
                    [at(i, k), at(i + 1, k), at(i + 1, k + 1), at(i, k + 1)],
                    V::ZERO,
                    if k == 11 || i == 0 || i == 19 {
                        trim
                    } else {
                        cloth
                    },
                );
            }
        }
    }
    dressed
}

pub(super) fn boot(p: &mut Parts, f: &Figure, side: f32) {
    let e = &f.look.equipment;
    let last = BootLast {
        build: 1.59,
        heeled: e.footwear().is_some_and(|kind| kind.heeled()),
    };
    if let Some(kind) = e.footwear() {
        let (color, trim) = kind.colors(e.finishes.feet);
        equipment_footwear::emit_foot(p, kind, last, color, trim);
    } else {
        boot_parts::emit(p, last, f.boot);
    }
    // A long metatarsus occupies the gap from the hock to the shoe opening.
    let instep = V::new(side * 0.026, -0.287 - BootLast::FLOOR, 0.117);
    fit(p, |v| v + instep);
    tube(
        &mut p.satin,
        &[V::Y * 0.014, instep * 0.52, instep],
        &[(0.075, 0.076), (0.068, 0.073), (0.079, 0.081)],
        f.boot,
    );
    p.matte.torus(
        V::ZERO,
        instep.normalize(),
        0.074,
        0.01,
        14,
        5,
        f.boot * 1.34,
    );
}
