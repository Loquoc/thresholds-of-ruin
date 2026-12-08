//! Read-only, pre-reveal inputs for an opted-in Rogue run.
//! Do not project these private inputs over the wire as an ordinary view.
use crate::items::CurrencyKind;
use crate::{ActorId, EquipmentSlotId, Game, GameError, ItemId, ItemIdentity, ItemLocation};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[path = "rogue_appraisal.rs"]
mod appraisal;
#[path = "rogue_appraisal_catalog.rs"]
mod catalog;
use super::RogueEnding;
pub(crate) use appraisal::Payout;

// This bounds only the report input, not inventory capacity or run completion.
const MAX_REPORT_ITEMS: usize = 4096;
fn read_items<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ScoringItem>, D::Error> {
    Ok(crate::bounded::Bounded::<ScoringItem, MAX_REPORT_ITEMS>::deserialize(d)?.0)
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScoringInventory {
    pub(crate) gold: u64,
    #[serde(deserialize_with = "read_items")]
    pub(crate) items: Vec<ScoringItem>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScoringItem {
    pub(crate) item: ItemId,
    pub(crate) identity: ItemIdentity,
    pub(crate) name: String,
    pub(crate) appearance_asset: Option<String>,
    pub(crate) quantity: u64,
    pub(crate) slot: Option<EquipmentSlotId>,
    pub(crate) identity_known: bool,
    pub(crate) instance_numbers_known: bool,
    pub(crate) condition: crate::armor::ItemCondition,
    pub(crate) effective_armor: Option<u32>,
    pub(crate) charges: Option<u16>,
}

impl ScoringInventory {
    pub(crate) fn payout(&self, ending: RogueEnding) -> Option<Payout> {
        match ending {
            RogueEnding::Defeat => return appraisal::payout(self.gold, true, []).ok(),
            RogueEnding::Quit => return appraisal::payout(self.gold, false, []).ok(),
            RogueEnding::Victory => {}
        }
        let rows = self
            .items
            .iter()
            .map(|item| {
                catalog::row(
                    item.identity.as_str(),
                    catalog::FrozenFacts {
                        units: item.quantity,
                        appearance_asset: item.appearance_asset.as_deref().unwrap_or_default(),
                        identity_known: item.identity_known,
                        instance_known: item.identity_known && item.instance_numbers_known,
                        hit_enchantment: item.condition.hit_enchantment,
                        damage_enchantment: item.condition.damage_enchantment,
                        effective_armor: item.effective_armor,
                        ring_potency: item.condition.potency,
                        charges: item.charges,
                    },
                )
                .ok()
                .flatten()
            })
            .collect::<Option<Vec<_>>>()?;
        appraisal::payout(self.gold, false, rows).ok()
    }

    // Validate the saved arithmetic and row alignment, not prices in a newer
    // catalog. Reopening displays the original payout without reappraising.
    pub(crate) fn payout_valid(&self, ending: RogueEnding, payout: &Payout) -> bool {
        let (tax, sales) = match ending {
            RogueEnding::Victory => (0, self.items.len()),
            RogueEnding::Defeat => (self.gold / 10, 0),
            RogueEnding::Quit => (0, 0),
        };
        payout.death_tax == tax
            && payout.carried_sales.len() == sales
            && payout
                .carried_sales
                .iter()
                .try_fold(self.gold - tax, |total, &sale| total.checked_add(sale))
                == Some(payout.final_score)
    }

    pub(crate) fn valid(&self) -> bool {
        let mut equipped = BTreeSet::new();
        self.items.len() <= MAX_REPORT_ITEMS
            && self
                .items
                .windows(2)
                .all(|pair| pair[0].item < pair[1].item)
            && self.items.iter().all(|item| {
                item.item.0 != 0
                    && item.quantity != 0
                    && !item.identity.is_unknown()
                    && item.identity.as_str().split('.').count() >= 3
                    && !item.name.is_empty()
                    && item.name.len() <= 80
                    && !item.name.chars().any(char::is_control)
                    && item.condition.valid()
                    && item.slot.is_none_or(|slot| equipped.insert(slot))
            })
    }
}

impl Game {
    pub(crate) fn capture_scoring_inventory(
        &self,
        actor: ActorId,
    ) -> Result<ScoringInventory, GameError> {
        let owner = self.actors.get(&actor).ok_or(GameError::UnknownActor)?;
        self.capture_scoring_inventory_from(actor, owner)
    }

    // At a lethal boundary, use the prepared actor's knowledge and equipment
    // rather than an older published view. Carried stock is still owned here.
    pub(crate) fn capture_scoring_inventory_from(
        &self,
        actor: ActorId,
        owner: &crate::Actor,
    ) -> Result<ScoringInventory, GameError> {
        let equipped: BTreeMap<_, _> = owner
            .equipment
            .iter()
            .map(|(&slot, &id)| (id, slot))
            .collect();
        let mut gold = 0u64;
        let mut items = Vec::new();
        for id in self.items.at(ItemLocation::Carried(actor)) {
            let item = self.items.get(&id).ok_or(GameError::ItemUnavailable)?;
            if item.spec.currency == Some(CurrencyKind::Gold) {
                gold = gold
                    .checked_add(item.quantity)
                    .ok_or(GameError::InvalidQuantity)?;
                continue;
            }
            if items.len() >= MAX_REPORT_ITEMS {
                return Err(GameError::InvalidQuantity);
            }
            let identity_known = crate::observation::item_identity_known(owner, item, true);
            let known = owner.known_equipment.disclosed(id);
            let instance_numbers_known = if item.charges.is_some() {
                owner.known_charges.observed(id, item.charges).is_some()
            } else {
                known.enchantments.potency.is_some()
            };
            let effective_armor = item
                .spec
                .equipment
                .as_ref()
                .and_then(|spec| spec.armor)
                .map(|armor| {
                    item.condition
                        .effective_armor(armor)
                        .ok_or(GameError::ItemUnavailable)
                })
                .transpose()?;
            items.push(ScoringItem {
                item: id,
                identity: item.spec.identity.clone(),
                name: item.spec.name.clone(),
                appearance_asset: item.spec.asset.clone(),
                quantity: item.quantity,
                slot: equipped.get(&id).copied(),
                identity_known,
                instance_numbers_known,
                effective_armor,
                condition: item.condition,
                charges: item.charges,
            });
        }
        items.sort_unstable_by_key(|row| row.item);
        Ok(ScoringInventory { gold, items })
    }
}
