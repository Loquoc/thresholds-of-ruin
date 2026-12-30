#[path = "attachment_engine.rs"]
mod attachment_engine;
#[cfg(test)]
#[path = "capture_checkpoint_tests.rs"]
mod capture_checkpoint_tests;
#[path = "survival_diagnostics.rs"]
mod survival_diagnostics;
#[cfg(test)]
use crate::journal::Direction;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tor_protocol::*;
use tor_simulation::floor_activation::FloorActivationRecord;
use tor_simulation::unique_retrieval::RetrievalEntry;
use tor_simulation::{ActorId as SimActor, CandidateStep, Game};
use uuid::Uuid;

use crate::adapt;
use crate::journal::{
    Action, Command, JournalContent, JournalEntry, Position, WizardItem, WizardOperation,
    WizardResult,
};

pub(crate) const ARCHIVE_VERSION: u32 = 115;
#[path = "action_resolution.rs"]
mod action_resolution;
#[path = "advancement_query.rs"]
mod advancement_query;
#[path = "arena_evaluation.rs"]
pub mod arena_evaluation;
#[path = "checkpoint.rs"]
mod checkpoint;
#[path = "command_request.rs"]
mod command_request;
use action_resolution::ActionResolution;
#[cfg(test)]
#[path = "event_history_boundary_tests.rs"]
mod event_history_boundary_tests;
#[path = "floor_activation_audit.rs"]
mod floor_activation_audit;
#[cfg(test)]
#[path = "floor_activation_tests.rs"]
pub(crate) mod floor_activation_tests;
#[path = "input_basis_generation.rs"]
mod input_basis_generation;
#[path = "intention.rs"]
pub(crate) mod intention;
#[path = "outcome_activity.rs"]
mod outcome_activity;
#[cfg(feature = "rogue-loot-survey")]
#[path = "rogue_loot_survey.rs"]
mod rogue_loot_survey;
use input_basis_generation::InputGenerations;
#[cfg(test)]
#[path = "engine_reclaim_tests.rs"]
mod engine_reclaim_tests;
#[path = "intention_lifecycle.rs"]
mod intention_lifecycle;
#[cfg(test)]
#[path = "intention_tests.rs"]
mod intention_tests;
#[cfg(test)]
#[path = "interaction_tests.rs"]
mod interaction_tests;
#[cfg(test)]
#[path = "linked_hold_boundary_tests.rs"]
mod linked_hold_boundary_tests;
#[cfg(test)]
#[path = "map_memory_tests.rs"]
mod map_memory_tests;
#[cfg(test)]
#[path = "move_escape_admission_tests.rs"]
mod move_escape_admission_tests;
#[cfg(test)]
#[path = "package_invariant_tests.rs"]
mod package_invariant_tests;
#[cfg(test)]
#[path = "perception_persistence_tests.rs"]
mod perception_persistence_tests;
#[path = "projectile_choice_query.rs"]
mod projectile_choice_query;
#[cfg(test)]
#[path = "engine_region_count_tests.rs"]
mod region_count_tests;
pub(crate) use projectile_choice_query::PageBudget as ProjectileChoicePageBudget;
#[path = "wire_request.rs"]
mod wire_request;
pub(crate) use checkpoint::{Checkpoint, DiskCheckpoint};
const REWIND_BOUNDARIES: usize = 128;
const MAX_RETAINED_BOUNDARIES: usize = REWIND_BOUNDARIES * 2;
const RULESET: &str = crate::scenario_package::RULESET;

#[cfg(test)]
mod persisted_input_tests {
    use super::*;

    #[test]
    fn live_reads_prefer_later_flushed_snapshots_after_definition_cache_eviction() {
        for control in [
            "remove-artifact",
            "tamper-snapshot",
            "delete-before-first-read",
            "delete-known-snapshot",
        ] {
            let directory = tempfile::tempdir().unwrap();
            let source = directory.path().join("package");
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../scenarios/tests/streaming-corridor");
            crate::scenario_package::streaming_corridor(&root, &source, 32, 5).unwrap();
            crate::scenario_package::validate(&source).unwrap();
            let scenario = crate::scenario_package::load(&source, 5, None, false).unwrap();
            let save = directory.path().join("game.db");
            let mut engine = Engine::open(&save, scenario).unwrap();
            let db = rusqlite::Connection::open(&save).unwrap();
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM region_sources WHERE region=5",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
                0
            );
            for step in 0..20 {
                engine
                    .command(
                        "test",
                        "test",
                        ActorId(1),
                        &format!("walk-{step}"),
                        &engine.branch().clone(),
                        Command::Act {
                            expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                            action: Action::Move {
                                direction: Direction::East,
                            },
                        },
                    )
                    .unwrap();
            }
            engine.flush().unwrap();
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM region_sources WHERE region=5",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
                1
            );
            let package = engine.archive.scenario.package.as_ref().unwrap();
            // Reading a bounded run of distinct immutable definitions evicts5
            // without modifying geometry, queues, discoveries, or save rows.
            let evict = || {
                for region in 6..=32 {
                    package.region_def(region).unwrap();
                }
            };
            evict();
            if control == "remove-artifact" {
                std::fs::remove_dir_all(source.join(".compiled")).unwrap();
                assert_eq!(package.region_def(5).unwrap().name, "Hall 5");
            } else if control == "tamper-snapshot" {
                let text = crate::storage::read_source_for_test(&db, 5);
                let mut input: serde_json::Value = serde_json::from_str(&text).unwrap();
                input["region"]["name"] = serde_json::Value::String("tampered after flush".into());
                crate::storage::write_source_for_test(
                    &db,
                    5,
                    &serde_json::to_string(&input).unwrap(),
                );
                let error = package.region_def(5).unwrap_err();
                assert!(
                    error
                        .message
                        .contains("Compiled region input hash mismatch"),
                    "{error}"
                );
            } else {
                if control == "delete-known-snapshot" {
                    package.region_def(5).unwrap();
                    evict();
                }
                assert_eq!(
                    db.execute("DELETE FROM region_sources WHERE region=5", [])
                        .unwrap(),
                    1
                );
                let error = package.region_def(5).unwrap_err();
                assert!(
                    error
                        .message
                        .contains("save's compiled region 5 is missing"),
                    "{error}"
                );
            }
        }
    }
}

#[cfg(test)]
mod request_validation_tests {
    use super::*;

    #[test]
    fn receipts_and_authority_keep_their_precedence_over_stale_revisions() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let actor = ActorId(1);
        let receipt = Receipt {
            user: "test".into(),
            frontend: "test".into(),
            request_id: "accepted".into(),
            actor,
            branch: engine.branch().clone(),
            command: Command::Act {
                expected_boundary: engine.causal_boundary(actor).unwrap(),
                action: Action::Wait,
            },
        };
        let accepted = engine.apply_command(&receipt, None).unwrap();
        let state = engine.state(actor).unwrap();
        let mut profile = CommandProfile::default();
        let repeated = engine
            .apply_command_profiled(&receipt, None, Some(&mut profile))
            .unwrap();
        assert!(repeated.duplicate);
        assert_eq!(repeated.entry, accepted.entry);
        assert_eq!(profile.candidate_captures, 0);

        let mut conflict = receipt.clone();
        conflict.command = Command::Act {
            expected_boundary: 0,
            action: Action::Move {
                direction: Direction::East,
            },
        };
        let mut unauthorized = receipt.clone();
        unauthorized.request_id = "wizard".into();
        unauthorized.branch = BranchId("unavailable".into());
        unauthorized.command = Command::Wizard {
            display_basis: None,
            expected_boundary: 0,
            operation: WizardOperation::Teleport {
                actor,
                position: Position {
                    region: 1,
                    x: 1,
                    y: 1,
                    z: 0,
                },
            },
        };
        let mut malformed = receipt.clone();
        malformed.user.clear();
        let mut wrong_branch = receipt.clone();
        wrong_branch.request_id = "wrong-branch".into();
        wrong_branch.branch = BranchId("unavailable".into());
        for (receipt, code) in [
            (conflict, ErrorCode::RequestConflict),
            (unauthorized, ErrorCode::Unauthorized),
            (malformed, ErrorCode::InvalidRequest),
            (wrong_branch, ErrorCode::WrongBranch),
        ] {
            let failure = engine
                .apply_command_profiled(&receipt, None, Some(&mut profile))
                .unwrap_err();
            assert_eq!(failure.code, code);
            assert_eq!(profile.candidate_captures, 0);
            assert_eq!(engine.state(actor).unwrap(), state);
        }
    }

    #[test]
    fn stale_commands_are_rejected_before_candidate_capture() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        engine.enable_wizard().unwrap();
        let actor = ActorId(1);
        let before = engine.state(actor).unwrap();
        let expected_boundary = before.revision + 1;
        let commands = [
            Command::Act {
                expected_boundary,
                action: Action::Wait,
            },
            Command::Travel {
                display_basis: None,
                expected_boundary,
                destination: "unavailable".into(),
            },
            Command::RenamePlace {
                display_basis: None,
                expected_boundary,
                key: "unavailable".into(),
                name: "name".into(),
            },
            Command::Wizard {
                display_basis: None,
                expected_boundary,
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
        ];
        for (n, command) in commands.into_iter().enumerate() {
            let receipt = Receipt {
                user: "test".into(),
                frontend: "test".into(),
                request_id: format!("stale-{n}"),
                actor,
                branch: engine.branch().clone(),
                command,
            };
            let mut profile = CommandProfile::default();
            let failure = engine
                .apply_command_profiled(&receipt, None, Some(&mut profile))
                .unwrap_err();
            assert_eq!(failure.code, ErrorCode::StaleRevision);
            assert_eq!(
                profile.candidate_captures, 0,
                "stale command {n} copied candidate state"
            );
            assert_eq!(engine.state(actor).unwrap(), before);
        }
    }
}

#[cfg(test)]
mod observation_reuse_tests {
    use super::*;

    thread_local! {
        static READINESS_PROBE: std::cell::Cell<(usize, usize, usize)> = const { std::cell::Cell::new((0, 0, 0)) };
    }
    fn readiness_probe(name: &'static str, enter: bool) {
        READINESS_PROBE.with(|probe| {
            let (mut depth, mut views, mut scans) = probe.get();
            if name == "revision_view" {
                if enter {
                    depth += 1;
                    views += 1;
                } else {
                    depth -= 1;
                }
            } else if name == "scheduler" && enter && depth > 0 {
                scans += 1;
            }
            probe.set((depth, views, scans));
        });
    }

    #[test]
    fn remote_actor_boundaries_do_not_materialize_unrelated_observations() {
        // The small diagnostic constructor caps its built-in actor list at
        // eight. Reuse its validated locations across twenty distinct rooms.
        let mut scenario = Scenario::performance(42, 20, 5).unwrap();
        let local = scenario.actors.clone();
        scenario.actors = (1..=20)
            .flat_map(|region| {
                local.iter().cloned().map(move |mut actor| {
                    actor.position.region = region;
                    actor
                })
            })
            .collect();
        let mut engine = Engine::memory(scenario).unwrap();
        let actors = engine.actors();
        assert_eq!(actors.len(), 100);
        let before: Vec<_> = actors
            .iter()
            .map(|&actor| {
                (
                    actor,
                    engine.causal_boundary(actor).unwrap(),
                    engine.revision_view(actor).unwrap(),
                )
            })
            .collect();
        let count = tor_simulation::diagnostics::work_counts().observations;
        engine
            .command(
                "test",
                "test",
                ActorId(1),
                "change-driven-boundary",
                &engine.branch().clone(),
                Command::Act {
                    expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                    action: Action::Move {
                        direction: Direction::East,
                    },
                },
            )
            .unwrap();
        let materialized = tor_simulation::diagnostics::work_counts().observations - count;
        assert_ne!(
            Some(
                engine
                    .revision_view(ActorId(1))
                    .unwrap()
                    .observation
                    .location
            ),
            Some(before[0].2.observation.location)
        );
        for (actor, boundary, _old) in before {
            assert_matches_uncached(&engine, actor);
            assert_eq!(
                engine.causal_boundary(actor).unwrap(),
                boundary + 1,
                "private causal position records every successful action, not visual differences"
            );
        }
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(replayed.game, engine.game);
        assert_eq!(
            serde_json::to_value(&replayed.archive.records).unwrap(),
            serde_json::to_value(&engine.archive.records).unwrap()
        );
        assert!(
            materialized < actors.len() / 2,
            "one actor move must not materialize all unrelated actor views: {materialized}"
        );
    }

    #[test]
    fn action_projection_reuses_settled_readiness_without_revising_disclosure() {
        let mut engine = Engine::memory(Scenario::performance(42, 8, 8).unwrap()).unwrap();
        let actors = engine.actors();
        assert_eq!(actors.len(), 8);
        assert_eq!(engine.game.next_actor(), Some(SimActor(1)));
        for &actor in &actors {
            engine.state(actor).unwrap();
        }
        let before = engine.state(ActorId(1)).unwrap();
        READINESS_PROBE.set((0, 0, 0));
        let observer = tor_simulation::diagnostics::spans::observe(readiness_probe);
        let (_, profile) = engine
            .command_profiled(
                "test",
                "test",
                ActorId(1),
                "readiness-context",
                &engine.branch().clone(),
                Command::Act {
                    expected_boundary: engine.causal_boundary(ActorId(1)).unwrap(),
                    action: Action::Move {
                        direction: Direction::East,
                    },
                },
            )
            .unwrap();
        drop(observer);
        let (depth, views, scans) = READINESS_PROBE.get();
        assert_eq!(depth, 0);
        assert!(views < actors.len());
        assert!(profile.actors_observed < actors.len() * 2);
        assert_ne!(engine.state(ActorId(1)).unwrap(), before);
        assert_eq!(
            engine.game.next_actor(),
            Some(SimActor(2)),
            "stable ready-time/identity tie"
        );
        for actor in actors {
            assert_matches_uncached(&engine, actor);
            assert_eq!(
                engine.revision_view(actor).unwrap().ready,
                actor == ActorId(2)
            );
        }
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(replayed.game, engine.game);
        assert_eq!(
            serde_json::to_value(&replayed.archive.records).unwrap(),
            serde_json::to_value(&engine.archive.records).unwrap()
        );
        for actor in engine.actors() {
            assert_eq!(replayed.state(actor).unwrap(), engine.state(actor).unwrap());
        }
        assert_eq!(
            scans, 0,
            "the settled after-boundary readiness must not be rescanned per observer"
        );
    }

    fn assert_matches_uncached(engine: &Engine, actor: ActorId) {
        assert_eq!(
            engine.state(actor).unwrap(),
            engine.diagnostic_copy().state(actor).unwrap()
        );
        let before = tor_simulation::diagnostics::work_counts();
        engine.state(actor).unwrap();
        assert_eq!(
            tor_simulation::diagnostics::work_counts().observations,
            before.observations
        );
    }

    #[test]
    fn wizard_preloads_do_not_publish_views_from_before_mutation_or_rewind() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/streaming-corridor");
        let mut scenario = crate::scenario_package::load(&root, 5, None, false).unwrap();
        scenario.streaming = Some(crate::Streaming {
            active_radius: 0,
            load_radius: 0,
            release_every: 0,
        });
        let mut engine = Engine::memory(scenario).unwrap();
        let actor = ActorId(1);
        engine.enable_wizard().unwrap();
        let initial = engine.state(actor).unwrap().observation;
        for (step, operation) in [
            WizardOperation::Teleport {
                actor,
                position: Position {
                    region: 7,
                    x: 4,
                    y: 1,
                    z: 0,
                },
            },
            WizardOperation::Rewind { target: None },
        ]
        .into_iter()
        .enumerate()
        {
            engine
                .command(
                    "test",
                    "test",
                    actor,
                    &format!("wizard-{step}"),
                    &engine.branch().clone(),
                    Command::Wizard {
                        display_basis: None,
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        operation,
                    },
                )
                .unwrap();
            assert_matches_uncached(&engine, actor);
            if step == 0 {
                assert_ne!(engine.state(actor).unwrap().observation, initial);
            }
        }
        assert_eq!(engine.state(actor).unwrap().observation, initial);
    }

    #[test]
    fn streamed_move_views_survive_residency_changes_and_exact_replay() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/streaming-corridor");
        let mut scenario = crate::scenario_package::load(&root, 5, None, false).unwrap();
        scenario.streaming = Some(crate::Streaming {
            active_radius: 0,
            load_radius: 0,
            release_every: 0,
        });
        let mut engine = Engine::memory(scenario).unwrap();
        let actor = ActorId(1);
        let mut transitions = 0;
        for step in 0..40 {
            for observer in engine.actors() {
                engine.state(observer).unwrap();
            }
            engine
                .command(
                    "player",
                    "test",
                    actor,
                    &format!("step-{step}"),
                    &engine.branch().clone(),
                    Command::AdmitIntention {
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        action: Action::Move {
                            direction: Direction::East,
                        },
                    },
                )
                .unwrap();
            let mut profile = CommandProfile::default();
            let before = tor_simulation::diagnostics::work_counts();
            engine
                .execute_intention_profiled(None, Some(&mut profile), false)
                .unwrap()
                .unwrap();
            let after = tor_simulation::diagnostics::work_counts();
            transitions += profile.region_changes;
            assert!(
                after.observations - before.observations
                    <= engine.actors().len() * (1 + profile.region_changes),
                "residency comparison repeated a pre-transition observation: {profile:?}"
            );
            let retained = engine.observations.snapshot();
            let missing = engine
                .actors()
                .iter()
                .filter(|actor| !retained.contains_key(actor))
                .count();
            let before_read = tor_simulation::diagnostics::work_counts();
            let states: Vec<_> = engine
                .actors()
                .into_iter()
                .map(|observer| (observer, engine.state(observer).unwrap()))
                .collect();
            assert_eq!(
                tor_simulation::diagnostics::work_counts().observations,
                before_read.observations + missing,
                "reuse retained residency views; build each deferred view once at step {step}"
            );
            let after_read = tor_simulation::diagnostics::work_counts();
            for (observer, state) in states {
                assert_eq!(engine.state(observer).unwrap(), state);
            }
            assert_eq!(
                tor_simulation::diagnostics::work_counts().observations,
                after_read.observations
            );
        }
        assert!(transitions > 0);
        let expected = engine.state(actor).unwrap();
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(replayed.game, engine.game);
        assert_eq!(
            serde_json::to_value(&replayed.archive.records).unwrap(),
            serde_json::to_value(&engine.archive.records).unwrap()
        );
        assert_eq!(replayed.state(actor).unwrap(), expected);
    }

    /// Walking along the corridor loads each region as the player needs it,
    /// but releases regions out of sight only on commands whose clock
    /// crosses a multiple of the release period. Replay makes the same
    /// transitions.
    #[test]
    fn regions_out_of_sight_are_released_only_on_the_streaming_schedule() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/streaming-corridor");
        let mut scenario = crate::scenario_package::load(&root, 5, None, false).unwrap();
        let every = crate::regions::RELEASE_EVERY;
        scenario.streaming = Some(crate::Streaming {
            active_radius: 0,
            load_radius: 0,
            release_every: every,
        });
        let mut engine = Engine::memory(scenario).unwrap();
        let actor = ActorId(1);
        let (mut grew, mut released) = (0, 0);
        for step in 0..40 {
            let before = engine.game.current_regions();
            let tick = engine.game.tick();
            engine
                .command(
                    "player",
                    "test",
                    actor,
                    &format!("step-{step}"),
                    &engine.branch().clone(),
                    Command::AdmitIntention {
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        action: Action::Move {
                            direction: Direction::East,
                        },
                    },
                )
                .unwrap();
            engine
                .execute_intention_profiled(None, None, false)
                .unwrap()
                .unwrap();
            let after = engine.game.current_regions();
            let crossed = tick / every != engine.game.tick() / every;
            let kept = before.loaded.is_subset(&after.loaded)
                && before.active.iter().all(|r| after.active.contains(r));
            assert!(
                crossed || kept,
                "step {step} released a region between scheduled releases"
            );
            grew += usize::from(!after.loaded.is_subset(&before.loaded));
            released += usize::from(!kept);
        }
        assert!(grew > 0, "walking east loaded new regions");
        assert!(released > 0, "a scheduled release let regions behind go");
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(replayed.game, engine.game);
    }

    /// A command that grows residency between scheduled releases keeps every
    /// resident region, as one that needs nothing does: walking a long
    /// corridor out and back at the default radii only ever adds regions.
    /// Under a schedule that never comes due, nothing is released at all.
    #[test]
    fn growing_between_scheduled_releases_keeps_every_resident_region() {
        let directory = tempfile::tempdir().unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../scenarios/tests/streaming-corridor");
        let mut scenario =
            crate::scenario_package::streaming_corridor(&root, directory.path(), 16, 5).unwrap();
        scenario.streaming = Some(crate::Streaming {
            release_every: u64::MAX,
            ..crate::Streaming::default()
        });
        let mut engine = Engine::memory(scenario).unwrap();
        let actor = ActorId(1);
        let mut grew = 0;
        for (leg, direction) in [Direction::East, Direction::West].into_iter().enumerate() {
            for step in 0..70 {
                while let Some(ai) = engine.next_actor().filter(|id| engine.is_ai(*id)) {
                    engine.advance_ai_profiled(ai).unwrap();
                }
                let before = engine.game.current_regions();
                engine
                    .command(
                        "player",
                        "test",
                        actor,
                        &format!("step-{leg}-{step}"),
                        &engine.branch().clone(),
                        Command::Act {
                            expected_boundary: engine.causal_boundary(actor).unwrap(),
                            action: Action::Move { direction },
                        },
                    )
                    .unwrap();
                let after = engine.game.current_regions();
                assert!(
                    before.loaded.is_subset(&after.loaded)
                        && before.active.is_subset(&after.active),
                    "step {leg}-{step} released a region with no release due: \
                     {before:?} -> {after:?}"
                );
                grew += usize::from(after.loaded != before.loaded);
            }
        }
        assert!(grew > 1, "the walk loaded regions ahead");
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(replayed.game, engine.game);
    }

    #[test]
    fn wizard_mutation_rewind_notes_and_seeded_fixtures_never_retain_stale_views() {
        let actor = ActorId(1);
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        engine.enable_wizard().unwrap();
        assert_matches_uncached(&engine, actor);
        let branch = engine.branch().clone();
        engine
            .command(
                "test",
                "test",
                actor,
                "teleport",
                &branch,
                Command::Wizard {
                    display_basis: None,
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    operation: WizardOperation::Teleport {
                        actor,
                        position: Position {
                            region: 2,
                            x: 1,
                            y: 1,
                            z: 0,
                        },
                    },
                },
            )
            .unwrap();
        assert_matches_uncached(&engine, actor);
        engine
            .command(
                "test",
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
        assert_matches_uncached(&engine, actor);
        let state = engine.state(actor).unwrap();
        let snapshot = SnapshotId("test-note".into());
        let receipt = Receipt {
            user: "test".into(),
            frontend: "test".into(),
            actor,
            request_id: "note".into(),
            branch: engine.branch().clone(),
            command: Command::Annotate {
                attachments: Vec::new(),
                anchor: Anchor::State {
                    snapshot: snapshot.clone(),
                },
                text: "private note".into(),
                source: ClientSource::User,
                audience: Audience::Private,
                category: AnnotationCategory::Note,
            },
        };
        let anchor = crate::journal::RecordedAnchor::State {
            snapshot,
            boundary: engine.presentation_boundary().entry().cloned(),
        };
        engine.command_with_annotation(&receipt, anchor).unwrap();
        assert_eq!(engine.state(actor).unwrap(), state);
        assert_matches_uncached(&engine, actor);
        engine.seed_profile_history(3).unwrap();
        assert_matches_uncached(&engine, actor);
    }

    #[test]
    fn repeated_reads_reuse_the_boundary_and_committed_actions_replace_it() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let actor = ActorId(1);
        let initial = engine.state(actor).unwrap();
        let before = tor_simulation::diagnostics::work_counts();
        assert_eq!(engine.state(actor).unwrap(), initial);
        assert_eq!(
            tor_simulation::diagnostics::work_counts().observations,
            before.observations
        );
        engine
            .command(
                "test",
                "test",
                actor,
                "move",
                &engine.branch().clone(),
                Command::Act {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::Move {
                        direction: Direction::East,
                    },
                },
            )
            .unwrap();
        let missing = usize::from(!engine.observations.snapshot().contains_key(&actor));
        let before = tor_simulation::diagnostics::work_counts();
        let moved = engine.state(actor).unwrap();
        assert_ne!(moved, initial);
        assert_eq!(engine.state(actor).unwrap(), moved);
        assert_eq!(
            tor_simulation::diagnostics::work_counts().observations,
            before.observations + missing,
            "reuse a retained post-action view or materialize its deferred replacement once"
        );
        engine
            .command(
                "test",
                "test",
                actor,
                "wait",
                &engine.branch().clone(),
                Command::Act {
                    expected_boundary: engine.causal_boundary(actor).unwrap(),
                    action: Action::Wait,
                },
            )
            .unwrap();
        let waited = engine.state(actor).unwrap();
        assert!(waited.observation.tick > moved.observation.tick);
        assert_eq!(engine.state(actor).unwrap(), waited);
    }
}

#[cfg(test)]
mod seed_equivalence_tests {
    use super::*;
    #[test]
    fn seeded_waits_preserve_game_navigation_scheduler_and_every_retained_boundary() {
        for actors in [1, 8] {
            let mut seeded = Engine::memory(Scenario::performance(42, 8, actors).unwrap()).unwrap();
            let mut normal = seeded.diagnostic_copy();
            seeded.seed_profile_history(3).unwrap();
            seeded.seed_profile_history(129).unwrap();
            for index in 0..132 {
                let actor = ActorId(normal.game.next_actor().unwrap().0);
                normal
                    .command(
                        "bench",
                        "headless",
                        actor,
                        &format!("seed-{index}"),
                        &normal.branch().clone(),
                        Command::Act {
                            expected_boundary: normal.causal_boundary(actor).unwrap(),
                            action: Action::Wait,
                        },
                    )
                    .unwrap();
            }
            assert_eq!(seeded.game, normal.game);
            assert_eq!(seeded.game, normal.game);
            assert_eq!(seeded.boundaries.len(), normal.boundaries.len());
            for (a, b) in seeded.boundaries.iter().zip(&normal.boundaries) {
                assert_eq!(a.game, b.game);
                assert_eq!(a.game, b.game);
            }
            for (a, b) in seeded.archive.records.iter().zip(&normal.archive.records) {
                assert_eq!(a.receipt, b.receipt);
                assert_eq!(a.entry.content, b.entry.content);
                assert_eq!(a.entry.tick, b.entry.tick);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// Only deterministic simulation refusals before publication may retire an admission.
    rollback_error: Option<tor_simulation::GameError>,
    pub code: ErrorCode,
    pub message: String,
}

impl Failure {
    pub(crate) fn action_requirement(requirement: tor_simulation::ActionRequirement) -> Self {
        use tor_simulation::ActionRequirement;
        let message = match requirement {
            ActionRequirement::WieldLauncher => "Wield a compatible launcher before using Launch.",
            ActionRequirement::CompatibleAmmunition => {
                "Choose available, compatible ammunition before firing."
            }
        };
        Self::new(ErrorCode::InvalidAction, message)
    }

    /// Only simulation errors that already account for the owner's knowledge
    /// are safe to explain through a player-facing refusal.
    pub(crate) fn disclosed_action_refusal(error: tor_simulation::GameError) -> Option<Self> {
        match error {
            tor_simulation::GameError::ActionRequirement(requirement) => {
                Some(Self::action_requirement(requirement))
            }
            tor_simulation::GameError::InsufficientGrip => Some(Self::new(
                ErrorCode::InvalidAction,
                "You do not have enough free grip capacity to equip this weapon. Unequip another held item to free a grip.",
            )),
            _ => None,
        }
    }

    pub(crate) fn batch_transfer_refusal(error: tor_simulation::GameError) -> Option<Self> {
        crate::journal::RecordedRefusal::for_transfer_error(error)
            .map(|detail| Self::new(ErrorCode::InvalidAction, &detail.player_message()))
    }

    pub(crate) fn simulation_failure(error: tor_simulation::GameError) -> Option<Self> {
        if matches!(error, tor_simulation::GameError::PopulationCapacity(_)) {
            return Some(Self::new(
                ErrorCode::ResourceLimit,
                "Floor entry exceeds current simulation capacity; no movement or population was committed",
            ));
        }
        use tor_simulation::creatures::{BuildError, CreatureStateError};
        use tor_simulation::GameError;
        let capacity = matches!(
            error,
            GameError::IdentityExhausted
                | GameError::Build(
                    BuildError::Arithmetic | BuildError::Allocation | BuildError::TooManyHitDice
                )
                | GameError::Creature(
                    CreatureStateError::BuildEpochExhausted
                        | CreatureStateError::Build(
                            BuildError::Arithmetic
                                | BuildError::Allocation
                                | BuildError::TooManyHitDice
                        )
                        | CreatureStateError::Growth(
                            tor_simulation::earned_growth::GrowthError::Arithmetic
                        )
                )
                | GameError::Growth(
                    CreatureStateError::BuildEpochExhausted
                        | CreatureStateError::Build(
                            BuildError::Arithmetic
                                | BuildError::Allocation
                                | BuildError::TooManyHitDice
                        )
                        | CreatureStateError::Growth(
                            tor_simulation::earned_growth::GrowthError::Arithmetic
                        )
                )
        );
        if capacity {
            return Some(Self::new(
                ErrorCode::ResourceLimit,
                "Simulation resource capacity exhausted",
            ));
        }
        matches!(error, GameError::Growth(_)).then(|| Self::rejected_candidate(error))
    }

    fn rejected_candidate(error: tor_simulation::GameError) -> Self {
        Self {
            rollback_error: Some(error),
            ..Self::new(
                ErrorCode::InvalidAction,
                "Simulation state could not be updated; no changes were committed",
            )
        }
    }

    /// Region settlement may reject an otherwise successful action before publication.
    /// Keep simulation evidence distinct from a failed region read or journal write.
    pub(crate) fn region_rule_failure(error: tor_simulation::GameError) -> Self {
        if error
            == tor_simulation::GameError::Rule(tor_simulation::abilities::RuleError::InvalidPlan)
        {
            return Self::rejected_candidate(error);
        }
        Self::simulation_failure(error).unwrap_or_else(|| {
            Self::new(
                ErrorCode::InvalidAction,
                "The game could not complete the region transition",
            )
        })
    }

    pub(crate) fn new(code: ErrorCode, message: &str) -> Self {
        Self {
            rollback_error: None,
            code,
            message: message.into(),
        }
    }
}
impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.message)
    }
}
impl std::error::Error for Failure {}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorSetup {
    pub position: Position,
    pub turn_ticks: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub seed: u64,
    pub actors: Vec<ActorSetup>,
    pub regions: u64,
    pub workload_version: Option<u32>,
    pub package: Option<Arc<crate::scenario_package::Package>>,
    /// Region streaming for package games; `None` keeps every region
    /// active, as diagnostic fixtures do.
    pub streaming: Option<crate::regions::Streaming>,
}

impl Scenario {
    pub(crate) fn ruleset_hash(&self) -> String {
        self.package.as_ref().map_or_else(
            || {
                crate::scenario_package::source_digest(include_str!(
                    "../../simulation/data/default-ruleset.toml"
                ))
            },
            |package| package.certificate.ruleset_hash.clone(),
        )
    }
    pub(crate) fn content(&self) -> Result<Arc<tor_simulation::creatures::Content>, Failure> {
        match &self.package {
            Some(package) => package.content(),
            None => diagnostic_content(),
        }
    }
    pub fn two_room(seed: u64) -> Self {
        Self {
            seed,
            actors: vec![ActorSetup {
                position: Position {
                    region: 1,
                    x: 1,
                    y: 1,
                    z: 0,
                },
                turn_ticks: 100,
            }],
            regions: 2,
            workload_version: None,
            package: None,
            streaming: None,
        }
    }

    pub fn performance(seed: u64, regions: u64, actors: usize) -> Result<Self, Failure> {
        if !(1..=256).contains(&regions) || !(1..=8).contains(&actors) {
            return Err(invalid_archive());
        }
        let fixture = crate::performance_fixture::specification();
        Ok(Self {
            seed,
            regions,
            workload_version: Some(fixture.version),
            package: None,
            streaming: None,
            actors: fixture
                .geometry
                .actors
                .into_iter()
                .take(actors)
                .map(|[x, y, z]| ActorSetup {
                    position: Position { region: 1, x, y, z },
                    turn_ticks: 100,
                })
                .collect(),
        })
    }
}

pub(crate) fn diagnostic_content() -> Result<Arc<tor_simulation::creatures::Content>, Failure> {
    let document = toml::from_str(include_str!("../../simulation/data/default-ruleset.toml"))
        .map_err(|_| invalid_archive())?;
    let rules =
        tor_simulation::rules::Ruleset::validate(document).map_err(|_| invalid_archive())?;
    tor_simulation::creatures::Content::new(rules, Default::default())
        .map_err(|_| invalid_archive())
}

