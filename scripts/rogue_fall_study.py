"""Study return routes around squares associated with a witnessed fall."""

from dataclasses import dataclass, field

from rogue_player import Adventurer
from tor_client_bot import Action, Direction, Move, Turn


@dataclass
class FallExplorer(Adventurer):
    fall_sites: set[str] = field(default_factory=set)
    last_step_destination: str | None = None
    return_stair: tuple[int, str] | None = None

    def admitted(self, turn, action, receipt=None, *, reason=None):
        super().admitted(turn, action, receipt, reason=reason)
        destination = self.horizontal_destination(turn, action)
        self.last_step_destination = destination.key if destination else None

    def observe(self, turn, combat=None):
        if self.return_stair and (turn.falling or (turn.cell and turn.cell.key == self.return_stair[1])):
            self.return_stair = None
        if self.last_step_destination and turn.falling:
            self.fall_sites.add(self.last_step_destination)
        super().observe(turn, combat)

    @staticmethod
    def horizontal_destination(turn, action):
        if isinstance(action, Move) and action.direction.offset[2] == 0:
            return turn.cell_at(action.direction.offset)
        return None

    def detour_from_fall(self, turn: Turn, action: Action, reason: str = "explore") -> Action | None:
        if not self.fall_sites or not turn.cell or not self.carrying_objective(turn):
            return None
        destination = self.horizontal_destination(turn, action)
        if destination is None:
            return None
        avoid = self.fall_sites | self.danger_until.keys()
        if self.return_stair and reason in ("explore", "seek_stairs", "search"):
            floor, stair = self.return_stair
            if self.stair_is_safe(stair, Direction.UP, turn.tick):
                step = self.maps[floor].toward_avoiding_traps(turn, {stair}, avoid=avoid)
                if step:
                    return step if step != action else None
            self.return_stair = None
        if destination.key not in self.fall_sites:
            return None
        # A fall can put this visit under a different floor number. The square's key survives.
        for floor, known in self.maps.items():
            if turn.cell.key not in known.visited:
                continue
            upstairs = {key for key in known.stairs(Direction.UP) if self.stair_is_safe(key, Direction.UP, turn.tick)}
            if route := known.route_avoiding_traps(turn, upstairs, avoid=avoid):
                step, stair = route
                self.return_stair = floor, stair
                return step
        memory = self.maps[self.depth]
        if step := memory.toward_avoiding_traps(turn, memory.frontier, avoid=avoid):
            return step
        unvisited = {key for key, cell in memory.cells.items() if not cell.wall and key not in memory.visited}
        return memory.toward_avoiding_traps(turn, unvisited, avoid=avoid)
