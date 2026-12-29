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
                let tip = start + dir * length + dir.cross(V::Y) * (rand(55, n) - 0.5) * 0.034
                    - V::Y * (0.085 + 0.124 * a.sin() + 0.064 * rand(87, n) - 0.054 * layer as f32);
                let crest = start + dir * length * 0.65 + V::Y * (0.023 + 0.011 * layer as f32);
                lock(
                    &mut p.matte,
                    start,
                    crest,
                    tip,
                    0.027 + 0.009 * rand(145, n),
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
            // A broad hide binding under each cup slopes down into a single
            // brass clasp. Keep the scrollwork above both leather layers.
            let y = bust.fold - 0.014;
            let band = [
                (Vec2::new(0., y), 0.016),
                (Vec2::new(c.x * 0.67, y + 0.014), 0.022),
                (Vec2::new(c.x + side * r.x * 0.45, c.y - r.y * 0.82), 0.024),
                (Vec2::new(c.x + side * r.x * 0.83, c.y - r.y * 0.16), 0.018),
            ];
            fitted_ribbon(&mut p.matte, &shape, &band, true, 0.009, SEAM);
            let welt = band.map(|(at, w)| (at - Vec2::Y * (0.65 * w), 0.004));
            fitted_ribbon(&mut p.gold, &shape, &welt, true, 0.018, metal);
            if side > 0. {
                if let Some(at) = torso_surface_hit(&shape, 0., y, true) {
                    let boss = at + V::Z * 0.021;
                    p.gold.torus(boss, V::Z, 0.026, 0.007, 18, 6, metal);
                    p.matte
                        .blob(boss, V::new(0.021, 0.021, 0.013), 4, 0., RUSSET);
                }
            }
            let spiral: Vec<_> = (0..=32)
                .filter_map(|i| {
                    let t = i as f32 / 32.;
                    let a = t * TAU * 1.16;
                    let at = c.truncate()
                        + Vec2::new(side * r.x * a.cos(), r.y * a.sin()) * (0.85 - 0.67 * t);
                    torso_surface_hit(&shape, at.x, at.y, true).map(|hit| hit + V::Z * 0.010)
                })
                .collect();
            if spiral.len() == 33 {
                p.gold
                    .tube(&spiral, &[Vec2::splat(0.006); 33], 6, &|_, _, _| metal);
            }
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
            // Fit the fasteners and tassel path to the hide already emitted
            // in this drape frame. They should move with the panel, not hover
            // at a fixed depth inherited from the bare pelvis.
            let outward = V::Z * side;
            let on_hide = |u, t, relief| {
                let at = at(s * u, t, side);
                p.matte
                    .outer_surface(at.truncate().extend(0.), outward)
                    .map(|hit| hit + outward * relief)
            };
            if let Some(ring) = on_hide(0.68, 0.06, 0.008) {
                p.gold.torus(ring, V::Z, 0.019, 0.005, 12, 4, metal);
            }
            for i in 0..2 {
                let lane = i as f32 * 0.15;
                if let (Some(root), Some(mid), Some(tip)) = (
                    on_hide(0.55 + lane, 0.115, 0.015),
                    on_hide(0.48 + lane, 0.205, 0.020),
                    on_hide(0.39 + lane, 0.32 - i as f32 * 0.055, 0.016),
                ) {
                    lock(&mut p.chitin, root, mid, tip, 0.014, FUR);
                }
            }
        }
    }
    // Alternate vertical and edge-on links, draped from the center
    // buckle to the side of the hide skirt.
    for side in [-1.0_f32, 1.] {
        for i in 0..11 {
            let t = i as f32 / 10.;
            let a = t * 1.12 + 0.23;
            let link = V::new(
                side * (radius.x + 0.038) * a.sin(),
                0.024 - 0.056 * (PI * t).sin(),
                (radius.z + 0.057) * a.cos(),
            );
            let outward = V::new(side * a.sin(), 0., a.cos());
            let axis = if i % 2 == 0 { outward } else { V::Y };
            p.gold.torus(link, axis, 0.018, 0.004, 10, 4, metal * 0.89);
        }
    }
    let buckle = at(0., 0., 1.) + V::Z * 0.014;
    p.matte
        .blob(buckle, V::new(0.061, 0.054, 0.012), 4, 0., leather);
    p.gold
        .torus(buckle + V::Z * 0.012, V::Z, 0.049, 0.011, 20, 5, metal);
}

