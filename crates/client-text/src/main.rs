use std::{
    io::{self, BufRead, Write},
    net::SocketAddr,
    time::Duration,
};
use tokio::{sync::mpsc, time::timeout};
use tor_client_common::Connection;
use tor_client_text::{describe, history, inventory, parse, safe, Input, HELP};
use tor_protocol::*;

// Keep the exact bytes emitted by this client, not a reconstruction of state.
macro_rules! print {
    ($($arg:tt)*) => { crate::output::emit(format_args!($($arg)*)) };
}
macro_rules! println {
    () => { crate::output::emit(format_args!("\n")) };
    ($($arg:tt)*) => { crate::output::emit(format_args!("{}\n", format_args!($($arg)*))) };
}
mod adventure_ui;
mod output;

type Error = Box<dyn std::error::Error + Send + Sync>;

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("Text client: {}", safe(&error.to_string()));
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Error> {
    let mut address: SocketAddr = "127.0.0.1:4000".parse()?;
    let mut actor = ActorId(1);
    let mut observe = false;
    let mut script = false;
    let mut pace = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("tor-client-text [--connect 127.0.0.1:4000] [--actor 1] [--observe] [--script] [--pace 0]\nSet TOR_SERVER_TOKEN to the server's token. Enter one command per line.\n{}\n\n--script selects the development scripting interface. Use help session in the game for connection and history tools.", tor_client_text::engine::verbs::HELP);
                return Ok(());
            }
            "--connect" => address = args.next().ok_or("Missing --connect address")?.parse()?,
            "--actor" => actor = ActorId(args.next().ok_or("Missing --actor ID")?.parse()?),
            "--observe" => observe = true,
            "--script" => script = true,
            "--pace" => {
                pace = Some(
                    args.next()
                        .ok_or("Missing --pace milliseconds")?
                        .parse::<u64>()?,
                )
            }
            _ => return Err(format!("Unknown argument: {arg}").into()),
        }
    }
    let token = std::env::var("TOR_SERVER_TOKEN")
        .map_err(|_| "Set TOR_SERVER_TOKEN before starting the client")?;
    let mut connection = Connection::connect(address, token, actor, "text").await?;
    // The adventure interface tells each turn as one passage, so spacing out
    // its updates would only delay it; --pace can still slow them down.
    let pace = pace.unwrap_or(0);
    connection.set_pace(std::time::Duration::from_millis(pace));
    if !script {
        return adventure_ui::run(connection, observe).await;
    }
    println!("Attached to actor {}. Type help for commands.", actor.0);
    println!("{}", describe(connection.state.state()));
    println!("{}", inventory(connection.state.state()));
    for entry in connection.state.history() {
        println!("{}", history(entry));
    }
    if connection.role() == AccessRole::Spectator {
        println!("Spectator access is read-only. Live actions, look, inventory, sync and history are available.");
    } else if !observe {
        transact(&mut connection, Request::AcquireControl).await?;
    }
    output::presented(&connection);
    ready()?;

    // A dedicated blocking reader avoids keeping Tokio's runtime alive on stdin
    // after a network disconnect. The bounded channel also supports piped scripts.
    let (tx, mut rx) = mpsc::channel(16);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let failed = line.is_err();
            if tx.blocking_send(line).is_err() || failed {
                break;
            }
        }
    });
    let mut weapon_confirmation: Option<tor_client_common::weapon_preview::WeaponPreview> = None;
    let mut projectile_selection: Option<tor_client_common::projectiles::ProjectileMenu> = None;
    loop {
        tokio::select! {
            biased;
            first = tor_client_common::server_before_local(connection.next(), rx.recv()) => {
                match first {
                    tor_client_common::FirstReady::Server(message) => {
                        present(&connection, &message?)?;
                        if projectile_selection.as_ref().is_some_and(|menu| !menu.current(&connection.state)) { projectile_selection = None; println!("Projectile choices changed. Choose the ability again."); }
                        if weapon_confirmation.as_ref().is_some_and(|preview| !preview.current(&connection.state)) { weapon_confirmation = None; println!("The exact action preview changed. Choose again."); }
                        io::stdout().flush()?;
                    }
                    tor_client_common::FirstReady::Local(line) => {
                        let Some(line) = line else { break; };
                        let line = line?;
                        if line.trim().is_empty() { ready()?; continue; }
                        if !connection.is_synchronized() {
                            if matches!(parse(&line, connection.state.state()), Ok(Input::Quit)) { break; }
                            println!("Resynchronizing; input was not sent.");
                            ready()?;
                            continue;
                        }
                        // Capture is a frontend command, not part of the gameplay
                        // parser or a response to a pending gameplay choice.
                        if output::is_capture_command(&line) {
                            match output::capture() {
                                Ok(capture) => {
                                    match tor_client_common::captures::upload(
                                        &mut connection, capture, present,
                                    ).await {
                                        Ok(()) => println!("Text capture accepted into the game history. Use save to wait for disk storage."),
                                        Err(error) => println!("Text capture: {}", safe(&error.to_string())),
                                    }
                                }
                                Err(error) => println!("Text capture: {}", safe(&error)),
                            }
                            ready()?;
                            continue;
                        }
                        if let Some(mut menu) = projectile_selection.take() {
                            if !menu.current(&connection.state) { println!("Projectile choices changed. Choose the ability again."); ready()?; continue; }
                            let progress = tor_client_text::projectiles::input(&mut menu, &connection.state, &line);
                            let mut record = tor_client_text::engine::narrate::Record::default();
                            let mut chronicler = tor_client_text::engine::chronicle::Chronicler::default();
                            let handled = match progress {
                                Ok(Some(tor_client_text::projectiles::Progress::Cancel)) => { println!("All right."); true }
                                Ok(Some(tor_client_text::projectiles::Progress::Query)) => {
                                    if tor_client_text::engine::turn::projectile_choices(&mut connection, &mut chronicler, &mut record, &mut menu).await? { projectile_selection = Some(menu); }
                                    true
                                }
                                Ok(Some(tor_client_text::projectiles::Progress::Direction)) => { println!("{}", tor_client_text::projectiles::lines(&menu).join("\n")); projectile_selection = Some(menu); true }
                                Ok(Some(tor_client_text::projectiles::Progress::Action(action))) => {
                                    weapon_confirmation = tor_client_text::engine::turn::preview_weapon(&mut connection, &mut chronicler, &mut record, action).await?;
                                    true
                                }
                                Err(reason) => { println!("{}", safe(&reason)); projectile_selection = Some(menu); true }
                                Ok(None) if parse(&line, connection.state.state()).is_err() => {
                                    println!("{}", tor_client_text::projectiles::lines(&menu).join("\n")); projectile_selection = Some(menu); true
                                }
                                Ok(None) => false,
                            };
                            if handled {
                                println!("{}", tor_client_text::engine::narrate::compose(&record));
                                if weapon_confirmation.is_some() { println!("Use this exact weapon action? (yes/no)"); }
                                ready()?; continue;
                            }
                        }
                        if let Some(preview) = weapon_confirmation.take() {
                            match line.trim().to_ascii_lowercase().as_str() {
                                "yes" | "y" => {
                                    match preview.confirm(&connection.state) {
                                        Ok(action) => {
                                            let command = Command::Act {  action };
                                            let request = connection.state.command_request(command);
                                            transact(&mut connection, request).await?;
                                        }
                                        Err(error) => println!("{}", safe(&error)),
                                    }
                                    ready()?; continue;
                                }
                                "no" | "n" => { println!("All right."); ready()?; continue; }
                                _ => {}
                            }
                        }
                        // `parse` stamps expected_revision from the state now in hand.
                        match parse(&line, connection.state.state()) {
                            Ok(Input::Projectile(ability)) => {
                                let mut menu = tor_client_common::projectiles::ProjectileMenu::new(&connection.state, &ability);
                                match menu.as_mut() {
                                    Ok(menu) => {
                                        let mut record = tor_client_text::engine::narrate::Record::default();
                                        if tor_client_text::engine::turn::projectile_choices(&mut connection, &mut tor_client_text::engine::chronicle::Chronicler::default(), &mut record, menu).await? { projectile_selection = Some(menu.clone()); }
                                        println!("{}", tor_client_text::engine::narrate::compose(&record));
                                    }
                                    Err(error) => println!("{}", safe(error)),
                                }
                            }
                            Ok(Input::Chart(input)) => {
                                let mut record = tor_client_text::engine::narrate::Record::default();
                                tor_client_text::engine::turn::chart(&mut connection,
                                    &mut tor_client_text::engine::chronicle::Chronicler::default(), &mut record, input).await?;
                                println!("{}", tor_client_text::engine::narrate::compose(&record));
                            }
                            Ok(Input::Quit) => break,
                            Ok(Input::Look) => println!("{}", describe(connection.state.state())),
                            Ok(Input::Places) => println!("{}", tor_client_text::places(connection.state.state())),
                            Ok(Input::Inventory) => println!("{}", inventory(connection.state.state())),
                            Ok(Input::Stats) => println!("{}", tor_client_text::stats(connection.state.state())),
                            Ok(Input::Help) => println!("{HELP}"),
                            Ok(Input::Advancement(input)) => {
                                if matches!(input, tor_client_common::advancement::AdvancementInput::Overview) {
                                    open_overview(&mut connection).await?;
                                } else {
                                    match connection.advancement_pages.request(input, &connection.state) {
                                        Ok(Some(request)) => transact(&mut connection, request).await?,
                                        Ok(None) => for line in connection.advancement_pages.display(&connection.state.state().observation) { println!("{}", safe(&line)); },
                                        Err(error) => println!("{}", safe(&error)),
                                    }
                                }
                            }
                            Ok(input @ (Input::StrikeSource(_) | Input::StrikeNext | Input::StrikePrevious)) => {
                                if connection.role() != AccessRole::Wizard { println!("Wizard authority is required."); }
                                else {
                                    let context = connection.state.reply_context();
                                    match tor_client_text::strike_command(&input, &mut connection.inspection_pages, &context) {
                                        Ok(command) => { let request = connection.state.command_request(command); transact(&mut connection, request).await?; },
                                        Err(error) => println!("{}", safe(&error)),
                                    }
                                }
                            }
                            Ok(Input::Pace(None)) => println!("Journey steps are shown {} ms apart.", connection.pace().as_millis()),
                            Ok(Input::Pace(Some(ms))) => {
                                connection.set_pace(std::time::Duration::from_millis(ms));
                                println!("Journey steps are now shown {ms} ms apart.");
                            }
                            Ok(input @ (Input::ResumeIntention | Input::CancelIntention { .. })) => {
                                if connection.role() == AccessRole::Spectator {
                                    println!("Spectator access is read-only.");
                                } else {
                                    match tor_client_text::intention_request(&input, &connection.state) {
                                        Ok(request) => transact(&mut connection, request).await?,
                                        Err(error) => println!("{}", safe(&error)),
                                    }
                                }
                            }
                            Ok(Input::Request(request)) => transact(&mut connection, request).await?,
                            Ok(Input::Command(command)) => {
                                if connection.role() == AccessRole::Spectator {
                                    println!("Spectator access is read-only.");
                                } else if matches!(command, Command::Wizard { .. }) && connection.role() != AccessRole::Wizard {
                                    println!("Wizard authority is required.");
                                } else if matches!(command, Command::Act { .. }) && !connection.state.has_control() {
                                    println!("You are observing. Use control to request control.");
                                } else if let Command::Act { action, .. } = &command {
                                    if tor_client_common::weapon_preview::explicit_action(action) {
                                        let mut record = tor_client_text::engine::narrate::Record::default();
                                        weapon_confirmation = tor_client_text::engine::turn::preview_weapon(&mut connection, &mut tor_client_text::engine::chronicle::Chronicler::default(), &mut record, action.clone()).await?;
                                        println!("{}", tor_client_text::engine::narrate::compose(&record));
                                        if weapon_confirmation.is_some() { println!("Use this exact weapon action? (yes/no)"); }
                                    } else {
                                        let request = connection.state.command_request(command);
                                        transact(&mut connection, request).await?;
                                    }
                                } else {
                                    let request = connection.state.command_request(command);
                                    transact(&mut connection, request).await?;
                                }
                            },
                            Err(error) => println!("{}", safe(&error)),
                        }
                        ready()?;
                    }
                }
            }
            _ = tokio::signal::ctrl_c() => break,
        }
    }
    connection.close().await?;
    println!("Goodbye.");
    Ok(())
}

