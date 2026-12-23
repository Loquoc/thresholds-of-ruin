use super::*;

fn fixture() -> (PropLibrary, Assets<Mesh>) {
    let mut materials = Assets::<StandardMaterial>::default();
    (
        PropLibrary::new(PropMaterials::new(&mut materials)),
        Assets::default(),
    )
}

#[test]
fn mixed_parts_bind_only_meshes_with_deforming_vertices() {
    let mut materials = Assets::<StandardMaterial>::default();
    let mut meshes = Assets::<Mesh>::default();
    let mut parts = Parts::default();
    // The first soft vertex follows a rigid prefix in this same slot.
    parts.matte.tri([Vec3::X, Vec3::Y, Vec3::ZERO], Vec3::ONE);
    parts.soft.push(SoftRegion {
        center: Vec3::ZERO,
        radii: Vec3::splat(0.25),
        facing: 1.0,
        give: 0.5,
    });
    parts.metal.tri([Vec3::X, Vec3::Y, Vec3::Z], Vec3::ONE);
    let model = parts.finish(&mut meshes, &PropMaterials::new(&mut materials));
    let scale = Vec3::new(0.7, 1.3, 0.9);
    let mut world = World::new();
    let root = world.spawn_empty().id();
    let bones = model.attach_soft(&mut world.commands(), root, scale);
    world.flush();
    assert_eq!(bones.len(), 1);
    let mut drawn = world.query::<(&Mesh3d, &Transform, &Aabb, Option<&SkinnedMesh>)>();
    assert_eq!(drawn.iter(&world).count(), 2);
    let mut rigid = 0;
    for (handle, transform, bounds, skin) in drawn.iter(&world) {
        let mesh = meshes.get(&handle.0).unwrap();
        let weighted = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
            .contains(&[0.; 3]);
        assert_eq!(
            mesh.contains_attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
            weighted
        );
        assert_eq!(
            mesh.contains_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
            weighted
        );
        assert_eq!(skin.is_some(), weighted);
        if let Some(skin) = skin {
            assert_eq!(skin.joints[1], bones[0]);
            let Some(VertexAttributeValues::Float32x4(weights)) =
                mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
            else {
                panic!("missing weights")
            };
            let positions = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            assert_eq!(positions.len(), weights.len());
            for (p, w) in positions.iter().zip(weights) {
                assert_eq!(
                    *w,
                    if *p == [0.; 3] {
                        [0., 1., 0., 0.]
                    } else {
                        [1., 0., 0., 0.]
                    }
                );
            }
        } else {
            rigid += 1;
        }
        assert_eq!(transform.scale, scale);
        assert_eq!(bounds.center, mesh.get_aabb().unwrap().center);
        assert_eq!(bounds.half_extents, mesh.get_aabb().unwrap().half_extents);
    }
    assert_eq!(rigid, 1);
}

fn triangle() -> Parts {
    let mut parts = Parts::default();
    parts.matte.tri([Vec3::ZERO, Vec3::X, Vec3::Y], Vec3::ONE);
    parts
}

#[test]
fn worker_sculpts_share_the_idle_budget_and_stay_out_of_the_main_library() {
    let (library, mut meshes) = fixture();
    assert!(library.surfaces.is_none());
    let mut worker = PropLibrary::worker(library.materials.clone());
    assert_eq!(worker.warm_limit(), WARM_PAYLOAD_LIMIT);
    let mut form = crate::sdf::Sculpt::default();
    form.add(
        crate::sdf::Shape::Ellipsoid(Vec3::ZERO, Vec3::splat(0.10)),
        0.0,
    );
    let mut parts = Parts::creature(worker.surfaces.clone());
    for builder in [&mut parts.skin, &mut parts.matte] {
        let mut isolated = builder.empty_like();
        form.mesh(
            &mut isolated,
            Vec3::splat(-0.15),
            Vec3::splat(0.15),
            0.025,
            &|_, _| Vec3::ONE,
        );
        builder.absorb(isolated);
    }
    parts.skin.assert_same_recipe(&parts.matte);
    let retained = worker.surfaces.as_ref().unwrap().bytes();
    assert!(retained > 0);
    assert_eq!(worker.warm_limit(), WARM_PAYLOAD_LIMIT - retained);
    assert_eq!(
        PropLibrary::worker(library.materials).warm_limit(),
        WARM_PAYLOAD_LIMIT
    );
    // Full shared parts retain their existing quarter of the original budget.
    drop(worker.get_shared("trousers".into(), &mut meshes, triangle));
    drop(worker.get("unused".into(), &mut meshes, triangle));
    worker.cache.get_mut("trousers").unwrap().payload_bytes = WARM_PAYLOAD_LIMIT / 4;
    worker.cache.get_mut("unused").unwrap().payload_bytes = 3 * WARM_PAYLOAD_LIMIT / 4;
    worker.payload_bytes = WARM_PAYLOAD_LIMIT;
    assert_eq!(worker.trim().warm_models, 1);
    assert!(worker.cache.contains_key("trousers"));
    assert!(worker.payload_bytes + retained <= WARM_PAYLOAD_LIMIT);
}

