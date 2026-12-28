//! Petal layers and the court collar share the wearer's dye and limb sockets.
use super::*;
use bevy::prelude::Vec3 as V;

const IVORY: V = V::new(1., 0.873, 0.634);

/// Vein and hem follow the same bowed blade, even at the curling tip.
fn blade(p: &mut Parts, root: V, delta: V, across: V, width: f32, color: V, trim: V) {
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
fn blossom(p: &mut Parts, at: V, r: f32, trim: V) {
    for i in 0..5 {
        let a = TAU * i as f32 / 5.;
        let d = V::new(a.sin(), a.cos(), 0.);
        blade(
            p,
            at,
            d * r + V::Z * r * 0.31,
            d.cross(V::Z),
            r * 0.345,
            IVORY,
            IVORY,
        );
    }
    p.gold
        .blob(at + V::Z * r * 0.28, V::splat(r * 0.32), 4, 0., trim);
}

fn train(p: &mut Parts, f: &Figure, leaf: V, trim: V) {
    let hips = f.body.pelvis_radii();
    for layer in 0..3 {
        for i in 0..11 {
            let a = (i as f32 - 5.) * 0.26 + 0.09 * (layer % 2) as f32;
            let d = V::new(a.sin(), 0., -a.cos());
            let root = V::new(d.x * hips.x, 0.024, d.z * hips.z);
            let t = layer as f32;
            let drop = (0.75 + 0.124 * a.cos() - 0.217 * t - 0.115 * a.abs())
                * if f.fem { 1. } else { 0.82 };
            let color = if layer == 1 {
                IVORY
            } else {
                leaf * (0.68 + 0.16 * t + 0.14 * rand(18, i))
            };
            blade(
                p,
                root,
                d * (0.145 + 0.035 * t) - V::Y * drop - V::Z * 0.21,
                d.cross(V::Y),
                0.082 - 0.006 * t,
                color,
                trim,
            );
        }
    }
    for s in [-1., 1.] {
        let root = V::new(0.112 * s, 0.035, hips.z * 0.85);
        blade(
            p,
            root,
            V::new(s * 0.123, -0.258, -0.017),
            V::X * s,
            0.054,
            leaf,
            trim,
        );
        if f.fem {
            blossom(p, root + V::Z * 0.036, 0.061, trim);
        }
    }
    p.gold.torus(
        V::new(0., 0.042, hips.z + 0.037),
        V::Z,
        0.036,
        0.008,
        16,
        4,
        trim,
    );
}

/// Embroidery is part of the garment itself: it shares the torso's
/// mesh proportions and soft deformation, not a free rigid accessory.
fn vine_scrolls(gold: &mut Builder, cloth: &Builder, f: &Figure, trim: V) {
    let support = f.body_support();
    let emitted: Vec<_> = cloth.surface_triangles().collect();
    for s in [-1., 1.] {
        let path: Vec<_> = (0..=20)
            .map(|i| {
                let t = i as f32 / 20.;
                (
                    Vec2::new(
                        s * f.build * (0.024 + 0.098 * t + 0.018 * (TAU * t).sin()),
                        0.036 + t * 0.269,
                    ),
                    0.006,
                )
            })
            .collect();
        let mut ribbon = FittedStrap::fit(
            &support,
            &path,
            true,
            0.006,
            StrapEdgePolicy::EndUnsupportedRows,
        );
        ribbon.clear_front_surface(&emitted, fitting::RIBBON_LAYER_EASE);
        ribbon.emit(gold, trim, true);
    }
}

pub(super) fn torso_trim(p: &mut Parts, f: &Figure) {
    let dye = f.look.livery.unwrap_or_default();
    let leaf = dye.primary.map_or(f.look.cloth, insignia::rgb);
    let trim = dye.trim.map_or(f.look.trim, insignia::rgb);
    vine_scrolls(&mut p.gold, &p.matte, f, trim);
    if !f.fem {
        for s in [-1., 1.] {
            let at = |i: usize, t: f32| {
                let a = 0.49 + i as f32 * 0.223;
                V::new(
                    s * a.sin() * (0.1 + 0.062 * t),
                    0.47 + t * (0.105 + 0.039 * a.sin()),
                    a.cos() * (0.082 + 0.037 * t),
                )
            };
            for i in 0..12 {
                let q = [at(i, 0.), at(i, 1.), at(i + 1, 1.), at(i + 1, 0.)];
                p.matte.quad_out(q, V::Y * 0.51, leaf * 0.62);
                p.matte.quad_out(q, V::Y * 0.71, leaf * 0.77);
                p.gold
                    .prism(at(i, 1.), at(i + 1, 1.), 0.006, 0.006, 5, trim, 0.);
            }
        }
    }
}

pub(super) fn attach(kit: &mut Kit, f: &Figure, hips: Entity, head: Entity) {
    let gear = &f.look.equipment;
    let dye = f.look.livery.unwrap_or_default();
    let leaf = dye.primary.map_or(f.look.cloth, insignia::rgb);
    let trim = dye.trim.map_or(f.look.trim, insignia::rgb);
    if gear.head.is_none() {
        kit.attach(head, Transform::IDENTITY, "bloom", |p| {
            let seat = V::new(0.111, 0.244, 0.043);
            for i in 0..5 {
                let a = i as f32 * 0.62;
                blade(
                    p,
                    seat,
                    V::new(a.cos() * 0.091, a.sin() * 0.118, -0.081),
                    V::new(-a.sin(), a.cos(), 0.),
                    0.032,
                    leaf,
                    trim,
                );
            }
            blossom(p, seat + V::Z * 0.032, 0.054, trim);
        });
    }
    if gear.body.is_some() {
        return;
    }
    if gear.back.is_none() {
        kit.drape(
            hips,
            Transform::IDENTITY,
            Drape::Skirt(0.76),
            "petal-train",
            |p| train(p, f, leaf, trim),
        );
    }
    if gear.shirt.is_some() {
        return;
    }
    for (side, arm, fore) in [(1., J::ArmL, J::ForeL), (-1., J::ArmR, J::ForeR)] {
        let upper = kit.rig.joint(arm).expect("fairy arm");
        if f.fem {
            kit.attach(
                upper,
                Transform::IDENTITY,
                &format!("gossamer{side}"),
                |p| {
                    arm_drape::emit(
                        p,
                        crate::creatures::outfit::Sleeve {
                            color: IVORY,
                            cut: SleeveCut::Draped,
                            puff: false,
                            puff_lining: None,
                            sheer: true,
                            flare: None,
                        },
                        side,
                        f.build,
                        f.arm_len,
                        f.body.profile.muscle,
                        trim,
                    );
                },
            );
        } else {
            kit.attach(
                upper,
                Transform::IDENTITY,
                &format!("leaf-cap{side}"),
                |p| {
                    for i in 0..6 {
                        let a = i as f32 * 0.58;
                        let d = V::new(side * a.sin(), 0., a.cos());
                        blade(
                            p,
                            V::new(-side * 0.047, 0.077, 0.),
                            d * 0.143 - V::Y * 0.142,
                            d.cross(V::Y),
                            0.057,
                            leaf * (0.78 + 0.24 * a.sin()),
                            trim,
                        );
                    }
                    blossom(p, V::new(0., 0.037, 0.103), 0.046, trim);
                },
            );
        }
        if gear.hands.is_none() {
            let elbow = kit.rig.joint(fore).expect("fairy forearm");
            kit.attach(
                elbow,
                Transform::IDENTITY,
                &format!("vine-cuff{side}"),
                |p| {
                    for i in 0..3 {
                        let a = i as f32 * 0.86;
                        let d = V::new(a.sin() * side, 0., a.cos());
                        blade(
                            p,
                            d * 0.049 - V::Y * 0.277,
                            d * 0.049 + V::Y * (0.168 + 0.071 * a.sin()),
                            d.cross(V::Y),
                            0.034,
                            leaf * 0.66,
                            trim,
                        );
                    }
                },
            );
        }
    }
}

#[test]
fn dungeon_fairy_train_has_a_long_back_and_a_clear_front() {
    for woman in [false, true] {
        let l = Look::preview_adjusted(CreatureModel::Fairy, 7, |v| v.woman = woman);
        let f = Figure::resolve(HumanoidBody::resolve(&l), &l);
        let mut p = Parts::default();
        train(&mut p, &f, l.cloth, l.trim);
        let points: Vec<_> = p.satin.surface_triangles().flatten().collect();
        assert!(points.iter().any(|v| v.y < -0.64 && v.z < -0.26));
        assert!(points
            .iter()
            .all(|v| v.is_finite() && (v.y > -0.31 || v.z < 0.)));
        assert_eq!(matches!(f.outfit.feet, Feet::Shoes(_)), woman);
    }
}

#[test]
fn dungeon_fairy_vine_scrolls_fit_the_rendered_torso_proportion() {
    use crate::creatures::{
        geometry::test_support::triangle_distance,
        rogue_tests::{points_under, spawn_one},
    };
    let mut misses = Vec::new();
    for woman in [true, false] {
        for build in 0..3 {
            let look = Look::preview_adjusted(CreatureModel::Fairy, 42, |v| {
                v.woman = woman;
                v.build = build;
            });
            let body = HumanoidBody::resolve(&look);
            let figure = Figure::resolve(body, &look);
            let mut surface = Parts::default();
            super::torso_parts(&mut surface, &figure);
            let scale = storybook_part(Plan::Biped, J::Torso);
            let (world, rig, library, meshes) = spawn_one(&look);
            let torso = rig.joint(J::Torso).unwrap();
            let mut expected = Builder::default();
            vine_scrolls(&mut expected, &surface.matte, &figure, look.trim);
            let expected: std::collections::HashSet<_> = expected
                .surface_triangles()
                .flatten()
                .map(|v| v.to_array().map(f32::to_bits))
                .collect();
            let mut visited = std::collections::HashSet::new();
            let mut clear = 0;
            let mut buried = 0;
            let mut detached = 0;
            let mut min = f32::INFINITY;
            let mut max_distance = 0.0f32;
            // The embroidery now belongs directly to the actual torso mesh,
            // sharing its proportional transform and soft skinning.
            for child in world.get::<Children>(torso).unwrap().iter() {
                if !world
                    .get::<MeshMaterial3d<StandardMaterial>>(child)
                    .is_some_and(|m| &m.0 == library.materials.gold())
                {
                    continue;
                }
                let to_torso = world.get::<Transform>(child).unwrap().compute_affine();
                for point in points_under(&world, &meshes, child) {
                    let key = point.to_array().map(f32::to_bits);
                    if !expected.contains(&key) || !visited.insert(key) {
                        continue;
                    }
                    let v = to_torso.transform_point3(point) / scale;
                    let front = surface
                        .matte
                        .outer_surface(v.with_z(0.0), V::Z)
                        .expect("vine path is over visible torso geometry");
                    let gap = v.z - front.z;
                    min = min.min(gap);
                    // Signed front depth checks penetration. For attachment
                    // distance the front ray is only an upper bound: on a
                    // steep seam, its hit lies farther away than the nearest
                    // surface. Use the actual nearest triangle if necessary.
                    let distance = if gap > 0.022 {
                        surface
                            .matte
                            .surface_triangles()
                            .map(|tri| triangle_distance(v, tri))
                            .fold(f32::INFINITY, f32::min)
                    } else {
                        gap.abs()
                    };
                    max_distance = max_distance.max(distance);
                    if gap < -0.002 {
                        buried += 1;
                    } else if distance >= 0.022 {
                        detached += 1;
                    } else {
                        clear += 1;
                    }
                }
            }
            assert!(
                expected.len() >= 1000,
                "two substantial fitted vine ribbons"
            );
            assert_eq!(
                visited.len(),
                expected.len(),
                "actual torso owns the vine geometry"
            );
            if buried > 0 || detached > 0 {
                misses.push((woman, build, clear, buried, detached, min, max_distance));
            }
        }
    }
    assert!(
        misses.is_empty(),
        "vine geometry outside wearer fit budget: {misses:?}"
    );
}
