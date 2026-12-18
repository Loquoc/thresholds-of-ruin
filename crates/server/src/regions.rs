//! Region streaming in the engine: which regions each committed command keeps
//! active and loaded, and where region records are kept. See
//! `docs/architecture/streaming.md`.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tor_simulation::{
    Game, RecordId, RecordStore, RegionRecord, RegionState, RegionTransition, TransitionReport,
};
use tor_world::{RegionId, Shared};

use crate::engine::storage_failure;
use crate::preload::{Job, Preloader};
use crate::region_streaming::RegionCatalog;
use crate::scenario_package::Package;
use crate::Failure;

/// Portal hops kept active and loaded around each reference point that
/// doesn't set its own radii. Saved with the scenario, so replay applies the
/// same transitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Streaming {
    pub active_radius: u32,
    pub load_radius: u32,
    /// Game time between releases of regions nothing pins any more. A
    /// region is loaded or activated as soon as a pin needs it; it is frozen
    /// or detached only when a command's clock crosses a multiple of this
    /// period. 0 releases after every command.
    pub release_every: u64,
}

/// The default [`Streaming::release_every`]: about ten player turns.
pub const RELEASE_EVERY: u64 = 1000;

impl Streaming {
    /// Whether a command that moved the clock from `before` to `after`
    /// releases regions: whether it crossed a multiple of
    /// [`Streaming::release_every`].
    pub(crate) fn residency_for(&self, before: u64, after: u64) -> Residency {
        match self.release_every {
            0 => Residency::Release,
            every if before / every != after / every => Residency::Release,
            _ => Residency::Grow,
        }
    }
}

impl Default for Streaming {
    fn default() -> Self {
        Self {
            active_radius: 1,
            load_radius: 2,
            release_every: RELEASE_EVERY,
        }
    }
}

/// How a transition may change residency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Residency {
    /// Settle every pin from the reference points: load, activate, freeze
    /// and detach as they require.
    Release,
    /// Only add regions, and only if the transaction changed a pin that
    /// might need one. Most commands settle nothing.
    Grow,
}

type PreparationLineage = (
    tor_simulation::ActorId,
    Option<tor_simulation::IntentionId>,
    Option<tor_simulation::IntentionId>,
    u64,
);

type TrapLineage = (
    tor_simulation::TrapRegionPhase,
    Option<u64>,
    tor_simulation::ActorId,
    tor_world::Location,
    u8,
    Vec<u64>,
    Vec<RegionId>,
);

/// Ephemeral progress evidence for one unpublished host transition.
#[derive(Default)]
struct BoundaryProgress {
    preparations: BTreeMap<PreparationLineage, BTreeSet<RegionId>>,
    population_tick: Option<u64>,
    lights: Vec<(tor_simulation::LightRegionBoundary, BTreeSet<RegionId>)>,
    traps: BTreeMap<TrapLineage, BTreeSet<RegionId>>,
}

impl BoundaryProgress {
    fn light(
        &mut self,
        boundary: &tor_simulation::LightRegionBoundary,
        missing: BTreeSet<RegionId>,
    ) -> Result<(), Failure> {
        if let Some((_, previous)) = self.lights.iter_mut().find(|(key, _)| key == boundary) {
            if missing.len() >= previous.len() || !missing.is_subset(previous) {
                return Err(storage_failure());
            }
            *previous = missing;
        } else {
            self.lights.push((boundary.clone(), missing));
        }
        Ok(())
    }

    fn preparation(
        &mut self,
        boundary: &tor_simulation::theft::PreparationRegionBoundary,
        missing: BTreeSet<RegionId>,
    ) -> Result<(), Failure> {
        let lineage = (
            boundary.actor,
            boundary.origin,
            boundary.intention,
            boundary.started,
        );
        if missing.is_empty()
            || self.preparations.get(&lineage).is_some_and(|previous| {
                missing.len() >= previous.len() || !missing.is_subset(previous)
            })
        {
            return Err(storage_failure());
        }
        self.preparations.insert(lineage, missing);
        Ok(())
    }

    fn trap(
        &mut self,
        boundary: &tor_simulation::TrapRegionBoundary,
        missing: BTreeSet<RegionId>,
    ) -> Result<(), Failure> {
        let key = (
            boundary.phase,
            boundary.active_clock,
            boundary.actor,
            boundary.location,
            boundary.orientation,
            boundary.avoidable_traps.iter().copied().collect(),
            boundary.members.iter().copied().collect(),
        );
        if missing.is_empty()
            || self.traps.get(&key).is_some_and(|previous| {
                missing.len() >= previous.len() || !missing.is_subset(previous)
            })
        {
            return Err(storage_failure());
        }
        self.traps.insert(key, missing);
        Ok(())
    }

    fn population(&mut self, tick: u64) -> Result<(), Failure> {
        if self
            .population_tick
            .is_some_and(|previous| tick <= previous)
        {
            return Err(storage_failure());
        }
        self.population_tick = Some(tick);
        Ok(())
    }
}

/// What a transition did, and the deterministic work it took. Performance
/// contracts require none of the counts to grow with the world's size.
#[derive(Clone, Debug, Default)]
pub(crate) struct TransitionWork {
    pub(crate) report: TransitionReport,
    pub(crate) horizon_regions_expanded: usize,
    pub(crate) horizon_links_examined: usize,
    pub(crate) pinned_actors: usize,
    pub(crate) reach_lookups: usize,
    pub(crate) records_read: usize,
    /// Builds and reads a preloader had already prepared.
    pub(crate) prepared: usize,
    pub(crate) acquisition: RegionAcquisitionProfile,
    /// The game just before the transition, when it changed anything.
    pub(crate) before: Option<Game>,
}

