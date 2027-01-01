//! Simulation perceptions and committed feedback as wire facts.
use tor_protocol as p;
use tor_simulation as s;

use s::perceived as sp;

/// `read_items` admits the private facts about an identified item, which
/// only the character's own player may read. A fact that no client could show
/// is dropped.
pub(crate) fn perceived(value: &sp::Perceived, read_items: bool) -> Option<p::Perceived> {
    let fact = match value {
        sp::Perceived::Heard { sound, way } => p::Perceived::Heard {
            sound: noise(*sound),
            way: sound_way(*way),
        },
        sp::Perceived::MagicSound {
            sound,
            nearby,
            distorted,
        } => p::Perceived::MagicSound {
            sound: match sound {
                sp::MagicVoice::Laughter => p::MagicVoice::Laughter,
                sp::MagicVoice::Wail => p::MagicVoice::Wail,
            },
            nearby: *nearby,
            distorted: *distorted,
        },
        sp::Perceived::Reading { effect, distorted } => p::Perceived::Reading {
            effect: reading(*effect),
            distorted: *distorted,
        },
        sp::Perceived::HandsCharged { seen, distorted } => p::Perceived::HandsCharged {
            seen: *seen,
            distorted: *distorted,
        },
        sp::Perceived::Creature { name, reaction } => p::Perceived::Creature {
            name: name.clone(),
            reaction: match reaction {
                sp::CreatureReaction::Appeared => p::CreatureReaction::Appeared,
                sp::CreatureReaction::Stopped => p::CreatureReaction::Stopped,
                sp::CreatureReaction::Confused => p::CreatureReaction::Confused,
                sp::CreatureReaction::Fled => p::CreatureReaction::Fled,
            },
        },
        sp::Perceived::Recognized { name } => p::Perceived::Recognized { name: name.clone() },
        sp::Perceived::Identified {
            before,
            name,
            knowledge,
            charges,
            unprotected,
        } => {
            let mut item =
                p::OutcomeName::physical(name.clone(), super::item_knowledge(*knowledge), *charges);
            if !read_items {
                item.clear_private_facts();
            }
            p::Perceived::Identified {
                before: before.clone(),
                item,
                unprotected: *unprotected && read_items,
            }
        }
        sp::Perceived::NothingHappened => p::Perceived::NothingHappened {},
        sp::Perceived::StrengthReturned => p::Perceived::StrengthReturned {},
        sp::Perceived::SightReturned => p::Perceived::SightReturned {},
        sp::Perceived::WokeUp => p::Perceived::WokeUp {},
        sp::Perceived::SlidOffCreature => p::Perceived::SlidOffCreature {},
        sp::Perceived::RoomLit => p::Perceived::RoomLit {},
        sp::Perceived::FigureChanged => p::Perceived::FigureChanged {},
        sp::Perceived::Bitten { by } => p::Perceived::Bitten { by: by.clone() },
        sp::Perceived::Resisted => p::Perceived::Resisted {},
        sp::Perceived::Weakened => p::Perceived::Weakened {},
        sp::Perceived::ArmorCorroded { name } => p::Perceived::ArmorCorroded { name: name.clone() },
        sp::Perceived::StepBlocked { by } => p::Perceived::StepBlocked {
            by: match by {
                sp::StepObstacle::Wall => p::StepObstacle::Wall,
                sp::StepObstacle::ClosedDoor => p::StepObstacle::ClosedDoor,
            },
        },
        sp::Perceived::BearTrap { result } => p::Perceived::BearTrap {
            result: match result {
                sp::BearTrapStruggle::Free => p::BearTrapStruggle::Free,
                sp::BearTrapStruggle::HeldByAnother => p::BearTrapStruggle::HeldByAnother,
                sp::BearTrapStruggle::Held => p::BearTrapStruggle::Held,
            },
        },
        sp::Perceived::TrapdoorOpened {
            beneath,
            seen,
            distorted,
        } => p::Perceived::TrapdoorOpened {
            beneath: *beneath,
            seen: *seen,
            distorted: *distorted,
        },
        sp::Perceived::FellThroughTrapdoor { seen, distorted } => {
            p::Perceived::FellThroughTrapdoor {
                seen: *seen,
                distorted: *distorted,
            }
        }
        sp::Perceived::SomeoneFell => p::Perceived::SomeoneFell {},
        sp::Perceived::Teleported { seen, distorted } => p::Perceived::Teleported {
            seen: *seen,
            distorted: *distorted,
        },
    };
    fact.valid().then_some(fact)
}

