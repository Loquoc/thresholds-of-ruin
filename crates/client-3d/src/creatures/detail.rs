//! Distance detail for immutable, rigid surfaces on live creature rigs.
//! Fitting, picking, animation and joint placement always use the authored model.
pub(super) mod rigid;
use super::{BodySurface, Rig};
use bevy::{
    asset::{AssetId, RenderAssetUsages},
    camera::primitives::Aabb,
    mesh::{
        skinning::SkinnedMesh, AttributeQuantization, PrimitiveTopology, VertexAttributeValues,
    },
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use std::sync::{Arc, Weak};

const BUDGET: usize = 32 * 1024 * 1024;
const CELL: f32 = 0.026;
const MIN_TRIANGLES: usize = 4096;

#[derive(Default)]
struct Cluster {
    position: Vec3,
    normal: Vec3,
    color: Vec4,
    count: f32,
}

struct Reduced {
    mesh: Mesh,
    full_triangles: usize,
    triangles: usize,
    bytes: usize,
}

/// Pack only final render copies. The worker keeps full precision for
/// fitting and simplification. Half-float colors preserve dark gradients
/// and bright pigments outside the normalized range.
pub(super) fn pack_shading(mesh: &mut Mesh) {
    if mesh.asset_usage != RenderAssetUsages::RENDER_WORLD {
        return;
    }
    if matches!(
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        Some(VertexAttributeValues::Float32x3(_))
    ) {
        mesh.compress_normals().expect("float3 normals");
    }
    if matches!(
        mesh.attribute(Mesh::ATTRIBUTE_COLOR),
        Some(VertexAttributeValues::Float32x4(_))
    ) {
        mesh.quantize_colors(AttributeQuantization::Float16)
            .expect("float4 pigments");
    }
}

/// Collapse coincident grid cells within a single material. Average in the
/// source's linear color space. The original index order preserves winding.
fn simplify(mesh: &Mesh) -> Option<Reduced> {
    let source = mesh.indices()?;
    let full_triangles = source.len() / 3;
    if full_triangles < MIN_TRIANGLES
        || mesh.primitive_topology() != PrimitiveTopology::TriangleList
        || mesh.attributes().count() != 3
    {
        return None;
    }
    let VertexAttributeValues::Float32x3(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?
    else {
        return None;
    };
    let VertexAttributeValues::Float32x3(normals) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)? else {
        return None;
    };
    let VertexAttributeValues::Float32x4(colors) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)? else {
        return None;
    };
    let mut cells = HashMap::with_capacity(positions.len() / 8);
    let mut clusters = Vec::<Cluster>::new();
    let mut remap = Vec::with_capacity(positions.len());
    for ((&p, &n), &c) in positions.iter().zip(normals).zip(colors) {
        if c[3] != 1.0 {
            return None;
        }
        let p = Vec3::from_array(p);
        let key = (p / CELL).round().as_ivec3();
        let index = *cells.entry(key).or_insert_with(|| {
            clusters.push(Cluster::default());
            clusters.len() - 1
        });
        let bin = &mut clusters[index];
        bin.position += p;
        bin.normal += Vec3::from_array(n);
        bin.color += Vec4::from_array(c);
        bin.count += 1.0;
        remap.push(index as u32);
    }
    // Reject low-yield candidates before allocating the output buffers.
    if clusters.len() * 3 > positions.len() {
        return None;
    }
    let mut indices = Vec::with_capacity(clusters.len() * 6);
    let mut corners = source.iter().map(|i| remap[i]);
    while let (Some(a), Some(b), Some(c)) = (corners.next(), corners.next(), corners.next()) {
        if a != b && b != c && c != a {
            indices.extend([a, b, c]);
        }
    }
    let triangles = indices.len() / 3;
    if triangles == 0 || triangles * 3 > full_triangles {
        return None;
    }
    let mut positions = Vec::with_capacity(clusters.len());
    let mut normals = Vec::with_capacity(clusters.len());
    let mut colors = Vec::with_capacity(clusters.len());
    for bin in clusters {
        positions.push((bin.position / bin.count).to_array());
        normals.push(bin.normal.normalize_or(Vec3::Y).to_array());
        colors.push((bin.color / bin.count).to_array());
    }
    let indices = crate::props::compact_indices(indices, positions.len());
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(indices);
    pack_shading(&mut mesh);
    let bytes = mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes()?.len();
    Some(Reduced {
        mesh,
        full_triangles,
        triangles,
        bytes,
    })
}