impl TransitionWork {
    fn absorb(&mut self, mut other: Self) {
        if self.before.is_none() {
            self.before = other.before.take();
        }
        self.report.attached.extend(other.report.attached);
        self.report.built.extend(other.report.built);
        self.report.frozen.extend(other.report.frozen);
        self.report.thawed.extend(other.report.thawed);
        self.report.detached.extend(other.report.detached);
        self.horizon_regions_expanded += other.horizon_regions_expanded;
        self.horizon_links_examined += other.horizon_links_examined;
        self.pinned_actors += other.pinned_actors;
        self.reach_lookups += other.reach_lookups;
        self.records_read += other.records_read;
        self.prepared += other.prepared;
        self.acquisition.add(other.acquisition);
    }
}

/// Successful region acquisitions during a command's transitions. Timings are
/// nested inside the command's region-transition duration, not extra phases.
/// Resident cache hits do not acquire a record and are excluded. Prepared counts
/// depend on worker timing; fallback timings exclude work done by that worker.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct RegionAcquisitionProfile {
    pub groups_committed: usize,
    pub prepared_groups: usize,
    pub demand_groups: usize,
    pub group_wait: Duration,
    pub group_build: Duration,
    pub fallback_reads: usize,
    pub fallback_builds: usize,
    pub prepared_reads: usize,
    pub prepared_builds: usize,
    pub fallback_read: Duration,
    pub fallback_build: Duration,
}

impl RegionAcquisitionProfile {
    pub(crate) fn add(&mut self, other: Self) {
        self.groups_committed += other.groups_committed;
        self.prepared_groups += other.prepared_groups;
        self.demand_groups += other.demand_groups;
        self.group_wait += other.group_wait;
        self.group_build += other.group_build;
        self.fallback_reads += other.fallback_reads;
        self.fallback_builds += other.fallback_builds;
        self.prepared_reads += other.prepared_reads;
        self.prepared_builds += other.prepared_builds;
        self.fallback_read += other.fallback_read;
        self.fallback_build += other.fallback_build;
    }
}

/// Precomputed overlap lookup for horizon and preload closure.
#[derive(Clone, Debug, Default)]
struct OverlapIndex {
    group_of: BTreeMap<RegionId, usize>,
    groups: Vec<Vec<RegionId>>,
    ranges: Vec<tor_world::OverlapRange>,
}

impl OverlapIndex {
    fn new(overlaps: &[tor_world::Overlap], ranges: Vec<tor_world::OverlapRange>) -> Self {
        let mut group_of = BTreeMap::new();
        let mut groups = Vec::new();
        for group in tor_world::overlap_groups(overlaps) {
            let id = groups.len();
            let members: Vec<RegionId> = group.into_iter().collect();
            for &member in &members {
                group_of.insert(member, id);
            }
            groups.push(members);
        }
        Self {
            group_of,
            groups,
            ranges,
        }
    }

    fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.ranges.is_empty()
    }

    fn for_each_partner(&self, region: RegionId, mut visit: impl FnMut(RegionId)) {
        if let Some(&id) = self.group_of.get(&region) {
            for &member in &self.groups[id] {
                if member != region {
                    visit(member);
                }
            }
            return;
        }
        for range in &self.ranges {
            if let Some(other) = range
                .partner_of_source(region)
                .or_else(|| range.partner_of_derived(region))
            {
                visit(other);
            }
        }
    }

    /// Close `regions` under coexisting plane overlaps without scanning unrelated groups.
    fn expand(&self, regions: &mut BTreeSet<RegionId>) {
        if self.is_empty() || regions.is_empty() {
            return;
        }
        let mut added = Vec::new();
        for &region in regions.iter() {
            self.for_each_partner(region, |partner| {
                if !regions.contains(&partner) {
                    added.push(partner);
                }
            });
        }
        regions.extend(added);
    }
}

/// Durable records kept in memory besides those not yet on disk.
const CACHED_RECORDS: usize = 32;

/// Where the engine's region records are: built from the package on first
/// load, kept in memory until they're on disk, and read back on demand.
#[derive(Clone, Debug)]
pub(crate) struct Regions {
    package: Arc<Package>,
    /// Built once, so building a region costs the same in any package.
    index: crate::scenario_package::PackageIndex,
    seed: u64,
    catalog: RegionCatalog,
    /// Plans already walked over `catalog`, which never changes.
    plans: crate::plan_memo::PlanMemo,
    /// Precomputed overlap lookup for regions that are the same place on several planes.
    overlaps: Arc<OverlapIndex>,
    streaming: Streaming,
    resident: BTreeMap<RecordId, Shared<RegionRecord>>,
    /// Records known to be on disk; only these may leave memory.
    durable: BTreeSet<RecordId>,
    disk: Option<crate::storage::Store>,
    /// Records read from disk, for the recovery profile. Counts records
    /// the preloader read too, so it doesn't depend on timing.
    pub(crate) reads: usize,
    /// Prepares regions just beyond the horizon on another thread. Shared by
    /// copies of the store; a result is correct for any of them.
    preload: Option<Arc<Preloader>>,
    /// Builds and reads taken ready from the preloader.
    pub(crate) prepared: usize,
    /// Scoped to a transition; never saved or used to decide game outcomes.
    acquisition: Option<RegionAcquisitionProfile>,
    /// Regions whose files the save holds, and those built regions (or
    /// their neighbours, whose walls a build reads) need that it doesn't
    /// yet. Replay rebuilds regions from these copies.
    saved: BTreeSet<u64>,
    unsaved: BTreeSet<u64>,
    /// Why the last build or declaration failed, instead of a generic failure.
    failure: Option<Failure>,
    group_needed: Option<u64>,
}

