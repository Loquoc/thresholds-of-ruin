//! `--frame-stats SECS`: live frame-time measurement. Once the world first
//! appears it waits until the scene has run SETTLE_SECS without a stall,
//! noting the longest frame meanwhile (creature construction stalls show
//! there), then times every frame for SECS and prints one JSON report of
//! frame times, animation work, per-pass render times and what was drawn.
use super::*;
use bevy::{camera::visibility::VisibleEntities, mesh::skinning::SkinnedMesh};

pub(crate) mod pipeline;

/// Seconds without a stall before frames are timed.
pub(crate) const SETTLE_SECS: f32 = 5.0;
/// A frame this long restarts the settling wait.
pub(crate) const STALL_MS: f32 = 250.0;

/// Frame timing for one run.
#[derive(Resource)]
pub(crate) struct FrameStats {
    measure_secs: f32,
    first_view: Option<f32>,
    models_ready_ms: Option<f32>,
    /// When the scene last stalled (or first appeared), in real seconds.
    settling_since: Option<f32>,
    /// When timing began.
    timing_since: Option<f32>,
    worst_settling_ms: f32,
    frames_ms: Vec<f32>,
    /// How far the world moved in each of those frames.
    steps_ms: Vec<f32>,
    pipeline: pipeline::Window,
    frustum: FrustumWindow,
    /// Animation work summed over the timed frames: pose/joints, robe
    /// fitting, drapes/segments and hair/contact fitting, then hair's own
    /// control, deformation, constraint and mesh-write stages.
    motion_ms: [f64; 4],
    hair_ms: [f64; 4],
    hair_chain_solves: u64,
    hair_distant_solves: u64,
    hair_wearer_frames: u64,
    hair_contact_frames: u64,
    hair_idle_deferrals: u64,
    hair_mesh_reuses: u64,
    rigs: usize,
    hip_wearer_frames: u64,
    hip_fit_frames: u64,
    hip_reuse_frames: u64,
    hip_bound_reuse_frames: u64,
    cloak_wearer_frames: u64,
    cloak_fit_frames: u64,
    cloak_reuse_frames: u64,
    skinned_cloak_frames: u64,
}

impl FrameStats {
    pub(crate) fn new(measure_secs: f32) -> Self {
        Self {
            measure_secs,
            first_view: None,
            models_ready_ms: None,
            settling_since: None,
            timing_since: None,
            worst_settling_ms: 0.0,
            frames_ms: Vec::new(),
            steps_ms: Vec::new(),
            pipeline: pipeline::Window::default(),
            frustum: FrustumWindow::default(),
            motion_ms: [0.0; 4],
            hair_ms: [0.0; 4],
            hair_chain_solves: 0,
            hair_distant_solves: 0,
            hair_wearer_frames: 0,
            hair_contact_frames: 0,
            hair_idle_deferrals: 0,
            hair_mesh_reuses: 0,
            rigs: 0,
            hip_wearer_frames: 0,
            hip_fit_frames: 0,
            hip_reuse_frames: 0,
            hip_bound_reuse_frames: 0,
            cloak_wearer_frames: 0,
            cloak_fit_frames: 0,
            cloak_reuse_frames: 0,
            skinned_cloak_frames: 0,
        }
    }
}

/// Mean, percentiles and extremes of a set of frame times in milliseconds.
#[derive(Debug, PartialEq)]
pub(crate) struct Summary {
    pub frames: usize,
    pub mean_ms: f32,
    pub p50_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub max_ms: f32,
}

pub(crate) fn summarize(frames_ms: &[f32]) -> Option<Summary> {
    if frames_ms.is_empty() {
        return None;
    }
    let mut sorted = frames_ms.to_vec();
    sorted.sort_by(f32::total_cmp);
    // Nearest-rank percentile.
    let pick =
        |q: f32| sorted[((q * sorted.len() as f32).ceil() as usize).clamp(1, sorted.len()) - 1];
    Some(Summary {
        frames: sorted.len(),
        mean_ms: sorted.iter().sum::<f32>() / sorted.len() as f32,
        p50_ms: pick(0.5),
        p95_ms: pick(0.95),
        p99_ms: pick(0.99),
        max_ms: sorted[sorted.len() - 1],
    })
}

