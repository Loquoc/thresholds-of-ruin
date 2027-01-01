use super::*;
use bevy::ecs::{resource::IsResource, system::SystemState};
use std::any::TypeId;
use std::time::{Duration, Instant};

fn world() -> World {
    let mut world = World::new();
    install_resources(&mut world);
    world
}

fn install_resources(world: &mut World) {
    let mut materials = Assets::<StandardMaterial>::default();
    world.insert_resource(PropLibrary::new(crate::props::PropMaterials::new(
        &mut materials,
    )));
    world.insert_resource(materials);
    world.init_resource::<Assets<Mesh>>();
    world.init_resource::<crate::Game>();
}

fn request_in(world: &mut World, entity: Entity, look: &Look) {
    let mut state =
        SystemState::<(Commands, ResMut<PropLibrary>, ResMut<Assets<Mesh>>)>::new(world);
    let (mut commands, mut library, mut meshes) = state.get_mut(world).unwrap();
    let rig = request(&mut commands, &mut library, &mut meshes, entity, look);
    commands.entity(entity).insert(rig);
    state.apply(world);
}

fn finish(world: &mut World) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        poll(world);
        if world.query::<&PendingModel>().iter(world).next().is_none()
            && !world.resource::<ModelLoading>().busy()
        {
            break;
        }
        assert!(Instant::now() < deadline, "worker did not complete");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(world.query::<&LoadFailed>().iter(world).count(), 0);
}

fn generator(world: &World) -> Generator {
    Generator::new(world.resource::<PropLibrary>().materials.clone())
}

#[test]
fn stand_in_budget_survives_reuse_after_gpu_extraction() {
    use bevy::asset::RenderAssetUsages;
    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::of(CreatureModel::Human, 17);
    let first = GenericTemplate::from_prepared(generator.prepare(&look), &mut world, look.scale, 1);
    let mut extracted = 0;
    for (_, mesh) in world.resource_mut::<Assets<Mesh>>().iter_mut() {
        if !mesh.asset_usage.contains(RenderAssetUsages::MAIN_WORLD) {
            mesh.take_gpu_data().unwrap();
            extracted += 1;
        }
    }
    assert!(extracted > 0);
    let second =
        GenericTemplate::from_prepared(generator.prepare(&look), &mut world, look.scale, 2);
    assert!(first.payload_bytes > 0);
    assert_eq!(first.payload_bytes, second.payload_bytes);
}

#[test]
fn repeated_rigid_parts_skip_payload_copies_and_survive_owner_replacement() {
    for mode in [Detail::Batched, Detail::CompactBatched, Detail::Joined] {
        check_repeat_payload(mode);
    }
}

fn check_repeat_payload(mode: Detail) {
    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::of(CreatureModel::Hobgoblin, 22);
    let payload = |prepared: &Prepared| {
        prepared
            .meshes
            .iter()
            .map(|(_, mesh)| {
                mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len)
            })
            .sum::<usize>()
    };
    let first = generator.prepare_with_detail(&look, mode);
    let bytes = payload(&first);
    let parts = first.detail.len();
    assert!(parts > 0);
    let root = world.spawn_empty().id();
    let rig = first.install(&mut world, root, &mut generator.sources);
    world.entity_mut(root).insert(rig);

    let second = generator.prepare_with_detail(&look, mode);
    assert_eq!(second.detail.len(), parts);
    assert!(
        !second
            .models
            .iter()
            .any(|(key, _)| key.starts_with("rigid-batch/")),
        "repeated batches should bypass mesh construction and import"
    );
    let repeated = payload(&second);
    eprintln!("rigid repeat payload: {repeated} of {bytes} bytes");
    assert!(repeated < bytes);
    assert!(second
        .detail
        .iter()
        .any(|part| part.shared_batch().is_some()));
    assert!(
        second
            .detail
            .iter()
            .all(|part| part.shared_source().is_some()),
        "rebuilt detail levels for a repeated rig in {mode:?}"
    );
    // The last previous owner can leave while the job is in flight.
    world.despawn(root);
    let root = world.spawn_empty().id();
    let mut rig = second.install(&mut world, root, &mut generator.sources);
    let mut state = SystemState::<Query<&mut Mesh3d>>::new(&mut world);
    rig.detail
        .select(25., &mut state.get_mut(&mut world).unwrap());
    assert!(rig.detail.distant());
    world.entity_mut(root).insert(rig);
    world.despawn(root);
    // No worker entry keeps an unused detail pair alive.
    let again = generator.prepare_with_detail(&look, mode);
    assert_eq!(payload(&again), bytes);
    assert_eq!(again.detail.len(), parts);
}

#[test]
fn unbatched_profile_keeps_rigid_parts_shared_and_reduces_large_surfaces() {
    use crate::render_profile::RenderProfile;
    use bevy::camera::visibility::DynamicSkinnedMeshBounds;
    let mut generator = generator(&world());
    let look = Look::of(CreatureModel::Hobgoblin, 22);
    let mode = Detail::for_npc(&RenderProfile::parse(true, "low,rigid_batches=off").unwrap());
    assert_eq!(mode, Detail::Compact);
    let mut prepared = generator.prepare_with_detail(&look, mode);
    assert!(!prepared.detail.is_empty());
    assert_eq!(
        prepared
            .world
            .query::<&DynamicSkinnedMeshBounds>()
            .iter(&prepared.world)
            .count(),
        0
    );
    let mut profile = RenderProfile::full();
    assert_eq!(Detail::for_npc(&profile), Detail::Batched);
    profile.shadows = false;
    profile.lod_scale = RenderProfile::low().lod_scale;
    // Ambient occlusion rules out the shader that joined figures need.
    assert_eq!(
        Detail::for_npc(&profile),
        if cfg!(target_os = "windows") {
            Detail::CompactBatched
        } else {
            Detail::Compact
        }
    );
    profile.lod = false;
    assert_eq!(Detail::for_npc(&profile), Detail::Full);
}

#[test]
fn only_compact_live_players_prepare_distance_variants() {
    use crate::render_profile::RenderProfile;
    for settings in [
        "full",
        "low,rigid_batches=on,lod_scale=1",
        "low,lod=off",
        "full,rigid_batches=off",
    ] {
        let profile = RenderProfile::parse(true, settings).unwrap();
        assert_eq!(Detail::for_actor(&profile, true), Detail::Full);
        assert_eq!(
            Detail::for_actor(&profile, false),
            Detail::for_npc(&profile)
        );
    }
    for (settings, expected) in [
        ("low,rigid_batches=off", Detail::Compact),
        ("low,shadows=on", Detail::Compact),
        ("low", Detail::Joined),
        ("low,rigid_batches=on", Detail::Joined),
    ] {
        let profile = RenderProfile::parse(true, settings).unwrap();
        assert_eq!(Detail::for_actor(&profile, true), expected, "{settings}");
    }
}

#[test]
fn rigid_batch_override_is_independent_of_the_lighting_passes() {
    use crate::render_profile::RenderProfile;
    let mode = |settings| Detail::for_npc(&RenderProfile::parse(false, settings).unwrap());
    assert_eq!(mode("full,rigid_batches=off"), Detail::Reduced);
    assert_eq!(mode("low,rigid_batches=on"), Detail::Joined);
    assert_eq!(
        mode("low,shadows=on,rigid_batches=on"),
        Detail::CompactBatched
    );
    assert_eq!(mode("full,shadows=off,rigid_batches=on"), Detail::Batched);
    assert_eq!(mode("full,rigid_batches=on,occlusion=off"), Detail::Batched);
    assert_eq!(mode("full,rigid_batches=on,lod=off"), Detail::Full);
    assert_eq!(mode("low,rigid_batches=off,lod_scale=1"), Detail::Reduced);
    assert_eq!(
        mode("full,rigid_batches=off,lod_scale=0.9"),
        Detail::Compact
    );
    let automatic = if cfg!(target_os = "windows") {
        Detail::CompactBatched
    } else {
        Detail::Compact
    };
    assert_eq!(mode("low,shadows=on"), automatic);
    assert_eq!(mode("low"), Detail::Joined);
    assert_eq!(
        mode("low,rigid_batches=off,rigid_batches=auto"),
        Detail::Joined
    );
    assert_eq!(mode("low,lod=off"), Detail::Full);
    assert!(RenderProfile::parse(true, "rigid_batches=sometimes").is_err());
}

#[test]
fn installed_shield_belongs_to_the_live_left_hand_and_hides_on_death() {
    use bevy::ecs::system::RunSystemOnce;
    use tor_protocol::livery::Livery;
    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::of(CreatureModel::Sentinel, 42).equipped(Equipment {
        shield: Some(Livery::ROYAL),
        ..default()
    });
    // Different allocation order in the render world must not redirect
    // the shield reference to some unrelated occupant of the same index.
    for _ in 0..256 {
        world.spawn_empty();
    }
    for mode in [Detail::Full, Detail::CompactBatched] {
        let prepared = generator.prepare_with_detail(&look, mode);
        let root = world.spawn_empty().id();
        let rig = prepared.install(&mut world, root, &mut generator.sources);
        let shield = rig.shield.unwrap();
        assert_eq!(
            world.get::<ChildOf>(shield).map(ChildOf::parent),
            rig.joint(J::HandL)
        );
        assert!(world
            .get::<Children>(shield)
            .unwrap()
            .iter()
            .all(|e| world.get::<Mesh3d>(e).is_some()));
        world.entity_mut(root).insert((rig, Anim::corpse(42)));
        world.run_system_once(snuff).unwrap();
        assert_eq!(world.get::<Visibility>(shield), Some(&Visibility::Hidden));
        world.entity_mut(root).insert(Anim::new(42, Vec3::ZERO));
        world.run_system_once(snuff).unwrap();
        assert_eq!(
            world.get::<Visibility>(shield),
            Some(&Visibility::Inherited)
        );
    }
}

