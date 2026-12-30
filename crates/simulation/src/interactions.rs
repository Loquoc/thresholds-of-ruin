//! Anatomy, ordinary equipment actions and reusable immediate effect definitions.
use crate::combat::Preparation;
use crate::{Action, ActorId, Game, GameError, ItemClass, ItemId, ItemLocation};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub use crate::content_ids::EquipmentSlot;

/// The paid source can disappear before its effects and knowledge settle.
pub(crate) struct ItemWorkSource {
    pub(crate) identity: crate::ItemIdentity,
    pub(crate) concealed_use_name: Option<String>,
}

/// Stable index into this actor's anatomy; two rings occupy different sockets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EquipmentSlotId(pub u16);

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct AnatomySpec {
    pub slots: Vec<EquipmentSlot>,
    pub capacities: crate::equipment_capacity::EquipmentCapacities,
    pub primary_attack_socket: crate::equipment_capacity::PrimaryAttackSocket,
}
impl<'de> Deserialize<'de> for AnatomySpec {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            slots: crate::bounded::Bounded<EquipmentSlot, { crate::limits::EQUIPMENT_SOCKETS }>,
            capacities: crate::equipment_capacity::EquipmentCapacities,
            primary_attack_socket: crate::equipment_capacity::PrimaryAttackSocket,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        let result = Self {
            slots: fields.slots.0,
            capacities: fields.capacities,
            primary_attack_socket: fields.primary_attack_socket,
        };
        if result
            .primary_attack_socket
            .socket()
            .is_some_and(|slot| usize::from(slot.0) >= result.slots.len())
        {
            return Err(serde::de::Error::custom(
                "primary attack socket outside anatomy",
            ));
        }
        Ok(result)
    }
}
/// An actor's anatomy, each socket resolved to its definition in the game's
/// rules. Only resolving a valid specification builds one, so an actor cannot
/// hold a slot its rules do not define. Saves keep the authored
/// [`AnatomySpec`] text and resolve it again on restore.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Anatomy {
    spec: tor_world::Shared<AnatomySpec>,
    positions: tor_world::Shared<Vec<u16>>,
}
impl Anatomy {
    /// Resolve a valid anatomy; `None` when any slot or socket is invalid.
    pub(crate) fn resolve(
        spec: tor_world::Shared<AnatomySpec>,
        rules: &crate::rules::Ruleset,
    ) -> Option<Self> {
        if !spec.valid(rules) {
            return None;
        }
        let positions = spec
            .slots
            .iter()
            .map(|id| rules.equipment_slot_position(id))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            spec,
            positions: tor_world::Shared::new(positions),
        })
    }
    /// The authored anatomy, shared with saves and observations.
    pub fn spec(&self) -> &AnatomySpec {
        &self.spec
    }
    pub(crate) fn shared_spec(&self) -> &tor_world::Shared<AnatomySpec> {
        &self.spec
    }
    /// Let a checkpoint pool substitute an equal shared specification; the
    /// resolved positions depend only on its value.
    pub(crate) fn share_spec(&mut self, share: impl FnOnce(&mut tor_world::Shared<AnatomySpec>)) {
        #[cfg(debug_assertions)]
        let before = (*self.spec).clone();
        share(&mut self.spec);
        #[cfg(debug_assertions)]
        assert_eq!(*self.spec, before, "shared anatomy must be equal");
    }
    /// The definition of one socket, without a name lookup. `None` only for
    /// a socket outside this anatomy. A ruleset other than the one resolved
    /// against (only tests replace a game's rules) is looked up by name.
    pub(crate) fn slot<'r>(
        &self,
        socket: usize,
        rules: &'r crate::rules::Ruleset,
    ) -> Option<&'r crate::rules::EquipmentSlotDef> {
        let id = self.spec.slots.get(socket)?;
        self.positions
            .get(socket)
            .and_then(|&position| rules.equipment_slot_at(position))
            .filter(|definition| definition.id == *id)
            .or_else(|| rules.equipment_slot(id))
    }
}
#[cfg(test)]
impl Anatomy {
    /// A valid test anatomy, resolved against `rules`.
    pub(crate) fn resolved(spec: AnatomySpec, rules: &crate::rules::Ruleset) -> Self {
        Self::resolve(tor_world::Shared::new(spec), rules).expect("valid test anatomy")
    }
    /// This anatomy with an edited specification, resolved again.
    pub(crate) fn edited(
        &self,
        rules: &crate::rules::Ruleset,
        edit: impl FnOnce(&mut AnatomySpec),
    ) -> Self {
        let mut spec = (*self.spec).clone();
        edit(&mut spec);
        Self::resolved(spec, rules)
    }
}
impl std::ops::Deref for Anatomy {
    type Target = AnatomySpec;
    fn deref(&self) -> &AnatomySpec {
        &self.spec
    }
}

