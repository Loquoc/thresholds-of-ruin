//! Player intentions. Never derive an interaction from artwork, a row label
//! or a stale map position. The session checks the shown context again.
use tor_client_3d_model::{
    self as model, AbilityTarget, Carried, Cmd, Intent, ProjectileStep, View,
};
use tor_client_common::items::ItemOperation;
use tor_protocol::{AbilityTargetKind as Kind, DeviceActivation, Direction, ItemTarget, Position};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aim {
    Inspect,
    BreakAway,
    Ability(String, Kind),
    Device(ItemTarget, DeviceActivation),
    Shot,
}

fn adjacent(from: Position, to: Position) -> Option<Direction> {
    if from.z != to.z {
        return None;
    }
    model::direction(to.x.checked_sub(from.x)?, to.y.checked_sub(from.y)?)
}

/// A deliberate directional step is always available. Never infer that the
/// player wants to step into a known trap or off an edge when pursuing a foe.
pub(crate) fn unsafe_step(view: &View, at: Position) -> bool {
    let mut above = None;
    let mut below = None;
    let mut ground = None;
    for t in view
        .terrain()
        .filter(|c| c.position.x == at.x && c.position.y == at.y)
    {
        match t.position.z.checked_sub(at.z) {
            Some(1) => {
                above.get_or_insert((t.wall, t.door));
            }
            Some(-1) => {
                below.get_or_insert(t.wall);
            }
            Some(0) => {
                ground.get_or_insert(t);
            }
            _ => {}
        }
    }
    let Some(c) = ground else { return true };
    c.trap.is_some()
        || c.door == Some(false)
        || (!c.stairs_down
            && !c.stairs_up
            && (c.wall || crate::board::Relief::between(c.wall, above, below).cover()))
}

/// The equipped launcher is an owner-disclosed capability. Throw and Launch
/// can both be directional projectiles and may arrive in either order.
pub(crate) fn launchers(view: &View) -> impl Iterator<Item = &Carried> {
    view.inventory
        .iter()
        .filter(|item| item.equipped.is_some() && item.launch_range.is_some())
}

pub(crate) fn bow_target(view: &View, at: Position) -> Option<tor_protocol::ActorTarget> {
    let actor = view
        .actors
        .iter()
        .find(|a| !a.is_self && a.position == at)?;
    (actor.hostile && launchers(view).next().is_some()).then_some(actor.id)
}

pub(crate) fn launch(view: &View, at: Option<Position>) -> Result<Cmd, &'static str> {
    if !view.has_control
        || !view.picture_current
        || !view.can_act
        || view.identify.is_some()
        || view.hud.finished()
    {
        return Err("You can't shoot now.");
    }
    if launchers(view).next().is_none() {
        return Err("Wield a bow first.");
    }
    if let Some(p) = at {
        if p == view.feet
            || !view.visible.iter().any(|c| c.position == p)
            || bow_target(view, p).is_none()
        {
            return Err("Choose a visible enemy.");
        }
        let distance = model::chebyshev_distance(view.feet, p);
        if !launchers(view).any(|i| i.launch_range.is_some_and(|r| distance <= r.long_cells)) {
            return Err("Out of range. Move closer to shoot.");
        }
    }
    let mut choices = view.abilities.iter().filter(|a| {
        a.target == Kind::DirectionalProjectile && a.name.eq_ignore_ascii_case("launch")
    });
    let ability = choices.next().ok_or("You can't fire that weapon here.")?;
    if choices.next().is_some() {
        return Err("Choose how to fire in Skills.");
    }
    if ability.cooldown_remaining > 0 {
        return Err("You need more time before shooting again.");
    }
    Ok(Cmd::Projectile(ProjectileStep::Start(ability.id.clone())))
}

/// The modal inspector also uses this, so a highlighted cell and a direct tap
/// agree. Approaching a foe never commits to an unbounded series of attacks.
pub fn tap(view: &View, at: Position) -> Option<Cmd> {
    tap_plan(view, at).map(|(command, _)| command)
}

