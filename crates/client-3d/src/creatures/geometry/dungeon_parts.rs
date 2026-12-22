//! Modular surfaces mounted to the shared rig. Forward is +Z.
use super::*;
use bevy::prelude::Vec3 as V;
use CreatureModel::*;
const BONE: V = V::new(0.94, 0.82, 0.62);
const INK: V = V::new(0.09, 0.045, 0.07);
fn oval(b: &mut Builder, c: V, r: V, tint: V) {
    b.blob(c, r, 7, 0., tint);
}
fn sweep<const N: usize>(b: &mut Builder, path: [V; N], r: [f32; N], c: V) {
    b.tube(&path, &r.map(Vec2::splat), 9, &|_, _, t| {
        c * (0.82 + 0.22 * t)
    });
}
fn claw(b: &mut Builder, a: V, mid: V, end: V, r: f32, c: V) {
    sweep(
        b,
        [a, a.lerp(mid, 0.7), mid.lerp(end, 0.3), end],
        [r, r * 0.88, r * 0.53, 0.002],
        c,
    );
}
fn gaze(p: &mut Parts, at: V, r: f32, color: V) {
    oval(&mut p.chitin, at, V::new(1., 0.88, 0.76) * r, INK);
    oval(
        &mut p.satin,
        at + V::Z * r * 0.34,
        V::splat(r * 0.61),
        color,
    );
    oval(
        &mut p.satin,
        at + V::new(-0.24, 0.26, 0.87) * r,
        V::splat(r * 0.13),
        V::ONE,
    );
}
mod arthropods;
pub(super) use arthropods::arthropod;
pub(super) use arthropods::drider::drider_harness;
fn wings(kit: &mut Kit, parent: Entity, l: &Look, at: V) {
    for (side, root, tip) in [(1_f32, J::WingL, J::WingTipL), (-1., J::WingR, J::WingTipR)] {
        let v = |x, y, z| V::new(side * x, y, z);
        let shoulder = v(at.x, at.y, at.z);
        if l.model == DarkAngel {
            let wrist = v(0.524, 0.468, -0.18);
            let arm = kit.joint(root, parent, shoulder, &format!("mantle{side}"), |p| {
                sweep(
                    &mut p.matte,
                    [
                        V::ZERO,
                        v(0.117, 0.221, -0.071),
                        v(0.303, 0.411, -0.147),
                        wrist,
                    ],
                    [0.062, 0.065, 0.054, 0.04],
                    l.cloth,
                );
                plumage(p, l, side, V::ZERO, 0..7);
            });
            kit.joint(tip, arm, wrist, &format!("primaries{side}"), |p| {
                sweep(
                    &mut p.matte,
                    [
                        V::ZERO,
                        v(0.172, -0.04, -0.014),
                        v(0.356, -0.163, -0.032),
                        v(0.53, -0.381, -0.067),
                    ],
                    [0.048, 0.044, 0.035, 0.007],
                    l.cloth,
                );
                plumage(p, l, side, wrist, 7..14);
                claw(
                    &mut p.chitin,
                    v(0.036, 0.01, 0.),
                    v(-0.054, 0.126, 0.),
                    v(-0.095, -0.018, 0.015),
                    0.043,
                    INK,
                );
            });
        } else {
            kit.joint(root, parent, shoulder, &format!("forewing{side}"), |p| {
                membrane_wing(p, l, side, false);
            });
            if l.model != Fly {
                kit.joint(
                    tip,
                    parent,
                    shoulder + V::new(0., -0.045, -0.044),
                    &format!("hindwing{side}"),
                    |p| {
                        membrane_wing(p, l, side, true);
                    },
                );
            }
        }
    }
}
fn plumage(p: &mut Parts, l: &Look, side: f32, pivot: V, range: std::ops::Range<usize>) {
    let v = |x, y, z| V::new(x * side, y, z);
    let ember = V::new(0.64, 0.10, 0.129);
    for i in range {
        let seed = i as u32;
        let t = i as f32 / 13.;
        let outer = i >= 7;
        let u = if outer { (t - 0.5) * 2. } else { t * 2. };
        // Anchor each shaft on its own side of the wrist. Stagger the
        // coverts so the primaries slip behind them as the wing folds.
        let at = if outer {
            v(
                0.524 + 0.458 * u,
                0.468 - 0.342 * u.powf(1.65),
                -0.18 - 0.072 * u,
            )
        } else {
            v(
                0.05 + 0.474 * u,
                0.08 + 0.388 * (1. - (1. - u).powi(2)),
                -0.025 - 0.155 * u,
            )
        };
        for row in 0..4 {
            let layer = row as f32 / 3.;
            let base = at - pivot
                + v(
                    -0.026 * layer,
                    0.019 * layer,
                    0.16 * layer - 0.061 + 0.012 * t,
                );
            let torn = 0.862 + 0.155 * rand(90 + row as u64, seed);
            let length = (0.40 + 0.83 * t + 0.15 * (PI * t).sin()) * (1. - 0.80 * layer) * torn;
            let width = (0.101 - 0.035 * layer) * (0.93 + 0.16 * rand(24, seed));
            let spread = if outer {
                0.146 + 0.072 * u + 0.27 * layer
            } else {
                0.047 + 0.151 * u
            };
            let curve = |f: f32| {
                base + v(
                    spread * length * (1. - (1. - f).powi(3)) - 0.027 * f * f,
                    -length * f,
                    -0.094 * f + 0.038 * (PI * f).sin(),
                )
            };
            let dark = INK.lerp(l.cloth, 0.429 + 0.332 * layer);
            let hue =
                dark.lerp(V::new(0.29, 0.23, 0.295), 0.33 * layer) * (0.89 + 0.27 * rand(38, seed));
            let tint =
                |f: f32| hue.lerp(ember, (1. - layer * 0.79) * f.powi(3) * (0.51 + 0.49 * t));
            // Separate swept vanes share the shaft. Split notches, a raised
            // centre and turned edges remain visible from either side.
            for sign in [-1., 1.] {
                let edge = |k: usize| {
                    let f = k as f32 / 15.;
                    let notch = match k {
                        7 | 11 | 13 if (seed + row + u32::from(sign > 0.)) % 3 != 0 => 0.47,
                        _ => 1.,
                    };
                    let w = width * (0.49 + 0.76 * (PI * f).sin()) * (1. - f).sqrt() * notch;
                    curve(f) + v(sign * w, -w * (0.47 + 0.7 * f), -0.024 * (1. - f))
                };
                for k in 0..15 {
                    let a = k as f32 / 15.;
                    let b = (k + 1) as f32 / 15.;
                    let polygon = [curve(a), edge(k), edge(k + 1), curve(b)];
                    let c = tint(a) * (if sign > 0. { 1.16 } else { 0.91 });
                    p.matte.quad_out(polygon, curve(a) - V::Z, c);
                    p.matte.quad_out(polygon, curve(a) + V::Z, c * 0.81);
                }
            }
            let spine: [V; 8] = std::array::from_fn(|k| curve(k as f32 / 8.));
            let widths: [Vec2; 8] =
                std::array::from_fn(|k| Vec2::splat(0.005 - 0.00057 * k as f32));
            p.satin.tube(&spine, &widths, 5, &|_, _, f| tint(f) * 1.6);
        }
    }
}