impl AnatomySpec {
    pub fn from_rules(rules: &crate::rules::Ruleset) -> Self {
        rules.constants().default_anatomy.clone()
    }
    pub fn valid(&self, rules: &crate::rules::Ruleset) -> bool {
        self.valid_with(|id| rules.equipment_slot(id))
    }
    pub(crate) fn valid_with<'a>(
        &self,
        slot_definition: impl Fn(&EquipmentSlot) -> Option<&'a crate::rules::EquipmentSlotDef>,
    ) -> bool {
        self.slots.len() <= crate::limits::EQUIPMENT_SOCKETS
            && self.slots.iter().all(|id| {
                slot_definition(id).is_some_and(|slot| {
                    slot.capacity.valid()
                        && slot
                            .capacity
                            .resource()
                            .is_none_or(|resource| self.capacities.get(resource).is_some())
                })
            })
            && self.primary_attack_socket.socket().is_none_or(|index| {
                self.slots
                    .get(usize::from(index.0))
                    .and_then(&slot_definition)
                    .is_some_and(|slot| slot.requires_attack)
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentSpec {
    pub slot: EquipmentSlot,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub periodic_relocation: Option<crate::PeriodicRelocation>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub armor: Option<crate::ArmorSpec>,
    pub attack: Option<crate::attacks::MeleeAttack>,
    pub weapon_profile: Option<crate::weapon_profiles::WeaponProfileSpec>,
    pub modifiers: Vec<crate::rules::Modifier>,
    /// Numeric modifiers scaled by the exact instance potency before the source fold.
    pub potency_modifiers: Vec<crate::rules::Modifier>,
}
impl<'de> Deserialize<'de> for EquipmentSpec {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            slot: EquipmentSlot,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            periodic_relocation: Option<crate::PeriodicRelocation>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            armor: Option<crate::ArmorSpec>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            attack: Option<crate::attacks::MeleeAttack>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            weapon_profile: Option<crate::weapon_profiles::WeaponProfileSpec>,
            #[serde(deserialize_with = "read_equipment_modifiers")]
            modifiers: Vec<crate::rules::Modifier>,
            #[serde(deserialize_with = "read_equipment_modifiers")]
            potency_modifiers: Vec<crate::rules::Modifier>,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        let equipment = Self {
            slot: fields.slot,
            periodic_relocation: fields.periodic_relocation,
            armor: fields.armor,
            attack: fields.attack,
            weapon_profile: fields.weapon_profile,
            modifiers: fields.modifiers,
            potency_modifiers: fields.potency_modifiers,
        };
        if !equipment.valid_shape() {
            return Err(serde::de::Error::custom("invalid equipment"));
        }
        Ok(equipment)
    }
}
fn read_equipment_modifiers<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<crate::rules::Modifier>, D::Error> {
    Ok(crate::bounded::Bounded::<crate::rules::Modifier, { crate::limits::MODIFIERS_PER_SOURCE }>::deserialize(d)?.0)
}
impl EquipmentSpec {
    /// A magical stick can also be a plain one-grip melee weapon. Keep this
    /// author/runtime allowlist separate from stackable or projectile weapons.
    pub fn supports_device(&self, class: ItemClass) -> bool {
        class == ItemClass::Wand
            && self.slot.as_str() == "weapon"
            && self.attack.is_some()
            && self.armor.is_none()
            && self.weapon_profile.is_none()
            && self.periodic_relocation.is_none()
            && self.modifiers.is_empty()
            && self.potency_modifiers.is_empty()
    }

    /// Shared author/runtime allowlist for homogeneous standalone weapon stacks.
    /// The containing item must still reject other capabilities and validate rules.
    pub fn supports_stacking(&self, class: ItemClass) -> bool {
        class == ItemClass::Weapon
            && self.attack.is_some()
            && self.armor.is_none()
            && self.periodic_relocation.is_none()
            && self.modifiers.is_empty()
            && self.potency_modifiers.is_empty()
            && self
                .weapon_profile
                .as_ref()
                .is_some_and(|profile| profile.launcher.is_none())
    }
    pub fn valid_shape(&self) -> bool {
        self.potency_modifiers
            .len()
            .saturating_add(self.modifiers.len())
            <= crate::limits::MODIFIERS_PER_SOURCE
            && self
                .periodic_relocation
                .is_none_or(crate::PeriodicRelocation::valid)
            && self.scaled_potency_modifiers(1).is_some()
            && self.armor.is_none_or(crate::ArmorSpec::valid)
            && (self.weapon_profile.is_none() || self.attack.is_some())
            && self.modifiers_with_armor(0).is_some_and(|modifiers| {
                modifiers.len().saturating_add(self.potency_modifiers.len())
                    <= crate::limits::MODIFIERS_PER_SOURCE
                    && crate::rules::validate_modifier_shapes(&modifiers).is_ok()
            })
    }
    pub fn validate_rules(
        &self,
        class: ItemClass,
        rules: &crate::rules::Ruleset,
    ) -> Result<(), crate::rules::RulesetError> {
        if !self.valid_shape() {
            return Err(crate::rules::RulesetError::Bound {
                field: "equipment_modifiers".into(),
            });
        }
        let slot = rules.equipment_slot(&self.slot).ok_or_else(|| {
            crate::rules::RulesetError::UnknownReference {
                category: "equipment_slot",
                id: self.slot.to_string(),
            }
        })?;
        if self
            .armor
            .is_some_and(|armor| !armor.valid() || class != ItemClass::Armor)
            || !slot.compatible_classes.contains(&class)
            || slot.requires_attack != self.attack.is_some()
        {
            return Err(crate::rules::RulesetError::Bound {
                field: "equipment_capability".into(),
            });
        }
        rules.validate_modifiers(&self.potency_modifiers)?;
        rules.validate_modifiers(&self.modifiers_with_armor(0).ok_or_else(|| {
            crate::rules::RulesetError::Bound {
                field: "armor_reduction".into(),
            }
        })?)?;
        if let Some(profile) = &self.weapon_profile {
            let validated =
                profile
                    .validate(rules)
                    .map_err(|_| crate::rules::RulesetError::Bound {
                        field: "weapon_profile".into(),
                    })?;
            if validated.maximum_grip_demand() > 1
                && matches!(
                    slot.capacity,
                    crate::equipment_capacity::EquipmentCapacityUse::None
                )
            {
                return Err(crate::rules::RulesetError::Bound {
                    field: "weapon_profile_capacity".into(),
                });
            }
        }
        if let Some(attack) = &self.attack {
            if attack.damage_enchantment() != 0 {
                return Err(crate::rules::RulesetError::Bound {
                    field: "equipment_capability".into(),
                });
            }
            rules.validate_damage(attack.damage())?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumableSpec {
    pub descriptors: Vec<crate::content_ids::DescriptorId>,
    pub discovery: crate::ItemDiscovery,
    pub effects: Vec<crate::rules::Effect>,
}
impl<'de> Deserialize<'de> for ConsumableSpec {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(deserialize_with = "crate::magic_items::read_payload_descriptors")]
            descriptors: Vec<crate::content_ids::DescriptorId>,
            discovery: crate::ItemDiscovery,
            #[serde(deserialize_with = "crate::magic_items::read_readable_effects")]
            effects: Vec<crate::rules::Effect>,
        }
        let f: Fields = crate::bounded::named_map(d)?;
        let spec = Self {
            descriptors: f.descriptors,
            discovery: f.discovery,
            effects: f.effects,
        };
        if !spec.valid() {
            return Err(serde::de::Error::custom("invalid consumable capability"));
        }
        Ok(spec)
    }
}

/// Edibility is an explicit capability, independent of item class or identity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EdibleSpec {
    pub nutrition: crate::rules::AmountExpr,
}
impl<'de> Deserialize<'de> for EdibleSpec {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(deserialize_with = "read_edible_amount")]
            nutrition: crate::rules::AmountExpr,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            nutrition: fields.nutrition,
        })
    }
}
impl EdibleSpec {
    pub fn valid(&self) -> bool {
        match &self.nutrition {
            crate::rules::AmountExpr::Fixed { amount } => {
                (1..=crate::limits::NUMERIC as u32).contains(amount)
            }
            crate::rules::AmountExpr::Rolled { dice } => {
                crate::dice::DicePool::new(dice.count, dice.sides, dice.bonus)
                    .is_ok_and(|pool| pool.minimum() > 0)
            }
        }
    }
    pub fn effects(&self) -> [crate::rules::Effect; 1] {
        [crate::rules::Effect::Nourish {
            amount: self.nutrition.clone(),
        }]
    }
}

// Edible operands own exact named shapes at both nested boundaries without
// changing the decoding contract of unrelated authored effect expressions.
fn read_edible_amount<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<crate::rules::AmountExpr, D::Error> {
    #[derive(Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
    enum Fields {
        Fixed {
            amount: u32,
        },
        Rolled {
            #[serde(deserialize_with = "crate::bounded::named_map")]
            dice: crate::rules::DiceExpr,
        },
    }
    Ok(match crate::bounded::named_map(deserializer)? {
        Fields::Fixed { amount } => crate::rules::AmountExpr::Fixed { amount },
        Fields::Rolled { dice } => crate::rules::AmountExpr::Rolled { dice },
    })
}

/// Data disclosed for a validated equipment-slot content reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipmentSlotView {
    pub id: EquipmentSlot,
    pub name: String,
    pub equipped_phrase: String,
    pub requires_attack: bool,
}
impl From<&crate::rules::EquipmentSlotDef> for EquipmentSlotView {
    fn from(value: &crate::rules::EquipmentSlotDef) -> Self {
        Self {
            id: value.id.clone(),
            name: value.name.clone(),
            equipped_phrase: value.equipped_phrase.clone(),
            requires_attack: value.requires_attack,
        }
    }
}

