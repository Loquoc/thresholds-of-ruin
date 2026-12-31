//! Shared renderer setup for live play and the offline showcases.
use bevy::{
    anti_alias::fxaa::Fxaa,
    app::PluginGroupBuilder,
    pbr::{ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel},
    prelude::*,
    render::{
        render_resource::PollType,
        renderer::{RenderAdapterInfo, RenderDevice},
        settings::{Backends, Dx12Compiler, WgpuSettings},
        Render, RenderApp, RenderPlugin, RenderSystems,
    },
};
use std::path::{Path, PathBuf};
use wgpu_types::{Backend, DeviceType};

/// Common vertex layout for untextured, vertex-painted triangles. Keeping
/// crystals and model accents identical lets both use the same PBR pipeline.
pub(super) fn painted_triangles(
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
) -> Mesh {
    use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

/// For previews and captures: a pipeline is ready on the frame that needs it.
pub(super) fn plugins() -> PluginGroupBuilder {
    plugins_compiling(true)
}

/// For the game: pipelines compile on other threads. The warm-up holds the
/// first world back until its own are ready, so the title keeps moving and no
/// world is drawn without its meshes. A pipeline the warm-up missed delays
/// only what is drawn with it, never the frame.
pub(super) fn live_plugins() -> PluginGroupBuilder {
    plugins_compiling(false)
}

fn plugins_compiling(synchronous: bool) -> PluginGroupBuilder {
    let requested_compiler =
        std::env::var_os("WGPU_DX12_COMPILER").map(|value| value.to_string_lossy().into_owned());
    let settings = platform_settings(
        WgpuSettings::default(),
        std::env::consts::OS,
        std::env::var_os("WGPU_BACKEND").is_some(),
    );
    let settings = adjacent_shader_compiler(
        settings,
        cfg!(target_os = "windows"),
        requested_compiler.is_some(),
    );
    let compiler_log = ShaderCompilerLog {
        requested: requested_compiler,
        selected: settings.dx12_shader_compiler.clone(),
    };
    DefaultPlugins
        .set(RenderPlugin {
            render_creation: settings.into(),
            synchronous_pipeline_compilation: synchronous,
            ..default()
        })
        .add(crate::surface::brocade::BrocadePlugin)
        .add(SoftwareFramePacingPlugin)
        .add(WindowPacingPlugin)
        .add(SlowFramePlugin)
        .add(compiler_log)
}

/// With `TOR_3D_PROFILE_BUILD=1`, reports each long rendered frame and the
/// pipelines first needed by it, beside the build lines that explain the rest.
struct SlowFramePlugin;
impl Plugin for SlowFramePlugin {
    fn build(&self, app: &mut App) {
        if crate::props::profile_builds() {
            app.sub_app_mut(RenderApp)
                .add_systems(Render, report_slow_frame.in_set(RenderSystems::Cleanup));
        }
    }
}

const SLOW_FRAME_MS: f64 = 40.0;

fn report_slow_frame(
    cache: Res<bevy::render::render_resource::PipelineCache>,
    mut last: Local<Option<std::time::Instant>>,
    mut known: Local<usize>,
) {
    use bevy::render::render_resource::PipelineDescriptor;
    use bevy::shader::ShaderDefVal;
    let now = std::time::Instant::now();
    let ms = last
        .replace(now)
        .map_or(0.0, |last| (now - last).as_secs_f64() * 1000.0);
    let before = std::mem::replace(&mut *known, cache.pipelines().count());
    if ms < SLOW_FRAME_MS {
        return;
    }
    eprintln!("3d_slow_frame ms={ms:.1} new_pipelines={}", *known - before);
    for pipeline in cache.pipelines().skip(before) {
        if let PipelineDescriptor::RenderPipelineDescriptor(render) = &pipeline.descriptor {
            let mut defs: Vec<_> = render
                .fragment
                .iter()
                .flat_map(|f| &f.shader_defs)
                .map(|def| match def {
                    ShaderDefVal::Bool(name, true) => name.to_string(),
                    other => format!("{other:?}"),
                })
                .collect();
            defs.sort_unstable();
            eprintln!(
                "3d_new_pipeline label={:?} shader={:?} attributes={} samples={} defs={}",
                render.label,
                render.fragment.as_ref().map(|f| f.shader.id()),
                render
                    .vertex
                    .buffers
                    .iter()
                    .map(|b| b.attributes.len())
                    .sum::<usize>(),
                render.multisample.count,
                defs.join(","),
            );
        }
    }
}

// Software DX12 and Vulkan can submit frames faster than they execute them,
// retaining per-frame bind groups until the adapter runs out of resources.
// Hardware adapters and other backends retain normal pipelined rendering.
struct SoftwareFramePacingPlugin;
impl Plugin for SoftwareFramePacingPlugin {
    fn build(&self, app: &mut App) {
        app.sub_app_mut(RenderApp).add_systems(
            Render,
            wait_for_software_frame.in_set(RenderSystems::Cleanup),
        );
    }
}

/// Bevy drives a window without focus from a 60 Hz timer. Windows rounds such
/// waits to its own clock, so frames arrive in pairs and every movement
/// stutters beside a chat or a second screen. The display paces a visible
/// window; only a minimized one, which draws nothing, needs a timer.
struct WindowPacingPlugin;
impl Plugin for WindowPacingPlugin {
    fn build(&self, app: &mut App) {
        // Android suspends an app that is out of sight.
        if cfg!(not(target_os = "android")) {
            app.insert_resource(bevy::winit::WinitSettings::continuous())
                .add_systems(Last, pace_windows);
        }
    }
}

fn pace_windows(windows: Query<&Window>, mut settings: ResMut<bevy::winit::WinitSettings>) {
    use bevy::winit::UpdateMode;
    let visible = windows
        .iter()
        .any(|window| window.physical_width() > 0 && window.physical_height() > 0);
    let mode = if visible {
        UpdateMode::Continuous
    } else {
        UpdateMode::reactive_low_power(std::time::Duration::from_secs_f64(1.0 / 60.0))
    };
    if settings.unfocused_mode != mode {
        settings.focused_mode = mode;
        settings.unfocused_mode = mode;
    }
}

fn needs_frame_wait(device_type: DeviceType, backend: Backend) -> bool {
    device_type == DeviceType::Cpu && matches!(backend, Backend::Dx12 | Backend::Vulkan)
}

fn wait_for_software_frame(device: Res<RenderDevice>, adapter: Res<RenderAdapterInfo>) {
    if needs_frame_wait(adapter.device_type, adapter.backend) {
        let _ = device.poll(PollType::wait_indefinitely());
    }
}

/// Log after DefaultPlugins installs its subscriber, rather than while the
/// plugin group is still being assembled.
struct ShaderCompilerLog {
    requested: Option<String>,
    selected: Dx12Compiler,
}

impl Plugin for ShaderCompilerLog {
    fn build(&self, _app: &mut App) {
        if cfg!(target_os = "windows") {
            info!(
                "DX12 shader compiler requested={} selected={:?}",
                self.requested.as_deref().unwrap_or("auto"),
                self.selected,
            );
        }
    }
}

fn adjacent_shader_compiler(
    mut settings: WgpuSettings,
    windows: bool,
    explicit: bool,
) -> WgpuSettings {
    if !windows || explicit || matches!(settings.dx12_shader_compiler, Dx12Compiler::StaticDxc) {
        return settings;
    }
    // Compiler discovery must not depend on the launcher's working directory.
    // A distribution without the optional pair retains the built-in compiler.
    // FXC compiles the shadowed PBR shader into code several times slower on
    // the GPU (a crowd's opaque pass took 10 ms rather than 2), so a pair
    // shipped beside the executable wins, then the newest installed Windows
    // SDK's; FXC remains only where neither exists.
    let mut directories: Vec<PathBuf> = std::env::current_exe()
        .ok()
        .and_then(|executable| executable.parent().map(Path::to_path_buf))
        .into_iter()
        .collect();
    if let Some(programs) = std::env::var_os("ProgramFiles(x86)") {
        directories.extend(sdk_compiler_directories(
            &Path::new(&programs).join(r"Windows Kits\10\bin"),
        ));
    }
    settings.dx12_shader_compiler = discover_dxc(&directories).unwrap_or(Dx12Compiler::Fxc);
    settings
}

/// The x64 tool directories of a Windows SDK `bin` directory, newest first.
fn sdk_compiler_directories(bin: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(bin) else {
        return Vec::new();
    };
    let mut versions: Vec<(Vec<u32>, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let version = name
                .split('.')
                .map(str::parse)
                .collect::<Result<Vec<u32>, _>>()
                .ok()?;
            Some((version, entry.path().join("x64")))
        })
        .collect();
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    versions
        .into_iter()
        .map(|(_, directory)| directory)
        .collect()
}

