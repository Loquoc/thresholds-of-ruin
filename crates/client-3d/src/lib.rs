//! Prototype 3D client: renders the terrain and entities disclosed to the
//! character. Perception, illumination, and remembered terrain are distinct.
//!
//! The server describes cells in an observer frame that moves with the
//! character. Matching cell keys between views recovers that motion, so the
//! window keeps one steady world and the camera glides after the player.
// The frame diagnostics report is one large `serde_json::json!` object.
#![recursion_limit = "256"]
/// Set by the Android host: restricts the calling thread to the given cores, if
/// any, and asks for their full speed.
#[cfg(target_os = "android")]
pub static THREAD_PINNER: std::sync::OnceLock<fn(&[usize])> = std::sync::OnceLock::new();
/// The refresh a frame counts as started on. A late frame keeps the grid it
/// missed, so the next one makes up for it; a whole hold behind starts anew.
pub fn next_start(now: u64, due: u64, hold: u64) -> u64 {
    if now.saturating_sub(due) < hold {
        due
    } else {
        now
    }
}

/// What the Android host adds to the client.
#[cfg(target_os = "android")]
pub struct AndroidHost {
    /// Sleeps until the display has refreshed this many times since the last
    /// call. Returns the refresh this frame counts as started on, in
    /// nanoseconds of the system's monotonic clock.
    pub wait: fn(u32) -> Option<u64>,
    /// Presents frames in place of the engine, held for whole refreshes or not.
    pub present: fn(&mut bevy::prelude::App, bool),
}
#[cfg(target_os = "android")]
pub static ANDROID_HOST: std::sync::OnceLock<AndroidHost> = std::sync::OnceLock::new();
/// The refresh the present frame started on and how many it is held for, while
/// frames are held evenly.
#[cfg(target_os = "android")]
#[derive(bevy::prelude::Resource, Clone, Copy, Default)]
pub struct FrameStart(pub Option<(u64, u32)>);

mod autoplay;
mod bestiary;
mod cave;
mod charts;
mod chrome;
mod creatures;
mod cursor;
mod diagnostics;
mod dock;
mod drag;
mod embedded;
pub use embedded::install_scenarios;
mod equipment;
mod even_time;
mod frame_stats;
mod gallery;
mod graphics;
mod hud;
mod interact;
mod inventory;
mod lamps;
mod launch;
mod lighting;
mod local_host;
mod loot_labels;
mod map_journal;
mod minimap;
#[doc(hidden)]
pub mod model_benchmark;
mod net;
mod pack;
mod picking;
mod pile_picker;
mod playtest_capture;
mod portrait;
mod progression;
mod props;
mod queued_input;
#[cfg(test)]
mod render_contracts;
mod render_profile;
mod review_clock;
mod review_script;
mod sdf;
mod session;
mod showcase;
mod startup;
mod surface;
#[cfg(test)]
mod test_support;
mod warm_up;
use diagnostics::capture;
mod camera;
mod character;
mod playback;
mod presentation;
mod scene;
mod screen;
mod settings;
mod shadow_slices;
use camera::{follow_actors, input, rig_camera, torch_flicker, update_cave_params};
use scene::{animate_props, react, receive, stand, studio_lights, tend_the_dead};

use bevy::{
    input::mouse::{MouseMotion, MouseWheel},
    pbr::{DistanceFog, FogFalloff},
    post_process::bloom::Bloom,
    prelude::*,
    render::view::screenshot::{save_to_disk, Screenshot},
    render::view::Tonemapping,
    window::WindowResolution,
};
use cave::{CaveExtension, CaveMaterial, CaveWorld, Solid};
#[cfg(test)]
use creatures::Look;
use creatures::{Anim, Move, J};
use net::{Cmd, Event as NetEvent, Happening, Input, Network, View};
use props::{PropLibrary, PropMaterials};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
};
#[cfg(test)]
use tor_client_3d_model::CreatureModel;
use tor_client_3d_model::ItemModel;
use tor_protocol::{ActorId, ActorTarget, Direction, Position};
#[cfg(test)]
use tor_protocol::{CellView, ItemClass};

pub type Error = Box<dyn std::error::Error + Send + Sync>;

const HELP: &str = "Click/Arrows/Numpad/hjklyubn: move   RMB: bound skill   1-0: hotbar   s: search   f: fire   t: throw   z: zap   \
i: pack+paperdoll   ,: pick up   o/c: open/close door   </>: stairs   ./Space: wait   Tab: automap   \
F2/F3/middle-drag: turn   wheel: zoom   Alt/F4: loot labels   Ctrl+X/F10: stats   Ctrl+P: log   F6: control   Esc: close/quit";

pub fn run() -> Result<(), Error> {
    run_with(std::env::args().skip(1).collect())
}

