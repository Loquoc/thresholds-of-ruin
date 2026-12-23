use super::*;
use crate::ActorId;

fn actor(region: u64, sequence: u64) -> ActorId {
    ActorId((region << 32) | sequence)
}

fn sample() -> (ChunkedMap<ActorId, String>, BTreeMap<ActorId, String>) {
    let keys = [
        actor(0, 1),
        actor(0, 31),
        actor(0, 32),
        actor(0, 900),
        actor(1, 1025),
        actor(1, 1026),
        actor(3, 1),
    ];
    let plain: BTreeMap<_, _> = keys.iter().map(|&k| (k, format!("{}", k.0))).collect();
    // Insert out of order: the map must not depend on insertion order.
    let chunked = plain.iter().rev().map(|(k, v)| (*k, v.clone())).collect();
    (chunked, plain)
}

#[test]
fn reads_iterates_and_serializes_like_the_equivalent_btree_map() {
    let (chunked, plain) = sample();
    assert_eq!(chunked.len(), plain.len());
    assert!(chunked.iter().eq(plain.iter()));
    assert!(chunked.iter().rev().eq(plain.iter().rev()));
    assert_eq!(chunked.first_key_value(), plain.first_key_value());
    for key in plain.keys() {
        assert_eq!(chunked.get(key), plain.get(key));
    }
    assert_eq!(chunked.get(&actor(2, 5)), None);
    assert_eq!(
        serde_json::to_string(&chunked).unwrap(),
        serde_json::to_string(&plain).unwrap()
    );
    let restored: ChunkedMap<ActorId, String> =
        serde_json::from_str(&serde_json::to_string(&plain).unwrap()).unwrap();
    assert_eq!(restored, chunked);
    assert_eq!(format!("{chunked:?}"), format!("{plain:?}"));
}

