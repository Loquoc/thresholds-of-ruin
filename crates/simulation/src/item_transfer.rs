//! Ordered operands for an admitted atomic inventory transfer.
use crate::{ActorId, ItemId};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, num::NonZeroU64};

pub(crate) const MAX_TRANSFER_ITEMS: usize = 64;

/// Physical stock and observer-visible apparent stock remain distinct
/// internally. A caller resolves both from the same disclosed item selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferTarget {
    Item(ItemId),
    ApparentObject(ActorId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct TransferOperand {
    pub target: TransferTarget,
    pub quantity: Option<u64>,
}

impl<'de> Deserialize<'de> for TransferOperand {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            target: TransferTarget,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            quantity: Option<u64>,
        }
        let Fields { target, quantity } = crate::bounded::named_map(d)?;
        Ok(Self { target, quantity })
    }
}

/// A batch and its order survive admission and checkpoint restore. No
/// destination stack, ownership, or reach is frozen by this value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TransferBatch {
    taking: bool,
    rows: Vec<TransferOperand>,
    /// Server-authored row constraints. Not accepted from public client actions.
    #[serde(skip_serializing_if = "Option::is_none")]
    projectile_recovery_rows: Option<NonZeroU64>,
}

impl TransferBatch {
    pub fn new(taking: bool, rows: Vec<TransferOperand>) -> Option<Self> {
        if rows.is_empty() || rows.len() > MAX_TRANSFER_ITEMS {
            return None;
        }
        let mut seen = BTreeSet::new();
        if rows.iter().any(|row| {
            row.quantity == Some(0)
                || !seen.insert(row.target)
                || match row.target {
                    TransferTarget::Item(item) => item.0 == 0,
                    TransferTarget::ApparentObject(actor) => {
                        !taking
                            || actor.0 == 0
                            || row.quantity.is_some_and(|quantity| quantity != 1)
                    }
                }
        }) {
            return None;
        }
        Some(Self {
            taking,
            rows,
            projectile_recovery_rows: None,
        })
    }

    /// Apply an internal, durable constraint without freezing the quantity
    /// actually available when the ordered pickup reaches settlement.
    pub fn with_projectile_recovery_rows(mut self, rows: Option<NonZeroU64>) -> Option<Self> {
        if let Some(mask) = rows.map(NonZeroU64::get) {
            if !self.taking
                || mask
                    .checked_shr(self.rows.len() as u32)
                    .is_some_and(|tail| tail != 0)
                || self.rows.iter().enumerate().any(|(index, row)| {
                    !matches!(row.target, TransferTarget::Item(_))
                        || (mask & (1u64 << index) != 0 && row.quantity.is_none())
                })
            {
                return None;
            }
        }
        self.projectile_recovery_rows = rows;
        Some(self)
    }

    pub fn projectile_recovery_rows(&self) -> Option<NonZeroU64> {
        self.projectile_recovery_rows
    }

    pub(crate) fn requires_projectile_claim(&self, index: usize) -> bool {
        self.projectile_recovery_rows
            .is_some_and(|mask| mask.get() & (1u64 << index) != 0)
    }

    /// Exact-quantity transfers of physical objects from the floor.
    pub fn is_exact_physical_take(&self) -> bool {
        self.taking
            && self
                .rows
                .iter()
                .all(|row| matches!(row.target, TransferTarget::Item(_)) && row.quantity.is_some())
    }

    pub fn taking(&self) -> bool {
        self.taking
    }

    pub fn rows(&self) -> &[TransferOperand] {
        &self.rows
    }

    pub(crate) fn issued_operands(&self, next_actor: u64, next_item: u64) -> bool {
        self.rows.iter().all(|row| match row.target {
            TransferTarget::Item(item) => item.0 < next_item,
            TransferTarget::ApparentObject(actor) => actor.0 < next_actor,
        })
    }
}

impl<'de> Deserialize<'de> for TransferBatch {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            taking: bool,
            rows: crate::bounded::Bounded<TransferOperand, MAX_TRANSFER_ITEMS>,
            projectile_recovery_rows: Option<NonZeroU64>,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        let Fields {
            taking,
            rows,
            projectile_recovery_rows,
        } = fields;
        Self::new(taking, rows.0)
            .and_then(|batch| batch.with_projectile_recovery_rows(projectile_recovery_rows))
            .ok_or_else(|| serde::de::Error::custom("invalid transfer batch"))
    }
}
