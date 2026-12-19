//! Local search after a pursuer has checked the last sighting.
//! No target handle is needed: the same map and visits give the same search.
use super::Ai;
use crate::{Action, ActorId, Game, Observation};
use std::collections::{BTreeSet, VecDeque};
use tor_world::{Direction, Location};

impl Ai {
    pub(super) fn note_visit(&mut self, at: Location) {
        let count = self.visits.get(&at).copied().unwrap_or(0).saturating_add(1);
        crate::diagnostics::ai_visit_entries_copied(self.visits.copy_on_write_entries(&at));
        self.visits.insert(at, count);
    }
}

impl Game {
    /// Test a disclosed landing before committing to a horizontal destination.
    /// Marking the source as visited prevents an immediate trip back.
    pub(super) fn investigate_stairs(
        &self,
        id: ActorId,
        ai: &Ai,
        view: &Observation,
        at_lead: bool,
    ) -> Option<Action> {
        let frame = self.actors[&id].orientation;
        [Direction::Up, Direction::Down]
            .into_iter()
            .find_map(|direction| {
                if !self.world.is_stair(view.location, direction.rotated(frame))
                    || self.condition_blocks_action(id, &Action::Move(direction))
                {
                    return None;
                }
                let (to, _) = self.actor_translation(id, direction)?;
                (to != view.location
                    && (at_lead || ai.visits.get(&to).is_none())
                    && view
                        .visible_cells
                        .iter()
                        .any(|cell| cell.location == to && !cell.wall))
                .then_some(Action::Move(direction))
            })
    }

    pub(super) fn search_for_lost_target(
        &self,
        id: ActorId,
        ai: &Ai,
        view: &Observation,
        lead: Location,
    ) -> Option<Action> {
        if !self.condition_allows_voluntary_input(id) || self.actors[&id].locomotion().stationary {
            return None;
        }
        if let Some(action) = self.investigate_stairs(id, ai, view, view.location == lead) {
            return Some(action);
        }
        if ai.profile.doors {
            if let Some(door) = view
                .visible_cells
                .iter()
                .filter(|c| c.door_reachable)
                .filter_map(|c| c.door)
                .find(|d| !d.open)
            {
                return Some(Action::SetDoor {
                    door: door.id,
                    open: true,
                });
            }
        }
        // Search in body frames, including rotated passages. Only the proposed
        // first move needs physical admission. Never probe distant occupancy.
        let map = self.route_search(id).ok()?;
        let occupied = crate::ai_approach::disclosed_bodies(id, view);
        let visible: BTreeSet<_> = view.visible_cells.iter().map(|c| c.location).collect();
        let visits = |at| ai.visits.get(&at).copied().unwrap_or(0);
        let mut seen = BTreeSet::from([(view.location, self.actors[&id].orientation)]);
        let mut queue = VecDeque::new();
        for (dir, at, frame) in map.remembered_steps() {
            if !occupied.contains(&at)
                && !self.condition_blocks_action(id, &Action::Move(dir))
                && self.actor_translation(id, dir) == Some((at, frame))
                && seen.insert((at, frame))
            {
                queue.push_back((at, frame, dir, 1, visits(at)));
            }
        }
        let mut best = None;
        while let Some((at, frame, first, depth, retraced)) = queue.pop_front() {
            let exits = map.remembered_steps_from(at, frame);
            // Inspect blind bends and narrow exits before sweeping open space.
            // Avoid retracing a checked path when a fresh branch is available.
            let rank = if !visible.contains(&at) {
                0
            } else if (2..=3).contains(&exits.len()) {
                1
            } else {
                2
            };
            let score = (visits(at), retraced, rank, depth);
            if best.is_none_or(|(old, _)| score < old) {
                best = Some((score, first));
            }
            if depth < 6 {
                for (_, next, orientation) in exits {
                    if seen.len() < 96
                        && !occupied.contains(&next)
                        && seen.insert((next, orientation))
                    {
                        queue.push_back((
                            next,
                            orientation,
                            first,
                            depth + 1,
                            retraced.saturating_add(visits(next)),
                        ));
                    }
                }
            }
        }
        best.map(|(_, step)| Action::Move(step))
    }
}
