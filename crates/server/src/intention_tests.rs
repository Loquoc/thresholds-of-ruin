use super::*;

impl Engine {
    pub(crate) fn assert_travel_stop_recovery_validates_causality(&self) {
        let sequence = self.archive.records.len() as u64;
        let checkpoint = || Checkpoint::capture(self).encode("travel-stop", sequence);
        assert_eq!(
            Engine::replay(self.archive.clone(), None, None)
                .unwrap()
                .game,
            self.game
        );
        assert_eq!(
            checkpoint().restore(self.archive.clone()).unwrap().game,
            self.game
        );

        #[derive(Debug)]
        enum Change {
            OtherRoot,
            WrongOrdinal,
            WrongDirection,
            WrongDestination,
        }

        for change in [
            Change::OtherRoot,
            Change::WrongOrdinal,
            Change::WrongDirection,
            Change::WrongDestination,
        ] {
            let mut archive = self.archive.clone();
            let first = archive.records.first().unwrap().entry.id.clone();
            let JournalContent::TravelStopped {
                journey,
                step,
                direction,
                destination,
                ..
            } = &mut archive.records.last_mut().unwrap().entry.content
            else {
                panic!("the retained boundary must end in the actual Travel stop");
            };
            match change {
                Change::OtherRoot => {
                    assert_ne!(*journey, first);
                    *journey = first;
                }
                Change::WrongOrdinal => *step += 1,
                Change::WrongDirection => {
                    assert_ne!(*direction, Direction::West);
                    *direction = Direction::West;
                }
                Change::WrongDestination => destination.region.0 += 1,
            }
            assert_eq!(
                Engine::replay(archive.clone(), None, None)
                    .unwrap_err()
                    .code,
                ErrorCode::InvalidArchive,
                "journal replay: {change:?}"
            );
            assert_eq!(
                checkpoint().restore(archive).unwrap_err().code,
                ErrorCode::InvalidArchive,
                "checkpoint restore: {change:?}"
            );
        }
    }
}

#[cfg(test)]
mod intention_admission_tests {
    use super::*;

    #[test]
    fn region_rule_failure_retains_recovery_evidence_without_misclassifying_io() {
        use tor_simulation::{abilities::RuleError, GameError};
        let failure = Failure::region_rule_failure(GameError::Rule(RuleError::InvalidPlan));
        assert!(failure.rollback_error.is_some());
        assert_eq!(failure.code, ErrorCode::InvalidAction);
        assert!(storage_failure().rollback_error.is_none());
        assert!(Failure::region_rule_failure(GameError::UnknownActor)
            .rollback_error
            .is_none());
        assert!(Failure::simulation_failure(GameError::Rule(RuleError::InvalidPlan)).is_none());
    }

    #[test]
    fn host_rollback_replay_retires_only_the_selected_admission_without_repeating_it() {
        let actor = ActorId(1);
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let branch = engine.branch().clone();
        engine
            .command(
                "owner",
                "text",
                actor,
                "admit-wait",
                &branch,
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::Wait,
                },
            )
            .unwrap();
        let tick = engine.game.tick();
        engine
            .retire_rolled_back_intention(actor, None, None)
            .unwrap();
        let reopened = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(reopened.game, engine.game);
        assert_eq!(reopened.game.tick(), tick);
        assert!(reopened.pending_intentions(actor).is_empty());