/// What the preloader was asked for, and the deterministic work of choosing it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PreloadWork {
    pub(crate) jobs: Vec<Job>,
    pub(crate) regions_expanded: usize,
    pub(crate) links_examined: usize,
}

impl Regions {
    pub(crate) fn item_discoveries(
        &self,
        game: &tor_simulation::Game,
        actor: tor_simulation::ActorId,
    ) -> Vec<(String, String)> {
        self.index.item_discoveries(game, actor)
    }

    pub(crate) fn creature_archetypes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.index.creature_archetypes()
    }
    pub(crate) fn wizard_item_catalog(
        &self,
        after: Option<&str>,
    ) -> Result<crate::scenario_package::WizardItemCatalogPage, Failure> {
        self.index.wizard_item_catalog(after)
    }
    pub(crate) fn wizard_item(
        &self,
        identity: Option<&str>,
        appearance: Option<&str>,
        recipe: Option<&str>,
    ) -> Result<tor_simulation::ItemRecipe, Failure> {
        self.index.wizard_item(identity, appearance, recipe)
    }
    pub(crate) fn standalone_creature(
        &self,
        id: &str,
    ) -> Result<tor_simulation::floor_activation::PreparedActorChoice, Failure> {
        self.index.standalone_creature(id)
    }
    pub(crate) fn authored_depth(&self, region: u64) -> Option<u32> {
        self.index.authored_depth(&self.package, region)
    }

    pub(crate) fn creature_catalog(&self) -> &crate::creature_authoring::CompiledCatalog {
        self.index.creature_catalog()
    }

    pub(crate) fn new(
        package: Arc<Package>,
        seed: u64,
        streaming: Streaming,
    ) -> Result<Self, Failure> {
        let overlaps = OverlapIndex::new(
            &package.package_overlaps(seed)?,
            package.package_overlap_ranges()?,
        );
        Ok(Self {
            catalog: RegionCatalog::from_package_seed(&package, seed)?,
            plans: crate::plan_memo::PlanMemo::default(),
            overlaps: Arc::new(overlaps),
            index: package.index(seed)?,
            package,
            seed,
            streaming,
            resident: BTreeMap::new(),
            durable: BTreeSet::new(),
            disk: None,
            reads: 0,
            preload: None,
            prepared: 0,
            acquisition: None,
            saved: BTreeSet::new(),
            unsaved: BTreeSet::new(),
            failure: None,
            group_needed: None,
        })
    }

    /// The region files the save needs and doesn't hold yet.
    pub(crate) fn unsaved_sources(&self) -> Result<Vec<(u64, Arc<str>)>, Failure> {
        self.unsaved
            .iter()
            .map(|region| Ok((*region, self.package.compiled_region(*region)?)))
            .collect()
    }

    /// These regions' files are queued with a published command.
    pub(crate) fn mark_saved(&mut self, copied: Vec<u64>) {
        for region in copied {
            self.unsaved.remove(&region);
            self.saved.insert(region);
        }
    }

    /// The regions whose files a save holds, when it's opened.
    pub(crate) fn set_saved(&mut self, saved: BTreeSet<u64>) {
        self.unsaved.retain(|region| !saved.contains(region));
        self.saved = saved;
    }

    /// Whether building a region the game has declared could need a file
    /// the save doesn't hold: each declared region's own, and its
    /// neighbours', whose walls a build reads. Bounded by the declared
    /// frontier, not the package.
    pub(crate) fn needs_package_files(&self, game: &Game) -> bool {
        game.unbuilt_regions().any(|region| {
            let neighbours = self.catalog.region(region).map(|m| m.outgoing.clone());
            std::iter::once(region)
                .chain(neighbours.into_iter().flatten())
                .any(|r| self.package.index.region(r.0).is_some() && !self.saved.contains(&r.0))
        })
    }

    /// Files replay will need that the save may not hold yet.
    pub(crate) fn need_files(&mut self, files: impl IntoIterator<Item = u64>) {
        for file in files {
            if !self.saved.contains(&file) {
                self.unsaved.insert(file);
            }
        }
    }

    pub(crate) fn attach_disk(&mut self, disk: crate::storage::Store) {
        if let Some(preload) = &self.preload {
            preload.attach_disk(disk.clone());
        }
        self.disk = Some(disk);
    }

    /// A persistent engine owns its source readers independently of other
    /// engines made from the same Scenario. Prepared geometry is expendable.
    pub(crate) fn bind_package_inputs(&mut self, package: Arc<Package>) {
        let preloading = self.preload.take().is_some();
        self.package = package;
        if preloading {
            self.start_preloading();
        }
    }

    /// Start preparing regions in the background. Replay and recovery run
    /// without it; the engine turns it on once a game is ready to play.
    pub(crate) fn start_preloading(&mut self) {
        if self.preload.is_some() {
            return;
        }
        let preload = Preloader::start(self.package.clone(), self.index.clone(), self.seed);
        if let Some(disk) = &self.disk {
            preload.attach_disk(disk.clone());
        }
        self.preload = Some(Arc::new(preload));
    }

    pub(crate) fn stop_preloading(&mut self) {
        self.preload = None;
    }

    /// Wait for the preloader to finish what it was asked for.
    pub(crate) fn settle_preloading(&self) {
        if let Some(preload) = &self.preload {
            preload.settle();
        }
    }

    /// The regions one portal hop beyond the loaded ones: those the next
    /// transitions are likely to need. That's beyond what pins keep loaded
    /// too, not just the reference points' radii. Work is bounded by the
    /// loaded regions, never the world.
    pub(crate) fn preload_jobs(&self, game: &Game) -> PreloadWork {
        let _span = tor_simulation::diagnostics::spans::span("speculative_preload_planning");
        let mut work = PreloadWork::default();
        // Regions a wizard added aren't in the package; pins still follow
        // their links.
        let loaded: BTreeSet<RegionId> = game
            .loaded_regions()
            .filter(|r| self.catalog.region(*r).is_some())
            .collect();
        let Ok(plan) = self.plans.plan(&self.catalog, &loaded, 1, &loaded) else {
            return work;
        };
        work.regions_expanded = plan.expanded_regions;
        work.links_examined = plan.examined_links;
        let base_activate = &plan.activate;
        let mut overlap_extra = BTreeSet::new();
        if !self.overlaps.is_empty() {
            for &region in base_activate {
                self.overlaps.for_each_partner(region, |partner| {
                    if !loaded.contains(&partner) && !base_activate.contains(&partner) {
                        overlap_extra.insert(partner);
                    }
                });
            }
        }
        for region in base_activate
            .iter()
            .copied()
            .chain(overlap_extra.iter().copied())
        {
            let from_overlap = overlap_extra.contains(&region);
            if let Some(owner) = self.index.group_owner(region.0) {
                if matches!(game.region_state(region), None | Some(RegionState::Unbuilt)) {
                    let job = Job::Group(RegionId(owner));
                    if !work.jobs.contains(&job) {
                        work.jobs.push(job);
                    }
                    continue;
                }
            }
            match game.region_state(region) {
                Some(RegionState::Unbuilt) => work.jobs.push(Job::Build(region)),
                None if from_overlap && self.catalog.region(region).is_some() => {
                    work.jobs.push(Job::Build(region));
                }
                Some(RegionState::Detached) => {
                    if let Some(id) = game.detached_record(region) {
                        if !self.resident.contains_key(&id) {
                            work.jobs.push(Job::Read(id));
                        }
                    }
                }
                _ => {}
            }
        }
        work
    }

    /// The palette around `region`: the assets of the themes of every region
    /// within one hop beyond the default load radius. Themes come from zones,
    /// so entering a room never signals what the next one holds.
    pub(crate) fn palette(&self, package: &Package, region: RegionId) -> BTreeSet<String> {
        let roots = BTreeSet::from([region]);
        let hops = self.streaming.load_radius as usize + 1;
        let near = match self
            .plans
            .plan(&self.catalog, &roots, hops, &BTreeSet::new())
        {
            Ok(plan) => plan.required.clone(),
            Err(_) => roots,
        };
        let themes: BTreeSet<String> = near
            .iter()
            .filter_map(|r| self.catalog.region(*r))
            .flat_map(|m| m.themes.clone())
            .collect();
        package.palette(themes.iter())
    }

    /// Ask the preloader for what the next transitions are likely to need.
    pub(crate) fn preload(&self, game: &Game) -> Option<PreloadWork> {
        let preload = self.preload.as_ref()?;
        let work = self.preload_jobs(game);
        {
            let _span = tor_simulation::diagnostics::spans::span("speculative_preload_submission");
            preload.want(&work.jobs);
        }
        Some(work)
    }

    /// The region sets the game's reference points ask for: each point's
    /// region and everything within its radii, by the package's links. A
    /// region the package doesn't have (a wizard added it) counts alone;
    /// pins still follow its links.
    fn horizon(&self, game: &Game, work: &mut TransitionWork) -> RegionTransition {
        let mut t = RegionTransition::default();
        for root in game.region_roots() {
            let roots = BTreeSet::from([root.region]);
            let none = BTreeSet::new();
            let mut within = |hops: usize, into: &mut BTreeSet<RegionId>| match self.plans.plan(
                &self.catalog,
                &roots,
                hops,
                &none,
            ) {
                Ok(plan) => {
                    work.horizon_regions_expanded += plan.expanded_regions;
                    work.horizon_links_examined += plan.examined_links;
                    into.extend(plan.required.iter().copied());
                }
                Err(_) => into.extend(roots.iter().copied()),
            };
            let hops = |radius: Option<u32>, default: u32| radius.unwrap_or(default) as usize;
            let active = hops(root.active_radius, self.streaming.active_radius);
            let loaded = hops(root.load_radius, self.streaming.load_radius).max(active);
            within(active, &mut t.active);
            within(loaded, &mut t.loaded);
        }
        self.overlaps.expand(&mut t.active);
        self.overlaps.expand(&mut t.loaded);
        t.loaded.extend(t.active.iter().copied());
        t
    }

    /// Move `game` to the regions its reference points ask for, growing the
    /// sets as pins require. New records go to `made`, not to this store:
    /// the caller keeps them only if the command publishes.
    pub(crate) fn transition(
        &mut self,
        game: &mut Game,
        made: &mut Vec<(RecordId, Shared<RegionRecord>)>,
    ) -> Result<TransitionWork, Failure> {
        self.transition_with(game, made, BTreeSet::new())
    }

    /// Whether a command that moved the clock from `before` to `after`
    /// releases regions: whether it crossed a multiple of
    /// [`Streaming::release_every`].
    pub(crate) fn residency_for(&self, before: u64, after: u64) -> Residency {
        self.streaming.residency_for(before, after)
    }

    /// [`Regions::transition`], also keeping `extra` regions active: those a
    /// wizard operation is about to act on. Regions the game doesn't know
    /// are left for the operation to reject.
    pub(crate) fn transition_with(
        &mut self,
        game: &mut Game,
        made: &mut Vec<(RecordId, Shared<RegionRecord>)>,
        extra: BTreeSet<RegionId>,
    ) -> Result<TransitionWork, Failure> {
        self.transition_with_profile(game, made, extra, false, Residency::Release)
    }

    pub(crate) fn transition_with_profile(
        &mut self,
        game: &mut Game,
        made: &mut Vec<(RecordId, Shared<RegionRecord>)>,
        extra: BTreeSet<RegionId>,
        profile: bool,
        residency: Residency,
    ) -> Result<TransitionWork, Failure> {
        let mut total = TransitionWork::default();
        let mut progress = BoundaryProgress::default();
        loop {
            if let Some(boundary) = game.preparation_region_boundary().cloned() {
                let missing = game.preparation_missing_regions(&boundary);
                progress.preparation(&boundary, missing)?;
            }
            if game.population_entry_pending() {
                progress.population(game.tick())?;
            }
            if let Some(boundary) = game.light_region_boundary().cloned() {
                progress.light(&boundary, game.light_missing_regions(&boundary))?;
            }
            if let Some(boundary) = game.trap_region_boundary().cloned() {
                progress.trap(&boundary, game.trap_missing_regions(&boundary))?;
            }
            let pending_before = game.region_transition_pending().then(|| game.clone());
            let mut work = self.transition_staged(game, made, extra.clone(), profile, residency)?;
            if work.before.is_none() {
                work.before = pending_before;
            }
            let continue_time = game.region_transition_pending() || !work.report.frozen.is_empty();
            // Residency is complete before continuation, including every bounded
            // member of an unactivated scope. A later physical entry yields
            // another internal boundary, never another command or receipt.
            if continue_time {
                game.complete_region_transition(&work.report)
                    .map_err(Failure::region_rule_failure)?;
            }
            total.absorb(work);
            if !game.region_transition_pending() {
                return Ok(total);
            }
        }
    }

    /// Attach the initial closure without advancing time. The selected kit and
    /// initial scope activation are installed before the ordinary transition.
    pub(crate) fn transition_initial(
        &mut self,
        game: &mut Game,
        made: &mut Vec<(RecordId, Shared<RegionRecord>)>,
    ) -> Result<TransitionWork, Failure> {
        self.transition_staged(game, made, BTreeSet::new(), false, Residency::Release)
    }

    /// Settle residency, then mark it settled, so the next command's
    /// residency question reads only what changed after this.
    fn transition_staged(
        &mut self,
        game: &mut Game,
        made: &mut Vec<(RecordId, Shared<RegionRecord>)>,
        extra: BTreeSet<RegionId>,
        profile: bool,
        residency: Residency,
    ) -> Result<TransitionWork, Failure> {
        let work = self.settle_residency(game, made, extra, profile, residency)?;
        game.mark_residency_settled();
        Ok(work)
    }

    fn settle_residency(
        &mut self,
        game: &mut Game,
        made: &mut Vec<(RecordId, Shared<RegionRecord>)>,
        extra: BTreeSet<RegionId>,
        profile: bool,
        residency: Residency,
    ) -> Result<TransitionWork, Failure> {
        let mut work = TransitionWork::default();
        if residency == Residency::Grow && extra.is_empty() && !game.residency_may_grow() {
            #[cfg(debug_assertions)]
            {
                let horizon = self.horizon(game, &mut TransitionWork::default());
                assert!(
                    game.residency_holds(&horizon),
                    "a transaction that changed no pin needs no region: resident {:?}, horizon {:?}, settled {:?}",
                    game.current_regions(),
                    horizon,
                    game.residency_settled(&horizon),
                );
            }
            return Ok(work);
        }
        let mut t = self.horizon(game, &mut work);
        let known: Vec<_> = extra
            .into_iter()
            .filter(|r| game.region_state(*r).is_some() || self.catalog.region(*r).is_some())
            .collect();
        t.active.extend(known.iter().copied());
        t.loaded.extend(known);
        // Between scheduled releases keep every resident region, in the plan
        // and in the transition that applies it.
        let keep = match residency {
            Residency::Grow => game.current_regions(),
            Residency::Release => RegionTransition::default(),
        };
        let (settled, pins) = match residency {
            Residency::Grow => game.settle_growing_from_source(&t, self),
            Residency::Release => game.settle_counted_from_source(&t, self),
        };
        work.pinned_actors = pins.actors;
        work.reach_lookups = pins.reaches;
        if game.regions_are(&settled) {
            return Ok(work);
        }
        // Something changes: keep the game as it was, so callers can tell
        // which observers' views changed.
        work.before = Some(game.clone());
        let mut next = game.clone();
        let mut staged = made.clone();
        let reads = self.reads;
        let prepared = self.prepared;
        self.acquisition = profile.then(RegionAcquisitionProfile::default);
        let mut generated = Vec::new();
        let mut groups_committed = 0;
        let mut group_files = BTreeSet::new();
        self.group_needed = None;
        let mut groups: BTreeSet<_> = settled
            .loaded
            .iter()
            .filter(|region| {
                matches!(
                    next.region_state(**region),
                    None | Some(RegionState::Unbuilt)
                )
            })
            .filter_map(|region| self.index.group_owner(region.0))
            .collect();
        let mut built_cache = BTreeMap::new();
        let result = loop {
            for owner in std::mem::take(&mut groups) {
                let started = self.acquisition.as_ref().map(|_| Instant::now());
                let prepared = match &self.preload {
                    Some(preload) => preload.demand_group(RegionId(owner))?,
                    None => None,
                };
                if let (Some(acquisition), Some(started)) = (&mut self.acquisition, started) {
                    acquisition.group_wait += started.elapsed();
                }
                let started = self.acquisition.as_ref().map(|_| Instant::now());
                let batch = match prepared {
                    Some(batch) => {
                        self.prepared += batch.records.len();
                        if let Some(acquisition) = &mut self.acquisition {
                            acquisition.prepared_groups += 1;
                        }
                        batch
                    }
                    None => {
                        let batch =
                            self.package
                                .build_group(self.seed, &self.index, RegionId(owner))?;
                        if let (Some(acquisition), Some(started)) = (&mut self.acquisition, started)
                        {
                            acquisition.demand_groups += 1;
                            acquisition.group_build += started.elapsed();
                        }
                        batch
                    }
                };
                groups_committed += 1;
                generated.extend(
                    batch
                        .records
                        .iter()
                        .map(|(definition, _)| definition.region.id),
                );
                group_files.extend(batch.files);
                let activation = batch.activation;
                let spatial = batch.spatial;
                let mut store = Pending {
                    regions: self,
                    made: &mut staged,
                    built: &mut built_cache,
                };
                if next
                    .register_generated_regions(batch.records, &mut store)
                    .is_err()
                {
                    return Err(storage_failure());
                }
                self.package.install_spatial_scope(&mut next, spatial)?;
                if let Some(scope) = activation {
                    next.register_activation_scope(scope)
                        .map_err(|_| storage_failure())?;
                }
            }
            let mut store = Pending {
                regions: self,
                made: &mut staged,
                built: &mut built_cache,
            };
            let result = next.transition_regions_keeping_deferred(&t, &keep, &mut store);
            if result.is_err() {
                if let Some(owner) = self.group_needed.take() {
                    groups.insert(owner);
                    continue;
                }
            }
            break result;
        };
        work.acquisition = self.acquisition.take().unwrap_or_default();
        let failure = self.failure.take();
        let (_, mut report, _) = match result {
            Ok(result) => result,
            Err(error) => {
                return Err(failure.unwrap_or_else(|| match error {
                    tor_simulation::TransitionError::Rule(error) => {
                        Failure::region_rule_failure(error)
                    }
                    _ => storage_failure(),
                }));
            }
        };
        self.package.install_authored_spatial(&mut next)?;
        *game = next;
        *made = staged;
        self.need_files(group_files);
        work.acquisition.groups_committed = groups_committed;
        report.built.extend(generated);
        report.built.sort();
        report.built.dedup();
        work.report = report;
        work.records_read = self.reads - reads;
        work.prepared = self.prepared - prepared;
        Ok(work)
    }

    /// Keep records a published command made.
    pub(crate) fn publish(&mut self, made: Vec<(RecordId, Shared<RegionRecord>)>) {
        for (id, record) in made {
            RecordStore::put(self, id, record);
        }
    }

    /// Records a checkpoint must write: those it refers to that aren't on
    /// disk yet. They stay in memory until they are.
    pub(crate) fn unwritten(
        &self,
        ids: impl IntoIterator<Item = RecordId>,
    ) -> BTreeMap<RecordId, Shared<RegionRecord>> {
        ids.into_iter()
            .filter(|id| !self.durable.contains(id))
            .filter_map(|id| Some((id, self.resident.get(&id)?.clone())))
            .collect()
    }

    /// After a checkpoint commits: exactly the records it refers to are on
    /// disk (the rest were deleted). A record made before its capture that it
    /// doesn't refer to is never needed again, since records never change and
    /// nothing refers to one again once it's gone. Memory then keeps records
    /// not on disk, plus a few that are.
    pub(crate) fn written(&mut self, on_disk: BTreeSet<RecordId>, watermark: RecordId) {
        self.resident
            .retain(|id, _| on_disk.contains(id) || *id >= watermark);
        self.durable = on_disk;
        let mut excess = self.resident.len().saturating_sub(CACHED_RECORDS);
        let durable = &self.durable;
        self.resident.retain(|id, _| {
            let evict = excess > 0 && durable.contains(id);
            if evict {
                excess -= 1;
            }
            !evict
        });
    }

    /// Journal-only commits can make ordinary detached records durable too.
    pub(crate) fn appended(&mut self, on_disk: BTreeSet<RecordId>) {
        self.durable.extend(on_disk);
        let mut excess = self.resident.len().saturating_sub(CACHED_RECORDS);
        let durable = &self.durable;
        self.resident.retain(|id, _| {
            if excess > 0 && durable.contains(id) {
                excess -= 1;
                false
            } else {
                true
            }
        });
    }

    /// Drop every record that's on disk from memory, as eviction would with
    /// enough records.
    #[cfg(test)]
    pub(crate) fn evict_durable(&mut self) {
        let durable = &self.durable;
        self.resident.retain(|id, _| !durable.contains(id));
    }

    pub(crate) fn resident_count(&self) -> usize {
        self.resident.len()
    }

    #[cfg(test)]
    pub(crate) fn test_prepare_record_read(&mut self, id: RecordId) {
        self.start_preloading();
        self.preload.as_ref().unwrap().want(&[Job::Read(id)]);
        self.settle_preloading();
    }
    #[cfg(test)]
    pub(crate) fn test_pending_get(
        &mut self,
        id: RecordId,
        record: Shared<RegionRecord>,
    ) -> Option<Shared<RegionRecord>> {
        let mut made = vec![(id, record)];
        let mut built = BTreeMap::new();
        Pending {
            regions: self,
            made: &mut made,
            built: &mut built,
        }
        .get(id)
    }
    /// A decoded detached chart is not authority until its retained source is
    /// checked. Keep unopened/no-chart blobs lazy; never read unrelated records
    /// merely because a checkpoint names them. All get paths use this boundary.
    fn checked_history_record(&self, record: Shared<RegionRecord>) -> Option<Shared<RegionRecord>> {
        if record.historical_chart_authorities().next().is_none() {
            return Some(record);
        }
        let mut audit =
            crate::scenario_package::HistoricalSourceAudit::new(Some(&self.package), self.seed)
                .ok()?;
        for (world, registry, scope) in record.historical_chart_authorities() {
            audit.check_shared(world, registry, scope).ok()?;
        }
        Some(record)
    }
    pub(crate) fn encoded_resident(&self) -> Result<Vec<(u64, Vec<u8>)>, Failure> {
        self.resident
            .iter()
            .map(|(id, record)| Ok((id.0, crate::storage::encode_region(id.0, record)?)))
            .collect()
    }
}

