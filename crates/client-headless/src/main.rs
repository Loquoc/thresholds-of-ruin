//! JSON-lines frontend for scripted play and disclosed-state acceptance tests.
use serde::Deserialize;
use std::{
    io::{self, BufRead, Write},
    net::SocketAddr,
    time::Duration,
};
use tokio::{sync::mpsc, time::timeout};
use tor_client_common::Connection;
use tor_protocol::*;

type Error = Box<dyn std::error::Error + Send + Sync>;

/// Presentation-only projection; the shared client always retains full memory.
#[derive(Default)]
struct DiagnosticOutput {
    omit_memory: bool,
    compact_background: bool,
    /// Print `state` and `memory` on every frame, not only when they changed.
    full_state: bool,
    printed: std::cell::RefCell<Printed>,
}

/// What earlier frames already printed, so unchanged `state` and `memory`
/// can be marked instead of printed again.
#[derive(Default)]
struct Printed {
    /// The picture last printed as `state`. The client replaces its picture
    /// rather than editing it, so pointer identity means unchanged.
    state: Option<std::sync::Arc<StateView>>,
    /// The picture current when `memory` was last printed.
    memory: Option<std::sync::Arc<StateView>>,
    /// A map page may have changed memory since it was last printed.
    map_since_memory: bool,
}

impl DiagnosticOutput {
    fn project(
        &self,
        mut fields: serde_json::Value,
        state: &tor_client_common::ClientState,
        derive: impl FnOnce(&mut serde_json::Value),
    ) -> serde_json::Value {
        let mut printed = self.printed.borrow_mut();
        // Memory changes only with the picture or an accepted map page.
        if fields["message"]["type"] == "map_page" {
            printed.map_since_memory = true;
        }
        // Background transport is still emitted verbatim. Only the repeated
        // derived snapshot is omitted, and the absence is explicit. Every
        // observation/lifecycle update, ready result and error stays complete.
        // The raw ACK still exposes the receipt; this output path does not
        // repeat derived fields for it.
        if self.compact_background
            && fields["type"] != "ready"
            && fields["error"].is_null()
            && matches!(
                fields["message"]["type"].as_str(),
                Some("map_page" | "palette" | "waiting" | "ack")
            )
        {
            return serde_json::json!({
                "type": fields["type"],
                "message": fields["message"],
                "error": fields["error"],
                "map_hydration": state.map_hydration(),
                "state_omitted": true,
            });
        }
        // Keep full-state construction behind the same eligibility decision
        // as the compact envelope, including advancement display formatting.
        derive(&mut fields);
        // Ready frames are complete; other frames print `state` and `memory`
        // only when they differ from what was last printed.
        let complete = self.full_state || fields["type"] == "ready";
        let picture = state.picture();
        let same = |printed: &Option<std::sync::Arc<StateView>>| {
            printed
                .as_ref()
                .is_some_and(|printed| std::sync::Arc::ptr_eq(printed, &picture))
        };
        if complete || !same(&printed.state) {
            fields["state"] = serde_json::json!(*picture);
            printed.state = Some(picture.clone());
        } else {
            fields["state_unchanged"] = serde_json::json!(true);
        }
        // This is the last admitted observation boundary, not the possibly
        // later readiness/control cursor printed alongside it. Chart queries
        // must echo this exact common-client authority.
        fields["observation_base"] = serde_json::json!(state.observation_base());
        if !self.omit_memory {
            if complete || printed.map_since_memory || !same(&printed.memory) {
                fields["memory"] = diagnostic_memory(state);
                printed.memory = Some(picture.clone());
                printed.map_since_memory = false;
            } else {
                fields["memory_unchanged"] = serde_json::json!(true);
            }
        }
        fields["map_hydration"] = serde_json::json!(state.map_hydration());
        fields
    }
}

