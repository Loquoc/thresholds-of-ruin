//! The parts of a render profile that only the experimental Android client
//! has: a smaller drawing surface, thread pinning and touch as a pointer.
use super::{
    pacer::{Pace, Pacer},
    pointer::Native,
    RenderProfile, ScaleGovernor,
};
use bevy::{prelude::*, window::PrimaryWindow};

/// Runs after `Last`. The window system restores the screen's size during
/// `Last`, so the smaller size set here is the one the renderer sees.
#[derive(bevy::ecs::schedule::ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct AfterLast;

pub(super) fn build(app: &mut App, profile: &RenderProfile) {
    // Review scenes fit hair inside the frame by default; this hardware cannot.
    if !app
        .world()
        .contains_resource::<crate::creatures::HairSolving>()
    {
        app.insert_resource(crate::creatures::HairSolving::Background);
    }
    if profile.scale < 1.0 || profile.adaptive_scale {
        app.world_mut()
            .resource_mut::<bevy::app::MainScheduleOrder>()
            .insert_after(Last, AfterLast);
        app.add_systems(AfterLast, (pace, resize_surface).chain());
    }
    #[cfg(target_os = "android")]
    app.add_systems(First, hold_pace.before(bevy::time::TimeSystems));
    #[cfg(target_os = "android")]
    {
        app.init_resource::<crate::FrameStart>();
        if let Some(host) = crate::ANDROID_HOST.get() {
            (host.present)(app, profile.refreshes != Pace::Free);
        }
    }
    // Pinning needs the serial executor, which keeps a schedule on one thread.
    #[cfg(target_os = "android")]
    if profile.pin_threads && profile.scheduling == super::Scheduling::Serial {
        app.add_systems(First, pin);
        if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
            render.add_systems(bevy::render::Render, pin);
        }
    }
}

#[derive(Default)]
struct PaceWindow {
    settling: f64,
    elapsed: f64,
    frames: u32,
}

/// Every two seconds, compares the pace with the one frames are held to.
fn pace(
    profile: Res<RenderProfile>,
    time: Res<Time<Real>>,
    mut governor: ResMut<ScaleGovernor>,
    mut pacer: ResMut<Pacer>,
    drawn: Query<&ViewVisibility, With<Mesh3d>>,
    mut window: Local<PaceWindow>,
) {
    if !profile.adaptive_scale {
        return;
    }
    let delta = time.delta_secs_f64();
    if window.settling > 0.0 {
        window.settling -= delta;
        return;
    }
    window.frames += 1;
    window.elapsed += delta;
    if window.elapsed < 2.0 {
        return;
    }
    let mean = window.elapsed * 1000.0 / f64::from(window.frames);
    let changed = if profile.refreshes == Pace::Auto {
        let meshes = drawn.iter().filter(|visible| visible.get()).count();
        pacer.observe(&mut governor, mean, window.elapsed, meshes)
    } else {
        governor.observe(mean, window.elapsed)
    };
    *window = PaceWindow::default();
    if changed {
        // On Fire OS a surface resize can delay several presentations.
        // Measure the new size after those frames have cleared the queue.
        window.settling = 0.35;
        info!(
            "Render scale now {:.3} after a mean frame of {mean:.1} ms, holding {:?} {}",
            governor.scale(&profile),
            profile.refreshes,
            pacer.hold()
        );
    }
}

