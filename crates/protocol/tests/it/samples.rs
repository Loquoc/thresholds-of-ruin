//! Recorded wire samples cover every required kind for the current protocol.
//! Intentionally unrecorded kinds are explicit in `server_sample_kinds!`. Each
//! sample must decode and encode back to exactly the same JSON, so a wire-format
//! change shows up as a change to the samples.
//! `scripts/record_wire_samples.py` records them from a real game; rerun it
//! when the protocol version changes and review the difference.
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;
use tor_protocol::*;

fn samples() -> Value {
    crate::fixture::current(PROTOCOL_VERSION).expect("regenerate current wire samples")
}

/// Decode, encode, and require the same JSON back.
fn round_trip<T: Serialize + DeserializeOwned>(sample: &Value) -> T {
    let message: T =
        serde_json::from_value(sample.clone()).unwrap_or_else(|e| panic!("{e}: {sample}"));
    assert_eq!(&serde_json::to_value(&message).unwrap(), sample);
    message
}

fn request_kind(request: &Request) -> &'static str {
    match request {
        Request::BeginAttachment { .. } => "begin_attachment",
        Request::AttachmentChunk { .. } => "attachment_chunk",
        Request::CommitAttachment { .. } => "commit_attachment",
        Request::AbortAttachment { .. } => "abort_attachment",
        Request::ReadAttachment { .. } => "read_attachment",
        Request::Continue => "continue",
        Request::Save => "save",
        Request::HistoryBranch { .. } => "history_branch",
        Request::Attach { .. } => "attach",
        Request::AcquireControl => "acquire_control",
        Request::ReleaseControl => "release_control",
        Request::SetAutoPickup { .. } => "set_auto_pickup",
        Request::Snapshot => "snapshot",
        Request::Observe => "observe",
        Request::Palette => "palette",
        Request::Map { .. } => "map",
        Request::Chart { .. } => "chart",
        Request::SavedMappings { .. } => "saved_mappings",
        Request::RogueReport { .. } => "rogue_report",
        Request::CommandReceipt { .. } => "command_receipt",
        Request::Discoveries => "discoveries",
        Request::Command { command, .. } => match command {
            Command::ProjectileChoices { .. } => "command.projectile_choices",
            Command::PreviewAbilityWeapon { .. } => "command.preview_ability_weapon",
            Command::Advancement { .. } => "command.advancement",
            Command::InspectStrikeSource { .. } => "command.inspect_strike_source",
            Command::ConfirmRogueQuit { .. } => "command.confirm_rogue_quit",
            Command::ResumeIntention { .. } => "command.resume_intention",
            Command::CancelIntention { .. } => "command.cancel_intention",
            Command::RenamePlace { .. } => "command.rename_place",
            Command::Travel { .. } => "command.travel",
            Command::Wizard { .. } => "command.wizard",
            Command::Annotate { .. } => "command.annotate",
            Command::Act { action, .. } => match action {
                Action::Escape { .. } => "act.escape",
                Action::ChooseGrowthSource { .. } => "act.choose_growth_source",
                Action::ChooseIntellectExpertise { .. } => "act.choose_intellect_expertise",
                Action::Purchase { .. } => "act.purchase",
                Action::Respec { .. } => "act.respec",
                Action::UseAbility { .. } => "act.use_ability",
                Action::Equip { .. } => "act.equip",
                Action::Unequip { .. } => "act.unequip",
                Action::Drink { .. } => "act.drink",
                Action::Read { .. } => "act.read",
                Action::Ignite { .. } => "act.ignite",
                Action::Extinguish { .. } => "act.extinguish",
                Action::Zap { .. } => "act.zap",
                Action::Identify { .. } => "act.identify",
                Action::ExamineTrap { .. } => "act.examine_trap",
                Action::Eat { .. } => "act.eat",
                Action::SetDoor { .. } => "act.set_door",
                Action::Move { .. } => "act.move",
                Action::Take { .. } => "act.take",
                Action::Drop { .. } => "act.drop",
                Action::TakeBatch { .. } => "act.take_batch",
                Action::DropBatch { .. } => "act.drop_batch",
                Action::Wait => "act.wait",
                Action::ReturnPlane => "act.return_plane",
            },
        },
        Request::History { .. } => "history",
    }
}

