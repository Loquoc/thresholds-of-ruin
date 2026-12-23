//! Hoarding: a greedy creature carries the gold it collects to its home,
//! leaves it there, and fights a foe that comes near the hoard rather than
//! go after other gold. The hoard is the creature's home cell, a fact about
//! the creature itself; the gold it carries is its own inventory.
use super::Ai;
use crate::behavior::Disposition;

use crate::{Action, ActorId, CurrencyKind, Game, ItemLocation, Observation};
use tor_world::Location;

/// A greedy hoarder fights a foe it sees within this many king moves of its
/// hoard, even with other gold in view.
pub(crate) const HOARD_GUARD: u32 = 4;

impl Game {
    /// Where a creature hoards its gold, if it does: the home of a greedy
    /// creature that collects gold and hoards.
    pub(crate) fn hoard(&self, actor: ActorId) -> Option<Location> {
        let creature = self.actors.get(&actor)?;
        let policy = creature.behavior_policy()?;
        (policy.disposition == Disposition::Greedy && policy.gold && policy.hoard)
            .then_some(creature.behavior.haunt.home)
            .flatten()
    }

    /// Whether `at` lies near the creature's hoard.
    pub(super) fn near_hoard(&self, actor: ActorId, at: Location) -> bool {
        self.hoard(actor).is_some_and(|hoard| {
            super::group_tactics::chebyshev(at, hoard).is_some_and(|d| d <= HOARD_GUARD)
        })
    }

    /// Idle work for a hoarder carrying gold: leave it on the hoard, or take
    /// a step home. Nothing when it carries none or cannot get there.
    pub(super) fn choose_hoarding(
        &self,
        id: ActorId,
        ai: &mut Ai,
        view: &Observation,
        route: &mut impl FnMut(Location) -> Option<Vec<crate::TravelStep>>,
    ) -> Option<AiHoarding> {
        let hoard = self.hoard(id)?;
        let gold = self
            .items
            .at(ItemLocation::Carried(id))
            .into_iter()
            .find(|item| {
                self.items
                    .get(item)
                    .is_some_and(|item| item.spec.currency == Some(CurrencyKind::Gold))
            })?;
        if self.exposed_to_visible_hostile(id, view.location, view) {
            return None;
        }
        if view.location == hoard {
            let drop = Action::Drop {
                item: gold,
                quantity: None,
            };
            return (!self.condition_blocks_action(id, &drop)).then_some(AiHoarding::Drop(drop));
        }
        let step = route(hoard)?.first().copied()?;
        let (at, _) = self.actor_translation(id, step.direction)?;
        if self.exposed_to_visible_hostile(id, at, view) {
            return None;
        }
        ai.exploration_destination = None;
        Some(AiHoarding::Step(Action::Move(step.direction)))
    }
}

/// What the hoarding stage chose.
pub(super) enum AiHoarding {
    Drop(Action),
    Step(Action),
}