#[test]
fn dungeon_primaries_have_a_torn_trailing_edge_and_flame_tips() {
    let look = Look::of(DarkAngel, 42);
    for s in [-1., 1.] {
        let mut p = Parts::default();
        plumage(&mut p, &look, s, V::ZERO, 7..14);
        let vertices = p.matte.surface_triangles().flatten().collect::<Vec<_>>();
        assert!(vertices.iter().all(|v| v.is_finite() && v.x * s > 0.38));
        assert!(vertices.iter().any(|v| v.y < -0.89));
    }
}

fn membrane_wing(p: &mut Parts, l: &Look, side: f32, hind: bool) {
    let fairy = l.model == Fairy;
    let v = |x, y, z| V::new(side * x, y, z);
    let c = match l.model {
        Fairy => V::new(0.66, 0.946, 0.78),
        Firefly => V::new(1., 0.54, 0.086),
        _ => BONE,
    };
    let dir = match (fairy, hind) {
        (true, false) => v(0.83, 0.81, -0.24),
        (true, true) => v(0.657, -0.57, -0.2),
        (false, false) => v(0.874, 0.163, -0.346),
        (false, true) => v(0.493, 0.04, -0.759),
    };
    let across = if fairy {
        v(-dir.y, dir.x * side, 0.)
    } else {
        v(dir.z, 0., -dir.x * side)
    };
    let point = |u: f32, w: f32| dir * u + across * w;
    let rim = [
        V::ZERO,
        point(0.29, 0.147),
        point(0.51, 0.188),
        point(0.78, 0.135),
        dir,
        point(0.906, -0.088),
        point(0.76, -0.146),
        point(0.582, -0.173),
        point(0.392, -0.133),
        point(0.2, -0.085),
    ];
    rogue::membrane(
        &mut p.sheer,
        point(0.52, 0.),
        &rim,
        if fairy { V::Z } else { V::Y },
        c,
    );
    let gold = l.trim.lerp(c, 0.24);
    for i in 0..rim.len() {
        let a = rim[i];
        let b = rim[(i + 1) % rim.len()];
        sweep(&mut p.satin, [a, b], [0.007, 0.007], gold);
        if i > 1 {
            let mid = point(if i < 6 { 0.53 } else { 0.32 }, 0.);
            sweep(
                &mut p.satin,
                [mid, mid.lerp(a, 0.56) + across * 0.025, a],
                [0.006, 0.004, 0.002],
                gold,
            );
        }
        if fairy && (5..9).contains(&i) {
            let center = a.lerp(point(0.56, 0.), 0.223);
            oval(&mut p.satin, center, V::splat(0.029), gold);
            oval(&mut p.satin, center, V::new(0.021, 0.021, 0.033), c);
        }
    }
    sweep(
        &mut p.satin,
        [V::ZERO, point(0.32, 0.), point(0.53, 0.), dir],
        [0.017, 0.012, 0.008, 0.002],
        gold,
    );
}