pub(super) struct Candidate {
    source: AssetId<Mesh>,
    nodes: Vec<Entity>,
    geometry: Geometry,
}

enum Geometry {
    New(Box<Reduced>),
    Shared(Arc<Pair>),
}

impl Candidate {
    pub(super) fn shared_source(&self) -> Option<AssetId<Mesh>> {
        matches!(self.geometry, Geometry::Shared(_)).then_some(self.source)
    }

    fn full_triangles(&self) -> usize {
        match &self.geometry {
            Geometry::New(reduced) => reduced.full_triangles,
            Geometry::Shared(pair) => pair.full_triangles,
        }
    }
}

/// Indexed by generational IDs in one worker's asset collection. The worker
/// cannot keep a retired rig alive. Only a job actually using a pair pins
/// its full and reduced handles through installation.
#[derive(Default)]
pub(super) struct Sources(HashMap<AssetId<Mesh>, Weak<Pair>>);

/// Run inside the existing generation job, before renderer extraction.
pub(super) fn prepare(
    world: &mut World,
    meshes: &Assets<Mesh>,
    sources: &mut Sources,
    models: &[(String, crate::props::Model)],
) -> Vec<Candidate> {
    let cached: HashSet<_> = models
        .iter()
        .flat_map(|(_, model)| model.parts.iter().map(|part| part.mesh.id()))
        .collect();
    let mut nodes = HashMap::<_, Vec<Entity>>::new();
    let mut rigid = world.query_filtered::<(Entity, &Mesh3d), (
        With<BodySurface>,
        With<Aabb>,
        Without<SkinnedMesh>,
        Without<crate::picking::LooseBounds>,
        Without<bevy::light::NotShadowCaster>,
    )>();
    for (entity, mesh) in rigid.iter(world) {
        if cached.contains(&mesh.0.id()) {
            nodes.entry(mesh.0.id()).or_default().push(entity);
        }
    }
    sources
        .0
        .retain(|id, pair| pair.strong_count() > 0 && meshes.contains(*id));
    let mut candidates: Vec<_> = nodes
        .into_iter()
        .filter_map(|(source, nodes)| {
            let geometry = match sources.0.get(&source).and_then(Weak::upgrade) {
                Some(pair) => Geometry::Shared(pair),
                None => Geometry::New(Box::new(simplify(meshes.get(source)?)?)),
            };
            Some(Candidate {
                source,
                nodes,
                geometry,
            })
        })
        .collect();
    candidates.sort_unstable_by_key(|c| std::cmp::Reverse(c.full_triangles()));
    candidates
}

struct Pair {
    full: Handle<Mesh>,
    far: Handle<Mesh>,
    full_triangles: usize,
    triangles: usize,
    bytes: usize,
}

/// Only the rigs hold strong references. A retired rig cannot pin either
/// mesh in the renderer or keep the original alive in the model cache.
#[derive(Resource, Default)]
struct Registry(HashMap<AssetId<Mesh>, Weak<Pair>>);

#[derive(Default)]
pub(crate) struct Levels {
    parts: Vec<(Entity, Arc<Pair>)>,
    distant: bool,
}