fn ready() -> io::Result<()> {
    println!("Ready.");
    io::stdout().flush()
}

async fn open_overview(connection: &mut Connection) -> Result<(), Error> {
    use tor_client_common::advancement::{AdvancementInput, OpenOverview};
    let plan = match OpenOverview::new(&connection.state) {
        Ok(plan) => plan,
        Err(error) => {
            println!("{}", safe(&error));
            return Ok(());
        }
    };
    if !transact_observation_result(connection, plan.observation_request()).await? {
        println!("Observation was not confirmed. Open advancement again.");
        return Ok(());
    }
    if let Err(error) = plan.finish(&connection.state) {
        println!("{}", safe(&error));
        return Ok(());
    }
    match connection
        .advancement_pages
        .request(AdvancementInput::Overview, &connection.state)
    {
        Ok(Some(request)) => transact(connection, request).await?,
        Ok(None) => {}
        Err(error) => println!("{}", safe(&error)),
    }
    Ok(())
}

async fn transact(connection: &mut Connection, request: Request) -> Result<(), Error> {
    transact_observation_result(connection, request)
        .await
        .map(|_| ())
}

/// Return exact Observe completion without swallowing any presented messages.
async fn transact_observation_result(
    connection: &mut Connection,
    request: Request,
) -> Result<bool, Error> {
    if !connection.role().permits(&request) {
        println!("Spectator access is read-only.");
        return Ok(false);
    }
    let id = connection.request(request).await?;
    let mut pending = tor_client_common::PendingRequest::new(id.clone());
    let mut observed = false;
    timeout(Duration::from_secs(10), async {
        let mut admitted = None;
        let mut finished = false;
        loop {
            let message = connection.next().await?;
            present(connection, &message)?;
            observed |= connection.completed_observation_request(&id, &message);
            let recovered = connection.is_recovery_snapshot(&message);
            let complete = match pending.observe(connection, &message) {
                Some(tor_client_common::RequestCompletion::Reply(tor_client_common::ConfirmedReply::Receipt(
                    receipt @ RequestReceipt::Admitted { phase: IntentionPhase::Queued, .. }
                ))) => {
                    if admitted.is_none() {
                        admitted = tor_client_text::admission::AdmissionBoundary::new(receipt);
                    }
                    // A fresh snapshot restores presentation, not a terminal
                    // gameplay outcome. The confirmed admission remains known.
                    recovered
                },
                Some(tor_client_common::RequestCompletion::Reply(_)) => true,
                Some(tor_client_common::RequestCompletion::Unknown) => {
                    println!("State resynchronized; request outcome may be unknown. Inspect history before retrying.");
                    true
                },
                None => false,
            };
            let executed = admitted.as_mut().is_some_and(|boundary| boundary.observe(&message));
            finished |= complete || executed;
            // Causal completion can precede its demanded picture. Keep reading
            // through the existing Observe pump before accepting another script
            // command that parses or describes inventory, targets, or position.
            // The completed receipt remains latched while that picture arrives.
            if finished && connection.state.observation_current() {
                return Ok::<(), Error>(());
            }
        }
    }).await.map_err(|_| "Server response timed out; command outcome may be unknown. Reconnect and inspect history before retrying.")??;
    Ok(observed)
}

