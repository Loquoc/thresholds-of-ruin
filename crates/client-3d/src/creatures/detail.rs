//! Distance detail for rigid and soft body surfaces on live creature rigs.
//! Fitting, picking, animation and joint placement always use the authored model.
mod merge;
pub(super) mod rigid;
use super::{BodySurface, Rig};
use bevy::{
    asset::{AssetId, RenderAssetUsages},
    camera::{primitives::Aabb, visibility::VisibilityClass},
    math::DVec3,
    mesh::{
        skinning::SkinnedMesh, AttributeQuantization, PrimitiveTopology, VertexAttributeValues,
    },
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use std::sync::{Arc, Weak};

const BUDGET: usize = 32 * 1024 * 1024;
// Windows batches include a joint palette per vertex. Reserve 20 MiB
// for distant rigs so the last arrivals in a crowd can reduce too.
const MID_BUDGET: usize = if cfg!(windows) {
    12 * 1024 * 1024
} else {
    BUDGET / 2
};
#[derive(Clone, Copy)]
struct Grid {
    cell: f32,
    min_reduction: usize,
    min_triangles: usize,
    guard_islands: bool,
}

// At intermediate distances, halving the geometry is preferable to
// falling back to the full model. Keep the stricter far-grid budget.
const MID_GRID: Grid = Grid {
    cell: 0.011,
    guard_islands: false,
    min_reduction: 2,
    min_triangles: MIN_TRIANGLES,
};
// The widest intermediate spacing accepted on compact devices. Keep
// deforming meshes on the finer grid and check small rigid features.
const COMPACT_BODY_GRID: Grid = Grid {
    cell: 0.016,
    ..MID_GRID
};
const FAR_GRID: Grid = Grid {
    cell: 0.026,
    guard_islands: false,
    min_reduction: 3,
    min_triangles: MIN_TRIANGLES,
};
const MIN_TRIANGLES: usize = 4096;

// Compact rigid parts can share the far spacing, but sparse limbs rarely
// reach a threefold reduction. Check for detached features before accepting.
const COMPACT_FAR_GRID: Grid = Grid {
    cell: FAR_GRID.cell,
    min_triangles: 768,
    min_reduction: 2,
    guard_islands: true,
};

fn far_grid(mesh: &Mesh, compact: bool) -> Grid {
    if compact && mesh.attributes().count() == 3 {
        COMPACT_FAR_GRID
    } else {
        FAR_GRID
    }
}

#[derive(Default)]
struct Cluster {
    position: DVec3,
    // A source point is a witness for the original quantized cell.
    reference: Vec3,
    normal: Vec3,
    color: Vec4,
    count: f32,
}

impl Cluster {
    fn representative(&self, cell: f32) -> Vec3 {
        // Accumulating position in single precision can move the average of
        // repeated half-cell coordinates into an adjacent cell. Accumulate
        // in double precision, then retain a source coordinate if even the
        // final rounded average does not quantize to its original cell.
        let mean = (self.position / f64::from(self.count)).as_vec3();
        let same = (mean / cell)
            .round()
            .as_ivec3()
            .cmpeq((self.reference / cell).round().as_ivec3());
        Vec3::select(same, mean, self.reference)
    }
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
pub(crate) fn pack_shading(mesh: &mut Mesh) {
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

// props::skin uses one common frame and up to three translation-only
// offsets. Each vertex has the same four joint slots, including padding.
// Averaging their weights therefore preserves the mean posed position.
// Other skins (cloth, rigid batches) cannot use this reduction.
fn soft_weights(mesh: &Mesh, vertices: usize) -> Option<&[[f32; 4]]> {
    let VertexAttributeValues::Uint16x4(ids) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)? else {
        return None;
    };
    let VertexAttributeValues::Float32x4(weights) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)?
    else {
        return None;
    };
    (ids.len() == vertices && weights.len() == vertices && ids.iter().all(|&id| id == [0, 1, 2, 3]))
        .then_some(weights.as_slice())
}

/// Temporary, unpacked meshes for one generation job. The batch pass
/// needs to inspect each limb before it knows which groups can be joined.
/// Keep rejected reductions too, so standalone parts never retry them.
#[derive(Default)]
pub(super) struct Clustering {
    compact: bool,
    parts: HashMap<AssetId<Mesh>, Option<Box<Clustered>>>,
}

struct Clustered {
    far: Mesh,
    mid: Option<Mesh>,
}

impl Clustering {
    pub(super) fn new(compact: bool) -> Self {
        Self {
            compact,
            ..default()
        }
    }

    fn for_batch(&mut self, id: AssetId<Mesh>, mesh: &Mesh) -> Option<&Clustered> {
        self.parts
            .entry(id)
            .and_modify(|_| Self::report_reuse(mesh))
            .or_insert_with(|| clustered_levels(mesh, self.compact).map(Box::new))
            .as_deref()
    }

    fn standalone(&mut self, id: AssetId<Mesh>, mesh: &Mesh) -> Option<Clustered> {
        if let Some(result) = self.parts.remove(&id) {
            Self::report_reuse(mesh);
            result.map(|levels| *levels)
        } else {
            clustered_levels(mesh, self.compact)
        }
    }

    fn report_reuse(mesh: &Mesh) {
        if crate::props::profile_builds() {
            eprintln!(
                "3d_cluster_reuse triangles={}",
                mesh.indices().unwrap().len() / 3
            );
        }
    }
}

/// How far compact levels may stray where a surface is plain. At a small
/// device's usual zoom both stay under half a drawn pixel.
const COMPACT_FAR_MERGE: f32 = 0.01;
const COMPACT_MID_MERGE: f32 = 0.004;
/// Welds what is finer than the merge needs, and little else: a wider cell
/// would average a collar into the neck under it.
const MERGE_GRID: Grid = Grid {
    cell: 0.006,
    min_reduction: 1,
    min_triangles: 2048,
    guard_islands: false,
};
/// Cloth keeps every vertex, but draws fewer triangles between them.
const COMPACT_CLOTH_REACH: f32 = 0.05;
/// Below this a part costs more to draw than its triangles do.
const MERGE_TRIANGLES: usize = 256;

/// Loose parts below this are left whole: each lighter copy takes memory.
const COMPACT_PART_TRIANGLES: usize = 1024;

fn clustered_levels(mesh: &Mesh, compact: bool) -> Option<Clustered> {
    if !compact {
        return grid_levels(mesh, false);
    }
    let full = mesh.indices()?.len() / 3;
    if full < MERGE_TRIANGLES {
        return None;
    }
    let started = std::time::Instant::now();
    let base = clustered_mesh(mesh, MERGE_GRID);
    let base = base.as_ref().unwrap_or(mesh);
    let [mid, far] = merge::levels(base, [COMPACT_MID_MERGE, COMPACT_FAR_MERGE])?;
    // A copy that saves less than half is not worth its memory.
    let far = far.filter(|far| far.indices().unwrap().len() * 2 <= full * 3)?;
    let far_indices = far.indices()?.len();
    if crate::props::profile_builds() {
        eprintln!(
            "3d_merge triangles={full} base={} far={} mid={} ms={:.2}",
            base.indices()?.len() / 3,
            far_indices / 3,
            mid.as_ref().map_or(0, |m| m.indices().unwrap().len() / 3),
            started.elapsed().as_secs_f32() * 1000.0
        );
    }
    Some(Clustered {
        mid: mid.filter(|m| m.indices().unwrap().len() > far_indices),
        far,
    })
}

/// Reduce each joint in its original space before any joining or packing.
/// Both grids sample the source. The far pass estimates whether the
/// intermediate grid can be widened without losing dense features.
fn grid_levels(mesh: &Mesh, compact: bool) -> Option<Clustered> {
    let far_policy = far_grid(mesh, compact);
    let far = clustered_mesh(mesh, far_policy)?;
    let full_triangles = mesh.indices()?.len() / 3;
    let far_indices = far.indices()?.len();
    let compact_rigid = compact && mesh.attributes().count() == 3;
    let mid = if compact_rigid && full_triangles >= 16_384 && far_indices / 3 > full_triangles / 10
    {
        clustered_mesh(mesh, COMPACT_BODY_GRID)
    } else if compact_rigid {
        // Prefer the finer grid. A small or sparsely sampled limb that
        // misses the 2:1 target might otherwise jump straight to full detail.
        // Both attempts must keep the same islands protected at far zoom.
        let fine = Grid {
            cell: MID_GRID.cell,
            ..far_policy
        };
        clustered_mesh(mesh, fine).or_else(|| {
            clustered_mesh(
                mesh,
                Grid {
                    cell: COMPACT_BODY_GRID.cell,
                    ..far_policy
                },
            )
        })
    } else {
        clustered_mesh(mesh, MID_GRID)
    }
    .filter(|m| m.indices().unwrap().len() > far_indices);
    Some(Clustered { far, mid })
}

#[cfg(test)]
fn simplify(mesh: &Mesh, grid: Grid) -> Option<Reduced> {
    let reduced = clustered_mesh(mesh, grid)?;
    Some(Reduced::new(reduced, mesh.indices()?.len() / 3))
}

// A thin section can collapse to a line of cells with no drawable faces.
// Keep the source if any such cell has no surviving neighbor. The grid is
// already available, so this needs neither a second mesh nor a spatial tree.
fn lost_island(cells: &HashMap<IVec3, usize>, compact: &[u32]) -> bool {
    cells.iter().any(|(&key, &index)| {
        if compact[index] != u32::MAX {
            return false;
        }
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    if cells
                        .get(&(key + IVec3::new(x, y, z)))
                        .is_some_and(|&i| compact[i] != u32::MAX)
                    {
                        return false;
                    }
                }
            }
        }
        true
    })
}