/// Require a complete SDK or packaged pair. wgpu takes only the compiler path.
fn discover_dxc(directories: &[PathBuf]) -> Option<Dx12Compiler> {
    directories.iter().find_map(|directory| {
        let compiler = directory.join("dxcompiler.dll");
        let validator = directory.join("dxil.dll");
        (compiler.is_file() && validator.is_file()).then(|| Dx12Compiler::DynamicDxc {
            dxc_path: compiler.to_string_lossy().into_owned(),
        })
    })
}

/// Shared silhouette and contact shading for live play and both previews.
pub(super) fn camera_antialiasing() -> impl Bundle {
    // A single-sample target avoids the invalid DX12 software-adapter resolve.
    // Bevy's post-process FXAA keeps procedural silhouettes antialiased.
    // Occlusion restores depth at collars, overlapping limbs, armour seams and
    // foot contacts without darkening the lit faces or washing out their colour.
    // The engine adds depth/normal prepasses and skips SSAO on unsupported GPUs.
    (
        Msaa::Off,
        Fxaa::default(),
        ScreenSpaceAmbientOcclusion {
            quality_level: ScreenSpaceAmbientOcclusionQualityLevel::High,
            // Match the small gaps in our roughly human-scale procedural cast
            // rather than treating narrow garment layers as thick solids.
            constant_object_thickness: 0.12,
            ..default()
        },
    )
}

