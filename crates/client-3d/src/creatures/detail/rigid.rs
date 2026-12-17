//! Group opaque rigid surfaces by material and density. Dense batches
//! retain independent per-joint reductions at each zoom level.
use super::*;
use bevy::{
    camera::visibility::DynamicSkinnedMeshBounds, mesh::skinning::SkinnedMeshInverseBindposes,
};

// Larger surfaces (for example horse bodies) are more useful as
// independently shared meshes than as part of a per-outfit skin.
const MAX_BATCH_TRIANGLES: usize = 16_384;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum BatchLevels {
    Full,
    Far,
    MidAndFar,
}

pub(in crate::creatures) fn batch(
    world: &mut World,
    meshes: &mut Assets<Mesh>,
    library: &crate::props::PropLibrary,
    lift: Entity,
    detail: &mut Vec<Candidate>,
) -> Vec<(String, crate::props::Model)> {
    let mut reusable = Vec::new();
    let mut groups =
        HashMap::<(Handle<StandardMaterial>, BatchLevels), Vec<(Entity, AssetId<Mesh>)>>::new();
    let mut reductions = HashMap::new();
    let recipes = library.materials.model_surfaces();
    let mut rigid = world.query_filtered::<(Entity, &Mesh3d, &MeshMaterial3d<StandardMaterial>), (
        With<BodySurface>,
        With<Aabb>,
        Without<Children>,
        Without<SkinnedMesh>,
        Without<crate::picking::LooseBounds>,
        Without<bevy::light::NotShadowCaster>,
    )>();
    for (entity, handle, material) in rigid.iter(world) {
        if !recipes
            .iter()
            .any(|(m, r)| **m == material.0 && r.alpha == 1.)
        {
            continue;
        }
        let mesh = meshes.get(handle).expect("worker body mesh");
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList
            || mesh
                .indices()
                .is_none_or(|i| i.len() > MAX_BATCH_TRIANGLES * 3)
            || mesh.attributes().count() != 3
            || !mesh.contains_attribute(Mesh::ATTRIBUTE_POSITION)
            || !mesh.contains_attribute(Mesh::ATTRIBUTE_NORMAL)
            || !mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR)
        {
            continue;
        }
        let id = handle.0.id();
        // Cluster in the local frame of each joint before joining. Split
        // groups by available levels so one limb cannot force all the
        // others back to full resolution at intermediate distances.
        let levels = if mesh.indices().unwrap().len() < MIN_TRIANGLES * 3 {
            BatchLevels::Full
        } else {
            let Some(far) = clustered_mesh(mesh, FAR_GRID) else {
                continue;
            };
            let mid = clustered_mesh(mesh, MID_GRID)
                .filter(|m| m.indices().unwrap().len() > far.indices().unwrap().len());
            let levels = if mid.is_some() {
                BatchLevels::MidAndFar
            } else {
                BatchLevels::Far
            };
            reductions.insert(id, (far, mid));
            levels
        };
        groups
            .entry((material.0.clone(), levels))
            .or_default()
            .push((entity, id));
    }
    let mut sources: HashMap<_, _> = groups
        .values()
        .flatten()
        .map(|&(_, id)| (id, None))
        .collect();
    for (id, recipe) in library.part_recipes() {
        if let Some(source) = sources.get_mut(&id) {
            *source = Some(recipe);
        }
    }
    for ((material, levels), parts) in groups {
        // Avoid paying for a separate skin and its palette for tiny groups.
        if !(3..=256).contains(&parts.len()) {
            continue;
        }
        // The joint index stream depends on part order. Include each recipe
        // and slot in that order, leaving any private geometry unshared.
        let recipe = parts
            .iter()
            .map(|(_, id)| sources[id])
            .collect::<Option<Vec<_>>>();
        let reduced = (levels != BatchLevels::Full).then(|| {
            let far = join(parts.iter().map(|(_, id)| &reductions[id].0));
            let mid = (levels == BatchLevels::MidAndFar).then(|| {
                join(
                    parts
                        .iter()
                        .map(|(_, id)| reductions[id].1.as_ref().unwrap()),
                )
            });
            (far, mid)
        });
        let mut mesh = join(parts.iter().map(|(_, id)| meshes.get(*id).unwrap()));
        pack_shading(&mut mesh);
        let full_triangles = mesh.indices().unwrap().len() / 3;
        let mut joints = Vec::with_capacity(parts.len());
        for (entity, _) in parts {
            // The original leaves retain their scale, parent and pick bounds.
            world
                .entity_mut(entity)
                .remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>();
            joints.push(entity);
        }
        if crate::props::profile_builds() {
            eprintln!(
                "3d_rigid_batch parts={} dense={} vertices={} bytes={} vertex_bytes={}",
                joints.len(),
                reduced.is_some(),
                mesh.count_vertices(),
                mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().unwrap().len(),
                mesh.get_vertex_buffer_size()
            );
        }
        // Local vertices are already in the owning joint's space.
        let inverse_bindposes = world
            .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
            .add(SkinnedMeshInverseBindposes::from(vec![
                Mat4::IDENTITY;
                joints.len()
            ]));
        let handle = meshes.add(mesh);
        if let Some(recipe) = recipe {
            let part = crate::props::ModelPart {
                mesh: handle.clone(),
                material: material.clone(),
                bounds: None,
                skinned: true,
            };
            reusable.push((
                format!("rigid-batch/{recipe:?}"),
                crate::props::Model {
                    parts: vec![part],
                    ..default()
                },
            ));
        }
        let source = handle.id();
        let node = world
            .spawn((
                ChildOf(lift),
                BodySurface,
                Mesh3d(handle),
                MeshMaterial3d(material),
                SkinnedMesh {
                    joints,
                    inverse_bindposes,
                },
                Aabb::default(),
                DynamicSkinnedMeshBounds,
            ))
            .id();
        if let Some((far, mid)) = reduced {
            let far = Reduced::new(far, full_triangles);
            let mid = mid
                .map(|mesh| Reduced::new(mesh, full_triangles))
                .filter(|mesh| mesh.triangles > far.triangles);
            detail.push(Candidate {
                source,
                nodes: vec![node],
                geometry: Geometry::New(Box::new(Reductions { far, mid })),
            });
        }
    }
    reusable
}

