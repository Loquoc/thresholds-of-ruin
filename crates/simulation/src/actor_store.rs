//! Authoritative actors, anchor-region membership and derived portal-local bodies.
//! Mutations cannot escape through a mutable map. Geometry witnesses and dirty
//! identities control reuse; neither participates in saved state or equality.
use crate::mutation::{MutationChange, MutationCursor, MutationLedger, MutationStamp};
use crate::navigation_map::RegionMap;
use crate::{Actor, ActorId, BodySpec};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, DerefMut, Index};
use std::sync::atomic::{AtomicU64, Ordering};
use tor_world::{CacheCell, GeometrySnapshot, Location, Position, RegionId, Shared, World};

type Members = Shared<BTreeMap<RegionId, Shared<BTreeSet<ActorId>>>>;
type Occupants = Shared<BTreeMap<ActorId, u8>>;
pub(crate) type BodyCells = Shared<Vec<(Location, u8)>>;
type PerceivedBodies = Vec<(ActorId, BodyCells)>;

/// A touched identity, and where its body stood before the first change in a
/// ledger interval: enough to localize the change. No actor payload is
/// retained by mutation history; the body shape is a shared handle.
#[derive(Clone, Debug)]
pub(crate) struct ActorMutation {
    /// `None` when the actor did not exist before.
    pub(crate) before: Option<BodyPlacement>,
    /// Whether a write in the interval changed what the actor's region pins
    /// read besides its placement, or removed it. See [`PinInputs`].
    pub(crate) pins: bool,
}
impl ActorMutation {
    /// Whether `actor`, as it is now, stands where it stood before the
    /// interval and pins what it pinned then. Such an actor's own region
    /// pins name the regions they named before.
    pub(crate) fn kept_pins(&self, actor: &Actor) -> bool {
        !self.pins
            && self.before.as_ref().is_some_and(|before| {
                before.location == actor.location
                    && before.orientation == actor.orientation
                    && before.body == actor.body
            })
    }
}
impl MutationChange for ActorMutation {
    /// The earliest placement is the interval's start; any write's pin
    /// change is the interval's.
    fn append(&mut self, later: &Self) {
        self.pins |= later.pins;
    }
}

/// What an actor's region pins read besides where its body stands: being
/// alive, how far its nonvisual sense reaches, a fall it rides, its
/// preparation's target, launch cells, step destination and paid items, and
/// who reserved its conditions. See
/// `Game::live_regions` and the actor's contribution row. Compared before
/// and after each write, so residency can skip actors that only moved.
#[derive(PartialEq, Eq)]
struct PinInputs {
    alive: bool,
    sense: u8,
    fall: Option<ActorId>,
    target: Option<ActorId>,
    launch: Vec<Location>,
    step: Option<(Location, u8)>,
    payment: Vec<crate::ItemId>,
    reserved: Vec<ActorId>,
}
impl PinInputs {
    fn capture(actor: &Actor) -> Self {
        let pending = actor.pending.as_ref();
        let plan = pending.map(|pending| &pending.plan);
        let launch = plan
            .and_then(|plan| plan.as_ray().map(|ray| &ray.launch_footprint))
            .into_iter()
            .chain(plan.and_then(|plan| plan.as_projectile().map(|p| &p.launch_footprint)))
            .flat_map(|cells| cells.iter().copied())
            .collect();
        Self {
            alive: actor.alive(),
            sense: actor.nonvisual_range(),
            fall: actor.motion.active_fall.map(|fall| fall.owner),
            target: plan.and_then(|plan| plan.work().target()),
            launch,
            step: plan
                .and_then(|plan| plan.as_ability())
                .and_then(|plan| plan.step)
                .map(|step| (step.destination(), step.context.destination_orientation())),
            payment: pending
                .map(|pending| pending.item_payment.refs().iter().map(|r| r.item).collect())
                .unwrap_or_default(),
            reserved: actor
                .combat
                .as_ref()
                .map(|combat| {
                    combat
                        .creature()
                        .conditions()
                        .instances()
                        .filter_map(|entry| entry.reserved_by)
                        .collect()
                })
                .unwrap_or_default(),
        }
    }
}

/// Where an actor's body stands.
#[derive(Clone, Debug)]
pub(crate) struct BodyPlacement {
    pub(crate) location: Location,
    pub(crate) orientation: u8,
    pub(crate) body: Shared<BodySpec>,
}
impl BodyPlacement {
    pub(crate) fn of(actor: &Actor) -> Self {
        Self {
            location: actor.location,
            orientation: actor.orientation,
            body: actor.body.clone(),
        }
    }
}

// Like World perception versions, this is only a branch-safe derived cache
// witness. It is never persisted, ordered as gameplay, or compared by Game::eq.
static NEXT_PERCEPTION_REVISION: AtomicU64 = AtomicU64::new(1);
fn fresh_perception_revision() -> u64 {
    NEXT_PERCEPTION_REVISION.fetch_add(1, Ordering::Relaxed)
}

/// Every actor input used by sensed-hostile recovery. Future sensory capabilities
/// must update this witness together with observation::SceneWitness.
struct PerceptionInputs {
    perception: crate::perception::PerceptionCapabilities,
    nonvisual_range: u8,
    guise: crate::perception::GuiseState,
    recognized_guises: Vec<ActorId>,
    location: Location,
    orientation: u8,
    body: Shared<BodySpec>,
    alive: bool,
    faction: Option<String>,
    recovery_owner: bool,
    engagement: Option<crate::behavior::Engagement>,
    behavior_policy: Option<crate::behavior::BehaviorPolicy>,
}
impl PerceptionInputs {
    fn capture(actor: &Actor) -> Self {
        crate::diagnostics::perception_witness_capture();
        Self {
            perception: actor.perception().clone(),
            nonvisual_range: actor.nonvisual_range(),
            guise: actor.guise.clone(),
            recognized_guises: actor.discovery.recognized_guises(),
            location: actor.location,
            orientation: actor.orientation,
            body: actor.body.clone(),
            alive: actor.alive(),
            faction: actor
                .combat
                .as_ref()
                .map(|combat| combat.identity.faction.clone()),
            recovery_owner: watches_recovery(actor),
            engagement: actor.behavior.engagement,
            behavior_policy: actor.behavior_policy(),
        }
    }
    fn matches(&self, actor: &Actor) -> bool {
        self.perception == *actor.perception()
            && self.nonvisual_range == actor.nonvisual_range()
            && self.guise == actor.guise
            && self.recognized_guises == actor.discovery.recognized_guises()
            && self.location == actor.location
            && self.orientation == actor.orientation
            && self.body == actor.body
            && self.alive == actor.alive()
            && self.faction.as_deref()
                == actor
                    .combat
                    .as_ref()
                    .map(|combat| combat.identity.faction.as_str())
            && self.recovery_owner == watches_recovery(actor)
            && self.engagement == actor.behavior.engagement
            && self.behavior_policy == actor.behavior_policy()
    }
}

/// Compact always-on visibility inputs. Guise recognition changes identity
/// authority; other knowledge, failed receipts, health amounts and clocks do not.
#[derive(PartialEq, Eq)]
struct VisibilityInputs {
    faction: Option<String>,
    continual_stealth: Option<u32>,
    invisible: bool,
    see_invisible: bool,
    sight: bool,
    nonvisual_range: u8,
    guised: bool,
    recognized_guises: Vec<ActorId>,
    location: Location,
    orientation: u8,
    body: Shared<BodySpec>,
    alive: bool,
}
impl VisibilityInputs {
    fn capture(actor: &Actor) -> Self {
        let perception = actor
            .combat
            .as_ref()
            .map(|combat| &combat.creature().derived().perception);
        Self {
            faction: actor.combat.as_ref().map(|c| c.identity.faction.clone()),
            continual_stealth: perception.and_then(|p| p.continual_stealth),
            invisible: perception.is_some_and(|p| p.invisible),
            see_invisible: perception.is_some_and(|p| p.see_invisible),
            sight: perception.is_none_or(|p| p.sight),
            nonvisual_range: actor.nonvisual_range(),
            guised: actor.guise.appearance().is_some(),
            recognized_guises: actor.discovery.recognized_guises(),
            location: actor.location,
            orientation: actor.orientation,
            body: actor.body.clone(),
            alive: actor.alive(),
        }
    }
}

fn add_member(regions: &mut Members, region: RegionId, id: ActorId) {
    regions.entry(region).or_default().insert(id);
}

fn remove_member(regions: &mut Members, region: RegionId, id: ActorId) {
    let members = regions.get_mut(&region).expect("indexed actor region");
    assert!(members.remove(&id), "indexed actor identity");
    if members.is_empty() {
        regions.remove(&region);
    }
}

/// The latest changes of actors' visibility inputs, oldest first: the epoch
/// each one drew, and whose it was. Epochs are globally unique, so finding
/// one here proves it is this store's own past, on whichever branch.
#[derive(Clone, Copy)]
struct VisibilityLog {
    changes: [(u64, ActorId); Self::KEPT],
    len: usize,
}

impl Default for VisibilityLog {
    /// Knows nothing, not even the epoch it begins at.
    fn default() -> Self {
        Self {
            changes: [(0, ActorId(0)); Self::KEPT],
            len: 0,
        }
    }
}

impl VisibilityLog {
    const KEPT: usize = 32;

    /// A store that begins at `epoch`.
    fn starting(epoch: u64) -> Self {
        let mut log = Self::default();
        log.push(epoch, ActorId(0));
        log
    }

    fn push(&mut self, epoch: u64, id: ActorId) {
        if self.len == Self::KEPT {
            self.changes.copy_within(1.., 0);
            self.len -= 1;
        }
        self.changes[self.len] = (epoch, id);
        self.len += 1;
    }

    /// Whose inputs changed after `epoch`, or nothing when it is too old or
    /// another branch's.
    fn since(&self, epoch: u64) -> Option<impl Iterator<Item = ActorId> + '_> {
        let changes = &self.changes[..self.len];
        let at = changes.iter().rposition(|(drawn, _)| *drawn == epoch)?;
        Some(changes[at + 1..].iter().map(|(_, id)| *id))
    }
}

