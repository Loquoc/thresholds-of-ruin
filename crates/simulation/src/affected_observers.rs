//! What one candidate transition changed, and which observers it can affect.
//!
//! An observer's commit-time projection reads its own actor payload, World
//! perception, light emitters, and the actors, events and items located in the
//! regions its scene and local awareness reach: its footprint. A transition
//! that changes none of these for an observer leaves its scene, event
//! receipts, projection validation and navigation inputs unchanged, so commit
//! work for it can be skipped.
//!
//! Footprints are a derived cache, shared between clones like the scene cache.
//! Each entry is valid only for the observer's exact actor publication, its
//! selection, and one World perception and emitter generation. Entries are
//! never persisted, compared as game state or ordered as gameplay. Anything
//! without a valid entry, and any change this module cannot localize, makes
//! the observer affected: the index can only remove work.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use tor_world::RegionId;

use crate::actor_store::{ActorMutation, BodyPlacement};
use crate::mutation::{MutationCursor, MutationStamp};
use crate::{ActorId, Game, ItemLocation};

/// Derived per-observer footprints; see the module documentation.
#[derive(Clone, Debug, Default)]
pub(crate) struct ObserverFootprints(Arc<Mutex<FootprintIndex>>);

impl ObserverFootprints {
    fn lock(&self) -> std::sync::MutexGuard<'_, FootprintIndex> {
        self.0.lock().expect("observer footprints")
    }
}

#[derive(Debug, Default)]
struct FootprintIndex {
    generation: Option<Generation>,
    entries: BTreeMap<ActorId, Footprint>,
    /// Each region's observers whose footprint contains it: exactly the
    /// inverse of `entries`, changed only with it.
    by_region: BTreeMap<RegionId, BTreeSet<ActorId>>,
}

impl FootprintIndex {
    fn clear(&mut self) {
        self.entries.clear();
        self.by_region.clear();
    }

    fn remove(&mut self, observer: ActorId) {
        let Some(old) = self.entries.remove(&observer) else {
            return;
        };
        for region in old.regions.iter() {
            let observers = self
                .by_region
                .get_mut(region)
                .expect("indexed footprint region");
            assert!(observers.remove(&observer), "indexed footprint observer");
            if observers.is_empty() {
                self.by_region.remove(region);
            }
        }
    }

    fn insert(&mut self, observer: ActorId, footprint: Footprint) {
        // Most refreshes keep the same regions: only the stamp and selection
        // change, and the region index is already right.
        if let Some(old) = self.entries.get_mut(&observer) {
            if old.regions == footprint.regions {
                *old = footprint;
                return;
            }
        }
        self.remove(observer);
        for region in footprint.regions.iter() {
            self.by_region.entry(*region).or_default().insert(observer);
        }
        self.entries.insert(observer, footprint);
    }

    /// Observers whose footprint contains any of `regions`, ascending.
    fn touching(&self, regions: &BTreeSet<RegionId>) -> Vec<ActorId> {
        let mut observers: Vec<ActorId> = regions
            .iter()
            .filter_map(|region| self.by_region.get(region))
            .flatten()
            .copied()
            .collect();
        observers.sort_unstable();
        observers.dedup();
        observers
    }

    #[cfg(any(test, debug_assertions))]
    fn assert_inverse(&self) {
        let mut expected: BTreeMap<RegionId, BTreeSet<ActorId>> = BTreeMap::new();
        for (observer, entry) in &self.entries {
            for region in entry.regions.iter() {
                expected.entry(*region).or_default().insert(*observer);
            }
        }
        assert_eq!(
            self.by_region, expected,
            "footprint region index is the inverse of entries"
        );
    }
}

/// Visits one ordered map at ascending keys, stepping forward a few entries
/// before seeking afresh, so dense and sparse key sequences both stay cheap.
struct OrderedProbe<'m, V> {
    map: &'m BTreeMap<ActorId, V>,
    iter: std::collections::btree_map::Range<'m, ActorId, V>,
    next: Option<(&'m ActorId, &'m V)>,
}

impl<'m, V> OrderedProbe<'m, V> {
    fn new(map: &'m BTreeMap<ActorId, V>) -> Self {
        let mut iter = map.range(..);
        let next = iter.next();
        Self { map, iter, next }
    }