/// A pickup is part of the player's intention only for an unambiguous item
/// tap. Ordinary travel to the same square must never imply a pickup.
pub(crate) fn tap_plan(view: &View, at: Position) -> Option<(Cmd, Option<ItemTarget>)> {
    if bow_target(view, at).is_some() {
        return launch(view, Some(at)).ok().map(|command| (command, None));
    }
    let (_, _, intent) = model::describe(view, at);
    match resolve_tap(view, at, intent.as_ref()?)? {
        Tap::ChooseItem => None,
        Tap::Send(command, item) => Some((command, item)),
    }
}

/// The field hint and actual tap share destination checks, including the
/// distinction between an open door we can enter and one we can only close.
pub(crate) enum Tap {
    ChooseItem,
    Send(Cmd, Option<ItemTarget>),
}

pub(crate) fn resolve_tap(view: &View, at: Position, intent: &Intent) -> Option<Tap> {
    if !view.has_control || view.identify.is_some() {
        return None;
    }
    let command = match *intent {
        Intent::Charge(id) => {
            let step = model::step_toward(view, &model::approach_cells(view, id))?;
            let (x, y, _) = model::offset(step);
            let next = Position {
                x: view.feet.x.checked_add(x)?,
                y: view.feet.y.checked_add(y)?,
                ..view.feet
            };
            (!unsafe_step(view, next)).then_some(Cmd::Move(step))
        }
        Intent::Fetch(id) => {
            let journey = item_journey(view, at)?;
            if view
                .items
                .iter()
                .filter(|i| i.position == at)
                .nth(1)
                .is_some()
            {
                return Some(Tap::ChooseItem);
            }
            return Some(Tap::Send(journey, Some(id)));
        }
        Intent::Take(_)
            if view
                .items
                .iter()
                .filter(|i| i.position == at && i.reachable)
                .nth(1)
                .is_some() =>
        {
            return Some(Tap::ChooseItem);
        }
        Intent::Travel(_) => {
            let cell = view.terrain().find(|c| c.position == at)?;
            if unsafe_step(view, at) {
                return None;
            }
            if let Some(direction) = adjacent(view.feet, at) {
                Some(Cmd::Move(direction))
            } else {
                model::MapSelection::select(view, cell.key)?.command(view, true)
            }
        }
        // Walking through an open door is the common case. The inspection
        // sheet retains the explicit Close action.
        Intent::Door(_, false) if adjacent(view.feet, at).is_some() => adjacent(view.feet, at)
            .filter(|_| !unsafe_step(view, at))
            .map(Cmd::Move),
        ref action => action.command(),
    }?;
    Some(Tap::Send(command, None))
}

/// Both walking to an item and fetching it require the same safe destination.
/// Only the explicit fetch adds a pickup when the journey completes.
pub(crate) fn item_journey(view: &View, at: Position) -> Option<Cmd> {
    if !view.picture_current
        || view.hud.dead
        || view.hud.terminal
        || at.z != view.feet.z
        || !view.items.iter().any(|i| i.position == at)
        || unsafe_step(view, at)
    {
        return None;
    }
    let cell = view.visible.iter().find(|c| c.position == at)?;
    model::MapSelection::select(view, &cell.key)?.command(view, true)
}

