//! Item, equipment and item-interaction views.
use super::*;

/// Disclosed currency identity; stack quantity counts units of this currency.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CurrencyKind {
    Gold,
}
impl<'de> Deserialize<'de> for CurrencyKind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "gold" => Ok(Self::Gold),
            _ => Err(serde::de::Error::custom("unknown currency kind")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ItemView {
    pub identity: crate::ItemIdentity,
    pub knowledge: crate::ItemKnowledge,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corpse: Option<CreatureAppearance>,
    pub class: ItemClass,
    #[serde(with = "crate::integers::unsigned")]
    pub quantity: u64,
    pub appearance: String,
    pub identified: bool,
    pub description: String,
    pub id: ItemTarget,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Capability is known only after item identity is known. Holds remain private.
    pub known_supply: Option<crate::SupplyView>,
    /// Currency capability is disclosed only for identified coins.
    pub known_currency: Option<CurrencyKind>,
}
impl ItemView {
    pub(crate) fn valid_disclosure(&self) -> bool {
        (self.identified || self.identity.is_unknown())
            && (if self.identity.is_unknown() {
                self.identity == self.class.unknown_identity()
                    || self.identity == ItemClass::Misc.unknown_identity()
            } else {
                self.identity.as_str().split('.').count() >= 3
            })
            && self.knowledge.valid()
            && self
                .known_supply
                .as_ref()
                .is_none_or(|supply| self.identified && supply.valid())
            && self
                .known_currency
                .is_none_or(|_| self.identified && self.class == ItemClass::Coin)
            && (self.corpse.is_none() || (self.identified && self.class == ItemClass::Corpse))
    }
}
impl<'de> Deserialize<'de> for ItemView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            identity: crate::ItemIdentity,
            knowledge: crate::ItemKnowledge,
            class: ItemClass,
            #[serde(default)]
            corpse: Option<CreatureAppearance>,
            #[serde(with = "crate::integers::unsigned")]
            quantity: u64,
            appearance: String,
            identified: bool,
            #[serde(default)]
            description: String,
            id: ItemTarget,
            name: String,
            #[serde(default)]
            asset: Option<String>,
            #[serde(deserialize_with = "required_option")]
            known_supply: Option<crate::SupplyView>,
            #[serde(deserialize_with = "required_option")]
            known_currency: Option<CurrencyKind>,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        let value = Self {
            identity: f.identity,
            knowledge: f.knowledge,
            class: f.class,
            corpse: f.corpse,
            quantity: f.quantity,
            appearance: f.appearance,
            identified: f.identified,
            description: f.description,
            id: f.id,
            name: f.name,
            asset: f.asset,
            known_supply: f.known_supply,
            known_currency: f.known_currency,
        };
        if value.valid_disclosure() {
            Ok(value)
        } else {
            Err(serde::de::Error::custom("invalid item disclosure"))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GroundItemView {
    /// Cosmetic only; never changes the enclosed item's capabilities.
    pub presentation: Option<crate::ObjectPresentation>,
    pub reachable: bool,
    /// Server-owned known-supply touch affordance, separate from pickup reach.
    pub supply_reachable: bool,
    pub item: ItemView,
    pub position: Position,
}
impl GroundItemView {
    pub(crate) fn valid_presentation(&self) -> bool {
        self.presentation.as_ref().is_none_or(|p| {
            p.validate().is_ok()
                && self.item.identity == ItemClass::Misc.unknown_identity()
                && self.item.knowledge == crate::ItemKnowledge::default()
                && self.item.name == "object"
                && self.item.appearance == "object"
                && self.item.description.is_empty()
                && self.item.asset.is_none()
                && self.item.corpse.is_none()
        })
    }
}
impl<'de> Deserialize<'de> for GroundItemView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            reachable: bool,
            supply_reachable: bool,
            #[serde(deserialize_with = "required_option")]
            presentation: Option<crate::ObjectPresentation>,
            item: ItemView,
            position: Position,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        if f.supply_reachable && f.item.known_supply.is_none() {
            return Err(serde::de::Error::custom(
                "ground supply reach without a known supply",
            ));
        }
        let value = Self {
            reachable: f.reachable,
            supply_reachable: f.supply_reachable,
            presentation: f.presentation,
            item: f.item,
            position: f.position,
        };
        if !value.valid_presentation() {
            return Err(serde::de::Error::custom(
                "invalid ground object presentation",
            ));
        }
        Ok(value)
    }
}