fn present(connection: &Connection, message: &ServerMessage) -> Result<(), Error> {
    match message {
        ServerMessage::Update { update } => match &update.body {
            UpdateBody::Readiness { .. } | UpdateBody::Travel { .. } => {}
            UpdateBody::Intention {
                failure: Some(reason),
                ..
            } => println!("{}", reason.message()),
            UpdateBody::Intention { status, .. } => println!("Action: {:?}.", status.phase),
            UpdateBody::Outcome { .. } => {
                for line in connection.state.narration_lines() {
                    println!("{}", line.text);
                }
            }
            UpdateBody::Observation { .. } | UpdateBody::ObservationDelta { .. } => {
                println!("{}", describe(connection.state.state()));
                if let Some(prompt) = tor_client_common::items::identification_prompt(
                    &connection.state.state().observation,
                ) {
                    println!("{prompt}");
                }
            }
            UpdateBody::Annotation { entry } => println!("{}", history(entry)),
            UpdateBody::Control { has_control } => println!(
                "Control: {}.",
                if *has_control { "yours" } else { "observing" }
            ),
        },
        ServerMessage::Snapshot { request_id, .. } => {
            println!("{}", describe(connection.state.state()));
            println!("{}", inventory(connection.state.state()));
            println!("Branch: {}", safe(&connection.state.branch().0));
            if request_id.is_empty() {
                if let Some(entry) = connection
                    .state
                    .history()
                    .last()
                    .filter(|entry| matches!(entry.content, HistoryContent::Wizard { .. }))
                {
                    println!("{}", history(entry));
                }
            }
        }
        ServerMessage::History { page, .. } => {
            if page.entries.is_empty() {
                println!("History: empty.");
            }
            for entry in &page.entries {
                println!("{}", history(entry));
            }
            if let Some(before) = &page.older_before {
                println!("Older entries: history {}", safe(&before.0));
            }
        }
        ServerMessage::WizardReport { report, .. } => {
            println!("{}", safe(&report.title));
            for line in &report.lines {
                println!("{}", safe(line));
            }
        }
        ServerMessage::CreatureCatalog { page, .. } => {
            for line in tor_client_common::creature_catalog::lines(page)? {
                println!("{line}");
            }
        }
        ServerMessage::CombatDiagnostics { report, .. } => {
            for line in tor_client_common::combat_diagnostics::lines(report)? {
                println!("{line}");
            }
        }
        ServerMessage::CreatureStrikePage { .. } => {
            if let Some(rows) = connection.inspection_pages.lines() {
                for line in rows {
                    println!("{line}");
                }
            } else {
                println!(
                    "Strike detail was not requested or is stale. Reopen the creature inspection."
                );
            }
        }
        ServerMessage::AdvancementPage { .. } => {
            for line in connection.advancement_pages.lines() {
                println!("{}", safe(&line));
            }
        }
        ServerMessage::CreatureInspection { report, .. } => {
            for line in tor_client_common::inspection::lines(report)? {
                println!("{line}");
            }
        }
        ServerMessage::ProjectileChoices { .. } | ServerMessage::AbilityWeaponPreview { .. } => {} // Only the matching preview gate presents terms.
        ServerMessage::AttachmentUpload { .. }
        | ServerMessage::AttachmentData { .. }
        | ServerMessage::Palette { .. }
        | ServerMessage::Waiting { .. }
        | ServerMessage::MapPage { .. }
        | ServerMessage::RogueReport { .. }
        | ServerMessage::CommandReceipt { .. }
        | ServerMessage::SavedMappings { .. }
        | ServerMessage::ChartPage { .. }
        | ServerMessage::Discoveries { .. } => {}
        ServerMessage::Error { code, message, .. } => {
            println!("Server error {code:?}: {}", safe(message))
        }
        ServerMessage::Ack {
            receipt: RequestReceipt::Admitted { phase, .. },
            ..
        } => println!("Action: {phase:?}."),
        ServerMessage::Ack {
            receipt: RequestReceipt::Immediate { .. },
            ..
        } => println!("Done."),
        ServerMessage::Welcome { .. } => {}
        ServerMessage::SnapshotPart { .. } => {
            return Err("Unexpected unassembled snapshot part".into())
        }
    }
    if matches!(message, ServerMessage::Snapshot { .. })
        || matches!(message,
        ServerMessage::Update { update } if matches!(&update.body,
            UpdateBody::Observation { .. } | UpdateBody::ObservationDelta { .. }))
    {
        output::presented(connection);
    }
    Ok(())
}