#[test]
fn concurrent_workers_generate_a_frequent_part_only_once_with_local_mesh_ids() {
    let (library, _) = fixture();
    let builds = std::sync::atomic::AtomicUsize::new(0);
    let sources = Arc::new(WorkerSources::default());
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        for index in 0..2 {
            let mut worker = PropLibrary::worker(library.materials.clone());
            worker.worker_sources = Some(sources.clone());
            let barrier = &barrier;
            let builds = &builds;
            scope.spawn(move || {
                let mut meshes = Assets::default();
                if index == 1 {
                    let _other = triangle().finish(&mut meshes, &worker.materials);
                }
                barrier.wait();
                let model = worker.get_shared("trousers".into(), &mut meshes, || {
                    builds.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    triangle()
                });
                assert_eq!(meshes.len(), index + 1);
                assert_eq!(
                    meshes.get(&model.parts[0].mesh).unwrap().count_vertices(),
                    3
                );
                let again =
                    worker.get_shared("trousers".into(), &mut meshes, || panic!("local miss"));
                assert_eq!(again.parts[0].mesh, model.parts[0].mesh);
            });
        }
    });
    assert_eq!(builds.into_inner(), 1);
    assert_eq!(*sources.bytes.lock().unwrap(), 0);
}

#[test]
fn worker_exchange_bounds_unclaimed_meshes_and_recipes() {
    let pool = WorkerSources::default();
    for i in 0..WARM_MODEL_LIMIT / 4 {
        assert!(pool.slot(&i.to_string()).is_some());
    }
    assert!(pool.slot("overflow").is_none());
    assert!(pool.slot("0").is_some());
    let meshes = Assets::default();
    let model = Model::default();
    assert!(pool
        .offer(&model, &meshes, WARM_PAYLOAD_LIMIT / 4)
        .is_some());
    assert!(pool.offer(&model, &meshes, 1).is_none());
}

#[test]
fn only_workers_prefer_shared_sources_within_the_existing_idle_limits() {
    for worker in [false, true] {
        let (mut library, mut meshes) = fixture();
        if worker {
            library = PropLibrary::worker(library.materials);
        }
        drop(library.get_shared("shared".into(), &mut meshes, triangle));
        drop(library.get("newer".into(), &mut meshes, triangle));
        library.cache.get_mut("newer").unwrap().payload_bytes = WARM_PAYLOAD_LIMIT;
        library.payload_bytes = WARM_PAYLOAD_LIMIT + library.cache["shared"].payload_bytes;
        let usage = library.trim();
        assert_eq!(library.cache.contains_key("shared"), worker);
        assert_eq!(usage.warm_models, 1);
        assert_eq!(library.payload_bytes, usage.warm_payload_bytes);
        assert!(usage.warm_payload_bytes <= WARM_PAYLOAD_LIMIT);
    }
    let (library, mut meshes) = fixture();
    let mut worker = PropLibrary::worker(library.materials);
    for i in 0..=WARM_MODEL_LIMIT {
        drop(worker.get_shared(format!("shared-{i}"), &mut meshes, triangle));
    }
    assert_eq!(worker.trim().warm_models, WARM_MODEL_LIMIT);
    assert!(!worker.cache.contains_key("shared-0"));
    worker.cache.get_mut("shared-1").unwrap().payload_bytes += WARM_PAYLOAD_LIMIT;
    worker.payload_bytes += WARM_PAYLOAD_LIMIT;
    assert!(worker.trim().warm_payload_bytes <= WARM_PAYLOAD_LIMIT);
    assert!(!worker.cache.contains_key("shared-1"));
}

