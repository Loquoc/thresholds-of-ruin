//! Diablo II-inspired bottom action dock: universal 1-0 MMO hotbar, Right-Click
//! active skill slot, slim secondary resource bars, active status & contextual
//! 1-tap pills, inline projectile disambiguation popover, and client-sequenced
//! swap / auto-ranged fire state.
use crate::chrome::ControlState;
use crate::{chrome, interact, net::Cmd, screen, Game, Net};
use bevy::prelude::*;
use tor_client_3d_model::{
    Hotbar, HotbarEntry, PendingSwap, ProjectileMemory, ResolvedSlot, SwapStep, View, HOTBAR_SLOTS,
};
use tor_client_common::items::ItemOperation;
use tor_protocol::{AbilityTargetKind, Direction, DoorTarget, HoldTarget, ItemTarget};

/// Pending silent ranged fire (triggered by auto-LMB with an equipped launcher or RMB).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingAutoFire {
    pub ability_id: String,
    pub target_cell: Option<[i32; 3]>,
}

/// Session-local UI state for the bottom dock, hotbar, sticky ammo, quiver,
/// secondary weapon, and swaps.
#[derive(Resource, Default)]
pub(crate) struct DockState {
    pub hotbar: Hotbar,
    pub memory: ProjectileMemory,
    pub quiver: Option<ItemTarget>,
    pub secondary_weapon: Option<ItemTarget>,
    pub pending_swap: Option<PendingSwap>,
    pub pending_auto_fire: Option<PendingAutoFire>,
    pub active_projectile_ability: Option<String>,
    pub log_expanded: bool,
    pub goal_collapsed: bool,
    pub rmb_picker_open: bool,
    pub dirty: bool,
    built_for: Option<u64>,
    built_projectile: Option<crate::net::ProjectilePrompt>,
    built_aiming: bool,
    built_loot_latched: bool,
    /// What each part of the dock shows. A turn seldom changes any of it, and
    /// a rebuilt button has no size to press until the next layout.
    built: Sections,
}

#[derive(Default)]
struct Sections {
    bars: Option<Vec<Bar>>,
    tiles: Option<(Vec<Tile>, u32)>,
    pills: Option<Vec<Pill>>,
    popover: Option<Popover>,
}

#[derive(Clone, Debug, PartialEq)]
struct Bar {
    id: String,
    name: String,
    balance: u32,
    reserved: u32,
    maximum: u32,
}

#[derive(Clone, Debug, PartialEq)]
struct Tile {
    label: String,
    quantity: Option<u64>,
    dimmed: bool,
    highlighted: bool,
    icon: Option<(tor_protocol::ItemClass, tor_client_3d_model::ItemModel)>,
}

/// One button above the dock, or a plain note when it does nothing.
#[derive(Clone, Debug, PartialEq)]
struct Pill {
    action: Option<DockButton>,
    label: String,
    color: Color,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Popover {
    title: Option<String>,
    rows: Vec<Pill>,
    /// Buttons in a row beneath the list.
    navigation: Vec<Pill>,
    min_width: f32,
    title_size: f32,
}

impl DockState {
    pub(crate) fn reset(&mut self) {
        self.hotbar.reset();
        self.memory.reset();
        self.quiver = None;
        self.secondary_weapon = None;
        self.pending_swap = None;
        self.pending_auto_fire = None;
        self.active_projectile_ability = None;
        self.log_expanded = false;
        self.goal_collapsed = false;
        self.rmb_picker_open = false;
        self.dirty = true;
        self.built_for = None;
        self.built = Sections::default();
    }

    pub(crate) fn start_swap(
        &mut self,
        net: &Net,
        game: &mut Game,
        unequip: ItemTarget,
        equip: ItemTarget,
    ) {
        let Some(view) = &game.view else { return };
        let (pending, cmd) = PendingSwap::start(view, game.view_serial, unequip, equip);
        self.pending_swap = Some(pending);
        game.send(net, cmd);
    }
}

#[derive(Component)]
pub(crate) struct HotbarContainer;

#[derive(Component)]
pub(crate) struct SecondaryBarsContainer;

#[derive(Component)]
pub(crate) struct PillsContainer;

#[derive(Component)]
pub(crate) struct PopoverContainer;

#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) enum DockButton {
    HotbarSlot(usize),
    RmbSlot,
    PickRmb(Option<HotbarEntry>),
    ProjectilePick(usize),
    ProjectileNext,
    ProjectilePrev,
    ProjectileCancel,
    CancelAim,
    TakeControl,
    EscapeHold(HoldTarget),
    ContextTake(ItemTarget),
    ContextDoor(DoorTarget, bool),
    ContextStairs(Direction),
    ToggleLog,
    ToggleGoal,
    ToggleLootLabels,
    ToggleAutomap,
}

