//! Render profiles: how much the client spends drawing each frame.
//!
//! A profile is chosen once at start-up. `full`, the desktop default, keeps
//! every effect and shares baked noise between rock and model materials;
//! `low` is for hardware a long way below a desktop GPU, and is what the
//! experimental Android client uses. Each setting can also be changed alone,
//! which is how a saving is tried before a profile adopts it.
//!
//! There is no player-facing choice yet. Developers pick a profile, and may
//! override single settings, with `TOR_RENDER_PROFILE`, for example
//! `low,scale=0.67,shadows=on`; `TOR_RENDER_REPORT=5` logs frame timing every
//! five seconds.
use crate::cave::CaveMaterial;
use bevy::{
    anti_alias::fxaa::Fxaa,
    camera::Hdr,
    core_pipeline::prepass::{DepthPrepass, NormalPrepass},
    ecs::schedule::{ScheduleLabel, SingleThreadedExecutor},
    pbr::ScreenSpaceAmbientOcclusion,
    post_process::bloom::Bloom,
    prelude::*,
};
pub(crate) use pacer::Pace;
use std::time::Instant;

#[cfg(any(target_os = "android", test))]
mod android;
mod baked;
mod merged;
mod pacer;
mod pointer;
mod post;
#[cfg(test)]
mod tests;

/// Where the rock's surface noise comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RockNoise {
    /// Hashed afresh for every pixel.
    Hashed,
    /// Read from textures baked at start-up: far fewer operations per pixel,
    /// with a pattern that repeats every 16 units, smoother strata and
    /// straighter floor cracks.
    Baked,
}

/// How the rock is lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RockLighting {
    /// The engine's physically based model, highlights included.
    Full,
    /// A matte surface: ambient, point and directional light, no highlights.
    Diffuse,
}

/// How the engine runs its systems.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scheduling {
    /// Spread over the worker threads.
    Parallel,
    /// In turn, on one thread for the game and one for rendering. Handing
    /// hundreds of small systems between threads costs more than it saves.
    Serial,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloakPolicy {
    /// Stagger distant, idle NPCs only.
    Auto,
    /// Always fit the player and share two NPC slots per frame.
    Priority,
    /// One wearer every N frames, or every wearer when N is zero.
    Interval(u32),
}

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct RenderProfile {
    /// Allow reduced creature body meshes at small projected sizes.
    pub lod: bool,
    /// Scale projected NPC mesh size independently of the drawing surface.
    pub lod_scale: f32,
    /// The same scale for the player's own body, which otherwise never drops
    /// below the intermediate meshes.
    pub player_lod: Option<f32>,
    /// Override the automatic joining of rigid limbs into fewer meshes.
    pub rigid_batches: Option<bool>,
    /// Stagger the hip panels of distant resting NPCs.
    pub pace_hips: bool,
    /// The fraction of the screen's width and height that is drawn; the rest
    /// is made up by stretching. Applied on Android only so far.
    pub scale: f32,
    /// Lower the scale by up to a fifth while frames miss thirty a second, and
    /// restore it when they stop missing.
    pub adaptive_scale: bool,
    pub rock_noise: RockNoise,
    pub rock_lighting: RockLighting,
    /// Run each rock face's recipe once into a shared texture instead of for
    /// every pixel of every frame. Needs baked noise and diffuse lighting.
    pub paint_rock: bool,
    pub ambient_occlusion: bool,
    /// Draw depth alone first, so buried rock is never shaded.
    pub depth_prepass: bool,
    pub bloom: bool,
    /// Light the scene in sixteen bits a channel and map it to the screen in a
    /// pass of its own. Bloom needs this; otherwise each surface can map its
    /// own color as it is drawn.
    pub hdr: bool,
    /// Map colors to the screen with a formula instead of a lookup texture.
    pub fitted_tonemap: bool,
    /// Start frames on the display's own tick and hold each for a number of
    /// its refreshes. Applied on Android only.
    pub refreshes: Pace,
    /// Frames that may wait for the display. One more hides a late frame but
    /// can show an action one refresh later.
    pub queue: u32,
    pub antialiasing: bool,
    /// Smooth edges and map colors in one short pass instead of the engine's two.
    pub quick_finish: bool,
    /// Draw the scene in one pass, and finish it with the interface in another.
    pub merged_passes: bool,
    /// Keep the picture in half the memory between passes.
    pub compact_color: bool,
    pub shadows: bool,
    /// Restrict the influence of decorative crystal and creature lights.
    pub local_glows: bool,
    /// Soft contact under grounded actors when real shadows are disabled.
    pub grounding: bool,
    /// Live key light cascades. Both counts cover the same near and far limits.
    pub cascades: usize,
    pub scheduling: Scheduling,
    /// Allow a second background model generator when the pool has room.
    pub parallel_models: bool,
    pub cloaks: CloakPolicy,
    /// Keep the game and render threads on the fastest cores, where the host
    /// can and the cores differ.
    pub pin_threads: bool,
}