#[derive(Clone)]
struct BodyEntry {
    location: Location,
    orientation: u8,
    body: Shared<BodySpec>,
    cells: Option<BodyCells>,
}

impl BodyEntry {
    fn matches(&self, actor: &Actor) -> bool {
        self.location == actor.location
            && self.orientation == actor.orientation
            && self.body == actor.body
    }
}

#[derive(Clone, Default)]
struct Bodies {
    geometry: Option<GeometrySnapshot>,
    entries: crate::chunked_map::ChunkedMap<ActorId, Shared<BodyEntry>>,
    cells: Shared<RegionMap<Location, Occupants>>,
    dirty: BTreeSet<ActorId>,
}

impl Bodies {
    fn refresh(
        &mut self,
        actors: &crate::chunked_map::ChunkedMap<ActorId, Shared<Actor>>,
        world: &World,
    ) {
        let geometry = world.geometry_snapshot();
        if self.geometry.as_ref() != Some(&geometry) {
            *self = Self {
                geometry: Some(geometry),
                dirty: actors.keys().copied().collect(),
                ..Self::default()
            };
        }
        for id in std::mem::take(&mut self.dirty) {
            let actor = actors.get(&id);
            if actor
                .zip(self.entries.get(&id))
                .is_some_and(|(actor, entry)| entry.matches(actor))
            {
                continue;
            }
            if let Some(old) = self.entries.remove(&id) {
                for &(at, _) in old.cells.iter().flat_map(|cells| cells.iter()) {
                    let occupants = self.cells.get_mut(&at).expect("indexed body cell");
                    assert!(occupants.remove(&id).is_some(), "indexed body identity");
                    if occupants.is_empty() {
                        self.cells.remove(&at);
                    }
                }
            }
            if let Some(actor) = actor {
                let cells = crate::physics::resolve_body(
                    world,
                    actor.location,
                    actor.orientation,
                    &actor.body,
                );
                for &(at, frame) in cells.iter().flatten() {
                    if !self.cells.contains_key(&at) {
                        self.cells.insert(at, Shared::default());
                    }
                    self.cells
                        .get_mut(&at)
                        .expect("inserted body cell")
                        .insert(id, frame);
                }
                self.entries.insert(
                    id,
                    Shared::new(BodyEntry {
                        location: actor.location,
                        orientation: actor.orientation,
                        body: actor.body.clone(),
                        cells: cells.map(Shared::new),
                    }),
                );
            }
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct ActorStore {
    entries: crate::chunked_map::ChunkedMap<ActorId, Shared<Actor>>,
    regions: Members,
    held_owners: Members,
    timer_deadlines: Shared<BTreeSet<(u64, ActorId)>>,
    suspended_timers: Shared<BTreeSet<ActorId>>,
    contextual_recovery: Shared<BTreeSet<ActorId>>,
    active_falls: Shared<BTreeSet<ActorId>>,
    suspended_hunger: Shared<BTreeSet<ActorId>>,
    pending_searches: Shared<BTreeSet<ActorId>>,
    pending_relocations: Shared<BTreeSet<ActorId>>,
    /// Actors whose own state lets the relocation closure add regions.
    relocation_footprints: Shared<BTreeSet<ActorId>>,
    pending_aggravation: Shared<BTreeSet<ActorId>>,
    guised_owners: Shared<BTreeSet<ActorId>>,
    /// Actors carrying a hallucination clock. Their projections can change
    /// with time alone, without a new actor publication.
    hallucination_clocks: Shared<BTreeSet<ActorId>>,
    /// Actors with recorded preparation work.
    preparing: Shared<BTreeSet<ActorId>>,
    perception_revision: u64,
    visibility_epoch: u64,
    visibility_log: VisibilityLog,
    /// Each actor's own visibility revision, renewed exactly when its
    /// visibility inputs change (when it also renews `visibility_epoch`).
    /// Revisions are globally unique, so equal values on two branches mean
    /// the inputs were inherited unchanged.
    visibility_versions: crate::chunked_map::ChunkedMap<ActorId, u64>,
    bodies: CacheCell<Bodies>,
    mutations: MutationLedger<ActorId, ActorMutation>,
}

impl std::fmt::Debug for ActorStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActorStore")
            .field("entries", &self.entries)
            .finish()
    }
}

impl PartialEq for ActorStore {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}
impl Eq for ActorStore {}

impl Index<&ActorId> for ActorStore {
    type Output = Actor;

    fn index(&self, id: &ActorId) -> &Self::Output {
        self.get(id).expect("indexed actor")
    }
}

impl ActorStore {
    /// Actors whose records differ from `base`'s, in identity order.
    pub(crate) fn changed_actors(&self, base: &Self) -> Vec<ActorId> {
        self.entries.changed_keys(&base.entries)
    }
    /// Actors present here but not in `base`, and present in `base` but not
    /// here, in identity order. Compares only unshared chunks and records no
    /// read: against its own base, a transaction's answer is what it wrote.
    pub(crate) fn membership_changes(&self, base: &Self) -> (Vec<ActorId>, Vec<ActorId>) {
        self.entries.membership_changes(&base.entries)
    }
    /// The world-wide perception and visibility revisions.
    pub(crate) fn revisions(&self) -> (u64, u64) {
        (self.perception_revision, self.visibility_epoch)
    }
    pub(crate) fn mutation_cursor(&self) -> MutationCursor<ActorId, ActorMutation> {
        self.mutations.cursor()
    }
    pub(crate) fn mutation_stamp(&self, id: &ActorId) -> Option<MutationStamp> {
        self.read(id);
        self.mutations.stamp(id)
    }
    /// Record a read of `id`: the region it is in, or the region that would
    /// create it.
    #[inline]
    fn read(&self, id: &ActorId) {
        match self.entries.get(id) {
            Some(actor) => crate::read_set::region(actor.location.region),
            None => crate::read_set::absent(id.0),
        }
    }
    /// The publication whose content this actor's record still holds in
    /// every field but awareness: its latest publication, unless only
    /// awareness edits followed. Equal keys prove equal non-awareness
    /// content; see [`Actor::substance`].
    pub(crate) fn substance_stamp(&self, id: &ActorId) -> Option<MutationStamp> {
        self.read(id);
        let actor = self.entries.get(id)?;
        actor.substance.or_else(|| self.mutations.stamp(id))
    }
    /// Every present actor's publication stamp, in identity order.
    #[track_caller]
    pub(crate) fn mutation_stamp_table(
        &self,
    ) -> &crate::chunked_map::ChunkedMap<ActorId, MutationStamp> {
        crate::read_set::scan();
        self.mutations.stamp_table()
    }
    /// Names the latest actor publication; see the mutation ledger's head.
    pub(crate) fn publication_head(&self) -> Option<MutationStamp> {
        self.mutations.head()
    }
    pub(crate) fn changes_since(
        &self,
        cursor: &MutationCursor<ActorId, ActorMutation>,
    ) -> Option<BTreeMap<ActorId, ActorMutation>> {
        self.mutations.changes_since(cursor)
    }
    /// Which actors changed since `cursor`, sorted, without their changes.
    pub(crate) fn changed_since(
        &self,
        cursor: &MutationCursor<ActorId, ActorMutation>,
    ) -> Option<Vec<ActorId>> {
        self.mutations.keys_since(cursor)
    }
    pub(crate) fn certifies_since(&self, cursor: &MutationCursor<ActorId, ActorMutation>) -> bool {
        self.mutations.certifies_since(cursor)
    }

    pub(crate) fn shares_actor_payload(&self, other: &Self, id: ActorId) -> bool {
        self.entries
            .get(&id)
            .zip(other.entries.get(&id))
            .is_some_and(|(current, prior)| current.shares_storage(prior))
    }
    // Keep payload ownership private. Callers borrow Actors, not their COW
    // handles, so existing clone/read semantics remain independent of storage.
    pub fn get(&self, id: &ActorId) -> Option<&Actor> {
        let actor = self.entries.get(id).map(|actor| &**actor);
        match actor {
            Some(actor) => crate::read_set::region(actor.location.region),
            None => crate::read_set::absent(id.0),
        }
        actor
    }

    /// An actor without recording a read, for read-set bookkeeping itself.
    pub(crate) fn entries_get(&self, id: &ActorId) -> Option<&Actor> {
        self.entries.get(id).map(|actor| &**actor)
    }

    #[track_caller]
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&ActorId, &Actor)> + ExactSizeIterator {
        crate::read_set::scan();
        self.entries.iter().map(|(id, actor)| (id, &**actor))
    }

    /// Immutable COW source witnesses for checkpoint-local capture memoization.
    /// General actor readers keep using `iter`, without ownership handles.
    pub(crate) fn checkpoint_sources(&self) -> impl Iterator<Item = (&ActorId, &Shared<Actor>)> {
        self.entries.iter()
    }

    #[track_caller]
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Actor> + ExactSizeIterator {
        crate::read_set::scan();
        self.entries.values().map(|actor| &**actor)
    }

    #[track_caller]
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &ActorId> + ExactSizeIterator {
        crate::read_set::scan();
        self.entries.keys()
    }

    /// Every loaded actor's identity, in identity order, read as every
    /// loaded region.
    pub(crate) fn loaded_keys(
        &self,
        _: crate::read_set::Loaded,
    ) -> impl DoubleEndedIterator<Item = &ActorId> + ExactSizeIterator {
        self.entries.keys()
    }

