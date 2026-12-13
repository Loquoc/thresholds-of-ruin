//! A continuous, fitted caster robe driven by the final supported leg pose.
//!
//! One modest mesh belongs to each wearer; materials remain shared. Neutral
//! positions use the original lower elliptical surface and a fitted waist.
//! Local body clearance deforms connected rows, without rigid panel seams.
use super::anatomy::{BootShape, HumanoidBody, LimbShape, FOOT_SCALE, HIP_SCALE, LIMB_SCALE};
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    mesh::{PrimitiveTopology, VertexAttributeValues},
};

const COLUMNS: usize = 48;
const LOWER_ROWS: usize = 16;
const YOKE_ROWS: usize = 2;
const ROWS: usize = LOWER_ROWS + YOKE_ROWS;
const GRID: usize = (ROWS + 1) * COLUMNS;
const BODY_VERTICES: usize = GRID * 2 + COLUMNS * 2;
const SASH_ROWS: usize = 32;
const SASH_SIDES: usize = 8;
const SASH_VERTICES: usize = (SASH_ROWS + 1) * SASH_SIDES + 2;
const THICKNESS: f32 = 0.007;
const TOP: f32 = 0.04;
const WAIST_TOP: f32 = 0.092;
const HEM: f32 = -0.84;
const ROW_HEIGHT: f32 = (TOP - HEM) / LOWER_ROWS as f32;
const LOWER_ANCHOR: usize = YOKE_ROWS + LOWER_ROWS / 2;
// Contact may ease one knee row above the hem-shaping band.
const CONTACT_ANCHOR: usize = LOWER_ANCHOR - 1;
const MAX_HEM_RISE: f32 = ROW_HEIGHT * 2.0;
const MAX_CONTACT_SHIFT: f32 = ROW_HEIGHT * 2.0;
const CORE_PIECES: usize = 3;
const CUFF_PIECES: usize = 12;
const CONTACT_PROXIES: usize = 6 + 4 * (CORE_PIECES + 1) + 2 * (CORE_PIECES + CUFF_PIECES);
const POSE_JOINTS: [J; 9] = [
    J::Torso,
    J::Lift,
    J::Hips,
    J::LegL,
    J::ShinL,
    J::FootL,
    J::LegR,
    J::ShinR,
    J::FootR,
];

#[cfg(test)]
mod art_contract_tests {
    use super::*;
    use bevy::mesh::Indices;

    #[test]
    fn modular_robe_waist_closes_to_torso_and_tracks_torso_only_motion() {
        use crate::creatures::outfit::Equipment;
        for build in 0..3 {
            let base = Look::with_choice(
                CreatureModel::Human,
                42,
                Some(Variant {
                    woman: true,
                    build,
                    ..default()
                }),
            )
            .dressed(Wardrobe::RoyalPrincess);
            let mut equipment = Equipment::default();
            equipment.select("robe").unwrap();
            let (_, mut rig, _, mut meshes) =
                super::super::rogue_tests::spawn_one(&base.equipped(equipment));
            let rest = rig.rest;
            let robe = rig.robe.as_mut().unwrap();
            assert!(!robe.retained.is_empty(), "royal skirt is retained");
            assert!(robe.waist.is_some(), "expanded top is connected to torso");
            let mut rotations = [Quat::IDENTITY; JOINTS];
            let mut offsets = [Vec3::ZERO; JOINTS];
            place(robe, &rest, &rotations, &offsets, &mut meshes);
            let lower = robe.points.clone();
            let before = waist_points(robe, robe.waist.as_ref().unwrap());
            let vertex_count = meshes.get(&robe.mesh).unwrap().count_vertices();
            // Only the torso moves: this catches both pose-cache invalidation
            // and the unchanged-lower-mesh fast path skipping the waist write.
            rotations[J::Torso as usize] = Quat::from_euler(EulerRot::YXZ, 0.18, 0.22, -0.10);
            offsets[J::Torso as usize] = Vec3::new(0.003, 0.008, -0.004);
            place(robe, &rest, &rotations, &offsets, &mut meshes);
            let waist = robe.waist.as_ref().unwrap();
            let after = waist_points(robe, waist);
            assert_ne!(before[0], after[0], "upper rim follows actual torso pose");
            assert_eq!(
                robe.points, lower,
                "torso join does not change solved floor/body contact"
            );
            let mesh = meshes.get(&robe.mesh).unwrap();
            assert_eq!(mesh.count_vertices(), vertex_count, "fixed owned topology");
            assert!(matches!(mesh.indices(), Some(Indices::U16(_))));
            assert_eq!(mesh.indices().unwrap().iter().max(), Some(vertex_count - 1));
            let VertexAttributeValues::Float32x3(rendered) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!("positions")
            };
            for col in 0..COLUMNS {
                let expected = rotations[J::Torso as usize] * waist.seam[col]
                    + rest[J::Torso as usize]
                    + offsets[J::Torso as usize];
                assert!(after[col].distance(expected) < 0.000001);
                assert_eq!(
                    after[WAIST_ROWS * COLUMNS + col],
                    robe.points[col],
                    "continuous attachment to final expanded lower rim"
                );
            }
            for (i, point) in after.iter().enumerate() {
                assert!(point.is_finite());
                assert_eq!(
                    rendered[waist.start + i],
                    point.to_array(),
                    "published posed join"
                );
                if i / COLUMNS > 0 && i / COLUMNS < WAIST_ROWS {
                    let radius = retained_radius(&robe.retained, point.y, point.y, false);
                    if radius > 0.0 {
                        assert!(
                            point.with_y(0.0).length() > radius + 0.014,
                            "join must enclose retained underdress rather than cut through it"
                        );
                    }
                }
            }
            let retained = robe
                .retained
                .iter()
                .map(|r| r.rest.clone())
                .collect::<Vec<_>>();
            place(robe, &rest, &rotations, &offsets, &mut meshes);
            assert_eq!(after, waist_points(robe, robe.waist.as_ref().unwrap()));
            assert_eq!(
                retained,
                robe.retained
                    .iter()
                    .map(|r| r.rest.clone())
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn waist_join_is_published_before_first_pose_even_without_retained_layers() {
        let look = Look::of(CreatureModel::Mage, 42);
        let (_, mut rig, _, mut meshes) = super::super::rogue_tests::spawn_one(&look);
        let robe = rig.robe.as_mut().unwrap();
        assert!(robe.waist.is_none(), "native topology is unchanged");
        let native = meshes.get(&robe.mesh).unwrap();
        assert_eq!(
            native
                .attribute(crate::surface::REST_POSITION)
                .and_then(VertexAttributeValues::as_float3),
            native
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
        );
        assert!(robe.retained.is_empty() && robe.overlays.is_empty());
        let seam = (0..COLUMNS)
            .map(|col| robe.rest[col].with_y(0.16))
            .collect();
        robe.attach_waist(seam, Vec3::Y * 0.06, &mut meshes);
        robe.refresh_layers(&mut meshes);
        let waist = robe.waist.as_ref().unwrap();
        let expected = waist_points(robe, waist);
        let VertexAttributeValues::Float32x3(values) = meshes
            .get(&robe.mesh)
            .unwrap()
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
        else {
            panic!("positions")
        };
        for (i, point) in expected.iter().enumerate() {
            assert_eq!(values[waist.start + i], point.to_array());
            assert!(point.length() > 0.1, "no collapsed first-frame join");
        }
        assert_eq!(
            meshes
                .get(&robe.mesh)
                .unwrap()
                .attribute(crate::surface::REST_POSITION)
                .and_then(VertexAttributeValues::as_float3),
            Some(values.as_slice()),
            "the rest stream must include both sides of the fitted waist"
        );
    }

    fn retained_skirt_fixture() -> Vec<[Vec3; 3]> {
        let mut triangles = Vec::new();
        for row in 0..12 {
            for col in 0..64 {
                let at = |r: usize, c: usize| {
                    let a = c as f32 / 64.0 * TAU;
                    let y = 0.04 - r as f32 / 12.0 * 0.72;
                    let radius = 0.26 + r as f32 / 12.0 * 0.24;
                    Vec3::new(a.sin() * radius, y, a.cos() * radius)
                };
                let [a, b, c, d] = [
                    at(row, col),
                    at(row, col + 1),
                    at(row + 1, col),
                    at(row + 1, col + 1),
                ];
                triangles.extend([[a, b, d], [a, d, c]]);
            }
        }
        triangles
    }

    #[test]
    fn retained_short_tunic_support_continues_to_the_robe_hem_without_a_hip_shelf() {
        let look = Look::of(CreatureModel::Mage, 42);
        let (_, mut rig, _, _) = super::super::rogue_tests::spawn_one(&look);
        let robe = rig.robe.as_mut().unwrap();
        // A broad short skirt ends well above the robe hem. Its support must
        // not disappear at that boundary and pull the outer cloth inward.
        let short = retained_skirt_fixture()
            .into_iter()
            .map(|triangle| triangle.map(|p| Vec3::new(p.x, 0.04 + (p.y - 0.04) * 0.32, p.z)))
            .collect::<Vec<_>>();
        robe.retain_surface(Entity::PLACEHOLDER, short.clone());
        robe.candidate.copy_from_slice(robe.rest.as_ref());
        let before = robe.candidate.clone();
        fit_retained_layers(robe, false);
        for col in 0..COLUMNS {
            assert!(
                robe.candidate[index(ROWS, col)].with_y(0.0).length() > 0.38,
                "the long robe tapers gradually below the short retained hem"
            );
            assert!(
                robe.candidate[index(ROWS, col)].with_y(0.0).length() < 0.46,
                "the retained hip width does not make a full-length cylinder"
            );
        }
        for row in 8..=ROWS {
            for col in 0..COLUMNS {
                let above = robe.candidate[index(row - 1, col)];
                let point = robe.candidate[index(row, col)];
                let drop = robe.candidate[(row - 1) * COLUMNS..row * COLUMNS]
                    .iter()
                    .map(|p| p.y)
                    .fold(f32::INFINITY, f32::min)
                    - robe.candidate[row * COLUMNS..(row + 1) * COLUMNS]
                        .iter()
                        .map(|p| p.y)
                        .fold(f32::INFINITY, f32::min);
                assert!(
                    above.with_y(0.0).length() - point.with_y(0.0).length()
                        <= 0.20 * drop.max(0.0) + 0.00001,
                    "no sudden narrowing below retained cloth"
                );
            }
        }
        for (i, point) in robe.candidate.iter().enumerate() {
            assert_eq!(
                point.y, before[i].y,
                "pattern shaping does not alter floor height"
            );
            assert!(point.with_y(0.0).length() >= before[i].with_y(0.0).length() - 0.000001);
        }
        assert_eq!(
            robe.retained[0].rest, short,
            "retained garment is not reshaped"
        );
    }

    #[test]
    fn retained_cloth_bins_include_triangle_crossings_without_vertex_hits() {
        let triangle = [
            Vec3::new(0.50, -1.0, 0.0),
            Vec3::new(0.50, 1.0, 0.0),
            Vec3::new(0.54, 1.0, 0.02),
        ];
        let envelope = RadialEnvelope::new(&[triangle]);
        assert!(envelope.radius(-0.01, 0.01) >= 0.50);
        assert_eq!(envelope.radius(1.1, 1.2), 0.0);
        assert_eq!(RadialEnvelope::new(&[]).radius(-1.0, 1.0), 0.0);
    }

    #[test]
    fn retained_skirt_pose_invalidates_fixed_leg_fit_and_clears_connected_rings() {
        let look = Look::of(CreatureModel::Mage, 42);
        let (_, mut rig, _, mut meshes) = super::super::rogue_tests::spawn_one(&look);
        let rest = rig.rest;
        let robe = rig.robe.as_mut().unwrap();
        robe.retain_surface(Entity::PLACEHOLDER, retained_skirt_fixture());
        robe.refresh_layers(&mut meshes);
        assert!(robe.points[index(ROWS - 3, 0)].z > 0.46);
        let rotations = [Quat::IDENTITY; JOINTS];
        let offsets = [Vec3::ZERO; JOINTS];
        place(robe, &rest, &rotations, &offsets, &mut meshes);
        let before = robe.points.clone();
        let tilt = Affine3A::from_quat(Quat::from_rotation_x(0.24));
        robe.update_layer_transforms(&|_| Some(tilt));
        assert!(robe.dirty, "cloth motion invalidates unchanged leg pose");
        place(robe, &rest, &rotations, &offsets, &mut meshes);
        assert_ne!(robe.points, before);
        for row in 1..ROWS {
            for column in 0..COLUMNS {
                let point = robe.points[index(row, column)];
                let radius =
                    retained_radius(&robe.retained, point.y - 0.001, point.y + 0.001, false);
                if radius > 0.0 {
                    assert!(
                        point.with_y(0.0).length() > radius + 0.014,
                        "row {row} column {column}"
                    );
                }
            }
        }
        let after = robe.points.clone();
        robe.update_layer_transforms(&|_| Some(tilt));
        assert!(
            !robe.dirty,
            "identical support transform preserves fast path"
        );
        place(robe, &rest, &rotations, &offsets, &mut meshes);
        assert_eq!(robe.points, after);
    }

    #[test]
    fn tilted_and_falling_retained_robe_preserves_floor_and_final_contact_report() {
        for angle in [0.32f32, 1.10, 1.45] {
            let look = Look::of(CreatureModel::Mage, 42);
            let (_, mut rig, _, mut meshes) = super::super::rogue_tests::spawn_one(&look);
            let rest = rig.rest;
            let robe = rig.robe.as_mut().unwrap();
            // Strong narrow-to-wide variation witnesses vertical travel into
            // a wider section, rather than a constant-radius cylinder.
            robe.retain_surface(Entity::PLACEHOLDER, retained_skirt_fixture());
            robe.update_layer_transforms(&|_| {
                Some(Affine3A::from_quat(Quat::from_rotation_z(0.18)))
            });
            let mut rotations = [Quat::IDENTITY; JOINTS];
            rotations[J::Hips as usize] = Quat::from_rotation_x(angle);
            rotations[J::LegL as usize] = Quat::from_rotation_x(0.35);
            rotations[J::ShinL as usize] = Quat::from_rotation_x(-0.4);
            let mut offsets = [Vec3::ZERO; JOINTS];
            offsets[J::Hips as usize].y = -0.08;
            place(robe, &rest, &rotations, &offsets, &mut meshes);
            let rotation = rotations[J::Lift as usize] * rotations[J::Hips as usize];
            let origin = offsets[J::Lift as usize]
                + rotations[J::Lift as usize]
                    * (rest[J::Hips as usize] + offsets[J::Hips as usize]);
            let up = rotation.inverse() * Vec3::Y;
            for (i, point) in robe.points.iter().enumerate() {
                assert!(point.is_finite());
                if i / COLUMNS > LOWER_ANCHOR && up.y > 0.3 {
                    assert!(
                        (origin + rotation * *point).y >= 0.0319,
                        "retained shaping reversed floor separation: angle {angle}, vertex {i}"
                    );
                }
                let radius = retained_radius(&robe.retained, point.y, point.y, false);
                if radius > 0.0 {
                    assert!(
                        point.with_y(0.0).length() > radius + 0.012,
                        "retained contact lost after vertical travel: angle {angle}, vertex {i}"
                    );
                }
            }
            let limbs = posed_limbs(robe.shapes, robe.boot, &rest, &rotations, &offsets);
            let feet = posed_feet(robe.feet, &limbs, &rest, &rotations, &offsets);
            let mut final_report = ContactReport::default();
            contact_sweep(
                robe,
                &body_proxies(&limbs, &feet),
                up,
                false,
                &mut final_report,
            );
            assert_eq!(
                robe.contacts.remaining, final_report.remaining,
                "published contact report must describe the final mesh, angle {angle}"
            );
        }
    }

    #[test]
    fn retained_support_planes_only_move_along_ground_tangents() {
        let look = Look::of(CreatureModel::Mage, 42);
        let (_, mut rig, _, _) = super::super::rogue_tests::spawn_one(&look);
        let robe = rig.robe.as_mut().unwrap();
        robe.retain_surface(Entity::PLACEHOLDER, retained_skirt_fixture());
        let up = Quat::from_rotation_x(-1.10) * Vec3::Y;
        // Force a meaningful correction with a thin initial candidate.
        for i in 0..GRID {
            robe.candidate[i] = robe.directions[i] * 0.18 + Vec3::Y * robe.rest[i].y;
        }
        let before = robe.candidate.clone();
        constrain_retained_layers(robe, up);
        let mut corrected = 0;
        for i in 0..GRID {
            let delta = robe.candidate[i] - before[i];
            if delta.length() > 0.001 {
                corrected += 1;
            }
            assert!(
                delta.dot(up).abs() < 0.00001,
                "retained solve changed floor height"
            );
            let direction = contact_direction(robe.directions[i], up);
            assert!(delta.dot(direction) >= -0.00001);
            assert!(delta.cross(direction).length() < 0.00001);
        }
        assert!(corrected > COLUMNS * 4);
    }

    #[test]
    fn outer_panel_follows_posed_robe_without_mutating_shared_source_mesh() {
        let look = Look::of(CreatureModel::Mage, 42);
        let (_, mut rig, _, mut meshes) = super::super::rogue_tests::spawn_one(&look);
        let rest = rig.rest;
        let source = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [-0.06f32, -0.12, 0.18],
                [0.06, -0.12, 0.18],
                [0.0, -0.48, 0.18],
            ],
        )
        .with_inserted_indices(Indices::U32(vec![0, 1, 2]));
        let shared = meshes.add(source);
        let private_mesh = meshes.get(&shared).unwrap().clone();
        let private = meshes.add(private_mesh);
        let original = match meshes
            .get(&shared)
            .unwrap()
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
        {
            VertexAttributeValues::Float32x3(p) => p.clone(),
            _ => panic!("positions"),
        };
        let robe = rig.robe.as_mut().unwrap();
        robe.attach_overlay(Entity::PLACEHOLDER, private.clone(), &meshes);
        robe.retain_surface(Entity::PLACEHOLDER, retained_skirt_fixture());
        robe.refresh_layers(&mut meshes);
        let mut rotations = [Quat::IDENTITY; JOINTS];
        rotations[J::LegL as usize] = Quat::from_rotation_x(0.65);
        rotations[J::ShinL as usize] = Quat::from_rotation_x(-0.4);
        let transform = Affine3A::from_quat(Quat::from_rotation_z(0.16));
        robe.update_layer_transforms(&|_| Some(transform));
        place(robe, &rest, &rotations, &[Vec3::ZERO; JOINTS], &mut meshes);
        let VertexAttributeValues::Float32x3(points) = meshes
            .get(&private)
            .unwrap()
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
        else {
            panic!("positions");
        };
        let envelope = RadialEnvelope::new(&robe_triangles(&robe.points));
        for point in points {
            let at = transform.transform_point3(Vec3::from_array(*point));
            assert!(at.with_y(0.0).length() > envelope.radius(at.y, at.y) + 0.012);
        }
        let VertexAttributeValues::Float32x3(unchanged) = meshes
            .get(&shared)
            .unwrap()
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
        else {
            panic!("positions");
        };
        assert_eq!(
            *unchanged, original,
            "cached source is not a wearer-owned dynamic mesh"
        );
    }