/// Primary non-HP resource pool for the Right Orb: Mana > Focus > Stamina > first
/// among pools with `maximum > 0` (so unused 0/0 pools never render an empty orb).
pub(crate) fn primary_resource(view: &View) -> Option<&tor_client_3d_model::ResourcePool> {
    let pools = &view.hud.resources;
    pools
        .iter()
        .find(|p| p.id == "mana" && p.maximum > 0)
        .or_else(|| pools.iter().find(|p| p.id == "focus" && p.maximum > 0))
        .or_else(|| pools.iter().find(|p| p.id == "stamina" && p.maximum > 0))
        .or_else(|| pools.iter().find(|p| p.maximum > 0))
}

/// Color tint for a resource pool orb or bar.
pub(crate) fn resource_rgb(id: &str) -> [f64; 3] {
    match id {
        "mana" => [32.0, 92.0, 210.0],
        "focus" => [138.0, 68.0, 205.0],
        "stamina" => [56.0, 165.0, 92.0],
        _ => [65.0, 145.0, 175.0],
    }
}

/// On a `HotbarEntry` (ability or carried item).
pub(crate) fn activate_entry(
    entry: &HotbarEntry,
    target_cell: Option<[i32; 3]>,
    target_actor: Option<tor_protocol::ActorTarget>,
    net: &Net,
    game: &mut Game,
    panel: &mut interact::Panel,
    dock: &mut DockState,
) {
    let Some(view) = game.view.clone() else {
        return;
    };
    if !game.accepts_action() {
        return;
    }
    match entry {
        HotbarEntry::Ability(id) => {
            let Some(ability) = view.abilities.iter().find(|a| a.id == *id) else {
                game.status = format!("{id} is not currently available.");
                return;
            };
            let own = view.actors.iter().find(|a| a.is_self).map(|a| a.id);
            match (ability.target, own) {
                (AbilityTargetKind::DirectionalProjectile, _) => {
                    dock.active_projectile_ability = Some(ability.id.clone());
                    dock.pending_auto_fire = Some(PendingAutoFire {
                        ability_id: ability.id.clone(),
                        target_cell,
                    });
                    panel.open = false;
                    game.send(
                        net,
                        Cmd::Projectile(tor_client_3d_model::ProjectileStep::Start(
                            ability.id.clone(),
                        )),
                    );
                }
                (AbilityTargetKind::SelfOnly, Some(own)) => {
                    game.send(
                        net,
                        Cmd::Ability(
                            ability.id.clone(),
                            tor_client_3d_model::AbilityTarget::Actor(own),
                        ),
                    );
                }
                (AbilityTargetKind::DirectionalRay, _) if target_cell.is_some() => {
                    game.send(
                        net,
                        Cmd::Ability(
                            ability.id.clone(),
                            tor_client_3d_model::AbilityTarget::Cell(target_cell.unwrap()),
                        ),
                    );
                }
                (AbilityTargetKind::SelfStep | AbilityTargetKind::DirectionalRay, _) => {
                    game.aiming = Some(crate::Aim::Ability {
                        id: ability.id.clone(),
                        target: ability.target,
                    });
                    game.status = format!(
                        "Aim {} — click target or press direction. Esc cancels.",
                        ability.label
                    );
                    panel.open = false;
                    dock.dirty = true;
                }
                (_, _) => {
                    if let Some(actor) = target_actor {
                        game.send(
                            net,
                            Cmd::Ability(
                                ability.id.clone(),
                                tor_client_3d_model::AbilityTarget::Actor(actor),
                            ),
                        );
                    } else {
                        game.aiming = Some(crate::Aim::Ability {
                            id: ability.id.clone(),
                            target: ability.target,
                        });
                        game.status = format!("Click a target for {}. Esc cancels.", ability.label);
                        panel.open = false;
                        dock.dirty = true;
                    }
                }
            }
        }
        HotbarEntry::Item(id) => {
            let Some(item) = view.inventory.iter().find(|item| item.id == *id) else {
                game.status = "You have none of that item left.".into();
                return;
            };
            if item.drinkable {
                game.send(net, Cmd::Use(item.id, ItemOperation::Drink));
            } else if item.edible {
                game.send(net, Cmd::Use(item.id, ItemOperation::Eat));
            } else if item.readable {
                game.send(net, Cmd::Use(item.id, ItemOperation::Read));
            } else if let Some(light) = &item.portable_light {
                if light.ignitable {
                    game.send(net, Cmd::Use(item.id, ItemOperation::Ignite));
                } else if light.extinguishable {
                    game.send(net, Cmd::Use(item.id, ItemOperation::Extinguish));
                }
            } else if let Some(act) = item.device {
                match act {
                    tor_protocol::DeviceActivation::SelfTarget => {
                        game.send(net, Cmd::Use(item.id, ItemOperation::Zap));
                    }
                    tor_protocol::DeviceActivation::Direction
                    | tor_protocol::DeviceActivation::DirectionOrSelf => {
                        if let Some(cell) = target_cell {
                            game.send(net, Cmd::ZapCell(item.id, cell));
                        } else {
                            game.aiming = Some(crate::Aim::Device(item.id));
                            game.status = format!(
                                "Aim {} — click target or press direction. Esc cancels.",
                                item.name
                            );
                            panel.open = false;
                            dock.dirty = true;
                        }
                    }
                }
            } else if item.equipped.is_some() {
                game.send(net, Cmd::Use(item.id, ItemOperation::Unequip));
            } else if item.can_equip {
                game.send(net, Cmd::Use(item.id, ItemOperation::Equip));
            }
        }
    }
}

