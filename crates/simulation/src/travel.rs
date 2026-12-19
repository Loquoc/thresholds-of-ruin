//! Actor knowledge is refreshed only at authoritative perception boundaries.
//! Planning never reads current terrain or undiscovered topology.
use crate::navigation_map::RegionMap;
use crate::{ActorId, Game, GameError};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use tor_world::{Direction, Location, Position};

const DIRECTIONS: [Direction; 6] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
    Direction::Up,
    Direction::Down,
];

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Navigation {
    pub(super) cells: RegionMap<Location, bool>,
    pub(super) places: RegionMap<Location, crate::PlaceName>,
    pub(super) edges: RegionMap<(Location, Direction), KnownEdge>,
}

/// A traversal requirement learned with a disclosed edge, never inferred from
/// hidden geometry while planning. Ordinary physical portals need no flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct KnownEdge {
    pub destination: Location,
    pub rotation: u8,
    pub requires_flight: bool,
}
impl KnownEdge {
    #[cfg(test)]
    pub(crate) fn ordinary(destination: Location, rotation: u8) -> Self {
        Self {
            destination,
            rotation,
            requires_flight: false,
        }
    }
    fn traversable(self, flying: bool) -> Option<(Location, u8)> {
        (!self.requires_flight || flying).then_some((self.destination, self.rotation))
    }
}
impl<'de> serde::Deserialize<'de> for KnownEdge {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            destination: Location,
            rotation: u8,
            requires_flight: bool,
        }
        let fields: Fields = crate::bounded::named_map(d)?;
        if fields.rotation >= 24 {
            return Err(serde::de::Error::custom("invalid remembered rotation"));
        }
        Ok(Self {
            destination: fields.destination,
            rotation: fields.rotation,
            requires_flight: fields.requires_flight,
        })
    }
}