const CLIENT_KINDS: &[&str] = &[
    "begin_attachment",
    "attachment_chunk",
    "commit_attachment",
    "abort_attachment",
    "read_attachment",
    "act.choose_intellect_expertise",
    "command.projectile_choices",
    "command.confirm_rogue_quit",
    "rogue_report",
    "command.preview_ability_weapon",
    "act.escape",
    "hello",
    "continue",
    "save",
    "history_branch",
    "attach",
    "acquire_control",
    "release_control",
    "set_auto_pickup",
    "snapshot",
    "observe",
    "palette",
    "map",
    "chart",
    "saved_mappings",
    "command_receipt",
    "discoveries",
    "command.rename_place",
    "command.resume_intention",
    "command.cancel_intention",
    "command.inspect_strike_source",
    "command.advancement",
    "command.travel",
    "command.wizard",
    "command.annotate",
    "act.equip",
    "act.unequip",
    "act.drink",
    "act.read",
    "act.ignite",
    "act.extinguish",
    "act.zap",
    "act.identify",
    "act.examine_trap",
    "act.eat",
    "act.use_ability",
    "act.choose_growth_source",
    "act.purchase",
    "act.respec",
    "act.set_door",
    "act.move",
    "act.take",
    "act.drop",
    "act.take_batch",
    "act.drop_batch",
    "act.wait",
    "act.return_plane",
    "history",
];

