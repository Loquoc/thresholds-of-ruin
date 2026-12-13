//! Interacting with the world: the cell under the mouse, what a click there
//! would do, the inventory panel and object keys.
//!
//! Every action is decided from the view the server sent, as the ASCII
//! client decides it; the server stays the authority and explains refusals.
use crate::{
    net::{Cmd, View},
    props::{Accent, Model, PropLibrary},
    stand, Game, Net,
};
use bevy::{prelude::*, window::PrimaryWindow};
use std::collections::HashSet;
use tor_client_common::items::ItemOperation;
use tor_protocol::{ActorTarget, ItemTarget, Position};

use tor_client_3d_model::{
    approach_cells, attack_at_hand, describe_focus, known_cells, step_toward, Focus,
};
pub(crate) use tor_client_3d_model::{direction, Intent};

trait IntentAccent {
    fn accent(&self) -> Accent;
}
impl IntentAccent for Intent {
    fn accent(&self) -> Accent {
        match self {
            Intent::Attack(_) | Intent::Charge(_) => Accent::Danger,
            Intent::Travel(_) => Accent::Travel,
            _ => Accent::Gold,
        }
    }
}

/// The hovered cell and what is known of it.
#[derive(Resource, Default)]
pub struct Hover {
    /// In steady world grid coordinates.
    pub(super) cell: Option<IVec3>,
    pub(super) title: String,
    description: String,
    intent: Option<Intent>,
    /// What is under the pointer, for aiming abilities at creatures.
    focus: Option<Focus>,
    over_ui: bool,
    pile: Option<Position>,
    /// True when explicit aiming is active or hovering a distant foe with a ranged launcher.
    aiming: bool,
}

impl Hover {
    /// The cursor for what a click here would do.
    pub(crate) fn pointer(&self) -> crate::cursor::Pointer {
        if self.over_ui || self.cell.is_none() {
            return crate::cursor::Pointer::Default;
        }
        if self.aiming {
            return crate::cursor::Pointer::Aim;
        }
        if self.pile.is_some() {
            return crate::cursor::Pointer::Grasp;
        }
        crate::cursor::pointer(self.intent.as_ref())
    }
}

/// A click's errand that takes several turns: walking up to an item or a
/// creature, then picking it up or attacking.
#[derive(Resource, Default)]
pub struct Pursuit {
    goal: Option<Goal>,
    steps: u32,
    /// The view the last step was sent from; the next waits for a newer one.
    sent_at: Option<u64>,
    /// Journeys asked of the server's travel so far; after a few, or once
    /// one is refused, the errand walks a step at a time instead.
    travels: u32,
    /// A journey was just asked for; a status after it means it was refused.
    travelling: bool,
    travel_refused: bool,
    /// The final pick-up or blow has been sent; done unless it was refused.
    finishing: bool,
    refused: u32,
}

impl Pursuit {
    pub(crate) fn active(&self) -> bool {
        self.goal.is_some()
    }

    pub(crate) fn chase(&mut self, actor: ActorTarget) {
        *self = Self {
            goal: Some(Goal::Attack(actor)),
            ..default()
        };
    }

    pub(crate) fn fetch(&mut self, item: ItemTarget) {
        *self = Self {
            goal: Some(Goal::Take(item)),
            ..default()
        };
    }

    /// The beat's caution fired on authoritative facts: a newcomer or a wound
    /// needs the player, so a fetch errand stops. A chase continues, because a
    /// fight is expected to wound and its quarry is already in view.
    pub(crate) fn interrupt(&mut self) {
        if matches!(self.goal, Some(Goal::Take(_))) {
            *self = Self::default();
        }
    }
}

#[derive(Clone, Copy)]
enum Goal {
    Take(ItemTarget),
    Attack(ActorTarget),
}

#[derive(Resource, Default)]
pub struct Panel {
    pub open: bool,
    pub(crate) page: crate::equipment::Page,
    pub(crate) equipment_slot: Option<u16>,
    pub(crate) browser: tor_client_3d_model::InventoryBrowser,
    pub(crate) scope: Option<crate::inventory::Scope>,
    pub(crate) search_focused: bool,
    pub(crate) keyboard_captured: bool,
    pub(crate) dirty: bool,
    pub(crate) reset_scroll: bool,
    pub(crate) scroll: f32,
    built_for: u64,
    reconciled_for: u64,
    /// Whether the panel was opened for the identification choice now waiting.
    prompted: bool,
    /// The projectile prompt it was last built with.
    shown_projectile: Option<crate::net::ProjectilePrompt>,
    /// Its actions in plan order, for the number keys.
    pub(crate) actions: Vec<(String, PanelButton)>,
}

#[derive(Component)]
pub(crate) struct Selection(Accent);

/// Reusable floor-cell markers along the active 3D aiming ray (teal=short, gold=long, red=out/blocked).
#[derive(Component)]
pub(crate) struct AimRayMarker(usize, Accent);

const MAX_RAY_MARKERS: usize = 16;

#[derive(Component)]
pub(crate) struct Tooltip;

#[derive(Component)]
pub(crate) enum TooltipLine {
    Title,
    Hint,
    Body,
}

type TooltipFilter = (With<Tooltip>, Without<Selection>);

#[derive(Component)]
pub(crate) struct PanelRoot;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelButton {
    Take(ItemTarget),
    Drop(ItemTarget),
    Use(ItemTarget, ItemOperation),
    /// Hold a directional device until a direction is chosen.
    Aim(ItemTarget),
    /// Zap a device that offers yourself as its target.
    ZapSelf(ItemTarget),
    Identify(Option<ItemTarget>),
    /// The view's granted ability at this index.
    Ability(usize),
    Escape(tor_protocol::HoldTarget),
    ProjectileChoose(usize),
    ProjectileNext,
    ProjectilePrevious,
    ProjectileCancel,
}

use crate::chrome::{BUTTON, GOLD, HOT, INK, MUTED, STONE};

