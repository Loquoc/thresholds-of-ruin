use super::*;
use crate::creatures::rogue_tests::spawn_one;
use bevy::mesh::VertexAttributeValues;

fn vertices(world: &World, rig: &Rig, meshes: &Assets<Mesh>, joint: Entity) -> Vec<Vec3> {
    let mut points = Vec::new();
    for surface in super::test_support::joint_meshes(world, rig, meshes, joint) {
        let Some(VertexAttributeValues::Float32x3(values)) =
            surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("equine mesh positions")
        };
        points.extend(
            values
                .iter()
                .map(|point| surface.transform.transform_point3((*point).into())),
        );
    }
    assert!(!points.is_empty());
    points
}

#[test]
fn equine_cache_shares_rigid_parts_without_recoloring_or_linking_poses() {
    use super::test_support::joint_meshes;
    for species in [CreatureModel::Quagga, CreatureModel::BlackUnicorn] {
        let look = |build, pattern, shade| {
            Look::with_choice(
                species,
                42,
                Some(Variant {
                    build,
                    pattern,
                    shade,
                    ..default()
                }),
            )
        };
        let (mut world, first, mut library, mut meshes) = spawn_one(&look(0, 0, 2));
        for (pattern, shade) in [(1, 2), (1, 4), (0, 2)] {
            let other = look(2, pattern, shade);
            let parent = world.spawn(Transform::default()).id();
            let mut queue = bevy::ecs::world::CommandQueue::default();
            let second = spawn(
                &mut Commands::new(&mut queue, &world),
                &mut library,
                &mut meshes,
                parent,
                &other,
            );
            queue.apply(&mut world);
            let (reference, independent, _, original) = spawn_one(&other);
            for j in [
                J::Body,
                J::Neck,
                J::Snout,
                J::Tail,
                J::FL,
                J::FR,
                J::BL,
                J::BR,
                J::FLs,
                J::FRs,
                J::BLs,
                J::BRs,
                J::HoofFL,
                J::HoofBR,
            ] {
                let a = first.joint(j).unwrap();
                let b = second.joint(j).unwrap();
                assert_ne!(a, b);
                let initial = joint_meshes(&world, &first, &meshes, a);
                let actual = joint_meshes(&world, &second, &meshes, b);
                let expected = joint_meshes(
                    &reference,
                    &independent,
                    &original,
                    independent.joint(j).unwrap(),
                );
                assert!(!actual.is_empty());
                assert_eq!(actual.len(), expected.len());
                for (part, fresh) in actual.iter().zip(&expected) {
                    assert_eq!(part.transform, fresh.transform);
                    assert_eq!(
                        part.mesh.get_index_buffer_bytes(),
                        fresh.mesh.get_index_buffer_bytes()
                    );
                    assert!(
                        part.mesh.create_packed_vertex_buffer_data()
                            == fresh.mesh.create_packed_vertex_buffer_data(),
                        "{species:?} {j:?} shade {shade}"
                    );
                }
                let reused = std::ptr::eq(initial[0].mesh, actual[0].mesh);
                let same = match j {
                    J::Body => false,
                    J::HoofFL | J::HoofBR => true,
                    J::Neck | J::Snout => {
                        shade == 2 && (species != CreatureModel::Quagga || pattern == 0)
                    }
                    J::Tail => shade == 2,
                    _ => species == CreatureModel::BlackUnicorn || shade == 2,
                };
                assert_eq!(reused, same, "{species:?} {j:?} shade {shade}");
            }
        }
    }
}

#[test]
fn barrel_reuse_tracks_build_and_painted_coat_independently_of_mane_and_rider() {
    use super::test_support::joint_meshes;
    use CreatureModel::{BlackUnicorn, Centaur, Quagga};

    let mane_or_coat = Variant {
        shade: 4,
        ..default()
    };
    let rider = Variant {
        skin: 4,
        ..default()
    };
    let stripes = Variant {
        pattern: 2,
        ..default()
    };
    let sturdy = Variant {
        build: 2,
        ..default()
    };
    for (species, choice, shared) in [
        (BlackUnicorn, mane_or_coat, true),
        (Centaur, rider, true),
        (Centaur, mane_or_coat, false),
        (Centaur, sturdy, false),
        (Quagga, stripes, false),
    ] {
        let look = |variant| Look::with_choice(species, 42, Some(variant));
        let (mut world, first, mut library, mut meshes) = spawn_one(&look(Variant::default()));
        let parent = world.spawn(Transform::default()).id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let second = spawn(
            &mut Commands::new(&mut queue, &world),
            &mut library,
            &mut meshes,
            parent,
            &look(choice),
        );
        queue.apply(&mut world);
        let a = first.joint(J::Body).unwrap();
        let b = second.joint(J::Body).unwrap();
        assert_ne!(a, b);
        let initial = joint_meshes(&world, &first, &meshes, a);
        let actual = joint_meshes(&world, &second, &meshes, b);
        assert_eq!(initial.len(), 1);
        assert_eq!(actual.len(), 1);
        assert_eq!(
            std::ptr::eq(initial[0].mesh, actual[0].mesh),
            shared,
            "{species:?} {choice:?}"
        );
    }
}

