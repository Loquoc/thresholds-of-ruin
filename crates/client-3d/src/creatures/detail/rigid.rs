//! Group opaque rigid surfaces by material and density. Dense batches
//! retain independent per-joint reductions at each zoom level.
use super::*;
use bevy::{
    camera::visibility::DynamicSkinnedMeshBounds, mesh::skinning::SkinnedMeshInverseBindposes,
};

// Larger surfaces (for example horse bodies) are more useful as
// independently shared meshes than as part of a per-outfit skin.
const MAX_BATCH_TRIANGLES: usize = 16_384;
/// The most limbs one mesh can number.
const MAX_JOINTS: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum BatchLevels {
    Full,
    Far,
    MidAndFar,
    SmallMidAndFar,
}

/// Mesh IDs are generational and local to one worker. The ordered list
/// determines the skin's joint slots, including repeated left/right meshes.
#[derive(PartialEq, Eq, Hash)]
pub(super) struct Key {
    compact: bool,
    limbs: Vec<AssetId<Mesh>>,
    /// The surface of each limb where one mesh joins several.
    surfaces: Vec<u8>,
    pub(super) small_mid: bool,
}

#[derive(Default)]
pub(in crate::creatures) struct Cache {
    live: HashMap<Key, Weak<Variants>>,
    fixed: HashMap<Key, Weak<Handle<Mesh>>>,
    levels: HashMap<(bool, AssetId<Mesh>), BatchLevels>,
    /// Lighter copies of single limbs. Another outfit joins the same ones.
    limbs: HashMap<AssetId<Mesh>, Option<Clustered>>,
}

impl Cache {
    pub(super) fn remember(&mut self, key: Key, variants: &Arc<Variants>) {
        self.live.insert(key, Arc::downgrade(variants));
    }

    pub(super) fn remember_fixed(&mut self, key: Key, mesh: &Arc<Handle<Mesh>>) {
        self.fixed.insert(key, Arc::downgrade(mesh));
    }

    fn lookup(&self, key: &Key, levels: BatchLevels) -> Option<Geometry> {
        if levels == BatchLevels::Full {
            self.fixed
                .get(key)?
                .upgrade()
                .map(|mesh| Geometry::Fixed(Some(mesh)))
        } else {
            self.live.get(key)?.upgrade().map(Geometry::Shared)
        }
    }

    fn prune(&mut self, meshes: &Assets<Mesh>) {
        self.fixed.retain(|key, weak| {
            weak.strong_count() > 0 && key.limbs.iter().all(|id| meshes.contains(*id))
        });
        self.live.retain(|key, weak| {
            weak.strong_count() > 0 && key.limbs.iter().all(|id| meshes.contains(*id))
        });
        self.levels.retain(|(_, id), _| meshes.contains(*id));
        self.limbs.retain(|id, _| meshes.contains(*id));
    }
}

/// A limb of one surface that keeps its shape, so a joint can carry it.
struct Limb {
    entity: Entity,
    mesh: AssetId<Mesh>,
    material: Handle<StandardMaterial>,
    /// Its material's place among `PropMaterials::model_surfaces`.
    surface: u8,
}

fn solid_limbs(
    world: &mut World,
    meshes: &Assets<Mesh>,
    library: &crate::props::PropLibrary,
) -> Vec<Limb> {
    let recipes = library.materials.model_surfaces();
    let mut rigid = world.query_filtered::<(Entity, &Mesh3d, &MeshMaterial3d<StandardMaterial>), (
        With<BodySurface>,
        With<Aabb>,
        Without<Children>,
        Without<SkinnedMesh>,
        Without<crate::picking::LooseBounds>,
        Without<bevy::light::NotShadowCaster>,
    )>();
    rigid
        .iter(world)
        .filter_map(|(entity, handle, material)| {
            let surface = recipes
                .iter()
                .position(|(m, r)| **m == material.0 && r.alpha == 1.)?;
            let mesh = meshes.get(handle).expect("worker body mesh");
            (mesh.primitive_topology() == PrimitiveTopology::TriangleList
                && mesh.indices().is_some()
                && mesh.attributes().count() == 3
                && mesh.contains_attribute(Mesh::ATTRIBUTE_POSITION)
                && mesh.contains_attribute(Mesh::ATTRIBUTE_NORMAL)
                && mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR))
            .then(|| Limb {
                entity,
                mesh: handle.0.id(),
                material: material.0.clone(),
                surface: surface as u8,
            })
        })
        .collect()
}

/// Marks a limb that a joined figure draws, so it needs no levels of its own.
#[derive(Component)]
pub(super) struct Joined;

