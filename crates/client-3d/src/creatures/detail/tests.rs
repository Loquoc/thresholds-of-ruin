use super::*;
use bevy::ecs::system::SystemState;
use bevy::mesh::Indices;

#[test]
fn tablet_gameplay_zoom_reduces_npcs_without_changing_player_or_desktop_detail() {
    use crate::render_profile::RenderProfile;
    // A 480-pixel viewport at nine units puts the back row near 59 px/unit.
    let pixels = 59.;
    let level =
        |android| Level::Full.select(pixels * RenderProfile::for_platform(android).lod_scale);
    assert!(level(true) == Level::Far);
    assert!(level(false) == Level::Mid);
    assert!(Level::Full.player(pixels) == Level::Mid);
    let scale = RenderProfile::for_platform(true).lod_scale;
    assert!(Level::Far.select(108. * scale) == Level::Far);
    assert!(Level::Far.select(128. * scale) == Level::Mid);
    assert!(Level::Far.select(320. * scale) == Level::Full);
}

#[test]
fn compact_player_never_uses_far_detail_and_restores_full_for_portraits() {
    let mut level = Level::Full;
    for (pixels, expected) in [
        (88., Level::Full),
        (75., Level::Mid),
        (8., Level::Mid),
        (88., Level::Mid),
        (101., Level::Full),
        (20., Level::Mid),
        (f32::INFINITY, Level::Full),
    ] {
        level = level.player(pixels);
        assert!(level == expected, "player at {pixels} pixels per unit");
    }
}

#[test]
fn reduction_budget_counts_only_distinct_surviving_faces() {
    let mut mesh = sheet();
    mesh.insert_indices(Indices::U32([0, 325, 330, 325, 330, 0].repeat(2048)));
    let reduced = simplify(&mesh, FAR_GRID).expect("one surviving face fits the budget");
    assert_eq!(reduced.triangles, 1);
    assert_eq!(reduced.mesh.count_vertices(), 3);
}

#[test]
fn collapsed_faces_keep_first_winding_and_drop_unused_cells() {
    let mut mesh = sheet();
    // Different source vertices occupy the same three cells. The second
    // triangle rotates the first, while the third exposes its back.
    mesh.insert_indices(Indices::U32(
        [0, 325, 330, 326, 331, 1, 0, 330, 325]
            .into_iter()
            .chain([10, 11, 10].repeat(4096))
            .collect(),
    ));
    let reduced = simplify(&mesh, FAR_GRID).unwrap();
    assert_eq!(reduced.triangles, 2);
    assert_eq!(reduced.mesh.count_vertices(), 3);
    let indices: Vec<_> = reduced.mesh.indices().unwrap().iter().collect();
    assert_eq!(indices, [0, 1, 2, 0, 2, 1]);
    assert_eq!(mesh.count_vertices(), 65 * 65);
}

#[test]
fn collapsed_islands_need_a_surviving_neighbor() {
    let cells = HashMap::from_iter([(IVec3::ZERO, 0), (IVec3::ONE, 1), (IVec3::X * 3, 2)]);
    assert!(lost_island(&cells, &[0, 1, u32::MAX]));
    assert!(!lost_island(&cells, &[0, u32::MAX, 1]));
}

// Compare oriented grid cells independently of vertex numbering.
fn oriented_faces(mesh: &Mesh, cell: f32) -> (usize, HashSet<[[i32; 3]; 3]>) {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        panic!()
    };
    let cells: Vec<_> = points
        .iter()
        .map(|&p| (Vec3::from_array(p) / cell).round().as_ivec3().to_array())
        .collect();
    let mut corners = mesh.indices().unwrap().iter().map(|i| cells[i]);
    let mut unique = HashSet::new();
    let mut count = 0;
    while let (Some(a), Some(b), Some(c)) = (corners.next(), corners.next(), corners.next()) {
        if a != b && b != c && c != a {
            count += 1;
            unique.insert([a, b, c].min([b, c, a]).min([c, a, b]));
        }
    }
    (count, unique)
}