pub(super) fn eye(kit: &mut Kit, lift: Entity, l: &Look) {
    let core = kit.joint(J::Core, lift, V::Y * 1.1, "orb", |p| {
        oval(&mut p.chitin, V::ZERO, V::splat(0.405), l.skin);
        p.gold
            .torus(V::Z * 0.225, V::Z, 0.322, 0.033, 32, 7, l.trim);
        for i in 0..12 {
            let a = TAU * i as f32 / 12.;
            let axis = V::new(a.cos(), a.sin(), 0.);
            p.gold.prism(
                axis * 0.305 + V::Z * 0.221,
                axis * 0.475 + V::Z * 0.23,
                0.062,
                0.003,
                4,
                l.trim,
                a,
            );
        }
    });
    kit.joint(J::Head, core, V::Z * 0.193, "iris", |p| {
        oval(&mut p.satin, V::ZERO, V::new(0.306, 0.307, 0.275), BONE);
        oval(
            &mut p.satin,
            V::Z * 0.201,
            V::new(0.189, 0.208, 0.105),
            V::new(0.86, 0.29, 0.052),
        );
        for i in 0..32 {
            let a = i as f32 * TAU / 32.;
            let d = V::new(a.cos(), a.sin(), 0.);
            sweep(
                &mut p.satin,
                [
                    d * 0.05 + V::Z * 0.306,
                    d * 0.11 + V::Z * 0.29,
                    d * 0.17 + V::Z * 0.25,
                ],
                [0.011, 0.008, 0.001],
                if i % 2 == 0 {
                    V::new(1., 0.71, 0.11)
                } else {
                    V::new(0.94, 0.43, 0.06)
                },
            );
        }
        oval(
            &mut p.chitin,
            V::Z * 0.302,
            V::new(0.037, 0.166, 0.025),
            INK,
        );
        oval(
            &mut p.satin,
            V::new(-0.04, 0.067, 0.314),
            V::splat(0.025),
            V::ONE,
        );
    });
    for (i, &(j, _)) in dungeon::LEGS.iter().enumerate() {
        let a = i as f32 * TAU / 8.;
        let d = V::new(a.cos(), a.sin(), 0.);
        let t = V::Z.cross(d);
        kit.joint(j, core, d * 0.28 - V::Z * 0.13, &format!("stalk{i}"), |p| {
            let tip = d * 0.432 + t * 0.086 + V::Z * 0.169;
            sweep(
                &mut p.skin,
                [
                    V::ZERO,
                    d * 0.145 - t * 0.08,
                    d * 0.33 - t * 0.107,
                    d * 0.48 - t * 0.045,
                    tip,
                ],
                [0.122, 0.094, 0.067, 0.047, 0.037],
                l.skin,
            );
            oval(&mut p.skin, tip, V::splat(0.087), l.skin);
            gaze(p, tip + V::Z * 0.052, 0.067, l.trim);
        });
    }
}
pub(super) fn tentacle(kit: &mut Kit, lift: Entity, l: &Look) {
    let root = kit.joint(J::Body, lift, V::ZERO, "roots", |p| {
        for i in 0..7 {
            let a = i as f32 * TAU / 7.;
            let d = V::new(a.cos(), 0., a.sin());
            claw(
                &mut p.skin,
                V::Y * 0.16,
                d * 0.31 + V::Y * 0.12,
                d * 0.425 + V::Y * 0.02,
                0.122,
                l.skin,
            );
        }
    });
    let mut parent = root;
    for (i, j) in [J::Neck, J::Torso, J::Head, J::Tail]
        .into_iter()
        .enumerate()
    {
        let r = [0.254, 0.225, 0.168, 0.103, 0.004];
        let at = if i == 0 {
            V::ZERO
        } else {
            V::Y * dungeon::COIL
        };
        parent = kit.joint(j, parent, at, &format!("coil{i}"), |p| {
            if i == 3 {
                oval(&mut p.skin, V::ZERO, V::splat(r[i]), l.skin);
                sweep(
                    &mut p.chitin,
                    [
                        V::ZERO,
                        V::Y * 0.111,
                        V::new(0., 0.264, 0.052),
                        V::new(0., 0.367, 0.153),
                        V::new(0., 0.414, 0.278),
                    ],
                    [0.103, 0.097, 0.072, 0.041, 0.002],
                    l.trim,
                );
                for k in 0..4 {
                    p.chitin.torus(
                        V::Y * (0.029 + k as f32 * 0.024),
                        V::Y,
                        0.101 - k as f32 * 0.002,
                        0.008,
                        16,
                        5,
                        l.trim * 0.81,
                    );
                }
                return;
            }
            let c = l.skin;
            sweep(
                &mut p.skin,
                [V::ZERO, V::Y * (dungeon::COIL * 0.5), V::Y * dungeon::COIL],
                [r[i], (r[i] + r[i + 1]) * 0.51, r[i + 1]],
                c,
            );
            if i > 0 {
                oval(&mut p.skin, V::ZERO, V::splat(r[i]), l.skin);
            }
            for k in 0..4 {
                let t = (k as f32 + 0.5) * 0.25;
                let width = r[i] * (1. - t) + r[i + 1] * t;
                let center = V::Y * (dungeon::COIL * t) + V::Z * width * 0.84;
                for k in 0..9 {
                    let a = 1.07 + 0.511 * k as f32 + t * 0.26;
                    let d = V::new(a.sin(), 0., a.cos());
                    let start = V::Y * (dungeon::COIL * t) + d * width * 0.84;
                    let shade = l.skin * (0.83 + 0.43 * rand(i as u64, k));
                    claw(
                        &mut p.skin,
                        start - V::Y * 0.054,
                        start + d * 0.024,
                        start + V::Y * 0.078 + d * 0.024,
                        0.029,
                        shade,
                    );
                }
                oval(
                    &mut p.matte,
                    center,
                    V::new(width * 0.74, 0.067, width * 0.26),
                    l.cloth * (0.86 + 0.04 * k as f32),
                );
                for s in [-1., 1.] {
                    oval(
                        &mut p.chitin,
                        center + V::new(width * 0.84 * s, 0.018, -width * 0.423),
                        V::splat(0.13 * width),
                        l.skin * 1.25,
                    );
                }
            }
        });
    }
}
pub(super) fn head(p: &mut Parts, l: &Look, wear: Headwear) -> bool {
    let custom = matches!(l.model, Skeleton | Imp | Salamander);
    let uncovered = matches!(wear, Headwear::Bare | Headwear::HoodDown(_));
    if custom {
        let radius = if l.model == Imp && uncovered {
            0.168
        } else {
            0.124
        };
        oval(
            &mut p.skin,
            V::Y * 0.147,
            V::new(radius, 0.132, radius),
            l.skin,
        );
    }
    // The folded cap is a native garment. An explicit helmet or alternate
    // wardrobe owns the crown instead.
    if l.model == Goblin && uncovered && l.wardrobe == Wardrobe::Native {
        let linen = V::new(0.91, 0.79, 0.48);
        let path = [
            V::Y * 0.211,
            V::Y * 0.27,
            V::new(-0.026, 0.307, -0.017),
            V::new(-0.097, 0.352, -0.046),
            V::new(-0.074, 0.412, -0.081),
        ];
        sweep(
            &mut p.matte,
            path,
            [0.139, 0.127, 0.11, 0.067, 0.013],
            linen,
        );
        for k in 0..3 {
            p.matte.torus(
                V::Y * (0.216 + k as f32 * 0.018),
                V::Y,
                0.135 - k as f32 * 0.004,
                0.014,
                22,
                5,
                linen * (0.9 + k as f32 * 0.04),
            );
        }
    }
    if l.model == Giant && uncovered {
        for s in [-1., 1.] {
            let copper = hair_color(l);
            if l.v.woman {
                p.gold.torus(
                    V::new(0.129 * s, 0.083, 0.01),
                    V::Z,
                    0.036,
                    0.006,
                    14,
                    5,
                    GILT,
                );
            }
            for i in 0..8 {
                let t = i as f32 / 7.;
                let root = V::new(
                    s * (0.032 + 0.052 * t),
                    0.267 - 0.065 * t,
                    0.031 - t * 0.071,
                );
                let middle = V::new(
                    s * (0.083 + t * 0.057),
                    0.266 - t * 0.156,
                    -0.103 - t * 0.045,
                );
                claw(
                    &mut p.matte,
                    root,
                    middle,
                    V::new(s * (0.105 + t * 0.059), 0.046 - t * 0.206, -0.237),
                    0.032,
                    copper * (0.74 + 0.39 * rand(121, i)),
                );
            }
            if l.v.beard {
                let bead = V::new(s * 0.072, -0.059, 0.198);
                claw(
                    &mut p.matte,
                    V::new(s * 0.057, 0.066, 0.112),
                    bead,
                    V::new(s * 0.065, -0.13, 0.193),
                    0.035,
                    copper,
                );
                p.gold.torus(bead, V::Y, 0.033, 0.008, 10, 4, GILT);
            }
        }
    }
    if l.model == Giant && uncovered && l.v.beard {
        let auburn = hair_color(l);
        for i in 0..17 {
            let t = (i as f32 - 8.) * 0.12;
            let a = V::new(t * 0.1, 0.031 + 0.056 * t * t, 0.107 - 0.062 * t * t);
            let end = V::new(
                t * 0.069,
                -0.117 + 0.079 * t * t + 0.036 * rand(68, i),
                0.183 - 0.046 * t * t,
            );
            claw(
                &mut p.matte,
                a,
                a + V::new(0., -0.056, 0.054),
                end,
                0.025,
                auburn * (0.58 + 0.45 * rand(74, i)),
            );
        }
    }
    if l.model == BileDemon {
        p.gold
            .torus(V::new(0., 0.084, 0.18), V::Z, 0.048, 0.009, 14, 5, GILT);
    }
    if l.model == Imp {
        oval(
            &mut p.skin,
            V::new(0., 0.069, 0.093),
            V::new(0.091, 0.054, 0.074),
            l.skin * 0.92,
        );
        oval(
            &mut p.skin,
            V::new(0., 0.107, 0.16),
            V::new(0.026, 0.017, 0.018),
            l.skin,
        );
        sweep(
            &mut p.matte,
            [
                V::new(-0.046, 0.062, 0.155),
                V::new(0., 0.068, 0.168),
                V::new(0.046, 0.062, 0.155),
            ],
            [0.002, 0.005, 0.002],
            INK,
        );
    }
    if l.model == Skeleton {
        oval(
            &mut p.matte,
            V::new(0., 0.064, 0.074),
            V::new(0.083, 0.053, 0.068),
            l.skin,
        );
        oval(
            &mut p.matte,
            V::new(0., 0.087, 0.139),
            V::new(0.016, 0.023, 0.009),
            INK,
        );
        for k in -3..=3 {
            let x = k as f32 * 0.016;
            p.matte.prism(
                V::new(x, 0.026, 0.132),
                V::new(x, 0.061, 0.132),
                0.006,
                0.009,
                5,
                BONE,
                0.,
            );
        }
    }
    if l.model == Salamander {
        // Flatten the paired jaw plates into a broad, tapered reptile muzzle.
        oval(
            &mut p.skin,
            V::new(0., 0.114, 0.195),
            V::new(0.092, 0.061, 0.162),
            l.skin,
        );
        oval(
            &mut p.matte,
            V::new(0., 0.051, 0.186),
            V::new(0.084, 0.042, 0.157),
            l.trim,
        );
        sweep(
            &mut p.skin,
            [
                V::Y * 0.148,
                V::new(0., 0.122, 0.14),
                V::new(0., 0.091, 0.331),
            ],
            [0.111, 0.081, 0.042],
            l.skin,
        );
        sweep(
            &mut p.matte,
            [
                V::Y * 0.073,
                V::new(0., 0.057, 0.14),
                V::new(0., 0.042, 0.308),
            ],
            [0.068, 0.052, 0.025],
            l.trim,
        );
    }
    for s in [-1.0_f32, 1.] {
        let v = |x, y, z| V::new(x * s, y, z);
        match l.model {
            DarkElf | Goblin | Fairy | Drider if !matches!(wear,Headwear::Equipment(kind) if kind.covers_ears()) =>
            {
                let x = if l.model == Goblin { 0.33 } else { 0.237 };
                let tip = v(x, 0.224, -0.053);
                claw(
                    &mut p.skin,
                    v(0.088, 0.13, 0.0),
                    v(0.164, 0.154, -0.014),
                    tip,
                    0.047,
                    l.skin,
                );
                claw(
                    &mut p.matte,
                    v(0.124, 0.139, 0.031),
                    v(0.161, 0.16, 0.025),
                    tip,
                    0.02,
                    l.skin * 0.69,
                );
                if l.model == Drider {
                    p.gold
                        .torus(v(0.151, 0.11, 0.), V::Z, 0.029, 0.006, 12, 4, GILT);
                }
                if l.model == Fairy && uncovered {
                    let center = v(0.122, 0.242, 0.018);
                    for k in 0..6 {
                        let a = k as f32 * TAU / 6.;
                        oval(
                            &mut p.satin,
                            center + v(0., a.sin(), a.cos()) * 0.028,
                            V::splat(0.019),
                            BONE,
                        );
                    }
                    oval(
                        &mut p.gold,
                        center + v(0.015, 0., 0.),
                        V::splat(0.018),
                        GILT,
                    );
                }
                if l.model == Goblin {
                    oval(
                        &mut p.satin,
                        v(0.049, 0.144, 0.111),
                        V::new(0.041, 0.026, 0.018),
                        V::new(1., 0.9, 0.51),
                    );
                    oval(
                        &mut p.chitin,
                        v(0.041, 0.143, 0.128),
                        V::new(0.009, 0.014, 0.005),
                        INK,
                    );
                    claw(
                        &mut p.skin,
                        v(0.009, 0.156, 0.13),
                        v(0.056, 0.177, 0.119),
                        v(0.112, 0.183, 0.054),
                        0.017,
                        l.skin * 0.67,
                    );
                    claw(
                        &mut p.matte,
                        v(0.055, 0.052, 0.111),
                        v(0.059, 0.075, 0.136),
                        v(0.045, 0.093, 0.134),
                        0.013,
                        BONE,
                    );
                    p.gold
                        .torus(v(0.155, 0.109, 0.006), V::Z, 0.025, 0.005, 12, 4, GILT);
                }
                if l.model == Goblin && s > 0. {
                    claw(
                        &mut p.skin,
                        v(0., 0.128, 0.117),
                        v(0., 0.105, 0.234),
                        v(0., 0.073, 0.225),
                        0.027,
                        l.skin,
                    );
                }
            }
            HornedReaper | BileDemon if uncovered => {
                let heavy = l.model == BileDemon;
                let tip = if heavy {
                    v(0.329, 0.344, 0.056)
                } else {
                    v(if l.v.woman { 0.419 } else { 0.486 }, 0.368, -0.069)
                };
                sweep(
                    &mut p.chitin,
                    [
                        v(0.083, 0.197, 0.),
                        v(0.193, 0.219, 0.0),
                        v(0.305, 0.248, 0.0),
                        tip,
                    ],
                    if heavy || l.v.woman {
                        [0.067, 0.052, 0.037, 0.003]
                    } else {
                        [0.085, 0.067, 0.043, 0.002]
                    },
                    if heavy {
                        BONE
                    } else {
                        V::new(0.924, 0.666, 0.399)
                    },
                );
                p.gold
                    .torus(v(0.178, 0.216, 0.0), V::X, 0.055, 0.009, 14, 5, GILT);
                if heavy {
                    claw(
                        &mut p.chitin,
                        v(0.074, 0.045, 0.125),
                        v(0.127, 0.052, 0.192),
                        v(0.114, 0.149, 0.183),
                        0.034,
                        BONE,
                    );
                    oval(
                        &mut p.skin,
                        v(0.046, 0.116, 0.15),
                        V::new(0.068, 0.052, 0.049),
                        l.skin * 0.85,
                    );
                    oval(
                        &mut p.matte,
                        v(0.035, 0.115, 0.195),
                        V::new(0.016, 0.013, 0.007),
                        INK,
                    );
                } else {
                    // A low supraorbital ridge frames the recessed ember eye.
                    let r = if l.v.woman { 0.009 } else { 0.018 };
                    let eye = v(0.049, 0.146, 0.118);
                    if !l.v.woman {
                        claw(
                            &mut p.skin,
                            v(0.012, 0.155, 0.124),
                            v(0.066, 0.185, 0.102),
                            v(0.124, 0.212, 0.041),
                            r,
                            l.skin * 0.87,
                        );
                    }
                    oval(&mut p.matte, eye, V::new(0.032, 0.018, 0.012), INK);
                    oval(
                        &mut p.glow,
                        eye + V::Z * 0.011,
                        V::new(0.018, 0.009, 0.006),
                        GILT,
                    );
                    oval(
                        &mut p.chitin,
                        eye + V::Z * 0.017,
                        V::new(0.003, 0.009, 0.002),
                        INK,
                    );
                    if l.v.woman {
                        p.gold
                            .torus(v(0.13, 0.089, 0.026), V::Z, 0.039, 0.006, 14, 5, GILT);
                        for i in 0..5 {
                            let t = i as f32 / 4.;
                            claw(
                                &mut p.matte,
                                v(0.067, 0.264, -0.024),
                                v(0.154 + t * 0.034, 0.25 - t * 0.136, -0.116),
                                v(0.197, 0.068 - t * 0.32, -0.253),
                                0.044,
                                hair_color(l) * (1. + t * 0.37),
                            );
                        }
                    }
                    if !l.v.woman {
                        oval(
                            &mut p.skin,
                            v(0.038, 0.062, 0.088),
                            V::new(0.067, 0.069, 0.056),
                            l.skin * 0.83,
                        );
                        oval(
                            &mut p.matte,
                            v(0.026, 0.074, 0.143),
                            V::new(0.043, 0.028, 0.015),
                            INK,
                        );
                        for i in 0..4 {
                            let x = 0.008 + i as f32 * 0.014;
                            let depth = 0.159 - 2.9 * x * x;
                            let root = 0.092 + 0.13 * x;
                            p.matte.prism(
                                v(x, root, depth),
                                v(x, root - 0.023 - 0.23 * x, depth + 0.003),
                                0.007,
                                0.001,
                                5,
                                BONE,
                                0.,
                            );
                            p.matte.prism(
                                v(x, 0.056, depth),
                                v(x, 0.07, depth + 0.003),
                                0.006,
                                0.001,
                                5,
                                BONE,
                                0.,
                            );
                        }
                    }
                    oval(
                        &mut p.skin,
                        v(0.041, 0.184, 0.098),
                        V::new(0.035, 0.018, 0.012),
                        l.skin,
                    );
                    for k in 0..5 {
                        let t = k as f32 / 5.;
                        p.chitin.torus(
                            v(0.21 + t * 0.17, 0.223 + t * 0.066, -0.015 * t),
                            v(1., 0.26, -0.13),
                            0.049 - 0.028 * t,
                            0.005,
                            12,
                            4,
                            l.trim * 0.64,
                        );
                    }
                }
            }
            Skeleton => oval(
                &mut p.matte,
                v(0.051, 0.15, 0.106),
                V::new(0.046, 0.049, 0.026),
                INK,
            ),
            Imp => {
                let z = if uncovered { 0.14 } else { 0.097 };
                oval(
                    &mut p.chitin,
                    v(0.078, 0.15, z),
                    V::new(0.071, 0.046, 0.035),
                    INK,
                );
                oval(
                    &mut p.satin,
                    v(0.066, 0.165, z + 0.033),
                    V::new(0.016, 0.006, 0.004),
                    BONE,
                );
                sweep(
                    &mut p.skin,
                    [
                        v(0.017, 0.134, z + 0.016),
                        v(0.074, 0.101, z + 0.008),
                        v(0.145, 0.133, z - 0.014),
                    ],
                    [0.005, 0.012, 0.005],
                    l.skin * 0.69,
                );
                if uncovered {
                    claw(
                        &mut p.skin,
                        v(0.134, 0.123, 0.),
                        v(0.172, 0.129, 0.),
                        v(0.194, 0.17, -0.043),
                        0.029,
                        l.skin,
                    );
                }
                p.gold.torus(
                    v(if uncovered { 0.153 } else { 0.12 }, 0.093, 0.013),
                    V::Z,
                    0.023,
                    0.005,
                    10,
                    4,
                    GILT,
                );
            }
            Salamander => {
                gaze(p, v(0.087, 0.172, 0.084), 0.034, GILT);
                sweep(
                    &mut p.skin,
                    [
                        v(0.112, 0.176, 0.032),
                        v(0.095, 0.211, 0.081),
                        v(0.056, 0.174, 0.16),
                    ],
                    [0.019, 0.026, 0.01],
                    l.skin * 0.83,
                );
                sweep(
                    &mut p.matte,
                    [
                        v(0.105, 0.087, 0.057),
                        v(0.089, 0.084, 0.203),
                        v(0.058, 0.077, 0.305),
                        v(0., 0.074, 0.353),
                    ],
                    [0.009, 0.008, 0.006, 0.004],
                    INK,
                );
                for k in 0..5 {
                    let t = k as f32 / 5.;
                    oval(
                        &mut p.skin,
                        v(0.078 - 0.026 * t, 0.136, 0.17 + 0.132 * t),
                        V::splat(0.012 - 0.005 * t),
                        l.skin * 0.71,
                    );
                }
                oval(&mut p.matte, v(0.028, 0.114, 0.341), V::splat(0.009), INK);
            }
            DarkAngel if uncovered => claw(
                &mut p.gold,
                v(0., 0.191, 0.139),
                v(0.101, 0.189, 0.109),
                v(0.131, 0.183, -0.032),
                0.014,
                GILT,
            ),
            _ => {}
        }
    }
    custom
}