fn clustered_mesh(mesh: &Mesh, grid: Grid) -> Option<Mesh> {
    let source = mesh.indices()?;
    let full_triangles = source.len() / 3;
    if full_triangles < grid.min_triangles
        || mesh.primitive_topology() != PrimitiveTopology::TriangleList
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
    let weights = match mesh.attributes().count() {
        3 => None,
        5 => Some(soft_weights(mesh, positions.len())?),
        _ => return None,
    };
    let mut cells = HashMap::with_capacity(positions.len() / 8);
    let mut clusters = Vec::<Cluster>::new();
    let mut remap = Vec::with_capacity(positions.len());
    for ((&p, &n), &c) in positions.iter().zip(normals).zip(colors) {
        // Above one is a solid's contact shade; below it is seen through.
        if c[3] < 1.0 {
            return None;
        }
        let p = Vec3::from_array(p);
        let key = (p / grid.cell).round().as_ivec3();
        let index = *cells.entry(key).or_insert_with(|| {
            clusters.push(Cluster {
                reference: p,
                ..default()
            });
            clusters.len() - 1
        });
        // A finer grid can exceed the savings threshold early. No later
        // vertex can reduce the number of occupied cells.
        if clusters.len() * grid.min_reduction > positions.len() {
            return None;
        }
        let bin = &mut clusters[index];
        bin.position += p.as_dvec3();
        bin.normal += Vec3::from_array(n);
        bin.color += Vec4::from_array(c);
        bin.count += 1.0;
        remap.push(index as u32);
    }
    let blends = weights.map(|weights| {
        let mut sums = vec![Vec4::ZERO; clusters.len()];
        for (&index, &w) in remap.iter().zip(weights) {
            sums[index as usize] += Vec4::from_array(w);
        }
        sums
    });
    let mut reduced_weights = Vec::new();
    // Count only faces that reach the renderer. Clustered layers can
    // land on the same three cells. Rotate only the lookup key, so we
    // preserve the first face verbatim and keep reversed faces distinct.
    let mut seen = HashSet::with_capacity(clusters.len() * 2);
    let mut indices = Vec::with_capacity(clusters.len() * 6);
    let mut compact = vec![u32::MAX; clusters.len()];
    let mut positions = Vec::with_capacity(clusters.len());
    let mut normals = Vec::with_capacity(clusters.len());
    let mut colors = Vec::with_capacity(clusters.len());
    let mut corners = source.iter().map(|i| remap[i]);
    while let (Some(a), Some(b), Some(c)) = (corners.next(), corners.next(), corners.next()) {
        if a == b || b == c || c == a {
            continue;
        }
        let key = if b < a && b < c {
            [b, c, a]
        } else if c < a && c < b {
            [c, a, b]
        } else {
            [a, b, c]
        };
        if !seen.insert(key) {
            continue;
        }
        if seen.len() * grid.min_reduction > full_triangles {
            return None;
        }
        // Emit vertices in draw order, skipping cells used only by
        // degenerate triangles. All attributes share the same remap.
        for index in [a, b, c] {
            let slot = &mut compact[index as usize];
            if *slot == u32::MAX {
                *slot = positions.len() as u32;
                let bin = &clusters[index as usize];
                positions.push(bin.representative(grid.cell).to_array());
                normals.push(bin.normal.normalize_or(Vec3::Y).to_array());
                colors.push((bin.color / bin.count).to_array());
                if let Some(sums) = &blends {
                    let sum = sums[index as usize];
                    let total = sum.element_sum();
                    if !total.is_finite() || total <= 0. {
                        return None;
                    }
                    reduced_weights.push((sum / total).to_array());
                }
            }
            indices.push(*slot);
        }
    }
    let triangles = indices.len() / 3;
    // Avoid replacing small ornaments with just a handful of triangles.
    if triangles == 0 || (grid.guard_islands && (triangles < 32 || lost_island(&cells, &compact))) {
        return None;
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
    if weights.is_some() {
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(vec![[0, 1, 2, 3]; reduced_weights.len()]),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, reduced_weights);
    }
    Some(mesh)
}

