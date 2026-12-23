//! Conservative avoidance of disclosed nonhostiles and walls before a target.
//! Alternatives require a complete canonical disclosed prefix, not merely an
//! absence of a veto. No hidden collisions, downstream hits or reflections.
use super::*;
use crate::abilities::FlightAim;
use crate::perception::ActorDisclosure;
use std::collections::{BTreeMap, BTreeSet};

const ALTERNATE_TARGET_CELLS: usize = 16;

/// Only a canonical, monotone primary prefix can produce a definite veto.
/// This inclusive box is a negative bound, not a proof that a flight is clear.
pub(super) fn within_canonical_primary_box(
    origin: Location,
    target: Location,
    location: Location,
) -> bool {
    origin.region == target.region
        && location.region == origin.region
        && [
            (origin.position.x, target.position.x, location.position.x),
            (origin.position.y, target.position.y, location.position.y),
            (origin.position.z, target.position.z, location.position.z),
        ]
        .into_iter()
        .all(|(a, b, value)| (a.min(b)..=a.max(b)).contains(&value))
}

/// The aim at a body offset: a step direction along a straight line or
/// diagonal, otherwise the cell itself.
fn aim_at(offset: [i32; 3]) -> Option<FlightAim> {
    let distance = offset.iter().map(|n| n.unsigned_abs()).max().unwrap_or(0);
    if distance > 0
        && offset
            .iter()
            .all(|n| *n == 0 || n.unsigned_abs() == distance)
    {
        let direction = Direction::from_delta(offset.map(|n| i64::from(n.signum())))?;
        let direction = crate::abilities::StepDirection::try_from(direction).ok()?;
        Some(FlightAim::from(direction))
    } else {
        Some(FlightAim::Cell { offset })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PrefixEvidence {
    Unknown,
    Clear,
    Intercepted,
    Obstructed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DisclosedFlightCell {
    location: Location,
    wall: bool,
}

struct DisclosedFlightChart {
    origin: Location,
    orientation: u8,
    nonhostile: BTreeSet<Location>,
    occurrences: BTreeMap<[i32; 3], Option<DisclosedFlightCell>>,
    offsets: BTreeMap<Location, BTreeSet<[i32; 3]>>,
}

impl DisclosedFlightChart {
    fn target_offset(&self, target: Location) -> Option<[i32; 3]> {
        if target.region != self.origin.region {
            return None;
        }
        let offset = tor_world::rotate_vector(
            tor_world::inverse_rotation(self.orientation),
            [
                i64::from(target.position.x) - i64::from(self.origin.position.x),
                i64::from(target.position.y) - i64::from(self.origin.position.y),
                i64::from(target.position.z) - i64::from(self.origin.position.z),
            ],
        );
        Some([
            i32::try_from(offset[0]).ok()?,
            i32::try_from(offset[1]).ok()?,
            i32::try_from(offset[2]).ok()?,
        ])
    }

    fn assess(&self, target: Location, aim: FlightAim, range: Option<u16>) -> PrefixEvidence {
        self.assess_from([0; 3], target, aim, range)
    }

    /// [`Self::assess`] for a flight from `shift`, a body offset from the
    /// chart's origin, through the same disclosed occurrences.
    fn assess_from(
        &self,
        shift: [i32; 3],
        target: Location,
        aim: FlightAim,
        range: Option<u16>,
    ) -> PrefixEvidence {
        let Some(absolute) = self.target_offset(target) else {
            return PrefixEvidence::Unknown;
        };
        let (Some(x), Some(y), Some(z)) = (
            absolute[0].checked_sub(shift[0]),
            absolute[1].checked_sub(shift[1]),
            absolute[2].checked_sub(shift[2]),
        ) else {
            return PrefixEvidence::Unknown;
        };
        let target_offset = [x, y, z];
        let distance = target_offset
            .iter()
            .map(|n| n.unsigned_abs())
            .max()
            .unwrap_or(0);
        if distance < 2 || range.is_some_and(|limit| distance > u32::from(limit)) {
            return PrefixEvidence::Unknown;
        }
        match aim {
            FlightAim::Cell { offset } if offset != target_offset => {
                return PrefixEvidence::Unknown
            }
            FlightAim::Direction { .. }
                if target_offset
                    .iter()
                    .zip(aim.vector())
                    .any(|(v, d)| i64::from(*v) != i64::from(d) * i64::from(distance)) =>
            {
                return PrefixEvidence::Unknown
            }
            _ => {}
        }
        if self
            .offsets
            .get(&target)
            .is_some_and(|offsets| offsets.iter().any(|at| *at != absolute))
        {
            return PrefixEvidence::Unknown;
        }
        // Every step of a proven canonical prefix needs a distinct disclosed
        // occurrence. Bound proof work by knowledge, not an invented ray range.
        if u64::from(distance) > self.occurrences.len() as u64 {
            return PrefixEvidence::Unknown;
        }
        let Some(mut trajectory) = tor_world::RayTrajectory::new(aim.vector()) else {
            return PrefixEvidence::Unknown;
        };
        let mut at = shift;
        let mut intercepted = false;
        let mut obstructed = false;
        for step in 1..=distance {
            let delta = trajectory.advance();
            for axis in 0..3 {
                let Some(next) = at[axis].checked_add(delta[axis]) else {
                    return PrefixEvidence::Unknown;
                };
                at[axis] = next;
            }
            let Some(Some(cell)) = self.occurrences.get(&at) else {
                return PrefixEvidence::Unknown;
            };
            // A target reported inside a wall is conflicting evidence, not a
            // useful obstruction. Never stop at an earlier veto: the entire
            // nominal prefix must remain canonical and disclosed.
            if step == distance && cell.wall {
                return PrefixEvidence::Unknown;
            }
            if step < distance {
                obstructed |= cell.wall;
                intercepted |= self.nonhostile.contains(&cell.location);
            }
        }
        if at != absolute {
            PrefixEvidence::Unknown
        } else if obstructed {
            PrefixEvidence::Obstructed
        } else if intercepted {
            PrefixEvidence::Intercepted
        } else {
            PrefixEvidence::Clear
        }
    }
}

impl Game {
    fn disclosed_flight_chart(
        &self,
        actor: ActorId,
        target: ActorId,
        sight: &[tor_world::SightCell],
        view: &crate::Observation,
    ) -> Option<DisclosedFlightChart> {
        let origin = self.actors.get(&actor)?;
        // Alias evidence is needed only for this target's disclosed body cells;
        // the occurrence chart below still includes every disclosed prefix cell.
        let target_locations: BTreeSet<_> = view
            .visible_actors
            .iter()
            .filter(|row| row.id == target && row.disclosure == ActorDisclosure::Creature)
            .map(|row| row.location)
            .collect();
        let nonhostile = view
            .visible_actors
            .iter()
            .filter(|row| {
                row.id != actor
                    && row.id != target
                    && row.disclosure == ActorDisclosure::Creature
                    && !self.perceived_hostile(actor, row.id, row.disclosure)
            })
            .map(|row| row.location)
            .collect();
        let disclosed: BTreeMap<_, Option<bool>> =
            view.visible_cells
                .iter()
                .fold(BTreeMap::new(), |mut map, cell| {
                    map.entry((cell.location, cell.frame))
                        .and_modify(|wall| {
                            if *wall != Some(cell.wall) {
                                *wall = None;
                            }
                        })
                        .or_insert(Some(cell.wall));
                    map
                });
        let mut occurrences = BTreeMap::new();
        let mut offsets: BTreeMap<Location, BTreeSet<[i32; 3]>> = BTreeMap::new();
        for cell in sight.iter().filter(|cell| cell.physical) {
            let Some(&shown_wall) = disclosed.get(&(cell.location, cell.rotation)) else {
                continue;
            };
            let Some(x) = cell.offset.x.checked_add(origin.body.eye[0]) else {
                continue;
            };
            let Some(y) = cell.offset.y.checked_add(origin.body.eye[1]) else {
                continue;
            };
            let Some(z) = cell.offset.z.checked_add(origin.body.eye[2]) else {
                continue;
            };
            let body_offset = [x, y, z];
            if target_locations.contains(&cell.location) {
                offsets
                    .entry(cell.location)
                    .or_default()
                    .insert(body_offset);
            }
            let delta = tor_world::rotate_vector(origin.orientation, body_offset.map(i64::from));
            let canonical = cell.rotation == origin.orientation
                && cell.location.region == origin.location.region
                && [
                    i64::from(cell.location.position.x),
                    i64::from(cell.location.position.y),
                    i64::from(cell.location.position.z),
                ] == [
                    i64::from(origin.location.position.x) + delta[0],
                    i64::from(origin.location.position.y) + delta[1],
                    i64::from(origin.location.position.z) + delta[2],
                ];
            let witness = shown_wall
                .filter(|_| canonical)
                .map(|wall| DisclosedFlightCell {
                    location: cell.location,
                    wall,
                });
            occurrences
                .entry(body_offset)
                .and_modify(|prior| {
                    if *prior != witness {
                        *prior = None;
                    }
                })
                .or_insert(witness);
        }
        Some(DisclosedFlightChart {
            origin: origin.location,
            orientation: origin.orientation,
            nonhostile,
            occurrences,
            offsets,
        })
    }

    pub(super) fn ai_disclosed_flight_aim(
        &self,
        actor: ActorId,
        target: ActorId,
        sight: &[tor_world::SightCell],
        view: &crate::Observation,
        range: u16,
    ) -> Option<FlightAim> {
        self.ai_disclosed_flight_aim_with_range(actor, target, sight, view, Some(range))
    }

    /// None selects an observed bearing without imposing a gameplay range.
    /// First-body physics, not this knowledge-only planner, owns stopping.
    pub(super) fn ai_disclosed_flight_aim_with_range(
        &self,
        actor: ActorId,
        target: ActorId,
        sight: &[tor_world::SightCell],
        view: &crate::Observation,
        range: Option<u16>,
    ) -> Option<FlightAim> {
        let origin = self.actors.get(&actor)?;
        // Keep the legacy first-row geometry and no-aim behavior unchanged.
        let aim = disclosed_flight_aim_with_range(target, sight, view, origin.body.eye, range)?;
        let primary = view
            .visible_actors
            .iter()
            .find(|row| row.id == target && row.disclosure == ActorDisclosure::Creature)?
            .location;
        // Only disclosed bodies or walls inside this primary's canonical box
        // can produce a definite veto. Check every body row, not just anchors
        // or row-relative portal coordinates. Ambiguous/folded prefixes retain
        // the original aim; this negative bound does not certify safety.
        if !view.visible_actors.iter().any(|row| {
            row.id != actor
                && row.id != target
                && row.disclosure == ActorDisclosure::Creature
                && !self.perceived_hostile(actor, row.id, row.disclosure)
                && within_canonical_primary_box(origin.location, primary, row.location)
        }) && !view.visible_cells.iter().any(|cell| {
            cell.wall && within_canonical_primary_box(origin.location, primary, cell.location)
        }) {
            return Some(aim);
        }
        let chart = self.disclosed_flight_chart(actor, target, sight, view)?;
        if !matches!(
            chart.assess(primary, aim, range),
            PrefixEvidence::Intercepted | PrefixEvidence::Obstructed
        ) {
            return Some(aim);
        }
        // Only a definite old-path veto permits a new choice. Unique disclosed
        // locations have canonical order, independent of duplicate body rows.
        let alternatives: BTreeSet<_> = view
            .visible_actors
            .iter()
            .filter(|row| {
                row.id == target
                    && row.disclosure == ActorDisclosure::Creature
                    && row.location != primary
            })
            .map(|row| row.location)
            .collect();
        for location in alternatives.into_iter().take(ALTERNATE_TARGET_CELLS) {
            let Some(offset) = chart.target_offset(location) else {
                continue;
            };
            let Some(alternative) = aim_at(offset) else {
                continue;
            };
            if chart.assess(location, alternative, range) == PrefixEvidence::Clear {
                return Some(alternative);
            }
        }
        None
    }

    /// One legal sidestep that clears a funded ray's line to `target` when a
    /// disclosed nonhostile body, and no wall, vetoes every bearing from here.
    /// The new line must be proven clear through cells disclosed now, from a
    /// disclosed open cell in this region that no disclosed body holds and
    /// that touches no disclosed hostile. Only an upright single-cell actor
    /// with group tactics on, in an unfolded chart, qualifies.
    pub(super) fn ai_line_clearing_step(
        &self,
        actor: ActorId,
        target: ActorId,
        sight: &[tor_world::SightCell],
        view: &crate::Observation,
    ) -> Option<Direction> {
        let creature = self.creature(actor)?;
        let origin = self.actors.get(&actor)?;
        if !self.uses_group_tactics(actor)
            || origin.body.cells != [[0, 0, 0]]
            || origin.locomotion().stationary
            || tor_world::rotate_vector(origin.orientation, [0, 0, 1]) != [0, 0, 1]
        {
            return None;
        }
        let costs = creature.costs();
        let rules = creature.build().ruleset();
        let range = creature
            .derived()
            .abilities
            .iter()
            .filter_map(|id| rules.ability(id))
            .filter(|definition| {
                definition.ai.hostile && definition.invocation.is_directional_ray()
            })
            .filter(|definition| {
                definition.cost.as_ref().is_none_or(|cost| {
                    let available = costs.available(cost.resource);
                    let maximum = costs.resources().maximum(cost.resource);
                    cost.start
                        .checked_add(cost.resolution)
                        .is_some_and(|total| available >= total)
                        && u64::from(available) * 100
                            >= u64::from(maximum)
                                * u64::from(definition.ai.minimum_resource_percent)
                })
            })
            .filter_map(|definition| match definition.reach {
                crate::rules::Reach::Sight { range } => Some(range),
                _ => None,
            })
            .max()?;
        if self
            .ai_disclosed_flight_aim(actor, target, sight, view, range)
            .is_some()
        {
            return None;
        }
        let aim =
            disclosed_flight_aim_with_range(target, sight, view, origin.body.eye, Some(range))?;
        let primary = view
            .visible_actors
            .iter()
            .find(|row| row.id == target && row.disclosure == ActorDisclosure::Creature)?
            .location;
        let chart = self.disclosed_flight_chart(actor, target, sight, view)?;
        if chart.assess(primary, aim, Some(range)) != PrefixEvidence::Intercepted {
            return None;
        }
        let absolute = chart.target_offset(primary)?;
        let open: BTreeSet<Location> = view
            .visible_cells
            .iter()
            .filter(|cell| !cell.wall)
            .map(|cell| cell.location)
            .collect();
        let bodies = crate::ai_approach::disclosed_bodies(actor, view);
        Direction::HORIZONTAL.into_iter().find(|direction| {
            if self.condition_blocks_action(actor, &Action::Move(*direction)) {
                return false;
            }
            let Some((at, orientation)) = self.actor_translation(actor, *direction) else {
                return false;
            };
            if at.region != origin.location.region
                || orientation != origin.orientation
                || !open.contains(&at)
                || bodies.contains(&at)
                || self.exposed_to_visible_hostile(actor, at, view)
            {
                return false;
            }
            let delta = tor_world::rotate_vector(
                tor_world::inverse_rotation(origin.orientation),
                [
                    i64::from(at.position.x) - i64::from(origin.location.position.x),
                    i64::from(at.position.y) - i64::from(origin.location.position.y),
                    i64::from(at.position.z) - i64::from(origin.location.position.z),
                ],
            );
            let (Ok(x), Ok(y), Ok(z)) = (
                i32::try_from(delta[0]),
                i32::try_from(delta[1]),
                i32::try_from(delta[2]),
            ) else {
                return false;
            };
            let shift = [x, y, z];
            let Some(aim) = aim_at([absolute[0] - x, absolute[1] - y, absolute[2] - z]) else {
                return false;
            };
            chart.assess_from(shift, primary, aim, Some(range)) == PrefixEvidence::Clear
        })
    }

    // Compatibility predicate retained for focused primary-veto regression tests.
    #[cfg(test)]
    pub(super) fn disclosed_nonhostile_interception(
        &self,
        actor: ActorId,
        target: ActorId,
        aim: FlightAim,
        sight: &[tor_world::SightCell],
        view: &crate::Observation,
        range: u16,
    ) -> bool {
        let Some(primary) = view
            .visible_actors
            .iter()
            .find(|row| row.id == target && row.disclosure == ActorDisclosure::Creature)
        else {
            return false;
        };
        let Some(origin) = self.actors.get(&actor) else {
            return false;
        };
        if primary.location.region != origin.location.region {
            return false;
        }
        if !view.visible_actors.iter().any(|row| {
            row.id != actor
                && row.id != target
                && row.disclosure == ActorDisclosure::Creature
                && !self.perceived_hostile(actor, row.id, row.disclosure)
        }) {
            return false;
        }
        let Some(chart) = self.disclosed_flight_chart(actor, target, sight, view) else {
            return false;
        };
        chart.assess(primary.location, aim, Some(range)) == PrefixEvidence::Intercepted
    }
}
