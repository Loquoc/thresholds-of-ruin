//! What creatures hear: fights, footsteps, doors, alarm shouts, abilities with
//! an authored `sound` and crumbling items, carried through open space by
//! [`tor_world::World::sound_field`]. A listener learns only where a sound came
//! from, never who made it. See `docs/reference/ai.md#sound`.
use std::collections::BTreeSet;

use tor_world::{Location, RegionId, SoundField};

use crate::attributes::Skill;
use crate::creatures::CreatureSize;
use crate::hearing::Noise;
use crate::{ActorId, Game, GameError};

/// How many steps a hostile attack carries, from the attacker's cell and,
/// when the strike reaches, the target's.
pub(crate) const ATTACK_LOUDNESS: u8 = 6;
/// How many steps an unskilled medium creature's footsteps carry; see
/// [`footstep_loudness`].
pub(crate) const FOOTSTEP_LOUDNESS: u8 = 3;
/// How many steps opening or closing a door carries.
pub(crate) const DOOR_LOUDNESS: u8 = 5;
/// How many steps an alarm shout carries.
pub(crate) const SHOUT_LOUDNESS: u8 = 10;
/// How many steps an item crumbling to dust carries.
pub(crate) const CRUMBLE_LOUDNESS: u8 = 2;
/// The loudest an ability may be authored, which bounds the cells a sound
/// can reach.
pub(crate) const MAX_ABILITY_LOUDNESS: u8 = SHOUT_LOUDNESS;
/// A sound at least this loud may wake a naturally sleeping listener.
pub(crate) const WAKE_LOUDNESS: u8 = 5;
/// The most extra steps a listener's Awareness lets it hear.
pub(crate) const MAX_HEARING_BONUS: u8 = 2;

/// A sound other than an attack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sound {
    /// Footsteps out of `from`, `loudness` steps loud. Only listeners hostile to the walker heed
    /// them: a creature knows its own kind's tread.
    Footsteps { loudness: u8, from: Location },
    /// A door opened or closed. Only listeners hostile to whoever moved it
    /// heed it, or every listener if a script did.
    Door { open: bool },
    /// An alarm: only the shouter's allies heed it, and it wakes them.
    Shout,
    /// An ability going off, `loudness` steps loud. Only listeners hostile to
    /// its user heed it.
    Ability { loudness: u8 },
    /// An item crumbled to dust. Only listeners hostile to whoever picked it
    /// up heed it.
    Crumbling,
}

/// How many steps the footsteps of a body this size with this many ranks of
/// Stealth carry. Training quiets a walker but never silences it.
fn footstep_loudness(size: Option<CreatureSize>, stealth: u8) -> u8 {
    let body = match size {
        Some(CreatureSize::Tiny | CreatureSize::Small) => FOOTSTEP_LOUDNESS - 1,
        None | Some(CreatureSize::Medium) => FOOTSTEP_LOUDNESS,
        Some(CreatureSize::Large | CreatureSize::Huge | CreatureSize::Colossal) => {
            FOOTSTEP_LOUDNESS + 1
        }
    };
    let quieted = match stealth {
        0 => 0,
        1..=2 => 1,
        _ => 2,
    };
    body.saturating_sub(quieted).max(1)
}

impl Sound {
    fn loudness(self) -> u8 {
        match self {
            Self::Footsteps { loudness, .. } | Self::Ability { loudness } => loudness,
            Self::Door { .. } => DOOR_LOUDNESS,
            Self::Shout => SHOUT_LOUDNESS,
            Self::Crumbling => CRUMBLE_LOUDNESS,
        }
    }
    fn heard(self) -> crate::scripting::HeardSound {
        match self {
            Self::Footsteps { .. } => crate::scripting::HeardSound::Footsteps,
            Self::Door { .. } => crate::scripting::HeardSound::Door,
            Self::Shout => crate::scripting::HeardSound::Shout,
            Self::Ability { .. } => crate::scripting::HeardSound::Ability,
            Self::Crumbling => crate::scripting::HeardSound::Crumbling,
        }
    }
    fn noise(self) -> Noise {
        match self {
            Self::Footsteps { from, .. } => Noise::Footsteps { from },
            Self::Door { open } => Noise::Door { open },
            Self::Shout => Noise::Cry,
            Self::Ability { .. } => Noise::Ability,
            Self::Crumbling => Noise::Crumbling,
        }
    }
}