        let mut forged = engine.archive.clone();
        forged.records.last_mut().unwrap().entry.actor = ActorId(2);
        assert!(Engine::replay(forged, None, None).is_err());
        let mut ordinary_failure = engine.archive.clone();
        let JournalContent::IntentionFailed { cause, .. } =
            &mut ordinary_failure.records.last_mut().unwrap().entry.content
        else {
            panic!("expected a failed intention")
        };
        *cause = crate::journal::FailureCause::Simulation;
        assert!(
            Engine::replay(ordinary_failure, None, None).is_err(),
            "a successful wait cannot replay as a simulation refusal"
        );
    }

    #[test]
    fn immediate_receipt_retry_retains_its_original_actor_and_branch_after_rewind() {
        let actor = ActorId(1);
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        engine.enable_wizard().unwrap();
        let branch = engine.branch().clone();
        let issued = engine.presentation_boundary();
        let command = Command::Annotate {
            attachments: Vec::new(),
            anchor: Anchor::State {
                snapshot: tor_protocol::SnapshotId("issued-original-note".into()),
            },
            text: "Original timeline note".into(),
            source: tor_protocol::ClientSource::User,
            audience: tor_protocol::Audience::Private,
            category: tor_protocol::AnnotationCategory::Note,
        };
        let original = engine
            .command_at_presentation(
                "player",
                "test",
                actor,
                "original-note",
                &branch,
                command.clone(),
                &issued,
            )
            .unwrap();
        engine
            .command(
                "wizard",
                "test",
                actor,
                "rewind",
                &branch,
                Command::Wizard {
                    display_basis: None,
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    operation: WizardOperation::Rewind { target: None },
                },
            )
            .unwrap();
        assert_ne!(engine.branch(), &branch);
        let before = engine.state(actor).unwrap();
        let retried = engine
            .retry("player", actor, "original-note", &branch, &command)
            .unwrap()
            .unwrap();
        assert!(retried.duplicate);
        let wire = serde_json::to_value(engine.request_receipt(&retried)).unwrap();
        assert_eq!(wire["type"], "immediate");
        assert_eq!(
            wire["entry_id"],
            serde_json::to_value(&original.entry.id).unwrap()
        );
        assert_eq!(wire["actor"], serde_json::to_value(actor).unwrap());
        assert_eq!(wire["branch"], serde_json::to_value(branch).unwrap());
        assert_eq!(engine.state(actor).unwrap(), before);
    }

    fn pickup_food(engine: &mut Engine) -> tor_simulation::ItemId {
        let mut landing = engine.game.observe(SimActor(1)).unwrap().location;
        landing.position.x += 1;
        let mut food = tor_simulation::ItemSpec::ordinary(
            "item.food.landing-test".parse().unwrap(),
            "landing food".into(),
        );
        food.class = tor_simulation::ItemClass::Food;
        food.stackable = true;
        engine
            .game
            .place_item_stack(9100, landing, None, 2, food)
            .unwrap()
    }

    fn pickup_plan(
        engine: &Engine,
        result: &CommandResult,
    ) -> Option<tor_simulation::TransferBatch> {
        engine
            .plan_pickup_after_move(result, &[tor_simulation::ItemClass::Food], false)
            .unwrap()
    }

    fn check_landing_selection(
        engine: &Engine,
        result: &CommandResult,
        item: tor_simulation::ItemId,
    ) {
        use tor_simulation::{TransferOperand, TransferTarget};
        let before = engine.game.clone();
        let planned = pickup_plan(engine, result).expect("committed player landing");
        assert_eq!(
            planned.rows(),
            [TransferOperand {
                target: TransferTarget::Item(item),
                quantity: Some(2)
            }]
        );
        assert_eq!(engine.game, before, "selection must not take the item");
    }

    #[test]
    fn pickup_landing_follows_live_walk_not_receipt_retry_or_later_work() {
        let actor = ActorId(1);
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let food = pickup_food(&mut engine);
        let branch = engine.branch().clone();
        let command = Command::AdmitIntention {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            action: Action::Move {
                direction: Direction::East,
            },
        };
        let admit = engine
            .command("owner", "test", actor, "walk", &branch, command.clone())
            .unwrap();
        assert!(pickup_plan(&engine, &admit).is_none());

        let walked = engine.execute_next_intention().unwrap().unwrap();
        check_landing_selection(&engine, &walked, food);
        let retry = engine
            .retry("owner", actor, "walk", &branch, &command)
            .unwrap()
            .unwrap();
        assert!(retry.duplicate && pickup_plan(&engine, &retry).is_none());
        assert!(pickup_plan(
            &engine,
            &CommandResult {
                duplicate: true,
                ..walked.clone()
            }
        )
        .is_none());

        let wait = Command::AdmitIntention {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            action: Action::Wait,
        };
        engine
            .command("owner", "test", actor, "wait", &branch, wait)
            .unwrap();
        assert!(
            pickup_plan(&engine, &walked).is_none(),
            "a later admission invalidates the landing"
        );
        let waited = engine.execute_next_intention().unwrap().unwrap();
        assert!(pickup_plan(&engine, &waited).is_none());
    }

    #[test]
    fn pickup_landing_can_follow_travel_without_creating_an_admission() {
        let actor = ActorId(1);
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let food = pickup_food(&mut engine);
        let dest = engine
            .state(actor)
            .unwrap()
            .observation
            .visible_cells
            .into_iter()
            .find(|cell| cell.position == tor_protocol::Position { x: 3, y: 1, z: 0 })
            .unwrap()
            .key;
        let branch = engine.branch().clone();
        let journey = engine
            .command(
                "owner",
                "test",
                actor,
                "travel",
                &branch,
                Command::Travel {
                    display_basis: None,
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    destination: dest.clone(),
                },
            )
            .unwrap();
        let steps = engine.travel_route(actor, &dest).unwrap();
        assert!(steps.len() >= 2);
        let step = engine
            .admit_travel(actor, &journey.entry.id, 1, steps[0])
            .unwrap();
        assert!(pickup_plan(&engine, &step).is_none());
        let walked = engine.execute_next_intention().unwrap().unwrap();
        check_landing_selection(&engine, &walked, food);
        assert_eq!(
            engine.archive.records.last().unwrap().entry.id,
            walked.entry.id
        );
        engine
            .admit_travel(actor, &journey.entry.id, 2, steps[1])
            .unwrap();
        assert!(pickup_plan(&engine, &walked).is_none());
    }

    fn pickup_scenario() -> Scenario {
        let package = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/magic-items");
        crate::scenario_package::load(&package, 42, None, true).unwrap()
    }

    fn walk_onto_authored_wands(engine: &mut Engine) -> CommandResult {
        let actor = ActorId(1);
        let mut result = None;
        for (key, direction) in [
            ("leave-wands", Direction::North),
            ("return-to-wands", Direction::South),
        ] {
            engine
                .command(
                    "owner",
                    "test",
                    actor,
                    key,
                    &engine.branch().clone(),
                    Command::AdmitIntention {
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        action: Action::Move { direction },
                    },
                )
                .unwrap();
            let walked = engine.execute_next_intention().unwrap().unwrap();
            assert!(matches!(
                walked.entry.content,
                JournalContent::IntentionStarted {
                    event: crate::journal::Event::Moved { .. },
                    ..
                }
            ));
            result = Some(walked);
        }
        result.unwrap()
    }

    fn stage_authored_wand_pickup(engine: &mut Engine, walked: &CommandResult) -> CommandResult {
        let before = engine.game.tick();
        let batch = engine
            .plan_pickup_after_move(walked, &[tor_simulation::ItemClass::Wand], false)
            .unwrap()
            .unwrap();
        let admitted = engine
            .admit_planned_landing_pickup(walked, batch.clone())
            .unwrap();
        let record = engine.archive.records.last().unwrap();
        assert!(record.receipt.is_none());
        assert_eq!(engine.game.tick(), before);
        assert!(matches!(&record.entry.content,
            JournalContent::AutomaticPickupAdmitted { movement, action: Action::TransferBatch(batch), .. }
                if movement == &walked.entry.id && batch.rows().len() == 2));
        assert!(!record.entry.visible_to(ActorId(1), "owner"));
        assert!(engine
            .plan_pickup_after_move(walked, &[tor_simulation::ItemClass::Wand], false)
            .unwrap()
            .is_none());
        assert!(engine.admit_planned_landing_pickup(walked, batch).is_err());
        admitted
    }

    #[test]
    fn automatic_pickup_journal_and_checkpoint_preserve_the_exact_admission() {
        let mut engine = Engine::memory(pickup_scenario()).unwrap();
        let walked = walk_onto_authored_wands(&mut engine);
        let only_move = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert!(only_move.game.pending_intention(SimActor(1)).is_none());

        let admitted = stage_authored_wand_pickup(&mut engine, &walked);
        let disk = || {
            let bytes =
                serde_json::to_vec(&Checkpoint::capture(&engine).encode("auto-pickup", 1)).unwrap();
            crate::storage::codec::strict::<DiskCheckpoint>(&bytes).unwrap()
        };
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        let restored = disk().restore(engine.archive.clone()).unwrap();
        for mut recovered in [replayed, restored] {
            assert_eq!(recovered.game, engine.game);
            let pickup = recovered.execute_next_intention().unwrap().unwrap();
            assert!(
                matches!(pickup.entry.content, JournalContent::IntentionStarted { admission, .. } if admission == admitted.entry.id)
            );
            assert!(recovered.game.pending_intention(SimActor(1)).is_none());
            assert_eq!(
                recovered
                    .game
                    .observe(SimActor(1))
                    .unwrap()
                    .ground_items
                    .iter()
                    .filter(|row| row.class == tor_simulation::ItemClass::Wand)
                    .count(),
                0,
            );
            assert!(recovered.execute_next_intention().unwrap().is_none());
            assert_eq!(
                Engine::replay(recovered.archive.clone(), None, None)
                    .unwrap()
                    .game,
                recovered.game
            );
        }
        for corrupt in [0, 1, 2] {
            let mut archive = engine.archive.clone();
            let JournalContent::AutomaticPickupAdmitted {
                movement,
                destination,
                action,
                ..
            } = &mut archive.records.last_mut().unwrap().entry.content
            else {
                unreachable!()
            };
            match corrupt {
                0 => *movement = EntryId(uuid::Uuid::new_v4().to_string()),
                1 => destination.region.0 += 1,
                _ => *action = Action::Wait,
            }
            assert!(Engine::replay(archive.clone(), None, None).is_err());
            assert!(disk().restore(archive).is_err());
        }
    }

    #[test]
    fn automatic_pickup_reopens_from_sqlite_with_and_without_checkpoint() {
        for interval in [1, 0] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("pickup.db");
            let policy = crate::SavePolicy {
                checkpoint_interval: interval,
                ..Default::default()
            };
            let scenario = pickup_scenario();
            let mut engine =
                Engine::open_with_policy(&path, scenario.clone(), policy.clone()).unwrap();
            let walked = walk_onto_authored_wands(&mut engine);
            let admitted = stage_authored_wand_pickup(&mut engine, &walked);
            engine.flush().unwrap();
            assert_eq!(engine.save_status().checkpoint_sequence > 0, interval == 1);
            let before = engine.game.clone();
            drop(engine);

            let mut reopened = Engine::open_with_policy(&path, scenario, policy).unwrap();
            assert_eq!(
                reopened.recovery_profile().checkpoint_sequence > 0,
                interval == 1
            );
            assert_eq!(
                reopened.recovery_profile().records_replayed > 0,
                interval == 0
            );
            assert_eq!(reopened.game, before);
            let pickup = reopened.execute_next_intention().unwrap().unwrap();
            assert!(
                matches!(pickup.entry.content, JournalContent::IntentionStarted { admission, .. } if admission == admitted.entry.id)
            );
            assert!(reopened.execute_next_intention().unwrap().is_none());
        }
    }

    #[test]
    fn native_travel_admission_replays_and_proves_journey_order_and_destination() {
        let actor = ActorId(1);
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let state = engine.state(actor).unwrap();
        let state_boundary = engine.causal_boundary(actor).unwrap();
        let destination = state
            .observation
            .visible_cells
            .iter()
            .find(|cell| cell.position == tor_protocol::Position { x: 3, y: 1, z: 0 })
            .unwrap()
            .key
            .clone();
        let root = engine
            .command(
                "player",
                "test",
                actor,
                "journey",
                &engine.branch().clone(),
                Command::Travel {
                    display_basis: None,
                    expected_boundary: state_boundary,
                    destination: destination.clone(),
                },
            )
            .unwrap();
        let steps = engine.travel_route(actor, &destination).unwrap();
        assert!(steps.len() >= 2);
        let before = engine.game.clone();
        assert!(engine
            .admit_travel(actor, &root.entry.id, 2, steps[0])
            .is_err());
        assert_eq!(engine.game, before);
        let revision = engine.causal_boundary(actor).unwrap();
        let admitted = engine
            .admit_travel(actor, &root.entry.id, 1, steps[0])
            .unwrap();
        assert!(engine.disclose_entry(&admitted.entry).is_none());
        assert!(engine.archive.records.last().unwrap().receipt.is_none());
        assert_eq!(engine.causal_boundary(actor).unwrap(), revision + 1);
        assert_eq!(engine.game.tick(), before.tick());
        assert!(engine.pending_intentions(actor).is_empty());
        assert!(engine
            .admit_travel(actor, &root.entry.id, 2, steps[1])
            .is_err());
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(replayed.game, engine.game);
        let restored = Checkpoint::capture(&engine)
            .encode("travel", 1)
            .restore(engine.archive.clone())
            .unwrap();
        assert_eq!(restored.game, engine.game);
        assert_eq!(
            restored
                .history_index
                .latest_travel_boundary(&root.entry.id),
            engine.history_index.latest_travel_boundary(&root.entry.id)
        );
        let mut cancelled = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert!(cancelled
            .command(
                "player",
                "test",
                actor,
                "manual-native-cancel",
                &cancelled.branch().clone(),
                Command::CancelIntention {
                    step: None,
                    expected_boundary: revision,
                    admission: admitted.entry.id.clone()
                }
            )
            .is_err());
        let cancellation = cancelled.cancel_travel(actor).unwrap().unwrap();
        assert!(cancellation
            .entry
            .intention_ends
            .iter()
            .any(|end| end.kind == crate::journal::IntentionEndKind::Cancelled));
        assert_eq!(cancelled.game.tick(), before.tick());
        assert!(cancelled
            .game
            .pending_intention(SimActor(actor.0))
            .is_none());
        assert!(cancelled.cancel_travel(actor).unwrap().is_none());
        assert!(cancelled
            .admit_travel(actor, &root.entry.id, 2, steps[1])
            .is_err());
        assert_eq!(
            Engine::replay(cancelled.archive.clone(), None, None)
                .unwrap()
                .game,
            cancelled.game
        );
        assert_eq!(
            Checkpoint::capture(&cancelled)
                .encode("cancelled-travel", 1)
                .restore(cancelled.archive.clone())
                .unwrap()
                .game,
            cancelled.game
        );
        let position = engine.history_index.find(&admitted.entry.id).unwrap();
        for corruption in 0..3 {
            let mut archive = engine.archive.clone();
            let JournalContent::TravelIntentionAdmitted {
                journey,
                step,
                destination,
                ..
            } = &mut archive.records[position].entry.content
            else {
                unreachable!()
            };
            match corruption {
                0 => *journey = new_id(),
                1 => *step = 2,
                _ => destination.region = tor_world::RegionId(99),
            }
            assert!(Engine::replay(archive.clone(), None, None).is_err());
            assert!(Checkpoint::capture(&engine)
                .encode("travel", 1)
                .restore(archive)
                .is_err());
        }
        let executed = engine.execute_next_intention().unwrap().unwrap();
        assert!(matches!(
            executed.entry.content,
            JournalContent::IntentionStarted { .. }
        ));
        assert!(engine
            .admit_travel(actor, &root.entry.id, 3, steps[1])
            .is_err());
        engine
            .admit_travel(actor, &root.entry.id, 2, steps[1])
            .unwrap();
        assert_eq!(
            Engine::replay(engine.archive.clone(), None, None)
                .unwrap()
                .game,
            engine.game
        );
        assert_eq!(
            Checkpoint::capture(&engine)
                .encode("travel", 2)
                .restore(engine.archive.clone())
                .unwrap()
                .game,
            engine.game
        );
    }

    #[test]
    fn journal_phase_snapshots_share_actors_a_record_leaves_unchanged() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&source, 42, None, false).unwrap())
                .unwrap();
        let admit = |engine: &mut Engine, actor: ActorId, action: Action| {
            engine
                .command(
                    "p",
                    "test",
                    actor,
                    &format!("admit-{}", actor.0),
                    &engine.branch().clone(),
                    Command::AdmitIntention {
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        action,
                    },
                )
                .unwrap();
        };
        admit(&mut engine, ActorId(1), Action::Wait);
        admit(&mut engine, ActorId(2), Action::Wait);
        let mut lifecycle =
            super::super::intention_lifecycle::JournalLifecycle::new(engine.archive.branch.clone());
        for record in &engine.archive.records {
            lifecycle.observe(record).unwrap();
        }
        // The latest record admitted actor 2's work: only that actor's phases
        // are new; actor 1's are the previous snapshot's own allocation.
        assert_eq!(
            lifecycle.phases_shared_with_previous_snapshot(),
            vec![(ActorId(1), true), (ActorId(2), false)]
        );
    }

    #[test]
    fn intention_derivation_reads_only_preparations_of_changed_actors() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&source, 42, None, false).unwrap())
                .unwrap();
        let actor = ActorId(1);
        engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        let before = engine.game.clone();
        let held = before.preparation(SimActor(1)).unwrap();
        assert!(held.active);
        let intention = held.intention.unwrap();
        // An entry naming other work, from another actor.
        let unrelated = tor_simulation::IntentionId(intention.0 + 1000);
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id: new_id(),
            branch: BranchId(uuid::Uuid::new_v4().to_string()),
            actor: ActorId(2),
            tick: before.tick(),
            author: Author::Backend {
                component: "scheduler".into(),
            },
            audience: Audience::Actor,
            content: JournalContent::IntentionChanged {
                admission: new_id(),
                intention: unrelated,
                change: crate::journal::IntentionChange::Cancelled,
            },
        };
        let derive = |after: &Game| {
            super::super::intention::derive_intention_changes(&before, after, &entry, true)
        };
        // An unchanged holder's preparation is not read.
        let unchanged = derive(&before.clone());
        assert_eq!(unchanged.actor_visits, 0);
        assert!(unchanged.suspensions.is_empty());
        // A changed holder's preparation is read, and its pause is found.
        let mut paused = before.clone();
        paused.pause_preparation(SimActor(1)).unwrap();
        let changed = derive(&paused);
        assert_eq!(changed.actor_visits, 1);
        assert_eq!(
            changed.suspensions,
            vec![crate::journal::IntentionSuspension { actor, intention }]
        );
    }

    #[test]
    fn unloaded_travel_work_has_terminal_facts_for_cancellation() {
        let mut before = Game::region_corridor(42, 2, crate::engine::diagnostic_content().unwrap());
        let actor = before
            .spawn_actor(
                tor_world::Location {
                    region: tor_world::RegionId(1),
                    position: tor_world::Position { x: 1, y: 1, z: 0 },
                },
                std::num::NonZeroU64::new(100).unwrap(),
            )
            .unwrap();
        let intention = before
            .admit_travel_intention(
                actor,
                tor_simulation::TravelStep {
                    direction: tor_world::Direction::East,
                    destination: tor_world::Location {
                        region: tor_world::RegionId(1),
                        position: tor_world::Position { x: 2, y: 1, z: 0 },
                    },
                },
            )
            .unwrap();
        let mut records = tor_simulation::MemoryRecords::default();
        before
            .apply_region_transition(
                &tor_simulation::RegionTransition {
                    active: Default::default(),
                    loaded: std::collections::BTreeSet::from([tor_world::RegionId(2)]),
                },
                &mut records,
            )
            .unwrap();
        assert!(!before.loaded_actor_ids().any(|loaded| loaded == actor));
        assert!(before.known_actor_region(actor).is_some());
        assert_eq!(before.pending_intention(actor).unwrap().id, intention);
        let mut after = before.clone();
        assert!(after
            .cancel_intention_with_step(actor, intention, Some(tor_world::Direction::East))
            .is_err());
        assert_eq!(after, before, "detached actors cannot take an escape step");
        after.cancel_intention(actor, intention).unwrap();
        assert!(!after.loaded_actor_ids().any(|loaded| loaded == actor));
        assert!(after.pending_intention(actor).is_none());
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id: new_id(),
            branch: BranchId(uuid::Uuid::new_v4().to_string()),
            actor: ActorId(actor.0),
            tick: before.tick(),
            author: Author::Backend {
                component: "scheduler".into(),
            },
            audience: Audience::Actor,
            content: JournalContent::IntentionChanged {
                admission: new_id(),
                intention,
                change: crate::journal::IntentionChange::Cancelled,
            },
        };
        assert_eq!(
            super::super::intention::derive_intention_changes(&before, &after, &entry, true).ends,
            vec![crate::journal::IntentionEnd {
                actor: ActorId(actor.0),
                intention,
                kind: crate::journal::IntentionEndKind::Cancelled
            }]
        );
    }

    /// An immediate action resolves in its own record even when that record
    /// also detaches the actor's region. Only work a detached actor still holds
    /// waits for the region to return; a finished step does not.
    #[test]
    fn immediate_start_resolves_when_its_record_detaches_the_actor() {
        let mut before = Game::region_corridor(42, 2, crate::engine::diagnostic_content().unwrap());
        let start = tor_world::Location {
            region: tor_world::RegionId(1),
            position: tor_world::Position { x: 1, y: 1, z: 0 },
        };
        let actor = before
            .spawn_actor(start, std::num::NonZeroU64::new(100).unwrap())
            .unwrap();
        let intention = before
            .admit_intention(
                actor,
                tor_simulation::Action::Move(tor_world::Direction::East),
                tor_simulation::IntentionOrigin::Autonomous,
            )
            .unwrap();
        let mut after = before.clone();
        let executed = after.execute_next_intention().unwrap();
        assert_eq!(executed.intention.id, intention);
        assert!(executed.outcome.is_ok(), "{:?}", executed.outcome);
        let moved = after.wizard_location(actor).unwrap();
        assert_ne!(moved, start, "the step is the immediate action under test");
        let mut records = tor_simulation::MemoryRecords::default();
        after
            .apply_region_transition(
                &tor_simulation::RegionTransition {
                    active: Default::default(),
                    loaded: std::collections::BTreeSet::from([tor_world::RegionId(2)]),
                },
                &mut records,
            )
            .unwrap();
        assert!(!after.loaded_actor_ids().any(|loaded| loaded == actor));
        assert!(after.known_actor_region(actor).is_some());
        let position = |at: tor_world::Location| crate::journal::Position {
            region: at.region.0,
            x: at.position.x,
            y: at.position.y,
            z: at.position.z,
        };
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id: new_id(),
            branch: BranchId(uuid::Uuid::new_v4().to_string()),
            actor: ActorId(actor.0),
            tick: before.tick(),
            author: Author::Backend {
                component: "scheduler".into(),
            },
            audience: Audience::Actor,
            content: JournalContent::IntentionStarted {
                admission: new_id(),
                intention,
                action: Action::Move {
                    direction: Direction::East,
                },
                event: crate::journal::Event::Moved {
                    from: position(start),
                    to: position(moved),
                },
            },
        };
        assert_eq!(
            super::super::intention::derive_intention_changes(&before, &after, &entry, true).ends,
            vec![crate::journal::IntentionEnd {
                actor: ActorId(actor.0),
                intention,
                kind: crate::journal::IntentionEndKind::Resolved
            }],
            "recovery requires every immediate start to carry its resolution"
        );
    }

    #[test]
    fn native_travel_storage_rejections_preserve_admission_execution_and_cancellation() {
        for interval in [1, 4096] {
            for operation in ["admission", "execution", "cancellation"] {
                let directory = tempfile::tempdir().unwrap();
                let path = directory.path().join("travel.db");
                let scenario = Scenario::two_room(42);
                let policy = crate::SavePolicy {
                    checkpoint_interval: interval,
                    ..Default::default()
                };
                let actor = ActorId(1);
                let mut engine =
                    Engine::open_with_policy(&path, scenario.clone(), policy.clone()).unwrap();
                let state = engine.state(actor).unwrap();
                let state_boundary = engine.causal_boundary(actor).unwrap();
                let destination = state
                    .observation
                    .visible_cells
                    .iter()
                    .find(|cell| cell.position == tor_protocol::Position { x: 3, y: 1, z: 0 })
                    .unwrap()
                    .key
                    .clone();
                let command = Command::Travel {
                    display_basis: None,
                    expected_boundary: state_boundary,
                    destination: destination.clone(),
                };
                let root = engine
                    .command(
                        "player",
                        "test",
                        actor,
                        "journey",
                        &engine.branch().clone(),
                        command.clone(),
                    )
                    .unwrap();
                let step = engine.travel_route(actor, &destination).unwrap()[0];
                let admission = if operation == "admission" {
                    None
                } else {
                    Some(
                        engine
                            .admit_travel(actor, &root.entry.id, 1, step)
                            .unwrap()
                            .entry
                            .id,
                    )
                };
                engine.flush().unwrap();
                drop(engine);
                let mut rejected = Engine::open_with_policy(
                    &path,
                    scenario.clone(),
                    crate::SavePolicy {
                        max_pending_bytes: 1,
                        ..policy.clone()
                    },
                )
                .unwrap();
                let before = rejected.game.clone();
                let revision = rejected.causal_boundary(actor).unwrap();
                let records = rejected.archive.records.len();
                let receipts = rejected.receipts.len();
                let sequence = rejected.save_status().accepted_sequence;
                let counts = rejected.profile_counts();
                for _ in 0..2 {
                    let error = match operation {
                        "admission" => rejected
                            .admit_travel(actor, &root.entry.id, 1, step)
                            .unwrap_err(),
                        "execution" => rejected.execute_next_intention().unwrap_err(),
                        _ => rejected.cancel_travel(actor).unwrap_err(),
                    };
                    assert_eq!(
                        error.code,
                        ErrorCode::StorageFailure,
                        "{operation}/{interval}"
                    );
                    assert_eq!(rejected.game, before);
                    assert_eq!(rejected.causal_boundary(actor).unwrap(), revision);
                    assert_eq!(rejected.archive.records.len(), records);
                    assert_eq!(rejected.receipts.len(), receipts);
                    assert_eq!(rejected.save_status().accepted_sequence, sequence);
                    assert_eq!(rejected.profile_counts(), counts);
                }
                drop(rejected);
                let mut recovered =
                    Engine::open_with_policy(&path, scenario.clone(), policy.clone()).unwrap();
                assert_eq!(recovered.game, before);
                match operation {
                    "admission" => {
                        let mut expected = before.clone();
                        let identity = expected
                            .admit_travel_intention(SimActor(actor.0), step)
                            .unwrap();
                        let result = recovered
                            .admit_travel(actor, &root.entry.id, 1, step)
                            .unwrap();
                        assert!(
                            matches!(result.entry.content, JournalContent::TravelIntentionAdmitted { intention, .. } if intention == identity)
                        );
                        assert_eq!(recovered.game, expected);
                    }
                    "execution" => {
                        let result = recovered.execute_next_intention().unwrap().unwrap();
                        assert!(
                            matches!(result.entry.content, JournalContent::IntentionStarted { admission: ref source, .. } if Some(source) == admission.as_ref())
                        );
                        assert_eq!(recovered.game.tick(), before.tick() + 100);
                    }
                    _ => {
                        let result = recovered.cancel_travel(actor).unwrap().unwrap();
                        assert!(
                            matches!(result.entry.content, JournalContent::IntentionChanged { admission: ref source, change: crate::journal::IntentionChange::Cancelled, .. } if Some(source) == admission.as_ref())
                        );
                        assert_eq!(recovered.game.tick(), before.tick());
                        assert!(recovered
                            .game
                            .pending_intention(SimActor(actor.0))
                            .is_none());
                    }
                }
                let expected = recovered.game.clone();
                assert!(
                    recovered
                        .command(
                            "player",
                            "test",
                            actor,
                            "journey",
                            &root.entry.branch,
                            command
                        )
                        .unwrap()
                        .duplicate
                );
                assert_eq!(recovered.game, expected);
                recovered.flush().unwrap();
                drop(recovered);
                let reopened = Engine::open_with_policy(&path, scenario, policy).unwrap();
                assert_eq!(reopened.game, expected);
                assert_eq!(
                    Engine::replay(reopened.archive.clone(), None, None)
                        .unwrap()
                        .game,
                    expected
                );
            }
        }
    }

    fn autonomous_fixture() -> Engine {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let scenario = crate::scenario_package::load(&source, 42, None, false).unwrap();
        autonomous_fixture_from(scenario)
    }

    fn autonomous_fixture_from(scenario: Scenario) -> Engine {
        let mut engine = Engine::memory(scenario).unwrap();
        let actor = ActorId(1);
        engine
            .command(
                "player",
                "test",
                actor,
                "wait-before-ai",
                &engine.branch().clone(),
                Command::Act {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::Wait,
                },
            )
            .unwrap();
        if engine.next_intention_actor().is_some() {
            engine.execute_next_intention().unwrap().unwrap();
        }
        let next = engine.next_actor().expect("AI is due");
        assert!(engine.is_ai(next));
        engine
    }

    #[test]
    fn repeated_autonomous_combat_replays_and_restores_every_execution_boundary() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let template = crate::scenario_package::load(&source, 42, None, false).unwrap();
        let mut package = (**template.package.as_ref().unwrap()).clone();
        // Without its outcome script the run never ends by itself.
        package.manifest.scripting = None;
        package.scripts.clear();
        let hero = package.manifest.characters[0]
            .creature
            .as_ref()
            .unwrap()
            .species
            .clone();
        let hero = package.manifest.creatures.species.get_mut(&hero).unwrap();
        hero.modifiers.retain(|grant| {
            !matches!(
                grant.op,
                crate::creature_authoring::Op::Add {
                    stat: crate::creature_authoring::Stat::Health,
                    ..
                }
            )
        });
        hero.modifiers.push(crate::creature_authoring::Modifier {
            cancellable: false,
            scope: crate::creature_authoring::Scope::Always,
            op: crate::creature_authoring::Op::Add {
                stat: crate::creature_authoring::Stat::Health,
                value: 1_000_000 - 8,
            },
        });
        hero.melee.strikes[0].on_success = vec![serde_json::from_value(serde_json::json!({
            "kind":"damage", "damage":{"kind":"components", "components":[{
                "category":"keen", "descriptor":null, "amount":{"kind":"fixed", "amount":1}
            }]}
        }))
        .unwrap()];
        let mut regions = package.region_defs().unwrap();
        let enemy = &mut regions[0].actors[0];
        enemy.at = [2, 1, 0];
        let enemy_species = enemy.creature.as_ref().unwrap().species.clone();
        let enemy_species = package
            .manifest
            .creatures
            .species
            .get_mut(&enemy_species)
            .unwrap();
        enemy_species.modifiers.retain(|grant| {
            !matches!(
                grant.op,
                crate::creature_authoring::Op::Add {
                    stat: crate::creature_authoring::Stat::Health,
                    ..
                }
            )
        });
        enemy_species
            .modifiers
            .push(crate::creature_authoring::Modifier {
                cancellable: false,
                scope: crate::creature_authoring::Scope::Always,
                op: crate::creature_authoring::Op::Add {
                    stat: crate::creature_authoring::Stat::Health,
                    value: 1_000_000 - 8,
                },
            });
        let directory = tempfile::tempdir().unwrap();
        crate::scenario_package::write_package_scripted(
            directory.path(),
            &package.manifest,
            &regions,
            &package.rules_source,
            &package.scripts,
        )
        .unwrap();
        crate::scenario_package::validate(directory.path()).unwrap();
        let scenario = crate::scenario_package::load(directory.path(), 42, None, false).unwrap();
        let mut engine = Engine::memory(scenario).unwrap();
        for turn in 0..64 {
            let actor = engine.next_actor().unwrap();
            if engine.is_ai(actor) {
                engine.advance_ai(actor).unwrap();
            } else {
                engine
                    .command(
                        "player",
                        "combat",
                        actor,
                        &turn.to_string(),
                        &engine.branch().clone(),
                        Command::Act {
                            expected_boundary: engine.causal_boundary(actor).unwrap(),
                            action: Action::UseAbility {
                                id: tor_simulation::content_ids::AbilityId::new("basic_melee")
                                    .unwrap(),
                                invocation: crate::actions::AbilityInvocation {
                                    aim: crate::actions::AbilityAim::ActorTarget {
                                        target: SimActor(2),
                                    },
                                    weapon: crate::actions::WeaponSelection::Default,
                                },
                                supplies: Default::default(),
                            },
                        },
                    )
                    .unwrap();
            }
            let restored = Engine::replay(engine.archive.clone(), None, None)
                .unwrap_or_else(|error| panic!("combat boundary {turn}: {error:?}"));
            assert_eq!(restored.game, engine.game, "combat boundary {turn}");
            let checkpoint = Checkpoint::capture(&engine)
                .encode("combat", turn + 1)
                .restore(engine.archive.clone())
                .unwrap_or_else(|error| panic!("combat checkpoint {turn}: {error:?}"));
            assert_eq!(checkpoint.game, engine.game, "combat checkpoint {turn}");
        }
    }

    #[test]
    fn autonomous_execution_is_journaled_without_a_fabricated_rpc_receipt() {
        let mut engine = autonomous_fixture();
        let next = engine.next_actor().unwrap();
        let first = engine.archive.records.len();
        engine.advance_ai(next).unwrap();
        assert!(
            engine.archive.records[first..]
                .iter()
                .all(|record| record.receipt.is_none()),
            "autonomous scheduling must not manufacture authenticated RPC receipts"
        );
    }

    #[test]
    fn an_ai_turn_is_one_record_that_admits_and_executes_the_queue_decision() {
        let mut engine = autonomous_fixture();
        let actor = engine.next_actor().unwrap();
        let position = engine.archive.records.len();
        // Independent oracle: the simulation's own admit-then-execute sequence.
        let mut expected = engine.game.clone();
        let identity = expected.admit_ai_intention(SimActor(actor.0)).unwrap();
        let (tor_simulation::CandidateStep::Settled(execution)
        | tor_simulation::CandidateStep::AwaitingRegions(execution)) =
            expected.execute_next_intention_for_host().unwrap();
        assert_eq!(execution.intention.id, identity);
        let expected_action =
            crate::adapt::recorded_action(execution.action.clone().unwrap()).unwrap();
        let turn = engine.advance_ai(actor).unwrap();
        assert_eq!(
            engine.archive.records.len(),
            position + 1,
            "one record per turn"
        );
        let recorded = &engine.archive.records[position];
        assert_eq!(recorded.entry, turn.entry);
        assert!(
            recorded.receipt.is_none(),
            "an AI turn is not an authenticated RPC"
        );
        assert_eq!(
            recorded.entry.author,
            Author::Backend {
                component: "scheduler".into()
            }
        );
        assert_eq!(recorded.entry.audience, Audience::Actor);
        let JournalContent::IntentionStarted {
            admission,
            intention,
            action,
            ..
        } = &turn.entry.content
        else {
            panic!("AI turn starts its action: {:?}", turn.entry.content);
        };
        assert_eq!(admission, &turn.entry.id, "the turn is its own admission");
        assert_eq!(*intention, identity);
        assert_eq!(action, &expected_action);
        assert_eq!(turn.entry.ai_turn(), Some(identity));
        assert!(matches!(
            turn.entry.admission(),
            Some((id, crate::journal::AdmittedWork::AutonomousDecision)) if id == identity
        ));
        assert_eq!(
            engine.history_index.intention_admission(identity),
            Some(position)
        );
        assert_eq!(
            engine
                .history_index
                .intention_resolution(engine.branch(), identity),
            Some(position)
        );
        assert!(engine.game.pending_intention(SimActor(actor.0)).is_none());
        let viewer = crate::history_index::Viewer {
            actor,
            user: "observer",
            player: false,
        };
        let (page, _) = engine
            .history_index
            .page(viewer, engine.branch(), usize::MAX, 64);
        assert!(
            page.contains(&position),
            "the turn is in its actor's history"
        );
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        let restored = Checkpoint::capture(&engine)
            .encode("ai-turn", 1)
            .restore(engine.archive.clone())
            .unwrap();
        for recovered in [replayed, restored] {
            assert_eq!(recovered.game, engine.game);
            assert_eq!(recovered.archive.records.len(), position + 1);
        }
    }

    #[test]
    fn effect_free_admission_reuses_unchanged_disclosed_observations() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let scenario = crate::scenario_package::load(&source, 42, None, false).unwrap();
        let mut engine = Engine::memory(scenario).unwrap();
        let actor = ActorId(1);
        assert_eq!(engine.next_actor(), Some(actor));
        let before: Vec<_> = engine
            .actors()
            .into_iter()
            .map(|observer| (observer, engine.state(observer).unwrap()))
            .collect();
        assert!(before.len() > 1, "other observers keep committed views");
        let counts = tor_simulation::diagnostics::work_counts();
        let admitted = engine
            .command(
                "player",
                "test",
                actor,
                "admit-wait",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::Wait,
                },
            )
            .unwrap();
        assert!(admitted.entry.content.admission().is_some());
        for (observer, state) in before {
            assert_eq!(engine.state(observer).unwrap(), state);
        }
        assert_eq!(
            tor_simulation::diagnostics::work_counts().observations,
            counts.observations,
            "effect-free admission must reuse committed views"
        );
    }

    #[test]
    fn an_ai_turn_captures_and_transitions_once_and_only_for_a_due_ai() {
        for profiled in [false, true] {
            let mut engine = autonomous_fixture();
            let actor = engine.next_actor().unwrap();
            let player = ActorId(1);
            assert_ne!(actor, player);
            let before = engine.game.clone();
            let records = engine.archive.records.len();
            let refusal = engine.advance_ai(player).unwrap_err();
            assert_eq!(refusal.code, ErrorCode::InvalidAction);
            assert_eq!(engine.game, before);
            assert_eq!(engine.archive.records.len(), records);
            let result = if profiled {
                let (result, profile) = engine.advance_ai_profiled(actor).unwrap();
                assert_eq!(profile.candidate_captures, 1, "one candidate per turn");
                assert_eq!(profile.simulation_transitions, 1);
                result
            } else {
                engine.advance_ai(actor).unwrap()
            };
            assert_eq!(engine.archive.records.len(), records + 1);
            assert!(result.entry.ai_turn().is_some());
            assert!(engine.game.pending_intention(SimActor(actor.0)).is_none());
        }
    }

    #[test]
    fn rejected_ai_turn_leaves_nothing_queued_and_retries_with_the_same_identity() {
        for interval in [1, 4096] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("rejected-ai.db");
            let scenario = autonomous_fixture().archive.scenario.clone();
            let policy = crate::SavePolicy {
                checkpoint_interval: interval,
                ..Default::default()
            };
            let mut engine =
                Engine::open_with_policy(&path, scenario.clone(), policy.clone()).unwrap();
            let player = ActorId(1);
            engine
                .command(
                    "p",
                    "test",
                    player,
                    "wait",
                    &engine.branch().clone(),
                    Command::Act {
                        expected_boundary: engine.causal_boundary(player).unwrap(),
                        action: Action::Wait,
                    },
                )
                .unwrap();
            let actor = engine.next_actor().unwrap();
            assert!(engine.is_ai(actor));
            let identity = engine
                .game
                .clone()
                .admit_ai_intention(SimActor(actor.0))
                .unwrap();
            engine.flush().unwrap();
            drop(engine);
            let mut rejected = Engine::open_with_policy(
                &path,
                scenario.clone(),
                crate::SavePolicy {
                    max_pending_bytes: 1,
                    ..policy.clone()
                },
            )
            .unwrap();
            let before = rejected.game.clone();
            let records = rejected.archive.records.len();
            let sequence = rejected.save_status().accepted_sequence;
            let counts = rejected.profile_counts();
            for _ in 0..2 {
                assert!(rejected.advance_ai(actor).is_err());
                assert_eq!(rejected.game, before, "nothing stays queued");
                assert_eq!(rejected.archive.records.len(), records);
                assert_eq!(rejected.save_status().accepted_sequence, sequence);
                assert_eq!(rejected.profile_counts(), counts);
            }
            drop(rejected);
            let mut recovered = Engine::open_with_policy(&path, scenario, policy).unwrap();
            assert_eq!(recovered.game, before);
            let result = recovered.advance_ai(actor).unwrap();
            assert!(matches!(&result.entry.content,
                JournalContent::IntentionStarted { admission, intention, .. }
                if *admission == result.entry.id && *intention == identity));
            assert!(recovered.archive.records.last().unwrap().receipt.is_none());
            recovered.flush().unwrap();
            drop(recovered);
            let reopened =
                Engine::open(&path, autonomous_fixture().archive.scenario.clone()).unwrap();
            assert_eq!(
                reopened.archive.records.last().unwrap().entry,
                result.entry,
                "a stored self-admission decodes to the record's own ID"
            );
        }
    }

    #[test]
    fn checkpoint_rejects_forged_autonomous_author_actor_and_preparation_target() {
        // Keep the guard's preparation alive across the player's next due turn.
        let (_directory, scenario) = interruption_scenario_with_guard_windup(600);
        let mut engine = autonomous_fixture_from(scenario);
        let actor = engine.next_actor().unwrap();
        engine.advance_ai(actor).unwrap();
        assert!(engine.game.preparation(SimActor(actor.0)).is_some());
        for corruption in ["author", "actor", "target"] {
            let mut archive = engine.archive.clone();
            if corruption == "target" {
                let record = archive.records.last_mut().unwrap();
                let JournalContent::IntentionStarted { action, event, .. } =
                    &mut record.entry.content
                else {
                    panic!("AI execution");
                };
                *action = Action::UseAbility {
                    id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                    invocation: crate::actions::AbilityInvocation {
                        aim: crate::actions::AbilityAim::ActorTarget {
                            target: SimActor(actor.0),
                        },
                        weapon: crate::actions::WeaponSelection::Default,
                    },
                    supplies: Default::default(),
                };
                *event = crate::journal::Event::AbilityStarted {
                    reference: tor_simulation::perception::ActorReferenceKind::Creature,
                    id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                    name: "Attack".into(),
                    target: actor,
                };
            } else {
                let record = archive
                    .records
                    .iter_mut()
                    .rfind(|record| record.entry.ai_turn().is_some())
                    .unwrap();
                if corruption == "author" {
                    record.entry.author = Author::User {
                        user: "scenario-ai".into(),
                    };
                } else {
                    record.entry.actor = ActorId(1);
                }
            }
            assert!(
                Checkpoint::capture(&engine)
                    .encode("forged-ai", 1)
                    .restore(archive)
                    .is_err(),
                "forged {corruption} must not match saved autonomous work"
            );
        }
    }

    #[test]
    fn autonomous_rewind_leaves_no_queue_and_preserves_future_identity_watermark() {
        let mut engine = autonomous_fixture();
        engine.enable_wizard().unwrap();
        let player = ActorId(1);
        let actor = engine.next_actor().unwrap();
        let marker = engine
            .command(
                "p",
                "test",
                player,
                "before-ai",
                &engine.branch().clone(),
                Command::Wizard {
                    display_basis: None,
                    expected_boundary: engine.causal_boundary(player).unwrap(),
                    operation: WizardOperation::SetPlaceHint {
                        position: Position {
                            region: 1,
                            x: 3,
                            y: 1,
                            z: 0,
                        },
                        present: true,
                    },
                },
            )
            .unwrap();
        let first = engine.advance_ai(actor).unwrap().entry.ai_turn().unwrap();
        engine
            .command(
                "p",
                "test",
                player,
                "future-player",
                &engine.branch().clone(),
                Command::Act {
                    expected_boundary: engine.causal_boundary(player).unwrap(),
                    action: Action::Wait,
                },
            )
            .unwrap();
        let abandoned = engine.advance_ai(actor).unwrap().entry.ai_turn().unwrap();
        assert!(abandoned > first);
        let old_branch = engine.branch().clone();
        engine
            .command(
                "p",
                "test",
                player,
                "rewind-ai",
                &old_branch,
                Command::Wizard {
                    display_basis: None,
                    expected_boundary: engine.causal_boundary(player).unwrap(),
                    operation: WizardOperation::Rewind {
                        target: Some(marker.entry.id),
                    },
                },
            )
            .unwrap();
        assert_ne!(engine.branch(), &old_branch);
        assert_eq!(engine.next_actor(), Some(actor));
        assert!(
            engine.game.pending_intention(SimActor(actor.0)).is_none(),
            "no AI decision is queued between boundaries"
        );
        let check = |engine: &Engine| {
            for recovered in [
                Engine::replay(engine.archive.clone(), None, None).unwrap(),
                Checkpoint::capture(engine)
                    .encode("rewound-ai", 1)
                    .restore(engine.archive.clone())
                    .unwrap(),
            ] {
                assert_eq!(recovered.game, engine.game);
                assert_eq!(recovered.branch(), engine.branch());
            }
        };
        check(&engine);
        let repeated = engine.advance_ai(actor).unwrap();
        let repeated_id = repeated.entry.ai_turn().unwrap();
        assert!(
            repeated_id > abandoned,
            "a rewound branch never reuses an abandoned intention identity"
        );
        check(&engine);
    }

    #[test]
    fn archives_reject_forged_ai_turn_self_admissions() {
        let mut engine = autonomous_fixture();
        let actor = engine.next_actor().unwrap();
        let position = engine.archive.records.len();
        engine.advance_ai(actor).unwrap();
        let previous = engine.archive.records[position - 1].entry.id.clone();
        let restores = |archive: &Archive| {
            (
                Engine::replay(archive.clone(), None, None).is_ok(),
                Checkpoint::capture(&engine)
                    .encode("forged-turn", 1)
                    .restore(archive.clone())
                    .is_ok(),
            )
        };
        assert_eq!(restores(&engine.archive), (true, true), "positive fixture");
        for forgery in ["continued", "earlier admission", "failed", "player"] {
            let mut archive = engine.archive.clone();
            let entry = &mut archive.records[position].entry;
            let JournalContent::IntentionStarted {
                admission,
                intention,
                action,
                event,
            } = entry.content.clone()
            else {
                panic!("AI turn");
            };
            match forgery {
                "continued" => {
                    entry.content = JournalContent::IntentionContinued {
                        admission,
                        intention,
                        action,
                        event,
                    }
                }
                "earlier admission" => {
                    entry.content = JournalContent::IntentionStarted {
                        admission: previous.clone(),
                        intention,
                        action,
                        event,
                    }
                }
                "failed" => {
                    entry.content = JournalContent::IntentionFailed {
                        admission,
                        intention,
                        cause: crate::journal::FailureCause::Simulation,
                        refusal: None,
                    }
                }
                _ => entry.actor = ActorId(1),
            }
            assert_eq!(
                restores(&archive),
                (false, false),
                "forged {forgery} self-admission"
            );
        }
    }

    #[test]
    fn boundary_retention_is_a_bounded_union_of_gameplay_and_audit_windows() {
        let mut retained = VecDeque::new();
        let mut selectable = Vec::new();
        for index in 0_usize..1_000 {
            let gameplay = index < 600 && index % 3 == 0;
            if gameplay {
                selectable.push(index);
            }
            retained.push_back((index, gameplay));
            retain_boundaries(&mut retained, |b| b.1);
            assert!(retained.len() <= MAX_RETAINED_BOUNDARIES);
            let raw_start = (index + 1).saturating_sub(REWIND_BOUNDARIES);
            for raw in raw_start..=index {
                assert!(retained.iter().any(|b| b.0 == raw));
            }
            for selected in selectable.iter().rev().take(REWIND_BOUNDARIES) {
                assert!(retained.iter().any(|b| b.0 == *selected));
            }
        }
        assert_eq!(retained.len(), MAX_RETAINED_BOUNDARIES);
        assert!(
            !retained.iter().any(|b| b.0 == 0),
            "old gameplay still expires"
        );
    }

    /// The full-history rule `retain_boundaries` maintains incrementally.
    fn retained_by_rescan(history: &[(usize, bool)]) -> Vec<(usize, bool)> {
        let first_raw = history.len().saturating_sub(REWIND_BOUNDARIES);
        let selectable: Vec<_> = history.iter().filter(|b| b.1).map(|b| b.0).collect();
        let latest = &selectable[selectable.len().saturating_sub(REWIND_BOUNDARIES)..];
        history
            .iter()
            .enumerate()
            .filter(|(index, b)| *index >= first_raw || latest.contains(&b.0))
            .map(|(_, b)| *b)
            .collect()
    }

    #[test]
    fn incremental_boundary_retention_matches_a_full_history_rescan() {
        // Long runs of each kind, alternation, and bursts around the window size.
        let patterns: [&dyn Fn(usize) -> bool; 5] = [
            &|i| i % 3 == 0,
            &|i| (i / 200) % 2 == 0,
            &|i| (i / 127) % 3 != 1,
            &|i| (i * 7919) % 11 < 4,
            &|i| i < 129 || i % 257 == 0,
        ];
        for (pattern, selectable) in patterns.iter().enumerate() {
            let mut history = Vec::new();
            let mut retained = VecDeque::new();
            for index in 0_usize..1_200 {
                let boundary = (index, selectable(index));
                history.push(boundary);
                retained.push_back(boundary);
                retain_boundaries(&mut retained, |b| b.1);
                assert_eq!(
                    retained.iter().copied().collect::<Vec<_>>(),
                    retained_by_rescan(&history),
                    "pattern {pattern} after boundary {index}"
                );
            }
        }
    }

    #[test]
    fn private_intention_traffic_preserves_bounded_selectable_rewind_history() {
        let actor = ActorId(1);
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        engine.enable_wizard().unwrap();
        for index in 0..70 {
            engine
                .command(
                    "p",
                    "test",
                    actor,
                    &format!("admit-{index}"),
                    &engine.branch().clone(),
                    Command::AdmitIntention {
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        action: Action::Wait,
                    },
                )
                .unwrap();
            engine.execute_next_intention().unwrap().unwrap();
        }
        assert!(
            engine.boundaries.iter().any(|b| b.id.is_none()),
            "admission must not halve the selectable rewind window"
        );
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "pending",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::Wait,
                },
            )
            .unwrap();
        for index in 0..200 {
            engine.suspend_queued_intention(actor).unwrap().unwrap();
            engine
                .command(
                    "p",
                    "test",
                    actor,
                    &format!("resume-{index}"),
                    &engine.branch().clone(),
                    Command::ResumeIntention {
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        admission: admitted.entry.id.clone(),
                    },
                )
                .unwrap();
        }
        assert!(engine.boundaries.len() <= REWIND_BOUNDARIES * 2);
        assert!(engine.boundaries.iter().any(|b| b.id.is_none()));
        let mut restored = Checkpoint::capture(&engine)
            .encode("rewind", 541)
            .restore(engine.archive.clone())
            .unwrap();
        let mut corrupt = engine.archive.clone();
        let hidden = corrupt
            .records
            .iter_mut()
            .find(|r| matches!(r.entry.content, JournalContent::IntentionChanged { .. }))
            .unwrap();
        assert!(!engine
            .boundaries
            .iter()
            .any(|b| b.id.as_ref() == Some(&hidden.entry.id)));
        hidden.entry.tick += 1;
        assert!(
            Checkpoint::capture(&engine)
                .encode("corrupt-gap", 541)
                .restore(corrupt)
                .is_err(),
            "unretained metadata must still be validated"
        );
        let mut replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(restored.game, engine.game);
        assert_eq!(replayed.game, engine.game);
        for recovered in [&mut engine, &mut restored, &mut replayed] {
            recovered.enable_wizard().unwrap();
            recovered
                .command(
                    "p",
                    "test",
                    actor,
                    "rewind",
                    &recovered.branch().clone(),
                    Command::Wizard {
                        display_basis: None,
                        expected_boundary: recovered.causal_boundary(actor).unwrap(),
                        operation: WizardOperation::Rewind { target: None },
                    },
                )
                .unwrap();
            assert_eq!(recovered.game.tick(), 0);
            assert!(recovered.pending_intentions(actor).is_empty());
        }
    }

    #[test]
    fn queued_lifecycle_replays_retries_and_cancels_original_identity_without_effects() {
        let actor = ActorId(1);
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let branch = engine.branch().clone();
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "queued",
                &branch,
                Command::AdmitIntention {
                    expected_boundary: 0,
                    action: Action::Wait,
                },
            )
            .unwrap();
        let before = engine.state(actor).unwrap();
        let suspended = engine.suspend_queued_intention(actor).unwrap().unwrap();
        assert!(engine.archive.records.last().unwrap().receipt.is_none());
        assert_eq!(engine.state(actor).unwrap(), before);
        assert_eq!(
            engine.pending_intentions(actor)[0].entry_id,
            admitted.entry.id
        );
        assert_eq!(
            engine.pending_intentions(actor)[0].phase,
            IntentionPhase::Suspended
        );
        assert!(engine.execute_next_intention().unwrap().is_none());
        assert!(engine.suspend_queued_intention(actor).unwrap().is_none());
        let verify = |engine: &Engine| {
            let replay = Engine::replay(engine.archive.clone(), None, None).unwrap();
            let restored = Checkpoint::capture(engine)
                .encode("lifecycle", 1)
                .restore(engine.archive.clone())
                .unwrap();
            for recovered in [&replay, &restored] {
                assert_eq!(recovered.game, engine.game);
                assert_eq!(
                    recovered.pending_intentions(actor),
                    engine.pending_intentions(actor)
                );
                assert_eq!(
                    recovered.request_receipt(&admitted),
                    engine.request_receipt(&admitted)
                );
            }
        };
        verify(&engine);
        for corrupt in 0..4 {
            let mut archive = engine.archive.clone();
            let record = archive.records.last_mut().unwrap();
            match corrupt {
                0 => record.entry.actor = ActorId(2),
                1 => {
                    if let JournalContent::IntentionChanged { intention, .. } =
                        &mut record.entry.content
                    {
                        *intention = tor_simulation::IntentionId(99);
                    }
                }
                2 => {
                    if let JournalContent::IntentionChanged { change, .. } =
                        &mut record.entry.content
                    {
                        *change = crate::journal::IntentionChange::Resumed;
                    }
                }
                _ => {
                    record.entry.author = Author::User {
                        user: "forged".into(),
                    }
                }
            }
            assert!(Engine::replay(archive.clone(), None, None).is_err());
            assert!(Checkpoint::capture(&engine)
                .encode("lifecycle", 1)
                .restore(archive)
                .is_err());
        }
        let command = Command::ResumeIntention {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            admission: admitted.entry.id.clone(),
        };
        let resumed = engine
            .command("p", "test", actor, "resume", &branch, command.clone())
            .unwrap();
        assert_eq!(engine.state(actor).unwrap(), before);
        assert_eq!(
            engine.pending_intentions(actor)[0].phase,
            IntentionPhase::Queued
        );
        let retried = engine
            .command("p", "other", actor, "resume", &branch, command)
            .unwrap();
        assert!(retried.duplicate);
        assert_eq!(retried.entry, resumed.entry);
        verify(&engine);
        engine.execute_next_intention().unwrap().unwrap();
        verify(&engine);
        let revision = engine.causal_boundary(actor).unwrap();
        let next = engine
            .command(
                "p",
                "test",
                actor,
                "second",
                &branch,
                Command::AdmitIntention {
                    expected_boundary: revision,
                    action: Action::Wait,
                },
            )
            .unwrap();
        let revision = engine.causal_boundary(actor).unwrap();
        let before = engine.game.clone();
        let count = engine.archive.records.len();
        assert!(engine
            .command(
                "p",
                "test",
                actor,
                "foreign",
                &branch,
                Command::CancelIntention {
                    step: None,
                    expected_boundary: revision,
                    admission: suspended.entry.id
                }
            )
            .is_err());
        assert_eq!(engine.game, before);
        assert_eq!(engine.archive.records.len(), count);
        let cancelled = engine
            .command(
                "p",
                "test",
                actor,
                "cancel",
                &branch,
                Command::CancelIntention {
                    step: None,
                    expected_boundary: revision,
                    admission: next.entry.id.clone(),
                },
            )
            .unwrap();
        assert!(engine.disclose_entry(&cancelled.entry).is_none());
        assert_eq!(
            cancelled.entry.intention_ends[0].kind,
            crate::journal::IntentionEndKind::Cancelled
        );
        assert_eq!(engine.game.tick(), before.tick());
        assert!(engine.pending_intentions(actor).is_empty());
        assert!(matches!(
            engine.request_receipt(&next),
            RequestReceipt::Admitted {
                phase: IntentionPhase::Cancelled,
                ..
            }
        ));
        verify(&engine);
    }

    #[test]
    fn rejected_suspension_and_cancellation_preserve_saved_queue_and_archive() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("lifecycle.db");
        let mut engine = Engine::open(&path, Scenario::two_room(42)).unwrap();
        let branch = engine.branch().clone();
        let admitted = engine
            .command(
                "p",
                "test",
                ActorId(1),
                "queued",
                &branch,
                Command::AdmitIntention {
                    expected_boundary: 0,
                    action: Action::Wait,
                },
            )
            .unwrap();
        engine.flush().unwrap();
        drop(engine);
        let mut engine = Engine::open_with_policy(
            &path,
            Scenario::two_room(42),
            crate::SavePolicy {
                max_pending_bytes: 1,
                ..Default::default()
            },
        )
        .unwrap();
        let before = engine.game.clone();
        let count = engine.archive.records.len();
        assert_eq!(
            engine
                .suspend_queued_intention(ActorId(1))
                .unwrap_err()
                .code,
            ErrorCode::StorageFailure
        );
        assert_eq!(engine.game, before);
        assert_eq!(engine.archive.records.len(), count);
        assert_eq!(
            engine
                .command(
                    "p",
                    "test",
                    ActorId(1),
                    "cancel",
                    &branch,
                    Command::CancelIntention {
                        step: None,
                        expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                        admission: admitted.entry.id
                    }
                )
                .unwrap_err()
                .code,
            ErrorCode::StorageFailure
        );
        assert_eq!(engine.game, before);
        assert_eq!(engine.archive.records.len(), count);
        assert!(
            crate::Service::with_outbound_limits(engine, crate::OutboundLimits::default()).is_err(),
            "startup must refuse to run when required suspension cannot be journaled"
        );
    }

    #[test]
    fn rejected_persistence_preserves_preparation_queue_revisions_and_receipts() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let scenario = crate::scenario_package::load(&root, 42, None, false).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let actor = ActorId(1);
        for stage in [
            "suspend",
            "resume",
            "cancel_active",
            "cancel_suspended",
            "continue",
            "fail_continue",
        ] {
            let path = directory.path().join(format!("{stage}.db"));
            let mut engine = Engine::open(&path, scenario.clone()).unwrap();
            let admitted = engine
                .command(
                    "p",
                    "test",
                    actor,
                    "attack",
                    &engine.branch().clone(),
                    Command::AdmitIntention {
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        action: Action::UseAbility {
                            id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                            invocation: crate::actions::AbilityInvocation {
                                aim: crate::actions::AbilityAim::ActorTarget {
                                    target: SimActor(2),
                                },
                                weapon: crate::actions::WeaponSelection::Default,
                            },
                            supplies: Default::default(),
                        },
                    },
                )
                .unwrap();
            engine.execute_next_intention().unwrap().unwrap();
            if !matches!(stage, "suspend" | "cancel_active") {
                engine.pause_preparation(actor).unwrap().unwrap();
            }
            if stage == "fail_continue" {
                engine.enable_wizard().unwrap();
                engine
                    .command(
                        "p",
                        "test",
                        actor,
                        "move-target",
                        &engine.branch().clone(),
                        Command::Wizard {
                            display_basis: None,
                            expected_boundary: engine.causal_boundary(actor).unwrap(),
                            operation: WizardOperation::Teleport {
                                actor: ActorId(2),
                                position: Position {
                                    region: 1,
                                    x: 3,
                                    y: 1,
                                    z: 0,
                                },
                            },
                        },
                    )
                    .unwrap();
            }
            if matches!(stage, "continue" | "fail_continue") {
                engine
                    .command(
                        "p",
                        "test",
                        actor,
                        "resume",
                        &engine.branch().clone(),
                        Command::ResumeIntention {
                            expected_boundary: engine.causal_boundary(actor).unwrap(),
                            admission: admitted.entry.id.clone(),
                        },
                    )
                    .unwrap();
            }
            engine.flush().unwrap();
            drop(engine);
            let mut engine = Engine::open_with_policy(
                &path,
                scenario.clone(),
                crate::SavePolicy {
                    max_pending_bytes: 1,
                    ..Default::default()
                },
            )
            .unwrap();
            let before = engine.game.clone();
            let causal_position = engine.archive.records.len();
            let boundaries = engine.boundaries.clone();
            let receipt = engine.request_receipt(&admitted);
            let record_count = engine.archive.records.len();
            let receipt_count = engine.receipts.len();
            let error = match stage {
                "suspend" => engine.pause_preparation(actor).unwrap_err(),
                "continue" | "fail_continue" => engine.execute_next_intention().unwrap_err(),
                _ => engine
                    .command(
                        "p",
                        "test",
                        actor,
                        "rejected",
                        &engine.branch().clone(),
                        if stage == "resume" {
                            Command::ResumeIntention {
                                expected_boundary: engine.causal_boundary(actor).unwrap(),
                                admission: admitted.entry.id.clone(),
                            }
                        } else {
                            Command::CancelIntention {
                                step: None,
                                expected_boundary: engine.causal_boundary(actor).unwrap(),
                                admission: admitted.entry.id.clone(),
                            }
                        },
                    )
                    .unwrap_err(),
            };
            assert_eq!(error.code, ErrorCode::StorageFailure, "{stage}");
            assert_eq!(engine.game, before, "{stage}");
            assert_eq!(engine.archive.records.len(), causal_position, "{stage}");
            assert_eq!(engine.archive.records.len(), record_count, "{stage}");
            assert_eq!(engine.receipts.len(), receipt_count, "{stage}");
            assert_eq!(engine.request_receipt(&admitted), receipt, "{stage}");
            assert_eq!(engine.boundaries.len(), boundaries.len());
            assert!(engine
                .boundaries
                .iter()
                .zip(&boundaries)
                .all(|(after, before)| Arc::ptr_eq(after, before)));
        }
    }

    #[test]
    fn paused_attack_recovery_preserves_original_admission_through_continuation_and_cancel() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&root, 42, None, false).unwrap()).unwrap();
        let actor = ActorId(1);
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        let verify = |engine: &Engine| {
            let replay = Engine::replay(engine.archive.clone(), None, None).unwrap();
            let restored = Checkpoint::capture(engine)
                .encode("paused-attack", 1)
                .restore(engine.archive.clone())
                .unwrap_or_else(|error| {
                    panic!(
                        "checkpoint after {:?}: {error:?}",
                        engine.archive.records.last().unwrap().entry.content
                    )
                });
            for recovered in [&replay, &restored] {
                assert_eq!(recovered.game, engine.game);
                assert_eq!(
                    recovered.pending_intentions(actor),
                    engine.pending_intentions(actor)
                );
                assert_eq!(
                    recovered.request_receipt(&admitted),
                    engine.request_receipt(&admitted)
                );
            }
        };
        let active_state = engine.state(actor).unwrap();
        let active_boundary = engine.causal_boundary(actor).unwrap();
        engine.pause_preparation(actor).unwrap().unwrap();
        let suspended_state = engine.state(actor).unwrap();
        assert_ne!(suspended_state.observation, active_state.observation);
        assert!(
            !suspended_state
                .observation
                .combat
                .as_ref()
                .unwrap()
                .preparation_active
        );
        assert!(
            engine.causal_boundary(actor).unwrap() > active_boundary,
            "suspension commits a new causal boundary even at the same tick"
        );
        let pending = engine.pending_intentions(actor);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].entry_id, admitted.entry.id);
        assert_eq!(pending[0].phase, IntentionPhase::Paused);
        assert!(
            engine.archive.records.last().unwrap().receipt.is_none(),
            "scheduler suspension must not fabricate a client request"
        );
        assert!(matches!(
            engine.request_receipt(&admitted),
            RequestReceipt::Admitted {
                phase: IntentionPhase::Paused,
                ..
            }
        ));
        verify(&engine);
        let before = engine.game.clone();
        let resume = Command::ResumeIntention {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            admission: admitted.entry.id.clone(),
        };
        let resumed = engine
            .command(
                "p",
                "test",
                actor,
                "resume-started",
                &engine.branch().clone(),
                resume.clone(),
            )
            .unwrap();
        assert_eq!(engine.game.tick(), before.tick());
        assert_eq!(
            engine.game.preparation(SimActor(actor.0)),
            before.preparation(SimActor(actor.0))
        );
        let pending = engine.pending_intentions(actor);
        assert_eq!(
            pending.len(),
            1,
            "queued continuation and preparation share one identity"
        );
        assert_eq!(pending[0].entry_id, admitted.entry.id);
        assert_eq!(pending[0].phase, IntentionPhase::Queued);
        verify(&engine);
        let continued = engine.execute_next_intention().unwrap().unwrap();
        assert_eq!(
            serde_json::to_value(&continued.entry.content).unwrap()["type"],
            serde_json::json!("intention_continued")
        );
        assert!(engine.archive.records.last().unwrap().receipt.is_none());
        assert_eq!(
            engine.pending_intentions(actor)[0].phase,
            IntentionPhase::Started
        );
        verify(&engine);
        let before_retry = engine.game.clone();
        let retry = engine
            .command(
                "p",
                "test",
                actor,
                "resume-started",
                &engine.branch().clone(),
                resume,
            )
            .unwrap();
        assert_eq!(retry.entry, resumed.entry);
        assert_eq!(engine.game, before_retry);
        let before_cancel = engine.state(actor).unwrap();
        let before_cancel_boundary = engine.causal_boundary(actor).unwrap();
        engine
            .command(
                "p",
                "test",
                actor,
                "cancel-started",
                &engine.branch().clone(),
                Command::CancelIntention {
                    step: None,
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    admission: admitted.entry.id.clone(),
                },
            )
            .unwrap();
        let after_cancel = engine.state(actor).unwrap();
        assert!(after_cancel
            .observation
            .combat
            .as_ref()
            .unwrap()
            .preparation_remaining
            .is_none());
        assert!(engine.causal_boundary(actor).unwrap() > before_cancel_boundary);
        assert_ne!(after_cancel.observation, before_cancel.observation);
        assert!(engine.pending_intentions(actor).is_empty());
        assert!(engine.game.preparation(SimActor(actor.0)).is_none());
        assert!(matches!(
            engine.request_receipt(&admitted),
            RequestReceipt::Admitted {
                phase: IntentionPhase::Cancelled,
                ..
            }
        ));
        verify(&engine);
        assert_eq!(
            engine
                .archive
                .records
                .iter()
                .filter(|record| matches!(
                    record.entry.content,
                    JournalContent::IntentionAdmitted { .. }
                ))
                .count(),
            1
        );
    }

    #[test]
    fn cancelling_original_preparation_preserves_independent_admission_through_recovery() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&source, 42, None, false).unwrap())
                .unwrap();
        let actor = ActorId(1);
        let attack = engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        engine.pause_preparation(actor).unwrap().unwrap();
        let later = engine
            .command(
                "p",
                "test",
                actor,
                "later",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::Wait,
                },
            )
            .unwrap();
        let queued = engine.game.pending_intention(SimActor(1)).unwrap().clone();
        let tick = engine.game.tick();
        let pending = engine.pending_intentions(actor);
        assert_eq!(pending.len(), 2);
        assert!(pending
            .iter()
            .any(|status| status.entry_id == attack.entry.id
                && status.phase == IntentionPhase::Paused));
        assert!(pending
            .iter()
            .any(|status| status.entry_id == later.entry.id
                && status.phase == IntentionPhase::Queued));
        let replay = Engine::replay(engine.archive.clone(), None, None).unwrap();
        let checkpoint = Checkpoint::capture(&engine)
            .encode("independent", 1)
            .restore(engine.archive.clone())
            .unwrap();
        for mut recovered in [engine, replay, checkpoint] {
            let before = recovered.game.clone();
            let request = Command::CancelIntention {
                step: None,
                expected_boundary: recovered.causal_boundary(actor).unwrap(),
                admission: attack.entry.id.clone(),
            };
            let cancelled = recovered
                .command(
                    "p",
                    "test",
                    actor,
                    "cancel-original",
                    &recovered.branch().clone(),
                    request.clone(),
                )
                .unwrap();
            assert_eq!(recovered.game.tick(), tick);
            assert!(before.preparation(SimActor(1)).is_some());
            assert!(recovered.game.preparation(SimActor(1)).is_none());
            assert_eq!(recovered.game.pending_intention(SimActor(1)), Some(&queued));
            assert_eq!(recovered.pending_intentions(actor).len(), 1);
            assert_eq!(
                recovered.pending_intentions(actor)[0].entry_id,
                later.entry.id
            );
            assert!(matches!(
                recovered.request_receipt(&attack),
                RequestReceipt::Admitted {
                    phase: IntentionPhase::Cancelled,
                    ..
                }
            ));
            assert!(matches!(
                recovered.request_receipt(&later),
                RequestReceipt::Admitted {
                    phase: IntentionPhase::Queued,
                    ..
                }
            ));
            let after = recovered.game.clone();
            let retry = recovered
                .command(
                    "p",
                    "test",
                    actor,
                    "cancel-original",
                    &recovered.branch().clone(),
                    request,
                )
                .unwrap();
            assert_eq!(retry.entry, cancelled.entry);
            assert_eq!(recovered.game, after);
            let replay = Engine::replay(recovered.archive.clone(), None, None).unwrap();
            let checkpoint = Checkpoint::capture(&recovered)
                .encode("independent", 2)
                .restore(recovered.archive.clone())
                .unwrap();
            assert_eq!(replay.game, recovered.game);
            assert_eq!(checkpoint.game, recovered.game);
            let executed = recovered.execute_next_intention().unwrap().unwrap();
            assert!(
                matches!(executed.entry.content, JournalContent::IntentionStarted {
                ref admission, intention, action: Action::Wait, ..
            } if admission == &later.entry.id && intention == queued.id)
            );
        }
    }

    #[test]
    fn preparation_phase_lineage_survives_rewind_and_both_recovery_paths() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&source, 42, None, false).unwrap())
                .unwrap();
        let actor = ActorId(1);
        engine.enable_wizard().unwrap();
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        let mut targets = Vec::new();
        for (index, expected) in [
            IntentionPhase::Started,
            IntentionPhase::Paused,
            IntentionPhase::Queued,
            IntentionPhase::Started,
            IntentionPhase::Cancelled,
        ]
        .into_iter()
        .enumerate()
        {
            match index {
                1 => {
                    engine.pause_preparation(actor).unwrap().unwrap();
                }
                2 => {
                    engine
                        .command(
                            "p",
                            "test",
                            actor,
                            "resume",
                            &engine.branch().clone(),
                            Command::ResumeIntention {
                                expected_boundary: engine.causal_boundary(actor).unwrap(),
                                admission: admitted.entry.id.clone(),
                            },
                        )
                        .unwrap();
                }
                3 => {
                    engine.execute_next_intention().unwrap().unwrap();
                }
                4 => {
                    engine
                        .command(
                            "p",
                            "test",
                            actor,
                            "cancel",
                            &engine.branch().clone(),
                            Command::CancelIntention {
                                step: None,
                                expected_boundary: engine.causal_boundary(actor).unwrap(),
                                admission: admitted.entry.id.clone(),
                            },
                        )
                        .unwrap();
                }
                _ => {}
            }
            let retained = engine
                .command(
                    "p",
                    "test",
                    actor,
                    &format!("phase-{index}"),
                    &engine.branch().clone(),
                    Command::Wizard {
                        display_basis: None,
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        operation: WizardOperation::SetPlaceHint {
                            position: Position {
                                region: 1,
                                x: 1,
                                y: 1,
                                z: 0,
                            },
                            present: true,
                        },
                    },
                )
                .unwrap();
            targets.push((retained.entry.id, engine.game.clone(), expected));
        }
        for (index, (target, expected_game, expected_phase)) in targets.into_iter().enumerate() {
            let mut fork = Engine::replay(engine.archive.clone(), None, None).unwrap();
            fork.enable_wizard().unwrap();
            fork.command(
                "p",
                "test",
                actor,
                &format!("rewind-{index}"),
                &fork.branch().clone(),
                Command::Wizard {
                    display_basis: None,
                    expected_boundary: fork.causal_boundary(actor).unwrap(),
                    operation: WizardOperation::Rewind {
                        target: Some(target),
                    },
                },
            )
            .unwrap();
            assert_eq!(fork.game, expected_game, "phase {expected_phase:?}");
            let replay = Engine::replay(fork.archive.clone(), None, None).unwrap();
            let checkpoint = Checkpoint::capture(&fork)
                .encode("phase-lineage", 1)
                .restore(fork.archive.clone())
                .unwrap();
            for recovered in [&fork, &replay, &checkpoint] {
                assert_eq!(recovered.game, expected_game);
                assert!(
                    matches!(recovered.request_receipt(&admitted),
                    RequestReceipt::Admitted { phase, .. } if phase == IntentionPhase::Cancelled),
                    "the original branch receipt retains its terminal phase"
                );
                if expected_phase.active() {
                    let pending = recovered.pending_intentions(actor);
                    assert_eq!(pending.len(), 1);
                    assert_eq!(pending[0].entry_id, admitted.entry.id);
                    assert_eq!(pending[0].branch, *recovered.branch());
                    assert_eq!(pending[0].phase, expected_phase);
                } else {
                    assert!(recovered.pending_intentions(actor).is_empty());
                }
            }
        }
    }

    #[test]
    fn lifecycle_requires_the_suspended_continuation_queue_present_in_saved_state() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&source, 42, None, false).unwrap())
                .unwrap();
        let actor = ActorId(1);
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        engine.pause_preparation(actor).unwrap().unwrap();
        engine
            .command(
                "p",
                "test",
                actor,
                "resume",
                &engine.branch().clone(),
                Command::ResumeIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    admission: admitted.entry.id,
                },
            )
            .unwrap();
        engine.suspend_queued_intention(actor).unwrap().unwrap();
        let boundary = Some(engine.archive.records.last().unwrap().entry.id.clone());
        let mut lifecycle =
            super::super::intention_lifecycle::JournalLifecycle::new(engine.archive.branch.clone());
        for record in &engine.archive.records {
            lifecycle.observe(record).unwrap();
        }
        assert!(lifecycle.valid_game(&engine.game, &boundary));
        let mut shared = tor_simulation::checkpoint::SharedState::default();
        let mut saved = serde_json::to_value(engine.game.checkpoint(&mut shared)).unwrap();
        saved["intentions"]["entries"]
            .as_array_mut()
            .unwrap()
            .clear();
        let missing_queue = Game::restore_checkpoint(
            serde_json::from_value(saved).unwrap(),
            &shared,
            engine.game.content().clone(),
        )
        .unwrap();
        assert!(missing_queue.pending_intention(SimActor(actor.0)).is_none());
        assert_eq!(
            missing_queue.preparation(SimActor(actor.0)),
            engine.game.preparation(SimActor(actor.0))
        );
        assert!(
            !lifecycle.valid_game(&missing_queue, &boundary),
            "paused preparation alone cannot replace a journaled suspended continuation queue"
        );
    }

    #[test]
    fn lifecycle_rejects_a_second_queued_admission_for_the_same_actor() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let actor = ActorId(1);
        let command = Command::AdmitIntention {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            action: Action::Wait,
        };
        engine
            .command(
                "p",
                "test",
                actor,
                "first",
                &engine.branch().clone(),
                command.clone(),
            )
            .unwrap();
        assert!(engine
            .command(
                "p",
                "test",
                actor,
                "second",
                &engine.branch().clone(),
                command
            )
            .is_err());
        let first = engine.archive.records.last().unwrap();
        let mut forged = first.clone();
        forged.entry.id = EntryId(Uuid::new_v4().to_string());
        let JournalContent::IntentionAdmitted { intention, .. } = &mut forged.entry.content else {
            unreachable!()
        };
        intention.0 += 1;
        forged.receipt.as_mut().unwrap().request_id = "second".into();
        let mut lifecycle =
            super::super::intention_lifecycle::JournalLifecycle::new(engine.archive.branch.clone());
        for record in &engine.archive.records {
            lifecycle.observe(record).unwrap();
        }
        assert!(
            lifecycle.observe(&forged).is_err(),
            "journal ownership must enforce the simulation's one-queue-per-actor rule"
        );
    }

    #[test]
    fn lifecycle_rejects_suspension_and_terminal_facts_for_same_work() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&source, 42, None, false).unwrap())
                .unwrap();
        let actor = ActorId(1);
        engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        let mut records = engine.archive.records.clone();
        let record = records.last_mut().unwrap();
        let JournalContent::IntentionStarted { intention, .. } = record.entry.content else {
            unreachable!()
        };
        record
            .entry
            .intention_suspensions
            .push(crate::journal::IntentionSuspension { actor, intention });
        for kind in [
            crate::journal::IntentionEndKind::Resolved,
            crate::journal::IntentionEndKind::Failed,
            crate::journal::IntentionEndKind::Cancelled,
        ] {
            let mut conflicting = record.clone();
            conflicting
                .entry
                .intention_ends
                .push(crate::journal::IntentionEnd {
                    actor,
                    intention,
                    kind,
                });
            let mut lifecycle = super::super::intention_lifecycle::JournalLifecycle::new(
                engine.archive.branch.clone(),
            );
            for previous in &engine.archive.records[..engine.archive.records.len() - 1] {
                lifecycle.observe(previous).unwrap();
            }
            assert!(
                lifecycle.observe(&conflicting).is_err(),
                "one boundary cannot suspend and terminate the same work: {kind:?}"
            );
        }
    }

    #[test]
    fn checkpoint_rejects_terminal_effects_on_expired_pause_metadata() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&source, 42, None, false).unwrap())
                .unwrap();
        let actor = ActorId(1);
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        let JournalContent::IntentionAdmitted { intention, .. } = admitted.entry.content else {
            unreachable!()
        };
        engine.execute_next_intention().unwrap().unwrap();
        let paused = engine.pause_preparation(actor).unwrap().unwrap();
        let cancelled = engine
            .command(
                "p",
                "test",
                actor,
                "cancel",
                &engine.branch().clone(),
                Command::CancelIntention {
                    step: None,
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    admission: admitted.entry.id,
                },
            )
            .unwrap();
        engine.enable_wizard().unwrap();
        for index in 0..140 {
            engine
                .command(
                    "p",
                    "test",
                    actor,
                    &format!("retain-{index}"),
                    &engine.branch().clone(),
                    Command::Wizard {
                        display_basis: None,
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        operation: WizardOperation::Teleport {
                            actor,
                            position: Position {
                                region: 1,
                                x: 1,
                                y: 1,
                                z: 0,
                            },
                        },
                    },
                )
                .unwrap();
        }
        for id in [&paused.entry.id, &cancelled.entry.id] {
            assert!(!engine
                .boundaries
                .iter()
                .any(|boundary| boundary.id.as_ref() == Some(id)));
        }
        Checkpoint::capture(&engine)
            .encode("effect-owner", 1)
            .restore(engine.archive.clone())
            .unwrap();
        let mut archive = engine.archive.clone();
        archive
            .records
            .retain(|record| record.entry.id != cancelled.entry.id);
        let pause = archive
            .records
            .iter_mut()
            .find(|record| record.entry.id == paused.entry.id)
            .unwrap();
        pause
            .entry
            .intention_ends
            .push(crate::journal::IntentionEnd {
                actor,
                intention,
                kind: crate::journal::IntentionEndKind::Cancelled,
            });
        assert!(Engine::replay(archive.clone(), None, None).is_err());
        let mut checkpoint = Checkpoint::capture(&engine).encode("effect-owner", 1);
        checkpoint.record_count = archive.records.len();
        assert!(
            checkpoint.restore(archive).is_err(),
            "pause metadata cannot replace an authoritative cancellation record"
        );
    }

    /// A validated authored fixture where the guard interrupts spent player work.
    /// Keep its directory alive while a saved scenario may refer to package inputs.
    fn interruption_scenario() -> (tempfile::TempDir, Scenario) {
        interruption_scenario_with_guard_windup(30)
    }

    fn interruption_scenario_with_guard_windup(windup: i64) -> (tempfile::TempDir, Scenario) {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let directory = tempfile::tempdir().unwrap();
        std::fs::create_dir(directory.path().join("regions")).unwrap();
        std::fs::copy(
            source.join("rules.toml"),
            directory.path().join("rules.toml"),
        )
        .unwrap();
        // The package's outcome script travels with its manifest.
        std::fs::create_dir(directory.path().join("scripts")).unwrap();
        std::fs::copy(
            source.join("scripts/outcome.luau"),
            directory.path().join("scripts/outcome.luau"),
        )
        .unwrap();
        let mut manifest: toml::Value =
            toml::from_str(&std::fs::read_to_string(source.join("scenario.toml")).unwrap())
                .unwrap();
        let hero_species = manifest["characters"][0]["creature"]["species"]
            .as_str()
            .unwrap()
            .to_owned();
        manifest["creatures"]["species"][&hero_species]["melee"]["wind_up"] = 60.into();
        let region: toml::Value =
            toml::from_str(&std::fs::read_to_string(source.join("regions/1.toml")).unwrap())
                .unwrap();
        let guard_species = region["actors"][0]["creature"]["species"]
            .as_str()
            .unwrap()
            .to_owned();
        let guard = &mut manifest["creatures"]["species"][&guard_species];
        guard["melee"]["wind_up"] = windup.into();
        guard
            .as_table_mut()
            .unwrap()
            .entry("modifiers")
            .or_insert_with(|| toml::Value::Array(vec![]))
            .as_array_mut()
            .unwrap()
            .push(
                toml::from_str::<toml::Value>(
                    "scope = 'always'\nop = {kind = 'add', stat = {kind = 'health'}, value = 92}",
                )
                .unwrap(),
            );
        std::fs::write(
            directory.path().join("scenario.toml"),
            toml::to_string(&manifest).unwrap(),
        )
        .unwrap();
        std::fs::write(
            directory.path().join("regions/1.toml"),
            toml::to_string(&region).unwrap(),
        )
        .unwrap();
        let scenario = crate::scenario_package::load(directory.path(), 42, None, true).unwrap();
        (directory, scenario)
    }

    #[test]
    fn combat_interruption_rejected_by_storage_preserves_authoritative_state() {
        let (directory, scenario) = interruption_scenario();
        let path = directory.path().join("interruption.db");
        let actor = ActorId(1);
        let mut engine = Engine::open(&path, scenario.clone()).unwrap();
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        engine.flush().unwrap();
        drop(engine);
        let mut engine = Engine::open_with_policy(
            &path,
            scenario.clone(),
            crate::SavePolicy {
                max_pending_bytes: 1,
                ..Default::default()
            },
        )
        .unwrap();
        // Establish that the rejected operation would actually interrupt this work.
        let mut healthy = Engine::replay(engine.archive.clone(), None, None).unwrap();
        healthy.advance_ai(ActorId(2)).unwrap();
        assert!(!healthy.game.preparation(SimActor(actor.0)).unwrap().active);
        assert_eq!(
            healthy
                .archive
                .records
                .last()
                .unwrap()
                .entry
                .intention_suspensions
                .len(),
            1
        );
        assert!(engine.game.preparation(SimActor(actor.0)).unwrap().active);

        let before = engine.game.clone();
        let causal_position = engine.archive.records.len();
        let boundaries = engine.boundaries.clone();
        let records = engine.archive.records.len();
        let receipts = engine.receipts.clone();
        let receipt = engine.request_receipt(&admitted);
        let views = [actor, ActorId(2)].map(|observer| engine.revision_view(observer).unwrap());
        assert_eq!(
            engine.advance_ai(ActorId(2)).unwrap_err().code,
            ErrorCode::StorageFailure
        );
        assert_eq!(engine.game, before);
        assert_eq!(engine.archive.records.len(), causal_position);
        assert_eq!(engine.archive.records.len(), records);
        assert_eq!(engine.receipts, receipts);
        assert_eq!(engine.request_receipt(&admitted), receipt);
        assert_eq!(engine.boundaries.len(), boundaries.len());
        assert!(engine
            .boundaries
            .iter()
            .zip(&boundaries)
            .all(|(after, before)| Arc::ptr_eq(after, before)));
        for (observer, view) in [actor, ActorId(2)].into_iter().zip(views) {
            assert!(Arc::ptr_eq(&engine.revision_view(observer).unwrap(), &view));
        }
        engine.flush().unwrap();
        drop(engine);
        let restored = Engine::open(&path, scenario).unwrap();
        assert_eq!(restored.game, before);
        assert_eq!(restored.request_receipt(&admitted), receipt);
        assert_eq!(restored.archive.records.len(), records);
    }

    #[test]
    fn combat_interruption_publishes_original_progress_suspension_and_can_resume() {
        let (_package, scenario) = interruption_scenario();
        let mut engine = Engine::memory(scenario).unwrap();
        let actor = ActorId(1);
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        let interrupted = engine.advance_ai(ActorId(2)).unwrap();
        let preparation = engine.game.preparation(SimActor(1)).unwrap();
        assert!(!preparation.active);
        assert!(preparation.remaining < 60 && preparation.remaining > 0);
        assert_eq!(
            engine.pending_intentions(actor)[0].phase,
            IntentionPhase::Paused
        );
        let facts = &engine
            .archive
            .records
            .last()
            .unwrap()
            .entry
            .intention_suspensions;
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].actor, actor);
        for corruption in ["missing", "actor", "identity", "duplicate"] {
            let mut archive = engine.archive.clone();
            let facts = &mut archive
                .records
                .last_mut()
                .unwrap()
                .entry
                .intention_suspensions;
            match corruption {
                "missing" => facts.clear(),
                "actor" => facts[0].actor = ActorId(2),
                "identity" => facts[0].intention = tor_simulation::IntentionId(99),
                "duplicate" => facts.push(facts[0].clone()),
                _ => unreachable!(),
            }
            assert!(
                Engine::replay(archive.clone(), None, None).is_err(),
                "{corruption}"
            );
            assert!(
                Checkpoint::capture(&engine)
                    .encode("interrupted", 1)
                    .restore(archive)
                    .is_err(),
                "checkpoint accepted {corruption}"
            );
        }
        assert!(
            engine
                .intention_updates(&interrupted)
                .iter()
                .any(|status| status.entry_id == admitted.entry.id
                    && status.phase == IntentionPhase::Paused),
            "the action causing interruption must publish its derived suspension"
        );
        engine
            .command(
                "p",
                "test",
                actor,
                "resume",
                &engine.branch().clone(),
                Command::ResumeIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    admission: admitted.entry.id,
                },
            )
            .unwrap();
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        let restored = Checkpoint::capture(&engine)
            .encode("interrupted", 1)
            .restore(engine.archive.clone())
            .unwrap();
        assert_eq!(replayed.game, engine.game);
        assert_eq!(restored.game, engine.game);
    }

    #[test]
    fn checkpoint_rejects_missing_suspension_after_original_boundaries_expire() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&root, 42, None, false).unwrap()).unwrap();
        let actor = ActorId(1);
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        let started = engine.execute_next_intention().unwrap().unwrap();
        let suspended = engine.pause_preparation(actor).unwrap().unwrap();
        engine
            .command(
                "p",
                "test",
                actor,
                "resume",
                &engine.branch().clone(),
                Command::ResumeIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    admission: admitted.entry.id.clone(),
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        engine
            .command(
                "p",
                "test",
                actor,
                "cancel",
                &engine.branch().clone(),
                Command::CancelIntention {
                    step: None,
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    admission: admitted.entry.id,
                },
            )
            .unwrap();
        engine.enable_wizard().unwrap();
        for index in 0..140 {
            engine
                .command(
                    "p",
                    "test",
                    actor,
                    &format!("retain-{index}"),
                    &engine.branch().clone(),
                    Command::Wizard {
                        display_basis: None,
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        operation: WizardOperation::Teleport {
                            actor,
                            position: Position {
                                region: 1,
                                x: 1,
                                y: 1,
                                z: 0,
                            },
                        },
                    },
                )
                .unwrap();
        }
        for expired in [&started.entry.id, &suspended.entry.id] {
            assert!(
                !engine
                    .boundaries
                    .iter()
                    .any(|boundary| boundary.id.as_ref() == Some(expired)),
                "the corruption must precede both retained windows"
            );
        }
        let healthy = Checkpoint::capture(&engine)
            .encode("expired-progress", 1)
            .restore(engine.archive.clone())
            .unwrap();
        assert_eq!(healthy.game, engine.game);
        let mut archive = engine.archive.clone();
        archive
            .records
            .retain(|record| record.entry.id != suspended.entry.id);
        assert_eq!(archive.records.len() + 1, engine.archive.records.len());
        assert!(Engine::replay(archive.clone(), None, None).is_err());
        let mut checkpoint = Checkpoint::capture(&engine).encode("expired-progress", 1);
        // Match the altered count so rejection proves lifecycle validation,
        // rather than merely detecting a stale checkpoint envelope.
        checkpoint.record_count = archive.records.len();
        assert!(
            checkpoint.restore(archive).is_err(),
            "checkpoint must reject resume without suspension in expired history"
        );
    }

    #[test]
    fn attack_progress_snapshot_and_receipt_resolve_with_another_actors_effects() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/dungeon-loop");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&root, 42, None, false).unwrap()).unwrap();
        let actor = ActorId(1);
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "attack",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: 0,
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        assert!(matches!(
            engine.request_receipt(&admitted),
            RequestReceipt::Admitted {
                phase: IntentionPhase::Started,
                ..
            }
        ));
        let progress = engine.pending_intentions(actor);
        assert_eq!(
            progress.len(),
            1,
            "snapshots must retain running attack identity"
        );
        assert_eq!(progress[0].phase, IntentionPhase::Started);
        assert_eq!(progress[0].entry_id, admitted.entry.id);
        let mut restored = Checkpoint::capture(&engine)
            .encode("attack", 1)
            .restore(engine.archive.clone())
            .unwrap();
        assert_eq!(restored.pending_intentions(actor), progress);
        let result = restored.advance_ai(ActorId(2)).unwrap();
        assert!(restored.game.preparation(SimActor(1)).is_none());
        assert!(
            matches!(
                restored.request_receipt(&admitted),
                RequestReceipt::Admitted {
                    phase: IntentionPhase::Resolved,
                    ..
                }
            ),
            "another actor's action must commit the original attack conclusion"
        );
        assert!(restored.pending_intentions(actor).is_empty());
        assert_eq!(
            Engine::replay(restored.archive.clone(), None, None)
                .unwrap()
                .game,
            restored.game
        );
        assert_eq!(
            Checkpoint::capture(&restored)
                .encode("attack", 2)
                .restore(restored.archive.clone())
                .unwrap()
                .request_receipt(&admitted),
            restored.request_receipt(&admitted)
        );
        assert_ne!(result.entry.id, admitted.entry.id);
        for corruption in ["identity", "actor", "duplicate", "kind", "missing"] {
            let mut archive = restored.archive.clone();
            let ends = &mut archive.records.last_mut().unwrap().entry.intention_ends;
            match corruption {
                "identity" => ends[0].intention = tor_simulation::IntentionId(99),
                "actor" => ends[0].actor = ActorId(2),
                "duplicate" => ends.push(ends[0].clone()),
                "kind" => ends[0].kind = crate::journal::IntentionEndKind::Failed,
                "missing" => ends.clear(),
                _ => unreachable!(),
            }
            assert!(
                Engine::replay(archive.clone(), None, None).is_err(),
                "{corruption}"
            );
            assert!(
                Checkpoint::capture(&restored)
                    .encode("attack", 2)
                    .restore(archive)
                    .is_err(),
                "checkpoint accepted {corruption}"
            );
        }
    }

    #[test]
    fn session_resolves_dead_queued_actor_without_control_or_a_due_turn() {
        let actor = ActorId(1);
        let definitions: crate::scenario_package::Manifest = toml::from_str(include_str!(
            "../../../scenarios/tests/interactions/scenario.toml"
        ))
        .unwrap();
        let mut scenario = crate::scenario_package::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/two-room"),
            42,
            None,
            false,
        )
        .unwrap();
        let source = scenario.package.as_ref().unwrap();
        let mut manifest = source.manifest.clone();
        manifest.creatures = definitions.creatures.clone();
        scenario.package = Some(std::sync::Arc::new(
            crate::scenario_package::Package::from_parts_scripted(
                manifest,
                source.region_defs().unwrap(),
                &source.rules_source,
                source.scripts.clone(),
            )
            .unwrap(),
        ));
        let mut engine = Engine::memory(scenario).unwrap();
        let recipe = definitions
            .creatures
            .compile(engine.game.content().rules().clone())
            .unwrap()
            .with_presentation_catalog(engine.game.content().presentation_catalog().clone())
            .prepare(definitions.characters[0].creature.as_ref().unwrap())
            .unwrap();
        engine
            .game
            .configure_creature(
                SimActor(1),
                recipe.identity().clone(),
                recipe.instantiate(42).unwrap(),
            )
            .unwrap();
        engine
            .command(
                "p",
                "test",
                actor,
                "queued",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: 0,
                    action: Action::Wait,
                },
            )
            .unwrap();
        // A valid checkpoint fixture with death between admission and selection.
        // Keep damage-rule coverage in simulation; this tests Session driving.
        let mut shared = tor_simulation::checkpoint::SharedState::default();
        let snapshot = serde_json::to_value(engine.game.checkpoint(&mut shared)).unwrap();
        let mut encoded_shared = serde_json::to_value(shared).unwrap();
        let actors = snapshot["actors"].as_u64().unwrap() as usize;
        let creature = &mut crate::checkpoint_fixture::actor_mut(&mut encoded_shared, actors, "1")
            ["combat"]["creature"];
        creature["injury"] = serde_json::json!(engine.game.health(SimActor(1)).unwrap().1);
        creature["dead"] = serde_json::json!(true);
        let shared = serde_json::from_value(encoded_shared).unwrap();
        engine.game = Game::restore_checkpoint(
            serde_json::from_value(snapshot).unwrap(),
            &shared,
            engine.game.content().clone(),
        )
        .unwrap();
        assert!(!engine.alive(actor));
        assert_ne!(engine.next_actor(), Some(actor));
        let mut service = crate::Service::new(engine);
        assert!(
            matches!(service.step(), crate::session::Step::Progress),
            "dead queued work must resolve without a controller"
        );
        assert!(
            matches!(service.step(), crate::session::Step::Blocked),
            "terminal work must be consumed exactly once"
        );
    }

    #[test]
    fn admission_is_durable_and_retryable_without_simulation_effects_or_history() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let actor = ActorId(1);
        let branch = engine.branch().clone();
        let before = engine.state(actor).unwrap();
        let command = Command::AdmitIntention {
            expected_boundary: 0,
            action: Action::Move {
                direction: Direction::East,
            },
        };
        let result = engine
            .command("p", "test", actor, "queued", &branch, command.clone())
            .unwrap();
        let JournalContent::IntentionAdmitted {
            intention, action, ..
        } = &result.entry.content
        else {
            panic!("admission must have its own journal content");
        };
        assert_eq!(
            *action,
            Action::Move {
                direction: Direction::East
            }
        );
        assert_eq!(
            engine.game.pending_intention(SimActor(1)).unwrap().id,
            *intention
        );
        assert_eq!(engine.state(actor).unwrap(), before);
        assert!(engine.disclose_entry(&result.entry).is_none());
        assert!(engine
            .history_branch(actor, "p", &branch, None, 10)
            .unwrap()
            .entries
            .is_empty());
        let retry = engine
            .command("p", "other-client", actor, "queued", &branch, command)
            .unwrap();
        assert!(retry.duplicate);
        assert_eq!(retry.entry, result.entry);
        assert_eq!(engine.archive.records.len(), 1);
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(replayed.game, engine.game);
        let checkpoint = Checkpoint::capture(&engine).encode("test-save", 1);
        let restored = checkpoint.restore(engine.archive.clone()).unwrap();
        assert_eq!(restored.game, engine.game);
        assert_eq!(
            restored
                .retry(
                    "p",
                    actor,
                    "queued",
                    &branch,
                    &Command::AdmitIntention {
                        expected_boundary: 0,
                        action: Action::Move {
                            direction: Direction::East
                        },
                    }
                )
                .unwrap()
                .unwrap()
                .entry,
            result.entry
        );
    }

    #[test]
    fn rejected_persistence_does_not_publish_an_admission_or_consume_its_identity() {
        let directory = tempfile::tempdir().unwrap();
        let mut engine = Engine::open_with_policy(
            directory.path().join("queued.db"),
            Scenario::two_room(42),
            crate::SavePolicy {
                max_pending_bytes: 1,
                ..Default::default()
            },
        )
        .unwrap();
        let before = engine.game.clone();
        let branch = engine.branch().clone();
        for _ in 0..2 {
            let error = engine
                .command(
                    "p",
                    "test",
                    ActorId(1),
                    "queued",
                    &branch,
                    Command::AdmitIntention {
                        expected_boundary: 0,
                        action: Action::Wait,
                    },
                )
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::StorageFailure);
            assert_eq!(engine.game, before);
            assert!(engine.archive.records.is_empty());
            assert!(engine.receipts.is_empty());
            assert_eq!(engine.boundaries.len(), 1);
        }
    }

    #[test]
    fn checkpoint_rejects_admission_records_that_disagree_with_receipts() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        engine
            .command(
                "p",
                "test",
                ActorId(1),
                "queued",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: 0,
                    action: Action::Wait,
                },
            )
            .unwrap();
        let JournalContent::IntentionAdmitted { human_operands, .. } =
            &engine.archive.records[0].entry.content
        else {
            panic!("human admission")
        };
        let human_operands = human_operands.clone();
        for case in 0..6 {
            let mut archive = engine.archive.clone();
            let record = &mut archive.records[0];
            match case {
                0 => {
                    record.receipt.as_mut().unwrap().command = Command::Act {
                        expected_boundary: 0,
                        action: Action::Wait,
                    }
                }
                1 => {
                    record.entry.content = JournalContent::IntentionAdmitted {
                        human_operands: human_operands.clone(),
                        intention: tor_simulation::IntentionId(1),
                        action: Action::Move {
                            direction: Direction::East,
                        },
                    }
                }
                2 => {
                    record.entry.content = JournalContent::IntentionAdmitted {
                        human_operands: human_operands.clone(),
                        intention: tor_simulation::IntentionId(0),
                        action: Action::Wait,
                    }
                }
                3 => {
                    record.entry.author = Author::User {
                        user: "other".into(),
                    }
                }
                4 => {
                    record.entry.content = JournalContent::IntentionAdmitted {
                        human_operands: human_operands.clone(),
                        intention: tor_simulation::IntentionId(99),
                        action: Action::Wait,
                    }
                }
                5 => {
                    let JournalContent::IntentionAdmitted { human_operands, .. } =
                        &mut record.entry.content
                    else {
                        unreachable!()
                    };
                    *human_operands = serde_json::from_value(serde_json::json!({
                        "weapon": {"kind":"natural"}, "items":[], "preparation":null
                    }))
                    .unwrap();
                }
                _ => unreachable!(),
            }
            assert!(
                Engine::replay(archive.clone(), None, None).is_err(),
                "replay case {case}"
            );
            assert!(
                Checkpoint::capture(&engine)
                    .encode("test-save", 1)
                    .restore(archive)
                    .is_err(),
                "checkpoint case {case}"
            );
        }
    }
}