fn scenario_game(scenario: &Scenario) -> Result<Game, Failure> {
    let content = scenario.content()?;
    if scenario.regions <= 2 {
        return Ok(Game::two_room_in_stone(scenario.seed, content));
    }
    let rooms = (1..=scenario.regions)
        .map(|id| tor_world::Region {
            id: tor_world::RegionId(id),
            name: format!("Region {id}"),
            bounds: tor_world::Extent::new(17, 17, 2).expect("valid benchmark extent"),
        })
        .collect();
    let mut world = tor_world::World::new(rooms, vec![]).expect("valid benchmark world");
    for id in 1..scenario.regions {
        for z in 0..2 {
            let from = tor_world::Location {
                region: tor_world::RegionId(id),
                position: tor_world::Position { x: 16, y: 8, z },
            };
            let to = tor_world::Location {
                region: tor_world::RegionId(id + 1),
                position: tor_world::Position { x: 0, y: 8, z },
            };
            world
                .connect(
                    tor_world::Passage {
                        from,
                        direction: tor_world::Direction::East,
                        to,
                    },
                    0,
                )
                .expect("valid benchmark passage");
            world
                .connect(
                    tor_world::Passage {
                        from: to,
                        direction: tor_world::Direction::West,
                        to: from,
                    },
                    0,
                )
                .expect("valid benchmark passage");
        }
    }
    for id in 1..=scenario.regions {
        for z in 0..2 {
            for (x, y) in [(4, 4), (4, 12), (12, 4), (12, 12)] {
                world
                    .set_wall(
                        tor_world::Location {
                            region: tor_world::RegionId(id),
                            position: tor_world::Position { x, y, z },
                        },
                        true,
                    )
                    .expect("valid benchmark wall");
            }
        }
    }
    Ok(Game::new(world, scenario.seed, content))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Receipt {
    pub(crate) user: String,
    pub(crate) frontend: String,
    pub(crate) request_id: String,
    #[serde(with = "crate::storage::schema::ActorId")]
    pub(crate) actor: ActorId,
    #[serde(with = "crate::storage::schema::BranchId")]
    pub(crate) branch: BranchId,
    pub(crate) command: Command,
}

/// Small independent evidence survives expiration of a branch's snapshots.
/// It carries counters and the bound ordinary ID, never another location store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RetrievalBoundaryState {
    pub(crate) initialized: bool,
    pub(crate) item: Option<tor_simulation::ItemId>,
    pub(crate) entry_count: u64,
    pub(crate) placement_count: u64,
}

impl<'de> Deserialize<'de> for RetrievalBoundaryState {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            initialized: bool,
            #[serde(deserialize_with = "required_retrieval_item")]
            item: Option<tor_simulation::ItemId>,
            entry_count: u64,
            placement_count: u64,
        }
        let fields: Fields = crate::storage::schema::named_map(d)?;
        Ok(Self {
            initialized: fields.initialized,
            item: fields.item,
            entry_count: fields.entry_count,
            placement_count: fields.placement_count,
        })
    }
}

/// The one bounded receipt fold used by live admission and historical audit.
/// Locations remain the ordinary item store's authority. This only corroborates
/// this transaction's identity/counter changes, never scans retained history.
fn fold_retrieval_entries(
    mut state: Option<RetrievalBoundaryState>,
    entries: &[RetrievalEntry],
) -> Result<Option<RetrievalBoundaryState>, Failure> {
    use tor_simulation::unique_retrieval::RetrievalResult;
    if entries.len() > tor_simulation::unique_retrieval::MAX_RETRIEVAL_ENTRIES {
        return Err(invalid_archive());
    }
    let Some(summary) = &mut state else {
        return if entries.is_empty() {
            Ok(None)
        } else {
            Err(invalid_archive())
        };
    };
    if !summary.initialized
        || summary.placement_count > summary.entry_count
        || match summary.item {
            None => summary.entry_count != 0 || summary.placement_count != 0,
            Some(item) => item.0 == 0 || summary.entry_count == 0 || summary.placement_count == 0,
        }
    {
        return Err(invalid_archive());
    }
    for entry in entries {
        let ordinal = summary
            .entry_count
            .checked_add(1)
            .ok_or_else(invalid_archive)?;
        if entry.ordinal != ordinal {
            return Err(invalid_archive());
        }
        match entry.result {
            RetrievalResult::Created {
                item, placement, ..
            } => {
                if summary.item.is_some() || item.0 == 0 || ordinal != 1 || placement != 1 {
                    return Err(invalid_archive());
                }
                summary.item = Some(item);
                summary.placement_count = 1;
            }
            RetrievalResult::Relocated {
                item, placement, ..
            } => {
                if summary.item != Some(item)
                    || summary.placement_count.checked_add(1) != Some(placement)
                {
                    return Err(invalid_archive());
                }
                summary.placement_count = placement;
            }
            RetrievalResult::AlreadyCarried { item } => {
                if summary.item != Some(item) {
                    return Err(invalid_archive());
                }
            }
        }
        summary.entry_count = ordinal;
    }
    Ok(state)
}

impl RetrievalBoundaryState {
    fn capture(game: &Game) -> Option<Self> {
        game.unique_retrieval_state().map(|state| Self {
            initialized: state.initialized,
            item: state.item,
            entry_count: state.entry_count,
            placement_count: state.placement_count,
        })
    }
}

fn required_retrieval_item<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<tor_simulation::ItemId>, D::Error> {
    Option::<tor_simulation::ItemId>::deserialize(d)
}

/// The action's relation to the item, independent of its appearance and
/// of any current targeting handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum ItemPresentationKind {
    Operand,
    Landing { quantity: u64 },
}

pub(crate) struct CommittedItemView {
    pub(crate) kind: ItemPresentationKind,
    pub(crate) label: OutcomeName,
    pub(crate) narration: Vec<String>,
}

/// Archive-owned operand presentation. Its role gate is independent of the
/// viewer's current knowledge and of the public action row's history scope.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecordedItemPresentation {
    kind: ItemPresentationKind,
    text: String,
    fallback: OutcomeNameFallback,
    knowledge: Option<ItemKnowledge>,
    last_known_charges: Option<u16>,
}

impl RecordedItemPresentation {
    fn new(kind: ItemPresentationKind, label: OutcomeName) -> Self {
        Self {
            kind,
            text: label.text,
            fallback: label.fallback,
            knowledge: label.knowledge,
            last_known_charges: label.last_known_charges,
        }
    }

    fn disclose(&self, character_knowledge: bool) -> OutcomeName {
        let mut label = OutcomeName {
            text: self.text.clone(),
            fallback: self.fallback,
            knowledge: self.knowledge,
            last_known_charges: self.last_known_charges,
        };
        if !character_knowledge {
            label.clear_private_facts();
        }
        label
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    /// Save-owned binary payload; stored outside journal JSON in the same transaction.
    #[serde(skip)]
    pub(crate) attachment: Option<Arc<[u8]>>,
    /// Required private transaction clocks; wizard public ticks describe results.
    pub(crate) before_tick: u64,
    pub(crate) after_tick: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) retrieval_before: Option<RetrievalBoundaryState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) retrieval_after: Option<RetrievalBoundaryState>,
    pub(crate) entry: JournalEntry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) item_presentation: Option<RecordedItemPresentation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) receipt: Option<Receipt>,
    /// Private binding between the original input and admitted work (omitted when unchanged).
    #[serde(default, skip_serializing_if = "ActionResolution::is_unchanged")]
    pub(crate) action_resolution: ActionResolution,
    /// Exact new ledger entries, private to persistence and replay.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) activations: Vec<FloorActivationRecord>,
    /// Latest owning transaction only; omitted when empty.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "read_retrieval_entries"
    )]
    pub(crate) retrievals: Vec<RetrievalEntry>,
    /// Script handler calls, rejections and messages this transaction made.
    /// Replay recomputes them and requires exact equality.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) hooks: Option<tor_simulation::scripting::ScriptReport>,
}

const _: () = assert!(
    tor_simulation::scripting::MAX_GAMEPLAY_NARRATION_LINES
        == tor_protocol::MAX_HISTORY_NARRATION_LINES
);

impl Record {
    /// Built-in, event-time lines only. Script tutorials don't change anyone's
    /// history scope, and literal wording is validated identically at look-up.
    pub(crate) fn historic_cues(&self) -> impl Iterator<Item = (ActorId, &str)> {
        self.historic_cues_with_item_details(false)
    }

    fn historic_cues_with_item_details(
        &self,
        read_private_items: bool,
    ) -> impl Iterator<Item = (ActorId, &str)> {
        use tor_simulation::scripting::{Audience, MessageSegment};
        self.hooks
            .iter()
            .flat_map(|report| &report.gameplay_narration)
            .filter_map(move |cue| match (cue.audience, cue.segments.as_slice()) {
                (Audience::Actor(actor), [MessageSegment::Text(line)])
                    if tor_protocol::valid_history_narration_line(line) =>
                {
                    Some((
                        ActorId(actor.0),
                        private_item_line(cue, read_private_items).unwrap_or(line),
                    ))
                }
                _ => None,
            })
    }

    pub(crate) fn committed_action_feedback(
        &self,
    ) -> impl Iterator<Item = &tor_simulation::scripting::CommittedActionFeedback> {
        self.hooks
            .iter()
            .flat_map(|report| &report.committed_action_feedback)
    }

    fn narration_for_actor(&self, actor: ActorId, player: bool) -> Vec<String> {
        self.historic_cues_with_item_details(player)
            .filter(|(recipient, _)| *recipient == actor)
            .take(tor_protocol::MAX_HISTORY_NARRATION_LINES)
            .map(|(_, line)| line.to_owned())
            .collect()
    }

    fn add_recorded_item_line(
        narration: &mut Vec<String>,
        event: &tor_protocol::Event,
        kind: ItemPresentationKind,
        label: &OutcomeName,
    ) {
        if narration.len() == tor_protocol::MAX_HISTORY_NARRATION_LINES {
            return;
        }
        if let Some(line) = crate::adapt::recorded_item_line(event, kind, label) {
            narration.insert(0, line);
        }
    }

    /// A failed intention can add literal narration without making its
    /// internal scheduler entry visible as a player action.
    pub(crate) fn accepts_extra_history_cue_for(&self, actor: ActorId) -> bool {
        self.entry.audience == Audience::Actor
            && (self.entry.actor != actor
                || matches!(
                    self.entry.content,
                    JournalContent::IntentionFailed { .. }
                        | JournalContent::IntentionContinuationFailed { .. }
                ))
    }

    fn extra_history_cue_visible_to(&self, actor: ActorId) -> bool {
        self.accepts_extra_history_cue_for(actor)
            && self
                .historic_cues()
                .any(|(recipient, _)| recipient == actor)
    }
}

/// The alternate never changes which actor, event, or cursor is visible.
fn private_item_line(
    cue: &tor_simulation::scripting::ScriptMessage,
    read_private_items: bool,
) -> Option<&str> {
    read_private_items
        .then_some(cue.private_item_detail.as_deref())
        .flatten()
        .filter(|line| tor_protocol::valid_history_narration_line(line))
}

fn describe_action_interruption(
    reason: &tor_simulation::scripting::ActionInterruptionReason,
) -> String {
    use tor_simulation::scripting::ActionInterruptionReason::*;
    match reason {
        DoorAlreadyOpen => "The door is already open.",
        DoorAlreadyClosed => "The door is already closed.",
        MeleeOutOfReach { target_name } => {
            if let Some(name) = target_name {
                let line = format!("The {name} is out of reach before you strike.");
                if tor_protocol::valid_history_narration_line(&line) {
                    return line;
                }
            }
            "Your target is out of reach before you strike."
        }
        MutualSightUnavailable => "The ability couldn't complete: you and your target need to see each other from within range.",
    }
    .to_owned()
}

/// The user-message facts `report` shows to an attachment for `actor`. Messages
/// outside the protocol's vocabulary or bounds are never delivered; the
/// simulation already rejects them, so this only guards the wire contract.
fn user_message_facts(
    game: &Game,
    report: &tor_simulation::scripting::ScriptReport,
    actor: ActorId,
    read_character_private: bool,
) -> Vec<tor_protocol::OutcomeFact> {
    use tor_protocol::{OutcomeFact, UserMessageSegment, UserMessageStyle};
    use tor_simulation::scripting::{CommittedActionFeedback, MessageStyle};
    let public = report
        .messages
        .iter()
        .chain(&report.gameplay_narration)
        .filter(|message| game.hears_script_message(message, SimActor(actor.0)))
        .filter_map(|message| {
            let style = match message.style {
                MessageStyle::Tutorial => UserMessageStyle::Tutorial,
                MessageStyle::Hint => UserMessageStyle::Hint,
                MessageStyle::Narration => UserMessageStyle::Narration,
            };
            let generic = adapt::message_segments(&message.segments)?;
            let segments = private_item_line(message, read_character_private)
                .map(|line| vec![UserMessageSegment::Text(line.to_owned())])
                .unwrap_or(generic);
            Some(OutcomeFact::UserMessage { style, segments })
        });
    let private = report.committed_action_feedback.iter().filter_map(|fact| {
        match fact {
            CommittedActionFeedback::Interrupted {
                actor: recipient,
                reason,
                ..
            } if read_character_private && recipient.0 == actor.0 => {
                Some(OutcomeFact::UserMessage {
                    style: UserMessageStyle::Narration,
                    segments: vec![UserMessageSegment::Text(describe_action_interruption(
                        reason,
                    ))],
                })
            }
            // Strike facts already have a separately scoped live combat event.
            _ => None,
        }
    });
    public.chain(private).collect()
}

impl Engine {
    /// How the command that made `candidate` may change residency: regions
    /// out of sight are released only on the streaming schedule. See
    /// [`crate::regions::Streaming::release_every`].
    fn residency_for(&self, candidate: &Candidate) -> crate::regions::Residency {
        self.regions
            .as_ref()
            .map_or(crate::regions::Residency::Release, |regions| {
                regions.residency_for(self.game.tick(), candidate.game.tick())
            })
    }
}

impl Engine {
    /// Durable command guidance uses the same recipient scope in live updates
    /// and History. Ordinary successful actions need no archive lookup.
    pub(crate) fn committed_refusal(
        &self,
        result: &CommandResult,
        user: &str,
    ) -> Option<crate::journal::RecordedRefusal> {
        let JournalContent::IntentionFailed {
            refusal: Some(detail),
            ..
        } = result.entry.content
        else {
            return None;
        };
        let position = self.history_index.find(&result.entry.id)?;
        let viewer = crate::history_index::Viewer {
            actor: result.entry.actor,
            user,
            player: true,
        };
        self.history_index
            .recorded_refusal_visible_to(viewer, &result.entry.branch, position)
            .then_some(detail)
    }

    /// Script messages the committed transaction `result` shows `actor`.
    pub(crate) fn transaction_user_messages(
        &self,
        result: &CommandResult,
        actor: ActorId,
        read_character_private: bool,
    ) -> Vec<tor_protocol::OutcomeFact> {
        self.history_index
            .find(&result.entry.id)
            .and_then(|index| self.archive.records.get(index))
            .filter(|record| record.entry.id == result.entry.id)
            .and_then(|record| record.hooks.as_ref())
            .map_or_else(Vec::new, |report| {
                user_message_facts(&self.game, report, actor, read_character_private)
            })
    }

    /// Script messages from the run's start, for a game nobody has acted in.
    pub(crate) fn opening_user_messages(&self, actor: ActorId) -> Vec<tor_protocol::OutcomeFact> {
        match (&self.archive.initial_hooks, self.archive.records.is_empty()) {
            (Some(report), true) => user_message_facts(&self.game, report, actor, false),
            _ => Vec::new(),
        }
    }
}

/// A transaction's script report, absent when scripts did nothing.
pub(crate) fn hook_record(
    report: tor_simulation::scripting::ScriptReport,
) -> Option<tor_simulation::scripting::ScriptReport> {
    (!report.is_empty()).then_some(report)
}

fn read_retrieval_entries<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<RetrievalEntry>, D::Error> {
    struct Entries;
    impl<'de> serde::de::Visitor<'de> for Entries {
        type Value = Vec<RetrievalEntry>;
        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a bounded retrieval entry batch")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut sequence: A,
        ) -> Result<Self::Value, A::Error> {
            use serde::de::Error;
            let limit = tor_simulation::unique_retrieval::MAX_RETRIEVAL_ENTRIES;
            if sequence.size_hint().is_some_and(|size| size > limit) {
                return Err(A::Error::custom("retrieval entry batch exceeds limit"));
            }
            let mut entries = Vec::new();
            while let Some(entry) = sequence.next_element()? {
                if entries.len() == limit {
                    return Err(A::Error::custom("retrieval entry batch exceeds limit"));
                }
                entries.push(entry);
            }
            Ok(entries)
        }
    }
    deserializer.deserialize_seq(Entries)
}

impl Record {
    pub(crate) fn named_spawn_receipt_matches(&self, operation: &WizardOperation) -> bool {
        self.receipt.as_ref().is_some_and(|receipt| {
            matches!(&receipt.command,
                Command::Wizard { operation: requested, .. } if requested == operation)
        })
    }

    pub(crate) fn change_source(&self) -> Option<(&EntryId, tor_simulation::IntentionId)> {
        if let JournalContent::IntentionChanged {
            admission,
            intention,
            ..
        } = &self.entry.content
        {
            Some((admission, *intention))
        } else {
            None
        }
    }

    pub(crate) fn valid_change(&self, admitted: &Record) -> bool {
        use crate::journal::IntentionChange;
        let JournalContent::IntentionChanged {
            admission,
            intention,
            change,
        } = &self.entry.content
        else {
            return false;
        };
        let native_travel = matches!(admitted.entry.content,
            JournalContent::TravelIntentionAdmitted { intention: id, .. } if id == *intention);
        if admission != &admitted.entry.id
            || self.entry.actor != admitted.entry.actor
            || !(native_travel
                || matches!(admitted.entry.content, JournalContent::IntentionAdmitted { intention: id, .. } if id == *intention))
        {
            return false;
        }
        match &self.receipt {
            None => {
                *change
                    == if native_travel {
                        IntentionChange::Cancelled
                    } else {
                        IntentionChange::Suspended
                    }
                    && self.entry.audience == Audience::Actor
                    && self.entry.author
                        == Author::Backend {
                            component: "scheduler".into(),
                        }
            }
            Some(receipt) => {
                !native_travel
                    && receipt.actor == self.entry.actor
                    && receipt.branch == self.entry.branch
                    && self.entry.author
                        == Author::User {
                            user: receipt.user.clone(),
                        }
                    && self.entry.audience == Audience::Private
                    && match (&receipt.command, change) {
                        (
                            Command::ResumeIntention {
                                admission: requested,
                                ..
                            },
                            IntentionChange::Resumed,
                        )
                        | (
                            Command::CancelIntention {
                                admission: requested,
                                step: None,
                                ..
                            },
                            IntentionChange::Cancelled,
                        ) => requested == admission,
                        (
                            Command::CancelIntention {
                                admission: requested,
                                step: Some(step),
                                ..
                            },
                            IntentionChange::Escaped { direction },
                        ) => requested == admission && step == direction,
                        _ => false,
                    }
            }
        }
    }
    pub(crate) fn resolution(&self) -> Option<(&EntryId, tor_simulation::IntentionId)> {
        match &self.entry.content {
            JournalContent::IntentionStarted {
                admission,
                intention,
                ..
            }
            | JournalContent::IntentionFailed {
                admission,
                intention,
                ..
            }
            | JournalContent::IntentionContinued {
                admission,
                intention,
                ..
            }
            | JournalContent::IntentionContinuationFailed {
                admission,
                intention,
                ..
            } => Some((admission, *intention)),
            _ => None,
        }
    }

    pub(crate) fn valid_resolution(&self, admitted: &Record) -> bool {
        let Some((admission, intention)) = self.resolution() else {
            return false;
        };
        let Some((original, work)) = admitted.entry.admission() else {
            return false;
        };
        let original_action = match work {
            crate::journal::AdmittedWork::Human(action)
            | crate::journal::AdmittedWork::Travel(action, _)
            | crate::journal::AdmittedWork::AutomaticPickup(action) => Some(action),
            crate::journal::AdmittedWork::AutonomousDecision => None,
        };
        admission == &admitted.entry.id
            && intention == original
            && self.entry.actor == admitted.entry.actor
            && self.receipt.is_none()
            && self.entry.author
                == Author::Backend {
                    component: "scheduler".into(),
                }
            && self.entry.audience == Audience::Actor
            && match &self.entry.content {
                JournalContent::IntentionStarted {
                    action: executed, ..
                } => original_action.is_none_or(|action| executed == action),
                JournalContent::IntentionContinued {
                    action: executed, ..
                } => {
                    original_action.is_some_and(|action| executed == action && action.is_prepared())
                }
                JournalContent::IntentionFailed { cause, refusal, .. } => {
                    refusal.is_none_or(|detail| {
                        *cause == crate::journal::FailureCause::Simulation
                            && detail.applies_to(work)
                    })
                }
                JournalContent::IntentionContinuationFailed { .. } => {
                    original_action.is_some_and(|action| action.is_prepared())
                }
                _ => false,
            }
    }

    /// Check audit metadata even when recovery restores a checkpoint instead of replaying.
    pub(crate) fn valid_admission(&self) -> bool {
        if !self.valid_action_resolution() {
            return false;
        }
        if self.receipt.as_ref().is_some_and(|receipt| {
            matches!(
                receipt.command,
                Command::ResumeIntention { .. } | Command::CancelIntention { .. }
            )
        }) && self.change_source().is_none()
        {
            return false;
        }
        if let JournalContent::Annotation {
            anchor,
            attachments,
            text,
            category,
        } = &self.entry.content
        {
            if !attachments.is_empty() {
                let Some(receipt) = &self.receipt else {
                    return false;
                };
                if attachments.len() != 1
                    || receipt.branch != self.entry.branch
                    || self.attachment.is_none()
                    || !tor_protocol::valid_attachment_metadata(&attachments[0])
                    || self.entry.audience != Audience::Private
                    || *category != AnnotationCategory::Note
                    || self.entry.author
                        != (Author::Frontend {
                            user: receipt.user.clone(),
                            component: receipt.frontend.clone(),
                        })
                    || !matches!(&receipt.command, Command::Annotate { text: declared, source: ClientSource::Frontend, audience: Audience::Private, category: AnnotationCategory::Note, .. } if declared == text)
                    || text
                        != match attachments[0].media_type {
                            AttachmentMediaType::Png => "Screenshot",
                            AttachmentMediaType::Text => "Text capture",
                        }
                {
                    return false;
                }
            } else if self.attachment.is_some() {
                return false;
            }
            if let Some(receipt) = &self.receipt {
                if !matches!(&receipt.command, Command::Annotate { anchor: raw, attachments: declared, .. } if *raw == anchor.to_public() && declared == attachments)
                {
                    return false;
                }
            }
        } else if self
            .receipt
            .as_ref()
            .is_some_and(|receipt| matches!(receipt.command, Command::Annotate { .. }))
        {
            return false;
        }
        match (&self.entry.content, self.receipt.as_ref()) {
            (JournalContent::RogueQuit { .. }, Some(receipt)) => {
                matches!(receipt.command, Command::ConfirmRogueQuit { .. })
                    && receipt.actor == self.entry.actor
                    && receipt.branch == self.entry.branch
                    && self.entry.author
                        == (Author::User {
                            user: receipt.user.clone(),
                        })
                    && self.entry.audience == Audience::Private
                    && self.entry.tick == self.before_tick
                    && self.before_tick == self.after_tick
                    && self.entry.intention_suspensions.is_empty()
                    && self.entry.intention_ends.is_empty()
                    && self.activations.is_empty()
                    && self.hooks.is_none()
                    && self.retrievals.is_empty()
            }
            (JournalContent::RogueQuit { .. }, None) => false,
            (_, Some(receipt)) if matches!(receipt.command, Command::ConfirmRogueQuit { .. }) => {
                false
            }
            (
                JournalContent::IntentionAdmitted {
                    intention,
                    action,
                    human_operands,
                },
                Some(receipt),
            ) => {
                intention.0 != 0
                    && human_operands.structurally_valid_for(&adapt::action(action))
                    && matches!(&receipt.command, Command::AdmitIntention { .. })
                    && receipt.actor == self.entry.actor
                    && receipt.branch == self.entry.branch
                    && self.entry.audience == Audience::Private
                    && self.entry.author
                        == Author::User {
                            user: receipt.user.clone(),
                        }
            }
            (
                JournalContent::TravelIntentionAdmitted {
                    intention,
                    journey,
                    step,
                    action,
                    destination,
                },
                None,
            ) => {
                intention.0 != 0
                    && *step != 0
                    && uuid::Uuid::parse_str(&journey.0).is_ok()
                    && destination.region.0 != 0
                    && matches!(action, Action::Move { .. })
                    && self.entry.audience == Audience::Private
                    && self.entry.author
                        == Author::Backend {
                            component: "scheduler".into(),
                        }
            }
            (JournalContent::TravelIntentionAdmitted { .. }, Some(_)) => false,
            (
                JournalContent::TravelStopped {
                    journey,
                    step,
                    destination,
                    ..
                },
                receipt,
            ) => {
                receipt.is_none()
                    && *step != 0
                    && uuid::Uuid::parse_str(&journey.0).is_ok()
                    && destination.region.0 != 0
                    && self.entry.audience == Audience::Private
                    && self.entry.author
                        == Author::Backend {
                            component: "scheduler".into(),
                        }
                    && self.entry.tick == self.before_tick
                    && self.before_tick == self.after_tick
                    && self.entry.intention_suspensions.is_empty()
                    && self.entry.intention_ends.is_empty()
                    && self.activations.is_empty()
                    && self.hooks.is_none()
                    && self.retrievals.is_empty()
                    && self.retrieval_before == self.retrieval_after
                    && matches!(self.action_resolution, ActionResolution::Unchanged)
            }
            (
                JournalContent::AutomaticPickupAdmitted {
                    intention,
                    movement,
                    action,
                    destination,
                },
                None,
            ) => {
                intention.0 != 0
                    && uuid::Uuid::parse_str(&movement.0).is_ok()
                    && destination.region.0 != 0
                    && matches!(action, Action::TransferBatch(batch) if batch.is_exact_physical_take())
                    && self.entry.audience == Audience::Private
                    && self.entry.author
                        == Author::Backend {
                            component: "scheduler".into(),
                        }
                    && self.entry.tick == self.before_tick
                    && self.before_tick == self.after_tick
                    && self.entry.intention_suspensions.is_empty()
                    && self.entry.intention_ends.is_empty()
                    && self.activations.is_empty()
                    && self.hooks.is_none()
                    && self.retrievals.is_empty()
            }
            (JournalContent::AutomaticPickupAdmitted { .. }, Some(_)) => false,
            (JournalContent::IntentionAdmitted { .. }, None) => false,
            (_, Some(receipt)) => !matches!(receipt.command, Command::AdmitIntention { .. }),
            (_, None) => true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Archive {
    pub(crate) view_salt: String,
    pub(crate) wizard_game: bool,
    pub(crate) version: u32,
    pub(crate) ruleset: String,
    pub(crate) ruleset_hash: String,
    #[serde(with = "crate::storage::schema::scenario")]
    pub(crate) scenario: Scenario,
    #[serde(with = "crate::storage::schema::BranchId")]
    pub(crate) branch: BranchId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) records: Vec<Record>,
    /// Secret keys that derive each record's entry ID; stored in their own table.
    #[serde(skip)]
    pub(crate) entry_keys: crate::entry_ids::EntryKeys,
    /// The admitted starting floor belongs to the base, not a fake action.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) initial_activations: Vec<FloorActivationRecord>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "read_retrieval_entries"
    )]
    pub(crate) initial_retrievals: Vec<RetrievalEntry>,
    /// What scripts did when the run started, before any record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) initial_hooks: Option<tor_simulation::scripting::ScriptReport>,
}

/// How many of a streaming game's regions are in each state, and how its
/// region records are kept. Includes all authored IDs and declared runtime IDs.
/// Unvisited procedural addresses are not counted until declared or generated;
/// the potential size or operational cap of a family never inflates these counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct RegionCounts {
    pub active: usize,
    pub frozen: usize,
    pub detached: usize,
    pub unbuilt: usize,
    /// Records held in memory.
    pub resident_records: usize,
    /// Records read back from disk.
    pub records_read: usize,
}

/// A journaled operation accepted by the engine, or its existing retry result.
///
/// Acceptance is not a disk barrier. In particular, an intention-admission entry
/// is not evidence that the queued gameplay action has executed. The entry's
/// content identifies the operation that completed at this boundary.
#[derive(Clone, Debug)]
pub struct CommandResult {
    /// Original accepted journal entry, including its original branch identity.
    pub entry: JournalEntry,
    /// True when a matching request returned its entry without repeating effects.
    pub duplicate: bool,
    /// Private live evidence, correlated to the admission and never part of a save.
    pub(crate) intention_failure: Option<(EntryId, OwnerIntentionFailure)>,
    /// Physical landing from a newly committed player move, never persisted or returned on retry.
    pub(crate) pickup_landing: Option<tor_simulation::PickupLanding>,
    /// Ephemeral pre-execution operand, present only for a committed item start.
    pub(crate) item_handling_basis: Option<ItemHandlingBasis>,
}

#[derive(Clone, Debug)]
pub(crate) enum OwnerIntentionFailure {
    Status(IntentionFailure),
    RolledBack(tor_protocol::RollbackAction, tor_simulation::GameError),
    Requirement(Failure),
}

/// The start of one profiled phase. It reads the clock only while a profile
/// is collecting, so an unprofiled command never does.
#[derive(Clone, Copy)]
struct PhaseTimer(Option<Instant>);

impl PhaseTimer {
    fn start(profile: &Option<&mut CommandProfile>) -> Self {
        Self(profile.as_ref().map(|_| Instant::now()))
    }

    /// Adds the time since `start` to the phase `field` selects, and hands the
    /// profile back for any counts recorded with it.
    fn stop(
        self,
        profile: Option<&mut CommandProfile>,
        field: impl FnOnce(&mut CommandProfile) -> &mut Duration,
    ) -> Option<&mut CommandProfile> {
        let profile = profile?;
        if let Some(started) = self.0 {
            *field(profile) += started.elapsed();
        }
        Some(profile)
    }
}

#[cfg(test)]
mod phase_timer_tests {
    use super::{CommandProfile, PhaseTimer};
    use std::time::Duration;

    #[test]
    fn a_phase_accumulates_only_into_a_collecting_profile() {
        let mut collecting = CommandProfile::default();
        let mut profile = Some(&mut collecting);
        for _ in 0..2 {
            let timer = PhaseTimer::start(&profile);
            std::thread::sleep(Duration::from_millis(2));
            let returned = timer.stop(profile.as_deref_mut(), |p| &mut p.input_generation);
            returned
                .expect("the profile is handed back")
                .rollback_snapshots += 1;
        }
        assert!(
            collecting.input_generation >= Duration::from_millis(4),
            "both phases add up"
        );
        assert_eq!(collecting.rollback_snapshots, 2);
        assert_eq!(
            collecting.publication,
            Duration::ZERO,
            "only the selected phase changes"
        );

        let absent: Option<&mut CommandProfile> = None;
        let timer = PhaseTimer::start(&absent);
        assert!(
            timer.0.is_none(),
            "an unprofiled phase never reads the clock"
        );
        assert!(timer.stop(absent, |p| &mut p.input_generation).is_none());
    }
}

/// Diagnostic phase measurements for the checked-in performance harness.
/// Durations are deliberately not used as correctness thresholds; the counts
/// and byte totals provide stable regression contracts.
#[derive(Clone, Debug, Default, Serialize)]
pub struct CommandProfile {
    /// Includes nested door validation and navigation observations.
    pub perception_calls: usize,
    pub scene_calls: usize,
    pub authoritative_total: Duration,
    pub rollback_capture: Duration,
    pub checkpoint_capture: Duration,
    pub checkpoint_captures: usize,
    pub simulation_transition: Duration,
    pub intention_derivation: Duration,
    pub request_validation: Duration,
    pub map_recording: Duration,
    pub commit_metadata: Duration,
    pub input_generation: Duration,
    pub intention_actor_visits: usize,
    pub intention_candidate_visits: usize,
    pub intention_event_visits: usize,
    pub navigation_refresh: Duration,
    pub perception: Duration,
    pub revision_detection: Duration,
    pub rollback_snapshot: Duration,
    pub journal_serialization: Duration,
    pub journal_write: Duration,
    pub journal_sync: Duration,
    pub journal_replace: Duration,
    pub publication: Duration,
    pub simulation_transitions: usize,
    pub navigation_refreshes: usize,
    pub candidate_captures: usize,
    pub actors_observed: usize,
    /// Map acquisition consumes appearance facts, reusing a rich view if present.
    pub map_rich_views_reused: usize,
    pub map_appearance_projections: usize,
    pub previous_observer_scene_reads: usize,
    pub revision_comparisons: usize,
    /// Surviving action-selected observers, including stationary capability changes.
    pub action_observer_boundaries: usize,
    /// Selected observers proven unaffected by the transition: their boundary
    /// duties would bind no receipt and change no scene, validation or
    /// navigation input, so they are skipped. The other three action counters
    /// plus this one equal `action_observer_boundaries`.
    pub action_observers_skipped: usize,
    pub action_event_receipts_recorded: usize,
    pub action_projection_validated: usize,
    pub action_navigation_reviewed: usize,
    /// Dependency proofs, separate from cold full-view comparisons.
    pub observation_changes_proven: usize,
    pub observations_unchanged_proven: usize,
    pub observation_projection_fallbacks: usize,
    pub rollback_snapshots: usize,
    pub records_serialized: usize,
    pub bytes_written: u64,
    pub file_writes: usize,
    pub file_flushes: usize,
    pub file_syncs: usize,
    pub file_replacements: usize,
    /// Region streaming: the transition after the command, and its work.
    pub region_transition: Duration,
    /// Transitions that changed which regions are active or loaded.
    pub region_changes: usize,
    pub horizon_regions_expanded: usize,
    pub horizon_links_examined: usize,
    pub pinned_actors: usize,
    pub reach_lookups: usize,
    pub region_records_read: usize,
    pub regions_built: usize,
    /// Builds and reads the preloader had ready. Depends on timing, unlike
    /// the other counts.
    pub regions_prepared: usize,
    /// Nested acquisition details; excluded from `exclusive_duration` because
    /// their time is already included in `region_transition`.
    pub region_acquisition: crate::regions::RegionAcquisitionProfile,
    /// Background preloading: what it was asked for after the command, and
    /// the deterministic work of choosing it.
    pub preload_jobs: usize,
    pub preload_regions_expanded: usize,
    pub preload_links_examined: usize,
}