pub fn setup(
    mut commands: Commands,
    mut library: ResMut<PropLibrary>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for accent in [Accent::Gold, Accent::Danger, Accent::Travel, Accent::Teal] {
        let model: Model = library.selection(accent, &mut meshes);
        commands
            .spawn((Selection(accent), Transform::default(), Visibility::Hidden))
            .with_children(|parent| model.attach(parent));
    }
    for accent in [Accent::Teal, Accent::Gold, Accent::Danger] {
        for index in 0..MAX_RAY_MARKERS {
            let model: Model = library.selection(accent, &mut meshes);
            commands
                .spawn((
                    AimRayMarker(index, accent),
                    Transform::default(),
                    Visibility::Hidden,
                ))
                .with_children(|parent| model.attach(parent));
        }
    }
    commands
        .spawn((
            Tooltip,
            Node {
                border_radius: BorderRadius::all(Val::Px(4.0)),
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                max_width: Val::Px(320.0),
                padding: UiRect::all(Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                row_gap: Val::Px(3.0),
                ..default()
            },
            BackgroundColor(STONE),
            BorderColor::all(GOLD),
            Visibility::Hidden,
            GlobalZIndex(10),
        ))
        .with_children(|tip| {
            tip.spawn((
                TooltipLine::Title,
                Text::new(""),
                TextFont {
                    font: crate::chrome::FONT,
                    font_size: 16.0,
                    ..default()
                },
                TextColor(INK),
            ));
            tip.spawn((
                TooltipLine::Hint,
                Text::new(""),
                TextFont {
                    font: crate::chrome::FONT,
                    font_size: 13.0,
                    ..default()
                },
                TextColor(GOLD),
            ));
            tip.spawn((
                TooltipLine::Body,
                Text::new(""),
                TextFont {
                    font: crate::chrome::FONT,
                    font_size: 13.0,
                    ..default()
                },
                TextColor(MUTED),
            ));
        });
    commands.spawn((
        PanelRoot,
        crate::chrome::BlockWorld,
        crate::chrome::FrameSkin,
        GlobalZIndex(5),
        Interaction::default(),
        Node {
            border_radius: BorderRadius::all(Val::Px(6.0)),
            position_type: PositionType::Absolute,
            right: Val::Px(16.0),
            top: Val::Px(16.0),
            bottom: Val::Px(184.0),
            width: Val::Percent(54.0),
            min_width: Val::Px(320.0),
            max_width: Val::Percent(94.0),
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(12.0)),
            border: UiRect::all(Val::Px(1.0)),
            row_gap: Val::Px(6.0),
            ..default()
        },
        BackgroundColor(STONE),
        BorderColor::all(GOLD),
        Visibility::Hidden,
    ));
}