#[test]
fn art_contract_idle_cache_is_bounded_without_evicting_visible_geometry() {
    let (mut library, mut meshes) = fixture();
    let visible = library.get("visible".into(), &mut meshes, triangle);
    for i in 0..1100 {
        drop(library.get(format!("idle-{i}"), &mut meshes, triangle));
    }
    assert!(
        // The insertion being returned is live during trimming. After its caller
        // drops it, periodic pruning accounts for that last newly idle model.
        library.cache.len() <= 1026,
        "idle recipe keys must not grow without bound"
    );
    let reused = library.get("visible".into(), &mut meshes, || {
        panic!("live geometry was evicted")
    });
    assert_eq!(visible.parts[0].mesh.id(), reused.parts[0].mesh.id());
}

#[test]
fn art_contract_empty_recipe_keys_also_obey_the_idle_budget() {
    let (mut library, mut meshes) = fixture();
    for i in 0..1100 {
        drop(library.get(format!("empty-{i}"), &mut meshes, Parts::default));
    }
    assert!(library.cache.len() <= 1024);
}

#[test]
fn art_contract_payload_budget_does_not_count_live_geometry_as_idle() {
    let (mut library, mut meshes) = fixture();
    let visible = library.get("visible".into(), &mut meshes, triangle);
    drop(library.get("old".into(), &mut meshes, triangle));
    // Accounting fixture avoids allocating a hundred megabytes to exercise eviction.
    library.cache.get_mut("old").unwrap().payload_bytes = WARM_PAYLOAD_LIMIT + 1;
    library.payload_bytes = library
        .cache
        .values()
        .map(|entry| entry.payload_bytes)
        .sum();
    let usage = library.trim();
    assert_eq!(usage.live_models, 1);
    assert_eq!(usage.warm_models, 0);
    assert!(meshes.contains(visible.parts[0].mesh.id()));
    assert!(!library.cache.contains_key("old"));
}

#[test]
fn outer_surface_finds_outermost_layer_in_recipe_coordinates() {
    for xf in [
        Affine3A::IDENTITY,
        Affine3A::from_scale_rotation_translation(
            Vec3::new(2.0, 0.5, 1.3),
            Quat::from_rotation_y(0.7),
            Vec3::new(3.0, -2.0, 4.0),
        ),
    ] {
        let mut builder = Builder {
            xf,
            ..Builder::default()
        };
        for z in [0.4, 0.2, -0.3] {
            builder.tri(
                [
                    Vec3::new(-1.0, -1.0, z),
                    Vec3::new(1.0, -1.0, z),
                    Vec3::new(0.0, 1.0, z),
                ],
                Vec3::ONE,
            );
        }
        let hit = builder.outer_surface(Vec3::ZERO, Vec3::Z).unwrap();
        assert!(hit.distance(Vec3::Z * 0.4) < 1e-5, "{hit:?}");
        assert!(builder.outer_surface(Vec3::X * 3.0, Vec3::Z).is_none());
        assert!(builder.outer_surface(Vec3::Z, Vec3::Z).is_none());
    }
}

#[test]
fn sword_handle_mesh_centers_share_the_hand_grasp_and_keep_item_size() {
    let mut spans = Vec::new();
    for kind in [Kind::Greatsword, Kind::ShortSword] {
        let parts = build_item(kind, "");
        // The matte sword geometry is its handle and wrapping. Measure the
        // actual emitted handle, independently of the attachment metadata.
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        for point in &parts.matte.positions {
            low = low.min(Vec3::from_array(*point));
            high = high.max(Vec3::from_array(*point));
        }
        let center = (low + high) * 0.5;
        let held = held_transform(kind);
        let grasp = Vec3::new(-0.03, -0.02, 0.0);
        assert!(
            held.transform_point(center).distance(grasp) < 0.0001,
            "{kind:?}: emitted handle misses the shared hand grasp: {:?}",
            held.transform_point(center)
        );
        assert!((held.rotation * Vec3::X).distance(Vec3::Z) < 0.0001);
        assert_eq!(
            held.scale,
            Vec3::ONE,
            "attachment must not rescale the item"
        );
        spans.push(
            held.transform_point(high)
                .distance(held.transform_point(low)),
        );
        // A wrist rotation/translation moves both frames together.
        let wrist = Transform::from_xyz(0.3, 1.1, -0.2).with_rotation(Quat::from_euler(
            EulerRot::XYZ,
            0.4,
            -0.7,
            0.2,
        ));
        assert!(
            wrist
                .transform_point(held.transform_point(center))
                .distance(wrist.transform_point(grasp))
                < 0.0001
        );
    }
    assert!((spans[1] / spans[0] - 0.62).abs() < 0.0001);
}