// One declaration owns the complete kind set and its recording policy. The
// exhaustive message match below must classify every server enum variant; adding
// a kind here also adds it to ALL, so coverage cannot drift from a second list.
macro_rules! server_sample_kinds {
    ($($kind:ident => ($name:literal, $exclusion:expr)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        enum ServerSampleKind { $($kind),+ }

        impl ServerSampleKind {
            const ALL: &'static [Self] = &[$(Self::$kind),+];

            fn recording(self) -> (&'static str, Option<&'static str>) {
                match self { $(Self::$kind => ($name, $exclusion)),+ }
            }
        }
    };
}

server_sample_kinds! {
    AttachmentUpload => ("attachment_upload", None),
    AttachmentData => ("attachment_data", None),
    Welcome => ("welcome", None),
    Snapshot => ("snapshot", None),
    SnapshotPart => ("snapshot_part", None),
    Outcome => ("update.outcome", None),
    Readiness => ("update.readiness", None),
    Intention => ("update.intention", None),
    Travel => ("update.travel", None),
    Observation => (
        "update.observation",
        Some("The short recording does not reach a branch reset or resynchronization. Full observation encoding is covered by delta.rs.")
    ),
    ObservationDelta => ("update.observation_delta", None),
    Annotation => ("update.annotation", None),
    Control => ("update.control", None),
    ImmediateAck => ("ack.immediate", None),
    AdmittedAck => ("ack.admitted", None),
    History => ("history", None),
    CreatureCatalog => ("creature_catalog", None),
    CreatureInspection => ("creature_inspection", None),
    WizardReport => ("wizard_report", None),
    CreatureStrikePage => ("creature_strike_page", None),
    AdvancementPage => ("advancement_page", None),
    AbilityWeaponPreview => ("ability_weapon_preview", None),
    ProjectileChoices => ("projectile_choices", None),
    MapPage => ("map_page", None),
    ChartPage => ("chart_page", None),
    SavedMappings => ("saved_mappings", None),
    RogueReport => ("rogue_report", None),
    FoundCommandReceipt => ("command_receipt.found", None),
    UnknownCommandReceipt => ("command_receipt.unknown", None),
    Discoveries => ("discoveries", None),
    CombatDiagnostics => ("combat_diagnostics", None),
    Error => ("error", None),
    Palette => ("palette", None),
    Waiting => ("waiting", None),
}

fn server_kind(message: &ServerMessage) -> ServerSampleKind {
    use ServerSampleKind as Kind;
    match message {
        ServerMessage::AttachmentUpload { .. } => Kind::AttachmentUpload,
        ServerMessage::AttachmentData { .. } => Kind::AttachmentData,
        ServerMessage::Welcome { .. } => Kind::Welcome,
        ServerMessage::Snapshot { .. } => Kind::Snapshot,
        ServerMessage::SnapshotPart { .. } => Kind::SnapshotPart,
        ServerMessage::Update { update } => match update.body {
            UpdateBody::Outcome { .. } => Kind::Outcome,
            UpdateBody::Readiness { .. } => Kind::Readiness,
            UpdateBody::Intention { .. } => Kind::Intention,
            UpdateBody::Travel { .. } => Kind::Travel,
            UpdateBody::Observation { .. } => Kind::Observation,
            UpdateBody::ObservationDelta { .. } => Kind::ObservationDelta,
            UpdateBody::Annotation { .. } => Kind::Annotation,
            UpdateBody::Control { .. } => Kind::Control,
        },
        ServerMessage::Ack {
            receipt: RequestReceipt::Immediate { .. },
            ..
        } => Kind::ImmediateAck,
        ServerMessage::Ack {
            receipt: RequestReceipt::Admitted { .. },
            ..
        } => Kind::AdmittedAck,
        ServerMessage::History { .. } => Kind::History,
        ServerMessage::CreatureCatalog { .. } => Kind::CreatureCatalog,
        ServerMessage::CreatureInspection { .. } => Kind::CreatureInspection,
        ServerMessage::WizardReport { .. } => Kind::WizardReport,
        ServerMessage::CreatureStrikePage { .. } => Kind::CreatureStrikePage,
        ServerMessage::ProjectileChoices { .. } => Kind::ProjectileChoices,
        ServerMessage::AbilityWeaponPreview { .. } => Kind::AbilityWeaponPreview,
        ServerMessage::AdvancementPage { .. } => Kind::AdvancementPage,
        ServerMessage::MapPage { .. } => Kind::MapPage,
        ServerMessage::ChartPage { .. } => Kind::ChartPage,
        ServerMessage::SavedMappings { .. } => Kind::SavedMappings,
        ServerMessage::RogueReport { .. } => Kind::RogueReport,
        ServerMessage::CommandReceipt {
            receipt: Some(_), ..
        } => Kind::FoundCommandReceipt,
        ServerMessage::CommandReceipt { receipt: None, .. } => Kind::UnknownCommandReceipt,
        ServerMessage::Discoveries { .. } => Kind::Discoveries,
        ServerMessage::CombatDiagnostics { .. } => Kind::CombatDiagnostics,
        ServerMessage::Error { .. } => Kind::Error,
        ServerMessage::Palette { .. } => Kind::Palette,
        ServerMessage::Waiting { .. } => Kind::Waiting,
    }
}

#[test]
fn failed_turn_carries_its_rollback_reason() {
    let book = samples();
    let sample = book["server"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| {
            m["update"]["body"]["failure"] == serde_json::json!({"rolled_back": "use_ability"})
        })
        .expect("recorded owner rollback");
    round_trip::<ServerMessage>(sample);
    assert_eq!(sample["update"]["body"]["status"]["phase"], "failed");
}

#[test]
fn samples_are_for_the_current_protocol_version() {
    assert_eq!(samples()["protocol"], PROTOCOL_VERSION);
}

#[test]
fn every_client_message_kind_round_trips() {
    let mut kinds = BTreeSet::new();
    for sample in samples()["client"].as_array().unwrap() {
        kinds.insert(match round_trip::<ClientMessage>(sample) {
            ClientMessage::Hello { .. } => "hello",
            ClientMessage::Request { request, .. } => request_kind(&request),
        });
    }
    assert_eq!(kinds, CLIENT_KINDS.iter().copied().collect());
}

#[test]
fn recorded_request_envelopes_preserve_payload_bytes_and_validation() {
    let mut checked = 0;
    for sample in samples()["client"].as_array().unwrap() {
        if sample["type"] != "request" {
            continue;
        }
        let message = round_trip::<ClientMessage>(sample);
        let payload: Request = serde_json::from_value(sample["request"].clone()).unwrap();
        assert_eq!(
            serde_json::to_string(&message).unwrap(),
            format!(
                r#"{{"type":"request","request_id":{},"request":{}}}"#,
                serde_json::to_string(&sample["request_id"]).unwrap(),
                serde_json::to_string(&payload).unwrap()
            )
        );
        let mut extra_envelope_field = sample.clone();
        extra_envelope_field["extra"] = Value::Bool(true);
        assert!(serde_json::from_value::<ClientMessage>(extra_envelope_field).is_err());
        let mut extra_request_field = sample.clone();
        extra_request_field["request"]["extra"] = Value::Bool(true);
        // The envelope must preserve the payload's existing schema, including
        // Serde's distinct handling of unit and struct request variants.
        let payload_accepts_extra =
            serde_json::from_value::<Request>(extra_request_field["request"].clone()).is_ok();
        if matches!(
            payload,
            Request::Attach { .. }
                | Request::Map { .. }
                | Request::Chart { .. }
                | Request::SavedMappings { .. }
                | Request::Command { .. }
                | Request::History { .. }
                | Request::HistoryBranch { .. }
        ) {
            assert!(
                !payload_accepts_extra,
                "struct requests reject extra fields"
            );
        }
        assert_eq!(
            serde_json::from_value::<ClientMessage>(extra_request_field).is_ok(),
            payload_accepts_extra
        );
        checked += 1;
    }
    assert!(checked > 0, "no recorded request envelopes were checked");
}

#[test]
fn every_required_server_message_kind_matches_its_recorded_golden_json() {
    let mut kinds = BTreeSet::new();
    for sample in samples()["server"].as_array().unwrap() {
        // Compare the complete message with committed JSON, including states
        // behind Arc. Comparing an Arc with its own referent is not an oracle.
        kinds.insert(server_kind(&round_trip::<ServerMessage>(sample)));
    }
    let mut required = BTreeSet::new();
    let mut names = BTreeSet::new();
    for &kind in ServerSampleKind::ALL {
        let (name, exclusion) = kind.recording();
        assert!(names.insert(name), "duplicate kind name: {name}");
        if let Some(reason) = exclusion {
            assert!(!reason.is_empty(), "an exclusion needs a reviewed reason");
            assert!(
                !kinds.contains(&kind),
                "{name} is now recorded; remove its obsolete exclusion: {reason}"
            );
        } else {
            required.insert(kind);
        }
    }
    assert_eq!(kinds, required, "recorded server kind coverage changed");
}

#[test]
fn recorded_sequence_rider_inspection_contains_explicit_null_and_typed_gate() {
    let mut ordinary = false;
    let mut conditional = false;
    for sample in samples()["server"].as_array().unwrap() {
        let ServerMessage::CreatureStrikePage { page, .. } = round_trip::<ServerMessage>(sample)
        else {
            continue;
        };
        page.validate().unwrap();
        for entry in &page.entries {
            if let StrikePageEntry::RiderHeader {
                trigger, condition, ..
            } = entry
            {
                match condition {
                    None => ordinary = true,
                    Some(InspectionRiderCondition::SequenceSuccessfulHits { minimum: 2 }) => {
                        assert_eq!(*trigger, RiderTrigger::Success);
                        conditional = true;
                    }
                    Some(_) => {}
                }
            }
        }
    }
    assert!(ordinary, "record an ordinary explicit-null rider");
    assert!(
        conditional,
        "record the actual server's non-null sequence gate with scripts/record_wire_samples.py"
    );
}

#[test]
fn recorded_complete_views_validate_and_keep_projection_identity_separate() {
    let mut checked = 0;
    for sample in samples()["server"].as_array().unwrap() {
        let message: ServerMessage = serde_json::from_value(sample.clone()).unwrap();
        let mut state = match message {
            ServerMessage::Snapshot { snapshot, .. } => Arc::unwrap_or_clone(snapshot.state),
            ServerMessage::Update { update } => match update.body {
                UpdateBody::Observation { state, .. } => Arc::unwrap_or_clone(state),
                _ => continue,
            },
            _ => continue,
        };
        state.validate().unwrap();
        checked += 1;
        // Full views do not require canonical ordering.
        state.observation.visible_cells.reverse();
        state.validate().unwrap();
        if let Some(cell) = state.observation.visible_cells.first().cloned() {
            let mut image = cell.clone();
            image.position = Position {
                x: i32::MAX,
                y: i32::MAX,
                z: i32::MAX,
            };
            state.observation.visible_cells.push(image);
            state.validate().unwrap();
            state.observation.visible_cells.push(cell);
            assert_eq!(state.validate(), Err(InvalidState::DuplicateCell));
        }
    }
    assert!(checked > 0, "No recorded full views were validated");
}

#[test]
fn known_weapon_views_validate_full_source_and_keep_identification_boundary() {
    let mut checked = 0;
    for sample in samples()["server"].as_array().unwrap() {
        let message: ServerMessage = serde_json::from_value(sample.clone()).unwrap();
        let mut state = match message {
            ServerMessage::Snapshot { snapshot, .. } => Arc::unwrap_or_clone(snapshot.state),
            ServerMessage::Update { update } => match update.body {
                UpdateBody::Observation { state, .. } => Arc::unwrap_or_clone(state),
                _ => continue,
            },
            _ => continue,
        };
        let Some(index) = state.observation.interactions.as_ref().and_then(|view| {
            view.inventory.iter().position(|item| {
                item.known_equipment
                    .as_ref()
                    .is_some_and(|gear| gear.attack.is_some())
            })
        }) else {
            continue;
        };
        let full: AttackView = serde_json::from_value(serde_json::json!({
            "skill":{"id":"light_weaponry","name":"Light Weaponry"}, "bonus":2, "damage_enchantment":0, "wind_up":90, "recovery":70,
            "damage":{"primary":{"category":"energy","descriptor":{"id":"fire","name":"Fire"},"sides":6},
                "components":[{"category":"energy","descriptor":{"id":"fire","name":"Fire"},"amount":{
                    "type":"rolled","count":2,"sides":6,"bonus":-1}},
                    {"category":"keen","descriptor":null,"amount":{"type":"fixed","value":3}}]}
        }))
        .unwrap();
        state.observation.interactions.as_mut().unwrap().inventory[index]
            .known_equipment
            .as_mut()
            .unwrap()
            .attack = Some(full.clone());
        state.validate().unwrap();
        round_trip::<StateView>(&serde_json::to_value(&state).unwrap());
        checked += 1;
        for fault in 0..5 {
            let mut invalid = state.clone();
            let attack = invalid.observation.interactions.as_mut().unwrap().inventory[index]
                .known_equipment
                .as_mut()
                .unwrap()
                .attack
                .as_mut()
                .unwrap();
            match fault {
                0 => attack.skill.id = "invalid skill id".into(),
                1 => attack.wind_up = 0,
                2 => attack.damage.primary.sides = None,
                3 => attack.damage.components.reverse(),
                _ => {
                    attack.damage.components[0].amount = DamageAmountView::Rolled {
                        count: 65,
                        sides: 6,
                        bonus: -1,
                    }
                }
            }
            assert_eq!(invalid.validate(), Err(InvalidState::InvalidInteraction));
        }
        let mut hidden = state.clone();
        let target = hidden.observation.interactions.as_ref().unwrap().inventory[index].item;
        let item = hidden
            .observation
            .inventory
            .iter_mut()
            .find(|item| item.id == target)
            .unwrap();
        item.identified = false;
        item.identity = item.class.unknown_identity();
        assert_eq!(hidden.validate(), Err(InvalidState::InvalidInteraction));
        let mut forged = serde_json::to_value(&full).unwrap();
        forged["damage"]["components"][0]["amount"]["cached_damage"] = 9.into();
        assert!(serde_json::from_value::<AttackView>(forged).is_err());
    }
    assert!(
        checked > 0,
        "recorded public views must include a known weapon"
    );
}

#[test]
fn recorded_cancel_commands_require_an_explicit_step() {
    let value = samples();
    let cancel = value["client"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["request"]["command"]["type"] == "cancel_intention")
        .unwrap();
    round_trip::<ClientMessage>(cancel);
    let mut missing = cancel.clone();
    assert!(missing["request"]["command"]
        .as_object_mut()
        .unwrap()
        .remove("step")
        .is_some());
    assert!(serde_json::from_value::<ClientMessage>(missing).is_err());
}

#[test]
fn recorded_ability_commands_require_explicit_invocations_and_supplies() {
    let value = samples();
    let message = value["client"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| {
            let action = &message["request"]["command"]["action"];
            action["type"] == "use_ability" && action["invocation"]["aim"]["kind"] == "actor_target"
        })
        .unwrap();
    round_trip::<ClientMessage>(message);
    for field in ["invocation", "supplies"] {
        let mut missing = message.clone();
        assert!(missing["request"]["command"]["action"]
            .as_object_mut()
            .unwrap()
            .remove(field)
            .is_some());
        assert!(
            serde_json::from_value::<ClientMessage>(missing).is_err(),
            "accepted missing {field}"
        );
    }
    for keep_invocation in [false, true] {
        let mut implicit = message.clone();
        let action = &mut implicit["request"]["command"]["action"];
        action["target"] = action["invocation"]["aim"]["target"].clone();
        if !keep_invocation {
            action.as_object_mut().unwrap().remove("invocation");
        }
        assert!(
            serde_json::from_value::<ClientMessage>(implicit).is_err(),
            "target must exist only inside the explicit invocation"
        );
    }
}

#[test]
fn playable_rogue_samples_pin_form_choices_and_both_explicit_invocations() {
    let value = samples();
    let actions: Vec<_> = value["client"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| &message["request"]["command"]["action"])
        .collect();
    for kind in ["actor_target", "self_step"] {
        assert!(actions.iter().any(|action| {
            action["type"] == "use_ability" && action["invocation"]["aim"]["kind"] == kind
        }));
    }
    for action in actions
        .iter()
        .filter(|action| action["type"] == "use_ability")
    {
        assert!(action.get("target").is_none(), "no legacy target alias");
        assert_eq!(action.as_object().unwrap().len(), 4);
        assert_eq!(action["invocation"].as_object().unwrap().len(), 2);
    }
    assert!(actions.iter().any(|action| {
        action["type"] == "purchase"
            && action["purchase"]["selection"]
                == serde_json::json!({"kind":"talent_form", "talent":"evocation_initiate", "form":"spark_lance_cold"})
    }));
}

#[test]
fn ordered_strike_current_samples_include_both_cancel_forms_and_actual_sequence() {
    let value = samples();
    let cancels: Vec<_> = value["client"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|message| message["request"]["command"]["type"] == "cancel_intention")
        .map(|message| &message["request"]["command"]["step"])
        .collect();
    assert!(cancels.contains(&&serde_json::Value::Null));
    assert!(cancels.contains(&&serde_json::json!("west")));
    assert!(value["server"].as_array().unwrap().iter().any(|message| {
        message["snapshot"]["state"]["observation"]["combat"]["sequence"]["completed"] == 1
    }));
}

#[test]
fn phase5_recorded_client_actions_include_both_supply_selection_forms() {
    let value = samples();
    let actions: Vec<_> = value["client"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| &message["request"]["command"]["action"])
        .filter(|action| action["type"] == "use_ability")
        .collect();
    assert!(actions
        .iter()
        .all(|action| action.get("supplies").is_some()));
    assert!(actions
        .iter()
        .any(|action| action["supplies"]["kind"] == "carried"));
    assert!(actions.iter().any(|action| {
        action["id"] == "bind_wounds"
            && action["supplies"]["kind"] == "explicit"
            && action["supplies"]["items"][0]["cost_ordinal"] == 0
            && action["supplies"]["items"][0]["item"]
                .as_str()
                .is_some_and(|item| item.starts_with("i_"))
    }));
}

#[test]
fn phase5_recorded_care_snapshots_show_physical_stock_and_cooldown_without_claims() {
    fn private_claim_key(value: &Value) -> bool {
        match value {
            Value::Object(fields) => fields.iter().any(|(key, value)| {
                matches!(
                    key.as_str(),
                    "holds" | "item_payment" | "item_claims" | "claimant"
                ) || private_claim_key(value)
            }),
            Value::Array(values) => values.iter().any(private_claim_key),
            _ => false,
        }
    }
    let value = samples();
    let mut prepared = false;
    let mut spent = false;
    for message in value["server"].as_array().unwrap() {
        let observation = &message["snapshot"]["state"]["observation"];
        if observation.is_null() {
            continue;
        }
        assert!(!private_claim_key(observation));
        let Some(abilities) = observation["combat"]["own_stats"]["abilities"].as_array() else {
            continue;
        };
        let Some(care) = abilities
            .iter()
            .find(|ability| ability["id"] == "bind_wounds")
        else {
            continue;
        };
        assert_eq!(care["supply_costs"][0]["quantity"], "1");
        let remaining = care["cooldown_remaining"]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap();
        let has_bandage = observation["ground_items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| {
                row["item"]["known_supply"]["id"] == "bandage"
                    && row["item"]["quantity"] == "1"
                    && row["supply_reachable"] == true
            });
        prepared |=
            has_bandage && remaining == 1200 && observation["combat"]["preparation_active"] == true;
        spent |= !has_bandage
            && (1..1200).contains(&remaining)
            && observation["combat"]["preparation_remaining"].is_null();
    }
    assert!(
        prepared,
        "record an actual finite-care preparation snapshot"
    );
    assert!(
        spent,
        "record an actual exact last-bandage completion snapshot"
    );
}

