use super::*;
use bevy::ecs::system::SystemState;
use bevy::mesh::Indices;

fn sheet() -> Mesh {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for i in 0..65u32 {
        for j in 0..65u32 {
            positions.push([i as f32 * 0.006, j as f32 * 0.006, 0.0]);
            if i > 0 && j > 0 {
                let k = i * 65 + j;
                indices.extend([k - 66, k - 1, k, k - 66, k, k - 65]);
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
    let reduced = simplify(&mesh).unwrap();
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
    assert!(high.distance(Vec3::new(0.384, 0.384, 0.0)) < CELL);
    let indices: Vec<_> = reduced.mesh.indices().unwrap().iter().collect();
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| Vec3::from_array(p[i]));
        assert!((b - a).cross(c - a).z > 0.);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 0.]; mesh.count_vertices()]);
    assert!(simplify(&mesh).is_none());
    let mut translucent = sheet();
    let Some(VertexAttributeValues::Float32x4(colors)) =
        translucent.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    else {
        panic!("missing colors")
    };
    colors[0][3] = 0.5;
    assert!(simplify(&translucent).is_none());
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
    let reduced = simplify(&sheet()).unwrap();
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
        let mut reduced = simplify(&sheet()).unwrap();
        if let Some(cost) = cost {
            reduced.bytes = cost;
        }
        let mut levels = Levels::default();
        levels.install(
            world,
            vec![Candidate {
                source: full.id(),
                nodes: vec![id],
                geometry: Geometry::New(Box::new(reduced)),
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
    let far = first.parts[0].1.far.clone();
    assert_eq!(far, second.parts[0].1.far);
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