/// Keep counts only. Render-only meshes leave Assets<Mesh> after extraction,
/// and retaining handles here would pin discarded models in the renderer.
#[derive(Resource, Default)]
pub(crate) struct Geometry(std::collections::HashMap<AssetId<Mesh>, usize>);

pub(crate) fn track_geometry(
    mut events: MessageReader<AssetEvent<Mesh>>,
    meshes: Res<Assets<Mesh>>,
    mut geometry: ResMut<Geometry>,
) {
    for event in events.read() {
        match *event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                if let Some(mesh) = meshes.get(id) {
                    let triangles = match mesh.primitive_topology() {
                        bevy::mesh::PrimitiveTopology::TriangleList => {
                            mesh.indices()
                                .map_or_else(|| mesh.count_vertices(), |indices| indices.len())
                                / 3
                        }
                        bevy::mesh::PrimitiveTopology::TriangleStrip => mesh
                            .indices()
                            .map_or_else(|| mesh.count_vertices(), |indices| indices.len())
                            .saturating_sub(2),
                        _ => 0,
                    };
                    geometry.0.insert(id, triangles);
                }
            }
            AssetEvent::Unused { id } => {
                geometry.0.remove(&id);
            }
            // Removal from the main world alone need not retire the GPU mesh.
            _ => {}
        }
    }
}

type ShapedBody = (
    With<Mesh3d>,
    With<creatures::BodySurface>,
    Without<picking::LooseBounds>,
);
type UnfinishedModel = Or<(
    With<creatures::loading::PendingModel>,
    With<creatures::loading::LoadFailed>,
)>;

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Drawn<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<bevy::window::PrimaryWindow>>,
    unfinished: Query<'w, 's, (), UnfinishedModel>,
    bodies: Query<'w, 's, &'static ActorBody>,
    meshes: Query<'w, 's, &'static Mesh3d>,
    geometry: Option<Res<'w, Geometry>>,
    caves: Query<'w, 's, (), With<MeshMaterial3d<crate::cave::CaveMaterial>>>,
    rigs: Query<'w, 's, (&'static creatures::Rig, Option<&'static ActorBody>)>,
    skinned: Query<'w, 's, (), With<SkinnedMesh>>,
    contacts: Query<'w, 's, &'static ViewVisibility, With<creatures::grounding::Contact>>,
    lamps: Query<'w, 's, &'static PointLight>,
    glows: Query<'w, 's, &'static PointLight, With<crate::render_profile::Glow>>,
    keys: Query<
        'w,
        's,
        (
            &'static DirectionalLight,
            &'static bevy::camera::visibility::CascadesVisibleEntities,
        ),
    >,
    views: Query<
        'w,
        's,
        (Entity, &'static Camera, &'static VisibleEntities),
        crate::portrait::ExplorationCamera,
    >,
    parents: Query<'w, 's, &'static ChildOf>,
    shaped: Query<'w, 's, (), ShapedBody>,
}

impl Drawn<'_, '_> {
    /// One count per visible instance, before occlusion and additional passes.
    fn visible_geometry(&self) -> Option<serde_json::Value> {
        let geometry = self.geometry.as_ref()?;
        let mut views = self.views.iter().filter(|(_, camera, _)| camera.is_active);
        let (_, _, visible) = views.next()?;
        if views.next().is_some() {
            return None;
        }
        let roots: std::collections::HashMap<_, _> = self
            .rigs
            .iter()
            .flat_map(|(rig, _)| rig.drape_roots())
            .collect();
        let mut triangles = std::collections::BTreeMap::<_, usize>::new();
        let mut missing = 0;
        for &entity in visible.get(std::any::TypeId::of::<Mesh3d>()) {
            let Some(count) = self
                .meshes
                .get(entity)
                .ok()
                .and_then(|m| geometry.0.get(&m.0.id()))
            else {
                missing += 1;
                continue;
            };
            let mut ancestor = entity;
            let group = loop {
                if let Some(&group) = roots.get(&ancestor) {
                    break group;
                }
                if let Ok(body) = self.bodies.get(ancestor) {
                    break if !self.shaped.contains(entity) {
                        "attachments"
                    } else if body.own {
                        "player_body"
                    } else {
                        "npc_body"
                    };
                }
                let Ok(parent) = self.parents.get(ancestor) else {
                    break if self.caves.contains(entity) {
                        "cave"
                    } else {
                        "world"
                    };
                };
                ancestor = parent.parent();
            };
            *triangles.entry(group).or_default() += count;
        }
        Some(serde_json::json!({"triangles":triangles,"missing":missing}))
    }