    /// Every loaded actor, in identity order, read as every loaded region.
    pub(crate) fn loaded_values(
        &self,
        _: crate::read_set::Loaded,
    ) -> impl DoubleEndedIterator<Item = &Actor> + ExactSizeIterator {
        self.entries.values().map(|actor| &**actor)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains_key(&self, id: &ActorId) -> bool {
        self.read(id);
        self.entries.contains_key(id)
    }

    #[cfg(test)]
    pub fn from_entries(entries: BTreeMap<ActorId, Actor>) -> Self {
        Self::from_shared_entries(
            entries
                .into_iter()
                .map(|(id, actor)| (id, Shared::new(actor)))
                .collect(),
        )
    }

    /// Restore pooled payload ownership while rebuilding every identity-scoped
    /// derived index. A shared actor remains copy-on-write under mutation.
    pub(crate) fn from_shared_entries(entries: BTreeMap<ActorId, Shared<Actor>>) -> Self {
        let mut mutations = MutationLedger::default();
        let mut regions = Members::default();
        let mut held_owners = Members::default();
        let mut timer_deadlines = BTreeSet::new();
        let mut suspended_hunger = BTreeSet::new();
        let mut pending_searches = BTreeSet::new();
        let mut pending_relocations = BTreeSet::new();
        let mut relocation_footprints = BTreeSet::new();
        let mut pending_aggravation = BTreeSet::new();
        let mut guised_owners = BTreeSet::new();
        let mut hallucination_clocks = BTreeSet::new();
        let mut preparing = BTreeSet::new();
        for (&id, actor) in &entries {
            mutations.publish(
                id,
                ActorMutation {
                    before: None,
                    pins: true,
                },
                true,
            );
            add_member(&mut regions, actor.location.region, id);
            if actor.guise.appearance().is_some() {
                guised_owners.insert(id);
            }
            if actor.hallucination.is_some() {
                hallucination_clocks.insert(id);
            }
            if actor.pending.is_some() {
                preparing.insert(id);
            }
            if actor.awareness.pending() {
                pending_aggravation.insert(id);
            }
            if actor.periodic_relocations.pending() {
                pending_relocations.insert(id);
            }
            if crate::theft::relocation_footprint_possible(actor) {
                relocation_footprints.insert(id);
            }
            if hunger_suspended(actor) {
                suspended_hunger.insert(id);
            }
            if actor.search_clock.pending() {
                pending_searches.insert(id);
            }
            if actor.holds.has_links() {
                add_member(&mut held_owners, actor.location.region, id);
            }
            if let Some(interval) = next_timer(actor) {
                timer_deadlines.insert((interval, id));
            }
        }
        let contextual_recovery = entries
            .iter()
            .filter_map(|(&id, actor)| watches_recovery(actor).then_some(id))
            .collect();
        let active_falls = entries
            .iter()
            .filter_map(|(&id, actor)| actor.motion.active_fall.map(|_| id))
            .collect();
        let visibility_versions: crate::chunked_map::ChunkedMap<ActorId, u64> = entries
            .keys()
            .map(|&id| (id, fresh_perception_revision()))
            .collect();
        let visibility_epoch = fresh_perception_revision();
        Self {
            entries: entries.into(),
            regions,
            held_owners,
            timer_deadlines: Shared::new(timer_deadlines),
            suspended_timers: Shared::default(),
            contextual_recovery: Shared::new(contextual_recovery),
            active_falls: Shared::new(active_falls),
            suspended_hunger: Shared::new(suspended_hunger),
            pending_searches: Shared::new(pending_searches),
            pending_relocations: Shared::new(pending_relocations),
            relocation_footprints: Shared::new(relocation_footprints),
            pending_aggravation: Shared::new(pending_aggravation),
            guised_owners: Shared::new(guised_owners),
            hallucination_clocks: Shared::new(hallucination_clocks),
            preparing: Shared::new(preparing),
            perception_revision: fresh_perception_revision(),
            visibility_epoch,
            visibility_log: VisibilityLog::starting(visibility_epoch),
            visibility_versions,
            bodies: CacheCell::default(),
            mutations,
        }
    }

    #[cfg(test)]
    pub fn owned_actor_entries(&self) -> BTreeMap<ActorId, Actor> {
        self.iter()
            .map(|(id, actor)| (*id, actor.clone()))
            .collect()
    }

    #[track_caller]
    pub fn scheduled_timers(&self) -> impl Iterator<Item = (u64, ActorId)> + '_ {
        crate::read_set::scan();
        self.timer_deadlines
            .iter()
            .copied()
            .inspect(|_| crate::diagnostics::timer_candidate())
    }

