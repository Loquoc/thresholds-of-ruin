//! A copy-on-write map split into chunks of neighbouring keys.
//!
//! A world-wide `Shared<BTreeMap<..>>` copies every entry on the first write
//! after each candidate capture. A [`ChunkedMap`] shares each chunk
//! separately, so that write copies the chunk directory and the one chunk that
//! holds the key. Keys that are close in order share a chunk: for actor and
//! item identities, that is a block of identities created by the same region.
//!
//! The map behaves as a `BTreeMap` for everything a caller can observe:
//! iteration is in key order, equality compares entries, and serialization
//! writes the same map a `BTreeMap` of the same entries would.

use serde::de::{Deserialize, Deserializer};
use serde::ser::{Serialize, SerializeMap, Serializer};
use std::collections::BTreeMap;
use std::fmt;
use tor_world::Shared;

/// Identity bits below the chunk number: each chunk holds up to 32 keys.
const CHUNK_BITS: u32 = 5;

/// Keys whose chunk never decreases as the key increases, so chunks iterate in
/// key order.
pub(crate) trait ChunkKey: Ord + Clone {
    fn chunk(&self) -> u64;
}

impl ChunkKey for crate::ActorId {
    fn chunk(&self) -> u64 {
        self.0 >> CHUNK_BITS
    }
}

impl ChunkKey for crate::ItemId {
    fn chunk(&self) -> u64 {
        self.0 >> CHUNK_BITS
    }
}

#[cfg(test)]
impl ChunkKey for u32 {
    fn chunk(&self) -> u64 {
        u64::from(*self) >> CHUNK_BITS
    }
}

#[cfg(test)]
impl ChunkKey for usize {
    fn chunk(&self) -> u64 {
        *self as u64 >> CHUNK_BITS
    }
}

/// Entries in chunks that are shared separately. Chunks are never empty, so
/// equal maps always have equal chunk structure.
pub(crate) struct ChunkedMap<K, V> {
    chunks: Shared<BTreeMap<u64, Shared<BTreeMap<K, V>>>>,
    len: usize,
}

impl<K, V> Clone for ChunkedMap<K, V> {
    fn clone(&self) -> Self {
        Self {
            chunks: self.chunks.clone(),
            len: self.len,
        }
    }
}

impl<K, V> Default for ChunkedMap<K, V> {
    fn default() -> Self {
        Self {
            chunks: Shared::default(),
            len: 0,
        }
    }
}

impl<K, V> ChunkedMap<K, V> {
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(crate) fn iter(&self) -> Iter<'_, K, V> {
        Iter {
            chunks: self.chunks.values().flat_map(chunk_entries),
            remaining: self.len,
        }
    }

    pub(crate) fn keys(&self) -> impl DoubleEndedIterator<Item = &K> + ExactSizeIterator + Clone {
        self.iter().map(|(key, _)| key)
    }

    pub(crate) fn values(&self) -> impl DoubleEndedIterator<Item = &V> + ExactSizeIterator + Clone {
        self.iter().map(|(_, value)| value)
    }

    #[cfg(test)]
    pub(crate) fn clear(&mut self) {
        *self = Self {
            chunks: Shared::default(),
            len: 0,
        };
    }

    /// Whether `self` and `other` share their whole chunk directory, which
    /// makes them equal without comparing entries.
    #[cfg(test)]
    pub(crate) fn shares_storage(&self, other: &Self) -> bool {
        self.chunks.shares_storage(&other.chunks)
    }

    pub(crate) fn first_key_value(&self) -> Option<(&K, &V)> {
        self.chunks.values().next()?.iter().next()
    }
}