/// A tall or broad opponent can occupy several of the adjacent cells. Pick
/// the nearest disclosed cell for its bearing, then sort clockwise from north.
/// Identity stays attached to the body even when two names are identical.
pub(crate) fn nearby_hostiles(view: &View) -> Vec<&model::Actor> {
    let from = view.feet;
    let distance = |a: &model::Actor| {
        let p = a.position;
        let xy = p.x.abs_diff(from.x).max(p.y.abs_diff(from.y));
        (xy, p.z.abs_diff(from.z), p.y, p.x, p.z)
    };
    let mut nearest = std::collections::BTreeMap::new();
    for actor in view.actors.iter().filter(|a| !a.is_self && a.hostile) {
        let slot = nearest.entry(actor.id).or_insert(actor);
        if distance(actor) < distance(slot) {
            *slot = actor;
        }
    }
    let mut foes: Vec<_> = nearest
        .into_values()
        .filter(|a| model::near_actor(view, a.id))
        .collect();
    foes.sort_by_key(|a| {
        let p = a.position;
        let order = match (
            p.x.saturating_sub(from.x).signum(),
            p.y.saturating_sub(from.y).signum(),
        ) {
            (0, -1) => 0,
            (1, -1) => 1,
            (1, 0) => 2,
            (1, 1) => 3,
            (0, 1) => 4,
            (-1, 1) => 5,
            (-1, 0) => 6,
            (-1, -1) => 7,
            _ => 8,
        };
        (order, distance(a))
    });
    foes
}

pub(crate) fn challenge(view: &View, at: Position, id: tor_protocol::ActorTarget) -> bool {
    view.has_control
        && view.picture_current
        && view.can_act
        && !view.hud.finished()
        && view.identify.is_none()
        && model::near_actor(view, id)
        && view
            .actors
            .iter()
            .any(|a| a.position == at && a.id == id && !a.is_self && !a.hostile)
}

/// A plane view discloses no home or return policy. Only the server can
/// decide whether the current stay allows the attempt.
pub(crate) fn can_try_return(view: &View) -> bool {
    view.has_planes
        && view.has_control
        && view.picture_current
        && view.can_act
        && view.identify.is_none()
        && !view.hud.finished()
        && !view.hud.personal.is_recovering()
}

pub fn direction(view: &View, dir: Direction) -> Cmd {
    if view.hud.personal.bear_trapped() {
        return Cmd::Move(dir);
    }
    // A deliberate step while breaking off an attack is a single decision.
    // Never turn it into an unrelated attempt to open a door.
    if view.hud.personal.can_break_away {
        return Cmd::BreakAway(dir);
    }
    let (x, y, z) = model::offset(dir);
    let delta = |p: Position| {
        (
            p.x.checked_sub(view.feet.x),
            p.y.checked_sub(view.feet.y),
            p.z.checked_sub(view.feet.z),
        )
    };
    if let Some(door) = view
        .visible
        .iter()
        .filter(|c| delta(c.position) == (Some(x), Some(y), Some(z)))
        .filter_map(|c| c.door.as_ref())
        .find(|d| d.reachable && !d.open)
    {
        return Cmd::Door(door.id, true);
    }
    Cmd::Move(dir)
}

pub(crate) fn can_zap(view: &View, item: &Carried) -> bool {
    item.device.is_some() && view.equipment.item(item.id).and_then(|offer| offer.charges) != Some(0)
}

pub fn operations(view: &View, item: &Carried) -> Vec<ItemOperation> {
    use ItemOperation::*;
    let mut ops = Vec::new();
    let weapon = view
        .equipment
        .item(item.id)
        .and_then(|o| o.slot.as_ref())
        .is_some_and(|slot| slot.requires_attack);
    let fits = view.equipment.compatible_slots(item.id).next().is_some();
    for (valid, verb) in [
        (item.equipped.is_some(), Unequip),
        (item.can_equip && fits && weapon, Wield),
        (
            item.can_equip && fits && !weapon && view.equipment.has_free_slot(item.id),
            Equip,
        ),
        (item.drinkable, Drink),
        (item.edible, Eat),
        (item.readable, Read),
        (
            item.portable_light.as_ref().is_some_and(|l| l.ignitable),
            Ignite,
        ),
        (
            item.portable_light
                .as_ref()
                .is_some_and(|l| l.extinguishable),
            Extinguish,
        ),
        (can_zap(view, item), Zap),
    ] {
        if valid {
            ops.push(verb)
        }
    }
    ops
}

