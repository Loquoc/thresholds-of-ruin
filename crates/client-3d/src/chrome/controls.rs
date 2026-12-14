//! Pointer capture for the game's single primary pointer. Bevy handles the
//! transformed hit regions and clipping. Only the top control receives a press.
use bevy::{
    prelude::*,
    ui::{RelativeCursorPosition, UiStack},
};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[require(Node, RelativeCursorPosition)]
pub(crate) enum ControlState {
    #[default]
    Idle,
    Hovered,
    Pressed,
}

pub(crate) fn update(
    stack: Res<UiStack>,
    mouse: Res<ButtonInput<MouseButton>>,
    regions: Query<(&RelativeCursorPosition, &InheritedVisibility), With<ControlState>>,
    mut controls: Query<&mut ControlState>,
    mut previous: Local<Option<Entity>>,
) {
    let current = stack.uinodes.iter().rev().copied().find(|&entity| {
        regions
            .get(entity)
            .is_ok_and(|(cursor, visible)| visible.get() && cursor.cursor_over)
    });
    if let Some(old) = *previous {
        if Some(old) != current {
            if let Ok(mut state) = controls.get_mut(old) {
                *state = ControlState::Idle;
            }
        }
    }
    *previous = current;
    let Some(entity) = current else { return };
    let Ok(mut state) = controls.get_mut(entity) else {
        return;
    };
    // Entering another button during a drag must never activate it.
    if mouse.just_pressed(MouseButton::Left) {
        // Changed<ControlState> consumers must see each press, even if a
        // release and the next press arrived together.
        *state = ControlState::Pressed;
    } else if !mouse.pressed(MouseButton::Left) || *state != ControlState::Pressed {
        state.set_if_neq(ControlState::Hovered);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_control_owns_the_click_and_dragging_does_not_activate_its_neighbor() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<UiStack>()
            .add_systems(Update, update);
        #[derive(Resource, Default)]
        struct Presses(usize);
        app.init_resource::<Presses>().add_systems(
            Update,
            (|buttons: Query<&ControlState, Changed<ControlState>>, mut count: ResMut<Presses>| {
                count.0 += buttons
                    .iter()
                    .filter(|s| **s == ControlState::Pressed)
                    .count();
            })
            .after(update),
        );
        let [back, front] = [(); 2].map(|_| {
            app.world_mut()
                .spawn((
                    ControlState::Idle,
                    InheritedVisibility::VISIBLE,
                    RelativeCursorPosition {
                        cursor_over: true,
                        ..default()
                    },
                ))
                .id()
        });
        app.world_mut().resource_mut::<UiStack>().uinodes = vec![back, front];
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        let state = |app: &App, id| *app.world().get::<ControlState>(id).unwrap();
        assert_eq!(state(&app, front), ControlState::Pressed);
        assert_eq!(state(&app, back), ControlState::Idle);
        // A release and another press can arrive between rendered frames.
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        mouse.release(MouseButton::Left);
        mouse.press(MouseButton::Left);
        app.update();
        assert_eq!(app.world().resource::<Presses>().0, 2);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.world_mut()
            .entity_mut(front)
            .insert(InheritedVisibility::HIDDEN);
        app.update();
        assert_eq!(state(&app, front), ControlState::Idle);
        assert_eq!(state(&app, back), ControlState::Hovered);
    }
}
