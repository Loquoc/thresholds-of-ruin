//! Which regions a transition read, recorded while it runs.
//!
//! The stores report each read to a recorder on the current thread: reading
//! an actor or an item reads the region it is in, a lookup by location reads
//! that location's region, and a lookup of an absent identity reads the
//! region whose namespace would issue it. A read that visits every region,
//! such as iterating all actors, is a *scan*. Scans are counted by call site,
//! so the code paths that read the whole world can be found and narrowed. A
//! pass that must visit every loaded actor or item, such as a clock advance,
//! records a read of each loaded region instead (`loaded`).
//!
//! Recording exists only in test builds and with the `read-sets` feature.
//! Elsewhere every hook compiles to nothing. Recording starts with
//! [`Recording::start`] and ends with [`Recording::finish`]. Only one recording
//! runs on a thread at a time.
//!
//! Most world-wide state, such as geometry, content and scripts, is not
//! recorded: every write to it conflicts with every transition (see
//! [`crate::WriteSet::conflicts_with`]). State whose readers are known, such
//! as the intention queue's occupancy, records its reads as
//! [`ReadSet::world`], so a write to it conflicts only with those readers.

use std::collections::{BTreeMap, BTreeSet};
use tor_world::RegionId;

/// The regions a transition read, and the call sites that scanned every
/// region.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadSet {
    pub regions: BTreeSet<RegionId>,
    /// Region-wide reads, by `file:line` of the code that made them.
    pub scans: BTreeMap<String, usize>,
    /// Actors whose carried items were read. Their regions join `regions`
    /// when the set is [resolved](ReadSet::resolve).
    pub carriers: BTreeSet<crate::ActorId>,
    /// World-wide state read whose writers are recorded, such as
    /// [`crate::WorldState::IntentionCount`].
    pub world: BTreeSet<crate::WorldState>,
    /// Observers whose event receipts were read: which earlier events each
    /// may recall. The receipts are world-wide state, but each observer's
    /// row changes only when it witnesses an event.
    pub receipts: BTreeSet<crate::ActorId>,
    /// How many times the transition advanced the clock. Each advance reads
    /// every loaded region.
    pub clock_advances: usize,
}

impl ReadSet {
    /// Add the regions each carrier occupies in any of `games`, usually a
    /// transition's base and result.
    pub fn resolve(mut self, games: &[&crate::Game]) -> Self {
        for carrier in std::mem::take(&mut self.carriers) {
            for game in games {
                if let Some(actor) = game.actors.entries_get(&carrier) {
                    self.regions.insert(actor.location.region);
                }
            }
        }
        self
    }

    /// Whether the transition read every region.
    pub fn scanned(&self) -> bool {
        !self.scans.is_empty()
    }
}

#[cfg(any(test, feature = "read-sets"))]
mod active {
    use super::{ReadSet, Unit, UnitKind};
    use std::cell::RefCell;
    use std::time::Instant;

    /// A running recording: every read, and the reads of the unit running
    /// now (see [`super::unit()`]).
    pub(super) struct Active {
        pub(super) total: ReadSet,
        pub(super) unit: ReadSet,
        pub(super) kind: UnitKind,
        pub(super) began: Instant,
        pub(super) start: Option<crate::Game>,
        pub(super) units: Vec<Unit>,
    }

    impl Active {
        pub(super) fn new() -> Self {
            Self {
                total: ReadSet::default(),
                unit: ReadSet::default(),
                kind: UnitKind::Transition,
                began: Instant::now(),
                start: None,
                units: Vec::new(),
            }
        }

        /// End the running unit now and keep it.
        pub(super) fn close(&mut self) {
            let ended = Instant::now();
            self.units.push(Unit {
                kind: self.kind,
                reads: std::mem::take(&mut self.unit),
                execute: ended.saturating_duration_since(self.began),
                start: self.start.take(),
            });
        }
    }

    thread_local! {
        pub(super) static RECORDING: RefCell<Option<Active>> = const { RefCell::new(None) };
    }

