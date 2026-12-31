"""Plan melee footwork from visible positions and the published wind-up and walking times.

A monster that steps into reach must finish its step and then wind up before it can strike. A player who
attacks once and then steps clear can land every blow inside that gap against foes that are no quicker.
The planner looks a few exchanges ahead on the remembered map and compares that footwork with standing still.
"""

from __future__ import annotations

from collections import deque
from collections.abc import Callable, Set
from dataclasses import dataclass, field
from heapq import heappop, heappush
from math import ceil
from typing import NamedTuple

from tor_client_bot import Creature, Direction, FloorMap, Turn


DEFAULT_ATTACK_TICKS = 72
DEFAULT_STEP_TICKS = 100
DIAGONAL_SCALE = 1.42
# Resting recovers roughly one Health in this many ticks, so time spent on footwork has that price.
DEFAULT_REST_TICKS = 900
# The search advances in slices of time and keeps only the most promising positions in each slice.
SLICE_TICKS = 50
SLICE_WIDTH = 24
PLANNING_TICKS = 1800
# A block five squares across is the smallest in which a follower never gets a blow in.
CIRCLING_RADIUS = 2


class FoeTiming(NamedTuple):
    step: int
    wind_up: int
    recovery: int


# Every species attacks about as often as the adventurer: its catalog timing makes
# up for its own Speed. A quick one gets most of that time as recovery.
STEADY_ATTACK, QUICK_ATTACK = (43, 29), (15, 58)


def timing_for_speed(speed: int, *, quick: bool = False) -> FoeTiming:
    """Published walking pace and natural attack timing at the species' own Speed."""
    feet = {0: 20.0, 1: 22.5, 2: 25.0, 3: 27.5, 4: 30.0, 5: 35.0}.get(speed, 40.0)
    return FoeTiming(ceil(2500 / feet), *(QUICK_ATTACK if quick else STEADY_ATTACK))


GHOST_TICKS = 350
# Observed ties mostly go to the foe: about two thirds against griffins and more against vampires.
TYPICAL_TIE_RISK = 0.65


@dataclass
class _Sighting:
    foe: Creature
    cell: str
    ready_at: int
    contact_at: int | None
    seen_at: int


