//! Modular surfaces mounted to the shared rig. Forward is +Z.
use super::super::outfit::HornAdornment;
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
    gaze_toward(p, at, V::Z, r, color);
}
/// Aim the same socket, iris and highlight along an authored face direction.
fn gaze_toward(p: &mut Parts, at: V, normal: V, r: f32, color: V) {
    let rotation = Quat::from_rotation_arc(V::Z, normal);
    if normal == V::Z {
        oval(&mut p.chitin, at, V::new(1., 0.88, 0.76) * r, INK);
    } else {
        p.chitin.blob_shaped(
            V::ZERO,
            V::new(1., 0.88, 0.76) * r,
            7,
            0.,
            |point| at + rotation * point,
            &|_, _| INK,
        );
    }
    oval(
        &mut p.satin,
        at + normal * r * 0.34,
        V::splat(r * 0.61),
        color,
    );
    oval(
        &mut p.satin,
        at + rotation * V::new(-0.24, 0.26, 0.87) * r,
        V::splat(r * 0.13),
        V::ONE,
    );
}
/// Seat a directional socket in the actual emitted shell instead of assuming
/// that the facial dimensions match a particular head recipe.
fn shell_gaze(p: &mut Parts, origin: V, normal: V, r: f32, color: V) {
    if let Some(surface) = p.chitin.outer_surface(origin, normal) {
        gaze_toward(p, surface - normal * r * 0.34, normal, r, color);
    }
}
#[test]
fn shell_gaze_seats_the_socket_in_the_emitted_surface() {
    use super::test_support::front_ray_depth;

    for radii in [V::new(0.241, 0.16, 0.232), V::new(0.19, 0.22, 0.30)] {
        for side in [-1., 1.] {
            let mut p = Parts::default();
            let origin = V::new(0., 0.04, 0.016);
            let normal = V::new(side * 0.62, 0.21, 0.76).normalize();
            oval(&mut p.chitin, origin, radii, BONE);
            let surface: Vec<_> = p.chitin.surface_triangles().collect();
            let right = V::Y.cross(normal).normalize();
            let up = normal.cross(right);
            let project = |v: V| V::new(v.dot(right), v.dot(up), v.dot(normal));
            let projected: Vec<_> = surface.iter().map(|tri| tri.map(project)).collect();
            shell_gaze(&mut p, origin, normal, 0.053, GILT);
            let mut seated = 0;
            let mut exposed = 0;
            for tri in p.chitin.surface_triangles().skip(surface.len()) {
                for point in tri.map(project) {
                    let shell = projected
                        .iter()
                        .filter_map(|&tri| front_ray_depth(tri, point.truncate()))
                        .fold(f32::NEG_INFINITY, f32::max);
                    if point.z < shell - 0.001 {
                        seated += 1;
                    } else if point.z > shell + 0.001 && shell.is_finite() {
                        exposed += 1;
                    }
                }
            }
            assert!(
                seated > 20 && exposed > 20,
                "socket must straddle its shell"
            );
            assert!(p.satin.surface_triangles().count() > 0);
        }
    }
}

