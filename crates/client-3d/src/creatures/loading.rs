//! Prepare live creatures without holding up the client update.
use super::*;
use bevy::{
    asset::AssetId,
    camera::primitives::Aabb,
    ecs::resource::IS_RESOURCE,
    mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    tasks::{AsyncComputeTaskPool, Task},
};
use std::collections::{HashMap, HashSet};

#[derive(Component)]
pub(crate) struct PendingModel {
    look: Look,
    egg: Entity,
}

#[derive(Component)]
pub(crate) struct LoadFailed;

/// Maximum mesh payload bytes retained across warmed generic stand-in templates.
const GENERIC_PAYLOAD_BUDGET: usize = 24 * 1024 * 1024;
/// Stop idle palette pre-warming above this watermark (~67% of budget) so
/// pre-warming never drives evictions or page swaps.
const GENERIC_PREWARM_WATERMARK: usize = 16 * 1024 * 1024;
/// Maximum distinct generic creature archetypes kept resident at once.
const GENERIC_MODEL_LIMIT: usize = 16;

/// A warmed, read-only prototype rig for one `CreatureModel` (`Look::of(model, 0)`).
/// Instantiating it clones lightweight joint entities and shares `Handle<Mesh>`es
/// so newly appearing creatures show their species silhouette immediately while
/// their individualized model builds asynchronously.
struct GenericTemplate {
    world: World,
    root: Entity,
    base_scale: f32,
    payload_bytes: usize,
    last_used: u64,
}

// Include even bare joints in immutable templates. Bevy stores resources as
// entities too. Copying those would leave an orphan at every instantiation.
fn rig_entities(world: &World) -> impl Iterator<Item = Entity> + '_ {
    world
        .archetypes()
        .iter()
        .filter(|archetype| !archetype.contains(IS_RESOURCE))
        .flat_map(|archetype| archetype.entities().iter().map(|entity| entity.id()))
}