/// Runs the client with explicit arguments, for hosts without a command line.
pub fn run_with(arguments: Vec<String>) -> Result<(), Error> {
    if arguments
        .first()
        .is_some_and(|arg| arg == "--startup-window")
    {
        return startup::window_cli(&arguments[1..]);
    }
    if arguments.iter().any(|arg| arg == "--live-playlist") {
        return review_script::live::cli(&arguments);
    }
    if arguments.iter().any(|arg| arg == "--scene-script") {
        return review_script::cli(&arguments);
    }
    let mut connect: Option<SocketAddr> = None;
    let mut actor = ActorId(1);
    let mut observe = false;
    let mut scenario = launch::repo_root().join("scenarios/rogue-exploration");
    let mut save = None;
    let mut save_root = launch::repo_root().join(".local/client-3d/saves");
    let mut seed = None;
    let exe = if cfg!(windows) {
        "tor-server.exe"
    } else {
        "tor-server"
    };
    let mut server_bin = launch::repo_root().join("target/release").join(exe);
    let mut diagnostics = Diagnostics::default();
    let mut gallery = false;
    let mut bestiary = false;
    let mut autoplay = false;
    let mut hunt = false;
    let mut menu = false;
    let mut scenario_root: Option<PathBuf> = None;
    let mut touch_controls = cfg!(target_os = "android");
    let mut args = arguments.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("Missing value for {arg}"))
        };
        match arg.as_str() {
            "--connect" => connect = Some(value()?.parse()?),
            "--actor" => actor = ActorId(value()?.parse()?),
            "--observe" => observe = true,
            "--scenario" => scenario = PathBuf::from(value()?),
            "--save" => save = Some(PathBuf::from(value()?)),
            "--save-root" => save_root = PathBuf::from(value()?),
            "--seed" => seed = Some(value()?.parse()?),
            "--server-bin" => server_bin = PathBuf::from(value()?),
            "--capture-headless" => diagnostics.capture_headless = true,
            "--capture" => diagnostics.capture = Some(PathBuf::from(value()?)),
            "--capture-warmup" => {
                let seconds: f32 = value()?.parse()?;
                if !seconds.is_finite() || !(0.0..=60.0).contains(&seconds) {
                    return Err("--capture-warmup must be between 0 and 60 seconds".into());
                }
                diagnostics.capture_warmup = seconds;
            }
            "--demo" => diagnostics.demo = true,
            "--quit-after" => diagnostics.quit_after = Some(value()?.parse()?),
            "--review-step-hz" => {
                let hz = value()?.parse()?;
                review_clock::ReviewStep::new(hz)?;
                diagnostics.review_step_hz = Some(hz);
            }
            "--capture-every" => diagnostics.capture_every = Some(value()?.parse()?),
            "--frame-stats" | "--frame-stats-vsync" => {
                let seconds: f32 = value()?.parse()?;
                if !seconds.is_finite() || !(1.0..=600.0).contains(&seconds) {
                    return Err("--frame-stats must be between 1 and 600 seconds".into());
                }
                diagnostics.frame_stats = Some(seconds);
                diagnostics.frame_stats_vsync = arg == "--frame-stats-vsync";
            }
            "--distance" => diagnostics.distance = Some(value()?.parse()?),
            "--azimuth" => {
                let degrees: f32 = value()?.parse()?;
                if !degrees.is_finite() {
                    return Err("--azimuth must be a finite number of degrees".into());
                }
                diagnostics.azimuth = Some(degrees.rem_euclid(360.0).to_radians());
            }
            "--turn" => {
                let degrees: f32 = value()?.parse()?;
                if !degrees.is_finite() {
                    return Err("--turn must be a finite number of degrees".into());
                }
                diagnostics.turn = degrees.to_radians();
            }
            "--gallery" => gallery = true,
            "--bestiary" => bestiary = true,
            "--travel-study" => {
                bestiary = true;
                diagnostics.travel_study = true;
            }
            "--portraits" => {
                bestiary = true;
                diagnostics.portraits = true;
            }
            "--bored" => diagnostics.bored = true,
            "--appearance" => {
                // Offline bestiary look: "woman" or "man", optionally ":N".
                let choice = value()?;
                let (sex, pick) = choice.split_once(':').unwrap_or((choice.as_str(), "0"));
                let woman = sex.eq_ignore_ascii_case("woman");
                let pick: u64 = pick.parse()?;
                let look = (0..400u64)
                    .map(|k| creatures::Variant::roll(k * 104_729 + pick, true))
                    .filter(|v| v.woman == woman)
                    .nth(pick as usize % 50)
                    .unwrap_or_default();
                let _ = creatures::PLAYER_LOOK.set(look);
            }
            "--lineups" => {
                bestiary = true;
                diagnostics.lineups = true;
            }
            "--outfit" => {
                // Dress every humanoid in the bestiary from the wardrobe.
                let name = value()?;
                diagnostics.outfit = creatures::Wardrobe::parse(&name)
                    .ok_or_else(|| format!("unknown outfit {name}"))?;
            }
            "--wear" => {
                diagnostics.equipment.select(&value()?)?;
            }
            "--wardrobe-cycle" => {
                // Redress the bestiary's humanoids every so many seconds.
                diagnostics.wardrobe_cycle = Some(value()?.parse()?);
            }
            "--family" => {
                diagnostics.families = bestiary::parse_families(&value()?)?;
            }
            "--jump" => {
                bestiary = true;
                diagnostics.lineups = true;
                diagnostics.jump = true;
            }
            "--bust-study" => {
                bestiary = true;
                diagnostics.lineups = true;
                diagnostics.women = true;
                diagnostics.bust_study = Some(match value()?.as_str() {
                    "contours" => BustStudy::Contours,
                    "volumes" => BustStudy::Volumes,
                    other => return Err(format!("unknown bust study {other:?}").into()),
                });
            }
            "--antic" => {
                bestiary = true;
                diagnostics.lineups = true;
                diagnostics.lively = true;
                diagnostics.bored = true;
                diagnostics.antic = Some(value()?.parse()?);
            }
            "--lively" => {
                bestiary = true;
                diagnostics.lineups = true;
                diagnostics.lively = true;
            }
            "--women" => {
                bestiary = true;
                diagnostics.lineups = true;
                diagnostics.women = true;
            }
            "--fallen-lineups" => {
                bestiary = true;
                diagnostics.lineups = true;
                diagnostics.fallen_lineups = true;
            }
            "--photos" => {
                bestiary = true;
                diagnostics.portraits = true;
                diagnostics.photos = true;
            }
            "--antics" => {
                bestiary = true;
                diagnostics.idles = true;
                diagnostics.bored = true;
            }
            "--idles" => {
                bestiary = true;
                diagnostics.idles = true;
            }
            "--demo-interact" => autoplay = true,
            "--demo-hunt" => hunt = true,
            "--menu" => menu = true,
            "--scenario-root" => scenario_root = Some(PathBuf::from(value()?)),
            "--touch-controls" => touch_controls = true,
            _ => {
                println!(
                    "tor-client-3d --menu [--scenario-root DIR] [--save-root DIR] [--touch-controls]  (standalone: title, menu, private server in this process)\n\
                     tor-client-3d [--scenario DIR] [--save FILE | --save-root DIR] [--seed N] [--server-bin EXE]\n\
                     tor-client-3d --connect 127.0.0.1:PORT [--actor 1] [--observe]  (token from TOR_SERVER_TOKEN)\n\
                     Windowless live capture: --connect ADDRESS --observe --capture-headless --capture DIR [--quit-after SECS]\n\
                     Offline: --bestiary or --gallery [--azimuth DEGREES]\n\
                     Model review: --lineups [--family NAME[,NAME...]] [--women] [--jump] [--lively] [--antic N] [--turn DEGREES] [--bust-study contours|volumes] or --fallen-lineups [--capture DIR]\n\
                     Wardrobe: --outfit NAME [--wear helm] [--wear boots] [--wear cloak] [--wear breastplate] [--wardrobe-cycle SECS]\n\
                     Motion review: --travel-study [--capture DIR --capture-every SECS]\n\
                     Without --connect it starts a private server with a fresh save.\n{HELP}"
                );
                return Ok(());
            }
        }
    }
    if diagnostics.azimuth.is_some() && !gallery && !bestiary {
        return Err("--azimuth is available only with --bestiary or --gallery".into());
    }
    if diagnostics.fallen_lineups
        && (gallery || diagnostics.travel_study || diagnostics.idles || diagnostics.portraits)
    {
        return Err(
            "--fallen-lineups cannot be combined with --gallery, --travel-study, --idles, --antics, --portraits or --photos"
                .into(),
        );
    }
    if diagnostics.travel_study
        && (gallery || diagnostics.lineups || diagnostics.idles || diagnostics.portraits)
    {
        return Err(
            "--travel-study cannot be combined with --gallery, --lineups, --fallen-lineups, --idles, --antics, --portraits or --photos"
                .into(),
        );
    }
    if !diagnostics.equipment.is_empty() && (connect.is_some() || gallery || !bestiary) {
        return Err(
            "--wear is available only in the offline bestiary; live equipment is server-owned"
                .into(),
        );
    }
    if creatures::PLAYER_LOOK.get().is_some() && (gallery || !bestiary) {
        return Err(
            "--appearance is available only with --bestiary; live appearance is server-owned"
                .into(),
        );
    }
    if diagnostics.review_step_hz.is_some()
        && (connect.is_some() || gallery || !diagnostics.lineups)
    {
        return Err("--review-step-hz requires offline --lineups".into());
    }
    if menu && (connect.is_some() || save.is_some() || seed.is_some() || gallery || bestiary) {
        return Err(
            "--menu chooses its own game; it cannot be combined with --connect, --save, --seed, --gallery or --bestiary"
                .into(),
        );
    }
    if diagnostics.capture_headless {
        if connect.is_none()
            || !observe
            || gallery
            || bestiary
            || menu
            || diagnostics.capture.is_none()
        {
            return Err("--capture-headless requires --connect, --observe and --capture".into());
        }
        let seconds = diagnostics.quit_after.get_or_insert(30.0);
        if !seconds.is_finite() || !(1.0..=120.0).contains(seconds) {
            return Err(
                "--capture-headless requires --quit-after between 1 and 120 seconds".into(),
            );
        }
    }
    if gallery {
        gallery::run(diagnostics);
        return Ok(());
    }
    if bestiary {
        return bestiary::run(diagnostics);
    }
    let render_profile = render_profile::RenderProfile::from_environment()?;
    let connection = connect
        .map(|address| std::env::var("TOR_SERVER_TOKEN").map(|token| (address, token)))
        .transpose()
        .map_err(|_| "--connect requires TOR_SERVER_TOKEN")?;
    // The standalone menu draws its own title in the game window and starts
    // a game only once one is chosen.
    let standalone = menu.then(|| {
        session::Session::new(
            scenario_root.unwrap_or_else(|| launch::repo_root().join("scenarios")),
            save_root.clone(),
        )
    });
    let mut splash = if standalone.is_some() || diagnostics.capture_headless {
        startup::Splash::inert()
    } else {
        startup::Splash::start(diagnostics.capture.as_deref())?
    };
    if splash.cancelled() {
        return Ok(());
    }
    let mut server: Option<launch::OwnedChild> = None;
    let network = if standalone.is_some() {
        Network::idle()
    } else {
        let (address, token) = match connection {
            Some(connection) => connection,
            None => {
                let credentials = launch::Credentials::new();
                let started =
                    launch::start(&server_bin, &scenario, save, seed, &save_root, &credentials)?;
                println!(
                    "{}",
                    serde_json::json!({"type":"local_server", "address":started.address,
                                               "save":started.save, "pid": started.child.id()})
                );
                server = Some(started.child);
                (started.address, credentials.owner)
            }
        };
        if splash.cancelled() {
            return Ok(());
        }
        Network::start(address, token, actor, observe)
    };
    let network = Arc::new(Mutex::new(network));
    splash.preparing_renderer();

    let shown_at_once = standalone.is_some();
    let mut app = App::new();
    let windowless = diagnostics.capture_headless;
    let mut plugins = graphics::live_plugins().set(WindowPlugin {
        primary_window: (!windowless).then(|| Window {
            title: "Thresholds of Ruin — 3D prototype".into(),
            resolution: WindowResolution::new(1440, 900),
            // The standalone title is drawn in this window, so it shows at once.
            visible: shown_at_once,
            focused: shown_at_once,
            present_mode: render_profile::present_mode(
                cfg!(target_os = "android"),
                diagnostics.frame_stats.is_some() && !diagnostics.frame_stats_vsync,
            ),
            desired_maximum_frame_latency: std::num::NonZero::new(render_profile.queue),
            ..default()
        }),
        exit_condition: if windowless {
            bevy::window::ExitCondition::DontExit
        } else {
            WindowPlugin::default().exit_condition
        },
        ..default()
    });
    plugins = plugins.set(render_profile.task_pools(cfg!(target_os = "android")));
    if windowless {
        plugins = plugins.disable::<bevy::winit::WinitPlugin>();
        app.add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(
            std::time::Duration::from_millis(16),
        ));
    }
    app.add_plugins(plugins)
        .add_plugins(startup::PresentationPlugin)
        .add_plugins(warm_up::WarmUpPlugin)
        .add_plugins(even_time::EvenTimePlugin)
        .add_plugins(surface::ProceduralMaterialPlugin)
        .add_systems(Update, camera::update_mist_sky)
        .insert_resource(ClearColor(FOG))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.5, 0.6, 0.85),
            brightness: 190.0,
            ..default()
        })
        .insert_resource(Net(network.clone()))
        .insert_resource(splash)
        .insert_resource(CameraRig {
            distance: diagnostics.distance.unwrap_or(8.5),
            ..default()
        })
        .insert_resource(creatures::Boredom(if diagnostics.bored {
            creatures::BORED_AFTER - 5.0
        } else {
            0.0
        }))
        .insert_resource(frame_stats::FrameStats::new(
            diagnostics.frame_stats.unwrap_or(0.0),
        ))
        // Live play fits loose hair on background threads, keeping frames free of it.
        .insert_resource(creatures::HairSolving::Background)
        .insert_resource(diagnostics)
        .insert_resource(Game {
            busy: true,
            ..default()
        })
        .init_resource::<interact::Hover>()
        .init_resource::<interact::Panel>()
        .init_resource::<interact::Pursuit>()
        .init_resource::<playback::Pace>()
        .init_resource::<creatures::loading::GenericStandIns>()
        .insert_resource(settings::Settings::load(settings::Settings::default_path()))
        .init_resource::<loot_labels::LootLabels>()
        .init_resource::<pile_picker::PilePicker>()
        .insert_resource(autoplay::Autoplay::new(autoplay, hunt))
        .add_systems(
            Startup,
            (
                startup::renderer_ready,
                chrome::setup,
                setup,
                portrait::setup,
                hud::setup,
                drag::setup,
                interact::setup,
                screen::setup,
                character::setup,
                minimap::setup,
                map_journal::setup,
                cursor::setup,
            )
                .chain(),
        )
        .add_systems(
            PreUpdate,
            (
                chrome::controls::update.after(bevy::ui::UiSystems::Focus),
                playtest_capture::keyboard.after(bevy::input::InputSystems),
                hud::touch_keys
                    .after(bevy::input::InputSystems)
                    .run_if(resource_exists::<hud::TouchControls>),
            ),
        )
        .add_systems(Last, playtest_capture::capture)
        .add_systems(
            Update,
            (
                (
                    (receive, scene::stream_chunks)
                        .chain()
                        .run_if(startup::ready_for_scene)
                        .run_if(warm_up::finished),
                    creatures::loading::poll,
                    scene::evict_dormant,
                    startup::fit_window,
                    startup::tick,
                )
                    .chain(),
                (
                    playback::release,
                    queued_input::flush,
                    react,
                    settings::resume_travel,
                    settings::toggles,
                )
                    .chain(),
                (
                    pile_picker::update,
                    interact::keys,
                    hud::buttons,
                    dock::buttons,
                    loot_labels::clicks,
                )
                    .chain()
                    .run_if(session::has_input),
                (
                    (progression::sync, progression::controls).chain(),
                    (
                        map_journal::route::sync,
                        map_journal::route::keyboard,
                        map_journal::route::pointer,
                        map_journal::route::buttons,
                        map_journal::keyboard,
                    )
                        .chain(),
                    (screen::typing, character::buttons, map_journal::buttons).chain(),
                    (
                        screen::show,
                        map_journal::show,
                        map_journal::route::draw,
                        character::show,
                        progression::draw,
                        progression::focus,
                    )
                        .chain(),
                )
                    .chain(),
                (
                    drag::update,
                    inventory::controls,
                    inventory::typing,
                    portrait::controls,
                    interact::panel,
                    equipment::draw_paperdoll,
                    chrome::skin,
                    chrome::scroll,
                )
                    .chain(),
                interact::panel_buttons,
                input.run_if(session::has_input),
                interact::hover,
                interact::click.run_if(session::has_input),
                interact::pursue,
                interact::show_hover,
                (rig_camera, scene::turn_studio_lights).chain(),
                update_cave_params,
                follow_actors,
                creatures::animate,
                creatures::soften::<false>,
                creatures::snuff,
                creatures::effects,
                tend_the_dead,
                (
                    animate_props,
                    torch_flicker,
                    // A dark copy loses the authored handle used to look up the
                    // model shader. Resolve new rigs before shading this view.
                    lighting::effects.before(surface::upgrade_model_materials),
                    lighting::shade.after(surface::upgrade_model_materials),
                    lighting::shade_models,
                    lighting::lamps,
                    dock::reconcile,
                    dock::draw,
                    hud::update,
                    loot_labels::show,
                    pile_picker::draw,
                )
                    .chain(),
            )
                .chain(),
        )
        .add_systems(
            Update,
            (
                demo,
                portrait::update.after(lighting::lamps),
                creatures::detail::update.after(portrait::update),
                autoplay::run,
                autoplay::hunt,
                minimap::toggle.after(inventory::typing),
                minimap::show.after(minimap::toggle),
                minimap::draw.after(minimap::show),
                hud::fade_log,
                boredom,
                cursor::update,
            ),
        )
        .add_systems(
            PostUpdate,
            shadow_slices::trim
                .after(bevy::light::SimulationLightSystems::CheckLightVisibility)
                .before(
                    bevy::camera::visibility::VisibilitySystems::MarkNewlyHiddenEntitiesInvisible,
                ),
        )
        .add_systems(
            PostUpdate,
            frame_stats::frame_stats
                .after(
                    bevy::camera::visibility::VisibilitySystems::MarkNewlyHiddenEntitiesInvisible,
                )
                .run_if(|diagnostics: Res<Diagnostics>| diagnostics.frame_stats.is_some()),
        )
        .add_systems(
            PostUpdate,
            scene::prefer_disclosed_weapon
                .before(bevy::transform::TransformSystems::Propagate)
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        )
        // Capture the transforms and propagated UI visibility of the frame that
        // the renderer is about to extract, including a menu folded this update.
        .add_systems(Last, (capture, props::maintain_cache));
    install_shutdown(&mut app);
    // Timing frames also attributes the animation work in them.
    if app.world().resource::<Diagnostics>().frame_stats.is_some() {
        app.insert_resource(creatures::MotionProfile::default());
        app.init_resource::<shadow_slices::Rejected>();
        app.init_resource::<frame_stats::Geometry>().add_systems(
            PostUpdate,
            frame_stats::track_geometry
                .after(bevy::asset::AssetEventSystems)
                .before(frame_stats::frame_stats),
        );
        frame_stats::pipeline::install(&mut app);
        app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);
    }
    if !render_profile.shadows && render_profile.grounding {
        creatures::grounding::install(&mut app);
    }
    app.add_plugins(render_profile::plugin(render_profile));
    // Both decide which HUD buttons exist, so they precede its setup.
    if touch_controls {
        app.insert_resource(hud::TouchControls::default());
    }
    if let Some(standalone) = standalone {
        app.insert_resource(standalone)
            .add_plugins(session::SessionPlugin);
    }
    let exit = app.run();
    let network_result = network.lock().unwrap().shutdown();
    let server_result = server.as_mut().map_or(Ok(()), launch::OwnedChild::stop);
    network_result?;
    server_result?;
    if exit.is_success() {
        Ok(())
    } else {
        Err("3D client failed".into())
    }
}