#[test]
fn equine_masses_and_fore_hind_links_share_compact_support_proportions() {
    for model in [
        CreatureModel::Quagga,
        CreatureModel::BlackUnicorn,
        CreatureModel::Centaur,
    ] {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    model,
                    42,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let (world, rig, _, meshes) = spawn_one(&look);
                let upper = rig.rest[J::FLs as usize];
                let lower = rig.rest[J::HoofFL as usize];
                assert!(
                    lower.length() / upper.length() < 0.84,
                    "{model:?}: cannon should be visibly shorter than the upper support"
                );
                assert!(
                    upper.distance(rig.rest[J::BLs as usize]) > 0.06,
                    "fore knee and hind hock need distinct landmarks"
                );
                let height = rig.rest[J::Body as usize].y;
                assert!(
                    (0.72..0.92).contains(&height),
                    "compact support height: {height}"
                );
                let body = vertices(&world, &rig, &meshes, rig.joint(J::Body).unwrap());
                let low = body.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
                let high = body.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
                assert!(
                    (high - low) / height > 0.65,
                    "ribcage/haunch mass must balance the supporting lengths"
                );
                for (root, knee, hoof) in [
                    (J::FL, J::FLs, J::HoofFL),
                    (J::FR, J::FRs, J::HoofFR),
                    (J::BL, J::BLs, J::HoofBL),
                    (J::BR, J::BRs, J::HoofBR),
                ] {
                    let ankle = rig.rest[J::Body as usize]
                        + rig.rest[root as usize]
                        + rig.rest[knee as usize]
                        + rig.rest[hoof as usize];
                    let foot = vertices(&world, &rig, &meshes, rig.joint(hoof).unwrap());
                    let floor = foot
                        .iter()
                        .map(|p| p.y + ankle.y)
                        .fold(f32::INFINITY, f32::min);
                    assert!(
                        floor.abs() < 0.008,
                        "{model:?} {hoof:?} rests on its actual sole: {floor}"
                    );
                    let sole: Vec<_> = foot.iter().filter(|p| p.y + ankle.y < 0.004).collect();
                    let width = sole.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max)
                        - sole.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
                    assert!(width > 0.16, "broad weight-bearing hoof sole: {width}");
                }
            }
        }
    }
}

#[test]
fn equine_muzzle_has_a_substantial_bridge_and_jaw_instead_of_a_button_tip() {
    for model in [CreatureModel::Quagga, CreatureModel::BlackUnicorn] {
        let (world, rig, _, meshes) = spawn_one(&Look::of(model, 42));
        let head = vertices(&world, &rig, &meshes, rig.joint(J::Snout).unwrap());
        let muzzle: Vec<_> = head
            .iter()
            .filter(|p| p.z > 0.33 && p.y < 0.0 && p.y > -0.18)
            .collect();
        let width = muzzle.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max)
            - muzzle.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        assert!(
            width > 0.18,
            "{model:?}: substantial anatomical muzzle width {width}"
        );
    }
}

#[test]
fn equine_fallen_barrel_clears_the_floor_at_each_build() {
    use crate::creatures::rogue_tests::animate_look;
    for model in [
        CreatureModel::Quagga,
        CreatureModel::BlackUnicorn,
        CreatureModel::Centaur,
    ] {
        for build in 0..3 {
            let look = Look::with_choice(model, 42, Some(Variant { build, ..default() }));
            let (mut app, root) = animate_look(look, 1, |_| Vec3::ZERO);
            app.world_mut().get_mut::<Anim>(root).unwrap().dead = Some(1.0);
            for _ in 0..100 {
                app.update();
            }
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let lift = world
                .get::<Transform>(rig.joint(J::Lift).unwrap())
                .unwrap()
                .compute_affine();
            let body = world
                .get::<Transform>(rig.joint(J::Body).unwrap())
                .unwrap()
                .compute_affine();
            let at = lift * body;
            let points = vertices(
                world,
                rig,
                world.resource::<Assets<Mesh>>(),
                rig.joint(J::Body).unwrap(),
            );
            let floor = points
                .iter()
                .map(|p| at.transform_point3(*p).y)
                .fold(f32::INFINITY, f32::min);
            assert!(
                floor > -0.015,
                "{model:?} build {build}: fallen barrel cuts through the floor at {floor}"
            );
        }
    }
}