    fn mesh_detail(&self) -> Option<serde_json::Value> {
        let mut views = self.views.iter().filter(|(_, camera, _)| camera.is_active);
        let (_, _, visible) = views.next()?;
        if views.next().is_some() {
            return None;
        }
        Some(creatures::detail::report(
            &self.rigs,
            &self.meshes,
            visible.get(std::any::TypeId::of::<Mesh3d>()),
        ))
    }

    /// Last visibility update for the single active exploration camera.
    /// Report the number of body mesh candidates per directional shadow map.
    fn directional_casters(&self) -> Option<Vec<usize>> {
        let mut views = self.views.iter().filter(|(_, camera, _)| camera.is_active);
        let (view, _, _) = views.next()?;
        if views.next().is_some() {
            return None;
        }
        let mut keys = self
            .keys
            .iter()
            .filter(|(light, _)| light.shadow_maps_enabled);
        let (_, visible) = keys.next()?;
        if keys.next().is_some() {
            return None;
        }
        Some(
            visible
                .entities
                .get(&view)?
                .iter()
                .map(|cascade| {
                    cascade
                        .entities
                        .iter()
                        .filter(|&&entity| self.shaped.contains(entity))
                        .count()
                })
                .collect(),
        )
    }

    /// Distinct bodies in the sole active exploration camera's frustum.
    /// Unavailable/ambiguous cameras cannot establish a count.
    fn frustum_creatures(&self) -> Option<usize> {
        let mut views = self.views.iter().filter(|(_, camera, _)| camera.is_active);
        let (_, _, visible) = views.next()?;
        if views.next().is_some() {
            return None;
        }
        let mut bodies = std::collections::HashSet::new();
        for &mesh in visible.get(std::any::TypeId::of::<Mesh3d>()) {
            if !self.shaped.contains(mesh) {
                continue;
            }
            let mut ancestor = mesh;
            loop {
                if self.bodies.contains(ancestor) {
                    bodies.insert(ancestor);
                    break;
                }
                let Ok(parent) = self.parents.get(ancestor) else {
                    break;
                };
                ancestor = parent.parent();
            }
        }
        Some(bodies.len())
    }
}

/// A count is qualified only if it was available on every timed frame.
#[derive(Default)]
struct FrustumWindow {
    frames: usize,
    unavailable: usize,
    range: Option<[usize; 2]>,
}

impl FrustumWindow {
    fn record(&mut self, count: Option<usize>) {
        self.frames += 1;
        if let Some(count) = count {
            self.range = Some(match self.range {
                Some([min, max]) => [min.min(count), max.max(count)],
                None => [count; 2],
            });
        } else {
            self.unavailable += 1;
        }
    }