const FOG: Color = Color::srgb(0.02, 0.022, 0.035);

/// Which aspect of the chest a controlled line-up varies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BustStudy {
    /// Each contour family in turn, at her kind's typical volume.
    Contours,
    /// Each volume step in turn, in her kind's typical contour.
    Volumes,
}

/// Process-test aids: periodic screenshots and a wandering character.
#[derive(Resource, Default)]
pub(crate) struct Diagnostics {
    capture: Option<PathBuf>,
    capture_headless: bool,
    capture_image: Option<Handle<Image>>,
    demo: bool,
    quit_after: Option<f32>,
    distance: Option<f32>,
    /// Offline camera orbit, in radians relative to the standard showcase view.
    azimuth: Option<f32>,
    /// Line-up individuals turned from their usual facing, in radians:
    /// a quarter turn shows each in profile.
    turn: f32,
    /// Seconds between screenshots with --capture.
    capture_every: Option<f32>,
    /// Live play: time this many seconds of frames, then report and exit.
    frame_stats: Option<f32>,
    frame_stats_vsync: bool,
    review_step_hz: Option<u32>,
    /// In the bestiary, go straight to the close-ups.
    portraits: bool,
    /// Let offline bestiary shaders warm up before starting its capture clock.
    capture_warmup: f32,
    /// In the bestiary, show everyone standing at rest.
    idles: bool,
    /// Start as though the player had been away a while, for the antics.
    bored: bool,
    /// In the bestiary close-ups, show each creature alone, turned three-quarters.
    photos: bool,
    /// In the bestiary, line up several individuals of each creature in turn.
    lineups: bool,
    /// Use the same generated lineup individuals in their settled death poses.
    fallen_lineups: bool,
    /// Line up only women among people, for studying their figures.
    women: bool,
    /// Line-up individuals jump on the spot in turn, for studying motion.
    jump: bool,
    /// Line-up individuals keep their idle stances and fidgets.
    lively: bool,
    /// Line-up individuals all play this antic from the start, held long
    /// enough to see it through.
    antic: Option<u32>,
    /// Line up women alike but for one aspect of their chest.
    bust_study: Option<BustStudy>,
    /// Limit line-ups to these creatures, by their bestiary names.
    families: Vec<&'static str>,
    /// What the bestiary's humanoids wear at first.
    outfit: creatures::Wardrobe,
    /// Independent visual equipment for offline composition review.
    equipment: creatures::Equipment,
    /// Redress them in the next outfit every so many seconds.
    wardrobe_cycle: Option<f32>,
    /// Offline travel, fast gait transitions, and interrupted contact recovery.
    travel_study: bool,
    shots: u32,
    next_shot: f32,
    pending_shots: u32,
    capture_failed: bool,
    next_step: f32,
    heading: usize,
}

