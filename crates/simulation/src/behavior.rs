//! Species-owned acquisition policy and actor-owned, bounded personal engagement.
//! No controller state or public preparation may create knowledge of an attacker.
use crate::{ActorId, Game, GameError};
use serde::{Deserialize, Serialize};
use tor_world::Location;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Passive,
    Mean,
    /// Collects known Gold it can safely reach; otherwise acquires a visible
    /// hostile as a mean species does.
    Greedy,
}
impl<'de> Deserialize<'de> for Disposition {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "passive" => Ok(Self::Passive),
            "mean" => Ok(Self::Mean),
            "greedy" => Ok(Self::Greedy),
            _ => Err(serde::de::Error::custom("invalid Disposition")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleBehavior {
    Wait,
    Explore,
}
impl<'de> Deserialize<'de> for IdleBehavior {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "wait" => Ok(Self::Wait),
            "explore" => Ok(Self::Explore),
            _ => Err(serde::de::Error::custom("invalid IdleBehavior")),
        }
    }
}

/// How a creature with a ranged technique that prefers to stay out of melee
/// positions itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RangedStyle {
    /// Step out of melee once, then shoot.
    Default,
    /// Keep stepping back while the target closes in and a farther cell keeps
    /// it in range.
    KeepDistance,
}
impl<'de> Deserialize<'de> for RangedStyle {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match String::deserialize(d)?.as_str() {
            "default" => Ok(Self::Default),
            "keep_distance" => Ok(Self::KeepDistance),
            _ => Err(serde::de::Error::custom("invalid RangedStyle")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BehaviorPolicy {
    pub disposition: Disposition,
    pub idle: IdleBehavior,
    pub memory_ticks: u64,
    pub doors: bool,
    pub care: bool,
    pub equipment: bool,
    pub loot: bool,
    pub gold: bool,
    pub flee_percent: u32,
    /// Heed heard sounds by walking over to look, whatever the disposition.
    /// Mean creatures always do.
    pub investigate: bool,
    /// Shout an alarm to allies on first engaging a foe.
    pub alarm: bool,
    /// Coordinate with visible allies: approach a free side of a target,
    /// hold back when allies have them all, step clear of an ally blocking a
    /// ray, and retreat toward allies.
    pub group_tactics: bool,
    /// Choose among visible foes by threat (who struck it, who is closest,
    /// who looks weakest) and switch only for a clearly better one.
    pub threat_targeting: bool,
    /// 0 to 100. Scales how much witnessed deaths, being outnumbered, sudden
    /// wounds and dangerous foes raise the flee threshold; 100 is fearless.
    pub bravery: u32,
    /// A foe that deals at least this percent of the creature's maximum
    /// health is remembered as dangerous for a while. 0 remembers none.
    pub danger_percent: u32,
    /// Close a door behind it when fleeing, and hold a narrow passage when
    /// outnumbered.
    pub use_ground: bool,
    /// On hearing an alert with no foe in view, wait beside the nearest door
    /// on the sound's side instead of walking into the open.
    pub ambush: bool,
    pub ranged_style: RangedStyle,
    /// How far, in king moves, idle wandering strays from home. A creature
    /// farther away walks back. 0 lets it wander anywhere.
    pub home_range: u32,
    /// When idle, keep near the pack's leader, if it belongs to a pack.
    pub pack: bool,
    /// In combat, weigh attacking now against stepping to a cell with a
    /// better attack, by the expected damage of its own attacks.
    pub lookahead: bool,
    /// A greedy creature carries the gold it collects home, leaves it
    /// there, and fights a foe that comes near the hoard.
    pub hoard: bool,
}
impl<'de> Deserialize<'de> for BehaviorPolicy {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            disposition: Disposition,
            idle: IdleBehavior,
            memory_ticks: u64,
            doors: bool,
            care: bool,
            equipment: bool,
            loot: bool,
            gold: bool,
            flee_percent: u32,
            investigate: bool,
            alarm: bool,
            group_tactics: bool,
            threat_targeting: bool,
            bravery: u32,
            danger_percent: u32,
            use_ground: bool,
            ambush: bool,
            ranged_style: RangedStyle,
            home_range: u32,
            pack: bool,
            lookahead: bool,
            hoard: bool,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        let policy = Self {
            disposition: fields.disposition,
            idle: fields.idle,
            memory_ticks: fields.memory_ticks,
            doors: fields.doors,
            care: fields.care,
            equipment: fields.equipment,
            loot: fields.loot,
            gold: fields.gold,
            flee_percent: fields.flee_percent,
            investigate: fields.investigate,
            alarm: fields.alarm,
            group_tactics: fields.group_tactics,
            threat_targeting: fields.threat_targeting,
            bravery: fields.bravery,
            danger_percent: fields.danger_percent,
            use_ground: fields.use_ground,
            ambush: fields.ambush,
            ranged_style: fields.ranged_style,
            home_range: fields.home_range,
            pack: fields.pack,
            lookahead: fields.lookahead,
            hoard: fields.hoard,
        };
        if !policy.valid() {
            return Err(serde::de::Error::custom("invalid behavior policy"));
        }
        Ok(policy)
    }
}
impl Default for BehaviorPolicy {
    fn default() -> Self {
        Self {
            disposition: Disposition::Passive,
            idle: IdleBehavior::Explore,
            memory_ticks: 1000,
            doors: false,
            care: false,
            equipment: false,
            loot: false,
            gold: false,
            flee_percent: 25,
            investigate: true,
            alarm: true,
            group_tactics: true,
            threat_targeting: true,
            bravery: 50,
            danger_percent: 30,
            use_ground: true,
            ambush: false,
            ranged_style: RangedStyle::KeepDistance,
            home_range: DEFAULT_HOME_RANGE,
            pack: true,
            lookahead: true,
            hoard: true,
        }
    }
}
impl BehaviorPolicy {
    pub fn valid(self) -> bool {
        self.memory_ticks <= crate::limits::NUMERIC as u64
            && self.flee_percent <= 100
            && self.bravery <= 100
            && self.danger_percent <= 100
            && self.home_range <= MAX_HOME_RANGE
    }
}

/// The idle wandering range a species gets unless it authors one.
pub const DEFAULT_HOME_RANGE: u32 = 12;
/// The widest authored home range, in king moves.
pub const MAX_HOME_RANGE: u32 = 256;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Engagement {
    pub reference: crate::perception::ActorReferenceKind,
    pub target: ActorId,
    pub location: Location,
    pub last_seen: u64,
}
impl<'de> Deserialize<'de> for Engagement {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            reference: crate::perception::ActorReferenceKind,
            target: ActorId,
            #[serde(deserialize_with = "crate::public_plan::read_location")]
            location: Location,
            last_seen: u64,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            reference: fields.reference,
            target: fields.target,
            location: fields.location,
            last_seen: fields.last_seen,
        })
    }
}
/// One fear point fades per this many ticks of the creature's own time.
pub(crate) const FEAR_DECAY_TICKS: u64 = 50;
/// Fear never raises the flee threshold by more than this.
pub(crate) const MAX_FEAR: u32 = 100;
/// The most foes a creature remembers striking it.
pub(crate) const FOE_MEMORY: usize = 4;
/// Strikes this close together belong to one bout; "struck me recently".
pub(crate) const RECENT_STRIKE_TICKS: u64 = 1000;
/// How long a foe that struck the creature stays remembered.
pub(crate) const DANGER_TICKS: u64 = 5000;

