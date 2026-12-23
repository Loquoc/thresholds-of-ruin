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
        units: Vec::new(),
        schedule: Schedule::default(),
        receipts: BTreeSet::new(),
        diff: Duration::ZERO,
    }
}

/// A unit that read and wrote `region`, running `execute` milliseconds.
fn unit(region: u64, execute: u64) -> UnitAccess {
    UnitAccess {
        kind: UnitKind::Visit,
        reads: ReadSet {
            regions: regions(&[region]),
            ..ReadSet::default()
        },
        writes: WriteSet {
            regions: regions(&[region]),
            world: BTreeSet::new(),
        },
        execute: Duration::from_millis(execute),
    }
}

/// A recorded commit made of `units`, reading and writing all their regions,
/// with a `serial` part in milliseconds.
fn of_units(units: Vec<UnitAccess>, serial: u64) -> CommitAccess {
    let touched: BTreeSet<RegionId> = units
        .iter()
        .flat_map(|unit| unit.writes.regions.iter().copied())
        .collect();
    CommitAccess {
        reads: Some(ReadSet {
            regions: touched.clone(),
            ..ReadSet::default()
        }),
        host_reads: None,
        writes: WriteSet {
            regions: touched,
            world: BTreeSet::new(),
        },
        timing: CommitTiming {
            execute: units.iter().map(|unit| unit.execute).sum(),
            serial: Duration::from_millis(serial),
            host: Duration::ZERO,
        },
        units,
        schedule: Schedule::default(),
        receipts: BTreeSet::new(),
        diff: Duration::ZERO,
    }
}