/// Keep the most recent complete frame for each tablet refresh. Queuing
/// older frames behind a missed refresh adds another interval on Fire OS.
/// Uncapped measurements still explicitly request the fastest mode.
pub(crate) fn present_mode(android: bool, uncapped: bool) -> bevy::window::PresentMode {
    use bevy::window::PresentMode;
    match (android, uncapped) {
        (_, true) => PresentMode::AutoNoVsync,
        (true, false) => PresentMode::Mailbox,
        (false, false) => PresentMode::Fifo,
    }
}

impl RenderProfile {
    /// Full lighting and effects with precomputed surface noise.
    pub(crate) const fn full() -> Self {
        Self {
            lod: true,
            lod_scale: 1.0,
            player_lod: None,
            rigid_batches: None,
            pace_hips: true,
            scale: 1.0,
            adaptive_scale: false,
            rock_noise: RockNoise::Baked,
            rock_lighting: RockLighting::Full,
            paint_rock: false,
            ambient_occlusion: true,
            depth_prepass: true,
            bloom: true,
            hdr: true,
            fitted_tonemap: false,
            refreshes: Pace::Free,
            // A laptop lowers its clocks until each frame just fits, and a
            // hunt then skipped a refresh several times a second.
            queue: 3,
            antialiasing: true,
            quick_finish: false,
            merged_passes: false,
            compact_color: false,
            shadows: true,
            local_glows: false,
            grounding: false,
            cascades: 3,
            // On Windows the cost of scheduling many short systems exceeds
            // their overlap. The pipelined renderer still runs alongside play.
            scheduling: if cfg!(target_os = "windows") {
                Scheduling::Serial
            } else {
                Scheduling::Parallel
            },
            parallel_models: true,
            cloaks: CloakPolicy::Auto,
            pin_threads: false,
        }
    }

    /// For hardware far below a desktop GPU.
    pub(crate) const fn low() -> Self {
        Self {
            lod: true,
            lod_scale: 0.9,
            player_lod: None,
            rigid_batches: None,
            pace_hips: true,
            scale: 0.5,
            adaptive_scale: true,
            rock_noise: RockNoise::Baked,
            rock_lighting: RockLighting::Diffuse,
            paint_rock: true,
            ambient_occlusion: false,
            depth_prepass: false,
            bloom: false,
            hdr: true,
            fitted_tonemap: false,
            refreshes: Pace::Free,
            queue: 2,
            antialiasing: true,
            quick_finish: true,
            merged_passes: true,
            compact_color: true,
            shadows: false,
            local_glows: true,
            grounding: true,
            cascades: 3,
            scheduling: Scheduling::Serial,
            parallel_models: false,
            cloaks: CloakPolicy::Auto,
            pin_threads: true,
        }
    }

    const fn low_for_platform(android: bool) -> Self {
        let mut profile = Self::low();
        if android {
            // Keep the NPC geometry budget within two refreshes on the
            // tablet without reducing the player's mesh or surface scale.
            // The panel blurs a half-size picture up, which hides facets two or
            // three drawn pixels wide.
            profile.lod_scale = 0.5;
            profile.player_lod = Some(0.5);
            profile.refreshes = Pace::Auto;
            profile.parallel_models = true;
        }
        profile
    }