impl Diagnostics {
    /// Keep offline orbit views and the cave's camera cutaway in agreement.
    fn preview_camera(
        &self,
        focus: Vec3,
        offset: Vec3,
        cave_materials: &mut Assets<CaveMaterial>,
    ) -> Transform {
        let offset = self
            .azimuth
            .map_or(offset, |angle| Quat::from_rotation_y(angle) * offset);
        let eye = focus + offset;
        if self.azimuth.is_some() {
            // Rear views can cross the stage's back wall. Reuse the normal
            // presentation cutaway, leaving known geometry and shadows intact.
            for (_, material) in cave_materials.iter_mut() {
                material.extension.params.player = (focus + Vec3::Y * 0.1).extend(-0.5);
                material.extension.params.camera = eye.extend(1.55);
            }
        }
        Transform::from_translation(eye).looking_at(focus, Vec3::Y)
    }
}

#[derive(Resource)]
struct Net(Arc<Mutex<Network>>);

/// The rig's actual attachment sockets. A creature may expose either, both,
/// or neither through its anatomy; all lifecycle paths keep the same pair.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct GripJoints([Option<Entity>; 2]);

impl GripJoints {
    fn from_rig(rig: &creatures::Rig) -> Option<Self> {
        let joints = Self(creatures::GripSide::ALL.map(|side| rig.joint(side.joint())));
        joints.0.iter().any(Option::is_some).then_some(joints)
    }

