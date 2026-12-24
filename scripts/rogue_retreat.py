"""Choose retreat steps from visible terrain and pursuer positions."""

from collections.abc import Callable, Set
from functools import cache
from typing import NamedTuple

from rogue_combat import OpponentHistory
from tor_client_bot import Action, Cell, Creature, Direction, FloorMap, Move, OpenDoor, Turn


def route_around_danger(turn: Turn, memory: FloorMap, goals: set[str], danger: Set[str], *,
                        avoid_traps: bool = False) -> Action | None:
    """Prefer a safe route, then allow danger at the goal before crossing danger en route."""
    if not goals:
        return None
    toward = memory.toward_avoiding_traps if avoid_traps else memory.toward
    if danger and any(goal not in danger for goal in goals):
        if step := toward(turn, goals, avoid=danger):
            return step
    if goals & danger:
        en_route_danger = danger - goals
        if en_route_danger and (step := toward(turn, goals, avoid=en_route_danger)):
            return step
    return toward(turn, goals)


def _steps_requiring_a_door(turn: Turn) -> set[str]:
    """Destination squares where the next action would open a door for any part of the body."""
    return {turn.cell_at(direction.offset).key for direction in Direction
            if direction.offset[2] == 0 and isinstance(turn.step(direction), OpenDoor)}


def recovery_stair_step(turn: Turn, memory: FloorMap, stairs: set[str], danger: Set[str]) -> Move | None:
    """Walk on familiar ground, or expose a dangerous next step so the caller can wait."""
    if not stairs:
        return None

    def eligible_move(step: Action | None) -> Move | None:
        if isinstance(step, Move) and (cell := turn.cell_at(step.direction.offset)):
            if cell.key in memory.visited or cell.key in stairs or cell.key in danger:
                return step
        return None

    step = memory.toward_avoiding_traps(turn, stairs, avoid=danger)
    if move := eligible_move(step):
        return move
    if step is not None:
        unfamiliar = memory.cells.keys() - memory.visited - stairs
        detour = memory.toward_avoiding_traps(turn, stairs, avoid=danger | unfamiliar | _steps_requiring_a_door(turn))
        if isinstance(detour, Move):
            return detour
    if danger:
        return eligible_move(memory.toward_avoiding_traps(turn, stairs))
    return None


def route_to_recovery_shelter(turn: Turn, memory: FloorMap, danger: Set[str]) -> Action | None:
    """Leave the exposed square immediately if a clear path leads to familiar shelter."""
    shelters = memory.visited - danger
    step = route_around_danger(turn, memory, shelters, danger, avoid_traps=True)
    if isinstance(step, OpenDoor):
        if detour := memory.toward_avoiding_traps(turn, shelters, avoid=danger | _steps_requiring_a_door(turn)):
            return detour
    return step


def evade_unseen_attacker(turn: Turn, attack_origin: str, memory: FloorMap | None = None,
                          *, recent: Set[str] = frozenset()) -> Move | None:
    """Favor clear non-recent steps away from the attack site, using the mapped route when it leaves sight."""
    steps = [(direction, cell) for direction in turn.walkable_directions
             if (cell := turn.cell_at(direction.offset)) is not None and cell.key != attack_origin]
    if not steps:
        return None

    origin_offsets = [cell.offset for cell in turn.visible_cells if cell.key == attack_origin]
    mapped_distances = {}
    if not origin_offsets and memory is not None:
        remaining = {cell.key for _, cell in steps}
        for site, distance in memory.reachable(attack_origin):
            if site.key in remaining:
                mapped_distances[site.key] = distance
                remaining.remove(site.key)
                if not remaining:
                    break

    best_rank = None
    step = None
    for direction, cell in steps:
        if origin_offsets:
            distance = min(max(abs(a - b) for a, b in zip(cell.offset, origin)) for origin in origin_offsets)
        else:
            distance = mapped_distances.get(cell.key, 0)
        blind_alley = memory is not None and memory.is_dead_end(cell.key)
        not_recent = cell.key not in recent
        cardinal = direction.offset[0] == 0 or direction.offset[1] == 0
        rank = cell.trap is None, not_recent, distance, not blind_alley, cardinal
        if best_rank is None or rank > best_rank:
            best_rank = rank
            step = Move(direction)
    return step


