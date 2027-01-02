//! The shared English for typed perceptions and history facts. A client that
//! wants other words, or pictures and sounds instead, reads the facts.
use tor_protocol::*;

use crate::direction_name;

fn name(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// One perception as a sentence to the character who had it.
pub fn text(perceived: &Perceived) -> String {
    let plain = match perceived {
        Perceived::Heard { sound, way } => {
            return format!("You hear {} {}.", heard(*sound), way_text(*way))
        }
        Perceived::MagicSound {
            sound,
            nearby,
            distorted,
        } => {
            let sound = match (sound, distorted) {
                (MagicVoice::Laughter, false) => "a burst of laughter",
                (MagicVoice::Wail, false) => "a drawn-out wail",
                (MagicVoice::Laughter, true) => "teapots cackling",
                (MagicVoice::Wail, true) => "a choir of tea kettles wailing",
            };
            let distance = if *nearby { "nearby" } else { "in the distance" };
            return format!("You hear {sound} {distance}.");
        }
        Perceived::Reading { effect, distorted } => reading(*effect, *distorted),
        Perceived::HandsCharged { seen, distorted } => match (seen, distorted) {
            (true, false) => "Your hands begin to glow red.",
            (true, true) => "Your hands glow a color you can't quite name.",
            (false, false) => "Your hands begin to tingle.",
            (false, true) => "Your hands tingle as if they were full of tiny bells.",
        },
        Perceived::Creature {
            name: creature,
            reaction,
        } => {
            let did = match reaction {
                CreatureReaction::Appeared => "appears",
                CreatureReaction::Stopped => "stops short",
                CreatureReaction::Confused => "reels in confusion",
                CreatureReaction::Fled => "recoils and flees",
            };
            return format!("The {} {did}.", name(creature));
        }
        Perceived::Recognized { name: item } => {
            return format!("You recognize the {}.", name(item))
        }
        Perceived::Identified {
            before,
            item,
            unprotected,
        } => return identified(before, item, *unprotected),
        Perceived::NothingHappened {} => "Nothing seems to happen.",
        Perceived::StrengthReturned {} => "You feel your strength return.",
        Perceived::SightReturned {} => "Your sight returns.",
        Perceived::WokeUp {} => "You wake up.",
        Perceived::SlidOffCreature {} => "You slide off the creature beneath you.",
        Perceived::RoomLit {} => "The room lights up.",
        Perceived::FigureChanged {} => "You see a figure change shape.",
        Perceived::Bitten { by: Some(biter) } => return format!("The {} bites you.", name(biter)),
        Perceived::Bitten { by: None } => "You feel a sharp bite.",
        Perceived::Resisted {} => "You resist an effect of the attack.",
        Perceived::Weakened {} => "You feel weaker.",
        Perceived::ArmorCorroded { name: Some(armor) } => {
            return format!("Your {} rusts.", name(armor))
        }
        Perceived::ArmorCorroded { name: None } => "Your armor deteriorates.",
        Perceived::StepBlocked { by } => match by {
            StepObstacle::Wall => "A wall blocks your step.",
            StepObstacle::ClosedDoor => "A closed door blocks your step.",
        },
        Perceived::BearTrap { result } => match result {
            BearTrapStruggle::Free => "You break free of the bear trap.",
            BearTrapStruggle::HeldByAnother => {
                "You break free of one bear trap, but another still holds you."
            }
            BearTrapStruggle::Held => "You struggle, but the bear trap still holds you.",
        },
        Perceived::TrapdoorOpened {
            beneath,
            seen,
            distorted,
        } => match (beneath, seen, distorted) {
            (true, false, _) => "The floor drops away beneath you.",
            (true, true, true) => "The floor seems to melt beneath you.",
            (true, true, false) => "A trapdoor opens beneath you.",
            (false, _, true) => "The floor seems to fold open.",
            (false, _, false) => "A trapdoor opens.",
        },
        Perceived::FellThroughTrapdoor { seen, distorted } => match (seen, distorted) {
            (true, false) => "You fall through the trapdoor.",
            (_, true) => "Your stomach lurches as you tumble downward.",
            (false, false) => "You feel yourself falling.",
        },
        Perceived::SomeoneFell {} => "You see someone fall.",
        Perceived::Teleported { seen, distorted } => match (seen, distorted) {
            (false, _) => "You feel a sudden jolt as you're whisked away.",
            (true, true) => "The world seems to blink, and you're somewhere else.",
            (true, false) => "You suddenly find yourself somewhere else.",
        },
    };
    plain.to_owned()
}

fn heard(sound: HeardNoise) -> &'static str {
    match sound {
        HeardNoise::Footsteps => "footsteps",
        HeardNoise::Fighting => "fighting",
        HeardNoise::DoorOpening => "a door open",
        HeardNoise::DoorClosing => "a door close",
        HeardNoise::Cry => "a cry",
        HeardNoise::Ability => "a strange noise",
        HeardNoise::Crumbling => "something crumble",
    }
}