impl Navigation {
    pub(crate) fn checkpoint_valid(&self, world: &tor_world::World) -> bool {
        self.places.iter().all(|(location, place)| {
            self.cells.contains_key(location) && crate::places::valid_name(&place.name)
        }) && self.cells.keys().all(|location| world.knows(*location))
            && self.edges.iter().all(|((from, direction), edge)| {
                DIRECTIONS.contains(direction)
                    && edge.rotation < 24
                    && self.cells.contains_key(from)
                    && self.cells.contains_key(&edge.destination)
                    && (!edge.requires_flight
                        || matches!(direction, Direction::Up | Direction::Down))
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TravelStep {
    pub direction: Direction,
    pub destination: Location,
}

type Node = (Location, u8);
/// A search-local table probed by key: deterministic and unkeyed, since
/// nothing observable depends on its iteration order.
type SearchMap<K, V> = crate::content_ids::IdMap<K, V>;

type Offset = (i32, i32, i32);
type ProjectedCell = (Location, u8, bool);

/// Read-only chart lookup for one perception boundary. Compact scenes use a
/// bounded rectangular index; widely separated stair/portal offsets stay sparse.
struct ProjectedCells {
    values: Vec<ProjectedCell>,
    index: OffsetIndex,
}

pub(crate) enum OffsetIndex {
    Dense {
        origin: Offset,
        size: [usize; 3],
        slots: Vec<usize>,
    },
    Sparse(std::collections::HashMap<Offset, usize>),
}

impl OffsetIndex {
    pub(crate) fn new(offsets: &[Offset]) -> Self {
        let dense = offsets.first().and_then(|&(x, y, z)| {
            let mut lo = [x, y, z];
            let mut hi = lo;
            for &(x, y, z) in offsets {
                for (axis, value) in [x, y, z].into_iter().enumerate() {
                    lo[axis] = lo[axis].min(value);
                    hi[axis] = hi[axis].max(value);
                }
            }
            let size = [0, 1, 2].map(|axis| (i64::from(hi[axis]) - i64::from(lo[axis]) + 1) as u64);
            let volume = size.into_iter().try_fold(1u64, u64::checked_mul)?;
            // At most eight index slots per disclosed cell, capped at 2 MiB
            // on a 64-bit host. Sparse scenes never allocate their bounding box.
            if volume > offsets.len().saturating_mul(8).min(262_144) as u64 {
                return None;
            }
            Some(Self::Dense {
                origin: (lo[0], lo[1], lo[2]),
                size: size.map(|n| n as usize),
                slots: vec![usize::MAX; volume as usize],
            })
        });
        let Some(mut index) = dense else {
            return Self::Sparse(
                offsets
                    .iter()
                    .copied()
                    .enumerate()
                    .map(|(i, p)| (p, i))
                    .collect(),
            );
        };
        for (i, offset) in offsets.iter().enumerate() {
            let slot = index
                .dense_slot(offset)
                .expect("authored offset lies in its bounds");
            if let Self::Dense { slots, .. } = &mut index {
                slots[slot] = i;
            }
        }
        index
    }

    fn dense_slot(&self, &(x, y, z): &Offset) -> Option<usize> {
        let Self::Dense { origin, size, .. } = self else {
            return None;
        };
        let delta = [
            i64::from(x) - i64::from(origin.0),
            i64::from(y) - i64::from(origin.1),
            i64::from(z) - i64::from(origin.2),
        ];
        if (0..3).any(|axis| delta[axis] < 0 || delta[axis] >= size[axis] as i64) {
            return None;
        }
        let [x, y, z] = delta.map(|n| n as usize);
        Some((x * size[1] + y) * size[2] + z)
    }

    pub(crate) fn get(&self, offset: &Offset) -> Option<usize> {
        match self {
            Self::Dense { slots, .. } => {
                let value = slots[self.dense_slot(offset)?];
                (value != usize::MAX).then_some(value)
            }
            Self::Sparse(map) => map.get(offset).copied(),
        }
    }
}

impl ProjectedCells {
    fn new(scene: &[tor_world::SightCell], world: &tor_world::World) -> Self {
        let offsets: Vec<_> = scene
            .iter()
            .map(|c| (c.offset.x, c.offset.y, c.offset.z))
            .collect();
        Self {
            index: OffsetIndex::new(&offsets),
            values: scene
                .iter()
                .map(|c| (c.location, c.rotation, world.opaque(c.location)))
                .collect(),
        }
    }

    fn get(&self, offset: &Offset) -> Option<&ProjectedCell> {
        self.values.get(self.index.get(offset)?)
    }
}

/// One remembered edge as a route reads it: whether it lands on a known open
/// cell is fixed for the search, because the knowledge it borrows cannot change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RowEdge {
    to: Location,
    rotation: u8,
    open: bool,
}

/// A cell's traversable edges in [`DIRECTIONS`] order.
type Row = [Option<RowEdge>; 6];

/// One ordered search shared by targets in a single read-only decision.
pub(crate) struct RouteSearch<'a> {
    knowledge: &'a Navigation,
    /// The actor's locomotion and step costs, fixed for the borrowed search.
    flying: bool,
    stationary: bool,
    steps: Vec<(Direction, Option<u64>)>,
    /// Each visited cell's row, read from the knowledge maps once per search.
    /// A diagonal step reads its own row and both side cells' rows.
    ///
    /// These maps are only probed by key, never iterated: the queue alone
    /// orders the search, so they need no ordered keys.
    rows: RefCell<SearchMap<Location, Row>>,
    start: Node,
    queue: BTreeSet<(u128, u64, Node)>,
    distances: SearchMap<Node, u128>,
    previous: SearchMap<Node, (Node, Direction)>,
    settled: SearchMap<Location, Node>,
    order: u64,
    started: bool,
}

impl<'a> RouteSearch<'a> {
    fn new(actor: &'a crate::Actor, knowledge: &'a Navigation, start: Node) -> Self {
        let locomotion = actor.locomotion();
        Self {
            knowledge,
            flying: locomotion.flying,
            stationary: locomotion.stationary,
            steps: DIRECTIONS
                .into_iter()
                .chain(
                    Direction::HORIZONTAL
                        .into_iter()
                        .filter(|d| d.components().is_some()),
                )
                .map(|direction| (direction, actor.movement_duration(direction).ok()))
                .collect(),
            rows: RefCell::default(),
            start,
            queue: BTreeSet::from([(0, 0, start)]),
            distances: SearchMap::from_iter([(start, 0)]),
            previous: SearchMap::default(),
            settled: SearchMap::default(),
            order: 0,
            started: false,
        }
    }

    pub(crate) fn route(&mut self, destination: Location) -> Result<Vec<TravelStep>, GameError> {
        let mut remaining = usize::MAX;
        self.route_bounded(destination, &mut remaining)?
            .ok_or(GameError::Blocked)
    }

    /// None means budget exhaustion, not an unreachable destination. Speculative
    /// callers share the budget across queries and must not score it as escape.
    pub(crate) fn route_bounded(
        &mut self,
        destination: Location,
        remaining: &mut usize,
    ) -> Result<Option<Vec<TravelStep>>, GameError> {
        self.route_filtered(destination, remaining, |_, _, _| true)
    }

    // Filtering applies only to a fresh frontier, held privately by its caller.
    fn route_filtered(
        &mut self,
        destination: Location,
        remaining: &mut usize,
        allows: impl Fn(Node, Direction, Node) -> bool,
    ) -> Result<Option<Vec<TravelStep>>, GameError> {
        if self.knowledge.cells.get(&destination) != Some(&false) {
            return Err(GameError::Blocked);
        }
        if !self.started {
            crate::diagnostics::route_search();
            self.started = true;
        }
        while !self.settled.contains_key(&destination) {
            if *remaining == 0 {
                return Ok(None);
            }
            let Some((cost, _, node)) = self.queue.pop_first() else {
                return Err(GameError::Blocked);
            };
            if self.distances[&node] != cost {
                continue;
            }
            *remaining -= 1;
            self.settled.entry(node.0).or_insert(node);
            self.expand(cost, node, &allows);
        }
        let mut route = Vec::new();
        let mut cursor = self.settled[&destination];
        while cursor != self.start {
            let (parent, direction) = self.previous[&cursor];
            route.push(TravelStep {
                direction,
                destination: cursor.0,
            });
            cursor = parent;
        }
        route.reverse();
        Ok(Some(route))
    }

    /// The same remembered transitions used by routing, without reading terrain.
    pub(crate) fn remembered_steps(&self) -> Vec<(Direction, Location, u8)> {
        self.remembered_steps_from(self.start.0, self.start.1)
    }

    pub(crate) fn remembered_steps_from(
        &self,
        at: Location,
        frame: u8,
    ) -> Vec<(Direction, Location, u8)> {
        self.steps
            .iter()
            .filter_map(|&(direction, duration)| {
                duration?;
                self.step((at, frame), direction)
                    .map(|(at, orientation)| (direction, at, orientation))
            })
            .collect()
    }

    fn expand(&mut self, cost: u128, node: Node, allows: &impl Fn(Node, Direction, Node) -> bool) {
        if self.stationary {
            return;
        }
        // Every step leaves from this node's own row: read it once.
        let row = self.row(node.0);
        for index in 0..self.steps.len() {
            let (direction, duration) = self.steps[index];
            if let Some(next) = self.step_from(&row, node, direction) {
                if !allows(node, direction, next) {
                    continue;
                }
                let Some(duration) = duration else {
                    continue;
                };
                let next_cost = cost + u128::from(duration);
                if self.distances.get(&next).is_none_or(|old| next_cost < *old) {
                    self.distances.insert(next, next_cost);
                    self.previous.insert(next, (node, direction));
                    self.order += 1;
                    self.queue.insert((next_cost, self.order, next));
                }
            }
        }
    }
    fn step(&self, node: Node, direction: Direction) -> Option<Node> {
        if self.stationary {
            return None;
        }
        self.step_from(&self.row(node.0), node, direction)
    }

    /// [`Self::step`] given `node`'s own row, as [`Self::row`] reads it.
    fn step_from(&self, row: &Row, node: Node, direction: Direction) -> Option<Node> {
        if self.stationary {
            return None;
        }
        let own =
            |direction: Direction| match DIRECTIONS.iter().position(|known| *known == direction) {
                Some(index) => row[index],
                None => self.read_edge(node.0, direction),
            };
        let local = direction.rotated(node.1);
        let edge = if let Some((a, b)) = local.components() {
            let path = |first, second: Direction| {
                let side = own(first).filter(|side| side.open)?;
                let end = self.edge(side.to, second.rotated(side.rotation))?;
                Some(RowEdge {
                    rotation: tor_world::compose_rotation(side.rotation, end.rotation),
                    ..end
                })
            };
            match (path(a, b), path(b, a)) {
                (Some(a), Some(b)) if a == b => Some(a),
                (Some(a), None) | (None, Some(a)) => Some(a),
                _ => None,
            }
        } else {
            own(local)
        };
        // Both orders must agree before the shared end is checked for being open.
        let edge = edge.filter(|edge| edge.open)?;
        Some((edge.to, tor_world::compose_rotation(node.1, edge.rotation)))
    }

    /// The remembered edge leaving `at` toward `direction`, from its row.
    fn edge(&self, at: Location, direction: Direction) -> Option<RowEdge> {
        let Some(index) = DIRECTIONS.iter().position(|known| *known == direction) else {
            return self.read_edge(at, direction);
        };
        self.row(at)[index]
    }

    /// `at`'s row, read from the knowledge maps on its first use in this search.
    fn row(&self, at: Location) -> Row {
        if let Some(row) = self.rows.borrow().get(&at) {
            return *row;
        }
        let row = self.read_row(at);
        self.rows.borrow_mut().insert(at, row);
        row
    }

    /// Every [`DIRECTIONS`] edge leaving `at`, as [`Self::read_edge`] reads
    /// each. A cell's edges are adjacent in key order, since `North` is the
    /// least direction, so one ordered range replaces a lookup per direction.
    fn read_row(&self, at: Location) -> Row {
        let mut row = [None; DIRECTIONS.len()];
        let Some(bucket) = self.knowledge.edges.region(at.region) else {
            return row;
        };
        let leaving = bucket
            .range((at, Direction::North)..)
            .take_while(|((from, _), _)| *from == at);
        for (&(_, direction), &edge) in leaving {
            if let Some(index) = DIRECTIONS.iter().position(|known| *known == direction) {
                row[index] = self.row_edge(edge);
            }
        }
        row
    }

    fn read_edge(&self, at: Location, direction: Direction) -> Option<RowEdge> {
        self.row_edge(*self.knowledge.edges.get(&(at, direction))?)
    }

    fn row_edge(&self, edge: KnownEdge) -> Option<RowEdge> {
        let (to, rotation) = edge.traversable(self.flying)?;
        Some(RowEdge {
            to,
            rotation,
            open: self.knowledge.cells.get(&to) == Some(&false),
        })
    }
}

/// Where the far end of a link from `cell` must appear in the actor's scene for
/// the link to count as seen: the adjacent offset, or, for the abstract stair
/// the actor stands on, the landing occurrence beyond physical sight.
fn linked_offset(
    world: &tor_world::World,
    body: &crate::BodySpec,
    cell: &tor_world::SightCell,
    direction: Direction,
    local: Direction,
) -> Position {
    let origin = Position { x: 0, y: 0, z: 0 };
    if cell.offset == origin && world.is_stair(cell.location, local) {
        return crate::observation::stair_landing_offset(body, local);
    }
    let (dx, dy, dz) = direction.delta();
    Position {
        x: cell.offset.x + dx,
        y: cell.offset.y + dy,
        z: cell.offset.z + dz,
    }
}

impl Game {
    /// Whether the scene changes the inputs used to learn connections. The
    /// caller must separately account for geometry edits. Translating a chart
    /// preserves its disclosed adjacencies; abstract stairs are conservative
    /// because their landing offsets are anchored to the observer's origin.
    pub fn navigation_scene_changed(
        &self,
        before: &[tor_world::SightCell],
        after: &[tor_world::SightCell],
    ) -> bool {
        if before.len() != after.len() {
            return true;
        }
        // An observer whose cached scene carried over hands in the very same
        // cells: a scene is never changed relative to itself.
        if std::ptr::eq(before, after) {
            return false;
        }
        crate::diagnostics::navigation_scene_cells_compared(before.len());
        let Some((first, next)) = before.first().zip(after.first()) else {
            return false;
        };
        let delta = |a: Position, b: Position| {
            [
                i64::from(b.x) - i64::from(a.x),
                i64::from(b.y) - i64::from(a.y),
                i64::from(b.z) - i64::from(a.z),
            ]
        };
        let translation = delta(first.offset, next.offset);
        if before.iter().zip(after).any(|(a, b)| {
            a.location != b.location
                || a.rotation != b.rotation
                || a.wall != b.wall
                || delta(a.offset, b.offset) != translation
        }) {
            return true;
        }
        translation != [0; 3]
            && after.iter().any(|cell| {
                self.world.is_stair(cell.location, Direction::Up)
                    || self.world.is_stair(cell.location, Direction::Down)
            })
    }

    /// Capture only connections whose two ends appear adjacent in the perceived
    /// scene. Merely knowing two cells never reveals an unseen link between them.
    pub fn refresh_navigation(&mut self) {
        for id in self.actors.keys().copied().collect::<Vec<_>>() {
            let scene = self.scene(id).expect("existing actor");
            self.refresh_navigation_scene(id, &scene);
        }
    }

    /// Reuse a scene produced by this game at the current decision boundary.
    /// The scene has unique offsets, as produced by `Game::scene`. This is
    /// backend-only; caller-supplied protocol data must never enter here.
    pub fn refresh_navigation_scene(&mut self, id: ActorId, scene: &[tor_world::SightCell]) {
        self.refresh_places(id, scene);
        let can_use_stairs = self.can_use_abstract_stairs(id);
        let flying = self.actors[&id].locomotion().flying;
        let knowledge = self.navigation.entry(id).or_default();
        let mut sources: Vec<_> = scene.iter().collect();
        // Stable grouping retains the chart's last valid proposal for aliases.
        sources.sort_by_key(|cell| cell.location);
        let location_key =
            |at: Location| (at.region.0, at.position.x, at.position.y, at.position.z);
        let disclosed: std::collections::HashSet<_> = scene
            .iter()
            .map(|cell| location_key(cell.location))
            .collect();
        // Membership only: hashing never determines an authoritative order.
        let projected = ProjectedCells::new(scene, &self.world);
        let mut adjacency = self.world.adjacency();
        let mut edges = Vec::new();
        // Travel only ever uses known walkable cells, so a cell is remembered
        // once it has been seen walkable. It is then kept, marked opaque if it
        // closes, so places and links stay valid. Floors, ceilings and walls
        // that were never walkable aren't stored; routing treats them exactly
        // like unknown cells.
        let mut cells = BTreeMap::new();
        for group in sources.chunk_by(|a, b| a.location == b.location) {
            let from = group[0].location;
            let offset = group[0].offset;
            let opaque = projected
                .get(&(offset.x, offset.y, offset.z))
                .expect("source is disclosed")
                .2;
            match knowledge.cells.get(&from) {
                Some(&known) if known != opaque => {
                    cells.insert(from, opaque);
                }
                None if !opaque => {
                    cells.insert(from, false);
                }
                _ => {}
            }
            let mut proposed = [None; 6];
            for cell in group.iter().filter(|_| !opaque) {
                for direction in DIRECTIONS {
                    let local = direction.rotated(cell.rotation);
                    if !can_use_stairs && self.world.is_stair(cell.location, local) {
                        continue;
                    }
                    let requires_flight = matches!(local, Direction::Up | Direction::Down)
                        && self.world.passage(cell.location, local).is_none()
                        && !self.world.is_stair(cell.location, local);
                    if requires_flight && !flying {
                        continue;
                    }
                    let offset =
                        linked_offset(&self.world, &self.actors[&id].body, cell, direction, local);
                    let Some(&(seen, frame, target_opaque)) =
                        projected.get(&(offset.x, offset.y, offset.z))
                    else {
                        continue;
                    };
                    if target_opaque {
                        continue;
                    }
                    let Some((to, turns)) = adjacency.resolve(cell.location, local) else {
                        continue;
                    };
                    // Cached scene opacity validates admission; both ends appear in this
                    // scene, so no undisclosed topology enters navigation knowledge.
                    if seen == to && frame == tor_world::compose_rotation(cell.rotation, turns) {
                        let bit = DIRECTIONS
                            .iter()
                            .position(|direction| *direction == local)
                            .expect("rotations preserve cardinal directions");
                        proposed[bit] = Some(KnownEdge {
                            destination: to,
                            rotation: turns,
                            requires_flight,
                        });
                    }
                }
            }
            // Compare each source once. Undisclosed old endpoints stay stale;
            // valid new proposals replace them. Avoid provisional deletions,
            // duplicate proposals and sorting the whole edge patch.
            let mut previous = [None; 6];
            if let Some(bucket) = knowledge.edges.region(from.region) {
                for (&(_, direction), &value) in
                    bucket.range((from, Direction::North)..=(from, Direction::Down))
                {
                    if let Some(bit) = DIRECTIONS.iter().position(|d| *d == direction) {
                        previous[bit] = Some(value);
                    }
                }
            }
            for (bit, direction) in DIRECTIONS.into_iter().enumerate() {
                let next = if !can_use_stairs && self.world.is_stair(from, direction) {
                    None
                } else {
                    proposed[bit].or_else(|| {
                        previous[bit]
                            .filter(|edge| !disclosed.contains(&location_key(edge.destination)))
                    })
                };
                if next != previous[bit] {
                    edges.push(((from, direction), next));
                }
            }
        }
        if !cells.is_empty() || !edges.is_empty() {
            // Copy-on-write detaches only when knowledge actually changes.
            let knowledge = &mut **knowledge;
            knowledge.cells.extend(cells);
            for (key, value) in edges {
                if let Some(value) = value {
                    knowledge.edges.insert(key, value);
                } else {
                    knowledge.edges.remove(&key);
                }
            }
        }
    }

    pub fn known_cells(&self, actor: ActorId) -> impl Iterator<Item = Location> + '_ {
        self.navigation
            .get(&actor)
            .into_iter()
            .flat_map(|n| n.cells.keys().copied())
    }

    /// Stable minimum-tick search in remembered topology, including orientation.
    pub fn travel_route(
        &self,
        actor: ActorId,
        destination: Location,
    ) -> Result<Vec<TravelStep>, GameError> {
        self.route_search(actor)?.route(destination)
    }

    /// Borrowed decision-local frontier: it cannot outlive a mutation of this game.
    pub(crate) fn route_search(&self, actor: ActorId) -> Result<RouteSearch<'_>, GameError> {
        let actor_state = self.actors.get(&actor).ok_or(GameError::UnknownActor)?;
        let knowledge = self.navigation.get(&actor).ok_or(GameError::Blocked)?;
        Ok(RouteSearch::new(
            actor_state,
            knowledge,
            (actor_state.location, actor_state.orientation),
        ))
    }

