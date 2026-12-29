//! Bowed leaves and blossoms shared by fitted ornaments and garments.
use super::*;
use bevy::prelude::Vec3 as V;

pub(super) const IVORY: V = V::new(1., 0.873, 0.634);

/// Vein and hem follow the same bowed blade, even at the curling tip.
pub(super) fn blade(p: &mut Parts, root: V, delta: V, across: V, width: f32, color: V, trim: V) {
    let normal = delta.cross(across).normalize_or(V::Z);
    let at = |i: usize, u: f32| {
        let t = i as f32 / 10.;
        let fullness = (PI * t).sin().max(0.).powf(0.7);
        root + delta * t
            + across * width * (u * (0.014 + fullness) + 0.25 * t * t)
            + normal * width * ((0.62 - 0.23 * u.abs()) * fullness - 0.23 * t * t)
    };
    for i in 0..10 {
        let mid = at(i, 0.);
        let next = at(i + 1, 0.);
        for s in [-1., 1.] {
            let q = [mid, at(i, s), at(i + 1, s), next];
            let tint = color * (0.88 + 0.094 * s + 0.016 * i as f32);
            p.satin.quad_out(q, mid - normal, tint);
            p.satin.quad_out(q, mid + normal, tint * 0.83);
        }
        p.gold.prism(mid, next, 0.0031, 0.0026, 4, trim * 0.83, 0.);
    }
}
pub(super) fn blossom(p: &mut Parts, at: V, r: f32, trim: V) {
    blossom_on_plane(p, at, r, trim, V::X, V::Z);
}

/// A five-petal flower in an orthonormal tangent frame.
pub(super) fn blossom_on_plane(p: &mut Parts, at: V, r: f32, trim: V, across: V, normal: V) {
    let up = normal.cross(across);
    for i in 0..5 {
        let a = TAU * i as f32 / 5.;
        let d = across * a.sin() + up * a.cos();
        blade(
            p,
            at,
            d * r + normal * r * 0.31,
            d.cross(normal),
            r * 0.345,
            IVORY,
            IVORY,
        );
    }
    p.gold
        .blob(at + normal * r * 0.28, V::splat(r * 0.32), 4, 0., trim);
}