/// Start an auto-ranged shot using the currently equipped launcher at `target_cell`.
pub(crate) fn start_auto_ranged_fire(
    ability_id: String,
    launcher: ItemTarget,
    target_cell: [i32; 3],
    net: &Net,
    game: &mut Game,
    panel: &mut interact::Panel,
    dock: &mut DockState,
) {
    dock.memory.remember_source(&ability_id, launcher);
    dock.active_projectile_ability = Some(ability_id.clone());
    dock.pending_auto_fire = Some(PendingAutoFire {
        ability_id: ability_id.clone(),
        target_cell: Some(target_cell),
    });
    panel.open = false;
    game.send(
        net,
        Cmd::Projectile(tor_client_3d_model::ProjectileStep::Start(ability_id)),
    );
}

/// Reconcile hotbar auto-seeding, poll client-sequenced equipment swaps, and
/// auto-advance silent projectile selection when unambiguous or remembered.
pub(crate) fn reconcile(net: Res<Net>, mut game: ResMut<Game>, mut dock: ResMut<DockState>) {
    if let Some(view) = &game.view {
        // Only a new disclosure or a local edit can change the bindings.
        if dock.dirty || dock.built_for != Some(game.view_serial) {
            dock.hotbar.reconcile(view);
        }

        // Poll client-sequenced equipment swap (Unequip -> Equip).
        if let Some(pending) = &dock.pending_swap {
            match pending.poll(view, game.view_serial) {
                SwapStep::Waiting => {}
                SwapStep::Send(cmd) => {
                    dock.pending_swap = None;
                    game.send(&net, cmd);
                }
                SwapStep::Abort(reason) => {
                    dock.pending_swap = None;
                    game.status = reason.into();
                }
            }
        }
    }

    // Auto-advance projectile prompts when sticky memory or a sole choice matches.
    if game.busy || game.fatal || game.queued.is_some() {
        return;
    }
    let Some(prompt) = &game.projectile else {
        if dock.pending_auto_fire.is_some() {
            dock.pending_auto_fire = None;
        }
        return;
    };
    let Some(ability_id) = dock.active_projectile_ability.clone() else {
        return;
    };
    if prompt.aiming {
        if let Some(pending) = dock.pending_auto_fire.take() {
            if let Some(cell) = pending.target_cell {
                game.aiming = None;
                game.send(
                    &net,
                    Cmd::Projectile(tor_client_3d_model::ProjectileStep::FireCell(cell)),
                );
            }
        }
        return;
    }
    if !prompt.choosing || prompt.items.is_empty() {
        return;
    }
    let loadout = dock.memory.get(&ability_id);
    let preferred = if prompt.choosing_ammo {
        dock.quiver.or(loadout.ammo)
    } else {
        loadout.source
    };
    let auto_index = preferred
        .and_then(|wanted| prompt.items.iter().position(|id| *id == wanted))
        .or_else(|| (prompt.items.len() == 1 && !prompt.next && !prompt.previous).then_some(0));
    if let Some(index) = auto_index {
        let chosen_item = prompt.items[index];
        if prompt.choosing_ammo {
            dock.memory.remember_ammo(&ability_id, chosen_item);
        } else {
            dock.memory.remember_source(&ability_id, chosen_item);
        }
        game.send(
            &net,
            Cmd::Projectile(tor_client_3d_model::ProjectileStep::Choose(index)),
        );
    }
}