    pub(crate) const fn for_platform(android: bool) -> Self {
        if android {
            Self::low_for_platform(android)
        } else {
            Self::full()
        }
    }

    /// The platform's profile, changed by a comma-separated list of profile
    /// names and `key=value` settings.
    pub(crate) fn parse(android: bool, text: &str) -> Result<Self, String> {
        let mut profile = Self::for_platform(android);
        for entry in text.split(',').map(str::trim).filter(|e| !e.is_empty()) {
            let Some((key, value)) = entry.split_once('=') else {
                profile = match entry {
                    "full" => Self::full(),
                    "low" => Self::low_for_platform(android),
                    _ => return Err(format!("Unknown render profile `{entry}`")),
                };
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            let invalid = || format!("Invalid render setting `{entry}`");
            let switch = || match value {
                "on" | "1" | "true" => Ok(true),
                "off" | "0" | "false" => Ok(false),
                _ => Err(invalid()),
            };
            match key {
                "scale" => {
                    profile.scale = value
                        .parse()
                        .ok()
                        .filter(|scale| (0.25..=1.0).contains(scale))
                        .ok_or_else(invalid)?;
                }
                "adaptive" => profile.adaptive_scale = switch()?,
                "lod" => profile.lod = switch()?,
                "lod_scale" => {
                    profile.lod_scale = value
                        .parse()
                        .ok()
                        .filter(|scale| (0.5..=1.0).contains(scale))
                        .ok_or_else(invalid)?;
                }
                "rigid_batches" => {
                    profile.rigid_batches = if value == "auto" {
                        None
                    } else {
                        Some(switch()?)
                    };
                }
                "pace_hips" => profile.pace_hips = switch()?,
                "noise" => {
                    profile.rock_noise = match value {
                        "hashed" => RockNoise::Hashed,
                        "baked" => RockNoise::Baked,
                        _ => return Err(invalid()),
                    };
                }
                "lighting" => {
                    profile.rock_lighting = match value {
                        "full" => RockLighting::Full,
                        "diffuse" => RockLighting::Diffuse,
                        _ => return Err(invalid()),
                    };
                }
                "paint" => profile.paint_rock = switch()?,
                "occlusion" => profile.ambient_occlusion = switch()?,
                "prepass" => profile.depth_prepass = switch()?,
                "bloom" => profile.bloom = switch()?,
                "hdr" => profile.hdr = switch()?,
                "tonemap" => {
                    profile.fitted_tonemap = match value {
                        "fitted" => true,
                        "tony" => false,
                        _ => return Err(invalid()),
                    };
                }
                "queue" => {
                    profile.queue = match value {
                        "1" => 1,
                        "2" => 2,
                        "3" => 3,
                        _ => return Err(invalid()),
                    };
                }
                "refreshes" => {
                    profile.refreshes = match value {
                        "off" => Pace::Free,
                        "auto" => Pace::Auto,
                        "1" => Pace::Held(1),
                        "2" => Pace::Held(2),
                        _ => return Err(invalid()),
                    };
                }
                "player_lod" => {
                    profile.player_lod = if value == "off" {
                        None
                    } else {
                        Some(
                            value
                                .parse()
                                .ok()
                                .filter(|scale| (0.5..=1.0).contains(scale))
                                .ok_or_else(invalid)?,
                        )
                    };
                }
                "antialiasing" => profile.antialiasing = switch()?,
                "quick_finish" => profile.quick_finish = switch()?,
                "merged_passes" => profile.merged_passes = switch()?,
                "compact_color" => profile.compact_color = switch()?,
                "shadows" => profile.shadows = switch()?,
                "local_glows" => profile.local_glows = switch()?,
                "grounding" => profile.grounding = switch()?,
                "cascades" => {
                    profile.cascades = match value {
                        "2" => 2,
                        "3" => 3,
                        _ => return Err(invalid()),
                    };
                }
                "parallel_models" => profile.parallel_models = switch()?,
                "scheduling" => {
                    profile.scheduling = match value {
                        "parallel" => Scheduling::Parallel,
                        "serial" => Scheduling::Serial,
                        _ => return Err(invalid()),
                    };
                }
                "cloaks" => {
                    profile.cloaks = match value {
                        "auto" => CloakPolicy::Auto,
                        "priority" => CloakPolicy::Priority,
                        _ => CloakPolicy::Interval(value.parse().map_err(|_| invalid())?),
                    };
                }
                "pin" => profile.pin_threads = switch()?,
                _ => return Err(format!("Unknown render setting `{key}`")),
            }
        }
        Ok(profile)
    }

    /// Serial schedules still dispatch parallel work inside transform and
    /// visibility systems. On the tablet those workers can starve the main
    /// thread during propagation. Keep I/O on its own pool.
    pub(crate) fn task_pools(&self, android: bool) -> bevy::app::TaskPoolPlugin {
        let mut pools = bevy::app::TaskPoolPlugin::default();
        if android && self.scheduling == Scheduling::Serial {
            pools.task_pool_options.compute.max_threads = 1;
            if self.parallel_models {
                // Eight cores normally get two async threads, which leaves
                // only one generator after reserving a thread for hair.
                // Scale with the device so smaller pools stay single-worker.
                pools.task_pool_options.async_compute.percent = 3.0 / 8.0;
            }
        }
        pools
    }

    /// The platform's profile with any `TOR_RENDER_PROFILE` changes.
    pub(crate) fn from_environment() -> Result<Self, String> {
        Self::parse(
            cfg!(target_os = "android"),
            &std::env::var("TOR_RENDER_PROFILE").unwrap_or_default(),
        )
    }

    /// Whether figures use the short shader for unshadowed lights.
    pub(crate) fn compact_figures(&self) -> bool {
        self.rock_lighting == RockLighting::Diffuse && !self.shadows && !self.ambient_occlusion
    }

    pub(crate) fn paints_rock(&self) -> bool {
        self.paint_rock
            && self.rock_noise == RockNoise::Baked
            && self.rock_lighting == RockLighting::Diffuse
    }

    /// The two switches the rock shader reads from `CaveParams::light`.
    fn rock_switches(&self) -> Vec2 {
        Vec2::new(
            f32::from(u8::from(self.rock_noise == RockNoise::Baked)),
            f32::from(u8::from(self.rock_lighting == RockLighting::Diffuse)),
        )
    }
}

/// Lowers the drawn scale while frames miss thirty a second, and tries the
/// chosen scale again once they have kept pace for a while.
// Driven only where the scale is applied, which is Android so far.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
#[derive(Resource, Debug)]
pub(crate) struct ScaleGovernor {
    /// Five-percent steps below the selected linear scale.
    step: u8,
    /// Seconds of steady pace needed before a larger picture is tried again.
    patience: f64,
    steady: f64,
    steady_frames: f64,
    /// Previous working step while trying a larger picture.
    trial_from: Option<u8>,
    /// The last window was a stall.
    stalled: bool,
}

impl Default for ScaleGovernor {
    fn default() -> Self {
        Self {
            step: 0,
            patience: Self::PATIENCE,
            steady: 0.0,
            steady_frames: 0.0,
            trial_from: None,
            stalled: false,
        }
    }
}

#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
impl ScaleGovernor {
    const PATIENCE: f64 = 15.0;
    /// A window slower than this missed the pace of thirty frames a second.
    const MISSED_MS: f64 = 35.0;
    /// Hold the current scale near 30 FPS. A trial needs sustained headroom.
    const RECOVERY_MS: f64 = 33.0;
    // A five-percent drop removes about a tenth of the fragment work.
    // At 25 fps or below take two steps to catch up promptly.
    const SLOW_MS: f64 = 40.0;
    const MAX_STEP: u8 = 4;
    /// A stall this long, such as loading, says nothing about drawing. A
    /// second one in a row does: that is what drawing far too much looks like.
    const STALLED_MS: f64 = 100.0;