    #[test]
    fn retained_neutral_envelope_matches_scaled_robe_outer_shell() {
        for woman in [false, true] {
            let look = Look::with_choice(
                CreatureModel::Mage,
                42,
                Some(Variant { woman, ..default() }),
            );
            let body = HumanoidBody::resolve(&look);
            let points = neutral_outer_envelope(look.v.shade, body);
            assert_eq!(points.len(), GRID);
            assert!(points.iter().all(|p| p.is_finite()));
            assert!(points.iter().any(|p| p.y < -0.7));
            for (i, point) in points.iter().enumerate() {
                let center = neutral(&look, body, i / COLUMNS, i % COLUMNS);
                let delta = *point - center;
                assert!(
                    delta.with_y(0.0).length()
                        >= THICKNESS * HIP_SCALE.x.min(HIP_SCALE.z) - 0.00001
                );
                assert!((point.y - center.y).abs() < 0.00001);
            }
        }
    }

    #[test]
    fn art_contract_posed_thigh_mesh_stays_inside_robe_contact_envelopes() {
        let mut materials = Assets::<StandardMaterial>::default();
        let materials = crate::props::PropMaterials::new(&mut materials);
        let mut meshes = Assets::<Mesh>::default();
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Mage,
                42,
                Some(Variant {
                    woman: true,
                    build,
                    ..default()
                }),
            );
            let body = HumanoidBody::resolve(&look);
            let mut parts = Parts::default();
            let (low, high) = body.thigh.mesh_bounds(0.02);
            geometry::limb_form(body.thigh)
                .mesh(&mut parts.matte, low, high, 0.007, &|_, _| Vec3::ONE);
            let model = parts.finish(&mut meshes, &materials);
            assert_eq!(
                model.parts.len(),
                1,
                "build {build}: expected one thigh mesh"
            );
            let mesh = meshes.get(&model.parts[0].mesh).unwrap();
            let VertexAttributeValues::Float32x3(positions) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
            else {
                panic!("thigh mesh must expose positions");
            };
            let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
            assert!(indices.len() >= 300, "build {build}: missing thigh surface");
            // Bound the contact queries while sampling across the emitted mesh,
            // including the smooth joins rather than just authored mass poles.
            let stride = (indices.len() / 3).div_ceil(512);
            let mut rest = [Vec3::ZERO; JOINTS];
            for (joint, offset) in [
                (J::LegL, body.leg_root(1.0)),
                (J::LegR, body.leg_root(-1.0)),
                (J::ShinL, body.knee()),
                (J::ShinR, body.knee()),
                (J::FootL, body.ankle()),
                (J::FootR, body.ankle()),
            ] {
                rest[joint as usize] = offset;
            }
            for posed in [false, true] {
                let mut rotations = [Quat::IDENTITY; JOINTS];
                let mut offsets = [Vec3::ZERO; JOINTS];
                if posed {
                    rotations[J::LegL as usize] = Quat::from_euler(EulerRot::YXZ, 0.27, 0.8, -0.19);
                    rotations[J::LegR as usize] =
                        Quat::from_euler(EulerRot::YXZ, -0.31, -0.45, 0.23);
                    rotations[J::ShinL as usize] = Quat::from_rotation_x(-0.65);
                    rotations[J::ShinR as usize] = Quat::from_rotation_x(0.35);
                    offsets[J::LegL as usize] = Vec3::new(0.01, 0.025, -0.02);
                    offsets[J::LegR as usize] = Vec3::new(-0.015, -0.01, 0.025);
                }
                let limbs = posed_limbs(
                    [body.thigh, body.shin],
                    BootShape::fitted(body.build, -0.24),
                    &rest,
                    &rotations,
                    &offsets,
                );
                let feet = posed_feet(body.feet, &limbs, &rest, &rotations, &offsets);
                let proxies = body_proxies(&limbs, &feet);
                for limb_index in [0, 2] {
                    let limb = limbs[limb_index];
                    let start = 6 + limb_index * (CORE_PIECES + 1);
                    // Other legs and footwear must not conceal a missed thigh.
                    let own_proxies = &proxies[start..start + CORE_PIECES + 1];
                    let mut coverage = [0_usize; 3];
                    for (triangle_index, triangle) in indices
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .enumerate()
                        .step_by(stride)
                    {
                        let [a, b, c] = [triangle[0], triangle[1], triangle[2]]
                            .map(|i| Vec3::from_array(positions[i]));
                        for local in [
                            a,
                            b,
                            c,
                            (a + b) * 0.5,
                            (b + c) * 0.5,
                            (c + a) * 0.5,
                            (a + b + c) / 3.0,
                        ] {
                            let third = ((-local.y / body.thigh.length * 3.0) as usize).min(2);
                            coverage[third] += 1;
                            let point = limb.origin + limb.inverse.inverse() * (local * LIMB_SCALE);
                            assert!(
                                own_proxies.iter().any(|proxy| {
                                    proxy.overlaps(point, point)
                                        && proxy.contact_normal([point; 3]).is_some()
                                }),
                                "build {build} posed {posed} limb {limb_index} triangle {triangle_index}: \
                                 proxy misses emitted point {point:?}, local {local:?}"
                            );
                            // Horizontal robe-space rays exercise the actual
                            // inverse pose and nonuniform Storybook scaling.
                            for axis in [Vec3::X, Vec3::Z] {
                                let far = limb_far(limb, point - axis, axis);
                                assert!(
                                    far.is_finite() && far >= 1.0 - 0.0002,
                                    "build {build} posed {posed} limb {limb_index} triangle {triangle_index}: \
                                     ray {axis:?} reaches {far:.6}, needs 1.0 at {point:?}, local {local:?}"
                                );
                            }
                        }
                    }
                    assert!(
                        coverage.iter().all(|count| *count >= 32),
                        "build {build} posed {posed} limb {limb_index}: \
                         insufficient proximal/middle/distal samples {coverage:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn copied_robe_recipe_retains_cloth_and_leg_driven_motion() {
        let native = Look::with_choice(
            CreatureModel::Mage,
            42,
            Some(Variant {
                woman: true,
                build: 1,
                ..default()
            }),
        );
        let recipe = outfit::Outfit::native(&native);
        let (_, native_rig, _, native_meshes) = super::super::rogue_tests::spawn_one(&native);
        let native_mesh = native_meshes
            .get(&native_rig.robe.as_ref().unwrap().mesh)
            .unwrap();
        let positions = |mesh: &Mesh| match mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() {
            VertexAttributeValues::Float32x3(values) => values.clone(),
            _ => panic!("robe positions"),
        };
        let colors = |mesh: &Mesh| match mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap() {
            VertexAttributeValues::Float32x4(values) => values.clone(),
            _ => panic!("robe pigments"),
        };
        let mut copied = native;
        copied.outfit = Some(recipe);
        let (_, copied_rig, _, copied_meshes) = super::super::rogue_tests::spawn_one(&copied);
        let copied_robe = copied_rig
            .robe
            .as_ref()
            .expect("explicit recipe lost animated robe");
        let copied_mesh = copied_meshes.get(&copied_robe.mesh).unwrap();
        assert_eq!(positions(copied_mesh), positions(native_mesh));
        assert_eq!(colors(copied_mesh), colors(native_mesh));
        let mut recipient = Look::with_choice(
            CreatureModel::Orc,
            91,
            Some(Variant {
                woman: true,
                build: 2,
                ..default()
            }),
        );
        recipient.outfit = Some(recipe);
        let (_, mut rig, _, mut meshes) = super::super::rogue_tests::spawn_one(&recipient);
        let robe = rig.robe.as_mut().expect("recipient lost animated robe");
        assert_eq!(
            colors(meshes.get(&robe.mesh).unwrap()),
            colors(native_mesh),
            "robe pigments must not inherit the recipient's palette or fold seed"
        );
        let mut rotations = [Quat::IDENTITY; JOINTS];
        let offsets = [Vec3::ZERO; JOINTS];
        place(robe, &rig.rest, &rotations, &offsets, &mut meshes);
        let neutral = positions(meshes.get(&robe.mesh).unwrap());
        rotations[J::LegL as usize] = Quat::from_rotation_x(0.8);
        place(robe, &rig.rest, &rotations, &offsets, &mut meshes);
        let moved = positions(meshes.get(&robe.mesh).unwrap());
        assert_ne!(moved, neutral, "recipient leg pose must deform its robe");
        assert_eq!(moved.len(), neutral.len());
        assert!(moved.iter().all(|p| Vec3::from_array(*p).is_finite()));
    }

    #[test]
    fn art_contract_motion_changes_only_the_wearers_owned_cloth_mesh() {
        let look = Look::with_choice(
            CreatureModel::Mage,
            42,
            Some(Variant {
                woman: true,
                build: 2,
                ..default()
            }),
        );
        let body = HumanoidBody::resolve(&look);
        let boot = BootShape::fitted(body.build, -0.24);
        let feet = super::super::anatomy::BootLast {
            build: body.build,
            heeled: false,
        }
        .contacts();
        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
        let mut meshes = Assets::<Mesh>::default();
        let mut world = World::new();
        let hips = world.spawn_empty().id();
        let other_hips = world.spawn_empty().id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut commands = Commands::new(&mut queue, &world);
        let mut first = spawn(
            &mut commands,
            &mut library,
            &mut meshes,
            hips,
            outfit::Outfit::native(&look).robe.unwrap(),
            body,
            boot,
            feet,
            &[],
        );
        let second = spawn(
            &mut commands,
            &mut library,
            &mut meshes,
            other_hips,
            outfit::Outfit::native(&look).robe.unwrap(),
            body,
            boot,
            feet,
            &[],
        );
        queue.apply(&mut world);
        assert_ne!(
            first.mesh.id(),
            second.mesh.id(),
            "cached appearances must not share mutable cloth"
        );
        assert!(matches!(
            meshes.get(&first.mesh).unwrap().indices(),
            Some(Indices::U16(_))
        ));
        let positions = |mesh: &Mesh| match mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() {
            VertexAttributeValues::Float32x3(values) => values.clone(),
            _ => panic!("cloth must expose positions"),
        };
        let untouched = positions(meshes.get(&second.mesh).unwrap());
        let mut rest = [Vec3::ZERO; JOINTS];
        for (joint, offset) in [
            (J::Hips, body.hips),
            (J::LegL, body.leg_root(1.0)),
            (J::LegR, body.leg_root(-1.0)),
            (J::ShinL, body.knee()),
            (J::ShinR, body.knee()),
            (J::FootL, body.ankle()),
            (J::FootR, body.ankle()),
        ] {
            rest[joint as usize] = offset;
        }
        let mut rotations = [Quat::IDENTITY; JOINTS];
        let offsets = [Vec3::ZERO; JOINTS];
        place(&mut first, &rest, &rotations, &offsets, &mut meshes);
        let neutral = positions(meshes.get(&first.mesh).unwrap());
        rotations[J::LegL as usize] = Quat::from_rotation_x(0.8);
        place(&mut first, &rest, &rotations, &offsets, &mut meshes);
        let moved = positions(meshes.get(&first.mesh).unwrap());
        assert_ne!(
            neutral, moved,
            "the final limb pose must actually deform the owned cloth"
        );
        assert_eq!(
            neutral.len(),
            moved.len(),
            "motion must preserve mesh topology"
        );
        assert!(moved
            .iter()
            .all(|point| Vec3::from_array(*point).is_finite()));
        assert_eq!(untouched, positions(meshes.get(&second.mesh).unwrap()));
    }

    #[test]
    fn art_contract_neutral_cloth_stays_finite_closed_and_fitted_across_profiles() {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Mage,
                    42,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let body = HumanoidBody::resolve(&look);
                for row in 0..=ROWS {
                    assert!(
                        neutral(&look, body, row, 0).distance(neutral(&look, body, row, COLUMNS))
                            < 0.000001
                    );
                    for column in 0..COLUMNS {
                        let point = neutral(&look, body, row, column);
                        assert!(point.is_finite());
                        assert!(point.with_y(0.0).length() > 0.05);
                    }
                }
                let waist = neutral(&look, body, 0, COLUMNS / 4).x.abs();
                let hem = neutral(&look, body, ROWS, COLUMNS / 4).x.abs();
                assert!(
                    hem > waist,
                    "free hem must not collapse into a body coating"
                );
                let heights: Vec<f32> = (0..COLUMNS)
                    .map(|column| neutral(&look, body, ROWS, column).y)
                    .collect();
                let range = heights.iter().copied().fold(f32::NEG_INFINITY, f32::max)
                    - heights.iter().copied().fold(f32::INFINITY, f32::min);
                assert!(range > 0.01, "the robe's hem hangs free, not level");
                assert!(
                    range < MAX_HEM_RISE,
                    "its unevenness stays within the hem band"
                );
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Limb {
    origin: Vec3,
    inverse: Quat,
    shape: LimbShape,
    boot: Option<BootShape>,
}

#[derive(Clone, Copy)]
struct Foot {
    origin: Vec3,
    inverse: Quat,
    shapes: [FootShape; 3],
    min_y: f32,
    max_y: f32,
}

#[derive(Clone, Copy)]
struct FootShape {
    center: Vec3,
    radii: Vec3,
    sweep_rotation: Quat,
    sweep_half: f32,
}

/// A sphere or constant-radius capsule in normalized coordinates. Its affine
/// image supplies both an exact support function and a cheap cached world box.
/// These are garment-local proxies, not a general collision representation.
#[derive(Clone, Copy)]
struct BodyProxy {
    origin: Vec3,
    inverse: Quat,
    scale: Vec3,
    end: Vec3,
    min: Vec3,
    max: Vec3,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct ContactReport {
    boundary: usize,
    limited: usize,
    remaining: usize,
}

/// A garment trim recipe, in the hip frame before mesh-only proportions.
/// The supporting garment supplies depth; the recipe retains its cut and color.
pub(super) struct SashTail {
    pub path: [Vec2; 3],
    pub radii: [Vec2; 3],
    pub color: Vec3,
}

struct SurfaceBinding {
    triangle: [usize; 3],
    weights: Vec3,
    lift: f32,
    clearance: f32,
}

struct SurfaceTrim {
    bindings: Box<[SurfaceBinding]>,
    points: Box<[Vec3]>,
    normals: Box<[Vec3]>,
}

/// Triangles sampled from the exact retained cloth surface, with its rendered
/// Storybook scale already applied. Only the drape transform remains dynamic.
struct RetainedSurface {
    entity: Entity,
    rest: Vec<[Vec3; 3]>,
    posed: Vec<[Vec3; 3]>,
    transform: Affine3A,
    neutral_envelope: RadialEnvelope,
    posed_envelope: RadialEnvelope,
}

/// An independently owned overlay mesh. Rest vertices never accumulate prior
/// frame displacement and cached garment meshes are never changed in place.
struct BoundOverlay {
    /// Robe-only fit in panel space. The render mesh may have additional knee contact.
    baseline: Vec<Vec3>,
    entity: Entity,
    mesh: Handle<Mesh>,
    rest: Vec<Vec3>,
    triangles: Vec<[usize; 3]>,
    transform: Affine3A,
}

// The retained skirt can widen the lower robe's top ring substantially. Its
// upper opening must be joined to the independently animated torso, not capped
// to the hips or left as an open well. Extra vertices belong to the same owned
// mesh; native robes retain their original topology.
const WAIST_ROWS: usize = 8;
const WAIST_GRID: usize = (WAIST_ROWS + 1) * COLUMNS;
struct WaistJoin {
    start: usize,
    seam: [Vec3; COLUMNS],
    torso: Affine3A,
}

pub(super) struct RobeRig {
    mesh: Handle<Mesh>,
    retained: Vec<RetainedSurface>,
    overlays: Vec<BoundOverlay>,
    shapes: [LimbShape; 2],
    boot: BootShape,
    feet: [(Vec3, Vec3); 3],
    rest: Box<[Vec3; GRID]>,
    directions: Box<[Vec3; GRID]>,
    points: Box<[Vec3; GRID]>,
    candidate: Box<[Vec3; GRID]>,
    normals: Box<[Vec3; GRID]>,
    displacement: Box<[f32; GRID]>,
    smooth: Box<[f32; GRID]>,
    neutral_lengths: Option<[f32; COLUMNS]>,
    contacts: ContactReport,
    trim: SurfaceTrim,
    waist: Option<WaistJoin>,
    last_rot: [Quat; 9],
    last_off: [Vec3; 9],
    dirty: bool,
}

impl RobeRig {
    pub(super) fn overlay_baseline(&self, mesh: &Handle<Mesh>) -> Option<&[Vec3]> {
        self.overlays
            .iter()
            .find(|layer| layer.mesh == *mesh)
            .map(|layer| layer.baseline.as_slice())
    }

    pub(super) fn map_mesh(&mut self, map: &mut impl FnMut(&Handle<Mesh>) -> Handle<Mesh>) {
        self.mesh = map(&self.mesh);
        for overlay in &mut self.overlays {
            overlay.mesh = map(&overlay.mesh);
        }
    }
    pub(super) fn invalidate(&mut self) {
        self.dirty = true;
    }

    pub(super) fn map_entities(&mut self, map: &impl Fn(Entity) -> Entity) {
        for layer in &mut self.retained {
            layer.entity = map(layer.entity);
        }
        for overlay in &mut self.overlays {
            overlay.entity = map(overlay.entity);
        }
        self.dirty = true;
    }

    /// `triangles` are the emitted outer ClothSurface in hips meters, including
    /// resolved fit, folds, hem, raised trim allowance and Storybook scaling.
    /// The entity's local transform is applied separately on every frame.
    pub(super) fn retain_surface(&mut self, entity: Entity, triangles: Vec<[Vec3; 3]>) {
        let envelope = RadialEnvelope::new(&triangles);
        self.retained.push(RetainedSurface {
            neutral_envelope: envelope.clone(),
            posed_envelope: envelope,
            entity,
            posed: triangles.clone(),
            rest: triangles,
            transform: Affine3A::IDENTITY,
        });
        self.neutral_lengths = None;
        self.dirty = true;
    }

    /// The seam is torso-local with the rendered scale already baked in.
    /// Its pose is independent of the hips, including strike and breathing.
    pub(super) fn attach_waist(
        &mut self,
        seam: Vec<Vec3>,
        torso_origin: Vec3,
        meshes: &mut Assets<Mesh>,
    ) {
        assert_eq!(seam.len(), COLUMNS);
        let Some(mut mesh) = meshes.get_mut(&self.mesh) else {
            return;
        };
        let start = BODY_VERTICES + self.trim.points.len();
        let color = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(values)) => values[0],
            _ => return,
        };
        for attribute in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL] {
            if let Some(VertexAttributeValues::Float32x3(values)) = mesh.attribute_mut(attribute) {
                values.resize(start + WAIST_GRID * 2, [0.0; 3]);
            }
        }
        if let Some(VertexAttributeValues::Float32x4(values)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        {
            values.resize(start + WAIST_GRID * 2, color);
            for color in &mut values[start + WAIST_GRID..] {
                for value in &mut color[..3] {
                    *value *= 0.70;
                }
            }
        }
        let mut indices: Vec<u32> = mesh.indices().unwrap().iter().map(|i| i as u32).collect();
        for row in 0..WAIST_ROWS {
            for col in 0..COLUMNS {
                let a = (start + row * COLUMNS + col) as u32;
                let b = (start + row * COLUMNS + (col + 1) % COLUMNS) as u32;
                let c = a + COLUMNS as u32;
                let d = b + COLUMNS as u32;
                indices.extend([a, c, b, b, c, d]);
                let inner = WAIST_GRID as u32;
                indices.extend([
                    a + inner,
                    b + inner,
                    c + inner,
                    b + inner,
                    d + inner,
                    c + inner,
                ]);
            }
        }
        mesh.insert_indices(crate::props::compact_indices(
            indices,
            start + WAIST_GRID * 2,
        ));
        self.waist = Some(WaistJoin {
            start,
            seam: seam.try_into().unwrap(),
            torso: Affine3A::from_translation(torso_origin),
        });
        self.dirty = true;
    }

    /// Register only a PRIVATE mesh handle, never an entry of PropLibrary.
    /// The entity is the overlay's drape root; vertices are in that root's
    /// local frame, with any child scale already baked into them.
    pub(super) fn attach_overlay(
        &mut self,
        entity: Entity,
        mesh: Handle<Mesh>,
        meshes: &Assets<Mesh>,
    ) {
        let Some(source) = meshes.get(&mesh) else {
            return;
        };
        let Some(VertexAttributeValues::Float32x3(points)) =
            source.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
        let indices: Vec<usize> = source
            .indices()
            .map(|indices| indices.iter().collect())
            .unwrap_or_else(|| (0..points.len()).collect());
        let triangles = indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [t[0], t[1], t[2]])
            .collect();
        self.overlays.push(BoundOverlay {
            baseline: Vec::new(),
            entity,
            mesh,
            triangles,
            rest: points.iter().copied().map(Vec3::from_array).collect(),
            transform: Affine3A::IDENTITY,
        });
        self.dirty = true;
    }

    /// Publish neutral garment contact immediately after all supports/overlays
    /// are registered, before the first rendered frame. Authored leg joints are
    /// not needed here; place() still initializes its neutral body budget later.
    pub(super) fn refresh_layers(&mut self, meshes: &mut Assets<Mesh>) {
        if !self.retained.is_empty() || !self.overlays.is_empty() || self.waist.is_some() {
            self.candidate.copy_from_slice(self.rest.as_ref());
            fit_retained_layers(self, false);
            self.points.copy_from_slice(self.candidate.as_ref());
            surface_normals(&self.points, &mut self.normals);
            place_trim(&mut self.trim, &self.points, &self.normals);
            if let Some(mut mesh) = meshes.get_mut(&self.mesh) {
                write_attributes(&mut mesh, &self.points, &self.normals, &self.trim);
            }
            place_waist(self, meshes);
            place_overlays(self, meshes);
            self.dirty = true;
        }
        // The optional waist adds vertices after spawn. Capture only once the
        // final topology and neutral contact positions are available.
        if let Some(mut mesh) = meshes.get_mut(&self.mesh) {
            super::geometry::capture_rest_positions(&mut mesh);
        }
    }

    /// Invoke after publishing this frame's synchronized skirt rotations and
    /// before place(). A changing drape invalidates fitting even at fixed legs.
    pub(super) fn update_layer_transforms(
        &mut self,
        transform: &impl Fn(Entity) -> Option<Affine3A>,
    ) {
        for layer in &mut self.retained {
            if let Some(next) = transform(layer.entity) {
                if next != layer.transform {
                    layer.transform = next;
                    for (posed, rest) in layer.posed.iter_mut().zip(&layer.rest) {
                        *posed = rest.map(|point| next.transform_point3(point));
                    }
                    layer.posed_envelope = RadialEnvelope::new(&layer.posed);
                    self.dirty = true;
                }
            }
        }
        for overlay in &mut self.overlays {
            if let Some(next) = transform(overlay.entity) {
                if next != overlay.transform {
                    overlay.transform = next;
                    self.dirty = true;
                }
            }
        }
    }
}

fn index(row: usize, column: usize) -> usize {
    row * COLUMNS + column % COLUMNS
}
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn belt_radii(body: HumanoidBody, height: f32) -> Vec2 {
    let form = geometry::torso_shape(body, None, true);
    belt_on(body, height, &form)
}

/// Fit to the same body or outer-shell field that the outfit emits.
pub(super) fn belt_on(body: HumanoidBody, height: f32, form: &crate::sdf::Sculpt) -> Vec2 {
    let y = height - body.torso.y;
    let reach = |out: Vec3| geometry::pelvis_surface(form, y, out).dot(out);
    let mut radii =
        Vec2::new(reach(Vec3::X), reach(Vec3::Z).max(reach(Vec3::NEG_Z))) + Vec2::splat(0.006);
    // The hip cross-section is not a perfect ellipse. Check its diagonals
    // as well as its axes so the fitted band does not cut into the rear hips.
    for _ in 0..6 {
        let gap = (0..48)
            .map(|k| {
                let a = k as f32 * TAU / 48.0;
                form.distance(Vec3::new(a.sin() * radii.x, y, a.cos() * radii.y))
            })
            .fold(f32::INFINITY, f32::min);
        if gap >= 0.003 {
            break;
        }
        radii += Vec2::splat(0.003 - gap);
    }
    radii
}

#[cfg(test)]
fn neutral(look: &Look, body: HumanoidBody, row: usize, column: usize) -> Vec3 {
    neutral_fitted(look.v.shade, body, belt_radii(body, WAIST_TOP), row, column)
}

fn neutral_fitted(
    fold_seed: u8,
    body: HumanoidBody,
    belt: Vec2,
    row: usize,
    column: usize,
) -> Vec3 {
    let (build, hips) = (body.build, body.hips_width);
    let t = row.saturating_sub(YOKE_ROWS) as f32 / LOWER_ROWS as f32;
    let angle = column as f32 / COLUMNS as f32 * TAU;
    let top = Vec2::new(0.18 * build * hips, 0.135 * build);
    let bottom = Vec2::new(0.2458 * build * hips, 0.2458 * 0.74 * build);
    let r = if row < YOKE_ROWS {
        (belt - Vec2::splat(0.003)).lerp(top, row as f32 / YOKE_ROWS as f32)
    } else {
        top.lerp(bottom, ease(t))
    };
    let phase = rand(u64::from(fold_seed) + 73, 0) * 0.4;
    // A free hem: folds deepen toward the edge and the cloth hangs lower
    // where each fold swings out, as on the draped skirts.
    let wave = (angle * 12.0 + phase).cos();
    let fold = wave * (0.007 * t.powf(1.2) + 0.01 * t.powi(3));
    let drop = 0.013 * (0.5 + 0.5 * wave) * ease((t - 0.6) / 0.4);
    let y = if row < YOKE_ROWS {
        WAIST_TOP + (TOP - WAIST_TOP) * row as f32 / YOKE_ROWS as f32
    } else {
        TOP + (HEM - TOP) * t - drop
    };
    let mut p = Vec3::new(angle.sin() * (r.x + fold), y, angle.cos() * (r.y + fold));
    if row > 0 && row <= YOKE_ROWS {
        // The upper pelvis is fuller than the waistband. Its authored blob
        // has at most 2.5% radial jitter; clearance also covers chord sag
        // between these short yoke rows. Only the belt ring stays fixed.
        let direction = p.with_y(0.0).normalize_or(Vec3::Z);
        let body = ellipsoid_far(
            Vec3::Y * y,
            direction,
            Vec3::ZERO,
            body.pelvis_radii() * 1.025,
        );
        p += direction * (body + 0.008 - p.with_y(0.0).length()).max(0.0);
    }
    // Hips meshes receive these factors separately. The owned robe is a direct
    // child of the unscaled hip joint, so apply them once to its neutral shape.
    p * HIP_SCALE
}

/// Read-only neutral outer envelope for fitting separate hip-local garments.
/// These points already include the storybook hip scale, exactly as spawn's
/// owned robe mesh does. They do not describe later contact deformation.
pub(super) fn neutral_outer_envelope(fold_seed: u8, body: HumanoidBody) -> Vec<Vec3> {
    let belt = belt_radii(body, WAIST_TOP);
    (0..GRID)
        .map(|i| {
            neutral_fitted(fold_seed, body, belt, i / COLUMNS, i % COLUMNS)
                + shell_offset(i % COLUMNS)
        })
        .collect()
}

fn shell_offset(column: usize) -> Vec3 {
    let angle = column as f32 / COLUMNS as f32 * TAU;
    Vec3::new(
        angle.sin() * THICKNESS * HIP_SCALE.x,
        0.0,
        angle.cos() * THICKNESS * HIP_SCALE.z,
    )
}

/// Farthest ray crossing of the same tapered capsule used by limb sculpting.
/// The ray need not be normalized after conversion into mesh-local space.
fn capsule_far(origin: Vec3, direction: Vec3, length: f32, top: f32, bottom: f32) -> f32 {
    let slope = (top - bottom) / length;
    let radius = top + slope * origin.y;
    let change = slope * direction.y;
    let qa = direction.x * direction.x + direction.z * direction.z - change * change;
    let qb = origin.x * direction.x + origin.z * direction.z - radius * change;
    let qc = origin.x * origin.x + origin.z * origin.z - radius * radius;
    let mut far = f32::NEG_INFINITY;
    let disc = qb * qb - qa * qc;
    if qa.abs() > 0.000001 && disc >= 0.0 {
        let root = disc.sqrt();
        for t in [(-qb - root) / qa, (-qb + root) / qa] {
            let y = origin.y + direction.y * t;
            if t >= 0.0 && y <= 0.0 && y >= -length {
                far = far.max(t);
            }
        }
    } else if qa.abs() <= 0.000001 && qb.abs() > 0.000001 {
        let t = -qc / (2.0 * qb);
        let y = origin.y + direction.y * t;
        if t >= 0.0 && y <= 0.0 && y >= -length {
            far = far.max(t);
        }
    }
    let dd = direction.length_squared();
    for (center, r, upper) in [(Vec3::ZERO, top, true), (Vec3::Y * -length, bottom, false)] {
        let offset = origin - center;
        let b = offset.dot(direction);
        let h = b * b - dd * (offset.length_squared() - r * r);
        if h >= 0.0 {
            for t in [(-b - h.sqrt()) / dd, (-b + h.sqrt()) / dd] {
                let y = origin.y + direction.y * t;
                if t >= 0.0 && if upper { y >= 0.0 } else { y <= -length } {
                    far = far.max(t);
                }
            }
        }
    }
    far
}

fn ellipsoid_far(origin: Vec3, direction: Vec3, center: Vec3, radii: Vec3) -> f32 {
    let o = (origin - center) / radii;
    let d = direction / radii;
    let a = d.length_squared();
    let b = o.dot(d);
    let h = b * b - a * (o.length_squared() - 1.0);
    if h >= 0.0 {
        (-b + h.sqrt()) / a
    } else {
        f32::NEG_INFINITY
    }
}

/// A thin cylinder bounds the actual torus cuff without extending its radius
/// along the entire calf or boot. All coordinates remain mesh-local here.
fn cuff_far(origin: Vec3, direction: Vec3, boot: BootShape, half_cell: Vec3) -> f32 {
    let o = origin - Vec3::Y * boot.top;
    let (ring, tube) = (boot.cuff_radius, boot.cuff_thickness);
    // A cuff may fall between cloth rows. Sweep its bound over the row's
    // half-cell in shin-local space, including the radial projection when
    // the shin tilts. This remains local to the thin cuff feature.
    let radius = ring + tube + half_cell.with_y(0.0).length();
    let half_height = tube + half_cell.y.abs();
    let a = direction.x * direction.x + direction.z * direction.z;
    let b = o.x * direction.x + o.z * direction.z;
    let c = o.x * o.x + o.z * o.z - radius * radius;
    let mut far = f32::NEG_INFINITY;
    let h = b * b - a * c;
    if a > 0.000001 && h >= 0.0 {
        let root = h.sqrt();
        for t in [(-b - root) / a, (-b + root) / a] {
            if t >= 0.0 && (o.y + direction.y * t).abs() <= half_height {
                far = far.max(t);
            }
        }
    }
    if direction.y.abs() > 0.000001 {
        for y in [-half_height, half_height] {
            let t = (y - o.y) / direction.y;
            let p = o + direction * t;
            if t >= 0.0 && p.x * p.x + p.z * p.z <= radius * radius {
                far = far.max(t);
            }
        }
    }
    far
}

fn limb_far(limb: Limb, origin: Vec3, direction: Vec3) -> f32 {
    // Mesh-only Storybook proportions do not move the authored bone centers.
    let scale = LIMB_SCALE;
    let o = (limb.inverse * (origin - limb.origin)) / scale;
    let d = (limb.inverse * direction) / scale;
    let s = limb.shape;
    // The local smooth union can add at most .0075 at its capsule/belly join.
    // The clearance acts locally; it never expands an entire ring or garment.
    let margin = 0.0075;
    let mut far = if let Some(contour) = s.contour {
        contour.masses.iter().fold(f32::NEG_INFINITY, |far, mass| {
            far.max(ellipsoid_far(
                o,
                d,
                mass.center,
                mass.level_radii(contour.margin()),
            ))
        })
    } else {
        capsule_far(
            o,
            d,
            s.length,
            s.radius_top + margin,
            s.radius_bottom + margin,
        )
        .max(ellipsoid_far(
            o,
            d,
            s.belly_center,
            s.belly + Vec3::splat(margin),
        ))
    };
    if let Some(boot) = limb.boot {
        let half_cell = (limb.inverse * (Vec3::Y * ROW_HEIGHT * 0.5)) / scale;
        far = far.max(cuff_far(o, d, boot, half_cell));
        far = far.max(capsule_far(
            o - Vec3::Y * boot.top,
            d,
            s.length + boot.top,
            boot.sample_radius_top,
            boot.sample_radius_bottom,
        ));
    }
    far
}

fn envelope(limbs: &[Limb; 4], origin: Vec3, direction: Vec3) -> f32 {
    limbs
        .iter()
        .map(|limb| limb_far(*limb, origin, direction))
        .fold(f32::NEG_INFINITY, f32::max)
}

fn foot_far(foot: Foot, origin: Vec3, direction: Vec3) -> f32 {
    if direction.y.abs() < 0.000001 && (origin.y < foot.min_y || origin.y > foot.max_y) {
        return f32::NEG_INFINITY;
    }
    let scale = FOOT_SCALE;
    let o = (foot.inverse * (origin - foot.origin)) / scale;
    let d = (foot.inverse * direction) / scale;
    foot.shapes.iter().fold(f32::NEG_INFINITY, |far, shape| {
        // In ellipsoid space, sweeping over a vertical cloth half-cell is
        // exactly a unit capsule. Even the thin sole cannot slip between rows.
        let o =
            shape.sweep_rotation * ((o - shape.center) / shape.radii) - Vec3::Y * shape.sweep_half;
        let d = shape.sweep_rotation * (d / shape.radii);
        far.max(capsule_far(o, d, shape.sweep_half * 2.0, 1.0, 1.0))
    })
}

impl BodyProxy {
    fn new(origin: Vec3, rotation: Quat, scale: Vec3, end: Vec3) -> Self {
        let inverse = rotation.inverse();
        let other = origin + rotation * (end * scale);
        let extent = Vec3::new(
            ((inverse * Vec3::X) * scale).length(),
            ((inverse * Vec3::Y) * scale).length(),
            ((inverse * Vec3::Z) * scale).length(),
        );
        Self {
            origin,
            inverse,
            scale,
            end,
            min: origin.min(other) - extent,
            max: origin.max(other) + extent,
        }
    }

    fn ellipsoid(limb: Limb, center: Vec3, radii: Vec3) -> Self {
        let rotation = limb.inverse.inverse();
        let proportions = LIMB_SCALE;
        Self::new(
            limb.origin + rotation * (center * proportions),
            rotation,
            radii * proportions,
            Vec3::ZERO,
        )
    }

    fn capsule(limb: Limb, a: Vec3, b: Vec3, radius: f32) -> Self {
        let rotation = limb.inverse.inverse();
        let proportions = LIMB_SCALE;
        Self::new(
            limb.origin + rotation * (a * proportions),
            rotation,
            proportions * radius,
            (b - a) / radius,
        )
    }

    fn overlaps(self, min: Vec3, max: Vec3) -> bool {
        min.cmple(self.max + Vec3::splat(0.003)).all()
            && max.cmpge(self.min - Vec3::splat(0.003)).all()
    }

    fn support(self, normal: Vec3) -> f32 {
        let local = self.inverse * normal;
        self.origin.dot(normal)
            + (local * self.scale).length()
            + (local * self.scale).dot(self.end).max(0.0)
    }

    fn contact_normal(self, triangle: [Vec3; 3]) -> Option<Vec3> {
        let [a, b, c] = triangle.map(|p| (self.inverse * (p - self.origin)) / self.scale);
        let separation = segment_triangle_separation(self.end, [a, b, c]);
        if separation.length_squared() > 1.0002 {
            return None;
        }
        // Inverse transpose of the affine map from normalized sphere space.
        Some((self.inverse.inverse() * (separation / self.scale)).normalize_or_zero())
    }
}

fn body_proxies(limbs: &[Limb; 4], feet: &[Foot; 2]) -> [BodyProxy; CONTACT_PROXIES] {
    std::array::from_fn(|i| {
        if i < 6 {
            let foot = feet[i / 3];
            let shape = foot.shapes[i % 3];
            let rotation = foot.inverse.inverse();
            let proportions = FOOT_SCALE;
            // Raw authored ellipsoids: half-row sweeps belong only to point
            // sampling and would overinflate an exact triangle contact query.
            return BodyProxy::new(
                foot.origin + rotation * (shape.center * proportions),
                rotation,
                shape.radii * proportions,
                Vec3::ZERO,
            );
        }
        let i = i - 6;
        let cores = 4 * (CORE_PIECES + 1);
        if i < cores {
            let limb = limbs[i / (CORE_PIECES + 1)];
            let piece = i % (CORE_PIECES + 1);
            let shape = limb.shape;
            if let Some(contour) = shape.contour {
                let mass = contour.masses[piece];
                return BodyProxy::ellipsoid(limb, mass.center, mass.level_radii(contour.margin()));
            }
            let margin = 0.0075;
            if piece == CORE_PIECES {
                // This bounds the positive margin level of the approximate
                // ellipsoid field. The extracted SDF mesh remains a visual
                // proxy, not a proven exact bound on every rendered triangle.
                let radii = shape.belly * (1.0 + margin / shape.belly.min_element());
                return BodyProxy::ellipsoid(limb, shape.belly_center, radii);
            }
            let t = piece as f32 / CORE_PIECES as f32;
            let radius = shape.radius_top + (shape.radius_bottom - shape.radius_top) * t + margin;
            return BodyProxy::capsule(
                limb,
                Vec3::Y * (-shape.length * t),
                Vec3::Y * (-shape.length * (piece + 1) as f32 / CORE_PIECES as f32),
                radius,
            );
        }
        let i = i - cores;
        if i < 2 * CORE_PIECES {
            let limb = limbs[(i / CORE_PIECES) * 2 + 1];
            let piece = i % CORE_PIECES;
            let t = piece as f32 / CORE_PIECES as f32;
            let boot = limb.boot.expect("lower robe limb has fitted footwear");
            // Short max-radius pieces bound the authored shaft taper.
            let length = boot.top - boot.bottom;
            return BodyProxy::capsule(
                limb,
                Vec3::Y * (boot.top - length * t),
                Vec3::Y * (boot.top - length * (piece + 1) as f32 / CORE_PIECES as f32),
                boot.radius_top + (boot.radius_bottom - boot.radius_top) * t,
            );
        }
        let i = i - 2 * CORE_PIECES;
        let limb = limbs[(i / CUFF_PIECES) * 2 + 1];
        let piece = i % CUFF_PIECES;
        let boot = limb.boot.expect("lower robe limb has fitted footwear");
        let (ring, tube) = (boot.cuff_radius, boot.cuff_thickness);
        let center = |i: usize| {
            let angle = i as f32 / CUFF_PIECES as f32 * TAU;
            // Matches props::basis(Y)=(-Z,-X) and the authored 12-segment torus.
            Vec3::new(-angle.sin() * ring, boot.top, -angle.cos() * ring)
        };
        BodyProxy::capsule(limb, center(piece), center(piece + 1), tube)
    })
}

fn closest_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let edge = b - a;
    let length = edge.length_squared();
    if length <= 1e-12 {
        a
    } else {
        a + edge * ((p - a).dot(edge) / length).clamp(0.0, 1.0)
    }
}

fn closest_triangle(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    if ab.cross(ac).length_squared() <= 1e-12 {
        let candidates = [
            closest_segment(p, a, b),
            closest_segment(p, b, c),
            closest_segment(p, c, a),
        ];
        return candidates
            .into_iter()
            .min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)))
            .unwrap();
    }
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denominator = 1.0 / (va + vb + vc);
    a + ab * (vb * denominator) + ac * (vc * denominator)
}