mod arthropods;
pub(super) use arthropods::arthropod;
pub(super) use arthropods::drider::drider_harness;
/// The articulated support for each feather fan, in its owning wing's frame.
fn angel_wing_profile(side: f32, outer: bool) -> ([V; 4], [f32; 4]) {
    let v = |x, y, z| V::new(x * side, y, z);
    if outer {
        (
            [
                V::ZERO,
                v(0.159, -0.056, -0.014),
                v(0.298, -0.212, -0.035),
                v(0.403, -0.446, -0.061),
            ],
            [0.048, 0.044, 0.035, 0.007],
        )
    } else {
        (
            [
                V::ZERO,
                v(0.154, 0.143, -0.043),
                v(0.324, 0.472, -0.088),
                v(0.454, 0.536, -0.121),
            ],
            [0.062, 0.065, 0.054, 0.04],
        )
    }
}
fn angel_wing_support(b: &mut Builder, side: f32, outer: bool, color: V) {
    let (path, radii) = angel_wing_profile(side, outer);
    sweep(b, path, radii, color);
}
fn wings(kit: &mut Kit, parent: Entity, l: &Look, at: V) {
    for (side, root, tip) in [(1_f32, J::WingL, J::WingTipL), (-1., J::WingR, J::WingTipR)] {
        let v = |x, y, z| V::new(side * x, y, z);
        let shoulder = v(at.x, at.y, at.z);
        if l.model == DarkAngel {
            let mantle = INK.lerp(V::new(0.26, 0.149, 0.218), 0.61);
            let wrist = v(0.454, 0.536, -0.121);
            let arm = kit.joint(root, parent, shoulder, &format!("mantle{side}"), |p| {
                angel_wing_support(&mut p.matte, side, false, mantle);
                plumage(p, l, side, V::ZERO, 0..7);
            });
            kit.joint(tip, arm, wrist, &format!("primaries{side}"), |p| {
                angel_wing_support(&mut p.matte, side, true, mantle);
                plumage(p, l, side, wrist, 7..14);
                // Narrow swept quills break the rounded contour over the wrist.
                for (k, reach) in [0.32, 0.49, 0.615].into_iter().enumerate() {
                    let drop = k as f32 * 0.137;
                    let color = INK.lerp(V::new(0.31, 0.215, 0.27), 0.54 - 0.094 * k as f32);
                    sweep(
                        &mut p.satin,
                        [
                            v(0.02, 0.009 - drop * 0.28, 0.023),
                            v(reach * 0.39, 0.025 - drop * 0.33, 0.032),
                            v(reach * 0.76, -0.021 - drop * 0.68, 0.017),
                            v(reach, -0.117 - drop, -0.018),
                        ],
                        [0.033, 0.042, 0.025, 0.002],
                        color,
                    );
                }
                claw(
                    &mut p.chitin,
                    v(0.036, 0.01, 0.),
                    v(-0.104, 0.087, 0.035),
                    v(-0.107, -0.073, 0.052),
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
    let outer = range.start >= 7;
    debug_assert!(range.end <= if outer { 14 } else { 7 });
    let offset = if outer {
        v(0.454, 0.536, -0.121)
    } else {
        V::ZERO
    } - pivot;
    let (path, radii) = angel_wing_profile(side, outer);
    let support = p
        .matte
        .tube_centerline(&path.map(|point| point + offset), &radii.map(Vec2::splat));
    for i in range {
        let seed = i as u32;
        let t = i as f32 / 13.;
        let u = if outer { (t - 0.5) * 2. } else { t * 2. };
        // Anchor each shaft on its own side of the wrist. Stagger the
        // coverts so the primaries slip behind them as the wing folds.
        let at = if outer {
            v(
                0.454 + 0.403 * u,
                0.536 - 0.446 * u.powf(1.68),
                -0.121 - 0.061 * u,
            )
        } else {
            v(0.05 + 0.404 * u, 0.043 + 0.493 * u, -0.014 - 0.107 * u)
        };
        for row in 0..4 {
            let layer = row as f32 / 3.;
            let base = at - pivot
                + v(
                    -0.026 * layer,
                    0.019 * layer,
                    0.16 * layer - 0.061 + 0.012 * t,
                );
            // The longest flight feather sits inside the leading edge.
            // Its neighbours break off in steps, exposing the hooked tip.
            let trailing = [
                -0.35, -0.44, -0.58, -0.48, -0.75, -0.67, -0.85, -0.72, -0.98, -0.87, -1.09, -1.28,
                -1.02, -0.76,
            ][i];
            let length = (at.y - trailing)
                * [1., 0.73, 0.49, 0.25][row as usize]
                * (1. - 0.065 * layer * rand(90 + row as u64, seed));
            let width = (0.098 - 0.031 * layer) * (0.95 + 0.09 * rand(24, seed));
            let reach = if outer {
                0.224 + 0.227 * layer - 0.083 * u
            } else {
                0.016 + 0.121 * u + layer * 0.084
            };
            // Move only the attachment and its neck; keep the staggered,
            // hooked outer shaft and its original trailing silhouette.
            let root = feather_parts::root_on_tube(&support, base);
            let shift = root - base;
            let join = (0.25 + shift.length() / length).clamp(0.25, 0.68);
            let curve = |f: f32| {
                let hook = if outer { 0.33 } else { 0.074 };
                let bend = hook * (1. - layer) * (0.24 + 0.76 * u);
                base + v(
                    reach * f + bend * (PI * f).sin() - 0.122 * u * f.powi(3) * (1. - layer),
                    -length * f,
                    -0.108 * f + 0.049 * (PI * f).sin(),
                ) + shift * (1.0 - ease((f / join).clamp(0.0, 1.0)))
            };
            let dark = INK.lerp(l.cloth, 0.18 + 0.16 * layer);
            let hue = dark.lerp(V::new(0.27, 0.231, 0.334), 0.49 * layer)
                * (0.86 + 0.35 * rand(38, seed));
            let tint =
                |f: f32| hue.lerp(ember, (1. - 0.84 * layer) * f.powi(3) * (0.53 + 0.47 * t));
            // Thin, closed feather sections rather than coincident
            // front/back sheets. Retain the same edge, hooked shaft and
            // notches, with a small tapering ridge between the shared edges.
            let edge = |k: usize, sign: f32| {
                let f = k as f32 / 15.;
                let notch = match k {
                    7 | 11 | 13 if !(seed + row + u32::from(sign > 0.)).is_multiple_of(3) => 0.36,
                    _ => 1.,
                };
                let collar = 0.28 + 0.72 * ease((f / 0.18).min(1.0));
                let w = width * (0.49 + 0.76 * (PI * f).sin()) * (1. - f).sqrt() * notch * collar;
                curve(f) + v(sign * w, -w * (0.47 + 0.7 * f), -0.024 * (1. - f) * collar)
            };
            let rings: [[V; 4]; 16] = std::array::from_fn(|k| {
                let ridge = curve(k as f32 / 15.);
                let left = edge(k, -1.);
                let right = edge(k, 1.);
                let thickness = V::Z * (left.distance(ridge).min(right.distance(ridge)) * 0.065);
                [left, ridge + thickness, right, ridge - thickness]
            });
            feather_parts::closed_vane_rings(
                &mut p.matte,
                &rings,
                |k| curve(k as f32 / 15.),
                |k, face| {
                    // Keep the darker underside and the two differently
                    // coloured vanes, but let ember pigment flow to the tip.
                    let side = if face == 1 || face == 2 { 1.27 } else { 0.84 };
                    let back = if face >= 2 { 0.85 } else { 1.0 };
                    tint(k as f32 / 15.) * side * back
                },
            );
            let spine: [V; 8] = std::array::from_fn(|k| curve(k as f32 / 8.));
            let widths: [Vec2; 8] =
                std::array::from_fn(|k| Vec2::splat(0.005 - 0.00057 * k as f32));
            p.satin.tube(&spine, &widths, 5, &|_, _, f| tint(f) * 1.6);
        }
    }
}

#[test]
fn dungeon_angel_feather_insertions_enter_the_emitted_wing_support() {
    use super::test_support::front_ray_depth;

    let look = Look::of(DarkAngel, 42);
    let mut detached = Vec::new();
    for smooth in [false, true] {
        for side in [-1., 1.] {
            for outer in [false, true] {
                let pivot = if outer {
                    V::new(0.454 * side, 0.536, -0.121)
                } else {
                    V::ZERO
                };
                let mut support = Parts::default();
                support.matte.smooth = smooth;
                angel_wing_support(&mut support.matte, side, outer, INK);
                let shell: Vec<_> = support.matte.surface_triangles().collect();
                let range = if outer { 7..14 } else { 0..7 };
                for i in range {
                    let mut feathers = Parts::default();
                    feathers.matte.smooth = smooth;
                    plumage(&mut feathers, &look, side, pivot, i..i + 1);
                    let triangles: Vec<_> = feathers.matte.surface_triangles().collect();
                    assert_eq!(triangles.len(), 4 * 120);
                    for row in 0..4 {
                        // Each independently closed vane's last four faces
                        // meet at its shaft insertion in this joint frame.
                        let root = triangles[(row + 1) * 120 - 4][0];
                        let depths: Vec<_> = shell
                            .iter()
                            .filter_map(|&triangle| front_ray_depth(triangle, root.truncate()))
                            .collect();
                        let low = depths.iter().copied().fold(f32::INFINITY, f32::min);
                        let high = depths.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                        if !(low + 0.0005 <= root.z && root.z <= high - 0.0005) {
                            detached.push((smooth, side, i, row, root, low, high));
                        }
                    }
                }
            }
        }
    }
    assert!(detached.is_empty(), "detached feather roots: {detached:?}");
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

#[test]
fn dungeon_angel_curved_vanes_are_closed_without_extra_surface_strips() {
    let look = Look::of(DarkAngel, 42);
    for side in [-1., 1.] {
        for i in 0..14 {
            let mut p = Parts::default();
            plumage(&mut p, &look, side, V::ZERO, i..i + 1);
            let triangles = p.matte.surface_triangles().collect::<Vec<_>>();
            // Four vanes, each with 14 full strips, one welded tip and
            // a four-triangle root cap. Only the cap adds triangles to the
            // former duplicate front/back sheet recipe.
            assert_eq!(triangles.len(), 4 * (14 * 8 + 4 + 4));
            let mut edges = std::collections::BTreeMap::new();
            let mut volume = 0.0;
            for points in triangles {
                assert!(points.iter().all(|p| p.is_finite()));
                let [a, b, c] = points;
                volume += a.dot(b.cross(c)) / 6.0;
                let keys = points.map(|p| p.to_array().map(|x| (x * 1_000_000.).round() as i32));
                for (a, b) in [(keys[0], keys[1]), (keys[1], keys[2]), (keys[2], keys[0])] {
                    assert_ne!(a, b);
                    let (key, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                    let e = edges.entry(key).or_insert((0, 0));
                    e.0 += 1;
                    e.1 += sign;
                }
            }
            assert!(
                edges
                    .values()
                    .all(|&(count, winding)| count == 2 && winding == 0),
                "side {side}, feather {i}: open or reversed vane edge"
            );
            assert!(
                volume > 0.0,
                "side {side}, feather {i}: empty or inverted vane"
            );
        }
    }
}

#[test]
fn dungeon_angel_crest_and_recurved_flight_feathers() {
    for woman in [false, true] {
        let look = Look::preview_adjusted(DarkAngel, 7, |v| v.woman = woman);
        for side in [-1., 1.] {
            let mut p = Parts::default();
            plumage(&mut p, &look, side, V::ZERO, 11..12);
            let points = p.matte.surface_triangles().flatten().collect::<Vec<_>>();
            let tip = points.iter().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
            assert!((-1.34..-1.21).contains(&tip.y));
            assert!(points.iter().any(|v| (v.x - tip.x) * side > 0.17));
            assert!(points.iter().all(|v| v.is_finite()));
            let mut crest = Parts::default();
            plumage(&mut crest, &look, side, V::ZERO, 7..8);
            assert!(crest
                .matte
                .surface_triangles()
                .flatten()
                .any(|v| v.y > 0.53));
        }
    }
}

// A translucent cambered surface and its veins use the same parameterization.
// The hind pair tapers into long recurved streamers below the waist.
fn petal_wing(p: &mut Parts, l: &Look, side: f32, hind: bool) {
    let tip = if hind {
        V::new(side * 0.933, -0.723, -0.121)
    } else {
        V::new(side * 0.89, 0.737, -0.124)
    };
    let across = V::new(-tip.y * side, tip.x * side, 0.).normalize();
    let at = |t: f32, u: f32| {
        let swell = (PI * t).sin().max(0.).powf(0.84);
        let arch = if hind {
            0.17 * (t * PI).sin()
        } else {
            0.044 * (t * TAU).sin()
        };
        let width = if hind { 0.252 - 0.22 * t } else { 0.204 };
        tip * t + across * (arch + width * swell * u) + V::Z * (0.084 * swell * (1. - u * u))
    };
    let gold = l.trim.lerp(IVORY_WING, 0.46);
    for i in 0..26 {
        let t = i as f32 / 26.;
        let next = (i + 1) as f32 / 26.;
        for k in 0..8 {
            let u = k as f32 / 4. - 1.;
            let q = [at(t, u), at(next, u), at(next, u + 0.25), at(t, u + 0.25)];
            let glass =
                V::new(0.52, 0.888, 0.827).lerp(IVORY_WING, (t - 0.43).abs() + 0.23 * u.abs());
            if i != 0 {
                p.sheer.tri([q[0], q[2], q[3]], glass);
            }
            if i != 25 {
                p.sheer.tri([q[0], q[1], q[2]], glass);
            }
        }
        for u in [-1., 0., 1.] {
            p.satin
                .prism(at(t, u), at(next, u), 0.006, 0.005, 5, gold, 0.);
        }
    }
    for s in [-1., 1.] {
        for k in 0..4 {
            let base = 0.059 + 0.172 * k as f32;
            let path: [V; 9] = std::array::from_fn(|i| {
                let t = i as f32 / 8.;
                at(base + t * 0.284, s * (1. - (1. - t).powi(2)))
            });
            sweep(&mut p.satin, path, [0.0037; 9], gold);
            for j in 0..3 {
                let u = 0.32 + j as f32 * 0.194;
                let seat = at(base + 0.014 + u * 0.12, s * u);
                oval(
                    &mut p.satin,
                    seat,
                    V::splat(0.006 + 0.003 * j as f32),
                    IVORY_WING,
                );
            }
        }
    }
}
const IVORY_WING: V = V::new(1., 0.914, 0.713);

fn membrane_wing(p: &mut Parts, l: &Look, side: f32, hind: bool) {
    if l.model == Fairy {
        petal_wing(p, l, side, hind);
        return;
    }
    let v = |x, y, z| V::new(side * x, y, z);
    let c = if l.model == Firefly {
        V::new(1., 0.54, 0.086)
    } else {
        BONE
    };
    let dir = if hind {
        v(0.493, 0.04, -0.759)
    } else {
        v(0.874, 0.163, -0.346)
    };
    let across = v(dir.z, 0., -dir.x * side);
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
    rogue::membrane(&mut p.sheer, point(0.52, 0.), &rim, V::Y, c);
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
        p.study_ground_support = true;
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
        p.study_ground_support = true;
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
            p.study_ground_support = true;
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
/// Copper forelocks and a three-pointed beard. The plaits taper into
/// ferrules whose axes follow the locks, then open into small fanned ends.
fn giant_hair(p: &mut Parts, l: &Look, wear: Headwear) {
    // A crown covering can tuck the scalp locks without changing the
    // wearer's facial hair. Only a closed face guard conceals the beard.
    let scalp = wear.exposes_horn_mounts();
    let beard = l.v.beard && !wear.covers_face();
    if !scalp && !beard {
        return;
    }
    let copper = hair_color(l);
    let strand = |b: &mut Builder, path: &[V], widths: &[f32], seed: u64, tint: f32| {
        let radii: Vec<_> = widths.iter().map(|r| Vec2::new(*r, r * 0.82)).collect();
        b.tube(path, &radii, 9, &|n, at, t| {
            copper * (tint + 0.13 * t) * hair_sheen(at, n, seed)
        });
    };
    for s in [-1.0_f32, 1.] {
        let v = |x: f32, y, z| V::new(s * x, y, z);
        if scalp {
            if l.v.woman {
                p.gold
                    .torus(v(0.116, 0.096, 0.011), V::Z, 0.032, 0.006, 14, 5, GILT);
            }
            // Rise at the parting and follow the temple back behind the ear.
            for i in 0..6 {
                let t = i as f32 / 5.;
                let lift = if s > 0. { 0.011 } else { 0. };
                strand(
                    &mut p.matte,
                    &[
                        v(0.006, 0.236, 0.047),
                        v(
                            0.023 + t * 0.045,
                            0.282 + lift - 0.045 * t,
                            0.065 - 0.062 * t,
                        ),
                        v(
                            0.074 + t * 0.043,
                            0.284 + lift - 0.107 * t,
                            0.023 - 0.054 * t,
                        ),
                        v(0.109 + t * 0.028, 0.249 - 0.118 * t, -0.042),
                        v(0.12 + t * 0.039, 0.207 - 0.127 * t, -0.115),
                        v(0.093 + t * 0.061, 0.131 - 0.143 * t, -0.19),
                    ],
                    &[0.017, 0.026, 0.036, 0.031, 0.026, 0.003],
                    i,
                    0.8 + 0.25 * rand(54, i as u32),
                );
            }
        }
        if !beard {
            continue;
        }
        // The moustache sweeps around the mouth into the cheek locks.
        strand(
            &mut p.matte,
            &[
                v(0.001, 0.101, 0.109),
                v(0.026, 0.095, 0.128),
                v(0.048, 0.084, 0.133),
                v(0.068, 0.064, 0.127),
                v(0.092, 0.066, 0.107),
            ],
            &[0.011, 0.019, 0.016, 0.011, 0.002],
            2,
            1.04,
        );
        for i in 0..7 {
            let t = i as f32 / 6.;
            strand(
                &mut p.matte,
                &[
                    v(0.095 - 0.067 * t, 0.104 - 0.046 * t, 0.035 + 0.052 * t),
                    v(0.10 - 0.074 * t, 0.061 - 0.011 * t, 0.062 + 0.047 * t),
                    v(0.104 - 0.072 * t, 0.027 - 0.018 * t, 0.091 + 0.06 * t),
                    v(0.091 - 0.067 * t, -0.011 - 0.05 * t, 0.139 + 0.038 * t),
                    v(0.077 - 0.059 * t, -0.046 - 0.051 * t, 0.151 + 0.037 * t),
                ],
                &[0.015, 0.026, 0.034, 0.023, 0.003],
                i,
                0.68 + 0.39 * rand(67, i as u32),
            );
        }
    }
    if !beard {
        return;
    }
    for lane in [-1.0_f32, 0., 1.] {
        let c = 1. - lane.abs();
        let axis = V::new(-0.075 * lane, -1., 0.29).normalize();
        let bead = V::new(0.079 * lane, -0.043 - 0.046 * c, 0.159 + 0.032 * c);
        let r = 0.019 + c * 0.004;
        for i in 0..3 {
            let phase = TAU * i as f32 / 3.;
            let path: [V; 12] = std::array::from_fn(|j| {
                let t = j as f32 / 11.;
                let a = phase + TAU * t;
                let swirl = V::new(a.cos(), 0., a.sin()) * (0.014 - 0.008 * t);
                V::new(lane * 0.064, 0.055, 0.112).lerp(bead, t)
                    + swirl
                    + V::Z * (PI * t).sin() * 0.019
            });
            let width: [f32; 12] = std::array::from_fn(|j| r * (1.03 - 0.47 * j as f32 / 11.));
            strand(&mut p.matte, &path, &width, i, 0.74 + 0.136 * i as f32);
        }
        p.gold.prism(
            bead - axis * 0.012,
            bead + axis * 0.012,
            r * 1.17,
            r * 1.05,
            12,
            GILT * 0.76,
            0.,
        );
        for h in [-0.01, 0.01] {
            p.gold
                .torus(bead + axis * h, axis, r * 1.11, 0.003, 12, 4, GILT);
        }
        for i in -1..=1 {
            let off = V::X * i as f32;
            strand(
                &mut p.matte,
                &[
                    bead,
                    bead + axis * 0.025 + off * 0.009,
                    bead + axis * 0.041 + off * 0.012,
                    bead + axis * (0.073 - 0.016 * off.length()) + off * 0.014 - V::Z * 0.012,
                ],
                &[0.011, 0.012, 0.009, 0.001],
                (i + 1) as u64,
                0.9,
            );
        }
    }
}

#[test]
fn giant_beard_ferrules_follow_face_not_crown_coverage() {
    use crate::creatures::rogue_tests::spawn_one;
    use bevy::mesh::VertexAttributeValues;

    let tint = GILT * 0.76;
    let c = Color::srgb(tint.x, tint.y, tint.z).to_linear();
    let pigment = V::new(c.red, c.green, c.blue);
    // Giants have a fixed sturdy build and native facial hair on male bodies.
    for woman in [false, true] {
        let look = Look::preview_adjusted(Giant, 42, |v| {
            v.woman = woman;
            v.hair_tone = 1;
        });
        let beard = look.v.beard;
        assert_eq!(beard, !woman);
        let mut bare = None;
        for (hat, open_face) in [
            (None, true),
            (Some("fedora"), true),
            (Some("plumed-helmet"), true),
            (Some("visored-helmet"), false),
        ] {
            let mut equipment = Equipment::default();
            if let Some(hat) = hat {
                equipment.select(hat).unwrap();
            }
            let equipped = look.clone().equipped(equipment);
            let (world, rig, _, meshes) = spawn_one(&equipped);
            let count = super::test_support::joint_meshes(
                &world,
                &rig,
                &meshes,
                rig.joint(J::Head).unwrap(),
            )
            .into_iter()
            .map(|surface| {
                let Some(VertexAttributeValues::Float32x3(points)) =
                    surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    return 0;
                };
                let Some(VertexAttributeValues::Float32x4(colors)) =
                    surface.mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    return 0;
                };
                points
                    .iter()
                    .zip(colors)
                    .filter(|(point, color)| {
                        let at = surface.transform.transform_point3(V::from_array(**point));
                        at.y < 0.02
                            && at.z > 0.08
                            && V::new(color[0], color[1], color[2]).distance(pigment) < 1e-5
                    })
                    .count()
            })
            .sum::<usize>();
            eprintln!("Giant woman {woman} beard {beard} hat {hat:?}: {count} ferrule vertices");
            if beard && open_face {
                let reference = *bare.get_or_insert(count);
                assert!(reference > 20, "native beard is missing its ferrules");
                assert_eq!(count, reference, "open headwear changed beard identity");
            } else {
                assert_eq!(count, 0, "hidden or absent beard emitted ferrules");
            }
        }
    }
}

// Cut both the ivory and the fine annular growth lines on a common sweep.
// The roots continue into a second, red crest across the brows.
fn reaper_horn(p: &mut Parts, l: &Look, side: f32) {
    let v = |x, y, z| V::new(x * side, y, z);
    let fem = l.v.woman;
    let skin = l.skin;
    let reach = if fem { 0.217 } else { 0.298 };
    let r = if fem { 0.042 } else { 0.058 };
    let axis = |t: f32| {
        v(
            0.126 + reach * t,
            0.208 + 0.044 * t + (if fem { 0.076 } else { 0.103 }) * t * t,
            0.015 - 0.046 * t,
        )
    };
    let radius = |t: f32| r * (1. - 0.52 * t - 0.46 * t * t);
    let path: Vec<_> = (0..=24).map(|i| axis(i as f32 / 24.)).collect();
    let radii: Vec<_> = (0..=24)
        .map(|i| Vec2::splat(radius(i as f32 / 24.)))
        .collect();
    p.chitin.tube(&path, &radii, 14, &|_, _, t| {
        V::new(0.62, 0.312, 0.139).lerp(BONE, t.sqrt())
    });
    for i in 0..7 {
        let t = 0.21 + 0.097 * i as f32;
        p.chitin.torus(
            axis(t),
            (axis(t + 0.01) - axis(t - 0.01)).normalize(),
            radius(t),
            0.0027 - 0.0017 * t,
            14,
            4,
            V::new(0.56, 0.313, 0.146).lerp(BONE, t * 0.68),
        );
    }
    let root = v(0.124, 0.209, 0.014);
    oval(&mut p.skin, root, V::splat(r * 1.24), skin * 0.83);
    for i in 0..2 {
        let t = 0.047 + 0.067 * i as f32;
        p.skin.torus(
            axis(t),
            (axis(0.2) - axis(0.)).normalize(),
            r * 1.04,
            r * (0.29 - 0.05 * i as f32),
            16,
            7,
            skin * (0.86 + 0.15 * i as f32),
        );
    }
}
fn reaper_crown(p: &mut Parts, l: &Look, side: f32) {
    reaper_horn(p, l, side);
    let v = |x, y, z| V::new(x * side, y, z);
    let fem = l.v.woman;
    let skin = l.skin;
    let root = v(0.124, 0.209, 0.014);
    let brow = if fem { 0.026 } else { 0.043 };
    let path = [
        v(0., 0.192, 0.118),
        v(0.031, 0.203, 0.121),
        v(0.067, 0.215, 0.109),
        v(0.098, 0.217, 0.087),
        root,
    ];
    sweep(
        &mut p.skin,
        path,
        [brow * 0.86, brow, brow * 1.1, brow * 1.06, brow * 1.26],
        skin,
    );
    for i in 1..4 {
        p.skin.torus(
            path[i],
            (path[i + 1] - path[i - 1]).normalize(),
            brow,
            0.0038,
            12,
            5,
            skin * 0.89,
        );
    }
    if fem {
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
        return;
    }
    // The jaw, lips and canines belong to the continuous face surface.
    let eye = v(0.049, 0.152, 0.126);
    oval(
        &mut p.chitin,
        eye + V::Z * 0.018,
        V::new(0.0031, 0.0078, 0.0017),
        INK,
    );
    oval(&mut p.matte, eye, V::new(0.035, 0.016, 0.013), INK);
    oval(
        &mut p.glow,
        eye + V::Z * 0.012,
        V::new(0.016, 0.008, 0.006),
        GILT,
    );
    sweep(
        &mut p.skin,
        [
            v(0., 0.166, 0.142),
            v(0.045, 0.18, 0.136),
            v(0.088, 0.186, 0.109),
            root,
        ],
        [0.018, 0.023, 0.028, 0.045],
        skin,
    );
}

#[test]
fn dungeon_horn_tapers_and_diadem_clears_the_eyes() {
    for woman in [false, true] {
        let mut p = Parts::default();
        let l = Look::preview_adjusted(HornedReaper, 7, |v| v.woman = woman);
        for side in [-1., 1.] {
            reaper_crown(&mut p, &l, side);
            let x = p
                .chitin
                .surface_triangles()
                .flatten()
                .map(|q| side * q.x)
                .fold(0., f32::max);
            assert!((x - if woman { 0.343 } else { 0.424 }).abs() < 0.005);
        }
        let mut band = Parts::default();
        headwear_parts::diadem(
            &mut band,
            Vec3::new(0.207, 0.151, 0.184),
            Vec3::new(0.66, 0.406, 0.234),
            !woman,
        );
        assert!(band
            .metal
            .surface_triangles()
            .flatten()
            .all(|q| q.y >= 0.161));
    }
}

fn bile_horn(p: &mut Parts, side: f32) {
    let v = |x, y, z| V::new(x * side, y, z);
    sweep(
        &mut p.chitin,
        [
            v(0.083, 0.197, 0.),
            v(0.193, 0.219, 0.),
            v(0.305, 0.248, 0.),
            v(0.329, 0.344, 0.056),
        ],
        [0.067, 0.052, 0.037, 0.003],
        BONE,
    );
}

/// Fit openings to the actual horn and root surfaces at the wearer's mesh
/// detail. A curved tip must not inflate the hole at the skull: split each
/// horn along its outward span, then conservatively bound the clipped surface
/// in each strip. The overlapping clearance leaves no uncovered seam.
pub(super) fn lateral_horn_apertures(l: &Look, head: &Parts) -> Vec<Vec<(V, f32)>> {
    lateral_horn_aperture_sections::<2>(l, head)
}

pub(super) fn lateral_horn_aperture_sections<const SECTIONS: usize>(
    l: &Look,
    head: &Parts,
) -> Vec<Vec<(V, f32)>> {
    assert!(SECTIONS > 0);
    let normals: Vec<_> = (-1..=1)
        .flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (x, y, z))))
        .filter_map(|(x, y, z)| V::new(x as f32, y as f32, z as f32).try_normalize())
        .collect();
    let mut apertures = Vec::with_capacity(2 * SECTIONS);
    for side in [-1.0, 1.0] {
        let mut support = Parts {
            chitin: head.chitin.empty_like(),
            skin: head.skin.empty_like(),
            ..default()
        };
        support.set_transform(Affine3A::IDENTITY);
        match l.model {
            HornedReaper => reaper_horn(&mut support, l, side),
            BileDemon => bile_horn(&mut support, side),
            _ => return Vec::new(),
        }
        let triangles: Vec<_> = support
            .chitin
            .surface_triangles()
            .chain(support.skin.surface_triangles())
            .collect();
        let outward = |point: V| side * point.x;
        let (low, high) = triangles
            .iter()
            .flatten()
            .copied()
            .map(outward)
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            });
        let boundary = |section| {
            if section == SECTIONS {
                high
            } else {
                low + (high - low) * section as f32 / SECTIONS as f32
            }
        };
        for section in 0..SECTIONS {
            let mut offsets = [f32::NEG_INFINITY; 26];
            for &triangle in &triangles {
                crate::props::for_each_strip_vertex(
                    triangle,
                    outward,
                    boundary(section),
                    boundary(section + 1),
                    |point| {
                        for (offset, normal) in offsets.iter_mut().zip(&normals) {
                            *offset = offset.max(normal.dot(point));
                        }
                    },
                );
            }
            // Some shapes could occupy disconnected spans. An empty strip
            // has no reservation; never manufacture a non-finite plane.
            if offsets[0].is_finite() {
                apertures.push(
                    normals
                        .iter()
                        .copied()
                        .zip(offsets.map(|offset| offset + 0.006))
                        .collect(),
                );
            }
        }
    }
    apertures
}

#[test]
fn sectioned_horn_apertures_cover_actual_root_and_surface() {
    for model in [HornedReaper, BileDemon] {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                if look.woman() != woman {
                    continue;
                }
                let detail = Parts::creature(None);
                let apertures = lateral_horn_apertures(&look, &detail);
                let coarse = lateral_horn_aperture_sections::<1>(&look, &detail);
                assert_eq!(apertures.len(), 4);
                for (side, pair) in [-1., 1.].into_iter().zip(apertures.as_chunks::<2>().0) {
                    let mut horn = Parts::creature(None);
                    match model {
                        HornedReaper => reaper_horn(&mut horn, &look, side),
                        BileDemon => bile_horn(&mut horn, side),
                        _ => unreachable!(),
                    }
                    // Sample actual triangle interiors, including the root
                    // skin, on both sides of the section boundary.
                    for [a, b, c] in horn
                        .chitin
                        .surface_triangles()
                        .chain(horn.skin.surface_triangles())
                    {
                        for i in 0..=8 {
                            for j in 0..=8 - i {
                                let point =
                                    a + (b - a) * (i as f32 / 8.) + (c - a) * (j as f32 / 8.);
                                assert!(pair.iter().any(|aperture| aperture
                                    .iter()
                                    .all(|(n, d)| n.dot(point) <= *d + 1e-5)));
                            }
                        }
                    }
                }
                for (section, full) in apertures
                    .iter()
                    .zip(coarse.iter().flat_map(|aperture| [aperture, aperture]))
                {
                    // The new reservation is contained in the older one:
                    // only previously overcut headwear may be restored.
                    for ((n, d), (full_n, full_d)) in section.iter().zip(full) {
                        assert_eq!(n, full_n);
                        assert!(*d <= *full_d + 1e-6);
                    }
                }
            }
        }
    }
}

