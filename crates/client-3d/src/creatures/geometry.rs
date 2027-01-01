mod arm_drape;
mod dungeon_parts;
use super::anatomy::{
    storybook_part, BootLast, BootShape, Bust, HumanoidBody, LimbShape, ReptileHead,
};
use super::animation::ease;
use super::outfit::{
    Arms, Baldric, Bodice, BootMaterial, Composition, Cover, CuffWear, FaceJewelry, Feet, Handwear,
    Headwear, Hem, Legs, NeckDrape, Neckline, Outer, Outfit, ShellOpening, Shoes, Skirt,
    SkirtWaist, SleeveCut, Straps, Support, TorsoOrnament,
};
use super::outfit::{Heraldry, Pattern};
use super::*;

#[cfg(test)]
mod loincloth_tests;

#[cfg(test)]
mod equipment_layer_tests;

mod accessory_parts;
#[cfg(test)]
mod bracelet_tests;
mod ear_attachment;
mod ear_parts;
mod muzzle_parts;
use ear_attachment::*;
mod arm;
#[cfg(test)]
mod forearm_metal_tests;
mod forearm_plan;
pub(in crate::creatures) use arm::*;
mod surface;
use surface::closed_surface_step;
mod armor_parts;

pub(super) fn body_armor_has_shoulder_caps(item: super::outfit::BodyItem) -> bool {
    item.articulated_limbs() || armor_parts::shoulder_finish(item).is_some()
}

mod beast_parts;
mod bishop_sleeve;
mod boot_parts;
#[cfg(test)]
mod boot_tests;
#[cfg(test)]
mod cap_hair_tests;
mod crown_parts;
#[cfg(test)]
mod dragon_tests;
mod embroidery_parts;
mod equine_parts;
#[cfg(test)]
mod equine_tests;
pub(in crate::creatures) mod equipment_footwear;
pub(in crate::creatures) mod equipment_gloves;
pub(in crate::creatures) mod equipment_headwear;
mod equipment_outerwear;
mod equipment_shirts;
mod expression;
mod face;
mod feather_parts;
mod foliage_parts;
mod fringe_parts;
mod fur_parts;
mod garment_details;
mod ghost;
#[cfg(test)]
mod griffin_tests;
mod head;
mod headwear_parts;
mod membrane_parts;
#[cfg(test)]
mod membrane_tests;
#[cfg(test)]
mod neck_root_tests;
mod necklace_parts;
mod neckline_parts;
mod ornament_parts;
mod panel_parts;
#[cfg(test)]
mod pouch_loop_tests;
mod radial_parts;
mod raptor_parts;
mod royal_parts;
#[cfg(test)]
mod shoulder_strap_tests;
mod sleeve_parts;
#[cfg(test)]
pub(super) mod test_support;
#[cfg(test)]
mod tricorn_tests;
pub(super) mod veil;
mod waist_parts;
mod wedding_groom;
#[cfg(test)]
mod witch_hat_tests;
pub(in crate::creatures) use face::*;
mod hair;
mod hair_envelope;
pub(in crate::creatures) use hair::*;
mod cloth;
pub(in crate::creatures) use cloth::*;
mod simple_shapes;
use simple_shapes::*;
mod fitting;
mod layer_coverage;
pub(in crate::creatures) use fitting::*;
mod torso;
pub(in crate::creatures) use torso::*;
mod biped;
#[cfg(test)]
pub(super) use biped::emitted_shell_triangles;
pub(crate) mod insignia;
pub(crate) mod shield;
use biped::*;
mod bird;
pub(in crate::creatures) use bird::*;
mod quadruped;
use quadruped::*;
mod chain_skin;
mod serpent;
pub(in crate::creatures) use serpent::*;
mod floater;
use floater::floater;
pub(in crate::creatures) use floater::{floater_mote, wisp_flame_pose, FLOATER_HOVER};

#[cfg(test)]
mod serpent_tests;

#[cfg(test)]
mod bird_tests;
pub(super) mod rogue;

#[cfg(test)]
mod amphibian_limb_tests;

#[cfg(test)]
mod aquator_tests;

#[cfg(test)]
mod flytrap_tests;

#[cfg(test)]
mod bust_tests;

#[cfg(test)]
mod wardrobe_parts_tests;

#[cfg(test)]
mod eye_tests;

#[cfg(test)]
mod garment_tests;

#[cfg(test)]
mod joint_tests;

#[cfg(test)]
mod surface_tests;

#[cfg(test)]
mod xeroc_tests;

#[cfg(test)]
mod art_contract_tests {

    #[test]
    fn art_contract_fitted_cloth_keeps_closed_front_edges_coincident() {
        let under = super::ClothSurface::new(
            super::SkirtCut::straight(
                bevy::prelude::Vec2::new(0.22, 0.18),
                bevy::prelude::Vec2::new(0.25, 0.20),
            ),
            0.16,
            8,
            0.0,
            4,
        );
        for split in [0.0, 0.06] {
            let plain = super::ClothSurface::new(
                super::SkirtCut::straight(
                    bevy::prelude::Vec2::new(0.14, 0.12),
                    bevy::prelude::Vec2::new(0.22, 0.16),
                ),
                0.08,
                6,
                split,
                2,
            );
            let fitted = plain.clone().fit_over(
                under.clone(),
                bevy::math::Affine3A::from_translation(bevy::prelude::Vec3::new(
                    0.025, -0.035, 0.004,
                )),
                true,
                None,
            );
            for row in 0..=plain.rows() {
                let t = row as f32 / plain.rows() as f32;
                for inner in [false, true] {
                    let seam = |surface: &super::ClothSurface| {
                        surface.point(t, 0.0, inner).distance(surface.point(
                            t,
                            std::f32::consts::TAU,
                            inner,
                        ))
                    };
                    if seam(&plain) < 1e-6 {
                        assert!(
                            seam(&fitted) < 1e-6,
                            "split {split}, row {row}, inner {inner}: fitted closed seam opened {}",
                            seam(&fitted)
                        );
                    }
                }
            }
        }
    }
    use super::*;

    #[test]
    fn art_contract_pauldrons_clear_the_resolved_arm_on_every_build() {
        for kind in [
            CreatureModel::Human,
            CreatureModel::Orc,
            CreatureModel::Nymph,
        ] {
            for woman in [false, true] {
                for build in 0..3 {
                    let look = Look::with_choice(
                        kind,
                        2,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    );
                    let body = HumanoidBody::resolve(&look);
                    for side in [-1.0, 1.0] {
                        let arm = upper_arm_form(
                            side,
                            body.build,
                            body.arm_length,
                            body.profile.muscle,
                            0.94,
                        );
                        let mut parts = Parts::default();
                        biped_pauldron(&mut parts, side, body, PauldronFinish::STEEL);
                        let mut materials = Assets::<StandardMaterial>::default();
                        let mut meshes = Assets::<Mesh>::default();
                        let model = parts.finish(
                            &mut meshes,
                            &crate::props::PropMaterials::new(&mut materials),
                        );
                        let mut minimum = f32::INFINITY;
                        for part in &model.parts {
                            let mesh = meshes.get(&part.mesh).unwrap();
                            let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                            else {
                                panic!("plate positions")
                            };
                            let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
                            for tri in indices.as_chunks::<3>().0 {
                                let v = [tri[0], tri[1], tri[2]].map(|i| Vec3::from(positions[i]));
                                // Facet interiors must clear the body too; checking
                                // only ring vertices would miss chords through it.
                                for at in [
                                    v[0],
                                    v[1],
                                    v[2],
                                    (v[0] + v[1] + v[2]) / 3.0,
                                    (v[0] + v[1]) * 0.5,
                                    (v[1] + v[2]) * 0.5,
                                    (v[2] + v[0]) * 0.5,
                                ] {
                                    minimum = minimum.min(arm.distance(at));
                                }
                            }
                        }
                        assert!(minimum >= 0.003, "shoulder plate penetrates arm: {kind:?}, woman={woman}, build={build}, side={side}, clearance={minimum}");
                    }
                }
            }
        }
    }