impl Reduced {
    fn new(mut mesh: Mesh, full_triangles: usize) -> Self {
        pack_shading(&mut mesh);
        let triangles = mesh.indices().expect("indexed reduction").len() / 3;
        let bytes = mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().unwrap().len();
        Self {
            mesh,
            full_triangles,
            triangles,
            bytes,
        }
    }
}

pub(super) struct Candidate {
    source: AssetId<Mesh>,
    nodes: Vec<Entity>,
    geometry: Geometry,
    batch: Option<rigid::Key>,
    /// The limbs that a joined figure stands in for, or none.
    limbs: Vec<Entity>,
}

struct Reductions {
    far: Reduced,
    mid: Option<Reduced>,
}

enum Geometry {
    // Single-level batches have no reductions to register or select.
    Fixed(Option<Arc<Handle<Mesh>>>),
    New(Box<Reductions>),
    Shared(Arc<Variants>),
}

impl Candidate {
    pub(super) fn shared_source(&self) -> Option<AssetId<Mesh>> {
        matches!(
            self.geometry,
            Geometry::Shared(_) | Geometry::Fixed(Some(_))
        )
        .then_some(self.source)
    }

    // The worker reserves a local ID for a shared batch without ever
    // materializing its mesh. The job pins the render handle until install.
    pub(super) fn shared_batch(&self) -> Option<(AssetId<Mesh>, Handle<Mesh>)> {
        match &self.geometry {
            Geometry::Fixed(Some(handle)) => Some((self.source, handle.as_ref().clone())),
            Geometry::Shared(variants) if self.batch.is_some() => {
                Some((self.source, variants.full.clone()))
            }
            _ => None,
        }
    }

