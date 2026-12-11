use super::*;

fn queued_run_step() -> Command {
    let stream = StreamContext {
        stream: StreamId("run".into()),
        epoch: 0,
    };
    Command::Request {
        chart_attempt: None,
        context: stream.clone(),
        request: Box::new(Request::Command {
            context: InputContext {
                stream,
                readiness_revision: 0,
            },
            branch: BranchId("main".into()),
            command: tor_protocol::Command::Act {
                action: Action::Move {
                    direction: Direction::East,
                },
            },
        }),
    }
}

#[tokio::test]
async fn worker_applies_a_delivered_server_boundary_before_an_already_queued_run_step() {
    let update = StreamUpdate {
        context: StreamContext {
            stream: StreamId("run".into()),
            epoch: 0,
        },
        actor: ActorId(1),
        branch: BranchId("main".into()),
        cursor: StreamCursor {
            sequence: 1,
            tick: 0,
        },
        body: UpdateBody::Readiness {
            readiness: Readiness {
                revision: 1,
                admission: true,
                resume: vec![],
                cancel: vec![],
            },
        },
    };
    let (commands, mut queued) = async_mpsc::channel(1);
    commands.send(queued_run_step()).await.unwrap();
    let selected = next_worker_input(
        std::future::ready(Ok(ServerMessage::Update {
            update: Box::new(update.clone()),
        })),
        queued.recv(),
    )
    .await;
    assert!(
        matches!(selected, FirstReady::Server(Ok(ServerMessage::Update { update: received })) if *received == update)
    );
    assert!(
        matches!(queued.try_recv(), Ok(Command::Request { .. })),
        "the old command remains queued for the new boundary's stale-input check"
    );
}

#[tokio::test]
async fn worker_accepts_a_queued_command_when_no_server_boundary_is_ready() {
    let (commands, mut queued) = async_mpsc::channel(1);
    commands.send(queued_run_step()).await.unwrap();
    let selected = next_worker_input(std::future::pending(), queued.recv()).await;
    assert!(matches!(
        selected,
        FirstReady::Local(Some(Command::Request { .. }))
    ));
    assert!(queued.try_recv().is_err());
}

#[test]
fn palette_only_changes_reach_the_ui_once_including_stale_and_recovery() {
    let (tx, rx) = mpsc::sync_channel(8);
    let mut palette = Palette::default();
    let mut shown = (None, false);
    let mut changed = |palette: &Palette| {
        publish_palette_change(&mut shown, palette, &tx).unwrap();
        match rx.try_recv().unwrap() {
            Event::Palette(shown) => assert_eq!(&shown, palette),
            _ => panic!("expected palette event"),
        }
        publish_palette_change(&mut shown, palette, &tx).unwrap();
        assert!(rx.try_recv().is_err(), "unchanged palette must not redraw");
    };
    palette.apply(&PaletteUpdate {
        revision: 1,
        body: PaletteBody::Full {
            assets: ["creature.equine.quagga".into()].into(),
        },
    });
    changed(&palette);
    palette.apply(&PaletteUpdate {
        revision: 3,
        body: PaletteBody::Delta {
            base: 2,
            added: Default::default(),
            removed: Default::default(),
        },
    });
    changed(&palette);
    palette.apply(&PaletteUpdate {
        revision: 4,
        body: PaletteBody::Full {
            assets: ["creature.equine.quagga".into()].into(),
        },
    });
    changed(&palette);
}

#[test]
fn palette_publication_survives_mutation_before_reentry_and_failed_delivery() {
    let mut palette = Palette::default();
    palette.apply(&PaletteUpdate {
        revision: 1,
        body: PaletteBody::Full {
            assets: ["creature.equine.quagga".into()].into(),
        },
    });
    let mut shown = (Some(1), false);
    // Simulate next being cancelled while sending recovery after the
    // palette changed. A fresh per-await baseline would miss this stale
    // transition; the worker's last-published stamp must retain it.
    palette.apply(&PaletteUpdate {
        revision: 3,
        body: PaletteBody::Delta {
            base: 2,
            added: Default::default(),
            removed: Default::default(),
        },
    });
    let (closed, rx) = mpsc::sync_channel(1);
    drop(rx);
    assert!(publish_palette_change(&mut shown, &palette, &closed).is_err());
    assert_eq!(shown, (Some(1), false));
    let (tx, rx) = mpsc::sync_channel(1);
    publish_palette_change(&mut shown, &palette, &tx).unwrap();
    assert!(matches!(rx.try_recv(), Ok(Event::Palette(p)) if p.stale()));
    assert_eq!(shown, (Some(1), true));
    publish_palette_change(&mut shown, &palette, &tx).unwrap();
    assert!(rx.try_recv().is_err());
}

#[test]
fn creature_catalog_network_presentation_preserves_the_private_page() {
    let message: ServerMessage = serde_json::from_value(serde_json::json!({
            "type":"creature_catalog", "request_id":"catalog",
            "context":{"snapshot":"fixture-snapshot","input":{"stream":{"stream":"catalog","epoch":"0"},"readiness_revision":"0"},
                "actor":"1","branch":"main","cursor":{"sequence":"0","tick":"0"},"revision":"0"},
            "page":{"depth":27,"entries":[{"selector":"rogue:imp","name":"Imp","details":"Racial growth"}],"next":null}
        })).unwrap();
    let expected = serde_json::to_value(&message).unwrap()["page"].clone();
    let (tx, rx) = mpsc::sync_channel(1);
    present(message, &tx).unwrap();
    let Event::CreatureCatalog(page) = rx.recv().unwrap() else {
        panic!("catalog presentation event");
    };
    assert_eq!(serde_json::to_value(page).unwrap(), expected);
}

#[test]
fn presentation_backpressure_retains_order_and_disconnects_cleanly() {
    let (tx, rx) = mpsc::sync_channel(64);
    for n in 0..64 {
        publish(&tx, Event::Status(n.to_string())).unwrap();
    }
    assert!(matches!(
        tx.try_send(Event::Ready),
        Err(mpsc::TrySendError::Full(_))
    ));
    let worker = std::thread::spawn(move || publish(&tx, Event::Ready).map_err(|e| e.to_string()));
    for n in 0..64 {
        assert!(
            matches!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), Event::Status(s) if s == n.to_string())
        );
    }
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        Event::Ready
    ));
    assert!(worker.join().unwrap().is_ok());
    let (tx, rx) = mpsc::sync_channel(1);
    drop(rx);
    assert!(publish(&tx, Event::Ready).is_err());
}