    /// [`scheduled_timers`](Self::scheduled_timers), read as every loaded
    /// region.
    pub(crate) fn loaded_scheduled_timers(
        &self,
        _: crate::read_set::Loaded,
    ) -> impl Iterator<Item = (u64, ActorId)> + '_ {
        self.timer_deadlines
            .iter()
            .copied()
            .inspect(|_| crate::diagnostics::timer_candidate())
    }

    /// Derived pending owners, ordered like ordinary timer settlement. This is
    /// rebuilt from authoritative actor clocks, never serialized or polled by UI.
    /// Whether `id`'s baseline hunger is suspended now.
    pub(crate) fn hunger_suspended(&self, id: &ActorId) -> bool {
        self.get(id).is_some_and(hunger_suspended)
    }
    /// Actors whose baseline hunger is suspended, read as every loaded
    /// region.
    pub(crate) fn suspended_hunger(&self, _: crate::read_set::Loaded) -> &BTreeSet<ActorId> {
        &self.suspended_hunger
    }
    // The three pending queues below are drained before every commit (see
    // `drained`). Their members are only what the running transaction queued,
    // so iterating them reads no other transaction's writes: not a scan.
    pub(crate) fn pending_searches(&self) -> impl Iterator<Item = ActorId> + '_ {
        self.pending_searches.iter().copied()
    }

    pub(crate) fn pending_aggravation(&self) -> impl Iterator<Item = ActorId> + '_ {
        self.pending_aggravation.iter().copied()
    }

    pub(crate) fn pending_relocations(&self) -> impl Iterator<Item = ActorId> + '_ {
        self.pending_relocations.iter().copied()
    }

    /// Whether no aggravation trial, periodic search or periodic relocation
    /// is pending: true at every commit boundary.
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn drained(&self) -> bool {
        self.pending_aggravation.is_empty()
            && self.pending_searches.is_empty()
            && self.pending_relocations.is_empty()
    }

    /// Every actor whose relocation-closure contribution may be nonempty;
    /// every other actor's is empty whatever the rest of the game holds.
    #[track_caller]
    pub(crate) fn relocation_footprints(&self) -> impl Iterator<Item = ActorId> + '_ {
        crate::read_set::scan();
        self.relocation_footprints.iter().copied()
    }

    /// Lifecycle-derived index state; never changes the actor's raw clock.
    pub fn set_timer_active(&mut self, id: ActorId, active: bool) {
        let Some(actor) = self.entries.get(&id) else {
            return;
        };
        let deadline = next_timer(actor);
        if active {
            if self.suspended_timers.remove(&id) {
                if !self.contextual_recovery.is_empty() {
                    self.perception_revision = fresh_perception_revision();
                }
                if let Some(deadline) = deadline {
                    self.timer_deadlines.insert((deadline, id));
                }
            }
        } else if self.suspended_timers.insert(id) {
            if !self.contextual_recovery.is_empty() {
                self.perception_revision = fresh_perception_revision();
            }
            if let Some(deadline) = deadline {
                self.timer_deadlines.remove(&(deadline, id));
            }
        }
    }

    /// Actors whose recovery depends on context, in identity order. Reads
    /// the index, then each owner's region as it is yielded.
    pub fn contextual_recovery_owners(&self) -> impl Iterator<Item = ActorId> + '_ {
        self.owners(
            &self.contextual_recovery,
            crate::WorldState::ContextualRecoveryOwners,
        )
    }

    /// Whether any actor's recovery depends on context: a read of that index
    /// alone.
    pub(crate) fn has_contextual_recovery(&self) -> bool {
        crate::read_set::world(crate::WorldState::ContextualRecoveryOwners);
        !self.contextual_recovery.is_empty()
    }

    /// The members of an owner index: a read of the index as `key`, and of
    /// each owner's region as it is yielded, never of the regions of actors
    /// outside it.
    fn owners<'a>(
        &'a self,
        index: &'a BTreeSet<ActorId>,
        key: crate::WorldState,
    ) -> impl Iterator<Item = ActorId> + 'a {
        crate::read_set::world(key);
        index.iter().map(|id| {
            if let Some(actor) = self.entries.get(id) {
                crate::read_set::region(actor.location.region);
            }
            *id
        })
    }

    /// The owner indexes whose membership differs from `base`'s. Membership
    /// follows the actors it lists, whose regions are written too.
    pub(crate) fn changed_owner_indexes(&self, base: &Self) -> Vec<crate::WorldState> {
        let differs = |now: &Shared<BTreeSet<ActorId>>, then: &Shared<BTreeSet<ActorId>>| {
            !now.shares_storage(then) && **now != **then
        };
        [
            (
                crate::WorldState::ContextualRecoveryOwners,
                differs(&self.contextual_recovery, &base.contextual_recovery),
            ),
            (
                crate::WorldState::GuiseOwners,
                differs(&self.guised_owners, &base.guised_owners),
            ),
            (
                crate::WorldState::HallucinationClockOwners,
                differs(&self.hallucination_clocks, &base.hallucination_clocks),
            ),
            (
                crate::WorldState::PreparationOwners,
                differs(&self.preparing, &base.preparing),
            ),
        ]
        .into_iter()
        .filter_map(|(key, changed)| changed.then_some(key))
        .collect()
    }

    /// Derived lookup over only actors carrying one unsettled causal episode.
    #[track_caller]
    pub fn active_fall_owners(&self) -> impl Iterator<Item = ActorId> + '_ {
        crate::read_set::scan();
        self.active_falls.iter().copied()
    }

    /// [`active_fall_owners`](Self::active_fall_owners), read as every
    /// loaded region.
    pub(crate) fn loaded_active_fall_owners(
        &self,
        _: crate::read_set::Loaded,
    ) -> impl Iterator<Item = ActorId> + '_ {
        self.active_falls.iter().copied()
    }

    pub(crate) fn visibility_epoch(&self) -> u64 {
        self.visibility_epoch
    }

    /// Whose visibility inputs changed since `epoch`, when that is still
    /// known.
    pub(crate) fn visibility_changes_since(
        &self,
        epoch: u64,
    ) -> Option<impl Iterator<Item = ActorId> + '_> {
        self.visibility_log.since(epoch)
    }

    /// Whether any resolved body cell of `id` is in `cells`.
    pub(crate) fn occupies_any(
        &self,
        world: &World,
        id: ActorId,
        cells: &BTreeSet<Location>,
    ) -> bool {
        self.read(&id);
        let mut bodies = self.bodies.lock();
        bodies.refresh(&self.entries, world);
        bodies
            .entries
            .get(&id)
            .and_then(|entry| entry.cells.as_ref())
            .is_some_and(|body| body.iter().any(|(at, _)| cells.contains(at)))
    }

    /// One actor's visibility revision: unchanged exactly while its own
    /// visibility inputs are.
    pub(crate) fn visibility_version(&self, id: ActorId) -> Option<u64> {
        self.read(&id);
        self.visibility_versions.get(&id).copied()
    }

    pub fn perception_revision(&self) -> u64 {
        self.perception_revision
    }

    pub fn in_region(&self, region: RegionId) -> impl Iterator<Item = ActorId> + '_ {
        crate::read_set::region(region);
        self.regions
            .get(&region)
            .into_iter()
            .flat_map(|members| members.iter().copied())
    }

    /// Sparse source index excludes protection-only books.
    pub(crate) fn held_owners_in(&self, region: RegionId) -> impl Iterator<Item = ActorId> + '_ {
        crate::read_set::region(region);
        self.held_owners
            .get(&region)
            .into_iter()
            .flat_map(|owners| owners.iter().copied())
    }

    /// Includes every loaded actor's body, including corpses. Callers apply their
    /// existing life/freeze rules against authoritative entries after lookup.
    pub fn at(&self, world: &World, location: Location) -> Occupants {
        crate::read_set::region(location.region);
        let mut bodies = self.bodies.lock();
        bodies.refresh(&self.entries, world);
        bodies.cells.get(&location).cloned().unwrap_or_default()
    }

    /// Ordered identities and authored body-cell order. Query only visible
    /// regions, using the smaller of their occupied and visible cell sets.
    pub fn perceived(&self, world: &World, visible: &BTreeSet<Location>) -> PerceivedBodies {
        let mut last = None;
        for at in visible {
            if last != Some(at.region) {
                last = Some(at.region);
                crate::read_set::region(at.region);
            }
        }
        let mut bodies = self.bodies.lock();
        bodies.refresh(&self.entries, world);
        let mut ids = BTreeSet::new();
        let region_bound = |region, value| Location {
            region,
            position: Position {
                x: value,
                y: value,
                z: value,
            },
        };
        // Visit each visible region once, seeking past its cells rather than
        // stepping through every visible location.
        let mut next = visible.first().map(|at| at.region);
        while let Some(region) = next {
            let last = region_bound(region, i32::MAX);
            next = visible
                .range((std::ops::Bound::Excluded(last), std::ops::Bound::Unbounded))
                .next()
                .map(|at| at.region);
            let Some(occupied) = bodies.cells.region(region) else {
                continue;
            };
            let region_view = visible.range(region_bound(region, i32::MIN)..=last);
            if region_view.clone().take(occupied.len()).count() == occupied.len() {
                for (_, occupants) in occupied.iter().filter(|(at, _)| visible.contains(at)) {
                    ids.extend(occupants.keys().copied());
                }
            } else {
                for occupants in region_view.filter_map(|at| occupied.get(at)) {
                    ids.extend(occupants.keys().copied());
                }
            }
        }
        crate::diagnostics::actor_candidates(ids.len());
        ids.into_iter()
            .filter_map(|id| Some((id, bodies.entries.get(&id)?.cells.clone()?)))
            .collect()
    }

    /// Actors with recorded preparation work, in identity order: a read of
    /// that index, not of the owners' regions.
    pub(crate) fn preparation_owners(&self) -> impl Iterator<Item = ActorId> + '_ {
        crate::read_set::world(crate::WorldState::PreparationOwners);
        self.preparing.iter().copied()
    }

    /// Whether any actor wears a guise: a read of that index alone.
    pub(crate) fn has_guises(&self) -> bool {
        crate::read_set::world(crate::WorldState::GuiseOwners);
        !self.guised_owners.is_empty()
    }

    /// Actors wearing a guise, in identity order. Reads the index, then each
    /// owner's region as it is yielded.
    pub(crate) fn guise_owners(&self) -> impl Iterator<Item = ActorId> + '_ {
        self.owners(&self.guised_owners, crate::WorldState::GuiseOwners)
    }

    /// Actors carrying a hallucination clock, in identity order. Reads the
    /// index, then each owner's region as it is yielded.
    pub(crate) fn hallucination_clock_owners(&self) -> impl Iterator<Item = ActorId> + '_ {
        self.owners(
            &self.hallucination_clocks,
            crate::WorldState::HallucinationClockOwners,
        )
    }

    /// Detach only the handles a write of `id` touches: the chunk directory
    /// and `id`'s chunk. Payloads remain shared until an individual actor is
    /// edited or returned as an owned value.
    fn entries_for_write<'a>(
        entries: &'a mut crate::chunked_map::ChunkedMap<ActorId, Shared<Actor>>,
        id: &ActorId,
        inserting: bool,
    ) -> &'a mut crate::chunked_map::ChunkedMap<ActorId, Shared<Actor>> {
        let _diagnostic_span = crate::diagnostics::spans::span("actor_table_write");
        let copied = entries.copy_on_write_entries(id, inserting);
        if copied > 0 {
            crate::diagnostics::actor_table_entries_copy(copied);
        }
        entries
    }

    fn actor_for_write(actor: &mut Shared<Actor>) -> &mut Actor {
        let _diagnostic_span = crate::diagnostics::spans::span("actor_payload_write");
        let shared = actor.is_shared();
        let before = std::ptr::from_ref(&**actor);
        let actor = &mut **actor;
        if shared && std::ptr::from_ref(actor) != before {
            crate::diagnostics::actor_table_copy(1);
        }
        actor
    }

    fn owned_actor(actor: Shared<Actor>) -> Actor {
        let _diagnostic_span = crate::diagnostics::spans::span("actor_payload_return");
        if actor.is_shared() {
            crate::diagnostics::actor_table_copy(1);
        }
        actor.into_inner()
    }

    pub fn insert(&mut self, id: ActorId, mut actor: Actor) -> Option<Actor> {
        // An inserted copy may differ from the publication its key names.
        *actor.substance = None;
        update_pending_search(
            &mut self.guised_owners,
            id,
            actor.guise.appearance().is_some(),
        );
        update_pending_search(&mut self.preparing, id, actor.pending.is_some());
        update_pending_search(
            &mut self.hallucination_clocks,
            id,
            actor.hallucination.is_some(),
        );
        update_pending_search(&mut self.suspended_hunger, id, hunger_suspended(&actor));
        update_pending_search(&mut self.pending_searches, id, actor.search_clock.pending());
        update_pending_search(&mut self.pending_aggravation, id, actor.awareness.pending());
        update_pending_search(
            &mut self.pending_relocations,
            id,
            actor.periodic_relocations.pending(),
        );
        update_pending_search(
            &mut self.relocation_footprints,
            id,
            crate::theft::relocation_footprint_possible(&actor),
        );
        let visibility_changed = self
            .entries
            .get(&id)
            .is_none_or(|old| VisibilityInputs::capture(old) != VisibilityInputs::capture(&actor));
        if visibility_changed {
            self.visibility_epoch = fresh_perception_revision();
            self.visibility_log.push(self.visibility_epoch, id);
            self.visibility_versions
                .insert(id, fresh_perception_revision());
        }
        let changed = if self.contextual_recovery.is_empty() {
            // No retained witness can remain valid when the first owner arrives.
            // Ordinary no-owner mutations allocate no faction/body snapshot.
            watches_recovery(&actor)
        } else {
            self.entries
                .get(&id)
                .is_none_or(|old| !PerceptionInputs::capture(old).matches(&actor))
        };
        if changed {
            self.perception_revision = fresh_perception_revision();
        }
        if watches_recovery(&actor) {
            self.contextual_recovery.insert(id);
        } else {
            self.contextual_recovery.remove(&id);
        }
        if actor.motion.active_fall.is_some() {
            self.active_falls.insert(id);
        } else {
            self.active_falls.remove(&id);
        }
        let region = actor.location.region;
        let deadline = (!self.suspended_timers.contains(&id))
            .then(|| next_timer(&actor))
            .flatten();
        let held = actor.holds.has_links();
        let pins_after = PinInputs::capture(&actor);
        let old = Self::entries_for_write(&mut self.entries, &id, true)
            .insert(id, Shared::new(actor))
            .map(Self::owned_actor);
        if let Some(old) = &old {
            if let Some(interval) = next_timer(old) {
                self.timer_deadlines.remove(&(interval, id));
            }
            remove_member(&mut self.regions, old.location.region, id);
            if old.holds.has_links() {
                remove_member(&mut self.held_owners, old.location.region, id);
            }
        }
        if let Some(interval) = deadline {
            self.timer_deadlines.insert((interval, id));
        }
        add_member(&mut self.regions, region, id);
        if held {
            add_member(&mut self.held_owners, region, id);
        }
        self.bodies.get_mut().dirty.insert(id);
        let before = old.as_ref().map(BodyPlacement::of);
        let pins = old
            .as_ref()
            .is_none_or(|old| PinInputs::capture(old) != pins_after);
        self.mutations
            .publish(id, ActorMutation { before, pins }, true);
        old
    }

    /// Whether `id` owns a relocation footprint, which pins regions.
    pub(crate) fn has_relocation_footprint(&self, id: &ActorId) -> bool {
        self.relocation_footprints.contains(id)
    }

    /// Record `id` as changed without changing its record, for state kept
    /// beside it that passes read with it, such as AI control.
    pub(crate) fn touch(&mut self, id: ActorId) {
        if let Some(actor) = self.entries.get(&id) {
            let before = Some(BodyPlacement::of(actor));
            let pins = false;
            self.mutations
                .publish(id, ActorMutation { before, pins }, true);
        }
    }

    pub fn remove(&mut self, id: &ActorId) -> Option<Actor> {
        let old =
            Self::owned_actor(Self::entries_for_write(&mut self.entries, id, false).remove(id)?);
        self.visibility_epoch = fresh_perception_revision();
        self.visibility_log.push(self.visibility_epoch, *id);
        self.visibility_versions.remove(id);
        if !self.contextual_recovery.is_empty() {
            self.perception_revision = fresh_perception_revision();
        }
        self.suspended_timers.remove(id);
        self.contextual_recovery.remove(id);
        self.active_falls.remove(id);
        self.suspended_hunger.remove(id);
        self.pending_searches.remove(id);
        self.pending_relocations.remove(id);
        self.relocation_footprints.remove(id);
        self.pending_aggravation.remove(id);
        self.guised_owners.remove(id);
        self.hallucination_clocks.remove(id);
        self.preparing.remove(id);
        if let Some(interval) = next_timer(&old) {
            self.timer_deadlines.remove(&(interval, *id));
        }
        remove_member(&mut self.regions, old.location.region, *id);
        if old.holds.has_links() {
            remove_member(&mut self.held_owners, old.location.region, *id);
        }
        self.bodies.get_mut().dirty.insert(*id);
        let before = Some(BodyPlacement::of(&old));
        let pins = true;
        self.mutations
            .publish(*id, ActorMutation { before, pins }, false);
        Some(old)
    }

    pub fn extend(&mut self, entries: impl IntoIterator<Item = (ActorId, Actor)>) {
        for (id, actor) in entries {
            self.insert(id, actor);
        }
    }

    /// Edit only `id`'s awareness. The publication keeps its substance key.
    pub(crate) fn awareness_mut(&mut self, id: &ActorId) -> Option<AwarenessEdit<'_>> {
        let mut edit = self.get_mut(id)?;
        edit.awareness_only = true;
        Some(AwarenessEdit(edit))
    }

    pub fn get_mut(&mut self, id: &ActorId) -> Option<ActorEdit<'_>> {
        self.read(id);
        let actor = Self::actor_for_write(
            Self::entries_for_write(&mut self.entries, id, false).get_mut(id)?,
        );
        let timer_active = !self.suspended_timers.contains(id);
        let before_deadline = timer_active.then(|| next_timer(actor)).flatten();
        self.bodies.get_mut().dirty.insert(*id);
        Some(ActorEdit {
            awareness_only: false,
            mutations: &mut self.mutations,
            id: *id,
            before: actor.location.region,
            before_held: actor.holds.has_links(),
            before_deadline,
            before_visibility: VisibilityInputs::capture(actor),
            before_pins: PinInputs::capture(actor),
            visibility_epoch: &mut self.visibility_epoch,
            visibility_log: &mut self.visibility_log,
            visibility_versions: &mut self.visibility_versions,
            before_perception: (!self.contextual_recovery.is_empty())
                .then(|| PerceptionInputs::capture(actor)),
            perception_revision: &mut self.perception_revision,
            timer_active,
            actor,
            regions: &mut self.regions,
            held_owners: &mut self.held_owners,
            timer_deadlines: &mut self.timer_deadlines,
            contextual_recovery: &mut self.contextual_recovery,
            active_falls: &mut self.active_falls,
            suspended_hunger: &mut self.suspended_hunger,
            pending_searches: &mut self.pending_searches,
            pending_relocations: &mut self.pending_relocations,
            relocation_footprints: &mut self.relocation_footprints,
            pending_aggravation: &mut self.pending_aggravation,
            guised_owners: &mut self.guised_owners,
            hallucination_clocks: &mut self.hallucination_clocks,
            preparing: &mut self.preparing,
        })
    }
}

