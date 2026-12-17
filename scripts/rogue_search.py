"""Map geometry and observations used when searching for concealed passages."""

from collections import Counter
from collections.abc import Iterator, Set
from dataclasses import dataclass, field
from typing import NamedTuple, Self

from rogue_activity import receipt_history_expired
from tor_client_bot import ActivityPhase, Cell, FloorMap, RememberedCell, Result, Turn


ORDINARY_WALL_SEARCHES = 3
DEAD_END_SEARCHES = 6


class SearchCoverage(NamedTuple):
    """Walls visible at submission, with cardinally adjacent faces recorded separately."""

    nearby: frozenset[str]
    direct: frozenset[str]

    @classmethod
    def from_turn(cls, turn: Turn) -> Self:
        nearby, direct = set(), set()
        for cell in turn.visible_cells:
            x, y, z = cell.offset
            if not cell.wall or z != 0 or max(abs(x), abs(y)) > 3:
                continue
            nearby.add(cell.key)
            if abs(x) + abs(y) == 1:
                direct.add(cell.key)
        return cls(frozenset(nearby), frozenset(direct))


def junction_wall(turn: Turn) -> Cell | None:
    """The closed fourth branch of an otherwise open three-way corridor junction."""
    if not turn.cell or turn.cell.stairs_up or turn.cell.stairs_down or turn.hostiles:
        return None
    sides = [turn.cell_at(at) for at in ((0, -1, 0), (0, 1, 0), (-1, 0, 0), (1, 0, 0))]
    if any(cell is None or cell.door for cell in sides):
        return None
    walls = [cell for cell in sides if cell.wall]
    if len(walls) != 1:
        return None
    if all((corner := turn.cell_at((x, y, 0))) and corner.wall for x in (-1, 1) for y in (-1, 1)):
        return walls[0]
    return None


def is_searchable_dead_end(site: Cell | RememberedCell, memory: FloorMap) -> bool:
    if site.stairs_up or site.stairs_down or not memory.is_dead_end(site.key):
        return False
    # Revealing the only exit leaves three walls, just like the end of a corridor.
    return not any(cell.closed_door and cell.key not in memory.visited for cell in memory.adjacent(site.key))


def squares_across_stair_walls(memory: FloorMap, origin: str, stairs: set[str]) -> set[RememberedCell]:
    """Find floor squares separated by one wall from a passage leading to the stairs."""
    candidates: set[RememberedCell] = set()
    remaining_stairs = stairs.copy()
    while remaining_stairs:
        passage = {cell.key for cell, _ in memory.reachable(remaining_stairs.pop())}
        remaining_stairs.difference_update(passage)
        if origin in passage:
            continue
        walls = {cell.key for key in passage for cell in memory.adjacent(key) if cell.wall}
        for wall in walls:
            candidates.update(cell for cell in memory.adjacent(wall) if not cell.wall and cell.key not in passage)
    return candidates


class MappingChart:
    """Match disclosed mapping-chart wall faces to current observations for secret-door hints."""

    _CARDINALS = ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0))

    def __init__(self, chart) -> None:
        aligned = {comp.number for comp in chart.components if comp.alignment == "aligned"}
        self.faces: dict[int, dict[tuple[int, int, int], set[tuple[int, int, int]]]] = {}
        self.secrets: dict[int, set[tuple[int, int, int]]] = {}
        for mark in chart.marks:
            if mark.component not in aligned or mark.position is None:
                continue
            if mark.feature == "wall_face" and mark.normal is not None and mark.normal[2] == 0:
                self.faces.setdefault(mark.component, {}).setdefault(mark.normal, set()).add(mark.position)
            elif mark.feature == "secret_door":
                self.secrets.setdefault(mark.component, set()).add(mark.position)

    def search_walls(self, turn: Turn) -> set[str]:
        visible = {cell.offset: cell for cell in turn.visible_cells if cell.offset[2] == 0}
        floor = {at for at, cell in visible.items() if not cell.wall}
        faces: dict[tuple[tuple[int, int, int], tuple[int, int, int]], str] = {}
        for at, cell in visible.items():
            x, y, z = at
            if cell.wall:
                for dx, dy, _ in self._CARDINALS:
                    if (x + dx, y + dy, z) in floor:
                        faces[at, (dx, dy, 0)] = cell.key
        if len(set(faces.values())) < 3:
            return set()

        def rotate(at: tuple[int, int, int], turns: int) -> tuple[int, int, int]:
            x, y, z = at
            return ((x, y, z), (-y, x, z), (-x, -y, z), (y, -x, z))[turns]

        matches: list[set[str]] = []
        for turns in range(4):
            rotated = [(rotate(at, turns), rotate(normal, turns), key)
                       for (at, normal), key in faces.items()]
            for component, chart_faces in self.faces.items():
                anchor, normal, _ = min(rotated, key=lambda row: len(chart_faces.get(row[1], ())))
                for origin in chart_faces.get(normal, ()):
                    dx, dy, dz = (b - a for a, b in zip(anchor, origin))
                    if all((x + dx, y + dy, z + dz) in chart_faces.get(facing, ())
                           for (x, y, z), facing, _ in rotated):
                        if matches:
                            return set()
                        secrets = self.secrets.get(component, set())
                        matches.append({key for (x, y, z), _, key in rotated
                                        if (x + dx, y + dy, z + dz) in secrets})
        return matches[0] if matches else set()