/// A single strike taking at least this percent of maximum health frightens.
pub(crate) const SUDDEN_WOUND_PERCENT: u32 = 25;
pub(crate) const SUDDEN_WOUND_FEAR: u32 = 20;
/// Fear from seeing an ally die.
pub(crate) const WITNESSED_DEATH_FEAR: u32 = 40;
/// Further fear from seeing a pack-mate it would follow die.
pub(crate) const LEADER_DEATH_FEAR: u32 = 20;
/// Fear from seeing a pack-mate it would follow take flight.
pub(crate) const LEADER_FLIGHT_FEAR: u32 = 20;

/// Whether `part` is at least `percent` of `whole`, exactly.
pub(crate) fn share_at_least(part: u64, whole: u64, percent: u32) -> bool {
    u128::from(part) * 100 >= u128::from(whole) * u128::from(percent)
}

/// Fear above the authored flee threshold, raised by witnessed events and
/// fading over the creature's own time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Morale {
    pub fear: u32,
    pub since: u64,
}
impl<'de> Deserialize<'de> for Morale {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            fear: u32,
            since: u64,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            fear: fields.fear,
            since: fields.since,
        })
    }
}

/// The longest a script can frighten a creature for, in its own ticks.
pub const MAX_FRIGHT_TICKS: u64 = 100_000;