/// Startup measurements; retained history is read but only the checkpoint tail is simulated.
#[derive(Clone, Debug, Default, Serialize)]
pub struct RecoveryProfile {
    pub total: Duration,
    pub records_loaded: usize,
    pub records_replayed: usize,
    pub checkpoint_sequence: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct BootstrapProfile {
    pub total: Duration,
    pub records_serialized: usize,
}

impl CommandProfile {
    /// Exclusive top-level phases. Nested simulation perception belongs to the
    /// simulation phase; navigation perception belongs to navigation.
    pub fn exclusive_duration(&self) -> Duration {
        self.rollback_capture
            + self.checkpoint_capture
            + self.simulation_transition
            + self.intention_derivation
            + self.request_validation
            + self.map_recording
            + self.commit_metadata
            + self.input_generation
            + self.navigation_refresh
            + self.perception
            + self.revision_detection
            + self.rollback_snapshot
            + self.journal_serialization
            + self.journal_write
            + self.journal_sync
            + self.journal_replace
            + self.publication
            + self.region_transition
    }
}

#[cfg(test)]
mod profile_accounting_tests {
    use super::*;

    #[test]
    fn narrow_boundary_phases_are_counted_once_in_exclusive_duration() {
        let profile = CommandProfile {
            intention_derivation: Duration::from_nanos(1),
            request_validation: Duration::from_nanos(2),
            map_recording: Duration::from_nanos(4),
            commit_metadata: Duration::from_nanos(8),
            input_generation: Duration::from_nanos(16),
            ..CommandProfile::default()
        };
        assert_eq!(profile.exclusive_duration(), Duration::from_nanos(31));
    }
}

#[derive(Clone, Debug)]
struct Boundary {
    id: Option<EntryId>,
    /// Derived from journal content, never trusted from a checkpoint payload.
    selectable: bool,
    game: Game,
}

/// The pre-execution game already retained by the engine, shared for one result.
/// Observer labels use that PC's knowledge rather than the acting PC's label.
#[derive(Clone, Debug)]
pub(crate) struct ItemHandlingBasis {
    item: tor_simulation::ItemId,
    basis: Arc<Boundary>,
}

impl ItemHandlingBasis {
    pub(crate) fn observed_name(&self, observer: ActorId) -> Option<String> {
        self.basis
            .game
            .observed_carried_item_name(SimActor(observer.0), self.item)
    }
}

/// Opaque immutable rules boundary retained for issued presentation capabilities.
/// Clones share existing rewind ownership; they never copy a Game or grant access.
#[derive(Clone, Debug)]
pub struct PresentationBoundary {
    boundary: Arc<Boundary>,
    branch: BranchId,
    owner: String,
    wizard_game: bool,
}

impl PresentationBoundary {
    pub fn branch(&self) -> &BranchId {
        &self.branch
    }
    /// Whether both name the very same committed boundary, not merely an
    /// equal-looking one: a later commit always installs a new boundary.
    pub(crate) fn same_commit(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.boundary, &other.boundary)
            && self.branch == other.branch
            && self.owner == other.owner
            && self.wizard_game == other.wizard_game
    }
    pub fn entry(&self) -> Option<&EntryId> {
        self.boundary.id.as_ref()
    }
}

/// Retain the union of the latest selectable states and latest raw transactions.
/// Queue lifecycle traffic cannot evict gameplay history; the raw window keeps
/// recent adjacent states available for checkpoint integrity checks.
///
/// Called after each `push_back`, so the deque is always a selectable-only
/// prefix followed by the raw window: at most the boundary leaving the window
/// and the oldest selectable one expire, without rescanning older history.
fn retain_boundaries<T>(boundaries: &mut VecDeque<T>, selectable: impl Fn(&T) -> bool) {
    let Some(left) = boundaries.len().checked_sub(REWIND_BOUNDARIES + 1) else {
        return;
    };
    if !selectable(&boundaries[left]) {
        boundaries.remove(left);
    }
    let prefix = boundaries.len() - REWIND_BOUNDARIES;
    if prefix > 0 {
        let recent = boundaries.range(prefix..).filter(|b| selectable(b)).count();
        if prefix + recent > REWIND_BOUNDARIES {
            boundaries.pop_front();
        }
    }
}

/// Private mutable decision state. A transaction never owns retained history,
/// the receipt index, or a second storage handle.
#[derive(Clone, Debug)]
struct Candidate {
    current_branch: BranchId,
    boundaries: VecDeque<Arc<Boundary>>,
    game: Game,
    /// Whether this command or AI turn is recording its read set.
    #[cfg(feature = "read-sets")]
    recorded: bool,

    observations: BTreeMap<ActorId, Arc<CachedObservation>>,
    /// Region records this command's transition made.
    made: Vec<(
        tor_simulation::RecordId,
        tor_world::Shared<tor_simulation::RegionRecord>,
    )>,
}

impl Candidate {
    /// Cold full-projection oracle retained only for causal equivalence tests.
    #[cfg(test)]
    fn revision_view(&self, actor: ActorId) -> Result<CachedObservation, Failure> {
        revision_view(&self.game, actor)
    }

    fn capture(engine: &Engine) -> Self {
        let mut game = engine.game.clone();
        game.begin_survival_diagnostics(engine.survival_log.is_some());
        Self {
            current_branch: engine.current_branch.clone(),
            boundaries: engine.boundaries.clone(),
            game,
            #[cfg(feature = "read-sets")]
            recorded: false,

            observations: BTreeMap::new(),
            made: Vec::new(),
        }
    }
    fn branch(&self) -> &BranchId {
        &self.current_branch
    }
    /// Actors in loaded regions.
    fn actors(&self) -> Vec<ActorId> {
        self.game
            .loaded_actor_ids()
            .map(|id| ActorId(id.0))
            .collect()
    }
    /// Population can create ordinary actors without changing residency. Keep
    /// their navigation and observer knowledge inside the transaction.
    fn reconcile_actors(
        &mut self,
        before: &Game,
        mut profile: Option<&mut CommandProfile>,
    ) -> Result<(), Failure> {
        let (added, _) = self.game.actor_membership_since(before);
        let added: Vec<_> = added.into_iter().map(|id| ActorId(id.0)).collect();
        self.observations
            .retain(|actor, _| self.game.has_actor(SimActor(actor.0)));
        if !added.is_empty() {
            if let Some(profile) = profile.as_deref_mut() {
                profile.navigation_refreshes += 1;
            }
        }
        for actor in added {
            let started = Instant::now();
            self.game
                .validate_observer_projection(SimActor(actor.0))
                .map_err(|_| invalid_archive())?;
            let scene = self
                .game
                .capture_observation_scene_shared(SimActor(actor.0))
                .map_err(|_| invalid_archive())?;
            if let Some(profile) = profile.as_deref_mut() {
                profile.perception += started.elapsed();
            }
            let started = Instant::now();
            self.game
                .refresh_navigation_scene(SimActor(actor.0), &scene);
            if let Some(profile) = profile.as_deref_mut() {
                profile.navigation_refresh += started.elapsed();
            }
        }
        Ok(())
    }

    /// Learn only from the final candidate's ordinary observer projections.
    /// Queries stay pure, and storage rejection drops this candidate wholesale.
    fn record_explored_knowledge(
        &mut self,
        before: &Game,
        terrain: adapt::Terrain<'_>,
        profile: Option<&mut CommandProfile>,
    ) -> Result<(), Failure> {
        let changed = self.game.map_disclosure_changes_since(before);
        self.record_explored_for_actors(changed, terrain, profile)
    }

    fn record_explored_for_actors(
        &mut self,
        actors: Vec<SimActor>,
        terrain: adapt::Terrain<'_>,
        profile: Option<&mut CommandProfile>,
    ) -> Result<(), Failure> {
        self.record_explored_for_actors_using(actors, terrain, profile, true)
    }

    /// `allow_reuse` false projects and compares every disclosed cell (test
    /// oracle).
    pub(crate) fn record_explored_for_actors_using(
        &mut self,
        actors: Vec<SimActor>,
        terrain: adapt::Terrain<'_>,
        mut profile: Option<&mut CommandProfile>,
        allow_reuse: bool,
    ) -> Result<(), Failure> {
        let _span = tor_simulation::diagnostics::spans::span("map_acquisition");
        for actor in actors {
            let actor = ActorId(actor.0);
            // Cells whose stored appearance still equals this projection are
            // neither converted nor compared again.
            let reuse = allow_reuse
                .then(|| self.game.map_appearance_reuse(SimActor(actor.0)))
                .flatten();
            let build = |cells: &[tor_simulation::CellView],
                         exits: &[tor_simulation::ExitView],
                         items: &[tor_simulation::GroundItemView],
                         charge_facts: &[(tor_simulation::ItemId, u16)]| {
                #[cfg(debug_assertions)]
                if let Some(reuse) = &reuse {
                    let full = crate::map_memory::appearance_inputs(
                        cells,
                        exits,
                        items,
                        charge_facts,
                        terrain,
                    );
                    assert!(
                        reuse.agrees(&full),
                        "reused explored appearance differs from the current projection"
                    );
                }
                crate::map_memory::appearance_inputs_except(
                    cells,
                    exits,
                    items,
                    charge_facts,
                    terrain,
                    |at| reuse.as_ref().is_some_and(|reuse| reuse.covers(at)),
                )
            };
            let (inputs, scene) = match self.observations.get(&actor) {
                Some(view) => {
                    if let Some(profile) = profile.as_deref_mut() {
                        profile.map_rich_views_reused += 1;
                    }
                    let observation = &view.observation;
                    (
                        build(
                            &observation.visible_cells,
                            &observation.exits,
                            &observation.ground_items,
                            &observation.remembered_charge_facts,
                        ),
                        view.scene.clone(),
                    )
                }
                None => {
                    let started = Instant::now();
                    let (view, scene) = {
                        let _span =
                            tor_simulation::diagnostics::spans::span("map_acquire_projection");
                        self.game
                            .observe_map_shared_scene(SimActor(actor.0))
                            .map_err(|_| invalid_archive())?
                    };
                    let inputs = build(
                        &view.visible_cells,
                        &view.exits,
                        &view.ground_items,
                        &view.remembered_charge_facts,
                    );
                    if let Some(profile) = profile.as_deref_mut() {
                        profile.perception += started.elapsed();
                        profile.map_appearance_projections += 1;
                    }
                    (inputs, scene)
                }
            };
            let _span = tor_simulation::diagnostics::spans::span("map_record_explored");
            let timer = PhaseTimer::start(&profile);
            self.game
                .record_explored_projection(SimActor(actor.0), &inputs, &scene)
                .map_err(|_| invalid_archive())?;
            timer.stop(profile.as_deref_mut(), |p| &mut p.map_recording);
        }
        Ok(())
    }

    fn record_observation_knowledge(
        &mut self,
        mut profile: Option<&mut CommandProfile>,
    ) -> Result<(), Failure> {
        // Eligibility comes from this semantic knowledge pass, not free-read
        // cache warmth. The ordinary action revision pass has captured its own
        // observers already, including known-ability and death-only events.
        let witness = self.game.event_observation_witness();
        let candidates = self
            .game
            .observation_knowledge_candidates()
            .map_err(|_| invalid_archive())?;
        if !candidates.is_empty() {
            for actor in self.actors() {
                if !self
                    .game
                    .may_add_observation_knowledge(SimActor(actor.0), &candidates)
                {
                    continue;
                }
                let started = Instant::now();
                let facts = self
                    .game
                    .capture_commit_event_facts(SimActor(actor.0))
                    .map_err(|_| invalid_archive())?;
                if self.game.event_observation_pending(facts.proof()) {
                    if let Some(view) = self.observations.get_mut(&actor) {
                        // Preserve an already captured map/presentation view;
                        // only append historical authority licensed right now.
                        let view = Arc::make_mut(view);
                        self.game
                            .record_event_observation(
                                &witness,
                                facts.proof(),
                                &mut view.observation,
                            )
                            .map_err(|_| invalid_archive())?;
                    } else {
                        self.game
                            .record_commit_event_facts(&witness, &facts)
                            .map_err(|_| invalid_archive())?;
                    }
                }
                self.game
                    .record_committed_event_knowledge(SimActor(actor.0))
                    .map_err(|_| invalid_archive())?;
                if let Some(profile) = profile.as_deref_mut() {
                    profile.perception += started.elapsed();
                }
            }
        }
        self.game
            .seal_event_observations()
            .map_err(|_| invalid_archive())?;
        Ok(())
    }
    /// Publish, then ask the preloader for what the next transitions are
    /// likely to need.
    fn publish(mut self, engine: &mut Engine) -> Option<crate::regions::PreloadWork> {
        self.game.commit_settled();
        #[cfg(feature = "read-sets")]
        crate::access_log::commit(self.recorded, &engine.game, &self.game);
        engine.current_branch = self.current_branch;
        let boundaries = std::mem::replace(&mut engine.boundaries, self.boundaries);
        let game = std::mem::replace(&mut engine.game, self.game);
        engine.reclaimer.retire((boundaries, game));
        engine
            .game
            .set_combat_diagnostics(engine.combat_diagnostics_enabled);
        engine.observations.replace(self.observations);
        let regions = engine.regions.as_mut()?;
        regions.publish(self.made);
        regions.preload(&engine.game)
    }

    /// Move to the regions the reference points ask for. When anything
    /// changed, every revision moves on, so clients refresh.
    fn transition(
        &mut self,
        regions: Option<&mut crate::regions::Regions>,
        profile: Option<&mut CommandProfile>,
        residency: crate::regions::Residency,
    ) -> Result<(), Failure> {
        self.transition_with(
            regions,
            std::collections::BTreeSet::new(),
            profile,
            residency,
        )
    }

    /// Load and activate the regions a wizard operation acts on first, so it
    /// can reach places nobody has needed yet.
    fn load_for_wizard(
        &mut self,
        regions: Option<&mut crate::regions::Regions>,
        operation: &WizardOperation,
    ) -> Result<(), Failure> {
        let at = |p: &Position| tor_world::RegionId(p.region);
        let actor = |id: &ActorId| self.game.known_actor_region(SimActor(id.0));
        let targets: std::collections::BTreeSet<_> = match operation {
            WizardOperation::SetGravity { region, .. } => vec![Some(tor_world::RegionId(*region))],
            WizardOperation::SetCellGravity { position, .. }
            | WizardOperation::PlaceDoor { position, .. }
            | WizardOperation::SetPlaceHint { position, .. }
            | WizardOperation::SetWall { position, .. }
            | WizardOperation::PlaceItem { position, .. }
            | WizardOperation::SpawnItem { position, .. }
            | WizardOperation::SpawnActor { position, .. }
            | WizardOperation::SpawnCreature { position, .. } => vec![Some(at(position))],
            WizardOperation::ConnectPortal { from, to, .. }
            | WizardOperation::ConnectArea { from, to, .. }
            | WizardOperation::Connect { from, to, .. } => vec![Some(at(from)), Some(at(to))],
            WizardOperation::Teleport {
                actor: id,
                position,
            } => vec![actor(id), Some(at(position))],
            WizardOperation::AdvanceCreature { actor: id, .. }
            | WizardOperation::SetCreatureTemplate { actor: id, .. }
            | WizardOperation::RemoveCreatureHitDie { actor: id }
            | WizardOperation::SetBody { actor: id, .. }
            | WizardOperation::SetVelocity { actor: id, .. }
            | WizardOperation::IdentifyItem { actor: id, .. } => vec![actor(id)],
            WizardOperation::RestoreResource { .. }
            | WizardOperation::ApplyCondition { .. }
            | WizardOperation::ClearCondition { .. }
            | WizardOperation::GiveItem { .. }
            | WizardOperation::PlaceChamber { .. }
            | WizardOperation::PlaceRoom { .. }
            | WizardOperation::Rewind { .. }
            | WizardOperation::ArenaControl { .. } => vec![],
        }
        .into_iter()
        .flatten()
        .collect();
        if targets.is_empty() {
            return Ok(());
        }
        let residency = within_command(&regions, self.game.tick());
        self.transition_with(regions, targets, None, residency)
    }

    fn transition_with(
        &mut self,
        regions: Option<&mut crate::regions::Regions>,
        extra: std::collections::BTreeSet<tor_world::RegionId>,
        profile: Option<&mut CommandProfile>,
        residency: crate::regions::Residency,
    ) -> Result<(), Failure> {
        self.transition_with_observations(regions, extra, profile, true, residency)
    }

    /// Finish a provisional simulation handoff before taking any observer view.
    /// The action caller compares the original committed and final states once.
    fn settle_action_entry(
        &mut self,
        regions: Option<&mut crate::regions::Regions>,
        profile: Option<&mut CommandProfile>,
    ) -> Result<(), Failure> {
        if !self.game.region_transition_pending() {
            return Ok(());
        }
        let residency = within_command(&regions, self.game.tick());
        self.transition_with_observations(regions, BTreeSet::new(), profile, false, residency)?;
        if self.game.region_transition_pending() {
            return Err(invalid_archive());
        }
        Ok(())
    }

    fn transition_with_observations(
        &mut self,
        regions: Option<&mut crate::regions::Regions>,
        extra: std::collections::BTreeSet<tor_world::RegionId>,
        mut profile: Option<&mut CommandProfile>,
        compare: bool,
        residency: crate::regions::Residency,
    ) -> Result<(), Failure> {
        let Some(regions) = regions else {
            return Ok(());
        };
        let started = Instant::now();
        let work = regions.transition_with_profile(
            &mut self.game,
            &mut self.made,
            extra,
            profile.is_some(),
            residency,
        )?;
        let report = &work.report;
        if let Some(profile) = profile.as_deref_mut() {
            profile.region_transition += started.elapsed();
            profile.region_changes += usize::from(!report.is_empty());
            profile.horizon_regions_expanded += work.horizon_regions_expanded;
            profile.horizon_links_examined += work.horizon_links_examined;
            profile.pinned_actors += work.pinned_actors;
            profile.reach_lookups += work.reach_lookups;
            profile.region_records_read += work.records_read;
            profile.regions_built += report.built.len();
            profile.regions_prepared += work.prepared;
            profile.region_acquisition.add(work.acquisition);
        }
        if !compare {
            return Ok(());
        }
        if let Some(before) = work.before {
            // Loading, detaching, or activating regions can change both the
            // projected scene and scheduler readiness. Recompute at the new
            // boundary instead of publishing a pre-transition observation.
            self.observations.clear();
            for actor in before
                .loaded_actor_ids()
                .filter(|id| self.game.has_actor(*id))
            {
                before
                    .validate_observer_projection(actor)
                    .map_err(|_| invalid_archive())?;
                self.game
                    .validate_observer_projection(actor)
                    .map_err(|_| invalid_archive())?;
            }
            self.reconcile_actors(&before, profile)?;
        }
        Ok(())
    }
}

/// Debug shadow of the affected-observer filter: a skipped observer's boundary
/// duties must bind no receipt and change no scene, validation or navigation
/// input.
#[cfg(debug_assertions)]
fn assert_observer_unaffected(before: &Game, candidate: &Game, observer: SimActor) {
    let old_scene = before
        .capture_observation_scene_shared(observer)
        .expect("skipped observer's previous scene");
    let current = candidate
        .capture_commit_event_facts(observer)
        .expect("skipped observer's commit facts");
    assert!(
        current.proof().is_empty(),
        "skipped observer {observer:?} would bind event receipts"
    );
    assert_eq!(
        *old_scene,
        **current.scene(),
        "skipped observer {observer:?} has a changed scene"
    );
    assert!(
        before.validate_observer_projection(observer).is_ok()
            && candidate.validate_observer_projection(observer).is_ok(),
        "skipped observer {observer:?} would fail projection validation"
    );
    assert_eq!(
        before.actor_locomotion(observer),
        candidate.actor_locomotion(observer),
        "skipped observer {observer:?} has changed locomotion"
    );
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CachedObservation {
    observation: tor_simulation::Observation,
    observer_gravity: Option<[i8; 3]>,
    gravity: tor_world::GravitySnapshot,
    charts: Arc<crate::chart_view::PreparedCharts>,
    scene: Arc<Vec<tor_world::SightCell>>,
    ready: bool,
}

#[cfg(test)]
thread_local! {
    static FULL_PICTURE_ADAPTATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One event boundary's authorized narration inputs and immutable source. This
/// is transient Service ownership, not a persisted presentation cache.
#[derive(Clone, Debug)]
pub(crate) struct SemanticObservation {
    /// Shared with the memo: observers re-read these after every action.
    pub(crate) facts: Arc<tor_protocol::OutcomeObservation>,
    actor: ActorId,
    boundary: PresentationBoundary,
    view: Arc<CachedObservation>,
}

/// Each observer's outcome facts, keyed by the retained view they were derived
/// from. A weak key cannot match a later view at a reused address.
#[derive(Debug, Default)]
struct SemanticFactsMemo(Mutex<BTreeMap<ActorId, SemanticFactsEntry>>);

/// A non-owning view key and the facts shared with every reader.
type SemanticFactsEntry = (
    std::sync::Weak<CachedObservation>,
    Arc<tor_protocol::OutcomeObservation>,
);

impl SemanticFactsMemo {
    fn get(
        &self,
        actor: ActorId,
        view: &Arc<CachedObservation>,
    ) -> Option<Arc<tor_protocol::OutcomeObservation>> {
        let memo = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (key, facts) = memo.get(&actor)?;
        (key.upgrade().is_some_and(|key| Arc::ptr_eq(&key, view))).then(|| Arc::clone(facts))
    }
    fn insert(
        &self,
        actor: ActorId,
        view: &Arc<CachedObservation>,
        facts: Arc<tor_protocol::OutcomeObservation>,
    ) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(actor, (Arc::downgrade(view), facts));
    }
}

/// Each observer's salted cell keys from its recent derivations (see
/// [`adapt::CellKeys`]): keys are pure functions of salt, observer and
/// location, so the memo never changes a derived picture or fact.
#[derive(Debug, Default)]
struct CellKeyMemo(Mutex<BTreeMap<ActorId, adapt::CellKeys>>);

impl CellKeyMemo {
    fn with<T>(
        &self,
        salt: &str,
        actor: ActorId,
        derive: impl FnOnce(&mut adapt::CellKeys) -> T,
    ) -> T {
        let memo = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&actor);
        let mut keys = adapt::CellKeys::resume(memo, salt, actor.0);
        let derived = derive(&mut keys);
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(actor, keys);
        derived
    }
}

/// Each observer's latest comparison pictures, shared rather than copied,
/// keyed by the retained view and branch they were adapted from. A picture
/// is reused only with the same wizard flag and remembered places. Two
/// entries cover one action's before and after pictures.
#[derive(Debug, Default)]
struct SemanticPictureMemo(Mutex<BTreeMap<ActorId, Vec<PictureEntry>>>);

/// A memoized picture: the view it was adapted from, its branch, the picture.
type PictureEntry = (std::sync::Weak<CachedObservation>, BranchId, Arc<StateView>);

impl SemanticPictureMemo {
    fn get(
        &self,
        actor: ActorId,
        view: &Arc<CachedObservation>,
        branch: &BranchId,
        wizard_game: bool,
        places: &[PlaceView],
    ) -> Option<Arc<StateView>> {
        let memo = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        memo.get(&actor)?
            .iter()
            .find(|(key, at, picture)| {
                at == branch
                    && picture.wizard_game == wizard_game
                    && picture.observation.places == places
                    && key.upgrade().is_some_and(|key| Arc::ptr_eq(&key, view))
            })
            .map(|(_, _, picture)| Arc::clone(picture))
    }
    fn insert(
        &self,
        actor: ActorId,
        view: &Arc<CachedObservation>,
        branch: BranchId,
        picture: Arc<StateView>,
    ) {
        let mut memo = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let entries = memo.entry(actor).or_default();
        entries.retain(|(key, _, _)| key.strong_count() > 0);
        if entries.len() >= 2 {
            entries.remove(0);
        }
        entries.push((Arc::downgrade(view), branch, picture));
    }
}