#[cfg(test)]
mod intention_execution_tests {
    use super::*;

    #[test]
    fn wait_updates_readiness_revisions_for_both_the_acting_and_next_actor() {
        let mut engine = Engine::memory(Scenario::performance(42, 16, 2).unwrap()).unwrap();
        assert_eq!(engine.game.next_actor(), Some(SimActor(1)));
        let before = [
            engine.causal_boundary(ActorId(1)).unwrap(),
            engine.causal_boundary(ActorId(2)).unwrap(),
        ];
        admit(&mut engine, Action::Wait);
        engine.execute_next_intention().unwrap().unwrap();
        assert_eq!(engine.game.next_actor(), Some(SimActor(2)));
        assert!(engine.causal_boundary(ActorId(1)).unwrap() > before[0]);
        assert!(engine.causal_boundary(ActorId(2)).unwrap() > before[1]);
        assert_eq!(
            Engine::replay(engine.archive.clone(), None, None)
                .unwrap()
                .game,
            engine.game
        );
    }

    #[test]
    fn checkpoint_proves_expired_terminal_effects_and_branch_lineage() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        engine.enable_wizard().unwrap();
        admit(&mut engine, Action::Wait);
        let started = engine.execute_next_intention().unwrap().unwrap();
        for index in 0..140 {
            engine
                .command(
                    "p",
                    "test",
                    ActorId(1),
                    &format!("retain-{index}"),
                    &engine.branch().clone(),
                    Command::Wizard {
                        display_basis: None,
                        expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                        operation: WizardOperation::Teleport {
                            actor: ActorId(1),
                            position: Position {
                                region: 1,
                                x: 1,
                                y: 1,
                                z: 0,
                            },
                        },
                    },
                )
                .unwrap();
        }
        assert!(!engine
            .boundaries
            .iter()
            .any(|boundary| boundary.id.as_ref() == Some(&started.entry.id)));
        Checkpoint::capture(&engine)
            .encode("expired-phases", 1)
            .restore(engine.archive.clone())
            .unwrap();
        for corruption in ["missing_terminal", "fabricated_branch"] {
            let mut archive = engine.archive.clone();
            match corruption {
                "missing_terminal" => archive.records[1].entry.intention_ends.clear(),
                "fabricated_branch" => {
                    archive.records[2].entry.branch = BranchId(uuid::Uuid::new_v4().to_string())
                }
                _ => unreachable!(),
            }
            assert!(
                Engine::replay(archive.clone(), None, None).is_err(),
                "{corruption}"
            );
            assert!(
                Checkpoint::capture(&engine)
                    .encode("expired-phases", 1)
                    .restore(archive)
                    .is_err(),
                "checkpoint accepted {corruption}"
            );
        }
    }

    #[test]
    fn checkpoint_rejects_duplicate_execution_linkage_with_an_unchanged_record_count() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let first = admit(&mut engine, Action::Wait);
        engine.execute_next_intention().unwrap().unwrap();
        engine
            .command(
                "p",
                "test",
                ActorId(1),
                "queued-again",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                    action: Action::Wait,
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        let mut archive = engine.archive.clone();
        let JournalContent::IntentionAdmitted { intention, .. } = first.entry.content else {
            unreachable!()
        };
        let JournalContent::IntentionStarted {
            admission,
            intention: duplicate,
            ..
        } = &mut archive.records[3].entry.content
        else {
            unreachable!()
        };
        *admission = first.entry.id;
        *duplicate = intention;
        assert!(Engine::replay(archive.clone(), None, None).is_err());
        assert!(Checkpoint::capture(&engine)
            .encode("test-save", 1)
            .restore(archive)
            .is_err());
    }

    #[test]
    fn rewind_restores_pending_work_on_a_new_branch_without_reusing_future_ids() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        engine.enable_wizard().unwrap();
        let first = admit(&mut engine, Action::Wait);
        let retained = engine
            .command(
                "p",
                "test",
                ActorId(1),
                "retained",
                &engine.branch().clone(),
                Command::Wizard {
                    display_basis: None,
                    expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                    operation: WizardOperation::SetPlaceHint {
                        position: Position {
                            region: 1,
                            x: 3,
                            y: 1,
                            z: 0,
                        },
                        present: true,
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        let abandoned = engine
            .command(
                "p",
                "test",
                ActorId(1),
                "abandoned",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                    action: Action::Wait,
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        engine
            .command(
                "p",
                "test",
                ActorId(1),
                "rewind",
                &engine.branch().clone(),
                Command::Wizard {
                    display_basis: None,
                    expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                    operation: WizardOperation::Rewind {
                        target: Some(retained.entry.id),
                    },
                },
            )
            .unwrap();
        let JournalContent::IntentionAdmitted {
            intention: first_id,
            ..
        } = first.entry.content
        else {
            unreachable!()
        };
        let JournalContent::IntentionAdmitted {
            intention: abandoned_id,
            ..
        } = abandoned.entry.content
        else {
            unreachable!()
        };
        assert_eq!(
            engine.game.pending_intention(SimActor(1)).unwrap().id,
            first_id
        );
        let repeated = engine.execute_next_intention().unwrap().unwrap();
        assert!(
            matches!(repeated.entry.content, JournalContent::IntentionStarted { intention, .. } if intention == first_id)
        );
        let latest = engine
            .command(
                "p",
                "test",
                ActorId(1),
                "new-future",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                    action: Action::Wait,
                },
            )
            .unwrap();
        assert!(
            matches!(latest.entry.content, JournalContent::IntentionAdmitted { intention, .. } if intention > abandoned_id)
        );
        assert_eq!(
            Engine::replay(engine.archive.clone(), None, None)
                .unwrap()
                .game,
            engine.game
        );
        assert_eq!(
            Checkpoint::capture(&engine)
                .encode("test-save", 1)
                .restore(engine.archive.clone())
                .unwrap()
                .game,
            engine.game
        );
    }

    #[test]
    fn item_start_follows_the_restored_execution_not_a_reused_intention_id() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/magic-items");
        let mut engine =
            Engine::memory(crate::scenario_package::load(&source, 42, None, true).unwrap())
                .unwrap();
        engine.enable_wizard().unwrap();
        let actor = ActorId(1);
        let admit = |engine: &mut Engine, request, action| {
            engine
                .command(
                    "p",
                    "test",
                    actor,
                    request,
                    &engine.branch().clone(),
                    Command::AdmitIntention {
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        action,
                    },
                )
                .unwrap()
        };
        let wizard = |engine: &mut Engine, request, operation| {
            engine
                .command(
                    "p",
                    "test",
                    actor,
                    request,
                    &engine.branch().clone(),
                    Command::Wizard {
                        display_basis: None,
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        operation,
                    },
                )
                .unwrap()
        };
        admit(
            &mut engine,
            "take",
            Action::Take {
                item: 20,
                quantity: None,
            },
        );
        engine.execute_next_intention().unwrap().unwrap();
        let admitted = admit(&mut engine, "read", Action::Read { item: 20 });
        let JournalContent::IntentionAdmitted { intention, .. } = admitted.entry.content else {
            panic!("read was not admitted");
        };
        let before = wizard(
            &mut engine,
            "before-start",
            WizardOperation::SetPlaceHint {
                position: Position {
                    region: 1,
                    x: 1,
                    y: 2,
                    z: 0,
                },
                present: true,
            },
        );
        let original = engine.execute_next_intention().unwrap().unwrap();
        let old_branch = engine.branch().clone();
        assert!(
            matches!(original.entry.content, JournalContent::IntentionStarted {
            intention: current, event: crate::journal::Event::ItemStarted { .. }, ..
        } if current == intention)
        );
        let receipt = tor_simulation::ItemCompletionView {
            work: tor_simulation::Work::Read {
                item: tor_simulation::ItemId(20),
            },
            intention: Some(intention),
        };
        let source_id = |engine: &Engine, branch: &BranchId| {
            engine
                .history_index
                .item_start(branch, intention)
                .map(|position| engine.archive.records[position].entry.id.clone())
        };
        assert_eq!(
            source_id(&engine, &old_branch),
            Some(original.entry.id.clone())
        );

        wizard(
            &mut engine,
            "rewind-before-payment",
            WizardOperation::Rewind {
                target: Some(before.entry.id),
            },
        );
        let repeated_branch = engine.branch().clone();
        assert_eq!(source_id(&engine, &repeated_branch), None);
        assert_eq!(
            engine.completed_item_label(actor, &receipt),
            None,
            "an abandoned future cannot name a completion on the restored branch"
        );
        let repeated = engine.execute_next_intention().unwrap().unwrap();
        assert_ne!(repeated.entry.id, original.entry.id);
        assert!(
            matches!(repeated.entry.content, JournalContent::IntentionStarted {
            intention: current, event: crate::journal::Event::ItemStarted { .. }, ..
        } if current == intention)
        );
        assert_eq!(
            source_id(&engine, &repeated_branch),
            Some(repeated.entry.id.clone())
        );

        assert_eq!(
            engine
                .completed_item_label(actor, &receipt)
                .map(|label| label.item_label())
                .as_deref(),
            Some("rune scroll")
        );

        wizard(
            &mut engine,
            "rewind-after-original-payment",
            WizardOperation::Rewind {
                target: Some(original.entry.id.clone()),
            },
        );
        let inherited_branch = engine.branch().clone();
        assert_ne!(inherited_branch, repeated_branch);
        let replay = Engine::replay(engine.archive.clone(), None, None).unwrap();
        let checkpoint = Checkpoint::capture(&engine)
            .encode("item-start-lineage", 1)
            .restore(engine.archive.clone())
            .unwrap();
        for restored in [&engine, &replay, &checkpoint] {
            assert_eq!(
                restored
                    .completed_item_label(actor, &receipt)
                    .map(|label| label.item_label())
                    .as_deref(),
                Some("rune scroll")
            );
            assert_eq!(restored.completed_item_label(ActorId(2), &receipt), None);
            let other_item = tor_simulation::ItemCompletionView {
                work: tor_simulation::Work::Read {
                    item: tor_simulation::ItemId(21),
                },
                ..receipt
            };
            assert_eq!(restored.completed_item_label(actor, &other_item), None);

            assert_eq!(
                source_id(restored, &inherited_branch),
                Some(original.entry.id.clone())
            );
            assert_eq!(
                source_id(restored, &repeated_branch),
                Some(repeated.entry.id.clone())
            );
        }
    }

    fn admit(engine: &mut Engine, action: Action) -> CommandResult {
        engine
            .command(
                "p",
                "test",
                ActorId(1),
                "queued",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                    action,
                },
            )
            .unwrap()
    }

    #[test]
    fn scheduled_execution_has_linked_history_and_preserves_the_original_receipt() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let accepted = admit(
            &mut engine,
            Action::Move {
                direction: Direction::East,
            },
        );
        let branch = engine.branch().clone();
        let before = engine.state(ActorId(1)).unwrap();
        let intention = engine.game.pending_intention(SimActor(1)).unwrap().id;
        let result = engine.execute_next_intention().unwrap().unwrap();
        assert!(
            matches!(&result.entry.content, JournalContent::IntentionStarted {
            admission, intention: actual, action: Action::Move { direction: Direction::East }, ..
        } if admission == &accepted.entry.id && actual == &intention)
        );
        assert!(engine.game.pending_intention(SimActor(1)).is_none());
        assert_ne!(engine.state(ActorId(1)).unwrap(), before);
        assert!(engine.archive.records.last().unwrap().receipt.is_none());
        assert!(engine.execute_next_intention().unwrap().is_none());
        let retry = engine
            .command(
                "p",
                "test",
                ActorId(1),
                "queued",
                &branch,
                Command::AdmitIntention {
                    expected_boundary: 0,
                    action: Action::Move {
                        direction: Direction::East,
                    },
                },
            )
            .unwrap();
        assert!(retry.duplicate);
        assert_eq!(retry.entry, accepted.entry);
        let history = engine.history(ActorId(1), "p", None, 10).unwrap();
        assert_eq!(
            history.entries,
            vec![engine.disclose_entry(&result.entry).unwrap()]
        );
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(replayed.game, engine.game);
        let restored = Checkpoint::capture(&engine)
            .encode("test-save", 1)
            .restore(engine.archive.clone())
            .unwrap();
        assert_eq!(restored.game, engine.game);
        assert_eq!(
            restored.history(ActorId(1), "p", None, 10).unwrap(),
            history
        );
        for case in 0..2 {
            let mut archive = engine.archive.clone();
            if case == 0 {
                let JournalContent::IntentionStarted { admission, .. } =
                    &mut archive.records[1].entry.content
                else {
                    unreachable!()
                };
                *admission = EntryId(Uuid::new_v4().to_string());
            } else {
                let mut duplicate = archive.records[1].clone();
                duplicate.entry.id = new_id();
                archive.records.push(duplicate);
            }
            assert!(Engine::replay(archive.clone(), None, None).is_err());
            assert!(Checkpoint::capture(&engine)
                .encode("test-save", 1)
                .restore(archive)
                .is_err());
        }
    }

    #[test]
    fn stale_target_failure_is_journaled_without_effects_and_replays_exactly() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        engine.enable_wizard().unwrap();
        let accepted = admit(
            &mut engine,
            Action::Move {
                direction: Direction::East,
            },
        );
        engine
            .command(
                "p",
                "test",
                ActorId(1),
                "block",
                &engine.branch().clone(),
                Command::Wizard {
                    display_basis: None,
                    expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                    operation: WizardOperation::SetWall {
                        position: Position {
                            region: 1,
                            x: 2,
                            y: 1,
                            z: 0,
                        },
                        wall: true,
                    },
                },
            )
            .unwrap();
        let before = engine.state(ActorId(1)).unwrap();
        let failed = engine.execute_next_intention().unwrap().unwrap();
        assert!(
            matches!(&failed.entry.content, JournalContent::IntentionFailed { admission, .. }
            if admission == &accepted.entry.id)
        );
        assert_eq!(engine.state(ActorId(1)).unwrap(), before);
        assert!(engine.game.pending_intention(SimActor(1)).is_none());
        assert!(engine.disclose_entry(&failed.entry).is_none());
        assert!(engine.execute_next_intention().unwrap().is_none());
        assert_eq!(
            Engine::replay(engine.archive.clone(), None, None)
                .unwrap()
                .game,
            engine.game
        );
        assert_eq!(
            Checkpoint::capture(&engine)
                .encode("test-save", 1)
                .restore(engine.archive.clone())
                .unwrap()
                .game,
            engine.game
        );
    }
}

