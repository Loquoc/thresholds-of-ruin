//! Judgment inside the existing stages: which visible foe to fight, how
//! frightened to be, and how to use doors and passages. Every input is a
//! disclosed fact, the creature's own state and memory, or an event it
//! witnessed. Scores are integers with stable tie-breaks and draw nothing.
//! See `docs/reference/ai.md#judgment`.
use super::group_tactics::{chebyshev, nearest, Passages};
use super::AiChoice;
use crate::behavior::{share_at_least, Behavior, BehaviorPolicy, RECENT_STRIKE_TICKS};
use crate::diagnostics::Tactic;
use crate::observation::ActorView;
use crate::perception::ActorDisclosure;
use crate::{Action, ActorId, Game, Observation};
use std::collections::BTreeSet;
use tor_world::{Direction, Location};

/// A new foe must score at least this much better to replace the current one.
pub(super) const SWITCH_MARGIN: u64 = 4;
/// Score per remembered route step to a foe.
const STEP_SCORE: u64 = 2;
/// Score for a foe that has not struck the creature in the current bout.
const UNPROVOKED_SCORE: u64 = 8;
/// Added for a foe that visibly holds no weapon that shoots: one that does
/// can strike from where it stands, so it is worth two steps of approach.
const MELEE_ONLY_SCORE: u64 = 4;
/// Fear per foe beyond even odds among visible creatures.
const ODDS_FEAR: i64 = 15;
/// The most that bad odds add to fear.
const MAX_ODDS_FEAR: i64 = 30;
/// The most that good odds take away.
const PACK_COURAGE: i64 = 15;
/// Fear from facing a foe remembered as dangerous.
const DANGEROUS_FEAR: i64 = 15;
/// Courage from standing in its own lair.
const LAIR_COURAGE: i64 = 10;
/// Courage from standing near its pack's leader.
pub(super) const PACK_LEADER_COURAGE: i64 = 10;
/// How near, in king moves, an outnumbered creature waits in a passage for
/// its target rather than approaching.
const CHOKE_RANGE: u32 = 6;
/// A keep-distance creature backs away from a target at most this near.
pub(super) const KEEP_RANGE: u32 = 3;

/// The disclosed hostiles and awake allies a creature sees, each counted once
/// however many of its body cells are visible.
pub(super) struct Odds {
    pub hostiles: usize,
    pub allies: usize,
}

impl Odds {
    /// More foes than the creature and its allies.
    pub(super) fn outnumbered(&self) -> bool {
        self.hostiles >= 2 && self.hostiles > self.allies + 1
    }
}

impl Game {
    /// Whether this creature uses doors and passages tactically. Multi-cell
    /// and rooted creatures keep ordinary movement.
    pub(super) fn uses_ground(&self, actor: ActorId) -> bool {
        self.actors.get(&actor).is_some_and(|state| {
            state.body.cells.len() == 1
                && !state.locomotion().stationary
                && state
                    .behavior_policy()
                    .is_some_and(|policy| policy.use_ground)
        })
    }

    /// How threatening a visible foe is; lower is more pressing. Route steps
    /// count most, then whether it struck the creature in the current bout,
    /// then whether it visibly holds a weapon that shoots, then how hurt it
    /// looks, weaker first.
    pub(super) fn threat_score(
        &self,
        behavior: &Behavior,
        clock: u64,
        view: &Observation,
        other: &ActorView,
        steps: Option<usize>,
    ) -> u64 {
        let steps = steps.map_or(u64::MAX / 4, |steps| steps as u64);
        let injury = view
            .combat
            .as_ref()
            .and_then(|combat| combat.actors.iter().find(|row| row.0 == other.id))
            .map_or(3, |row| match row.3 {
                crate::combat::Injury::Healthy => 3,
                crate::combat::Injury::Wounded => 2,
                crate::combat::Injury::BadlyWounded => 1,
                crate::combat::Injury::NearDeath => 0,
            });
        let struck = other
            .disclosure
            .reference()
            .and_then(|reference| behavior.foe(other.id, reference, clock))
            .is_some_and(|foe| clock < foe.last_struck.saturating_add(RECENT_STRIKE_TICKS));
        let shoots = other.worn.iter().any(|piece| piece.ranged);
        steps
            .saturating_mul(STEP_SCORE)
            .saturating_add(injury)
            .saturating_add(if struck { 0 } else { UNPROVOKED_SCORE })
            .saturating_add(if shoots { 0 } else { MELEE_ONLY_SCORE })
    }

    pub(super) fn odds(&self, actor: ActorId, view: &Observation) -> Odds {
        let mut hostiles = BTreeSet::new();
        let mut allies = BTreeSet::new();
        for row in &view.visible_actors {
            if row.id == actor {
                continue;
            }
            if self.awareness_allows_target(actor, row.id)
                && self.perceived_hostile(actor, row.id, row.disclosure)
            {
                hostiles.insert(row.id);
            } else if row.disclosure == ActorDisclosure::Creature
                && self.allied(actor, row.id)
                && !self.naturally_asleep(row.id)
            {
                allies.insert(row.id);
            }
        }
        Odds {
            hostiles: hostiles.len(),
            allies: allies.len(),
        }
    }

    /// Whether the creature remembers its engaged foe as dangerous.
    pub(super) fn engaged_foe_dangerous(
        policy: &BehaviorPolicy,
        behavior: &Behavior,
        clock: u64,
        maximum: u64,
    ) -> bool {
        policy.danger_percent > 0
            && behavior.engagement.is_some_and(|entry| {
                behavior
                    .foe(entry.target, entry.reference, clock)
                    .is_some_and(|foe| share_at_least(foe.damage, maximum, policy.danger_percent))
            })
    }

