//! Each committed transaction's read and write sets, for offline measurement
//! only: the `read-sets` feature. Recording starts when a command or AI turn
//! captures its candidate and ends when that candidate is published. See the
//! parallel-regions plan, `docs/plans/parallel-regions.md`.
//!
//! An AI turn's reads are split in two. The simulation's execution of the
//! intention, with every pass it runs, is the work a worker would run ahead.
//! What the host does afterwards (region transitions, intention changes,
//! observations) runs on the commit thread in commit order, so it adds serial
//! cost but never invalidates work run ahead. Commands are not split: all of
//! their reads count as simulation reads.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use tor_simulation::read_set::{ReadSet, Recording};
use tor_simulation::{Game, WorldState, WriteSet};
use tor_world::RegionId;

/// What one commit read and wrote. `reads` is `None` when the commit was not
/// a recorded command or AI turn, such as a region transition. `host_reads`
/// is what the host read after the simulation's execution, when the commit
/// marked that point with [`host_phase`].
#[derive(Clone, Debug)]
pub struct CommitAccess {
    pub reads: Option<ReadSet>,
    pub host_reads: Option<ReadSet>,
    pub writes: WriteSet,
}

// The engine commits on one thread, so the log is per thread too.
thread_local! {
    static ACTIVE: RefCell<Option<Recording>> = const { RefCell::new(None) };
    static SIMULATION: RefCell<Option<ReadSet>> = const { RefCell::new(None) };
    static LOG: RefCell<Vec<CommitAccess>> = const { RefCell::new(Vec::new()) };
}

/// Start recording a transaction on this thread, abandoning any earlier one
/// that never committed.
pub(crate) fn begin() {
    SIMULATION.with(|simulation| simulation.borrow_mut().take());
    ACTIVE.with(|active| {
        let mut active = active.borrow_mut();
        drop(active.take());
        *active = Some(Recording::start());
    });
}

/// The simulation's execution has ended: what is read from here until the
/// commit is the host's. Does nothing when no transaction is recording.
pub(crate) fn host_phase() {
    ACTIVE.with(|active| {
        let mut active = active.borrow_mut();
        if let Some(recording) = active.take() {
            SIMULATION.with(|simulation| *simulation.borrow_mut() = Some(recording.finish()));
            *active = Some(Recording::start());
        }
    });
}

/// Log the commit of `result` over `base`. A recording that `recorded` doesn't
/// claim belongs to an abandoned transaction and is discarded.
pub(crate) fn commit(recorded: bool, base: &Game, result: &Game) {
    let recording = ACTIVE
        .with(|active| active.borrow_mut().take())
        .map(Recording::finish);
    let simulation = SIMULATION.with(|simulation| simulation.borrow_mut().take());
    let (reads, host_reads) = match simulation {
        Some(simulation) => (Some(simulation), recording),
        None => (recording, None),
    };
    let resolve = |reads: Option<ReadSet>| {
        reads
            .filter(|_| recorded)
            .map(|reads| reads.resolve(&[base, result]))
    };
    let (reads, host_reads) = (resolve(reads), resolve(host_reads));
    let writes = result.write_set_since(base);
    LOG.with(|log| {
        log.borrow_mut().push(CommitAccess {
            reads,
            host_reads,
            writes,
        })
    });
}

/// Every commit logged on this thread so far, oldest first, leaving the log
/// empty.
pub fn take() -> Vec<CommitAccess> {
    LOG.with(|log| std::mem::take(&mut *log.borrow_mut()))
}

/// World-wide writes that only the commit thread makes, in commit order. The
/// estimate below doesn't count them as conflicts.
const COMMIT_ORDERED: [WorldState; 2] = [WorldState::Events, WorldState::Tick];

fn barrier(access: &CommitAccess) -> bool {
    access.reads.as_ref().is_none_or(ReadSet::scanned)
        || access
            .writes
            .world
            .iter()
            .any(|state| !COMMIT_ORDERED.contains(state) && !state.reads_recorded())
}

/// Commits per step if `workers` ran commits ahead in commit order, each
/// costing one step. A commit waits for every earlier commit that wrote a
/// region or keyed world-wide state it read. A barrier, a commit that scanned, wasn't recorded or
/// wrote other world-wide state, waits for every earlier commit, and every
/// later commit waits for it.
pub fn lookahead_rate(log: &[CommitAccess], workers: usize) -> f64 {
    lookahead(log, workers).0
}

/// [`lookahead_rate`], and what held each commit that waited for an earlier
/// commit rather than for a worker: `barrier` for a barrier, `fence` for the
/// latest barrier, `region` for a region it read, or the keyed world-wide
/// state it read. Ties name the first of those.
pub fn lookahead_waits(log: &[CommitAccess], workers: usize) -> BTreeMap<String, usize> {
    lookahead(log, workers).1
}

