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

impl PartialEq for ObserverFootprints {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for ObserverFootprints {}

impl ObserverFootprints {
    fn lock(&self) -> std::sync::MutexGuard<'_, FootprintIndex> {
        self.0.lock().expect("observer footprints")
    }
}

#[derive(Debug, Default)]
struct FootprintIndex {
    generation: Option<Generation>,
    entries: BTreeMap<ActorId, Footprint>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Generation {
    world: tor_world::PerceptionSnapshot,
    emitters: crate::portable_light::EmitterSignature,
}

#[derive(Debug)]
struct Footprint {
    stamp: MutationStamp,
    selected: bool,
    regions: Arc<BTreeSet<RegionId>>,
}

/// What changed since a base, localized to regions where possible.
#[derive(Debug, Default)]
pub(crate) struct ChangeScope {
    /// Observers affected whatever their footprint.
    pub(crate) observers: BTreeSet<ActorId>,
    /// Regions where something an observer can perceive changed.
    pub(crate) regions: BTreeSet<RegionId>,
}

/// An earlier publication that later changes are measured from. It holds
/// mutation cursors, not the actor and item tables, so keeping it never makes
/// later writes copy them. A derived witness, never state.
#[derive(Clone, Debug)]
pub(crate) struct ChangeBase {
    generation: Generation,
    hostility: BTreeMap<String, BTreeSet<String>>,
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
    /// Whether `observer`'s recorded footprint proves that nothing in
    /// `regions` can reach its perception. False whenever that is unproven:
    /// without a current entry, for a hallucinating observer, whose
    /// projection follows its clock, and across planes, whose perception
    /// reaches actors outside footprints.
    pub(crate) fn excludes(&self, observer: ActorId, regions: &BTreeSet<RegionId>) -> bool {
        self.current
            && self.index.entries.get(&observer).is_some_and(|entry| {
                Some(entry.stamp) == self.game.actors.mutation_stamp(&observer)
                    && entry.selected == (self.game.combat.selected == Some(observer))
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
        let view = self.footprint_view();
        observers
            .iter()
            .copied()
            .filter(|id| scope.observers.contains(id) || !view.excludes(*id, &scope.regions))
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
            let Some(stamp) = self.actors.mutation_stamp(&observer) else {
                continue;
            };
            let regions = self
                .scene_snapshot_shared(observer)?
                .footprint_regions(self);
            noted.push((observer, stamp, regions));
        }
        let mut index = self.lifecycle.footprints.lock();
        if index.generation.as_ref() != Some(&generation) {
            index.entries.clear();
            index.generation = Some(generation);
        }
        for (observer, stamp, regions) in noted {
            let Some(regions) = regions else {
                index.entries.remove(&observer);
                continue;
            };
            index.entries.insert(
                observer,
                Footprint {
                    stamp,
                    selected: self.combat.selected == Some(observer),
                    regions,
                },
            );
        }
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
        let mut subjects: BTreeSet<ActorId> = actor_changes.keys().copied().collect();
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