impl RecordStore for Regions {
    fn can_prepare(&self, region: RegionId) -> bool {
        self.catalog.materializable(region)
    }
    fn put(&mut self, id: RecordId, record: Shared<RegionRecord>) {
        self.resident.insert(id, record);
    }
    fn get(&mut self, id: RecordId) -> Option<Shared<RegionRecord>> {
        if let Some(record) = self.resident.get(&id) {
            return self.checked_history_record(record.clone());
        }
        if let Some((record, _)) = self.preload.as_ref().and_then(|p| p.take(Job::Read(id))) {
            let record = self.checked_history_record(record)?;
            self.reads += 1;
            self.prepared += 1;
            if let Some(acquisition) = &mut self.acquisition {
                acquisition.prepared_reads += 1;
            }
            return Some(record);
        }
        let started = self.acquisition.as_ref().map(|_| Instant::now());
        let record = Shared::new(self.disk.as_ref()?.read_region(id).ok()??);
        let record = self.checked_history_record(record)?;
        self.reads += 1;
        if let (Some(acquisition), Some(started)) = (&mut self.acquisition, started) {
            acquisition.fallback_reads += 1;
            acquisition.fallback_read += started.elapsed();
        }
        Some(record)
    }
    fn build(&mut self, region: RegionId) -> Option<RegionRecord> {
        // A pin discovered while attaching can demand another floor. Abort
        // the tentative transition so its entire group publishes before retry.
        if let Some(owner) = self.index.group_owner(region.0) {
            self.group_needed = Some(owner);
            return None;
        }
        let (record, files) = match self
            .preload
            .as_ref()
            .and_then(|p| p.take(Job::Build(region)))
        {
            Some((record, files)) => {
                self.prepared += 1;
                if let Some(acquisition) = &mut self.acquisition {
                    acquisition.prepared_builds += 1;
                }
                (record.into_inner(), files)
            }
            None => {
                let started = self.acquisition.as_ref().map(|_| Instant::now());
                match self.package.build_region(self.seed, &self.index, region.0) {
                    Ok(built) => {
                        if let (Some(acquisition), Some(started)) = (&mut self.acquisition, started)
                        {
                            acquisition.fallback_builds += 1;
                            acquisition.fallback_build += started.elapsed();
                        }
                        built
                    }
                    Err(failure) => {
                        self.failure = Some(failure);
                        return None;
                    }
                }
            }
        };
        // Replaying this build needs exactly the files it read.
        self.need_files(files);
        Some(record)
    }
    fn unbuilt(&mut self, region: RegionId) -> Option<tor_simulation::UnbuiltRegion> {
        let unbuilt = match self.package.unbuilt_region(&self.index, region.0) {
            Ok(unbuilt) => unbuilt,
            Err(failure) => {
                self.failure = Some(failure);
                return None;
            }
        };
        // Declaring a generated region read its file; replay needs it too.
        if self.package.declaring_reads_file(region.0) {
            self.need_files([region.0]);
        }
        Some(unbuilt)
    }
}