class RetreatStep(NamedTuple):
    direction: Direction
    improves_immediately: bool


class _VoronoiEscape(NamedTuple):
    reaches_exit: bool
    open_territory: bool
    safe_area: int


_VORONOI_MAX_TIME = 16
_VORONOI_OPEN_AREA = 6
_VORONOI_AREA_CAP = 24


def _enemy_arrival_times(
    turn: Turn,
    memory: FloorMap,
    speed_of: Callable[[Creature], int] | None,
) -> dict[str, int]:
    """Compute bounded minimum weighted enemy arrival times across the mapped floor."""
    import heapq

    times: dict[str, int] = {}
    heap: list[tuple[int, int, str]] = []
    for foe in turn.hostiles:
        speed = speed_of(foe) if speed_of is not None else 1
        step_cost = 2 if speed >= 2 else (3 if speed == 1 else 4)
        for cell in turn.cells_of(foe):
            if cell.key not in times:
                times[cell.key] = 0
                heapq.heappush(heap, (0, step_cost, cell.key))
    while heap:
        elapsed, step_cost, key = heapq.heappop(heap)
        if elapsed > times.get(key, _VORONOI_MAX_TIME + 1):
            continue
        nxt_time = elapsed + step_cost
        if nxt_time > _VORONOI_MAX_TIME:
            continue
        for neighbor in memory.passages(key):
            if nxt_time < times.get(neighbor, _VORONOI_MAX_TIME + 1):
                times[neighbor] = nxt_time
                heapq.heappush(heap, (nxt_time, step_cost, neighbor))
    return times


def _voronoi_escape(
    start_key: str,
    origin_key: str | None,
    first_cost: int,
    memory: FloorMap,
    enemy_times: dict[str, int],
    *,
    exits: Set[str],
    occupied: Set[str],
    frontier: Set[str],
) -> _VoronoiEscape:
    """Measure safe territory reachable strictly before any visible hostile."""
    from collections import deque

    if start_key in occupied or first_cost >= enemy_times.get(start_key, _VORONOI_MAX_TIME + 1):
        return _VoronoiEscape(start_key in exits, False, 0)
    traps = memory.known_traps
    blocked = set(occupied)
    if origin_key is not None:
        blocked.add(origin_key)
    seen = {start_key}
    queue = deque([(start_key, first_cost)])
    reaches_exit = start_key in exits
    reaches_frontier = start_key in frontier
    while queue and len(seen) < _VORONOI_AREA_CAP:
        key, elapsed = queue.popleft()
        nxt_time = elapsed + 2
        if nxt_time > _VORONOI_MAX_TIME:
            continue
        for neighbor in memory.passages(key, occupied=occupied):
            if neighbor in seen or neighbor in blocked or neighbor in traps:
                continue
            if nxt_time >= enemy_times.get(neighbor, _VORONOI_MAX_TIME + 1):
                continue
            seen.add(neighbor)
            if neighbor in exits:
                reaches_exit = True
            if neighbor in frontier:
                reaches_frontier = True
            queue.append((neighbor, nxt_time))
    area = len(seen)
    return _VoronoiEscape(reaches_exit, area >= _VORONOI_OPEN_AREA or reaches_frontier, area)


