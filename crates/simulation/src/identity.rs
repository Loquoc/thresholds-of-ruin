//! Identity allocation for actors, items, doors and holds.
//!
//! An identity is a namespace and a sequence number within it: the bits
//! above [`SEQUENCE_BITS`] name the namespace, the bits below count.
//! Namespace 0 belongs to scenario setup ([`SETUP`]): authored identities,
//! host placement and a selected character's starting kit. Region `r` owns
//! namespace `r`, so creations in different regions never write the same
//! counter. Whether an identity was ever issued is one comparison with its
//! namespace's counter.
//!
//! In a region's namespace, the first [`GENERATED`] sequence numbers belong
//! to content generated with the region. They count as issued from the
//! start, so a region needs no reservation before it is built, and creation
//! during play (births, remains, split stacks, holds, script placement)
//! starts after them. An audit can therefore tell a runtime birth from setup
//! or generated content by its identity and birthplace alone
//! ([`IdentitySpace::born_in`]).
//!
//! Regions numbered 2^32 or above have no namespace and cannot create.
use crate::GameError;
use std::collections::BTreeMap;
use tor_world::{RegionId, Shared};

/// Who allocates an identity: scenario setup, or a region during play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Setup,
    Region(RegionId),
}

impl From<RegionId> for Origin {
    fn from(region: RegionId) -> Self {
        Self::Region(region)
    }
}

/// Scenario setup and host operations allocate here, after the authored
/// identities.
pub const SETUP: Origin = Origin::Setup;
/// Low bits of an identity that count within its namespace.
pub const SEQUENCE_BITS: u32 = 32;
/// Sequence numbers at the start of each region's namespace that belong to
/// content generated with the region.
pub const GENERATED: u64 = 1024;
/// The first sequence number a namespace allocates; zero is never issued.
const FIRST: u64 = 1;
/// Sequence numbers stop below 2^32.
const SEQUENCE_END: u64 = 1 << SEQUENCE_BITS;

/// One kind's counters: each namespace that has moved and the next sequence
/// number it allocates. An absent namespace is at its first sequence.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdentitySpace(Shared<BTreeMap<u32, u64>>);

fn split(id: u64) -> (u64, u64) {
    (id >> SEQUENCE_BITS, id & (SEQUENCE_END - 1))
}

fn namespace(origin: Origin) -> Option<u32> {
    match origin {
        Origin::Setup => Some(0),
        Origin::Region(region) => u32::try_from(region.0).ok().filter(|n| *n > 0),
    }
}

/// The first sequence number `namespace` allocates.
fn first(namespace: u32) -> u64 {
    if namespace == 0 {
        FIRST
    } else {
        GENERATED + 1
    }
}

impl IdentitySpace {
    fn counter(&self, namespace: u32) -> u64 {
        self.0
            .get(&namespace)
            .copied()
            .unwrap_or_else(|| first(namespace))
    }

    /// Whether `id` was ever allocated or reserved: below its namespace's
    /// counter and not zero. Generated identities always are.
    pub fn issued(&self, id: u64) -> bool {
        let (namespace, sequence) = split(id);
        sequence >= FIRST
            && u32::try_from(namespace).is_ok_and(|namespace| sequence < self.counter(namespace))
    }

    /// The identity the next allocation by `origin` returns.
    pub fn next(&self, origin: impl Into<Origin>) -> Result<u64, GameError> {
        let namespace = namespace(origin.into()).ok_or(GameError::IdentityExhausted)?;
        let sequence = self.counter(namespace);
        if sequence >= SEQUENCE_END {
            return Err(GameError::IdentityExhausted);
        }
        Ok((u64::from(namespace) << SEQUENCE_BITS) | sequence)
    }

    /// Allocate the next identity for `origin`.
    pub fn allocate(&mut self, origin: impl Into<Origin>) -> Result<u64, GameError> {
        let id = self.next(origin)?;
        self.reserve(id)?;
        Ok(id)
    }

    /// Allocate `count` consecutive identities for `origin`, returning the
    /// first; none is allocated unless all fit.
    pub fn allocate_many(
        &mut self,
        origin: impl Into<Origin>,
        count: u64,
    ) -> Result<u64, GameError> {
        let first = self.next(origin)?;
        let (_, sequence) = split(first);
        match count {
            0 => Ok(first),
            _ if sequence + count <= SEQUENCE_END => {
                self.reserve(first + (count - 1))?;
                Ok(first)
            }
            _ => Err(GameError::IdentityExhausted),
        }
    }

    /// Mark `id`, and every identity below it in its namespace, as issued.
    pub fn reserve(&mut self, id: u64) -> Result<(), GameError> {
        let (namespace, sequence) = split(id);
        let namespace = u32::try_from(namespace).map_err(|_| GameError::IdentityExhausted)?;
        if sequence < FIRST {
            return Err(GameError::IdentityExhausted);
        }
        if sequence >= self.counter(namespace) {
            self.0.insert(namespace, sequence + 1);
        }
        Ok(())
    }

