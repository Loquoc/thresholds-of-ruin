use crate::projectile_recovery::ProjectileClaims;
use crate::{ActorId, Game, GameError, Item, ItemId, ItemLocation, OutcomeKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tor_world::Location;

#[cfg(test)]
#[path = "item_stack_tests.rs"]
mod stack_tests;

#[cfg(test)]
#[path = "scare_item_tests.rs"]
pub(crate) mod scare_tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemClass {
    #[default]
    Misc,
    Weapon,
    Armor,
    Potion,
    Food,
    Corpse,
    Tool,
    Amulet,
    Ring,
    Scroll,
    Spellbook,
    Wand,
    Coin,
    Gem,
}
impl ItemClass {
    /// Public category hierarchy; never derived from a hidden true identity.
    pub fn identity_family(self) -> crate::ItemIdentity {
        let key = match self {
            Self::Misc => "item.misc",
            Self::Weapon => "item.weapon",
            Self::Armor => "item.armor",
            Self::Potion => "item.potion",
            Self::Food => "item.food",
            Self::Corpse => "item.corpse",
            Self::Tool => "item.tool",
            Self::Amulet => "item.amulet",
            Self::Ring => "item.ring",
            Self::Scroll => "item.scroll",
            Self::Spellbook => "item.spellbook",
            Self::Wand => "item.wand",
            Self::Coin => "item.coin",
            Self::Gem => "item.gem",
        };
        key.parse().expect("static public item category")
    }
    pub fn unknown_identity(self) -> crate::ItemIdentity {
        if self == Self::Misc {
            return "item.unknown".parse().expect("static generic sentinel");
        }
        format!("{}.unknown", self.identity_family())
            .parse()
            .expect("static public item sentinel")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurrencyKind {
    Gold,
}

/// An uninterrupted candidate owns this plan. Exact witnesses prevent a stale
/// merge identity, changed reservation, or allocator reuse from moving items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreparedTransfer {
    source: ItemId,
    source_knowledge: ItemId,
    expected_source: Item,
    result: ItemId,
    merge: Option<ItemId>,
    expected_destination: Option<Item>,
    inherited: Option<(ActorId, crate::equipment_knowledge::InheritedEquipmentFact)>,
    destination: ItemLocation,
    quantity: u64,
    /// Item identities as prepared; a fresh result is the next one there.
    expected_item_ids: crate::identity::IdentitySpace,
    condition_after: crate::armor::ItemCondition,
    crumble: bool,
    recovery_only: bool,
}

/// Inputs to the stack update after the caller checks its transfer witnesses.
struct TransferMutation {
    source: ItemId,
    result: ItemId,
    merge: Option<ItemId>,
    quantity: u64,
    destination: ItemLocation,
    condition: crate::armor::ItemCondition,
    recovery_only: bool,
}

impl PreparedTransfer {
    pub(crate) fn with_recovery_only(mut self, required: bool) -> Self {
        self.recovery_only = required;
        self
    }

    pub(crate) fn result(&self) -> ItemId {
        self.result
    }
    pub(crate) fn with_source_knowledge(mut self, item: ItemId) -> Self {
        self.source_knowledge = item;
        self
    }
    pub(crate) fn outcome(&self, taking: bool) -> OutcomeKind {
        if self.crumble {
            OutcomeKind::Crumbled {
                item: self.source,
                quantity: self.quantity,
            }
        } else if taking {
            OutcomeKind::Taken {
                item: self.source,
                result: self.result,
                quantity: self.quantity,
            }
        } else {
            OutcomeKind::Dropped {
                item: self.source,
                result: self.result,
                quantity: self.quantity,
            }
        }
    }
}

/// Value identity for homogeneous stacks. Location, motion and reservations are
/// transfer constraints rather than interchangeable per-unit state.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ItemStackKey {
    spec: tor_world::Shared<ItemSpec>,
    condition: crate::armor::ItemCondition,
    charges: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GroundWard {
    pub dropper: ActorId,
    pub faction: Option<String>,
    pub expires_at: u64,
}

impl Game {
    pub(crate) fn arm_dropped_ward(
        &mut self,
        item: ItemId,
        dropper: ActorId,
    ) -> Result<(), GameError> {
        let Some(duration) = self.items[&item].spec.drop_ward_ticks else {
            return Ok(());
        };
        let faction = self.actors[&dropper]
            .combat
            .as_ref()
            .map(|combat| combat.identity.faction.clone())
            .filter(|name| !name.is_empty());
        let expires_at = self
            .tick
            .checked_add(u64::from(duration.get()))
            .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
        self.items
            .edit(item, |item| {
                item.ward = Some(GroundWard {
                    dropper,
                    faction,
                    expires_at,
                })
            })
            .ok_or(GameError::ItemUnavailable)?;
        Ok(())
    }

    fn ward_denies_entry(&self, at: tor_world::Location, actor: ActorId) -> bool {
        self.ward_denies(at, actor, false)
    }

    /// Whether a ward protects `target` from `actor`'s melee attacks: the target
    /// stands in a square that such a ward keeps the actor out of.
    pub(crate) fn ward_bars_melee(&self, actor: ActorId, target: ActorId) -> bool {
        self.actors.get(&target).is_some_and(|target| {
            self.body_cells(target.location, target.orientation, &target.body)
                .is_some_and(|cells| {
                    self.ward_bars_melee_at(actor, cells.iter().map(|(cell, _)| *cell))
                })
        })
    }

    /// [`Self::ward_bars_melee`] for a target whose body is already resolved.
    /// Reads only those squares: asking whether any ward exists would make every
    /// melee check depend on the whole item table.
    pub(crate) fn ward_bars_melee_at(
        &self,
        actor: ActorId,
        target: impl IntoIterator<Item = tor_world::Location>,
    ) -> bool {
        target
            .into_iter()
            .filter(|cell| self.ward_denies(*cell, actor, true))
            .any(|cell| {
                // A ward keeps nobody out of a square they already fill.
                let own = &self.actors[&actor];
                self.body_cells(own.location, own.orientation, &own.body)
                    .is_none_or(|own| !own.iter().any(|(at, _)| *at == cell))
            })
    }

    fn ward_denies(&self, at: tor_world::Location, actor: ActorId, melee: bool) -> bool {
        self.items.at(ItemLocation::Ground(at)).any(|id| {
            let item = &self.items[&id];
            item.ward.as_ref().is_some_and(|ward| {
                (!melee || item.spec.drop_ward_bars_melee)
                    && self.tick < ward.expires_at
                    && actor != ward.dropper
                    && !ward.faction.as_ref().is_some_and(|faction| {
                        self.actors[&actor]
                            .combat
                            .as_ref()
                            .is_some_and(|combat| &combat.identity.faction == faction)
                    })
            })
        })
    }

    pub(crate) fn wards_allow_move(
        &self,
        actor: ActorId,
        to: tor_world::Location,
        frame: u8,
    ) -> bool {
        if !self.items.has_wards() {
            return true;
        }
        let a = &self.actors[&actor];
        if a.body.cells.len() == 1 {
            return !self.ward_denies_entry(to, actor);
        }
        let Some(next) = self.body_cells(to, frame, &a.body) else {
            return false;
        };
        next.iter()
            .filter(|(cell, _)| self.ward_denies_entry(*cell, actor))
            .all(|(cell, _)| {
                self.body_cells(a.location, a.orientation, &a.body)
                    .is_some_and(|old| old.iter().any(|(at, _)| at == cell))
            })
    }
}

impl Item {
    pub(crate) fn stack_key(&self) -> Option<ItemStackKey> {
        // Corpse appearance is exact provenance, never an interchangeable unit.
        (self.spec.stackable && self.corpse.is_none() && self.ward.is_none()).then(|| {
            ItemStackKey {
                spec: self.spec.clone(),
                condition: self.condition,
                charges: self.charges,
            }
        })
    }

    pub(crate) fn stacks_with(&self, other: &Self) -> bool {
        self.stack_key()
            .is_some_and(|key| other.stack_key() == Some(key))
    }
}

/// Authoritative identity and physical stack properties. Never a client DTO.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(not(test), derive(Clone))]
#[serde(deny_unknown_fields)]
pub struct ItemSpec {
    pub magical: bool,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub held_light: Option<crate::HeldLightSpec>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub currency: Option<CurrencyKind>,
    pub equipment: Option<crate::EquipmentSpec>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub projectile: Option<crate::projectile_profiles::ProjectileSpec>,
    pub consumable: Option<crate::ConsumableSpec>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub readable: Option<crate::ReadableSpec>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub ground_scare: Option<crate::control_scrolls::ScareSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drop_ward_ticks: Option<std::num::NonZeroU32>,
    /// The drop ward also stops melee attacks by anyone it keeps out against
    /// whoever stands in it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drop_ward_bars_melee: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suspends_baseline_hunger: bool,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub device: Option<crate::DeviceSpec>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub edible: Option<crate::EdibleSpec>,
    #[serde(deserialize_with = "crate::bounded::required_option")]
    pub supply: Option<crate::content_ids::SupplyId>,
    pub class: ItemClass,
    pub identity: crate::ItemIdentity,
    pub name: String,
    pub appearance: String,
    pub concealed: bool,
    pub stackable: bool,
    pub properties: BTreeMap<String, String>,
    /// The asset clients draw it with. For a concealed item it names only
    /// what every identity sharing its appearances looks like, so it never
    /// discloses the identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
}
impl<'de> serde::Deserialize<'de> for ItemSpec {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            magical: bool,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            held_light: Option<crate::HeldLightSpec>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            currency: Option<CurrencyKind>,
            equipment: Option<crate::EquipmentSpec>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            projectile: Option<crate::projectile_profiles::ProjectileSpec>,
            consumable: Option<crate::ConsumableSpec>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            readable: Option<crate::ReadableSpec>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            ground_scare: Option<crate::control_scrolls::ScareSpec>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            drop_ward_ticks: Option<std::num::NonZeroU32>,
            #[serde(default, skip_serializing_if = "std::ops::Not::not")]
            drop_ward_bars_melee: bool,
            #[serde(default, skip_serializing_if = "std::ops::Not::not")]
            suspends_baseline_hunger: bool,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            device: Option<crate::DeviceSpec>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            edible: Option<crate::EdibleSpec>,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            supply: Option<crate::content_ids::SupplyId>,
            class: ItemClass,
            identity: crate::ItemIdentity,
            name: String,
            appearance: String,
            concealed: bool,
            stackable: bool,
            properties: BTreeMap<String, String>,
            #[serde(default, skip_serializing_if = "Option::is_none")]
            asset: Option<String>,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        Ok(Self {
            magical: fields.magical,
            held_light: fields.held_light,
            currency: fields.currency,
            equipment: fields.equipment,
            projectile: fields.projectile,
            consumable: fields.consumable,
            readable: fields.readable,
            ground_scare: fields.ground_scare,
            drop_ward_ticks: fields.drop_ward_ticks,
            drop_ward_bars_melee: fields.drop_ward_bars_melee,
            suspends_baseline_hunger: fields.suspends_baseline_hunger,
            device: fields.device,
            edible: fields.edible,
            supply: fields.supply,
            class: fields.class,
            identity: fields.identity,
            name: fields.name,
            appearance: fields.appearance,
            concealed: fields.concealed,
            stackable: fields.stackable,
            properties: fields.properties,
            asset: fields.asset,
        })
    }
}

#[cfg(test)]
thread_local! {
    static ITEM_DEFINITION_COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
impl Clone for ItemSpec {
    fn clone(&self) -> Self {
        ITEM_DEFINITION_COPIES.with(|copies| copies.set(copies.get() + 1));
        Self {
            magical: self.magical,
            held_light: self.held_light,
            currency: self.currency,
            equipment: self.equipment.clone(),
            projectile: self.projectile.clone(),
            consumable: self.consumable.clone(),
            readable: self.readable.clone(),
            ground_scare: self.ground_scare.clone(),
            drop_ward_ticks: self.drop_ward_ticks,
            drop_ward_bars_melee: self.drop_ward_bars_melee,
            suspends_baseline_hunger: self.suspends_baseline_hunger,
            device: self.device.clone(),
            edible: self.edible.clone(),
            supply: self.supply.clone(),
            class: self.class,
            identity: self.identity.clone(),
            name: self.name.clone(),
            appearance: self.appearance.clone(),
            concealed: self.concealed,
            stackable: self.stackable,
            properties: self.properties.clone(),
            asset: self.asset.clone(),
        }
    }
}

impl ItemSpec {
    /// Filter remembered presentation facts using the original, already
    /// disclosed item's capabilities. This does not edit the memory ledger.
    pub(crate) fn identified_presentation_knowledge(
        &self,
        mut knowledge: crate::ItemKnowledge,
    ) -> crate::ItemKnowledge {
        let equipment = self.equipment.as_ref();
        if !equipment.is_some_and(|gear| gear.armor.is_some()) {
            knowledge.enchantments.armor = None;
            knowledge.condition = crate::KnownItemCondition::default();
        }
        if !equipment.is_some_and(|gear| gear.attack.is_some()) && self.projectile.is_none() {
            knowledge.enchantments.hit = None;
            knowledge.enchantments.damage = None;
        }
        if !equipment.is_some_and(|gear| !gear.potency_modifiers.is_empty()) {
            knowledge.enchantments.potency = None;
        }
        knowledge
    }

    /// Authored capability, never observer knowledge, controls instance provenance.
    pub(crate) fn has_instance_condition(&self) -> bool {
        self.equipment.is_some() || self.projectile.is_some() || self.ground_scare.is_some()
    }

    pub fn ordinary(identity: crate::ItemIdentity, name: String) -> Self {
        Self {
            magical: false,
            held_light: None,
            currency: None,
            equipment: None,
            projectile: None,
            consumable: None,
            readable: None,
            ground_scare: None,
            drop_ward_ticks: None,
            drop_ward_bars_melee: false,
            suspends_baseline_hunger: false,
            device: None,
            edible: None,
            supply: None,
            class: ItemClass::Misc,
            identity,
            appearance: name.clone(),
            name,
            concealed: false,
            stackable: false,
            properties: BTreeMap::new(),
            asset: None,
        }
    }
    /// Validate every content reference, including unequipped and ground items.
    pub fn validate_rules(
        &self,
        rules: &crate::rules::Ruleset,
    ) -> Result<(), crate::rules::RulesetError> {
        if let Some(supply) = &self.supply {
            if self.equipment.is_some() {
                return Err(crate::rules::RulesetError::Bound {
                    field: "equipment_supply".into(),
                });
            }
            if rules.supply(supply).is_none() {
                return Err(crate::rules::RulesetError::UnknownReference {
                    category: "supply",
                    id: supply.to_string(),
                });
            }
        }
        if let Some(equipment) = &self.equipment {
            equipment.validate_rules(self.class, rules)?;
        }
        if let Some(projectile) = &self.projectile {
            if self.class != ItemClass::Weapon {
                return Err(crate::rules::RulesetError::Bound {
                    field: "projectile_class".into(),
                });
            }
            projectile
                .validate_shape()
                .map_err(|_| crate::rules::RulesetError::Bound {
                    field: "projectile".into(),
                })?;
            rules.validate_damage(&projectile.damage)?;
        }
        if let Some(consumable) = &self.consumable {
            rules.validate_effects(&consumable.effects)?;
            rules.validate_payload_recipients(
                &consumable.descriptors,
                consumable
                    .effects
                    .iter()
                    .map(crate::rules::Effect::recipient),
            )?;
        }
        if self
            .ground_scare
            .as_ref()
            .is_some_and(|spec| !spec.valid(rules))
        {
            return Err(crate::rules::RulesetError::Bound {
                field: "ground_scare".into(),
            });
        }
        if let Some(readable) = &self.readable {
            readable.validate_rules(rules)?;
        }
        if let Some(device) = &self.device {
            device.validate_rules(rules)?;
        }
        if let Some(edible) = &self.edible {
            if !edible.valid() {
                return Err(crate::rules::RulesetError::Bound {
                    field: "edible".into(),
                });
            }
            rules.validate_effects(&edible.effects())?;
        }
        Ok(())
    }
    /// Only plain standalone weapons can be equipment stacks. Effects,
    /// armor, launchers and unrelated equipment never gain per-stack semantics.
    pub(crate) fn stackable_weapon_shape(&self) -> bool {
        self.class == ItemClass::Weapon
            && self.projectile.is_none()
            && self.device.is_none()
            && self.readable.is_none()
            && self.ground_scare.is_none()
            && self
                .equipment
                .as_ref()
                .is_some_and(|gear| gear.supports_stacking(self.class))
    }
    pub(crate) fn valid(&self) -> bool {
        self.magic_shape_valid()
            && self.held_light.is_none_or(|policy| {
                policy.valid()
                    && self.class == ItemClass::Tool
                    && !self.stackable
                    && self.equipment.as_ref().is_some_and(|equipment| {
                        equipment.slot.as_str() == "held_light" && equipment.attack.is_none()
                    })
                    && self.device.is_none()
                    && self.consumable.is_none()
                    && self.readable.is_none()
                    && self.edible.is_none()
                    && self.projectile.is_none()
                    && self.supply.is_none()
            })
            && self.currency.is_none_or(|_| {
                self.class == ItemClass::Coin
                    && self.stackable
                    && self.equipment.is_none()
                    && self.projectile.is_none()
                    && self.consumable.is_none()
                    && self.edible.is_none()
                    && self.supply.is_none()
            })
            && self.equipment.as_ref().is_none_or(|equipment| {
                (!self.stackable || self.stackable_weapon_shape())
                    && self.consumable.is_none()
                    && self.edible.is_none()
                    && self.supply.is_none()
                    && equipment.valid_shape()
            })
            && self.projectile.as_ref().is_none_or(|projectile| {
                self.class == ItemClass::Weapon && projectile.validate_shape().is_ok()
            })
            && self.consumable.as_ref().is_none_or(|consumable| {
                self.class == ItemClass::Potion && self.edible.is_none() && consumable.valid()
            })
            && self.edible.as_ref().is_none_or(|edible| {
                edible.valid() && self.equipment.is_none() && self.consumable.is_none()
            })
            && [&self.name, &self.appearance]
                .iter()
                .all(|s| !s.is_empty() && s.len() <= 80 && !s.chars().any(char::is_control))
            && !self.identity.is_unknown()
            && self.identity.as_str().split('.').count() >= 3
            && self.properties.len() <= 32
            && self.properties.iter().all(|(k, v)| {
                !k.is_empty()
                    && k.len() <= 80
                    && v.len() <= 80
                    && !k.chars().chain(v.chars()).any(char::is_control)
            })
    }
}

/// Owner and post-drop equipment placement validated before the transfer.
type HeldLightDropPlacement = (ActorId, BTreeMap<crate::EquipmentSlotId, ItemId>);

impl Game {
    fn item_is_equipped(&self, id: ItemId) -> bool {
        self.items.get(&id).is_some_and(|item| match item.location {
            ItemLocation::Carried(owner) => self
                .actors
                .get(&owner)
                .is_some_and(|actor| actor.equipment.values().any(|equipped| *equipped == id)),
            ItemLocation::Ground(_) => false,
        })
    }
    /// Only the explicit held-light grip supports a direct lit Drop. Ordinary
    /// equipment keeps its existing remove-first contract.
    fn held_light_drop(
        &self,
        source: ItemId,
        destination: ItemLocation,
    ) -> Result<Option<HeldLightDropPlacement>, GameError> {
        if !self.item_is_equipped(source) {
            return Ok(None);
        }
        let item = self.items.get(&source).ok_or(GameError::ItemUnavailable)?;
        let ItemLocation::Carried(owner) = item.location else {
            return Err(GameError::ItemUnavailable);
        };
        if item.spec.held_light.is_none()
            || item.condition.cursed
            || !matches!(destination, ItemLocation::Ground(_))
        {
            return Err(GameError::ItemUnavailable);
        }
        let mut equipment = self.actors[&owner].equipment.clone();
        equipment.retain(|_, item| *item != source);
        let mut outcome = self.settled_actor_outcome(owner)?;
        self.refresh_equipment_outcome(&mut outcome, equipment.clone())?;
        // Validate the ordinary death destination/allocator before any transfer.
        self.prepare_actor_outcome(outcome)?;
        Ok(Some((owner, equipment)))
    }
    /// Remove an item for good, with any impact it made this turn. An impact
    /// that outlives its item would make the game invalid, so no region could
    /// load until the next turn began.
    pub(crate) fn retire_item(&mut self, id: ItemId) {
        self.items.remove(&id);
        self.physics
            .impacts
            .retain(|impact| impact.entity != crate::PhysicsEntity::Item(id));
    }
    pub(crate) fn merge_destination_available(&self, id: ItemId) -> bool {
        self.items.get(&id).is_some_and(|item| {
            !item.spec.has_instance_condition()
                || (item.holds.is_empty() && !self.item_is_equipped(id))
        })
    }
    fn pickup_merge_allowed(&self, owner: ActorId, source: ItemId, destination: ItemId) -> bool {
        self.actors.get(&owner).is_some_and(|actor| {
            actor
                .known_equipment
                .same_revealed_fields(source, destination)
        })
    }

    fn reconcile_merge_memories(&mut self, source: ItemId, destination: ItemId, result: ItemId) {
        let updates: Vec<_> = self
            .actors
            .iter()
            .filter_map(|(actor, state)| {
                state
                    .known_equipment
                    .merged_fact(source, destination, result)
                    .map(|update| (*actor, update))
            })
            .collect();
        for (actor, update) in updates {
            if let Some(mut actor) = self.actors.get_mut(&actor) {
                actor.known_equipment.remember_merge(update);
            }
        }
    }

    pub(crate) fn prepare_stack_transfer(
        &self,
        source: ItemId,
        merge: Option<ItemId>,
        quantity: u64,
        destination: ItemLocation,
        knowledge_owner: Option<ActorId>,
    ) -> Result<PreparedTransfer, GameError> {
        let condition = self
            .items
            .get(&source)
            .ok_or(GameError::ItemUnavailable)?
            .condition;
        self.prepare_stack_transfer_with_condition(
            source,
            merge,
            quantity,
            destination,
            knowledge_owner,
            condition,
        )
    }
    fn prepare_stack_transfer_with_condition(
        &self,
        source: ItemId,
        merge: Option<ItemId>,
        quantity: u64,
        destination: ItemLocation,
        knowledge_owner: Option<ActorId>,
        condition_after: crate::armor::ItemCondition,
    ) -> Result<PreparedTransfer, GameError> {
        let item = self.items.get(&source).ok_or(GameError::ItemUnavailable)?;
        let mut transferred = item.clone();
        transferred.ward = None;
        transferred.condition = condition_after;
        if transferred.condition != item.condition && !transferred.condition_valid() {
            return Err(GameError::ItemUnavailable);
        }
        if quantity == 0 || quantity > item.quantity {
            return Err(GameError::InvalidQuantity);
        }
        self.held_light_drop(source, destination)?;
        if item.free_quantity(None).is_none_or(|free| free < quantity) {
            return Err(GameError::ItemUnavailable);
        }
        let pickup = match (item.location, destination) {
            (ItemLocation::Ground(_), ItemLocation::Carried(owner)) => Some(owner),
            _ => None,
        };
        let merge = merge.filter(|id| {
            !item.spec.has_instance_condition()
                || pickup.is_none_or(|owner| self.pickup_merge_allowed(owner, source, *id))
        });
        if let Some(id) = merge {
            let existing = self
                .items
                .get(&id)
                .filter(|existing| {
                    id != source
                        && existing.location == destination
                        && existing.stacks_with(&transferred)
                })
                .ok_or(GameError::ItemUnavailable)?;
            if self.merge_destination_available(id) {
                existing
                    .quantity
                    .checked_add(quantity)
                    .ok_or(if pickup.is_some() {
                        GameError::StackQuantityOverflow
                    } else {
                        GameError::InvalidQuantity
                    })?;
            }
        }
        // A held destination keeps its exact claims; use a separate stack.
        let merge = merge.filter(|id| self.merge_destination_available(*id));
        let result = match merge {
            Some(id) if !item.spec.has_instance_condition() || pickup.is_some() => id,
            None if quantity == item.quantity => source,
            _ => self.next_item_at(destination)?,
        };
        let inherited = knowledge_owner.and_then(|owner| {
            item.spec.has_instance_condition().then_some(())?;
            let facts = &self.actors.get(&owner)?.known_equipment;
            facts
                .inherited_transfer(source, merge, result)
                .map(|facts| (owner, facts))
        });
        Ok(PreparedTransfer {
            source,
            source_knowledge: source,
            expected_source: item.clone(),
            result,
            merge,
            expected_destination: merge.map(|id| self.items[&id].clone()),
            inherited,
            destination,
            quantity,
            expected_item_ids: self.item_ids.clone(),
            condition_after,
            crumble: false,
            recovery_only: false,
        })
    }
    pub(crate) fn apply_prepared_transfer(
        &mut self,
        plan: &PreparedTransfer,
    ) -> Result<(), GameError> {
        if self.item_ids != plan.expected_item_ids
            || self.items.get(&plan.source) != Some(&plan.expected_source)
            || plan
                .merge
                .is_some_and(|id| self.items.get(&id) != plan.expected_destination.as_ref())
        {
            return Err(GameError::ItemUnavailable);
        }
        let removal = self.held_light_drop(plan.source, plan.destination)?;
        if plan.crumble {
            if plan.recovery_only {
                return Err(GameError::ItemUnavailable);
            }
            if plan.expected_source.spec.ground_scare.is_none()
                || !plan.expected_source.condition.cursed
                || !matches!(plan.expected_source.location, ItemLocation::Ground(_))
                || !matches!(plan.destination, ItemLocation::Carried(_))
                || plan.quantity == 0
                || plan
                    .expected_source
                    .free_quantity(None)
                    .is_none_or(|free| free < plan.quantity)
            {
                return Err(GameError::ItemUnavailable);
            }
            let remainder = plan
                .expected_source
                .quantity
                .checked_sub(plan.quantity)
                .ok_or(GameError::InvalidQuantity)?;
            if remainder == 0 {
                self.retire_item(plan.source);
            } else {
                let (claims, _) = ProjectileClaims::split(
                    &plan.expected_source.projectile_claims,
                    plan.expected_source.quantity,
                    plan.quantity,
                    None,
                    false,
                )?;
                self.items
                    .edit(plan.source, |item| {
                        item.quantity = remainder;
                        item.projectile_claims = claims;
                    })
                    .ok_or(GameError::ItemUnavailable)?;
            }
            return Ok(());
        }
        let conditioned = plan.expected_source.spec.has_instance_condition();
        if let (true, ItemLocation::Ground(_), ItemLocation::Carried(owner), Some(destination)) = (
            conditioned,
            plan.expected_source.location,
            plan.destination,
            plan.merge,
        ) {
            if !self.pickup_merge_allowed(owner, plan.source, destination) {
                return Err(GameError::ItemUnavailable);
            }
        }
        self.apply_transfer_mutation(TransferMutation {
            source: plan.source,
            result: plan.result,
            merge: plan.merge,
            quantity: plan.quantity,
            destination: plan.destination,
            condition: plan.condition_after,
            recovery_only: plan.recovery_only,
        })?;
        if let Some(destination) = plan.merge.filter(|_| conditioned) {
            if plan.result == destination || matches!(plan.destination, ItemLocation::Ground(_)) {
                self.reconcile_merge_memories(plan.source_knowledge, destination, plan.result);
            }
        }
        if let Some((owner, equipment)) = removal {
            // Capture after carried→ground transfer. Death may drop the remaining
            // inventory, but cannot restore or duplicate this already-ground light.
            let mut outcome = self.settled_actor_outcome(owner)?;
            self.refresh_equipment_outcome(&mut outcome, equipment)?;
            self.apply_outcome(outcome)?;
        }
        if let Some((owner, facts)) = &plan.inherited {
            if let Some(mut owner) = self.actors.get_mut(owner) {
                owner.known_equipment.remember_inherited(facts.clone());
            }
        }
        if plan.condition_after != plan.expected_source.condition {
            if let ItemLocation::Carried(owner) = plan.destination {
                self.actors
                    .get_mut(&owner)
                    .ok_or(GameError::UnknownActor)?
                    .known_equipment
                    .observe_change(
                        plan.result,
                        plan.expected_source.condition,
                        plan.condition_after,
                    );
            }
        }
        Ok(())
    }
    pub(crate) fn prepare_owned_transfer(
        &self,
        source: ItemId,
        owner: ActorId,
        recipient: ActorId,
        quantity: u64,
    ) -> Result<PreparedTransfer, GameError> {
        self.prepare_owned_transfer_selecting(
            source,
            owner,
            recipient,
            quantity,
            |game, item, at| {
                item.spec
                    .stackable
                    .then(|| {
                        game.items.at(at).find(|id| {
                            crate::diagnostics::stack_candidate();
                            game.items[id].stacks_with(item)
                                && game.merge_destination_available(*id)
                        })
                    })
                    .flatten()
            },
        )
    }

    /// A candidate-local index may select the merge identity, but it cannot
    /// bypass the same full-spec, ownership, quantity and exact-witness checks.
    pub(crate) fn prepare_owned_transfer_into(
        &self,
        source: ItemId,
        owner: ActorId,
        recipient: ActorId,
        quantity: u64,
        merge: Option<ItemId>,
    ) -> Result<PreparedTransfer, GameError> {
        self.prepare_owned_transfer_selecting(source, owner, recipient, quantity, |_, _, _| merge)
    }

    fn prepare_owned_transfer_selecting(
        &self,
        source: ItemId,
        owner: ActorId,
        recipient: ActorId,
        quantity: u64,
        select: impl FnOnce(&Self, &Item, ItemLocation) -> Option<ItemId>,
    ) -> Result<PreparedTransfer, GameError> {
        if owner == recipient {
            return Err(GameError::ItemUnavailable);
        }
        let actor = self.actors.get(&owner).ok_or(GameError::UnknownActor)?;
        if !actor.alive()
            || self
                .actors
                .get(&recipient)
                .is_none_or(|actor| !actor.alive())
            || actor.equipment.values().any(|equipped| *equipped == source)
        {
            return Err(GameError::ItemUnavailable);
        }
        let item = self
            .items
            .get(&source)
            .filter(|item| item.location == ItemLocation::Carried(owner))
            .ok_or(GameError::ItemUnavailable)?;
        if quantity == 0 || quantity > item.quantity {
            return Err(GameError::InvalidQuantity);
        }
        if item.free_quantity(None).is_none_or(|free| free < quantity) {
            return Err(GameError::ItemUnavailable);
        }
        let destination = ItemLocation::Carried(recipient);
        let merge = select(self, item, destination);
        self.prepare_stack_transfer(source, merge, quantity, destination, None)
    }

    pub(crate) fn apply_owned_transfer(&mut self, plan: PreparedTransfer) -> Result<(), GameError> {
        if !matches!(plan.expected_source.location, ItemLocation::Carried(_)) {
            return Err(GameError::ItemUnavailable);
        }
        self.apply_prepared_transfer(&plan)
    }
    pub fn place_item_stack(
        &mut self,
        id: u64,
        at: Location,
        owner: Option<ActorId>,
        quantity: u64,
        recipe: impl Into<crate::ItemRecipe>,
    ) -> Result<ItemId, GameError> {
        let recipe = recipe.into();
        if quantity == 0 || (!recipe.definition.stackable && quantity != 1) || !recipe.valid() {
            return Err(GameError::InvalidQuantity);
        }
        recipe
            .definition
            .validate_rules(self.content.rules())
            .map_err(|_| GameError::Rule(crate::abilities::RuleError::InvalidDefinition))?;
        let draw_owner = owner.map_or(crate::DrawOwner::Region(at.region), crate::DrawOwner::Actor);
        let mut rng = self.draws.stream(draw_owner);
        let (condition, charges) = recipe.sample(&mut rng)?;
        let mut spec = recipe.definition;
        // Issue colors exactly once, never on a later transfer or equip.
        // Concealed items keep their independent public appearance pool.
        if !spec.concealed && spec.equipment.is_some() {
            if let Some(finished) = owner
                .and_then(|id| self.actors.get(&id))
                .and_then(|actor| actor.combat.as_ref())
                .and_then(|combat| {
                    self.content
                        .faction_livery(self.seed, &combat.identity.faction)
                })
                .and_then(|pair| {
                    let base = spec
                        .asset
                        .as_deref()
                        .filter(|key| key.starts_with("item."))?;
                    crate::creatures::Content::liveried_asset(base, pair)
                })
            {
                spec.asset = Some(finished);
            }
        }
        let item =
            self.place_authored_item(id, at, spec.identity.clone(), spec.name.clone(), owner)?;
        self.items
            .edit(item, |entry| {
                entry.relocation_elapsed = spec
                    .equipment
                    .as_ref()
                    .and_then(|gear| gear.periodic_relocation)
                    .map(|_| 0);
                entry.fuel = crate::portable_light::initial_fuel(&spec);
                entry.origin = recipe.origin;
                entry.spec = spec;
                entry.quantity = quantity;
                entry.charges = charges;
                entry.condition = condition;
            })
            .expect("placed item");
        self.draws.store(draw_owner, rng);
        Ok(item)
    }

    /// Scenario/privileged operation; knowledge outlives all instances of an item.
    /// True when this actor has learned the canonical identity of an item type.
    pub fn knows_item_identity(&self, actor: ActorId, identity: &crate::ItemIdentity) -> bool {
        self.actors
            .get(&actor)
            .is_some_and(|owner| owner.knowledge.contains(identity))
    }

    pub fn learn_identity(
        &mut self,
        actor: ActorId,
        identity: &crate::ItemIdentity,
    ) -> Result<(), GameError> {
        if identity.is_unknown() || identity.as_str().split('.').count() < 3 {
            return Err(GameError::ItemUnavailable);
        }
        self.actors
            .get_mut(&actor)
            .ok_or(GameError::UnknownActor)?
            .knowledge
            .insert(identity.clone());
        Ok(())
    }

    pub fn identify_item(&mut self, actor: ActorId, item: ItemId) -> Result<(), GameError> {
        let entry = self.items.get(&item).ok_or(GameError::ItemUnavailable)?;
        let identity = entry.spec.identity.clone();
        let condition = entry
            .spec
            .has_instance_condition()
            .then_some(entry.condition);
        let mut owner = self.actors.get_mut(&actor).ok_or(GameError::UnknownActor)?;
        if let Some(condition) = condition {
            owner.known_equipment.identify(item, condition)?;
        }
        owner.knowledge.insert(identity);
        Ok(())
    }

    /// Place one existing objective item without allocation or transfer semantics.
    /// The enclosing entry candidate owns rollback and eventual publication.
    pub(crate) fn relocate_exact_item_in_candidate(
        &mut self,
        id: ItemId,
        expected_source: ItemLocation,
        destination: Location,
    ) -> Result<(), GameError> {
        let item = self.items.get(&id).ok_or(GameError::ItemUnavailable)?;
        if item.location != expected_source
            || !self.item_state_valid(id, item)
            || item.quantity != 1
            || item.spec.class != ItemClass::Amulet
            || item.spec.stackable
            || item.spec.equipment.is_some()
            || item.spec.consumable.is_some()
            || item.spec.edible.is_some()
            || item.spec.readable.is_some()
            || item.spec.device.is_some()
            || item.spec.supply.is_some()
            // An item without payment capabilities cannot own valid holds.
            // Reject corrupt evidence rather than silently releasing it.
            || !item.holds.is_empty()
            || self
                .actors
                .values()
                .any(|actor| actor.equipment.values().any(|equipped| *equipped == id))
        {
            return Err(GameError::ItemUnavailable);
        }
        if !self.world.walkable(destination) {
            return Err(GameError::InvalidLocation);
        }
        let location = ItemLocation::Ground(destination);
        if expected_source != location {
            self.invalidate_item_claimants(id)?;
        }
        self.items
            .edit(id, |item| {
                item.location = location;
                item.motion = crate::MotionState::default();
                item.orientation = 0;
            })
            .ok_or(GameError::ItemUnavailable)
    }

    pub(crate) fn prepare_transfer(
        &self,
        actor: ActorId,
        item: ItemId,
        requested: Option<u64>,
        taking: bool,
    ) -> Result<PreparedTransfer, GameError> {
        // Deny ground reach before inspecting an exact item or its quantity.
        if taking && self.actors[&actor].locomotion().levitating {
            return Err(GameError::ItemUnavailable);
        }
        let at = self.actors[&actor].location;
        let (from, to) = if taking {
            (ItemLocation::Ground(at), ItemLocation::Carried(actor))
        } else {
            (ItemLocation::Carried(actor), ItemLocation::Ground(at))
        };
        let source = self
            .items
            .get(&item)
            .filter(|i| i.location == from)
            .ok_or(GameError::ItemUnavailable)?;
        let quantity = requested.unwrap_or(source.quantity);
        if quantity == 0 || quantity > source.quantity {
            return Err(GameError::InvalidQuantity);
        }
        if source
            .free_quantity(None)
            .is_none_or(|free| quantity > free)
        {
            return Err(GameError::ItemUnavailable);
        }
        let scare_pickup = taking && source.spec.ground_scare.is_some();
        if scare_pickup && source.condition.cursed {
            return Ok(PreparedTransfer {
                source: item,
                source_knowledge: item,
                expected_source: source.clone(),
                result: item,
                merge: None,
                expected_destination: None,
                inherited: None,
                destination: to,
                quantity,
                expected_item_ids: self.item_ids.clone(),
                condition_after: source.condition,
                crumble: true,
                recovery_only: false,
            });
        }
        let mut transferred = source.clone();
        transferred.ward = None;
        if scare_pickup {
            transferred.condition.cursed = true;
        }
        let destination =
            if source.spec.stackable && (taking || source.spec.drop_ward_ticks.is_none()) {
                self.items
                    .at(to)
                    .map(|id| (id, &self.items[&id]))
                    .find(|(_id, i)| {
                        crate::diagnostics::stack_candidate();
                        i.stacks_with(&transferred)
                            && self.merge_destination_available(*_id)
                            && (!taking
                                || !source.spec.has_instance_condition()
                                || self.pickup_merge_allowed(actor, item, *_id))
                            && (taking
                                || (i.motion.same_kinematics(&self.actors[&actor].motion)
                                    && i.orientation == self.actors[&actor].orientation)
                                || (i.motion == crate::MotionState::default()
                                    && self.actors[&actor]
                                        .motion
                                        .same_kinematics(&crate::MotionState::default())))
                    })
            } else {
                None
            };
        self.prepare_stack_transfer_with_condition(
            item,
            destination.map(|(id, _)| id),
            quantity,
            to,
            Some(actor),
            transferred.condition,
        )
    }

    #[cfg(test)]
    pub(crate) fn apply_transfer(
        &mut self,
        source: ItemId,
        result: ItemId,
        quantity: u64,
        location: ItemLocation,
    ) -> Result<(), GameError> {
        let merge = (source != result && self.items.contains_key(&result)).then_some(result);
        self.apply_transfer_with_merge(source, result, merge, quantity, location)
    }

    #[cfg(test)]
    fn apply_transfer_with_merge(
        &mut self,
        source: ItemId,
        result: ItemId,
        merge: Option<ItemId>,
        quantity: u64,
        location: ItemLocation,
    ) -> Result<(), GameError> {
        let condition = self
            .items
            .get(&source)
            .ok_or(GameError::ItemUnavailable)?
            .condition;
        self.apply_transfer_mutation(TransferMutation {
            source,
            result,
            merge,
            quantity,
            destination: location,
            condition,
            recovery_only: false,
        })
    }
    fn apply_transfer_mutation(&mut self, mutation: TransferMutation) -> Result<(), GameError> {
        let TransferMutation {
            source,
            result,
            merge,
            quantity,
            destination: location,
            condition,
            recovery_only,
        } = mutation;
        let item = self.items.get(&source).ok_or(GameError::ItemUnavailable)?;
        let mut transferred = item.clone();
        transferred.ward = None;
        transferred.condition = condition;
        if transferred.condition != item.condition && !transferred.condition_valid() {
            return Err(GameError::ItemUnavailable);
        }
        if quantity == 0
            || quantity > item.quantity
            || (source == result && quantity != item.quantity)
        {
            return Err(GameError::InvalidQuantity);
        }
        if item.free_quantity(None).is_none_or(|free| quantity > free) {
            return Err(GameError::ItemUnavailable);
        }
        let destination_quantity = merge
            .map(|id| {
                let destination = self.items.get(&id).ok_or(GameError::ItemUnavailable)?;
                if id == source
                    || destination.location != location
                    || !transferred.stacks_with(destination)
                    || !self.merge_destination_available(id)
                    || ((result == id)
                        != (!item.spec.has_instance_condition()
                            || matches!(
                                (item.location, location),
                                (ItemLocation::Ground(_), ItemLocation::Carried(_))
                            )))
                {
                    return Err(GameError::ItemUnavailable);
                }
                transferred.origin = item.origin.combine(&destination.origin);
                destination
                    .quantity
                    .checked_add(quantity)
                    .ok_or(GameError::InvalidQuantity)
            })
            .transpose()?;
        let recipient = match location {
            ItemLocation::Carried(owner) => Some(owner),
            ItemLocation::Ground(_) => None,
        };
        if recovery_only && recipient.is_none() {
            return Err(GameError::ItemUnavailable);
        }
        let (remaining_claims, moved_claims) = ProjectileClaims::split(
            &item.projectile_claims,
            item.quantity,
            quantity,
            recipient,
            recovery_only,
        )?;
        let result_claims = match (recipient, merge) {
            (Some(_), _) => None,
            (None, Some(id)) => {
                ProjectileClaims::merged(&self.items[&id].projectile_claims, moved_claims)?
            }
            (None, None) => moved_claims,
        };
        if source == result && merge.is_some() {
            return Err(GameError::ItemUnavailable);
        }
        let fresh = source != result && merge != Some(result);
        if fresh && (result != self.next_item_at(location)? || self.items.contains_key(&result)) {
            return Err(GameError::ItemUnavailable);
        }
        let (motion, orientation) = match (item.location, location) {
            (ItemLocation::Carried(owner), ItemLocation::Ground(_)) => {
                let actor = self.actors.get(&owner).ok_or(GameError::UnknownActor)?;
                (actor.motion.without_fall(), actor.orientation)
            }
            _ => (crate::MotionState::default(), 0),
        };
        if item.charges.is_some() {
            // Devices are singleton instances: a custody transition keeps the ID.
            if source != result || merge.is_some() {
                return Err(GameError::ItemUnavailable);
            }
            if let ItemLocation::Carried(owner) = item.location {
                if location != item.location {
                    self.charge_custody_lost(owner, source);
                }
            }
        }
        if source == result {
            self.items
                .edit(source, |item| {
                    item.motion = motion;
                    item.orientation = orientation;
                    item.location = location;
                    item.projectile_claims = result_claims;
                    item.condition = condition;
                    if matches!(location, ItemLocation::Carried(_)) {
                        if let Some(fuel) = item.fuel.as_mut() {
                            fuel.lit = false;
                        }
                    }
                })
                .ok_or(GameError::ItemUnavailable)?;
            return Ok(());
        }
        // The validated snapshot already owns the definition and origin.
        // Reuse it after editing the source instead of looking up each field.
        let remainder = transferred.quantity - quantity;
        let origin = transferred.origin;
        if remainder == 0 {
            self.retire_item(source);
        } else {
            self.items
                .edit(source, |item| {
                    item.quantity = remainder;
                    item.projectile_claims = remaining_claims;
                })
                .ok_or(GameError::ItemUnavailable)?;
        }
        if merge == Some(result) {
            self.items
                .edit(result, |existing| {
                    existing.origin = origin;
                    existing.quantity = destination_quantity.expect("validated merge");
                    existing.projectile_claims = result_claims;
                })
                .ok_or(GameError::ItemUnavailable)?;
        } else {
            if let Some(merge) = merge {
                self.retire_item(merge);
            }
            self.items.insert(
                result,
                Item {
                    origin,
                    condition,
                    charges: transferred.charges,
                    ward: None,
                    projectile_claims: result_claims,
                    relocation_elapsed: transferred.relocation_elapsed,
                    fuel: transferred.fuel.map(|mut fuel| {
                        if recipient.is_some() {
                            fuel.lit = false;
                        }
                        fuel
                    }),
                    corpse: None,
                    holds: vec![],
                    motion,
                    orientation,
                    spec: transferred.spec,
                    quantity: destination_quantity.unwrap_or(quantity),
                    location,
                },
            );
            if fresh {
                self.item_ids.reserve(result.0)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_item_authority_uses_explicit_key_not_localized_name() {
        let identity: crate::ItemIdentity = "item.misc.copper-token".parse().unwrap();
        let first = ItemSpec::ordinary(identity.clone(), "copper token".into());
        let translated = ItemSpec::ordinary(identity.clone(), "translated token label".into());
        assert_eq!(first.identity, translated.identity);
        assert_eq!(first.identity, translated.identity);
        assert_ne!(first.name, translated.name);
    }

    use std::num::NonZeroU64;
    use tor_world::{Position, RegionId};

    fn relocation_at(region: u64, x: i32) -> Location {
        Location {
            region: RegionId(region),
            position: Position { x, y: 1, z: 0 },
        }
    }

    fn relocation_fixture(owner: Option<ActorId>) -> (Game, ItemId) {
        let mut game = Game::region_corridor(42, 2, crate::test_creatures::content());
        if let Some(owner) = owner {
            game.spawn_authored_actor(owner.0, relocation_at(1, 1), NonZeroU64::new(100).unwrap())
                .unwrap();
        }
        let mut spec = ItemSpec::ordinary(
            "item.test.unique-amulet".parse().unwrap(),
            "unique amulet".into(),
        );
        spec.class = ItemClass::Amulet;
        spec.properties.insert("material".into(), "gold".into());
        let item = game
            .place_item_stack(100, relocation_at(1, 1), owner, 1, spec)
            .unwrap();
        (game, item)
    }

    #[test]
    fn learned_identity_is_owned_by_the_observing_actor() {
        let first = ActorId(10);
        let (mut game, _) = relocation_fixture(Some(first));
        let second = game
            .spawn_actor(relocation_at(2, 2), NonZeroU64::new(100).unwrap())
            .unwrap();
        let identity = "item.scroll.identify-wand".parse().unwrap();
        assert!(!game.knows_item_identity(first, &identity));
        game.learn_identity(first, &identity).unwrap();
        assert!(game.knows_item_identity(first, &identity));
        assert!(!game.knows_item_identity(second, &identity));
    }

    #[test]
    fn exact_relocation_moves_ground_item_without_recreating_or_merging() {
        let (mut game, item) = relocation_fixture(None);
        let source = ItemLocation::Ground(relocation_at(1, 1));
        let destination = relocation_at(2, 2);
        let spec = game.items[&item].spec.clone();
        let pile = game
            .place_item_stack(101, destination, None, 1, (*spec).clone())
            .unwrap();
        let actor = game
            .spawn_actor(destination, NonZeroU64::new(100).unwrap())
            .unwrap();
        game.items.edit(item, |entry| {
            entry.motion.velocity = [17, 0, 0];
            entry.motion.displacement = [0, 7, 0];
            entry.orientation = 7;
        });
        let allocator = game.item_ids.clone();
        let before = game.clone();

        game.relocate_exact_item_in_candidate(item, source, destination)
            .unwrap();

        assert_eq!(game.items.len(), before.items.len());
        assert_eq!(game.items[&item].spec, spec);
        assert!(game.items[&item]
            .spec
            .shares_storage(&before.items[&item].spec));
        assert_eq!(game.items[&item].quantity, 1);
        assert_eq!(
            game.items[&item].location,
            ItemLocation::Ground(destination)
        );
        assert_eq!(game.items[&item].motion, crate::MotionState::default());
        assert_eq!(game.items[&item].orientation, 0);
        assert_eq!(game.items.at(source).count(), 0);
        assert_eq!(
            game.items
                .at(ItemLocation::Ground(destination))
                .collect::<Vec<_>>(),
            vec![item, pile]
        );
        assert_eq!(game.item_ids, allocator);
        assert_eq!(game.actors[&actor], before.actors[&actor]);
        assert_eq!(game.tick(), before.tick());
        assert_eq!(game.draws.clone(), before.draws.clone());
    }

    #[test]
    fn exact_relocation_removes_npc_inventory_without_inheriting_motion() {
        let carrier = ActorId(7);
        let (mut game, item) = relocation_fixture(Some(carrier));
        let source = ItemLocation::Carried(carrier);
        let destination = relocation_at(2, 3);
        let mut actor = game.actors.get_mut(&carrier).unwrap();
        actor.motion.velocity = [19, 0, 0];
        actor.motion.displacement = [0, 11, 0];
        actor.orientation = 8;
        drop(actor);
        let before = game.clone();

        game.relocate_exact_item_in_candidate(item, source, destination)
            .unwrap();

        assert_eq!(game.items.at(source).count(), 0);
        assert_eq!(
            game.items[&item].location,
            ItemLocation::Ground(destination)
        );
        assert_eq!(game.items[&item].motion, crate::MotionState::default());
        assert_eq!(game.items[&item].orientation, 0);
        assert_eq!(game.items[&item].spec, before.items[&item].spec);
        assert_eq!(game.items[&item].quantity, before.items[&item].quantity);
        assert_eq!(game.item_ids, before.item_ids);
        assert_eq!(game.actors[&carrier], before.actors[&carrier]);
    }

    #[test]
    fn exact_relocation_same_cell_is_a_resting_placement() {
        let (mut game, item) = relocation_fixture(None);
        let at = relocation_at(1, 1);
        game.items.edit(item, |entry| {
            entry.motion.velocity = [31, 0, 0];
            entry.motion.displacement = [0, 13, 0];
            entry.orientation = 9;
        });
        let before = game.clone();

        game.relocate_exact_item_in_candidate(item, ItemLocation::Ground(at), at)
            .unwrap();

        assert_eq!(
            game.items.at(ItemLocation::Ground(at)).collect::<Vec<_>>(),
            vec![item]
        );
        assert_eq!(game.items[&item].motion, crate::MotionState::default());
        assert_eq!(game.items[&item].orientation, 0);
        assert_eq!(game.items[&item].spec, before.items[&item].spec);
        assert_eq!(game.item_ids, before.item_ids);
        assert_eq!(game.items.len(), 1);
    }

    #[test]
    fn exact_relocation_rejects_missing_item_and_stale_expected_source() {
        let (mut game, item) = relocation_fixture(None);
        for (id, source) in [
            (ItemId(999), ItemLocation::Ground(relocation_at(1, 1))),
            (item, ItemLocation::Ground(relocation_at(1, 2))),
            (item, ItemLocation::Carried(ActorId(7))),
        ] {
            let before = game.clone();
            assert_eq!(
                game.relocate_exact_item_in_candidate(id, source, relocation_at(2, 2)),
                Err(GameError::ItemUnavailable)
            );
            assert_eq!(game, before);
        }
    }

    #[test]
    fn exact_relocation_rejects_invalid_world_destination_before_mutation() {
        let (mut game, item) = relocation_fixture(None);
        let wall = relocation_at(2, 4);
        game.set_wall(wall, true).unwrap();
        for destination in [wall, relocation_at(2, 12), relocation_at(999, 1)] {
            let before = game.clone();
            assert_eq!(
                game.relocate_exact_item_in_candidate(
                    item,
                    ItemLocation::Ground(relocation_at(1, 1)),
                    destination,
                ),
                Err(GameError::InvalidLocation)
            );
            assert_eq!(game, before);
        }
    }

    #[test]
    fn exact_relocation_rejects_non_artifact_shapes_and_capabilities() {
        let (original, item) = relocation_fixture(None);
        let source = original.items[&item].location;
        for corruption in 0..9 {
            let mut game = original.clone();
            game.items.edit(item, |entry| match corruption {
                0 => entry.quantity = 0,
                1 => entry.quantity = 2,
                2 => entry.spec.stackable = true,
                3 => entry.spec.class = ItemClass::Misc,
                4 => entry.spec.identity = "item.unknown".parse().unwrap(),
                5 => {
                    entry.spec.equipment = Some(crate::EquipmentSpec {
                        periodic_relocation: None,
                        potency_modifiers: Vec::new(),
                        weapon_profile: None,
                        armor: None,
                        slot: crate::content_ids::EquipmentSlot::new("shield").unwrap(),
                        attack: None,
                        modifiers: vec![],
                    })
                }
                6 => {
                    entry.spec.consumable = Some(crate::ConsumableSpec {
                        descriptors: vec![],
                        discovery: crate::ItemDiscovery::SelfEffect,
                        effects: vec![],
                    })
                }
                7 => {
                    entry.spec.edible = Some(crate::EdibleSpec {
                        nutrition: crate::rules::AmountExpr::Fixed { amount: 1 },
                    })
                }
                8 => {
                    entry.spec.supply = Some(crate::content_ids::SupplyId::new("bandage").unwrap())
                }
                _ => unreachable!(),
            });
            let before = game.clone();
            assert_eq!(
                game.relocate_exact_item_in_candidate(item, source, relocation_at(2, 2)),
                Err(GameError::ItemUnavailable),
                "corruption {corruption}"
            );
            assert_eq!(game, before, "corruption {corruption}");
        }
    }

    #[test]
    fn exact_relocation_rejects_missing_carrier_and_equipped_aliases() {
        let carrier = ActorId(7);
        let (original, item) = relocation_fixture(Some(carrier));
        for corruption in 0..3 {
            let mut game = original.clone();
            match corruption {
                0 => {
                    game.items.edit(item, |entry| {
                        entry.location = ItemLocation::Carried(ActorId(999));
                    });
                }
                1 => {
                    game.actors
                        .get_mut(&carrier)
                        .unwrap()
                        .equipment
                        .insert(crate::EquipmentSlotId(0), item);
                }
                2 => {
                    let other = game
                        .spawn_actor(relocation_at(1, 2), NonZeroU64::new(100).unwrap())
                        .unwrap();
                    game.actors
                        .get_mut(&other)
                        .unwrap()
                        .equipment
                        .insert(crate::EquipmentSlotId(0), item);
                }
                _ => unreachable!(),
            }
            let source = game.items[&item].location;
            let before = game.clone();
            assert_eq!(
                game.relocate_exact_item_in_candidate(item, source, relocation_at(2, 2)),
                Err(GameError::ItemUnavailable)
            );
            assert_eq!(game, before);
        }
    }

    #[test]
    fn exact_relocation_rejects_claimants_instead_of_erasing_invalid_evidence() {
        let (original, item) = relocation_fixture(Some(ActorId(7)));
        for quantity in [0, 1, 2] {
            let mut game = original.clone();
            game.items.edit(item, |entry| {
                entry.holds.push(crate::supplies::ItemHold {
                    key: crate::supplies::ItemClaimKey {
                        lineage: crate::supplies::PreparationLineage {
                            actor: ActorId(7),
                            origin: crate::IntentionId(1),
                        },
                        cost_ordinal: 0,
                    },
                    quantity,
                });
            });
            let before = game.clone();
            assert_eq!(
                game.relocate_exact_item_in_candidate(
                    item,
                    ItemLocation::Carried(ActorId(7)),
                    relocation_at(2, 2),
                ),
                Err(GameError::ItemUnavailable)
            );
            assert_eq!(game, before);
            assert_eq!(
                game.items.claimed().map(|(id, _)| id).collect::<Vec<_>>(),
                vec![item]
            );
        }
    }

    #[test]
    fn exact_relocation_parent_candidate_discards_a_later_failure() {
        let (original, item) = relocation_fixture(None);
        let before = original.clone();
        let source = original.items[&item].location;
        let destination = relocation_at(2, 2);
        let mut candidate = original.clone();
        let result = (|| {
            candidate.relocate_exact_item_in_candidate(item, source, destination)?;
            candidate.relocate_exact_item_in_candidate(item, source, relocation_at(2, 3))
        })();
        assert_eq!(result, Err(GameError::ItemUnavailable));
        assert_ne!(
            candidate.items[&item].location,
            original.items[&item].location
        );
        drop(candidate);
        assert_eq!(original, before);

        let mut retried = original.clone();
        retried
            .relocate_exact_item_in_candidate(item, source, destination)
            .unwrap();
        let mut control = before;
        control
            .relocate_exact_item_in_candidate(item, source, destination)
            .unwrap();
        assert_eq!(retried, control);
        assert_eq!(retried.item_ids, original.item_ids);
    }

    #[test]
    fn supplies_are_part_of_stack_identity_and_require_current_owned_field() {
        let mut value = serde_json::to_value(ItemSpec::ordinary(
            "item.test.bandage".parse().unwrap(),
            "bandage".into(),
        ))
        .unwrap();
        value["supply"] = serde_json::json!("bandage");
        value["stackable"] = serde_json::json!(true);
        let bandage: ItemSpec = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(bandage, bandage.clone());
        let rules = crate::test_creatures::content();
        assert!(bandage.validate_rules(rules.rules()).is_ok());
        value["supply"] = serde_json::json!("ration");
        let ration: ItemSpec = serde_json::from_value(value.clone()).unwrap();
        assert_ne!(bandage, ration);
        value["supply"] = serde_json::json!("unknown_supply");
        let unknown: ItemSpec = serde_json::from_value(value.clone()).unwrap();
        assert!(unknown.validate_rules(rules.rules()).is_err());
        value.as_object_mut().unwrap().remove("supply");
        assert!(serde_json::from_value::<ItemSpec>(value).is_err());
    }

    #[test]
    fn equipment_cannot_also_be_finite_supply_content() {
        let rules = crate::test_creatures::content();
        let mut value = serde_json::to_value(ItemSpec::ordinary(
            "item.test.bandage-shield".parse().unwrap(),
            "bandage shield".into(),
        ))
        .unwrap();
        value["class"] = serde_json::json!("armor");
        value["supply"] = serde_json::json!("bandage");
        value["equipment"] = serde_json::json!({"slot":"shield", "periodic_relocation":null, "armor":null, "attack":null, "weapon_profile":null, "modifiers":[], "potency_modifiers":[]});
        let spec: ItemSpec = serde_json::from_value(value).unwrap();
        assert!(!spec.valid());
        assert!(spec.validate_rules(rules.rules()).is_err());
    }

    #[test]
    fn stack_splits_do_not_copy_unrelated_item_definitions() {
        for count in [16, 256, 4096] {
            let mut game = Game::new(
                (*Game::two_room(42, crate::test_creatures::content()).world).clone(),
                42,
                crate::test_creatures::content(),
            );
            let at = Location {
                region: RegionId(1),
                position: Position { x: 1, y: 1, z: 0 },
            };
            let actor = game.spawn_actor(at, NonZeroU64::new(100).unwrap()).unwrap();
            for id in 1..=count {
                let mut spec = ItemSpec::ordinary(
                    format!("item.test.token-{id}").parse().unwrap(),
                    format!("token-{id}"),
                );
                spec.stackable = true;
                spec.properties.insert("material".into(), "stone".into());
                game.place_item_stack(id, at, None, 2, spec).unwrap();
            }
            let old = game.clone();
            let before = ITEM_DEFINITION_COPIES.with(|copies| copies.get());
            game.act(
                actor,
                crate::Action::Take {
                    item: ItemId(1),
                    quantity: Some(1),
                },
            )
            .unwrap();
            let copied = ITEM_DEFINITION_COPIES.with(|copies| copies.get()) - before;
            assert_eq!(copied, 0, "item count {count}");
            assert_eq!(old.items.len(), count as usize);
            assert_eq!(old.items[&ItemId(1)].quantity, 2);
            assert_eq!(game.items[&ItemId(1)].quantity, 1);
            let taken = old.next_item_at(ItemLocation::Carried(actor)).unwrap();
            assert_eq!(game.items[&taken].quantity, 1);
            assert_eq!(game.items[&taken].location, ItemLocation::Carried(actor));
            assert_eq!(game.items[&taken].spec, old.items[&ItemId(1)].spec);
        }
    }

    #[test]
    fn knowledge_survives_removal_of_last_instance_without_item_use_mechanics() {
        let mut game = Game::two_room(0, crate::test_creatures::content());
        let at = Location {
            region: RegionId(1),
            position: Position { x: 1, y: 1, z: 0 },
        };
        let actor = game.spawn_actor(at, NonZeroU64::new(100).unwrap()).unwrap();
        let mut spec = ItemSpec::ordinary("item.test.healing".parse().unwrap(), "healing".into());
        spec.appearance = "red potion".into();
        spec.concealed = true;
        game.place_item_stack(100, at, None, 1, spec.clone())
            .unwrap();
        game.identify_item(actor, ItemId(100)).unwrap();
        game.items.remove(&ItemId(100));
        let mut shared = crate::checkpoint::SharedState::default();
        let snapshot = game.checkpoint(&mut shared);
        let mut restored =
            Game::restore_checkpoint(snapshot, &shared, game.content().clone()).unwrap();
        restored.place_item_stack(101, at, None, 1, spec).unwrap();
        assert!(
            restored
                .observe(actor)
                .unwrap()
                .ground_items
                .iter()
                .find(|i| i.id == ItemId(101))
                .unwrap()
                .identified
        );
    }
}