#[cfg(test)]
thread_local! {
    /// Comparison pictures served from the memo.
    pub(crate) static REUSED_SEMANTIC_PICTURES: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// Captures whose outcome facts were carried over from an unchanged view.
    pub(crate) static REUSED_SEMANTIC_FACTS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

impl SemanticObservation {
    /// Whether this capture was taken at `boundary`'s exact commit.
    pub(crate) fn taken_at(&self, boundary: &PresentationBoundary) -> bool {
        self.boundary.same_commit(boundary)
    }
}

/// Derived views of the committed boundary, never encoded into a save or a
/// rewind snapshot. The mutex preserves Engine's thread-safe read interface.
#[derive(Debug, Default)]
struct ObservationCache(Mutex<BTreeMap<ActorId, Arc<CachedObservation>>>);

impl ObservationCache {
    fn view(&self, game: &Game, actor: ActorId) -> Result<Arc<CachedObservation>, Failure> {
        let mut views = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(view) = views.get(&actor) {
            return Ok(view.clone());
        }
        let view = Arc::new(revision_view(game, actor)?);
        views.insert(actor, view.clone());
        Ok(view)
    }

    fn snapshot(&self) -> BTreeMap<ActorId, Arc<CachedObservation>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn replace(&mut self, views: BTreeMap<ActorId, Arc<CachedObservation>>) {
        *self
            .0
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = views;
    }
}

fn revision_view(game: &Game, actor: ActorId) -> Result<CachedObservation, Failure> {
    let _diagnostic_span = tor_simulation::diagnostics::spans::span("revision_view");
    let (view, scene, _) = game
        .observe_event_shared_scene(SimActor(actor.0))
        .map_err(|_| invalid_archive())?;
    Ok(CachedObservation {
        observer_gravity: game.observer_unit_gravity(SimActor(actor.0), view.location),
        gravity: game.gravity_snapshot(),
        charts: Arc::new(crate::chart_view::PreparedCharts::for_game(
            game, actor, false,
        )?),
        observation: view,
        scene,
        ready: game.next_actor() == Some(SimActor(actor.0)),
    })
}

/// Trusted game and chronological journal owner, including retained futures and forks.
///
/// Mutations are prepared privately, admitted to storage when attached, and then
/// published. Ordinary acceptance does not wait for durable storage; use
/// [`flush`](Self::flush) or observe a [`request_save`](Self::request_save) target.
/// An engine created by [`memory`](Self::memory) has no durable store.
///
/// This is a backend API, not an authenticated session. Callers supply trusted
/// user/actor identities and internal [`Command`] values. [`Service`](crate::Service)
/// owns account, attachment, role and control checks for client requests. Internal
/// observations are not substitutes for Service-issued presentation capabilities.
/// Opening saves, flushing and lazy region acquisition can perform blocking I/O;
/// the simulation owner must not be mistaken for an I/O-free rules engine.
#[derive(Debug)]
pub struct Engine {
    recovery: RecoveryProfile,
    current_branch: BranchId,
    wizard_enabled: bool,
    /// Runtime tracing policy; independent of rewind/save state.
    combat_diagnostics_enabled: bool,
    survival_log: Option<survival_diagnostics::SurvivalLog>,
    boundaries: VecDeque<Arc<Boundary>>,
    game: Game,
    archive: Archive,

    observations: ObservationCache,
    semantic_facts: SemanticFactsMemo,
    semantic_pictures: SemanticPictureMemo,
    cell_keys: CellKeyMemo,
    input_generations: InputGenerations,
    history_index: crate::history_index::HistoryIndex,
    receipts: BTreeMap<(String, String), usize>,
    path: Option<PathBuf>,
    lock: Option<Arc<crate::storage::JournalLock>>,
    store: Option<crate::storage::Store>,
    /// Region records, for games that stream.
    regions: Option<crate::regions::Regions>,
    /// Frees the history and game each publication replaces.
    reclaimer: crate::reclaim::Reclaimer<Retired>,
}

/// What a publication replaces: freed off the command thread, never read again.
type Retired = (VecDeque<Arc<Boundary>>, Game);

fn reclaimer() -> crate::reclaim::Reclaimer<Retired> {
    crate::reclaim::Reclaimer::new("engine-reclaim", crate::reclaim::background_reclaim())
}

#[cfg(test)]
pub(crate) struct DetachedChartTestFixture {
    pub(crate) game: Game,
    pub(crate) records: Vec<(
        tor_simulation::RecordId,
        tor_world::Shared<tor_simulation::RegionRecord>,
    )>,
    pub(crate) package: Arc<crate::scenario_package::Package>,
}
impl Engine {
    pub(crate) fn has_rogue_accounting(&self, actor: ActorId) -> bool {
        self.game.has_rogue_accounting(SimActor(actor.0))
    }

    pub(crate) fn rogue_run_report(
        &self,
        actor: ActorId,
    ) -> Option<tor_simulation::run_policy::RogueReport<'_>> {
        self.game.rogue_run_report(SimActor(actor.0))
    }

    #[cfg(test)]
    pub(crate) fn rogue_report_fixture_finish(&mut self, torches: usize) -> usize {
        let actor = SimActor(1);
        let view = self.game.observe(actor).unwrap();
        for index in 0..torches {
            let item = tor_simulation::ItemSpec::ordinary(
                "item.tool.torch".parse().unwrap(),
                "test torch".into(),
            );
            self.game
                .place_item_stack(9001 + index as u64, view.location, Some(actor), 1, item)
                .unwrap();
        }
        self.game.confirm_rogue_quit(actor).unwrap();
        // Install the synthetic terminal fixture as the committed presentation
        // source. This intentionally is not a durable server-quit test.
        Arc::make_mut(self.boundaries.back_mut().unwrap()).game = self.game.clone();
        self.observations = ObservationCache::default();
        self.semantic_facts = SemanticFactsMemo::default();
        self.semantic_pictures = SemanticPictureMemo::default();
        self.cell_keys = CellKeyMemo::default();
        view.inventory.len()
    }

    #[cfg(test)]
    pub(crate) fn rogue_report_fixture_state(&self) -> Game {
        self.game.clone()
    }

    pub fn scenario_validation(&self) -> Option<bool> {
        self.archive
            .scenario
            .package
            .as_ref()
            .map(|p| p.validated && p.state_valid(&self.game))
    }
    pub fn selected_character(&self) -> Option<ActorId> {
        self.archive
            .scenario
            .package
            .as_ref()
            .map(|p| ActorId(p.selected))
    }
    pub(crate) fn arena_execution_enabled(&self) -> bool {
        self.game.arena_execution_enabled()
    }

    pub(crate) fn unattended_arena(&self) -> bool {
        self.game.arena_run().is_some()
    }

    /// Create a fresh game without attaching a durable journal.
    ///
    /// Scenario validation and initial acquisition still run and can fail. A
    /// package-backed scenario may read compiled inputs; "memory" describes the
    /// absence of a save writer, not a guarantee of no filesystem reads.
    /// [`flush`](Self::flush) succeeds without writing and
    /// [`save_status`](Self::save_status) returns its default status.
    pub fn memory(scenario: Scenario) -> Result<Self, Failure> {
        if scenario.package.is_none() && !(1..=256).contains(&scenario.regions) {
            return Err(invalid_archive());
        }
        let mut regions = streaming_regions(&scenario)?;
        let mut game = match (scenario.workload_version, &mut regions) {
            (None, Some(regions)) => {
                let package = scenario.package.as_ref().ok_or_else(invalid_archive)?;
                start_streaming(package, scenario.seed, regions)?
            }
            (None, None) => match &scenario.package {
                Some(package) => package.build(scenario.seed, true)?,
                None => scenario_game(&scenario)?,
            },
            (Some(crate::performance_fixture::VERSION), None) => {
                crate::performance_fixture::game(scenario.seed, scenario.regions)?
            }
            _ => return Err(invalid_archive()),
        };
        if scenario.actors.is_empty() && scenario.package.is_none() {
            return Err(invalid_archive());
        }
        for actor in &scenario.actors {
            let ticks = NonZeroU64::new(actor.turn_ticks).ok_or_else(invalid_archive)?;
            game.spawn_actor(adapt::location(actor.position), ticks)
                .map_err(|_| invalid_archive())?;
        }
        game.initialize_discovery().map_err(|_| invalid_archive())?;
        game.refresh_navigation();
        // Scripts hear the run start before the initial boundary, so their
        // opening effects are part of the base state every replay rebuilds.
        game.start_scripts().map_err(|_| invalid_archive())?;
        let initial_hooks = hook_record(game.take_script_report());
        game.refresh_navigation();
        // Initial knowledge is part of the initial immutable boundary, never a
        // side effect of the first client query.
        let terrain = |region: tor_world::RegionId| {
            scenario
                .package
                .as_deref()
                .and_then(|p| p.region_terrain(region.0))
                .map_or([None, None, None], |t| {
                    [t.floor.clone(), t.wall.clone(), t.door.clone()]
                })
        };
        let mut initial_views = BTreeMap::new();
        for actor in game
            .loaded_actor_ids()
            .map(|id| ActorId(id.0))
            .collect::<Vec<_>>()
        {
            let view = Arc::new(revision_view(&game, actor)?);
            game.record_explored_projection(
                SimActor(actor.0),
                &crate::map_memory::inputs(&view.observation, &terrain),
                &view.scene,
            )
            .map_err(|_| invalid_archive())?;
            initial_views.insert(actor, view);
        }
        let initial_activations = game.activations_since(0).map_err(|_| invalid_archive())?;
        let initial_retrievals = game.retrieval_entries().to_vec();
        let branch = BranchId(Uuid::new_v4().to_string());
        let initial = Arc::new(Boundary {
            id: None,
            selectable: true,
            game: game.clone(),
        });
        Ok(Self {
            recovery: RecoveryProfile::default(),
            current_branch: branch.clone(),
            wizard_enabled: false,
            combat_diagnostics_enabled: false,
            survival_log: None,
            boundaries: VecDeque::from([initial]),
            game,
            receipts: BTreeMap::new(),
            observations: ObservationCache(Mutex::new(initial_views)),
            semantic_facts: SemanticFactsMemo::default(),
            semantic_pictures: SemanticPictureMemo::default(),
            cell_keys: CellKeyMemo::default(),
            input_generations: InputGenerations::default(),
            history_index: crate::history_index::HistoryIndex::default(),
            path: None,
            lock: None,
            store: None,
            regions,
            reclaimer: reclaimer(),
            archive: Archive {
                view_salt: Uuid::new_v4().to_string(),
                wizard_game: false,
                version: ARCHIVE_VERSION,
                ruleset: RULESET.into(),
                ruleset_hash: scenario.ruleset_hash(),
                scenario,
                branch,
                records: Vec::new(),
                entry_keys: Default::default(),
                initial_activations,
                initial_retrievals,
                initial_hooks,
            },
        })
    }

    /// Open or create an exclusively owned save with the default save policy.
    ///
    /// Existing saves own their scenario; `scenario` initializes only a new file.
    /// For an existing package save, a supplied compiled package can provide
    /// matching missing inputs; it does not replace the saved scenario authority.
    /// Recovery validates the current format and strictly replays the checkpoint
    /// tail. Unsupported or corrupt saves fail rather than being migrated.
    /// See [`open_with_policy`](Self::open_with_policy) for scheduling controls.
    pub fn open(path: impl AsRef<Path>, scenario: Scenario) -> Result<Self, Failure> {
        Self::open_with_policy(path, scenario, crate::SavePolicy::default())
    }
    /// Open or create a save using explicit background-write and queue bounds.
    ///
    /// Validates `policy` before acquiring the exclusive journal lease. Bootstrap
    /// and recovery are synchronous; subsequent accepted records are written by
    /// the background worker. Invalid policy, unavailable ownership/storage,
    /// incompatible content or invalid recovery data return a [`Failure`].
    pub fn open_with_policy(
        path: impl AsRef<Path>,
        scenario: Scenario,
        policy: crate::SavePolicy,
    ) -> Result<Self, Failure> {
        let started = Instant::now();
        policy.validate()?;
        crate::process_diagnostics::startup("restore.lock.begin");
        let (path, lock) = crate::storage::JournalLock::acquire(path.as_ref())?;
        crate::process_diagnostics::startup("restore.lock.end");
        crate::process_diagnostics::startup("restore.store.begin");
        let supplied = scenario.package.clone();
        let (store, mut archive, checkpoint, saved) = crate::storage::Store::open(
            &path,
            || {
                let engine = Self::memory(scenario)?;
                let sources = engine.unsaved_sources()?;
                let records = engine
                    .regions
                    .as_ref()
                    .map(|regions| regions.encoded_resident())
                    .transpose()?
                    .unwrap_or_default();
                Ok((engine.archive, sources, records))
            },
            policy,
            lock.clone(),
        )?;
        crate::process_diagnostics::startup("restore.store.end");
        // New and resumed games use the same frozen snapshots and artifact.
        // Authored paths remain available only for diagnostic source spans.
        if let Some(package) = &mut archive.scenario.package {
            let package = Arc::make_mut(package);
            package.sources = package.sources.independent();
            package.attach_persisted_inputs(store.source_reader(), supplied.as_deref());
        }
        let records_loaded = archive.records.len();
        let checkpoint_sequence = checkpoint.as_ref().map(|c| c.sequence).unwrap_or(0);
        let records_replayed = records_loaded
            - checkpoint
                .as_ref()
                .map(|c| c.record_count)
                .unwrap_or(0)
                .min(records_loaded);
        crate::process_diagnostics::startup("restore.replay.begin");
        let mut engine = Self::replay(archive, checkpoint, Some(&store))?;
        crate::process_diagnostics::startup("restore.replay.end");
        if let Some(regions) = &mut engine.regions {
            regions.set_saved(saved);
        }
        engine.require_region_sources()?;
        engine.recovery = RecoveryProfile {
            total: started.elapsed(),
            records_loaded,
            records_replayed,
            checkpoint_sequence,
        };
        engine.path = Some(path);
        engine.lock = Some(lock);
        engine.store = Some(store);
        Ok(engine)
    }
    /// Region files the save needs and doesn't have yet.
    fn unsaved_sources(&self) -> Result<Vec<(u64, Arc<str>)>, Failure> {
        match &self.regions {
            Some(regions) => regions.unsaved_sources(),
            None => Ok(Vec::new()),
        }
    }

    /// A game with regions still to build needs their files: copied into
    /// the save, or in the package directory. Refuse to resume without them
    /// rather than fail when play reaches them.
    fn require_region_sources(&self) -> Result<(), Failure> {
        let (Some(package), Some(regions)) = (&self.archive.scenario.package, &self.regions) else {
            return Ok(());
        };
        if package.sources.has_directory() || !regions.needs_package_files(&self.game) {
            return Ok(());
        }
        Err(Failure::new(
            tor_protocol::ErrorCode::StorageFailure,
            &format!(
                "This save's scenario package isn't available{}; resume with --scenario <directory> naming the same package",
                package
                    .directory
                    .as_ref()
                    .map(|d| format!(" at {d}"))
                    .unwrap_or_default()
            ),
        ))
    }

    /// Build regions and read region rows in the background, just beyond
    /// what the reference points keep loaded. Games play identically with or
    /// without it; replay and recovery don't use it. Does nothing in a game
    /// that doesn't stream.
    pub fn start_preloading(&mut self) {
        if let Some(regions) = &mut self.regions {
            regions.start_preloading();
            regions.preload(&self.game);
        }
    }
    pub fn stop_preloading(&mut self) {
        if let Some(regions) = &mut self.regions {
            regions.stop_preloading();
        }
    }
    /// Wait until the preloader has done what it was asked for. For tests
    /// and benchmarks that measure the prepared path; commands never wait.
    pub fn settle_preloading(&self) {
        if let Some(regions) = &self.regions {
            regions.settle_preloading();
        }
    }
    /// Block until records accepted before this call become durable, or saving fails.
    ///
    /// Later admissions need not be covered. This requests an eligible retry of a
    /// background failure, but an unchanged oversized checkpoint remains failed.
    /// There is no caller timeout here: use [`request_save`](Self::request_save)
    /// and [`save_status`](Self::save_status) when the host needs an asynchronous
    /// deadline. Without a save writer this succeeds without writing.
    pub fn flush(&self) -> Result<(), Failure> {
        if let Some(store) = &self.store {
            store.flush()?;
        }
        self.survival_save_barrier(self.save_status().durable_sequence);
        Ok(())
    }
    pub fn recovery_profile(&self) -> &RecoveryProfile {
        &self.recovery
    }

    /// Region streaming counts, for games that stream.
    pub fn region_counts(&self) -> Option<RegionCounts> {
        let regions = self.regions.as_ref()?;
        let package = self.archive.scenario.package.as_ref()?;
        let mut counts = RegionCounts {
            resident_records: regions.resident_count(),
            records_read: regions.reads,
            ..RegionCounts::default()
        };
        // Authored IDs preserve the finite catalog's unbuilt count. Runtime
        // lifecycle IDs also include generated families absent from that index.
        // Deduplicate overlap without enumerating any procedural address space.
        let known: BTreeSet<_> = package
            .index
            .regions
            .iter()
            .map(|region| tor_world::RegionId(region.id))
            .chain(self.game.loaded_regions())
            .chain(self.game.unbuilt_regions())
            .chain(self.game.detached_records().map(|(region, _)| region))
            .collect();
        for region in known {
            match self.game.region_state(region) {
                Some(tor_simulation::RegionState::Active) => counts.active += 1,
                Some(tor_simulation::RegionState::Frozen) => counts.frozen += 1,
                Some(tor_simulation::RegionState::Detached) => counts.detached += 1,
                // Authored regions may not yet be declared in the game.
                Some(tor_simulation::RegionState::Unbuilt) | None => counts.unbuilt += 1,
            }
        }
        Some(counts)
    }

    /// Read the attached writer's current status without waiting for a disk write.
    /// Returns the default status when no durable store is attached.
    pub fn save_status(&self) -> crate::SaveStatus {
        self.store
            .as_ref()
            .map(|store| store.status())
            .unwrap_or_default()
    }
    /// Request a write and return the accepted-sequence target without waiting.
    ///
    /// The returned number is not a completion receipt. Saving has covered the
    /// request only once [`SaveStatus::durable_sequence`](crate::SaveStatus::durable_sequence)
    /// reaches it. Later accepted work need not be covered. An explicit request
    /// also retries eligible background failures; inspect status for a retained
    /// failure. Returns zero and performs no write when no save is attached.
    ///
    /// # Example
    ///
    /// A trusted backend can accept an action, request a save, and use the blocking
    /// barrier before treating that accepted prefix as durable:
    ///
    /// ```
    /// use tor_protocol::ActorId;
    /// use tor_server::{journal::{Action, Command}, Engine, Scenario};
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let directory = tempfile::tempdir()?;
    /// let mut engine = Engine::open(directory.path().join("game.db"), Scenario::two_room(7))?;
    /// let actor = ActorId(1);
    /// let branch = engine.branch().clone();
    /// let command = Command::Act {
    ///     expected_boundary: engine.causal_boundary(actor)?,
    ///     action: Action::Wait,
    /// };
    /// let accepted = engine.command("player", "tool", actor, "wait-1", &branch, command)?;
    /// assert!(!accepted.duplicate);
    /// let target = engine.request_save();
    /// engine.flush()?;
    /// assert!(engine.save_status().durable_sequence >= target);
    /// # Ok(())
    /// # }
    /// ```
    pub fn request_save(&self) -> u64 {
        self.store
            .as_ref()
            .map(|store| store.request_flush())
            .unwrap_or(0)
    }
    pub(crate) fn flush_handle(&self) -> Option<crate::storage::Store> {
        self.store.clone()
    }

    fn replay(
        mut archive: Archive,
        checkpoint: Option<DiskCheckpoint>,
        store: Option<&crate::storage::Store>,
    ) -> Result<Self, Failure> {
        if let Some(package) = &archive.scenario.package {
            package.check_identity()?;
        }
        if archive.version != ARCHIVE_VERSION
            || Uuid::parse_str(&archive.view_salt).is_err()
            || archive.ruleset != RULESET
            || archive.ruleset_hash != archive.scenario.ruleset_hash()
            || Uuid::parse_str(&archive.branch.0).is_err()
        {
            return Err(invalid_archive());
        }
        if checkpoint.is_none() {
            let mut lifecycle = intention_lifecycle::JournalLifecycle::new(archive.branch.clone());
            for record in &archive.records {
                lifecycle.observe(record)?;
            }
        }
        let (mut engine, records) = if let Some(checkpoint) = checkpoint {
            if checkpoint.record_count > archive.records.len() {
                return Err(invalid_archive());
            }
            let records = archive.records.split_off(checkpoint.record_count);
            (checkpoint.restore(archive)?, records)
        } else {
            let records = std::mem::take(&mut archive.records);
            let mut engine = Self::memory(archive.scenario.clone())?;
            if engine.archive.initial_activations != archive.initial_activations
                || engine.archive.initial_retrievals != archive.initial_retrievals
                || engine.archive.initial_hooks != archive.initial_hooks
            {
                return Err(invalid_archive());
            }
            engine.current_branch = archive.branch.clone();
            engine.archive = archive;
            (engine, records)
        };
        engine.wizard_enabled = engine.archive.wizard_game;
        // Replay may reattach regions whose records are only on disk.
        if let (Some(regions), Some(store)) = (&mut engine.regions, store) {
            regions.attach_disk(store.clone());
        }
        for record in records {
            if record.before_tick != engine.game.tick()
                || record.retrieval_before != RetrievalBoundaryState::capture(&engine.game)
                || !record.valid_admission()
                || Uuid::parse_str(&record.entry.id.0).is_err()
                || engine.history_index.find(&record.entry.id).is_some()
            {
                return Err(invalid_archive());
            }
            let recorded_annotation = match &record.entry.content {
                JournalContent::Annotation { anchor, .. } => Some(anchor.clone()),
                _ => None,
            };
            let result = if let Some((source, _)) = record.change_source() {
                let index = engine
                    .history_index
                    .find(source)
                    .ok_or_else(invalid_archive)?;
                if !record.valid_change(&engine.archive.records[index]) {
                    return Err(invalid_archive());
                }
                if let Some(receipt) = record.receipt {
                    engine
                        .apply_command_with_annotation(
                            &receipt,
                            Some(record.entry.id.clone()),
                            recorded_annotation.clone(),
                        )
                        .map(|result| result.entry)
                } else if matches!(
                    record.entry.content,
                    JournalContent::IntentionChanged {
                        change: crate::journal::IntentionChange::Cancelled,
                        ..
                    }
                ) {
                    engine
                        .cancel_travel_inner(record.entry.actor, Some(record.entry.id.clone()))?
                        .ok_or_else(invalid_archive)
                        .map(|result| result.entry)
                } else {
                    engine
                        .suspend_intention_admission(
                            record.entry.actor,
                            source,
                            Some(record.entry.id.clone()),
                        )
                        .map(|result| result.entry)
                }
            } else if record.entry.ai_turn().is_some() {
                if !record.valid_resolution(&record) || record.entry.content.is_host_rollback() {
                    return Err(invalid_archive());
                }
                engine
                    .execute_ai_turn(
                        record.entry.actor,
                        Some(record.entry.id.clone()),
                        None,
                        matches!(record.entry.content, JournalContent::IntentionFailed { .. }),
                    )
                    .map(|result| result.entry)
            } else if record.resolution().is_some() {
                let (source, _) = record.resolution().expect("checked resolution");
                let index = engine
                    .history_index
                    .find(source)
                    .ok_or_else(invalid_archive)?;
                if !record.valid_resolution(&engine.archive.records[index]) {
                    return Err(invalid_archive());
                }
                if record.entry.content.is_host_rollback() {
                    engine
                        .retire_rolled_back_intention(
                            record.entry.actor,
                            Some(record.entry.id.clone()),
                            None,
                        )
                        .map(|result| result.entry)
                } else {
                    engine
                        .execute_intention_profiled(
                            Some(record.entry.id.clone()),
                            None,
                            matches!(record.entry.content, JournalContent::IntentionFailed { .. }),
                        )?
                        .ok_or_else(invalid_archive)
                        .map(|result| result.entry)
                }
            } else if let JournalContent::AutomaticPickupAdmitted {
                movement,
                action,
                destination,
                ..
            } = &record.entry.content
            {
                engine
                    .admit_pickup_inner(
                        record.entry.actor,
                        movement,
                        action.clone(),
                        *destination,
                        Some(record.entry.id.clone()),
                    )
                    .map(|result| result.entry)
            } else if let JournalContent::TravelIntentionAdmitted {
                journey,
                step,
                action: Action::Move { direction },
                destination,
                ..
            }
            | JournalContent::TravelStopped {
                journey,
                step,
                direction,
                destination,
                ..
            } = &record.entry.content
            {
                engine
                    .admit_travel_inner(
                        record.entry.actor,
                        journey,
                        *step,
                        tor_simulation::TravelStep {
                            direction: adapt::simulation_direction(*direction),
                            destination: *destination,
                        },
                        Some(record.entry.id.clone()),
                    )
                    .map(|result| result.entry)
            } else if let Some(bytes) = record.attachment.clone() {
                let receipt = record.receipt.as_ref().ok_or_else(invalid_archive)?;
                engine
                    .command_with_attachment(
                        receipt,
                        recorded_annotation.clone().ok_or_else(invalid_archive)?,
                        bytes,
                        Some(record.entry.id.clone()),
                    )
                    .map(|result| result.entry)
            } else if let Some(receipt) = record.receipt {
                engine
                    .apply_command_with_annotation(
                        &receipt,
                        Some(record.entry.id.clone()),
                        recorded_annotation.clone(),
                    )
                    .map(|result| result.entry)
            } else if let (
                Author::Backend { component },
                JournalContent::Annotation {
                    anchor,
                    category,
                    text,
                    attachments,
                },
            ) = (&record.entry.author, &record.entry.content)
            {
                if !attachments.is_empty() {
                    return Err(invalid_archive());
                }
                engine.backend_note(
                    record.entry.actor,
                    component,
                    anchor.clone(),
                    *category,
                    text,
                    Some(record.entry.id.clone()),
                )
            } else {
                return Err(invalid_archive());
            };
            if result.map_err(|_| invalid_archive())? != record.entry
                || engine.archive.records.last().is_none_or(|actual| {
                    actual.action_resolution != record.action_resolution
                        || actual.hooks != record.hooks
                        || actual.item_presentation != record.item_presentation
                        || actual.activations != record.activations
                        || actual.retrievals != record.retrievals
                        || actual.retrieval_before != record.retrieval_before
                        || actual.retrieval_after != record.retrieval_after
                        || actual.before_tick != record.before_tick
                        || actual.after_tick != record.after_tick
                })
            {
                return Err(invalid_archive());
            }
        }
        // Detached blobs remain lazy. Their historical chart source authority
        // is checked by Regions at actual materialization, before core attach.
        engine.wizard_enabled = false;
        Ok(engine)
    }

    #[cfg(test)]
    pub(crate) fn test_detach_chart_records(&self) -> DetachedChartTestFixture {
        use tor_simulation::RecordStore;
        let mut game = self.game.clone();
        let mut records = tor_simulation::MemoryRecords::default();
        let detached = tor_simulation::RegionTransition {
            active: BTreeSet::new(),
            loaded: BTreeSet::new(),
        };
        // The paid actor still has its ordinary observing point. Prove its
        // active-region pin before deliberately removing the test clone's
        // observers through the public lifecycle API (not by bypassing pins).
        let before = game.clone();
        assert!(matches!(
            game.apply_region_transition(&detached, &mut records),
            Err(tor_simulation::TransitionError::MustBeActive(_))
        ));
        assert_eq!(game, before);
        assert_eq!(records.ids().count(), 0);
        let paid_history = game
            .chart_history(tor_simulation::ActorId(1))
            .expect("paid fixture chart history")
            .clone();
        let points: Vec<_> = game.reference_points().map(|(id, _)| id).collect();
        assert!(!points.is_empty());
        for point in points {
            assert!(game.remove_reference_point(point));
        }
        // An outstanding controller input boundary is an independent active
        // pin. Leave it through ordinary Wait actions, not private state edits.
        // This fixture's external actors need at most one scheduler cycle.
        let mut waited = BTreeSet::new();
        while !game
            .region_requirements(&detached.active, &detached.loaded)
            .active
            .is_empty()
        {
            let actor = game.next_actor().expect("ready fixture actor");
            assert!(
                waited.insert(actor),
                "fixture input pin failed to discharge"
            );
            game.act(actor, tor_simulation::Action::Wait).unwrap();
        }
        assert_eq!(
            game.chart_history(tor_simulation::ActorId(1)),
            Some(&paid_history),
            "observer removal and ordinary Wait preserve the exact paid history"
        );
        game.apply_region_transition(&detached, &mut records)
            .unwrap();
        let ids: Vec<_> = records.ids().collect();
        let records = ids
            .into_iter()
            .map(|id| (id, records.get(id).unwrap()))
            .collect();
        DetachedChartTestFixture {
            game,
            records,
            package: self.archive.scenario.package.as_ref().unwrap().clone(),
        }
    }
    pub fn branch(&self) -> &BranchId {
        &self.current_branch
    }
    /// Trusted administration operation. The marker commits before authority changes.
    pub fn enable_wizard(&mut self) -> Result<(), Failure> {
        if !self.archive.wizard_game {
            if let Some(store) = &self.store {
                store.wizard()?;
            }
            // Once promotion is admitted it cannot be cleared, even if the
            // following durable barrier fails. Authority remains disabled.
            self.archive.wizard_game = true;
        }
        self.flush()?;
        self.wizard_enabled = true;
        Ok(())
    }
    /// Trusted read-only wizard query. Sessions additionally authorize the
    /// requesting account before target lookup and publish only private replies.
    pub fn inspect_creature(&self, actor: ActorId) -> Result<CreatureInspectionView, Failure> {
        self.inspect_creature_at(&self.presentation_boundary(), actor, 0)
    }
    pub fn inspect_creature_at(
        &self,
        boundary: &PresentationBoundary,
        actor: ActorId,
        display_generation: u64,
    ) -> Result<CreatureInspectionView, Failure> {
        self.require_wizard_authority()?;
        let unavailable = || {
            Failure::new(
                ErrorCode::InvalidAction,
                "Creature inspection is unavailable",
            )
        };
        let game = self.presentation_game(boundary)?;
        let report = crate::creature_view::inspect(game, SimActor(actor.0), display_generation)
            .ok_or_else(unavailable)?;
        report.validate().map_err(|_| {
            Failure::new(
                ErrorCode::InvalidArchive,
                "Creature inspection is inconsistent",
            )
        })?;
        Ok(report)
    }

    /// Trusted runtime tooling. Session queries separately check the recipient,
    /// observer context and revision; this neither journals nor advances time.
    pub fn configure_combat_diagnostics(
        &mut self,
        enabled: bool,
    ) -> Result<CombatDiagnosticsView, Failure> {
        self.require_wizard_authority()?;
        self.combat_diagnostics_enabled = enabled;
        self.game.set_combat_diagnostics(enabled);
        self.inspect_combat_diagnostics(None)
    }

    /// A private numerical page; authorization precedes page availability checks.
    pub fn inspect_combat_diagnostics(
        &self,
        through: Option<u64>,
    ) -> Result<CombatDiagnosticsView, Failure> {
        self.require_wizard_authority()?;
        let report =
            crate::creature_view::combat_diagnostics(&self.game, through).map_err(|error| {
                use crate::creature_view::DiagnosticProjectionError as E;
                match error {
                    E::InvalidPage => Failure::new(
                        ErrorCode::InvalidAction,
                        "Combat diagnostic page is unavailable",
                    ),
                    E::Inconsistent => Failure::new(
                        ErrorCode::InvalidArchive,
                        "Combat diagnostics are inconsistent",
                    ),
                }
            })?;
        report.validate().map_err(|_| {
            Failure::new(
                ErrorCode::InvalidArchive,
                "Combat diagnostics are inconsistent",
            )
        })?;
        Ok(report)
    }

    fn require_wizard_authority(&self) -> Result<(), Failure> {
        if self.wizard_enabled {
            Ok(())
        } else {
            Err(Failure::new(
                ErrorCode::Unauthorized,
                "Wizard authority is required",
            ))
        }
    }

    pub fn wizard_enabled(&self) -> bool {
        self.wizard_enabled
    }
    /// Actors currently loaded in the authoritative game.
    pub fn actors(&self) -> Vec<ActorId> {
        self.game
            .loaded_actor_ids()
            .map(|id| ActorId(id.0))
            .collect()
    }
    pub fn is_ai(&self, actor: ActorId) -> bool {
        self.game.is_ai(SimActor(actor.0))
    }
    /// The actor the scheduler runs next, if any can act.
    pub fn next_actor(&self) -> Option<ActorId> {
        self.game.next_actor().map(|actor| ActorId(actor.0))
    }
    pub fn alive(&self, actor: ActorId) -> bool {
        self.game.alive(SimActor(actor.0))
    }

    pub fn pause_preparation(&mut self, actor: ActorId) -> Result<Option<CommandResult>, Failure> {
        if self.game.is_ai(SimActor(actor.0))
            || self
                .game
                .preparation(SimActor(actor.0))
                .is_none_or(|p| !p.active)
        {
            return Ok(None);
        }
        if let Some(intention) = self
            .game
            .preparation(SimActor(actor.0))
            .and_then(|p| p.intention)
        {
            let source = self
                .history_index
                .intention_admission(intention)
                .ok_or_else(invalid_archive)?;
            let admission = self.archive.records[source].entry.id.clone();
            return self
                .suspend_intention_admission(actor, &admission, None)
                .map(Some);
        }
        self.command(
            "scheduler",
            "server",
            actor,
            &Uuid::new_v4().to_string(),
            &self.branch().clone(),
            Command::PausePreparation,
        )
        .map(Some)
    }

    pub fn next_ai_action(&self) -> Option<(ActorId, Action)> {
        let (actor, action) = self.game.next_ai_action()?;
        let action = adapt::recorded_action(action)?;
        Some((ActorId(actor.0), action))
    }

    /// One AI turn: the actor's decision is admitted and executed in one
    /// candidate and journaled as one record, its own admission.
    pub fn advance_ai(&mut self, actor: ActorId) -> Result<CommandResult, Failure> {
        self.execute_ai_turn(actor, None, None, false)
    }

    pub fn advance_ai_profiled(
        &mut self,
        actor: ActorId,
    ) -> Result<(CommandResult, CommandProfile), Failure> {
        let mut profile = CommandProfile::default();
        let result = self.execute_ai_turn(actor, None, Some(&mut profile), false)?;
        Ok((result, profile))
    }

    /// Private backend freshness: branch plus append-only journal ordinal.
    /// Never use this value as a public presentation generation.
    pub fn causal_boundary(&self, actor: ActorId) -> Result<u64, Failure> {
        if self.game.known_actor_region(SimActor(actor.0)).is_none() {
            return Err(Failure::new(
                ErrorCode::Unauthorized,
                "Actor is unavailable",
            ));
        }
        u64::try_from(self.archive.records.len()).map_err(|_| invalid_archive())
    }
    pub fn presentation_boundary(&self) -> PresentationBoundary {
        PresentationBoundary {
            boundary: self.boundaries.back().expect("committed boundary").clone(),
            branch: self.branch().clone(),
            owner: self.archive.view_salt.clone(),
            wizard_game: self.archive.wizard_game,
        }
    }
    pub(crate) fn item_discoveries(&self, actor: ActorId) -> Vec<ItemDiscoveryView> {
        self.regions.as_ref().map_or_else(Vec::new, |regions| {
            regions
                .item_discoveries(&self.game, SimActor(actor.0))
                .into_iter()
                .map(|(appearance, name)| ItemDiscoveryView { appearance, name })
                .collect()
        })
    }

    pub(crate) fn presentation_game<'a>(
        &self,
        boundary: &'a PresentationBoundary,
    ) -> Result<&'a Game, Failure> {
        if boundary.owner != self.archive.view_salt {
            return Err(Failure::new(
                ErrorCode::Unauthorized,
                "Foreign presentation boundary",
            ));
        }
        Ok(&boundary.boundary.game)
    }
    fn is_current_presentation(&self, boundary: &PresentationBoundary) -> bool {
        self.boundaries
            .back()
            .is_some_and(|current| Arc::ptr_eq(current, &boundary.boundary))
            && boundary.branch == *self.branch()
    }

    /// Private causal event identity, never serialized into presentation tokens.
    #[doc(hidden)]
    pub fn event_history_boundary_at(
        &self,
        boundary: &PresentationBoundary,
    ) -> Result<tor_protocol::EventProvenance, Failure> {
        let (batch, through) = self.presentation_game(boundary)?.event_history_boundary();
        Ok(tor_protocol::EventProvenance { batch, through })
    }
    /// Internal semantic read; generation zero is not issued to a client.
    pub fn observation(&self, actor: ActorId) -> Result<Observation, Failure> {
        self.observation_at(&self.presentation_boundary(), actor, 0)
    }
    pub fn observation_at(
        &self,
        boundary: &PresentationBoundary,
        actor: ActorId,
        display_generation: u64,
    ) -> Result<Observation, Failure> {
        let game = self.presentation_game(boundary)?;
        let view = if self.is_current_presentation(boundary) {
            self.revision_view(actor)?
        } else {
            Arc::new(revision_view(game, actor)?)
        };
        self.adapt_observation_at(boundary, actor, display_generation, &view)
    }

    fn adapt_observation_at(
        &self,
        boundary: &PresentationBoundary,
        actor: ActorId,
        display_generation: u64,
        view: &CachedObservation,
    ) -> Result<Observation, Failure> {
        let mut observation = self.adapt_view_picture(boundary, actor, display_generation, view)?;
        observation.places = self.remembered_place_views(boundary, actor)?;
        Ok(observation)
    }

    /// An observer's remembered places at `boundary`, as presented.
    fn remembered_place_views(
        &self,
        boundary: &PresentationBoundary,
        actor: ActorId,
    ) -> Result<Vec<PlaceView>, Failure> {
        let game = self.presentation_game(boundary)?;
        Ok(game
            .remembered_places(SimActor(actor.0))
            .map(|(location, name, origin)| PlaceView {
                key: adapt::cell_key(&self.archive.view_salt, actor.0, location),
                name: name.into(),
                origin: match origin {
                    tor_simulation::NameOrigin::Invented => PlaceNameOrigin::Invented,
                    tor_simulation::NameOrigin::Authored => PlaceNameOrigin::Authored,
                    tor_simulation::NameOrigin::Player => PlaceNameOrigin::Player,
                },
            })
            .collect())
    }

    fn styled_package(&self) -> Option<&crate::scenario_package::Package> {
        self.archive.scenario.package.as_deref().filter(|p| {
            p.manifest.biome.is_some()
                || p.manifest.atmosphere.is_some()
                || p.manifest
                    .zones
                    .values()
                    .any(|z| z.biome.is_some() || z.atmosphere.is_some())
                || p.manifest
                    .scripting
                    .as_ref()
                    .is_some_and(|s| s.dress_region.is_some())
        })
    }

    /// Everything in a picture except remembered places: a function of the
    /// retained view, the archive (salt, terrain), the observer, the branch
    /// and the display generation alone.
    fn adapt_view_picture(
        &self,
        boundary: &PresentationBoundary,
        actor: ActorId,
        display_generation: u64,
        view: &CachedObservation,
    ) -> Result<Observation, Failure> {
        self.presentation_game(boundary)?;
        let _span = tor_simulation::diagnostics::spans::span("protocol_picture_adaptation");
        #[cfg(test)]
        FULL_PICTURE_ADAPTATIONS.with(|count| count.set(count.get() + 1));
        let package = self.archive.scenario.package.as_deref();
        let terrain = |region: tor_world::RegionId| {
            package
                .and_then(|p| p.region_terrain(region.0))
                .map_or([None, None, None], |t| {
                    [t.floor.clone(), t.wall.clone(), t.door.clone()]
                })
        };
        let styled_package = self.styled_package();
        type StyleCacheKey = (tor_world::RegionId, Option<u8>, Option<[i8; 3]>);
        let mut style_cache: BTreeMap<StyleCacheKey, Option<u8>> = BTreeMap::new();
        let mut cell_styles: Vec<tor_protocol::AtmosphereView> = Vec::new();
        let resolve_location_style = |loc: tor_world::Location,
                                      gravity: Option<[i8; 3]>|
         -> Option<tor_protocol::AtmosphereView> {
            if let Some(world_style) = self.game.style_at(loc) {
                return Some(crate::atmosphere::world_style_to_atmosphere(
                    world_style,
                    gravity,
                ));
            }
            styled_package?.location_atmosphere(loc, gravity)
        };
        let cell_style = |cell: &tor_simulation::CellView| {
            let gravity = crate::atmosphere::observer_unit_gravity(
                view.gravity.at(cell.location),
                cell.frame,
            );
            // Fast path: when World owns region_styles, cache by O(1) style_index_at.
            if let Some(world_idx) = self.game.style_index_at(cell.location) {
                let key = (cell.location.region, Some(world_idx), gravity);
                if let Some(index) = style_cache.get(&key) {
                    return *index;
                }
                let index = self.game.style_at(cell.location).and_then(|ws| {
                    let style = crate::atmosphere::world_style_to_atmosphere(ws, gravity);
                    if let Some(existing) = cell_styles.iter().position(|s| *s == style) {
                        return Some(existing as u8);
                    }
                    if cell_styles.len() >= MAX_CELL_STYLES {
                        return None;
                    }
                    let index = cell_styles.len() as u8;
                    cell_styles.push(style);
                    Some(index)
                });
                if style_cache.len() < MAX_CELL_STYLES {
                    style_cache.insert(key, index);
                }
                return index;
            }
            // Legacy fallback for saves/packages without baked World region_styles.
            let package = styled_package?;
            let style = package.location_atmosphere(cell.location, gravity)?;
            if let Some(existing) = cell_styles.iter().position(|s| *s == style) {
                return Some(existing as u8);
            }
            if cell_styles.len() >= MAX_CELL_STYLES {
                return None;
            }
            let index = cell_styles.len() as u8;
            cell_styles.push(style);
            Some(index)
        };
        let mut observation = self.cell_keys.with(&self.archive.view_salt, actor, |keys| {
            adapt::observation_keyed(
                view.observation.clone(),
                &view.scene,
                keys,
                view.ready,
                &terrain,
                cell_style,
                &self.target_scope(actor),
            )
        });
        // Canonically sort `cell_styles` and remap indices so FOV iteration
        // order never renumbers `cell_styles` or thrashes protocol deltas.
        if cell_styles.len() > 1 {
            let mut order: Vec<usize> = (0..cell_styles.len()).collect();
            order.sort_by(|&a, &b| cell_styles[a].cmp(&cell_styles[b]));
            let mut remap = vec![0u8; cell_styles.len()];
            for (new_idx, &old_idx) in order.iter().enumerate() {
                remap[old_idx] = new_idx as u8;
            }
            let sorted: Vec<_> = order.into_iter().map(|i| cell_styles[i].clone()).collect();
            cell_styles = sorted;
            for cell in &mut observation.visible_cells {
                if let Some(idx) = cell.style {
                    cell.style = Some(remap[usize::from(idx)]);
                }
                for ov in &mut cell.face_overrides {
                    if let Some(idx) = ov.style {
                        ov.style = Some(remap[usize::from(idx)]);
                    }
                }
            }
        }
        observation.level_name = package.and_then(|package| {
            package
                .manifest
                .levels
                .as_ref()?
                .at(
                    view.observation.location.region.0,
                    &package.manifest.procedural_worlds,
                    self.archive.scenario.seed,
                )
                .map(std::borrow::Cow::into_owned)
        });
        observation.atmosphere =
            resolve_location_style(view.observation.location, view.observer_gravity);
        observation.cell_styles = cell_styles;
        observation.charts = view.charts.summaries(
            &self.archive.view_salt,
            actor,
            boundary.branch(),
            display_generation,
        );
        observation.places = Vec::new();
        Ok(observation)
    }
    #[cfg(test)]
    pub(crate) fn picture_adaptation_count() -> usize {
        FULL_PICTURE_ADAPTATIONS.with(|count| count.get())
    }

    /// Resolve a completion against its original item start on this branch.
    /// A missing committed source must not guess from the current inventory.
    fn completed_item_label(
        &self,
        actor: ActorId,
        completion: &tor_simulation::ItemCompletionView,
    ) -> Option<tor_protocol::OutcomeName> {
        let start = self
            .history_index
            .item_start(self.branch(), completion.intention?)?;
        let record = self.archive.records.get(start)?;
        if record.entry.actor != actor {
            return None;
        }
        let JournalContent::IntentionStarted {
            event: crate::journal::Event::ItemStarted { action },
            ..
        } = &record.entry.content
        else {
            return None;
        };
        if adapt::work(action)? != completion.work {
            return None;
        }
        // Preserve the facts captured at the original start. Recipient-level
        // disclosure runs later; settlement discoveries are separate outcomes.
        Some(record.item_presentation.as_ref()?.disclose(true))
    }

    /// Outcome facts derive only from the observer's retained view, the
    /// archive's immutable starts, privacy salt and the observer. The memo is
    /// keyed by the retained view, so an action that leaves the observer's view in
    /// place (an AI admission, a distant step) does not derive them again.
    pub(crate) fn semantic_observation(
        &self,
        actor: ActorId,
    ) -> Result<SemanticObservation, Failure> {
        let boundary = self.presentation_boundary();
        let view = self.revision_view(actor)?;
        let derive = || {
            self.cell_keys.with(&self.archive.view_salt, actor, |keys| {
                adapt::outcome_observation_keyed(
                    &view.observation,
                    &view.scene,
                    keys,
                    view.ready,
                    &self.target_scope(actor),
                    |completion| {
                        if completion.intention.is_some() {
                            tor_protocol::OutcomeCompletionName::Committed(
                                self.completed_item_label(actor, completion),
                            )
                        } else {
                            tor_protocol::OutcomeCompletionName::Observation
                        }
                    },
                )
            })
        };
        let facts = match self.semantic_facts.get(actor, &view) {
            Some(facts) => {
                #[cfg(test)]
                {
                    REUSED_SEMANTIC_FACTS.with(|count| count.set(count.get() + 1));
                    assert_eq!(
                        *facts,
                        adapt::CellKeys::verifying(derive),
                        "memoized facts must equal derived facts"
                    );
                }
                facts
            }
            None => {
                let facts = Arc::new(derive());
                self.semantic_facts.insert(actor, &view, Arc::clone(&facts));
                facts
            }
        };
        Ok(SemanticObservation {
            facts,
            actor,
            boundary,
            view,
        })
    }

    /// A sufficient equality proof only. A failed proof never itself publishes
    /// a change: the caller must compare the ordinary canonical pictures.
    pub(crate) fn semantic_picture_unchanged(
        &self,
        before: &SemanticObservation,
        after: &SemanticObservation,
    ) -> Result<bool, Failure> {
        if before.actor != after.actor
            || before.boundary.branch != after.boundary.branch
            || before.boundary.owner != after.boundary.owner
            || before.boundary.wizard_game != after.boundary.wizard_game
        {
            return Ok(false);
        }
        if (!before.view.gravity.shares_storage(&after.view.gravity)
            || before.view.observer_gravity != after.view.observer_gravity)
            && self.styled_package().is_some()
        {
            return Ok(false);
        }
        let old = self.presentation_game(&before.boundary)?;
        let new = self.presentation_game(&after.boundary)?;
        Ok(old
            .remembered_places(SimActor(before.actor.0))
            .eq(new.remembered_places(SimActor(after.actor.0)))
            && crate::semantic_visual::same_picture_inputs(
                crate::semantic_visual::PictureInputs {
                    observation: &before.view.observation,
                    scene: &before.view.scene,
                    ready: before.view.ready,
                    charts: &before.view.charts,
                },
                crate::semantic_visual::PictureInputs {
                    observation: &after.view.observation,
                    scene: &after.view.scene,
                    ready: after.view.ready,
                    charts: &after.view.charts,
                },
            ))
    }

    /// The internal comparison picture of a capture. Its view-derived part is
    /// memoized by the exact retained view and branch: one action's before
    /// picture is the previous action's after picture of the same view.
    /// Remembered places are always read at the capture's own boundary.
    pub(crate) fn semantic_picture(
        &self,
        capture: &SemanticObservation,
    ) -> Result<Arc<StateView>, Failure> {
        let branch = capture.boundary.branch();
        let places = self.remembered_place_views(&capture.boundary, capture.actor)?;
        let fresh = || -> Result<StateView, Failure> {
            let mut observation =
                self.adapt_view_picture(&capture.boundary, capture.actor, 0, &capture.view)?;
            observation.places = places.clone();
            Ok(StateView {
                snapshot: SnapshotId("internal-unissued".into()),
                wizard_game: capture.boundary.wizard_game,
                revision: 0,
                observation,
            })
        };
        if let Some(picture) = self.semantic_pictures.get(
            capture.actor,
            &capture.view,
            branch,
            capture.boundary.wizard_game,
            &places,
        ) {
            #[cfg(test)]
            {
                REUSED_SEMANTIC_PICTURES.with(|count| count.set(count.get() + 1));
                let fresh = adapt::CellKeys::verifying(fresh)?;
                assert_eq!(*picture, fresh, "memoized picture must equal a fresh one");
            }
            return Ok(picture);
        }
        let picture = Arc::new(fresh()?);
        self.semantic_pictures.insert(
            capture.actor,
            &capture.view,
            branch.clone(),
            Arc::clone(&picture),
        );
        Ok(picture)
    }

    #[cfg(test)]
    pub(crate) fn prepared_detection_charts(
        &self,
        actor: ActorId,
    ) -> Result<Arc<crate::chart_view::PreparedCharts>, Failure> {
        self.prepared_detection_charts_at(&self.presentation_boundary(), actor)
    }
    pub(crate) fn presented_mapping_at(
        &self,
        boundary: &PresentationBoundary,
        actor: ActorId,
        saved: Option<&tor_simulation::chart_history::SavedMappingKey>,
    ) -> Result<Option<tor_simulation::MappingPresentation>, Failure> {
        let game = self.presentation_game(boundary)?;
        let actor = SimActor(actor.0);
        game.saved_mapping_presentation(actor, saved)
            .map_err(|error| match error {
                tor_simulation::chart::Unavailable::Budget => Failure::new(
                    ErrorCode::ResourceLimit,
                    "Map layout exceeds transfer limits",
                ),
                tor_simulation::chart::Unavailable::Projection => {
                    Failure::new(ErrorCode::InvalidArchive, "Invalid historical map layout")
                }
            })
    }

    pub(crate) fn prepared_detection_charts_at(
        &self,
        boundary: &PresentationBoundary,
        actor: ActorId,
    ) -> Result<Arc<crate::chart_view::PreparedCharts>, Failure> {
        let game = self.presentation_game(boundary)?;
        if self.is_current_presentation(boundary) {
            // The current view already owns this census. Reuse it rather than
            // prepare the same charts again for the first page.
            return Ok(Arc::clone(&self.revision_view(actor)?.charts));
        }
        // Historical capabilities pin rules state, not every chart payload.
        // Reconstruct once for a new transfer; its continuation owns the Arc.
        Ok(Arc::new(crate::chart_view::PreparedCharts::for_game(
            game, actor, false,
        )?))
    }
    pub fn explored_map(
        &self,
        actor: ActorId,
        window: tor_protocol::MapWindow,
    ) -> Result<crate::PreparedMapProjection, Failure> {
        self.explored_map_at(&self.presentation_boundary(), actor, window, true)
    }
    pub fn explored_map_at(
        &self,
        boundary: &PresentationBoundary,
        actor: ActorId,
        window: tor_protocol::MapWindow,
        include_private_item_facts: bool,
    ) -> Result<crate::PreparedMapProjection, Failure> {
        let game = self.presentation_game(boundary)?;
        let normal = tor_protocol::MapWindow::normal();
        if window.validate().is_err()
            || !normal.contains(window.min)
            || !normal.contains(window.max)
        {
            return Err(Failure::new(
                ErrorCode::InvalidAction,
                "Map window is outside the current viewport",
            ));
        }
        let scene = game
            .capture_observation_scene_shared(SimActor(actor.0))
            .map_err(|_| invalid_archive())?;
        let simulation_window = |window: tor_protocol::MapWindow| tor_simulation::MapWindow {
            min: tor_world::Position {
                x: window.min.x,
                y: window.min.y,
                z: window.min.z,
            },
            max: tor_world::Position {
                x: window.max.x,
                y: window.max.y,
                z: window.max.z,
            },
        };
        let projection = game
            .project_explored_map_region(
                SimActor(actor.0),
                &scene,
                simulation_window(window),
                simulation_window(normal),
            )
            .map_err(|_| Failure::new(ErrorCode::InvalidAction, "Invalid map window"))?;
        if projection.appearance_limited {
            return Err(Failure::new(
                ErrorCode::ResourceLimit,
                "Map appearance exceeds its response budget",
            ));
        }
        Ok(crate::PreparedMapProjection {
            cells: projection
                .cells
                .into_iter()
                .map(|c| {
                    crate::map_memory::wire_cell(
                        c,
                        &self.archive.view_salt,
                        actor,
                        include_private_item_facts,
                    )
                })
                .collect(),
            complete: projection.complete,
            ambiguous: projection.ambiguous,
            limited: projection.limited,
            work: projection.work,
            root: game.map_knowledge_root(SimActor(actor.0)),
        })
    }
    pub fn map_projection_is_current(
        &self,
        actor: ActorId,
        prepared: &crate::PreparedMapProjection,
    ) -> bool {
        self.game.has_actor(SimActor(actor.0))
            && self
                .game
                .map_knowledge_is_current(SimActor(actor.0), &prepared.root)
    }
    fn revision_view(&self, actor: ActorId) -> Result<Arc<CachedObservation>, Failure> {
        self.observations.view(&self.game, actor)
    }

    /// The assets an actor's client may soon need: those of the themes of
    /// every region within one portal hop beyond what's kept loaded around
    /// it, from the package's structure alone, never from what the regions
    /// hold. A game that doesn't stream keeps every region loaded, so its
    /// palette covers the whole package. `None` when the scenario names no
    /// assets.
    pub fn palette(&self, actor: ActorId) -> Option<std::collections::BTreeSet<String>> {
        let package = self
            .archive
            .scenario
            .package
            .as_deref()
            .filter(|p| p.has_assets())?;
        let region = self.palette_region(actor)?;
        Some(match &self.regions {
            Some(regions) => regions.palette(package, tor_world::RegionId(region)),
            None => package.palette(
                package
                    .index
                    .regions
                    .iter()
                    .flat_map(|r| package.region_themes(r.id).unwrap_or(&[])),
            ),
        })
    }

    /// The region an actor's palette is forecast from. A palette depends on
    /// nothing else, so clients recompute it only when this changes.
    pub fn palette_region(&self, actor: ActorId) -> Option<u64> {
        self.game
            .known_actor_region(SimActor(actor.0))
            .map(|region| region.0)
    }

    pub fn travel_route(
        &self,
        actor: ActorId,
        destination: &str,
    ) -> Result<Vec<tor_simulation::TravelStep>, Failure> {
        let unavailable = || {
            Failure::new(
                ErrorCode::InvalidAction,
                "Travel destination or known route is unavailable",
            )
        };
        let location = self
            .game
            .known_cells(SimActor(actor.0))
            .find(|&cell| adapt::cell_key(&self.archive.view_salt, actor.0, cell) == destination)
            .ok_or_else(unavailable)?;
        self.game
            .travel_route(SimActor(actor.0), location)
            .map_err(|_| unavailable())
    }

    /// Internal semantic state only. Service issues its own display generation
    /// and opaque snapshot capability through state_at, never this sentinel.
    pub fn state(&self, actor: ActorId) -> Result<StateView, Failure> {
        self.state_at(&self.presentation_boundary(), actor, 0)
    }
    pub fn state_at(
        &self,
        boundary: &PresentationBoundary,
        actor: ActorId,
        display_generation: u64,
    ) -> Result<StateView, Failure> {
        Ok(StateView {
            snapshot: SnapshotId("internal-unissued".into()),
            wizard_game: boundary.wizard_game,
            revision: display_generation,
            observation: self.observation_at(boundary, actor, display_generation)?,
        })
    }

    pub fn history(
        &self,
        actor: ActorId,
        user: &str,
        before: Option<&EntryId>,
        limit: usize,
    ) -> Result<HistoryPage, Failure> {
        self.history_branch(actor, user, self.branch(), before, limit)
    }

    pub fn history_branch(
        &self,
        actor: ActorId,
        user: &str,
        branch: &BranchId,
        before: Option<&EntryId>,
        limit: usize,
    ) -> Result<HistoryPage, Failure> {
        self.history_for_session(actor, user, branch, before, limit, AccessRole::Spectator)
    }

    /// The trusted attachment role governs player-only histories and item wording.
    pub(crate) fn history_for_session(
        &self,
        actor: ActorId,
        user: &str,
        branch: &BranchId,
        before: Option<&EntryId>,
        limit: usize,
        role: AccessRole,
    ) -> Result<HistoryPage, Failure> {
        self.causal_boundary(actor)?;
        let player = role != AccessRole::Spectator;
        let viewer = crate::history_index::Viewer {
            actor,
            user,
            player,
        };
        if limit == 0 || limit > MAX_HISTORY_PAGE {
            return Err(Failure::new(
                ErrorCode::InvalidRequest,
                "Invalid history page size",
            ));
        }
        let end = match before {
            Some(id) => {
                let position = self.history_index.find(id).ok_or_else(invalid_anchor)?;
                let record = &self.archive.records[position];
                let entry = &record.entry;
                #[cfg(test)]
                HISTORY_RECORD_VISITS.with(|visits| visits.set(visits.get() + 1));
                if &entry.branch != branch
                    || !(entry.visible_to(actor, user)
                        || record.extra_history_cue_visible_to(actor)
                        || self.history_index.has_refusal(viewer, branch, position)
                        || self
                            .history_index
                            .has_character_private(viewer, branch, position))
                {
                    return Err(invalid_anchor());
                }
                position
            }
            None => self.archive.records.len(),
        };
        let (positions, older) = self.history_index.page(viewer, branch, end, limit);
        #[cfg(test)]
        HISTORY_RECORD_VISITS.with(|visits| visits.set(visits.get() + positions.len()));
        Ok(HistoryPage {
            entries: positions
                .iter()
                .filter_map(|&position| {
                    let record = &self.archive.records[position];
                    let private_reason = match record.entry.content {
                        JournalContent::IntentionFailed {
                            refusal: Some(detail),
                            ..
                        } if self
                            .history_index
                            .recorded_refusal_visible_to(viewer, branch, position) =>
                        {
                            Some(detail.player_message().into_owned())
                        }
                        JournalContent::TravelStopped { obstruction, .. }
                            if self
                                .history_index
                                .has_character_private(viewer, branch, position) =>
                        {
                            Some(format!("Travel stopped: {}.", obstruction.description()))
                        }
                        _ => None,
                    };
                    let mut narration = record.narration_for_actor(actor, player);
                    // Most rows have no committed failure facts. Only consult
                    // the private index once we find a fact for this character.
                    let mut feedback = record
                        .committed_action_feedback()
                        .filter(|fact| viewer.player && fact.recipient().0 == actor.0)
                        .peekable();
                    let can_read_feedback = feedback.peek().is_some()
                        && self
                            .history_index
                            .has_character_private(viewer, branch, position);
                    let mut feedback = feedback.take_while(|_| can_read_feedback).peekable();
                    let has_primary_reason = private_reason.is_some();
                    let visible = record.entry.visible_to(actor, user);
                    let disclosed = visible
                        .then(|| self.disclose_entry(&record.entry))
                        .flatten();
                    let mut entry = if let Some(entry) = disclosed {
                        entry
                    } else if record.entry.audience == Audience::Actor
                        && !narration.is_empty()
                        && (visible || record.accepts_extra_history_cue_for(actor))
                    {
                        // A literal cue can be visible when the action is not:
                        // e.g. our Identify or another actor's movement. Keep
                        // the cursor but disclose no action or targeting data.
                        HistoryEntry {
                            id: record.entry.id.clone(),
                            branch: record.entry.branch.clone(),
                            actor,
                            tick: record.after_tick,
                            author: Author::Backend {
                                component: "perception".into(),
                            },
                            audience: Audience::Actor,
                            content: HistoryContent::Narration {},
                            narration: Vec::new(),
                        }
                    } else if has_primary_reason || feedback.peek().is_some() {
                        HistoryEntry {
                            id: record.entry.id.clone(),
                            branch: record.entry.branch.clone(),
                            actor,
                            tick: record.after_tick,
                            author: if has_primary_reason {
                                record.entry.author.clone()
                            } else {
                                Author::Backend {
                                    component: "resolution".into(),
                                }
                            },
                            audience: Audience::Private,
                            content: HistoryContent::PrivateNarration {
                                recipient: user.to_owned(),
                            },
                            narration: Vec::new(),
                        }
                    } else {
                        return None;
                    };
                    // Committed reasons already have a per-recipient bound. Reserve
                    // space for them in the authorized History row, dropping only
                    // trailing ordinary cues if both groups fill the page. A private
                    // fact must not displace a spectator's public narration.
                    let ordinary_lines = narration.len();
                    let limit = tor_protocol::MAX_HISTORY_NARRATION_LINES;
                    let reasons =
                        private_reason.into_iter().chain(feedback.map(|fact| {
                            match fact {
                        tor_simulation::scripting::CommittedActionFeedback::StrikeUnavailable {
                            strike,
                            reason,
                            ..
                        } => tor_protocol::describe_unavailable_strike(
                            "You",
                            *strike,
                            reason.map(adapt::strike_unavailable_reason),
                        ),
                        tor_simulation::scripting::CommittedActionFeedback::Interrupted {
                            reason,
                            ..
                        } => describe_action_interruption(reason),
                    }
                        }));
                    narration.extend(reasons.take(limit));
                    let overflow = narration.len().saturating_sub(limit);
                    if overflow != 0 {
                        drop(narration.drain(ordinary_lines - overflow..ordinary_lines));
                    }
                    if let (Some(recorded), HistoryContent::Action { event, .. }) = (
                        record
                            .item_presentation
                            .as_ref()
                            .filter(|_| player && record.entry.actor == actor),
                        &entry.content,
                    ) {
                        let name = recorded.disclose(true);
                        Record::add_recorded_item_line(&mut narration, event, recorded.kind, &name);
                    }
                    entry.narration = narration;
                    Some(entry)
                })
                .collect(),
            older_before: older.then(|| self.archive.records[positions[0]].entry.id.clone()),
        })
    }

    /// Look up a previously accepted request without repeating its effects.
    ///
    /// The lookup key is `(user, request_id)` across frontends and connections.
    /// `Ok(None)` means no accepted receipt exists; a hit must also match the
    /// original actor, branch and complete internal command or returns
    /// [`ErrorCode::RequestConflict`]. The caller authenticates and authorizes
    /// receipt access before calling; this method performs no role/control check.
    ///
    /// An accepted receipt may still be in the unsaved tail. It survives restart
    /// only when its journal prefix is durable. A hit is not a save barrier.
    pub fn retry(
        &self,
        user: &str,
        actor: ActorId,
        request_id: &str,
        branch: &BranchId,
        command: &Command,
    ) -> Result<Option<CommandResult>, Failure> {
        self.retry_matching(user, actor, request_id, branch, |original| {
            original == command
        })
    }

    fn retry_matching(
        &self,
        user: &str,
        actor: ActorId,
        request_id: &str,
        branch: &BranchId,
        matches: impl FnOnce(&Command) -> bool,
    ) -> Result<Option<CommandResult>, Failure> {
        let Some(&index) = self.receipts.get(&(user.into(), request_id.into())) else {
            return Ok(None);
        };
        let record = &self.archive.records[index];
        let receipt = record
            .receipt
            .as_ref()
            .expect("receipt index only contains client records");
        if receipt.actor != actor || &receipt.branch != branch || !matches(&receipt.command) {
            return Err(Failure::new(
                ErrorCode::RequestConflict,
                "Request ID was already used for another command",
            ));
        }
        Ok(Some(CommandResult {
            entry: record.entry.clone(),
            duplicate: true,
            intention_failure: None,
            pickup_landing: None,
            item_handling_basis: None,
        }))
    }

    /// Apply one trusted internal journal command, or return its exact accepted retry.
    ///
    /// `user` and `actor` are caller-authorized identities; `frontend` is only
    /// attribution. These are not wire commands: session authority, opaque-target
    /// resolution and public input generations belong to [`Service`](crate::Service).
    /// The internal command determines whether this boundary admits queued work,
    /// performs an action or makes another journaled change.
    ///
    /// After wizard-mode and identity checks, matching receipts are returned before
    /// current branch/causal-boundary checks. Reusing `(user, request_id)` for a
    /// different actor, branch or command returns [`ErrorCode::RequestConflict`].
    /// A fresh command validates and admits its private candidate before publishing;
    /// failure does not publish that candidate. Success is acceptance, not a disk
    /// barrier: use [`flush`](Self::flush) for durability.
    pub fn command(
        &mut self,
        user: &str,
        frontend: &str,
        actor: ActorId,
        request_id: &str,
        branch: &BranchId,
        command: Command,
    ) -> Result<CommandResult, Failure> {
        self.apply_command_profiled(
            &Receipt {
                user: user.into(),
                frontend: frontend.into(),
                actor,
                request_id: request_id.into(),
                branch: branch.clone(),
                command,
            },
            None,
            None,
        )
    }

    /// Trusted backend issuance path. Unlike wire requests, this caller owns an
    /// immutable presentation handle and explicitly binds its chosen snapshot ID.
    /// Raw receipt identity remains unchanged; retries precede handle freshness.
    #[allow(clippy::too_many_arguments)]
    pub fn command_at_presentation(
        &mut self,
        user: &str,
        frontend: &str,
        actor: ActorId,
        request_id: &str,
        branch: &BranchId,
        command: Command,
        boundary: &PresentationBoundary,
    ) -> Result<CommandResult, Failure> {
        let receipt = Receipt {
            user: user.into(),
            frontend: frontend.into(),
            actor,
            request_id: request_id.into(),
            branch: branch.clone(),
            command,
        };
        if let Some(result) = self.resolve_receipt(&receipt)? {
            return Ok(result);
        }
        let game = self.presentation_game(boundary)?;
        if boundary.branch() != branch || game.known_actor_region(SimActor(actor.0)).is_none() {
            return Err(invalid_anchor());
        }
        let anchor = match &receipt.command {
            Command::Annotate {
                anchor: Anchor::State { snapshot },
                ..
            } => crate::journal::RecordedAnchor::State {
                snapshot: snapshot.clone(),
                boundary: boundary.entry().cloned(),
            },
            Command::Annotate {
                anchor: Anchor::Entry { id },
                ..
            } => crate::journal::RecordedAnchor::Entry { id: id.clone() },
            _ => return self.apply_command(&receipt, None),
        };
        self.command_with_annotation(&receipt, anchor)
    }

    /// Execute the production command path while collecting phase diagnostics.
    pub fn command_profiled(
        &mut self,
        user: &str,
        frontend: &str,
        actor: ActorId,
        request_id: &str,
        branch: &BranchId,
        command: Command,
    ) -> Result<(CommandResult, CommandProfile), Failure> {
        let started = Instant::now();
        let counts = tor_simulation::diagnostics::work_counts();
        let mut profile = CommandProfile::default();
        let result = self.apply_command_profiled(
            &Receipt {
                user: user.into(),
                frontend: frontend.into(),
                actor,
                request_id: request_id.into(),
                branch: branch.clone(),
                command,
            },
            None,
            Some(&mut profile),
        )?;
        profile.authoritative_total = started.elapsed();
        let after = tor_simulation::diagnostics::work_counts();
        profile.perception_calls = after.observations - counts.observations;
        profile.scene_calls = after.scenes - counts.scenes;
        Ok((result, profile))
    }

    /// (retained records, retained rewind boundaries), without cloning either.
    pub fn profile_counts(&self) -> (usize, usize) {
        (self.archive.records.len(), self.boundaries.len())
    }

    /// Offline aggregate of loaded finite claims. This is deliberately absent
    /// from client wire views and measured ordinary command paths.
    pub fn profile_finite_claims(
        &self,
    ) -> Result<tor_simulation::diagnostics::FiniteClaimProfile, Failure> {
        self.game
            .profile_finite_claims()
            .map_err(|_| storage_failure())
    }

    /// Attach a detached, seeded fixture to a new, exclusively locked save.
    /// Setup persists before any timed ordinary command can publish state.
    pub fn attach_profile_save(self, path: impl AsRef<Path>) -> Result<Self, Failure> {
        self.attach_profile_save_with_policy(path, crate::SavePolicy::default())
    }
    pub fn attach_profile_save_with_policy(
        mut self,
        path: impl AsRef<Path>,
        policy: crate::SavePolicy,
    ) -> Result<Self, Failure> {
        if self.path.is_some() {
            return Err(storage_failure());
        }
        let (path, lock) = crate::storage::JournalLock::acquire(path.as_ref())?;
        if path.exists() {
            return Err(storage_failure());
        }
        let sources = self.unsaved_sources()?;
        let records = self
            .regions
            .as_ref()
            .map(|regions| regions.encoded_resident())
            .transpose()?
            .unwrap_or_default();
        let (store, _, _, saved) = crate::storage::Store::open(
            &path,
            || Ok((self.archive.clone(), sources, records)),
            policy,
            lock.clone(),
        )?;
        if let Some(package) = &mut self.archive.scenario.package {
            let isolated = Arc::make_mut(package);
            isolated.sources = isolated.sources.independent();
            isolated.attach_persisted_inputs(store.source_reader(), None);
            if let Some(regions) = &mut self.regions {
                regions.bind_package_inputs(package.clone());
            }
        }
        // Records evicted once a checkpoint writes them are read back from it.
        if let Some(regions) = &mut self.regions {
            regions.attach_disk(store.clone());
            regions.set_saved(saved);
        }
        self.path = Some(path);
        self.lock = Some(lock);
        self.store = Some(store);
        Ok(self)
    }

    /// Measure the current compressed checkpoint without allocating its encoded
    /// payload or writing a save. Includes capture, deduplication and serialization;
    /// intended for offline diagnostics, outside measured action intervals. The
    /// production 64 MiB writer limit remains enforced independently.
    pub fn profile_checkpoint_encoding(&self) -> Result<(u64, Duration), Failure> {
        self.profile_checkpoint_size(true)
    }

    /// Measure logical JSON size before compression, without allocating a payload.
    /// Use this for state-size comparisons and budgets independent of compression.
    pub fn profile_checkpoint_json_encoding(&self) -> Result<(u64, Duration), Failure> {
        self.profile_checkpoint_size(false)
    }

    /// Count one pending frozen Plan's logical JSON bytes without allocating an
    /// encoded payload or recapturing operands. Offline diagnostics only: this
    /// exposes no plan fields and belongs outside measured command intervals.
    pub fn profile_frozen_plan_json_encoding(
        &self,
        actor: ActorId,
    ) -> Result<Option<(u64, Duration)>, Failure> {
        let Some(preparation) = self.game.preparation(SimActor(actor.0)) else {
            return Ok(None);
        };
        struct Counter(u64);
        impl std::io::Write for Counter {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0 += bytes.len() as u64;
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let started = Instant::now();
        let mut counter = Counter(0);
        serde_json::to_writer(&mut counter, &preparation.plan).map_err(|_| storage_failure())?;
        Ok(Some((counter.0, started.elapsed())))
    }

    fn profile_checkpoint_size(&self, compressed: bool) -> Result<(u64, Duration), Failure> {
        struct Counter(u64);
        impl std::io::Write for Counter {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0 += bytes.len() as u64;
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let start = Instant::now();
        let snapshot = Checkpoint::capture_candidate(
            &Candidate::capture(self),
            self.archive.records.len(),
            self.archive.wizard_game,
        );
        let encoded = snapshot.encode(
            self.store
                .as_ref()
                .map(|store| store.save_id())
                .unwrap_or("00000000-0000-0000-0000-000000000000"),
            self.archive.records.len() as u64,
        );
        if !encoded
            .record_expansion_within_limit()
            .map_err(|_| storage_failure())?
        {
            return Err(storage_failure());
        }
        let mut counter = Counter(0);
        if compressed {
            // The stored frame is its fixed header followed by the zstd body.
            counter.0 = crate::storage::codec::FRAME_HEADER_LEN as u64;
            crate::storage::checkpoint_codec::write_json(&encoded, &mut counter)
                .map_err(|_| storage_failure())?;
        } else {
            serde_json::to_writer(&mut counter, &encoded).map_err(|_| storage_failure())?;
        }
        Ok((counter.0, start.elapsed()))
    }

    /// Persist the current archive to a disposable diagnostic target. The returned
    /// duration is complete bootstrap work, not command encoding or physical I/O.
    /// This does not attach the target to the engine or publish state.
    pub fn profile_persistence(&self, path: impl AsRef<Path>) -> Result<BootstrapProfile, Failure> {
        let started = Instant::now();
        let mut candidate = self.diagnostic_copy();
        candidate.path = None;
        candidate.lock = None;
        candidate.store = None;
        let candidate = candidate.attach_profile_save(path)?;
        candidate.flush()?;
        Ok(BootstrapProfile {
            total: started.elapsed(),
            records_serialized: self.archive.records.len(),
        })
    }

    /// Populate an in-memory diagnostic fixture in linear time. Records are
    /// ordinary deterministic wait actions and remain replayable; persistence
    /// is intentionally bypassed so a 10,000-action baseline does not spend its
    /// setup time exercising the quadratic behavior being measured.
    pub fn seed_profile_history(&mut self, count: usize) -> Result<(), Failure> {
        if self.path.is_some() || self.lock.is_some() {
            return Err(Failure::new(
                ErrorCode::InvalidRequest,
                "Only detached fixtures may be seeded",
            ));
        }
        if !self.input_generations.is_empty() {
            return Err(Failure::new(
                ErrorCode::InvalidRequest,
                "Diagnostic seeding cannot run with attached input observers",
            ));
        }
        let start = self.archive.records.len();
        let end = start.checked_add(count).ok_or_else(invalid_archive)?;
        if count > 0 {
            self.observations.replace(BTreeMap::new());
        }
        if count >= REWIND_BOUNDARIES {
            self.boundaries.clear();
        }
        for index in start..end {
            let actor = ActorId(self.game.next_actor().ok_or_else(invalid_archive)?.0);
            let expected_boundary = self.causal_boundary(actor)?;
            let tick = self.game.tick();
            let activation_count = self.game.activation_count();
            let retrieval_before = RetrievalBoundaryState::capture(&self.game);
            self.game.begin_retrieval_transaction();
            let outcome = self
                .game
                .act(SimActor(actor.0), tor_simulation::Action::Wait)
                .map_err(|_| invalid_archive())?;
            // Wait changes only time/readiness. Geometry and navigation are
            // identical; equivalence tests compare the complete Game and every
            // retained boundary against ordinary commands. Never use this
            // shortcut for measured actions or an engine attached to a save.
            let entry = JournalEntry {
                intention_suspensions: Vec::new(),
                intention_ends: Vec::new(),
                id: self.next_entry_id(),
                branch: self.branch().clone(),
                actor,
                tick,
                author: Author::User {
                    user: "bench".into(),
                },
                audience: Audience::Actor,
                content: JournalContent::Action {
                    action: Action::Wait,
                    event: adapt::action_event(outcome).ok_or_else(invalid_archive)?,
                },
            };
            let receipt = Receipt {
                user: "bench".into(),
                frontend: "headless".into(),
                request_id: format!("seed-{index}"),
                actor,
                branch: self.branch().clone(),
                command: Command::Act {
                    expected_boundary,
                    action: Action::Wait,
                },
            };
            let hooks = hook_record(self.game.take_script_report());
            self.append_record(Record {
                item_presentation: None,
                attachment: None,
                retrieval_before,
                retrieval_after: RetrievalBoundaryState::capture(&self.game),
                retrievals: self.game.retrieval_entries().to_vec(),
                before_tick: tick,
                after_tick: self.game.tick(),
                entry: entry.clone(),
                receipt: Some(receipt),
                action_resolution: ActionResolution::Unchanged,
                activations: self
                    .game
                    .activations_since(activation_count)
                    .map_err(|_| invalid_archive())?,
                hooks,
            });
            if end - index <= REWIND_BOUNDARIES {
                self.boundaries.push_back(Arc::new(Boundary {
                    id: Some(entry.id),
                    selectable: true,
                    game: self.game.clone(),
                }));
            }
            retain_boundaries(&mut self.boundaries, |b| b.selectable);
        }
        Ok(())
    }

    fn apply_command(
        &mut self,
        receipt: &Receipt,
        recorded_id: Option<EntryId>,
    ) -> Result<CommandResult, Failure> {
        self.apply_command_profiled(receipt, recorded_id, None)
    }

    fn apply_command_profiled(
        &mut self,
        receipt: &Receipt,
        recorded_id: Option<EntryId>,
        profile: Option<&mut CommandProfile>,
    ) -> Result<CommandResult, Failure> {
        self.apply_command_profiled_with_annotation(receipt, recorded_id, profile, None)
    }
    pub(crate) fn command_with_annotation(
        &mut self,
        receipt: &Receipt,
        anchor: crate::journal::RecordedAnchor,
    ) -> Result<CommandResult, Failure> {
        self.apply_command_profiled_with_annotation(receipt, None, None, Some(anchor))
    }
    fn apply_command_with_annotation(
        &mut self,
        receipt: &Receipt,
        recorded_id: Option<EntryId>,
        annotation: Option<crate::journal::RecordedAnchor>,
    ) -> Result<CommandResult, Failure> {
        self.apply_command_profiled_with_annotation(receipt, recorded_id, None, annotation)
    }
    fn apply_command_profiled_with_annotation(
        &mut self,
        receipt: &Receipt,
        recorded_id: Option<EntryId>,
        mut profile: Option<&mut CommandProfile>,
        annotation: Option<crate::journal::RecordedAnchor>,
    ) -> Result<CommandResult, Failure> {
        let timer = PhaseTimer::start(&profile);
        if let Some(result) = self.resolve_receipt(receipt)? {
            timer.stop(profile, |p| &mut p.request_validation);
            return Ok(result);
        }
        let checked = self.check_request(receipt)?;
        let checked = match annotation {
            Some(anchor) => checked.with_annotation_anchor(anchor)?,
            None => checked,
        };
        timer.stop(profile.as_deref_mut(), |p| &mut p.request_validation);
        self.execute_checked_command(checked, recorded_id, profile)
    }

    /// Consumes metadata checked at this boundary without a callback or yield.
    /// Target/timing validation, candidate execution, persistence admission and
    /// publication remain ordered inside this private operation.
    fn execute_checked_command(
        &mut self,
        checked: command_request::CheckedRequest<'_>,
        recorded_id: Option<EntryId>,
        mut profile: Option<&mut CommandProfile>,
    ) -> Result<CommandResult, Failure> {
        let candidate = self.capture_command_candidate(profile.as_deref_mut());
        self.finish_checked_command(checked, recorded_id, profile, candidate)
    }

    fn capture_command_candidate(&mut self, profile: Option<&mut CommandProfile>) -> Candidate {
        if let (Some(regions), Some(store)) = (&mut self.regions, &self.store) {
            if let Some((on_disk, watermark)) = store.take_written() {
                regions.written(on_disk, watermark);
            }
            regions.appended(store.take_appended());
        }
        let started = Instant::now();
        let mut candidate = Candidate::capture(self);
        candidate.game.begin_retrieval_transaction();
        #[cfg(feature = "read-sets")]
        {
            crate::access_log::begin();
            candidate.recorded = true;
        }
        if let Some(profile) = profile {
            profile.rollback_capture += started.elapsed();
            profile.candidate_captures += 1;
        }
        candidate
    }

    /// Apply/reconcile one action inside a private candidate. A supplied outcome
    /// comes only from an uninterrupted simulation execution against that candidate.
    ///
    /// Ordered phases: choose the before-state observer cohort; execute once and
    /// settle entry; bind event-time receipts; validate projections and refresh
    /// navigation; reconcile attached actors. Nothing here admits a journal or
    /// publishes the candidate. See the action-transition phase contract in
    /// `docs/architecture/simulation-cycle.md` for both callers and failure scope.
    fn resolve_action_transition(
        &mut self,
        candidate: &mut Candidate,
        actor: ActorId,
        action: &Action,
        executed: Option<tor_simulation::ActionOutcome>,
        mut profile: Option<&mut CommandProfile>,
    ) -> Result<tor_simulation::ActionOutcome, Failure> {
        // Phase 1: choose observers against the unchanged authoritative game.
        let mut navigation_refreshed = false;
        let geometry = self.game.geometry_snapshot();
        let started = Instant::now();
        let perception_changed = match action {
            Action::Wait => self.game.wait_changes_perception(SimActor(actor.0)),
            Action::Move { .. }
            | Action::Escape { .. }
            | Action::ChooseGrowthSource { .. }
            | Action::ChooseIntellectExpertise { .. }
            | Action::Purchase { .. }
            | Action::Respec { .. }
            | Action::UseAbility { .. }
            | Action::Equip { .. }
            | Action::Unequip { .. }
            | Action::Ignite { .. }
            | Action::Extinguish { .. }
            | Action::Drink { .. }
            | Action::Eat { .. }
            | Action::Read { .. }
            | Action::Zap { .. }
            | Action::Identify { .. }
            | Action::ExamineTrap { .. }
            | Action::SetDoor { .. }
            | Action::Take { .. }
            | Action::TouchApparentObject { .. }
            | Action::Drop { .. }
            | Action::TransferBatch(_)
            | Action::ReturnPlane => true,
        };
        // A live whole-scope chart can change outside ordinary sight, even on
        // a same-tick wait or condition expiry. The predicate reads only the
        // active marker; the canonical census runs once in revision_view below.
        let mut perception_changed = perception_changed
            || self
                .actors()
                .into_iter()
                .any(|observer| self.game.monster_detection_active(SimActor(observer.0)));
        let mut observers: Vec<_> = self
            .actors()
            .into_iter()
            .filter(|_| perception_changed)
            .collect();
        if let Some(profile) = profile.as_deref_mut() {
            profile.perception += started.elapsed();
        }
        let started = Instant::now();
        // Phase 2: execute exactly once, then finish any private region handoff.
        let already_executed = executed.is_some();
        let step = match executed {
            Some(outcome) => CandidateStep::Settled(outcome),
            None => candidate
                .game
                .act_for_host(SimActor(actor.0), adapt::action(action))
                .map_err(|error| {
                    Failure::disclosed_action_refusal(error)
                        .or_else(|| Failure::simulation_failure(error))
                        .unwrap_or_else(|| {
                            Failure::new(ErrorCode::InvalidAction, "Action is unavailable")
                        })
                })?,
        };
        if let Some(profile) = profile.as_deref_mut().filter(|_| !already_executed) {
            profile.simulation_transition += started.elapsed();
            profile.simulation_transitions += 1;
        }
        let mut outcome = match step {
            CandidateStep::Settled(outcome) => outcome,
            CandidateStep::AwaitingRegions(outcome) => {
                candidate.settle_action_entry(self.regions.as_mut(), profile.as_deref_mut())?;
                outcome
            }
        };
        outcome.next_tick = candidate.game.tick();
        outcome.next_actor = candidate.game.next_actor();
        // A paid projectile may resolve while an otherwise stationary actor
        // waits. Its path is new public event evidence even when the map and
        // perception inputs did not change. Capture each attached observer at
        // this commit boundary; never depend on a later free read to license
        // the flight. Ordinary waits with no new spatial event keep the fast path.
        if !perception_changed
            && candidate.game.event_history_boundary() != self.game.event_history_boundary()
            && candidate
                .game
                .combat_events()
                .iter()
                .any(|event| matches!(event, tor_simulation::combat::CombatEvent::Effect { .. }))
        {
            perception_changed = true;
            observers = self.actors();
        }
        let event_witness = candidate.game.event_observation_witness();
        // Phase 3a: stationary capability changes still own disclosure duties.
        // Stationary waits usually change only tick/readiness. Capability
        // expiry can change disclosed traversal without any geometry change.
        if !perception_changed {
            let started = Instant::now();
            let mut capability_changes = Vec::new();
            for observer in candidate.actors() {
                if self.game.actor_locomotion(SimActor(observer.0))
                    != candidate.game.actor_locomotion(SimActor(observer.0))
                {
                    capability_changes.push(observer);
                }
            }
            if let Some(profile) = profile.as_deref_mut() {
                profile.revision_detection += started.elapsed();
            }
            for observer in capability_changes {
                if let Some(profile) = profile.as_deref_mut() {
                    profile.action_observer_boundaries += 1;
                }
                let started = Instant::now();
                candidate
                    .game
                    .validate_observer_projection(SimActor(observer.0))
                    .map_err(|_| invalid_archive())?;
                if let Some(profile) = profile.as_deref_mut() {
                    profile.action_projection_validated += 1;
                }
                let facts = candidate
                    .game
                    .capture_commit_event_facts(SimActor(observer.0))
                    .map_err(|_| invalid_archive())?;
                candidate
                    .game
                    .record_commit_event_facts(&event_witness, &facts)
                    .map_err(|_| invalid_archive())?;
                if let Some(profile) = profile.as_deref_mut() {
                    profile.action_event_receipts_recorded += 1;
                    profile.perception += started.elapsed();
                }
                let started = Instant::now();
                candidate
                    .game
                    .refresh_navigation_scene(SimActor(observer.0), facts.scene());
                navigation_refreshed = true;
                if let Some(profile) = profile.as_deref_mut() {
                    profile.navigation_refresh += started.elapsed();
                    profile.action_navigation_reviewed += 1;
                }
            }
        }
        // Navigation depends on geometry and each observer's scene, not the
        // action kind or changes to entities/readiness. An unsettled same-tick
        // physics handoff can change disclosure without changing known links.
        let navigation_changed = candidate.game.geometry_snapshot() != geometry;
        // Phase 3b: bind all selected event receipts before dependency validation.
        // Capture event-time authority synchronously, without making presentation
        // DTOs. All receipts bind before the immutable dependency comparison.
        // Only observers whose footprint meets this transition's changes can
        // acquire receipts or change scene, validation or navigation inputs;
        // see `Game::affected_observers`. Changed geometry refreshes everyone.
        // Observers are the authoritative game's actors, so those the
        // candidate still has are all but the ones it removed.
        let (_, removed) = candidate.game.actor_membership_since(&self.game);
        let present: Vec<_> = observers
            .iter()
            .map(|observer| SimActor(observer.0))
            .filter(|observer| removed.binary_search(observer).is_err())
            .collect();
        let affected = if navigation_changed {
            present.clone()
        } else {
            candidate.game.affected_observers(&self.game, &present)
        };
        if !present.is_empty() {
            // The first recorded receipt would bind these; skipped observers
            // must not decide whether that happens.
            candidate
                .game
                .seal_appended_participant_events()
                .map_err(|_| invalid_archive())?;
        }
        #[cfg(debug_assertions)]
        for observer in &present {
            if !affected.contains(observer) {
                assert_observer_unaffected(&self.game, &candidate.game, *observer);
            }
        }
        if let Some(profile) = profile.as_deref_mut() {
            profile.action_observer_boundaries += present.len();
            profile.action_observers_skipped += present.len() - affected.len();
        }
        let mut scenes = Vec::with_capacity(affected.len());
        let perception_started = Instant::now();
        for observer in affected {
            let observer = ActorId(observer.0);
            let old_scene = self
                .game
                .capture_observation_scene_shared(SimActor(observer.0))
                .map_err(|_| invalid_archive())?;
            if let Some(profile) = profile.as_deref_mut() {
                profile.previous_observer_scene_reads += 1;
            }
            let current = candidate
                .game
                .capture_commit_event_facts(SimActor(observer.0))
                .map_err(|_| invalid_archive())?;
            candidate
                .game
                .record_commit_event_facts(&event_witness, &current)
                .map_err(|_| invalid_archive())?;
            if let Some(profile) = profile.as_deref_mut() {
                profile.action_event_receipts_recorded += 1;
            }
            scenes.push((observer, old_scene, current.scene().clone()));
        }
        if let Some(profile) = profile.as_deref_mut() {
            profile.perception += perception_started.elapsed();
        }
        // Phase 4: validate projections, then refresh changed navigation inputs.
        let mut reviewed = Vec::with_capacity(scenes.len());
        for (observer, old_scene, current_scene) in scenes {
            self.game
                .validate_observer_projection(SimActor(observer.0))
                .map_err(|_| invalid_archive())?;
            candidate
                .game
                .validate_observer_projection(SimActor(observer.0))
                .map_err(|_| invalid_archive())?;
            if let Some(profile) = profile.as_deref_mut() {
                profile.action_projection_validated += 1;
            }
            if navigation_changed
                || self.game.actor_locomotion(SimActor(observer.0))
                    != candidate.game.actor_locomotion(SimActor(observer.0))
                || candidate
                    .game
                    .navigation_scene_changed(&old_scene, &current_scene)
            {
                navigation_refreshed = true;
                let started = Instant::now();
                candidate
                    .game
                    .refresh_navigation_scene(SimActor(observer.0), &current_scene);
                if let Some(profile) = profile.as_deref_mut() {
                    profile.navigation_refresh += started.elapsed();
                }
            }
            if let Some(profile) = profile.as_deref_mut() {
                profile.action_navigation_reviewed += 1;
            }
            reviewed.push(SimActor(observer.0));
        }
        candidate
            .game
            .note_observer_footprints(reviewed)
            .map_err(|_| invalid_archive())?;
        if navigation_refreshed {
            if let Some(profile) = profile.as_deref_mut() {
                profile.navigation_refreshes += 1;
            }
        }
        // Phase 5: reconcile membership last; the caller still owns commit.
        candidate.reconcile_actors(&self.game, profile)?;
        Ok(outcome)
    }

    fn finish_checked_command(
        &mut self,
        checked: command_request::CheckedRequest<'_>,
        recorded_id: Option<EntryId>,
        mut profile: Option<&mut CommandProfile>,
        mut candidate: Candidate,
    ) -> Result<CommandResult, Failure> {
        let (receipt, _boundary, annotation) = checked.into_parts();
        let mut action_resolution = ActionResolution::Unchanged;
        let mut tick = self.game.tick();
        let entry_id = recorded_id.unwrap_or_else(|| self.next_entry_id());
        let (author, audience, content) = match &receipt.command {
            Command::ConfirmRogueQuit { .. } => {
                candidate
                    .game
                    .confirm_rogue_quit(SimActor(receipt.actor.0))
                    .map_err(|_| {
                        Failure::new(
                            ErrorCode::InvalidAction,
                            "This run cannot be abandoned here",
                        )
                    })?;
                (
                    Author::User {
                        user: receipt.user.clone(),
                    },
                    Audience::Private,
                    JournalContent::RogueQuit {},
                )
            }
            Command::ResumeIntention { admission, .. }
            | Command::CancelIntention { admission, .. } => {
                let change = match &receipt.command {
                    Command::ResumeIntention { .. } => crate::journal::IntentionChange::Resumed,
                    Command::CancelIntention {
                        step: Some(direction),
                        ..
                    } => crate::journal::IntentionChange::Escaped {
                        direction: *direction,
                    },
                    Command::CancelIntention { step: None, .. } => {
                        crate::journal::IntentionChange::Cancelled
                    }
                    _ => unreachable!("matched intention control"),
                };
                let content = self.prepare_intention_change(
                    &mut candidate,
                    receipt.actor,
                    admission,
                    change,
                )?;
                (
                    Author::User {
                        user: receipt.user.clone(),
                    },
                    Audience::Private,
                    content,
                )
            }
            Command::AdmitIntention { action, .. } => {
                let (action, resolution) =
                    ActionResolution::resolve(&candidate.game, receipt.actor, action);
                action_resolution = resolution;
                let intention = candidate
                    .game
                    .admit_intention(
                        SimActor(receipt.actor.0),
                        adapt::action(&action),
                        tor_simulation::IntentionOrigin::Human,
                    )
                    .map_err(|error| {
                        intention_refusal(&candidate.game, receipt.actor, action.as_ref(), error)
                    })?;
                (
                    Author::User {
                        user: receipt.user.clone(),
                    },
                    Audience::Private,
                    JournalContent::IntentionAdmitted {
                        intention,
                        human_operands: candidate
                            .game
                            .pending_intention(SimActor(receipt.actor.0))
                            .and_then(|queued| queued.human_operands.clone())
                            .ok_or_else(invalid_archive)?,
                        action: action.into_owned(),
                    },
                )
            }
            Command::PausePreparation => {
                let work = candidate
                    .game
                    .pause_preparation(SimActor(receipt.actor.0))
                    .ok_or_else(|| {
                        Failure::new(ErrorCode::InvalidAction, "No active preparation")
                    })?;
                (
                    Author::Backend {
                        component: "scheduler".into(),
                    },
                    Audience::Actor,
                    JournalContent::Action {
                        action: adapt::recorded_action(work.action()).unwrap(),
                        event: crate::journal::Event::PreparationPaused,
                    },
                )
            }
            Command::RenamePlace {
                display_basis: _,
                expected_boundary: _,
                key,
                name,
            } => {
                let location = self
                    .game
                    .remembered_places(SimActor(receipt.actor.0))
                    .find(|(location, ..)| {
                        adapt::cell_key(&self.archive.view_salt, receipt.actor.0, *location) == *key
                    })
                    .map(|(location, ..)| location)
                    .ok_or_else(|| {
                        Failure::new(ErrorCode::InvalidRequest, "Place or name is unavailable")
                    })?;
                candidate
                    .game
                    .rename_place(SimActor(receipt.actor.0), location, name)
                    .map_err(|_| {
                        Failure::new(ErrorCode::InvalidRequest, "Place or name is unavailable")
                    })?;
                (
                    Author::User {
                        user: receipt.user.clone(),
                    },
                    Audience::Actor,
                    JournalContent::PlaceRenamed {
                        key: key.clone(),
                        name: name.clone(),
                    },
                )
            }

            Command::Travel {
                display_basis: _,
                expected_boundary: _,
                destination,
            } => {
                self.travel_route(receipt.actor, destination)?;
                if self.game.next_actor() != Some(SimActor(receipt.actor.0)) {
                    return Err(Failure::new(ErrorCode::InvalidAction, "Actor is not ready"));
                }
                (
                    Author::User {
                        user: receipt.user.clone(),
                    },
                    Audience::Actor,
                    JournalContent::Travel {
                        destination: destination.clone(),
                    },
                )
            }

            Command::Wizard {
                display_basis: _,
                expected_boundary: _,
                operation,
            } => {
                candidate.load_for_wizard(self.regions.as_mut(), operation)?;
                // The preload transition may retain views, but the wizard
                // operation now mutates that boundary (or restores a rewind).
                candidate.observations.clear();
                let result = candidate.apply_wizard(
                    receipt,
                    operation,
                    &entry_id,
                    &self.archive.records,
                    self.regions.as_mut(),
                    self.archive.scenario.package.as_deref(),
                )?;
                tick = candidate.game.tick();
                (
                    Author::User {
                        user: receipt.user.clone(),
                    },
                    Audience::Private,
                    JournalContent::Wizard {
                        operation: operation.clone(),
                        validation: self
                            .archive
                            .scenario
                            .package
                            .as_ref()
                            .map(|p| p.validated && p.state_valid(&candidate.game)),
                        result,
                    },
                )
            }
            Command::Act {
                expected_boundary: _,
                action,
            } => {
                let (action, resolution) =
                    ActionResolution::resolve(&candidate.game, receipt.actor, action);
                action_resolution = resolution;
                let outcome = self.resolve_action_transition(
                    &mut candidate,
                    receipt.actor,
                    &action,
                    None,
                    profile.as_deref_mut(),
                )?;
                (
                    Author::User {
                        user: receipt.user.clone(),
                    },
                    Audience::Actor,
                    JournalContent::Action {
                        action: action.into_owned(),
                        event: adapt::action_event(outcome).ok_or_else(invalid_archive)?,
                    },
                )
            }
            Command::Annotate {
                anchor: _,
                text,
                source,
                audience,
                category,
                attachments,
            } => {
                if !attachments.is_empty() {
                    return Err(invalid_archive());
                }
                let anchor = annotation.as_ref().ok_or_else(invalid_anchor)?;
                self.validate_note(receipt.actor, &receipt.user, *audience, anchor, text)?;
                // An annotation owns no gameplay boundary. Keep the preceding
                // entry evidence with the unchanged authoritative snapshot.
                candidate.game = self.game.clone();
                let author = match source {
                    ClientSource::User => Author::User {
                        user: receipt.user.clone(),
                    },
                    ClientSource::Frontend => Author::Frontend {
                        user: receipt.user.clone(),
                        component: receipt.frontend.clone(),
                    },
                };
                (
                    author,
                    *audience,
                    JournalContent::Annotation {
                        anchor: anchor.clone(),
                        category: *category,
                        text: text.clone(),
                        attachments: Vec::new(),
                    },
                )
            }
        };
        if !matches!(
            receipt.command,
            Command::AdmitIntention { .. }
                | Command::ResumeIntention { .. }
                | Command::CancelIntention { step: None, .. }
                | Command::ConfirmRogueQuit { .. }
        ) {
            let residency = self.residency_for(&candidate);
            candidate.transition(self.regions.as_mut(), profile.as_deref_mut(), residency)?;
        }
        let started = Instant::now();
        if matches!(
            receipt.command,
            Command::Wizard { .. } | Command::CancelIntention { step: Some(_), .. }
        ) {
            candidate.game.refresh_navigation();
            if let Some(profile) = profile.as_deref_mut() {
                profile.navigation_refresh += started.elapsed();
                profile.navigation_refreshes += 1;
            }
        }
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id: entry_id,
            branch: candidate.branch().clone(),
            actor: receipt.actor,
            tick,
            author,
            audience,
            content,
        };
        self.commit_candidate_with_resolution(
            candidate,
            entry,
            Some(receipt.clone()),
            action_resolution,
            profile,
        )
    }

    fn commit_candidate(
        &mut self,
        candidate: Candidate,
        entry: JournalEntry,
        receipt: Option<Receipt>,
        profile: Option<&mut CommandProfile>,
    ) -> Result<CommandResult, Failure> {
        self.commit_candidate_with_resolution(
            candidate,
            entry,
            receipt,
            ActionResolution::Unchanged,
            profile,
        )
    }

    fn capture_item_handling(&self, entry: &JournalEntry) -> Option<ItemHandlingBasis> {
        use crate::journal::Event;
        let action = match &entry.content {
            JournalContent::Action {
                event: Event::ItemStarted { action },
                ..
            }
            | JournalContent::IntentionStarted {
                event: Event::ItemStarted { action },
                ..
            }
            | JournalContent::IntentionContinued {
                event: Event::ItemStarted { action },
                ..
            } => action,
            _ => return None,
        };
        let item = adapt::work(action)?.item()?;
        let basis = self.boundaries.back()?.clone();
        Some(ItemHandlingBasis { item, basis })
    }

    fn capture_item_presentation(
        &self,
        entry: &JournalEntry,
        candidate: &mut Candidate,
    ) -> Option<RecordedItemPresentation> {
        use crate::journal::Event;
        let event = match &entry.content {
            JournalContent::Action { event, .. }
            | JournalContent::IntentionStarted { event, .. }
            | JournalContent::IntentionContinued { event, .. } => event,
            _ => return None,
        };
        let actor = SimActor(entry.actor.0);
        if candidate.game.is_ai(actor) {
            return None;
        }
        if let Event::ItemStarted { action } = event {
            if let JournalContent::IntentionContinued { intention, .. } = &entry.content {
                let source = self.history_index.item_start(&entry.branch, *intention)?;
                let original = self.archive.records.get(source)?;
                return (original.entry.actor == entry.actor)
                    .then(|| original.item_presentation.clone())
                    .flatten();
            }
            let work = crate::adapt::work(action)?;
            let label = crate::adapt::prepared_operand_label(&self.game, actor, work.item()?)?;
            return Some(RecordedItemPresentation::new(
                ItemPresentationKind::Operand,
                label,
            ));
        }
        if !matches!(event, Event::Taken { .. } | Event::Dropped { .. })
            && !(matches!(event, Event::Moved { .. })
                && candidate.game.has_physical_items_underfoot(actor))
        {
            return None;
        }
        let view = if let Some(view) = candidate.observations.get(&entry.actor) {
            Arc::clone(view)
        } else {
            // A transfer's exact observer view is retained for subsequent live
            // delivery; it need not be rebuilt after the journal publishes.
            let view = Arc::new(revision_view(&candidate.game, entry.actor).ok()?);
            candidate
                .observations
                .insert(entry.actor, Arc::clone(&view));
            view
        };
        let (kind, label) = if matches!(event, Event::Moved { .. }) {
            let (label, quantity) = crate::adapt::singular_landing_label(&view.observation)?;
            (ItemPresentationKind::Landing { quantity }, label)
        } else {
            (
                ItemPresentationKind::Operand,
                crate::adapt::transfer_label(&view.observation, event)?,
            )
        };
        Some(RecordedItemPresentation::new(kind, label))
    }

    /// Disclose the committed physical label and the canonical History row's
    /// narration together, so a live attachment retains the same action.
    pub(crate) fn committed_item_presentation(
        &self,
        entry: &HistoryEntry,
        actor: ActorId,
        role: AccessRole,
    ) -> Option<CommittedItemView> {
        let record = self
            .archive
            .records
            .get(self.history_index.find(&entry.id)?)?;
        if record.entry.actor != actor {
            return None;
        }
        let presentation = record.item_presentation.as_ref()?;
        let HistoryContent::Action { event, .. } = &entry.content else {
            return None;
        };
        let player = role != AccessRole::Spectator;
        let label = presentation.disclose(player);
        let mut narration = record.narration_for_actor(actor, player);
        if player {
            Record::add_recorded_item_line(&mut narration, event, presentation.kind, &label);
        }
        Some(CommittedItemView {
            kind: presentation.kind,
            label,
            narration,
        })
    }

    fn commit_candidate_with_resolution(
        &mut self,
        mut candidate: Candidate,
        mut entry: JournalEntry,
        receipt: Option<Receipt>,
        action_resolution: ActionResolution,
        mut profile: Option<&mut CommandProfile>,
    ) -> Result<CommandResult, Failure> {
        if candidate.game.region_transition_pending() {
            return Err(invalid_archive());
        }
        candidate
            .game
            .set_combat_diagnostics(self.combat_diagnostics_enabled);
        let timer = PhaseTimer::start(&profile);
        let changes = intention::derive_intention_changes(
            &self.game,
            &candidate.game,
            &entry,
            candidate.branch() == self.branch(),
        );
        if let Some(profile) = timer.stop(profile.as_deref_mut(), |p| &mut p.intention_derivation) {
            profile.intention_actor_visits += changes.actor_visits;
            profile.intention_candidate_visits += changes.candidate_visits;
            profile.intention_event_visits += changes.event_visits;
        }
        entry.intention_suspensions = changes.suspensions;
        entry.intention_ends = changes.ends;
        // A no-residency-change entry can still create actors. Ordinary actions
        // with no entry keep their existing cost rather than rescan membership.
        if candidate.game.activation_count() != self.game.activation_count() {
            candidate.reconcile_actors(&self.game, profile.as_deref_mut())?;
        }
        let metadata = PhaseTimer::start(&profile);
        // Rewind restores a previous ledger. That restoration is not an entry
        // and must never look like a fresh activation in the new branch.
        let activations = if candidate.branch() == self.branch() {
            candidate
                .game
                .activations_since(self.game.activation_count())
                .map_err(|_| invalid_archive())?
        } else {
            Vec::new()
        };
        if candidate.branch() != self.branch() {
            candidate.game.begin_retrieval_transaction();
        }
        let mut record = Record {
            attachment: None,
            item_presentation: None,
            retrieval_before: RetrievalBoundaryState::capture(&self.game),
            retrieval_after: RetrievalBoundaryState::capture(&candidate.game),
            retrievals: if matches!(entry.content, JournalContent::Annotation { .. }) {
                Vec::new()
            } else {
                candidate.game.retrieval_entries().to_vec()
            },
            before_tick: self.game.tick(),
            after_tick: candidate.game.tick(),
            entry: entry.clone(),
            receipt,
            action_resolution,
            activations,
            hooks: hook_record(candidate.game.take_script_report()),
        };
        let survival = candidate.game.take_survival_diagnostics();
        let start_tick = self.game.tick();
        let branch_changed = candidate.branch() != self.branch();
        // Admission changes queue identity only. Already-built committed views
        // remain valid across this boundary and knowledge can reuse them.
        if entry.content.admission().is_some() {
            candidate.observations = self.observations.snapshot();
        }
        metadata.stop(profile.as_deref_mut(), |p| &mut p.commit_metadata);
        if !matches!(entry.content, JournalContent::Annotation { .. }) {
            let terrain = |region: tor_world::RegionId| {
                self.archive
                    .scenario
                    .package
                    .as_deref()
                    .and_then(|p| p.region_terrain(region.0))
                    .map_or([None, None, None], |t| {
                        [t.floor.clone(), t.wall.clone(), t.door.clone()]
                    })
            };
            candidate.record_explored_knowledge(&self.game, &terrain, profile.as_deref_mut())?;
            candidate.record_observation_knowledge(profile.as_deref_mut())?;
            let timer = PhaseTimer::start(&profile);
            candidate.boundaries.push_back(Arc::new(Boundary {
                id: Some(entry.id.clone()),
                selectable: entry.content.rewindable(),
                game: candidate.game.clone(),
            }));
            retain_boundaries(&mut candidate.boundaries, |b| b.selectable);
            let timed = timer.stop(profile.as_deref_mut(), |p| &mut p.rollback_snapshot);
            if let Some(profile) = timed {
                profile.rollback_snapshots += 1;
            }
        }
        let timer = PhaseTimer::start(&profile);
        record.item_presentation = self.capture_item_presentation(&entry, &mut candidate);
        let item_handling_basis = self.capture_item_handling(&entry);
        let input_generations = self.prepare_input_generations(&candidate, &entry);
        timer.stop(profile.as_deref_mut(), |p| &mut p.input_generation);
        let copied = self.admit(&record, &candidate, profile.as_deref_mut())?;
        let publication = PhaseTimer::start(&profile);
        let preload = candidate.publish(self);
        self.mark_saved(copied);
        if let (Some(profile), Some(preload)) = (profile.as_deref_mut(), preload) {
            profile.preload_jobs += preload.jobs.len();
            profile.preload_regions_expanded += preload.regions_expanded;
            profile.preload_links_examined += preload.links_examined;
        }
        self.append_record(record);
        self.publish_input_generations(input_generations);
        if self.survival_log.is_some() {
            self.emit_survival(serde_json::json!({
                "event":"survival.commit", "start_tick":start_tick, "end_tick":self.game.tick(),
                "actor":entry.actor.0, "branch_changed":branch_changed,
                "flows":survival.unwrap_or_default(),
            }));
        }
        publication.stop(profile, |p| &mut p.publication);
        Ok(CommandResult {
            entry,
            duplicate: false,
            intention_failure: None,
            pickup_landing: None,
            item_handling_basis,
        })
    }

    pub fn annotate_backend(
        &mut self,
        actor: ActorId,
        component: &str,
        anchor: Anchor,
        category: AnnotationCategory,
        text: &str,
    ) -> Result<JournalEntry, Failure> {
        let anchor = match anchor {
            Anchor::Entry { id } => crate::journal::RecordedAnchor::Entry { id },
            Anchor::State { snapshot } => crate::journal::RecordedAnchor::State {
                snapshot,
                boundary: self.presentation_boundary().entry().cloned(),
            },
        };
        self.backend_note(actor, component, anchor, category, text, None)
    }

    fn backend_note(
        &mut self,
        actor: ActorId,
        component: &str,
        anchor: crate::journal::RecordedAnchor,
        category: AnnotationCategory,
        text: &str,
        recorded_id: Option<EntryId>,
    ) -> Result<JournalEntry, Failure> {
        if !valid_label(component) {
            return Err(Failure::new(
                ErrorCode::InvalidAnnotation,
                "Invalid backend component",
            ));
        }
        self.validate_note(actor, "", Audience::Actor, &anchor, text)?;
        let entry = JournalEntry {
            intention_suspensions: Vec::new(),
            intention_ends: Vec::new(),
            id: recorded_id.unwrap_or_else(|| self.next_entry_id()),
            branch: self.branch().clone(),
            actor,
            tick: self.game.tick(),
            author: Author::Backend {
                component: component.into(),
            },
            audience: Audience::Actor,
            content: JournalContent::Annotation {
                anchor,
                category,
                text: text.into(),
                attachments: Vec::new(),
            },
        };
        let record = Record {
            item_presentation: None,
            attachment: None,
            retrieval_before: RetrievalBoundaryState::capture(&self.game),
            retrieval_after: RetrievalBoundaryState::capture(&self.game),
            before_tick: self.game.tick(),
            after_tick: self.game.tick(),
            entry: entry.clone(),
            receipt: None,
            action_resolution: ActionResolution::Unchanged,
            activations: Vec::new(),
            retrievals: Vec::new(),
            hooks: None,
        };
        let copied = self.admit(&record, &Candidate::capture(self), None)?;
        self.mark_saved(copied);
        self.append_record(record);
        if self.survival_log.is_some() {
            self.emit_survival(serde_json::json!({
                "event":"survival.commit", "start_tick":self.game.tick(), "end_tick":self.game.tick(),
                "actor":entry.actor.0, "branch_changed":false,
                "flows":tor_simulation::survival_diagnostics::SurvivalBatch::default(),
            }));
        }
        Ok(entry)
    }

    fn validate_note(
        &self,
        actor: ActorId,
        user: &str,
        audience: Audience,
        anchor: &crate::journal::RecordedAnchor,
        text: &str,
    ) -> Result<(), Failure> {
        self.causal_boundary(actor)?;
        if text.trim().is_empty()
            || text.len() > MAX_NOTE_BYTES
            || text
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err(Failure::new(
                ErrorCode::InvalidAnnotation,
                "Notes require 1Ã¢â‚¬â€œ4096 bytes of plain text",
            ));
        }
        match anchor {
            crate::journal::RecordedAnchor::State { snapshot, boundary } => {
                if !snapshot.is_valid() {
                    return Err(invalid_anchor());
                }
                match boundary {
                    Some(id) => {
                        let index = self.history_index.find(id).ok_or_else(invalid_anchor)?;
                        if self.archive.records[index].entry.branch != *self.branch() {
                            return Err(invalid_anchor());
                        }
                    }
                    None if self.branch() != &self.archive.branch => return Err(invalid_anchor()),
                    None => {}
                }
                Ok(())
            }
            crate::journal::RecordedAnchor::Entry { id } => {
                let position = self.history_index.find(id).ok_or_else(invalid_anchor)?;
                let entry = &self.archive.records[position].entry;
                if &entry.branch != self.branch()
                    || !entry.visible_to(actor, user)
                    || (audience == Audience::Actor && entry.audience == Audience::Private)
                {
                    return Err(invalid_anchor());
                }
                Ok(())
            }
        }
    }

    /// Every record's entry ID, in position order.
    #[cfg(test)]
    pub(crate) fn record_entry_ids(&self) -> Vec<EntryId> {
        self.archive
            .records
            .iter()
            .map(|record| record.entry.id.clone())
            .collect()
    }

    /// The derived ID of the next record this engine appends.
    pub(crate) fn next_entry_id(&self) -> EntryId {
        self.archive
            .entry_keys
            .id(self.archive.records.len() as u64)
    }

    fn append_record(&mut self, record: Record) {
        let position = self.archive.records.len();
        debug_assert_eq!(record.entry.id, self.archive.entry_keys.id(position as u64));
        self.history_index
            .append_record(&record, &self.archive.records);
        if let Some(receipt) = &record.receipt {
            self.receipts
                .insert((receipt.user.clone(), receipt.request_id.clone()), position);
        }
        self.archive.records.push(record);
    }

    // Full history copies are confined to detached diagnostics. Ordinary command
    // transactions use Candidate, which cannot own history or receipt indexes.
    fn diagnostic_copy(&self) -> Self {
        Self {
            recovery: self.recovery.clone(),
            current_branch: self.current_branch.clone(),
            wizard_enabled: self.wizard_enabled,
            combat_diagnostics_enabled: self.combat_diagnostics_enabled,
            survival_log: None,
            boundaries: self.boundaries.clone(),
            game: self.game.clone(),
            archive: self.archive.clone(),

            receipts: self.receipts.clone(),
            observations: ObservationCache::default(),
            semantic_facts: SemanticFactsMemo::default(),
            semantic_pictures: SemanticPictureMemo::default(),
            cell_keys: CellKeyMemo::default(),
            input_generations: InputGenerations::default(),
            history_index: self.history_index.clone(),
            path: self.path.clone(),
            lock: self.lock.clone(),
            store: self.store.clone(),
            regions: self.regions.clone(),
            reclaimer: reclaimer(),
        }
    }

    /// Queue a record, with the region files its command (or earlier ones)
    /// built regions from that the save doesn't have yet. Returns those
    /// regions, for the caller to mark saved once the command publishes.
    fn admit(
        &self,
        record: &Record,
        candidate: &Candidate,
        profile: Option<&mut CommandProfile>,
    ) -> Result<Vec<u64>, Failure> {
        u64::try_from(self.archive.records.len())
            .ok()
            .and_then(|ordinal| ordinal.checked_add(1))
            .ok_or_else(invalid_archive)?;
        // This bounded invariant runs before either persistence enqueue or
        // candidate publication. Rewind's target was validated by apply_wizard;
        // restoring it is not an entry and cannot carry a new receipt batch.
        if !record.valid_action_resolution_at(&self.game)
            || (matches!(
                record.entry.content,
                JournalContent::RogueQuit { .. } | JournalContent::TravelStopped { .. }
            ) && !record.valid_admission())
            || record.retrieval_before != RetrievalBoundaryState::capture(&self.game)
            || record.retrieval_after != RetrievalBoundaryState::capture(&candidate.game)
        {
            return Err(invalid_archive());
        }
        if matches!(
            record.entry.content,
            JournalContent::Wizard {
                operation: WizardOperation::Rewind { .. },
                ..
            }
        ) {
            if !record.retrievals.is_empty() {
                return Err(invalid_archive());
            }
        } else if fold_retrieval_entries(record.retrieval_before.clone(), &record.retrievals)?
            != record.retrieval_after
        {
            return Err(invalid_archive());
        }
        let mut copied = Vec::new();
        if let Some(store) = &self.store {
            let started = Instant::now();
            let mut capture_time = Duration::ZERO;
            let mut captures = 0;
            let sources = match &self.regions {
                Some(regions) => regions.unsaved_sources()?,
                None => Vec::new(),
            };
            copied = sources.iter().map(|(region, _)| *region).collect();
            let history_admission = candidate.game.chart_history_changed(&self.game);
            let references = (&self.archive.entry_keys, self.archive.records.len() as u64);
            store.enqueue_regions(
                record,
                references,
                sources,
                &candidate.made,
                history_admission,
                || {
                    let capture_started = Instant::now();
                    let mut checkpoint = Checkpoint::capture_candidate(
                        candidate,
                        self.archive.records.len() + 1,
                        self.archive.wizard_game,
                    );
                    if let Some(regions) = &self.regions {
                        checkpoint.add_records(regions, &candidate.made);
                    }
                    capture_time = capture_started.elapsed();
                    captures = 1;
                    checkpoint
                },
            )?;
            if let Some(profile) = profile {
                profile.journal_serialization += started.elapsed() - capture_time;
                profile.checkpoint_capture += capture_time;
                profile.checkpoint_captures += captures;
                profile.records_serialized += 1;
            }
        }
        Ok(copied)
    }

    fn mark_saved(&mut self, copied: Vec<u64>) {
        if let Some(regions) = &mut self.regions {
            regions.mark_saved(copied);
        }
    }
}