/// Rebuild dynamic dock children (hotbar slots, secondary resource bars,
/// contextual/status pills, and inline popovers) whenever state changes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    mut commands: Commands,
    game: Res<Game>,
    mut dock: ResMut<DockState>,
    loot_labels: Option<Res<crate::loot_labels::LootLabels>>,
    touch: Option<Res<crate::hud::TouchControls>>,
    hotbar_q: Query<Entity, With<HotbarContainer>>,
    bars_q: Query<Entity, With<SecondaryBarsContainer>>,
    pills_q: Query<Entity, With<PillsContainer>>,
    popover_q: Query<Entity, With<PopoverContainer>>,
) {
    let aiming = game.aiming.is_some();
    let loot_latched = loot_labels.as_deref().is_some_and(|l| l.is_latched());
    let changed = dock.dirty
        || dock.built_for != Some(game.view_serial)
        || dock.built_projectile != game.projectile
        || dock.built_aiming != aiming
        || dock.built_loot_latched != loot_latched;
    if !changed {
        return;
    }
    dock.dirty = false;
    dock.built_for = Some(game.view_serial);
    dock.built_projectile.clone_from(&game.projectile);
    dock.built_aiming = aiming;
    dock.built_loot_latched = loot_latched;
    let is_touch = touch.is_some();
    let slot_px: f32 = if is_touch { 52.0 } else { 44.0 };
    let view = game.view.as_ref();

    // 1. Secondary resource bars (anything beyond the Right Orb's primary pool).
    if let Ok(container) = bars_q.single() {
        let bars = bars(view);
        if dock.built.bars.as_ref() != Some(&bars) {
            commands.entity(container).despawn_related::<Children>();
            commands.entity(container).with_children(|row| {
                for bar in &bars {
                    spawn_bar(row, bar);
                }
            });
            dock.built.bars = Some(bars);
        }
    }

    // 2. Universal 1-0 Hotbar + RMB Active Slot, one tile at a time.
    if let Ok(container) = hotbar_q.single() {
        let tiles = tiles(view, &dock.hotbar);
        let built = Some((tiles, slot_px.to_bits()));
        if dock.built.tiles != built {
            dock.built.tiles = built;
            let Some((tiles, _)) = &dock.built.tiles else {
                unreachable!("the tiles were just stored")
            };
            commands.entity(container).despawn_related::<Children>();
            commands.entity(container).with_children(|row| {
                for (index, tile) in tiles.iter().enumerate() {
                    let (action, key) = if index < HOTBAR_SLOTS {
                        (DockButton::HotbarSlot(index), Hotbar::key_label(index))
                    } else {
                        // Divider + RMB / Active Skill slot.
                        row.spawn((
                            Node {
                                width: Val::Px(2.0),
                                height: Val::Px(slot_px - 6.0),
                                margin: UiRect::horizontal(Val::Px(3.0)),
                                ..default()
                            },
                            BackgroundColor(chrome::GOLD),
                        ));
                        (DockButton::RmbSlot, if is_touch { "ACT" } else { "RMB" })
                    };
                    spawn_hotbar_tile(
                        row,
                        action,
                        key,
                        &tile.label,
                        tile.quantity,
                        tile.dimmed,
                        tile.highlighted,
                        tile.icon,
                        slot_px,
                    );
                }
            });
        }
    }

    // 3. Status & Contextual 1-tap pills above the dock.
    if let Ok(container) = pills_q.single() {
        let pills = pills(view, aiming, loot_latched, is_touch);
        if dock.built.pills.as_ref() != Some(&pills) {
            commands.entity(container).despawn_related::<Children>();
            commands.entity(container).with_children(|row| {
                for pill in &pills {
                    pill.spawn(row);
                }
            });
            dock.built.pills = Some(pills);
        }
    }

    // 4. Inline popovers (Projectile chooser or RMB skill picker).
    if let Ok(container) = popover_q.single() {
        let popover = popover(&game, dock.rmb_picker_open);
        if dock.built.popover.as_ref() != Some(&popover) {
            commands.entity(container).despawn_related::<Children>();
            if let Some(title) = &popover.title {
                commands.entity(container).with_children(|pop| {
                    spawn_popover(pop, title, &popover);
                });
            }
            dock.built.popover = Some(popover);
        }
    }
}

fn bars(view: Option<&View>) -> Vec<Bar> {
    let Some(view) = view else {
        return Vec::new();
    };
    let primary = primary_resource(view).map(|pool| pool.id.as_str());
    view.hud
        .resources
        .iter()
        .filter(|pool| pool.maximum > 0 && Some(pool.id.as_str()) != primary)
        .map(|pool| Bar {
            id: pool.id.clone(),
            name: pool.name.clone(),
            balance: pool.balance,
            reserved: pool.reserved,
            maximum: pool.maximum,
        })
        .collect()
}