fn segment_pair_separation(end: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let edge = b - a;
    let aa = end.length_squared();
    let ee = edge.length_squared();
    if aa <= 1e-12 {
        return closest_segment(Vec3::ZERO, a, b);
    }
    if ee <= 1e-12 {
        return a - closest_segment(a, Vec3::ZERO, end);
    }
    let cross = end.dot(edge);
    let d = end.dot(-a);
    let f = edge.dot(-a);
    let denominator = aa * ee - cross * cross;
    let mut s = if denominator > 1e-12 {
        ((cross * f - d * ee) / denominator).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = (cross * s + f) / ee;
    if t < 0.0 {
        t = 0.0;
        s = (-d / aa).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((cross - d) / aa).clamp(0.0, 1.0);
    }
    a + edge * t - end * s
}

fn segment_triangle_separation(end: Vec3, triangle: [Vec3; 3]) -> Vec3 {
    let [a, b, c] = triangle;
    let normal = (b - a).cross(c - a);
    let denominator = normal.dot(end);
    if denominator.abs() > 1e-10 {
        let t = normal.dot(a) / denominator;
        if (0.0..=1.0).contains(&t) {
            let point = end * t;
            // Axis/face intersection is a distinct feature case; endpoints
            // and edge pairs alone miss a capsule piercing the face interior.
            if closest_triangle(point, triangle).distance_squared(point) < 1e-10 {
                return Vec3::ZERO;
            }
        }
    }
    let mut separation = closest_triangle(Vec3::ZERO, triangle);
    let other = closest_triangle(end, triangle) - end;
    if other.length_squared() < separation.length_squared() {
        separation = other;
    }
    for (a, b) in [(a, b), (b, c), (c, a)] {
        let other = segment_pair_separation(end, a, b);
        if other.length_squared() < separation.length_squared() {
            separation = other;
        }
    }
    separation
}

fn posed_limbs(
    shapes: [LimbShape; 2],
    boot: BootShape,
    rest: &[Vec3; JOINTS],
    rot: &[Quat; JOINTS],
    off: &[Vec3; JOINTS],
) -> [Limb; 4] {
    std::array::from_fn(|i| {
        let (leg, shin) = if i < 2 {
            (J::LegL, J::ShinL)
        } else {
            (J::LegR, J::ShinR)
        };
        let h = rest[leg as usize] + off[leg as usize];
        let q = rot[leg as usize];
        let lower = i % 2;
        let origin = if lower == 0 {
            h
        } else {
            h + q * (rest[shin as usize] + off[shin as usize])
        };
        let rotation = if lower == 0 {
            q
        } else {
            q * rot[shin as usize]
        };
        Limb {
            origin,
            inverse: rotation.inverse(),
            shape: shapes[lower],
            boot: (lower == 1).then_some(boot),
        }
    })
}

fn posed_feet(
    shapes: [(Vec3, Vec3); 3],
    limbs: &[Limb; 4],
    rest: &[Vec3; JOINTS],
    rot: &[Quat; JOINTS],
    off: &[Vec3; JOINTS],
) -> [Foot; 2] {
    std::array::from_fn(|i| {
        let joint = if i == 0 { J::FootL } else { J::FootR };
        let lower = limbs[i * 2 + 1];
        let lower_rotation = lower.inverse.inverse();
        let inverse = (lower_rotation * rot[joint as usize]).inverse();
        let scale = FOOT_SCALE;
        let half_cell = (inverse * (Vec3::Y * ROW_HEIGHT * 0.5)) / scale;
        let origin = lower.origin + lower_rotation * (rest[joint as usize] + off[joint as usize]);
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let shapes = shapes.map(|(center, radii)| {
            let y = (origin + inverse.inverse() * (center * scale)).y;
            let height = ((inverse * Vec3::Y) * scale * radii).length() + ROW_HEIGHT * 0.5;
            min_y = min_y.min(y - height);
            max_y = max_y.max(y + height);
            let half = half_cell / radii;
            FootShape {
                center,
                radii,
                sweep_rotation: Quat::from_rotation_arc(half.normalize(), Vec3::Y),
                sweep_half: half.length(),
            }
        });
        Foot {
            origin,
            inverse,
            shapes,
            min_y,
            max_y,
        }
    })
}

fn lift_weight(row: usize) -> f32 {
    ease(row.saturating_sub(LOWER_ANCHOR) as f32 / (ROWS - LOWER_ANCHOR) as f32)
}

/// Maximum horizontal radius of a triangle clipped to a height interval.
/// Checking edges crossing the interval matters: a long triangle can span a
/// complete robe row while none of its vertices lies inside that row.
fn triangle_band_radius(triangle: [Vec3; 3], low: f32, high: f32) -> f32 {
    let min = triangle.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let max = triangle
        .iter()
        .map(|p| p.y)
        .fold(f32::NEG_INFINITY, f32::max);
    if max < low || min > high {
        return 0.0;
    }
    let mut radius = 0.0f32;
    for i in 0..3 {
        let a = triangle[i];
        let b = triangle[(i + 1) % 3];
        if (low..=high).contains(&a.y) {
            radius = radius.max(a.with_y(0.0).length());
        }
        if (a.y - b.y).abs() > 1e-7 {
            for y in [low, high] {
                let t = (y - a.y) / (b.y - a.y);
                if (0.0..=1.0).contains(&t) {
                    radius = radius.max(a.lerp(b, t).with_y(0.0).length());
                }
            }
        }
    }
    radius
}

/// Cached conservative horizontal slabs. Rebuilding is linear in triangle
/// count plus the slabs crossed; each vertex fit then visits only its small
/// height interval instead of traversing every retained triangle.
#[derive(Clone)]
struct RadialEnvelope {
    low: f32,
    high: f32,
    step: f32,
    radii: [f32; 128],
}
impl RadialEnvelope {
    fn new(triangles: &[[Vec3; 3]]) -> Self {
        let (low, high) = triangles
            .iter()
            .flatten()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p.y), hi.max(p.y))
            });
        let mut result = Self {
            low,
            high,
            step: ((high - low) / 128.0).max(0.00001),
            radii: [0.0; 128],
        };
        for &triangle in triangles {
            let min = triangle.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            let max = triangle
                .iter()
                .map(|p| p.y)
                .fold(f32::NEG_INFINITY, f32::max);
            let first = (((min - low) / result.step).floor() as usize).min(127);
            let last = (((max - low) / result.step).floor() as usize).min(127);
            for bin in first..=last {
                let lo = low + bin as f32 * result.step;
                result.radii[bin] =
                    result.radii[bin].max(triangle_band_radius(triangle, lo, lo + result.step));
            }
        }
        result
    }
    fn radius(&self, low: f32, high: f32) -> f32 {
        if high < self.low || low > self.high || self.low > self.high {
            return 0.0;
        }
        let first = (((low - self.low) / self.step).floor().max(0.0) as usize).min(127);
        let last = (((high - self.low) / self.step).floor().max(0.0) as usize).min(127);
        self.radii[first..=last]
            .iter()
            .copied()
            .fold(0.0f32, f32::max)
    }
}