/// Closed paid device refusal; does not disclose identity, Health or recipients.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemRefusal {
    TooWeak,
}
impl<'de> serde::Deserialize<'de> for ItemRefusal {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match <String as serde::Deserialize>::deserialize(d)?.as_str() {
            "too_weak" => Ok(Self::TooWeak),
            _ => Err(serde::de::Error::custom("unknown item refusal")),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRefusalView {
    pub work: Work,
    pub reason: ItemRefusal,
}

/// Controlled actor's anatomy and carried-item affordances. Equipment statistics
/// remain absent until that actor knows the item's identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InteractionView {
    pub identification: Option<crate::IdentificationChoiceView>,
    pub completed: Vec<ItemCompletionView>,
    pub refused: Vec<ItemRefusalView>,
    pub curse_blocked: Vec<ItemId>,
    pub slots: Vec<EquipmentSlotView>,
    pub preparation: Option<PreparationView>,
    pub inventory: Vec<ItemInteractionView>,
}
/// An authorized completion receipt retains the exact preparation it ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemCompletionView {
    pub work: Work,
    pub intention: Option<crate::IntentionId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparationView {
    pub work: Work,
    pub remaining: u64,
    pub active: bool,
}
/// Remembered instance enchantments, not a resolved attack or damage total.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProjectileBonusView {
    pub hit: i32,
    pub damage: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemInteractionView {
    pub identifies: Vec<crate::ItemClass>,
    pub throw_range: Option<crate::weapon_profiles::RangeBands>,
    pub launch_range: Option<crate::weapon_profiles::RangeBands>,
    pub portable_light: Option<crate::PortableLightView>,
    pub item: ItemId,
    pub slot: Option<EquipmentSlotView>,
    pub equipped_slot: Option<EquipmentSlotId>,
    pub known_equipment: Option<EquipmentSpec>,
    pub known_projectile_bonus: Option<ProjectileBonusView>,
    pub known_cursed: Option<bool>,
    pub known_protected: Option<bool>,
    pub drinkable: bool,
    pub readable: bool,
    pub zappable: bool,
    pub device_activation: Option<crate::DeviceActivation>,
    pub charges: Option<u16>,
    pub edible: bool,
}
impl ConsumableSpec {
    pub fn valid(&self) -> bool {
        self.discovery != crate::ItemDiscovery::DiscernibleEffect
            && crate::magic_items::valid_payload_descriptor_shape(&self.descriptors)
            && !self.effects.is_empty()
            && self.effects.len() <= crate::limits::CONSUMABLE_EFFECTS
            && self
                .effects
                .iter()
                .all(|effect| effect.valid_shape() && !effect.spatial())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Work {
    Escape {
        hold: crate::linked_hold::HoldId,
    },
    Respec {
        basis: crate::player_advancement::AdvancementBasis,
        replacement: crate::player_respec::ReplacementOperation,
        supplies: crate::supplies::SupplySelection,
    },
    UseAbility {
        id: crate::content_ids::AbilityId,
        invocation: crate::abilities::AbilityInvocation,
        supplies: crate::supplies::SupplySelection,
    },
    Equip {
        item: ItemId,
        slot: EquipmentSlotId,
    },
    Unequip {
        item: ItemId,
    },
    Ignite {
        item: ItemId,
    },
    Extinguish {
        item: ItemId,
    },
    Drink {
        item: ItemId,
    },
    Read {
        item: ItemId,
    },
    Zap {
        item: ItemId,
        aim: crate::DeviceAim,
    },
    Eat {
        item: ItemId,
    },
}
impl<'de> serde::Deserialize<'de> for Work {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
        enum Fields {
            Escape {
                hold: crate::linked_hold::HoldId,
            },
            Respec {
                basis: crate::player_advancement::AdvancementBasis,
                replacement: crate::player_respec::ReplacementOperation,
                supplies: crate::supplies::SupplySelection,
            },
            UseAbility {
                id: crate::content_ids::AbilityId,
                invocation: crate::abilities::AbilityInvocation,
                supplies: crate::supplies::SupplySelection,
            },
            Equip {
                item: ItemId,
                slot: EquipmentSlotId,
            },
            Unequip {
                item: ItemId,
            },
            Ignite {
                item: ItemId,
            },
            Extinguish {
                item: ItemId,
            },
            Drink {
                item: ItemId,
            },
            Read {
                item: ItemId,
            },
            Zap {
                item: ItemId,
                aim: crate::DeviceAim,
            },
            Eat {
                item: ItemId,
            },
        }
        Ok(match crate::bounded::named_map(deserializer)? {
            Fields::Escape { hold } => Self::Escape { hold },
            Fields::Respec {
                basis,
                replacement,
                supplies,
            } => Self::Respec {
                basis,
                replacement,
                supplies,
            },
            Fields::UseAbility {
                id,
                invocation,
                supplies,
            } => Self::UseAbility {
                id,
                invocation,
                supplies,
            },
            Fields::Equip { item, slot } => Self::Equip { item, slot },
            Fields::Unequip { item } => Self::Unequip { item },
            Fields::Ignite { item } => Self::Ignite { item },
            Fields::Extinguish { item } => Self::Extinguish { item },
            Fields::Drink { item } => Self::Drink { item },
            Fields::Read { item } => Self::Read { item },
            Fields::Zap { item, aim } => Self::Zap { item, aim },
            Fields::Eat { item } => Self::Eat { item },
        })
    }
}

impl Work {
    /// The prepared work an action starts; `None` for immediate actions.
    /// This is the inverse of [`Work::action`].
    pub(crate) fn from_action(action: Action) -> Option<Self> {
        Some(match action {
            Action::Escape { hold } => Self::Escape { hold },
            Action::Respec {
                basis,
                replacement,
                supplies,
            } => Self::Respec {
                basis,
                replacement,
                supplies,
            },
            Action::UseAbility {
                id,
                invocation,
                supplies,
            } => Self::UseAbility {
                id,
                invocation,
                supplies,
            },
            Action::Equip { item, slot } => Self::Equip { item, slot },
            Action::Unequip { item } => Self::Unequip { item },
            Action::Ignite { item } => Self::Ignite { item },
            Action::Extinguish { item } => Self::Extinguish { item },
            Action::Drink { item } => Self::Drink { item },
            Action::Read { item } => Self::Read { item },
            Action::Zap { item, aim } => Self::Zap { item, aim },
            Action::Eat { item } => Self::Eat { item },
            _ => return None,
        })
    }

    pub fn action(&self) -> Action {
        match self {
            Self::Escape { hold } => Action::Escape { hold: *hold },
            Self::Respec {
                basis,
                replacement,
                supplies,
            } => Action::Respec {
                basis: basis.clone(),
                replacement: replacement.clone(),
                supplies: supplies.clone(),
            },
            Self::UseAbility {
                id,
                invocation,
                supplies,
            } => Action::UseAbility {
                id: id.clone(),
                invocation: *invocation,
                supplies: supplies.clone(),
            },
            Self::Equip { item, slot } => Action::Equip {
                item: *item,
                slot: *slot,
            },
            Self::Unequip { item } => Action::Unequip { item: *item },
            Self::Ignite { item } => Action::Ignite { item: *item },
            Self::Extinguish { item } => Action::Extinguish { item: *item },
            Self::Drink { item } => Action::Drink { item: *item },
            Self::Read { item } => Action::Read { item: *item },
            Self::Zap { item, aim } => Action::Zap {
                item: *item,
                aim: *aim,
            },
            Self::Eat { item } => Action::Eat { item: *item },
        }
    }
    pub fn target(&self) -> Option<ActorId> {
        match self {
            Self::UseAbility { invocation, .. } => match invocation.aim {
                crate::abilities::AbilityAim::ActorTarget { target }
                | crate::abilities::AbilityAim::ContactTarget { target } => Some(target),
                _ => None,
            },
            Self::Escape { .. }
            | Self::Respec { .. }
            | Self::Equip { .. }
            | Self::Unequip { .. }
            | Self::Ignite { .. }
            | Self::Extinguish { .. }
            | Self::Read { .. }
            | Self::Zap { .. }
            | Self::Drink { .. }
            | Self::Eat { .. } => None,
        }
    }
    pub fn item(&self) -> Option<ItemId> {
        match self {
            Self::Escape { .. } | Self::UseAbility { .. } | Self::Respec { .. } => None,
            Self::Equip { item, .. }
            | Self::Unequip { item }
            | Self::Ignite { item }
            | Self::Extinguish { item }
            | Self::Read { item }
            | Self::Zap { item, .. }
            | Self::Drink { item }
            | Self::Eat { item } => Some(*item),
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Self::Escape { .. } => "escape",
            Self::UseAbility { .. } => "use ability",
            Self::Respec { .. } => "replace advancement",
            Self::Equip { .. } => "equip",
            Self::Unequip { .. } => "remove",
            Self::Ignite { .. } => "ignite",
            Self::Extinguish { .. } => "extinguish",
            Self::Drink { .. } => "drink",
            Self::Read { .. } => "read",
            Self::Zap { .. } => "zap",
            Self::Eat { .. } => "eat",
        }
    }
    pub(crate) fn structural_valid(&self, actor: ActorId) -> bool {
        match self {
            Self::Escape { hold } => hold.0 > 0 && hold.0 < u64::MAX,
            Self::Respec {
                basis, supplies, ..
            } => basis.valid() && basis.actor == actor && supplies.valid(1),
            Self::UseAbility {
                invocation,
                supplies,
                ..
            } => invocation.target(actor).0 > 0 && supplies.valid(crate::limits::SUPPLY_COSTS),
            Self::Equip { item, slot } => {
                item.0 > 0 && usize::from(slot.0) < crate::limits::EQUIPMENT_SOCKETS
            }
            Self::Unequip { item }
            | Self::Ignite { item }
            | Self::Extinguish { item }
            | Self::Read { item }
            | Self::Zap { item, .. }
            | Self::Drink { item }
            | Self::Eat { item } => item.0 > 0,
        }
    }
}

impl Game {
    pub fn configure_anatomy(
        &mut self,
        actor: ActorId,
        anatomy: AnatomySpec,
    ) -> Result<(), GameError> {
        let mut actor = self.actors.get_mut(&actor).ok_or(GameError::UnknownActor)?;
        if !anatomy.valid(&self.content.rules)
            || !actor.equipment.is_empty()
            || actor.pending.is_some()
            || actor
                .combat
                .as_ref()
                .map(|combat| combat.creature())
                .is_some_and(|creature| creature.derived().anatomy != anatomy)
        {
            return Err(GameError::Build(
                crate::creatures::BuildError::InvalidDefinition,
            ));
        }
        actor.anatomy = Anatomy::resolve(tor_world::Shared::new(anatomy), &self.content.rules)
            .ok_or(GameError::Build(
                crate::creatures::BuildError::InvalidDefinition,
            ))?;
        Ok(())
    }
    pub fn anatomy(&self, actor: ActorId) -> Option<&AnatomySpec> {
        Some(&self.actors.get(&actor)?.anatomy)
    }
    pub fn equipment(&self, actor: ActorId) -> Option<&BTreeMap<EquipmentSlotId, ItemId>> {
        Some(&self.actors.get(&actor)?.equipment)
    }
    pub fn equip_authored(
        &mut self,
        actor: ActorId,
        item: ItemId,
        slot: EquipmentSlotId,
    ) -> Result<(), GameError> {
        self.item_work_duration(actor, Work::Equip { item, slot })?;
        let mut equipment = self
            .actors
            .get(&actor)
            .ok_or(GameError::UnknownActor)?
            .equipment
            .clone();
        equipment.insert(slot, item);
        self.set_actor_equipment(actor, equipment)
    }