    /// Whether `id` could be issued at all: its sequence number is not zero.
    pub fn representable(id: u64) -> bool {
        split(id).1 >= FIRST
    }

    /// Whether a scenario package may author `id`: a nonzero identity in
    /// the setup namespace.
    pub fn authorable(id: u64) -> bool {
        (FIRST..SEQUENCE_END).contains(&id)
    }

    /// The identity of the `ordinal`th entity of one kind generated with
    /// `region`, counting from zero; `None` past the generated block or for a
    /// region without a namespace.
    pub fn generated(region: RegionId, ordinal: u64) -> Option<u64> {
        let namespace = namespace(Origin::Region(region))?;
        (ordinal < GENERATED).then(|| (u64::from(namespace) << SEQUENCE_BITS) | (ordinal + FIRST))
    }

    /// Whether `id` can only have been created during play in `region`: it
    /// is in the region's namespace and after the generated block.
    pub fn born_in(id: u64, region: RegionId) -> bool {
        let (namespace, sequence) = split(id);
        self::namespace(Origin::Region(region)).map(u64::from) == Some(namespace)
            && sequence > GENERATED
    }

    /// Issue everything `later` issued as well, so a restored game never
    /// reuses an identity from an abandoned branch.
    pub fn continue_from(&mut self, later: &Self) {
        if self.0.shares_storage(&later.0) {
            return;
        }
        for (&namespace, &next) in later.0.iter() {
            if next > self.counter(namespace) {
                self.0.insert(namespace, next);
            }
        }
    }

    /// The saved form: each namespace that has moved and its next sequence
    /// number.
    pub fn counters(&self) -> &BTreeMap<u32, u64> {
        &self.0
    }

    /// Restore saved counters; `None` unless every counter has moved past
    /// its namespace's first sequence number and stays representable.
    pub fn from_counters(counters: BTreeMap<u32, u64>) -> Option<Self> {
        counters
            .iter()
            .all(|(namespace, next)| (first(*namespace) + 1..=SEQUENCE_END).contains(next))
            .then(|| Self(Shared::new(counters)))
    }

    /// Leave only the last `remaining` identities of `origin`'s namespace
    /// unissued, issuing the rest, for capacity tests.
    pub fn leave(&mut self, origin: impl Into<Origin>, remaining: u64) {
        if let Some(namespace) = namespace(origin.into()) {
            let next = SEQUENCE_END.saturating_sub(remaining);
            if next > self.counter(namespace) {
                self.0.insert(namespace, next);
            }
        }
    }

    /// The saved counter entry under which `id` is the next identity of its
    /// namespace, so it and everything after it are unissued.
    #[cfg(test)]
    pub(crate) fn counter_before(id: u64) -> (u32, u64) {
        let (namespace, sequence) = split(id);
        (u32::try_from(namespace).expect("test identity"), sequence)
    }

    /// Exhaust `origin`'s namespace, for tests of exhaustion.
    #[cfg(test)]
    pub(crate) fn exhaust(&mut self, origin: impl Into<Origin>) {
        self.leave(origin, 0);
    }
}

/// The `k`th identity (counting from 1) that `region` creates during play.
#[cfg(test)]
pub(crate) const fn runtime(region: u64, k: u64) -> u64 {
    (region << SEQUENCE_BITS) | (GENERATED + k)
}