// The paint follows the deltoid sculpt including the muscular profile.
// Its own attachment avoids adding markings to cached bare arms.
fn war_paint(p: &mut Parts, f: &Figure, side: f32) {
    let form = upper_arm_form(side, f.build, f.arm_len, f.body.profile.muscle, 0.94);
    let stroke: Vec<_> = (0..=36)
        .map(|i| {
            let t = i as f32 / 36.;
            let a = t * TAU * 1.27 - 0.51;
            let r = 0.041 * (1. - 0.89 * t);
            (
                Vec2::new(
                    side * (0.009 + r * a.cos()) * f.build,
                    (-0.125 + r * a.sin()) * f.arm_len,
                ),
                0.009 - 0.007 * t,
            )
        })
        .collect();
    fitted_ribbon(&mut p.matte, &form, &stroke, true, 0.001, FUR * 1.08);
    let stripe = [
        (-0.039, -0.035),
        (-0.027, -0.063),
        (0.012, -0.076),
        (0.041, -0.051),
    ];
    fitted_ribbon(
        &mut p.matte,
        &form,
        &stripe.map(|(x, y)| (Vec2::new(x * side * f.build, y * f.arm_len), 0.009)),
        true,
        0.001,
        FUR * 1.08,
    );
}

fn sandals(p: &mut Parts, b: f32, side: f32, leather: V, metal: V, skin: V) {
    // Arched leather bands follow the instep to the outer sole.
    for lane in [-1.0_f32, 1.] {
        let at = |t: f32| {
            V::new(
                0.068 * t.sin(),
                -0.05 + 0.087 * t.cos(),
                0.076 + lane * (0.026 - 0.018 * t.sin()),
            ) * b
        };
        for i in 0..16 {
            let a = PI * (i as f32 / 16. - 0.5);
            let v = at(a);
            let w = at(a + PI / 16.);
            let edge = V::Z * b * 0.014;
            p.matte.quad_out(
                [v - edge, v + edge, w + edge, w - edge],
                V::new(0., -0.05, 0.076) * b,
                leather * 1.22,
            );
        }
        let pin = at(0.83 * side);
        p.gold.blob(pin, V::splat(0.007), 3, 0., metal);
    }
    for digit in 0..5 {
        let t = digit as f32 / 4.;
        let size = 0.018 - 0.006 * t;
        let toe = V::new((-0.044 + 0.094 * t) * side, -0.047, 0.173 - 0.03 * t * t) * b;
        p.skin
            .blob(toe, V::new(size, size * 1.1, size * 1.6) * b, 5, 0., skin);
        p.satin.blob(
            toe + V::new(0., size * 0.79, size * 0.65) * b,
            V::new(0.61, 0.25, 0.68) * size * b,
            4,
            0.,
            skin.lerp(FUR, 0.36),
        );
    }
}

/// This fitted decoration belongs to the torso's shared scale and soft
/// regions, rather than a separately attached rigid mesh.
pub(super) fn torso_trim(p: &mut Parts, f: &Figure) {
    let dye = f.look.livery.unwrap_or_default();
    pelt(p, f, dye.trim.map_or(GILT, insignia::rgb));
}

