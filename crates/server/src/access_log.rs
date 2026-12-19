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
//!
//! Each commit is timed the same way. Its execution, from capturing the
//! candidate to the end of the simulation's execution, is what a worker would
//! run. Everything else on the engine thread is serial: the host's work after
//! the execution, publication, and whatever ran between the previous commit
//! and this capture, such as scheduling, saving and abandoned candidates.
//! A driver that does its own work between calls into the engine marks each
//! call with [`engine_entered`], so that work isn't counted.
//!
//! The simulation divides a recorded execution into units: the transition
//! itself, each clock advance, and each preparation visit after it (see
//! `tor_simulation::read_set::unit`). Each unit keeps its own reads, writes
//! and time, so [`charged_speedup_in_units`] can treat it as a commit of its
//! own. Separating the units' writes is the recording's own work, done after
//! the commit is timed and not counted against the next one.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::time::{Duration, Instant};

use tor_simulation::read_set::{ReadSet, Recording, Unit, UnitKind};
use tor_simulation::{ActorId, Game, WorldState, WriteSet};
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
    pub timing: CommitTiming,
    /// The units of a recorded execution, in order; empty for an unrecorded
    /// commit. The last unit's writes include the host's. Together they
    /// write at least what the commit wrote, and more when a unit restores
    /// what an earlier one changed.
    pub units: Vec<UnitAccess>,
    /// Whose turn the commit was, and whose the scheduler expected next.
    pub schedule: Schedule,
    /// The observers whose event receipts the commit changed.
    pub receipts: BTreeSet<ActorId>,
    /// How long finding the commit's writes took: about what merging them
    /// into a view built for a later execution would cost.
    pub diff: Duration,
}

/// The scheduler's view around one commit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Schedule {
    /// For a recorded commit, the actor the scheduler named before it.
    pub turn: Option<ActorId>,
    /// The turns the scheduler expects after the commit, nearest first, if
    /// nothing changed their readiness: [`PREDICTED_TURNS`] of them at most.
    pub next: Vec<ActorId>,
}

/// How many turns ahead [`Schedule::next`] looks.
pub const PREDICTED_TURNS: usize = 16;

/// One unit of a recorded execution: what it read and wrote, and how long it
/// ran. Its reads are part of its commit's `reads`, and its writes part of
/// the commit's `writes`.
#[derive(Clone, Debug)]
pub struct UnitAccess {
    pub kind: UnitKind,
    pub reads: ReadSet,
    pub writes: WriteSet,
    pub execute: Duration,
}

/// How long one commit took on the engine thread, split into the part a
/// worker could run ahead and the part only the commit thread can run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommitTiming {
    /// The simulation's execution of a recorded command or AI turn.
    pub execute: Duration,
    /// Everything else since the previous commit.
    pub serial: Duration,
    /// The part of `serial` that was the host's work after a split
    /// execution, up to the commit.
    pub host: Duration,
}

// The engine commits on one thread, so the log is per thread too.
thread_local! {
    static ACTIVE: RefCell<Option<Recording>> = const { RefCell::new(None) };
    static SIMULATION: RefCell<Option<(ReadSet, Vec<Unit>)>> = const { RefCell::new(None) };
    static LOG: RefCell<Vec<CommitAccess>> = const { RefCell::new(Vec::new()) };
    static BEGAN: Cell<Option<Instant>> = const { Cell::new(None) };
    static HOSTED: Cell<Option<Instant>> = const { Cell::new(None) };
    static COMMITTED: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Start recording a transaction on this thread, abandoning any earlier one
/// that never committed.
pub(crate) fn begin() {
    BEGAN.set(Some(Instant::now()));
    HOSTED.set(None);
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
            HOSTED.set(Some(Instant::now()));
            let finished = recording.finish_units();
            SIMULATION.with(|simulation| *simulation.borrow_mut() = Some(finished));
            *active = Some(Recording::start());
        }
    });
}

/// The driver hands control back to the engine. The time since the previous
/// commit was the driver's own, such as a bench's checks of what it got
/// back, so the next commit's serial time counts only from here.
pub fn engine_entered() {
    if COMMITTED.get().is_some() {
        COMMITTED.set(Some(Instant::now()));
    }
}