#[test]
fn generated_body_grids_keep_every_distinct_oriented_face() {
    use crate::creatures::{spawn, CreatureModel, Look};
    use crate::props::{PropLibrary, PropMaterials};
    let mut world = World::new();
    let mut materials = Assets::default();
    let mut library = PropLibrary::new(PropMaterials::new(&mut materials));
    let mut meshes = Assets::default();
    for model in [CreatureModel::Hobgoblin, CreatureModel::Human] {
        let root = world.spawn_empty().id();
        spawn(
            &mut world.commands(),
            &mut library,
            &mut meshes,
            root,
            &Look::of(model, 22),
        );
        world.flush();
    }
    for grid in [FAR_GRID, MID_GRID, COMPACT_BODY_GRID, COMPACT_FAR_GRID] {
        let cell = grid.cell;
        let mut before = 0;
        let mut after = 0;
        for (_, mesh) in meshes.iter() {
            let Some(reduced) = simplify(mesh, grid) else {
                continue;
            };
            let (count, expected) = oriented_faces(mesh, cell);
            let (kept, actual) = oriented_faces(&reduced.mesh, cell);
            assert_eq!(kept, reduced.triangles);
            assert_eq!(kept, actual.len());
            assert!(expected == actual, "changed the oriented surface at {cell}");
            before += count;
            after += kept;
        }
        eprintln!("body grid {cell}: {before} -> {after}");
        assert!(after > 0 && after <= before);
    }
}

#[test]
fn clustered_representatives_stay_in_their_cells_at_half_grid_boundaries() {
    for grid in [MID_GRID, FAR_GRID, COMPACT_BODY_GRID] {
        for sign in [-1.0, 1.0] {
            let cell = grid.cell;
            // These source vertices all lie on exact half-cell boundaries.
            // Repeated single-precision addition can round their means just
            // across the border, changing distinct oriented source faces.
            let corners = [
                [sign * cell * 0.5, 0., 0.],
                [sign * cell * 2.5, 0., 0.],
                [sign * cell * 0.5, cell * 2.5, 0.],
            ];
            for count in [3, 7, 34, 60, 120] {
                let points = corners.repeat(count);
                let mut mesh = Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::RENDER_WORLD,
                );
                mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points.clone());
                mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; points.len()]);
                mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.; 4]; points.len()]);
                mesh.insert_indices(Indices::U32([0, 1, 2].repeat(MIN_TRIANGLES)));
                let reduced = simplify(&mesh, grid).expect("one surviving oriented face");
                assert_eq!(reduced.triangles, 1);
                assert_eq!(
                    oriented_faces(&mesh, cell).1,
                    oriented_faces(&reduced.mesh, cell).1,
                    "grid {cell}, sign {sign}, samples {count}"
                );
                let Some(VertexAttributeValues::Float32x3(positions)) =
                    reduced.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("retained vertex coordinates");
                };
                assert_eq!(
                    positions.as_slice(),
                    &corners,
                    "mean of repeated coordinates"
                );
            }
        }
    }
}

#[test]
fn soft_grid_tracks_the_average_posed_surface_and_rejects_other_palettes() {
    let mut mesh = sheet();
    let n = mesh.count_vertices();
    let joints = vec![[0, 1, 2, 3]; n];
    let weights: Vec<_> = (0..n)
        .map(|i| {
            let t = (i % 65) as f32 / 128.;
            [0.5 - t, t, 0.2, 0.3]
        })
        .collect();
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(joints.clone()),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights.clone());
    let reduced = simplify(&mesh, FAR_GRID).expect("soft body grid").mesh;
    let Some(VertexAttributeValues::Uint16x4(ids)) = reduced.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        panic!()
    };
    assert!(ids.iter().all(|i| *i == [0, 1, 2, 3]));
    let Some(VertexAttributeValues::Float32x4(blends)) =
        reduced.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
    else {
        panic!()
    };
    let points = |m: &Mesh| {
        let Some(VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        p.iter().copied().map(Vec3::from_array).collect::<Vec<_>>()
    };
    let pose = |p: Vec3, w: &[f32; 4]| p + Vec3::new(w[1], -w[2], w[3]) * 0.04;
    let mut expected = HashMap::new();
    for (p, w) in points(&mesh).into_iter().zip(&weights) {
        let bin = expected
            .entry((p / FAR_GRID.cell).round().as_ivec3())
            .or_insert((Vec3::ZERO, 0.));
        bin.0 += pose(p, w);
        bin.1 += 1.;
    }
    assert_eq!(blends.len(), reduced.count_vertices());
    for (p, w) in points(&reduced).into_iter().zip(blends) {
        let (sum, count) = expected[&(p / FAR_GRID.cell).round().as_ivec3()];
        assert!((w.iter().sum::<f32>() - 1.).abs() < 1e-6);
        assert!(pose(p, w).distance(sum / count) < 1e-6);
    }
    let mut other = joints;
    other[1] = [1, 0, 2, 3];
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(other),
    );
    assert!(simplify(&mesh, FAR_GRID).is_none());
}

