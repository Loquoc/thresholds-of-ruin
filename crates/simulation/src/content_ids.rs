//! Stable, typed content identities. Runtime loading interns strings; persistence uses text.
//!
//! Construction proves syntax only. A valid [`AbilityId`] still needs an
//! entry in the attached [`crate::rules::Ruleset`]. These IDs are not the
//! hierarchical [`crate::ItemIdentity`] grammar and are not normalized.
//!
//! Each generated type is a distinct namespace even when the text matches.
//! Converting an ID to text does not authorize a cross-category reference:
//!
//! ```compile_fail,E0308
//! use tor_simulation::content_ids::{AbilityId, TalentId};
//! let ability = AbilityId::new("fixture.shared").unwrap();
//! let talent: TalentId = ability; // A matching spelling is not a type conversion.
//! ```
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

/// Check content-ID syntax, not membership in any loaded catalog.
///
/// IDs are nonempty, at most [`crate::limits::ID_BYTES`] UTF-8 bytes, and contain
/// only ASCII lowercase letters, digits, underscores, hyphens and periods.
///
/// ```
/// use tor_simulation::content_ids::{AbilityId, TalentId, valid_id};
/// assert!(valid_id("fixture.basic-melee"));
/// assert!(!valid_id("Fixture basic melee"));
/// let ability = AbilityId::new("fixture.shared").unwrap();
/// let talent = TalentId::new("fixture.shared").unwrap();
/// assert_eq!(ability.as_str(), talent.as_str()); // Separate typed namespaces.
/// assert_eq!(serde_json::to_string(&ability).unwrap(), "\"fixture.shared\"");
/// assert!(AbilityId::new("").is_err());
/// // Successful construction does not establish that this ability is authored.
/// ```
pub fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= crate::limits::ID_BYTES
        && value.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.')
        })
}
macro_rules! ids {
    ($($name:ident),+ $(,)?) => {$ (
        #[doc = concat!("A syntactically validated `", stringify!($name), "` content identity.")]
        ///
        /// Uses the grammar checked by [`valid_id`] and serializes as text.
        /// This typed value does not prove membership in a particular catalog.
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(Arc<str>);
        impl $name {
            /// Construct an identity after checking [`valid_id`].
            ///
            /// # Errors
            ///
            /// Returns [`InvalidContentId`] with the rejected text for invalid
            /// syntax or length. Catalog-reference checks are separate.
            pub fn new(value: impl AsRef<str>) -> Result<Self, InvalidContentId> {
                let value = value.as_ref();
                if !valid_id(value) { return Err(InvalidContentId(value.into())); }
                Ok(Self(Arc::from(value)))
            }
            /// Borrow the stable text used for comparison and serialization.
            pub fn as_str(&self) -> &str { &self.0 }
        }
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let value = String::deserialize(deserializer)?;
                Self::new(value).map_err(|e| serde::de::Error::custom(format!("invalid content id: {}", e.0)))
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { self.as_str().fmt(f) }
        }
    )+};
}
// Capability identities can use the same validated representation without
// claiming an interning owner. Existing catalog identities retain interning.
macro_rules! interned_ids {
    ($($name:ident),+ $(,)?) => {
        ids!($($name),+);
        $(impl $name {
            pub(crate) fn intern(&mut self, pool: &mut Interner) {
                self.0 = pool.intern(&self.0);
            }
        })+
    };
}
ids!(LauncherFamilyId, BodyFormId);
interned_ids!(
    RulesetId,
    AbilityId,
    AbilityTagId,
    FormId,
    TalentId,
    ExpertiseId,
    TypeId,
    SubtypeId,
    ClassId,
    ConditionId,
    ConditionFamilyId,
    DescriptorId,
    FlagId,
    SpeciesId,
    TemplateId,
    EquipmentSlot,
    EquipmentCapacityId,
    PointPoolId,
    SupplyId
);
/// Lookup tables keyed by content identity, such as the rules' definition
/// indexes, or by small fixed-width keys, such as a route search's cells.
///
/// Identities compare by text, so an ordered map pays several string
/// comparisons per lookup. These tables are only probed, never iterated into
/// output, so a hash map serves them; its hasher is unkeyed and deterministic
/// because the keys are authored content or bounded engine state, not
/// untrusted input.
pub(crate) type IdMap<K, V> =
    std::collections::HashMap<K, V, std::hash::BuildHasherDefault<IdHasher>>;

