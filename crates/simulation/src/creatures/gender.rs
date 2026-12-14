//! Species-owned choices for the presentation of a newly created body.
use crate::bounded::Bounded;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gender {
    Male,
    Female,
    Neither,
}

/// A nonempty set of allowed values. Declaration order cannot change a roll.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct GenderChoices(Vec<Gender>);

impl GenderChoices {
    const MAX_CHOICES: usize = 8;

    pub fn as_slice(&self) -> &[Gender] {
        &self.0
    }

    /// Select from a caller-supplied, immutable birth seed without consuming
    /// game randomness or depending on renderer cosmetics.
    pub fn select(&self, birth_seed: u64) -> Gender {
        let [first, rest @ ..] = self.0.as_slice() else {
            unreachable!("validated nonempty gender choices");
        };
        if rest.is_empty() {
            return *first;
        }
        let mut state = birth_seed ^ u64::from_le_bytes(*b"gender01");
        self.0[crate::dice::uniform_below(&mut state, self.0.len() as u64) as usize]
    }
}

impl<'de> Deserialize<'de> for GenderChoices {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Bounded(mut choices) =
            Bounded::<Gender, { Self::MAX_CHOICES }>::deserialize(deserializer)?;
        choices.sort_unstable();
        if choices.is_empty() || choices.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(serde::de::Error::custom("expected distinct gender choices"));
        }
        Ok(Self(choices))
    }
}

#[cfg(test)]
mod tests {
    use super::{Gender, GenderChoices};

    #[test]
    fn species_gender_choices_reject_empty_duplicate_unknown_and_oversized_sets() {
        for choices in [
            "[]",
            r#"["female","female"]"#,
            r#"["any"]"#,
            r#"["female","female","female","female","female","female","female","female","female"]"#,
        ] {
            assert!(
                serde_json::from_str::<GenderChoices>(choices).is_err(),
                "{choices}"
            );
        }
    }

    #[test]
    fn fixed_birth_seeds_select_only_allowed_genders_independent_of_source_order() {
        let forward: GenderChoices = serde_json::from_str(r#"["male","female"]"#).unwrap();
        let reverse: GenderChoices = serde_json::from_str(r#"["female","male"]"#).unwrap();
        let female: GenderChoices = serde_json::from_str(r#"["female"]"#).unwrap();
        let neither: GenderChoices = serde_json::from_str(r#"["neither"]"#).unwrap();
        let selections: Vec<_> = (0..8).map(|seed| forward.select(seed)).collect();
        assert_eq!(
            selections,
            (0..8).map(|seed| reverse.select(seed)).collect::<Vec<_>>()
        );
        use Gender::{Female, Male};
        assert_eq!(
            selections,
            [Male, Female, Female, Male, Male, Male, Male, Female]
        );
        for seed in [0, 1, 42, u64::MAX] {
            assert_eq!(female.select(seed), Gender::Female);
            assert_eq!(neither.select(seed), Gender::Neither);
        }
    }
}
