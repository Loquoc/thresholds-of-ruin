//! Persistent live HUD. It presents disclosed facts in a Diablo II-inspired
//! spatial layout: flanking Health & Resource orbs, a bottom-center action dock
//! (1-0 MMO hotbar, RMB active slot, slim secondary bars, contextual 1-tap pills,
//! and compact screen icons), top-right location/goal, and a top-left fading
//! event feed that expands into a mini scrollable log on click.
use crate::chrome::ControlState;
use crate::{chrome, dock, interact, net::Cmd, screen, Game, Net};
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::FocusPolicy,
};

const ORB_SIZE: usize = 128;
/// Seconds a new message stays fully shown, then the seconds it takes to fade.
const LOG_HOLD: f32 = 6.0;
const LOG_FADE: f32 = 1.0;
const LOG_BACKDROP: f32 = 0.58;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) enum Action {
    /// Unfolds or folds the settings/leave menu.
    Menu,
    Inventory,
    Character,
    Map,
    Journal,
    Charts,
    Screenshot,
    Wait,
    /// Standalone play: ask to save and leave for the title menu.
    Leave,
    /// A touch stand-in for a key: pressed for one frame, as the key would be.
    Press(KeyCode),
    /// Moves the camera nearer (negative) or farther, as the wheel does.
    Zoom(f32),
}

/// Compact camera touch controls (stairs/door/take are now contextual 1-tap pills).
const TOUCH_CAMERA: [(Action, &str); 4] = [
    (Action::Press(KeyCode::F2), "Turn L"),
    (Action::Press(KeyCode::F3), "Turn R"),
    (Action::Zoom(-2.5), "Zoom +"),
    (Action::Zoom(2.5), "Zoom -"),
];

/// Shows the touch buttons; present on Android or with --touch-controls.
#[derive(Resource, Default)]
pub(crate) struct TouchControls {
    pending: Vec<KeyCode>,
    held: Vec<KeyCode>,
}

/// Presses the keys touch buttons asked for after the frame's real input is
/// read, and releases them a frame later, so every key reader sees one press.
pub(crate) fn touch_keys(mut touch: ResMut<TouchControls>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    let touch = &mut *touch;
    for code in touch.held.drain(..) {
        keys.release(code);
    }
    for code in std::mem::take(&mut touch.pending) {
        keys.press(code);
        touch.held.push(code);
    }
}

/// Direct 1-click screen tray on the bottom dock (no hidden Menu detour).
const DOCK_SCREENS: [(Action, &str); 7] = [
    (Action::Character, "Stats"),
    (Action::Inventory, "Pack"),
    (Action::Map, "Map"),
    (Action::Journal, "Log"),
    (Action::Charts, "Charts"),
    (Action::Wait, "Wait"),
    (Action::Menu, "Menu"),
];

#[derive(Component, Debug)]
pub(crate) enum Field {
    Health,
    Resource,
    Readiness,
    Message,
    Log,
    Location,
    Goal,
}

#[derive(Component)]
#[require(NameplateObstacle)]
pub(crate) enum StatusFrame {
    Readiness,
    Prompt,
    Location,
}

/// Reserve this panel's measured bounds while it is visible.
#[derive(Component, Default)]
pub(crate) struct NameplateObstacle;

#[derive(Component)]
#[require(NameplateObstacle)]
pub(crate) struct LogFrame;

/// Both circular gauges on the sides of the action dock.
#[derive(Component)]
pub(crate) struct DockOrb;

/// The folding settings/leave menu above the Menu button.
#[derive(Component)]
#[require(NameplateObstacle)]
pub(crate) struct MenuList;

/// Whether the settings/leave menu is unfolded.
#[derive(Resource, Default)]
pub(crate) struct Menu {
    pub(crate) open: bool,
}

/// When the newest message arrived, by the count of lines received.
#[derive(Resource, Default)]
pub(crate) struct LogFade {
    seen: u64,
    since: f32,
}

