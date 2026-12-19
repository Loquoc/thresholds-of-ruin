use super::*;
use tor_simulation as s;

fn regions(ids: &[u64]) -> BTreeSet<RegionId> {
    ids.iter().copied().map(RegionId).collect()
}

/// A recorded commit that read and wrote `region` and appended an event.
fn local(region: u64) -> CommitAccess {
    CommitAccess {
        reads: Some(ReadSet {
            regions: regions(&[region]),
            ..ReadSet::default()
        }),
        host_reads: None,
        writes: WriteSet {
            regions: regions(&[region]),
            world: BTreeSet::from([WorldState::Events, WorldState::Tick]),
        },
        timing: CommitTiming::default(),
    }
}

/// [`local`], taking `execute` and then `serial` milliseconds.
fn timed(region: u64, execute: u64, serial: u64) -> CommitAccess {
    CommitAccess {
        timing: CommitTiming {
            execute: Duration::from_millis(execute),
            serial: Duration::from_millis(serial),
        },
        ..local(region)
    }
}

fn scanning() -> CommitAccess {
    let mut access = local(1);
    let reads = access.reads.as_mut().unwrap();
    reads.scans.insert("somewhere.rs:1".into(), 3);
    access
}

#[test]
fn independent_commits_run_together_up_to_the_worker_count() {
    let log: Vec<_> = (1..=4).map(local).collect();
    assert_eq!(lookahead_rate(&log, 4), 4.0);
    assert_eq!(lookahead_rate(&log, 2), 2.0);
    assert_eq!(lookahead_rate(&log, 1), 1.0);
}

#[test]
fn a_commit_waits_for_the_last_writer_of_what_it_read() {
    let chain: Vec<_> = (0..4).map(|_| local(1)).collect();
    assert_eq!(lookahead_rate(&chain, 4), 1.0);
    assert_eq!(
        lookahead_waits(&chain, 4),
        BTreeMap::from([("region".to_owned(), 3)]),
        "each later commit waits for the region its predecessor wrote"
    );

    // Region 2's second commit can run ahead of region 1's chain.
    let log = vec![local(1), local(1), local(2), local(2)];
    assert_eq!(lookahead_rate(&log, 4), 2.0);
}

#[test]
fn barriers_wait_for_everything_and_everything_waits_for_them() {
    let mut content = local(3);
    content.writes.world.insert(WorldState::Content);
    for barrier in [
        scanning(),
        content,
        CommitAccess {
            reads: None,
            ..local(3)
        },
    ] {
        let log = vec![local(1), local(2), barrier, local(1), local(2)];
        assert_eq!(lookahead_rate(&log, 4), 5.0 / 3.0);
        assert_eq!(
            lookahead_waits(&log, 4),
            BTreeMap::from([("barrier".to_owned(), 1), ("fence".to_owned(), 2)])
        );
    }
    // Commit-ordered world-wide writes alone are not barriers.
    let log = vec![local(1), local(2), local(3), local(4)];
    assert_eq!(lookahead_rate(&log, 4), 4.0);
}

#[test]
fn keyed_world_state_orders_only_its_readers() {
    let mut admits = local(2);
    admits.writes.world.insert(WorldState::IntentionCount);
    let mut reads_count = local(3);
    reads_count
        .reads
        .as_mut()
        .unwrap()
        .world
        .insert(WorldState::IntentionCount);
    assert!(!barrier(&admits));
    // Region 3's reader of the count waits for region 2's writer; region 4
    // runs beside them.
    let log = vec![admits.clone(), reads_count.clone(), local(4)];
    assert_eq!(lookahead_rate(&log, 4), 1.5);
    assert_eq!(
        lookahead_waits(&log, 4),
        BTreeMap::from([("IntentionCount".to_owned(), 1)]),
        "the wait names the keyed state"
    );
    let log = vec![admits, local(3), local(4)];
    assert_eq!(lookahead_rate(&log, 4), 3.0);
}