def _is_corridor_side(site: RememberedCell, memory: FloorMap) -> bool:
    """True for a narrow two-wall passage tile whose open exits share no other open floor."""
    neighbors = memory.adjacent(site.key)
    if len(neighbors) != 4:
        return False
    open_neighbors = [cell for cell in neighbors if not cell.wall]
    if len(open_neighbors) != 2:
        return False
    first_open = {cell.key for cell in memory.adjacent(open_neighbors[0].key) if not cell.wall}
    second_open = {cell.key for cell in memory.adjacent(open_neighbors[1].key) if not cell.wall}
    return not ((first_open & second_open) - {site.key})


class SearchRank(NamedTuple):
    """Higher fields win, in declaration order. Tied sites share a routing query."""

    charted_entrance: bool
    near_return_stairs: bool
    has_searchable_walls: bool
    is_dead_end: bool
    has_under_searched_walls: bool
    prefer_room_or_end: bool
    value_after_travel: int
    negative_distance: int


@dataclass(frozen=True)
class PendingSearch:
    submitted_at: int
    receipt: Result
    coverage: SearchCoverage
    origin: str
    at_dead_end: bool


@dataclass
class SearchHistory:
    """Account for admitted searches and the walls covered by completed actions."""

    admissions: Counter[str] = field(default_factory=Counter)
    unsuccessful_searches: Counter[str] = field(default_factory=Counter)
    completed_end_searches: Counter[str] = field(default_factory=Counter)
    pending_search: PendingSearch | None = None
    wall_searches: Counter[str] = field(default_factory=Counter)
    direct_wall_searches: Counter[str] = field(default_factory=Counter)
    charted_entrances: set[str] = field(default_factory=set)

    def _record_completion(self, origin: str, coverage: SearchCoverage, *, at_dead_end: bool) -> None:
        self.wall_searches.update(coverage.nearby)
        self.direct_wall_searches.update(coverage.direct)
        if at_dead_end:
            self.completed_end_searches[origin] += 1

    def observe(self, turn: Turn) -> None:
        search = self.pending_search
        if search is None:
            return
        phase = turn.outcome_of(search.receipt)
        if phase is ActivityPhase.RESOLVED:
            self._record_completion(search.origin, search.coverage, at_dead_end=search.at_dead_end)
        elif phase in (ActivityPhase.FAILED, ActivityPhase.CANCELLED):
            self.unsuccessful_searches[search.origin] += 1
        elif not receipt_history_expired(turn, phase, search.submitted_at):
            return
        # A later ready picture without the receipt leaves the outcome unknown.
        self.pending_search = None

    def admit(self, turn: Turn, origin: Cell, receipt: Result | None, memory: FloorMap | None) -> None:
        self.admissions[origin.key] += 1
        coverage = SearchCoverage.from_turn(turn)
        at_dead_end = memory is not None and is_searchable_dead_end(origin, memory)
        if receipt is None or receipt.activity is None:
            self._record_completion(origin.key, coverage, at_dead_end=at_dead_end)
            return
        self.pending_search = PendingSearch(turn.tick, receipt, coverage, origin.key, at_dead_end)

    def attempts_at(self, key: str) -> int:
        """Count admitted searches toward the site limit unless the game reports failure or cancellation."""
        return self.admissions[key] - self.unsuccessful_searches[key]

    def remaining_dead_end_searches(self, site: Cell | RememberedCell, memory: FloorMap) -> int | None:
        """Return the unused completed-search allowance, or None for an ordinary search site."""
        if not is_searchable_dead_end(site, memory):
            return None
        return max(0, DEAD_END_SEARCHES - self.completed_end_searches[site.key])

    def overlooked_boundary_sites(self, memory: FloorMap, origin: str, *, limit: int = ORDINARY_WALL_SEARCHES) -> set[str]:
        """Find reachable wall faces or unmapped edges with few searches from that square."""
        sites = set()
        for site, _ in memory.reachable(origin):
            if self.attempts_at(site.key) >= limit:
                continue
            neighbors = memory.adjacent(site.key)
            if len(neighbors) < 4 or any(cell.wall for cell in neighbors):
                sites.add(site.key)
        return sites

    def retry_dead_end_sites(self, memory: FloorMap, *, max_searches: int = 2 * DEAD_END_SEARCHES) -> set[str]:
        """Give corridor ends a second pass when all ordinary searches have run out."""
        return {key for key, count in self.completed_end_searches.items()
                if DEAD_END_SEARCHES <= count < max_searches
                and (site := memory.cells.get(key)) is not None and is_searchable_dead_end(site, memory)}

    def stair_connection_sites(self, memory: FloorMap, origin: str, stairs: set[str],
                               *, limit: int = ORDINARY_WALL_SEARCHES) -> set[str]:
        """Prefer searching here, then consider reachable sites across a wall from a stair passage."""
        sites: set[str] = set()
        for cell in squares_across_stair_walls(memory, origin, stairs):
            remaining = self.remaining_dead_end_searches(cell, memory)
            if remaining is None:
                remaining = limit - self.attempts_at(cell.key)
            if remaining > 0:
                if cell.key == origin:
                    return {origin}
                sites.add(cell.key)
        if not sites:
            return set()
        return {cell.key for cell, _ in memory.reachable(origin) if cell.key in sites}

    def ranked_search_sites(self, turn: Turn, memory: FloorMap, *, returning: bool,
                           allow_unseen: bool, wall_limit: int,
                           avoid: Set[str] = frozenset()) -> Iterator[set[str]]:
        sites_by_rank: dict[SearchRank, set[str]] = {}
        seen: set[str] = set()
        safe_avoid = set(avoid) | memory.known_traps
        # Rank using the same safe-graph distances that routing follows so trap detours cannot oscillate.
        traversals = [memory.reachable(turn.cell.key, avoid=safe_avoid)]
        if safe_avoid:
            traversals.append(memory.reachable(turn.cell.key))
        for fallback, reachable in enumerate(traversals):
            for site, distance in reachable:
                if site.key in seen:
                    continue
                seen.add(site.key)
                effective_distance = distance + (1000 if fallback else 0)
                rank = self.search_site_rank(turn, memory, site, effective_distance, returning=returning,
                                             allow_unseen=allow_unseen, wall_limit=wall_limit)
                if rank is None:
                    continue
                sites_by_rank.setdefault(rank, set()).add(site.key)
        # Route to tied destinations together so a clear path wins over a trapped one.
        for rank in sorted(sites_by_rank, reverse=True):
            yield sites_by_rank[rank]

    def search_site_rank(self, turn: Turn, memory: FloorMap, site: RememberedCell, distance: int, *,
                         returning: bool, allow_unseen: bool, wall_limit: int) -> SearchRank | None:
        neighbors = memory.adjacent(site.key)
        can_search_unseen = allow_unseen and len(neighbors) < 4
        wall_keys = {cell.key for cell in neighbors if cell.wall}
        charted_walls = wall_keys & self.charted_entrances
        remaining = self.remaining_dead_end_searches(site, memory)
        is_dead_end = False
        under_searched = False
        if charted_walls and self.attempts_at(site.key) < max(8, wall_limit):
            candidate_walls = charted_walls
            value = sum(max(1, max(8, wall_limit) - self.direct_wall_searches[key]) for key in charted_walls)
            under_searched = True
        elif remaining is not None:
            if remaining == 0 or turn.hostiles:
                return None
            candidate_walls = wall_keys
            value = remaining * len(candidate_walls)
            is_dead_end = True
            under_searched = True
        else:
            attempts = self.attempts_at(site.key)
            # A missing cardinal neighbor allows one final search after the wall budget runs out.
            site_limit = wall_limit + int(can_search_unseen)
            if attempts >= site_limit:
                return None
            candidate_walls = set()
            if attempts < wall_limit:
                # A search from another square can miss a concealed door around a dark corner.
                candidate_walls = {key for key in wall_keys if attempts == 0 or self.wall_searches[key] < wall_limit}
            under_searched = any(self.wall_searches[key] < wall_limit for key in candidate_walls)
            value = sum(max(1, wall_limit - self.wall_searches[key]) for key in candidate_walls)
        if not candidate_walls and not can_search_unseen:
            return None
        near_exit = returning and any(
            neighbor.stairs_up for key in candidate_walls for neighbor in memory.adjacent(key)
        )
        # One search checks several boundaries. Favor charted doors, dead ends, and under-searched room walls.
        return SearchRank(
            charted_entrance=bool(charted_walls),
            near_return_stairs=near_exit,
            has_searchable_walls=bool(candidate_walls),
            is_dead_end=is_dead_end,
            has_under_searched_walls=under_searched or (distance == 0 and len(candidate_walls) >= 2),
            prefer_room_or_end=(distance == 0) or (not under_searched) or (not _is_corridor_side(site, memory)),
            value_after_travel=value - distance * 2,
            negative_distance=-distance,
        )
