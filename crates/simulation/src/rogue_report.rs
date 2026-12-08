//! Terminal-only presentation of an opted-in Rogue run, without repricing or
//! consulting current observer knowledge.
use super::{
    rogue_kills::RogueKills,
    rogue_score_inventory::{Payout, ScoringInventory},
    RogueAccountingPhase, RogueEnding,
};
use crate::{content_ids::SpeciesId, ActorId, EquipmentSlotId, Game, ItemIdentity};
use std::num::{NonZeroU32, NonZeroU64};

/// A borrowed report for a completed run. The host authenticates its reader.
pub struct RogueReport<'a> {
    pub ending: RogueEnding,
    pub deepest_floor: Option<NonZeroU32>,
    inventory: Option<&'a ScoringInventory>,
    payout: Option<&'a Payout>,
    kills: Option<&'a RogueKills>,
}

/// Fully identified carried equipment and supplies from the ending snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RogueReportItem<'a> {
    pub identity: &'a ItemIdentity,
    pub name: &'a str,
    pub quantity: u64,
    pub equipped_slot: Option<EquipmentSlotId>,
    pub charges: Option<u16>,
    pub effective_armor: Option<u32>,
    pub hit_enchantment: i32,
    pub damage_enchantment: i32,
    pub potency: i32,
    pub corrosion: u32,
    pub armor_deterioration: u32,
    pub armor_enchantment: u32,
    pub cursed: bool,
    pub protected: bool,
    /// Present only in a valid victory appraisal; zero is a real price.
    pub sale_value: Option<u64>,
}

impl<'a> RogueReport<'a> {
    pub fn gold(&self) -> Option<u64> {
        self.inventory.map(|input| input.gold)
    }

    pub fn death_tax(&self) -> Option<u64> {
        self.payout.map(|paid| paid.death_tax)
    }

    pub fn final_score(&self) -> Option<u64> {
        self.payout.map(|paid| paid.final_score)
    }

    /// None means the inventory was unavailable, not that it was empty.
    pub fn items(&self) -> Option<impl ExactSizeIterator<Item = RogueReportItem<'a>> + 'a> {
        let sales = self
            .payout
            .map_or(&[][..], |paid| paid.carried_sales.as_slice());
        Some(
            self.inventory?
                .items
                .iter()
                .enumerate()
                .map(move |(index, item)| RogueReportItem {
                    identity: &item.identity,
                    name: &item.name,
                    quantity: item.quantity,
                    equipped_slot: item.slot,
                    charges: item.charges,
                    effective_armor: item.effective_armor,
                    hit_enchantment: item.condition.hit_enchantment,
                    damage_enchantment: item.condition.damage_enchantment,
                    potency: item.condition.potency,
                    corrosion: item.condition.corrosion,
                    armor_deterioration: item.condition.armor_penalty,
                    armor_enchantment: item.condition.armor_enchantment,
                    cursed: item.condition.cursed,
                    protected: item.condition.protected,
                    sale_value: sales.get(index).copied(),
                }),
        )
    }

    /// Stable species keys keep counts separate even when two species have the
    /// same display label. None means exact counts were unavailable.
    pub fn kills(&self) -> Option<impl ExactSizeIterator<Item = (&'a SpeciesId, NonZeroU64)> + 'a> {
        Some(
            self.kills?
                .rows()
                .iter()
                .map(|(species, count)| (species, *count)),
        )
    }
}

impl Game {
    /// The requested actor must own the finished record. This is not a session
    /// authorization check; the host must authenticate the owner separately.
    pub fn rogue_run_report(&self, owner: ActorId) -> Option<RogueReport<'_>> {
        let run = self
            .rogue_accounting()
            .filter(|score| score.owner == owner)?;
        let RogueAccountingPhase::Finished {
            ending,
            inventory,
            deepest_floor,
            payout,
        } = &run.phase
        else {
            return None;
        };
        Some(RogueReport {
            ending: *ending,
            deepest_floor: *deepest_floor,
            inventory: inventory.as_deref(),
            payout: payout.as_ref(),
            kills: run.kills.as_deref(),
        })
    }
}