def choose_retreat_step(
    turn: Turn,
    damage_estimate: Callable[[Creature], int] | None = None,
    *,
    memory: FloorMap | None = None,
    exits: Set[str] = frozenset(),
    recent: Set[str] = frozenset(),
    speed_of: Callable[[Creature], int] | None = None,
) -> RetreatStep | None:
    """Reduce melee contacts first, then choose Voronoi-safe open escape routes."""
    if not turn.hostiles or not turn.walkable_directions:
        return None

    @cache
    def contacts_at(offset: tuple[int, int, int]) -> tuple[Creature, ...]:
        return tuple(foe for foe in turn.hostiles if turn.in_contact(foe, from_offset=offset))

    @cache
    def safety(offset: tuple[int, int, int]) -> tuple[int, int]:
        clearance = min(turn.distance_to(foe, from_offset=offset) for foe in turn.hostiles)
        return -len(contacts_at(offset)), clearance

    current = safety((0, 0, 0))
    close_pursuer = current[1] <= 3  # reuse the cached nearest-pursuer clearance

    if memory is None:
        improving = {}
        sidesteps = []
        for direction in turn.walkable_directions:
            score = safety(direction.offset)
            if score > current:
                contact_score, clearance = score
                cell = turn.cell_at(direction.offset)
                clear = cell.trap is None
                cardinal = direction.offset[0] == 0 or direction.offset[1] == 0
                improving[direction] = contact_score, clear, clearance, cardinal, True
            elif score == current:
                sidesteps.append(direction)

        if not improving:
            onward = best_onward_escape(turn, sidesteps, safety)
            return RetreatStep(onward, improves_immediately=False) if onward else None

        best = max(improving.values())
        contact_score, clear, _, _, _ = best
        if contact_score == 0 and not clear and not contacts_at((0, 0, 0)):
            if onward := best_onward_escape(turn, sidesteps, safety, avoid_traps=True):
                return RetreatStep(onward, improves_immediately=False)
        candidates = [direction for direction, rank in improving.items() if rank == best]
        if damage_estimate is not None and contact_score < 0 and len(candidates) > 1:
            candidates = _lowest_damage_steps(candidates, contacts_at, damage_estimate)
        direction = candidates[0]
        if len(candidates) > 1:
            direction = best_onward_escape(turn, candidates, safety) or direction
        return RetreatStep(direction, improves_immediately=True)

    # Graph-aware Voronoi escape selection.
    enemy_times = _enemy_arrival_times(turn, memory, speed_of)
    occupied = {cell.key for actor in turn.creatures for cell in turn.cells_of(actor)}
    # Cells the enemy can reach within 2-3 turns cannot be safely crossed to loop back to stairs.
    enemy_claimed = occupied | {key for key, elapsed in enemy_times.items() if elapsed <= 6}
    frontier = memory.frontier
    origin_key = turn.cell.key if turn.cell else None

    improving_ranks: dict[Direction, tuple] = {}
    sidesteps: list[Direction] = []
    sidestep_escapes: dict[Direction, tuple] = {}

    for direction in turn.walkable_directions:
        score = safety(direction.offset)
        cell = turn.cell_at(direction.offset)
        if cell is None:
            continue
        contact_score, clearance = score
        clear = cell.trap is None
        cardinal = direction.offset[0] == 0 or direction.offset[1] == 0
        open_escape = not memory.is_dead_end(cell.key)
        not_recent = cell.key not in recent
        first_cost = 2 if cardinal else 3
        voronoi = _voronoi_escape(
            cell.key, origin_key, first_cost, memory, enemy_times,
            exits=exits, occupied=occupied, frontier=frontier,
        )
        # Beyond the bounded Voronoi radius, require a path to exits that avoids the enemy's
        # immediate Voronoi zone so stepping deeper into a dead-end room does not look exit-connected.
        exit_avoid = (enemy_claimed | ({origin_key} if origin_key is not None else set())) - {cell.key} - set(exits)
        connected_to_exit = voronoi.reaches_exit or (
            bool(exits)
            and (
                cell.key in exits
                or memory.distance(cell.key, set(exits), avoid=exit_avoid) is not None
            )
        )
        avoid_slow_diag = cardinal if close_pursuer else True
        if score > current:
            improving_ranks[direction] = (
                contact_score,
                clear,
                not_recent,
                voronoi.reaches_exit,
                connected_to_exit,
                voronoi.open_territory,
                avoid_slow_diag,
                clearance,
                voronoi.safe_area,
                cardinal,
                open_escape,
            )
        elif score == current:
            sidesteps.append(direction)
            if contact_score == 0 and (voronoi.reaches_exit or connected_to_exit or voronoi.open_territory):
                sidestep_escapes[direction] = (
                    contact_score,
                    clear,
                    not_recent,
                    voronoi.reaches_exit,
                    connected_to_exit,
                    voronoi.open_territory,
                    avoid_slow_diag,
                    clearance,
                    voronoi.safe_area,
                    cardinal,
                    open_escape,
                )

    if not improving_ranks:
        if sidestep_escapes and current[0] == 0:
            # Prefer a sidestep with Voronoi escape to a corner-bound onward step.
            onward = best_onward_escape(
                turn,
                sorted(sidestep_escapes, key=sidestep_escapes.__getitem__, reverse=True),
                safety,
            )
            if onward is not None:
                return RetreatStep(onward, improves_immediately=False)
        onward = best_onward_escape(turn, sidesteps, safety)
        return RetreatStep(onward, improves_immediately=False) if onward else None

    best_improving = max(improving_ranks.values())
    contact_score, clear, _, imp_exit, imp_conn, imp_open = best_improving[:6]

    if contact_score == 0 and not clear and not contacts_at((0, 0, 0)):
        if onward := best_onward_escape(turn, sidesteps, safety, avoid_traps=True):
            return RetreatStep(onward, improves_immediately=False)

    # Allow a contact-free sidestep when improving steps either dead-end (not open, no exit)
    # or retreat into an exitless room while a clear sidestep stays connected to stairs.
    if contact_score == 0 and not imp_exit and not imp_conn and sidestep_escapes:
        best_side = max(sidestep_escapes.values())
        side_clear, side_exit, side_conn, side_open = best_side[1], best_side[3], best_side[4], best_side[5]
        if side_clear and (side_exit or side_conn or (not imp_open and side_open)):
            side_candidates = [d for d, r in sidestep_escapes.items() if r == best_side]
            chosen = best_onward_escape(turn, side_candidates, safety) or side_candidates[0]
            return RetreatStep(chosen, improves_immediately=False)

    candidates = [direction for direction, rank in improving_ranks.items() if rank == best_improving]
    if damage_estimate is not None and contact_score < 0 and len(candidates) > 1:
        candidates = _lowest_damage_steps(candidates, contacts_at, damage_estimate)
    direction = candidates[0]
    if len(candidates) > 1:
        direction = best_onward_escape(turn, candidates, safety) or direction
    return RetreatStep(direction, improves_immediately=True)