/// Log the commit of `result` over `base`. A recording that `recorded` doesn't
/// claim belongs to an abandoned transaction and is discarded.
pub(crate) fn commit(recorded: bool, base: &Game, result: &Game) {
    let recording = ACTIVE
        .with(|active| active.borrow_mut().take())
        .map(Recording::finish_units);
    let simulation = SIMULATION.with(|simulation| simulation.borrow_mut().take());
    let (simulation, host_reads) = match simulation {
        Some(simulation) => (Some(simulation), recording.map(|(reads, _)| reads)),
        None => (recording, None),
    };
    let (reads, units) = simulation
        .filter(|_| recorded)
        .map_or((None, Vec::new()), |(reads, units)| (Some(reads), units));
    let resolve = |reads: ReadSet| reads.resolve(&[base, result]);
    let (reads, host_reads) = (
        reads.map(resolve),
        host_reads.filter(|_| recorded).map(resolve),
    );
    let diffing = Instant::now();
    let writes = result.write_set_since(base);
    let diff = diffing.elapsed();
    let mut timing = commit_timing(recorded);
    let schedule = Schedule {
        turn: reads
            .is_some()
            .then(|| base.predicted_turns(1).first().copied())
            .flatten(),
        next: result.predicted_turns(PREDICTED_TURNS),
    };
    let receipts = result.receipts_written_since(base);
    let units = unit_accesses(units, base, result);
    if !units.is_empty() {
        // The units' own times leave out the recording's snapshots.
        timing.execute = units.iter().map(|unit| unit.execute).sum();
    }
    LOG.with(|log| {
        log.borrow_mut().push(CommitAccess {
            reads,
            host_reads,
            writes,
            timing,
            units,
            schedule,
            receipts,
            diff,
        })
    });
    // Telling the units apart was the recording's work, not the engine's.
    COMMITTED.set(Some(Instant::now()));
}

/// Each unit's writes, from its start to the next unit's, or to `result` for
/// the last, and its reads resolved over the same two games.
fn unit_accesses(mut units: Vec<Unit>, base: &Game, result: &Game) -> Vec<UnitAccess> {
    let starts: Vec<Option<Game>> = units.iter_mut().map(|unit| unit.start.take()).collect();
    units
        .into_iter()
        .enumerate()
        .map(|(index, unit)| {
            let start = starts[index].as_ref().unwrap_or(base);
            let end = starts
                .get(index + 1)
                .map_or(result, |next| next.as_ref().expect("a later unit's start"));
            UnitAccess {
                kind: unit.kind,
                reads: unit.reads.resolve(&[start, end]),
                writes: end.write_set_since(start),
                execute: unit.execute,
            }
        })
        .collect()
}

/// Time the commit ending now. An unrecorded commit is serial throughout.
fn commit_timing(recorded: bool) -> CommitTiming {
    let now = Instant::now();
    let previous = COMMITTED.replace(Some(now));
    let (began, hosted) = (BEGAN.take(), HOSTED.take());
    let since = |from: Option<Instant>, to: Instant| {
        from.map_or(Duration::ZERO, |from| to.saturating_duration_since(from))
    };
    match began.filter(|_| recorded) {
        Some(began) => {
            let executed = hosted.unwrap_or(now);
            CommitTiming {
                execute: executed.saturating_duration_since(began),
                serial: since(previous, began) + now.saturating_duration_since(executed),
                host: since(hosted, now),
            }
        }
        None => CommitTiming {
            execute: Duration::ZERO,
            serial: since(previous.or(began), now),
            host: Duration::ZERO,
        },
    }
}

/// Every commit logged on this thread so far, oldest first, leaving the log
/// empty.
pub fn take() -> Vec<CommitAccess> {
    // The next commit is timed from its own capture, not from the last one.
    COMMITTED.set(None);
    LOG.with(|log| std::mem::take(&mut *log.borrow_mut()))
}

/// World-wide writes that only the commit thread makes, in commit order. The
/// estimate below doesn't count them as conflicts.
const COMMIT_ORDERED: [WorldState; 2] = [WorldState::Events, WorldState::Tick];

fn barrier(access: &CommitAccess) -> bool {
    barrier_of(access.reads.as_ref(), &access.writes)
}