impl<K: ChunkKey, V> ChunkedMap<K, V> {
    /// Entries a write of `key` would copy now: the directory's chunk handles
    /// when the directory is shared, and the entries of `key`'s chunk when
    /// that chunk is shared, which a shared directory makes it. Only an
    /// insertion writes for an absent key.
    pub(crate) fn copy_on_write_entries(&self, key: &K, inserting: bool) -> usize {
        if !inserting && !self.contains_key(key) {
            return 0;
        }
        // Copying a shared directory shares every chunk with the original.
        let shared = self.chunks.is_shared();
        let directory = if shared { self.chunks.len() } else { 0 };
        let chunk = self
            .chunks
            .get(&key.chunk())
            .filter(|chunk| shared || chunk.is_shared())
            .map_or(0, |chunk| chunk.len());
        directory + chunk
    }

    pub(crate) fn get(&self, key: &K) -> Option<&V> {
        self.chunks.get(&key.chunk())?.get(key)
    }

    pub(crate) fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }

    /// Keys whose entries differ between `self` and `base`, in key order.
    /// Chunks the two maps still share are skipped without a comparison.
    pub(crate) fn changed_keys(&self, base: &Self) -> Vec<K>
    where
        V: PartialEq,
    {
        if self.chunks.shares_storage(&base.chunks) {
            return Vec::new();
        }
        let mut changed = Vec::new();
        let empty = BTreeMap::new();
        let chunks: std::collections::BTreeSet<u64> = self
            .chunks
            .keys()
            .chain(base.chunks.keys())
            .copied()
            .collect();
        for chunk in chunks {
            let (now, then) = (self.chunks.get(&chunk), base.chunks.get(&chunk));
            if now
                .zip(then)
                .is_some_and(|(now, then)| now.shares_storage(then))
            {
                continue;
            }
            let now = now.map_or(&empty, |chunk| &**chunk);
            let then = then.map_or(&empty, |chunk| &**chunk);
            changed.extend(crate::write_set::changed_keys(now, then));
        }
        changed
    }

    /// Keys `self` has that `base` lacks, and keys `base` has that `self`
    /// lacks, each in key order. Like [`ChunkedMap::changed_keys`] it skips
    /// shared chunks, and it compares no values.
    pub(crate) fn membership_changes(&self, base: &Self) -> (Vec<K>, Vec<K>) {
        let (mut added, mut removed) = (Vec::new(), Vec::new());
        if self.chunks.shares_storage(&base.chunks) {
            return (added, removed);
        }
        let empty = BTreeMap::new();
        let chunks: std::collections::BTreeSet<u64> = self
            .chunks
            .keys()
            .chain(base.chunks.keys())
            .copied()
            .collect();
        for chunk in chunks {
            let (now, then) = (self.chunks.get(&chunk), base.chunks.get(&chunk));
            if now
                .zip(then)
                .is_some_and(|(now, then)| now.shares_storage(then))
            {
                continue;
            }
            let now = now.map_or(&empty, |chunk| &**chunk);
            let then = then.map_or(&empty, |chunk| &**chunk);
            added.extend(now.keys().filter(|key| !then.contains_key(key)).cloned());
            removed.extend(then.keys().filter(|key| !now.contains_key(key)).cloned());
        }
        (added, removed)
    }

    /// The shared chunk that holds `key`, for tests of sharing.
    #[cfg(test)]
    pub(crate) fn chunk_of(&self, key: &K) -> Option<&Shared<BTreeMap<K, V>>> {
        self.chunks.get(&key.chunk())
    }
}

impl<K: ChunkKey, V: Clone> ChunkedMap<K, V> {
    /// The value for `key`, copying only its chunk if it is shared.
    pub(crate) fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        if !self.contains_key(key) {
            return None;
        }
        self.chunks.get_mut(&key.chunk())?.get_mut(key)
    }

    pub(crate) fn insert(&mut self, key: K, value: V) -> Option<V> {
        let previous = self
            .chunks
            .entry(key.chunk())
            .or_default()
            .insert(key, value);
        if previous.is_none() {
            self.len += 1;
        }
        previous
    }

    /// The value for `key`, inserting `make()` first if there is none.
    pub(crate) fn get_or_insert_with(&mut self, key: K, make: impl FnOnce() -> V) -> &mut V {
        if !self.contains_key(&key) {
            self.len += 1;
        }
        self.chunks
            .entry(key.chunk())
            .or_default()
            .entry(key)
            .or_insert_with(make)
    }

    pub(crate) fn remove(&mut self, key: &K) -> Option<V> {
        if !self.contains_key(key) {
            return None;
        }
        let chunk = key.chunk();
        let entries = self.chunks.get_mut(&chunk)?;
        let removed = entries.remove(key);
        if entries.is_empty() {
            self.chunks.remove(&chunk);
        }
        self.len -= 1;
        removed
    }

    pub(crate) fn pop_first(&mut self) -> Option<(K, V)> {
        let key = self.first_key_value()?.0.clone();
        let value = self.remove(&key)?;
        Some((key, value))
    }
}