    fn full_triangles(&self) -> usize {
        match &self.geometry {
            Geometry::Fixed(_) => 0,
            Geometry::New(reduced) => reduced.far.full_triangles,
            Geometry::Shared(variants) => variants.full_triangles,
        }
    }
}

/// Indexed by generational IDs in one worker's asset collection. The worker
/// cannot keep a retired rig alive. Only a job actually using the variants pins
/// the full and reduced handles through installation.
#[derive(Default)]
pub(super) struct Sources {
    parts: HashMap<AssetId<Mesh>, Weak<Variants>>,
    pub(super) batches: rigid::Cache,
}

/// Shorten the triangle lists of cloth that belongs to one rig alone. `shared`
/// meshes serve several rigs and stay as they are.
pub(super) fn thin_cloth(
    world: &World,
    meshes: &mut Assets<Mesh>,
    rig: &Rig,
    shared: &HashSet<AssetId<Mesh>>,
) {
    let mut waiting: Vec<_> = rig
        .drape_roots()
        .filter(|(_, kind)| *kind == "drapes")
        .map(|(entity, _)| entity)
        .collect();
    let mut seen = HashSet::new();
    while let Some(entity) = waiting.pop() {
        if let Some(children) = world.get::<Children>(entity) {
            waiting.extend(children.iter());
        }
        let Some(id) = world.get::<Mesh3d>(entity).map(|mesh| mesh.0.id()) else {
            continue;
        };
        if shared.contains(&id) || !seen.insert(id) {
            continue;
        }
        let thin = meshes
            .get(id)
            .and_then(|mesh| merge::thinned(mesh, COMPACT_FAR_MERGE, COMPACT_CLOTH_REACH));
        if let (Some(indices), Some(mut mesh)) = (thin, meshes.get_mut(id)) {
            mesh.insert_indices(indices);
        }
    }
}

