//! Where an idle creature goes: along its patrol, after its pack's leader, or
//! about its home. Also wariness, which makes a creature flee from a visible
//! member of a faction it keeps away from.
//!
//! Every input is a fact about the creature itself (its home, pack and
//! patrol) or a creature it perceives. A pack member follows only a leader it
//! can see, and a wary creature flees only from one it can see.
use super::group_tactics::chebyshev;
use super::Ai;
use crate::behavior::{Behavior, BehaviorPolicy, IdleBehavior};
use crate::perception::ActorDisclosure;
use crate::travel::RouteSearch;
use crate::{Action, ActorId, Game, Observation};
use tor_world::Location;

/// A wary creature flees from a member of a faction it is wary of within this
/// many king moves.
pub(crate) const WARY_DISTANCE: u32 = 4;
/// How long, in its own ticks, a wary creature stays frightened after it last
/// saw what it is wary of near.
pub(crate) const WARY_FRIGHT_TICKS: u64 = 200;
/// An idle pack member keeps within this many king moves of its leader.
pub(crate) const PACK_RANGE: u32 = 3;

/// What the haunt stage decided: an action, or the area idle wandering must
/// keep to, if any.
pub(super) enum Haunting {
    Act(Action),
    Wander(Option<Area>),
}

/// The cells within `range` of `anchor`, for a creature `away` steps from it.
/// On the anchor's own region and level, range is king moves. Elsewhere,
/// beyond a portal or stairs, no geometry relates the two, so a cell counts
/// as within range when the creature's distance plus its route there fits:
/// a bound that never admits a cell farther than the range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Area {
    pub anchor: Location,
    pub range: u32,
    pub away: u32,
}
impl Area {
    /// Whether `at`, `steps` route steps from the creature, lies within.
    pub fn holds(&self, at: Location, steps: usize) -> bool {
        match chebyshev(at, self.anchor) {
            Some(distance) => distance <= self.range,
            None => u32::try_from(steps)
                .is_ok_and(|steps| self.away.saturating_add(steps) <= self.range),
        }
    }
    /// Whether `at` may lie within, before its route is known.
    pub fn may_hold(&self, at: Location) -> bool {
        chebyshev(at, self.anchor).is_none_or(|distance| distance <= self.range)
    }
}

/// Whether `at` is within `range` king moves of `anchor` on its level.
fn within(at: Location, anchor: Location, range: u32) -> bool {
    chebyshev(at, anchor).is_some_and(|steps| steps <= range)
}

impl Game {
    /// Give an AI creature an authored home, pack and patrol. Content
    /// configuration, before play: every cell must be one the world knows,
    /// and a patrol has at most [`crate::behavior::MAX_PATROL_POINTS`].
    pub fn configure_haunt(
        &mut self,
        actor: ActorId,
        home: Option<Location>,
        pack: Option<u32>,
        patrol: Vec<Location>,
    ) -> Result<(), crate::GameError> {
        let invalid = || crate::GameError::Rule(crate::abilities::RuleError::InvalidDefinition);
        if !self.is_ai(actor) {
            return Err(crate::GameError::UnknownActor);
        }
        if !home
            .into_iter()
            .chain(patrol.iter().copied())
            .all(|cell| self.world.knows(cell))
        {
            return Err(invalid());
        }
        let patrol = if patrol.is_empty() {
            None
        } else {
            Some(crate::behavior::Patrol::new(patrol).ok_or_else(invalid)?)
        };
        let mut candidate = self.clone();
        {
            let mut entry = candidate
                .actors
                .get_mut(&actor)
                .ok_or(crate::GameError::UnknownActor)?;
            let haunt = &mut entry.behavior.haunt;
            if home.is_some() {
                haunt.home = home;
            }
            haunt.pack = pack;
            haunt.patrol = patrol;
        }
        candidate.reconcile_awareness()?;
        *self = candidate;
        Ok(())
    }

    /// The nearest visible creature, within [`WARY_DISTANCE`], whose faction
    /// this creature's faction is wary of.
    pub(super) fn wary_source(&self, id: ActorId, view: &Observation) -> Option<Location> {
        if self.combat.relations.wary.is_empty() {
            return None;
        }
        view.visible_actors
            .iter()
            .filter(|other| {
                other.id != id
                    && other.disclosure == ActorDisclosure::Creature
                    && self
                        .actors
                        .get(&other.id)
                        .is_some_and(|actor| actor.alive())
                    && self.faction_wary(id, other.id)
            })
            .filter_map(|other| {
                let steps = chebyshev(view.location, other.location)?;
                (steps <= WARY_DISTANCE).then_some((steps, other.id, other.location))
            })
            .min()
            .map(|(_, _, at)| at)
    }