pub(super) fn native_bones(l: &Look) -> bool {
    l.model == Skeleton
        && l.wardrobe == Wardrobe::Native
        && l.equipment.body.is_none()
        && l.equipment.shirt.is_none()
        && l.equipment.back.is_none()
}
pub(super) fn pelvis(p: &mut Parts, l: &Look) {
    for s in [-1., 1.] {
        oval(
            &mut p.matte,
            V::new(0.075 * s, 0.02, 0.),
            V::new(0.089, 0.087, 0.065),
            l.skin,
        );
        p.matte.torus(
            V::new(s * 0.057, -0.036, 0.031),
            V::Z,
            0.044,
            0.016,
            12,
            6,
            l.skin,
        );
    }
}
pub(super) fn ribs(p: &mut Parts, l: &Look) {
    for k in 0..13 {
        let t = k as f32 / 12.;
        oval(
            &mut p.matte,
            V::new(0., t * 0.5, -0.047 * (PI * t).sin()),
            V::new(0.038, 0.026, 0.041),
            l.skin * (0.92 + 0.08 * (k % 2) as f32),
        );
    }
    for s in [-1., 1.] {
        sweep(
            &mut p.matte,
            [
                V::Y * 0.43,
                V::new(0.11 * s, 0.472, 0.027),
                V::new(0.218 * s, 0.453, 0.),
            ],
            [0.025, 0.021, 0.031],
            l.skin,
        );
        for k in 0..7 {
            let t = k as f32 / 6.;
            let y = 0.167 + t * 0.247;
            let r = 0.143 + 0.042 * (PI * t).sin();
            let path: [V; 10] = std::array::from_fn(|i| {
                let a = i as f32 * PI / 9.;
                V::new(
                    s * r * a.sin(),
                    y - 0.029 * a.sin(),
                    -0.046 * a.cos() + 0.061 * (a * 0.5).sin(),
                )
            });
            sweep(&mut p.matte, path, [0.014; 10], l.skin);
        }
    }
    sweep(
        &mut p.matte,
        [
            V::new(0., 0.16, 0.105),
            V::new(0., 0.37, 0.102),
            V::new(0., 0.44, 0.085),
        ],
        [0.012, 0.025, 0.023],
        l.skin,
    );
}
fn bone(p: &mut Parts, end: V, r: f32, twin: bool, c: V) {
    for k in 0..if twin { 2 } else { 1 } {
        let shift = if twin {
            V::X * (k as f32 - 0.5) * r * 1.51
        } else {
            V::ZERO
        };
        sweep(
            &mut p.matte,
            [shift, shift + end * 0.18, shift + end * 0.72, shift + end],
            [r * 1.5, r * 0.79, r * 0.63, r * 1.32],
            c,
        );
        for a in [shift, shift + end] {
            oval(&mut p.matte, a, V::splat(r * 1.31), c);
        }
    }
}
pub(super) fn limbs(kit: &mut Kit, l: &Look, b: HumanoidBody, hips: Entity, torso: Entity) {
    for (s, a, f, h, u, k, t) in [
        (1., J::ArmL, J::ForeL, J::HandL, J::LegL, J::ShinL, J::FootL),
        (
            -1.,
            J::ArmR,
            J::ForeR,
            J::HandR,
            J::LegR,
            J::ShinR,
            J::FootR,
        ),
    ] {
        let arm = kit.joint(a, torso, b.shoulder(s), "humerus", |p| {
            bone(p, b.elbow(), 0.028, false, l.skin)
        });
        let fore = kit.joint(f, arm, b.elbow(), "radius", |p| {
            bone(p, b.hand, 0.017, true, l.skin)
        });
        let grip = kit.joint(h, fore, b.hand, &format!("digits{s}"), |p| {
            for i in 0..4 {
                let z = (i as f32 - 1.5) * 0.022;
                sweep(
                    &mut p.matte,
                    [
                        V::ZERO,
                        V::new(0.031 * s, -0.039, z),
                        V::new(0.013 * s, -0.095, z),
                        V::new(-0.02 * s, -0.083, z),
                    ],
                    [0.014, 0.012, 0.01, 0.007],
                    l.skin,
                );
            }
        });
        if s > 0. {
            super::shield::mount(kit, grip, s, l);
        }
        let thigh = kit.joint(u, hips, b.leg_root(s), "femur", |p| {
            bone(p, b.knee(), 0.036, false, l.skin)
        });
        let shin = kit.joint(k, thigh, b.knee(), "tibia", |p| {
            bone(p, b.ankle(), 0.021, true, l.skin)
        });
        kit.joint(t, shin, b.ankle(), "toes", |p| {
            for i in 0..5 {
                let x = (i as f32 - 2.) * 0.022;
                sweep(
                    &mut p.matte,
                    [
                        V::ZERO,
                        V::new(x, -0.037, 0.074),
                        V::new(x, -0.042, 0.149 - x.abs() * 0.5),
                    ],
                    [0.028, 0.013, 0.009],
                    l.skin,
                );
            }
        });
    }
}
/// Stepped sandstone scales separated by inset metallic seams.
pub(super) fn runic_guard(p: &mut Parts, l: &Look, span: f32, width: f32) {
    p.accent = Some(Accent::Violet);
    for i in 0..3 {
        let t = i as f32 / 3.;
        let r = width * (1. - 0.17 * t);
        let at = V::Y * (-span * (t + 0.16));
        cut_stone(
            &mut p.stone,
            at,
            V::new(r, span * 0.158, r),
            l.skin * (0.83 + 0.23 * t),
            82 + i,
        );
        let band = at - V::Y * span * 0.134;
        p.gold.torus(band, V::Y, r * 1.12, 0.013, 8, 4, GILT * 0.77);
        for side in [-1., 1.] {
            let a = at + V::new(0., -0.021, r + 0.006);
            let b = at + V::new(0.058 * side, 0.026, r + 0.006);
            p.gold.prism(a, b, 0.012, 0.009, 4, GILT, 0.);
            p.glow.prism(
                a + V::Z * 0.009,
                b + V::Z * 0.009,
                0.005,
                0.003,
                4,
                V::ONE,
                0.,
            );
        }
    }
}
pub(super) fn stone_face(p: &mut Parts, l: &Look) {
    // Keep the head socket for aim and attachments. The core is the only face.
    for (k, y, width) in [(91, 0.005, 0.181), (92, 0.061, 0.121)] {
        cut_stone(
            &mut p.stone,
            V::Y * y,
            V::new(width, 0.04, 0.132),
            l.skin,
            k,
        );
    }
    p.gold
        .prism(V::Y * 0.028, V::Y * 0.047, 0.166, 0.169, 8, GILT, 0.);
}

