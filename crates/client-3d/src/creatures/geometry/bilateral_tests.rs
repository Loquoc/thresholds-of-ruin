use super::*;
use crate::creatures::{geometry::test_support::joint_meshes, rogue_tests::spawn_one};

#[test]
fn matching_biped_limbs_reuse_meshes_but_pose_independently() {
    let look = Look::with_choice(CreatureModel::Zombie, 17, Some(Variant::default()));
    let (mut world, rig, _, meshes) = spawn_one(&look);
    for (left, right) in [
        (J::LegL, J::LegR),
        (J::ShinL, J::ShinR),
        (J::FootL, J::FootR),
        (J::ForeL, J::ForeR),
    ] {
        let a = rig.joint(left).unwrap();
        let b = rig.joint(right).unwrap();
        assert_ne!(a, b);
        let lhs = joint_meshes(&world, &rig, &meshes, a);
        let rhs = joint_meshes(&world, &rig, &meshes, b);
        assert!(!lhs.is_empty());
        assert_eq!(lhs.len(), rhs.len());
        for (l, r) in lhs.iter().zip(&rhs) {
            assert_eq!(l.transform, r.transform);
            assert!(
                std::ptr::eq(l.mesh, r.mesh),
                "{left:?} and {right:?} rebuilt identical geometry"
            );
        }
        let before = *world.get::<Transform>(b).unwrap();
        world.get_mut::<Transform>(a).unwrap().rotate_x(0.2);
        assert_eq!(*world.get::<Transform>(b).unwrap(), before);
    }
}

#[test]
fn asymmetric_biped_limbs_keep_their_authored_sides() {
    for (model, wardrobe, pairs) in [
        (
            CreatureModel::Human,
            Wardrobe::Jungle,
            &[(J::LegL, J::LegR)][..],
        ),
        (
            CreatureModel::Hobgoblin,
            Wardrobe::Native,
            &[(J::ShinL, J::ShinR)],
        ),
        (
            CreatureModel::Sentinel,
            Wardrobe::Native,
            &[(J::ShinL, J::ShinR), (J::ForeL, J::ForeR)],
        ),
        (
            CreatureModel::Yeti,
            Wardrobe::Native,
            &[
                (J::LegL, J::LegR),
                (J::ShinL, J::ShinR),
                (J::ForeL, J::ForeR),
            ],
        ),
    ] {
        let look = Look::with_choice(
            model,
            17,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .dressed(wardrobe);
        let (world, rig, _, meshes) = spawn_one(&look);
        let geometry = |j| {
            joint_meshes(&world, &rig, &meshes, rig.joint(j).unwrap())
                .iter()
                .map(|part| part.mesh.create_packed_vertex_buffer_data())
                .collect::<Vec<_>>()
        };
        for &(left, right) in pairs {
            let lhs = geometry(left);
            let rhs = geometry(right);
            assert!(!lhs.is_empty() && !rhs.is_empty());
            assert!(
                lhs != rhs,
                "{model:?} lost side-specific geometry on {left:?}"
            );
        }
    }
}