#[test]
fn repeated_rigid_batches_share_geometry_across_workers_but_keep_distinct_joints() {
    use bevy::camera::visibility::DynamicSkinnedMeshBounds;
    let mut world = world();
    let look = Look::of(CreatureModel::Quagga, 22);
    let mut a = generator(&world);
    let mut b = generator(&world);
    let mut install = |generator: &mut Generator| {
        let prepared = generator.prepare_with_detail(&look, Detail::Batched);
        let root = world.spawn_empty().id();
        let rig = prepared.install(&mut world, root, &mut generator.sources);
        let lift = rig.joint(J::Lift).unwrap();
        world.entity_mut(root).insert(rig);
        let batches: HashMap<_, _> = world
            .query_filtered::<(&Mesh3d, &SkinnedMesh, &ChildOf), With<DynamicSkinnedMeshBounds>>()
            .iter(&world)
            .filter(|(_, _, parent)| parent.parent() == lift)
            .map(|(mesh, skin, _)| (mesh.0.id(), skin.joints.clone()))
            .collect();
        assert!(!batches.is_empty());
        batches
    };
    let first = install(&mut a);
    for next in [install(&mut a), install(&mut b)] {
        assert_eq!(first.len(), next.len());
        for (mesh, joints) in &first {
            let other = next
                .get(mesh)
                .expect("identical batch should reuse the mesh");
            assert_eq!(joints.len(), other.len());
            assert!(joints.iter().all(|entity| !other.contains(entity)));
        }
    }
}

#[test]
fn dense_rigid_batches_preserve_per_limb_triangle_counts_across_zoom() {
    let counts = |mode| {
        let mut world = world();
        let mut generator = generator(&world);
        let look = Look::of(CreatureModel::Hobgoblin, 22);
        let prepared = generator.prepare_with_detail(&look, mode);
        let root = world.spawn_empty().id();
        let mut rig = prepared.install(&mut world, root, &mut generator.sources);
        let mut state = SystemState::<Query<&mut Mesh3d>>::new(&mut world);
        let mut surfaces = world.query_filtered::<&Mesh3d, With<BodySurface>>();
        [25., 90., 160.].map(|pixels| {
            rig.detail
                .select(pixels, &mut state.get_mut(&mut world).unwrap());
            let assets = world.resource::<Assets<Mesh>>();
            surfaces
                .iter(&world)
                .map(|mesh| {
                    let mesh = assets.get(mesh).unwrap();
                    mesh.indices()
                        .map_or(mesh.count_vertices(), |indices| indices.len())
                        / 3
                })
                .sum::<usize>()
        })
    };
    assert_eq!(counts(Detail::Batched), counts(Detail::Reduced));
    assert_eq!(counts(Detail::CompactBatched), counts(Detail::Compact));
}

/// Everything a joined figure promises: one draw at a distance, its own limbs
/// close up, and the same joints, surfaces and pointer targets throughout.
#[test]
fn a_joined_figure_draws_its_solid_limbs_at_once_until_seen_up_close() {
    use bevy::camera::{
        primitives::Aabb,
        visibility::{DynamicSkinnedMeshBounds, VisibilityClass},
    };
    use bevy::{ecs::system::RunSystemOnce, mesh::VertexAttributeValues};
    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::of(CreatureModel::Hobgoblin, 22);
    let root = world.spawn(Transform::default()).id();
    let rig = generator
        .prepare_with_detail(&look, Detail::Joined)
        .install(&mut world, root, &mut generator.sources);
    world.entity_mut(root).insert(rig);
    let mut drawn = world.query_filtered::<(Entity, &Mesh3d), With<BodySurface>>();
    let mut nodes =
        world.query_filtered::<(Entity, &SkinnedMesh), With<DynamicSkinnedMeshBounds>>();
    let (node, limbs) = nodes
        .iter(&world)
        .map(|(node, skin)| (node, skin.joints.clone()))
        .next()
        .expect("one joined figure");
    assert_eq!(nodes.iter(&world).count(), 1);
    let close: HashMap<_, _> = drawn.iter(&world).map(|(e, m)| (e, m.0.clone())).collect();
    assert!(!close.contains_key(&node));
    assert!(limbs.iter().all(|limb| close.contains_key(limb)));
    let surfaces: Vec<_> = {
        let materials = &world.resource::<PropLibrary>().materials;
        let place = |limb: &Entity| {
            let worn = &world
                .get::<MeshMaterial3d<StandardMaterial>>(*limb)
                .unwrap()
                .0;
            materials
                .model_surfaces()
                .iter()
                .position(|(m, _)| *m == worn)
        };
        limbs
            .iter()
            .map(|limb| place(limb).unwrap() as u8)
            .collect()
    };
    assert!(
        surfaces.iter().collect::<HashSet<_>>().len() > 1,
        "limbs of one surface alone show nothing"
    );

    let mut meshes_seen = HashSet::new();
    // Up close, at the usual zoom, far off, and back.
    for (pixels, joined) in [(200., false), (60., true), (25., true), (200., false)] {
        world
            .run_system_once(
                move |mut commands: Commands,
                      mut rigs: Query<&mut Rig>,
                      mut meshes: Query<&mut Mesh3d>| {
                    for mut rig in &mut rigs {
                        rig.detail.select(pixels, &mut meshes);
                        rig.detail.dress(&mut commands);
                    }
                },
            )
            .unwrap();
        let now: HashMap<_, _> = drawn.iter(&world).map(|(e, m)| (e, m.0.clone())).collect();
        if !joined {
            assert_eq!(now, close, "at {pixels}");
            continue;
        }
        let gone: HashSet<_> = close
            .keys()
            .filter(|e| !now.contains_key(*e))
            .copied()
            .collect();
        assert_eq!(gone, limbs.iter().copied().collect(), "at {pixels}");
        for &limb in &limbs {
            assert!(world.get::<Aabb>(limb).is_some(), "still a pointer target");
            assert!(world.get::<VisibilityClass>(limb).is_none());
        }
        let mesh = world
            .resource::<Assets<Mesh>>()
            .get(&now[&node])
            .expect("the joined mesh");
        meshes_seen.insert(now[&node].id());
        let Some(VertexAttributeValues::Uint8x4(told)) =
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
        else {
            panic!("joined vertices name their limb");
        };
        let used: HashSet<_> = told.iter().map(|joint| joint[0]).collect();
        assert_eq!(used.len(), limbs.len(), "a limb is missing at {pixels}");
        for joint in told {
            assert_eq!(joint[1], surfaces[usize::from(joint[0])]);
        }
        let Some(VertexAttributeValues::Unorm8x4(weights)) =
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
        else {
            panic!("joined weights");
        };
        assert!(weights.iter().all(|w| *w == [255, 0, 0, 0]));
    }
    assert_eq!(meshes_seen.len(), 2, "a nearer and a farther mesh");
}

#[test]
fn compact_bodies_reduce_large_smooth_surfaces_before_far_zoom() {
    for model in [CreatureModel::Emu, CreatureModel::Quagga] {
        let mut world = world();
        let mut generator = generator(&world);
        let prepared = generator.prepare_with_detail(&Look::of(model, 22), Detail::Compact);
        let root = world.spawn_empty().id();
        let mut rig = prepared.install(&mut world, root, &mut generator.sources);
        let body = rig.joint(J::Body).unwrap();
        let mut state = SystemState::<Query<&mut Mesh3d>>::new(&mut world);
        let mut surfaces = world.query_filtered::<(&Mesh3d, &ChildOf), With<BodySurface>>();
        let totals = [160., 75., 25., 75., 160.].map(|pixels| {
            rig.detail
                .select(pixels, &mut state.get_mut(&mut world).unwrap());
            let assets = world.resource::<Assets<Mesh>>();
            surfaces
                .iter(&world)
                .filter(|(_, parent)| parent.parent() == body)
                .map(|(m, _)| assets.get(m).unwrap().indices().unwrap().len() / 3)
                .sum::<usize>()
        });
        let [full, mid, far, return_mid, restored] = totals;
        assert!(
            far > 0 && far < mid && mid * 2 <= full,
            "{model:?} {totals:?}"
        );
        assert_eq!([return_mid, restored], [mid, full]);
    }
}

