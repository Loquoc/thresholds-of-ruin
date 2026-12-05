//! Ordered selection for one pickup or drop. Shape validation is not authority.
use crate::ItemTarget;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Maximum number of distinct item rows in one transfer.
pub const MAX_TRANSFER_ITEMS: usize = 64;

/// One opaque source and an optional quantity; None requests the whole source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ItemTransferRow {
    pub item: ItemTarget,
    #[serde(with = "crate::integers::optional_unsigned")]
    pub quantity: Option<u64>,
}

impl<'de> Deserialize<'de> for ItemTransferRow {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            item: ItemTarget,
            #[serde(default, with = "crate::integers::optional_unsigned")]
            quantity: Option<u64>,
        }
        let Fields { item, quantity } = crate::bounded::named_map(d)?;
        Ok(Self { item, quantity })
    }
}

/// A nonempty, bounded selection with no repeated items or zero quantities.
/// Preserve order: it affects replay identity and which stack IDs are retained.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct ItemTransferSelection(Vec<ItemTransferRow>);

impl ItemTransferSelection {
    /// Build a selection without sorting or resolving its opaque item references.
    pub fn new(rows: Vec<ItemTransferRow>) -> Option<Self> {
        if rows.is_empty() || rows.len() > MAX_TRANSFER_ITEMS {
            return None;
        }
        let mut seen = BTreeSet::new();
        if rows
            .iter()
            .any(|row| row.quantity == Some(0) || !seen.insert(row.item))
        {
            return None;
        }
        Some(Self(rows))
    }

    /// Return the rows in request order.
    pub fn rows(&self) -> &[ItemTransferRow] {
        &self.0
    }
}

impl<'de> Deserialize<'de> for ItemTransferSelection {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let rows = crate::bounded::bounded::<D, _, MAX_TRANSFER_ITEMS>(d)?;
        Self::new(rows).ok_or_else(|| serde::de::Error::custom("invalid item transfer selection"))
    }
}

/// One committed transfer effect with observer-scoped references.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ItemTransferEffect {
    Taken {
        item: ItemTarget,
        result: ItemTarget,
        #[serde(with = "crate::integers::unsigned")]
        quantity: u64,
    },
    Dropped {
        item: ItemTarget,
        result: ItemTarget,
        #[serde(with = "crate::integers::unsigned")]
        quantity: u64,
    },
    Crumbled {
        item: ItemTarget,
        #[serde(with = "crate::integers::unsigned")]
        quantity: u64,
    },
}

impl<'de> Deserialize<'de> for ItemTransferEffect {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Fields {
            Taken {
                item: ItemTarget,
                result: ItemTarget,
                #[serde(with = "crate::integers::unsigned")]
                quantity: u64,
            },
            Dropped {
                item: ItemTarget,
                result: ItemTarget,
                #[serde(with = "crate::integers::unsigned")]
                quantity: u64,
            },
            Crumbled {
                item: ItemTarget,
                #[serde(with = "crate::integers::unsigned")]
                quantity: u64,
            },
        }
        Ok(match crate::bounded::named_map(d)? {
            Fields::Taken {
                item,
                result,
                quantity,
            } => Self::Taken {
                item,
                result,
                quantity,
            },
            Fields::Dropped {
                item,
                result,
                quantity,
            } => Self::Dropped {
                item,
                result,
                quantity,
            },
            Fields::Crumbled { item, quantity } => Self::Crumbled { item, quantity },
        })
    }
}

impl ItemTransferEffect {
    fn source_quantity(self) -> (ItemTarget, u64) {
        match self {
            Self::Taken { item, quantity, .. }
            | Self::Dropped { item, quantity, .. }
            | Self::Crumbled { item, quantity } => (item, quantity),
        }
    }
}

/// Multiple results of the same pickup or drop, in the original selection order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct ItemTransferEffects(Vec<ItemTransferEffect>);

impl ItemTransferEffects {
    pub fn new(rows: Vec<ItemTransferEffect>) -> Option<Self> {
        if !(2..=MAX_TRANSFER_ITEMS).contains(&rows.len()) {
            return None;
        }
        let dropped = matches!(rows[0], ItemTransferEffect::Dropped { .. });
        let mut sources = BTreeSet::new();
        rows.iter()
            .all(|row| {
                let (item, quantity) = row.source_quantity();
                quantity != 0
                    && sources.insert(item)
                    && matches!(row, ItemTransferEffect::Dropped { .. }) == dropped
            })
            .then_some(Self(rows))
    }

    pub fn rows(&self) -> &[ItemTransferEffect] {
        &self.0
    }
}