#[test]
fn summary_counts_recorded_scanning_and_barrier_commits() {
    let log = vec![
        local(1),
        scanning(),
        CommitAccess {
            reads: None,
            ..local(2)
        },
    ];
    let report = summary(&log);
    assert_eq!(report["commits"], 3);
    assert_eq!(report["recorded"], 2);
    assert_eq!(report["unscanned"], 1);
    assert_eq!(report["barriers"], 2);
    assert_eq!(report["regions_written"], 2);
    assert_eq!(report["scans_by_site"]["somewhere.rs:1"], 1);
    assert_eq!(report["read_regions"]["1"], 2);
    assert_eq!(report["world_writes"]["Events"], 3);
    assert_eq!(summary(&[])["lookahead_commits_per_step"]["4"], 0.0);
}

#[test]
fn a_clock_advance_is_counted_and_waits_only_for_the_regions_it_read() {
    let mut advance = local(1);
    let reads = advance.reads.as_mut().unwrap();
    reads.clock_advances = 1;
    reads.regions = regions(&[1, 2]);
    // The advance runs beside region 3's first commit, and region 3's second
    // commit waits only for the first.
    let log = vec![local(3), advance, local(3)];
    let report = summary(&log);
    assert_eq!(report["clock_advances"], 1);
    assert_eq!(report["barriers"], 0);
    assert_eq!(lookahead_rate(&log, 4), 1.5);
}

#[test]
fn only_a_begun_transaction_logs_its_reads() {
    let _ = take();
    let base = s::Game::two_room_in_stone(42, crate::engine::diagnostic_content().unwrap());
    let mut result = base.clone();
    result
        .spawn_actor(
            tor_world::Location {
                region: RegionId(1),
                position: tor_world::Position { x: 1, y: 1, z: 0 },
            },
            std::num::NonZeroU64::new(100).unwrap(),
        )
        .unwrap();

    begin();
    commit(true, &base, &result);
    // An abandoned recording is not credited to a later, unrecorded commit.
    begin();
    commit(false, &base, &result);
    commit(true, &base, &result);

    let log = take();
    assert_eq!(log.len(), 3);
    assert!(log[0].reads.is_some());
    assert!(log[1].reads.is_none() && log[2].reads.is_none());
    assert!(log
        .iter()
        .all(|access| access.writes.regions == regions(&[1])));
    assert!(take().is_empty());
}

#[test]
fn host_scans_are_reported_apart_and_never_block() {
    let mut host = local(1);
    host.host_reads = scanning().reads;
    assert!(!barrier(&host), "the commit thread's scans block nothing");
    let log = vec![host, local(2), scanning()];
    assert_eq!(lookahead_rate(&log, 4), 1.5);
    let report = summary(&log);
    assert_eq!(report["host_phase_commits"], 1);
    assert_eq!(report["barriers"], 1);
    assert_eq!(report["host_scans_by_site"]["somewhere.rs:1"], 1);
    assert_eq!(report["host_read_regions"]["1"], 1);
    assert_eq!(report["scans_by_site"]["somewhere.rs:1"], 1);
}

#[test]
fn the_host_phase_splits_a_recorded_transaction() {
    let _ = take();
    let mut base = s::Game::two_room_in_stone(42, crate::engine::diagnostic_content().unwrap());
    let mut spawn = |region, x| {
        let location = tor_world::Location {
            region: RegionId(region),
            position: tor_world::Position { x, y: 1, z: 0 },
        };
        base.spawn_actor(location, std::num::NonZeroU64::new(100).unwrap())
            .unwrap()
    };
    let actor = spawn(1, 1);
    spawn(2, 2);
    let result = base.clone();

    begin();
    // The simulation reads one actor; the host then walks every actor.
    assert_eq!(result.known_actor_region(actor), Some(RegionId(1)));
    host_phase();
    assert!(result.loaded_actor_ids().count() > 1);
    commit(true, &base, &result);
    // An unsplit commit keeps every read as a simulation read.
    begin();
    assert!(result.loaded_actor_ids().count() > 1);
    commit(true, &base, &result);
    // Marking the host phase outside a recorded transaction does nothing.
    host_phase();
    commit(false, &base, &result);

    let log = take();
    assert_eq!(log.len(), 3);
    assert!(log[0].reads.is_some() && log[0].host_reads.is_some());
    assert!(log[1].reads.is_some() && log[1].host_reads.is_none());
    assert!(log[2].reads.is_none() && log[2].host_reads.is_none());
    if s::read_set::Recording::available() {
        let reads = log[0].reads.as_ref().unwrap();
        assert_eq!(reads.regions, BTreeSet::from([RegionId(1)]));
        assert!(!reads.scanned() && !barrier(&log[0]));
        assert!(log[0].host_reads.as_ref().unwrap().scanned());
        assert!(barrier(&log[1]));
    }
}