#[test]
fn compact_far_detail_reduces_small_limbs_without_losing_extremities() {
    use bevy::mesh::VertexAttributeValues;
    let mut world = world();
    let mut generator = generator(&world);
    let mut saved = 0;
    for model in [
        CreatureModel::Quagga,
        CreatureModel::Emu,
        CreatureModel::Snake,
        CreatureModel::Rattlesnake,
    ] {
        let prepared = generator.prepare_with_detail(&Look::of(model, 22), Detail::Compact);
        let root = world.spawn_empty().id();
        let mut rig = prepared.install(&mut world, root, &mut generator.sources);
        let original: Vec<_> = world
            .query_filtered::<(Entity, &Mesh3d), (With<BodySurface>, Without<SkinnedMesh>)>()
            .iter(&world)
            .map(|(e, m)| (e, m.0.clone()))
            .collect();
        let mut state = SystemState::<Query<&mut Mesh3d>>::new(&mut world);
        rig.detail
            .select(25., &mut state.get_mut(&mut world).unwrap());
        let meshes = world.resource::<Assets<Mesh>>();
        for (e, full) in &original {
            let selected = &world.get::<Mesh3d>(*e).unwrap().0;
            if selected == full {
                continue;
            }
            let source = meshes.get(full).unwrap();
            let n = source.indices().unwrap().len() / 3;
            if n >= 1536 {
                continue;
            }
            let reduced = meshes.get(selected).unwrap();
            let count = reduced.indices().unwrap().len() / 3;
            assert!(count > 0 && count * 2 <= n);
            saved += n - count;
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                for dir in [axis, -axis] {
                    let support = |m: &Mesh| {
                        let Some(VertexAttributeValues::Float32x3(p)) =
                            m.attribute(Mesh::ATTRIBUTE_POSITION)
                        else {
                            panic!()
                        };
                        p.iter()
                            .map(|v| Vec3::from_array(*v).dot(dir))
                            .fold(f32::NEG_INFINITY, f32::max)
                    };
                    let loss = support(source) - support(reduced);
                    assert!(loss * 48. < 1., "{model:?} {n} {dir:?} lost {loss}");
                }
            }
        }
        rig.detail
            .select(90., &mut state.get_mut(&mut world).unwrap());
        for (e, full) in original {
            let n = world
                .resource::<Assets<Mesh>>()
                .get(&full)
                .unwrap()
                .indices()
                .unwrap()
                .len()
                / 3;
            if n < 1536 {
                assert_eq!(world.get::<Mesh3d>(e).unwrap().0, full);
            }
        }
        world.despawn(root);
    }
    assert!(saved > 5000, "saved {saved} triangles on small limbs");
}

#[test]
fn distant_small_body_parts_reduce_only_at_far_zoom() {
    let mut world = world();
    let mut generator = generator(&world);
    let prepared =
        generator.prepare_with_detail(&Look::of(CreatureModel::Hobgoblin, 22), Detail::Compact);
    let root = world.spawn_empty().id();
    let mut rig = prepared.install(&mut world, root, &mut generator.sources);
    let mut surfaces = world
        .query_filtered::<(Entity, &Mesh3d, &Aabb), (With<BodySurface>, Without<SkinnedMesh>)>();
    let original: Vec<_> = surfaces
        .iter(&world)
        .filter_map(|(e, h, bounds)| {
            let count = world.resource::<Assets<Mesh>>().get(h)?.indices()?.len() / 3;
            (count < 4096).then_some((e, h.0.clone(), count, *bounds))
        })
        .collect();
    let mut state = SystemState::<Query<&mut Mesh3d>>::new(&mut world);
    for pixels in [90., 25., 90., 160.] {
        rig.detail
            .select(pixels, &mut state.get_mut(&mut world).unwrap());
        let mut saved = 0;
        for (e, full, count, bounds) in &original {
            let node = world.entity(*e);
            let current = &node.get::<Mesh3d>().unwrap().0;
            let pick = node.get::<Aabb>().unwrap();
            assert_eq!(pick.center, bounds.center);
            assert_eq!(pick.half_extents, bounds.half_extents);
            if pixels != 25. {
                assert_eq!(current, full);
            } else if current != full {
                let mesh = world.resource::<Assets<Mesh>>().get(current).unwrap();
                let reduced = mesh.indices().unwrap().len() / 3;
                assert!(reduced > 0 && reduced * 2 <= *count);
                saved += *count - reduced;
            }
        }
        if pixels == 25. {
            assert!(saved > 5000, "saved {saved} triangles on smaller limbs");
        }
    }
}

#[test]
fn dense_rigid_limbs_keep_their_palette_and_pick_bounds_at_every_distance() {
    for mode in [Detail::Batched, Detail::CompactBatched] {
        check_rigid_palette(mode);
    }
}

fn check_rigid_palette(mode: Detail) {
    use bevy::camera::visibility::DynamicSkinnedMeshBounds;
    use bevy::mesh::VertexAttributeValues;
    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::of(CreatureModel::Hobgoblin, 22);
    let prepared = generator.prepare_with_detail(&look, mode);
    let root = world.spawn_empty().id();
    let mut rig = prepared.install(&mut world, root, &mut generator.sources);
    let batches: Vec<_> = world
        .query_filtered::<(Entity, &Mesh3d, &SkinnedMesh), With<DynamicSkinnedMeshBounds>>()
        .iter(&world)
        .map(|(entity, mesh, skin)| (entity, mesh.0.clone(), skin.joints.clone()))
        .collect();
    let mut state = SystemState::<Query<&mut Mesh3d>>::new(&mut world);
    let mut reduced = 0;
    for pixels in [25., 90., 160.] {
        rig.detail
            .select(pixels, &mut state.get_mut(&mut world).unwrap());
        for (entity, full, joints) in &batches {
            let handle = &world.get::<Mesh3d>(*entity).unwrap().0;
            let assets = world.resource::<Assets<Mesh>>();
            let mesh = assets.get(handle).unwrap();
            assert!(mesh.skinned_mesh_bounds().is_some());
            if pixels == 160. {
                assert_eq!(handle, full);
            } else if handle != full {
                assert!(mesh.count_vertices() < assets.get(full).unwrap().count_vertices());
                if pixels == 25. {
                    reduced += joints.len() - 1;
                }
            }
            let Some(VertexAttributeValues::Uint8x4(ids)) =
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
            else {
                panic!("joint slots")
            };
            for (slot, joint) in joints.iter().enumerate() {
                assert!(world.get::<Aabb>(*joint).is_some());
                assert!(ids.iter().any(|id| id[0] as usize == slot));
            }
        }
    }
    assert!(
        reduced >= 3,
        "expected several dense limbs to share a distant draw, saved {reduced}"
    );
}

#[test]
fn small_rigid_surfaces_use_the_original_pick_frames_as_skin_joints() {
    use bevy::camera::visibility::DynamicSkinnedMeshBounds;
    use bevy::mesh::VertexAttributeValues;
    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::of(CreatureModel::Hobgoblin, 22);
    let prepared = generator.prepare_with_detail(&look, Detail::Batched);
    let root = world.spawn_empty().id();
    let rig = prepared.install(&mut world, root, &mut generator.sources);
    let mut saved = 0;
    for (handle, skin, parent) in world
        .query_filtered::<(&Mesh3d, &SkinnedMesh, &ChildOf), With<DynamicSkinnedMeshBounds>>()
        .iter(&world)
    {
        assert_eq!(parent.parent(), rig.joint(J::Lift).unwrap());
        let mesh = world.resource::<Assets<Mesh>>().get(&handle.0).unwrap();
        assert!(mesh.skinned_mesh_bounds().is_some());
        assert_eq!(
            mesh.get_vertex_buffer_size(),
            32 * mesh.count_vertices(),
            "12 position + 4 normal + 8 color + 8 rigid skin"
        );
        let inverse = world
            .resource::<Assets<SkinnedMeshInverseBindposes>>()
            .get(&skin.inverse_bindposes)
            .unwrap();
        assert_eq!(inverse.len(), skin.joints.len());
        assert!(inverse.iter().all(|m| *m == Mat4::IDENTITY));
        let Some(VertexAttributeValues::Uint8x4(indices)) =
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
        else {
            panic!("rigid joints")
        };
        let Some(VertexAttributeValues::Unorm8x4(weights)) =
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
        else {
            panic!("rigid weights")
        };
        assert!(weights.iter().all(|w| *w == [255, 0, 0, 0]));
        assert!(indices.iter().all(|i| (i[0] as usize) < skin.joints.len()));
        for (i, &joint) in skin.joints.iter().enumerate() {
            let node = world.entity(joint);
            assert!(
                node.contains::<Aabb>()
                    && node.contains::<BodySurface>()
                    && node.contains::<Transform>()
            );
            assert!(!node.contains::<Mesh3d>());
            assert!(indices.iter().any(|idx| idx[0] as usize == i));
        }
        saved += skin.joints.len() - 1;
    }
    assert!(
        saved >= 2,
        "expected several small parts to share one draw, saved {saved}"
    );
}

#[test]
fn reduced_surfaces_follow_real_joint_remapping_without_moving_the_original_bounds() {
    let mut world = world();
    let mut generator = generator(&world);
    for _ in 0..500 {
        world.spawn_empty();
    }
    let prepared =
        generator.prepare_with_detail(&Look::of(CreatureModel::Hobgoblin, 22), Detail::Batched);
    assert!(!prepared.detail.is_empty());
    let root = world.spawn_empty().id();
    let mut rig = prepared.install(&mut world, root, &mut generator.sources);
    assert!(!rig.detail.distant());
    let before: Vec<_> = world
        .query::<(Entity, &Mesh3d, Option<&Aabb>)>()
        .iter(&world)
        .map(|(entity, mesh, bounds)| (entity, mesh.0.id(), bounds.copied()))
        .collect();
    let mut state = SystemState::<Query<&mut Mesh3d>>::new(&mut world);
    rig.detail
        .select(25., &mut state.get_mut(&mut world).unwrap());
    let mut changed = 0;
    let mut soft = 0;
    for &(entity, source, bounds) in &before {
        let node = world.entity(entity);
        let selected = node.get::<Mesh3d>().unwrap().0.id();
        if selected != source {
            assert!(node.contains::<BodySurface>());
            if node.contains::<bevy::camera::visibility::DynamicSkinnedMeshBounds>() {
                let skin = node.get::<SkinnedMesh>().unwrap();
                assert!(skin.joints.len() >= 3);
                assert!(skin
                    .joints
                    .iter()
                    .all(|joint| world.get::<BodySurface>(*joint).is_some()));
            } else if let Some(skin) = node.get::<SkinnedMesh>() {
                assert_eq!(skin.joints.len(), 4);
                assert!(skin
                    .joints
                    .iter()
                    .any(|&e| world.get::<crate::props::SoftBone>(e).is_some()));
                assert!(!node.contains::<bevy::camera::visibility::DynamicSkinnedMeshBounds>());
                soft += 1;
            }
            assert!(!node.contains::<crate::picking::LooseBounds>());
            let current = node.get::<Aabb>().unwrap();
            assert_eq!(current.center, bounds.unwrap().center);
            assert_eq!(current.half_extents, bounds.unwrap().half_extents);
            let assets = world.resource::<Assets<Mesh>>();
            assert!(
                assets.get(selected).unwrap().count_vertices()
                    < assets.get(source).unwrap().count_vertices()
            );
            changed += 1;
        }
    }
    assert!(changed > soft, "keep rigid reductions");
    assert!(soft > 0, "dense soft body meshes still at full detail");
    rig.detail
        .select(150., &mut state.get_mut(&mut world).unwrap());
    for (entity, source, _) in before {
        assert_eq!(world.get::<Mesh3d>(entity).unwrap().0.id(), source);
    }
}

