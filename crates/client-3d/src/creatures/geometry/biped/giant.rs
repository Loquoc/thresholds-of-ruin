//! The giant's pelt is open across the chest. Its heavy fringes travel
//! with the shoulders and shins, independently of the leather waist panels.
use super::*;
use bevy::prelude::Vec3 as V;

const FUR: V = V::new(0.98, 0.811, 0.557);
const RUSSET: V = V::new(0.63, 0.214, 0.111);
const SEAM: V = V::new(0.24, 0.113, 0.071);

fn lock(b: &mut Builder, start: V, mid: V, end: V, radius: f32, color: V) {
    b.tube(
        &[start, start.lerp(mid, 0.72), mid.lerp(end, 0.36), end],
        &[
            Vec2::splat(radius * 0.61),
            Vec2::splat(radius),
            Vec2::splat(radius * 0.68),
            Vec2::splat(0.002),
        ],
        7,
        &|_, _, t| color * (0.79 + 0.24 * t),
    );
}

fn pelt(p: &mut Parts, f: &Figure, metal: V) {
    let size = f.build;
    for side in [-1., 1.] {
        let shoulder = f.body.shoulder(side);
        // Layered tufts run from the clavicle out and over the scapula.
        for i in 0..17 {
            let a = i as f32 * 0.226 - 0.71;
            let dir = V::new(side * a.cos(), 0., -a.sin());
            let start = V::new(shoulder.x * 0.73, 0.535, -0.03);
            let reach = 0.176 * size * (1. + 0.13 * a.sin());
            for layer in 0..3 {
                let n = layer * 17 + i;
                let length = reach * (1.06 - 0.167 * layer as f32 + 0.14 * rand(61, n));
                let tip = start + dir * length
                    - V::Y * (0.085 + 0.124 * a.sin() + 0.064 * rand(87, n) - 0.054 * layer as f32);
                let crest = start + dir * length * 0.65 + V::Y * (0.023 + 0.011 * layer as f32);
                lock(
                    &mut p.matte,
                    start,
                    crest,
                    tip,
                    0.032,
                    FUR * (0.74 + 0.061 * layer as f32 + 0.15 * rand(541, n)),
                );
            }
        }
        let pin = V::new(shoulder.x * 0.731, 0.477, 0.111 * size);
        p.metal.torus(pin, V::Z, 0.046, 0.009, 16, 5, metal);
        p.gold
            .blob(pin, V::new(0.041, 0.041, 0.017), 4, 0., metal * 0.76);
        if let Some(bust) = f.body.bust {
            let shape = f.body_support();
            let (c, r) = bust.mass(side, 0.);
            let strap = [
                (pin.truncate(), 0.032),
                (Vec2::new(c.x + side * r.x * 0.69, c.y + 0.079), 0.027),
                (Vec2::new(c.x + side * r.x * 0.78, c.y), 0.021),
            ];
            fitted_ribbon(&mut p.matte, &shape, &strap, true, 0.007, SEAM);
            let back = [
                (pin.truncate(), 0.031),
                (Vec2::new(0., 0.29), 0.031),
                (Vec2::new(-side * 0.153, 0.19), 0.024),
            ];
            fitted_ribbon(&mut p.matte, &shape, &back, false, 0.006, SEAM);
            let spiral: Vec<_> = (0..=24)
                .map(|i| {
                    let t = i as f32 / 24.;
                    let a = t * TAU * 1.25;
                    (
                        c.truncate()
                            + Vec2::new(side * r.x * a.cos(), r.y * a.sin()) * (0.83 - 0.68 * t),
                        0.005,
                    )
                })
                .collect();
            fitted_ribbon(&mut p.gold, &shape, &spiral, true, 0.007, metal);
        }
    }
}

fn bindings(p: &mut Parts, b: f32, calf: bool, leather: V, metal: V) {
    let length = if calf { 0.341 } else { 0.309 };
    let top = if calf { 0.074 } else { 0.042 };
    let radius = if calf { 0.083 } else { 0.077 };
    let at = |t: f32| {
        V::new(
            0.,
            -top - t * length,
            if calf { -0.011 * (1. - t) } else { 0. },
        )
    };
    let width = |t: f32| b * radius * (1.04 - 0.325 * t);
    p.matte
        .prism(at(0.), at(1.), width(0.), width(1.), 14, leather, 0.);
    for i in 0..4 {
        let t = i as f32 * 0.296;
        let axis = V::new(if i % 2 == 0 { 0.22 } else { -0.22 }, 1., 0.).normalize();
        p.matte.prism(
            at(t) - axis * 0.018,
            at(t) + axis * 0.018,
            width(t) + 0.011,
            width(t) + 0.013,
            16,
            leather * 1.34,
            0.,
        );
        p.gold.torus(
            at(t) + axis * 0.017,
            axis,
            width(t) + 0.012,
            0.003,
            16,
            4,
            metal * 0.82,
        );
        for j in 0..8 {
            let a = j as f32 * TAU / 8.;
            let v = V::new(a.cos(), -a.cos() * axis.x / axis.y, a.sin());
            p.gold.blob(
                at(t) + v * (width(t) + 0.012),
                V::splat(0.006),
                2,
                0.,
                metal,
            );
        }
    }
    for i in 0..21 {
        let a = i as f32 * TAU / 21.;
        let d = V::new(a.cos(), 0., a.sin());
        let root = at(0.) + V::Y * 0.036 + d * width(0.) * 0.78;
        lock(
            &mut p.matte,
            root,
            root + d * 0.042,
            root + d * 0.049 + d.cross(V::Y) * 0.018 - V::Y * (0.058 + rand(34, i) * 0.053),
            0.031,
            FUR * (0.72 + rand(71, i) * 0.28),
        );
    }
}

