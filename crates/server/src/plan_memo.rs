//! Reuse of region horizon plans.
//!
//! A [`HorizonPlan`] depends only on the catalog, which never changes after it
//! is built, and on the plan's roots, hop count and active set. Every command
//! asks for the same few plans: one per reference point at each radius, and the
//! loaded set's one-hop preload. Equal inputs always give an equal plan, work
//! counts included, so a kept plan is returned in place of a fresh walk.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use tor_world::RegionId;

use crate::region_streaming::{HorizonPlan, RegionCatalog};
use crate::Failure;

/// Distinct inputs kept before the memo starts over. Reference points move
/// a few regions at a time, so a turn needs only a handful.
pub(crate) const CAPACITY: usize = 256;

/// Plans already walked, by their inputs. Cloning gives an empty memo: kept
/// plans are derived data, not state.
#[derive(Default)]
pub(crate) struct PlanMemo {
    memo: Mutex<Memo>,
}

#[derive(Default)]
struct Memo {
    /// Inputs by hash; a bucket holds every input with that hash.
    buckets: HashMap<u64, Vec<Entry>>,
    len: usize,
    /// Plans walked rather than reused, for tests.
    walked: u64,
}

struct Entry {
    roots: BTreeSet<RegionId>,
    hops: usize,
    active: BTreeSet<RegionId>,
    plan: Arc<HorizonPlan>,
}

impl Entry {
    fn is(&self, roots: &BTreeSet<RegionId>, hops: usize, active: &BTreeSet<RegionId>) -> bool {
        self.hops == hops && &self.roots == roots && &self.active == active
    }
}

impl Clone for PlanMemo {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for PlanMemo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let memo = self.lock();
        f.debug_struct("PlanMemo")
            .field("len", &memo.len)
            .field("walked", &memo.walked)
            .finish()
    }
}

/// Multiply-rotate over the inputs. The hash only picks a bucket; entries are
/// compared in full.
fn key(roots: &BTreeSet<RegionId>, hops: usize, active: &BTreeSet<RegionId>) -> u64 {
    const K: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut hash = (hops as u64).wrapping_mul(K);
    let mut mix = |value: u64| hash = (hash.rotate_left(5) ^ value).wrapping_mul(K);
    mix(roots.len() as u64);
    roots.iter().for_each(|r| mix(r.0));
    mix(active.len() as u64);
    active.iter().for_each(|r| mix(r.0));
    hash
}

impl PlanMemo {
    fn lock(&self) -> std::sync::MutexGuard<'_, Memo> {
        self.memo
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// [`RegionCatalog::plan`], reusing an earlier plan for equal inputs.
    /// Failures aren't kept: they are rare and end the caller's use of the
    /// plan.
    pub(crate) fn plan(
        &self,
        catalog: &RegionCatalog,
        roots: &BTreeSet<RegionId>,
        hops: usize,
        active: &BTreeSet<RegionId>,
    ) -> Result<Arc<HorizonPlan>, Failure> {
        let hash = key(roots, hops, active);
        let mut memo = self.lock();
        if let Some(entry) = memo
            .buckets
            .get(&hash)
            .and_then(|bucket| bucket.iter().find(|e| e.is(roots, hops, active)))
        {
            return Ok(Arc::clone(&entry.plan));
        }
        let plan = Arc::new(catalog.plan(roots, hops, active)?);
        memo.walked += 1;
        if memo.len == CAPACITY {
            memo.buckets.clear();
            memo.len = 0;
        }
        memo.len += 1;
        memo.buckets.entry(hash).or_default().push(Entry {
            roots: roots.clone(),
            hops,
            active: active.clone(),
            plan: Arc::clone(&plan),
        });
        Ok(plan)
    }

    #[cfg(test)]
    pub(crate) fn walked(&self) -> u64 {
        self.lock().walked
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.lock().len
    }
}

#[cfg(test)]
#[path = "plan_memo_tests.rs"]
mod tests;