    fn right(self) -> Option<Entity> {
        self.0[0]
    }

    fn iter(self) -> impl Iterator<Item = (creatures::GripSide, Entity)> {
        creatures::GripSide::ALL
            .into_iter()
            .filter_map(move |side| self.0[side.index()].map(|joint| (side, joint)))
    }
}

/// A parked, hidden actor rig retained for O(1) reactivation when the actor
/// re-enters view or the observer returns across a plane/stairs boundary.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DormantActor {
    pub entity: Entity,
    pub model: tor_client_3d_model::CreatureModel,
    pub grips: Option<GripJoints>,
    pub last_seen: u64,
}

/// Latest authoritative disclosure from the server, updated immediately on
/// network arrival and used exclusively for command submission & admission
/// checks — decoupled from the currently presented 3D scene (`Game::view`).
#[derive(Clone, Default)]
pub(crate) struct LiveAuthority {
    pub shown: Option<tor_protocol::ReplyContext>,
    pub can_act: bool,
    pub has_control: bool,
}

impl LiveAuthority {
    pub(crate) fn update(&mut self, view: &View) {
        self.shown = Some(view.shown.clone());
        self.can_act = view.can_act;
        self.has_control = view.has_control;
    }
}

/// What the window remembers between views.
#[derive(Resource, Default)]
struct Game {
    capture: Option<playtest_capture::Pending>,
    capture_serial: u64,
    /// Authoritative server disclosure (immediate on receipt; never delayed).
    authority: LiveAuthority,
    /// Strict FIFO presentation queue of incoming views waiting for the active
    /// walk leg to finish so `align`, cells, actors, items, HUD, and narration
    /// commit together as one atomic unit.
    presentation_queue: VecDeque<Box<View>>,
    /// Set when explicit player input fast-forwards any queued presentation frames.
    flush_presentation: bool,
    /// Added to observer-frame positions to give steady world positions.
    offset: IVec3,
    frame: tor_client_3d_model::SceneFrame,
    snap_camera: bool,
    view: Option<View>,
    feet_world: IVec3,
    cells: HashMap<IVec3, (Entity, CellLook, bool)>,
    cave: CaveWorld,
    /// An opaque key identifies the rock even after the chart realigns.
    remembered_styles: HashMap<String, cave::CaveStyle>,
    /// Gravity belongs to an occurrence in the currently aligned chart.
    remembered_support: HashMap<IVec3, (String, IVec3)>,
    chunks: HashMap<IVec3, Entity>,
    door_leaves: HashMap<IVec3, Entity>,
    /// The weapon shown in each figure's hand: hand joint to recipe and model.
    held: HashMap<Entity, ((ItemModel, tor_client_3d_model::ItemSurface), Entity)>,
    /// Counts views, so panels know when to refresh.
    view_serial: u64,
    /// The weapon grip sockets of each figure, for showing what it holds.
    hands: HashMap<Entity, GripJoints>,
    /// Creatures seen to die, kept where they fell as their own corpses.
    dying: Vec<DeadBody>,
    /// Corpse models by item, with the cell each lies in, kept between views.
    corpses: HashMap<tor_protocol::ItemTarget, CachedCorpse>,
    /// Combat events due to be acted out now.
    pending: Vec<presentation::Event>,
    // An outcome may announce death before the next picture removes the actor.
    // Only active actor IDs may enter this set; departure consumes the cue.
    revealed_deaths: HashSet<ActorTarget>,
    /// Presentation timing for the beat timeline.
    playback: playback::Playback,
    /// The journey the player last asked for, kept to resume excused interruptions.
    journey: Option<settings::Journey>,
    /// Every mob this character has seen in this game.
    seen: HashSet<ActorTarget>,
    /// Whether this game has sent a gameplay command yet.
    acted: bool,
    /// Views with spans or happenings that arrived while input was released:
    /// a turn's moves arriving after the player could already act again.
    late_timeline_views: u64,
    public_effects: HashMap<String, scene::PublicEffectBody>,
    last_revision: Option<u64>,
    actors: HashMap<ActorTarget, Entity>,
    /// Visual-only parked rigs for actors temporarily out of view or on another
    /// plane. Stripped of `Pick`, labels, and rings so they never leak hidden state.
    dormant_actors: HashMap<ActorTarget, DormantActor>,
    /// Set on `!new_scope` discontinuous jumps (plane shifts, stairs, teleports)
    /// so surviving actors snap to their new frame without despawning their rigs.
    discontinuous_snap: bool,
    labels: HashSet<Entity>,
    items: Vec<Entity>,
    /// What each of those stands for, so an unchanged one is kept.
    ground: HashMap<scene::GroundKey, scene::GroundModel>,
    /// The frame offset and pinned item cells the terrain was last built for.
    terrain_built: Option<scene::BuiltTerrain>,
    /// Chunks whose rock changed and still shows its previous mesh.
    pending_chunks: HashSet<IVec3>,
    log: VecDeque<String>,
    /// Message lines ever received, so the HUD can tell when new ones arrive.
    log_received: u64,
    pending_narration: Vec<String>,
    status: String,
    /// A device or ability waiting for what it is aimed at.
    aiming: Option<Aim>,
    /// A projectile choice in progress, as the session last presented it.
    projectile: Option<net::ProjectilePrompt>,
    /// The full screen holding the keyboard, if any; the advancement pages
    /// it shows and the line being typed.
    screen: Option<screen::Screen>,
    /// The detection charts as the session last presented them.
    charts: Vec<String>,
    advancement: Vec<String>,
    advancement_view: tor_client_3d_model::AdvancementView,
    advancement_serial: u64,
    typed: String,
    busy: bool,
    fatal: bool,
    since_send: f32,
    /// The player's newest action, waiting for the last turn to finish.
    queued: Option<queued_input::Queued>,
    /// Seconds of red torchlight left after taking a wound.
    hurt: f32,
    /// Scheduled impact countdowns (seconds) before triggering `hurt` (`NoHurtBeforeImpact`).
    pending_hurts: Vec<f32>,
}

