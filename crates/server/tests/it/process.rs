use super::websocket::assert_picture_payload;
use crate::wire_client::WireClient;
use futures_util::{SinkExt, StreamExt};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command as ProcessCommand, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use tokio::time::timeout;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tor_protocol::*;

struct ChildGuard(Child);

#[test]
fn performance_region_cli_documents_bounds_and_rejects_invalid_counts() {
    let help = ProcessCommand::new(env!("CARGO_BIN_EXE_tor-server"))
        .arg("--help")
        .output()
        .unwrap();
    let text = String::from_utf8(help.stdout).unwrap();
    assert!(text.contains("--regions") && text.contains("1..=256") && text.contains("--actors"));
    for regions in ["0", "257"] {
        let output = ProcessCommand::new(env!("CARGO_BIN_EXE_tor-server"))
            .args(["--regions", regions])
            .env_remove("TOR_WIZARD_TOKEN")
            .env("TOR_SERVER_TOKEN", "performance-cli-test-token")
            .output()
            .unwrap();
        assert!(!output.status.success());
    }
}
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn launch(path: &Path) -> (ChildGuard, String) {
    let scenario = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/two-room");
    launch_with_scenario(path, Some(&scenario), &[])
}

fn launch_with_scenario(
    path: &Path,
    scenario: Option<&Path>,
    options: &[&str],
) -> (ChildGuard, String) {
    let mut command = ProcessCommand::new(env!("CARGO_BIN_EXE_tor-server"));
    command
        .args(["--listen", "127.0.0.1:0", "--seed", "42", "--save"])
        .arg(path)
        .args(options);
    if let Some(scenario) = scenario {
        command.arg("--scenario").arg(scenario);
    }
    let mut child = ChildGuard(
        command
            .env_remove("TOR_SPECTATOR_TOKEN")
            .env("TOR_SERVER_TOKEN", "process-test-token-not-a-real-secret")
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let stdout = child.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let result = BufReader::new(stdout).read_line(&mut line).map(|_| line);
        let _ = tx.send(result);
    });
    let ready = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("server ready deadline")
        .unwrap();
    assert!(!ready.contains("process-test-token"));
    let ready: serde_json::Value = serde_json::from_str(&ready).unwrap();
    let address = format!("ws://{}", ready["address"].as_str().unwrap());
    (child, address)
}

#[tokio::test]
async fn actual_server_connection_remains_usable_after_local_request_byte_rejection() {
    let dir = tempfile::tempdir().unwrap();
    let (_child, address) = launch(&dir.path().join("game.json"));
    let address = address.strip_prefix("ws://").unwrap().parse().unwrap();
    let mut client = tor_client_common::Connection::connect(
        address,
        "process-test-token-not-a-real-secret".into(),
        ActorId(1),
        "bounded-wire-test",
    )
    .await
    .unwrap();
    let before = client.state.state().clone();
    let request = client.state.command_request(Command::Annotate {
        anchor: Anchor::State {
            snapshot: before.snapshot.clone(),
        },
        text: "\\".repeat(MAX_REQUEST_BYTES),
        source: ClientSource::User,
        audience: Audience::Actor,
        category: AnnotationCategory::Note,
    });
    assert!(client.request(request).await.is_err());
    assert!(client.is_synchronized());
    let id = client.request(Request::Save).await.unwrap();
    loop {
        match client.next().await.unwrap() {
            ServerMessage::Ack { request_id, .. } if request_id == id => break,
            ServerMessage::Error { code, message, .. } => {
                panic!("connection must remain usable: {code:?}: {message}")
            }
            _ => {}
        }
    }
    let id = client.request(Request::Snapshot).await.unwrap();
    loop {
        if let ServerMessage::Snapshot { request_id, .. } = client.next().await.unwrap() {
            if request_id == id {
                break;
            }
        }
    }
    assert_picture_payload(client.state.state(), &before);
    assert!(client.state.history().is_empty());
    client.close().await.unwrap();
}

