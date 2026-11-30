//! Translate player input using the shared client's current admission authority.
use tor_client_common::{
    items::{identification_action, item_action, zap_action, zap_self_action, ItemOperation},
    ClientState,
};
use tor_protocol::*;

/// What the window asks of the worker.
pub enum Cmd {
    /// Immutable pixels and shown-state anchor; only the session uploads them.
    Capture(tor_client_common::captures::CapturedAttachment),
    Move(Direction),
    Attack(ActorTarget),
    Wait,
    /// Return to the actor's home plane when the server permits it.
    ReturnPlane,
    Control,
    Take(ItemTarget),
    Drop(ItemTarget),
    Use(ItemTarget, ItemOperation),
    /// Zap a device that is aimed along a direction.
    Zap(ItemTarget, Direction),
    ZapCell(ItemTarget, [i32; 3]),
    /// Zap a device at yourself, when it offers that.
    ZapSelf(ItemTarget),
    /// Answer the pending identification choice; `None` declines it.
    Identify(Option<ItemTarget>),
    /// Use a granted ability, by its disclosed id, on what it targets.
    Ability(String, AbilityTarget),
    /// Struggle free of a disclosed hold.
    Escape(HoldTarget),
    /// Study a reachable trap of unknown family.
    ExamineTrap(TrapTarget),
    /// A step of choosing and firing a projectile. These query the server for
    /// its choices, so the connection's session carries them out.
    Projectile(ProjectileStep),
    /// An advancement command as the player types it ("overview", "purchase
    /// ..."). The connection's advancement pages turn it into requests.
    Advancement(String),
    /// Browse the read-only detection charts; the connection fetches pages.
    Chart(tor_client_common::charts::ChartInput),
    /// A note anchored to the snapshot opened by its editor, private or visible to
    /// the actor's other observers.
    Note {
        snapshot: SnapshotId,
        text: String,
        private: bool,
    },
    /// Give a remembered place the player's own name.
    RenamePlace {
        key: String,
        name: String,
    },
    /// Resume the paused work the server offers to resume.
    Resume,
    /// Cancel the work the server offers to cancel.
    Cancel,
    Door(DoorTarget, bool),
    /// Journey to a known cell, named by its key.
    Travel(String),
}

/// Choosing a projectile delivery from the server's pages, then firing it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectileStep {
    /// Ask for the sources of this projectile ability.
    Start(String),
    /// Take the choice at this index on the current page.
    Choose(usize),
    Next,
    Previous,
    /// Fire the chosen delivery along a direction.
    Fire(Direction),
    FireCell([i32; 3]),
    Cancel,
}

/// What a granted ability is aimed at, as its target kind requires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityTarget {
    /// Yourself, an ally or a foe, as the ability allows.
    Actor(ActorTarget),
    /// A step or ray along a direction.
    Direction(Direction),
    Cell([i32; 3]),
}

/// The longest place name the ASCII client also accepts.
pub const MAX_PLACE_NAME: usize = 80;

/// A UI command paired with the immutable disclosure from which it was chosen.
///
/// Keep the original context while the command crosses threads. Replacing it
/// with the worker's newer context would silently rebind a stale selection.
pub struct Input {
    /// Context copied from the displayed [`crate::View`].
    pub shown: ReplyContext,
    /// The player's selection, still subject to current shared admission checks.
    pub command: Cmd,
}

/// Validate the displayed context before translating a direct command.
///
/// # Errors
///
/// Returns an error if the picture/input context changed or the command cannot
/// be constructed from current disclosed affordances. Projectile, advancement
/// and chart commands require their connection-owned reducers instead. This
/// function neither sends a request nor guarantees that the server will admit it.
pub fn request_from(
    state: &ClientState,
    shown: &ReplyContext,
    command: Cmd,
) -> Result<Request, String> {
    state
        .validate_reply_context(shown)
        .map_err(|_| "State changed; request was not sent. Review the new state.".to_string())?;
    request(state, command)
}

