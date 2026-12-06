//! Performance diagnostics; JSONL raw samples and distributions, no latency gates.
#[path = "support/benchmark_display.rs"]
mod benchmark_display;
use serde_json::json;
use std::{collections::BTreeMap, hint::black_box, time::Instant};
use tor_client_ascii::{render::Canvas, App};
use tor_client_common::ClientState;
use tor_protocol::{
    decode_response, encode_response, ActorId, HistoryPage, ObservationEncoding, ServerMessage,
    Snapshot, StreamCursor, StreamUpdate, UpdateBody, MAX_RESPONSE_BYTES,
};
use tor_server::{journal::Command, CommandProfile, Engine, Scenario};
use tor_test_support::performance::{Step, Trace, TraceAction};
type Distributions = BTreeMap<(String, String), Vec<f64>>;
fn phases(p: &CommandProfile) -> BTreeMap<String, f64> {
    [
        ("candidate_capture", p.rollback_capture),
        ("checkpoint_capture", p.checkpoint_capture),
        ("simulation", p.simulation_transition),
        ("intention_derivation", p.intention_derivation),
        ("request_validation", p.request_validation),
        ("map_recording", p.map_recording),
        ("commit_metadata", p.commit_metadata),
        ("input_generation", p.input_generation),
        ("navigation", p.navigation_refresh),
        ("perception", p.perception),
        ("revision_comparison", p.revision_detection),
        ("rewind_snapshot", p.rollback_snapshot),
        ("serialization", p.journal_serialization),
        ("write_flush", p.journal_write),
        ("sync", p.journal_sync),
        ("replacement", p.journal_replace),
        ("publication", p.publication),
        ("region_transition", p.region_transition),
        ("region_fallback_read", p.region_acquisition.fallback_read),
        ("region_fallback_build", p.region_acquisition.fallback_build),
        ("authoritative_total", p.authoritative_total),
        (
            "unattributed",
            p.authoritative_total
                .checked_sub(p.exclusive_duration())
                .expect("exclusive phases"),
        ),
    ]
    .into_iter()
    .map(|(name, d)| (name.into(), d.as_secs_f64() * 1000.))
    .collect()
}
fn summarize(case: &str, distributions: Distributions) {
    for ((label, phase), mut values) in distributions {
        values.sort_by(f64::total_cmp);
        let percentile = |p: usize| values[(values.len() * p).div_ceil(100).saturating_sub(1)];
        println!(
            "{}",
            json!({"kind":"summary","case":case,"label":label,"phase":phase,
            "n":values.len(),"mean_ms":values.iter().sum::<f64>()/values.len() as f64,
            "p50_ms":percentile(50),"p95_ms":percentile(95),"max_ms":values.last()})
        );
    }
}
struct Runner {
    engine: Engine,
    app: App,
    canvas: Canvas,
    secondary: usize,
    sequence: u64,
    attempt: usize,
    case: String,
    distributions: Distributions,
    /// Per observation update: complete full envelope bytes, selected envelope bytes, and
    /// whether a delta was sent.
    wire_bytes: Vec<(usize, usize, bool)>,
}
/// Complete response envelope sizes, full observation against selected encoding.
fn summarize_wire(case: &str, mut samples: Vec<(usize, usize, bool)>) {
    if samples.is_empty() {
        return;
    }
    let deltas = samples.iter().filter(|s| s.2).count();
    let (full, sent): (usize, usize) = samples.iter().fold((0, 0), |a, s| (a.0 + s.0, a.1 + s.1));
    samples.sort_by_key(|s| s.1);
    let percentile = |p: usize| samples[(samples.len() * p).div_ceil(100).saturating_sub(1)].1;
    println!(
        "{}",
        json!({"kind":"wire","case":case,"wire_profile_version":2,"n":samples.len(),"deltas":deltas,
        "full_bytes_total":full,"sent_bytes_total":sent,
        "sent_p50_bytes":percentile(50),"sent_p95_bytes":percentile(95),
        "sent_max_bytes":samples.last().unwrap().1})
    );
}
impl Runner {
    fn new(engine: Engine, case: String) -> Self {
        let state = engine.state(ActorId(1)).unwrap();
        let snapshot = Snapshot {
            readiness: tor_protocol::Readiness {
                revision: 0,
                admission: false,
                resume: vec![],
                cancel: vec![],
            },
            context: fixture_context(),
            intentions: Vec::new(),
            actor: ActorId(1),
            branch: engine.branch().clone(),
            cursor: StreamCursor {
                sequence: 0,
                tick: state.observation.tick,
            },
            state: state.into(),
            has_control: false,
            history: HistoryPage {
                entries: vec![],
                older_before: None,
            },
            travel: None,
        };
        let mut app = App::new();
        app.set_state(ClientState::from_snapshot(snapshot).unwrap());
        Self {
            engine,
            app,
            canvas: Canvas::default(),
            secondary: 0,
            sequence: 0,
            attempt: 0,
            case,
            distributions: BTreeMap::new(),
            wire_bytes: Vec::new(),
        }
    }
    fn perform(&mut self, actor: ActorId, step: &Step, cycle: usize, index: usize) {
        let before = self.engine.state(actor).unwrap();
        let action = step.resolve(&before);
        self.execute(
            actor,
            &step.label,
            &step.expected,
            Some(action),
            Some(step),
            before,
            cycle,
            index,
        );
    }
    /// Run one command and record its sample; `step`, when given, verifies
    /// the outcome. A missing action executes the due AI decision internally.
    #[allow(clippy::too_many_arguments)]
    fn execute(
        &mut self,
        actor: ActorId,
        label: &str,
        expected: &str,
        mut action: Option<tor_protocol::Action>,
        step: Option<&Step>,
        before: tor_protocol::StateView,
        cycle: usize,
        index: usize,
    ) {
        let request = format!("sample-{}", self.attempt);
        self.attempt += 1;
        let branch = self.engine.branch().clone();
        let history_start = self.engine.profile_counts().0;
        let before_boundary = self.engine.causal_boundary(actor).unwrap();
        let observer_before = self.engine.state(ActorId(1)).unwrap();
        let before_stamp = self
            .engine
            .event_history_boundary_at(&self.engine.presentation_boundary())
            .unwrap();
        let start = Instant::now();
        let result = match &action {
            Some(action) => self.engine.decode_action(actor, action).and_then(|action| {
                self.engine.command_profiled(
                    "bench",
                    "headless",
                    actor,
                    &request,
                    &branch,
                    Command::Act {
                        expected_boundary: self.engine.causal_boundary(actor).unwrap(),
                        action,
                    },
                )
            }),
            None => self.engine.advance_ai_profiled(actor),
        };
        let command_call_ms = start.elapsed().as_secs_f64() * 1000.;
        let start = Instant::now();
        let after = self.engine.state(actor).unwrap();
        let disclosure_projection_ms = start.elapsed().as_secs_f64() * 1000.;
        if let Err(error) = &result {
            if expected != "blocked" {
                println!(
                    "{}",
                    json!({"kind":"failure","case":self.case,
                    "history_end":history_start,"error":format!("{error:?}"),
                    "save_status":self.engine.save_status(),
                    "current_checkpoint_encoding":self.engine.profile_checkpoint_encoding().ok().map(|(bytes,time)| json!({"bytes":bytes,"ms":time.as_secs_f64()*1000.}))})
                );
            }
        }
        if let Some(step) = step {
            let after_boundary = self.engine.causal_boundary(actor).unwrap();
            if result.is_ok() {
                assert!(
                    after_boundary > before_boundary,
                    "{label} failed to advance causal boundary"
                );
            } else {
                assert_eq!(
                    after_boundary, before_boundary,
                    "{label} changed refused boundary"
                );
            }
            step.verify_effect(&before, &after, result.is_ok());
        } else {
            assert!(result.is_ok(), "{label} rejected");
        }
        let mut timings = BTreeMap::new();
        let mut profile = None;
        let mut event = None;
        if let Ok((result, p)) = result {
            if action.is_none() {
                let tor_server::journal::JournalContent::Action {
                    action: selected, ..
                } = &result.entry.content
                else {
                    panic!("AI execution did not record an action");
                };
                action = Some(self.engine.encode_action(actor, selected));
            }
            timings = phases(&p);
            profile = Some(p);
            event = Some(result.entry);
        }
        let mut observation_wire = None;
        // Construct outside timing; encode, decode and apply to the same growing client.
        if let Some(entry) = event.as_ref() {
            let observer_after = self.engine.state(ActorId(1)).unwrap();
            self.sequence += 1;
            let outcome = ServerMessage::Update {
                update: Box::new(StreamUpdate {
                    context: fixture_context(),
                    actor: ActorId(1),
                    branch: self.engine.branch().clone(),
                    cursor: StreamCursor {
                        sequence: self.sequence,
                        tick: observer_after.observation.tick,
                    },
                    body: benchmark_display::outcome(
                        &observer_before.observation,
                        &observer_after.observation,
                        before_stamp,
                        self.engine
                            .event_history_boundary_at(&self.engine.presentation_boundary())
                            .unwrap(),
                        (actor == ActorId(1)).then(|| {
                            self.engine
                                .disclose_entry(entry)
                                .expect("completed own command has history")
                        }),
                    ),
                }),
            };
            let start = Instant::now();
            let encoded = encode_response(&outcome, None, MAX_RESPONSE_BYTES).unwrap();
            timings.insert(
                "outcome_wire_encoding".into(),
                start.elapsed().as_secs_f64() * 1000.,
            );
            let start = Instant::now();
            let decoded = decode_response(&encoded.text).unwrap();
            timings.insert(
                "outcome_wire_decoding".into(),
                start.elapsed().as_secs_f64() * 1000.,
            );
            let ServerMessage::Update { update } = decoded else {
                panic!("outcome response kind");
            };
            let start = Instant::now();
            self.app.state.as_mut().unwrap().apply(*update).unwrap();
            timings.insert(
                "outcome_client_application".into(),
                start.elapsed().as_secs_f64() * 1000.,
            );
        }
        if let Some(entry) = event.as_ref() {
            // This diagnostic explicitly requests a picture after each accepted command.
            // It measures issued display work, not Engine's internal sentinel revision.
            self.sequence += 1;
            let generation = self.app.state.as_ref().unwrap().state().revision + 1;
            let mut state = self
                .engine
                .state_at(&self.engine.presentation_boundary(), ActorId(1), generation)
                .unwrap();
            state.snapshot = tor_protocol::SnapshotId(format!("latency-picture-{}", self.sequence));
            let tick = state.observation.tick;
            let message = ServerMessage::Update {
                update: Box::new(StreamUpdate {
                    context: fixture_context(),
                    actor: ActorId(1),
                    branch: self.engine.branch().clone(),
                    cursor: StreamCursor {
                        sequence: self.sequence,
                        tick,
                    },
                    body: UpdateBody::Observation {
                        state: state.into(),
                        event: None,
                    },
                }),
            };
            // The reference includes the same complete envelope, outside timing.
            let full_bytes = serde_json::to_vec(&message).unwrap().len();
            let client = self.app.state.as_ref().unwrap();
            let start = Instant::now();
            let encoded = encode_response(
                &message,
                Some((client.observation_base(), client.state())),
                MAX_RESPONSE_BYTES,
            )
            .unwrap();
            timings.insert(
                "wire_encoding".into(),
                start.elapsed().as_secs_f64() * 1000.,
            );
            let sent_bytes = encoded.text.len();
            let delta = encoded.observation == Some(ObservationEncoding::Delta);
            self.wire_bytes.push((full_bytes, sent_bytes, delta));
            observation_wire = Some(json!({"version":2,"full_bytes":full_bytes,
                "sent_bytes":sent_bytes,"delta":delta}));
            let start = Instant::now();
            let decoded = decode_response(&encoded.text).unwrap();
            timings.insert(
                "wire_decoding".into(),
                start.elapsed().as_secs_f64() * 1000.,
            );
            let ServerMessage::Update { update } = decoded else {
                panic!("observation encoder returned a different response kind");
            };
            let start = Instant::now();
            self.app.state.as_mut().unwrap().apply(*update).unwrap();
            timings.insert(
                "client_application".into(),
                start.elapsed().as_secs_f64() * 1000.,
            );
            let start = Instant::now();
            self.canvas.draw(black_box(&self.app));
            black_box(&self.canvas.pixels);
            timings.insert("rendering".into(), start.elapsed().as_secs_f64() * 1000.);
            if actor == ActorId(1) {
                let expected = self.engine.disclose_entry(entry).unwrap();
                assert_eq!(
                    self.app.state.as_ref().unwrap().history().last(),
                    Some(&expected)
                );
            }
        }
        timings.insert("command_call".into(), command_call_ms);
        timings.insert("disclosure_projection".into(), disclosure_projection_ms);
        for (phase, value) in &timings {
            self.distributions
                .entry((label.to_string(), phase.clone()))
                .or_default()
                .push(*value);
            if expected != "blocked" {
                self.distributions
                    .entry(("mixed".into(), phase.clone()))
                    .or_default()
                    .push(*value);
            }
        }
        println!(
            "{}",
            json!({"kind":"sample","case":self.case,"cycle":cycle,"step":index,"attempt":self.attempt,
            "actor":actor.0,"label":label,"action":action,"expected":expected,
            "history_start":history_start,"history_end":self.engine.profile_counts().0,"rewind_count":self.engine.profile_counts().1,
            "client_memory":self.app.state.as_ref().unwrap().memory().count(),"phases_ms":timings,
            "observation_wire":observation_wire,
            "save_status":self.engine.save_status(),"profile":profile,"event":event.map(|e|e.content)})
        );
    }
    fn scheduled(&mut self, trace: &Trace, step: &Step, cycle: usize, index: usize) {
        while !self.engine.state(ActorId(1)).unwrap().observation.ready {
            let actor = self
                .engine
                .actors()
                .into_iter()
                .find(|&a| self.engine.state(a).unwrap().observation.ready)
                .unwrap();
            let wait = Step {
                label: "wait_same_region".into(),
                action: TraceAction::Wait,
                expected: "waited".into(),
                min_regions: 1,
            };
            let other = if actor == ActorId(2) {
                let other = &trace.secondary[self.secondary % trace.secondary.len()];
                self.secondary += 1;
                other
            } else {
                &wait
            };
            self.perform(actor, other, cycle, index);
        }
        self.perform(ActorId(1), step, cycle, index);
    }
}
/// Steps each way in the streaming workload: from hall 1 to hall 4 and back.
/// Hall 6's guard is then loaded but frozen, so every run is identical.
const STREAM_LEG: usize = 70;

