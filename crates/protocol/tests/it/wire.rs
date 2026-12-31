use tor_protocol::*;

#[test]
fn client_message_envelopes_keep_a_bounded_inline_footprint() {
    // The envelope needs room for Hello's two strings, protocol and tag;
    // growing gameplay payloads must not grow every queued message inline.
    let limit = 8 * std::mem::size_of::<usize>();
    assert!(
        std::mem::size_of::<ClientMessage>() <= limit,
        "client envelope exceeds its {limit}-byte inline budget: {}",
        std::mem::size_of::<ClientMessage>()
    );
}

#[test]
fn history_actions_keep_the_event_out_of_the_inline_footprint() {
    // Keep the action inline, with only a pointer and tag for its event;
    // duplicating the full action-sized event bloats every history entry.
    let limit = std::mem::size_of::<Action>() + 2 * std::mem::size_of::<usize>();
    assert!(
        std::mem::size_of::<HistoryContent>() <= limit,
        "history content exceeds its {limit}-byte inline budget: {}",
        std::mem::size_of::<HistoryContent>()
    );
}

#[test]
fn history_actions_preserve_the_tagged_wire_shape_and_validate_event_payload() {
    let source = r#"{"type":"action","action":{"type":"wait"},"event":{"type":"item_started","action":{"type":"wait"}}}"#;
    let content: HistoryContent = serde_json::from_str(source).unwrap();
    assert!(
        matches!(&content, HistoryContent::Action { action: Action::Wait, event }
        if matches!(event.as_ref(), Event::ItemStarted { action: Action::Wait }))
    );
    assert_eq!(serde_json::to_string(&content).unwrap(), source);

    let canonical: serde_json::Value = serde_json::from_str(source).unwrap();
    for invalid_event in [
        serde_json::Value::Null,
        serde_json::json!({"type":"item_started"}),
        serde_json::json!({"type":"item_started","action":{"type":"wait"},"extra":true}),
        serde_json::json!({"type":"item_started","action":["wait"]}),
    ] {
        let mut invalid = canonical.clone();
        invalid["event"] = invalid_event;
        assert!(
            serde_json::from_value::<HistoryContent>(invalid.clone()).is_err(),
            "invalid history event: {invalid}"
        );
    }
    let mut missing = canonical;
    missing.as_object_mut().unwrap().remove("event");
    assert!(serde_json::from_value::<HistoryContent>(missing).is_err());
}

#[test]
fn current_wire_protocol_revision_is_explicitly_pinned() {
    assert_eq!(PROTOCOL_VERSION, 98);
}

#[test]
fn error_scope_distinguishes_transport_unattached_and_disclosed_host_errors_strictly() {
    for scope in [
        serde_json::json!({"type":"transport"}),
        serde_json::json!({"type":"unattached"}),
        serde_json::json!({"type":"attached", "context": {"snapshot":"fixture", "input":{"stream":{"stream":"attachment","epoch":"1"},"readiness_revision":"2"},
            "actor":"1","branch":"current","cursor":{"sequence":"3","tick":"0"},"revision":"0" }}),
    ] {
        let value = serde_json::json!({"type":"error","scope":scope,"request_id":null,"code":"invalid_request","message":"Rejected"});
        let message: ServerMessage = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(message).unwrap(), value);
    }
    for invalid in [
        serde_json::json!({"type":"attached"}),
        serde_json::json!({"type":"unattached","actor":"1"}),
        serde_json::json!({"type":"transport","context":null}),
        serde_json::json!({"type":"unknown"}),
    ] {
        assert!(
            serde_json::from_value::<ErrorScope>(invalid.clone()).is_err(),
            "invalid scope: {invalid}"
        );
    }
}

#[test]
fn errors_require_explicit_scope_instead_of_an_implicit_attachment() {
    let error = serde_json::json!({"type":"error", "request_id":null, "code":"invalid_request", "message":"Rejected"});
    assert!(
        serde_json::from_value::<ServerMessage>(error).is_err(),
        "an error must explicitly name its scope"
    );
}

#[test]
fn successful_replies_require_the_current_disclosed_context() {
    for reply in [
        serde_json::json!({"type":"ack", "request_id":"operation", "receipt": {
            "type":"immediate", "actor":"1", "branch":"original", "entry_id":null }}),
        serde_json::json!({"type":"history", "request_id":"query", "page":{"entries":[], "older_before":null}}),
        serde_json::json!({"type":"palette", "request_id":null, "palette":{"revision":"1", "body":{"type":"full", "assets":[]}}}),
    ] {
        assert!(
            serde_json::from_value::<ServerMessage>(reply.clone()).is_err(),
            "successful reply must require current context: {reply}"
        );
    }
}