pub fn aim_at(view: &View, aim: &Aim, at: Position) -> Option<Cmd> {
    let feet = view.feet;
    let actor = || view.actors.iter().find(|a| a.position == at).map(|a| a.id);
    if !view.has_control || (!view.visible.iter().any(|c| c.position == at) && actor().is_none()) {
        return None;
    }
    let delta = [
        at.x.checked_sub(feet.x)?,
        at.y.checked_sub(feet.y)?,
        at.z.checked_sub(feet.z)?,
    ];
    match aim {
        Aim::Inspect => None,
        Aim::BreakAway if view.picture_current && view.hud.personal.can_break_away => {
            Some(Cmd::BreakAway(adjacent(feet, at)?))
        }
        Aim::Ability(id, kind) => {
            let ability = view
                .abilities
                .iter()
                .find(|a| &a.id == id && a.target == *kind)?;
            let target = match kind {
                Kind::SelfOnly if at != feet => return None,
                Kind::SelfOnly | Kind::SelfOrAlly | Kind::Actor => {
                    AbilityTarget::Actor(actor().filter(|&id| ability.accepts_actor(id))?)
                }
                Kind::SelfStep => AbilityTarget::Direction(adjacent(feet, at)?),
                Kind::DirectionalRay if at != feet => AbilityTarget::Cell(delta),
                _ => return None,
            };
            Some(Cmd::Ability(id.clone(), target))
        }
        Aim::Device(item, mode)
            if view
                .inventory
                .iter()
                .any(|i| i.id == *item && i.device == Some(*mode) && can_zap(view, i)) =>
        {
            if at == feet {
                (*mode != DeviceActivation::Direction).then_some(Cmd::ZapSelf(*item))
            } else {
                (*mode != DeviceActivation::SelfTarget).then_some(Cmd::ZapCell(*item, delta))
            }
        }
        Aim::Shot if at != feet => Some(Cmd::Projectile(ProjectileStep::FireCell(delta))),
        _ => None,
    }
}

/// None keeps the ordinary single-tap path. Once two bodies share a
/// column, even a sole eligible choice deserves an explicit confirmation.
/// A tall creature contributes just one choice, nearest the walking surface.
pub(crate) fn aim_targets<'v>(
    view: &'v View,
    aim: &Aim,
    at: Position,
    range: Option<tor_protocol::ProjectileRangeView>,
) -> Option<Vec<&'v model::Actor>> {
    use tor_protocol::{AbilityAllyRange, AbilityReach};
    let accepts_self = match aim {
        Aim::Ability(_, Kind::SelfOrAlly) | Aim::Device(_, DeviceActivation::DirectionOrSelf) => {
            true
        }
        Aim::Ability(_, Kind::Actor | Kind::DirectionalRay)
        | Aim::Shot
        | Aim::Device(_, DeviceActivation::Direction) => false,
        _ => return None,
    };
    let mut bodies: Vec<_> = view
        .actors
        .iter()
        .filter(|a| (accepts_self || !a.is_self) && (a.position.x, a.position.y) == (at.x, at.y))
        .collect();
    bodies.sort_by_key(|a| (a.position.z.abs_diff(view.feet.z), a.position.z));
    let mut seen = std::collections::BTreeSet::new();
    bodies.retain(|a| seen.insert(a.id));
    if bodies.len() < 2 {
        return None;
    }
    let reach = match aim {
        Aim::Ability(id, kind) => view
            .abilities
            .iter()
            .find(|a| &a.id == id && a.target == *kind)
            .map(|a| a.reach),
        _ => None,
    };
    bodies.retain(|body| {
        let p = body.position;
        // Reuse the normal command checks for affiliation, source, mode
        // and exact actor selection. Never turn a failed aim into movement.
        match aim_at(view, aim, p) {
            Some(Cmd::Ability(_, AbilityTarget::Actor(id))) if id == body.id => match reach {
                Some(
                    AbilityReach::Melee
                    | AbilityReach::SelfOrAlly {
                        range: AbilityAllyRange::Touch,
                    },
                ) => body.is_self || model::near_actor(view, id),
                _ => true,
            },
            Some(Cmd::ZapSelf(_)) => body.is_self,
            Some(
                Cmd::Projectile(ProjectileStep::FireCell(_))
                | Cmd::ZapCell(..)
                | Cmd::Ability(_, AbilityTarget::Cell(_)),
            ) => {
                // A flight bearing uses a disclosed physical cell. A device
                // can have undisclosed range, which only the game can judge.
                let maximum = match (aim, reach) {
                    (Aim::Shot, _) => range.map(|r| r.long_cells),
                    (_, Some(AbilityReach::Sight { range })) => Some(u32::from(range)),
                    _ => None,
                };
                !body.is_self
                    && view.visible.iter().any(|c| c.position == p)
                    && maximum.is_none_or(|limit| model::chebyshev_distance(view.feet, p) <= limit)
            }
            _ => false,
        }
    });
    Some(bodies)
}