impl GenericTemplate {
    fn from_prepared(
        mut prepared: Prepared,
        world: &mut World,
        base_scale: f32,
        clock: u64,
    ) -> Self {
        // A cache hit may have already moved its vertex data to the GPU.
        // Count the worker's unique mesh payloads before import, excluding
        // cached siblings that are not drawn by this template.
        let drawn: HashSet<_> = prepared
            .world
            .query::<&Mesh3d>()
            .iter(&prepared.world)
            .map(|part| part.0.id())
            .collect();
        let payload_bytes = prepared
            .meshes
            .iter()
            .filter(|(id, _)| drawn.contains(id))
            .map(|(_, mesh)| {
                mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len)
            })
            .sum();
        let meshes = world.resource_scope(|world, mut library: Mut<PropLibrary>| {
            library.import_prepared(
                &mut world.resource_mut::<Assets<Mesh>>(),
                prepared.models,
                prepared.meshes,
            )
        });
        let mut inverse_poses = HashMap::new();
        let sources: Vec<_> = rig_entities(&prepared.world).collect();
        for &source in &sources {
            if source == prepared.root {
                continue;
            }
            if let Some(skin) = prepared.world.get::<SkinnedMesh>(source) {
                let id = skin.inverse_bindposes.id();
                inverse_poses.entry(id).or_insert_with(|| {
                    let poses = prepared
                        .world
                        .resource::<Assets<SkinnedMeshInverseBindposes>>()
                        .get(id)
                        .expect("prepared bind poses")
                        .to_vec();
                    world
                        .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
                        .add(poses)
                });
            }
        }
        for source in sources {
            if source == prepared.root {
                continue;
            }
            if let Some(mut mesh) = prepared.world.get_mut::<Mesh3d>(source) {
                mesh.0 = meshes[&mesh.0.id()].clone();
            }
            if let Some(mut skin) = prepared.world.get_mut::<SkinnedMesh>(source) {
                let id = skin.inverse_bindposes.id();
                skin.inverse_bindposes = inverse_poses[&id].clone();
            }
        }
        if let Some(mut rig) = prepared.world.get_mut::<Rig>(prepared.root) {
            rig.map_render_references(|e| e, |h| meshes[&h.id()].clone());
            // Stand-ins share read-only meshes across any number of pending
            // instances; individualized rigs restore dynamic cloth/hair solvers.
            rig.detach_mutable_mesh_solvers();
        }
        Self {
            world: prepared.world,
            root: prepared.root,
            base_scale,
            payload_bytes,
            last_used: clock,
        }
    }

    fn instantiate(&self, commands: &mut Commands, parent: Entity, target_scale: f32) -> Rig {
        let mut entities = HashMap::new();
        for source in rig_entities(&self.world) {
            let target = if source == self.root {
                parent
            } else {
                commands.spawn_empty().id()
            };
            entities.insert(source, target);
        }
        let map = |id: Entity| entities[&id];
        let source_rig = self.world.get::<Rig>(self.root).expect("template rig");
        let lift_source = source_rig.joint(J::Lift);
        let scale_ratio = if self.base_scale > 1e-4 && (target_scale - self.base_scale).abs() > 1e-4
        {
            Some(target_scale / self.base_scale)
        } else {
            None
        };
        for (&source, &target) in &entities {
            if source == self.root {
                continue;
            }
            let node = self.world.entity(source);
            let mut cmd = commands.entity(target);
            if let Some(mut transform) = node.get::<Transform>().copied() {
                if lift_source == Some(source) {
                    if let Some(ratio) = scale_ratio {
                        transform.scale *= ratio;
                    }
                }
                cmd.insert(transform);
            }
            if let Some(visibility) = node.get::<Visibility>().copied() {
                cmd.insert(visibility);
            }
            if let Some(material) = node.get::<MeshMaterial3d<StandardMaterial>>().cloned() {
                cmd.insert(material);
            }
            if node.contains::<bevy::light::NotShadowCaster>() {
                cmd.insert(bevy::light::NotShadowCaster);
            }
            if let Some(soft) = node.get::<crate::props::SoftBone>().cloned() {
                cmd.insert(soft);
            }
            if let Some(aabb) = node.get::<Aabb>().copied() {
                cmd.insert(aabb);
            }
            if let Some(bounds) = node.get::<crate::picking::LooseBounds>().cloned() {
                cmd.insert(bounds);
            }
            if node.contains::<BodySurface>() {
                cmd.insert(BodySurface);
            }
            if node.contains::<AuthoredCentaurSpear>() {
                cmd.insert(AuthoredCentaurSpear);
            }
            if let Some(light) = node.get::<PointLight>().copied() {
                cmd.insert(light);
            }
            if let Some(mesh) = node.get::<Mesh3d>().cloned() {
                cmd.insert(mesh);
            }
            if let Some(mut skin) = node.get::<SkinnedMesh>().cloned() {
                for joint in &mut skin.joints {
                    *joint = map(*joint);
                }
                cmd.insert(skin);
            }
            if let Some(parent_ref) = node.get::<ChildOf>() {
                commands.entity(map(parent_ref.parent())).add_child(target);
            }
        }
        source_rig.clone_standin(map)
    }
}

/// Palette-driven generic creature stand-ins warmed during idle worker time and
/// bounded by an explicit byte + count budget.
#[derive(Resource, Default)]
pub(crate) struct GenericStandIns {
    templates: HashMap<CreatureModel, GenericTemplate>,
    palette: Vec<CreatureModel>,
    palette_set: HashSet<CreatureModel>,
    clock: u64,
    payload_bytes: usize,
}

impl GenericStandIns {
    pub(crate) fn set_palette(&mut self, models: &[CreatureModel]) {
        if self.palette == models {
            return;
        }
        self.palette.clear();
        self.palette.extend_from_slice(models);
        self.palette_set.clear();
        self.palette_set.extend(models.iter().copied());
    }

    pub(crate) fn in_palette(&self, model: CreatureModel) -> bool {
        self.palette_set.contains(&model)
    }

    #[cfg(test)]
    pub(crate) fn has(&self, model: CreatureModel) -> bool {
        self.templates.contains_key(&model)
    }

    pub(crate) fn instantiate(
        &mut self,
        commands: &mut Commands,
        parent: Entity,
        model: CreatureModel,
        target_scale: f32,
    ) -> Option<Rig> {
        let template = self.templates.get_mut(&model)?;
        self.clock += 1;
        template.last_used = self.clock;
        Some(template.instantiate(commands, parent, target_scale))
    }