/// Flight a script imposed: the creature flees from `from` until its own
/// clock reaches `until`, whatever its health, morale or authored settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fright {
    pub until: u64,
    pub from: Location,
}
impl<'de> Deserialize<'de> for Fright {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            until: u64,
            #[serde(deserialize_with = "crate::public_plan::read_location")]
            from: Location,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            until: fields.until,
            from: fields.from,
        })
    }
}

/// The most points a patrol may have.
pub const MAX_PATROL_POINTS: usize = 16;

/// Where a creature belongs and how it spends idle time: its home, its pack
/// and its patrol. These are authored or set by scripts; the AI never
/// chooses them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Haunt {
    /// Idle wandering keeps within the species' `home_range` of this cell.
    /// A creature records where it was spawned unless content names another.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<Location>,
    /// Creatures with the same pack follow the lowest-numbered member they
    /// can see that is numbered below them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patrol: Option<Patrol>,
}
impl Haunt {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
impl<'de> Deserialize<'de> for Haunt {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(default, deserialize_with = "read_optional_location")]
            home: Option<Location>,
            #[serde(default)]
            pack: Option<u32>,
            #[serde(default)]
            patrol: Option<Patrol>,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            home: fields.home,
            pack: fields.pack,
            patrol: fields.patrol,
        })
    }
}

/// A loop of cells walked in order while idle. `next` is the point being
/// walked to. `walking` says the creature's last decision was a patrol step,
/// so a creature whose patrol was interrupted resumes at its nearest point.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Patrol {
    pub points: Vec<Location>,
    pub next: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub walking: bool,
}
impl Patrol {
    pub(crate) fn new(points: Vec<Location>) -> Option<Self> {
        (!points.is_empty() && points.len() <= MAX_PATROL_POINTS).then_some(Self {
            points,
            next: 0,
            walking: false,
        })
    }
}
impl<'de> Deserialize<'de> for Patrol {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Point(Location);
        impl<'de> Deserialize<'de> for Point {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                crate::public_plan::read_location(d).map(Self)
            }
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            points: Vec<Point>,
            next: u32,
            #[serde(default)]
            walking: bool,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        let mut patrol = Self::new(fields.points.into_iter().map(|point| point.0).collect())
            .ok_or_else(|| serde::de::Error::custom("a patrol has 1 to 16 points"))?;
        if fields.next as usize >= patrol.points.len() {
            return Err(serde::de::Error::custom("patrol point out of range"));
        }
        patrol.next = fields.next;
        patrol.walking = fields.walking;
        Ok(patrol)
    }
}
fn read_optional_location<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Location>, D::Error> {
    struct Cell(Location);
    impl<'de> Deserialize<'de> for Cell {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            crate::public_plan::read_location(d).map(Self)
        }
    }
    Option::<Cell>::deserialize(d).map(|cell| cell.map(|cell| cell.0))
}