def _lowest_damage_steps(
    candidates: list[Direction],
    contacts_at: Callable[[tuple[int, int, int]], tuple[Creature, ...]],
    damage_estimate: Callable[[Creature], int],
) -> list[Direction]:
    """Break a movement tie only when every remaining foe has a damage estimate."""
    costs = {}
    for direction in candidates:
        total = 0
        for foe in contacts_at(direction.offset):
            damage = damage_estimate(foe)
            if damage == 0:
                return candidates
            total += damage
        costs[direction] = total
    lowest = min(costs.values())
    return [direction for direction in candidates if costs[direction] == lowest]


def best_onward_escape(
    turn: Turn,
    first_steps: list[Direction],
    safety: Callable[[tuple[int, int, int]], tuple[int, int]],
    *, avoid_traps: bool = False,
) -> Direction | None:
    """Choose a first step whose continuation improves on the starting square."""
    origin = (0, 0, 0)
    starting_safety = safety(origin)
    best_rank = None
    best_direction = None
    for direction in first_steps:
        cell = turn.cell_at(direction.offset)
        if avoid_traps and cell.trap is not None:
            continue
        cardinal = direction.offset[0] == 0 or direction.offset[1] == 0
        first_safety = safety(direction.offset)
        for second in turn.walkable_from(cell):
            destination = tuple(a + b for a, b in zip(direction.offset, second.offset))
            if destination == origin:
                continue
            destination_clear = turn.cell_at(destination).trap is None
            if avoid_traps and not destination_clear:
                continue
            onward_safety = safety(destination)
            if onward_safety < first_safety or onward_safety <= starting_safety:
                continue
            contact_score, clearance = onward_safety
            rank = contact_score, cell.trap is None, destination_clear, clearance, cardinal
            if best_rank is None or rank > best_rank:
                best_direction, best_rank = direction, rank
    return best_direction