/// The highest of `ids` in each namespace. A space that issued these
/// issued every one of `ids`.
pub fn highest_per_namespace(ids: impl Iterator<Item = u64>) -> Vec<u64> {
    let mut highest = BTreeMap::new();
    for id in ids {
        let entry = highest.entry(split(id).0).or_insert(id);
        *entry = (*entry).max(id);
    }
    highest.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGION_1: RegionId = RegionId(1);
    const REGION_3: RegionId = RegionId(3);

    fn in_region(region: u64, sequence: u64) -> u64 {
        (region << SEQUENCE_BITS) | sequence
    }

    #[test]
    fn setup_allocates_the_small_numbers_after_reservations() {
        let mut space = IdentitySpace::default();
        assert_eq!(space.allocate(SETUP), Ok(1));
        space.reserve(7).unwrap();
        assert_eq!(space.allocate(SETUP), Ok(8));
        assert!(space.issued(5) && space.issued(8) && !space.issued(9) && !space.issued(0));
    }

    #[test]
    fn regions_allocate_after_their_generated_block_in_their_own_namespace() {
        let mut space = IdentitySpace::default();
        let first = space.allocate(REGION_3).unwrap();
        assert_eq!(first, in_region(3, GENERATED + 1));
        assert_eq!(space.allocate(SETUP), Ok(1), "setup is untouched");
        assert_eq!(space.next(REGION_1), Ok(in_region(1, GENERATED + 1)));
        assert!(space.issued(first) && !space.issued(first + 1));
        assert!(
            !space.issued(in_region(3, 0)),
            "sequence zero is never issued"
        );
    }

    #[test]
    fn generated_identities_are_issued_before_their_region_is_built() {
        let space = IdentitySpace::default();
        let generated = IdentitySpace::generated(REGION_3, 0).unwrap();
        assert_eq!(generated, in_region(3, 1));
        assert!(space.issued(generated));
        let last = IdentitySpace::generated(REGION_3, GENERATED - 1).unwrap();
        assert!(space.issued(last) && !space.issued(last + 1));
        assert_eq!(IdentitySpace::generated(REGION_3, GENERATED), None);
        assert_eq!(IdentitySpace::generated(RegionId(0), 0), None);
    }

    #[test]
    fn only_a_regions_runtime_identities_are_born_there() {
        let mut space = IdentitySpace::default();
        let born = space.allocate(REGION_3).unwrap();
        assert!(IdentitySpace::born_in(born, REGION_3));
        assert!(!IdentitySpace::born_in(born, REGION_1), "another region");
        let generated = IdentitySpace::generated(REGION_3, 0).unwrap();
        assert!(!IdentitySpace::born_in(generated, REGION_3), "generated");
        let setup = space.allocate(SETUP).unwrap();
        assert!(!IdentitySpace::born_in(setup, REGION_1), "setup");
        assert!(!IdentitySpace::born_in(
            in_region(0, GENERATED + 1),
            RegionId(0)
        ));
    }

    #[test]
    fn regions_without_a_namespace_cannot_create() {
        let mut space = IdentitySpace::default();
        let last = RegionId(u64::from(u32::MAX));
        assert_eq!(space.allocate(last), Ok(in_region(last.0, GENERATED + 1)));
        assert_eq!(
            space.allocate(RegionId(1 << 32)),
            Err(GameError::IdentityExhausted)
        );
        assert_eq!(
            space.allocate(RegionId(0)),
            Err(GameError::IdentityExhausted)
        );
        assert!(!IdentitySpace::representable(in_region(2, 0)));
        assert!(IdentitySpace::representable(1));
        assert!(IdentitySpace::authorable(SEQUENCE_END - 1));
        assert!(!IdentitySpace::authorable(SEQUENCE_END) && !IdentitySpace::authorable(0));
    }

    #[test]
    fn exhaustion_and_ranges_allocate_all_or_nothing() {
        let mut space = IdentitySpace::default();
        space.reserve(SEQUENCE_END - 3).unwrap();
        let before = space.clone();
        assert_eq!(
            space.allocate_many(SETUP, 3),
            Err(GameError::IdentityExhausted)
        );
        assert_eq!(space, before);
        assert_eq!(space.allocate_many(SETUP, 2), Ok(SEQUENCE_END - 2));
        assert_eq!(space.allocate(SETUP), Err(GameError::IdentityExhausted));
        space.exhaust(REGION_3);
        assert_eq!(space.next(REGION_3), Err(GameError::IdentityExhausted));
    }

    #[test]
    fn continuing_takes_the_later_counter_of_every_namespace() {
        let mut earlier = IdentitySpace::default();
        earlier.allocate(SETUP).unwrap();
        let mut later = earlier.clone();
        later.allocate(SETUP).unwrap();
        later.allocate(REGION_3).unwrap();
        earlier.allocate(SETUP).unwrap();
        earlier.allocate(SETUP).unwrap();
        earlier.continue_from(&later);
        assert_eq!(earlier.next(SETUP), Ok(4));
        assert_eq!(earlier.next(REGION_3), Ok(in_region(3, GENERATED + 2)));
    }

    #[test]
    fn the_highest_identity_of_each_namespace_covers_the_rest() {
        let far = in_region(3, GENERATED + 4);
        let highest = highest_per_namespace([3, 9, far, in_region(3, 1)].into_iter());
        assert_eq!(highest, vec![9, far]);
        let mut space = IdentitySpace::default();
        space.reserve(9).unwrap();
        assert!(!highest.iter().all(|id| space.issued(*id)));
        space.reserve(far).unwrap();
        assert!(highest.iter().all(|id| space.issued(*id)));
    }

    #[test]
    fn saved_counters_round_trip_and_reject_impossible_values() {
        let mut space = IdentitySpace::default();
        space.allocate(REGION_3).unwrap();
        space.allocate(SETUP).unwrap();
        let restored = IdentitySpace::from_counters(space.counters().clone()).unwrap();
        assert_eq!(restored, space);
        for unmoved in [(0, 0), (0, 1), (3, GENERATED), (3, GENERATED + 1)] {
            assert!(IdentitySpace::from_counters(BTreeMap::from([unmoved])).is_none());
        }
        assert!(IdentitySpace::from_counters(BTreeMap::from([(0, SEQUENCE_END + 1)])).is_none());
    }
}