#[test]
fn intermediate_grid_accepts_half_size_meshes_without_relaxing_far_limits() {
    let source = sheet_with_spacing(0.007);
    let mid = simplify(&source, MID_GRID).expect("more than half the geometry is removed");
    assert_eq!(mid.triangles, 2 * 41 * 41);
    assert!(mid.triangles * 3 > mid.full_triangles && mid.triangles * 2 <= mid.full_triangles);
    assert!(simplify(&sheet_with_spacing(0.0085), MID_GRID).is_none());
    assert!(simplify(&sheet_with_spacing(0.0165), FAR_GRID).is_none());
}

#[test]
fn small_details_restore_earlier_than_broad_surfaces() {
    let mut level = Level::Full;
    for (pixels, expected) in [
        (90., Level::NearMid),
        (77., Level::Mid),
        (83., Level::Mid),
        (90., Level::NearMid),
        (83., Level::NearMid),
        (35., Level::Far),
        (90., Level::NearMid),
        (160., Level::Full),
    ] {
        level = level.select(pixels);
        assert!(level == expected, "zoom at {pixels} px/unit");
    }
}

#[test]
fn compact_limbs_get_a_guarded_middle_level_before_falling_back_to_full() {
    // Short, dense pieces can fit the fine grid even though they are below
    // the large body threshold. A wider piece needs the 16 mm compact grid.
    for (size, spacing, grid) in [(33, 0.006, MID_GRID), (65, 0.0085, COMPACT_BODY_GRID)] {
        let source = patch(size, spacing);
        let levels = grid_levels(&source, true).expect("far level");
        let mid = levels.mid.expect("intermediate level");
        let expected = clustered_mesh(
            &source,
            Grid {
                min_triangles: COMPACT_FAR_GRID.min_triangles,
                guard_islands: true,
                ..grid
            },
        )
        .unwrap();
        assert_eq!(
            mid.get_index_buffer_bytes(),
            expected.get_index_buffer_bytes()
        );
        assert!(mid.indices().unwrap().len() > levels.far.indices().unwrap().len());
        assert!(mid.indices().unwrap().len() * 2 <= source.indices().unwrap().len());
        // Merging starts from the source, not from these grids. It must still
        // at least halve the piece, with any middle level in between.
        let merged = clustered_levels(&source, true).expect("merged levels");
        let count = |mesh: &Mesh| mesh.indices().unwrap().len();
        assert!(count(&merged.far) * 2 <= count(&source));
        assert!(merged
            .mid
            .is_none_or(|m| count(&m) > count(&merged.far) && count(&m) < count(&source)));
        assert!(clustered_levels(&source, false).is_none_or(|levels| levels.mid.is_none()));
    }
}

#[test]
fn ungrouped_limbs_take_the_original_batch_reduction_and_remember_rejections() {
    let mut meshes = Assets::<Mesh>::default();
    let dense = meshes.add(sheet());
    // A compact device merges a flat sheet that the grids reject, but not a
    // scrap that costs as much to draw at any size.
    let sheet = meshes.add(sheet_with_spacing(0.03));
    let scrap = meshes.add(patch(9, 0.03));
    let compact_only = Clustering::new(true)
        .for_batch(sheet.id(), meshes.get(&sheet).unwrap())
        .map(|levels| levels.far.indices().unwrap().len());
    assert!(compact_only.is_some_and(|far| far < 65 * 65 * 6 / 4));
    for (compact, sparse) in [(false, &sheet), (true, &scrap)] {
        let mut job = Clustering::new(compact);
        let mesh = meshes.get(&dense).unwrap();
        let buffers = |pair: &Clustered| {
            [&pair.far, pair.mid.as_ref().unwrap()]
                .map(|m| m.get_index_buffer_bytes().unwrap().as_ptr())
        };
        let original = buffers(job.for_batch(dense.id(), mesh).unwrap());
        assert_eq!(buffers(job.for_batch(dense.id(), mesh).unwrap()), original);
        let rejected = meshes.get(sparse).unwrap();
        assert!(job.for_batch(sparse.id(), rejected).is_none());
        assert!(matches!(job.parts.get(&sparse.id()), Some(None)));
        assert!(job.standalone(sparse.id(), rejected).is_none());
        let standalone = job.standalone(dense.id(), mesh).unwrap();
        assert_eq!(buffers(&standalone), original);
        assert!(job.parts.is_empty());
    }
}

fn sheet() -> Mesh {
    sheet_with_spacing(0.006)
}

pub(super) fn sheet_with_spacing(spacing: f32) -> Mesh {
    patch(65, spacing)
}

