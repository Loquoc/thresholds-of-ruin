//! Group tactics a creature works out alone from what it perceives: which free
//! side of its target to take, when to hold back because allies have them all,
//! and how to step clear of an ally blocking its ray. Nothing is shared or
//! saved; allies that perceive the same scene compute the same assignment.
//! See `docs/reference/ai.md#group-tactics`.
use super::AiChoice;
use crate::diagnostics::Tactic;
use crate::perception::ActorDisclosure;
use crate::{Action, ActorId, Game, Observation};
use std::collections::{BTreeMap, BTreeSet};
use tor_world::{Direction, Location};

/// Visible allies an assignment considers besides the actor itself.
pub(super) const ASSIGNMENT_ALLIES: usize = 16;

/// How near its target, in king moves, an unassigned creature holds back
/// rather than keeps approaching: farther away, the fight may well change
/// before it arrives. A creature stepping out of a doorway stays this near,
/// so it holds there instead of approaching again.
const HOLD_DISTANCE: u32 = 4;

/// Horizontal steps around a cell, in a fixed order.
const AROUND: [[i64; 3]; 8] = [
    [0, -1, 0],
    [1, -1, 0],
    [1, 0, 0],
    [1, 1, 0],
    [0, 1, 0],
    [-1, 1, 0],
    [-1, 0, 0],
    [-1, -1, 0],
];

/// Steps between two locations by king moves, if they share a region and level.
pub(super) fn chebyshev(a: Location, b: Location) -> Option<u32> {
    (a.region == b.region && a.position.z == b.position.z).then(|| {
        a.position
            .x
            .abs_diff(b.position.x)
            .max(a.position.y.abs_diff(b.position.y))
    })
}

/// Squared straight-line distance between two locations on one level, which
/// breaks ties between equally many king moves in favor of straight lines.
fn squared(a: Location, b: Location) -> Option<u64> {
    (a.region == b.region && a.position.z == b.position.z).then(|| {
        let dx = u64::from(a.position.x.abs_diff(b.position.x));
        let dy = u64::from(a.position.y.abs_diff(b.position.y));
        dx * dx + dy * dy
    })
}

/// Distance from `at` to the nearest of `cells`; unrelated cells are farthest.
pub(super) fn nearest(at: Location, cells: &BTreeSet<Location>) -> u32 {
    cells
        .iter()
        .filter_map(|cell| chebyshev(at, *cell))
        .min()
        .unwrap_or(u32::MAX)
}

/// What a sensed target's free sides mean for the actor.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum SidePlan {
    /// Head for this free side; no closer ally has it.
    Take(Location),
    /// Allies have every free side.
    HoldBack,
}

impl Game {
    /// Whether the actor's species coordinates with allies. Content switches
    /// this off with the `group_tactics` behavior field.
    pub(super) fn uses_group_tactics(&self, actor: ActorId) -> bool {
        self.actors
            .get(&actor)
            .and_then(|actor| actor.behavior_policy())
            .is_some_and(|policy| policy.group_tactics)
    }

    /// The disclosed body cells of `target`.
    pub(super) fn disclosed_body(target: ActorId, view: &Observation) -> BTreeSet<Location> {
        view.visible_actors
            .iter()
            .filter(|row| row.id == target && row.disclosure == ActorDisclosure::Creature)
            .map(|row| row.location)
            .collect()
    }