/// The request a command makes from the state as it stands, as the ASCII
/// client builds it: a step cancels a finished strike sequence, a step into a
/// hostile creature attacks it, and waiting mid-combat continues.
pub fn request(state: &ClientState, command: Cmd) -> Result<Request, String> {
    if matches!(command, Cmd::Capture(_)) {
        return Err("Captures are uploaded by the session, not gameplay actions.".into());
    }
    if matches!(command, Cmd::Control) {
        return Ok(Request::AcquireControl);
    }
    if !state.has_control() {
        return Err("You are observing. Press Tab to take control.".into());
    }
    // Work control names the server's exact intention and needs no admission.
    match command {
        Cmd::Resume => {
            return state
                .resume_intention_request()
                .ok_or_else(|| "There is no work to resume.".into())
        }
        Cmd::Cancel => {
            return state
                .cancel_intention_request()
                .ok_or_else(|| "There is no work you can cancel.".into())
        }
        Cmd::Note {
            snapshot,
            text,
            private,
        } => {
            if text.trim().is_empty() || text.len() > MAX_NOTE_BYTES {
                return Err(format!("A note is 1 to {MAX_NOTE_BYTES} bytes."));
            }
            return Ok(state.command_request(Command::Annotate {
                anchor: Anchor::State { snapshot },
                text,
                source: ClientSource::User,
                audience: if private {
                    Audience::Private
                } else {
                    Audience::Actor
                },
                category: AnnotationCategory::Note,
            }));
        }
        Cmd::RenamePlace { key, name } => {
            let view = &state.state().observation;
            let name = name.trim();
            if !view.places.iter().any(|place| place.key == key) {
                return Err("That place is no longer known.".into());
            }
            if name.is_empty() || name.len() > MAX_PLACE_NAME {
                return Err(format!("A place name is 1 to {MAX_PLACE_NAME} bytes."));
            }
            return Ok(state.command_request(Command::RenamePlace {
                expected_revision: state.state().revision,
                key,
                name: name.to_owned(),
            }));
        }
        _ => {}
    }
    if let Cmd::Move(direction) = command {
        if let Some(request) = state.cancel_intention_with_step_request(direction) {
            return Ok(request);
        }
    }
    let view = &state.state().observation;
    if !state.can_admit_intention() {
        if !view.ready
            && matches!(command, Cmd::Wait)
            && view.combat.as_ref().is_some_and(|c| !c.terminal)
        {
            return Ok(Request::Continue);
        }
        return Err("You can't act right now.".into());
    }
    if matches!(
        command,
        Cmd::Projectile(_) | Cmd::Advancement(_) | Cmd::Chart(_)
    ) {
        return Err("Choices with server pages are made in the session.".into());
    }
    let action = match command {
        Cmd::Wait => Action::Wait,
        Cmd::ReturnPlane => Action::ReturnPlane,
        Cmd::Attack(target) => tor_client_common::abilities::basic_action(view, target)?,
        Cmd::Take(item) => Action::Take {
            item,
            quantity: None,
        },
        Cmd::Drop(item) => Action::Drop {
            item,
            quantity: None,
        },
        Cmd::Use(item, operation) => item_action(view, item, operation)?,
        Cmd::ZapCell(item, offset) => {
            tor_client_common::items::zap_cell_action(view, item, offset)?
        }
        Cmd::Zap(item, direction) => zap_action(view, item, direction)?,
        Cmd::ZapSelf(item) => zap_self_action(view, item)?,
        Cmd::Identify(item) => identification_action(view, item)?,
        Cmd::Ability(id, target) => ability_action(view, &id, target)?,
        Cmd::ExamineTrap(trap) => {
            let examinable = view
                .visible_cells
                .iter()
                .filter_map(|cell| cell.trap.as_ref())
                .any(|found| found.id == trap && found.reachable && found.family.is_none());
            if !examinable {
                return Err("There is no unknown trap within reach there.".into());
            }
            Action::ExamineTrap { trap }
        }
        Cmd::Escape(hold) => {
            if !view.linked_holds.iter().any(|offer| offer.target == hold) {
                return Err("That hold is no longer available.".into());
            }
            Action::Escape { hold }
        }
        Cmd::Door(door, open) => Action::SetDoor { door, open },
        Cmd::Travel(destination) => {
            return Ok(state.command_request(Command::Travel {
                expected_revision: state.state().revision,
                destination,
            }))
        }
        Cmd::Move(direction) => {
            let (dx, dy, dz) = offset(direction);
            let overlaps_destination = |position: Position| {
                let translated = |body: Position| {
                    i64::from(position.x) - i64::from(body.x) == i64::from(dx)
                        && i64::from(position.y) - i64::from(body.y) == i64::from(dy)
                        && i64::from(position.z) - i64::from(body.z) == i64::from(dz)
                };
                translated(view.position)
                    || view
                        .visible_actors
                        .iter()
                        .any(|own| own.id == view.self_target && translated(own.position))
            };
            let hostile = view.visible_actors.iter().find(|a| {
                a.id != view.self_target
                    && overlaps_destination(a.position)
                    && view
                        .combat
                        .as_ref()
                        .is_some_and(|c| c.actors.iter().any(|o| o.actor == a.id && o.hostile))
            });
            match hostile {
                Some(foe) => tor_client_common::abilities::basic_action(view, foe.id)?,
                None => Action::Move { direction },
            }
        }
        Cmd::Control
        | Cmd::Capture(_)
        | Cmd::Projectile(_)
        | Cmd::Advancement(_)
        | Cmd::Chart(_)
        | Cmd::Resume
        | Cmd::Cancel
        | Cmd::RenamePlace { .. }
        | Cmd::Note { .. } => {
            unreachable!("handled before acting")
        }
    };
    Ok(state.command_request(Command::Act { action }))
}