    /// Structural occupancy is checked independently of the actor's optional
    /// combat component. This is the shared boundary for resource demand.
    fn equipment_capacity_state(
        &self,
        actor: ActorId,
        equipment: &BTreeMap<EquipmentSlotId, ItemId>,
    ) -> Option<
        BTreeMap<
            crate::content_ids::EquipmentCapacityId,
            crate::equipment_capacity::EquipmentCapacityDeficit,
        >,
    > {
        let owner = self.actors.get(&actor)?;
        self.equipment_capacity_state_for(actor, owner, equipment)
    }

    /// Validate the candidate's anatomy and expertise, not its published predecessor.
    fn equipment_capacity_state_for(
        &self,
        actor: ActorId,
        owner: &crate::Actor,
        equipment: &BTreeMap<EquipmentSlotId, ItemId>,
    ) -> Option<
        BTreeMap<
            crate::content_ids::EquipmentCapacityId,
            crate::equipment_capacity::EquipmentCapacityDeficit,
        >,
    > {
        let anatomy = &owner.anatomy;
        let no_expertise = crate::expertise::ExpertiseOwnership::default();
        let expertises = owner.combat.as_ref().map_or(&no_expertise, |combat| {
            &combat.creature().derived().expertises
        });
        self.equipment_capacity_state_for_facts(actor, anatomy, expertises, equipment)
    }

    pub(crate) fn equipment_capacity_state_for_facts(
        &self,
        actor: ActorId,
        anatomy: &AnatomySpec,
        expertises: &crate::expertise::ExpertiseOwnership,
        equipment: &BTreeMap<EquipmentSlotId, ItemId>,
    ) -> Option<
        BTreeMap<
            crate::content_ids::EquipmentCapacityId,
            crate::equipment_capacity::EquipmentCapacityDeficit,
        >,
    > {
        let mut demands = Vec::new();
        for (socket, item) in equipment {
            let slot = self
                .content
                .rules
                .equipment_slot(anatomy.slots.get(usize::from(socket.0))?)?;
            let item = self.items.get(item)?;
            if item.location != ItemLocation::Carried(actor)
                || item.quantity != 1
                || item.spec.equipment.as_ref()?.slot != slot.id
            {
                return None;
            }
            if let crate::equipment_capacity::EquipmentCapacityUse::Shared { resource, units } =
                &slot.capacity
            {
                let profile = item
                    .spec
                    .equipment
                    .as_ref()?
                    .weapon_profile
                    .as_ref()
                    .map(|profile| profile.validate(&self.content.rules))
                    .transpose()
                    .ok()?;
                let minimum = profile
                    .as_ref()
                    .map_or(1, |profile| profile.minimum_grip_demand());
                let current = profile
                    .as_ref()
                    .map_or(1, |profile| profile.resolve(expertises).grip_demand());
                demands.push((
                    resource.clone(),
                    units.checked_mul(u16::from(minimum))?,
                    units.checked_mul(u16::from(current))?,
                ));
            }
        }
        crate::equipment_capacity::capacity_deficits(&anatomy.capacities, demands)
    }

    fn equipment_candidate(
        &self,
        actor: ActorId,
        equipment: BTreeMap<EquipmentSlotId, ItemId>,
    ) -> Result<crate::lifecycle::ActorOutcome, GameError> {
        self.equipment_candidate_with_frozen_pool(actor, equipment, None)
    }
    fn equipment_candidate_with_frozen_pool(
        &self,
        actor: ActorId,
        equipment: BTreeMap<EquipmentSlotId, ItemId>,
        frozen_pool: Option<&crate::content_ids::EquipmentCapacityId>,
    ) -> Result<crate::lifecycle::ActorOutcome, GameError> {
        let deficits = self
            .equipment_capacity_state(actor, &equipment)
            .ok_or(GameError::ItemUnavailable)?;
        let original = self.actors.get(&actor).ok_or(GameError::UnknownActor)?;
        for (socket, item) in &equipment {
            if original.equipment.get(socket) == Some(item) {
                continue;
            }
            let slot = original
                .anatomy
                .slot(usize::from(socket.0), &self.content.rules)
                .ok_or(GameError::ItemUnavailable)?;
            if slot.capacity.resource().is_some_and(|resource| {
                Some(resource) != frozen_pool && deficits.contains_key(resource)
            }) {
                return Err(GameError::ItemUnavailable);
            }
        }
        let mut outcome = self.settled_actor_outcome(actor)?;
        self.refresh_equipment_outcome(&mut outcome, equipment)?;
        Ok(outcome)
    }

    /// Recompile equipment on the caller's owned state, preserving already-paid
    /// resources and lifecycle changes in the same completion transaction.
    pub(crate) fn refresh_equipment_outcome(
        &self,
        outcome: &mut crate::lifecycle::ActorOutcome,
        equipment: BTreeMap<EquipmentSlotId, ItemId>,
    ) -> Result<(), GameError> {
        let actor = outcome.id;
        self.equipment_capacity_state_for(actor, &outcome.state, &equipment)
            .ok_or(GameError::ItemUnavailable)?;
        if let Some(combat) = outcome.state.combat.as_mut() {
            let sources = equipment
                .iter()
                .map(|(socket, id)| {
                    let item = self.items.get(id).ok_or(GameError::ItemUnavailable)?;
                    item.equipment_source(*id, *socket, &self.content.rules)
                        .ok_or(GameError::ItemUnavailable)
                })
                .collect::<Result<Vec<_>, GameError>>()?;
            let context = self.equipment_recovery_context(actor, &sources)?;
            let change = combat
                .set_equipment_in_context(sources, context)
                .map_err(GameError::Creature)?;
            if change.died {
                // The actor's remains are the next item where it stands.
                self.next_item_at(ItemLocation::Carried(actor))?;
            }
        }
        outcome.state.equipment = equipment;
        Ok(())
    }

    fn set_actor_equipment(
        &mut self,
        actor: ActorId,
        equipment: BTreeMap<EquipmentSlotId, ItemId>,
    ) -> Result<(), GameError> {
        let outcome = self.equipment_candidate(actor, equipment)?;
        let prepared = self.prepare_actor_outcome(outcome)?;
        self.publish_actor_effect(prepared, false)
    }
    /// Ordinary work may equip one homogeneous weapon unit, never the stack.
    /// Persisted equipment and its compiled sources still require singletons.
    pub(crate) fn item_equip_unit_available(&self, item: ItemId) -> bool {
        self.items.get(&item).is_some_and(|item| {
            item.quantity > 0
                && item.condition_valid()
                && (item.quantity == 1
                    || (item.spec.stackable && item.spec.stackable_weapon_shape()))
        })
    }

