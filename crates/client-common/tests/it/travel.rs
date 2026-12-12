use tor_client_common::{ClientState, StreamError};
use tor_protocol::*;

fn state() -> ClientState {
    ClientState::from_snapshot(serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":false,"resume":[],"cancel":[]},"context":super::stream_context(0),
        "actor":"1","branch":"branch","cursor":{"sequence":"0","tick":"0"},"has_control":true, "intentions":[],"travel":null,
        "history":{"entries":[],"older_before":null},
        "state":{"snapshot":"fixture", "wizard_game":false,"revision":"0","observation":{"actor":"1","self_target":tor_protocol::ActorTarget::from_digest([1; 32]),"tick":"0","position":{"x":0,"y":0,"z":0},"places":[],"visible_cells":[],"ground_items":[],"inventory":[],"charts":[],"linked_holds":[],"public_effects":[],"visible_actors":[],"ready":true}}
    })).unwrap()).unwrap()
}
fn update(sequence: u64, steps: u64, phase: TravelPhase, entry: bool) -> StreamUpdate {
    StreamUpdate {
        context: super::stream_context(0),
        actor: ActorId(1),
        branch: BranchId("branch".into()),
        cursor: StreamCursor { sequence, tick: 0 },
        body: UpdateBody::Travel {
            obstruction: None,
            status: TravelStatus {
                id: EntryId("trip".into()),
                destination: "cell".into(),
                completed_steps: steps,
                phase,
            },
            entry: entry.then(|| {
                Box::new(HistoryEntry {
                    narration: vec![],
                    id: EntryId("trip".into()),
                    branch: BranchId("branch".into()),
                    actor: ActorId(1),
                    tick: 0,
                    author: Author::User {
                        user: "player".into(),
                    },
                    audience: Audience::Actor,
                    content: HistoryContent::Travel {
                        destination: "cell".into(),
                    },
                })
            }),
        },
    }
}
#[test]
fn ordered_travel_status_is_separate_from_action_revisions_and_rejects_regression() {
    let mut client = state();
    let before = client.clone();
    assert_eq!(
        client.apply(update(1, 0, TravelPhase::Active, false)),
        Err(StreamError::InconsistentState)
    );
    assert_eq!(client, before);
    client
        .apply(update(1, 0, TravelPhase::Active, true))
        .unwrap();
    client
        .apply(update(2, 1, TravelPhase::Active, false))
        .unwrap();
    assert_eq!(client.state().revision, 0);
    assert_eq!(client.history().len(), 1);
    let before = client.clone();
    assert_eq!(
        client.apply(update(3, 0, TravelPhase::Active, false)),
        Err(StreamError::InconsistentState)
    );
    assert_eq!(client, before);
    client
        .apply(update(3, 1, TravelPhase::Hazard, false))
        .unwrap();
    let before = client.clone();
    assert_eq!(
        client.apply(update(4, 1, TravelPhase::Active, false)),
        Err(StreamError::InconsistentState)
    );
    assert_eq!(client, before);
    let reset = serde_json::from_value(serde_json::json!({
        "readiness":{"revision":"0","admission":false,"resume":[],"cancel":[]},"context":super::stream_context(0),
        "actor":"1","branch":"rewound","cursor":{"sequence":"0","tick":"0"},"has_control":true, "intentions":[],"travel":null,
        "history":{"entries":[],"older_before":null},"state":client.state()
    })).unwrap();
    super::reset_snapshot(&mut client, reset).unwrap();
    assert!(client.travel().is_none());
}

#[test]
fn obstruction_applies_only_on_the_current_controlled_blocked_step_and_is_not_retained() {
    let mut client = state();
    client
        .apply(update(1, 0, TravelPhase::Active, true))
        .unwrap();
    client
        .apply(update(2, 1, TravelPhase::Active, false))
        .unwrap();

    let blocked = update(3, 1, TravelPhase::Blocked, false);
    let plain = serde_json::to_value(&blocked).unwrap();
    assert!(plain["body"].get("obstruction").is_none());
    let mut explained = plain;
    explained["body"]["obstruction"] = serde_json::json!("closed_door");
    let explained: StreamUpdate = serde_json::from_value(explained).unwrap();

    let mut neutral = client.clone();
    neutral.apply(blocked).unwrap();

    let mut not_controller = client.clone();
    not_controller
        .apply(StreamUpdate {
            body: UpdateBody::Control { has_control: false },
            ..explained.clone()
        })
        .unwrap();
    let mut late = explained.clone();
    late.cursor.sequence += 1;
    assert_eq!(
        not_controller.apply(late.clone()),
        Err(StreamError::InconsistentState)
    );

    for (phase, id, steps) in [
        (TravelPhase::Active, "trip", 1),
        (TravelPhase::Blocked, "other", 1),
        (TravelPhase::Blocked, "trip", 2),
    ] {
        let mut invalid = explained.clone();
        let UpdateBody::Travel { status, .. } = &mut invalid.body else {
            unreachable!()
        };
        status.phase = phase;
        status.id = EntryId(id.into());
        status.completed_steps = steps;
        let before = client.clone();
        assert_eq!(client.apply(invalid), Err(StreamError::InconsistentState));
        assert_eq!(client, before);
    }
    client.apply(explained).unwrap();
    assert_eq!(
        client, neutral,
        "the event-time cause is not stored in the client"
    );
    assert_eq!(client.apply(late), Err(StreamError::InconsistentState));
    assert_eq!(client, neutral);
}