/// Whether a commit that read `reads` (`None` when unrecorded) and wrote
/// `writes` must run alone.
fn barrier_of(reads: Option<&ReadSet>, writes: &WriteSet) -> bool {
    reads.is_none_or(ReadSet::scanned)
        || writes
            .world
            .iter()
            .any(|state| !COMMIT_ORDERED.contains(state) && !state.reads_recorded())
}

/// World-wide state that lives only while a transaction runs: each starts
/// and ends with it as it was, so commits never write it, but the units of
/// one commit hand it on to each other.
const TRANSACTION_SCOPED: [WorldState; 1] = [WorldState::Continuations];

/// [`barrier_of`] for a unit, which may write transaction-scoped state
/// without being a barrier; see [`commit_local`].
fn unit_barrier(reads: &ReadSet, writes: &WriteSet) -> bool {
    reads.scanned()
        || writes.world.iter().any(|state| {
            !COMMIT_ORDERED.contains(state)
                && !state.reads_recorded()
                && !TRANSACTION_SCOPED.contains(state)
        })
}

/// Whether a unit writes transaction-scoped state, so that it waits for the
/// earlier units of its commit to execute, and the later ones wait for it.
/// That state is the transaction's own, so the wait is for execution, not
/// for the commit, which waits for earlier commits.
fn commit_local(writes: &WriteSet) -> bool {
    writes
        .world
        .iter()
        .any(|state| TRANSACTION_SCOPED.contains(state))
}

/// What [`charged`] schedules: a commit, or one unit of a commit.
struct Piece<'a> {
    reads: Option<Cow<'a, ReadSet>>,
    writes: &'a WriteSet,
    /// What later commits see of `writes`: the commit's own writes that no
    /// later unit of the commit writes again.
    published: Cow<'a, WriteSet>,
    execute: Duration,
    serial: Duration,
    /// Whether this is a unit rather than a whole commit.
    unit: bool,
    kind: Option<UnitKind>,
    /// Whether this is the first piece of its commit.
    first: bool,
}

impl<'a> Piece<'a> {
    fn commit(access: &'a CommitAccess) -> Self {
        Self {
            reads: access.reads.as_ref().map(Cow::Borrowed),
            writes: &access.writes,
            published: Cow::Borrowed(&access.writes),
            execute: access.timing.execute,
            serial: access.timing.serial,
            unit: false,
            kind: None,
            first: true,
        }
    }

    /// The commit's units in order, the last carrying the commit's serial
    /// part, or the whole commit when it has no units.
    fn units(access: &'a CommitAccess) -> Vec<Self> {
        Self::units_with(access, false)
    }

    /// [`Piece::units`], with the host's work after the execution moved
    /// into the last unit when `host_on_workers`: its time leaves the
    /// serial part, and its reads, without their scans, join the unit's.
    fn units_with(access: &'a CommitAccess, host_on_workers: bool) -> Vec<Self> {
        if access.units.is_empty() {
            return vec![Self::commit(access)];
        }
        let mut later = WriteSet::default();
        let mut published = Vec::with_capacity(access.units.len());
        for unit in access.units.iter().rev() {
            published.push(WriteSet {
                regions: (unit.writes.regions.iter())
                    .filter(|r| access.writes.regions.contains(r) && !later.regions.contains(r))
                    .copied()
                    .collect(),
                world: (unit.writes.world.iter())
                    .filter(|s| access.writes.world.contains(s) && !later.world.contains(s))
                    .copied()
                    .collect(),
            });
            later.regions.extend(unit.writes.regions.iter().copied());
            later.world.extend(unit.writes.world.iter().copied());
        }
        published.reverse();
        let last = access.units.len() - 1;
        let host = access.host_reads.as_ref().filter(|_| host_on_workers);
        (access.units.iter().zip(published).enumerate())
            .map(|(index, (unit, published))| {
                let mut piece = Self {
                    reads: Some(Cow::Borrowed(&unit.reads)),
                    writes: &unit.writes,
                    published: Cow::Owned(published),
                    execute: unit.execute,
                    serial: Duration::ZERO,
                    unit: true,
                    kind: Some(unit.kind),
                    first: index == 0,
                };
                if index == last {
                    piece.serial = access.timing.serial;
                    if let Some(host) = host {
                        let mut reads = unit.reads.clone();
                        reads.regions.extend(host.regions.iter().copied());
                        reads.world.extend(host.world.iter().copied());
                        piece.reads = Some(Cow::Owned(reads));
                        piece.execute += access.timing.host;
                        piece.serial = piece.serial.saturating_sub(access.timing.host);
                    }
                }
                piece
            })
            .collect()
    }
}