#[test]
fn writes_match_the_equivalent_btree_map() {
    let (mut chunked, mut plain) = sample();
    assert_eq!(
        chunked.insert(actor(0, 31), "x".into()),
        plain.insert(actor(0, 31), "x".into())
    );
    assert_eq!(
        chunked.insert(actor(5, 7), "new".into()),
        plain.insert(actor(5, 7), "new".into())
    );
    *chunked.get_mut(&actor(1, 1025)).unwrap() += "!";
    *plain.get_mut(&actor(1, 1025)).unwrap() += "!";
    assert_eq!(chunked.get_mut(&actor(9, 9)), None);
    chunked.get_or_insert_with(actor(6, 1), || "made".into());
    plain.entry(actor(6, 1)).or_insert_with(|| "made".into());
    chunked.get_or_insert_with(actor(6, 1), || unreachable!());
    assert_eq!(chunked.remove(&actor(0, 900)), plain.remove(&actor(0, 900)));
    assert_eq!(chunked.remove(&actor(0, 900)), None);
    assert_eq!(chunked.pop_first(), plain.pop_first());
    assert_eq!(
        chunked.remove(&actor(1, 1026)),
        plain.remove(&actor(1, 1026))
    );
    assert_eq!(chunked.len(), plain.len());
    assert!(chunked.iter().eq(plain.iter()));
    // Emptied chunks are dropped, so equal entries mean equal structure.
    assert_eq!(
        chunked.chunks.len(),
        plain
            .keys()
            .map(ChunkKey::chunk)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    assert_eq!(chunked, plain.into());
}

#[test]
fn a_write_copies_only_the_chunk_holding_its_key() {
    let (original, _) = sample();
    let mut changed = original.clone();
    let key = actor(1, 1025);
    *changed.get_mut(&key).unwrap() = "changed".into();

    assert_eq!(original.get(&key).map(String::as_str), Some("4294968321"));
    assert_eq!(changed.get(&key).map(String::as_str), Some("changed"));
    for (chunk, entries) in original.chunks.iter() {
        let copied = !entries.shares_storage(&changed.chunks[chunk]);
        assert_eq!(copied, *chunk == key.chunk(), "chunk {chunk}");
    }
}

#[test]
fn keys_in_one_identity_block_share_a_chunk_and_order_follows_keys() {
    assert_eq!(actor(0, 0).chunk(), actor(0, 31).chunk());
    assert_ne!(actor(0, 31).chunk(), actor(0, 32).chunk());
    assert_ne!(actor(0, 1025).chunk(), actor(1, 1025).chunk());
    assert!(actor(0, u32::MAX as u64).chunk() < actor(1, 0).chunk());
}

#[test]
fn copy_on_write_entries_counts_the_directory_and_the_written_chunk() {
    let (original, _) = sample();
    // Unshared: a write copies nothing.
    assert_eq!(original.copy_on_write_entries(&actor(0, 1), false), 0);
    let mut changed = original.clone();
    let chunks = original.chunks.len();
    // Shared: the directory's handles plus the written chunk's entries.
    assert_eq!(
        changed.copy_on_write_entries(&actor(0, 1), false),
        chunks + 2
    );
    assert_eq!(
        changed.copy_on_write_entries(&actor(3, 1), false),
        chunks + 1
    );
    // A new chunk copies only the directory; an absent key copies nothing
    // unless it is being inserted.
    assert_eq!(changed.copy_on_write_entries(&actor(7, 1), true), chunks);
    assert_eq!(changed.copy_on_write_entries(&actor(7, 1), false), 0);
    *changed.get_mut(&actor(0, 1)).unwrap() = "x".into();
    assert_eq!(changed.copy_on_write_entries(&actor(0, 1), false), 0);
    assert_eq!(changed.copy_on_write_entries(&actor(3, 1), false), 1);
}

#[test]
fn membership_changes_name_added_and_removed_keys_but_not_edits() {
    let (base, _) = sample();
    assert_eq!(base.membership_changes(&base.clone()), (vec![], vec![]));
    let mut now = base.clone();
    // An edit, an insertion beside it, an insertion in a new chunk, and
    // removals that keep and that empty their chunks.
    *now.get_mut(&actor(1, 1025)).unwrap() += "!";
    now.insert(actor(1, 1027), "near".into());
    now.insert(actor(5, 7), "new".into());
    now.remove(&actor(0, 31));
    now.remove(&actor(3, 1));
    let (added, removed) = now.membership_changes(&base);
    assert_eq!(added, vec![actor(1, 1027), actor(5, 7)]);
    assert_eq!(removed, vec![actor(0, 31), actor(3, 1)]);
    // The canonical answer: compare every key of both maps.
    let canonical = |now: &ChunkedMap<ActorId, String>, then: &ChunkedMap<ActorId, String>| {
        now.keys()
            .filter(|key| !then.contains_key(key))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(added, canonical(&now, &base));
    assert_eq!(removed, canonical(&base, &now));
    assert_eq!(base.membership_changes(&now), (removed, added));
}

#[test]
fn changed_keys_name_edits_insertions_and_removals_in_unshared_chunks() {
    let (base, _) = sample();
    assert!(base.changed_keys(&base.clone()).is_empty());
    let mut now = base.clone();
    // An edit, an insertion in a new chunk, and a removal that empties its
    // chunk; chunk 0 stays shared and is not compared.
    *now.get_mut(&actor(1, 1025)).unwrap() += "!";
    now.insert(actor(5, 7), "new".into());
    now.remove(&actor(3, 1));
    let changed = now.changed_keys(&base);
    assert_eq!(changed, vec![actor(1, 1025), actor(3, 1), actor(5, 7)]);
    // The canonical answer: compare every key of both maps.
    let keys: std::collections::BTreeSet<_> = now.keys().chain(base.keys()).cloned().collect();
    let canonical: Vec<_> = keys
        .into_iter()
        .filter(|key| now.get(key) != base.get(key))
        .collect();
    assert_eq!(changed, canonical);
    assert_eq!(base.changed_keys(&now), changed);
}