/// Join every solid limb of a figure, whatever its surface, into one mesh for
/// the distances at which a small device usually shows it. There a draw costs
/// more than the few hundred triangles in it, and a figure has twenty limbs.
/// Close up the limbs draw themselves in full.
pub(in crate::creatures) fn join_figure(
    world: &mut World,
    meshes: &mut Assets<Mesh>,
    library: &crate::props::PropLibrary,
    lift: Entity,
    detail: &mut Vec<Candidate>,
    cache: &mut Cache,
) -> Vec<(String, crate::props::Model)> {
    cache.prune(meshes);
    let mut limbs = solid_limbs(world, meshes, library);
    limbs.retain(|limb| {
        let mesh = meshes.get(limb.mesh).unwrap();
        let levels = cache
            .limbs
            .entry(limb.mesh)
            .or_insert_with(|| clustered_levels(mesh, true));
        // One dense limb without lighter copies would weigh down them all.
        levels.is_some() || mesh.indices().unwrap().len() <= MAX_BATCH_TRIANGLES * 3
    });
    let recipes: HashMap<_, _> = library
        .part_recipes()
        .filter(|(id, _)| cache.limbs.contains_key(id))
        .collect();
    let mut reusable = Vec::new();
    for limbs in limbs.chunks(MAX_JOINTS).filter(|limbs| limbs.len() > 1) {
        let key = Key {
            compact: true,
            limbs: limbs.iter().map(|limb| limb.mesh).collect(),
            surfaces: limbs.iter().map(|limb| limb.surface).collect(),
            small_mid: false,
        };
        let (handle, geometry) = if let Some(shared) = cache.lookup(&key, BatchLevels::Far) {
            (meshes.reserve_handle(), shared)
        } else {
            let level = |far: bool| {
                let parts = limbs.iter().map(|limb| match &cache.limbs[&limb.mesh] {
                    Some(levels) if far => &levels.far,
                    Some(levels) => levels.mid.as_ref().unwrap_or(&levels.far),
                    None => meshes.get(limb.mesh).unwrap(),
                });
                let mut mesh = join(parts);
                tell_surfaces(&mut mesh, &key.surfaces);
                mesh
            };
            let (mut mesh, far) = (level(false), level(true));
            pack_shading(&mut mesh);
            let mut far = Reduced::new(far, mesh.indices().unwrap().len() / 3);
            // Nothing else holds the nearer mesh, so it counts here.
            far.bytes +=
                mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().unwrap().len();
            let handle = meshes.add(mesh);
            let recipe = limbs
                .iter()
                .map(|limb| recipes.get(&limb.mesh))
                .collect::<Option<Vec<_>>>();
            if let Some(recipe) = recipe {
                reusable.push((
                    format!("joined-figure/{:?}/{recipe:?}", key.surfaces),
                    crate::props::Model {
                        parts: vec![crate::props::ModelPart {
                            mesh: handle.clone(),
                            material: library.materials.joined().clone(),
                            bounds: None,
                            skinned: true,
                        }],
                        ..default()
                    },
                ));
            }
            let reductions = Reductions { far, mid: None };
            (handle, Geometry::New(Box::new(reductions)))
        };
        let joints: Vec<_> = limbs.iter().map(|limb| limb.entity).collect();
        for &limb in &joints {
            world.entity_mut(limb).insert(Joined);
        }
        let source = handle.id();
        let node = spawn_posed(
            world,
            lift,
            handle,
            library.materials.joined().clone(),
            joints.clone(),
        );
        detail.push(Candidate {
            source,
            nodes: vec![node],
            geometry,
            batch: Some(key),
            limbs: joints,
        });
    }
    reusable
}

/// A mesh whose vertices each follow one of `joints` from its own space.
fn spawn_posed(
    world: &mut World,
    lift: Entity,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    joints: Vec<Entity>,
) -> Entity {
    let inverse_bindposes = world
        .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
        .add(SkinnedMeshInverseBindposes::from(vec![
            Mat4::IDENTITY;
            joints.len()
        ]));
    world
        .spawn((
            ChildOf(lift),
            BodySurface,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            SkinnedMesh {
                joints,
                inverse_bindposes,
            },
            Aabb::default(),
            DynamicSkinnedMeshBounds,
        ))
        .id()
}

/// Rigid vertices use one of their four joint numbers. The next one, which has
/// no weight, tells the shader which surface the vertex belongs to.
fn tell_surfaces(mesh: &mut Mesh, surfaces: &[u8]) {
    let Some(VertexAttributeValues::Uint8x4(joints)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_JOINT_INDEX)
    else {
        unreachable!("joined joint numbers")
    };
    for joint in joints {
        joint[1] = surfaces[usize::from(joint[0])];
    }
}

