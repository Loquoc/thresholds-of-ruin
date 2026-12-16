//! Draw small, opaque rigid surfaces of a live NPC together. Large sources
//! remain independent so zoom can still select their shared reduced meshes.
use super::*;
use bevy::{
    camera::visibility::DynamicSkinnedMeshBounds, mesh::skinning::SkinnedMeshInverseBindposes,
};

pub(in crate::creatures) fn batch(
    world: &mut World,
    meshes: &mut Assets<Mesh>,
    library: &crate::props::PropLibrary,
    lift: Entity,
) -> Vec<(String, crate::props::Model)> {
    let mut reusable = Vec::new();
    let mut groups = HashMap::<Handle<StandardMaterial>, Vec<(Entity, AssetId<Mesh>)>>::new();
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
    for (material, parts) in groups {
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
            VertexAttributeValues::Uint8x4(
                wide.into_iter().map(|j| [j[0] as u8, 0, 0, 0]).collect(),
            ),
        );
        mesh.quantize_joint_weights(AttributeQuantization::Unorm8)
            .expect("rigid weights");
        pack_shading(&mut mesh);
        if crate::props::profile_builds() {
            eprintln!(
                "3d_rigid_batch parts={} vertices={} bytes={} vertex_bytes={}",
                joints.len(),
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
        world.spawn((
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
        ));
    }
    reusable
}