fn spawn_bar(row: &mut ChildSpawnerCommands, pool: &Bar) {
    let [r, g, b] = resource_rgb(&pool.id);
    let max = pool.maximum.max(1) as f32;
    let fill_pct = (pool.balance as f32 / max * 100.0).clamp(0.0, 100.0);
    let res_pct = (pool.reserved as f32 / max * 100.0).clamp(0.0, 100.0 - fill_pct);
    row.spawn((
        Node {
            flex_grow: 1.0,
            height: Val::Px(14.0),
            border: UiRect::all(Val::Px(1.0)),
            overflow: Overflow::clip(),
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.05, 0.04, 0.04, 0.92)),
        BorderColor::all(chrome::GOLD),
    ))
    .with_children(|bar| {
        bar.spawn((
            Node {
                width: Val::Percent(fill_pct),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(Color::srgb(
                (r / 255.0) as f32,
                (g / 255.0) as f32,
                (b / 255.0) as f32,
            )),
        ));
        if res_pct > 0.0 {
            bar.spawn((
                Node {
                    width: Val::Percent(res_pct),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.65, 0.45, 0.15, 0.55)),
            ));
        }
        let label = if pool.reserved > 0 {
            format!(
                "{} {}/{} [-{}]",
                pool.name, pool.balance, pool.maximum, pool.reserved
            )
        } else {
            format!("{} {}/{}", pool.name, pool.balance, pool.maximum)
        };
        bar.spawn((
            Text::new(label),
            chrome::text(11.0, Color::WHITE),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(6.0),
                ..default()
            },
        ));
    });
}

/// The ten hotbar slots, then the active skill.
fn tiles(view: Option<&View>, hotbar: &Hotbar) -> Vec<Tile> {
    let tile = |entry: Option<&HotbarEntry>, highlighted| {
        let (label, quantity, dimmed, icon) = resolve_slot_visual(view, hotbar, entry);
        Tile {
            label,
            quantity,
            dimmed,
            highlighted,
            icon,
        }
    };
    (0..HOTBAR_SLOTS)
        .map(|index| {
            let entry = hotbar.slots[index].as_ref();
            tile(entry, entry.is_some() && hotbar.rmb.as_ref() == entry)
        })
        .chain(std::iter::once_with(|| tile(hotbar.rmb.as_ref(), true)))
        .collect()
}

impl Pill {
    fn button(action: DockButton, label: impl Into<String>, color: Color) -> Self {
        Self {
            action: Some(action),
            label: label.into(),
            color,
        }
    }
    fn note(label: impl Into<String>, color: Color) -> Self {
        Self {
            action: None,
            label: label.into(),
            color,
        }
    }
    fn spawn(&self, parent: &mut ChildSpawnerCommands) {
        match &self.action {
            Some(action) => spawn_pill(parent, action.clone(), &self.label, self.color),
            None => spawn_static_pill(parent, &self.label, self.color),
        }
    }
}

fn pills(view: Option<&View>, aiming: bool, loot_latched: bool, is_touch: bool) -> Vec<Pill> {
    let mut row = Vec::new();
    if aiming {
        row.push(Pill::button(
            DockButton::CancelAim,
            "Cancel Aim [Esc]",
            Color::srgb(0.45, 0.14, 0.14),
        ));
    }
    let Some(view) = view else {
        return row;
    };
    if !view.has_control {
        row.push(Pill::button(
            DockButton::TakeControl,
            "Take Control [F6]",
            chrome::HOT,
        ));
    }
    if let Some(warning) = view.hud.hunger_warning {
        row.push(Pill::note(warning.label(), Color::srgb(0.52, 0.22, 0.10)));
    }
    for hold in &view.holds {
        row.push(Pill::button(
            DockButton::EscapeHold(hold.target),
            format!("Escape: {}", hold.label),
            Color::srgb(0.55, 0.16, 0.16),
        ));
    }
    if let Some(seq) = &view.hud.sequence {
        row.push(Pill::note(seq.as_str(), chrome::BUTTON));
    } else if let Some(atk) = view.hud.attacking {
        row.push(Pill::note(atk, chrome::BUTTON));
    }
    if view.hud.travelling {
        row.push(Pill::note("Travelling", chrome::BUTTON));
    }
    // Contextual 1-tap world affordances (great on tablet & desktop!).
    if view.has_control {
        if let Some(cell) = view.visible.iter().find(|c| c.position == view.feet) {
            if cell.stairs_up {
                row.push(Pill::button(
                    DockButton::ContextStairs(Direction::Up),
                    "Climb Up [<]",
                    chrome::BUTTON,
                ));
            }
            if cell.stairs_down {
                row.push(Pill::button(
                    DockButton::ContextStairs(Direction::Down),
                    "Descend [>]",
                    chrome::BUTTON,
                ));
            }
        }
        if let Some(item) =
            view.items.iter().filter(|i| i.reachable).min_by_key(|i| {
                (i.position.x - view.feet.x).abs() + (i.position.y - view.feet.y).abs()
            })
        {
            row.push(Pill::button(
                DockButton::ContextTake(item.id),
                format!("Take {} [,]", short_name(&item.name, 18)),
                chrome::BUTTON,
            ));
        }
        if let Some(door) = view
            .visible
            .iter()
            .filter_map(|c| c.door.as_ref())
            .find(|d| d.reachable)
        {
            row.push(Pill::button(
                DockButton::ContextDoor(door.id, !door.open),
                if door.open {
                    "Close Door [c]"
                } else {
                    "Open Door [o]"
                },
                chrome::BUTTON,
            ));
        }
    }
    // Always offer a visible Loot Labels toggle pill (plus Shift/Alt hold when off).
    let (label, color) = if loot_latched {
        ("Loot: ON [F4]", chrome::HOT)
    } else {
        ("Loot: OFF [F4]", chrome::BUTTON)
    };
    row.push(Pill::button(DockButton::ToggleLootLabels, label, color));
    if is_touch {
        row.push(Pill::button(
            DockButton::ToggleAutomap,
            "Automap",
            chrome::BUTTON,
        ));
    }
    row
}

