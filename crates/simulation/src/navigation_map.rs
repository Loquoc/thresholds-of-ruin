//! Ordered maps shared by source region, used for navigation and spatial indexes.
//! Mutating a local bucket must not copy the contents of other regions, and
//! within a region it copies only the touched column chunk.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::ops::{Bound, RangeBounds};
use tor_world::{Direction, Location, RegionId, Shared};

/// Columns per region chunk: a shared bucket edit copies at most this many
/// columns of entries, plus the region's chunk directory.
const CHUNK_SHIFT: u32 = 4;
pub(crate) fn column_chunk(x: i32) -> i32 {
    x >> CHUNK_SHIFT
}

/// Implementations must sort first by region; snapshot decoding checks global order.
pub(crate) trait RegionKey: Ord + Clone {
    type Compact: Serialize + for<'de> Deserialize<'de>;
    fn region(&self) -> RegionId;
    /// Storage chunk within the region. Must never decrease along key order
    /// within a region, so chunks in order iterate keys in order.
    fn chunk(&self) -> i32;
    fn to_compact(&self) -> Self::Compact;
    fn from_compact(region: RegionId, compact: Self::Compact) -> Self;
}
impl RegionKey for Location {
    type Compact = (i32, i32, i32);
    fn region(&self) -> RegionId {
        self.region
    }
    fn chunk(&self) -> i32 {
        column_chunk(self.position.x)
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
    fn chunk(&self) -> i32 {
        column_chunk(self.0.position.x)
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

/// One region's entries, split by [`RegionKey::chunk`]. Chunks are never empty,
/// so equal entries always have equal chunk structure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RegionBucket<K, V> {
    chunks: BTreeMap<i32, Shared<BTreeMap<K, V>>>,
    len: usize,
}
impl<K, V> Default for RegionBucket<K, V> {
    fn default() -> Self {
        Self {
            chunks: BTreeMap::new(),
            len: 0,
        }
    }
}
impl<K, V> RegionBucket<K, V> {
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> + Clone {
        self.chunks.values().flat_map(|chunk| chunk.iter())
    }
    pub fn values(&self) -> impl Iterator<Item = &V> + Clone {
        self.iter().map(|(_, value)| value)
    }
}
impl<K: RegionKey, V> RegionBucket<K, V> {
    pub fn get(&self, key: &K) -> Option<&V> {
        self.chunks.get(&key.chunk())?.get(key)
    }
    /// Entries in `range`, in key order, visiting only chunks it can reach.
    pub fn range<R: RangeBounds<K>>(&self, range: R) -> impl Iterator<Item = (&K, &V)> {
        let chunk = |bound: Bound<&K>, unbounded| match bound {
            Bound::Included(key) | Bound::Excluded(key) => key.chunk(),
            Bound::Unbounded => unbounded,
        };
        let first = chunk(range.start_bound(), i32::MIN);
        let last = chunk(range.end_bound(), i32::MAX);
        let bounds = (range.start_bound().cloned(), range.end_bound().cloned());
        self.chunks
            .range(first..=last.max(first))
            .flat_map(move |(_, chunk)| chunk.range(bounds.clone()))
    }
    /// Chunk entries a write of `key` would copy now. Copying a shared
    /// directory shares all its chunks, so that write copies the chunk too.
    fn chunk_copy_entries(&self, key: &K, directory_shared: bool) -> usize {
        self.chunks
            .get(&key.chunk())
            .filter(|chunk| directory_shared || chunk.is_shared())
            .map_or(0, |chunk| chunk.len())
    }
    fn from_ordered(entries: BTreeMap<K, V>) -> Self {
        let len = entries.len();
        let mut chunks: BTreeMap<i32, BTreeMap<K, V>> = BTreeMap::new();
        for (key, value) in entries {
            chunks.entry(key.chunk()).or_default().insert(key, value);
        }
        Self {
            chunks: chunks
                .into_iter()
                .map(|(chunk, entries)| (chunk, Shared::new(entries)))
                .collect(),
            len,
        }
    }
}
impl<K: RegionKey, V: Clone> RegionBucket<K, V> {
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        self.chunks.get_mut(&key.chunk())?.get_mut(key)
    }
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let previous = self
            .chunks
            .entry(key.chunk())
            .or_default()
            .insert(key, value);
        self.len += usize::from(previous.is_none());
        previous
    }
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let chunk = key.chunk();
        let entries = self.chunks.get_mut(&chunk)?;
        if !entries.contains_key(key) {
            return None;
        }
        let removed = entries.remove(key);
        if entries.is_empty() {
            self.chunks.remove(&chunk);
        }
        self.len -= 1;
        removed
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RegionMap<K, V> {
    regions: BTreeMap<RegionId, Shared<RegionBucket<K, V>>>,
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
    ) -> impl Iterator<Item = (&RegionId, &Shared<RegionBucket<K, V>>)> {
        self.regions.iter()
    }
    pub(crate) fn from_shared_region(region: RegionId, bucket: Shared<RegionBucket<K, V>>) -> Self {
        Self {
            regions: BTreeMap::from([(region, bucket)]),
        }
    }
    pub fn region_count(&self) -> usize {
        self.regions.len()
    }
    /// Entries a write of `key` would copy now: the shared region directory's
    /// chunk handles and the shared chunk holding `key`.
    pub fn copy_on_write_entries(&self, key: &K) -> usize {
        self.regions.get(&key.region()).map_or(0, |bucket| {
            let shared = bucket.is_shared();
            let directory = if shared { bucket.chunks.len() } else { 0 };
            directory + bucket.chunk_copy_entries(key, shared)
        })
    }
    pub fn region(&self, region: RegionId) -> Option<&RegionBucket<K, V>> {
        self.regions.get(&region).map(|map| &**map)
    }
    pub fn get(&self, key: &K) -> Option<&V> {
        self.regions.get(&key.region())?.get(key)
    }
    pub fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.regions.values().flat_map(|bucket| bucket.iter())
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
                let ptr = std::ptr::from_ref::<RegionBucket<K, V>>(map) as usize;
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
        struct Bucket<'a, K: RegionKey, V: Serialize>(&'a RegionBucket<K, V>);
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
            regions.insert(region, Shared::new(RegionBucket::from_ordered(bucket)));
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

    fn location(region: u64, x: i32, y: i32) -> Location {
        Location {
            region: RegionId(region),
            position: Position { x, y, z: 0 },
        }
    }

    /// Columns on both sides of zero and of several chunk boundaries.
    fn reference() -> BTreeMap<Location, u32> {
        let mut entries = BTreeMap::new();
        for region in [1, 3] {
            for x in -40..=40 {
                for y in [-1, 0, 5] {
                    entries.insert(location(region, x, y), ((x + 100) * 10 + y + 1) as u32);
                }
            }
        }
        entries
    }

    #[test]
    fn chunked_buckets_keep_the_region_encoding_order_and_ranges() {
        let reference = reference();
        let mut map = RegionMap::default();
        // Insert out of order: storage must not depend on insertion history.
        for (key, value) in reference.iter().rev() {
            map.insert(*key, *value);
        }
        assert!(
            map.regions[&RegionId(1)].chunks.len() > 2,
            "fixture spans chunks"
        );
        assert_eq!(
            map.iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>(),
            reference.iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>()
        );
        // Independent encoding: region, then its ordered compact rows.
        type Rows = Vec<((i32, i32, i32), u32)>;
        let mut groups: BTreeMap<u64, Rows> = BTreeMap::new();
        for (key, value) in &reference {
            groups
                .entry(key.region.0)
                .or_default()
                .push((key.to_compact(), *value));
        }
        let expected = serde_json::to_string(&groups.into_iter().collect::<Vec<_>>()).unwrap();
        let encoded = serde_json::to_string(&map).unwrap();
        assert_eq!(encoded, expected);
        let decoded: RegionMap<Location, u32> = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, map, "decoding rebuilds the same chunks");
        let bucket = map.region(RegionId(1)).unwrap();
        assert_eq!(bucket.len(), 81 * 3);
        for (start, end) in [(-40, 40), (-17, -16), (-1, 0), (15, 16), (3, 33), (7, 7)] {
            let (low, high) = (location(1, start, 0), location(1, end, 0));
            let expected: Vec<_> = reference.range(low..=high).collect();
            assert_eq!(bucket.range(low..=high).collect::<Vec<_>>(), expected);
            let expected: Vec<_> = reference
                .range((Bound::Excluded(low), Bound::Unbounded))
                .take_while(|(key, _)| key.region == RegionId(1))
                .collect();
            assert_eq!(
                bucket
                    .range((Bound::Excluded(low), Bound::Unbounded))
                    .collect::<Vec<_>>(),
                expected
            );
            let expected: Vec<_> = reference
                .range(location(1, i32::MIN, i32::MIN)..high)
                .collect();
            assert_eq!(bucket.range(..high).collect::<Vec<_>>(), expected);
        }
    }

    #[test]
    fn a_shared_bucket_edit_copies_only_its_chunk() {
        let mut map = RegionMap::default();
        for (key, value) in reference() {
            map.insert(key, value);
        }
        let original = map.clone();
        let edited = location(1, 20, 0);
        let chunks = original.regions[&RegionId(1)].chunks.len();
        let chunk_entries = original.regions[&RegionId(1)].chunks[&edited.chunk()].len();
        assert_eq!(chunk_entries, 16 * 3, "a full chunk holds 16 columns");
        assert_eq!(map.copy_on_write_entries(&edited), chunks + chunk_entries);
        map.insert(edited, 7);
        assert_eq!(map.copy_on_write_entries(&edited), 0, "now owned");
        assert_eq!(
            map.copy_on_write_entries(&location(1, -20, 0)),
            original.regions[&RegionId(1)].chunks[&location(1, -20, 0).chunk()].len(),
            "the directory is owned, other chunks are still shared"
        );
        for (chunk, entries) in &map.regions[&RegionId(1)].chunks {
            let before = &original.regions[&RegionId(1)].chunks[chunk];
            assert_eq!(entries.shares_storage(before), *chunk != edited.chunk());
        }
        assert!(map.regions[&RegionId(3)].shares_storage(&original.regions[&RegionId(3)]));
        assert_eq!(original.get(&edited), reference().get(&edited));
        assert_eq!(map.get(&edited), Some(&7));
    }

    #[test]
    fn removals_leave_the_structure_of_a_map_built_without_them() {
        let mut map = RegionMap::default();
        for (key, value) in reference() {
            map.insert(key, value);
        }
        let mut fresh = RegionMap::default();
        for (key, value) in reference() {
            if !(0..16).contains(&key.position.x) && key.region == RegionId(1)
                || key.region == RegionId(3)
            {
                fresh.insert(key, value);
            }
        }
        for x in 0..16 {
            for y in [-1, 0, 5] {
                map.remove(&location(1, x, y));
            }
        }
        map.remove(&location(1, 99, 99));
        assert_eq!(map, fresh, "emptied chunks are dropped");
        assert_eq!(map.region(RegionId(1)).unwrap().len(), 65 * 3);
        for x in -40..=40 {
            for y in [-1, 0, 5] {
                map.remove(&location(1, x, y));
            }
        }
        assert!(
            map.region(RegionId(1)).is_none(),
            "an emptied region is dropped"
        );
        assert_eq!(map.region_count(), 1);
    }
}