/// How a settlement inside a command, before its clock has moved, may
/// change residency: it only grows, unless the schedule releases after
/// every command (a period of 0).
fn within_command(
    regions: &Option<&mut crate::regions::Regions>,
    tick: u64,
) -> crate::regions::Residency {
    regions
        .as_ref()
        .map_or(crate::regions::Residency::Grow, |regions| {
            regions.residency_for(tick, tick)
        })
}

/// The region store for a scenario that streams.
pub(crate) fn streaming_regions(
    scenario: &Scenario,
) -> Result<Option<crate::regions::Regions>, Failure> {
    match (&scenario.package, scenario.streaming) {
        (Some(package), Some(streaming)) if scenario.workload_version.is_none() => Ok(Some(
            crate::regions::Regions::new(package.clone(), scenario.seed, streaming)?,
        )),
        (_, None) => Ok(None),
        _ => Err(invalid_archive()),
    }
}

/// A package game with no region built, given default reference points and
/// moved to the regions they need.
fn start_streaming(
    package: &crate::scenario_package::Package,
    seed: u64,
    regions: &mut crate::regions::Regions,
) -> Result<Game, Failure> {
    let mut game = package.start(seed)?;
    let observe = |id: u64| tor_simulation::ReferencePoint {
        target: tor_simulation::ReferenceTarget::Actor(SimActor(id)),
        active_radius: None,
        load_radius: None,
        observes: true,
    };
    // Characters get points by default. A package without combat has no run
    // characters, so its selected character gets one instead.
    let points = game
        .add_default_reference_points()
        .map_err(|_| invalid_archive())?;
    if points.is_empty() && game.reference_points().next().is_none() {
        game.add_reference_point(observe(package.selected))
            .map_err(|_| invalid_archive())?;
    }
    if let Some(arena) = &package.manifest.arena {
        for actor in &arena.participants {
            if *actor != package.selected {
                game.add_reference_point(tor_simulation::ReferencePoint {
                    target: tor_simulation::ReferenceTarget::Actor(SimActor(*actor)),
                    active_radius: Some(0),
                    load_radius: Some(0),
                    observes: false,
                })
                .map_err(|_| invalid_archive())?;
            }
        }
    }
    // So do actors that clients control: their players see from them.
    for actor in package.index.regions.iter().flat_map(|r| &r.actors) {
        if actor.external {
            game.add_reference_point(observe(actor.id))
                .map_err(|_| invalid_archive())?;
        }
    }
    // Declaring a generated region read its file, so replay needs it.
    regions.need_files(
        game.unbuilt_regions()
            .map(|r| r.0)
            .filter(|r| package.declaring_reads_file(*r)),
    );
    let mut made = Vec::new();
    regions.transition_initial(&mut game, &mut made)?;
    package.initialize_selected_character(&mut game)?;
    regions.transition(&mut game, &mut made)?;
    regions.publish(made);
    package.configure_loaded_arena(&mut game)?;
    Ok(game)
}