#[cfg(test)]
mod ordered_strikes_cancel_tests {
    use super::*;

    #[test]
    fn ordered_strikes_rejected_escape_preserves_queue_archive_receipts_and_rng() {
        let actor = ActorId(1);
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let branch = engine.branch().clone();
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "admit",
                &branch,
                Command::AdmitIntention {
                    expected_boundary: 0,
                    action: Action::Wait,
                },
            )
            .unwrap();
        let before = engine.game.clone();
        let records = serde_json::to_value(&engine.archive.records).unwrap();
        let state = engine.state(actor).unwrap();
        let invalid: Command = serde_json::from_value(serde_json::json!({
            "type":"cancel_intention", "expected_boundary":engine.causal_boundary(actor).unwrap(),
            "admission":admitted.entry.id.0, "step":"north"
        }))
        .unwrap();
        assert!(engine
            .command("p", "test", actor, "escape", &branch, invalid.clone())
            .is_err());
        assert_eq!(engine.game, before);
        assert_eq!(
            serde_json::to_value(&engine.archive.records).unwrap(),
            records
        );
        assert_eq!(engine.state(actor).unwrap(), state);
        assert!(engine
            .retry("p", actor, "escape", &branch, &invalid)
            .unwrap()
            .is_none());
        let ordinary: Command = serde_json::from_value(serde_json::json!({
            "type":"cancel_intention", "expected_boundary":engine.causal_boundary(actor).unwrap(),
            "admission":admitted.entry.id.0, "step":null
        }))
        .unwrap();
        let cancelled = engine
            .command("p", "test", actor, "cancel", &branch, ordinary.clone())
            .unwrap();
        assert!(engine.pending_intentions(actor).is_empty());
        assert_eq!(
            cancelled.entry.intention_ends[0].kind,
            crate::journal::IntentionEndKind::Cancelled
        );
        let retry = engine
            .retry("p", actor, "cancel", &branch, &ordinary)
            .unwrap()
            .unwrap();
        assert!(retry.duplicate);
        assert!(engine
            .retry("p", actor, "cancel", &branch, &invalid)
            .is_err());
        assert_eq!(
            Engine::replay(engine.archive.clone(), None, None)
                .unwrap()
                .game,
            engine.game
        );
    }
}

