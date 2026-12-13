//! Reuse the resident vertex range of animated cloth and hair. Bevy 0.20
//! normally frees both allocations for every modified mesh. Keep ordinary
//! extraction and asset events so CPU consumers still see the posed geometry.
use super::REST_POSITION;
use bevy::{
    camera::primitives::MeshAabb,
    mesh::{MeshVertexBufferLayouts, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    render::{
        mesh::{
            allocator::{allocate_and_free_meshes, MeshAllocator},
            RenderMesh,
        },
        render_asset::{ExtractedAssets, RenderAssetBytesPerFrameLimiter, RenderAssets},
        renderer::RenderQueue,
        Render, RenderApp, RenderSystems,
    },
};
use std::collections::HashMap;

#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub(crate) struct UpdateVertices;

pub(super) fn install(app: &mut App) {
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(
            Render,
            update
                .in_set(RenderSystems::PrepareAssets)
                .in_set(UpdateVertices)
                .before_ignore_deferred(allocate_and_free_meshes),
        );
    }
}

type Vertex = [f32; 13];

/// The only layout handled here, in Bevy attribute order. No compressed
/// positions, extra attributes, or mesh metadata can enter the fast path.
struct Surface<'a> {
    positions: &'a [[f32; 3]],
    normals: &'a [[f32; 3]],
    colors: &'a [[f32; 4]],
    rest: &'a [[f32; 3]],
    indices: &'a [u8],
}

impl<'a> Surface<'a> {
    fn read(mesh: &'a Mesh) -> Option<Self> {
        if !mesh.contains_attribute(REST_POSITION)
            || mesh.primitive_topology() != PrimitiveTopology::TriangleList
            || mesh.final_aabb.is_some()
            || mesh.final_uv_ranges.iter().any(Option::is_some)
        {
            return None;
        }
        let mut attrs = mesh.attributes();
        let (p, VertexAttributeValues::Float32x3(positions)) = attrs.next()? else {
            return None;
        };
        let (n, VertexAttributeValues::Float32x3(normals)) = attrs.next()? else {
            return None;
        };
        let (c, VertexAttributeValues::Float32x4(colors)) = attrs.next()? else {
            return None;
        };
        let (r, VertexAttributeValues::Float32x3(rest)) = attrs.next()? else {
            return None;
        };
        let count = positions.len();
        if p.id != Mesh::ATTRIBUTE_POSITION.id
            || n.id != Mesh::ATTRIBUTE_NORMAL.id
            || c.id != Mesh::ATTRIBUTE_COLOR.id
            || r.id != REST_POSITION.id
            || attrs.next().is_some()
            || count == 0
            || [normals.len(), colors.len(), rest.len()] != [count; 3]
        {
            return None;
        }
        Some(Self {
            positions,
            normals,
            colors,
            rest,
            indices: mesh.get_index_buffer_bytes()?,
        })
    }

    // One sequential pass instead of scattering each attribute separately.
    fn pack(&self, vertices: &mut Vec<Vertex>) {
        vertices.clear();
        vertices.extend((0..self.positions.len()).map(|i| {
            let [x, y, z] = self.positions[i];
            let [nx, ny, nz] = self.normals[i];
            let [r, g, b, a] = self.colors[i];
            let [u, v, w] = self.rest[i];
            [x, y, z, nx, ny, nz, r, g, b, a, u, v, w]
        }));
    }
}

#[derive(Default)]
struct Streams {
    indices: HashMap<AssetId<Mesh>, Vec<u8>>,
    vertices: Vec<Vertex>,
}