    fn complete_range(&self) -> Option<[usize; 2]> {
        (self.unavailable == 0).then_some(self.range).flatten()
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Timings<'w> {
    rejected: Option<Res<'w, shadow_slices::Rejected>>,
    cave_materials: Option<Res<'w, Assets<crate::cave::CaveMaterial>>>,
    motion: Option<Res<'w, creatures::MotionProfile>>,
    pipeline: Option<ResMut<'w, pipeline::MainClock>>,
}

/// The mean change from one frame to the next. Pairs of short and long frames
/// average to a perfect rate and still look like stutter.
fn jitter_ms(frames_ms: &[f32]) -> f32 {
    let steps = frames_ms.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.sum::<f32>() / frames_ms.len().saturating_sub(1).max(1) as f32
}

fn over_budget(frames_ms: &[f32], hz: f32) -> usize {
    frames_ms.iter().filter(|&&ms| ms > 1000.0 / hz).count()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn frame_stats(
    time: Res<Time<Real>>,
    shown: Res<Time>,
    game: Res<Game>,
    stats: Option<ResMut<FrameStats>>,
    timings: Timings,
    drawn: Drawn,
    diagnostics: Res<bevy::diagnostic::DiagnosticsStore>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut stats) = stats else {
        return;
    };
    let now = time.elapsed_secs();
    let frame_ms = time.delta_secs() * 1000.0;
    if game.view.is_none() {
        return;
    }
    let first_view = *stats.first_view.get_or_insert(now);
    if !drawn.unfinished.is_empty() {
        let worst = stats.worst_settling_ms.max(frame_ms);
        // Only discard a measurement if the scene had become ready.
        if stats.models_ready_ms.is_some() {
            *stats = FrameStats::new(stats.measure_secs);
            stats.first_view = Some(first_view);
        }
        stats.worst_settling_ms = worst;
        return;
    }
    stats
        .models_ready_ms
        .get_or_insert((now - first_view) * 1000.0);
    if stats.timing_since.is_none() {
        let since = *stats.settling_since.get_or_insert(now);
        stats.worst_settling_ms = stats.worst_settling_ms.max(frame_ms);
        if frame_ms > STALL_MS {
            stats.settling_since = Some(now);
        } else if now >= since + SETTLE_SECS {
            stats.timing_since = Some(now);
        }
        return;
    }
    let timing_since = stats.timing_since.expect("timing began");
    if now < timing_since + stats.measure_secs {
        stats.frames_ms.push(frame_ms);
        stats.steps_ms.push(shown.delta_secs() * 1000.0);
        if let Some(mut clock) = timings.pipeline {
            stats.pipeline.record(&mut clock);
        }
        stats.frustum.record(drawn.frustum_creatures());
        if let Some(motion) = timings.motion {
            for (sum, phase) in stats.motion_ms.iter_mut().zip(motion.phases) {
                *sum += phase.as_secs_f64() * 1000.0;
            }
            for (sum, phase) in stats.hair_ms.iter_mut().zip(motion.hair_phases) {
                *sum += phase.as_secs_f64() * 1000.0;
            }
            stats.rigs = motion.rigs;
            stats.hair_chain_solves += motion.hair_chain_solves;
            stats.hair_distant_solves += motion.hair_distant_solves;
            stats.hair_wearer_frames += motion.hair_wearer_frames;
            stats.hair_contact_frames += motion.hair_contact_frames;
            stats.hair_idle_deferrals += motion.hair_idle_deferrals;
            stats.hair_mesh_reuses += motion.hair_mesh_reuses;
            stats.hip_wearer_frames += motion.hip_wearers as u64;
            stats.hip_fit_frames += motion.hip_fits as u64;
            stats.hip_reuse_frames += motion.hip_reuses as u64;
            stats.hip_bound_reuse_frames += motion.hip_bound_reuses as u64;
            stats.cloak_wearer_frames += motion.cloak_wearers as u64;
            stats.cloak_fit_frames += motion.cloak_fits as u64;
            stats.cloak_reuse_frames += motion.cloak_reuses as u64;
            stats.skinned_cloak_frames += motion.skinned_cloaks as u64;
        }
        return;
    }
    let per_frame = |sums: [f64; 4]| sums.map(|sum| sum / stats.frames_ms.len().max(1) as f64);
    let Some(summary) = summarize(&stats.frames_ms) else {
        return;
    };
    println!(
        "{}",
        serde_json::json!({
            "type": "3d_frame_stats",
            "frames": summary.frames,
            "present_mode": drawn.windows.single().ok().map(|w| format!("{:?}", w.present_mode)),
            "over_60hz": over_budget(&stats.frames_ms, 60.0),
            "jitter_ms": jitter_ms(&stats.frames_ms),
            "motion_jitter_ms": jitter_ms(&stats.steps_ms),
            "over_30hz": over_budget(&stats.frames_ms, 30.0),
            "mean_ms": summary.mean_ms,
            "fps": 1000.0 / summary.mean_ms,
            "p50_ms": summary.p50_ms,
            "p95_ms": summary.p95_ms,
            "p99_ms": summary.p99_ms,
            "max_ms": summary.max_ms,
            "models_ready_ms": stats.models_ready_ms,
            "worst_settling_ms": stats.worst_settling_ms,
            "creatures": drawn.bodies.iter().count(),
            "frustum_creatures": {
                "min": stats.frustum.complete_range().map(|range| range[0]),
                "max": stats.frustum.complete_range().map(|range| range[1]),
                "sampled_frames": stats.frustum.frames,
                "unavailable_frames": stats.frustum.unavailable,
            },
            "mesh_entities": drawn.meshes.iter().count(),
            "cave_materials": timings.cave_materials.as_deref().map(Assets::len),
            "baked_cave_materials": timings.cave_materials.as_deref().map(|materials| {
                materials.iter().filter(|(_, material)| {
                    let surface = &material.extension;
                    surface.params.light.y == 1.0 && surface.lattice.is_some() && surface.sums.is_some()
                }).count()
            }),
            "visible_geometry": drawn.visible_geometry(),
            "mesh_detail": drawn.mesh_detail(),
            "directional_casters": drawn.directional_casters(),
            "directional_casters_rejected": timings.rejected.as_deref().map(|count| count.0),
            "skinned_meshes": drawn.skinned.iter().count(),
            "point_lights": drawn.lamps.iter().count(),
            "ground_contacts": drawn.contacts.iter().filter(|v| v.get()).count(),
            "max_glow_range": drawn.glows.iter().map(|light| light.range).reduce(f32::max),
            "shadowed_lights": drawn.lamps.iter().filter(|lamp| lamp.shadow_maps_enabled).count(),
            "posed_rigs": stats.rigs,
            "hip_wearer_frames": stats.hip_wearer_frames,
            "hip_fit_frames": stats.hip_fit_frames,
            "hip_reuse_frames": stats.hip_reuse_frames,
            "hip_bound_reuse_frames": stats.hip_bound_reuse_frames,
            "cloak_wearer_frames": stats.cloak_wearer_frames,
            "cloak_fit_frames": stats.cloak_fit_frames,
            "cloak_reuse_frames": stats.cloak_reuse_frames,
            "skinned_cloak_frames": stats.skinned_cloak_frames,
            "motion_ms_per_frame": {
                "pose": per_frame(stats.motion_ms)[0], "robes": per_frame(stats.motion_ms)[1],
                "drapes": per_frame(stats.motion_ms)[2], "hair": per_frame(stats.motion_ms)[3],
            },
            "hair_chain_solves": stats.hair_chain_solves,
            "hair_distant_solves": stats.hair_distant_solves,
            "hair_wearer_frames": stats.hair_wearer_frames,
            "hair_contact_frames": stats.hair_contact_frames,
            "hair_idle_deferrals": stats.hair_idle_deferrals,
            "hair_mesh_reuses": stats.hair_mesh_reuses,
            "hair_ms_per_frame": per_frame(stats.hair_ms),
            "passes_ms": passes(&diagnostics),
            "pipeline_ms": stats.pipeline.report(),
            "slowest_render_interval_ms": stats.pipeline.slowest_render_interval(),
            "asset_work": stats.pipeline.asset_work(),
        })
    );
    exit.write(AppExit::Success);
}

/// Recent average GPU and CPU time of each render pass, from Bevy's render
/// diagnostics; empty where the device cannot time passes.
fn passes(
    diagnostics: &bevy::diagnostic::DiagnosticsStore,
) -> serde_json::Map<String, serde_json::Value> {
    let mut passes: Vec<_> = diagnostics
        .iter()
        .filter_map(|d| {
            let path = d.path().as_str();
            let pass = path.strip_prefix("render/")?;
            Some((pass.to_owned(), d.average()?))
        })
        .collect();
    passes.sort_by(|a, b| a.0.cmp(&b.0));
    passes
        .into_iter()
        .map(|(pass, ms)| (pass, serde_json::json!((ms * 100.0).round() / 100.0)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, Default)]
    struct Observed(Option<usize>);

    fn observe(drawn: Drawn, mut observed: ResMut<Observed>) {
        observed.0 = drawn.frustum_creatures();
    }

    #[test]
    fn uneven_frames_show_in_the_jitter_and_not_the_mean() {
        let even = [16.0; 8];
        let paired = [2.0, 30.0, 2.0, 30.0, 2.0, 30.0, 2.0, 30.0];
        let mean = |frames: &[f32]| summarize(frames).unwrap().mean_ms;
        assert_eq!(mean(&even), mean(&paired));
        assert_eq!(jitter_ms(&even), 0.0);
        assert_eq!(jitter_ms(&paired), 28.0);
        assert_eq!(jitter_ms(&[16.0]), 0.0);
    }

    #[test]
    fn directional_stats_exclude_loose_meshes_and_unrelated_views() {
        use bevy::camera::visibility::{CascadesVisibleEntities, VisibleMeshEntities};
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let view = camera(&mut world, &[], true);
        let inactive = camera(&mut world, &[], false);
        let part = world
            .spawn((Mesh3d::default(), creatures::BodySurface))
            .id();
        let decor = world.spawn(Mesh3d::default()).id();
        let mut cascades = CascadesVisibleEntities::default();
        cascades.entities.insert(
            view,
            vec![
                VisibleMeshEntities {
                    entities: vec![decor],
                },
                VisibleMeshEntities {
                    entities: vec![part, decor],
                },
            ],
        );
        cascades.entities.insert(inactive, vec![]);
        let key = world
            .spawn((
                DirectionalLight {
                    shadow_maps_enabled: true,
                    ..default()
                },
                cascades,
            ))
            .id();
        let read = |drawn: Drawn| drawn.directional_casters();
        assert_eq!(world.run_system_once(read).unwrap(), Some(vec![0, 1]));
        world
            .get_mut::<DirectionalLight>(key)
            .unwrap()
            .shadow_maps_enabled = false;
        assert_eq!(world.run_system_once(read).unwrap(), None);
    }

    fn actor(world: &mut World) -> Entity {
        let label = world.spawn_empty().id();
        let ring = world.spawn_empty().id();
        world
            .spawn(ActorBody {
                appearance: crate::creatures::BodyAppearance::new(
                    CreatureModel::Placeholder,
                    None,
                    None,
                ),
                appearance_key: "fixture".into(),
                wearing: Default::default(),
                hostile: false,
                goal: Vec3::ZERO,
                walk: default(),
                own: false,
                label,
                ring,
                name: String::new(),
                height: 1.0,
            })
            .id()
    }

    fn camera(world: &mut World, meshes: &[Entity], active: bool) -> Entity {
        let mut visible = VisibleEntities::default();
        for &entity in meshes {
            visible.push(entity, std::any::TypeId::of::<Mesh3d>());
        }
        world
            .spawn((
                Camera3d::default(),
                Camera {
                    is_active: active,
                    ..default()
                },
                visible,
            ))
            .id()
    }

    #[test]
    fn visible_geometry_counts_instances_and_reports_unknown_handles() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let handle = meshes.add(Cuboid::default());
        let mut geometry = Geometry::default();
        geometry.0.insert(handle.id(), 12);
        world.insert_resource(geometry);
        let root = actor(&mut world);
        world.get_mut::<ActorBody>(root).unwrap().own = true;
        let joint = world.spawn(ChildOf(root)).id();
        let parts = [0, 1, 2].map(|_| {
            world
                .spawn((
                    Mesh3d(handle.clone()),
                    creatures::BodySurface,
                    ChildOf(joint),
                ))
                .id()
        });
        let prop = world.spawn(Mesh3d(handle)).id();
        let missing = world.spawn(Mesh3d::default()).id();
        camera(&mut world, &[parts[0], parts[1], prop, missing], true);
        let report = world
            .run_system_once(|drawn: Drawn| drawn.visible_geometry())
            .unwrap()
            .unwrap();
        assert_eq!(
            report,
            serde_json::json!({"triangles":{"player_body":24,"world":12},"missing":1})
        );
        camera(&mut world, &[], true);
        assert!(world
            .run_system_once(|drawn: Drawn| drawn.visible_geometry())
            .unwrap()
            .is_none());
    }