fn cut_stone(b: &mut Builder, center: V, half: V, tint: V, key: u64) {
    b.slab(center, half, Quat::IDENTITY, key, 0.06, &|dir, at| {
        let vein = (at.x * 37. + at.z * 21. + at.y * 53. + key as f32).sin();
        tint * (0.91 + dir.y * 0.09 + vein * 0.056)
    });
}

pub(super) fn horn_weights(kit: &mut Kit, head: Entity, l: &Look, wear: Headwear) {
    if l.model != BileDemon || !matches!(wear, Headwear::Bare | Headwear::HoodDown(_)) {
        return;
    }
    let scale = if l.v.woman { 1.1 } else { 1.14 };
    for (side, j) in [(1., J::FlailL), (-1., J::FlailR)] {
        let pivot = V::new(0.29 * side, 0.146, 0.) * scale + V::Y * 0.08;
        kit.joint(j, head, pivot, "horn-weight", |p| {
            for k in 0..5 {
                p.metal.torus(
                    -V::Y * (0.011 + 0.035 * k as f32),
                    if k % 2 == 0 { V::Z } else { V::X },
                    0.022,
                    0.007,
                    12,
                    5,
                    STEEL * 0.66,
                );
            }
            let center = -V::Y * 0.218;
            oval(&mut p.metal, center, V::splat(0.071), STEEL * 0.41);
            p.gold.torus(center, V::Y, 0.07, 0.007, 12, 4, GILT * 0.68);
            for i in 0..9 {
                let t = i as f32 * 2.4;
                let d = V::new(t.cos(), 0.69 - i as f32 * 0.27, t.sin()).normalize();
                p.metal.prism(
                    center + d * 0.052,
                    center + d * 0.117,
                    0.026,
                    0.002,
                    5,
                    STEEL,
                    t,
                );
            }
        });
    }
}

