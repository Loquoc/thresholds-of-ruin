"""Infer which rooms of the published three-by-three floor layout could still hold the missing stairs.

The scenario places at most one room in each 26 by 7 slot of a 78 by 21 floor and puts the two staircases in
different rooms. Mapped rooms therefore narrow down where the slots lie, and a fully seen room rules its slot out.
"""

from __future__ import annotations

from collections import deque
from collections.abc import Set
from dataclasses import dataclass

from tor_client_bot import FloorMap


COLUMNS, ROWS = 3, 3
SLOT_WIDTH, SLOT_HEIGHT = 26, 7
Point = tuple[int, int]
# A known room next door already has some way in, and a side that shows a doorway rarely has another.
FILLED_SIDE_WEIGHT = 0.03
OPENED_SIDE_WEIGHT = 0.3
# How far to trust the exits that the corridor rule predicts over the rest of the same wall.
SURE_EXIT_WEIGHT = 0.9
# Chance that a corridor corner in a slot without a room hides a door at one given wall.
BEND_WEIGHT = 0.04
# A small unmapped remnant is worth this many extra steps in all, shared by its frontier squares.
LONE_REMNANT_VALUE = 3.0
# Frontier squares this close together belong to one remnant.
REMNANT_GAP = 2


@dataclass(frozen=True, slots=True)
class MappedRoom:
    """The seen part of one open area, with its bounds in map coordinates."""

    west: int
    north: int
    east: int
    south: int
    squares: frozenset[str]
    complete: bool
    holds_stairs: bool

    def fits(self, origin: Point) -> bool:
        """Do the room and its walls stay inside one slot of a floor with this north-west corner?"""
        x, y = origin
        return ((self.west - 1 - x) // SLOT_WIDTH == (self.east + 1 - x) // SLOT_WIDTH
                and (self.north - 1 - y) // SLOT_HEIGHT == (self.south + 1 - y) // SLOT_HEIGHT)

    def slot(self, origin: Point) -> Point:
        return (self.west - origin[0]) // SLOT_WIDTH, (self.north - origin[1]) // SLOT_HEIGHT


def mapped_rooms(memory: FloorMap, component: int) -> list[MappedRoom]:
    """Group open two-by-two blocks into rooms. Corridors are one square wide and never form a block."""
    floor = {}
    for key, cell in memory.cells.items():
        at = memory.coordinates(key)
        if at is not None and at[0] == component and not cell.wall:
            floor[at[1], at[2]] = key
    links: dict[Point, set[Point]] = {}
    for x, y in floor:
        block = ((x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1))
        if all(square in floor for square in block):
            for square in block:
                links.setdefault(square, set()).update(block)
    rooms = []
    remaining = set(links)
    while remaining:
        first = remaining.pop()
        area, queue = {first}, deque([first])
        while queue:
            for neighbor in links[queue.popleft()]:
                if neighbor in remaining:
                    remaining.discard(neighbor)
                    area.add(neighbor)
                    queue.append(neighbor)
        keys = frozenset(floor[at] for at in area)
        rooms.append(MappedRoom(
            min(x for x, _ in area), min(y for _, y in area), max(x for x, _ in area), max(y for _, y in area), keys,
            complete=all(len(memory.adjacent(key)) == 4 for key in keys),
            holds_stairs=any(memory.cells[key].stairs_up or memory.cells[key].stairs_down for key in keys),
        ))
    return rooms


def stair_prospects(memory: FloorMap, component: int) -> dict[Point, dict[Point, float]]:
    """For each floor position consistent with the map, weigh the slots that may hide the other staircase."""
    points = [at[1:] for key in memory.cells if (at := memory.coordinates(key)) is not None and at[0] == component]
    if not points:
        return {}
    west, east = min(x for x, _ in points), max(x for x, _ in points)
    north, south = min(y for _, y in points), max(y for _, y in points)
    width, height = COLUMNS * SLOT_WIDTH, ROWS * SLOT_HEIGHT
    if east - west >= width or south - north >= height:
        return {}
    rooms = mapped_rooms(memory, component)
    prospects = {}
    for x in range(east - width + 1, west + 1):
        for y in range(south - height + 1, north + 1):
            if not all(room.fits((x, y)) for room in rooms):
                continue
            weights = {(column, row): 1.0 for column in range(COLUMNS) for row in range(ROWS)}
            for room in rooms:
                slot = room.slot((x, y))
                if room.complete or room.holds_stairs:
                    weights[slot] = 0.0
            prospects[x, y] = {slot: weight for slot, weight in weights.items() if weight}
    return prospects


def spread_layouts(prospects: dict[Point, dict[Point, float]], limit: int = 36) -> list[Point]:
    """An even sample of floor positions, in proportion to how many of them share each row.

    A tall room fits only every seventh row. A fixed step through the positions in the order they were found can
    then keep landing on the same row, and rule out one side of the room for no reason.
    """
    origins = sorted(prospects, key=lambda at: (at[1], at[0]))
    count = min(limit, len(origins))
    return [origins[(2 * index + 1) * len(origins) // (2 * count)] for index in range(count)]


def hidden_doorway_walls(memory: FloorMap, component: int) -> frozenset[str]:
    """Walls where a mapped room most likely hides its way into a neighbouring slot that shows no room yet.

    Secret entrances stand at corridor mouths just outside a room, and corridors join rooms in neighbouring slots.
    """
    layouts = spread_layouts(stair_prospects(memory, component))
    if not layouts:
        return frozenset()
    rooms = mapped_rooms(memory, component)
    sides: dict[Point, list[set[str]]] = {
        direction: [set() for _ in rooms] for direction in ((-1, 0), (1, 0), (0, -1), (0, 1))
    }
    for index, room in enumerate(rooms):
        for key in room.squares:
            _, x, y = memory.coordinates(key)
            for cell in memory.adjacent(key):
                at = memory.coordinates(cell.key)
                if cell.wall and at is not None:
                    sides[at[1] - x, at[2] - y][index].add(cell.key)
    votes: dict[str, int] = {}
    for origin in layouts:
        filled = {room.slot(origin) for room in rooms}
        for index, room in enumerate(rooms):
            column, row = room.slot(origin)
            for (dx, dy), walls in sides.items():
                beyond = column + dx, row + dy
                if 0 <= beyond[0] < COLUMNS and 0 <= beyond[1] < ROWS and beyond not in filled:
                    for wall in walls[index]:
                        votes[wall] = votes.get(wall, 0) + 1
    return frozenset(wall for wall, count in votes.items() if 2 * count >= len(layouts))


def _center_odds(slot: int, sizes: range) -> tuple[float, ...]:
    """How often the middle of an unseen room falls on each line of its slot."""
    odds = [0.0] * slot
    for size in sizes:
        starts = range(1, slot - size)
        for start in starts:
            odds[start + size // 2] += 1 / len(starts) / len(sizes)
    return tuple(odds)


CENTER_COLUMNS = _center_odds(SLOT_WIDTH, range(4, 25))
CENTER_ROWS = _center_odds(SLOT_HEIGHT, range(3, 6))


def _corridor_exits(room: MappedRoom, columns: dict[int, float], rows: dict[int, float],
                    toward: Point) -> dict[Point, float]:
    """Where a corridor to a neighbour would cut this room's wall, given where the neighbour's middle may be.

    Corridors join the middles of two rooms with at most one turn. One that turns inside this room leaves along
    the neighbour's middle line, and any other leaves along this room's own.
    """
    middle_x = room.west + (room.east - room.west + 1) // 2
    middle_y = room.north + (room.south - room.north + 1) // 2
    dx, dy = toward
    beyond_x = {-1: room.west - 1, 1: room.east + 1}
    beyond_y = {-1: room.north - 1, 1: room.south + 1}
    exits: dict[Point, float] = {}
    for x, chance in columns.items():
        if room.west <= x <= room.east and dy:
            at = x, beyond_y[dy]
        else:
            at = beyond_x[1 if x > middle_x else -1], middle_y
        exits[at] = exits.get(at, 0.0) + chance / 2
    for y, chance in rows.items():
        if room.north <= y <= room.south and dx:
            at = beyond_x[dx], y
        else:
            at = middle_x, beyond_y[1 if y > middle_y else -1]
        exits[at] = exits.get(at, 0.0) + chance / 2
    return exits


def doorway_weights(memory: FloorMap, component: int, reachable: Set[str] | None = None) -> dict[str, float]:
    """How likely each room wall is to hide a doorway that leads somewhere new.

    Each room can join each neighbouring slot by one corridor. A neighbour the player can already reach is a poor
    prospect. One it has only seen, perhaps before a teleport, is as good as one it has not.
    """
    layouts = spread_layouts(stair_prospects(memory, component))
    if not layouts:
        return {}
    rooms = mapped_rooms(memory, component)
    weights: dict[str, float] = {}
    occupants = [{room.slot(origin): room for room in rooms} for origin in layouts]
    joined = {id(room) for room in rooms if reachable is None or room.squares & reachable}
    for room in rooms:
        sides: dict[Point, set[str]] = {}
        walls: dict[Point, str] = {}
        opened: set[Point] = set()
        for key in room.squares:
            _, x, y = memory.coordinates(key)
            for cell in memory.adjacent(key):
                at = memory.coordinates(cell.key)
                if at is None or cell.key in room.squares:
                    continue
                facing = at[1] - x, at[2] - y
                if cell.wall:
                    sides.setdefault(facing, set()).add(cell.key)
                    walls[at[1:]] = cell.key
                else:
                    opened.add(facing)
        # The middle of a half-seen or oddly shaped area is unknown, so spread its prospects along each side.
        regular = room.complete and len(room.squares) == (room.east - room.west + 1) * (room.south - room.north + 1)
        found: dict[str, float] = {}
        for facing in ((-1, 0), (1, 0), (0, -1), (0, 1)):
            total = 0.0
            factor = (OPENED_SIDE_WEIGHT if facing in opened else 1.0) / len(layouts)
            for origin, slots in zip(layouts, occupants):
                column, row = room.slot(origin)
                beyond = column + facing[0], row + facing[1]
                if not (0 <= beyond[0] < COLUMNS and 0 <= beyond[1] < ROWS):
                    continue
                neighbor = slots.get(beyond)
                weight = factor * (FILLED_SIDE_WEIGHT if neighbor is not None and id(neighbor) in joined else 1.0)
                total += weight
                if not regular:
                    continue
                if neighbor is not None and neighbor.complete:
                    columns = {neighbor.west + (neighbor.east - neighbor.west + 1) // 2: 1.0}
                    rows = {neighbor.north + (neighbor.south - neighbor.north + 1) // 2: 1.0}
                else:
                    left, top = origin[0] + SLOT_WIDTH * beyond[0], origin[1] + SLOT_HEIGHT * beyond[1]
                    columns = {left + x: chance for x, chance in enumerate(CENTER_COLUMNS) if chance}
                    rows = {top + y: chance for y, chance in enumerate(CENTER_ROWS) if chance}
                for at, chance in _corridor_exits(room, columns, rows, facing).items():
                    if (wall := walls.get(at)) is not None:
                        found[wall] = found.get(wall, 0.0) + SURE_EXIT_WEIGHT * weight * chance
            side = sides.get(facing, ())
            for wall in side:
                spread = total * (1 - SURE_EXIT_WEIGHT if regular else 1.0) / len(side)
                found[wall] = found.get(wall, 0.0) + spread
        for wall, weight in found.items():
            weights[wall] = max(weights.get(wall, 0.0), weight)
    return {wall: weight for wall, weight in weights.items() if weight > 0}


def corridor_bends(memory: FloorMap, component: int) -> dict[str, tuple[list[str], float]]:
    """Corridor corners in slots that show no room, with the walls that carry each arm straight on and their odds.

    An omitted room leaves its corridors meeting in the open. Two corridors that meet just outside a room whose
    door is hidden look the same.
    """
    corners = {}
    rooms = mapped_rooms(memory, component)
    in_rooms = {key for room in rooms for key in room.squares}
    for key, cell in memory.cells.items():
        at = memory.coordinates(key)
        if cell.wall or at is None or at[0] != component or key in in_rooms:
            continue
        sides = {}
        for neighbor in memory.adjacent(key):
            if (beside := memory.coordinates(neighbor.key)) is not None:
                sides[beside[1] - at[1], beside[2] - at[2]] = neighbor
        arms = [facing for facing, neighbor in sides.items() if not neighbor.wall]
        if len(sides) == 4 and len(arms) == 2 and arms[0] != (-arms[1][0], -arms[1][1]):
            corners[key] = at[1:], [sides[-dx, -dy].key for dx, dy in arms]
    if not corners:
        return {}
    layouts = spread_layouts(stair_prospects(memory, component))
    filled = [{room.slot(origin) for room in rooms} for origin in layouts]
    bends = {}
    for key, ((x, y), walls) in corners.items():
        empty = sum(((x - left) // SLOT_WIDTH, (y - top) // SLOT_HEIGHT) not in slots
                    for (left, top), slots in zip(layouts, filled))
        if 2 * empty > len(layouts):
            bends[key] = walls, BEND_WEIGHT * empty / len(layouts)
    return bends


def _gap(value: int, low: int, high: int) -> int:
    return max(low - value, 0, value - high)


def frontier_scores(memory: FloorMap, component: int, frontier: Set[str]) -> dict[str, float]:
    """Estimate the steps still to walk beyond each frontier square before reaching a room that may hold stairs."""
    prospects = stair_prospects(memory, component)
    # Neighbouring positions give nearly the same answer, so sample the feasible set.
    layouts = [(origin, prospects[origin]) for origin in
               spread_layouts({origin: slots for origin, slots in prospects.items() if slots})]
    if not layouts:
        return {}
    scores = {}
    for key in frontier:
        at = memory.coordinates(key)
        if at is None or at[0] != component:
            continue
        _, x, y = at
        total = 0.0
        for (left, top), slots in layouts:
            # Rooms usually fill the middle of a slot, so aim a little inside its edge.
            total += min(
                _gap(x, left + SLOT_WIDTH * column + 4, left + SLOT_WIDTH * column + SLOT_WIDTH - 5)
                + _gap(y, top + SLOT_HEIGHT * row + 2, top + SLOT_HEIGHT * row + SLOT_HEIGHT - 3)
                for column, row in slots
            )
        scores[key] = total / len(layouts)
    return scores


def leftover_value(memory: FloorMap, frontier: Set[str]) -> dict[str, float]:
    """Steps worth spending on each frontier square once only the rest of the floor is left to map.

    A square with more unknown sides shows more. A small remnant is worth finishing while it is close,
    because coming back for it later costs far more than the few squares it hides.
    """
    places = {memory.coordinates(key): key for key in frontier}
    places.pop(None, None)
    value = {key: float(4 - len(memory.adjacent(key))) for key in frontier}
    waiting = set(places)
    while waiting:
        remnant = [waiting.pop()]
        for component, x, y in remnant:
            near = {(component, x + dx, y + dy) for dx in range(-REMNANT_GAP, REMNANT_GAP + 1)
                    for dy in range(-REMNANT_GAP, REMNANT_GAP + 1)} & waiting
            waiting -= near
            remnant.extend(near)
        for place in remnant:
            value[places[place]] += LONE_REMNANT_VALUE / len(remnant)
    return value
