//! Fitted anatomy and crossed leather for the two exposed warrior torsos.
use super::*;
use crate::sdf::{Sculpt, Shape::Ellipsoid};

pub(super) fn sculpt(skin: &mut Sculpt, f: &Figure) {
    if f.fem
        || f.look.wardrobe != Wardrobe::Native
        || f.look.equipment.shirt.is_some()
        || f.look.equipment.body.is_some()
    {
        return;
    }
    let depth = match f.look.model {
        CreatureModel::DarkAngel => 0.017,
        CreatureModel::HornedReaper => 0.027,
        _ => return,
    };
    let b = f.build;
    let w = b * f.body.shoulders;
    // Shape a continuous tapered chest, with a shallow central groove.
    // Sample the rib surface before adding the abdominal relief.
    let core = skin.clone();
    for side in [-1., 1.] {
        skin.add(
            Ellipsoid(
                Vec3::new(side * 0.082 * w, 0.365, 0.061 * b),
                Vec3::new(0.084 * w, 0.082, 0.046 * b + depth),
            ),
            0.023,
        );
        for i in 0..3 {
            let t = i as f32;
            let x = side * (0.036 + 0.004 * t) * b;
            let y = 0.112 + 0.065 * t;
            if let Some(v) = torso_surface_hit(&core, x, y, true) {
                skin.add(
                    Ellipsoid(
                        v - Vec3::Z * 0.026,
                        Vec3::new((0.034 + 0.004 * t) * b, 0.037, 0.024 + depth * 0.65),
                    ),
                    0.017,
                );
            }
        }
        skin.add(
            Ellipsoid(
                Vec3::new(side * 0.127 * w, 0.302, -0.04 * b),
                Vec3::new(0.067 * w, 0.128, 0.067 * b),
            ),
            0.029,
        );
    }
}

pub(super) fn cross_belts(
    p: &mut Parts,
    body: HumanoidBody,
    skin: &Sculpt,
    hide: Vec3,
    metal: Vec3,
) {
    let w = body.shoulders * body.build;
    // The diagonals end at a continuous belt around the lower ribs.
    // Solve its radius against the sculpt on both sides of the silhouette.
    let band = |i: usize, k: f32| {
        let a = std::f32::consts::TAU * i as f32 / 48.;
        let dir = Vec3::new(a.sin(), 0., a.cos());
        let y = 0.191 + 0.055 * a.sin().powi(2) + 0.018 * k;
        let mut at = Vec3::Y * y + dir * (0.185 * w);
        for _ in 0..8 {
            at += dir * (0.009 - skin.distance(at));
        }
        at
    };
    for i in 0..48 {
        p.matte.quad_out(
            [band(i, -1.), band(i + 1, -1.), band(i + 1, 1.), band(i, 1.)],
            Vec3::Y * 0.2,
            hide,
        );
        for k in [-1., 1.] {
            p.satin
                .prism(band(i, k), band(i + 1, k), 0.003, 0.003, 5, hide * 1.75, 0.);
        }
    }
    for front in [true, false] {
        for side in [-1., 1.] {
            let path: Vec<_> = (0..=24)
                .map(|i| {
                    let t = i as f32 / 24.;
                    (
                        Vec2::new(side * w * (0.156 - 0.263 * t), 0.504 - 0.276 * t),
                        0.022,
                    )
                })
                .collect();
            let height = if side > 0. { 0.025 } else { 0.016 };
            fitted_ribbon(&mut p.matte, skin, &path, front, height, hide);
            for edge in [-1., 1.] {
                let seam: Vec<_> = path
                    .iter()
                    .map(|(v, _)| (*v + Vec2::new(0.012, -side * 0.014) * edge, 0.0026))
                    .collect();
                fitted_ribbon(&mut p.satin, skin, &seam, front, height + 0.004, hide * 1.7);
            }
        }
        if let Some(hit) = torso_surface_hit(skin, 0., 0.363, front) {
            let normal = if front { Vec3::Z } else { Vec3::NEG_Z };
            let center = hit + normal * 0.034;
            p.gold.torus(center, normal, 0.037, 0.007, 4, 6, metal);
            p.matte
                .blob(center, Vec3::new(0.023, 0.023, 0.008), 4, 0., hide);
        }
    }
}

#[test]
fn dungeon_warrior_support_and_native_colors() {
    for model in [CreatureModel::DarkAngel, CreatureModel::HornedReaper] {
        let look = Look::preview_adjusted(model, 7, |v| v.woman = false);
        let body = HumanoidBody::resolve(&look);
        let f = Figure::resolve(body, &look);
        assert!(f.look.livery.is_none());
        let skin = f.body_support();
        let base = torso_shape(body, None, f.trim_neck);
        let x = 0.082 * body.build * body.shoulders;
        let at = |s: &Sculpt| torso_surface_hit(s, x, 0.365, true).unwrap().z;
        assert!(at(&skin) > at(&base) + 0.009);
        if model == CreatureModel::DarkAngel {
            assert!(loose_strands(&look).len() > 3);
            let mut p = Parts::default();
            cross_belts(&mut p, body, &skin, LEATHER, GILT);
            for side in [-1., 1.] {
                assert!(p
                    .matte
                    .surface_triangles()
                    .flatten()
                    .any(|v| v.x * side > 0.14 && v.z.abs() < 0.02 && (0.21..0.28).contains(&v.y)));
                assert!(p
                    .matte
                    .surface_triangles()
                    .flatten()
                    .any(|v| v.y > 0.427 && side * v.x > 0.058 && v.z > 0.));
            }
        }
    }
}
