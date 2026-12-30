//! Deterministic rigid cell bodies. Motion is expressed in the persistent body
//! frame, so portal transitions transform vectors without rounding or facing.
use crate::{ActorId, Game, GameError, ItemId, ItemLocation};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;
use tor_world::{compose_rotation, inverse_rotation, rotate_vector, Direction, Location, RegionId};

pub const CELL: i64 = 65_536;
pub const ACCELERATION: i64 = 16;
pub const TERMINAL: i64 = 8_192;

/// Resolve all paths through portal topology and retain each cell's body frame.
/// Both uncached rules and the derived occupancy index use this same resolver.
pub(crate) fn resolve_body(
    world: &tor_world::World,
    at: Location,
    frame: u8,
    body: &BodySpec,
) -> Option<Vec<(Location, u8)>> {
    crate::diagnostics::body_cells(body.cells.len());
    if body.cells.as_slice() == [[0; 3]] {
        return Some(vec![(at, frame)]);
    }
    let mut cache = BTreeMap::from([([0; 3], Some((at, frame)))]);
    fn resolve(
        world: &tor_world::World,
        offset: [i32; 3],
        cache: &mut BTreeMap<[i32; 3], Option<(Location, u8)>>,
    ) -> Option<(Location, u8)> {
        if let Some(v) = cache.get(&offset) {
            return *v;
        }
        let mut result = None;
        for axis in 0..3 {
            if offset[axis] == 0 {
                continue;
            }
            let mut prev = offset;
            prev[axis] -= offset[axis].signum();
            let (from, frame) = resolve(world, prev, cache)?;
            let mut delta = [0; 3];
            delta[axis] = i64::from(offset[axis].signum());
            let dir = Direction::from_delta(rotate_vector(frame, delta))?;
            let (to, turn) = world.physics_neighbor(from, dir)?;
            let candidate = (to, compose_rotation(frame, turn));
            if result.is_some_and(|old| old != candidate) {
                cache.insert(offset, None);
                return None;
            }
            result = Some(candidate);
        }
        cache.insert(offset, result);
        result
    }
    let cells = body
        .cells
        .iter()
        .map(|offset| resolve(world, *offset, &mut cache))
        .collect::<Option<Vec<_>>>()?;
    (cells
        .iter()
        .map(|(at, _)| at)
        .collect::<BTreeSet<_>>()
        .len()
        == cells.len())
    .then_some(cells)
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(not(test), derive(Clone))]
#[serde(deny_unknown_fields)]
pub struct BodySpec {
    pub cells: Vec<[i32; 3]>,
    /// The body cell whose centre every sight line starts from. Required in
    /// every declaration; see `docs/architecture/perception.md`.
    pub eye: [i32; 3],
    pub mass: u32,
}

