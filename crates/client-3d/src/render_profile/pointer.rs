//! Single-finger tablet input shares the mouse path used by the HUD and world.
use bevy::{prelude::*, window::PrimaryWindow};

/// The screen size and scale factor before the surface was shrunk.
#[derive(Resource, Default)]
pub(super) struct Native(pub(super) Option<(UVec2, f32)>);

pub(super) fn install(app: &mut App) {
    app.init_resource::<Native>().add_systems(
        PreUpdate,
        touch
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus),
    );
}

/// Multi-touch gesture & pointer bridge for tablet targets:
/// - Two fingers: pinch-to-zoom and horizontal drag to orbit the camera.
/// - One finger: acts as the left mouse button while down, keeping cursor
///   position synced for tap, drag-and-drop, and touch drag-to-aim.
#[derive(Default)]
struct MultiTouch {
    held: Option<u64>,
    pinch_distance: Option<f32>,
    orbit_center_x: Option<f32>,
}

fn touch(
    touches: Res<Touches>,
    native: Res<Native>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut rig: Option<ResMut<crate::CameraRig>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut state: Local<MultiTouch>,
) {
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    let mut pressed = touches.iter();
    if let (Some(first), Some(second)) = (pressed.next(), pressed.next()) {
        // Cancel any single-finger click when a second finger lands.
        if state.held.take().is_some() {
            mouse.release(MouseButton::Left);
        }
        let a = first.position();
        let b = second.position();
        let dist = a.distance(b);
        let center_x = (a.x + b.x) * 0.5;
        if let (Some(prev_dist), Some(rig)) = (state.pinch_distance, rig.as_deref_mut()) {
            let delta = dist - prev_dist;
            if delta.abs() > 1.5 {
                rig.distance = (rig.distance - delta * 0.035).clamp(4.0, 32.0);
            }
        }
        if let (Some(prev_x), Some(rig)) = (state.orbit_center_x, rig.as_deref_mut()) {
            let dx = center_x - prev_x;
            if dx.abs() > 36.0 {
                rig.facing += if dx > 0.0 { 1 } else { -1 };
                state.orbit_center_x = Some(center_x);
            }
        } else {
            state.orbit_center_x = Some(center_x);
        }
        state.pinch_distance = Some(dist);
        return;
    }
    state.pinch_distance = None;
    state.orbit_center_x = None;

    // Winit already divided the native tap by the current window scale factor.
    // Match the actual surface size, including startup before shrink takes effect
    // and the last frame before a governor adjustment or resize.
    let scale = native.0.map_or(Vec2::ONE, |(size, _)| {
        window.physical_size().as_vec2() / size.as_vec2()
    });
    match state.held {
        None => {
            if let Some(finger) = touches.iter_just_pressed().next() {
                state.held = Some(finger.id());
                window.set_cursor_position(Some(finger.position() * scale));
                mouse.press(MouseButton::Left);
            }
        }
        Some(id) => match touches.get_pressed(id) {
            Some(finger) => {
                let point = finger.position() * scale;
                if window.cursor_position() != Some(point) {
                    window.set_cursor_position(Some(point));
                }
            }
            None => {
                mouse.release(MouseButton::Left);
                state.held = None;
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