    pub(crate) fn scale(&self, profile: &RenderProfile) -> f32 {
        profile.scale * (1.0 - 0.05 * f32::from(self.step))
    }

    /// Starts afresh at a size the pacer chose.
    fn set_step(&mut self, step: u8) {
        *self = Self {
            step: step.min(Self::MAX_STEP),
            ..Self::default()
        };
    }

    /// Takes the mean frame time over a window of `seconds`; returns whether
    /// the scale changed.
    fn observe(&mut self, mean_ms: f64, seconds: f64) -> bool {
        let again = std::mem::replace(&mut self.stalled, mean_ms > Self::STALLED_MS);
        if self.stalled && !again {
            return false;
        }
        if mean_ms > Self::MISSED_MS {
            let drop = if mean_ms >= Self::SLOW_MS { 2 } else { 1 };
            let mut next = (self.step + drop).min(Self::MAX_STEP);
            if let Some(previous) = self.trial_from.take() {
                // Keep the last working resolution available during a trial.
                next = next.min(previous);
                self.patience = (self.patience * 2.0).min(120.0);
            }
            self.steady = 0.0;
            self.steady_frames = 0.0;
            let changed = next != self.step;
            self.step = next;
            return changed;
        }
        if self.step == 0 && self.trial_from.is_none() {
            return false;
        }
        self.steady += seconds;
        self.steady_frames += seconds * 1000.0 / mean_ms;
        if self.trial_from.is_some() && self.steady >= 6.0 {
            self.trial_from = None;
            self.patience = Self::PATIENCE;
        }
        if self.step > 0 && self.steady >= self.patience {
            let average = self.steady * 1000.0 / self.steady_frames;
            self.steady = 0.0;
            self.steady_frames = 0.0;
            if average > Self::RECOVERY_MS {
                return false;
            }
            self.trial_from = Some(self.step);
            // Recover to the next ten-percent boundary, even from a half step.
            self.step -= if self.step.is_multiple_of(2) { 2 } else { 1 };
            return true;
        }
        false
    }
}

/// A scene camera the profile has already adjusted.
#[derive(Component)]
struct Profiled;

/// The baked rock textures, once any material needs them.
#[derive(Resource, Default)]
pub(crate) struct Baked {
    volumes: Option<(Handle<Image>, Handle<Image>)>,
    stone_gaps: Option<Handle<Image>>,
}

impl Baked {
    pub(crate) fn cached_sums(&self) -> Option<&Handle<Image>> {
        self.volumes.as_ref().map(|(_, sums)| sums)
    }