    /// A throw temporarily allocates one unit to a free socket without equipping
    /// its entire carried stack. Ordinary equip extracts a reserved singleton.
    pub(crate) fn item_socket_available(
        &self,
        actor: ActorId,
        item: ItemId,
        slot: EquipmentSlotId,
    ) -> bool {
        let Some(owner) = self.actors.get(&actor).filter(|owner| owner.alive()) else {
            return false;
        };
        self.items.get(&item).is_some_and(|source| {
            source.location == ItemLocation::Carried(actor)
                && source.spec.equipment.as_ref().is_some_and(|gear| {
                    owner.anatomy.slots.get(usize::from(slot.0)) == Some(&gear.slot)
                        && !owner.equipment.contains_key(&slot)
                        && !owner.equipment.values().any(|id| *id == item)
                })
        })
    }
    /// Recheck only live item references and socket eligibility. Captured effects,
    /// costs and timing remain owned by the original plan.
    pub(crate) fn item_work_available(&self, actor: ActorId, work: &Work) -> bool {
        let Some(a) = self.actors.get(&actor).filter(|actor| actor.alive()) else {
            return false;
        };
        let Some(item) = work.item() else {
            return false;
        };
        let Some(i) = self
            .items
            .get(&item)
            .filter(|item| item.location == ItemLocation::Carried(actor))
        else {
            return false;
        };
        match work {
            Work::Equip { slot, .. } => {
                self.item_equip_unit_available(item)
                    && self.item_socket_available(actor, item, *slot)
            }
            Work::Unequip { .. } => {
                i.spec.equipment.is_some() && a.equipment.values().any(|id| *id == item)
            }
            Work::Ignite { .. } => self.light_work_available(actor, item, true),
            Work::Extinguish { .. } => self.light_work_available(actor, item, false),
            Work::Drink { .. } => i.spec.consumable.is_some() && a.combat.is_some(),
            Work::Read { .. } => {
                i.spec.readable.is_some() && a.combat.is_some() && a.identification.is_none()
            }
            Work::Zap { .. } => {
                i.spec.device.is_some() && i.charges.is_some() && a.combat.is_some()
            }
            Work::Eat { .. } => i.spec.edible.is_some() && a.combat.is_some(),
            Work::Escape { .. } | Work::UseAbility { .. } | Work::Respec { .. } => false,
        }
    }
    fn item_work_duration(&self, actor: ActorId, work: Work) -> Result<u64, GameError> {
        let a = self
            .actors
            .get(&actor)
            .filter(|actor| actor.alive())
            .ok_or(GameError::UnknownActor)?;
        let item = work.item().ok_or(GameError::ItemUnavailable)?;
        let i = self
            .items
            .get(&item)
            .filter(|i| i.location == ItemLocation::Carried(actor))
            .ok_or(GameError::ItemUnavailable)?;
        let timing = &self.content.rules.constants().item_timing;
        let turns = match work {
            Work::Equip { slot, .. } => {
                let equipment = i
                    .spec
                    .equipment
                    .as_ref()
                    .ok_or(GameError::ItemUnavailable)?;
                if a.anatomy.slots.get(usize::from(slot.0)) != Some(&equipment.slot)
                    || a.equipment.contains_key(&slot)
                    || a.equipment.values().any(|id| *id == item)
                {
                    return Err(GameError::ItemUnavailable);
                }
                if !self.item_equip_unit_available(item) {
                    return Err(GameError::ItemUnavailable);
                }
                if i.quantity == 1 {
                    let mut candidate = a.equipment.clone();
                    candidate.insert(slot, item);
                    if let Err(error) = self.equipment_candidate(actor, candidate) {
                        // The complete actor projection can also reject non-capacity
                        // changes. Only disclose grip when the allocation proves it.
                        if matches!(
                            self.capture_carried_weapon_allocation(actor, item, slot),
                            Err(GameError::InsufficientGrip)
                        ) {
                            return Err(GameError::InsufficientGrip);
                        }
                        return Err(error);
                    }
                } else {
                    // The captured target/occupant profiles prove the capacity
                    // of ONE unit without weakening persisted equipment shape.
                    self.capture_carried_weapon_allocation(actor, item, slot)?;
                    self.next_item_at(ItemLocation::Carried(actor))?;
                }
                // Quickdraw is canonical zero-time work. Do not scale or bound
                // the unused ordinary equip duration before applying that trait.
                if self
                    .capture_equip_allocation(actor, item, slot)?
                    .quickdraw(&self.content.rules)
                {
                    return Ok(0);
                }
                self.content
                    .rules
                    .equipment_slot(&equipment.slot)
                    .ok_or(GameError::ItemUnavailable)?
                    .equip_turns
            }
            Work::Unequip { .. } => {
                if !a.equipment.values().any(|id| *id == item) {
                    return Err(GameError::ItemUnavailable);
                }
                let mut candidate = a.equipment.clone();
                candidate.retain(|_, equipped| *equipped != item);
                self.equipment_candidate(actor, candidate)?;
                self.content
                    .rules
                    .equipment_slot(
                        &i.spec
                            .equipment
                            .as_ref()
                            .ok_or(GameError::ItemUnavailable)?
                            .slot,
                    )
                    .ok_or(GameError::ItemUnavailable)?
                    .unequip_turns
            }
            Work::Ignite { .. } | Work::Extinguish { .. } => {
                if !self.light_work_available(actor, item, matches!(work, Work::Ignite { .. })) {
                    return Err(GameError::ItemUnavailable);
                }
                timing.consume_turns
            }
            Work::Drink { .. } => {
                if i.spec.consumable.is_none() || a.combat.is_none() {
                    return Err(GameError::ItemUnavailable);
                }
                timing.consume_turns
            }
            Work::Read { .. } => {
                if i.spec.readable.is_none() || a.combat.is_none() || a.identification.is_some() {
                    return Err(GameError::ItemUnavailable);
                }
                timing.consume_turns
            }
            Work::Zap { .. } => {
                if i.spec.device.is_none() || i.charges.is_none() || a.combat.is_none() {
                    return Err(GameError::ItemUnavailable);
                }
                timing.consume_turns
            }
            Work::Eat { .. } => {
                if i.spec.edible.is_none() || a.combat.is_none() {
                    return Err(GameError::ItemUnavailable);
                }
                timing.consume_turns
            }
            Work::Escape { .. } | Work::UseAbility { .. } | Work::Respec { .. } => {
                return Err(GameError::ItemUnavailable);
            }
        };
        let duration = a
            .turn_ticks
            .get()
            .checked_mul(turns)
            .filter(|duration| *duration <= crate::limits::NUMERIC as u64)
            .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
        a.action_duration()
            .apply_bounded(duration)
            .map_err(GameError::Build)
    }
    pub(crate) fn plan_work(
        &self,
        actor: ActorId,
        work: Work,
    ) -> Result<crate::abilities::Plan, GameError> {
        if let Some(preparation) = self.preparation(actor).filter(|p| p.plan.work() == work) {
            if self.preparation_still_available(preparation, None) {
                return Ok(preparation.plan.clone());
            }
            return Err(GameError::Rule(crate::abilities::RuleError::OutOfReach));
        }
        if let Work::Escape { hold } = &work {
            return self.escape_plan(actor, *hold);
        }
        if let Work::UseAbility {
            id,
            invocation,
            supplies,
        } = &work
        {
            let plan = self.ability_plan_with_supplies(actor, id, *invocation, supplies.clone())?;
            self.item_allocation(&plan)?;
            return Ok(plan);
        }
        if let Work::Respec {
            basis,
            replacement,
            supplies,
        } = work
        {
            return self.respec_plan(actor, basis, replacement, supplies);
        }
        let preparation = self.item_work_duration(actor, work.clone())?;
        if let Work::Zap { item, aim } = work {
            let ray = self.compile_device_plan(actor, item, aim, preparation)?;
            self.item_allocation(&ray)?;
            return Ok(ray);
        }
        let plan = match work {
            Work::Escape { .. } | Work::Respec { .. } | Work::Zap { .. } => {
                unreachable!("distinct frozen plan")
            }
            Work::Equip { item, slot } => {
                let allocation = self.capture_equip_allocation(actor, item, slot)?;
                crate::abilities::Plan::Equip {
                    actor,
                    item,
                    slot,
                    preparation: if allocation.quickdraw(&self.content.rules) {
                        0
                    } else {
                        preparation
                    },
                    allocation,
                }
            }
            Work::Ignite { item } => crate::abilities::Plan::Ignite {
                actor,
                item,
                preparation,
            },
            Work::Extinguish { item } => crate::abilities::Plan::Extinguish {
                actor,
                item,
                preparation,
            },
            Work::Unequip { item } => crate::abilities::Plan::Unequip {
                actor,
                item,
                preparation,
            },
            Work::Eat { item } => {
                let edible = self
                    .items
                    .get(&item)
                    .and_then(|item| item.spec.edible.as_ref())
                    .ok_or(GameError::ItemUnavailable)?;
                crate::abilities::Plan::Eat {
                    actor,
                    item,
                    preparation,
                    effects: self.effect_plan(actor, &edible.effects())?,
                }
            }
            Work::Read { item } => {
                let readable = self
                    .items
                    .get(&item)
                    .and_then(|i| i.spec.readable.as_ref())
                    .ok_or(GameError::ItemUnavailable)?;
                crate::abilities::Plan::Read {
                    control: readable.control.clone(),
                    actor,
                    item,
                    preparation,
                    descriptors: readable.descriptors.clone(),
                    effects: self.effect_plan(actor, &readable.effects)?,
                    identify: readable.identify.clone(),
                    discovery: readable.discovery,
                }
            }
            Work::Drink { item } => {
                let effects = &self
                    .items
                    .get(&item)
                    .and_then(|item| item.spec.consumable.as_ref())
                    .ok_or(GameError::ItemUnavailable)?
                    .effects;
                crate::abilities::Plan::Drink {
                    descriptors: self.items[&item]
                        .spec
                        .consumable
                        .as_ref()
                        .expect("validated consumable")
                        .descriptors
                        .clone(),
                    discovery: self.items[&item]
                        .spec
                        .consumable
                        .as_ref()
                        .expect("validated consumable")
                        .discovery,
                    actor,
                    item,
                    preparation,
                    effects: self.effect_plan(actor, effects)?,
                }
            }
            Work::UseAbility {
                id,
                invocation,
                supplies,
            } => return self.ability_plan_with_supplies(actor, &id, invocation, supplies),
        };
        self.item_allocation(&plan)?;
        if !plan.valid(&self.content.rules) {
            return Err(GameError::Rule(crate::abilities::RuleError::InvalidPlan));
        }
        Ok(plan)
    }
    pub(crate) fn visible_hostiles(&self, actor: ActorId) -> BTreeSet<ActorId> {
        let Ok(scene) = self.scene(actor) else {
            return BTreeSet::new();
        };
        self.hostiles_in_scene(actor, &scene)
    }
    pub(crate) fn hostiles_in_scene(
        &self,
        actor: ActorId,
        scene: &[tor_world::SightCell],
    ) -> BTreeSet<ActorId> {
        let Ok((_, sight)) = self.scene_snapshot(actor) else {
            return BTreeSet::new();
        };
        self.hostiles_in_projection(actor, scene, &sight, None)
    }
    pub(crate) fn hostiles_in_projection(
        &self,
        actor: ActorId,
        scene: &[tor_world::SightCell],
        sight: &[tor_world::SightCell],
        placement: Option<crate::abilities::Placement>,
    ) -> BTreeSet<ActorId> {
        self.perception_projection_at(actor, scene, sight, placement)
            .unwrap_or_default()
            .into_iter()
            .filter(|(id, row)| {
                *id != actor
                    && self.alive(*id)
                    && self.perceived_hostile(actor, *id, row.disclosure)
            })
            .map(|(id, _)| id)
            .collect()
    }

