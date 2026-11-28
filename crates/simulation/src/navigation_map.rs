//! Ordered maps shared by source region, used for navigation and spatial indexes.
//! Mutating a local bucket must not copy the contents of other regions.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use tor_world::{Direction, Location, RegionId, Shared};

/// Implementations must sort first by region; snapshot decoding checks global order.
pub(crate) trait RegionKey: Ord + Clone {
    type Compact: Serialize + for<'de> Deserialize<'de>;
    fn region(&self) -> RegionId;
    fn to_compact(&self) -> Self::Compact;
    fn from_compact(region: RegionId, compact: Self::Compact) -> Self;
}
impl RegionKey for Location {
    type Compact = (i32, i32, i32);
    fn region(&self) -> RegionId {
        self.region
    }
    fn to_compact(&self) -> Self::Compact {
        (self.position.x, self.position.y, self.position.z)
    }
    fn from_compact(region: RegionId, (x, y, z): Self::Compact) -> Self {
        Self {
            region,
            position: tor_world::Position { x, y, z },
        }
    }
}
impl RegionKey for (Location, Direction) {
    type Compact = (i32, i32, i32, Direction);
    fn region(&self) -> RegionId {
        self.0.region
    }
    fn to_compact(&self) -> Self::Compact {
        (
            self.0.position.x,
            self.0.position.y,
            self.0.position.z,
            self.1,
        )
    }
    fn from_compact(region: RegionId, (x, y, z, direction): Self::Compact) -> Self {
        (
            Location {
                region,
                position: tor_world::Position { x, y, z },
            },
            direction,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RegionMap<K, V> {
    regions: BTreeMap<RegionId, Shared<BTreeMap<K, V>>>,
}
impl<K, V> Default for RegionMap<K, V> {
    fn default() -> Self {
        Self {
            regions: BTreeMap::new(),
        }
    }
}
impl<K: RegionKey, V> RegionMap<K, V> {
    /// Immutable bucket access for the explored-map checkpoint owner. Callers
    /// retain Shared ownership while assigning call-local canonical identities.
    pub(crate) fn shared_regions(
        &self,
    ) -> impl Iterator<Item = (&RegionId, &Shared<BTreeMap<K, V>>)> {
        self.regions.iter()
    }
    pub(crate) fn from_shared_region(region: RegionId, bucket: Shared<BTreeMap<K, V>>) -> Self {
        Self {
            regions: BTreeMap::from([(region, bucket)]),
        }
    }
    pub fn region_count(&self) -> usize {
        self.regions.len()
    }
    pub fn copy_on_write_entries(&self, region: RegionId) -> usize {
        self.regions
            .get(&region)
            .filter(|map| map.is_shared())
            .map_or(0, |map| map.len())
    }
    pub fn region(&self, region: RegionId) -> Option<&BTreeMap<K, V>> {
        self.regions.get(&region).map(|map| &**map)
    }
    pub fn get(&self, key: &K) -> Option<&V> {
        self.regions.get(&key.region())?.get(key)
    }
    pub fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.regions.values().flat_map(|map| map.iter())
    }
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.iter().map(|(key, _)| key)
    }
}
impl<K: RegionKey, V: Clone> RegionMap<K, V> {
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        self.regions.get_mut(&key.region())?.get_mut(key)
    }
    pub fn insert(&mut self, key: K, value: V) {
        self.regions
            .entry(key.region())
            .or_default()
            .insert(key, value);
    }
    pub fn remove(&mut self, key: &K) {
        if let Some(map) = self.regions.get_mut(&key.region()) {
            map.remove(key);
            if map.is_empty() {
                self.regions.remove(&key.region());
            }
        }
    }
    pub fn extend(&mut self, values: impl IntoIterator<Item = (K, V)>) {
        for (key, value) in values {
            self.insert(key, value);
        }
    }
}
/// Call-local deduplication index for pooled navigation regions.
/// Allocation pointers stay valid because `pool` retains strong `Shared` clones
/// for the entire capture call; structural equality handles distinct allocations.
#[derive(Default)]
pub(crate) struct RegionPoolIndex {
    by_region: BTreeMap<RegionId, Vec<usize>>,
    by_ptr: BTreeMap<usize, usize>,
}

// Checkpoint tables share whole source-region maps across navigation instances.
// References are ordered by region, independent of insertion or pointer identity.
impl<K: RegionKey, V: PartialEq> RegionMap<K, V> {
    pub(crate) fn checkpoint_regions(
        &self,
        pool: &mut Vec<Self>,
        lookup: &mut RegionPoolIndex,
    ) -> Vec<usize> {
        self.regions
            .iter()
            .map(|(region, map)| {
                let ptr = std::ptr::from_ref::<BTreeMap<K, V>>(map) as usize;
                if let Some(&index) = lookup.by_ptr.get(&ptr) {
                    return index;
                }
                let candidates = lookup.by_region.entry(*region).or_default();
                let index = if let Some(index) = candidates.iter().copied().find(|&index| {
                    let existing = &pool[index].regions[region];
                    map.shares_storage(existing) || map == existing
                }) {
                    index
                } else {
                    let index = pool.len();
                    pool.push(Self {
                        regions: BTreeMap::from([(*region, map.clone())]),
                    });
                    candidates.push(index);
                    index
                };
                lookup.by_ptr.insert(ptr, index);
                index
            })
            .collect()
    }