/// A candidate command's view of the store: records it makes stay here
/// until the command publishes, and newly built regions are retained across
/// transition retries so preloaded builds are never discarded and rebuilt.
struct Pending<'a> {
    regions: &'a mut Regions,
    made: &'a mut Vec<(RecordId, Shared<RegionRecord>)>,
    built: &'a mut BTreeMap<RegionId, RegionRecord>,
}

impl RecordStore for Pending<'_> {
    fn can_prepare(&self, region: RegionId) -> bool {
        self.regions.can_prepare(region)
    }
    fn put(&mut self, id: RecordId, record: Shared<RegionRecord>) {
        self.made.push((id, record));
    }
    fn get(&mut self, id: RecordId) -> Option<Shared<RegionRecord>> {
        match self.made.iter().find(|(made, _)| *made == id) {
            Some((_, record)) => self.regions.checked_history_record(record.clone()),
            None => self.regions.get(id),
        }
    }
    fn build(&mut self, region: RegionId) -> Option<RegionRecord> {
        if let Some(cached) = self.built.get(&region) {
            return Some(cached.clone());
        }
        let record = self.regions.build(region)?;
        self.built.insert(region, record.clone());
        Some(record)
    }
    fn unbuilt(&mut self, region: RegionId) -> Option<tor_simulation::UnbuiltRegion> {
        self.regions.unbuilt(region)
    }
}