#[derive(Resource)]
pub(crate) struct HealthOrb {
    image: Handle<Image>,
    shown: Option<(u64, u64)>,
}

impl HealthOrb {
    /// Repaints the globe for the next game, even when its health is unknown.
    pub(crate) fn forget(&mut self) {
        self.shown = Some((u64::MAX, 0));
    }
}

#[derive(Resource)]
pub(crate) struct ResourceOrb {
    image: Handle<Image>,
    shown: Option<(String, u32, u32)>,
}

impl ResourceOrb {
    pub(crate) fn forget(&mut self) {
        self.shown = Some((String::new(), u32::MAX, 0));
    }
}

/// Top-center readiness banner text. Empty during normal `READY` play so the
/// viewport stays unobstructed; surfaces only non-ready or critical states.
pub(crate) fn readiness(game: &Game) -> &'static str {
    if game.fatal {
        return "DISCONNECTED";
    }
    let Some(view) = &game.view else {
        return "CONNECTING";
    };
    if !view.has_control {
        return "OBSERVING";
    }
    if view.hp.is_some_and(|(hp, _)| hp == 0) || view.hud.dead {
        return "FALLEN";
    }
    if game.busy {
        return "";
    }
    if view.can_act {
        ""
    } else {
        "WAITING"
    }
}