fn diagnostic_memory(state: &tor_client_common::ClientState) -> serde_json::Value {
    let cells: Vec<_> = state
        .memory()
        .map(|cell| {
            let mut value = serde_json::json!(cell);
            // Preserve the harmless diagnostic item wrapper, without stale targets
            // or affordances. The item's position is its owning cell's last sighting.
            value["ground_items"] = serde_json::json!(cell
                .ground_items
                .iter()
                .map(|item| serde_json::json!({"item":item,"position":cell.position}))
                .collect::<Vec<_>>());
            value
        })
        .collect();
    serde_json::json!(cells)
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Input {
    /// The same preview/confirm navigation used by the ordinary Text/ASCII UI.
    Advancement {
        command: String,
    },
    ResumeIntention {},
    /// An omitted or null step cancels in place; a direction requests atomic escape.
    CancelIntention {
        step: Option<Direction>,
    },
    Act {
        action: Action,
    },
    /// A developer command, in the text client's `wizard` form; the current
    /// branch and revision are supplied, as for `act`.
    Wizard {
        command: String,
    },
    Request {
        request: Request,
    },
    Inspect,
    Quit,
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        // JSON escaping keeps diagnostics safe even for malformed remote text.
        eprintln!(
            "{}",
            serde_json::json!({"type":"fatal", "error":error.to_string()})
        );
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Error> {
    let mut address: SocketAddr = "127.0.0.1:4000".parse()?;
    let mut actor = ActorId(1);
    let mut observe = false;
    let mut options = DiagnosticOutput::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("tor-client-headless [--connect 127.0.0.1:4000] [--actor 1] [--observe] [--omit-memory] [--compact-background] [--full-state]\nSet TOR_SERVER_TOKEN. Send JSON lines: advancement, act, resume_intention, cancel_intention, wizard, request, inspect, quit. cancel_intention accepts an optional step direction after a completed strike.\n--omit-memory omits only accumulated memory from diagnostic JSON; current observations and client state are unchanged.\n--compact-background retains raw map/palette/waiting messages but omits their repeated derived state; ready, updates and errors stay complete.\nBy default state and memory are printed on ready frames and when they change; other frames mark them state_unchanged/memory_unchanged. --full-state prints them on every frame.\nSee docs/reference/headless.md for the input and output contract.");
                return Ok(());
            }
            "--connect" => address = args.next().ok_or("Missing --connect address")?.parse()?,
            "--actor" => actor = ActorId(args.next().ok_or("Missing --actor ID")?.parse()?),
            "--observe" => observe = true,
            "--omit-memory" => options.omit_memory = true,
            "--compact-background" => options.compact_background = true,
            "--full-state" => options.full_state = true,
            _ => return Err("Unknown command-line option".into()),
        }
    }
    let output = &options;
    let token = std::env::var("TOR_SERVER_TOKEN")
        .map_err(|_| "Set TOR_SERVER_TOKEN before starting the client")?;
    let mut connection = Connection::connect(address, token, actor, "headless").await?;
    let error = if connection.role() != AccessRole::Spectator && !observe {
        transact(&mut connection, Request::AcquireControl, output).await?
    } else {
        None
    };
    emit(&connection, "ready", None, error.as_deref(), output)?;

    let (tx, mut rx) = mpsc::channel(16);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let failed = line.is_err();
            if tx.blocking_send(line).is_err() || failed {
                break;
            }
        }
    });
    loop {
        tokio::select! {
            biased;
            ready = tor_client_common::server_before_local(connection.next(), rx.recv()) => {
                match ready {
                    tor_client_common::FirstReady::Server(message) => {
                        emit(&connection, "update", Some(&message?), None, output)?;
                    }
                    tor_client_common::FirstReady::Local(line) => {
                        let Some(line) = line else { break; };
                        let line = line?;
                        let input = serde_json::from_str::<Input>(&line);
                        if !connection.is_synchronized() && !matches!(input, Ok(Input::Quit | Input::Inspect)) {
                            emit(&connection, "ready", None, Some("Resynchronizing; input was not sent"), output)?;
                            continue;
                        }
                        let result = match input {
                            Ok(Input::Quit) => break,
                            Ok(Input::Inspect) => None,
                            Ok(Input::Advancement { command }) => {
                                match tor_client_common::advancement::parse(&command) {
                                    Ok(tor_client_common::advancement::AdvancementInput::Overview) => open_overview(&mut connection, output).await?,
                                    Ok(input) => match connection.advancement_pages.request(input, &connection.state) {
                                        Ok(Some(request)) => transact(&mut connection, request, output).await?,
                                        Ok(None) => None,
                                        Err(error) => Some(error),
                                    },
                                    Err(error) => Some(error),
                                }
                            }
                            Ok(Input::ResumeIntention {}) => change_intention(&mut connection, true, None, output).await?,
                            Ok(Input::CancelIntention { step }) => change_intention(&mut connection, false, step, output).await?,
                            Ok(Input::Act { action }) => {
                                if connection.role() == AccessRole::Spectator {
                                    Some("Spectator access is read-only".into())
                                } else if !connection.state.has_control() {
                                    Some("Actor control is required".into())
                                } else if !connection.state.can_admit_intention() {
                                    Some("The server is not accepting another action".into())
                                } else {
                                    let request = connection.state.command_request(Command::Act {
                                        action,
                                    });
                                    transact(&mut connection, request, output).await?
                                }
                            }
                            Ok(Input::Wizard { command }) => {
                                // A developer command must not run into StaleRevision if an
                                // autonomous actor moved between observation delivery and
                                // applying it. Rats and travel can move the revision
                                // between this client's last look and the packet
                                // arriving, so resubmit that same unapplied operation
                                // at the revision the rejection disclosed.
                                let mut result = None;
                                for _ in 0..32 {
                                    let request = connection.state.command_request(Command::Wizard {
                                        expected_revision: connection.state.state().revision,
                                        operation: command.clone(),
                                    });
                                    result = transact(&mut connection, request, output).await?;
                                    if !wizard_still_unapplied(result.as_deref()) {
                                        break;
                                    }
                                }
                                result
                            }
                            Ok(Input::Request { request }) => transact(&mut connection, request, output).await?,
                            Err(_) => Some(
                                "Invalid input; expected a JSON advancement, act, resume_intention, cancel_intention, wizard, request, inspect or quit"
                                    .into(),
                            ),
                        };
                        emit(&connection, "ready", None, result.as_deref(), output)?;
                    }
                }
            }
            _ = tokio::signal::ctrl_c() => break,
        }
    }
    connection.close().await?;
    Ok(())
}