    /// The value at `key`; keys must not decrease between calls.
    fn get(&mut self, key: ActorId) -> Option<&'m V> {
        for _ in 0..4 {
            match self.next {
                Some((at, _)) if *at < key => self.next = self.iter.next(),
                _ => break,
            }
        }
        if matches!(self.next, Some((at, _)) if *at < key) {
            self.iter = self.map.range(key..);
            self.next = self.iter.next();
        }
        match self.next {
            Some((at, value)) if *at == key => Some(value),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Generation {
    world: tor_world::PerceptionSnapshot,
    emitters: crate::portable_light::EmitterSignature,
}

#[derive(Debug)]
struct Footprint {
    stamp: MutationStamp,
    /// See [`crate::actor_store::ActorStore::substance_stamp`].
    substance: MutationStamp,
    selected: bool,
    regions: Arc<BTreeSet<RegionId>>,
}

/// Observers a footprint view excluded, in identity order.
#[derive(Debug, Default)]
pub(crate) struct Excluded(Vec<ActorId>);

impl Excluded {
    pub(crate) fn contains(&self, observer: ActorId) -> bool {
        self.0.binary_search(&observer).is_ok()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = ActorId> + '_ {
        self.0.iter().copied()
    }
}

/// What changed since a base, localized to regions where possible.
#[derive(Debug, Default)]
pub(crate) struct ChangeScope {
    /// Observers affected whatever their footprint.
    pub(crate) observers: BTreeSet<ActorId>,
    /// Regions where something an observer can perceive changed.
    pub(crate) regions: BTreeSet<RegionId>,
}

/// Whether a change scope's reader reads actors' awareness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AwarenessReads {
    Read,
    Ignored,
}

/// An earlier publication that later changes are measured from. It holds
/// mutation cursors, not the actor and item tables, so keeping it never makes
/// later writes copy them. A derived witness, never state.
#[derive(Clone, Debug)]
pub(crate) struct ChangeBase {
    generation: Generation,
    hostility: crate::combat::Hostility,
    content: Arc<crate::creatures::Content>,
    selected: Option<ActorId>,
    actors: MutationCursor<ActorId, ActorMutation>,
    items: MutationCursor<crate::ItemId, crate::item_store::ItemMutation>,
}

/// Footprint lookups for one game under one lock and generation check. Do
/// not record footprints while a view is held.
pub(crate) struct FootprintView<'a> {
    game: &'a Game,
    index: std::sync::MutexGuard<'a, FootprintIndex>,
    current: bool,
}

impl FootprintView<'_> {
    /// The members of `candidates` that [`FootprintView::excludes`] excludes
    /// from `regions`, found together: one pass over the entries and actor
    /// stamps in identity order, and the region index instead of each
    /// footprint's regions. Only an observer that was not hallucinating has an
    /// entry, and every actor edit renews its stamp, so a matching stamp
    /// proves it still is not. Debug builds compare it with `excludes`.
    pub(crate) fn excluded(
        &self,
        candidates: impl IntoIterator<Item = ActorId>,
        regions: &BTreeSet<RegionId>,
    ) -> Excluded {
        self.excluded_reading(candidates, regions, AwarenessReads::Read)
    }

    /// [`FootprintView::excluded`] for a reader that never reads awareness:
    /// an observer whose only edits since its footprint were awareness-only
    /// still matches it. Such an edit changes neither its footprint nor its
    /// hallucination.
    pub(crate) fn excluded_reading(
        &self,
        candidates: impl IntoIterator<Item = ActorId>,
        regions: &BTreeSet<RegionId>,
        awareness: AwarenessReads,
    ) -> Excluded {
        let mut candidates: Vec<ActorId> = candidates.into_iter().collect();
        if !candidates.is_sorted() {
            candidates.sort_unstable();
        }
        candidates.dedup();
        let mut excluded = Vec::with_capacity(candidates.len());
        if self.current {
            let touching = self.index.touching(regions);
            let mut touching = touching.iter().copied().peekable();
            let mut entries = OrderedProbe::new(&self.index.entries);
            let mut stamps = OrderedProbe::new(self.game.actors.mutation_stamp_table());
            let selected = self.game.combat.selected;
            for &observer in &candidates {
                while touching.next_if(|other| *other < observer).is_some() {}
                if touching.peek() == Some(&observer) {
                    continue;
                }
                let Some(entry) = entries.get(observer) else {
                    continue;
                };
                let same = match awareness {
                    AwarenessReads::Read => stamps.get(observer) == Some(&entry.stamp),
                    AwarenessReads::Ignored => {
                        self.game.actors.substance_stamp(&observer) == Some(entry.substance)
                    }
                };
                if same && entry.selected == (selected == Some(observer)) {
                    excluded.push(observer);
                }
            }
        }
        #[cfg(debug_assertions)]
        crate::diagnostics::uncounted(|| {
            let expected: Vec<ActorId> = candidates
                .iter()
                .copied()
                .filter(|observer| self.excludes_reading(*observer, regions, awareness))
                .collect();
            assert_eq!(
                excluded, expected,
                "batched footprint exclusion is canonical"
            );
        });
        Excluded(excluded)
    }

    /// Whether `observer`'s recorded footprint proves that nothing in
    /// `regions` can reach its perception. False whenever that is unproven:
    /// without a current entry, for a hallucinating observer, whose
    /// projection follows its clock, and across planes, whose perception
    /// reaches actors outside footprints.
    /// The canonical per-observer check behind [`FootprintView::excluded`].
    #[cfg(test)]
    pub(crate) fn excludes(&self, observer: ActorId, regions: &BTreeSet<RegionId>) -> bool {
        self.excludes_reading(observer, regions, AwarenessReads::Read)
    }

    /// [`FootprintView::excludes`] for a reader of the given kind.
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn excludes_reading(
        &self,
        observer: ActorId,
        regions: &BTreeSet<RegionId>,
        awareness: AwarenessReads,
    ) -> bool {
        self.current
            && self.index.entries.get(&observer).is_some_and(|entry| {
                let same = match awareness {
                    AwarenessReads::Read => {
                        Some(entry.stamp) == self.game.actors.mutation_stamp(&observer)
                    }
                    AwarenessReads::Ignored => {
                        Some(entry.substance) == self.game.actors.substance_stamp(&observer)
                    }
                };
                same && entry.selected == (self.game.combat.selected == Some(observer))
                    && entry.regions.is_disjoint(regions)
            })
            && self.game.actors.get(&observer).is_some_and(|actor| {
                crate::hallucination_clock::hallucination_instance(actor).is_none()
            })
    }
}