    pub(crate) fn visible_threats(
        &self,
        actor: ActorId,
    ) -> BTreeSet<crate::perception::PerceivedThreat> {
        let Ok((scene, sight)) = self.scene_snapshot(actor) else {
            return BTreeSet::new();
        };
        self.perception_projection(actor, &scene, &sight)
            .unwrap_or_default()
            .into_iter()
            .filter(|(id, row)| {
                *id != actor
                    && self.alive(*id)
                    && self.perceived_hostile(actor, *id, row.disclosure)
            })
            .filter_map(|(actor, row)| {
                Some(crate::perception::PerceivedThreat {
                    actor,
                    reference: row.disclosure.reference()?,
                })
            })
            .collect()
    }
    pub(crate) fn start_work(
        &mut self,
        plan: crate::abilities::Plan,
        intention: Option<crate::IntentionId>,
    ) -> Result<(), GameError> {
        self.start_work_with_credit(plan, intention, false)
    }
    pub(crate) fn start_readied_work(
        &mut self,
        plan: crate::abilities::Plan,
        intention: crate::IntentionId,
    ) -> Result<(), GameError> {
        let actor = self
            .actors
            .get(&plan.actor())
            .ok_or(GameError::UnknownActor)?;
        if !actor.readied_ambush.valid_for(actor)
            || !matches!(&actor.readied_ambush, crate::readied_ambush::ReadiedAmbush::Ready {ability, ..} if plan.ability_id() == Some(ability))
        {
            return Err(GameError::Rule(crate::abilities::RuleError::InvalidPlan));
        }
        self.start_work_with_credit(plan, Some(intention), true)
    }
    fn start_work_with_credit(
        &mut self,
        plan: crate::abilities::Plan,
        intention: Option<crate::IntentionId>,
        readied_credit: bool,
    ) -> Result<(), GameError> {
        // Owned/frozen operands are admitted against pinned source semantics,
        // never today's equipment. Reject before time, retirement, or payment.
        if !plan.valid(self.content.rules()) || !self.plan_source_valid(&plan) {
            return Err(GameError::Rule(crate::abilities::RuleError::InvalidPlan));
        }
        let actor = plan.actor();
        if plan
            .as_ability()
            .is_some_and(|ability| !self.frozen_weapon_available(actor, &ability.weapon))
        {
            return Err(GameError::ItemUnavailable);
        }
        self.settle_actor_time(actor)?;
        if let crate::abilities::Plan::Escape(escape) = &plan {
            self.settle_actor_time(escape.holder)?;
            if !self.escape_plan_available(escape) {
                return Err(GameError::Rule(crate::abilities::RuleError::OutOfReach));
            }
        }
        if matches!(plan, crate::abilities::Plan::Respec(_)) && !self.respec_environment_safe(actor)
        {
            return Err(GameError::ActorBusy);
        }
        let resuming = self
            .preparation(actor)
            .is_some_and(|pending| pending.plan == plan);
        if self
            .preparation(actor)
            .is_some_and(|pending| pending.has_prefix() && pending.plan != plan)
        {
            return Err(GameError::Rule(crate::abilities::RuleError::InvalidPlan));
        }
        // Capture touch-owned provenance before readiness/guise retirement. A
        // resumed plan never acquires or refreshes continuation memory.
        let touch_continuation = if resuming {
            None
        } else {
            self.touch_continuation(&plan, readied_credit)?
        };
        if !resuming && self.preparation(actor).is_some() {
            let mut retirement = self.actor_outcome(actor)?;
            retirement.discard(self.tick)?;
            self.apply_outcome(retirement)?;
        }
        let item_payment = if resuming {
            self.preparation(actor)
                .expect("same preparation")
                .item_payment
                .clone()
        } else {
            self.reserve_item_payment(&plan, intention)?
        };
        // Validation/admission only previews token identities. The same owned
        // plan is claimed here, inside the action transaction, before work starts.
        for holder_id in plan
            .tokens()
            .filter(|_| !resuming)
            .map(|token| token.holder)
            .collect::<BTreeSet<_>>()
        {
            let tokens: Vec<_> = plan
                .tokens()
                .filter(|token| token.holder == holder_id)
                .cloned()
                .collect();
            let mut holder = self.settled_actor_outcome(holder_id)?;
            holder
                .state
                .combat
                .as_mut()
                .ok_or(GameError::UnknownActor)?
                .reserve_tokens(&tokens, actor)?;
            self.apply_outcome(holder)?;
        }
        let threats = if plan.work().item().is_some() {
            self.visible_threats(actor)
        } else {
            BTreeSet::new()
        };
        if threats.len() > crate::limits::PUBLIC_AIM_OCCURRENCES {
            return Err(GameError::Rule(
                crate::abilities::RuleError::InvalidDefinition,
            ));
        }
        let mut outcome = self.actor_outcome(actor)?;
        let candidate = &mut outcome.state;
        if let Some(engagement) = touch_continuation {
            candidate.behavior.engagement = Some(engagement);
        }
        if readied_credit {
            candidate.readied_ambush.retire();
        }
        if candidate
            .pending
            .as_ref()
            .is_some_and(|p| p.plan.work() != plan.work())
        {
            candidate.cancel_preparation();
        }
        let (remaining, hold, origin, progress) = candidate
            .pending
            .as_ref()
            .filter(|p| p.plan.work() == plan.work())
            .map_or(
                (
                    if readied_credit {
                        0
                    } else {
                        plan.preparation()
                    },
                    intention,
                    intention,
                    crate::combat::PreparationProgress::new(&plan),
                ),
                |p| (p.remaining_at(self.tick), p.hold, p.origin, p.progress),
            );
        let paid = matches!(progress, crate::combat::PreparationProgress::Ability { next_strike, .. } if next_strike > 0);
        if let Some(cost) = plan.cost().filter(|_| !paid) {
            let owner = hold.ok_or(GameError::Schedule(crate::ScheduleError::InvalidIntention))?;
            let started = candidate
                .combat
                .as_mut()
                .ok_or(GameError::UnknownActor)?
                .start_preparation_cost(owner, cost)?;
            if self.survival_diagnostics.is_some() && started == crate::costs::StartCost::Started {
                for cost in cost.entries() {
                    crate::survival_diagnostics::checked_add(
                        outcome.survival.paid_start.get_mut(cost.resource),
                        u64::from(cost.start),
                        &mut outcome.survival.incomplete,
                    );
                }
            }
        }
        if !resuming {
            if let Some(ability) = plan.as_ability() {
                if ability.ambush.is_some() {
                    let owner = origin
                        .ok_or(GameError::Schedule(crate::ScheduleError::InvalidIntention))?;
                    if !candidate.guise.ambush_available() {
                        return Err(GameError::Rule(crate::abilities::RuleError::InvalidPlan));
                    }
                    candidate.guise.ambush =
                        crate::perception::AmbushState::Reserved { origin: owner };
                }
            }
            // Item-defined rays own hostile intent without making their private
            // definition an actor ability or acquiring a cooldown entitlement.
            let interaction_source = plan
                .as_ray()
                .map(|ray| &ray.ability)
                .or_else(|| plan.ability_id());
            if interaction_source.is_some_and(|ability| {
                self.content
                    .rules
                    .ability(ability)
                    .is_some_and(|definition| {
                        definition.interaction == crate::rules::Interaction::HostileToTarget
                    })
            }) {
                candidate.guise.reveal();
            }
            if let Some(ability) = plan.ability_id() {
                if let Some(cooldown) = plan.ability_cooldown() {
                    candidate
                        .combat
                        .as_mut()
                        .ok_or(GameError::UnknownActor)?
                        .start_preparation_cooldown(ability, cooldown.get())?;
                }
            }
        }
        candidate.pending = Some(Preparation {
            intention,
            origin,
            hold: if plan.cost().is_some() && !paid {
                hold
            } else {
                None
            },
            progress,
            item_payment,
            plan,
            threats,
            remaining,
            started: self.tick,
            active: true,
        });
        let pending = candidate.pending.as_ref().expect("installed preparation");
        self.tick
            .checked_add(pending.completion_delay(self.tick)?)
            .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
        candidate.ready_at = self
            .tick
            .checked_add(remaining)
            .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
        self.apply_outcome(outcome)?;
        self.ensure_preparation_residency(actor)
    }
    pub fn apply_effects(
        &mut self,
        actor: ActorId,
        effects: &[crate::rules::Effect],
    ) -> Result<bool, GameError> {
        self.with_effect_publication(|candidate| {
            candidate.apply_effects_in_transaction(actor, effects)
        })
    }
    pub(crate) fn apply_effects_in_transaction(
        &mut self,
        actor: ActorId,
        effects: &[crate::rules::Effect],
    ) -> Result<bool, GameError> {
        if effects.is_empty() {
            return Err(GameError::Rule(
                crate::abilities::RuleError::InvalidDefinition,
            ));
        }
        self.content
            .rules
            .validate_effects(effects)
            .map_err(|_| GameError::Rule(crate::abilities::RuleError::InvalidDefinition))?;
        self.settle_actor_time(actor)?;
        let plan = self.effect_plan(actor, effects)?;
        let creature = self.creature(actor).ok_or(GameError::UnknownActor)?;
        let resolution = crate::abilities::ResolutionPlan::Effects {
            actor,
            target: actor,
            effects: &plan,
        };
        let snapshot = crate::abilities::Snapshot::capture(&creature)
            .with_context(self.resolution_context(resolution, actor, actor)?);
        let mut rng = self.draws.stream(crate::DrawOwner::Actor(actor));
        let outcome = crate::abilities::resolve(resolution, &snapshot, &mut rng, &mut ())?;
        self.draws.store(crate::DrawOwner::Actor(actor), rng);
        let receipt = self.apply_resolved_outcome(
            outcome,
            crate::lifecycle::ResolutionPublication::Standalone,
            &mut crate::lifecycle::DamageActivityGuard::default(),
        )?;
        Ok(self.published_resolution(receipt)?.result == crate::abilities::OutcomeStatus::Applied)
    }
    pub(crate) fn finish_item_work(
        &mut self,
        actor: ActorId,
        plan: &crate::abilities::Plan,
        intention: Option<crate::IntentionId>,
        observed: bool,
        source: Option<ItemWorkSource>,
    ) -> Result<(), GameError> {
        use crate::lifecycle::{ItemChange, ItemOutcome};
        let work = plan.work();
        let item = work.item().ok_or(GameError::ItemUnavailable)?;
        let mut learned_source = None;
        let change = match work {
            Work::Equip { slot, .. } => {
                let mut equipment = self
                    .actors
                    .get(&actor)
                    .ok_or(GameError::UnknownActor)?
                    .equipment
                    .clone();
                equipment.insert(slot, item);
                let crate::abilities::Plan::Equip { allocation, .. } = plan else {
                    return Err(GameError::ItemUnavailable);
                };
                if !self.frozen_equip_available(actor, item, slot, allocation) {
                    return Err(GameError::ItemUnavailable);
                }
                let mut outcome = self.equipment_candidate_with_frozen_pool(
                    actor,
                    equipment,
                    allocation.resource(self, actor, slot),
                )?;
                if let Some(gear) = self.items.get(&item).filter(|item| {
                    item.spec
                        .equipment
                        .as_ref()
                        .is_some_and(|gear| gear.armor.is_some())
                }) {
                    outcome
                        .state
                        .known_equipment
                        .learn_numbers(item, gear.condition)?;
                }
                ItemChange::Equipment(outcome)
            }
            Work::Unequip { .. } => {
                if self
                    .items
                    .get(&item)
                    .is_some_and(|item| item.condition.cursed)
                {
                    let mut outcome = self.actor_outcome(actor)?;
                    outcome.state.known_equipment.learn_curse(item, true)?;
                    return self.apply_outcome(ItemOutcome {
                        actor,
                        work,
                        intention,
                        change: ItemChange::CurseBlocked(outcome),
                    });
                }
                let mut equipment = self
                    .actors
                    .get(&actor)
                    .ok_or(GameError::UnknownActor)?
                    .equipment
                    .clone();
                equipment.retain(|_, equipped| *equipped != item);
                let outcome = self.equipment_candidate(actor, equipment)?;
                if self
                    .items
                    .get(&item)
                    .is_some_and(|item| item.fuel.is_some())
                {
                    ItemChange::PortableLight {
                        item,
                        lit: false,
                        actor: outcome,
                    }
                } else {
                    ItemChange::Equipment(outcome)
                }
            }
            Work::Ignite { .. } | Work::Extinguish { .. } => {
                let lit = matches!(work, Work::Ignite { .. });
                if !self.light_work_available(actor, item, lit) {
                    return Err(GameError::ItemUnavailable);
                }
                ItemChange::PortableLight {
                    item,
                    lit,
                    actor: self.actor_outcome(actor)?,
                }
            }
            Work::Drink { .. } | Work::Eat { .. } | Work::Read { .. } | Work::Zap { .. } => {
                let mut outcome = self.actor_outcome(actor)?;
                if observed {
                    let source = source.ok_or(GameError::ItemUnavailable)?;
                    if outcome.state.knowledge.insert(source.identity) {
                        learned_source = source.concealed_use_name;
                    }
                }
                ItemChange::Consumed { actor: outcome }
            }
            Work::Escape { .. } | Work::UseAbility { .. } | Work::Respec { .. } => {
                return Err(GameError::ItemUnavailable);
            }
        };
        self.apply_outcome(ItemOutcome {
            actor,
            work,
            intention,
            change,
        })?;
        if let Some(name) = learned_source {
            self.perceive(
                actor,
                crate::perceived::Perceived::Recognized {
                    name: name.to_string(),
                },
            );
        }
        Ok(())
    }
    pub(crate) fn token_reservations_valid(&self, actor: ActorId, allow_detached: bool) -> bool {
        let state = &self.actors[&actor];
        let named = |entry: &crate::conditions::ConditionInstance,
                     token: &crate::conditions::TokenReservation| {
            entry.condition == token.condition
                && entry.source == token.source
                && entry.qualification == token.qualification
                && entry.order == token.order
                && entry.generation == token.generation
        };
        let claims_valid = state.pending.as_ref().is_none_or(|preparation| {
            preparation.plan.tokens().all(|token| {
                self.actors.get(&token.holder).is_some_and(|holder| {
                    !holder.alive()
                        || holder.combat.as_ref().is_some_and(|combat| {
                            combat.creature().conditions().instances().any(|entry| {
                                named(entry, token) && entry.reserved_by == Some(actor)
                            })
                        })
                }) || (allow_detached && self.detached_actor(token.holder))
            })
        });
        claims_valid
            && state.guise.claim_valid(state.pending.as_ref())
            && state.combat.as_ref().is_none_or(|combat| {
                combat.creature().conditions().instances().all(|entry| {
                    entry.qualification.as_ref().is_none_or(|qualification| {
                        self.actors.contains_key(&qualification.opponent)
                            || self.detached_actor(qualification.opponent)
                    }) && entry.reserved_by.is_none_or(|owner| {
                        self.actors.get(&owner).is_some_and(|preparer| {
                            preparer.pending.as_ref().is_some_and(|preparation| {
                                preparation
                                    .plan
                                    .tokens()
                                    .any(|token| token.holder == actor && named(entry, token))
                            })
                        }) || (allow_detached && self.detached_actor(owner))
                    })
                })
            })
    }