#[test]
fn worker_moves_private_vertex_buffers_and_keeps_cached_siblings() {
    use bevy::mesh::VertexAttributeValues;
    fn positions(mesh: &Mesh) -> *const [f32; 3] {
        let Some(VertexAttributeValues::Float32x3(data)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected positions")
        };
        assert!(!data.is_empty());
        data.as_ptr()
    }
    let mut generator = generator(&world());
    let private = generator.meshes.add(Mesh::from(Cuboid::default()));
    let original = positions(generator.meshes.get(&private).unwrap());
    let model = generator
        .library
        .get("siblings".into(), &mut generator.meshes, || {
            let mut parts = Parts::default();
            for builder in [&mut parts.matte, &mut parts.metal] {
                builder.tri([Vec3::ZERO, Vec3::X, Vec3::Y], Vec3::ONE);
            }
            parts
        });
    assert_eq!(model.parts.len(), 2);
    let used = HashSet::from([private.id(), model.parts[0].mesh.id()]);
    let models = generator.library.prepared_models(&used);
    let exported = generator.export_meshes(used, &models, &[]);
    assert_eq!(exported.len(), 3);
    for (id, mesh) in exported {
        if id == private.id() {
            assert!(!generator.meshes.contains(id));
            assert_eq!(positions(&mesh), original);
        } else {
            assert_ne!(
                positions(&mesh),
                positions(generator.meshes.get(id).unwrap())
            );
        }
    }
}

#[test]
fn worker_collection_drains_asset_bookkeeping_and_preserves_cached_sources() {
    use bevy::asset::AssetEvent;
    let world = world();
    let mut generator = generator(&world);
    let cached = generator
        .library
        .get("retained".into(), &mut generator.meshes, || {
            let mut parts = Parts::default();
            parts.matte.tri([Vec3::ZERO, Vec3::X, Vec3::Y], Vec3::ONE);
            parts
        });
    let obsolete = generator.meshes.add(Mesh::from(Cuboid::default()));
    let obsolete_id = obsolete.id();
    drop(obsolete);
    generator.collect();
    assert!(generator.meshes.contains(cached.parts[0].mesh.id()));
    assert!(!generator.meshes.contains(obsolete_id));
    generator
        .maintenance
        .insert_resource(std::mem::take(&mut generator.meshes));
    generator.maintenance.run_schedule(PostUpdate);
    assert!(
        generator
            .maintenance
            .resource::<Messages<AssetEvent<Mesh>>>()
            .is_empty(),
        "worker asset changes must already have been drained"
    );
    let positive = generator
        .maintenance
        .resource_mut::<Assets<Mesh>>()
        .add(Mesh::from(Cuboid::default()));
    generator.maintenance.run_schedule(PostUpdate);
    assert!(
        !generator
            .maintenance
            .resource::<Messages<AssetEvent<Mesh>>>()
            .is_empty(),
        "positive control must expose undrained asset changes"
    );
    drop(positive);
}

#[test]
fn a_cold_request_immediately_shows_the_egg_without_building_the_creature() {
    let mut world = world();
    let parent = world.spawn_empty().id();
    request_in(&mut world, parent, &Look::of(CreatureModel::Human, 17));
    let rig = world.get::<Rig>(parent).unwrap();
    assert_eq!(
        rig.plan,
        Plan::Marker,
        "the client must return an egg before generating the human"
    );
    assert!(rig.joint(J::Head).is_none());
    assert!(world.get::<PendingModel>(parent).is_some());
    assert!(
        world.resource::<Assets<Mesh>>().len() < 3,
        "only the cheap egg is built on the client"
    );
    let egg = rig.joint(J::Lift).unwrap();
    finish(&mut world);
    assert_eq!(world.get::<Rig>(parent).unwrap().plan, Plan::Biped);
    assert!(!world.entities().contains(egg));
    assert!(world.get::<Rig>(parent).unwrap().joint(J::Head).is_some());
}

#[test]
fn an_unfinished_job_does_not_block_updates_or_start_another_crowd_job() {
    let mut world = world();
    let pool = bevy::tasks::TaskPool::new();
    world.insert_resource(ModelLoading::with_task(pool.spawn(async {
        bevy::tasks::futures_lite::future::pending::<Finished>().await
    })));
    for _ in 0..101 {
        let e = world.spawn_empty().id();
        request_in(&mut world, e, &Look::of(CreatureModel::Human, 17));
    }
    for step in 0..20 {
        poll(&mut world);
        world.resource_mut::<crate::Game>().status = format!("input update {step}");
    }
    assert_eq!(world.resource::<crate::Game>().status, "input update 19");
    assert_eq!(world.query::<&PendingModel>().iter(&world).count(), 101);
    assert_eq!(
        world.resource::<Assets<Mesh>>().len(),
        1,
        "eggs share a single mesh"
    );
    assert!(
        world
            .resource::<ModelLoading>()
            .workers
            .iter()
            .all(|w| w.generator.is_none()),
        "the busy worker was not replaced"
    );
}

#[test]
fn disappearance_and_replacement_discard_the_old_completion() {
    for replace in [false, true] {
        let mut world = world();
        let parent = world.spawn_empty().id();
        request_in(&mut world, parent, &Look::of(CreatureModel::Human, 17));
        let egg = world.get::<PendingModel>(parent).unwrap().egg;
        // Construct an already completed, obsolete job independently of timing.
        let mut generator = generator(&world);
        let prepared = generator.prepare(&Look::of(CreatureModel::Human, 17));
        let pool = bevy::tasks::TaskPool::new();
        world.insert_resource(ModelLoading::with_task(pool.spawn(async move {
            Finished {
                generator,
                job: Job::Live {
                    entity: parent,
                    egg,
                },
                result: Ok(prepared),
            }
        })));
        world.entity_mut(parent).despawn();
        let replacement = replace.then(|| {
            let e = world.spawn_empty().id();
            request_in(&mut world, e, &Look::of(CreatureModel::Emu, 3));
            e
        });
        finish(&mut world);
        assert!(
            !world.entities().contains(parent),
            "late completion resurrected the old actor"
        );
        if let Some(entity) = replacement {
            assert_eq!(world.get::<Rig>(entity).unwrap().plan, Plan::Bird);
        } else {
            assert_eq!(
                world
                    .query_filtered::<Entity, Without<IsResource>>()
                    .iter(&world)
                    .count(),
                0,
                "abandoned geometry was installed"
            );
        }
    }
}

#[test]
fn readiness_keeps_current_position_animation_and_unrelated_children() {
    let mut world = world();
    let parent = world
        .spawn((
            Transform::from_xyz(4.0, 2.0, 7.0),
            Anim::new(17, Vec3::ZERO),
        ))
        .id();
    let ring = world.spawn_empty().id();
    world.entity_mut(parent).add_child(ring);
    world
        .resource_mut::<crate::Game>()
        .actors
        .insert(tor_protocol::ActorTarget::from_digest([7; 32]), parent);
    request_in(&mut world, parent, &Look::of(CreatureModel::Human, 17));
    world.get_mut::<Anim>(parent).unwrap().act(Move::Jump);
    world.get_mut::<Transform>(parent).unwrap().translation = Vec3::new(9.0, 3.0, 2.0);
    finish(&mut world);
    assert_eq!(
        world.get::<Transform>(parent).unwrap().translation,
        Vec3::new(9.0, 3.0, 2.0)
    );
    assert!(matches!(
        world.get::<Anim>(parent).unwrap().action,
        Some((Move::Jump, _))
    ));
    assert_eq!(world.get::<ChildOf>(ring).unwrap().parent(), parent);
    let rig = world.get::<Rig>(parent).unwrap();
    assert_eq!(
        world.resource::<crate::Game>().hands.get(&parent).copied(),
        crate::GripJoints::from_rig(rig)
    );
}

