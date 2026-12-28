//! Choosing a projectile delivery. The session owns the shared menu so each
//! query is bound to its own reply; the window sees only a prompt.
use super::{publish, settle, transact_with, Error, Event, Outlet, Until};
use tor_client_3d_model::ProjectileStep;
use tor_client_common::projectiles::{ProjectileMenu, Step};
use tor_client_common::Connection;
use tor_protocol::{Action, Command, ServerMessage};

/// What the window shows of a projectile choice in progress.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectilePrompt {
    pub title: String,
    /// The current page's choices, or a note while none can be chosen.
    pub rows: Vec<String>,
    /// Exact item targets matching `rows` when `choosing == true`.
    pub items: Vec<tor_protocol::ItemTarget>,
    /// Whether `rows` are choices that can be taken.
    pub choosing: bool,
    /// Whether the current page is selecting ammunition (vs weapon/throw source).
    pub choosing_ammo: bool,
    /// A delivery is chosen: the next direction or cell click fires it.
    pub aiming: bool,
    /// Owner-disclosed physical range once a delivery is selected.
    pub range: Option<tor_protocol::ProjectileRangeView>,
    pub next: bool,
    pub previous: bool,
}

fn prompt(state: &tor_client_common::ClientState, menu: &ProjectileMenu) -> ProjectilePrompt {
    let choosing = menu.step() == Step::Choices && !menu.choices().is_empty();
    let choosing_ammo = matches!(
        menu.query().map(|q| q.phase),
        Some(tor_protocol::ProjectileChoicePhase::Ammunition { .. })
    );
    ProjectilePrompt {
        title: menu.title(),
        rows: menu.rows(),
        items: if choosing {
            menu.choices().iter().map(|c| c.item()).collect()
        } else {
            Vec::new()
        },
        choosing,
        choosing_ammo,
        aiming: menu.step() == Step::Direction,
        range: menu.range(state),
        next: menu.has_next(),
        previous: menu.has_previous(),
    }
}

fn abandon(
    menu: &mut Option<ProjectileMenu>,
    reason: String,
    tx: &Outlet<'_>,
) -> Result<(), Error> {
    *menu = None;
    publish(tx, Event::Projectile(None))?;
    publish(tx, Event::Status(reason))
}

/// Drop a menu whose observation no longer matches the current state.
pub(super) fn revalidate(
    connection: &Connection,
    menu: &mut Option<ProjectileMenu>,
    tx: &Outlet<'_>,
) -> Result<(), Error> {
    if menu.as_ref().is_some_and(|m| !m.current(&connection.state)) {
        return abandon(
            menu,
            "Projectile choices changed; choose the ability again.".into(),
            tx,
        );
    }
    Ok(())
}

pub(super) async fn step(
    connection: &mut Connection,
    menu: &mut Option<ProjectileMenu>,
    step: ProjectileStep,
    tx: &Outlet<'_>,
) -> Result<(), Error> {
    let state = &connection.state;
    let command = match step {
        ProjectileStep::Start(id) => ProjectileMenu::new(state, &id).and_then(|m| {
            let command = m.command();
            *menu = Some(m);
            command
        }),
        ProjectileStep::Cancel => {
            *menu = None;
            return publish(tx, Event::Projectile(None));
        }
        ProjectileStep::FireCell(offset) => {
            let Some(chosen) = menu.take() else {
                return abandon(menu, "Choose a projectile ability first.".into(), tx);
            };
            let action = chosen.cell_action(state, offset);
            return fire(connection, action, tx).await;
        }
        ProjectileStep::Fire(direction) => {
            let Some(chosen) = menu.take() else {
                return abandon(menu, "Choose a projectile ability first.".into(), tx);
            };
            let action = chosen.action(state, direction);
            return fire(connection, action, tx).await;
        }
        ProjectileStep::Choose(index) => match menu.as_mut() {
            None => Err("Choose a projectile ability first.".into()),
            Some(m) => match m.choose(state, index) {
                Ok(None) => return publish(tx, Event::Projectile(Some(prompt(state, m)))),
                Ok(Some(command)) => Ok(command),
                Err(reason) => Err(reason),
            },
        },
        ProjectileStep::Next => menu
            .as_mut()
            .ok_or_else(|| "Choose a projectile ability first.".to_string())
            .and_then(|m| m.next(state)),
        ProjectileStep::Previous => menu
            .as_mut()
            .ok_or_else(|| "Choose a projectile ability first.".to_string())
            .and_then(|m| m.previous(state)),
    };
    let command = match command {
        Ok(command) => command,
        Err(reason) => return abandon(menu, reason, tx),
    };
    query(connection, menu, command, tx).await
}

/// Choosing a delivery is free. Firing spends a turn, so let the session
/// publish its one Ready only after the shot and its picture have settled.
async fn fire(
    connection: &mut Connection,
    action: Result<Action, String>,
    tx: &Outlet<'_>,
) -> Result<(), Error> {
    publish(tx, Event::Projectile(None))?;
    let action = match action {
        Ok(action) => action,
        Err(reason) => return publish(tx, Event::Status(reason)),
    };
    let request = connection.state.command_request(Command::Act { action });
    settle(connection, request, Until::Acted, tx).await?;
    Ok(())
}

/// Ask for a page of choices and accept only the reply to this request.
async fn query(
    connection: &mut Connection,
    menu: &mut Option<ProjectileMenu>,
    command: Command,
    tx: &Outlet<'_>,
) -> Result<(), Error> {
    let request = connection.state.command_request(command);
    let mut refused = None;
    let mut bound = false;
    transact_with(
        connection,
        request,
        tx,
        |event| publish(tx, event),
        |connection, id, message| {
            let Some(m) = menu.as_mut() else {
                return;
            };
            if refused.is_some() {
                return;
            }
            if !bound {
                bound = true;
                if let Err(reason) = m.bind_request(id) {
                    refused = Some(reason);
                    return;
                }
            }
            match message {
                ServerMessage::ProjectileChoices {
                    context,
                    request_id,
                    page,
                } if request_id == id => {
                    if let Err(reason) = m.accept(&connection.state, context, id, page) {
                        refused = Some(reason);
                    }
                }
                ServerMessage::Error {
                    request_id: Some(request_id),
                    message,
                    ..
                } if request_id == id => {
                    refused = Some(message.clone());
                }
                _ => {}
            }
        },
    )
    .await?;
    if let Some(reason) = refused {
        return abandon(menu, reason, tx);
    }
    match menu.as_ref() {
        Some(m) if m.step() != Step::Waiting => {
            publish(tx, Event::Projectile(Some(prompt(&connection.state, m))))
        }
        _ => abandon(menu, "The server offered no projectile choices.".into(), tx),
    }
}