fn popover(game: &Game, picking_skill: bool) -> Popover {
    let button = |action, label: &str| Pill::button(action, label, chrome::BUTTON);
    if let Some(prompt) = game.projectile.as_ref().filter(|p| p.choosing) {
        let mut navigation = Vec::new();
        if prompt.previous {
            navigation.push(button(DockButton::ProjectilePrev, "Prev"));
        }
        if prompt.next {
            navigation.push(button(DockButton::ProjectileNext, "Next"));
        }
        navigation.push(button(DockButton::ProjectileCancel, "Cancel"));
        return Popover {
            title: Some(prompt.title.clone()),
            rows: prompt
                .rows
                .iter()
                .enumerate()
                .map(|(index, text)| button(DockButton::ProjectilePick(index), text))
                .collect(),
            navigation,
            min_width: 260.0,
            title_size: 16.0,
        };
    }
    let Some(view) = game.view.as_ref().filter(|_| picking_skill) else {
        return Popover::default();
    };
    let mut rows: Vec<_> = view
        .abilities
        .iter()
        .map(|ability| {
            let entry = HotbarEntry::Ability(ability.id.clone());
            button(DockButton::PickRmb(Some(entry)), &ability.label)
        })
        .collect();
    rows.extend(
        view.inventory
            .iter()
            .filter(|item| item.device.is_some())
            .map(|item| {
                let entry = HotbarEntry::Item(item.id);
                button(DockButton::PickRmb(Some(entry)), &item.name)
            }),
    );
    rows.push(button(DockButton::PickRmb(None), "Clear RMB"));
    Popover {
        title: Some("Assign Right-Click Skill".into()),
        rows,
        navigation: Vec::new(),
        min_width: 220.0,
        title_size: 15.0,
    }
}

fn spawn_popover(pop: &mut ChildSpawnerCommands, title: &str, popover: &Popover) {
    pop.spawn((
        chrome::BlockWorld,
        ControlState::default(),
        chrome::frame(Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(Val::Px(10.0)),
            border: UiRect::all(Val::Px(1.0)),
            row_gap: Val::Px(5.0),
            min_width: Val::Px(popover.min_width),
            ..default()
        }),
    ))
    .with_children(|list| {
        list.spawn((
            Text::new(title),
            chrome::text(popover.title_size, chrome::GOLD),
        ));
        for row in &popover.rows {
            row.spawn(list);
        }
        if !popover.navigation.is_empty() {
            list.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|row| {
                for pill in &popover.navigation {
                    pill.spawn(row);
                }
            });
        }
    });
}