def _flanked_by_walls(turn: Turn, x: int, y: int, direction: Direction) -> bool:
    """Are both sides of this cardinal passage known walls?"""
    dx, dy, _ = direction.offset
    left = turn.cell_at((x - dy, y + dx, 0))
    right = turn.cell_at((x + dy, y - dx, 0))
    return left is not None and left.wall and right is not None and right.wall


def _closing_squares(turn: Turn, foe: Creature, occupied: set[tuple[int, int, int]]) -> set[Direction]:
    """Open squares next to the player that this foe can reach in one step."""
    columns = {(x, y) for x, y, _ in foe.cells}
    if len(columns) != 1:
        return set()
    fx, fy = next(iter(columns))
    heights = {z for _, _, z in foe.cells}

    def clear(x: int, y: int) -> bool:
        return all((x, y, z) not in occupied and (cell := turn.cell_at((x, y, z))) is not None and not cell.wall
                   and (cell.door is None or cell.door.open) for z in heights)

    approaches = set()
    for direction in turn.walkable_directions:
        x, y, _ = direction.offset
        if max(abs(fx - x), abs(fy - y)) != 1 or not turn.in_contact(foe, from_offset=direction.offset):
            continue
        # Check the closing step at every visible height. A diagonal also needs one clear side.
        sides = ((fx, y), (x, fy)) if fx != x and fy != y else ((x, y),)
        if clear(x, y) and any(clear(*side) for side in sides):
            approaches.add(direction)
    return approaches


def converging_pursuers(turn: Turn, distances: list[tuple[Creature, int]]) -> bool:
    """Can two foes enter melee through different open squares in one horizontal step?"""
    close = [foe for foe, distance in distances if distance == 2]
    if len(close) < 2 or any(x or y for x, y, _ in turn.body):
        return False
    occupied = {cell for creature in turn.creatures for cell in creature.cells}
    earlier_squares = set()
    for foe in close:
        squares = _closing_squares(turn, foe, occupied)
        if squares and earlier_squares and len(earlier_squares | squares) > 1:
            return True
        earlier_squares.update(squares)
    return False


def take_corridor(turn: Turn, pursuers: list[tuple[Creature, int]]) -> Move | None:
    """Enter a narrow passage with a clear retreat and the pursuers on the far side."""
    for direction in turn.walkable_directions:
        dx, dy, _ = direction.offset
        if dx and dy:
            continue
        if any(turn.distance_to(foe, from_offset=direction.offset) <= distance for foe, distance in pursuers):
            continue
        entrance = turn.cell_at(direction.offset)
        if entrance is None or entrance.trap or direction not in turn.walkable_from(entrance):
            continue
        retreat = turn.cell_at((2 * dx, 2 * dy, 0))
        if retreat is None or retreat.trap:
            continue
        if _flanked_by_walls(turn, dx, dy, direction) and not _flanked_by_walls(turn, 0, 0, direction):
            return Move(direction)
    return None


def _stair_distance(offset: tuple[int, int, int], goal: tuple[int, int, int]) -> tuple[int, int]:
    """Count diagonal walking steps, breaking ties by total axis distance."""
    dx, dy = abs(goal[0] - offset[0]), abs(goal[1] - offset[1])
    return max(dx, dy), dx + dy


def _preferred_visible_stairs(turn: Turn, memory: FloorMap, exits: set[str],
                             avoid: set[str]) -> list[Cell]:
    """Rank reachable visible stairs by traps, mapped walking distance, then geometry."""
    views_by_exit: dict[str, list[Cell]] = {}
    for cell in turn.visible_cells:
        if cell.key in exits and cell.offset[2] == 0:
            views_by_exit.setdefault(cell.key, []).append(cell)
    if not views_by_exit or turn.cell is None:
        return []
    exits_by_rank = {}
    for site, steps in memory.reachable(turn.cell.key, avoid=avoid):
        for cell in views_by_exit.pop(site.key, ()):
            rank = cell.trap is not None, steps, _stair_distance((0, 0, 0), cell.offset)
            exits_by_rank.setdefault(rank, []).append(cell)
        if not views_by_exit:
            break
    return exits_by_rank[min(exits_by_rank)] if exits_by_rank else []