pub(crate) struct ActorEdit<'a> {
    /// Set only by [`AwarenessEdit`], which exposes nothing but awareness.
    awareness_only: bool,
    mutations: &'a mut MutationLedger<ActorId, ActorMutation>,
    id: ActorId,
    before: RegionId,
    before_held: bool,
    before_deadline: Option<u64>,
    before_visibility: VisibilityInputs,
    before_pins: PinInputs,
    visibility_epoch: &'a mut u64,
    visibility_log: &'a mut VisibilityLog,
    visibility_versions: &'a mut crate::chunked_map::ChunkedMap<ActorId, u64>,
    before_perception: Option<PerceptionInputs>,
    perception_revision: &'a mut u64,
    timer_active: bool,
    actor: &'a mut Actor,
    regions: &'a mut Members,
    held_owners: &'a mut Members,
    timer_deadlines: &'a mut Shared<BTreeSet<(u64, ActorId)>>,
    contextual_recovery: &'a mut Shared<BTreeSet<ActorId>>,
    active_falls: &'a mut Shared<BTreeSet<ActorId>>,
    suspended_hunger: &'a mut Shared<BTreeSet<ActorId>>,
    pending_searches: &'a mut Shared<BTreeSet<ActorId>>,
    pending_relocations: &'a mut Shared<BTreeSet<ActorId>>,
    relocation_footprints: &'a mut Shared<BTreeSet<ActorId>>,
    pending_aggravation: &'a mut Shared<BTreeSet<ActorId>>,
    guised_owners: &'a mut Shared<BTreeSet<ActorId>>,
    hallucination_clocks: &'a mut Shared<BTreeSet<ActorId>>,
    preparing: &'a mut Shared<BTreeSet<ActorId>>,
}
/// An actor publication that can change only awareness. See
/// [`ActorStore::awareness_mut`].
pub(crate) struct AwarenessEdit<'a>(ActorEdit<'a>);
impl Deref for AwarenessEdit<'_> {
    type Target = crate::awareness::Awareness;
    fn deref(&self) -> &Self::Target {
        &self.0.actor.awareness
    }
}
impl DerefMut for AwarenessEdit<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0.actor.awareness
    }
}

impl Deref for ActorEdit<'_> {
    type Target = Actor;
    fn deref(&self) -> &Self::Target {
        self.actor
    }
}
impl DerefMut for ActorEdit<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.actor
    }
}
impl Drop for ActorEdit<'_> {
    fn drop(&mut self) {
        update_pending_search(self.suspended_hunger, self.id, hunger_suspended(self.actor));
        update_pending_search(
            self.guised_owners,
            self.id,
            self.actor.guise.appearance().is_some(),
        );
        update_pending_search(
            self.hallucination_clocks,
            self.id,
            self.actor.hallucination.is_some(),
        );
        update_pending_search(self.preparing, self.id, self.actor.pending.is_some());
        update_pending_search(
            self.pending_searches,
            self.id,
            self.actor.search_clock.pending(),
        );
        update_pending_search(
            self.pending_aggravation,
            self.id,
            self.actor.awareness.pending(),
        );
        update_pending_search(
            self.pending_relocations,
            self.id,
            self.actor.periodic_relocations.pending(),
        );
        update_pending_search(
            self.relocation_footprints,
            self.id,
            crate::theft::relocation_footprint_possible(self.actor),
        );
        let visibility_changed = self.before_visibility != VisibilityInputs::capture(self.actor);
        if visibility_changed {
            *self.visibility_epoch = fresh_perception_revision();
            self.visibility_log.push(*self.visibility_epoch, self.id);
            self.visibility_versions
                .insert(self.id, fresh_perception_revision());
        }
        let before = Some(BodyPlacement {
            location: self.before_visibility.location,
            orientation: self.before_visibility.orientation,
            body: self.before_visibility.body.clone(),
        });
        let pins = !self.awareness_only && self.before_pins != PinInputs::capture(self.actor);
        let previous = self.mutations.stamp(&self.id);
        self.mutations
            .publish(self.id, ActorMutation { before, pins }, true);
        if !self.awareness_only {
            *self.actor.substance = None;
        } else if self.actor.substance.is_none() {
            *self.actor.substance = previous;
        }
        let changed = self.before_perception.as_ref().map_or_else(
            || watches_recovery(self.actor),
            |before| !before.matches(self.actor),
        );
        if changed {
            *self.perception_revision = fresh_perception_revision();
        }
        if watches_recovery(self.actor) {
            self.contextual_recovery.insert(self.id);
        } else {
            self.contextual_recovery.remove(&self.id);
        }
        if self.actor.motion.active_fall.is_some() {
            self.active_falls.insert(self.id);
        } else {
            self.active_falls.remove(&self.id);
        }
        let deadline = self.timer_active.then(|| next_timer(self.actor)).flatten();
        if self.before_deadline != deadline {
            if let Some(interval) = self.before_deadline {
                self.timer_deadlines.remove(&(interval, self.id));
            }
            if let Some(interval) = deadline {
                self.timer_deadlines.insert((interval, self.id));
            }
        }
        let held = self.actor.holds.has_links();
        if self.before != self.actor.location.region || self.before_held != held {
            if self.before_held {
                remove_member(self.held_owners, self.before, self.id);
            }
            if held {
                add_member(self.held_owners, self.actor.location.region, self.id);
            }
        }
        if self.before != self.actor.location.region {
            remove_member(self.regions, self.before, self.id);
            add_member(self.regions, self.actor.location.region, self.id);
        }
    }
}

fn update_pending_search(index: &mut Shared<BTreeSet<ActorId>>, id: ActorId, pending: bool) {
    if pending != index.contains(&id) {
        if pending {
            index.insert(id);
        } else {
            index.remove(&id);
        }
    }
}

fn hunger_suspended(actor: &Actor) -> bool {
    actor
        .combat
        .as_ref()
        .is_some_and(|c| c.creature().baseline_hunger_suspended)
}

fn watches_recovery(actor: &Actor) -> bool {
    actor.alive()
        && actor
            .combat
            .as_ref()
            .is_some_and(|combat| combat.creature().derived().contextual_health_recovery())
}

#[cfg(test)]
fn needs_time(actor: &Actor) -> bool {
    next_timer(actor).is_some()
}