pub(super) fn attach(kit: &mut Kit, f: &Figure, hips: Entity) {
    let gear = &f.look.equipment;
    let dye = f.look.livery.unwrap_or_default();
    let metal = dye.trim.map_or(GILT, insignia::rgb);
    let hide = dye.leather.map_or(SEAM * 1.28, insignia::rgb);
    if gear.body.is_some() {
        return;
    }
    for (side, arm, foot, suffix) in [(1., J::ArmL, J::FootL, "l"), (-1., J::ArmR, J::FootR, "r")] {
        if gear.feet.is_none() {
            if let Some(parent) = kit.rig.joint(foot) {
                kit.attach(
                    parent,
                    Transform::IDENTITY,
                    &format!("sandal-{suffix}"),
                    |p| sandals(p, f.build, side, hide, metal, f.look.skin),
                );
            }
        }
        if f.bare_arms && gear.shirt.is_none() && gear.back.is_none() {
            if let Some(parent) = kit.rig.joint(arm) {
                kit.attach(
                    parent,
                    Transform::IDENTITY,
                    &format!("ochre-{suffix}"),
                    |p| war_paint(p, f, side),
                );
            }
        }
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

#[test]
fn dungeon_giant_marks_follow_both_arms_and_hair_sweeps_back() {
    for woman in [false, true] {
        let l = Look::preview_adjusted(CreatureModel::Giant, 7, |v| v.woman = woman);
        let f = Figure::resolve(HumanoidBody::resolve(&l), &l);
        for side in [-1., 1.] {
            let mut marks = Parts::default();
            war_paint(&mut marks, &f, side);
            assert!(marks.matte.surface_triangles().count() > 20);
            assert!(marks
                .matte
                .surface_triangles()
                .flatten()
                .all(|v| v.is_finite() && v.z > 0.));
        }
        let locks = loose_strands(&l);
        assert!(locks.len() >= 9);
        assert!(locks.iter().all(|lock| lock.path.last().unwrap().z < -0.1));
        let mut head = Parts::default();
        dungeon_parts::head(&mut head, &l, Headwear::Bare);
        let tips = head
            .matte
            .surface_triangles()
            .flatten()
            .any(|v| v.y < -0.125 && v.z > 0.1);
        assert_eq!(tips, !woman);
    }
}

#[test]
fn native_giant_pelt_is_owned_by_the_fitted_torso() {
    use std::collections::HashSet;
    let key = |p: V| p.to_array().map(f32::to_bits);
    for (woman, figure_index) in [(true, 0), (true, 1), (true, 2), (false, 1)] {
        let look = Look::preview_adjusted(CreatureModel::Giant, 42, |v| {
            v.woman = woman;
            v.figure = figure_index;
        });
        let figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
        let mut pelt_parts = Parts::default();
        pelt(&mut pelt_parts, &figure, GILT);
        // The male pelt has the two brass torus mounts and small
        // gold insets, but not the feminine bodice's extra scrollwork.
        let points = |part: &Builder| -> HashSet<_> {
            part.surface_triangles().flatten().map(key).collect()
        };
        let gold = points(&pelt_parts.gold);
        let pins = points(&pelt_parts.metal);
        assert!(pins.len() > 100 && !gold.is_empty());
        if woman {
            assert!(gold.len() > 100);
        }
        let mut torso = Parts::default();
        torso_parts(&mut torso, &figure);
        assert!(
            gold.is_subset(&points(&torso.gold)) && pins.is_subset(&points(&torso.metal)),
            "fitted pelt metal must share the actual torso mesh ({woman}, {figure_index})"
        );
        if woman {
            assert!(
                !torso.soft.is_empty(),
                "chest trim must share its garment's soft regions"
            );
        }
        let mut shirted = look;
        shirted.equipment.shirt = Some(crate::creatures::outfit::shirts::ShirtAppearance::TShirt);
        let shirted = Figure::resolve(HumanoidBody::resolve(&shirted), &shirted);
        let mut covered = Parts::default();
        torso_parts(&mut covered, &shirted);
        assert!(
            gold.is_disjoint(&points(&covered.gold)) && pins.is_disjoint(&points(&covered.metal)),
            "equipped shirt replaces native pelt"
        );
    }
}

#[test]
fn dungeon_giant_binding_meets_brass_clasp() {
    let look = Look::preview_adjusted(CreatureModel::Giant, 7, |v| v.woman = true);
    let figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
    let y = figure.body.bust.unwrap().fold - 0.014;
    let mut p = Parts::default();
    pelt(&mut p, &figure, FUR);
    for side in [-1., 1.] {
        assert!(p
            .gold
            .surface_triangles()
            .flatten()
            .any(|v| v.z > 0. && (0.015..0.032).contains(&(side * v.x)) && (v.y - y).abs() < 0.01));
    }
}

#[test]
fn dungeon_giant_apron_tassels_follow_the_emitted_hide() {
    // Measure the emitted panel, not the parametric curve used to place it.
    let depth = |tri: [V; 3], at: V| {
        let [a, b, c] = tri;
        let ab = (b - a).truncate();
        let ac = (c - a).truncate();
        let q = (at - a).truncate();
        let det = ab.perp_dot(ac);
        if det.abs() < 1e-12 {
            return None;
        }
        let u = q.perp_dot(ac) / det;
        let v = ab.perp_dot(q) / det;
        (u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001)
            .then_some(a.z + u * (b.z - a.z) + v * (c.z - a.z))
    };
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::preview_adjusted(CreatureModel::Giant, 7, |v| {
                v.woman = woman;
                v.build = build;
            });
            let mut parts = Parts::default();
            apron(
                &mut parts,
                HumanoidBody::resolve(&look).pelvis_radii(),
                RUSSET,
                SEAM,
                GILT,
            );
            let panel: Vec<_> = parts.matte.surface_triangles().collect();
            for side in [-1.0, 1.0] {
                let tuft: Vec<_> = parts
                    .chitin
                    .surface_triangles()
                    .flatten()
                    .filter(|p| p.z * side > 0.)
                    .collect();
                assert_eq!(
                    tuft.len(),
                    672,
                    "{woman}/{build}/{side}: missing tassel geometry"
                );
                for point in tuft {
                    let support = panel
                        .iter()
                        .filter_map(|&tri| depth(tri, point).map(|z| z * side).filter(|z| *z > 0.))
                        .max_by(f32::total_cmp)
                        .expect("tassel vertex should have hide behind it");
                    let relief = point.z * side - support;
                    assert!(
                        relief >= -0.002,
                        "{woman}/{build}/{side} vertex {point:?}: buried {relief}"
                    );
                }
            }
        }
    }
}