/// Software-painted liquid globe with custom fill color tint.
fn orb_pixels(fraction: f64, fill_rgb: [f64; 3]) -> Vec<u8> {
    let fraction = fraction.clamp(0.0, 1.0);
    let mut bytes = Vec::with_capacity(ORB_SIZE * ORB_SIZE * 4);
    for y in 0..ORB_SIZE {
        for x in 0..ORB_SIZE {
            let nx = (x as f64 + 0.5) / ORB_SIZE as f64 * 2.0 - 1.0;
            let ny = (y as f64 + 0.5) / ORB_SIZE as f64 * 2.0 - 1.0;
            let r2 = nx * nx + ny * ny;
            if r2 > 1.0 {
                bytes.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let rim = r2 > 0.87;
            let filled = (y as f64 + 0.5) / ORB_SIZE as f64 >= 1.0 - fraction;
            let shine = (1.0 - ((nx + 0.32).powi(2) + (ny + 0.43).powi(2)) * 7.0).max(0.0);
            let depth = (1.0 - r2).sqrt();
            let rgb = if rim {
                [
                    100.0 + depth * 110.0,
                    73.0 + depth * 82.0,
                    37.0 + depth * 50.0,
                ]
            } else if filled {
                [
                    fill_rgb[0] * (0.30 + depth * 0.70) + shine * 80.0,
                    fill_rgb[1] * (0.30 + depth * 0.70) + shine * 65.0,
                    fill_rgb[2] * (0.30 + depth * 0.70) + shine * 55.0,
                ]
            } else {
                [12.0 + shine * 20.0, 9.0 + shine * 17.0, 11.0 + shine * 18.0]
            };
            bytes.extend(rgb.map(|v| v.min(255.0) as u8));
            bytes.push(255);
        }
    }
    bytes
}

fn health_orb_pixels(health: Option<(u64, u64)>) -> Vec<u8> {
    let fraction = health
        .filter(|(_, max)| *max > 0)
        .map_or(0.0, |(hp, max)| hp.min(max) as f64 / max as f64);
    orb_pixels(fraction, [165.0, 18.0, 26.0])
}

fn resource_orb_pixels(pool: Option<&tor_client_3d_model::ResourcePool>) -> Vec<u8> {
    match pool {
        Some(p) if p.maximum > 0 => {
            let frac = p.balance.min(p.maximum) as f64 / p.maximum as f64;
            orb_pixels(frac, dock::resource_rgb(&p.id))
        }
        _ => orb_pixels(0.0, [32.0, 92.0, 210.0]),
    }
}

fn action_button(action: Action, label: impl Into<String>, touch: bool) -> impl Bundle {
    (
        ControlState::default(),
        action,
        chrome::BlockWorld,
        BackgroundColor(chrome::BUTTON),
        BorderColor::all(chrome::GOLD),
        Node {
            border_radius: BorderRadius::all(Val::Px(3.0)),
            padding: UiRect::axes(
                Val::Px(if touch { 4.0 } else { 8.0 }),
                Val::Px(if touch { 8.0 } else { 4.0 }),
            ),
            min_height: Val::Px(if touch { 36.0 } else { 24.0 }),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        children![(
            Text::new(label),
            chrome::text(
                if matches!(action, Action::Zoom(_) | Action::Press(_)) {
                    12.0
                } else if touch {
                    14.0
                } else {
                    13.0
                },
                chrome::INK
            ),
            TextLayout::justify(Justify::Center),
        )],
    )
}

// Stack each camera pair under its gauge so it takes no hotbar space.
fn spawn_gauge(
    bar: &mut ChildSpawnerCommands,
    image: Handle<Image>,
    field: Field,
    touch: bool,
    controls: &[(Action, &str)],
) {
    let (label, size) = if matches!(field, Field::Health) {
        ("— / —", 14.)
    } else {
        ("—", 13.)
    };
    let diameter = Val::Px(if touch { 82. } else { 76. });
    bar.spawn(Node {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        align_items: AlignItems::Center,
        row_gap: Val::Px(4.0),
        ..default()
    })
    .with_children(|column| {
        column
            .spawn((
                DockOrb,
                ImageNode::new(image),
                Node {
                    width: diameter,
                    height: diameter,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_child((
                field,
                Text::new(label),
                chrome::text(size, Color::WHITE),
                TextLayout::justify(Justify::Center),
            ));
        if touch {
            column
                .spawn(Node {
                    column_gap: Val::Px(4.),
                    ..default()
                })
                .with_children(|row| {
                    for &(action, label) in controls {
                        row.spawn(action_button(action, label, true));
                    }
                });
        }
    });
}

fn system_margins(android: bool) -> (Val, Val) {
    if android {
        (Val::Px(28.0), Val::Px(40.0))
    } else {
        (Val::Px(12.0), Val::Px(8.0))
    }
}

pub(crate) fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    session: Option<Res<crate::session::Session>>,
    touch: Option<Res<TouchControls>>,
    settings: Option<Res<crate::settings::Settings>>,
) {
    let settings = settings
        .map(|settings| settings.clone())
        .unwrap_or_default();
    let (standalone, is_touch) = (session.is_some(), touch.is_some());
    // NativeActivity on Fire OS draws beneath the system bars. Use logical
    // units so changing render scale leaves these margins intact.
    let (top, bottom) = system_margins(cfg!(target_os = "android"));
    let hp_image = images.add(Image::new(
        Extent3d {
            width: ORB_SIZE as u32,
            height: ORB_SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        health_orb_pixels(None),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    ));
    let res_image = images.add(Image::new(
        Extent3d {
            width: ORB_SIZE as u32,
            height: ORB_SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        resource_orb_pixels(None),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    ));
    commands.insert_resource(HealthOrb {
        image: hp_image.clone(),
        shown: None,
    });
    commands.insert_resource(ResourceOrb {
        image: res_image.clone(),
        shown: None,
    });
    commands.init_resource::<Menu>();
    commands.init_resource::<LogFade>();
    commands.init_resource::<dock::DockState>();

    // Top-center banner (hidden during normal READY play) + transient prompt line.
    commands
        .spawn((
            FocusPolicy::Pass,
            Node {
                position_type: PositionType::Absolute,
                top,
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(6.0),
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn((
                StatusFrame::Readiness,
                chrome::BlockWorld,
                ControlState::default(),
                chrome::frame(Node {
                    padding: UiRect::axes(Val::Px(18.0), Val::Px(5.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                }),
            ))
            .with_child((
                Field::Readiness,
                Text::new("CONNECTING"),
                chrome::text(14.0, chrome::INK),
            ));
            root.spawn((
                StatusFrame::Prompt,
                Visibility::Hidden,
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, LOG_BACKDROP)),
                Node {
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    max_width: Val::Percent(44.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                    ..default()
                },
            ))
            .with_child((
                Field::Message,
                Text::new(""),
                chrome::text(14.0, chrome::INK),
                TextLayout::justify(Justify::Center),
            ));
        });

    // Top-left event feed (fades automatically; click to expand into mini scrollable log).
    commands
        .spawn((
            LogFrame,
            ControlState::default(),
            dock::DockButton::ToggleLog,
            Visibility::Hidden,
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, LOG_BACKDROP)),
            Node {
                border_radius: BorderRadius::all(Val::Px(3.0)),
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                top,
                max_width: Val::Percent(32.0),
                max_height: Val::Px(220.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .with_child((Field::Log, Text::new(""), chrome::text(14.0, chrome::INK)));

    // Top-right area / depth header & collapsible goal badge.
    commands
        .spawn((
            StatusFrame::Location,
            Visibility::Hidden,
            FocusPolicy::Pass,
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(14.0),
                top,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: Val::Px(4.0),
                max_width: Val::Percent(28.0),
                ..default()
            },
        ))
        .with_children(|corner| {
            corner
                .spawn((
                    BackgroundColor(Color::srgba(0.02, 0.02, 0.02, 0.65)),
                    BorderColor::all(chrome::GOLD),
                    Node {
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                ))
                .with_child((
                    Field::Location,
                    Text::new(""),
                    chrome::text(14.0, chrome::INK),
                ));
            corner
                .spawn((
                    ControlState::default(),
                    dock::DockButton::ToggleGoal,
                    chrome::BlockWorld,
                    BackgroundColor(Color::srgba(0.03, 0.025, 0.02, 0.72)),
                    BorderColor::all(chrome::GOLD),
                    Node {
                        border_radius: BorderRadius::all(Val::Px(3.0)),
                        padding: UiRect::axes(Val::Px(9.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                ))
                .with_child((
                    Field::Goal,
                    Text::new(""),
                    chrome::text(12.0, chrome::MUTED),
                    TextLayout::justify(Justify::Right),
                ));
        });

    // Bottom-center Diablo II Action Dock (orbs + secondary bars + 1-0 hotbar + RMB + screen icons).
    commands
        .spawn((
            FocusPolicy::Pass,
            GlobalZIndex(1),
            Node {
                position_type: PositionType::Absolute,
                bottom,
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(6.0),
                ..default()
            },
        ))
        .with_children(|root| {
            // Inline popover host (Projectile choice / RMB skill picker).
            root.spawn((
                dock::PopoverContainer,
                NameplateObstacle,
                FocusPolicy::Pass,
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ));
            // Compact Settings / Leave / Screenshot menu above the dock.
            root.spawn((
                MenuList,
                Visibility::Hidden,
                chrome::BlockWorld,
                ControlState::default(),
                chrome::frame(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Stretch,
                    padding: UiRect::all(Val::Px(8.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    row_gap: Val::Px(4.0),
                    min_width: Val::Px(200.0),
                    ..default()
                }),
            ))
            .with_children(|list| {
                list.spawn(action_button(
                    Action::Screenshot,
                    "Screenshot  [F12]",
                    is_touch,
                ));
                if standalone {
                    list.spawn(action_button(Action::Leave, "Leave  [Esc]", is_touch));
                }
                list.spawn((
                    Text::new("Settings"),
                    chrome::text(13.0, chrome::GOLD),
                    Node {
                        margin: UiRect::top(Val::Px(6.0)),
                        ..default()
                    },
                ));
                for setting in [
                    crate::settings::Setting::Peaceful,
                    crate::settings::Setting::Unseen,
                ] {
                    list.spawn(crate::settings::toggle_button(setting, &settings));
                }
            });
            // Keep persistent shortcuts away from the centered player on short views.
            root.spawn((
                dock::PillsContainer,
                NameplateObstacle,
                FocusPolicy::Pass,
                Node {
                    align_self: AlignSelf::FlexStart,
                    margin: UiRect::left(Val::Percent(1.0)),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    max_width: Val::Percent(88.0),
                    ..default()
                },
            ));
            // Keep the gauges at their authored size. Only the center column
            // yields space when the window narrows or display scaling increases.
            root.spawn((
                NameplateObstacle,
                chrome::BlockWorld,
                ControlState::default(),
                chrome::frame(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    max_width: Val::Percent(98.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    column_gap: Val::Px(10.0),
                    ..default()
                }),
            ))
            .with_children(|bar| {
                spawn_gauge(bar, hp_image, Field::Health, is_touch, &TOUCH_CAMERA[..2]);

                // Center: Secondary resource bars + 1-0 Hotbar + RMB + Screen Icons
                bar.spawn(Node {
                    min_width: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|center| {
                    center.spawn((
                        dock::SecondaryBarsContainer,
                        Node {
                            flex_direction: FlexDirection::Row,
                            width: Val::Percent(100.0),
                            column_gap: Val::Px(6.0),
                            ..default()
                        },
                    ));
                    center.spawn((
                        dock::HotbarContainer,
                        Node {
                            align_self: AlignSelf::Stretch,
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(4.0),
                            row_gap: Val::Px(4.0),
                            ..default()
                        },
                    ));
                    center
                        .spawn(Node {
                            align_self: AlignSelf::Stretch,
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            justify_content: JustifyContent::Center,
                            column_gap: Val::Px(4.0),
                            row_gap: Val::Px(4.0),
                            ..default()
                        })
                        .with_children(|icons| {
                            for (action, label) in DOCK_SCREENS {
                                icons.spawn(action_button(action, label, is_touch));
                            }
                        });
                });

                spawn_gauge(
                    bar,
                    res_image,
                    Field::Resource,
                    is_touch,
                    &TOUCH_CAMERA[2..],
                );
            });
        });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update(
    game: Res<Game>,
    dock: Option<Res<dock::DockState>>,
    mut fields: Query<(&Field, &mut Text)>,
    mut hp_orb: ResMut<HealthOrb>,
    mut res_orb: ResMut<ResourceOrb>,
    mut images: ResMut<Assets<Image>>,
    mut frames: Query<(&StatusFrame, &mut Visibility)>,
) {
    let dock_changed = dock.as_ref().is_some_and(|d| d.is_changed());
    if !game.is_changed() && !dock_changed {
        return;
    }
    let hp = game.view.as_ref().and_then(|v| v.hp);
    if hp_orb.shown != hp {
        if let Some(mut image) = images.get_mut(&hp_orb.image) {
            image.data = Some(health_orb_pixels(hp));
        }
        hp_orb.shown = hp;
    }
    let primary_res = game.view.as_ref().and_then(dock::primary_resource);
    let res_key = primary_res.map(|p| (p.id.clone(), p.balance, p.maximum));
    if res_orb.shown != res_key {
        if let Some(mut image) = images.get_mut(&res_orb.image) {
            image.data = Some(resource_orb_pixels(primary_res));
        }
        res_orb.shown = res_key;
    }

    let readiness_text = readiness(&game);
    let loc_text = location_label(&game);
    let message = prompt(&game);
    for (frame, mut visibility) in &mut frames {
        let empty = match frame {
            StatusFrame::Readiness => readiness_text.is_empty(),
            StatusFrame::Location => loc_text.is_empty(),
            StatusFrame::Prompt => message.is_empty(),
        };
        visibility.set_if_neq(if empty {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }

    let log_expanded = dock.as_ref().is_some_and(|d| d.log_expanded);
    let goal_collapsed = dock.as_ref().is_some_and(|d| d.goal_collapsed);
    let log_count = if log_expanded { 14 } else { 4 };

    for (field, mut text) in &mut fields {
        let value = match field {
            Field::Readiness => readiness_text.to_owned(),
            Field::Health => hp.map_or_else(|| "— / —".into(), |(hp, max)| format!("{hp} / {max}")),
            Field::Resource => primary_res.map_or_else(
                || "—".into(),
                |p| {
                    format!(
                        "{}\n{}/{}",
                        short_pool_name(&p.id, &p.name),
                        p.balance,
                        p.maximum
                    )
                },
            ),
            Field::Location => loc_text.clone(),
            Field::Goal => {
                let goal = game
                    .view
                    .as_ref()
                    .and_then(|v| v.hud.goal.as_deref())
                    .unwrap_or("");
                if goal.is_empty() {
                    String::new()
                } else if goal_collapsed {
                    "Goal ▾".into()
                } else {
                    goal.to_owned()
                }
            }
            Field::Message => message.clone(),
            Field::Log => game
                .log
                .iter()
                .rev()
                .take(log_count)
                .rev()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n"),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

fn short_pool_name<'a>(id: &str, name: &'a str) -> &'a str {
    match id {
        "mana" => "Mana",
        "focus" => "Focus",
        "stamina" => "Stm",
        _ => name,
    }
}

fn location_label(game: &Game) -> String {
    let Some(view) = &game.view else {
        return String::new();
    };
    let mut parts = Vec::new();
    if let Some(level) = &view.hud.level_name {
        parts.push(level.as_str());
    }
    if let Some(place) = &view.hud.place_name {
        if parts.last().copied() != Some(place.as_str()) {
            parts.push(place.as_str());
        }
    }
    parts.join(" · ")
}

/// Transient status text and pending resume/cancel hints.
fn prompt(game: &Game) -> String {
    let mut parts = Vec::new();
    if !game.status.is_empty() {
        parts.push(game.status.clone());
    }
    if let Some(view) = &game.view {
        if view.can_resume {
            parts.push("F8: resume".into());
        }
        if view.can_cancel {
            parts.push("F9: cancel".into());
        }
    }
    parts.join("   |   ")
}

/// Shows the latest messages when they arrive, then fades them out (unless
/// expanded by clicking the log frame).
pub(crate) fn fade_log(
    time: Res<Time>,
    game: Res<Game>,
    dock: Option<Res<dock::DockState>>,
    mut fade: ResMut<LogFade>,
    mut frames: Query<(&mut Visibility, &mut BackgroundColor), With<LogFrame>>,
    mut lines: Query<(&Field, &mut TextColor)>,
) {
    let now = time.elapsed_secs();
    if fade.seen != game.log_received {
        fade.seen = game.log_received;
        fade.since = now;
    }
    let expanded = dock.as_ref().is_some_and(|d| d.log_expanded);
    let alpha = if game.log.is_empty() {
        0.0
    } else if expanded {
        1.0
    } else {
        ((LOG_HOLD + LOG_FADE - (now - fade.since)) / LOG_FADE).clamp(0.0, 1.0)
    };
    for (mut visibility, mut backdrop) in &mut frames {
        visibility.set_if_neq(if alpha > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let shade = Color::srgba(0.0, 0.0, 0.0, LOG_BACKDROP * alpha);
        if backdrop.0 != shade {
            backdrop.0 = shade;
        }
    }
    for (field, mut color) in &mut lines {
        if matches!(field, Field::Log) {
            let ink = chrome::INK.with_alpha(alpha);
            if color.0 != ink {
                color.0 = ink;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn buttons(
    net: Res<Net>,
    mut game: ResMut<Game>,
    mut panel: ResMut<interact::Panel>,
    mut menu: ResMut<Menu>,
    mut buttons: Query<(&ControlState, &Action, &mut BackgroundColor), Changed<ControlState>>,
    mut lists: Query<&mut Visibility, With<MenuList>>,
    mut touch: Option<ResMut<TouchControls>>,
    mut rig: Option<ResMut<crate::CameraRig>>,
    mut session: Option<ResMut<crate::session::Session>>,
) {
    for (interaction, action, mut color) in &mut buttons {
        color.0 = if *interaction == ControlState::Idle {
            chrome::BUTTON
        } else {
            chrome::HOT
        };
        if *interaction != ControlState::Pressed {
            continue;
        }
        match action {
            Action::Menu => menu.open = !menu.open,
            Action::Wait | Action::Press(_) | Action::Zoom(_) => {}
            _ => menu.open = false,
        }
        match action {
            Action::Menu => {}
            Action::Screenshot => crate::playtest_capture::request(&net, &mut game),
            Action::Inventory => {
                if let Some(open) = game.screen.clone() {
                    screen::toggle(&net, &mut game, open);
                }
                panel.toggle_page(crate::equipment::Page::Inventory);
            }
            Action::Character => {
                panel.open = false;
                screen::toggle(&net, &mut game, screen::Screen::Advancement);
            }
            Action::Map => {
                panel.open = false;
                screen::toggle(&net, &mut game, screen::Screen::Places { renaming: None });
            }
            Action::Journal => {
                panel.open = false;
                screen::toggle(&net, &mut game, screen::Screen::History);
            }
            Action::Charts => {
                panel.open = false;
                screen::toggle(&net, &mut game, screen::Screen::Charts);
            }
            Action::Wait
                if !panel.open
                    && game.screen.is_none()
                    && !game.busy
                    && !game.fatal
                    && game
                        .view
                        .as_ref()
                        .is_some_and(|v| v.has_control && v.can_act) =>
            {
                game.send(&net, Cmd::Wait);
            }
            Action::Wait => {}
            Action::Leave => {
                if let Some(session) = session.as_mut() {
                    session.ask_to_leave();
                }
            }
            Action::Press(code) => {
                if let Some(touch) = touch.as_mut() {
                    touch.pending.push(*code);
                }
            }
            Action::Zoom(step) => {
                if let Some(rig) = rig.as_mut() {
                    rig.distance = (rig.distance + step).clamp(4.0, 32.0);
                }
            }
        }
    }
    for mut visibility in &mut lists {
        visibility.set_if_neq(if menu.open {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log_app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Game>()
            .init_resource::<Time>()
            .add_systems(Startup, setup)
            .add_systems(Update, (update, fade_log).chain());
        app.update();
        let root = app
            .world_mut()
            .query_filtered::<Entity, With<LogFrame>>()
            .single(app.world())
            .unwrap();
        (app, root)
    }

    fn receive(app: &mut App, line: &str) {
        let mut game = app.world_mut().resource_mut::<Game>();
        game.log.push_back(line.into());
        game.log_received += 1;
    }

    fn wait(app: &mut App, seconds: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(seconds));
        app.update();
    }

    #[test]
    fn readiness_hides_during_normal_ready_play_and_surfaces_non_ready_states() {
        let mut game = Game::default();
        assert_eq!(readiness(&game), "CONNECTING");
        let mut view = crate::test_support::view(1);
        view.has_control = false;
        game.view = Some(view.clone());
        assert_eq!(readiness(&game), "OBSERVING");
        view.has_control = true;
        view.can_act = true;
        view.hp = Some((12, 12));
        game.view = Some(view.clone());
        assert_eq!(readiness(&game), "");
        view.can_act = false;
        game.view = Some(view.clone());
        assert_eq!(readiness(&game), "WAITING");
        view.hp = Some((0, 12));
        game.view = Some(view);
        assert_eq!(readiness(&game), "FALLEN");
        game.fatal = true;
        assert_eq!(readiness(&game), "DISCONNECTED");
    }

    #[test]
    fn log_fades_out_when_collapsed_and_stays_visible_when_expanded() {
        let (mut app, root) = log_app();
        receive(&mut app, "You enter the crypt.");
        wait(&mut app, 0.1);
        assert_eq!(
            *app.world().get::<Visibility>(root).unwrap(),
            Visibility::Inherited
        );
        wait(&mut app, LOG_HOLD + LOG_FADE + 0.2);
        assert_eq!(
            *app.world().get::<Visibility>(root).unwrap(),
            Visibility::Hidden
        );
        app.world_mut()
            .resource_mut::<dock::DockState>()
            .log_expanded = true;
        wait(&mut app, 0.1);
        assert_eq!(
            *app.world().get::<Visibility>(root).unwrap(),
            Visibility::Inherited
        );
    }

    #[test]
    fn status_frames_follow_their_own_content() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Game>()
            .add_systems(Startup, setup)
            .add_systems(Update, update);
        for status in ["", "Moving", ""] {
            app.world_mut().resource_mut::<Game>().status = status.into();
            app.update();
            let mut protected = app.world_mut().query_filtered::<Entity, (
                With<NameplateObstacle>,
                Or<(With<StatusFrame>, With<LogFrame>)>,
            )>();
            assert_eq!(protected.iter(app.world()).count(), 4);
            let mut frames = app.world_mut().query::<(&StatusFrame, &Visibility)>();
            assert_eq!(frames.iter(app.world()).count(), 3);
            for (frame, visibility) in frames.iter(app.world()) {
                let visible = match frame {
                    StatusFrame::Readiness => true,
                    StatusFrame::Location => false,
                    StatusFrame::Prompt => !status.is_empty(),
                };
                assert_eq!(*visibility != Visibility::Hidden, visible);
            }
        }
    }

    #[test]
    fn action_dock_constrains_its_center_between_the_orbs() {
        assert_eq!(system_margins(true), (Val::Px(28.0), Val::Px(40.0)));
        for touch in [false, true] {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>()
                .add_systems(Startup, setup);
            if touch {
                app.init_resource::<TouchControls>();
            }
            app.update();
            let world = app.world_mut();
            let (row, parent) = world
                .query_filtered::<(&Node, &ChildOf), With<dock::HotbarContainer>>()
                .single(world)
                .unwrap();
            let center = parent.parent();
            let bar = world.get::<ChildOf>(center).unwrap().parent();
            let frame = world.get::<Node>(bar).unwrap();
            assert!(matches!(frame.max_width, Val::Percent(width) if width <= 100.0));
            assert_eq!(world.get::<Node>(center).unwrap().min_width, Val::Px(0.0));
            assert_eq!(row.align_self, AlignSelf::Stretch);
            assert_eq!(row.flex_wrap, FlexWrap::NoWrap);
            let pills = world
                .query_filtered::<&Node, With<dock::PillsContainer>>()
                .single(world)
                .unwrap();
            assert_eq!(pills.align_self, AlignSelf::FlexStart);
        }
    }

    #[test]
    fn hud_updates_both_health_and_resource_orbs_without_status_dump() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Game>()
            .add_systems(Startup, setup)
            .add_systems(Update, update);
        app.update();
        let mut view = crate::test_support::view(1);
        view.has_control = true;
        view.can_act = true;
        view.hp = Some((8, 12));
        view.hud.level_name = Some("Depth 2".into());
        view.hud.resources = vec![tor_client_3d_model::ResourcePool {
            id: "mana".into(),
            name: "Mana".into(),
            balance: 7,
            maximum: 10,
            reserved: 0,
        }];
        app.world_mut().resource_mut::<Game>().view = Some(view);
        app.update();
        let mut saw_hp = false;
        let mut saw_res = false;
        let mut saw_loc = false;
        let mut q = app.world_mut().query::<(&Field, &Text)>();
        for (field, text) in q.iter(app.world()) {
            match field {
                Field::Health => {
                    assert_eq!(text.0, "8 / 12");
                    saw_hp = true;
                }
                Field::Resource => {
                    assert!(text.0.contains("7/10"));
                    saw_res = true;
                }
                Field::Location => {
                    assert_eq!(text.0, "Depth 2");
                    saw_loc = true;
                }
                _ => {}
            }
        }
        assert!(saw_hp && saw_res && saw_loc);
    }
}
