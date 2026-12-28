//! Single-finger tablet input shares the mouse path used by the HUD and world.
use bevy::{prelude::*, window::PrimaryWindow};

/// The screen size and scale factor before the surface was shrunk.
#[cfg(any(target_os = "android", test))]
#[derive(Resource, Default)]
pub(super) struct Native(pub(super) Option<(UVec2, f32)>);

pub(super) fn install(app: &mut App) {
    #[cfg(any(target_os = "android", test))]
    app.init_resource::<Native>();
    app.add_systems(
        PreUpdate,
        (
            #[cfg(any(target_os = "android", test))]
            normalize_touches.before(bevy::input::InputSystems),
            touch
                .after(bevy::input::InputSystems)
                .before(bevy::ui::UiSystems::Focus),
        ),
    );
}

/// Winit divides native pixels by the drawing surface's current DPI.
/// Convert once when each event arrives, before Bevy retains the position.
/// A held finger may have no new event when the governor changes scale.
#[cfg(any(target_os = "android", test))]
fn normalize_touches(
    native: Res<Native>,
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    mut events: MessageMutator<bevy::input::touch::TouchInput>,
) {
    let (Some((size, _)), Ok((id, window))) = (native.0, windows.single()) else {
        events.clear();
        return;
    };
    let scale = window.physical_size().as_vec2() / size.as_vec2();
    for event in events.read() {
        if event.window == id {
            event.position *= scale;
        }
    }
}

/// Multi-touch gesture & pointer bridge for tablet targets:
/// - Two fingers: pinch-to-zoom and horizontal drag to orbit the camera.
/// - One finger: acts as the left mouse button while down, keeping cursor
///   position synced for tap, drag-and-drop, and touch drag-to-aim.
#[derive(Default)]
struct MultiTouch {
    held: Option<u64>,
    /// A finger that landed in the frame another lifted. At a tablet's frame
    /// rate quick taps overlap this way, and each one is still a tap.
    next: Option<(u64, Vec2)>,
    gesture: Option<Gesture>,
}

struct Gesture {
    fingers: [u64; 2],
    distance: f32,
    zooming: bool,
    center_x: f32,
    orbit: crate::camera::OrbitDrag,
}