    pub(crate) fn work_state_valid(&self, actor: ActorId) -> bool {
        let a = &self.actors[&actor];
        let equipped: BTreeSet<_> = a.equipment.values().collect();
        a.anatomy.valid(&self.content.rules)
            && self.equipment_capacity_state(actor, &a.equipment).is_some()
            && equipped.len() == a.equipment.len()
            && a.equipment.iter().all(|(slot, item)| {
                self.items.get(item).is_some_and(|i| {
                    i.location == ItemLocation::Carried(actor)
                        && i.spec.equipment.as_ref().is_some_and(|e| {
                            a.anatomy.slots.get(usize::from(slot.0)) == Some(&e.slot)
                        })
                })
            })
            && a.pending.as_ref().is_none_or(|p| {
                a.alive()
                    && p.plan.valid(&self.content.rules)
                    && self.plan_source_valid(&p.plan)
                    // Use committed state, not projected recovery, for this historical
                    // proof. A dead or detached target may have skipped a lethal rider.
                    && p.plan.as_ability().is_none_or(|plan| {
                        !self.actors.get(&plan.target)
                            .and_then(|target| target.combat.as_ref())
                            .is_some_and(|target| !target.creature().health().dead())
                            || p.progress.conditional_receipts_complete(plan)
                    })
                    && p.plan.actor() == actor
                    && match p.plan.work() {
                        Work::Read {item}=>self.items.get(&item).and_then(|i|i.spec.readable.as_ref()).is_some_and(|s|matches!(&p.plan,crate::abilities::Plan::Read {control,effects,identify,discovery,descriptors,..} if *control==s.control&&*descriptors==s.descriptors&&*identify==s.identify&&*discovery==s.discovery&&crate::abilities::item_effects_match_definition(&s.effects,effects))),
                        Work::Zap {item,..}=>self.items.get(&item).is_some_and(|i|matches!(&p.plan,crate::abilities::Plan::Zap {charges,delivery,discovery,..} if i.charges==Some(*charges)&&i.spec.device.as_ref().is_some_and(|d|&d.ability==delivery.ability() && d.discovery == *discovery))),
                        Work::Eat { item } => self
                            .items
                            .get(&item)
                            .and_then(|item| item.spec.edible.as_ref())
                            .is_some_and(|edible| {
                                crate::abilities::item_effects_match_definition(
                                    &edible.effects(),
                                    p.plan.on_success(),
                                )
                            }),
                        Work::Drink { item } => self
                            .items
                            .get(&item)
                            .and_then(|item| item.spec.consumable.as_ref())
                            .is_some_and(|consumable| {
                                crate::abilities::item_effects_match_definition(
                                    &consumable.effects,
                                    p.plan.on_success(),
                                ) && matches!(&p.plan,crate::abilities::Plan::Drink{discovery,descriptors,..} if *discovery==consumable.discovery && *descriptors==consumable.descriptors)
                            }),
                        _ => true,
                    }
                    && (p.plan.work().item().is_none()
                        || self.item_work_available(actor, &p.plan.work()))
                    && self.preparation_items_valid(p, true)
                    && p.schedule_valid(self.actor_clock(actor), a.ready_at)
                    && p.threats.len() <= crate::limits::PUBLIC_AIM_OCCURRENCES
                    && p.threats
                        .iter()
                        .all(|threat| threat.actor != actor && (self.actors.contains_key(&threat.actor) || self.detached_actor(threat.actor)))
            })
    }
}

#[cfg(test)]
mod equipment_collection_format_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn equipment_modifier_vectors_stop_before_decoding_excess_entry() {
        let modifier = json!({"scope":"always", "op":{"kind":"add", "stat":{"kind":"attack_damage_roll_bonus"}, "value":1}});
        for field in ["modifiers", "potency_modifiers"] {
            let mut equipment = json!({"slot":"ring", "periodic_relocation":null, "armor":null, "attack":null, "weapon_profile":null, "modifiers":[], "potency_modifiers":[]});
            serde_json::from_value::<EquipmentSpec>(equipment.clone()).unwrap();
            let mut entries = vec![modifier.clone(); crate::limits::MODIFIERS_PER_SOURCE];
            entries.push(json!({"invalid_excess_entry":true}));
            equipment[field] = json!(entries);
            let error = serde_json::from_str::<EquipmentSpec>(&equipment.to_string()).unwrap_err();
            assert!(
                error.to_string().contains("collection exceeds limit"),
                "{field}: {error}"
            );
        }
    }
}

#[cfg(test)]
mod anatomy_tests {
    use super::*;

