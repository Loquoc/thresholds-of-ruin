//! Whether a transaction may need regions that aren't resident.
//!
//! Inside a transaction residency only grows. Regions nothing pins any more
//! are released on the host's coarse schedule, not when the pin goes. A
//! committed game's resident regions hold every pin, so a transaction can
//! need a new region only through a pin it changed. The actor ledger says
//! which writes changed one: an actor whose placement and pinned fields are
//! as committed is skipped without reading its pins. One that changed has
//! only its own row built; the index of who reads whom is consulted only
//! when something now stands outside the active regions, since a pin on it
//! can ask no more than active. Everything else the settlement reads is
//! checked as a whole.

use crate::{ActorId, Game, ItemLocation, ReferenceTarget};
use std::collections::BTreeSet;

impl Game {
    /// Whether this transaction may need a region that isn't resident. Only
    /// `false` is a promise: every pin it could have changed names resident
    /// regions, so the host need not settle residency at all.
    ///
    /// It reads what changed since [`Game::mark_residency_settled`]. It
    /// answers `true` before the first mark; when the geometry, faction
    /// hostility, frozen regions, reference points or floor activation
    /// changed; when a region boundary or transition is pending; when a
    /// reference point's target entered another region; and when an actor or
    /// item that changed holds, has a relocation footprint, or carries or is a
    /// light. The clock alone needs nothing: no region pin reads it.
    pub fn residency_may_grow(&self) -> bool {
        if self.region_transition_pending()
            || self.population_entry_pending()
            || self.preparation_region_boundary.is_some()
            || self.light_region_boundary.is_some()
            || self.trap_region_boundary.is_some()
        {
            return true;
        }
        let Some((actors, items)) = self.changes_since_residency() else {
            return true;
        };
        let current = self.current_regions();
        if self
            .retrieval_source_region()
            .is_some_and(|region| !current.loaded.contains(&region))
        {
            return true;
        }
        let (point_actors, point_items) = self.reference_targets();
        // Owners whose users the index must answer for: those that now stand
        // somewhere not active. Where every region they stand in is active,
        // no user's pin on them can need more.
        let mut moved_actors = BTreeSet::new();
        let mut moved_items = BTreeSet::new();
        let mut points_moved = false;
        for (id, change) in &actors {
            let Some(actor) = self.actors.get(id) else {
                // Removal frees pins; only users may now read a last known region.
                moved_actors.insert(*id);
                continue;
            };
            let placed = change.before.as_ref().is_some_and(|before| {
                before.location == actor.location
                    && before.orientation == actor.orientation
                    && before.body == actor.body
            });
            if placed && !change.pins {
                // Neither where it stands nor anything else it pins changed.
                continue;
            }
            if self.actors.has_relocation_footprint(id)
                || actor.holds.has_links()
                || self.items.carries_fuel(*id)
            {
                return true;
            }
            if point_actors.contains(id)
                && change
                    .before
                    .as_ref()
                    .is_none_or(|before| before.location.region != actor.location.region)
            {
                // An observer entering a region moves its horizon.
                return true;
            }
            points_moved |=
                point_actors.contains(id) || self.combat.input_boundaries.contains_key(id);
            if !self.actor_pins_resident(*id, &current) {
                return true;
            }
            if !placed && !self.body_regions(*id).is_subset(&current.active) {
                moved_actors.insert(*id);
            }
        }
        for (id, change) in &items {
            if change.before == change.after {
                continue;
            }
            let Some(item) = self.items.get(id) else {
                continue;
            };
            if point_items.contains(id) || self.items.is_fuelled(id) || !item.holds.is_empty() {
                return true;
            }
            let region = match item.location {
                ItemLocation::Ground(at) => Some(at.region),
                ItemLocation::Carried(carrier) => self.actor_region(carrier),
            };
            if !region.is_some_and(|region| current.active.contains(&region)) {
                moved_items.insert(*id);
            }
        }
        if points_moved {
            let resident = |region| current.loaded.contains(&region);
            let need = self.point_requirements(&resident);
            let loaded =
                |r: &crate::RegionId| current.loaded.contains(r) || current.active.contains(r);
            if !need.active.is_subset(&current.active) || !need.loaded.iter().all(loaded) {
                return true;
            }
        }
        if moved_actors.is_empty() && moved_items.is_empty() {
            return false;
        }
        !self
            .region_contributions()
            .users_resident(self, &moved_actors, &moved_items, &current)
    }

    /// The actors and items reference points follow, with each followed
    /// item's carrier among the actors.
    fn reference_targets(&self) -> (BTreeSet<ActorId>, BTreeSet<crate::ItemId>) {
        let mut actors = BTreeSet::new();
        let mut items = BTreeSet::new();
        for point in self.lifecycle.reference_points() {
            match point.target {
                ReferenceTarget::Actor(id) => {
                    actors.insert(id);
                }
                ReferenceTarget::Item(id) => {
                    items.insert(id);
                    if let Some(ItemLocation::Carried(carrier)) =
                        self.items.get(&id).map(|item| item.location)
                    {
                        actors.insert(carrier);
                    }
                }
                ReferenceTarget::Location(_) => {}
            }
        }
        (actors, items)
    }

    /// Whether every pin, apart from optional links not yet resident, holds
    /// for the resident regions together with `proposed`: what a game that
    /// [`Game::residency_may_grow`] cleared must satisfy. For debug checks;
    /// it settles every pin.
    pub fn residency_holds(&self, proposed: &crate::RegionTransition) -> bool {
        self.residency_settled(proposed) == self.current_regions()
    }

    /// What [`Game::residency_holds`] settles: `proposed` grown until every
    /// pin holds, keeping the resident regions as a transaction does.
    pub fn residency_settled(&self, proposed: &crate::RegionTransition) -> crate::RegionTransition {
        let current = self.current_regions();
        let resident = |region| current.loaded.contains(&region);
        self.settle_keeping(
            proposed,
            &current,
            &mut crate::streaming::PinCache::default(),
            &resident,
        )
    }
}

#[cfg(test)]
#[path = "residency_tests.rs"]
mod tests;