/// Commits per step if `workers` ran commits ahead in commit order, each
/// costing one step. A commit waits for every earlier commit that wrote a
/// region or keyed world-wide state it read. A barrier, a commit that scanned, wasn't recorded or
/// wrote other world-wide state, waits for every earlier commit, and every
/// later commit waits for it.
pub fn lookahead_rate(log: &[CommitAccess], workers: usize) -> f64 {
    lookahead(log, workers).0
}

/// How many times faster than one thread the log would run if `workers` ran
/// executions ahead and one commit thread ran the serial parts, in commit
/// order. An execution starts once a worker is free and every commit it
/// depends on, as in [`lookahead_rate`], has committed. A commit's serial part
/// starts once its execution is done and the previous commit has committed.
pub fn charged_speedup(log: &[CommitAccess], workers: usize) -> f64 {
    charged(log.iter().map(Piece::commit), workers, false).0
}

/// [`charged_speedup`] if an execution could read what an earlier commit
/// wrote as soon as that commit's execution ended, rather than once it
/// committed: a runtime that forwards uncommitted results in commit order
/// and validates them at commit. It assumes no execution is ever redone.
pub fn charged_speedup_forwarding(log: &[CommitAccess], workers: usize) -> f64 {
    charged(log.iter().map(Piece::commit), workers, true).0
}

/// [`charged_speedup`] with each recorded commit's units as commits of their
/// own, committing in order; the last unit of each commit runs that commit's
/// serial part. A unit starts once the earlier commits whose writes it read
/// have committed what it read, and once the earlier units of its own commit
/// that wrote what it read have executed. Other commits see only what a
/// commit wrote in the end, so a unit's write that a later unit of the same
/// commit undoes or writes again orders nothing outside it. A unit that
/// writes transaction-scoped state is a barrier within its commit only.
pub fn charged_speedup_in_units(log: &[CommitAccess], workers: usize) -> f64 {
    charged(log.iter().flat_map(Piece::units), workers, false).0
}

/// [`charged_speedup_in_units`], forwarding as [`charged_speedup_forwarding`]
/// does.
pub fn charged_speedup_in_units_forwarding(log: &[CommitAccess], workers: usize) -> f64 {
    charged(log.iter().flat_map(Piece::units), workers, true).0
}

/// What held the units of [`charged_speedup_in_units`] after a worker was
/// free, in milliseconds by unit kind and cause: `barrier` for a barrier,
/// `fence` for the latest barrier, `region` or a keyed state for an earlier
/// commit's write, `local region` or `local` and a keyed state for an
/// earlier unit's write in the same commit, `local barrier` for a
/// commit-local unit or the latest one. Ties name the first of those.
pub fn unit_waits(log: &[CommitAccess], workers: usize) -> BTreeMap<String, f64> {
    charged(log.iter().flat_map(Piece::units), workers, false).1
}

/// [`charged_speedup_in_units`] if the host's work after each split
/// execution ran on the workers, as the last unit of its commit, and read
/// only the regions and keyed state it reads now, without its scans: what
/// narrowing the host phase could buy at most.
pub fn charged_speedup_with_host_on_workers(log: &[CommitAccess], workers: usize) -> f64 {
    let pieces = log
        .iter()
        .flat_map(|access| Piece::units_with(access, true));
    charged(pieces, workers, false).0
}

/// What a runtime that forwards writes and redoes stale work is assumed to
/// do in [`speculate`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Speculation {
    /// Find a stale execution only when it ends, rather than as soon as an
    /// earlier commit's execution replaces something it read.
    pub lazy: bool,
    /// Treat each observer's event receipts as keyed state that its readers
    /// depend on. Its writers' receipts are visible once they commit when
    /// `receipts_at_commit`, and once their execution ends otherwise.
    pub receipts: bool,
    pub receipts_at_commit: bool,
    /// Start a turn only once its actor is known: once the execution of an
    /// earlier commit has ended whose [`Schedule::next`], at most `window`
    /// turns before it, named its actor in its place. `None` knows every
    /// turn in advance.
    pub window: Option<usize>,
    /// Charge each execution for building its view: the [`CommitAccess::diff`]
    /// of every earlier commit still uncommitted when it starts.
    pub views: bool,
}