/// Handle clicks on dock hotbar slots, RMB picker, contextual pills, and popovers.
#[allow(clippy::too_many_arguments)]
pub(crate) fn buttons(
    mouse: Res<ButtonInput<MouseButton>>,
    net: Res<Net>,
    mut game: ResMut<Game>,
    mut panel: ResMut<interact::Panel>,
    mut dock: ResMut<DockState>,
    mut minimap: ResMut<crate::minimap::MiniMap>,
    mut loot_labels: ResMut<crate::loot_labels::LootLabels>,
    mut query: Query<(&ControlState, &DockButton, &mut BackgroundColor), Changed<ControlState>>,
) {
    for (interaction, action, mut color) in &mut query {
        if *interaction == ControlState::Hovered {
            color.0 = chrome::HOT;
            // Right-clicking a hotbar slot binds it directly to RMB!
            if mouse.just_pressed(MouseButton::Right) {
                if let DockButton::HotbarSlot(index) = action {
                    let chosen = dock.hotbar.slots[*index].clone();
                    dock.hotbar.bind_rmb(chosen);
                    dock.dirty = true;
                }
            }
            continue;
        }
        if *interaction != ControlState::Pressed {
            continue;
        }
        match action.clone() {
            DockButton::HotbarSlot(index) => {
                if let Some(entry) = dock.hotbar.slots[index].clone() {
                    activate_entry(&entry, None, None, &net, &mut game, &mut panel, &mut dock);
                }
            }
            DockButton::RmbSlot => {
                dock.rmb_picker_open = !dock.rmb_picker_open;
                dock.dirty = true;
            }
            DockButton::PickRmb(entry) => {
                dock.hotbar.bind_rmb(entry);
                dock.rmb_picker_open = false;
                dock.dirty = true;
            }
            DockButton::ProjectilePick(index) => {
                if let (Some(ability), Some(prompt)) = (
                    dock.active_projectile_ability.clone(),
                    game.projectile.as_ref(),
                ) {
                    if let Some(&item) = prompt.items.get(index) {
                        if prompt.choosing_ammo {
                            dock.memory.remember_ammo(&ability, item);
                        } else {
                            dock.memory.remember_source(&ability, item);
                        }
                    }
                }
                game.send(
                    &net,
                    Cmd::Projectile(tor_client_3d_model::ProjectileStep::Choose(index)),
                );
            }
            DockButton::ProjectileNext => {
                game.send(
                    &net,
                    Cmd::Projectile(tor_client_3d_model::ProjectileStep::Next),
                );
            }
            DockButton::ProjectilePrev => {
                game.send(
                    &net,
                    Cmd::Projectile(tor_client_3d_model::ProjectileStep::Previous),
                );
            }
            DockButton::ProjectileCancel | DockButton::CancelAim => {
                game.aiming = None;
                dock.pending_auto_fire = None;
                if game.projectile.is_some() {
                    game.send(
                        &net,
                        Cmd::Projectile(tor_client_3d_model::ProjectileStep::Cancel),
                    );
                } else {
                    game.status = "You stop aiming.".into();
                }
                dock.dirty = true;
            }
            DockButton::TakeControl => {
                game.send(&net, Cmd::Control);
            }
            DockButton::EscapeHold(hold) => {
                game.send(&net, Cmd::Escape(hold));
            }
            DockButton::ContextTake(item) => {
                game.send(&net, Cmd::Take(item));
            }
            DockButton::ContextDoor(door, open) => {
                game.send(&net, Cmd::Door(door, open));
            }
            DockButton::ContextStairs(dir) => {
                game.send_move(&net, Cmd::Move(dir), true);
            }
            DockButton::ToggleLog => {
                dock.log_expanded = !dock.log_expanded;
                dock.dirty = true;
            }
            DockButton::ToggleGoal => {
                dock.goal_collapsed = !dock.goal_collapsed;
                dock.dirty = true;
            }
            DockButton::ToggleLootLabels => {
                loot_labels.toggle_latched();
            }
            DockButton::ToggleAutomap => {
                if game.screen.is_none() {
                    minimap.shown = !minimap.shown;
                } else if let Some(open) = game.screen.clone() {
                    screen::toggle(&net, &mut game, open);
                    minimap.shown = true;
                }
            }
        }
    }
}

