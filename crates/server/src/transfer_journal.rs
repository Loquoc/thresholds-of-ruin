//! Save-owned, ordered effects for one inventory action.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const MAX_ROWS: usize = 64;

/// A stock movement or crumble. IDs are internal, never presented directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransferEffect {
    Taken {
        item: u64,
        result: u64,
        quantity: u64,
    },
    Dropped {
        item: u64,
        result: u64,
        quantity: u64,
    },
    Crumbled {
        item: u64,
        quantity: u64,
    },
}

impl<'de> Deserialize<'de> for TransferEffect {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Fields {
            Taken {
                item: u64,
                result: u64,
                quantity: u64,
            },
            Dropped {
                item: u64,
                result: u64,
                quantity: u64,
            },
            Crumbled {
                item: u64,
                quantity: u64,
            },
        }

        Ok(match crate::storage::schema::named_map(d)? {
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

impl TransferEffect {
    fn operands(self) -> (u64, u64, u64, bool) {
        match self {
            Self::Taken {
                item,
                result,
                quantity,
            } => (item, result, quantity, true),
            Self::Dropped {
                item,
                result,
                quantity,
            } => (item, result, quantity, false),
            Self::Crumbled { item, quantity } => (item, item, quantity, true),
        }
    }
}

/// A single journal boundary holds all effects in request order. Multiple
/// sources may share a result when merged, but no source is handled twice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct TransferJournal(Vec<TransferEffect>);

impl TransferJournal {
    pub(crate) fn new(rows: Vec<TransferEffect>) -> Option<Self> {
        if !(2..=MAX_ROWS).contains(&rows.len()) {
            return None;
        }
        let direction = rows[0].operands().3;
        let mut sources = BTreeSet::new();
        rows.iter()
            .all(|row| {
                let (item, result, quantity, taking) = row.operands();
                item != 0
                    && result != 0
                    && quantity != 0
                    && taking == direction
                    && sources.insert(item)
            })
            .then_some(Self(rows))
    }

    pub fn effects(&self) -> &[TransferEffect] {
        &self.0
    }
}

impl<'de> Deserialize<'de> for TransferJournal {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::new(bounded_rows(d)?)
            .ok_or_else(|| serde::de::Error::custom("invalid transfer effects"))
    }
}

fn bounded_rows<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    struct Rows<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Rows<T> {
        type Value = Vec<T>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "at most {MAX_ROWS} ordered transfer rows")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> Result<Self::Value, A::Error> {
            use serde::de::Error;
            if seq.size_hint().is_some_and(|hint| hint > MAX_ROWS) {
                return Err(A::Error::custom("too many transfer rows"));
            }
            let mut rows = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(MAX_ROWS));
            while rows.len() < MAX_ROWS {
                let Some(row) = seq.next_element()? else {
                    return Ok(rows);
                };
                rows.push(row);
            }
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(A::Error::custom("too many transfer rows"));
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Rows(std::marker::PhantomData))
}

#[cfg(test)]
mod tests {
    use crate::journal::Event;
    use serde_json::json;
    use tor_simulation::{ActionOutcome, ActorId, ItemId, OutcomeKind};

    #[test]
    fn one_action_event_keeps_all_committed_rows_including_merge_and_crumble() {
        let outcome = ActionOutcome {
            actor: ActorId(1),
            at_tick: 100,
            kind: OutcomeKind::Taken {
                item: ItemId(7),
                result: ItemId(7),
                quantity: 5,
            },
            additional_transfers: vec![
                OutcomeKind::Crumbled {
                    item: ItemId(8),
                    quantity: 1,
                },
                OutcomeKind::Taken {
                    item: ItemId(9),
                    result: ItemId(7),
                    quantity: 2,
                },
            ],
            next_actor: Some(ActorId(1)),
            next_tick: 150,
        };
        let event = crate::adapt::action_event(outcome.clone()).unwrap();
        let expected = json!({"type":"batch_transferred","effects":[
            {"kind":"taken","item":7,"result":7,"quantity":5},
            {"kind":"crumbled","item":8,"quantity":1},
            {"kind":"taken","item":9,"result":7,"quantity":2}
        ]});
        assert_eq!(serde_json::to_value(&event).unwrap(), expected);
        assert_eq!(serde_json::from_value::<Event>(expected).unwrap(), event);

        let single = ActionOutcome {
            additional_transfers: vec![],
            ..outcome.clone()
        };
        assert_eq!(
            crate::adapt::action_event(single),
            Some(Event::Taken {
                item: 7,
                result: 7,
                quantity: 5
            })
        );
        let malformed = ActionOutcome {
            additional_transfers: vec![OutcomeKind::Waited],
            ..outcome
        };
        assert_eq!(crate::adapt::action_event(malformed), None);
    }