#[cfg(test)]
mod declaration_error_tests {
    use super::*;
    use crate::scenario_package;
    use std::path::Path;

    #[test]
    fn lazy_declaration_retains_the_generated_source_failure() {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios/tests/generated-filler");
        let source = scenario_package::load(&root, 42, None, false)
            .unwrap()
            .package
            .unwrap();
        let mut definitions = source.region_defs().unwrap();
        let region = definitions
            .iter_mut()
            .find(|region| region.id == 2)
            .unwrap();
        region.size = [24, 1, 1];
        region.anchors = BTreeMap::from([("west".into(), [0, 0, 0]), ("east".into(), [23, 0, 0])]);
        for portal in &mut region.portals {
            portal.at[1] = 0;
        }
        let recipe = region.generate.as_mut().unwrap();
        recipe.rooms = [1, 1];
        recipe.actors.as_mut().unwrap().count = [10, 10];
        recipe.items = None;
        let package = Arc::new(
            Package::from_parts_scripted(
                source.manifest.clone(),
                definitions,
                &source.rules_source,
                source.scripts.clone(),
            )
            .unwrap(),
        );
        let mut regions = Regions::new(package, 42, Streaming::default()).unwrap();
        let expected = regions
            .package
            .unbuilt_region(&regions.index, 2)
            .unwrap_err();
        assert!(
            expected.message.contains("capacity"),
            "{}",
            expected.message
        );
        assert!(regions.unbuilt(RegionId(2)).is_none());
        let failure = regions
            .failure
            .take()
            .expect("retain the precise source failure");
        assert_eq!(failure.code, expected.code);
        assert_eq!(failure.message, expected.message);
        assert!(
            regions.unsaved.is_empty(),
            "failed declaration must not pin source bytes"
        );
    }
}