def assess_adjacent_retreat_stairs(turn: Turn, exits: set[str],
                                opponents: OpponentHistory) -> tuple[Move | None, set[str]]:
    """Rank immediate exits and identify unsafe squares for longer routes this turn."""
    contacts = sum(turn.in_contact(foe) for foe in turn.hostiles)
    rejected = set()
    candidates = []
    for direction in turn.walkable_directions:
        cell = turn.cell_at(direction.offset)
        if cell is None or cell.key not in exits:
            continue
        if cell.trap:
            rejected.add(cell.key)
            continue
        exposure = opponents.melee_exposure(turn, cell.offset)
        guards = len(exposure.foes)
        if guards and (not turn.health or guards > contacts or exposure.threatens(turn.health, rounds=2)):
            rejected.add(cell.key)
            continue
        clearance = min((turn.distance_to(foe, from_offset=cell.offset) for foe in turn.hostiles), default=0)
        candidates.append(((exposure.damage, guards, -clearance), direction))
    if not candidates:
        return None, rejected
    _, direction = min(candidates, key=lambda candidate: candidate[0])
    return Move(direction), rejected


def stair_retreat_step(turn: Turn, memory: FloorMap, exits: set[str],
                       previous_square: str | None, *, avoid: Set[str] = frozenset()) -> Move | OpenDoor | None:
    """Approach visible stairs or follow a remembered route, avoiding pursuit and backtracking."""
    excluded = {cell.key for foe in turn.hostiles for cell in turn.cells_of(foe)}
    excluded.update(avoid)
    if previous_square is not None:
        excluded.add(previous_square)
    traps = memory.known_traps
    # Try every exit on clear ground before considering a route through a known trap.
    for blocked in ((excluded | traps, excluded) if traps else (excluded,)):
        destinations = exits - blocked
        if step := _approach_visible_exit(turn, memory, destinations, blocked):
            return step
        if step := memory.toward(turn, destinations, avoid=blocked, prefer_safe=False):
            return step
    return None


def _approach_visible_exit(turn: Turn, memory: FloorMap, exits: set[str], avoid: set[str]) -> Move | None:
    """Approach the best visible stairs while keeping clear of pursuers."""
    destinations = _preferred_visible_stairs(turn, memory, exits, avoid)
    if turn.cell is None or not destinations:
        return None
    current_distance = _stair_distance((0, 0, 0), destinations[0].offset)

    approaches = []
    for direction in turn.walkable_directions:
        offset = direction.offset
        candidate = turn.cell_at(offset)
        if candidate is None or candidate.key in avoid:
            continue
        if candidate.key not in exits and memory.is_dead_end(candidate.key):
            continue
        remaining = min(_stair_distance(offset, goal.offset) for goal in destinations)
        if remaining >= current_distance:
            continue
        clearance = min((turn.distance_to(foe, from_offset=offset) for foe in turn.hostiles), default=0)
        steps, axis_distance = remaining
        rank = clearance, candidate.trap is None, -steps, -axis_distance, direction.value
        approaches.append((rank, direction, candidate.key))

    goals = {cell.key for cell in destinations}
    # Enter an approach only if it reaches the stairs without doubling back past the pursuer.
    # A route through another square that can be entered straight from here is a detour too.
    beside = {cell.key for direction in turn.walkable_directions
              if (cell := turn.cell_at(direction.offset)) is not None and cell.key not in exits}
    blocked = avoid | {turn.cell.key}
    for _, direction, start in sorted(approaches, reverse=True):
        if memory.distance(start, goals, avoid=blocked | (beside - {start})) is not None:
            return Move(direction)
    return None