fn way_text(way: SoundWay) -> &'static str {
    match way {
        SoundWay::North => "to the north",
        SoundWay::NorthEast => "to the northeast",
        SoundWay::East => "to the east",
        SoundWay::SouthEast => "to the southeast",
        SoundWay::South => "to the south",
        SoundWay::SouthWest => "to the southwest",
        SoundWay::West => "to the west",
        SoundWay::NorthWest => "to the northwest",
        SoundWay::Above => "above",
        SoundWay::Below => "below",
        SoundWay::Nearby => "nearby",
    }
}

fn reading(effect: ReadingEffect, distorted: bool) -> &'static str {
    let (plain, strange) = match effect {
        ReadingEffect::WeaponGlowed => (
            "A brief glow runs along your weapon.",
            "Your weapon flashes a checkerboard of colors.",
        ),
        ReadingEffect::ArmorGlowed => (
            "Your armor glows for a moment.",
            "Your armor ripples with impossible stripes.",
        ),
        ReadingEffect::ArmorSheen => (
            "A faint sheen settles over your armor.",
            "Your armor shimmers like a soap bubble.",
        ),
        ReadingEffect::WeightLifted => (
            "You feel a weight lift.",
            "It feels as if a tiny knot untied itself.",
        ),
        ReadingEffect::Drowsy => (
            "A wave of drowsiness overtakes you.",
            "It feels as if your thoughts are sinking into a pillow.",
        ),
        ReadingEffect::GroundShifted => (
            "You feel a sudden shift beneath your feet.",
            "It feels as if the floor skipped a beat.",
        ),
        ReadingEffect::NothingMapped => (
            "The scroll reveals no new terrain.",
            "A familiar maze goes around in your head.",
        ),
        ReadingEffect::LevelMapped => (
            "You sense the layout of the level.",
            "A maze clicks into place in your head.",
        ),
        ReadingEffect::FoodSensed => (
            "You sense where food lies.",
            "An imaginary dinner bell points the way to food.",
        ),
        ReadingEffect::Unease => (
            "You feel a sudden jolt of unease.",
            "You feel an itch of unease crawl up your spine.",
        ),
    };
    if distorted {
        strange
    } else {
        plain
    }
}

fn identified(before: &str, item: &OutcomeName, unprotected: bool) -> String {
    let before = name(before);
    let mut now = name(&disclosed_item_name(
        item.bare_name(),
        item.knowledge.unwrap_or_default(),
        item.last_known_charges,
    ));
    if unprotected {
        now.push_str(" (not rust protected)");
    }
    if before == now {
        format!("You identify the {now}.")
    } else {
        format!("You identify the {before}: {now}.")
    }
}

/// Why the player's own action could not complete.
pub fn interruption_text(reason: &ActionInterruption) -> String {
    match reason {
        ActionInterruption::DoorAlreadyOpen {} => "The door is already open.",
        ActionInterruption::DoorAlreadyClosed {} => "The door is already closed.",
        ActionInterruption::MeleeOutOfReach {
            target: Some(target),
        } => return format!("The {} is out of reach before you strike.", name(target)),
        ActionInterruption::MeleeOutOfReach { target: None } => {
            "Your target is out of reach before you strike."
        }
        ActionInterruption::MutualSightUnavailable {} => {
            "The ability couldn't complete: you and your target need to see each other from within range."
        }
    }
    .to_owned()
}

fn quantity_text(item: &OutcomeName, quantity: u64) -> String {
    let label = name(&disclosed_item_name(
        item.bare_name(),
        item.knowledge.unwrap_or_default(),
        None,
    ));
    let object = if quantity == 1 {
        format!("the {label}")
    } else {
        format!("{quantity} x {label}")
    };
    annotate_last_known_charges(object, item.last_known_charges)
}

/// One fact a history entry recorded, as a sentence.
pub fn history_fact_text(fact: &HistoryFact) -> String {
    match fact {
        HistoryFact::Perceived { perceived } => text(perceived),
        HistoryFact::ActionInterrupted { reason } => interruption_text(reason),
        HistoryFact::StrikeUnavailable { strike, reason } => {
            describe_unavailable_strike("You", *strike, *reason)
        }
        HistoryFact::Refused { reason } => reason.description().into_owned(),
        HistoryFact::TravelStopped { obstruction } => {
            format!("Travel stopped: {}.", obstruction.description())
        }
        HistoryFact::ItemStarted { work, item } => work.begin_line(&name(&item.item_label())),
        HistoryFact::ItemTaken { item, quantity } => {
            format!("You pick up {}.", quantity_text(item, *quantity))
        }
        HistoryFact::ItemDropped { item, quantity } => {
            format!("You drop {}.", quantity_text(item, *quantity))
        }
        HistoryFact::ItemFound {
            direction,
            item,
            quantity,
        } => format!(
            "You move {}. You notice {}.",
            direction_name(*direction),
            quantity_text(item, *quantity)
        ),
    }
}

#[cfg(test)]
#[path = "perceived_tests.rs"]
mod tests;