impl Game {
    const HURT_SECONDS: f32 = 0.35;

    /// Schedule the red hit flash to fire at the exact strike impact / flight arrival time.
    pub(crate) fn schedule_hurt(&mut self, delay: f32) {
        if delay <= 0.0 {
            self.hurt = Self::HURT_SECONDS;
        } else {
            self.pending_hurts.push(delay);
        }
    }
    /// The state a new game starts from after leaving this one. Serials keep
    /// counting, so caches stamped with an earlier game's serial redraw.
    fn restarted(self) -> Self {
        Self {
            busy: true,
            capture_serial: self.capture_serial,
            view_serial: self.view_serial + 1,
            advancement_serial: self.advancement_serial + 1,
            ..default()
        }
    }

    /// Input owns the context used to interpret it. The worker cannot upgrade it
    /// to a newer revision, control grant, stream, or branch. Returns whether
    /// the command was sent now; otherwise it waits, or was refused.
    fn send(&mut self, net: &Net, command: Cmd) -> bool {
        self.submit(net, command, false)
    }

    /// Send now, or keep the action until the last turn has been answered and
    /// shown. Acting early fast-forwards that turn; it never loses the action.
    fn submit(&mut self, net: &Net, command: Cmd, chains: bool) -> bool {
        if self.fatal || self.capture.is_some() {
            return false;
        }
        let settled = self.playback.drained() && self.presentation_queue.is_empty();
        if !self.busy && settled {
            self.queued = None;
            return self.dispatch(net, command);
        }
        if !self.busy {
            self.catch_up();
        }
        if queued_input::can_wait(&command) {
            if let Some(view) = &self.view {
                self.queued = Some(queued_input::Queued::new(
                    command,
                    chains,
                    view,
                    self.feet_world,
                ));
            }
        } else if !self.busy {
            self.status = "Caught up. Act again.".into();
        }
        false
    }

    /// Present at once everything the server has already settled.
    fn catch_up(&mut self) {
        self.playback.skip();
        self.flush_presentation = true;
    }

    /// Whether the player's action would be sent or kept for this turn.
    fn accepts_action(&self) -> bool {
        !self.fatal
            && self.view.as_ref().is_some_and(|view| {
                view.has_control
                    && (view.can_act || self.busy || !self.presentation_queue.is_empty())
            })
    }

    /// The client's own plan (a clicked errand) sends while playback is within
    /// its bounded lead, so a walk keeps moving without racing ahead.
    fn send_planned(&mut self, net: &Net, command: Cmd) -> bool {
        if self.busy || self.fatal || !self.playback.within_lead() {
            return false;
        }
        self.dispatch(net, command)
    }

    /// Movement input chains smoothly onto an in-progress walk while playback
    /// is quiet and within its bounded lead, avoiding accidental fast-forward
    /// snaps that suppress the walk cycle. Held-key repeats (`tapped ==
    /// false`) never wait or fast-forward: the key is still down next frame.
    fn send_move(&mut self, net: &Net, command: Cmd, tapped: bool) -> bool {
        if !self.busy && self.playback.quiet() && self.playback.within_lead() {
            self.queued = None;
            return self.send_planned(net, command);
        }
        tapped && self.submit(net, command, true)
    }

    fn dispatch(&mut self, net: &Net, command: Cmd) -> bool {
        // A new journey is remembered so an excused interruption can resume
        // it; any other action ends that intention.
        let journey = match &command {
            Cmd::Travel(destination) => Some(destination.clone()),
            _ => None,
        };
        let Some(view) = &self.view else {
            return false;
        };
        let shown = self
            .authority
            .shown
            .clone()
            .unwrap_or_else(|| view.shown.clone());
        let input = Input { shown, command };
        if let Err(reason) = net.0.lock().unwrap().try_command(input) {
            self.status = reason.into();
            return false;
        }
        self.busy = true;
        self.acted = true;
        self.since_send = 0.0;
        self.status.clear();
        self.journey = match (journey, self.journey.take()) {
            // Resending the same journey keeps its resumption count.
            (Some(destination), Some(previous)) if previous.destination == destination => {
                Some(previous)
            }
            (Some(destination), _) => Some(settings::Journey {
                destination,
                started_with: settings::in_view(view),
                hp: view.hp.map(|(hp, _)| hp),
                sent_at: self.view_serial,
                resumed: 0,
            }),
            (None, _) => None,
        };
        true
    }
}

/// What a chosen device or ability still needs before it is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Aim {
    /// A directional device: the next movement input is its direction.
    Device(tor_protocol::ItemTarget),
    /// An ability: a direction for steps and rays, a clicked creature otherwise.
    Ability {
        id: String,
        target: tor_protocol::AbilityTargetKind,
    },
    /// A chosen projectile delivery: the next movement input or cell click fires it.
    Projectile {
        range: Option<tor_protocol::ProjectileRangeView>,
    },
}