    #[test]
    fn art_contract_buckle_has_open_windows_a_frame_and_a_tongue() {
        let mut parts = Parts::default();
        buckle_frame(
            &mut parts.metal,
            Vec3::ZERO,
            Quat::IDENTITY,
            Vec2::new(0.034, 0.027),
            GILT,
        );
        let mut materials = Assets::<StandardMaterial>::default();
        let mut meshes = Assets::<Mesh>::default();
        let model = parts.finish(
            &mut meshes,
            &crate::props::PropMaterials::new(&mut materials),
        );
        // Orthographic rays through the hardware's local face. Ignore
        // projected edge-on triangles; visible metal must bound real openings.
        let metal_at = |point: Vec2| {
            model.parts.iter().any(|part| {
                let mesh = meshes.get(&part.mesh).unwrap();
                let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("buckle positions")
                };
                let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
                indices.as_chunks::<3>().0.iter().any(|tri| {
                    let v = [tri[0], tri[1], tri[2]].map(|i| Vec3::from(positions[i]).truncate());
                    let cross = |a: Vec2, b: Vec2, c: Vec2| (b - a).perp_dot(c - a);
                    if cross(v[0], v[1], v[2]).abs() < 1e-9 {
                        return false;
                    }
                    let d = [
                        cross(v[0], v[1], point),
                        cross(v[1], v[2], point),
                        cross(v[2], v[0], point),
                    ];
                    d.iter().all(|&x| x >= -1e-9) || d.iter().all(|&x| x <= 1e-9)
                })
            })
        };
        assert!(
            metal_at(Vec2::new(0.032, 0.0)),
            "the side frame carries the strap"
        );
        assert!(metal_at(Vec2::ZERO), "the tongue crosses the middle");
        for side in [-1.0, 1.0] {
            assert!(
                !metal_at(Vec2::new(side * 0.012, 0.011)),
                "leather must show through both buckle windows"
            );
        }
    }

    #[test]
    fn art_contract_armored_baldric_has_no_overlapping_folds() {
        let look = Look::with_choice(
            CreatureModel::Human,
            2,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let body = HumanoidBody::resolve(&look);
        let plate = torso_garment(body, TorsoMaterial::Plate, true);
        let mut parts = Parts::default();
        fitted_baldric(
            &mut parts,
            &plate,
            body,
            Baldric {
                color: LEATHER,
                reverse: true,
                buckle: true,
            },
            EMBLEM_FIELD_OFFSET,
        );
        // Inspect the front strip alone. A camera ray through an unfolded, closed
        // strip enters and exits it once; extra depth layers expose a fold.
        parts.metal = Builder::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let mut meshes = Assets::<Mesh>::default();
        let model = parts.finish(
            &mut meshes,
            &crate::props::PropMaterials::new(&mut materials),
        );
        let mut triangles = Vec::new();
        for part in &model.parts {
            let mesh = meshes.get(&part.mesh).unwrap();
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("strap positions")
            };
            let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
            triangles.extend(
                indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|tri| tri.map(|i| Vec3::from(positions[i]))),
            );
        }
        let mut sampled = 0;
        for iy in 0..70 {
            for ix in 0..60 {
                let point = Vec2::new(-0.15 + ix as f32 * 0.005, 0.05 + iy as f32 * 0.005);
                let mut depths = Vec::new();
                for &[a, b, c] in &triangles {
                    let (a2, b2, c2) = (a.truncate(), b.truncate(), c.truncate());
                    let area = (b2 - a2).perp_dot(c2 - a2);
                    if area.abs() < 1e-9 {
                        continue;
                    }
                    let u = (b2 - point).perp_dot(c2 - point) / area;
                    let v = (c2 - point).perp_dot(a2 - point) / area;
                    let w = 1.0 - u - v;
                    if u >= 0.0 && v >= 0.0 && w >= 0.0 {
                        let depth = u * a.z + v * b.z + w * c.z;
                        if depth > 0.0 {
                            depths.push(depth);
                        }
                    }
                }
                depths.sort_by(f32::total_cmp);
                depths.dedup_by(|a, b| (*a - *b).abs() < 0.0005);
                if !depths.is_empty() {
                    sampled += 1;
                }
                assert!(
                    depths.len() <= 2,
                    "strap folds over itself at {point}: {} depth layers",
                    depths.len()
                );
            }
        }
        assert!(
            sampled > 100,
            "sample a substantial area of the generated strap"
        );
    }

    #[test]
    fn art_contract_baldric_reaches_the_shoulder_and_waist_band() {
        let look = Look::with_choice(
            CreatureModel::Human,
            2,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let body = HumanoidBody::resolve(&look);
        let plate = torso_garment(body, TorsoMaterial::Plate, true);
        let mut parts = Parts::default();
        fitted_baldric(
            &mut parts,
            &plate,
            body,
            Baldric {
                color: LEATHER,
                reverse: true,
                buckle: true,
            },
            EMBLEM_FIELD_OFFSET,
        );
        let (low, high) = parts.satin.bounds();
        assert!(
            high.y >= body.shoulder(1.0).y - 0.025,
            "strap must reach the shoulder, not stop on the chest: {high}"
        );
        assert!(
            low.y <= 0.02 && low.y > -0.03,
            "strap must finish within the waist band: {low}"
        );
    }

    #[test]
    fn art_contract_baldric_is_one_closed_loop_without_open_seams() {
        use std::collections::{BTreeMap, BTreeSet};
        let look = Look::with_choice(
            CreatureModel::Human,
            2,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let body = HumanoidBody::resolve(&look);
        let plate = torso_garment(body, TorsoMaterial::Plate, true);
        let mut parts = Parts::default();
        fitted_baldric(
            &mut parts,
            &plate,
            body,
            Baldric {
                color: LEATHER,
                reverse: true,
                buckle: true,
            },
            EMBLEM_FIELD_OFFSET,
        );
        parts.metal = Builder::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let mut meshes = Assets::<Mesh>::default();
        let model = parts.finish(
            &mut meshes,
            &crate::props::PropMaterials::new(&mut materials),
        );
        let mut vertices = BTreeMap::new();
        let mut edges = BTreeMap::<[usize; 2], usize>::new();
        let mut faces = 0;
        for part in &model.parts {
            let mesh = meshes.get(&part.mesh).unwrap();
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("strap positions")
            };
            let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
            for tri in indices.as_chunks::<3>().0 {
                let tri = tri.map(|i| {
                    let key = positions[i].map(|v| (v as f64 * 1_000_000.0).round() as i64);
                    let next = vertices.len();
                    *vertices.entry(key).or_insert(next)
                });
                assert!(
                    tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0],
                    "no collapsed strap faces"
                );
                faces += 1;
                for [a, b] in [[tri[0], tri[1]], [tri[1], tri[2]], [tri[2], tri[0]]] {
                    *edges.entry([a.min(b), a.max(b)]).or_default() += 1;
                }
            }
        }
        assert!(!vertices.is_empty());
        assert!(
            edges.values().all(|&uses| uses == 2),
            "strap must have no open or non-manifold seams"
        );
        let mut neighbours = vec![Vec::new(); vertices.len()];
        for &[a, b] in edges.keys() {
            neighbours[a].push(b);
            neighbours[b].push(a);
        }
        let mut visited = BTreeSet::new();
        let mut pending = vec![0];
        while let Some(v) = pending.pop() {
            if visited.insert(v) {
                pending.extend(&neighbours[v]);
            }
        }
        assert_eq!(visited.len(), vertices.len(), "one continuous accessory");
        assert_eq!(
            vertices.len() + faces,
            edges.len(),
            "a closed strap must have one loop, not capped ends"
        );
    }

    #[test]
    fn art_contract_long_hair_falls_in_locks_and_tails_lie_along_the_nape() {
        let look = |woman: bool, hair: u8| {
            Look::with_choice(
                CreatureModel::Human,
                3,
                Some(Variant {
                    woman,
                    hair,
                    ..default()
                }),
            )
        };
        let mut long = Parts::default();
        hair(&mut long, &look(true, 0), true);
        let (low, high) = long.matte.bounds();
        assert!(low.y < -0.18, "long hair reaches well down the back: {low}");
        assert!(
            high.x > 0.14 && low.x < -0.14,
            "locks fall over both shoulders"
        );
        // Sample the emitted surface, not an analytic surrogate that can
        // remain green after the renderer changes representation.
        for k in -4..=4 {
            let x = k as f32 * 0.02;
            let behind = long
                .matte
                .outer_surface(Vec3::new(x, 0.05, 0.4), -Vec3::Z)
                .expect("rendered fall covers the nape");
            assert!(
                behind.z < -0.09,
                "the fall covers the nape at x {x}: {behind}"
            );
        }
        let tips = (0..=40)
            .map(|k| Vec3::new(-0.16 + k as f32 * 0.008, -0.19, -0.12))
            .filter(|&at| {
                let back = long.matte.outer_surface(at + Vec3::Z, -Vec3::Z);
                let front = long.matte.outer_surface(at - Vec3::Z, Vec3::Z);
                matches!((back, front), (Some(back), Some(front)) if back.z < at.z && front.z > at.z)
            })
            .count();
        assert!(
            tips > 0 && tips < 36,
            "the tips part into locks: {tips} of 41 inside"
        );
        let (low, high) = long.matte.bounds();
        assert!(
            high.z > 0.08 && low.y < -0.2,
            "locks lie forward over the chest: {high}"
        );
        let mut bob = Parts::default();
        hair(&mut bob, &look(true, 4), true);
        let (low, _) = bob.matte.bounds();
        assert!(
            low.y > -0.02 && low.y < 0.06,
            "a bob ends at the jaw: {low}"
        );
        let mut tied = Parts::default();
        hair(&mut tied, &look(false, 4), true);
        let (low, _) = tied.matte.bounds();
        assert!(
            low.z > -0.18,
            "a tied tail lies along the nape, not jutting back: {low}"
        );
    }

    #[test]
    fn art_contract_adult_brows_stay_seated_on_the_resolved_forehead() {
        use bevy::mesh::VertexAttributeValues;
        for model in [
            CreatureModel::Human,
            CreatureModel::Nymph,
            CreatureModel::Medusa,
            CreatureModel::Orc,
            CreatureModel::Vampire,
        ] {
            for build in 0..3 {
                let look = Look::with_choice(
                    model,
                    42,
                    Some(Variant {
                        woman: true,
                        build,
                        ..default()
                    }),
                );
                let head = face_shape(&look, true).form;
                let mut parts = Parts::default();
                face_brows(&mut parts, &look, &head);
                let mut materials = Assets::<StandardMaterial>::default();
                let materials = crate::props::PropMaterials::new(&mut materials);
                let mut meshes = Assets::<Mesh>::default();
                let model_mesh = parts.finish(&mut meshes, &materials);
                let mut samples = 0;
                for part in &model_mesh.parts {
                    let mesh = meshes.get(&part.mesh).unwrap();
                    let Some(VertexAttributeValues::Float32x3(points)) =
                        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        panic!("brow positions")
                    };
                    let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                    for triangle in indices.as_chunks::<3>().0 {
                        let q = triangle.map(|i| Vec3::from_array(points[i]));
                        for at in [
                            q[0],
                            q[1],
                            q[2],
                            (q[0] + q[1]) * 0.5,
                            (q[1] + q[2]) * 0.5,
                            (q[2] + q[0]) * 0.5,
                            (q[0] + q[1] + q[2]) / 3.0,
                        ] {
                            let gap = head.distance(at);
                            assert!(
                                (-0.0007..=0.0055).contains(&gap),
                                "{model:?}/{build}: brow must follow forehead, gap={gap} at={at}"
                            );
                            assert!(
                                at.y > 0.182,
                                "{model:?}/{build}: brow meets existing upper lid at {at}"
                            );
                            samples += 1;
                        }
                    }
                }
                assert!(samples > 100, "inspect actual emitted brow surfaces");
            }
        }
    }

    #[test]
    fn art_contract_adult_eye_openings_are_almonds_with_contained_irises() {
        use bevy::mesh::VertexAttributeValues;
        let look = Look::with_choice(
            CreatureModel::Human,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let head = face_shape(&look, true).form;
        let white = Vec3::new(0.82, 0.81, 0.76);
        let iris = Vec3::new(0.12, 0.43, 0.69);
        let mut parts = Parts::default();
        soft_eyes(
            &mut parts,
            Vec3::new(0.0, 0.16, 0.088),
            0.038,
            0.0158,
            iris,
            &look,
            &head,
        );
        let mut material_assets = Assets::<StandardMaterial>::default();
        let materials = crate::props::PropMaterials::new(&mut material_assets);
        let mut meshes = Assets::<Mesh>::default();
        let model = parts.finish(&mut meshes, &materials);
        let linear = |c: Vec3| {
            let c = Color::srgb(c.x, c.y, c.z).to_linear();
            Vec3::new(c.red, c.green, c.blue).normalize()
        };
        let triangles = |pigment: Vec3| {
            let mut result = Vec::new();
            for part in &model.parts {
                let mesh = meshes.get(&part.mesh).unwrap();
                let Some(VertexAttributeValues::Float32x3(points)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("eye positions")
                };
                let Some(VertexAttributeValues::Float32x4(colors)) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!("eye colors")
                };
                let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                for tri in indices.as_chunks::<3>().0 {
                    if tri.iter().all(|&i| {
                        (Vec3::from_array(colors[i][..3].try_into().unwrap()).normalize()
                            - linear(pigment))
                        .length()
                            < 0.0001
                    }) {
                        result.push(tri.map(|i| Vec3::from_array(points[i])));
                    }
                }
            }
            assert!(!result.is_empty(), "positive pigment witness {pigment}");
            result
        };
        let whites = triangles(white);
        let irises = triangles(iris);
        for side in [-1.0, 1.0] {
            let points: Vec<_> = whites
                .iter()
                .flatten()
                .copied()
                .filter(|p| p.x * side > 0.0)
                .collect();
            let low = points
                .iter()
                .copied()
                .fold(Vec3::splat(f32::INFINITY), Vec3::min);
            let high = points
                .iter()
                .copied()
                .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
            let aspect = (high.y - low.y) / (high.x - low.x);
            assert!(
                (0.25..=0.52).contains(&aspect),
                "adult almond opening aspect={aspect}"
            );
        }
        let contains = |at: Vec2| {
            whites.iter().any(|tri| {
                let [a, b, c] = tri.map(Vec3::truncate);
                let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
                let d = cross(b - a, c - a);
                if d.abs() < 1e-12 {
                    return false;
                }
                let v = cross(at - a, c - a) / d;
                let w = cross(b - a, at - a) / d;
                v >= -0.0001 && w >= -0.0001 && v + w <= 1.0001
            })
        };
        for q in irises {
            for at in [
                q[0],
                q[1],
                q[2],
                (q[0] + q[1]) * 0.5,
                (q[1] + q[2]) * 0.5,
                (q[2] + q[0]) * 0.5,
                (q[0] + q[1] + q[2]) / 3.0,
            ] {
                assert!(
                    contains(at.truncate()),
                    "iris escapes emitted white at {at}"
                );
            }
        }
    }

    #[test]
    fn art_contract_glowing_eyes_keep_their_lids_and_light_only_the_iris() {
        let mut look = Look::with_choice(
            CreatureModel::Human,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let head = face_shape(&look, true).form;
        look.skin = SKIN;
        look.eyes = Some(Accent::Danger);
        let mut glowing = Parts::default();
        soft_eyes(
            &mut glowing,
            Vec3::new(0.0, 0.16, 0.088),
            0.04,
            0.0158,
            Vec3::splat(0.3),
            &look,
            &head,
        );
        assert_eq!(glowing.accent, Some(Accent::Danger));
        assert!(!glowing.glow.is_empty(), "the iris glows");
        assert!(
            !glowing.matte.is_empty(),
            "lids, lashes and the white stay solid"
        );
        look.v.woman = false;
        look.eyes = None;
        let mut plain = Parts::default();
        soft_eyes(
            &mut plain,
            Vec3::new(0.0, 0.16, 0.088),
            0.04,
            0.0145,
            Vec3::splat(0.3),
            &look,
            &head,
        );
        assert!(plain.glow.is_empty() && plain.accent.is_none());
    }

    #[test]
    fn art_contract_structured_front_is_continuous_and_keeps_a_fitted_waist() {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Human,
                42,
                Some(Variant {
                    woman: true,
                    build,
                    ..default()
                }),
            );
            let body = HumanoidBody::resolve(&look);
            let leather = torso_garment(body, TorsoMaterial::Leather, true);
            let plate = torso_garment(body, TorsoMaterial::Plate, true);
            let front =
                |shape: &crate::sdf::Sculpt, x, y| shape.onto(Vec3::new(x, y, 0.6), Vec3::NEG_Z).z;
            let apex = body.bust.unwrap().apex(1.0);
            let centre = front(&plate, 0.0, apex.y);
            let side = front(&plate, apex.x, apex.y);
            assert!(
                centre >= side - 0.01,
                "plate must span the central chest valley"
            );
            assert!(
                centre > front(&leather, 0.0, apex.y),
                "materials need different construction"
            );
            assert!(
                front(&plate, 0.0, 0.03) < centre * 0.85,
                "waist must remain fitted"
            );
            for x in [-0.08, 0.0, 0.08] {
                let at = plate.onto(Vec3::new(x, apex.y, 0.6), Vec3::NEG_Z);
                assert!(at.is_finite() && plate.distance(at).abs() < 0.001);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Building rigs.

/// Only private meshes whose positions are rewritten on the CPU need a
/// separate material frame. Rigid and GPU-skinned parts use vertex.position.
pub(super) fn capture_rest_positions(mesh: &mut Mesh) {
    let positions = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .expect("a deforming surface has positions")
        .clone();
    mesh.insert_attribute(crate::surface::REST_POSITION, positions);
}

/// Both kinds of source can be shared across appearances. Only compact,
/// frequently repeated families get priority in the worker's bounded cache.
enum JointSource {
    Frequent(String),
    Ordinary(String),
}

struct Kit<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    library: &'a mut PropLibrary,
    meshes: &'a mut Assets<Mesh>,
    rig: Rig,
    keys: ModelKeys<'a>,
    /// The cache identity of parts that only some of the outfit shapes:
    /// the head (by its resolved adornments and neck coverage) and
    /// hanging hair (by its resolved cap envelope). Redressing reuses
    /// them when those actual dependencies remain unchanged.
    head_key: String,
    head_recipe: head::Recipe,
    hair_key: String,
    /// Every part is drawn translucent (a phantom).
    ghost: bool,
    /// Resolve once so joint profiling and the independent hair rig agree.
    loose_hair: bool,
    /// Only wraparound equipment capes need hand contacts beyond legacy hair profiles.
    study_hand_contacts: bool,
    /// Only a dependent study mantle needs the actual head at its collar.
    study_head_contacts: bool,
    /// Source models retained only when an outfit requests fitted arm details.
    fit_arm_details: bool,
    fitted_arms: [Option<Model>; 2],
    /// Composed shin silhouette, collected only for dependent long relief panels.
    shin_profiles: super::visual_contact::LimbProfiles,
    /// Composed upper leg profile, only for dependent tunics.
    thigh_profiles: super::visual_contact::LimbProfiles,
}

impl Kit<'_, '_, '_> {
    fn cloak(&mut self, parent: Entity, recipe: super::cloak::Recipe) -> Entity {
        if recipe.free_sheet() {
            let skin = super::cloak::skin_free_sheet(
                self.commands,
                self.library,
                self.meshes,
                parent,
                &recipe,
                self.ghost,
            );
            let entity = skin.pivot;
            self.rig.drapes.push((entity, Drape::Cloak));
            self.rig.high_back = Some(Box::new(skin));
            return entity;
        }
        let cloak = super::cloak::spawn(
            self.commands,
            self.library,
            self.meshes,
            parent,
            recipe,
            self.ghost,
        );
        let entity = cloak.entity;
        self.rig.drapes.push((entity, Drape::Cloak));
        self.rig.cloaks.push(cloak);
        if self.rig.cloaks.len() > 1 {
            super::cloak::place_layers(&mut self.rig.cloaks, |_| Some(Quat::IDENTITY), self.meshes);
        }
        entity
    }
    /// A joint at a rest offset from its parent, carrying one cached part.
    fn joint(
        &mut self,
        j: J,
        parent: Entity,
        at: Vec3,
        part: &str,
        build: impl FnOnce(&mut Parts),
    ) -> Entity {
        let study_ground_support =
            matches!(
                self.rig.model,
                CreatureModel::Hellhound | CreatureModel::DragonWhelp
            ) && matches!(j, J::Head | J::Jaw | J::SecondHead | J::SecondJaw)
                || self.rig.plan == Plan::Arthropod
                || self.rig.model == CreatureModel::Drider;
        let model = self.part(part, |parts| {
            build(parts);
            parts.study_ground_support |= study_ground_support;
        });
        self.attach_joint(j, parent, at, model)
    }

    /// The source key includes every input baked into this rigid surface.
    /// Keep joint placement and pose state local to the current rig.
    fn shared_joint(
        &mut self,
        joint: J,
        parent: Entity,
        at: Vec3,
        source: JointSource,
        build: impl FnOnce(&mut Parts),
    ) -> Entity {
        let model = self.shared_model(source, build);
        self.attach_joint(joint, parent, at, model)
    }

    fn shared_model(&mut self, source: JointSource, build: impl FnOnce(&mut Parts)) -> Model {
        debug_assert!(!self.ghost);
        let surfaces = self.library.surfaces.clone();
        let parts = || {
            let mut parts = Parts::creature(surfaces);
            build(&mut parts);
            parts
        };
        match source {
            JointSource::Frequent(key) => self.library.get_shared(key, self.meshes, parts),
            JointSource::Ordinary(key) => self.library.get(key, self.meshes, parts),
        }
    }

    fn attach_joint(&mut self, j: J, parent: Entity, at: Vec3, model: Model) -> Entity {
        let e = self
            .commands
            .spawn((Transform::from_translation(at), Visibility::default()))
            .id();
        let proportion = storybook_part(self.rig.plan, j);
        if let Some(points) = model.ground_support.as_ref() {
            self.rig
                .ground_support
                .push(super::anatomy::JointFloorSupport {
                    joint: j,
                    parent: self.rig.joints.iter().position(|e| *e == Some(parent)),
                    points: points.iter().map(|point| *point * proportion).collect(),
                });
        }
        if self.fit_arm_details {
            let side = match j {
                J::ArmL => Some(GripSide::Left),
                J::ArmR => Some(GripSide::Right),
                _ => None,
            };
            if let Some(side) = side {
                self.fitted_arms[side.index()] = Some(model.clone());
            }
        }
        // A high-back panel uses its own joints. Build contact profiles
        // only when a dependent garment needs them, but retain source
        // geometry for biped parts a later composition can reuse.
        let arm_path: Option<&[J]> = match j {
            J::ArmL => Some(&[J::ArmL]),
            J::ArmR => Some(&[J::ArmR]),
            J::ForeL => Some(&[J::ArmL, J::ForeL]),
            J::ForeR => Some(&[J::ArmR, J::ForeR]),
            _ => None,
        };
        if let Some(path) = arm_path {
            if self.loose_hair || self.study_hand_contacts {
                self.rig
                    .visual_contacts
                    .push(super::visual_contact::Part::from_model(
                        path.to_vec(),
                        &model,
                        self.meshes,
                        proportion,
                        self.study_hand_contacts,
                    ));
            } else {
                self.retain_deferred_contact_source(&model);
            }
        }
        let apron_path: Option<&[J]> = match j {
            J::LegL => Some(&[J::LegL]),
            J::LegR => Some(&[J::LegR]),
            J::ShinL => Some(&[J::LegL, J::ShinL]),
            J::ShinR => Some(&[J::LegR, J::ShinR]),
            J::FootL => Some(&[J::LegL, J::ShinL, J::FootL]),
            J::FootR => Some(&[J::LegR, J::ShinR, J::FootR]),
            _ => None,
        };
        if let Some(path) = apron_path {
            let shin_side = match j {
                J::ShinL => Some(0),
                J::ShinR => Some(1),
                _ => None,
            }
            .filter(|_| {
                self.rig
                    .hip_garments
                    .iter()
                    .any(super::skirt_motion::Panel::wants_shin_profiles)
            });
            let thigh_side = match j {
                J::LegL => Some(0),
                J::LegR => Some(1),
                _ => None,
            }
            .filter(|_| {
                self.rig
                    .hip_garments
                    .iter()
                    .any(super::skirt_motion::Panel::wants_thigh_profiles)
            });
            let apron = !self.rig.aprons.is_empty();
            if apron || shin_side.is_some() || thigh_side.is_some() {
                let part = super::visual_contact::Part::from_model(
                    path.to_vec(),
                    &model,
                    self.meshes,
                    proportion,
                    apron,
                );
                if let Some(side) = shin_side {
                    self.shin_profiles[side] = part.compact_cylinders();
                }
                if let Some(side) = thigh_side {
                    self.thigh_profiles[side] = part.compact_cylinders();
                }
                if apron {
                    self.rig.apron_contacts.push(part);
                }
            } else {
                self.retain_deferred_contact_source(&model);
            }
        }
        if j == J::Head && self.study_head_contacts {
            self.rig
                .cloth_head_contacts
                .push(super::visual_contact::Part::from_model(
                    vec![J::Head],
                    &model,
                    self.meshes,
                    proportion,
                    true,
                ));
        }

        if model.soft.is_empty() {
            self.commands
                .entity(e)
                .with_children(|p| model.attach_scaled(p, proportion));
        } else {
            model.attach_soft(self.commands, e, proportion);
        }
        self.commands.entity(parent).add_child(e);
        self.rig.joints[j as usize] = Some(e);
        self.rig.rest[j as usize] = at;
        e
    }

    /// Share the one composed contact profile with every retained long
    /// layer, including details attached after the legs were built.
    fn finish_leg_profiles(&mut self) {
        if self.shin_profiles.iter().any(|p| !p.is_empty()) {
            let profiles = std::sync::Arc::new(std::mem::take(&mut self.shin_profiles));
            for panel in &mut self.rig.hip_garments {
                panel.attach_shin_profiles(&profiles);
            }
        }
        if self.thigh_profiles.iter().any(|p| !p.is_empty()) {
            let profiles = std::sync::Arc::new(std::mem::take(&mut self.thigh_profiles));
            let roots = [
                self.rig.rest[J::LegL as usize],
                self.rig.rest[J::LegR as usize],
            ];
            for panel in &mut self.rig.hip_garments {
                panel.attach_thigh_profiles(&profiles, roots);
            }
        }
    }

    /// Cache keys can survive a change of outfit. Retain the CPU source
    /// for limbs that can later become cloth-contact owners, without
    /// constructing a profile until that dependency actually exists.
    fn retain_deferred_contact_source(&mut self, model: &Model) {
        if self.rig.plan == Plan::Biped {
            for part in &model.parts {
                super::retained_mesh(self.meshes, &part.mesh);
            }
        }
    }

    fn part(&mut self, part: &str, build: impl FnOnce(&mut Parts)) -> Model {
        self.part_prepared(part, build, |_| {})
    }

    fn part_prepared(
        &mut self,
        part: &str,
        build: impl FnOnce(&mut Parts),
        prepare_mesh: impl Fn(&mut Mesh),
    ) -> Model {
        let surfaces = self.library.surfaces.clone();
        // A phantom's face and hair stay solid, as on its sheet, so its
        // hair can never show through its face; the rest is translucent.
        // Long hair hangs as its own part, and stays solid with the head.
        let hair_part = part == "hair" || part.starts_with("hair/");
        let ghost = self.ghost && part != "head" && !hair_part;
        self.library.get_prepared(
            format!(
                "creature/{}/{part}",
                match part {
                    "head" | "brow-l" | "brow-r" | "eyelids" => &self.head_key,
                    _ if hair_part => &self.hair_key,
                    _ => self.keys.for_part(part),
                }
            ),
            self.meshes,
            || {
                let mut p = Parts::creature(surfaces);
                build(&mut p);
                if ghost {
                    p.ghostify();
                }
                p
            },
            prepare_mesh,
        )
    }

    /// Hanging cloth on its own entity, swung by the animation.
    fn drape(
        &mut self,
        parent: Entity,
        at: Transform,
        kind: Drape,
        part: &str,
        build: impl FnOnce(&mut Parts),
    ) {
        self.drape_scaled(parent, at, kind, part, Vec3::ONE, build);
    }

    /// A drape carrying the Storybook proportion of the part it hangs from,
    /// as if it were still built into that part.
    fn drape_scaled(
        &mut self,
        parent: Entity,
        at: Transform,
        kind: Drape,
        part: &str,
        proportion: Vec3,
        build: impl FnOnce(&mut Parts),
    ) -> Entity {
        let model = self.part(part, build);
        let e = self.commands.spawn((at, Visibility::default())).id();
        self.commands
            .entity(e)
            .with_children(|p| model.attach_scaled(p, proportion));
        self.commands.entity(parent).add_child(e);
        self.rig.drapes.push((e, kind));
        e
    }

    /// Only the fitted copies are drawn. Keep the shared template on the CPU
    /// and separate from any rigid version of the same outfit part.
    fn private_garment(&mut self, part: &str, build: impl FnOnce(&mut Parts)) -> Model {
        use bevy::asset::RenderAssetUsages;
        let mut model = self.part_prepared(&format!("template/{part}"), build, |mesh| {
            mesh.asset_usage = RenderAssetUsages::MAIN_WORLD;
        });
        for part in &mut model.parts {
            let mut private = self
                .meshes
                .get(&part.mesh)
                .expect("garment template")
                .clone();
            private.asset_usage |= RenderAssetUsages::RENDER_WORLD;
            capture_rest_positions(&mut private);
            part.mesh = self.meshes.add(private);
        }
        model
    }

    /// Moving hip cloth owns its meshes, while materials and authored
    /// templates stay cached. Attachment and lower drape motion are separate.
    fn hip_garment(
        &mut self,
        parent: Entity,
        kind: Drape,
        part: &str,
        proportion: Vec3,
        fit: skirt_motion::PanelFit,
        build: impl FnOnce(&mut Parts),
    ) -> Entity {
        let model = self.private_garment(part, build);
        let entity = self
            .commands
            .spawn((Transform::IDENTITY, Visibility::default()))
            .id();
        self.commands.entity(entity).with_children(|p| {
            for part in &model.parts {
                p.spawn((
                    Mesh3d(part.mesh.clone()),
                    MeshMaterial3d(part.material.clone()),
                    Transform::from_scale(proportion),
                    bevy::camera::primitives::Aabb {
                        center: bevy::math::Vec3A::new(0.0, -0.3, 0.0),
                        half_extents: bevy::math::Vec3A::splat(2.0),
                    },
                    crate::picking::LooseBounds,
                ));
            }
        });
        self.commands.entity(parent).add_child(entity);
        for part in &model.parts {
            self.rig.hip_garments.push(
                super::skirt_motion::Panel::new(entity, part.mesh.clone(), proportion, self.meshes)
                    .with_motion(fit.motion)
                    .with_shin_profile_dependency(fit.shin_mesh_contact)
                    .with_thigh_profile_dependency(fit.thigh_mesh_contact)
                    .with_belt_anchor(fit.belt)
                    .with_front_swing(kind, fit.swing_ease),
            );
        }
        self.rig.drapes.push((entity, kind));
        entity
    }

    /// Cache a dependent detail against the actual rendered arm's local
    /// surface, including the renderer's per-body part scale. No geometry
    /// sampling is performed for an already cached attachment.
    fn fitted_arm_part(
        &mut self,
        side: GripSide,
        part: &str,
        build: impl FnOnce(&mut Parts, &Builder),
    ) {
        let arm = side.arm_chain()[0];
        let Some(joint) = self.rig.joint(arm) else {
            return;
        };
        let Some(source) = self.fitted_arms[side.index()].as_ref() else {
            return;
        };
        let scale = storybook_part(self.rig.plan, arm);
        let key = format!("creature/{}/fitted/{part}", self.keys.for_part(part));
        let surfaces = self.library.surfaces.clone();
        let ghost = self.ghost;
        let model = self.library.get_prepared_with_meshes(
            key,
            self.meshes,
            |meshes| {
                let mut faces = Vec::new();
                for part in &source.parts {
                    let mesh = super::retained_mesh(meshes, &part.mesh);
                    super::visual_contact::append_mesh_faces(mesh, |p| p * scale, &mut faces);
                }
                let mut support = Builder::default();
                for tri in faces {
                    support.tri(tri, Vec3::ONE);
                }
                let mut parts = Parts::creature(surfaces);
                build(&mut parts, &support);
                if ghost {
                    parts.ghostify();
                }
                parts
            },
            |_| {},
        );
        self.attach_model(joint, Transform::IDENTITY, part, model);
    }

    fn attach(
        &mut self,
        parent: Entity,
        at: Transform,
        part: &str,
        build: impl FnOnce(&mut Parts),
    ) {
        let model = self.part(part, build);
        self.attach_model(parent, at, part, model);
    }

    /// Attach a rigid detail authored in the owning body's unscaled joint
    /// coordinates. Unlike a free accessory, it must follow the same
    /// storybook proportions as the surface it was fitted against.
    fn attach_fitted_joint(&mut self, joint: J, part: &str, build: impl FnOnce(&mut Parts)) {
        let parent = self
            .rig
            .joint(joint)
            .expect("fitted detail needs its owning joint");
        let proportion = storybook_part(self.rig.plan, joint);
        self.attach(parent, Transform::from_scale(proportion), part, build);
    }

    fn attach_model(&mut self, parent: Entity, at: Transform, part: &str, model: Model) {
        // Biped hands are attached beneath a separately scaled grip, not built
        // by joint(). The cached mesh bounds survive GPU extraction, so fit
        // contact targets to the actual palm/glove, without retaining vertices.
        let side = match part {
            "handl" => Some(GripSide::Left),
            "handr" => Some(GripSide::Right),
            _ => None,
        };
        if let Some(side) = side.filter(|side| self.rig.joint(side.joint()) == Some(parent)) {
            if self.rig.plan == Plan::Biped {
                self.rig.palm_reach[side.index()] = model
                    .parts
                    .iter()
                    .filter_map(|part| part.bounds.as_ref())
                    .map(|b| b.half_extents.y - b.center.y)
                    .fold(0.0, f32::max)
                    * super::anatomy::HAND_SCALE;
            }
            if self.study_hand_contacts {
                self.rig
                    .visual_contacts
                    .push(super::visual_contact::Part::from_model(
                        side.arm_chain().to_vec(),
                        &model,
                        self.meshes,
                        at.scale,
                        self.study_hand_contacts,
                    ));
            }
        }

        let e = self.commands.spawn((at, Visibility::default())).id();
        let proportion = if part == "cloak" {
            Vec3::new(1.18, 1.0, 1.0)
        } else {
            Vec3::ONE
        };
        self.commands
            .entity(e)
            .with_children(|p| model.attach_scaled(p, proportion));
        self.commands.entity(parent).add_child(e);
    }
}