@dataclass
class FoeClocks:
    """Lower bounds on when each visible foe can next land a blow."""

    sightings: dict[str, _Sighting] = field(default_factory=dict)
    previous_tick: int | None = None
    due_with_attack: set[str] = field(default_factory=set)
    ties: dict[str, tuple[int, int]] = field(default_factory=dict)
    # The square each foe occupies, when it was first seen there, and whether the player has come close since.
    posts: dict[str, tuple[str, int, bool]] = field(default_factory=dict)
    # Foes last seen on another level, such as a pursuer at the far end of the stairs just taken.
    off_level: set[str] = field(default_factory=set)
    # Foes that have come by the stairs since the player reached this floor.
    followers: set[str] = field(default_factory=set)

    def attack_admitted(self, tick: int, attack_ticks: int, timing_of: Callable[[Creature], FoeTiming]) -> None:
        """Note which foes are due to strike at the very end of the player's attack."""
        self.due_with_attack = {
            target for target, seen in self.sightings.items()
            if seen.contact_at is not None
            and self.ready_in(seen.foe, tick) + timing_of(seen.foe).wind_up == attack_ticks
        }

    def tie_risk(self, foe: Creature) -> float:
        """Learn whether this foe tends to win such ties, starting from the typical rate."""
        landed, seen = self.ties.get(foe.target, (0, 0))
        return (2 * TYPICAL_TIE_RISK + landed) / (2 + seen)

    def observe(self, turn: Turn, strikers: Set[str], timing_of: Callable[[Creature], FoeTiming],
                gone: Set[str] = frozenset()) -> None:
        since = turn.tick if self.previous_tick is None else self.previous_tick
        for target in self.due_with_attack:
            landed, seen = self.ties.get(target, (0, 0))
            self.ties[target] = landed + (target in strikers), seen + 1
        self.due_with_attack = set()
        current: dict[str, _Sighting] = {}
        was_off_level, self.off_level = self.off_level, set()
        for foe in turn.hostiles:
            square = ground_square(turn, foe)
            if square is None:
                # A foe on a dark square of this floor has no mapped square either.
                if all(z for _, _, z in foe.cells):
                    self.off_level.add(foe.target)
                continue
            if foe.target in was_off_level:
                self.followers.add(foe.target)
            timing = timing_of(foe)
            before = self.sightings.get(foe.target)
            ready = before.ready_at if before else since
            if before is None or before.cell != square:
                # A foe that came by the stairs spent a step on them, so it has not been winding up meanwhile.
                ready = max(ready, since + (timing.step if before or foe.target in was_off_level else 0))
            if foe.target in strikers:
                ready = max(ready, since + timing.recovery)
            contact = None
            if turn.in_contact(foe):
                contact = before.contact_at if before and before.contact_at is not None else since
            current[foe.target] = _Sighting(foe, square, ready, contact, turn.tick)
        # In the dark a pursuer can drop out of sight one step away. Expect it to keep coming for a few steps.
        visible = {cell.key for cell in turn.visible_cells}
        for target, seen in self.sightings.items():
            if (target not in current and target not in gone and seen.cell not in visible
                    and turn.tick - seen.seen_at <= GHOST_TICKS):
                seen.contact_at = None
                current[target] = seen
        self.sightings = current
        self.previous_tick = turn.tick
        for target, seen in current.items():
            if seen.seen_at == turn.tick:
                cell, first_seen, approached = self.posts.get(target, (None, turn.tick, False))
                if cell != seen.cell:
                    first_seen, approached = turn.tick, False
                self.posts[target] = seen.cell, first_seen, approached or turn.distance_to(seen.foe) <= 2

    def is_rooted(self, foe: Creature, tick: int) -> bool:
        """True for a foe that will not follow. Its watched behavior counts because hallucination changes names."""
        return foe.name.casefold() == "venus flytrap" or self.is_holding_post(foe, tick)

    def is_holding_post(self, foe: Creature, tick: int) -> bool:
        """True once the foe has been watched on one square for long enough to show that it is not coming."""
        _, first_seen, approached = self.posts.get(foe.target, (None, tick, False))
        return approached and tick - first_seen >= ROOTED_TICKS

    def has_stayed(self, foe: Creature, tick: int) -> bool:
        """True once a foe has been found on the same square again after a long time, however far off it was seen."""
        _, first_seen, _ = self.posts.get(foe.target, (None, tick, False))
        return tick - first_seen >= STAYED_TICKS

    def left_floor(self) -> None:
        """Forget positions on the floor just left. A pursuer that follows is seen again on arrival."""
        self.sightings.clear()
        self.posts.clear()
        self.due_with_attack.clear()
        self.followers.clear()

    def unseen_pursuers(self, tick: int) -> list[_Sighting]:
        """Foes that were near moments ago and are now hidden by darkness."""
        return [seen for seen in self.sightings.values() if seen.seen_at < tick and not self.is_rooted(seen.foe, tick)]

    def ready_in(self, foe: Creature, tick: int) -> int:
        """Ticks until this foe can begin a new action. An attack already under way gives a negative number."""
        seen = self.sightings.get(foe.target)
        if seen is None:
            return 0
        return max(seen.ready_at, seen.contact_at or 0) - tick


def ground_square(turn: Turn, foe: Creature) -> str | None:
    """The foe's mapped square, or None for a body this planner cannot follow."""
    squares = {cell.key for cell in turn.cells_of(foe) if cell.offset[2] == 0} or square_below(turn, foe)
    return squares.pop() if len(squares) == 1 else None


def square_below(turn: Turn, foe: Creature) -> set[str]:
    """The floor square under a flyer that is low enough to come down and strike."""
    squares = set()
    for x, y, z in foe.cells:
        if not 0 < z <= FLYING_REACH:
            continue
        column = [turn.cell_at((x, y, level)) for level in range(z + 1)]
        # A foe on the stairs overhead is on another floor.
        if all(cell is not None and not cell.wall for cell in column) and not column[0].stairs_up:
            squares.add(column[0].key)
    return squares


# Bats and birds hover this many levels above the floor at most when they mean to strike.
FLYING_REACH = 2
# A waking or wandering foe leaves its square well within this time.
ROOTED_TICKS = 1500
# A foe found on one square again after this long is not coming, even if the player never went near it.
STAYED_TICKS = 5_000