impl Game {
    /// The subsequence of `observers` whose commit-time projection may differ
    /// between `before` and this game. Order is preserved. An observer is left
    /// out only when its footprint proves nothing it can perceive changed.
    pub fn affected_observers(&self, before: &Game, observers: &[ActorId]) -> Vec<ActorId> {
        let _span = crate::diagnostics::spans::span("affected_observers");
        let Some(scope) = self.change_scope(before) else {
            return observers.to_vec();
        };
        let excluded = self
            .footprint_view()
            .excluded(observers.iter().copied(), &scope.regions);
        observers
            .iter()
            .copied()
            .filter(|id| scope.observers.contains(id) || !excluded.contains(*id))
            .collect()
    }

    /// Record the footprints of `observers` from their current ordinary
    /// scenes. Call it for observers that were fully processed, so later
    /// transitions can skip them while nothing in their footprint changes.
    pub fn note_observer_footprints(
        &self,
        observers: impl IntoIterator<Item = ActorId>,
    ) -> Result<(), crate::GameError> {
        let generation = self.footprint_generation();
        let mut noted = Vec::new();
        for observer in observers {
            let (Some(stamp), Some(substance)) = (
                self.actors.mutation_stamp(&observer),
                self.actors.substance_stamp(&observer),
            ) else {
                continue;
            };
            let stamp = (stamp, substance);
            // A hallucinating observer's projection follows its clock, so it
            // keeps no footprint.
            if self.actors.get(&observer).is_some_and(|actor| {
                crate::hallucination_clock::hallucination_instance(actor).is_some()
            }) {
                noted.push((observer, stamp, None));
                continue;
            }
            let regions = self
                .scene_snapshot_shared(observer)?
                .footprint_regions(self);
            noted.push((observer, stamp, regions));
        }
        let mut index = self.lifecycle.footprints.lock();
        if index.generation.as_ref() != Some(&generation) {
            index.clear();
            index.generation = Some(generation);
        }
        for (observer, (stamp, substance), regions) in noted {
            let Some(regions) = regions else {
                index.remove(observer);
                continue;
            };
            index.insert(
                observer,
                Footprint {
                    stamp,
                    substance,
                    selected: self.combat.selected == Some(observer),
                    regions,
                },
            );
        }
        #[cfg(debug_assertions)]
        index.assert_inverse();
        Ok(())
    }

