//! The Rogue scenario's whole bestiary: every monster it names is drawn with a
//! recipe of its own, with the rig landmarks its body plan needs.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use tor_client_common::Palette;
use tor_protocol::{PaletteBody, PaletteUpdate};

/// The monsters the Rogue scenario names in its dungeon asset list; the
/// player's own body is named elsewhere in the manifest.
fn rogue_creature_assets() -> BTreeSet<String> {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios/rogue-exploration/scenario.toml");
    let text = std::fs::read_to_string(&manifest).expect("rogue scenario manifest");
    let dungeon = text
        .split("dungeon = [")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .expect("dungeon asset list");
    dungeon
        .split('"')
        .filter(|token| token.starts_with("creature."))
        .map(str::to_owned)
        .collect()
}

/// Each Rogue asset with the model the client resolves for it.
fn rogue_models() -> Vec<(String, CreatureModel)> {
    let assets = rogue_creature_assets();
    let mut palette = Palette::default();
    palette.apply(&PaletteUpdate {
        revision: 1,
        body: PaletteBody::Full {
            assets: assets.clone(),
        },
    });
    assets
        .into_iter()
        .map(|asset| {
            let model = tor_client_3d_model::creature_model(&palette, Some(&asset));
            (asset, model)
        })
        .collect()
}

#[test]
fn every_rogue_model_has_generated_body_meshes_for_camera_visibility() {
    let models = rogue_models();
    assert_eq!(models.len(), 26);
    for (asset, model) in models {
        let (mut world, _, _, _) = spawn_one(&Look::of(model, 7));
        let count = world
            .query_filtered::<Entity, With<BodySurface>>()
            .iter(&world)
            .count();
        assert!(count > 0, "{asset} has no countable body surface");
        for entity in world
            .query_filtered::<Entity, With<BodySurface>>()
            .iter(&world)
        {
            assert!(
                world.get::<Mesh3d>(entity).is_some(),
                "{asset} tags a non-mesh frame"
            );
        }
    }
}

#[test]
fn every_rogue_monster_is_drawn_with_its_own_recipe() {
    let models = rogue_models();
    assert_eq!(models.len(), 26);
    let mut recipes: BTreeMap<String, String> = BTreeMap::new();
    for (asset, model) in models {
        let look = Look::of(model, 7);
        assert_ne!(look.plan, Plan::Marker, "{asset} is drawn as a marker");
        let recipe = format!("{:?}", look.style);
        assert!(
            !matches!(look.style, Style::Common),
            "{asset} is drawn as a generic person"
        );
        if let Some(other) = recipes.insert(recipe.clone(), asset.clone()) {
            panic!("{asset} and {other} share the {recipe} recipe");
        }
    }
}

/// Evaluate the emitted skin in its parent's space, including the moving pivot.
/// Use the actual joint palette and inverse bind poses rather than the garment recipe.
pub(super) fn posed_cloak_vertices(
    world: &World,
    rig: &Rig,
    meshes: &Assets<Mesh>,
    rotation: Quat,
) -> Vec<Vec3> {
    use bevy::mesh::{
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
        VertexAttributeValues,
    };
    let cape = rig.high_back.as_ref().expect("skinned cloak");
    let skin = world.get::<SkinnedMesh>(cape.pivot).unwrap();
    let bind = world
        .resource::<Assets<SkinnedMeshInverseBindposes>>()
        .get(&skin.inverse_bindposes)
        .unwrap();
    assert_eq!(bind.len(), skin.joints.len());
    let mut pivot = *world.get::<Transform>(cape.pivot).unwrap();
    pivot.rotation = rotation;
    let pivot = pivot.to_matrix();
    let mut palette = Vec::with_capacity(skin.joints.len());
    cape.pose(rotation, |joint, turn| {
        let index = palette.len();
        assert_eq!(skin.joints[index], joint);
        assert_eq!(world.get::<ChildOf>(joint).unwrap().parent(), cape.pivot);
        let mut local = *world.get::<Transform>(joint).unwrap();
        local.rotation = turn;
        palette.push(pivot * local.to_matrix() * bind[index]);
    });
    assert_eq!(palette.len(), skin.joints.len());
    let mesh = meshes
        .get(&world.get::<Mesh3d>(cape.pivot).unwrap().0)
        .unwrap();
    let points = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let Some(VertexAttributeValues::Uint16x4(indices)) =
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        panic!("cloak skin joint indices")
    };
    let Some(VertexAttributeValues::Float32x4(weights)) =
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
    else {
        panic!("cloak skin weights")
    };
    assert_eq!(points.len(), indices.len());
    assert_eq!(points.len(), weights.len());
    points
        .iter()
        .zip(indices)
        .zip(weights)
        .map(|((&point, joints), weights)| {
            assert!((weights.iter().sum::<f32>() - 1.0).abs() < 1e-5);
            let point = Vec3::from_array(point);
            joints
                .iter()
                .zip(weights)
                .map(|(&joint, &weight)| {
                    palette[usize::from(joint)].transform_point3(point) * weight
                })
                .sum()
        })
        .collect()
}

/// Spawn one creature into a fresh world, returning the world and its rig.
pub(super) fn spawn_one(look: &Look) -> (World, Rig, PropLibrary, Assets<Mesh>) {
    spawn_mounted(look, geometry::CloakMount::HighBack)
}

pub(super) fn spawn_wrapped(look: &Look) -> (World, Rig, PropLibrary, Assets<Mesh>) {
    spawn_mounted(look, geometry::CloakMount::Wrapped)
}

fn spawn_mounted(
    look: &Look,
    mount: geometry::CloakMount,
) -> (World, Rig, PropLibrary, Assets<Mesh>) {
    let mut materials = Assets::<StandardMaterial>::default();
    let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
    let mut meshes = Assets::<Mesh>::default();
    let mut world = World::new();
    world.init_resource::<bevy::transform::StaticTransformOptimizations>();
    let parent = world.spawn(Transform::default()).id();
    let mut queue = bevy::ecs::world::CommandQueue::default();
    let rig = geometry::spawn_with_mount(
        &mut Commands::new(&mut queue, &world),
        &mut library,
        &mut meshes,
        parent,
        look,
        mount,
    );
    queue.apply(&mut world);
    (world, rig, library, meshes)
}

#[test]
fn nameplates_follow_the_resting_head_when_turning() {
    for model in [CreatureModel::Centaur, CreatureModel::Zombie] {
        let look = Look::of(model, 17);
        let (_, rig, _, _) = spawn_one(&look);
        let offset = rig.nameplate_offset(0.);
        assert!(offset.z > 0.1 * look.scale, "{model:?} {offset:?}");
        assert_eq!(offset.xy(), Vec2::ZERO);
        for (yaw, direction) in [
            (std::f32::consts::FRAC_PI_2, Vec3::X),
            (std::f32::consts::PI, Vec3::NEG_Z),
        ] {
            assert!(rig.nameplate_offset(yaw).distance(direction * offset.z) < 1e-5);
        }
    }
}

#[test]
fn yeti_forearm_coat_keeps_volume_toward_the_resolved_wrist() {
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Yeti,
                17,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let body = anatomy::HumanoidBody::resolve(&look);
            let reach = body.hand.length();
            for joint in [J::ForeL, J::ForeR] {
                let scale = anatomy::storybook_part(Plan::Biped, joint);
                let points: Vec<_> = joint_surface_samples(&look, joint)
                    .into_iter()
                    .map(|(point, _)| point / scale)
                    .collect();
                let width = |near: f32, far: f32| {
                    let section: Vec<_> = points
                        .iter()
                        .filter(|p| p.y <= -reach * near && p.y >= -reach * far)
                        .collect();
                    assert!(
                        !section.is_empty(),
                        "actual forearm section must be present"
                    );
                    section
                        .iter()
                        .map(|p| p.x)
                        .fold(f32::NEG_INFINITY, f32::max)
                        - section.iter().map(|p| p.x).fold(f32::INFINITY, f32::min)
                };
                assert!(
                    width(0.15, 0.45) > 0.13 * body.build,
                    "positive witness: upper forearm carries a substantial fur coat"
                );
                let distal = width(0.65, 0.90);
                assert!(distal > 0.13 * body.build,
                    "fur volume must reach toward the wrist instead of ending in a short elbow cuff: {woman}/{build}/{joint:?} width={distal}");
            }
        }
    }
}

#[test]
fn yeti_surface_coat_keeps_a_bounded_mesh_and_reuses_warm_geometry() {
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Yeti,
                17,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let (mut world, _, mut library, mut meshes) = spawn_one(&look);
            let vertices: usize = meshes.iter().map(|(_, mesh)| mesh.count_vertices()).sum();
            assert!(
                vertices > 1_000 && vertices <= 35_000,
                "bounded complete Yeti geometry: woman={woman} build={build} vertices={vertices}"
            );
            let triangles: usize = meshes
                .iter()
                .map(|(_, mesh)| {
                    mesh.indices()
                        .map_or(mesh.count_vertices() / 3, |indices| indices.len() / 3)
                })
                .sum();
            assert!(
                triangles <= 42_000,
                "complete Yeti triangle budget: woman={woman} build={build} triangles={triangles}"
            );
            let count = meshes.len();
            let parent = world.spawn(Transform::default()).id();
            let mut queue = bevy::ecs::world::CommandQueue::default();
            let rig = spawn(
                &mut Commands::new(&mut queue, &world),
                &mut library,
                &mut meshes,
                parent,
                &look,
            );
            queue.apply(&mut world);
            assert!(rig.joint(J::Torso).is_some() && rig.joint(J::FootR).is_some());
            assert_eq!(meshes.len(), count, "warm furred bodies reuse every mesh");
            assert_eq!(
                meshes
                    .iter()
                    .map(|(_, mesh)| mesh.count_vertices())
                    .sum::<usize>(),
                vertices
            );
            println!("Yeti woman={woman} build={build}: {vertices} vertices, {triangles} triangles, {count} meshes; warm allocations=0");
        }
    }
}

#[test]
fn rogue_rigs_carry_their_landmarks_and_finite_meshes() {
    for (asset, model) in rogue_models() {
        let look = Look::of(model, 11);
        let (_, rig, _, meshes) = spawn_one(&look);
        let has = |j: J| rig.joint(j).is_some();
        match look.style {
            Style::Bat | Style::Kestrel => {
                for j in [
                    J::Body,
                    J::Head,
                    J::WingL,
                    J::WingR,
                    J::WingTipL,
                    J::WingTipR,
                ] {
                    assert!(has(j), "{asset} lacks {j:?}");
                }
                assert!(
                    !has(J::FootL) && !has(J::FootR),
                    "{asset} must have no planted feet to stand on"
                );
            }
            Style::Griffin | Style::Dragon => {
                for j in [
                    J::WingL,
                    J::WingR,
                    J::WingTipL,
                    J::WingTipR,
                    J::Tail,
                    J::HoofFL,
                ] {
                    assert!(has(j), "{asset} lacks {j:?}");
                }
            }
            Style::Flytrap => {
                for j in [J::Body, J::Neck, J::Torso, J::Head, J::Jaw] {
                    assert!(has(j), "{asset} lacks {j:?}");
                }
            }
            _ => {}
        }
        if matches!(
            look.style,
            Style::Dragon | Style::Jabberwock | Style::Xeroc | Style::Aquator
        ) {
            assert!(has(J::Jaw), "{asset} needs a jaw to open");
        }
        let segments = match look.style {
            Style::Medusa => 11,
            Style::Aquator => 8,
            Style::Rattlesnake | Style::Snake => geometry::SNAKE,
            Style::Ice => 6,
            _ => 0,
        };
        if segments > 0 {
            assert_eq!(rig.segments.len(), segments, "{asset} segments");
        }
        let mut vertices = 0;
        for (_, mesh) in meshes.iter() {
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                continue;
            };
            vertices += positions.len();
            assert!(
                positions.iter().flatten().all(|v| v.is_finite()),
                "{asset} has a non-finite vertex"
            );
        }
        assert!(vertices > 500, "{asset} has almost no geometry: {vertices}");
    }
}

#[test]
fn rogue_beasts_stand_with_their_soles_on_the_floor() {
    for model in [
        CreatureModel::Griffin,
        CreatureModel::Dragon,
        CreatureModel::Jabberwock,
        CreatureModel::Aquator,
        CreatureModel::Xeroc,
    ] {
        let (_, rig, _, _) = spawn_one(&Look::of(model, 3));
        for (thigh, shin, foot) in [
            (J::FL, J::FLs, J::HoofFL),
            (J::FR, J::FRs, J::HoofFR),
            (J::BL, J::BLs, J::HoofBL),
            (J::BR, J::BRs, J::HoofBR),
        ] {
            // Reared beasts keep their grasping hands free. Their hind soles
            // retain this floor guarantee; every ordinary quadruped keeps all four.
            if !rig.supports(foot) {
                continue;
            }
            let ankle = rig.rest[J::Body as usize]
                + rig.rest[thigh as usize]
                + rig.rest[shin as usize]
                + rig.rest[foot as usize];
            assert!(
                (rig.ankle_floor - 0.008 - ankle.y).abs() < 1e-4,
                "{model:?} {foot:?} ankle {} against floor {}",
                ankle.y,
                rig.ankle_floor
            );
        }
        assert!(
            rig.legs > 0.2 && rig.legs < 1.5,
            "{model:?} legs {}",
            rig.legs
        );
        assert!(rig.girth > 0.1, "{model:?} girth {}", rig.girth);
    }
}

#[test]
fn jabberwock_has_a_reared_chest_grasping_arms_and_crouched_hindlegs() {
    let mut failures = Vec::new();
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Jabberwock,
                42,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let (_, rig, _, _) = spawn_one(&look);
            for (shoulder, elbow, hand, hip, knee, foot) in [
                (J::FL, J::FLs, J::HoofFL, J::BL, J::BLs, J::HoofBL),
                (J::FR, J::FRs, J::HoofFR, J::BR, J::BRs, J::HoofBR),
            ] {
                let root = rig.rest[J::Body as usize];
                let shoulder_at = root + rig.rest[shoulder as usize];
                let hip_at = root + rig.rest[hip as usize];
                let upper_arm = rig.rest[elbow as usize];
                let forearm = rig.rest[hand as usize];
                let upper_leg = rig.rest[knee as usize];
                let lower_leg = rig.rest[foot as usize];
                let wrist_at = shoulder_at + upper_arm + forearm;
                let ankle_at = hip_at + upper_leg + lower_leg;
                // These silhouette relationships distinguish the approved
                // reared, grasping animal from four straight ground posts.
                let rise = shoulder_at.y - hip_at.y;
                let knee_bend = upper_leg.normalize().angle_between(lower_leg.normalize());
                let elbow_bend = upper_arm.normalize().angle_between(forearm.normalize());
                let clearance = wrist_at.y - ankle_at.y;
                if rise < 0.30
                    || knee_bend < 0.45
                    || elbow_bend < 0.35
                    || clearance < 0.18
                    || forearm.length() < upper_arm.length() * 0.9
                {
                    failures.push(format!("woman={woman} build={build} {shoulder:?}: shoulder/pelvis rise={rise:.4}, knee bend={knee_bend:.4}, elbow bend={elbow_bend:.4}, wrist/ankle clearance={clearance:.4}, upper/forearm lengths={:.4}/{:.4}", upper_arm.length(), forearm.length()));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn jabberwock_emits_broad_hanging_claws_instead_of_forefeet() {
    let mut failures = Vec::new();
    for build in 0..3 {
        let look = Look::with_choice(
            CreatureModel::Jabberwock,
            42,
            Some(Variant { build, ..default() }),
        );
        let (world, rig, _, meshes) = spawn_one(&look);
        for (arm, forearm, hand, foot) in [
            (J::FL, J::FLs, J::HoofFL, J::HoofBL),
            (J::FR, J::FRs, J::HoofFR, J::HoofBR),
        ] {
            // Native child transforms and Storybook mesh scale are included;
            // these are emitted hand/foot silhouettes, not recipe radii.
            let hand_points = points_under(&world, &meshes, rig.joint(hand).unwrap());
            let foot_points = points_under(&world, &meshes, rig.joint(foot).unwrap());
            assert!(!hand_points.is_empty() && !foot_points.is_empty());
            let bounds = |points: &[Vec3]| {
                points.iter().fold(
                    (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                    |(low, high), p| (low.min(*p), high.max(*p)),
                )
            };
            let (low, high) = bounds(&hand_points);
            let (foot_low, foot_high) = bounds(&foot_points);
            let width = high.x - low.x;
            let foot_width = foot_high.x - foot_low.x;
            let wrist = rig.rest[J::Body as usize]
                + rig.rest[arm as usize]
                + rig.rest[forearm as usize]
                + rig.rest[hand as usize];
            let tip_floor = wrist.y + low.y;
            let hanging_span = -low.y;
            // Broad palms and long down-curved digits are recognizable even
            // without pigments. The lowest tip remains free of the floor.
            if width < foot_width * 1.15 || hanging_span < 0.14 || tip_floor < 0.055 {
                failures.push(format!("build={build} {hand:?}: hand/foot width={width:.4}/{foot_width:.4}, hanging span={hanging_span:.4}, lowest tip height={tip_floor:.4}, bounds={low:?}..{high:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn jabberwock_walk_uses_hind_support_without_planting_its_grasping_hands() {
    let (app, root) = animate_along(CreatureModel::Jabberwock, 90, |f| {
        Vec3::Z * f as f32 * 0.025
    });
    let anim = app.world().get::<Anim>(root).unwrap();
    assert!(
        anim.contacts.rig.is_some(),
        "Jabberwock needs grounded hind support"
    );
    let contacts = anim
        .contacts
        .feet
        .iter()
        .filter(|foot| foot.is_some())
        .count();
    assert_eq!(
        contacts, 2,
        "only the two hind feet plant; grasping hands must stay free, contacts={contacts}"
    );
}

#[test]
fn beast_support_roles_work_independently_of_the_species_recipe() {
    let (mut app, root) = animate_along(CreatureModel::Dragon, 0, |_| Vec3::ZERO);
    // An unrelated rig with crossed free/supporting limbs proves that this is
    // authored role ownership, not a special case naming the Jabberwock.
    app.world_mut().get_mut::<Rig>(root).unwrap().limb_roles = [
        LimbRole::Grasp,
        LimbRole::Support,
        LimbRole::Support,
        LimbRole::Grasp,
    ];
    for frame in 0..90 {
        app.world_mut()
            .get_mut::<Transform>(root)
            .unwrap()
            .translation = Vec3::Z * frame as f32 * 0.025;
        app.update();
    }
    let contacts = &app.world().get::<Anim>(root).unwrap().contacts;
    assert!(contacts.rig.is_some());
    assert_eq!(
        contacts.feet.map(|foot| foot.is_some()),
        [false, true, true, false]
    );
}

#[test]
fn jabberwock_attacks_reach_with_both_grasping_forelimbs() {
    let (mut app, root) = animate_along(CreatureModel::Jabberwock, 20, |_| Vec3::ZERO);
    let arms =
        [J::FL, J::FR].map(|joint| app.world().get::<Rig>(root).unwrap().joint(joint).unwrap());
    let idle = arms.map(|e| app.world().get::<Transform>(e).unwrap().rotation);
    app.world_mut()
        .get_mut::<Anim>(root)
        .unwrap()
        .act(Move::Strike);
    let mut reach = [0.0f32; 2];
    for _ in 0..30 {
        app.update();
        for (i, arm) in arms.into_iter().enumerate() {
            reach[i] = reach[i]
                .max(idle[i].angle_between(app.world().get::<Transform>(arm).unwrap().rotation));
        }
    }
    assert!(
        reach.iter().all(|angle| *angle > 0.45),
        "both arms must rake, not remain planted during a neck-only bite: {reach:?}"
    );
}

#[test]
fn the_phantom_is_drawn_through_the_translucent_material() {
    for (model, ghostly) in [
        (CreatureModel::Phantom, true),
        (CreatureModel::Wraith, false),
    ] {
        let (mut world, _, library, _) = spawn_one(&Look::of(model, 5));
        let ghost = library.materials.ghost();
        let mut query = world.query::<&MeshMaterial3d<StandardMaterial>>();
        let translucent = query.iter(&world).filter(|m| m.0 == ghost).count();
        let total = query.iter(&world).count();
        if ghostly {
            assert!(
                translucent * 2 > total,
                "{translucent} of {total} parts translucent"
            );
        } else {
            assert_eq!(translucent, 0, "the wraith stays solid");
        }
    }
}

/// Run the shared animation system over a rig moved along `path` each frame.
fn animate_along(
    model: CreatureModel,
    frames: usize,
    path: impl Fn(usize) -> Vec3,
) -> (App, Entity) {
    animate_look(Look::of(model, 9), frames, path)
}

/// As `animate_along`, for an exact individual.
pub(super) fn animate_look(
    look: Look,
    frames: usize,
    path: impl Fn(usize) -> Vec3,
) -> (App, Entity) {
    use bevy::time::TimeUpdateStrategy;
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(16),
        ))
        .init_resource::<Assets<Mesh>>()
        .add_systems(Update, animate);
    let mut materials = Assets::<StandardMaterial>::default();
    let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
    let root = app
        .world_mut()
        .spawn((Anim::new(9, path(0)), Transform::from_translation(path(0))))
        .id();
    let mut queue = bevy::ecs::world::CommandQueue::default();
    let (rig, meshes) = {
        let world = app.world_mut();
        let mut meshes = Assets::<Mesh>::default();
        let rig = spawn(
            &mut Commands::new(&mut queue, world),
            &mut library,
            &mut meshes,
            root,
            &look,
        );
        queue.apply(world);
        (rig, meshes)
    };
    app.insert_resource(meshes).insert_resource(materials);
    app.world_mut().entity_mut(root).insert(rig);
    for frame in 0..frames {
        app.world_mut()
            .get_mut::<Transform>(root)
            .unwrap()
            .translation = path(frame);
        app.update();
    }
    (app, root)
}

/// Attach the real renderer's held-item roots to a native test rig. This
/// deliberately does not install a Game resource or fake its item map.
pub(super) fn attach_test_props(
    app: &mut App,
    root: Entity,
    library: &mut PropLibrary,
    occupied: [bool; 2],
) -> Vec<Entity> {
    attach_test_items(app, root, library, occupied.map(|held| held.then_some(crate::ItemModel::Dagger)))
}

pub(super) fn attach_test_items(
    app: &mut App,
    root: Entity,
    library: &mut PropLibrary,
    items: [Option<crate::ItemModel>; 2],
) -> Vec<Entity> {
    app.world_mut()
        .resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            let hands = GripSide::ALL
                .map(|side| world.get::<Rig>(root).unwrap().joint(side.joint()).unwrap());
            let mut queue = bevy::ecs::world::CommandQueue::default();
            let mut commands = Commands::new(&mut queue, world);
            let props = GripSide::ALL
                .into_iter()
                .filter_map(|side| {
                    let item = items[side.index()]?;
                    Some(crate::scene::spawn_held_item(
                        &mut commands,
                        library,
                        &mut meshes,
                        hands[side.index()],
                        side,
                        item,
                        tor_client_3d_model::ItemSurface::Neutral,
                    ))
                })
                .collect();
            queue.apply(world);
            props
        })
}

/// Read-the-Rhythm is a visual observation, not a weapon swing. Ordinary
/// gestures likewise must not bring an occupied grip through the face.
#[test]
fn focus_and_gesture_respect_actual_attached_grips() {
    use crate::ItemModel::{LongSword, Staff, Wand};

    for model in [
        CreatureModel::RedMage,
        CreatureModel::DarkElf,
        CreatureModel::Human,
        CreatureModel::Vampire,
    ] {
        for woman in [false, true] {
            for (items, shield) in [
                ([Some(Staff), None], false),
                ([None, Some(Wand)], false),
                ([Some(Wand), Some(LongSword)], false),
                ([None, None], false),
                ([None, None], true),
                ([Some(Staff), None], true),
            ] {
                let occupied = items.map(|item| item.is_some());
                let blocked = [occupied[0], occupied[1] || shield];
                let mut look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = woman;
                    v.build = 1;
                })
                .with_grip_occupancy(occupied);
                if shield {
                    look = look.equipped(Equipment {
                        shield: Some(tor_protocol::livery::Livery::ROYAL),
                        ..default()
                    });
                }
                let (mut app, root) = animate_look(look, 3, |_| Vec3::ZERO);
                let mut materials = Assets::<StandardMaterial>::default();
                let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
                attach_test_items(&mut app, root, &mut library, items);
                app.world_mut().get_mut::<Anim>(root).unwrap().quiet = true;
                app.update();
                let rotations = |world: &World| {
                    let rig = world.get::<Rig>(root).unwrap();
                    let rotation = |j| {
                        world
                            .get::<Transform>(rig.joint(j).unwrap())
                            .unwrap()
                            .rotation
                    };
                    (
                        GripSide::ALL.map(|side| side.arm_chain().map(rotation)),
                        rotation(J::Head),
                        rotation(J::Torso),
                    )
                };
                let frame = |world: &World, joint| {
                    let rig = world.get::<Rig>(root).unwrap();
                    let mut at = rig.joint(joint).unwrap();
                    let mut frame = Affine3A::IDENTITY;
                    while at != root {
                        frame = world.get::<Transform>(at).unwrap().compute_affine() * frame;
                        at = world.get::<ChildOf>(at).unwrap().parent();
                    }
                    frame
                };
                let resting = rotations(app.world());
                for cue in [Move::Focus, Move::Gesture] {
                    for phase in [0.12, 0.5, 0.92, 0.995] {
                        app.world_mut().get_mut::<Anim>(root).unwrap().action =
                            Some((cue, phase - 0.016 / cue.duration()));
                        app.update();
                        let world = app.world();
                        let actual = rotations(world);
                        assert_eq!(world.get::<Anim>(root).unwrap().held_props, occupied);
                        for side in GripSide::ALL {
                            let i = side.index();
                            if blocked[i] {
                                for (a, b) in actual.0[i].into_iter().zip(resting.0[i]) {
                                    assert!(a.angle_between(b) < 0.08,
                                        "{model:?} {woman} {blocked:?} {cue:?} {phase}: occupied {side:?} grip left its carry");
                                }
                            } else if phase == 0.5 && i == usize::from(blocked[0]) {
                                assert!(
                                    actual.0[i][0].angle_between(resting.0[i][0]) > 0.45,
                                    "{model:?} {cue:?} {blocked:?}: missing free-lead gesture"
                                );
                                if cue == Move::Focus {
                                    let wrist = frame(world, J::Head).inverse()
                                        * frame(world, side.joint());
                                    assert!(wrist.translation.y < 0.055,
                                        "{model:?} {woman} {side:?}: observation hand covers eye level {:?}", wrist.translation);
                                }
                            }
                        }
                        if phase == 0.5 && blocked == [true, true] {
                            assert!(
                                actual.1.angle_between(resting.1) > 0.07
                                    || actual.2.angle_between(resting.2) > 0.07,
                                "both occupied must still show a visible cue"
                            );
                        }
                        if phase == 0.995 {
                            for i in 0..2 {
                                for (a, b) in actual.0[i].into_iter().zip(resting.0[i]) {
                                    assert!(
                                        a.angle_between(b) < 0.08,
                                        "{model:?} {cue:?}: unrecovered {blocked:?}"
                                    );
                                }
                            }
                        }
                    }
                    app.world_mut().get_mut::<Anim>(root).unwrap().action = None;
                    app.update();
                }
            }
        }
    }
}

#[test]
fn freezing_touch_reaches_with_one_ice_fan_and_returns_it() {
    let touch = Move::for_ability("rogue.freezing_touch", None);
    let sample = |cue: Option<(Move, f32)>| {
        let (mut app, root) = animate_look(Look::of(CreatureModel::Ice, 42), 2, |_| Vec3::ZERO);
        if let Some((motion, phase)) = cue {
            app.world_mut().get_mut::<Anim>(root).unwrap().action =
                Some((motion, phase - 0.016 / motion.duration()));
        }
        app.update();
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        let meshes = world.resource::<Assets<Mesh>>();
        let core = *world.get::<Transform>(rig.joint(J::Core).unwrap()).unwrap();
        let fans = [J::ArmR, J::ArmL].map(|joint| {
            let entity = rig.joint(joint).unwrap();
            let local = world.get::<Transform>(entity).unwrap().compute_affine();
            points_under(world, meshes, entity)
                .into_iter()
                .map(|p| local.transform_point3(p))
                .max_by(|a, b| a.z.total_cmp(&b.z))
                .expect("each ice fan has a rendered shard surface")
        });
        (core, fans)
    };
    let (rest, [right_rest, left_rest]) = sample(None);
    let (contact, [reach, guard]) = sample(Some((touch, touch.impact())));
    assert!(
        reach.z > right_rest.z + 0.35 && reach.z > guard.z + 0.35,
        "a single fan must reach past the face at contact: {reach:?}, {guard:?}"
    );
    assert!(
        reach.x < 0.05 && guard.x > 0.30,
        "the guard stays beside the face"
    );
    assert!((guard.z - left_rest.z).abs() < 0.10);
    assert!((contact.translation - rest.translation).length() < 0.14);
    assert!(contact.rotation.angle_between(rest.rotation) < 0.16);
    let (_, basic) = sample(Some((Move::Strike, Move::Strike.impact())));
    assert!(
        (basic[0].z - basic[1].z).abs() < 0.05,
        "ordinary attack remains bilateral"
    );
    let (_, recovered) = sample(Some((touch, 0.94)));
    for (fan, target) in recovered.into_iter().zip([right_rest, left_rest]) {
        assert!(
            fan.distance(target) < 0.025,
            "the fan must draw back without popping"
        );
    }
}

#[test]
fn freezing_touch_opens_the_guard_fan_before_reaching() {
    let touch = Move::for_ability("rogue.freezing_touch", None);
    let sample = |cue| {
        let (mut app, root) = animate_look(Look::of(CreatureModel::Ice, 42), 2, |_| Vec3::ZERO);
        app.world_mut().get_mut::<Anim>(root).unwrap().action = cue;
        app.update();
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        let guard = rig.joint(J::ArmL).unwrap();
        *world.get::<Transform>(guard).unwrap()
    };
    let idle = sample(None);
    let watch = |phase| sample(Some((touch, phase - 0.016 / touch.duration())));
    let ready = watch(touch.impact() * 0.56);
    assert!(
        ready.translation.x > idle.translation.x + 0.045
            && ready.rotation.angle_between(idle.rotation) > 0.26,
        "the guard should open sideways while the attacking fan winds up: {ready:?}"
    );
    let settled = watch(0.96);
    assert!(settled.translation.distance(idle.translation) < 0.01);
    assert!(settled.rotation.angle_between(idle.rotation) < 0.02);
}

#[test]
fn freezing_touch_releases_the_reaching_fan_into_each_fall() {
    let touch = Move::for_ability("rogue.freezing_touch", None);
    let sample = |app: &App, root: Entity| {
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        let meshes = world.resource::<Assets<Mesh>>();
        let core = *world.get::<Transform>(rig.joint(J::Core).unwrap()).unwrap();
        let fans = [J::ArmR, J::ArmL].map(|joint| {
            let entity = rig.joint(joint).unwrap();
            let parent = world.get::<Transform>(entity).unwrap().compute_affine();
            let points = points_under(world, meshes, entity);
            core.transform_point(
                parent.transform_point3(
                    points
                        .into_iter()
                        .max_by(|a, b| a.y.abs().total_cmp(&b.y.abs()))
                        .expect("each fan has an authored shard tip"),
                ),
            )
        });
        (core, fans)
    };
    for death in [
        DeathMotion::Collapse,
        DeathMotion::Stagger,
        DeathMotion::Dramatic,
    ] {
        for preroll in [false, true] {
            let look = Look::of(CreatureModel::Ice, 42);
            let (mut app, root) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
            let (mut plain, control) = animate_look(look, 13, |_| Vec3::ZERO);
            let anim = &mut *app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.act(touch);
            anim.action = Some((touch, touch.impact() - 0.016 / touch.duration()));
            app.update();
            let (before, tips) = sample(&app, root);
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .start_death(death, preroll);
            plain
                .world_mut()
                .get_mut::<Anim>(control)
                .unwrap()
                .start_death(death, preroll);
            app.update();
            plain.update();
            let (after, entering) = sample(&app, root);
            let jump = tips[0].distance(entering[0]);
            assert!(
                jump < 0.058 && before.translation.distance(after.translation) < 0.025,
                "{death:?} preroll={preroll}: the reaching shard snapped {jump:.3} on death"
            );
            assert!(
                tips[1].distance(entering[1]) < 0.035,
                "the guard fan must keep its brace as well"
            );
            for _ in 0..48 {
                app.update();
                plain.update();
            }
            let (released, tips) = sample(&app, root);
            let (ordinary, ordinary_tips) = sample(&plain, control);
            assert!(released.translation.distance(ordinary.translation) < 1e-5);
            assert!(released.scale.distance(ordinary.scale) < 1e-5);
            // Direct quaternion distance also works for a slerped quaternion
            // whose squared length is slightly under one from float rounding.
            let released = Vec4::from_array(released.rotation.to_array());
            let ordinary = Vec4::from_array(ordinary.rotation.to_array());
            assert!(
                released
                    .distance(ordinary)
                    .min(released.distance(-ordinary))
                    < 1e-5
            );
            for (tip, ordinary) in tips.into_iter().zip(ordinary_tips) {
                assert!(tip.distance(ordinary) < 1e-5);
            }
        }
    }
}

/// Read rigid or skinned vertices in the posed actor's local floor frame.
/// A skin follows its own inverse bind poses, not the mesh's parent frame:
/// measuring its undeformed rest vertices would misjudge clearance.
fn posed_mesh_heights(
    world: &World,
    rig_root: Entity,
    node: Entity,
    at: Affine3A,
    mesh: &Mesh,
) -> Vec<f32> {
    use bevy::mesh::{
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
        VertexAttributeValues,
    };
    let Some(VertexAttributeValues::Float32x3(vertices)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!("posed mesh positions");
    };
    let Some(skin) = world.get::<SkinnedMesh>(node) else {
        return vertices
            .iter()
            .map(|&v| at.transform_point3(v.into()).y)
            .collect();
    };
    let Some(VertexAttributeValues::Uint16x4(indices)) =
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        panic!("posed skin indices");
    };
    let Some(VertexAttributeValues::Float32x4(weights)) =
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
    else {
        panic!("posed skin weights");
    };
    let bindposes = world.resource::<Assets<SkinnedMeshInverseBindposes>>();
    let binds = bindposes.get(&skin.inverse_bindposes).unwrap();
    let frame = |mut joint: Entity| {
        let mut matrix = Mat4::IDENTITY;
        while joint != rig_root {
            matrix = world.get::<Transform>(joint).unwrap().to_matrix() * matrix;
            joint = world.get::<ChildOf>(joint).unwrap().parent();
        }
        matrix
    };
    let frames: Vec<_> = skin
        .joints
        .iter()
        .zip(binds.iter())
        .map(|(&joint, bind)| frame(joint) * *bind)
        .collect();
    vertices
        .iter()
        .zip(indices)
        .zip(weights)
        .map(|((&v, &i), &w)| {
            (0..4)
                .filter(|&k| w[k] > 0.0)
                .map(|k| frames[i[k] as usize].transform_point3(v.into()).y * w[k])
                .sum::<f32>()
        })
        .collect()
}

#[test]
fn dead_fliers_settle_on_their_body_not_a_wingtip() {
    for model in [CreatureModel::Kestrel, CreatureModel::Bat] {
        for seed in [2.0, 7.0] {
            let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
            let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
            a.seed = seed;
            a.dead = Some(0.0);
            for frame in 0..75 {
                app.update();
                if ![15, 35, 55, 74].contains(&frame) {
                    continue;
                }
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                let meshes = world.resource::<Assets<Mesh>>();
                let body = rig.joint(J::Body).unwrap();
                let mut floor = f32::INFINITY;
                let mut belly = f32::INFINITY;
                let mut stack = vec![(root, Affine3A::IDENTITY, false)];
                while let Some((node, at, on_body)) = stack.pop() {
                    if let Some(mesh) = world.get::<Mesh3d>(node).and_then(|m| meshes.get(&m.0)) {
                        for y in posed_mesh_heights(world, root, node, at, mesh) {
                            let y = y / rig.scale;
                            floor = floor.min(y);
                            if on_body {
                                belly = belly.min(y);
                            }
                        }
                    }
                    if let Some(children) = world.get::<Children>(node) {
                        for child in children.iter() {
                            let local = world.get::<Transform>(child).unwrap().compute_affine();
                            stack.push((child, at * local, node == body));
                        }
                    }
                }
                assert!(belly.is_finite(), "{model:?} missing torso mesh");
                if frame == 74 {
                    assert!(
                        (-0.03..=0.06).contains(&belly),
                        "{model:?} seed {seed} never settled onto its body: lowest torso={belly:.3}, lowest part={floor:.3}"
                    );
                }
                assert!(
                    floor >= -0.035,
                    "{model:?} seed {seed} frame {frame} buries a body part: lowest part={floor:.3}"
                );
            }
        }
    }
}

#[test]
fn dead_fliers_relax_both_wingtips_toward_the_floor() {
    for model in [CreatureModel::Kestrel, CreatureModel::Bat] {
        for seed in [2.0, 7.0] {
            for motion in [
                DeathMotion::Collapse,
                DeathMotion::Stagger,
                DeathMotion::Dramatic,
            ] {
                let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                anim.seed = seed;
                anim.death_motion = motion;
                anim.dead = Some(1.0);
                app.update();
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                let meshes = world.resource::<Assets<Mesh>>();
                for tip in [J::WingTipL, J::WingTipR] {
                    let joint = rig.joint(tip).unwrap();
                    let mut parent = joint;
                    let mut frame = Affine3A::IDENTITY;
                    while parent != root {
                        frame = world.get::<Transform>(parent).unwrap().compute_affine() * frame;
                        parent = world.get::<ChildOf>(parent).unwrap().parent();
                    }
                    let mut stack = vec![(joint, frame)];
                    let mut highest = f32::NEG_INFINITY;
                    let mut lowest = f32::INFINITY;
                    while let Some((node, at)) = stack.pop() {
                        if let Some(mesh) = world.get::<Mesh3d>(node).and_then(|m| meshes.get(&m.0))
                        {
                            for y in posed_mesh_heights(world, root, node, at, mesh) {
                                highest = highest.max(y / rig.scale);
                                lowest = lowest.min(y / rig.scale);
                            }
                        }
                        if let Some(children) = world.get::<Children>(node) {
                            for child in children.iter() {
                                let local = world.get::<Transform>(child).unwrap().compute_affine();
                                stack.push((child, at * local));
                            }
                        }
                    }
                    assert!(
                        lowest.is_finite() && lowest >= -0.035 && highest <= 0.24,
                        "{model:?} {motion:?} seed {seed} {tip:?}: resting wingtip [{lowest:.3}, {highest:.3}]"
                    );
                }
            }
        }
    }
}

#[test]
fn flying_bodies_carry_the_last_wing_stroke_into_the_fall() {
    for (model, rate) in [(CreatureModel::Bat, 3.4), (CreatureModel::Kestrel, 2.6)] {
        for motion in [
            DeathMotion::Collapse,
            DeathMotion::Stagger,
            DeathMotion::Dramatic,
        ] {
            let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
            let rig = app.world().get::<Rig>(root).unwrap();
            let joints = [J::WingL, J::WingR, J::WingTipL, J::WingTipR]
                .map(|joint| rig.joint(joint).unwrap());
            let rotations = |app: &App| {
                joints.map(|joint| app.world().get::<Transform>(joint).unwrap().rotation)
            };
            {
                let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
                a.seed = 0.0;
                a.time = FRAC_PI_2 / (TAU * rate) - 0.016;
            }
            app.update();
            let mut previous = rotations(&app);
            assert!(previous[0].angle_between(Quat::IDENTITY) > 0.48);
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .preview_death(motion);
            for step in 0..16 {
                app.update();
                let now = rotations(&app);
                for (before, after) in previous.into_iter().zip(now) {
                    assert!(
                        before.angle_between(after) < 0.19,
                        "{model:?} {motion:?} step {step}: wing rotation snapped by {:.3} rad",
                        before.angle_between(after)
                    );
                }
                previous = now;
            }
        }
    }
}

#[test]
fn slow_walk_turns_the_wearer_and_swings_the_cloak_at_each_frame_rate() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    for hz in [30, 60, 120] {
        let (mut app, root) = animate_along(CreatureModel::Human, 2, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / hz as f64,
        )));
        let cloak = app
            .world()
            .get::<Rig>(root)
            .unwrap()
            .drapes
            .iter()
            .find(|(_, kind)| *kind == Drape::Cloak)
            .unwrap()
            .0;
        let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
        anim.yaw = 0.0;
        anim.target_yaw = None;
        let mut swing = 0.0_f32;
        for frame in 1..=hz / 2 {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation = Vec3::X * (0.1 * frame as f32 / hz as f32);
            app.update();
            let down = app.world().get::<Transform>(cloak).unwrap().rotation * Vec3::NEG_Y;
            swing = swing.max(down.x);
        }
        let yaw = app.world().get::<Anim>(root).unwrap().yaw;
        assert!(
            (yaw - std::f32::consts::FRAC_PI_2).abs() < 0.01,
            "{hz} Hz: yaw {yaw}"
        );
        assert!(swing > 0.05, "{hz} Hz: cloak swing {swing}");
    }
}

#[test]
fn jitter_and_travel_during_an_action_preserve_aim() {
    let (mut app, root) = animate_along(CreatureModel::Human, 2, |_| Vec3::ZERO);
    app.world_mut().get_mut::<Anim>(root).unwrap().target_yaw = Some(-0.8);
    for (distance, action) in [(0.00016, None), (0.03, Some(Move::Strike))] {
        if let Some(action) = action {
            app.world_mut().get_mut::<Anim>(root).unwrap().act(action);
        }
        app.world_mut()
            .get_mut::<Transform>(root)
            .unwrap()
            .translation
            .x += distance;
        app.update();
        assert_eq!(
            app.world().get::<Anim>(root).unwrap().target_yaw,
            Some(-0.8)
        );
    }
}

#[test]
fn long_frames_do_not_accelerate_a_steady_walk() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let speed = |ms: u64| {
        let (mut app, root) = animate_along(CreatureModel::Human, 2, |_| Vec3::ZERO);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            ms,
        )));
        for frame in 1..=500 / ms {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation
                .z = 0.5 * (ms * frame) as f32 / 1000.0;
            app.update();
        }
        app.world().get::<Anim>(root).unwrap().speed
    };
    let steady = speed(20);
    let slow = speed(100);
    assert!(
        steady > 0.0 && (steady - slow).abs() < 1e-5,
        "{steady} vs {slow}"
    );
}

#[test]
fn a_long_frame_inside_one_timed_step_keeps_walking() {
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    let sample = |frames: &[u64], teleport: bool| {
        let model = CreatureModel::Emu;
        let (mut app, root) = animate_look(Look::of(model, 9), 2, |_| Vec3::ZERO);
        app.init_resource::<crate::Game>()
            .add_systems(Update, crate::camera::follow_actors.before(animate));
        let world = app.world_mut();
        world.spawn(Camera3d::default());
        let label = world.spawn_empty().id();
        let ring = world.spawn_empty().id();
        let mut walk = crate::playback::Walk::default();
        walk.push(crate::playback::Path {
            from: Vec3::ZERO,
            to: Vec3::Z,
            start: 0.0,
            end: 0.325,
            span: (1, 0),
            skips: 0,
            own_frame: None,
        });
        world.entity_mut(root).insert(crate::ActorBody {
            appearance: crate::creatures::BodyAppearance::new(model, None, None),
            appearance_key: String::new(),
            wearing: Default::default(),
            hostile: false,
            goal: Vec3::Z,
            walk,
            own: false,
            label,
            ring,
            name: String::new(),
            height: 1.0,
        });
        let mut clock_ms = 0;
        let mut advance = |app: &mut App, ms| {
            clock_ms += ms;
            app.world_mut().resource_mut::<crate::Game>().playback.now =
                Duration::from_millis(clock_ms).as_secs_f64();
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                ms,
            )));
            app.update();
        };
        for _ in 0..3 {
            advance(&mut app, 20);
        }
        let world = app.world();
        let before = world.get::<Anim>(root).unwrap();
        assert!(
            before.contacts.rig.is_some(),
            "the emu must start with ground support"
        );
        let first = before.walk;
        if teleport {
            let world = app.world_mut();
            let destination = Vec3::Z * 3.0;
            let mut body = world.get_mut::<crate::ActorBody>(root).unwrap();
            body.goal = destination;
            body.walk = Default::default();
            world.get_mut::<Transform>(root).unwrap().translation = destination;
        }
        for &ms in frames {
            advance(&mut app, ms);
        }
        let world = app.world();
        let anim = world.get::<Anim>(root).unwrap();
        let at = world.get::<Transform>(root).unwrap().translation;
        let walking = world.get::<crate::ActorBody>(root).unwrap().walk.walking();
        (at, anim.walk - first, anim.contacts.rig.is_some(), walking)
    };

    let (steady_at, steady_phase, steady_contact, steady_walking) = sample(&[20; 9], false);
    let (hitch_at, hitch_phase, hitch_contact, hitch_walking) = sample(&[180], false);
    let (_, teleport_phase, teleport_contact, teleport_walking) = sample(&[180], true);
    assert!(steady_at.distance(hitch_at) < 1e-6);
    assert!((hitch_at.z - 0.24 / 0.325).abs() < 1e-6);
    assert!(steady_walking && hitch_walking);
    assert!(steady_contact && steady_phase > 0.0);
    assert!(!teleport_walking && !teleport_contact && teleport_phase == 0.0);
    assert!(
        hitch_contact && hitch_phase > 0.0,
        "timed motion at {hitch_at:?} lost support or gait phase: contact={hitch_contact}, phase={hitch_phase}"
    );
}

#[test]
fn fliers_stay_on_the_wing_without_ground_contacts() {
    for model in [CreatureModel::Bat, CreatureModel::Kestrel] {
        let (app, root) = animate_along(model, 90, |f| Vec3::Z * f as f32 * 0.03);
        let rig = app.world().get::<Rig>(root).unwrap();
        let anim = app.world().get::<Anim>(root).unwrap();
        assert!(anim.contacts.rig.is_none(), "{model:?} must not plant feet");
        let lift = app
            .world()
            .get::<Transform>(rig.joint(J::Lift).unwrap())
            .unwrap();
        let body = lift.translation.y + rig.rest[J::Body as usize].y * rig.scale;
        assert!(body > 0.5, "{model:?} sank to {body}");
        let wing = app
            .world()
            .get::<Transform>(rig.joint(J::WingL).unwrap())
            .unwrap();
        assert!(
            wing.rotation.angle_between(Quat::IDENTITY) > 0.01,
            "{model:?} wings must beat"
        );
    }
}

#[test]
fn kestrel_presents_both_talons_ahead_of_its_beak_at_contact() {
    for movement in [Move::Strike, Move::Heavy] {
        let sample = |phase: f32| {
            let (mut app, root) =
                animate_look(Look::of(CreatureModel::Kestrel, 42), 8, |_| Vec3::ZERO);
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.yaw = 0.0;
            anim.action = Some((movement, phase - 0.016 / movement.duration()));
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let meshes = world.resource::<Assets<Mesh>>();
            let front = |joint: J| {
                let entity = rig.joint(joint).unwrap();
                let mut frame = Affine3A::IDENTITY;
                let mut at = entity;
                while at != root {
                    frame = world.get::<Transform>(at).unwrap().compute_affine() * frame;
                    at = world.get::<ChildOf>(at).unwrap().parent();
                }
                points_under(world, meshes, entity)
                    .into_iter()
                    .map(|point| frame.transform_point3(point))
                    .max_by(|a, b| a.z.total_cmp(&b.z))
                    .expect("rendered beak or talons")
            };
            (front(J::Head), [front(J::ShinL), front(J::ShinR)])
        };
        let (head, feet) = sample(movement.impact());
        for foot in feet {
            assert!(
                foot.z > head.z + 0.015 && foot.y < head.y - 0.06,
                "{movement:?} must connect with the feet, not the beak: head {head:?}, foot {foot:?}"
            );
        }
        for phase in [movement.impact() - 0.09, 0.96] {
            let (head, feet) = sample(phase);
            assert!(
                feet.iter().all(|f| f.z < head.z - 0.06),
                "{movement:?} should keep the feet out of the way while climbing and recovering"
            );
        }
    }
}

#[test]
fn kestrel_lowers_its_tail_to_brake_after_talon_contact() {
    for movement in [Move::Strike, Move::Heavy] {
        let (mut app, root) = animate_look(Look::of(CreatureModel::Kestrel, 42), 8, |_| Vec3::ZERO);
        let (mut rest, reference) =
            animate_look(Look::of(CreatureModel::Kestrel, 42), 8, |_| Vec3::ZERO);
        let tail_tip = |app: &App, root| {
            let world = app.world();
            let tail = world.get::<Rig>(root).unwrap().joint(J::Tail).unwrap();
            world.get::<Transform>(tail).unwrap().rotation * Vec3::NEG_Z
        };
        let hit = movement.impact();
        for (phase, brakes) in [
            (hit, false),
            (hit + 0.38 * (1.0 - hit), true),
            (0.98, false),
        ] {
            app.world_mut().get_mut::<Anim>(root).unwrap().action =
                Some((movement, phase - 0.016 / movement.duration()));
            app.update();
            rest.update();
            let drop = tail_tip(&rest, reference).y - tail_tip(&app, root).y;
            if brakes {
                assert!(
                    drop > 0.23,
                    "{movement:?} never lowers its tail to brake: {drop:.3}"
                );
            } else {
                assert!(
                    drop.abs() < 0.06,
                    "{movement:?} brakes outside its recovery: {drop:.3}"
                );
            }
        }
    }
}

#[test]
fn walking_rogue_beasts_plant_their_feet() {
    for model in [CreatureModel::Dragon, CreatureModel::Aquator] {
        let (app, root) = animate_along(model, 60, |f| Vec3::Z * f as f32 * 0.02);
        let anim = app.world().get::<Anim>(root).unwrap();
        assert!(
            anim.contacts.rig.is_some(),
            "{model:?} must walk on its own feet"
        );
    }
}

#[test]
fn rogue_signature_abilities_have_their_own_motions() {
    for (id, motion) in [
        ("rogue.breath_weapon", Move::Breath(Accent::Ember)),
        ("rogue.confusing_gaze", Move::Gaze),
        ("rogue.corrode", Move::Touch(Accent::Amber)),
        ("rogue.energy_drain", Move::Drain),
        ("rogue.ambush_from_guise", Move::Shove),
        ("rogue.venomous_bite", Move::Bite(Accent::Teal)),
    ] {
        assert_eq!(Move::for_ability(id, None), motion, "{id}");
        assert!(motion.duration() > 0.0 && (0.0..1.0).contains(&motion.impact()));
    }
}

#[test]
fn cloaks_flare_and_skirts_sway_as_their_wearers_travel() {
    let drape_angles = |moving: bool| {
        let speed = if moving { 0.03 } else { 0.0 };
        let (app, root) = animate_along(CreatureModel::Human, 60, |f| Vec3::Z * f as f32 * speed);
        let rig = app.world().get::<Rig>(root).unwrap();
        let mut cloak = None;
        let mut skirt = None;
        for &(e, kind) in &rig.drapes {
            let angle = app
                .world()
                .get::<Transform>(e)
                .unwrap()
                .rotation
                .angle_between(Quat::IDENTITY);
            match kind {
                Drape::Cloak => cloak = Some(angle),
                Drape::Skirt(_) => skirt = Some(angle),
                Drape::Hair => {}
            }
        }
        (
            cloak.expect("the warrior wears a cloak"),
            skirt.expect("and a tunic skirt"),
        )
    };
    let (cloak, skirt) = drape_angles(true);
    assert!(cloak > 0.15, "a travelling cloak flares back: {cloak}");
    assert!(skirt > 0.01, "a travelling skirt sways: {skirt}");
    let (cloak, skirt) = drape_angles(false);
    assert!(
        cloak < 0.05 && skirt < 0.03,
        "cloth at rest barely stirs: {cloak} {skirt}"
    );
}

#[test]
fn leather_jerkins_hang_free_below_the_belt_and_stay_shorter_than_the_tunic() {
    for (model, length) in [
        (CreatureModel::Human, 0.08),
        (CreatureModel::Scout, 0.08),
        (CreatureModel::Hobgoblin, 0.06),
        (CreatureModel::Orc, 0.06),
    ] {
        let look = Look::of(model, 4);
        let (_, rig, _, _) = spawn_one(&look);
        let skirts: Vec<f32> = rig
            .drapes
            .iter()
            .filter_map(|(_, kind)| match kind {
                Drape::Skirt(length) => Some(*length),
                Drape::Cloak | Drape::Hair => None,
            })
            .collect();
        let Some(outfit::Outer::Shell {
            peplum: Some(peplum),
            ..
        }) = outfit::Outfit::worn(&look).outer
        else {
            panic!("{model:?} wears a jerkin with a free hem")
        };
        assert_eq!(
            peplum.length, length,
            "the native garment keeps its authored length"
        );
        assert!(
            skirts.contains(&length),
            "{model:?} hangs its peplum as a drape"
        );
        assert!(
            skirts.iter().any(|&tunic| tunic > length),
            "{model:?}: the tunic skirt shows below the jerkin's hem"
        );
    }
    assert!(outfit::Outfit::worn(&Look::of(CreatureModel::Mage, 4))
        .outer
        .is_none());
}

/// Walk a creature at a steady pace with the real animation system and
/// return, for each foot, the median horizontal slide between consecutive
/// frames while it is planted (within 3 mm of its lowest height), and the
/// share of those frames that slide more than a millimetre.
fn planted_foot_slide(model: CreatureModel, path: &dyn Fn(usize) -> Vec3) -> Vec<(J, f32, f32)> {
    planted_foot_slide_with(Look::of(model, 21), WalkingCarriage::Native, path)
}

fn planted_foot_slide_with(
    look: Look,
    carriage: WalkingCarriage,
    path: &dyn Fn(usize) -> Vec3,
) -> Vec<(J, f32, f32)> {
    use bevy::time::TimeUpdateStrategy;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::transform::TransformPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(16),
        ))
        .init_resource::<Assets<Mesh>>()
        .add_systems(Update, animate);
    let mut materials = Assets::<StandardMaterial>::default();
    let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
    let mut anim = Anim::new(21, Vec3::ZERO);
    anim.carriage = carriage;
    let root = app
        .world_mut()
        .spawn((anim, Transform::default(), Visibility::default()))
        .id();
    let mut queue = bevy::ecs::world::CommandQueue::default();
    let rig = {
        let world = app.world_mut();
        let mut meshes = Assets::<Mesh>::default();
        let rig = spawn(
            &mut Commands::new(&mut queue, world),
            &mut library,
            &mut meshes,
            root,
            &look,
        );
        queue.apply(world);
        rig
    };
    let feet: Vec<J> = [
        J::FootL,
        J::FootR,
        J::HoofFL,
        J::HoofFR,
        J::HoofBL,
        J::HoofBR,
    ]
    .into_iter()
    .filter(|j| rig.joint(*j).is_some() && rig.supports(*j))
    .collect();
    let entities: Vec<Entity> = feet.iter().map(|j| rig.joint(*j).unwrap()).collect();
    app.world_mut().entity_mut(root).insert(rig);
    let mut tracks: Vec<Vec<Vec3>> = vec![Vec::new(); feet.len()];
    for frame in 0..200 {
        app.world_mut()
            .get_mut::<Transform>(root)
            .unwrap()
            .translation = path(frame);
        app.update();
        if frame >= 60 {
            for (track, e) in tracks.iter_mut().zip(&entities) {
                track.push(
                    app.world()
                        .get::<GlobalTransform>(*e)
                        .unwrap()
                        .translation(),
                );
            }
        }
    }
    feet.into_iter()
        .zip(tracks)
        .map(|(foot, track)| {
            // The planted height: low, but robust to one unusually deep frame.
            let mut heights: Vec<f32> = track.iter().map(|p| p.y).collect();
            heights.sort_by(f32::total_cmp);
            let low = heights[heights.len() / 10];
            let mut slides: Vec<f32> = track
                .windows(2)
                .filter(|w| w[0].y < low + 0.003 && w[1].y < low + 0.003)
                .map(|w| (w[1] - w[0]).with_y(0.0).length())
                .collect();
            slides.sort_by(f32::total_cmp);
            if slides.len() < 10 {
                return (foot, f32::NAN, f32::NAN);
            }
            let median = slides[slides.len() / 2];
            let sliding =
                slides.iter().filter(|s| **s > 0.001).count() as f32 / slides.len() as f32;
            (foot, median, sliding)
        })
        .collect()
}

#[test]
fn real_speed_walk_review_keeps_planted_feet_from_sliding() {
    let mut report = Vec::new();
    for model in [
        CreatureModel::Human,
        CreatureModel::Scout,
        CreatureModel::Hobgoblin,
        CreatureModel::Zombie,
        CreatureModel::Guardian,
        CreatureModel::Yeti,
        CreatureModel::Orc,
        CreatureModel::Troll,
        CreatureModel::Leprechaun,
        CreatureModel::Emu,
        CreatureModel::Quagga,
        CreatureModel::BlackUnicorn,
        CreatureModel::Centaur,
        CreatureModel::Griffin,
        CreatureModel::Dragon,
        CreatureModel::Jabberwock,
        CreatureModel::Aquator,
        CreatureModel::Xeroc,
    ] {
        for (foot, median, sliding) in planted_foot_slide(model, &|f| Vec3::Z * f as f32 * 0.03) {
            report.push(format!(
                "{model:?} {foot:?} median {median:.4} sliding {sliding:.2}"
            ));
            assert!(
                median < 0.001,
                "{model:?} {foot:?} slides while planted: {median}"
            );
            // Touchdown and lift-off frames may move; the stance between may not.
            assert!(
                sliding < 0.2,
                "{model:?} {foot:?} drags through its stance: {sliding}"
            );
        }
    }
    eprintln!("{}", report.join("\n"));
}

/// The same review on harder paths: a steady turn, and a walk that stops,
/// settles and sets off again.
#[test]
fn real_speed_turns_and_stops_keep_planted_feet_from_sliding() {
    let turn = |f: usize| {
        let a = f as f32 * 0.02;
        Vec3::new(1.5 - 1.5 * a.cos(), 0.0, 1.5 * a.sin())
    };
    let stop = |f: usize| {
        let moving = f.min(90) + f.saturating_sub(140);
        Vec3::Z * moving as f32 * 0.03
    };
    let mut report = Vec::new();
    for model in [
        CreatureModel::Human,
        CreatureModel::Zombie,
        CreatureModel::Troll,
        CreatureModel::Emu,
        CreatureModel::Quagga,
        CreatureModel::BlackUnicorn,
        CreatureModel::Centaur,
        CreatureModel::Griffin,
        CreatureModel::Dragon,
        CreatureModel::Aquator,
    ] {
        for (name, path) in [("turn", &turn as &dyn Fn(usize) -> Vec3), ("stop", &stop)] {
            for (foot, median, sliding) in planted_foot_slide(model, path) {
                report.push(format!(
                    "{name} {model:?} {foot:?} median {median:.4} sliding {sliding:.2}"
                ));
                // Tight turns may yield a little rather than cross the legs,
                // and a stop settles each foot into place; neither may skate.
                assert!(
                    median.is_nan() || median < 0.0025,
                    "{name}: {model:?} {foot:?} skates while planted: {median}"
                );
            }
        }
    }
    eprintln!(
        "{}",
        report.join(
            "
"
        )
    );
}

/// The largest frame-to-frame jump of any foot or the head while a creature
/// walks, is interrupted by an action, falls dead and is revived.
fn largest_pop(model: CreatureModel) -> (f32, f32, f32) {
    use bevy::time::TimeUpdateStrategy;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::transform::TransformPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(16),
        ))
        .init_resource::<Assets<Mesh>>()
        .add_systems(Update, animate);
    let mut materials = Assets::<StandardMaterial>::default();
    let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
    let look = Look::of(model, 33);
    let root = app
        .world_mut()
        .spawn((
            Anim::new(33, Vec3::ZERO),
            Transform::default(),
            Visibility::default(),
        ))
        .id();
    let mut queue = bevy::ecs::world::CommandQueue::default();
    let rig = {
        let world = app.world_mut();
        let mut meshes = Assets::<Mesh>::default();
        let rig = spawn(
            &mut Commands::new(&mut queue, world),
            &mut library,
            &mut meshes,
            root,
            &look,
        );
        queue.apply(world);
        rig
    };
    let watched: Vec<Entity> = [
        J::FootL,
        J::FootR,
        J::HoofFL,
        J::HoofFR,
        J::HoofBL,
        J::HoofBR,
        J::Head,
    ]
    .into_iter()
    .filter_map(|j| rig.joint(j))
    .collect();
    app.world_mut().entity_mut(root).insert(rig);
    let (mut interrupt, mut revive, mut react) = (0.0f32, 0.0f32, 0.0f32);
    let mut last: Vec<Vec3> = Vec::new();
    for frame in 0..320 {
        let travel = frame.min(100) as f32 * 0.03;
        app.world_mut()
            .get_mut::<Transform>(root)
            .unwrap()
            .translation = Vec3::Z * travel;
        {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            match frame {
                30 => anim.hit(0.0),
                80 => anim.act(Move::Strike),
                140 => anim.miss(0.0),
                160 => anim.dead = Some(0.0),
                260 => anim.dead = None,
                _ => {}
            }
        }
        app.update();
        let now: Vec<Vec3> = watched
            .iter()
            .map(|e| {
                app.world()
                    .get::<GlobalTransform>(*e)
                    .unwrap()
                    .translation()
            })
            .collect();
        if !last.is_empty() {
            let jump = now
                .iter()
                .zip(&last)
                .map(|(a, b)| a.distance(*b))
                .fold(0.0, f32::max);
            if (30..70).contains(&frame) || (140..160).contains(&frame) {
                react = react.max(jump);
            } else if (80..140).contains(&frame) {
                interrupt = interrupt.max(jump);
            } else if (260..320).contains(&frame) {
                revive = revive.max(jump);
            }
        }
        last = now;
    }
    (interrupt, revive, react)
}

#[test]
fn real_speed_interruptions_and_revival_do_not_pop() {
    let mut report = Vec::new();
    for model in [
        CreatureModel::Human,
        CreatureModel::Zombie,
        CreatureModel::Troll,
        CreatureModel::Emu,
        CreatureModel::Quagga,
        CreatureModel::BlackUnicorn,
        CreatureModel::Centaur,
        CreatureModel::Griffin,
        CreatureModel::Dragon,
        CreatureModel::Aquator,
        CreatureModel::Bat,
        CreatureModel::Flytrap,
    ] {
        let (interrupt, revive, react) = largest_pop(model);
        // A flinch or sidestep while walking keeps the feet planted.
        assert!(react < 0.25, "{model:?} pops when hit or missed: {react}");
        report.push(format!(
            "{model:?} interrupt {interrupt:.3} revive {revive:.3}"
        ));
        // An action cut into the walk moves no faster than its own lunge.
        assert!(
            interrupt < 0.4,
            "{model:?} pops when interrupted: {interrupt}"
        );
        // Revival rises out of the death pose rather than snapping upright.
        assert!(revive < 0.2, "{model:?} pops when revived: {revive}");
    }
    eprintln!("{}", report.join("\n"));
}

/// The largest frame-to-frame jump of the hands and head as an action ends
/// and the idle fidgets take over again, for a creature standing still.
fn action_exit_pop(model: CreatureModel) -> f32 {
    use bevy::time::TimeUpdateStrategy;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::transform::TransformPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(16),
        ))
        .init_resource::<Assets<Mesh>>()
        .add_systems(Update, animate);
    let mut materials = Assets::<StandardMaterial>::default();
    let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
    let look = Look::of(model, 5);
    let root = app
        .world_mut()
        .spawn((
            Anim::new(5, Vec3::ZERO),
            Transform::default(),
            Visibility::default(),
        ))
        .id();
    let mut queue = bevy::ecs::world::CommandQueue::default();
    let rig = {
        let world = app.world_mut();
        let mut meshes = Assets::<Mesh>::default();
        let rig = spawn(
            &mut Commands::new(&mut queue, world),
            &mut library,
            &mut meshes,
            root,
            &look,
        );
        queue.apply(world);
        rig
    };
    let watched: Vec<Entity> = [J::HandL, J::HandR, J::Head, J::Neck]
        .into_iter()
        .filter_map(|j| rig.joint(j))
        .collect();
    app.world_mut().entity_mut(root).insert(rig);
    let mut worst = 0.0f32;
    let mut last: Vec<Vec3> = Vec::new();
    // Each start is timed so the action ends while a fidget is under way.
    for frame in 0..900 {
        if frame % 150 == 40 {
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .act(Move::Focus);
        }
        app.update();
        let now: Vec<Vec3> = watched
            .iter()
            .map(|e| {
                app.world()
                    .get::<GlobalTransform>(*e)
                    .unwrap()
                    .translation()
            })
            .collect();
        if !last.is_empty() && frame % 150 > 100 {
            let jump = now
                .iter()
                .zip(&last)
                .map(|(a, b)| a.distance(*b))
                .fold(0.0, f32::max);
            worst = worst.max(jump);
        }
        last = now;
    }
    worst
}

#[test]
fn ending_an_action_hands_back_to_the_idle_without_a_snap() {
    for model in [
        CreatureModel::Human,
        CreatureModel::Mage,
        CreatureModel::Vampire,
        CreatureModel::Quagga,
        CreatureModel::BlackUnicorn,
    ] {
        let pop = action_exit_pop(model);
        assert!(pop < 0.12, "{model:?} snaps back to its idle: {pop}");
    }
}

#[test]
fn at_rest_women_stand_with_their_weight_on_one_leg() {
    let tilt = |woman: bool| {
        let look = Look::with_choice(
            CreatureModel::Human,
            9,
            Some(Variant {
                woman,
                // This long idle witness owns hip posing, not loose-hair fitting.
                // Hair contact has separate full-mesh jump/isolation witnesses.
                hair: if woman { 4 } else { 1 },
                ..Default::default()
            }),
        );
        let (mut app, root) = animate_look(look, 1, |_| Vec3::ZERO);
        assert!(
            app.world().get::<Rig>(root).unwrap().hair.is_none(),
            "pose fixture must not spend its 4000 frames fitting loose hair"
        );
        let hips = app
            .world()
            .get::<Rig>(root)
            .unwrap()
            .joint(J::Hips)
            .unwrap();
        let mut most = 0.0f32;
        for _ in 0..2000 {
            app.update();
            let rotation = app.world().get::<Transform>(hips).unwrap().rotation;
            most = most.max(rotation.to_euler(EulerRot::ZXY).0.abs());
        }
        most
    };
    let (hers, his) = (tilt(true), tilt(false));
    assert!(hers > 0.08, "her hip rises over the standing leg: {hers}");
    assert!(his < hers * 0.7, "he stands squarer: {his} against {hers}");
}

#[test]
fn walking_women_sway_their_hips_and_men_do_not() {
    let sway = |woman: bool| {
        let look = Look::with_choice(
            CreatureModel::Human,
            9,
            Some(Variant {
                woman,
                ..Default::default()
            }),
        );
        let (mut app, root) = animate_look(look, 1, |_| Vec3::ZERO);
        let hips = app
            .world()
            .get::<Rig>(root)
            .unwrap()
            .joint(J::Hips)
            .unwrap();
        let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
        for frame in 1..240 {
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation = Vec3::Z * frame as f32 * 0.03;
            app.update();
            if frame > 60 {
                let roll = app
                    .world()
                    .get::<Transform>(hips)
                    .unwrap()
                    .rotation
                    .to_euler(EulerRot::ZXY)
                    .0;
                low = low.min(roll);
                high = high.max(roll);
            }
        }
        high - low
    };
    let (hers, his) = (sway(true), sway(false));
    assert!(hers > 0.1, "her hips sway as she walks: {hers}");
    assert!(his < hers * 0.6, "his stay squarer: {his} against {hers}");
}

#[test]
fn women_of_the_heeled_kinds_wear_heels_and_others_do_not() {
    for (style, heeled) in [
        (Style::Vampire, true),
        (Style::Medusa, true),
        (Style::Leprechaun, true),
        (Style::Hero, false),
        (Style::Nymph, false),
        (Style::Troll, false),
    ] {
        assert_eq!(geometry::heeled_boots(style, true), heeled, "{style:?}");
        assert!(
            !geometry::heeled_boots(style, false),
            "{style:?} men stay flat-footed"
        );
    }
}

#[test]
fn skirts_hug_the_waist_and_clear_the_thighs_for_every_figure() {
    // The spawned skirt, swept around the body in 20-degree sectors, is never
    // inside the spawned thighs anywhere down their length. The front sector
    // is left out, where some skirts are split to show the legs.
    let sectors = 18;
    let in_sector = |p: &Vec3, k: usize| {
        let lo = -PI + TAU * k as f32 / sectors as f32;
        (lo..lo + TAU / sectors as f32).contains(&p.x.atan2(p.z))
    };
    let reach = |points: &[Vec3], k: usize, y: f32| {
        points
            .iter()
            .filter(|p| (y - 0.05..y).contains(&p.y) && in_sector(p, k))
            .map(|p| Vec2::new(p.x, p.z).length())
            .fold(None, |m: Option<f32>, r| Some(m.map_or(r, |m| m.max(r))))
    };
    for model in [
        CreatureModel::Medusa,
        CreatureModel::Human,
        CreatureModel::Leprechaun,
        CreatureModel::Nymph,
    ] {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    model,
                    1,
                    Some(Variant {
                        woman,
                        build,
                        ..Default::default()
                    }),
                );
                let (world, rig, _, meshes) = spawn_one(&look);
                let placed = |e: Entity| {
                    let at = world.get::<Transform>(e).unwrap().compute_affine();
                    points_under(&world, &meshes, e)
                        .into_iter()
                        .map(move |p| at.transform_point3(p))
                };
                let thighs: Vec<Vec3> = [J::LegL, J::LegR]
                    .into_iter()
                    .flat_map(|j| placed(rig.joint(j).expect("legs")))
                    .collect();
                // The tunic's skirt: longer than any jerkin's peplum over it.
                let (skirt_root, _) = rig
                    .drapes
                    .iter()
                    .filter_map(|&(e, kind)| match kind {
                        Drape::Skirt(length) => Some((e, length)),
                        Drape::Cloak | Drape::Hair => None,
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .expect("a skirt");
                let skirt: Vec<_> = placed(skirt_root).collect();
                // The pelvis's own meshes, without the legs and drapes it carries.
                let hips = rig.joint(J::Hips).expect("hips");
                let pelvis: Vec<Vec3> = world
                    .get::<Children>(hips)
                    .expect("pelvis")
                    .iter()
                    .filter(|&child| world.get::<Mesh3d>(child).is_some())
                    .flat_map(|child| {
                        let at = world.get::<Transform>(child).unwrap().compute_affine();
                        points_under(&world, &meshes, child)
                            .into_iter()
                            .map(move |p| at.transform_point3(p))
                    })
                    .collect();
                // The support owns the waist fit: ordinary skirts hang
                // on the hips, while a tucked belt seam meets the torso.
                if rig
                    .hip_garments
                    .iter()
                    .any(|panel| panel.follows_belt(skirt_root))
                {
                    assert_skirt_meets_emitted_belt(&world, &rig, &meshes, &skirt);
                } else {
                    for k in 0..sectors {
                        let band = |points: &[Vec3]| {
                            points
                                .iter()
                                .filter(|p| (0.025..0.045).contains(&p.y) && in_sector(p, k))
                                .map(|p| Vec2::new(p.x, p.z).length())
                                .reduce(f32::max)
                        };
                        if let (Some(cloth), Some(body)) = (band(&skirt), band(&pelvis)) {
                            assert!(
                                cloth < body + 0.015,
                                "{model:?} woman {woman} build {build}: waistband {cloth:.3} stands off the hips {body:.3}, sector {k}"
                            );
                        }
                    }
                }
                // Cloth flares only as far as it needs to: never into a bell.
                // Measured behind, where no split parts the front panels.
                let flare = skirt
                    .iter()
                    .filter(|p| p.z < 0.0)
                    .map(|p| p.x.abs())
                    .fold(0.0f32, f32::max);
                // The body's hip line: the pelvis and the thigh roots below it.
                let hips = pelvis
                    .iter()
                    .chain(thighs.iter().filter(|p| p.y > -0.1))
                    .map(|p| p.x.abs())
                    .fold(0.0f32, f32::max);
                assert!(
                    flare < hips * 1.55,
                    "{model:?} woman {woman} build {build}: skirt flares to {flare:.3} over hips {hips:.3}"
                );
                let hem = skirt.iter().fold(0.0f32, |m, p| m.min(p.y));
                let mut y = 0.0;
                // A cutaway coat's fronts part around the legs: only its sides
                // and back must clear them.
                let open = |k: usize| {
                    let mid = -PI + TAU * (k as f32 + 0.5) / sectors as f32;
                    k == sectors / 2 || (geometry::cutaway_coat(look.style) && mid.cos() > 0.1)
                };
                while y > hem + 0.05 {
                    for k in (0..sectors).filter(|&k| !open(k)) {
                        if let (Some(cloth), Some(leg)) =
                            (reach(&skirt, k, y), reach(&thighs, k, y))
                        {
                            assert!(
                                cloth > leg,
                                "{model:?} woman {woman} build {build}: thigh {leg:.3} through skirt {cloth:.3} at height {y:.2}, sector {k}"
                            );
                        }
                    }
                    y -= 0.05;
                }
            }
        }
    }
}

#[test]
fn separately_cut_native_skirt_joins_the_actual_belt_across_figures() {
    for (model, woman) in [
        (CreatureModel::Vampire, true),
        (CreatureModel::Nymph, true),
        (CreatureModel::Nymph, false),
    ] {
        for build in 0..3 {
            for shirt in [false, true] {
                let mut look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                if shirt {
                    let mut gear = Equipment::default();
                    gear.select("t-shirt").unwrap();
                    look = look.equipped(gear);
                }
                let (world, rig, _, meshes) = spawn_one(&look);
                let skirt = rig.skirt_layers[0];
                assert!(rig.hip_garments.iter().any(|p| p.follows_belt(skirt)));
                let at = world.get::<Transform>(skirt).unwrap().compute_affine();
                let points: Vec<_> = points_under(&world, &meshes, skirt)
                    .into_iter()
                    .map(|p| at.transform_point3(p))
                    .collect();
                assert_skirt_meets_emitted_belt(&world, &rig, &meshes, &points);
            }
        }
    }
}

/// Compare the actual sewn edge to the emitted torso shell at the same
/// height and direction. A lower hip-band sample is not a belt seam.
fn assert_skirt_meets_emitted_belt(
    world: &World,
    rig: &Rig,
    meshes: &Assets<Mesh>,
    skirt: &[Vec3],
) {
    use bevy::mesh::VertexAttributeValues;
    let torso = rig.joint(J::Torso).unwrap();
    let torso_frame = world.get::<Transform>(torso).unwrap().compute_affine();
    let seam_y = (geometry::BELT_BOTTOM_Y + 0.012) * anatomy::HIP_SCALE.y;
    let mut triangles = Vec::new();
    for child in world.get::<Children>(torso).unwrap().iter() {
        let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("torso vertices")
        };
        let at = torso_frame * world.get::<Transform>(child).unwrap().compute_affine();
        let indices: Vec<_> = mesh.indices().expect("torso triangles").iter().collect();
        for tri in indices.as_chunks::<3>().0 {
            let triangle = tri.map(|i| at.transform_point3(Vec3::from(points[i])));
            if triangle.iter().any(|p| p.y < seam_y + 0.003)
                && triangle.iter().any(|p| p.y > seam_y - 0.003)
            {
                triangles.push(triangle);
            }
        }
    }
    let ray = |[a, b, c]: [Vec3; 3], origin: Vec3, dir: Vec3| {
        let e1 = b - a;
        let e2 = c - a;
        let h = dir.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-8 {
            return None;
        }
        let q = origin - a;
        let u = q.dot(h) / det;
        let cross = q.cross(e1);
        let v = dir.dot(cross) / det;
        let t = e2.dot(cross) / det;
        (u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 && t > 0.0).then_some(t)
    };
    let mut witnessed = [false; 18];
    for &point in skirt.iter().filter(|p| (p.y - seam_y).abs() < 0.002) {
        let dir = point.with_y(0.0).normalize_or(Vec3::Z);
        let reach = point.xz().length();
        let origin = Vec3::Y * point.y;
        let nearest = triangles
            .iter()
            .filter_map(|triangle| ray(*triangle, origin, dir))
            .map(|hit| (hit - reach).abs())
            .fold(f32::INFINITY, f32::min);
        assert!(
            nearest < 0.015,
            "sewn edge {point:?} is separated from belt by {nearest:.3}"
        );
        let sector = ((point.x.atan2(point.z) + PI) / TAU * 18.0).floor() as usize;
        witnessed[sector.min(17)] = true;
    }
    assert!(
        witnessed.iter().all(|seen| *seen),
        "inspect every waist sector"
    );
}

/// Every mesh vertex under `root`, in `root`'s own space.
pub(super) fn points_under(world: &World, meshes: &Assets<Mesh>, root: Entity) -> Vec<Vec3> {
    let mut out = Vec::new();
    let mut stack = vec![(root, Affine3A::IDENTITY)];
    while let Some((e, to_root)) = stack.pop() {
        if let Some(mesh) = world.get::<Mesh3d>(e).and_then(|m| meshes.get(&m.0)) {
            if let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            {
                out.extend(
                    positions
                        .iter()
                        .map(|v| to_root.transform_point3(Vec3::from(*v))),
                );
            }
        }
        if let Some(children) = world.get::<Children>(e) {
            for child in children.iter() {
                let local = world
                    .get::<Transform>(child)
                    .map_or(Affine3A::IDENTITY, |t| t.compute_affine());
                stack.push((child, to_root * local));
            }
        }
    }
    out
}

#[path = "composition_cases.rs"]
mod composition_cases;

#[test]
fn every_dressable_recipe_keeps_identity_and_distinct_cache_keys() {
    for model in composition_cases::MODELS {
        for woman in [false, true] {
            let look = Look::with_choice(model, 2, Some(Variant { woman, ..default() }));
            assert!(look.dresses(), "{model:?} wears separable clothes");
            assert_eq!(look.clone().dressed(Wardrobe::Native).key, look.key);
            let mut keys = BTreeSet::new();
            for wardrobe in Wardrobe::ALL {
                let dressed = look.clone().dressed(wardrobe);
                assert!(
                    keys.insert(dressed.key.clone()),
                    "{model:?} {wardrobe:?} cached apart"
                );
                let _recipe = outfit::Outfit::worn(&dressed);
            }
        }
    }
}

#[test]
fn focused_and_seeded_compositions_generate_their_declared_parts() {
    let seed = std::env::var("TOR_COMPOSITION_SEED").map_or(0x5eed_cafe, |value| {
        value
            .parse::<u64>()
            .expect("TOR_COMPOSITION_SEED must be a decimal u64")
    });
    let cases = composition_cases::plan(seed);
    let selected = std::env::var("TOR_COMPOSITION_CASE").ok().map(|value| {
        value
            .parse::<usize>()
            .expect("TOR_COMPOSITION_CASE must be a nonnegative case index")
    });
    assert!(
        selected.is_none_or(|index| index < cases.len()),
        "TOR_COMPOSITION_CASE is outside this plan"
    );
    for (index, case) in cases.into_iter().enumerate() {
        if selected.is_some_and(|selected| selected != index) {
            continue;
        }
        eprintln!("composition batch_seed={seed} case={index} {case:?}");
        check_generated_composition(case);
    }
}

fn check_generated_composition(case: composition_cases::Case) {
    let model = case.model;
    let woman = case.variant.woman;
    let wardrobe = case.wardrobe;
    let dressed = Look::with_choice(model, case.seed, Some(case.variant))
        .dressed(wardrobe)
        .equipped(case.equipment);
    let outfit = outfit::Outfit::worn(&dressed);
    let (world, rig, library, meshes) = spawn_one(&dressed);
    // What the body grows stays with it whatever it wears.
    if model == CreatureModel::Medusa {
        assert!(!rig.segments.is_empty(), "{wardrobe:?} keeps her serpents");
    }
    // What the outfit puts on the head decides whether hair shows:
    // a helm hides it, and a sentinel out of her helm shows hers.
    let fall = rig.drapes.iter().any(|(_, kind)| *kind == Drape::Hair);
    assert_eq!(
        fall,
        geometry::loose_fall(&dressed),
        "{model:?} {wardrobe:?} hair"
    );
    if wardrobe == Wardrobe::Knight || case.equipment.head.is_some() {
        assert!(!fall, "{model:?} wears her hair under the helm");
    }
    // Pointed ears fold inside a helm rather than poking through.
    if wardrobe == Wardrobe::Knight || case.equipment.head.is_some() {
        let tip = geometry::rogue::ear_tip(&dressed, Vec3::new(0.24, 0.2, -0.08));
        assert!(
            tip.x <= geometry::rogue::EAR_UNDER_COVER,
            "{model:?} ears under the helm"
        );
    }
    // Hair and what is worn in it (wreaths, topknots) go under
    // a helm, and show again out of it.
    assert_eq!(
        geometry::rogue::hair_shows(&dressed),
        match wardrobe {
            Wardrobe::Knight => false,
            _ if case.equipment.head.is_some() => false,
            Wardrobe::Commoner | Wardrobe::Courtier => true,
            _ => geometry::rogue::hair_shows(&dressed),
        },
        "{model:?} {wardrobe:?} hair"
    );
    if model == CreatureModel::Sentinel && woman && wardrobe == Wardrobe::Courtier {
        assert!(fall, "out of her helm, a sentinel lets her hair down");
    }
    for (_, mesh) in meshes.iter() {
        if let Some(bevy::mesh::VertexAttributeValues::Float32x3(ps)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        {
            assert!(ps.iter().flatten().all(|v| v.is_finite()));
        }
    }
    let cloaks = rig
        .drapes
        .iter()
        .filter(|(_, kind)| *kind == Drape::Cloak)
        .count();
    let skirts = rig
        .drapes
        .iter()
        .filter(|(_, kind)| matches!(kind, Drape::Skirt(_)))
        .count();
    if case.equipment.back.is_some() {
        assert_eq!(
            cloaks, 1,
            "equipped cloak must be generated once, including over native robes"
        );
    }
    if wardrobe != Wardrobe::Native {
        assert_eq!(
            cloaks,
            usize::from(outfit.cloak.is_some()),
            "{model:?} {wardrobe:?} cloak"
        );
        let peplum = matches!(
            outfit.outer,
            Some(outfit::Outer::Shell {
                peplum: Some(_),
                ..
            })
        );
        // Each layer beneath a skirt hangs and sways on its own.
        let layers = outfit
            .skirt
            .map_or(0, |skirt| skirt.layers.iter().flatten().count());
        assert_eq!(
            skirts,
            usize::from(outfit.skirt.is_some()) + usize::from(peplum) + layers,
            "{model:?} {wardrobe:?} skirts"
        );
    }
    // Plate is steel on the arms and legs; cloth outfits have none
    // there. A ghost's whole body below the head is translucent.
    if dressed.style.ghostly() {
        return;
    }
    // Fittings render as metal, or as gold since jewellery gained its own
    // material; either counts as metallic here.
    let metallic = [
        library.materials.metal().clone(),
        library.materials.gold().clone(),
    ];
    let steel_on = |joint: J| {
        let e = rig.joint(joint).expect("limb");
        world
            .get::<Children>(e)
            .into_iter()
            .flat_map(|children| children.iter())
            .any(|child| {
                world
                    .get::<MeshMaterial3d<StandardMaterial>>(child)
                    .is_some_and(|m| metallic.contains(&m.0))
            })
    };
    if case.equipment.body.is_some() {
        assert!(
            steel_on(J::Torso),
            "equipped breastplate must have rendered torso geometry"
        );
    }
    // Metal on the arm is plate, jewellery, sleeve trim or regalia.
    let plated = outfit.arms == outfit::Arms::Plate;
    // Detached drape boundaries, Bishop cuff edges and regalia epaulettes
    // are metal even when the underlying sleeve is cloth.
    let jewelled = outfit.trimmings.armlets.is_some()
        || matches!(outfit.arms, outfit::Arms::Styled(s) if matches!(s.cut, outfit::SleeveCut::Draped | outfit::SleeveCut::Bishop))
        || outfit.regalia.is_some();
    assert_eq!(
        steel_on(J::ArmL),
        plated || jewelled,
        "{model:?} {wardrobe:?} arms"
    );
    assert_eq!(
        steel_on(J::LegL),
        outfit.legs == outfit::Legs::Plate,
        "{model:?} {wardrobe:?} legs"
    );
}

#[test]
fn long_hair_hangs_where_it_did_and_swings_smoothly_as_she_moves() {
    let look = Look::with_choice(
        CreatureModel::Nymph,
        9,
        Some(Variant {
            woman: true,
            ..Default::default()
        }),
    );
    assert!(
        geometry::loose_fall(&look),
        "the nymph wears her hair long and loose"
    );
    // The authored fall retains its exact head placement and crown pivot.
    // Contact may bend the fall around the composed body, but not move its scalp.
    let (world, rig, _, meshes) = spawn_one(&look);
    let (hair, _) = *rig
        .drapes
        .iter()
        .find(|(_, kind)| *kind == Drape::Hair)
        .expect("long hair hangs on its own");
    let at = world.get::<Transform>(hair).unwrap().compute_affine();
    let placed: Vec<Vec3> = points_under(&world, &meshes, hair)
        .into_iter()
        .map(|p| at.transform_point3(p))
        .collect();
    let mut on_head = Parts::default();
    on_head.set_transform(
        Affine3A::from_translation(Vec3::Y * 0.08)
            * Affine3A::from_scale(Vec3::splat(1.1))
            * Affine3A::from_translation(Vec3::Y * -0.08),
    );
    geometry::long_hair_form_for(&mut on_head, &look);
    let (low, high) = on_head.matte.bounds();
    let scale = anatomy::storybook_part(Plan::Biped, J::Head);
    let (low, high) = (low * scale, high * scale);
    let authored: Vec<_> = super::hair_contact::authored_points(rig.hair.as_ref().unwrap())
        .into_iter()
        .map(|p| at.transform_point3(p))
        .collect();
    let bounds = authored.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| {
        (lo.min(*p), hi.max(*p))
    });
    assert!(
        (bounds.0 - low).abs().max_element() < 1e-4 && (bounds.1 - high).abs().max_element() < 1e-4,
        "authored {bounds:?} against {low} {high}"
    );
    // Crown vertices must still occupy those exact rendered positions. Lower
    // contact and edge stretch have their own animated hair_contact regression.
    assert_eq!(placed.len(), authored.len());
    let (attached, root) = super::hair_contact::attachment_witnesses(rig.hair.as_ref().unwrap());
    let crown_floor = at.transform_point3(root).y;
    let mut crown = 0;
    for ((fitted, source), attached) in placed.iter().zip(&authored).zip(attached) {
        // Exact attachment follows authored ownership, not a global height
        // that accidentally includes the jaw/neck fall on another body.
        if attached {
            assert!(
                fitted.distance(*source) < 1e-5,
                "contact moved an attachment"
            );
        }
        // Independent spatial witness: the real crown cannot be made mobile
        // merely by changing the ownership mask.
        if source.y >= crown_floor {
            assert!(attached, "crown lost attachment ownership");
            assert!(fitted.distance(*source) < 1e-5, "contact moved the crown");
            crown += 1;
        }
    }
    assert!(crown > 20);
    // Walking, then turning a right angle: it trails and lifts with each
    // step, more through the turn, and never jumps between frames.
    let path = |f: usize| {
        if f < 70 {
            Vec3::Z * f as f32 * 0.03
        } else {
            Vec3::Z * 70.0 * 0.03 + Vec3::X * (f - 70) as f32 * 0.03
        }
    };
    let (mut app, root) = animate_look(look, 1, path);
    let hair = app
        .world()
        .get::<Rig>(root)
        .unwrap()
        .drapes
        .iter()
        .find(|(_, kind)| *kind == Drape::Hair)
        .unwrap()
        .0;
    let mut previous = Quat::IDENTITY;
    let (mut walking, mut turning, mut jump) = (0.0f32, 0.0f32, 0.0f32);
    for frame in 1..140 {
        app.world_mut()
            .get_mut::<Transform>(root)
            .unwrap()
            .translation = path(frame);
        app.update();
        let rotation = app.world().get::<Transform>(hair).unwrap().rotation;
        if frame > 1 {
            jump = jump.max(rotation.angle_between(previous));
        }
        previous = rotation;
        let swing = rotation.angle_between(Quat::IDENTITY);
        if (40..70).contains(&frame) {
            walking = walking.max(swing);
        } else if (70..100).contains(&frame) {
            turning = turning.max(swing);
        }
    }
    assert!(walking > 0.06, "her hair trails as she walks: {walking}");
    assert!(
        turning > walking,
        "and swings out through a turn: {turning} {walking}"
    );
    assert!(jump < 0.03, "and never jumps between frames: {jump}");
    // Cloth on the same walk and turn eases into its swing just as smoothly.
    let (mut app, root) = animate_along(CreatureModel::Human, 1, path);
    let drapes = app.world().get::<Rig>(root).unwrap().drapes.clone();
    let mut previous: Vec<Quat> = vec![Quat::IDENTITY; drapes.len()];
    for frame in 1..140 {
        app.world_mut()
            .get_mut::<Transform>(root)
            .unwrap()
            .translation = path(frame);
        app.update();
        for (k, &(e, kind)) in drapes.iter().enumerate() {
            let rotation = app.world().get::<Transform>(e).unwrap().rotation;
            if frame > 1 {
                let jump = rotation.angle_between(previous[k]);
                assert!(jump < 0.04, "{kind:?} jumps {jump} at frame {frame}");
            }
            previous[k] = rotation;
        }
    }
}

fn assert_joint_pigment(look: &Look, joint: J, color: Vec3) {
    let linear = Color::srgb(color.x, color.y, color.z).to_linear();
    let expected = Vec3::new(linear.red, linear.green, linear.blue).normalize();
    let (world, rig, _, meshes) = spawn_one(look);
    let mut stack = vec![rig.joint(joint).unwrap()];
    let mut colors = Vec::new();
    while let Some(entity) = stack.pop() {
        if let Some(mesh) = world.get::<Mesh3d>(entity).and_then(|m| meshes.get(&m.0)) {
            if let Some(bevy::mesh::VertexAttributeValues::Float32x4(values)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            {
                colors.extend(values.iter().map(|c| Vec3::new(c[0], c[1], c[2])));
            }
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    assert!(colors.len() > 100, "{joint:?}: no meaningful mesh witness");
    let matching = colors
        .iter()
        .filter(|c| c.normalize().distance(expected) < 0.0001)
        .count();
    assert!(
        matching > 100,
        "{joint:?}: expected pigment {color:?}, found {matching} vertices"
    );
}

#[test]
fn transferred_bare_surfaces_use_the_recipient_skin_without_recoloring_cloth() {
    let mut donor = Look::with_choice(
        CreatureModel::Nymph,
        42,
        Some(Variant {
            woman: true,
            hair: 4,
            ..default()
        }),
    );
    donor.skin = Vec3::new(0.1, 0.65, 0.2);
    let mut recipient = Look::with_choice(
        CreatureModel::Human,
        91,
        Some(Variant {
            woman: true,
            hair: 4,
            ..default()
        }),
    );
    recipient.skin = Vec3::new(0.72, 0.35, 0.23);
    recipient.outfit = Some(outfit::Outfit::native(&donor));
    for joint in [J::HandL, J::LegL, J::FootL] {
        assert_joint_pigment(&recipient, joint, recipient.skin);
    }
    // The same numeric donor pigment can be authored cloth. It must stay fixed.
    recipient.outfit.as_mut().unwrap().legs = outfit::Legs::Trousers(donor.skin);
    assert_joint_pigment(&recipient, J::LegL, donor.skin);
    let mut equipment = Equipment::default();
    equipment.select("boots").unwrap();
    let restored = recipient.equipped(equipment).equipped(Equipment::default());
    assert_joint_pigment(&restored, J::FootL, restored.skin);
}

#[test]
fn copied_native_boots_keep_wearer_skin_and_fixed_leather_distinct() {
    let assert_foot = |look: &Look, expected: Vec3| {
        let mut reference = look.clone();
        let mut recipe = outfit::Composition::resolve(look).outfit;
        let outfit::Feet::Boots(ref mut boots) = recipe.feet else {
            panic!("boot witness")
        };
        boots.color = outfit::Pigment::Fixed(expected);
        reference.outfit = Some(recipe);
        // The fixed-color reference uses the same actual geometry, not a guessed
        // vertex quota; rounded footwear shades many vertices independently.
        reference.equipment = Equipment::default();
        let actual = joint_surface_samples(look, J::FootL);
        let expected = joint_surface_samples(&reference, J::FootL);
        assert!(actual.len() > 100 && expected.len() > 100);
        let actual = surface_signature(actual);
        assert_eq!(actual, surface_signature(expected));
        let outfit::Feet::Boots(ref mut boots) = reference.outfit.as_mut().unwrap().feet else {
            panic!("boot negative control")
        };
        boots.color = outfit::Pigment::Fixed(Vec3::new(0.02, 0.03, 0.94));
        assert_ne!(
            actual,
            surface_signature(joint_surface_samples(&reference, J::FootL)),
            "the foot witness must detect an unrelated fixed color"
        );
    };
    for (model, shade) in [
        (CreatureModel::Zombie, 0.8),
        (CreatureModel::Guardian, 0.85),
        (CreatureModel::Yeti, 1.0),
    ] {
        let mut donor = Look::of(model, 42);
        donor.skin = Vec3::new(0.1, 0.65, 0.2);
        let mut wearer = Look::of(CreatureModel::Human, 91);
        wearer.skin = Vec3::new(0.72, 0.35, 0.23);
        wearer.outfit = Some(outfit::Outfit::native(&donor));
        assert_foot(&wearer, wearer.skin * shade);
        let mut gear = Equipment::default();
        gear.select("boots").unwrap();
        let covered = wearer.clone().equipped(gear);
        assert_eq!(
            outfit::Composition::resolve(&covered)
                .outfit
                .boot(covered.skin),
            LEATHER * 0.75
        );
        let restored = covered.equipped(Equipment::default());
        assert_foot(&restored, restored.skin * shade);
        let outfit::Feet::Boots(ref mut boots) = wearer.outfit.as_mut().unwrap().feet else {
            panic!("native boot recipe")
        };
        boots.color = outfit::Pigment::Fixed(donor.skin * shade);
        assert_foot(&wearer, donor.skin * shade);
    }
}

#[test]
fn custom_belt_hardware_follows_its_band_frame_across_recipes() {
    let pigment = Vec3::new(0.11, 0.91, 0.67);
    let linear = Color::srgb(pigment.x, pigment.y, pigment.z).to_linear();
    let tag = Vec3::new(linear.red, linear.green, linear.blue).normalize();
    let count = |look: &Look, joint| {
        joint_surface_samples(look, joint)
            .iter()
            .filter(|(_, c)| c.normalize().distance(tag) < 0.0001)
            .count()
    };
    for model in [CreatureModel::Human, CreatureModel::Orc] {
        let look = Look::with_choice(
            model,
            42,
            Some(Variant {
                woman: true,
                build: 2,
                ..default()
            }),
        );
        for fitted in [false, true] {
            for belt in [false, true] {
                let mut dressed = look.clone().dressed(Wardrobe::Commoner);
                let mut recipe = if fitted {
                    outfit::Outfit::native(&Look::with_choice(CreatureModel::Mage, 42, None))
                } else {
                    outfit::Outfit::worn(&dressed)
                };
                assert_eq!(recipe.robe.is_some(), fitted);
                recipe.belt = belt;
                recipe.details.hip = Some(outfit::HipDecoration::BucklePouch {
                    metal: pigment,
                    pouch: LEATHER,
                });
                dressed.outfit = Some(recipe);
                let (owner, other) = if fitted {
                    (J::Hips, J::Torso)
                } else {
                    (J::Torso, J::Hips)
                };
                assert!(
                    count(&dressed, owner) > 24,
                    "custom hardware survives on belt owner"
                );
                assert_eq!(
                    count(&dressed, other),
                    0,
                    "hardware must not attach to another moving joint"
                );
            }
        }
    }
}

#[test]
fn custom_belt_hardware_replaces_the_default_buckle() {
    let look = Look::with_choice(CreatureModel::Leprechaun, 42, None);
    let color = Color::srgb(0.74, 0.5, 0.26).to_linear();
    let default_buckle = Vec3::new(color.red, color.green, color.blue).normalize();
    let count = |look: &Look| {
        let points = joint_surface_samples(look, J::Torso);
        assert!(points.len() > 100);
        points
            .iter()
            .filter(|(_, c)| c.normalize().distance(default_buckle) < 0.0001)
            .count()
    };
    let mut plain = look.clone();
    let mut recipe = outfit::Outfit::native(&look);
    recipe.details.hip = None;
    plain.outfit = Some(recipe);
    assert!(
        count(&plain) > 12,
        "positive control must contain ordinary belt hardware"
    );
    assert_eq!(
        count(&look),
        0,
        "custom buckle must replace rather than overlap default hardware"
    );
}

#[test]
fn closed_troll_boots_have_no_detached_claws_below_the_sole() {
    let mut boots = Equipment::default();
    boots.select("boots").unwrap();
    let look = Look::of(CreatureModel::Troll, 42).equipped(boots);
    let points = joint_surface_samples(&look, J::FootL);
    assert!(points.len() > 100);
    let lowest = points
        .iter()
        .map(|(p, _)| p.y)
        .fold(f32::INFINITY, f32::min);
    assert!(
        lowest > -0.12,
        "closed boot has detached anatomy below its sole: {lowest}"
    );
}

#[test]
fn toe_claws_follow_resolved_foot_coverage_and_restore_on_removal() {
    let linear = Color::srgb(BONE.x, BONE.y, BONE.z).to_linear();
    let bone = Vec3::new(linear.red, linear.green, linear.blue).normalize();
    let samples = |look: &Look| {
        let points = joint_surface_samples(look, J::FootL);
        assert!(points.len() > 100);
        assert!(points.iter().all(|(p, _)| p.is_finite() && p.y > -0.12));
        let claws: Vec<_> = points
            .iter()
            .filter(|(_, c)| c.normalize().distance(bone) < 0.001)
            .map(|(p, _)| *p)
            .collect();
        (surface_signature(points), claws)
    };
    for woman in [false, true] {
        for build in [0, 2] {
            let native = Look::with_choice(
                CreatureModel::Troll,
                42,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let (original, claws) = samples(&native);
            assert!(
                claws.len() >= 12,
                "bare Troll must retain visible claw geometry"
            );
            for name in ["boots", "combat-boots"] {
                let mut gear = Equipment::default();
                gear.select(name).unwrap();
                let dressed = native.clone().equipped(gear);
                assert!(
                    samples(&dressed).1.is_empty(),
                    "{name}: closed footwear covers claws"
                );
                assert_eq!(samples(&dressed.equipped(Equipment::default())).0, original);
            }
            assert!(samples(&native.clone().dressed(Wardrobe::Ranger))
                .1
                .is_empty());
            for sandal in [false, true] {
                let mut look = native.clone();
                let mut recipe = outfit::Outfit::native(&look);
                recipe.feet = outfit::Feet::Shoes(outfit::Shoes {
                    color: Vec3::new(0.03, 0.08, 0.7),
                    heel: woman,
                    sandal,
                    straps: 0.0,
                });
                look.outfit = Some(recipe);
                let (_, claws) = samples(&look);
                if sandal {
                    assert!(claws.len() >= 12, "sandals retain exposed toe anatomy");
                    // All three claw lanes must survive the surface query, not
                    // merely a left/right pair after a missed centre ray.
                    let lowest = claws.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
                    let lanes: std::collections::BTreeSet<_> = claws
                        .iter()
                        .filter(|p| (p.y - lowest).abs() < 0.00001)
                        .map(|p| (p.x * 10000.0).round() as i32)
                        .collect();
                    assert_eq!(lanes.len(), 3, "each exposed toe needs its fitted claw");
                    assert!(lanes.contains(&0));
                    assert!(
                        claws.iter().all(|p| p.z > 0.10),
                        "claws belong at the emitted toe front"
                    );
                } else {
                    assert!(claws.is_empty(), "closed shoes cover claws");
                }
            }
        }
    }
}

#[test]
fn copied_native_neck_cut_preserves_torso_and_waist_consumers() {
    let sample = |look: &Look| {
        let (world, rig, _, meshes) = spawn_one(look);
        [J::Hips, J::Torso].map(|joint| {
            let points = joint_surface_samples_in(&world, &rig, &meshes, joint, true);
            assert!(points.len() > 100);
            surface_signature(points)
        })
    };
    for model in [
        CreatureModel::Orc,
        CreatureModel::Zombie,
        CreatureModel::Hobgoblin,
        CreatureModel::Sentinel,
        CreatureModel::Troll,
    ] {
        for woman in [false, true] {
            for build in [0, 2] {
                for names in [
                    vec![],
                    vec!["breastplate"],
                    vec!["hawaiian-shirt", "chain-mail"],
                ] {
                    let mut native = Look::with_choice(
                        model,
                        42,
                        Some(Variant {
                            woman,
                            build,
                            hair: 0,
                            ..default()
                        }),
                    );
                    let mut gear = Equipment::default();
                    for name in &names {
                        gear.select(name).unwrap();
                    }
                    native = native.equipped(gear);
                    let mut copied = native.clone();
                    copied.outfit = Some(outfit::Outfit::native(&native));
                    assert_eq!(sample(&copied), sample(&native),
                        "{model:?}, woman={woman}, build={build}, gear={names:?}: native and explicit cut consumers");
                }
            }
        }
    }
}

#[test]
fn tunic_tatters_are_cut_into_the_existing_cloth_instead_of_riding_the_hips() {
    let donor = Look::of(CreatureModel::Zombie, 42);
    let detail = outfit::Outfit::native(&donor).details.hip;
    let sample = |look: &Look| {
        let (world, rig, _, meshes) = spawn_one(look);
        assert_eq!(rig.skirt_layers.len(), 1, "one continuous tunic drape");
        (
            points_under(&world, &meshes, rig.skirt_layers[0]),
            surface_signature(joint_surface_samples_in(
                &world,
                &rig,
                &meshes,
                J::Hips,
                false,
            )),
            world.entities().len(),
            rig.drapes.len(),
        )
    };
    for (model, woman, build) in [
        (CreatureModel::Zombie, false, 0),
        (CreatureModel::Zombie, true, 2),
        (CreatureModel::Human, true, 0),
        (CreatureModel::Orc, false, 2),
    ] {
        let mut recipient = Look::with_choice(
            model,
            42,
            Some(Variant {
                woman,
                build,
                ..default()
            }),
        );
        let mut recipe = if model == CreatureModel::Zombie {
            outfit::Outfit::native(&recipient)
        } else {
            outfit::Outfit::from_wardrobe(Wardrobe::Commoner, &recipient)
        };
        recipe.details.hip = detail;
        recipient.outfit = Some(recipe);
        for shirt in [None, Some("hawaiian-shirt")] {
            let mut gear = Equipment::default();
            if let Some(shirt) = shirt {
                gear.select(shirt).unwrap();
            }
            let dressed = recipient.clone().equipped(gear);
            let (with, hips, entities, drapes) = sample(&dressed);
            let mut removed = dressed.clone();
            removed.outfit.as_mut().unwrap().details.hip = None;
            let (without, base_hips, base_entities, base_drapes) = sample(&removed);
            assert!(with.len() > 100 && without.len() > 100);
            assert!(
                with != without,
                "the torn shape must be in the moving cloth"
            );
            assert_eq!(hips, base_hips, "no rigid scraps attached to the pelvis");
            assert_eq!((entities, drapes), (base_entities, base_drapes));
            let resolved = outfit::Composition::resolve(&dressed).outfit;
            let skirt = resolved.skirt.unwrap();
            assert!(matches!(skirt.hem, outfit::Hem::Points { count: 5, .. }));
            assert_eq!(skirt.color, resolved.tunic * 0.7);
            let mut copied = dressed.clone().equipped(Equipment::default());
            copied.outfit = Some(resolved);
            assert_eq!(with, sample(&copied).0, "resolved cloth replays as-is");
            assert_eq!(
                recipient.outfit.unwrap(),
                recipe,
                "base recipe is immutable"
            );
        }
    }
}

#[test]
fn native_accessories_survive_explicit_recipe_copy() {
    fn attached_points(look: &Look) -> Vec<Vec<Vec3>> {
        let (world, rig, _, meshes) = spawn_one(look);
        let mut result = Vec::new();
        for joint in [J::Hips, J::ArmL, J::ArmR, J::ForeL, J::ForeR] {
            let parent = rig.joint(joint).unwrap();
            for child in world.get::<Children>(parent).unwrap().iter() {
                // Separately attached garments, not the body mesh or child joints.
                if world.get::<Mesh3d>(child).is_none() && !rig.joints.contains(&Some(child)) {
                    result.push(points_under(&world, &meshes, child));
                }
            }
        }
        result
    }
    for model in [
        CreatureModel::Orc,
        CreatureModel::Troll,
        CreatureModel::Leprechaun,
        CreatureModel::Nymph,
        CreatureModel::Medusa,
        CreatureModel::Phantom,
        CreatureModel::Wraith,
    ] {
        let native = Look::with_choice(
            model,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let original = attached_points(&native);
        assert!(original.iter().any(|p| !p.is_empty()));
        let mut copied = native.clone();
        copied.outfit = Some(outfit::Outfit::native(&native));
        let actual = attached_points(&copied);
        assert_eq!(
            actual.len(),
            original.len(),
            "{model:?}: copied recipe lost attached garments"
        );
        let mut recipient = Look::with_choice(
            CreatureModel::Human,
            91,
            Some(Variant {
                woman: true,
                build: 2,
                shade: 3,
                ..default()
            }),
        );
        recipient.outfit = copied.outfit;
        let transferred = attached_points(&recipient);
        assert_eq!(
            transferred.len(),
            original.len(),
            "{model:?}: transfer lost attachments"
        );
        assert!(transferred.iter().flatten().all(|p| p.is_finite()));
        for (a, b) in actual.iter().zip(&original) {
            assert_eq!(
                a.len(),
                b.len(),
                "{model:?}: copied garment topology changed"
            );
            assert!(
                a.iter().zip(b).all(|(a, b)| a.distance(*b) < 0.00001),
                "{model:?}: copied garment placement changed"
            );
        }
    }
    // Details from three recipes coexist on one wearer and can be removed
    // independently without losing the other attachments.
    let mut mixed = Look::with_choice(
        CreatureModel::Human,
        71,
        Some(Variant {
            woman: true,
            hair: 4,
            ..default()
        }),
    );
    let mut recipe = outfit::Outfit::from_wardrobe(Wardrobe::Commoner, &mixed);
    mixed.outfit = Some(recipe);
    let base_count = attached_points(&mixed).len();
    let details = |model| outfit::Outfit::native(&Look::of(model, 42)).details;
    recipe.details.hip = details(CreatureModel::Nymph).hip;
    recipe.details.shoulder_discs = details(CreatureModel::Medusa).shoulder_discs;
    recipe.details.sleeve_tatters = details(CreatureModel::Phantom).sleeve_tatters;
    for (hip, shoulders, sleeves, added) in [
        (true, true, true, 5),
        (false, true, true, 4),
        (true, false, true, 3),
        (true, true, false, 3),
    ] {
        let mut selected = recipe;
        if !hip {
            selected.details.hip = None;
        }
        if !shoulders {
            selected.details.shoulder_discs = None;
        }
        if !sleeves {
            selected.details.sleeve_tatters = None;
        }
        mixed.outfit = Some(selected);
        assert_eq!(attached_points(&mixed).len(), base_count + added);
    }
}

#[test]
fn explicit_recipe_changes_do_not_alias_in_a_shared_model_cache() {
    let mut materials = Assets::<StandardMaterial>::default();
    let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
    let mut meshes = Assets::<Mesh>::default();
    let mut world = World::new();
    let base = Look::with_choice(
        CreatureModel::Nymph,
        2,
        Some(Variant {
            woman: true,
            ..default()
        }),
    );
    let mut first = base.clone();
    first.outfit = Some(outfit::Outfit::from_wardrobe(Wardrobe::Commoner, &base));
    let mut second = first.clone();
    second.outfit.as_mut().unwrap().tunic = Vec3::new(0.8, 0.05, 0.6);
    assert_eq!(
        first.key, second.key,
        "exercise raw recipe overrides, not catalog IDs"
    );
    let mut draw = |look: &Look| {
        let parent = world.spawn(Transform::default()).id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let rig = spawn(
            &mut Commands::new(&mut queue, &world),
            &mut library,
            &mut meshes,
            parent,
            look,
        );
        queue.apply(&mut world);
        let handles = |joint| -> Vec<AssetId<Mesh>> {
            world
                .get::<Children>(rig.joint(joint).unwrap())
                .into_iter()
                .flat_map(|children| children.iter())
                .filter_map(|child| world.get::<Mesh3d>(child).map(|m| m.0.id()))
                .collect()
        };
        let torso = handles(J::Torso);
        let colors: Vec<[f32; 4]> = torso
            .iter()
            .flat_map(|id| {
                match meshes
                    .get(*id)
                    .unwrap()
                    .attribute(Mesh::ATTRIBUTE_COLOR)
                    .unwrap()
                {
                    bevy::mesh::VertexAttributeValues::Float32x4(values) => values.clone(),
                    _ => panic!("garment colors"),
                }
            })
            .collect();
        (
            torso,
            handles(J::Head),
            rig.hair.as_ref().map(super::hair_contact::source_meshes),
            colors,
        )
    };
    let original = draw(&base);
    let a = draw(&first);
    let b = draw(&second);
    assert!(!a.0.is_empty() && !a.3.is_empty());
    assert_ne!(
        a.0, b.0,
        "different authored recipes reused the same torso mesh"
    );
    assert_ne!(
        a.3, b.3,
        "cached pixels would retain the previous garment pigment"
    );
    assert_eq!(a.1, b.1, "unchanged heads should still share geometry");
    assert!(a.2.is_some(), "fixture must exercise reusable hair sources");
    assert_eq!(a.2, b.2, "unchanged hair sources should still be shared");
    assert_eq!(
        draw(&first),
        a,
        "repeat selection must reuse its own composition"
    );
    assert_eq!(
        draw(&base),
        original,
        "native restoration must reuse its original geometry"
    );
}

#[test]
fn warm_spawn_does_not_publish_modifications_to_existing_meshes() {
    use bevy::asset::{AssetEvent, AssetPlugin};
    let look = Look::with_choice(
        CreatureModel::Nymph,
        2,
        Some(Variant {
            woman: true,
            ..default()
        }),
    )
    .dressed(Wardrobe::RoyalPrincess);
    let (_, cold_rig, mut library, meshes) = spawn_one(&look);
    assert!(cold_rig.hair.is_some(), "exercise fitting of hanging hair");
    let existing: std::collections::HashSet<_> = meshes.iter().map(|(id, _)| id).collect();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>();
    app.insert_resource(meshes);
    app.update();
    app.world_mut()
        .resource_mut::<Messages<AssetEvent<Mesh>>>()
        .clear();
    // Positive witness: the observer must detect a real mesh mutation.
    let handle = app
        .world_mut()
        .resource_mut::<Assets<Mesh>>()
        .add(Mesh::from(Cuboid::default()));
    app.update();
    app.world_mut()
        .resource_mut::<Messages<AssetEvent<Mesh>>>()
        .clear();
    app.world_mut()
        .resource_mut::<Assets<Mesh>>()
        .get_mut(&handle)
        .unwrap()
        .insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0_f32, 0.0, 0.0]]);
    app.update();
    assert!(app
        .world_mut()
        .resource_mut::<Messages<AssetEvent<Mesh>>>()
        .drain()
        .any(|e| matches!(e, AssetEvent::Modified { id } if id == handle.id())));
    let parent = app.world_mut().spawn(Transform::default()).id();
    let mut queue = bevy::ecs::world::CommandQueue::default();
    app.world_mut()
        .resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            let rig = spawn(
                &mut Commands::new(&mut queue, world),
                &mut library,
                &mut meshes,
                parent,
                &look,
            );
            assert!(rig.hair.is_some());
        });
    queue.apply(app.world_mut());
    app.update();
    let events: Vec<_> = app
        .world_mut()
        .resource_mut::<Messages<AssetEvent<Mesh>>>()
        .drain()
        .collect();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AssetEvent::Added { id } if !existing.contains(id))),
        "deforming instances still allocate their private meshes"
    );
    let modified: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, AssetEvent::Modified { id } if existing.contains(id)))
        .collect();
    assert!(
        modified.is_empty(),
        "warm composition must not trigger render re-extraction of existing meshes: {modified:?}"
    );
}

#[test]
fn redressing_reuses_the_head_and_hair_the_outfit_leaves_alone() {
    // Changing clothes rebuilds only what they shape: outfits that leave
    // the head bare share its face and hair, and a helm gets its own head.
    let mut materials = Assets::<StandardMaterial>::default();
    let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
    let mut meshes = Assets::<Mesh>::default();
    let mut world = World::new();
    let base = Look::with_choice(
        CreatureModel::Nymph,
        2,
        Some(Variant {
            woman: true,
            ..Default::default()
        }),
    );
    let mut current = base;
    let mut dress = |wardrobe: Wardrobe| {
        current = current.clone().dressed(wardrobe);
        let parent = world.spawn(Transform::default()).id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let rig = spawn(
            &mut Commands::new(&mut queue, &world),
            &mut library,
            &mut meshes,
            parent,
            &current,
        );
        queue.apply(&mut world);
        let meshes_of = |e: Entity| -> Vec<AssetId<Mesh>> {
            world
                .get::<Children>(e)
                .into_iter()
                .flat_map(|children| children.iter())
                .filter_map(|child| world.get::<Mesh3d>(child).map(|m| m.0.id()))
                .collect()
        };
        // Mutable contact meshes belong to each wearer; redressing reuses
        // their immutable source geometry. Instance isolation is covered by
        // wearers_keep_independent_contact_meshes_and_cached_sources.
        let hair = rig.hair.as_ref().map(super::hair_contact::source_meshes);
        (
            meshes_of(rig.joint(J::Head).unwrap()),
            hair,
            meshes_of(rig.joint(J::Torso).unwrap()),
        )
    };
    let native = dress(Wardrobe::Native);
    let commoner = dress(Wardrobe::Commoner);
    let courtier = dress(Wardrobe::Courtier);
    let knight = dress(Wardrobe::Knight);
    assert_eq!(
        commoner.0, courtier.0,
        "a bare head is shared between outfits"
    );
    assert_eq!(commoner.1, courtier.1, "and so is her hanging hair");
    assert!(commoner.1.is_some());
    assert_ne!(commoner.2, courtier.2, "while the clothes are their own");
    assert_ne!(commoner.0, knight.0, "a helm makes its own head");
    assert_eq!(
        commoner,
        dress(Wardrobe::Commoner),
        "returning to an outfit reuses its complete model, head and hair"
    );
    assert_eq!(
        native,
        dress(Wardrobe::Native),
        "native clothing is restored"
    );
    assert_eq!(
        native,
        dress(Wardrobe::Native),
        "native selection is idempotent"
    );
}

/// Sample chest-surface vertices with a particular authored pigment, in the
/// wearer's unscaled torso space rather than at a camera-dependent pixel.
fn chest_pigment_points(
    look: &Look,
    color: Vec3,
    region: impl Fn(Vec3) -> bool,
) -> (usize, Vec<Vec3>) {
    use bevy::mesh::VertexAttributeValues;
    let (world, rig, _, meshes) = spawn_one(look);
    let torso = rig.joint(J::Torso).unwrap();
    let scale = anatomy::storybook_part(Plan::Biped, J::Torso);
    let linear = Color::srgb(color.x, color.y, color.z).to_linear();
    let expected = Vec3::new(linear.red, linear.green, linear.blue).normalize_or_zero();
    let (mut sampled, mut matched) = (0, Vec::new());
    for child in world.get::<Children>(torso).unwrap().iter() {
        let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            continue;
        };
        let transform = world.get::<Transform>(child).unwrap().compute_affine();
        for (position, pigment) in positions.iter().zip(colors) {
            let at = transform.transform_point3(Vec3::from(*position)) / scale;
            if region(at) {
                sampled += 1;
                if Vec3::new(pigment[0], pigment[1], pigment[2])
                    .normalize_or_zero()
                    .distance(expected)
                    < 0.001
                {
                    matched.push(at);
                }
            }
        }
    }
    (sampled, matched)
}

fn chest_color_count(look: &Look, color: Vec3, region: impl Fn(Vec3) -> bool) -> (usize, usize) {
    let (sampled, points) = chest_pigment_points(look, color, region);
    (sampled, points.len())
}

#[test]
fn native_torso_ornaments_remain_with_the_native_costume() {
    for model in TORSO_COSTUME_MODELS {
        for woman in [false, true] {
            let (look, pigment, low, high) = torso_costume_witness(model, woman);
            let (sampled, ornament) = chest_color_count(&look, pigment, |at| {
                at.x.abs() < 0.15 && at.z > 0.0 && (low..high).contains(&at.y)
            });
            assert!(
                sampled > 0 && ornament > 0,
                "{model:?} woman {woman}: preserve the native torso ornament"
            );
        }
    }
}

#[test]
fn replacement_tunics_do_not_inherit_native_torso_ornaments() {
    let mut inherited = Vec::new();
    for model in TORSO_COSTUME_MODELS {
        for woman in [false, true] {
            let (look, pigment, low, high) = torso_costume_witness(model, woman);
            let look = look.dressed(Wardrobe::Commoner);
            let (sampled, ornament) = chest_color_count(&look, pigment, |at| {
                at.x.abs() < 0.15 && at.z > 0.0 && (low..high).contains(&at.y)
            });
            assert!(sampled > 0, "{model:?}: sample the replacement torso");
            if ornament > 0 {
                inherited.push((model, woman, ornament));
            }
        }
    }
    assert!(
        inherited.is_empty(),
        "replacement tunics inherit native harness, stock, bodice jewelry or sash vertices: {inherited:?}"
    );
}

const TORSO_COSTUME_MODELS: [CreatureModel; 8] = [
    CreatureModel::Fairy,
    CreatureModel::Orc,
    CreatureModel::Troll,
    CreatureModel::Leprechaun,
    CreatureModel::Nymph,
    CreatureModel::Medusa,
    CreatureModel::Phantom,
    CreatureModel::Wraith,
];

#[test]
fn torso_ornament_recipes_transfer_to_an_unrelated_wearer_and_can_be_removed() {
    use outfit::TorsoOrnament;
    let base = Look::with_choice(
        CreatureModel::Human,
        2,
        Some(Variant {
            woman: true,
            ..default()
        }),
    )
    .dressed(Wardrobe::Commoner);
    assert_eq!(base.style, Style::Hero);
    let bare = joint_surface_samples(&base, J::Torso);
    let bare_signature = surface_signature(bare.clone());
    let count = |samples: &[(Vec3, Vec3)], pigment: Vec3, low: f32, high: f32| {
        let linear = Color::srgb(pigment.x, pigment.y, pigment.z).to_linear();
        let expected = Vec3::new(linear.red, linear.green, linear.blue).normalize_or_zero();
        samples
            .iter()
            .filter(|(at, color)| {
                at.x.abs() < 0.2
                    && at.z > 0.0
                    && (low..high).contains(&at.y)
                    && color.normalize_or_zero().distance(expected) < 0.001
            })
            .count()
    };
    for source in TORSO_COSTUME_MODELS {
        let (native, pigment, low, high) = torso_costume_witness(source, true);
        let recipe = outfit::Outfit::worn(&native)
            .torso_ornament
            .expect("the native costume owns its torso ornament");
        let mut transferred = base.clone();
        transferred.outfit.as_mut().unwrap().torso_ornament = Some(recipe);
        let worn = joint_surface_samples(&transferred, J::Torso);
        assert_eq!(count(&bare, pigment, low, high), 0);
        assert!(
            count(&worn, pigment, low, high) > 0,
            "{source:?}: the copied ornament is emitted on an ordinary Human body"
        );
        // The two optional assemblies must also travel with their recipes,
        // rather than testing the new wearer's native species.
        let optional = match recipe {
            TorsoOrnament::Harness {
                strap,
                ring,
                shoulder_straps: Some(color),
            } => Some((
                TorsoOrnament::Harness {
                    strap,
                    ring,
                    shoulder_straps: None,
                },
                color,
                0.51,
                0.57,
            )),
            TorsoOrnament::KnottedSash {
                sash,
                scarf: Some(color),
            } => Some((
                TorsoOrnament::KnottedSash { sash, scarf: None },
                color,
                0.2,
                0.4,
            )),
            _ => None,
        };
        if let Some((without, color, low, high)) = optional {
            assert!(
                count(&worn, color, low, high) > 0,
                "{source:?} optional trim"
            );
            transferred.outfit.as_mut().unwrap().torso_ornament = Some(without);
            let omitted = joint_surface_samples(&transferred, J::Torso);
            assert_eq!(
                count(&omitted, color, low, high),
                0,
                "{source:?}: clearing the optional assembly removes its mesh"
            );
        }
        transferred.outfit.as_mut().unwrap().torso_ornament = None;
        assert!(
            surface_signature(joint_surface_samples(&transferred, J::Torso)) == bare_signature,
            "{source:?}: removing the ornament restores the unadorned torso mesh"
        );
    }
}

fn torso_costume_witness(model: CreatureModel, woman: bool) -> (Look, Vec3, f32, f32) {
    let mut look = Look::with_choice(model, 2, Some(Variant { woman, ..default() }));
    // Distinct pigments isolate the ornament from skin, its native tunic,
    // and the replacement Commoner tunic, including translucent phantoms.
    look.skin = Vec3::new(0.0, 0.0, 0.7);
    look.cloth = Vec3::new(0.7, 0.0, 0.0);
    look.trim = Vec3::new(0.0, 0.7, 0.0);
    let (pigment, low, high) = match model {
        CreatureModel::Orc | CreatureModel::Troll => {
            (Vec3::new(0.82, 0.58, 0.26), 0.27, 0.35) // Harness ring.
        }
        CreatureModel::Leprechaun => (GILT, 0.1, 0.34), // Waistcoat buttons.
        CreatureModel::Nymph => (look.trim, 0.07, 0.13), // Leaf-bodice pin.
        CreatureModel::Fairy => (look.trim, 0.10, 0.275), // Sewn vine scrolls.
        CreatureModel::Medusa => (look.trim, 0.035, 0.11), // Gilt waist disc.
        CreatureModel::Phantom => (LEATHER * 0.7, 0.025, 0.065), // Knotted sash.
        CreatureModel::Wraith => (look.trim, 0.025, 0.065), // Knotted sash.
        _ => panic!("a native torso costume witness is required"),
    };
    (look, pigment, low, high)
}

/// Direct mesh vertices on one joint, excluding separate drapes, limbs and
/// body features. Positions include the mesh's actual Storybook transform.
fn joint_surface_samples(look: &Look, joint: J) -> Vec<(Vec3, Vec3)> {
    joint_surface_samples_with_drapes(look, joint, true)
}

fn joint_surface_samples_with_drapes(
    look: &Look,
    joint: J,
    include_drapes: bool,
) -> Vec<(Vec3, Vec3)> {
    let (world, rig, _, meshes) = spawn_one(look);
    joint_surface_samples_in(&world, &rig, &meshes, joint, include_drapes)
}

fn joint_surface_samples_in(
    world: &World,
    rig: &Rig,
    meshes: &Assets<Mesh>,
    joint: J,
    include_drapes: bool,
) -> Vec<(Vec3, Vec3)> {
    use bevy::mesh::VertexAttributeValues;
    let mut samples = Vec::new();
    for child in world
        .get::<Children>(rig.joint(joint).unwrap())
        .unwrap()
        .iter()
    {
        if !include_drapes && rig.drapes.iter().any(|(entity, _)| *entity == child) {
            continue;
        }
        let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("joint positions")
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("joint pigments")
        };
        let transform = world.get::<Transform>(child).unwrap().compute_affine();
        samples.extend(positions.iter().zip(colors).map(|(at, color)| {
            (
                transform.transform_point3(Vec3::from(*at)),
                Vec3::new(color[0], color[1], color[2]),
            )
        }));
    }
    samples
}

fn surface_signature(samples: impl IntoIterator<Item = (Vec3, Vec3)>) -> BTreeSet<[i32; 6]> {
    samples
        .into_iter()
        .map(|(at, pigment)| {
            [at.x, at.y, at.z, pigment.x, pigment.y, pigment.z]
                .map(|v| (v * 1_000_000.0).round() as i32)
        })
        .collect()
}

#[test]
fn hip_pouches_belong_to_the_selected_outfit() {
    for (model, equivalent_style) in [
        (CreatureModel::Human, Style::Common),
        (CreatureModel::Scout, Style::Zombie),
    ] {
        for woman in [false, true] {
            let base = Look::with_choice(model, 2, Some(Variant { woman, ..default() }));
            let native = joint_surface_samples(&base, J::Hips);
            let leather = Color::srgb(LEATHER.x, LEATHER.y, LEATHER.z).to_linear();
            let leather = Vec3::new(leather.red, leather.green, leather.blue);
            assert!(
                native.iter().any(|(at, pigment)| {
                    at.x > 0.08 && at.y < 0.035 && at.z > 0.02 && pigment.distance(leather) < 1e-6
                }),
                "{model:?}: preserve the native belt pouch"
            );
            let mut equivalent = base.clone();
            equivalent.style = equivalent_style;
            let left_body = anatomy::HumanoidBody::resolve(&base);
            let right_body = anatomy::HumanoidBody::resolve(&equivalent);
            assert_eq!(left_body.pelvis_radii(), right_body.pelvis_radii());
            for wardrobe in [
                Wardrobe::Commoner,
                Wardrobe::Ranger,
                Wardrobe::Knight,
                Wardrobe::Courtier,
            ] {
                let left = surface_signature(joint_surface_samples(
                    &base.clone().dressed(wardrobe),
                    J::Hips,
                ));
                let right = surface_signature(joint_surface_samples(
                    &equivalent.clone().dressed(wardrobe),
                    J::Hips,
                ));
                assert!(!left.is_empty() && !right.is_empty());
                assert!(
                    left == right,
                    "{model:?} woman {woman} {wardrobe:?}: equivalent hips wearing one outfit must carry the same pouch choices"
                );
            }
        }
    }
}

#[test]
fn ranger_outfits_carry_their_pouch_on_other_body_families() {
    for model in [CreatureModel::Orc, CreatureModel::Nymph] {
        for woman in [false, true] {
            let look = Look::with_choice(model, 2, Some(Variant { woman, ..default() }))
                .dressed(Wardrobe::Ranger);
            let pouch = outfit::Outfit::worn(&look)
                .pouch
                .expect("Ranger includes its belt pouch");
            let color = Color::srgb(pouch.color.x, pouch.color.y, pouch.color.z).to_linear();
            let expected = Vec3::new(color.red, color.green, color.blue);
            assert!(
                joint_surface_samples(&look, J::Hips)
                    .iter()
                    .any(|(at, pigment)| {
                        at.x > 0.08
                            && at.y < 0.035
                            && at.z > 0.02
                            && pigment.distance(expected) < 1e-6
                    }),
                "{model:?} woman {woman}: emit the Ranger pouch on a non-Hero/Scout wearer"
            );
        }
    }
}

#[test]
fn replacement_neckline_edging_does_not_inherit_medusa_gilt() {
    for build in 0..3 {
        let mut medusa = Look::with_choice(
            CreatureModel::Medusa,
            2,
            Some(Variant {
                woman: true,
                build,
                ..default()
            }),
        );
        medusa.trim = Vec3::new(0.0, 0.7, 0.0);
        let (_, native_edge) = chest_color_count(&medusa, medusa.trim, |at| {
            (0.47..0.525).contains(&at.y) && at.x.abs() > 0.08 && at.z > 0.0
        });
        assert!(native_edge > 0, "keep Medusa's native gilt sewn edging");
        // The same Medusa with another trim: a replacement bodice's edging
        // that inherited her gilt would change with it. Isolate the upper
        // sewn edge, above her native torso ornament.
        let mut regilt = medusa.clone();
        regilt.trim = Vec3::new(0.7, 0.0, 0.7);
        for wardrobe in [Wardrobe::Commoner, Wardrobe::Ranger, Wardrobe::Courtier] {
            let neckline = |look: Look| {
                surface_signature(
                    joint_surface_samples(&look.dressed(wardrobe), J::Torso)
                        .into_iter()
                        .filter(|(at, _)| {
                            (0.47..0.525).contains(&at.y) && at.x.abs() > 0.08 && at.z > 0.0
                        }),
                )
            };
            let actual = neckline(medusa.clone());
            let expected = neckline(regilt.clone());
            assert!(!actual.is_empty() && !expected.is_empty());
            assert!(
                actual == expected,
                "{wardrobe:?} build {build}: the same female bodice must carry its own sewn neckline color"
            );
        }
    }
}

#[test]
fn selected_outfits_own_the_collar_and_gorget_pigment() {
    let collar = |look: &Look| {
        let scale = anatomy::storybook_part(Plan::Biped, J::Torso);
        joint_surface_samples(look, J::Torso)
            .into_iter()
            .map(|(at, pigment)| (at / scale, pigment))
            .filter(|(at, _)| (0.533..0.58).contains(&at.y))
            .collect::<Vec<_>>()
    };
    let pigments = [Vec3::new(0.7, 0.0, 0.0), Vec3::new(0.0, 0.7, 0.0)];
    let wearer = |model, trim| {
        let mut look = Look::with_choice(
            model,
            2,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        look.trim = trim;
        look
    };
    // Native cloth collars, native armor gorgets and the Courtier recipe
    // deliberately retain the selected trim. These positive witnesses also
    // establish that the slice includes the actual collar assemblies.
    for (model, wardrobe) in [
        (CreatureModel::Human, Wardrobe::Native),
        (CreatureModel::Sentinel, Wardrobe::Native),
        (CreatureModel::Orc, Wardrobe::Courtier),
        (CreatureModel::Medusa, Wardrobe::Courtier),
    ] {
        for trim in pigments {
            let look = wearer(model, trim).dressed(wardrobe);
            let samples = collar(&look);
            let linear = Color::srgb(trim.x, trim.y, trim.z).to_linear();
            let expected = Vec3::new(linear.red, linear.green, linear.blue).normalize_or_zero();
            assert!(
                samples
                    .iter()
                    .any(|(_, pigment)| { pigment.normalize_or_zero().distance(expected) < 0.001 }),
                "{model:?} {wardrobe:?}: preserve the authored collar/gorget pigment"
            );
        }
    }
    let mut inherited = Vec::new();
    for model in [CreatureModel::Orc, CreatureModel::Medusa] {
        for wardrobe in [Wardrobe::Commoner, Wardrobe::Ranger, Wardrobe::Knight] {
            let first = collar(&wearer(model, pigments[0]).dressed(wardrobe));
            let second = collar(&wearer(model, pigments[1]).dressed(wardrobe));
            assert!(
                first.len() > 20 && second.len() > 20,
                "{model:?} {wardrobe:?}: sample the emitted collar/gorget"
            );
            if surface_signature(first) != surface_signature(second) {
                inherited.push((model, wardrobe));
            }
        }
    }
    assert!(
        inherited.is_empty(),
        "these selected outfits inherit the wearer's native collar/gorget pigment: {inherited:?}"
    );
}

#[test]
fn wardrobe_female_bodices_keep_their_shaped_neckline_on_every_wearer() {
    for model in [
        CreatureModel::Nymph,
        CreatureModel::Sentinel,
        CreatureModel::Zombie,
        CreatureModel::Medusa,
    ] {
        for build in 0..3 {
            let base = Look::with_choice(
                model,
                2,
                Some(Variant {
                    woman: true,
                    build,
                    ..default()
                }),
            );
            for wardrobe in [Wardrobe::Commoner, Wardrobe::Courtier] {
                let look = base.clone().dressed(wardrobe);
                let (sampled, exposed) = chest_color_count(&look, look.skin, |at| {
                    at.x.abs() < 0.025 && (0.43..0.48).contains(&at.y) && at.z > 0.0
                });
                assert!(
                    sampled > 0,
                    "{model:?} {wardrobe:?} build {build}: sample the neckline"
                );
                assert!(exposed > 0, "{model:?} {wardrobe:?} build {build}: her outfit must retain its shaped open neckline");
            }
        }
    }
}

#[test]
fn wardrobe_keeps_zombie_decay_on_replacement_cloth() {
    for woman in [false, true] {
        let look = Look::with_choice(
            CreatureModel::Zombie,
            2,
            Some(Variant { woman, ..default() }),
        )
        .dressed(Wardrobe::Commoner);
        let (sampled, torn) = chest_color_count(&look, look.skin * 0.85, |at| {
            (0.03..0.08).contains(&at.x) && (0.23..0.28).contains(&at.y) && at.z > 0.0
        });
        assert!(
            sampled > 0 && torn > 0,
            "zombie decay survives a change of outfit"
        );
    }
}

#[test]
fn wardrobe_ranger_carries_a_fitted_baldric_on_different_bodies() {
    for model in [
        CreatureModel::Human,
        CreatureModel::Orc,
        CreatureModel::Nymph,
    ] {
        for woman in [false, true] {
            let look = Look::with_choice(model, 2, Some(Variant { woman, ..default() }))
                .dressed(Wardrobe::Ranger);
            let (sampled, strap) = chest_color_count(&look, LEATHER, |at| {
                at.x.abs() < 0.12 && (0.24..0.38).contains(&at.y) && at.z > 0.0
            });
            assert!(
                sampled > 0 && strap > 0,
                "{model:?} woman {woman}: ranger outfit must bring its fitted chest strap"
            );
        }
    }
}

#[test]
fn wardrobe_lower_panels_follow_the_outfit_rather_than_the_native_costume() {
    // Hero and Common use the same body recipe. Their native clothes have
    // different skirt splits; dressing either body in the same outfit must
    // produce the same tunic AND outer peplum, for either sex and every build.
    let panels = |style, wardrobe, woman, build| {
        let mut look = Look::with_choice(
            CreatureModel::Human,
            2,
            Some(Variant {
                woman,
                build,
                ..default()
            }),
        );
        look.style = style;
        let look = look.dressed(wardrobe);
        let (world, rig, _, meshes) = spawn_one(&look);
        rig.drapes
            .iter()
            .filter(|(_, kind)| matches!(kind, Drape::Skirt(_)))
            .map(|(entity, _)| points_under(&world, &meshes, *entity))
            .collect::<Vec<_>>()
    };
    for wardrobe in [
        Wardrobe::Commoner,
        Wardrobe::Ranger,
        Wardrobe::Knight,
        Wardrobe::Courtier,
    ] {
        for woman in [false, true] {
            for build in 0..3 {
                let hero = panels(Style::Hero, wardrobe, woman, build);
                assert_eq!(hero.len(), if wardrobe == Wardrobe::Ranger { 2 } else { 1 });
                assert!(hero.iter().all(|panel| !panel.is_empty()));
                assert!(
                    hero == panels(Style::Common, wardrobe, woman, build),
                    "{wardrobe:?} woman {woman} build {build}: all lower panels travel with the outfit"
                );
            }
        }
    }
}

#[test]
fn peplum_attachment_rings_meet_the_emitted_torso_shell() {
    use bevy::mesh::VertexAttributeValues;

    // Identify the actual shell triangles by their emitted geometry rather
    // than their pigment. The same shell builder produces the torso surface;
    // a color-based selection loses valid faces when tailored cloth shading
    // changes their sRGB values. Match every expected triangle to the real
    // attached mesh before measuring the seam, excluding skin and belts.
    use std::collections::HashSet;
    type TriangleKey = [[u32; 3]; 3];
    let key = |p: [Vec3; 3]| -> TriangleKey {
        let mut v = p.map(|p| p.to_array().map(|v| if v == 0.0 { 0 } else { v.to_bits() }));
        v.sort_unstable();
        v
    };
    let triangles = |world: &World,
                     meshes: &Assets<Mesh>,
                     root: Entity,
                     mut shell: Option<HashSet<TriangleKey>>| {
        let root_transform = world.get::<Transform>(root).unwrap().compute_affine();
        let mut result = Vec::new();
        for child in world.get::<Children>(root).unwrap().iter() {
            let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
                continue;
            };
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("attachment mesh positions");
            };
            let transform =
                root_transform * world.get::<Transform>(child).unwrap().compute_affine();
            let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
            for ids in indices.as_chunks::<3>().0 {
                let points = ids.map(|i| Vec3::from(positions[i]));
                if shell
                    .as_mut()
                    .is_some_and(|remaining| !remaining.remove(&key(points)))
                {
                    continue;
                }
                result.push(points.map(|p| transform.transform_point3(p)));
            }
        }
        assert!(
            !result.is_empty(),
            "the authored attachment mesh must be present"
        );
        if let Some(remaining) = shell {
            assert!(
                remaining.is_empty(),
                "{} authored shell triangles absent from the attached torso",
                remaining.len()
            );
        }
        result
    };
    let mut failures = Vec::new();
    for (model, wardrobe) in [
        (CreatureModel::Human, Wardrobe::Native),
        (CreatureModel::Scout, Wardrobe::Native),
        (CreatureModel::Hobgoblin, Wardrobe::Native),
        (CreatureModel::Orc, Wardrobe::Native),
        (CreatureModel::Human, Wardrobe::Ranger),
        (CreatureModel::Sentinel, Wardrobe::Ranger),
        (CreatureModel::Zombie, Wardrobe::Ranger),
        (CreatureModel::Orc, Wardrobe::Ranger),
        (CreatureModel::Nymph, Wardrobe::Ranger),
    ] {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    model,
                    2,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                )
                .dressed(wardrobe);
                let Some(outfit::Outer::Shell {
                    peplum: Some(peplum),
                    ..
                }) = outfit::Outfit::worn(&look).outer
                else {
                    panic!("seam fixture must wear a shell and peplum")
                };
                let (world, rig, _, meshes) = spawn_one(&look);
                let hips = rig.joint(J::Hips).unwrap();
                let torso = rig.joint(J::Torso).unwrap();
                let drape = rig
                    .drapes
                    .iter()
                    .find(|(_, kind)| *kind == Drape::Skirt(peplum.length))
                    .unwrap()
                    .0;
                assert!(world.get::<Children>(hips).unwrap().contains(&torso));
                assert!(world.get::<Children>(hips).unwrap().contains(&drape));
                let shell_keys: HashSet<_> = geometry::emitted_shell_triangles(&look)
                    .into_iter()
                    .map(key)
                    .collect();
                assert!(!shell_keys.is_empty());
                let shell = triangles(&world, &meshes, torso, Some(shell_keys));
                let outer = triangles(&world, &meshes, drape, None);
                let top_y = outer
                    .iter()
                    .flatten()
                    .map(|p| p.y)
                    .fold(f32::NEG_INFINITY, f32::max);
                // The first side row can flare sharply enough that its
                // normal is mostly vertical. Recover the outer boundary of
                // the horizontal top cap instead of rejecting those faces
                // by a radial-normal threshold. Inner-cap edges cannot win
                // the farthest intersection along a horizontal ray.
                let mut top_edges = Vec::new();
                for tri in &outer {
                    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                        if (tri[a].y - top_y).abs() < 1e-5 && (tri[b].y - top_y).abs() < 1e-5 {
                            top_edges.push((tri[a].xz(), tri[b].xz()));
                        }
                    }
                }
                let ring: Vec<Vec3> = (0..128)
                    .map(|i| {
                        let angle = i as f32 * std::f32::consts::TAU / 128.0;
                        let direction = Vec2::new(angle.sin(), angle.cos());
                        let mut radius = 0.0f32;
                        for &(a, b) in &top_edges {
                            let edge = b - a;
                            let determinant = direction.perp_dot(edge);
                            if determinant.abs() < 1e-10 {
                                continue;
                            }
                            let along = a.perp_dot(direction) / determinant;
                            if (-1e-5..=1.0 + 1e-5).contains(&along) {
                                radius = radius.max(a.perp_dot(edge) / determinant);
                            }
                        }
                        assert!(radius > 0.0, "{model:?} {wardrobe:?} woman {woman} build {build}: top y={top_y:.5} has no boundary at angle={angle:.5}, edges={}", top_edges.len());
                        Vec3::new(direction.x * radius, top_y, direction.y * radius)
                    })
                    .collect();
                let mut hits = [0usize; 4];
                let mut minimum = [f32::INFINITY; 4];
                let mut maximum = [f32::NEG_INFINITY; 4];
                for point in &ring {
                    let radius = point.xz().length();
                    let dir = Vec3::new(point.x, 0.0, point.z) / radius;
                    let origin = Vec3::Y * point.y;
                    let mut reach = 0.0f32;
                    for tri in &shell {
                        if tri.iter().all(|v| v.y < point.y - 1e-6)
                            || tri.iter().all(|v| v.y > point.y + 1e-6)
                        {
                            continue;
                        }
                        let edge1 = tri[1] - tri[0];
                        let edge2 = tri[2] - tri[0];
                        let cross = dir.cross(edge2);
                        let determinant = edge1.dot(cross);
                        if determinant.abs() < 1e-10 {
                            continue;
                        }
                        let delta = origin - tri[0];
                        let u = delta.dot(cross) / determinant;
                        let q = delta.cross(edge1);
                        let v = dir.dot(q) / determinant;
                        if u >= -1e-5 && v >= -1e-5 && u + v <= 1.0 + 1e-5 {
                            reach = reach.max(edge2.dot(q) / determinant);
                        }
                    }
                    if reach <= 0.0 {
                        continue;
                    }
                    let sector = if point.x.abs() > point.z.abs() {
                        if point.x > 0.0 {
                            1
                        } else {
                            3
                        }
                    } else if point.z > 0.0 {
                        0
                    } else {
                        2
                    };
                    hits[sector] += 1;
                    minimum[sector] = minimum[sector].min(radius - reach);
                    maximum[sector] = maximum[sector].max(radius - reach);
                }
                // A seam can overlap by its thickness and tolerate the SDF
                // mesh step, but cannot float centimetres away from support.
                if hits.iter().any(|&n| n < 16)
                    || hits.iter().sum::<usize>() * 10 < ring.len() * 9
                    || minimum.iter().any(|&gap| gap < -0.008)
                    || maximum.iter().any(|&gap| gap > 0.012)
                {
                    failures.push(format!("{model:?} {wardrobe:?} woman {woman} build {build}: attachment y={top_y:.5}, ring={}, front/right/back/left hits={hits:?}, radial gaps min={minimum:?} max={maximum:?}", ring.len()));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "peplum top must meet its emitted shell around the waist:\n{}",
        failures.join("\n")
    );
}

#[test]
fn outer_peplums_clear_the_tunic_mesh_in_the_shared_hips_frame() {
    use bevy::mesh::VertexAttributeValues;

    // Include the drape's own transform as well as its mesh children's
    // proportions: the two garments have different offsets and scales.
    let triangles = |world: &World, meshes: &Assets<Mesh>, root: Entity| {
        let mut out = Vec::new();
        let mut stack = vec![(root, world.get::<Transform>(root).unwrap().compute_affine())];
        while let Some((entity, to_hips)) = stack.pop() {
            if let Some(mesh) = world.get::<Mesh3d>(entity).and_then(|m| meshes.get(&m.0)) {
                let Some(VertexAttributeValues::Float32x3(positions)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("drape positions")
                };
                let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
                out.extend(indices.as_chunks::<3>().0.iter().map(|ids| {
                    [ids[0], ids[1], ids[2]]
                        .map(|i| to_hips.transform_point3(Vec3::from(positions[i])))
                }));
            }
            if let Some(children) = world.get::<Children>(entity) {
                for child in children.iter() {
                    let local = world.get::<Transform>(child).unwrap().compute_affine();
                    stack.push((child, to_hips * local));
                }
            }
        }
        out
    };
    let cases = [
        (CreatureModel::Human, Wardrobe::Ranger, false),
        (CreatureModel::Sentinel, Wardrobe::Ranger, false),
        (CreatureModel::Zombie, Wardrobe::Ranger, false),
        (CreatureModel::Orc, Wardrobe::Ranger, false),
        (CreatureModel::Nymph, Wardrobe::Ranger, false),
        (CreatureModel::Human, Wardrobe::Native, false),
        (CreatureModel::Scout, Wardrobe::Native, false),
        (CreatureModel::Hobgoblin, Wardrobe::Native, false),
        (CreatureModel::Orc, Wardrobe::Native, false),
        // A short trimmed tunic places its raised hem inside the overlap.
        (CreatureModel::Human, Wardrobe::Ranger, true),
    ];
    for (model, wardrobe, trimmed) in cases {
        for woman in [false, true] {
            for build in 0..3 {
                // Include a wide phase difference (shade 4, pattern 2), while
                // retaining the original first-red seed pair in the matrix.
                let (shade, pattern) =
                    [(0, 3), (4, 2), (3, 0)][(build as usize + usize::from(woman)) % 3];
                let mut look = Look::with_choice(
                    model,
                    2,
                    Some(Variant {
                        woman,
                        build,
                        shade,
                        pattern,
                        ..default()
                    }),
                )
                .dressed(wardrobe);
                if trimmed {
                    let skirt = look.outfit.as_mut().unwrap().skirt.as_mut().unwrap();
                    skirt.length = 0.055;
                    skirt.trim = Some(Vec3::new(0.8, 0.6, 0.1));
                }
                let outfit = outfit::Outfit::worn(&look);
                let tunic_length = outfit.skirt.unwrap().length;
                let Some(outfit::Outer::Shell {
                    peplum: Some(peplum),
                    ..
                }) = outfit.outer
                else {
                    panic!("the case must wear both lower garment layers")
                };
                let (world, rig, _, meshes) = spawn_one(&look);
                let hips = rig.joint(J::Hips).unwrap();
                let find = |length| {
                    let entity = rig
                        .drapes
                        .iter()
                        .find(|(_, kind)| *kind == Drape::Skirt(length))
                        .expect("the specified garment is emitted")
                        .0;
                    assert!(world.get::<Children>(hips).unwrap().contains(&entity));
                    triangles(&world, &meshes, entity)
                };
                let tunic = find(tunic_length);
                let outer = find(peplum.length);
                // Precompute plane edges and rejection bounds for the real
                // outer tunic triangles, including its turned hem decoration.
                let under: Vec<_> = tunic
                    .iter()
                    .filter_map(|tri| {
                        let center = (tri[0] + tri[1] + tri[2]) / 3.0;
                        let edge1 = tri[1] - tri[0];
                        let edge2 = tri[2] - tri[0];
                        let normal = edge1.cross(edge2);
                        if normal.dot(Vec3::new(center.x, 0.0, center.z)) <= 0.0 {
                            return None;
                        }
                        Some((
                            tri[0],
                            edge1,
                            edge2,
                            tri.iter().map(|v| v.y).fold(f32::INFINITY, f32::min),
                            tri.iter().map(|v| v.y).fold(f32::NEG_INFINITY, f32::max),
                            tri.iter().map(|v| v.xz().length()).fold(0.0, f32::max),
                        ))
                    })
                    .collect();
                assert!(!under.is_empty());
                let mut samples = BTreeMap::new();
                for tri in outer {
                    let center = (tri[0] + tri[1] + tri[2]) / 3.0;
                    let radial = Vec3::new(center.x, 0.0, center.z);
                    let normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
                    // Select the inward shell faces, excluding horizontal
                    // closures and the split's narrow turned edges.
                    if normal.dot(radial) >= -0.35 * normal.length() * radial.length() {
                        continue;
                    }
                    for point in [
                        tri[0],
                        tri[1],
                        tri[2],
                        center,
                        (tri[0] + tri[1]) * 0.5,
                        (tri[1] + tri[2]) * 0.5,
                        (tri[2] + tri[0]) * 0.5,
                    ] {
                        let key = point.to_array().map(|v| (v * 1_000_000.0).round() as i32);
                        samples.entry(key).or_insert(point);
                    }
                }
                let mut coverage = [0usize; 4];
                let mut low = [f32::INFINITY; 4];
                let mut high = [f32::NEG_INFINITY; 4];
                let mut minimum_gap = f32::INFINITY;
                let mut worst = Vec3::ZERO;
                let mut maximum_gap = f32::NEG_INFINITY;
                let mut farthest = Vec3::ZERO;
                for point in samples.values() {
                    let radius = point.xz().length();
                    let dir = Vec3::new(point.x, 0.0, point.z) / radius;
                    let origin = Vec3::Y * point.y;
                    let mut reach = 0.0f32;
                    for &(at, edge1, edge2, min_y, max_y, max_radius) in &under {
                        if point.y < min_y - 1e-6 || point.y > max_y + 1e-6 || max_radius < reach {
                            continue;
                        }
                        let cross = dir.cross(edge2);
                        let determinant = edge1.dot(cross);
                        if determinant.abs() < 1e-10 {
                            continue;
                        }
                        let delta = origin - at;
                        let u = delta.dot(cross) / determinant;
                        let q = delta.cross(edge1);
                        let v = dir.dot(q) / determinant;
                        if u < -1e-5 || v < -1e-5 || u + v > 1.0 + 1e-5 {
                            continue;
                        }
                        reach = reach.max(edge2.dot(q) / determinant);
                    }
                    if reach <= 0.0 {
                        // Above the tunic or through its actual front split:
                        // there is no underlying cloth to intersect here.
                        continue;
                    }
                    let sector = if point.x.abs() > point.z.abs() {
                        if point.x > 0.0 {
                            1
                        } else {
                            3
                        }
                    } else if point.z > 0.0 {
                        0
                    } else {
                        2
                    };
                    coverage[sector] += 1;
                    low[sector] = low[sector].min(point.y);
                    high[sector] = high[sector].max(point.y);
                    let gap = radius - reach;
                    if gap > maximum_gap {
                        maximum_gap = gap;
                        farthest = *point;
                    }
                    if gap < minimum_gap {
                        minimum_gap = gap;
                        worst = *point;
                    }
                }
                for sector in 0..4 {
                    assert!(
                        coverage[sector] >= 40 && high[sector] - low[sector] > 0.025,
                        "{model:?} {wardrobe:?} woman {woman} build {build} trimmed {trimmed}: insufficient layer coverage in sector {sector}: {} hits over {:.4}",
                        coverage[sector], high[sector] - low[sector]
                    );
                }
                assert!(
                    minimum_gap > 0.0005,
                    "{model:?} {wardrobe:?} woman {woman} build {build} shade {shade} pattern {pattern} trimmed {trimmed}: peplum inner surface must clear tunic outer surface; radial gap {minimum_gap:.5} at {worst:?}"
                );
                // A short outer layer needs ease, but must not become a wide
                // shelf around an already fitted tunic. Measure both emitted
                // meshes at matching physical heights, independently of cuts.
                let resolved_build = rig.humanoid.unwrap().build;
                let maximum_ease = 0.06 * resolved_build;
                assert!(
                    maximum_gap <= maximum_ease,
                    "{model:?} {wardrobe:?} woman {woman} build {build} shade {shade} pattern {pattern} trimmed {trimmed}: short peplum stands too far from tunic; maximum gap {maximum_gap:.5} exceeds {maximum_ease:.5} (normalized {:.5}) at {farthest:?}",
                    maximum_gap / resolved_build
                );
            }
        }
    }
}

#[test]
fn wardrobe_accessories_clear_plate_and_its_tabard_on_every_build() {
    for model in [
        CreatureModel::Human,
        CreatureModel::Orc,
        CreatureModel::Nymph,
    ] {
        for woman in [false, true] {
            for build in 0..3 {
                for reverse in [false, true] {
                    let mut look = Look::with_choice(
                        model,
                        2,
                        Some(Variant {
                            woman,
                            build,
                            pattern: build,
                            ..default()
                        }),
                    )
                    .dressed(Wardrobe::Knight);
                    // Keep the preset's own accessory and test either shoulder.
                    // Clothing, armor and hardware must remain composable.
                    look.outfit
                        .as_mut()
                        .unwrap()
                        .baldric
                        .as_mut()
                        .expect("the knight preset must carry its baldric")
                        .reverse = reverse;
                    let body = anatomy::HumanoidBody::resolve(&look);
                    let plate =
                        geometry::torso_shape(body, Some(geometry::TorsoMaterial::Plate), true);
                    let (_, points) = chest_pigment_points(&look, LEATHER, |at| {
                        (0.24..0.38).contains(&at.y) && at.x.abs() < 0.12 && at.z > 0.0
                    });
                    assert!(points.len() > 10, "{model:?} woman {woman} build {build} reverse {reverse}: sample the actual strap mesh");
                    let clearance = points
                        .into_iter()
                        .map(|at| plate.distance(at))
                        .fold(f32::INFINITY, f32::min);
                    assert!(clearance > 0.028, "{model:?} woman {woman} build {build} reverse {reverse}: strap must clear plate, tabard and heraldry; minimum clearance {clearance:.4}");
                }
            }
        }
    }
}

#[test]
fn layered_skirts_drive_motion_with_their_rendered_lengths() {
    for woman in [false, true] {
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman,
                ..Default::default()
            }),
        )
        .dressed(Wardrobe::Goddess);
        let skirt = outfit::Outfit::worn(&look).skirt.unwrap();
        let (_, rig, _, _) = spawn_one(&look);
        let mut lengths: Vec<f32> = rig
            .drapes
            .iter()
            .filter_map(|(_, drape)| {
                if let Drape::Skirt(length) = drape {
                    Some(*length)
                } else {
                    None
                }
            })
            .collect();
        lengths.sort_by(f32::total_cmp);
        let mut expected = vec![skirt.length];
        expected.extend(
            skirt
                .layers
                .iter()
                .flatten()
                .map(|layer| skirt.length + layer.longer),
        );
        expected.sort_by(f32::total_cmp);
        assert_eq!(lengths.len(), expected.len());
        for (actual, expected) in lengths.into_iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-6,
                "cloth motion must use its rendered length: woman={woman}, actual={actual}, expected={expected}");
        }
    }
}

#[test]
fn layered_skirts_preserve_their_relative_fit_while_swaying() {
    for wardrobe in [Wardrobe::Cleric, Wardrobe::Druid] {
        let look = Look::with_choice(
            CreatureModel::Human,
            9,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .dressed(wardrobe);
        let (mut app, root) = animate_look(look, 0, |_| Vec3::ZERO);
        let mut largest_sway = 0.0f32;
        let mut final_sway = 0.0;
        for frame in 0..160 {
            let position = if frame < 45 {
                Vec3::Z * frame as f32 * 0.03
            } else if frame < 90 {
                Vec3::new((frame - 45) as f32 * 0.03, 0.0, 1.35)
            } else {
                Vec3::new(1.35, 0.0, 1.35)
            };
            app.world_mut()
                .get_mut::<Transform>(root)
                .unwrap()
                .translation = position;
            app.update();
            let rig = app.world().get::<Rig>(root).unwrap();
            let rotations: Vec<_> = rig
                .drapes
                .iter()
                .filter(|(_, kind)| matches!(kind, Drape::Skirt(_)))
                .map(|(entity, _)| app.world().get::<Transform>(*entity).unwrap().rotation)
                .collect();
            assert!(rotations.len() >= 2);
            final_sway = rotations[0].angle_between(Quat::IDENTITY);
            largest_sway = largest_sway.max(final_sway);
            for rotation in &rotations[1..] {
                assert!(rotation.abs_diff_eq(rotations[0],1e-5),"{wardrobe:?} frame={frame}: layers lose fitted clearance while walking, turning or settling");
            }
        }
        assert!(
            largest_sway > 0.01,
            "the layered garment must still sway while travelling"
        );
        assert!(
            final_sway < 0.03,
            "the garment must settle after stopping: {final_sway}"
        );
    }
}

#[test]
fn fitted_belt_front_clears_the_torso_through_a_jump() {
    use bevy::mesh::VertexAttributeValues;
    for model in [
        CreatureModel::Human,
        CreatureModel::Orc,
        CreatureModel::Nymph,
    ] {
        for woman in [false, true] {
            let look = Look::with_choice(model, 9, Some(Variant { woman, ..default() }))
                .dressed(Wardrobe::Cleric);
            let body = anatomy::HumanoidBody::resolve(&look);
            let support = geometry::torso_shape(body, None, false);
            let (mut app, root) = animate_look(look, 1, |_| Vec3::ZERO);
            let rig = app.world().get::<Rig>(root).unwrap();
            let hips = rig.joint(J::Hips).unwrap();
            let torso = rig.joint(J::Torso).unwrap();
            let leather = LEATHER * 0.8;
            let color = Color::srgb(leather.x, leather.y, leather.z).to_linear();
            let target = Vec3::new(color.red, color.green, color.blue);
            let mut samples = Vec::new();
            for joint in [hips, torso] {
                for child in app.world().get::<Children>(joint).unwrap().iter() {
                    let Some(handle) = app.world().get::<Mesh3d>(child) else {
                        continue;
                    };
                    let mesh = app
                        .world()
                        .resource::<Assets<Mesh>>()
                        .get(&handle.0)
                        .unwrap();
                    let Some(VertexAttributeValues::Float32x3(points)) =
                        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        panic!("points")
                    };
                    let Some(VertexAttributeValues::Float32x4(colors)) =
                        mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                    else {
                        panic!("colors")
                    };
                    let transform = app
                        .world()
                        .get::<Transform>(child)
                        .unwrap()
                        .compute_affine();
                    for (point, color) in points.iter().zip(colors) {
                        let point = transform.transform_point3(Vec3::from(*point));
                        let hip_point = point
                            + if joint == torso {
                                body.torso
                            } else {
                                Vec3::ZERO
                            };
                        if hip_point.x.abs() < 0.02
                            && hip_point.z > 0.0
                            && (0.045..=0.095).contains(&hip_point.y)
                            && Vec3::new(color[0], color[1], color[2]).distance(target) < 1e-5
                        {
                            samples.push((joint, point));
                        }
                    }
                }
            }
            assert!(samples.len() > 20, "exercise actual emitted belt vertices");
            app.world_mut().get_mut::<Anim>(root).unwrap().action = Some((Move::Jump, 0.0));
            for frame in 0..70 {
                app.update();
                let transform = app
                    .world()
                    .get::<Transform>(torso)
                    .unwrap()
                    .compute_affine();
                for &(joint, point) in &samples {
                    let torso_point = if joint == torso {
                        point
                    } else {
                        transform.inverse().transform_point3(point)
                    };
                    let gap = support.distance(torso_point / anatomy::HIP_SCALE);
                    assert!(
                        gap >= 0.001,
                        "frame={frame}: fitted belt loses clearance from moving torso, gap={gap}"
                    );
                }
            }
        }
    }
}

#[test]
fn both_mages_swap_every_wardrobe_and_restore_their_native_identity() {
    for model in [CreatureModel::Mage, CreatureModel::RedMage] {
        for woman in [false, true] {
            let native = Look::with_choice(model, 17, Some(Variant { woman, ..default() }));
            assert!(
                native.dresses(),
                "{model:?} must join the swappable humanoids"
            );
            for wardrobe in Wardrobe::ALL {
                let dressed = native.clone().dressed(wardrobe);
                assert_eq!(dressed.style, native.style);
                assert_eq!(dressed.skin, native.skin);
                assert_eq!(dressed.scale, native.scale);
                assert_eq!(dressed.v.woman, woman);
                assert_eq!(dressed.outfit.is_some(), wardrobe != Wardrobe::Native);
                let restored = dressed.dressed(Wardrobe::Native);
                assert_eq!(restored.key, native.key);
                assert!(restored.outfit.is_none());
            }
        }
    }
}

#[test]
fn mage_replacements_own_their_garments_without_native_robe_or_bells() {
    for model in [CreatureModel::Mage, CreatureModel::RedMage] {
        for woman in [false, true] {
            let native = Look::with_choice(model, 17, Some(Variant { woman, ..default() }));
            let (_, native_rig, _, _) = spawn_one(&native);
            assert!(native_rig.robe.is_some());
            for wardrobe in [
                Wardrobe::Commoner,
                Wardrobe::Knight,
                Wardrobe::Leotard,
                Wardrobe::RoyalPrincess,
            ] {
                let dressed = native.clone().dressed(wardrobe);
                assert!(dressed.outfit.is_some(), "{model:?} {wardrobe:?}");
                let (_, rig, _, _) = spawn_one(&dressed);
                assert!(
                    rig.robe.is_none(),
                    "native robe must not overlay {wardrobe:?}"
                );
                assert_eq!(
                    rig.rest, native_rig.rest,
                    "clothes must preserve skeletal landmarks"
                );
                // Holding anatomy constant isolates accidental caster-only costume additions.
                let mut equivalent = dressed.clone();
                equivalent.style = Style::Scout;
                for joint in [J::ForeL, J::ForeR] {
                    assert!(
                        surface_signature(joint_surface_samples(&dressed, joint))
                            == surface_signature(joint_surface_samples(&equivalent, joint)),
                        "{model:?} {wardrobe:?}: native bell sleeve leaked into replacement"
                    );
                }
            }
            let (_, restored, _, _) = spawn_one(
                &native
                    .clone()
                    .dressed(Wardrobe::Ranger)
                    .dressed(Wardrobe::Native),
            );
            assert!(restored.robe.is_some());
        }
    }
}

#[test]
fn equipment_composes_visible_parts_without_replacing_the_gown_or_native_robe() {
    let mut equipment = Equipment::default();
    for name in ["helm", "boots", "cloak"] {
        equipment.select(name).unwrap();
    }
    let base = Look::with_choice(
        CreatureModel::Human,
        17,
        Some(Variant {
            woman: true,
            ..default()
        }),
    )
    .dressed(Wardrobe::RoyalPrincess);
    let worn = base.clone().equipped(equipment);
    let (world, rig, _, _) = spawn_one(&worn);
    let cape = rig.high_back.as_ref().expect("equipped travel cloak");
    assert!(world
        .get::<bevy::mesh::skinning::SkinnedMesh>(cape.pivot)
        .is_some());
    assert_eq!(
        rig.drapes
            .iter()
            .filter(|(_, kind)| *kind == Drape::Cloak)
            .count(),
        1
    );
    assert!(!geometry::loose_fall(&worn));
    for joint in [J::Torso, J::Hips, J::ArmL] {
        assert!(
            surface_signature(joint_surface_samples_with_drapes(&base, joint, false))
                == surface_signature(joint_surface_samples_with_drapes(&worn, joint, false)),
            "{joint:?}: equipment changed unrelated gown geometry"
        );
    }
    for joint in [J::Head, J::FootL] {
        assert!(
            surface_signature(joint_surface_samples_with_drapes(&base, joint, false))
                != surface_signature(joint_surface_samples_with_drapes(&worn, joint, false)),
            "{joint:?}: selected equipment must change emitted geometry"
        );
        let restored = worn.clone().equipped(Equipment::default());
        assert!(
            surface_signature(joint_surface_samples_with_drapes(&restored, joint, false))
                == surface_signature(joint_surface_samples_with_drapes(&base, joint, false))
        );
    }
    for model in [CreatureModel::Mage, CreatureModel::RedMage] {
        let native = Look::of(model, 17).equipped(equipment);
        let (_, rig, _, _) = spawn_one(&native);
        assert!(
            rig.robe.is_some(),
            "equipping accessories retains native robe deformation"
        );
    }
}

#[test]
fn torso_mesh_reuse_is_independent_of_gloves_and_boots_in_both_orders() {
    let base = Look::with_choice(CreatureModel::Human, 18, Some(Variant::default()));
    let dressed = |items: &[&str]| {
        let mut gear = Equipment::default();
        for item in items {
            gear.select(item).unwrap();
        }
        base.clone().equipped(gear)
    };
    let plain = dressed(&["hawaiian-shirt"]);
    // Generic leather boots can resolve to the same foot recipe as the
    // native ones. Use distinct authored footwear to exercise the cache split.
    let generic = dressed(&["hawaiian-shirt", "boots"]);
    let geared = dressed(&["hawaiian-shirt", "combat-boots", "riding-gloves"]);
    let resolved_boot = |look: &Look| {
        let outfit = outfit::Outfit::worn(look);
        let outfit::Feet::Boots(boot) = outfit.feet else {
            panic!("fixture boot");
        };
        (boot.heel, outfit.boot(look.skin))
    };
    assert_eq!(resolved_boot(&plain), resolved_boot(&generic));
    assert_ne!(resolved_boot(&plain), resolved_boot(&geared));
    for (first, second) in [(&plain, &geared), (&geared, &plain)] {
        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
        let mut meshes = Assets::<Mesh>::default();
        let mut world = World::new();
        let mut draw = |look: &Look| {
            let parent = world.spawn(Transform::default()).id();
            let mut queue = bevy::ecs::world::CommandQueue::default();
            let rig = spawn(
                &mut Commands::new(&mut queue, &world),
                &mut library,
                &mut meshes,
                parent,
                look,
            );
            queue.apply(&mut world);
            let cloak = rig
                .cloaks
                .first()
                .map(|c| world.get::<Mesh3d>(c.entity).unwrap().0.id());
            let handles = [
                J::Torso,
                J::FootL,
                J::HandL,
                J::ArmL,
                J::ArmR,
                J::ForeL,
                J::ShinL,
            ]
            .map(|joint| {
                // Hands are mounted under a separate grip transform.
                // Stop at the next animated joint or private drape.
                let mut ids = Vec::new();
                let mut pending = vec![rig.joint(joint).unwrap()];
                while let Some(parent) = pending.pop() {
                    if let Some(children) = world.get::<Children>(parent) {
                        for child in children.iter() {
                            if rig.joints.contains(&Some(child))
                                || rig.drapes.iter().any(|(root, _)| *root == child)
                            {
                                continue;
                            }
                            if let Some(mesh) = world.get::<Mesh3d>(child) {
                                ids.push(mesh.0.id());
                            }
                            pending.push(child);
                        }
                    }
                }
                assert!(!ids.is_empty(), "{joint:?} must have rendered mesh handles");
                ids
            });
            (handles, cloak)
        };
        let (a, first_cloak) = draw(first);
        let (b, second_cloak) = draw(second);
        assert!(first_cloak.is_some() && second_cloak.is_some());
        assert_ne!(
            first_cloak, second_cloak,
            "animated cloth must stay private to each wearer"
        );
        let [torso, foot, hand, left, right, forearm, shin] = &a;
        assert_eq!(torso, &b[0]);
        assert_ne!(foot, &b[1]);
        assert_ne!(hand, &b[2]);
        assert_eq!(left, &b[3]);
        assert_eq!(right, &b[4]);
        assert_ne!(forearm, &b[5]);
        assert_ne!(shin, &b[6]);
        let (native, _) = draw(&plain);
        let (same_foot, _) = draw(&generic);
        assert_eq!(
            native[1], same_foot[1],
            "identical below-ankle recipe should be shared"
        );
        assert_eq!(native[0], same_foot[0], "boot must not rekey torso");

        let (tee, _) = draw(&dressed(&["t-shirt"]));
        assert_ne!(native[3], tee[3]);
        assert_ne!(native[4], tee[4]);
        for i in [1, 2, 6] {
            assert_eq!(native[i], tee[i]);
        }
        let (plate, _) = draw(&dressed(&["hawaiian-shirt", "plate-mail"]));
        assert_eq!(native[1], plate[1]);
        assert_eq!(native[2], plate[2]);
        assert_ne!(native[6], plate[6]);
        for replacement in [
            dressed(&["t-shirt"]),
            dressed(&["hawaiian-shirt", "plate-mail"]),
            dressed(&["hawaiian-shirt", "coarse-mantelet"]),
        ] {
            assert_ne!(draw(&replacement).0[0], a[0]);
        }
    }
}

#[test]
fn head_slot_reuses_unchanged_body_and_preserves_hood_collar_changes() {
    let joints = [J::Torso, J::Hips, J::ArmL, J::ArmR, J::ForeL, J::ForeR];
    for (model, back, body_changes) in [
        (CreatureModel::Hobgoblin, None, false),
        (CreatureModel::Orc, None, false),
        (CreatureModel::Human, Some("hooded-cloak"), true),
    ] {
        let mut gear = Equipment::default();
        if let Some(item) = back {
            gear.select(item).unwrap();
        }
        let base = Look::with_choice(
            model,
            31,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .equipped(gear);
        gear.select("helm").unwrap();
        let covered = base.clone().equipped(gear);
        let signatures = |world: &World, rig: &Rig, meshes: &Assets<Mesh>| {
            joints.map(|joint| {
                surface_signature(joint_surface_samples_in(world, rig, meshes, joint, false))
            })
        };
        let looks = [&base, &covered];
        let fresh = looks.map(|look| {
            let (world, rig, _, meshes) = spawn_one(look);
            signatures(&world, &rig, &meshes)
        });
        assert_eq!(fresh[0] != fresh[1], body_changes, "{model:?}");
        for order in [[0, 1], [1, 0]] {
            let mut materials = Assets::<StandardMaterial>::default();
            let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
            let mut meshes = Assets::<Mesh>::default();
            let mut world = World::new();
            let mut draw = |index: usize| {
                let parent = world.spawn(Transform::default()).id();
                let mut queue = bevy::ecs::world::CommandQueue::default();
                let rig = spawn(
                    &mut Commands::new(&mut queue, &world),
                    &mut library,
                    &mut meshes,
                    parent,
                    looks[index],
                );
                queue.apply(&mut world);
                assert_eq!(
                    signatures(&world, &rig, &meshes),
                    fresh[index],
                    "{model:?} order {order:?}: body must match its fresh recipe"
                );
                joints.map(|joint| {
                    world
                        .get::<Children>(rig.joint(joint).unwrap())
                        .unwrap()
                        .iter()
                        .filter_map(|child| world.get::<Mesh3d>(child).map(|m| m.0.id()))
                        .collect::<Vec<_>>()
                })
            };
            let first = draw(order[0]);
            let second = draw(order[1]);
            assert_eq!(first != second, body_changes, "{model:?} order {order:?}");
        }
    }
}

#[test]
fn head_body_projection_tracks_back_slot_changes_in_one_warm_cache() {
    let base = Look::with_choice(
        CreatureModel::Human,
        31,
        Some(Variant {
            woman: true,
            ..default()
        }),
    );
    let looks = [
        [].as_slice(),
        ["helm"].as_slice(),
        ["hooded-cloak"].as_slice(),
        ["hooded-cloak", "helm"].as_slice(),
    ]
    .map(|items| {
        let mut gear = Equipment::default();
        for item in items {
            gear.select(item).unwrap();
        }
        base.clone().equipped(gear)
    });
    let draw = |look: &Look,
                world: &mut World,
                library: &mut PropLibrary,
                meshes: &mut Assets<Mesh>,
                materials: &Assets<StandardMaterial>| {
        let parent = world.spawn(Transform::default()).id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let rig = spawn(
            &mut Commands::new(&mut queue, world),
            library,
            meshes,
            parent,
            look,
        );
        queue.apply(world);
        let surface = surface_signature(joint_surface_samples_in(
            world,
            &rig,
            meshes,
            J::Torso,
            false,
        ));
        let mut bindings = Vec::new();
        let mut handles = Vec::new();
        for child in world
            .get::<Children>(rig.joint(J::Torso).unwrap())
            .unwrap()
            .iter()
        {
            if rig.drapes.iter().any(|(entity, _)| *entity == child) {
                continue;
            }
            if let (Some(mesh), Some(material)) = (
                world.get::<Mesh3d>(child),
                world.get::<MeshMaterial3d<StandardMaterial>>(child),
            ) {
                let m = materials.get(&material.0).expect("torso material");
                bindings.push((
                    m.base_color,
                    m.emissive,
                    m.metallic,
                    m.perceptual_roughness,
                    m.alpha_mode,
                    m.double_sided,
                    m.unlit,
                    m.cull_mode,
                ));
                handles.push((mesh.0.id(), material.0.id()));
            }
        }
        assert!(!bindings.is_empty());
        (surface, bindings, handles)
    };
    let fresh = looks.each_ref().map(|look| {
        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
        let (surface, bindings, _) = draw(
            look,
            &mut World::new(),
            &mut library,
            &mut Assets::<Mesh>::default(),
            &materials,
        );
        (surface, bindings)
    });
    assert_eq!(
        fresh[0], fresh[1],
        "helm without a hood must not alter the torso"
    );
    assert_ne!(fresh[2], fresh[3], "helm must disown the hood collar");
    let mut materials = Assets::<StandardMaterial>::default();
    let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
    let mut meshes = Assets::<Mesh>::default();
    let mut world = World::new();
    let mut handles = [None, None, None, None];
    for index in [1, 3, 2, 3, 1, 0, 2, 0] {
        let (surface, bindings, ids) = draw(
            &looks[index],
            &mut world,
            &mut library,
            &mut meshes,
            &materials,
        );
        assert_eq!((surface, bindings), fresh[index], "warm outfit {index}");
        if let Some(before) = &handles[index] {
            assert_eq!(&ids, before, "returning outfit should reuse rigid surfaces");
        } else {
            handles[index] = Some(ids);
        }
    }
    assert_eq!(handles[0], handles[1]);
    assert_ne!(handles[2], handles[3]);
}

#[test]
fn equipment_head_cache_restores_crown_and_reuses_head_when_only_boots_change() {
    let mut materials = Assets::<StandardMaterial>::default();
    let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
    let mut meshes = Assets::<Mesh>::default();
    let mut world = World::new();
    let base = Look::with_choice(
        CreatureModel::Human,
        17,
        Some(Variant {
            woman: true,
            ..default()
        }),
    )
    .dressed(Wardrobe::RoyalPrincess);
    let mut head = |look: &Look| {
        let parent = world.spawn(Transform::default()).id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let rig = spawn(
            &mut Commands::new(&mut queue, &world),
            &mut library,
            &mut meshes,
            parent,
            look,
        );
        queue.apply(&mut world);
        world
            .get::<Children>(rig.joint(J::Head).unwrap())
            .unwrap()
            .iter()
            .filter_map(|e| world.get::<Mesh3d>(e).map(|m| m.0.id()))
            .collect::<Vec<_>>()
    };
    let crown = head(&base);
    let mut equipment = Equipment::default();
    equipment.select("boots").unwrap();
    assert_eq!(head(&base.clone().equipped(equipment)), crown);
    equipment.select("helm").unwrap();
    let helmet = head(&base.clone().equipped(equipment));
    assert_ne!(helmet, crown);
    assert_eq!(
        head(
            &base
                .clone()
                .equipped(equipment)
                .equipped(Equipment::default())
        ),
        crown
    );
}

#[test]
fn breastplate_changes_torso_preserves_limbs_and_restores_gown() {
    let mut equipment = Equipment::default();
    equipment.select("breastplate").unwrap();
    for wardrobe in [Wardrobe::RoyalPrincess, Wardrobe::Bard] {
        let base = Look::with_choice(
            CreatureModel::Human,
            17,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .dressed(wardrobe);
        let armored = base.clone().equipped(equipment);
        assert!(
            surface_signature(joint_surface_samples_with_drapes(&base, J::Torso, false))
                != surface_signature(joint_surface_samples_with_drapes(&armored, J::Torso, false))
        );
        for joint in [J::ArmL, J::ForeL, J::LegL, J::ShinL, J::FootL, J::Head] {
            assert!(
                surface_signature(joint_surface_samples(&base, joint))
                    == surface_signature(joint_surface_samples(&armored, joint)),
                "{wardrobe:?} {joint:?}: torso armor must retain compatible pieces"
            );
        }
        let restored = armored.equipped(Equipment::default());
        assert!(
            surface_signature(joint_surface_samples_with_drapes(&base, J::Torso, false))
                == surface_signature(joint_surface_samples_with_drapes(
                    &restored,
                    J::Torso,
                    false
                ))
        );
    }
}

#[test]
fn sylvan_duelist_generates_finite_layers_and_keeps_mage_identity() {
    for model in [
        CreatureModel::Human,
        CreatureModel::Orc,
        CreatureModel::Mage,
        CreatureModel::RedMage,
    ] {
        for woman in [false, true] {
            let base = Look::with_choice(
                model,
                17,
                Some(Variant {
                    woman,
                    build: 2,
                    ..default()
                }),
            );
            let look = base.clone().dressed(Wardrobe::SylvanDuelist);
            let (_, rig, _, meshes) = spawn_one(&look);
            assert!(rig.joint(J::HandR).is_some());
            // The female recipe uses detached arm drapes, not a cloak.
            // Male preview requests deliberately resolve to the cloaked Ranger.
            assert_eq!(rig.high_back.is_none(), woman);
            assert_eq!(look.style, base.style);
            assert_eq!(look.clone().dressed(Wardrobe::Native).key, base.key);
            assert!(meshes.len() > 5);
            for (_, mesh) in meshes.iter() {
                let positions = mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                assert!(!positions.is_empty());
                assert!(
                    positions.iter().flatten().all(|v| v.is_finite()),
                    "{model:?} woman={woman}"
                );
            }
        }
    }
}

#[test]
fn fitted_belts_follow_their_torso_through_a_jump() {
    check_fitted_waist_motion(false);
}

#[test]
fn crossing_cords_preserve_their_authored_clearance_through_a_jump() {
    check_fitted_waist_motion(true);
}

fn check_fitted_waist_motion(cords: bool) {
    use bevy::mesh::VertexAttributeValues;
    for model in [
        CreatureModel::Human,
        CreatureModel::Mage,
        CreatureModel::Nymph,
    ] {
        for woman in [true] {
            let mut look = Look::with_choice(model, 9, Some(Variant { woman, ..default() }))
                .dressed(if cords {
                    Wardrobe::Goddess
                } else {
                    Wardrobe::Adventurer
                });
            let marker = Vec3::new(0.83, 0.07, 0.61);
            let mut recipe = outfit::Outfit::worn(&look);
            if cords {
                assert!(matches!(
                    recipe.trimmings.waist,
                    Some(outfit::Waist::Crossed(_))
                ));
                // Tag only this accessory; Goddess also uses gold for bodice
                // edges. Pigment changes no cord/bow geometry or attachment.
                recipe.trimmings.waist = Some(outfit::Waist::Crossed(marker));
                look.outfit = Some(recipe);
                look.refresh_clothing_key();
            } else {
                assert!(recipe.belt, "fixture retains ordinary fitted belt");
            }
            let body = anatomy::HumanoidBody::resolve(&look);
            let support = geometry::torso_shape(body, None, false);
            let (mut app, root) = animate_look(look, 1, |_| Vec3::ZERO);
            let rig = app.world().get::<Rig>(root).unwrap();
            let hips = rig.joint(J::Hips).unwrap();
            let torso = rig.joint(J::Torso).unwrap();
            // Distinct authored contracts: ordinary belt stands 4mm off its
            // support; crossing cords keep 5mm radius with additional
            // centerline margin for interpolated and faceted spans.
            let pigment = if cords { marker } else { LEATHER * 0.8 };
            let color = Color::srgb(pigment.x, pigment.y, pigment.z).to_linear();
            let target = Vec3::new(color.red, color.green, color.blue);
            let mut samples = Vec::new();
            for joint in [hips, torso] {
                for child in app.world().get::<Children>(joint).unwrap().iter() {
                    let Some(handle) = app.world().get::<Mesh3d>(child) else {
                        continue;
                    };
                    let mesh = app
                        .world()
                        .resource::<Assets<Mesh>>()
                        .get(&handle.0)
                        .unwrap();
                    let Some(VertexAttributeValues::Float32x3(points)) =
                        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        panic!("points")
                    };
                    let Some(VertexAttributeValues::Float32x4(colors)) =
                        mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                    else {
                        panic!("colors")
                    };
                    let transform = app
                        .world()
                        .get::<Transform>(child)
                        .unwrap()
                        .compute_affine();
                    for (point, color) in points.iter().zip(colors) {
                        let point = transform.transform_point3(Vec3::from(*point));
                        let hip_point = point
                            + if joint == torso {
                                body.torso
                            } else {
                                Vec3::ZERO
                            };
                        if hip_point.x.abs() < 0.02
                            && hip_point.z > 0.0
                            && (if cords { 0.075..=0.105 } else { 0.045..=0.095 })
                                .contains(&hip_point.y)
                            && Vec3::new(color[0], color[1], color[2]).distance(target) < 1e-5
                        {
                            samples.push((joint, point));
                        }
                    }
                }
            }
            assert!(samples.len() > 20, "exercise actual emitted belt vertices");
            app.world_mut().get_mut::<Anim>(root).unwrap().action = Some((Move::Jump, 0.0));
            let initial_torso = app
                .world()
                .get::<Transform>(torso)
                .unwrap()
                .compute_affine();
            let mut moved = false;
            for frame in 0..70 {
                app.update();
                let transform = app
                    .world()
                    .get::<Transform>(torso)
                    .unwrap()
                    .compute_affine();
                moved |= transform != initial_torso;
                for &(joint, point) in &samples {
                    let torso_point = if joint == torso {
                        point
                    } else {
                        transform.inverse().transform_point3(point)
                    };
                    let gap = support.distance(torso_point / anatomy::HIP_SCALE);
                    assert!(
                        (if cords { 0.001..0.025 } else { 0.003..0.025 }).contains(&gap),
                        "model={model:?} cords={cords} frame={frame} joint={joint:?} point={point:?} torso_point={torso_point:?}: fitted waist loses clearance from moving torso, gap={gap}"
                    );
                }
            }
            assert!(moved, "jump must exercise a changing torso transform");
        }
    }
}

/// Cloth and hair that deform keep generous culling boxes; picking must know
/// them as such, or a figure's swinging box claims the cursor cells away.
#[test]
fn every_culling_sized_box_is_marked_loose_and_no_body_box_is() {
    let woman = |model| {
        Look::with_choice(
            model,
            7,
            Some(Variant {
                woman: true,
                bust_lean: 1,
                ..default()
            }),
        )
    };
    let haired = woman(CreatureModel::Human).dressed(Wardrobe::Leotard);
    let cloaked = woman(CreatureModel::Human).dressed(Wardrobe::Paladin);
    let robed = woman(CreatureModel::Mage);
    for (name, look) in [("hair", haired), ("cloak", cloaked), ("robe", robed)] {
        let (mut world, rig, ..) = spawn_one(&look);
        let covered = match name {
            "hair" => rig.hair.is_some(),
            "cloak" => rig.high_back.is_some(),
            _ => rig.robe.is_some(),
        };
        assert!(covered, "the {name} fixture must wear its drape");
        let mut boxes = world.query::<(
            &bevy::camera::primitives::Aabb,
            Has<crate::picking::LooseBounds>,
        )>();
        let (mut loose, mut tight) = (0, 0);
        for (bounds, marked) in boxes.iter(&world) {
            let culling = bounds.half_extents.max_element() >= 1.0;
            assert_eq!(
                culling, marked,
                "{name}: a box of {:?} must be loose exactly when it only culls",
                bounds.half_extents
            );
            if marked {
                loose += 1
            } else {
                tight += 1
            }
        }
        assert!(
            loose > 0,
            "{name}: its drape's culling box is marked ({tight} tight boxes)"
        );
    }
}

#[test]
fn shared_head_cache_matches_fresh_components_in_both_outfit_orders() {
    for model in [
        CreatureModel::Human,
        CreatureModel::Nymph,
        CreatureModel::Phantom,
    ] {
        let base = Look::with_choice(
            model,
            17,
            Some(Variant {
                woman: true,
                hair: 2,
                ..default()
            }),
        );
        let plain = base.clone().dressed(Wardrobe::Commoner);
        let banded = base.dressed(Wardrobe::Princess);
        let expected = [&plain, &banded]
            .map(|look| surface_signature(joint_surface_samples_with_drapes(look, J::Head, false)));
        assert!(
            expected[0] != expected[1],
            "{model:?}: the choker must change actual head geometry"
        );
        for order in [[0, 1, 0, 1], [1, 0, 1, 0]] {
            let mut materials = Assets::<StandardMaterial>::default();
            let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
            let mut meshes = Assets::<Mesh>::default();
            let mut world = World::new();
            for index in order {
                let look = [&plain, &banded][index];
                let parent = world.spawn(Transform::default()).id();
                let mut queue = bevy::ecs::world::CommandQueue::default();
                let rig = spawn(
                    &mut Commands::new(&mut queue, &world),
                    &mut library,
                    &mut meshes,
                    parent,
                    look,
                );
                queue.apply(&mut world);
                let actual = surface_signature(joint_surface_samples_in(
                    &world,
                    &rig,
                    &meshes,
                    J::Head,
                    false,
                ));
                assert!(actual == expected[index], "{model:?}: head composition must not depend on cache history, order={order:?}, outfit={index}");
            }
        }
    }
}

#[test]
fn explicit_walking_carriage_retains_contact_across_outfits_and_turns() {
    for carriage in [WalkingCarriage::Grounded, WalkingCarriage::Poised] {
        for (model, wardrobe, woman) in [
            (CreatureModel::Human, Wardrobe::Ranger, true),
            (CreatureModel::Human, Wardrobe::Knight, true),
            (CreatureModel::Human, Wardrobe::SylvanDuelist, true),
            (CreatureModel::Human, Wardrobe::Commoner, false),
            (CreatureModel::Orc, Wardrobe::Ranger, true),
        ] {
            let look = Look::with_choice(model, 21, Some(Variant { woman, ..default() }))
                .dressed(wardrobe);
            let straight = |frame: usize| Vec3::Z * frame as f32 * 0.03;
            let turn = |frame: usize| {
                let angle = frame as f32 * 0.02;
                Vec3::new(1.5 - 1.5 * angle.cos(), 0.0, 1.5 * angle.sin())
            };
            let stop =
                |frame: usize| Vec3::Z * (frame.min(90) + frame.saturating_sub(140)) as f32 * 0.03;
            for (name, path) in [
                ("straight", &straight as &dyn Fn(usize) -> Vec3),
                ("turn", &turn),
                ("stop", &stop),
            ] {
                let result = planted_foot_slide_with(look.clone(), carriage, path);
                assert_eq!(
                    result.len(),
                    2,
                    "{model:?}/{wardrobe:?}: actual supported biped feet"
                );
                for (foot, median, sliding) in result {
                    // Same owners/limits as the existing straight and curved
                    // walk contracts; a turn's settling frames are not straight stance.
                    assert!(
                        median.is_finite()
                            && median < if name == "straight" { 0.001 } else { 0.0025 },
                        "{name}/{carriage:?}/{model:?}/{wardrobe:?}/{foot:?}: median={median}"
                    );
                    if name == "straight" {
                        assert!(
                            sliding < 0.2,
                            "{carriage:?}/{model:?}/{wardrobe:?}/{foot:?}: sliding={sliding}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn ordinary_skirts_clear_the_pelvis_between_waist_and_thighs() {
    use bevy::mesh::VertexAttributeValues;
    for (model, wardrobe) in [
        (CreatureModel::Human, Wardrobe::Courtier),
        (CreatureModel::Human, Wardrobe::Tavern),
        (CreatureModel::Human, Wardrobe::Juliet),
        (CreatureModel::Medusa, Wardrobe::Native),
    ] {
        for woman in [false, true] {
            for build in 0..3 {
                for figure in 0..3 {
                    let look = Look::with_choice(
                        model,
                        7,
                        Some(Variant {
                            woman,
                            build,
                            figure,
                            ..default()
                        }),
                    )
                    .composed(wardrobe, Equipment::default())
                    .unwrap();
                    let body = anatomy::HumanoidBody::resolve(&look);
                    let pelvis = geometry::pelvis_shape(body);
                    let (world, rig, _, meshes) = spawn_one(&look);
                    let mut witnesses = 0;
                    let mut lowest = f32::INFINITY;
                    for &root in &rig.skirt_layers {
                        let root_at = world.get::<Transform>(root).unwrap().compute_affine();
                        let mut pending = vec![(root, root_at)];
                        while let Some((entity, at)) = pending.pop() {
                            if let Some(mesh) =
                                world.get::<Mesh3d>(entity).and_then(|m| meshes.get(&m.0))
                            {
                                let Some(VertexAttributeValues::Float32x3(vertices)) =
                                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                                else {
                                    panic!("cloth positions")
                                };
                                let indices: Vec<_> =
                                    mesh.indices().expect("cloth triangles").iter().collect();
                                for tri in indices.as_chunks::<3>().0 {
                                    let points = [tri[0], tri[1], tri[2]].map(|i| {
                                        at.transform_point3(Vec3::from(vertices[i]))
                                            / anatomy::HIP_SCALE
                                    });
                                    // Witness actual emitted triangle interiors, not just fitted rings.
                                    for point in
                                        [points[0], (points[0] + points[1] + points[2]) / 3.0]
                                    {
                                        if (-0.09..0.035).contains(&point.y) {
                                            witnesses += 1;
                                            lowest = lowest.min(pelvis.distance(point));
                                        }
                                    }
                                }
                            }
                            if let Some(children) = world.get::<Children>(entity) {
                                for child in children.iter() {
                                    let child_at = world
                                        .get::<Transform>(child)
                                        .map_or(Affine3A::IDENTITY, |t| t.compute_affine());
                                    pending.push((child, at * child_at));
                                }
                            }
                        }
                    }
                    assert!(witnesses > 100, "exercise actual cloth below waist");
                    assert!(
                    lowest > 0.0,
                    "{model:?}/{wardrobe:?} woman {woman} build {build} figure {figure}: cloth penetrates pelvis by {}",
                    -lowest
                );
                }
            }
        }
    }
}

#[test]
fn study_headwear_uses_centaur_head_frame_and_restores_native_geometry() {
    let base = Look::of(CreatureModel::Centaur, 17);
    let mut equipment = Equipment::default();
    equipment.select("crested-helmet").unwrap();
    let worn = base.clone().equipped(equipment);
    let signature = |look: &Look, joint| {
        surface_signature(joint_surface_samples_with_drapes(look, joint, false))
    };
    assert_ne!(signature(&base, J::Head), signature(&worn, J::Head));
    assert_eq!(signature(&base, J::Body), signature(&worn, J::Body));
    let restored = worn.equipped(Equipment::default());
    assert_eq!(signature(&base, J::Head), signature(&restored, J::Head));
}

#[test]
fn earring_head_cache_matches_fresh_meshes_through_swaps_and_removal() {
    for model in [CreatureModel::Medusa, CreatureModel::Nymph] {
        let base = Look::with_choice(
            model,
            17,
            Some(Variant {
                woman: true,
                hair: 2,
                ..default()
            }),
        );
        let mut bare = base.clone();
        let mut outfit = outfit::Outfit::native(&bare);
        outfit.trimmings.earrings = None;
        bare.outfit = Some(outfit);
        let selected = base.clone().dressed(Wardrobe::RoyalPrincess);
        let mut equipment = outfit::Equipment::default();
        equipment.select("helm").unwrap();
        let helmed = base.clone().equipped(equipment);
        let restored = helmed.clone().equipped(outfit::Equipment::default());
        let looks = [&base, &selected, &bare, &helmed, &restored];
        let expected = looks
            .map(|look| surface_signature(joint_surface_samples_with_drapes(look, J::Head, false)));
        assert!(
            expected[0] != expected[2],
            "native removal must change head geometry"
        );
        assert!(
            expected[0] == expected[4],
            "helm removal must restore native head"
        );
        for order in [[0, 1, 2, 3, 4], [4, 3, 2, 1, 0]] {
            let mut materials = Assets::<StandardMaterial>::default();
            let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
            let mut meshes = Assets::<Mesh>::default();
            let mut world = World::new();
            for index in order {
                let look = looks[index];
                let parent = world.spawn(Transform::default()).id();
                let mut queue = bevy::ecs::world::CommandQueue::default();
                let rig = spawn(
                    &mut Commands::new(&mut queue, &world),
                    &mut library,
                    &mut meshes,
                    parent,
                    look,
                );
                queue.apply(&mut world);
                let actual = surface_signature(joint_surface_samples_in(
                    &world,
                    &rig,
                    &meshes,
                    J::Head,
                    false,
                ));
                assert!(actual == expected[index], "{model:?}: head composition must not depend on cache history, order={order:?}, outfit={index}");
            }
        }
    }
}

#[test]
fn leaf_crown_head_cache_restores_after_headwear_and_hood_swaps() {
    for model in [CreatureModel::Nymph] {
        let base = Look::with_choice(
            model,
            17,
            Some(Variant {
                woman: true,
                hair: 2,
                ..default()
            }),
        );
        let mut bare = base.clone();
        let mut outfit = outfit::Outfit::native(&bare);
        outfit.head = outfit::Headwear::Bare;
        bare.outfit = Some(outfit);
        let selected = base.clone().dressed(Wardrobe::RoyalPrincess);
        let mut equipment = outfit::Equipment::default();
        equipment.select("helm").unwrap();
        let helmed = base.clone().equipped(equipment);
        let restored = helmed.clone().equipped(outfit::Equipment::default());
        let mut cloak = outfit::Equipment::default();
        cloak.select("hooded-cloak").unwrap();
        let hooded = base.clone().equipped(cloak);
        assert!(matches!(
            outfit::Outfit::worn(&hooded).head,
            outfit::Headwear::Hood { .. }
        ));
        let unhooded = hooded.clone().equipped(outfit::Equipment::default());
        let looks = [
            &base, &selected, &bare, &helmed, &restored, &hooded, &unhooded,
        ];
        let expected = looks
            .map(|look| surface_signature(joint_surface_samples_with_drapes(look, J::Head, false)));
        assert!(
            expected[0] != expected[2],
            "native removal must change head geometry"
        );
        assert!(
            expected[0] == expected[4],
            "helm removal must restore native head"
        );
        assert!(
            expected[0] == expected[6],
            "cloak removal restores leaf crown"
        );
        for order in [[0, 1, 2, 3, 4, 5, 6], [6, 5, 4, 3, 2, 1, 0]] {
            let mut materials = Assets::<StandardMaterial>::default();
            let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
            let mut meshes = Assets::<Mesh>::default();
            let mut world = World::new();
            for index in order {
                let look = looks[index];
                let parent = world.spawn(Transform::default()).id();
                let mut queue = bevy::ecs::world::CommandQueue::default();
                let rig = spawn(
                    &mut Commands::new(&mut queue, &world),
                    &mut library,
                    &mut meshes,
                    parent,
                    look,
                );
                queue.apply(&mut world);
                let actual = surface_signature(joint_surface_samples_in(
                    &world,
                    &rig,
                    &meshes,
                    J::Head,
                    false,
                ));
                assert!(actual == expected[index], "{model:?}: head composition must not depend on cache history, order={order:?}, outfit={index}");
            }
        }
    }
}

#[test]
fn veiled_loose_hair_cache_matches_fresh_geometry_in_both_dressing_orders() {
    let base = Look::with_choice(
        CreatureModel::Human,
        22,
        Some(Variant {
            woman: true,
            hair: 0,
            ..default()
        }),
    );
    let plain = base.clone().dressed(Wardrobe::Commoner);
    let veiled = base.clone().dressed(Wardrobe::Juliet);
    let mut recolored = veiled.clone();
    let mut recipe = outfit::Outfit::worn(&recolored);
    recipe.head = outfit::Headwear::Veiled {
        cap: Vec3::ONE,
        veil: Vec3::splat(0.4),
    };
    recolored.outfit = Some(recipe);
    let other = base.dressed(Wardrobe::Courtier);
    let looks = [plain, veiled, recolored, other];
    let expected: Vec<_> = looks
        .iter()
        .map(|look| {
            let (_, rig, _, _) = spawn_one(look);
            super::hair_contact::authored_points(rig.hair.as_ref().expect("long fall"))
        })
        .collect();
    assert_ne!(
        expected[0], expected[1],
        "fixture must change actual hanging roots"
    );
    assert_eq!(expected[0], expected[3]);
    assert_eq!(expected[1], expected[2]);
    for order in [[0, 1, 2, 3, 0], [1, 0, 3, 2, 1]] {
        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
        let mut meshes = Assets::<Mesh>::default();
        let mut world = World::new();
        let mut cached = [None, None];
        for index in order {
            let parent = world.spawn(Transform::default()).id();
            let mut queue = bevy::ecs::world::CommandQueue::default();
            let rig = spawn(
                &mut Commands::new(&mut queue, &world),
                &mut library,
                &mut meshes,
                parent,
                &looks[index],
            );
            queue.apply(&mut world);
            let hair = rig.hair.as_ref().expect("cap must retain loose hair");
            let authored = super::hair_contact::authored_points(hair);
            assert_eq!(
                authored, expected[index],
                "stale cache for {order:?}/{index}"
            );
            let handles = super::hair_contact::source_meshes(hair);
            let family = usize::from(index == 1 || index == 2);
            if let Some(prior) = &cached[family] {
                assert_eq!(prior, &handles, "same fitted geometry must reuse source");
            }
            cached[family] = Some(handles);
            // Every crown vertex remains pinned after initial body contact.
            let (entity, _) = rig
                .drapes
                .iter()
                .find(|(_, kind)| *kind == Drape::Hair)
                .unwrap();
            let points = points_under(&world, &meshes, *entity);
            let (attached, _) = super::hair_contact::attachment_witnesses(hair);
            assert_eq!(points.len(), authored.len());
            for ((point, rest), attached) in points.iter().zip(&authored).zip(attached) {
                if attached {
                    assert!(point.distance(*rest) < 1e-5);
                }
            }
        }
        assert_ne!(cached[0], cached[1], "bare and capped roots cannot alias");
    }
}

#[test]
fn tricorn_loose_hair_cache_is_separate_from_bare_and_veiled_in_both_orders() {
    let base = Look::with_choice(
        CreatureModel::Human,
        22,
        Some(Variant {
            woman: true,
            hair: 0,
            ..default()
        }),
    );
    let plain = base.clone().dressed(Wardrobe::Commoner);
    let veiled = base.clone().dressed(Wardrobe::Juliet);
    let mut recolored = veiled.clone();
    let mut recipe = outfit::Outfit::worn(&recolored);
    recipe.head = outfit::Headwear::Veiled {
        cap: Vec3::ONE,
        veil: Vec3::splat(0.4),
    };
    recolored.outfit = Some(recipe);
    let other = base.clone().dressed(Wardrobe::Courtier);
    let pirate = base.dressed(Wardrobe::Pirate);
    let looks = [plain, veiled, recolored, other, pirate];
    let expected: Vec<_> = looks
        .iter()
        .map(|look| {
            let (_, rig, _, _) = spawn_one(look);
            super::hair_contact::authored_points(rig.hair.as_ref().expect("long fall"))
        })
        .collect();
    assert_ne!(
        expected[0], expected[1],
        "fixture must change actual hanging roots"
    );
    assert_eq!(expected[0], expected[3]);
    assert_eq!(expected[1], expected[2]);
    assert_ne!(expected[0], expected[4]);
    assert_ne!(expected[1], expected[4]);
    for order in [[0, 1, 4, 2, 3, 4, 0], [4, 1, 0, 4, 3, 2, 1]] {
        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
        let mut meshes = Assets::<Mesh>::default();
        let mut world = World::new();
        let mut cached = [None, None, None];
        for index in order {
            let parent = world.spawn(Transform::default()).id();
            let mut queue = bevy::ecs::world::CommandQueue::default();
            let rig = spawn(
                &mut Commands::new(&mut queue, &world),
                &mut library,
                &mut meshes,
                parent,
                &looks[index],
            );
            queue.apply(&mut world);
            let hair = rig.hair.as_ref().expect("cap must retain loose hair");
            let authored = super::hair_contact::authored_points(hair);
            assert_eq!(
                authored, expected[index],
                "stale cache for {order:?}/{index}"
            );
            let handles = super::hair_contact::source_meshes(hair);
            let family = if index == 4 {
                2
            } else {
                usize::from(index == 1 || index == 2)
            };
            if let Some(prior) = &cached[family] {
                assert_eq!(prior, &handles, "same fitted geometry must reuse source");
            }
            cached[family] = Some(handles);
            // Every crown vertex remains pinned after initial body contact.
            let (entity, _) = rig
                .drapes
                .iter()
                .find(|(_, kind)| *kind == Drape::Hair)
                .unwrap();
            let points = points_under(&world, &meshes, *entity);
            let (attached, _) = super::hair_contact::attachment_witnesses(hair);
            assert_eq!(points.len(), authored.len());
            for ((point, rest), attached) in points.iter().zip(&authored).zip(attached) {
                if attached {
                    assert!(point.distance(*rest) < 1e-5);
                }
            }
        }
        assert_ne!(cached[0], cached[1], "bare and capped roots cannot alias");
        assert_ne!(cached[0], cached[2], "bare and tricorn roots cannot alias");
        assert_ne!(
            cached[1], cached[2],
            "veiled and tricorn roots cannot alias"
        );
    }
}

#[test]
fn witch_hat_loose_hair_cache_is_separate_from_bare_and_veiled_in_both_orders() {
    let base = Look::with_choice(
        CreatureModel::Human,
        22,
        Some(Variant {
            woman: true,
            hair: 0,
            ..default()
        }),
    );
    let plain = base.clone().dressed(Wardrobe::Commoner);
    let veiled = base.clone().dressed(Wardrobe::Juliet);
    let mut recolored = veiled.clone();
    let mut recipe = outfit::Outfit::worn(&recolored);
    recipe.head = outfit::Headwear::Veiled {
        cap: Vec3::ONE,
        veil: Vec3::splat(0.4),
    };
    recolored.outfit = Some(recipe);
    let other = base.clone().dressed(Wardrobe::Courtier);
    let pirate = base.clone().dressed(Wardrobe::Pirate);
    let witch = base.dressed(Wardrobe::Witch);
    let looks = [plain, veiled, recolored, other, witch, pirate];
    let expected: Vec<_> = looks
        .iter()
        .map(|look| {
            let (_, rig, _, _) = spawn_one(look);
            super::hair_contact::authored_points(rig.hair.as_ref().expect("long fall"))
        })
        .collect();
    assert_ne!(
        expected[0], expected[1],
        "fixture must change actual hanging roots"
    );
    assert_eq!(expected[0], expected[3]);
    assert_eq!(expected[1], expected[2]);
    assert_ne!(expected[0], expected[4]);
    assert_ne!(expected[1], expected[4]);
    assert_ne!(expected[4], expected[5]);
    for order in [[0, 1, 4, 5, 2, 3, 4, 5, 0], [5, 4, 1, 0, 5, 4, 3, 2, 1]] {
        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
        let mut meshes = Assets::<Mesh>::default();
        let mut world = World::new();
        let mut cached = [None, None, None, None];
        for index in order {
            let parent = world.spawn(Transform::default()).id();
            let mut queue = bevy::ecs::world::CommandQueue::default();
            let rig = spawn(
                &mut Commands::new(&mut queue, &world),
                &mut library,
                &mut meshes,
                parent,
                &looks[index],
            );
            queue.apply(&mut world);
            let hair = rig.hair.as_ref().expect("cap must retain loose hair");
            let authored = super::hair_contact::authored_points(hair);
            assert_eq!(
                authored, expected[index],
                "stale cache for {order:?}/{index}"
            );
            let handles = super::hair_contact::source_meshes(hair);
            let family = if index >= 4 {
                index - 2
            } else {
                usize::from(index == 1 || index == 2)
            };
            if let Some(prior) = &cached[family] {
                assert_eq!(prior, &handles, "same fitted geometry must reuse source");
            }
            cached[family] = Some(handles);
            // Every crown vertex remains pinned after initial body contact.
            let (entity, _) = rig
                .drapes
                .iter()
                .find(|(_, kind)| *kind == Drape::Hair)
                .unwrap();
            let points = points_under(&world, &meshes, *entity);
            let (attached, _) = super::hair_contact::attachment_witnesses(hair);
            assert_eq!(points.len(), authored.len());
            for ((point, rest), attached) in points.iter().zip(&authored).zip(attached) {
                if attached {
                    assert!(point.distance(*rest) < 1e-5);
                }
            }
        }
        assert_ne!(cached[2], cached[3], "witch and tricorn roots cannot alias");
        assert_ne!(cached[0], cached[1], "bare and capped roots cannot alias");
        assert_ne!(
            cached[0], cached[2],
            "bare and witch_hat roots cannot alias"
        );
        assert_ne!(
            cached[1], cached[2],
            "veiled and witch_hat roots cannot alias"
        );
    }
}

#[test]
fn yeti_hand_claws_are_attached_to_the_emitted_hand() {
    assert_native_claw_attachment(CreatureModel::Yeti, &[J::HandL, J::HandR]);
}

#[test]
fn bare_toe_claws_are_attached_to_the_emitted_foot() {
    for model in [CreatureModel::Troll, CreatureModel::Yeti] {
        assert_native_claw_attachment(model, &[J::FootL, J::FootR]);
    }
}

fn assert_native_claw_attachment(model: CreatureModel, joints: &[J]) {
    use bevy::math::Affine3A;
    use bevy::mesh::VertexAttributeValues;

    // Work on emitted triangles, including nested/scaled extremity mesh children.
    // Do not use the production surface query or its root placement recipe.
    fn collect(
        world: &World,
        meshes: &Assets<Mesh>,
        entity: Entity,
        frame: Affine3A,
        bone: Vec3,
        claws: &mut Vec<[Vec3; 3]>,
        support: &mut Vec<[Vec3; 3]>,
    ) {
        let frame = frame
            * world
                .get::<Transform>(entity)
                .map(Transform::compute_affine)
                .unwrap_or_default();
        if let Some(mesh) = world.get::<Mesh3d>(entity).and_then(|m| meshes.get(&m.0)) {
            if let (
                Some(VertexAttributeValues::Float32x3(points)),
                Some(VertexAttributeValues::Float32x4(colors)),
            ) = (
                mesh.attribute(Mesh::ATTRIBUTE_POSITION),
                mesh.attribute(Mesh::ATTRIBUTE_COLOR),
            ) {
                let indices: Vec<usize> = mesh
                    .indices()
                    .map(|indices| indices.iter().collect())
                    .unwrap_or_else(|| (0..points.len()).collect());
                for face in indices.as_chunks::<3>().0 {
                    let is_bone = |i: usize| {
                        let c = colors[i];
                        Vec3::new(c[0], c[1], c[2]).normalize().distance(bone) < 0.001
                    };
                    let triangle = [face[0], face[1], face[2]]
                        .map(|i| frame.transform_point3(Vec3::from(points[i])));
                    // Ignore zero-area cone tip triangles.
                    if (triangle[1] - triangle[0])
                        .cross(triangle[2] - triangle[0])
                        .length_squared()
                        < 1e-16
                    {
                        continue;
                    }
                    if face.iter().all(|i| is_bone(*i)) {
                        claws.push(triangle);
                    } else {
                        assert!(face.iter().all(|i| !is_bone(*i)), "mixed support/claw face");
                        support.push(triangle);
                    }
                }
            }
        }
        if let Some(children) = world.get::<Children>(entity) {
            for child in children.iter() {
                collect(world, meshes, child, frame, bone, claws, support);
            }
        }
    }

    // Segment/triangle intersection; shared endpoints count as contact.
    fn pierces(a: Vec3, b: Vec3, triangle: [Vec3; 3]) -> bool {
        let direction = b - a;
        let e1 = triangle[1] - triangle[0];
        let e2 = triangle[2] - triangle[0];
        let p = direction.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-12 {
            return false;
        }
        let s = a - triangle[0];
        let u = s.dot(p) / det;
        let q = s.cross(e1);
        let v = direction.dot(q) / det;
        let t = e2.dot(q) / det;
        let epsilon = 1e-5;
        u >= -epsilon
            && v >= -epsilon
            && u + v <= 1.0 + epsilon
            && t >= -epsilon
            && t <= 1.0 + epsilon
    }
    fn intersects(a: [Vec3; 3], b: [Vec3; 3]) -> bool {
        (0..3).any(|i| pierces(a[i], a[(i + 1) % 3], b) || pierces(b[i], b[(i + 1) % 3], a))
    }

    let linear = Color::srgb(BONE.x, BONE.y, BONE.z).to_linear();
    let bone = Vec3::new(linear.red, linear.green, linear.blue).normalize();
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
            for &joint in joints {
                let mut claws = Vec::new();
                let mut support = Vec::new();
                collect(
                    &world,
                    &meshes,
                    rig.joint(joint).unwrap(),
                    Affine3A::IDENTITY,
                    bone,
                    &mut claws,
                    &mut support,
                );
                assert!(!support.is_empty(), "positive emitted support witness");
                assert!(!claws.is_empty(), "positive emitted claw witness");

                // Weld duplicate face vertices geometrically, not by mesh index:
                // flat-shaded prism faces duplicate their corner vertices.
                let mut unseen = vec![true; claws.len()];
                let mut components = Vec::new();
                while let Some(start) = unseen.iter().position(|v| *v) {
                    unseen[start] = false;
                    let mut component = vec![start];
                    let mut cursor = 0;
                    while cursor < component.len() {
                        let current = claws[component[cursor]];
                        for next in 0..claws.len() {
                            if unseen[next]
                                && current.iter().any(|a| {
                                    claws[next].iter().any(|b| a.distance_squared(*b) < 1e-12)
                                })
                            {
                                unseen[next] = false;
                                component.push(next);
                            }
                        }
                        cursor += 1;
                    }
                    components.push(component);
                }
                assert_eq!(
                    components.len(),
                    3,
                    "three separate claws: {model:?}/{woman}/{build}/{joint:?}"
                );
                for (index, component) in components.iter().enumerate() {
                    assert!(component.iter().any(|i| support.iter().any(|surface|
                        intersects(claws[*i], *surface))),
                        "claw {index} must intersect the actual support surface: {model:?}/{woman}/{build}/{joint:?}");
                    if matches!(joint, J::FootL | J::FootR) {
                        // Attachment alone admits claws buried in a foot or only
                        // crossing its sole. Each toe claw must emerge in front
                        // of the emitted foot silhouette, independently of the
                        // production ray query and its proposed root locations.
                        let toe_front = support
                            .iter()
                            .flatten()
                            .map(|v| v.z)
                            .fold(f32::NEG_INFINITY, f32::max);
                        let tip = component
                            .iter()
                            .flat_map(|i| claws[*i])
                            .map(|v| v.z)
                            .fold(f32::NEG_INFINITY, f32::max);
                        assert!(tip > toe_front + 0.002,
                            "claw {index} must emerge beyond toe front: tip={tip}, front={toe_front}, {model:?}/{woman}/{build}/{joint:?}");
                        let sole = support
                            .iter()
                            .flatten()
                            .map(|v| v.y)
                            .fold(f32::INFINITY, f32::min);
                        let lowest_claw = component
                            .iter()
                            .flat_map(|i| claws[*i])
                            .map(|v| v.y)
                            .fold(f32::INFINITY, f32::min);
                        assert!(lowest_claw >= sole - 0.001,
                            "claw must not extend below the emitted sole: {model:?}/{woman}/{build}/{joint:?}");
                    }
                }
            }
        }
    }
}
#[test]
fn spiked_bracers_follow_outfit_ownership_and_release_the_glove_slot() {
    use outfit::{ForearmBindings, LeatherBindingCut};
    use tor_protocol::livery::{Livery, Rgb};

    let bile = Look::of(CreatureModel::BileDemon, 42);
    let native = outfit::Outfit::native(&bile);
    assert!(matches!(
        native.details.forearm_bindings,
        Some(ForearmBindings::Leather { cut: LeatherBindingCut::SpikedBracer, .. })
    ));
    let binding = ForearmBindings::Leather {
        cut: LeatherBindingCut::SpikedBracer,
        leather: Vec3::new(0.27, 0.18, 0.10),
        metal: Vec3::Y,
    };
    let blue = Rgb::hex(0x0000dd);
    let dye = Livery { primary: Some(blue), secondary: Some(blue), leather: Some(blue), ..default() };
    let has_pigment = |samples: &[(Vec3, Vec3)], pigment: Vec3| {
        samples.iter().filter(|(_, c)| c.normalize_or_zero().distance(pigment) < 0.001).count()
    };
    for model in [CreatureModel::BileDemon, CreatureModel::Human] {
        for woman in [false, true] {
            let mut wearer = Look::preview_adjusted(model, 42, |v| v.woman = woman);
            let mut recipe = outfit::Outfit::native(&wearer);
            // Transfer to a physically exposed forearm, not underneath the
            // ordinary Human's default sleeve or another independent cuff.
            recipe.arms = outfit::Arms::Bare;
            recipe.cuffs = None;
            recipe.robe = None;
            recipe.trimmings.bracelets = None;
            recipe.details.forearm_bindings = Some(binding);
            wearer.outfit = Some(recipe);
            let (world, rig, _, meshes) = spawn_one(&wearer);
            for kind in super::geometry::equipment_gloves::GloveAppearance::ALL {
                let mut gear = outfit::Equipment::default();
                gear.select_finished(kind.name(), Some(dye)).unwrap();
                let covered = wearer.clone().equipped(gear);
                assert!(outfit::Outfit::worn(&covered).details.forearm_bindings.is_none());
                let (worn_world, worn_rig, _, worn_meshes) = spawn_one(&covered);
                let restored = covered.equipped(outfit::Equipment::default());
                let (restored_world, restored_rig, _, restored_meshes) = spawn_one(&restored);
                for (fore, hand) in [(J::ForeL, J::HandL), (J::ForeR, J::HandR)] {
                    let baseline = joint_surface_samples_in(&world, &rig, &meshes, fore, true);
                    let equipped = joint_surface_samples_in(&worn_world, &worn_rig, &worn_meshes, fore, true);
                    let after = joint_surface_samples_in(&restored_world, &restored_rig, &restored_meshes, fore, true);
                    assert_eq!(rig.rest[hand as usize], worn_rig.rest[hand as usize]);
                    assert!(has_pigment(&baseline, Vec3::Y) > 40, "missing native or transferred bracer: {model:?}/{woman}/{fore:?}");
                    assert_eq!(has_pigment(&equipped, Vec3::Y), 0, "concealed bracer: {model:?}/{woman}/{fore:?}");
                    assert!(has_pigment(&equipped, Vec3::Z) > 300, "missing glove cuff: {model:?}/{woman}/{kind:?}/{fore:?}");
                    assert_eq!(surface_signature(after), surface_signature(baseline));
                }
            }
        }
    }
}

#[test]
fn bile_demon_robe_and_plate_keep_distinct_fitted_arm_layers() {
    use outfit::{Equipment, ForearmBindings, LeatherBindingCut};
    use tor_protocol::livery::{Livery, Metal, Rgb};

    let blue = Rgb::hex(0x0000dd);
    let robe = Livery {
        primary: Some(blue),
        trim: Some(Rgb::hex(0xdd0000)),
        ..default()
    };
    let plate = Livery { metal: Some(Metal::Bronze), ..default() };
    let color = super::geometry::insignia::metal(Metal::Bronze);
    let linear = Color::srgb(color.x, color.y, color.z).to_linear();
    let bronze = Vec3::new(linear.red, linear.green, linear.blue).normalize();
    let pigment_count = |samples: &[(Vec3, Vec3)], pigment: Vec3| {
        samples.iter().filter(|(_, color)| {
            color.normalize_or_zero().distance(pigment) < 0.001
        }).count()
    };
    for woman in [false, true] {
        let mut wearer = Look::preview_adjusted(CreatureModel::BileDemon, 42, |l| {
            l.woman = woman;
        });
        let mut recipe = outfit::Outfit::native(&wearer);
        recipe.details.forearm_bindings = Some(ForearmBindings::Leather {
            cut: LeatherBindingCut::SpikedBracer,
            leather: Vec3::new(0.27, 0.18, 0.10),
            metal: Vec3::Y,
        });
        wearer.outfit = Some(recipe);
        let mut robes = Equipment::default();
        robes.select_finished("robe", Some(robe)).unwrap();
        robes.select_finished("plate-mail", Some(plate)).unwrap();
        let layered = wearer.clone().equipped(robes);
        let mut armor = Equipment::default();
        armor.select_finished("plate-mail", Some(plate)).unwrap();
        let armored = layered.clone().equipped(armor);
        let restored = armored.clone().equipped(Equipment::default());
        let (native_world, native_rig, _, native_meshes) = spawn_one(&wearer);
        let (robe_world, robe_rig, _, robe_meshes) = spawn_one(&layered);
        let (plate_world, plate_rig, _, plate_meshes) = spawn_one(&armored);
        let (back_world, back_rig, _, back_meshes) = spawn_one(&restored);
        for joint in [J::ArmL, J::ArmR, J::ForeL, J::ForeR] {
            let native = joint_surface_samples_in(&native_world, &native_rig, &native_meshes, joint, true);
            let robe = joint_surface_samples_in(&robe_world, &robe_rig, &robe_meshes, joint, true);
            let plate = joint_surface_samples_in(&plate_world, &plate_rig, &plate_meshes, joint, true);
            let back = joint_surface_samples_in(&back_world, &back_rig, &back_meshes, joint, true);
            assert!(pigment_count(&robe, Vec3::Z) > 1000, "missing fitted robe: {woman}/{joint:?}");
            assert!(pigment_count(&robe, bronze) > 100, "missing retained plate: {woman}/{joint:?}");
            assert!(pigment_count(&plate, bronze) > 100, "missing visible plate: {woman}/{joint:?}");
            assert_eq!(pigment_count(&plate, Vec3::Z), 0);
            assert_eq!(pigment_count(&robe, Vec3::Y), 0);
            assert_eq!(pigment_count(&plate, Vec3::Y), 0);
            if matches!(joint, J::ForeL | J::ForeR) {
                assert!(pigment_count(&native, Vec3::Y) > 40);
                assert!(pigment_count(&robe, Vec3::X) > 100, "missing lined cuff trim");
            }
            assert_eq!(surface_signature(native), surface_signature(back));
        }
    }
}

#[test]
fn bile_demon_wrapping_replaces_decorative_bracers_with_actual_windings() {
    use outfit::{Equipment, ForearmBindings, LeatherBindingCut};
    use tor_protocol::livery::{Livery, Rgb};

    let mut wearer = Look::preview_adjusted(CreatureModel::BileDemon, 42, |l| l.woman = true);
    let mut recipe = outfit::Outfit::native(&wearer);
    recipe.details.forearm_bindings = Some(ForearmBindings::Leather {
        cut: LeatherBindingCut::SpikedBracer,
        leather: Vec3::new(0.27, 0.18, 0.10),
        metal: Vec3::Y,
    });
    wearer.outfit = Some(recipe);
    let dye = Livery { primary: Some(Rgb::hex(0x3366ff)), ..default() };
    let mut gear = Equipment::default();
    gear.select_finished("mummy-wrapping", Some(dye)).unwrap();
    let wrapped = wearer.clone().equipped(gear);
    let restored = wrapped.clone().equipped(Equipment::default());
    let (native_world, native_rig, _, native_meshes) = spawn_one(&wearer);
    let (wrap_world, wrap_rig, _, wrap_meshes) = spawn_one(&wrapped);
    let (back_world, back_rig, _, back_meshes) = spawn_one(&restored);
    let cloth = outfit::outerwear::OuterwearAppearance::MummyWrapping.recipe_dyed(Some(dye)).cloth;
    let band_colors: Vec<_> = (0..4).map(|band| {
        let c = cloth * (0.78 + 0.07 * band as f32);
        let linear = Color::srgb(c.x, c.y, c.z).to_linear();
        Vec3::new(linear.red, linear.green, linear.blue).normalize()
    }).collect();
    for joint in [J::ArmL, J::ArmR, J::ForeL, J::ForeR] {
        let native = joint_surface_samples_in(&native_world, &native_rig, &native_meshes, joint, true);
        let wrap = joint_surface_samples_in(&wrap_world, &wrap_rig, &wrap_meshes, joint, true);
        let back = joint_surface_samples_in(&back_world, &back_rig, &back_meshes, joint, true);
        // Mesh upload shares identical vertices; check each authored band
        // pigment independently rather than requiring triangle-stream counts.
        for (band, pigment) in band_colors.iter().enumerate() {
            let count = wrap.iter().filter(|(_, c)|
                c.normalize_or_zero().distance(*pigment) < 0.001
            ).count();
            assert!(count >= 48, "missing winding {band}: {joint:?}, {count} vertices");
            eprintln!("winding {joint:?}/{band}: {count} distinct vertices");
        }
        assert!(!wrap.iter().any(|(_, c)| c.normalize_or_zero().distance(Vec3::Y) < 0.001));
        assert_eq!(surface_signature(native), surface_signature(back));
    }
}

#[test]
fn salamander_arm_material_and_outer_covering_follow_equipped_layers() {
    use outfit::Equipment;
    use tor_protocol::livery::{Livery, Metal, Rgb};

    let robe = Livery {
        primary: Some(Rgb::hex(0x0000dd)),
        trim: Some(Rgb::hex(0xdd0000)),
        ..default()
    };
    let plate = Livery { metal: Some(Metal::Bronze), ..default() };
    let wrap = Livery { primary: Some(Rgb::hex(0x3366ff)), ..default() };
    let pigment = |color: Vec3| {
        let linear = Color::srgb(color.x, color.y, color.z).to_linear();
        Vec3::new(linear.red, linear.green, linear.blue).normalize()
    };
    let bronze = pigment(super::geometry::insignia::metal(Metal::Bronze));
    let cloth = outfit::outerwear::OuterwearAppearance::MummyWrapping
        .recipe_dyed(Some(wrap))
        .cloth;
    let winding_colors: Vec<_> = (0..4)
        .map(|band| pigment(cloth * (0.78 + 0.07 * band as f32)))
        .collect();
    let count = |samples: &[(Vec3, Vec3)], color: Vec3| {
        samples.iter().filter(|(_, c)| c.normalize_or_zero().distance(color) < 0.001).count()
    };
    for (woman, build) in [(false, 0), (true, 2)] {
        let wearer = Look::preview_adjusted(CreatureModel::Salamander, 42, |v| {
            v.woman = woman;
            v.build = build;
        });
        let (native_world, native_rig, _, native_meshes) = spawn_one(&wearer);
        let mut armor = Equipment::default();
        armor.select_finished("plate-mail", Some(plate)).unwrap();
        let armored = wearer.clone().equipped(armor);
        armor.select_finished("robe", Some(robe)).unwrap();
        let layered = wearer.clone().equipped(armor);
        let mut wraps = Equipment::default();
        wraps.select_finished("mummy-wrapping", Some(wrap)).unwrap();
        let wrapped = wearer.clone().equipped(wraps);
        let restored = wrapped.clone().equipped(Equipment::default());
        let (plate_world, plate_rig, _, plate_meshes) = spawn_one(&armored);
        let (robe_world, robe_rig, _, robe_meshes) = spawn_one(&layered);
        let (wrap_world, wrap_rig, _, wrap_meshes) = spawn_one(&wrapped);
        let (restored_world, restored_rig, _, restored_meshes) = spawn_one(&restored);
        for joint in [J::ArmL, J::ArmR, J::ForeL, J::ForeR] {
            let native = joint_surface_samples_in(&native_world, &native_rig, &native_meshes, joint, true);
            let plate = joint_surface_samples_in(&plate_world, &plate_rig, &plate_meshes, joint, true);
            let robe = joint_surface_samples_in(&robe_world, &robe_rig, &robe_meshes, joint, true);
            let wraps = joint_surface_samples_in(&wrap_world, &wrap_rig, &wrap_meshes, joint, true);
            let back = joint_surface_samples_in(&restored_world, &restored_rig, &restored_meshes, joint, true);
            assert!(count(&plate, bronze) > 100, "missing plate {woman}/{joint:?}");
            assert!(count(&robe, bronze) > 100, "missing retained armour {woman}/{joint:?}");
            assert!(count(&robe, Vec3::Z) > 1000, "missing robe {woman}/{joint:?}");
            assert_eq!(count(&plate, Vec3::Z), 0);
            if matches!(joint, J::ForeL | J::ForeR) {
                assert!(count(&robe, Vec3::X) > 100, "missing lined cuff trim");
            }
            for &winding in &winding_colors {
                assert!(count(&wraps, winding) >= 48, "missing winding {woman}/{joint:?}");
            }
            assert_eq!(surface_signature(native), surface_signature(back));
            assert_eq!(native_rig.rest[joint as usize], robe_rig.rest[joint as usize]);
        }
    }
}

#[test]
fn salamander_worn_gloves_keep_their_cuffs_on_the_actual_forearm() {
    use super::geometry::equipment_gloves::GloveAppearance;
    for woman in [false, true] {
        for build in [0, 2] {
            let native = Look::preview_adjusted(CreatureModel::Salamander, 42, |v| {
                v.woman = woman;
                v.build = build;
            });
            let (native_world, native_rig, _, native_meshes) = spawn_one(&native);
            // A pure channel identifies both the outer cloth and darker
            // lining without depending on sRGB conversion or baked shading.
            let blue = tor_protocol::livery::Rgb::hex(0x0000dd);
            let dye = tor_protocol::livery::Livery {
                primary: Some(blue),
                secondary: Some(blue),
                leather: Some(blue),
                ..default()
            };

            for kind in GloveAppearance::ALL {
                let mut gear = outfit::Equipment::default();
                gear.select_finished(kind.name(), Some(dye)).unwrap();
                let look = native.clone().equipped(gear);
                let (world, rig, _, meshes) = spawn_one(&look);
                for (forearm, hand) in [(J::ForeL, J::HandL), (J::ForeR, J::HandR)] {
                    let wrist = rig.rest[hand as usize];
                    assert_eq!(wrist, native_rig.rest[hand as usize]);
                    let axis = -wrist.normalize();
                    let is_cuff =
                        |pigment: Vec3| pigment.normalize_or_zero().distance(Vec3::Z) < 0.001;
                    let baseline = joint_surface_samples_in(
                        &native_world,
                        &native_rig,
                        &native_meshes,
                        forearm,
                        true,
                    );
                    assert!(!baseline.iter().any(|(_, pigment)| is_cuff(*pigment)));
                    let samples = joint_surface_samples_in(&world, &rig, &meshes, forearm, true);
                    let count = samples.len();
                    assert!(count > baseline.len() + 1000, "missing cuff surface");
                    let cuff: Vec<_> = samples
                        .into_iter()
                        .filter(|(_, pigment)| is_cuff(*pigment))
                        .map(|(pos, _)| pos)
                        .collect();
                    assert!(
                        cuff.len() > 300,
                        "{kind:?}/{woman}/{build}/{forearm:?}: {} of {count} (native {})",
                        cuff.len(),
                        baseline.len()
                    );
                    // Rigid parts are artistically widened at attachment, while
                    // the hand socket retains its authored position. Compare
                    // the cuff's axial reach in the actual recipe frame.
                    let proportion = super::anatomy::storybook_part(rig.plan, forearm);
                    let (low, high) = cuff
                        .iter()
                        .map(|p| (*p / proportion - wrist).dot(axis))
                        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), y| {
                            (lo.min(y), hi.max(y))
                        });
                    assert!(
                        low > -0.005 && low < 0.04 && high > 0.045 && high < 0.15,
                        "{kind:?}/{woman}/{build}/{forearm:?}: {low}..{high}"
                    );
                }
            }
        }
    }
}

#[test]
fn low_shoes_do_not_create_boot_shafts_on_fitted_legs() {
    let shoe_color = Vec3::new(0.03, 0.08, 0.7);
    let tag = |color: Vec3| {
        let c = Color::srgb(color.x, color.y, color.z).to_linear();
        Vec3::new(c.red, c.green, c.blue).normalize()
    };
    let shoe_tag = tag(shoe_color);
    for woman in [false, true] {
        for build in [0, 2] {
            let variant = Variant {
                woman,
                build,
                ..default()
            };
            let donor = Look::with_choice(CreatureModel::Troll, 42, Some(variant));
            let recipe = outfit::Outfit::native(&donor);
            for model in [
                CreatureModel::Troll,
                CreatureModel::Human,
                CreatureModel::Orc,
            ] {
                let mut wearer = Look::with_choice(model, 42, Some(variant));
                // Distinct recipient pigment makes accidental donor skin a failure.
                wearer.skin = Vec3::new(0.67, 0.31, 0.12);
                let skin_tag = tag(wearer.skin);
                for sandal in [false, true] {
                    let mut low_shoes = recipe;
                    low_shoes.feet = outfit::Feet::Shoes(outfit::Shoes {
                        color: shoe_color,
                        heel: woman,
                        sandal,
                        straps: 0.0,
                    });
                    wearer.outfit = Some(low_shoes);
                    for (shin, foot) in [(J::ShinL, J::FootL), (J::ShinR, J::FootR)] {
                        let calf = joint_surface_samples(&wearer, shin);
                        assert!(calf.len() > 100, "positive emitted calf witness");
                        let is_shoe = |c: Vec3| c.normalize().distance(shoe_tag) < 0.001;
                        let is_skin = |c: Vec3| c.normalize().distance(skin_tag) < 0.001;
                        assert!(calf.iter().any(|(p, c)| p.y > -0.30 && is_skin(*c)),
                            "fitted calf must retain wearer skin: {model:?}/{woman}/{build}/{shin:?}");
                        // A zero-rise shoe has a narrow ankle band above its upper,
                        // not a boot shaft reaching up to -0.24.
                        let upper_shoe: Vec<_> = calf
                            .iter()
                            .filter(|(p, c)| p.y > -0.30 && is_shoe(*c))
                            .collect();
                        assert!(upper_shoe.is_empty(),
                            "low shoe emitted {} boot-shaft vertices above ankle: {model:?}/{woman}/{build}/{sandal}/{shin:?}", upper_shoe.len());
                        assert!(
                            calf.iter().any(|(p, c)| p.y < -0.30 && is_shoe(*c)),
                            "low shoe must retain its actual ankle strap"
                        );
                        let shoe = joint_surface_samples(&wearer, foot);
                        assert!(
                            shoe.len() > 100
                                && shoe.iter().any(|(_, c)| c.normalize().distance(tag(shoe_color * 0.6)) < 0.001),
                            "shoe sole must remain: {model:?}/{woman}/{build}/{sandal}/{foot:?}, vertices {}", shoe.len()
                        );
                        if sandal {
                            assert!(
                                shoe.iter().any(|(_, c)| is_skin(*c)),
                                "sandal upper must expose the recipient skin"
                            );
                        }
                    }
                    // Actual native boots still own shafts, independent of leg
                    // pigment. Equipping/removing boots restores the same shoe.
                    let original = surface_signature(joint_surface_samples(&wearer, J::ShinL));
                    let mut booted = wearer.clone();
                    booted.outfit.as_mut().unwrap().feet = outfit::Feet::Boots(outfit::Boots {
                        material: outfit::BootMaterial::Soft,
                        color: outfit::Pigment::Fixed(shoe_color),
                        tall: false,
                        heel: woman,
                        buckles: false,
                        cuffed: false,
                    });
                    assert!(
                        joint_surface_samples(&booted, J::ShinL)
                            .iter()
                            .any(|(p, c)| p.y > -0.30 && c.normalize().distance(shoe_tag) < 0.001),
                        "positive native boot shaft witness"
                    );
                    for name in ["boots", "combat-boots"] {
                        let mut gear = Equipment::default();
                        gear.select(name).unwrap();
                        let equipped = wearer.clone().equipped(gear);
                        let covered = joint_surface_samples(&equipped, J::ShinL);
                        assert!(covered.len() > 100);
                        assert!(
                            covered
                                .iter()
                                .all(|(_, c)| c.normalize().distance(shoe_tag) >= 0.001),
                            "equipment boots replace the shoe and its ankle strap"
                        );
                        let restored = equipped.equipped(Equipment::default());
                        assert_eq!(
                            surface_signature(joint_surface_samples(&restored, J::ShinL)),
                            original,
                            "removing equipment boots must restore low shoes"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn armored_wardrobe_keeps_low_shoes_separate_from_leg_armor() {
    for wardrobe in [Wardrobe::Witch, Wardrobe::Princess] {
        let base = Look::with_choice(
            CreatureModel::Human,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        )
        .dressed(wardrobe);
        let mut gear = Equipment::default();
        gear.select("plate-mail").unwrap();
        let dressed = base.equipped(gear);
        let resolved = outfit::Composition::resolve(&dressed).outfit;
        assert!(matches!(resolved.legs, outfit::Legs::Plate));
        let outfit::Feet::Shoes(shoes) = resolved.feet else {
            panic!("positive low shoe recipe");
        };
        assert_eq!(shoes.straps, 0.0);
        let color = Color::srgb(shoes.color.x, shoes.color.y, shoes.color.z).to_linear();
        let tag = Vec3::new(color.red, color.green, color.blue).normalize();
        for joint in [J::ShinL, J::ShinR] {
            let calf = joint_surface_samples(&dressed, joint);
            let shoe: Vec<_> = calf
                .iter()
                .filter(|(_, c)| c.normalize().distance(tag) < 0.001)
                .collect();
            assert!(!shoe.is_empty(), "ankle strap remains present");
            assert!(
                shoe.iter().all(|(p, _)| p.y < -0.30),
                "low shoe must not become a boot under plate mail: {wardrobe:?}/{joint:?}"
            );
        }
    }
}

/// Separate a marked fitting from its actual underlying joint triangles.
fn colored_joint_triangles(
    world: &World,
    rig: &Rig,
    meshes: &Assets<Mesh>,
    joint: J,
    tag: Vec3,
) -> (Vec<[Vec3; 3]>, Vec<[Vec3; 3]>) {
    use bevy::mesh::VertexAttributeValues;
    let mut bands = Vec::new();
    let mut support = Vec::new();
    for child in world
        .get::<Children>(rig.joint(joint).unwrap())
        .unwrap()
        .iter()
    {
        let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
            continue;
        };
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("colors");
        };
        let frame = world.get::<Transform>(child).unwrap().compute_affine();
        let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
        for ids in indices.as_chunks::<3>().0 {
            let tri = ids.map(|i| frame.transform_point3(Vec3::from(pos[i])));
            let is_band = ids.iter().all(|i| {
                Vec3::new(colors[*i][0], colors[*i][1], colors[*i][2])
                    .normalize()
                    .distance(tag)
                    < 0.001
            });
            if is_band {
                bands.push(tri);
            } else {
                support.push(tri);
            }
        }
    }
    (bands, support)
}

/// Radius of the outermost emitted supporting triangle on a horizontal ray.
fn supporting_radius(support: &[[Vec3; 3]], at: Vec3) -> Option<f32> {
    let origin = Vec3::Y * at.y;
    let ray = at.xz().normalize();
    let ray = Vec3::new(ray.x, 0.0, ray.y);
    support
        .iter()
        .filter_map(|tri| {
            let a = tri[0];
            let e1 = tri[1] - a;
            let e2 = tri[2] - a;
            let h = ray.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-9 {
                return None;
            }
            let s = origin - a;
            let u = s.dot(h) / det;
            let q = s.cross(e1);
            let v = ray.dot(q) / det;
            let t = e2.dot(q) / det;
            (u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 && t >= 0.0).then_some(t)
        })
        .reduce(f32::max)
}

#[test]
fn sandal_bands_follow_actual_calf_and_leg_armor() {
    let color = Vec3::new(0.03, 0.08, 0.7);
    let c = Color::srgb(color.x, color.y, color.z).to_linear();
    let tag = Vec3::new(c.red, c.green, c.blue).normalize();
    for model in [CreatureModel::Human, CreatureModel::Orc] {
        for woman in [false, true] {
            for build in [0, 2] {
                for plate in [false, true] {
                    let mut look = Look::with_choice(
                        model,
                        42,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    )
                    .dressed(Wardrobe::Goddess);
                    let recipe = look.outfit.as_mut().unwrap();
                    recipe.feet = outfit::Feet::Shoes(outfit::Shoes {
                        color,
                        heel: woman,
                        sandal: true,
                        straps: 1.0,
                    });
                    if plate {
                        recipe.legs = outfit::Legs::Plate;
                    }
                    let (world, rig, _, meshes) = spawn_one(&look);
                    for joint in [J::ShinL, J::ShinR] {
                        let (bands, support) =
                            colored_joint_triangles(&world, &rig, &meshes, joint, tag);
                        assert!(
                            bands.len() >= 300 && support.len() > 100,
                            "positive complete geometry"
                        );
                        // Independently intersect the emitted supporting mesh, including
                        // the actual calf contour and any retained leg-armor surfaces.
                        let mut intervals = Vec::new();
                        let mut minimum = f32::INFINITY;
                        let mut maximum = f32::NEG_INFINITY;
                        for tri in bands {
                            let center = (tri[0] + tri[1] + tri[2]) / 3.0;
                            intervals.push((
                                tri.iter().map(|p| p.y).fold(f32::INFINITY, f32::min),
                                tri.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max),
                            ));
                            for at in [
                                tri[0],
                                tri[1],
                                tri[2],
                                center,
                                (tri[0] + tri[1]) * 0.5,
                                (tri[1] + tri[2]) * 0.5,
                                (tri[2] + tri[0]) * 0.5,
                            ] {
                                assert!(
                                    at.y > -0.4,
                                    "strap stays above the separately articulated shoe"
                                );
                                let r=supporting_radius(&support, at).unwrap_or_else(|| panic!("band has no calf support at {at:?}: {model:?}/{woman}/{build}/{plate}/{joint:?}"));
                                let gap = at.xz().length() - r;
                                minimum = minimum.min(gap);
                                maximum = maximum.max(gap);
                            }
                        }
                        intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
                        let mut levels: Vec<(f32, f32)> = Vec::new();
                        for (low, high) in intervals {
                            if let Some(last) =
                                levels.last_mut().filter(|last| low <= last.1 + 1e-5)
                            {
                                last.1 = last.1.max(high);
                            } else {
                                levels.push((low, high));
                            }
                        }
                        assert_eq!(levels.len(), 7, "seven independent strap stations");
                        let foot = if joint == J::ShinL {
                            J::FootL
                        } else {
                            J::FootR
                        };
                        let shoe_top = joint_surface_samples(&look, foot)
                            .into_iter()
                            .map(|(p, _)| p.y)
                            .fold(f32::NEG_INFINITY, f32::max);
                        assert!(
                            levels[0].0 > -0.4 + shoe_top + 0.002,
                            "lowest band clears actual shoe upper"
                        );
                        assert!(minimum >= -0.0005 && maximum <= 0.025,
                            "band must clear and follow actual support, gap {minimum}..{maximum}: {model:?}/{woman}/{build}/{plate}/{joint:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn bare_feet_have_one_continuous_skin_and_keep_the_contact_envelope() {
    let c = Color::srgb(BONE.x, BONE.y, BONE.z).to_linear();
    let bone = Vec3::new(c.red, c.green, c.blue).normalize();
    let mut failures = Vec::new();
    for model in [
        CreatureModel::Nymph,
        CreatureModel::Troll,
        CreatureModel::Human,
    ] {
        for woman in [false, true] {
            for build in 0..3 {
                let mut look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                let mut recipe = outfit::Outfit::native(&look);
                if model == CreatureModel::Human {
                    recipe.feet = outfit::Feet::Bare(outfit::Pigment::Skin(1.0));
                }
                look.outfit = Some(recipe);
                let body = anatomy::HumanoidBody::resolve(&look);
                let (world, rig, _, meshes) = spawn_one(&look);
                for joint in [J::FootL, J::FootR] {
                    let (claws, skin) = colored_joint_triangles(&world, &rig, &meshes, joint, bone);
                    assert!(
                        (100..=700).contains(&skin.len()),
                        "positive bounded skin triangle count: {}",
                        skin.len()
                    );
                    if model == CreatureModel::Troll {
                        assert!(!claws.is_empty(), "retain exposed toe claws");
                    } else {
                        assert!(claws.is_empty(), "no invented claws");
                    }
                    let scale = anatomy::storybook_part(Plan::Biped, joint);
                    let mut low = Vec3::splat(f32::INFINITY);
                    let mut high = Vec3::splat(f32::NEG_INFINITY);
                    for (center, radii) in body.feet {
                        low = low.min((center - radii) * scale);
                        high = high.max((center + radii) * scale);
                    }
                    let (actual_lo, actual_hi) = skin.iter().flatten().copied().fold(
                        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                        |(lo, hi), at| (lo.min(at), hi.max(at)),
                    );
                    // The neutral pose and cloth support use this authored envelope.
                    let envelope = (actual_lo - low).abs().max((actual_hi - high).abs());
                    let skin = visual_contact::PosedTriangles::new(
                        std::sync::Arc::new(skin),
                        bevy::math::Affine3A::IDENTITY,
                    );
                    let components = skin.closed_component_count();
                    if components != 1
                        || skin.closed_components().iter().any(Option::is_none)
                        || envelope.max_element() > 0.009
                        || envelope.y > 0.006
                    {
                        failures.push(format!(
                            "{model:?}/{woman}/{build}/{joint:?}: {components} closed, envelope {envelope:?}"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "one continuous foot skin within the existing envelope: {failures:?}"
    );
}

#[derive(Default)]
struct MarkedJointLayers {
    primary: Vec<[Vec3; 3]>,
    secondary: Vec<[Vec3; 3]>,
    support: Vec<[Vec3; 3]>,
}

/// Gather rigid ornaments and retained support in their owning joint frame.
/// Exclude other articulated joints and drapes. Pure test livery channels label
/// the actual attached surfaces, including nested rigid accessories.
fn marked_joint_layers(
    world: &World,
    rig: &Rig,
    meshes: &Assets<Mesh>,
    joint: J,
) -> MarkedJointLayers {
    use bevy::{math::Affine3A, mesh::VertexAttributeValues};
    fn visit(
        world: &World,
        meshes: &Assets<Mesh>,
        entity: Entity,
        frame: Affine3A,
        skip: &[Entity],
        layers: &mut MarkedJointLayers,
    ) {
        if skip.contains(&entity) {
            return;
        }
        let frame = frame * world.get::<Transform>(entity).unwrap().compute_affine();
        if let Some(mesh) = world.get::<Mesh3d>(entity).and_then(|m| meshes.get(&m.0)) {
            let Some(VertexAttributeValues::Float32x3(pos)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("positions")
            };
            let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("colors")
            };
            let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
            for ids in indices.as_chunks::<3>().0 {
                let triangle = ids.map(|i| frame.transform_point3(Vec3::from(pos[i])));
                let is_color = |channel| {
                    ids.iter().all(|i| {
                        let c = Vec3::new(colors[*i][0], colors[*i][1], colors[*i][2]).normalize();
                        c.distance(channel) < 0.001
                    })
                };
                if is_color(Vec3::Z) {
                    layers.primary.push(triangle);
                } else if is_color(Vec3::X) {
                    layers.secondary.push(triangle);
                } else {
                    layers.support.push(triangle);
                }
            }
        }
        if let Some(children) = world.get::<Children>(entity) {
            for child in children.iter() {
                visit(world, meshes, child, frame, skip, layers);
            }
        }
    }
    let owner = rig.joint(joint).unwrap();
    let skip: Vec<_> = rig
        .joints
        .iter()
        .flatten()
        .copied()
        .filter(|&entity| entity != owner)
        .chain(rig.drapes.iter().map(|(entity, _)| *entity))
        .collect();
    let mut layers = MarkedJointLayers::default();
    for child in world.get::<Children>(owner).unwrap().iter() {
        visit(world, meshes, child, Affine3A::IDENTITY, &skip, &mut layers);
    }
    layers
}

#[test]
fn native_studded_calf_wraps_follow_the_retained_shin() {
    use tor_protocol::livery::{Livery, Rgb};
    let colors = Livery {
        leather: Some(Rgb::hex(0x0000ff)),
        trim: Some(Rgb::hex(0xff0000)),
        ..Default::default()
    };
    let mut failures = Vec::new();
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::preview_adjusted(CreatureModel::Goblin, 42, |v| {
                v.woman = woman;
                v.build = build;
            })
            .liveried(Some(colors));
            let (world, rig, _, meshes) = spawn_one(&look);
            for shin in [J::ShinL, J::ShinR] {
                let MarkedJointLayers {
                    primary: wrap,
                    secondary: studs,
                    support,
                } = marked_joint_layers(&world, &rig, &meshes, shin);
                assert!(
                    wrap.len() > 100 && studs.len() > 100 && support.len() > 100,
                    "positive wrap, stud and calf geometry: {woman}/{build}/{shin:?}: {} {} {}",
                    wrap.len(),
                    studs.len(),
                    support.len()
                );
                let mut min = f32::INFINITY;
                let mut max = f32::NEG_INFINITY;
                for height in [-0.205, -0.235, -0.265, -0.295, -0.325, -0.355] {
                    for angle in 0..32 {
                        let t = angle as f32 * std::f32::consts::TAU / 32.0;
                        let ray = Vec3::new(t.sin(), height, t.cos());
                        let outer = supporting_radius(&wrap, ray).expect("complete wrap shell");
                        let skin =
                            supporting_radius(&support, ray).expect("actual supporting calf");
                        min = min.min(outer - skin);
                        max = max.max(outer - skin);
                    }
                }
                println!("wrap contact {woman}/{build}/{shin:?}: {min:.4}..{max:.4}");
                if min < -0.001 || max > 0.035 {
                    failures.push(format!("{woman}/{build}/{shin:?}: {min:.4}..{max:.4}"));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "studded wrap must fit the actual calf: {failures:?}"
    );
}

#[test]
fn studded_calf_wraps_are_wearer_independent_and_own_only_the_calf_slot() {
    use outfit::{BodyItem, CalfBindings, Feet, Legs, Pigment};
    use tor_protocol::livery::{Livery, Rgb};
    let livery = Livery {
        leather: Some(Rgb::hex(0x0000ff)),
        trim: Some(Rgb::hex(0xff0000)),
        ..Default::default()
    };
    for (model, woman) in [(CreatureModel::Goblin, true), (CreatureModel::Human, false)] {
        let mut look =
            Look::preview_adjusted(model, 42, |v| v.woman = woman).liveried(Some(livery));
        let mut recipe = outfit::Outfit::native(&look);
        if model == CreatureModel::Goblin {
            assert!(matches!(
                recipe.trimmings.calf_bindings,
                Some(CalfBindings::StuddedWrap { .. })
            ));
        }
        recipe.trimmings.calf_bindings = Some(CalfBindings::StuddedWrap {
            leather: Vec3::Z,
            metal: Vec3::X,
        });
        recipe.feet = Feet::Bare(Pigment::Skin(1.0));
        recipe.legs = Legs::Bare(Pigment::Skin(1.0));
        look.outfit = Some(recipe);
        let mut stripped_recipe = recipe;
        stripped_recipe.trimmings.calf_bindings = None;
        let mut boots = Equipment::default();
        boots.select("boots").unwrap();
        for gear in [
            Equipment::default(),
            Equipment {
                body: Some(BodyItem::SteelBreastplate),
                ..default()
            },
            Equipment {
                body: Some(BodyItem::SplintMail),
                ..default()
            },
            Equipment {
                body: Some(BodyItem::BandedMail),
                ..default()
            },
            Equipment {
                body: Some(BodyItem::PlateMail),
                ..default()
            },
            boots,
        ] {
            let dressed = look.clone().equipped(gear);
            let covered = gear.feet.is_some() || gear.body.is_some_and(BodyItem::articulated_limbs);
            assert_eq!(
                outfit::Outfit::worn(&dressed)
                    .trimmings
                    .calf_bindings
                    .is_none(),
                covered
            );
            let mut stripped = dressed.clone();
            stripped.outfit = Some(stripped_recipe);
            let (world, rig, _, meshes) = spawn_one(&dressed);
            let (bare_world, bare_rig, _, bare_meshes) = spawn_one(&stripped);
            for shin in [J::ShinL, J::ShinR] {
                let a = marked_joint_layers(&world, &rig, &meshes, shin);
                let b = marked_joint_layers(&bare_world, &bare_rig, &bare_meshes, shin);
                if covered {
                    assert_eq!(
                        a.primary, b.primary,
                        "leg armor or footwear covers calf leather"
                    );
                    assert_eq!(
                        a.secondary, b.secondary,
                        "leg armor or footwear covers studs"
                    );
                    assert_eq!(
                        a.support, b.support,
                        "covering gear surface remains identical"
                    );
                } else {
                    assert!(
                        a.primary.len() > 100 && a.secondary.len() > 100,
                        "native or transferred wrap stays with bare calf under torso equipment"
                    );
                    assert!(
                        b.primary.is_empty() && b.secondary.is_empty(),
                        "removing trimmings removes both layers"
                    );
                    assert_eq!(a.support, b.support, "retained skin is unchanged");
                }
            }
        }
    }
}

#[test]
fn native_ranger_cross_straps_are_owned_by_the_torso_recipe() {
    use geometry::test_support::triangle_distance;
    use outfit::TorsoOrnament;
    use std::collections::HashSet;
    use tor_protocol::livery::{Livery, Rgb};
    let colors = Livery {
        leather: Some(Rgb::hex(0x0000ff)),
        trim: Some(Rgb::hex(0xff0000)),
        ..Default::default()
    };
    let mut failures = Vec::new();
    for (model, woman, build) in [CreatureModel::Goblin, CreatureModel::DarkElf]
        .into_iter()
        .flat_map(|model| (0..3).map(move |build| (model, true, build)))
        .chain([
            (CreatureModel::Human, true, 1),
            (CreatureModel::Human, false, 1),
        ])
    {
        let mut look = Look::preview_adjusted(model, 42, |v| {
            v.woman = woman;
            v.build = build;
        })
        .liveried(Some(colors));
        let mut recipe = outfit::Outfit::native(&look);
        if model == CreatureModel::Human {
            // Transfer a complete donor outfit, rather than adding a
            // second harness over the Human's existing baldric. On the
            // flat-chested recipient, use the same accessory on a plain tunic.
            let donor = Look::preview_adjusted(CreatureModel::DarkElf, 42, |v| {
                v.woman = true;
                v.build = build;
            });
            let donor = outfit::Outfit::native(&donor);
            recipe = if woman {
                donor
            } else {
                outfit::Outfit {
                    torso_ornament: donor.torso_ornament,
                    ..outfit::Outfit::base(&look)
                }
            };
            look.outfit = Some(recipe);
        }
        assert!(matches!(
            recipe.torso_ornament,
            Some(TorsoOrnament::CrossStraps { .. })
        ));
        let mut removed = look.clone();
        let stripped = outfit::Outfit {
            torso_ornament: None,
            ..recipe
        };
        removed.outfit = Some(stripped);
        let (world, rig, _, meshes) = spawn_one(&look);
        let (bare_world, bare_rig, _, bare_meshes) = spawn_one(&removed);
        let a = marked_joint_layers(&world, &rig, &meshes, J::Torso);
        let b = marked_joint_layers(&bare_world, &bare_rig, &bare_meshes, J::Torso);
        // The dye also marks unrelated native trim. Subtract the otherwise
        // identical outfit so only the new leather and ring surfaces remain.
        let key = |tri: &[Vec3; 3]| tri.map(|v| v.to_array().map(f32::to_bits));
        let baseline: HashSet<_> = b.primary.iter().map(key).collect();
        let straps: Vec<_> = a
            .primary
            .iter()
            .filter(|tri| !baseline.contains(&key(tri)))
            .collect();
        let baseline_metal: HashSet<_> = b.secondary.iter().map(key).collect();
        let rings: Vec<_> = a
            .secondary
            .iter()
            .filter(|tri| !baseline_metal.contains(&key(tri)))
            .collect();
        assert!(
            straps.len() > 100 && rings.len() >= 200,
            "{model:?}/{woman}/{build}: both leather and ring surfaces"
        );
        let support: Vec<_> = b
            .support
            .iter()
            .chain(&b.primary)
            .chain(&b.secondary)
            .copied()
            .collect();
        // Index the retained mesh by height. Radial intersections detect
        // burial, while closest-triangle distance measures true clearance:
        // an oblique horizontal ray exaggerates gaps on rounded shoulders.
        let bucket = |height: f32| ((height * 20.0).floor() as i32 + 10).clamp(0, 39) as usize;
        let mut by_height = vec![Vec::new(); 40];
        for tri in support {
            let low = tri.iter().map(|v| v.y).fold(f32::INFINITY, f32::min);
            let high = tri.iter().map(|v| v.y).fold(f32::NEG_INFINITY, f32::max);
            for bin in &mut by_height[bucket(low)..=bucket(high)] {
                bin.push(tri);
            }
        }
        let mut seen = HashSet::new();
        let mut minimum = f32::INFINITY;
        let mut maximum = 0.0_f32;
        let mut radial_samples = 0;
        let mut samples = 0;
        for at in straps
            .iter()
            .flat_map(|tri| [tri[0], tri[1], tri[2], (tri[0] + tri[1] + tri[2]) / 3.0])
            .filter(|v| v.y > 0.20 && v.y < 0.47)
        {
            if !seen.insert(at.to_array().map(f32::to_bits)) {
                continue;
            }
            if let Some(r) = supporting_radius(&by_height[bucket(at.y)], at) {
                minimum = minimum.min(at.xz().length() - r);
                radial_samples += 1;
            }
            let distance = by_height[bucket(at.y - 0.04)..=bucket(at.y + 0.04)]
                .iter()
                .flatten()
                .map(|&tri| triangle_distance(at, tri))
                .fold(f32::INFINITY, f32::min);
            maximum = maximum.max(distance);
            samples += 1;
        }
        println!(
            "ranger harness {model:?}/{woman}/{build}: {} leather, {} metal triangles; radial min {minimum:.4}, closest max {maximum:.4} ({radial_samples}/{samples} samples)",
            straps.len(), rings.len(),
        );
        // The crossed binding's designed surface is 22 mm high before
        // storybook proportions. Allow a few mm for meshing and curvature.
        if radial_samples < 500 || samples < 500 || minimum < -0.005 || maximum > 0.030 {
            failures.push(format!("{model:?}/{woman}/{build}: {minimum:.4}..{maximum:.4}"));
        }
        // Gear composition must suppress the same typed accessory on a
        // native model or a recipient. Restoring gear restores the recipe.
        for item in ["t-shirt", "breastplate", "plate-mail"] {
            let mut gear = Equipment::default();
            gear.select(item).unwrap();
            let dressed = look.clone().equipped(gear);
            assert!(
                outfit::Outfit::worn(&dressed).torso_ornament.is_none(),
                "{model:?}/{item}"
            );
            assert_eq!(
                outfit::Outfit::worn(&dressed),
                outfit::Outfit::worn(&removed.clone().equipped(gear))
            );
        }
        assert!(matches!(
            outfit::Outfit::worn(&look).torso_ornament,
            Some(TorsoOrnament::CrossStraps { .. })
        ));
    }
    assert!(
        failures.is_empty(),
        "harness must follow retained torso: {failures:?}"
    );
}

fn drape_triangle_count(look: &Look, length: f32) -> usize {
    let (world, rig, _, meshes) = spawn_one(look);
    rig.drapes
        .iter()
        .filter(|(_, kind)| *kind == Drape::Skirt(length))
        .flat_map(|(entity, _)| world.get::<Children>(*entity).unwrap().iter())
        .filter_map(|entity| world.get::<Mesh3d>(entity))
        .map(|mesh| {
            let mesh = meshes.get(&mesh.0).unwrap();
            mesh.indices().map_or(mesh.count_vertices(), |i| i.len()) / 3
        })
        .sum()
}

#[test]
fn ragged_hide_tails_follow_the_outfit() {
    use outfit::Outfit;
    let tail_count = |look: &Look| drape_triangle_count(look, 0.36);
    let native = Look::preview_adjusted(CreatureModel::Goblin, 42, |v| {
        v.woman = true;
        v.build = 1;
    });
    let recipe = Outfit::native(&native);
    let expected = tail_count(&native);
    assert_eq!(expected, 2 * 24 * 6 * 2, "native two hanging panels");
    let mut explicit = native.clone().dressed(Wardrobe::Adventurer);
    explicit.outfit = Some(recipe);
    let mut plain = native.clone();
    plain.outfit = Some(Outfit::base(&plain));
    let mut recipient = Look::preview_adjusted(CreatureModel::Human, 42, |v| {
        v.woman = true;
        v.build = 1;
    });
    recipient.outfit = Some(recipe);
    let explicit_count = tail_count(&explicit);
    let plain_count = tail_count(&plain);
    let recipient_count = tail_count(&recipient);
    println!(
        "ragged tails native {expected}, explicit {explicit_count}, plain {plain_count}, recipient {recipient_count}"
    );
    assert_eq!(explicit_count, expected, "same outfit, same drape");
    assert_eq!(plain_count, 0, "plain recipe must not inherit the tails");
    // Fitting changes the number of welded vertices across body shapes;
    // the two authored panels keep their exact triangle topology.
    assert_eq!(
        recipient_count, expected,
        "the tails travel with the recipe"
    );
    let mut no_skirt = native.clone();
    let mut tails_only = recipe;
    tails_only.skirt = None;
    no_skirt.outfit = Some(tails_only);
    assert_eq!(
        tail_count(&no_skirt),
        expected,
        "separate belt panels do not need a skirt"
    );
    let mut no_belt = native.clone();
    tails_only.belt = false;
    no_belt.outfit = Some(tails_only);
    assert_eq!(tail_count(&no_belt), 0, "the tails need their belt");
    assert!(Outfit::worn(&no_belt).details.hip.is_none());

    // An apron occupies the front. Keep the independently visible back tail.
    let mut apron = Equipment::default();
    apron.select("apron").unwrap();
    let covered = native.clone().equipped(apron);
    assert_eq!(tail_count(&covered), expected / 2);
    assert!(matches!(
        Outfit::worn(&covered).details.hip,
        Some(outfit::HipDecoration::HideTails {
            sides: outfit::BeltPanelSides::Rear,
            ..
        })
    ));
    let (world, rig, _, meshes) = spawn_one(&covered);
    let &(panel, _) = rig
        .drapes
        .iter()
        .find(|(_, k)| *k == Drape::Skirt(0.36))
        .unwrap();
    assert!(points_under(&world, &meshes, panel).iter().all(|p| p.z < 0.));
    assert_eq!(tail_count(&covered.equipped(Equipment::default())), expected);

    for (name, retained) in [
        ("t-shirt", true),
        ("breastplate", false),
        ("plate-mail", false),
    ] {
        let mut gear = Equipment::default();
        gear.select(name).unwrap();
        assert_eq!(
            tail_count(&native.clone().equipped(gear)) > 0,
            retained,
            "{name}"
        );
    }
}

#[test]
fn miner_apron_and_badge_follow_the_outfit() {
    use outfit::Outfit;
    let apron_count = |look: &Look| drape_triangle_count(look, 0.335);
    let native = Look::preview_adjusted(CreatureModel::Imp, 42, |v| {
        v.woman = true;
        v.build = 1;
    });
    let recipe = Outfit::native(&native);
    let expected = apron_count(&native);
    assert_eq!(expected, 2400, "both cloth faces and the badge");
    let mut explicit = native.clone().dressed(Wardrobe::Adventurer);
    explicit.outfit = Some(recipe);
    let mut plain = native.clone();
    plain.outfit = Some(Outfit::base(&plain));
    let mut recipient = Look::preview_adjusted(CreatureModel::Human, 42, |v| {
        v.woman = true;
        v.build = 1;
    });
    recipient.outfit = Some(recipe);
    let explicit_count = apron_count(&explicit);
    let plain_count = apron_count(&plain);
    let recipient_count = apron_count(&recipient);
    println!(
        "miner apron native {expected}, explicit {explicit_count}, plain {plain_count}, recipient {recipient_count}"
    );
    assert_eq!(explicit_count, expected, "same outfit, same apron");
    assert_eq!(
        plain_count, 0,
        "plain recipe must not inherit apron or badge"
    );
    assert_eq!(recipient_count, expected, "apron and badge travel together");
    let mut no_skirt = native.clone();
    let mut apron_only = recipe;
    apron_only.skirt = None;
    no_skirt.outfit = Some(apron_only);
    assert_eq!(apron_count(&no_skirt), expected);
    let mut no_belt = native.clone();
    apron_only.belt = false;
    no_belt.outfit = Some(apron_only);
    assert_eq!(apron_count(&no_belt), 0);
    assert!(Outfit::worn(&no_belt).details.hip.is_none());
    for (name, retained) in [
        ("t-shirt", true),
        ("cloak", true),
        ("apron", false),
        ("breastplate", false),
        ("plate-mail", false),
    ] {
        let mut gear = Equipment::default();
        gear.select(name).unwrap();
        assert_eq!(
            apron_count(&native.clone().equipped(gear)) > 0,
            retained,
            "{name}"
        );
    }
}

fn fitted_belt_panel_roots_touch_worn_belt(
    source: CreatureModel,
    length: f32,
    sides: &[f32],
    expected: outfit::HipDecoration,
) {
    use geometry::test_support::triangle_distance;
    use tor_protocol::livery::{Livery, Rgb};
    let livery = Livery {
        primary: Some(Rgb::hex(0x00ff00)),
        leather: Some(Rgb::hex(0x0000ff)),
        trim: Some(Rgb::hex(0xff0000)),
        ..Default::default()
    };
    let donor = Look::preview_adjusted(source, 42, |v| v.woman = true);
    let donor = outfit::Outfit::native(&donor);
    for (model, woman, build) in [true, false]
        .into_iter()
        .flat_map(|woman| (0..3).map(move |build| (source, woman, build)))
        .chain([(CreatureModel::Human, true, 1)])
    {
        let mut look = Look::preview_adjusted(model, 42, |v| {
            v.woman = woman;
            v.build = build;
        })
        .liveried(Some(livery));
        if model == CreatureModel::Human {
            look.outfit = Some(donor);
        }
        let (world, rig, _, meshes) = spawn_one(&look);
        let &(entity, _) = rig
            .drapes
            .iter()
            .find(|(_, kind)| *kind == Drape::Skirt(length))
            .expect("recipe emits belt panel");
        let points = points_under(&world, &meshes, entity);
        let top = points.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        let hips = marked_joint_layers(&world, &rig, &meshes, J::Hips);
        let torso = marked_joint_layers(&world, &rig, &meshes, J::Torso);
        let torso_frame = world
            .get::<Transform>(rig.joint(J::Torso).unwrap())
            .unwrap()
            .compute_affine();
        let belt: Vec<_> = hips
            .primary
            .into_iter()
            .chain(
                torso
                    .primary
                    .into_iter()
                    .map(|t| t.map(|v| torso_frame.transform_point3(v))),
            )
            .filter(|t| {
                let y = (t[0].y + t[1].y + t[2].y) / 3.;
                y > 0.025 && y < 0.12
            })
            .collect();
        assert!(!belt.is_empty(), "actual belt triangles");
        assert_eq!(outfit::Outfit::worn(&look).details.hip, Some(expected));
        if matches!(expected, outfit::HipDecoration::PickApron { .. }) {
            use bevy::mesh::VertexAttributeValues;
            let mut counts = [0; 2];
            for child in world.get::<Children>(entity).unwrap().iter() {
                let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
                    continue;
                };
                let Some(VertexAttributeValues::Float32x4(colors)) =
                    mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                else {
                    panic!("apron pigment");
                };
                for c in colors {
                    let color = Vec3::new(c[0], c[1], c[2]).normalize_or_zero();
                    counts[0] += usize::from(color.distance(Vec3::Z) < 0.001);
                    counts[1] += usize::from(color.distance(Vec3::X) < 0.001);
                }
            }
            assert!(
                counts.iter().all(|&n| n > 100),
                "cloth and badge pigment: {counts:?}"
            );
        }
        for &side in sides {
            let roots: Vec<_> = points
                .iter()
                .copied()
                .filter(|p| p.y > top - 0.0001 && p.z * side > 0.)
                .collect();
            assert!(roots.len() >= 24);
            let max = roots
                .iter()
                .map(|&p| {
                    belt.iter()
                        .map(|&tri| triangle_distance(p, tri))
                        .fold(f32::INFINITY, f32::min)
                })
                .fold(0_f32, f32::max);
            println!(
                "belt panel roots {source:?}/{model:?}/{woman}/{build}/{side}: max gap {max:.4}, {} vertices",
                roots.len()
            );
            assert!(max < 0.018, "the entire root follows the worn belt");
        }
    }
}

#[test]
fn ragged_hide_tail_roots_touch_their_worn_belt() {
    fitted_belt_panel_roots_touch_worn_belt(
        CreatureModel::Goblin,
        0.36,
        &[-1., 1.],
        outfit::HipDecoration::HideTails {
            cloth: Vec3::Y,
            sides: outfit::BeltPanelSides::Both,
        },
    );
}

#[test]
fn miner_apron_roots_touch_their_worn_belt() {
    fitted_belt_panel_roots_touch_worn_belt(
        CreatureModel::Imp,
        0.335,
        &[1.],
        outfit::HipDecoration::PickApron {
            hide: Vec3::Z,
            ink: Vec3::X,
        },
    );
}

#[test]
fn miner_pack_belongs_to_the_outfit_not_the_creature() {
    use outfit::Outfit;
    use tor_protocol::livery::{Livery, Rgb};
    let livery = Livery {
        leather: Some(Rgb::hex(0x0000ff)),
        trim: Some(Rgb::hex(0xff0000)),
        ..Default::default()
    };
    let native = Look::preview_adjusted(CreatureModel::Imp, 42, |v| {
        v.woman = true;
        v.build = 1;
    })
    .liveried(Some(livery));
    let recipe = Outfit::native(&native);
    let mut explicit = native.clone().dressed(Wardrobe::Adventurer);
    explicit.outfit = Some(recipe);
    let mut plain = native.clone();
    let plain_recipe = Outfit::base(&plain);
    plain.outfit = Some(plain_recipe);
    let mut alternate = plain.clone().dressed(Wardrobe::Adventurer);
    alternate.outfit = Some(plain_recipe);
    let actual = |look: &Look| {
        let (world, rig, _, meshes) = spawn_one(look);
        marked_joint_layers(&world, &rig, &meshes, J::Torso)
    };
    let a = actual(&native);
    let b = actual(&explicit);
    let c = actual(&plain);
    let d = actual(&alternate);
    println!(
        "miner pack leather triangles native {}, explicit {}, plain {}, alternate {}",
        a.primary.len(),
        b.primary.len(),
        c.primary.len(),
        d.primary.len()
    );
    assert_eq!(
        a.primary.len(),
        b.primary.len(),
        "same outfit retains the pack"
    );
    assert_eq!(
        c.primary.len(),
        d.primary.len(),
        "plain recipe must not inherit the pack"
    );
    assert_eq!(a.primary, b.primary, "same outfit emits the same leather");
    assert!(
        a.secondary == b.secondary,
        "same outfit emits the same hardware ({} vs {} triangles)",
        a.secondary.len(),
        b.secondary.len()
    );
    assert_eq!(c.primary, d.primary, "plain recipe has no native pack");
    assert_eq!(
        c.secondary, d.secondary,
        "plain recipe has no native hardware"
    );
}

#[test]
fn miner_pack_transfers_and_respects_the_back_slot() {
    use geometry::test_support::front_ray_depth;
    use outfit::{BackAccessory, Outfit};
    use std::collections::HashSet;
    use tor_protocol::livery::{Livery, Rgb};
    let livery = Livery {
        leather: Some(Rgb::hex(0x0000ff)),
        trim: Some(Rgb::hex(0xff0000)),
        ..Default::default()
    };
    let donor = Look::preview_adjusted(CreatureModel::Imp, 42, |v| v.woman = true);
    let recipe = Outfit::native(&donor);
    let geometry = |look: &Look| {
        let (world, rig, _, meshes) = spawn_one(look);
        marked_joint_layers(&world, &rig, &meshes, J::Torso)
    };
    for (model, woman, build) in [false, true]
        .into_iter()
        .flat_map(|woman| (0..3).map(move |build| (CreatureModel::Imp, woman, build)))
        .chain([(CreatureModel::Human, true, 1)])
    {
        let mut look = Look::preview_adjusted(model, 42, |v| {
            v.woman = woman;
            v.build = build;
        })
        .liveried(Some(livery));
        let recipe = if model == CreatureModel::Imp {
            Outfit::native(&look)
        } else {
            look.outfit = Some(recipe);
            recipe
        };
        assert!(matches!(
            recipe.details.back_accessory,
            Some(BackAccessory::MinerSack { .. })
        ));
        let mut stripped = look.clone();
        let mut base = recipe;
        base.details.back_accessory = None;
        stripped.outfit = Some(base);

        let a = geometry(&look);
        let b = geometry(&stripped);
        let key = |tri: &[Vec3; 3]| tri.map(|v| v.to_array().map(f32::to_bits));
        let old: HashSet<_> = b.primary.iter().map(key).collect();
        let pack: Vec<_> = a
            .primary
            .iter()
            .filter(|t| !old.contains(&key(t)))
            .collect();
        assert!(
            pack.len() > 1000 && a.secondary.len() > b.secondary.len(),
            "pack and metal"
        );
        // Measure actual emitted surfaces, not a tessellation vertex or
        // the fitting sculpt. Each part of the central back-pad footprint
        // must seat against the retained torso and keep a visible bag.
        let mut max_separation = 0.0_f32;
        let mut max_hidden_overlap = 0.0_f32;
        let mut max_body_overlap = 0.0_f32;
        for x in [-0.045, 0., 0.045] {
            for y in [0.16, 0.255, 0.35] {
                let at = Vec2::new(x, y);
                let depth = |t| front_ray_depth(t, at);
                let support = b
                    .support
                    .iter()
                    .chain(&b.primary)
                    .chain(&b.secondary)
                    .filter_map(|&t| depth(t))
                    .min_by(f32::total_cmp)
                    .expect("torso back ray");
                let hits: Vec<_> = pack
                    .iter()
                    .filter_map(|t| depth(**t))
                    .filter(|z| *z < 0.)
                    .collect();
                let inner = hits
                    .iter()
                    .copied()
                    .max_by(f32::total_cmp)
                    .expect("bag inner ray");
                let outer = hits
                    .iter()
                    .copied()
                    .min_by(f32::total_cmp)
                    .expect("bag outer ray");
                // Positive separation is an air gap. A negative result
                // reflects the deliberately compressed back pad, which also
                // encloses any retained strap or low-profile trim beneath it.
                max_separation = max_separation.max(support - inner);
                max_hidden_overlap = max_hidden_overlap.max(inner - support);
                let body_back = b
                    .support
                    .iter()
                    .filter_map(|&t| depth(t))
                    .filter(|z| *z < 0.)
                    .min_by(f32::total_cmp)
                    .unwrap_or(support);
                max_body_overlap = max_body_overlap.max(inner - body_back);
                assert!(outer < support - 0.07, "the pack retains visible depth");
            }
        }
        println!(
            "miner pack {model:?}/{woman}/{build}: {} new leather triangles, separation {max_separation:.4}, hidden overlap {max_hidden_overlap:.4}, body overlap {max_body_overlap:.4}",
            pack.len()
        );
        assert!(
            max_separation < 0.020,
            "the pack must not float behind the retained back"
        );
        // The fitted inner pad is 9 mm thick in recipe coordinates. The
        // finite mesh approximation may add a little contact depth, but
        // the underlying torso may not be buried in the rigid accessory.
        assert!(
            max_body_overlap < 0.025,
            "the back pad must not bury the torso"
        );

        for (name, retained) in [
            ("t-shirt", true),
            ("breastplate", true),
            ("cloak", false),
            ("apron", false),
        ] {
            let mut gear = Equipment::default();
            gear.select(name).unwrap();
            let geared = look.clone().equipped(gear);
            assert_eq!(
                Outfit::worn(&geared).details.back_accessory.is_some(),
                retained
            );
            if !retained {
                let hidden = geometry(&geared);
                let without = geometry(&stripped.clone().equipped(gear));
                assert_eq!(hidden.primary, without.primary, "{model:?}/{name}");
                assert_eq!(hidden.secondary, without.secondary, "{model:?}/{name}");
            }
            assert_eq!(
                Outfit::worn(&geared.equipped(Equipment::default()))
                    .details
                    .back_accessory,
                Outfit::worn(&look).details.back_accessory
            );
        }
    }
}

#[test]
fn native_rear_belt_hardware_belongs_to_the_outfit() {
    use geometry::test_support::triangle_distance;
    use outfit::{Outfit, RearBeltAccessory};
    use std::collections::HashSet;
    use tor_protocol::livery::{Livery, Rgb};
    let livery = Livery {
        leather: Some(Rgb::hex(0x0000ff)),
        trim: Some(Rgb::hex(0xff0000)),
        ..Default::default()
    };
    let donor = Look::preview_adjusted(CreatureModel::DarkElf, 42, |v| v.woman = true);
    let donor = Outfit::native(&donor);
    let mut plain = Look::preview_adjusted(CreatureModel::DarkElf, 42, |v| {
        v.woman = true;
        v.build = 1;
    })
    .liveried(Some(livery));
    let plain_recipe = Outfit::base(&plain);
    plain.outfit = Some(plain_recipe);
    let mut explicit = plain.clone().dressed(Wardrobe::Adventurer);
    explicit.outfit = Some(plain_recipe);
    let (world, rig, _, meshes) = spawn_one(&plain);
    let (other_world, other_rig, _, other_meshes) = spawn_one(&explicit);
    let layers = marked_joint_layers(&world, &rig, &meshes, J::Hips);
    let other = marked_joint_layers(&other_world, &other_rig, &other_meshes, J::Hips);
    // The sewn leg openings also use trim dye. Compare the exact plain
    // recipe through both provenance paths rather than assuming no red mesh.
    println!(
        "plain native leather/metal {}/{}, same recipe non-native {}/{}",
        layers.primary.len(),
        layers.secondary.len(),
        other.primary.len(),
        other.secondary.len()
    );
    assert_eq!(
        layers.primary, other.primary,
        "plain recipe must not inherit native belt case"
    );
    assert_eq!(
        layers.secondary, other.secondary,
        "plain recipe must not inherit case hardware"
    );
    for (model, woman, build) in [true, false]
        .into_iter()
        .flat_map(|woman| (0..3).map(move |build| (CreatureModel::DarkElf, woman, build)))
        .chain([(CreatureModel::Human, true, 1)])
    {
        let mut look = Look::preview_adjusted(model, 42, |v| {
            v.woman = woman;
            v.build = build;
        })
        .liveried(Some(livery));
        let recipe = if model == CreatureModel::Human {
            look.outfit = Some(donor);
            donor
        } else {
            Outfit::native(&look)
        };
        assert!(matches!(
            recipe.details.rear_belt,
            Some(RearBeltAccessory::BoltCase { .. })
        ));
        let mut removed = look.clone();
        let mut stripped = recipe;
        stripped.details.rear_belt = None;
        removed.outfit = Some(stripped);
        let (world, rig, _, meshes) = spawn_one(&look);
        let (plain_world, plain_rig, _, plain_meshes) = spawn_one(&removed);
        let a = marked_joint_layers(&world, &rig, &meshes, J::Hips);
        let b = marked_joint_layers(&plain_world, &plain_rig, &plain_meshes, J::Hips);
        let key = |tri: &[Vec3; 3]| tri.map(|v| v.to_array().map(f32::to_bits));
        let old_leather: HashSet<_> = b.primary.iter().map(key).collect();
        let old_metal: HashSet<_> = b.secondary.iter().map(key).collect();
        let case: Vec<_> = a
            .primary
            .iter()
            .filter(|t| !old_leather.contains(&key(t)))
            .collect();
        let bands: Vec<_> = a
            .secondary
            .iter()
            .filter(|t| !old_metal.contains(&key(t)))
            .collect();
        assert!(
            case.len() > 100 && bands.len() > 100,
            "{model:?}/{woman}/{build}: case and bands"
        );
        // The belt may be part of the torso rather than the hips. Convert
        // its actual emitted leather triangles to the same hips frame.
        let torso = marked_joint_layers(&plain_world, &plain_rig, &plain_meshes, J::Torso);
        let torso_frame = plain_world
            .get::<Transform>(plain_rig.joint(J::Torso).unwrap())
            .unwrap()
            .compute_affine();
        let belt: Vec<_> = b
            .primary
            .iter()
            .copied()
            .chain(
                torso
                    .primary
                    .into_iter()
                    .map(|tri| tri.map(|v| torso_frame.transform_point3(v))),
            )
            .filter(|tri| {
                let at = (tri[0] + tri[1] + tri[2]) / 3.0;
                at.y > 0.025 && at.y < 0.12 && at.x > 0.03 && at.z < 0.0
            })
            .collect();
        assert!(!belt.is_empty(), "retained waist band");
        let contact = case
            .iter()
            .flat_map(|tri| tri.iter().copied())
            .filter(|p| p.y > 0.04 && p.y < 0.12)
            .flat_map(|at| belt.iter().map(move |&tri| triangle_distance(at, tri)))
            .fold(f32::INFINITY, f32::min);
        println!(
            "rear belt {model:?}/{woman}/{build}: leather {}, metal {}, anchor gap {contact:.4}",
            case.len(),
            bands.len()
        );
        assert!(
            contact < 0.018,
            "hanger needs to meet retained belt: {contact:.4}"
        );
        for (item, covered) in [
            ("t-shirt", false),
            ("breastplate", true),
            ("plate-mail", true),
            ("cloak", true),
        ] {
            let mut gear = Equipment::default();
            gear.select(item).unwrap();
            let dressed = look.clone().equipped(gear);
            let composed = Outfit::worn(&dressed);
            assert_eq!(composed.details.rear_belt.is_none(), covered, "{item}");
            if covered {
                assert_eq!(composed, Outfit::worn(&removed.clone().equipped(gear)));
            }
        }
        assert_eq!(
            Outfit::worn(&look).details.rear_belt,
            recipe
                .details
                .rear_belt
                .map(|_| RearBeltAccessory::BoltCase {
                    leather: Vec3::Z,
                    metal: Vec3::X
                })
        );
    }
}

#[test]
fn native_calf_bindings_are_flat_fitted_leather_straps() {
    let color = Vec3::new(0.03, 0.08, 0.7);
    let c = Color::srgb(color.x, color.y, color.z).to_linear();
    let tag = Vec3::new(c.red, c.green, c.blue).normalize();
    let mut failures = Vec::new();
    for model in [CreatureModel::Nymph, CreatureModel::Troll] {
        for woman in [false, true] {
            for build in 0..3 {
                let mut look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                let mut recipe = outfit::Outfit::native(&look);
                assert!(recipe.trimmings.calf_bindings.is_some());
                recipe.trimmings.calf_bindings =
                    Some(outfit::CalfBindings::Bands { leather: color });
                look.outfit = Some(recipe);
                let (world, rig, _, meshes) = spawn_one(&look);
                for joint in [J::ShinL, J::ShinR] {
                    let (bands, support) =
                        colored_joint_triangles(&world, &rig, &meshes, joint, tag);
                    assert!(
                        bands.len() >= 200 && support.len() > 100,
                        "positive binding geometry"
                    );
                    let mut min = f32::INFINITY;
                    let mut max = f32::NEG_INFINITY;
                    for tri in bands {
                        for at in [
                            tri[0],
                            tri[1],
                            tri[2],
                            (tri[0] + tri[1]) * 0.5,
                            (tri[1] + tri[2]) * 0.5,
                            (tri[2] + tri[0]) * 0.5,
                            (tri[0] + tri[1] + tri[2]) / 3.0,
                        ] {
                            let gap = at.xz().length()
                                - supporting_radius(&support, at)
                                    .expect("binding must have actual calf support");
                            min = min.min(gap);
                            max = max.max(gap);
                        }
                    }
                    if min < -0.0005 || max > 0.018 {
                        failures.push(format!(
                            "{model:?}/{woman}/{build}/{joint:?} {min:.4}..{max:.4}"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "leather straps should sit close to the calf: {failures:?}"
    );
}

#[test]
fn removing_native_trimmings_removes_calf_bindings() {
    let leather = LEATHER * 0.8;
    let c = Color::srgb(leather.x, leather.y, leather.z).to_linear();
    let leather_tag = Vec3::new(c.red, c.green, c.blue).normalize();
    for model in [CreatureModel::Nymph, CreatureModel::Troll] {
        let mut look = Look::with_choice(model, 42, Some(Variant::default()));
        let mut recipe = outfit::Outfit::native(&look);
        recipe.trimmings = outfit::Trimmings::NONE;
        look.outfit = Some(recipe);
        let (world, rig, _, meshes) = spawn_one(&look);
        for joint in [J::ShinL, J::ShinR] {
            let calf = joint_surface_samples_in(&world, &rig, &meshes, joint, false);
            assert!(calf.len() > 100, "calf remains present without trimmings");
            assert!(
                !calf
                    .iter()
                    .any(|(_, c)| c.normalize().distance(leather_tag) < 0.001),
                "removing outfit trimmings must remove leather calf bindings: {model:?}/{joint:?}"
            );
        }
    }
}

#[test]
fn calf_bindings_transfer_recolor_and_respect_footwear() {
    let color = Vec3::new(0.03, 0.08, 0.7);
    let c = Color::srgb(color.x, color.y, color.z).to_linear();
    let tag = Vec3::new(c.red, c.green, c.blue).normalize();
    for woman in [false, true] {
        for bare_leg in [false, true] {
            for covered in [false, true] {
                let mut look = Look::with_choice(
                    CreatureModel::Human,
                    42,
                    Some(Variant { woman, ..default() }),
                );
                let mut recipe = outfit::Outfit::native(&look);
                recipe.trimmings = outfit::Trimmings::NONE;
                recipe.trimmings.calf_bindings =
                    Some(outfit::CalfBindings::Bands { leather: color });
                recipe.legs = if bare_leg {
                    outfit::Legs::Bare(outfit::Pigment::Skin(1.0))
                } else {
                    outfit::Legs::Fitted(outfit::Pigment::Skin(1.0))
                };
                if !covered {
                    recipe.feet = outfit::Feet::Bare(outfit::Pigment::Skin(1.0));
                }
                look.outfit = Some(recipe);
                let (world, rig, _, meshes) = spawn_one(&look);
                for joint in [J::ShinL, J::ShinR] {
                    let (bands, support) =
                        colored_joint_triangles(&world, &rig, &meshes, joint, tag);
                    assert!(support.len() > 100, "positive supporting calf");
                    if covered {
                        assert!(bands.is_empty(), "boots own the calf coverage");
                    } else {
                        // Count complete emitted surfaces, not deduplicated
                        // mesh vertices: a thinner band shares more normals.
                        // Two 16-sided, four-section bands have 128 triangles
                        // each regardless of the final vertex sharing.
                        assert_eq!(
                            bands.len(),
                            256,
                            "both complete bindings transfer and retain their own pigment"
                        );
                        for height in [-0.3_f32, -0.36] {
                            assert_eq!(
                                bands
                                    .iter()
                                    .filter(|tri| tri.iter().all(|p| (p.y - height).abs() < 0.011))
                                    .count(),
                                128,
                                "each binding station retains its complete surface"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn bare_feet_do_not_emit_boot_shafts_on_fitted_legs() {
    use bevy::mesh::VertexAttributeValues;
    let foot_color = Vec3::new(0.03, 0.08, 0.7);
    let linear = Color::srgb(foot_color.x, foot_color.y, foot_color.z).to_linear();
    let tag = Vec3::new(linear.red, linear.green, linear.blue).normalize();
    for model in [CreatureModel::Nymph, CreatureModel::Troll] {
        for woman in [false, true] {
            for build in [0, 2] {
                let mut look = Look::with_choice(
                    model,
                    42,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let mut recipe = outfit::Outfit::native(&look);
                recipe.feet = outfit::Feet::Bare(outfit::Pigment::Fixed(foot_color));
                look.outfit = Some(recipe);
                let (world, rig, _, meshes) = spawn_one(&look);
                for (shin, foot) in [(J::ShinL, J::FootL), (J::ShinR, J::FootR)] {
                    let calf = joint_surface_samples_in(&world, &rig, &meshes, shin, false);
                    let toes = joint_surface_samples_in(&world, &rig, &meshes, foot, false);
                    assert!(
                        calf.len() > 100 && toes.len() > 100,
                        "positive calf and foot"
                    );
                    assert!(
                        toes.iter()
                            .any(|(_, c)| c.normalize().distance(tag) < 0.001),
                        "bare foot retains its authored pigment"
                    );
                    let leather = LEATHER * 0.8;
                    let c = Color::srgb(leather.x, leather.y, leather.z).to_linear();
                    let leather_tag = Vec3::new(c.red, c.green, c.blue).normalize();
                    let mut support = crate::props::Builder::default();
                    let mut bindings = Vec::new();
                    for child in world
                        .get::<Children>(rig.joint(shin).unwrap())
                        .unwrap()
                        .iter()
                    {
                        let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0))
                        else {
                            continue;
                        };
                        let Some(VertexAttributeValues::Float32x3(pos)) =
                            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                        else {
                            panic!("positions");
                        };
                        let Some(VertexAttributeValues::Float32x4(colors)) =
                            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
                        else {
                            panic!("colors");
                        };
                        let frame = world.get::<Transform>(child).unwrap().compute_affine();
                        let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
                        for ids in indices.as_chunks::<3>().0 {
                            let tri = ids.map(|i| frame.transform_point3(Vec3::from(pos[i])));
                            if ids.iter().all(|i| {
                                Vec3::new(colors[*i][0], colors[*i][1], colors[*i][2])
                                    .normalize()
                                    .distance(leather_tag)
                                    < 0.001
                            }) {
                                bindings.push(tri);
                            } else {
                                support.tri(tri, Vec3::ONE);
                            }
                        }
                    }
                    assert!(bindings.len() >= 200, "two complete binding meshes");
                    for height in [-0.3_f32, -0.36] {
                        assert!(
                            bindings
                                .iter()
                                .any(|t| t.iter().all(|v| (v.y - height).abs() < 0.011)),
                            "both authored stations retained"
                        );
                    }
                    for tri in bindings {
                        for at in [
                            tri[0],
                            tri[1],
                            tri[2],
                            (tri[0] + tri[1]) * 0.5,
                            (tri[1] + tri[2]) * 0.5,
                            (tri[2] + tri[0]) * 0.5,
                            (tri[0] + tri[1] + tri[2]) / 3.0,
                        ] {
                            let origin = Vec3::Y * at.y;
                            let ray = (at - origin).normalize();
                            let hit = support
                                .outer_surface(origin, ray)
                                .expect("actual emitted calf supports binding");
                            let gap = (at - hit).dot(ray);
                            assert!((-0.0005..=0.04).contains(&gap), "binding fits emitted calf: gap {gap}, {model:?}/{woman}/{build}/{shin:?}");
                        }
                    }
                    assert!(!calf.iter().any(|(_, c)| c.normalize().distance(tag) < 0.001),
                        "bare foot pigment must not create a boot shaft: {model:?}/{woman}/{build}/{shin:?}");
                }
            }
        }
    }
}

fn aquator_tendril_tips(world: &World, root: Entity) -> [Vec3; 2] {
    let segments = &world.get::<Rig>(root).unwrap().segments;
    assert_eq!(segments.len(), 8, "two four-segment tendrils");
    [0, 4].map(|start| {
        let chain = &segments[start..start + 4];
        let local = |e| world.get::<Transform>(e).unwrap();
        // Chain steps are identical; the distal segment ends one step
        // beyond its hinge. Measure in the head frame, not just the lunge.
        let end = local(chain[1]).translation;
        let path = chain.iter().fold(Affine3A::IDENTITY, |path, e| {
            path * local(*e).compute_affine()
        });
        path.transform_point3(end)
    })
}

#[test]
fn beast_reaches_keep_their_head_claws_and_tendrils_in_motion_before_contact() {
    let mut failures = Vec::new();
    for (model, ability) in [
        (CreatureModel::Xeroc, "rogue.ambush_from_guise"),
        (CreatureModel::Aquator, "rogue.corrode"),
        (CreatureModel::Jabberwock, "basic_melee"),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let rig = app.world().get::<Rig>(root).unwrap();
        let parts = match model {
            CreatureModel::Xeroc => [J::Lift, J::Neck].map(|j| rig.joint(j).unwrap()),
            CreatureModel::Aquator => [rig.segments[0], rig.segments[4]],
            _ => [J::FLs, J::FRs].map(|j| rig.joint(j).unwrap()),
        };
        let motion = Move::for_ability(ability, None);
        let mut sample = |before: f32| {
            let phase = motion.impact() - (before + 0.016) / motion.duration();
            app.world_mut().get_mut::<Anim>(root).unwrap().action = Some((motion, phase));
            app.update();
            parts.map(|e| *app.world().get::<Transform>(e).unwrap())
        };
        // Straddle the fastest part of the approach at several sampling rates.
        for hz in [25, 30, 60, 120] {
            let dt = 1.0 / hz as f32;
            let mut speed = 0.0_f32;
            for ms in (0..=120).step_by(5) {
                let before = ms as f32 * 0.001;
                let a = sample(before + dt);
                let b = sample(before);
                for (from, to) in a.into_iter().zip(b) {
                    let step = if model == CreatureModel::Xeroc {
                        from.translation.distance(to.translation)
                    } else {
                        from.rotation.angle_between(to.rotation)
                    };
                    speed = speed.max(step / dt);
                }
            }
            let limit = if model == CreatureModel::Xeroc {
                3.3
            } else {
                23.0
            };
            eprintln!("{model:?} {hz} Hz peak speed {speed:.2}");
            if speed > limit {
                failures.push((model, hz, speed));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn aquator_corrosion_tendrils_extend_toward_contact() {
    let (mut app, root) = animate_look(Look::of(CreatureModel::Aquator, 42), 12, |_| Vec3::ZERO);
    let motion = Move::for_ability("rogue.corrode", None);
    assert_eq!(motion, Move::Touch(Accent::Amber));
    let rest = aquator_tendril_tips(app.world(), root);
    let mut sample = |phase| {
        app.world_mut().get_mut::<Anim>(root).unwrap().action =
            Some((motion, phase - 0.016 / motion.duration()));
        app.update();
        aquator_tendril_tips(app.world(), root)
    };
    let wind_up = sample(0.30);
    let contact = sample(motion.impact());
    for i in 0..2 {
        assert!(
            contact[i].z > rest[i].z + 0.05 && contact[i].z > wind_up[i].z + 0.10,
            "tendril {i} needs to lead the contact, rest={:?}, wind-up={:?}, contact={:?}",
            rest[i],
            wind_up[i],
            contact[i],
        );
        assert!(
            contact[i].y > rest[i].y + 0.07,
            "tendril {i} folds down rather than sweeping up at contact: {:?}",
            contact[i],
        );
    }
}

#[test]
fn aquator_curls_the_tendril_tips_after_corrosion_contact() {
    let motion = Move::for_ability("rogue.corrode", None);
    let sample = |cue| {
        let (mut app, root) =
            animate_look(Look::of(CreatureModel::Aquator, 42), 12, |_| Vec3::ZERO);
        app.world_mut().get_mut::<Anim>(root).unwrap().action = cue;
        app.update();
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        [3, 7].map(|i| world.get::<Transform>(rig.segments[i]).unwrap().rotation * Vec3::NEG_Y)
    };
    let rest = sample(None);
    let hit = motion.impact();
    let pose = |phase| sample(Some((motion, phase - 0.016 / motion.duration())));
    let recoil = pose(hit + 0.38 * (1.0 - hit));
    for (tip, idle) in recoil.into_iter().zip(rest) {
        assert!(
            tip.z < idle.z - 0.30,
            "the tip should curl back after contact, tip {tip:?}, idle {idle:?}"
        );
    }
    for (tip, idle) in pose(0.99).into_iter().zip(rest) {
        assert!(tip.distance(idle) < 0.03, "the tip must settle again");
    }
}

#[test]
fn aquator_releases_its_corrosion_sweep_into_each_death() {
    let motion = Move::for_ability("rogue.corrode", None);
    for death in [
        DeathMotion::Collapse,
        DeathMotion::Stagger,
        DeathMotion::Dramatic,
    ] {
        let (mut app, root) =
            animate_look(Look::of(CreatureModel::Aquator, 42), 12, |_| Vec3::ZERO);
        let lift = app
            .world()
            .get::<Rig>(root)
            .unwrap()
            .joint(J::Lift)
            .unwrap();
        let sample = |app: &App| {
            let p = app.world().get::<Transform>(lift).unwrap().translation;
            (p, aquator_tendril_tips(app.world(), root))
        };
        app.world_mut().get_mut::<Anim>(root).unwrap().act(motion);
        app.world_mut().get_mut::<Anim>(root).unwrap().action =
            Some((motion, motion.impact() - 0.016 / motion.duration()));
        app.update();
        let live = sample(&app);
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .preview_death(death);
        app.update();
        let entering = sample(&app);
        let gap = live.0.distance(entering.0);
        let tip = live
            .1
            .into_iter()
            .zip(entering.1)
            .map(|(live, after)| live.distance(after))
            .fold(0.0_f32, f32::max);
        assert!(
            gap < 0.055 && tip < 0.038,
            "{death:?} release jumped lift={gap:.3}, tip={tip:.3}"
        );
        let (mut control, body) =
            animate_look(Look::of(CreatureModel::Aquator, 42), 13, |_| Vec3::ZERO);
        control
            .world_mut()
            .get_mut::<Anim>(body)
            .unwrap()
            .preview_death(death);
        for _ in 0..50 {
            app.update();
            control.update();
        }
        control.update();
        let after = aquator_tendril_tips(app.world(), root);
        let reference = aquator_tendril_tips(control.world(), body);
        assert!(
            after
                .into_iter()
                .zip(reference)
                .all(|(a, b)| a.distance(b) < 1e-5),
            "only the first part of the fall should carry the action"
        );
    }
}

#[test]
fn xeroc_carries_projecting_jaws_into_an_interrupted_ambush_fall() {
    let ambush = Move::for_ability("rogue.ambush_from_guise", None);
    let sample = |app: &App, root| {
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        let joint = |id| world.get::<Transform>(rig.joint(id).unwrap()).unwrap();
        let head_frame = [J::Lift, J::Body, J::Neck, J::Head]
            .into_iter()
            .fold(Affine3A::IDENTITY, |frame, id| {
                frame * joint(id).compute_affine()
            });
        (
            head_frame.transform_point3(Vec3::new(0.0, 0.0, 0.22)),
            joint(J::Jaw).rotation * Vec3::Z,
        )
    };
    for death in [
        DeathMotion::Collapse,
        DeathMotion::Stagger,
        DeathMotion::Dramatic,
    ] {
        let (mut app, root) = animate_look(Look::of(CreatureModel::Xeroc, 42), 12, |_| Vec3::ZERO);
        let (mut plain, control) =
            animate_look(Look::of(CreatureModel::Xeroc, 42), 12, |_| Vec3::ZERO);
        app.world_mut().get_mut::<Anim>(root).unwrap().act(ambush);
        for _ in 0..(ambush.impact() * ambush.duration() / 0.016).ceil() as usize {
            app.update();
            plain.update();
        }
        let live = sample(&app, root);
        assert!(live.1.y < -0.5, "ambush fixture needs projected fangs");
        for (app, root) in [(&mut app, root), (&mut plain, control)] {
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .preview_death(death);
            app.update();
        }
        let into_fall = sample(&app, root);
        assert!(
            into_fall.0.distance(live.0) < 0.050 && into_fall.1.distance(live.1) < 0.12,
            "{death:?}: snout or jaw snapped on first fall frame: {live:?} -> {into_fall:?}"
        );
        for _ in 0..35 {
            app.update();
            plain.update();
        }
        let released = sample(&app, root);
        let ordinary = sample(&plain, control);
        assert!(released.0.distance(ordinary.0) < 1e-5);
        assert!(released.1.distance(ordinary.1) < 1e-5);
    }
}

#[test]
fn dragon_and_griffin_keep_distal_wings_on_their_own_sides_when_mantling() {
    use bevy::mesh::VertexAttributeValues;
    for (model, ability) in [
        (CreatureModel::Dragon, "rogue.breath_weapon"),
        (CreatureModel::Griffin, "rogue.fear"),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let motion = Move::for_ability(ability, None);
        app.world_mut().get_mut::<Anim>(root).unwrap().action =
            Some((motion, motion.impact() - 0.016 / motion.duration()));
        app.update();
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        let meshes = world.resource::<Assets<Mesh>>();
        let local = |entity| world.get::<Transform>(entity).unwrap().compute_affine();
        for (wing, tip, side) in [(J::WingL, J::WingTipL, 1.0), (J::WingR, J::WingTipR, -1.0)] {
            let tip = rig.joint(tip).unwrap();
            let frame = local(rig.joint(wing).unwrap()) * local(tip);
            let mut min_side = f32::INFINITY;
            let mut max_side = f32::NEG_INFINITY;
            for child in world.get::<Children>(tip).unwrap().iter() {
                let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
                    continue;
                };
                let Some(VertexAttributeValues::Float32x3(vertices)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("wing positions");
                };
                for vertex in vertices {
                    let at = local(child).transform_point3((*vertex).into());
                    if at.z < -0.18 {
                        let outward = side * frame.transform_point3(at).x;
                        min_side = min_side.min(outward);
                        max_side = max_side.max(outward);
                    }
                }
            }
            assert!(
                min_side > 0.08 && max_side > 0.29,
                "{model:?} {wing:?} folds into the torso at peak: outward range {min_side:.4}..{max_side:.4}"
            );
        }
    }
}

#[test]
fn dragon_finishes_its_inhale_then_aims_through_the_breath() {
    let breath = Move::for_ability("rogue.breath_weapon", None);
    let hit = breath.impact();
    for build in 0..3 {
        let look = Look::with_choice(
            CreatureModel::Dragon,
            42,
            Some(Variant { build, ..default() }),
        );
        let sample = |phase: Option<f32>| {
            let (mut app, root) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.yaw = 0.0;
            anim.action = phase.map(|t| (breath, t - 0.016 / breath.duration()));
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let rotation = |j| {
                world
                    .get::<Transform>(rig.joint(j).unwrap())
                    .unwrap()
                    .rotation
            };
            let snout = [J::Lift, J::Body, J::Neck, J::Head]
                .into_iter()
                .fold(Quat::IDENTITY, |frame, joint| frame * rotation(joint))
                * Vec3::Z;
            let jaw = rotation(J::Jaw) * Vec3::Z;
            (snout, jaw)
        };
        let (inhale, _) = sample(Some(hit - 0.05));
        assert!(
            inhale.y > 0.22,
            "build {build}: incomplete late inhale: {inhale:?}"
        );
        for phase in [hit, 0.76] {
            let (snout, jaw) = sample(Some(phase));
            assert!(
                snout.y.abs() < 0.08 && snout.z > 0.98 && jaw.y < -0.65,
                "build {build} phase {phase}: muzzle and open jaw must face the breath, snout {snout:?}, jaw {jaw:?}"
            );
        }
        let (settled, jaw) = sample(Some(1.01));
        let (rest_snout, rest_jaw) = sample(None);
        assert!(
            settled.distance(rest_snout) < 0.005 && jaw.distance(rest_jaw) < 0.005,
            "build {build}: release did not return to ordinary rest: {settled:?}, {jaw:?}"
        );
    }
}

#[test]
fn griffin_fans_its_wings_with_the_roar_not_during_the_first_head_lift() {
    let roar = Move::for_ability("rogue.fear", None);
    let look = Look::of(CreatureModel::Griffin, 42);
    let sample = |phase: Option<f32>| {
        let (mut app, root) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
        app.world_mut().get_mut::<Anim>(root).unwrap().action =
            phase.map(|phase| (roar, phase - 0.016 / roar.duration()));
        app.update();
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        [J::Neck, J::Jaw, J::WingL, J::WingR].map(|joint| {
            world
                .get::<Transform>(rig.joint(joint).unwrap())
                .unwrap()
                .rotation
        })
    };
    let [neck, jaw, left, right] = sample(None);
    let [lifted, closed, folded_l, folded_r] = sample(Some(0.16));
    assert!(neck.angle_between(lifted) > 0.35, "head signals the windup");
    assert!(
        jaw.angle_between(closed) < 0.05,
        "beak opens after the lift"
    );
    for (rest, folded) in [(left, folded_l), (right, folded_r)] {
        let angle = rest.angle_between(folded);
        assert!(angle < 0.10, "wing opens before the beak: {angle:.3}");
    }

    let [_, open, spread_l, spread_r] = sample(Some(roar.impact()));
    assert!(jaw.angle_between(open) > 0.55, "beak opens at contact");
    for (rest, spread) in [(left, spread_l), (right, spread_r)] {
        assert!(rest.angle_between(spread) > 0.60, "wing fans at contact");
    }

    let [_, _, late_l, late_r] = sample(Some(0.975));
    for (rest, late) in [(left, late_l), (right, late_r)] {
        assert!(
            rest.angle_between(late) < 0.10,
            "wing folds after the call follow-through"
        );
    }
}

#[test]
fn griffin_roar_opens_its_lower_beak_and_releases_it_when_interrupted() {
    let roar = Move::for_ability("rogue.fear", None);
    let (mut app, root) = animate_look(Look::of(CreatureModel::Griffin, 42), 12, |_| Vec3::ZERO);
    let world = app.world();
    let rig = world.get::<Rig>(root).unwrap();
    let head = rig.joint(J::Head).unwrap();
    let jaw = rig
        .joint(J::Jaw)
        .expect("Griffin needs an articulated lower beak");
    assert_eq!(world.get::<ChildOf>(jaw).unwrap().parent(), head);
    let meshes = world.resource::<Assets<Mesh>>();
    let mandible = points_under(world, meshes, jaw);
    let tip = mandible
        .into_iter()
        .max_by(|a, b| a.z.total_cmp(&b.z))
        .unwrap();
    let sample = |app: &App| {
        let at = app.world().get::<Transform>(jaw).unwrap();
        (at.translation, at.transform_point(tip))
    };
    let (hinge, closed) = sample(&app);
    assert!(
        closed.z > 0.255 && closed.y.abs() < 0.024,
        "closed lower tip {closed:?}"
    );
    app.world_mut().get_mut::<Anim>(root).unwrap().act(roar);
    for _ in 0..(roar.duration() * roar.impact() / 0.016).ceil() as usize {
        app.update();
    }
    let (stayed, open) = sample(&app);
    assert!(
        stayed.distance(hinge) < 1e-5,
        "the hinge stays in the cheek"
    );
    assert!(
        open.y < closed.y - 0.068 && open.z > 0.21,
        "gape opens down from the pivot: {open:?}"
    );
    app.world_mut()
        .get_mut::<Anim>(root)
        .unwrap()
        .preview_death(DeathMotion::Collapse);
    app.update();
    assert!(
        open.distance(sample(&app).1) < 0.014,
        "the beak must not snap shut at death"
    );
    for _ in 0..110 {
        app.update();
    }
    let (_, settled) = sample(&app);
    assert!(
        settled.y > open.y + 0.050 && settled.y < closed.y - 0.005,
        "the dead beak rests slightly ajar"
    );
}

#[test]
fn winged_displays_do_not_release_ahead_of_delayed_contact() {
    for (model, ability) in [
        (CreatureModel::Griffin, "rogue.fear"),
        (CreatureModel::Dragon, "rogue.breath_weapon"),
    ] {
        let cue = Move::for_ability(ability, None);
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let (mut living, control) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        for (app, root) in [(&mut app, root), (&mut living, control)] {
            app.world_mut().get_mut::<Anim>(root).unwrap().act(cue);
        }
        for _ in 0..(cue.duration() * cue.impact() / 0.016).ceil() as usize {
            app.update();
            living.update();
        }
        let read = |app: &App, root: Entity| {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            [J::WingL, J::WingTipL, J::Jaw].map(|j| {
                world
                    .get::<Transform>(rig.joint(j).unwrap())
                    .unwrap()
                    .rotation
            })
        };
        let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
        assert!(anim.die(true, 0.4));
        anim.hit(0.4);
        for frame in 1..=9 {
            app.update();
            living.update();
            let gap = read(&app, root)
                .into_iter()
                .zip(read(&living, control))
                .map(|(a, b)| a.angle_between(b))
                .fold(0.0_f32, f32::max);
            assert!(
                gap < 0.075,
                "{model:?} pitch/wing gap {gap:.3} at {frame} frames before impact"
            );
        }
        for _ in 9..25 {
            app.update();
            living.update();
        }
        let contact = read(&app, root);
        let expected = read(&living, control);
        assert!(contact
            .into_iter()
            .zip(expected)
            .all(|(a, b)| a.angle_between(b) < 0.095));
        for _ in 0..17 {
            app.update();
            living.update();
        }
        let anim = app.world().get::<Anim>(root).unwrap();
        assert!(
            anim.dead.unwrap() < 0.0,
            "corridor-facing fall must still wait"
        );
        let wing = read(&app, root)[0];
        assert!(
            wing.angle_between(contact[0]) > 0.4,
            "release should finish before the grounded fall"
        );
    }
}

#[test]
fn winged_beasts_release_breath_and_roar_into_their_falls() {
    for (model, ability) in [
        (CreatureModel::Dragon, "rogue.breath_weapon"),
        (CreatureModel::Griffin, "rogue.fear"),
    ] {
        let motion = Move::for_ability(ability, None);
        let sample = |app: &App, root: Entity| {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let asset = world.resource::<Assets<Mesh>>();
            let joint = |j| rig.joint(j).unwrap();
            let local = |j| *world.get::<Transform>(joint(j)).unwrap();
            let tips = [(J::WingL, J::WingTipL), (J::WingR, J::WingTipR)].map(|(wing, tip)| {
                let frame = local(wing).compute_affine() * local(tip).compute_affine();
                let outer = points_under(world, asset, joint(tip))
                    .into_iter()
                    .min_by(|a, b| a.z.total_cmp(&b.z))
                    .expect("authored wing geometry");
                frame.transform_point3(outer)
            });
            let expression = [J::Neck, J::Head, J::Jaw].map(|joint| local(joint).rotation);
            (tips, expression)
        };
        for death in [
            DeathMotion::Collapse,
            DeathMotion::Stagger,
            DeathMotion::Dramatic,
        ] {
            let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
            let (mut control, body) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
            app.world_mut().get_mut::<Anim>(root).unwrap().act(motion);
            // Play the wind-up rather than jumping from idle to impact in
            // one frame, which would retain nearly all of the idle fidget.
            let frames = (motion.impact() * motion.duration() / 0.016).ceil() as usize;
            for _ in 0..frames {
                app.update();
                control.update();
            }
            let before = sample(&app, root);
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .preview_death(death);
            control
                .world_mut()
                .get_mut::<Anim>(body)
                .unwrap()
                .preview_death(death);
            app.update();
            control.update();
            let after = sample(&app, root);
            let gap = before
                .0
                .into_iter()
                .zip(after.0)
                .map(|(a, b)| a.distance(b))
                .fold(0.0_f32, f32::max);
            assert!(gap < 0.062, "{model:?} {death:?}: wingtip snapped {gap:.3}");
            for ((joint, before), after) in [J::Neck, J::Head, J::Jaw]
                .into_iter()
                .zip(before.1)
                .zip(after.1)
            {
                let angle = before.angle_between(after);
                assert!(
                    angle < 0.075,
                    "{model:?} {death:?}: {joint:?} snapped {angle:.3}"
                );
            }
            for _ in 0..48 {
                app.update();
                control.update();
            }
            let (released, expression) = sample(&app, root);
            let (plain, ordinary_expression) = sample(&control, body);
            for (tip, reference) in released.into_iter().zip(plain) {
                assert!(tip.distance(reference) < 1e-5);
            }
            for (released, ordinary) in expression.into_iter().zip(ordinary_expression) {
                assert!(released.abs_diff_eq(ordinary, 1e-5));
            }
        }
    }
}

#[test]
fn medusa_front_serpents_turn_toward_their_gaze_target() {
    use bevy::mesh::VertexAttributeValues;

    let (mut app, root) = animate_look(Look::of(CreatureModel::Medusa, 42), 12, |_| Vec3::ZERO);
    let motion = Move::for_ability("rogue.confusing_gaze", None);
    assert_eq!(motion, Move::Gaze);
    let world = app.world();
    let rig = world.get::<Rig>(root).unwrap();
    let mut front = Vec::new();
    for &segment in &rig.segments {
        let hinge = world.get::<Transform>(segment).unwrap().translation;
        if hinge.z <= 0.01 {
            continue;
        }
        // The far ends of the emitted segments contain the heads, not the
        // collars. Pick the distal horizontal vertex in local space so this
        // witness sees an aim change even if the entire actor lunges.
        let tip = world
            .get::<Children>(segment)
            .unwrap()
            .iter()
            .filter_map(|e| {
                let handle = world.get::<Mesh3d>(e)?;
                let asset = world.resource::<Assets<Mesh>>().get(&handle.0)?;
                let local = world.get::<Transform>(e)?.compute_affine();
                let VertexAttributeValues::Float32x3(v) =
                    asset.attribute(Mesh::ATTRIBUTE_POSITION)?
                else {
                    return None;
                };
                v.iter()
                    .map(|&v| local.transform_point3(Vec3::from_array(v)))
                    .max_by(|a, b| a.x.hypot(a.z).total_cmp(&b.x.hypot(b.z)))
            })
            .max_by(|a, b| a.x.hypot(a.z).total_cmp(&b.x.hypot(b.z)))
            .expect("each front serpent must have an emitted head");
        front.push((segment, hinge.x.signum(), tip));
    }
    assert_eq!(front.len(), 4);
    assert_eq!(front.iter().filter(|(_, side, _)| *side > 0.0).count(), 2);
    let sample = |app: &App| {
        front
            .iter()
            .map(|&(segment, _, tip)| {
                let local = app.world().get::<Transform>(segment).unwrap();
                (local.translation, local.rotation * tip)
            })
            .collect::<Vec<_>>()
    };
    let rest = sample(&app);
    let mut at = |phase| {
        app.world_mut().get_mut::<Anim>(root).unwrap().action =
            Some((motion, phase - 0.016 / motion.duration()));
        app.update();
        sample(&app)
    };
    let contact = at(motion.impact());
    let recovery = at(0.995);
    for (i, &(_, side, _)) in front.iter().enumerate() {
        let (root, reach) = contact[i];
        assert_eq!(root, rest[i].0, "serpent {i} detached from the scalp");
        assert!(
            reach.z >= 0.055 && reach.z > rest[i].1.z + 0.09,
            "front serpent {i} looks away at gaze contact: rest={:?}, gaze={reach:?}",
            rest[i].1
        );
        assert!(reach.x * side > 0.04, "serpent {i} crossed the crown");
        assert!(reach.y > 0.035, "serpent {i} dipped into the face");
        assert!(
            recovery[i].1.z < reach.z - 0.06,
            "serpent {i} did not release its gaze"
        );
    }
}

#[test]
fn medusa_gaze_preserves_occupied_grips_and_uses_each_free_arm() {
    let motion = Move::Gaze;
    for (occupied, shield) in [
        ([false, false], false),
        ([true, false], false),
        ([false, true], false),
        ([true, true], false),
        ([false, false], true),
        ([true, false], true),
    ] {
        let mut look = Look::of(CreatureModel::Medusa, 42).with_grip_occupancy(occupied);
        if shield {
            look = look.equipped(Equipment {
                shield: Some(tor_protocol::livery::Livery::ROYAL),
                ..default()
            });
        }
        let (mut app, root) = animate_look(look, 12, |_| Vec3::ZERO);
        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
        attach_test_props(&mut app, root, &mut library, occupied);
        let mut sample = |phase: Option<f32>| {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.quiet = true;
            anim.yaw = 0.0;
            anim.action = phase.map(|t| (motion, t - 0.016 / motion.duration()));
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            assert_eq!(world.get::<Anim>(root).unwrap().held_props, occupied);
            let local = |j| *world.get::<Transform>(rig.joint(j).unwrap()).unwrap();
            (
                GripSide::ALL.map(|side| side.arm_chain().map(|j| local(j).rotation)),
                local(J::Head).rotation,
                local(J::Torso).rotation,
                rig.segments
                    .iter()
                    .map(|e| world.get::<Transform>(*e).unwrap().rotation)
                    .collect::<Vec<_>>(),
            )
        };
        let rest = sample(None);
        let contact = sample(Some(motion.impact()));
        // Both grips may be unavailable. The stare and serpent crown still
        // animate, independent of what the character holds.
        assert!(contact.1.angle_between(rest.1) > 0.07);
        assert!(contact.2.angle_between(rest.2) > 0.07);
        assert!(
            contact.3.iter().zip(&rest.3).any(|(a, b)| a.angle_between(*b) > 0.15)
        );
        let free = [!occupied[0], !occupied[1] && !shield];
        for side in GripSide::ALL {
            let i = side.index();
            if free[i] {
                for j in [0, 1] {
                    assert!(
                        contact.0[i][j].angle_between(rest.0[i][j]) > 0.35,
                        "{occupied:?}/shield={shield}/{side:?}: free arm lost the gaze gesture"
                    );
                }
            } else {
                for phase in [0.06, 0.12, motion.impact(), 0.75, 0.92, 0.995] {
                    let actual = sample(Some(phase));
                    for (a, b) in actual.0[i].into_iter().zip(rest.0[i]) {
                        assert!(
                            a.angle_between(b) < 0.06,
                            "{occupied:?}/shield={shield}/{side:?}/{phase}: occupied arm left its carry"
                        );
                    }
                }
            }
        }
        let recovered = sample(Some(0.995));
        for (arm, baseline) in recovered.0.into_iter().zip(rest.0) {
            for (a, b) in arm.into_iter().zip(baseline) {
                assert!(a.angle_between(b) < 0.06);
            }
        }
    }
}

#[test]
fn medusa_arms_ease_out_of_a_gaze_interrupted_by_death() {
    let look = Look::of(CreatureModel::Medusa, 42);
    let samples = |app: &App, root| {
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        [J::ArmL, J::ArmR, J::ForeL, J::ForeR].map(|joint| {
            world
                .get::<Transform>(rig.joint(joint).unwrap())
                .unwrap()
                .rotation
        })
    };

    for death in [
        DeathMotion::Collapse,
        DeathMotion::Stagger,
        DeathMotion::Dramatic,
    ] {
        let (mut interrupted, root) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
        let (mut control, other) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
        interrupted
            .world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .act(Move::Gaze);
        for _ in 0..32 {
            interrupted.update();
            control.update();
        }
        let mut previous = samples(&interrupted, root);
        let relaxed = samples(&control, other);
        assert!(
            previous
                .iter()
                .zip(relaxed)
                .all(|(a, b)| a.angle_between(b) > 0.35),
            "positive fixture: both shoulders and elbows must have entered the gaze pose"
        );

        interrupted
            .world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .preview_death(death);
        control
            .world_mut()
            .get_mut::<Anim>(other)
            .unwrap()
            .preview_death(death);
        for step in 0..14 {
            interrupted.update();
            control.update();
            assert!(interrupted
                .world()
                .get::<Anim>(root)
                .unwrap()
                .action
                .is_none());
            let current = samples(&interrupted, root);
            for (joint, (prior, next)) in previous.into_iter().zip(current).enumerate() {
                let travel = prior.angle_between(next);
                assert!(
                    travel < 0.22,
                    "{death:?} step {step}, arm joint {joint} snapped {travel:.3} radians"
                );
            }
            previous = current;
        }
        for (actual, expected) in previous.into_iter().zip(samples(&control, other)) {
            assert!(
                actual.abs_diff_eq(expected, 1e-5),
                "{death:?}: ordinary fall must take over after the entry blend"
            );
        }
    }
}

#[test]
fn wraith_free_hand_eases_out_of_energy_drain_when_death_interrupts_it() {
    assert_drain_fall_continuity(CreatureModel::Wraith);
}

#[test]
fn vampire_free_hand_eases_out_of_vitality_drain_when_death_interrupts_it() {
    assert_drain_fall_continuity(CreatureModel::Vampire);
}

fn assert_drain_fall_continuity(model: CreatureModel) {
    let sample = |app: &App, root: Entity, joint: J| {
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        *world.get::<Transform>(rig.joint(joint).unwrap()).unwrap()
    };
    let look = Look::of(model, 42);
    let arms = [J::ArmL, J::ForeL, J::HandL];
    for (frames, witness) in [(25, J::ArmL), (44, J::ForeL)] {
        for motion in [
            DeathMotion::Collapse,
            DeathMotion::Stagger,
            DeathMotion::Dramatic,
        ] {
            let (mut draining, root) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
            let (mut control, other) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
            draining
                .world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .act(Move::Drain);
            for _ in 0..frames {
                draining.update();
                control.update();
            }
            assert!(
                sample(&draining, root, witness)
                    .rotation
                    .angle_between(sample(&control, other, witness).rotation)
                    > 0.65,
                "fixture must reach or draw with the free hand before death"
            );
            let mut prior = arms.map(|joint| sample(&draining, root, joint).rotation);
            for (app, entity) in [(&mut draining, root), (&mut control, other)] {
                app.world_mut()
                    .get_mut::<Anim>(entity)
                    .unwrap()
                    .preview_death(motion);
            }
            for frame in 0..15 {
                draining.update();
                control.update();
                assert!(draining.world().get::<Anim>(root).unwrap().action.is_none());
                for joint in [J::Lift, J::Hips, J::LegL, J::ShinL, J::FootL] {
                    assert_eq!(
                        sample(&draining, root, joint),
                        sample(&control, other, joint),
                        "do not re-pose the root or lower body"
                    );
                }
                let current = arms.map(|joint| sample(&draining, root, joint).rotation);
                for (a, b) in prior.into_iter().zip(current) {
                    let travel = a.angle_between(b);
                    let limit = if frame == 0 { 0.12 } else { 0.29 };
                    assert!(
                        travel < limit,
                        "{motion:?}/{frames} frame {frame}: free arm snapped {travel:.3} radians"
                    );
                }
                prior = current;
            }
            for (i, joint) in arms.into_iter().enumerate() {
                assert!(
                    prior[i].abs_diff_eq(sample(&control, other, joint).rotation, 1e-5),
                    "ordinary fall must take over"
                );
            }
        }
    }
}

#[test]
fn medusa_crown_releases_the_gaze_smoothly_when_death_interrupts_it() {
    for death in [
        DeathMotion::Collapse,
        DeathMotion::Stagger,
        DeathMotion::Dramatic,
    ] {
        let model = Look::of(CreatureModel::Medusa, 42);
        let (mut app, root) = animate_look(model.clone(), 12, |_| Vec3::ZERO);
        let front: Vec<_> = {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let meshes = world.resource::<Assets<Mesh>>();
            rig.segments
                .iter()
                .copied()
                .filter(|&e| world.get::<Transform>(e).unwrap().translation.z > 0.01)
                .map(|e| {
                    let tip = points_under(world, meshes, e)
                        .into_iter()
                        .max_by(|a, b| a.x.hypot(a.z).total_cmp(&b.x.hypot(b.z)))
                        .expect("emitted crown serpent");
                    (e, tip)
                })
                .collect()
        };
        assert_eq!(front.len(), 4);
        let tips = |app: &App| {
            front
                .iter()
                .map(|&(segment, tip)| {
                    app.world()
                        .get::<Transform>(segment)
                        .unwrap()
                        .transform_point(tip)
                })
                .collect::<Vec<_>>()
        };
        app.world_mut().get_mut::<Anim>(root).unwrap().action =
            Some((Move::Gaze, Move::Gaze.impact() - 0.016));
        app.update();
        let mut prior = tips(&app);
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .preview_death(death);
        for step in 0..12 {
            app.update();
            assert!(app.world().get::<Anim>(root).unwrap().action.is_none());
            let here = tips(&app);
            for (i, (&new, &old)) in here.iter().zip(&prior).enumerate() {
                assert!(
                    new.distance(old) < 0.045,
                    "{death:?} step {step}, serpent {i}: tip snapped from {old:?} to {new:?}"
                );
            }
            prior = here;
        }
        for _ in 0..210 {
            app.update();
        }
        assert_eq!(app.world().get::<Anim>(root).unwrap().dead, Some(1.0));
        let (mut control, control_root) = animate_look(model, 12, |_| Vec3::ZERO);
        let mut anim = control.world_mut().get_mut::<Anim>(control_root).unwrap();
        anim.preview_death(death);
        anim.dead = Some(1.0);
        control.update();
        let control_world = control.world();
        let control_rig = control_world.get::<Rig>(control_root).unwrap();
        for (&segment, &other) in app
            .world()
            .get::<Rig>(root)
            .unwrap()
            .segments
            .iter()
            .zip(&control_rig.segments)
        {
            let settled = app.world().get::<Transform>(segment).unwrap();
            assert_eq!(
                *settled,
                *control_world.get::<Transform>(other).unwrap(),
                "{death:?}: interrupted gaze must settle like any other death"
            );
        }
    }
}

#[test]
fn medusa_death_braces_and_fans_its_crown_without_moving_attachments() {
    let mut terminal = Vec::new();
    for (motion, phase) in [
        (DeathMotion::Collapse, 0.5),
        (DeathMotion::Stagger, 0.12),
        (DeathMotion::Dramatic, 0.37),
    ] {
        let (mut app, root) = animate_look(Look::of(CreatureModel::Medusa, 42), 12, |_| Vec3::ZERO);
        let crown = |app: &App| {
            let world = app.world();
            world
                .get::<Rig>(root)
                .unwrap()
                .segments
                .iter()
                .map(|segment| *world.get::<Transform>(*segment).unwrap())
                .collect::<Vec<_>>()
        };
        let native = crown(&app);
        {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.preview_death(motion);
            anim.dead = Some(phase);
        }
        app.update();
        let beat = crown(&app);
        for (a, b) in native.iter().zip(&beat) {
            assert_eq!(
                a.translation, b.translation,
                "serpent root must stay seated"
            );
            assert!(b.rotation.is_finite());
        }
        let radial_tilt = beat
            .iter()
            .map(|t| {
                let radial = t.translation.with_y(0.0).normalize_or(Vec3::Z);
                (t.rotation * Vec3::Y).dot(radial)
            })
            .sum::<f32>()
            / beat.len() as f32;
        match motion {
            DeathMotion::Stagger => assert!(radial_tilt < -0.06, "crown brace {radial_tilt}"),
            DeathMotion::Dramatic => assert!(radial_tilt > 0.25, "crown fan {radial_tilt}"),
            DeathMotion::Collapse => {}
        }
        app.world_mut().get_mut::<Anim>(root).unwrap().dead = Some(1.0);
        app.update();
        let settled = crown(&app);
        if terminal.is_empty() {
            terminal = settled;
        } else {
            assert_eq!(settled, terminal, "variants must reach one corpse pose");
        }
    }
}

#[test]
fn emu_settles_its_head_and_body_on_the_ground() {
    use bevy::mesh::VertexAttributeValues;

    for seed in [2.0, 7.0] {
        let (mut app, root) = animate_look(Look::of(CreatureModel::Emu, 42), 2, |_| Vec3::ZERO);
        let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
        a.seed = seed;
        a.dead = Some(0.0);
        for _ in 0..75 {
            app.update();
        }

        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        let meshes = world.resource::<Assets<Mesh>>();
        let head = rig.joint(J::Head).unwrap();
        let body = rig.joint(J::Body).unwrap();
        let mut head_floor = f32::INFINITY;
        let mut body_floor = f32::INFINITY;
        let mut stack = vec![(root, Affine3A::IDENTITY, root)];
        while let Some((node, at, parent)) = stack.pop() {
            if parent == head || parent == body {
                if let Some(mesh) = world.get::<Mesh3d>(node).and_then(|m| meshes.get(&m.0)) {
                    let Some(VertexAttributeValues::Float32x3(vertices)) =
                        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        panic!("emu support mesh positions");
                    };
                    let min = if parent == head {
                        &mut head_floor
                    } else {
                        &mut body_floor
                    };
                    for &v in vertices {
                        *min = min.min(at.transform_point3(v.into()).y / rig.scale);
                    }
                }
            }
            if let Some(children) = world.get::<Children>(node) {
                for child in children.iter() {
                    let local = world.get::<Transform>(child).unwrap().compute_affine();
                    stack.push((child, at * local, node));
                }
            }
        }
        for (part, height) in [("head", head_floor), ("body", body_floor)] {
            assert!(
                (-0.035..=0.06).contains(&height),
                "emu seed {seed} {part} doesn't rest on the ground: {height:.3}"
            );
        }
    }
}

#[test]
fn fallen_winged_beasts_rest_their_heads_on_the_floor() {
    let mut failures = Vec::new();
    for model in [CreatureModel::Dragon, CreatureModel::Griffin] {
        for seed in [2.0, 7.0] {
            let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.seed = seed;
            anim.dead = Some(1.0);
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let meshes = world.resource::<Assets<Mesh>>();
            let transforms = |chain: &[J]| {
                chain.iter().fold(Affine3A::IDENTITY, |parent, &joint| {
                    let entity = rig.joint(joint).unwrap();
                    parent * world.get::<Transform>(entity).unwrap().compute_affine()
                })
            };
            let lowest = |chain: &[J]| {
                let joint = rig.joint(*chain.last().unwrap()).unwrap();
                let points = points_under(world, meshes, joint);
                assert!(!points.is_empty());
                let frame = transforms(chain);
                points
                    .into_iter()
                    .map(|p| frame.transform_point3(p).y / rig.scale)
                    .fold(f32::INFINITY, f32::min)
            };
            let base = [J::Lift, J::Body, J::Neck, J::Head];
            let head = lowest(&base);
            let neck = lowest(&base[..3]);
            if !(-0.035..=0.055).contains(&head) || neck < -0.035 {
                failures.push(format!(
                    "{model:?} seed {seed}: head {head:.3}, neck {neck:.3}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn small_beast_heads_clear_the_floor_on_both_fallen_flanks() {
    let mut failures = Vec::new();
    for model in [CreatureModel::Hellhound, CreatureModel::DragonWhelp] {
        for build in 0..3 {
            for seed in [2.0, 7.0] {
                let look = Look::preview_adjusted(model, 42, |v| v.build = build);
                let (mut app, root) = animate_look(look, 2, |_| Vec3::ZERO);
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                anim.seed = seed;
                anim.dead = Some(1.0);
                app.update();
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                let meshes = world.resource::<Assets<Mesh>>();
                let lowest = |chain: &[J]| {
                    let joint = rig.joint(*chain.last().unwrap()).unwrap();
                    let points = points_under(world, meshes, joint);
                    assert!(!points.is_empty());
                    let frame = chain.iter().fold(Affine3A::IDENTITY, |at, &j| {
                        at * world
                            .get::<Transform>(rig.joint(j).unwrap())
                            .unwrap()
                            .compute_affine()
                    });
                    points
                        .into_iter()
                        .map(|p| frame.transform_point3(p).y / rig.scale)
                        .fold(f32::INFINITY, f32::min)
                };
                let heads = if model == CreatureModel::Hellhound {
                    [
                        lowest(&[J::Lift, J::Body, J::Head]),
                        lowest(&[J::Lift, J::Body, J::SecondHead]),
                    ]
                } else {
                    [lowest(&[J::Lift, J::Body, J::Neck, J::Head]), f32::INFINITY]
                };
                let floor = heads[0].min(heads[1]);
                println!("{model:?} build={build} seed={seed}: head minima={heads:?}");
                if !(-0.035..=0.055).contains(&floor) {
                    failures.push(format!(
                        "{model:?} build={build} seed={seed}: head minima={heads:?}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn rigid_ground_support_survives_cached_spawns_and_standins() {
    for (model, expected_count) in [
        (CreatureModel::Hellhound, 4),
        (CreatureModel::DragonWhelp, 2),
        (CreatureModel::MagicEye, 10),
        (CreatureModel::Tentacle, 0),
    ] {
        let look = Look::of(model, 42);
        let (mut world, cold, mut library, mut meshes) = spawn_one(&look);
        let root = world.spawn(Transform::default()).id();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let warm = spawn(
            &mut Commands::new(&mut queue, &world),
            &mut library,
            &mut meshes,
            root,
            &look,
        );
        queue.apply(&mut world);
        let standin = warm.clone_standin(|entity| entity);
        assert_eq!(cold.ground_support.len(), expected_count);
        for other in [&warm, &standin] {
            assert_eq!(cold.ground_support.len(), other.ground_support.len());
            for (expected, actual) in cold.ground_support.iter().zip(&other.ground_support) {
                assert_eq!(expected.joint, actual.joint);
                assert_eq!(expected.points, actual.points);
                assert!(!actual.points.is_empty() && actual.points.len() <= 98);
            }
        }
    }
}

#[test]
fn small_beast_heads_follow_continuous_death_and_get_up() {
    for model in [CreatureModel::Hellhound, CreatureModel::DragonWhelp] {
        for seed in [2.0, 7.0] {
            for motion in [
                DeathMotion::Collapse,
                DeathMotion::Stagger,
                DeathMotion::Dramatic,
            ] {
                let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
                let chains: &[&[J]] = if model == CreatureModel::Hellhound {
                    &[
                        &[J::Lift, J::Body, J::Head],
                        &[J::Lift, J::Body, J::SecondHead],
                    ]
                } else {
                    &[&[J::Lift, J::Body, J::Neck, J::Head]]
                };
                let sample = |app: &App| {
                    let world = app.world();
                    let rig = world.get::<Rig>(root).unwrap();
                    chains
                        .iter()
                        .map(|chain| {
                            let frame = chain.iter().fold(Affine3A::IDENTITY, |at, &j| {
                                at * world
                                    .get::<Transform>(rig.joint(j).unwrap())
                                    .unwrap()
                                    .compute_affine()
                            });
                            let points = points_under(
                                world,
                                world.resource::<Assets<Mesh>>(),
                                rig.joint(*chain.last().unwrap()).unwrap(),
                            );
                            let floor = points
                                .into_iter()
                                .map(|p| frame.transform_point3(p).y / rig.scale)
                                .fold(f32::INFINITY, f32::min);
                            (Vec3::from(frame.translation) / rig.scale, floor)
                        })
                        .collect::<Vec<_>>()
                };
                let mut previous = sample(&app);
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                anim.seed = seed;
                anim.preview_death(motion);
                let mut worst_floor = f32::INFINITY;
                let mut max_step: f32 = 0.0;
                for _ in 0..240 {
                    app.update();
                    let current = sample(&app);
                    let fall = app.world().get::<Anim>(root).unwrap().death_fall();
                    for ((at, floor), (prior, _)) in current.iter().zip(&previous) {
                        assert!(at.is_finite() && floor.is_finite());
                        max_step = max_step.max(at.distance(*prior));
                        if fall >= 0.80 {
                            worst_floor = worst_floor.min(*floor);
                        }
                    }
                    previous = current;
                    if fall == 1.0 {
                        break;
                    }
                }
                println!("{model:?} {seed} {motion:?}: late floor {worst_floor:.4}, max step {max_step:.4}");
                assert!(
                    worst_floor >= -0.035,
                    "{model:?} {motion:?} {seed} late contact {worst_floor}"
                );
                assert!(
                    max_step < 0.12,
                    "{model:?} {motion:?} {seed} head snapped {max_step}"
                );
                // Revival uses residual fall, not a separate abrupt head pose.
                app.world_mut().get_mut::<Anim>(root).unwrap().dead = None;
                for _ in 0..160 {
                    app.update();
                    let current = sample(&app);
                    for ((at, _), (prior, _)) in current.iter().zip(&previous) {
                        assert!(at.distance(*prior) < 0.12, "{model:?} revival head snapped");
                    }
                    previous = current;
                    if app.world().get::<Anim>(root).unwrap().death_fall() == 0.0 {
                        break;
                    }
                }
                assert_eq!(app.world().get::<Anim>(root).unwrap().death_fall(), 0.0);
            }
        }
    }
}

#[test]
fn long_beast_tails_settle_without_piercing_the_floor() {
    use bevy::mesh::VertexAttributeValues;

    for model in [
        CreatureModel::Dragon,
        CreatureModel::Griffin,
        CreatureModel::Jabberwock,
    ] {
        for seed in [2.0, 7.0] {
            let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
            let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
            a.seed = seed;
            a.dead = Some(0.0);
            for _ in 0..75 {
                app.update();
            }
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let tail = rig.joint(J::Tail).unwrap();
            let meshes = world.resource::<Assets<Mesh>>();
            let local = |e| world.get::<Transform>(e).unwrap().compute_affine();
            let at = [J::Lift, J::Body, J::Tail]
                .into_iter()
                .fold(local(root), |at, j| at * local(rig.joint(j).unwrap()));
            let mut vertices = Vec::new();
            for child in world.get::<Children>(tail).unwrap().iter() {
                let Some(mesh) = world.get::<Mesh3d>(child).and_then(|m| meshes.get(&m.0)) else {
                    continue;
                };
                let Some(VertexAttributeValues::Float32x3(v)) =
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("tail has no emitted positions");
                };
                vertices.extend(v.iter().map(|&v| local(child).transform_point3(v.into())));
            }
            let end = vertices.iter().map(|v| v.z).fold(0.0, f32::min);
            assert!(end < -0.5, "expected a long emitted tail");
            let min_y = |points: &[Vec3]| {
                points
                    .iter()
                    .map(|v| at.transform_point3(*v).y / rig.scale)
                    .fold(f32::INFINITY, f32::min)
            };
            // Require support near the tip, not merely the tail root behind
            // the flank. Measure actual surfaces including fur and spines.
            let distal: Vec<_> = vertices
                .iter()
                .copied()
                .filter(|v| v.z < end * 0.80)
                .collect();
            let reach = min_y(&distal);
            assert!(
                reach <= 0.11,
                "{model:?} seed {seed} holds the tail tip in the air: {reach:.3}"
            );
            let floor = min_y(&vertices);
            assert!(
                floor >= -0.035,
                "{model:?} seed {seed} tail pierces the floor: {floor:.3}"
            );
        }
    }
}

#[test]
fn wraith_draws_energy_back_without_rocking_its_robe_over_its_knees() {
    for woman in [false, true] {
        let look = Look::with_choice(
            CreatureModel::Wraith,
            42,
            Some(Variant {
                woman,
                build: 1,
                ..default()
            }),
        );
        let (mut app, root) = animate_look(look, 12, |_| Vec3::ZERO);
        let mut sample = |phase: Option<f32>| {
            let action = Move::Drain;
            let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
            a.yaw = 0.0;
            a.target_yaw = None;
            a.action = phase.map(|t| (action, t - 0.016 / action.duration()));
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let at = |joint| world.get::<Transform>(rig.joint(joint).unwrap()).unwrap();
            let knees = [(J::LegL, J::ShinL), (J::LegR, J::ShinR)]
                .map(|(thigh, shin)| at(thigh).transform_point(at(shin).translation));
            (at(J::Lift).translation.z, knees)
        };
        let rest = sample(None);
        assert!(sample(Some(Move::Drain.impact())).0 > rest.0 + 0.075);
        for t in [0.61, 0.72, 0.83] {
            let (lift, knees) = sample(Some(t));
            assert!(
                (lift - rest.0).abs() < 0.012,
                "Wraith hips should stay over the feet through the draw phase"
            );
            for (knee, idle) in knees.into_iter().zip(rest.1) {
                let advance = knee.z - idle.z;
                assert!(
                    advance < 0.012,
                    "Wraith body {woman}, phase {t}: a knee moved {advance:.3} into the shroud"
                );
            }
        }
    }
}

#[test]
fn vampire_and_wraith_drain_with_their_free_hand() {
    for (model, ability) in [
        (CreatureModel::Vampire, "rogue.drain_vitality"),
        (CreatureModel::Wraith, "rogue.energy_drain"),
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let motion = Move::for_ability(ability, None);
        assert_eq!(motion, Move::Drain);
        let sample = |app: &App| {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let transform_of = |joint| {
                let mut e = rig.joint(joint).unwrap();
                let mut path = Affine3A::IDENTITY;
                while e != root {
                    path = world.get::<Transform>(e).unwrap().compute_affine() * path;
                    e = world.get::<ChildOf>(e).unwrap().parent();
                }
                path
            };
            let in_torso = transform_of(J::Torso).inverse();
            [J::HandL, J::HandR]
                .map(|j| in_torso.transform_point3(transform_of(j).translation.into()))
        };
        let rest = sample(&app);
        let mut at = |phase| {
            app.world_mut().get_mut::<Anim>(root).unwrap().action =
                Some((motion, phase - 0.016 / motion.duration()));
            app.update();
            sample(&app)
        };
        let reach = at(motion.impact());
        let draw = at(0.62);
        let end = at(0.995);
        assert!(
            reach[0].z > reach[1].z + 0.12 && reach[0].z > rest[0].z + 0.20,
            "{model:?} reaches with the grip instead of its free hand: {reach:?}"
        );
        assert!(
            draw[0].z < reach[0].z - 0.16,
            "{model:?} never draws the same hand back: {reach:?} → {draw:?}"
        );
        assert!(
            draw[0].x > 0.08,
            "{model:?} pulls the hand across its own chest"
        );
        assert!(
            (end[0].z - rest[0].z).abs() < 0.075,
            "{model:?} doesn't release the gesture"
        );
    }
}

#[test]
fn equipped_drain_keeps_the_occupied_hand_below_the_neck() {
    for model in [CreatureModel::Vampire, CreatureModel::Wraith] {
        let native = Look::of(model, 42);
        let shield = Equipment {
            shield: Some(tor_protocol::livery::Livery::ROYAL),
            ..default()
        };
        for (label, look, occupied, open_mesh) in [
            (
                "second grip",
                native.clone().with_grip_occupancy([true, true]),
                [true, true],
                false,
            ),
            // The prop may arrive while the previous (open-palm) rig remains
            // visible. Attachment availability must still govern the pose.
            (
                "attachment before refit",
                native.clone(),
                [false, true],
                true,
            ),
            (
                "shield",
                native.clone().equipped(shield),
                [false, false],
                false,
            ),
        ] {
            let (mut app, root) = animate_look(look, 12, |_| Vec3::ZERO);
            let rig = app.world().get::<Rig>(root).unwrap();
            assert_eq!(
                rig.open_palms[GripSide::Left.index()],
                open_mesh,
                "{model:?} {label}: unexpected palm shape"
            );
            let mut materials = Assets::<StandardMaterial>::default();
            let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
            attach_test_props(&mut app, root, &mut library, occupied);
            app.update();
            let sample = |app: &App| {
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                let transform_of = |joint| {
                    let mut e = rig.joint(joint).unwrap();
                    let mut path = Affine3A::IDENTITY;
                    while e != root {
                        path = world.get::<Transform>(e).unwrap().compute_affine() * path;
                        e = world.get::<ChildOf>(e).unwrap().parent();
                    }
                    path
                };
                let in_torso = transform_of(J::Torso).inverse();
                [J::HandL, J::Head]
                    .map(|j| in_torso.transform_point3(transform_of(j).translation.into()))
            };
            let idle = sample(&app);
            let mut at = |phase| {
                app.world_mut().get_mut::<Anim>(root).unwrap().action =
                    Some((Move::Drain, phase - 0.016 / Move::Drain.duration()));
                app.update();
                sample(&app)
            };
            let contact = at(Move::Drain.impact());
            assert!(
                contact[0].distance(idle[0]) > 0.04,
                "{model:?} {label}: static gesture"
            );
            for phase in [0.61, 0.72, 0.83] {
                let [hand, head] = at(phase);
                assert!(
                    head.y - hand.y > 0.12,
                    "{model:?} {label}, draw {phase}: occupied hand near neck: {hand:?}, head {head:?}"
                );
            }
            let end = at(0.995);
            assert!(
                (end[0] - idle[0]).length() < 0.075,
                "{model:?} {label}: no release"
            );
        }
    }
}

#[test]
fn drain_action_keeps_attached_weapons_clear_of_the_head() {
    use super::skirt_contact_tests::crossing;
    use crate::ItemModel::{LongSword, Mace};

    let mut failures = Vec::new();
    for model in [
        CreatureModel::Zombie,
        CreatureModel::Vampire,
        CreatureModel::Wraith,
    ] {
        for woman in [false, true] {
            for build in 0..3 {
                for items in [
                    [Some(LongSword), None],
                    [None, Some(LongSword)],
                    [Some(LongSword), Some(Mace)],
                ] {
                    let occupied = items.map(|item| item.is_some());
                    let look = Look::preview_adjusted(model, 42, |v| {
                        v.woman = woman;
                        v.build = build;
                    })
                    .with_grip_occupancy(occupied);
                    let (mut app, root) = animate_look(look, 12, |_| Vec3::ZERO);
                    let mut materials = Assets::<StandardMaterial>::default();
                    let mut library =
                        PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
                    let props = attach_test_items(&mut app, root, &mut library, items);
                    app.world_mut().get_mut::<Anim>(root).unwrap().quiet = true;
                    app.update();
                    for phase in [0.0, Move::Drain.impact(), 0.62, 0.72, 0.83, 0.995] {
                        app.world_mut().get_mut::<Anim>(root).unwrap().action = (phase > 0.0)
                            .then_some((Move::Drain, phase - 0.016 / Move::Drain.duration()));
                        app.update();
                        let world = app.world();
                        let rig = world.get::<Rig>(root).unwrap();
                        let frame = |joint| {
                            let mut e = rig.joint(joint).unwrap();
                            let mut frame = Affine3A::IDENTITY;
                            while e != root {
                                frame = world.get::<Transform>(e).unwrap().compute_affine() * frame;
                                e = world.get::<ChildOf>(e).unwrap().parent();
                            }
                            frame
                        };
                        let torso = frame(J::Torso).inverse();
                        let head = torso.transform_point3(frame(J::Head).translation.into());
                        let face =
                            posed_contact_triangles(world, root, rig.joint(J::Head).unwrap());
                        for (side, &prop) in GripSide::ALL
                            .into_iter()
                            .filter(|s| occupied[s.index()])
                            .zip(&props)
                        {
                            let wrist =
                                torso.transform_point3(frame(side.joint()).translation.into());
                            let faces = posed_contact_triangles(world, root, prop);
                            let crossings = faces
                                .iter()
                                .map(|&a| {
                                    face.iter().filter(|&&b| crossing(a, b).is_some()).count()
                                })
                                .sum::<usize>();
                            let gap = head.y - wrist.y;
                            eprintln!(
                                "{model:?}/{woman}/{build} {occupied:?} {side:?} phase {phase:.3}: wrist/head gap {gap:.3}, {crossings} actual prop crossings"
                            );
                            if phase > 0.0 && (gap < 0.10 || crossings > 0) {
                                failures.push((
                                    model, woman, build, occupied, side, phase, gap, crossings,
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// A corpse should not retain the reaching arms of a standing undead.
#[test]
fn settled_biped_corpses_relax_reaching_arms_toward_the_ground() {
    let mut failures = Vec::new();
    for woman in [false, true] {
        for build in 0..3 {
            for seed in [2.0, 7.0] {
                let look = Look::preview_adjusted(CreatureModel::Zombie, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                let (mut app, root) = animate_look(look, 2, |_| Vec3::ZERO);
                for motion in [
                    DeathMotion::Collapse,
                    DeathMotion::Stagger,
                    DeathMotion::Dramatic,
                ] {
                    {
                        let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                        anim.seed = seed;
                        anim.death_motion = motion;
                        anim.dead = Some(1.0);
                        anim.quiet = true;
                    }
                    app.update();
                    let world = app.world();
                    let rig = world.get::<Rig>(root).unwrap();
                    for side in GripSide::ALL {
                        let hand = rig.joint(side.joint()).unwrap();
                        let mut e = hand;
                        let mut frame = Affine3A::IDENTITY;
                        while e != root {
                            frame = world.get::<Transform>(e).unwrap().compute_affine() * frame;
                            e = world.get::<ChildOf>(e).unwrap().parent();
                        }
                        let wrist = frame.translation.y / rig.scale;
                        // The live client clears held props on death. Check
                        // the actual bare or clothed hand mesh, not an item.
                        let faces = posed_contact_triangles(world, root, hand);
                        let low = faces
                            .iter()
                            .flatten()
                            .map(|p| p.y / rig.scale)
                            .fold(f32::INFINITY, f32::min);
                        let high = faces
                            .iter()
                            .flatten()
                            .map(|p| p.y / rig.scale)
                            .fold(f32::NEG_INFINITY, f32::max);
                        eprintln!(
                            "{woman}/{build}/{seed}/{motion:?}/{side:?}: wrist {wrist:.3}, hand mesh [{low:.3}, {high:.3}]"
                        );
                        if wrist > 0.25 || high > 0.30 || low < -0.10 {
                            failures.push((woman, build, seed, motion, side, wrist, low, high));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "unrelaxed corpse arms: {failures:?}");
}

#[test]
fn jabberwock_holds_its_snarl_until_the_claw_rake() {
    let (mut app, root) = animate_look(Look::of(CreatureModel::Jabberwock, 42), 12, |_| Vec3::ZERO);
    // Isolate the action from the independent idle jaw fidget.
    app.world_mut().get_mut::<Anim>(root).unwrap().quiet = true;
    let jaw = app.world().get::<Rig>(root).unwrap().joint(J::Jaw).unwrap();
    let m = Move::for_ability("basic_melee", None);
    let mut sample = |phase: Option<f32>| {
        app.world_mut().get_mut::<Anim>(root).unwrap().action =
            phase.map(|phase| (m, phase - 0.016 / m.duration()));
        app.update();
        app.world().get::<Transform>(jaw).unwrap().rotation * Vec3::Z
    };
    let idle = sample(None);
    let entry = sample(Some(0.0));
    let warning = sample(Some(m.impact() - 0.04));
    let contact = sample(Some(m.impact()));
    let recovery = sample(Some(0.85));
    assert!(idle.angle_between(entry) < 0.025, "jaw pops on entry");
    assert!(
        warning.y < contact.y - 0.47,
        "snarl closes before the rake: {warning:?} vs {contact:?}"
    );
    assert!(
        idle.angle_between(contact) < 0.025,
        "jaw is open at contact"
    );
    assert!(
        contact.angle_between(recovery) < 0.025,
        "jaw reopens in recovery"
    );
}

#[test]
fn jabberwock_turns_both_claw_palms_down_at_rake_contact() {
    let (mut app, root) = animate_look(Look::of(CreatureModel::Jabberwock, 42), 12, |_| Vec3::ZERO);
    let motion = Move::for_ability("basic_melee", None);
    assert_eq!(motion, Move::Strike);
    let hands = |world: &World| {
        let rig = world.get::<Rig>(root).unwrap();
        let facing = Quat::from_rotation_y(world.get::<Anim>(root).unwrap().yaw).inverse();
        [J::HoofFL, J::HoofFR].map(|joint| {
            let mut e = rig.joint(joint).unwrap();
            let mut at = Affine3A::IDENTITY;
            while e != root {
                at = world.get::<Transform>(e).unwrap().compute_affine() * at;
                e = world.get::<ChildOf>(e).unwrap().parent();
            }
            // The emitted claw's knuckles curl around the palm on +Z.
            // Follow that side through the actual forearm and wrist chain.
            (
                facing * Vec3::from(at.translation),
                at.transform_vector3(Vec3::Z).normalize(),
            )
        })
    };
    let rest = hands(app.world());
    app.world_mut().get_mut::<Anim>(root).unwrap().action =
        Some((motion, motion.impact() - 0.016 / motion.duration()));
    app.update();
    let rake = hands(app.world());
    for (i, (position, palm)) in rake.into_iter().enumerate() {
        assert!(
            palm.y < -0.22,
            "jabberwock offers palm {i} upward instead of raking: {palm:?}"
        );
        assert!(
            position.z > rest[i].0.z + 0.20,
            "jabberwock palm {i} does not stay at contact reach: {position:?}"
        );
    }
    assert!(rake[0].0.x - rake[1].0.x > 0.20, "claws cross over");
}

#[test]
fn death_families_play_distinct_motions_and_keep_their_settled_pose() {
    for model in [
        CreatureModel::Placeholder,
        CreatureModel::Human,
        CreatureModel::Medusa,
        CreatureModel::Dragon,
        CreatureModel::Centaur,
        CreatureModel::Bat,
        CreatureModel::Emu,
        CreatureModel::Flytrap,
        CreatureModel::Rattlesnake,
        CreatureModel::Wisp,
        CreatureModel::Ice,
    ] {
        let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
        let rig = app.world().get::<Rig>(root).unwrap();
        let nodes: Vec<_> = rig
            .joints
            .iter()
            .flatten()
            .copied()
            .chain(rig.segments.iter().copied())
            .collect();
        let pose = |app: &mut App, variant, phase| {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.preview_death(variant);
            anim.dead = Some(phase);
            app.update();
            nodes
                .iter()
                .map(|&node| *app.world().get::<Transform>(node).unwrap())
                .collect::<Vec<_>>()
        };
        let difference = |left: &[Transform], right: &[Transform]| {
            left.iter()
                .zip(right)
                .map(|(a, b)| {
                    a.translation.distance(b.translation)
                        + a.rotation.dot(b.rotation).abs().min(1.0).acos()
                        + a.scale.distance(b.scale)
                })
                .fold(0.0, f32::max)
        };
        use DeathMotion::*;
        let quick = pose(&mut app, Collapse, 0.16);
        let stagger = pose(&mut app, Stagger, 0.16);
        let dramatic = pose(&mut app, Dramatic, 0.43);
        assert!(
            difference(&quick, &stagger) > 0.045,
            "{model:?}: regular variants look the same"
        );
        assert!(
            difference(&dramatic, &stagger) > 0.075,
            "{model:?}: dramatic variant lacks a different pose"
        );
        let settled = pose(&mut app, Collapse, 1.0);
        for variant in [Stagger, Dramatic] {
            let end = pose(&mut app, variant, 1.0);
            assert!(
                difference(&settled, &end) < 0.004,
                "{model:?}: variant changed settled pose"
            );
        }
    }
}

#[test]
fn rider_hand_cues_respect_visible_native_and_disclosed_grips() {
    use crate::ItemModel::{Mace, Spear, Staff, Wand};

    for woman in [false, true] {
        for items in [
            [None, Some(Staff)],
            [None, Some(Spear)],
            [None, None],
            [Some(Spear), None],
            [Some(Spear), Some(Staff)],
            [Some(Mace), Some(Wand)],
        ] {
            let occupied = items.map(|item| item.is_some());
            let look = Look::preview_adjusted(CreatureModel::Centaur, 42, |v| {
                v.woman = woman;
                v.build = 1;
            })
            .with_grip_occupancy(occupied);
            let (mut app, root) = animate_look(look, 3, |_| Vec3::ZERO);
            app.add_systems(PostUpdate, crate::scene::prefer_disclosed_weapon);
            let mut materials = Assets::<StandardMaterial>::default();
            let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
            attach_test_items(&mut app, root, &mut library, items);
            {
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                anim.quiet = true;
                anim.yaw = 0.;
            }
            app.update();
            let sample = |world: &World| {
                let rig = world.get::<Rig>(root).unwrap();
                let rotation = |j| {
                    world
                        .get::<Transform>(rig.joint(j).unwrap())
                        .unwrap()
                        .rotation
                };
                let cosmetic = rig.joint(J::CentaurSpear).unwrap();
                assert_eq!(
                    world.get::<Visibility>(cosmetic) == Some(&Visibility::Hidden),
                    occupied[0]
                );
                assert_eq!(
                    world.get::<Anim>(root).unwrap().held_props,
                    occupied,
                    "authored prop must not become disclosed equipment"
                );
                (
                    GripSide::ALL.map(|side| side.arm_chain().map(rotation)),
                    rotation(J::CentaurSpear),
                    rotation(J::Torso),
                    rotation(J::Head),
                )
            };
            let rest = sample(app.world());
            for motion in [
                Move::Focus,
                Move::Gesture,
                Move::Cast(Accent::Ember),
                Move::Hex,
                Move::Gaze,
                Move::Filch,
            ] {
                for phase in [0.15, motion.impact(), 0.92, 0.995] {
                    app.world_mut().get_mut::<Anim>(root).unwrap().action =
                        Some((motion, phase - 0.016 / motion.duration()));
                    app.update();
                    let world = app.world();
                    let actual = sample(world);
                    for (a, b) in actual.0[0].into_iter().zip(rest.0[0]) {
                        assert!(a.angle_between(b) < 0.06,
                            "{woman} {items:?} {motion:?} {phase}: native or equipped right prop left its carry");
                    }
                    assert!(
                        actual.1.angle_between(rest.1) < 1e-5,
                        "{motion:?}: spell/gesture incorrectly aimed the native spear"
                    );
                    if occupied[1] {
                        // The wrist may counterrotate a left pole to keep its
                        // shaft upright; upper and forearm stay in carriage.
                        for i in [0, 1] {
                            assert!(actual.0[1][i].angle_between(rest.0[1][i]) < 0.06,
                                "{woman} {items:?} {motion:?} {phase}: held left prop left its carry");
                        }
                        if phase == motion.impact() {
                            assert!(
                                actual.2.angle_between(rest.2) > 0.04
                                    || actual.3.angle_between(rest.3) > 0.04,
                                "occupied rider still shows the upper-body cue"
                            );
                        }
                    } else if phase == motion.impact() {
                        assert!(
                            actual.0[1][0].angle_between(rest.0[1][0]) > 0.3,
                            "{woman} {motion:?}: free left arm must perform the cue"
                        );
                    }
                    let rig = world.get::<Rig>(root).unwrap();
                    assert!(
                        !world
                            .get::<Anim>(root)
                            .unwrap()
                            .free_grip(rig, GripSide::Right),
                        "the visually occupied native grip is not free for acting"
                    );
                }
                app.world_mut().get_mut::<Anim>(root).unwrap().action = None;
                app.update();
            }
            // Keep ordinary spear aiming on the same contact beat.
            app.world_mut().get_mut::<Anim>(root).unwrap().action = Some((
                Move::Strike,
                Move::Strike.impact() - 0.016 / Move::Strike.duration(),
            ));
            app.update();
            let contact = sample(app.world());
            assert!(contact.1.angle_between(rest.1) > 0.2);
            assert!(contact.0[0][0].angle_between(rest.0[0][0]) > 0.3);
        }
    }
}

#[test]
fn centaur_spear_points_toward_its_target_at_melee_contact() {
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::with_choice(
                CreatureModel::Centaur,
                42,
                Some(Variant {
                    woman,
                    build,
                    ..default()
                }),
            );
            let (mut app, root) = animate_look(look, 2, |_| Vec3::ZERO);
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let hand = rig.joint(J::HandR).unwrap();
            let spear = rig.joint(J::CentaurSpear).unwrap();
            let tip = points_under(world, world.resource::<Assets<Mesh>>(), spear)
                .into_iter()
                .max_by(|a, b| a.z.total_cmp(&b.z))
                .unwrap();
            assert!(
                tip.z > 1.0,
                "the modeled spearhead must extend past its shaft"
            );

            let mut shaft_direction = |action: Option<(Move, f32)>| {
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                anim.yaw = 0.0;
                anim.quiet = true;
                anim.action = action;
                app.update();
                let world = app.world();
                assert_eq!(
                    world.get::<Transform>(hand).unwrap().rotation,
                    Quat::IDENTITY,
                    "thrust aiming belongs only to the authored spear, not a disclosed item"
                );
                let mut entity = spear;
                let mut grip = Affine3A::IDENTITY;
                while entity != root {
                    grip = world.get::<Transform>(entity).unwrap().compute_affine() * grip;
                    entity = world.get::<ChildOf>(entity).unwrap().parent();
                }
                grip.transform_vector3(tip).normalize()
            };
            let carry = shaft_direction(None);
            assert!(
                carry.y > 0.7 && carry.z > 0.0,
                "resting spear lost its raised carry: {carry:?}"
            );
            for motion in [Move::Strike, Move::Combo(true), Move::Combo(false)] {
                let aim =
                    shaft_direction(Some((motion, motion.impact() - 0.016 / motion.duration())));
                assert!(
                    aim.z > 0.92 && aim.y.abs() < 0.25,
                    "spear misses its forward thrust for {motion:?}, woman={woman}, build={build}: {aim:?}"
                );
            }
            let recovered = shaft_direction(None);
            assert!(
                carry.distance(recovered) < 0.015,
                "spear did not regain its resting carry"
            );
        }
    }
}

#[test]
fn fey_filch_feints_reaches_and_withdraws_without_a_step() {
    for model in [CreatureModel::Nymph, CreatureModel::Leprechaun] {
        let (mut app, root) = animate_look(Look::of(model, 42), 2, |_| Vec3::ZERO);
        let mut sample = |motion: Move, phase: f32| {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.quiet = true;
            // The fixture starts at a seeded arbitrary heading. Measure reach
            // along the actor’s forward axis, here fixed to world +Z.
            anim.yaw = 0.0;
            anim.action = Some((motion, phase - 0.016 / motion.duration()));
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            [J::HandR, J::HandL, J::FootR, J::FootL].map(|joint| {
                let mut entity = rig.joint(joint).unwrap();
                let mut frame = Affine3A::IDENTITY;
                while entity != root {
                    frame = world.get::<Transform>(entity).unwrap().compute_affine() * frame;
                    entity = world.get::<ChildOf>(entity).unwrap().parent();
                }
                frame.transform_point3(Vec3::ZERO) / rig.scale
            })
        };
        let plain = sample(Move::Gesture, Move::Gesture.impact());
        let reach = sample(Move::Filch, Move::Filch.impact());
        let mut previous = reach[0];
        for tick in 17..=30 {
            let hand = sample(Move::Filch, tick as f32 / 40.)[0];
            assert!(
                hand.z <= previous.z + 0.01,
                "{model:?}: hand bounced forward at {tick}"
            );
            assert!(
                hand.distance(previous) < 0.095,
                "{model:?}: abrupt withdrawal at {tick} from {previous:?} to {hand:?}"
            );
            previous = hand;
        }
        let pocket = sample(Move::Filch, 0.70);
        assert!(
            pocket[0].z < 0.4 * reach[0].z,
            "{model:?}: hand still extended at {:?}",
            pocket[0]
        );
        assert!(
            reach[0].z > plain[0].z + 0.10,
            "{model:?}: no quick forward reach"
        );
        assert!(
            reach[1].y > plain[1].y + 0.12,
            "{model:?}: missing offhand feint"
        );
        assert!(
            reach[0].z > pocket[0].z + 0.14,
            "{model:?}: reaching hand did not withdraw"
        );
        for foot in 2..4 {
            assert!(
                reach[foot].distance(plain[foot]) < 0.005,
                "{model:?}: reach displaced a foot"
            );
        }
    }
}

#[test]
fn nymph_filch_open_palm_feint_clears_the_incoming_hip_pose() {
    for build in 0..3 {
        let look = Look::preview_adjusted(CreatureModel::Nymph, 18, |v| {
            v.woman = true;
            v.build = build;
        });
        let (mut app, root) = animate_look(look, 12, |_| Vec3::ZERO);
        let mut previous: Option<(Vec3, Quat)> = None;
        for tick in 0..=40 {
            let phase = tick as f32 / 40.0;
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.quiet = false;
            anim.yaw = 0.0;
            anim.action = Some((Move::Filch, phase - 0.016 / Move::Filch.duration()));
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            assert!(rig.open_palms[GripSide::Left.index()]);
            let [arm, fore, hand] = GripSide::Left.arm_chain().map(|j| {
                *world.get::<Transform>(rig.joint(j).unwrap()).unwrap()
            });
            let wrist = arm.translation
                + arm.rotation * (fore.translation + fore.rotation * hand.translation);
            let orientation = arm.rotation * fore.rotation * hand.rotation;
            let span = fore.translation.length() + hand.translation.length();
            if let Some((position, rotation)) = previous {
                assert!(
                    wrist.distance(position) < span * 0.20,
                    "build={build}/{phase}: wrist moves {:.3} over arm span {span:.3}",
                    wrist.distance(position)
                );
                assert!(
                    orientation.angle_between(rotation) < 0.70,
                    "build={build}/{phase}: wrist rotates {:.3} radians during the greeting",
                    orientation.angle_between(rotation)
                );
            }
            previous = Some((wrist, orientation));
            if (0.30..=0.38).contains(&phase) {
                assert!(
                    wrist.x > arm.translation.x + 0.25 * span,
                    "build={build}/{phase}: palm crosses the shoulder line, {wrist:?}"
                );
                assert!(wrist.y > arm.translation.y + 0.08 * span);
                assert!((orientation * Vec3::NEG_X).z > 0.9);
                assert!((orientation * Vec3::NEG_Y).y > 0.9);
            }
        }
    }
}

#[test]
fn fey_filch_uses_the_free_hand_and_keeps_occupied_grips_in_carry() {
    for model in [CreatureModel::Nymph, CreatureModel::Leprechaun] {
        for (occupied, shield) in [
            ([false, false], false),
            ([true, false], false),
            ([false, true], false),
            ([true, true], false),
            ([false, false], true),
            ([true, false], true),
        ] {
            let mut look = Look::of(model, 42).with_grip_occupancy(occupied);
            if shield {
                look = look.equipped(Equipment {
                    shield: Some(tor_protocol::livery::Livery::ROYAL),
                    ..default()
                });
            }
            let (mut app, root) = animate_look(look, 12, |_| Vec3::ZERO);
            let mut materials = Assets::<StandardMaterial>::default();
            let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
            attach_test_props(&mut app, root, &mut library, occupied);
            let mut sample = |phase: Option<f32>| {
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                anim.quiet = true;
                anim.yaw = 0.0;
                anim.action = phase.map(|t| (Move::Filch, t - 0.016 / Move::Filch.duration()));
                app.update();
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                let anim = world.get::<Anim>(root).unwrap();
                assert_eq!(anim.held_props, occupied);
                let local = |j| *world.get::<Transform>(rig.joint(j).unwrap()).unwrap();
                GripSide::ALL.map(|side| {
                    let [arm, fore, hand] = side.arm_chain().map(local);
                    let pos = arm.translation
                        + arm.rotation * (fore.translation + fore.rotation * hand.translation);
                    ([arm.rotation, fore.rotation, hand.rotation], pos)
                })
            };
            let rest = sample(None);
            let contact = sample(Some(Move::Filch.impact()));
            let tucked = sample(Some(0.70));
            let free = [!occupied[0], !occupied[1] && !shield];
            for side in GripSide::ALL {
                let i = side.index();
                if !free[i] {
                    for phase in [0.20, Move::Filch.impact(), 0.70, 0.92] {
                        let got = sample(Some(phase));
                        for (actual, baseline) in got[i].0.into_iter().zip(rest[i].0) {
                            assert!(
                                actual.angle_between(baseline) < 0.06,
                                "{model:?}/{occupied:?}/shield={shield}/{side:?}/{phase}: a prop is gesturing"
                            );
                        }
                    }
                }
            }
            if let Some(i) = free.into_iter().position(|free| free) {
                assert!(
                    contact[i].1.z - rest[i].1.z > 0.10,
                    "{model:?}/{occupied:?}/shield={shield}: no free-hand reach"
                );
                assert!(
                    contact[i].1.z - tucked[i].1.z > 0.13,
                    "{model:?}/{occupied:?}/shield={shield}: free hand did not withdraw"
                );
            }
            let recovered = sample(Some(0.995));
            for i in 0..2 {
                assert!(recovered[i].1.distance(rest[i].1) < 0.05);
            }
        }
    }
}

#[test]
fn fey_hands_keep_their_filch_pose_at_the_start_of_a_fall() {
    let arms = [J::ArmL, J::ForeL, J::HandL, J::ArmR, J::ForeR, J::HandR];
    let lower = [J::Lift, J::Hips, J::LegL, J::LegR, J::FootL, J::FootR];
    let sample = |app: &App, root, joint| {
        let world = app.world();
        let entity = world.get::<Rig>(root).unwrap().joint(joint).unwrap();
        *world.get::<Transform>(entity).unwrap()
    };

    for (model, occupied) in [CreatureModel::Nymph, CreatureModel::Leprechaun]
        .into_iter()
        .flat_map(|model| [[false, false], [true, false]].map(|occupied| (model, occupied)))
    {
        let look = Look::of(model, 42).with_grip_occupancy(occupied);
        // Test the authored reach and its mirrored replacement with a real prop.
        let phases = if occupied[0] {
            [(0.40, &[J::ArmL][..]), (0.70, &[J::HandL][..])]
        } else {
            [(0.40, &[J::HandL, J::ArmR][..]), (0.70, &[J::HandR][..])]
        };
        for (phase, witnesses) in phases {
            for death in [
                DeathMotion::Collapse,
                DeathMotion::Stagger,
                DeathMotion::Dramatic,
            ] {
                let (mut action, root) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
                let (mut ordinary, other) = animate_look(look.clone(), 12, |_| Vec3::ZERO);
                for (app, id) in [(&mut action, root), (&mut ordinary, other)] {
                    let mut materials = Assets::<StandardMaterial>::default();
                    let mut library =
                        PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
                    attach_test_props(app, id, &mut library, occupied);
                    app.world_mut().get_mut::<Anim>(id).unwrap().quiet = true;
                }
                action.world_mut().get_mut::<Anim>(root).unwrap().action =
                    Some((Move::Filch, phase - 0.016 / Move::Filch.duration()));
                action.update();
                ordinary.update();
                for &joint in witnesses {
                    let travel = sample(&action, root, joint)
                        .rotation
                        .angle_between(sample(&ordinary, other, joint).rotation);
                    assert!(
                        travel > 0.25,
                        "{model:?}/{occupied:?}/{phase}: fixture must pose {joint:?}"
                    );
                }
                let starting = arms.map(|joint| sample(&action, root, joint).rotation);
                for (app, id) in [(&mut action, root), (&mut ordinary, other)] {
                    app.world_mut()
                        .get_mut::<Anim>(id)
                        .unwrap()
                        .preview_death(death);
                }
                for frame in 0..15 {
                    action.update();
                    ordinary.update();
                    assert!(action.world().get::<Anim>(root).unwrap().action.is_none());
                    for joint in lower {
                        assert_eq!(
                            sample(&action, root, joint),
                            sample(&ordinary, other, joint)
                        );
                    }
                    if frame == 0 {
                        for (joint, prior) in arms.into_iter().zip(starting) {
                            let travel = sample(&action, root, joint).rotation.angle_between(prior);
                            assert!(travel < 0.16, "{model:?}/{occupied:?}/{phase}/{death:?}: {joint:?} snapped {travel:.3} radians");
                        }
                    }
                }
                for joint in arms {
                    assert!(
                        sample(&action, root, joint)
                            .rotation
                            .abs_diff_eq(sample(&ordinary, other, joint).rotation, 1e-5),
                        "{model:?}/{occupied:?}/{phase}/{death:?}: {joint:?} never settled back into its fall"
                    );
                }
            }
        }
    }
}

#[test]
fn bat_opens_its_jaw_for_the_bite_and_recovers() {
    let (mut app, root) = animate_look(Look::of(CreatureModel::Bat, 42), 12, |_| Vec3::ZERO);
    let rig = app.world().get::<Rig>(root).unwrap();
    let jaw = rig
        .joint(J::Jaw)
        .expect("bat bite needs a hinged lower jaw");
    let rest = app.world().get::<Transform>(jaw).unwrap().rotation;
    let movement = Move::for_ability("basic_melee", None);
    let mut at = |phase| {
        app.world_mut().get_mut::<Anim>(root).unwrap().action =
            Some((movement, phase - 0.016 / movement.duration()));
        app.update();
        app.world().get::<Transform>(jaw).unwrap().rotation
    };
    let gape = at(movement.impact() - 0.07);
    let after = at(movement.impact() + 0.12);
    let swung = gape * Vec3::Z;
    assert!(
        swung.y < -0.42,
        "lower jaw doesn't expose the fangs: {swung:?}"
    );
    assert!(after.angle_between(rest) < 0.08, "bite doesn't close again");
}

#[test]
fn bat_sweeps_both_wings_back_at_impact_then_brakes_wide() {
    let movement = Move::for_ability("basic_melee", None);
    let hit = movement.impact();
    for seed in [0.0, 0.7, 1.4] {
        let sample = |phase| {
            let (mut app, root) = animate_look(Look::of(CreatureModel::Bat, 42), 8, |_| Vec3::ZERO);
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.seed = seed;
            anim.action = Some((movement, phase - 0.016 / movement.duration()));
            app.update();
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            [(J::WingL, J::WingTipL), (J::WingR, J::WingTipR)].map(|(wing, wrist)| {
                let frame = world.get::<Transform>(rig.joint(wing).unwrap()).unwrap();
                let wrist = world.get::<Transform>(rig.joint(wrist).unwrap()).unwrap();
                frame.rotation * wrist.translation
            })
        };
        let warning = sample(hit * 0.5);
        let contact = sample(hit);
        let brake = sample(hit + (1.0 - hit) * 0.40);
        for side in 0..2 {
            assert!(
                contact[side].z < -0.19 && contact[side].z < warning[side].z - 0.12,
                "seed {seed}, wing {side}: bat should sweep its wrist behind the shoulder at contact: warning={warning:?}, contact={contact:?}"
            );
            assert!(
                brake[side].x.abs() > contact[side].x.abs() + 0.06
                    && brake[side].z > contact[side].z + 0.13,
                "seed {seed}, wing {side}: recovery should reopen the wing: brake={brake:?}, contact={contact:?}"
            );
        }
    }
}

#[test]
fn bat_releases_the_tucked_wings_into_its_fall() {
    let (mut app, root) = animate_look(Look::of(CreatureModel::Bat, 42), 8, |_| Vec3::ZERO);
    let rig = app.world().get::<Rig>(root).unwrap();
    let wings = [J::WingL, J::WingR, J::WingTipL, J::WingTipR].map(|j| rig.joint(j).unwrap());
    let pose = |app: &App| wings.map(|joint| app.world().get::<Transform>(joint).unwrap().rotation);
    let movement = Move::for_ability("basic_melee", None);
    app.world_mut().get_mut::<Anim>(root).unwrap().action =
        Some((movement, movement.impact() - 0.016 / movement.duration()));
    app.update();
    let contact = pose(&app);
    app.world_mut()
        .get_mut::<Anim>(root)
        .unwrap()
        .preview_death(DeathMotion::Collapse);
    app.update();
    for (at_contact, falling) in contact.into_iter().zip(pose(&app)) {
        assert!(
            at_contact.angle_between(falling) < 0.15,
            "the first fall frame snapped away from the active bite"
        );
    }
}

#[test]
fn signature_touches_finish_their_reach_until_a_delayed_lethal_hit() {
    let step = 0.016;
    let wait = 18.0 * step;
    let mut premature = Vec::new();
    for (model, ability) in [
        (CreatureModel::Ice, "rogue.freezing_touch"),
        (CreatureModel::Aquator, "rogue.corrode"),
    ] {
        let cue = Move::for_ability(ability, None);
        let (mut app, root) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        let (mut plain, control) = animate_look(Look::of(model, 42), 12, |_| Vec3::ZERO);
        app.world_mut().get_mut::<Anim>(root).unwrap().action = Some((cue, 0.10));
        for (app, root) in [(&mut app, root), (&mut plain, control)] {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            assert!(anim.die(true, wait));
            // Settle both test actors with the same authored fall.
            anim.death_motion = DeathMotion::Collapse;
            anim.hit(wait);
        }
        let sample = |app: &App, root| {
            let world = app.world();
            let rig = world.get::<Rig>(root).unwrap();
            let joint = if model == CreatureModel::Ice {
                rig.joint(J::ArmR).unwrap()
            } else {
                rig.segments[0]
            };
            *world.get::<Transform>(joint).unwrap()
        };
        for i in 1..=35 {
            app.update();
            plain.update();
            let armed = sample(&app, root);
            let neutral = sample(&plain, control);
            if i == 15 || i == 18 {
                assert!(app.world().get::<Anim>(root).unwrap().dead.unwrap() < 0.0);
                let reach = if model == CreatureModel::Ice {
                    armed.translation.z - neutral.translation.z
                } else {
                    armed.rotation.angle_between(neutral.rotation)
                };
                let min = if model == CreatureModel::Ice {
                    0.18
                } else {
                    0.55
                };
                if reach < min {
                    premature.push((model, i, reach));
                }
            }
            if i == 35 {
                assert_eq!(
                    armed, neutral,
                    "{model:?} rejoins the ordinary fall after release"
                );
            }
        }
    }
    assert!(
        premature.is_empty(),
        "touch folded before impact: {premature:?}"
    );
}

/// Transform actual emitted limb/wing triangles into one actor-local frame.
fn posed_contact_triangles(world: &World, root: Entity, joint: Entity) -> Vec<[Vec3; 3]> {
    use bevy::mesh::VertexAttributeValues;
    let mut frame = Affine3A::IDENTITY;
    let mut at = joint;
    while at != root {
        frame = world.get::<Transform>(at).unwrap().compute_affine() * frame;
        at = world.get::<ChildOf>(at).unwrap().parent();
    }
    let meshes = world.resource::<Assets<Mesh>>();
    let mut out = Vec::new();
    let mut stack = vec![(joint, frame)];
    while let Some((entity, transform)) = stack.pop() {
        if let Some(mesh) = world.get::<Mesh3d>(entity).and_then(|m| meshes.get(&m.0)) {
            let Some(VertexAttributeValues::Float32x3(points)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("contact witness position format");
            };
            let indices: Vec<usize> = mesh
                .indices()
                .map(|indices| indices.iter().collect())
                .unwrap_or_else(|| (0..points.len()).collect());
            out.extend(
                indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|ix| ix.map(|i| transform.transform_point3(Vec3::from_array(points[i])))),
            );
        }
        if let Some(children) = world.get::<Children>(entity) {
            for child in children.iter() {
                let local = world.get::<Transform>(child).unwrap().compute_affine();
                stack.push((child, transform * local));
            }
        }
    }
    assert!(
        !out.is_empty(),
        "contact witness must include emitted geometry"
    );
    out
}

fn contact_segment_crosses(a: Vec3, b: Vec3, triangle: [Vec3; 3]) -> bool {
    let dir = b - a;
    let e1 = triangle[1] - triangle[0];
    let e2 = triangle[2] - triangle[0];
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return false;
    }
    let s = a - triangle[0];
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = dir.dot(q) / det;
    let t = e2.dot(q) / det;
    let e = 1e-5;
    u >= -e && v >= -e && u + v <= 1. + e && t >= e && t <= 1. - e
}

fn posed_surfaces_cross(a: &[[Vec3; 3]], b: &[[Vec3; 3]]) -> bool {
    let bounds = |t: [Vec3; 3]| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
    let b: Vec<_> = b.iter().map(|&t| (t, bounds(t))).collect();
    a.iter().any(|&a| {
        let (lo, hi) = bounds(a);
        b.iter().any(|&(b, (min, max))| {
            lo.cmple(max).all()
                && min.cmple(hi).all()
                && (0..3).any(|i| {
                    contact_segment_crosses(a[i], a[(i + 1) % 3], b)
                        || contact_segment_crosses(b[i], b[(i + 1) % 3], a)
                })
        })
    })
}

#[test]
fn dungeon_fairy_flight_and_landing_keep_hindwings_clear_of_arms() {
    for (woman, build, armor) in [
        (true, 0, false),
        (true, 1, false),
        (true, 2, false),
        (true, 2, true),
        (false, 1, false),
        (false, 2, true),
    ] {
        let mut look = Look::preview_adjusted(CreatureModel::Fairy, 42, |v| {
            v.woman = woman;
            v.build = build;
        });
        if armor {
            let mut gear = Equipment::default();
            gear.select("plate-mail").unwrap();
            look = look.equipped(gear);
        }
        let (mut app, root) = animate_look(look, 12, |_| Vec3::ZERO);
        {
            let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
            anim.set_flight(true, false);
            anim.advance_flight(1., 0., false);
        }
        let crosses = |world: &World| {
            let rig = world.get::<Rig>(root).unwrap();
            [(J::ArmL, J::WingTipL), (J::ArmR, J::WingTipR)]
                .into_iter()
                .any(|(arm, wing)| {
                    let arms = posed_contact_triangles(world, root, rig.joint(arm).unwrap());
                    let wings = posed_contact_triangles(world, root, rig.joint(wing).unwrap());
                    posed_surfaces_cross(&arms, &wings)
                })
        };
        let mut flight_crossings = 0;
        for _ in 0..48 {
            app.update();
            flight_crossings += usize::from(crosses(app.world()));
        }
        app.world_mut()
            .get_mut::<Anim>(root)
            .unwrap()
            .set_flight(false, false);
        let mut landing_crossings = 0;
        for frame in 0..26 {
            app.update();
            if crosses(app.world()) {
                landing_crossings += 1;
                let anim = app.world().get::<Anim>(root).unwrap();
                eprintln!(
                    "Fairy landing contact: woman={woman} build={build} armor={armor} frame={frame} flight={} time={}",
                    anim.flight, anim.time
                );
            }
        }
        assert_eq!(
            flight_crossings, 0,
            "woman {woman} build {build} armor {armor}: intersecting flight samples"
        );
        assert_eq!(
            landing_crossings, 0,
            "woman {woman} build {build} armor {armor}: intersecting landing samples"
        );
    }
}

#[test]
fn dungeon_platform_poles_clear_the_real_rear_body_and_keep_grip_roles() {
    // Actual disclosed weapon roots, not cosmetic or preview signature props.
    // The central straight shaft portions come from the ground prop recipes.
    let mut failed = Vec::new();
    for model in [CreatureModel::Drider, CreatureModel::Centaur] {
        for (woman, build) in [(true, 0), (true, 1), (true, 2), (false, 1)] {
            for kind in [crate::ItemModel::Spear, crate::ItemModel::Staff] {
                for side in GripSide::ALL {
                    let look = Look::preview_adjusted(model, 42, |v| {
                        v.woman = woman;
                        v.build = build;
                    });
                    let (mut app, root) = animate_look(look, 8, |_| Vec3::ZERO);
                    let mut materials = Assets::<StandardMaterial>::default();
                    let mut library =
                        PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
                    let prop =
                        app.world_mut()
                            .resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
                                let grip =
                                    world.get::<Rig>(root).unwrap().joint(side.joint()).unwrap();
                                let mut queue = bevy::ecs::world::CommandQueue::default();
                                let mut commands = Commands::new(&mut queue, world);
                                let prop = crate::scene::spawn_held_item(
                                    &mut commands,
                                    &mut library,
                                    &mut meshes,
                                    grip,
                                    side,
                                    kind,
                                    tor_client_3d_model::ItemSurface::Neutral,
                                );
                                queue.apply(world);
                                prop
                            });
                    let travel = Move::for_ability("basic_melee", None);
                    let sample = |app: &App| {
                        let world = app.world();
                        let rig = world.get::<Rig>(root).unwrap();
                        let body = rig.joint(J::Body).unwrap();
                        let mut rear = Vec::new();
                        for child in world.get::<Children>(body).unwrap().iter() {
                            if world.get::<Mesh3d>(child).is_some() {
                                rear.extend(posed_contact_triangles(world, root, child));
                            }
                        }
                        assert!(!rear.is_empty(), "rear platform needs actual mesh");
                        let mut frame = Affine3A::IDENTITY;
                        let mut at = prop;
                        while at != root {
                            frame = world.get::<Transform>(at).unwrap().compute_affine() * frame;
                            at = world.get::<ChildOf>(at).unwrap().parent();
                        }
                        let [a, b] =
                            [-0.65, 0.43].map(|x| frame.transform_point3(Vec3::new(x, 0.035, 0.)));
                        let crosses = rear.iter().any(|&t| contact_segment_crosses(a, b, t));
                        (crosses, (b - a).normalize(), a.y.min(b.y), a, b)
                    };
                    let mut crossings = 0;
                    for i in 0..28 {
                        {
                            let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
                            if i == 8 {
                                a.action = Some((travel, 0.1));
                            }
                            a.quiet = false;
                        }
                        app.update();
                        let (crosses, axis, floor, butt, tip) = sample(&app);
                        if crosses {
                            if crossings == 0 {
                                let anim = app.world().get::<Anim>(root).unwrap();
                                eprintln!(
                                    "{model:?}/{woman}/{build}/{kind:?}/{side:?} first contact frame {i}: axis={axis:?} butt={butt:?} tip={tip:?} floor={floor:.3} action={:?} signature={:?}",
                                    anim.action, anim.signature_grips
                                );
                            }
                            crossings += 1;
                        }
                    }
                    if crossings != 0 || sample(&app).2 <= 0.15 {
                        failed.push((model, woman, build, kind, side, crossings, sample(&app).2));
                    }
                    let anim = app.world().get::<Anim>(root).unwrap();
                    assert!(
                        anim.held_props[side.index()],
                        "must observe actual held prop"
                    );
                    if model == CreatureModel::Drider || side == GripSide::Left {
                        assert!(
                            anim.signature_grips[side.index()],
                            "pole carry must own the real socket"
                        );
                    }
                }
            }
        }
    }
    assert!(failed.is_empty(), "shaft clearance failures: {failed:?}");
}

#[test]
fn dungeon_drider_pole_carriage_follows_the_disclosed_striking_hand() {
    use crate::ItemModel::{LongSword, Spear, Staff};
    for items in [[Spear, LongSword], [LongSword, Staff], [Spear, Staff]] {
        for striker in GripSide::ALL {
            let (mut app, root) = animate_look(
                Look::preview_adjusted(CreatureModel::Drider, 42, |v| {
                    v.woman = true;
                    v.build = 2;
                }),
                8,
                |_| Vec3::ZERO,
            );
            let mut materials = Assets::<StandardMaterial>::default();
            let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
            let props = app
                .world_mut()
                .resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
                    let hands = GripSide::ALL
                        .map(|side| world.get::<Rig>(root).unwrap().joint(side.joint()).unwrap());
                    let mut queue = bevy::ecs::world::CommandQueue::default();
                    let mut commands = Commands::new(&mut queue, world);
                    let props = GripSide::ALL.map(|side| {
                        crate::scene::spawn_held_item(
                            &mut commands,
                            &mut library,
                            &mut meshes,
                            hands[side.index()],
                            side,
                            items[side.index()],
                            tor_client_3d_model::ItemSurface::Neutral,
                        )
                    });
                    queue.apply(world);
                    props
                });
            let action = Move::Combo(striker == GripSide::Left);
            let poles = items.map(|item| matches!(item, Spear | Staff));
            {
                let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                anim.quiet = true;
                anim.yaw = 0.;
                anim.action = Some((action, 0.));
            }
            let mut witnessed = false;
            for _ in 0..48 {
                app.update();
                let world = app.world();
                let anim = world.get::<Anim>(root).unwrap();
                assert_eq!(anim.held_props, [true, true]);
                assert_eq!(anim.signature_grips, poles);
                let Some((_, phase)) = anim.action else { break };
                let rig = world.get::<Rig>(root).unwrap();
                let body = rig.joint(J::Body).unwrap();
                let rear: Vec<_> = world
                    .get::<Children>(body)
                    .unwrap()
                    .iter()
                    .filter(|&child| world.get::<Mesh3d>(child).is_some())
                    .flat_map(|child| posed_contact_triangles(world, root, child))
                    .collect();
                assert!(!rear.is_empty());
                for side in GripSide::ALL {
                    if !poles[side.index()] {
                        continue;
                    }
                    let mut frame = Affine3A::IDENTITY;
                    let mut at = props[side.index()];
                    while at != root {
                        frame = world.get::<Transform>(at).unwrap().compute_affine() * frame;
                        at = world.get::<ChildOf>(at).unwrap().parent();
                    }
                    let [butt, tip] =
                        [-0.65, 0.43].map(|x| frame.transform_point3(Vec3::new(x, 0.035, 0.)));
                    assert!(
                        !rear
                            .iter()
                            .any(|&tri| contact_segment_crosses(butt, tip, tri)),
                        "{items:?} {striker:?} {side:?}: phase {phase} crosses rear body"
                    );
                    if (phase - action.impact()).abs() < 0.035 {
                        let axis = (tip - butt).normalize();
                        if side == striker {
                            assert!(
                                axis.z > 0.65,
                                "{items:?} {striker:?}: active pole not leading {axis:?}"
                            );
                        } else {
                            assert!(
                                axis.y > 0.85,
                                "{items:?} {striker:?}: passive pole not upright {axis:?}"
                            );
                        }
                        witnessed = true;
                    }
                }
            }
            assert!(witnessed, "must sample impact for {items:?}/{striker:?}");
        }
    }
}

#[test]
fn medusa_shoulder_discs_seat_on_emitted_upper_arm_support() {
    // The attachment has a separate child root. Compare the actual emitted
    // scaled arm and its metal detail in the same joint frame.
    for woman in [false, true] {
        for build in 0..3 {
            let native = Look::preview_adjusted(CreatureModel::Medusa, 42, |v| {
                v.woman = woman;
                v.build = build;
            });
            for shirt in [false, true] {
                let mut look = native.clone();
                if shirt {
                    look.equipment.select("t-shirt").unwrap();
                }
                let (app, root) = animate_look(look.clone(), 0, |_| Vec3::ZERO);
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                let b = anatomy::HumanoidBody::resolve(&look).build;
                for (arm_joint, fore_joint, side) in
                    [(J::ArmL, J::ForeL, 1.), (J::ArmR, J::ForeR, -1.)]
                {
                    let arm = rig.joint(arm_joint).unwrap();
                    let fore = rig.joint(fore_joint).unwrap();
                    let children = world.get::<Children>(arm).unwrap();
                    let mut surface = Vec::new();
                    let mut attachments = Vec::new();
                    for child in children.iter() {
                        if world.get::<Mesh3d>(child).is_some() {
                            surface.extend(posed_contact_triangles(world, arm, child));
                        } else if child != fore
                            && world.get::<Children>(child).is_some_and(|desc| {
                                desc.iter().any(|c| world.get::<Mesh3d>(c).is_some())
                            })
                        {
                            attachments.push(child);
                        }
                    }
                    assert!(!surface.is_empty(), "actual upper arm support");
                    // Native Medusa has exactly one separate shoulder disc.
                    assert_eq!(attachments.len(), 1, "{woman}/{build}/shirt={shirt}/{side}");
                    let disc = posed_contact_triangles(world, arm, attachments[0]);
                    let points: Vec<_> = disc.into_iter().flatten().collect();
                    let normal = Vec3::new(side * 0.6, 0.8, 0.).normalize();
                    let upper = surface
                        .iter()
                        .flatten()
                        .map(|v| v.dot(normal))
                        .max_by(f32::total_cmp)
                        .unwrap();
                    let lo = points
                        .iter()
                        .map(|v| v.dot(normal))
                        .min_by(f32::total_cmp)
                        .unwrap();
                    let hi = points
                        .iter()
                        .map(|v| v.dot(normal))
                        .max_by(f32::total_cmp)
                        .unwrap();
                    assert!(
                        lo < upper && hi > upper + 0.008 * b,
                        "{woman}/{build}/{shirt}/{side}: disc needs support contact and visible crown"
                    );

                    // The side-facing and inner-facing portions of the disc
                    // must tilt away from a flat cap sitting on the joint.
                    let min = points
                        .iter()
                        .min_by(|a, b| (side * a.x).total_cmp(&(side * b.x)))
                        .unwrap();
                    let max = points
                        .iter()
                        .max_by(|a, b| (side * a.x).total_cmp(&(side * b.x)))
                        .unwrap();
                    assert!(
                        min.y - max.y > 0.018 * b,
                        "{woman}/{build}/{shirt}/{side}: disc doesn't follow the deltoid"
                    );
                }
            }
        }
    }
}

#[test]
fn ranger_mesh_budget_receipt() {
    for model in [CreatureModel::Goblin, CreatureModel::DarkElf] {
        for woman in [true, false] {
            for build in 0..3 {
                for garment in ["native", "t-shirt", "plate-mail", "hooded-cloak"] {
                    let mut look = Look::preview_adjusted(model, 42, |v| {
                        v.woman = woman;
                        v.build = build;
                    });
                    if garment != "native" {
                        let mut gear = Equipment::default();
                        gear.select(garment).unwrap();
                        look = look.equipped(gear);
                    }
                    let (mut world, rig, _, meshes) = spawn_one(&look);
                    let all_ids: Vec<_> = world
                        .query_filtered::<Entity, With<Mesh3d>>()
                        .iter(&world)
                        .collect();
                    let sum = |ids: &[Entity]| {
                        let mut result = [0usize; 3];
                        for id in ids {
                            if let Some(mesh) = world.get::<Mesh3d>(*id) {
                                let mesh = meshes.get(&mesh.0).unwrap();
                                result[0] += mesh.count_vertices();
                                result[1] +=
                                    mesh.indices().map_or(mesh.count_vertices(), |i| i.len());
                                result[2] += 1;
                            }
                        }
                        result
                    };
                    let fore = [J::ForeL, J::ForeR]
                        .into_iter()
                        .zip([J::HandL, J::HandR])
                        .flat_map(|(joint, hand)| {
                            let hand = rig.joint(hand).unwrap();
                            let mut ids = vec![rig.joint(joint).unwrap()];
                            let mut next = 0;
                            while next < ids.len() {
                                if let Some(children) = world.get::<Children>(ids[next]) {
                                    ids.extend(children.iter().filter(|child| *child != hand));
                                }
                                next += 1;
                            }
                            ids
                        })
                        .collect::<Vec<_>>();
                    let arms = sum(&fore);
                    let all = sum(&all_ids);
                    println!("ranger_budget {model:?} {woman} {build} {garment} fore={arms:?} full={all:?}");
                    // A fitted binding shares the two forearm material groups
                    // rather than adding standalone meshes on each arm.
                    let max_parts = if matches!(garment, "native" | "hooded-cloak") { 4 } else { 2 };
                    assert!(arms[2] > 0 && arms[2] <= max_parts && all[2] > arms[2],
                        "{model:?}/{woman}/{build}/{garment}: forearm part budget {arms:?}");
                    assert!(arms[1] < 52_000,
                        "{model:?}/{woman}/{build}/{garment}: forearm index budget {arms:?}");
                }
            }
        }
    }
}

#[test]
fn magic_eye_surface_clears_the_floor_during_motion_and_death() {
    let mut failures = Vec::new();
    for build in 0..3 {
        for seed in [2., 7.] {
            let look = Look::preview_adjusted(CreatureModel::MagicEye, 42, |v| v.build = build);
            let (mut app, root) = animate_look(look, 2, |_| Vec3::ZERO);
            app.world_mut().get_mut::<Anim>(root).unwrap().seed = seed;
            let lowest = |world: &World| {
                let rig = world.get::<Rig>(root).unwrap();
                let points = points_under(world, world.resource::<Assets<Mesh>>(), root);
                assert!(!points.is_empty());
                points
                    .into_iter()
                    .map(|p| p.y / rig.scale)
                    .fold(f32::INFINITY, f32::min)
            };
            let mut travel_min = f32::INFINITY;
            for step in 0..48 {
                app.world_mut()
                    .get_mut::<Transform>(root)
                    .unwrap()
                    .translation
                    .z = step as f32 * 0.025;
                app.update();
                travel_min = travel_min.min(lowest(app.world()));
            }
            let mut idle_min = f32::INFINITY;
            for _ in 0..48 {
                app.update();
                idle_min = idle_min.min(lowest(app.world()));
            }
            let mut attack_min = f32::INFINITY;
            for motion in [Move::Strike, Move::Gaze] {
                app.world_mut().get_mut::<Anim>(root).unwrap().action = Some((motion, 0.0));
                for _ in 0..80 {
                    app.update();
                    attack_min = attack_min.min(lowest(app.world()));
                }
            }
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .set_flight(true, false);
            let mut flight_min = f32::INFINITY;
            for _ in 0..48 {
                app.update();
                flight_min = flight_min.min(lowest(app.world()));
            }
            assert!(lowest(app.world()) > 0.05, "airborne eye retains clearance");
            app.world_mut()
                .get_mut::<Anim>(root)
                .unwrap()
                .set_flight(false, false);
            for _ in 0..30 {
                app.update();
                flight_min = flight_min.min(lowest(app.world()));
            }
            let core_at = |world: &World| {
                let rig = world.get::<Rig>(root).unwrap();
                world
                    .get::<Transform>(rig.joint(J::Core).unwrap())
                    .unwrap()
                    .translation
            };
            let mut death_min = f32::INFINITY;
            let mut max_step = 0.0f32;
            for motion in [
                DeathMotion::Collapse,
                DeathMotion::Stagger,
                DeathMotion::Dramatic,
            ] {
                let mut previous = core_at(app.world());
                app.world_mut()
                    .get_mut::<Anim>(root)
                    .unwrap()
                    .preview_death(motion);
                for _ in 0..240 {
                    app.update();
                    let at = core_at(app.world());
                    max_step = max_step.max(at.distance(previous));
                    previous = at;
                    death_min = death_min.min(lowest(app.world()));
                    if app.world().get::<Anim>(root).unwrap().death_fall() == 1.0 {
                        break;
                    }
                }
                assert_eq!(app.world().get::<Anim>(root).unwrap().death_fall(), 1.0);
                let settled = lowest(app.world());
                assert!(settled <= 0.055, "corpse must contact the floor: {settled}");
                // The mass itself must settle, not stay propped up on one
                // rigid extended stalk like a standing creature.
                let world = app.world();
                let rig = world.get::<Rig>(root).unwrap();
                let meshes = world.resource::<Assets<Mesh>>();
                let core = rig.joint(J::Core).unwrap();
                let lift = rig.joint(J::Lift).unwrap();
                let core_frame = world.get::<Transform>(lift).unwrap().compute_affine()
                    * world.get::<Transform>(core).unwrap().compute_affine();
                let mut core_floor = f32::INFINITY;
                for child in world.get::<Children>(core).unwrap().iter() {
                    if world.get::<Mesh3d>(child).is_none() {
                        continue;
                    }
                    let at = core_frame * world.get::<Transform>(child).unwrap().compute_affine();
                    for vertex in points_under(world, meshes, child) {
                        core_floor = core_floor.min(at.transform_point3(vertex).y / rig.scale);
                    }
                }
                assert!(core_floor.is_finite());
                assert!(core_floor <= 0.085, "corpse remains perched: {core_floor}");

                app.world_mut().get_mut::<Anim>(root).unwrap().dead = None;
                for _ in 0..160 {
                    app.update();
                    let at = core_at(app.world());
                    max_step = max_step.max(at.distance(previous));
                    previous = at;
                    death_min = death_min.min(lowest(app.world()));
                    if app.world().get::<Anim>(root).unwrap().death_fall() == 0.0 {
                        break;
                    }
                }
            }
            println!("Eye build={build} seed={seed}: travel={travel_min:.3} idle={idle_min:.3} attack={attack_min:.3} flight={flight_min:.3} death={death_min:.3} step={max_step:.3}");
            if travel_min
                .min(idle_min)
                .min(attack_min)
                .min(flight_min)
                .min(death_min)
                < -0.035
                || max_step > 0.12
            {
                failures.push(format!("Eye build={build} seed={seed}: travel={travel_min:.3} idle={idle_min:.3} attack={attack_min:.3} flight={flight_min:.3} death={death_min:.3} step={max_step:.3}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Sample rendered rigid surfaces in the actor's local floor frame.
fn swarm_surface_floors(world: &World, root: Entity) -> [f32; 4] {
    use bevy::mesh::VertexAttributeValues;
    let rig = world.get::<Rig>(root).unwrap();
    let meshes = world.resource::<Assets<Mesh>>();
    let body = rig.joint(J::Body).unwrap();
    let head = rig.joint(J::Head).unwrap();
    let tail = rig.joint(J::Tail);
    let mut floors = [f32::INFINITY; 4];
    let mut stack = vec![(root, Affine3A::IDENTITY, root)];
    while let Some((node, at, parent)) = stack.pop() {
        if let Some(mesh) = world.get::<Mesh3d>(node).and_then(|m| meshes.get(&m.0)) {
            let Some(VertexAttributeValues::Float32x3(vertices)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("corpse mesh positions");
            };
            let normal = Vec3::new(
                at.matrix3.x_axis.y,
                at.matrix3.y_axis.y,
                at.matrix3.z_axis.y,
            );
            let lowest = vertices
                .iter()
                .map(|&v| (at.translation.y + Vec3::from(v).dot(normal)) / rig.scale)
                .fold(f32::INFINITY, f32::min);
            floors[0] = floors[0].min(lowest);
            if parent == body {
                floors[1] = floors[1].min(lowest);
            } else if parent == head {
                floors[2] = floors[2].min(lowest);
            } else if Some(parent) == tail {
                floors[3] = floors[3].min(lowest);
            }
        }
        if let Some(children) = world.get::<Children>(node) {
            for child in children.iter() {
                let local = world.get::<Transform>(child).unwrap().compute_affine();
                stack.push((child, at * local, node));
            }
        }
    }
    floors
}

#[test]
fn rigid_arthropods_acquire_ground_support_through_their_fall() {
    let mut failures = Vec::new();
    for model in [
        CreatureModel::Spider,
        CreatureModel::Beetle,
        CreatureModel::Fly,
        CreatureModel::Firefly,
    ] {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::preview_adjusted(model, 42, |v| {
                    v.woman = woman;
                    v.build = build;
                });
                let (mut app, root) = animate_look(look, 2, |_| Vec3::ZERO);
                // Support samples follow the emitted rigid hierarchy, with no
                // unsampled intermediate parent silently treated as identity.
                {
                    let rig = app.world().get::<Rig>(root).unwrap();
                    let mut emitted = [false; JOINTS];
                    emitted[J::Lift as usize] = true;
                    for part in &rig.ground_support {
                        assert!(part.parent.is_some_and(|j| emitted[j]));
                        assert!(!part.points.is_empty());
                        emitted[part.joint as usize] = true;
                    }
                    assert!(emitted[J::Body as usize] && emitted[J::Head as usize]);
                }
                for seed in [2.0, 7.0] {
                    for motion in [
                        DeathMotion::Collapse,
                        DeathMotion::Stagger,
                        DeathMotion::Dramatic,
                    ] {
                        let body_frame = |world: &World| {
                            let rig = world.get::<Rig>(root).unwrap();
                            let lift = world.get::<Transform>(rig.joint(J::Lift).unwrap()).unwrap();
                            let body = world.get::<Transform>(rig.joint(J::Body).unwrap()).unwrap();
                            (
                                lift.translation / rig.scale + lift.rotation * body.translation,
                                lift.rotation * body.rotation,
                            )
                        };
                        {
                            let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
                            a.seed = seed;
                            a.quiet = true;
                            a.preview_death(motion);
                        }
                        let mut previous = body_frame(app.world());
                        let mut max_step = 0.0_f32;
                        let mut max_turn = 0.0_f32;
                        let mut minimum = f32::INFINITY;
                        let mut peak = f32::NEG_INFINITY;
                        for _ in 0..240 {
                            app.update();
                            let world = app.world();
                            let progress = world.get::<Anim>(root).unwrap().death_fall();
                            let frame = body_frame(world);
                            max_step = max_step.max(frame.0.distance(previous.0));
                            max_turn = max_turn.max(frame.1.angle_between(previous.1));
                            previous = frame;
                            let floor = swarm_surface_floors(world, root)[0];
                            if progress >= 0.12 {
                                minimum = minimum.min(floor);
                                peak = peak.max(floor);
                            }
                            if progress == 1.0 {
                                break;
                            }
                        }
                        let [floor, body, head, tail] = swarm_surface_floors(app.world(), root);
                        let core = body.min(tail);
                        assert!(app.world().get::<Anim>(root).unwrap().death_fall() == 1.0);
                        // Ground contact, not empty box corners or an antenna
                        // holding the core high above the floor.
                        if !(-0.025..=0.035).contains(&floor) || core > 0.15 || minimum < -0.035 {
                            failures.push(format!("{model:?}/{woman}/{build}/{seed}/{motion:?}: floor {floor:.3} core {core:.3} minimum {minimum:.3}"));
                        }
                        app.world_mut().get_mut::<Anim>(root).unwrap().dead = None;
                        for _ in 0..180 {
                            app.update();
                            let world = app.world();
                            let frame = body_frame(world);
                            max_step = max_step.max(frame.0.distance(previous.0));
                            max_turn = max_turn.max(frame.1.angle_between(previous.1));
                            previous = frame;
                            if world.get::<Anim>(root).unwrap().death_fall() == 0.0 {
                                break;
                            }
                        }
                        eprintln!(
                            "{model:?}/{woman}/{build}/{seed}/{motion:?}: floor {floor:.3} body {body:.3} head {head:.3} tail {tail:.3} minimum {minimum:.3} peak {peak:.3} step {max_step:.3} turn {max_turn:.3}"
                        );
                        // Retain bounded motion through the contact correction
                        // and its reverse on revival (16 ms native updates).
                        if max_step > 0.13 || max_turn > 0.40 {
                            failures.push(format!("{model:?}/{woman}/{build}/{seed}/{motion:?}: discontinuity step {max_step:.3}, turn {max_turn:.3}"));
                        }
                        assert_eq!(app.world().get::<Anim>(root).unwrap().death_fall(), 0.0);
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

/// The lower arthropod platform and the humanoid torso are both part of the
/// articulated corpse. Sample rigid and skinned geometry in the same frame.
fn drider_surface_floors(world: &World, root: Entity) -> [f32; 3] {
    let rig = world.get::<Rig>(root).unwrap();
    let meshes = world.resource::<Assets<Mesh>>();
    let body = rig.joint(J::Body).unwrap();
    let head = rig.joint(J::Head).unwrap();
    let mut floors = [f32::INFINITY; 3];
    let mut stack = vec![(root, Affine3A::IDENTITY, root)];
    while let Some((node, at, parent)) = stack.pop() {
        if let Some(mesh) = world.get::<Mesh3d>(node).and_then(|m| meshes.get(&m.0)) {
            let low = posed_mesh_heights(world, root, node, at, mesh)
                .into_iter()
                .map(|y| y / rig.scale)
                .fold(f32::INFINITY, f32::min);
            floors[0] = floors[0].min(low);
            if parent == body {
                floors[1] = floors[1].min(low);
            } else if parent == head {
                floors[2] = floors[2].min(low);
            }
        }
        if let Some(children) = world.get::<Children>(node) {
            for child in children.iter() {
                let local = world.get::<Transform>(child).unwrap().compute_affine();
                stack.push((child, at * local, node));
            }
        }
    }
    floors
}

#[test]
fn drider_corpse_keeps_rear_platform_above_ground() {
    let mut failures = Vec::new();
    for woman in [false, true] {
        for build in 0..3 {
            let look = Look::preview_adjusted(CreatureModel::Drider, 42, |v| {
                v.woman = woman;
                v.build = build;
            });
            let (mut app, root) = animate_look(look, 2, |_| Vec3::ZERO);
            {
                let rig = app.world().get::<Rig>(root).unwrap();
                let mut emitted = [false; JOINTS];
                emitted[J::Lift as usize] = true;
                for part in &rig.ground_support {
                    assert!(
                        part.parent.is_some_and(|j| emitted[j]),
                        "unresolved parent for {:?}",
                        part.joint
                    );
                    emitted[part.joint as usize] = true;
                }
                assert!(
                    emitted[J::Hips as usize]
                        && emitted[J::Body as usize]
                        && emitted[J::Head as usize]
                );
            }
            let rig_frame = |world: &World, j: J| {
                let rig = world.get::<Rig>(root).unwrap();
                let mut node = rig.joint(j).unwrap();
                let mut frame = Affine3A::IDENTITY;
                while node != root {
                    frame = world.get::<Transform>(node).unwrap().compute_affine() * frame;
                    node = world.get::<ChildOf>(node).unwrap().parent();
                }
                Vec3::from(frame.translation) / rig.scale
            };
            let frame = |world: &World| [rig_frame(world, J::Body), rig_frame(world, J::Head)];
            let limb_rotations = |world: &World| {
                let rig = world.get::<Rig>(root).unwrap();
                dungeon::LEGS
                    .iter()
                    .flat_map(|&(hip, knee)| [hip, knee])
                    .chain(GripSide::ALL.into_iter().flat_map(|side| side.arm_chain()))
                    .filter_map(|j| rig.joint(j))
                    .map(|joint| world.get::<Transform>(joint).unwrap().rotation)
                    .collect::<Vec<_>>()
            };
            for seed in [2.0, 7.0] {
                for motion in [
                    DeathMotion::Collapse,
                    DeathMotion::Stagger,
                    DeathMotion::Dramatic,
                ] {
                    {
                        let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
                        a.seed = seed;
                        a.quiet = true;
                    }
                    app.update();
                    let mut previous = frame(app.world());
                    let mut previous_limbs = limb_rotations(app.world());
                    app.world_mut()
                        .get_mut::<Anim>(root)
                        .unwrap()
                        .preview_death(motion);
                    let mut min = f32::INFINITY;
                    let mut max_step = [0.0_f32; 2];
                    let mut max_turn = 0.0_f32;
                    for i in 0..240 {
                        app.update();
                        let world = app.world();
                        let progress = world.get::<Anim>(root).unwrap().death_fall();
                        let at = frame(world);
                        for j in 0..2 {
                            max_step[j] = max_step[j].max(at[j].distance(previous[j]));
                        }
                        previous = at;
                        let limbs = limb_rotations(world);
                        for (&now, &before) in limbs.iter().zip(&previous_limbs) {
                            max_turn = max_turn.max(now.angle_between(before));
                        }
                        previous_limbs = limbs;
                        if progress >= 0.12 && (i % 8 == 0 || progress == 1.0) {
                            min = min.min(drider_surface_floors(world, root)[0]);
                        }
                        if progress == 1.0 {
                            break;
                        }
                    }
                    assert_eq!(app.world().get::<Anim>(root).unwrap().death_fall(), 1.0);
                    let floors = drider_surface_floors(app.world(), root);
                    if !(-0.08..=0.05).contains(&floors[0])
                        || floors[1] > 0.15
                        || floors[2] > 0.30
                        || min < -0.08
                    {
                        failures.push((woman, build, seed, motion, floors, min));
                    }
                    // The pose must also reverse without stretching the
                    // articulated waist or jumping from one support to another.
                    app.world_mut().get_mut::<Anim>(root).unwrap().dead = None;
                    for _ in 0..180 {
                        app.update();
                        let world = app.world();
                        let at = frame(world);
                        for j in 0..2 {
                            max_step[j] = max_step[j].max(at[j].distance(previous[j]));
                        }
                        previous = at;
                        let limbs = limb_rotations(world);
                        for (&now, &before) in limbs.iter().zip(&previous_limbs) {
                            max_turn = max_turn.max(now.angle_between(before));
                        }
                        previous_limbs = limbs;
                        if world.get::<Anim>(root).unwrap().death_fall() == 0.0 {
                            break;
                        }
                    }
                    assert_eq!(app.world().get::<Anim>(root).unwrap().death_fall(), 0.0);
                    assert!(
                        max_step[0] <= 0.065 && max_step[1] <= 0.10 && max_turn <= 0.55,
                        "discontinuous Drider fall {woman}/{build}/{seed}/{motion:?}: step {max_step:?}, limb turn {max_turn:.3}"
                    );
                    eprintln!(
                        "{woman}/{build}/{seed}/{motion:?} all {:.3} body {:.3} head {:.3} min {min:.3} step {max_step:?} turn {max_turn:.3}",
                        floors[0], floors[1], floors[2]
                    );
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "rear platform or humanoid torso cannot rest: {failures:?}"
    );
}

/// Actual cloak and wing triangles in actor-local space. The near-seat
/// zone is reported separately because the feathers and garment share
/// attachment space; the exposed distal surface must never cut through
/// the free cape. Fairy's thin membrane mount permits a stricter witness.
fn winged_cloak_contacts(look: Look) -> [usize; 2] {
    let model = look.model;
    let (mut app, root) = animate_look(look, 3, |_| Vec3::ZERO);
    {
        let mut a = app.world_mut().get_mut::<Anim>(root).unwrap();
        a.set_flight(true, false);
        a.advance_flight(1., 0., false);
    }
    let mut counts = [0; 2];
    for _ in 0..4 {
        for _ in 0..6 {
            app.update();
        }
        let world = app.world();
        let rig = world.get::<Rig>(root).unwrap();
        let meshes = world.resource::<Assets<Mesh>>();
        let frame = |mut node: Entity| {
            let mut at = Affine3A::IDENTITY;
            while node != root {
                at = world.get::<Transform>(node).unwrap().compute_affine() * at;
                node = world.get::<ChildOf>(node).unwrap().parent();
            }
            at
        };
        let cloth: Vec<_> = if let Some(cape) = rig.high_back.as_ref() {
            let points = posed_cloak_vertices(
                world,
                rig,
                meshes,
                world.get::<Transform>(cape.pivot).unwrap().rotation,
            );
            let torso = frame(rig.joint(J::Torso).unwrap());
            let mesh = meshes
                .get(&world.get::<Mesh3d>(cape.pivot).unwrap().0)
                .unwrap();
            let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
            indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|tri| tri.map(|i| torso.transform_point3(points[i])))
                .collect()
        } else {
            rig.cloaks
                .iter()
                .flat_map(|cape| posed_contact_triangles(world, root, cape.entity))
                .collect()
        };
        assert!(!cloth.is_empty(), "equipped cloak");
        for j in [J::WingL, J::WingR, J::WingTipL, J::WingTipR] {
            let joint = rig.joint(j).unwrap();
            // A nested primary is included by the root traversal;
            // independent sibling hindwings need their own traversal.
            if matches!(j, J::WingTipL | J::WingTipR)
                && [J::WingL, J::WingR].into_iter().any(|wing| {
                    world.get::<ChildOf>(joint).unwrap().parent() == rig.joint(wing).unwrap()
                })
            {
                continue;
            }
            let mount = Vec3::from(frame(joint).translation);
            let wings: Vec<_> = posed_contact_triangles(world, root, joint)
                .into_iter()
                .filter(|tri| tri.iter().all(|p| p.distance(mount) > 0.10 * rig.scale))
                .collect();
            assert!(!wings.is_empty(), "missing wing {model:?}/{j:?}");
            counts[0] += usize::from(posed_surfaces_cross(&cloth, &wings));
            let far: Vec<_> = wings
                .into_iter()
                .filter(|tri| tri.iter().all(|p| p.distance(mount) > 0.22 * rig.scale))
                .collect();
            counts[1] += usize::from(posed_surfaces_cross(&cloth, &far));
        }
    }
    counts
}

#[test]
fn winged_biped_cloaks_clear_the_exposed_wings() {
    let mut failures = Vec::new();
    for model in [CreatureModel::Fairy, CreatureModel::DarkAngel] {
        for woman in [false, true] {
            for build in [0, 2] {
                for plate in [false, true] {
                    let mut gear = Equipment::default();
                    gear.select("cloak").unwrap();
                    if plate {
                        gear.select("plate-mail").unwrap();
                    }
                    let look = Look::preview_adjusted(model, 42, |v| {
                        v.woman = woman;
                        v.build = build;
                    })
                    .equipped(gear);
                    let counts = winged_cloak_contacts(look);
                    eprintln!(
                        "{model:?}/{woman}/{build}/plate={plate}: {counts:?} near/distal contacts"
                    );
                    if counts[1] != 0 || (model == CreatureModel::Fairy && counts[0] != 0) {
                        failures.push((model, woman, build, plate, counts));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "cape crosses exposed wings: {failures:?}"
    );
}

#[test]
fn winged_biped_styled_back_panels_clear_distal_wings() {
    let mut failures = Vec::new();
    for model in [CreatureModel::Fairy, CreatureModel::DarkAngel] {
        for (woman, build) in [(false, 0), (true, 2)] {
            for style in ["hooded-cloak", "opera-cloak"] {
                for plate in [false, true] {
                    let mut gear = Equipment::default();
                    gear.select(style).unwrap();
                    if plate {
                        gear.select("plate-mail").unwrap();
                    }
                    let look = Look::preview_adjusted(model, 42, |v| {
                        v.woman = woman;
                        v.build = build;
                    })
                    .equipped(gear);
                    let counts = winged_cloak_contacts(look);
                    eprintln!(
                        "{model:?}/{woman}/{build}/{style}/plate={plate}: {counts:?} near/distal contacts"
                    );
                    if counts[1] != 0 {
                        failures.push((model, woman, build, style, plate, counts));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "styled cape crosses distal wings: {failures:?}"
    );
}

#[test]
fn asymmetric_cape_sweep_clears_the_distal_wings() {
    let mut gear = Equipment::default();
    gear.select("tattered-cape").unwrap();
    let look = Look::preview_adjusted(CreatureModel::DarkAngel, 42, |v| {
        v.woman = true;
        v.build = 2;
    })
    .equipped(gear);
    assert_eq!(winged_cloak_contacts(look)[1], 0);
}

#[test]
fn projectile_launch_pose_carries_the_actual_prop_clear_of_the_head() {
    use crate::ItemModel::{Crossbow, Shortbow};
    for model in [
        CreatureModel::Human,
        CreatureModel::DarkElf,
        CreatureModel::Centaur,
    ] {
        for woman in [false, true] {
            for side in GripSide::ALL {
                for item in [Shortbow, Crossbow] {
                    let mut items = [None; 2];
                    items[side.index()] = Some(item);
                    let look = Look::preview_adjusted(model, 42, |v| {
                        v.woman = woman;
                        v.build = 1;
                    })
                    .with_grip_occupancy(items.map(|item| item.is_some()));
                    let (mut app, root) = animate_look(look, 3, |_| Vec3::ZERO);
                    app.add_systems(PostUpdate, crate::scene::prefer_disclosed_weapon);
                    let mut materials = Assets::<StandardMaterial>::default();
                    let mut library =
                        PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
                    let prop = attach_test_items(&mut app, root, &mut library, items)[0];
                    {
                        let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                        anim.quiet = true;
                        anim.yaw = 0.0;
                        anim.target_yaw = Some(0.0);
                    }
                    app.update();
                    let motion = Move::Projectile(ProjectileMotion::Launch(side, item));
                    let frame = |world: &World, mut at| {
                        let mut frame = Affine3A::IDENTITY;
                        while at != root {
                            frame = world.get::<Transform>(at).unwrap().compute_affine() * frame;
                            at = world.get::<ChildOf>(at).unwrap().parent();
                        }
                        frame
                    };
                    let rest = frame(app.world(), prop);
                    let phase = motion.impact();
                    app.world_mut().get_mut::<Anim>(root).unwrap().action =
                        Some((motion, phase - 0.016 / motion.duration()));
                    app.update();
                    let world = app.world();
                    let actual = frame(world, prop);
                    assert!(
                        Vec3::from(actual.translation).distance(Vec3::from(rest.translation))
                            > 0.07,
                        "{model:?}/{woman}/{side:?}/{item:?}: no release motion"
                    );
                    let forward = actual.transform_vector3(Vec3::X).normalize();
                    assert!(forward.z > 0.65,
                        "{model:?}/{woman}/{side:?}/{item:?}: prop not facing the visible flight {forward:?}");
                    let head = world.get::<Rig>(root).unwrap().joint(J::Head).unwrap();
                    let head_faces = posed_contact_triangles(world, root, head);
                    let prop_faces = posed_contact_triangles(world, root, prop);
                    assert!(
                        !posed_surfaces_cross(&prop_faces, &head_faces),
                        "{model:?}/{woman}/{side:?}/{item:?}: held surface crosses the head"
                    );
                    app.world_mut().get_mut::<Anim>(root).unwrap().action =
                        Some((motion, 0.995 - 0.016 / motion.duration()));
                    app.update();
                    let recovered = frame(app.world(), prop);
                    assert!(
                        Vec3::from(recovered.translation).distance(Vec3::from(rest.translation))
                            < 0.10,
                        "{model:?}/{woman}/{side:?}/{item:?}: no carry recovery"
                    );
                }
            }
        }
    }
}