pub(crate) fn valid_label(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

fn invalid_anchor() -> Failure {
    Failure::new(ErrorCode::InvalidAnchor, "Annotation target is unavailable")
}
/// An arbitrary well-formed ID no derived key produced, for mutation tests.
#[cfg(test)]
fn new_id() -> EntryId {
    EntryId(Uuid::new_v4().to_string())
}

pub(crate) fn storage_failure() -> Failure {
    Failure::new(
        ErrorCode::StorageFailure,
        "Could not commit the game journal",
    )
}
pub(crate) fn invalid_archive() -> Failure {
    Failure::new(
        ErrorCode::InvalidArchive,
        "Unsupported or inconsistent game journal",
    )
}

#[cfg(test)]
mod save_lock_tests {
    use super::*;

    #[test]
    fn last_journal_owner_releases_the_lock_even_if_an_inherited_descriptor_survives() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ownership.db");
        let engine = Engine::open(&path, Scenario::two_room(0)).unwrap();
        let owner = engine.lock.as_ref().unwrap().clone();
        // A descriptor inherited across a process spawn is not another Rust owner.
        let inherited = owner.duplicate_descriptor().unwrap();
        drop(engine);
        assert!(Engine::open(&path, Scenario::two_room(0)).is_err());
        drop(owner);
        let restored = Engine::open(&path, Scenario::two_room(0))
            .expect("last journal owner must release its lock before returning");
        drop(inherited);
        // Closing an old descriptor must not release the replacement owner's lock.
        assert!(Engine::open(&path, Scenario::two_room(0)).is_err());
        drop(restored);
        Engine::open(&path, Scenario::two_room(0)).unwrap();
    }
}