#[test]
fn failed_generation_keeps_the_egg_and_does_not_poison_the_next_request() {
    let mut world = world();
    let parent = world.spawn_empty().id();
    request_in(&mut world, parent, &Look::of(CreatureModel::Human, 17));
    let egg = world.get::<PendingModel>(parent).unwrap().egg;
    let generator = generator(&world);
    let pool = bevy::tasks::TaskPool::new();
    world.insert_resource(ModelLoading::with_task(pool.spawn(async move {
        Finished {
            generator,
            job: Job::Live {
                entity: parent,
                egg,
            },
            result: Err("injected preparation failure".into()),
        }
    })));
    let deadline = Instant::now() + Duration::from_secs(5);
    while world.get::<LoadFailed>(parent).is_none() {
        poll(&mut world);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(world.get::<Rig>(parent).unwrap().plan, Plan::Marker);
    assert!(world.entities().contains(egg));
    world.entity_mut(parent).despawn();
    let next = world.spawn_empty().id();
    request_in(&mut world, next, &Look::of(CreatureModel::Emu, 3));
    finish(&mut world);
    assert_eq!(world.get::<Rig>(next).unwrap().plan, Plan::Bird);
}

// Component IDs are world-local and Bevy may strip diagnostic names.
fn component_inventory(
    world: &World,
    entities: &[Entity],
) -> std::collections::BTreeMap<TypeId, usize> {
    let mut result = std::collections::BTreeMap::new();
    for &entity in entities {
        for &id in world.entity(entity).archetype().components() {
            let ty = world
                .components()
                .get_info(id)
                .unwrap()
                .type_id()
                .expect("rig components have static Rust types");
            *result.entry(ty).or_default() += 1;
        }
    }
    result
}

#[test]
fn transfer_preserves_every_generated_component_and_deformation_reference() {
    let mut world = world();
    // Preallocate the only resource that a skinned rig may need to create.
    // Every new entity after this must belong to the actual rig hierarchy.
    world.init_resource::<Assets<SkinnedMeshInverseBindposes>>();
    // Occupy the target IDs so accidentally retaining scratch-world entity IDs
    // cannot pass by coincidence.
    for _ in 0..600 {
        world.spawn_empty();
    }
    let mut generator = generator(&world);
    let mut witnessed = [false; 5];
    let mut cloak = Equipment::default();
    cloak.select("leather-cloak").unwrap();
    let mut apron = Equipment::default();
    apron.select("apron").unwrap();
    for look in [
        Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                bust_lean: 1,
                ..default()
            }),
        )
        .dressed(Wardrobe::Leotard),
        Look::preview_adjusted(CreatureModel::Human, 17, |v| {
            v.woman = true;
            v.hair = 4;
        })
        .dressed(Wardrobe::Courtier),
        Look::of(CreatureModel::Mage, 1),
        Look::of(CreatureModel::Human, 22).equipped(apron),
        Look::of(CreatureModel::Human, 22).equipped(cloak),
        Look::of(CreatureModel::Snake, 3),
        Look::of(CreatureModel::Wisp, 3),
    ] {
        let mut prepared = generator.prepare(&look);
        let source_ids: Vec<_> = prepared
            .world
            .query_filtered::<Entity, Without<IsResource>>()
            .iter(&prepared.world)
            .collect();
        assert_eq!(
            rig_entities(&prepared.world).collect::<HashSet<_>>(),
            source_ids.iter().copied().collect::<HashSet<_>>(),
        );
        let expected = component_inventory(&prepared.world, &source_ids);
        let source_rig = prepared.world.get::<Rig>(prepared.root).unwrap();
        witnessed[0] |= source_rig.hair.is_some();
        witnessed[4] |= !source_rig.aprons.is_empty();
        witnessed[1] |= source_rig.robe.is_some();
        witnessed[2] |= source_rig.high_back.is_some();
        witnessed[3] |= expected.contains_key(&TypeId::of::<PointLight>());
        let expected_meshes: Vec<_> = source_ids
            .iter()
            .filter_map(|id| prepared.world.get::<Mesh3d>(*id))
            .map(|mesh| {
                let data = &prepared
                    .meshes
                    .iter()
                    .find(|(id, _)| *id == mesh.0.id())
                    .expect("exported source or private payload")
                    .1;
                (data.count_vertices(), data.indices().unwrap().len())
            })
            .collect();
        let before = world.entities().count_spawned();
        let parent = world
            .spawn((Transform::default(), Visibility::default()))
            .id();
        let rig = prepared.install(&mut world, parent, &mut generator.sources);
        world.entity_mut(parent).insert(rig);
        let mut ids = vec![parent];
        let mut next = 0;
        while next < ids.len() {
            if let Some(children) = world.get::<Children>(ids[next]) {
                ids.extend(children.iter());
            }
            next += 1;
        }
        assert_eq!(
            (world.entities().count_spawned() - before) as usize,
            ids.len(),
            "installation created an entity outside the rig: {}",
            look.key
        );
        assert_eq!(
            component_inventory(&world, &ids),
            expected,
            "a generated component was lost: {}",
            look.key
        );
        let mut actual_meshes: Vec<_> = ids
            .iter()
            .filter_map(|id| world.get::<Mesh3d>(*id))
            .map(|mesh| {
                let data = world
                    .resource::<Assets<Mesh>>()
                    .get(&mesh.0)
                    .expect("published render mesh");
                (data.count_vertices(), data.indices().unwrap().len())
            })
            .collect();
        let mut expected_meshes = expected_meshes;
        actual_meshes.sort();
        expected_meshes.sort();
        assert_eq!(actual_meshes, expected_meshes);
        for &id in &ids {
            if let Some(skin) = world.get::<SkinnedMesh>(id) {
                assert!(
                    skin.joints.iter().all(|joint| ids.contains(joint)),
                    "skin references a scratch entity"
                );
                assert!(world
                    .resource::<Assets<SkinnedMeshInverseBindposes>>()
                    .get(&skin.inverse_bindposes)
                    .is_some());
            }
        }
        let mut rig = world.entity_mut(parent).take::<Rig>().unwrap();
        rig.map_render_references(
            |entity| {
                assert!(ids.contains(&entity));
                entity
            },
            |handle| {
                assert!(world.resource::<Assets<Mesh>>().get(handle).is_some());
                handle.clone()
            },
        );
        world.entity_mut(parent).insert(rig);
    }
    assert_eq!(
        witnessed, [true; 5],
        "hair, robe, cloak, light and apron positive controls must all be generated"
    );
}

#[test]
fn high_back_skin_tracks_only_its_installed_wearer() {
    let mut look = Look::of(CreatureModel::Human, 18);
    look.equipment.select("ornamental-cope").unwrap();
    installed_cloak_skin(&look);
}

#[test]
fn native_vampire_skin_tracks_only_its_installed_wearer() {
    installed_cloak_skin(&Look::of(CreatureModel::Vampire, 17));
}

fn installed_cloak_skin(look: &Look) {
    let mut world = world();
    // Keep worker-local entity IDs distinct from every installed joint.
    for _ in 0..600 {
        world.spawn_empty();
    }
    let mut generator = generator(&world);
    let mut actors = Vec::new();
    for _ in 0..2 {
        let root = world.spawn_empty().id();
        let rig = generator
            .prepare(look)
            .install(&mut world, root, &mut generator.sources);
        let cape = rig.high_back.as_ref().unwrap();
        assert_eq!(
            world.get::<ChildOf>(cape.pivot).unwrap().parent(),
            rig.joint(J::Torso).unwrap()
        );
        let meshes = world.resource::<Assets<Mesh>>();
        let pose = |rotation| {
            crate::creatures::rogue_tests::posed_cloak_vertices(&world, &rig, meshes, rotation)
        };
        let rest = pose(Quat::IDENTITY);
        let swing = pose(Quat::from_rotation_x(0.27));
        assert!(
            rest.iter().zip(swing).any(|(a, b)| a.distance(b) > 0.05),
            "installed cloak must swing"
        );
        let skin = world.get::<SkinnedMesh>(cape.pivot).unwrap();
        let mut driven = Vec::new();
        cape.pose(Quat::from_rotation_x(0.27), |entity, _| driven.push(entity));
        assert_eq!(driven, skin.joints);
        assert_eq!(driven.len(), 20);
        assert!(driven
            .iter()
            .all(|&id| world.get::<ChildOf>(id).unwrap().parent() == cape.pivot));
        actors.push((root, driven));
        world.entity_mut(root).insert(rig);
    }
    assert!(actors[0].1.iter().all(|joint| !actors[1].1.contains(joint)));
    world.despawn(actors[0].0);
    assert!(actors[0]
        .1
        .iter()
        .all(|&id| world.get::<Transform>(id).is_none()));
    assert!(actors[1]
        .1
        .iter()
        .all(|&id| world.get::<Transform>(id).is_some()));
}

#[test]
fn repeated_preparation_reuses_sources_but_keeps_deforming_meshes_private() {
    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::of(CreatureModel::Mage, 1);
    let mut source_meshes = Vec::new();
    let mut robes = Vec::new();
    for _ in 0..2 {
        let prepared = generator.prepare(&look);
        let root = world.spawn_empty().id();
        let rig = prepared.install(&mut world, root, &mut generator.sources);
        let head = rig.joint(J::Head).unwrap();
        // Installation walks a hash map. Skin and eye meshes can arrive in
        // either order, so compare every material and source as a pair.
        let mut surfaces: Vec<_> = world
            .get::<Children>(head)
            .unwrap()
            .iter()
            .filter_map(|e| {
                let mesh = world.get::<Mesh3d>(e)?;
                let material = world.get::<MeshMaterial3d<StandardMaterial>>(e).unwrap();
                Some((material.0.id(), mesh.0.id()))
            })
            .collect();
        assert!(surfaces.len() >= 2, "expected multiple head surfaces");
        surfaces.sort_unstable();
        source_meshes.push(surfaces);
        // The robe helper exposes its handle through the same remapper used by
        // transfer; the last mesh here is not assumed to be the robe.
        let mut robe_ids = Vec::new();
        let mut rig = rig;
        rig.robe.as_mut().expect("Mage garment").map_mesh(&mut |h| {
            robe_ids.push(h.id());
            h.clone()
        });
        robes.push(robe_ids[0]);
        world.entity_mut(root).insert(rig);
    }
    assert_eq!(
        source_meshes[0], source_meshes[1],
        "immutable source meshes are shared"
    );
    assert_ne!(robes[0], robes[1], "each wearer owns its deforming garment");
}