/// Run inside the existing generation job, before renderer extraction.
pub(super) fn prepare(
    world: &mut World,
    meshes: &Assets<Mesh>,
    sources: &mut Sources,
    models: &[(String, crate::props::Model)],
    mut clustering: Clustering,
) -> Vec<Candidate> {
    let cached: HashMap<_, _> = models
        .iter()
        .flat_map(|(_, model)| {
            model
                .parts
                .iter()
                .map(|part| (part.mesh.id(), part.skinned))
        })
        .collect();
    let mut nodes = HashMap::<_, Vec<Entity>>::new();
    // Unlike rigid batching, this only swaps mesh handles on existing
    // entities. Shadowless bodies keep their material and draw order.
    // Compact devices also simplify hands, rags and leaves, which no body
    // batch holds.
    let mut surfaces = world
        .query_filtered::<(Entity, &Mesh3d, Option<&SkinnedMesh>, Has<BodySurface>), (
            With<Aabb>,
            Without<rigid::Joined>,
            Without<bevy::camera::visibility::DynamicSkinnedMeshBounds>,
            Without<crate::picking::LooseBounds>,
        )>();
    for (entity, mesh, skin, body) in surfaces.iter(world) {
        let dense = || {
            let indices = meshes.get(&mesh.0).and_then(|mesh| mesh.indices());
            indices.is_some_and(|i| i.len() / 3 >= COMPACT_PART_TRIANGLES)
        };
        if !body && !(clustering.compact && skin.is_none() && dense()) {
            continue;
        }
        // Only cached ModelParts carry the fixed soft-body palette.
        if cached.get(&mesh.0.id()) == Some(&skin.is_some())
            && skin.is_none_or(|skin| skin.joints.len() == 4)
        {
            nodes.entry(mesh.0.id()).or_default().push(entity);
        }
    }
    sources
        .parts
        .retain(|id, variants| variants.strong_count() > 0 && meshes.contains(*id));
    let mut candidates: Vec<_> = nodes
        .into_iter()
        .filter_map(|(source, nodes)| {
            let geometry = match sources.parts.get(&source).and_then(Weak::upgrade) {
                Some(variants) => Geometry::Shared(variants),
                None => {
                    let mesh = meshes.get(source)?;
                    let Clustered { far, mid } = clustering.standalone(source, mesh)?;
                    let full = mesh.indices()?.len() / 3;
                    let far = Reduced::new(far, full);
                    let mid = mid.map(|mesh| Reduced::new(mesh, full));
                    Geometry::New(Box::new(Reductions { far, mid }))
                }
            };
            Some(Candidate {
                source,
                nodes,
                geometry,
                batch: None,
                limbs: Vec::new(),
            })
        })
        .collect();
    candidates.sort_unstable_by_key(|c| std::cmp::Reverse(c.full_triangles()));
    candidates
}

struct RenderMesh {
    handle: Handle<Mesh>,
    triangles: usize,
    bytes: usize,
}

impl RenderMesh {
    fn install(meshes: &mut Assets<Mesh>, reduced: Reduced) -> Self {
        Self {
            handle: meshes.add(reduced.mesh),
            triangles: reduced.triangles,
            bytes: reduced.bytes,
        }
    }
}

struct Variants {
    small_mid: bool,
    full: Handle<Mesh>,
    full_triangles: usize,
    mid: Option<RenderMesh>,
    far: RenderMesh,
}