#[test]
fn public_plan_recorded_snapshot_contains_only_paid_frozen_disclosed_fields() {
    let value = samples();
    let snapshots: Vec<_> = value["server"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|message| {
            message["type"] == "snapshot"
                && !message["snapshot"]["state"]["observation"]["combat"]["public_plan"].is_null()
        })
        .collect();
    assert_eq!(
        snapshots.len(),
        1,
        "the sanctioned recorder captures one actual paid result"
    );
    let message = snapshots[0];
    round_trip::<ServerMessage>(message);
    let record = &message["snapshot"]["state"]["observation"]["combat"]["public_plan"];
    assert_eq!(record["observed_at"], "100");
    assert_eq!(record["subject_name"], "subject");
    assert_eq!(record["state"]["kind"], "preparing");
    assert!(record["state"]["ability"].is_null());
    assert_eq!(record["state"]["remaining_work"], "200");
    assert_eq!(record["state"]["aim"]["kind"], "disclosed");
    assert!(!record["state"]["aim"]["cell"].as_str().unwrap().is_empty());
    assert!(!record["state"]["aim"]["occurrences"]
        .as_array()
        .unwrap()
        .is_empty());
    let encoded = serde_json::to_string(record).unwrap();
    for hidden in [
        "target_actor",
        "location",
        "region",
        "slow_plan",
        "Slow Plan",
    ] {
        assert!(!encoded.contains(hidden), "paid result leaked {hidden}");
    }
}