fn next_timer(actor: &Actor) -> Option<u64> {
    let creature = actor
        .combat
        .as_ref()
        .map(|combat| combat.creature())
        .and_then(|creature| creature.next_change_in())
        .and_then(|interval| actor.active_since.checked_add(interval));
    creature
        .into_iter()
        .chain(
            actor
                .natural_rest
                .filter(|_| actor.alive())
                .and_then(|rest| actor.active_since.checked_add(rest.phase.next_wake()?)),
        )
        .chain(
            crate::hallucination_clock::next_in(actor)
                .and_then(|interval| actor.active_since.checked_add(interval)),
        )
        .chain(
            actor
                .awareness
                .next_in(actor)
                .and_then(|interval| actor.active_since.checked_add(interval)),
        )
        .chain(
            actor
                .search_clock
                .next_in(actor)
                .and_then(|interval| actor.active_since.checked_add(interval)),
        )
        .chain(
            actor
                .periodic_relocations
                .next_in(actor.alive())
                .and_then(|interval| actor.active_since.checked_add(interval)),
        )
        .chain(
            actor
                .holds
                .next_change_in()
                .and_then(|interval| actor.active_since.checked_add(interval)),
        )
        .chain(
            actor
                .engagement_deadline()
                .filter(|deadline| *deadline > actor.active_since),
        )
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Game;
    use std::num::NonZeroU64;
    use tor_world::{Direction, Extent, Passage, Position, Region};

    fn timed_ids(actors: &ActorStore) -> Vec<ActorId> {
        let mut ids: Vec<_> = actors.scheduled_timers().map(|(_, id)| id).collect();
        ids.sort();
        ids
    }

    fn at(region: u64, x: i32) -> Location {
        Location {
            region: RegionId(region),
            position: Position { x, y: 1, z: 0 },
        }
    }

    fn game() -> Game {
        let mut world = World::new(vec![], vec![]).unwrap();
        for region in [1, 2] {
            world
                .add_region(Region {
                    id: RegionId(region),
                    name: format!("room-{region}"),
                    bounds: Extent::new(16, 16, 2).unwrap(),
                })
                .unwrap();
        }
        let mut game = Game::new(
            world,
            42,
            crate::creatures::Content::new(crate::test_support::test_ruleset(), Default::default())
                .unwrap(),
        );
        game.spawn_actor(at(1, 15), NonZeroU64::new(100).unwrap())
            .unwrap();
        game
    }

    #[test]
    fn hallucination_clock_owners_follow_every_write_and_restore() {
        let mut game = game();
        let first = ActorId(1);
        let second = game
            .spawn_actor(at(2, 4), NonZeroU64::new(100).unwrap())
            .unwrap();
        let owners = |actors: &ActorStore| actors.hallucination_clock_owners().collect::<Vec<_>>();
        let clock =
            crate::hallucination_clock::HallucinationCadence::new(1, NonZeroU64::new(3).unwrap());
        assert_eq!(owners(&game.actors), []);
        // An edit gains and loses the clock.
        game.actors.get_mut(&second).unwrap().hallucination = Some(clock.clone());
        assert_eq!(owners(&game.actors), [second]);
        let mut cleared = game.actors.clone();
        cleared.get_mut(&second).unwrap().hallucination = None;
        assert_eq!(owners(&cleared), []);
        assert_eq!(
            owners(&game.actors),
            [second],
            "clones keep their own index"
        );
        // Insertion replaces the previous payload's membership.
        let mut actor = game.actors[&first].clone();
        actor.hallucination = Some(clock.clone());
        game.actors.insert(first, actor);
        assert_eq!(owners(&game.actors), [first, second]);
        let mut actor = game.actors[&first].clone();
        actor.hallucination = None;
        game.actors.insert(first, actor);
        assert_eq!(owners(&game.actors), [second]);
        // Restore rebuilds the index from payloads.
        let entries = game
            .actors
            .checkpoint_sources()
            .map(|(id, actor)| (*id, actor.clone()))
            .collect();
        assert_eq!(owners(&ActorStore::from_shared_entries(entries)), [second]);
        game.actors.remove(&second);
        assert_eq!(owners(&game.actors), []);
    }

    #[test]
    fn mutation_history_keeps_where_each_changed_body_stood_first() {
        let mut game = game();
        let (stays, moves, leaves, replaced) = (ActorId(1), ActorId(2), ActorId(3), ActorId(4));
        for (id, x) in [(moves, 4), (leaves, 6), (replaced, 10)] {
            assert_eq!(
                game.spawn_actor(at(2, x), NonZeroU64::new(100).unwrap())
                    .unwrap(),
                id
            );
        }
        let cursor = game.actors.mutation_cursor();
        // Two edits: the interval starts where the first one found the body.
        game.actors.get_mut(&moves).unwrap().location = at(2, 8);
        game.actors.get_mut(&moves).unwrap().location = at(1, 8);
        game.actors.remove(&leaves);
        let mut replacement = game.actors[&replaced].clone();
        replacement.location = at(1, 12);
        game.actors.insert(replaced, replacement);
        let arrives = game
            .spawn_actor(at(1, 10), NonZeroU64::new(100).unwrap())
            .unwrap();
        let changes = game.actors.changes_since(&cursor).unwrap();
        let before = |id: ActorId| {
            changes[&id]
                .before
                .as_ref()
                .map(|placement| placement.location)
        };
        assert!(!changes.contains_key(&stays));
        assert_eq!(before(moves), Some(at(2, 4)));
        assert_eq!(before(leaves), Some(at(2, 6)));
        assert_eq!(before(replaced), Some(at(2, 10)));
        assert_eq!(before(arrives), None, "it did not exist at the cursor");
    }

    #[test]
    fn shared_actor_edit_copies_only_touched_payload_and_retains_snapshot() {
        let mut game = game();
        let first = ActorId(1);
        let second = game
            .spawn_actor(at(2, 4), NonZeroU64::new(100).unwrap())
            .unwrap();
        let third = game
            .spawn_actor(at(2, 8), NonZeroU64::new(100).unwrap())
            .unwrap();
        let original = game.actors;
        let mut candidate = original.clone();
        assert_eq!(candidate, original);
        let before_entries = crate::diagnostics::work_counts().actor_table_entries_copied;
        let before = crate::diagnostics::work_counts().actor_table_copies;
        candidate.get_mut(&first).unwrap().ready_at = 7;
        assert_eq!(original[&first].ready_at, 0);
        assert_eq!(candidate[&first].ready_at, 7);
        assert_eq!(
            crate::diagnostics::work_counts().actor_table_copies - before,
            1,
            "editing one shared actor must not clone unrelated actor payloads"
        );
        assert!(std::ptr::eq(
            candidate.get(&second).unwrap(),
            original.get(&second).unwrap()
        ));
        assert!(std::ptr::eq(
            candidate.get(&third).unwrap(),
            original.get(&third).unwrap()
        ));
        candidate.get_mut(&first).unwrap().ready_at = 8;
        assert_eq!(
            crate::diagnostics::work_counts().actor_table_copies - before,
            1
        );
        candidate.get_mut(&second).unwrap().ready_at = 9;
        assert_eq!(
            crate::diagnostics::work_counts().actor_table_copies - before,
            2
        );
        assert_eq!(original[&second].ready_at, 0);
        assert!(std::ptr::eq(
            candidate.get(&third).unwrap(),
            original.get(&third).unwrap()
        ));
        assert_eq!(
            candidate.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            vec![first, second, third]
        );
        assert_eq!(
            crate::diagnostics::work_counts().actor_table_entries_copied - before_entries,
            1 + 3,
            "the first edit copies the one-chunk directory and the chunk's three handles; \
             later edits of the now unique chunk copy nothing"
        );
        drop(candidate);
        assert_eq!(original[&first].ready_at, 0);
        assert_eq!(original[&second].ready_at, 0);
    }

    #[test]
    fn actor_table_copy_counter_includes_shared_insert_and_replacement() {
        let mut game = game();
        let first = ActorId(1);
        let second = game
            .spawn_actor(at(2, 4), NonZeroU64::new(100).unwrap())
            .unwrap();
        let original = game.actors;
        for id in [first, ActorId(3)] {
            let mut candidate = original.clone();
            let mut replacement = original[&first].clone();
            replacement.ready_at += 1;
            let before = crate::diagnostics::work_counts().actor_table_copies;
            let old = candidate.insert(id, replacement.clone());
            assert_eq!(
                old.as_ref().map(|actor| actor.ready_at),
                (id == first).then_some(0)
            );
            assert_eq!(
                crate::diagnostics::work_counts().actor_table_copies - before,
                usize::from(id == first),
                "only returning a shared replaced payload requires an Actor copy"
            );
            assert!(std::ptr::eq(
                candidate.get(&second).unwrap(),
                original.get(&second).unwrap()
            ));
            assert!(!candidate.entries.shares_storage(&original.entries));
            assert_eq!(original.len(), 2);
            assert_eq!(original[&first].ready_at, 0);
            assert!(original.contains_key(&second));
            candidate.insert(id, replacement);
            candidate.get_mut(&first).unwrap().ready_at += 1;
            assert_eq!(
                crate::diagnostics::work_counts().actor_table_copies - before,
                1,
                "only the original first actor is copied, by replacement or its first edit"
            );
        }
    }

    #[test]
    fn actor_table_copy_counter_includes_shared_remove_and_edit() {
        let mut game = game();
        let first = ActorId(1);
        let second = game
            .spawn_actor(at(2, 4), NonZeroU64::new(100).unwrap())
            .unwrap();
        let original = game.actors;
        for remove in [true, false] {
            let mut candidate = original.clone();
            let before = crate::diagnostics::work_counts().actor_table_copies;
            if remove {
                let old = candidate.remove(&second).unwrap();
                assert_eq!(old.ready_at, 0);
            } else {
                candidate.get_mut(&second).unwrap().ready_at += 1;
            }
            assert_eq!(
                crate::diagnostics::work_counts().actor_table_copies - before,
                1,
                "removing or editing copies only the selected shared payload"
            );
            assert!(!candidate.entries.shares_storage(&original.entries));
            assert_eq!(original.len(), 2);
            assert_eq!(original[&second].ready_at, 0);
            candidate.get_mut(&first).unwrap().ready_at += 1;
            candidate.remove(&second);
            assert_eq!(
                crate::diagnostics::work_counts().actor_table_copies - before,
                2,
                "each touched original payload is copied once; unique removal adds no copy"
            );
        }
    }

    #[test]
    fn actor_table_copy_counter_excludes_weak_only_disassociation() {
        let mut actors = game().actors;
        let id = ActorId(1);
        let identity = actors.entries.chunk_of(&id).unwrap().weak_identity();
        assert!(identity.matches(actors.entries.chunk_of(&id).unwrap()));
        assert!(!actors.entries.chunk_of(&id).unwrap().is_shared());
        let before = crate::diagnostics::work_counts().actor_table_copies;
        actors.get_mut(&id).unwrap().ready_at += 1;
        assert!(!identity.matches(actors.entries.chunk_of(&id).unwrap()));
        assert_eq!(
            crate::diagnostics::work_counts().actor_table_copies,
            before,
            "Arc weak identity disassociation moves ownership without cloning actors"
        );
    }

    #[test]
    fn actor_payload_weak_only_disassociation_does_not_copy() {
        let mut actors = game().actors;
        let id = ActorId(1);
        let identity = actors.entries[&id].weak_identity();
        assert!(identity.matches(&actors.entries[&id]));
        assert!(!actors.entries[&id].is_shared());
        let before = crate::diagnostics::work_counts().actor_table_copies;
        actors.get_mut(&id).unwrap().ready_at = 9;
        assert!(!identity.matches(&actors.entries[&id]));
        assert_eq!(actors[&id].ready_at, 9);
        assert_eq!(crate::diagnostics::work_counts().actor_table_copies, before);
    }

    #[test]
    fn unique_actor_replacement_and_removal_return_owned_values_without_copy() {
        let mut actors = game().actors;
        let id = ActorId(1);
        let mut replacement = actors[&id].clone();
        replacement.ready_at = 13;
        let before = crate::diagnostics::work_counts().actor_table_copies;
        let mut old = actors.insert(id, replacement).unwrap();
        assert_eq!(old.ready_at, 0);
        old.ready_at = 21;
        assert_eq!(actors[&id].ready_at, 13);
        let removed = actors.remove(&id).unwrap();
        assert_eq!(removed.ready_at, 13);
        assert_eq!(old.ready_at, 21);
        assert!(actors.is_empty());
        assert_eq!(crate::diagnostics::work_counts().actor_table_copies, before);
    }

    #[test]
    fn visibility_log_names_changes_since_an_epoch_of_its_own_past() {
        let mut actors = game().actors;
        let (one, two) = (ActorId(1), ActorId(2));
        let since = |actors: &ActorStore, epoch| {
            actors
                .visibility_changes_since(epoch)
                .map(|changes| changes.collect::<Vec<_>>())
        };
        let start = actors.visibility_epoch();
        assert_eq!(since(&actors, start), Some(vec![]));
        actors.get_mut(&one).unwrap().ready_at += 1;
        assert_eq!(since(&actors, start), Some(vec![]), "not a visible change");
        let mut branch = actors.clone();
        actors.get_mut(&one).unwrap().orientation = 1;
        let moved = actors.visibility_epoch();
        let mut other = actors[&one].clone();
        other.location.position.x += 1;
        actors.insert(two, other);
        actors.remove(&one).unwrap();
        assert_eq!(since(&actors, start), Some(vec![one, two, one]));
        assert_eq!(since(&actors, moved), Some(vec![two, one]));
        branch.get_mut(&one).unwrap().orientation = 1;
        assert_eq!(since(&branch, start), Some(vec![one]));
        assert_eq!(since(&branch, moved), None, "another branch's epoch");
        for turn in 0..VisibilityLog::KEPT {
            actors.get_mut(&two).unwrap().orientation = (turn % 2) as u8 + 1;
        }
        assert_eq!(since(&actors, moved), None, "too long ago");
        let latest = actors.visibility_epoch();
        assert_eq!(since(&actors, latest), Some(vec![]));
    }

    #[test]
    fn pending_search_index_follows_actor_publication_edit_clone_rebuild_and_removal() {
        let mut game = game();
        let id = ActorId(1);
        let check = crate::discovery::FrozenDiscoveryCheck { bonus: 0, edge: 0 };
        assert!(game.actors.pending_searches().next().is_none());
        game.actors
            .get_mut(&id)
            .unwrap()
            .search_clock
            .advance(100, check)
            .unwrap();
        assert_eq!(game.actors.pending_searches().collect::<Vec<_>>(), vec![id]);
        let mut branch = game.actors.clone();
        assert!(branch
            .get_mut(&id)
            .unwrap()
            .search_clock
            .take_pending()
            .is_some());
        assert!(branch.pending_searches().next().is_none());
        assert_eq!(game.actors.pending_searches().collect::<Vec<_>>(), vec![id]);
        let rebuilt = ActorStore::from_entries(game.actors.owned_actor_entries());
        assert_eq!(rebuilt.pending_searches().collect::<Vec<_>>(), vec![id]);
        game.actors.insert(id, branch[&id].clone());
        assert!(game.actors.pending_searches().next().is_none());
        game.actors.insert(id, rebuilt[&id].clone());
        assert_eq!(game.actors.pending_searches().collect::<Vec<_>>(), vec![id]);
        game.actors.remove(&id).unwrap();
        assert!(game.actors.pending_searches().next().is_none());
    }

    #[test]
    fn mutation_publication_is_immediate_branch_local_and_not_actor_authority() {
        let mut store = game().actors;
        let id = ActorId(1);
        let original = store.clone();
        let cursor = store.mutation_cursor();
        let stamp = store.mutation_stamp(&id).expect("initial publication");
        let epoch = store.visibility_epoch();
        let copies = crate::diagnostics::work_counts().actor_table_copies;
        store.get_mut(&id).unwrap().ready_at += 1;
        assert_ne!(store.mutation_stamp(&id), Some(stamp));
        assert_eq!(original.mutation_stamp(&id), Some(stamp));
        assert_eq!(store.visibility_epoch(), epoch);
        assert_eq!(
            crate::diagnostics::work_counts().actor_table_copies - copies,
            1
        );
        let changes = store.changes_since(&cursor).unwrap();
        assert_eq!(changes.len(), 1);
        assert!(changes.contains_key(&id));
        // A second publication inside the same action is immediately visible.
        let middle = store.mutation_cursor();
        let middle_stamp = store.mutation_stamp(&id);
        store.get_mut(&id).unwrap().location = at(2, 5);
        assert_ne!(store.mutation_stamp(&id), middle_stamp);
        assert!(store.changes_since(&middle).unwrap().contains_key(&id));
        assert_eq!(
            crate::diagnostics::work_counts().actor_table_copies - copies,
            1,
            "mutation evidence must not retain an Actor payload"
        );
        store.get_mut(&id).unwrap().location = original[&id].location;
        store.get_mut(&id).unwrap().ready_at = original[&id].ready_at;
        assert_eq!(store, original, "publication identities are not game state");
        let changes = store.changes_since(&cursor).unwrap();
        assert!(
            changes.contains_key(&id),
            "ABA must retain the touched identity"
        );
        assert_ne!(store.mutation_stamp(&id), Some(stamp));
        assert!(store.certifies_since(&cursor));
        assert!(!original.certifies_since(&middle));
        let before_touch = store.mutation_stamp(&id);
        drop(store.get_mut(&id).unwrap());
        assert_ne!(
            store.mutation_stamp(&id),
            before_touch,
            "even conservative payload touches publish"
        );
        assert_eq!(store, original);
    }

    #[test]
    fn mutation_removal_reinsertion_and_reconstruction_do_not_reuse_stamps() {
        let mut store = game().actors;
        let id = ActorId(1);
        let cursor = store.mutation_cursor();
        let stamp = store.mutation_stamp(&id);
        let removed = store.remove(&id).unwrap();
        assert_eq!(store.mutation_stamp(&id), None);
        assert!(store.changes_since(&cursor).unwrap().contains_key(&id));
        store.insert(id, removed);
        assert_ne!(store.mutation_stamp(&id), stamp);
        let delta = store.changes_since(&cursor).unwrap();
        assert!(delta.contains_key(&id));
        let restored = ActorStore::from_entries(store.owned_actor_entries());
        assert_eq!(restored, store);
        assert!(restored.mutation_stamp(&id).is_some());
        assert!(!restored.certifies_since(&cursor));
        assert!(restored.changes_since(&cursor).is_none());
    }

    fn assert_reference(game: &Game) {
        let mut deadlines: Vec<_> = game
            .actors
            .iter()
            .filter_map(|(&id, actor)| {
                let interval = actor.combat.as_ref()?.creature().next_change_in()?;
                Some((actor.active_since.checked_add(interval)?, id))
            })
            .collect();
        deadlines.sort();
        assert_eq!(
            game.actors.scheduled_timers().collect::<Vec<_>>(),
            deadlines
        );
        let timed: Vec<_> = game
            .actors
            .iter()
            .filter_map(|(&id, actor)| needs_time(actor).then_some(id))
            .collect();
        assert_eq!(timed_ids(&game.actors), timed);
        for region in [1, 2] {
            let members: Vec<_> = game
                .actors
                .iter()
                .filter(|(_, a)| a.location.region == RegionId(region))
                .map(|(&id, _)| id)
                .collect();
            assert_eq!(
                game.actors.in_region(RegionId(region)).collect::<Vec<_>>(),
                members
            );
            for x in 0..16 {
                let location = at(region, x);
                let expected: BTreeMap<_, _> = game
                    .actors
                    .iter()
                    .filter_map(|(&id, actor)| {
                        crate::physics::resolve_body(
                            &game.world,
                            actor.location,
                            actor.orientation,
                            &actor.body,
                        )?
                        .into_iter()
                        .find(|(cell, _)| *cell == location)
                        .map(|(_, frame)| (id, frame))
                    })
                    .collect();
                assert_eq!(&*game.actors.at(&game.world, location), &expected);
                let visible = BTreeSet::from([location]);
                let perceived = game.actors.perceived(&game.world, &visible);
                assert_eq!(
                    perceived.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
                    expected.keys().copied().collect::<Vec<_>>()
                );
                for (id, cells) in perceived {
                    let actor = &game.actors[&id];
                    assert_eq!(
                        &*cells,
                        &crate::physics::resolve_body(
                            &game.world,
                            actor.location,
                            actor.orientation,
                            &actor.body
                        )
                        .unwrap()
                    );
                }
            }
        }
    }

    #[test]
    fn timed_index_tracks_edits_death_clones_removal_insertion_and_reconstruction() {
        use crate::attributes::ManaBinding;
        use crate::content_ids::{ClassId, TemplateId};
        use crate::creatures::{CreatureBuild, Template};
        use crate::progression::{HdLedger, HdSource};
        use crate::rules::{Modifier, ModifierOp, Scope, Stat};
        let mut game = game();
        let source = game
            .spawn_actor(at(2, 1), NonZeroU64::new(100).unwrap())
            .unwrap();
        let species = crate::test_creatures::unmodified_species("index_subject");
        let mut template = Template::new(TemplateId::new("capacity").unwrap(), 0);
        template.modifiers.push(Modifier {
            cancellable: false,
            scope: Scope::Always,
            op: ModifierOp::Add {
                stat: Stat::ResourceMax {
                    resource: crate::resources::Resource::Stamina,
                },
                value: 2,
            },
        });
        let id = species.id.clone();
        let content = crate::creatures::Content::new(
            crate::test_support::test_ruleset(),
            crate::creatures::ScenarioCatalog {
                species: BTreeMap::from([(id.clone(), species)]),
                templates: BTreeMap::from([(template.id.clone(), template)]),
            },
        )
        .unwrap();
        let build = CreatureBuild::new(
            content,
            id,
            HdLedger::seeded(vec![HdSource::Class(ClassId::new("mage").unwrap())], 7).unwrap(),
            ManaBinding::Intellect,
            [
                tor_simulation::attributes::Skill::Deception,
                tor_simulation::attributes::Skill::Persuasion,
            ],
        )
        .unwrap();
        game.content = build.content().clone();
        game.configure_creature(
            source,
            crate::CreatureIdentity {
                corpse_identity: "item.corpse.test.source".parse().unwrap(),
                name: "source".into(),
                faction: "neutral".into(),
            },
            build.clone(),
        )
        .unwrap();
        game.configure_creature(
            ActorId(1),
            crate::CreatureIdentity {
                corpse_identity: "item.corpse.test.subject".parse().unwrap(),
                name: "subject".into(),
                faction: "neutral".into(),
            },
            build,
        )
        .unwrap();
        assert!(game.actors.scheduled_timers().next().is_none());
        game.apply_condition(
            ActorId(1),
            &crate::content_ids::ConditionId::new("fear").unwrap(),
            source,
            300,
        )
        .unwrap();
        assert_reference(&game);
        let retained = game.actors.clone();
        game.tick += 300;
        game.settle_creature_time().unwrap();
        assert!(
            std::ptr::eq(
                game.creature(source).unwrap().as_ref(),
                retained
                    .get(&source)
                    .unwrap()
                    .combat
                    .as_ref()
                    .unwrap()
                    .creature(),
            ),
            "updating one timer copied an unrelated creature state"
        );
        assert!(game.actors.scheduled_timers().next().is_none());
        assert_eq!(timed_ids(&retained), vec![ActorId(1)]);
        let mut reconstructed = ActorStore::from_entries(retained.owned_actor_entries());
        let actor = reconstructed.remove(&ActorId(1)).unwrap();
        assert!(reconstructed.scheduled_timers().next().is_none());
        reconstructed.insert(ActorId(1), actor);
        assert_eq!(timed_ids(&reconstructed), vec![ActorId(1)]);
        let mut build = game.creature(ActorId(1)).unwrap().build().clone();
        build
            .set_templates(vec![TemplateId::new("capacity").unwrap()])
            .unwrap();
        game.rebuild_creature(ActorId(1), build).unwrap();
        assert_eq!(timed_ids(&game.actors), vec![ActorId(1)]);
        game.tick += 200;
        game.settle_creature_time().unwrap();
        assert!(game.actors.scheduled_timers().next().is_none());
        game.apply_condition(
            ActorId(1),
            &crate::content_ids::ConditionId::new("fear").unwrap(),
            source,
            300,
        )
        .unwrap();
        game.apply_condition(
            source,
            &crate::content_ids::ConditionId::new("fear").unwrap(),
            ActorId(1),
            100,
        )
        .unwrap();
        assert_eq!(
            game.actors.scheduled_timers().collect::<Vec<_>>(),
            vec![(game.tick + 100, source), (game.tick + 300, ActorId(1))]
        );
        game.apply_condition(
            source,
            &crate::content_ids::ConditionId::new("fear").unwrap(),
            ActorId(1),
            300,
        )
        .unwrap();
        assert_eq!(
            game.actors.scheduled_timers().collect::<Vec<_>>(),
            vec![(game.tick + 300, ActorId(1)), (game.tick + 300, source)]
        );
        game.apply_condition(
            source,
            &crate::content_ids::ConditionId::new("fear").unwrap(),
            ActorId(1),
            400,
        )
        .unwrap();
        assert_eq!(
            game.actors.scheduled_timers().collect::<Vec<_>>(),
            vec![(game.tick + 300, ActorId(1)), (game.tick + 400, source)]
        );
        assert_reference(&game);
        game.tick += 400;
        game.settle_creature_time().unwrap();
        assert!(game.actors.scheduled_timers().next().is_none());
        game.apply_condition(
            ActorId(1),
            &crate::content_ids::ConditionId::new("fear").unwrap(),
            source,
            300,
        )
        .unwrap();
        crate::test_creatures::injure(&mut game, ActorId(1), 100).unwrap();
        assert!(game.actors.scheduled_timers().next().is_none());
        assert_reference(&game);
    }

    #[test]
    fn bodies_follow_portal_frames_geometry_edits_and_mutations() {
        let mut game = game();
        // Exercise a cached unresolved body before the portal exists.
        game.actors
            .get_mut(&ActorId(1))
            .unwrap()
            .body
            .cells
            .push([1, 0, 0]);
        assert_reference(&game);
        assert!(game.actors.at(&game.world, at(1, 15)).is_empty());
        game.connect(
            Passage {
                from: at(1, 15),
                direction: Direction::East,
                to: at(2, 0),
            },
            1,
        )
        .unwrap();
        assert_reference(&game);
        let portal_frame = game.actors.at(&game.world, at(2, 0))[&ActorId(1)];
        assert_ne!(portal_frame, 0);
        assert!(game.actors.in_region(RegionId(2)).next().is_none());
        let old = game.clone();
        game.teleport(ActorId(1), at(2, 4)).unwrap();
        assert_reference(&game);
        assert_reference(&old);
        assert_eq!(
            old.actors.at(&old.world, at(2, 0))[&ActorId(1)],
            portal_frame
        );
        assert!(game.actors.at(&game.world, at(2, 0)).is_empty());
        game.set_body(ActorId(1), BodySpec::default()).unwrap();
        assert_reference(&game);
        let entries = game.actors.owned_actor_entries();
        game.actors = ActorStore::from_entries(entries);
        assert_reference(&game);
        game.actors.remove(&ActorId(1)).unwrap();
        assert_reference(&game);
    }

    #[test]
    fn interrupted_edits_still_update_region_membership_and_body_queries() {
        let mut game = game();
        assert_reference(&game);
        let cursor = game.actors.mutation_cursor();
        let stamp = game.actors.mutation_stamp(&ActorId(1));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut actor = game.actors.get_mut(&ActorId(1)).unwrap();
            actor.location = at(2, 5);
            panic!("interrupted edit");
        }));
        assert!(result.is_err());
        assert_ne!(game.actors.mutation_stamp(&ActorId(1)), stamp);
        assert!(game
            .actors
            .changes_since(&cursor)
            .unwrap()
            .contains_key(&ActorId(1)));
        assert_reference(&game);
        assert!(game.actors.in_region(RegionId(1)).next().is_none());
        assert_eq!(
            game.actors.in_region(RegionId(2)).collect::<Vec<_>>(),
            vec![ActorId(1)]
        );
    }

    #[test]
    fn disclosure_preserves_identity_and_authored_cell_order_for_partial_views() {
        let mut game = game();
        game.connect(
            Passage {
                from: at(1, 15),
                direction: Direction::East,
                to: at(2, 0),
            },
            1,
        )
        .unwrap();
        game.set_body(
            ActorId(1),
            BodySpec {
                cells: vec![[0, 0, 0], [1, 0, 0]],
                ..BodySpec::default()
            },
        )
        .unwrap();
        let other = game
            .spawn_actor(at(2, 7), NonZeroU64::new(100).unwrap())
            .unwrap();
        game.set_body(
            other,
            BodySpec {
                cells: vec![[0, 0, 0], [1, 0, 0], [0, 1, 0]],
                ..BodySpec::default()
            },
        )
        .unwrap();
        let samples = [at(1, 15), at(2, 0), at(2, 7), at(2, 8), at(1, 0)];
        for mask in 0..1 << samples.len() {
            let visible: BTreeSet<_> = samples
                .iter()
                .enumerate()
                .filter(|(bit, _)| mask & (1 << bit) != 0)
                .map(|(_, &at)| at)
                .collect();
            let expected: Vec<_> = game
                .actors
                .iter()
                .filter_map(|(&id, actor)| {
                    let cells = crate::physics::resolve_body(
                        &game.world,
                        actor.location,
                        actor.orientation,
                        &actor.body,
                    )?;
                    cells
                        .iter()
                        .any(|(at, _)| visible.contains(at))
                        .then_some((id, cells))
                })
                .collect();
            let actual: Vec<_> = game
                .actors
                .perceived(&game.world, &visible)
                .into_iter()
                .map(|(id, cells)| (id, (*cells).clone()))
                .collect();
            assert_eq!(actual, expected, "mask: {mask}");
        }
    }
}