/// [`local`], taking `execute` and then `serial` milliseconds.
fn timed(region: u64, execute: u64, serial: u64) -> CommitAccess {
    CommitAccess {
        timing: CommitTiming {
            execute: Duration::from_millis(execute),
            serial: Duration::from_millis(serial),
            host: Duration::ZERO,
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
    let next = result.predicted_turns(PREDICTED_TURNS);
    assert!(!next.is_empty());
    assert_eq!(
        log[0].schedule,
        Schedule {
            turn: base.predicted_turns(1).first().copied(),
            next: next.clone(),
        }
    );
    // Neither the abandoned recording's commit nor one that recorded
    // nothing is a turn.
    assert_eq!(log[1].schedule, Schedule { turn: None, next });
    assert_eq!(log[2].schedule, log[1].schedule);
    assert!(log.iter().all(|access| access.receipts.is_empty()));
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
    // The host's part is the split commit's serial work after its execution.
    assert!(
        split.host >= pause && split.host <= split.serial,
        "{split:?}"
    );
    assert!(unsplit.host.is_zero() && unrecorded.host.is_zero());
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

#[test]
fn a_unit_waits_only_for_what_it_read() {
    // Whole, the second commit reads region 1, which the first wrote, so it
    // waits for all 20 ms of the first: 30 of 30 ms. In units, the first
    // commit's two units run side by side and commit at 10 ms; the second
    // commit's unit follows region 1's: 30 of 20 ms.
    let log = vec![
        of_units(vec![unit(1, 10), unit(2, 10)], 0),
        of_units(vec![unit(1, 10)], 0),
    ];
    assert_eq!(charged_speedup(&log, 4), 1.0);
    assert_eq!(charged_speedup_in_units(&log, 4), 1.5);
    // Units of one commit that read what an earlier unit wrote wait for it.
    let chained = vec![of_units(vec![unit(1, 10), unit(1, 10)], 0)];
    assert_eq!(charged_speedup_in_units(&chained, 4), 1.0);
    // The last unit carries the commit's serial part: the units end at 10,
    // then 5 ms of serial work; the next commit's unit runs beside it.
    let log = vec![
        of_units(vec![unit(1, 10), unit(2, 10)], 5),
        of_units(vec![unit(3, 10)], 0),
    ];
    assert!((charged_speedup_in_units(&log, 4) - 35.0 / 15.0).abs() < 1e-9);
    // Commits without units are scheduled whole.
    let log: Vec<_> = (1..=4).map(|region| timed(region, 9, 1)).collect();
    assert_eq!(charged_speedup_in_units(&log, 8), charged_speedup(&log, 8));
    // A scanning unit is a barrier on its own.
    let mut scan = unit(2, 10);
    scan.reads.scans.insert("somewhere.rs:1".into(), 3);
    let log = vec![
        of_units(vec![unit(1, 10), scan], 0),
        of_units(vec![unit(3, 10)], 0),
    ];
    assert_eq!(charged_speedup_in_units(&log, 4), 1.0);
}

#[test]
fn transaction_scoped_state_orders_only_its_own_commits_units() {
    let scoped = |region, execute| {
        let mut unit = unit(region, execute);
        unit.writes.world.insert(WorldState::Continuations);
        unit
    };
    // Each commit's first unit opens its transaction and its last closes
    // it. The second commit's units don't wait for the first commit's; they
    // run beside them and finish at 20 ms: 40 of 20 ms.
    let log = vec![
        of_units(vec![scoped(1, 10), scoped(2, 10)], 0),
        of_units(vec![scoped(3, 10), scoped(4, 10)], 0),
    ];
    assert_eq!(charged_speedup_in_units(&log, 4), 2.0);
    // Within one commit, units after a scoped write wait for it, and a
    // scoped unit waits for every earlier unit to execute: 10, 20, then
    // 30 ms.
    let log = vec![of_units(vec![scoped(1, 10), unit(2, 10), scoped(3, 10)], 0)];
    assert_eq!(charged_speedup_in_units(&log, 4), 1.0);
    // Without the scoped writes the three units run together.
    let log = vec![of_units(vec![unit(1, 10), unit(2, 10), unit(3, 10)], 0)];
    assert_eq!(charged_speedup_in_units(&log, 4), 3.0);
    // A whole commit that writes it is still a barrier.
    let mut leaked = local(1);
    leaked.writes.world.insert(WorldState::Continuations);
    assert!(barrier(&leaked));
}

#[test]
fn other_commits_wait_only_for_what_a_commit_wrote_in_the_end() {
    // The first commit's first unit takes an intention and its second
    // queues one, so the count ends as it began; the second commit reads
    // the count but needn't wait: all three units run together.
    let mut takes = unit(1, 10);
    takes.writes.world.insert(WorldState::IntentionCount);
    let mut reads_count = unit(3, 10);
    reads_count.reads.world.insert(WorldState::IntentionCount);
    let mut log = vec![
        of_units(vec![takes, unit(2, 10)], 0),
        of_units(vec![reads_count], 0),
    ];
    assert_eq!(charged_speedup_in_units(&log, 4), 3.0);
    // When the count did change, the reader waits for the unit that last
    // changed it to commit, at 10 ms.
    log[0].writes.world.insert(WorldState::IntentionCount);
    assert_eq!(charged_speedup_in_units(&log, 4), 1.5);
    // Within a commit, a unit waits for the earlier unit that wrote what it
    // read to execute, even when the commit undoes that write in the end.
    let mut takes = unit(1, 10);
    takes.writes.world.insert(WorldState::IntentionCount);
    let mut reads_count = unit(3, 10);
    reads_count.reads.world.insert(WorldState::IntentionCount);
    let log = vec![of_units(vec![takes, reads_count], 0)];
    assert_eq!(charged_speedup_in_units(&log, 4), 1.0);
}

#[test]
fn forwarding_lets_an_execution_read_a_write_before_it_commits() {
    // Each commit reads the region the one before wrote. Without
    // forwarding nothing overlaps. Forwarding, each execution starts when
    // the previous one ends, while the commit thread runs 1 ms behind:
    // executions end at 9, 18, 27 and 36, commits at 10, 19, 28 and 37.
    let chain: Vec<_> = (0..4).map(|_| timed(1, 9, 1)).collect();
    assert_eq!(charged_speedup(&chain, 4), 1.0);
    assert!((charged_speedup_forwarding(&chain, 4) - 40.0 / 37.0).abs() < 1e-9);
    // Independent commits gain nothing more from it.
    let log: Vec<_> = (1..=4).map(|region| timed(region, 9, 1)).collect();
    assert_eq!(
        charged_speedup_forwarding(&log, 8),
        charged_speedup(&log, 8)
    );
    // Units forward the same way: the second commit's unit reads region 1
    // once the first commit's unit has executed, at 10 ms, not after the
    // first commit's 10 ms serial part.
    let log = vec![
        of_units(vec![unit(1, 10)], 10),
        of_units(vec![unit(1, 10)], 0),
    ];
    assert!((charged_speedup_in_units(&log, 4) - 30.0 / 30.0).abs() < 1e-9);
    assert!((charged_speedup_in_units_forwarding(&log, 4) - 30.0 / 20.0).abs() < 1e-9);
}

#[test]
fn host_work_on_workers_moves_its_time_and_reads_into_the_last_unit() {
    // Each commit's unit runs 10 ms, then 10 ms of serial work, 8 of them
    // the host's, which reads only the commit's own region but also scans.
    let hosted = |region| {
        let mut access = of_units(vec![unit(region, 10)], 10);
        access.timing.host = Duration::from_millis(8);
        let mut reads = ReadSet {
            regions: regions(&[region]),
            ..ReadSet::default()
        };
        reads.scans.insert("somewhere.rs:1".into(), 3);
        access.host_reads = Some(reads);
        access
    };
    // On the commit thread: commits at 20 and 30 ms, of 40 ms of work.
    let log = vec![hosted(1), hosted(2)];
    assert!((charged_speedup_in_units(&log, 4) - 40.0 / 30.0).abs() < 1e-9);
    // On the workers, without the scan: both units run 18 ms side by side,
    // and the commits' 2 ms serial parts end at 20 and 22 ms.
    assert!((charged_speedup_with_host_on_workers(&log, 4) - 40.0 / 22.0).abs() < 1e-9);
    // The host's reads order the unit: reading the first commit's region,
    // the second waits for it to commit at 20 ms, and ends at 40.
    let mut reads_first = hosted(2);
    reads_first
        .host_reads
        .as_mut()
        .unwrap()
        .regions
        .insert(RegionId(1));
    let log = vec![hosted(1), reads_first];
    assert_eq!(charged_speedup_with_host_on_workers(&log, 4), 1.0);
}

#[test]
fn summary_reports_units_by_kind() {
    let mut clock = unit(1, 4);
    clock.kind = UnitKind::Clock;
    let log = vec![
        of_units(vec![unit(1, 10), unit(2, 10)], 0),
        of_units(vec![clock], 0),
        local(3),
    ];
    let report = summary(&log);
    let units = &report["units"];
    assert_eq!(units["by_kind"]["Visit"]["count"], 2);
    assert_eq!(units["by_kind"]["Visit"]["execute_ms"], 20.0);
    assert_eq!(units["by_kind"]["Visit"]["read_regions"]["1"], 2);
    assert_eq!(units["by_kind"]["Clock"]["count"], 1);
    assert_eq!(units["by_kind"]["Clock"]["barriers"], 0);
    assert_eq!(units["per_commit"]["2"], 1);
    assert_eq!(units["per_commit"]["1"], 1);
    assert!(report["speedup_in_units"]["4"].as_f64().unwrap() > 1.0);
}

#[test]
fn a_recorded_commit_keeps_its_units_reads_writes_and_time() {
    let _ = take();
    let mut game = s::Game::two_room_in_stone(42, crate::engine::diagnostic_content().unwrap());
    let mut spawn = |region, x| {
        let location = tor_world::Location {
            region: RegionId(region),
            position: tor_world::Position { x, y: 1, z: 0 },
        };
        game.spawn_actor(location, std::num::NonZeroU64::new(100).unwrap())
            .unwrap()
    };
    spawn(1, 1);
    spawn(2, 2);
    // Once one has waited, the other's wait moves the clock.
    let first = game.next_actor().expect("a scheduled actor");
    game.act(first, s::Action::Wait).unwrap();
    let second = game.next_actor().expect("the other actor");
    let base = game.clone();

    begin();
    game.act(second, s::Action::Wait).unwrap();
    commit(true, &base, &game);
    // An unrecorded commit keeps no units.
    begin();
    commit(false, &base, &game);

    let log = take();
    assert!(game.tick() > base.tick(), "the wait moves the clock");
    assert!(log[1].units.is_empty());
    let access = &log[0];
    if !s::read_set::Recording::available() {
        assert!(access.units.is_empty());
        return;
    }
    let kinds: Vec<UnitKind> = access.units.iter().map(|unit| unit.kind).collect();
    assert_eq!(kinds, [UnitKind::Transition, UnitKind::Clock]);
    let execute: Duration = access.units.iter().map(|unit| unit.execute).sum();
    assert_eq!(access.timing.execute, execute);
    // The units divide the commit's reads and writes between them.
    let mut read = BTreeSet::new();
    let mut wrote = WriteSet::default();
    for unit in &access.units {
        read.extend(unit.reads.regions.iter().copied());
        wrote.regions.extend(unit.writes.regions.iter().copied());
        wrote.world.extend(unit.writes.world.iter().copied());
    }
    assert_eq!(read, access.reads.as_ref().unwrap().regions);
    // A unit can write what a later unit restores, such as an awareness
    // settlement the action queues and the clock unit drains, so the units
    // may write more than the commit did, but never less.
    assert_eq!(wrote.regions, access.writes.regions);
    assert!(wrote.world.is_superset(&access.writes.world), "{wrote:?}");
    assert!(access.units[0]
        .writes
        .world
        .contains(&WorldState::AwarenessSettlement));
    // Only the clock unit moves the clock.
    assert!(!access.units[0].writes.world.contains(&WorldState::Tick));
    assert!(access.units[1].writes.world.contains(&WorldState::Tick));
    assert_eq!(access.units[1].reads.clock_advances, 1);
}

/// [`timed`], whose turn is `turn` and after which the scheduler expects
/// `next`.
fn turn(region: u64, execute: u64, serial: u64, turn: u64, next: &[u64]) -> CommitAccess {
    CommitAccess {
        schedule: Schedule {
            turn: Some(s::ActorId(turn)),
            next: next.iter().copied().map(s::ActorId).collect(),
        },
        ..timed(region, execute, serial)
    }
}

#[test]
fn eager_speculation_runs_as_forwarding_and_counts_its_reruns() {
    let chain = vec![timed(1, 40, 10), timed(1, 40, 10), timed(1, 40, 10)];
    let eager = speculate(&chain, 4, Speculation::default());
    // Each commit starts at once, then again when its predecessor's
    // execution ends: at 40, then at 80.
    assert!((eager.speedup - 150.0 / 130.0).abs() < 1e-9);
    assert_eq!(
        (eager.reruns, eager.wasted),
        (2, Duration::from_millis(120))
    );
    let mixed = vec![
        timed(1, 40, 10),
        timed(2, 30, 5),
        scanning(),
        timed(1, 20, 5),
        timed(2, 50, 1),
    ];
    for log in [&chain, &mixed] {
        for workers in [1, 2, 4] {
            assert_eq!(
                speculate(log, workers, Speculation::default()).speedup,
                charged_speedup_forwarding(log, workers),
                "redoing at once costs as much as waiting"
            );
        }
    }
}

#[test]
fn lazy_speculation_finds_a_stale_execution_only_when_it_ends() {
    let log = vec![timed(1, 40, 10), timed(1, 60, 10)];
    let eager = speculate(&log, 4, Speculation::default());
    assert!((eager.speedup - 120.0 / 110.0).abs() < 1e-9);
    let lazy = speculate(
        &log,
        4,
        Speculation {
            lazy: true,
            ..Speculation::default()
        },
    );
    // The second runs from 0 to 60 before it is found stale, then to 120.
    assert!((lazy.speedup - 120.0 / 130.0).abs() < 1e-9);
    assert_eq!((lazy.reruns, lazy.wasted), (1, Duration::from_millis(60)));
}

#[test]
fn event_receipts_order_only_the_observers_they_were_written_for() {
    let mut writer = timed(1, 40, 10);
    writer.receipts.insert(s::ActorId(7));
    let mut reader = timed(2, 40, 10);
    reader
        .reads
        .as_mut()
        .unwrap()
        .receipts
        .insert(s::ActorId(7));
    let log = vec![writer.clone(), reader];
    let plan = Speculation::default();
    assert!((speculate(&log, 4, plan).speedup - 100.0 / 60.0).abs() < 1e-9);
    let forwarded = Speculation {
        receipts: true,
        ..plan
    };
    assert!((speculate(&log, 4, forwarded).speedup - 100.0 / 90.0).abs() < 1e-9);
    let at_commit = Speculation {
        receipts_at_commit: true,
        ..forwarded
    };
    assert_eq!(speculate(&log, 4, at_commit).speedup, 1.0);

    let mut other = timed(2, 40, 10);
    other.reads.as_mut().unwrap().receipts.insert(s::ActorId(8));
    assert!((speculate(&[writer, other], 4, at_commit).speedup - 100.0 / 60.0).abs() < 1e-9);
}

#[test]
fn a_turn_starts_once_an_earlier_schedule_names_its_actor() {
    let log = vec![
        turn(1, 40, 10, 1, &[2, 3]),
        turn(2, 40, 10, 2, &[3]),
        turn(3, 40, 10, 3, &[]),
    ];
    assert!((speculate(&log, 4, Speculation::default()).speedup - 150.0 / 70.0).abs() < 1e-9);
    let predicted = Speculation {
        window: Some(8),
        ..Speculation::default()
    };
    // The second starts when the first's execution ends at 40; the third
    // too, since the first named it two turns ahead.
    assert!((speculate(&log, 4, predicted).speedup - 150.0 / 100.0).abs() < 1e-9);
    let one_ahead = Speculation {
        window: Some(1),
        ..predicted
    };
    // Looking one turn ahead, the third waits for the second, ending at 80.
    assert!((speculate(&log, 4, one_ahead).speedup - 150.0 / 130.0).abs() < 1e-9);

    let (shares, leads) = turn_prediction(&log, 2);
    assert_eq!(shares, vec![1.0, 1.0]);
    assert_eq!(leads, BTreeMap::from([(0, 1), (1, 1), (2, 1)]));

    // A wrong guess is no guess: the third is known only once the second
    // commits, at 90.
    let wrong = vec![
        turn(1, 40, 10, 1, &[2, 4]),
        turn(2, 40, 10, 2, &[4]),
        log[2].clone(),
    ];
    assert!((speculate(&wrong, 4, predicted).speedup - 150.0 / 140.0).abs() < 1e-9);
    let (shares, leads) = turn_prediction(&wrong, 2);
    assert_eq!(shares, vec![0.5, 0.0]);
    assert_eq!(leads, BTreeMap::from([(0, 2), (1, 1)]));
}

#[test]
fn building_a_view_merges_every_uncommitted_predecessor() {
    let mut first = timed(1, 40, 0);
    first.diff = Duration::from_millis(5);
    let log = vec![first, timed(2, 40, 0)];
    assert_eq!(speculate(&log, 2, Speculation::default()).speedup, 2.0);
    let views = speculate(
        &log,
        2,
        Speculation {
            views: true,
            ..Speculation::default()
        },
    );
    // The second starts while the first is uncommitted, so it merges it.
    assert!((views.speedup - 80.0 / 45.0).abs() < 1e-9);
    assert_eq!(views.views, Duration::from_millis(5));
    let report = summary(&log);
    assert_eq!(report["speculation"]["diff_ms"]["max"], 5.0);
    // Neither commit is a turn, so each is known only once the one before
    // it commits.
    assert_eq!(report["speculation"]["with_views"]["4"], 1.0);
}