    pub(crate) fn footprint_view(&self) -> FootprintView<'_> {
        let generation = self.footprint_generation();
        let index = self.lifecycle.footprints.lock();
        let current = self.planes.is_none() && index.generation.as_ref() == Some(&generation);
        FootprintView {
            game: self,
            index,
            current,
        }
    }

    fn footprint_generation(&self) -> Generation {
        Generation {
            world: self.world.perception_snapshot(),
            emitters: self.emitter_signature(),
        }
    }

    /// Actors whose payload may differ between `before` and this game, as
    /// the actor mutation ledger records them. `None` when the ledger cannot
    /// connect the two games.
    pub fn actors_changed_since(&self, before: &Game) -> Option<BTreeSet<ActorId>> {
        let changes = self
            .actors
            .changes_since(&before.actors.mutation_cursor())?;
        Some(changes.into_keys().collect())
    }

    /// This publication as a base for [`Game::changes_since_base`].
    pub(crate) fn change_base(&self) -> ChangeBase {
        ChangeBase {
            generation: self.footprint_generation(),
            hostility: self.combat.hostility.clone(),
            content: self.content.clone(),
            selected: self.combat.selected,
            actors: self.actors.mutation_cursor(),
            items: self.items.mutation_cursor(),
        }
    }

    /// `None` when the transition changed something this module does not
    /// localize, so every observer is affected.
    fn change_scope(&self, before: &Game) -> Option<ChangeScope> {
        let (participants, spatial_owners) = self.event_extension_subjects()?;
        let mut scope = self.changes_since_base(&before.change_base(), participants)?;
        scope.observers.extend(spatial_owners);
        Some(scope)
    }

    /// Actor, item and selection changes since `base`, localized to the
    /// regions changed bodies and ground items occupied before and after;
    /// `extra` names further changed actors. `None` when World perception,
    /// emitters, hostility or content changed, or when the ledgers cannot
    /// connect `base` to this game.
    pub(crate) fn changes_since_base(
        &self,
        base: &ChangeBase,
        extra: impl IntoIterator<Item = ActorId>,
    ) -> Option<ChangeScope> {
        self.changes_since_base_reading(base, extra, AwarenessReads::Read)
    }

    /// [`Game::changes_since_base`] for a reader that never reads awareness:
    /// an actor whose every publication since `base` was an awareness-only
    /// edit is unchanged for it, and such an edit moves no body.
    pub(crate) fn changes_since_base_ignoring_awareness(
        &self,
        base: &ChangeBase,
    ) -> Option<ChangeScope> {
        self.changes_since_base_reading(base, [], AwarenessReads::Ignored)
    }

    fn changes_since_base_reading(
        &self,
        base: &ChangeBase,
        extra: impl IntoIterator<Item = ActorId>,
        awareness: AwarenessReads,
    ) -> Option<ChangeScope> {
        if self.footprint_generation() != base.generation
            || self.combat.hostility != base.hostility
            || !Arc::ptr_eq(&self.content, &base.content)
        {
            return None;
        }
        let mut scope = ChangeScope::default();
        // Selection is a scene input outside the actor payload.
        if self.combat.selected != base.selected {
            scope.observers.extend(self.combat.selected);
            scope.observers.extend(base.selected);
        }
        let actor_changes = self.actors.changes_since(&base.actors)?;
        let mut subjects: BTreeSet<ActorId> = actor_changes
            .iter()
            .filter(|(_, change)| awareness == AwarenessReads::Read || !change.awareness_only)
            .map(|(&id, _)| id)
            .collect();
        subjects.extend(extra);
        for change in self.items.changes_since(&base.items)?.into_values() {
            for location in [change.before, change.after].into_iter().flatten() {
                match location {
                    ItemLocation::Ground(at) => {
                        scope.regions.insert(at.region);
                    }
                    ItemLocation::Carried(owner) => {
                        subjects.insert(owner);
                    }
                }
            }
        }
        for id in subjects {
            scope.observers.insert(id);
            // Where the body stands now, and where it stood at the base when
            // it changed since; an unchanged subject stands where it stood.
            self.extend_body_regions(id, &mut scope.regions);
            let before = actor_changes
                .get(&id)
                .and_then(|change| change.before.as_ref());
            if let Some(before) = before {
                self.extend_placement_regions(before, &mut scope.regions);
            }
        }
        Some(scope)
    }

    /// Regions of every cell `id`'s body occupies, or of its reference cell
    /// when the body does not resolve.
    pub(crate) fn extend_body_regions(&self, id: ActorId, regions: &mut BTreeSet<RegionId>) {
        if let Some(actor) = self.actors.get(&id) {
            self.extend_placement_regions(&BodyPlacement::of(actor), regions);
        }
    }

    /// Regions of every cell a body at `placement` occupies in this game's
    /// World, or of its reference cell when the body does not resolve.
    fn extend_placement_regions(
        &self,
        placement: &BodyPlacement,
        regions: &mut BTreeSet<RegionId>,
    ) {
        regions.insert(placement.location.region);
        let cells = self.body_cells(placement.location, placement.orientation, &placement.body);
        regions.extend(cells.into_iter().flatten().map(|(at, _)| at.region));
    }
}

#[cfg(test)]
#[path = "affected_observers_tests.rs"]
mod tests;
