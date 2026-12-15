//! Derived reuse for residency settlement. Neither cache is saved, compared
//! or ordered as gameplay; a missing or reset entry only costs a recomputation.
use crate::floor_activation::ActivationClosureWitness;
use crate::mutation_frame::EntityMutationIdentity;
use crate::region_contributions::RegionContributions;
use crate::streaming::{PinCache, PinWork, RegionTransition};
use crate::{ActorId, Game};
use std::cell::RefCell;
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

/// The last per-command planning settlement and exactly what it read, with
/// the latest state it is known to hold for. A reuse proves the record still
/// holds and moves this anchor forward, so each check reads only the changes
/// since the previous one rather than everything since the last settlement.
#[derive(Clone, Default)]
pub(crate) struct SettleMemo(CacheCell<Option<(Proven, Shared<SettleRecord>)>>);

/// The latest state a settlement is proven for: its mutation identity and
/// the contribution index read there. Reading the same edges is an
/// equality, so a later index proven to read as this one reads as the
/// index the settlement was computed from.
#[derive(Clone)]
pub(crate) struct Proven {
    pub(crate) identity: EntityMutationIdentity,
    pub(crate) index: RegionContributions,
}

struct SettleRecord {
    proposed: RegionTransition,
    /// Every optional-preparation answer the settlement asked for.
    policy: BTreeMap<RegionId, bool>,
    points: RegionTransition,
    /// Hold owners whose books were read, and the peers they named.
    holds: BTreeSet<ActorId>,
    activation: Option<ActivationClosureWitness>,
    /// The complete ordinary sets and the supplemental closure rooted in them.
    ordinary: RegionTransition,
    supplemental: BTreeSet<RegionId>,
    settled: RegionTransition,
    work: PinWork,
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

    /// The host's per-command planning query. It answers from the previous
    /// settlement when nothing that settlement read has changed, which is the
    /// usual case after an action that moved no residency pin.
    pub(crate) fn settle_planned(
        &self,
        proposed: &RegionTransition,
        can_prepare: &dyn Fn(RegionId) -> bool,
    ) -> (RegionTransition, PinWork) {
        let previous = self.lifecycle.settled.0.lock().clone();
        let index = self.region_contributions();
        if let Some((now, record)) = previous
            .filter(|(_, record)| record.proposed == *proposed)
            .and_then(|(anchor, record)| {
                self.settle_reads_as(&anchor, &record, &index, can_prepare)
                    .map(|now| (now, record))
            })
        {
            crate::diagnostics::region_settle_reuse();
            let proven = Proven {
                identity: now,
                index,
            };
            *self.lifecycle.settled.0.lock() = Some((proven, record.clone()));
            #[cfg(debug_assertions)]
            {
                let fresh = crate::diagnostics::uncounted(|| {
                    self.settle_counted_in(proposed, &mut PinCache::default(), can_prepare)
                });
                assert_eq!(
                    fresh,
                    (record.settled.clone(), record.work),
                    "a reused planning settlement diverged from a fresh one"
                );
            }
            return (record.settled.clone(), record.work);
        }
        let policy = RefCell::new(BTreeMap::new());
        let recording = |region| {
            let answer = can_prepare(region);
            policy.borrow_mut().insert(region, answer);
            answer
        };
        let mut cache = PinCache::with_contributions(index);
        let (settled, work) = self.settle_counted_in(proposed, &mut cache, &recording);
        let (ordinary, supplemental) = cache.supplemental.take().expect("settled supplements");
        let holds = cache
            .hold_regions
            .values()
            .flatten()
            .chain(cache.hold_owners.keys())
            .chain(cache.hold_owners.values().flatten())
            .copied()
            .collect();
        let proven = Proven {
            identity: self.mutation_identity(),
            index: cache.contributions.take().expect("indexed settlement"),
        };
        *self.lifecycle.settled.0.lock() = Some((
            proven,
            Shared::new(SettleRecord {
                proposed: proposed.clone(),
                policy: policy.into_inner(),
                points: cache.points.take().unwrap_or_default(),
                holds,
                activation: self.activation_closure_witness(),
                ordinary,
                supplemental,
                settled: settled.clone(),
                work,
            }),
        ));
        (settled, work)
    }

    /// Whether settling `record.proposed` now reads what it read when last
    /// proven at `anchor`, so it settles to the same sets with the same work.
    /// Returns the identity it is now proven for. Settlement reads, besides
    /// the proposed sets:
    ///
    /// - the world (links, overlaps, traps), content, spatial scopes,
    ///   residency and light emitters, each a global mutation fact;
    /// - optional-preparation answers, asked again;
    /// - the floor-activation closure, by identity;
    /// - hold books of owners in loaded regions and their peers' regions;
    /// - contribution buckets, compared where replaced;
    /// - reference-point pins and the supplemental closure, recomputed, since
    ///   they read clocks, plans and other actors' bodies.
    fn settle_reads_as(
        &self,
        anchor: &Proven,
        record: &SettleRecord,
        index: &RegionContributions,
        can_prepare: &dyn Fn(RegionId) -> bool,
    ) -> Option<EntityMutationIdentity> {
        let frame = self.mutation_frame_since(&anchor.identity)?;
        // Linked regions and overlaps read the world and are not recomputed.
        // Every other global fact is read only through what is recomputed or
        // compared below: the contribution index rebuilds on any global
        // change, and points, scopes and the supplemental closure are reread.
        if frame.globals.world_changed {
            return None;
        }
        if !self.activation_closure_matches(&record.activation)
            || record
                .policy
                .iter()
                .any(|(region, answer)| can_prepare(*region) != *answer)
        {
            return None;
        }
        // An edited actor may have joined, left or moved within the hold graph.
        if frame.actors.iter().any(|id| {
            record.holds.contains(id)
                || self
                    .actors
                    .get(id)
                    .is_some_and(|actor| actor.holds.has_links())
        }) {
            return None;
        }
        (index.reads_as(&anchor.index, self, &record.settled)
            && self.point_requirements(can_prepare) == record.points
            && self.supplemental_loaded(&record.ordinary) == record.supplemental)
            .then_some(frame.to)
    }
}

#[cfg(test)]
#[path = "settle_memo_tests.rs"]
mod tests;