/// Find the floor cell under the mouse and read what is there.
pub fn hover(
    window: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform), crate::portrait::ExplorationCamera>,
    ui: crate::chrome::UiPointer,
    game: Res<Game>,
    mut hover: ResMut<Hover>,
    models: crate::picking::Models,
    picker: Option<Res<crate::pile_picker::PilePicker>>,
) {
    *hover = Hover::default();
    hover.over_ui = ui.over();
    if picker.is_some_and(|p| p.captures()) {
        return;
    }
    let (Ok(window), Ok((camera, eye)), Some(view)) =
        (window.single(), camera.single(), &game.view)
    else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(eye, cursor) else {
        return;
    };
    // Match the scene's permanent omission of overhead terrain.
    let Some(focus) = models.select(ray, view, game.offset, false) else {
        return;
    };
    let Some(local) = focus.position(view) else {
        return;
    };
    let cell = crate::ivec(local) + game.offset;
    // Aggregate geometry and its floor cell select the cell, never an arbitrary item.
    if matches!(focus, Focus::Cell(_)) && crate::pile_picker::is_pile(view, local) {
        hover.cell = Some(cell);
        hover.focus = Some(focus);
        hover.pile = Some(local);
        hover.title = format!(
            "Loot pile — {} stacks",
            crate::pile_picker::stack_count(view, local)
        );
        hover.description = if view.has_control {
            "Click to choose one item."
        } else {
            "Click to inspect the pile."
        }
        .into();
        return;
    }
    let (title, description, intent) = describe_focus(view, focus);
    if title.is_empty() {
        return;
    }
    hover.cell = Some(cell);
    hover.focus = Some(focus);
    hover.title = title;
    hover.description = description;
    let ranged_charge =
        matches!(intent, Some(Intent::Charge(_))) && view.equipped_ranged_launcher().is_some();
    hover.aiming = game.aiming.is_some() || ranged_charge;
    hover.intent = intent;
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn show_hover(
    time: Res<Time>,
    game: Res<Game>,
    hover: Res<Hover>,
    touch: Option<Res<crate::hud::TouchControls>>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut marks: Query<(&Selection, &mut Transform, &mut Visibility), Without<AimRayMarker>>,
    mut ray_marks: Query<(&AimRayMarker, &mut Transform, &mut Visibility), Without<Selection>>,
    mut tooltip: Query<(&mut Node, &mut Visibility), (TooltipFilter, Without<AimRayMarker>)>,
    mut labels: Query<(&TooltipLine, &mut Text)>,
) {
    let shown = hover.cell.filter(|_| !hover.over_ui);
    let accent = if hover.aiming {
        Accent::Danger
    } else {
        hover.intent.as_ref().map_or(Accent::Teal, Intent::accent)
    };
    let pulse = 1.0 + (time.elapsed_secs() * 4.0).sin() * 0.03;
    for (selection, mut transform, mut visibility) in &mut marks {
        match shown {
            Some(cell) if selection.0 == accent => {
                transform.translation = stand(cell) + Vec3::Y * 0.02;
                transform.scale = Vec3::new(pulse, 1.0, pulse);
                *visibility = Visibility::Visible;
            }
            _ => *visibility = Visibility::Hidden,
        }
    }

    // 3D floor-cell aiming ray + range band preview when aiming or hovering a ranged shot.
    let active_range = match &game.aiming {
        Some(crate::Aim::Projectile { range }) => *range,
        None if hover.aiming => game
            .view
            .as_ref()
            .and_then(|v| v.equipped_ranged_launcher())
            .and_then(|(w, _)| w.launch_range),
        _ => None,
    };
    let ray_cells = if hover.aiming {
        if let (Some(view), Some(cell)) = (game.view.as_ref(), shown) {
            let local = cell - game.offset;
            tor_client_3d_model::aim_ray_cells(
                view,
                Position {
                    x: local.x,
                    y: local.y,
                    z: local.z,
                },
                active_range,
            )
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    for (marker, mut transform, mut visibility) in &mut ray_marks {
        if let Some(step) = ray_cells.get(marker.0) {
            let want = match step.band {
                tor_client_3d_model::RangeBand::Short => Accent::Teal,
                tor_client_3d_model::RangeBand::Long => Accent::Gold,
                tor_client_3d_model::RangeBand::OutOfRange => Accent::Danger,
            };
            if marker.1 == want {
                let world_cell = crate::ivec(step.position) + game.offset;
                transform.translation = stand(world_cell) + Vec3::Y * 0.025;
                transform.scale = Vec3::new(0.72, 1.0, 0.72);
                *visibility = Visibility::Visible;
                continue;
            }
        }
        *visibility = Visibility::Hidden;
    }

    let Ok((mut node, mut visibility)) = tooltip.single_mut() else {
        return;
    };
    let window = window.single().ok();
    let cursor = window.and_then(Window::cursor_position);
    let size = window.map_or(Vec2::ZERO, |w| w.size());
    match (shown, cursor) {
        (Some(_), Some(cursor)) => {
            if touch.is_some() && game.aiming.is_some() {
                // On tablet aim mode, pin tooltip near top-center away from the fingertip.
                node.left = Val::Px((size.x * 0.5 - 140.0).max(8.0));
                node.top = Val::Px(64.0);
            } else {
                let left = if cursor.x + 350.0 > size.x {
                    cursor.x - 340.0
                } else {
                    cursor.x + 18.0
                };
                let top = if cursor.y + 120.0 > size.y {
                    cursor.y - 100.0
                } else {
                    cursor.y + 14.0
                };
                node.left = Val::Px(left.max(4.0));
                node.top = Val::Px(top.max(4.0));
            }
            *visibility = Visibility::Visible;
            let aim_hint = if let Some(aim) = &game.aiming {
                let band = ray_cells
                    .last()
                    .map(|c| format!(" ({})", c.band.label()))
                    .unwrap_or_default();
                let verb = match aim {
                    crate::Aim::Device(_) => "Click to zap here",
                    crate::Aim::Projectile { .. } => "Click to fire here",
                    crate::Aim::Ability { .. } => "Click to cast here",
                };
                Some(format!("{verb}{band}"))
            } else if hover.aiming {
                let band = ray_cells
                    .last()
                    .map(|c| format!(" ({})", c.band.label()))
                    .unwrap_or_default();
                Some(format!("Click to shoot{band}"))
            } else {
                None
            };
            for (line, mut text) in &mut labels {
                match line {
                    TooltipLine::Title => text.0.clone_from(&hover.title),
                    TooltipLine::Hint => {
                        text.0 = aim_hint.clone().unwrap_or_else(|| {
                            hover.intent.as_ref().map_or("", Intent::hint).into()
                        });
                    }
                    TooltipLine::Body => text.0.clone_from(&hover.description),
                }
            }
        }
        _ => *visibility = Visibility::Hidden,
    }
}

fn send(net: &Net, game: &mut Game, command: Cmd) {
    game.send(net, command);
}

#[allow(clippy::too_many_arguments)]
pub fn click(
    mouse: Res<ButtonInput<MouseButton>>,
    hover: Res<Hover>,
    net: Res<Net>,
    mut game: ResMut<Game>,
    mut pursuit: ResMut<Pursuit>,
    mut panel: Option<ResMut<Panel>>,
    mut dock: Option<ResMut<crate::dock::DockState>>,
    touch: Option<Res<crate::hud::TouchControls>>,
    mut picker: Option<ResMut<crate::pile_picker::PilePicker>>,
) {
    if picker.as_ref().is_some_and(|p| p.captures()) {
        return;
    }
    if hover.over_ui || game.screen.is_some() {
        return;
    }
    // Right-Click in the world: cancel explicit aim, or cast the bound RMB skill!
    if mouse.just_pressed(MouseButton::Right) {
        if game.aiming.take().is_some() {
            if game.projectile.is_some() {
                send(
                    &net,
                    &mut game,
                    Cmd::Projectile(tor_client_3d_model::ProjectileStep::Cancel),
                );
            } else {
                game.status = "You stop aiming.".into();
            }
            if let Some(dock) = dock.as_deref_mut() {
                dock.dirty = true;
            }
            return;
        }
        if let (Some(dock), Some(panel)) = (dock.as_deref_mut(), panel.as_deref_mut()) {
            if let Some(entry) = dock.hotbar.rmb.clone() {
                let target_cell = hover.cell.map(|c| {
                    let local = c - game.offset;
                    [local.x, local.y, local.z]
                });
                let target_actor = match hover.focus {
                    Some(Focus::Actor(id)) => Some(id),
                    _ => None,
                };
                crate::dock::activate_entry(
                    &entry,
                    target_cell,
                    target_actor,
                    &net,
                    &mut game,
                    panel,
                    dock,
                );
            }
        }
        return;
    }
    // Touch drag-to-aim fires on release; desktop fires on press.
    let aim_trigger = if touch.is_some() && game.aiming.is_some() {
        mouse.just_released(MouseButton::Left)
    } else {
        mouse.just_pressed(MouseButton::Left)
    };
    if !aim_trigger {
        return;
    }
    if let (Some(at), Some(view), Some(picker)) = (hover.pile, game.view.as_ref(), picker.as_mut())
    {
        if !game.fatal && game.aiming.is_none() && picker.open_at(view, at) {
            *pursuit = Pursuit::default();
            return;
        }
    }
    if let (Some(aim), Some(cell)) = (&game.aiming, hover.cell) {
        let local = cell - game.offset;
        if let Some(command) = aim.cell([local.x, local.y, local.z]) {
            game.aiming = None;
            *pursuit = Pursuit::default();
            if let Some(dock) = dock.as_deref_mut() {
                dock.dirty = true;
            }
            send(&net, &mut game, command);
            return;
        }
    }
    // An ability waiting for a creature takes the clicked one.
    if let (Some(aim), Some(Focus::Actor(actor))) = (&game.aiming, hover.focus) {
        if let Some(command) = aim.at(actor) {
            game.aiming = None;
            if let Some(dock) = dock.as_deref_mut() {
                dock.dirty = true;
            }
            send(&net, &mut game, command);
            return;
        }
    }
    *pursuit = Pursuit::default();
    match &hover.intent {
        Some(Intent::Fetch(item)) => pursuit.goal = Some(Goal::Take(*item)),
        Some(Intent::Charge(actor)) => {
            // Auto-switch LMB to ranged fire when wielding a disclosed ranged launcher!
            if let (Some(view), Some(cell), Some(dock), Some(panel)) = (
                game.view.as_ref(),
                hover.cell,
                dock.as_deref_mut(),
                panel.as_deref_mut(),
            ) {
                if let Some((launcher, ability)) = view.equipped_ranged_launcher() {
                    let local = cell - game.offset;
                    let ability_id = ability.id.clone();
                    let launcher_id = launcher.id;
                    crate::dock::start_auto_ranged_fire(
                        ability_id,
                        launcher_id,
                        [local.x, local.y, local.z],
                        &net,
                        &mut game,
                        panel,
                        dock,
                    );
                    return;
                }
            }
            pursuit.goal = Some(Goal::Attack(*actor));
        }
        Some(intent) => {
            if let Some(command) = intent.command() {
                if matches!(command, Cmd::Move(_) | Cmd::Travel(_)) {
                    game.send_move(&net, command, true);
                } else {
                    send(&net, &mut game, command);
                }
            }
        }
        None => {}
    }
}

/// Carry out a clicked errand a step at a time: walk the known floor toward
/// the item or creature, then pick it up or strike. Any key calls it off.
pub fn pursue(
    keys: Res<ButtonInput<KeyCode>>,
    net: Res<Net>,
    mut game: ResMut<Game>,
    mut pursuit: ResMut<Pursuit>,
) {
    let Some(goal) = pursuit.goal else {
        return;
    };
    if keys.get_just_pressed().next().is_some() {
        *pursuit = Pursuit::default();
        return;
    }
    // Each step waits for the view it produced (a request made from a stale
    // revision is refused), and for presentation to come within the plan's
    // bounded lead, so the walk keeps moving without racing ahead of the screen.
    let fresh = pursuit.sent_at != Some(game.view_serial) || game.since_send > 1.5;
    if game.busy || game.fatal || !fresh || !game.playback.within_lead() {
        return;
    }
    if pursuit.travelling {
        pursuit.travelling = false;
        // A stale revision only means the state moved on: ask again.
        if game.status.starts_with("Refresh") {
            pursuit.travels = pursuit.travels.saturating_sub(1);
        } else if !game.status.is_empty() {
            pursuit.travel_refused = true;
        }
    }
    if pursuit.finishing {
        if game.status.is_empty() {
            *pursuit = Pursuit::default();
            return;
        }
        pursuit.finishing = false;
        pursuit.refused += 1;
        if pursuit.refused > 5 {
            *pursuit = Pursuit::default();
            return;
        }
    }
    let Some(view) = &game.view else {
        return;
    };
    if !view.can_act {
        // Mid-fight, time moves on only when asked: continue until our turn.
        if view.actors.iter().any(|a| a.hostile) {
            pursuit.sent_at = Some(game.view_serial);
            game.send_planned(&net, Cmd::Wait);
        }
        return;
    }
    let feet = view.feet;
    let command = match goal {
        Goal::Take(id) => match view.items.iter().find(|i| i.id == id) {
            None => None,
            Some(item) if item.reachable => {
                pursuit.finishing = true;
                Some(Cmd::Take(id))
            }
            Some(item) => {
                let key = known_cells(view)
                    .find(|c| c.position == item.position)
                    .map(|c| c.key.to_owned());
                let goals = HashSet::from([item.position]);
                journey(&mut pursuit, view, key, &goals)
            }
        },
        Goal::Attack(id) => match view.actors.iter().find(|a| a.id == id && a.hostile) {
            None => None,
            Some(_) => {
                match attack_at_hand(view, id) {
                    Some(command) => {
                        pursuit.finishing = true;
                        Some(command)
                    }
                    None => {
                        let goals = approach_cells(view, id);
                        // Travel to the open cell beside it nearest to us.
                        let key = known_cells(view)
                            .filter(|c| goals.contains(&c.position))
                            .min_by_key(|c| {
                                [
                                    (c.position.x, feet.x),
                                    (c.position.y, feet.y),
                                    (c.position.z, feet.z),
                                ]
                                .into_iter()
                                .map(|(a, b)| (i64::from(a) - i64::from(b)).abs())
                                .max()
                                .unwrap_or(0)
                            })
                            .map(|c| c.key.to_owned());
                        journey(&mut pursuit, view, key, &goals)
                    }
                }
            }
        },
    };
    pursuit.steps += 1;
    if std::env::var_os("TOR_3D_DEBUG").is_some() {
        eprintln!(
            "pursue: step {} {}",
            pursuit.steps,
            match &command {
                Some(Cmd::Move(d)) => format!("move {d:?}"),
                Some(Cmd::Take(_)) => "take".into(),
                Some(Cmd::Travel(_)) => "travel".into(),
                Some(_) => "other".into(),
                None => "none".into(),
            }
        );
    }
    match command {
        Some(command) if pursuit.steps <= 80 => {
            pursuit.travelling = matches!(command, Cmd::Travel(_));
            pursuit.sent_at = Some(game.view_serial);
            game.send_planned(&net, command);
        }
        _ => {
            if command.is_none() && pursuit.steps > 1 {
                // The item or creature is gone: nothing more to do.
            } else {
                game.status = "You can't find a way there.".into();
            }
            *pursuit = Pursuit::default();
        }
    }
}

/// The next move of an errand toward a cell: the server's own travel while
/// it serves (a journey can stop short when something comes into view, so
/// it is asked again), then single steps over the known floor.
fn journey(
    pursuit: &mut Pursuit,
    view: &View,
    key: Option<String>,
    goals: &HashSet<Position>,
) -> Option<Cmd> {
    match key {
        Some(key) if pursuit.travels < 4 && !pursuit.travel_refused => {
            pursuit.travels += 1;
            Some(Cmd::Travel(key))
        }
        _ => step_toward(view, goals).map(Cmd::Move),
    }
}

/// G picks up, X opens or closes a door beside you, I shows your pack.
#[allow(clippy::too_many_arguments)]
pub fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    hover: Res<Hover>,
    net: Res<Net>,
    mut game: ResMut<Game>,
    mut panel: ResMut<Panel>,
    mut dock: Option<ResMut<crate::dock::DockState>>,
    mut exit: MessageWriter<AppExit>,
    picker: Option<Res<crate::pile_picker::PilePicker>>,
    session: Option<ResMut<crate::session::Session>>,
) {
    panel.keyboard_captured = picker.is_some_and(|p| p.captures());
    if panel.keyboard_captured {
        return;
    }
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);

    if panel.open && crate::inventory::grid(&game) && ctrl && keys.just_pressed(KeyCode::KeyF) {
        panel.search_focused = true;
        panel.keyboard_captured = true;
        panel.dirty = true;
        return;
    }
    if panel.open && panel.search_focused {
        panel.keyboard_captured = true;
        if keys.just_pressed(KeyCode::Escape) {
            panel.search_focused = false;
            panel.dirty = true;
        }
        return;
    }

    // Secondary screens: ASCII-matching Ctrl shortcuts + Function-key 3D aliases.
    use crate::screen::{toggle, Screen};
    if keys.just_pressed(KeyCode::F10) || (ctrl && keys.just_pressed(KeyCode::KeyX)) {
        panel.open = false;
        toggle(&net, &mut game, Screen::Advancement);
        return;
    }
    if ctrl && keys.just_pressed(KeyCode::KeyP) {
        panel.open = false;
        toggle(&net, &mut game, Screen::History);
        return;
    }
    if keys.just_pressed(KeyCode::F5) {
        let snapshot = game.view.as_ref().map(|view| view.shown.snapshot.clone());
        if let Some(snapshot) = snapshot.filter(|_| {
            game.screen.as_ref().is_none_or(|open| {
                matches!(
                    open,
                    Screen::Note { .. } | Screen::Places { .. } | Screen::History
                )
            })
        }) {
            toggle(
                &net,
                &mut game,
                Screen::Note {
                    snapshot,
                    private: true,
                    report: false,
                },
            );
        }
        return;
    }
    if keys.just_pressed(KeyCode::F11)
        && game
            .screen
            .as_ref()
            .is_none_or(|open| *open == Screen::Charts)
    {
        panel.open = false;
        toggle(&net, &mut game, Screen::Charts);
        return;
    }
    if let Some(open) = game.screen.clone() {
        if keys.just_pressed(KeyCode::Escape) {
            toggle(&net, &mut game, open);
        }
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        if let Some(dock) = dock.as_deref_mut() {
            if dock.rmb_picker_open {
                dock.rmb_picker_open = false;
                dock.dirty = true;
                return;
            }
            dock.pending_auto_fire = None;
        }
        if game.projectile.is_some() {
            game.aiming = None;
            send(
                &net,
                &mut game,
                Cmd::Projectile(tor_client_3d_model::ProjectileStep::Cancel),
            );
        } else if game.aiming.take().is_some() {
            game.status = "You stop aiming.".into();
        } else if panel.open {
            panel.open = false;
        } else if let Some(mut session) = session {
            session.ask_to_leave();
        } else {
            exit.write(AppExit::Success);
        }
        if let Some(dock) = dock.as_deref_mut() {
            dock.dirty = true;
        }
        return;
    }

    // Unified Inventory + Paperdoll on ASCII `i`.
    if !ctrl && !shift && keys.just_pressed(KeyCode::KeyI) {
        panel.toggle_page(crate::equipment::Page::Inventory);
        return;
    }
    if keys.just_pressed(KeyCode::F8) {
        send(&net, &mut game, Cmd::Resume);
        return;
    }
    if keys.just_pressed(KeyCode::F9) {
        send(&net, &mut game, Cmd::Cancel);
        return;
    }

    // Number keys follow the visible pack labels while the panel is open.
    // The world hotbar owns those keys again once the panel closes.
    const DIGITS: [KeyCode; 10] = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
        KeyCode::Digit0,
    ];
    if !ctrl && !shift {
        if let Some(slot) = DIGITS.iter().position(|key| keys.just_pressed(*key)) {
            if panel.open {
                if let Some((_, action)) = panel.actions.get(slot).cloned() {
                    activate(action, &net, &mut panel, &mut game);
                }
            } else if let Some(dock) = dock.as_deref_mut() {
                if let Some(entry) = dock.hotbar.slots[slot].clone() {
                    crate::dock::activate_entry(
                        &entry, None, None, &net, &mut game, &mut panel, dock,
                    );
                }
            }
            return;
        }
    }

    let Some(view) = game.view.clone() else {
        return;
    };
    if ctrl {
        return;
    }

    // ASCII `s`: Search ability directly on self.
    if !shift && keys.just_pressed(KeyCode::KeyS) {
        if let Some(search) = view
            .abilities
            .iter()
            .find(|a| tor_client_3d_model::is_search_ability(a))
        {
            if let Some(dock) = dock.as_deref_mut() {
                crate::dock::activate_entry(
                    &tor_client_3d_model::HotbarEntry::Ability(search.id.clone()),
                    None,
                    None,
                    &net,
                    &mut game,
                    &mut panel,
                    dock,
                );
            } else if let Some(own) = view.actors.iter().find(|a| a.is_self).map(|a| a.id) {
                send(
                    &net,
                    &mut game,
                    Cmd::Ability(
                        search.id.clone(),
                        tor_client_3d_model::AbilityTarget::Actor(own),
                    ),
                );
            }
        } else {
            game.status = "You do not have a Search ability here.".into();
        }
        return;
    }

    // ASCII `f`: Fire with equipped launcher (or first directional projectile ability).
    if !shift && keys.just_pressed(KeyCode::KeyF) {
        let proj = view.equipped_ranged_launcher().map(|(_, a)| a).or_else(|| {
            view.abilities
                .iter()
                .find(|a| a.target == tor_protocol::AbilityTargetKind::DirectionalProjectile)
        });
        if let Some(ability) = proj {
            if let Some(dock) = dock.as_deref_mut() {
                crate::dock::activate_entry(
                    &tor_client_3d_model::HotbarEntry::Ability(ability.id.clone()),
                    None,
                    None,
                    &net,
                    &mut game,
                    &mut panel,
                    dock,
                );
            } else {
                send(
                    &net,
                    &mut game,
                    Cmd::Projectile(tor_client_3d_model::ProjectileStep::Start(
                        ability.id.clone(),
                    )),
                );
            }
        } else {
            game.status = "You have no ranged firing ability.".into();
        }
        return;
    }

    // ASCII `t`: Throw ability.
    if !shift && keys.just_pressed(KeyCode::KeyT) {
        let throw = view
            .abilities
            .iter()
            .find(|a| {
                a.target == tor_protocol::AbilityTargetKind::DirectionalProjectile
                    && (a.id.to_ascii_lowercase().contains("throw")
                        || a.label.to_ascii_lowercase().contains("throw"))
            })
            .or_else(|| {
                view.abilities
                    .iter()
                    .find(|a| a.target == tor_protocol::AbilityTargetKind::DirectionalProjectile)
            });
        if let Some(ability) = throw {
            if let Some(dock) = dock.as_deref_mut() {
                crate::dock::activate_entry(
                    &tor_client_3d_model::HotbarEntry::Ability(ability.id.clone()),
                    None,
                    None,
                    &net,
                    &mut game,
                    &mut panel,
                    dock,
                );
            } else {
                send(
                    &net,
                    &mut game,
                    Cmd::Projectile(tor_client_3d_model::ProjectileStep::Start(
                        ability.id.clone(),
                    )),
                );
            }
        } else {
            game.status = "You have no throwing ability.".into();
        }
        return;
    }

    // ASCII `Z` (Shift+Z): Abilities / RMB skill picker; `z`: Zap a carried device.
    if keys.just_pressed(KeyCode::KeyZ) {
        if shift {
            if let Some(dock) = dock.as_deref_mut() {
                dock.rmb_picker_open = !dock.rmb_picker_open;
                dock.dirty = true;
            }
        } else {
            let wands: Vec<_> = view
                .inventory
                .iter()
                .filter(|i| i.device.is_some())
                .collect();
            if wands.len() == 1 {
                let wand = wands[0];
                if let Some(dock) = dock.as_deref_mut() {
                    crate::dock::activate_entry(
                        &tor_client_3d_model::HotbarEntry::Item(wand.id),
                        None,
                        None,
                        &net,
                        &mut game,
                        &mut panel,
                        dock,
                    );
                }
            } else {
                panel.open = true;
                panel.set_page(crate::equipment::Page::Inventory);
                panel
                    .browser
                    .set_filter(tor_client_3d_model::InventoryFilter::Usable);
                panel.dirty = true;
            }
        }
        return;
    }

    // ASCII `,` (and `g`): Pick up nearest reachable item.
    if (!shift && keys.just_pressed(KeyCode::Comma)) || (!shift && keys.just_pressed(KeyCode::KeyG))
    {
        let feet = view.feet;
        let item = view
            .items
            .iter()
            .filter(|i| i.reachable)
            .min_by_key(|i| (i.position.x - feet.x).abs() + (i.position.y - feet.y).abs());
        match item.map(|i| i.id) {
            Some(item) => send(&net, &mut game, Cmd::Take(item)),
            None => game.status = "There is nothing here to pick up.".into(),
        }
        return;
    }

    // ASCII `o` (open door) and `c` (close door).
    if !shift && keys.any_just_pressed([KeyCode::KeyO, KeyCode::KeyC]) {
        let want_open = keys.just_pressed(KeyCode::KeyO);
        let hovered = hover
            .intent
            .clone()
            .filter(|i| matches!(i, Intent::Door(_, open) if *open == want_open));
        let adjacent = || {
            view.visible
                .iter()
                .filter_map(|cell| cell.door.as_ref())
                .find(|door| door.reachable && door.open != want_open)
                .map(|door| Intent::Door(door.id, want_open))
        };
        match hovered.or_else(adjacent) {
            Some(intent) => {
                if let Some(command) = intent.command() {
                    send(&net, &mut game, command);
                }
            }
            None => {
                game.status = if want_open {
                    "There is no closed door beside you."
                } else {
                    "There is no open door beside you."
                }
                .into();
            }
        }
        return;
    }

    // ASCII `x`: Swap primary wielded weapon and designated secondary weapon
    // (or stow wielded weapon as secondary if none designated, matching ASCII `x`).
    if !shift && keys.just_pressed(KeyCode::KeyX) {
        if let Some(dock) = dock.as_deref_mut() {
            let primary = view
                .inventory
                .iter()
                .find(|i| i.equipped.is_some() && i.class == tor_protocol::ItemClass::Weapon)
                .map(|i| i.id);
            let secondary = dock.secondary_weapon.filter(|id| {
                view.inventory
                    .iter()
                    .any(|i| i.id == *id && i.equipped.is_none())
            });
            match (primary, secondary) {
                (Some(prim), Some(sec)) => {
                    dock.secondary_weapon = Some(prim);
                    dock.start_swap(&net, &mut game, prim, sec);
                    dock.dirty = true;
                }
                (None, Some(sec)) => {
                    dock.secondary_weapon = None;
                    send(&net, &mut game, Cmd::Use(sec, ItemOperation::Equip));
                    dock.dirty = true;
                }
                (Some(prim), None) => {
                    dock.secondary_weapon = Some(prim);
                    send(&net, &mut game, Cmd::Use(prim, ItemOperation::Unequip));
                    dock.dirty = true;
                }
                (None, None) => {
                    game.status = "No primary or secondary weapon to swap. Select a weapon in Pack (i) to set Secondary.".into();
                }
            }
        }
        return;
    }

    // ASCII item-screen shortcuts: `w`/`W`/`P` (gear), `q`/`e`/`r`/`a` (usable), `d` (drop).
    if keys.any_just_pressed([
        KeyCode::KeyW,
        KeyCode::KeyP,
        KeyCode::KeyQ,
        KeyCode::KeyE,
        KeyCode::KeyR,
        KeyCode::KeyA,
        KeyCode::KeyD,
    ]) {
        let filter = if keys.any_just_pressed([KeyCode::KeyW, KeyCode::KeyP]) {
            tor_client_3d_model::InventoryFilter::Gear
        } else if keys.just_pressed(KeyCode::KeyD) {
            tor_client_3d_model::InventoryFilter::All
        } else {
            tor_client_3d_model::InventoryFilter::Usable
        };
        panel.open = true;
        panel.set_page(crate::equipment::Page::Inventory);
        panel.browser.set_filter(filter);
        panel.dirty = true;
    }
}