fn retained_radius(layers: &[RetainedSurface], low: f32, high: f32, neutral: bool) -> f32 {
    layers
        .iter()
        .map(|layer| {
            if neutral {
                &layer.neutral_envelope
            } else {
                &layer.posed_envelope
            }
        })
        .map(|envelope| envelope.radius(low, high))
        .fold(0.0f32, f32::max)
}

/// The body fitter is local and preserves its original behavior. A retained
/// skirt additionally requires a circumferential envelope: fitting only along
/// robe vertex rays can miss the tip of an underlying fold between columns.
/// Each pair of connected rings clears *all* retained triangles crossing its
/// height band. The secant allowance also keeps the connecting planar facets
/// outside that radius, not just their vertices. This is pattern shaping and
/// therefore runs BEFORE floor and monotone contact constraints.
fn fit_retained_layers(robe: &mut RobeRig, neutral: bool) {
    if robe.retained.is_empty() {
        return;
    }
    let heights: [(f32, f32); ROWS + 1] = std::array::from_fn(|row| {
        robe.candidate[row * COLUMNS..(row + 1) * COLUMNS]
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p.y), hi.max(p.y))
            })
    });
    let mut radii = [0.0f32; ROWS + 1];
    let mut hanging_radius = 0.0f32;
    for row in 0..=ROWS {
        if row > 0 {
            // A gentle inward drape below a short underlayer, rather than a
            // full-length cylinder or an abrupt return to the naked-body fit.
            let drop = (heights[row - 1].0 - heights[row].0).max(0.0);
            hanging_radius = (hanging_radius - 0.20 * drop).max(0.0);
        }
        let low = heights[row.saturating_sub(1)]
            .0
            .min(heights[row].0)
            .min(heights[(row + 1).min(ROWS)].0);
        let high = heights[row.saturating_sub(1)]
            .1
            .max(heights[row].1)
            .max(heights[(row + 1).min(ROWS)].1);
        let retained = retained_radius(&robe.retained, low - 0.008, high + 0.008, neutral);
        if retained > 0.0 {
            let existing = robe.candidate[row * COLUMNS..(row + 1) * COLUMNS]
                .iter()
                .map(|p| p.with_y(0.0).length())
                .fold(0.0f32, f32::max);
            let secant = 1.0 / (TAU / COLUMNS as f32).cos();
            radii[row] = existing.max(retained + 0.022) * secant;
            hanging_radius = hanging_radius.max((retained + 0.022) * secant);
        }
        // Cloth continues to hang from a retained tunic's widest section.
        // Reverting to the narrow naked-body recipe immediately below its hem
        // creates a conspicuous cylindrical hip shelf. Carry only retained
        // cloth's allowance, not temporary leg-contact expansion, downward.
        radii[row] = radii[row].max(hanging_radius);
    }
    for (row, &radius) in radii.iter().enumerate() {
        if radius <= 0.0 {
            continue;
        }
        for col in 0..COLUMNS {
            let i = index(row, col);
            let y = robe.candidate[i].y;
            let radius = radius.max(robe.candidate[i].with_y(0.0).length());
            robe.candidate[i] = robe.directions[i] * radius + Vec3::Y * y;
        }
    }
}