    #[test]
    fn camera_body_count_deduplicates_parts_and_excludes_offscreen_and_loose_bounds() {
        let mut app = App::new();
        app.init_resource::<Observed>().add_systems(Update, observe);
        let world = app.world_mut();
        let a = actor(world);
        let b = actor(world);
        let offscreen = actor(world);
        let loose_only = actor(world);
        let joint = world.spawn(ChildOf(a)).id();
        let part = world
            .spawn((Mesh3d::default(), creatures::BodySurface, ChildOf(joint)))
            .id();
        let other_part = world
            .spawn((Mesh3d::default(), creatures::BodySurface, ChildOf(a)))
            .id();
        world
            .entity_mut(b)
            .insert((Mesh3d::default(), creatures::BodySurface));
        let loose = world
            .spawn((
                Mesh3d::default(),
                creatures::BodySurface,
                ChildOf(loose_only),
                picking::LooseBounds,
            ))
            .id();
        let ring = world
            .spawn((Mesh3d::default(), ChildOf(loose_only), GroundDecoration))
            .id();
        let prop = world
            .spawn((Mesh3d::default(), creatures::BodySurface))
            .id();
        let held_prop = world.spawn((Mesh3d::default(), ChildOf(loose_only))).id();
        let label = world.spawn(ChildOf(loose_only)).id();
        // This isolated App has no visibility plugin to register mesh requirements.
        let offscreen_part = world
            .spawn((
                Mesh3d::default(),
                ViewVisibility::HIDDEN,
                ChildOf(offscreen),
            ))
            .id();
        use bevy::camera::visibility::SetViewVisibility;
        // Global visibility can come from another camera or a shadow view.
        world
            .entity_mut(offscreen_part)
            .get_mut::<ViewVisibility>()
            .unwrap()
            .set_visible();
        camera(
            world,
            &[part, other_part, b, loose, ring, prop, held_prop, label],
            true,
        );
        camera(world, &[offscreen_part], false);
        assert_eq!(world.query::<&ActorBody>().iter(world).count(), 4);
        app.update();
        assert_eq!(app.world().resource::<Observed>().0, Some(2));
    }