/// What [`speculate`] found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speculated {
    pub speedup: f64,
    /// Executions started again because something they read was replaced.
    pub reruns: usize,
    /// Worker time spent on executions that were started again.
    pub wasted: Duration,
    /// Worker time spent building views.
    pub views: Duration,
}

/// How much faster than one thread the log would run if `workers` ran
/// executions ahead without waiting for what they read, each reading the
/// latest execution's writes, and one commit thread ran the serial parts in
/// commit order. An execution is stale when an earlier commit's execution
/// ends after it started and wrote something it read; it is started again
/// once that is found, until it reads nothing stale. A barrier starts once
/// every earlier commit has committed. Only the useful work counts towards
/// the speedup: the commits' own execution and serial time, not reruns or
/// views. Executions of wrongly predicted turns are not charged.
pub fn speculate(log: &[CommitAccess], workers: usize, plan: Speculation) -> Speculated {
    let mut out = Speculated::default();
    let mut total = Duration::ZERO;
    let mut free: BinaryHeap<std::cmp::Reverse<Duration>> = (0..workers.max(1))
        .map(|_| std::cmp::Reverse(Duration::ZERO))
        .collect();
    let mut written: BTreeMap<RegionId, Duration> = BTreeMap::new();
    let mut keyed: BTreeMap<WorldState, Duration> = BTreeMap::new();
    let mut receipts: BTreeMap<ActorId, Duration> = BTreeMap::new();
    let (mut fence, mut committed) = (Duration::ZERO, Duration::ZERO);
    // When each commit's execution ended, and when it committed.
    let mut ended: Vec<Duration> = Vec::with_capacity(log.len());
    let mut commits: Vec<Duration> = Vec::with_capacity(log.len());
    for (index, access) in log.iter().enumerate() {
        total += access.timing.execute + access.timing.serial;
        let std::cmp::Reverse(worker) = free.pop().expect("worker");
        let execute = access.timing.execute;
        let end = match access.reads.as_ref().filter(|_| !barrier(access)) {
            None => committed.max(worker) + execute,
            Some(reads) => {
                let known = match plan.window {
                    None => Duration::ZERO,
                    Some(window) => turn_known(log, index, window, &ended).unwrap_or(committed),
                };
                let mut stale: Vec<Duration> = (reads.regions.iter())
                    .filter_map(|region| written.get(region))
                    .chain(reads.world.iter().filter_map(|state| keyed.get(state)))
                    .chain(
                        (reads.receipts.iter())
                            .filter(|_| plan.receipts)
                            .filter_map(|observer| receipts.get(observer)),
                    )
                    .copied()
                    .collect();
                stale.sort_unstable();
                // What building a view at `start` costs: merging every
                // earlier commit not yet committed.
                let view = |start: Duration| -> Duration {
                    if !plan.views {
                        return Duration::ZERO;
                    }
                    (commits.iter().rev())
                        .zip(log[..index].iter().rev())
                        .take_while(|(at, _)| **at > start)
                        .map(|(_, earlier)| earlier.diff)
                        .sum()
                };
                let mut start = worker.max(fence).max(known);
                while let Some(replaced) = stale.iter().find(|at| **at > start).copied() {
                    let found = if plan.lazy {
                        replaced.max(start + view(start) + execute)
                    } else {
                        replaced
                    };
                    out.reruns += 1;
                    out.wasted += found - start;
                    start = found;
                }
                let view = view(start);
                out.views += view;
                start + view + execute
            }
        };
        free.push(std::cmp::Reverse(end));
        committed = committed.max(end) + access.timing.serial;
        if barrier(access) {
            fence = committed;
        }
        for region in &access.writes.regions {
            written.insert(*region, end);
        }
        for state in access.writes.world.iter().filter(|s| s.reads_recorded()) {
            keyed.insert(*state, end);
        }
        let seen = if plan.receipts_at_commit {
            committed
        } else {
            end
        };
        for observer in &access.receipts {
            receipts.insert(*observer, seen);
        }
        ended.push(end);
        commits.push(committed);
    }
    if !committed.is_zero() {
        out.speedup = total.as_secs_f64() / committed.as_secs_f64();
    }
    out
}