#[test]
fn independent_executions_run_together_and_serial_parts_queue() {
    let log: Vec<_> = (1..=4).map(|region| timed(region, 10, 0)).collect();
    assert_eq!(charged_speedup(&log, 4), 4.0);
    assert_eq!(charged_speedup(&log, 2), 2.0);
    // Executions overlap, but the commit thread runs each serial part in
    // turn: commits end at 10, 11, 12 and 13 of 40 serial milliseconds.
    let log: Vec<_> = (1..=4).map(|region| timed(region, 9, 1)).collect();
    assert!((charged_speedup(&log, 8) - 40.0 / 13.0).abs() < 1e-9);
    // Serial work alone gains nothing.
    let log: Vec<_> = (1..=4).map(|region| timed(region, 0, 10)).collect();
    assert_eq!(charged_speedup(&log, 4), 1.0);
    assert_eq!(charged_speedup(&[], 4), 0.0);
}

#[test]
fn an_execution_waits_for_the_commit_of_what_it_read() {
    // Each execution reads the region the previous commit wrote, so it starts
    // only after that commit's serial part: nothing overlaps.
    let chain: Vec<_> = (0..4).map(|_| timed(1, 9, 1)).collect();
    assert_eq!(charged_speedup(&chain, 4), 1.0);
    // A barrier waits for every earlier commit, and later commits wait for it.
    let mut barrier = timed(2, 9, 1);
    barrier.reads = scanning().reads;
    let log = vec![timed(1, 9, 1), barrier, timed(3, 9, 1)];
    assert_eq!(charged_speedup(&log, 4), 1.0);
}

#[test]
fn each_commit_is_timed_as_execution_and_serial_work() {
    let _ = take();
    let base = s::Game::two_room_in_stone(42, crate::engine::diagnostic_content().unwrap());
    let result = base.clone();
    let pause = Duration::from_millis(5);
    let wait = || std::thread::sleep(pause);

    // A split AI turn: the host's part after its execution is serial.
    begin();
    wait();
    host_phase();
    wait();
    commit(true, &base, &result);
    // An unsplit command executes throughout; the time since the previous
    // commit is serial.
    wait();
    begin();
    wait();
    commit(true, &base, &result);
    // An unrecorded commit is serial throughout.
    wait();
    begin();
    wait();
    commit(false, &base, &result);

    let log = take();
    assert_eq!(log.len(), 3);
    let [split, unsplit, unrecorded] = [log[0].timing, log[1].timing, log[2].timing];
    assert!(split.execute >= pause && split.serial >= pause, "{split:?}");
    assert!(
        unsplit.execute >= pause && unsplit.serial >= pause,
        "{unsplit:?}"
    );
    assert!(
        unrecorded.execute.is_zero() && unrecorded.serial >= 2 * pause,
        "{unrecorded:?}"
    );
    let report = summary(&log);
    assert!(report["timing_ms"]["serial"].as_f64().unwrap() >= 20.0);
}

#[test]
fn time_the_driver_spends_between_calls_is_not_serial() {
    let _ = take();
    let base = s::Game::two_room_in_stone(42, crate::engine::diagnostic_content().unwrap());
    let result = base.clone();
    let driver = Duration::from_millis(200);
    // Before any commit there is nothing to exclude, and nothing is timed.
    engine_entered();
    begin();
    commit(true, &base, &result);
    // The driver checks what it got back, then calls the engine again.
    std::thread::sleep(driver);
    engine_entered();
    begin();
    commit(true, &base, &result);
    // Without the mark the same pause is serial.
    std::thread::sleep(driver);
    begin();
    commit(true, &base, &result);
    let log = take();
    assert_eq!(log.len(), 3);
    assert!(log[0].timing.serial < driver, "{:?}", log[0].timing);
    assert!(log[1].timing.serial < driver, "{:?}", log[1].timing);
    assert!(log[2].timing.serial >= driver, "{:?}", log[2].timing);
}
