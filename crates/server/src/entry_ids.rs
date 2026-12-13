//! Journal entry IDs derived from the save's secret keys and each record's
//! position in the archive, so a save stores no per-record identifier.
//!
//! A key covers the records from its `first` position up to the next key's.
//! Every open of an existing save starts a fresh key at the next position:
//! IDs acknowledged by a run that crashed before they became durable are never
//! issued again for different records, and an ID discloses neither how many
//! records exist nor how many hidden ones were written between visible ones.
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use tor_protocol::EntryId;

pub(crate) const KEY_LEN: usize = 16;
const DOMAIN: &[u8] = b"tor-journal-entry-id-v1\0";
/// A stored record refers to any of this many records before it by offset.
pub(crate) const REFERENCE_WINDOW: u64 = 64;

/// The save's entry keys, ordered by the first record position each covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EntryKeys(Vec<(u64, [u8; KEY_LEN])>);

impl Default for EntryKeys {
    /// A new game's single key, covering every record from the first.
    fn default() -> Self {
        Self(vec![(0, fresh_key())])
    }
}

impl EntryKeys {
    /// Stored keys must start at position 0 and strictly increase.
    pub(crate) fn from_rows(rows: Vec<(u64, [u8; KEY_LEN])>) -> Option<Self> {
        let starts_at_zero = rows.first().is_some_and(|(first, _)| *first == 0);
        let increasing = rows.windows(2).all(|pair| pair[0].0 < pair[1].0);
        (starts_at_zero && increasing).then_some(Self(rows))
    }

    pub(crate) fn rows(&self) -> &[(u64, [u8; KEY_LEN])] {
        &self.0
    }

    /// Starts a fresh key at `position`, replacing any key that starts there
    /// or later (no stored record was derived from those). Returns the new row.
    pub(crate) fn rekey(&mut self, position: u64) -> (u64, [u8; KEY_LEN]) {
        self.0.retain(|(first, _)| *first < position);
        let row = (position, fresh_key());
        self.0.push(row);
        row
    }

    /// The ID of the record at `position`: a version 8 UUID holding the first
    /// 122 bits of HMAC-SHA256(key, domain || position).
    pub(crate) fn id(&self, position: u64) -> EntryId {
        let index = self.0.partition_point(|(first, _)| *first <= position);
        let (_, key) = &self.0[index.saturating_sub(1)];
        let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key size");
        mac.update(DOMAIN);
        mac.update(&position.to_le_bytes());
        let digest = mac.finalize().into_bytes();
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&digest[..16]);
        EntryId(
            uuid::Builder::from_custom_bytes(bytes)
                .into_uuid()
                .to_string(),
        )
    }
}

thread_local! {
    static REFERENCE_SCOPE: std::cell::RefCell<Option<(EntryKeys, u64)>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `f` (encoding or decoding the stored record at `position`) so that its
/// references to the [`REFERENCE_WINDOW`] records before it use offsets.
pub(crate) fn with_references<R>(keys: &EntryKeys, position: u64, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<(EntryKeys, u64)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            REFERENCE_SCOPE.with(|scope| *scope.borrow_mut() = previous);
        }
    }
    let _restore =
        Restore(REFERENCE_SCOPE.with(|scope| scope.borrow_mut().replace((keys.clone(), position))));
    f()
}

/// How many records before the record being stored `id` names, if within the
/// window of a reference scope. Offset 0 is the record itself: an AI turn
/// names itself as its own admission.
pub(crate) fn reference_offset(id: &EntryId) -> Option<u64> {
    REFERENCE_SCOPE.with(|scope| {
        let scope = scope.borrow();
        let (keys, position) = scope.as_ref()?;
        (0..=REFERENCE_WINDOW.min(*position)).find(|offset| keys.id(position - offset) == *id)
    })
}

/// The ID `offset` records before the record being decoded (0: the record
/// itself), if in scope.
pub(crate) fn referenced_id(offset: u64) -> Option<EntryId> {
    REFERENCE_SCOPE.with(|scope| {
        let scope = scope.borrow();
        let (keys, position) = scope.as_ref()?;
        (0..=REFERENCE_WINDOW.min(*position))
            .contains(&offset)
            .then(|| keys.id(position - offset))
    })
}

