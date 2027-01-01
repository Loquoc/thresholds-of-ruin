//! Small, typed presentation cues already disclosed for the observer.
//! A renderer can play them after folding updates, including on a spectator.
//! They never grant permission to refer to a target or use an item.
use tor_protocol::{
    ActorTarget, DoorTarget, Event, ItemTarget, ItemTransferEffect, ItemWorkKind, OutcomeFact,
    OutcomeFacts,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkCue {
    Ability {
        target: ActorTarget,
        basic: bool,
    },
    Handling(ItemWorkKind, ItemTarget),
    Door(DoorTarget),
    Took {
        item: ItemTarget,
        result: ItemTarget,
        quantity: u64,
        /// Sequence of the committed outcome, not the retained picture.
        sequence: u64,
    },
    Dropped {
        item: ItemTarget,
        result: ItemTarget,
        quantity: u64,
        sequence: u64,
    },
}
pub fn work_cues(facts: &OutcomeFacts, sequence: u64) -> Vec<WorkCue> {
    use WorkCue::*;
    let mut cues = Vec::new();
    for fact in &facts.facts {
        let OutcomeFact::OwnAction {
            event,
            basic_attack,
            ..
        } = fact
        else {
            continue;
        };
        match event {
            Event::AbilityStarted { target, .. } => cues.push(Ability {
                target: *target,
                basic: *basic_attack,
            }),
            Event::ItemStarted { action } => {
                if let Some((work, item)) = ItemWorkKind::from_action(action) {
                    cues.push(Handling(work, item));
                }
            }
            Event::DoorChanged { door, .. } => cues.push(Door(*door)),
            Event::Taken {
                item,
                result,
                quantity,
            } => cues.push(Took {
                item: *item,
                result: *result,
                quantity: *quantity,
                sequence,
            }),
            Event::Dropped {
                item,
                result,
                quantity,
            } => cues.push(Dropped {
                item: *item,
                result: *result,
                quantity: *quantity,
                sequence,
            }),
            Event::BatchTransferred { effects } => {
                for effect in effects.rows() {
                    match effect {
                        ItemTransferEffect::Taken {
                            item,
                            result,
                            quantity,
                        } => cues.push(Took {
                            item: *item,
                            result: *result,
                            quantity: *quantity,
                            sequence,
                        }),
                        ItemTransferEffect::Dropped {
                            item,
                            result,
                            quantity,
                        } => cues.push(Dropped {
                            item: *item,
                            result: *result,
                            quantity: *quantity,
                            sequence,
                        }),
                        ItemTransferEffect::Crumbled { .. } => {}
                    }
                }
            }
            _ => {}
        }
    }
    cues
}
#[cfg(test)]
mod tests {
    use super::*;
    use tor_protocol::{Action, ContentRef};

    #[test]
    fn confirmed_work_retains_the_original_pickup_when_a_stack_merges() {
        let item = ItemTarget::from_digest([4; 32]);
        let result = ItemTarget::from_digest([5; 32]);
        let target = ActorTarget::from_digest([7; 32]);
        let action = |event| OutcomeFact::OwnAction {
            event,
            name: None,
            basic_attack: false,
            underfoot: None,
        };
        let facts = OutcomeFacts {
            self_target: ActorTarget::from_digest([1; 32]),
            actor_names: Vec::new(),
            status: None,
            facts: vec![
                action(Event::Taken {
                    item,
                    result,
                    quantity: 1,
                }),
                action(Event::Waited),
                action(Event::ItemStarted {
                    action: Action::Drink { item: result },
                }),
                action(Event::AbilityStarted {
                    ability: ContentRef {
                        id: "lance".into(),
                        name: "Lance".into(),
                    },
                    target,
                }),
            ],
        };
        assert_eq!(
            work_cues(&facts, 17),
            vec![
                WorkCue::Took {
                    item,
                    result,
                    quantity: 1,
                    sequence: 17
                },
                WorkCue::Handling(ItemWorkKind::Drink, result),
                WorkCue::Ability {
                    target,
                    basic: false
                }
            ]
        );
    }
    #[test]
    fn batch_transfer_cues_preserve_sequence_source_result_and_quantity() {
        use tor_protocol::ItemTransferEffects;
        let a = ItemTarget::from_digest([1; 32]);
        let b = ItemTarget::from_digest([2; 32]);
        let c = ItemTarget::from_digest([3; 32]);
        let take = ItemTransferEffects::new(vec![
            ItemTransferEffect::Taken {
                item: a,
                result: c,
                quantity: 2,
            },
            ItemTransferEffect::Taken {
                item: b,
                result: c,
                quantity: 5,
            },
        ])
        .unwrap();
        let action = |event| OutcomeFact::OwnAction {
            event,
            name: None,
            basic_attack: false,
            underfoot: None,
        };
        let facts = OutcomeFacts {
            self_target: ActorTarget::from_digest([1; 32]),
            actor_names: Vec::new(),
            status: None,
            facts: vec![
                action(Event::BatchTransferred { effects: take }),
                action(Event::Dropped {
                    item: c,
                    result: a,
                    quantity: 3,
                }),
            ],
        };
        assert_eq!(
            work_cues(&facts, 42),
            [
                WorkCue::Took {
                    item: a,
                    result: c,
                    quantity: 2,
                    sequence: 42
                },
                WorkCue::Took {
                    item: b,
                    result: c,
                    quantity: 5,
                    sequence: 42
                },
                WorkCue::Dropped {
                    item: c,
                    result: a,
                    quantity: 3,
                    sequence: 42
                },
            ]
        );
    }

    #[test]
    fn crumbled_items_never_become_carried_pickup_props() {
        use tor_protocol::ItemTransferEffects;
        let crumble = ItemTarget::from_digest([1; 32]);
        let take = ItemTarget::from_digest([2; 32]);
        let result = ItemTarget::from_digest([3; 32]);
        let action = |event| OutcomeFact::OwnAction {
            event,
            name: None,
            basic_attack: false,
            underfoot: None,
        };
        let mut facts = OutcomeFacts {
            self_target: ActorTarget::from_digest([4; 32]),
            actor_names: Vec::new(),
            status: None,
            facts: vec![action(Event::Crumbled {
                item: crumble,
                quantity: 1,
            })],
        };
        assert!(work_cues(&facts, 40).is_empty());
        facts.facts = vec![action(Event::BatchTransferred {
            effects: ItemTransferEffects::new(vec![
                ItemTransferEffect::Taken {
                    item: take,
                    result,
                    quantity: 2,
                },
                ItemTransferEffect::Crumbled {
                    item: crumble,
                    quantity: 1,
                },
            ])
            .unwrap(),
        })];
        assert_eq!(
            work_cues(&facts, 41),
            [WorkCue::Took {
                item: take,
                result,
                quantity: 2,
                sequence: 41,
            }]
        );
    }
}