fn model_key(look: &Look) -> String {
    // Authored recipe overrides may share the same catalog ID.
    match &look.outfit {
        Some(recipe) => format!("{}:recipe:{recipe:?}", look.key),
        None => look.key.clone(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PartProjection {
    equipment: Equipment,
    livery: Option<tor_protocol::livery::Livery>,
    grips: [bool; 2],
}

/// Resolve each distinct part recipe once per spawn. Each hand contributes
/// only its own grip shape, alongside the equipment and livery it actually uses.
struct ModelKeys<'a> {
    look: &'a Look,
    full: String,
    head_changes_body: bool,
    subsets: Vec<(PartProjection, String)>,
}

impl<'a> ModelKeys<'a> {
    fn new(look: &'a Look) -> Self {
        Self {
            look,
            full: model_key(look),
            head_changes_body: look.plan == Plan::Biped
                && Composition::head_slot_changes_body(look),
            subsets: Vec::new(),
        }
    }

    fn for_part(&mut self, part: &str) -> &str {
        let gear = self.look.equipment;
        let grips = match part {
            "handr" => [self.look.grip_pose[0], false],
            "handl" => [false, self.look.grip_pose[1]],
            _ => [false; 2],
        };
        if self.look.plan != Plan::Biped || (gear.is_empty() && self.look.livery.is_none()) {
            return self.projected(gear, self.look.livery, grips);
        }
        // Retain the complete recipe for unknown parts and moving cloth.
        // Gloves meet forearm sleeves, boots meet knee armor, and the
        // torso collar can change with the head and back slots.
        let mut selected = match part {
            "torso" | "hips" | "arml" | "armr" => Equipment {
                hands: None,
                feet: None,
                ..gear
            },
            "fore" | "forel" | "forer" => Equipment { feet: None, ..gear },
            "handl" | "handr" => Equipment {
                hands: gear.hands,
                ..default()
            },
            "leg" | "legl" | "legr" => Equipment {
                body: gear.body,
                ..default()
            },
            "shin" | "shinl" | "shinr" => Equipment {
                body: gear.body,
                feet: gear.feet,
                ..default()
            },
            "foot" => Equipment {
                feet: gear.feet,
                ..default()
            },
            _ => gear,
        };
        // The shield is its own prop. Only the left hand changes shape to
        // close around its grip, regardless of the paint on the shield.
        selected.shield = if part == "handl" {
            gear.shield.map(|_| Default::default())
        } else {
            None
        };
        selected.finishes = gear.finishes;
        if matches!(
            part,
            "torso" | "hips" | "arml" | "armr" | "fore" | "forel" | "forer" | "peplum"
        ) || part
            .strip_prefix("template/")
            .unwrap_or(part)
            .strip_prefix("skirt")
            .is_some_and(|index| index.bytes().all(|c| c.is_ascii_digit()))
        {
            selected.project_head_slot_for_body(self.head_changes_body);
        }
        selected.retain_worn_finishes();
        let dye = self.look.livery.and_then(|finish| {
            if self.look.style == Style::Sentinel && self.look.outfit.is_none() {
                // Light armor exposes the uniform sleeves. Preserve their
                // pigment in the fallback keys for layered arm meshes.
                if matches!(part, "arml" | "armr" | "fore" | "forel" | "forer")
                    && gear.body.is_some_and(|armor| !armor.articulated_limbs())
                {
                    Some(finish)
                } else {
                    insignia::for_part(finish, part)
                }
            } else {
                // Different styles put their fields and bindings on different
                // parts (including sleeves, leggings and spectral ribbons).
                Some(finish)
            }
        });
        self.projected(selected, dye, grips)
    }

    fn projected(
        &mut self,
        selected: Equipment,
        dye: Option<tor_protocol::livery::Livery>,
        grips: [bool; 2],
    ) -> &str {
        if selected == self.look.equipment
            && dye == self.look.livery
            && grips == self.look.grip_pose
        {
            return &self.full;
        }
        let part = PartProjection {
            equipment: selected,
            livery: dye,
            grips,
        };
        if let Some(i) = self
            .subsets
            .iter()
            .position(|(candidate, _)| *candidate == part)
        {
            return &self.subsets[i].1;
        }
        let mut projected = self.look.clone();
        projected.equipment = part.equipment;
        projected.livery = part.livery;
        projected.grip_pose = part.grips;
        projected.refresh_clothing_key();
        self.subsets.push((part, model_key(&projected)));
        &self.subsets.last().unwrap().1
    }
}

/// Spawn a creature's rig under `parent` (the actor's body entity).
pub fn spawn(
    commands: &mut Commands,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    parent: Entity,
    look: &Look,
) -> Rig {
    spawn_with_mount(
        commands,
        library,
        meshes,
        parent,
        look,
        CloakMount::HighBack,
    )
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum CloakMount {
    HighBack,
    #[cfg(test)]
    Wrapped,
}

pub(super) fn spawn_with_mount(
    commands: &mut Commands,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    parent: Entity,
    look: &Look,
    mount: CloakMount,
) -> Rig {
    let head_recipe = head::Recipe::resolve(look);
    let mut kit = Kit {
        commands,
        library,
        meshes,
        rig: Rig {
            model: look.model,
            plan: look.plan,
            detail: default(),
            humanoid: (look.plan == Plan::Biped).then(|| HumanoidBody::resolve(look)),
            joints: [None; JOINTS],
            rest: [Vec3::ZERO; JOINTS],
            segments: Vec::new(),
            wisp_flames: None,
            pendant_contacts: None,
            stride: look.stride,
            hunch: look.hunch,
            style: look.style,
            scale: look.scale,
            robe: None,
            aprons: Vec::new(),
            hip_garments: Vec::new(),
            hip_relief: None,
            apron_contacts: Vec::new(),
            cloaks: Vec::new(),
            high_back: None,
            hair: None,
            veil: None,
            visual_contacts: Vec::new(),
            cloth_head_contacts: Vec::new(),
            scalp_exposed: false,
            authored_grips: [false; 2],
            open_palms: look.open_palms(),
            palm_reach: [0.0; 2],
            ground_support: Vec::new(),
            shield: None,
            ankle_floor: 0.081,
            legs: 1.0,
            limb_roles: [LimbRole::Support; 4],
            girth: 0.2,
            drapes: Vec::new(),
            ghost_cloth: Vec::new(),
            skirt_layers: Vec::new(),
        },
        keys: ModelKeys::new(look),
        head_key: head_recipe.key(look),
        head_recipe,
        fit_arm_details: false,
        fitted_arms: [None, None],
        shin_profiles: default(),
        thigh_profiles: default(),
        hair_key: hair_envelope::cache_key(look),
        ghost: look.style.ghostly(),
        loose_hair: loose_fall(look),
        study_hand_contacts: mount != CloakMount::HighBack
            && look.plan == Plan::Biped
            && look.equipment.outerwear().is_some_and(|kind| {
                matches!(
                    kind.recipe().cut,
                    super::outfit::outerwear::OuterwearCut::Drape(_)
                )
            }),
        study_head_contacts: mount != CloakMount::HighBack
            && look.plan == Plan::Biped
            && look.equipment.outerwear().is_some_and(|kind| {
                matches!(
                    kind.recipe().cut,
                    super::outfit::outerwear::OuterwearCut::Drape(cut) if cut.shoulder_layer
                )
            }),
    };
    let lift = kit
        .commands
        .spawn((
            Transform::from_scale(Vec3::splat(look.scale)),
            Visibility::default(),
        ))
        .id();
    kit.commands.entity(parent).add_child(lift);
    kit.rig.joints[J::Lift as usize] = Some(lift);
    match look.plan {
        Plan::Arthropod => dungeon_parts::arthropod(&mut kit, lift, look),
        Plan::Rooted if look.model == CreatureModel::Tentacle => {
            dungeon_parts::tentacle(&mut kit, lift, look)
        }
        Plan::Floater if look.model == CreatureModel::MagicEye => {
            dungeon_parts::eye(&mut kit, lift, look)
        }
        Plan::Biped => biped(&mut kit, lift, look),
        Plan::Bird if look.style.flies() => rogue::flier(&mut kit, lift, look),
        Plan::Bird => bird(&mut kit, lift, look),
        Plan::Quadruped if look.style.rogue_beast() => rogue::beast(&mut kit, lift, look),
        Plan::Quadruped => quadruped(&mut kit, lift, look, false),
        Plan::Rooted => rogue::flytrap(&mut kit, lift, look),
        Plan::Centaur => quadruped(&mut kit, lift, look, true),
        Plan::Serpent => serpent(&mut kit, lift, look),
        Plan::Floater => floater(&mut kit, lift, look),
        Plan::Marker => {
            let marker = kit.part("placeholder", |p| {
                p.matte.blob(
                    Vec3::Y * 0.65,
                    Vec3::new(0.36, 0.55, 0.36),
                    0,
                    0.0,
                    Vec3::new(0.38, 0.6, 0.68),
                );
            });
            kit.commands
                .entity(lift)
                .with_children(|parent| marker.attach(parent));
        }
    }
    if let Some((color, intensity)) = look.light() {
        let at = if look.plan == Plan::Floater {
            Vec3::Y * 1.1
        } else {
            Vec3::Y * 1.2
        };
        let light = kit
            .commands
            .spawn((
                crate::render_profile::Glow,
                PointLight {
                    color,
                    intensity,
                    range: 5.0,
                    ..default()
                },
                Transform::from_translation(at),
            ))
            .id();
        kit.commands.entity(lift).add_child(light);
    }
    // Tag only the meshes directly attached to generated anatomical frames.
    // Held props have their own attachment frames, and labels/rings are outside
    // this set. Commands run after these children have been constructed.
    let mut frames: Vec<_> = kit.rig.joints.iter().flatten().copied().collect();
    if look.plan == Plan::Serpent {
        frames.extend(&kit.rig.segments);
    }
    if let Some(flames) = &kit.rig.wisp_flames {
        frames.extend(flames.iter().copied());
    }
    kit.commands.queue(move |world: &mut World| {
        for frame in frames {
            let children: Vec<_> = world
                .get::<Children>(frame)
                .map(|children| children.iter().collect())
                .unwrap_or_default();
            for child in children {
                if world.get::<Mesh3d>(child).is_some() {
                    world.entity_mut(child).insert(super::BodySurface);
                }
            }
        }
    });
    // A spectral body should not read as a solid silhouette on the floor.
    // Mark all of its generated meshes, including the solid face and hair
    // that keep the face legible. Later scene props are not part of this rig.
    if look.style == Style::Ghost {
        kit.commands.queue(move |world: &mut World| {
            let mut pending = vec![lift];
            while let Some(entity) = pending.pop() {
                if let Some(children) = world.get::<Children>(entity) {
                    pending.extend(children.iter());
                }
                if world.get::<Mesh3d>(entity).is_some() {
                    world
                        .entity_mut(entity)
                        .insert(bevy::light::NotShadowCaster);
                }
            }
        });
    }
    kit.rig
}

#[cfg(test)]
mod mantle_head_contact_tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;
    use std::sync::Arc;

    #[test]
    fn later_apron_reuses_leg_sources_after_gpu_extraction() {
        use super::super::rogue_tests::spawn_one;
        use bevy::{asset::RenderAssetUsages, ecs::world::CommandQueue};

        for model in [CreatureModel::Human, CreatureModel::Medusa] {
            let native = Look::with_choice(
                model,
                42,
                Some(Variant {
                    woman: true,
                    ..default()
                }),
            );
            let (mut world, rig, mut library, mut meshes) = spawn_one(&native);
            assert!(
                rig.apron_contacts.is_empty(),
                "native must not build apron profiles"
            );
            let legs = [J::LegL, J::LegR, J::ShinL, J::ShinR, J::FootL, J::FootR];
            let handles = |world: &World, rig: &Rig, meshes: &Assets<Mesh>| {
                legs.into_iter()
                    .flat_map(|joint| {
                        test_support::joint_meshes(world, rig, meshes, rig.joint(joint).unwrap())
                    })
                    .map(|part| world.get::<Mesh3d>(part.entity).unwrap().0.id())
                    .collect::<std::collections::HashSet<_>>()
            };
            let native_handles = handles(&world, &rig, &meshes);
            let mut extracted = 0;
            for (_, mesh) in meshes.iter_mut() {
                if !mesh.asset_usage.contains(RenderAssetUsages::MAIN_WORLD) {
                    mesh.take_gpu_data().unwrap();
                    extracted += 1;
                }
            }
            assert!(extracted > 0, "exercise actual GPU-only extraction");
            let mut equipment = Equipment::default();
            equipment.select("apron").unwrap();
            let parent = world.spawn(Transform::default()).id();
            let mut queue = CommandQueue::default();
            let dressed = spawn(
                &mut Commands::new(&mut queue, &world),
                &mut library,
                &mut meshes,
                parent,
                &native.equipped(equipment),
            );
            queue.apply(&mut world);
            assert_eq!(dressed.apron_contacts.len(), legs.len());
            assert!(dressed
                .apron_contacts
                .iter()
                .all(|part| part.retained_triangle_count() > 0));
            let dressed_handles = handles(&world, &dressed, &meshes);
            assert!(
                native_handles
                    .intersection(&dressed_handles)
                    .next()
                    .is_some(),
                "test must reuse a leg mesh across composition"
            );
        }
    }

    #[test]
    fn arm_profiles_follow_moving_hair_and_wrapped_cloth() {
        use super::super::rogue_tests::{spawn_one, spawn_wrapped};

        let mut equipment = Equipment::default();
        equipment.select("ornamental-cope").unwrap();
        for (hair, moving) in [(1, false), (0, true)] {
            let look = Look::with_choice(
                CreatureModel::Human,
                17,
                Some(Variant {
                    woman: true,
                    hair,
                    ..default()
                }),
            )
            .equipped(equipment);
            let (world, rig, _, meshes) = spawn_one(&look);
            assert!(rig.high_back.is_some());
            assert_eq!(rig.hair.is_some(), moving);
            assert_eq!(rig.visual_contacts.len(), if moving { 4 } else { 0 });
            assert!(rig
                .visual_contacts
                .iter()
                .all(|part| part.retained_triangle_count() == 0));

            // Arm sources can be shared across haircuts after render extraction.
            for arm in [J::ArmL, J::ArmR, J::ForeL, J::ForeR] {
                let joint = rig.joint(arm).unwrap();
                let parts = test_support::joint_meshes(&world, &rig, &meshes, joint);
                assert!(!parts.is_empty());
                assert!(parts.iter().all(|part| part
                    .mesh
                    .asset_usage
                    .contains(bevy::asset::RenderAssetUsages::MAIN_WORLD)));
            }

            // Use the study mantle for the wraparound contact path. The cope
            // attaches to high-back pins and has no wraparound collar.
            let mut mantle = Equipment::default();
            mantle.select("hooded-cloak").unwrap();
            let (_, wrapped, _, _) = spawn_wrapped(&look.equipped(mantle));
            assert_eq!(wrapped.visual_contacts.len(), 6);
            assert!(wrapped
                .visual_contacts
                .iter()
                .all(|part| part.retained_triangle_count() > 0));
        }
    }

    #[test]
    fn only_dependent_study_mantles_retain_head_geometry() {
        let base = Look::of(CreatureModel::Human, 17);
        let (_, native, _, _) = super::super::rogue_tests::spawn_wrapped(&base);
        assert!(native.cloth_head_contacts.is_empty());
        for (name, study, mantle) in [
            ("cloak", false, false),
            ("mummy-wrapping", false, false),
            ("hooded-cloak", true, false),
            ("coarse-mantelet", true, false),
            ("leather-cloak", true, true),
            ("ornamental-cope", true, true),
        ] {
            let mut equipment = Equipment::default();
            equipment.select(name).unwrap();
            let (_, rig, _, _) =
                super::super::rogue_tests::spawn_wrapped(&base.clone().equipped(equipment));
            assert_eq!(rig.cloth_head_contacts.len(), usize::from(mantle), "{name}");
            assert!(rig
                .cloth_head_contacts
                .iter()
                .all(|part| part.retained_triangle_count() > 0));
            assert_eq!(
                rig.visual_contacts.len(),
                if study {
                    6
                } else {
                    4 * usize::from(rig.hair.is_some())
                },
                "head support must not enter arm/hand or legacy hair contacts: {name}"
            );
        }
        let (_, other_plan, _, _) =
            super::super::rogue_tests::spawn_wrapped(&Look::of(CreatureModel::Centaur, 17));
        assert!(other_plan.cloth_head_contacts.is_empty());
    }

    #[test]
    fn mantle_head_contacts_match_rendered_geometry_after_pose_and_entity_remap() {
        let mut equipment = Equipment::default();
        equipment.select("leather-cloak").unwrap();
        let look = Look::with_choice(
            CreatureModel::Human,
            17,
            Some(Variant {
                woman: true,
                build: 2,
                ..default()
            }),
        )
        .equipped(equipment);
        let (mut world, mut rig, _, meshes) = super::super::rogue_tests::spawn_wrapped(&look);
        let head = rig.joint(J::Head).unwrap();
        let neutral =
            super::super::visual_contact::posed_triangles(&rig.cloth_head_contacts, |joint| {
                rig.joint(joint)
                    .and_then(|entity| world.get::<Transform>(entity))
                    .map(Transform::compute_affine)
            });
        assert_eq!(neutral.len(), 1);
        assert!(!neutral[0].triangles.is_empty());

        // Read the actual emitted mesh children, including their attachment
        // proportions, rather than reproducing the contact extraction recipe.
        let mut rendered_local = Vec::new();
        for rendered in test_support::joint_meshes(&world, &rig, &meshes, head) {
            let Some(VertexAttributeValues::Float32x3(points)) =
                rendered.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("head mesh must provide positions");
            };
            let indices: Vec<_> = rendered
                .mesh
                .indices()
                .map(|indices| indices.iter().collect())
                .unwrap_or_else(|| (0..points.len()).collect());
            for index in indices {
                rendered_local.push(
                    rendered
                        .transform
                        .transform_point3(Vec3::from_array(points[index])),
                );
            }
        }
        assert_eq!(rendered_local.len(), neutral[0].triangles.len() * 3);
        let sorted = |mut points: Vec<Vec3>| {
            points.sort_by(|a, b| {
                a.x.total_cmp(&b.x)
                    .then_with(|| a.y.total_cmp(&b.y))
                    .then_with(|| a.z.total_cmp(&b.z))
            });
            points
        };
        for frame in [
            *world.get::<Transform>(head).unwrap(),
            Transform {
                translation: rig.rest[J::Head as usize] + Vec3::new(0.03, -0.02, 0.04),
                rotation: Quat::from_rotation_y(0.63) * Quat::from_rotation_x(-0.27),
                scale: Vec3::new(1.04, 0.98, 1.02),
            },
        ] {
            *world.get_mut::<Transform>(head).unwrap() = frame;
            let posed =
                super::super::visual_contact::posed_triangles(&rig.cloth_head_contacts, |joint| {
                    rig.joint(joint)
                        .and_then(|entity| world.get::<Transform>(entity))
                        .map(Transform::compute_affine)
                });
            assert_eq!(posed.len(), 1);
            assert!(Arc::ptr_eq(&neutral[0].triangles, &posed[0].triangles));
            assert_eq!(posed[0].transform, frame.compute_affine());
            let actual = sorted(
                posed[0]
                    .triangles
                    .iter()
                    .flatten()
                    .map(|point| posed[0].transform.transform_point3(*point))
                    .collect(),
            );
            let expected = sorted(
                rendered_local
                    .iter()
                    .map(|point| frame.compute_affine().transform_point3(*point))
                    .collect(),
            );
            for (actual, expected) in actual.into_iter().zip(expected) {
                assert!(
                    actual.distance(expected) < 1e-6,
                    "head attachment and joint scales must apply exactly once: {actual:?} != {expected:?}"
                );
            }
        }

        let replacement_frame =
            Transform::from_xyz(0.17, 0.43, -0.08).with_rotation(Quat::from_rotation_z(0.31));
        let replacement_head = world.spawn(replacement_frame).id();
        rig.map_render_references(
            |entity| {
                if entity == head {
                    replacement_head
                } else {
                    entity
                }
            },
            |mesh| mesh.clone(),
        );
        let remapped =
            super::super::visual_contact::posed_triangles(&rig.cloth_head_contacts, |joint| {
                rig.joint(joint)
                    .and_then(|entity| world.get::<Transform>(entity))
                    .map(Transform::compute_affine)
            });
        assert_eq!(remapped.len(), 1);
        assert_eq!(remapped[0].transform, replacement_frame.compute_affine());
        assert!(Arc::ptr_eq(&neutral[0].triangles, &remapped[0].triangles));
        let missing_head =
            super::super::visual_contact::posed_triangles(&rig.cloth_head_contacts, |joint| {
                (joint != J::Head).then_some(Affine3A::IDENTITY)
            });
        assert!(missing_head.is_empty());
    }
}

#[cfg(test)]
mod strand_support_tests {
    use super::*;
    #[test]
    fn authored_hanging_locks_retain_their_intended_support_side() {
        use super::super::deformation::SupportSide;
        for seed in [0, 7, 81] {
            let strands = long_hair_strands(seed);
            assert!(strands
                .iter()
                .any(|s| s.support_side == Some(SupportSide::Front)));
            assert!(strands
                .iter()
                .any(|s| s.support_side == Some(SupportSide::Back)));
            for strand in strands {
                assert_eq!(strand.path.len(), strand.attached.len());
                assert!(strand.attached[0], "the authored root must remain attached");
                for (point, attached) in strand.path.iter().zip(&strand.attached) {
                    if point.y < 0.08 {
                        assert!(!attached, "jaw/neck fall was attached as scalp");
                    }
                    if point.y > 0.18 {
                        assert!(*attached, "crown lost attachment ownership");
                    }
                }
                let tip = strand.path.last().unwrap();
                match strand.support_side {
                    Some(SupportSide::Front) => assert!(tip.z > 0.0 && tip.y < 0.0),
                    Some(SupportSide::Back) => assert!(tip.z < 0.0 && tip.y < 0.0),
                    None => assert!(
                        strand.path.iter().all(|p| p.y >= 0.1),
                        "an unclassified hanging lock lost fitting intent"
                    ),
                }
            }
        }
    }
}