pub fn aim_direction(aim: &Aim, dir: Direction) -> Option<Cmd> {
    match aim {
        Aim::BreakAway => Some(Cmd::BreakAway(dir)),
        Aim::Shot => Some(Cmd::Projectile(ProjectileStep::Fire(dir))),
        Aim::Device(id, DeviceActivation::Direction | DeviceActivation::DirectionOrSelf) => {
            Some(Cmd::Zap(*id, dir))
        }
        Aim::Ability(id, Kind::SelfStep | Kind::DirectionalRay) => {
            Some(Cmd::Ability(id.clone(), AbilityTarget::Direction(dir)))
        }
        _ => None,
    }
}

const STAYED: &str = "You try to move but stay in place.";

/// A struggle and a failed glide both spend a turn in place. The move's
/// outcome immediately precedes its status. Use only that picture's disclosed
/// result, never an older journal line or a guess based on the previous trap.
pub fn action_feedback(message: &str, picture: Option<&View>) -> String {
    if message == STAYED {
        if let Some(struggle) = picture.filter(|v| v.has_control).and_then(|v| {
            v.perceived
                .iter()
                .rev()
                .find(|fact| matches!(fact, tor_protocol::Perceived::BearTrap { .. }))
        }) {
            return tor_client_common::perceived::text(struggle);
        }
    }
    explanation(message).to_owned()
}

/// The server has warned about storage without answering a player action.
/// These details only change the wording of a temporary field caption.
pub fn storage_warning(message: &str) -> &'static str {
    if message.starts_with("Saving is behind schedule") {
        "Still saving. Keep the game open."
    } else if message.starts_with("Checkpoint deferred") {
        "The game is saving. Reopening may take longer."
    } else {
        "Save problem. Recent turns may be at risk."
    }
}

/// Network details belong in diagnostics, never in the adventure log.
pub fn explanation(message: &str) -> &'static str {
    let lower = message.to_lowercase();
    let has = |s: &str| lower.contains(s);
    if has("blocked") || has("obstruct") {
        "The way is blocked."
    } else if has("stay in place") {
        STAYED
    } else if has("full") || has("slot") || has("occupied") {
        "Remove the equipment in that slot first."
    } else if has("range") || has("reach") {
        "Move closer to your target."
    } else if has("route") || has("destination") || has("travel") {
        "You cannot travel there now."
    } else if has("control") || has("observ") {
        "You are watching this adventure."
    } else if has("changed") || has("synchron") || has("stale") {
        "Things have changed. Choose again."
    } else if has("wait") || has("busy") || has("pending") {
        "Finish your current action first."
    } else if has("ammunition") {
        "No compatible ammunition for this weapon."
    } else if has("supply") {
        "You lack the supplies for that."
    } else if has("cooldown") || has("cooling down") {
        "That skill needs time to recover."
    } else if has("target") {
        "Choose a different target."
    } else {
        "You cannot do that right now."
    }
}