#[test]
fn mace_wrap_mesh_uses_the_shared_grasp_aligned_to_its_shaft() {
    let parts = build_item(Kind::Mace, "");
    // Satin is only the wrapped grip. Measure the rendered mesh, not merely
    // the metadata used by held_transform, so a change to the recipe is caught.
    let held = held_transform(Kind::Mace);
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);
    for point in &parts.satin.positions {
        let point = held.transform_point(Vec3::from_array(*point));
        low = low.min(point);
        high = high.max(point);
    }
    let center = (low + high) * 0.5;
    assert!(
        center.distance(Vec3::new(-0.03, -0.02, 0.0)) < 0.0001,
        "wrapped handle misses the grasp: {center:?}"
    );
    // The rendered wrap has a hexagonal shaft with six sides. The projected
    // axial extent must equal the length of its inclined world-space segment.
    // This catches leaving the ground tilt in the equipped pose.
    let shaft_length = Vec3::new(0.6, 0.044, 0.0).length() * 0.23;
    assert!(((high.z - low.z) - shaft_length).abs() < 0.0001);
    assert_eq!(held.scale, Vec3::ONE);
}

#[test]
fn mirrored_grips_center_the_same_authored_handles_without_rescaling() {
    use crate::creatures::GripSide;
    for (kind, handle) in [
        (
            Kind::Greatsword,
            sword_handle_frame(Kind::Greatsword).unwrap(),
        ),
        (Kind::Mace, mace_handle_frame(Kind::Mace).unwrap()),
        (
            Kind::Staff,
            rogue_supplies::grip_frame(Kind::Staff).unwrap(),
        ),
    ] {
        for (side, x) in [(GripSide::Right, -0.03), (GripSide::Left, 0.03)] {
            let transform = held_transform_for(kind, side);
            let at = transform.transform_point(handle.translation);
            assert!(at.distance(Vec3::new(x, -0.02, 0.0)) < 0.0001);
            assert!((transform.rotation * handle.rotation * Vec3::X).distance(Vec3::Z) < 0.0001);
            assert_eq!(transform.scale, Vec3::ONE);
        }
    }
}

#[test]
fn nonsword_items_do_not_claim_sword_handle_frames() {
    for kind in [Kind::Mace, Kind::Wand, Kind::RingMail, Kind::Placeholder] {
        assert!(sword_handle_frame(kind).is_none());
    }
    // Maces and devices have their own authored grip, not a sword frame.
    for kind in [Kind::RingMail, Kind::Placeholder] {
        assert_eq!(
            held_transform(kind).translation,
            Vec3::new(0.0, -0.02, 0.29)
        );
    }
}

#[test]
fn smooth_small_tubes_keep_closed_surfaces_without_blanket_subdivision() {
    let mut parts = Parts::default();
    parts.soften();
    parts.matte.tube(
        &[Vec3::ZERO, Vec3::Y * 0.03],
        &[Vec2::splat(0.01); 2],
        10,
        &|_, _, t| Vec3::new(0.2 + 0.6 * t, 0.3, 0.4),
    );
    let mesh = parts.matte.finish().unwrap();
    let VertexAttributeValues::Float32x3(positions) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
    else {
        panic!("tube positions")
    };
    assert!(positions.iter().flatten().all(|v| v.is_finite()));
    let indices: Vec<_> = mesh.indices().unwrap().iter().collect();
    let mut edges = std::collections::HashMap::new();
    let mut volume = 0.0;
    for triangle in indices.as_chunks::<3>().0 {
        let points = triangle.map(|i| Vec3::from(positions[i]));
        volume += points[0].dot(points[1].cross(points[2])) / 6.0;
        let keys = points.map(|p| p.to_array().map(|v| (v * 1e6).round() as i32));
        for i in 0..3 {
            let (a, b) = (keys[i], keys[(i + 1) % 3]);
            let (key, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
            let entry = edges.entry(key).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += sign;
        }
    }
    assert!(
        volume > 1e-7,
        "positive control: tube has outward enclosed volume"
    );
    assert!(
        edges
            .values()
            .all(|&(count, balance)| count == 2 && balance == 0),
        "end caps and seams remain closed"
    );
    let VertexAttributeValues::Float32x4(colors) = mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
    else {
        panic!("tube colors")
    };
    let red_min = colors.iter().map(|c| c[0]).fold(f32::INFINITY, f32::min);
    let red_max = colors
        .iter()
        .map(|c| c[0])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        red_max - red_min > 0.3,
        "paint still spans both authored ends"
    );
    assert!(
        indices.len() / 3 <= 100,
        "a straight 3cm tube must not need hundreds of triangles just for smooth shading: {}",
        indices.len() / 3
    );
}