fn touch(
    touches: Res<Touches>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut rig: Option<ResMut<crate::CameraRig>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut state: Local<MultiTouch>,
    drag: Option<ResMut<crate::drag::DragState>>,
) {
    if state.held.is_none()
        && state.next.is_none()
        && state.gesture.is_none()
        && touches.iter().next().is_none()
    {
        return;
    }
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    let mut pressed = touches.iter();
    let pair = (pressed.next(), pressed.next());
    // A release confirms a drop or aimed action. Losing the gesture to
    // the OS or to a pinch must discard it without producing that edge.
    if let Some(id) = state.held {
        if pair.1.is_some() || touches.just_canceled(id) {
            state.held = None;
            state.next = None;
            mouse.reset(MouseButton::Left);
            if let Some(mut drag) = drag {
                *drag = default();
            }
        }
    }
    if let (Some(first), Some(second)) = pair {
        let a = first.position();
        let b = second.position();
        let dist = a.distance(b);
        let center_x = (a.x + b.x) * 0.5;
        let mut fingers = [first.id(), second.id()];
        fingers.sort_unstable();
        // Never bridge two different finger pairs. A third finger can
        // change iteration order even while the first two stay in place.
        if pressed.next().is_some() {
            state.gesture = None;
            return;
        }
        if let (Some(previous), Some(rig)) = (state.gesture.as_mut(), rig.as_deref_mut()) {
            if previous.fingers == fingers && !touches.any_just_pressed() {
                let delta = dist - previous.distance;
                // Reject initial jitter only. Once pinching, even subpixel
                // movement belongs to the gesture.
                if previous.zooming || delta.abs() > 1.5 {
                    rig.distance = (rig.distance - delta * 0.035).clamp(4.0, 32.0);
                    previous.distance = dist;
                    previous.zooming = true;
                }
                rig.facing += previous.orbit.steps(center_x - previous.center_x, 36.);
                previous.center_x = center_x;
                return;
            }
        }
        state.gesture = Some(Gesture {
            fingers,
            distance: dist,
            zooming: false,
            center_x,
            orbit: default(),
        });
        return;
    }
    state.gesture = None;

    match state.held {
        None => {
            let landed = state
                .next
                .take()
                .filter(|(id, _)| !touches.just_canceled(*id))
                .or_else(|| {
                    let finger = touches.iter_just_pressed().next()?;
                    Some((finger.id(), finger.position()))
                });
            if let Some((id, point)) = landed {
                state.held = Some(id);
                window.set_cursor_position(Some(point));
                mouse.press(MouseButton::Left);
            }
        }
        // Android gives the next tap the same finger id. A held finger that
        // lands again lifted in between, however short the gap.
        Some(id) => match touches
            .get_pressed(id)
            .filter(|_| !touches.just_pressed(id))
        {
            Some(finger) => {
                let point = finger.position();
                if window.cursor_position() != Some(point) {
                    window.set_cursor_position(Some(point));
                }
            }
            None => {
                mouse.release(MouseButton::Left);
                state.held = None;
                // The release needs a frame of its own before the next press.
                state.next = touches
                    .iter_just_pressed()
                    .next()
                    .map(|finger| (finger.id(), finger.position()));
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        app::HierarchyPropagatePlugin,
        camera::RenderTarget,
        input::{
            touch::{TouchInput, TouchPhase},
            InputPlugin, InputSystems,
        },
        math::Affine2,
        ui::{
            ui_focus_system, update::propagate_ui_target_cameras, ComputedUiTargetCamera,
            RelativeCursorPosition, UiStack, UiSystems, UiTargetCamera,
        },
    };

    #[test]
    fn desktop_profile_routes_touch_only_events_to_the_primary_pointer() {
        let mut app = App::new();
        app.add_plugins((
            InputPlugin,
            super::super::plugin(super::super::RenderProfile::full()),
        ));
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.world_mut().write_message(TouchInput {
            window,
            phase: TouchPhase::Started,
            position: Vec2::splat(80.),
            id: 1,
            force: None,
        });
        app.update();
        assert!(app
            .world()
            .resource::<ButtonInput<MouseButton>>()
            .just_pressed(MouseButton::Left));
    }

    #[test]
    fn canceled_touches_and_pinches_never_confirm_a_drop_or_aim() {
        for (id, phase) in [(1, TouchPhase::Canceled), (2, TouchPhase::Started)] {
            let mut app = App::new();
            app.add_plugins(InputPlugin);
            install(&mut app);
            let window = app
                .world_mut()
                .spawn((Window::default(), PrimaryWindow))
                .id();
            let event = |id, phase| TouchInput {
                window,
                phase,
                position: Vec2::splat(80.),
                id,
                force: None,
            };
            app.world_mut().write_message(event(1, TouchPhase::Started));
            app.update();
            assert!(app
                .world()
                .resource::<ButtonInput<MouseButton>>()
                .pressed(MouseButton::Left));
            app.world_mut().write_message(event(id, phase));
            app.update();
            let mouse = app.world().resource::<ButtonInput<MouseButton>>();
            assert!(!mouse.pressed(MouseButton::Left));
            assert!(!mouse.just_released(MouseButton::Left));
        }
    }

    #[test]
    fn a_tap_landing_in_the_frame_another_lifts_is_still_pressed() {
        // The same finger id is what Android reports for successive taps.
        for (second, lifts) in [(1, false), (1, true), (2, false), (2, true)] {
            let mut app = App::new();
            app.add_plugins(InputPlugin);
            install(&mut app);
            let window = app
                .world_mut()
                .spawn((Window::default(), PrimaryWindow))
                .id();
            let touch = |app: &mut App, id, phase, x| {
                app.world_mut().write_message(TouchInput {
                    window,
                    phase,
                    position: Vec2::new(x, 50.),
                    id,
                    force: None,
                });
            };
            touch(&mut app, 1, TouchPhase::Started, 10.);
            app.update();
            // One slow frame holds the lift, the next tap, and maybe its lift.
            touch(&mut app, 1, TouchPhase::Ended, 10.);
            touch(&mut app, second, TouchPhase::Started, 90.);
            if lifts {
                touch(&mut app, second, TouchPhase::Ended, 90.);
            }
            app.update();
            let mouse = app.world().resource::<ButtonInput<MouseButton>>();
            assert!(mouse.just_released(MouseButton::Left), "first tap lifts");
            app.update();
            let mouse = app.world().resource::<ButtonInput<MouseButton>>();
            assert!(mouse.just_pressed(MouseButton::Left), "second tap lands");
            let at = app
                .world()
                .get::<Window>(window)
                .unwrap()
                .cursor_position()
                .unwrap();
            assert_eq!(at.x, 90.);
            if !lifts {
                touch(&mut app, second, TouchPhase::Ended, 90.);
            }
            app.update();
            let mouse = app.world().resource::<ButtonInput<MouseButton>>();
            assert!(mouse.just_released(MouseButton::Left), "second tap lifts");
        }
    }

    #[test]
    fn two_finger_gestures_keep_small_moves_and_restart_on_replacement() {
        for frames in [1, 4, 30, 60, 120] {
            let mut app = App::new();
            app.add_plugins(InputPlugin)
                .init_resource::<crate::CameraRig>();
            install(&mut app);
            let window = app
                .world_mut()
                .spawn((Window::default(), PrimaryWindow))
                .id();
            let event = |id, phase, x| TouchInput {
                window,
                phase,
                position: Vec2::new(x, 300.),
                id,
                force: None,
            };
            for i in 0..=frames {
                let phase = if i == 0 {
                    TouchPhase::Started
                } else {
                    TouchPhase::Moved
                };
                let t = i as f32 / frames as f32;
                app.world_mut()
                    .write_message(event(1, phase, 200. + 50. * t));
                app.world_mut()
                    .write_message(event(2, phase, 400. + 110. * t));
                app.update();
            }
            let rig = app.world().resource::<crate::CameraRig>();
            assert!(
                (rig.distance - 11.9).abs() < 0.001,
                "{frames} frames: {}",
                rig.distance
            );
            assert_eq!(rig.facing, 2, "{frames} frames");
            app.world_mut()
                .write_message(event(1, TouchPhase::Ended, 250.));
            app.world_mut()
                .write_message(event(3, TouchPhase::Started, 100.));
            app.update();
            let rig = app.world().resource::<crate::CameraRig>();
            assert_eq!(rig.facing, 2);
            assert!((rig.distance - 11.9).abs() < 0.001);
        }
    }

    #[test]
    fn changing_surface_scale_does_not_move_held_touches_or_zoom_the_camera() {
        let mut app = App::new();
        app.add_plugins(InputPlugin)
            .init_resource::<crate::CameraRig>();
        install(&mut app);
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.world_mut().resource_mut::<Native>().0 = Some((UVec2::new(1600, 900), 2.0));
        let resize = |app: &mut App, width, height, dpi| {
            let mut win = app.world_mut().get_mut::<Window>(window).unwrap();
            win.resolution.set_scale_factor_override(Some(dpi));
            win.resolution.set_physical_resolution(width, height);
        };
        let event = |id, phase, x, dpi| TouchInput {
            window,
            phase,
            id,
            force: None,
            position: Vec2::new(x, 360.) / dpi,
        };
        resize(&mut app, 800, 450, 1.);
        app.world_mut()
            .write_message(event(1, TouchPhase::Started, 600., 1.));
        app.update();
        resize(&mut app, 720, 405, 0.9);
        app.update();
        let point = app
            .world()
            .get::<Window>(window)
            .unwrap()
            .cursor_position()
            .unwrap();
        assert!(point.distance(Vec2::new(300., 180.)) < 0.01, "{point:?}");
        app.world_mut()
            .write_message(event(2, TouchPhase::Started, 1000., 0.9));
        app.update();
        let distance = app.world().resource::<crate::CameraRig>().distance;
        resize(&mut app, 640, 360, 0.8);
        // Only one finger reports an event after the governor changes size.
        app.world_mut()
            .write_message(event(2, TouchPhase::Moved, 1000., 0.8));
        app.update();
        let rig = app.world().resource::<crate::CameraRig>();
        assert_eq!(rig.distance, distance);
        assert_eq!(rig.facing, 0);
        app.world_mut()
            .write_message(event(2, TouchPhase::Moved, 1040., 0.8));
        app.update();
        let rig = app.world().resource::<crate::CameraRig>();
        assert!((rig.distance - (distance - 20. * 0.035)).abs() < 0.001);
    }

    #[test]
    fn tablet_taps_reach_ui_focus_in_the_current_frame_at_actual_surface_scale() {
        let mut app = App::new();
        // Register focus first to expose reliance on insertion order.
        app.add_plugins((
            InputPlugin,
            HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(PostUpdate),
        ))
        .init_resource::<UiScale>()
        .insert_resource(super::super::RenderProfile::low())
        .init_resource::<super::super::ScaleGovernor>()
        .add_systems(
            PreUpdate,
            ui_focus_system.in_set(UiSystems::Focus).after(InputSystems),
        )
        .add_systems(Update, propagate_ui_target_cameras);
        install(&mut app);
        app.add_systems(
            PreUpdate,
            crate::chrome::controls::update.after(UiSystems::Focus),
        );
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        let camera = app
            .world_mut()
            .spawn((Camera::default(), RenderTarget::default()))
            .id();
        let button = app
            .world_mut()
            .spawn((
                Node::default(),
                UiTargetCamera(camera),
                crate::chrome::ControlState::default(),
                InheritedVisibility::VISIBLE,
                ComputedNode {
                    size: Vec2::splat(32.),
                    ..default()
                },
            ))
            .id();
        let mut stack = UiStack::default();
        stack.uinodes.push(button);
        stack.partition.push(0..1);
        app.insert_resource(stack);
        app.update();

        let native = UVec2::new(1200, 800);
        let point = Vec2::new(840., 480.);
        // The low profile wants 0.5 even while the native surface is settling.
        // A governor adjustment may also take effect between touch events.
        for (id, size, dpi) in [
            (1, native, 2.0),
            (2, UVec2::new(600, 400), 1.0),
            (3, UVec2::new(540, 360), 0.9),
        ] {
            let world = app.world_mut();
            if id != 1 {
                world.resource_mut::<Native>().0 = Some((native, 2.0));
            }
            let centre = point * size.as_vec2() / native.as_vec2();
            world
                .entity_mut(button)
                .insert(UiGlobalTransform::from(Affine2::from_translation(centre)));
            let mut win = world.get_mut::<Window>(window).unwrap();
            win.resolution.set_scale_factor_override(Some(dpi));
            win.resolution.set_physical_resolution(size.x, size.y);
            win.set_cursor_position(Some(Vec2::splat(10.)));
            // This matches Winit's conversion from a native pixel to TouchInput.
            let event = |phase| TouchInput {
                window,
                phase,
                position: point / dpi,
                id,
                force: None,
            };
            world.write_message(event(TouchPhase::Started));
            app.update();
            let world = app.world();
            assert!(world
                .resource::<ButtonInput<MouseButton>>()
                .just_pressed(MouseButton::Left));
            let focus = world.get::<RelativeCursorPosition>(button).unwrap();
            assert!(focus.cursor_over(), "tap {id}: {focus:?}");
            assert_eq!(
                world.get::<crate::chrome::ControlState>(button),
                Some(&crate::chrome::ControlState::Pressed)
            );
            assert!(
                world
                    .get::<Window>(window)
                    .unwrap()
                    .physical_cursor_position()
                    .unwrap()
                    .distance(centre)
                    < 0.01
            );
            app.world_mut().write_message(event(TouchPhase::Ended));
            app.update();
            assert!(app
                .world()
                .resource::<ButtonInput<MouseButton>>()
                .just_released(MouseButton::Left));
        }
    }
}
