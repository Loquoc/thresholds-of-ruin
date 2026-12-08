use super::*;
use tor_protocol::{AccessRole, ActorId, ErrorCode, ServerMessage};

fn open_engine() -> (tempfile::TempDir, rusqlite::Connection, crate::Engine) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stalled.db");
    let engine = crate::Engine::open_with_policy(
        &path,
        crate::Scenario::two_room(42),
        crate::SavePolicy {
            target_interval: Duration::from_millis(1),
            max_unsaved_age: Duration::from_millis(1),
            idle_interval: Duration::ZERO,
            checkpoint_interval: 0,
            ..crate::SavePolicy::default()
        },
    )
    .unwrap();
    let lock = rusqlite::Connection::open(path).unwrap();
    (dir, lock, engine)
}

fn connect(service: &mut Service, user: &str) -> Connection {
    let mut client = service
        .connect(
            &Account {
                user: user.into(),
                token: "test".into(),
                role: AccessRole::Player,
                actors: [ActorId(1)].into(),
            },
            "test".into(),
        )
        .unwrap();
    assert!(matches!(
        client.messages.try_recv().unwrap(),
        ServerMessage::Welcome { .. }
    ));
    client
}

fn attach(service: &mut Service, client: &mut Connection) -> tor_protocol::Snapshot {
    service.handle(
        client.id,
        "attach".into(),
        Request::Attach { actor: ActorId(1) },
    );
    let mut snapshot = None;
    while let Ok(message) = client.messages.try_recv() {
        if let ServerMessage::Snapshot {
            snapshot: value, ..
        } = message
        {
            snapshot = Some(*value);
        }
    }
    snapshot.expect("attached snapshot")
}

fn annotation(snapshot: &tor_protocol::Snapshot, text: &str) -> Request {
    Request::Command {
        context: snapshot.reply_context().input,
        branch: snapshot.branch.clone(),
        command: tor_protocol::Command::Annotate {
            anchor: tor_protocol::Anchor::State {
                snapshot: snapshot.state.snapshot.clone(),
            },
            text: text.into(),
            source: tor_protocol::ClientSource::User,
            audience: tor_protocol::Audience::Private,
            category: tor_protocol::AnnotationCategory::Note,
        },
    }
}

#[test]
fn overdue_saving_replays_receipts_and_rejects_fresh_writes() {
    let (_dir, lock, engine) = open_engine();
    let mut service = Service::new(engine);
    let mut original = connect(&mut service, "original");
    let snapshot = attach(&mut service, &mut original);
    let accepted = annotation(&snapshot, "accepted before overload");
    service.handle(original.id, "accepted".into(), accepted.clone());
    let accepted_output: Vec<_> =
        std::iter::from_fn(|| original.messages.try_recv().ok()).collect();
    let receipt = accepted_output
        .iter()
        .find_map(|message| match message {
            ServerMessage::Ack {
                receipt,
                request_id,
                ..
            } if request_id == "accepted" => Some(receipt.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!("positive accepted receipt before overload: {accepted_output:?}")
        });
    let store = service.flush_handle().unwrap();
    store.flush().unwrap();
    // Establish the accepted retry fixture before starting the locked write,
    // independently of SQLite's two-second worker busy timeout.
    lock.execute_batch("BEGIN IMMEDIATE").unwrap();
    service.handle(
        original.id,
        "pending".into(),
        annotation(&snapshot, "pending write"),
    );
    assert!(std::iter::from_fn(|| original.messages.try_recv().ok()).any(|message|
        matches!(message, ServerMessage::Ack { request_id, .. } if request_id == "pending")));
    std::thread::sleep(Duration::from_millis(5));
    assert!(service.saving_overdue());
    service.handle(original.id, "accepted".into(), accepted);
    assert!(std::iter::from_fn(|| original.messages.try_recv().ok()).any(|message|
        matches!(message, ServerMessage::Ack { receipt: prior, .. } if prior == receipt)));

    let before = store.status().accepted_sequence;
    for request in [
        annotation(&snapshot, "later"),
        Request::CommitAttachment {
            upload_id: "new-upload".into(),
        },
    ] {
        service.handle(original.id, "blocked".into(), request);
        assert!(
            matches!(original.messages.try_recv().unwrap(), ServerMessage::Error {
            request_id: Some(id), code: ErrorCode::SaveBehind, ..
        } if id == "blocked")
        );
    }
    lock.execute_batch("ROLLBACK").unwrap();
    store.flush().unwrap();
    assert_eq!(store.status().durable_sequence, before);
    service.handle(
        original.id,
        "fresh".into(),
        annotation(&snapshot, "after recovery"),
    );
    assert_eq!(store.status().accepted_sequence, before + 1);
}