#[test]
fn centaur_rider_arm_volume_tracks_build_without_changing_reach() {
    for woman in [false, true] {
        let mut widths = Vec::new();
        let mut reaches = Vec::new();
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Centaur,
                17,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let (world, rig, _, meshes) = spawn_one(&look);
            let muscle: Vec<_> = vertices(&world, &rig, &meshes, rig.joint(J::ArmL).unwrap())
                .into_iter()
                .filter(|p| (-0.20..=-0.08).contains(&p.y))
                .collect();
            assert!(
                !muscle.is_empty(),
                "inspect actual upper-arm muscle surfaces"
            );
            let low = muscle.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
            let high = muscle.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
            widths.push(high - low);
            let forearm = vertices(&world, &rig, &meshes, rig.joint(J::ForeL).unwrap());
            let fingertips = forearm.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            let grip = rig.rest[J::HandL as usize];
            assert!(grip.y > fingertips + 0.005 && grip.y < fingertips * 0.75,
                "woman={woman}, build={build}: the grip belongs in the terminal fist, not at the elbow");
            reaches.push((rig.rest[J::ForeL as usize], grip));
        }
        assert!(
            widths[0] > 0.08,
            "positive witness: substantial organic arm mass"
        );
        assert!(widths[1] > widths[0] * 1.04 && widths[2] > widths[1] * 1.04,
            "woman={woman}: slender/average/sturdy must change local muscle volume, widths={widths:?}");
        assert!(
            reaches.windows(2).all(|pair| pair[0] == pair[1]),
            "body fullness must not move the elbow or weapon grip"
        );
    }
}

#[test]
fn centaur_rider_deltoid_caps_belong_to_the_animated_arms() {
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Centaur,
                17,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let (world, rig, _, meshes) = spawn_one(&look);
            let torso = vertices(&world, &rig, &meshes, rig.joint(J::Torso).unwrap());
            for joint in [J::ArmL, J::ArmR] {
                let root = rig.rest[joint as usize];
                assert!(!vertices(&world, &rig, &meshes, rig.joint(joint).unwrap()).is_empty());
                // The torso may support the clavicle, but a broad lateral cap
                // must rotate with its arm rather than stay behind on the chest.
                let retained_cap = torso.iter().any(|p| {
                    (root.y - 0.06..=root.y + 0.06).contains(&p.y)
                        && p.x * root.x.signum() > root.x.abs() + 0.04
                });
                assert!(!retained_cap,
                    "woman={woman}, build={build}, {joint:?}: torso retains a static deltoid beyond the shoulder root");
            }
        }
    }
}

#[test]
fn centaur_equipment_preserves_selected_bob_bun_and_braid_on_spawned_head() {
    for style in [2, 3, 4] {
        let mut equipment = Equipment::default();
        equipment.select("crested-helmet").unwrap();
        let look = Look::with_choice(
            CreatureModel::Centaur,
            77,
            Some(Variant {
                woman: true,
                build: 0,
                bust: 0,
                figure: 1,
                hair: style,
                ..default()
            }),
        )
        .equipped(equipment);
        let (world, rig, _, meshes) = spawn_one(&look);
        let points = vertices(&world, &rig, &meshes, rig.joint(J::Head).unwrap());
        // Actual spawned head mesh, after its local transforms: only the
        // selected plait has a long central tail below the neck attachment.
        let tail = points
            .iter()
            .any(|p| p.y < -0.08 && p.z < -0.10 && p.x.abs() < 0.06);
        assert_eq!(
            tail,
            style == 3,
            "Centaur hair={style}: wrong long-tail identity"
        );
    }
}

