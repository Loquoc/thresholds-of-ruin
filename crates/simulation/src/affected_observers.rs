//! Which observers one candidate transition can affect.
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

use crate::mutation::MutationStamp;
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

/// What one transition changed, localized to regions where possible.
#[derive(Debug, Default)]
struct ChangeScope {
    /// Observers affected whatever their footprint.
    observers: BTreeSet<ActorId>,
    /// Regions where something an observer can perceive changed.
    regions: BTreeSet<RegionId>,
}

impl Game {
    /// The subsequence of `observers` whose commit-time projection may differ
    /// between `before` and this game. Order is preserved. An observer is left
    /// out only when its footprint proves nothing it can perceive changed.
    pub fn affected_observers(&self, before: &Game, observers: &[ActorId]) -> Vec<ActorId> {
        let _span = crate::diagnostics::spans::span("affected_observers");
        let generation = self.footprint_generation();
        let Some(scope) = self.change_scope(before, &generation) else {
            return observers.to_vec();
        };
        let index = self.lifecycle.footprints.lock();
        let current = index.generation.as_ref() == Some(&generation);
        observers
            .iter()
            .copied()
            .filter(|id| {
                if !current || scope.observers.contains(id) {
                    return true;
                }
                let Some(entry) = index.entries.get(id) else {
                    return true;
                };
                Some(entry.stamp) != self.actors.mutation_stamp(id)
                    || entry.selected != (self.combat.selected == Some(*id))
                    || !entry.regions.is_disjoint(&scope.regions)
            })
            .collect()
    }

    /// Record `observer`'s footprint from its current ordinary scene. Call it
    /// for observers that were fully processed, so the next transition can
    /// skip them when nothing in their footprint changes.
    pub fn note_observer_footprint(&self, observer: ActorId) -> Result<(), crate::GameError> {
        let Some(stamp) = self.actors.mutation_stamp(&observer) else {
            return Ok(());
        };
        let scene = self.scene_snapshot_shared(observer)?;
        let generation = self.footprint_generation();
        let mut index = self.lifecycle.footprints.lock();
        if index.generation.as_ref() != Some(&generation) {
            index.entries.clear();
            index.generation = Some(generation);
        }
        let Some(regions) = scene.footprint_regions(self) else {
            index.entries.remove(&observer);
            return Ok(());
        };
        index.entries.insert(
            observer,
            Footprint {
                stamp,
                selected: self.combat.selected == Some(observer),
                regions,
            },
        );
        Ok(())
    }

    fn footprint_generation(&self) -> Generation {
        Generation {
            world: self.world.perception_snapshot(),
            emitters: self.emitter_signature(),
        }
    }

    /// `None` when the transition changed something this module does not
    /// localize, so every observer is affected.
    fn change_scope(&self, before: &Game, generation: &Generation) -> Option<ChangeScope> {
        if generation.world != before.world.perception_snapshot()
            || generation.emitters != before.emitter_signature()
            || self.combat.hostility != before.combat.hostility
            || !Arc::ptr_eq(&self.content, &before.content)
        {
            return None;
        }
        let mut scope = ChangeScope::default();
        // Selection is a scene input outside the actor payload.
        if self.combat.selected != before.combat.selected {
            scope.observers.extend(self.combat.selected);
            scope.observers.extend(before.combat.selected);
        }
        let mut subjects: BTreeSet<ActorId> = self
            .actors
            .changes_since(&before.actors.mutation_cursor())?
            .into_keys()
            .collect();
        for change in self
            .items
            .changes_since(&before.items.mutation_cursor())?
            .into_values()
        {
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
        let (participants, spatial_owners) = self.event_extension_subjects()?;
        subjects.extend(participants);
        scope.observers.extend(spatial_owners);
        // A hallucinating observer's projection follows its clock, which
        // moves without publishing its payload.
        for (id, actor) in self.actors.iter() {
            if crate::hallucination_clock::hallucination_instance(actor).is_some()
                || before
                    .actors
                    .get(id)
                    .and_then(crate::hallucination_clock::hallucination_instance)
                    .is_some()
            {
                scope.observers.insert(*id);
            }
        }
        for id in subjects {
            scope.observers.insert(id);
            for game in [self, before] {
                game.extend_body_regions(id, &mut scope.regions);
            }
        }
        Some(scope)
    }

    /// Regions of every cell `id`'s body occupies, or of its reference cell
    /// when the body does not resolve.
    fn extend_body_regions(&self, id: ActorId, regions: &mut BTreeSet<RegionId>) {
        let Some(actor) = self.actors.get(&id) else {
            return;
        };
        regions.insert(actor.location.region);
        if let Some(cells) = self.body_cells(actor.location, actor.orientation, &actor.body) {
            regions.extend(cells.into_iter().map(|(at, _)| at.region));
        }
    }
}

#[cfg(test)]
#[path = "affected_observers_tests.rs"]
mod tests;