/// Ranges in physical cells. Cell aims use the largest absolute component,
/// including height, just as the simulation's flight-aim check does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectileRangeView {
    pub short_cells: u32,
    pub long_cells: u32,
}

impl ProjectileRangeView {
    pub(crate) fn valid(self) -> bool {
        (1..=self.long_cells).contains(&self.short_cells) && self.long_cells <= 4096
    }
}

pub const MAX_EQUIPMENT_SLOTS: usize = 64;

/// Disclosed equipment socket kind from the active ruleset. Socket positions
/// remain numeric, while compatibility and presentation use this content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentSlot {
    pub id: String,
    pub name: String,
    pub equipped_phrase: String,
    pub requires_attack: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentView {
    pub attack: Option<crate::AttackView>,
    pub modifiers: Vec<crate::CombatTraceStep>,
}
/// Owner-remembered instance bonuses; not derived projectile damage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectileBonusView {
    pub hit: i32,
    pub damage: i32,
}
impl ProjectileBonusView {
    pub(crate) fn valid(&self) -> bool {
        [self.hit, self.damage]
            .into_iter()
            .all(|n| (-1_000_000..=1_000_000).contains(&n))
    }
}
impl<'de> Deserialize<'de> for ProjectileBonusView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            hit: i32,
            damage: i32,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        let value = Self {
            hit: fields.hit,
            damage: fields.damage,
        };
        if !value.valid() {
            return Err(serde::de::Error::custom(
                "invalid remembered projectile bonus",
            ));
        }
        Ok(value)
    }
}
/// Disclosed physical fuel state and current authoritative action eligibility.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PortableLightView {
    #[serde(with = "crate::integers::unsigned")]
    pub remaining: u64,
    pub lit: bool,
    pub ignitable: bool,
    pub extinguishable: bool,
}
impl PortableLightView {
    pub fn valid(&self) -> bool {
        self.remaining <= 1_000_000
            && (!self.lit || self.remaining > 0)
            && (!self.ignitable || (!self.lit && self.remaining > 0))
            && (!self.extinguishable || self.lit)
    }
}
impl<'de> Deserialize<'de> for PortableLightView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(with = "crate::integers::unsigned")]
            remaining: u64,
            lit: bool,
            ignitable: bool,
            extinguishable: bool,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        let value = Self {
            remaining: f.remaining,
            lit: f.lit,
            ignitable: f.ignitable,
            extinguishable: f.extinguishable,
        };
        if !value.valid() {
            return Err(serde::de::Error::custom("invalid portable light"));
        }
        Ok(value)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ItemInteractionView {
    pub item: ItemTarget,
    pub slot: Option<EquipmentSlot>,
    pub equipped_slot: Option<u16>,
    pub known_equipment: Option<EquipmentView>,
    pub known_projectile_bonus: Option<ProjectileBonusView>,
    pub known_cursed: Option<bool>,
    pub known_protected: Option<bool>,
    pub drinkable: bool,
    pub edible: bool,
    pub readable: bool,
    pub zappable: bool,
    pub device_activation: Option<DeviceActivation>,
    pub portable_light: Option<PortableLightView>,
    pub charges: Option<u16>,
}
impl<'de> Deserialize<'de> for ItemInteractionView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            item: ItemTarget,
            slot: Option<EquipmentSlot>,
            equipped_slot: Option<u16>,
            known_equipment: Option<EquipmentView>,
            #[serde(deserialize_with = "required_nullable")]
            known_projectile_bonus: Option<ProjectileBonusView>,
            #[serde(deserialize_with = "required_nullable")]
            known_cursed: Option<bool>,
            #[serde(deserialize_with = "required_nullable")]
            known_protected: Option<bool>,
            drinkable: bool,
            edible: bool,
            readable: bool,
            zappable: bool,
            #[serde(deserialize_with = "required_nullable")]
            device_activation: Option<DeviceActivation>,
            #[serde(deserialize_with = "required_nullable")]
            portable_light: Option<PortableLightView>,
            #[serde(deserialize_with = "required_nullable")]
            charges: Option<u16>,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            item: fields.item,
            slot: fields.slot,
            equipped_slot: fields.equipped_slot,
            known_equipment: fields.known_equipment,
            known_projectile_bonus: fields.known_projectile_bonus,
            known_cursed: fields.known_cursed,
            known_protected: fields.known_protected,
            drinkable: fields.drinkable,
            edible: fields.edible,
            readable: fields.readable,
            zappable: fields.zappable,
            device_activation: fields.device_activation,
            portable_light: fields.portable_light,
            charges: fields.charges,
        })
    }
}

