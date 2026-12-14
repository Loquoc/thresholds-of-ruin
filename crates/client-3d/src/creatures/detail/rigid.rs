//! Draw small, opaque rigid surfaces of a live NPC together. Large sources
//! remain independent so zoom can still select their shared reduced meshes.
use super::*;
use bevy::{
    camera::visibility::DynamicSkinnedMeshBounds, mesh::skinning::SkinnedMeshInverseBindposes,
};

pub(in crate::creatures) fn batch(
    world: &mut World,
    meshes: &mut Assets<Mesh>,
    materials: &crate::props::PropMaterials,
    lift: Entity,
) {
    let mut groups = HashMap::<Handle<StandardMaterial>, Vec<(Entity, AssetId<Mesh>)>>::new();
    let recipes = materials.model_surfaces();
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
            || mesh.indices().is_none_or(|i| i.len() >= MIN_TRIANGLES * 3)
            || mesh.attributes().count() != 3
            || !mesh.contains_attribute(Mesh::ATTRIBUTE_POSITION)
            || !mesh.contains_attribute(Mesh::ATTRIBUTE_NORMAL)
            || !mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR)
        {
            continue;
        }
        groups
            .entry(material.0.clone())
            .or_default()
            .push((entity, handle.0.id()));
    }
    for (material, parts) in groups {
        // Avoid paying for a separate skin and its palette for tiny groups.
        if !(3..=256).contains(&parts.len()) {
            continue;
        }
        let mut mesh = meshes.get(parts[0].1).unwrap().clone();
        let mut indices = Vec::new();
        let mut joints = Vec::with_capacity(parts.len());
        for (slot, (entity, id)) in parts.into_iter().enumerate() {
            let part = meshes.get(id).unwrap();
            if slot != 0 {
                mesh.merge(part).expect("matching body attributes");
            }
            indices.extend(std::iter::repeat_n(
                [slot as u16, 0, 0, 0],
                part.count_vertices(),
            ));
            // This leaf already carries the authored scale, parent transform
            // and local pick bounds. Keep all three in the original hierarchy.
            world
                .entity_mut(entity)
                .remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>();
            joints.push(entity);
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
        if crate::props::profile_builds() {
            eprintln!(
                "3d_rigid_batch parts={} vertices={} bytes={}",
                joints.len(),
                mesh.count_vertices(),
                mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().unwrap().len()
            );
        }
        // Local vertices are already in the owning joint's space.
        let inverse_bindposes = world
            .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
            .add(SkinnedMeshInverseBindposes::from(vec![
                Mat4::IDENTITY;
                joints.len()
            ]));
        world.spawn((
            ChildOf(lift),
            BodySurface,
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material),
            SkinnedMesh {
                joints,
                inverse_bindposes,
            },
            Aabb::default(),
            DynamicSkinnedMeshBounds,
        ));
    }
}
