//! Deferred creation inputs. Only the resolved definition, diagnostic origin
//! and sampled state accompany an item after placement.
use crate::{ChargeRange, EquipmentGeneration, GameError, ItemSpec};
use serde::{Deserialize, Serialize};
use tor_world::Shared;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ItemOrigin {
    Direct,
    Recipe(String),
    Mixed,
}

impl ItemOrigin {
    pub(crate) fn valid(&self) -> bool {
        match self {
            Self::Recipe(key) => {
                !key.is_empty() && key.len() <= 80 && !key.chars().any(char::is_control)
            }
            Self::Direct | Self::Mixed => true,
        }
    }

    pub(crate) fn combine(&self, other: &Self) -> Self {
        if self == other {
            self.clone()
        } else {
            Self::Mixed
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ItemInitialization {
    pub equipment_generation: Option<EquipmentGeneration>,
    pub initial_charges: Option<ChargeRange>,
}

impl<'de> Deserialize<'de> for ItemInitialization {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(deserialize_with = "crate::bounded::required_option")]
            equipment_generation: Option<EquipmentGeneration>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            initial_charges: Option<ChargeRange>,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            equipment_generation: fields.equipment_generation,
            initial_charges: fields.initial_charges,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ItemRecipe {
    pub origin: ItemOrigin,
    pub definition: Shared<ItemSpec>,
    pub initialization: ItemInitialization,
}

impl<'de> Deserialize<'de> for ItemRecipe {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            origin: ItemOrigin,
            definition: Shared<ItemSpec>,
            initialization: ItemInitialization,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            origin: fields.origin,
            definition: fields.definition,
            initialization: fields.initialization,
        })
    }
}

impl From<ItemSpec> for ItemRecipe {
    fn from(spec: ItemSpec) -> Self {
        // Direct construction has no distribution. A device starts full.
        let initial_charges = spec.device.as_ref().map(|d| ChargeRange {
            minimum: d.capacity,
            maximum: d.capacity,
        });
        Self {
            origin: ItemOrigin::Direct,
            definition: Shared::new(spec),
            initialization: ItemInitialization {
                initial_charges,
                equipment_generation: None,
            },
        }
    }
}

impl ItemRecipe {
    pub fn valid(&self) -> bool {
        let spec = &self.definition;
        self.origin.valid()
            && self.origin != ItemOrigin::Mixed
            && spec.valid()
            && self
                .initialization
                .equipment_generation
                .is_none_or(|policy| {
                    policy.valid_for(
                        spec.class,
                        spec.equipment.as_ref(),
                        spec.projectile.as_ref(),
                    )
                })
            && match (&spec.device, self.initialization.initial_charges) {
                (None, None) => true,
                (Some(device), Some(range)) => range.valid() && range.maximum <= device.capacity,
                _ => false,
            }
    }

    pub fn validate_rules(
        &self,
        rules: &crate::rules::Ruleset,
    ) -> Result<(), crate::rules::RulesetError> {
        if !self.valid() {
            return Err(crate::rules::RulesetError::Bound {
                field: "item_recipe".into(),
            });
        }
        self.definition.validate_rules(rules)
    }

    pub(crate) fn sample(
        &self,
        rng: &mut u64,
    ) -> Result<(crate::armor::ItemCondition, Option<u16>), GameError> {
        let spec = &self.definition;
        let condition = self
            .initialization
            .equipment_generation
            .map(|policy| {
                policy.sample(
                    spec.class,
                    spec.equipment.as_ref(),
                    spec.projectile.as_ref(),
                    rng,
                )
            })
            .transpose()?
            .unwrap_or_default();
        let charges = self
            .initialization
            .initial_charges
            .map(|range| range.sample(rng))
            .transpose()?;
        Ok((condition, charges))
    }
}
impl std::ops::Deref for ItemRecipe {
    type Target = ItemSpec;
    fn deref(&self) -> &Self::Target {
        &self.definition
    }
}