/// Android restores the screen size during Last. Keep the UI at its native
/// logical size while the compositor stretches the smaller drawing surface.
fn resize_surface(
    profile: Res<RenderProfile>,
    governor: Res<ScaleGovernor>,
    mut native: ResMut<Native>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut steady: Local<(UVec2, u32)>,
    mut previous_output: Local<Option<UVec2>>,
) {
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    let observed = window.physical_size();
    if observed.min_element() == 0 {
        *steady = default();
        return;
    }
    // During startup Winit reports the requested dimensions for a few
    // frames. After startup accept new backend sizes immediately, ignoring
    // our own output when the backend hasn't restored its size yet.
    let size = match native.0 {
        None => {
            if steady.0 != observed {
                *steady = (observed, 0);
                return;
            }
            steady.1 += 1;
            if steady.1 < 10 {
                return;
            }
            observed
        }
        Some((size, _)) if *previous_output == Some(observed) => size,
        Some(_) => observed,
    };
    let factor = window.resolution.base_scale_factor();
    if native.0 != Some((size, factor)) {
        native.0 = Some((size, factor));
    }

    let scale = governor.scale(&profile);
    let output = (size.as_vec2() * scale).round().as_uvec2().max(UVec2::ONE);
    let wanted = (scale < 1.0).then_some(factor * scale);
    if window.resolution.scale_factor_override() != wanted {
        window.resolution.set_scale_factor_override(wanted);
    }
    if observed != output {
        window
            .resolution
            .set_physical_resolution(output.x, output.y);
    }
    *previous_output = Some(output);
}

#[cfg(target_os = "android")]
fn hold_pace(
    profile: Res<RenderProfile>,
    pacer: Res<Pacer>,
    started: Option<ResMut<crate::FrameStart>>,
) {
    let refreshes = match profile.refreshes {
        Pace::Held(refreshes) => refreshes,
        // Without a picture to shrink there is nothing to try.
        Pace::Auto if profile.adaptive_scale => pacer.hold(),
        _ => return,
    };
    if let (Some(host), Some(mut started)) = (crate::ANDROID_HOST.get(), started) {
        started.0 = (host.wait)(refreshes).map(|start| (start, refreshes));
    }
}

/// The cores whose top speed is the highest, when cores differ.
#[cfg(target_os = "android")]
fn fastest_cores() -> Vec<usize> {
    let speeds: Vec<(usize, u64)> = (0..64)
        .filter_map(|core| {
            let path = format!("/sys/devices/system/cpu/cpu{core}/cpufreq/cpuinfo_max_freq");
            let speed = std::fs::read_to_string(path).ok()?.trim().parse().ok()?;
            Some((core, speed))
        })
        .collect();
    let top = speeds.iter().map(|(_, speed)| *speed).max().unwrap_or(0);
    let fastest: Vec<usize> = speeds
        .iter()
        .filter(|(_, speed)| *speed == top)
        .map(|(core, _)| *core)
        .collect();
    if fastest.len() == speeds.len() {
        Vec::new()
    } else {
        fastest
    }
}