/// When commit `index`'s actor is first known: the earliest end, among the
/// executions of the commits at most `window` turns before it, of one whose
/// [`Schedule::next`] named that actor in its place. `None` when none did,
/// or when the commit isn't a turn.
fn turn_known(
    log: &[CommitAccess],
    index: usize,
    window: usize,
    ended: &[Duration],
) -> Option<Duration> {
    let turn = log[index].schedule.turn?;
    let mut turns = 1;
    let mut known: Option<Duration> = None;
    for earlier in (0..index).rev() {
        if turns > window {
            break;
        }
        if log[earlier].schedule.next.get(turns - 1) == Some(&turn) {
            known = Some(known.map_or(ended[earlier], |at| at.min(ended[earlier])));
        }
        if log[earlier].schedule.turn.is_some() {
            turns += 1;
        }
    }
    known
}

/// How well each commit's [`Schedule::next`] predicted the turns after it:
/// for each distance `k`, the share of turns whose actor the latest commit
/// `k` turns earlier named `k`th; and, by turn, the furthest distance up to
/// `window` that named it, 0 for none.
pub fn turn_prediction(log: &[CommitAccess], window: usize) -> (Vec<f64>, BTreeMap<usize, usize>) {
    let mut hits = vec![(0usize, 0usize); window];
    let mut leads = BTreeMap::<usize, usize>::new();
    for (index, access) in log.iter().enumerate() {
        let Some(turn) = access.schedule.turn else {
            continue;
        };
        let mut turns = 1;
        let mut lead = 0;
        let mut counted = vec![false; window];
        for earlier in (0..index).rev() {
            if turns > window {
                break;
            }
            let named = log[earlier].schedule.next.get(turns - 1) == Some(&turn);
            if !counted[turns - 1] {
                counted[turns - 1] = true;
                hits[turns - 1].1 += 1;
                hits[turns - 1].0 += usize::from(named);
            }
            if named {
                lead = lead.max(turns);
            }
            if log[earlier].schedule.turn.is_some() {
                turns += 1;
            }
        }
        *leads.entry(lead).or_default() += 1;
    }
    let shares = hits
        .into_iter()
        .map(|(hit, of)| if of == 0 { 0.0 } else { hit as f64 / of as f64 })
        .collect();
    (shares, leads)
}