fn patch(size: u32, spacing: f32) -> Mesh {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for i in 0..size {
        for j in 0..size {
            positions.push([i as f32 * spacing, j as f32 * spacing, 0.0]);
            if i > 0 && j > 0 {
                let k = i * size + j;
                indices.extend([k - size - 1, k - 1, k, k - size - 1, k, k - size]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; positions.len()])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_COLOR,
        vec![[0.5, 0.25, 0.125, 1.]; positions.len()],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
}

#[test]
fn grid_keeps_extent_winding_and_linear_color_and_skips_nonrigid_formats() {
    let mut mesh = sheet();
    let reduced = simplify(&mesh, FAR_GRID).unwrap();
    assert!(reduced.triangles < reduced.full_triangles / 4);
    let VertexAttributeValues::Float32x3(p) =
        reduced.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
    else {
        panic!()
    };
    let VertexAttributeValues::Float16x4(c) =
        reduced.mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
    else {
        panic!()
    };
    assert!(c
        .iter()
        .all(|&v| v.map(|x| x.to_f32()) == [0.5, 0.25, 0.125, 1.0]));
    let mut high = Vec3::ZERO;
    for &point in p {
        let v = Vec3::from_array(point);
        assert!(v.is_finite() && v.min_element() >= 0.0);
        high = high.max(v);
    }
    assert!(high.distance(Vec3::new(0.384, 0.384, 0.0)) < FAR_GRID.cell);
    let indices: Vec<_> = reduced.mesh.indices().unwrap().iter().collect();
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| Vec3::from_array(p[i]));
        assert!((b - a).cross(c - a).z > 0.);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 0.]; mesh.count_vertices()]);
    assert!(simplify(&mesh, FAR_GRID).is_none());
    let mut translucent = sheet();
    let Some(VertexAttributeValues::Float32x4(colors)) =
        translucent.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("missing colors")
    };
    colors[0][3] = 0.5;
    assert!(simplify(&translucent, FAR_GRID).is_none());
}

#[test]
fn packing_preserves_hdr_pigments_positions_and_cpu_inputs() {
    let mut mesh = sheet();
    let positions = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().clone();
    let VertexAttributeValues::Float32x4(colors) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR).unwrap()
    else {
        panic!()
    };
    colors[0] = [0.001, 0.33, 2.5, 1.0];
    let mut cpu = mesh.clone();
    cpu.asset_usage = RenderAssetUsages::default();
    pack_shading(&mut cpu);
    assert_eq!(
        cpu.attribute(Mesh::ATTRIBUTE_COLOR),
        mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    );
    assert_eq!(
        cpu.attribute(Mesh::ATTRIBUTE_NORMAL),
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
    );
    pack_shading(&mut mesh);
    assert_eq!(
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap(),
        &positions
    );
    let VertexAttributeValues::Float16x4(colors) = mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
    else {
        panic!()
    };
    for (v, expected) in colors[0].iter().zip([0.001, 0.33, 2.5, 1.0]) {
        assert!((v.to_f32() - expected).abs() < 0.0002);
    }
    assert!(matches!(
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        Some(VertexAttributeValues::Snorm16x2(_))
    ));
}

#[test]
fn reduced_mesh_keeps_full_positions_and_compact_shading() {
    let reduced = simplify(&sheet(), FAR_GRID).unwrap();
    assert_eq!(
        reduced.mesh.get_vertex_buffer_size(),
        24 * reduced.mesh.count_vertices()
    );
    assert_eq!(
        reduced.bytes,
        reduced.mesh.get_vertex_buffer_size()
            + reduced.mesh.get_index_buffer_bytes().unwrap().len()
    );
}

#[test]
fn levels_share_handles_restore_without_chatter_and_release_on_despawn() {
    let mut world = World::new();
    world.init_resource::<Assets<Mesh>>();
    let full = world.resource_mut::<Assets<Mesh>>().add(sheet());
    let install = |world: &mut World, cost: Option<usize>| {
        let id = world.spawn(Mesh3d(full.clone())).id();
        let mut reduced = simplify(&sheet(), FAR_GRID).unwrap();
        if let Some(cost) = cost {
            reduced.bytes = cost;
        }
        let mut levels = Levels::default();
        levels.install(
            world,
            vec![Candidate {
                source: full.id(),
                nodes: vec![id],
                geometry: Geometry::New(Box::new(Reductions {
                    far: reduced,
                    mid: None,
                })),
                batch: None,
                limbs: Vec::new(),
            }],
            &mut Sources::default(),
            &[(id, id)].into(),
            &[(full.id(), full.clone())].into(),
        );
        (id, levels)
    };
    let (_, rejected) = install(&mut world, Some(BUDGET + 1));
    assert!(rejected.parts.is_empty());
    let (a, mut first) = install(&mut world, None);
    let (b, second) = install(&mut world, None);
    let far = first.parts[0].1.far.handle.clone();
    assert_eq!(far, second.parts[0].1.far.handle);
    let mut state = SystemState::<Query<&mut Mesh3d>>::new(&mut world);
    for (pixels, reduced) in [
        (55., false),
        (35., true),
        (55., true),
        (80., false),
        (35., true),
        (f32::INFINITY, false),
    ] {
        first.select(pixels, &mut state.get_mut(&mut world).unwrap());
        assert_eq!(
            world.get::<Mesh3d>(a).unwrap().0,
            if reduced { far.clone() } else { full.clone() }
        );
        assert_eq!(world.get::<Mesh3d>(b).unwrap().0, full);
    }
    drop((first, second));
    assert!(world.resource::<Registry>().0[&full.id()]
        .upgrade()
        .is_none());
}