    fn next_to_warm(&self) -> Option<CreatureModel> {
        if self.payload_bytes >= GENERIC_PREWARM_WATERMARK
            || self.templates.len() >= GENERIC_MODEL_LIMIT
        {
            return None;
        }
        self.palette.iter().copied().find(|model| {
            *model != CreatureModel::Placeholder && !self.templates.contains_key(model)
        })
    }

    fn insert(&mut self, model: CreatureModel, template: GenericTemplate) {
        self.payload_bytes += template.payload_bytes;
        if let Some(old) = self.templates.insert(model, template) {
            self.payload_bytes = self.payload_bytes.saturating_sub(old.payload_bytes);
        }
    }

    /// Evict at most one off-palette or LRU generic template when over budget.
    pub(crate) fn evict_one(&mut self) -> bool {
        let over_budget = self.payload_bytes > GENERIC_PAYLOAD_BUDGET
            || self.templates.len() > GENERIC_MODEL_LIMIT;
        let off_palette_pressure = self.payload_bytes > GENERIC_PREWARM_WATERMARK;
        if !over_budget && !off_palette_pressure {
            return false;
        }
        let off_palette = self
            .templates
            .iter()
            .filter(|(model, _)| !self.palette_set.contains(model))
            .min_by_key(|(_, template)| template.last_used)
            .map(|(model, _)| *model);
        let victim = off_palette.or_else(|| {
            over_budget.then(|| {
                self.templates
                    .iter()
                    .min_by_key(|(_, template)| template.last_used)
                    .map(|(model, _)| *model)
            })?
        });
        let Some(model) = victim else {
            return false;
        };
        if let Some(removed) = self.templates.remove(&model) {
            self.payload_bytes = self.payload_bytes.saturating_sub(removed.payload_bytes);
            return true;
        }
        false
    }
}

#[derive(Resource, Default)]
pub(crate) struct ModelLoading {
    generator: Option<Generator>,
    task: Option<Task<Finished>>,
}

impl ModelLoading {
    pub(crate) fn busy(&self) -> bool {
        self.task.is_some()
    }
}

#[cfg(test)]
impl ModelLoading {
    pub(crate) fn blocked_for_tests() -> Self {
        let pool = AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
        Self {
            generator: None,
            task: Some(pool.spawn(bevy::tasks::futures_lite::future::pending())),
        }
    }
}

struct Generator {
    library: PropLibrary,
    sources: detail::Sources,
    meshes: Assets<Mesh>,
    maintenance: World,
}

enum Job {
    Live {
        entity: Entity,
        egg: Entity,
    },
    Generic {
        model: CreatureModel,
        base_scale: f32,
    },
}

struct Finished {
    generator: Generator,
    job: Job,
    result: Result<Prepared, String>,
}

struct Prepared {
    detail: Vec<detail::Candidate>,
    world: World,
    root: Entity,
    meshes: Vec<(AssetId<Mesh>, Mesh)>,
    models: Vec<(String, Model)>,
}

pub(crate) fn request(
    commands: &mut Commands,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    parent: Entity,
    look: &Look,
) -> Rig {
    request_with_generics(
        commands,
        library,
        meshes,
        None,
        parent,
        CreatureModel::Placeholder,
        look,
    )
}

