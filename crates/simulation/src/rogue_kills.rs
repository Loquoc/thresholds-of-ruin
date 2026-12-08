//! Exact, bounded counts of deaths causally credited to the Rogue player.
use crate::content_ids::SpeciesId;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;

const MAX_KILL_SPECIES: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(crate) struct RogueKills(Vec<(SpeciesId, NonZeroU64)>);

impl<'de> Deserialize<'de> for RogueKills {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let rows =
            crate::bounded::Bounded::<(SpeciesId, NonZeroU64), MAX_KILL_SPECIES>::deserialize(d)?.0;
        if !rows.windows(2).all(|pair| pair[0].0 < pair[1].0) {
            return Err(serde::de::Error::custom(
                "unsorted or duplicate Rogue kill species",
            ));
        }
        Ok(Self(rows))
    }
}

impl RogueKills {
    /// A reporting limit must not interfere with accepted gameplay.
    pub(crate) fn record(&mut self, species: SpeciesId) -> Option<()> {
        match self.0.binary_search_by(|(id, _)| id.cmp(&species)) {
            Ok(index) => {
                self.0[index].1 = self.0[index].1.checked_add(1)?;
            }
            Err(index) if self.0.len() < MAX_KILL_SPECIES => {
                self.0.insert(index, (species, NonZeroU64::MIN));
            }
            Err(_) => return None,
        }
        Some(())
    }

    pub(crate) fn rows(&self) -> &[(SpeciesId, NonZeroU64)] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rogue_kills_groups_species_in_stable_order() {
        let mut kills = RogueKills::default();
        for name in ["snake", "bat", "snake"] {
            kills.record(SpeciesId::new(name).unwrap()).unwrap();
        }
        assert_eq!(
            serde_json::to_string(&kills).unwrap(),
            r#"[["bat",1],["snake",2]]"#
        );
    }

    #[test]
    fn rogue_kills_codec_rejects_duplicates_zero_and_unsorted_rows() {
        for malformed in [
            r#"[["bat",1],["bat",2]]"#,
            r#"[["bat",0]]"#,
            r#"[["snake",1],["bat",2]]"#,
        ] {
            assert!(serde_json::from_str::<RogueKills>(malformed).is_err());
        }
        let mut counts: RogueKills =
            serde_json::from_str(r#"[["bat",18446744073709551615]]"#).unwrap();
        assert!(counts.record(SpeciesId::new("bat").unwrap()).is_none());
        assert_eq!(counts.rows()[0].1.get(), u64::MAX);
    }
}
