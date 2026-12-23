//! Local search after a pursuer has checked the last sighting.
//! No target handle is needed: the same map and visits give the same search.
use super::{Ai, AiChoice};
use crate::travel::RouteSearch;
use crate::{Action, ActorId, Game, Observation};
use std::collections::{BTreeSet, VecDeque};
use tor_world::{Direction, Location};

const MAX_SEARCH_STEPS: usize = 6;
const MAX_SEARCH_STATES: usize = 96;

impl Ai {
    pub(super) fn search_door(&self, view: &Observation) -> Option<Action> {
        if !self.profile.doors {
            return None;
        }
        let door = view
            .visible_cells
            .iter()
            .filter(|c| c.door_reachable)
            .filter_map(|c| c.door)
            .find(|d| !d.open)?;
        Some(Action::SetDoor {
            door: door.id,
            open: true,
        })
    }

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

    pub(super) fn lost_target_choice(
        &self,
        id: ActorId,
        ai: &mut Ai,
        view: &Observation,
        lead: Location,
        map: Option<&RouteSearch<'_>>,
    ) -> AiChoice {
        ai.note_visit(view.location);
        AiChoice::Request(
            self.search_for_lost_target(id, ai, view, lead, map)
                .unwrap_or(Action::Wait),
        )
    }

    fn search_for_lost_target(
        &self,
        id: ActorId,
        ai: &Ai,
        view: &Observation,
        lead: Location,
        map: Option<&RouteSearch<'_>>,
    ) -> Option<Action> {
        if !self.condition_allows_voluntary_input(id) || self.actors[&id].locomotion().stationary {
            return None;
        }
        if let Some(action) = self.investigate_stairs(id, ai, view, view.location == lead) {
            return Some(action);
        }
        if let Some(action) = ai.search_door(view) {
            return Some(action);
        }
        // Search in body frames, including rotated passages. Only the proposed
        // first move needs physical admission. Never probe distant occupancy.
        let map = map?;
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
            let mut exits = 0;
            for (_, next, orientation) in map.remembered_steps_from(at, frame) {
                exits += 1;
                if depth < MAX_SEARCH_STEPS
                    && seen.len() < MAX_SEARCH_STATES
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
            // Prefer unchecked paths, then blind bends and narrow exits.
            let rank = if !visible.contains(&at) {
                0
            } else if (2..=3).contains(&exits) {
                1
            } else {
                2
            };
            let score = (visits(at), retraced, rank, depth);
            // Breadth-first order guarantees that no later state can improve
            // on a completely fresh path to a cell beyond current sight.
            if score == (0, 0, 0, depth) {
                return Some(Action::Move(first));
            }
            if best.is_none_or(|(old, _)| score < old) {
                best = Some((score, first));
            }
        }
        best.map(|(_, step)| Action::Move(step))
    }
}