#[test]
fn live_long_hair_shares_draws_without_merging_rigid_caps() {
    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::with_choice(
        CreatureModel::Human,
        7,
        Some(Variant {
            woman: true,
            bust_lean: 1,
            ..default()
        }),
    )
    .dressed(Wardrobe::Leotard);
    let root = world.spawn_empty().id();
    let rig = generator
        .prepare(&look)
        .install(&mut world, root, &mut generator.sources);
    let hair = rig.hair.as_ref().unwrap();
    let locks = hair_contact::source_meshes(hair);
    let draws = world.get::<Children>(hair.entity).unwrap().len();
    assert!(locks.len() > 4, "need a long-haired fixture");
    assert!(
        draws < locks.len() / 2,
        "{draws} draws for {} locks",
        locks.len()
    );
    let meshes = world.resource::<Assets<Mesh>>();
    let mut rigid = 0;
    let mut vertices = 0;
    for child in world.get::<Children>(hair.entity).unwrap().iter() {
        let handle = &world.get::<Mesh3d>(child).unwrap().0;
        rigid += usize::from(locks.contains(&handle.id()));
        vertices += meshes.get(handle).unwrap().count_vertices();
    }
    assert!(rigid > 0);
    assert_eq!(
        vertices,
        locks
            .iter()
            .map(|&id| meshes.get(id).unwrap().count_vertices())
            .sum::<usize>()
    );
}

#[test]
fn bridal_veil_reuses_meshes_but_binds_each_loaded_wearer() {
    use std::collections::HashSet;

    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::preview_adjusted(CreatureModel::Human, 76, |v| {
        v.woman = true;
        v.hair = 4;
    })
    .dressed(Wardrobe::RoyalBride);
    let mut mesh_sets = Vec::new();
    let mut skin_entities = Vec::new();
    for _ in 0..2 {
        let root = world.spawn_empty().id();
        let rig = generator
            .prepare(&look)
            .install(&mut world, root, &mut generator.sources);
        let head = rig.joint(J::Head).unwrap();
        let torso = rig.joint(J::Torso).unwrap();
        let layers: Vec<_> = world
            .query::<(Entity, &Mesh3d, &SkinnedMesh, &ChildOf)>()
            .iter(&world)
            .filter(|(_, _, skin, _)| skin.joints.get(1) == Some(&head))
            .collect();
        assert_eq!(layers.len(), 3);
        let mut meshes = HashSet::new();
        let mut entities = HashSet::new();
        for (entity, mesh, skin, child) in layers {
            let frame = child.parent();
            let train = rig.veil.as_ref().expect("veil floor skin").train;
            assert_eq!(skin.joints, vec![frame, head, train]);
            assert_eq!(world.get::<ChildOf>(train).unwrap().parent(), frame);
            assert_eq!(world.get::<ChildOf>(frame).unwrap().parent(), torso);
            assert!(world
                .resource::<Assets<SkinnedMeshInverseBindposes>>()
                .get(&skin.inverse_bindposes)
                .is_some());
            let mesh = world.resource::<Assets<Mesh>>().get(&mesh.0).unwrap();
            assert!(mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).is_some());
            meshes.insert(world.get::<Mesh3d>(entity).unwrap().0.id());
            entities.insert((entity, frame, head, train));
        }
        mesh_sets.push(meshes);
        skin_entities.push(entities);
    }
    assert_eq!(mesh_sets[0], mesh_sets[1]);
    assert!(skin_entities[0].is_disjoint(&skin_entities[1]));
}

#[test]
fn a_model_finishing_after_death_keeps_death_state_and_registers_no_live_hand() {
    let mut world = world();
    let parent = world.spawn(Anim::corpse(17)).id();
    let dead = world.get::<Anim>(parent).unwrap().dead;
    request_in(&mut world, parent, &Look::of(CreatureModel::Human, 17));
    world.entity_mut(parent).insert(Snuffed::default());
    finish(&mut world);
    assert_eq!(world.get::<Anim>(parent).unwrap().dead, dead);
    assert!(
        world.get::<Snuffed>(parent).is_none(),
        "new glowing descendants must be snuffed again"
    );
    assert!(
        !world.resource::<crate::Game>().hands.contains_key(&parent),
        "a corpse must not acquire a live weapon grip"
    );
}

#[test]
fn model_concurrency_is_independent_of_frame_scheduling() {
    use crate::render_profile::RenderProfile;
    for scheduling in ["serial", "parallel"] {
        for (name, limit) in [
            ("low", 1),
            ("full", 2),
            ("full,parallel_models=off", 1),
            ("low,parallel_models=on", 2),
        ] {
            let profile =
                RenderProfile::parse(false, &format!("{name},scheduling={scheduling}")).unwrap();
            assert_eq!(
                worker_limit(Some(&profile), 8),
                limit,
                "{name} {scheduling}"
            );
            assert_eq!(worker_limit(Some(&profile), 2), 1);
        }
    }
}

