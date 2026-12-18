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
    /// reference point's target entered another region; and when an item
    /// that changed holds. An actor that changed and holds, or has a
    /// relocation footprint, needs only its peers' and its footprint's
    /// regions resident. A light that
    /// changed, or whose carrier did, needs only the regions it shines into
    /// and what observers see. The clock alone needs nothing: no region pin
    /// reads it.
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
        let mut lights_moved = false;
        for (id, change) in &actors {
            let Some(actor) = self.actors.get(id) else {
                // Removal frees pins; only users may now read a last known region.
                moved_actors.insert(*id);
                continue;
            };
            // Holds and relocation footprints aren't among the pin inputs the
            // ledger compares, so they're read whenever such an actor changed,
            // each from its own state and its peers' regions alone.
            if actor.holds.has_links() && !self.holds_resident(*id, &current) {
                return true;
            }
            if self.actors.has_relocation_footprint(id) && !self.relocation_resident(*id, &current)
            {
                return true;
            }
            if change.kept_pins(actor) {
                // Neither where it stands nor anything else it pins changed.
                continue;
            }
            let placed = change.before.as_ref().is_some_and(|before| {
                before.location == actor.location
                    && before.orientation == actor.orientation
                    && before.body == actor.body
            });
            // A light it carries may now shine somewhere else.
            lights_moved |= self.items.carries_fuel(*id);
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
            // A fuelled item may have been lit or put out where it lies.
            lights_moved |= self.items.is_fuelled(id);
            if change.before == change.after {
                continue;
            }
            let Some(item) = self.items.get(id) else {
                continue;
            };
            if point_items.contains(id) || !item.holds.is_empty() {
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
        if lights_moved && !self.lights_resident(&current) {
            return true;
        }
        // What an observer sees depends on where lights shine.
        if (points_moved || lights_moved) && !self.points_resident(&current) {
            return true;
        }
        if moved_actors.is_empty() && moved_items.is_empty() {
            return false;
        }
        !self
            .region_contributions()
            .users_resident(self, &moved_actors, &moved_items, &current)
    }

    /// Whether what the reference points require, and what their observers
    /// see and sense, is resident in `current`.
    pub(crate) fn points_resident(&self, current: &crate::RegionTransition) -> bool {
        let resident = |region| current.loaded.contains(&region);
        let need = self.point_requirements(&resident);
        need.active.is_subset(&current.active)
            && need
                .loaded
                .iter()
                .all(|r| current.loaded.contains(r) || current.active.contains(r))
    }

    /// Whether `id`'s holds hold for `current`. A hold joins its two sides'
    /// residency: each side's region is loaded, or active, when the other's
    /// is. Only the changed side's links can have changed; its peers' other
    /// links still hold.
    pub(crate) fn holds_resident(&self, id: ActorId, current: &crate::RegionTransition) -> bool {
        let Some(actor) = self.actors.get(&id) else {
            return true;
        };
        let loaded = |region| current.loaded.contains(&region) || current.active.contains(&region);
        let active = |region| current.active.contains(&region);
        let here = actor.location.region;
        actor
            .holds
            .peers()
            .filter_map(|peer| self.actor_region(peer))
            .all(|peer| loaded(peer) == loaded(here) && active(peer) == active(here))
    }

    /// Whether what `id`'s relocation footprint loads is resident in
    /// `current`. A footprint counts only for an actor in an active region.
    pub(crate) fn relocation_resident(
        &self,
        id: ActorId,
        current: &crate::RegionTransition,
    ) -> bool {
        let mut need = BTreeSet::new();
        self.relocation_loaded_from(std::iter::once(id), &current.active, &mut need);
        need.iter()
            .all(|region| current.loaded.contains(region) || current.active.contains(region))
    }

    /// Whether every region the burning lights shine into is resident in
    /// `current`.
    pub(crate) fn lights_resident(&self, current: &crate::RegionTransition) -> bool {
        self.light_required_regions()
            .iter()
            .all(|r| current.loaded.contains(r) || current.active.contains(r))
    }

    /// The actors and items reference points follow, with each followed
    /// item's carrier among the actors.
    pub(crate) fn reference_targets(&self) -> (BTreeSet<ActorId>, BTreeSet<crate::ItemId>) {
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
