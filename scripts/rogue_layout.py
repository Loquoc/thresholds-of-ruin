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


def doorway_weights(memory: FloorMap, component: int) -> dict[str, float]:
    """How likely each room wall is to hide a doorway, relative to a side facing a slot that shows no room.

    A side carries at most one doorway to each neighbour, so its weight is shared among its walls.
    """
    layouts = spread_layouts(stair_prospects(memory, component))
    if not layouts:
        return {}
    rooms = mapped_rooms(memory, component)
    weights: dict[str, float] = {}
    filled = [{room.slot(origin) for room in rooms} for origin in layouts]
    for room in rooms:
        sides: dict[Point, set[str]] = {}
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
                else:
                    opened.add(facing)
        for facing, walls in sides.items():
            total = 0.0
            for origin, slots in zip(layouts, filled):
                column, row = room.slot(origin)
                beyond = column + facing[0], row + facing[1]
                if 0 <= beyond[0] < COLUMNS and 0 <= beyond[1] < ROWS:
                    total += FILLED_SIDE_WEIGHT if beyond in slots else 1.0
            share = total / len(layouts) * (OPENED_SIDE_WEIGHT if facing in opened else 1.0) / len(walls)
            for wall in walls:
                weights[wall] = max(weights.get(wall, 0.0), share)
    return {wall: weight for wall, weight in weights.items() if weight > 0}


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