    pub(crate) fn sums(&mut self, images: &mut Assets<Image>) -> Handle<Image> {
        self.textures(images).1.clone()
    }

    fn textures(&mut self, images: &mut Assets<Image>) -> &(Handle<Image>, Handle<Image>) {
        self.volumes.get_or_insert_with(|| {
            (
                images.add(baked::lattice_image()),
                images.add(baked::sums_image()),
            )
        })
    }
}

/// Seconds between frame-timing reports.
#[derive(Resource)]
struct Report(f64);

/// Frame timing gathered since the last report.
#[derive(Resource, Default)]
struct Meter {
    since: f64,
    frames: u32,
    slowest: f64,
    began: Option<Instant>,
    work: f64,
}

pub(crate) fn plugin(profile: RenderProfile) -> impl Plugin {
    ProfilePlugin(profile)
}

struct ProfilePlugin(RenderProfile);

impl Plugin for ProfilePlugin {
    fn build(&self, app: &mut App) {
        let profile = self.0;
        info!("Render profile: {profile:?}");
        app.insert_resource(profile)
            .init_resource::<ScaleGovernor>()
            .init_resource::<pacer::Pacer>()
            .init_resource::<Baked>();
        if profile.paints_rock() {
            if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
                render.insert_resource(crate::cave::atlas::paint::Wanted);
            }
        }
        if profile.scheduling == Scheduling::Serial {
            for schedule in [
                First.intern(),
                PreUpdate.intern(),
                Update.intern(),
                PostUpdate.intern(),
                Last.intern(),
            ] {
                app.edit_schedule(schedule, |schedule| {
                    schedule.set_executor(SingleThreadedExecutor::new());
                });
            }
            if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
                render.edit_schedule(bevy::render::Render, |schedule| {
                    schedule.set_executor(SingleThreadedExecutor::new());
                });
                render.edit_schedule(ExtractSchedule, |schedule| {
                    schedule.set_executor(SingleThreadedExecutor::new());
                });
            }
        }
        if let CloakPolicy::Interval(interval @ 1..) = profile.cloaks {
            app.insert_resource(crate::creatures::CloakPacing::every(interval));
        }
        if !(profile.ambient_occlusion && profile.bloom && profile.antialiasing)
            || profile.quick_finish
        {
            app.add_systems(Last, cameras);
        }
        if profile.local_glows {
            app.add_systems(
                PostUpdate,
                limit_glows.before(bevy::light::SimulationLightSystems::AssignLightsToClusters),
            );
        }
        if !profile.shadows {
            // Bevy binds at least one depth cube and one directional layer,
            // even with no casters. Keep valid bindings without reserving
            // full-resolution textures that the shaders will never sample.
            app.insert_resource(bevy::light::PointLightShadowMap { size: 4 })
                .insert_resource(bevy::light::DirectionalLightShadowMap { size: 4 })
                .add_systems(Last, lights);
        }
        if profile.rock_switches() != Vec2::ZERO {
            // Input-only apps can install the profile before any renderer.
            app.add_systems(
                Last,
                rock.run_if(resource_exists::<Assets<CaveMaterial>>)
                    .run_if(resource_exists::<Assets<Image>>),
            );
        }
        let report = std::env::var("TOR_RENDER_REPORT")
            .ok()
            .and_then(|seconds| seconds.parse::<f64>().ok())
            .filter(|seconds| *seconds > 0.0);
        if let Some(seconds) = report {
            app.insert_resource(Report(seconds))
                .init_resource::<Meter>()
                .add_systems(First, |mut meter: ResMut<Meter>| {
                    meter.began = Some(Instant::now());
                })
                .add_systems(Last, self::report);
        }
        #[cfg(target_os = "android")]
        android::build(app, &profile);
        post::build(app, &profile);
        pointer::install(app);
        #[cfg(not(target_os = "android"))]
        if profile.scale < 1.0 {
            warn!("A render scale below one is applied on Android only so far");
        }
    }
}