/// A foe that struck the creature: who, through which disclosed reference,
/// how much health it took in the current bout, and when it last struck.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FoeMemory {
    pub target: ActorId,
    pub reference: crate::perception::ActorReferenceKind,
    pub damage: u64,
    pub last_struck: u64,
}
impl<'de> Deserialize<'de> for FoeMemory {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            target: ActorId,
            reference: crate::perception::ActorReferenceKind,
            damage: u64,
            last_struck: u64,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        Ok(Self {
            target: fields.target,
            reference: fields.reference,
            damage: fields.damage,
            last_struck: fields.last_struck,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Behavior {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub aggressive: bool,
    pub engagement: Option<Engagement>,
    /// SplitMix state: zero is valid and produces an ordinary first draw.
    pub rng: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub morale: Option<Morale>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub foes: Vec<FoeMemory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fright: Option<Fright>,
    #[serde(default, skip_serializing_if = "Haunt::is_empty")]
    pub haunt: Haunt,
}
impl<'de> Deserialize<'de> for Behavior {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            #[serde(default)]
            aggressive: bool,
            #[serde(deserialize_with = "crate::bounded::required_option")]
            engagement: Option<Engagement>,
            rng: u64,
            #[serde(default)]
            morale: Option<Morale>,
            #[serde(default)]
            foes: Vec<FoeMemory>,
            #[serde(default)]
            fright: Option<Fright>,
            #[serde(default)]
            haunt: Haunt,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        if fields.foes.len() > FOE_MEMORY
            || fields
                .morale
                .is_some_and(|m| m.fear == 0 || m.fear > MAX_FEAR)
        {
            return Err(serde::de::Error::custom("invalid behavior memory"));
        }
        Ok(Self {
            aggressive: fields.aggressive,
            engagement: fields.engagement,
            rng: fields.rng,
            morale: fields.morale,
            foes: fields.foes,
            fright: fields.fright,
            haunt: fields.haunt,
        })
    }
}
impl Behavior {
    pub fn new(seed: u64, actor: ActorId) -> Self {
        Self {
            aggressive: false,
            engagement: None,
            rng: seed.wrapping_add(actor.0.wrapping_sub(1)),
            morale: None,
            foes: Vec::new(),
            fright: None,
            haunt: Haunt::default(),
        }
    }
    /// A newly spawned creature's behavior: its spawn cell is its home.
    pub(crate) fn at_home(seed: u64, actor: ActorId, home: Location) -> Self {
        let mut behavior = Self::new(seed, actor);
        behavior.haunt.home = Some(home);
        behavior
    }
    /// Where a script's fright still drives the creature away from, if it
    /// has not run out by `clock`.
    pub(crate) fn fright_at(&self, clock: u64) -> Option<Location> {
        self.fright
            .filter(|fright| clock < fright.until)
            .map(|fright| fright.from)
    }
    /// Fear left at `clock`, after fading since it was last raised.
    pub(crate) fn fear_at(&self, clock: u64) -> u32 {
        self.morale.map_or(0, |morale| {
            let faded = clock.saturating_sub(morale.since) / FEAR_DECAY_TICKS;
            morale
                .fear
                .saturating_sub(u32::try_from(faded).unwrap_or(u32::MAX))
        })
    }
    /// Add fear at `clock` on top of what is left, up to the cap.
    pub(crate) fn add_fear(&mut self, clock: u64, points: u32) {
        let fear = self.fear_at(clock).saturating_add(points).min(MAX_FEAR);
        self.morale = (fear > 0).then_some(Morale { fear, since: clock });
    }
    /// The remembered foe this disclosed reference names, while remembered.
    pub(crate) fn foe(
        &self,
        target: ActorId,
        reference: crate::perception::ActorReferenceKind,
        clock: u64,
    ) -> Option<&FoeMemory> {
        self.foes.iter().find(|foe| {
            foe.target == target
                && foe.reference == reference
                && clock < foe.last_struck.saturating_add(DANGER_TICKS)
        })
    }
    /// Record a strike and return the bout's damage so far. A strike after a
    /// pause longer than one bout starts a new bout. Forgotten foes are
    /// dropped, and a full memory drops the foe that struck least recently.
    pub(crate) fn record_strike(
        &mut self,
        target: ActorId,
        reference: crate::perception::ActorReferenceKind,
        damage: u64,
        clock: u64,
    ) -> u64 {
        self.foes
            .retain(|foe| clock < foe.last_struck.saturating_add(DANGER_TICKS));
        let total = if let Some(foe) = self
            .foes
            .iter_mut()
            .find(|foe| foe.target == target && foe.reference == reference)
        {
            foe.damage = if clock < foe.last_struck.saturating_add(RECENT_STRIKE_TICKS) {
                foe.damage.saturating_add(damage)
            } else {
                damage
            };
            foe.last_struck = clock;
            foe.damage
        } else {
            if self.foes.len() == FOE_MEMORY {
                let oldest = (0..self.foes.len())
                    .min_by_key(|index| (self.foes[*index].last_struck, self.foes[*index].target))
                    .expect("full memory");
                self.foes.remove(oldest);
            }
            self.foes.push(FoeMemory {
                target,
                reference,
                damage,
                last_struck: clock,
            });
            damage
        };
        total
    }
    pub(crate) fn validate_deadline(
        &self,
        policy: Option<BehaviorPolicy>,
    ) -> Result<(), GameError> {
        if self.engagement.is_some_and(|entry| {
            policy
                .and_then(|policy| entry.last_seen.checked_add(policy.memory_ticks))
                .is_none()
        }) {
            return Err(GameError::Schedule(crate::ScheduleError::TimeExhausted));
        }
        Ok(())
    }
}
impl crate::Actor {
    pub(crate) fn behavior_policy(&self) -> Option<BehaviorPolicy> {
        self.combat.as_ref().map(|combat| {
            let mut policy = combat.creature().derived().behavior;
            if self.behavior.aggressive && policy.disposition == Disposition::Passive {
                policy.disposition = Disposition::Mean;
            }
            policy
        })
    }
    pub(crate) fn engagement_deadline(&self) -> Option<u64> {
        self.behavior
            .engagement?
            .last_seen
            .checked_add(self.behavior_policy()?.memory_ticks)
    }
    pub(crate) fn engagement_at(&self, clock: u64) -> Option<Engagement> {
        self.engagement_deadline()
            .filter(|deadline| clock < *deadline)?;
        self.behavior.engagement
    }
}
impl Game {
    /// Note the hooks a change of a creature's engagement means: `engaged`
    /// when it takes a foe other than the one it was fighting (`held`), and
    /// `lost_target` when an engagement it had (`stored`, even one its memory
    /// let lapse) ends with no other while that foe still lives.
    pub(crate) fn note_engagement_change(
        &mut self,
        id: ActorId,
        held: Option<ActorId>,
        stored: Option<ActorId>,
        after: Option<ActorId>,
    ) {
        match after {
            Some(target) if held != Some(target) => self.note_ai_hook(
                crate::scripting::HookKind::Engaged,
                id,
                crate::scripting::FactSubject::Foe { target },
            ),
            None if self.hook_bound(crate::scripting::HookKind::LostTarget) => {
                if let Some(target) = stored.filter(|target| self.alive(*target)) {
                    self.note_ai_hook(
                        crate::scripting::HookKind::LostTarget,
                        id,
                        crate::scripting::FactSubject::Foe { target },
                    );
                }
            }
            _ => {}
        }
    }
    pub(crate) fn install_behavior(
        &mut self,
        id: ActorId,
        behavior: Behavior,
    ) -> Result<(), GameError> {
        let mut actor = self.actors.get_mut(&id).ok_or(GameError::UnknownActor)?;
        behavior.validate_deadline(actor.behavior_policy())?;
        actor.behavior = behavior;
        Ok(())
    }
    pub(crate) fn behavior_valid(&self, id: ActorId, actor: &crate::Actor) -> bool {
        let clock = self.actor_clock(id);
        let foes = &actor.behavior.foes;
        foes.len() <= FOE_MEMORY
            && foes.iter().enumerate().all(|(index, foe)| {
                foe.target != id
                    && foe.last_struck <= clock
                    && !foes[..index]
                        .iter()
                        .any(|other| other.target == foe.target && other.reference == foe.reference)
            })
            && actor.behavior.fright.is_none_or(|fright| {
                self.world.knows(fright.from)
                    && fright.until <= clock.saturating_add(MAX_FRIGHT_TICKS)
            })
            && actor
                .behavior
                .haunt
                .home
                .is_none_or(|home| self.world.knows(home))
            && actor.behavior.haunt.patrol.as_ref().is_none_or(|patrol| {
                (1..=MAX_PATROL_POINTS).contains(&patrol.points.len())
                    && (patrol.next as usize) < patrol.points.len()
                    && patrol.points.iter().all(|point| self.world.knows(*point))
            })
            && actor.behavior.morale.is_none_or(|morale| {
                morale.fear > 0 && morale.fear <= MAX_FEAR && morale.since <= clock
            })
            && actor.behavior.engagement.is_none_or(|entry| {
                entry.target != id
                    && (self.actors.contains_key(&entry.target)
                        || self.detached_actor(entry.target))
                    && self.world.knows(entry.location)
                    && entry.last_seen <= self.actor_clock(id)
                    && actor.engagement_deadline().is_some()
            })
    }

    /// Allies that see a creature die are frightened by it. Candidates come
    /// from the same region index as sound listeners; each then needs the
    /// death's cell in its own view.
    pub(crate) fn witness_death(&mut self, dead: ActorId, at: Location) -> Result<(), GameError> {
        if self.combat.ai.is_empty() {
            return Ok(());
        }
        let seen = std::collections::BTreeSet::from([at.region]);
        let heard = std::collections::BTreeSet::new();
        let candidates =
            self.sound_listeners(crate::affected_observers::Reach::sound(&heard, &seen));
        for (witness, unreached) in candidates {
            if unreached
                || witness == dead
                || !self.alive(witness)
                || !self.awareness_eligible(witness)
                || self.naturally_asleep(witness)
                || !self.allied(witness, dead)
                || !self.feels_fear(witness)
                || !self
                    .observe(witness)?
                    .visible_cells
                    .iter()
                    .any(|cell| cell.location == at)
            {
                continue;
            }
            crate::diagnostics::ai_death_witnessed();
            let clock = self.actor_clock(witness);
            let mut settled = self.settled_actor_outcome(witness)?;
            settled.state.behavior.add_fear(clock, WITNESSED_DEATH_FEAR);
            if self.led_by(witness, dead) {
                settled.state.behavior.add_fear(clock, LEADER_DEATH_FEAR);
            }
            self.apply_outcome(settled)?;
        }
        Ok(())
    }

    /// Pack-mates that would follow `leader` and see it take flight are
    /// frightened by it. Candidates come from the same region index as sound
    /// listeners; each then needs the leader's disclosed body in its own view.
    pub(crate) fn witness_flight(&mut self, leader: ActorId) -> Result<(), GameError> {
        let actor = self.actors.get(&leader).ok_or(GameError::UnknownActor)?;
        if actor.behavior.haunt.pack.is_none() {
            return Ok(());
        }
        let seen = std::collections::BTreeSet::from([actor.location.region]);
        let heard = std::collections::BTreeSet::new();
        let candidates =
            self.sound_listeners(crate::affected_observers::Reach::sound(&heard, &seen));
        for (witness, unreached) in candidates {
            if unreached
                || !self.alive(witness)
                || !self.led_by(witness, leader)
                || !self.awareness_eligible(witness)
                || self.naturally_asleep(witness)
                || !self.allied(witness, leader)
                || !self.feels_fear(witness)
                || !self.observe(witness)?.visible_actors.iter().any(|other| {
                    other.id == leader
                        && other.disclosure == crate::perception::ActorDisclosure::Creature
                })
            {
                continue;
            }
            let clock = self.actor_clock(witness);
            let mut settled = self.settled_actor_outcome(witness)?;
            settled.state.behavior.add_fear(clock, LEADER_FLIGHT_FEAR);
            self.apply_outcome(settled)?;
        }
        Ok(())
    }

    /// Whether `leader` is a pack-mate numbered below `member`, one it would
    /// follow, in a species that keeps to its pack.
    fn led_by(&self, member: ActorId, leader: ActorId) -> bool {
        let pack = |id| {
            self.actors
                .get(&id)
                .and_then(|actor| actor.behavior.haunt.pack)
        };
        leader < member
            && pack(member).is_some()
            && pack(member) == pack(leader)
            && self.actors[&member]
                .behavior_policy()
                .is_some_and(|policy| policy.pack)
    }

    /// Whether morale can move this creature at all: fearless creatures,
    /// ones that never flee and scenarios without low-health flight are not.
    pub(crate) fn feels_fear(&self, id: ActorId) -> bool {
        self.scenario_capabilities().low_health_flight
            && self
                .combat
                .ai
                .get(&id)
                .is_some_and(|ai| ai.profile.flee_percent > 0)
            && self.actors[&id]
                .behavior_policy()
                .is_some_and(|policy| policy.bravery < 100)
    }

    /// A committed strike must name its caster through the existing event AND
    /// disclose a matching live body. A private plan, hidden anchor or partial
    /// body without a disclosed caster grants no identity or last-seen location.
    pub(crate) fn provoke_from_strike(
        &mut self,
        outcome: &crate::abilities::Outcome,
        publication: crate::lifecycle::PublishedResolution,
        awareness: crate::awareness::AttackAwarenessWitness,
    ) -> Result<(), GameError> {
        let event = self.published_primary_event(publication, outcome)?;
        self.awareness_on_attack(outcome, awareness)?;
        self.control_on_attack(outcome)?;
        if outcome.actor == outcome.target
            || !outcome.target_participated()
            || !self.alive(outcome.target)
        {
            return Ok(());
        }
        let Some(ability) = outcome.ability.as_ref() else {
            return Ok(());
        };
        if !self
            .content
            .rules
            .ability(ability)
            .is_some_and(|definition| {
                definition.interaction == crate::rules::Interaction::HostileToTarget
            })
        {
            return Ok(());
        }
        let Some(reference) = self.event_target_source_reference(outcome.target, event) else {
            return Ok(());
        };
        let view = self.observe(outcome.target)?;
        let witness = view
            .visible_actors
            .iter()
            .find(|actor| actor.id == outcome.actor);
        if let Some(witness) = witness {
            if witness.disclosure.reference() != Some(reference) {
                return Ok(());
            }
            let policy = self.actors[&outcome.target]
                .behavior_policy()
                .ok_or(GameError::UnknownActor)?;
            if policy.memory_ticks == 0 {
                return Ok(());
            }
            let clock = self.actor_clock(outcome.target);
            clock
                .checked_add(policy.memory_ticks)
                .ok_or(GameError::Schedule(crate::ScheduleError::TimeExhausted))?;
            let location = witness.location;
            let held = self.actors[&outcome.target]
                .engagement_at(clock)
                .map(|entry| entry.target);
            let (_, maximum) = self.health(outcome.target).ok_or(GameError::UnknownActor)?;
            let fearful = self.feels_fear(outcome.target);
            let mut settled = self.settled_actor_outcome(outcome.target)?;
            let behavior = &mut settled.state.behavior;
            let newly_dangerous = if policy.threat_targeting || policy.danger_percent > 0 {
                let damage = outcome.health_damage();
                let total = behavior.record_strike(outcome.actor, reference, damage, clock);
                if fearful && share_at_least(damage, maximum, SUDDEN_WOUND_PERCENT) {
                    behavior.add_fear(clock, SUDDEN_WOUND_FEAR);
                }
                policy.danger_percent > 0
                    && share_at_least(total, maximum, policy.danger_percent)
                    && !share_at_least(total - damage, maximum, policy.danger_percent)
            } else {
                false
            };
            // A creature already fighting a visible foe that struck it in this
            // bout keeps that foe: two attackers trading blows don't make it
            // turn back and forth.
            let holds = policy.threat_targeting
                && behavior.engagement.is_some_and(|current| {
                    current.target != outcome.actor
                        && view.visible_actors.iter().any(|other| {
                            other.id == current.target
                                && other.disclosure.reference() == Some(current.reference)
                        })
                        && behavior
                            .foe(current.target, current.reference, clock)
                            .is_some_and(|foe| {
                                clock < foe.last_struck.saturating_add(RECENT_STRIKE_TICKS)
                            })
                });
            if !holds {
                behavior.engagement = Some(Engagement {
                    target: outcome.actor,
                    reference,
                    location,
                    last_seen: clock,
                });
            }
            self.apply_outcome(settled)?;
            self.reconcile_recovery_contexts()?;
            if !holds {
                self.note_engagement_change(outcome.target, held, held, Some(outcome.actor));
            }
            // A foe that has just proved dangerous is worth raising the alarm
            // over, even in a fight already under way.
            if newly_dangerous {
                crate::diagnostics::ai_dangerous_foe();
            }
            if newly_dangerous && policy.alarm && self.alive(outcome.target) {
                let at = self.actors[&outcome.target].location;
                self.emit_sound(outcome.target, at, crate::sound::Sound::Shout)?;
            }
        }
        Ok(())
    }
}