#[test]
fn reply_context_requires_current_attachment_state_and_rejects_implicit_fields() {
    let context = serde_json::json!({"snapshot":"fixture", "input": {"stream": {"stream": "attachment", "epoch": "3"}, "readiness_revision": "8"},
        "actor": "2", "branch": "current", "cursor": {"sequence": "17", "tick": "20"}, "revision": "9",
    });
    let decoded: ReplyContext = serde_json::from_value(context.clone()).unwrap();
    assert_eq!(serde_json::to_value(&decoded).unwrap(), context);
    let fields = ["snapshot", "input", "actor", "branch", "cursor", "revision"];
    assert_eq!(context.as_object().unwrap().len(), fields.len());
    let positional: Vec<_> = fields.iter().map(|field| context[*field].clone()).collect();
    assert!(serde_json::from_value::<ReplyContext>(serde_json::json!(positional)).is_err());
    for field in fields {
        let mut incomplete = context.clone();
        incomplete.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<ReplyContext>(incomplete).is_err(),
            "missing {field}"
        );
        let bytes = serde_json::to_string(&context).unwrap();
        let duplicate = format!("{{\"{field}\":{},{}", context[field], &bytes[1..]);
        assert!(
            serde_json::from_str::<ReplyContext>(&duplicate).is_err(),
            "duplicate {field}"
        );
    }
    let mut forged = context;
    forged["receipt"] = serde_json::json!({"branch": "original"});
    assert!(serde_json::from_value::<ReplyContext>(forged).is_err());
}

#[test]
fn gameplay_commands_use_input_context_not_display_revision() {
    let context = serde_json::json!({
        "stream": {"stream": "attachment", "epoch": "2"},
        "readiness_revision": "7"
    });
    assert!(serde_json::from_value::<InputContext>(context.clone()).is_ok());
    for command in [
        serde_json::json!({"type": "act", "action": {"type": "wait"}}),
        serde_json::json!({"type": "resume_intention", "intention": "admission"}),
        serde_json::json!({"type": "cancel_intention", "intention": "admission", "step": null}),
    ] {
        let frame = serde_json::json!({"type": "command", "context": context,
                                      "branch": "main", "command": command});
        let decoded = serde_json::from_value::<Request>(frame.clone());
        assert!(
            decoded.is_ok(),
            "gameplay must not require a display revision: {decoded:?}"
        );
        assert_eq!(serde_json::to_value(decoded.unwrap()).unwrap(), frame);
        let mut old_wire = frame.clone();
        old_wire["command"]["expected_revision"] = serde_json::json!("3");
        assert!(
            serde_json::from_value::<Request>(old_wire).is_err(),
            "obsolete display-version authority is not silently accepted"
        );
        let mut missing_context = frame;
        missing_context.as_object_mut().unwrap().remove("context");
        assert!(serde_json::from_value::<Request>(missing_context).is_err());
    }
    // This migration is deliberately not a blanket removal from other commands.
    for command in [
        serde_json::json!({"type": "travel", "expected_revision": "3", "destination": "place"}),
        serde_json::json!({"type": "wizard", "expected_revision": "3", "operation": "example"}),
    ] {
        assert!(serde_json::from_value::<Command>(command.clone()).is_ok());
        let mut missing_revision = command;
        missing_revision
            .as_object_mut()
            .unwrap()
            .remove("expected_revision");
        assert!(serde_json::from_value::<Command>(missing_revision).is_err());
    }
}

#[test]
fn queued_intention_controls_round_trip_opaque_identity_and_reject_extra_authority() {
    for command in [
        Command::ResumeIntention {
            intention: IntentionId("admission".into()),
        },
        Command::CancelIntention {
            step: None,
            intention: IntentionId("admission".into()),
        },
    ] {
        let encoded = serde_json::to_value(&command).unwrap();
        assert_eq!(
            serde_json::from_value::<Command>(encoded.clone()).unwrap(),
            command
        );
        assert!(encoded["intention"].is_string());
        let mut forged = encoded;
        forged["actor"] = serde_json::json!(2);
        assert!(serde_json::from_value::<Command>(forged).is_err());
    }
}