impl Aim {
    fn cell(&self, offset: [i32; 3]) -> Option<Cmd> {
        match self {
            Self::Device(item) => Some(Cmd::ZapCell(*item, offset)),
            Self::Projectile { .. } => Some(Cmd::Projectile(
                tor_client_3d_model::ProjectileStep::FireCell(offset),
            )),
            Self::Ability {
                id,
                target: tor_protocol::AbilityTargetKind::DirectionalRay,
            } => Some(Cmd::Ability(
                id.clone(),
                tor_client_3d_model::AbilityTarget::Cell(offset),
            )),
            Self::Ability { .. } => None,
        }
    }
    /// The command a movement input completes, if this aim takes directions.
    fn along(&self, direction: tor_protocol::Direction) -> Option<Cmd> {
        use tor_protocol::AbilityTargetKind as Kind;
        match self {
            Aim::Device(item) => Some(Cmd::Zap(*item, direction)),
            Aim::Projectile { .. } => Some(Cmd::Projectile(
                tor_client_3d_model::ProjectileStep::Fire(direction),
            )),
            Aim::Ability {
                id,
                target: Kind::SelfStep | Kind::DirectionalRay,
            } => Some(Cmd::Ability(
                id.clone(),
                tor_client_3d_model::AbilityTarget::Direction(direction),
            )),
            Aim::Ability { .. } => None,
        }
    }

    /// The command a clicked creature completes, if this aim takes one.
    fn at(&self, actor: tor_protocol::ActorTarget) -> Option<Cmd> {
        use tor_protocol::AbilityTargetKind as Kind;
        match self {
            Aim::Ability {
                id,
                target: Kind::Actor | Kind::SelfOrAlly | Kind::SelfOnly,
            } => Some(Cmd::Ability(
                id.clone(),
                tor_client_3d_model::AbilityTarget::Actor(actor),
            )),
            _ => None,
        }
    }
}

#[derive(Resource)]
struct CameraRig {
    /// Compass eighths the camera faces; unbounded so turning stays smooth.
    facing: i32,
    yaw: f32,
    distance: f32,
    focus: Vec3,
    panel_coverage: f32,
}

impl Default for CameraRig {
    fn default() -> Self {
        Self {
            facing: 0,
            yaw: 0.0,
            distance: 14.0,
            focus: Vec3::ZERO,
            panel_coverage: 0.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CellLook {
    Object(ItemModel),
    Door {
        secret: bool,
        surface: cave::CaveSurface,
    },
    StairsUp(cave::CaveSurface),
    StairsDown(cave::CaveSurface),
    /// A discovered trap, by family once known, with its floor biome surface.
    Trap(Option<tor_protocol::TrapFamily>, cave::CaveSurface),
}

#[derive(Resource)]
struct Palette {
    ring: Handle<Mesh>,
    cave_mat: Handle<CaveMaterial>,
    // Allocate other surface materials only as their chunks are disclosed.
    surface_mats: HashMap<cave::CaveSurface, Handle<CaveMaterial>>,
    mixed_mats: HashMap<cave::MixKey, Handle<CaveMaterial>>,
    crystal_mat: [Handle<StandardMaterial>; 2],
    hostile_ring: Handle<StandardMaterial>,
    /// Holds live rock painted ahead of time, where the profile asks for it.
    atlas: Option<cave::atlas::RockAtlas>,
}

fn terrain_material(params: cave::CaveParams, roughness: f32) -> CaveMaterial {
    CaveMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: roughness,
            ..default()
        },
        extension: CaveExtension {
            params,
            ..Default::default()
        },
    }
}

/// A material for the dungeon in play, which reads its rock from the atlas
/// when there is one. Its meshes must have been placed there.
fn live_terrain(
    params: cave::CaveParams,
    roughness: f32,
    atlas: Option<&cave::atlas::RockAtlas>,
) -> CaveMaterial {
    let mut material = terrain_material(params, roughness);
    if let Some(atlas) = atlas {
        let [paint, relief] = atlas.images.clone();
        material.extension.paint = Some(paint);
        material.extension.relief = Some(relief);
        material.extension.lamps = Some(lamps::TABLE);
    }
    material
}

impl Palette {
    fn surface_mat(
        &mut self,
        surface: cave::CaveSurface,
        materials: &mut Assets<CaveMaterial>,
    ) -> Handle<CaveMaterial> {
        self.surface_mats
            .entry(surface)
            .or_insert_with(|| {
                materials.add(live_terrain(
                    surface.cave_params(),
                    surface.roughness(),
                    self.atlas.as_ref(),
                ))
            })
            .clone()
    }