    #[test]
    fn portrait_camera_does_not_change_the_exploration_frustum_count() {
        let mut app = App::new();
        app.init_resource::<Observed>().add_systems(Update, observe);
        let body = actor(app.world_mut());
        let part = app
            .world_mut()
            .spawn((Mesh3d::default(), creatures::BodySurface, ChildOf(body)))
            .id();
        camera(app.world_mut(), &[part], true);
        app.update();
        assert_eq!(
            app.world().resource::<Observed>().0,
            Some(1),
            "positive world-camera fixture"
        );
        let portrait = camera(app.world_mut(), &[], true);
        app.world_mut()
            .entity_mut(portrait)
            .insert(crate::portrait::PortraitCamera);
        app.update();
        assert_eq!(
            app.world().resource::<Observed>().0,
            Some(1),
            "the portrait is not another exploration view"
        );
    }

    #[test]
    fn camera_body_count_distinguishes_zero_missing_and_ambiguous_views() {
        let mut app = App::new();
        app.init_resource::<Observed>().add_systems(Update, observe);
        app.update();
        assert_eq!(app.world().resource::<Observed>().0, None);
        let first = camera(app.world_mut(), &[], false);
        app.update();
        assert_eq!(app.world().resource::<Observed>().0, None);
        app.world_mut()
            .entity_mut(first)
            .get_mut::<Camera>()
            .unwrap()
            .is_active = true;
        app.update();
        assert_eq!(app.world().resource::<Observed>().0, Some(0));
        camera(app.world_mut(), &[], true);
        app.update();
        assert_eq!(app.world().resource::<Observed>().0, None);
    }