    /// One bounded retry: current movement must admit the first remembered edge,
    /// while onward planning sees only known topology and disclosed blockers.
    pub(crate) fn pursuit_detour(
        &self,
        actor: ActorId,
        destination: Location,
        occupied: &BTreeSet<Location>,
    ) -> Option<Direction> {
        let mut search = self.route_search(actor).ok()?;
        let start = search.start;
        let mut remaining = crate::ai_approach::DETOUR_NODE_BUDGET;
        let route = search
            .route_filtered(destination, &mut remaining, |node, direction, next| {
                next.0 != start.0
                    && !occupied.contains(&next.0)
                    && (node != start
                        || (!self.condition_blocks_action(actor, &crate::Action::Move(direction))
                            && self.actor_translation(actor, direction) == Some(next)))
            })
            .ok()??;
        route.first().map(|step| step.direction)
    }

    /// Evaluate a prospective disclosed step without moving the actor or
    /// learning topology. The caller supplies the legal post-step body frame.
    pub(crate) fn route_search_from(
        &self,
        actor: ActorId,
        location: Location,
        orientation: u8,
    ) -> Result<RouteSearch<'_>, GameError> {
        let actor_state = self.actors.get(&actor).ok_or(GameError::UnknownActor)?;
        let knowledge = self.navigation.get(&actor).ok_or(GameError::Blocked)?;
        if knowledge.cells.get(&location) != Some(&false) {
            return Err(GameError::Blocked);
        }
        Ok(RouteSearch::new(
            actor_state,
            knowledge,
            (location, orientation),
        ))
    }
}