fn apron(p: &mut Parts, radius: V, cloth: V, leather: V, metal: V) {
    let at = |u: f32, t: f32, side: f32| {
        let taper = 1. - t * (0.43 + 0.4 * t);
        V::new(
            0.142 * u * taper,
            0.034 - t * (0.473 - 0.112 * u.abs() - 0.031 * (u * 12.).sin().abs()),
            side * (radius.z + 0.041 + 0.104 * (t * 2.13).sin() + 0.013 * (u * 10.).cos() * t
                - 0.023 * u * u),
        )
    };
    for side in [-1., 1.] {
        for i in 0..32 {
            let u = i as f32 / 16. - 1.;
            for k in 0..8 {
                let t = k as f32 / 8.;
                let patch = [
                    at(u, t, side),
                    at(u + 0.0625, t, side),
                    at(u + 0.0625, t + 0.125, side),
                    at(u, t + 0.125, side),
                ];
                p.matte.quad_out(
                    patch,
                    V::ZERO,
                    cloth * (0.87 + 0.093 * (u * 10.).cos() + 0.08 * t),
                );
            }
        }
        for s in [-1., 1.] {
            let rune = [(0., 0.29), (0.52 * s, 0.45), (0., 0.69), (0., 0.25)];
            for pair in rune.windows(2) {
                let v = |(u, t)| at(u, t, side) + V::Z * side * 0.012;
                p.matte
                    .prism(v(pair[0]), v(pair[1]), 0.007, 0.005, 5, FUR, 0.);
            }
            let ring = V::new(0.148 * s, 0.022, side * (radius.z - 0.007));
            p.gold.torus(ring, V::Z, 0.024, 0.005, 12, 4, metal);
            for i in 0..2 {
                let root = ring + V::new(s * 0.031 * i as f32, -0.025, side * 0.022);
                lock(
                    &mut p.chitin,
                    root,
                    root + V::new(0., -0.045, side * 0.016),
                    root + V::new(-s * 0.024, -0.111 + i as f32 * 0.03, side * 0.018),
                    0.022,
                    FUR,
                );
            }
        }
    }
    let buckle = at(0., 0., 1.);
    p.matte
        .blob(buckle, V::new(0.061, 0.054, 0.012), 4, 0., leather);
    p.gold
        .torus(buckle + V::Z * 0.012, V::Z, 0.049, 0.011, 20, 5, metal);
}

pub(super) fn attach(kit: &mut Kit, f: &Figure, hips: Entity, torso: Entity) {
    let gear = &f.look.equipment;
    let dye = f.look.livery.unwrap_or_default();
    let metal = dye.trim.map_or(GILT, insignia::rgb);
    let hide = dye.leather.map_or(SEAM * 1.28, insignia::rgb);
    if gear.body.is_some() {
        return;
    }
    if gear.back.is_none() && gear.shirt.is_none() {
        kit.attach(torso, Transform::IDENTITY, "pelt", |p| pelt(p, f, metal));
    }
    kit.drape(
        hips,
        Transform::IDENTITY,
        Drape::Skirt(0.445),
        "hide-apron",
        |p| {
            apron(
                p,
                f.body.pelvis_radii(),
                dye.primary.map_or(RUSSET, insignia::rgb),
                hide,
                metal,
            )
        },
    );
    for (calf, j) in [
        (true, J::ShinR),
        (true, J::ShinL),
        (false, J::ForeL),
        (false, J::ForeR),
    ] {
        if (calf && gear.feet.is_some())
            || (!calf && (gear.hands.is_some() || gear.shirt.is_some()))
        {
            continue;
        }
        if let Some(parent) = kit.rig.joint(j) {
            kit.attach(
                parent,
                Transform::IDENTITY,
                if calf { "pelt-gaiter" } else { "pelt-bracer" },
                |p| bindings(p, f.build, calf, hide, metal),
            );
        }
    }
}

#[test]
fn dungeon_giant_native_cuts_match_the_body() {
    for woman in [true, false] {
        let l = Look::preview_adjusted(CreatureModel::Giant, 7, |v| v.woman = woman);
        let o = Outfit::worn(&l);
        assert_eq!(
            o.bodice.cover,
            if woman { Cover::Bikini } else { Cover::Bare }
        );
        assert_eq!(o.baldric.is_some(), !woman);
        let skirt = o.skirt.unwrap();
        assert!(skirt.cutaway && skirt.split > 0.);
        assert_eq!(o.pants(l.skin), l.skin);
    }
}
