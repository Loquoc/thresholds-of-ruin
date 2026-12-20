use super::*;
use bevy::mesh::VertexAttributeValues;
use std::collections::BTreeMap;

#[test]
fn membrane_emission_has_closed_thickness_on_both_wing_sides() {
    for side in [-1.0, 1.0] {
        let mut parts = Parts::default();
        rogue::membrane(
            &mut parts.matte,
            Vec3::ZERO,
            &[
                Vec3::new(side * 0.6, 0.0, 0.1),
                Vec3::new(side * 0.5, 0.0, -0.25),
                Vec3::new(side * 0.2, 0.0, -0.4),
            ],
            Vec3::Y,
            Vec3::new(0.4, 0.1, 0.3),
        );
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<StandardMaterial>::default();
        let material = crate::props::PropMaterials::new(&mut materials);
        let _model = parts.finish(&mut meshes, &material);
        let mut edges = BTreeMap::new();
        let mut volume = 0.0;
        for (_, mesh) in meshes.iter() {
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("positions")
            };
            let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
            for tri in indices.as_chunks::<3>().0 {
                let p = tri.map(|i| Vec3::from(points[i]));
                volume += p[0].dot(p[1].cross(p[2])) / 6.0;
                let keys = p.map(|v| v.to_array().map(|x| (x * 1_000_000.0).round() as i32));
                for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                    let (key, sign) = if keys[a] < keys[b] {
                        ((keys[a], keys[b]), 1)
                    } else {
                        ((keys[b], keys[a]), -1)
                    };
                    let entry = edges.entry(key).or_insert((0, 0));
                    entry.0 += 1;
                    entry.1 += sign;
                }
            }
        }
        assert!(
            volume > 0.0001,
            "membrane must have actual enclosed thickness: {volume}"
        );
        assert!(
            edges.values().all(|v| *v == (2, 0)),
            "one closed volume, without doubled coplanar faces or internal walls"
        );
    }
}

/// Exercise the real emitted skin, including duplicate positions at creases
/// and volume rims, under opposite extreme wrist bends. A pair of rigid
/// sheets cannot satisfy the one-connected-volume and shared-skin checks.
#[test]
fn membranous_wings_share_a_closed_skin_across_arm_and_wrist() {
    use crate::creatures::rogue_tests::spawn_one;
    use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
    use std::collections::BTreeSet;

    for model in [CreatureModel::Bat, CreatureModel::Dragon] {
        let (mut world, rig, _, meshes) = spawn_one(&Look::of(model, 42));
        let body = rig.joint(J::Body).unwrap();
        for (side, a, h) in [(1.0, J::WingL, J::WingTipL), (-1.0, J::WingR, J::WingTipR)] {
            let arm = rig.joint(a).unwrap();
            let hand = rig.joint(h).unwrap();
            let root = rig.rest[a as usize];
            let wrist = rig.rest[h as usize];
            let mut query = world.query::<(&Mesh3d, &SkinnedMesh, &ChildOf)>();
            let layers: Vec<_> = query
                .iter(&world)
                .filter(|(_, skin, _)| skin.joints.as_slice() == [body, arm, hand])
                .collect();
            assert_eq!(
                layers.len(),
                1,
                "{model:?} {side}: one articulated wing skin"
            );
            let (mesh_handle, skin, parent) = layers[0];
            assert_eq!(parent.parent(), arm);
            let mesh = meshes.get(&mesh_handle.0).unwrap();
            let bindposes = world.resource::<Assets<SkinnedMeshInverseBindposes>>();
            let bind = bindposes.get(&skin.inverse_bindposes).unwrap();
            assert_eq!(bind.len(), 3);
            assert_eq!(bind[0], Mat4::from_translation(root));
            assert_eq!(bind[1], Mat4::IDENTITY);
            assert_eq!(bind[2], Mat4::from_translation(-wrist));
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("wing skin positions")
            };
            let Some(VertexAttributeValues::Float32x4(weights)) =
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
            else {
                panic!("wing skin weights")
            };
            let Some(VertexAttributeValues::Uint16x4(indices)) =
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
            else {
                panic!("wing skin joint indices")
            };
            assert_eq!(positions.len(), weights.len());
            assert_eq!(positions.len(), indices.len());
            assert!(positions
                .iter()
                .zip(weights)
                .zip(indices)
                .all(|((p, w), i)| {
                    p.iter().all(|v| v.is_finite())
                        && w.iter().all(|v| v.is_finite() && *v >= 0.0)
                        && (w.iter().sum::<f32>() - 1.0).abs() < 1e-5
                        && *i == [0, 1, 2, 0]
                }));
            let count_fixed = |joint: usize| weights.iter().filter(|w| w[joint] > 0.99999).count();
            assert!(
                count_fixed(1) > 10 && count_fixed(2) > 10,
                "real arm and finger anchors"
            );
            if model == CreatureModel::Bat {
                assert!(
                    count_fixed(0) > 0,
                    "the inner wing anchors to the body flank"
                );
            }

            let key = |p: Vec3| p.to_array().map(|x| (x * 1_000_000.0).round() as i32);
            let mut edges = BTreeMap::new();
            let mut neighbours: BTreeMap<[i32; 3], BTreeSet<[i32; 3]>> = BTreeMap::new();
            let corners: Vec<_> = mesh.indices().unwrap().iter().collect();
            for t in corners.as_chunks::<3>().0 {
                let [p, q, r] = t.map(|i| key(positions[i].into()));
                for (a, b) in [(p, q), (q, r), (r, p)] {
                    neighbours.entry(a).or_default().insert(b);
                    neighbours.entry(b).or_default().insert(a);
                    let (pair, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                    let entry = edges.entry(pair).or_insert((0, 0));
                    entry.0 += 1;
                    entry.1 += sign;
                }
            }
            assert!(
                edges.values().all(|v| *v == (2, 0)),
                "{model:?} {side}: closed oriented volume"
            );
            let mut stack = vec![*neighbours.keys().next().unwrap()];
            let mut visited = BTreeSet::new();
            while let Some(p) = stack.pop() {
                if visited.insert(p) {
                    stack.extend(neighbours[&p].iter().copied());
                }
            }
            assert_eq!(
                visited.len(),
                neighbours.len(),
                "the membrane is one connected piece"
            );

            for bend in [-1.0, 0.0, 1.0] {
                let arm_pose = Mat4::from_rotation_translation(
                    Quat::from_rotation_z(0.65 * side * bend),
                    root,
                );
                let hand_pose = arm_pose
                    * Mat4::from_rotation_translation(
                        Quat::from_rotation_y(-0.66 * side * bend)
                            * Quat::from_rotation_z(0.96 * side * bend),
                        wrist,
                    );
                let frames = [
                    Mat4::IDENTITY * bind[0],
                    arm_pose * bind[1],
                    hand_pose * bind[2],
                ];
                let mut posed_corners = BTreeMap::<[i32; 3], Vec3>::new();
                for (&p, &w) in positions.iter().zip(weights) {
                    let local = Vec3::from(p);
                    let posed = frames
                        .iter()
                        .zip(w)
                        .map(|(f, weight)| f.transform_point3(local) * weight)
                        .sum::<Vec3>();
                    assert!(posed.is_finite());
                    if let Some(previous) = posed_corners.insert(key(local), posed) {
                        assert!(
                            previous.distance(posed) < 1e-5,
                            "{model:?} {side} bend={bend}: separated skin at {local:?}"
                        );
                    }
                }
            }
        }
    }
}
