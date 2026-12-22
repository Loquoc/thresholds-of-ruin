//! A low-slung monitor with a continuous ochre countershade and a long balancing tail.
use super::*;
use bevy::prelude::Vec3 as V;

pub(super) fn native(l: &Look) -> bool {
    let e = &l.equipment;
    l.wardrobe == Wardrobe::Native
        && l.outfit.is_none()
        && e.body.is_none()
        && e.back.is_none()
        && e.head.is_none()
        && e.shirt.is_none()
        && e.feet.is_none()
        && e.hands.is_none()
}

fn hide<const N: usize>(p: &mut Parts, l: &Look, path: [V; N], r: [(f32, f32); N], ventral: V) {
    p.skin
        .tube(&path, &r.map(|(x, y)| Vec2::new(x, y)), 16, &|n, at, _| {
            let underside = n.dot(ventral);
            let row = at.y * 81. + at.z * 97.;
            let column = at.x * 122. + at.z * 23. + row.cos();
            let scales = (column.sin() * row.sin()).abs();
            let stripe = (at.z * 37. - at.y * 31. + at.x * 15.).sin();
            let dorsal =
                l.skin.lerp(l.cloth, (-underside).max(0.)) * (0.88 + 0.21 * stripe + 0.13 * scales);
            let belly = l.trim * (0.91 + 0.09 * row.sin() + 0.05 * scales);
            dorsal.lerp(belly, ((underside - 0.24) * 4.1).clamp(0., 1.))
        });
}

fn talon(p: &mut Parts, root: V, mid: V, tip: V, r: f32) {
    p.chitin.tube(
        &[root, mid, tip],
        &[r, 0.68 * r, 0.001].map(Vec2::splat),
        8,
        &|_, _, t| V::new(0.17, 0.076, 0.039).lerp(BONE, t * 0.57),
    );
}

fn skull(p: &mut Parts, l: &Look) {
    hide(
        p,
        l,
        [
            V::Z * -0.109,
            V::ZERO,
            V::Z * 0.085,
            V::new(0., -0.033, 0.25),
            V::new(0., -0.05, 0.357),
            V::new(0., -0.062, 0.393),
        ],
        [
            (0.09, 0.081),
            (0.135, 0.106),
            (0.119, 0.091),
            (0.068, 0.047),
            (0.046, 0.025),
            (0.021, 0.012),
        ],
        V::NEG_Y,
    );
    for s in [-1., 1.] {
        let v = |x: f32, y, z| V::new(x * s, y, z);
        let eye = v(0.106, 0.011, 0.109);
        p.matte.blob(eye, V::new(0.034, 0.035, 0.041), 8, 0., DARK);
        let axis = v(0.84, 0., 0.55);
        p.satin.blob(
            eye + axis * 0.016,
            V::splat(0.026),
            8,
            0.,
            V::new(1., 0.53, 0.027),
        );
        p.matte
            .blob(eye + axis * 0.038, V::new(0.006, 0.022, 0.006), 6, 0., DARK);
        p.satin.blob(
            eye + axis * 0.041 + V::Y * 0.012,
            V::splat(0.005),
            5,
            0.,
            V::ONE,
        );
        hide(
            p,
            l,
            [
                v(0.095, 0.046, -0.072),
                v(0.114, 0.063, 0.052),
                v(0.111, 0.045, 0.123),
                v(0.065, 0.004, 0.263),
            ],
            [
                (0.018, 0.019),
                (0.031, 0.034),
                (0.028, 0.022),
                (0.006, 0.008),
            ],
            V::ZERO,
        );
        p.matte.blob(
            v(0.037, -0.042, 0.352),
            V::new(0.009, 0.008, 0.014),
            6,
            0.,
            DARK,
        );
        tube(
            &mut p.matte,
            &[
                v(0.106, -0.049, 0.064),
                v(0.084, -0.064, 0.166),
                v(0.049, -0.079, 0.308),
                v(0.007, -0.074, 0.39),
            ],
            &[(0.005, 0.004); 4],
            DARK,
        );
    }
}