/// Rebuild the inventory panel when it opens or what it shows changes.
pub fn panel(
    mut commands: Commands,
    mut panel: ResMut<Panel>,
    game: Res<Game>,
    dock: Option<Res<crate::dock::DockState>>,
    drag: Option<Res<crate::drag::DragState>>,
    mut root: Query<(Entity, &mut Visibility), With<PanelRoot>>,
    scroll: Query<&ScrollPosition, With<crate::inventory::Scroll>>,
) {
    let Ok((root, mut visibility)) = root.single_mut() else {
        return;
    };
    // Only a pending identification choice auto-opens the pack; projectile choices
    // render in the compact inline dock popover so firing never jerks the camera.
    let waiting = game.view.as_ref().is_some_and(|v| v.identify.is_some());
    if waiting && !panel.prompted {
        panel.open = true;
        panel.built_for = u64::MAX;
    }
    panel.prompted = waiting;
    // Never despawn/rebuild tiles mid-drag (otherwise drag-to-equip loses its source!).
    if drag
        .as_deref()
        .is_some_and(|d| d.pending.is_some() || d.active.is_some())
    {
        return;
    }
    if let Some(view) = &game.view {
        if panel
            .scope
            .as_ref()
            .is_none_or(|scope| !scope.matches(view))
        {
            panel.browser = default();
            if panel.page == crate::equipment::Page::Equipment {
                panel
                    .browser
                    .set_filter(tor_client_3d_model::InventoryFilter::Gear);
            }
            panel.equipment_slot = None;
            panel.scope = Some(crate::inventory::Scope::of(view));
            panel.search_focused = false;
            panel.reset_scroll = true;
            panel.dirty = true;
        }
        if panel.reconciled_for != game.view_serial || panel.dirty {
            panel.browser.reconcile(view);
            panel.reconciled_for = game.view_serial;
        }
    }
    if !panel.open || !crate::inventory::grid(&game) {
        panel.search_focused = false;
    }
    let wanted = if panel.open && game.screen.is_none() {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    visibility.set_if_neq(wanted);
    if !panel.open
        || (!panel.dirty
            && panel.built_for == game.view_serial
            && panel.shown_projectile == game.projectile)
    {
        return;
    }
    if panel.reset_scroll || panel.shown_projectile != game.projectile {
        panel.scroll = 0.0;
    } else if let Ok(scroll) = scroll.single() {
        panel.scroll = scroll.y;
    }
    panel.dirty = false;
    panel.reset_scroll = false;
    panel.shown_projectile.clone_from(&game.projectile);
    panel.built_for = game.view_serial;
    commands.entity(root).despawn_related::<Children>();
    let Some(view) = &game.view else {
        return;
    };
    let lines = crate::pack::plan(view, game.projectile.as_ref());
    panel.actions = crate::pack::actions(&lines);
    commands.entity(root).with_children(|ui| {
        if crate::inventory::grid(&game) {
            if panel.page == crate::equipment::Page::Equipment {
                crate::equipment::draw(ui, view, &panel);
            } else {
                crate::inventory::draw(ui, view, &panel, dock.as_deref(), &lines);
            }
        } else {
            ui.spawn((
                crate::chrome::ScrollArea,
                crate::inventory::Scroll,
                ScrollPosition(Vec2::new(0., panel.scroll)),
                Node {
                    flex_direction: FlexDirection::Column,
                    overflow: Overflow::scroll_y(),
                    flex_grow: 1.0,
                    min_height: Val::Px(0.0),
                    row_gap: Val::Px(6.0),
                    ..default()
                },
            ))
            .with_children(|body| draw_lines(body, &lines));
        }
    });
}

pub(crate) fn draw_lines(ui: &mut ChildSpawnerCommands, lines: &[crate::pack::Line]) {
    let mut position = 0;
    for line in lines {
        match line {
            crate::pack::Line::Heading(text) => heading(ui, text),
            crate::pack::Line::Note(text) => note(ui, text),
            crate::pack::Line::Row {
                label,
                detail,
                actions,
            } => {
                let labelled: Vec<(String, PanelButton)> = actions
                    .iter()
                    .map(|(text, button)| {
                        let key = crate::pack::hotkey(position);
                        position += 1;
                        (
                            key.map_or_else(|| (*text).to_string(), |key| format!("{key} {text}")),
                            *button,
                        )
                    })
                    .collect();
                row(ui, label, detail.as_deref(), &labelled);
            }
        }
    }
}

fn heading(ui: &mut ChildSpawnerCommands, text: &str) {
    ui.spawn((
        Text::new(text),
        TextFont {
            font: crate::chrome::FONT,
            font_size: 17.0,
            ..default()
        },
        TextColor(GOLD),
    ));
}

fn note(ui: &mut ChildSpawnerCommands, text: &str) {
    ui.spawn((
        Text::new(text),
        TextFont {
            font: crate::chrome::FONT,
            font_size: 12.0,
            ..default()
        },
        TextColor(MUTED),
    ));
}

pub(crate) fn row(
    ui: &mut ChildSpawnerCommands,
    label: &str,
    detail: Option<&str>,
    actions: &[(String, PanelButton)],
) {
    ui.spawn(Node {
        flex_direction: FlexDirection::Row,
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        column_gap: Val::Px(6.0),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|line| {
        line.spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 1.0,
            ..default()
        })
        .with_children(|names| {
            names.spawn((
                Text::new(label),
                TextFont {
                    font: crate::chrome::FONT,
                    font_size: 15.0,
                    ..default()
                },
                TextColor(INK),
            ));
            if let Some(detail) = detail {
                names.spawn((
                    Text::new(detail),
                    TextFont {
                        font: crate::chrome::FONT,
                        font_size: 12.0,
                        ..default()
                    },
                    TextColor(MUTED),
                ));
            }
        });
        line.spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            flex_shrink: 1.0,
            max_width: Val::Percent(100.0),
            column_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|buttons| {
            for (text, action) in actions {
                buttons
                    .spawn((
                        Button,
                        *action,
                        Node {
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(BUTTON),
                        BorderColor::all(GOLD),
                    ))
                    .with_child((
                        Text::new(text.as_str()),
                        TextFont {
                            font: crate::chrome::FONT,
                            font_size: 13.0,
                            ..default()
                        },
                        TextColor(INK),
                    ));
            }
        });
    });
}