#[test]
fn intermediate_mesh_has_its_own_hysteresis_and_shares_the_budget() {
    let mut world = World::new();
    world.init_resource::<Assets<Mesh>>();
    let install = |world: &mut World, bytes| {
        let source = sheet();
        let far = simplify(&source, FAR_GRID).unwrap();
        let mut mid = simplify(&source, MID_GRID).unwrap();
        assert!(mid.triangles > far.triangles && mid.triangles * 3 <= mid.full_triangles);
        mid.bytes = bytes;
        let full = world.resource_mut::<Assets<Mesh>>().add(source);
        let id = world.spawn(Mesh3d(full.clone())).id();
        let mut levels = Levels::default();
        levels.install(
            world,
            vec![Candidate {
                source: full.id(),
                nodes: vec![id],
                geometry: Geometry::New(Box::new(Reductions {
                    far,
                    mid: Some(mid),
                })),
                batch: None,
                limbs: Vec::new(),
            }],
            &mut Sources::default(),
            &[(id, id)].into(),
            &[(full.id(), full)].into(),
        );
        (id, levels)
    };
    let (id, mut levels) = install(&mut world, MID_BUDGET);
    let (_, fallback) = install(&mut world, 1);
    assert!(fallback.parts[0].1.mid.is_none());
    let variants = levels.parts[0].1.clone();
    let full = &variants.full;
    let far = &variants.far.handle;
    let mid = &variants.mid.as_ref().unwrap().handle;
    let mut state = SystemState::<Query<&mut Mesh3d>>::new(&mut world);
    for (pixels, expected) in [
        (130., full),
        (90., mid),
        (130., mid),
        (150., full),
        (35., far),
        (55., far),
        (80., mid),
        (55., mid),
        (35., far),
        (f32::INFINITY, full),
    ] {
        levels.select(pixels, &mut state.get_mut(&mut world).unwrap());
        assert_eq!(&world.get::<Mesh3d>(id).unwrap().0, expected);
        assert_eq!(levels.distant(), expected != full);
    }
    // A replacement installed by another system is no longer ours to switch.
    let other = fallback.parts[0].1.full.clone();
    world.get_mut::<Mesh3d>(id).unwrap().0 = other.clone();
    levels.select(80., &mut state.get_mut(&mut world).unwrap());
    assert_eq!(world.get::<Mesh3d>(id).unwrap().0, other);
}

#[test]
fn compact_devices_also_simplify_dense_parts_outside_the_body() {
    let mut meshes = Assets::<Mesh>::default();
    let mut part = |mesh| crate::props::ModelPart {
        mesh: meshes.add(mesh),
        material: default(),
        bounds: None,
        skinned: false,
    };
    let (rags, button) = (part(sheet_with_spacing(0.01)), part(patch(9, 0.03)));
    let ids = [rags.mesh.id(), button.mesh.id()];
    let handles = [rags.mesh.clone(), button.mesh.clone()];
    let models = [(
        "rags".to_string(),
        crate::props::Model {
            parts: vec![rags, button],
            ..default()
        },
    )];
    let found = |compact, loose| {
        let mut world = World::new();
        for handle in &handles {
            let mut part = world.spawn((Mesh3d(handle.clone()), Aabb::default()));
            if loose {
                part.insert(crate::picking::LooseBounds);
            }
        }
        let clustering = Clustering::new(compact);
        prepare(
            &mut world,
            &meshes,
            &mut Sources::default(),
            &models,
            clustering,
        )
        .iter()
        .map(|candidate| candidate.source)
        .collect::<Vec<_>>()
    };
    assert_eq!(found(true, false), [ids[0]]);
    // Moving cloth is thinned in place, and other devices keep these parts.
    assert!(found(true, true).is_empty());
    assert!(found(false, false).is_empty());
}