impl Streams {
    /// Remember exact topology, including changes that preserve index count.
    fn unchanged(&mut self, id: AssetId<Mesh>, indices: &[u8]) -> bool {
        let previous = self.indices.entry(id).or_default();
        if !indices.is_empty() && previous == indices {
            return true;
        }
        previous.clear();
        previous.extend_from_slice(indices);
        false
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct MeshBuffers<'w> {
    resident: ResMut<'w, RenderAssets<RenderMesh>>,
    layouts: ResMut<'w, MeshVertexBufferLayouts>,
    allocator: Res<'w, MeshAllocator>,
    queue: Res<'w, RenderQueue>,
}

fn update(
    mut streams: Local<Streams>,
    mut changes: ResMut<ExtractedAssets<RenderMesh>>,
    buffers: MeshBuffers,
    limit: Res<RenderAssetBytesPerFrameLimiter>,
    mut clock: Option<ResMut<crate::frame_stats::pipeline::RenderClock>>,
) {
    let MeshBuffers {
        mut resident,
        mut layouts,
        allocator,
        queue,
    } = buffers;
    let ExtractedAssets {
        removed,
        modified,
        added,
        extracted,
    } = &mut *changes;
    for id in removed.iter() {
        streams.indices.remove(id);
    }
    if limit.max_bytes.is_some() {
        streams.indices.clear();
        return;
    }
    extracted.retain(|(id, mesh)| {
        let Some(surface) = Surface::read(mesh) else {
            streams.indices.remove(id);
            return true;
        };
        if !streams.unchanged(*id, surface.indices)
            || !modified.contains(id)
            || removed.contains(id)
        {
            return true;
        }
        let (Some(gpu), Some(slice)) = (resident.get_mut(*id), allocator.mesh_vertex_slice(id))
        else {
            return true;
        };
        if gpu.has_morph_targets()
            || gpu.vertex_count as usize != surface.positions.len()
            || gpu.primitive_topology() != mesh.primitive_topology()
            || gpu.layout != mesh.get_mesh_vertex_buffer_layout(&mut layouts)
            || gpu.index_format() != mesh.indices().map(Into::into)
            || slice.range.len() != surface.positions.len()
            || gpu.layout.0.layout().array_stride != size_of::<Vertex>() as u64
        {
            return true;
        }

        surface.pack(&mut streams.vertices);
        // Resolve the range every frame. Any later growth copies the old slab
        // via a queue submit, which flushes these writes before the copy.
        let offset = u64::from(slice.range.start) * size_of::<Vertex>() as u64;
        queue.write_buffer(
            slice.buffer,
            offset,
            bytemuck::cast_slice(&streams.vertices),
        );
        gpu.aabb_center = mesh
            .get_aabb()
            .map_or(Vec3::ZERO, |aabb| aabb.center.into());
        // Bevy frees both added and modified IDs, including re-extractions.
        modified.remove(id);
        added.remove(id);
        if let Some(clock) = clock.as_deref_mut() {
            clock.record_in_place(surface.indices.len());
        }
        false
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::Indices;

    fn panel() -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![[1., 2., 3.], [4., 5., 6.], [7., 8., 9.]],
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; 3])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.3, 0.2, 0.4, 0.5]; 3])
            .with_inserted_attribute(REST_POSITION, vec![[1., -1., 0.]; 3])
            .with_inserted_indices(Indices::U16(vec![0, 1, 2]))
    }

    #[test]
    fn packed_deformation_preserves_bevy_layout_color_and_rest_coordinates() {
        let mut mesh = panel();
        let mut scratch = vec![[0.; 13]; 9];
        for offset in [0., 1., -0.5] {
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![[1., 2., offset], [4., 5., 6.], [7., 8., 9.]],
            );
            Surface::read(&mesh).unwrap().pack(&mut scratch);
            assert_eq!(
                bytemuck::cast_slice::<_, u8>(&scratch),
                mesh.create_packed_vertex_buffer_data()
            );
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 0.]; 3]);
        assert!(Surface::read(&mesh).is_none());
        mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0., 0., 1.]; 2]);
        assert!(Surface::read(&mesh).is_none());
        assert!(Surface::read(&Mesh::from(Cuboid::default())).is_none());
    }

    #[test]
    fn index_reordering_and_replacement_require_fresh_uploads() {
        let mut streams = Streams::default();
        let mut mesh = panel();
        let id = AssetId::default();
        let mut check = |mesh: &Mesh| streams.unchanged(id, Surface::read(mesh).unwrap().indices);
        assert!(!check(&mesh));
        assert!(check(&mesh));
        mesh.insert_indices(Indices::U16(vec![2, 1, 0]));
        assert!(!check(&mesh));
        assert!(check(&mesh));
        mesh.insert_indices(Indices::U32(vec![2, 1, 0]));
        assert!(!check(&mesh));
        mesh.remove_indices();
        assert!(Surface::read(&mesh).is_none());
    }
}