#[test]
fn recorded_discovery_samples_keep_presence_family_and_shared_opening_distinct() {
    let value = samples();
    let mut unknown = false;
    let mut known = false;
    let mut opened = false;
    for message in value["server"].as_array().unwrap() {
        if message["type"] != "snapshot" {
            continue;
        }
        let observation = &message["snapshot"]["state"]["observation"];
        let cells = observation["visible_cells"].as_array().unwrap();
        let traps: Vec<_> = cells
            .iter()
            .filter_map(|cell| cell.get("trap"))
            .filter(|trap| !trap.is_null())
            .collect();
        if traps.is_empty() {
            continue;
        }
        round_trip::<ServerMessage>(message);
        for trap in &traps {
            assert_eq!(
                trap.as_object()
                    .unwrap()
                    .keys()
                    .map(String::as_str)
                    .collect::<BTreeSet<_>>(),
                BTreeSet::from(["family", "id", "reachable"])
            );
            assert!(trap["id"].as_str().unwrap().starts_with("t_"));
            unknown |= trap["family"].is_null();
            known |= trap["family"] == "rust";
        }
        opened |= traps.iter().any(|trap| trap["family"].is_null())
            && traps.iter().any(|trap| trap["family"] == "rust")
            && cells.iter().any(|cell| {
                cell["door"]["name"] == "secret entrance" && cell["door"]["open"] == true
            });
    }
    assert!(
        unknown && known && opened,
        "record actual presence, family, and shared entrance opening"
    );
}