impl Levels {
    pub(super) fn install(
        &mut self,
        world: &mut World,
        candidates: Vec<Candidate>,
        sources: &mut Sources,
        entities: &std::collections::HashMap<Entity, Entity>,
        meshes: &std::collections::HashMap<AssetId<Mesh>, Handle<Mesh>>,
    ) {
        if candidates.is_empty() {
            return;
        }
        world.init_resource::<Registry>();
        world.resource_scope(|world, mut registry: Mut<Registry>| {
            let mut remaining = BUDGET;
            registry.0.retain(|_, weak| {
                if let Some(pair) = weak.upgrade() {
                    remaining -= pair.bytes;
                    true
                } else {
                    false
                }
            });
            for Candidate {
                source,
                nodes,
                geometry,
            } in candidates
            {
                let full = &meshes[&source];
                let pair = match geometry {
                    Geometry::Shared(pair) => {
                        debug_assert_eq!(pair.full.id(), full.id());
                        pair
                    }
                    Geometry::New(reduced) => {
                        if let Some(pair) = registry.0.get(&full.id()).and_then(Weak::upgrade) {
                            pair
                        } else {
                            if reduced.bytes > remaining {
                                continue;
                            }
                            remaining -= reduced.bytes;
                            let pair = Arc::new(Pair {
                                full: full.clone(),
                                far: world.resource_mut::<Assets<Mesh>>().add(reduced.mesh),
                                full_triangles: reduced.full_triangles,
                                triangles: reduced.triangles,
                                bytes: reduced.bytes,
                            });
                            registry.0.insert(full.id(), Arc::downgrade(&pair));
                            pair
                        }
                    }
                };
                sources.0.insert(source, Arc::downgrade(&pair));
                self.parts.extend(
                    nodes
                        .into_iter()
                        .map(|node| (entities[&node], pair.clone())),
                );
            }
        });
    }

    pub(crate) fn distant(&self) -> bool {
        self.distant
    }

    pub(super) fn select(&mut self, pixels_per_unit: f32, meshes: &mut Query<&mut Mesh3d>) {
        // A gap between thresholds prevents oscillation during small camera motions.
        let far = pixels_per_unit * CELL < if self.distant { 1.6 } else { 1.25 };
        if far == self.distant {
            return;
        }
        for (entity, pair) in &self.parts {
            if let Ok(mut mesh) = meshes.get_mut(*entity) {
                let (expected, next) = if far {
                    (&pair.full, &pair.far)
                } else {
                    (&pair.far, &pair.full)
                };
                if mesh.0 == *expected {
                    mesh.0 = next.clone();
                }
            }
        }
        self.distant = far;
    }
}

pub(crate) fn update(
    view: Query<(&Camera, &GlobalTransform), crate::portrait::ExplorationCamera>,
    portrait: Option<Res<crate::portrait::Portrait>>,
    mut actors: Query<(Entity, &mut Rig, &Transform, &crate::ActorBody), Without<super::Parked>>,
    mut meshes: Query<&mut Mesh3d>,
) {
    let projection = view.single().ok().and_then(|(camera, eye)| {
        let height = camera.physical_viewport_size()?.y as f32;
        let focal = height * camera.clip_from_view().y_axis.y.abs() * 0.5;
        (camera.is_active && focal > 0.0).then_some((eye, focal))
    });
    let owner = portrait.and_then(|p| p.owner);
    for (id, mut rig, transform, body) in &mut actors {
        if rig.detail.parts.is_empty() {
            continue;
        }
        let mut pixels = f32::INFINITY;
        if !body.own && Some(id) != owner {
            if let Some((eye, focal)) = projection {
                let center = transform.translation + Vec3::Y * (body.height * 0.5);
                let depth = (center - eye.translation()).dot(*eye.forward());
                if depth > 0.0 {
                    pixels = focal * rig.scale / depth;
                }
            }
        }
        rig.detail.select(pixels, &mut meshes);
    }
}

/// Last frame's visible eligible parts. Count actual selected handles, not
/// projected savings or total draws across shadow and depth passes.
pub(crate) fn report(
    rigs: &Query<&Rig>,
    meshes: &Query<&Mesh3d>,
    visible: &[Entity],
) -> serde_json::Value {
    let visible: HashSet<_> = visible.iter().copied().collect();
    let mut seen = HashSet::new();
    let (mut bytes, mut full, mut selected, mut reduced) = (0, 0, 0, 0);
    for rig in rigs {
        for (entity, pair) in &rig.detail.parts {
            if seen.insert(pair.far.id()) {
                bytes += pair.bytes;
            }
            if !visible.contains(entity) {
                continue;
            }
            let Ok(mesh) = meshes.get(*entity) else {
                continue;
            };
            if mesh.0 == pair.far {
                reduced += 1;
                selected += pair.triangles;
            } else if mesh.0 == pair.full {
                selected += pair.full_triangles;
            } else {
                continue;
            }
            full += pair.full_triangles;
        }
    }
    serde_json::json!({"resident_bytes":bytes, "full_triangles":full, "selected_triangles":selected, "reduced_parts":reduced})
}

#[cfg(test)]
mod tests;