/// Species facial geometry is separate from crown and ear coverage. An
/// open hat preserves the entire face; closed face protection owns the
/// covered lower-face silhouette, just as a breastplate owns its covered
/// torso surface. Eyes and brows can still appear through a visor opening.
fn dungeon_face_anatomy(p: &mut Parts, l: &Look, side: f32, wear: Headwear) {
    let v = |x, y, z| V::new(x * side, y, z);
    match l.model {
        BileDemon if !wear.covers_face() => {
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
        }
        _ => {}
    }
}

/// The pointed dungeon ears share the cupped skin and lower rim used by
/// other pinnae. Preserve each species' authored sweep and tip, independent
/// of the outfit, rather than adding a second cone for the darker interior.
fn pointed_pinna(model: CreatureModel, side: f32) -> Option<super::ear_parts::Pinna> {
    let tip_x = match model {
        Goblin => 0.33,
        DarkElf | Fairy | Drider => 0.237,
        _ => return None,
    };
    let mirror = |v: V| v * V::new(side, 1., 1.);
    let root = EarAnatomy::default().pointed_root(1.0);
    let tip = V::new(tip_x, 0.224, -0.053);
    let midpoint = V::new(0.164, 0.154, -0.014);
    Some(super::ear_parts::Pinna {
        root: mirror(root),
        tip: mirror(tip),
        bend: mirror(midpoint - root.lerp(tip, 0.5)),
        outward: V::Z,
        half_width: if model == Goblin { 0.044 } else { 0.038 },
        depth: 0.023,
        thickness: 0.024,
        back_fullness: 0.041,
    })
}