#[test]
fn black_unicorn_horn_has_visible_keratin_beyond_its_emissive_rib() {
    let look = Look::of(CreatureModel::BlackUnicorn, 17);
    let (world, rig, _, meshes) = spawn_one(&look);
    let shaft_end = Vec3::new(0.0, 0.4, 0.28) * 1.28;
    let mut samples = Vec::new();
    for surface in
        super::test_support::joint_meshes(&world, &rig, &meshes, rig.joint(J::Snout).unwrap())
    {
        let Some(VertexAttributeValues::Float32x3(points)) =
            surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x4(colors)) =
            surface.mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            continue;
        };
        samples.extend(points.iter().zip(colors).filter_map(|(point, color)| {
            let at = surface.transform.transform_point3(Vec3::from_array(*point));
            (at.distance(shaft_end) < 0.010)
                .then(|| 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2])
        }));
    }
    // The solid tip must stay visible beyond the emissive part of the rib.
    assert!(!samples.is_empty(), "missing solid horn tip");
    assert!(
        samples.iter().all(|&luma| luma > 0.12),
        "horn tip disappears into the dark mane/background: {samples:?}"
    );
}

#[test]
fn fallen_equines_rest_on_their_cheek_without_burying_the_horn() {
    use crate::creatures::rogue_tests::animate_look;
    for model in [
        CreatureModel::Equine,
        CreatureModel::Quagga,
        CreatureModel::BlackUnicorn,
    ] {
        for build in 0..3 {
            for seed in [2.0, 7.0] {
                let look = Look::with_choice(model, 42, Some(Variant { build, ..default() }));
                let (mut app, root) = animate_look(look, 1, |_| Vec3::ZERO);
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                anim.seed = seed;
                anim.dead = Some(1.0);
                app.update();
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                let meshes = world.resource::<Assets<Mesh>>();
                let frame = [J::Lift, J::Body, J::Neck, J::Snout].into_iter().fold(
                    Affine3A::IDENTITY,
                    |frame, j| {
                        frame
                            * world
                                .get::<Transform>(rig.joint(j).unwrap())
                                .unwrap()
                                .compute_affine()
                    },
                );
                let [mut cheek, mut shaft, mut rib, mut whole] = [f32::INFINITY; 4];
                let snout = rig.joint(J::Snout).unwrap();
                for surface in super::test_support::joint_meshes(world, rig, meshes, snout) {
                    let Some(VertexAttributeValues::Float32x3(points)) =
                        surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        continue;
                    };
                    let materials = world.resource::<Assets<StandardMaterial>>();
                    let handle = world
                        .get::<MeshMaterial3d<StandardMaterial>>(surface.entity)
                        .expect("rendered surface material");
                    let emissive = materials
                        .get(&handle.0)
                        .expect("surface material asset")
                        .emissive;
                    let is_emissive = emissive.red.max(emissive.green).max(emissive.blue) > 0.5;
                    for &point in points {
                        let p = surface.transform.transform_point3(point.into());
                        let y = frame.transform_point3(p).y / rig.scale;
                        whole = whole.min(y);
                        if p.y < 0.11 && p.z > 0.02 {
                            cheek = cheek.min(y);
                        }
                        // Use the actual material to distinguish the solid
                        // keratin and luminous rib above the skull.
                        if model == CreatureModel::BlackUnicorn && p.y > 0.19 && p.z > 0.15 {
                            if is_emissive {
                                rib = rib.min(y);
                            } else {
                                shaft = shaft.min(y);
                            }
                        }
                    }
                }
                assert!(
                    (-0.012..=0.045).contains(&cheek) && whole >= -0.012,
                    "{model:?} build {build} side {seed}: cheek {cheek:.3}, head {whole:.3}"
                );
                if model == CreatureModel::BlackUnicorn {
                    assert!(shaft > -0.006 && shaft.is_finite(), "shaft floor {shaft}");
                    assert!(rib > -0.006 && rib.is_finite(), "rib floor {rib}");
                }
            }
        }
    }
}