#[test]
fn desktop_workers_install_one_rig_per_update_and_release_the_extra_cache() {
    use crate::render_profile::RenderProfile;
    assert_eq!(worker_limit(Some(&RenderProfile::low()), 8), 1);
    assert_eq!(worker_limit(Some(&RenderProfile::full()), 2), 1);
    assert_eq!(worker_limit(Some(&RenderProfile::full()), 3), 2);
    let mut world = world();
    for seed in [1, 2, 3] {
        let root = world.spawn_empty().id();
        request_in(&mut world, root, &Look::of(CreatureModel::Emu, seed));
    }
    poll_workers(&mut world, 2);
    let workers = &world.resource::<ModelLoading>().workers;
    assert!(workers.iter().all(|worker| worker.actor.is_some()));
    assert_ne!(workers[0].actor, workers[1].actor);
    let mut remaining = 3;
    let deadline = Instant::now() + Duration::from_secs(30);
    while remaining > 0 {
        poll_workers(&mut world, 2);
        let count = world.query::<&PendingModel>().iter(&world).count();
        assert!(remaining - count <= 1);
        remaining = count;
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let loading = world.resource::<ModelLoading>();
    assert!(!loading.busy());
    assert!(loading.workers[1].generator.is_none());
    assert!(loading.sources.is_none());
    assert_eq!(world.query::<&LoadFailed>().iter(&world).count(), 0);
}

#[test]
fn nearby_creatures_load_before_distant_ones_even_when_spawned_last() {
    let mut world = world();
    let mut ids = [world.spawn_empty().id(), world.spawn_empty().id()];
    ids.sort_by_key(|id| id.to_bits());
    let [far, near] = ids;
    for (root, distance) in [(far, 12.0), (near, 1.5)] {
        request_in(&mut world, root, &Look::of(CreatureModel::Emu, 17));
        world.entity_mut(root).insert(crate::ActorBody {
            appearance: crate::creatures::BodyAppearance::new(CreatureModel::Emu, None, None),
            appearance_key: String::new(),
            wearing: default(),
            hostile: false,
            goal: Vec3::X * distance,
            walk: default(),
            own: false,
            label: Entity::PLACEHOLDER,
            ring: Entity::PLACEHOLDER,
            name: String::new(),
            height: 1.8,
        });
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    while world.get::<PendingModel>(near).is_some() {
        poll(&mut world);
        assert!(
            world.get::<PendingModel>(far).is_some(),
            "the distant actor overtook the nearby one"
        );
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    finish(&mut world);
}

#[test]
fn the_player_is_built_before_other_pending_live_models() {
    let mut world = world();
    let mut ids = [world.spawn_empty().id(), world.spawn_empty().id()];
    ids.sort_by_key(|id| id.to_bits());
    let [other, player] = ids;
    let look = Look::of(CreatureModel::Human, 17);
    for root in ids {
        request_in(&mut world, root, &look);
        world.entity_mut(root).insert(crate::ActorBody {
            appearance: crate::creatures::BodyAppearance::new(CreatureModel::Human, None, None),
            appearance_key: String::new(),
            wearing: default(),
            hostile: false,
            goal: Vec3::ZERO,
            walk: default(),
            own: root == player,
            label: Entity::PLACEHOLDER,
            ring: Entity::PLACEHOLDER,
            name: String::new(),
            height: 1.8,
        });
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    while world.get::<PendingModel>(player).is_some() {
        poll(&mut world);
        assert!(
            world.get::<PendingModel>(other).is_some(),
            "NPC finished before player"
        );
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(world.get::<Rig>(player).unwrap().plan, Plan::Biped);
    finish(&mut world);
}

#[test]
fn a_ready_model_replaces_its_egg_on_the_next_poll_while_others_are_queued() {
    let mut world = world();
    let first = world.spawn_empty().id();
    let second = world.spawn_empty().id();
    let look = Look::of(CreatureModel::Human, 17);
    request_in(&mut world, first, &look);
    request_in(&mut world, second, &look);
    let egg = world.get::<PendingModel>(first).unwrap().egg;
    let mut generator = generator(&world);
    let prepared = generator.prepare(&look);
    let pool = bevy::tasks::TaskPool::new();
    let task = pool.spawn(async move {
        Finished {
            generator,
            job: Job::Live { entity: first, egg },
            result: Ok(prepared),
        }
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while !task.is_finished() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    world.insert_resource(ModelLoading::with_task(task));
    poll(&mut world);
    assert!(world.get::<PendingModel>(first).is_none());
    assert_eq!(world.get::<Rig>(first).unwrap().plan, Plan::Biped);
    assert!(!world.entities().contains(egg));
    assert!(
        world.get::<PendingModel>(second).is_some(),
        "ready creatures must not wait for the whole queue"
    );
    assert!(
        world.resource::<ModelLoading>().busy(),
        "the next creature can already prepare"
    );
}

#[test]
fn ghost_cloth_reuses_meshes_with_separate_loaded_animation_links() {
    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::preview_adjusted(CreatureModel::Ghost, 42, |v| v.woman = true);
    let mut installed = Vec::new();
    for _ in 0..2 {
        let root = world.spawn_empty().id();
        let rig = generator
            .prepare(&look)
            .install(&mut world, root, &mut generator.sources);
        assert_eq!(rig.ghost_cloth.len(), 2);
        let mut meshes = Vec::new();
        let mut joints = Vec::new();
        for cloth in rig.ghost_cloth {
            let [frame, middle, tip] = cloth.links;
            assert_eq!(world.get::<ChildOf>(middle).unwrap().parent(), frame);
            assert_eq!(world.get::<ChildOf>(tip).unwrap().parent(), middle);
            let (mesh, skin) = world
                .get::<Children>(frame)
                .unwrap()
                .iter()
                .find_map(|e| Some((world.get::<Mesh3d>(e)?, world.get::<SkinnedMesh>(e)?)))
                .expect("a skinned mesh owned by this cloth");
            assert_eq!(skin.joints, cloth.links);
            assert!(world
                .resource::<Assets<SkinnedMeshInverseBindposes>>()
                .get(&skin.inverse_bindposes)
                .is_some());
            meshes.push(mesh.0.id());
            joints.extend(cloth.links);
        }
        installed.push((meshes, joints));
    }
    assert_eq!(
        installed[0].0, installed[1].0,
        "immutable appearance geometry remains cached"
    );
    assert!(
        installed[0].1.iter().all(|j| !installed[1].1.contains(j)),
        "skinned joints must follow each individual, not the first ghost"
    );
}

#[test]
fn tablet_limits_a_loaded_wisps_glow_without_dimming_other_lights() {
    use crate::render_profile::{plugin, RenderProfile};
    for (settings, expected) in [("low", 2.5), ("full", 5.0), ("low,local_glows=off", 5.0)] {
        let mut app = App::new();
        app.add_plugins(plugin(RenderProfile::parse(false, settings).unwrap()));
        let world = app.world_mut();
        install_resources(world);
        let other = world
            .spawn(PointLight {
                range: 4.5,
                ..default()
            })
            .id();
        let mut worker = generator(world);
        let root = world.spawn_empty().id();
        let look = Look::of(CreatureModel::Wisp, 3);
        worker
            .prepare(&look)
            .install(world, root, &mut worker.sources);
        world.run_schedule(PostUpdate);
        assert_eq!(world.get::<PointLight>(other).unwrap().range, 4.5);
        let mut lights = world.query::<(Entity, &PointLight)>();
        let mut glows = lights.iter(world).filter(|(e, _)| *e != other);
        let (_, glow) = glows.next().unwrap();
        assert!(glows.next().is_none());
        assert_eq!(glow.range, expected, "{settings}");
        assert_eq!(glow.intensity, look.light().unwrap().1);
    }
}

#[test]
fn spectral_distance_meshes_reduce_work_without_changing_optics_or_cloth() {
    use bevy::light::NotShadowCaster;
    for (woman, mode) in [(true, Detail::Compact), (false, Detail::Batched)] {
        let mut world = world();
        let mut generator = generator(&world);
        let look = Look::preview_adjusted(CreatureModel::Ghost, 42, |v| v.woman = woman);
        let root = world.spawn_empty().id();
        let mut rig = generator.prepare_with_detail(&look, mode).install(
            &mut world,
            root,
            &mut generator.sources,
        );
        let mut parts = world.query::<(Entity, &Mesh3d, &MeshMaterial3d<StandardMaterial>)>();
        let original: Vec<_> = parts
            .iter(&world)
            .map(|(e, m, mat)| (e, m.0.id(), mat.0.id()))
            .collect();
        assert!(!original.is_empty());
        let mut state = SystemState::<Query<&mut Mesh3d>>::new(&mut world);
        let mut totals = Vec::new();
        for pixels in [200., 80., 25., 200.] {
            rig.detail
                .select(pixels, &mut state.get_mut(&mut world).unwrap());
            let mut triangles = 0;
            for &(part, full, material) in &original {
                let mesh = world.get::<Mesh3d>(part).unwrap().0.id();
                assert!(world.get::<NotShadowCaster>(part).is_some());
                assert_eq!(
                    world
                        .get::<MeshMaterial3d<StandardMaterial>>(part)
                        .unwrap()
                        .0
                        .id(),
                    material
                );
                // Only compact devices simplify dense rags as well.
                let fixed = mode == Detail::Batched && world.get::<BodySurface>(part).is_none();
                if pixels == 200. || fixed {
                    assert_eq!(mesh, full);
                }
                triangles += world
                    .resource::<Assets<Mesh>>()
                    .get(mesh)
                    .unwrap()
                    .indices()
                    .unwrap()
                    .len()
                    / 3;
            }
            totals.push(triangles);
        }
        eprintln!("spectral triangles woman={woman} full/mid/far/restored {totals:?}");
        assert_eq!(totals[0], totals[3]);
        assert!(totals[2] < totals[1] && totals[1] < totals[0], "{totals:?}");
    }
}

#[test]
fn spectral_body_shadow_policy_survives_loading_and_corpse_reclaim() {
    use crate::lighting::{shade, Appearance, CorpseOpacity};
    use bevy::light::NotShadowCaster;

    let mut app = App::new();
    install_resources(app.world_mut());
    app.add_systems(Update, shade);
    let mut generator = generator(app.world());
    for model in [
        CreatureModel::Ghost,
        CreatureModel::SolidGhost,
        CreatureModel::Phantom,
    ] {
        let look = Look::with_choice(
            model,
            42,
            Some(Variant {
                woman: true,
                ..default()
            }),
        );
        let spectral = model == CreatureModel::Ghost;
        let mut prepared = generator.prepare(&look);
        let source_parts: Vec<_> = prepared
            .world
            .query_filtered::<Has<NotShadowCaster>, With<Mesh3d>>()
            .iter(&prepared.world)
            .collect();
        assert!(!source_parts.is_empty());
        for excluded in source_parts {
            assert_eq!(
                excluded, spectral,
                "{model:?}: prepared mesh must follow its own optical mode"
            );
        }

        let root = app.world_mut().spawn(Appearance::Lit).id();
        prepared.install(app.world_mut(), root, &mut generator.sources);
        let world = app.world_mut();
        let installed: Vec<_> = world
            .query_filtered::<Entity, With<Mesh3d>>()
            .iter(world)
            .collect();
        assert!(!installed.is_empty());
        let check = |app: &App, expected| {
            for &part in &installed {
                assert_eq!(
                    app.world().get::<NotShadowCaster>(part).is_some(),
                    expected,
                    "{model:?}: installed body shadow state"
                );
            }
        };
        app.update();
        check(&app, spectral);
        app.world_mut().entity_mut(root).insert(CorpseOpacity(0.5));
        app.update();
        check(&app, true);
        app.world_mut().entity_mut(root).remove::<CorpseOpacity>();
        app.update();
        check(&app, spectral);
        app.world_mut().despawn(root);
    }
}

#[test]
fn palette_idle_prewarm_populates_generic_standin_and_replaces_egg_on_request() {
    let mut world = world();
    let mut generics = GenericStandIns::default();
    generics.set_palette(&[CreatureModel::Bat]);
    world.insert_resource(generics);

    // A just-drained parallel burst can still supply the generic stand-in.
    let sources = std::sync::Arc::new(crate::props::WorkerSources::default());
    let weak = std::sync::Arc::downgrade(&sources);
    world.insert_resource(ModelLoading {
        sources: Some(sources),
        ..default()
    });
    poll_workers(&mut world, 2);
    assert!(world.resource::<ModelLoading>().busy());
    assert!(
        weak.upgrade().is_some(),
        "prewarm dropped the shared recipes"
    );
    finish(&mut world);
    assert!(
        weak.upgrade().is_none(),
        "idle loader retained the exchange"
    );
    assert!(
        world.resource::<GenericStandIns>().has(CreatureModel::Bat),
        "idle worker should warm palette creature archetypes"
    );

    // Requesting a specific individualized Bat uses the generic Bat stand-in
    // immediately instead of the placeholder egg, while still queuing the
    // individualized model for async swap-in.
    let parent = world.spawn_empty().id();
    let look = Look::of(CreatureModel::Bat, 42);
    {
        let mut state = SystemState::<(
            Commands,
            ResMut<PropLibrary>,
            ResMut<Assets<Mesh>>,
            ResMut<GenericStandIns>,
        )>::new(&mut world);
        let (mut commands, mut library, mut meshes, mut generics) =
            state.get_mut(&mut world).unwrap();
        let rig = request_with_generics(
            &mut commands,
            &mut library,
            &mut meshes,
            Some(&mut generics),
            parent,
            CreatureModel::Bat,
            &look,
        );
        commands.entity(parent).insert(rig);
        state.apply(&mut world);
    }
    let standin_rig = world.get::<Rig>(parent).expect("stand-in rig");
    assert_ne!(
        standin_rig.plan,
        Plan::Marker,
        "warm generic stand-in must replace the placeholder egg immediately"
    );
    assert!(
        world.get::<PendingModel>(parent).is_some(),
        "individualized model must still be queued for swap-in"
    );

    finish(&mut world);
    assert!(
        world.get::<PendingModel>(parent).is_none(),
        "individualized model must finish and replace the generic stand-in"
    );
    world.despawn(parent);
    assert_eq!(
        world
            .query_filtered::<Entity, Without<IsResource>>()
            .iter(&world)
            .count(),
        0,
        "stand-in or replacement left orphan entities behind"
    );
}

#[test]
fn wisp_flames_keep_their_frames_in_compact_rigid_batches() {
    let mut world = world();
    let mut generator = generator(&world);
    let look = Look::of(CreatureModel::Wisp, 42);
    let root = world.spawn_empty().id();
    let rig = generator
        .prepare_with_detail(&look, Detail::CompactBatched)
        .install(&mut world, root, &mut generator.sources);
    let core = rig.joint(J::Core).unwrap();
    let flames = rig.wisp_flames.as_ref().unwrap();
    let skin_joints: Vec<_> = world
        .query::<&SkinnedMesh>()
        .iter(&world)
        .flat_map(|skin| skin.joints.iter().copied())
        .collect();
    for &flame in flames.iter() {
        assert_eq!(world.get::<ChildOf>(flame).unwrap().parent(), core);
        assert!(
            world.get::<Children>(flame).unwrap().iter().any(|child| {
                world.get::<Mesh3d>(child).is_some() || skin_joints.contains(&child)
            }),
            "compact render must still inherit each flame's own animated frame"
        );
    }
}

#[test]
fn warmed_wisp_flames_belong_to_the_live_core_before_and_after_refit() {
    let mut world = world();
    let model = CreatureModel::Wisp;
    let mut generics = GenericStandIns::default();
    generics.set_palette(&[model]);
    world.insert_resource(generics);
    finish(&mut world);
    assert!(world.resource::<GenericStandIns>().has(model));

    let frames = |world: &World, root| {
        let rig = world.get::<Rig>(root).unwrap();
        let core = rig.joint(J::Core).unwrap();
        let flames = **rig.wisp_flames.as_ref().expect("animated flame frames");
        for flame in flames {
            assert_eq!(world.get::<ChildOf>(flame).unwrap().parent(), core);
            assert!(world.get::<Transform>(flame).is_some());
        }
        flames
    };
    let mut actors = Vec::new();
    for seed in [42, 43] {
        let root = world.spawn_empty().id();
        let look = Look::of(model, seed);
        {
            let mut state = SystemState::<(
                Commands,
                ResMut<PropLibrary>,
                ResMut<Assets<Mesh>>,
                ResMut<GenericStandIns>,
            )>::new(&mut world);
            let (mut commands, mut library, mut meshes, mut generics) =
                state.get_mut(&mut world).unwrap();
            let rig = request_with_generics(
                &mut commands,
                &mut library,
                &mut meshes,
                Some(&mut generics),
                root,
                model,
                &look,
            );
            commands.entity(root).insert(rig);
            state.apply(&mut world);
        }
        assert!(world.get::<PendingModel>(root).is_some());
        actors.push((root, frames(&world, root)));
    }
    assert!(actors[0].1.iter().all(|e| !actors[1].1.contains(e)));
    finish(&mut world);
    for (root, old) in actors {
        assert!(world.get::<PendingModel>(root).is_none());
        let new = frames(&world, root);
        assert!(new.iter().all(|e| !old.contains(e)));
        assert!(old.iter().all(|&e| world.get_entity(e).is_err()));
        world.despawn(root);
    }
}

#[test]
fn warmed_gesturing_standins_respect_the_requested_grip_until_ready() {
    let mut world = world();
    let model = CreatureModel::Vampire;
    let mut generics = GenericStandIns::default();
    generics.set_palette(&[model]);
    world.insert_resource(generics);
    finish(&mut world);
    assert!(world.resource::<GenericStandIns>().has(model));

    let native = Look::of(model, 42);
    let shield = Equipment {
        shield: Some(tor_protocol::livery::Livery::ROYAL),
        ..default()
    };
    let mut actors = Vec::new();
    for (look, left_open) in [
        (native.clone().with_grip_occupancy([true, true]), false),
        (native.clone().equipped(shield), false),
        (native.with_grip_occupancy([true, false]), true),
    ] {
        let parent = world.spawn_empty().id();
        {
            let mut state = SystemState::<(
                Commands,
                ResMut<PropLibrary>,
                ResMut<Assets<Mesh>>,
                ResMut<GenericStandIns>,
            )>::new(&mut world);
            let (mut commands, mut library, mut meshes, mut generics) =
                state.get_mut(&mut world).unwrap();
            let rig = request_with_generics(
                &mut commands,
                &mut library,
                &mut meshes,
                Some(&mut generics),
                parent,
                model,
                &look,
            );
            commands.entity(parent).insert(rig);
            state.apply(&mut world);
        }
        let rig = world.get::<Rig>(parent).unwrap();
        assert_eq!(rig.plan, Plan::Biped, "must exercise a warmed stand-in");
        assert!(!rig.open_palms[GripSide::Right.index()]);
        assert_eq!(
            rig.open_palms[GripSide::Left.index()],
            left_open,
            "stand-in must respect the requested grip while pending"
        );
        assert!(world.get::<PendingModel>(parent).is_some());
        actors.push((parent, left_open));
    }
    finish(&mut world);
    for (parent, left_open) in actors {
        let rig = world.get::<Rig>(parent).unwrap();
        assert_eq!(rig.open_palms, [false, left_open], "ready rig disagrees");
        assert!(world.get::<PendingModel>(parent).is_none());
        world.despawn(parent);
    }
}

#[test]
fn generic_prewarm_stops_at_watermark_and_evicts_off_palette_first() {
    let mut generics = GenericStandIns::default();
    generics.set_palette(&[CreatureModel::Orc, CreatureModel::Bat]);
    let dummy = |bytes, last_used| {
        let mut w = World::new();
        let root = w.spawn_empty().id();
        GenericTemplate {
            world: w,
            root,
            base_scale: 1.0,
            payload_bytes: bytes,
            last_used,
        }
    };
    generics.insert(CreatureModel::Troll, dummy(10 * 1024 * 1024, 1));
    generics.insert(CreatureModel::Orc, dummy(10 * 1024 * 1024, 2));
    // Above GENERIC_PREWARM_WATERMARK (16 MiB): do not warm Bat yet.
    assert_eq!(generics.next_to_warm(), None);
    // Eviction drops off-palette Troll before on-palette Orc.
    assert!(generics.evict_one());
    assert!(!generics.has(CreatureModel::Troll));
    assert!(generics.has(CreatureModel::Orc));
    // Now back below watermark: Bat becomes eligible to warm.
    assert_eq!(generics.next_to_warm(), Some(CreatureModel::Bat));
}

#[test]
fn every_layout_a_creature_uses_was_drawn_before_play() {
    let layout = |mesh: &Mesh| {
        let mut layout: Vec<_> = mesh
            .attributes()
            .map(|(attribute, values)| {
                (
                    attribute.name,
                    bevy::render::render_resource::VertexFormat::from(values),
                )
            })
            .collect();
        layout.sort_by_key(|(name, _)| *name);
        layout
    };
    let warm: Vec<_> = crate::warm_up::swatch_layouts()
        .iter()
        .map(|(mesh, _)| layout(mesh))
        .collect();
    let mut generator = generator(&world());
    for model in [
        CreatureModel::Hobgoblin,
        CreatureModel::Emu,
        CreatureModel::Snake,
        CreatureModel::Phantom,
        CreatureModel::Dragon,
        CreatureModel::Nymph,
        CreatureModel::Vampire,
        CreatureModel::Human,
    ] {
        for mode in [Detail::Batched, Detail::CompactBatched, Detail::Joined] {
            let prepared = generator.prepare_with_detail(&Look::of(model, 0), mode);
            assert!(!prepared.meshes.is_empty());
            for (_, mesh) in &prepared.meshes {
                let mut packed = mesh.clone();
                pack_shading(&mut packed);
                for mesh in [mesh, &packed] {
                    assert!(
                        warm.contains(&layout(mesh)),
                        "{model:?} draws a layout the warm-up never does: {:?}",
                        layout(mesh)
                    );
                }
            }
        }
    }
}

#[test]
fn serpent_generic_standins_bind_separate_joints_and_preserve_pick_proxies() {
    use crate::picking::AuthoredPickBounds;
    use bevy::camera::visibility::DynamicSkinnedMeshBounds;
    let mut world = world();
    for _ in 0..600 {
        world.spawn_empty();
    }
    let mut generator = generator(&world);
    for model in [CreatureModel::Snake, CreatureModel::Rattlesnake] {
        let look = Look::of(model, 42);
        let template =
            GenericTemplate::from_prepared(generator.prepare(&look), &mut world, look.scale, 1);
        let mut meshes = Vec::new();
        let mut actors = Vec::new();
        for _ in 0..2 {
            let root = world
                .spawn((Transform::default(), Visibility::default()))
                .id();
            let mut state = SystemState::<Commands>::new(&mut world);
            let mut commands = state.get_mut(&mut world).unwrap();
            let rig = template.instantiate(&mut commands, root, look.scale);
            state.apply(&mut world);
            let expected = if model == CreatureModel::Snake {
                20
            } else {
                17
            };
            let joints = &rig.segments[..expected];
            for &joint in &joints[1..] {
                assert!(world.get::<AuthoredPickBounds>(joint).is_some());
                assert!(world.get::<Aabb>(joint).is_some());
            }
            let lift = rig.joint(J::Lift).unwrap();
            let skin_entity = world
                .get::<Children>(lift)
                .unwrap()
                .iter()
                .find(|&node| {
                    world
                        .get::<SkinnedMesh>(node)
                        .is_some_and(|skin| skin.joints == joints)
                })
                .expect("independent stand-in trunk");
            assert!(world.get::<DynamicSkinnedMeshBounds>(skin_entity).is_some());
            meshes.push(world.get::<Mesh3d>(skin_entity).unwrap().0.clone());
            actors.push(joints.to_vec());
        }
        assert_eq!(meshes[0], meshes[1]);
        assert!(actors[0].iter().all(|id| !actors[1].contains(id)));
    }
}