fn join<'a>(mut parts: impl Iterator<Item = &'a Mesh>) -> Mesh {
    let mut mesh = parts.next().expect("nonempty rigid batch").clone();
    let mut indices = vec![[0u16; 4]; mesh.count_vertices()];
    for (slot, part) in parts.enumerate() {
        mesh.merge(part).expect("matching body attributes");
        indices.extend(std::iter::repeat_n(
            [(slot + 1) as u16, 0, 0, 0],
            part.count_vertices(),
        ));
    }
    mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_WEIGHT,
        vec![[1., 0., 0., 0.]; indices.len()],
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(indices),
    );
    mesh.generate_skinned_mesh_bounds()
        .expect("rigid joint bounds");
    // Bevy builds per-joint bounds from u16/f32 inputs. Once those are
    // cached, all 256 slots and the exact 0/1 weights fit in bytes.
    let Some(VertexAttributeValues::Uint16x4(wide)) =
        mesh.remove_attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        unreachable!("rigid joint indices")
    };
    let mut attribute = Mesh::ATTRIBUTE_JOINT_INDEX;
    attribute.format = bevy::render::render_resource::VertexFormat::Uint8x4;
    mesh.insert_attribute(
        attribute,
        VertexAttributeValues::Uint8x4(wide.into_iter().map(|j| [j[0] as u8, 0, 0, 0]).collect()),
    );
    mesh.quantize_joint_weights(AttributeQuantization::Unorm8)
        .expect("rigid weights");
    mesh
}