    #[test]
    fn stored_batch_requires_named_nonempty_distinct_consistent_bounded_effects() {
        let take = |item| json!({"kind":"taken","item":item,"result":1,"quantity":1});
        let first = take(1);
        let second = take(2);
        let decode = |rows| {
            let json = json!({"type":"batch_transferred","effects":rows});
            serde_json::from_str::<Event>(&json.to_string())
        };
        assert!(decode(json!([first, second])).is_ok());
        let at_limit = (1..=64).map(take).collect::<Vec<_>>();
        assert!(decode(json!(at_limit)).is_ok());
        for invalid in [
            json!([]),
            json!([first]),
            json!([first, first]),
            json!([first, ["taken", 2, 1, 1]]),
            json!([first, {"kind":"taken","item":2,"result":1,"quantity":0}]),
            json!([first, {"kind":"taken","item":2,"result":0,"quantity":1}]),
            json!([first, {"kind":"dropped","item":2,"result":1,"quantity":1}]),
            json!((1..=65).map(take).collect::<Vec<_>>()),
        ] {
            assert!(decode(invalid.clone()).is_err(), "accepted {invalid}");
        }
    }
}

/// Persist admitted operands independently of the simulation checkpoint and wire.
pub(crate) mod saved_batch {
    use serde::{Deserialize, Serialize};
    use tor_simulation::{ActorId, ItemId, TransferBatch, TransferOperand, TransferTarget};

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Target {
        Item(u64),
        ApparentObject(u64),
    }

    #[derive(Serialize)]
    struct Row {
        target: Target,
        quantity: Option<u64>,
    }

    impl<'de> Deserialize<'de> for Row {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Fields {
                target: Target,
                #[serde(deserialize_with = "super::required_option")]
                quantity: Option<u64>,
            }
            let Fields { target, quantity } = crate::storage::schema::named_map(d)?;
            Ok(Self { target, quantity })
        }
    }

    pub(crate) fn serialize<S: serde::Serializer>(
        value: &TransferBatch,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Fields {
            taking: bool,
            rows: Vec<Row>,
            #[serde(skip_serializing_if = "Option::is_none")]
            projectile_recovery_rows: Option<std::num::NonZeroU64>,
        }
        Fields {
            taking: value.taking(),
            projectile_recovery_rows: value.projectile_recovery_rows(),
            rows: value
                .rows()
                .iter()
                .map(|row| Row {
                    target: match row.target {
                        TransferTarget::Item(item) => Target::Item(item.0),
                        TransferTarget::ApparentObject(actor) => Target::ApparentObject(actor.0),
                    },
                    quantity: row.quantity,
                })
                .collect(),
        }
        .serialize(s)
    }

    pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<TransferBatch, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            taking: bool,
            #[serde(deserialize_with = "super::bounded_rows")]
            rows: Vec<Row>,
            projectile_recovery_rows: Option<std::num::NonZeroU64>,
        }
        let Fields {
            taking,
            rows,
            projectile_recovery_rows,
        } = crate::storage::schema::named_map(d)?;
        TransferBatch::new(
            taking,
            rows.into_iter()
                .map(|row| TransferOperand {
                    target: match row.target {
                        Target::Item(item) => TransferTarget::Item(ItemId(item)),
                        Target::ApparentObject(actor) => {
                            TransferTarget::ApparentObject(ActorId(actor))
                        }
                    },
                    quantity: row.quantity,
                })
                .collect(),
        )
        .and_then(|batch| batch.with_projectile_recovery_rows(projectile_recovery_rows))
        .ok_or_else(|| serde::de::Error::custom("invalid saved transfer operands"))
    }
}

fn required_option<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

#[cfg(test)]
mod projectile_recovery_tests {
    use serde::{Deserialize, Serialize};
    use std::num::NonZeroU64;
    use tor_simulation::{ItemId, TransferBatch, TransferOperand, TransferTarget};

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct Saved(#[serde(with = "super::saved_batch")] TransferBatch);

    #[test]
    fn saved_batch_preserves_private_projectile_recovery_constraint() {
        let row = TransferOperand {
            target: TransferTarget::Item(ItemId(9)),
            quantity: Some(1),
        };
        let ordinary = TransferBatch::new(true, vec![row]).unwrap();
        let legacy = serde_json::to_value(Saved(ordinary.clone())).unwrap();
        assert!(legacy.get("projectile_recovery_rows").is_none());
        let guarded = Saved(
            ordinary
                .with_projectile_recovery_rows(NonZeroU64::new(1))
                .unwrap(),
        );
        let mut value = serde_json::to_value(&guarded).unwrap();
        assert_eq!(value["projectile_recovery_rows"], 1);
        assert_eq!(
            serde_json::from_value::<Saved>(value.clone()).unwrap(),
            guarded
        );
        value["projectile_recovery_rows"] = serde_json::json!(2);
        assert!(serde_json::from_value::<Saved>(value).is_err());
    }
}