    pub(super) fn with(mut record: impl FnMut(&mut ReadSet)) {
        RECORDING.with(|recording| {
            if let Some(active) = recording.borrow_mut().as_mut() {
                record(&mut active.total);
                record(&mut active.unit);
            }
        });
    }
}

/// What starts a unit of a recorded transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnitKind {
    /// Opening or closing a host transaction, and what the host did in its
    /// candidate before opening it.
    Framing,
    /// The transition's own work, up to its first boundary.
    Transition,
    /// Moving the clock: physics, due timers and the sweeps that follow.
    Clock,
    /// One owner's preparation visit, and the pass's work up to the next.
    Visit,
}

/// One part of a recorded transition, between two boundaries that
/// `unit` marks. Units run in order; each sees the earlier units' writes.
#[derive(Clone, Debug)]
pub struct Unit {
    pub kind: UnitKind,
    /// What the unit read.
    pub reads: ReadSet,
    /// How long it ran, without the recording's own snapshots.
    pub execute: std::time::Duration,
    /// The game when it began; `None` for the first unit, which began at the
    /// transition's base. The next unit's start, or the transition's result,
    /// is where it ended.
    pub start: Option<crate::Game>,
}

/// Mark where the running transition's next unit, of `kind`, begins, at
/// `game`. Measurement only: it keeps a snapshot of `game` so the units'
/// writes can be told apart, and does nothing unless reads are recorded.
#[inline]
pub(crate) fn unit(kind: UnitKind, game: &crate::Game) {
    #[cfg(any(test, feature = "read-sets"))]
    active::RECORDING.with(|recording| {
        if let Some(active) = recording.borrow_mut().as_mut() {
            active.close();
            active.kind = kind;
            active.start = Some(game.clone());
            active.began = std::time::Instant::now();
        }
    });
    #[cfg(not(any(test, feature = "read-sets")))]
    let _ = (kind, game);
}

/// Mark that a host transaction has just opened at `game`: the running unit
/// was its framing, and the transition's own work begins.
#[inline]
pub(crate) fn framed(game: &crate::Game) {
    #[cfg(any(test, feature = "read-sets"))]
    active::RECORDING.with(|recording| {
        if let Some(active) = recording.borrow_mut().as_mut() {
            active.kind = UnitKind::Framing;
        }
    });
    unit(UnitKind::Transition, game);
}

/// A read of world-wide `state` that records its readers.
#[inline]
pub(crate) fn world(state: crate::WorldState) {
    #[cfg(any(test, feature = "read-sets"))]
    active::with(|reads| {
        reads.world.insert(state);
    });
    #[cfg(not(any(test, feature = "read-sets")))]
    let _ = state;
}

/// A read of `observer`'s event receipts.
#[inline]
pub(crate) fn receipts(observer: crate::ActorId) {
    #[cfg(any(test, feature = "read-sets"))]
    active::with(|reads| {
        reads.receipts.insert(observer);
    });
    #[cfg(not(any(test, feature = "read-sets")))]
    let _ = observer;
}

/// A read of `region`'s state.
#[inline]
pub(crate) fn region(region: RegionId) {
    #[cfg(any(test, feature = "read-sets"))]
    active::with(|reads| {
        reads.regions.insert(region);
    });
    #[cfg(not(any(test, feature = "read-sets")))]
    let _ = region;
}

/// A read of every region's state, attributed to its caller.
#[inline]
#[track_caller]
pub(crate) fn scan() {
    #[cfg(any(test, feature = "read-sets"))]
    {
        let caller = std::panic::Location::caller();
        active::with(|reads| {
            *reads
                .scans
                .entry(format!("{}:{}", caller.file(), caller.line()))
                .or_default() += 1;
        });
    }
}

/// Answer `query`, a question about when work happens next, without
/// recording its reads. The scheduler answers these between transactions, in
/// commit order, so they belong to no transaction's read set. The query only
/// borrows the game, so it can't change it; a clock advance is recorded as a
/// [`clock_advance`] instead.
#[inline]
pub(crate) fn schedule<R>(query: impl FnOnce() -> R) -> R {
    unrecorded(query)
}

