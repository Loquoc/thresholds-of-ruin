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

/// Compare a second wearer in a warm library against an independent cold build.
/// Each wearer must get its own pose and exactly the requested geometry and color.
fn check_limbs(first: Look, second: Look, joints: [J; 2], shared: bool) {
    let (mut world, original, mut library, mut meshes) = spawn_one(&first);
    let parent = world.spawn(Transform::default()).id();
    let mut queue = bevy::ecs::world::CommandQueue::default();
    let warm = spawn(
        &mut Commands::new(&mut queue, &world),
        &mut library,
        &mut meshes,
        parent,
        &second,
    );
    queue.apply(&mut world);
    let (reference, cold, _, fresh) = spawn_one(&second);
    for joint in joints {
        let a = original.joint(joint).unwrap();
        let b = warm.joint(joint).unwrap();
        assert_ne!(a, b);
        let initial = joint_meshes(&world, &original, &meshes, a);
        let actual = joint_meshes(&world, &warm, &meshes, b);
        let expected = joint_meshes(&reference, &cold, &fresh, cold.joint(joint).unwrap());
        assert!(!actual.is_empty() && !initial.is_empty());
        assert_eq!(actual.len(), expected.len());
        for (part, target) in actual.iter().zip(expected) {
            assert_eq!(part.transform, target.transform);
            assert_eq!(
                part.mesh.get_index_buffer_bytes(),
                target.mesh.get_index_buffer_bytes()
            );
            assert!(
                part.mesh.create_packed_vertex_buffer_data()
                    == target.mesh.create_packed_vertex_buffer_data(),
                "warm cache changed {joint:?} on {}",
                second.key
            );
        }
        assert_eq!(
            std::ptr::eq(initial[0].mesh, actual[0].mesh),
            shared,
            "{joint:?} on {} and {}",
            first.key,
            second.key
        );
    }
}

fn check_upper_arms(first: Look, second: Look, shared: bool) {
    check_limbs(first, second, [J::ArmL, J::ArmR], shared);
}

