"""Map geometry and observations used when searching for concealed passages."""

from collections import Counter
from collections.abc import Iterator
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


class SearchRank(NamedTuple):
    """Higher fields win, in declaration order. Tied sites share a routing query."""

    near_return_stairs: bool
    has_searchable_walls: bool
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

    def overlooked_boundary_sites(self, memory: FloorMap, origin: str) -> set[str]:
        """Find reachable wall faces or unmapped edges with few searches from that square."""
        sites = set()
        for site, _ in memory.reachable(origin):
            if self.attempts_at(site.key) >= ORDINARY_WALL_SEARCHES:
                continue
            neighbors = memory.adjacent(site.key)
            if len(neighbors) < 4 or any(cell.wall for cell in neighbors):
                sites.add(site.key)
        return sites

    def retry_dead_end_sites(self, memory: FloorMap) -> set[str]:
        """Give corridor ends a second pass when all ordinary searches have run out."""
        return {key for key, count in self.completed_end_searches.items()
                if DEAD_END_SEARCHES <= count < 2 * DEAD_END_SEARCHES
                and (site := memory.cells.get(key)) is not None and is_searchable_dead_end(site, memory)}

    def stair_connection_sites(self, memory: FloorMap, origin: str, stairs: set[str]) -> set[str]:
        """Prefer searching here, then consider reachable sites across a wall from a stair passage."""
        sites: set[str] = set()
        for cell in squares_across_stair_walls(memory, origin, stairs):
            remaining = self.remaining_dead_end_searches(cell, memory)
            if remaining is None:
                remaining = ORDINARY_WALL_SEARCHES - self.attempts_at(cell.key)
            if remaining > 0:
                if cell.key == origin:
                    return {origin}
                sites.add(cell.key)
        if not sites:
            return set()
        return {cell.key for cell, _ in memory.reachable(origin) if cell.key in sites}

    def ranked_search_sites(self, turn: Turn, memory: FloorMap, *, returning: bool,
                           allow_unseen: bool, wall_limit: int) -> Iterator[set[str]]:
        sites_by_rank: dict[SearchRank, set[str]] = {}
        for site, distance in memory.reachable(turn.cell.key):
            rank = self.search_site_rank(turn, memory, site, distance, returning=returning,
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
        remaining = self.remaining_dead_end_searches(site, memory)
        if remaining is not None:
            if remaining == 0 or turn.hostiles:
                return None
            candidate_walls = wall_keys
            value = remaining * len(candidate_walls)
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
            value = sum(max(1, wall_limit - self.wall_searches[key]) for key in candidate_walls)
        if not candidate_walls and not can_search_unseen:
            return None
        near_exit = returning and any(
            neighbor.stairs_up for key in candidate_walls for neighbor in memory.adjacent(key)
        )
        # One search checks several boundaries. Favor corridor ends, especially near a lost exit.
        return SearchRank(
            near_return_stairs=near_exit,
            has_searchable_walls=bool(candidate_walls),
            value_after_travel=value - distance * 2,
            negative_distance=-distance,
        )