    /// Free sides of `target` and the actor's share of them. A side is a
    /// disclosed open cell that physically touches a disclosed target body
    /// cell; it is free if it holds no disclosed body. Claimants are the actor
    /// and visible allies not yet beside the target, except allies that are
    /// rooted or visibly asleep and so will not come. Each takes the nearest
    /// side left, nearest pair first. Distance is
    /// king moves, then squared straight-line distance, between disclosed
    /// positions; remaining ties go by identity and then side. Allies that
    /// see the same scene therefore agree.
    ///
    /// None when the policy does not apply: group tactics are off, or the
    /// actor spans several cells, is rooted, is already beside the target, or
    /// sees no open side at all.
    pub(super) fn side_plan(
        &self,
        actor: ActorId,
        target: ActorId,
        view: &Observation,
    ) -> Option<SidePlan> {
        let owner = self.actors.get(&actor)?;
        if !self.uses_group_tactics(actor)
            || owner.body.cells != [[0, 0, 0]]
            || owner.locomotion().stationary
        {
            return None;
        }
        let body = Self::disclosed_body(target, view);
        if body.is_empty() || nearest(view.location, &body) <= 1 {
            return None;
        }
        let open: BTreeSet<Location> = view
            .visible_cells
            .iter()
            .filter(|cell| !cell.wall)
            .map(|cell| cell.location)
            .collect();
        let touching: BTreeSet<Location> = body
            .iter()
            .flat_map(|cell| {
                AROUND
                    .iter()
                    .filter_map(|delta| self.melee_neighbor_frame(*cell, *delta))
            })
            .map(|(side, _)| side)
            .filter(|side| open.contains(side) && !body.contains(side))
            .collect();
        if touching.is_empty() {
            return None;
        }
        let bodies = crate::ai_approach::disclosed_bodies(actor, view);
        let sides: BTreeSet<Location> = touching.difference(&bodies).copied().collect();
        // Each ally's nearest disclosed body cell to the target stands for it.
        let mut allies: BTreeMap<ActorId, Location> = BTreeMap::new();
        for row in &view.visible_actors {
            if row.id == actor
                || row.id == target
                || row.disclosure != ActorDisclosure::Creature
                || !self.allied(actor, row.id)
                || self.naturally_asleep(row.id)
                || self
                    .actors
                    .get(&row.id)
                    .is_none_or(|ally| ally.locomotion().stationary)
            {
                continue;
            }
            allies
                .entry(row.id)
                .and_modify(|at| {
                    if nearest(row.location, &body) < nearest(*at, &body) {
                        *at = row.location;
                    }
                })
                .or_insert(row.location);
        }
        let mut members: Vec<(u32, ActorId, Location)> = allies
            .into_iter()
            .map(|(id, at)| (nearest(at, &body), id, at))
            .filter(|(distance, _, _)| *distance > 1)
            .collect();
        members.sort_unstable();
        members.truncate(ASSIGNMENT_ALLIES);
        members.push((nearest(view.location, &body), actor, view.location));
        let mut pairs: Vec<(u32, u64, ActorId, Location)> = members
            .iter()
            .flat_map(|(_, id, at)| {
                sides.iter().map(move |side| {
                    (
                        chebyshev(*at, *side).unwrap_or(u32::MAX),
                        squared(*at, *side).unwrap_or(u64::MAX),
                        *id,
                        *side,
                    )
                })
            })
            .collect();
        pairs.sort_unstable();
        let mut placed = BTreeSet::new();
        let mut taken = BTreeSet::new();
        for (_, _, id, side) in pairs {
            if placed.contains(&id) || taken.contains(&side) {
                continue;
            }
            if id == actor {
                return Some(SidePlan::Take(side));
            }
            placed.insert(id);
            taken.insert(side);
        }
        Some(SidePlan::HoldBack)
    }

    /// The first step toward an assigned free side. An occupant on that step
    /// gets the same bounded detour as ordinary pursuit. None when the side
    /// has no known route, so ordinary pursuit decides.
    pub(super) fn approach_side(
        &self,
        actor: ActorId,
        ai: &mut super::Ai,
        view: &Observation,
        side: Location,
        search: Option<&mut crate::travel::RouteSearch<'_>>,
    ) -> Option<AiChoice> {
        let step = search?.route(side).ok()?.first().copied()?;
        if self.actor_translation(actor, step.direction).is_some() {
            ai.note_visit(view.location);
            return Some(AiChoice::Tactic(
                Action::Move(step.direction),
                Tactic::SideApproach,
            ));
        }
        if self.step_refusal(actor, step.direction) != crate::GameError::Occupied {
            return None;
        }
        let mut occupied = crate::ai_approach::disclosed_bodies(actor, view);
        occupied.insert(step.destination);
        Some(
            self.pursuit_detour(actor, side, &occupied)
                .map_or(AiChoice::Blocked, |direction| {
                    AiChoice::Tactic(Action::Move(direction), Tactic::SideApproach)
                }),
        )
    }