#[cfg(test)]
mod ordered_strikes_terminal_tests {
    use super::*;

    fn with_events(before: &Game, events: serde_json::Value) -> Game {
        let mut shared = tor_simulation::checkpoint::SharedState::default();
        let mut snapshot = serde_json::to_value(before.checkpoint(&mut shared)).unwrap();
        assert!(snapshot["events"].as_array().unwrap().is_empty());
        assert_eq!(snapshot["event_receipts"]["bindings"], 0);
        assert!(snapshot["event_receipts"]["observers"]
            .as_object()
            .unwrap()
            .is_empty());
        // These classifier tests inspect raw terminal events only. Seal their
        // synthetic batch without inventing any historical observer authority.
        snapshot["event_receipts"] = serde_json::json!({
            "generation": 1,
            "sealed": events.as_array().unwrap().len(),
            "bindings": 0,
            "observers": {}
        });
        snapshot["events"] = events;
        Game::restore_checkpoint(
            serde_json::from_value(snapshot).unwrap(),
            &shared,
            before.content().clone(),
        )
        .unwrap()
    }

    fn prefix_event(intention: tor_simulation::IntentionId) -> serde_json::Value {
        serde_json::json!({"Resolved":{"strike":0,"source_disclosure":"public","outcome":{
            "actor":1,"target":2,"ability":"basic_melee","intention":intention,
            "result":"miss","effects":[],"check":null,"resistance":null,"target_rider_participated":false,
            "participation":{"check":"none","payload":{"kind":"unselected","reason":"unavailable_target"}}
        }}})
    }

