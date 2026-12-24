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
    SmallMidAndFar,
}

/// Mesh IDs are generational and local to one worker. The ordered list
/// determines the skin's joint slots, including repeated left/right meshes.
#[derive(PartialEq, Eq, Hash)]
pub(super) struct Key {
    compact: bool,
    limbs: Vec<AssetId<Mesh>>,
    pub(super) small_mid: bool,
}

#[derive(Default)]
pub(in crate::creatures) struct Cache {
    live: HashMap<Key, Weak<Variants>>,
    fixed: HashMap<Key, Weak<Handle<Mesh>>>,
    levels: HashMap<(bool, AssetId<Mesh>), BatchLevels>,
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
        let batch = Key {
            compact: clustering.compact,
            limbs: parts.iter().map(|&(_, id)| id).collect(),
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
        // Local vertices are already in the owning joint's space.
        let inverse_bindposes = world
            .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
            .add(SkinnedMeshInverseBindposes::from(vec![
                Mat4::IDENTITY;
                joints.len()
            ]));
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
        detail.push(Candidate {
            source,
            nodes: vec![node],
            geometry,
            batch: Some(batch),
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