impl Candidate {
    fn rebuild_wizard_creature(
        &mut self,
        actor: SimActor,
        build: tor_simulation::creatures::CreatureBuild,
    ) -> Result<(), Failure> {
        let invalid = |_| {
            Failure::new(
                ErrorCode::InvalidAction,
                "Wizard target or settings are unavailable",
            )
        };
        // Retained terminal evidence is immutable. Active arena edits freeze
        // execution without advancing clocks or refunding paid preparation.
        if self.game.arena_run().is_some() {
            self.game.control_arena(true, 0).map_err(invalid)?;
        }
        self.game.rebuild_creature(actor, build).map_err(invalid)?;
        Ok(())
    }

    fn advance_wizard_creature(
        &mut self,
        actor: ActorId,
        advancement: &crate::journal::CreatureAdvancement,
    ) -> Result<(), Failure> {
        use crate::journal::CreatureAdvancement;
        let invalid = wizard_unavailable;
        let id = SimActor(actor.0);
        let mut build = self.game.creature(id).ok_or_else(invalid)?.build().clone();
        let owner_index = |owner: u64| -> Result<tor_simulation::HdIndex, Failure> {
            owner
                .checked_sub(1)
                .map(tor_simulation::HdIndex)
                .ok_or_else(invalid)
        };
        let purchase_index = |purchase: u16| -> Result<usize, Failure> {
            purchase.checked_sub(1).map(usize::from).ok_or_else(invalid)
        };
        match advancement {
            CreatureAdvancement::AddHitDie { source } => {
                let seed = crate::creature_authoring::actor_health_seed(self.game.seed(), actor.0);
                build.add_hit_die(
                    crate::creature_authoring::hit_die_source(source, build.content().rules())?,
                    seed,
                )
            }
            CreatureAdvancement::Train { owner, skill } => build.train(
                owner_index(*owner)?,
                crate::creature_authoring::skill(skill)?,
            ),
            CreatureAdvancement::IncreaseAttribute { owner, attribute } => build
                .increase_attribute(
                    owner_index(*owner)?,
                    crate::creature_authoring::attribute(attribute)?,
                ),
            CreatureAdvancement::SelectExpertise { owner, expertise } => build.select_expertise(
                owner_index(*owner)?,
                crate::creature_authoring::expertise(expertise, build.content().rules())?,
            ),
            CreatureAdvancement::SelectTalent { owner, talent } => build.select_talent(
                owner_index(*owner)?,
                crate::creature_authoring::talent(talent, build.content().rules())?,
            ),
            CreatureAdvancement::ReplacePurchase {
                owner,
                purchase,
                replacement,
            } => {
                use crate::journal::PurchaseReplacement as R;
                use tor_simulation::creatures::{
                    AdvancementPurchase, PurchaseLocation, PurchaseSelection,
                };
                let point_pool = |value: &str| {
                    tor_simulation::content_ids::PointPoolId::new(value).map_err(|_| invalid())
                };
                let replacement = match replacement {
                    R::Refund {} => None,
                    R::SkillRank { pool, skill } => Some(AdvancementPurchase {
                        id: None,
                        pool: point_pool(pool)?,
                        selection: PurchaseSelection::SkillRank(crate::creature_authoring::skill(
                            skill,
                        )?),
                    }),
                    R::Expertise { pool, expertise } => Some(AdvancementPurchase {
                        id: None,
                        pool: point_pool(pool)?,
                        selection: PurchaseSelection::Expertise(
                            crate::creature_authoring::expertise(
                                expertise,
                                build.content().rules(),
                            )?,
                        ),
                    }),
                    R::Talent { pool, talent } => Some(AdvancementPurchase {
                        id: None,
                        pool: point_pool(pool)?,
                        selection: PurchaseSelection::Talent(crate::creature_authoring::talent(
                            talent,
                            build.content().rules(),
                        )?),
                    }),
                };
                build
                    .preview_replacement(
                        PurchaseLocation {
                            owner: owner_index(*owner)?,
                            index: purchase_index(*purchase)?,
                        },
                        replacement,
                    )
                    .and_then(|preview| build.commit_replacement(preview))
            }
        }
        .map_err(|_| invalid())?;
        self.rebuild_wizard_creature(id, build)
    }

    fn set_wizard_creature_template(
        &mut self,
        actor: ActorId,
        template: &str,
        enabled: bool,
        regions: Option<&crate::regions::Regions>,
    ) -> Result<(), Failure> {
        let invalid = wizard_unavailable;
        let definition = regions
            .and_then(|regions| regions.creature_catalog().template(template))
            .ok_or_else(invalid)?;
        let id = SimActor(actor.0);
        let mut build = self.game.creature(id).ok_or_else(invalid)?.build().clone();
        let mut templates = build.template_ids().to_vec();
        let existing = templates
            .iter()
            .position(|value| value.as_str() == template);
        if enabled {
            if existing.is_some() {
                return Err(invalid());
            }
            templates.push(definition.id.clone());
        } else {
            templates.remove(existing.ok_or_else(invalid)?);
        }
        build.set_templates(templates).map_err(|_| invalid())?;
        self.rebuild_wizard_creature(id, build)
    }

    fn place_wizard_region(
        &mut self,
        region: &crate::journal::RegionView,
        chamber: bool,
    ) -> Result<(), Failure> {
        let invalid = wizard_unavailable;
        // Bound setup and disclosure work independently of wire limits.
        if region.id == 0
            || region.name.is_empty()
            || region.name.len() > 80
            || region.name.chars().any(char::is_control)
            || !(1..=32).contains(&region.width)
            || !(1..=32).contains(&region.depth)
            || !(1..=8).contains(&region.height)
        {
            return Err(invalid());
        }
        let room = tor_world::Region {
            id: tor_world::RegionId(region.id),
            name: region.name.clone(),
            bounds: tor_world::Extent::new(region.width, region.depth, region.height)
                .ok_or_else(invalid)?,
        };
        if chamber {
            self.game.add_chamber(room)
        } else {
            self.game.add_region(room)
        }
        .map_err(|_| invalid())
    }

    fn place_wizard_stock(
        &mut self,
        kind: &WizardItem,
        position: &Position,
    ) -> Result<tor_simulation::ItemId, Failure> {
        let invalid = wizard_unavailable;
        let (name, key) = match kind {
            WizardItem::Token => ("copper token", "item.misc.copper-token"),
            WizardItem::Tablet => ("stone tablet", "item.misc.tablet"),
        };
        let identity: tor_simulation::ItemIdentity =
            key.parse().expect("authored wizard stock key");
        // Wizard stock is ordinary, but a source may reserve one of
        // these identities. A display-name match alone is harmless.
        if self
            .game
            .unique_retrieval_policy()
            .is_some_and(|policy| policy.item.identity == identity)
        {
            return Err(invalid());
        }
        // Created during play, so it takes the region's identities.
        self.game
            .place_item_in_region(adapt::location(*position), identity, name.into())
            .map_err(|_| invalid())
    }

    fn spawn_wizard_creature(
        &mut self,
        selector: &str,
        position: &Position,
        depth: Option<u32>,
        regions: Option<&crate::regions::Regions>,
    ) -> Result<WizardResult, Failure> {
        let invalid = wizard_unavailable;
        let regions = regions.ok_or_else(invalid)?;
        let depth = depth.or_else(|| regions.authored_depth(position.region));
        let recipe = crate::wizard_creatures::resolve(&self.game, regions, selector, depth)?;
        let capacity = |error| {
            if Failure::simulation_failure(error).is_some() {
                Failure::new(
                    ErrorCode::ResourceLimit,
                    "Creature spawn exceeds current simulation capacity; no creature or stock was created",
                )
            } else {
                invalid()
            }
        };
        let (actor, selector, depth, carried_item) = match recipe {
            crate::wizard_creatures::ResolvedCreature::Population {
                profile,
                stage,
                archetype,
                selector,
            } => {
                let (actor, stock) = self
                    .game
                    .spawn_named_population_actor(
                        &profile,
                        &stage,
                        &archetype,
                        depth,
                        adapt::location(*position),
                    )
                    .map_err(capacity)?;
                let item = match stock {
                    Some(tor_simulation::floor_activation::CarriedLootDecision::Carried {
                        item,
                        ..
                    }) => Some(item.0),
                    _ => None,
                };
                (actor, selector, depth, item)
            }
            crate::wizard_creatures::ResolvedCreature::Standalone {
                selector,
                definition,
            } => {
                let actor = self
                    .game
                    .spawn_standalone_creature(
                        &definition.actor,
                        adapt::location(*position),
                        NonZeroU64::new(definition.turn_ticks).ok_or_else(invalid)?,
                        crate::creature_authoring::actor_health_seed,
                    )
                    .map_err(capacity)?;
                (actor, selector, None, None)
            }
        };

        Ok(WizardResult::CreatureSpawned {
            actor: ActorId(actor.0),
            selector,
            depth,
            carried_item,
        })
    }

    fn rewind_wizard(
        &mut self,
        receipt: &Receipt,
        target: &Option<EntryId>,
        entry_id: &EntryId,
        history: &[Record],
    ) -> Result<WizardResult, Failure> {
        let invalid = wizard_unavailable;
        if let Some(id) = target {
            if !history
                .iter()
                .any(|r| &r.entry.id == id && r.entry.visible_to(receipt.actor, &receipt.user))
            {
                return Err(invalid());
            }
        }
        let boundary = self
            .boundaries
            .iter()
            .find(|b| b.selectable && &b.id == target)
            .cloned()
            .ok_or_else(invalid)?;
        if boundary
            .game
            .known_actor_region(SimActor(receipt.actor.0))
            .is_none()
        {
            return Err(invalid());
        }
        let later = std::mem::replace(&mut self.game, boundary.game.clone());
        // Retained futures can still refer to their entities and work;
        // new entities and work must never reuse those identities.
        self.game.continue_identities(&later);
        let from_branch = self.current_branch.clone();
        self.current_branch = BranchId(entry_id.0.clone());
        Ok(WizardResult::Rewound {
            from_branch,
            branch: self.current_branch.clone(),
            tick: self.game.tick(),
            next_actor: ActorId(self.game.next_scheduled_actor().ok_or_else(invalid)?.0),
        })
    }

    fn apply_wizard(
        &mut self,
        receipt: &Receipt,
        operation: &WizardOperation,
        entry_id: &EntryId,
        history: &[Record],
        regions: Option<&mut crate::regions::Regions>,
        package: Option<&crate::scenario_package::Package>,
    ) -> Result<WizardResult, Failure> {
        let invalid = wizard_unavailable;
        let before = self.actors();
        for actor in &before {
            self.game
                .validate_observer_projection(SimActor(actor.0))
                .map_err(|_| invalid_archive())?;
        }
        let result = match operation {
            WizardOperation::RestoreResource { .. } => {
                crate::wizard_resources::execute(&mut self.game, receipt.actor, operation)?
            }
            WizardOperation::ApplyCondition { .. } | WizardOperation::ClearCondition { .. } => {
                crate::wizard_conditions::execute(&mut self.game, receipt.actor, operation)?
            }
            WizardOperation::AdvanceCreature { actor, advancement } => {
                self.advance_wizard_creature(*actor, advancement)?;
                WizardResult::CreatureAdvanced {
                    actor: *actor,
                    advancement: advancement.clone(),
                }
            }
            WizardOperation::SetCreatureTemplate {
                actor,
                template,
                enabled,
            } => {
                self.set_wizard_creature_template(*actor, template, *enabled, regions.as_deref())?;
                WizardResult::CreatureTemplateSet {
                    actor: *actor,
                    template: template.clone(),
                    enabled: *enabled,
                }
            }
            WizardOperation::RemoveCreatureHitDie { actor } => {
                let actor = SimActor(actor.0);
                let mut build = self
                    .game
                    .creature(actor)
                    .ok_or_else(invalid)?
                    .build()
                    .clone();
                build.remove_latest().ok_or_else(invalid)?;
                self.rebuild_wizard_creature(actor, build)?;
                WizardResult::CreatureHitDieRemoved {
                    actor: ActorId(actor.0),
                }
            }
            WizardOperation::ArenaControl { paused, advance } => {
                self.game
                    .control_arena(*paused, *advance)
                    .map_err(|_| invalid())?;
                WizardResult::ArenaControlled {
                    paused: *paused,
                    advance: *advance,
                }
            }
            WizardOperation::SetGravity { region, vector } => {
                self.game
                    .set_gravity(tor_world::RegionId(*region), *vector)
                    .map_err(|_| invalid())?;
                WizardResult::PhysicsSet
            }
            WizardOperation::SetCellGravity { position, vector } => {
                self.game
                    .set_cell_gravity(adapt::location(*position), *vector)
                    .map_err(|_| invalid())?;
                WizardResult::PhysicsSet
            }
            WizardOperation::SetBody {
                actor,
                cells,
                eye,
                mass,
            } => {
                self.game
                    .set_body(
                        SimActor(actor.0),
                        tor_simulation::BodySpec {
                            cells: cells.clone(),
                            eye: *eye,
                            mass: *mass,
                        },
                    )
                    .map_err(|_| invalid())?;
                WizardResult::PhysicsSet
            }
            WizardOperation::SetVelocity { actor, velocity } => {
                self.game
                    .set_actor_velocity(SimActor(actor.0), *velocity)
                    .map_err(|_| invalid())?;
                WizardResult::PhysicsSet
            }
            WizardOperation::ConnectPortal {
                from,
                direction,
                to,
                rotation,
                width,
                height,
            } => {
                self.game
                    .connect_portal_area(
                        tor_world::Passage {
                            from: adapt::location(*from),
                            direction: adapt::simulation_direction(*direction),
                            to: adapt::location(*to),
                        },
                        *rotation,
                        *width,
                        *height,
                    )
                    .map_err(|_| invalid())?;
                WizardResult::Connected
            }

            WizardOperation::PlaceDoor {
                position,
                open,
                height,
            } => {
                let at = adapt::location(*position);
                let clearance = self.game.door_clearance(at);
                let door = self.game.place_door(at, *open, *height).map_err(|_| {
                    let message = if clearance > 0 && clearance < *height {
                        format!("Invalid door placement: at most {clearance} cells tall here")
                    } else {
                        "Invalid door placement".into()
                    };
                    Failure::new(ErrorCode::InvalidAction, &message)
                })?;
                WizardResult::DoorPlaced { door }
            }
            WizardOperation::ConnectArea {
                from,
                direction,
                to,
                quarter_turns,
                width,
                height,
            } => {
                self.game
                    .connect_area(
                        tor_world::Passage {
                            from: adapt::location(*from),
                            direction: adapt::simulation_direction(*direction),
                            to: adapt::location(*to),
                        },
                        *quarter_turns,
                        *width,
                        *height,
                    )
                    .map_err(|_| invalid())?;
                WizardResult::Connected
            }
            WizardOperation::PlaceRoom { region } | WizardOperation::PlaceChamber { region } => {
                let chamber = matches!(operation, WizardOperation::PlaceChamber { .. });
                self.place_wizard_region(region, chamber)?;
                WizardResult::RoomPlaced { region: region.id }
            }
            WizardOperation::Connect {
                from,
                direction,
                to,
                quarter_turns,
            } => {
                self.game
                    .connect(
                        tor_world::Passage {
                            from: adapt::location(*from),
                            direction: adapt::simulation_direction(*direction),
                            to: adapt::location(*to),
                        },
                        *quarter_turns,
                    )
                    .map_err(|_| invalid())?;
                WizardResult::Connected
            }
            WizardOperation::SetPlaceHint { position, present } => {
                self.game
                    .set_place_hint(adapt::location(*position), *present)
                    .map_err(|_| invalid())?;
                WizardResult::PlaceHintSet
            }
            WizardOperation::SetWall { position, wall } => {
                let location = adapt::location(*position);
                let styled = !*wall
                    && (self.game.style_at(location).is_some()
                        || package
                            .and_then(|p| p.location_atmosphere(location, None))
                            .is_some());
                if styled {
                    let bare = tor_world::FaceOverride::bare_exposure();
                    self.game
                        .set_wall_with_exposure(location, false, Some(&bare))
                        .map_err(|_| invalid())?;
                } else {
                    self.game.set_wall(location, *wall).map_err(|_| invalid())?;
                }
                WizardResult::WallSet
            }
            WizardOperation::IdentifyItem { actor, item } => {
                self.game
                    .identify_item(SimActor(actor.0), tor_simulation::ItemId(*item))
                    .map_err(|_| invalid())?;
                WizardResult::ItemIdentified
            }
            WizardOperation::PlaceItem { kind, position } => {
                let item = self.place_wizard_stock(kind, position)?;
                WizardResult::ItemPlaced { item: item.0 }
            }
            WizardOperation::SpawnItem { .. } | WizardOperation::GiveItem { .. } => {
                crate::wizard_items::execute(
                    &mut self.game,
                    regions.as_deref(),
                    receipt.actor,
                    operation,
                )?
            }
            WizardOperation::SpawnCreature {
                selector,
                position,
                depth,
            } => self.spawn_wizard_creature(selector, position, *depth, regions.as_deref())?,
            WizardOperation::SpawnActor {
                position,
                turn_ticks,
            } => {
                let duration = NonZeroU64::new(*turn_ticks).ok_or_else(invalid)?;
                // Created during play, so it takes the region's identities.
                let actor = self
                    .game
                    .spawn_actor_in_region(adapt::location(*position), duration)
                    .map_err(|_| invalid())?;

                WizardResult::ActorSpawned {
                    actor: ActorId(actor.0),
                }
            }
            WizardOperation::Teleport { actor, position } => {
                match self
                    .game
                    .teleport_for_host(SimActor(actor.0), adapt::location(*position))
                    .map_err(|_| invalid())?
                {
                    CandidateStep::Settled(()) => {}
                    CandidateStep::AwaitingRegions(()) => {
                        self.settle_action_entry(regions, None)?;
                    }
                }
                WizardResult::Teleported { actor: *actor }
            }
            WizardOperation::Rewind { target } => {
                return self.rewind_wizard(receipt, target, entry_id, history);
            }
        };
        for actor in before {
            if self.game.has_actor(SimActor(actor.0)) {
                self.game
                    .validate_observer_projection(SimActor(actor.0))
                    .map_err(|_| invalid_archive())?;
            }
        }
        Ok(result)
    }
}

/// The player-facing refusal for an intention the simulation would not admit.
fn intention_refusal(
    game: &Game,
    actor: ActorId,
    action: &Action,
    error: tor_simulation::GameError,
) -> Failure {
    if matches!(action, Action::TransferBatch(_)) {
        if let Some(failure) = Failure::batch_transfer_refusal(error) {
            return failure;
        }
    }
    match error {
        tor_simulation::GameError::ActionRequirement(_)
        | tor_simulation::GameError::InsufficientGrip => {
            Failure::disclosed_action_refusal(error).expect("matched disclosed refusal")
        }
        tor_simulation::GameError::Rule(tor_simulation::abilities::RuleError::MeleeOutOfReach) => {
            Failure::new(
                ErrorCode::InvalidAction,
                "You can't reach that target in melee from here. Try from an open adjacent square.",
            )
        }
        tor_simulation::GameError::StepNeedsSupport => Failure::new(
            ErrorCode::InvalidAction,
            "You need solid ground underfoot to take a step.",
        ),
        tor_simulation::GameError::HeldUpByCreature => Failure::new(
            ErrorCode::InvalidAction,
            "A creature beneath you is holding you up, and there is no free ground to slide to.",
        ),
        tor_simulation::GameError::StairsWhileLevitating => Failure::new(
            ErrorCode::InvalidAction,
            "You are levitating above the stairs. Wait until you reach the ground.",
        ),
        tor_simulation::GameError::ActorBusy
            if matches!(action, Action::Move { .. })
                && game
                    .actor_locomotion(SimActor(actor.0))
                    .is_some_and(|capabilities| capabilities.stationary) =>
        {
            Failure::new(ErrorCode::ActorBusy, "You cannot move while stationary.")
        }
        tor_simulation::GameError::ActorBusy => {
            Failure::new(ErrorCode::ActorBusy, "Intention is unavailable")
        }
        _ => Failure::new(ErrorCode::InvalidAction, "Intention is unavailable"),
    }
}

fn wizard_unavailable() -> Failure {
    Failure::new(
        ErrorCode::InvalidAction,
        "Wizard target or settings are unavailable",
    )
}