#[test]
fn recorded_scare_crumble_keeps_exact_opaque_unit_loss_without_transfer() {
    let value = samples();
    let mut witnessed = false;
    for message in value["server"].as_array().unwrap() {
        if message["type"] != "snapshot" {
            continue;
        }
        for entry in message["snapshot"]["history"]["entries"]
            .as_array()
            .unwrap()
        {
            let event = &entry["content"]["event"];
            if event["type"] != "crumbled" {
                continue;
            }
            round_trip::<ServerMessage>(message);
            let decoded: Event = round_trip(event);
            assert!(matches!(decoded, Event::Crumbled { quantity: 1, .. }));
            assert!(event["item"].as_str().unwrap().starts_with("i_"));
            assert_eq!(
                event
                    .as_object()
                    .unwrap()
                    .keys()
                    .map(String::as_str)
                    .collect::<BTreeSet<_>>(),
                BTreeSet::from(["item", "quantity", "type"])
            );
            assert_eq!(message["snapshot"]["state"]["wizard_game"], false);
            witnessed = true;
        }
    }
    assert!(
        witnessed,
        "record actual current-writer Scare crumble via its paid process witness"
    );
}

#[test]
fn recorded_polymorph_has_dual_aim_and_changed_only_diagnostic() {
    let book = samples();
    let server = book["server"].as_array().unwrap();
    let dual_items: BTreeSet<String> = server
        .iter()
        .filter(|message| message["type"] == "snapshot")
        .flat_map(|message| {
            message["snapshot"]["state"]["observation"]["interactions"]["inventory"]
                .as_array()
                .into_iter()
                .flatten()
        })
        .filter(|row| row["device_activation"] == "direction_or_self")
        .map(|row| row["item"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        !dual_items.is_empty(),
        "record genuine known DirectionOrSelf affordance, not merely an old snapshot kind"
    );
    let effects: Vec<_> = server
        .iter()
        .filter(|message| message["type"] == "combat_diagnostics")
        .flat_map(|message| message["report"]["records"].as_array().unwrap())
        .flat_map(|record| record["outcome"]["effects"].as_array().unwrap())
        .filter(|effect| effect["type"] == "baleful_polymorph")
        .collect();
    assert!(
        !effects.is_empty(),
        "record the real paid Polymorph diagnostic variant"
    );
    assert!(effects.iter().any(|effect| effect["changed"] == true));
    for effect in effects {
        assert_eq!(
            effect
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["type", "target", "changed"])
        );
        assert!(effect["target"].is_string());
        assert!(effect["changed"].is_boolean());
    }
    assert!(book["client"].as_array().unwrap().iter().any(|message| {
        let action = &message["request"]["command"]["action"];
        action["type"] == "zap"
            && action["aim"]["kind"] == "self_target"
            && action["item"]
                .as_str()
                .is_some_and(|item| dual_items.contains(item))
    }));
}