#[test]
fn ground_loot_silhouettes_are_bounded_static_and_do_not_change_held_recipes() {
    let (mut library, mut meshes) = fixture();
    for kind in [Kind::Coins, Kind::Ring, Kind::Scroll] {
        let ordinary = library.item(kind, &mut meshes);
        let ground = library.ground_item(kind, &mut meshes);
        assert_ne!(ordinary.parts[0].mesh.id(), ground.parts[0].mesh.id());
        assert_eq!(
            ordinary.parts[0].mesh.id(),
            library.item(kind, &mut meshes).parts[0].mesh.id()
        );
        let parts = ground_item_parts(kind);
        assert!(
            parts.glow.positions.is_empty(),
            "no identity-implying emission"
        );
        assert!(parts.accent.is_none());
        let points: Vec<_> = parts
            .matte
            .positions
            .iter()
            .chain(&parts.metal.positions)
            .collect();
        assert!(!points.is_empty());
        for p in points {
            assert!(p.iter().all(|v| v.is_finite()));
            assert!(
                p[0].abs() <= 0.28 && p[2].abs() <= 0.28 && p[1] >= -0.01 && p[1] <= 0.2,
                "{kind:?}: {p:?}"
            );
        }
    }
    for kind in [
        Kind::Greatsword,
        Kind::ShortSword,
        Kind::LeatherArmor,
        Kind::PlateMail,
    ] {
        let held = library.item(kind, &mut meshes);
        let ground = library.ground_item(kind, &mut meshes);
        assert_eq!(held.parts[0].mesh.id(), ground.parts[0].mesh.id());
        assert_eq!(crate::scene::ground_item_scale(kind), 1.12, "{kind:?}");
    }
}

#[test]
fn persistent_surface_is_part_of_ground_and_held_cache_keys_not_a_display_label() {
    let (mut library, mut meshes) = fixture();
    for ground in [true, false] {
        let mut get = |surface| {
            if ground {
                library.ground_item_surface(Kind::Potion, surface, &mut meshes)
            } else {
                library.item_surface(Kind::Potion, surface, &mut meshes)
            }
        };
        let amber = get(ItemSurface::Potion(0));
        let identified_or_other_identity = get(ItemSurface::Potion(0));
        let crimson = get(ItemSurface::Potion(4));
        assert_eq!(
            amber.parts[0].mesh.id(),
            identified_or_other_identity.parts[0].mesh.id()
        );
        assert_ne!(amber.parts[0].mesh.id(), crimson.parts[0].mesh.id());
    }
}

#[test]
fn uniform_tube_omits_only_unneeded_pigment_samples_on_straight_surface() {
    let path = [Vec3::ZERO, Vec3::Y * 0.12, Vec3::Y * 0.24];
    let radii = [Vec2::new(0.025, 0.018); 3];
    let color = Vec3::new(0.35, 0.5, 0.65);
    let mut mapped = Builder {
        smooth: true,
        ..default()
    };
    let mut uniform = mapped.empty_like();
    mapped.tube(&path, &radii, 16, &|_, _, _| color);
    uniform.tube_uniform(&path, &radii, 16, color);
    assert!(uniform.surface_triangles().count() < mapped.surface_triangles().count());
    let (min_a, max_a) = mapped.bounds();
    let (min_b, max_b) = uniform.bounds();
    assert!(min_a.abs_diff_eq(min_b, 1e-6) && max_a.abs_diff_eq(max_b, 1e-6));
    for i in 1..24 {
        for dir in [Vec3::X, Vec3::Z, Vec3::new(1.0, 0.0, 1.0).normalize()] {
            let origin = Vec3::Y * (i as f32 * 0.01);
            let old = mapped.outer_surface(origin, dir).unwrap();
            let new = uniform.outer_surface(origin, dir).unwrap();
            assert!(
                old.abs_diff_eq(new, 1e-6),
                "{origin:?}/{dir:?}: {old:?}/{new:?}"
            );
        }
    }
}
