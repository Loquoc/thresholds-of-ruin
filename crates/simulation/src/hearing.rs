//! What a character is told it hears: the kind of sound and the way it
//! came, never who made it or how far off it was. See
//! `docs/reference/ai.md#what-characters-hear`.
use tor_world::{Direction, Location, SoundField};

use crate::awareness::LocationAlert;
use crate::behavior::RECENT_STRIKE_TICKS;
use crate::perceived::{HeardNoise, Perceived, SoundWay};
use crate::{ActorId, Game, GameError};

/// How long footsteps or fighting must stay unheard before a character is
/// told of them again.
pub(crate) const QUIET_TICKS: u64 = 1000;

/// A sound a character may be told of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Noise {
    /// Steps out of this cell.
    Footsteps {
        from: Location,
    },
    /// Blows. `fresh` when neither party remembers being struck lately.
    Fighting {
        fresh: bool,
    },
    Door {
        open: bool,
    },
    /// A creature's alarm.
    Cry,
    /// An ability with an authored sound.
    Ability,
    /// An item turning to dust.
    Crumbling,
}

impl Noise {
    fn heard(self) -> HeardNoise {
        match self {
            Self::Footsteps { .. } => HeardNoise::Footsteps,
            Self::Fighting { .. } => HeardNoise::Fighting,
            Self::Door { open: true } => HeardNoise::DoorOpening,
            Self::Door { open: false } => HeardNoise::DoorClosing,
            Self::Cry => HeardNoise::Cry,
            Self::Ability => HeardNoise::Ability,
            Self::Crumbling => HeardNoise::Crumbling,
        }
    }
}

/// Where a sound comes from in the listener's own frame, given whether each
/// of its neighbors in that frame lies on a shortest way to the source.
fn bearing(toward: impl Fn(Direction) -> bool) -> SoundWay {
    let axis = |one, other| match (toward(one), toward(other)) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    };
    match (
        axis(Direction::North, Direction::South),
        axis(Direction::East, Direction::West),
    ) {
        (Some(true), None) => SoundWay::North,
        (Some(false), None) => SoundWay::South,
        (None, Some(true)) => SoundWay::East,
        (None, Some(false)) => SoundWay::West,
        (Some(true), Some(true)) => SoundWay::NorthEast,
        (Some(true), Some(false)) => SoundWay::NorthWest,
        (Some(false), Some(true)) => SoundWay::SouthEast,
        (Some(false), Some(false)) => SoundWay::SouthWest,
        (None, None) => match axis(Direction::Up, Direction::Down) {
            Some(true) => SoundWay::Above,
            Some(false) => SoundWay::Below,
            None => SoundWay::Nearby,
        },
    }
}

impl Game {
    /// Whether neither of two fighters remembers a recent strike, so a blow
    /// between them opens a fight.
    pub(crate) fn fight_is_fresh(&self, parties: &[ActorId]) -> bool {
        parties.iter().all(|id| {
            let clock = self.actor_clock(*id);
            self.actors.get(id).is_none_or(|actor| {
                actor
                    .behavior
                    .foes
                    .iter()
                    .all(|foe| clock >= foe.last_struck.saturating_add(RECENT_STRIKE_TICKS))
            })
        })
    }

    /// Tell each player's character that hears a sound `makers` made at
    /// `origins`, `loudness` steps loud, and sees none of them. A sound with
    /// no maker is told to those who do not see where it came from. Footsteps
    /// and fighting go on, so they are reported when they break a quiet
    /// spell; a fresh fight is also reported over other noise.
    ///
    /// The spell is kept in the character's location alert, which only an
    /// AI would act on, so nothing new is saved.
    pub(crate) fn tell_of_sound(
        &mut self,
        makers: &[ActorId],
        origins: &[Location],
        loudness: u8,
        noise: Noise,
    ) -> Result<(), GameError> {
        let listeners: Vec<ActorId> = self
            .combat
            .characters
            .iter()
            .copied()
            .filter(|id| !makers.contains(id) && !self.combat.ai.contains_key(id))
            .collect();
        if listeners.is_empty() {
            return Ok(());
        }
        let fields: Vec<SoundField> = origins
            .iter()
            .map(|origin| self.sound_field(*origin, loudness))
            .collect();
        for listener in listeners {
            if !self.awareness_eligible(listener) || self.naturally_asleep(listener) {
                continue;
            }
            let actor = &self.actors[&listener];
            let Some(field) = fields
                .iter()
                .filter(|field| actor.hears(field, loudness))
                .min_by_key(|field| field.steps(actor.location))
            else {
                continue;
            };
            let fighting = matches!(noise, Noise::Fighting { .. });
            // A character knows its own companions' tread, doors and voices.
            if !fighting && makers.iter().any(|maker| self.allied(listener, *maker)) {
                continue;
            }
            if !self.breaks_quiet(listener, origins, noise)?
                || self
                    .observe(listener)?
                    .visible_actors
                    .iter()
                    .any(|other| makers.contains(&other.id))
                || (makers.is_empty() && self.sees_any(listener, origins)?)
            {
                continue;
            }
            let actor = &self.actors[&listener];
            let toward = self.world.sound_bearing(field, actor.location);
            let way = bearing(|local| toward.contains(&local.rotated(actor.orientation)));
            self.perceive(
                listener,
                Perceived::Heard {
                    sound: noise.heard(),
                    way,
                },
            );
        }
        Ok(())
    }

    /// Whether `observer` sees any of these cells lit.
    fn sees_any(&self, observer: ActorId, cells: &[Location]) -> Result<bool, GameError> {
        let scene = self.scene_snapshot_shared(observer)?;
        Ok(cells
            .iter()
            .any(|cell| scene.has_illuminated_eye_sight(*cell)))
    }

    /// Whether `listener` should be told of `noise` now, prolonging or
    /// starting its noisy spell if the sound is one that goes on.
    fn breaks_quiet(
        &mut self,
        listener: ActorId,
        origins: &[Location],
        noise: Noise,
    ) -> Result<bool, GameError> {
        let (at, fresh) = match noise {
            Noise::Door { .. } | Noise::Cry | Noise::Ability | Noise::Crumbling => return Ok(true),
            // The cell left, so that a fight where the walker stopped is
            // not taken for one already reported.
            Noise::Footsteps { from } => (from, false),
            Noise::Fighting { fresh } => (origins[origins.len() - 1], fresh),
        };
        let clock = self.actor_clock(listener);
        let actor = &self.actors[&listener];
        // An alert may not outlast its owner's memory.
        let span = actor
            .behavior_policy()
            .map_or(0, |policy| policy.memory_ticks.min(QUIET_TICKS));
        if span == 0 {
            return Ok(false);
        }
        let live = actor.awareness.alert.filter(|alert| clock < alert.expires);
        let tell = live.is_none_or(|alert| fresh && !origins.contains(&alert.location));
        // Renewing at half span keeps a steady noise from rewriting the
        // listener's state at every step.
        if tell || live.is_some_and(|alert| alert.expires - clock <= span / 2) {
            let expires = clock
                .checked_add(span)
                .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
            let alert = LocationAlert {
                location: at,
                expires,
            };
            self.set_location_alert(listener, Some(alert), false);
        }
        Ok(tell)
    }
}

#[cfg(test)]
#[path = "hearing_tests.rs"]
mod tests;