    fn mixed_mat(
        &mut self,
        key: cave::MixKey,
        materials: &mut Assets<CaveMaterial>,
    ) -> Handle<CaveMaterial> {
        self.mixed_mats
            .entry(key)
            .or_insert_with(|| {
                materials.add(live_terrain(
                    key.cave_params(),
                    key.base_roughness(),
                    self.atlas.as_ref(),
                ))
            })
            .clone()
    }
}

#[derive(Component)]
struct ActorBody {
    appearance: creatures::BodyAppearance,
    appearance_key: String,
    /// Disclosed equipment it was built wearing; a change rebuilds it.
    wearing: tor_client_3d_model::Wearing,
    hostile: bool,
    goal: Vec3,
    /// Timed walks toward goal; without one the body eases there.
    walk: playback::Walk,
    /// The player's own body, which the camera follows as it walks.
    own: bool,
    label: Entity,
    ring: Entity,
    name: String,
    /// Head height, for the label and for aiming effects.
    height: f32,
}

#[derive(Component)]
struct GroundDecoration;

/// A found corpse retains its rig only while its disclosed source is unchanged.
struct CachedCorpse {
    entity: Entity,
    cell: IVec3,
    appearance: creatures::BodyAppearance,
}

impl CachedCorpse {
    fn matches(&self, cell: IVec3, appearance: creatures::BodyAppearance) -> bool {
        self.cell == cell && self.appearance == appearance
    }
}

/// A creature that died in view: its body stays as its corpse.
struct DeadBody {
    id: ActorTarget,
    entity: Entity,
    /// Complete grid cell where it fell, including elevation.
    cell: IVec3,
    appearance: creatures::BodyAppearance,
    age: f32,
    /// Whether a corpse lies where it fell, so the body stands in for it.
    holds: bool,
    /// A disclosed item owns continued visibility once it has claimed the body.
    claimed: bool,
}

/// The twinkle above an item on the floor.
#[derive(Component)]
struct Glint {
    phase: f32,
}

/// A door's swinging leaf.
#[derive(Component)]
struct DoorLeaf {
    open: bool,
}

#[derive(Component)]
struct Torch;

#[derive(Component)]
struct Label;

const CAPTURE_WIDTH: u32 = 1440;
const CAPTURE_HEIGHT: u32 = 900;

fn setup(
    mut commands: Commands,
    mut diagnostics: ResMut<Diagnostics>,
    mut images: ResMut<Assets<Image>>,
    profile: Res<render_profile::RenderProfile>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cave_materials: ResMut<Assets<CaveMaterial>>,
) {
    let lit = |materials: &mut Assets<StandardMaterial>, color: Color, glow: LinearRgba| {
        materials.add(StandardMaterial {
            base_color: color,
            emissive: glow,
            perceptual_roughness: 0.85,
            ..default()
        })
    };
    // The loading room draws the default rock before the first live view.
    let rock = cave::CaveSurface::Sculpted;
    let atlas = profile
        .paints_rock()
        .then(|| cave::atlas::RockAtlas::new(&mut images));
    let cave_mat = cave_materials.add(live_terrain(
        rock.cave_params(),
        rock.roughness(),
        atlas.as_ref(),
    ));
    let palette = Palette {
        ring: meshes.add(Torus::new(0.36, 0.44)),
        surface_mats: HashMap::from([(rock, cave_mat.clone())]),
        cave_mat,
        mixed_mats: HashMap::new(),
        crystal_mat: [
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.35, 0.95, 0.85),
                emissive: LinearRgba::rgb(0.5, 2.6, 2.1),
                perceptual_roughness: 0.12,
                reflectance: 0.8,
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.75, 0.5, 1.0),
                emissive: LinearRgba::rgb(1.7, 0.7, 2.8),
                perceptual_roughness: 0.12,
                reflectance: 0.8,
                ..default()
            }),
        ],
        hostile_ring: lit(&mut materials, Color::BLACK, LinearRgba::rgb(2.5, 0.2, 0.1)),
        atlas,
    };
    commands.insert_resource(palette);
    commands.insert_resource(PropLibrary::new(PropMaterials::new(&mut materials)));

    let mut camera = commands.spawn((
        Camera3d::default(),
        IsDefaultUiCamera,
        crate::graphics::camera_antialiasing(),
        bevy::camera::Hdr,
        Tonemapping::TonyMcMapface,
        Bloom::NATURAL,
        DistanceFog {
            color: FOG,
            falloff: FogFalloff::Linear {
                start: 16.0,
                end: 48.0,
            },
            ..default()
        },
        Transform::from_xyz(0.0, 10.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    if diagnostics.capture_headless {
        use bevy::render::render_resource::{TextureFormat, TextureUsages};
        let mut image = Image::new_target_texture(
            CAPTURE_WIDTH,
            CAPTURE_HEIGHT,
            TextureFormat::Rgba8UnormSrgb,
            None,
        );
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let handle = images.add(image);
        camera.insert(bevy::camera::RenderTarget::Image(handle.clone().into()));
        diagnostics.capture_image = Some(handle);
    }
    commands.spawn((
        Torch,
        PointLight {
            color: Color::srgb(1.0, 0.72, 0.42),
            intensity: camera::TORCH_INTENSITY,
            range: 16.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(0.0, 1.5, 0.0),
    ));
    scene::studio_lights_with_cascades(&mut commands, profile.cascades);
}

/// Observer-frame (x south-positive y, z up) to Bevy (y up, z south).
fn world(p: IVec3) -> Vec3 {
    Vec3::new(p.x as f32, p.z as f32, p.y as f32)
}

fn ivec(p: Position) -> IVec3 {
    IVec3::new(p.x, p.y, p.z)
}

fn hash(text: &str) -> u64 {
    text.bytes().fold(1469598103934665603u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(1099511628211)
    })
}

/// A creature's colour, the same for every creature with that name.
fn creature_tint(name: &str) -> Vec3 {
    let colors = [
        (0.94, 0.58, 0.55),
        (0.95, 0.76, 0.31),
        (0.85, 0.55, 0.94),
        (0.5, 0.83, 0.94),
        (0.65, 0.88, 0.48),
        (0.94, 0.55, 0.31),
    ];
    let (r, g, b) = colors[(hash(name) % colors.len() as u64) as usize];
    Vec3::new(r, g, b)
}

/// Count the seconds since the player last touched keyboard or mouse.
fn boredom(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut motion: MessageReader<MouseMotion>,
    mut wheel: MessageReader<MouseWheel>,
    mut bored: ResMut<creatures::Boredom>,
) {
    let moved = motion.read().any(|m| m.delta.length_squared() > 0.5);
    let scrolled = wheel.read().count() > 0;
    if moved
        || scrolled
        || keys.get_pressed().next().is_some()
        || mouse.get_pressed().next().is_some()
    {
        bored.0 = 0.0;
    } else {
        bored.0 += time.delta_secs();
    }
}

/// The compass, clockwise from north, as the server names directions.
const COMPASS: [Direction; 8] = [
    Direction::North,
    Direction::NorthEast,
    Direction::East,
    Direction::SouthEast,
    Direction::South,
    Direction::SouthWest,
    Direction::West,
    Direction::NorthWest,
];

fn install_shutdown(app: &mut App) {
    // Both native window close and diagnostic capture can request exit in Last.
    // App::run moves the world into the runner; there is no session to query afterward.
    app.add_systems(
        Last,
        shutdown_on_exit
            .after(bevy::window::ExitSystems)
            .after(capture)
            .run_if(on_message::<AppExit>),
    );
}

fn shutdown_on_exit(
    net: Res<Net>,
    session: Option<ResMut<session::Session>>,
    mut exits: MessageWriter<AppExit>,
) {
    // Finish the connection's durable close before stopping its server.
    let saved = net.0.lock().unwrap().shutdown();
    let stopped = session.map_or(Ok(()), |mut session| session.shutdown());
    if let Err(error) = saved.and(stopped) {
        eprintln!("Could not save and close the game: {error}");
        exits.write(AppExit::error());
    }
}

/// With --demo, wander: keep a heading until the server refuses it.
fn demo(
    time: Res<Time>,
    net: Res<Net>,
    mut game: ResMut<Game>,
    mut diagnostics: ResMut<Diagnostics>,
) {
    if !diagnostics.demo || game.busy || game.fatal || time.elapsed_secs() < diagnostics.next_step {
        return;
    }
    diagnostics.next_step = time.elapsed_secs() + 0.35;
    // Turn when refused, and now and then anyway, to see more of the level.
    let wander = (time.elapsed_secs() * 1000.0) as usize;
    if !game.status.is_empty() || wander.is_multiple_of(11) {
        diagnostics.heading = (diagnostics.heading + 1 + wander % 5) % 8;
    }
    game.send(&net, Cmd::Move(COMPASS[diagnostics.heading]));
}