#[test]
fn recorded_noticed_outcome_has_disclosed_event_time_position() {
    let mut noticed = Vec::new();
    let mut doors = Vec::new();
    for sample in samples()["server"].as_array().unwrap() {
        let message: ServerMessage = round_trip(sample);
        if let ServerMessage::Update { update } = message {
            if let UpdateBody::Outcome { facts, .. } = update.body {
                for fact in &facts.facts {
                    if let OutcomeFact::Noticed {
                        actor, position, ..
                    } = fact
                    {
                        assert_ne!(*actor, facts.self_target);
                        noticed.push(*position);
                    }
                    if let OutcomeFact::DoorChanged {
                        name,
                        open,
                        position,
                    } = fact
                    {
                        doors.push((name.clone(), *open, *position));
                    }
                }
            }
        }
    }
    // The original reveal and the foreign-door recording both notice the actor.
    assert_eq!(noticed, vec![Position { x: 2, y: 0, z: 0 }; 2]);
    assert_eq!(
        doors,
        vec![(
            "wooden door".to_owned(),
            true,
            Position { x: 1, y: 0, z: 0 }
        )]
    );
}

#[test]
fn recorded_watched_step_is_one_named_past_tense_activity() {
    let mut steps = Vec::new();
    for sample in samples()["server"].as_array().unwrap() {
        let message: ServerMessage = round_trip(sample);
        let ServerMessage::Update { update } = message else {
            continue;
        };
        let UpdateBody::Outcome { facts, .. } = update.body else {
            continue;
        };
        facts.validate_at(update.cursor.tick).unwrap();
        for fact in &facts.facts {
            if let OutcomeFact::Activity {
                actor,
                started_at,
                activity,
            } = fact
            {
                assert_ne!(*actor, facts.self_target);
                assert!(*started_at <= update.cursor.tick);
                assert!(facts.actor_names.iter().any(|row| row.actor == *actor));
                steps.push(activity.clone());
            }
        }
    }
    assert_eq!(
        steps,
        [ActivityKind::Move {
            from: Some(Position { x: 2, y: 0, z: 0 }),
            to: Some(Position { x: 1, y: 0, z: 0 }),
        }]
    );
}