/// Removes the effects the profile leaves out from each scene camera, once.
fn cameras(
    profile: Res<RenderProfile>,
    mut commands: Commands,
    found: Query<(Entity, Has<Hdr>), (With<Camera3d>, Without<Profiled>)>,
) {
    for (entity, in_light) in &found {
        let mut camera = commands.entity(entity);
        camera.insert(Profiled);
        if !profile.ambient_occlusion {
            camera.remove::<(ScreenSpaceAmbientOcclusion, NormalPrepass)>();
            if !profile.depth_prepass {
                camera.remove::<DepthPrepass>();
            }
        }
        if !profile.bloom {
            camera.remove::<Bloom>();
            if !profile.hdr {
                camera.remove::<Hdr>();
            }
        }
        if profile.fitted_tonemap {
            camera.insert(bevy::render::view::Tonemapping::SomewhatBoringDisplayTransform);
        }
        if !profile.antialiasing {
            camera.remove::<Fxaa>();
        } else if profile.quick_finish && profile.hdr && !profile.fitted_tonemap && in_light {
            post::quicken(&mut camera);
        }
    }
}

/// Only decorative sources opt in. The torch, architecture and effects
/// keep their authored reach even when they have the same intensity.
#[derive(Component)]
pub(crate) struct Glow;

/// Smaller light volumes keep distant glows out of the per-pixel light loop.
/// Apply once on installation, including lights awaiting their first relight.
fn limit_glows(mut lights: Query<&mut PointLight, Added<Glow>>) {
    for mut light in &mut lights {
        light.range = light.range.min(2.5);
    }
}