/// Retained cloth's final support planes use the SAME nonnegative contact
/// directions as the following body sweeps. Ground-tangent travel preserves
/// floor height, and later body corrections cannot cross an accepted cloth
/// plane. The queried band includes the whole cell and the complete remaining
/// bounded body travel, so a vertical component cannot enter a wider fold.
fn constrain_retained_layers(robe: &mut RobeRig, up: Vec3) {
    if robe.retained.is_empty() {
        return;
    }
    let global = retained_radius(&robe.retained, f32::NEG_INFINITY, f32::INFINITY, false);
    // Bound the complete reachable path before applying any cloth correction.
    // All moves of a vertex share one direction, so total travel is bounded by
    // its largest incident plane requirement, plus the later body budget.
    let travel_heights: [(f32, f32); GRID] = std::array::from_fn(|i| {
        let column = i % COLUMNS;
        let row = i / COLUMNS;
        let direction = contact_direction(robe.directions[i], up);
        let point = robe.candidate[i];
        let mut denominator = f32::INFINITY;
        let mut projection = f32::INFINITY;
        // A vertex belongs to cells above and below it; their plane normals
        // are authored by each cell's top ring, whose ellipse can differ.
        for top in [row.saturating_sub(1), row.min(ROWS - 1)] {
            for left in [column + COLUMNS - 1, column] {
                let normal = (robe.directions[index(top, left)]
                    + robe.directions[index(top, left + 1)])
                .normalize();
                denominator = denominator.min(normal.dot(direction));
                projection = projection.min(normal.dot(point));
            }
        }
        debug_assert!(denominator > 0.05);
        let remaining =
            (global + 0.022 - projection).max(0.0) / denominator.max(0.05) + MAX_CONTACT_SHIFT;
        let end = point.y + direction.y * remaining;
        (point.y.min(end) - 0.012, point.y.max(end) + 0.012)
    });
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let cell = [
                index(row, column),
                index(row, column + 1),
                index(row + 1, column),
                index(row + 1, column + 1),
            ];
            let (low, high) = cell
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), &i| {
                    (low.min(travel_heights[i].0), high.max(travel_heights[i].1))
                });
            let radius = retained_radius(&robe.retained, low, high, false);
            if radius <= 0.0 {
                continue;
            }
            let normal =
                (robe.directions[cell[0]] + robe.directions[cell[1]]).normalize_or(Vec3::Z);
            for i in cell {
                let direction = contact_direction(robe.directions[i], up);
                let denominator = normal.dot(direction);
                // Neighboring column normals and the upright ground tangent
                // have a strictly positive dot product. Fallen legacy poses
                // retain their existing radial contact directions.
                debug_assert!(denominator > 0.05);
                let deficit = (radius + 0.022 - normal.dot(robe.candidate[i])).max(0.0);
                if deficit > 0.0 && denominator > 0.05 {
                    robe.candidate[i] += direction * (deficit / denominator);
                }
            }
        }
    }
}

