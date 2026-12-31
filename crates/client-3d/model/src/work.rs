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
    },
    Dropped(ItemTarget),
}
pub fn work_cues(facts: &OutcomeFacts) -> Vec<WorkCue> {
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
            Event::Taken { item, result, .. } => cues.push(Took {
                item: *item,
                result: *result,
            }),
            Event::Dropped { item, .. } => cues.push(Dropped(*item)),
            Event::BatchTransferred { effects } => {
                for effect in effects.rows() {
                    match effect {
                        ItemTransferEffect::Taken { item, result, .. } => cues.push(Took {
                            item: *item,
                            result: *result,
                        }),
                        ItemTransferEffect::Dropped { item, .. } => cues.push(Dropped(*item)),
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
            work_cues(&facts),
            vec![
                WorkCue::Took { item, result },
                WorkCue::Handling(ItemWorkKind::Drink, result),
                WorkCue::Ability {
                    target,
                    basic: false
                }
            ]
        );
    }
}