fn platform_settings(mut settings: WgpuSettings, os: &str, explicit: bool) -> WgpuSettings {
    // A Vulkan allocation can otherwise reserve another 128 MiB block
    // while model uploads and transient render targets overlap on tablets.
    if os == "android" {
        settings.memory_hints = wgpu_types::MemoryHints::MemoryUsage;
    }
    // Prefer the native Windows backend. Retain Bevy's explicit backend
    // override and its normal platform defaults elsewhere.
    if os == "windows" && !explicit {
        settings.backends = Some(Backends::DX12);
        // On DX12 the indirect path spends more time preparing per-view
        // draws than it saves in the crowd. Keep GPU mesh preprocessing
        // and issue direct draws. An explicit backend retains Bevy defaults.
        settings
            .disabled_features
            .get_or_insert_default()
            .insert(bevy::render::settings::WgpuFeatures::INDIRECT_FIRST_INSTANCE);
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beside a chat or on a second screen the game keeps the display's pace.
    /// Bevy's default drives such a window from a coarse timer.
    #[test]
    fn a_window_without_focus_is_paced_by_the_display() {
        use bevy::winit::{UpdateMode, WinitSettings};
        let mut app = App::new();
        app.add_plugins(WindowPacingPlugin);
        let window = app.world_mut().spawn(Window::default()).id();
        app.update();
        let settings = |app: &App| app.world().resource::<WinitSettings>().clone();
        for focused in [true, false] {
            assert_eq!(settings(&app).update_mode(focused), UpdateMode::Continuous);
        }
        let mut shown = app.world_mut().get_mut::<Window>(window).unwrap();
        shown.resolution.set_physical_resolution(0, 0);
        app.update();
        for focused in [true, false] {
            // Nothing is drawn, so the display no longer holds the loop back.
            assert_ne!(settings(&app).update_mode(focused), UpdateMode::Continuous);
        }
        let mut shown = app.world_mut().get_mut::<Window>(window).unwrap();
        shown.resolution.set_physical_resolution(800, 600);
        app.update();
        assert_eq!(settings(&app).update_mode(false), UpdateMode::Continuous);
    }

    #[test]
    fn software_vulkan_frames_are_bounded_before_next_submission() {
        assert!(needs_frame_wait(DeviceType::Cpu, Backend::Vulkan));
    }

    #[test]
    fn software_frame_wait_is_limited_to_cpu_dx12_and_vulkan() {
        for device in [
            DeviceType::Cpu,
            DeviceType::IntegratedGpu,
            DeviceType::DiscreteGpu,
            DeviceType::VirtualGpu,
            DeviceType::Other,
        ] {
            for backend in [
                Backend::Dx12,
                Backend::Vulkan,
                Backend::Gl,
                Backend::Metal,
                Backend::BrowserWebGpu,
                Backend::Noop,
            ] {
                assert_eq!(
                    needs_frame_wait(device, backend),
                    device == DeviceType::Cpu && matches!(backend, Backend::Dx12 | Backend::Vulkan)
                );
            }
        }
    }

    #[test]
    fn all_camera_modes_use_single_sample_rendering_with_engine_antialiasing() {
        let mut world = World::new();
        let camera = world
            .spawn((Camera3d::default(), camera_antialiasing()))
            .id();
        assert_eq!(world.get::<Msaa>(camera).unwrap().samples(), 1,
            "avoid the invalid uninitialized multisample resolve reported by DirectX12 software rendering");
        assert!(
            world.get::<Fxaa>(camera).unwrap().enabled,
            "silhouettes still need anti-aliasing after tone mapping"
        );
    }

    #[test]
    fn the_first_complete_dxc_pair_is_chosen_from_the_newest_sdk() {
        let root = std::env::current_dir()
            .unwrap()
            .join("target/test-dxc-discovery");
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("bin");
        for (version, files) in [
            ("10.0.17134.0", &["dxcompiler.dll", "dxil.dll"][..]),
            ("10.0.26100.0", &["dxcompiler.dll", "dxil.dll"][..]),
            // Newest, but only half a pair.
            ("10.0.30000.0", &["dxcompiler.dll"][..]),
        ] {
            let directory = bin.join(version).join("x64");
            std::fs::create_dir_all(&directory).unwrap();
            for file in files {
                std::fs::write(directory.join(file), b"").unwrap();
            }
        }
        std::fs::create_dir_all(bin.join("x64")).unwrap();
        let directories = sdk_compiler_directories(&bin);
        assert_eq!(
            directories,
            ["10.0.30000.0", "10.0.26100.0", "10.0.17134.0"].map(|v| bin.join(v).join("x64")),
            "unversioned tool directories are not SDK versions"
        );
        let selected = |directories: &[PathBuf]| match discover_dxc(directories) {
            Some(Dx12Compiler::DynamicDxc { dxc_path }) => PathBuf::from(dxc_path),
            other => panic!("unexpected DXC selection: {other:?}"),
        };
        assert_eq!(
            selected(&directories),
            bin.join("10.0.26100.0/x64/dxcompiler.dll")
        );
        let beside = root.join("beside");
        std::fs::create_dir_all(&beside).unwrap();
        for file in ["dxcompiler.dll", "dxil.dll"] {
            std::fs::write(beside.join(file), b"").unwrap();
        }
        let mut preferred = vec![beside.clone()];
        preferred.extend(directories);
        assert_eq!(selected(&preferred), beside.join("dxcompiler.dll"));
        assert!(discover_dxc(&[root.join("missing")]).is_none());
        assert!(sdk_compiler_directories(&root.join("missing")).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn platform_defaults_preserve_backend_overrides_and_limit_android_allocations() {
        for (os, explicit, expected) in [
            ("windows", false, Backends::DX12),
            ("windows", true, Backends::VULKAN),
            ("linux", false, Backends::VULKAN),
            ("linux", true, Backends::VULKAN),
            ("android", false, Backends::VULKAN),
            ("android", true, Backends::VULKAN),
        ] {
            let settings = platform_settings(
                WgpuSettings {
                    backends: Some(Backends::VULKAN),
                    ..default()
                },
                os,
                explicit,
            );
            assert_eq!(settings.backends, Some(expected));
            assert_eq!(
                settings
                    .disabled_features
                    .unwrap_or_default()
                    .contains(bevy::render::settings::WgpuFeatures::INDIRECT_FIRST_INSTANCE),
                os == "windows" && !explicit,
            );
            assert_eq!(
                matches!(settings.memory_hints, wgpu_types::MemoryHints::MemoryUsage),
                os == "android",
            );
        }
    }
}