    /// Hold back near a target whose every free side an ally has. A creature
    /// standing in a passage that others may need, a doorway or corridor cell
    /// or the cell at its mouth, steps aside into open floor that is neither,
    /// still near the target but not beside it, and with a line to it through
    /// disclosed open floor, so that it can still watch the fight. Otherwise
    /// it waits. Far from the target, None keeps approaching.
    pub(super) fn hold_back(
        &self,
        actor: ActorId,
        target: ActorId,
        view: &Observation,
    ) -> Option<AiChoice> {
        let body = Self::disclosed_body(target, view);
        if nearest(view.location, &body) > HOLD_DISTANCE {
            return None;
        }
        let passages = Passages::new(view);
        if passages.in_the_way(view.location) {
            let bodies = crate::ai_approach::disclosed_bodies(actor, view);
            let step = Direction::HORIZONTAL
                .into_iter()
                .filter_map(|direction| {
                    if self.condition_blocks_action(actor, &Action::Move(direction)) {
                        return None;
                    }
                    let (at, _) = self.actor_translation(actor, direction)?;
                    let away = nearest(at, &body);
                    (at.region == view.location.region
                        && passages.open.contains(&at)
                        && !bodies.contains(&at)
                        && !passages.in_the_way(at)
                        && away > 1
                        && away <= HOLD_DISTANCE
                        && body.iter().any(|cell| passages.clear_line(at, *cell))
                        && !self.exposed_to_visible_hostile(actor, at, view))
                    .then_some((away, direction))
                })
                .min_by_key(|(away, _)| *away);
            if let Some((_, direction)) = step {
                return Some(AiChoice::Tactic(Action::Move(direction), Tactic::HoldBack));
            }
        }
        Some(AiChoice::Tactic(Action::Wait, Tactic::HoldBack))
    }
}

/// Disclosed floor and walls, and which floor is a passage others may need.
/// Undisclosed cells are neither, so the edge of sight is not a passage.
pub(super) struct Passages {
    open: BTreeSet<Location>,
    walls: BTreeSet<Location>,
}

impl Passages {
    /// North, east, south and west, so opposite sides are two apart.
    const ORTHOGONAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

    pub(super) fn new(view: &Observation) -> Self {
        let (walls, open) = view
            .visible_cells
            .iter()
            .partition::<Vec<_>, _>(|cell| cell.wall);
        Self {
            open: open.into_iter().map(|cell| cell.location).collect(),
            walls: walls.into_iter().map(|cell| cell.location).collect(),
        }
    }

    fn orthogonal(at: Location) -> [Option<Location>; 4] {
        Self::ORTHOGONAL.map(|[dx, dy]| {
            Some(Location {
                region: at.region,
                position: tor_world::Position {
                    x: at.position.x.checked_add(dx)?,
                    y: at.position.y.checked_add(dy)?,
                    ..at.position
                },
            })
        })
    }

    /// A doorway or corridor cell: open floor between disclosed walls on
    /// opposite sides.
    pub(super) fn narrow(&self, at: Location) -> bool {
        let wall =
            Self::orthogonal(at).map(|next| next.is_some_and(|next| self.walls.contains(&next)));
        self.open.contains(&at) && ((wall[0] && wall[2]) || (wall[1] && wall[3]))
    }

    /// Whether every cell strictly between `from` and `to`, along the ray
    /// raster, is disclosed open floor in their shared region and level.
    fn clear_line(&self, from: Location, to: Location) -> bool {
        if from.region != to.region || from.position.z != to.position.z {
            return false;
        }
        let offset = [
            to.position.x.checked_sub(from.position.x),
            to.position.y.checked_sub(from.position.y),
        ];
        let [Some(dx), Some(dy)] = offset else {
            return false;
        };
        let Some(mut ray) = tor_world::RayTrajectory::new([dx, dy, 0]) else {
            return false;
        };
        let steps = dx.unsigned_abs().max(dy.unsigned_abs());
        let mut at = from.position;
        (1..steps).all(|_| {
            let [sx, sy, _] = ray.advance();
            let (Some(x), Some(y)) = (at.x.checked_add(sx), at.y.checked_add(sy)) else {
                return false;
            };
            at = tor_world::Position { x, y, ..at };
            self.open.contains(&Location {
                region: from.region,
                position: at,
            })
        })
    }

    /// A narrow cell or the mouth of one.
    fn in_the_way(&self, at: Location) -> bool {
        self.narrow(at)
            || Self::orthogonal(at)
                .into_iter()
                .flatten()
                .any(|next| self.narrow(next))
    }
}

#[cfg(test)]
#[path = "ai_group_tactics_tests.rs"]
mod tests;