/// Keeps the thread that runs this schedule on the fastest cores, at speed.
#[cfg(target_os = "android")]
fn pin(mut done: Local<bool>) {
    if *done {
        return;
    }
    *done = true;
    if let Some(pinner) = crate::THREAD_PINNER.get() {
        pinner(&fastest_cores());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tablet(profile: RenderProfile) -> (App, Entity) {
        let mut app = App::new();
        app.insert_resource(profile)
            .init_resource::<Time<Real>>()
            .init_resource::<ScaleGovernor>()
            .init_resource::<Pacer>()
            .init_resource::<Native>();
        build(&mut app, &profile);
        let mut window = Window::default();
        window.resolution.set_physical_resolution(1600, 900);
        window.resolution.set_scale_factor(2.0);
        let id = app.world_mut().spawn((window, PrimaryWindow)).id();
        for _ in 0..11 {
            app.update();
        }
        (app, id)
    }

    #[test]
    fn resize_stalls_do_not_trigger_a_second_resolution_drop() {
        let (mut app, id) = tablet(RenderProfile::low());
        let mut tick = |ms: u64, count: usize| {
            for _ in 0..count {
                app.world_mut()
                    .resource_mut::<Time<Real>>()
                    .advance_by(std::time::Duration::from_millis(ms));
                app.update();
            }
            app.world().get::<Window>(id).unwrap().physical_width()
        };
        // Flush the zero-time setup frames, then miss one window.
        assert_eq!(tick(5000, 1), 800);
        assert_eq!(tick(41, 49), 720);
        tick(83, 2);
        assert_eq!(tick(34, 70), 720);
        assert_eq!(tick(38, 56), 680, "sustained overload still counts");
    }

    #[test]
    fn marginal_thirty_fps_does_not_provoke_repeated_resize_trials() {
        let profile = RenderProfile::low();
        let mut governor = ScaleGovernor::default();
        assert!(governor.observe(42., 2.));
        assert!(governor.observe(37., 2.));
        for _ in 0..3 {
            for mean in [33.1, 33.6, 33.3, 33.9, 34.1, 33.4, 33.7, 33.4] {
                assert!(!governor.observe(mean, 2.));
            }
        }
        assert!((governor.scale(&profile) - 0.425).abs() < 1e-6);
        assert!(governor.observe(31., 16.));
    }

    #[test]
    fn small_misses_keep_an_intermediate_picture_and_stable_touch_coordinates() {
        let (mut app, id) = tablet(RenderProfile::low());
        for (mean, seconds, width) in [
            (42.6, 2., 720),
            (36.4, 2., 680),
            (33.4, 16., 680),
            (32., 16., 720),
            // A failed trial should return to the last working size.
            (41., 2., 680),
            (32., 16., 680),
            (32., 16., 720),
            (32., 16., 800),
        ] {
            app.world_mut()
                .resource_mut::<ScaleGovernor>()
                .observe(mean, seconds);
            app.update();
            let window = app.world().get::<Window>(id).unwrap();
            assert_eq!(window.physical_width(), width);
            assert!((window.width() - 800.).abs() < 0.01);
        }
    }

    #[test]
    fn adaptive_native_resolution_can_step_down_and_recover() {
        let profile = RenderProfile::parse(true, "full,adaptive=on").unwrap();
        let (mut app, id) = tablet(profile);
        for (mean, seconds, width) in [
            (45., 2., 1440),
            (45., 2., 1280),
            (30., 16., 1440),
            (30., 16., 1600),
        ] {
            assert!(app
                .world_mut()
                .resource_mut::<ScaleGovernor>()
                .observe(mean, seconds));
            app.update();
            let window = app.world().get::<Window>(id).unwrap();
            assert_eq!(window.physical_width(), width);
            assert!((window.width() - 800.).abs() < 0.01);
        }
        assert_eq!(
            app.world()
                .get::<Window>(id)
                .unwrap()
                .resolution
                .scale_factor_override(),
            None
        );
    }

    #[test]
    fn resize_refreshes_native_size_and_never_shrinks_the_previous_output() {
        let (mut app, id) = tablet(RenderProfile::low());
        for _ in 0..3 {
            app.update();
            assert_eq!(
                app.world().get::<Window>(id).unwrap().physical_size(),
                UVec2::new(800, 450)
            );
        }
        let mut window = app.world_mut().get_mut::<Window>(id).unwrap();
        window.resolution.set_physical_resolution(1400, 800);
        window.resolution.set_scale_factor(2.5);
        app.update();
        assert_eq!(
            app.world().resource::<Native>().0,
            Some((UVec2::new(1400, 800), 2.5))
        );
        let mut window = app.world_mut().get_mut::<Window>(id).unwrap();
        assert_eq!(window.physical_size(), UVec2::new(700, 400));
        assert_eq!(window.resolution.scale_factor(), 1.25);
        window.resolution.set_scale_factor(3.0);
        app.update();
        let mut window = app.world_mut().get_mut::<Window>(id).unwrap();
        assert_eq!(window.resolution.scale_factor(), 1.5);
        window.resolution.set_physical_resolution(0, 0);
        app.update();
        assert_eq!(
            app.world().get::<Window>(id).unwrap().physical_size(),
            UVec2::ZERO
        );
    }
}