    /// The authored flee threshold moved by morale: fear left from witnessed
    /// deaths and sudden wounds, the odds in view, a dangerous foe, its own
    /// lair and its pack's leader, all scaled by how far the creature falls
    /// short of fearless.
    pub(super) fn flee_threshold(
        &self,
        actor: ActorId,
        policy: &BehaviorPolicy,
        behavior: &Behavior,
        view: &Observation,
        maximum: u64,
        base: u32,
    ) -> u32 {
        let clock = self.actor_clock(actor);
        let mut raise = i64::from(behavior.fear_at(clock));
        let odds = self.odds(actor, view);
        if odds.hostiles > 0 {
            let beyond = odds.hostiles as i64 - odds.allies as i64 - 1;
            raise += (beyond * ODDS_FEAR).clamp(-PACK_COURAGE, MAX_ODDS_FEAR);
        }
        if Self::engaged_foe_dangerous(policy, behavior, clock, maximum) {
            raise += DANGEROUS_FEAR;
        }
        if self.actors[&actor]
            .natural_rest
            .is_some_and(|rest| self.in_original_lair(view.location, rest))
        {
            raise -= LAIR_COURAGE;
        }
        if self.near_pack_leader(actor, policy, behavior, view) {
            raise -= PACK_LEADER_COURAGE;
        }
        let scaled = raise * i64::from(100 - policy.bravery.min(100)) / 100;
        (i64::from(base) + scaled).clamp(0, 100) as u32
    }

    /// An open door beside a fleeing creature, between it and the threat, that
    /// no disclosed body stands in. Closing it breaks the line of sight.
    pub(super) fn door_to_close_behind(
        &self,
        actor: ActorId,
        threat: Location,
        view: &Observation,
    ) -> Option<u64> {
        let away = chebyshev(view.location, threat).filter(|away| *away >= 2)?;
        let bodies = crate::ai_approach::disclosed_bodies(actor, view);
        view.visible_cells
            .iter()
            .filter(|cell| cell.door_reachable && !bodies.contains(&cell.location))
            .filter_map(|cell| {
                let door = cell.door.filter(|door| door.open)?;
                let nearer = chebyshev(cell.location, threat)?;
                (nearer < away).then_some((nearer, door.id))
            })
            .min()
            .map(|(_, door)| door)
    }

    /// Outnumbered, hold a doorway or corridor cell near the target so its
    /// foes must come at it there: wait in one, or step into one beside it.
    /// Beside the target, or far from it, None leaves ordinary pursuit.
    pub(super) fn hold_chokepoint(
        &self,
        actor: ActorId,
        target: ActorId,
        view: &Observation,
    ) -> Option<AiChoice> {
        let body = Self::disclosed_body(target, view);
        let away = nearest(view.location, &body);
        if away <= 1 || away > CHOKE_RANGE || !self.odds(actor, view).outnumbered() {
            return None;
        }
        let passages = Passages::new(view);
        if passages.narrow(view.location) {
            return Some(AiChoice::Tactic(Action::Wait, Tactic::ChokeHold));
        }
        let bodies = crate::ai_approach::disclosed_bodies(actor, view);
        Direction::HORIZONTAL
            .into_iter()
            .filter_map(|direction| {
                if self.condition_blocks_action(actor, &Action::Move(direction)) {
                    return None;
                }
                let (at, _) = self.actor_translation(actor, direction)?;
                let away = nearest(at, &body);
                (at.region == view.location.region
                    && passages.narrow(at)
                    && !bodies.contains(&at)
                    && away > 1
                    && !self.exposed_to_visible_hostile(actor, at, view))
                .then_some((away, direction))
            })
            .min_by_key(|(away, _)| *away)
            .map(|(_, direction)| AiChoice::Tactic(Action::Move(direction), Tactic::ChokeHold))
    }

    /// On an alert with no foe in view, wait beside the nearest visible door
    /// on the sound's side: at a disclosed cell from which the door is
    /// reached, on the creature's side of it. None when there is no such door
    /// or no known way there, so the creature investigates as usual.
    pub(super) fn ambush_beside_door(
        &self,
        actor: ActorId,
        alert: Location,
        view: &Observation,
        search: Option<&mut crate::travel::RouteSearch<'_>>,
    ) -> Option<Action> {
        let mine = chebyshev(view.location, alert)?;
        let bodies = crate::ai_approach::disclosed_bodies(actor, view);
        let spot = view
            .visible_cells
            .iter()
            .filter(|cell| cell.door.is_some())
            .filter_map(|cell| {
                let door = chebyshev(cell.location, alert)?;
                (door < mine).then_some((cell, door))
            })
            .flat_map(|(cell, door)| {
                cell.door_approaches.iter().filter_map(move |spot| {
                    let side = chebyshev(*spot, alert)?;
                    (side > door).then_some(*spot)
                })
            })
            .filter(|spot| *spot == view.location || !bodies.contains(spot))
            .filter_map(|spot| Some((chebyshev(view.location, spot)?, spot)))
            .min()
            .map(|(_, spot)| spot)?;
        if spot == view.location {
            return Some(Action::Wait);
        }
        let step = search?.route(spot).ok()?.first().copied()?;
        self.actor_translation(actor, step.direction)?;
        Some(Action::Move(step.direction))
    }
}

#[cfg(test)]
#[path = "ai_haunt_tests.rs"]
mod haunt_tests;
#[cfg(test)]
#[path = "ai_hoard_tests.rs"]
mod hoard_tests;
#[cfg(test)]
#[path = "ai_lookahead_arena_tests.rs"]
mod lookahead_tests;
#[cfg(test)]
#[path = "ai_script_tests.rs"]
mod script_tests;
#[cfg(test)]
#[path = "ai_judgment_tests.rs"]
mod tests;