    fn rules() -> std::sync::Arc<crate::rules::Ruleset> {
        crate::test_creatures::content().rules().clone()
    }

    #[test]
    fn anatomy_resolves_every_socket_and_rejects_undefined_slots() {
        let rules = rules();
        let spec = AnatomySpec::from_rules(&rules);
        // The default anatomy repeats slot kinds (two weapons, two rings).
        assert!(spec.slots.len() > 1);
        let anatomy = Anatomy::resolve(tor_world::Shared::new(spec.clone()), &rules).unwrap();
        assert_eq!(anatomy.spec(), &spec);
        for (socket, id) in spec.slots.iter().enumerate() {
            assert_eq!(
                &anatomy.slot(socket, &rules).unwrap().id,
                id,
                "socket {socket}"
            );
        }
        assert!(anatomy.slot(spec.slots.len(), &rules).is_none());

        let mut unknown = spec.clone();
        unknown
            .slots
            .push(EquipmentSlot::new("unknown_slot").unwrap());
        assert!(Anatomy::resolve(tor_world::Shared::new(unknown), &rules).is_none());
        let mut misplaced = spec;
        let armor = misplaced
            .slots
            .iter()
            .position(|id| {
                rules
                    .equipment_slot(id)
                    .is_some_and(|slot| !slot.requires_attack)
            })
            .unwrap();
        misplaced.primary_attack_socket = crate::equipment_capacity::PrimaryAttackSocket::Socket {
            slot: EquipmentSlotId(armor as u16),
        };
        assert!(Anatomy::resolve(tor_world::Shared::new(misplaced), &rules).is_none());
    }

    #[test]
    fn anatomy_slots_follow_names_under_other_rules() {
        let rules = rules();
        let spec = AnatomySpec::from_rules(&rules);
        let anatomy = Anatomy::resolve(tor_world::Shared::new(spec.clone()), &rules).unwrap();
        let mut document = rules.document().clone();
        document.equipment_slots.reverse();
        let reordered = crate::rules::Ruleset::validate(document).unwrap();
        for (socket, id) in spec.slots.iter().enumerate() {
            assert_eq!(
                &anatomy.slot(socket, &reordered).unwrap().id,
                id,
                "socket {socket}"
            );
        }
    }
}