/// The speedup, and what the pieces waited for; see [`unit_waits`]. With
/// `forward`, a write is visible to later commits once its execution ends.
fn charged<'a>(
    pieces: impl Iterator<Item = Piece<'a>>,
    workers: usize,
    forward: bool,
) -> (f64, BTreeMap<String, f64>) {
    let mut waits = BTreeMap::<String, f64>::new();
    let mut total = Duration::ZERO;
    let mut free: BinaryHeap<std::cmp::Reverse<Duration>> = (0..workers.max(1))
        .map(|_| std::cmp::Reverse(Duration::ZERO))
        .collect();
    // When each region and keyed state was last committed, as later commits
    // see it.
    let mut written: BTreeMap<RegionId, Duration> = BTreeMap::new();
    let mut keyed: BTreeMap<WorldState, Duration> = BTreeMap::new();
    let (mut fence, mut committed) = (Duration::ZERO, Duration::ZERO);
    // Within the running commit: when each region and keyed state was last
    // written, when its latest commit-local unit finished executing, and
    // when all its units so far did.
    let mut local_written: BTreeMap<RegionId, Duration> = BTreeMap::new();
    let mut local_keyed: BTreeMap<WorldState, Duration> = BTreeMap::new();
    let (mut local_fence, mut local_executed) = (Duration::ZERO, Duration::ZERO);
    for piece in pieces {
        total += piece.execute + piece.serial;
        if piece.first {
            local_written.clear();
            local_keyed.clear();
            (local_fence, local_executed) = (Duration::ZERO, Duration::ZERO);
        }
        let reads = piece.reads.as_deref();
        let (barrier, local) = match reads.filter(|_| piece.unit) {
            Some(reads) => (
                unit_barrier(reads, piece.writes),
                commit_local(piece.writes),
            ),
            None => (barrier_of(reads, piece.writes), false),
        };
        let (ready, cause) = match reads.filter(|_| !barrier) {
            None => (committed.max(local_executed), "barrier".to_owned()),
            Some(reads) => {
                let mut held = (fence, "fence".to_owned());
                let mut hold = |at: Option<&Duration>, cause: &dyn Fn() -> String| {
                    if let Some(at) = at.filter(|at| **at > held.0) {
                        held = (*at, cause());
                    }
                };
                hold(Some(&local_fence), &|| "local barrier".to_owned());
                if local {
                    hold(Some(&local_executed), &|| "local barrier".to_owned());
                }
                for region in &reads.regions {
                    hold(written.get(region), &|| "region".to_owned());
                    hold(local_written.get(region), &|| "local region".to_owned());
                }
                for state in &reads.world {
                    hold(keyed.get(state), &|| format!("{state:?}"));
                    hold(local_keyed.get(state), &|| format!("local {state:?}"));
                }
                held
            }
        };
        let std::cmp::Reverse(worker) = free.pop().expect("worker");
        if let Some(kind) = piece.kind.filter(|_| ready > worker) {
            *waits.entry(format!("{kind:?}: {cause}")).or_default() += ms(ready - worker);
        }
        let executed = ready.max(worker) + piece.execute;
        free.push(std::cmp::Reverse(executed));
        committed = committed.max(executed) + piece.serial;
        if barrier {
            fence = committed;
        }
        local_executed = local_executed.max(executed);
        if local {
            local_fence = executed;
        }
        for region in &piece.writes.regions {
            local_written.insert(*region, executed);
        }
        for state in piece.writes.world.iter().filter(|s| s.reads_recorded()) {
            local_keyed.insert(*state, executed);
        }
        let visible = if forward { executed } else { committed };
        for region in &piece.published.regions {
            written.insert(*region, visible);
        }
        for state in piece.published.world.iter().filter(|s| s.reads_recorded()) {
            keyed.insert(*state, visible);
        }
    }
    if committed.is_zero() {
        return (0.0, waits);
    }
    (total.as_secs_f64() / committed.as_secs_f64(), waits)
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
        "timing_ms": {
            "execute": ms(log.iter().map(|a| a.timing.execute).sum()),
            "serial": ms(log.iter().map(|a| a.timing.serial).sum()),
            "host": ms(log.iter().map(|a| a.timing.host).sum()),
        },
        "speedup_charging_serial_cost": {
            "assumes": "measured execution runs on workers; every other part of each commit, and the time between commits, runs on one commit thread in commit order",
            "2": charged_speedup(log, 2),
            "4": charged_speedup(log, 4),
            "8": charged_speedup(log, 8),
        },
        "speedup_in_units": {
            "assumes": "as speedup_charging_serial_cost, with each recorded commit's units committing in order as commits of their own",
            "2": charged_speedup_in_units(log, 2),
            "4": charged_speedup_in_units(log, 4),
            "8": charged_speedup_in_units(log, 8),
        },
        "speedup_forwarding": {
            "assumes": "as speedup_charging_serial_cost, but a write is visible to later executions once its execution ends, not once it commits, and nothing is redone",
            "2": charged_speedup_forwarding(log, 2),
            "4": charged_speedup_forwarding(log, 4),
            "8": charged_speedup_forwarding(log, 8),
        },
        "speedup_in_units_forwarding": {
            "assumes": "as speedup_in_units, forwarding as speedup_forwarding",
            "2": charged_speedup_in_units_forwarding(log, 2),
            "4": charged_speedup_in_units_forwarding(log, 4),
            "8": charged_speedup_in_units_forwarding(log, 8),
        },
        "speedup_in_units_host_on_workers": {
            "assumes": "as speedup_in_units, with the host's work after each execution on the workers, reading its regions and keyed state but not scanning",
            "2": charged_speedup_with_host_on_workers(log, 2),
            "4": charged_speedup_with_host_on_workers(log, 4),
            "8": charged_speedup_with_host_on_workers(log, 8),
        },
        "units": unit_summary(log),
        "unit_waits_ms_4_workers": unit_waits(log, 4),
        "speculation": speculation_summary(log),
    })
}