impl Variants {
    fn bytes(&self) -> usize {
        self.far.bytes + self.mid.as_ref().map_or(0, |m| m.bytes)
    }

    fn handle(&self, level: Level) -> &Handle<Mesh> {
        match level {
            Level::Full => &self.full,
            Level::NearMid if self.small_mid => &self.full,
            Level::Mid | Level::NearMid => self.mid.as_ref().map_or(&self.full, |m| &m.handle),
            Level::Far => &self.far.handle,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Level {
    #[default]
    Full,
    // Use intermediate meshes only on large surfaces.
    NearMid,
    Mid,
    Far,
}

impl Level {
    // The compact player's finest replacement is the intermediate mesh.
    // Measure its widest cell against the actual viewport, ignoring the
    // NPC scale bias. Zooming out never selects a far mesh for the player.
    fn player(self, pixels: f32) -> Self {
        let threshold = if self == Self::Full { 1.25 } else { 1.6 };
        if pixels * COMPACT_BODY_GRID.cell < threshold {
            Self::Mid
        } else {
            Self::Full
        }
    }

    fn select(self, pixels: f32) -> Self {
        // Apply hysteresis to each boundary independently. A zoom or
        // portrait change can cross both boundaries in one frame.
        if pixels * FAR_GRID.cell < if self == Self::Far { 1.6 } else { 1.25 } {
            Self::Far
        } else if pixels * MID_GRID.cell >= if self == Self::Full { 1.25 } else { 1.6 } {
            Self::Full
        } else {
            // Silhouette details get a tighter limit than large surfaces.
            let small_limit = if matches!(self, Self::Mid | Self::Far) {
                1.4
            } else {
                1.25
            };
            if pixels * COMPACT_BODY_GRID.cell < small_limit {
                Self::Mid
            } else {
                Self::NearMid
            }
        }
    }
}

/// Only the rigs hold strong references. A retired rig cannot pin either
/// mesh in the renderer or keep the original alive in the model cache.
#[derive(Resource, Default)]
struct Registry(HashMap<AssetId<Mesh>, Weak<Variants>>);

#[derive(Default)]
pub(crate) struct Levels {
    // Hold only while a wearer is live. These never enter the per-frame LOD loop.
    fixed: Vec<Arc<Handle<Mesh>>>,
    parts: Vec<(Entity, Arc<Variants>)>,
    level: Level,
    figures: Vec<Figure>,
    /// Whether the joined figures are drawn now, and not their limbs.
    joined: bool,
}

/// A joined mesh and the limbs that draw themselves in its place up close.
struct Figure {
    node: Entity,
    variants: Arc<Variants>,
    limbs: Vec<(Entity, Handle<Mesh>)>,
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
            let mut mid_remaining = MID_BUDGET;
            registry.0.retain(|_, weak| {
                if let Some(variants) = weak.upgrade() {
                    remaining -= variants.bytes();
                    mid_remaining -= variants.mid.as_ref().map_or(0, |m| m.bytes);
                    true
                } else {
                    false
                }
            });
            for Candidate {
                source,
                nodes,
                geometry,
                batch,
                limbs,
            } in candidates
            {
                // Rigs start close up. Without a mesh nothing draws a node.
                if !limbs.is_empty() {
                    for node in &nodes {
                        world
                            .entity_mut(entities[node])
                            .remove::<(Mesh3d, VisibilityClass)>();
                    }
                }
                let full = &meshes[&source];
                let variants = match geometry {
                    Geometry::Fixed(cached) => {
                        let mesh = cached.unwrap_or_else(|| Arc::new(full.clone()));
                        sources
                            .batches
                            .remember_fixed(batch.expect("rigid batch key"), &mesh);
                        self.fixed.push(mesh);
                        continue;
                    }
                    Geometry::Shared(variants) => {
                        debug_assert_eq!(variants.full.id(), full.id());
                        variants
                    }
                    Geometry::New(reduced) => {
                        if let Some(variants) = registry.0.get(&full.id()).and_then(Weak::upgrade) {
                            variants
                        } else {
                            let Reductions { far, mid } = *reduced;
                            if far.bytes > remaining {
                                continue;
                            }
                            remaining -= far.bytes;
                            let mut assets = world.resource_mut::<Assets<Mesh>>();
                            let mid =
                                mid.filter(|m| m.bytes <= remaining.min(mid_remaining))
                                    .map(|m| {
                                        remaining -= m.bytes;
                                        mid_remaining -= m.bytes;
                                        RenderMesh::install(&mut assets, m)
                                    });
                            let variants = Arc::new(Variants {
                                small_mid: batch
                                    .as_ref()
                                    .map_or(far.full_triangles < MIN_TRIANGLES, |key| {
                                        key.small_mid
                                    }),
                                full: full.clone(),
                                full_triangles: far.full_triangles,
                                far: RenderMesh::install(&mut assets, far),
                                mid,
                            });
                            registry.0.insert(full.id(), Arc::downgrade(&variants));
                            variants
                        }
                    }
                };
                if let Some(key) = batch {
                    sources.batches.remember(key, &variants);
                } else {
                    sources.parts.insert(source, Arc::downgrade(&variants));
                }
                if !limbs.is_empty() {
                    let drawn = |limb| {
                        let limb = entities[&limb];
                        let mesh = world.get::<Mesh3d>(limb).expect("drawn limb");
                        (limb, mesh.0.clone())
                    };
                    self.figures.push(Figure {
                        node: entities[&nodes[0]],
                        variants: variants.clone(),
                        limbs: limbs.into_iter().map(drawn).collect(),
                    });
                }
                self.parts.extend(
                    nodes
                        .into_iter()
                        .map(|node| (entities[&node], variants.clone())),
                );
            }
        });
    }

