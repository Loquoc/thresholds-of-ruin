//! Unified drag-and-drop for Inventory Pack Tiles, Paperdoll Equipment Slots,
//! Hotbar Slots (1-0), and World Drop.
//!
//! Uses a 10px drag threshold so normal clicks/taps still select or inspect.
//! On `--touch-controls`, the floating drag ghost is offset 48px upward above
//! the fingertip so the item icon and target drop slot stay visible.
use crate::{chrome, dock, interact, net::Cmd, Game, Net};
use bevy::{prelude::*, ui::FocusPolicy, window::PrimaryWindow};
use tor_client_3d_model::{HotbarEntry, ItemModel};
use tor_client_common::items::ItemOperation;
use tor_protocol::{ItemClass, ItemTarget};

const DRAG_THRESHOLD_PX: f32 = 10.0;
const TOUCH_GHOST_OFFSET_Y: f32 = -48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragSource {
    PackItem(ItemTarget),
    PaperdollItem { slot: u16, item: ItemTarget },
}

#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Draggable {
    pub source: DragSource,
    pub class: ItemClass,
    pub model: ItemModel,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropZone {
    PaperdollSlot(u16),
    PackGrid,
}

#[derive(Component)]
pub(crate) struct DragGhost;

#[derive(Component)]
pub(crate) struct DragGhostIcon;

#[derive(Resource, Default)]
pub(crate) struct DragState {
    pub pending: Option<(DragSource, ItemClass, ItemModel, Vec2)>,
    pub active: Option<(DragSource, ItemClass, ItemModel)>,
}