/// [`speculate`] under each assumption in turn, each adding a cost to the
/// one before, with how well turns were predicted and what views cost.
fn speculation_summary(log: &[CommitAccess]) -> serde_json::Value {
    let eager = Speculation::default();
    let lazy = Speculation {
        lazy: true,
        ..eager
    };
    let receipts = Speculation {
        receipts: true,
        ..eager
    };
    let receipts_at_commit = Speculation {
        receipts_at_commit: true,
        ..receipts
    };
    let predicted = Speculation {
        window: Some(8),
        ..receipts_at_commit
    };
    let views = Speculation {
        views: true,
        ..predicted
    };
    let lazy_views = Speculation {
        lazy: true,
        ..views
    };
    let report = |plan: Speculation| {
        let at = |workers| speculate(log, workers, plan);
        let four = at(4);
        serde_json::json!({
            "2": at(2).speedup,
            "4": four.speedup,
            "8": at(8).speedup,
            "reruns_4_workers": four.reruns,
            "wasted_ms_4_workers": ms(four.wasted),
            "views_ms_4_workers": ms(four.views),
        })
    };
    let (shares, leads) = turn_prediction(log, 8);
    let mut diffs: Vec<Duration> = log.iter().map(|access| access.diff).collect();
    diffs.sort_unstable();
    let quantile = |q: f64| {
        diffs
            .get(((diffs.len() as f64 - 1.0) * q).round() as usize)
            .map_or(0.0, |d| ms(*d))
    };
    let mut receipt_reads = BTreeMap::<usize, usize>::new();
    for reads in log.iter().filter_map(|access| access.reads.as_ref()) {
        *receipt_reads.entry(reads.receipts.len()).or_default() += 1;
    }
    let mut receipt_writes = BTreeMap::<usize, usize>::new();
    for access in log {
        *receipt_writes.entry(access.receipts.len()).or_default() += 1;
    }
    serde_json::json!({
        "assumes": "whole commits; each execution reads the latest forwarded writes and is redone when one it read is replaced; useful work only",
        "eager": report(eager),
        "lazy": report(lazy),
        "receipts_forwarded": report(receipts),
        "receipts_at_commit": report(receipts_at_commit),
        "predicted_turns_8": report(predicted),
        "with_views": report(views),
        "lazy_with_views": report(lazy_views),
        "turn_prediction": {
            "named_kth_by_distance": shares,
            "furthest_lead": leads,
        },
        "diff_ms": {
            "total": ms(diffs.iter().sum()),
            "p50": quantile(0.5),
            "p95": quantile(0.95),
            "max": quantile(1.0),
        },
        "receipt_observers_read": receipt_reads,
        "receipt_observers_written": receipt_writes,
    })
}

/// The units of the recorded commits, by kind: how many, how long they ran,
/// how many regions each read and wrote, which world-wide state they wrote,
/// how many were barriers, and per commit how many units it had.
fn unit_summary(log: &[CommitAccess]) -> serde_json::Value {
    let mut kinds = BTreeMap::<String, serde_json::Value>::new();
    let units = || log.iter().flat_map(|access| &access.units);
    let names: BTreeSet<UnitKind> = units().map(|unit| unit.kind).collect();
    for kind in names {
        let of_kind = || units().filter(move |unit| unit.kind == kind);
        let mut read_regions = BTreeMap::<usize, usize>::new();
        let mut write_regions = BTreeMap::<usize, usize>::new();
        let mut world = BTreeMap::<String, usize>::new();
        for unit in of_kind() {
            *read_regions.entry(unit.reads.regions.len()).or_default() += 1;
            *write_regions.entry(unit.writes.regions.len()).or_default() += 1;
            for state in &unit.writes.world {
                *world.entry(format!("{state:?}")).or_default() += 1;
            }
        }
        kinds.insert(
            format!("{kind:?}"),
            serde_json::json!({
                "count": of_kind().count(),
                "execute_ms": ms(of_kind().map(|unit| unit.execute).sum()),
                "barriers": of_kind()
                    .filter(|unit| unit_barrier(&unit.reads, &unit.writes))
                    .count(),
                "commit_local": of_kind().filter(|unit| commit_local(&unit.writes)).count(),
                "read_regions": read_regions,
                "write_regions": write_regions,
                "world_writes": world,
            }),
        );
    }
    let mut per_commit = BTreeMap::<usize, usize>::new();
    for access in log.iter().filter(|access| !access.units.is_empty()) {
        *per_commit.entry(access.units.len()).or_default() += 1;
    }
    serde_json::json!({ "by_kind": kinds, "per_commit": per_commit })
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

#[cfg(test)]
#[path = "access_log_tests.rs"]
mod tests;