    /// The lowest-numbered visible pack-mate numbered below `id`, which it
    /// follows. A creature that sees none leads.
    fn pack_leader<'v>(
        &self,
        id: ActorId,
        pack: u32,
        view: &'v Observation,
    ) -> Option<&'v crate::observation::ActorView> {
        view.visible_actors
            .iter()
            .filter(|other| {
                other.id < id
                    && other.disclosure == ActorDisclosure::Creature
                    && self.actors.get(&other.id).is_some_and(|actor| {
                        actor.alive() && actor.behavior.haunt.pack == Some(pack)
                    })
                    && self.allied(id, other.id)
            })
            .min_by_key(|other| other.id)
    }

    /// Whether the creature stands within [`PACK_RANGE`] of the pack leader
    /// it follows.
    pub(super) fn near_pack_leader(
        &self,
        id: ActorId,
        policy: &BehaviorPolicy,
        behavior: &Behavior,
        view: &Observation,
    ) -> bool {
        policy.pack
            && behavior.haunt.pack.is_some_and(|pack| {
                self.pack_leader(id, pack, view)
                    .is_some_and(|leader| within(view.location, leader.location, PACK_RANGE))
            })
    }

    /// The first step of a remembered route to `goal`, if it can be taken.
    fn haunt_step(
        &self,
        id: ActorId,
        goal: Location,
        search: Option<&mut RouteSearch<'_>>,
    ) -> Option<Action> {
        let step = search?.route(goal).ok()?.first().copied()?;
        self.actor_translation(id, step.direction)
            .is_some()
            .then_some(Action::Move(step.direction))
    }

    /// Whether a move keeps the creature within `area`.
    pub(super) fn step_holds(&self, id: ActorId, action: &Action, area: Area) -> bool {
        let Action::Move(direction) = action else {
            return true;
        };
        self.actor_translation(id, *direction)
            .is_some_and(|(to, _)| area.holds(to, 1))
    }

    /// Keep within `range` of `anchor`: the area to wander in when the
    /// creature is inside it, otherwise a step back toward the anchor. With
    /// no known route back, `None`: it wanders as if unbounded.
    fn keep_near(
        &self,
        id: ActorId,
        ai: &mut Ai,
        at: Location,
        anchor: Location,
        range: u32,
        search: Option<&mut RouteSearch<'_>>,
    ) -> Option<Haunting> {
        let area = |away| {
            Haunting::Wander(Some(Area {
                anchor,
                range,
                away,
            }))
        };
        if let Some(away) = chebyshev(at, anchor) {
            if away <= range {
                return Some(area(away));
            }
            let action = self.haunt_step(id, anchor, search)?;
            ai.exploration_destination = None;
            return Some(Haunting::Act(action));
        }
        // Beyond a portal or stairs: measure by the remembered route.
        let search = search?;
        let route = search.route(anchor).ok()?;
        let away = u32::try_from(route.len()).ok()?;
        if away <= range {
            return Some(area(away));
        }
        let step = route.first().copied()?;
        self.actor_translation(id, step.direction)?;
        ai.exploration_destination = None;
        Some(Haunting::Act(Action::Move(step.direction)))
    }

    /// Idle movement for a creature with nothing to fight, flee, look into or
    /// rest from. A patrol comes first, then following a pack's leader, then
    /// walking back home from beyond its range.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn choose_haunt(
        &self,
        id: ActorId,
        ai: &mut Ai,
        behavior: &mut Behavior,
        policy: &BehaviorPolicy,
        resume_patrol: bool,
        view: &Observation,
        mut search: Option<&mut RouteSearch<'_>>,
    ) -> Haunting {
        let at = view.location;
        if let Some(patrol) = behavior.haunt.patrol.as_mut() {
            if resume_patrol {
                // An interrupted patrol picks up at its nearest point.
                patrol.next = patrol
                    .points
                    .iter()
                    .enumerate()
                    .min_by_key(|(index, point)| {
                        (chebyshev(at, **point).unwrap_or(u32::MAX), *index)
                    })
                    .map_or(0, |(index, _)| index as u32);
            }
            let goal = patrol.points[patrol.next as usize];
            let len = patrol.points.len() as u32;
            if at == goal {
                // Pause at the point, then make for the next.
                patrol.next = (patrol.next + 1) % len;
                patrol.walking = true;
                ai.exploration_destination = None;
                return Haunting::Act(Action::Wait);
            }
            if let Some(action) = self.haunt_step(id, goal, search.as_deref_mut()) {
                patrol.walking = true;
                ai.exploration_destination = None;
                return Haunting::Act(action);
            }
            if chebyshev(at, goal).is_some_and(|steps| steps <= 1) {
                // Something stands on the point: count it as reached.
                patrol.next = (patrol.next + 1) % len;
                patrol.walking = true;
                return Haunting::Act(Action::Wait);
            }
            // No known way there now: give it up for this turn and wander.
        }
        if ai.profile.idle != IdleBehavior::Explore {
            return Haunting::Wander(None);
        }
        if let Some(pack) = behavior.haunt.pack.filter(|_| policy.pack) {
            if let Some(leader) = self.pack_leader(id, pack, view) {
                let leader = leader.location;
                if let Some(haunting) =
                    self.keep_near(id, ai, at, leader, PACK_RANGE, search.as_deref_mut())
                {
                    return haunting;
                }
            }
        }
        // Beyond its range, as after a chase, it walks back home.
        behavior
            .haunt
            .home
            .filter(|_| policy.home_range > 0)
            .and_then(|home| self.keep_near(id, ai, at, home, policy.home_range, search))
            .unwrap_or(Haunting::Wander(None))
    }
}