fn lookahead(log: &[CommitAccess], workers: usize) -> (f64, BTreeMap<String, usize>) {
    let mut waits = BTreeMap::<String, usize>::new();
    if log.is_empty() {
        return (0.0, waits);
    }
    let mut free: BinaryHeap<std::cmp::Reverse<u64>> =
        (0..workers.max(1)).map(|_| std::cmp::Reverse(0)).collect();
    let mut written: BTreeMap<RegionId, u64> = BTreeMap::new();
    let mut keyed: BTreeMap<WorldState, u64> = BTreeMap::new();
    let (mut fence, mut latest) = (0u64, 0u64);
    for access in log {
        let (ready, cause) = if barrier(access) {
            (latest, "barrier".to_owned())
        } else {
            let reads = access.reads.as_ref().expect("recorded");
            let regions = reads
                .regions
                .iter()
                .filter_map(|region| written.get(region))
                .map(|end| (*end, "region".to_owned()));
            let world = reads
                .world
                .iter()
                .filter_map(|state| keyed.get(state).map(|end| (*end, format!("{state:?}"))));
            regions
                .chain(world)
                .fold((fence, "fence".to_owned()), |held, next| {
                    if next.0 > held.0 {
                        next
                    } else {
                        held
                    }
                })
        };
        let std::cmp::Reverse(worker) = free.pop().expect("worker");
        if ready > worker {
            *waits.entry(cause).or_default() += 1;
        }
        let end = ready.max(worker) + 1;
        free.push(std::cmp::Reverse(end));
        latest = latest.max(end);
        if barrier(access) {
            fence = end;
        }
        for region in &access.writes.regions {
            let last = written.entry(*region).or_default();
            *last = (*last).max(end);
        }
        for state in access
            .writes
            .world
            .iter()
            .filter(|state| state.reads_recorded())
        {
            let last = keyed.entry(*state).or_default();
            *last = (*last).max(end);
        }
    }
    (log.len() as f64 / latest as f64, waits)
}

/// A compact report of `log` for the measurement output.
pub fn summary(log: &[CommitAccess]) -> serde_json::Value {
    let recorded: Vec<&ReadSet> = log.iter().filter_map(|a| a.reads.as_ref()).collect();
    let mut read_regions = BTreeMap::<usize, usize>::new();
    let mut scans = BTreeMap::<&str, usize>::new();
    for reads in &recorded {
        *read_regions.entry(reads.regions.len()).or_default() += 1;
        for site in reads.scans.keys() {
            *scans.entry(site.as_str()).or_default() += 1;
        }
    }
    let mut host_scans = BTreeMap::<&str, usize>::new();
    let mut host_read_regions = BTreeMap::<usize, usize>::new();
    for reads in log.iter().filter_map(|a| a.host_reads.as_ref()) {
        *host_read_regions.entry(reads.regions.len()).or_default() += 1;
        for site in reads.scans.keys() {
            *host_scans.entry(site.as_str()).or_default() += 1;
        }
    }
    let mut write_regions = BTreeMap::<usize, usize>::new();
    let mut world = BTreeMap::<String, usize>::new();
    for access in log {
        *write_regions
            .entry(access.writes.regions.len())
            .or_default() += 1;
        for state in &access.writes.world {
            *world.entry(format!("{state:?}")).or_default() += 1;
        }
    }
    let unscanned = recorded.iter().filter(|reads| !reads.scanned()).count();
    let clock_advances = recorded
        .iter()
        .filter(|reads| reads.clock_advances > 0)
        .count();
    let barriers = log.iter().filter(|access| barrier(access)).count();
    let regions: BTreeSet<RegionId> = log
        .iter()
        .flat_map(|access| access.writes.regions.iter().copied())
        .collect();
    serde_json::json!({
        "commits": log.len(),
        "recorded": recorded.len(),
        "unscanned": unscanned,
        "barriers": barriers,
        "clock_advances": clock_advances,
        "regions_written": regions.len(),
        "read_regions": read_regions,
        "scans_by_site": scans,
        "host_phase_commits": log.iter().filter(|a| a.host_reads.is_some()).count(),
        "host_read_regions": host_read_regions,
        "host_scans_by_site": host_scans,
        "write_regions": write_regions,
        "world_writes": world,
        "lookahead_commits_per_step": {
            "assumes": "unit cost per commit; event history and clock are commit-ordered; host reads after an AI turn's execution run on the commit thread",
            "2": lookahead_rate(log, 2),
            "4": lookahead_rate(log, 4),
            "8": lookahead_rate(log, 8),
        },
        "lookahead_waits_4_workers": lookahead_waits(log, 4),
    })
}

#[cfg(test)]
#[path = "access_log_tests.rs"]
mod tests;
