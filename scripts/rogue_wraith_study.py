"""Experimental exploration policy for floors where the player has seen a wraith."""

from collections.abc import Iterable, Set
from dataclasses import dataclass, field

from rogue_player import Adventurer, MemoryReason
from tor_client_bot import Action, CombatReport, FloorMap, Move, OpenDoor, Turn


@dataclass
class WraithExplorer(Adventurer):
    """Keep the most recent observed square for each wraith on its own floor."""

    sightings: dict[int, dict[str, str]] = field(default_factory=dict, init=False)

    def observe(self, turn: Turn, combat: CombatReport | None = None) -> None:
        super().observe(turn, combat)
        for foe in turn.hostiles:
            if foe.name.casefold() == "wraith" and (cells := turn.cells_of(foe)):
                self.sightings.setdefault(self.depth, {})[foe.target] = cells[0].key

    def explore(self, turn: Turn, memory: FloorMap, *, returning: bool) -> tuple[Action | None, str]:
        sightings = self.sightings.get(self.depth)
        if sightings and not returning and not turn.hostiles:
            if light := self.light_dark_room(turn):
                return light, MemoryReason.LIGHT_ROOM
            if step := self.step_away_from_wraiths(turn, memory, sightings.values()):
                return step, "explore_away_from_wraith"
        return super().explore(turn, memory, returning=returning)

    def step_away_from_wraiths(self, turn: Turn, memory: FloorMap,
                               sightings: Iterable[str]) -> Move | OpenDoor | None:
        route = self.route_away_from_wraiths(turn, memory, sightings)
        return route[0] if route else None

    def route_away_from_wraiths(self, turn: Turn, memory: FloorMap, sightings: Iterable[str], *,
                               avoid: Set[str] = frozenset(),
                               exclude_destinations: Set[str] = frozenset()) -> tuple[Move | OpenDoor, str] | None:
        """Return the first action and goal. Excluded destinations may still be crossed."""
        distances: dict[str, int] = {}
        for sighting in sightings:
            for cell, distance in memory.reachable(sighting):
                distances[cell.key] = min(distances.get(cell.key, distance), distance)
        nearby = {key for key, distance in distances.items() if distance <= 2}
        blocked = nearby | self.danger_until.keys() | memory.known_traps | avoid
        frontier = memory.frontier
        by_priority: dict[tuple[bool, int], set[str]] = {}
        for cell, _ in memory.reachable(turn.cell.key, avoid=blocked):
            key = cell.key
            if key in memory.visited or key in blocked or key in exclude_destinations or key not in distances:
                continue
            priority = key in frontier, distances[key]
            by_priority.setdefault(priority, set()).add(key)
        for priority in sorted(by_priority, reverse=True):
            if route := memory.route_avoiding_traps(turn, by_priority[priority], avoid=blocked):
                return route
        return None
