use super::*;
use tor_client_common::ClientState;

#[test]
fn only_this_turns_correlated_save_refusal_can_mean_no_turn_was_taken() {
    use tor_client_common::compositor::Settled;
    let state = client();
    let mut boundary = SettleBoundary::new("this-turn", Until::Acted, false);
    let error = |id: Option<&str>, code| ServerMessage::Error {
        scope: ErrorScope::Attached {
            context: state.reply_context(),
        },
        request_id: id.map(str::to_string),
        code,
        message: "same words".into(),
    };
    for (request, code, is_turn, saving) in [
        (Some("another-turn"), ErrorCode::SaveBehind, true, false),
        (Some("this-turn"), ErrorCode::SaveBehind, false, false),
        (Some("this-turn"), ErrorCode::InvalidAction, true, false),
        (Some("this-turn"), ErrorCode::SaveBehind, true, true),
    ] {
        let report = error(request, code);
        let result = boundary.observe(&state, false, false, &report);
        let feedback =
            command_feedback(Event::Status("same words".into()), is_turn, result.as_ref());
        assert_eq!(matches!(feedback, Event::SaveRefused(_)), saving);
    }
    let unrelated = Settled::Rejected {
        code: ErrorCode::SaveBehind,
        detail: None,
    };
    assert!(matches!(
        command_feedback(Event::Status("same words".into()), true, Some(&unrelated)),
        Event::Status(_)
    ));
    let warning = error(None, ErrorCode::StorageFailure);
    let refusal = error(Some("this-turn"), ErrorCode::StorageFailure);
    assert!(matches!(server_status(&warning), Some(Event::StorageWarning(s)) if s == "same words"));
    assert!(matches!(server_status(&refusal), Some(Event::Status(s)) if s == "same words"));
}

#[test]
fn a_save_advisory_is_not_confirmation_that_a_queued_action_stopped() {
    use tor_client_common::compositor::Settled;
    let mut state = client();
    let mut boundary = SettleBoundary::new("stow", Until::Acted, false);
    let mut notice = QueuedNotice::default();
    let queue = |state: &mut ClientState, phase| {
        let update = StreamUpdate {
            context: state.context().clone(),
            actor: state.actor(),
            branch: state.branch().clone(),
            cursor: StreamCursor {
                sequence: state.cursor().sequence + 1,
                tick: 0,
            },
            body: UpdateBody::Intention {
                status: IntentionStatus {
                    actor: state.actor(),
                    branch: state.branch().clone(),
                    intention: IntentionId("remove".into()),
                    entry_id: EntryId("sling".into()),
                    phase,
                },
                failure: None,
            },
        };
        state.apply(update.clone()).unwrap();
        ServerMessage::Update {
            update: Box::new(update),
        }
    };
    let queued = queue(&mut state, IntentionPhase::Queued);
    let ack = ServerMessage::Ack {
        request_id: "stow".into(),
        context: state.reply_context(),
        receipt: RequestReceipt::Admitted {
            actor: state.actor(),
            branch: state.branch().clone(),
            intention: IntentionId("remove".into()),
            entry_id: EntryId("sling".into()),
            phase: IntentionPhase::Queued,
        },
    };
    let error = |code| ServerMessage::Error {
        request_id: None,
        scope: ErrorScope::Attached {
            context: state.reply_context(),
        },
        code,
        message: "same words".into(),
    };
    let warning = error(ErrorCode::StorageFailure);
    let paused = ServerMessage::Waiting { on: Waiting::You };
    for message in [&queued, &ack, &warning] {
        assert_eq!(
            boundary.observe(&state, false, notice.deferred(&state, message), message),
            None
        );
    }
    assert!(boundary.silence(&state).is_err());
    assert!(QueuedNotice::default().deferred(&state, &error(ErrorCode::InvalidArchive)));
    let mut stopped = QueuedNotice::default();
    assert!(!stopped.deferred(&state, &warning));
    assert_eq!(
        boundary.observe(&state, false, stopped.deferred(&state, &paused), &paused),
        Some(Settled::Deferred)
    );

    let started = queue(&mut state, IntentionPhase::Started);
    assert!(!notice.deferred(&state, &started));
    assert!(!notice.deferred(&state, &paused));
}