#[cfg(test)]
thread_local! {
    // Count actual definition copies without changing production diagnostics.
    static BODY_DEFINITION_COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
impl Clone for BodySpec {
    fn clone(&self) -> Self {
        BODY_DEFINITION_COPIES.with(|copies| copies.set(copies.get() + 1));
        Self {
            cells: self.cells.clone(),
            eye: self.eye,
            mass: self.mass,
        }
    }
}
impl Default for BodySpec {
    /// The implicit single-cell body of an actor that declares none.
    fn default() -> Self {
        Self {
            cells: vec![[0; 3]],
            eye: [0; 3],
            mass: 80,
        }
    }
}
impl BodySpec {
    pub(crate) fn valid(&self) -> bool {
        !self.cells.is_empty()
            && self.cells.len() <= 64
            && self.mass > 0
            && self.cells.contains(&[0; 3])
            && self.cells.contains(&self.eye)
            && self
                .cells
                .iter()
                .all(|c| c.iter().all(|v| (-8..=8).contains(v)))
            && self.cells.iter().collect::<BTreeSet<_>>().len() == self.cells.len()
    }
}
/// One bounded causal episode, private to the actor's unsettled motion.
/// This is historical provenance, never a timer or a contributor history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ActiveFall {
    pub owner: ActorId,
    pub episode: NonZeroU64,
    pub started_at: u64,
}
impl<'de> Deserialize<'de> for ActiveFall {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            owner: ActorId,
            episode: NonZeroU64,
            started_at: u64,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        if fields.owner.0 == 0 {
            return Err(serde::de::Error::custom("fall owner must be nonzero"));
        }
        Ok(Self {
            owner: fields.owner,
            episode: fields.episode,
            started_at: fields.started_at,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MotionState {
    /// Fixed-point cells per tick, in the persistent body frame.
    pub velocity: [i64; 3],
    pub displacement: [i64; 3],
    pub acceleration_remainder: [i64; 3],
    pub(crate) active_fall: Option<ActiveFall>,
}
impl<'de> Deserialize<'de> for MotionState {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            velocity: [i64; 3],
            displacement: [i64; 3],
            acceleration_remainder: [i64; 3],
            #[serde(deserialize_with = "crate::bounded::required_option")]
            active_fall: Option<ActiveFall>,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        Ok(Self {
            velocity: fields.velocity,
            displacement: fields.displacement,
            acceleration_remainder: fields.acceleration_remainder,
            active_fall: fields.active_fall,
        })
    }
}
impl MotionState {
    /// Items inherit kinematics, never actor-owned fatal provenance.
    pub(crate) fn without_fall(&self) -> Self {
        Self {
            active_fall: None,
            ..self.clone()
        }
    }
    pub(crate) fn same_kinematics(&self, other: &Self) -> bool {
        self.velocity == other.velocity
            && self.displacement == other.displacement
            && self.acceleration_remainder == other.acceleration_remainder
    }
    pub(crate) fn valid(&self) -> bool {
        self.velocity
            .iter()
            .all(|v| v.unsigned_abs() <= TERMINAL as u64)
            && self
                .velocity
                .iter()
                .map(|v| i128::from(*v).pow(2))
                .sum::<i128>()
                <= i128::from(TERMINAL).pow(2)
            && self
                .displacement
                .iter()
                .all(|v| v.unsigned_abs() < CELL as u64)
            && self
                .acceleration_remainder
                .iter()
                .all(|v| v.unsigned_abs() < 64)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicsEntity {
    Actor(ActorId),
    Item(ItemId),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Impact {
    pub entity: PhysicsEntity,
    pub at_tick: u64,
    pub location: Location,
    pub axis: usize,
    /// Contact normal in the reference cell's region coordinates.
    pub normal: [i64; 3],
    pub other_actor: Option<ActorId>,
    pub incoming_velocity: i64,
    pub mass: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Physics {
    pub impacts: Vec<Impact>,
    pub displaced: BTreeSet<ActorId>,
    pub next_fall_episode: NonZeroU64,
}
impl Default for Physics {
    fn default() -> Self {
        Self {
            impacts: Vec::new(),
            displaced: BTreeSet::new(),
            next_fall_episode: NonZeroU64::MIN,
        }
    }
}
impl<'de> Deserialize<'de> for Physics {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            impacts: Vec<Impact>,
            displaced: BTreeSet<ActorId>,
            next_fall_episode: NonZeroU64,
        }
        let fields: Fields = crate::bounded::named_map(deserializer)?;
        Ok(Self {
            impacts: fields.impacts,
            displaced: fields.displaced,
            next_fall_episode: fields.next_fall_episode,
        })
    }
}

/// A deterministic proposed move; its optional check belongs to commit, not routing.
#[derive(Clone, Copy)]
pub(crate) struct MovementCandidate {
    pub destination: (Location, u8),
    pub squeeze_dc: Option<i32>,
}

#[derive(Clone, Copy)]
pub(crate) enum MovementObstruction {
    Terrain(Location),
    Other,
}

fn squeeze_dc(size: crate::creatures::CreatureSize) -> i32 {
    use crate::creatures::CreatureSize::*;
    match size {
        Tiny => 8,
        Small => 9,
        Medium => 10,
        Large => 12,
        Huge => 14,
        Colossal => 16,
    }
}

#[cfg(test)]
#[test]
fn squeeze_checks_use_the_blocker_size_table() {
    use crate::creatures::CreatureSize::*;
    for (size, dc) in [
        (Tiny, 8),
        (Small, 9),
        (Medium, 10),
        (Large, 12),
        (Huge, 14),
        (Colossal, 16),
    ] {
        assert_eq!(squeeze_dc(size), dc);
    }
}

impl Game {
    pub(crate) fn physics_valid(&self) -> bool {
        let mut episodes = BTreeSet::new();
        self.actors.active_fall_owners().all(|id| {
            let actor = &self.actors[&id];
            actor.motion.active_fall.is_some_and(|fall| {
                actor.alive()
                    && self.actor_issued(fall.owner)
                    && fall.episode < self.physics.next_fall_episode
                    && fall.started_at <= self.tick
                    && episodes.insert(fall.episode)
            })
        }) && self
            .physics
            .displaced
            .iter()
            .all(|id| self.actors.contains_key(id))
            && self.physics.impacts.iter().all(|e| {
                e.axis < 3
                    && e.at_tick <= self.tick
                    && self.world.contains(e.location)
                    && e.mass > 0
                    && e.incoming_velocity != 0
                    && e.incoming_velocity.unsigned_abs() <= TERMINAL as u64
                    && e.normal.iter().all(|v| (-1..=1).contains(v))
                    && e.normal.iter().map(|v| v.unsigned_abs()).sum::<u64>() == 1
                    && e.other_actor
                        .is_none_or(|id| self.actors.contains_key(&id) || self.detached_actor(id))
                    && match e.entity {
                        PhysicsEntity::Actor(id) => self.actors.contains_key(&id),
                        PhysicsEntity::Item(id) => self.items.contains_key(&id),
                    }
            })
    }
    pub fn set_gravity(&mut self, region: RegionId, vector: [i32; 3]) -> Result<(), GameError> {
        self.with_recovery_transition(false, |candidate| {
            candidate
                .world
                .set_gravity(region, vector)
                .map_err(|_| GameError::InvalidLocation)
        })
    }
    pub fn set_cell_gravity(&mut self, at: Location, vector: [i32; 3]) -> Result<(), GameError> {
        self.with_recovery_transition(false, |candidate| {
            candidate
                .world
                .set_cell_gravity(at, vector)
                .map_err(|_| GameError::InvalidLocation)
        })
    }
    pub fn set_body(&mut self, id: ActorId, body: BodySpec) -> Result<(), GameError> {
        self.validate_body_change(id, &body)?;
        self.with_recovery_transition(false, |candidate| candidate.replace_body(id, body))
    }
    /// Birth construction already owns rollback and event publication.
    pub(crate) fn set_body_in_transaction(
        &mut self,
        id: ActorId,
        body: BodySpec,
    ) -> Result<(), GameError> {
        self.validate_body_change(id, &body)?;
        self.replace_body(id, body)?;
        self.retire_settled_falls();
        self.reconcile_recovery_contexts()
    }
    fn validate_body_change(&self, id: ActorId, body: &BodySpec) -> Result<(), GameError> {
        let actor = self.actors.get(&id).ok_or(GameError::UnknownActor)?;
        if !body.valid() || !self.body_fits(id, actor.location, actor.orientation, body) {
            return Err(GameError::Blocked);
        }
        Ok(())
    }
    fn replace_body(&mut self, id: ActorId, body: BodySpec) -> Result<(), GameError> {
        let mut actor = self.actors.get_mut(&id).ok_or(GameError::UnknownActor)?;
        if *actor.body != body {
            actor.readied_ambush.retire();
        }
        actor.body = tor_world::Shared::new(body);
        actor.motion.acceleration_remainder = [0; 3];
        actor.motion.active_fall = None;
        drop(actor);
        self.reconcile_holds_for_actor(id)
    }
    fn body_has_field(&self, at: Location, frame: u8, body: &BodySpec) -> bool {
        self.body_cells(at, frame, body).is_some_and(|cells| {
            cells
                .iter()
                .any(|(at, _)| self.world.gravity(*at).is_some())
        })
    }
    /// A movement capability alone is not a pose. Test the unsuppressed
    /// gravity axes against terrain only, never against hidden occupants.
    pub(crate) fn airborne(&self, id: ActorId) -> bool {
        let a = &self.actors[&id];
        if !a.locomotion().flying {
            return false;
        }
        let gravity = self.gravity_sum(a.location, a.orientation, &a.body);
        (0..3).all(|axis| {
            if gravity[axis] == 0 {
                return true;
            }
            let mut delta = [0; 3];
            delta[axis] = gravity[axis].signum();
            self.translate_body_leg_geometry(a.location, a.orientation, &a.body, delta)
                .is_ok()
        })
    }

    pub(crate) fn motion_view_active(&self, id: ActorId) -> bool {
        let a = &self.actors[&id];
        a.body.cells.len() > 1
            || self.airborne(id)
            || a.motion.velocity != [0; 3]
            || self.effective_gravity(PhysicsEntity::Actor(id), a.location, a.orientation, &a.body)
                != [0; 3]
            || self.physics.displaced.contains(&id)
            || self
                .physics
                .impacts
                .iter()
                .any(|e| e.entity == PhysicsEntity::Actor(id))
    }
    pub fn actor_motion(&self, id: ActorId) -> Option<&MotionState> {
        self.actors.get(&id).map(|a| &a.motion)
    }
    pub fn physics_enabled(&self) -> bool {
        self.world.has_gravity()
            || !self.physics.displaced.is_empty()
            || !self.physics.impacts.is_empty()
            || self.actors.values().any(|a| a.motion.velocity != [0; 3])
            || self.items.values().any(|i| i.motion.velocity != [0; 3])
    }
    pub fn physics_impacts(&self) -> &[Impact] {
        &self.physics.impacts
    }
    /// A wait may only hand control to another actor at this timestamp. Resting
    /// worlds also need no new scene, but clearing prior sensations is observable.
    pub fn wait_changes_perception(&self, id: ActorId) -> bool {
        if !self.physics.displaced.is_empty() || !self.physics.impacts.is_empty() {
            return true;
        }
        if !self.physics_enabled()
            || self
                .actors
                .iter()
                .any(|(other, a)| *other != id && a.ready_at <= self.tick)
        {
            return false;
        }
        self.actors.iter().any(|(id, a)| {
            self.needs_integration(
                PhysicsEntity::Actor(*id),
                a.location,
                a.orientation,
                &a.body,
                &a.motion,
            ) || (self.creatures_slide_off_creatures()
                && self.rests_on_creature(*id)
                && !self.slide_landings(*id).is_empty())
        }) || self.items.iter().any(|(id, i)| match i.location {
            ItemLocation::Ground(at) => self.needs_integration(
                PhysicsEntity::Item(*id),
                at,
                i.orientation,
                &BodySpec::default(),
                &i.motion,
            ),
            ItemLocation::Carried(_) => false,
        })
    }
    pub fn set_actor_velocity(&mut self, id: ActorId, velocity: [i64; 3]) -> Result<(), GameError> {
        if velocity.iter().any(|v| v.unsigned_abs() > TERMINAL as u64) {
            return Err(GameError::InvalidLocation);
        }
        let mut velocity = velocity;
        cap_velocity(&mut velocity);
        let mut actor = self.actors.get_mut(&id).ok_or(GameError::UnknownActor)?;
        if actor.motion.velocity != velocity {
            actor.motion.velocity = velocity;
            actor.motion.active_fall = None;
        }
        Ok(())
    }
    pub fn connect_portal_area(
        &mut self,
        passage: tor_world::Passage,
        rotation: u8,
        width: u16,
        height: u16,
    ) -> Result<(), GameError> {
        self.with_recovery_transition(false, |candidate| {
            candidate
                .world
                .connect_portal_area(passage, rotation, width, height)
                .map_err(|_| GameError::InvalidLocation)
        })
    }

    /// Resolve every monotone route to a body offset. Inconsistent transforms,
    /// incomplete apertures, and self-overlap make a placement invalid.
    pub(crate) fn body_cells(
        &self,
        at: Location,
        frame: u8,
        body: &BodySpec,
    ) -> Option<Vec<(Location, u8)>> {
        resolve_body(&self.world, at, frame, body)
    }
    /// Whether `body_cells` would resolve, without building the cell list. A
    /// single-cell body always resolves, to its anchor alone.
    pub(crate) fn body_resolves(&self, at: Location, frame: u8, body: &BodySpec) -> bool {
        body.cells.as_slice() == [[0; 3]] || self.body_cells(at, frame, body).is_some()
    }
    pub(crate) fn body_fits(&self, id: ActorId, at: Location, frame: u8, body: &BodySpec) -> bool {
        self.check_body_fit(id, at, frame, body).is_ok()
    }

    fn check_body_fit(
        &self,
        id: ActorId,
        at: Location,
        frame: u8,
        body: &BodySpec,
    ) -> Result<(), MovementObstruction> {
        for (cell, _) in self
            .body_cells(at, frame, body)
            .ok_or(MovementObstruction::Other)?
        {
            if !self.world.walkable(cell) {
                return Err(MovementObstruction::Terrain(cell));
            }
            if self
                .actors
                .at(&self.world, cell)
                .keys()
                .any(|other| *other != id && self.actors[other].alive())
            {
                return Err(MovementObstruction::Other);
            }
        }
        Ok(())
    }

    /// Geometry-only landing test for a fully materialized load-only floor.
    /// Region activity never changes the distribution of legal destinations.
    pub(crate) fn stable_landing(
        &self,
        id: ActorId,
        at: Location,
        frame: u8,
        body: &BodySpec,
    ) -> bool {
        if !self.body_fits(id, at, frame, body) {
            return false;
        }
        let entity = PhysicsEntity::Actor(id);
        let gravity = self.gravity_sum(at, frame, body);
        (0..3).all(|axis| {
            gravity[axis] == 0 || self.gravity_axis_blocked(entity, at, frame, body, gravity, axis)
        })
    }
    pub(crate) fn translate_body(
        &self,
        entity: PhysicsEntity,
        at: Location,
        frame: u8,
        body: &BodySpec,
        delta: [i64; 3],
    ) -> Option<(Location, u8)> {
        self.translate_body_checked(entity, at, frame, body, delta)
            .ok()
    }

    fn translate_body_checked(
        &self,
        entity: PhysicsEntity,
        at: Location,
        frame: u8,
        body: &BodySpec,
        delta: [i64; 3],
    ) -> Result<(Location, u8), MovementObstruction> {
        // Simultaneous diagonal translation requires every component ordering to
        // agree and stay clear. Failed combinations are resolved by sliding.
        let axes: Vec<_> = (0..3).filter(|a| delta[*a] != 0).collect();
        if axes.len() > 1 {
            let mut result = None;
            for first in &axes {
                let mut one = [0; 3];
                one[*first] = delta[*first];
                let (middle, mframe) = self
                    .translate_body(entity, at, frame, body, one)
                    .ok_or(MovementObstruction::Other)?;
                let mut rest = delta;
                rest[*first] = 0;
                let candidate = self
                    .translate_body(entity, middle, mframe, body, rest)
                    .ok_or(MovementObstruction::Other)?;
                if result.is_some_and(|old| old != candidate) {
                    return Err(MovementObstruction::Other);
                }
                result = Some(candidate);
            }
            return result.ok_or(MovementObstruction::Other);
        }
        let (to, next_frame) = self.translate_body_leg_geometry(at, frame, body, delta)?;
        // Loose items may share cells with actors, like existing pickup/drop.
        if let PhysicsEntity::Actor(id) = entity {
            self.check_body_fit(id, to, next_frame, body)?;
        }
        Ok((to, next_frame))
    }

    fn translate_body_leg_geometry(
        &self,
        at: Location,
        frame: u8,
        body: &BodySpec,
        delta: [i64; 3],
    ) -> Result<(Location, u8), MovementObstruction> {
        let dir =
            Direction::from_delta(rotate_vector(frame, delta)).ok_or(MovementObstruction::Other)?;
        let (to, turn) = self
            .world
            .physics_neighbor(at, dir)
            .ok_or(MovementObstruction::Other)?;
        let next_frame = compose_rotation(frame, turn);
        let old = self
            .body_cells(at, frame, body)
            .ok_or(MovementObstruction::Other)?;
        let next = self
            .body_cells(to, next_frame, body)
            .ok_or(MovementObstruction::Other)?;
        for ((old, old_frame), (new, new_frame)) in old.iter().zip(&next) {
            let dir = Direction::from_delta(rotate_vector(*old_frame, delta))
                .ok_or(MovementObstruction::Other)?;
            let (mapped, rotation) = self
                .world
                .physics_neighbor(*old, dir)
                .ok_or(MovementObstruction::Other)?;
            if mapped != *new || compose_rotation(*old_frame, rotation) != *new_frame {
                return Err(MovementObstruction::Other);
            }
            if !self.world.walkable(*new) {
                return Err(MovementObstruction::Terrain(*new));
            }
        }
        Ok((to, next_frame))
    }

    /// Voluntary movement checks each resolved cardinal leg in its region's
    /// coordinates, including actor-local confusion samples. Imposed motion
    /// deliberately continues to use translate_body.
    fn voluntary_leg_allowed(
        &self,
        id: ActorId,
        from: Location,
        direction: Direction,
        flying: bool,
        allow_stairs: bool,
    ) -> bool {
        if self.world.is_stair(from, direction) {
            return allow_stairs && self.can_use_abstract_stairs(id);
        }
        !matches!(direction, Direction::Up | Direction::Down)
            || flying
            || self.world.passage(from, direction).is_some()
    }

    pub(crate) fn voluntary_reach(
        &self,
        id: ActorId,
        from: Location,
        direction: Direction,
        flying: bool,
        allow_stairs: bool,
    ) -> Option<(Location, u8)> {
        let Some((a, b)) = direction.components() else {
            if !self.voluntary_leg_allowed(id, from, direction, flying, allow_stairs) {
                return None;
            }
            return self.reach(from, direction);
        };
        // The same one-clear-side rule as World::diagonal_reach, with the
        // actor's movement permissions applied before either leg is admitted.
        let route = |first, second: Direction| {
            if !self.voluntary_leg_allowed(id, from, first, flying, allow_stairs) {
                return None;
            }
            let (side, r1) = self.world.movement_neighbor(from, first)?;
            // A multi-cell contact may pass through the mover's own footprint.
            // Other living actors still obstruct this ordering of the route.
            if !self.world.walkable(side)
                || self
                    .actors
                    .at(&self.world, side)
                    .keys()
                    .any(|other| *other != id && self.actors[other].alive())
            {
                return None;
            }
            let second = second.rotated(r1);
            if !self.voluntary_leg_allowed(id, side, second, flying, allow_stairs) {
                return None;
            }
            let (to, r2) = self.world.movement_neighbor(side, second)?;
            (!self.world.is_wall(to)).then_some((to, compose_rotation(r1, r2)))
        };
        match (route(a, b), route(b, a)) {
            (Some(a), Some(b)) if a == b => Some(a),
            (Some(a), None) | (None, Some(a)) => Some(a),
            _ => None,
        }
    }

    /// Explain a failed ordinary step only after movement, stair fallback and
    /// apparent-object contact have all been tried.
    pub(crate) fn step_refusal(&self, id: ActorId, direction: Direction) -> GameError {
        let actor = &self.actors[&id];
        let local = direction.rotated(actor.orientation);
        if self.world.is_stair(actor.location, local) {
            if actor.locomotion().levitating {
                return GameError::StairsWhileLevitating;
            }
        } else if self.body_has_field(actor.location, actor.orientation, &actor.body)
            && !self.movement_locomotion(id).hovers()
            && !self.supported(id)
        {
            return GameError::StepNeedsSupport;
        }
        if self.creatures_slide_off_creatures() && self.rests_on_creature(id) {
            return GameError::HeldUpByCreature;
        }
        if self.reach(actor.location, local).is_some_and(|(at, _)| {
            self.actors
                .at(&self.world, at)
                .keys()
                .any(|other| *other != id)
        }) {
            GameError::Occupied
        } else {
            GameError::Blocked
        }
    }

    pub(crate) fn actor_translation(
        &self,
        id: ActorId,
        direction: Direction,
    ) -> Option<(Location, u8)> {
        self.movement_candidate(id, direction, true)
            .map(|m| m.destination)
    }

    pub(crate) fn abstract_stair_destination(
        &self,
        id: ActorId,
        direction: Direction,
    ) -> Option<(Location, u8)> {
        let actor = self.actors.get(&id)?;
        let local = direction.rotated(actor.orientation);
        if actor.locomotion().stationary
            || !self.world.is_stair(actor.location, local)
            || !self.can_use_abstract_stairs(id)
        {
            return None;
        }
        let (landing, rotation) = self.reach(actor.location, local)?;
        Some((landing, compose_rotation(actor.orientation, rotation)))
    }

    pub(crate) fn occupied_stair_landings(
        &self,
        id: ActorId,
        landing: Location,
        frame: u8,
    ) -> Vec<(Location, u8)> {
        let body = &self.actors[&id].body;
        let Some(cells) = self.body_cells(landing, frame, body) else {
            return Vec::new();
        };
        if self.is_ai(id)
            || cells.iter().any(|(at, _)| !self.world.walkable(*at))
            || !cells.iter().any(|(at, _)| {
                self.actors
                    .at(&self.world, *at)
                    .keys()
                    .any(|other| *other != id && self.actors[other].alive())
            })
        {
            return Vec::new();
        }

        self.nearest_landings(
            (landing, frame),
            |_| {
                vec![
                    Direction::North,
                    Direction::East,
                    Direction::South,
                    Direction::West,
                ]
            },
            |to, orientation| self.stable_landing(id, to, orientation, body),
        )
    }

    /// Walk outward by cardinal distance from an occupied landing. An occupied
    /// tile can be inspected for its neighbors, but `accepts` must refuse it.
    fn nearest_landings(
        &self,
        landing: (Location, u8),
        directions: impl Fn(Location) -> Vec<Direction>,
        accepts: impl Fn(Location, u8) -> bool,
    ) -> Vec<(Location, u8)> {
        let mut seen = BTreeSet::from([landing]);
        let mut layer = vec![landing];
        while !layer.is_empty() {
            let mut next = Vec::new();
            for (at, orientation) in layer {
                for direction in directions(at) {
                    if self.world.is_stair(at, direction) {
                        continue;
                    }
                    let Some((to, rotation)) = self.reach(at, direction) else {
                        continue;
                    };
                    let place = (to, compose_rotation(orientation, rotation));
                    if self.world.walkable(to) && seen.insert(place) {
                        next.push(place);
                    }
                }
            }
            let mut locations = BTreeSet::new();
            let open: Vec<_> = next
                .iter()
                .copied()
                .filter(|&(to, orientation)| accepts(to, orientation) && locations.insert(to))
                .collect();
            if !open.is_empty() {
                return open;
            }
            layer = next;
        }
        Vec::new()
    }

    pub(crate) fn creatures_slide_off_creatures(&self) -> bool {
        self.content
            .rules()
            .document()
            .constants
            .creatures_slide_off_creatures
    }

    /// The next place `gravity` would carry this body on `axis` if no creature
    /// were in the way, or none where terrain holds it.
    fn unheld_by_terrain(
        &self,
        at: Location,
        frame: u8,
        body: &BodySpec,
        gravity: [i64; 3],
        axis: usize,
    ) -> Option<(Location, u8)> {
        let mut delta = [0; 3];
        delta[axis] = gravity[axis].signum();
        self.translate_body_leg_geometry(at, frame, body, delta)
            .ok()
    }

    /// Whether gravity presses this resting creature onto nothing but other
    /// creatures. Any part of the body on solid ground is enough to stay put.
    pub(crate) fn rests_on_creature(&self, id: ActorId) -> bool {
        let actor = &self.actors[&id];
        if !actor.alive() || actor.motion.velocity != [0; 3] {
            return false;
        }
        let entity = PhysicsEntity::Actor(id);
        let (at, frame, body) = (actor.location, actor.orientation, &*actor.body);
        let gravity = self.effective_gravity(entity, at, frame, body);
        gravity != [0; 3]
            && (0..3).filter(|axis| gravity[*axis] != 0).all(|axis| {
                self.unheld_by_terrain(at, frame, body, gravity, axis)
                    .is_some()
                    && self.gravity_axis_blocked(entity, at, frame, body, gravity, axis)
            })
    }

    /// Every equally near free place for a creature resting on another. The search
    /// starts where it would stand without the creature beneath, so a fall
    /// continues downward instead of returning to the ledge or trapdoor above.
    fn slide_landings(&self, id: ActorId) -> Vec<(Location, u8)> {
        let actor = &self.actors[&id];
        let body = &*actor.body;
        let (mut at, mut frame) = (actor.location, actor.orientation);
        let mut passed = BTreeSet::from([(at, frame)]);
        'fall: loop {
            let gravity = self.gravity_sum(at, frame, body);
            for axis in (0..3).filter(|axis| gravity[*axis] != 0) {
                if let Some(below) = self.unheld_by_terrain(at, frame, body, gravity, axis) {
                    // Opposed fields or a looped portal have no ground to find.
                    if !passed.insert(below) {
                        return Vec::new();
                    }
                    (at, frame) = below;
                    continue 'fall;
                }
            }
            break;
        }
        self.nearest_landings(
            (at, frame),
            |from| {
                let gravity = self.world.gravity(from).unwrap_or_default();
                [
                    Direction::North,
                    Direction::East,
                    Direction::South,
                    Direction::West,
                    Direction::Up,
                    Direction::Down,
                ]
                .into_iter()
                .filter(|direction| {
                    let (x, y, z) = direction.delta();
                    // Only sideways: never along the pull, up or down.
                    [x, y, z]
                        .into_iter()
                        .zip(gravity)
                        .all(|(step, pull)| step == 0 || pull == 0)
                })
                .collect()
            },
            |to, orientation| {
                let gravity = self.gravity_sum(to, orientation, body);
                self.body_fits(id, to, orientation, body)
                    && gravity != [0; 3]
                    && (0..3).filter(|axis| gravity[*axis] != 0).all(|axis| {
                        self.unheld_by_terrain(to, orientation, body, gravity, axis)
                            .is_none()
                    })
            },
        )
    }

    /// Carry a creature off the one it rests on. It stays there while nothing
    /// nearby is free, and tries again whenever physics next runs.
    fn slide_off_creature(&mut self, id: ActorId) -> Result<bool, GameError> {
        if !self.creatures_slide_off_creatures() || !self.rests_on_creature(id) {
            return Ok(false);
        }
        let landings = self.slide_landings(id);
        let index = match landings.len() {
            0 => return Ok(false),
            1 => 0,
            // Equal choices use the mover's own stream, as occupied stairs do.
            count => self.draws.with(crate::DrawOwner::Actor(id), |rng| {
                crate::dice::uniform_below(rng, count as u64) as usize
            }),
        };
        let (at, frame) = landings[index];
        self.narrate_gameplay(id, "You slide off the creature beneath you.".into());
        self.physics.displaced.insert(id);
        self.publish_physical_entry(PhysicsEntity::Actor(id), at, frame, &MotionState::default())?;
        self.sync_actor_lifecycle(id)?;
        Ok(true)
    }

    /// Test-only eligibility view of confused physical movement.
    #[cfg(test)]
    pub(crate) fn actor_physical_translation(
        &self,
        id: ActorId,
        direction: Direction,
    ) -> Option<(Location, u8)> {
        self.movement_candidate(id, direction, false)
            .map(|m| m.destination)
    }

    /// An obstructed physical step may touch an authored guise without entering
    /// its occupied cells. This is bounded by the mover's body, never a scene scan.
    pub(crate) fn movement_guise_contacts(
        &self,
        id: ActorId,
        direction: Direction,
    ) -> Option<((Location, u8), Vec<ActorId>)> {
        let actor = self.actors.get(&id)?;
        let locomotion = self.movement_locomotion(id);
        let local = direction.rotated(actor.orientation);
        if locomotion.stationary
            || self.world.is_stair(actor.location, local)
            || self
                .voluntary_reach(id, actor.location, local, locomotion.flying, false)
                .is_none()
            || (self.body_has_field(actor.location, actor.orientation, &actor.body)
                && !locomotion.hovers()
                && !self.supported(id))
        {
            return None;
        }
        let (x, y, z) = direction.delta();
        let delta = [i64::from(x), i64::from(y), i64::from(z)];
        let (destination, rotation) = self.melee_attack_neighbor_frame(
            id,
            actor.location,
            rotate_vector(actor.orientation, delta),
        )?;
        let mut contacts = std::collections::BTreeSet::new();
        for (from, frame) in self.body_cells(actor.location, actor.orientation, &actor.body)? {
            if let Some((to, _)) =
                self.melee_attack_neighbor_frame(id, from, rotate_vector(frame, delta))
            {
                for other in self.actors.at(&self.world, to).keys() {
                    if *other != id
                        && self.actors[other].alive()
                        && self.actors[other].guise.appearance().is_some()
                    {
                        contacts.insert(*other);
                    }
                }
            }
        }
        (!contacts.is_empty()).then(|| {
            (
                (destination, compose_rotation(actor.orientation, rotation)),
                contacts.into_iter().collect(),
            )
        })
    }
    pub(crate) fn movement_candidate(
        &self,
        id: ActorId,
        direction: Direction,
        allow_stairs: bool,
    ) -> Option<MovementCandidate> {
        self.movement_attempt(id, direction, allow_stairs).ok()
    }

    /// A rejected translation may identify the exact terrain cell that refused
    /// the move. Non-terrain failures and ambiguous routes carry no witness.
    pub(crate) fn movement_attempt(
        &self,
        id: ActorId,
        direction: Direction,
        allow_stairs: bool,
    ) -> Result<MovementCandidate, MovementObstruction> {
        let candidate = match self.unwarded_translation(id, direction, allow_stairs) {
            Ok(destination) => MovementCandidate {
                destination,
                squeeze_dc: None,
            },
            Err(obstacle) => self
                .squeeze_translation(id, direction, allow_stairs)
                .ok_or(obstacle)?,
        };
        let (to, frame) = candidate.destination;
        self.wards_allow_move(id, to, frame)
            .then_some(candidate)
            .ok_or(MovementObstruction::Other)
    }

    /// Only unambiguous, direct, single-cell steps may name a currently
    /// perceived door. A raw terrain witness alone is not a disclosure.
    pub(crate) fn travel_step_door_is_disclosed(
        &self,
        id: ActorId,
        direction: Direction,
        planned: Location,
        obstacle: Location,
    ) -> bool {
        let actor = &self.actors[&id];
        let direction = direction.rotated(actor.orientation);
        use Direction::{East, North, South, West};
        actor.body.cells.as_slice() == [[0; 3]]
            && matches!(direction, North | East | South | West)
            && planned == obstacle
            && actor.location.region == obstacle.region
            && self.world.passage(actor.location, direction).is_none()
            && self
                .disclosed_door_at(id, obstacle)
                .is_some_and(|door| !door.open)
            && self.scene_contains(id, obstacle).unwrap_or(false)
    }

    /// The intermediate footprint may overlap one creature, but the final
    /// footprint must fit exactly as for ordinary movement. Neither physics,
    /// contact attacks, nor observation use this voluntary exception.
    fn squeeze_translation(
        &self,
        id: ActorId,
        direction: Direction,
        allow_stairs: bool,
    ) -> Option<MovementCandidate> {
        let actor = &self.actors[&id];
        let locomotion = self.movement_locomotion(id);
        let (x, y, z) = direction.delta();
        let local = direction.rotated(actor.orientation);
        let (lx, ly, lz) = local.delta();
        if x == 0
            || y == 0
            || z != 0
            || lx == 0
            || ly == 0
            || lz != 0
            || locomotion.stationary
            || self.world.is_stair(actor.location, local)
        {
            return None;
        }
        let physical = self.body_has_field(actor.location, actor.orientation, &actor.body);
        if physical && !locomotion.hovers() && !self.supported(id) {
            return None;
        }
        let entity = PhysicsEntity::Actor(id);
        let by = |first: [i64; 3], second: [i64; 3]| {
            let local = Direction::from_delta(rotate_vector(actor.orientation, first))?;
            if !self.voluntary_leg_allowed(
                id,
                actor.location,
                local,
                locomotion.flying,
                allow_stairs,
            ) {
                return None;
            }
            let compact = actor.body.cells.len() == 1 && !physical;
            let (side, frame) = if compact {
                let (side, r) = self.world.movement_neighbor(actor.location, local)?;
                (side, compose_rotation(actor.orientation, r))
            } else {
                self.translate_body_leg_geometry(
                    actor.location,
                    actor.orientation,
                    &actor.body,
                    first,
                )
                .ok()?
            };
            let mut blocker = None;
            for (cell, _) in self.body_cells(side, frame, &actor.body)? {
                if !self.world.walkable(cell) {
                    return None;
                }
                for &other in self.actors.at(&self.world, cell).keys() {
                    if other == id || !self.actors[&other].alive() {
                        continue;
                    }
                    // A disguised creature is not a known push-through route.
                    if self.actors[&other].guise.appearance().is_some()
                        || blocker.is_some_and(|found| found != other)
                    {
                        return None;
                    }
                    blocker = Some(other);
                }
            }
            let blocker = blocker?;
            let local = Direction::from_delta(rotate_vector(frame, second))?;
            if !self.voluntary_leg_allowed(id, side, local, locomotion.flying, allow_stairs) {
                return None;
            }
            let destination = if compact {
                let (to, r) = self.world.movement_neighbor(side, local)?;
                let to_frame = compose_rotation(frame, r);
                self.body_fits(id, to, to_frame, &actor.body)
                    .then_some((to, to_frame))?
            } else {
                self.translate_body(entity, side, frame, &actor.body, second)?
            };
            let squeeze_dc = self.hostile(id, blocker).then(|| {
                let size = self
                    .creature(blocker)
                    .and_then(|creature| creature.derived().displacement)
                    .map_or(crate::creatures::CreatureSize::Medium, |profile| {
                        profile.size
                    });
                squeeze_dc(size)
            });
            Some(MovementCandidate {
                destination,
                squeeze_dc,
            })
        };
        let across = [i64::from(x), 0, 0];
        let along = [0, i64::from(y), 0];
        match (by(across, along), by(along, across)) {
            (Some(a), Some(b)) if a.destination == b.destination => {
                Some(if a.squeeze_dc <= b.squeeze_dc { a } else { b })
            }
            (Some(one), None) | (None, Some(one)) => Some(one),
            _ => None,
        }
    }

    fn unwarded_translation(
        &self,
        id: ActorId,
        direction: Direction,
        allow_stairs: bool,
    ) -> Result<(Location, u8), MovementObstruction> {
        let a = &self.actors[&id];
        let locomotion = self.movement_locomotion(id);
        if locomotion.stationary {
            return Err(MovementObstruction::Other);
        }
        let local = direction.rotated(a.orientation);
        if !self.voluntary_leg_allowed(id, a.location, local, locomotion.flying, allow_stairs) {
            return Err(MovementObstruction::Other);
        }
        if self.world.is_stair(a.location, local) {
            let (to, r) = self
                .reach(a.location, local)
                .ok_or(MovementObstruction::Other)?;
            let frame = compose_rotation(a.orientation, r);
            return self
                .body_fits(id, to, frame, &a.body)
                .then_some((to, frame))
                .ok_or(MovementObstruction::Other);
        }
        let physical = self.body_has_field(a.location, a.orientation, &a.body);
        if physical && !locomotion.hovers() && !self.supported(id) {
            return Err(MovementObstruction::Other);
        }
        let (x, y, z) = direction.delta();
        if a.body.cells.len() == 1 && !physical {
            // Retain established beveled-corner walking for diagnostic fixtures.
            let (to, r) = self
                .voluntary_reach(id, a.location, local, locomotion.flying, allow_stairs)
                .ok_or(MovementObstruction::Other)?;
            let frame = compose_rotation(a.orientation, r);
            return self
                .check_body_fit(id, to, frame, &a.body)
                .map(|()| (to, frame));
        }
        // A walking diagonal needs one clear side, as a single cell's does:
        // the body passes by either ordering of the two steps, and where both
        // are open they must arrive at the same place.
        if x != 0 && y != 0 && z == 0 {
            let entity = PhysicsEntity::Actor(id);
            let (across, along) = ([i64::from(x), 0, 0], [0, i64::from(y), 0]);
            let by = |first: [i64; 3], second: [i64; 3]| {
                let local = Direction::from_delta(rotate_vector(a.orientation, first))?;
                if !self.voluntary_leg_allowed(
                    id,
                    a.location,
                    local,
                    locomotion.flying,
                    allow_stairs,
                ) {
                    return None;
                }
                let (side, frame) =
                    self.translate_body(entity, a.location, a.orientation, &a.body, first)?;
                let local = Direction::from_delta(rotate_vector(frame, second))?;
                if !self.voluntary_leg_allowed(id, side, local, locomotion.flying, allow_stairs) {
                    return None;
                }
                self.translate_body(entity, side, frame, &a.body, second)
            };
            return match (by(across, along), by(along, across)) {
                (Some(one), Some(other)) if one == other => Ok(one),
                (Some(one), None) | (None, Some(one)) => Ok(one),
                _ => Err(MovementObstruction::Other),
            };
        }
        self.translate_body_checked(
            PhysicsEntity::Actor(id),
            a.location,
            a.orientation,
            &a.body,
            [i64::from(x), i64::from(y), i64::from(z)],
        )
    }

    /// Completion-time arrest uses ambient gravity, even when the just-applied
    /// capability already suppresses effective acceleration. True flight never
    /// calls this hook. Tangential and upward motion survive the dose.
    pub(crate) fn arrest_descent_in_outcome(
        &self,
        outcome: &mut crate::lifecycle::ActorOutcome,
    ) -> Result<(), GameError> {
        if !outcome.state.alive() || !outcome.state.locomotion().levitating {
            return Ok(());
        }
        let actor = &mut outcome.state;
        let gravity = self.gravity_sum(actor.location, actor.orientation, &actor.body);
        // Project out only descent. Cardinal fields preserve tangential motion
        // exactly. Truncate the oblique projection toward zero so quantization
        // cannot increase speed beyond the ordinary terminal norm.
        let arrest = |vector: &mut [i64; 3]| {
            let dot: i128 = vector
                .iter()
                .zip(gravity)
                .map(|(v, g)| i128::from(*v) * i128::from(g))
                .sum();
            let norm: i128 = gravity.iter().map(|g| i128::from(*g).pow(2)).sum();
            if dot <= 0 || norm == 0 {
                return;
            }
            for axis in 0..3 {
                vector[axis] = ((i128::from(vector[axis]) * norm - i128::from(gravity[axis]) * dot)
                    / norm) as i64;
            }
            // Truncation can leave a sub-unit descending component. Remove it
            // from positive contributors only: every correction decreases both
            // descent and speed, and at most three components are visited.
            let mut remainder: i128 = vector
                .iter()
                .zip(gravity)
                .map(|(v, g)| i128::from(*v) * i128::from(g))
                .sum();
            let mut axes = [0, 1, 2];
            axes.sort_by_key(|axis| std::cmp::Reverse(gravity[*axis].unsigned_abs()));
            for axis in axes {
                if remainder <= 0 {
                    break;
                }
                if i128::from(vector[axis]) * i128::from(gravity[axis]) <= 0 {
                    continue;
                }
                let magnitude = i128::from(gravity[axis]).abs();
                let removed =
                    ((remainder + magnitude - 1) / magnitude).min(i128::from(vector[axis]).abs());
                vector[axis] -= removed as i64 * vector[axis].signum();
                remainder -= removed * magnitude;
            }
        };
        arrest(&mut actor.motion.velocity);
        arrest(&mut actor.motion.displacement);
        // A fractional accumulator is not a second placement. An oblique
        // projection can leave its per-axis cell bounds even while shortening
        // its norm; discard that fraction rather than invent a cross-cell move
        // (and contact/impact) during dose publication. Velocity remains intact.
        if actor
            .motion
            .displacement
            .iter()
            .any(|v| v.unsigned_abs() >= CELL as u64)
        {
            actor.motion.displacement = [0; 3];
        }
        actor.motion.acceleration_remainder = [0; 3];
        actor.motion.active_fall = None;
        Ok(())
    }

    fn gravity_sum(&self, at: Location, frame: u8, body: &BodySpec) -> [i64; 3] {
        let mut sum = [0; 3];
        if let Some(cells) = self.body_cells(at, frame, body) {
            for (at, frame) in cells {
                let g = self.world.gravity(at).unwrap_or([0; 3]);
                let g = rotate_vector(inverse_rotation(frame), g.map(i64::from));
                for axis in 0..3 {
                    sum[axis] += g[axis] * ACCELERATION;
                }
            }
        }
        sum
    }
    /// Creature flight changes acceleration, never imposed momentum or item gravity.
    fn effective_gravity(
        &self,
        entity: PhysicsEntity,
        at: Location,
        frame: u8,
        body: &BodySpec,
    ) -> [i64; 3] {
        if matches!(entity, PhysicsEntity::Actor(id) if self.actors[&id].locomotion().hovers()) {
            [0; 3]
        } else {
            self.gravity_sum(at, frame, body)
        }
    }
    fn supported(&self, id: ActorId) -> bool {
        let a = &self.actors[&id];
        let gravity =
            self.effective_gravity(PhysicsEntity::Actor(id), a.location, a.orientation, &a.body);
        (0..3).any(|axis| {
            if gravity[axis] == 0 {
                return false;
            }
            let mut delta = [0; 3];
            delta[axis] = gravity[axis].signum();
            self.translate_body(
                PhysicsEntity::Actor(id),
                a.location,
                a.orientation,
                &a.body,
                delta,
            )
            .is_none()
        })
    }
    /// The same per-axis obstruction query used by ordinary integration.
    fn gravity_axis_blocked(
        &self,
        entity: PhysicsEntity,
        at: Location,
        frame: u8,
        body: &BodySpec,
        gravity: [i64; 3],
        axis: usize,
    ) -> bool {
        if gravity[axis] == 0 {
            return false;
        }
        let mut delta = [0; 3];
        delta[axis] = gravity[axis].signum();
        self.translate_body(entity, at, frame, body, delta)
            .is_none()
    }

    /// A fall settles only when every gravity axis is supported and has no
    /// remaining velocity. Tangential motion alone cannot prolong a landing.
    fn fall_motion_continues(
        &self,
        entity: PhysicsEntity,
        at: Location,
        frame: u8,
        body: &BodySpec,
        motion: &MotionState,
    ) -> bool {
        if self.region_frozen(at.region) {
            return true;
        }
        let gravity = self.effective_gravity(entity, at, frame, body);
        if gravity == [0; 3] {
            return motion.velocity != [0; 3];
        }
        (0..3).any(|axis| {
            gravity[axis] != 0
                && (motion.velocity[axis] != 0
                    || !self.gravity_axis_blocked(entity, at, frame, body, gravity, axis))
        })
    }

    /// Only the current forced physical chain can license later impact damage.
    /// Unknown/frozen geometry is not permission to retire saved provenance.
    pub(crate) fn fall_continues(&self, id: ActorId, actor: &crate::Actor) -> bool {
        if self.actor_frozen(id) || self.region_frozen(actor.location.region) {
            return true;
        }
        let gravity = if actor.locomotion().hovers() {
            [0; 3]
        } else {
            self.gravity_sum(actor.location, actor.orientation, &actor.body)
        };
        if gravity == [0; 3] {
            return actor.motion.velocity != [0; 3];
        }
        (0..3).any(|axis| {
            gravity[axis] != 0
                && (actor.motion.velocity[axis] != 0
                    || !self.gravity_axis_blocked(
                        PhysicsEntity::Actor(id),
                        actor.location,
                        actor.orientation,
                        &actor.body,
                        gravity,
                        axis,
                    ))
        })
    }

    pub(crate) fn retire_settled_fall(&mut self, id: ActorId) {
        let actor = &self.actors[&id];
        if actor.motion.active_fall.is_some()
            && !self.actor_frozen(id)
            && (!actor.alive() || !self.fall_continues(id, actor))
        {
            self.actors
                .get_mut(&id)
                .expect("indexed fall")
                .motion
                .active_fall = None;
        }
    }

    pub(crate) fn retire_settled_falls(&mut self) {
        let loaded = self.read_loaded();
        let owners: Vec<_> = self.actors.loaded_active_fall_owners(loaded).collect();
        for id in owners {
            self.retire_settled_fall(id);
        }
    }

    pub(crate) fn advance_physics(&mut self, until: u64) -> Result<u64, GameError> {
        self.reconcile_carried_hunger()?;
        // Never analytically step over an indexed stochastic depletion deadline.
        // The caller resumes through the shared scheduler after this boundary.
        let until = if self
            .content
            .rules()
            .document()
            .nutrition_condition_trigger
            .enabled()
        {
            self.next_creature_event_tick()
                .map_or(until, |deadline| until.min(deadline))
        } else {
            until
        };
        let until = crate::read_set::schedule(|| {
            self.actors
                .iter()
                .filter(|(id, _)| !self.actor_frozen(**id))
                .filter_map(|(_, actor)| {
                    actor
                        .search_clock
                        .next_in(actor)
                        .into_iter()
                        .chain(actor.periodic_relocations.next_in(actor.alive()))
                        .chain(crate::hallucination_clock::next_in(actor))
                        .chain(actor.awareness.next_in(actor))
                        .min()
                        .and_then(|interval| actor.active_since.checked_add(interval))
                })
                .chain(self.next_wandering_event_tick())
                .chain(self.next_fuel_expiry())
                .min()
                .map_or(until, |deadline| until.min(deadline))
        });
        if until <= self.tick {
            return Ok(self.tick);
        }
        let loaded = crate::read_set::clock_advance(self.world.loaded_regions());
        self.retire_settled_falls();
        let moving = || {
            self.actors
                .loaded_values(loaded)
                .any(|a| a.motion.velocity != [0; 3])
                || self
                    .items
                    .loaded_iter(loaded)
                    .any(|(_, i)| i.motion.velocity != [0; 3])
        };
        if !self.world.has_gravity() && !moving() {
            return self.with_deferred_body_returns(|game| {
                game.burn_light_fuel(until - game.tick);
                game.tick = until;
                game.settle_creature_time()?;
                game.refresh_light_boundary();
                Ok(until)
            });
        }
        for tick in self.tick + 1..=until {
            // Finish the existing entity cohort before any pending body return,
            // regardless of residency. The guard cleans up on every early exit.
            let decision = self.with_deferred_body_returns(|game| {
                game.burn_light_fuel(1);
                game.tick = tick;
                // Expiry, death and stochastic depletion are authoritative before
                // same-tick physical effects can materialize a pure actor snapshot.
                // The end pass below still settles consequences born during physics.
                if game
                    .next_creature_event_tick()
                    .is_some_and(|deadline| deadline <= tick)
                {
                    game.settle_creature_time()?;
                    if game.run_outcome().terminal {
                        return Ok(Some(true));
                    }
                }
                let mut active = false;
                let original_items = game.item_ids.clone();
                let ids: Vec<_> = game.actors.loaded_keys(loaded).copied().collect();
                for id in ids {
                    let a = &game.actors[&id];
                    if !a.alive() || game.actor_frozen(id) {
                        continue;
                    }
                    if !game.needs_integration(
                        PhysicsEntity::Actor(id),
                        a.location,
                        a.orientation,
                        &a.body,
                        &a.motion,
                    ) {
                        if a.motion.active_fall.is_some() {
                            game.actors
                                .get_mut(&id)
                                .expect("scheduled actor")
                                .motion
                                .active_fall = None;
                        }
                        if game.slide_off_creature(id)? {
                            active = true;
                            if game.run_outcome().terminal && !game.region_transition_pending() {
                                game.settle_creature_time()?;
                                return Ok(Some(true));
                            }
                        }
                        continue;
                    }
                    active = true;
                    let a = a.clone();
                    let (at, frame, motion) = game.integrate(
                        PhysicsEntity::Actor(id),
                        a.location,
                        a.orientation,
                        &a.body,
                        a.motion,
                        tick,
                    )?;
                    if at != a.location || frame != a.orientation {
                        game.physics.displaced.insert(id);
                    }
                    let mut a = game.actors.get_mut(&id).expect("scheduled actor");
                    a.location = at;
                    a.orientation = frame;
                    a.motion = motion;
                    let first_visit = a.visited.insert(at.region);
                    drop(a);
                    if first_visit {
                        game.note_first_visit(id, at.region);
                    }
                    // A sub-cell lift breaks ground contact even before the actor
                    // crosses a cell boundary. Landing may therefore trigger anew.
                    game.reconcile_trap_contacts(id, None)?;
                    game.reconcile_holds_for_actor(id)?;
                    game.reconcile_spatial_condition_anchors(id)?;
                    // Falling into a frozen region freezes the actor there.
                    game.sync_actor_lifecycle(id)?;
                    if game.run_outcome().terminal && !game.region_transition_pending() {
                        game.settle_creature_time()?;
                        return Ok(Some(true));
                    }
                }
                let mut newborn_items = game.activation_item_births_at(tick);
                newborn_items.extend(game.retrieval_placements_at(tick));
                let ids: Vec<_> = game
                    .items
                    .loaded_iter(loaded)
                    .filter(|(id, _)| !newborn_items.contains(id))
                    // A host entry finishes the original tick cohort. A corpse
                    // created by a later collision is newborn too, even though it
                    // has no population receipt. Ordinary terminal behavior stays
                    // on its existing path when there is no pending entry.
                    .filter(|(id, _)| {
                        !game.region_transition_pending() || original_items.issued(id.0)
                    })
                    .filter_map(|(id, i)| {
                        matches!(i.location, ItemLocation::Ground(_)).then_some(*id)
                    })
                    .collect();
                for id in ids {
                    let i = &game.items[&id];
                    let ItemLocation::Ground(at) = i.location else {
                        continue;
                    };
                    if game.region_frozen(at.region) {
                        continue;
                    }
                    let body = BodySpec {
                        cells: vec![[0; 3]],
                        eye: [0; 3],
                        mass: 1,
                    };
                    if !game.needs_integration(
                        PhysicsEntity::Item(id),
                        at,
                        i.orientation,
                        &body,
                        &i.motion,
                    ) {
                        continue;
                    }
                    active = true;
                    let original_at = at;
                    let (at, frame, motion) = game.integrate(
                        PhysicsEntity::Item(id),
                        at,
                        i.orientation,
                        &BodySpec {
                            cells: vec![[0; 3]],
                            eye: [0; 3],
                            mass: 1,
                        },
                        i.motion.clone(),
                        tick,
                    )?;
                    if at != original_at {
                        game.invalidate_item_claimants(id)?;
                    }
                    game.items
                        .edit(id, |i| {
                            i.location = ItemLocation::Ground(at);
                            i.orientation = frame;
                            i.motion = motion;
                        })
                        .expect("scheduled item");
                }
                game.refresh_light_boundary();
                if !active {
                    if game.region_transition_pending() {
                        game.settle_creature_time()?;
                        return Ok(Some(true));
                    }
                    return Ok(Some(false));
                }
                // Due conditions and capacity changes precede work completion on
                // moving ticks, just as they do on the stationary fast path.
                game.settle_creature_time()?;
                if game.run_outcome().terminal {
                    return Ok(Some(true));
                }
                game.resolve_preparations()?;
                game.settle_script_hooks()?;
                game.reconcile_carried_hunger()?;
                game.check_run_policy()?;
                if game.run_outcome().terminal {
                    game.settle_creature_time()?;
                    return Ok(Some(true));
                }
                // An accepted entry is immediate, but all existing entities and
                // due work at this tick must finish before horizons are settled.
                // A mid-tick return would silently skip the remaining entities.
                if game.region_transition_pending() {
                    return Ok(Some(true));
                }
                if game
                    .next_actor()
                    .is_some_and(|id| game.actors[&id].ready_at <= tick)
                {
                    game.settle_creature_time()?;
                    return Ok(Some(true));
                }
                Ok(None)
            })?;
            if self.region_transition_pending() || decision == Some(true) {
                return Ok(tick);
            }
            if decision == Some(false) {
                break;
            }
        }
        // Resting physics can stop early. Settle once at the requested boundary;
        // lifecycle changes already settled before switching active clocks.
        self.with_deferred_body_returns(|game| {
            game.burn_light_fuel(until - game.tick);
            game.tick = until;
            game.settle_creature_time()?;
            game.refresh_light_boundary();
            Ok(until)
        })
    }
    fn needs_integration(
        &self,
        entity: PhysicsEntity,
        at: Location,
        frame: u8,
        body: &BodySpec,
        motion: &MotionState,
    ) -> bool {
        if motion.velocity != [0; 3] {
            return true;
        }
        let gravity = self.effective_gravity(entity, at, frame, body);
        (0..3).any(|axis| {
            gravity[axis] != 0 && !self.gravity_axis_blocked(entity, at, frame, body, gravity, axis)
        })
    }
    fn publish_physical_entry(
        &mut self,
        entity: PhysicsEntity,
        at: Location,
        frame: u8,
        motion: &MotionState,
    ) -> Result<(), GameError> {
        let PhysicsEntity::Actor(id) = entity else {
            return Ok(());
        };
        let from = self.actors[&id].location;
        let mut actor = self.actors.get_mut(&id).ok_or(GameError::UnknownActor)?;
        actor.location = at;
        actor.orientation = frame;
        actor.motion = motion.clone();
        let first_visit = actor.visited.insert(at.region);
        drop(actor);
        self.narrate_trapdoor_fall(id, from, at)?;
        if first_visit {
            self.note_first_visit(id, at.region);
        }
        self.reconcile_holds_for_actor(id)?;
        self.reconcile_spatial_condition_anchors(id)?;
        if self.floor_activation.is_some() && from.region != at.region {
            self.sync_actor_lifecycle(id)?;
            self.accepted_region_entry(id, from, at, crate::floor_activation::EntryCause::Physics)?;
        }
        self.reconcile_trap_contacts(id, None)
    }
    /// Contact effects may relocate or kill the body. Never overwrite their
    /// authoritative result with the integrator's pre-contact local cursor.
    fn contact_motion_override(
        &self,
        entity: PhysicsEntity,
        at: Location,
        frame: u8,
        motion: &MotionState,
    ) -> Option<(Location, u8, MotionState)> {
        let PhysicsEntity::Actor(id) = entity else {
            return None;
        };
        let actor = &self.actors[&id];
        (actor.location != at
            || actor.orientation != frame
            || !actor.motion.same_kinematics(motion)
            || !actor.alive())
        .then(|| (actor.location, actor.orientation, actor.motion.clone()))
    }

    fn integrate(
        &mut self,
        entity: PhysicsEntity,
        mut at: Location,
        mut frame: u8,
        body: &BodySpec,
        mut motion: MotionState,
        tick: u64,
    ) -> Result<(Location, u8, MotionState), GameError> {
        crate::diagnostics::physics_step();
        if motion.active_fall.is_some()
            && !self.fall_motion_continues(entity, at, frame, body, &motion)
        {
            motion.active_fall = None;
        }
        let gravity = self.effective_gravity(entity, at, frame, body);
        for axis in 0..3 {
            let resting = motion.velocity[axis] == 0
                && self.gravity_axis_blocked(entity, at, frame, body, gravity, axis);
            if resting {
                motion.acceleration_remainder[axis] = 0;
                continue;
            }
            let numerator = gravity[axis] + motion.acceleration_remainder[axis];
            motion.velocity[axis] += numerator / body.cells.len() as i64;
            motion.acceleration_remainder[axis] = numerator % body.cells.len() as i64;
        }
        cap_velocity(&mut motion.velocity);
        let mut delta = [0; 3];
        for (axis, component) in delta.iter_mut().enumerate() {
            motion.displacement[axis] += motion.velocity[axis];
            *component = motion.displacement[axis] / CELL;
        }
        if delta != [0; 3] {
            if let Some((next, next_frame)) = self.translate_body(entity, at, frame, body, delta) {
                at = next;
                frame = next_frame;
                for (axis, component) in delta.iter().enumerate() {
                    motion.displacement[axis] -= component * CELL;
                }
                self.publish_physical_entry(entity, at, frame, &motion)?;
                if let Some(authoritative) =
                    self.contact_motion_override(entity, at, frame, &motion)
                {
                    return Ok(authoritative);
                }
            } else {
                for axis in 0..3 {
                    if delta[axis] == 0 {
                        continue;
                    }
                    let mut component = [0; 3];
                    component[axis] = delta[axis];
                    if let Some((next, next_frame)) =
                        self.translate_body(entity, at, frame, body, component)
                    {
                        at = next;
                        frame = next_frame;
                        motion.displacement[axis] -= delta[axis] * CELL;
                        self.publish_physical_entry(entity, at, frame, &motion)?;
                        if let Some(authoritative) =
                            self.contact_motion_override(entity, at, frame, &motion)
                        {
                            return Ok(authoritative);
                        }
                    } else {
                        let normal = rotate_vector(frame, component.map(|v| -v.signum()));
                        let other_actor = self.body_cells(at, frame, body).and_then(|cells| {
                            cells.into_iter().find_map(|(cell, rotation)| {
                                let dir =
                                    Direction::from_delta(rotate_vector(rotation, component))?;
                                let (target, _) = self.world.physics_neighbor(cell, dir)?;
                                self.actors
                                    .at(&self.world, target)
                                    .keys()
                                    .copied()
                                    .find(|id| {
                                        entity != PhysicsEntity::Actor(*id)
                                            && self.actors[id].alive()
                                    })
                            })
                        });
                        self.physics.impacts.push(Impact {
                            entity,
                            at_tick: tick,
                            location: at,
                            axis,
                            normal,
                            other_actor,
                            incoming_velocity: motion.velocity[axis],
                            mass: match entity {
                                PhysicsEntity::Actor(_) => u64::from(body.mass),
                                PhysicsEntity::Item(id) => self.items[&id].quantity,
                            },
                        });
                        let damage = crate::combat::impact_damage(motion.velocity[axis]);
                        motion.velocity[axis] = 0;
                        motion.displacement[axis] = 0;
                        motion.acceleration_remainder[axis] = 0;
                        if let PhysicsEntity::Actor(id) = entity {
                            {
                                let mut actor = self.actors.get_mut(&id).expect("integrated actor");
                                actor.location = at;
                                actor.orientation = frame;
                                actor.motion = motion.clone();
                            }
                            if damage > 0 {
                                let damage = crate::damage::DamageSpec::new(
                                    vec![crate::damage::DamageComponent::fixed(
                                        crate::combat::DamageType::Impact,
                                        None,
                                        damage,
                                    )],
                                    None,
                                )
                                .map_err(|_| {
                                    GameError::Rule(crate::abilities::RuleError::InvalidDefinition)
                                })?;
                                // Keep the episode until the impact has settled. A deleted
                                // source is safely unattributed; a detached source must first
                                // arrive through its load-only region requirement.
                                let cause = match motion.active_fall {
                                    Some(fall) if self.detached_actor(fall.owner) => {
                                        return Err(GameError::UnknownActor);
                                    }
                                    Some(fall)
                                        if self
                                            .actors
                                            .get(&fall.owner)
                                            .is_some_and(|owner| owner.combat.is_some()) =>
                                    {
                                        Some(crate::earned_growth::FatalCause {
                                            owner: fall.owner,
                                            origin:
                                                crate::earned_growth::FatalOrigin::Displacement {
                                                    episode: fall.episode,
                                                },
                                        })
                                    }
                                    _ => None,
                                };
                                if let Some(cause) = cause {
                                    self.apply_damage_with_cause(id, &damage, Some(&cause))?;
                                } else {
                                    self.apply_damage(id, &damage)?;
                                }
                                if !self.alive(id) {
                                    let actor = &self.actors[&id];
                                    return Ok((
                                        actor.location,
                                        actor.orientation,
                                        MotionState::default(),
                                    ));
                                }
                            }
                            // The collision has already happened. Settle its
                            // damage before a trap can relocate the survivor.
                            self.reconcile_trap_contacts(id, Some(normal))?;
                            if let Some(authoritative) =
                                self.contact_motion_override(entity, at, frame, &motion)
                            {
                                return Ok(authoritative);
                            }
                        }
                    }
                }
            }
        }
        // Every impact in this physics step receives the pending episode.
        // Retire only after all components settle, preserving harmless contact
        // and earlier nonlethal impacts while another gravity axis continues.
        if motion.active_fall.is_some()
            && !self.fall_motion_continues(entity, at, frame, body, &motion)
        {
            motion.active_fall = None;
        }
        Ok((at, frame, motion))
    }
}
fn cap_velocity(v: &mut [i64; 3]) {
    let squared: u128 = v.iter().map(|n| u128::from(n.unsigned_abs()).pow(2)).sum();
    if squared > (TERMINAL as u128).pow(2) {
        let root = squared.isqrt();
        let ceiling = root + u128::from(root * root != squared);
        for n in v {
            *n = (i128::from(*n) * i128::from(TERMINAL) / ceiling as i128) as i64;
        }
    }
}

#[cfg(test)]
mod definition_sharing_tests {
    use super::*;
    use crate::Action;
    use std::num::NonZeroU64;
    use tor_world::{Extent, Position, Region, World};

    #[test]
    fn body_edits_detach_snapshots_and_keep_checkpoint_encoding() {
        let mut game = Game::two_room(42, crate::test_creatures::content());
        let at = Location {
            region: RegionId(1),
            position: Position { x: 1, y: 1, z: 0 },
        };
        let actor = game.spawn_actor(at, NonZeroU64::new(100).unwrap()).unwrap();
        game.observe(actor).unwrap();
        let old = game.clone();
        let body = BodySpec {
            cells: vec![[0, 0, 0], [0, 1, 0]],
            eye: [0, 1, 0],
            mass: 97,
        };
        game.set_body(actor, body.clone()).unwrap();
        let extra = Location {
            position: Position { x: 1, y: 2, z: 0 },
            ..at
        };
        assert!(old.actors.at(&old.world, extra).is_empty());
        assert!(game.actors.at(&game.world, extra).contains_key(&actor));
        assert_eq!(&*old.actors[&actor].body, &BodySpec::default());
        assert_eq!(&*game.actors[&actor].body, &body);
        let mut shared = crate::checkpoint::SharedState::default();
        let snapshot = game.checkpoint(&mut shared);
        let encoded = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(
            crate::checkpoint_fixture::actor(
                &serde_json::to_value(&shared).unwrap(),
                encoded["actors"].as_u64().unwrap() as usize,
                &actor.0.to_string()
            )["body"],
            serde_json::to_value(&body).unwrap()
        );
        let decoded = serde_json::from_value(encoded).unwrap();
        let restored = Game::restore_checkpoint(decoded, &shared, game.content().clone()).unwrap();
        assert_eq!(restored, game);
        assert_eq!(
            restored.actors.at(&restored.world, extra),
            game.actors.at(&game.world, extra)
        );
    }

    #[test]
    fn readiness_changes_do_not_copy_unrelated_body_definitions() {
        for unrelated in [16, 256, 4096] {
            let mut world = World::new(vec![], vec![]).unwrap();
            world
                .add_region(Region {
                    id: RegionId(1),
                    name: "actors".into(),
                    bounds: Extent::new(unrelated + 2, 3, 1).unwrap(),
                })
                .unwrap();
            let mut game = Game::new(world, 42, crate::test_creatures::content());
            for x in 0..=unrelated {
                game.spawn_actor(
                    Location {
                        region: RegionId(1),
                        position: Position { x, y: 1, z: 0 },
                    },
                    NonZeroU64::new(100).unwrap(),
                )
                .unwrap();
            }
            game.observe(ActorId(1)).unwrap();
            let old = game.clone();
            let before = BODY_DEFINITION_COPIES.with(|copies| copies.get());
            game.act(ActorId(1), Action::Wait).unwrap();
            let copied = BODY_DEFINITION_COPIES.with(|copies| copies.get()) - before;
            assert_eq!(copied, 0, "unrelated actors: {unrelated}");
            assert_eq!(old.next_actor(), Some(ActorId(1)));
            assert_eq!(game.next_actor(), Some(ActorId(2)));
            assert_eq!(old.actors[&ActorId(1)].body, game.actors[&ActorId(1)].body);
        }
    }
}

#[cfg(test)]
#[path = "creature_slide_tests.rs"]
mod creature_slide_tests;