#[cfg(test)]
impl Game {
    /// Stable minimum-tick search in remembered topology, including orientation.
    fn reference_travel_route(
        &self,
        actor: ActorId,
        destination: Location,
    ) -> Result<Vec<TravelStep>, GameError> {
        let actor_state = self.actors.get(&actor).ok_or(GameError::UnknownActor)?;
        let knowledge = self.navigation.get(&actor).ok_or(GameError::Blocked)?;
        if knowledge.cells.get(&destination) != Some(&false) {
            return Err(GameError::Blocked);
        }
        let start = (actor_state.location, actor_state.orientation);
        let mut queue = BTreeSet::from([(0u128, 0u64, start)]);
        let mut distances = BTreeMap::from([(start, 0u128)]);
        let mut order = 0u64;
        let mut previous = BTreeMap::new();
        while let Some((cost, _, node)) = queue.pop_first() {
            if distances[&node] != cost {
                continue;
            }
            if node.0 == destination {
                let mut route = Vec::new();
                let mut cursor = node;
                while cursor != start {
                    let (parent, direction) = previous[&cursor];
                    route.push(TravelStep {
                        direction,
                        destination: cursor.0,
                    });
                    cursor = parent;
                }
                route.reverse();
                return Ok(route);
            }
            if actor_state.locomotion().stationary {
                continue;
            }
            for direction in DIRECTIONS.into_iter().chain(
                Direction::HORIZONTAL
                    .into_iter()
                    .filter(|d| d.components().is_some()),
            ) {
                let local = direction.rotated(node.1);
                let edge = if let Some((a, b)) = local.components() {
                    let path = |first, second: Direction| {
                        let (side, r1) = knowledge
                            .edges
                            .get(&(node.0, first))?
                            .traversable(actor_state.locomotion().flying)?;
                        if knowledge.cells.get(&side) != Some(&false) {
                            return None;
                        }
                        let (to, r2) = knowledge
                            .edges
                            .get(&(side, second.rotated(r1)))?
                            .traversable(actor_state.locomotion().flying)?;
                        Some((to, tor_world::compose_rotation(r1, r2)))
                    };
                    match (path(a, b), path(b, a)) {
                        (Some(a), Some(b)) if a == b => Some(a),
                        (Some(a), None) | (None, Some(a)) => Some(a),
                        _ => None,
                    }
                } else {
                    knowledge
                        .edges
                        .get(&(node.0, local))
                        .and_then(|edge| edge.traversable(actor_state.locomotion().flying))
                };
                if let Some((to, rotation)) = edge {
                    if knowledge.cells.get(&to) != Some(&false) {
                        continue;
                    }
                    let next = (to, tor_world::compose_rotation(node.1, rotation));
                    let Ok(duration) = actor_state.movement_duration(direction) else {
                        continue;
                    };
                    let next_cost = cost + u128::from(duration);
                    if distances.get(&next).is_none_or(|old| next_cost < *old) {
                        distances.insert(next, next_cost);
                        previous.insert(next, (node, direction));
                        order += 1;
                        queue.insert((next_cost, order, next));
                    }
                }
            }
        }
        Err(GameError::Blocked)
    }
}