/// Region streaming workload (`streaming-v1`): a character walks
/// [`STREAM_LEG`] steps east and back through a corridor of `halls` halls
/// (the checked-in streaming corridor, lengthened), `cycles` times, at the
/// default radii, so halls behind it detach and halls ahead are built and
/// reattached every cycle, with background preloading on as in the server.
/// Any AI turns are sampled too. Selected only by
/// name, so the ordinary matrix is unchanged.
#[allow(clippy::too_many_arguments)]
fn streaming_case(
    case: &str,
    halls: u64,
    durable: bool,
    cycles: usize,
    save_policy: &tor_server::SavePolicy,
    directory: &std::path::Path,
    commit: &str,
    dirty: bool,
) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scenarios/tests/streaming-corridor");
    let scenario =
        tor_server::scenario_package::streaming_corridor(&root, &directory.join(case), halls, 5)
            .unwrap();
    let path = directory.join(format!("{case}.db"));
    let mut engine = Engine::memory(scenario.clone()).unwrap();
    if durable {
        engine = engine
            .attach_profile_save_with_policy(&path, save_policy.clone())
            .unwrap();
    }
    // As the server does: commands race the preloader, never waiting.
    engine.start_preloading();
    println!(
        "{}",
        json!({"kind":"stream","preloading":true,"case":case,"workload":"streaming-v1","regions":halls,"actors":1,
        "steps_per_cycle":2*STREAM_LEG,"cycles":cycles,"commit":commit,"dirty":dirty,"profile_version":3,"observer_work_contract":"causal_facts_affected_observers_v1","wire_profile_version":2,"region_acquisition_version":1,
        "platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,
        "build_profile":if cfg!(debug_assertions){"debug"}else{"release"},
        "storage":if durable{"background_sqlite_journal"}else{"memory"},
        "save_policy":{"checkpoint_interval":save_policy.checkpoint_interval}})
    );
    let mut runner = Runner::new(engine, case.to_string());
    for cycle in 0..cycles {
        for (leg, direction) in [
            (0, tor_protocol::Direction::East),
            (1, tor_protocol::Direction::West),
        ] {
            let step = Step {
                label: if leg == 0 { "walk_east" } else { "walk_west" }.into(),
                action: TraceAction::Move { direction },
                expected: "moved".into(),
                min_regions: 1,
            };
            for index in 0..STREAM_LEG {
                while let Some(actor) = runner
                    .engine
                    .next_actor()
                    .filter(|id| runner.engine.is_ai(*id))
                {
                    let before = runner.engine.state(actor).unwrap();
                    runner.execute(actor, "ai_turn", "acted", None, None, before, cycle, index);
                }
                runner.perform(ActorId(1), &step, cycle, leg * STREAM_LEG + index);
            }
        }
    }
    let (history_end, rewind_count) = runner.engine.profile_counts();
    if !durable {
        runner.engine.profile_persistence(&path).unwrap();
    }
    let state = runner.engine.state(ActorId(1)).unwrap();
    let regions = runner.engine.region_counts();
    let flush_started = Instant::now();
    runner.engine.flush().unwrap();
    let flush_ms = flush_started.elapsed().as_secs_f64() * 1000.;
    let save_status = runner.engine.save_status();
    let final_save_bytes = std::fs::metadata(&path).unwrap().len();
    drop(runner.engine);
    let start = Instant::now();
    let resumed = Engine::open(&path, scenario).unwrap();
    let restart_replay_ms = start.elapsed().as_secs_f64() * 1000.;
    assert_eq!(resumed.state(ActorId(1)).unwrap(), state);
    println!(
        "{}",
        json!({"kind":"stream_end","case":case,"history_end":history_end,"rewind_count":rewind_count,
        "regions_final":regions,"final_save_bytes":final_save_bytes,"final_flush_ms":flush_ms,
        "save_status":save_status,"restart_replay_ms":restart_replay_ms,"recovery":resumed.recovery_profile()})
    );
    summarize_wire(case, std::mem::take(&mut runner.wire_bytes));
    summarize(case, runner.distributions);
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let quick = args.iter().any(|s| s == "--quick");
    let cycles = args
        .windows(2)
        .find(|a| a[0] == "--cycles")
        .map(|a| a[1].parse::<usize>().unwrap())
        .unwrap_or(5);
    assert!(cycles > 0);
    let selected_case = args.iter().position(|arg| arg == "--case").map(|index| {
        args.get(index + 1)
            .expect("--case requires a case name")
            .as_str()
    });
    let mut completed_cases = 0;
    let phase_d = args.iter().any(|arg| arg == "--phase-d");
    let saved_discovery = args.iter().any(|arg| arg == "--saved-discovery");
    let discovery_only = saved_discovery || args.iter().any(|arg| arg == "--discovery-only");
    let phase_c = args.iter().any(|arg| arg == "--phase-c");
    let focused = phase_d || phase_c || args.iter().any(|arg| arg == "--phase-b");
    let save_ms = |flag: &str, fallback| {
        args.windows(2)
            .find(|a| a[0] == flag)
            .map(|a| a[1].parse::<u64>().unwrap())
            .unwrap_or(fallback)
    };
    let save_policy = tor_server::SavePolicy {
        checkpoint_interval: save_ms("--checkpoint-interval", 1024),
        target_interval: std::time::Duration::from_millis(save_ms("--save-target-ms", 30000)),
        max_unsaved_age: std::time::Duration::from_millis(save_ms("--save-max-ms", 60000)),
        idle_interval: std::time::Duration::from_millis(save_ms("--save-idle-ms", 750)),
        ..tor_server::SavePolicy::default()
    };
    let trace = Trace::load();
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let dirty = std::process::Command::new("git")
        .args(["diff", "--quiet"])
        .status()
        .unwrap();
    let directory = tempfile::tempdir().unwrap();
    if let Some(case) = selected_case.filter(|case| case.starts_with("stream-")) {
        let (halls, durable) = match case {
            "stream-r16-memory" => (16, false),
            "stream-r16-durable" => (16, true),
            "stream-r256-memory" => (256, false),
            "stream-r256-durable" => (256, true),
            _ => panic!("unknown streaming case {case}"),
        };
        streaming_case(
            case,
            halls,
            durable,
            cycles,
            &save_policy,
            directory.path(),
            String::from_utf8_lossy(&commit.stdout).trim(),
            !dirty.success(),
        );
        return;
    }
    let regions: &[u64] = if focused {
        &[8, 256]
    } else if quick {
        &[1, 8]
    } else {
        &[1, 8, 64, 256]
    };
    let histories: &[usize] = if focused {
        &[100, 10000]
    } else if quick {
        &[0, 100]
    } else {
        &[0, 100, 1000, 10000]
    };
    for &regions in regions {
        for actors in [1, 8] {
            for &history in histories {
                for durable in [false, true] {
                    if discovery_only {
                        continue;
                    }
                    if phase_c && !durable {
                        continue;
                    }
                    if focused && regions == 256 && (actors != 8 || history != 10000 || !durable) {
                        continue;
                    }
                    let case = format!(
                        "r{regions}-a{actors}-h{history}-{}",
                        if durable { "durable" } else { "memory" }
                    );
                    if selected_case.is_some_and(|selected| selected != case) {
                        continue;
                    }
                    completed_cases += 1;
                    eprintln!("Starting {case}");
                    let scenario = Scenario::performance(trace.seed, regions, actors).unwrap();
                    let mut engine = Engine::memory(scenario.clone()).unwrap();
                    engine.seed_profile_history(history).unwrap();
                    let path = directory.path().join(format!("{case}.json"));
                    if durable {
                        engine = engine
                            .attach_profile_save_with_policy(&path, save_policy.clone())
                            .unwrap();
                    }
                    println!(
                        "{}",
                        json!({"kind":"case","case":case,"regions":regions,"actors":actors,"history_start":history,
            "seed":trace.seed,"trace_version":trace.version,"commit":String::from_utf8_lossy(&commit.stdout).trim(),
            "dirty":!dirty.success(),"profile_version":3,"observer_work_contract":"causal_facts_affected_observers_v1","wire_profile_version":2,"platform":std::env::consts::OS,"architecture":std::env::consts::ARCH,
            "build_profile":if cfg!(debug_assertions){"debug"}else{"release"},"cycles":cycles,"warmup":0,
            "storage":if durable{"background_sqlite_journal"}else{"memory"},"client_observer":1,
            "save_policy":{"target_ms":save_policy.target_interval.as_millis(),"max_ms":save_policy.max_unsaved_age.as_millis(),"idle_ms":save_policy.idle_interval.as_millis(),"queue_bytes":save_policy.max_pending_bytes,"checkpoint_interval":save_policy.checkpoint_interval},
            "not_applicable":[if regions==1{Some("boundary")}else{None},if actors==1{Some("multi_actor")}else{None}]})
                    );
                    let mut runner = Runner::new(engine, case.clone());
                    for cycle in 0..cycles {
                        for (index, step) in trace.steps(regions).enumerate() {
                            runner.scheduled(&trace, step, cycle, index);
                        }
                    }
                    let (history_end, rewind_count) = runner.engine.profile_counts();
                    if !durable {
                        runner.engine.profile_persistence(&path).unwrap();
                    }
                    let state = runner.engine.state(ActorId(1)).unwrap();
                    let flush_started = Instant::now();
                    runner.engine.flush().unwrap();
                    let flush_ms = flush_started.elapsed().as_secs_f64() * 1000.;
                    let save_status = runner.engine.save_status();
                    let final_save_bytes = std::fs::metadata(&path).unwrap().len();
                    drop(runner.engine);
                    let start = Instant::now();
                    let resumed = Engine::open(&path, scenario).unwrap();
                    let restart_replay_ms = start.elapsed().as_secs_f64() * 1000.;
                    assert_eq!(resumed.state(ActorId(1)).unwrap(), state);
                    println!(
                        "{}",
                        json!({"kind":"case_end","case":case,"history_end":history_end,"rewind_count":rewind_count,
            "final_save_bytes":final_save_bytes,"final_flush_ms":flush_ms,"save_status":save_status,"restart_replay_ms":restart_replay_ms,"recovery":resumed.recovery_profile()})
                    );
                    summarize_wire(&case, std::mem::take(&mut runner.wire_bytes));
                    summarize(&case, runner.distributions);
                }
            }
        }
    }
    // Separate growing-discovery trace; local cycles cannot establish its scaling.
    assert!(
        completed_cases > 0 || discovery_only,
        "no matching benchmark case"
    );
    if (focused && !phase_d && !discovery_only) || selected_case.is_some() {
        return;
    }
    for regions in if phase_d || discovery_only {
        vec![8, 256]
    } else {
        vec![8, 64, 256]
    } {
        let case = format!("traversal-r{regions}");
        let scenario = Scenario::performance(trace.seed, regions, 1).unwrap();
        let path = directory.path().join(format!("{case}.db"));
        let mut engine = Engine::memory(scenario.clone()).unwrap();
        if saved_discovery {
            engine = engine
                .attach_profile_save_with_policy(&path, save_policy.clone())
                .unwrap();
        }
        println!(
            "{}",
            json!({"kind":"traversal","case":case,"regions":regions,"actors":1,
            "storage":if saved_discovery {"background_sqlite_journal"} else {"memory"},
            "checkpoint_interval":save_policy.checkpoint_interval,
            "trace_version":trace.version,"seed":trace.seed,"commit":String::from_utf8_lossy(&commit.stdout).trim(),
            "dirty":!dirty.success(),"profile_version":3,"observer_work_contract":"causal_facts_affected_observers_v1","wire_profile_version":2,"build_profile":if cfg!(debug_assertions){"debug"}else{"release"},
            "cycles":if quick {2} else {regions-1},"platform":std::env::consts::OS,"architecture":std::env::consts::ARCH})
        );
        eprintln!("Starting {case}");
        let mut runner = Runner::new(engine, case.clone());
        for cycle in 0..if quick { 2 } else { regions - 1 } {
            for (index, step) in trace.traversal.iter().enumerate() {
                runner.scheduled(&trace, step, cycle as usize, index);
            }
        }
        let mut persistence = serde_json::Value::Null;
        if saved_discovery {
            let state = runner.engine.state(ActorId(1)).unwrap();
            let start = Instant::now();
            runner.engine.flush().unwrap();
            let flush_ms = start.elapsed().as_secs_f64() * 1000.;
            let status = runner.engine.save_status();
            let (checkpoint_json_bytes, encoding_time) =
                runner.engine.profile_checkpoint_json_encoding().unwrap();
            let bytes = std::fs::metadata(&path).unwrap().len();
            // Release the save lock before exercising the ordinary load path.
            let old = std::mem::replace(
                &mut runner.engine,
                Engine::memory(scenario.clone()).unwrap(),
            );
            drop(old);
            let start = Instant::now();
            let resumed = Engine::open(&path, scenario).unwrap();
            let restart_ms = start.elapsed().as_secs_f64() * 1000.;
            assert_eq!(resumed.state(ActorId(1)).unwrap(), state);
            persistence = json!({"checkpoint_json_bytes":checkpoint_json_bytes, "checkpoint_diagnostic_ms":encoding_time.as_secs_f64()*1000.,"final_flush_ms":flush_ms,"final_save_bytes":bytes,
                "save_status":status,"restart_replay_ms":restart_ms,"recovery":resumed.recovery_profile()});
            runner.engine = resumed;
        }
        println!(
            "{}",
            json!({"kind":"traversal_end","case":case,"history_end":runner.engine.profile_counts().0,
            "client_memory":runner.app.state.as_ref().unwrap().memory().count(),"persistence":persistence})
        );
        summarize_wire(&case, std::mem::take(&mut runner.wire_bytes));
        summarize(&case, runner.distributions);
    }
}

/// Context for one synthetic attachment used by this fixture/workload.
fn fixture_context() -> tor_protocol::StreamContext {
    tor_protocol::StreamContext {
        stream: tor_protocol::StreamId("fixture-attachment".into()),
        epoch: 0,
    }
}