/// A fitted annulus, not a flat cap. The lower boundary is exactly the final
/// contact-solved robe ring and the upper boundary is sunk into the robe torso.
/// Intermediate rings clear retained cloth through their entire adjacent band.
fn waist_points(robe: &RobeRig, waist: &WaistJoin) -> [Vec3; WAIST_GRID] {
    let mut points: [Vec3; WAIST_GRID] = std::array::from_fn(|i| {
        let row = i / COLUMNS;
        let col = i % COLUMNS;
        if row == WAIST_ROWS {
            // Preserve a bit-identical boundary, even with large pose shifts.
            robe.points[col]
        } else {
            waist
                .torso
                .transform_point3(waist.seam[col])
                .lerp(robe.points[col], row as f32 / WAIST_ROWS as f32)
        }
    });
    let heights: [(f32, f32); WAIST_ROWS + 1] = std::array::from_fn(|row| {
        points[row * COLUMNS..(row + 1) * COLUMNS]
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p.y), hi.max(p.y))
            })
    });
    for row in 1..WAIST_ROWS {
        let low = heights[row - 1]
            .0
            .min(heights[row].0)
            .min(heights[row + 1].0);
        let high = heights[row - 1]
            .1
            .max(heights[row].1)
            .max(heights[row + 1].1);
        let radius = retained_radius(&robe.retained, low - 0.008, high + 0.008, false);
        if radius <= 0.0 {
            continue;
        }
        let required = (radius + 0.022) / (TAU / COLUMNS as f32).cos();
        for p in &mut points[row * COLUMNS..(row + 1) * COLUMNS] {
            let radial = p.with_y(0.0);
            *p += radial.normalize_or(Vec3::Z) * (required - radial.length()).max(0.0);
        }
    }
    points
}

fn place_waist(robe: &RobeRig, meshes: &mut Assets<Mesh>) {
    let Some(waist) = &robe.waist else { return };
    let points = waist_points(robe, waist);
    let mut normals = [Vec3::ZERO; WAIST_GRID];
    for row in 0..WAIST_ROWS {
        for col in 0..COLUMNS {
            let a = row * COLUMNS + col;
            let b = row * COLUMNS + (col + 1) % COLUMNS;
            let c = a + COLUMNS;
            let d = b + COLUMNS;
            for [a, b, c] in [[a, c, b], [b, c, d]] {
                let n = (points[b] - points[a]).cross(points[c] - points[a]);
                for i in [a, b, c] {
                    normals[i] += n;
                }
            }
        }
    }
    for normal in &mut normals {
        *normal = normal.normalize_or(Vec3::Y);
    }
    let Some(mut mesh) = meshes.get_mut(&robe.mesh) else {
        return;
    };
    if let Some(VertexAttributeValues::Float32x3(values)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for i in 0..WAIST_GRID {
            values[waist.start + i] = points[i].to_array();
            values[waist.start + WAIST_GRID + i] = (points[i] - normals[i] * 0.003).to_array();
        }
    }
    if let Some(VertexAttributeValues::Float32x3(values)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        for i in 0..WAIST_GRID {
            values[waist.start + i] = normals[i].to_array();
            values[waist.start + WAIST_GRID + i] = (-normals[i]).to_array();
        }
    }
}

fn robe_triangles(points: &[Vec3; GRID]) -> Vec<[Vec3; 3]> {
    let mut triangles = Vec::with_capacity(ROWS * COLUMNS * 2);
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let a = points[index(row, column)];
            let b = points[index(row, column + 1)];
            let c = points[index(row + 1, column)];
            let d = points[index(row + 1, column + 1)];
            triangles.extend([[a, b, c], [b, d, c]]);
        }
    }
    triangles
}

fn place_overlays(robe: &mut RobeRig, meshes: &mut Assets<Mesh>) {
    if robe.overlays.is_empty() {
        return;
    }
    let triangles = robe_triangles(&robe.points);
    let envelope = RadialEnvelope::new(&triangles);
    for overlay in &mut robe.overlays {
        let inverse = overlay.transform.inverse();
        let reference: Vec<_> = overlay
            .rest
            .iter()
            .map(|&p| overlay.transform.transform_point3(p))
            .collect();
        // An apron is an open front panel, not a closed radial shell. A
        // radial secant near the hip axis can spuriously inflate it by 10x.
        // Keep the authored cut/thickness and translate it only along its
        // horizontal facing until every full triangle clears the solved robe.
        let front = overlay
            .transform
            .transform_vector3(Vec3::Z)
            .with_y(0.0)
            .normalize_or(Vec3::Z);
        let side = Vec3::Y.cross(front);
        let mut shift = 0.0f32;
        for triangle in &overlay.triangles {
            let points = triangle.map(|i| reference[i]);
            let low = points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            let high = points.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
            let radius = envelope.radius(low - 0.012, high + 0.012);
            if radius <= 0.0 {
                continue;
            }
            let left = points
                .iter()
                .map(|p| p.dot(side))
                .fold(f32::INFINITY, f32::min);
            let right = points
                .iter()
                .map(|p| p.dot(side))
                .fold(f32::NEG_INFINITY, f32::max);
            let closest = if left <= 0.0 && right >= 0.0 {
                0.0
            } else {
                left.abs().min(right.abs())
            };
            if closest >= radius + 0.022 {
                continue;
            }
            let required = ((radius + 0.022).powi(2) - closest.powi(2)).max(0.0).sqrt();
            let nearest = points
                .iter()
                .map(|p| p.dot(front))
                .fold(f32::INFINITY, f32::min);
            shift = shift.max(required - nearest);
        }
        let baseline: Vec<_> = reference
            .into_iter()
            .map(|point| inverse.transform_point3(point + front * shift))
            .collect();
        if baseline == overlay.baseline {
            continue;
        }
        if let Some(mut mesh) = meshes.get_mut(&overlay.mesh) {
            overlay.baseline = baseline;
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_POSITION,
                overlay
                    .baseline
                    .iter()
                    .map(|p| p.to_array())
                    .collect::<Vec<_>>(),
            );
            mesh.compute_smooth_normals();
        }
    }
}

fn fit_rows(
    robe: &mut RobeRig,
    limbs: &[Limb; 4],
    feet: &[Foot; 2],
    rise: &[f32; COLUMNS],
    lower_only: bool,
    neutral: bool,
) {
    let start = if lower_only {
        (LOWER_ANCHOR + 1) * COLUMNS
    } else {
        0
    };
    for i in start..GRID {
        let base = robe.rest[i];
        let radius = base.with_y(0.0).length();
        let origin = Vec3::Y * (base.y + rise[i % COLUMNS] * lift_weight(i / COLUMNS));
        let direction = robe.directions[i];
        let current = envelope(limbs, origin, direction)
            .max(foot_far(feet[0], origin, direction))
            .max(foot_far(feet[1], origin, direction));
        let retained = retained_radius(
            &robe.retained,
            origin.y - ROW_HEIGHT,
            origin.y + ROW_HEIGHT,
            neutral,
        );
        let current = if retained > 0.0 {
            current.max(retained + 0.012)
        } else {
            current
        };
        let fit = (current + 0.010 - radius).max(0.0);
        let waist = ease((WAIST_TOP - base.y) / (WAIST_TOP - TOP));
        // Fit anew at the lifted height; retaining the previous radial max
        // would retain a toe-shaped sleeve after its row had risen above it.
        robe.displacement[i] = fit * waist;
    }
}