pub(super) fn build(kit: &mut Kit, lift: Entity, f: &Figure) {
    let l = &f.look;
    let mass = if l.v.woman { 0.89 } else { 1. };
    let hips = kit.joint(J::Hips, lift, V::Y * 0.73, "haunch", |p| {
        hide(
            p,
            l,
            [V::Z * -0.258, V::ZERO, V::new(0., 0.07, 0.116)],
            [(0.142, 0.16), (0.188, 0.181), (0.157, 0.145)],
            V::NEG_Y,
        );
    });
    let chest = kit.joint(J::Torso, hips, V::new(0., 0.058, 0.032), "barrel", |p| {
        hide(
            p,
            l,
            [
                V::new(0., -0.085, -0.066),
                V::new(0., 0.085, 0.046),
                V::new(0., 0.251, 0.151),
                V::new(0., 0.348, 0.24),
                V::new(0., 0.393, 0.303),
            ],
            [
                (0.164, 0.158),
                (0.155 * mass, 0.156),
                (0.198 * mass, 0.182),
                (0.175 * mass, 0.167),
                (0.131, 0.14),
            ],
            V::new(0., -0.6, 0.8),
        );
    });
    let neck = kit.joint(J::Neck, chest, V::new(0., 0.329, 0.225), "arch", |p| {
        hide(
            p,
            l,
            [
                V::new(0., -0.05, -0.071),
                V::new(0., 0.053, 0.062),
                V::new(0., 0.123, 0.203),
                V::new(0., 0.133, 0.366),
            ],
            [
                (0.142, 0.134),
                (0.161 * mass, 0.156),
                (0.13 * mass, 0.123),
                (0.121, 0.117),
            ],
            V::new(0., -0.95, 0.31),
        );
        for k in 0..6 {
            let t = k as f32 / 5.;
            let at = V::new(0., 0.148 + 0.099 * (1. - (1. - t).powi(3)), t * 0.317);
            tube(
                &mut p.matte,
                &[
                    at,
                    at + V::new(0., 0.025, -0.049),
                    at + V::new(0., 0.023, -0.103),
                ],
                &[(0.039, 0.035), (0.031, 0.017), (0.001, 0.001)],
                l.cloth,
            );
        }
    });
    let head = kit.joint(J::Head, neck, V::new(0., 0.131, 0.378), "wedge", |p| {
        skull(p, l)
    });
    kit.joint(J::Jaw, head, V::new(0., -0.059, 0.033), "lower jaw", |p| {
        tube(
            &mut p.skin,
            &[
                V::ZERO,
                V::new(0., -0.025, 0.103),
                V::new(0., -0.05, 0.314),
                V::new(0., -0.038, 0.414),
            ],
            &[
                (0.137, 0.065),
                (0.117, 0.048),
                (0.061, 0.029),
                (0.017, 0.013),
            ],
            l.trim,
        );
    });
    let tail = kit.joint(J::Tail, hips, -V::Z * 0.178, "tail base", |p| {
        hide(
            p,
            l,
            [
                V::Z * 0.074,
                V::Z * -0.128,
                V::new(0., -0.022, -0.363),
                V::new(0., -0.028, -0.704),
            ],
            [
                (0.167, 0.183),
                (0.144, 0.151),
                (0.118, 0.111),
                (0.074, 0.077),
            ],
            V::NEG_Y,
        );
    });
    kit.joint(
        J::TailTip,
        tail,
        V::new(0., -0.028, -0.674),
        "tail tip",
        |p| {
            hide(
                p,
                l,
                [
                    V::Z * 0.021,
                    V::Z * -0.217,
                    V::new(0., 0.04, -0.517),
                    V::new(0., 0.015, -0.713),
                ],
                [
                    (0.078, 0.08),
                    (0.058, 0.061),
                    (0.032, 0.032),
                    (0.002, 0.003),
                ],
                V::NEG_Y,
            );
        },
    );
    for (s, thigh, shin, foot, arm, fore, hand) in [
        (1., J::BL, J::BLs, J::HoofBL, J::ArmL, J::ForeL, J::HandL),
        (-1., J::BR, J::BRs, J::HoofBR, J::ArmR, J::ForeR, J::HandR),
    ] {
        let v = |x, y, z| V::new(s * x, y, z);
        let knee = v(0.117, -0.221, 0.229);
        let hock = v(-0.055, -0.222, -0.241);
        let upper = kit.joint(thigh, hips, v(0.141, 0., 0.), &format!("thigh{s}"), |p| {
            hide(
                p,
                l,
                [v(-0.02, 0.069, -0.081), V::ZERO, knee * 0.45, knee],
                [
                    (0.071, 0.094),
                    (0.129 * mass, 0.162),
                    (0.137 * mass, 0.145),
                    (0.085, 0.089),
                ],
                -V::X * s,
            );
            p.skin.blob(knee, V::splat(0.089), 9, 0., l.skin);
        });
        let lower = kit.joint(shin, upper, knee, &format!("calf{s}"), |p| {
            hide(
                p,
                l,
                [V::ZERO, hock * 0.34, hock * 0.79, hock],
                [
                    (0.082, 0.083),
                    (0.085, 0.102),
                    (0.055, 0.054),
                    (0.058, 0.056),
                ],
                -V::X * s,
            );
        });
        kit.joint(foot, lower, hock, &format!("tarsus{s}"), |p| {
            p.skin.blob(V::ZERO, V::splat(0.069), 8, 0., l.skin);
            hide(
                p,
                l,
                [
                    V::ZERO,
                    v(0.011, -0.112, 0.051),
                    v(0.026, -0.21, 0.123),
                    v(0.037, -0.223, 0.186),
                ],
                [
                    (0.06, 0.063),
                    (0.051, 0.054),
                    (0.079, 0.062),
                    (0.092, 0.053),
                ],
                -V::X * s,
            );
            for i in -1..=1 {
                let d = i as f32;
                let tip = v(0.036 + 0.104 * d, -0.239, 0.325 - 0.042 * d.abs());
                let base = v(0.029 + 0.062 * d, -0.217, 0.157);
                hide(
                    p,
                    l,
                    [base, base.lerp(tip, 0.65), tip],
                    [(0.042, 0.049), (0.046, 0.048), (0.031, 0.031)],
                    V::NEG_Y,
                );
                talon(
                    p,
                    tip,
                    tip + v(d * 0.013, 0.001, 0.045),
                    tip + v(d * 0.028, -0.047, 0.09),
                    0.03,
                );
            }
        });
        let elbow = v(0.113, -0.209, -0.089);
        let wrist = v(-0.091, -0.073, 0.239);
        let shoulder = kit.joint(
            arm,
            chest,
            v(0.164 * mass, 0.326, 0.221),
            &format!("arm{s}"),
            |p| {
                p.skin.blob(V::ZERO, V::splat(0.099 * mass), 9, 0., l.skin);
                hide(
                    p,
                    l,
                    [V::ZERO, elbow * 0.41, elbow],
                    [(0.089 * mass, 0.087), (0.079 * mass, 0.079), (0.052, 0.052)],
                    -V::X * s,
                );
            },
        );
        let lower = kit.joint(fore, shoulder, elbow, &format!("forearm{s}"), |p| {
            p.skin.blob(V::ZERO, V::splat(0.058), 8, 0., l.skin);
            hide(
                p,
                l,
                [V::ZERO, wrist * 0.37, wrist],
                [(0.052, 0.054), (0.063 * mass, 0.066), (0.042, 0.041)],
                -V::X * s,
            );
        });
        let grip = kit.joint(hand, lower, wrist, &format!("claw{s}"), |p| {
            p.skin.blob(
                v(0., -0.012, 0.03),
                V::new(0.071, 0.052, 0.071),
                8,
                0.,
                l.skin,
            );
            for i in -1..=1 {
                let d = i as f32;
                let tip = v(0.064 * d, -0.063, 0.111 - 0.026 * d.abs());
                hide(
                    p,
                    l,
                    [v(0.029 * d, 0., 0.032), tip * 0.78 + V::Y * 0.019, tip],
                    [(0.031, 0.033), (0.025, 0.031), (0.023, 0.022)],
                    V::NEG_Y,
                );
                talon(
                    p,
                    tip,
                    tip + v(0., -0.041, 0.018),
                    tip + v(-0.009, -0.101, -0.02),
                    0.023,
                );
            }
        });
        if s > 0. {
            shield::mount(kit, grip, s, l);
        }
    }
}

#[test]
fn dungeon_salamander_has_digitigrade_feet_and_an_equippable_body() {
    use crate::creatures::rogue_tests::spawn_one;
    let look = Look::of(CreatureModel::Salamander, 7);
    let (_, rig, _, _) = spawn_one(&look);
    assert!(rig.joint(J::Jaw).is_some());
    let hock = [J::Hips, J::BL, J::BLs, J::HoofBL]
        .into_iter()
        .map(|j| rig.rest[j as usize])
        .sum::<V>();
    assert!((hock.y - 0.287).abs() < 0.001);
    let mut gear = crate::creatures::outfit::Equipment::default();
    gear.select("leather").unwrap();
    let (_, rig, _, _) = spawn_one(&look.equipped(gear));
    assert!(rig.joint(J::LegL).is_some() && rig.joint(J::Tail).is_some());
}