    #[test]
    fn camera_body_count_handles_one_hundred_composed_actors() {
        let mut app = App::new();
        app.init_resource::<Observed>().add_systems(Update, observe);
        let world = app.world_mut();
        let mut visible = Vec::new();
        for _ in 0..101 {
            let body = actor(world);
            let joint = world.spawn(ChildOf(body)).id();
            for _ in 0..3 {
                visible.push(
                    world
                        .spawn((Mesh3d::default(), creatures::BodySurface, ChildOf(joint)))
                        .id(),
                );
            }
        }
        camera(world, &visible, true);
        app.update();
        assert_eq!(app.world().resource::<Observed>().0, Some(101));
    }

    #[test]
    fn camera_window_retains_the_minimum_and_rejects_incomplete_samples() {
        let mut window = FrustumWindow::default();
        assert_eq!(window.complete_range(), None);
        for count in [101, 103, 99, 102] {
            window.record(Some(count));
        }
        assert_eq!(window.complete_range(), Some([99, 103]));
        assert_eq!(window.frames, 4);
        window.record(None);
        window.record(Some(101));
        assert_eq!(window.complete_range(), None);
        assert_eq!((window.frames, window.unavailable), (6, 1));
        let mut empty = FrustumWindow::default();
        empty.record(Some(0));
        assert_eq!(empty.complete_range(), Some([0, 0]));
    }