#[test]
fn transfers_accept_optional_counts_but_reject_forged_identity_and_invalid_numbers() {
    assert_eq!(
        serde_json::from_str::<Action>(r#"{"type":"take","item":"i_0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a"}"#).unwrap(),
        Action::Take {
            item: ItemTarget::from_digest([10; 32]),
            quantity: None
        }
    );
    assert_eq!(
        serde_json::from_str::<Action>(r#"{"type":"drop","item":"i_0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a","quantity":"3"}"#).unwrap(),
        Action::Drop {
            item: ItemTarget::from_digest([10; 32]),
            quantity: Some(3)
        }
    );
    for text in [
        r#"{"type":"take","item":"i_0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a","quantity":-1}"#,
        r#"{"type":"take","item":"i_0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a","quantity":1.5}"#,
        r#"{"type":"take","item":"i_0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a","quantity":"18446744073709551616"}"#,
        r#"{"type":"drop","item":"i_0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a","identity":"healing"}"#,
    ] {
        assert!(serde_json::from_str::<Action>(text).is_err());
    }
}

#[test]
fn place_names_use_opaque_keys_and_remain_read_only_for_spectators() {
    let command = Command::RenamePlace {
        expected_revision: 7,
        key: "opaque-cell".into(),
        name: "Quiet Reverie".into(),
    };
    assert_eq!(
        serde_json::from_str::<Command>(&serde_json::to_string(&command).unwrap()).unwrap(),
        command
    );
    assert!(!AccessRole::Spectator.permits(&Request::Command {
        context: InputContext {
            stream: StreamContext {
                stream: StreamId("authority-test".into()),
                epoch: 1
            },
            readiness_revision: 0,
        },
        branch: BranchId("branch".into()),
        command
    }));
    assert!(serde_json::from_str::<Command>(r#"{"type":"rename_place","expected_revision":"7","key":"opaque-cell","name":"Quiet Reverie","region":3}"#).is_err());
}

#[test]
fn spectators_are_not_permitted_wizard_commands() {
    assert!(!AccessRole::Spectator.permits(&Request::Command {
        context: InputContext {
            stream: StreamContext {
                stream: StreamId("authority-test".into()),
                epoch: 1
            },
            readiness_revision: 0,
        },
        branch: BranchId("branch".into()),
        command: Command::Wizard {
            expected_revision: 0,
            operation: "rewind initial".into()
        }
    }));
}

#[test]
fn clients_cannot_claim_backend_authorship_or_supply_an_author() {
    let forged = r#"{"type":"annotate","anchor":{"type":"state","snapshot":"fixture"},"text":"spoiler","source":"backend"}"#;
    assert!(serde_json::from_str::<Command>(forged).is_err());
    let forged = r#"{"type":"annotate","anchor":{"type":"state","snapshot":"fixture"},"text":"spoiler","author":{"type":"backend","component":"simulation"}}"#;
    assert!(serde_json::from_str::<Command>(forged).is_err());
}

#[test]
fn user_notes_default_to_private_and_round_trip_as_plain_text() {
    let source = r#"{"type":"annotate","anchor":{"type":"state","snapshot":"fixture"},"text":"<script>not executable</script>\nlook"}"#;
    let command: Command = serde_json::from_str(source).unwrap();
    assert!(matches!(
        command,
        Command::Annotate {
            source: ClientSource::User,
            audience: Audience::Private,
            category: AnnotationCategory::Note,
            ..
        }
    ));
    let encoded = serde_json::to_string(&command).unwrap();
    assert_eq!(serde_json::from_str::<Command>(&encoded).unwrap(), command);
}

#[test]
fn clients_cannot_choose_a_role_and_welcome_requires_server_authority() {
    let forged = serde_json::json!({"type":"hello", "protocol":PROTOCOL_VERSION,
        "token":"spectator", "frontend":"text", "role":"player"});
    assert!(serde_json::from_value::<ClientMessage>(forged).is_err());
    let old = serde_json::json!({"type":"welcome", "protocol":PROTOCOL_VERSION,
        "user":"test", "actors":["1"]});
    assert!(serde_json::from_value::<ServerMessage>(old).is_err());
}

#[test]
fn combat_facts_are_data_not_prose() {
    let events: Vec<CombatEventView> = serde_json::from_str(
        r#"[{"type":"ability","ability":{"id":"basic_melee","name":"Attack"},"caster":"a_0202020202020202020202020202020202020202020202020202020202020202","target":null,"outcome":"unaffected","strike":null},
            {"type":"interrupted","actor":"a_0101010101010101010101010101010101010101010101010101010101010101"},{"type":"died","actor":"a_0202020202020202020202020202020202020202020202020202020202020202","cause":"injury"}]"#,
    )
    .unwrap();
    assert_eq!(
        events,
        [
            CombatEventView::Ability {
                ability: ContentRef {
                    id: "basic_melee".into(),
                    name: "Attack".into()
                },
                caster: Some(ActorTarget::from_digest([2; 32])),
                target: None,
                outcome: AbilityOutcome::Unaffected,
                strike: None,
                prose: None,
            },
            CombatEventView::Interrupted {
                actor: ActorTarget::from_digest([1; 32])
            },
            CombatEventView::Died {
                actor: ActorTarget::from_digest([2; 32]),
                cause: tor_protocol::DeathCause::Injury,
            },
        ]
    );
    assert_eq!(
        serde_json::to_string(&Injury::BadlyWounded).unwrap(),
        r#""badly_wounded""#
    );
    // Prose fields are gone, and unknown event fields are refused.
    assert!(serde_json::from_str::<CombatEventView>(
        r#"{"type":"died","actor":"a_0202020202020202020202020202020202020202020202020202020202020202","message":"The scout died."}"#
    )
    .is_err());
}

#[test]
fn a_behind_schedule_save_has_its_own_error_code() {
    assert_eq!(
        serde_json::to_value(ErrorCode::SaveBehind).unwrap(),
        serde_json::json!("save_behind")
    );
    assert_eq!(
        serde_json::from_value::<ErrorCode>(serde_json::json!("save_behind")).unwrap(),
        ErrorCode::SaveBehind
    );
}

#[test]
fn a_death_names_a_closed_required_cause() {
    let died = |cause: &str| {
        serde_json::from_str::<CombatEventView>(&format!(
            r#"{{"type":"died","actor":"a_0202020202020202020202020202020202020202020202020202020202020202"{cause}}}"#
        ))
    };
    assert_eq!(
        died(r#","cause":"starvation""#).unwrap(),
        CombatEventView::Died {
            actor: ActorTarget::from_digest([2; 32]),
            cause: DeathCause::Starvation,
        }
    );
    assert!(died("").is_err(), "the cause is required");
    assert!(
        died(r#","cause":"poison""#).is_err(),
        "the cause is a closed set"
    );
    assert!(died(r#","cause":"starvation","killer":"a_01""#).is_err());
}

#[test]
fn protocol_22_says_whose_move_it_is_where_the_exit_is_and_where_names_came_from() {
    let waiting = ServerMessage::Waiting {
        on: Waiting::Others,
    };
    let text = serde_json::to_string(&waiting).unwrap();
    assert_eq!(text, r#"{"type":"waiting","on":"others"}"#);
    assert_eq!(
        serde_json::from_str::<ServerMessage>(&text).unwrap(),
        waiting
    );
    for on in ["you", "others", "unclaimed", "paused", "stopped"] {
        let text = format!(r#"{{"type":"waiting","on":"{on}"}}"#);
        assert!(serde_json::from_str::<ServerMessage>(&text).is_ok(), "{on}");
    }

    let place = PlaceView {
        key: "opaque-cell".into(),
        name: "Threshold".into(),
        origin: PlaceNameOrigin::Authored,
    };
    let text = serde_json::to_string(&place).unwrap();
    assert_eq!(
        text,
        r#"{"key":"opaque-cell","name":"Threshold","origin":"authored"}"#
    );
    // Every place says where its name came from.
    assert!(serde_json::from_str::<PlaceView>(r#"{"key":"k","name":"n"}"#).is_err());

    let combat = |cell: Option<&str>| CombatView {
        own_stats: None,
        public_plan: None,
        hp: 1,
        max_hp: 1,
        preparation_remaining: None,
        sequence: None,
        preparation_active: false,
        recovery_remaining: 0,
        actors: vec![],
        events: vec![],
        goal: Some(GoalView {
            segments: vec![UserMessageSegment::Text("Find the exit.".into())],
            cell: cell.map(str::to_owned),
        }),
        victory: false,
        dead: false,
        terminal: false,
    };
    let with = serde_json::to_value(combat(Some("exit-cell"))).unwrap();
    assert_eq!(with["goal"]["cell"], "exit-cell");
    let without = serde_json::to_value(combat(None)).unwrap();
    assert!(without["goal"].get("cell").is_none());
    assert_eq!(
        serde_json::from_value::<CombatView>(without.clone()).unwrap(),
        combat(None)
    );
    // A goal is a presentable bounded message, like any user message.
    let mut blank = without;
    blank["goal"]["segments"] = serde_json::json!([{"text": "   "}]);
    assert!(serde_json::from_value::<CombatView>(blank).is_err());
}

#[test]
fn gameplay_acceptance_has_a_typed_receipt_and_an_opaque_intention_identity() {
    let response = ServerMessage::Ack {
        context: ReplyContext {
            snapshot: tor_protocol::SnapshotId("fixture".into()),
            input: InputContext {
                stream: StreamContext {
                    stream: StreamId("attachment".into()),
                    epoch: 1,
                },
                readiness_revision: 3,
            },
            actor: ActorId(7),
            branch: BranchId("current-branch".into()),
            cursor: StreamCursor {
                sequence: 4,
                tick: 10,
            },
            revision: 2,
        },
        request_id: "request".into(),
        receipt: RequestReceipt::Admitted {
            actor: ActorId(7),
            branch: BranchId("branch".into()),
            intention: IntentionId("opaque-intention".into()),
            entry_id: EntryId("admission-record".into()),
            phase: IntentionPhase::Queued,
        },
    };
    let wire = serde_json::to_value(&response).unwrap();
    assert_eq!(wire["receipt"]["type"], "admitted");
    assert_eq!(wire["receipt"]["phase"], "queued");
    assert_eq!(wire["receipt"]["intention"], "opaque-intention");
    assert!(wire.get("entry_id").is_none());
    assert_eq!(
        serde_json::from_value::<ServerMessage>(wire).unwrap(),
        response
    );
    assert!(serde_json::from_value::<ServerMessage>(serde_json::json!({
        "type": "ack", "request_id": "request", "entry_id": "old-completion"
    }))
    .is_err());
}

#[test]
fn immediate_completion_is_distinct_from_admitted_gameplay() {
    let response = ServerMessage::Ack {
        context: ReplyContext {
            snapshot: tor_protocol::SnapshotId("fixture".into()),
            input: InputContext {
                stream: StreamContext {
                    stream: StreamId("attachment".into()),
                    epoch: 0,
                },
                readiness_revision: 0,
            },
            actor: ActorId(1),
            branch: BranchId("branch-1".into()),
            cursor: StreamCursor {
                sequence: 0,
                tick: 0,
            },
            revision: 0,
        },
        request_id: "save".into(),
        receipt: RequestReceipt::Immediate {
            actor: ActorId(1),
            branch: BranchId("branch-1".into()),
            entry_id: None,
        },
    };
    let wire = serde_json::to_value(&response).unwrap();
    assert_eq!(wire["receipt"]["type"], "immediate");
    assert_eq!(wire["receipt"]["actor"], "1");
    assert_eq!(wire["receipt"]["branch"], "branch-1");
    for required in ["actor", "branch"] {
        let mut missing = wire.clone();
        missing["receipt"].as_object_mut().unwrap().remove(required);
        assert!(serde_json::from_value::<ServerMessage>(missing).is_err());
    }
    assert_eq!(
        serde_json::from_value::<ServerMessage>(wire).unwrap(),
        response
    );
}

#[test]
fn readiness_is_required_and_does_not_accept_extra_authority() {
    let samples = crate::fixture::current(tor_protocol::PROTOCOL_VERSION)
        .expect("regenerate current wire samples");
    assert_eq!(samples["protocol"], PROTOCOL_VERSION);
    let snapshot = samples["server"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["type"] == "snapshot")
        .unwrap()
        .clone();
    let mut missing = snapshot.clone();
    missing["snapshot"]
        .as_object_mut()
        .unwrap()
        .remove("readiness");
    assert!(serde_json::from_value::<ServerMessage>(missing).is_err());
    let mut forged = snapshot.clone();
    forged["snapshot"]["readiness"]["actor"] = serde_json::json!(999);
    assert!(serde_json::from_value::<ServerMessage>(forged).is_err());
    for field in ["revision", "admission", "resume", "cancel"] {
        let mut missing = snapshot.clone();
        missing["snapshot"]["readiness"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(serde_json::from_value::<ServerMessage>(missing).is_err());
    }
}

#[test]
fn current_corpus_records_live_level_names_and_hunger_fainting() {
    let samples =
        crate::fixture::current(PROTOCOL_VERSION).expect("regenerate current wire samples");
    let pictures: Vec<_> = samples["server"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|message| message["type"] == "snapshot")
        .map(|message| &message["snapshot"]["state"]["observation"])
        .collect();
    for level in ["The Old Mine", "The Keep", "Dungeon Level 2"] {
        assert!(pictures
            .iter()
            .any(|picture| picture["level_name"] == level));
    }
    for (phase, fainting) in [("active", true), ("protection", false)] {
        assert!(pictures.iter().any(|picture| {
            let own = &picture["combat"]["own_stats"];
            own["conditions"].as_array().is_some_and(|conditions| {
                conditions.iter().any(|condition| {
                    condition["condition"]["id"] == "fixture_stupor" && condition["phase"] == phase
                })
            }) && if fainting {
                own["nutrition"]["fainting"] == true
            } else {
                own["nutrition"].get("fainting").is_none()
            }
        }));
    }
}

#[test]
fn a_command_requires_the_stream_and_readiness_context_it_was_built_from() {
    let request = serde_json::json!({
        "type": "command", "branch": "branch-1",
        "command": {"type": "act", "action": {"type": "wait"}}
    });
    assert!(
        serde_json::from_value::<Request>(request.clone()).is_err(),
        "a bare branch/revision must not authorize a newly submitted command"
    );
    let mut contextual = request;
    contextual["context"] = serde_json::json!({
        "stream": {"stream": "current-attachment", "epoch": "3"}, "readiness_revision": "7",
    });
    let decoded: Request = serde_json::from_value(contextual.clone()).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), contextual);
    for field in ["stream", "readiness_revision"] {
        let mut missing = contextual.clone();
        missing["context"].as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Request>(missing).is_err());
    }
    let mut forged = contextual;
    forged["context"]["has_control"] = serde_json::json!(true);
    assert!(serde_json::from_value::<Request>(forged).is_err());
}

#[test]
fn wire_64_bit_unsigned_identities_and_cursors_use_decimal_strings() {
    assert_eq!(
        serde_json::to_value(ActorId(u64::MAX)).unwrap(),
        serde_json::json!("18446744073709551615")
    );
    assert_eq!(
        serde_json::to_value(StreamCursor {
            sequence: u64::MAX,
            tick: 9007199254740993
        })
        .unwrap(),
        serde_json::json!({"sequence":"18446744073709551615","tick":"9007199254740993"})
    );
    assert_eq!(
        serde_json::to_value(StreamContext {
            stream: StreamId("attachment".into()),
            epoch: u64::MAX
        })
        .unwrap(),
        serde_json::json!({"stream":"attachment","epoch":"18446744073709551615"})
    );
    assert_eq!(
        serde_json::to_value(InputContext {
            stream: StreamContext {
                stream: StreamId("attachment".into()),
                epoch: 0
            },
            readiness_revision: u64::MAX
        })
        .unwrap()["readiness_revision"],
        serde_json::json!("18446744073709551615")
    );
}

#[test]
fn wire_64_bit_actor_decoding_rejects_numbers_and_noncanonical_strings() {
    for input in [
        serde_json::json!(1),
        serde_json::json!(u64::MAX),
        serde_json::json!(""),
        serde_json::json!("01"),
        serde_json::json!("+1"),
        serde_json::json!("-0"),
        serde_json::json!("-1"),
        serde_json::json!("1.0"),
        serde_json::json!("1e3"),
        serde_json::json!(" 1"),
        serde_json::json!("1 "),
        serde_json::json!("18446744073709551616"),
        serde_json::json!("١"),
    ] {
        assert!(
            serde_json::from_value::<ActorId>(input.clone()).is_err(),
            "accepted {input}"
        );
    }
    for value in [
        0,
        1,
        9007199254740991,
        9007199254740992,
        9007199254740993,
        u64::MAX,
    ] {
        assert_eq!(
            serde_json::from_value::<ActorId>(serde_json::json!(value.to_string())).unwrap(),
            ActorId(value)
        );
    }
}

#[test]
fn wire_64_bit_optional_quantities_preserve_missing_and_null() {
    for input in [
        serde_json::json!({"type":"take","item":"i_ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"}),
        serde_json::json!({"type":"take","item":"i_ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff","quantity":null}),
    ] {
        assert_eq!(
            serde_json::from_value::<Action>(input).unwrap(),
            Action::Take {
                item: ItemTarget::from_digest([255; 32]),
                quantity: None
            }
        );
    }
    let input = serde_json::json!({"type":"drop","item":"i_ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff","quantity":"9007199254740993"});
    assert_eq!(
        serde_json::from_value::<Action>(input).unwrap(),
        Action::Drop {
            item: ItemTarget::from_digest([255; 32]),
            quantity: Some(9007199254740993)
        }
    );
    assert!(serde_json::from_value::<Action>(
        serde_json::json!({"type":"take","item":"i_0101010101010101010101010101010101010101010101010101010101010101","quantity":1})
    )
    .is_err());
}

#[test]
fn wire_64_bit_signed_motion_keeps_extremes_and_small_scalars_are_numbers() {
    let motion = MotionView {
        airborne: false,
        velocity: [i64::MIN, 0, i64::MAX],
        units_per_cell: 256,
        displaced: false,
        impacted: false,
    };
    let expected = serde_json::json!({"velocity":["-9223372036854775808","0","9223372036854775807"],"units_per_cell":256,"displaced":false,"impacted":false});
    assert_eq!(serde_json::to_value(&motion).unwrap(), expected);
    assert_eq!(
        serde_json::from_value::<MotionView>(expected).unwrap(),
        motion
    );
    for value in [
        serde_json::json!(0),
        serde_json::json!("-0"),
        serde_json::json!("+1"),
        serde_json::json!("01"),
        serde_json::json!("-01"),
        serde_json::json!("9223372036854775808"),
        serde_json::json!("-9223372036854775809"),
    ] {
        assert!(serde_json::from_value::<MotionView>(serde_json::json!({"velocity":[value,"0","0"],"units_per_cell":256,"displaced":false,"impacted":false})).is_err());
    }
}

#[test]
fn capability_limits_are_explicit_bounded_and_required_in_welcome() {
    let capabilities = ServerCapabilities::new(MAX_RESPONSE_BYTES as u32, 16);
    assert!(capabilities.is_valid());
    assert_eq!(capabilities.max_request_bytes, MAX_REQUEST_BYTES as u32);
    assert_eq!(capabilities.max_snapshot_bytes, MAX_SNAPSHOT_BYTES as u32);
    assert_eq!(
        capabilities.max_retained_state_bytes,
        MAX_STATE_BYTES as u32
    );
    assert_eq!(
        capabilities.max_history_page_entries,
        MAX_HISTORY_PAGE as u32
    );
    for invalid in [
        ServerCapabilities {
            max_response_bytes: 0,
            ..capabilities
        },
        ServerCapabilities {
            max_response_bytes: MAX_RESPONSE_BYTES as u32 + 1,
            ..capabilities
        },
        ServerCapabilities {
            max_connections: 0,
            ..capabilities
        },
        ServerCapabilities {
            max_request_bytes: 0,
            ..capabilities
        },
        ServerCapabilities {
            max_request_bytes: MAX_REQUEST_BYTES as u32 + 1,
            ..capabilities
        },
        ServerCapabilities {
            max_history_page_entries: 0,
            ..capabilities
        },
        ServerCapabilities {
            max_retained_state_bytes: MAX_STATE_BYTES as u32 + 1,
            ..capabilities
        },
        ServerCapabilities {
            max_snapshot_bytes: MAX_SNAPSHOT_BYTES as u32 + 1,
            ..capabilities
        },
        ServerCapabilities {
            max_snapshot_bytes: MAX_STATE_BYTES as u32 - 1,
            ..capabilities
        },
    ] {
        assert!(!invalid.is_valid());
    }
    let missing = serde_json::json!({"type":"welcome", "protocol":PROTOCOL_VERSION,
        "user":"test", "actors":["1"], "role":"player"});
    assert!(serde_json::from_value::<ServerMessage>(missing).is_err());
}

#[test]
fn standalone_personal_condition_event_requires_only_licensed_content_facts() {
    let raw = r#"{"type":"condition","condition":{"id":"fixture_faint","name":"Fixture Faint"},"bear_trap":false}"#;
    let event: CombatEventView = serde_json::from_str(raw).unwrap();
    assert_eq!(
        serde_json::to_value(event).unwrap(),
        serde_json::from_str::<serde_json::Value>(raw).unwrap()
    );
    for forged in [
        r#"{"type":"condition","condition":{"id":"fixture_faint","name":"Fixture Faint"},"bear_trap":false,"source":"1"}"#,
        r#"{"type":"condition","condition":{"id":"fixture_faint","name":"Fixture Faint"},"bear_trap":false,"opponent":"1"}"#,
        r#"{"type":"condition","bear_trap":false}"#,
        r#"{"type":"condition","condition":{"id":"fixture_faint","name":"Fixture Faint"}}"#,
    ] {
        assert!(serde_json::from_str::<CombatEventView>(forged).is_err());
    }
}

#[test]
fn anonymous_ability_feedback_requires_complete_named_identity_free_fields() {
    use serde_json::{json, Value};
    let actor = ActorTarget::from_digest([3; 32]);
    for caster in [None, Some(actor)] {
        for target in [None, Some(actor)] {
            for outcome in ["applied", "unaffected", "miss"] {
                let canonical = json!({"type":"anonymous_ability", "caster":caster, "target":target, "outcome":outcome});
                let decoded: CombatEventView = serde_json::from_value(canonical.clone()).unwrap();
                assert_eq!(serde_json::to_value(&decoded).unwrap(), canonical);
                for field in ["type", "caster", "target", "outcome"] {
                    let mut missing = canonical.clone();
                    missing.as_object_mut().unwrap().remove(field);
                    assert!(
                        serde_json::from_value::<CombatEventView>(missing).is_err(),
                        "missing {field}"
                    );
                }
                for field in [
                    "ability",
                    "id",
                    "name",
                    "source",
                    "item",
                    "charges",
                    "strike",
                    "effects",
                    "private_operand",
                ] {
                    let mut extra = canonical.clone();
                    extra[field] = Value::Null;
                    assert!(
                        serde_json::from_value::<CombatEventView>(extra).is_err(),
                        "surplus {field}"
                    );
                }
                for bad in [
                    json!(["anonymous_ability", caster, target, outcome]),
                    json!(["anonymous_ability", {"caster":caster,"target":target,"outcome":outcome}]),
                    json!({"anonymous_ability":{"caster":caster,"target":target,"outcome":outcome}}),
                ] {
                    assert!(serde_json::from_value::<CombatEventView>(bad).is_err());
                }
                for invalid in [
                    json!({(outcome):null}),
                    json!([outcome]),
                    json!(null),
                    json!(true),
                    json!(1),
                    json!("unknown"),
                ] {
                    let mut bad = canonical.clone();
                    bad["outcome"] = invalid;
                    assert!(serde_json::from_value::<CombatEventView>(bad).is_err());
                }
                for field in ["caster", "target"] {
                    for invalid in [json!(1), json!("1"), json!("a_bad"), json!([]), json!({})] {
                        let mut bad = canonical.clone();
                        bad[field] = invalid;
                        assert!(serde_json::from_value::<CombatEventView>(bad).is_err());
                    }
                }
            }
        }
    }
    for raw in [
        r#"{"type":"anonymous_ability","type":"anonymous_ability","caster":null,"target":null,"outcome":"miss"}"#,
        r#"{"type":"anonymous_ability","caster":null,"caster":null,"target":null,"outcome":"miss"}"#,
        r#"{"caster":null,"target":null,"target":null,"outcome":"miss","type":"anonymous_ability"}"#,
        r#"{"caster":null,"target":null,"outcome":"miss","outcome":"applied","type":"anonymous_ability"}"#,
    ] {
        assert!(
            serde_json::from_str::<CombatEventView>(raw).is_err(),
            "{raw}"
        );
    }
}

#[test]
fn history_facts_are_typed_bounded_and_presentable() {
    let charged = serde_json::json!({
        "kind": "perceived",
        "perceived": {"kind": "hands_charged", "seen": false, "distorted": false}
    });
    let mut entry = serde_json::json!({
        "id": "felt-while-blind",
        "branch": "main",
        "actor": "1",
        "tick": "123",
        "author": {"type": "backend", "component": "fixture"},
        "audience": "actor",
        "content": {"type": "action", "action": {"type": "wait"}, "event": {"type": "waited"}},
        "facts": [charged.clone()]
    });
    let decoded: HistoryEntry = serde_json::from_value(entry.clone()).unwrap();
    assert_eq!(
        decoded.facts,
        [HistoryFact::Perceived {
            perceived: Perceived::HandsCharged {
                seen: false,
                distorted: false,
            },
        }]
    );
    assert_eq!(serde_json::to_value(decoded).unwrap(), entry);
    let bitten = |by: serde_json::Value| serde_json::json!([{"kind": "perceived", "perceived": {"kind": "bitten", "by": by}}]);
    for good in [
        bitten("n".repeat(512).into()),
        bitten(serde_json::Value::Null),
        serde_json::json!(vec![charged.clone(); MAX_HISTORY_FACTS]),
    ] {
        entry["facts"] = good;
        assert!(serde_json::from_value::<HistoryEntry>(entry.clone()).is_ok());
    }
    for bad in [
        bitten("bad\nname".into()),
        bitten("   ".into()),
        bitten("n".repeat(513).into()),
        serde_json::json!(vec![charged; MAX_HISTORY_FACTS + 1]),
        serde_json::json!(["Your hands begin to tingle."]),
        serde_json::json!([{"kind": "perceived", "perceived": {"kind": "bitten"}}]),
        serde_json::json!([{"kind": "perceived", "perceived": {"kind": "smelled"}}]),
        serde_json::json!([{"kind": "perceived", "perceived": {"kind": "woke_up", "why": "noise"}}]),
    ] {
        entry["facts"] = bad;
        assert!(
            serde_json::from_value::<HistoryEntry>(entry.clone()).is_err(),
            "{entry}"
        );
    }
}