#[test]
fn helmet_changes_share_body_meshes_without_losing_the_raised_hood() {
    use tor_protocol::livery::Livery;
    let wearer = |head: Option<(&str, Livery)>| {
        let mut gear = Equipment::default();
        gear.select_finished("hooded-cloak", Some(Livery::ROYAL))
            .unwrap();
        gear.select_finished("plate-mail", Some(Livery::CRIMSON))
            .unwrap();
        if let Some((item, dye)) = head {
            gear.select_finished(item, Some(dye)).unwrap();
        }
        Look::with_choice(
            CreatureModel::Human,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .liveried(Some(Livery::SOLAR))
        .equipped(gear)
    };
    let helm = wearer(Some(("crested-helmet", Livery::ROYAL)));
    let body = [J::Torso, J::Hips];
    check_limbs(
        helm.clone(),
        wearer(Some(("fedora", Livery::VERDANT))),
        body,
        true,
    );
    check_limbs(helm, wearer(None), body, false);
}

#[test]
fn trouser_thigh_reuse_preserves_cut_pigment_and_accessories() {
    let zombie = |hair, build, woman| {
        Look::with_choice(
            CreatureModel::Zombie,
            17,
            Some(Variant {
                hair,
                build,
                woman,
                ..default()
            }),
        )
    };
    let legs = [J::LegL, J::LegR];
    let first = zombie(0, 1, false);
    check_limbs(first.clone(), zombie(2, 1, false), legs, true);
    check_limbs(zombie(0, 1, true), zombie(2, 1, true), legs, true);
    check_limbs(first.clone(), zombie(0, 2, false), legs, false);
    check_limbs(first.clone(), zombie(0, 1, true), legs, false);
    let mut dyed = zombie(2, 1, false);
    let mut outfit = Outfit::worn(&dyed);
    outfit.legs = Legs::Trousers(Vec3::ONE);
    dyed.outfit = Some(outfit);
    check_limbs(first.clone(), dyed, legs, false);
    let mut trimmed = zombie(2, 1, false);
    let mut outfit = Outfit::worn(&trimmed);
    outfit.trimmings.garter = Some(outfit::Garter::low_relief(Vec3::ONE));
    trimmed.outfit = Some(outfit);
    check_limbs(first, trimmed, legs, false);
}

#[test]
fn upper_arm_reuse_ignores_unrelated_appearance_but_preserves_side_and_fit() {
    let vampire = |build| {
        Look::with_choice(
            CreatureModel::Vampire,
            17,
            Some(Variant {
                build,
                woman: true,
                skin: 3,
                ..default()
            }),
        )
    };
    let first = Look::with_choice(CreatureModel::Vampire, 17, Some(Variant::default()));
    check_upper_arms(first.clone(), vampire(1), true);
    check_upper_arms(first, vampire(2), false);
}

#[test]
fn bare_arms_share_only_with_matching_pigment_and_layers() {
    let zombie = |hair, skin| {
        Look::with_choice(
            CreatureModel::Zombie,
            17,
            Some(Variant {
                hair,
                skin,
                ..default()
            }),
        )
    };
    let first = zombie(0, 1);
    check_upper_arms(first.clone(), zombie(2, 1), true);
    check_upper_arms(first.clone(), zombie(0, 2), false);
    let mut dressed = first.clone();
    let mut outfit = Outfit::worn(&first);
    outfit.trimmings.armlets = Some(Vec3::ONE);
    dressed.outfit = Some(outfit);
    check_upper_arms(first, dressed, false);
}

#[test]
fn cloak_changes_preserve_arm_meshes_but_cuffs_and_plate_stay_distinct() {
    use tor_protocol::livery::Livery;
    let wearer = |armor, cloak: Option<&str>, gloves| {
        let mut gear = Equipment::default();
        if let Some(dye) = armor {
            gear.select_finished("plate-mail", Some(dye)).unwrap();
        }
        if let Some(item) = cloak {
            gear.select_finished(item, Some(Livery::VERDANT)).unwrap();
        }
        if gloves {
            gear.select("riding-gloves").unwrap();
        }
        Look::with_choice(
            CreatureModel::Human,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .equipped(gear)
    };
    let fore = [J::ForeL, J::ForeR];
    for armor in [None, Some(Livery::CRIMSON)] {
        let plain = wearer(armor, None, false);
        let cape = wearer(armor, Some("opera-cloak"), false);
        let gloved = wearer(armor, Some("hooded-cloak"), true);
        check_upper_arms(plain.clone(), cape.clone(), true);
        check_limbs(plain.clone(), cape, fore, true);
        check_upper_arms(plain.clone(), gloved.clone(), true);
        check_limbs(plain, gloved, fore, false);
    }
    let red = wearer(Some(Livery::CRIMSON), None, false);
    let blue = wearer(Some(Livery::ROYAL), None, false);
    check_upper_arms(red.clone(), blue.clone(), false);
    check_limbs(red, blue, fore, false);
}

#[test]
fn matching_grips_and_boots_share_across_houses_but_keep_their_own_finish() {
    use tor_protocol::livery::Livery;
    let wearer = |house, finish| {
        let mut gear = Equipment::default();
        for item in ["riding-gloves", "riding-boots"] {
            gear.select_finished(item, Some(finish)).unwrap();
        }
        Look::with_choice(
            CreatureModel::Human,
            17,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .liveried(Some(house))
        .equipped(gear)
    };
    let original = wearer(Livery::ROYAL, Livery::CRIMSON);
    let allied = wearer(Livery::VERDANT, Livery::CRIMSON);
    let swapped = wearer(Livery::ROYAL, Livery::ROYAL);
    for joints in [[J::HandL, J::HandR], [J::FootL, J::FootR]] {
        check_limbs(original.clone(), allied.clone(), joints, true);
        check_limbs(original.clone(), swapped.clone(), joints, false);
    }
}

#[test]
fn dressed_hero_has_no_spikes_behind_the_waist() {
    use tor_protocol::livery::Livery;
    for armor in [false, true] {
        let mut gear = Equipment::default();
        gear.select_finished("hooded-cloak", Some(Livery::ROYAL))
            .unwrap();
        if armor {
            gear.select_finished("plate-mail", Some(Livery::CRIMSON))
                .unwrap();
        }
        let look = Look::with_choice(
            CreatureModel::Human,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .liveried(Some(Livery::SOLAR))
        .equipped(gear);
        let (world, rig, _, meshes) = spawn_one(&look);
        let torso = rig.joint(J::Torso).unwrap();
        let parts = joint_meshes(&world, &rig, &meshes, torso);
        assert!(!parts.is_empty());
        for part in parts {
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(vertices)) =
                part.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("expected torso positions")
            };
            for vertex in vertices {
                let at = part.transform.transform_point3(Vec3::from_array(*vertex));
                assert!(at.z.abs() < 0.48, "torso outlier {at:?}, plate={armor}");
            }
        }
    }
}