    fn entry(intention: tor_simulation::IntentionId, cancelled: bool) -> JournalEntry {
        JournalEntry {
            intention_suspensions: vec![],
            intention_ends: vec![],
            id: new_id(),
            branch: BranchId("sequence-branch".into()),
            actor: ActorId(1),
            tick: 0,
            author: Author::User {
                user: "player".into(),
            },
            audience: Audience::Private,
            content: if cancelled {
                JournalContent::IntentionChanged {
                    admission: new_id(),
                    intention,
                    change: crate::journal::IntentionChange::Cancelled,
                }
            } else {
                JournalContent::IntentionStarted {
                    admission: new_id(),
                    intention,
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(2),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: Default::default(),
                    },
                    event: crate::journal::Event::AbilityStarted {
                        reference: tor_simulation::perception::ActorReferenceKind::Creature,
                        id: tor_simulation::content_ids::AbilityId::new("basic_melee").unwrap(),
                        name: "Attack".into(),
                        target: ActorId(2),
                    },
                }
            },
        }
    }

    #[test]
    fn ordered_strikes_prefix_event_is_not_terminal_completion_evidence() {
        let before = Engine::memory(Scenario::two_room(42)).unwrap().game;
        let intention = tor_simulation::IntentionId(1);
        for cancelled in [false, true] {
            let after = with_events(&before, serde_json::json!([prefix_event(intention)]));
            let ends = super::super::intention::derive_intention_changes(
                &before,
                &after,
                &entry(intention, cancelled),
                true,
            )
            .ends;
            assert_eq!(ends.len(), 1);
            assert_eq!(
                ends[0].kind,
                if cancelled {
                    crate::journal::IntentionEndKind::Cancelled
                } else {
                    crate::journal::IntentionEndKind::Failed
                }
            );
        }
    }

    #[test]
    fn ordered_strikes_only_matching_explicit_completed_sequence_ends_resolve() {
        let before = Engine::memory(Scenario::two_room(42)).unwrap().game;
        let intention = tor_simulation::IntentionId(1);
        for (actor, id, reason, expected) in [
            (
                1,
                Some(intention),
                "completed",
                crate::journal::IntentionEndKind::Resolved,
            ),
            (
                1,
                Some(intention),
                "abandoned",
                crate::journal::IntentionEndKind::Failed,
            ),
            (
                2,
                Some(intention),
                "completed",
                crate::journal::IntentionEndKind::Failed,
            ),
            (
                1,
                None,
                "completed",
                crate::journal::IntentionEndKind::Failed,
            ),
        ] {
            let after = with_events(
                &before,
                serde_json::json!([prefix_event(intention),
                {"SequenceEnded":{"actor":actor,"intention":id,"reason":reason}}]),
            );
            let ends = super::super::intention::derive_intention_changes(
                &before,
                &after,
                &entry(intention, false),
                true,
            )
            .ends;
            assert_eq!(ends[0].kind, expected);
            assert!(super::super::intention::derive_intention_changes(
                &before,
                &after,
                &entry(intention, false),
                false
            )
            .ends
            .is_empty());
        }
    }
}

#[cfg(test)]
mod ordered_strikes_receipt_tests {
    use super::*;