#[test]
fn recorded_scripted_user_message_preserves_text_and_control_segments() {
    let expected = serde_json::json!({
        "kind": "user_message", "style": "tutorial",
        "segments": [{"text": "Something small lies here. Pick it up with "},
                     {"control": "pick_up"}, {"text": "."}]
    });
    let recorded = samples();
    let facts: Vec<_> = recorded["server"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|sample| {
            sample
                .pointer("/update/body/facts/facts")
                .and_then(Value::as_array)
        })
        .flatten()
        .filter(|fact| fact["kind"] == "user_message")
        .collect();
    assert!(
        facts.contains(&&expected),
        "recorded scripted tutorial message is missing or changed"
    );
}

#[test]
fn recorded_pickup_refusal_round_trips_as_owner_private_history() {
    let book = samples();
    let (page, refusal) = book["server"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|sample| sample["type"] == "history")
        .find_map(|page| {
            page["page"]["entries"]
                .as_array()?
                .iter()
                .find(|row| row["content"]["type"] == "private_narration")
                .map(|row| (page, row))
        })
        .expect("recorded pickup refusal after save and reopen");
    round_trip::<ServerMessage>(page);
    assert_eq!(refusal["audience"], "private");
    assert_eq!(refusal["author"]["component"], "scheduler");
    assert_eq!(refusal["content"]["recipient"], "local");
    assert_eq!(
        refusal["narration"],
        serde_json::json!([
            "The destination stack cannot hold the selected amount. Try a smaller amount."
        ])
    );
}