#[test]
fn pacing_does_not_bury_a_pickup_or_remove_matching_authored_words() {
    use tor_client_common::narration::{Line, Topic};
    let line = |topic, text: &str| Line {
        topic,
        text: text.into(),
        basic_attack: None,
    };
    let result = gameplay_narration(&[
        line(Topic::Discovery, "You must wait."),
        line(Topic::Pacing, "You must wait."),
        line(Topic::Finished, "You pick up the teal potion."),
        line(Topic::Pacing, "You can act again."),
    ]);
    assert_eq!(result, ["You must wait.", "You pick up the teal potion."]);
}

fn client() -> ClientState {
    let snapshot = serde_json::from_value(serde_json::json!({
        "context":{"stream":"test","epoch":"0"}, "actor":"1", "branch":"test",
        "cursor":{"sequence":"0","tick":"0"},
        "readiness":{"revision":"0","admission":true,"resume":[],"cancel":[]},
        "intentions":[], "has_control":true, "history":{"entries":[],"older_before":null},
        "state":{"snapshot":"origin","revision":"0","wizard_game":false,"observation":{
            "actor":"1","tick":"0","self_target":ActorTarget::from_digest([1;32]),
            "position":{"x":0,"y":0,"z":0},"ready":true,
            "visible_cells":[],"ground_items":[],"inventory":[],"visible_actors":[],
            "places":[],"charts":[],"linked_holds":[],"public_effects":[]
        }}
    }))
    .unwrap();
    ClientState::from_snapshot(snapshot).unwrap()
}

#[test]
fn a_late_step_picture_keeps_input_closed_but_nonvisual_updates_need_no_picture() {
    use crate::test_support::input;
    let mut state = client();
    let update = |s: &ClientState, body| StreamUpdate {
        context: s.context().clone(),
        branch: s.branch().clone(),
        actor: s.actor(),
        cursor: StreamCursor {
            sequence: s.cursor().sequence + 1,
            tick: 100,
        },
        body,
    };
    let outcome = |s: &ClientState, visual_changed| {
        update(
            s,
            UpdateBody::Outcome {
                event: None,
                visual_changed,
                facts: OutcomeFacts {
                    self_target: s.state().observation.self_target,
                    actor_names: vec![],
                    status: None,
                    facts: vec![],
                },
            },
        )
    };
    state.apply(outcome(&state, false)).unwrap();
    assert!(picture_delay(&state, false).is_none());
    let (mut network, mut commands, tx) = Network::channels();
    tx.send(Event::Ready).unwrap();
    network.next_event().unwrap();
    network
        .try_command(input(Cmd::Move(Direction::East)))
        .unwrap();
    commands.try_recv().unwrap();
    state.apply(outcome(&state, true)).unwrap();
    assert!(state.can_admit_intention() && !state.observation_current());
    assert!(matches!(
        picture_delay(&state, true),
        Some(Event::JourneyDelayed)
    ));
    for _ in 0..2 {
        tx.send(picture_delay(&state, false).unwrap()).unwrap();
        assert!(matches!(network.next_event(), Ok(Event::PictureDelayed)));
        assert!(network
            .try_command(input(Cmd::Move(Direction::East)))
            .is_err());
        assert!(commands.try_recv().is_err());
    }
    let mut picture = state.state().clone();
    picture.snapshot = SnapshotId("new-cell".into());
    picture.revision += 1;
    picture.observation.tick = 100;
    state
        .apply(update(
            &state,
            UpdateBody::Observation {
                state: std::sync::Arc::new(picture),
                event: None,
            },
        ))
        .unwrap();
    assert!(picture_delay(&state, false).is_none());
    tx.send(Event::View(Box::new(crate::test_support::view(2))))
        .unwrap();
    tx.send(Event::Ready).unwrap();
    assert!(matches!(
        network.frame_events().as_slice(),
        [Event::View(_)]
    ));
    assert!(network.try_command(input(Cmd::Wait)).is_err());
    assert!(matches!(network.frame_events().as_slice(), [Event::Ready]));
    network.try_command(input(Cmd::Wait)).unwrap();
    commands.try_recv().unwrap();
}