pub(crate) fn request_with_generics(
    commands: &mut Commands,
    library: &mut PropLibrary,
    meshes: &mut Assets<Mesh>,
    generics: Option<&mut GenericStandIns>,
    parent: Entity,
    model: CreatureModel,
    look: &Look,
) -> Rig {
    let rig = generics
        .and_then(|generics| generics.instantiate(commands, parent, model, look.scale))
        .unwrap_or_else(|| {
            let mut egg = Look::of(CreatureModel::Placeholder, 0);
            egg.scale = look.scale;
            spawn(commands, library, meshes, parent, &egg)
        });
    commands.entity(parent).insert(PendingModel {
        look: look.clone(),
        egg: rig.joint(J::Lift).expect("stand-in root"),
    });
    rig
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Detail {
    Full,
    Reduced,
    Batched,
}

impl Detail {
    fn for_npc(profile: &crate::render_profile::RenderProfile) -> Self {
        if !profile.lod {
            return Self::Full;
        }
        // The extra joint data and skin updates pay off when shadow and
        // occlusion prepasses also submit each part. Keep the single-pass
        // path on the lower-memory shared rigid meshes.
        if profile.shadows && profile.ambient_occlusion {
            Self::Batched
        } else {
            Self::Reduced
        }
    }
}

impl Generator {
    fn new(materials: crate::props::PropMaterials) -> Self {
        use bevy::asset::{AssetApp, AssetPlugin};
        let mut app = App::new();
        app.add_plugins(AssetPlugin {
            watch_for_changes_override: Some(false),
            ..default()
        })
        .init_asset::<Mesh>();
        let meshes = app
            .world_mut()
            .remove_resource::<Assets<Mesh>>()
            .expect("worker meshes");
        Self {
            library: PropLibrary::worker(materials),
            sources: default(),
            meshes,
            maintenance: std::mem::take(app.world_mut()),
        }
    }

    fn collect(&mut self) {
        self.library.collect_worker_meshes(&mut self.meshes);
        // Assets also queue change/drop bookkeeping. Run Bevy's own maintenance
        // and drain its events; manually removing mesh payloads is insufficient.
        self.maintenance
            .insert_resource(std::mem::take(&mut self.meshes));
        self.maintenance.run_schedule(PreUpdate);
        self.maintenance.run_schedule(PostUpdate);
        self.maintenance
            .resource_mut::<Messages<bevy::asset::AssetEvent<Mesh>>>()
            .clear();
        self.meshes = self
            .maintenance
            .remove_resource::<Assets<Mesh>>()
            .expect("collected worker meshes");
    }

    #[cfg(test)]
    fn prepare(&mut self, look: &Look) -> Prepared {
        self.prepare_with_detail(look, Detail::Full)
    }

    fn prepare_with_detail(&mut self, look: &Look, mode: Detail) -> Prepared {
        let mut world = World::new();
        let root = world
            .spawn((Transform::default(), Visibility::default()))
            .id();
        let mut rig = spawn(
            &mut world.commands(),
            &mut self.library,
            &mut self.meshes,
            root,
            look,
        );
        world.flush();
        if let Some(hair) = &mut rig.hair {
            hair.batch(&mut world, &mut self.meshes);
        }
        if mode == Detail::Batched {
            detail::rigid::batch(
                &mut world,
                &mut self.meshes,
                &self.library.materials,
                rig.joint(J::Lift).expect("live rig root"),
            );
        }
        let mut used: HashSet<_> = world
            .query::<&Mesh3d>()
            .iter(&world)
            .map(|mesh| mesh.0.id())
            .collect();
        rig.map_render_references(
            |e| e,
            |h| {
                used.insert(h.id());
                h.clone()
            },
        );
        world.entity_mut(root).insert(rig);
        let models = self.library.prepared_models(&used);
        let detail = if mode != Detail::Full {
            detail::prepare(&mut world, &self.meshes, &mut self.sources, &models)
        } else {
            Vec::new()
        };
        let meshes = self.export_meshes(used, &models, &detail);
        let prepared = Prepared {
            detail,
            world,
            root,
            meshes,
            models,
        };
        self.collect();
        prepared
    }

    fn export_meshes(
        &mut self,
        mut used: HashSet<AssetId<Mesh>>,
        models: &[(String, crate::props::Model)],
        detail: &[detail::Candidate],
    ) -> Vec<(AssetId<Mesh>, Mesh)> {
        // A cached model must travel with all of its sibling meshes. Private
        // deformations, on the other hand, leave the worker exactly once.
        let cached: HashSet<_> = models
            .iter()
            .flat_map(|(_, model)| model.parts.iter().map(|part| part.mesh.id()))
            .collect();
        used.extend(cached.iter().copied());
        // A shared pair keeps the render library's model live, so import
        // can resolve the original by key even if its last wearer leaves.
        let mut reused_bytes = 0;
        for id in detail.iter().filter_map(detail::Candidate::shared_source) {
            used.remove(&id);
            if crate::props::profile_builds() {
                let mesh = self.meshes.get(id).expect("shared source");
                reused_bytes += mesh.get_vertex_buffer_size()
                    + mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len);
            }
        }
        if reused_bytes > 0 {
            eprintln!("3d_mesh_reuse skipped_bytes={reused_bytes}");
        }
        used.into_iter()
            .map(|id| {
                let mesh = if cached.contains(&id) {
                    let mut copy = self.meshes.get(id).expect("cached source").clone();
                    detail::pack_shading(&mut copy);
                    copy
                } else {
                    self.meshes.remove(id).expect("private deformation")
                };
                (id, mesh)
            })
            .collect()
    }
}