pub(crate) fn setup(mut commands: Commands) {
    commands.init_resource::<DragState>();
    commands
        .spawn((
            DragGhost,
            FocusPolicy::Pass,
            GlobalZIndex(25),
            Visibility::Hidden,
            BackgroundColor(Color::srgba(0.08, 0.06, 0.04, 0.90)),
            BorderColor(Color::srgb(0.95, 0.78, 0.34)),
            BorderRadius::all(Val::Px(4.0)),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(54.0),
                height: Val::Px(54.0),
                border: UiRect::all(Val::Px(2.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_child((
            DragGhostIcon,
            ImageNode::default(),
            Node {
                width: Val::Px(44.0),
                height: Val::Px(44.0),
                ..default()
            },
        ));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn update(
    mouse: Res<ButtonInput<MouseButton>>,
    window: Query<&Window, With<PrimaryWindow>>,
    net: Res<Net>,
    mut game: ResMut<Game>,
    mut panel: ResMut<interact::Panel>,
    mut dock: ResMut<dock::DockState>,
    mut drag: ResMut<DragState>,
    touch: Option<Res<crate::hud::TouchControls>>,
    ui_pointer: chrome::UiPointer,
    draggables: Query<(&Interaction, &Draggable)>,
    drop_zones: Query<(
        &ComputedNode,
        &GlobalTransform,
        &InheritedVisibility,
        &DropZone,
    )>,
    hotbar_slots: Query<(
        &ComputedNode,
        &GlobalTransform,
        &InheritedVisibility,
        &dock::DockButton,
    )>,
    mut ghost_q: Query<(&mut Node, &mut Visibility), With<DragGhost>>,
    mut ghost_icon_q: Query<&mut ImageNode, With<DragGhostIcon>>,
) {
    let Ok(window) = window.single() else {
        return;
    };
    let cursor = window.cursor_position();

    // 1. Start tracking a potential drag on Left press over any Draggable tile.
    if mouse.just_pressed(MouseButton::Left) {
        if let Some(pos) = cursor {
            for (interaction, draggable) in &draggables {
                if *interaction == Interaction::Pressed {
                    drag.pending = Some((draggable.source, draggable.class, draggable.model, pos));
                    break;
                }
            }
        }
    }

    // 2. Promote pending drag to active once pointer moves past DRAG_THRESHOLD_PX.
    if mouse.pressed(MouseButton::Left) {
        if let (Some((source, class, model, start)), Some(pos)) = (drag.pending, cursor) {
            if pos.distance(start) >= DRAG_THRESHOLD_PX {
                drag.active = Some((source, class, model));
                drag.pending = None;
                if let Ok(mut img) = ghost_icon_q.single_mut() {
                    *img = chrome::icon(class, model);
                }
            }
        }
    }

    // 3. Position the floating drag ghost (offset upward on touch to avoid finger occlusion).
    if let Ok((mut node, mut vis)) = ghost_q.single_mut() {
        match (drag.active, cursor) {
            (Some(_), Some(pos)) => {
                let y_off = if touch.is_some() {
                    TOUCH_GHOST_OFFSET_Y
                } else {
                    0.0
                };
                node.left = Val::Px((pos.x - 27.0).max(2.0));
                node.top = Val::Px((pos.y - 27.0 + y_off).max(2.0));
                vis.set_if_neq(Visibility::Visible);
            }
            _ => {
                vis.set_if_neq(Visibility::Hidden);
            }
        }
    }

    // 4. Complete or cancel drag on mouse release.
    if mouse.just_released(MouseButton::Left) {
        drag.pending = None;
        let Some((source, _, _)) = drag.active.take() else {
            return;
        };
        let Some(pos) = cursor else {
            return;
        };
        let point = pos * window.scale_factor();

        // Check Hotbar 1-0 slots first.
        for (node, transform, visible, button) in &hotbar_slots {
            if visible.get() && hit(node, transform, point) {
                if let dock::DockButton::HotbarSlot(slot_idx) = button {
                    let item = match source {
                        DragSource::PackItem(id) | DragSource::PaperdollItem { item: id, .. } => id,
                    };
                    dock.hotbar.assign(*slot_idx, HotbarEntry::Item(item));
                    dock.dirty = true;
                    return;
                }
            }
        }

        // Check Paperdoll slots and Pack grid drop zones.
        for (node, transform, visible, zone) in &drop_zones {
            if !visible.get() || !hit(node, transform, point) {
                continue;
            }
            match (source, *zone) {
                (DragSource::PackItem(item), DropZone::PaperdollSlot(slot)) => {
                    equip_or_swap(&net, &mut game, &mut dock, item, Some(slot));
                    panel.dirty = true;
                    return;
                }
                (DragSource::PaperdollItem { item, .. }, DropZone::PackGrid) => {
                    game.send(&net, Cmd::Use(item, ItemOperation::Unequip));
                    panel.dirty = true;
                    return;
                }
                _ => return,
            }
        }

        // Dropped completely outside framed UI panels -> Drop item to the dungeon floor!
        if !ui_pointer.over() {
            let item = match source {
                DragSource::PackItem(id) | DragSource::PaperdollItem { item: id, .. } => id,
            };
            game.send(&net, Cmd::Drop(item));
            panel.dirty = true;
        }
    }
}

/// Equip `item` into a free compatible slot, or execute a client-sequenced
/// `Unequip` -> `Equip` auto-swap if the target/matching slot is occupied.
pub(crate) fn equip_or_swap(
    net: &Net,
    game: &mut Game,
    dock: &mut dock::DockState,
    item: ItemTarget,
    preferred_slot: Option<u16>,
) {
    let Some(view) = game.view.clone() else {
        return;
    };
    let Some(carried) = view.inventory.iter().find(|i| i.id == item) else {
        return;
    };
    if carried.equipped.is_some() {
        return;
    }
    if view.equipment.has_free_slot(item) {
        if let Some(slot) = preferred_slot {
            if let Some(occupant) = view.equipment.occupant(slot) {
                if view.equipment.compatible_slots(item).any(|s| s == slot) {
                    dock.start_swap(net, game, occupant, item);
                    return;
                }
            }
        }
        game.send(net, Cmd::Use(item, ItemOperation::Equip));
        return;
    }
    let swap_slot = view.equipment.comparison_slot(item, preferred_slot);
    if let Some(occupant) = swap_slot.and_then(|s| view.equipment.occupant(s)) {
        dock.start_swap(net, game, occupant, item);
    } else {
        game.status = "No compatible equipment slot is available for that item.".into();
    }
}

fn hit(node: &ComputedNode, transform: &GlobalTransform, point: Vec2) -> bool {
    node.size().min_element() > 0.0
        && Rect::from_center_size(transform.translation().truncate(), node.size()).contains(point)
}