pub(super) fn extras(kit: &mut Kit, l: &Look, hips: Entity, torso: Entity) {
    match l.model {
        DarkAngel | Fairy => wings(kit, torso, l, V::new(0.115, 0.383, -0.085)),
        Drider => arthropods::drider::spawn(kit, hips, l),
        Salamander => {
            let bend = V::new(0.052, -0.36, -0.726);
            let tail = kit.joint(J::Tail, hips, V::new(0., 0.018, -0.094), "tail", |p| {
                sweep(
                    &mut p.skin,
                    [V::ZERO, V::new(0.02, -0.139, -0.341), bend],
                    [0.153, 0.123, 0.081],
                    l.skin,
                );
                for k in 0..9 {
                    let t = k as f32 / 9.;
                    let a = V::new(0.03, -0.33 * t, -0.74 * t);
                    claw(
                        &mut p.skin,
                        a,
                        a + V::Y * 0.097,
                        a + V::new(0., 0.206 - 0.105 * t, -0.097),
                        0.048,
                        l.cloth,
                    );
                }
            });
            kit.joint(J::TailTip, tail, bend, "tail-tip", |p| {
                oval(&mut p.skin, V::ZERO, V::splat(0.082), l.skin);
                sweep(
                    &mut p.skin,
                    [
                        V::ZERO,
                        V::new(-0.018, -0.038, -0.26),
                        V::new(-0.077, 0.009, -0.54),
                        V::new(-0.155, 0.129, -0.793),
                    ],
                    [0.081, 0.067, 0.041, 0.003],
                    l.skin,
                );
                for i in 0..7 {
                    let t = i as f32 / 7.;
                    let root = V::new(-0.085 * t * t, -0.013, -0.57 * t);
                    claw(
                        &mut p.skin,
                        root,
                        root + V::Y * 0.062,
                        root + V::new(0., 0.14 - 0.079 * t, -0.078),
                        0.026,
                        l.cloth,
                    );
                }
            });
        }
        Imp if l.wardrobe == Wardrobe::Native && l.equipment.back.is_none() => {
            kit.attach(
                torso,
                Transform::from_xyz(0., 0.236, -0.213),
                "miner-pack",
                |p| {
                    let leather = l
                        .livery
                        .and_then(|f| f.leather)
                        .map_or(LEATHER, insignia::rgb);
                    oval(&mut p.matte, V::ZERO, V::new(0.217, 0.27, 0.166), leather);
                    for s in [-1., 1.] {
                        sweep(
                            &mut p.matte,
                            [
                                V::new(0.087 * s, -0.167, -0.12),
                                V::new(0.14 * s, 0., -0.13),
                                V::new(0.124 * s, 0.235, 0.),
                                V::new(0.122 * s, 0.206, 0.185),
                            ],
                            [0.022, 0.019, 0.025, 0.024],
                            leather * 0.62,
                        );
                    }
                    p.metal
                        .torus(V::new(0., 0.19, -0.018), V::Y, 0.126, 0.015, 15, 5, GILT);
                    for k in 0..6 {
                        let a = k as f32 * TAU / 6.;
                        feather(
                            p,
                            V::new(a.cos() * 0.08, 0.237, a.sin() * 0.075),
                            V::new(a.cos(), 0., a.sin()),
                            0.145,
                            0.117,
                            leather * 1.29,
                        );
                    }
                },
            );
        }
        MagicColossus => kit.attach(
            torso,
            Transform::from_xyz(0., 0.32, 0.154),
            "keystone",
            |p| {
                p.accent = Some(Accent::Violet);
                // Stepped shoulder caps and inlaid luminous seams flank the core.
                for s in [-1.0_f32, 1.] {
                    for k in 0..3 {
                        let t = k as f32;
                        let c = V::new(s * (0.329 + t * 0.027), 0.233 - t * 0.077, -0.15);
                        let r = 0.13 + t * 0.015;
                        cut_stone(
                            &mut p.stone,
                            c,
                            V::new(r, 0.05, r * 1.32),
                            l.skin * (1.05 - t * 0.1),
                            10 + k,
                        );
                        p.gold
                            .torus(c - V::Y * 0.033, V::Y, r * 1.32, 0.016, 8, 4, GILT);
                    }
                    let line = [
                        V::new(s * 0.099, 0.087, 0.059),
                        V::new(s * 0.195, 0.171, 0.047),
                        V::new(s * 0.27, 0.171, 0.05),
                    ];
                    sweep(&mut p.gold, line, [0.031, 0.028, 0.023], GILT * 0.74);
                    sweep(
                        &mut p.glow,
                        line.map(|v| v + V::Z * 0.024),
                        [0.011, 0.01, 0.009],
                        V::ONE,
                    );
                }
                for i in 0..8 {
                    let a = TAU * i as f32 / 8.;
                    let d = V::new(a.cos(), a.sin(), 0.);
                    cut_stone(
                        &mut p.stone,
                        d * 0.147,
                        V::new(0.064, 0.061, 0.074),
                        l.skin,
                        i,
                    );
                    p.gold.prism(
                        d * 0.102 + V::Z * 0.058,
                        d * 0.166 + V::Z * 0.08,
                        0.017,
                        0.019,
                        4,
                        GILT,
                        a,
                    );
                }
                p.glow
                    .torus(V::Z * 0.066, V::Z, 0.108, 0.009, 22, 5, V::ONE);
                for s in [-1., 1.] {
                    p.glow.prism(
                        V::Z * 0.089,
                        V::Z * 0.089 + V::Y * s * 0.092,
                        0.069,
                        0.002,
                        5,
                        V::ONE,
                        0.,
                    );
                }
            },
        ),
        _ => {}
    }
}
pub(super) fn hound(kit: &mut Kit, body: Entity, l: &Look) {
    for (s, j, k) in [(1., J::Head, J::Jaw), (-1., J::SecondHead, J::SecondJaw)] {
        let v = |x, y, z| V::new(x * s, y, z);
        let at = v(0.186, 0.252, 0.439);
        kit.attach(body, Transform::IDENTITY, &format!("ruff{s}"), |p| {
            sweep(
                &mut p.skin,
                [v(0.07, 0.029, 0.25), v(0.135, 0.163, 0.34), at],
                [0.165, 0.149, 0.124],
                l.skin,
            );
            // Hackles sweep into the withers. Separate tips fan along each cheek.
            for i in 0..8 {
                let t = i as f32 / 7.;
                let root = v(0.189 + 0.067 * (t * PI).sin(), 0.259 - 0.229 * t, 0.39);
                let reach = if l.v.woman { 0.133 } else { 0.193 };
                claw(
                    &mut p.skin,
                    root,
                    root + v(0.084, 0.017, -reach * 0.47),
                    root + v(0.079, -0.063 - t * 0.071, -reach),
                    0.051,
                    l.skin.lerp(l.cloth, 0.22 + 0.36 * t),
                );
            }
            for i in 0..6 {
                let a = v(0.121 + 0.021 * i as f32, 0.178, 0.318);
                claw(
                    &mut p.skin,
                    a,
                    a + V::Y * 0.119,
                    a + v(0.041, 0.143, -0.18),
                    0.055,
                    l.cloth,
                );
            }
        });
        let skull = kit.joint(j, body, at, &format!("muzzle{s}"), |p| {
            oval(&mut p.skin, V::ZERO, V::new(0.161, 0.157, 0.164), l.skin);
            sweep(
                &mut p.skin,
                [V::ZERO, v(0.018, -0.008, 0.159), v(0.041, -0.021, 0.322)],
                [0.119, 0.082, 0.06],
                l.skin,
            );
            oval(
                &mut p.chitin,
                v(0.041, -0.008, 0.317),
                V::new(0.072, 0.047, 0.038),
                INK,
            );
            for sign in [-1., 1.] {
                let a = V::X * sign;
                claw(
                    &mut p.skin,
                    a * 0.086 + V::Y * 0.087,
                    a * 0.115 + V::Y * 0.217,
                    a * 0.134 + V::Y * 0.263 - V::Z * 0.05,
                    0.065,
                    l.cloth,
                );
                // Angular brow, inner ear and whisker pad give each head a canine profile.
                claw(
                    &mut p.matte,
                    a * 0.084 + V::new(0., 0.119, 0.043),
                    a * 0.11 + V::new(0., 0.166, 0.038),
                    a * 0.129 + V::new(0., 0.231, -0.016),
                    0.037,
                    l.skin * 0.78,
                );
                let eye = a * 0.085 + V::new(0., 0.043, 0.12);
                gaze(p, eye, 0.034, l.trim);
                p.accent = Some(Accent::Ember);
                oval(
                    &mut p.glow,
                    eye + a * 0.007 + V::Z * 0.025,
                    V::new(0.019, 0.011, 0.009),
                    V::ONE,
                );
                claw(
                    &mut p.skin,
                    a * 0.036 + V::new(0., 0.065, 0.139),
                    a * 0.093 + V::new(0., 0.098, 0.114),
                    a * 0.167 + V::new(0., 0.124, 0.032),
                    0.032,
                    l.cloth,
                );
                oval(
                    &mut p.skin,
                    a * 0.036 + v(0.038, -0.042, 0.268),
                    V::new(0.048, 0.042, 0.058),
                    l.skin * 0.84,
                );
                for i in 0..3 {
                    let at = a * 0.059 + v(0.021, -0.073, 0.114 + 0.029 * i as f32);
                    claw(
                        &mut p.matte,
                        at,
                        at - V::Y * 0.022,
                        at - V::Y * 0.041,
                        0.012,
                        BONE,
                    );
                }
                claw(
                    &mut p.matte,
                    a * 0.056 + v(0.026, -0.055, 0.231),
                    a * 0.056 + v(0.026, -0.101, 0.238),
                    a * 0.054 + v(0.026, -0.144, 0.209),
                    0.02,
                    BONE,
                );
            }
        });
        kit.joint(
            k,
            skull,
            V::new(0., -0.071, 0.04),
            &format!("jaw{s}"),
            |p| {
                sweep(
                    &mut p.skin,
                    [V::ZERO, v(0.023, -0.076, 0.134), v(0.043, -0.083, 0.243)],
                    [0.079, 0.05, 0.037],
                    l.cloth,
                );
                for sign in [-1., 1.] {
                    let a = v(0.04, -0.071, 0.197) + V::X * 0.032 * sign;
                    claw(
                        &mut p.matte,
                        a,
                        a + V::Y * 0.048,
                        a + V::Y * 0.075 - V::Z * 0.011,
                        0.016,
                        BONE,
                    );
                }
            },
        );
    }
}