impl Prepared {
    fn install(
        mut self,
        world: &mut World,
        parent: Entity,
        detail_sources: &mut detail::Sources,
    ) -> Rig {
        let meshes = world.resource_scope(|world, mut library: Mut<PropLibrary>| {
            library.import_prepared(
                &mut world.resource_mut::<Assets<Mesh>>(),
                self.models,
                self.meshes,
            )
        });
        let entities: HashMap<_, _> = rig_entities(&self.world)
            .map(|source| {
                (
                    source,
                    if source == self.root {
                        parent
                    } else {
                        world.spawn_empty().id()
                    },
                )
            })
            .collect();
        let map = |id: Entity| entities[&id];
        let mut inverse_poses = HashMap::new();
        let sources: Vec<_> = entities.keys().copied().collect();
        for source in sources {
            if source == self.root {
                continue;
            }
            let target = map(source);
            let parent = self.world.get::<ChildOf>(source).map(|p| map(p.parent()));
            let mut node = self.world.entity_mut(source);
            // This is the render payload produced by geometry::spawn. Required
            // transforms/visibility components are recreated by Bevy on insert.
            macro_rules! transfer {
                ($component:ty) => {
                    if let Some(value) = node.take::<$component>() {
                        world.entity_mut(target).insert(value);
                    }
                };
            }
            transfer!(Transform);
            transfer!(Visibility);
            transfer!(MeshMaterial3d<StandardMaterial>);
            transfer!(bevy::light::NotShadowCaster);
            transfer!(crate::props::SoftBone);
            transfer!(Aabb);
            transfer!(crate::picking::LooseBounds);
            transfer!(BodySurface);
            transfer!(bevy::camera::visibility::DynamicSkinnedMeshBounds);
            transfer!(AuthoredCentaurSpear);
            transfer!(PointLight);
            if let Some(mesh) = node.take::<Mesh3d>() {
                world
                    .entity_mut(target)
                    .insert(Mesh3d(meshes[&mesh.0.id()].clone()));
            }
            if let Some(mut skin) = node.take::<SkinnedMesh>() {
                let id = skin.inverse_bindposes.id();
                let inverse = inverse_poses.entry(id).or_insert_with(|| {
                    let poses = self
                        .world
                        .resource::<Assets<SkinnedMeshInverseBindposes>>()
                        .get(id)
                        .expect("prepared bind poses")
                        .to_vec();
                    world
                        .get_resource_or_init::<Assets<SkinnedMeshInverseBindposes>>()
                        .add(poses)
                });
                skin.inverse_bindposes = inverse.clone();
                for joint in &mut skin.joints {
                    *joint = map(*joint);
                }
                world.entity_mut(target).insert(skin);
            }
            if let Some(parent) = parent {
                world.entity_mut(parent).add_child(target);
            }
        }
        let mut rig = self
            .world
            .entity_mut(self.root)
            .take::<Rig>()
            .expect("prepared rig");
        rig.map_render_references(map, |h| meshes[&h.id()].clone());
        rig.detail
            .install(world, self.detail, detail_sources, &entities, &meshes);
        rig
    }
}