async fn change_intention(
    connection: &mut Connection,
    resume: bool,
    step: Option<Direction>,
    output: &DiagnosticOutput,
) -> Result<Option<String>, Error> {
    if connection.role() == AccessRole::Spectator {
        return Ok(Some("Spectator access is read-only".into()));
    }
    if !connection.state.has_control() {
        return Ok(Some("Actor control is required".into()));
    }
    let request = if resume {
        connection.state.resume_intention_request()
    } else if let Some(step) = step {
        connection.state.cancel_intention_with_step_request(step)
    } else {
        connection.state.cancel_intention_request()
    };
    if let Some(request) = request {
        transact(connection, request, output).await
    } else {
        Ok(Some(
            if resume {
                "No suspended action to resume"
            } else if step.is_some() {
                "Escape requires a completed strike and cancellation permission"
            } else {
                "No queued action to cancel"
            }
            .into(),
        ))
    }
}

/// True only when the wizard operation was rejected and not applied.
/// A committed rewind, or any other error, must not be sent again.
fn wizard_still_unapplied(error: Option<&str>) -> bool {
    error.is_some_and(|error| error.starts_with("StaleRevision"))
}

async fn open_overview(
    connection: &mut Connection,
    output: &DiagnosticOutput,
) -> Result<Option<String>, Error> {
    use tor_client_common::advancement::{AdvancementInput, OpenOverview};
    let plan = match OpenOverview::new(&connection.state) {
        Ok(plan) => plan,
        Err(error) => return Ok(Some(error)),
    };
    if let Some(error) = transact(connection, plan.observation_request(), output).await? {
        return Ok(Some(error));
    }
    if let Err(error) = plan.finish(&connection.state) {
        return Ok(Some(error));
    }
    match connection
        .advancement_pages
        .request(AdvancementInput::Overview, &connection.state)
    {
        Ok(Some(request)) => transact(connection, request, output).await,
        Ok(None) => Ok(None),
        Err(error) => Ok(Some(error)),
    }
}

async fn transact(
    connection: &mut Connection,
    request: Request,
    output: &DiagnosticOutput,
) -> Result<Option<String>, Error> {
    if !connection.role().permits(&request) {
        return Ok(Some("Spectator access is read-only".into()));
    }
    let observing = matches!(request, Request::Observe);
    let id = connection.request(request).await?;
    let mut pending = tor_client_common::PendingRequest::new(id.clone());
    timeout(Duration::from_secs(10), async {
        loop {
            let message = connection.next().await?;
            emit(connection, "response", Some(&message), None, output)?;
            match pending.observe(connection, &message) {
                Some(tor_client_common::RequestCompletion::Reply(tor_client_common::ConfirmedReply::Rejected { code, message })) =>
                    return Ok(Some(format!("{code:?}: {message}"))),
                Some(tor_client_common::RequestCompletion::Reply(_)) => {
                    if observing && !connection.completed_observation_request(&id, &message) {
                        return Ok(Some("Observation was not confirmed. Open advancement again.".into()));
                    }
                    return Ok(None);
                },
                Some(tor_client_common::RequestCompletion::Unknown) => return Ok(Some(
                    "State resynchronized; request outcome may be unknown. Inspect history before retrying.".into())),
                None => {},
            }
        }
    }).await.map_err(|_| "Server response timed out; outcome may be unknown. Inspect history after reconnecting before retrying.")?
}