/// Placeholder for an entry decoded from storage before loading assigns its
/// derived ID. It is not a UUID, so replay rejects it if left unassigned.
pub(crate) fn unassigned() -> EntryId {
    EntryId(String::new())
}

fn fresh_key() -> [u8; KEY_LEN] {
    uuid::Uuid::new_v4().into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(rows: &[(u64, u8)]) -> EntryKeys {
        EntryKeys::from_rows(
            rows.iter()
                .map(|&(first, fill)| (first, [fill; KEY_LEN]))
                .collect(),
        )
        .unwrap()
    }

    #[test]
    fn ids_are_version_8_uuids_fixed_by_key_and_position() {
        let keys = keys(&[(0, 1)]);
        let id = keys.id(0);
        let parsed = uuid::Uuid::parse_str(&id.0).unwrap();
        assert_eq!(parsed.get_version_num(), 8);
        assert_eq!(parsed.get_variant(), uuid::Variant::RFC4122);
        assert_eq!(id, keys.id(0));
        assert_ne!(id, keys.id(1));
        // Independent HMAC-SHA256 witness (RFC 2104) for key [1; 16], position 0.
        assert_eq!(id.0, "419f3760-136f-8505-b950-a46561e7444b");
    }

    #[test]
    fn each_key_covers_positions_until_the_next() {
        let keys = keys(&[(0, 1), (5, 2)]);
        let first = self::keys(&[(0, 1)]);
        let second = self::keys(&[(0, 2)]);
        assert_eq!(keys.id(4), first.id(4));
        assert_eq!(keys.id(5), second.id(5));
        assert_eq!(keys.id(u64::MAX), second.id(u64::MAX));
    }

    #[test]
    fn rekey_replaces_unused_keys_and_changes_later_ids() {
        let mut keys = keys(&[(0, 1), (5, 2), (9, 3)]);
        let kept = keys.id(4);
        let lost = keys.id(5);
        let row = keys.rekey(5);
        assert_eq!(row.0, 5);
        assert_eq!(keys.rows().len(), 2);
        assert_eq!(keys.id(4), kept);
        assert_ne!(keys.id(5), lost);
    }

    #[test]
    fn references_resolve_only_inside_a_scope_and_its_window() {
        let keys = keys(&[(0, 1)]);
        assert_eq!(reference_offset(&keys.id(3)), None);
        assert_eq!(referenced_id(1), None);
        with_references(&keys, 70, || {
            assert_eq!(reference_offset(&keys.id(69)), Some(1));
            assert_eq!(reference_offset(&keys.id(6)), Some(64));
            assert_eq!(reference_offset(&keys.id(5)), None, "outside the window");
            assert_eq!(reference_offset(&keys.id(70)), Some(0), "the record itself");
            assert_eq!(reference_offset(&keys.id(71)), None, "not after the record");
            assert_eq!(referenced_id(64), Some(keys.id(6)));
            assert_eq!(referenced_id(0), Some(keys.id(70)));
            assert_eq!(referenced_id(65), None);
            with_references(&keys, 2, || assert_eq!(referenced_id(3), None));
            assert_eq!(
                referenced_id(1),
                Some(keys.id(69)),
                "the outer scope returns"
            );
        });
        assert_eq!(referenced_id(1), None);
    }

    #[test]
    fn stored_rows_must_start_at_zero_and_increase() {
        let key = [0u8; KEY_LEN];
        assert!(EntryKeys::from_rows(vec![]).is_none());
        assert!(EntryKeys::from_rows(vec![(1, key)]).is_none());
        assert!(EntryKeys::from_rows(vec![(0, key), (0, key)]).is_none());
        assert!(EntryKeys::from_rows(vec![(0, key), (4, key), (2, key)]).is_none());
        assert!(EntryKeys::from_rows(vec![(0, key), (2, key)]).is_some());
    }
}