#[test]
fn an_accepted_walk_stays_busy_across_silence_but_yields_to_another_player() {
    use crate::test_support::input;
    use tor_client_common::compositor::Settled;
    let state = client();
    let id = EntryId("walk".into());
    let ack = ServerMessage::Ack {
        context: state.reply_context(),
        request_id: "go".into(),
        receipt: RequestReceipt::Immediate {
            actor: state.actor(),
            branch: state.branch().clone(),
            entry_id: Some(id.clone()),
        },
    };
    let (mut network, mut commands, tx) = Network::channels();
    tx.send(Event::Ready).unwrap();
    network.next_event().unwrap();
    network
        .try_command(input(Cmd::Travel("hall".into())))
        .unwrap();
    commands.try_recv().unwrap();
    let mut boundary = SettleBoundary::new("go", Until::Journey, false);
    assert!(matches!(
        delay_notice(&boundary, &state),
        Some(Event::JourneyDelayed)
    ));
    assert_eq!(boundary.observe(&state, false, false, &ack), None);
    assert_eq!(
        boundary.silence(&state),
        Ok(Settled::Journey(TravelPhase::Active))
    );
    for _ in 0..2 {
        let notice = delay_notice(&boundary, &state).expect("the journey is still active");
        tx.send(notice).unwrap();
        assert!(matches!(network.next_event(), Ok(Event::JourneyDelayed)));
        assert!(network.travelling);
        assert!(network.try_command(input(Cmd::Wait)).is_err());
        assert!(commands.try_recv().is_err());
        assert_eq!(boundary.receipt(), Some(&id));
    }
    let yield_turn = ServerMessage::Waiting {
        on: Waiting::Others,
    };
    assert_eq!(
        boundary.observe(&state, false, false, &yield_turn),
        Some(Settled::Waiting(None))
    );
}

#[test]
fn appending_strikes_to_an_open_span_survives_both_projection_and_folding() {
    let state = client();
    let actor = ActorTarget::from_digest([3; 32]);
    let opening = OutcomeFact::Activity {
        actor,
        started_at: 0,
        activity: ActivityKind::Move {
            from: None,
            to: None,
        },
    };
    let strike = |ordinal| OutcomeFact::Combat {
        basic_attack: false,
        event: CombatEventView::Ability {
            caster: Some(actor),
            target: None,
            ability: ContentRef {
                id: "claw".into(),
                name: "Claw".into(),
            },
            outcome: AbilityOutcome::Miss,
            strike: Some(ordinal),
            prose: None,
        },
    };
    let mut composer = Composer::new();
    let mut folded: Option<Box<View>> = None;
    for (i, facts) in [vec![opening], vec![strike(0)], vec![strike(1)], vec![]]
        .into_iter()
        .enumerate()
    {
        let sequence = i as u64 + 1;
        let message = ServerMessage::Update {
            update: Box::new(StreamUpdate {
                context: state.context().clone(),
                branch: state.branch().clone(),
                actor: state.actor(),
                cursor: StreamCursor {
                    sequence,
                    tick: sequence,
                },
                body: UpdateBody::Outcome {
                    event: None,
                    visual_changed: true,
                    facts: OutcomeFacts {
                        self_target: state.state().observation.self_target,
                        actor_names: vec![],
                        status: None,
                        facts,
                    },
                },
            }),
        };
        let mut next = Box::new(crate::test_support::view(sequence));
        next.activity = composer.record(&state, &message);
        if i < 3 {
            assert_eq!(
                next.activity.spans.len(),
                1,
                "new strikes need a new report even with the same end"
            );
            assert_eq!(next.activity.spans[0].1.strikes.len(), i);
        } else {
            assert!(next.activity.spans.is_empty(), "unchanged spans stay quiet");
        }
        folded = Some(match folded {
            None => next,
            Some(previous) => {
                assert!(mergeable(&previous, &next));
                merge(previous, next)
            }
        });
    }
    let spans = folded.unwrap().activity.spans;
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].1.end, SpanEnd::Open);
    assert_eq!(
        spans[0]
            .1
            .strikes
            .iter()
            .map(|s| s.ordinal)
            .collect::<Vec<_>>(),
        [Some(0), Some(1)]
    );
}

#[test]
fn folded_views_preserve_disclosed_item_work_in_order() {
    use tor_client_3d_model::WorkCue;
    let a = ItemTarget::from_digest([4; 32]);
    let b = ItemTarget::from_digest([5; 32]);
    let mut older = Box::new(crate::test_support::view(1));
    let mut newer = Box::new(crate::test_support::view(2));
    let take = WorkCue::Took {
        item: a,
        result: b,
        quantity: 1,
        sequence: 1,
    };
    let drop = WorkCue::Dropped {
        item: b,
        result: b,
        quantity: 1,
        sequence: 2,
    };
    older.work.push(take);
    newer.work.push(drop);
    assert!(mergeable(&older, &newer));
    assert_eq!(merge(older, newer).work, [take, drop]);
}