/// Run `check` without recording its reads: for the scheduler's queries, and
/// for debug checks that compare a pass with a sweep of the whole world.
#[inline]
pub(crate) fn unrecorded<R>(check: impl FnOnce() -> R) -> R {
    #[cfg(any(test, feature = "read-sets"))]
    let suspended = active::RECORDING.with(|recording| recording.borrow_mut().take());
    let answer = check();
    #[cfg(any(test, feature = "read-sets"))]
    if suspended.is_some() {
        active::RECORDING.with(|recording| *recording.borrow_mut() = suspended);
    }
    answer
}

/// A read of every loaded region: whatever lives in them, and any index over
/// it. Loading or unloading a region changes geometry, which conflicts with
/// every transition, so a write can't move an entry out of the regions read
/// here unseen. Use it where a pass visits every loaded actor or item, so
/// that the read names its regions rather than scanning.
#[inline]
pub(crate) fn loaded(regions: impl Iterator<Item = RegionId>) -> Loaded {
    #[cfg(any(test, feature = "read-sets"))]
    {
        let regions: Vec<RegionId> = regions.collect();
        active::with(|reads| reads.regions.extend(regions.iter().copied()));
    }
    #[cfg(not(any(test, feature = "read-sets")))]
    let _ = regions;
    Loaded(())
}

/// Proof that the running transaction read every loaded region (see
/// [`loaded`]). Store accessors that visit every loaded actor or item take it
/// in place of recording a scan.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Loaded(());

/// A clock advance: due work and physics in every loaded region, so a read of
/// each of them. It is counted, so measurements can tell advances apart.
#[inline]
pub(crate) fn clock_advance(regions: impl Iterator<Item = RegionId>) -> Loaded {
    #[cfg(any(test, feature = "read-sets"))]
    active::with(|reads| reads.clock_advances += 1);
    loaded(regions)
}

/// A read of items at `at`: ground in its region, or carried by an actor.
#[inline]
pub(crate) fn item_at(at: crate::ItemLocation) {
    match at {
        crate::ItemLocation::Ground(at) => region(at.region),
        crate::ItemLocation::Carried(_carrier) => {
            #[cfg(any(test, feature = "read-sets"))]
            active::with(|reads| {
                reads.carriers.insert(_carrier);
            });
        }
    }
}

/// A lookup of identity `id` that found nothing. Only the region whose
/// namespace issues `id` can create it, and setup identities can't be
/// created during play.
#[inline]
pub(crate) fn absent(id: u64) {
    let namespace = id >> 32;
    if namespace != 0 {
        region(RegionId(namespace));
    }
}

/// Records the reads made on this thread until [`Recording::finish`].
#[must_use = "a recording is read with finish"]
pub struct Recording(());

impl Recording {
    /// Start recording. Panics if this thread is already recording.
    pub fn start() -> Self {
        #[cfg(any(test, feature = "read-sets"))]
        active::RECORDING.with(|recording| {
            let mut recording = recording.borrow_mut();
            assert!(recording.is_none(), "one read recording per thread");
            *recording = Some(active::Active::new());
        });
        Self(())
    }

    /// Whether this build records reads at all.
    pub const fn available() -> bool {
        cfg!(any(test, feature = "read-sets"))
    }

    /// Stop and return what was read. Empty when this build doesn't record.
    pub fn finish(self) -> ReadSet {
        self.finish_units().0
    }

    /// Stop and return what was read, and the units `unit` divided it
    /// into, in order: at least one when this build records.
    pub fn finish_units(self) -> (ReadSet, Vec<Unit>) {
        let finished = self.take();
        std::mem::forget(self);
        finished
    }

    fn take(&self) -> (ReadSet, Vec<Unit>) {
        #[cfg(any(test, feature = "read-sets"))]
        return active::RECORDING
            .with(|recording| recording.borrow_mut().take())
            .map(|mut active| {
                active.close();
                (active.total, active.units)
            })
            .unwrap_or_default();
        #[cfg(not(any(test, feature = "read-sets")))]
        Default::default()
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.take();
    }
}

#[cfg(test)]
#[path = "read_set_tests.rs"]
mod tests;