/// Aim an ability through the shared invocation rules; the server's disclosed
/// target kind decides how a direction is read.
fn ability_action(view: &Observation, id: &str, target: AbilityTarget) -> Result<Action, String> {
    let direction = match target {
        AbilityTarget::Actor(actor) => {
            return tor_client_common::abilities::action(view, id, actor)
        }
        AbilityTarget::Cell(offset) => {
            return tor_client_common::abilities::invocation_action(
                view,
                id,
                AbilityInvocation::cell_ray(offset),
                SupplySelection::Carried,
            );
        }
        AbilityTarget::Direction(direction) => direction,
    };
    let kind = tor_client_common::abilities::available(view)
        .iter()
        .find(|ability| ability.id == id)
        .map(|ability| ability.target_kind)
        .ok_or_else(|| format!("You don't have {id}."))?;
    let aim = match kind {
        AbilityTargetKind::SelfStep => AbilityAim::SelfStep { direction },
        AbilityTargetKind::DirectionalRay => AbilityAim::DirectionalRay { direction },
        _ => return Err("That ability is not aimed along a direction.".into()),
    };
    tor_client_common::abilities::invocation_action(
        view,
        id,
        AbilityInvocation {
            aim,
            weapon: WeaponSelection::Default,
        },
        SupplySelection::Carried,
    )
}

pub fn offset(direction: Direction) -> (i32, i32, i32) {
    match direction {
        Direction::North => (0, -1, 0),
        Direction::South => (0, 1, 0),
        Direction::East => (1, 0, 0),
        Direction::West => (-1, 0, 0),
        Direction::NorthEast => (1, -1, 0),
        Direction::SouthEast => (1, 1, 0),
        Direction::SouthWest => (-1, 1, 0),
        Direction::NorthWest => (-1, -1, 0),
        Direction::Up => (0, 0, 1),
        Direction::Down => (0, 0, -1),
    }
}