    #[test]
    fn ordered_strikes_escape_receipt_requires_exact_saved_step_and_cancelled_terminal_kind() {
        let actor = ActorId(1);
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let branch = engine.branch().clone();
        let admitted = engine
            .command(
                "p",
                "test",
                actor,
                "admit-step",
                &branch,
                Command::AdmitIntention {
                    expected_boundary: 0,
                    action: Action::Wait,
                },
            )
            .unwrap();
        engine
            .command(
                "p",
                "test",
                actor,
                "cancel-step",
                &branch,
                Command::CancelIntention {
                    step: None,
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    admission: admitted.entry.id.clone(),
                },
            )
            .unwrap();
        let original = engine.archive.records.last().unwrap();
        let admission =
            &engine.archive.records[engine.history_index.find(&admitted.entry.id).unwrap()];
        let mut value = serde_json::to_value(original).unwrap();
        value["entry"]["content"]["change"] = serde_json::json!({"escaped":{"direction":"east"}});
        value["receipt"]["command"]["step"] = serde_json::json!("east");
        let decoded: Record = serde_json::from_value(value.clone()).unwrap();
        assert!(decoded.valid_change(admission));
        assert_eq!(serde_json::to_value(decoded).unwrap(), value);
        for step in [serde_json::Value::Null, serde_json::json!("west")] {
            let mut forged = value.clone();
            forged["receipt"]["command"]["step"] = step;
            let decoded: Record = serde_json::from_value(forged).unwrap();
            assert!(!decoded.valid_change(admission));
        }
        let mut forged = value;
        forged["entry"]["content"]["change"]["escaped"]["extra_cost"] = serde_json::json!(0);
        assert!(serde_json::from_value::<Record>(forged).is_err());
    }
}

#[cfg(test)]
mod ordered_strikes_ai_replay_tests {
    use super::*;
    use crate::SavePolicy;
    use serde_json::json;

    fn scenario() -> Scenario {
        use crate::scenario_package::{Manifest, Package, RegionDef};
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/two-room");
        let mut manifest: Manifest =
            toml::from_str(&std::fs::read_to_string(root.join("scenario.toml")).unwrap()).unwrap();
        let strike = |offset, damage| {
            json!({"offset":offset,"unlock":null,"check":null,
            "on_success":[{"kind":"damage","damage":{"kind":"components","components":[{
                "category":"impact","descriptor":null,"amount":{"kind":"fixed","amount":damage}}]}}],
            "on_failure":[],"descriptors":[],"riders":[]})
        };
        let mut rules: tor_simulation::rules::RulesetDocument =
            toml::from_str(tor_simulation::rules::DEFAULT_RULESET_TOML).unwrap();
        for (id, prepare, strikes) in [
            (
                "triple_strike",
                100,
                vec![strike(0, 1), strike(100, 1), strike(200, 1)],
            ),
            ("interrupt_strike", 10, vec![strike(0, 20)]),
        ] {
            rules.abilities.push(serde_json::from_value(json!({"id":id,"name":id,
                "tags":[],"basic_attack":false,"cost":null,
                "timing":{"source":{"kind":"fixed","prepare":prepare,"recover":100},"scaled_by":"speed"},
                "reach":{"kind":"melee"},"strikes":{"kind":"authored","strikes":strikes},
                "interaction": "hostile_to_target", "ai":{"priority":100,"hostile":true,"minimum_resource_percent":0,"range_preference":"any"}})).unwrap());
        }
        let species = |ability| {
            json!({"kind":"humanoid", "behavior": {"disposition":"mean","idle":"explore","memory_ticks":1000},
            "attributes":{"strength":0,"speed":0,"intellect":0,"willpower":0,"awareness":0,"presence":0},
            "melee":{"skill":"heavy_weaponry","bonus":0,"wind_up":100,"recovery":100,"strikes":[strike(0, 1)]},
            "modifiers":[{"scope":"always","op":{"kind":"grant_ability","ability":ability}},
                {"scope":"always","op":{"kind":"add","stat":{"kind":"health"},"value":200}}]})
        };
        manifest.creatures = serde_json::from_value(json!({"species":{
            "escaper":species("interrupt_strike"),"sentinel":species("triple_strike")}}))
        .unwrap();
        let creature = |corpse_identity, species, name, faction| {
            json!({"species":species,"name":name,"corpse_identity":corpse_identity,"faction":faction,
            "binding":"intellect","starting_skills":["heavy_weaponry","athletics"],"restoration":"authored", "nutrition": {"kind":"exempt"},
            "hit_dice":[{"source":"racial"}]})
        };
        manifest.characters[0].creature = Some(
            serde_json::from_value(creature(
                "item.corpse.test.escaper",
                "escaper",
                "Escaper",
                "player",
            ))
            .unwrap(),
        );
        manifest.characters[0].turn_ticks = 150;
        manifest
            .factions
            .insert("sentinel".into(), ["player".into()].into());
        manifest
            .factions
            .insert("player".into(), ["sentinel".into()].into());
        manifest.ai_profiles.insert(
            "retreat".into(),
            crate::scenario_package::AiProfile {
                care: Some(true),
                equipment: Some(true),
                loot: Some(true),
                flee_percent: Some(99),
                ..Default::default()
            },
        );
        let mut regions: Vec<RegionDef> = [1, 2]
            .into_iter()
            .map(|id| {
                toml::from_str(
                    &std::fs::read_to_string(root.join(format!("regions/{id}.toml"))).unwrap(),
                )
                .unwrap()
            })
            .collect();
        regions[0].items.clear();
        regions[0].actors = vec![serde_json::from_value(json!({"id":2,"at":[2,1,0],"turn_ticks":100,
            "controller":"ai","ai":"retreat","creature":creature("item.corpse.test.sequence-sentinel", "sentinel", "Sequence sentinel", "sentinel")})).unwrap()];
        let package =
            Package::from_parts(manifest, regions, &toml::to_string(&rules).unwrap()).unwrap();
        Scenario {
            actors: vec![],
            package: Some(std::sync::Arc::new(package)),
            ..Scenario::two_room(42)
        }
    }

    fn act(engine: &mut Engine, id: &str, action: Action) -> CommandResult {
        let player = ActorId(1);
        engine
            .command(
                "player",
                "test",
                player,
                id,
                &engine.branch().clone(),
                Command::Act {
                    expected_boundary: engine.causal_boundary(player).unwrap(),
                    action,
                },
            )
            .unwrap()
    }

    #[test]
    fn ordered_strikes_scheduled_ai_flee_preserves_move_identity_debt_and_save_replay() {
        use tor_simulation::combat::{CombatEvent, SequenceEnd};
        for interval in [1, 4096] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("ai-prefix.db");
            let mut engine = Engine::open_with_policy(
                &path,
                scenario(),
                SavePolicy {
                    checkpoint_interval: interval,
                    ..Default::default()
                },
            )
            .unwrap();
            act(&mut engine, "yield-to-sentinel", Action::Wait);
            assert_eq!(engine.next_actor(), Some(ActorId(2)));
            let started = engine.advance_ai(ActorId(2)).unwrap();
            let JournalContent::IntentionStarted {
                intention: original,
                action: Action::UseAbility { id, .. },
                ..
            } = &started.entry.content
            else {
                panic!("real AI must select the authored sequence");
            };
            assert_eq!(id.as_str(), "triple_strike");
            let original = *original;
            let prefix = engine
                .state(ActorId(2))
                .unwrap()
                .observation
                .combat
                .unwrap();
            assert_eq!(prefix.sequence.as_ref().unwrap().completed, 1);
            assert!(prefix.preparation_active);
            act(
                &mut engine,
                "interrupt-sentinel",
                Action::UseAbility {
                    id: tor_simulation::content_ids::AbilityId::new("interrupt_strike").unwrap(),
                    invocation: crate::actions::AbilityInvocation {
                        aim: crate::actions::AbilityAim::ActorTarget {
                            target: SimActor(2),
                        },
                        weapon: crate::actions::WeaponSelection::Default,
                    },
                    supplies: Default::default(),
                },
            );
            let before = engine
                .state(ActorId(2))
                .unwrap()
                .observation
                .combat
                .unwrap();
            assert!(!before.preparation_active);
            let debt = before.sequence.as_ref().unwrap().cancel_recovery_remaining;
            assert_eq!(before.sequence.as_ref().unwrap().completed, 1);
            assert_eq!(engine.next_actor(), Some(ActorId(2)));
            let (actor, chosen) = engine.next_ai_action().unwrap();
            assert_eq!(actor, ActorId(2));
            let Action::Move { direction } = chosen else {
                panic!("damaged AI must choose a real retreat");
            };
            let movement = match direction {
                Direction::NorthEast
                | Direction::SouthEast
                | Direction::SouthWest
                | Direction::NorthWest => 178,
                _ => 125,
            };
            let expected_ready = engine.game.tick() + debt + movement;
            let first_record = engine.archive.records.len();
            let result = engine.advance_ai(actor).unwrap();
            assert!(matches!(result.entry.content,
                JournalContent::IntentionStarted { action:Action::Move { direction:actual }, .. } if actual == direction));
            assert!(engine.archive.records[first_record..]
                .iter()
                .all(|record| record.receipt.is_none()));
            assert!(result
                .entry
                .intention_ends
                .iter()
                .any(|end| end.actor == actor
                    && end.intention == original
                    && end.kind == crate::journal::IntentionEndKind::Cancelled));
            assert!(engine.game.combat_events().iter().any(|event| matches!(event,
                CombatEvent::SequenceEnded { actor:SimActor(2), intention:Some(id), reason:SequenceEnd::Abandoned } if *id == original)));
            let after = engine.state(actor).unwrap();
            let combat = after.observation.combat.as_ref().unwrap();
            assert!(combat.sequence.is_none());
            assert_eq!(
                engine.game.tick() + combat.recovery_remaining,
                expected_ready
            );
            let game = engine.game.clone();
            let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
            assert_eq!(replayed.game, game);
            assert_eq!(
                replayed.archive.records.last().unwrap().entry.content,
                result.entry.content
            );
            engine.flush().unwrap();
            drop(engine);
            let restored = Engine::open(&path, Scenario::two_room(99)).unwrap();
            assert_eq!(restored.game, game);
            assert_eq!(restored.state(actor).unwrap(), after);
            assert_eq!(
                restored.archive.records.last().unwrap().entry.content,
                result.entry.content
            );
        }
    }
}

#[cfg(test)]
mod finite_supply_publication_tests {
    use super::*;
    use crate::journal::{SelectedSupply, SupplySelection};
    use crate::scenario_package::{Manifest, Package, RegionDef};
    use crate::SavePolicy;
    use serde_json::{json, Value};
    use tor_simulation::resources::Resource;

    fn fixture() -> Scenario {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/two-room");
        let mut manifest: Manifest =
            toml::from_str(&std::fs::read_to_string(root.join("scenario.toml")).unwrap()).unwrap();
        let mut rules: tor_simulation::rules::RulesetDocument =
            toml::from_str(tor_simulation::rules::DEFAULT_RULESET_TOML).unwrap();
        let mut ability = serde_json::to_value(
            rules
                .abilities
                .iter()
                .find(|ability| ability.id.as_str() == "bind_wounds")
                .unwrap(),
        )
        .unwrap();
        ability["id"] = json!("paid_care");
        ability["name"] = json!("Paid Care");
        ability["cost"] = json!({"resource":"stamina","start":1,"resolution":1});
        ability["strikes"]["strikes"][0]["on_success"][0]["amount"] =
            json!({"kind":"rolled","dice":{"count":1,"sides":2,"bonus":0}});
        rules
            .abilities
            .push(serde_json::from_value(ability).unwrap());
        rules
            .constants
            .default_abilities
            .push(tor_simulation::content_ids::AbilityId::new("paid_care").unwrap());
        manifest.archetypes.insert(
            "bandage".into(),
            serde_json::from_value(
                json!({"name":"clean bandage","identity":"item.misc.bandage","stackable":true,"supply":"bandage"}),
            )
            .unwrap(),
        );
        manifest.creatures = serde_json::from_value(json!({"species":{"carer":{
            "kind":"humanoid", "behavior": {"disposition":"mean","idle":"explore","memory_ticks":1000},"attributes":{"strength":0,"speed":0,"intellect":0,"willpower":0,"awareness":0,"presence":0},
            "melee":{"skill":"heavy_weaponry","bonus":0,"wind_up":100,"recovery":100,"strikes":[{
                "offset":0,"on_success":[{"kind":"damage","damage":{"kind":"components","components":[{
                    "category":"impact","amount":{"kind":"fixed","amount":1}}]}}],
                "on_failure":[],"descriptors":[],"riders":[]}]}
        }}})).unwrap();
        let creature = json!({"species":"carer","name":"ordinary carer","corpse_identity":"item.corpse.test.ordinary-carer","faction":"neutral","binding":"intellect",
            "starting_skills":["heavy_weaponry","athletics"],"restoration":"authored", "nutrition": {"kind":"exempt"},"hit_dice":[{"source":"racial"}]});
        manifest.characters[0].creature = Some(serde_json::from_value(creature.clone()).unwrap());
        let mut regions: Vec<RegionDef> = [1, 2]
            .into_iter()
            .map(|id| {
                toml::from_str(
                    &std::fs::read_to_string(root.join(format!("regions/{id}.toml"))).unwrap(),
                )
                .unwrap()
            })
            .collect();
        regions[0].items = vec![serde_json::from_value(
            json!({"id":10,"at":[2,1,0],"quantity":1,"archetype":"bandage"}),
        )
        .unwrap()];
        regions[0].actors = vec![serde_json::from_value(json!({"id":2,"at":[3,1,0],"turn_ticks":100,"controller":"external","creature":creature})).unwrap()];
        let package =
            Package::from_parts(manifest, regions, &toml::to_string(&rules).unwrap()).unwrap();
        Scenario {
            actors: vec![],
            package: Some(Arc::new(package)),
            ..Scenario::two_room(42)
        }
    }

    #[test]
    fn finite_claim_profile_delegates_without_journaling_or_revealing_claims() {
        let mut engine = Engine::memory(fixture()).unwrap();
        let actor = ActorId(1);
        assert_eq!(engine.profile_finite_claims().unwrap(), Default::default());
        engine
            .command(
                "profile",
                "test",
                actor,
                "care",
                &engine.branch().clone(),
                Command::AdmitIntention {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::UseAbility {
                        id: tor_simulation::content_ids::AbilityId::new("paid_care").unwrap(),
                        invocation: crate::actions::AbilityInvocation {
                            aim: crate::actions::AbilityAim::ActorTarget {
                                target: SimActor(1),
                            },
                            weapon: crate::actions::WeaponSelection::Default,
                        },
                        supplies: SupplySelection::Explicit {
                            items: vec![SelectedSupply {
                                cost_ordinal: 0,
                                item: 10,
                            }],
                        },
                    },
                },
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        let game = engine.game.clone();
        let archive = serde_json::to_value(&engine.archive).unwrap();
        let counts = tor_simulation::diagnostics::work_counts();
        assert_eq!(
            engine.profile_finite_claims().unwrap(),
            tor_simulation::diagnostics::FiniteClaimProfile {
                item_holds: 1,
                preparation_refs: 1,
                claimant_actors: 1,
                max_holds_per_item: 1,
                held_units: 1,
            }
        );
        assert_eq!(engine.game, game);
        assert_eq!(serde_json::to_value(&engine.archive).unwrap(), archive);
        let after = tor_simulation::diagnostics::work_counts();
        assert_eq!(after.game_clones, counts.game_clones);
        assert_eq!(after.observations, counts.observations);
        assert_eq!(after.ability_plans, counts.ability_plans);
    }

    fn authority(game: &Game) -> Value {
        let mut shared = tor_simulation::checkpoint::SharedState::default();
        let checkpoint = game.checkpoint(&mut shared);
        json!([checkpoint, shared])
    }

    fn item(snapshot: &Value) -> &Value {
        let index = snapshot[0]["items"].as_u64().unwrap() as usize;
        &snapshot[1]["items"][index]["10"]
    }

    #[test]
    fn finite_supply_late_store_failure_keeps_full_start_authority() {
        check_late_store_failure(false);
    }

    #[test]
    fn finite_supply_late_store_failure_keeps_retained_origin_and_latest_resume() {
        check_late_store_failure(true);
    }

    fn check_late_store_failure(resume: bool) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("late-supply.db");
        let scenario = fixture();
        let actor = ActorId(1);
        let sim_actor = SimActor(1);
        let ability = tor_simulation::content_ids::AbilityId::new("paid_care").unwrap();
        let mut engine = Engine::open(&path, scenario.clone()).unwrap();
        let branch = engine.branch().clone();
        let command = Command::AdmitIntention {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            action: Action::UseAbility {
                id: ability.clone(),
                invocation: crate::actions::AbilityInvocation {
                    aim: crate::actions::AbilityAim::ActorTarget { target: sim_actor },
                    weapon: crate::actions::WeaponSelection::Default,
                },
                supplies: SupplySelection::Explicit {
                    items: vec![SelectedSupply {
                        cost_ordinal: 0,
                        item: 10,
                    }],
                },
            },
        };
        let admitted = engine
            .command(
                "player",
                "supply-test",
                actor,
                "care",
                &branch,
                command.clone(),
            )
            .unwrap();
        let JournalContent::IntentionAdmitted {
            intention: origin, ..
        } = admitted.entry.content
        else {
            panic!("ordinary admission")
        };
        if resume {
            engine.execute_next_intention().unwrap().unwrap();
            engine.pause_preparation(actor).unwrap().unwrap();
            // Explicit ResumeIntention keeps the original identity. A new
            // ordinary admission of the same frozen work instead updates
            // its latest identity while retaining the paid origin/holds.
            let Command::AdmitIntention { action, .. } = &command else {
                unreachable!()
            };
            let request = Command::AdmitIntention {
                expected_boundary: engine.causal_boundary(actor).unwrap(),
                action: action.clone(),
            };
            engine
                .command("player", "supply-test", actor, "resume", &branch, request)
                .unwrap();
        }
        let latest = engine.game.pending_intention(sim_actor).unwrap().id;
        assert_eq!(origin == latest, !resume);
        engine.flush().unwrap();
        drop(engine);
        let mut rejected = Engine::open_with_policy(
            &path,
            scenario.clone(),
            SavePolicy {
                max_pending_bytes: 1,
                ..Default::default()
            },
        )
        .unwrap();
        let before = rejected.game.clone();
        let exact = authority(&before);
        let original_balance = before
            .creature(sim_actor)
            .unwrap()
            .costs()
            .resources()
            .balance(Resource::Stamina);
        let original_costs = before.creature(sim_actor).unwrap().costs().clone();
        let original_cooldowns = before.creature(sim_actor).unwrap().cooldowns().clone();
        let causal_position = rejected.archive.records.len();
        let receipts = rejected.receipts.clone();
        let records = serde_json::to_value(&rejected.archive.records).unwrap();
        let boundaries = rejected.boundaries.clone();
        let receipt = rejected.request_receipt(&admitted);
        let status = rejected.save_status();
        let views =
            [ActorId(1), ActorId(2)].map(|observer| rejected.revision_view(observer).unwrap());

        // The same valid execution without the bounded Store really changes
        // the candidate: start cost, item hold, cooldown, latest preparation.
        let mut healthy = Engine::replay(rejected.archive.clone(), None, None).unwrap();
        healthy.execute_next_intention().unwrap().unwrap();
        let prepared = healthy.game.preparation(sim_actor).unwrap();
        assert!(prepared.active);
        assert_eq!(prepared.origin_intention(), Some(origin));
        assert_eq!(prepared.intention, Some(latest));
        assert_eq!(prepared.hold, Some(origin));
        let held = authority(&healthy.game);
        assert_eq!(item(&held)["quantity"], json!(1));
        assert_eq!(item(&held)["holds"].as_array().unwrap().len(), 1);
        assert_eq!(
            item(&held)["holds"][0]["key"]["lineage"]["origin"],
            json!(origin)
        );
        assert_eq!(
            item(&held)["holds"][0]["key"]["lineage"]["actor"],
            json!(sim_actor)
        );
        assert_eq!(item(&held)["holds"][0]["quantity"], json!(1));
        assert_eq!(
            held[0]["draws"], exact[0]["draws"],
            "preparation does not resolve the rolled heal"
        );
        let creature = healthy.game.creature(sim_actor).unwrap();
        assert_eq!(creature.cooldowns().remaining(&ability), 1200);
        assert_eq!(
            creature.costs().resources().balance(Resource::Stamina),
            original_balance - u32::from(!resume)
        );
        assert_eq!(creature.costs().reservations().len(), 1);
        assert_eq!(
            creature
                .costs()
                .reservation(origin)
                .unwrap()
                .entries()
                .find(|cost| cost.resource == Resource::Stamina)
                .unwrap()
                .resolution,
            1
        );

        for _ in 0..2 {
            let failure = rejected.execute_next_intention().unwrap_err();
            assert_eq!(failure.code, ErrorCode::StorageFailure);
            assert_eq!(
                failure.message,
                "Save queue is full; wait for saving to finish before retrying"
            );
            assert_eq!(rejected.game, before);
            assert_eq!(
                authority(&rejected.game),
                exact,
                "includes exact item holds, RNG, queue identities and payment state"
            );
            assert_eq!(
                rejected.game.pending_intention(sim_actor).unwrap().id,
                latest
            );
            assert_eq!(
                rejected.game.preparation(sim_actor),
                before.preparation(sim_actor)
            );
            assert_eq!(
                rejected.game.creature(sim_actor).unwrap().costs(),
                &original_costs
            );
            assert_eq!(
                rejected.game.creature(sim_actor).unwrap().cooldowns(),
                &original_cooldowns
            );
            assert_eq!(rejected.archive.records.len(), causal_position);
            assert_eq!(rejected.receipts, receipts);
            assert_eq!(
                serde_json::to_value(&rejected.archive.records).unwrap(),
                records
            );
            assert_eq!(rejected.request_receipt(&admitted), receipt);
            assert_eq!(rejected.boundaries.len(), boundaries.len());
            assert!(rejected
                .boundaries
                .iter()
                .zip(&boundaries)
                .all(|(a, b)| Arc::ptr_eq(a, b)));
            for (observer, view) in [ActorId(1), ActorId(2)].into_iter().zip(&views) {
                assert!(Arc::ptr_eq(
                    &rejected.revision_view(observer).unwrap(),
                    view
                ));
            }
            assert_eq!(
                rejected.save_status().accepted_sequence,
                status.accepted_sequence
            );
            assert_eq!(
                rejected.save_status().durable_sequence,
                status.durable_sequence
            );
            let retry = rejected
                .command(
                    "player",
                    "supply-test",
                    actor,
                    "care",
                    &branch,
                    command.clone(),
                )
                .unwrap();
            assert!(retry.duplicate);
            assert_eq!(retry.entry, admitted.entry);
            assert_eq!(rejected.request_receipt(&retry), receipt);
            assert_eq!(rejected.game, before);
        }
        drop(rejected);
        let mut recovered = Engine::open(&path, scenario).unwrap();
        assert_eq!(recovered.game, before);
        recovered.execute_next_intention().unwrap().unwrap();
        assert_eq!(
            recovered.game, healthy.game,
            "normal Store accepts precisely the tested positive candidate"
        );
        while recovered.game.preparation(sim_actor).is_some() {
            let next = recovered.next_actor().unwrap();
            let request = Command::Act {
                expected_boundary: recovered.causal_boundary(next).unwrap(),
                action: Action::Wait,
            };
            recovered
                .command(
                    "player",
                    "supply-test",
                    next,
                    &format!("wait-{}", recovered.archive.records.len()),
                    &branch,
                    request,
                )
                .unwrap();
        }
        let completed = authority(&recovered.game);
        assert!(
            item(&completed).is_null(),
            "last physical unit was spent once"
        );
        assert_ne!(
            completed[0]["draws"], exact[0]["draws"],
            "one ordinary resolution rolls once"
        );
        assert!(recovered
            .game
            .creature(sim_actor)
            .unwrap()
            .costs()
            .reservations()
            .is_empty());
        let retry = recovered
            .command(
                "player",
                "supply-test",
                actor,
                "care",
                &branch,
                command.clone(),
            )
            .unwrap();
        assert!(retry.duplicate);
        assert_eq!(
            authority(&recovered.game),
            completed,
            "retry cannot roll, heal or spend twice"
        );
        recovered.flush().unwrap();
        let final_game = recovered.game.clone();
        drop(recovered);
        let mut restored = Engine::open(&path, Scenario::two_room(9)).unwrap();
        assert_eq!(restored.game, final_game);
        assert!(
            restored
                .command("player", "supply-test", actor, "care", &branch, command)
                .unwrap()
                .duplicate
        );
        assert_eq!(restored.game, final_game);
    }