    pub(crate) fn distant(&self) -> bool {
        self.level == Level::Far
            || (self.level != Level::Full
                && (!self.figures.is_empty()
                    || self
                        .parts
                        .iter()
                        .any(|(_, v)| v.handle(self.level) != &v.full)))
    }

    pub(super) fn select(&mut self, pixels_per_unit: f32, meshes: &mut Query<&mut Mesh3d>) {
        self.apply(self.level.select(pixels_per_unit), meshes);
    }

    fn apply(&mut self, next: Level, meshes: &mut Query<&mut Mesh3d>) {
        if next == self.level {
            return;
        }
        for (entity, variants) in &self.parts {
            let expected = variants.handle(self.level);
            let replacement = variants.handle(next);
            if expected == replacement {
                continue;
            }
            if let Ok(mut mesh) = meshes.get_mut(*entity) {
                if mesh.0 == *expected {
                    mesh.0 = replacement.clone();
                }
            }
        }
        self.level = next;
    }

    /// Draw a joined figure or its limbs, as the level asks. A limb without a
    /// mesh still moves its joint and answers to the pointer.
    pub(super) fn dress(&mut self, commands: &mut Commands) {
        let joined = self.level != Level::Full;
        if self.joined == joined {
            return;
        }
        self.joined = joined;
        let mut show = |entity: Entity, mesh: Option<&Handle<Mesh>>| {
            let Ok(mut entity) = commands.get_entity(entity) else {
                return;
            };
            if let Some(mesh) = mesh {
                entity.try_insert(Mesh3d(mesh.clone()));
            } else {
                entity.try_remove::<(Mesh3d, VisibilityClass)>();
            }
        };
        for figure in &self.figures {
            let mesh = figure.variants.handle(self.level);
            show(figure.node, joined.then_some(mesh));
            for (limb, mesh) in &figure.limbs {
                show(*limb, (!joined).then_some(mesh));
            }
        }
    }
}

/// Project world lengths at an actor's center using the rendered viewport.
#[derive(Clone, Copy)]
pub(super) struct ScreenScale {
    eye: Vec3,
    forward: Vec3,
    focal: f32,
}

impl ScreenScale {
    pub(super) fn new((camera, eye): (&Camera, &GlobalTransform)) -> Option<Self> {
        let height = camera.physical_viewport_size()?.y as f32;
        let focal = height * camera.clip_from_view().y_axis.y.abs() * 0.5;
        (camera.is_active && focal > 0.0).then(|| Self {
            eye: eye.translation(),
            forward: *eye.forward(),
            focal,
        })
    }