fn noise(value: sp::HeardNoise) -> p::HeardNoise {
    match value {
        sp::HeardNoise::Footsteps => p::HeardNoise::Footsteps,
        sp::HeardNoise::Fighting => p::HeardNoise::Fighting,
        sp::HeardNoise::DoorOpening => p::HeardNoise::DoorOpening,
        sp::HeardNoise::DoorClosing => p::HeardNoise::DoorClosing,
        sp::HeardNoise::Cry => p::HeardNoise::Cry,
        sp::HeardNoise::Ability => p::HeardNoise::Ability,
        sp::HeardNoise::Crumbling => p::HeardNoise::Crumbling,
    }
}

fn sound_way(value: sp::SoundWay) -> p::SoundWay {
    match value {
        sp::SoundWay::North => p::SoundWay::North,
        sp::SoundWay::NorthEast => p::SoundWay::NorthEast,
        sp::SoundWay::East => p::SoundWay::East,
        sp::SoundWay::SouthEast => p::SoundWay::SouthEast,
        sp::SoundWay::South => p::SoundWay::South,
        sp::SoundWay::SouthWest => p::SoundWay::SouthWest,
        sp::SoundWay::West => p::SoundWay::West,
        sp::SoundWay::NorthWest => p::SoundWay::NorthWest,
        sp::SoundWay::Above => p::SoundWay::Above,
        sp::SoundWay::Below => p::SoundWay::Below,
        sp::SoundWay::Nearby => p::SoundWay::Nearby,
    }
}

fn reading(value: sp::ReadingEffect) -> p::ReadingEffect {
    match value {
        sp::ReadingEffect::WeaponGlowed => p::ReadingEffect::WeaponGlowed,
        sp::ReadingEffect::ArmorGlowed => p::ReadingEffect::ArmorGlowed,
        sp::ReadingEffect::ArmorSheen => p::ReadingEffect::ArmorSheen,
        sp::ReadingEffect::WeightLifted => p::ReadingEffect::WeightLifted,
        sp::ReadingEffect::Drowsy => p::ReadingEffect::Drowsy,
        sp::ReadingEffect::GroundShifted => p::ReadingEffect::GroundShifted,
        sp::ReadingEffect::LevelMapped => p::ReadingEffect::LevelMapped,
        sp::ReadingEffect::NothingMapped => p::ReadingEffect::NothingMapped,
        sp::ReadingEffect::FoodSensed => p::ReadingEffect::FoodSensed,
        sp::ReadingEffect::Unease => p::ReadingEffect::Unease,
    }
}

/// Why an action could not complete. A target's name that no client could
/// show is left out.
pub(crate) fn interruption(
    reason: &s::scripting::ActionInterruptionReason,
) -> p::ActionInterruption {
    use s::scripting::ActionInterruptionReason::*;
    match reason {
        DoorAlreadyOpen => p::ActionInterruption::DoorAlreadyOpen {},
        DoorAlreadyClosed => p::ActionInterruption::DoorAlreadyClosed {},
        MeleeOutOfReach { target_name } => {
            let named = p::ActionInterruption::MeleeOutOfReach {
                target: target_name.clone(),
            };
            if named.valid() {
                named
            } else {
                p::ActionInterruption::MeleeOutOfReach { target: None }
            }
        }
        MutualSightUnavailable => p::ActionInterruption::MutualSightUnavailable {},
    }
}

/// The committed feedback a player's own history row keeps.
pub(crate) fn recorded_feedback(
    feedback: &s::scripting::CommittedActionFeedback,
) -> p::HistoryFact {
    use s::scripting::CommittedActionFeedback::*;
    match feedback {
        StrikeUnavailable { strike, reason, .. } => p::HistoryFact::StrikeUnavailable {
            strike: *strike,
            reason: reason.map(super::strike_unavailable_reason),
        },
        Interrupted { reason, .. } => p::HistoryFact::ActionInterrupted {
            reason: interruption(reason),
        },
    }
}

/// The item a player's own action named, in the terms it knew at the time.
pub(crate) fn recorded_item(
    event: &p::Event,
    kind: crate::engine::ItemPresentationKind,
    label: &p::OutcomeName,
) -> Option<p::HistoryFact> {
    use crate::engine::ItemPresentationKind;
    let item = label.clone();
    let fact = match (kind, event) {
        (ItemPresentationKind::Operand, p::Event::ItemStarted { action }) => {
            p::HistoryFact::ItemStarted {
                work: p::ItemWorkKind::from_action(action)?.0,
                item,
            }
        }
        (ItemPresentationKind::Operand, p::Event::Taken { quantity, .. }) => {
            p::HistoryFact::ItemTaken {
                item,
                quantity: *quantity,
            }
        }
        (ItemPresentationKind::Operand, p::Event::Dropped { quantity, .. }) => {
            p::HistoryFact::ItemDropped {
                item,
                quantity: *quantity,
            }
        }
        (ItemPresentationKind::Landing { quantity }, p::Event::Moved { direction }) => {
            p::HistoryFact::ItemFound {
                direction: *direction,
                item,
                quantity,
            }
        }
        _ => return None,
    };
    fact.valid().then_some(fact)
}
