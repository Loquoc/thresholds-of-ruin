//! Petal layers and the court collar share the wearer's dye and limb sockets.
use super::*;
use bevy::prelude::Vec3 as V;

use super::super::foliage_parts::{blade, blossom, IVORY};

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

pub(super) fn attach(kit: &mut Kit, f: &Figure, hips: Entity) {
    let gear = &f.look.equipment;
    let dye = f.look.livery.unwrap_or_default();
    let leaf = dye.primary.map_or(f.look.cloth, insignia::rgb);
    let trim = dye.trim.map_or(f.look.trim, insignia::rgb);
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
            // Sample the emitted embroidery below the upper opening and
            // above the belt rather than re-fitting it to the completed torso.
            let expected: std::collections::HashSet<_> = surface
                .gold
                .surface_triangles()
                .flatten()
                .filter(|v| v.y > 0.065 && v.y < 0.32 && v.z > 0.0)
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

/// The same inner embroidery is not re-fit to a later apron, robe or cape.
/// Read the emitted torso geometry, not the fitting helper's own prediction.
#[test]
fn fairy_vines_remain_on_the_inner_garment_when_outerwear_changes() {
    use std::collections::HashSet;
    let emitted = |look: &Look| {
        let figure = Figure::resolve(HumanoidBody::resolve(look), look);
        let mut parts = Parts::default();
        super::torso_parts(&mut parts, &figure);
        parts
            .gold
            .surface_triangles()
            .flatten()
            // Mid-torso band excludes neck fittings, belt and fasteners.
            .filter(|at| at.y > 0.10 && at.y < 0.275 && at.z > 0.0)
            .map(|at| at.to_array().map(f32::to_bits))
            .collect::<HashSet<_>>()
    };
    let mut missed = Vec::new();
    for woman in [false, true] {
        for build in 0..3 {
            let native = Look::preview_adjusted(CreatureModel::Fairy, 42, |v| {
                v.woman = woman;
                v.build = build;
            });
            let original = emitted(&native);
            assert!(original.len() > 200, "substantial gold vine geometry");
            for equipment in ["robe", "apron", "cloak"] {
                let mut layered = native.clone();
                layered.equipment.select(equipment).unwrap();
                let actual = emitted(&layered);
                let missing = original.difference(&actual).count();
                if missing > 0 {
                    missed.push((woman, build, equipment, missing, original.len()));
                }
            }
        }
    }
    assert!(
        missed.is_empty(),
        "inner embroidery moved onto an equipped layer: {missed:?}"
    );
}

/// The court collar occupies the neck layer, distinct from the front sewing:
/// the robe's cowl replaces it, whereas an uncovered torso retains it.
#[test]
fn fairy_court_collar_yields_to_the_robe_cowl_but_not_open_layers() {
    use std::collections::HashSet;
    let collar_rim = |look: &Look| {
        let figure = Figure::resolve(HumanoidBody::resolve(look), look);
        let mut parts = Parts::default();
        super::torso_parts(&mut parts, &figure);
        parts
            .gold
            .surface_triangles()
            .flatten()
            .filter(|at| at.y > 0.56 && at.y < 0.64 && at.x.abs() < 0.18)
            .map(|at| at.to_array().map(f32::to_bits))
            .collect::<HashSet<_>>()
    };
    for build in 0..3 {
        let native = Look::preview_adjusted(CreatureModel::Fairy, 42, |v| {
            v.woman = false;
            v.build = build;
        });
        let mut transferred = Look::preview_adjusted(CreatureModel::Human, 42, |v| {
            v.woman = false;
            v.build = build;
        })
        .dressed(Wardrobe::Commoner);
        transferred.outfit.as_mut().unwrap().torso_ornament = Outfit::worn(&native).torso_ornament;
        for look in [native, transferred] {
            let expected = collar_rim(&look);
            assert!(
                expected.len() > 40,
                "the garment carries its upper bound rim"
            );
            for (equipment, covered) in [
                (&["robe"][..], true),
                (&["robe", "fedora"][..], true),
                (&["apron"][..], false),
                (&["cloak"][..], false),
            ] {
                let mut layered = look.clone();
                for item in equipment {
                    layered.equipment.select(item).unwrap();
                }
                let actual = collar_rim(&layered);
                let retained = expected.intersection(&actual).count();
                assert_eq!(
                    retained,
                    if covered { 0 } else { expected.len() },
                    "{equipment:?}, build {build}: neck layer must not move or duplicate the inner collar"
                );
            }
        }
    }
}

#[test]
fn fairy_vines_keep_garment_ownership_and_independent_dyes() {
    use tor_protocol::livery::Livery;
    for woman in [false, true] {
        let native = Look::preview_adjusted(CreatureModel::Fairy, 42, |v| {
            v.woman = woman;
        });
        for dye in [Livery::ROYAL, Livery::ARGENT] {
            let look = native.clone().liveried(Some(dye));
            let expected = Some(TorsoOrnament::VineScrolls {
                thread: dye.trim.map_or(look.trim, insignia::rgb),
                court_collar: (!woman).then_some(dye.primary.map_or(look.cloth, insignia::rgb)),
            });
            assert_eq!(Outfit::worn(&look).torso_ornament, expected);
            for name in ["robe", "apron", "cloak", "t-shirt", "breastplate"] {
                let mut layered = look.clone();
                layered.equipment.select(name).unwrap();
                assert_eq!(
                    Outfit::worn(&layered).torso_ornament,
                    if matches!(name, "t-shirt" | "breastplate") {
                        None
                    } else {
                        expected
                    },
                    "{name}"
                );
                assert_eq!(
                    Outfit::worn(&layered.equipped(Equipment::default())).torso_ornament,
                    expected
                );
            }
        }
    }
}

/// The recipe's lower edge is sewn to the torso even on a recipient with
/// different shoulder proportions. Measure only the actual added collar
/// vertices against the retained torso, not the idealized upper rim.
#[test]
fn court_collar_lower_seam_meets_its_recipient_torso() {
    use std::collections::HashSet;
    let mut fails = Vec::new();
    for model in [CreatureModel::Fairy, CreatureModel::Human] {
        for build in 0..3 {
            let native = Look::preview_adjusted(CreatureModel::Fairy, 42, |v| {
                v.woman = false;
                v.build = build;
            });
            let recipe = Outfit::worn(&native).torso_ornament;
            let mut look = if model == CreatureModel::Fairy {
                native
            } else {
                Look::preview_adjusted(model, 42, |v| {
                    v.woman = false;
                    v.build = build;
                })
                .dressed(Wardrobe::Commoner)
            };
            let mut outfit = Outfit::worn(&look);
            outfit.torso_ornament = recipe;
            look.outfit = Some(outfit);
            let figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
            let mut parts = Parts::default();
            super::torso_parts(&mut parts, &figure);

            let mut unadorned = look.clone();
            let Some(TorsoOrnament::VineScrolls { thread, .. }) = recipe else {
                panic!("the outfit must carry scrolls and collar");
            };
            unadorned.outfit.as_mut().unwrap().torso_ornament = Some(TorsoOrnament::VineScrolls {
                thread,
                court_collar: None,
            });
            let bare_figure = Figure::resolve(HumanoidBody::resolve(&unadorned), &unadorned);
            let mut bare = Parts::default();
            super::torso_parts(&mut bare, &bare_figure);
            let points = |part: &Parts| {
                part.matte
                    .surface_triangles()
                    .flatten()
                    .map(|at| at.to_array().map(f32::to_bits))
                    .collect::<HashSet<_>>()
            };
            let support = bare_figure.body_support();
            let added = points(&parts);
            let underlying = points(&bare);
            let roots: Vec<_> = added
                .difference(&underlying)
                .map(|at| Vec3::from_array(at.map(f32::from_bits)))
                .filter(|at| (at.y - 0.47).abs() < 0.0001)
                .collect();
            assert!(roots.len() >= 20, "{model:?}/{build}: actual collar seam");
            let outward = roots
                .iter()
                .map(|at| support.distance(*at))
                .fold(f32::NEG_INFINITY, f32::max);
            if outward > 0.012 {
                fails.push((model, build, roots.len(), outward));
            }
        }
    }
    assert!(
        fails.is_empty(),
        "collar root floats beyond its torso: {fails:?}"
    );
}