fn emit(
    connection: &Connection,
    kind: &str,
    message: Option<&ServerMessage>,
    error: Option<&str>,
    output: &DiagnosticOutput,
) -> Result<(), Error> {
    static TIMING: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let timing = *TIMING.get_or_init(|| std::env::var_os("TOR_TIMING_DIAGNOSTICS").is_some());
    let started = timing.then(std::time::Instant::now);
    let fields = serde_json::json!({"type": kind, "message": message, "error": error});
    let output = output.project(fields, &connection.state, |fields| {
        fields["advancement"] = serde_json::json!(connection
            .advancement_pages
            .display(&connection.state.state().observation));
        fields["advancement_page"] = serde_json::json!(connection.advancement_pages.page());
        fields["synchronized"] = serde_json::json!(connection.is_synchronized());
        fields["role"] = serde_json::json!(connection.role());
        fields["capabilities"] = serde_json::json!(connection.capabilities());
        fields["branch"] = serde_json::json!(connection.state.branch());
        fields["cursor"] = serde_json::json!(connection.state.cursor());
        fields["has_control"] = serde_json::json!(connection.state.has_control());
        fields["readiness"] = serde_json::json!(connection.state.readiness());
        let outcome = matches!(message, Some(ServerMessage::Update { update }) if matches!(update.body, UpdateBody::Outcome { .. }));
        fields["narration"] = serde_json::json!(if outcome {
            connection.state.narration()
        } else { &[] });
        fields["user_messages"] = serde_json::json!(if outcome {
            tor_client_common::narration::user_messages(connection.state.narration_lines())
        } else { Vec::new() });
        fields["perceived"] = serde_json::json!(if outcome {
            tor_client_common::narration::perceptions(connection.state.narration_lines())
        } else { Vec::new() });
        fields["input_context"] = serde_json::json!(connection.state.input_context());
        fields["history"] = serde_json::json!(connection.state.history());
        fields["travel"] = serde_json::json!(connection.state.travel());
        fields["intentions"] = serde_json::json!(connection.state.intentions());
        fields["palette"] = serde_json::json!(&connection.palette);
    });
    // Serialize the complete JSON line before writing to a redirected pipe.
    // Large actor updates otherwise issue many small writes on the network loop.
    let mut line = serde_json::to_vec(&output)?;
    line.push(b'\n');
    let mut stdout = io::stdout().lock();
    stdout.write_all(&line)?;
    stdout.flush()?;
    drop(stdout);
    if let Some(started) = started {
        let request_id = match message {
            Some(ServerMessage::Ack { request_id, .. }) => Some(request_id),
            _ => None,
        };
        eprintln!(
            "{}",
            serde_json::json!({"timing_version":1,"event":"headless_report",
            "kind":kind,"request_id":request_id,"duration_ms":started.elapsed().as_secs_f64()*1000.,
            "unix_ns":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()})
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    fn diagnostic_state(remembered_cells: i32) -> tor_client_common::ClientState {
        let mut observation = tor_client_common::test_support::observation();
        observation.visible_cells = (0..remembered_cells)
            .map(|x| CellView {
                object_presentation: None,
                lit: true,
                key: format!("disclosed-{x}"),
                position: Position { x, y: 0, z: 0 },
                wall: false,
                stairs_up: false,
                stairs_down: false,
                place_hint: false,
                style: None,
                visible_faces: 0,
                face_overrides: Vec::new(),
                trap: None,
                door: None,
                material: "stone".into(),
                asset: None,
            })
            .collect();
        let snapshot: Snapshot = serde_json::from_value(serde_json::json!({
            "actor":"1", "branch":"first", "cursor":{"sequence":"0","tick":"0"},
            "context":{"stream":"3b7523b8-893a-4ea9-8b09-0a3887a7e6a1","epoch":"0"},
            "readiness":{"revision":"0","admission":false,"resume":[],"cancel":[]},
            "state":{"snapshot":"fixture-snapshot","wizard_game":false,"revision":"0","observation":observation},
            "has_control":false, "intentions":[], "travel":null,
            "history":{"entries":[],"older_before":null}
        }))
        .unwrap();
        let mut state = tor_client_common::ClientState::from_snapshot(snapshot).unwrap();
        let mut current = state.reset_snapshot().unwrap();
        current.context.epoch += 1;
        std::sync::Arc::make_mut(&mut current.state)
            .observation
            .visible_cells
            .truncate(1);
        state.replace_snapshot(current).unwrap();
        state
    }

    fn retained_diagnostic_fields(state: &tor_client_common::ClientState) -> serde_json::Value {
        serde_json::json!({
            "type":"response", "state":state.state(), "branch":state.branch(),
            "cursor":state.cursor(), "readiness":state.readiness(),
            "observation_base":state.observation_base(),
            "input_context":state.input_context(), "history":state.history(),
            "intentions":state.intentions(), "travel":state.travel(),
            "has_control":state.has_control(), "role":"player", "synchronized":true,
            "advancement":["Retained owner display"], "advancement_page":{"total":1},
            "capabilities":ServerCapabilities::new(MAX_RESPONSE_BYTES as u32, 8),
            "palette":tor_client_common::Palette::default(),
            "message":{"fixture":{"memory":"Retain nested fields too"}}, "error":null
        })
    }

    #[test]
    fn ready_observation_base_does_not_follow_a_readiness_only_cursor() {
        let mut state = diagnostic_state(1);
        let base = state.observation_base();
        let mut readiness = state.readiness().clone();
        readiness.revision += 1;
        let mut cursor = state.cursor();
        cursor.sequence += 1;
        state
            .apply(StreamUpdate {
                context: state.context().clone(),
                actor: state.actor(),
                branch: state.branch().clone(),
                cursor,
                body: UpdateBody::Readiness { readiness },
            })
            .unwrap();
        assert_eq!(state.observation_base(), base);
        assert_ne!(state.cursor(), base.cursor);
        for compact_background in [false, true] {
            let mut fields = retained_diagnostic_fields(&state);
            fields["type"] = "ready".into();
            fields["observation_base"] = serde_json::Value::Null;
            let actual = DiagnosticOutput {
                omit_memory: false,
                compact_background,
                ..Default::default()
            }
            .project(fields, &state, |_| {});
            assert_eq!(
                actual["observation_base"],
                serde_json::to_value(&base).unwrap()
            );
            assert_eq!(actual["cursor"], serde_json::to_value(cursor).unwrap());
        }
    }

    #[test]
    fn compact_background_keeps_raw_messages_and_marks_omitted_derived_state() {
        let state = diagnostic_state(512);
        let before = state.clone();
        for message in [
            serde_json::json!({"type":"map_page", "request_id":"map-test", "page":{"cells":[{"key":"known", "description":"raw map payload"}]}}),
            serde_json::json!({"type":"palette", "assets":["raw-asset"]}),
            serde_json::json!({"type":"waiting", "on":"others"}),
            serde_json::json!({"type":"ack", "request_id":"admitted-action", "receipt":{
                "type":"admitted", "actor":"1", "branch":"first", "intention":"7",
                "entry_id":"entry-7", "phase":"queued"}}),
        ] {
            let mut fields = retained_diagnostic_fields(&state);
            fields["message"] = message.clone();
            let full = DiagnosticOutput::default().project(fields.clone(), &state, |_| {});
            let compact = DiagnosticOutput {
                compact_background: true,
                ..Default::default()
            }
            .project(fields, &state, |_| {});
            assert_eq!(compact["message"], message);
            assert_eq!(compact["type"], full["type"]);
            assert_eq!(compact["error"], full["error"]);
            assert_eq!(compact["map_hydration"], full["map_hydration"]);
            assert_eq!(compact["state_omitted"], true);
            assert!(compact.get("state").is_none());
            assert!(compact.get("history").is_none());
            assert!(
                serde_json::to_vec(&compact).unwrap().len() * 2
                    < serde_json::to_vec(&full).unwrap().len()
            );
        }
        assert_eq!(state, before);
    }

    #[test]
    fn compact_background_preserves_ready_observations_and_every_error_in_full() {
        let state = diagnostic_state(512);
        for kind in ["ready", "response", "update"] {
            for message in [
                serde_json::json!({"type":"snapshot"}),
                serde_json::json!({"type":"update", "update":{"body":{"type":"observation"}}}),
                serde_json::json!({"type":"update", "update":{"body":{"type":"intention"}}}),
                serde_json::json!({"type":"error", "request_id":"map-expired", "code":"stale_context", "message":"raw error"}),
            ] {
                let mut fields = retained_diagnostic_fields(&state);
                fields["type"] = kind.into();
                fields["message"] = message;
                let full = DiagnosticOutput::default().project(fields.clone(), &state, |_| {});
                let compact = DiagnosticOutput {
                    compact_background: true,
                    ..Default::default()
                }
                .project(fields, &state, |_| {});
                assert_eq!(compact, full);
            }
        }
        for (kind, message_type) in [
            ("ready", "map_page"),
            ("response", "map_page"),
            ("ready", "ack"),
            ("response", "ack"),
        ] {
            let mut fields = retained_diagnostic_fields(&state);
            fields["type"] = kind.into();
            fields["message"] = serde_json::json!({"type":message_type});
            if kind == "response" {
                fields["error"] = "local failure".into();
            }
            assert_eq!(
                DiagnosticOutput {
                    compact_background: true,
                    ..Default::default()
                }
                .project(fields.clone(), &state, |_| {}),
                DiagnosticOutput::default().project(fields, &state, |_| {})
            );
        }
    }

    #[test]
    fn compact_background_skips_derived_construction_only_for_eligible_frames() {
        let state = diagnostic_state(2);
        for compact_background in [false, true] {
            for omit_memory in [false, true] {
                for kind in ["ready", "response", "update"] {
                    for error in [None, Some("local failure")] {
                        for message_type in [
                            "map_page", "palette", "waiting", "ack", "snapshot", "update", "error",
                            "none",
                        ] {
                            let message = if message_type == "none" {
                                serde_json::Value::Null
                            } else {
                                serde_json::json!({"type":message_type,"payload":"raw"})
                            };
                            let fields =
                                serde_json::json!({"type":kind,"message":message,"error":error});
                            let mut calls = 0;
                            let actual = DiagnosticOutput {
                                omit_memory,
                                compact_background,
                                ..Default::default()
                            }
                            .project(fields, &state, |fields| {
                                calls += 1;
                                fields["derived_witness"] = "constructed".into();
                            });
                            let compact = compact_background
                                && kind != "ready"
                                && error.is_none()
                                && ["map_page", "palette", "waiting", "ack"]
                                    .contains(&message_type);
                            assert_eq!(calls, usize::from(!compact), "{kind} {error:?} {message_type} compact={compact_background} omit_memory={omit_memory}");
                            assert_eq!(actual["message"], message);
                            assert_eq!(actual["type"], kind);
                            assert_eq!(actual["error"], serde_json::json!(error));
                            assert_eq!(
                                actual["map_hydration"],
                                serde_json::json!(state.map_hydration())
                            );
                            if compact {
                                assert!(actual.get("derived_witness").is_none());
                                assert_eq!(actual["state_omitted"], true);
                                assert_eq!(actual.as_object().unwrap().len(), 5);
                            } else {
                                assert_eq!(actual["derived_witness"], "constructed");
                                assert!(actual.get("state_omitted").is_none());
                                assert_eq!(actual.get("memory").is_none(), omit_memory);
                                assert_eq!(
                                    actual["observation_base"],
                                    serde_json::json!(state.observation_base())
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn default_output_prints_state_and_memory_only_when_they_change() {
        // Printing the whole state and memory with every outcome made headless
        // output hundreds of megabytes for a short journey.
        let state = diagnostic_state(8);
        let moved = diagnostic_state(8); // A distinct, newly applied picture.
        let frame = |kind: &str, message: serde_json::Value| serde_json::json!({"type": kind, "message": message, "error": null});
        let outcome =
            serde_json::json!({"type": "update", "update": {"body": {"type": "outcome"}}});
        let map_page = serde_json::json!({"type": "map_page"});
        let printed = |actual: &serde_json::Value, key: &str| {
            let unchanged = actual.get(format!("{key}_unchanged")).is_some();
            assert_ne!(
                actual.get(key).is_some(),
                unchanged,
                "{key} is printed or marked"
            );
            !unchanged
        };
        let output = DiagnosticOutput::default();
        let project = |kind, message: &serde_json::Value, state| {
            output.project(frame(kind, message.clone()), state, |_| {})
        };
        let first = project("update", &outcome, &state);
        assert!(printed(&first, "state") && printed(&first, "memory"));
        assert_eq!(first["state"], serde_json::json!(state.state()));
        let repeated = project("update", &outcome, &state);
        assert!(!printed(&repeated, "state") && !printed(&repeated, "memory"));
        assert_eq!(repeated["observation_base"], first["observation_base"]);
        let ready = project("ready", &serde_json::Value::Null, &state);
        assert!(
            printed(&ready, "state") && printed(&ready, "memory"),
            "ready is complete"
        );
        let page = project("update", &map_page, &state);
        assert!(!printed(&page, "state") && printed(&page, "memory"));
        let picture = project("update", &outcome, &moved);
        assert!(printed(&picture, "state") && printed(&picture, "memory"));

        // A compact map page prints no memory; the next full frame must.
        let compact = DiagnosticOutput {
            compact_background: true,
            ..Default::default()
        };
        compact.project(frame("update", outcome.clone()), &state, |_| {});
        compact.project(frame("update", map_page.clone()), &state, |_| {});
        let after = compact.project(frame("update", outcome.clone()), &state, |_| {});
        assert!(!printed(&after, "state") && printed(&after, "memory"));

        let full = DiagnosticOutput {
            full_state: true,
            ..Default::default()
        };
        for _ in 0..2 {
            let actual = full.project(frame("update", outcome.clone()), &state, |_| {});
            assert!(printed(&actual, "state") && printed(&actual, "memory"));
        }
    }

    #[test]
    fn creature_catalog_reply_is_preserved_by_both_headless_projection_modes() {
        let state = diagnostic_state(2);
        let message: ServerMessage = serde_json::from_value(serde_json::json!({
            "type":"creature_catalog", "context":state.reply_context(), "request_id":"catalog",
            "page":{"depth":null,"entries":[{"selector":"fixture:imp","name":"Imp","details":"Authored base"}],"next":null}
        })).unwrap();
        let fields = serde_json::json!({"type":"response", "message":message});
        for omit_memory in [false, true] {
            let result = DiagnosticOutput {
                omit_memory,
                ..Default::default()
            }
            .project(fields.clone(), &state, |_| {});
            assert_eq!(result["message"], fields["message"]);
            assert_eq!(result["message"]["request_id"], "catalog");
        }
    }

    #[test]
    fn diagnostic_projection_preserves_default_fields_and_accumulated_client_memory() {
        let state = diagnostic_state(512);
        let before = state.clone();
        let retained = retained_diagnostic_fields(&state);
        let full = DiagnosticOutput::default().project(retained.clone(), &state, |_| {});
        let projected = DiagnosticOutput {
            omit_memory: true,
            ..Default::default()
        }
        .project(retained.clone(), &state, |_| {});
        let memory = diagnostic_memory(&state);
        let mut expected_full = retained.clone();
        expected_full["memory"] = memory;
        expected_full["map_hydration"] = serde_json::json!(state.map_hydration());
        assert_eq!(full, expected_full);
        let mut expected_projected = retained.clone();
        expected_projected["map_hydration"] = serde_json::json!(state.map_hydration());
        assert_eq!(projected, expected_projected);
        assert_eq!(full["memory"].as_array().unwrap().len(), 512);
        assert_eq!(
            projected["state"]["observation"]["visible_cells"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(state, before, "Projection must not change any client state");
        assert_eq!(
            DiagnosticOutput::default().project(retained, &state, |_| {}),
            full,
            "A projected report must not discard future full-memory output"
        );
    }

    #[test]
    fn diagnostic_projection_serialized_bytes_exclude_only_accumulated_memory() {
        let mut projected_sizes = Vec::new();
        let mut full_sizes = Vec::new();
        for remembered_cells in [1, 512] {
            let state = diagnostic_state(remembered_cells);
            let retained = retained_diagnostic_fields(&state);
            let full = DiagnosticOutput::default().project(retained.clone(), &state, |_| {});
            let projected = DiagnosticOutput {
                omit_memory: true,
                ..Default::default()
            }
            .project(retained, &state, |_| {});
            let full_bytes = serde_json::to_vec(&full).unwrap();
            let projected_bytes = serde_json::to_vec(&projected).unwrap();
            assert_eq!(
                full_bytes.len() - projected_bytes.len(),
                serde_json::to_vec(&full["memory"]).unwrap().len() + b",\"memory\":".len()
            );
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&projected_bytes).unwrap(),
                projected
            );
            full_sizes.push(full_bytes.len());
            projected_sizes.push(projected_bytes.len());
        }
        assert!(full_sizes[1] > full_sizes[0] * 2);
        assert_eq!(projected_sizes[0], projected_sizes[1]);
    }

    #[test]
    fn ordered_strikes_headless_cancel_accepts_only_a_typed_optional_escape_step() {
        for value in [
            serde_json::json!({"type":"cancel_intention"}),
            serde_json::json!({"type":"cancel_intention","step":null}),
            serde_json::json!({"type":"cancel_intention","step":"west"}),
        ] {
            assert!(
                serde_json::from_value::<super::Input>(value.clone()).is_ok(),
                "{value}"
            );
        }
        for value in [
            serde_json::json!({"type":"cancel_intention","step":"nowhere"}),
            serde_json::json!({"type":"cancel_intention","step":"west","intention":"forged"}),
            serde_json::json!({"type":"resume_intention","step":"west"}),
        ] {
            assert!(serde_json::from_value::<super::Input>(value).is_err());
        }
    }

    #[test]
    fn intention_inputs_do_not_accept_forged_actor_or_identity_fields() {
        for kind in ["resume_intention", "cancel_intention"] {
            assert!(
                serde_json::from_value::<super::Input>(serde_json::json!({"type":kind})).is_ok()
            );
            for field in ["actor", "intention", "branch"] {
                let mut forged = serde_json::json!({"type":kind});
                forged[field] = serde_json::json!("forged");
                assert!(serde_json::from_value::<super::Input>(forged).is_err());
            }
        }
    }
    use super::*;

    #[test]
    fn ordinary_advancement_input_carries_only_navigation_not_forged_authority() {
        let input: Input =
            serde_json::from_str(r#"{"type":"advancement","command":"remove 1 1"}"#).unwrap();
        assert!(matches!(input, Input::Advancement { command } if command == "remove 1 1"));
        for extra in ["actor", "basis", "price", "refund", "wizard"] {
            let mut value = serde_json::json!({"type":"advancement","command":"confirm"});
            value[extra] = serde_json::json!("forged");
            assert!(serde_json::from_value::<Input>(value).is_err());
        }
    }

    #[test]
    fn a_rejected_wizard_command_is_unapplied_and_other_results_are_final() {
        assert!(wizard_still_unapplied(Some(
            "StaleRevision: Refresh before a wizard operation"
        )));
        assert!(!wizard_still_unapplied(None));
        assert!(!wizard_still_unapplied(Some(
            "NotController: Acquire control before acting"
        )));
        assert!(!wizard_still_unapplied(Some(
            "InvalidAction: Unknown wizard operation"
        )));
    }

    #[test]
    fn wizard_input_carries_a_developer_command() {
        let input: Input =
            serde_json::from_str(r#"{"type":"wizard","command":"rewind initial"}"#).unwrap();
        assert!(matches!(input, Input::Wizard { command } if command == "rewind initial"));
        assert!(serde_json::from_str::<Input>(r#"{"type":"wizard"}"#).is_err());
        assert!(
            serde_json::from_str::<Input>(r#"{"type":"wizard","command":"x","extra":1}"#).is_err()
        );
    }
}

#[cfg(test)]
mod magic_item_tests {
    use super::*;
    #[test]
    fn ordinary_json_lines_preserve_read_zap_and_bound_identification() {
        let item = ItemTarget::from_digest([74; 32]);
        for value in [
            serde_json::json!({"type":"read","item":item}),
            serde_json::json!({"type":"zap","item":item,"aim":{"kind":"direction","direction":"north"}}),
            serde_json::json!({"type":"identify","choice":"paid-choice","item":item}),
            serde_json::json!({"type":"identify","choice":"paid-choice","item":null}),
        ] {
            let input: Input =
                serde_json::from_value(serde_json::json!({"type":"act","action":value})).unwrap();
            let Input::Act { action } = input else {
                panic!("ordinary action expected");
            };
            assert_eq!(serde_json::to_value(action).unwrap(), value);
        }
        assert!(serde_json::from_value::<Input>(
            serde_json::json!({"type":"act","action":{"type":"identify","choice":"paid-choice"}})
        )
        .is_err());
        assert!(serde_json::from_value::<Input>(serde_json::json!({"type":"act","action":{"type":"zap","item":item,"direction":"north","charges":10}})).is_err());
    }
}