#[tokio::test]
async fn actual_server_retries_only_original_work_while_recovered_queue_disables_admission() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.json");
    let admitted = {
        let mut engine =
            tor_server::Engine::open(&path, tor_server::Scenario::two_room(42)).unwrap();
        let admitted = engine
            .command(
                "local",
                "test",
                ActorId(1),
                "original",
                &engine.branch().clone(),
                tor_server::journal::Command::AdmitIntention {
                    expected_boundary: 0,
                    action: tor_server::journal::Action::Wait,
                },
            )
            .unwrap();
        engine.flush().unwrap();
        admitted
    };
    let (_child, address) = launch(&path);
    let (socket, _) = connect_async(&address).await.unwrap();
    let mut client = WireClient::new(socket);
    client
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::Hello {
                protocol: PROTOCOL_VERSION,
                token: "process-test-token-not-a-real-secret".into(),
                frontend: "raw-admission-test".into(),
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    assert!(matches!(
        client.receive().await,
        Some(ServerMessage::Welcome { .. })
    ));
    client
        .request("attach", Request::Attach { actor: ActorId(1) })
        .await;
    let before = loop {
        if let ServerMessage::Snapshot { snapshot, .. } = client.receive().await.unwrap() {
            break snapshot;
        }
    };
    client.acquire_control("control").await;
    client.request("snapshot", Request::Snapshot).await;
    let controlled = loop {
        if let ServerMessage::Snapshot { snapshot, .. } = client.receive().await.unwrap() {
            break snapshot;
        }
    };
    assert!(!controlled.readiness.admission);
    assert_eq!(controlled.intentions.len(), 1);
    assert_eq!(controlled.intentions[0].phase, IntentionPhase::Suspended);
    let original = &controlled.intentions[0];
    assert_eq!(original.entry_id, admitted.entry.id);
    // The fixture wrote the admission directly, so supply a prior-attachment
    // context rather than restamping the retry with this attachment's context.
    let mut original_context = client.input_context();
    original_context.stream.stream = StreamId("before-restart".into());
    client
        .request(
            "original",
            Request::Command {
                context: original_context,
                branch: controlled.branch.clone(),
                command: Command::Act {
                    action: Action::Wait,
                },
            },
        )
        .await;
    assert_eq!(
        next_message(&mut client).await,
        ServerMessage::Ack {
            context: controlled.reply_context(),
            request_id: "original".into(),
            receipt: RequestReceipt::Admitted {
                actor: ActorId(1),
                branch: controlled.branch.clone(),
                intention: original.intention.clone(),
                entry_id: admitted.entry.id,
                phase: IntentionPhase::Suspended,
            },
        },
    );
    client
        .request(
            "disabled",
            Request::Command {
                context: client.input_context(),
                branch: controlled.branch.clone(),
                command: Command::Act {
                    action: Action::Wait,
                },
            },
        )
        .await;
    loop {
        match client.receive().await.unwrap() {
            ServerMessage::Error {
                request_id: Some(id),
                code,
                ..
            } if id == "disabled" => {
                assert_eq!(code, ErrorCode::ActorBusy);
                break;
            }
            ServerMessage::Ack { request_id, .. } if request_id == "disabled" => {
                panic!("disabled action accepted")
            }
            _ => {}
        }
    }
    client.request("after", Request::Snapshot).await;
    let after = loop {
        if let ServerMessage::Snapshot { snapshot, .. } = client.receive().await.unwrap() {
            break snapshot;
        }
    };
    assert_picture_payload(&after.state, &before.state);
    assert_eq!(after.intentions, controlled.intentions);
    assert_eq!(after.history, controlled.history);
    assert_eq!(after.cursor.tick, controlled.cursor.tick);
    assert_eq!(after.branch, controlled.branch);
}