pub fn panel_buttons(
    net: Res<Net>,
    mut panel: ResMut<Panel>,
    mut game: ResMut<Game>,
    mut buttons: Query<(&Interaction, &PanelButton, &mut BackgroundColor), Changed<Interaction>>,
) {
    if !panel.open {
        return;
    }
    for (interaction, action, mut background) in &mut buttons {
        match interaction {
            Interaction::Pressed => activate(*action, &net, &mut panel, &mut game),
            Interaction::Hovered => background.0 = HOT,
            Interaction::None => background.0 = BUTTON,
        }
    }
}

/// Carry out a pack action, whether clicked or chosen by its number key.
pub(crate) fn activate(action: PanelButton, net: &Net, panel: &mut Panel, game: &mut Game) {
    let command = match action {
        PanelButton::Take(item) => Cmd::Take(item),
        PanelButton::Drop(item) => Cmd::Drop(item),
        PanelButton::Use(item, operation) => Cmd::Use(item, operation),
        PanelButton::ZapSelf(item) => Cmd::ZapSelf(item),
        PanelButton::Identify(item) => Cmd::Identify(item),
        PanelButton::Escape(hold) => Cmd::Escape(hold),
        PanelButton::ProjectileChoose(index) => {
            Cmd::Projectile(tor_client_3d_model::ProjectileStep::Choose(index))
        }
        PanelButton::ProjectileNext => Cmd::Projectile(tor_client_3d_model::ProjectileStep::Next),
        PanelButton::ProjectilePrevious => {
            Cmd::Projectile(tor_client_3d_model::ProjectileStep::Previous)
        }
        PanelButton::ProjectileCancel => {
            Cmd::Projectile(tor_client_3d_model::ProjectileStep::Cancel)
        }
        PanelButton::Aim(item) => {
            // Close the pack so the map takes the direction.
            game.aiming = Some(crate::Aim::Device(item));
            game.status = "Choose a direction to zap. Esc cancels.".into();
            panel.open = false;
            return;
        }
        PanelButton::Ability(index) => {
            let Some(view) = &game.view else { return };
            let Some(ability) = view.abilities.get(index).cloned() else {
                return;
            };
            let own = view.actors.iter().find(|a| a.is_self).map(|a| a.id);
            match (ability.target, own) {
                (tor_protocol::AbilityTargetKind::DirectionalProjectile, _) => {
                    Cmd::Projectile(tor_client_3d_model::ProjectileStep::Start(ability.id))
                }
                (tor_protocol::AbilityTargetKind::SelfOnly, Some(own)) => {
                    Cmd::Ability(ability.id, tor_client_3d_model::AbilityTarget::Actor(own))
                }
                (target, _) => {
                    game.status = match target {
                        tor_protocol::AbilityTargetKind::SelfStep
                        | tor_protocol::AbilityTargetKind::DirectionalRay => {
                            format!("Choose a direction for {}. Esc cancels.", ability.label)
                        }
                        _ => format!("Click a creature for {}. Esc cancels.", ability.label),
                    };
                    game.aiming = Some(crate::Aim::Ability {
                        id: ability.id,
                        target,
                    });
                    panel.open = false;
                    return;
                }
            }
        }
    };
    send(net, game, command);
}
#[cfg(test)]
mod pile_tests {
    use super::*;
    fn fixture() -> View {
        let mut view = crate::test_support::view(0);
        view.visible.push(tor_protocol::CellView {
            position: view.feet,
            wall: false,
            lit: true,
            key: "floor".into(),
            material: String::new(),
            asset: None,
            trap: None,
            door: None,
            stairs_up: false,
            stairs_down: false,
            place_hint: false,
            object_presentation: None,
            visible_faces: 0,
            face_overrides: Vec::new(),
            style: None,
        });
        for i in 0..5 {
            view.items.push(tor_client_3d_model::GroundItem {
                surface: tor_client_3d_model::ItemSurface::Neutral,
                id: ItemTarget::from_digest([i; 32]),
                name: "unidentified potion".into(),
                quantity: 1,
                position: view.feet,
                reachable: true,
                model: tor_client_3d_model::ItemModel::Potion,
                class: tor_protocol::ItemClass::Potion,
                description: String::new(),
                corpse_seed: None,
                corpse_model: tor_client_3d_model::CreatureModel::Placeholder,
            });
        }
        view
    }
    #[test]
    fn pile_click_opens_chooser_without_submitting_an_arbitrary_item_or_travel() {
        let view = fixture();
        let at = view.feet;
        let (net, mut sent) = crate::net::test_channel();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(net)
            .init_resource::<Game>()
            .init_resource::<Pursuit>()
            .init_resource::<crate::pile_picker::PilePicker>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, click);
        app.world_mut()
            .resource_mut::<Pursuit>()
            .fetch(view.items[0].id);
        app.world_mut().resource_mut::<Game>().view = Some(view);
        app.insert_resource(Hover {
            cell: Some(IVec3::ZERO),
            pile: Some(at),
            focus: Some(Focus::Cell(at)),
            ..default()
        });
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        app.update();
        assert!(app
            .world()
            .resource::<crate::pile_picker::PilePicker>()
            .open());
        assert!(!app.world().resource::<Pursuit>().active());
        assert!(sent.try_recv().is_err());
        assert_eq!(
            app.world().resource::<Hover>().pointer(),
            crate::cursor::Pointer::Grasp
        );
    }
    #[test]
    fn pile_click_guards_and_cell_aim_preserve_their_distinct_commands() {
        for mode in 0..4 {
            let obscured = mode == 0;
            let mut view = fixture();
            let at = view.feet;
            if mode == 1 {
                view.visible.clear();
            }
            let (net, mut sent) = crate::net::test_channel();
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .insert_resource(net)
                .init_resource::<Game>()
                .init_resource::<Pursuit>()
                .init_resource::<crate::pile_picker::PilePicker>()
                .init_resource::<ButtonInput<MouseButton>>()
                .add_systems(Update, click);
            app.world_mut().resource_mut::<Game>().view = Some(view);
            if mode == 2 {
                app.world_mut().resource_mut::<Game>().aiming =
                    Some(crate::Aim::Device(ItemTarget::from_digest([0; 32])));
            }
            if mode == 3 {
                app.world_mut().resource_mut::<Game>().fatal = true;
            }
            app.insert_resource(Hover {
                cell: Some(IVec3::ZERO),
                pile: Some(at),
                over_ui: obscured,
                ..default()
            });
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            app.update();
            assert!(!app
                .world()
                .resource::<crate::pile_picker::PilePicker>()
                .open());
            if mode == 2 {
                // An active cell aim takes precedence over pile selection.
                // It must send the intended aim, never fetch an arbitrary stack.
                assert!(matches!(sent.try_recv().unwrap().command,
                    Cmd::ZapCell(item, [0, 0, 0]) if item == ItemTarget::from_digest([0; 32])));
                assert!(sent.try_recv().is_err());
                assert!(app.world().resource::<Game>().aiming.is_none());
            } else {
                assert!(sent.try_recv().is_err());
            }
        }
    }
    #[test]
    fn pack_numbers_take_precedence_until_the_panel_closes() {
        let mut view = fixture();
        view.has_control = true;
        view.can_act = true;
        let (net, mut sent) = crate::net::test_channel();
        let mut app = App::new();
        app.insert_resource(net)
            .init_resource::<Game>()
            .init_resource::<Hover>()
            .init_resource::<Panel>()
            .init_resource::<crate::dock::DockState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<AppExit>()
            .add_systems(Update, keys);
        app.world_mut().resource_mut::<Game>().view = Some(view);
        app.world_mut()
            .resource_mut::<crate::dock::DockState>()
            .hotbar
            .slots[0] = Some(tor_client_3d_model::HotbarEntry::Ability(
            "unavailable".into(),
        ));
        let target = ItemTarget::from_digest([1; 32]);
        {
            let mut panel = app.world_mut().resource_mut::<Panel>();
            panel.open = true;
            panel
                .actions
                .push(("Identify".into(), PanelButton::Identify(Some(target))));
        }
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Digit1);
        app.update();
        assert!(matches!(sent.try_recv().unwrap().command,Cmd::Identify(Some(id)) if id==target));
        assert!(sent.try_recv().is_err());
        app.world_mut().resource_mut::<Panel>().open = false;
        app.world_mut().resource_mut::<Game>().busy = false;
        let mut input = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        input.reset_all();
        input.press(KeyCode::Digit1);
        app.update();
        assert!(app
            .world()
            .resource::<Game>()
            .status
            .contains("unavailable"));
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn open_picker_blocks_world_keyboard_movement_abilities_and_camera_turn() {
        let mut view = fixture();
        view.has_control = true;
        view.can_act = true;
        let (net, mut sent) = crate::net::test_channel();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(net)
            .init_resource::<Game>()
            .init_resource::<Hover>()
            .init_resource::<Panel>()
            .init_resource::<crate::CameraRig>()
            .init_resource::<crate::pile_picker::PilePicker>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<bevy::input::mouse::MouseWheel>()
            .add_message::<AppExit>()
            .add_systems(Update, (keys, crate::camera::input).chain());
        assert!(app
            .world_mut()
            .resource_mut::<crate::pile_picker::PilePicker>()
            .open_at(&view, view.feet));
        app.world_mut().resource_mut::<Game>().view = Some(view);
        for key in [
            KeyCode::ArrowUp,
            KeyCode::KeyQ,
            KeyCode::KeyG,
            KeyCode::F2,
            KeyCode::Digit1,
        ] {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(key);
        }
        app.update();
        assert!(app.world().resource::<Panel>().keyboard_captured);
        assert_eq!(app.world().resource::<crate::CameraRig>().facing, 0);
        assert!(app.world().resource::<Game>().screen.is_none());
        assert!(sent.try_recv().is_err());
    }
}