#[cfg(test)]
mod boundary_progress_tests {
    use super::*;
    use tor_simulation::{theft::PreparationRegionBoundary, ActorId, IntentionId};

    fn boundary(actor: u64) -> PreparationRegionBoundary {
        PreparationRegionBoundary {
            actor: ActorId(actor),
            origin: Some(IntentionId(actor)),
            intention: Some(IntentionId(actor + 10)),
            started: 7,
            members: BTreeSet::from([RegionId(1), RegionId(2), RegionId(3)]),
        }
    }
    fn regions(ids: &[u64]) -> BTreeSet<RegionId> {
        ids.iter().copied().map(RegionId).collect()
    }

    #[test]
    fn repeated_preparation_lineage_requires_a_strict_missing_subset() {
        let mut progress = BoundaryProgress::default();
        let mut boundary = boundary(1);
        progress
            .preparation(&boundary, regions(&[1, 2, 3]))
            .unwrap();
        progress.preparation(&boundary, regions(&[1, 2])).unwrap();
        assert!(progress.preparation(&boundary, regions(&[1, 2])).is_err());
        assert!(progress.preparation(&boundary, regions(&[2, 3])).is_err());
        assert!(progress.preparation(&boundary, regions(&[3])).is_err());
        assert!(progress
            .preparation(&boundary, regions(&[1, 2, 3]))
            .is_err());
        // Changing claimed scope members must not reset the paid lineage guard.
        boundary.members = regions(&[1, 2, 3, 4]);
        assert!(progress
            .preparation(&boundary, regions(&[1, 2, 4]))
            .is_err());
        progress.preparation(&boundary, regions(&[2])).unwrap();
        assert!(progress.preparation(&boundary, BTreeSet::new()).is_err());
    }