/// An owner-only paid selection. Items are current carried opaque references.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IdentificationChoiceView {
    pub choice: IntentionId,
    pub classes: Vec<ItemClass>,
    pub items: Vec<ItemTarget>,
}
impl<'de> Deserialize<'de> for IdentificationChoiceView {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            choice: IntentionId,
            #[serde(deserialize_with = "read_item_classes")]
            classes: Vec<ItemClass>,
            #[serde(deserialize_with = "crate::bounded::bounded::<_, _, 64>")]
            items: Vec<ItemTarget>,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        let mut seen = std::collections::BTreeSet::new();
        if fields.choice.0.is_empty()
            || fields.choice.0.len() > 256
            || !valid_identification_classes(&fields.classes)
            || !fields.items.iter().all(|item| seen.insert(*item))
        {
            return Err(serde::de::Error::custom("invalid identification choice"));
        }
        Ok(Self {
            choice: fields.choice,
            classes: fields.classes,
            items: fields.items,
        })
    }
}

pub(crate) fn valid_identification_classes(classes: &[ItemClass]) -> bool {
    !classes.is_empty() && classes.len() <= 14 && classes.windows(2).all(|pair| pair[0] < pair[1])
}
pub(crate) fn read_item_classes<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<ItemClass>, D::Error> {
    #[derive(Deserialize)]
    struct Token(#[serde(deserialize_with = "read_item_class_token")] ItemClass);
    let values: Vec<Token> = crate::bounded::bounded::<_, _, 14>(d)?;
    let classes: Vec<_> = values.into_iter().map(|value| value.0).collect();
    if !valid_identification_classes(&classes) {
        return Err(serde::de::Error::custom("invalid identification class set"));
    }
    Ok(classes)
}

pub(crate) fn read_direction_token<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Direction, D::Error> {
    let token = String::deserialize(d)?;
    Direction::deserialize(serde::de::value::StringDeserializer::<D::Error>::new(token))
}

pub(crate) fn read_item_class_token<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<ItemClass, D::Error> {
    let token = String::deserialize(d)?;
    ItemClass::deserialize(serde::de::value::StringDeserializer::<D::Error>::new(token))
}

pub(crate) fn required_nullable<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparationView {
    pub action: Action,
    #[serde(with = "crate::integers::unsigned")]
    pub remaining: u64,
    pub active: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemRefusalReason {
    TooWeak,
}
impl<'de> Deserialize<'de> for ItemRefusalReason {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "too_weak" => Ok(Self::TooWeak),
            _ => Err(serde::de::Error::custom("unknown item refusal reason")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ItemRefusalView {
    pub action: Action,
    pub reason: ItemRefusalReason,
}
impl<'de> Deserialize<'de> for ItemRefusalView {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            action: Action,
            reason: ItemRefusalReason,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        if !matches!(fields.action, Action::Zap { .. }) {
            return Err(serde::de::Error::custom("refusal requires a zap action"));
        }
        Ok(Self {
            action: fields.action,
            reason: fields.reason,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionView {
    #[serde(deserialize_with = "required_nullable")]
    pub identification: Option<IdentificationChoiceView>,
    /// This observer's completed item actions, including consumed final units.
    pub completed: Vec<Action>,
    /// Paid completed attempts that refused their effect, never successful completion.
    pub refused: Vec<ItemRefusalView>,
    pub curse_blocked: Vec<ItemTarget>,
    pub slots: Vec<EquipmentSlot>,
    pub preparation: Option<PreparationView>,
    pub inventory: Vec<ItemInteractionView>,
}