/// Resolve every dungeon ear's jewelry mount from its owning anatomy.
/// The Imp still has a short sculpted ear; its mount is sampled on the
/// emitted skin. Covered ears own neither a visible mount nor a fallback.
pub(super) fn ear_mounts(
    p: &Parts,
    l: &Look,
    wear: Headwear,
) -> Option<[Option<EarAttachment>; 2]> {
    let pinnae = [-1., 1.].map(|side| pointed_pinna(l.model, side));
    if pinnae[0].is_some() {
        return Some(if wear.covers_ears() {
            [None; 2]
        } else {
            pinnae.map(|pinna| pinna.map(|ear| ear.lower_lobe()))
        });
    }
    (l.model == Imp).then(|| {
        if wear.covers_ears() {
            [None; 2]
        } else {
            [-1., 1.].map(|side| EarAttachment::front_lobe(&p.skin, Vec2::new(0.153, 0.116), side))
        }
    })
}

/// Shape the cranium's existing silhouette with real hollow orbits. The
/// paired recess owns both the depth and the dark cavity pigment.
fn skeleton_cranium(p: &mut Parts, l: &Look) {
    use crate::sdf::{Sculpt, Shape::Ellipsoid};
    let mut skull = Sculpt::default();
    skull.add(
        Ellipsoid(V::Y * 0.147, V::new(0.124, 0.132, 0.124)),
        0.0,
    );
    let orbits = super::muzzle_parts::PairedRecess::seat(
        &mut skull,
        V::new(0.0, 0.15, 0.28),
        0.051,
        V::new(0.042, 0.045, 0.060),
    );
    skull.mesh(
        &mut p.skin,
        V::new(-0.132, 0.006, -0.132),
        V::new(0.132, 0.288, 0.132),
        0.010,
        &|at, _| l.skin.lerp(INK, orbits.coverage(at)),
    );
}