/// Poll once; never wait for geometry. One active job bounds CPU contention and
/// completed-result memory, including when an entire crowd enters the view.
pub(crate) fn poll(world: &mut World) {
    let mut loading = world.remove_resource::<ModelLoading>().unwrap_or_default();
    let mut installed_live = false;
    if let Some(task) = &mut loading.task {
        if let Some(finished) =
            bevy::tasks::block_on(bevy::tasks::futures_lite::future::poll_once(task))
        {
            loading.task = None;
            loading.generator = Some(finished.generator);
            match finished.job {
                Job::Live { entity, egg } => {
                    let current = world
                        .get::<PendingModel>(entity)
                        .is_some_and(|p| p.egg == egg);
                    if current {
                        match finished.result {
                            Ok(prepared) => {
                                installed_live = true;
                                let generator =
                                    loading.generator.as_mut().expect("completed worker");
                                let rig = prepared.install(world, entity, &mut generator.sources);
                                let hand = rig.joint(J::HandR);
                                world.entity_mut(egg).despawn();
                                world
                                    .entity_mut(entity)
                                    .remove::<(PendingModel, LoadFailed, Snuffed)>()
                                    .insert(rig);
                                if let Some(hand) = hand.filter(|_| {
                                    world
                                        .resource::<crate::Game>()
                                        .actors
                                        .values()
                                        .any(|&e| e == entity)
                                }) {
                                    world
                                        .resource_mut::<crate::Game>()
                                        .hands
                                        .insert(entity, hand);
                                    world
                                        .run_system_cached(crate::scene::refresh_held)
                                        .expect("ready-hand reconciliation");
                                }
                            }
                            Err(message) => {
                                error!("Creature model preparation failed: {message}");
                                world
                                    .entity_mut(entity)
                                    .remove::<PendingModel>()
                                    .insert(LoadFailed);
                            }
                        }
                    }
                }
                Job::Generic { model, base_scale } => match finished.result {
                    Ok(prepared) => {
                        let clock =
                            world
                                .get_resource_mut::<GenericStandIns>()
                                .map_or(1, |mut g| {
                                    g.clock += 1;
                                    g.clock
                                });
                        let template =
                            GenericTemplate::from_prepared(prepared, world, base_scale, clock);
                        if let Some(mut generics) = world.get_resource_mut::<GenericStandIns>() {
                            generics.insert(model, template);
                        }
                    }
                    Err(message) => {
                        error!("Generic stand-in preparation failed for {model:?}: {message}");
                    }
                },
            }
        }
    }
    if loading.task.is_none() {
        // Live visible actors always take strict priority over idle pre-warming.
        let next_live = world
            .query::<(Entity, &PendingModel, Option<&crate::ActorBody>)>()
            .iter(world)
            // Build the camera subject first, even when a crowd spawned before it.
            .min_by_key(|(e, _, body)| (!body.is_some_and(|b| b.own), e.to_bits()))
            .map(|(e, p, _)| {
                (
                    Job::Live {
                        entity: e,
                        egg: p.egg,
                    },
                    p.look.clone(),
                )
            });
        let next = next_live.or_else(|| {
            let model = world.get_resource::<GenericStandIns>()?.next_to_warm()?;
            let look = Look::of(model, 0);
            let base_scale = look.scale;
            Some((Job::Generic { model, base_scale }, look))
        });
        if let Some((job, look)) = next {
            let mode = match job {
                Job::Live { entity, .. }
                    if world
                        .get::<crate::ActorBody>(entity)
                        .is_some_and(|b| !b.own) =>
                {
                    world
                        .get_resource::<crate::render_profile::RenderProfile>()
                        .map_or(Detail::Full, Detail::for_npc)
                }
                _ => Detail::Full,
            };
            let generator = loading.generator.take();
            let materials = world.resource::<PropLibrary>().materials.clone();
            let pool = AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
            loading.task = Some(pool.spawn(async move {
                let mut generator = generator.unwrap_or_else(|| Generator::new(materials));
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    generator.prepare_with_detail(&look, mode)
                }))
                .map_err(|panic| {
                    panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_else(|| "unknown worker panic".into())
                });
                if result.is_err() {
                    generator.collect();
                }
                Finished {
                    generator,
                    job,
                    result,
                }
            }));
        }
    }
    if !installed_live {
        if let Some(mut generics) = world.get_resource_mut::<GenericStandIns>() {
            generics.evict_one();
        }
    }
    world.insert_resource(loading);
}

#[cfg(test)]
mod tests;
