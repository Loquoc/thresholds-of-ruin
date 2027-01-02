//! What the observer perceived of a built-in event, and what a history entry
//! recorded for its actor. These are facts, never sentences: each client
//! chooses its own words, pictures or sounds. Text that a scenario's author
//! wrote is a [`UserMessage`](crate::OutcomeFact::UserMessage) instead.
//!
//! Kinds without fields are written `Kind {}`, because only then does the
//! decoder reject fields they don't have.
use serde::{Deserialize, Serialize};

use crate::{
    Direction, ItemWorkKind, OutcomeName, StrikeUnavailableReason, TravelObstruction,
    MAX_USER_MESSAGE_SEGMENT_BYTES,
};

/// One perception. `distorted` marks what a hallucinating observer perceived,
/// and `seen` tells what it saw from what it could only feel. No kind names a
/// cause, effect or creature the observer could not tell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Perceived {
    /// A sound from out of sight, and the way it came in the observer's frame.
    Heard {
        sound: HeardNoise,
        way: SoundWay,
    },
    /// The voice of a scroll the observer read; `nearby` when an unallied
    /// creature is in range of it.
    MagicSound {
        sound: MagicVoice,
        nearby: bool,
        distorted: bool,
    },
    /// A scroll's felt or seen effect on its reader.
    Reading {
        effect: ReadingEffect,
        distorted: bool,
    },
    /// The observer's hands took a charge.
    HandsCharged {
        seen: bool,
        distorted: bool,
    },
    /// What a creature in sight visibly did, under its apparent name.
    Creature {
        name: String,
        reaction: CreatureReaction,
    },
    /// The observer learned a kind of item by its use.
    Recognized {
        name: String,
    },
    /// The observer identified an item it had called `before`. Spectators
    /// receive neither the item's private facts nor `unprotected`, which says
    /// it is newly known to have no rust protection.
    Identified {
        before: String,
        item: OutcomeName,
        unprotected: bool,
    },
    /// Item use had no effect the observer could notice.
    NothingHappened {},
    StrengthReturned {},
    SightReturned {},
    WokeUp {},
    /// The observer slid off the creature it landed on.
    SlidOffCreature {},
    RoomLit {},
    /// A figure changed shape in plain sight.
    FigureChanged {},
    /// Teeth, and whose they were when the observer could tell.
    Bitten {
        #[serde(deserialize_with = "crate::bounded::required_option")]
        by: Option<String>,
    },
    /// The observer withstood part of an attack.
    Resisted {},
    Weakened {},
    /// Worn armor corroded; named when its wearer saw which.
    ArmorCorroded {
        #[serde(deserialize_with = "crate::bounded::required_option")]
        name: Option<String>,
    },
    /// What stopped a step.
    StepBlocked {
        by: StepObstacle,
    },
    BearTrap {
        result: BearTrapStruggle,
    },
    /// A trapdoor opened, `beneath` the observer or in its sight.
    TrapdoorOpened {
        beneath: bool,
        seen: bool,
        distorted: bool,
    },
    FellThroughTrapdoor {
        seen: bool,
        distorted: bool,
    },
    SomeoneFell {},
    Teleported {
        seen: bool,
        distorted: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeardNoise {
    Footsteps,
    Fighting,
    DoorOpening,
    DoorClosing,
    Cry,
    Ability,
    Crumbling,
}

/// The way a sound came. `Nearby` when no one way led to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundWay {
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
    Above,
    Below,
    Nearby,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MagicVoice {
    Laughter,
    Wail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingEffect {
    WeaponGlowed,
    ArmorGlowed,
    ArmorSheen,
    WeightLifted,
    Drowsy,
    GroundShifted,
    LevelMapped,
    NothingMapped,
    FoodSensed,
    Unease,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreatureReaction {
    Appeared,
    Stopped,
    Confused,
    Fled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepObstacle {
    Wall,
    ClosedDoor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BearTrapStruggle {
    Free,
    /// Free of one trap, but another still holds the observer.
    HeldByAnother,
    Held,
}

/// Why the player's own admitted action could not complete.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActionInterruption {
    DoorAlreadyOpen {},
    DoorAlreadyClosed {},
    MeleeOutOfReach {
        /// The target's name at the time, when it was disclosed.
        #[serde(deserialize_with = "crate::bounded::required_option")]
        target: Option<String>,
    },
    MutualSightUnavailable {},
}

/// Why the server refused an admitted action outright.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionRefusal {
    PickupStackCapacity,
    TransferQuantityUnavailable,
    TransferItemUnavailable,
    Unfunded,
}

impl ActionRefusal {
    /// The explanation the live refusal gives; history repeats it.
    pub fn description(self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::PickupStackCapacity => {
                "The destination stack cannot hold the selected amount. Try a smaller amount."
                    .into()
            }
            Self::TransferQuantityUnavailable => {
                "A selected quantity is unavailable. Check the amounts and try again.".into()
            }
            Self::TransferItemUnavailable => {
                "A selected item is unavailable. Refresh the selection and try again.".into()
            }
            Self::Unfunded => crate::IntentionFailure::Unfunded.message().into(),
        }
    }
}

/// What a history entry recorded for its actor when it committed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum HistoryFact {
    Perceived {
        perceived: Perceived,
    },
    ActionInterrupted {
        reason: ActionInterruption,
    },
    StrikeUnavailable {
        strike: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<StrikeUnavailableReason>,
    },
    Refused {
        reason: ActionRefusal,
    },
    TravelStopped {
        obstruction: TravelObstruction,
    },
    /// Timed item work began on this item.
    ItemStarted {
        work: ItemWorkKind,
        item: OutcomeName,
    },
    ItemTaken {
        item: OutcomeName,
        #[serde(with = "crate::integers::unsigned")]
        quantity: u64,
    },
    ItemDropped {
        item: OutcomeName,
        #[serde(with = "crate::integers::unsigned")]
        quantity: u64,
    },
    /// A step that ended on these items.
    ItemFound {
        direction: Direction,
        item: OutcomeName,
        #[serde(with = "crate::integers::unsigned")]
        quantity: u64,
    },
}

/// Most facts one history entry records.
pub const MAX_HISTORY_FACTS: usize = 16;

fn valid_name(name: &str) -> bool {
    crate::creature::valid_label(name, MAX_USER_MESSAGE_SEGMENT_BYTES)
}
fn valid_item(item: &OutcomeName) -> bool {
    valid_name(item.bare_name())
}

impl Perceived {
    /// Whether every name can be shown.
    pub fn valid(&self) -> bool {
        match self {
            Self::Creature { name, .. } | Self::Recognized { name } => valid_name(name),
            Self::Identified { before, item, .. } => valid_name(before) && valid_item(item),
            Self::Bitten { by: name } | Self::ArmorCorroded { name } => {
                name.as_deref().is_none_or(valid_name)
            }
            _ => true,
        }
    }
}

impl ActionInterruption {
    /// Whether the target's name, if any, can be shown.
    pub fn valid(&self) -> bool {
        match self {
            Self::MeleeOutOfReach { target } => target.as_deref().is_none_or(valid_name),
            _ => true,
        }
    }
}

impl HistoryFact {
    /// Whether every name can be shown.
    pub fn valid(&self) -> bool {
        match self {
            Self::Perceived { perceived } => perceived.valid(),
            Self::ActionInterrupted { reason } => reason.valid(),
            Self::ItemStarted { item, .. }
            | Self::ItemTaken { item, .. }
            | Self::ItemDropped { item, .. }
            | Self::ItemFound { item, .. } => valid_item(item),
            _ => true,
        }
    }
}

pub(crate) fn read_history_facts<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<HistoryFact>, D::Error> {
    let facts = crate::bounded::bounded::<D, HistoryFact, MAX_HISTORY_FACTS>(d)?;
    if !facts.iter().all(HistoryFact::valid) {
        return Err(serde::de::Error::custom("invalid history fact"));
    }
    Ok(facts)
}