fn resolve_slot_visual(
    view: Option<&View>,
    hotbar: &Hotbar,
    entry: Option<&HotbarEntry>,
) -> (
    String,
    Option<u64>,
    bool,
    Option<(tor_protocol::ItemClass, tor_client_3d_model::ItemModel)>,
) {
    let Some(view) = view else {
        return (String::new(), None, true, None);
    };
    match hotbar.resolve(view, entry) {
        ResolvedSlot::Empty => (String::new(), None, false, None),
        ResolvedSlot::Ability { ability, .. } => (short_name(&ability.label, 8), None, false, None),
        ResolvedSlot::UnavailableAbility { id } => (short_name(id, 8), None, true, None),
        ResolvedSlot::Item { item } => (
            short_name(&item.name, 8),
            (item.quantity > 1).then_some(item.quantity),
            false,
            Some((item.class, item.model)),
        ),
        ResolvedSlot::DepletedItem { .. } => ("Empty".into(), None, true, None),
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_hotbar_tile(
    parent: &mut ChildSpawnerCommands,
    action: DockButton,
    key: &str,
    label: &str,
    qty: Option<u64>,
    dimmed: bool,
    highlight_border: bool,
    icon: Option<(tor_protocol::ItemClass, tor_client_3d_model::ItemModel)>,
    size: f32,
) {
    parent
        .spawn((
            ControlState::default(),
            action,
            chrome::BlockWorld,
            BackgroundColor(if dimmed {
                Color::srgba(0.06, 0.05, 0.05, 0.75)
            } else {
                chrome::BUTTON
            }),
            BorderColor::all(if highlight_border {
                Color::srgb(0.95, 0.78, 0.34)
            } else {
                chrome::GOLD
            }),
            Node {
                border_radius: BorderRadius::all(Val::Px(3.0)),
                width: Val::Px(size),
                min_width: Val::Px(0.0),
                height: Val::Px(size),
                border: UiRect::all(Val::Px(if highlight_border { 2.0 } else { 1.0 })),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .with_children(|tile| {
            tile.spawn((
                Text::new(key),
                chrome::text(11.0, chrome::GOLD),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(3.0),
                    top: Val::Px(1.0),
                    ..default()
                },
            ));
            if let Some((class, model)) = icon {
                tile.spawn((
                    chrome::icon(class, model),
                    Node {
                        width: Val::Px(size - 16.0),
                        height: Val::Px(size - 16.0),
                        ..default()
                    },
                ));
            } else if !label.is_empty() {
                tile.spawn((
                    Text::new(label),
                    chrome::text(12.0, if dimmed { chrome::MUTED } else { chrome::INK }),
                    TextLayout::justify(Justify::Center),
                ));
            }
            if let Some(qty) = qty {
                tile.spawn((
                    Text::new(format!("{qty}")),
                    chrome::text(11.0, Color::WHITE),
                    Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(3.0),
                        bottom: Val::Px(1.0),
                        ..default()
                    },
                ));
            }
        });
}

fn spawn_pill(parent: &mut ChildSpawnerCommands, action: DockButton, label: &str, bg: Color) {
    parent
        .spawn((
            ControlState::default(),
            action,
            chrome::BlockWorld,
            BackgroundColor(bg),
            BorderColor::all(chrome::GOLD),
            Node {
                border_radius: BorderRadius::all(Val::Px(4.0)),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                border: UiRect::all(Val::Px(1.0)),
                min_height: Val::Px(32.0),
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_child((Text::new(label), chrome::text(13.0, chrome::INK)));
}

fn spawn_static_pill(parent: &mut ChildSpawnerCommands, label: &str, bg: Color) {
    parent
        .spawn((
            BackgroundColor(bg),
            BorderColor::all(chrome::GOLD),
            Node {
                border_radius: BorderRadius::all(Val::Px(4.0)),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
        ))
        .with_child((Text::new(label), chrome::text(13.0, chrome::INK)));
}

fn short_name(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

#[test]
fn idle_dock_stays_unchanged_until_a_new_view_or_an_edit() {
    use bevy::ecs::system::RunSystemOnce;
    let (net, _sent) = crate::net::test_channel();
    let mut world = World::new();
    world.insert_resource(net);
    world.init_resource::<DockState>();
    world.init_resource::<Game>();
    world.resource_mut::<Game>().view = Some(crate::test_support::view(0));
    for expected in [true, false, true, false] {
        world.clear_trackers();
        world.run_system_once(reconcile).unwrap();
        assert_eq!(world.is_resource_changed::<DockState>(), expected);
        world.run_system_once(draw).unwrap();
        if !expected {
            world.resource_mut::<Game>().view_serial += 1;
        }
    }
    world.resource_mut::<DockState>().dirty = true;
    world.clear_trackers();
    world.run_system_once(reconcile).unwrap();
    assert!(world.is_resource_changed::<DockState>());
}

#[test]
fn a_turn_that_changes_nothing_keeps_every_dock_button() {
    use bevy::ecs::system::RunSystemOnce;
    let mut world = World::new();
    world.init_resource::<DockState>();
    world.init_resource::<Game>();
    let hotbar = world.spawn(HotbarContainer).id();
    let pills = world.spawn(PillsContainer).id();
    let mut view = crate::test_support::view(0);
    view.has_control = true;
    world.resource_mut::<Game>().view = Some(view);
    let children = |world: &World, at| world.get::<Children>(at).unwrap().to_vec();
    world.run_system_once(draw).unwrap();
    let before = (children(&world, hotbar), children(&world, pills));
    assert_eq!(before.0.len(), HOTBAR_SLOTS + 2);

    world.resource_mut::<Game>().view_serial += 1;
    world.run_system_once(draw).unwrap();
    assert_eq!(
        before,
        (children(&world, hotbar), children(&world, pills)),
        "a finger already on a button must still find it"
    );

    // Losing control changes the pills and leaves the hotbar alone.
    let mut game = world.resource_mut::<Game>();
    game.view_serial += 1;
    game.view.as_mut().unwrap().has_control = false;
    world.run_system_once(draw).unwrap();
    assert_eq!(before.0, children(&world, hotbar));
    assert_ne!(before.1, children(&world, pills));
}