    pub(crate) fn is_checkpoint_region(&self) -> bool {
        self.regions.len() == 1 && self.regions.values().all(|map| !map.is_empty())
    }

    pub(crate) fn restore_regions(indices: &[usize], pool: &[Self]) -> Option<Self> {
        let mut regions = BTreeMap::new();
        let mut previous = None;
        for &index in indices {
            let part = pool.get(index)?;
            if !part.is_checkpoint_region() {
                return None;
            }
            let (&region, map) = part.regions.first_key_value()?;
            if previous.is_some_and(|before| before >= region) {
                return None;
            }
            regions.insert(region, map.clone());
            previous = Some(region);
        }
        Some(Self { regions })
    }
}
// Each region bucket encodes its region ID once, followed by strictly ordered
// region-local compact keys paired with their values.
impl<K: RegionKey, V: Serialize> Serialize for RegionMap<K, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        struct Bucket<'a, K: RegionKey, V: Serialize>(&'a BTreeMap<K, V>);
        impl<K: RegionKey, V: Serialize> Serialize for Bucket<'_, K, V> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_seq(self.0.iter().map(|(key, value)| (key.to_compact(), value)))
            }
        }
        serializer.collect_seq(
            self.regions
                .iter()
                .map(|(region, bucket)| (region.0, Bucket(bucket))),
        )
    }
}
impl<'de, K: RegionKey, V: Clone + Deserialize<'de>> Deserialize<'de> for RegionMap<K, V> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let groups = Vec::<(u64, Vec<(K::Compact, V)>)>::deserialize(deserializer)?;
        let mut regions = BTreeMap::new();
        let mut previous_region = None;
        for (region_id, rows) in groups {
            let region = RegionId(region_id);
            if previous_region.is_some_and(|before| before >= region) || rows.is_empty() {
                return Err(serde::de::Error::custom(
                    "region map buckets must be nonempty, unique, and ordered",
                ));
            }
            let mut bucket = BTreeMap::new();
            let mut previous_key: Option<K> = None;
            for (compact, value) in rows {
                let key = K::from_compact(region, compact);
                if previous_key.as_ref().is_some_and(|before| before >= &key) {
                    return Err(serde::de::Error::custom(
                        "region map keys must be unique and ordered",
                    ));
                }
                previous_key = Some(key.clone());
                bucket.insert(key, value);
            }
            regions.insert(region, Shared::new(bucket));
            previous_region = Some(region);
        }
        Ok(Self { regions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_world::Position;
    #[test]
    fn checkpoint_regions_preserve_changes_deletions_and_shared_ownership() {
        let key = |region| Location {
            region: RegionId(region),
            position: tor_world::Position { x: 1, y: 1, z: 0 },
        };
        let mut before = RegionMap::default();
        before.insert(key(1), false);
        before.insert(key(2), false);
        let mut after = before.clone();
        after.insert(key(1), true);
        let mut deleted = after.clone();
        deleted.remove(&key(2));
        let mut pool = Vec::new();
        let mut lookup = RegionPoolIndex::default();
        let snapshots: Vec<_> = [&before, &after, &deleted]
            .into_iter()
            .map(|map| map.checkpoint_regions(&mut pool, &mut lookup))
            .collect();
        assert_eq!(pool.len(), 3);
        let restored: Vec<_> = snapshots
            .iter()
            .map(|indices| RegionMap::restore_regions(indices, &pool).unwrap())
            .collect();
        assert_eq!(restored, vec![before, after, deleted]);
        assert!(
            restored[0].regions[&RegionId(2)].shares_storage(&restored[1].regions[&RegionId(2)])
        );
        assert!(RegionMap::restore_regions(&[snapshots[0][1], snapshots[0][0]], &pool).is_none());
    }

    #[test]
    fn editing_one_region_preserves_all_other_snapshot_storage_and_order() {
        let key = |region| Location {
            region: RegionId(region),
            position: Position { x: 1, y: 1, z: 0 },
        };
        let mut map = RegionMap::default();
        for region in 1..=256 {
            map.insert(key(region), false);
        }
        let original = map.clone();
        map.insert(key(128), true);
        assert_eq!(original.get(&key(128)), Some(&false));
        assert_eq!(map.get(&key(128)), Some(&true));
        assert_eq!(
            map.keys().map(|k| k.region.0).collect::<Vec<_>>(),
            (1..=256).collect::<Vec<_>>()
        );
        for region in 1..=256 {
            assert_eq!(
                map.regions[&RegionId(region)].shares_storage(&original.regions[&RegionId(region)]),
                region != 128
            );
        }
        map.remove(&key(128));
        assert!(!map.contains_key(&key(128)));
        assert!(original.contains_key(&key(128)));
    }
}