#[cfg(test)]
thread_local! {
    static HISTORY_RECORD_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod scaling_tests {
    use super::*;

    #[test]
    fn history_page_work_does_not_scan_other_users_private_entries() {
        for hidden in [16, 256, 4096] {
            let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
            let mut append = |user: &str, request: &str, audience| {
                let snapshot = SnapshotId("history-fixture-genesis".into());
                let receipt = Receipt {
                    user: user.into(),
                    frontend: "history-index".into(),
                    actor: ActorId(1),
                    request_id: request.into(),
                    branch: engine.branch().clone(),
                    command: Command::Annotate {
                        attachments: Vec::new(),
                        anchor: Anchor::State {
                            snapshot: snapshot.clone(),
                        },
                        category: AnnotationCategory::Note,
                        source: ClientSource::User,
                        audience,
                        text: request.into(),
                    },
                };
                engine
                    .command_with_annotation(
                        &receipt,
                        crate::journal::RecordedAnchor::State {
                            snapshot,
                            boundary: None,
                        },
                    )
                    .unwrap()
                    .entry
                    .id
            };
            let first = append("alice", "own-private", Audience::Private);
            let second = append("alice", "public", Audience::Actor);
            for index in 0..hidden {
                append("bob", &format!("hidden-{index}"), Audience::Private);
            }
            let before = HISTORY_RECORD_VISITS.with(|visits| visits.get());
            let page = engine.history(ActorId(1), "alice", None, 1).unwrap();
            assert_eq!(page.entries.len(), 1);
            assert_eq!(page.entries[0].id, second);
            assert_eq!(page.older_before, Some(second.clone()));
            assert_eq!(
                HISTORY_RECORD_VISITS.with(|visits| visits.get()) - before,
                1,
                "private entries: {hidden}"
            );
            let before = HISTORY_RECORD_VISITS.with(|visits| visits.get());
            let page = engine
                .history(ActorId(1), "alice", Some(&second), 1)
                .unwrap();
            assert_eq!(page.entries[0].id, first);
            assert_eq!(page.older_before, None);
            assert_eq!(
                HISTORY_RECORD_VISITS.with(|visits| visits.get()) - before,
                2
            );
        }
    }
    use tor_test_support::performance::Trace;

    fn checked_action(engine: &mut Engine, actor: ActorId, action: Action, request: usize) {
        let before: Vec<_> = engine
            .actors()
            .into_iter()
            .map(|id| {
                (
                    id,
                    engine.causal_boundary(id).unwrap(),
                    engine.revision_view(id).unwrap(),
                )
            })
            .collect();
        let mut reference = engine.game.clone();
        let result = engine.command(
            "oracle",
            "test",
            actor,
            &format!("action-{request}"),
            &engine.branch().clone(),
            Command::Act {
                expected_boundary: engine.causal_boundary(actor).unwrap(),
                action: action.clone(),
            },
        );
        let expected = reference.act(SimActor(actor.0), adapt::action(&action));
        assert_eq!(result.is_ok(), expected.is_ok());
        if expected.is_ok() {
            reference.refresh_navigation();
            // The full-view oracle must also commit the appearances disclosed
            // by those views, as the ordinary Engine transaction does.
            let terrain = |region: tor_world::RegionId| {
                engine
                    .archive
                    .scenario
                    .package
                    .as_deref()
                    .and_then(|p| p.region_terrain(region.0))
                    .map_or([None, None, None], |t| {
                        [t.floor.clone(), t.wall.clone(), t.door.clone()]
                    })
            };
            for observer in engine.actors() {
                let view = revision_view(&reference, observer).unwrap();
                reference
                    .record_explored_observation(
                        SimActor(observer.0),
                        &crate::map_memory::inputs(&view.observation, &terrain),
                        &view.scene,
                    )
                    .unwrap();
            }
        }
        assert_eq!(
            engine.game, reference,
            "optimized navigation must equal a full refresh"
        );
        for (id, boundary, _old) in before {
            assert_eq!(
                engine.causal_boundary(id).unwrap(),
                boundary + u64::from(result.is_ok())
            );
        }
    }

    #[test]
    fn optimized_decisions_match_full_views_and_navigation_for_every_actor() {
        let trace = Trace::load();
        for (regions, actors) in [(8, 1), (8, 8), (256, 8)] {
            let mut engine =
                Engine::memory(Scenario::performance(42, regions, actors).unwrap()).unwrap();
            let mut secondary = 0;
            let mut request = 0;
            for step in trace.steps(regions) {
                while engine.game.next_actor() != Some(SimActor(1)) {
                    let actor = ActorId(engine.game.next_actor().unwrap().0);
                    let action = if actor == ActorId(2) {
                        let action = trace.secondary[secondary % trace.secondary.len()]
                            .resolve(&engine.state(actor).unwrap());
                        secondary += 1;
                        engine.decode_action(actor, &action).unwrap()
                    } else {
                        Action::Wait
                    };
                    checked_action(&mut engine, actor, action, request);
                    request += 1;
                }
                let action = step.resolve(&engine.state(ActorId(1)).unwrap());
                let action = engine.decode_action(ActorId(1), &action).unwrap();
                checked_action(&mut engine, ActorId(1), action, request);
                request += 1;
            }
        }
    }

    #[test]
    fn rejected_transactions_preserve_receipts_history_boundaries_and_shared_state() {
        let directory = tempfile::tempdir().unwrap();
        let policy = crate::SavePolicy {
            max_pending_bytes: 1,
            ..Default::default()
        };
        let mut engine = Engine::open_with_policy(
            directory.path().join("rejected.db"),
            Scenario::two_room(42),
            policy,
        )
        .unwrap();
        let game = engine.game.clone();
        let branch = engine.branch().clone();
        let command = Command::Act {
            expected_boundary: 0,
            action: Action::Move {
                direction: Direction::East,
            },
        };
        for _ in 0..2 {
            assert_eq!(
                engine
                    .command(
                        "p",
                        "test",
                        ActorId(1),
                        "retryable",
                        &branch,
                        command.clone()
                    )
                    .unwrap_err()
                    .code,
                ErrorCode::StorageFailure
            );
            assert_eq!(engine.game, game);
            assert!(engine.receipts.is_empty() && engine.archive.records.is_empty());
            assert_eq!(engine.boundaries.len(), 1);
            assert_eq!(engine.causal_boundary(ActorId(1)).unwrap(), 0);
        }
    }
}
#[cfg(test)]
mod frozen_plan_profile_tests {
    use super::*;

    #[test]
    fn ordered_strike_plan_byte_profile_is_exact_and_read_only() {
        use crate::scenario_package::{Manifest, Package, RegionDef};
        let mut manifest: Manifest = toml::from_str(include_str!(
            "../../../scenarios/tests/interactions/scenario.toml"
        ))
        .unwrap();
        manifest.characters[0].turn_ticks = 150;
        let mut region: RegionDef = toml::from_str(include_str!(
            "../../../scenarios/tests/interactions/regions/1.toml"
        ))
        .unwrap();
        region.actors.push(
            serde_json::from_value(serde_json::json!({
                "id":2,"at":[2,1,0],"turn_ticks":150,"controller":"external",
                "creature":manifest.characters[0].creature
            }))
            .unwrap(),
        );
        let package = Package::from_parts_at(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../scenarios/tests/interactions"),
            manifest,
            vec![region],
            tor_simulation::rules::DEFAULT_RULESET_TOML,
        )
        .unwrap();
        let scenario = Scenario {
            actors: vec![],
            regions: 1,
            package: Some(Arc::new(package)),
            ..Scenario::two_room(42)
        };
        let mut engine = Engine::memory(scenario).unwrap();
        let actor = ActorId(1);
        assert!(engine
            .profile_frozen_plan_json_encoding(actor)
            .unwrap()
            .is_none());
        engine
            .command(
                "profile",
                "test",
                actor,
                "start",
                &engine.branch().clone(),
                Command::Act {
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
        let expected =
            serde_json::to_vec(&engine.game.preparation(SimActor(1)).unwrap().plan).unwrap();
        let game = engine.game.clone();
        let archive = serde_json::to_vec(&engine.archive).unwrap();
        let counts = tor_simulation::diagnostics::work_counts();
        for _ in 0..2 {
            let (bytes, _) = engine
                .profile_frozen_plan_json_encoding(actor)
                .unwrap()
                .unwrap();
            assert_eq!(bytes, expected.len() as u64);
        }
        assert_eq!(engine.game, game);
        assert_eq!(serde_json::to_vec(&engine.archive).unwrap(), archive);
        let after = tor_simulation::diagnostics::work_counts();
        assert_eq!(after.ability_plans, counts.ability_plans);
        assert_eq!(after.game_clones, counts.game_clones);
        assert_eq!(after.health_derivations, counts.health_derivations);
    }
}

#[cfg(test)]
#[path = "../test_support/public_plan_knowledge.rs"]
mod public_plan_knowledge_tests;

#[cfg(test)]
mod growth_capacity_tests {
    use super::*;
    #[test]
    fn growth_finalization_failure_preserves_operational_and_invariant_categories() {
        use tor_simulation::creatures::{BuildError, CreatureStateError};
        use tor_simulation::GameError;
        for error in [
            BuildError::Arithmetic,
            BuildError::Allocation,
            BuildError::TooManyHitDice,
        ] {
            for error in [
                GameError::Build(error),
                GameError::Creature(CreatureStateError::Build(error)),
                GameError::Growth(CreatureStateError::Build(error)),
            ] {
                let failure = Failure::simulation_failure(error).unwrap();
                assert_eq!(failure.code, ErrorCode::ResourceLimit);
                assert_eq!(failure.message, "Simulation resource capacity exhausted");
            }
        }
        for error in [
            BuildError::InvalidDefinition,
            BuildError::InvalidInteraction,
            BuildError::InvalidHealthRoot,
            BuildError::InvalidOwnership,
        ] {
            let failure =
                Failure::simulation_failure(GameError::Growth(CreatureStateError::Build(error)))
                    .unwrap();
            assert_eq!(failure.code, ErrorCode::InvalidAction);
            assert_eq!(
                failure.message,
                "Simulation state could not be updated; no changes were committed"
            );
            assert!(
                Failure::simulation_failure(GameError::Build(error)).is_none(),
                "ordinary rejected edits retain their existing action policy"
            );
        }
        for error in [
            GameError::Growth(CreatureStateError::BuildEpochExhausted),
            GameError::Creature(CreatureStateError::BuildEpochExhausted),
        ] {
            assert_eq!(
                Failure::simulation_failure(error).unwrap().code,
                ErrorCode::ResourceLimit
            );
        }
    }
    #[test]
    fn entry_identity_exhaustion_is_recoverable_without_disclosing_allocator_state() {
        let failure = Failure::simulation_failure(tor_simulation::GameError::IdentityExhausted)
            .expect("entry allocation capacity must not become an ordinary failed intention");
        assert_eq!(failure.code, ErrorCode::ResourceLimit);
        assert_eq!(failure.message, "Simulation resource capacity exhausted");
    }

    #[test]
    fn growth_capacity_error_is_generic_and_contains_no_private_actor_balance() {
        let error = tor_simulation::GameError::Creature(
            tor_simulation::creatures::CreatureStateError::Growth(
                tor_simulation::earned_growth::GrowthError::Arithmetic,
            ),
        );
        let failure = Failure::simulation_failure(error).unwrap();
        assert_eq!(failure.code, ErrorCode::ResourceLimit);
        assert_eq!(failure.message, "Simulation resource capacity exhausted");
        assert!(Failure::simulation_failure(tor_simulation::GameError::UnknownActor).is_none());
    }
}

#[cfg(test)]
mod earned_growth_identity_tests {
    use super::*;
    #[test]
    fn current_archive_and_rules_identity_reject_previous_versions_independently() {
        let engine = Engine::memory(Scenario::two_room(42)).unwrap();
        Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(engine.archive.version, ARCHIVE_VERSION);
        assert_eq!(engine.archive.ruleset, "interactions-v75");
        for (version, ruleset) in [
            (ARCHIVE_VERSION - 1, RULESET),
            (ARCHIVE_VERSION, "interactions-v42"),
            (ARCHIVE_VERSION, "interactions-v56"),
            (ARCHIVE_VERSION, "interactions-v57"),
            (ARCHIVE_VERSION, "interactions-v61"),
            (ARCHIVE_VERSION, "interactions-v62"),
            (ARCHIVE_VERSION, "interactions-v63"),
            (ARCHIVE_VERSION, "interactions-v64"),
            (ARCHIVE_VERSION, "interactions-v65"),
            (ARCHIVE_VERSION, "interactions-v66"),
            (ARCHIVE_VERSION, "interactions-v67"),
            (ARCHIVE_VERSION, "interactions-v68"),
            (ARCHIVE_VERSION, "interactions-v69"),
            (ARCHIVE_VERSION, "interactions-v70"),
            (ARCHIVE_VERSION, "interactions-v74"),
            (ARCHIVE_VERSION, "interactions-v72"),
            (ARCHIVE_VERSION, "interactions-v71"),
        ] {
            let mut previous = engine.archive.clone();
            previous.version = version;
            previous.ruleset = ruleset.into();
            assert_eq!(
                Engine::replay(previous, None, None).unwrap_err().code,
                ErrorCode::InvalidArchive
            );
        }
    }
}

#[cfg(test)]
#[path = "../test_support/growth_capacity_transactions.rs"]
pub(crate) mod growth_capacity_transaction_tests;

#[cfg(test)]
mod playable_rogue_schema_tests {
    use super::*;

    #[test]
    fn current_archive_and_journal_use_compact_canonical_shapes_and_reject_bloat() {
        fn check<T: serde::de::DeserializeOwned + Serialize>(
            value: &T,
            fields: &[&str],
            required: &str,
            omitted_empty: &[(&str, serde_json::Value)],
        ) {
            let original = serde_json::to_value(value).unwrap();
            let bytes = serde_json::to_vec(&original).unwrap();
            crate::storage::codec::strict::<T>(&bytes).unwrap();
            assert_eq!(original.as_object().unwrap().len(), fields.len());
            let positional: Vec<_> = fields
                .iter()
                .map(|field| original.get(*field).unwrap().clone())
                .collect();
            assert!(
                crate::storage::codec::strict::<T>(&serde_json::to_vec(&positional).unwrap())
                    .is_err()
            );
            let mut missing = original.clone();
            assert!(missing.as_object_mut().unwrap().remove(required).is_some());
            assert!(
                crate::storage::codec::strict::<T>(&serde_json::to_vec(&missing).unwrap()).is_err()
            );
            for (field, empty) in omitted_empty {
                assert!(original.get(*field).is_none(), "{field} must be omitted");
                let mut bloated = original.clone();
                bloated[*field] = empty.clone();
                assert!(
                    crate::storage::codec::strict::<T>(&serde_json::to_vec(&bloated).unwrap())
                        .is_err(),
                    "explicit default {field} must fail strict canonical decoding"
                );
            }
            let text = std::str::from_utf8(&bytes).unwrap();
            let duplicate = format!("{{\"{required}\":{},{}", original[required], &text[1..]);
            assert!(crate::storage::codec::strict::<T>(duplicate.as_bytes()).is_err());
        }

        let mut engine = crate::Engine::memory(crate::Scenario::two_room(42)).unwrap();
        engine
            .command(
                "test",
                "headless",
                ActorId(1),
                "activation-shape",
                &engine.branch().clone(),
                crate::journal::Command::Act {
                    expected_boundary: 0,
                    action: crate::journal::Action::Wait,
                },
            )
            .unwrap();
        check(
            &engine.archive,
            &[
                "view_salt",
                "wizard_game",
                "version",
                "ruleset",
                "ruleset_hash",
                "scenario",
                "branch",
                "records",
            ],
            "version",
            &[
                ("initial_activations", serde_json::json!([])),
                ("initial_retrievals", serde_json::json!([])),
            ],
        );
        assert_eq!(engine.archive.records.len(), 1);
        check(
            &engine.archive.records[0],
            &["before_tick", "after_tick", "entry", "receipt"],
            "before_tick",
            &[
                ("activations", serde_json::json!([])),
                ("retrievals", serde_json::json!([])),
                ("retrieval_before", serde_json::json!(null)),
                ("retrieval_after", serde_json::json!(null)),
                (
                    "action_resolution",
                    serde_json::json!({"kind": "unchanged"}),
                ),
            ],
        );
    }

    #[test]
    fn rogue_quit_is_one_private_non_turn_record_across_journal_and_checkpoint_reopen() {
        use super::JournalContent;
        use crate::journal::{Action, Command};
        use crate::{Engine, SavePolicy, Scenario};
        use tor_protocol::{ActorId, Audience, ErrorCode};
        use tor_simulation::run_policy::RogueEnding;

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/rogue");
        let stock = crate::scenario_package::load(&root, 42, None, false).unwrap();
        let scratch = tempfile::tempdir().unwrap();
        let actor = ActorId(1);
        for interval in [0, 1] {
            let path = scratch.path().join(format!("quit-{interval}.db"));
            let policy = SavePolicy {
                checkpoint_interval: interval,
                ..Default::default()
            };
            let mut engine =
                Engine::open_with_policy(&path, stock.clone(), policy.clone()).unwrap();
            let branch = engine.branch().clone();
            engine
                .command(
                    "owner",
                    "quit-test",
                    actor,
                    "paid-wait",
                    &branch,
                    Command::Act {
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        action: Action::Wait,
                    },
                )
                .unwrap();
            for _ in 0..64 {
                let next = engine.next_actor().unwrap();
                if next == actor {
                    break;
                }
                assert!(engine.is_ai(next));
                engine.advance_ai(next).unwrap();
            }
            assert_eq!(engine.next_actor(), Some(actor));
            engine.flush().unwrap();
            drop(engine);
            // An ordinary save and close must not finalize the playable run.
            let mut engine =
                Engine::open_with_policy(&path, Scenario::two_room(0), policy).unwrap();
            assert!(engine.rogue_run_report(actor).is_none());
            let boundary = engine.causal_boundary(actor).unwrap();
            let before = engine.game.clone();
            let refusal = engine
                .command(
                    "owner",
                    "quit-test",
                    actor,
                    "stale-quit",
                    &branch,
                    Command::ConfirmRogueQuit {
                        expected_boundary: boundary.checked_sub(1).unwrap(),
                    },
                )
                .unwrap_err();
            assert_eq!(refusal.code, ErrorCode::StaleRevision);
            assert_eq!(engine.game, before);
            assert_eq!(engine.causal_boundary(actor).unwrap(), boundary);
            let command = Command::ConfirmRogueQuit {
                expected_boundary: boundary,
            };
            let first = engine
                .command(
                    "owner",
                    "quit-test",
                    actor,
                    "quit",
                    &branch,
                    command.clone(),
                )
                .unwrap();
            assert!(!first.duplicate);
            assert_eq!(first.entry.content, JournalContent::RogueQuit {});
            assert_eq!(first.entry.audience, Audience::Private);
            assert_eq!(first.entry.tick, before.tick());
            assert_eq!(engine.game.tick(), before.tick());
            assert_eq!(engine.causal_boundary(actor).unwrap(), boundary + 1);
            let report = engine.rogue_run_report(actor).unwrap();
            assert_eq!(report.ending, RogueEnding::Quit);
            assert_eq!(report.deepest_floor.unwrap().get(), 1);
            assert_eq!(report.death_tax(), Some(0));
            assert_eq!(report.gold(), report.final_score());
            assert!(report.items().unwrap().len() > 0);
            let snapshot = engine.game.clone();
            let receipt = engine.request_receipt(&first);
            let duplicate = engine
                .command(
                    "owner",
                    "quit-test",
                    actor,
                    "quit",
                    &branch,
                    command.clone(),
                )
                .unwrap();
            assert!(duplicate.duplicate);
            assert_eq!(engine.request_receipt(&duplicate), receipt);
            assert_eq!(engine.game, snapshot);
            for (id, command) in [
                (
                    "second-quit",
                    Command::ConfirmRogueQuit {
                        expected_boundary: boundary + 1,
                    },
                ),
                (
                    "move-after",
                    Command::AdmitIntention {
                        expected_boundary: boundary + 1,
                        action: Action::Wait,
                    },
                ),
            ] {
                assert!(engine
                    .command("owner", "quit-test", actor, id, &branch, command)
                    .is_err());
            }
            assert_eq!(engine.game, snapshot);
            assert_eq!(engine.causal_boundary(actor).unwrap(), boundary + 1);
            let record = engine.archive.records.last().unwrap();
            assert!(record.valid_admission());
            let mut invalid = record.clone();
            invalid.entry.audience = Audience::Actor;
            assert!(!invalid.valid_admission());
            let mut invalid = record.clone();
            invalid.receipt.take();
            assert!(!invalid.valid_admission());
            engine.flush().unwrap();
            assert_eq!(engine.save_status().checkpoint_sequence > 0, interval == 1);
            drop(engine);
            let mut reopened = Engine::open(&path, Scenario::two_room(0)).unwrap();
            assert_eq!(
                reopened.recovery_profile().records_replayed > 0,
                interval == 0
            );
            assert_eq!(reopened.game, snapshot);
            let duplicate = reopened
                .command("owner", "quit-test", actor, "quit", &branch, command)
                .unwrap();
            assert!(duplicate.duplicate);
            assert_eq!(reopened.request_receipt(&duplicate), receipt);
            assert_eq!(reopened.causal_boundary(actor).unwrap(), boundary + 1);
        }
    }

    #[test]
    fn rogue_scoring_opts_in_and_reopens_with_only_the_embedded_scenario() {
        use crate::journal::{Action, Command};
        use crate::{Engine, SavePolicy, Scenario};
        use tor_protocol::ActorId;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios");
        let standard = crate::scenario_package::load(&root.join("rogue"), 42, None, false).unwrap();
        let exploration =
            crate::scenario_package::load(&root.join("rogue-exploration"), 42, None, true).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let accounting = |engine: &Engine| {
            let mut shared = tor_simulation::checkpoint::SharedState::default();
            let json = serde_json::to_value(engine.game.checkpoint(&mut shared)).unwrap();
            json["combat"]["run"]["state"].get("scoring").cloned()
        };
        let exploration =
            Engine::open(directory.path().join("exploration.db"), exploration).unwrap();
        assert!(accounting(&exploration).is_none());
        for interval in [0, 1] {
            let path = directory.path().join(format!("score-reopen-{interval}.db"));
            let mut engine = Engine::open_with_policy(
                &path,
                standard.clone(),
                SavePolicy {
                    checkpoint_interval: interval,
                    ..Default::default()
                },
            )
            .unwrap();
            let actor = ActorId(1);
            let before = accounting(&engine).unwrap();
            assert_eq!(before["owner"], 1);
            assert_eq!(before["dungeon"]["rooms_per_floor"], 9);
            assert_eq!(before["dungeon"]["floor_limit"], 1_000_000);
            assert_eq!(before["phase"]["phase"], "playing");
            engine
                .command(
                    "player",
                    "scoring-regression",
                    actor,
                    "ordinary-wait",
                    &engine.branch().clone(),
                    Command::Act {
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        action: Action::Wait,
                    },
                )
                .unwrap();
            engine.flush().unwrap();
            assert_eq!(engine.save_status().checkpoint_sequence > 0, interval == 1);
            drop(engine);
            let reopened = Engine::open(&path, Scenario::two_room(0)).unwrap();
            assert_eq!(accounting(&reopened), Some(before));
            assert_eq!(
                reopened.recovery_profile().records_replayed > 0,
                interval == 0
            );
        }
    }
}

// Shared implementation keeps the standalone diagnostic and test assertions identical.
#[cfg(any(test, feature = "retention-profile"))]
#[path = "retention_profile.rs"]
mod retention_profile;

/// Run one bounded, assertion-checked retention diagnostic in a new save.
/// Development-only; never part of client views or the ordinary server CLI.
#[cfg(feature = "retention-profile")]
#[doc(hidden)]
pub fn run_retention_profile(history: usize, attachments: usize, path: &Path) -> serde_json::Value {
    retention_profile::run(history, attachments, path)
}

#[cfg(test)]
#[path = "retention_tests.rs"]
mod retention_tests;

#[cfg(test)]
mod presentation_boundary_tests {
    use super::*;

    #[test]
    fn bounded_history_preserves_committed_feedback_without_changing_spectator_rows() {
        use tor_protocol::{OutcomeFact, UserMessageSegment};
        use tor_simulation::scripting::{
            ActionInterruptionReason, Audience as ScriptAudience, CommittedActionFeedback,
            MessageSegment, MessageStyle, ScriptMessage, ScriptReport,
        };

        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let actor = ActorId(1);
        let branch = engine.branch().clone();
        engine
            .command(
                "original-user",
                "test",
                actor,
                "wait",
                &branch,
                Command::AdmitIntention {
                    expected_boundary: 0,
                    action: Action::Wait,
                },
            )
            .unwrap();
        let result = engine.execute_next_intention().unwrap().unwrap();
        let position = engine.history_index.find(&result.entry.id).unwrap();
        let record = &mut engine.archive.records[position];
        let JournalContent::IntentionStarted { intention, .. } = record.entry.content else {
            panic!("expected an ordinary resolved action row");
        };

        // This is a projection boundary fixture, not a claim that an
        // ordinary Wait can generate this saturated mix of messages.
        let public: Vec<_> = (0..tor_protocol::MAX_HISTORY_NARRATION_LINES)
            .map(|index| format!("Observed event {index}."))
            .collect();
        record.hooks = Some(ScriptReport {
            gameplay_narration: public
                .iter()
                .map(|line| ScriptMessage {
                    tick: record.after_tick,
                    audience: ScriptAudience::Actor(SimActor(1)),
                    style: MessageStyle::Narration,
                    segments: vec![MessageSegment::Text(line.clone())],
                    private_item_detail: None,
                })
                .collect(),
            ..ScriptReport::default()
        });
        engine.history_index =
            crate::history_index::HistoryIndex::rebuild_records(&engine.archive.records);
        let spectator_history = engine
            .history_for_session(
                actor,
                "original-user",
                &branch,
                None,
                1,
                AccessRole::Spectator,
            )
            .unwrap();

        let report = engine.archive.records[position].hooks.as_mut().unwrap();
        report.committed_action_feedback = vec![
            CommittedActionFeedback::Interrupted {
                actor: SimActor(1),
                intention,
                reason: ActionInterruptionReason::DoorAlreadyClosed,
            },
            CommittedActionFeedback::Interrupted {
                actor: SimActor(1),
                intention,
                reason: ActionInterruptionReason::MutualSightUnavailable,
            },
        ];
        engine.history_index =
            crate::history_index::HistoryIndex::rebuild_records(&engine.archive.records);

        let message_lines = |player| {
            engine
                .transaction_user_messages(&result, actor, player)
                .into_iter()
                .map(|fact| match fact {
                    OutcomeFact::UserMessage { segments, .. } => match segments.as_slice() {
                        [UserMessageSegment::Text(line)] => line.clone(),
                        other => panic!("unexpected segments: {other:?}"),
                    },
                    other => panic!("unexpected fact: {other:?}"),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(message_lines(false), public);
        let player_live = message_lines(true);
        assert_eq!(player_live.len(), public.len() + 2);
        assert_eq!(&player_live[..public.len()], public);
        assert_eq!(player_live[public.len()], "The door is already closed.");

        let page = engine
            .history_for_session(actor, "new-user", &branch, None, 1, AccessRole::Player)
            .unwrap();
        let row = &page.entries[0];
        assert_eq!(row.id, result.entry.id);
        assert_eq!(
            row.narration.len(),
            tor_protocol::MAX_HISTORY_NARRATION_LINES
        );
        assert_eq!(
            &row.narration[public.len() - 2..],
            &player_live[public.len()..]
        );
        assert_eq!(
            &row.narration[..public.len() - 2],
            &public[..public.len() - 2]
        );
        assert_eq!(
            engine
                .history_for_session(
                    actor,
                    "original-user",
                    &branch,
                    None,
                    1,
                    AccessRole::Spectator
                )
                .unwrap(),
            spectator_history,
        );
    }

    #[test]
    fn private_history_composes_authorized_reasons_on_one_row() {
        use tor_simulation::scripting::{
            ActionInterruptionReason, CommittedActionFeedback, ScriptReport,
        };

        for travel_stop in [false, true] {
            let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
            let actor = ActorId(1);
            let branch = engine.branch().clone();
            engine
                .command(
                    "original-user",
                    "test",
                    actor,
                    "wait",
                    &branch,
                    Command::AdmitIntention {
                        expected_boundary: 0,
                        action: Action::Wait,
                    },
                )
                .unwrap();
            let result = engine.execute_next_intention().unwrap().unwrap();
            let position = engine.history_index.find(&result.entry.id).unwrap();
            let record = &mut engine.archive.records[position];
            let JournalContent::IntentionStarted {
                ref admission,
                intention,
                ..
            } = record.entry.content
            else {
                panic!("expected a resolved action linked to its admission");
            };

            // Exercise composition at the projection boundary. Wait is used
            // only to obtain the real admission, receipt and resolution IDs.
            let primary = if travel_stop {
                record.entry.content = JournalContent::TravelStopped {
                    journey: admission.clone(),
                    step: 0,
                    direction: Direction::North,
                    destination: tor_world::Location {
                        region: tor_world::RegionId(1),
                        position: tor_world::Position { x: 1, y: 0, z: 0 },
                    },
                    obstruction: tor_protocol::TravelObstruction::ClosedDoor,
                };
                "Travel stopped: a closed door blocks the way."
            } else {
                record.entry.content = JournalContent::IntentionFailed {
                    admission: admission.clone(),
                    intention,
                    cause: crate::journal::FailureCause::Simulation,
                    refusal: Some(crate::journal::RecordedRefusal::PickupStackCapacity),
                };
                "The destination stack cannot hold the selected amount. Try a smaller amount."
            };
            record.entry.audience = Audience::Private;
            record.hooks = Some(ScriptReport {
                committed_action_feedback: vec![CommittedActionFeedback::Interrupted {
                    actor: SimActor(1),
                    intention,
                    reason: ActionInterruptionReason::MutualSightUnavailable,
                }],
                ..ScriptReport::default()
            });
            engine.history_index =
                crate::history_index::HistoryIndex::rebuild_records(&engine.archive.records);

            let page = |user, role, before| {
                engine.history_for_session(actor, user, &branch, before, 1, role)
            };
            let player = page("original-user", AccessRole::Player, None).unwrap();
            let row = &player.entries[0];
            assert_eq!(row.id, result.entry.id);
            assert_eq!(row.narration.first().map(String::as_str), Some(primary));
            assert_eq!(row.narration.len(), 2);
            assert_eq!(
                row.narration[1],
                describe_action_interruption(&ActionInterruptionReason::MutualSightUnavailable)
            );

            let successor = page("new-user", AccessRole::Player, None).unwrap();
            assert_eq!(successor.entries[0].id, row.id);
            let first_visible = usize::from(!travel_stop);
            assert_eq!(
                successor.entries[0].narration,
                row.narration[first_visible..]
            );

            let spectator = page("original-user", AccessRole::Spectator, None).unwrap();
            assert!(spectator.entries.is_empty());
            assert!(spectator.older_before.is_none());
            assert!(page("original-user", AccessRole::Spectator, Some(&row.id)).is_err());
        }
    }

    #[test]
    fn cell_styles_use_each_cells_gravity_at_the_observed_boundary() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/haunted-chapel");
        let scenario = crate::scenario_package::load(&root, 42, None, false).unwrap();
        let mut engine = Engine::memory(scenario).unwrap();
        let actor = ActorId(1);
        engine.enable_wizard().unwrap();
        let before = engine.presentation_boundary();
        let style_gravity = |view: &Observation, x| {
            let cell = view
                .visible_cells
                .iter()
                .find(|cell| cell.position == (tor_protocol::Position { x, y: 0, z: 0 }))
                .unwrap();
            view.cell_styles[usize::from(cell.style.unwrap())].gravity
        };
        let baseline = engine.observation_at(&before, actor, 0).unwrap();
        assert_eq!(style_gravity(&baseline, 0), Some([0, 0, -1]));
        assert_eq!(style_gravity(&baseline, 1), Some([0, 0, -1]));

        let set_gravity = |engine: &mut Engine, request_id, x, vector| {
            engine
                .command(
                    "test",
                    "test",
                    actor,
                    request_id,
                    &engine.branch().clone(),
                    Command::Wizard {
                        display_basis: None,
                        expected_boundary: engine.causal_boundary(actor).unwrap(),
                        operation: WizardOperation::SetCellGravity {
                            position: Position {
                                region: 1,
                                x,
                                y: 1,
                                z: 0,
                            },
                            vector,
                        },
                    },
                )
                .unwrap();
        };
        set_gravity(&mut engine, "zero-gravity", 1, [0, 0, 0]);
        let current = engine.observation(actor).unwrap();
        assert_eq!(current.atmosphere.as_ref().unwrap().gravity, Some([0; 3]));
        assert_eq!(style_gravity(&current, 0), Some([0; 3]));
        assert_eq!(style_gravity(&current, 1), Some([0, 0, -1]));
        assert_eq!(engine.observation_at(&before, actor, 0).unwrap(), baseline);

        let before_sideways = engine.semantic_observation(actor).unwrap();
        set_gravity(&mut engine, "sideways-wall", 2, [8, 0, 0]);
        let after_sideways = engine.semantic_observation(actor).unwrap();
        assert!(!engine
            .semantic_picture_unchanged(&before_sideways, &after_sideways)
            .unwrap());
        let current = engine.observation(actor).unwrap();
        assert_eq!(style_gravity(&current, 1), Some([1, 0, 0]));
    }

    #[test]
    fn frozen_presentation_survives_actions_without_durable_display_counters() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let actor = ActorId(1);
        let boundary = engine.presentation_boundary();
        let before = engine.state_at(&boundary, actor, 7).unwrap();
        let authoritative = engine.game.clone();
        assert_eq!(engine.causal_boundary(actor).unwrap(), 0);
        assert_eq!(engine.state_at(&boundary, actor, 7).unwrap(), before);
        assert_eq!(
            engine.game, authoritative,
            "materialization cannot acquire knowledge"
        );
        let branch = engine.branch().clone();
        let (_, profile) = engine
            .command_profiled(
                "test",
                "test",
                actor,
                "wait",
                &branch,
                Command::Act {
                    expected_boundary: 0,
                    action: Action::Wait,
                },
            )
            .unwrap();
        assert_eq!(
            profile.revision_comparisons, 0,
            "causal execution must not compare every actor's display"
        );
        assert_eq!(
            [
                profile.action_observer_boundaries,
                profile.action_event_receipts_recorded,
                profile.action_projection_validated,
                profile.action_navigation_reviewed,
            ],
            [0; 4],
            "an ordinary stationary wait has no affected observer cohort"
        );
        assert_eq!(engine.causal_boundary(actor).unwrap(), 1);
        assert_eq!(
            engine.state_at(&boundary, actor, 7).unwrap(),
            before,
            "an issued boundary never reads a later game"
        );
        assert_eq!(
            engine.state(actor).unwrap().revision,
            0,
            "internal semantic reads do not expose the causal ordinal"
        );
        let mut restored = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(restored.game, engine.game);
        assert_eq!(
            restored.causal_boundary(actor),
            engine.causal_boundary(actor)
        );
        // Private ordinal freshness is exact and independent of any materialization.
        assert_eq!(
            restored
                .command(
                    "test",
                    "test",
                    actor,
                    "stale",
                    &branch,
                    Command::Act {
                        expected_boundary: 0,
                        action: Action::Wait
                    }
                )
                .unwrap_err()
                .code,
            ErrorCode::StaleRevision
        );
        let mut moved = Engine::memory(Scenario::two_room(42)).unwrap();
        let actor_count = moved.actors().len();
        let branch = moved.branch().clone();
        let (_, profile) = moved
            .command_profiled(
                "test",
                "test",
                actor,
                "move",
                &branch,
                Command::Act {
                    expected_boundary: 0,
                    action: Action::Move {
                        direction: Direction::East,
                    },
                },
            )
            .unwrap();
        assert_eq!(profile.revision_comparisons, 0);
        assert_eq!(
            [
                profile.action_observer_boundaries,
                profile.action_event_receipts_recorded,
                profile.action_projection_validated,
                profile.action_navigation_reviewed,
            ],
            [actor_count; 4],
            "each selected observer completes the same causal boundary duties"
        );
        // Every observer shares the mover's region, so none is skipped.
        assert_eq!(profile.action_observers_skipped, 0);
    }

    #[test]
    fn normalized_snapshot_annotation_replays_and_retries_without_token_lookup() {
        let mut engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let actor = ActorId(1);
        let boundary = engine.presentation_boundary();
        let snapshot = SnapshotId("issued-test-snapshot".into());
        let receipt = Receipt {
            user: "test".into(),
            frontend: "test".into(),
            actor,
            request_id: "note".into(),
            branch: engine.branch().clone(),
            command: Command::Annotate {
                attachments: Vec::new(),
                anchor: Anchor::State {
                    snapshot: snapshot.clone(),
                },
                text: "remember this".into(),
                source: ClientSource::User,
                audience: Audience::Private,
                category: AnnotationCategory::Note,
            },
        };
        assert_eq!(
            engine.apply_command(&receipt, None).unwrap_err().code,
            ErrorCode::InvalidAnchor
        );
        let normalized = crate::journal::RecordedAnchor::State {
            snapshot,
            boundary: boundary.entry().cloned(),
        };
        let first = engine
            .command_with_annotation(&receipt, normalized)
            .unwrap();
        let retry = engine.apply_command(&receipt, None).unwrap();
        assert!(retry.duplicate);
        assert_eq!(retry.entry, first.entry);
        assert_eq!(engine.archive.records.len(), 1);
        let replayed = Engine::replay(engine.archive.clone(), None, None).unwrap();
        assert_eq!(replayed.game, engine.game);
        assert_eq!(
            serde_json::to_value(&replayed.archive.records).unwrap(),
            serde_json::to_value(&engine.archive.records).unwrap()
        );
    }
}

#[cfg(test)]
mod semantic_capture_tests {
    use super::*;

    #[test]
    fn compact_event_inputs_match_cold_pictures_without_materializing_them() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/mob-arena");
        for scenario in [
            Scenario::two_room(42),
            crate::scenario_package::load(&root, 42, None, false).unwrap(),
        ] {
            let engine = Engine::memory(scenario).unwrap();
            for actor in engine.actors() {
                FULL_PICTURE_ADAPTATIONS.with(|count| count.set(0));
                let capture = engine.semantic_observation(actor).unwrap();
                assert_eq!(FULL_PICTURE_ADAPTATIONS.with(|count| count.get()), 0);
                assert!(engine
                    .semantic_picture_unchanged(&capture, &capture)
                    .unwrap());
                assert_eq!(FULL_PICTURE_ADAPTATIONS.with(|count| count.get()), 0);
                let full = engine.state(actor).unwrap();
                assert_eq!(
                    *capture.facts,
                    tor_protocol::OutcomeObservation::from(&full.observation)
                );
                assert_eq!(*engine.semantic_picture(&capture).unwrap(), full);
                // A second picture of the same capture shares the first
                // rather than copying it.
                assert!(Arc::ptr_eq(
                    &engine.semantic_picture(&capture).unwrap(),
                    &engine.semantic_picture(&capture).unwrap()
                ));
            }
        }
    }

    #[test]
    fn picture_proof_ignores_clock_but_falls_back_for_disclosed_changes() {
        let engine = Engine::memory(Scenario::two_room(42)).unwrap();
        let before = engine.semantic_observation(ActorId(1)).unwrap();
        let mut after = before.clone();
        Arc::make_mut(&mut after.view).observation.tick += 1;
        assert!(engine.semantic_picture_unchanged(&before, &after).unwrap());
        assert!(!tor_protocol::OutcomeFacts::picture_changed(
            &engine.semantic_picture(&before).unwrap().observation,
            &engine.semantic_picture(&after).unwrap().observation
        ));
        Arc::make_mut(&mut after.view).ready = !before.view.ready;
        assert!(!engine.semantic_picture_unchanged(&before, &after).unwrap());
        assert!(tor_protocol::OutcomeFacts::picture_changed(
            &engine.semantic_picture(&before).unwrap().observation,
            &engine.semantic_picture(&after).unwrap().observation
        ));
    }
}
