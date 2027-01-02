//! What an actor perceives of a built-in event, as a fact rather than a
//! sentence. Each kind says only what the actor's senses told it, never the
//! cause or effect behind it; clients choose the words. Scenario authors'
//! own text is a script message instead. See
//! `docs/architecture/clients.md#narration-and-stream-recovery`.
use serde::{Deserialize, Serialize};

use crate::scripting::MAX_TEXT_BYTES;
use crate::{ActorId, Game, ItemKnowledge};

/// Most facts one actor keeps from a transaction, so that all of them fit on
/// its history row.
pub const MAX_PERCEIVED: usize = 16;

/// A fact the attachments of `actor` receive.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerceivedBy {
    pub tick: u64,
    pub actor: ActorId,
    pub perceived: Perceived,
}

/// `distorted` marks what a hallucinating actor perceived, and `seen` tells
/// what it saw from what it could only feel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Perceived {
    /// A sound from out of sight, and the way it came in the actor's frame.
    Heard {
        sound: HeardNoise,
        way: SoundWay,
    },
    /// The voice of a scroll the actor read. `nearby` when an unallied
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
    /// The actor's hands took a charge.
    HandsCharged {
        seen: bool,
        distorted: bool,
    },
    /// What a creature in sight visibly did, under its apparent name.
    Creature {
        name: String,
        reaction: CreatureReaction,
    },
    /// The actor learned a kind of item by its use.
    Recognized {
        name: String,
    },
    /// The actor identified an item it had called `before`. Only a
    /// character's own player may read `knowledge`, `charges` and
    /// `unprotected` (newly known to have no rust protection).
    Identified {
        before: String,
        name: String,
        knowledge: ItemKnowledge,
        charges: Option<u16>,
        unprotected: bool,
    },
    /// Item use had no effect the actor could notice.
    NothingHappened,
    StrengthReturned,
    SightReturned,
    WokeUp,
    /// The observer slid off the creature it landed on.
    SlidOffCreature,
    RoomLit,
    /// A figure changed shape in plain sight.
    FigureChanged,
    /// Teeth, and whose they were when the actor could tell.
    Bitten {
        by: Option<String>,
    },
    /// The actor withstood part of an attack.
    Resisted,
    Weakened,
    /// Worn armor corroded; named when its wearer saw which.
    ArmorCorroded {
        name: Option<String>,
    },
    /// What stopped a step.
    StepBlocked {
        by: StepObstacle,
    },
    BearTrap {
        result: BearTrapStruggle,
    },
    /// A trapdoor opened, `beneath` the actor or in its sight.
    TrapdoorOpened {
        beneath: bool,
        seen: bool,
        distorted: bool,
    },
    FellThroughTrapdoor {
        seen: bool,
        distorted: bool,
    },
    SomeoneFell,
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
    /// Free of one trap, but another still holds the actor.
    HeldByAnother,
    Held,
}

/// Whether a client can show `name`.
pub(crate) fn presentable(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= MAX_TEXT_BYTES && !name.chars().any(char::is_control)
}

impl Perceived {
    fn presentable(&self) -> bool {
        match self {
            Self::Creature { name, .. } | Self::Recognized { name } => presentable(name),
            Self::Identified { before, name, .. } => presentable(before) && presentable(name),
            Self::Bitten { by: name } | Self::ArmorCorroded { name } => {
                name.as_deref().is_none_or(presentable)
            }
            _ => true,
        }
    }
}

impl Game {
    /// Tell `actor`'s attachments what it perceived, live and in its history.
    pub(crate) fn perceive(&mut self, actor: ActorId, perceived: Perceived) {
        let report = &mut self.script_report.perceived;
        if !perceived.presentable()
            || report.iter().filter(|fact| fact.actor == actor).count() >= MAX_PERCEIVED
        {
            return;
        }
        report.push(PerceivedBy {
            tick: self.tick,
            actor,
            perceived,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_no_client_could_show_is_never_told() {
        for name in ["", "  ", "bad\nname", &"n".repeat(MAX_TEXT_BYTES + 1)] {
            let creature = Perceived::Creature {
                name: name.into(),
                reaction: CreatureReaction::Fled,
            };
            assert!(!creature.presentable(), "{name:?}");
            let by = Some(name.to_owned());
            assert!(!Perceived::Bitten { by }.presentable(), "{name:?}");
        }
        assert!(Perceived::Bitten { by: None }.presentable());
        let name = "n".repeat(MAX_TEXT_BYTES);
        assert!(Perceived::Recognized { name }.presentable());
    }
}