pub(super) fn head(p: &mut Parts, l: &Look, wear: Headwear) -> bool {
    let custom = matches!(l.model, Skeleton | Imp | Salamander);
    let uncovered = wear.exposes_horn_mounts();
    if l.model == Skeleton {
        skeleton_cranium(p, l);
    } else if custom {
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
    if l.model == Giant {
        giant_hair(p, l, wear);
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
        dungeon_face_anatomy(p, l, s, wear);
        let v = |x, y, z| V::new(x * s, y, z);
        if let Some(pinna) = pointed_pinna(l.model, s).filter(|_| !wear.covers_ears()) {
            pinna.emit(&mut p.skin, l.skin, l.skin * V::new(0.82, 0.73, 0.71));
        }
        match l.model {
            HornedReaper if uncovered => reaper_crown(p, l, s),
            HornedReaper => reaper_horn(p, l, s),
            BileDemon => bile_horn(p, s),
            Imp => {
                let z = if uncovered { 0.14 } else { 0.097 };
                if !wear.covers_eyes() {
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
                }
                if !wear.covers_ears() {
                    claw(
                        &mut p.skin,
                        v(0.134, 0.123, 0.),
                        v(0.172, 0.129, 0.),
                        v(0.194, 0.17, -0.043),
                        0.029,
                        l.skin,
                    );
                }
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
            _ => {}
        }
    }
    custom
}

#[test]
fn lowered_hood_preserves_actual_lateral_horn_meshes() {
    for model in [HornedReaper, BileDemon] {
        for woman in [false, true] {
            let base = Look::preview_adjusted(model, 42, |v| v.woman = woman);
            let mut uncovered = Parts::default();
            head(&mut uncovered, &base, Headwear::Bare);
            let mut equipment = Equipment::default();
            equipment.select("hooded-cloak").unwrap();
            let worn = base.clone().equipped(equipment);
            let hood = Outfit::worn(&worn).head;
            assert!(matches!(hood, Headwear::HoodDown(_)));
            let mut covered = Parts::default();
            head(&mut covered, &worn, hood);
            uncovered.chitin.assert_same_recipe(&covered.chitin);
            uncovered.skin.assert_same_recipe(&covered.skin);
            assert!(covered.chitin.surface_triangles().flatten().any(|p| p.x.abs() > 0.25));
        }
    }
}

#[test]
fn bile_demon_face_geometry_survives_open_headwear_and_yields_to_face_coverage() {
    use equipment_headwear::HeadwearKind;

    let model = BileDemon;
    let look = Look::preview_adjusted(model, 31, |_| {});
    let mut bare = Parts::default();
    head(&mut bare, &look, Headwear::Bare);
    let front = |parts: &Parts| {
        // Measure only the actual mouth/nose anatomy, independent of ears,
        // fabric crowns, horns or jewelry.
        [0.085, 0.105, 0.125].map(|y| parts.skin.outer_surface(V::new(0.0, y, -0.25), V::Z))
    };
    let bare_front = front(&bare);
    assert!(bare_front.iter().any(Option::is_some), "{model:?}");
    for wear in [
        Headwear::Equipment(HeadwearKind::Fedora),
        Headwear::Equipment(HeadwearKind::Plumed),
        Headwear::Equipment(HeadwearKind::Visored),
        Headwear::Helm,
    ] {
        let mut worn = Parts::default();
        head(&mut worn, &look, wear);
        if wear.covers_face() {
            // The closed face plate replaces the lower facial silhouette;
            // the underlying common head is assembled by the head recipe.
            assert!(
                front(&worn).iter().all(Option::is_none),
                "{model:?}: {wear:?}"
            );
        } else {
            assert_eq!(front(&worn), bare_front, "{model:?}: {wear:?}");
        }
    }
}

#[test]
fn goblin_face_has_one_owner_for_eyes_and_hooked_nose() {
    for woman in [false, true] {
        let look = Look::preview_adjusted(Goblin, 42, |v| v.woman = woman);
        let mut inserts = Parts::default();
        head(&mut inserts, &look, Headwear::Bare);
        let mut shared = Parts::default();
        human_face(&mut shared, &look, true);
        // The separate head detail path must not add another set of
        // eyeballs or a disconnected nose over the shared facial anatomy.
        let eye_region = |v: &V| {
            (0.014..0.086).contains(&v.x.abs())
                && (0.12..0.19).contains(&v.y)
                && v.z > 0.075
        };
        let inset_eyes = inserts.satin.surface_triangles().flatten().filter(eye_region).count();
        let shared_eye = shared.matte.surface_triangles().flatten().filter(eye_region).count();
        let inset_nose = inserts.skin.surface_triangles().flatten()
            .filter(|v| v.x.abs() < 0.03 && v.z > 0.18).count();
        let shared_nose = shared.skin.surface_triangles().flatten()
            .filter(|v| v.x.abs() < 0.03 && v.z > 0.18).count();
        println!("Goblin {woman}: separate eye {inset_eyes}, shared eye {shared_eye}, separate nose {inset_nose}, shared nose {shared_nose}");
        assert!(shared_eye > 0);
        assert_eq!((inset_eyes, inset_nose), (0, 0), "secondary facial geometry must not overlap the face");
        assert!(shared_nose > 0, "retain the recognizable hooked nose in the face sculpt");
    }
}

#[test]
fn dungeon_pointed_pinnae_keep_their_silhouette_without_a_separate_insert() {
    for model in [DarkElf, Goblin, Fairy, Drider] {
        for woman in [false, true] {
            let look = Look::preview_adjusted(model, 42, |v| v.woman = woman);
            for wear in [
                Headwear::Bare,
                Headwear::Equipment(equipment_headwear::HeadwearKind::Fedora),
            ] {
                let mut p = Parts::default();
                head(&mut p, &look, wear);
                let tip = if model == Goblin { 0.33 } else { 0.237 };
                for side in [-1., 1.] {
                    let extent = p
                        .skin
                        .surface_triangles()
                        .flatten()
                        .map(|v| side * v.x)
                        .fold(0.0, f32::max);
                    assert!((extent - tip).abs() < 0.01, "{model:?}/{woman}/{wear:?}");
                    // Beyond the cheek, the darker interior must share the
                    // ear skin's surface, not occupy an independent cone.
                    let insert = p
                        .matte
                        .surface_triangles()
                        .flatten()
                        .filter(|v| side * v.x > 0.14 && v.y > 0.12 && v.z < 0.08)
                        .count();
                    assert_eq!(insert, 0, "{model:?}/{woman}/{wear:?}: separate inset");
                }
            }
        }
    }
}

#[test]
fn dungeon_ear_mounts_use_the_visible_emitted_pinnae() {
    let donor = Look::preview_adjusted(Drider, 31, |_| {});
    let hoop = Outfit::native(&donor).trimmings.earrings.unwrap();
    for species in [Goblin, DarkElf, Fairy, Drider, Imp] {
        for woman in [false, true] {
            let look = Look::preview_adjusted(species, 31, |v| v.woman = woman);
            let recipe = Outfit::native(&look).trimmings.earrings.unwrap_or(hoop);
            for wear in [
                Headwear::Bare,
                Headwear::Equipment(equipment_headwear::HeadwearKind::Fedora),
            ] {
                let mut parts = Parts::default();
                head(&mut parts, &look, wear);
                let mounts = ear_mounts(&parts, &look, wear).unwrap();
                let triangles: Vec<_> = parts.skin.surface_triangles().collect();
                for mount in mounts.into_iter().flatten() {
                    let distance = triangles
                        .iter()
                        .map(|&triangle| super::test_support::triangle_distance(mount.surface, triangle))
                        .fold(f32::INFINITY, f32::min);
                    assert!(distance < 0.00001, "{species:?}/{woman}/{wear:?}: {distance}");
                }
                assert!(mounts.iter().all(Option::is_some));
                assert_eq!(parts.gold.surface_triangles().count(), 0);
                accessory_parts::earrings_on_mounts(&mut parts, recipe, mounts);
                for mount in mounts.into_iter().flatten() {
                    let ray_origin = mount.surface - V::Z * 0.02;
                    let back = parts
                        .gold
                        .inner_surface(ray_origin, V::Z)
                        .expect("ring attaches to the retained ear");
                    let front = parts.gold.outer_surface(ray_origin, V::Z).unwrap();
                    assert!(
                        back.z < mount.surface.z && front.z > mount.surface.z,
                        "{species:?}/{woman}/{wear:?} {mount:?}: {back:?} {front:?}"
                    );
                }
            }
            let mut covered = Parts::default();
            head(&mut covered, &look, Headwear::Helm);
            assert!(
                ear_mounts(&covered, &look, Headwear::Helm)
                    .unwrap()
                    .iter()
                    .all(Option::is_none)
            );
            assert_eq!(covered.gold.surface_triangles().count(), 0);
        }
    }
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
fn spine(b: &mut Builder, c: V) {
    for k in 0..13 {
        let t = k as f32 / 12.;
        oval(
            b,
            V::new(0., t * 0.5, -0.047 * (PI * t).sin()),
            V::new(0.038, 0.026, 0.041),
            c * (0.92 + 0.08 * (k % 2) as f32),
        );
    }
}

fn clavicle(b: &mut Builder, side: f32, c: V) {
    sweep(
        b,
        [
            V::Y * 0.43,
            V::new(0.11 * side, 0.472, 0.027),
            V::new(0.218 * side, 0.453, 0.),
        ],
        [0.025, 0.021, 0.031],
        c,
    );
}

const RIB_COUNT: usize = 7;
const RIB_SPACING: f32 = 0.247 / (RIB_COUNT - 1) as f32;

fn rib(b: &mut Builder, side: f32, k: usize, c: V) {
    let t = k as f32 / (RIB_COUNT - 1) as f32;
    let y = 0.167 + t * 0.247;
    let r = 0.143 + 0.042 * (PI * t).sin();
    let path: [V; 10] = std::array::from_fn(|i| {
        let a = i as f32 * PI / 9.;
        V::new(
            side * r * a.sin(),
            y - 0.029 * a.sin(),
            -0.046 * a.cos() + 0.061 * (a * 0.5).sin(),
        )
    });
    sweep(b, path, [0.014; 10], c);
}

fn sternum(b: &mut Builder, c: V) {
    sweep(
        b,
        [
            V::new(0., 0.16, 0.105),
            V::new(0., 0.37, 0.102),
            V::new(0., 0.44, 0.085),
        ],
        [0.012, 0.025, 0.023],
        c,
    );
}

pub(super) fn ribs(p: &mut Parts, l: &Look) {
    spine(&mut p.matte, l.skin);
    for s in [-1., 1.] {
        clavicle(&mut p.matte, s, l.skin);
        for k in 0..RIB_COUNT {
            rib(&mut p.matte, s, k, l.skin);
        }
    }
    sternum(&mut p.matte, l.skin);
}

/// A smooth garment support, not another rendered body. Each section bounds
/// the actual emitted bone recipe; rib pairs overlap so cloth spans their
/// openings rather than following the separate curved tubes. Geometry is
/// invariant in this frame, so derive the support once, without per-frame
/// mesh queries or a species-specific allowance on each individual item.
pub(super) fn skeletal_torso_support() -> crate::sdf::Sculpt {
    use crate::sdf::{Sculpt, Shape::Ellipsoid};
    static SUPPORT: std::sync::OnceLock<Sculpt> = std::sync::OnceLock::new();
    SUPPORT
        .get_or_init(|| {
            let mut support = Sculpt::default();
            let mut section = |minimum_height: f32, emit: &dyn Fn(&mut Builder)| {
                let mut parts = Parts::creature(None);
                emit(&mut parts.matte);
                let b = &parts.matte;
                let (low, high) = b.bounds();
                let center = (low + high) * 0.5;
                let mut radii = (high - low) * 0.5;
                radii.y = radii.y.max(minimum_height);
                let stretch = b
                    .surface_triangles()
                    .flatten()
                    .map(|point| ((point - center) / radii).length())
                    .fold(1.0f32, f32::max);
                // One mesh-cell tolerance is common to the fitted clothing
                // surfaces; an enclosing primitive must include the tube ends.
                support.add(Ellipsoid(center, radii * stretch + V::splat(0.006)), 0.02);
            };
            section(0.0, &|b| spine(b, V::ONE));
            for k in 0..RIB_COUNT {
                section(RIB_SPACING, &|b| {
                    for side in [-1., 1.] {
                        rib(b, side, k, V::ONE);
                    }
                });
            }
            for side in [-1., 1.] {
                section(0.0, &|b| clavicle(b, side, V::ONE));
            }
            section(0.0, &|b| sternum(b, V::ONE));
            support
        })
        .clone()
}

pub(super) fn bone(p: &mut Parts, end: V, r: f32, twin: bool, c: V) {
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
/// Bare articulated digits; equipment can replace just this occurrence.
pub(super) fn digits(p: &mut Parts, side: f32, color: V) {
    for i in 0..4 {
        let z = (i as f32 - 1.5) * 0.022;
        sweep(
            &mut p.matte,
            [
                V::ZERO,
                V::new(0.031 * side, -0.039, z),
                V::new(0.013 * side, -0.095, z),
                V::new(-0.02 * side, -0.083, z),
            ],
            [0.014, 0.012, 0.01, 0.007],
            color,
        );
    }
}

pub(super) fn toes(p: &mut Parts, color: V) {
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
            color,
        );
    }
}
/// Stepped sandstone scales separated by inset metallic seams.
pub(super) fn runic_guard(p: &mut Parts, l: &Look, span: f32, width: f32) {
    p.accent = Some(Accent::Violet);
    for i in 0..3 {
        let t = i as f32 / 3.;
        let r = width * (1. - 0.17 * t);
        let at = V::Y * (-span * (t + 0.16));
        carved_stone(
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
        carved_stone(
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

/// Authored in the local horn geometry frame. A species with no compatible
/// socket cannot acquire ornament geometry from an unrelated wardrobe.
pub(super) struct HornMount {
    band_center: V,
    band_radius: f32,
    weight_pivot: V,
}

pub(super) fn horn_mount(l: &Look) -> Option<HornMount> {
    match l.model {
        BileDemon => Some(HornMount {
            band_center: V::new(0.178, 0.216, 0.),
            band_radius: 0.055,
            weight_pivot: V::new(0.29, 0.146, 0.),
        }),
        _ => None,
    }
}

pub(super) fn horn_bands(p: &mut Parts, l: &Look, recipe: HornAdornment) {
    let Some(mount) = horn_mount(l) else { return };
    for side in [1., -1.] {
        let at = mount.band_center * V::new(side, 1., 1.);
        p.gold
            .torus(at, V::X, mount.band_radius, 0.009, 14, 5, recipe.band);
    }
}

pub(super) fn horn_weights(kit: &mut Kit, head: Entity, l: &Look) {
    let (Some(mount), Some(recipe)) = (horn_mount(l), kit.head_recipe.horn_adornment()) else {
        return;
    };
    use super::super::anatomy::{
        PendantContact, BILE_SHOULDER_RADIUS, HORN_WEIGHT_DROP, HORN_WEIGHT_SPIKE_TIP, LIMB_SCALE,
    };
    let scale = if l.v.woman { 1.1 } else { 1.14 };
    kit.rig.pendant_contacts = Some(Box::new([(J::FlailL, J::ArmL), (J::FlailR, J::ArmR)].map(
        |(joint, support)| PendantContact {
            joint,
            mount: J::Head,
            support,
            center: -V::Y * HORN_WEIGHT_DROP,
            radius: HORN_WEIGHT_SPIKE_TIP,
            support_radius: BILE_SHOULDER_RADIUS * LIMB_SCALE.max_element(),
        },
    )));
    for (side, j) in [(1., J::FlailL), (-1., J::FlailR)] {
        let pivot = mount.weight_pivot * V::new(side, 1., 1.) * scale + V::Y * 0.08;
        // The rigid hanging surface depends only on the resolved finish.
        // The side-specific mount and pose belong to the rig.
        let key = JointSource::Ordinary(format!("creature/horn-weight/{recipe:?}"));
        kit.shared_joint(j, head, pivot, key, |p| {
            for k in 0..5 {
                p.metal.torus(
                    -V::Y * (0.011 + 0.035 * k as f32),
                    if k % 2 == 0 { V::Z } else { V::X },
                    0.022,
                    0.007,
                    12,
                    5,
                    recipe.weight * 0.66,
                );
            }
            let center = -V::Y * HORN_WEIGHT_DROP;
            oval(&mut p.metal, center, V::splat(0.071), recipe.weight * 0.41);
            p.gold
                .torus(center, V::Y, 0.07, 0.007, 12, 4, recipe.band * 0.68);
            for i in 0..9 {
                let t = i as f32 * 2.4;
                let d = V::new(t.cos(), 0.69 - i as f32 * 0.27, t.sin()).normalize();
                p.metal.prism(
                    center + d * 0.052,
                    center + d * HORN_WEIGHT_SPIKE_TIP,
                    0.026,
                    0.002,
                    5,
                    recipe.weight,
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
                        carved_stone(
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
                    carved_stone(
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
                [
                    v(0.07, 0.029, 0.25),
                    super::super::anatomy::hound_ruff_pivot(s),
                    at,
                ],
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
            // Authored crest roots are 318 mm forward of the joint.
            const CREST_ROOT_DEPTH: f32 = 318.0 / 1000.0;
            for i in 0..6 {
                let a = v(0.121 + 0.021 * i as f32, 0.178, CREST_ROOT_DEPTH);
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

#[test]
fn dungeon_reaper_ornaments_leave_fitted_eyes_visible() {
    for woman in [true, false] {
        let look = Look::preview_adjusted(HornedReaper, 7, |v| v.woman = woman);
        let mut accents = Parts::default();
        assert!(!head(&mut accents, &look, Headwear::Bare));
        assert_eq!(accents.glow.surface_triangles().next().is_none(), woman);
    }
}

#[test]
fn skeleton_eye_orbits_are_recessed_in_the_emitted_bone() {
    for woman in [false, true] {
        let look = Look::preview_adjusted(Skeleton, 42, |v| v.woman = woman);
        let mut parts = Parts::default();
        assert!(head(&mut parts, &look, Headwear::Bare));
        for side in [-1.0, 1.0] {
            let center = V::new(side * 0.051, 0.15, 0.0);
            let orbit = parts.skin.outer_surface(center, V::Z).unwrap();
            let brow = parts.skin.outer_surface(center.with_y(0.216), V::Z).unwrap();
            let projecting_eye = parts.matte.outer_surface(center, V::Z);
            eprintln!(
                "Skeleton orbital wall z={:.5}, brow z={:.5}, matte front={projecting_eye:?}",
                orbit.z, brow.z,
            );
            assert!(
                brow.z - orbit.z > 0.023,
                "orbit must be a carved opening in bone"
            );
            assert!(
                projecting_eye.is_none(),
                "do not model a dark ball on top of the skull"
            );
        }
    }
}