/// Keeps every light from casting shadows.
fn lights(
    mut points: Query<&mut PointLight, Changed<PointLight>>,
    mut suns: Query<&mut DirectionalLight, Changed<DirectionalLight>>,
    mut spots: Query<&mut SpotLight, Changed<SpotLight>>,
) {
    for mut light in &mut points {
        if light.shadow_maps_enabled || light.contact_shadows_enabled {
            light.shadow_maps_enabled = false;
            light.contact_shadows_enabled = false;
        }
    }
    for mut light in &mut suns {
        if light.shadow_maps_enabled || light.contact_shadows_enabled {
            light.shadow_maps_enabled = false;
            light.contact_shadows_enabled = false;
        }
    }
    for mut light in &mut spots {
        if light.shadow_maps_enabled || light.contact_shadows_enabled {
            light.shadow_maps_enabled = false;
            light.contact_shadows_enabled = false;
        }
    }
}

/// Gives every cave material the profile's rock switches and, when it reads
/// them, the baked noise textures.
fn rock(
    profile: Res<RenderProfile>,
    mut baked: ResMut<Baked>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<CaveMaterial>>,
    palette: Option<ResMut<crate::Palette>>,
) {
    let switches = profile.rock_switches();
    let use_noise = profile.rock_noise == RockNoise::Baked;
    let use_gaps = use_noise && profile.rock_lighting == RockLighting::Diffuse;
    let stale: Vec<_> = materials
        .iter()
        .filter(|(_, material)| {
            let light = material.extension.params.light;
            Vec2::new(light.y, light.z) != switches
                || material.extension.lattice.is_some() != use_noise
                || material.extension.stone_gaps.is_some() != use_gaps
        })
        .map(|(id, _)| id)
        .collect();
    if stale.is_empty() {
        return;
    }
    let stone_gaps = use_gaps.then(|| {
        baked
            .stone_gaps
            .get_or_insert_with(|| {
                let map = baked::stone_gaps();
                if crate::props::profile_builds() {
                    eprintln!(
                        "3d_cave_stone_gaps baked format={:?}",
                        map.texture_descriptor.format
                    );
                }
                images.add(map)
            })
            .clone()
    });
    let textures = use_noise.then(|| baked.textures(&mut images));
    if let (Some((lattice, sums)), Some(gaps)) = (textures, &stone_gaps) {
        if let Some(atlas) = palette.and_then(|p| p.into_inner().atlas.as_mut()) {
            atlas.noise = Some([lattice.clone(), sums.clone(), gaps.clone()]);
        }
    }
    for id in stale {
        if let Some(mut material) = materials.get_mut(id) {
            material.extension.params.light.y = switches.x;
            material.extension.params.light.z = switches.y;
            let (lattice, sums) = textures.cloned().unzip();
            material.extension.lattice = lattice;
            material.extension.sums = sums;
            material.extension.stone_gaps = stone_gaps.clone();
        }
    }
}

fn report(
    (profile, governor, every): (Res<RenderProfile>, Res<ScaleGovernor>, Res<Report>),
    time: Res<Time<Real>>,
    mut meter: ResMut<Meter>,
    drawn: Query<&ViewVisibility, With<Mesh3d>>,
    rigs: Query<(), With<crate::creatures::Rig>>,
    points: Query<(), With<PointLight>>,
) {
    let now = time.elapsed_secs_f64();
    meter.frames += 1;
    meter.slowest = meter.slowest.max(time.delta_secs_f64());
    if let Some(began) = meter.began {
        meter.work += began.elapsed().as_secs_f64();
    }
    let seconds = now - meter.since;
    if seconds < every.0 {
        return;
    }
    let frames = f64::from(meter.frames);
    info!(
        "render-report fps {:.1} mean-ms {:.1} slowest-ms {:.1} update-ms {:.1} scale {:.3} creatures {} meshes-drawn {} point-lights {}",
        frames / seconds,
        seconds * 1000.0 / frames,
        meter.slowest * 1000.0,
        meter.work * 1000.0 / frames,
        governor.scale(&profile),
        rigs.iter().count(),
        drawn.iter().filter(|visible| visible.get()).count(),
        points.iter().count(),
    );
    *meter = Meter {
        since: now,
        ..default()
    };
}