/// A hostile attack's sound: from the attacker's cell and, when the strike
/// reaches, the target's.
pub(crate) struct AttackSound {
    source: Location,
    source_field: SoundField,
    impact: Option<(Location, SoundField)>,
}

impl AttackSound {
    /// Every region the sound reaches.
    pub(crate) fn regions(&self) -> BTreeSet<RegionId> {
        let mut regions = self.source_field.regions().clone();
        if let Some((_, field)) = &self.impact {
            regions.extend(field.regions());
        }
        regions
    }

    /// Where `listener` hears the attack: the attacker's cell if it hears
    /// that, otherwise the impact cell if it hears that. A listener that
    /// hears only the impact never learns the attacker's position.
    pub(crate) fn alert(&self, listener: &crate::Actor) -> Option<Location> {
        if listener.hears(&self.source_field, ATTACK_LOUDNESS) {
            return Some(self.source);
        }
        self.impact
            .as_ref()
            .filter(|(_, field)| listener.hears(field, ATTACK_LOUDNESS))
            .map(|(at, _)| *at)
    }
}

impl crate::Actor {
    /// Extra steps this listener hears beyond a sound's loudness: one for
    /// effective Awareness 5 to 8, two from 9.
    pub(crate) fn hearing_bonus(&self) -> u8 {
        let awareness = self.combat.as_ref().map_or(0, |combat| {
            combat
                .creature()
                .derived()
                .attributes
                .get(crate::attributes::Attribute::Awareness)
        });
        match awareness {
            ..=4 => 0,
            5..=8 => 1,
            _ => MAX_HEARING_BONUS,
        }
    }

    /// Whether this listener, at its own cell, hears a sound `loudness`
    /// steps loud whose field is `field`.
    pub(crate) fn hears(&self, field: &SoundField, loudness: u8) -> bool {
        field
            .steps(self.location)
            .is_some_and(|steps| steps <= loudness.saturating_add(self.hearing_bonus()))
    }

    /// How many steps this actor's footsteps carry, from its body's size and
    /// its Stealth.
    pub(crate) fn footstep_loudness(&self) -> u8 {
        let creature = self.combat.as_ref().map(|combat| combat.creature());
        let derived = creature.as_ref().map(|creature| creature.derived());
        footstep_loudness(
            derived.and_then(|derived| Some(derived.displacement?.size)),
            derived.map_or(0, |derived| derived.skills.get(Skill::Stealth)),
        )
    }

    /// Whether this actor's movement is silent: it flies or hovers, cannot
    /// move, or moves with continual stealth.
    pub(crate) fn moves_silently(&self) -> bool {
        let locomotion = self.locomotion();
        locomotion.hovers()
            || locomotion.stationary
            || self.perception().continual_stealth.is_some()
    }
}

impl Game {
    /// Every cell a sound `loudness` steps loud from `source` can reach for
    /// the keenest listener.
    pub(crate) fn sound_field(&self, source: Location, loudness: u8) -> SoundField {
        let field = self
            .world
            .sound_field(source, loudness.saturating_add(MAX_HEARING_BONUS));
        crate::diagnostics::sound_field(field.len());
        field
    }

    /// The sound of an attack from `source`, striking `impact` if it reaches.
    pub(crate) fn attack_sound(&self, source: Location, impact: Option<Location>) -> AttackSound {
        AttackSound {
            source,
            source_field: self.sound_field(source, ATTACK_LOUDNESS),
            impact: impact.map(|at| (at, self.sound_field(at, ATTACK_LOUDNESS))),
        }
    }

