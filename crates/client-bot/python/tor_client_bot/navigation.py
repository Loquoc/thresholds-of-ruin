"""Remember observed horizontal links by stable cell identity across turns."""

from __future__ import annotations

from collections import deque
from collections.abc import Callable, Iterable, Iterator, Set
from dataclasses import dataclass

from .game import Turn
from .models import HORIZONTAL, Cell, Direction, Move, OpenDoor


@dataclass(frozen=True, slots=True)
class RememberedCell:
    """Terrain last observed at a stable key. It carries no live action targets."""

    key: str
    wall: bool
    stairs_up: bool
    stairs_down: bool
    trapped: bool
    closed_door: bool = False
    lit: bool = False


@dataclass(frozen=True, slots=True)
class RememberedItem:
    """Last-seen item information without a live interaction target."""

    name: str
    identity: str | None
    category: str
    quantity: int


CARDINAL = (Direction.WEST, Direction.EAST, Direction.NORTH, Direction.SOUTH)
ROUTE_DIRECTIONS = (*CARDINAL, Direction.NORTH_EAST, Direction.SOUTH_EAST, Direction.SOUTH_WEST, Direction.NORTH_WEST)
_CARDINAL_OFFSETS = tuple((direction, *HORIZONTAL[direction]) for direction in CARDINAL)
_DIAGONAL_OFFSETS = tuple((direction, *HORIZONTAL[direction]) for direction in ROUTE_DIRECTIONS[len(CARDINAL):])


@dataclass(frozen=True, slots=True)
class _Link:
    destination: str
    corners: tuple[str | None, ...] = ()

    def matches_partial_diagonal(self, destination: str, horizontal: Cell | None, vertical: Cell | None) -> bool:
        """A missing corner provides no new evidence about a previously observed diagonal."""
        return (self.destination == destination
                and (horizontal is None or horizontal.key == self.corners[0])
                and (vertical is None or vertical.key == self.corners[1]))