    #[test]
    fn portable_light_progress_distinguishes_same_tick_geometry_and_rejects_stalls() {
        let mut progress = BoundaryProgress::default();
        let mut boundary = tor_simulation::LightRegionBoundary {
            tick: 7,
            required: regions(&[1, 2, 3]),
        };
        progress.light(&boundary, regions(&[2, 3])).unwrap();
        progress.light(&boundary, regions(&[3])).unwrap();
        assert!(progress.light(&boundary, regions(&[3])).is_err());
        assert!(progress.light(&boundary, regions(&[2])).is_err());
        progress.light(&boundary, BTreeSet::new()).unwrap();
        assert!(progress.light(&boundary, BTreeSet::new()).is_err());
        boundary.required = regions(&[1, 4]);
        progress.light(&boundary, regions(&[4])).unwrap();
        boundary.tick = 8;
        progress.light(&boundary, regions(&[4])).unwrap();
    }

    #[test]
    fn population_then_distinct_preparations_can_share_a_tick_without_reentry() {
        let mut progress = BoundaryProgress::default();
        progress.population(7).unwrap();
        progress
            .preparation(&boundary(1), regions(&[1, 2]))
            .unwrap();
        progress
            .preparation(&boundary(2), regions(&[1, 2]))
            .unwrap();
        // The intervening preparation cannot hide a repeated population entry.
        assert!(progress.population(7).is_err());
        assert!(progress.population(6).is_err());
        progress.population(8).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_are_released_when_a_command_crosses_a_release_period() {
        let streaming = |release_every| Streaming {
            active_radius: 1,
            load_radius: 2,
            release_every,
        };
        let scheduled = streaming(1000);
        assert_eq!(scheduled.residency_for(100, 900), Residency::Grow);
        assert_eq!(scheduled.residency_for(950, 1050), Residency::Release);
        assert_eq!(scheduled.residency_for(1000, 1999), Residency::Grow);
        assert_eq!(streaming(0).residency_for(100, 101), Residency::Release);
        // A settlement inside a command, before its clock moves, only grows
        // unless every command releases.
        assert_eq!(scheduled.residency_for(1000, 1000), Residency::Grow);
        assert_eq!(streaming(0).residency_for(1000, 1000), Residency::Release);
        assert_eq!(Streaming::default().release_every, RELEASE_EVERY);
    }

    #[test]
    fn the_release_period_is_a_required_setting() {
        let missing = serde_json::from_str::<Streaming>(r#"{"active_radius":1,"load_radius":2}"#);
        assert!(missing.is_err());
        let streaming = Streaming::default();
        let text = serde_json::to_string(&streaming).unwrap();
        assert_eq!(serde_json::from_str::<Streaming>(&text).unwrap(), streaming);
    }
}