type ChunkEntries<'a, K, V> = std::collections::btree_map::Iter<'a, K, V>;

fn chunk_entries<K, V>(chunk: &Shared<BTreeMap<K, V>>) -> ChunkEntries<'_, K, V> {
    chunk.iter()
}

/// Entries in key order, with an exact length.
pub(crate) struct Iter<'a, K, V> {
    #[allow(clippy::type_complexity)]
    chunks: std::iter::FlatMap<
        std::collections::btree_map::Values<'a, u64, Shared<BTreeMap<K, V>>>,
        ChunkEntries<'a, K, V>,
        fn(&'a Shared<BTreeMap<K, V>>) -> ChunkEntries<'a, K, V>,
    >,
    remaining: usize,
}

impl<K, V> Clone for Iter<'_, K, V> {
    fn clone(&self) -> Self {
        Self {
            chunks: self.chunks.clone(),
            remaining: self.remaining,
        }
    }
}

impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);
    fn next(&mut self) -> Option<Self::Item> {
        let next = self.chunks.next()?;
        self.remaining -= 1;
        Some(next)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl<K, V> DoubleEndedIterator for Iter<'_, K, V> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let next = self.chunks.next_back()?;
        self.remaining -= 1;
        Some(next)
    }
}

impl<K, V> ExactSizeIterator for Iter<'_, K, V> {}

impl<'a, K, V> IntoIterator for &'a ChunkedMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<K: ChunkKey, V: Clone> Extend<(K, V)> for ChunkedMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, entries: I) {
        for (key, value) in entries {
            self.insert(key, value);
        }
    }
}

impl<K: ChunkKey, V: Clone> FromIterator<(K, V)> for ChunkedMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let mut map = Self::default();
        map.extend(entries);
        map
    }
}

impl<K: ChunkKey, V> From<BTreeMap<K, V>> for ChunkedMap<K, V> {
    fn from(entries: BTreeMap<K, V>) -> Self {
        let len = entries.len();
        let mut chunks = BTreeMap::<u64, BTreeMap<K, V>>::new();
        for (key, value) in entries {
            chunks.entry(key.chunk()).or_default().insert(key, value);
        }
        Self {
            chunks: Shared::new(
                chunks
                    .into_iter()
                    .map(|(chunk, entries)| (chunk, Shared::new(entries)))
                    .collect(),
            ),
            len,
        }
    }
}

impl<K: ChunkKey, V> std::ops::Index<&K> for ChunkedMap<K, V> {
    type Output = V;
    fn index(&self, key: &K) -> &V {
        self.get(key).expect("key present in ChunkedMap")
    }
}

impl<K: PartialEq, V: PartialEq> PartialEq for ChunkedMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}

impl<K: Eq, V: Eq> Eq for ChunkedMap<K, V> {}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for ChunkedMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<K: Serialize, V: Serialize> Serialize for ChunkedMap<K, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.len))?;
        for (key, value) in self.iter() {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de, K, V> Deserialize<'de> for ChunkedMap<K, V>
where
    K: ChunkKey + Deserialize<'de>,
    V: Deserialize<'de>,
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeMap::<K, V>::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
#[path = "chunked_map_tests.rs"]
mod tests;