use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{accept_async, tungstenite::Message, WebSocketStream};

async fn next_non_map_frame(
    socket: &mut WebSocketStream<TcpStream>,
) -> Option<Result<Message, tokio_tungstenite::tungstenite::Error>> {
    loop {
        let frame = socket.next().await?;
        if let Ok(Message::Text(text)) = &frame {
            if let Ok(ClientMessage::Request {
                request_id,
                request,
            }) = serde_json::from_str::<ClientMessage>(text)
            {
                if let Request::Map { query } = *request {
                    assert!(request_id.starts_with("map-"));
                    query.validate().unwrap();
                    assert!(query.cursor.is_none(), "unanswered maps cannot continue");
                    continue;
                }
            }
        }
        return Some(frame);
    }
}
async fn receive(socket: &mut WebSocketStream<TcpStream>) -> ClientMessage {
    let frame = timeout(Duration::from_secs(2), next_non_map_frame(socket))
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    serde_json::from_str(frame.to_text().unwrap()).unwrap()
}
async fn send(socket: &mut WebSocketStream<TcpStream>, message: ServerMessage) {
    socket
        .send(Message::Text(
            serde_json::to_string(&message).unwrap().into(),
        ))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn startup_pickup_preferences_use_the_authority_just_granted_by_the_server() {
    startup_pickup_preferences(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refused_startup_pickup_preferences_explain_the_failure_and_allow_movement() {
    startup_pickup_preferences(true).await;
}

async fn startup_pickup_preferences(refuse: bool) {
    let samples = crate::fixture::current(PROTOCOL_VERSION).unwrap();
    let mut snapshot: Snapshot = serde_json::from_value(
        samples["server"]
            .as_array()
            .unwrap()
            .iter()
            .find(|sample| sample["type"] == "snapshot")
            .unwrap()["snapshot"]
            .clone(),
    )
    .unwrap();
    snapshot.has_control = false;
    snapshot.readiness.admission = false;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let policy = AutoPickupPolicy {
        categories: vec![ItemClass::Wand],
        recover_own: true,
    };
    let (movement_context, move_input) = tokio::sync::oneshot::channel();
    let expected = policy.clone();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = accept_async(stream).await.unwrap();
        assert!(matches!(
            receive(&mut socket).await,
            ClientMessage::Hello { .. }
        ));
        send(
            &mut socket,
            ServerMessage::Welcome {
                protocol: PROTOCOL_VERSION,
                capabilities: ServerCapabilities::new(MAX_RESPONSE_BYTES as u32, 16),
                user: "test".into(),
                actors: vec![snapshot.actor],
                role: AccessRole::Player,
            },
        )
        .await;
        let ClientMessage::Request {
            request_id,
            request,
        } = receive(&mut socket).await
        else {
            panic!("expected attach")
        };
        assert!(matches!(*request, Request::Attach { actor } if actor == snapshot.actor));
        send(
            &mut socket,
            ServerMessage::Snapshot {
                request_id,
                snapshot: Box::new(snapshot.clone()),
            },
        )
        .await;
        let ClientMessage::Request {
            request_id,
            request,
        } = receive(&mut socket).await
        else {
            panic!("expected control")
        };
        assert!(matches!(*request, Request::AcquireControl));
        let mut readiness = snapshot.readiness.clone();
        readiness.revision += 1;
        readiness.admission = true;
        for body in [
            UpdateBody::Control { has_control: true },
            UpdateBody::Readiness {
                readiness: readiness.clone(),
            },
        ] {
            snapshot.cursor.sequence += 1;
            send(
                &mut socket,
                ServerMessage::Update {
                    update: Box::new(StreamUpdate {
                        context: snapshot.context.clone(),
                        actor: snapshot.actor,
                        branch: snapshot.branch.clone(),
                        cursor: snapshot.cursor,
                        body,
                    }),
                },
            )
            .await;
        }
        snapshot.readiness = readiness;
        let context = snapshot.reply_context();
        let receipt = RequestReceipt::Immediate {
            actor: snapshot.actor,
            branch: snapshot.branch.clone(),
            entry_id: None,
        };
        send(
            &mut socket,
            ServerMessage::Ack {
                context: context.clone(),
                request_id,
                receipt: receipt.clone(),
            },
        )
        .await;
        let ClientMessage::Request {
            request_id,
            request,
        } = receive(&mut socket).await
        else {
            panic!("expected settings after control")
        };
        assert_eq!(
            *request,
            Request::SetAutoPickup {
                context: context.input.clone(),
                branch: snapshot.branch.clone(),
                revision: 1,
                policy: expected,
            }
        );
        let setting_reply = if refuse {
            ServerMessage::Error {
                scope: ErrorScope::Attached {
                    context: context.clone(),
                },
                request_id: Some(request_id),
                code: ErrorCode::StaleContext,
                message: "Stale input context".into(),
            }
        } else {
            ServerMessage::Ack {
                context: context.clone(),
                request_id,
                receipt: receipt.clone(),
            }
        };
        send(&mut socket, setting_reply).await;
        movement_context.send(context.clone()).unwrap();
        let ClientMessage::Request {
            request_id,
            request,
        } = receive(&mut socket).await
        else {
            panic!("expected movement after configuration completed")
        };
        assert_eq!(
            *request,
            Request::Command {
                context: context.input.clone(),
                branch: context.branch.clone(),
                command: tor_protocol::Command::Act {
                    action: Action::Move {
                        direction: Direction::East
                    },
                },
            }
        );
        send(
            &mut socket,
            ServerMessage::Ack {
                context: context.clone(),
                request_id,
                receipt: RequestReceipt::Admitted {
                    actor: context.actor,
                    branch: context.branch.clone(),
                    intention: IntentionId("first-movement".into()),
                    entry_id: EntryId("movement-admission".into()),
                    phase: IntentionPhase::Queued,
                },
            },
        )
        .await;
        let ClientMessage::Request {
            request_id,
            request,
        } = receive(&mut socket).await
        else {
            panic!("expected ordinary save at shutdown")
        };
        assert!(matches!(*request, Request::Save));
        send(
            &mut socket,
            ServerMessage::Ack {
                context,
                request_id,
                receipt,
            },
        )
        .await;
        if let Ok(Some(Ok(Message::Close(_)))) =
            timeout(Duration::from_secs(2), next_non_map_frame(&mut socket)).await
        {
            let _ = socket.flush().await;
        }
    });

    let (commands, rx) = async_mpsc::channel(4);
    let (events, received) = mpsc::sync_channel(64);
    let worker = tokio::spawn(async move {
        run(
            address,
            "token".into(),
            ActorId(1),
            Startup {
                observe: false,
                pace: Duration::ZERO,
                auto_pickup: policy,
            },
            rx,
            &events,
        )
        .await
    });
    let move_context = timeout(Duration::from_secs(2), move_input)
        .await
        .unwrap()
        .unwrap();
    let mut refusal = None;
    let mut applied = false;
    loop {
        match received.recv_timeout(Duration::from_secs(2)).unwrap() {
            Event::Ready => break,
            Event::Status(status) if status == "Auto-pickup settings applied." => applied = true,
            Event::Refused(reason) => assert!(refusal.replace(reason).is_none()),
            _ => {}
        }
    }
    assert_eq!(applied, !refuse);
    assert_eq!(
        refusal.as_deref(),
        refuse.then_some("Auto-pickup settings were not applied. The game changed. Restart the client to try again.")
    );
    commands
        .send(Command::Request {
            chart_attempt: None,
            context: move_context.input.stream.clone(),
            request: Box::new(Request::Command {
                context: move_context.input,
                branch: move_context.branch,
                command: tor_protocol::Command::Act {
                    action: Action::Move {
                        direction: Direction::East,
                    },
                },
            }),
        })
        .await
        .unwrap();
    loop {
        match received.recv_timeout(Duration::from_secs(2)).unwrap() {
            Event::Admission(RequestReceipt::Admitted { intention, .. }) => {
                assert_eq!(intention, IntentionId("first-movement".into()));
                break;
            }
            Event::Refused(reason) => panic!("{reason}"),
            _ => {}
        }
    }
    drop(commands);
    worker.await.unwrap().unwrap();
    server.await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queued_request_from_before_a_reset_is_refused_without_closing_the_connection() {
    queued_request_after_context_change(QueuedChange::Reset).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queued_request_from_before_an_authority_generation_change_is_refused() {
    queued_request_after_context_change(QueuedChange::Authority).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queued_advancement_query_from_an_older_observation_is_refused_without_disconnect() {
    queued_request_after_context_change(QueuedChange::Observation).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_queued_run_step_survives_a_display_only_update_without_retry() {
    queued_request_after_context_change(QueuedChange::MovementObservation).await;
}

#[derive(Clone, Copy)]
enum QueuedChange {
    Reset,
    Authority,
    Observation,
    MovementObservation,
}

async fn queued_request_after_context_change(change: QueuedChange) {
    let reset = matches!(change, QueuedChange::Reset);
    let advancement = matches!(change, QueuedChange::Observation);
    let movement = matches!(change, QueuedChange::MovementObservation);
    let observation = matches!(
        change,
        QueuedChange::Observation | QueuedChange::MovementObservation
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let samples =
        crate::fixture::current(PROTOCOL_VERSION).expect("regenerate current wire samples");
    assert_eq!(samples["protocol"], PROTOCOL_VERSION);
    let mut overview: AdvancementPage = serde_json::from_value(
        samples["server"]
            .as_array()
            .unwrap()
            .iter()
            .find(|sample| {
                sample["type"] == "advancement_page"
                    && sample["page"]["query"]["kind"] == "overview"
            })
            .unwrap()["page"]
            .clone(),
    )
    .unwrap();
    let mut initial: Snapshot = serde_json::from_value(
        samples["server"]
            .as_array()
            .unwrap()
            .iter()
            .find(|sample| sample["type"] == "snapshot")
            .unwrap()["snapshot"]
            .clone(),
    )
    .unwrap();
    initial.has_control = true;
    let obsolete = initial.context.clone();
    let old_input = initial.readiness.revision;
    let old_revision = initial.state.revision;
    let branch = initial.branch.clone();
    let mut fresh = initial.clone();
    if reset {
        fresh.context.epoch += 1;
    } else if observation {
        std::sync::Arc::make_mut(&mut fresh.state).revision += 1;
        std::sync::Arc::make_mut(&mut fresh.state)
            .snapshot
            .0
            .push_str("-next");
    } else {
        fresh.readiness.revision += 1;
    }
    let current = fresh.context.clone();
    let current_generation = fresh.readiness.revision;
    let current_revision = fresh.state.revision;
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = accept_async(stream).await.unwrap();
        assert!(matches!(
            receive(&mut socket).await,
            ClientMessage::Hello { .. }
        ));
        send(
            &mut socket,
            ServerMessage::Welcome {
                protocol: PROTOCOL_VERSION,
                capabilities: ServerCapabilities::new(MAX_RESPONSE_BYTES as u32, 16),
                user: "test".into(),
                actors: vec![ActorId(1)],
                role: AccessRole::Player,
            },
        )
        .await;
        assert!(matches!(
            receive(&mut socket).await,
            ClientMessage::Request { request, .. } if matches!(*request, Request::Attach { .. })
        ));
        send(
            &mut socket,
            ServerMessage::Snapshot {
                request_id: "attach".into(),
                snapshot: Box::new(initial),
            },
        )
        .await;
        let reply_branch = fresh.branch.clone();
        let mut reply_context = fresh.reply_context();
        if !reset {
            reply_context.cursor.sequence += 1;
        }
        send(
            &mut socket,
            if reset {
                ServerMessage::Snapshot {
                    request_id: "reset".into(),
                    snapshot: Box::new(fresh),
                }
            } else {
                ServerMessage::Update {
                    update: Box::new(StreamUpdate {
                        context: fresh.context,
                        actor: fresh.actor,
                        branch: fresh.branch,
                        cursor: StreamCursor {
                            sequence: fresh.cursor.sequence + 1,
                            tick: fresh.cursor.tick,
                        },
                        body: if observation {
                            UpdateBody::Observation {
                                state: fresh.state,
                                event: None,
                            }
                        } else {
                            UpdateBody::Readiness {
                                readiness: fresh.readiness,
                            }
                        },
                    }),
                }
            },
        )
        .await;
        if advancement {
            let ClientMessage::Request {
                request_id,
                request,
            } = receive(&mut socket).await
            else {
                panic!("only an explicitly refreshed advancement query may reach the server")
            };
            let Request::Command {
                context,
                branch,
                command:
                    tor_protocol::Command::Advancement {
                        expected_revision,
                        query: AdvancementQuery::Overview {},
                    },
            } = *request
            else {
                panic!("only an explicitly refreshed advancement query may reach the server")
            };
            assert_eq!(context, reply_context.input);
            assert_eq!(branch, reply_context.branch);
            assert_eq!(expected_revision, reply_context.revision);
            overview.revision = reply_context.revision;
            overview.basis.actor = reply_context.actor;
            overview.basis.branch = reply_context.branch.clone();
            overview.basis.stream = reply_context.input.stream.stream.clone();
            overview.basis.reset = reply_context.input.stream.epoch;
            send(
                &mut socket,
                ServerMessage::AdvancementPage {
                    context: reply_context.clone(),
                    request_id,
                    page: Box::new(overview),
                },
            )
            .await;
        }
        if movement {
            let ClientMessage::Request {
                request_id,
                request,
            } = receive(&mut socket).await
            else {
                panic!("display-only change must not discard the queued gameplay request")
            };
            let Request::Command {
                context,
                branch,
                command:
                    tor_protocol::Command::Act {
                        action:
                            Action::Move {
                                direction: Direction::East,
                            },
                    },
            } = *request
            else {
                panic!("the original movement operands must remain exact")
            };
            assert_eq!(context, reply_context.input);
            assert_eq!(branch, reply_context.branch);
            send(
                &mut socket,
                ServerMessage::Ack {
                    context: reply_context.clone(),
                    request_id,
                    receipt: RequestReceipt::Admitted {
                        actor: reply_context.actor,
                        branch: reply_context.branch.clone(),
                        intention: IntentionId("accepted-once".into()),
                        entry_id: EntryId("admission".into()),
                        phase: IntentionPhase::Queued,
                    },
                },
            )
            .await;
        }
        let ClientMessage::Request {
            request_id,
            request,
        } = receive(&mut socket).await
        else {
            panic!("stale gameplay request must not reach the server")
        };
        let Request::History { .. } = *request else {
            panic!("stale gameplay request must not reach the server")
        };
        send(
            &mut socket,
            ServerMessage::History {
                context: reply_context.clone(),
                request_id,
                page: HistoryPage {
                    entries: vec![],
                    older_before: None,
                },
            },
        )
        .await;
        let ClientMessage::Request {
            request_id,
            request,
        } = receive(&mut socket).await
        else {
            panic!("connection remains usable and closes with its save barrier")
        };
        let Request::Save = *request else {
            panic!("connection remains usable and closes with its save barrier")
        };
        send(
            &mut socket,
            ServerMessage::Ack {
                context: reply_context,
                request_id,
                receipt: RequestReceipt::Immediate {
                    actor: ActorId(1),
                    branch: reply_branch,
                    entry_id: None,
                },
            },
        )
        .await;
    });
    let (commands, rx) = async_mpsc::channel(4);
    let (events, received) = mpsc::sync_channel(64);
    let mut worker = tokio::spawn(async move {
        run(
            address,
            "token".into(),
            ActorId(1),
            Startup {
                observe: true,
                pace: Duration::ZERO,
                auto_pickup: AutoPickupPolicy::default(),
            },
            rx,
            &events,
        )
        .await
    });
    loop {
        let event = received.recv_timeout(Duration::from_secs(2)).unwrap();
        let changed = match event {
            Event::Snapshot(snapshot) => reset && snapshot.context == current,
            Event::Update(update) => match &update.body {
                UpdateBody::Readiness { readiness } => {
                    !reset && !observation && readiness.revision == current_generation
                }
                UpdateBody::Observation { state, .. } => {
                    observation && state.revision == current_revision
                }
                _ => false,
            },
            _ => false,
        };
        if changed {
            break;
        }
    }
    for _ in 0..if advancement { 2 } else { 1 } {
        commands
            .send(Command::Request {
                chart_attempt: None,
                context: obsolete.clone(),
                request: Box::new(Request::Command {
                    context: InputContext {
                        stream: obsolete.clone(),
                        readiness_revision: old_input,
                    },
                    branch: branch.clone(),
                    command: if advancement {
                        tor_protocol::Command::Advancement {
                            expected_revision: old_revision,
                            query: AdvancementQuery::Overview {},
                        }
                    } else {
                        tor_protocol::Command::Act {
                            action: Action::Move {
                                direction: Direction::East,
                            },
                        }
                    },
                }),
            })
            .await
            .unwrap();
        loop {
            let event = match received.recv_timeout(Duration::from_secs(2)) {
                Ok(event) => event,
                Err(error) => {
                    let outcome = timeout(Duration::from_secs(2), &mut worker).await;
                    panic!("expected a recoverable stale-query refusal; event channel: {error:?}; network result: {outcome:?}");
                }
            };
            if match event {
                Event::Fatal(error) => panic!("stale query became a fatal error: {error}"),
                Event::Admission(tor_protocol::RequestReceipt::Admitted {
                    phase: IntentionPhase::Queued,
                    ..
                }) if movement => true,
                Event::Refused(status) if movement => {
                    panic!("display-only update incorrectly refused queued movement: {status}")
                }
                Event::Refused(status) if advancement => {
                    assert!(status.contains("Advancement"));
                    assert!(status.contains("not sent"));
                    true
                }
                Event::Refused(status) if !advancement => {
                    assert!(status.starts_with("State changed; request was not sent"));
                    // Match the native loop: a rejected queued step may be
                    // followed by Ready, but neither can restart the run.
                    let mut app = tor_client_ascii::App::new();
                    app.running = Some(Direction::East);
                    app.busy = true;
                    app.refused(status);
                    app.ready();
                    assert_eq!(app.running, None);
                    assert_eq!(app.continue_run(), tor_client_ascii::Effect::None);
                    true
                }
                Event::Status(status)
                    if !advancement
                        && status.starts_with("State changed; request was not sent") =>
                {
                    panic!("a rejected queued run must be refused, not left running: {status}")
                }
                _ => false,
            } {
                break;
            }
        }
    }
    if advancement {
        commands
            .send(Command::Request {
                chart_attempt: None,
                context: current.clone(),
                request: Box::new(Request::Command {
                    context: InputContext {
                        stream: current.clone(),
                        readiness_revision: current_generation,
                    },
                    branch,
                    command: tor_protocol::Command::Advancement {
                        expected_revision: current_revision,
                        query: AdvancementQuery::Overview {},
                    },
                }),
            })
            .await
            .unwrap();
        loop {
            if let Event::AdvancementPage { context, page, .. } =
                received.recv_timeout(Duration::from_secs(2)).unwrap()
            {
                assert_eq!(context.revision, current_revision);
                assert_eq!(page.revision, current_revision);
                break;
            }
        }
    }
    commands
        .send(Command::Request {
            chart_attempt: None,
            context: current,
            request: Box::new(Request::History {
                before: None,
                limit: 1,
            }),
        })
        .await
        .unwrap();
    loop {
        if matches!(
            received.recv_timeout(Duration::from_secs(2)).unwrap(),
            Event::History(_)
        ) {
            break;
        }
    }
    drop(commands);
    worker.await.unwrap().unwrap();
    server.await.unwrap();
}
#[tokio::test]
async fn a_confirmed_reply_during_recovery_is_retained_until_the_snapshot() {
    for rejected in [false, true] {
        let samples =
            crate::fixture::current(PROTOCOL_VERSION).expect("regenerate current wire samples");
        assert_eq!(samples["protocol"], PROTOCOL_VERSION);
        let initial: Snapshot = serde_json::from_value(
            samples["server"]
                .as_array()
                .unwrap()
                .iter()
                .find(|sample| sample["type"] == "snapshot")
                .unwrap()["snapshot"]
                .clone(),
        )
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (reply_sent, sent) = tokio::sync::oneshot::channel();
        let (reset_allowed, allowed) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut socket = accept_async(stream).await.unwrap();
            assert!(matches!(
                receive(&mut socket).await,
                ClientMessage::Hello { .. }
            ));
            send(
                &mut socket,
                ServerMessage::Welcome {
                    protocol: PROTOCOL_VERSION,
                    capabilities: ServerCapabilities::new(MAX_RESPONSE_BYTES as u32, 16),
                    user: "test".into(),
                    actors: vec![initial.actor],
                    role: AccessRole::Player,
                },
            )
            .await;
            assert!(matches!(
                receive(&mut socket).await,
                ClientMessage::Request { request, .. } if matches!(*request, Request::Attach { .. })
            ));
            send(
                &mut socket,
                ServerMessage::Snapshot {
                    request_id: "attach".into(),
                    snapshot: Box::new(initial.clone()),
                },
            )
            .await;
            let ClientMessage::Request {
                request_id: pending,
                request,
            } = receive(&mut socket).await
            else {
                panic!("one original save required")
            };
            let Request::Save = *request else {
                panic!("one original save required")
            };
            send(
                &mut socket,
                ServerMessage::Update {
                    update: Box::new(StreamUpdate {
                        context: initial.context.clone(),
                        actor: initial.actor,
                        branch: initial.branch.clone(),
                        cursor: StreamCursor {
                            sequence: initial.cursor.sequence + 2,
                            tick: initial.cursor.tick,
                        },
                        body: UpdateBody::Control { has_control: false },
                    }),
                },
            )
            .await;
            let ClientMessage::Request {
                request_id: reset,
                request,
            } = receive(&mut socket).await
            else {
                panic!("one recovery request required")
            };
            let Request::Snapshot = *request else {
                panic!("one recovery request required")
            };
            let reply = if rejected {
                ServerMessage::Error {
                    scope: ErrorScope::Attached {
                        context: initial.reply_context(),
                    },
                    request_id: Some(pending),
                    code: ErrorCode::StorageFailure,
                    message: "Save rejected".into(),
                }
            } else {
                ServerMessage::Ack {
                    context: initial.reply_context(),
                    request_id: pending,
                    receipt: RequestReceipt::Immediate {
                        actor: initial.actor,
                        branch: initial.branch.clone(),
                        entry_id: None,
                    },
                }
            };
            send(&mut socket, reply).await;
            reply_sent.send(()).unwrap();
            allowed.await.unwrap();
            let mut fresh = initial;
            fresh.context.epoch += 1;
            fresh.cursor.sequence += 2;
            send(
                &mut socket,
                ServerMessage::Snapshot {
                    request_id: reset,
                    snapshot: Box::new(fresh),
                },
            )
            .await;
            if let Some(Ok(Message::Text(text))) = next_non_map_frame(&mut socket).await {
                panic!("request must not be replayed: {text}");
            }
        });
        let connection = Connection::connect(address, "token".into(), ActorId(1), "test")
            .await
            .unwrap();
        let (events, received) = mpsc::sync_channel(64);
        let mut worker = tokio::spawn(async move {
            let mut connection = connection;
            transact(&mut connection, &mut (None, false), Request::Save, &events)
                .await
                .unwrap();
            assert!(connection.is_synchronized());
        });
        sent.await.unwrap();
        assert!(
            timeout(Duration::from_millis(20), &mut worker)
                .await
                .is_err(),
            "the confirmed reply must wait for a valid stream reset"
        );
        reset_allowed.send(()).unwrap();
        worker.await.unwrap();
        server.await.unwrap();
        let statuses: Vec<_> = received
            .try_iter()
            .filter_map(|event| match event {
                Event::Status(status) | Event::Refused(status) => Some(status),
                _ => None,
            })
            .collect();
        assert!(
            !statuses
                .iter()
                .any(|status| status.contains("previous request may have completed")),
            "confirmed reply became uncertain: {statuses:?}"
        );
        assert!(
            statuses.iter().any(|status| if rejected {
                status == "The game couldn't be saved: Save rejected"
            } else {
                status == "Done."
            }),
            "original reply missing: {statuses:?}"
        );
    }
}

fn timeout_chart_snapshot() -> Snapshot {
    use chart_pages::*;
    let mut observation = tor_client_common::test_support::observation();
    observation.charts = vec![ChartSummary {
        supported: true,
        kind: ChartKind::Monsters,
        mode: ChartMode::Live,
        status: ChartStatus::Available,
        acquired_at: Some(observation.tick),
        chart: Some("timeout-sample".into()),
        latest_attempt: None,
    }];
    let snapshot = Snapshot {
        context: StreamContext {
            stream: StreamId("chart-timeout".into()),
            epoch: 0,
        },
        actor: observation.actor,
        branch: BranchId("main".into()),
        cursor: StreamCursor {
            sequence: 0,
            tick: observation.tick,
        },
        state: std::sync::Arc::new(StateView {
            snapshot: tor_protocol::SnapshotId("fixture-snapshot".into()),
            wizard_game: false,
            revision: 0,
            observation,
        }),
        readiness: Readiness {
            revision: 0,
            // This attachment is a spectator: chart reads need no action admission.
            admission: false,
            resume: vec![],
            cancel: vec![],
        },
        intentions: vec![],
        travel: None,
        has_control: false,
        history: HistoryPage {
            entries: vec![],
            older_before: None,
        },
    };
    tor_client_common::ClientState::from_snapshot(snapshot.clone()).unwrap();
    snapshot
}

#[test]
fn chart_timeout_fixture_is_read_only_and_rejects_admission_without_control() {
    let snapshot = timeout_chart_snapshot();
    assert_eq!(snapshot.state.validate(), Ok(()));
    assert!(!snapshot.has_control);
    assert!(!snapshot.readiness.admission);
    let state = tor_client_common::ClientState::from_snapshot(snapshot.clone()).unwrap();
    assert!(!state.can_admit_intention());

    // The former fixture contradicted its spectator authority. Preserve the
    // negative witness instead of relaxing the production readiness check.
    let mut malformed = snapshot;
    malformed.readiness.admission = true;
    assert_eq!(
        tor_client_common::ClientState::from_snapshot(malformed),
        Err(tor_client_common::StreamError::InconsistentState)
    );
}

#[test]
fn chart_terminal_failure_reaches_ui_even_when_next_message_is_unrelated() {
    use tor_client_common::charts::{ChartInput, ChartPages};
    let initial = timeout_chart_snapshot();
    let state = tor_client_common::ClientState::from_snapshot(initial.clone()).unwrap();
    let mut worker = ChartPages::default();
    let Some(Request::Chart { query }) = worker
        .request(ChartInput::Select(chart_pages::ChartKind::Monsters), &state)
        .unwrap()
    else {
        panic!("chart query")
    };
    worker.bind(&query, "chart-timeout", &state).unwrap();
    let mut ui = worker.clone();
    assert!(worker.reject("chart-timeout"));
    let unrelated = ServerMessage::Ack {
        context: initial.reply_context(),
        request_id: "unrelated".into(),
        receipt: RequestReceipt::Immediate {
            actor: initial.actor,
            branch: initial.branch.clone(),
            entry_id: None,
        },
    };
    let (tx, rx) = mpsc::sync_channel(8);
    publish_chart_result(true, &worker, &unrelated, &tx).unwrap();
    let Event::ChartPresentation(update) = rx.try_recv().unwrap() else {
        panic!("local failure presentation")
    };
    ui.install(update, &state).unwrap();
    assert!(!ui.loading());
    assert!(ui.lines(&state).join("\n").contains("request failed"));
    publish_chart_result(false, &worker, &unrelated, &tx).unwrap();
    assert!(
        rx.try_recv().is_err(),
        "unchanged failure must not be republished"
    );
    assert_eq!(state.reset_snapshot().unwrap(), initial);
}

#[test]
fn delayed_old_chart_error_cannot_publish_an_empty_new_load() {
    use tor_client_common::charts::{ChartInput, ChartPages};
    let snapshot = timeout_chart_snapshot();
    let state = tor_client_common::ClientState::from_snapshot(snapshot).unwrap();
    let mut charts = ChartPages::default();
    charts
        .request(ChartInput::Select(chart_pages::ChartKind::Monsters), &state)
        .unwrap();
    let query = charts.next_query().unwrap();
    charts.set_local_attempt(2);
    charts.bind(&query, "chart-new", &state).unwrap();
    let old = ServerMessage::Error {
        scope: ErrorScope::Attached {
            context: state.reply_context(),
        },
        request_id: Some("chart-old".into()),
        code: ErrorCode::StorageFailure,
        message: "Old chart failed".into(),
    };
    let (tx, rx) = mpsc::sync_channel(8);
    publish_chart_result(true, &charts, &old, &tx).unwrap();
    assert!(charts.pending("chart-new", &query));
    assert!(rx.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn silent_chart_continuation_timeout_notifies_ui_without_disconnecting_or_sending_actions() {
    use chart_pages::*;
    use tor_client_common::charts::ChartInput;
    let initial = timeout_chart_snapshot();
    let before = initial.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (continued, continuation_seen) = tokio::sync::oneshot::channel();
    let (resume, resumed) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = accept_async(stream).await.unwrap();
        assert!(matches!(
            receive(&mut socket).await,
            ClientMessage::Hello { .. }
        ));
        send(
            &mut socket,
            ServerMessage::Welcome {
                protocol: PROTOCOL_VERSION,
                capabilities: ServerCapabilities::new(MAX_RESPONSE_BYTES as u32, 16),
                user: "test".into(),
                actors: vec![initial.actor],
                role: AccessRole::Spectator,
            },
        )
        .await;
        assert!(
            matches!(receive(&mut socket).await, ClientMessage::Request { request, .. } if matches!(*request, Request::Attach { .. }))
        );
        send(
            &mut socket,
            ServerMessage::Snapshot {
                request_id: "attach".into(),
                snapshot: Box::new(initial.clone()),
            },
        )
        .await;
        let ClientMessage::Request {
            request_id,
            request,
        } = receive(&mut socket).await
        else {
            panic!("chart request")
        };
        let Request::Chart { query } = *request else {
            panic!("chart is read only")
        };
        assert_eq!(query.cursor, None);
        send(
            &mut socket,
            ServerMessage::ChartPage {
                context: initial.reply_context(),
                request_id,
                page: Box::new(ChartPage {
                    player: None,
                    context: query.context.clone(),
                    branch: query.branch.clone(),
                    base: query.base.clone(),
                    chart: query.chart.clone(),
                    kind: ChartKind::Monsters,
                    mode: ChartMode::Live,
                    acquired_at: initial.cursor.tick,
                    total_components: 1,
                    total_records: 2,
                    start: 0,
                    next: Some(1),
                    records: vec![ChartRecord::Component(ChartComponent {
                        component: 0,
                        alignment: ChartAlignment::Aligned,
                    })],
                }),
            },
        )
        .await;
        let ClientMessage::Request { request, .. } = receive(&mut socket).await else {
            panic!("chart continuation")
        };
        assert!(matches!(*request, Request::Chart { query } if query.cursor == Some(1)));
        continued.send(()).unwrap();
        // Silence until the UI has actually received its local timeout event.
        resumed.await.unwrap();
        send(
            &mut socket,
            ServerMessage::Ack {
                context: initial.reply_context(),
                request_id: "still-connected".into(),
                receipt: RequestReceipt::Immediate {
                    actor: initial.actor,
                    branch: initial.branch,
                    entry_id: None,
                },
            },
        )
        .await;
        if let Some(Ok(Message::Text(text))) = next_non_map_frame(&mut socket).await {
            panic!("timeout must not send an action, snapshot request, or replay: {text}");
        }
    });
    let mut connection = Connection::connect(address, "token".into(), before.actor, "test")
        .await
        .unwrap();
    let request = connection
        .charts
        .request(ChartInput::Select(ChartKind::Monsters), &connection.state)
        .unwrap()
        .unwrap();
    let Request::Chart {
        query: expected_query,
    } = &request
    else {
        panic!("chart query")
    };
    let mut expected_query = expected_query.clone();
    expected_query.cursor = Some(1);
    connection.charts.set_local_attempt(7);
    connection.request(request).await.unwrap();
    let (events, received) = mpsc::sync_channel(64);
    let mut shown = (None, false);
    assert!(
        matches!(next(&mut connection, &mut shown, &events).await.unwrap(), ServerMessage::ChartPage { page, .. } if page.next == Some(1))
    );
    assert!(connection.charts.loading());
    let worker = tokio::spawn(async move {
        let message = next_with_chart_timeout(
            &mut connection,
            &mut shown,
            &events,
            Duration::from_millis(50),
        )
        .await
        .unwrap();
        assert!(
            matches!(message, ServerMessage::Ack { request_id, .. } if request_id == "still-connected")
        );
        assert!(connection.is_synchronized());
        assert!(!connection.charts.loading());
        assert_eq!(connection.charts.selected(), None);
        assert_eq!(connection.state.reset_snapshot().unwrap(), before);
        connection.close().await.unwrap();
    });
    continuation_seen.await.unwrap();
    let cancelled = tokio::task::spawn_blocking(move || loop {
        match received.recv_timeout(Duration::from_secs(2)).unwrap() {
            Event::ChartCancelled { query, attempt } => {
                assert_eq!(attempt, Some(7));
                break query;
            }
            Event::Palette(_) => {}
            _ => panic!("unexpected chart continuation presentation"),
        }
    })
    .await
    .unwrap();
    assert_eq!(cancelled, expected_query);
    resume.send(()).unwrap();
    worker.await.unwrap();
    server.await.unwrap();
}

#[tokio::test]
async fn rogue_quit_ignores_interim_picture_and_retries_after_storage_failure() {
    let mut initial = timeout_chart_snapshot();
    initial.has_control = true;
    initial.readiness.admission = true;
    let actor = initial.actor;
    let branch = initial.branch.clone();
    let mut terminal = initial.clone();
    terminal.context = terminal.context.next_reset().unwrap();
    terminal.has_control = false;
    terminal.readiness.admission = false;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = accept_async(stream).await.unwrap();
        assert!(matches!(
            receive(&mut socket).await,
            ClientMessage::Hello { .. }
        ));
        send(
            &mut socket,
            ServerMessage::Welcome {
                protocol: PROTOCOL_VERSION,
                capabilities: ServerCapabilities::new(MAX_RESPONSE_BYTES as u32, 16),
                user: "test".into(),
                actors: vec![actor],
                role: AccessRole::Player,
            },
        )
        .await;
        assert!(
            matches!(receive(&mut socket).await, ClientMessage::Request { request, .. }
            if matches!(*request, Request::Attach { .. }))
        );
        send(
            &mut socket,
            ServerMessage::Snapshot {
                request_id: "attach".into(),
                snapshot: Box::new(initial),
            },
        )
        .await;
        let first = receive(&mut socket).await;
        let ClientMessage::Request {
            request_id,
            request,
        } = &first
        else {
            panic!("expected quit request");
        };
        assert!(matches!(
            &**request,
            Request::Command {
                command: tor_protocol::Command::ConfirmRogueQuit {},
                ..
            }
        ));
        send(
            &mut socket,
            ServerMessage::Snapshot {
                request_id: "terminal-picture".into(),
                snapshot: Box::new(terminal.clone()),
            },
        )
        .await;
        let receipt = |entry_id| RequestReceipt::Immediate {
            actor,
            branch: terminal.branch.clone(),
            entry_id,
        };
        // Neither another command's commit nor ordinary Save's entry-less
        // confirmation can complete a quit.
        for (id, entry) in [
            ("other", Some(EntryId("2".into()))),
            (request_id.as_str(), None),
        ] {
            send(
                &mut socket,
                ServerMessage::Ack {
                    context: terminal.reply_context(),
                    request_id: id.into(),
                    receipt: receipt(entry),
                },
            )
            .await;
        }
        send(
            &mut socket,
            ServerMessage::Error {
                scope: ErrorScope::Attached {
                    context: terminal.reply_context(),
                },
                request_id: Some(request_id.clone()),
                code: ErrorCode::StorageFailure,
                message: "writer blocked".into(),
            },
        )
        .await;
        assert_eq!(receive(&mut socket).await, first);
        send(
            &mut socket,
            ServerMessage::Ack {
                context: terminal.reply_context(),
                request_id: request_id.clone(),
                receipt: receipt(Some(EntryId("3".into()))),
            },
        )
        .await;
    });
    let mut connection = Connection::connect(address, "token".into(), actor, "test")
        .await
        .unwrap();
    let (tx, events) = mpsc::sync_channel(32);
    let mut palette = (None, false);
    let mut pending = None;
    let input = connection.state.input_context();
    let reply = confirm_rogue_quit(
        &mut connection,
        &mut palette,
        &mut pending,
        &input,
        &branch,
        &tx,
    )
    .await;
    assert_eq!(reply, RogueQuitReply::Retry("writer blocked".into()));
    assert!(pending.is_some());
    assert!(!connection.state.has_control());
    assert!(events
        .try_iter()
        .any(|event| matches!(event, Event::Snapshot(_))));
    let current = connection.state.input_context();
    assert_ne!(input, current);
    assert_eq!(
        confirm_rogue_quit(
            &mut connection,
            &mut palette,
            &mut pending,
            &current,
            &branch,
            &tx
        )
        .await,
        RogueQuitReply::Confirmed,
    );
    assert!(pending.is_none());
    server.await.unwrap();
}