fn spread_rows(robe: &mut RobeRig, lower_only: bool) {
    for _ in 0..2 {
        for row in 0..=ROWS {
            for column in 0..COLUMNS {
                let i = index(row, column);
                if lower_only && row <= LOWER_ANCHOR {
                    robe.smooth[i] = robe.displacement[i];
                    continue;
                }
                let above = row.saturating_sub(1);
                let below = (row + 1).min(ROWS);
                let average = (robe.displacement[i] * 4.0
                    + robe.displacement[index(row, column + 1)] * 2.0
                    + robe.displacement[index(row, column + COLUMNS - 1)] * 2.0
                    + robe.displacement[index(above, column)] * 2.0
                    + robe.displacement[index(below, column)] * 2.0
                    + robe.displacement[index(above, column + 1)]
                    + robe.displacement[index(above, column + COLUMNS - 1)]
                    + robe.displacement[index(below, column + 1)]
                    + robe.displacement[index(below, column + COLUMNS - 1)])
                    / 16.0;
                robe.smooth[i] = if row == 0 {
                    0.0
                } else {
                    robe.displacement[i].max(average)
                };
            }
        }
        std::mem::swap(&mut robe.displacement, &mut robe.smooth);
    }
    // A local outward majorant: at most four neighboring cells receive each
    // peak, with one unit of radial falloff per unit of neutral edge length.
    // Synchronous passes and wrapped columns avoid directional/seam bias.
    for _ in 0..4 {
        robe.smooth.copy_from_slice(robe.displacement.as_ref());
        for row in LOWER_ANCHOR + 1..=ROWS {
            for column in 0..COLUMNS {
                let i = index(row, column);
                for j in [
                    index(row - 1, column),
                    index((row + 1).min(ROWS), column),
                    index(row, column + 1),
                    index(row, column + COLUMNS - 1),
                ] {
                    let allowance = robe.rest[i].distance(robe.rest[j]);
                    robe.smooth[i] = robe.smooth[i].max(robe.displacement[j] - allowance);
                }
            }
        }
        std::mem::swap(&mut robe.displacement, &mut robe.smooth);
    }
}

fn candidate_rows(robe: &mut RobeRig, rise: &[f32; COLUMNS]) {
    for i in 0..GRID {
        robe.candidate[i] = robe.rest[i]
            + robe.directions[i] * robe.displacement[i]
            + Vec3::Y * (rise[i % COLUMNS] * lift_weight(i / COLUMNS));
    }
}

fn column_lengths(points: &[Vec3; GRID]) -> [f32; COLUMNS] {
    std::array::from_fn(|column| {
        (LOWER_ANCHOR..ROWS)
            .map(|row| points[index(row, column)].distance(points[index(row + 1, column)]))
            .sum()
    })
}

fn contact_direction(radial: Vec3, up: Vec3) -> Vec3 {
    if up.y > 0.3 {
        (radial - up * radial.dot(up)).normalize()
    } else {
        radial
    }
}

fn cell_bounds(points: &[Vec3; GRID], cell: [usize; 4]) -> (Vec3, Vec3) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for i in cell {
        let outer = points[i];
        let inner = outer - shell_offset(i % COLUMNS);
        min = min.min(outer).min(inner);
        max = max.max(outer).max(inner);
    }
    (min, max)
}

fn separation_steps(
    robe: &RobeRig,
    cell: [usize; 4],
    directions: [Vec3; 4],
    proxy: BodyProxy,
    normal: Vec3,
) -> Result<[f32; 4], bool> {
    if !normal.is_finite() || normal.length_squared() < 0.5 {
        return Err(false);
    }
    let support = proxy.support(normal);
    let mut steps = [0.0; 4];
    for (k, i) in cell.into_iter().enumerate() {
        let denominator = normal.dot(directions[k]);
        // Never turn a nearly tangent direction into an enormous divided push.
        if denominator <= 0.1 {
            return Err(false);
        }
        let shell = normal.dot(shell_offset(i % COLUMNS)).max(0.0);
        // The last cell also supports a .0015-offset, interpolated hem ribbon.
        let trim = if i / COLUMNS >= ROWS - 1 { 0.0015 } else { 0.0 };
        let deficit = (support + 0.003 + shell + trim - normal.dot(robe.candidate[i])).max(0.0);
        let row = i / COLUMNS;
        if row <= CONTACT_ANCHOR && deficit > 1e-6 {
            return Err(true);
        }
        let step = if deficit > 1e-6 {
            deficit / denominator
        } else {
            0.0
        };
        let max_shift = if row == LOWER_ANCHOR {
            MAX_CONTACT_SHIFT * 0.5
        } else {
            MAX_CONTACT_SHIFT
        };
        if !step.is_finite() || robe.smooth[i] + step > max_shift {
            return Err(false);
        }
        steps[k] = step;
    }
    Ok(steps)
}

#[allow(clippy::too_many_arguments)]
fn contact_triangle(
    robe: &mut RobeRig,
    cell: [usize; 4],
    triangle: [usize; 3],
    inner: [bool; 3],
    proxy: BodyProxy,
    up: Vec3,
    solve: bool,
    report: &mut ContactReport,
) {
    let points = std::array::from_fn(|k| {
        let i = triangle[k];
        robe.candidate[i]
            - if inner[k] {
                shell_offset(i % COLUMNS)
            } else {
                Vec3::ZERO
            }
    });
    let min = points[0].min(points[1]).min(points[2]);
    let max = points[0].max(points[1]).max(points[2]);
    if !proxy.overlaps(min, max) {
        return;
    }
    let Some(normal) = proxy.contact_normal(points) else {
        return;
    };
    if !solve {
        report.remaining += 1;
        return;
    }
    let directions = cell.map(|i| contact_direction(robe.directions[i], up));
    let outward = directions.into_iter().sum::<Vec3>().normalize_or_zero();
    let steps = separation_steps(robe, cell, directions, proxy, normal).or_else(|first| {
        separation_steps(robe, cell, directions, proxy, outward).map_err(|second| first || second)
    });
    match steps {
        Ok(steps) => {
            // All four cell controls share this supporting half-space. Inner
            // skin, hem cap and interpolated trim remain on its exterior side.
            for (k, i) in cell.into_iter().enumerate() {
                robe.candidate[i] += directions[k] * steps[k];
                robe.smooth[i] += steps[k];
            }
        }
        Err(true) => report.boundary += 1,
        Err(false) => report.limited += 1,
    }
}

fn contact_sweep(
    robe: &mut RobeRig,
    proxies: &[BodyProxy; CONTACT_PROXIES],
    up: Vec3,
    solve: bool,
    report: &mut ContactReport,
) {
    for row in CONTACT_ANCHOR..ROWS {
        for column in 0..COLUMNS {
            let a = index(row, column);
            let b = index(row, column + 1);
            let c = index(row + 1, column);
            let d = index(row + 1, column + 1);
            let cell = [a, b, c, d];
            for &proxy in proxies {
                // Recompute this cheap box after prior proxy pushes. No affine
                // transforms or closest-feature work for disjoint whole cells.
                let (min, max) = cell_bounds(&robe.candidate, cell);
                if !proxy.overlaps(min, max) {
                    continue;
                }
                for inner in [false, true] {
                    for triangle in [[a, c, b], [b, c, d]] {
                        contact_triangle(
                            robe, cell, triangle, [inner; 3], proxy, up, solve, report,
                        );
                    }
                }
                if row == ROWS - 1 {
                    contact_triangle(
                        robe,
                        cell,
                        [c, c, d],
                        [false, true, false],
                        proxy,
                        up,
                        solve,
                        report,
                    );
                    contact_triangle(
                        robe,
                        cell,
                        [d, c, d],
                        [false, true, true],
                        proxy,
                        up,
                        solve,
                        report,
                    );
                }
            }
        }
    }
}

fn surface_normals(points: &[Vec3; GRID], normals: &mut [Vec3; GRID]) {
    for row in 0..=ROWS {
        let above = row.saturating_sub(1);
        let below = (row + 1).min(ROWS);
        for column in 0..COLUMNS {
            let across = points[index(row, column + 1)] - points[index(row, column + COLUMNS - 1)];
            let down = points[index(below, column)] - points[index(above, column)];
            normals[index(row, column)] = down.cross(across).normalize_or(Vec3::Z);
        }
    }
}

/// The same clamped Catmull-Rom profile used by the authored three-point tubes.
fn sash_sample(path: [Vec2; 3], t: f32) -> Vec2 {
    let segment = ((t * 2.0) as usize).min(1);
    let u = t * 2.0 - segment as f32;
    let p0 = path[segment.saturating_sub(1)];
    let p1 = path[segment];
    let p2 = path[segment + 1];
    let p3 = path[(segment + 2).min(2)];
    ((p1 * 2.0)
        + (p2 - p0) * u
        + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * u * u
        + (-p0 + p1 * 3.0 - p2 * 3.0 + p3) * u * u * u)
        * 0.5
}

fn surface_binding(points: &[Vec3; GRID], target: Vec2, clearance: f32) -> SurfaceBinding {
    let y = target.y.clamp(HEM, WAIST_TOP);
    let at = Vec2::new(target.x, y);
    let row = (0..ROWS)
        .find(|&row| y >= points[index(row + 1, 0)].y)
        .unwrap_or(ROWS - 1);
    let mut binding = SurfaceBinding {
        triangle: [index(row, 0); 3],
        weights: Vec3::X,
        lift: target.y - y,
        clearance,
    };
    let mut best_distance = f32::INFINITY;
    let mut best_z = f32::NEG_INFINITY;
    for column in 0..COLUMNS {
        let a = index(row, column);
        let b = index(row, column + 1);
        let c = index(row + 1, column);
        let d = index(row + 1, column + 1);
        for triangle in [[a, c, b], [b, c, d]] {
            let [a, b, c] = triangle.map(|i| points[i]);
            if a.z + b.z + c.z <= 0.0 {
                continue;
            }
            let ab = (b - a).truncate();
            let ac = (c - a).truncate();
            let area = ab.perp_dot(ac);
            if area.abs() < 0.0000001 {
                continue;
            }
            let delta = at - a.truncate();
            let wb = delta.perp_dot(ac) / area;
            let wc = ab.perp_dot(delta) / area;
            // The recipe lies on the front. Clamping also gives a bounded
            // nearest surface binding if a later recipe reaches an edge.
            let weights = Vec3::new(1.0 - wb - wc, wb, wc).max(Vec3::ZERO);
            let weights = weights / weights.element_sum();
            let projected = a * weights.x + b * weights.y + c * weights.z;
            let distance = projected.truncate().distance_squared(at);
            if distance < best_distance - 0.00000001
                || ((distance - best_distance).abs() <= 0.00000001 && projected.z > best_z)
            {
                binding.triangle = triangle;
                binding.weights = weights;
                best_distance = distance;
                best_z = projected.z;
            }
        }
    }
    binding
}

fn make_trim(points: &[Vec3; GRID], recipes: &[SashTail]) -> SurfaceTrim {
    let mut bindings = Vec::with_capacity(recipes.len() * SASH_VERTICES);
    let mut clearance = 0.003;
    for recipe in recipes {
        // Distinct cloth layers do not occupy a coplanar overlap. The inner
        // side of each elliptical strip still clears its supporting surface.
        let mut max_depth: f32 = 0.0;
        for row in 0..=SASH_ROWS {
            let t = row as f32 / SASH_ROWS as f32;
            let center = sash_sample(recipe.path, t);
            let radii = sash_sample(recipe.radii, t);
            max_depth = max_depth.max(radii.y * HIP_SCALE.z);
            for side in 0..SASH_SIDES {
                let angle = side as f32 / SASH_SIDES as f32 * TAU;
                let at = Vec2::new((center.x + radii.x * angle.cos()) * HIP_SCALE.x, center.y);
                bindings.push(surface_binding(
                    points,
                    at,
                    clearance + radii.y * HIP_SCALE.z * (1.0 + angle.sin()),
                ));
            }
        }
        for end in [0, 2] {
            bindings.push(surface_binding(
                points,
                Vec2::new(recipe.path[end].x * HIP_SCALE.x, recipe.path[end].y),
                clearance + recipe.radii[end].y * HIP_SCALE.z,
            ));
        }
        // Preserve the full thickness of overlapping tails, not merely a
        // polygon offset: each new layer clears the preceding closed tube.
        clearance += max_depth * 2.0 + 0.0015;
    }
    SurfaceTrim {
        points: vec![Vec3::ZERO; bindings.len()].into_boxed_slice(),
        normals: vec![Vec3::Z; bindings.len()].into_boxed_slice(),
        bindings: bindings.into_boxed_slice(),
    }
}

fn place_trim(trim: &mut SurfaceTrim, points: &[Vec3; GRID], normals: &[Vec3; GRID]) {
    for (i, binding) in trim.bindings.iter().enumerate() {
        let [a, b, c] = binding.triangle;
        let w = binding.weights;
        let n = (normals[a] * w.x + normals[b] * w.y + normals[c] * w.z).normalize_or(Vec3::Z);
        trim.points[i] = points[a] * w.x
            + points[b] * w.y
            + points[c] * w.z
            + n * binding.clearance
            + Vec3::Y * binding.lift;
        trim.normals[i] = n;
    }
    for start in (0..trim.points.len()).step_by(SASH_VERTICES) {
        for row in 0..=SASH_ROWS {
            let above = row.saturating_sub(1);
            let below = (row + 1).min(SASH_ROWS);
            for side in 0..SASH_SIDES {
                let i = start + row * SASH_SIDES + side;
                let across = trim.points[start + row * SASH_SIDES + (side + 1) % SASH_SIDES]
                    - trim.points[start + row * SASH_SIDES + (side + SASH_SIDES - 1) % SASH_SIDES];
                let down = trim.points[start + below * SASH_SIDES + side]
                    - trim.points[start + above * SASH_SIDES + side];
                trim.normals[i] = across.cross(down).normalize_or(trim.normals[i]);
            }
        }
        let caps = start + (SASH_ROWS + 1) * SASH_SIDES;
        let ring_center = |row: usize| {
            (0..SASH_SIDES)
                .map(|side| trim.points[start + row * SASH_SIDES + side])
                .sum::<Vec3>()
                / SASH_SIDES as f32
        };
        trim.normals[caps] = (trim.points[caps] - ring_center(1)).normalize_or(Vec3::Y);
        trim.normals[caps + 1] =
            (trim.points[caps + 1] - ring_center(SASH_ROWS - 1)).normalize_or(-Vec3::Y);
    }
}