#[cfg(test)]
impl Game {
    fn reference_refresh_navigation(&mut self) {
        for id in self.actors.keys().copied().collect::<Vec<_>>() {
            let scene = self.scene(id).expect("existing actor");
            self.refresh_places(id, &scene);
            let flying = self.actors[&id].locomotion().flying;
            let can_use_stairs = self.can_use_abstract_stairs(id);
            let knowledge = self.navigation.entry(id).or_default();
            let mut cells: BTreeMap<_, _> = knowledge.cells.iter().map(|(k, v)| (*k, *v)).collect();
            let mut edges: BTreeMap<_, _> = knowledge.edges.iter().map(|(k, v)| (*k, *v)).collect();
            let visible: BTreeSet<_> = scene.iter().map(|c| c.location).collect();
            edges.retain(|(from, direction), edge| {
                !(visible.contains(from) && visible.contains(&edge.destination))
                    && (can_use_stairs || !self.world.is_stair(*from, *direction))
            });
            for cell in &scene {
                let opaque = self.world.opaque(cell.location);
                if !opaque || cells.contains_key(&cell.location) {
                    cells.insert(cell.location, opaque);
                }
                if opaque {
                    continue;
                }
                for direction in DIRECTIONS {
                    let local = direction.rotated(cell.rotation);
                    if !can_use_stairs && self.world.is_stair(cell.location, local) {
                        continue;
                    }
                    let requires_flight = matches!(local, Direction::Up | Direction::Down)
                        && self.world.passage(cell.location, local).is_none()
                        && !self.world.is_stair(cell.location, local);
                    if requires_flight && !flying {
                        continue;
                    }
                    let Some(to) = self.world.step(cell.location, local) else {
                        continue;
                    };
                    let turns = self.world.crossing_rotation(cell.location, local);
                    let offset =
                        linked_offset(&self.world, &self.actors[&id].body, cell, direction, local);
                    if (!self.world.opaque(to) || cells.contains_key(&to))
                        && scene.iter().any(|other| {
                            other.location == to
                                && !other.wall
                                && other.offset == offset
                                && other.rotation
                                    == tor_world::compose_rotation(cell.rotation, turns)
                        })
                    {
                        edges.insert(
                            (cell.location, local),
                            KnownEdge {
                                destination: to,
                                rotation: turns,
                                requires_flight,
                            },
                        );
                    }
                }
            }
            knowledge.cells = RegionMap::default();
            knowledge.cells.extend(cells);
            knowledge.edges = RegionMap::default();
            knowledge.edges.extend(edges);
        }
    }
}

#[cfg(test)]
mod refresh_tests {
    use super::*;
    use crate::Action;
    use std::num::NonZeroU64;
    use tor_world::RegionId;