#[test]
fn equine_painted_pupils_are_broad_horizontal_and_not_vertical_slits() {
    let dark = Color::srgb(DARK.x, DARK.y, DARK.z).to_linear();
    let dark = Vec3::new(dark.red, dark.green, dark.blue);
    for species in [CreatureModel::Equine, CreatureModel::Quagga] {
        let (world, rig, library, meshes) = spawn_one(&Look::of(species, 42));
        let satin = library.materials.satin();
        let surfaces =
            super::test_support::joint_meshes(&world, &rig, &meshes, rig.joint(J::Snout).unwrap());
        let mut samples = Vec::new();
        for surface in surfaces {
            if world
                .get::<MeshMaterial3d<StandardMaterial>>(surface.entity)
                .is_none_or(|material| material.0 != satin)
            {
                continue;
            }
            let Some(VertexAttributeValues::Float32x3(points)) =
                surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                continue;
            };
            let Some(VertexAttributeValues::Float32x4(colors)) =
                surface.mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                continue;
            };
            samples.extend(points.iter().zip(colors).map(|(point, color)| {
                (
                    surface.transform.transform_point3((*point).into()),
                    Vec3::new(color[0], color[1], color[2]),
                )
            }));
        }
        for side in [-1.0f32, 1.0] {
            let n = Vec3::new(side * 0.92, 0.08, 0.38).normalize();
            let right = Vec3::Y.cross(n).normalize();
            let up = n.cross(right);
            let eye: Vec<_> = samples
                .iter()
                .filter(|(at, _)| at.x * side > 0.05)
                .collect();
            assert!(!eye.is_empty(), "{species:?}: painted eye");
            let (near, far) =
                eye.iter()
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), (at, _)| {
                        let depth = at.dot(n);
                        (lo.min(depth), hi.max(depth))
                    });
            let mut low = Vec2::splat(f32::INFINITY);
            let mut high = Vec2::splat(f32::NEG_INFINITY);
            let mut count = 0;
            for (at, pigment) in eye {
                // Use only the forward pupil, not the dark outer rim or
                // enclosed rear of the continuously painted eye.
                if at.dot(n) > near + (far - near) * 0.73 && pigment.distance(dark) < 0.001 {
                    let xy = Vec2::new(at.dot(right), at.dot(up));
                    low = low.min(xy);
                    high = high.max(xy);
                    count += 1;
                }
            }
            let size = high - low;
            assert!(
                count >= 8 && size.x > size.y * 1.3,
                "{species:?} side {side}: horizontal pupil, count {count}, width/height {size:?}"
            );
        }
    }
}

#[test]
fn equine_lower_muzzle_has_a_bounded_closed_lip_crease() {
    let look = Look::of(CreatureModel::Equine, 42);
    let (world, rig, _, meshes) = spawn_one(&look);
    let skin = Color::srgb(look.skin.x, look.skin.y, look.skin.z).to_linear();
    let threshold = Vec3::new(skin.red, skin.green, skin.blue).length() * 0.55;
    let mut sides = [0; 2];
    let mut stray = Vec::new();
    let form = super::quadruped::equine_head_form(0.018);
    for surface in
        super::test_support::joint_meshes(&world, &rig, &meshes, rig.joint(J::Snout).unwrap())
    {
        let Some(VertexAttributeValues::Float32x3(points)) =
            surface.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x4(colors)) =
            surface.mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            continue;
        };
        for (point, color) in points.iter().zip(colors) {
            let at = surface.transform.transform_point3((*point).into()) / 1.28;
            let dark = Vec3::new(color[0], color[1], color[2]).length() < threshold;
            if !dark || at.x.abs() < 0.028 || at.z < 0.24 || at.z > 0.39 {
                continue;
            }
            let expected_y = -0.087 - 0.014 * ((at.z - 0.21) / 0.16).clamp(0.0, 1.0);
            let distance = (at.y - expected_y).abs();
            if distance <= 0.012 {
                sides[usize::from(at.x > 0.0)] += 1;
            } else if (0.022..0.036).contains(&distance) {
                // The existing nostril is independently seated on the
                // same sculpt. Don't mistake its pigment for a stray
                // mouth line, but require other nearby skin to stay clear.
                let cavity = form.nostrils.coverage(at);
                let base = if at.z > 0.275 && at.y < -0.025 {
                    look.skin * 0.88
                } else {
                    look.skin
                };
                let expected = base.lerp(DARK, cavity);
                let expected = Color::srgb(expected.x, expected.y, expected.z).to_linear();
                let expected = Vec3::new(expected.red, expected.green, expected.blue);
                if expected.length() >= threshold {
                    stray.push((at, cavity, expected.length()));
                }
            }
        }
    }
    assert!(
        sides.iter().all(|&n| n >= 10),
        "visible lip crease on both sides: {sides:?}"
    );
    assert!(
        stray.is_empty(),
        "crease must not stain nearby cheek or jaw: {stray:?}, sides: {sides:?}"
    );
}