    fn checked_care_fixture() -> Scenario {
        let base = fixture();
        let package = base.package.as_ref().unwrap();
        let mut rules: tor_simulation::rules::RulesetDocument =
            toml::from_str(&package.rules_source).unwrap();
        let ability = rules
            .abilities
            .iter_mut()
            .find(|ability| ability.id.as_str() == "paid_care")
            .unwrap();
        let mut value = serde_json::to_value(&*ability).unwrap();
        value["strikes"]["strikes"][0]["check"] = json!({"actor":"user",
            "skill":{"kind":"named","skill":"athletics"},
            "against":{"kind":"difficulty","formula":{"base":0,"skill":null,"attribute":null}}});
        // Both check branches heal, so the fixture guarantees an observable
        // Health result while still resolving its check, token and rolled amount.
        value["strikes"]["strikes"][0]["on_failure"] =
            value["strikes"]["strikes"][0]["on_success"].clone();
        *ability = serde_json::from_value(value).unwrap();
        let mut manifest = package.manifest.clone();
        manifest.archetypes.insert(
            "preparation_dose".into(),
            serde_json::from_value(json!({
            "name":"ordinary preparation dose","identity":"item.potion.preparation","class":"potion","consumable":{"effects":[
                {"kind":"damage","damage":{"kind":"components","components":[{
                    "category":"vital","amount":{"kind":"fixed","amount":1}}]}},
                {"kind":"apply_condition","condition":"readied","duration":1000}
            ]}}))
            .unwrap(),
        );
        let mut regions = package.region_defs().unwrap();
        regions[0].items.push(
            serde_json::from_value(json!({"id":11,"at":[1,1,0],"carried_by":1,
            "quantity":1,"archetype":"preparation_dose"}))
            .unwrap(),
        );
        let package =
            Package::from_parts(manifest, regions, &toml::to_string(&rules).unwrap()).unwrap();
        Scenario {
            package: Some(Arc::new(package)),
            ..base
        }
    }

    fn ordinary_wait(engine: &mut Engine) -> CommandResult {
        let actor = engine.next_actor().unwrap();
        let request = Command::Act {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            action: Action::Wait,
        };
        engine
            .command(
                "player",
                "supply-test",
                actor,
                &format!("wait-{}", engine.archive.records.len()),
                &engine.branch().clone(),
                request,
            )
            .unwrap()
    }

    #[test]
    fn wizard_condition_clear_keeps_paid_readied_reservation_across_restore() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("wizard-reserved-condition.db");
        let scenario = checked_care_fixture();
        let actor = ActorId(1);
        let sim_actor = SimActor(1);
        let readied = tor_simulation::content_ids::ConditionId::new("readied").unwrap();
        let mut engine = Engine::open(&path, scenario.clone()).unwrap();
        let branch = engine.branch().clone();
        engine.enable_wizard().unwrap();
        let wizard = |engine: &mut Engine, request: &str, text: &str| {
            engine.command(
                "player",
                "supply-test",
                actor,
                request,
                &branch,
                Command::Wizard {
                    display_basis: None,
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    operation: crate::developer::parse_wizard(text).unwrap(),
                },
            )
        };
        assert!(wizard(
            &mut engine,
            "bad-source",
            "condition apply 2 readied 300 source 999"
        )
        .is_err());
        wizard(
            &mut engine,
            "mob-readied",
            "condition apply 2 readied 300 source self",
        )
        .unwrap();
        let mob = engine.game.creature(SimActor(2)).unwrap();
        assert!(mob
            .conditions()
            .instances()
            .any(|row| row.condition == readied && row.source == sim_actor));
        drop(mob);
        wizard(&mut engine, "mob-clear", "condition clear 2 readied").unwrap();

        let dose = Command::AdmitIntention {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            action: Action::Drink { item: 11 },
        };
        engine
            .command("player", "supply-test", actor, "dose", &branch, dose)
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        while engine.game.preparation(sim_actor).is_some() {
            ordinary_wait(&mut engine);
        }
        let care = Command::AdmitIntention {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            action: Action::UseAbility {
                id: tor_simulation::content_ids::AbilityId::new("paid_care").unwrap(),
                invocation: crate::actions::AbilityInvocation {
                    aim: crate::actions::AbilityAim::ActorTarget { target: sim_actor },
                    weapon: crate::actions::WeaponSelection::Default,
                },
                supplies: SupplySelection::Explicit {
                    items: vec![SelectedSupply {
                        cost_ordinal: 0,
                        item: 10,
                    }],
                },
            },
        };
        engine
            .command("player", "supply-test", actor, "care", &branch, care)
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        let witness = |engine: &Engine| {
            let creature = engine.game.creature(sim_actor).unwrap();
            let current = creature
                .conditions()
                .instances()
                .find(|row| row.condition == readied)
                .map(|row| (row.generation, row.remaining, row.reserved_by));
            current
        };
        let (generation, remaining, reserved) = witness(&engine).unwrap();
        assert!(remaining.is_some_and(|ticks| ticks > 0));
        assert_eq!(reserved, Some(sim_actor));
        let before_tick = engine.game.tick();
        let held_costs = engine
            .game
            .creature(sim_actor)
            .unwrap()
            .costs()
            .reservations()
            .clone();
        assert!(!held_costs.is_empty());
        let preparation = engine.game.preparation(sim_actor).cloned();
        wizard(&mut engine, "fill-reserved", "resource fill self stamina").unwrap();
        assert_eq!(engine.game.tick(), before_tick);
        assert_eq!(
            engine
                .game
                .creature(sim_actor)
                .unwrap()
                .costs()
                .reservations(),
            &held_costs
        );
        let creature = engine.game.creature(sim_actor).unwrap();
        assert_eq!(
            creature.costs().resources().balance(Resource::Stamina),
            creature.costs().resources().maximum(Resource::Stamina)
        );
        drop(creature);
        assert_eq!(engine.game.preparation(sim_actor), preparation.as_ref());
        assert_eq!(witness(&engine), Some((generation, remaining, reserved)));
        wizard(
            &mut engine,
            "clear-reserved",
            "condition clear self readied",
        )
        .unwrap();
        assert_eq!(engine.game.tick(), before_tick);
        assert_eq!(witness(&engine), Some((generation, Some(0), reserved)));
        assert_eq!(
            engine
                .game
                .preparation(sim_actor)
                .unwrap()
                .plan
                .tokens()
                .len(),
            1
        );

        let replay = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(witness(&replay), witness(&engine));
        assert_eq!(replay.game, engine.game);
        engine.flush().unwrap();
        let expected = engine.game.clone();
        drop(engine);
        let mut reopened = Engine::open(&path, scenario).unwrap();
        assert_eq!(reopened.game, expected);
        assert_eq!(witness(&reopened), Some((generation, Some(0), reserved)));
        for _ in 0..20 {
            if reopened.game.preparation(sim_actor).is_none() {
                break;
            }
            ordinary_wait(&mut reopened);
        }
        assert!(reopened.game.preparation(sim_actor).is_none());
        assert_eq!(witness(&reopened), None);
        assert!(
            item(&authority(&reopened.game)).is_null(),
            "paid care still consumes its exact bandage"
        );
        let pool = reopened
            .game
            .creature(sim_actor)
            .unwrap()
            .costs()
            .resources()
            .clone();
        let missing = pool.maximum(Resource::Stamina) - pool.balance(Resource::Stamina);
        assert!(missing > 0, "ordinary paid care must have spent stamina");
        let tick = reopened.game.tick();
        reopened.enable_wizard().unwrap();
        let result = wizard(&mut reopened, "restore-spent", "resource fill self stamina").unwrap();
        assert!(
            matches!(result.entry.content, JournalContent::Wizard {result: WizardResult::ResourceRestored {restored, ..}, ..} if restored == missing)
        );
        assert_eq!(reopened.game.tick(), tick);
        let pool = reopened
            .game
            .creature(sim_actor)
            .unwrap()
            .costs()
            .resources()
            .clone();
        assert_eq!(
            pool.balance(Resource::Stamina),
            pool.maximum(Resource::Stamina)
        );
        let replay = Engine::replay(reopened.archive.clone(), None, None).unwrap();
        assert_eq!(replay.game, reopened.game);
    }

    #[test]
    fn finite_supply_post_spend_store_failure_restores_items_tokens_resources_rng_and_health() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("post-spend.db");
        let scenario = checked_care_fixture();
        let actor = ActorId(1);
        let sim_actor = SimActor(1);
        let ability = tor_simulation::content_ids::AbilityId::new("paid_care").unwrap();
        let readied = tor_simulation::content_ids::ConditionId::new("readied").unwrap();
        let mut engine = Engine::open(&path, scenario.clone()).unwrap();
        let branch = engine.branch().clone();
        let dose = Command::AdmitIntention {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            action: Action::Drink { item: 11 },
        };
        engine
            .command(
                "player",
                "supply-test",
                actor,
                "ordinary-dose",
                &branch,
                dose,
            )
            .unwrap();
        engine.execute_next_intention().unwrap().unwrap();
        while engine.game.preparation(sim_actor).is_some() {
            ordinary_wait(&mut engine);
        }
        let health = engine.game.health(sim_actor).unwrap();
        assert_eq!(health.0 + 1, health.1);
        assert!(engine
            .game
            .creature(sim_actor)
            .unwrap()
            .conditions()
            .instances()
            .any(|token| token.condition == readied && token.reserved_by.is_none()));
        let request = Command::AdmitIntention {
            expected_boundary: engine.causal_boundary(actor).unwrap(),
            action: Action::UseAbility {
                id: ability.clone(),
                invocation: crate::actions::AbilityInvocation {
                    aim: crate::actions::AbilityAim::ActorTarget { target: sim_actor },
                    weapon: crate::actions::WeaponSelection::Default,
                },
                supplies: SupplySelection::Explicit {
                    items: vec![SelectedSupply {
                        cost_ordinal: 0,
                        item: 10,
                    }],
                },
            },
        };
        let admitted = engine
            .command(
                "player",
                "supply-test",
                actor,
                "checked-care",
                &branch,
                request,
            )
            .unwrap();
        let JournalContent::IntentionAdmitted {
            intention: origin, ..
        } = admitted.entry.content
        else {
            panic!("ordinary care admission")
        };
        engine.execute_next_intention().unwrap().unwrap();
        for _ in 0..8 {
            let remaining = engine
                .state(actor)
                .unwrap()
                .observation
                .combat
                .unwrap()
                .preparation_remaining
                .unwrap();
            if remaining <= 100 {
                break;
            }
            ordinary_wait(&mut engine);
        }
        let prepared = engine.game.preparation(sim_actor).unwrap();
        assert!(prepared.active);
        assert_eq!(prepared.origin_intention(), Some(origin));
        assert_eq!(prepared.intention, Some(origin));
        assert_eq!(prepared.plan.tokens().len(), 1);
        assert_eq!(
            engine
                .state(actor)
                .unwrap()
                .observation
                .combat
                .unwrap()
                .preparation_remaining,
            Some(100)
        );
        assert_eq!(engine.next_actor(), Some(ActorId(2)));
        engine.flush().unwrap();
        drop(engine);

        let mut rejected = Engine::open_with_policy(
            &path,
            scenario.clone(),
            SavePolicy {
                max_pending_bytes: 1,
                ..Default::default()
            },
        )
        .unwrap();
        let before = rejected.game.clone();
        let exact = authority(&before);
        assert_eq!(item(&exact)["quantity"], json!(1));
        assert_eq!(item(&exact)["holds"].as_array().unwrap().len(), 1);
        let costs = before.creature(sim_actor).unwrap().costs().clone();
        let cooldowns = before.creature(sim_actor).unwrap().cooldowns().clone();
        let tokens = before.creature(sim_actor).unwrap().conditions().clone();
        assert_eq!(costs.reservations().len(), 1);
        assert!(tokens
            .instances()
            .any(|token| token.condition == readied && token.reserved_by == Some(sim_actor)));
        let causal_position = rejected.archive.records.len();
        let receipts = rejected.receipts.clone();
        let records = serde_json::to_value(&rejected.archive.records).unwrap();
        let boundaries = rejected.boundaries.clone();
        let status = rejected.save_status();
        let receipt = rejected.request_receipt(&admitted);
        let views =
            [ActorId(1), ActorId(2)].map(|observer| rejected.revision_view(observer).unwrap());
        let finishing_actor = ActorId(2);
        let wait = Command::Act {
            expected_boundary: rejected.causal_boundary(finishing_actor).unwrap(),
            action: Action::Wait,
        };

        // Prove this exact Wait crosses actual first resolution, not merely
        // preflight or preparation. The publication fault happens after all of
        // these candidate changes and must preserve every old authority value.
        let mut healthy = Engine::replay(rejected.archive.clone(), None, None).unwrap();
        healthy
            .command(
                "player",
                "supply-test",
                finishing_actor,
                "resolve-care",
                &branch,
                wait.clone(),
            )
            .unwrap();
        let spent = authority(&healthy.game);
        assert!(item(&spent).is_null());
        assert_ne!(spent[0]["draws"], exact[0]["draws"]);
        assert!(healthy.game.preparation(sim_actor).is_none());
        let healed = healthy.game.health(sim_actor).unwrap();
        assert_eq!(healed.0, healed.1);
        assert_eq!(healed.0, before.health(sim_actor).unwrap().0 + 1);
        let creature = healthy.game.creature(sim_actor).unwrap();
        assert!(creature.costs().reservations().is_empty());
        assert_eq!(
            creature.costs().resources().balance(Resource::Stamina) + 1,
            costs.resources().balance(Resource::Stamina)
        );
        assert!(creature
            .conditions()
            .remaining(&readied, sim_actor)
            .is_none());
        assert_eq!(
            creature.cooldowns().remaining(&ability) + 100,
            cooldowns.remaining(&ability)
        );
        assert!(healthy.state(actor).unwrap().observation.combat.unwrap().events.iter().any(|event|
            matches!(event,tor_protocol::CombatEventView::Ability {ability,..} if ability.id == "paid_care")));
        assert!(!healthy.state(actor).unwrap().wizard_game);

        for _ in 0..2 {
            let failure = rejected
                .command(
                    "player",
                    "supply-test",
                    finishing_actor,
                    "resolve-care",
                    &branch,
                    wait.clone(),
                )
                .unwrap_err();
            assert_eq!(failure.code, ErrorCode::StorageFailure);
            assert_eq!(
                failure.message,
                "Save queue is full; wait for saving to finish before retrying"
            );
            assert_eq!(rejected.game, before);
            assert_eq!(authority(&rejected.game), exact);
            assert_eq!(
                rejected.game.preparation(sim_actor),
                before.preparation(sim_actor)
            );
            let creature = rejected.game.creature(sim_actor).unwrap();
            assert_eq!(creature.costs(), &costs);
            assert_eq!(creature.cooldowns(), &cooldowns);
            assert_eq!(creature.conditions(), &tokens);
            assert_eq!(rejected.archive.records.len(), causal_position);
            assert_eq!(rejected.receipts, receipts);
            assert_eq!(
                serde_json::to_value(&rejected.archive.records).unwrap(),
                records
            );
            assert_eq!(rejected.request_receipt(&admitted), receipt);
            assert_eq!(rejected.boundaries.len(), boundaries.len());
            assert!(rejected
                .boundaries
                .iter()
                .zip(&boundaries)
                .all(|(a, b)| Arc::ptr_eq(a, b)));
            for (observer, view) in [ActorId(1), ActorId(2)].into_iter().zip(&views) {
                assert!(Arc::ptr_eq(
                    &rejected.revision_view(observer).unwrap(),
                    view
                ));
            }
            assert_eq!(
                rejected.save_status().accepted_sequence,
                status.accepted_sequence
            );
            assert_eq!(
                rejected.save_status().durable_sequence,
                status.durable_sequence
            );
            assert!(rejected
                .retry("player", finishing_actor, "resolve-care", &branch, &wait)
                .unwrap()
                .is_none());
        }
        drop(rejected);
        let mut recovered = Engine::open(&path, scenario).unwrap();
        assert_eq!(recovered.game, before);
        let accepted = recovered
            .command(
                "player",
                "supply-test",
                finishing_actor,
                "resolve-care",
                &branch,
                wait.clone(),
            )
            .unwrap();
        assert_eq!(recovered.game, healthy.game);
        let completed = recovered.game.clone();
        let retry = recovered
            .command(
                "player",
                "supply-test",
                finishing_actor,
                "resolve-care",
                &branch,
                wait.clone(),
            )
            .unwrap();
        assert!(retry.duplicate);
        assert_eq!(retry.entry, accepted.entry);
        assert_eq!(recovered.game, completed);
        recovered.flush().unwrap();
        drop(recovered);
        let mut restored = Engine::open(&path, Scenario::two_room(99)).unwrap();
        assert_eq!(restored.game, completed);
        let retry = restored
            .command(
                "player",
                "supply-test",
                finishing_actor,
                "resolve-care",
                &branch,
                wait,
            )
            .unwrap();
        assert!(retry.duplicate);
        assert_eq!(retry.entry, accepted.entry);
        assert_eq!(restored.game, completed);
    }
}