class Opponent(NamedTuple):
    """The facts about one foe that stay fixed while planning."""

    timing: FoeTiming
    harm: float
    mobile: bool = True
    # Chance that a blow due at the very moment the player moves away still lands.
    tie_risk: float = TYPICAL_TIE_RISK


class _Foe(NamedTuple):
    square: str
    ready: int


class _Option(NamedTuple):
    move: str | None
    ticks: int
    at: str
    foes: tuple[_Foe, ...]
    harm: float


class Footwork(NamedTuple):
    """The first square to enter (None attacks, the player's own square waits) and what the plan expects."""

    square: str | None
    attacks: int
    harm: float
    harm_first: float
    cost: float


class FootworkPlanner:
    """Search short sequences of steps and attacks against predicted pursuit."""

    def __init__(self, memory: FloorMap, *, step_ticks: int = DEFAULT_STEP_TICKS,
                 attack_ticks: int = DEFAULT_ATTACK_TICKS, rest_ticks: int = DEFAULT_REST_TICKS,
                 avoid: Set[str] = frozenset()) -> None:
        self.memory = memory
        self.step_ticks = step_ticks
        self.attack_ticks = attack_ticks
        self.tick_cost = 1 / max(100, rest_ticks)
        self.avoid = frozenset(avoid) | memory.known_traps
        self._exits: dict[str, tuple[tuple[str, bool], ...]] = {}
        self._near: dict[str, dict[str, int]] = {}
        self._resolved: dict[tuple[str, tuple[_Foe, ...]], list[_Option]] = {}
        self._opponents: tuple[Opponent, ...] = ()

    def exits(self, square: str) -> tuple[tuple[str, bool], ...]:
        """Open neighbours and whether each lies straight ahead rather than on a diagonal."""
        known = self._exits.get(square)
        if known is None:
            straight = {cell.key for cell in self.memory.adjacent(square)}
            known = tuple(sorted(
                ((key, key in straight) for key in self.memory.passages(square)
                 if not self.memory.cells[key].closed_door),
                key=lambda move: not move[1],
            ))
            self._exits[square] = known
        return known

    def circles_freely(self, opponents: tuple[Opponent, ...]) -> bool:
        """Can a player turn corners ahead of these foes without giving any of them time to strike?"""
        turning = round(self.step_ticks * DIAGONAL_SCALE)
        return all(foe.timing.step >= self.step_ticks and foe.timing.step + foe.timing.wind_up > turning
                   for foe in opponents)

    def open_ground(self) -> set[str]:
        """Squares at the middle of a clear block wide enough to circle in."""
        place = self.memory.coordinates
        clear = {place(key) for key, cell in self.memory.cells.items()
                 if not cell.wall and not cell.closed_door and key not in self.avoid}
        around = range(-CIRCLING_RADIUS, CIRCLING_RADIUS + 1)
        return {key for key in self.memory.cells if (at := place(key)) in clear and at is not None
                and all((at[0], at[1] + x, at[2] + y) in clear for x in around for y in around)}

    def block_around(self, ground: set[str]) -> set[str]:
        """Every square of the clear blocks whose middles these are."""
        middles, around = {self.memory.coordinates(key) for key in ground}, range(-CIRCLING_RADIUS, CIRCLING_RADIUS + 1)
        return {key for key in self.memory.cells if (at := self.memory.coordinates(key)) is not None
                and any((at[0], at[1] + x, at[2] + y) in middles for x in around for y in around)}

    def touching(self, a: str, b: str) -> bool:
        return any(key == b for key, _ in self.exits(a))

    def distances_to(self, square: str) -> dict[str, int]:
        known = self._near.get(square)
        if known is None:
            known = {square: 0}
            queue = deque([square])
            while queue:
                key = queue.popleft()
                if known[key] >= 12:
                    continue
                for neighbor, _ in self.exits(key):
                    if neighbor not in known:
                        known[neighbor] = known[key] + 1
                        queue.append(neighbor)
            self._near[square] = known
        return known

    def _pursue(self, foe: _Foe, opponent: Opponent, player: str, elapsed: int,
                others: Set[str]) -> tuple[_Foe, float]:
        """Advance one foe to the end of the player's action and count the attacks it lands."""
        square, ready = foe
        timing = opponent.timing
        blows = 0.0
        distances = self.distances_to(player)
        while ready <= elapsed:
            if self.touching(square, player):
                lands = ready + timing.wind_up
                if lands == elapsed:
                    blows += opponent.tie_risk
                if lands >= elapsed:
                    break
                blows += 1
                ready += timing.wind_up + timing.recovery
                continue
            if not opponent.mobile:
                ready = elapsed
                break
            ready = max(ready, 0)
            options = [(distances[key], not straight, key) for key, straight in self.exits(square)
                       if key in distances and key != player and key not in others]
            if not options or min(options)[0] > distances.get(square, 99):
                ready = elapsed
                break
            _, diagonal, square = min(options)
            ready += round(timing.step * DIAGONAL_SCALE) if diagonal else timing.step
        return _Foe(square, ready - elapsed), blows

    def _advance(self, foes: tuple[_Foe, ...], opponents: tuple[Opponent, ...], player: str, elapsed: int,
                 *, moved_from: str | None) -> tuple[tuple[_Foe, ...], float]:
        after = []
        harm = 0.0
        squares = [foe.square for foe in foes]
        for index, (foe, opponent) in enumerate(zip(foes, opponents)):
            if (moved_from is not None and foe.ready < 0
                    and not self.touching(foe.square, player)):
                # Leaving reach spoils an attack in progress, so the foe can act again at once.
                foe = _Foe(foe.square, 0)
            others = {square for at, square in enumerate(squares) if at != index}
            moved, blows = self._pursue(foe, opponent, player, elapsed, others)
            squares[index] = moved.square
            harm += blows * opponent.harm
            after.append(moved)
        return tuple(after), harm

    def _options(self, player: str, foes: tuple[_Foe, ...], opponents: tuple[Opponent, ...]) -> list[_Option]:
        """Resolve each sensible next action: an attack, a step, or a wait for a foe that is not yet in reach."""
        key = player, foes
        if (known := self._resolved.get(key)) is not None:
            return known
        occupied = {foe.square for foe in foes}
        contact = any(self.touching(foe.square, player) for foe in foes)
        choices: list[tuple[str | None, int]] = [(None, self.attack_ticks) if contact else (player, self.step_ticks)]
        steps = [(square, straight) for square, straight in self.exits(player)
                 if square not in occupied and square not in self.avoid]
        clear = [step for step in steps if not any(self.touching(square, step[0]) for square in occupied)]
        for square, straight in (clear if len(clear) > 1 else steps):
            choices.append((square, self.step_ticks if straight else round(self.step_ticks * DIAGONAL_SCALE)))
        options = []
        for move, ticks in choices:
            at = player if move is None else move
            after, harm = self._advance(foes, opponents, at, ticks,
                                        moved_from=player if move not in (None, player) else None)
            options.append(_Option(move, ticks, at, after, harm))
        self._resolved[key] = options
        return options

    def plan(self, player: str, foes: tuple[tuple[str, int], ...], opponents: tuple[Opponent, ...],
             *, attack_value: float, caution: float = 1.0, horizon: int = PLANNING_TICKS,
             attack_first: bool = False, within: Set[str] | None = None) -> Footwork:
        """Search forward to the horizon and return the first action of the best plan found.

        Squares outside `within` cost a tenth of a blow each, so that a plan leaves it only to avoid being struck.
        """
        straying = 0.1 * sum(opponent.harm for opponent in opponents)
        if self._opponents != opponents:
            self._opponents, self._resolved = opponents, {}
        slices: list[dict] = [{} for _ in range(horizon // SLICE_TICKS + 1)]
        slices[0][player, tuple(_Foe(*foe) for foe in foes)] = 0.0, 0, 0.0, None, 0
        best = None
        for index, layer in enumerate(slices):
            if len(layer) > SLICE_WIDTH:
                kept = sorted(layer.items(), key=lambda entry: -entry[1][0])[:SLICE_WIDTH]
            else:
                kept = list(layer.items())
            for (at, chasing), (value, attacks, harm, first, elapsed) in kept:
                for option in self._options(at, chasing, opponents):
                    if attack_first and first is None and option.move not in (None, at):
                        continue
                    total = elapsed + option.ticks
                    worth = (value - option.harm * caution - option.ticks * self.tick_cost
                             + (attack_value if option.move is None else 0)
                             - (straying if within is not None and option.at not in within else 0))
                    begun = first or option
                    record = worth, attacks + (option.move is None), harm + option.harm, begun, total
                    if total >= horizon or index + 1 == len(slices):
                        if best is None or worth > best[0]:
                            best = record
                        continue
                    layer_after = slices[max(index + 1, total // SLICE_TICKS)]
                    state = option.at, option.foes
                    if state not in layer_after or worth > layer_after[state][0]:
                        layer_after[state] = record
        worth, attacks, harm, first, _ = best
        return Footwork(first.move, attacks, harm, first.harm, attack_value * attacks - worth)

    def shortest_paths(self, player: str, blocked: Set[str]) -> dict[str, tuple[float, str | None]]:
        """Walking ticks to every open mapped square, with the preceding square on the route."""
        best: dict[str, tuple[float, str | None]] = {player: (0.0, None)}
        heap = [(0.0, player)]
        while heap:
            cost, square = heappop(heap)
            if cost > best[square][0]:
                continue
            for neighbor, straight in self.exits(square):
                if neighbor in blocked or neighbor in self.avoid:
                    continue
                total = cost + self.step_ticks * (1 if straight else DIAGONAL_SCALE)
                if total < best.get(neighbor, (float("inf"), None))[0]:
                    best[neighbor] = total, square
                    heappush(heap, (total, neighbor))
        return best

    def harm_along(self, route: list[str], foes: tuple[tuple[str, int], ...], opponents: tuple[Opponent, ...]) -> float:
        """Expected harm from walking a route while the foes give chase."""
        chasing = tuple(_Foe(*foe) for foe in foes)
        total = 0.0
        for origin, square in zip(route, route[1:]):
            if any(foe.square == square for foe in chasing):
                return float("inf")
            straight = dict(self.exits(origin)).get(square, True)
            ticks = self.step_ticks if straight else round(self.step_ticks * DIAGONAL_SCALE)
            chasing, harm = self._advance(chasing, opponents, square, ticks, moved_from=origin)
            total += harm
        return total

    def run_for(self, player: str, foes: tuple[tuple[str, int], ...], opponents: tuple[Opponent, ...],
                goals: dict[str, float]) -> tuple[list[str], float] | None:
        """Pick the goal and route with the least expected harm. Goal values are extra costs in lost Health."""
        occupied = {square for square, _ in foes}
        beside = {key for square in occupied for key, _ in self.exits(square)} - {player}
        best = None
        for blocked in (occupied | beside, occupied):
            paths = self.shortest_paths(player, blocked)
            reached = sorted((cost * self.tick_cost + goals[goal], goal) for goal in goals
                             if goal != player and (cost := paths.get(goal, (None,))[0]) is not None)
            for estimate, goal in reached[:6]:
                route = [goal]
                while (previous := paths[route[-1]][1]) is not None:
                    route.append(previous)
                route.reverse()
                harm = self.harm_along(route[:60], foes, opponents)
                if best is None or harm + estimate < best[0]:
                    best = harm + estimate, route, harm
        return best[1:] if best is not None else None

    def cheapest_exchange(self, player: str, foes: tuple[tuple[str, int], ...], opponents: tuple[Opponent, ...],
                          *, caution: float = 1.0, attack_first: bool = False) -> Footwork | None:
        """Find the plan with the lowest cost per attack by repricing attacks at the best rate found so far."""
        # Start above any real rate: one attack can meet one reply more than the foe's cycle suggests.
        price = self.attack_ticks * self.tick_cost + caution * sum(
            (1 + self.attack_ticks / (opponent.timing.wind_up + opponent.timing.recovery)) * opponent.harm
            for opponent in opponents)
        best = None
        for _ in range(4):
            # Paying slightly over the going rate settles ties in favour of attacking now.
            plan = self.plan(player, foes, opponents, attack_value=1.1 * price + 0.1, caution=caution,
                             attack_first=attack_first)
            if plan.attacks == 0:
                return best
            rate = plan.cost / plan.attacks
            if best is not None and rate >= price:
                break
            best, price = plan, rate
        return best


def direction_to(turn: Turn, square: str) -> Direction | None:
    """The immediate step that enters a mapped square."""
    return next((direction for direction in turn.walkable_directions
                 if (cell := turn.cell_at(direction.offset)) is not None and cell.key == square), None)