#[tokio::test]
async fn actual_server_process_persists_an_action_and_annotation_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("game.json");
    let (child, address) = launch(&path);
    let (socket, _) = timeout(Duration::from_secs(5), connect_async(&address))
        .await
        .unwrap()
        .unwrap();
    let mut socket = WireClient::new(socket);
    let hello = ClientMessage::Hello {
        protocol: PROTOCOL_VERSION,
        token: "process-test-token-not-a-real-secret".into(),
        frontend: "test-text".into(),
    };
    socket
        .send(Message::Text(serde_json::to_string(&hello).unwrap().into()))
        .await
        .unwrap();
    timeout(Duration::from_secs(5), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let attach = ClientMessage::Request {
        request_id: "attach".into(),
        request: Box::new(Request::Attach { actor: ActorId(1) }),
    };
    socket
        .send(Message::Text(
            serde_json::to_string(&attach).unwrap().into(),
        ))
        .await
        .unwrap();
    let message = next_message(&mut socket).await;
    let ServerMessage::Snapshot { snapshot, .. } = message else {
        panic!("snapshot required")
    };
    let original_anchor = snapshot.state.snapshot.clone();
    let branch = snapshot.branch;
    let commands = [
        ("acquire", None),
        (
            "wait",
            Some(Command::Act {
                action: Action::Wait,
            }),
        ),
        (
            "note",
            Some(Command::Annotate {
                anchor: Anchor::State {
                    snapshot: snapshot.state.snapshot.clone(),
                },
                text: "Remember this after restarting.".into(),
                source: ClientSource::User,
                audience: Audience::Private,
                category: AnnotationCategory::Note,
            }),
        ),
        ("save", None),
    ];
    let mut wait_context = None;
    let mut note_context = None;
    let mut wait_admission = None;
    let mut note_receipt = None;
    for (id, command) in commands {
        let request = if let Some(command) = command {
            let context = socket.input_context();
            if id == "wait" {
                wait_context = Some(context.clone());
            }
            if id == "note" {
                note_context = Some(context.clone());
            }
            Request::Command {
                context,
                branch: branch.clone(),
                command,
            }
        } else if id == "acquire" {
            Request::AcquireControl
        } else {
            Request::Save
        };
        let request = ClientMessage::Request {
            request_id: id.into(),
            request: Box::new(request),
        };
        socket
            .send(Message::Text(
                serde_json::to_string(&request).unwrap().into(),
            ))
            .await
            .unwrap();
        loop {
            match next_message(&mut socket).await {
                ServerMessage::Ack {
                    request_id,
                    receipt,
                    ..
                } if request_id == id => {
                    assert_eq!(receipt.actor(), ActorId(1));
                    assert_eq!(receipt.branch(), &branch);
                    if id == "note" {
                        note_receipt = Some(receipt.clone());
                    }
                    if id == "wait" {
                        let RequestReceipt::Admitted {
                            intention,
                            entry_id,
                            phase,
                            ..
                        } = receipt
                        else {
                            panic!("wait must acknowledge admission")
                        };
                        assert_eq!(phase, IntentionPhase::Queued);
                        wait_admission = Some((intention, entry_id));
                    } else {
                        break;
                    }
                }
                ServerMessage::Update { update }
                    if id == "wait"
                        && matches!(&update.body, UpdateBody::Intention { status, .. }
                        if status.phase == IntentionPhase::Resolved
                            && wait_admission.as_ref().is_some_and(|(intention, entry)|
                                &status.intention == intention && &status.entry_id == entry)) =>
                {
                    break
                }
                ServerMessage::Update { .. } => {}
                other => panic!("{other:?}"),
            }
        }
        if id == "wait" {
            let ServerMessage::Update { update } = next_message(&mut socket).await else {
                panic!("readiness follows resolution")
            };
            assert!(
                matches!(&update.body, UpdateBody::Readiness { readiness } if readiness.admission)
            );
        }
    }
    drop(socket);
    drop(child); // Kill after the explicit durable save acknowledgement.
    let (_resumed, address) = launch(&path);
    let (socket, _) = timeout(Duration::from_secs(5), connect_async(&address))
        .await
        .unwrap()
        .unwrap();
    let mut socket = WireClient::new(socket);
    socket
        .send(Message::Text(serde_json::to_string(&hello).unwrap().into()))
        .await
        .unwrap();
    timeout(Duration::from_secs(5), socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    socket
        .send(Message::Text(
            serde_json::to_string(&attach).unwrap().into(),
        ))
        .await
        .unwrap();
    let message = next_message(&mut socket).await;
    let ServerMessage::Snapshot { snapshot, .. } = message else {
        panic!("snapshot required")
    };
    assert_eq!(snapshot.branch, branch);
    assert_eq!(snapshot.state.observation.tick, 100);
    assert_eq!(
        snapshot.state.revision, 1,
        "first picture on a new attachment"
    );
    assert_eq!(snapshot.history.entries.len(), 2);
    assert!(
        matches!(&snapshot.history.entries[1].content, HistoryContent::Annotation { text, .. } if text == "Remember this after restarting.")
    );
    // A lost acknowledgement can be recovered after restart without reacquiring
    // control. The original action must not execute for a second time.
    assert!(!snapshot.has_control);
    let retry = ClientMessage::Request {
        request_id: "wait".into(),
        request: Box::new(Request::Command {
            context: wait_context.unwrap(),
            branch,
            command: Command::Act {
                action: Action::Wait,
            },
        }),
    };
    socket
        .send(Message::Text(serde_json::to_string(&retry).unwrap().into()))
        .await
        .unwrap();
    let message = next_message(&mut socket).await;
    let (intention, entry_id) = wait_admission.expect("durable admission identity");
    assert_ne!(entry_id, snapshot.history.entries[0].id);
    assert_eq!(
        message,
        ServerMessage::Ack {
            context: snapshot.reply_context(),
            request_id: "wait".into(),
            receipt: RequestReceipt::Admitted {
                actor: ActorId(1),
                branch: snapshot.branch.clone(),
                intention,
                entry_id,
                phase: IntentionPhase::Resolved,
            },
        }
    );
    socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::Request {
                request_id: "note".into(),
                request: Box::new(Request::Command {
                    context: note_context.unwrap(),
                    branch: snapshot.branch.clone(),
                    command: Command::Annotate {
                        anchor: Anchor::State {
                            snapshot: original_anchor,
                        },
                        text: "Remember this after restarting.".into(),
                        source: ClientSource::User,
                        audience: Audience::Private,
                        category: AnnotationCategory::Note,
                    },
                }),
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    assert_eq!(
        next_message(&mut socket).await,
        ServerMessage::Ack {
            context: snapshot.reply_context(),
            request_id: "note".into(),
            receipt: note_receipt.expect("original immediate receipt"),
        }
    );
    socket
        .send(Message::Text(
            serde_json::to_string(&ClientMessage::Request {
                request_id: "after-retry".into(),
                request: Box::new(Request::Snapshot),
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let ServerMessage::Snapshot {
        snapshot: after, ..
    } = next_message(&mut socket).await
    else {
        panic!("snapshot required")
    };
    assert_picture_payload(&after.state, &snapshot.state);
    assert_eq!(after.history, snapshot.history);
    assert_eq!(after.cursor, snapshot.cursor);
}

/// The next message, past `waiting` signals, which these tests don't watch.
async fn next_message(socket: &mut WireClient) -> ServerMessage {
    loop {
        match socket.receive().await.expect("connected actual server") {
            ServerMessage::Waiting { .. } => continue,
            message => return message,
        }
    }
}

#[tokio::test]
async fn actual_server_recovers_a_client_gap_without_repeating_an_admitted_action() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recovered-gap.db");
    let (child, upstream_address) = launch(&path);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let proxy = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut downstream = tokio_tungstenite::accept_async(stream).await.unwrap();
        let (mut upstream, _) = connect_async(upstream_address).await.unwrap();
        let mut dropped_readiness = false;
        let mut actions = 0;
        let mut resets = 0;
        loop {
            tokio::select! {
                frame = downstream.next() => {
                    let Some(Ok(frame)) = frame else { break; };
                    if let Message::Text(text) = &frame {
                        let message: ClientMessage = serde_json::from_str(text).unwrap();
                        if let ClientMessage::Request { request, .. } = message {
                            match *request {
                                Request::Command { command: Command::Act { .. }, .. } => actions += 1,
                                Request::Snapshot => resets += 1,
                                _ => {},
                            }
                        }
                    }
                    if upstream.send(frame).await.is_err() { break; }
                },
                frame = upstream.next() => {
                    let Some(Ok(frame)) = frame else { break; };
                    if let Message::Text(text) = &frame {
                        let message: ServerMessage = serde_json::from_str(text).unwrap();
                        if !dropped_readiness && matches!(message, ServerMessage::Update { update }
                            if matches!(&update.body, UpdateBody::Readiness { readiness } if !readiness.admission)) {
                            dropped_readiness = true;
                            continue;
                        }
                    }
                    if downstream.send(frame).await.is_err() { break; }
                },
            }
        }
        assert!(dropped_readiness);
        assert_eq!(
            actions, 1,
            "accepted gameplay is never replayed during recovery"
        );
        assert_eq!(resets, 1, "one recovery owns one snapshot request");
    });
    let mut client = tor_client_common::Connection::connect(
        address,
        "process-test-token-not-a-real-secret".into(),
        ActorId(1),
        "test-recovery",
    )
    .await
    .unwrap();
    let original_context = client.state.context().clone();
    let control = client.request(Request::AcquireControl).await.unwrap();
    timeout(Duration::from_secs(5), async {
        loop {
            if matches!(client.next().await.unwrap(), ServerMessage::Ack { request_id, .. } if request_id == control) { break; }
        }
    }).await.unwrap();
    // Submit once under confirmed control. Dropping the admission's readiness
    // update creates a gap while its original acknowledgement remains in flight.
    let action = client
        .request(Request::Command {
            context: client.state.input_context(),
            branch: client.state.branch().clone(),
            command: Command::Act {
                action: Action::Wait,
            },
        })
        .await
        .unwrap();
    let mut pending = tor_client_common::PendingRequest::new(action);
    timeout(Duration::from_secs(5), async {
        loop {
            let message = client.next().await.unwrap();
            let completion = pending.observe(&client, &message);
            if matches!(
                &message,
                ServerMessage::Ack {
                    receipt: RequestReceipt::Admitted { .. },
                    ..
                }
            ) {
                assert!(
                    !client.is_synchronized(),
                    "the acknowledgement itself must detect the missing permission update"
                );
                assert!(
                    completion.is_none(),
                    "admission cannot complete input while its context is missing"
                );
            }
            if client.is_recovery_snapshot(&message) {
                assert!(
                    matches!(
                        completion,
                        Some(tor_client_common::RequestCompletion::Reply(
                            tor_client_common::ConfirmedReply::Receipt(RequestReceipt::Admitted {
                                actor: ActorId(1),
                                ..
                            })
                        ))
                    ),
                    "original admission acknowledgement must survive stream repair"
                );
                break;
            }
        }
    })
    .await
    .unwrap();
    assert!(client.is_synchronized());
    assert_eq!(client.state.context().stream, original_context.stream);
    assert_eq!(client.state.context().epoch, original_context.epoch + 1);
    assert!(client.state.has_control());
    assert_eq!(client.state.state().observation.tick, 100);
    assert!(client.state.intentions().is_empty());
    let expected = client.state.state().clone();
    client.close().await.unwrap();
    timeout(Duration::from_secs(5), proxy)
        .await
        .unwrap()
        .unwrap();
    drop(child);
    let (restored_server, restored_address) = launch(&path);
    let mut restored = tor_client_common::Connection::connect(
        restored_address
            .trim_start_matches("ws://")
            .parse()
            .unwrap(),
        "process-test-token-not-a-real-secret".into(),
        ActorId(1),
        "test-recovery",
    )
    .await
    .unwrap();
    assert_picture_payload(restored.state.state(), &expected);
    assert_eq!(
        restored
            .state
            .history()
            .iter()
            .filter(|entry| matches!(entry.content, HistoryContent::Action { .. }))
            .count(),
        1
    );
    restored.close().await.unwrap();
    drop(restored_server);
}

#[tokio::test]
async fn actual_server_malformed_requests_do_not_publish_or_persist_actions() {
    use tokio_tungstenite::tungstenite::protocol::frame::{
        coding::{Data, OpCode},
        Frame,
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("malformed-request.db");
    let (child, address) = launch(&path);
    let mut healthy = tor_client_common::Connection::connect(
        address.strip_prefix("ws://").unwrap().parse().unwrap(),
        "process-test-token-not-a-real-secret".into(),
        ActorId(1),
        "healthy-decoder-peer",
    )
    .await
    .unwrap();
    let before = healthy.state.state().clone();
    assert!(healthy.state.history().is_empty());
    for case in [
        "deep_hello",
        "deep_request",
        "trailing_request",
        "fragmented_oversize",
    ] {
        let (socket, _) = connect_async(&address).await.unwrap();
        let mut bad = WireClient::new(socket);
        let hello = ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            token: "process-test-token-not-a-real-secret".into(),
            frontend: "malformed-request-peer".into(),
        };
        let mut ignored = serde_json::Value::Null;
        for _ in 0..MAX_JSON_DEPTH + 1 {
            ignored = serde_json::Value::Array(vec![ignored]);
        }
        let text = if case == "deep_hello" {
            let mut wire = serde_json::to_value(hello).unwrap();
            wire["ignored"] = ignored;
            serde_json::to_string(&wire).unwrap()
        } else {
            bad.send(Message::Text(serde_json::to_string(&hello).unwrap().into()))
                .await
                .unwrap();
            assert!(matches!(
                bad.receive().await,
                Some(ServerMessage::Welcome { .. })
            ));
            bad.request("attach", Request::Attach { actor: ActorId(1) })
                .await;
            loop {
                if matches!(
                    bad.receive().await.expect("attached peer"),
                    ServerMessage::Snapshot { .. }
                ) {
                    break;
                }
            }
            let mut request = serde_json::to_value(ClientMessage::Request {
                request_id: "rejected-input".into(),
                request: Box::new(Request::Snapshot),
            })
            .unwrap();
            match case {
                "deep_request" => request["ignored"] = ignored,
                "fragmented_oversize" => request["ignored"] = "x".repeat(MAX_REQUEST_BYTES).into(),
                "trailing_request" => {}
                _ => unreachable!(),
            }
            let mut text = serde_json::to_string(&request).unwrap();
            if case == "trailing_request" {
                text.push_str(" {}");
            }
            text
        };
        if case == "fragmented_oversize" {
            assert!(text.len() > MAX_REQUEST_BYTES);
            let split = text.len() / 2;
            assert!(split < MAX_REQUEST_BYTES && text.len() - split < MAX_REQUEST_BYTES);
            for (bytes, opcode, finished) in [
                (&text.as_bytes()[..split], OpCode::Data(Data::Text), false),
                (
                    &text.as_bytes()[split..],
                    OpCode::Data(Data::Continue),
                    true,
                ),
            ] {
                bad.send(Message::Frame(Frame::message(
                    bytes.to_vec(),
                    opcode,
                    finished,
                )))
                .await
                .unwrap();
            }
        } else {
            assert!(text.len() < MAX_REQUEST_BYTES);
            bad.send(Message::Text(text.into())).await.unwrap();
        }
        loop {
            use crate::wire_client::Received;
            match bad.receive_event(std::time::Duration::from_secs(5)).await {
                Received::Message(ServerMessage::Waiting { .. }) => {}
                Received::Message(ServerMessage::Error {
                    scope: ErrorScope::Transport {},
                    code: ErrorCode::InvalidRequest,
                    request_id: None,
                    ..
                }) => break,
                Received::Disconnected if case == "fragmented_oversize" => break,
                other => {
                    panic!("malformed input must be rejected, without silence or malformed output: {case}: {other:?}")
                }
            }
        }
        drop(bad);
        let id = healthy.request(Request::Snapshot).await.unwrap();
        loop {
            if let ServerMessage::Snapshot { request_id, .. } = healthy.next().await.unwrap() {
                if request_id == id {
                    break;
                }
            }
        }
        assert_picture_payload(healthy.state.state(), &before);
        assert!(healthy.state.history().is_empty(), "{case}");
        assert!(healthy.is_synchronized());
    }
    let id = healthy.request(Request::Save).await.unwrap();
    loop {
        if let ServerMessage::Ack { request_id, .. } = healthy.next().await.unwrap() {
            if request_id == id {
                break;
            }
        }
    }
    healthy.close().await.unwrap();
    drop(child);
    let reopened = tor_server::Engine::open(&path, tor_server::Scenario::two_room(42)).unwrap();
    assert_picture_payload(&reopened.state(ActorId(1)).unwrap(), &before);
}

#[tokio::test]
async fn actual_server_rogue_quit_ack_survives_a_hard_stop_without_saving_again() {
    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("rogue-quit.db");
    fn copy_tree(from: &Path, to: &Path) {
        std::fs::create_dir(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let dest = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_tree(&entry.path(), &dest);
            } else {
                std::fs::copy(entry.path(), dest).unwrap();
            }
        }
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/rogue");
    let rogue = scratch.path().join("rogue-fixture-source");
    copy_tree(&source, &rogue);
    let slow = [
        "--checkpoint-interval",
        "0",
        "--save-target-ms",
        "30000",
        "--save-max-ms",
        "60000",
    ];
    let (child, address) = launch_with_scenario(&path, Some(&rogue), &slow);

    async fn attach(address: &str) -> (WireClient, Box<Snapshot>) {
        let (socket, _) = timeout(Duration::from_secs(5), connect_async(address))
            .await
            .unwrap()
            .unwrap();
        let mut socket = WireClient::new(socket);
        let hello = ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            token: "process-test-token-not-a-real-secret".into(),
            frontend: "rogue-quit-process".into(),
        };
        socket
            .send(Message::Text(serde_json::to_string(&hello).unwrap().into()))
            .await
            .unwrap();
        assert!(matches!(
            next_message(&mut socket).await,
            ServerMessage::Welcome { .. }
        ));
        socket
            .request("attach", Request::Attach { actor: ActorId(1) })
            .await;
        let ServerMessage::Snapshot { snapshot, .. } = next_message(&mut socket).await else {
            panic!("attachment did not publish a snapshot");
        };
        (socket, snapshot)
    }

    async fn ack(socket: &mut WireClient, id: &str) -> RequestReceipt {
        timeout(Duration::from_secs(6), async {
            loop {
                match next_message(socket).await {
                    ServerMessage::Ack {
                        request_id,
                        receipt,
                        ..
                    } if request_id == id => break receipt,
                    ServerMessage::Error {
                        request_id: Some(request_id),
                        code,
                        message,
                        ..
                    } if request_id == id => panic!("request failed: {code:?}: {message}"),
                    _ => {}
                }
            }
        })
        .await
        .expect("reply deadline")
    }

    let (mut client, initial) = attach(&address).await;
    client.acquire_control("control").await;
    let quit = Request::Command {
        context: client.input_context(),
        branch: initial.branch.clone(),
        command: Command::ConfirmRogueQuit {},
    };
    client.request("quit", quit.clone()).await;
    let recorded = ack(&mut client, "quit").await;
    assert!(recorded.entry_id().is_some());
    // Kill the server immediately, while the client is still connected. No
    // Save request, socket close, or graceful shutdown may rescue this record.
    drop(child);
    drop(client);

    // No original source at its loaded path, and no scenario argument.
    std::fs::rename(&rogue, scratch.path().join("unavailable-source")).unwrap();
    let (_reopened, address) = launch_with_scenario(&path, None, &slow);
    let (mut client, current) = attach(&address).await;
    assert_eq!(
        current.state.observation.tick,
        initial.state.observation.tick
    );
    assert!(current
        .state
        .observation
        .combat
        .as_ref()
        .is_some_and(|combat| combat.terminal));
    client.request("quit", quit).await; // stale original input is legal only for the exact retry
    assert_eq!(ack(&mut client, "quit").await, recorded);
    client
        .request(
            "report",
            Request::RogueReport {
                stream: current.context.clone(),
                branch: current.branch.clone(),
                query: RogueReportSection::Summary {},
            },
        )
        .await;
    let header = timeout(Duration::from_secs(6), async {
        loop {
            match next_message(&mut client).await {
                ServerMessage::RogueReport {
                    request_id,
                    payload,
                    ..
                } if request_id == "report" => match *payload {
                    RogueReportPayload::Summary { header } => break header,
                    _ => panic!("finished report summary missing"),
                },
                ServerMessage::Error {
                    request_id: Some(id),
                    code,
                    message,
                    ..
                } if id == "report" => panic!("report failed: {code:?}: {message}"),
                _ => {}
            }
        }
    })
    .await
    .expect("report deadline");
    assert_eq!(header.ending, RogueReportEnding::Quit);
    assert_eq!(header.deepest_floor.unwrap().get(), 1);
    assert_eq!(header.death_tax, Some(0));
    assert_eq!(header.final_score, header.gold);
}