class FloorMap:
    """Memory for one floor. The policy decides when it has changed floors."""

    def __init__(self) -> None:
        self.cells: dict[str, RememberedCell] = {}
        self.visited: set[str] = set()
        self.items: dict[str, tuple[RememberedItem, ...]] = {}
        self._neighbors: dict[str, dict[Direction, str]] = {}
        self._traps: set[str] = set()
        self._links: dict[str, dict[Direction, _Link]] = {}
        self._coords: dict[str, tuple[int, int, int]] = {}
        self._component_cells: dict[int, dict[tuple[int, int], str]] = {}
        self._next_component: int = 0

    def observe(self, turn: Turn) -> None:
        if turn.cell:
            self.visited.add(turn.cell.key)
        plane = {cell.offset[:2]: cell for cell in turn.visible_cells if cell.offset[2] == 0}
        self._observe_coordinates(plane)
        self._observe_ground_items(turn, plane.values())
        for (x, y), cell in plane.items():
            if cell.trap:
                self._traps.add(cell.key)
            else:
                self._traps.discard(cell.key)
            self.cells[cell.key] = RememberedCell(
                cell.key, cell.wall, cell.stairs_up, cell.stairs_down, cell.trap is not None,
                cell.door is not None and not cell.door.open, bool(cell.lit),
            )
            links = self._links.setdefault(cell.key, {})
            neighbors = self._neighbors.setdefault(cell.key, {})
            for direction, dx, dy in _CARDINAL_OFFSETS:
                neighbor = plane.get((x + dx, y + dy))
                if neighbor is not None and neighbors.get(direction) != neighbor.key:
                    neighbors[direction] = neighbor.key
                    # Remember the edge even if a wall currently conceals a door.
                    links[direction] = _Link(neighbor.key)
            for direction, dx, dy in _DIAGONAL_OFFSETS:
                neighbor = plane.get((x + dx, y + dy))
                if neighbor is None:
                    continue
                horizontal = plane.get((x + dx, y))
                vertical = plane.get((x, y + dy))
                link = links.get(direction)
                if link is not None and link.matches_partial_diagonal(neighbor.key, horizontal, vertical):
                    continue
                if horizontal is not None or vertical is not None:
                    # An unseen side stays unknown. One side seen clear is enough to pass.
                    links[direction] = _Link(neighbor.key, tuple(
                        side.key if side is not None else None for side in (horizontal, vertical)))
                elif link is not None:
                    del links[direction]

    def _observe_coordinates(self, plane: dict[tuple[int, int], Cell]) -> None:
        """Assign rigid relative 2D coordinates per connected component, merging when views meet."""
        if not plane:
            return
        by_component: dict[int, list[tuple[int, int, int, int]]] = {}
        for (px, py), cell in plane.items():
            existing = self._coords.get(cell.key)
            if existing is not None:
                comp, gx, gy = existing
                by_component.setdefault(comp, []).append((px, py, gx, gy))
        if not by_component:
            anchor_comp = self._next_component
            self._next_component += 1
            self._component_cells[anchor_comp] = {}
            ox, oy = 0, 0
        else:
            anchor_comp = max(by_component, key=lambda cid: (len(self._component_cells[cid]), -cid))
            apx, apy, agx, agy = by_component[anchor_comp][0]
            ox, oy = agx - apx, agy - apy
            anchor_grid = self._component_cells[anchor_comp]
            for other_comp, matches in by_component.items():
                if other_comp == anchor_comp:
                    continue
                shifts = {(px + ox - gx, py + oy - gy) for px, py, gx, gy in matches}
                if len(shifts) != 1:
                    continue
                sdx, sdy = next(iter(shifts))
                other_grid = self._component_cells.pop(other_comp)
                for (gx, gy), key in other_grid.items():
                    nx, ny = gx + sdx, gy + sdy
                    self._coords[key] = (anchor_comp, nx, ny)
                    anchor_grid[(nx, ny)] = key
        anchor_grid = self._component_cells[anchor_comp]
        for (px, py), cell in plane.items():
            if cell.key not in self._coords:
                gx, gy = px + ox, py + oy
                self._coords[cell.key] = (anchor_comp, gx, gy)
                anchor_grid[(gx, gy)] = cell.key

    def coordinates(self, key: str) -> tuple[int, int, int] | None:
        """Return (component_id, x, y) for a mapped floor/wall cell, if observed."""
        return self._coords.get(key)

    def wall_faces_unmapped(self, key: str) -> bool:
        """True when a mapped wall separates an adjacent floor cell from unmapped space."""
        cell = self.cells.get(key)
        if cell is None or not cell.wall:
            return False
        coord = self._coords.get(key)
        if coord is None:
            return False
        comp, wx, wy = coord
        grid = self._component_cells.get(comp, {})
        for dx, dy in ((0, -1), (0, 1), (-1, 0), (1, 0)):
            near_key = grid.get((wx + dx, wy + dy))
            if near_key is None:
                continue
            near = self.cells.get(near_key)
            if near is not None and not near.wall and (wx - dx, wy - dy) not in grid:
                return True
        return False

    def _observe_ground_items(self, turn: Turn, visible_floor: Iterable[Cell]) -> None:
        """Replace piles on visible floor squares and retain the last sighting elsewhere."""
        sightings: dict[str, dict[str, RememberedItem]] = {}
        for ground in turn.ground_items:
            cell = ground.cell
            if cell and cell.offset[2] == 0:
                item = ground.item
                # A stack can appear at several offsets for the same physical square.
                sightings.setdefault(cell.key, {})[item.target] = RememberedItem(
                    item.name, item.identity, item.category, item.quantity
                )
        for cell in visible_floor:
            self.items.pop(cell.key, None)
        for key, stacks in sightings.items():
            self.items[key] = tuple(stacks.values())

    @property
    def known_traps(self) -> frozenset[str]:
        """Snapshot of floor cells whose last observation showed a trap."""
        return frozenset(self._traps)

    @property
    def frontier(self) -> set[str]:
        """Unvisited floor cells bordering terrain the player has yet to observe."""
        return {
            key
            for key, sides in self._neighbors.items()
            if len(sides) < 4 and not self.cells[key].wall and key not in self.visited
        }

    def cells_with_item(self, matches: Callable[[RememberedItem], bool]) -> set[str]:
        """Keys of cells last seen containing at least one matching item."""
        return {key for key, items in self.items.items() if any(matches(item) for item in items)}

    def stairs(self, direction: Direction) -> set[str]:
        """Cell keys last seen with stairs leading in the given vertical direction."""
        if direction is Direction.UP:
            return {key for key, cell in self.cells.items() if cell.stairs_up}
        if direction is Direction.DOWN:
            return {key for key, cell in self.cells.items() if cell.stairs_down}
        raise ValueError("Stairs lead up or down")

    def adjacent(self, key: str) -> tuple[RememberedCell, ...]:
        """Known cardinal neighbors, including walls."""
        return tuple(self.cells[n] for n in self._neighbors.get(key, {}).values())

    def is_dead_end(self, key: str) -> bool:
        """Whether a mapped floor cell has one passage and three known cardinal walls."""
        cell = self.cells.get(key)
        sides = self._neighbors.get(key)
        if cell is None or cell.wall or sides is None or len(sides) != 4:
            return False
        return sum(self.cells[neighbor].wall for neighbor in sides.values()) == 3

    def passages(self, key: str, *, occupied: Set[str] = frozenset()) -> tuple[str, ...]:
        """Known walkable neighbor keys from key, respecting current walls, closed doors, and occupied cells."""
        return tuple(self._passages_from(key, occupied))

    def _has_clear_side(self, link: _Link, occupied: Set[str]) -> bool:
        return any(key is not None and key not in occupied
                   and not self.cells[key].wall and not self.cells[key].closed_door for key in link.corners)

    def _passages_from(self, key: str, occupied: Set[str] = frozenset()) -> Iterator[str]:
        """Use current terrain for the destination. A diagonal also needs one of its two sides clear."""
        for link in self._links.get(key, {}).values():
            if self.cells[link.destination].wall:
                continue
            if link.corners and not self._has_clear_side(link, occupied):
                continue
            yield link.destination

    def reachable(self, start: str, *, avoid: Set[str] = frozenset()) -> Iterator[tuple[RememberedCell, int]]:
        """Traverse known floor from start by distance, without entering any excluded cell."""
        if start not in self.cells or self.cells[start].wall:
            return
        seen = {start, *avoid}
        queue = deque([(start, 0)])
        while queue:
            key, distance = queue.popleft()
            yield self.cells[key], distance
            for neighbor in self._passages_from(key):
                if neighbor not in seen:
                    seen.add(neighbor)
                    queue.append((neighbor, distance + 1))

    def travel_costs(self, turn: Turn, *, avoid: Set[str] = frozenset()) -> dict[str, int]:
        """Cost of every known square reachable from here, at 10 per cardinal and 14 per diagonal step.

        Visible bodies, excluded squares and known traps block the way, as they do for a trap-free route.
        """
        import heapq

        here = turn.cell
        if here is None or here.key not in self.cells:
            return {}
        occupied = {cell.key for actor in turn.creatures for cell in turn.cells_of(actor)}
        blocked = {*avoid, *self._traps, *occupied} - {here.key}
        costs = {here.key: 0}
        heap = [(0, here.key)]
        while heap:
            cost, key = heapq.heappop(heap)
            if cost > costs[key]:
                continue
            for neighbor, step_cost in self._passages_with_cost(key, occupied):
                if neighbor not in blocked and cost + step_cost < costs.get(neighbor, 10**9):
                    costs[neighbor] = cost + step_cost
                    heapq.heappush(heap, (cost + step_cost, neighbor))
        return costs

    def distance(self, start: str, goals: set[str], *, avoid: Set[str] = frozenset()) -> int | None:
        """Fewest known horizontal steps to a goal without entering an excluded cell."""
        return next((distance for cell, distance in self.reachable(start, avoid=avoid) if cell.key in goals), None)

    def toward_unexplored(self, turn: Turn, *, avoid: Set[str] = frozenset()) -> Move | OpenDoor | None:
        """Head for a frontier, then any unvisited floor. Excluded cells stay off the route."""
        if step := self.toward(turn, self.frontier, avoid=avoid):
            return step
        unvisited = {key for key, cell in self.cells.items() if not cell.wall and key not in self.visited}
        return self.toward(turn, unvisited, avoid=avoid)

    def toward(self, turn: Turn, goals: set[str], *, prefer_safe: bool = True,
               avoid: Set[str] = frozenset(), max_steps: int | None = None) -> Move | OpenDoor | None:
        """Choose a first step on a known route within the optional horizontal step limit."""
        if prefer_safe and self._traps:
            step = self.toward_avoiding_traps(turn, goals, avoid=avoid, max_steps=max_steps)
            if step is not None:
                return step
        route = self._route(turn, goals, avoid, max_steps)
        return route[0] if route else None

    def toward_avoiding_traps(self, turn: Turn, goals: set[str], *, avoid: Set[str] = frozenset(),
                              max_steps: int | None = None) -> Move | OpenDoor | None:
        """Return a step only if the entire route avoids known traps and excluded cells."""
        route = self.route_avoiding_traps(turn, goals, avoid=avoid, max_steps=max_steps)
        return route[0] if route else None

    def route_avoiding_traps(self, turn: Turn, goals: set[str], *, avoid: Set[str] = frozenset(),
                             max_steps: int | None = None) -> tuple[Move | OpenDoor, str] | None:
        """Return the first step and the destination reached by the same trap-free route."""
        return self._route(turn, goals, self._traps | avoid, max_steps)

    def _passages_with_cost(self, key: str, occupied: Set[str] = frozenset()) -> Iterator[tuple[str, int]]:
        """Yield (neighbor_key, move_cost) with 10 for cardinal and 14 for diagonal moves."""
        for direction, link in self._links.get(key, {}).items():
            if self.cells[link.destination].wall:
                continue
            if link.corners and not self._has_clear_side(link, occupied):
                continue
            cost = 10 if direction in CARDINAL else 14
            yield link.destination, cost

    def _route(self, turn: Turn, goals: set[str], excluded: Set[str],
               max_steps: int | None) -> tuple[Move | OpenDoor, str] | None:
        import heapq

        here = turn.cell
        if here is None or here.key in goals or not goals or (max_steps is not None and max_steps < 1):
            return None
        # A visible body blocks later steps just as it blocks the immediate move.
        occupied = {cell.key for actor in turn.creatures for cell in turn.cells_of(actor)}
        if goals <= occupied:
            return None
        blocked = {here.key, *excluded, *occupied}
        best_cost: dict[str, int] = {here.key: 0}
        # For capped searches, a cheaper path with more steps cannot dominate
        # a more expensive shorter one. Heap order guarantees that settled
        # paths cost no more than the current candidate.
        settled_steps: dict[str, int] = {}
        heap: list[tuple[int, int, int, str, Move | OpenDoor]] = []
        order = 0
        # The first action and its destination must come from the same view of the actor.
        for direction in ROUTE_DIRECTIONS:
            destination = turn.cell_at(direction.offset)
            if destination is None or destination.key in blocked:
                continue
            first = turn.step(direction)
            if first is not None:
                cost = 10 if direction in CARDINAL else 14
                if cost < best_cost.get(destination.key, 10**9):
                    best_cost[destination.key] = cost
                    heapq.heappush(heap, (cost, 1, order, destination.key, first))
                    order += 1
        while heap:
            cost, distance, _, key, first = heapq.heappop(heap)
            if max_steps is None:
                if cost > best_cost.get(key, 10**9):
                    continue
            else:
                if distance >= settled_steps.get(key, max_steps + 1):
                    continue
                settled_steps[key] = distance
            if key in goals:
                return first, key
            if max_steps is not None and distance >= max_steps:
                continue
            for neighbor, step_cost in self._passages_with_cost(key, occupied):
                if neighbor in blocked:
                    continue
                next_cost = cost + step_cost
                next_distance = distance + 1
                if max_steps is None:
                    if next_cost >= best_cost.get(neighbor, 10**9):
                        continue
                    best_cost[neighbor] = next_cost
                elif next_distance >= settled_steps.get(neighbor, max_steps + 1):
                    continue
                heapq.heappush(heap, (next_cost, next_distance, order, neighbor, first))
                order += 1
        return None