pub(in crate::creatures) fn batch(
    world: &mut World,
    meshes: &mut Assets<Mesh>,
    library: &crate::props::PropLibrary,
    lift: Entity,
    detail: &mut Vec<Candidate>,
    clustering: &mut Clustering,
    cache: &mut Cache,
) -> Vec<(String, crate::props::Model)> {
    cache.prune(meshes);
    let mut reusable = Vec::new();
    let mut groups =
        HashMap::<(Handle<StandardMaterial>, BatchLevels), Vec<(Entity, AssetId<Mesh>)>>::new();
    for limb in solid_limbs(world, meshes, library) {
        let (entity, id, material) = (limb.entity, limb.mesh, limb.material);
        let mesh = meshes.get(id).unwrap();
        if mesh.indices().unwrap().len() > MAX_BATCH_TRIANGLES * 3 {
            continue;
        }
        // Cluster in the local frame of each joint before joining. Split
        // groups by available levels so one limb cannot force all the
        // others back to full resolution at intermediate distances.
        let levels = if mesh.indices().unwrap().len()
            < far_grid(mesh, clustering.compact).min_triangles * 3
        {
            BatchLevels::Full
        } else if let Some(&known) = cache.levels.get(&(clustering.compact, id)) {
            known
        } else {
            let levels = match clustering.for_batch(id, mesh) {
                Some(levels) if levels.mid.is_some() => {
                    // Batch by the zoom transition of the individual limbs,
                    // never the combined triangle count of the palette.
                    if mesh.indices().unwrap().len() < MIN_TRIANGLES * 3 {
                        BatchLevels::SmallMidAndFar
                    } else {
                        BatchLevels::MidAndFar
                    }
                }
                Some(_) => BatchLevels::Far,
                None => continue,
            };
            cache.levels.insert((clustering.compact, id), levels);
            levels
        };
        groups
            .entry((material, levels))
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
        if !(3..=MAX_JOINTS).contains(&parts.len()) {
            continue;
        }
        // The joint index stream depends on part order. Include each recipe
        // and slot in that order, leaving any private geometry unshared.
        let batch = Key {
            compact: clustering.compact,
            limbs: parts.iter().map(|&(_, id)| id).collect(),
            surfaces: Vec::new(),
            small_mid: levels == BatchLevels::SmallMidAndFar,
        };
        let (handle, geometry) = if let Some(shared) = cache.lookup(&batch, levels) {
            if crate::props::profile_builds() {
                eprintln!(
                    "3d_rigid_batch_shared parts={} dense={}",
                    parts.len(),
                    levels != BatchLevels::Full
                );
            }
            (meshes.reserve_handle(), shared)
        } else {
            let recipe = parts
                .iter()
                .map(|(_, id)| sources[id])
                .collect::<Option<Vec<_>>>();
            let (handle, geometry) = build_batch(meshes, &parts, levels, clustering);
            if let Some(recipe) = recipe {
                let part = crate::props::ModelPart {
                    mesh: handle.clone(),
                    material: material.clone(),
                    bounds: None,
                    skinned: true,
                };
                reusable.push((
                    format!("rigid-batch/{}/{recipe:?}", clustering.compact),
                    crate::props::Model {
                        parts: vec![part],
                        ..default()
                    },
                ));
            }
            (handle, geometry)
        };
        let mut joints = Vec::with_capacity(parts.len());
        for (entity, _) in parts {
            // The original leaves retain their scale, parent and pick bounds.
            world
                .entity_mut(entity)
                .remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>();
            joints.push(entity);
        }
        let source = handle.id();
        let node = spawn_posed(world, lift, handle, material, joints);
        detail.push(Candidate {
            source,
            nodes: vec![node],
            geometry,
            batch: Some(batch),
            limbs: Vec::new(),
        });
    }
    reusable
}

/// Build only on a cache miss. Cluster each limb in joint space before
/// joining the palette, and pack the full mesh only after deriving levels.
fn build_batch(
    meshes: &mut Assets<Mesh>,
    parts: &[(Entity, AssetId<Mesh>)],
    levels: BatchLevels,
    clustering: &mut Clustering,
) -> (Handle<Mesh>, Geometry) {
    let reduced = (levels != BatchLevels::Full).then(|| {
        // A familiar limb may be paired with new neighbors. Only
        // build its reductions if the assembled batch missed.
        for &(_, id) in parts {
            if !clustering.parts.contains_key(&id) {
                clustering.for_batch(id, meshes.get(id).unwrap());
            }
        }
        let limbs = || {
            parts
                .iter()
                .map(|(_, id)| clustering.parts[id].as_deref().unwrap())
        };
        let far = join(limbs().map(|limb| &limb.far));
        let mid = matches!(levels, BatchLevels::MidAndFar | BatchLevels::SmallMidAndFar)
            .then(|| join(limbs().map(|limb| limb.mid.as_ref().unwrap())));
        (far, mid)
    });
    let mut mesh = join(parts.iter().map(|(_, id)| meshes.get(*id).unwrap()));
    pack_shading(&mut mesh);
    let full_triangles = mesh.indices().unwrap().len() / 3;
    if crate::props::profile_builds() {
        eprintln!(
            "3d_rigid_batch parts={} dense={} vertices={} bytes={} vertex_bytes={}",
            parts.len(),
            reduced.is_some(),
            mesh.count_vertices(),
            mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().unwrap().len(),
            mesh.get_vertex_buffer_size()
        );
    }
    let handle = meshes.add(mesh);
    let geometry = reduced.map(|(far, mid)| {
        let far = Reduced::new(far, full_triangles);
        let mid = mid
            .map(|mesh| Reduced::new(mesh, full_triangles))
            .filter(|mesh| mesh.triangles > far.triangles);
        Geometry::New(Box::new(Reductions { far, mid }))
    });
    (handle, geometry.unwrap_or(Geometry::Fixed(None)))
}

/// One part with the joint format of an assembled batch.
pub(crate) fn joined(part: &Mesh) -> Mesh {
    join(std::iter::once(part))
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