impl<'de> Deserialize<'de> for ItemTransferEffects {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let rows = crate::bounded::bounded::<D, _, MAX_TRANSFER_ITEMS>(d)?;
        Self::new(rows).ok_or_else(|| serde::de::Error::custom("invalid item transfer effects"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn row(id: u8, quantity: Option<u64>) -> ItemTransferRow {
        ItemTransferRow {
            item: ItemTarget::from_digest([id; 32]),
            quantity,
        }
    }

    #[test]
    fn effects_are_ordered_named_records_with_typed_refs() {
        let first = row(9, None).item;
        let second = row(3, None).item;
        let batch = json!([
            {"kind":"taken","item":first,"result":first,"quantity":"5"},
            {"kind":"taken","item":second,"result":first,"quantity":"18446744073709551615"},
        ]);
        let decoded: ItemTransferEffects = serde_json::from_value(batch.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), batch);
        assert!(matches!(decoded.rows(), [
            ItemTransferEffect::Taken { item: a, quantity: 5, .. },
            ItemTransferEffect::Taken { item: b, result: c, quantity: u64::MAX },
        ] if *a == first && *b == second && *c == first));
        for invalid in [
            json!([batch[0]]),
            json!([batch[0], batch[0]]),
            json!([batch[0], {"kind":"dropped","item":second,"result":first,"quantity":"1"}]),
            json!([batch[0], {"kind":"crumbled","item":second,"quantity":"0"}]),
            json!([batch[0], {"kind":"crumbled","item":second,"quantity":1}]),
            json!([batch[0], ["crumbled", second, "1"]]),
            json!(vec![batch[0].clone(); MAX_TRANSFER_ITEMS + 1]),
        ] {
            assert!(serde_json::from_value::<ItemTransferEffects>(invalid).is_err());
        }
    }

    #[test]
    fn preserves_order_and_quantity_including_u64_max() {
        let rows = [row(9, Some(u64::MAX)), row(1, None)];
        let selection = ItemTransferSelection::new(rows.to_vec()).unwrap();
        let input = json!([
            {"item": rows[0].item.to_string(), "quantity": "18446744073709551615"},
            {"item": rows[1].item.to_string(), "quantity": null}
        ]);
        assert_eq!(serde_json::to_value(&selection).unwrap(), input);
        assert_eq!(
            serde_json::from_value::<ItemTransferSelection>(input)
                .unwrap()
                .rows(),
            rows
        );
        assert_ne!(
            selection,
            ItemTransferSelection::new(rows.into_iter().rev().collect()).unwrap()
        );
    }

    #[test]
    fn accepts_at_limit_and_rejects_over_limit() {
        let rows: Vec<_> = (0..64).map(|id| row(id, None)).collect();
        assert_eq!(MAX_TRANSFER_ITEMS, 64);
        assert!(ItemTransferSelection::new(rows.clone()).is_some());
        let json = serde_json::to_value(&rows).unwrap();
        assert!(serde_json::from_value::<ItemTransferSelection>(json).is_ok());
        let mut over = rows;
        over.push(row(64, None));
        assert!(ItemTransferSelection::new(over.clone()).is_none());
        let json = serde_json::to_string(&over).unwrap();
        assert!(serde_json::from_str::<ItemTransferSelection>(&json).is_err());
    }

    #[test]
    fn rejects_empty_duplicate_and_zero_in_both_entry_points() {
        for rows in [
            vec![],
            vec![row(1, None), row(2, None), row(1, Some(2))],
            vec![row(3, Some(0))],
        ] {
            let json = serde_json::to_value(&rows).unwrap();
            assert!(ItemTransferSelection::new(rows).is_none());
            assert!(serde_json::from_value::<ItemTransferSelection>(json).is_err());
        }
    }

    #[test]
    fn only_typed_named_item_rows_and_canonical_quantities_are_accepted() {
        let item = row(12, None).item.to_string();
        let actor = crate::ActorTarget::from_digest([12; 32]).to_string();
        let all = json!([{"item": item}]);
        assert_eq!(
            serde_json::from_value::<ItemTransferSelection>(all)
                .unwrap()
                .rows(),
            &[row(12, None)]
        );
        for input in [
            json!([[item, null]]),
            json!([{"item": actor}]),
            json!([{"item": item, "extra": 1}]),
            json!([{"item": item, "quantity": 4}]),
            json!([{"item": item, "quantity": "04"}]),
            json!([{"item": item, "quantity": "18446744073709551616"}]),
            Value::Null,
        ] {
            assert!(
                serde_json::from_value::<ItemTransferSelection>(input.clone()).is_err(),
                "accepted {input}"
            );
        }
    }
}