fn write_attributes(
    mesh: &mut Mesh,
    points: &[Vec3; GRID],
    normals: &[Vec3; GRID],
    trim: &SurfaceTrim,
) {
    if let Some(VertexAttributeValues::Float32x3(values)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for i in 0..GRID {
            values[i] = points[i].to_array();
            values[GRID + i] = (points[i] - shell_offset(i % COLUMNS)).to_array();
        }
        for row in 0..2 {
            let blend = if row == 0 {
                1.0 - 0.018 / ROW_HEIGHT
            } else {
                1.0
            };
            for column in 0..COLUMNS {
                let p = points[index(ROWS - 1, column)].lerp(points[index(ROWS, column)], blend);
                let n = normals[index(ROWS - 1, column)]
                    .lerp(normals[index(ROWS, column)], blend)
                    .normalize_or(Vec3::Z);
                values[GRID * 2 + row * COLUMNS + column] = (p + n * 0.0015).to_array();
            }
        }
        for (i, p) in trim.points.iter().enumerate() {
            values[BODY_VERTICES + i] = p.to_array();
        }
    }
    if let Some(VertexAttributeValues::Float32x3(values)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        for i in 0..GRID {
            values[i] = normals[i].to_array();
            values[GRID + i] = (-normals[i]).to_array();
        }
        for row in 0..2 {
            let blend = if row == 0 {
                1.0 - 0.018 / ROW_HEIGHT
            } else {
                1.0
            };
            for column in 0..COLUMNS {
                values[GRID * 2 + row * COLUMNS + column] = normals[index(ROWS - 1, column)]
                    .lerp(normals[index(ROWS, column)], blend)
                    .normalize_or(Vec3::Z)
                    .to_array();
            }
        }
        for (i, n) in trim.normals.iter().enumerate() {
            values[BODY_VERTICES + i] = n.to_array();
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn(
    commands: &mut Commands,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    hips: Entity,
    recipe: outfit::FittedRobe,
    body: HumanoidBody,
    boot: BootShape,
    feet: [(Vec3, Vec3); 3],
    sashes: &[SashTail],
) -> RobeRig {
    // One tiny shared recipe supplies the existing matte material. Dynamic
    // garment meshes never enter the appearance cache or mutate another wearer.
    let material = library
        .get("creature/robe-material".to_owned(), meshes, || {
            let mut p = Parts::default();
            p.matte.tri([Vec3::ZERO, Vec3::X, Vec3::Y], Vec3::ONE);
            p
        })
        .parts[0]
        .material
        .clone();
    let shapes = [body.thigh, body.shin];
    let belt = belt_radii(body, WAIST_TOP);
    let rest: Box<[Vec3; GRID]> = Box::new(std::array::from_fn(|i| {
        neutral_fitted(recipe.fold_seed, body, belt, i / COLUMNS, i % COLUMNS)
    }));
    let directions: Box<[Vec3; GRID]> = Box::new(std::array::from_fn(|i| {
        rest[i].with_y(0.0).normalize_or(Vec3::Z)
    }));
    let points = rest.clone();
    let candidate = points.clone();
    let mut normals = Box::new([Vec3::ZERO; GRID]);
    surface_normals(&points, &mut normals);
    let mut trim = make_trim(&points, sashes);
    place_trim(&mut trim, &points, &normals);
    let vertices = BODY_VERTICES + trim.points.len();
    let mut colors = vec![[0.0; 4]; vertices];
    for i in 0..GRID {
        let angle = (i % COLUMNS) as f32 / COLUMNS as f32 * TAU;
        let phase = rand(u64::from(recipe.fold_seed) + 73, 0) * 0.4;
        let shade = 0.97 + 0.03 * (angle * 12.0 + phase).cos();
        colors[i] = (recipe.color * shade).extend(1.0).to_array();
        colors[GRID + i] = (recipe.color * shade * 0.70).extend(1.0).to_array();
    }
    for color in &mut colors[GRID * 2..BODY_VERTICES] {
        *color = recipe.trim.extend(1.0).to_array();
    }
    for (tail, recipe) in sashes.iter().enumerate() {
        let start = BODY_VERTICES + tail * SASH_VERTICES;
        colors[start..start + SASH_VERTICES].fill(recipe.color.extend(1.0).to_array());
    }
    // Match Builder::finish: palette pigments are sRGB and vertex colors
    // enter Bevy's lighting path in linear space.
    for color in &mut colors {
        let pigment = Vec3::new(color[0], color[1], color[2]);
        let display = pigment.min(Vec3::ONE);
        let excess = pigment - display;
        let linear = Color::srgb(display.x, display.y, display.z).to_linear();
        *color = [
            linear.red + excess.x,
            linear.green + excess.y,
            linear.blue + excess.z,
            color[3],
        ];
    }
    let mut indices = Vec::with_capacity(
        ROWS * COLUMNS * 12 + COLUMNS * 18 + sashes.len() * (SASH_ROWS + 1) * SASH_SIDES * 6,
    );
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let a = index(row, column) as u32;
            let b = index(row, column + 1) as u32;
            let c = index(row + 1, column) as u32;
            let d = index(row + 1, column + 1) as u32;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
            let inner = GRID as u32;
            indices.extend_from_slice(&[
                inner + a,
                inner + b,
                inner + c,
                inner + b,
                inner + d,
                inner + c,
            ]);
        }
    }
    for column in 0..COLUMNS {
        for row in [0, ROWS] {
            let a = index(row, column) as u32;
            let b = index(row, column + 1) as u32;
            let c = a + GRID as u32;
            let d = b + GRID as u32;
            if row == 0 {
                indices.extend_from_slice(&[a, b, c, b, d, c]);
            } else {
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        let a = (GRID * 2 + column) as u32;
        let b = (GRID * 2 + (column + 1) % COLUMNS) as u32;
        let c = a + COLUMNS as u32;
        let d = b + COLUMNS as u32;
        indices.extend_from_slice(&[a, c, b, b, c, d]);
    }
    for tail in 0..sashes.len() {
        let start = (BODY_VERTICES + tail * SASH_VERTICES) as u32;
        let sides = SASH_SIDES as u32;
        for row in 0..SASH_ROWS {
            for side in 0..SASH_SIDES {
                let a = start + (row * SASH_SIDES + side) as u32;
                let b = start + (row * SASH_SIDES + (side + 1) % SASH_SIDES) as u32;
                let c = a + sides;
                let d = b + sides;
                indices.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }
        let caps = start + ((SASH_ROWS + 1) * SASH_SIDES) as u32;
        for side in 0..SASH_SIDES {
            let a = start + side as u32;
            let b = start + ((side + 1) % SASH_SIDES) as u32;
            indices.extend_from_slice(&[caps, b, a]);
            let end = (SASH_ROWS * SASH_SIDES) as u32;
            indices.extend_from_slice(&[caps + 1, a + end, b + end]);
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0; 3]; vertices])
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0; 3]; vertices])
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(crate::props::compact_indices(indices, vertices));
    write_attributes(&mut mesh, &points, &normals, &trim);
    let mesh = meshes.add(mesh);
    let entity = commands
        .spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::default(),
            Visibility::default(),
            Aabb {
                center: bevy::math::Vec3A::new(0.0, -0.4, 0.0),
                half_extents: bevy::math::Vec3A::new(1.2, 0.7, 1.2),
            },
            crate::picking::LooseBounds,
        ))
        .id();
    commands.entity(hips).add_child(entity);
    RobeRig {
        mesh,
        retained: Vec::new(),
        overlays: Vec::new(),
        shapes,
        boot,
        feet,
        rest,
        directions,
        points,
        candidate,
        normals,
        displacement: Box::new([0.0; GRID]),
        smooth: Box::new([0.0; GRID]),
        neutral_lengths: None,
        contacts: ContactReport::default(),
        trim,
        waist: None,
        last_rot: [Quat::IDENTITY; 9],
        last_off: [Vec3::ZERO; 9],
        dirty: true,
    }
}

/// Fixed buffers and fixed topology; only positions/normals change. Unchanged
/// poses leave the mesh untouched, including quiet catalog and settled corpses.
pub(super) fn place(
    robe: &mut RobeRig,
    rest: &[Vec3; JOINTS],
    rot: &[Quat; JOINTS],
    off: &[Vec3; JOINTS],
    meshes: &mut Assets<Mesh>,
) {
    let rotations = POSE_JOINTS.map(|j| rot[j as usize]);
    let offsets = POSE_JOINTS.map(|j| off[j as usize]);
    if !robe.dirty && rotations == robe.last_rot && offsets == robe.last_off {
        return;
    }
    if let Some(waist) = &mut robe.waist {
        let next = Affine3A::from_rotation_translation(
            rot[J::Torso as usize],
            rest[J::Torso as usize] + off[J::Torso as usize],
        );
        if waist.torso != next {
            waist.torso = next;
            robe.dirty = true;
        }
    }
    let zero_rise = [0.0; COLUMNS];
    if robe.neutral_lengths.is_none() {
        // spawn() precedes authored leg joints. Initialize once from their
        // immutable rest offsets and an explicit neutral pose, never from the
        // first actual pose (which may already be a fallen corpse).
        let neutral_rot = [Quat::IDENTITY; JOINTS];
        let neutral_off = [Vec3::ZERO; JOINTS];
        let limbs = posed_limbs(robe.shapes, robe.boot, rest, &neutral_rot, &neutral_off);
        let feet = posed_feet(robe.feet, &limbs, rest, &neutral_rot, &neutral_off);
        fit_rows(robe, &limbs, &feet, &zero_rise, false, true);
        spread_rows(robe, false);
        candidate_rows(robe, &zero_rise);
        fit_retained_layers(robe, true);
        robe.neutral_lengths = Some(column_lengths(&robe.candidate));
    }
    let limbs = posed_limbs(robe.shapes, robe.boot, rest, rot, off);
    let feet = posed_feet(robe.feet, &limbs, rest, rot, off);
    fit_rows(robe, &limbs, &feet, &zero_rise, false, false);
    spread_rows(robe, false);
    candidate_rows(robe, &zero_rise);
    let budget = robe.neutral_lengths.unwrap();
    let mut rise = zero_rise;
    for _ in 0..2 {
        let lengths = column_lengths(&robe.candidate);
        let mut next = std::array::from_fn(|c| {
            (rise[c] + (lengths[c] - budget[c]).max(0.0)).min(MAX_HEM_RISE)
        });
        // Spread lift gently between neighboring columns, never lower a
        // column whose bend already consumed that much of its length budget.
        for _ in 0..2 {
            next = std::array::from_fn(|c| {
                next[c].max(
                    (next[c] * 2.0 + next[(c + 1) % COLUMNS] + next[(c + COLUMNS - 1) % COLUMNS])
                        * 0.25,
                )
            });
        }
        if next == rise {
            break;
        }
        rise = next;
        fit_rows(robe, &limbs, &feet, &rise, true, false);
        spread_rows(robe, true);
        candidate_rows(robe, &rise);
    }
    // Pattern shaping precedes all floor/contact constraints. It must never
    // overwrite the x/z components of an already accepted contact correction.
    fit_retained_layers(robe, false);
    let rotation = rot[J::Lift as usize] * rot[J::Hips as usize];
    let origin = off[J::Lift as usize]
        + rot[J::Lift as usize] * (rest[J::Hips as usize] + off[J::Hips as usize]);
    let up = rotation.inverse() * Vec3::Y;
    for i in (LOWER_ANCHOR + 1) * COLUMNS..GRID {
        if up.y <= 0.3 {
            continue;
        }
        let mut p = robe.candidate[i];
        let lift = (0.032 - (origin + rotation * p).y).max(0.0);
        if lift > 0.0 {
            p += up * lift;
            let tangent = contact_direction(robe.directions[i], up);
            let contact = envelope(&limbs, p, tangent)
                .max(foot_far(feet[0], p, tangent))
                .max(foot_far(feet[1], p, tangent));
            p += tangent * (contact + 0.010).max(0.0);
        }
        robe.candidate[i] = p;
    }
    constrain_retained_layers(robe, up);
    let proxies = body_proxies(&limbs, &feet);
    // Reuse the no-longer-needed smoothing buffer as cumulative contact travel.
    // Every accepted contact uses these same per-vertex directions. Later
    // nonnegative pushes preserve earlier supporting half-spaces and floor
    // height; no smoothing or vertical adjustment is allowed afterward.
    robe.smooth.fill(0.0);
    let mut report = ContactReport::default();
    for _ in 0..2 {
        contact_sweep(robe, &proxies, up, true, &mut report);
    }
    contact_sweep(robe, &proxies, up, false, &mut report);
    if report != robe.contacts {
        bevy::log::debug!(
            boundary = report.boundary,
            limited = report.limited,
            remaining = report.remaining,
            "caster robe constrained contacts"
        );
        robe.contacts = report;
    }
    let changed = robe.points.as_ref() != robe.candidate.as_ref();
    if !changed && !robe.dirty {
        robe.last_rot = rotations;
        robe.last_off = offsets;
        return;
    }
    robe.points.copy_from_slice(robe.candidate.as_ref());
    robe.dirty = true;
    surface_normals(&robe.points, &mut robe.normals);
    place_trim(&mut robe.trim, &robe.points, &robe.normals);
    if let Some(mut mesh) = meshes.get_mut(&robe.mesh) {
        write_attributes(&mut mesh, &robe.points, &robe.normals, &robe.trim);
        robe.last_rot = rotations;
        robe.last_off = offsets;
        robe.dirty = false;
    }
    place_waist(robe, meshes);
    place_overlays(robe, meshes);
}