    #[test]
    fn translated_chart_reuse_matches_full_navigation_at_every_rotation() {
        let open = tor_world::World::new(
            vec![tor_world::Region {
                id: RegionId(1),
                name: "open".into(),
                bounds: tor_world::Extent::new(7, 5, 3).unwrap(),
            }],
            vec![],
        )
        .unwrap();
        for (fixture, template) in [
            Game::new(open, 42, crate::test_creatures::content()),
            Game::region_corridor(42, 2, crate::test_creatures::content()),
            Game::two_room_in_stone(42, crate::test_creatures::content()),
        ]
        .into_iter()
        .enumerate()
        {
            for dark in [false, true] {
                for frame in 0..24 {
                    let mut game = template.clone();
                    game.set_region_light(RegionId(1), !dark).unwrap();
                    let actor = game
                        .spawn_actor(
                            Location {
                                region: RegionId(1),
                                position: Position { x: 2, y: 1, z: 0 },
                            },
                            NonZeroU64::new(100).unwrap(),
                        )
                        .unwrap();
                    game.actors.get_mut(&actor).unwrap().orientation = frame;
                    let before = game.scene(actor).unwrap();
                    game.refresh_navigation();
                    let destinations: Vec<_> = before
                        .iter()
                        .filter(|c| !c.wall)
                        .map(|c| c.location)
                        .take(8)
                        .collect();
                    for destination in destinations {
                        let mut moved = game.clone();
                        if moved.teleport(actor, destination).is_err() {
                            continue;
                        }
                        let after = moved.scene(actor).unwrap();
                        let mut reference = moved.clone();
                        reference.reference_refresh_navigation();
                        if moved.navigation_scene_changed(&before, &after) {
                            moved.refresh_navigation_scene(actor, &after);
                        }
                        assert_eq!(
                            moved.navigation, reference.navigation,
                            "fixture {fixture}, dark {dark}, frame {frame}, at {destination:?}"
                        );
                        let known: Vec<_> = reference.known_cells(actor).collect();
                        for index in [0, known.len() / 2, known.len().saturating_sub(1)] {
                            if let Some(&target) = known.get(index) {
                                assert_eq!(
                                    moved.travel_route(actor, target),
                                    reference.travel_route(actor, target)
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn chart_translation_handles_extreme_offsets_and_keeps_stairs_conservative() {
        let mut game = Game::region_corridor(42, 1, crate::test_creatures::content());
        let location = Location {
            region: RegionId(1),
            position: Position { x: 2, y: 1, z: 0 },
        };
        let cell = tor_world::SightCell {
            physical: true,
            location,
            rotation: 0,
            wall: false,
            offset: Position {
                x: i32::MIN,
                y: 0,
                z: 0,
            },
            visible_faces: 0,
        };
        let translated = tor_world::SightCell {
            offset: Position {
                x: i32::MAX,
                y: 0,
                z: 0,
            },
            ..cell
        };
        assert!(!game.navigation_scene_changed(&[cell], &[translated]));
        game.register_named_anchors(
            RegionId(1),
            BTreeMap::from([("landing".into(), Position { x: 4, y: 1, z: 0 })]),
        )
        .unwrap();
        game.connect_named_stair(
            location,
            Direction::Down,
            tor_world::NamedAnchor {
                region: RegionId(1),
                name: "landing".into(),
            },
        )
        .unwrap();
        assert!(game.navigation_scene_changed(&[cell], &[translated]));
        assert!(!game.navigation_scene_changed(&[cell], &[cell]));
        assert!(game.navigation_scene_changed(&[cell], &[]));
        // An observer whose cached scene carried over across an action hands
        // in the same cells: that needs no comparison, while an equal copy
        // is still compared cell by cell.
        let scene = vec![cell; 64];
        let copy = scene.clone();
        let before = crate::diagnostics::work_counts();
        assert!(!game.navigation_scene_changed(&scene, &scene));
        let shared = crate::diagnostics::work_counts();
        assert!(!game.navigation_scene_changed(&scene, &copy));
        let copied = crate::diagnostics::work_counts();
        assert_eq!(
            shared.navigation_scene_cells_compared - before.navigation_scene_cells_compared,
            0,
            "a scene is never changed relative to itself"
        );
        assert_eq!(
            copied.navigation_scene_cells_compared - shared.navigation_scene_cells_compared,
            64,
            "an equal copy is still compared"
        );
    }

    #[test]
    fn bounded_offset_index_matches_hash_lookup_for_dense_sparse_and_extreme_charts() {
        let dense: Vec<_> = (-2..=2)
            .flat_map(|x| (-2..=2).flat_map(move |y| (-2..=2).map(move |z| (x, y, z))))
            .collect();
        for (offsets, is_dense) in [
            (dense, true),
            (vec![(0, 0, 0), (2, 0, 0), (0, 0, 0)], true),
            (vec![(0, 0, 0), (1000, 1000, 1000)], false),
            (
                vec![
                    (i32::MIN, i32::MIN, i32::MIN),
                    (i32::MAX, i32::MAX, i32::MAX),
                ],
                false,
            ),
            (vec![], false),
        ] {
            let index = OffsetIndex::new(&offsets);
            assert_eq!(matches!(index, OffsetIndex::Dense { .. }), is_dense);
            let reference: std::collections::HashMap<_, _> = offsets
                .iter()
                .copied()
                .enumerate()
                .map(|(i, p)| (p, i))
                .collect();
            for offset in offsets
                .iter()
                .chain([(1, 0, 0), (3, 0, 0), (i32::MIN, 0, 0), (i32::MAX, 0, 0)].iter())
            {
                assert_eq!(index.get(offset), reference.get(offset).copied());
            }
            if let OffsetIndex::Dense { slots, .. } = index {
                assert!(slots.len() <= offsets.len() * 8 && slots.len() <= 262_144);
            }
        }
    }

    #[test]
    fn disclosed_membership_keeps_navigation_independent_of_scene_order() {
        let mut game = Game::two_room_in_stone(42, crate::test_creatures::content());
        let actor = game
            .spawn_actor(
                Location {
                    region: RegionId(1),
                    position: Position { x: 4, y: 1, z: 0 },
                },
                NonZeroU64::new(100).unwrap(),
            )
            .unwrap();
        let mut scene = game.scene(actor).unwrap();
        let mut ordered = game.clone();
        ordered.refresh_navigation_scene(actor, &scene);
        scene.reverse();
        game.refresh_navigation_scene(actor, &scene);
        assert_eq!(game.navigation, ordered.navigation);
        for destination in game.known_cells(actor) {
            assert_eq!(
                game.travel_route(actor, destination),
                ordered.travel_route(actor, destination)
            );
        }
    }

    #[test]
    fn grouped_sources_match_full_scan_for_rotated_portal_aliases_and_stale_links() {
        let at = |x, y| Location {
            region: RegionId(1),
            position: Position { x, y, z: 0 },
        };
        let mut world = tor_world::World::new(
            vec![tor_world::Region {
                id: RegionId(1),
                name: "aliases".into(),
                bounds: tor_world::Extent::new(5, 3, 2).unwrap(),
            }],
            vec![],
        )
        .unwrap();
        world
            .connect(
                tor_world::Passage {
                    from: at(4, 1),
                    direction: Direction::East,
                    to: at(2, 0),
                },
                1,
            )
            .unwrap();
        world
            .connect(
                tor_world::Passage {
                    from: at(2, 0),
                    direction: Direction::North,
                    to: at(4, 1),
                },
                3,
            )
            .unwrap();
        let mut game = Game::new(world, 42, crate::test_creatures::content());
        let actor = game
            .spawn_actor(at(2, 1), NonZeroU64::new(100).unwrap())
            .unwrap();
        let scene = game.scene(actor).unwrap();
        assert!(
            scene.len()
                > scene
                    .iter()
                    .map(|c| c.location)
                    .collect::<BTreeSet<_>>()
                    .len()
        );
        for frame in [0, 1, 5, 12, 23] {
            game.actors.get_mut(&actor).unwrap().orientation = frame;
            for dark in [false, true, false] {
                game.set_region_light(RegionId(1), !dark).unwrap();
                let mut reference = game.clone();
                reference.reference_refresh_navigation();
                game.refresh_navigation();
                assert_eq!(
                    game.navigation, reference.navigation,
                    "frame {frame}, dark {dark}"
                );
            }
        }
        game.set_wall(at(3, 1), true).unwrap();
        let mut reference = game.clone();
        reference.reference_refresh_navigation();
        game.refresh_navigation();
        assert_eq!(game.navigation, reference.navigation);
    }

    #[test]
    fn dense_rotated_navigation_matches_full_scan_and_preserves_old_boundaries() {
        for cells in [2, 8] {
            let mut world = tor_world::World::new(vec![], vec![]).unwrap();
            world
                .add_chamber(tor_world::Region {
                    id: RegionId(1),
                    name: "dense-navigation".into(),
                    bounds: tor_world::Extent::new(32, 8, 8).unwrap(),
                })
                .unwrap();
            let mut game = Game::new(world, 42, crate::test_creatures::content());
            let actors: Vec<_> = (0..8)
                .map(|n| {
                    let actor = game
                        .spawn_actor(
                            Location {
                                region: RegionId(1),
                                position: Position {
                                    x: 2 + n * 3,
                                    y: 3,
                                    z: 3,
                                },
                            },
                            NonZeroU64::new(100).unwrap(),
                        )
                        .unwrap();
                    game.set_body(
                        actor,
                        crate::BodySpec {
                            cells: if cells == 2 {
                                vec![[0, 0, 0], [0, 0, 1]]
                            } else {
                                (0..2)
                                    .flat_map(|x| {
                                        (0..2).flat_map(move |y| (0..2).map(move |z| [x, y, z]))
                                    })
                                    .collect()
                            },
                            eye: [0, 0, 1],
                            mass: 80,
                        },
                    )
                    .unwrap();
                    actor
                })
                .collect();
            for frame in [0, 5, 12, 23] {
                let old = game.clone();
                let old_navigation = old.navigation.clone();
                for &actor in &actors {
                    game.actors.get_mut(&actor).unwrap().orientation = frame;
                }
                let mut reference = game.clone();
                reference.reference_refresh_navigation();
                game.refresh_navigation();
                assert_eq!(
                    game.navigation, reference.navigation,
                    "cells {cells}, frame {frame}"
                );
                assert_eq!(old.navigation, old_navigation);
                for &actor in &actors {
                    let destinations: Vec<_> = game.known_cells(actor).collect();
                    assert!(!destinations.is_empty());
                    for index in [0, destinations.len() / 2, destinations.len() - 1] {
                        let destination = destinations[index];
                        assert_eq!(
                            game.travel_route(actor, destination),
                            reference.travel_route(actor, destination),
                            "cells {cells}, frame {frame}, actor {actor:?}"
                        );
                    }
                }
                let before = game.navigation.clone();
                game.refresh_navigation();
                assert_eq!(
                    game.navigation, before,
                    "repeated refresh must be idempotent"
                );
            }
        }
    }

    #[test]
    fn expanded_navigation_refresh_preserves_dark_stale_edges_and_reveals_edits() {
        let mut world = tor_world::World::new(vec![], vec![]).unwrap();
        world
            .add_chamber(tor_world::Region {
                id: RegionId(1),
                name: "lighted knowledge".into(),
                bounds: tor_world::Extent::new(36, 5, 2).unwrap(),
            })
            .unwrap();
        let mut game = Game::new(world, 42, crate::test_creatures::content());
        let cell = |x| Location {
            region: RegionId(1),
            position: Position { x, y: 2, z: 0 },
        };
        let actor = game
            .spawn_actor(cell(2), NonZeroU64::new(100).unwrap())
            .unwrap();
        let refresh = |game: &mut Game| {
            let mut reference = game.clone();
            reference.reference_refresh_navigation();
            game.refresh_navigation();
            assert_eq!(game.navigation, reference.navigation);
        };
        refresh(&mut game);
        assert_eq!(game.navigation[&actor].cells.get(&cell(14)), Some(&false));
        let old = game.clone();
        game.set_region_light(RegionId(1), false).unwrap();
        game.set_wall(cell(14), true).unwrap();
        refresh(&mut game);
        assert_eq!(game.navigation[&actor].cells.get(&cell(14)), Some(&false));
        assert_eq!(old.navigation[&actor].cells.get(&cell(14)), Some(&false));
        game.set_cell_light(cell(14), true).unwrap();
        refresh(&mut game);
        assert_eq!(game.navigation[&actor].cells.get(&cell(14)), Some(&true));
        game.set_wall(cell(14), false).unwrap();
        refresh(&mut game);
        assert_eq!(game.navigation[&actor].cells.get(&cell(14)), Some(&false));
    }

    #[test]
    fn shared_search_matches_fresh_routes_across_target_orders_and_frames() {
        let mut world = tor_world::World::new(vec![], vec![]).unwrap();
        for id in 1..=2 {
            world
                .add_region(tor_world::Region {
                    id: RegionId(id),
                    name: format!("remembered-{id}"),
                    bounds: tor_world::Extent::new(12, 3, 1).unwrap(),
                })
                .unwrap();
        }
        let mut game = Game::new(world, 42, crate::test_creatures::content());
        let cells: Vec<_> = (0..24)
            .map(|n| Location {
                region: RegionId(1 + n / 12),
                position: Position {
                    x: (n % 12) as i32,
                    y: 1,
                    z: 0,
                },
            })
            .collect();
        let actor = game
            .spawn_actor(cells[0], NonZeroU64::new(100).unwrap())
            .unwrap();
        // Remembered edges may remain after hidden topology edits. Exercise
        // directed cycles, portal frames, equal-cost choices and unreachable cells.
        let mut knowledge = Navigation::default();
        knowledge.cells.extend(cells.iter().map(|&at| (at, false)));
        for n in 0..20 {
            for (offset, direction) in DIRECTIONS.into_iter().enumerate() {
                knowledge.edges.insert(
                    (cells[n], direction),
                    KnownEdge::ordinary(cells[(n + offset + 1) % 20], ((n + offset) % 24) as u8),
                );
            }
        }
        knowledge.cells.insert(cells[23], true);
        game.navigation
            .insert(actor, tor_world::Shared::new(knowledge));
        for frame in [0, 1, 5, 12, 23] {
            game.actors.get_mut(&actor).unwrap().orientation = frame;
            for order in 0..3 {
                let mut targets = cells.clone();
                match order {
                    1 => targets.reverse(),
                    2 => targets.rotate_left(11),
                    _ => {}
                }
                let mut search = game.route_search(actor).unwrap();
                for destination in targets.into_iter().chain(cells.iter().copied()) {
                    assert_eq!(
                        search.route(destination),
                        game.reference_travel_route(actor, destination),
                        "frame {frame}, order {order}, destination {destination:?}"
                    );
                }
            }
        }
    }

    /// Rows read once per search keep the per-step rules: a diagonal needs an
    /// open side cell, both orders must agree before the end is checked, and
    /// flight-only edges stay closed to walkers.
    #[test]
    fn remembered_rows_match_fresh_reads_with_closed_ends_and_flight_edges() {
        let mut world = tor_world::World::new(vec![], vec![]).unwrap();
        world
            .add_region(tor_world::Region {
                id: RegionId(1),
                name: "rows".into(),
                bounds: tor_world::Extent::new(24, 3, 1).unwrap(),
            })
            .unwrap();
        let mut game = Game::new(world, 42, crate::test_creatures::content());
        let cells: Vec<_> = (0..24)
            .map(|x| Location {
                region: RegionId(1),
                position: Position { x, y: 1, z: 0 },
            })
            .collect();
        let actor = game
            .spawn_actor(cells[0], NonZeroU64::new(100).unwrap())
            .unwrap();
        for seed in 0..12usize {
            let mut knowledge = Navigation::default();
            knowledge.cells.extend(
                cells
                    .iter()
                    .enumerate()
                    .map(|(n, &at)| (at, (n + seed) % 5 == 4)),
            );
            knowledge.cells.insert(cells[0], false);
            for n in 0..24 {
                for (offset, direction) in DIRECTIONS.into_iter().enumerate() {
                    let mix = n * 7 + offset * 5 + seed * 3;
                    if mix % 6 == 0 {
                        continue;
                    }
                    let mut edge =
                        KnownEdge::ordinary(cells[(n + offset + seed + 1) % 24], (mix % 24) as u8);
                    edge.requires_flight = mix % 4 == 1;
                    knowledge.edges.insert((cells[n], direction), edge);
                }
            }
            game.navigation
                .insert(actor, tor_world::Shared::new(knowledge));
            for frame in [0, 3, 17] {
                game.actors.get_mut(&actor).unwrap().orientation = frame;
                let mut search = game.route_search(actor).unwrap();
                for destination in cells.iter().rev().copied() {
                    assert_eq!(
                        search.route(destination),
                        game.reference_travel_route(actor, destination),
                        "seed {seed}, frame {frame}, destination {destination:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn local_refresh_matches_original_full_scan_with_stale_edges_and_door_changes() {
        let mut game = Game::two_room_in_stone(42, crate::test_creatures::content());
        let location = |region, x, y| Location {
            region: RegionId(region),
            position: Position { x, y, z: 0 },
        };
        let actor = game
            .spawn_actor(location(1, 1, 1), NonZeroU64::new(100).unwrap())
            .unwrap();
        let compare = |game: &mut Game| {
            let mut reference = game.clone();
            reference.reference_refresh_navigation();
            game.refresh_navigation();
            assert_eq!(game.navigation, reference.navigation);
            for destination in game.known_cells(actor) {
                assert_eq!(
                    game.travel_route(actor, destination),
                    reference.travel_route(actor, destination)
                );
            }
        };
        compare(&mut game);
        for _ in 0..4 {
            game.act(actor, Action::Move(Direction::East)).unwrap();
            compare(&mut game);
        }
        game.act(actor, Action::Move(Direction::East)).unwrap();
        compare(&mut game);
        game.act(actor, Action::Move(Direction::East)).unwrap();
        compare(&mut game);
        game.teleport(actor, location(1, 4, 1)).unwrap();
        compare(&mut game);
        game.act(
            actor,
            Action::SetDoor {
                door: 1,
                open: false,
            },
        )
        .unwrap();
        compare(&mut game);
        game.teleport(actor, location(2, 4, 1)).unwrap();
        compare(&mut game);
        game.set_wall(location(2, 3, 1), true).unwrap();
        compare(&mut game);
        game.set_wall(location(2, 3, 1), false).unwrap();
        compare(&mut game);
        game.teleport(actor, location(1, 4, 1)).unwrap();
        compare(&mut game);
        game.act(
            actor,
            Action::SetDoor {
                door: 1,
                open: true,
            },
        )
        .unwrap();
        compare(&mut game);
    }

    #[test]
    fn a_two_cell_body_walks_every_step_of_a_route_round_a_doorway() {
        // Regression: a two-cell body needed both sides of a diagonal clear,
        // so routes past a doorway's corner, planned with one clear side,
        // stopped "blocked" beside the wall.
        use tor_world::{Extent, Passage, Region, World};
        // Two 7x5 chambers joined by a gap in the middle of a wall, as in
        // the first dungeon.
        let at = |region, x, y| Location {
            region: RegionId(region),
            position: Position { x, y, z: 0 },
        };
        let mut world = World::new(vec![], vec![]).unwrap();
        for id in [1, 2] {
            world
                .add_chamber(Region {
                    id: RegionId(id),
                    name: format!("Room {id}"),
                    bounds: Extent::new(7, 5, 2).unwrap(),
                })
                .unwrap();
        }
        for (from, direction, to) in [
            (at(1, 6, 2), Direction::East, at(2, 0, 2)),
            (at(2, 0, 2), Direction::West, at(1, 6, 2)),
        ] {
            world
                .connect_area(
                    Passage {
                        from,
                        direction,
                        to,
                    },
                    0,
                    1,
                    2,
                )
                .unwrap();
        }
        let mut game = Game::new(world, 42, crate::test_creatures::content());
        // Beside the wall, north of the gap.
        let actor = game
            .spawn_actor(at(1, 5, 1), NonZeroU64::new(100).unwrap())
            .unwrap();
        game.set_body(
            actor,
            crate::BodySpec {
                cells: vec![[0, 0, 0], [0, 0, 1]],
                eye: [0, 0, 1],
                mass: 80,
            },
        )
        .unwrap();
        game.refresh_navigation();
        // Straight into the gap, past the wall's corner.
        let mut corner = game.clone();
        corner
            .act(actor, Action::Move(Direction::SouthEast))
            .unwrap();
        let destinations: Vec<Location> = game.known_cells(actor).collect();
        let mut routes = 0;
        for destination in destinations {
            let Ok(route) = game.travel_route(actor, destination) else {
                continue;
            };
            let mut walker = game.clone();
            for step in &route {
                walker
                    .act(actor, Action::Move(step.direction))
                    .unwrap_or_else(|e| panic!("{destination:?} {step:?}: {e:?}"));
            }
            routes += 1;
        }
        assert!(routes > 20, "{routes}");
    }
}

#[cfg(test)]
mod row_tests {
    use super::*;
    use std::num::NonZeroU64;
    use tor_world::RegionId;

    const ALL: [Direction; 10] = [
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
        Direction::NorthEast,
        Direction::SouthEast,
        Direction::SouthWest,
        Direction::NorthWest,
        Direction::Up,
        Direction::Down,
    ];

    fn at(region: u64, x: i32) -> Location {
        Location {
            region: RegionId(region),
            position: Position { x, y: 1, z: 0 },
        }
    }

    #[test]
    fn route_search_keys_hash_apart_and_spread_across_low_bits() {
        use std::hash::BuildHasher;
        let hasher = std::hash::BuildHasherDefault::<crate::content_ids::IdHasher>::default();
        let mut seen = std::collections::BTreeSet::new();
        let mut buckets = std::collections::BTreeSet::new();
        for region in 1..=3 {
            for x in -6..=6 {
                for y in -6..=6 {
                    for z in -1..=1 {
                        let location = Location {
                            region: RegionId(region),
                            position: Position { x, y, z },
                        };
                        assert!(seen.insert(hasher.hash_one(location)), "{location:?}");
                        for orientation in 0..24u8 {
                            let hash = hasher.hash_one((location, orientation));
                            assert!(seen.insert(hash), "{location:?} {orientation}");
                            buckets.insert(hash & 1023);
                        }
                    }
                }
            }
        }
        // 36,504 nodes over 1,024 low-bit buckets leave none empty when the
        // hasher spreads them; a hasher that ignores a field fills few.
        assert_eq!(buckets.len(), 1024);
    }

    #[test]
    fn a_cells_ranged_row_matches_each_directions_own_edge() {
        let mut game = Game::region_corridor(42, 2, crate::test_creatures::content());
        let actor = game
            .spawn_actor(at(1, 2), NonZeroU64::new(100).unwrap())
            .unwrap();
        assert!(!game.actors[&actor].locomotion().flying);
        assert!(ALL.iter().all(|d| Direction::North <= *d));
        // The middle cell sits on a chunk's last column; its neighbours, the
        // next chunk's first column and the same position in another region
        // all carry edges too, so a range must stop exactly at its own.
        let middle = at(1, 15);
        let around = [at(1, 14), at(1, 16), at(2, 15)];
        let mut knowledge = Navigation::default();
        knowledge.cells.insert(at(1, 14), false);
        knowledge.cells.insert(at(1, 16), true);
        knowledge.cells.insert(at(2, 15), false);
        for (index, direction) in ALL.into_iter().enumerate() {
            for (from, to) in [(middle, around[index % 3]), (around[index % 3], middle)] {
                knowledge.edges.insert(
                    (from, direction),
                    KnownEdge {
                        destination: to,
                        rotation: (index % 4) as u8,
                        requires_flight: direction == Direction::Down,
                    },
                );
            }
        }
        knowledge.cells.insert(middle, false);
        game.navigation
            .insert(actor, tor_world::Shared::new(knowledge));
        let search = game.route_search(actor).unwrap();
        for cell in [middle, around[0], around[1], around[2], at(1, 3), at(3, 15)] {
            let expected = DIRECTIONS.map(|direction| search.read_edge(cell, direction));
            assert_eq!(search.read_row(cell), expected, "{cell:?}");
        }
        // Positive witnesses: open, solid, unknown and flight-only edges.
        let row = search.read_row(middle);
        assert!(row[0].is_some_and(|edge| edge.open && edge.to == at(1, 14)));
        assert!(row[1].is_some_and(|edge| !edge.open && edge.to == at(1, 16)));
        assert!(row[2].is_some_and(|edge| edge.open && edge.to == at(2, 15)));
        assert!(row[4].is_some(), "Up is traversable without flight");
        assert_eq!(row[5], None, "Down requires flight");
        assert!(search.read_row(at(1, 3)).iter().all(Option::is_none));
    }
}