pub(crate) type IdSet<K> = std::collections::HashSet<K, std::hash::BuildHasherDefault<IdHasher>>;

/// Multiply-rotate word hashing (the "Fx" scheme) for short identity text.
#[derive(Clone, Copy, Default)]
pub(crate) struct IdHasher(u64);
impl IdHasher {
    const SEED: u64 = 0xf135_7aea_2e62_a9c5;
    fn add(&mut self, word: u64) {
        self.0 = self.0.wrapping_add(word).wrapping_mul(Self::SEED);
    }
}
impl std::hash::Hasher for IdHasher {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.add(u64::from_le_bytes(*word));
        }
        if !rest.is_empty() {
            let mut word = [0; 8];
            word[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(word));
        }
    }
    fn write_u8(&mut self, value: u8) {
        self.add(u64::from(value));
    }
    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }
    fn write_u32(&mut self, value: u32) {
        self.add(u64::from(value));
    }
    fn write_i32(&mut self, value: i32) {
        self.write_u32(value as u32);
    }
    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }
    fn finish(&self) -> u64 {
        // Spread the high product bits into the low bits hash tables probe.
        self.0.rotate_left(26)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
/// Rejected text from a content identity's syntax/length check.
pub struct InvalidContentId(pub String);
#[derive(Default)]
pub(crate) struct Interner(BTreeMap<String, Arc<str>>);
impl Interner {
    fn intern(&mut self, value: &str) -> Arc<str> {
        self.0
            .entry(value.into())
            .or_insert_with(|| Arc::from(value))
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_serialize_as_stable_strings() {
        let id = TalentId::new("custom_talent").unwrap();
        assert_eq!(serde_json::to_string(&id).unwrap(), "\"custom_talent\"");
        assert_eq!(
            serde_json::from_str::<TalentId>("\"custom_talent\"").unwrap(),
            id
        );
        assert!(TalentId::new("").is_err());
        assert!(serde_json::from_str::<TalentId>("\"bad id\"").is_err());
        assert!(TalentId::new("wrong space").is_err());
        assert!(TalentId::new("x".repeat(crate::limits::ID_BYTES + 1)).is_err());
    }
    #[test]
    fn interning_reuses_one_allocation_even_across_content_categories() {
        let mut ability = AbilityId::new("shared").unwrap();
        let mut talent = TalentId::new("shared").unwrap();
        let mut pool = Interner::default();
        ability.intern(&mut pool);
        talent.intern(&mut pool);
        assert!(Arc::ptr_eq(&ability.0, &talent.0));
    }
    #[test]
    fn id_maps_find_every_identity_and_reject_near_misses_deterministically() {
        // Shared prefixes, word-boundary lengths and suffix variants.
        let texts: Vec<String> = [
            "ring",
            "rings",
            "ring.left",
            "weapon",
            "weapon_",
            "held_light",
        ]
        .into_iter()
        .map(String::from)
        .chain((0..200).map(|i| format!("slot.{i:03}")))
        .chain((0..17).map(|len| "a".repeat(len + 1)))
        .collect();
        let build = || -> IdMap<EquipmentSlot, usize> {
            texts
                .iter()
                .enumerate()
                .map(|(index, text)| (EquipmentSlot::new(text).unwrap(), index))
                .collect()
        };
        let map = build();
        assert_eq!(map.len(), texts.len());
        for (index, text) in texts.iter().enumerate() {
            assert_eq!(map.get(&EquipmentSlot::new(text).unwrap()), Some(&index));
        }
        for missing in [
            "rin",
            "ring.",
            "weapon__",
            "slot.200",
            "slot.00",
            &"a".repeat(18),
        ] {
            assert_eq!(
                map.get(&EquipmentSlot::new(missing).unwrap()),
                None,
                "{missing}"
            );
        }
        // Unkeyed: equal contents hash, and therefore iterate, identically.
        let again = build();
        assert!(map.keys().eq(again.keys()));
        assert_eq!(map, again);
    }
}