    #[test]
    fn frame_budgets_count_long_intervals_once_and_exclude_exact_deadlines() {
        let samples = [10.0, 1000.0 / 60.0, 20.0, 1000.0 / 30.0, 99.0];
        assert_eq!(over_budget(&samples, 60.0), 3);
        assert_eq!(over_budget(&samples, 30.0), 1);
    }

    #[test]
    fn timing_waits_for_models_and_restarts_if_loading_or_failure_interrupts_it() {
        use bevy::{ecs::system::SystemState, time::TimeUpdateStrategy};
        use std::time::Duration;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<AppExit>()
            .init_resource::<Game>()
            .init_resource::<bevy::diagnostic::DiagnosticsStore>()
            .insert_resource(FrameStats::new(100.0))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )))
            .add_systems(Update, frame_stats);
        app.world_mut().resource_mut::<Game>().view = Some(crate::test_support::view(0));
        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(props::PropMaterials::new(&mut materials));
        let mut meshes = Assets::<Mesh>::default();
        let parent = app.world_mut().spawn_empty().id();
        let mut state = SystemState::<Commands>::new(app.world_mut());
        creatures::loading::request(
            &mut state.get_mut(app.world_mut()).unwrap(),
            &mut library,
            &mut meshes,
            parent,
            &Look::of(CreatureModel::Human, 17),
        );
        state.apply(app.world_mut());
        for _ in 0..120 {
            app.update();
        }
        assert!(
            app.world().resource::<FrameStats>().timing_since.is_none(),
            "eggs cannot qualify steady-state model timing"
        );
        app.world_mut().entity_mut(parent).despawn();
        for _ in 0..90 {
            app.update();
        }
        assert!(
            !app.world().resource::<FrameStats>().frames_ms.is_empty(),
            "ready-scene positive control must reach timing"
        );
        let ready = app
            .world()
            .resource::<FrameStats>()
            .models_ready_ms
            .unwrap();
        assert!((ready - 12_000.).abs() < 1., "ready after {ready} ms");
        app.world_mut().spawn(creatures::loading::LoadFailed);
        app.update();
        let stats = app.world().resource::<FrameStats>();
        assert!(stats.timing_since.is_none());
        assert!(stats.models_ready_ms.is_none());
        assert!(
            stats.frames_ms.is_empty(),
            "a failed model cannot leave a qualified timing window"
        );
    }

    #[test]
    fn summaries_use_nearest_rank_percentiles() {
        let frames: Vec<f32> = (1..=100).map(|ms| ms as f32).collect();
        let summary = summarize(&frames).unwrap();
        assert_eq!(summary.frames, 100);
        assert_eq!(summary.mean_ms, 50.5);
        assert_eq!(
            (
                summary.p50_ms,
                summary.p95_ms,
                summary.p99_ms,
                summary.max_ms
            ),
            (50.0, 95.0, 99.0, 100.0)
        );
        assert_eq!(summarize(&[7.0]).unwrap().p95_ms, 7.0);
        assert!(summarize(&[]).is_none());
    }
}