#[tokio::test]
async fn saved_map_catalog_reply_correlates_before_older_chart_request() {
    use chart_pages::*;
    use tor_client_common::charts::ChartPages;

    let initial = timeout_chart_snapshot();
    let expected = initial.clone();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = accept_async(stream).await.unwrap();
        assert!(matches!(
            receive(&mut socket).await,
            ClientMessage::Hello { .. }
        ));
        send(
            &mut socket,
            ServerMessage::Welcome {
                protocol: PROTOCOL_VERSION,
                capabilities: ServerCapabilities::new(MAX_RESPONSE_BYTES as u32, 16),
                user: "test".into(),
                actors: vec![initial.actor],
                role: AccessRole::Spectator,
            },
        )
        .await;
        assert!(
            matches!(receive(&mut socket).await, ClientMessage::Request { request, .. }
            if matches!(*request, Request::Attach { .. }))
        );
        send(
            &mut socket,
            ServerMessage::Snapshot {
                request_id: "attach".into(),
                snapshot: Box::new(initial.clone()),
            },
        )
        .await;
        let ClientMessage::Request {
            request_id,
            request,
        } = receive(&mut socket).await
        else {
            panic!("saved map catalog request")
        };
        let Request::SavedMappings { query } = *request else {
            panic!("expected read-only catalog request")
        };
        for (id, token) in [
            ("previous-catalog".to_owned(), "ignored-map"),
            (request_id, "older-map"),
        ] {
            send(
                &mut socket,
                ServerMessage::SavedMappings {
                    context: initial.reply_context(),
                    request_id: id,
                    catalog: Box::new(SavedMappingCatalog {
                        request: query.clone(),
                        entries: vec![SavedMappingEntry {
                            chart: token.into(),
                            acquired_at: 0,
                            label: None,
                        }],
                    }),
                },
            )
            .await;
        }
        let ClientMessage::Request {
            request_id,
            request,
        } = receive(&mut socket).await
        else {
            panic!("saved chart request")
        };
        let Request::Chart { query } = *request else {
            panic!("expected saved chart geometry request")
        };
        assert_eq!(query.chart, "older-map");
        send(
            &mut socket,
            ServerMessage::ChartPage {
                context: initial.reply_context(),
                request_id,
                page: Box::new(ChartPage {
                    player: None,
                    context: query.context,
                    branch: query.branch,
                    base: query.base,
                    chart: query.chart,
                    kind: ChartKind::Mapping,
                    mode: ChartMode::Historical,
                    acquired_at: 0,
                    total_components: 1,
                    total_records: 2,
                    start: 0,
                    next: None,
                    records: vec![
                        ChartRecord::Component(ChartComponent {
                            component: 0,
                            alignment: ChartAlignment::Aligned,
                        }),
                        ChartRecord::Row(ChartRow {
                            component: 0,
                            position: Some([1, 0, 0]),
                            mark: ChartMark::Mapping {
                                fact: MappingMark::Doorway,
                            },
                        }),
                    ],
                }),
            },
        )
        .await;
        if let Some(Ok(Message::Text(text))) = next_non_map_frame(&mut socket).await {
            panic!("catalog and selection are read only: {text}");
        }
    });
    let mut connection = Connection::connect(address, "token".into(), expected.actor, "test")
        .await
        .unwrap();
    let query = ChartPages::saved_mapping_query(&connection.state);
    let (tx, _rx) = mpsc::sync_channel(32);
    let mut shown = (None, false);
    let catalog = read_saved_maps(&mut connection, &mut shown, &query, &tx)
        .await
        .unwrap();
    assert_eq!(catalog.entries[0].chart, "older-map");
    let geometry = ChartQuery {
        context: query.context,
        branch: query.branch,
        base: query.base,
        chart: catalog.entries[0].chart.clone(),
        cursor: None,
    };
    connection
        .request(Request::Chart { query: geometry })
        .await
        .unwrap();
    assert!(matches!(
        next(&mut connection, &mut shown, &tx).await.unwrap(),
        ServerMessage::ChartPage { .. }
    ));
    assert_eq!(
        connection.charts.display().unwrap().rows[0].position,
        Some([1, 0, 0])
    );
    assert_eq!(connection.state.reset_snapshot().unwrap(), expected);
    connection.close().await.unwrap();
    server.await.unwrap();
}