    pub(super) fn pixels(self, center: Vec3, length: f32) -> f32 {
        let depth = (center - self.eye).dot(self.forward);
        if depth > 0.0 {
            self.focal * length / depth
        } else {
            f32::INFINITY
        }
    }
}

pub(crate) fn update(
    mut commands: Commands,
    view: Query<(&Camera, &GlobalTransform), crate::portrait::ExplorationCamera>,
    portrait: Option<Res<crate::portrait::Portrait>>,
    profile: Option<Res<crate::render_profile::RenderProfile>>,
    mut actors: Query<(Entity, &mut Rig, &Transform, &crate::ActorBody), Without<super::Parked>>,
    mut meshes: Query<&mut Mesh3d>,
) {
    let projection = view.single().ok().and_then(ScreenScale::new);
    let lod_scale = profile.as_deref().map_or(1.0, |p| p.lod_scale);
    let player_lod = profile.as_deref().and_then(|p| p.player_lod);
    let owner = portrait.and_then(|p| p.owner);
    for (id, mut rig, transform, body) in &mut actors {
        if rig.detail.parts.is_empty() {
            continue;
        }
        let mut pixels = f32::INFINITY;
        if Some(id) != owner {
            if let Some(view) = projection {
                let center = transform.translation + Vec3::Y * (body.height * 0.5);
                pixels = view.pixels(center, rig.scale);
            }
        }
        match player_lod {
            None if body.own => {
                let next = rig.detail.level.player(pixels);
                rig.detail.apply(next, &mut meshes);
            }
            Some(scale) if body.own => rig.detail.select(pixels * scale, &mut meshes),
            _ => rig.detail.select(pixels * lod_scale, &mut meshes),
        }
        rig.detail.dress(&mut commands);
    }
}

/// Last frame's visible eligible parts. Count actual selected handles, not
/// projected savings or total draws across shadow and depth passes.
pub(crate) fn report(
    rigs: &Query<(&Rig, Option<&crate::ActorBody>)>,
    meshes: &Query<&Mesh3d>,
    visible: &[Entity],
) -> serde_json::Value {
    let visible: HashSet<_> = visible.iter().copied().collect();
    let mut seen = HashSet::new();
    let mut intermediate = 0;
    let mut small_saved = 0;
    let mut small_mid_saved = 0;
    let (mut bytes, mut full, mut selected, mut reduced) = (0, 0, 0, 0);
    let mut player_saved = 0;
    let mut player_selected = 0;
    for (rig, body) in rigs {
        let own = body.is_some_and(|body| body.own);
        for (entity, variants) in &rig.detail.parts {
            if seen.insert(variants.far.handle.id()) {
                bytes += variants.bytes();
            }
            if !visible.contains(entity) {
                continue;
            }
            let Ok(mesh) = meshes.get(*entity) else {
                continue;
            };
            let triangles = if mesh.0 == variants.far.handle {
                reduced += 1;
                if variants.full_triangles < MIN_TRIANGLES {
                    small_saved += variants.full_triangles - variants.far.triangles;
                }
                variants.far.triangles
            } else if let Some(mid) = variants.mid.as_ref().filter(|m| m.handle == mesh.0) {
                intermediate += 1;
                reduced += 1;
                if variants.small_mid {
                    small_mid_saved += variants.full_triangles - mid.triangles;
                }
                mid.triangles
            } else if mesh.0 == variants.full {
                variants.full_triangles
            } else {
                continue;
            };
            selected += triangles;
            if own {
                player_selected += triangles;
                player_saved += variants.full_triangles - triangles;
            }
            full += variants.full_triangles;
        }
    }
    serde_json::json!({
        "resident_bytes": bytes,
        "full_triangles": full,
        "selected_triangles": selected,
        "reduced_parts": reduced,
        "intermediate_parts": intermediate,
        "small_mesh_triangles_saved": small_saved,
        "small_mid_triangles_saved": small_mid_saved,
        "player_triangles_saved": player_saved,
        "player_selected_triangles": player_selected,
    })
}

#[cfg(test)]
mod tests;
