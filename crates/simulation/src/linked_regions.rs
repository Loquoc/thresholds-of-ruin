//! Each region's linked regions, derived from the world for residency
//! settlement. Never saved, compared or ordered as gameplay; a missing or
//! reset entry only costs a recomputation.
use crate::Game;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tor_world::{CacheCell, RegionId, Shared, SharedIdentity, World};

/// Each region's linked regions under one world allocation, shared by every
/// copy of a game. Links are a function of the world alone; whether an
/// optional link can be prepared is the caller's policy, applied on each use.
#[derive(Clone, Default)]
pub(crate) struct LinkedRegionCache(Arc<CacheCell<Option<LinkedEntries>>>);

struct LinkedEntries {
    world: SharedIdentity<World>,
    regions: BTreeMap<RegionId, Shared<Links>>,
}

struct Links {
    /// Links movement or geometry can already cross.
    required: Vec<RegionId>,
    /// Structural links a store may decline to prepare.
    optional: Vec<RegionId>,
}

impl Game {
    /// Add `region`'s required links, and the optional ones `can_prepare` allows.
    pub(crate) fn prepared_linked_regions(
        &self,
        region: RegionId,
        can_prepare: &dyn Fn(RegionId) -> bool,
        out: &mut BTreeSet<RegionId>,
    ) {
        let links = {
            let mut cache = self.lifecycle.linked_regions.0.lock();
            if !cache
                .as_ref()
                .is_some_and(|entries| entries.world.matches(&self.world))
            {
                *cache = Some(LinkedEntries {
                    world: self.world.weak_identity(),
                    regions: BTreeMap::new(),
                });
            }
            cache
                .as_mut()
                .expect("entries for this world")
                .regions
                .entry(region)
                .or_insert_with(|| {
                    crate::diagnostics::linked_region_build();
                    let required = self.world.required_linked_regions(region);
                    let (required, optional) = self
                        .world
                        .linked_regions(region)
                        .into_iter()
                        .partition(|id| required.contains(id));
                    Shared::new(Links { required, optional })
                })
                .clone()
        };
        out.extend(links.required.iter().copied());
        out.extend(links.optional.iter().copied().filter(|id| can_prepare(*id)));
    }
}

#[cfg(test)]
#[path = "settlement_planning_tests.rs"]
mod tests;