    /// Where `listener` would hear an attack from `source` striking `impact`.
    #[cfg(test)]
    pub(crate) fn attack_sound_alert(
        &self,
        listener: ActorId,
        source: Location,
        impact: Option<Location>,
    ) -> Result<Option<Location>, GameError> {
        let actor = self.actors.get(&listener).ok_or(GameError::UnknownActor)?;
        Ok(self.attack_sound(source, impact).alert(actor))
    }

    /// Let listeners react to a sound `source` made at `at`, or one a script
    /// made there if nobody did. A listener reacts only if it hears the sound
    /// and heeds its kind; see [`Sound`].
    /// An awake listener installs an alert at `at`. A sleeper wakes and
    /// installs one on a shout, or on a loud enough sound it passes a
    /// hearing check for. Players' characters are told of it instead.
    pub(crate) fn emit_sound(
        &mut self,
        source: impl Into<Option<ActorId>>,
        at: Location,
        sound: Sound,
    ) -> Result<(), GameError> {
        let source = source.into();
        let loudness = sound.loudness();
        self.note_heard(source, &[at], sound.heard(), loudness);
        self.tell_of_sound(source.as_slice(), &[at], loudness, sound.noise())?;
        if self.combat.ai.is_empty() {
            return Ok(());
        }
        let field = self.sound_field(at, loudness);
        let listeners =
            self.sound_listeners(crate::affected_observers::Reach::heard(field.regions()));
        crate::diagnostics::sound_emitted();
        crate::diagnostics::sound_listener_candidates(
            listeners.iter().filter(|(_, unreached)| !unreached).count(),
        );
        for (listener, unreached) in listeners {
            if unreached || Some(listener) == source || !self.awareness_eligible(listener) {
                continue;
            }
            if !self.actors[&listener].hears(&field, loudness) {
                continue;
            }
            let heeds = source.is_none_or(|source| match sound {
                Sound::Footsteps { .. }
                | Sound::Door { .. }
                | Sound::Ability { .. }
                | Sound::Crumbling => self.hostile(listener, source),
                Sound::Shout => self.allied(listener, source),
            });
            if !heeds {
                continue;
            }
            crate::diagnostics::sound_heeded();
            if self.naturally_asleep(listener) {
                let woke = match sound {
                    Sound::Shout => self.wake_from_natural_rest(listener)?,
                    _ if loudness >= WAKE_LOUDNESS => self.hearing_wake_check(listener)?,
                    _ => false,
                };
                if !woke {
                    continue;
                }
            }
            self.install_location_alert(listener, at)?;
        }
        Ok(())
    }

    /// The authored sound of `ability` as `user` uses it from `at`, if it has
    /// one. An attack's own noise is separate.
    pub(crate) fn emit_ability_sound(
        &mut self,
        user: ActorId,
        at: Location,
        ability: &crate::content_ids::AbilityId,
    ) -> Result<(), GameError> {
        let Some(loudness) = self.content.rules().ability(ability).and_then(|a| a.sound) else {
            return Ok(());
        };
        self.emit_sound(user, at, Sound::Ability { loudness })
    }

    /// A sleeping listener's check to wake on a heard sound, drawn from its
    /// own stream. Wakes it and reports whether it woke.
    pub(crate) fn hearing_wake_check(&mut self, listener: ActorId) -> Result<bool, GameError> {
        let creature = self.creature(listener).ok_or(GameError::UnknownActor)?;
        let check = crate::discovery::FrozenDiscoveryCheck::capture_for(&creature, listener)?;
        let owner = crate::DrawOwner::Actor(listener);
        if self.draws.with(owner, |rng| check.roll(rng, false)) >= 10 {
            self.wake_from_natural_rest(listener)
        } else {
            Ok(false)
        }
    }
}

#[cfg(test)]
#[path = "sound_tests.rs"]
pub(crate) mod tests;
