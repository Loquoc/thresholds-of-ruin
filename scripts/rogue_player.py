"""Rogue retrieval strategy using the ordinary Python player interface."""

from __future__ import annotations

from collections import Counter, deque
from collections.abc import Iterable, Sequence, Set
from dataclasses import dataclass, field
from enum import StrEnum
from typing import NamedTuple
import re

from tor_client_bot import (
    Action,
    ActivityChoice,
    ActivityPhase,
    AbilityOutcome,
    ChartKind,
    CombatReport,
    Cell,
    Device,
    DeviceActivation,
    Direction,
    Drop,
    Creature,
    Escape,
    FloorMap,
    GroundItem,
    Identify,
    Item,
    ItemUse,
    Move,
    OpenDoor,
    Pickup,
    RestorableLosses,
    Result,
    StairAttempt,
    Shot,
    Turn,
    Training,
    UseAbility,
    UseItem,
    Wait,
    Zap,
)

from rogue_combat import choose_healing_potion as choose_healing_potion
from rogue_combat import (
    below_half_health, choose_melee_attack, choose_projectile, clear_shots, ranked_melee_targets,
    includes_self_damage, recovery_deficit,
    MeleeExposure, OpponentHistory, PolymorphHistory, witnessed_unseen_attack,
)
from rogue_layout import frontier_scores, hidden_doorway_walls, leftover_value
from rogue_loot import (
    ArrowRecovery, LootGoals, guarded_supply_cells, loot_goals, preferred_pickup,
    remembered_item_destinations, route_to_loot, usable_melee_weapon,
)
from rogue_training import purchase_training
from rogue_trials import PotionTrials, ScrollTrials, WandTrials, stack_was_reduced, trial_appearance
from rogue_retreat import (
    assess_adjacent_retreat_stairs, stair_retreat_step,
    choose_retreat_step, converging_pursuers, evade_unseen_attacker,
    recovery_stair_step, route_around_danger, route_to_recovery_shelter, take_corridor,
)
from rogue_search import (
    FloorPlan, LIKELY_WALL_SEARCHES, ORDINARY_WALL_SEARCHES, SearchHistory, junction_wall,
)
from rogue_food import (
    MEAL_HUNGER, URGENT_HUNGER, FoodScoutHistory, MealHistory, choose_meal,
    edible_items, estimate_carried_food, FloorTravelTimes,
)
from rogue_tactics import (
    CIRCLING_RADIUS, FoeClocks, Footwork, FootworkPlanner, Opponent, direction_to, ground_square,
)
from rogue_gear import (
    can_wield_shortbow, choose_armor, choose_growth_or_identification, choose_ring, improve_worn_gear, melee_score,
    identification_target, needs_identification, offered_item_use, primary_weapon_slot, ready_weapon,
    ready_weapon_for_range, reveal_unseen_attacker,
)


RECENT_DANGER_TICKS = 1200
# A warning lasts twice as long each time the same square earns it again, up to this many doublings.
MAX_WARNING_DOUBLINGS = 5
ELEMENTAL_WANDS = {"item.wand.wand-fire", "item.wand.wand-cold", "item.wand.wand-lightning"}
ELEMENTAL_RAY_RANGE = 6
# Creatures of the cold and fire subtypes take nothing from their own element.
ELEMENT_IMMUNE_SPECIES = {"item.wand.wand-cold": {"ice monster", "yeti"}, "item.wand.wand-fire": {"dragon"}}
# Share of current Health a fight has to cost before it is worth a charge.
RAY_FIGHT_SHARE = 0.25
# Health above which a reflected ray, 6d6 damage, is very unlikely to kill.
RAY_REFLECTION_HEALTH = 25
FRONTIER_DISTANCE_WEIGHT = 1.0
# An unseen attacker keeps hunting for this long, and lands most of its blows on a player who stands still.
UNSEEN_HUNT_TICKS = 2_500
# Consecutive steps clear of a foe before the player must take the attack on offer.
MAX_STEPS_BETWEEN_ATTACKS = 4
MAX_OUTRUN_STEPS = 40
# Typical share of the player's blows that land above floor 8, and from there down.
HIT_CHANCE_SHALLOW, HIT_CHANCE_DEEP = 0.5, 0.65
# Walking costs food, so a player short of it fights on or looks for an exit instead of circling to recover.
RECOVERY_RUN_RESERVE = 250
# A pursuer that drops back or out of sight for a moment does not end the run.
RECOVERY_RUN_MEMORY_TICKS = 1_500
MAX_UNSEEN_FLIGHTS = 4
# A phantom usually falls to four or five blows. This is one and a half times the average Health lost for each.
UNSEEN_BODY_BLOWS = 5
UNSEEN_BODY_BLOW_COST = 6
# Set a search site aside for a while after this many steps toward sites without a search, or once no route leads to it.
MAX_SEARCH_APPROACH_STEPS = 120
BARRED_SITE_TICKS = 20_000
# A foe at least this far away does not interrupt the walk to a search site.
DISTANT_FOE = 8
# A creature that has turned a healthy player back from one search site this often is not going to leave.
MAX_SEARCH_RETREATS = 2
# Exploring past a known danger from one square this often without finding new ground means something keeps turning it back.
MAX_REPEATED_CROSSINGS = 5
# The share of Health worth spending on a foe that never follows. Breaking off from it costs only a few steps.
ROOTED_FIGHT_SHARE = 0.75
# Against a foe that cannot be shaken off, fight on while the expected cost of winning stays below this many times Health.
# Damage varies enough that a player often survives a fight that costs all its Health on average.
LAST_STAND_SHARE = 1.5
REFUSED_STEP_TICKS = 300
FOOTWORK_MEMORY_TICKS = 2_000
# Footwork makes the monsters on these floors cheap to fight, and each level gained helps against later ones.
FULLY_EXPLORED_FLOORS = range(1, 15)
# Units of nutrition, eaten or carried, that must remain before exploring past a known stair.
EXPLORATION_RESERVE = 700
# How far from the stairs to count an unexplored square that a magic mapping chart shows no way from.
OFF_CHART_STEPS = 200
# Give up on the rest of a floor after this long without seeing a new square.
FRUITLESS_EXPLORATION_TICKS = 12_000
# Leave loot that keeps slipping out of view alone for this long.
SUPPLY_PAUSE_TICKS = 5_000
# Entering a square this often within the last dozen steps means the player is pacing, not escaping.
PACING_VISITS = 3
# Once foes have broken off this many trips for food on a floor, leave it until the player is hungry.
MAX_BROKEN_FOOD_TRIPS = 4
# How long a dropped scare-monster scroll keeps foes off its square and their blows off whoever stands there.
SCARE_WARD_TICKS = 10_000
SCARE_SCROLL = "item.scroll.scare-monster"
XEROC_FLOORS = range(16, 26)
UNSTEADY_CONDITIONS = ("rogue.levitation", "rogue.blindness", "rogue.confused", "rogue.potion_confusion")


class MemoryReason(StrEnum):
    """Trace reasons that also govern memory updates on admission."""

    CANCEL_STALLED_SCROLL = "cancel_stalled_scroll"
    CANCEL_STALLED_STAIR = "cancel_stalled_stair"
    WAIT_AFTER_CANCEL = "wait_after_cancel"
    TEST_UNKNOWN_DEVICE = "test_unknown_device"
    LIGHT_ROOM = "light_room"
    CANCEL_DRAINER = "cancel_drainer"
    SLOW_APPROACH = "slow_approach"
    POLYMORPH_THREAT = "polymorph_threat"
    SCOUT_FOR_FOOD = "scout_for_food"
    SEEK_STAIRS = "seek_stairs"
    EXPLORE = "explore"
    TAKE_CORRIDOR = "take_corridor"
    RETREAT_TO_STAIRS = "retreat_to_stairs"
    RETREAT = "retreat"
    BREAK_CONTACT = "break_contact"
    TEST_UNKNOWN_MAGIC = "test_unknown_magic"
    STUDY_SCROLL_AT_EXIT = "study_scroll_at_exit"
    RETREAT_UPSTAIRS = "retreat_upstairs"
    RETREAT_DOWNSTAIRS = "retreat_downstairs"
    WARD_SCARE_MONSTER = "ward_scare_monster"
    STEP_CLEAR = "step_clear"
    AWAIT_APPROACH = "await_approach"
    OUTRUN = "outrun"


CONTROL_DEVICES = (
    ("item.wand.wand-slow", MemoryReason.SLOW_APPROACH),
    ("item.wand.wand-polymorph", MemoryReason.POLYMORPH_THREAT),
    ("item.wand.wand-magic-missile", "magic_missile"),
)


class Engagement(NamedTuple):
    """Nearby foes in the planner's terms and the price of beating them all.

    ``attacks_needed`` counts the player's attacks, weighted by the share of the foes' harm still standing for each.
    """

    planner: FootworkPlanner
    squares: tuple[tuple[str, int], ...]
    opponents: tuple[Opponent, ...]
    attacks_needed: float


@dataclass(frozen=True)
class PendingStair:
    attempt: StairAttempt
    pursuers: tuple[str, ...]

    @property
    def departure(self) -> tuple[str, Direction]:
        """The origin and direction share one cancellation allowance across retries."""
        return self.attempt.origin, self.attempt.direction


@dataclass
class StairCrossings:
    pending: PendingStair | None = None
    cancelled_departures: set[tuple[str, Direction]] = field(default_factory=set)
    deferred_departure: tuple[str, Direction] | None = None

    def can_cancel(self, previous: Result) -> bool:
        pending = self.pending
        return (pending is not None and pending.attempt.receipt == previous
                and pending.departure not in self.cancelled_departures)

    def record_cancellation(self) -> None:
        if self.pending is not None:
            self.cancelled_departures.add(self.pending.departure)
            self.deferred_departure = self.pending.departure

    def observe(self, turn: Turn) -> PendingStair | None:
        """Return a witnessed arrival once. Keep uncertain or still-busy crossings pending."""
        pending = self.pending
        if pending is None:
            return None
        arrived = turn.stair_arrival(pending.attempt)
        if arrived is False:
            self.pending = None
        elif arrived and (turn.can_act or turn.terminal):
            self.pending = None
            self.cancelled_departures.clear()
            self.deferred_departure = None
            return pending
        return None


def seen_to_die(report: CombatReport) -> set[str]:
    return {event["actor"] for event in report.records() if event.get("type") == "died" and event.get("actor")}


@dataclass
class Adventurer:
    retrieval_depth: int
    objective: str
    depth: int = 1
    maps: dict[int, FloorMap] = field(default_factory=dict)
    last_exploration_origin: str | None = None
    opened_exploration_door: str | None = None
    corridor_stand: tuple[str, int] | None = None
    last_shot_tick: int | None = None
    search_history: SearchHistory = field(default_factory=SearchHistory)
    arrow_recovery: ArrowRecovery = field(default_factory=ArrowRecovery, kw_only=True)
    travel_times: FloorTravelTimes = field(default_factory=FloorTravelTimes)
    meals: MealHistory = field(default_factory=MealHistory)
    # Searching spare rooms for food used more than it found, so leave it to studies.
    scouts_for_food: bool = False
    food_scouts: FoodScoutHistory = field(default_factory=FoodScoutHistory)
    crossings: StairCrossings = field(default_factory=StairCrossings)
    last_guarded_landing: tuple[str, str] | None = None
    unsafe_stairs: dict[tuple[str, Direction], int] = field(default_factory=dict)

    last_unseen_attack: tuple[str, int] | None = None
    # Blows landed on each body that was struck without being seen.
    unseen_hits: Counter[str] = field(default_factory=Counter)
    walk_goal: str | None = None
    # Search sites that the player could not reach, and the steps taken toward sites since its last search.
    barred_search_sites: dict[str, int] = field(default_factory=dict)
    steps_since_search: int = 0
    # How often a creature has turned the player back from each search site.
    search_retreats: Counter[str] = field(default_factory=Counter)
    previous_health: int | None = None
    opponents: OpponentHistory = field(default_factory=OpponentHistory)
    defer_potion_sampling: bool = field(default=False, kw_only=True)
    potion_trials: PotionTrials = field(default_factory=PotionTrials)
    scroll_trials: ScrollTrials = field(default_factory=ScrollTrials)
    wand_trials: WandTrials = field(default_factory=WandTrials)
    supplies_guarded_until: dict[str, int] = field(default_factory=dict)
    food_guards: dict[str, set[str]] = field(default_factory=dict)
    fetching_food: bool = False
    broken_food_trips: Counter[int] = field(default_factory=Counter)
    attempted_cancellation: set[str] = field(default_factory=set)
    attempted_slow: set[str] = field(default_factory=set)
    polymorph: PolymorphHistory = field(default_factory=PolymorphHistory)
    foe_clocks: FoeClocks = field(default_factory=FoeClocks)
    approaching: set[str] = field(default_factory=set)
    last_outrun_stair: tuple[int, str] | None = None
    attack_ticks: int = 72
    step_ticks: int = 100
    timed_action: tuple[str, int] | None = None
    paces: dict[str, int] = field(default_factory=dict)
    steps_since_attack: int = 0
    outrun_steps: int = 0
    recovering_on_the_run: bool = False
    circling_ground_sought: bool = False
    last_recovery_run: int | None = None
    unseen_flights: int = 0
    last_footwork: int = 0
    # Size of the current floor's map and the tick at which it last grew.
    map_grew_at: tuple[tuple[int, int], int] = ((0, 0), 0)
    supplies_paused_until: int = 0
    recent_steps: deque[str] = field(default_factory=lambda: deque(maxlen=12))
    confusion_read: tuple[Item, Result] | None = None
    attempted_room_light: set[int] = field(default_factory=set)
    previous_losses: RestorableLosses | None = None
    danger_until: dict[str, int] = field(default_factory=dict)
    warning_sources: dict[str, set[str | None]] = field(default_factory=dict, kw_only=True)
    hostile_cells_until: dict[str, int] = field(default_factory=dict)
    # Dangerous squares met since the map last grew. Exploring must not turn back to them before it finds new ground.
    dangers_since_growth: set[str] = field(default_factory=set)
    # Squares where a foe has been seen close by since the last search. Walks to search sites avoid them.
    dangers_since_search: set[str] = field(default_factory=set)
    # The site being walked to. Distant foes and small changes in the odds do not replace it.
    search_goal: str | None = None
    # How often exploration has set out across a danger from each square since the map last grew.
    crossings_since_growth: Counter[str] = field(default_factory=Counter)
    crossing_barred_until: int = 0
    # How many separate times each square has earned a warning.
    warnings_earned: Counter[str] = field(default_factory=Counter)
    last_hostile_tick: int | None = None
    recovering_from_pursuit: bool = False
    recovery_landing: str | None = None
    retreat_pursuit_until: int = 0
    last_retreat_origin: str | None = None
    recent_retreat_cells: list[str] = field(default_factory=list)
    current_retreat_drainers: set[str] = field(default_factory=set)
    avoided_drainers: Counter[str] = field(default_factory=Counter)
    training_checked_at: int | None = None
    growth_locked: bool = False
    fall_sites: set[str] = field(default_factory=set)
    last_step_destination: str | None = None
    return_stair: tuple[int, str] | None = None
    floor_plans: dict[int, FloorPlan] = field(default_factory=dict)
    pending_melee_upgrade: bool = False
    recent_descent: tuple[int, str, int] | None = None
    stair_bounces: Counter[tuple[int, str]] = field(default_factory=Counter)
    # Dropped scare-monster scrolls on each floor, with the tick each one fell.
    scare_wards: dict[int, dict[str, int]] = field(default_factory=dict)

    @property
    def hazard_sites(self) -> Set[str]:
        """Squares to walk around: hidden holes already fallen through, and maces that are probably xerocs."""
        if self.depth not in XEROC_FLOORS or self.depth not in self.maps:
            return self.fall_sites
        return self.fall_sites | self.maps[self.depth].cells_with_item(lambda item: item.name == "mace")

    @property
    def pending_stair(self) -> PendingStair | None:
        return self.crossings.pending

    def ready_to_train(self, turn: Turn, *, stalled: bool) -> bool:
        if self.growth_locked or turn.hit_dice is None or turn.hit_dice == self.training_checked_at:
            return False
        if stalled or not turn.can_act or turn.can_resume or turn.needs_identification:
            return False
        return not turn.falling and not turn.hostiles and self.pending_stair is None

    def train(self, turn: Turn, training: Training) -> tuple[dict, Result] | None:
        """Try one safe purchase, then let the next observation show the new build."""
        build = training.overview()
        if build.locked or not build.unspent:
            self.growth_locked = build.locked
            self.training_checked_at = turn.hit_dice
            return None
        if purchase := purchase_training(training, build.starting_skills):
            return purchase
        self.training_checked_at = turn.hit_dice
        return None

    def holding_corridor(self, cell: Cell, tick: int) -> bool:
        if self.corridor_stand is None:
            return False
        entrance, deadline = self.corridor_stand
        return cell.key == entrance and tick < deadline

    def observe(self, turn: Turn, combat: CombatReport | None = None) -> None:
        here = turn.cell
        if self.return_stair and (turn.falling or (here and here.key == self.return_stair[1])):
            self.return_stair = None
        if self.last_step_destination and turn.falling:
            self.fall_sites.add(self.last_step_destination)
        if here and turn.can_act and not self.holding_corridor(here, turn.tick):
            self.corridor_stand = None
        self.search_history.observe(turn)
        self.potion_trials.observe(turn)
        self.scroll_trials.observe(turn)
        self.expire_danger_warnings(turn.tick)
        guarded = guarded_supply_cells(turn)
        self.warn_of(self.supplies_guarded_until, guarded, turn.tick)
        self.blame(guarded, {foe.target for foe in turn.hostiles})
        if self.travel_times.entered_at is None:
            self.travel_times.entered_at = turn.tick
        self.meals.observe(turn)
        report = turn.recent_combat if combat is None else combat
        self.observe_food_guards(turn, report)
        self.arrow_recovery.observe(turn, report)
        self.forget_dead_dangers(report)
        self.wand_trials.observe(turn, report.outgoing)
        self.opponents.observe_player(turn)
        self.observe_footwork(turn, report)
        self.observe_combat(turn, report)
        self.observe_stair(turn)
        if self.pending_stair:
            return
        self.observe_level(turn)
        self.food_scouts.observe(self.depth, turn)
        if self.depth not in self.maps:
            self.maps[self.depth] = FloorMap()
        self.maps[self.depth].observe(turn)
        size = self.depth, len(self.maps[self.depth].cells)
        if size[0] != self.map_grew_at[0][0] or size > self.map_grew_at[0]:
            if size[0] != self.map_grew_at[0][0]:
                self.dangers_since_search.clear()
            self.map_grew_at = size, turn.tick
            self.search_goal = None
            self.dangers_since_growth.clear()
            self.crossings_since_growth.clear()
            self.crossing_barred_until = 0
        self.dangers_since_growth.update(self.danger_until, self.hostile_cells_until)
        self.dangers_since_search.update(cell.key for foe in turn.hostiles if turn.distance_to(foe) < DISTANT_FOE
                                         for cell in turn.cells_of(foe))
        self.observe_floor_plan(turn)
        if here and here.lit:
            self.attempted_room_light.discard(self.depth)

    def observe_footwork(self, turn: Turn, report: CombatReport) -> None:
        """Learn the player's own pace and when each visible foe could next strike."""
        if self.timed_action is not None and turn.can_act and not turn.can_resume:
            kind, started = self.timed_action
            elapsed = turn.tick - started
            # An interruption can end an action early, so believe a new pace only once it repeats.
            if self.paces.get(kind) == elapsed:
                if kind == "attack" and 25 <= elapsed <= 110:
                    self.attack_ticks = elapsed
                elif kind == "step" and 40 <= elapsed <= 210:
                    self.step_ticks = elapsed
            self.paces[kind] = elapsed
        self.timed_action = None
        strikers = {event.caster for event in report.incoming if event.caster is not None}
        before = {target: seen.cell for target, seen in self.foe_clocks.sightings.items()}
        deaths = {event.get("actor") for event in report.records() if event.get("type") == "died"}
        self.foe_clocks.observe(turn, strikers, self.opponents.species_timing, deaths)
        self.approaching = {
            target for target, seen in self.foe_clocks.sightings.items()
            if target in before and before[target] != seen.cell
        }

    def observe_food_guards(self, turn: Turn, combat: CombatReport) -> None:
        """Remember which living hostiles guard a food pile until killed or seen clear."""
        if turn.hostiles:
            if self.fetching_food:
                self.broken_food_trips[self.depth] += 1
            self.fetching_food = False
            for ground in turn.ground_items:
                if ground.cell is None or ground.item.category != "food":
                    continue
                x, y, z = ground.offset
                guards = {
                    foe.target for foe in turn.hostiles
                    if any(abs(x - gx) <= 1 and abs(y - gy) <= 1 and abs(z - gz) <= 1 for gx, gy, gz in foe.cells)
                }
                if guards:
                    self.food_guards[ground.cell.key] = guards
        if not self.food_guards:
            return
        deaths = {event.get("actor") for event in combat.records() if event.get("type") == "died"}
        if deaths:
            for key, guards in list(self.food_guards.items()):
                guards.difference_update(deaths)
                if not guards:
                    del self.food_guards[key]
        if not turn.hostiles:
            visible = {cell.key for cell in turn.visible_cells}
            for key in list(self.food_guards):
                if key in visible:
                    del self.food_guards[key]

    def drawn_here(self, turn: Turn, kind: ChartKind) -> bool:
        """Whether the available chart shows this floor. A chart stays available after the player moves on."""
        drawn, arrived = turn.chart_acquired_at(kind), self.travel_times.entered_at
        return drawn is not None and arrived is not None and drawn >= arrived

    def observe_floor_plan(self, turn: Turn) -> None:
        """Lay a magic mapping chart over the remembered floor, and mark the hidden doors it shows."""
        if turn.cell is None:
            return
        if self.depth not in self.floor_plans:
            if not self.drawn_here(turn, ChartKind.MAPPING):
                return
            try:
                chart = turn.chart(ChartKind.MAPPING)
            except RuntimeError:
                return
            if chart is None:
                return
            self.floor_plans[self.depth] = FloorPlan(chart)
        plan, memory = self.floor_plans[self.depth], self.maps[self.depth]
        plan.place(turn.cell.key, memory)
        self.search_history.charted_entrances.update(plan.secret_doors(memory))

    def charted_distances(self, turn: Turn, memory: FloorMap, cells: Iterable[str]) -> dict[str, int]:
        """Steps from these cells to stairs that a magic mapping chart shows and the player has yet to see."""
        returning = self.carrying_objective(turn)
        plan = self.floor_plans.get(self.depth)
        if plan is None or memory.stairs(Direction.UP if returning else Direction.DOWN):
            return {}
        return plan.distances(cells, memory, returning=returning)

    def map_scroll(self, turn: Turn) -> tuple[UseItem, str] | None:
        """Read a known magic mapping scroll on a floor that has no chart yet."""
        if self.depth in self.floor_plans or ChartKind.MAPPING not in turn.supported_charts:
            return None
        scroll = offered_item_use(turn, "item.scroll.magic-mapping", ItemUse.READ)
        return (scroll, "map_floor") if scroll else None

    def short_of_food(self, turn: Turn) -> bool:
        """Too little left, eaten and carried, to spend on exploring past a known staircase."""
        if turn.nutrition is None:
            return False
        packed = estimate_carried_food(edible_items(turn), self.meals.gains)
        meals = 1000 if packed.has_unmeasured_meals else 0
        return turn.nutrition.reserve + packed.known_reserve + meals < EXPLORATION_RESERVE

    def observe_level(self, turn: Turn) -> None:
        """A trapdoor or a restored session can bypass witnessed stair crossings."""
        label = re.fullmatch(r"Dungeon Level ([1-9][0-9]*)", turn.level_name or "")
        if label is None:
            return
        depth = int(label[1])
        if depth != self.depth:
            self.food_scouts.finish(self.depth)
            self.depth = depth
            self.travel_times.entered_at = turn.tick
            self.recovering_from_pursuit = False
            self.recovery_landing = None
            self.retreat_pursuit_until = 0

    def saw_hostile_recently(self, tick: int) -> bool:
        return self.last_hostile_tick is not None and tick < self.last_hostile_tick + RECENT_DANGER_TICKS

    def warn_of(self, warnings: dict[str, int], squares: Iterable[str], tick: int) -> None:
        """Warn of squares for longer each time, so that a foe that never moves cannot draw the player back forever."""
        for key in squares:
            if key not in warnings:
                self.warnings_earned[key] += 1
            doublings = min(self.warnings_earned[key] - 1, MAX_WARNING_DOUBLINGS)
            warnings[key] = tick + RECENT_DANGER_TICKS * 2 ** doublings

    def expire_danger_warnings(self, tick: int) -> None:
        for warnings in (self.danger_until, self.hostile_cells_until, self.supplies_guarded_until, self.unsafe_stairs):
            if warnings:
                expired = [key for key, deadline in warnings.items() if deadline <= tick]
                for key in expired:
                    del warnings[key]
        for key in self.warning_sources.keys() - self.danger_until.keys() - self.hostile_cells_until.keys() - (
                self.supplies_guarded_until.keys()):
            del self.warning_sources[key]

    def blame(self, squares: Iterable[str], sources: Set[str | None]) -> None:
        """Remember which foes a warning is about. None stands for a danger that no death can lift."""
        for key in squares:
            self.warning_sources.setdefault(key, set()).update(sources)

    def forget_dead_dangers(self, report: CombatReport) -> None:
        """Lift each warning once every foe behind it has been seen to die, so that the player need not wait it out."""
        dead = seen_to_die(report)
        if not dead:
            return
        for key, sources in list(self.warning_sources.items()):
            if sources & dead:
                sources -= dead
                if not sources:
                    del self.warning_sources[key]
                    for warnings in (self.danger_until, self.hostile_cells_until, self.supplies_guarded_until):
                        warnings.pop(key, None)
                    self.warnings_earned.pop(key, None)
                    self.dangers_since_growth.discard(key)

    def observe_combat(self, turn: Turn, report: CombatReport) -> None:
        here = turn.cell
        health = turn.health
        if health and recovery_deficit(health) == 0:
            self.recovering_from_pursuit = False
            self.recovery_landing = None
            self.retreat_pursuit_until = 0
        loss = self.previous_health - health.current if health and self.previous_health is not None else 0
        self.previous_health = health.current if health else None
        losses = turn.restorable_losses
        previous = self.previous_losses
        self.previous_losses = losses
        lasting_injury = losses is not None and previous is not None and losses.increased_since(previous)
        outgoing = report.outgoing
        self.polymorph.observe(outgoing)
        for event in outgoing:
            if event.target in self.unseen_hits and event.outcome is AbilityOutcome.APPLIED:
                self.unseen_hits[event.target] += 1
        if self.confusion_read is not None:
            scroll, receipt = self.confusion_read
            interrupted = turn.outcome_of(receipt) in (ActivityPhase.FAILED, ActivityPhase.CANCELLED)
            hit = any(event.outcome is AbilityOutcome.APPLIED and event.strike is not None
                      and event.ability in {"basic_melee", "rogue.throw", "rogue.launch"}
                      and event.target != turn.self_target for event in outgoing)
            if hit or (interrupted and not stack_was_reduced(turn, scroll)):
                self.confusion_read = None
        attributable_loss = 0 if includes_self_damage(outgoing, turn.self_target) else loss
        incoming = report.incoming
        self.opponents.record_injury(turn.hostiles, incoming, attributable_loss, lasting_injury=lasting_injury)
        injury_from_incoming = attributable_loss > 0 or lasting_injury
        if here:
            unseen_attack = witnessed_unseen_attack(incoming, turn.hostiles, injured=injury_from_incoming)
            if unseen_attack:
                if self.last_unseen_attack is None or turn.tick >= self.last_unseen_attack[1] + 400:
                    self.unseen_flights += 1
                self.last_unseen_attack = here.key, turn.tick
            if turn.hostiles or unseen_attack or (injury_from_incoming and incoming):
                attackers = {foe.target for foe in turn.hostiles} | {event.caster for event in incoming}
                attackers -= seen_to_die(report)
                if unseen_attack or attackers:
                    self.danger_until[here.key] = turn.tick + RECENT_DANGER_TICKS
                    self.blame({here.key}, {None} if unseen_attack else attackers)
        if turn.hostiles:
            self.last_hostile_tick = turn.tick
            for foe in turn.hostiles:
                squares = {cell.key for cell in turn.cells_of(foe)}
                self.warn_of(self.hostile_cells_until, squares, turn.tick)
                self.blame(squares, {foe.target})
        if not turn.hostiles:
            self.scroll_trials.tried_in_encounter = False
            if self.last_unseen_attack is None or turn.tick >= self.last_unseen_attack[1] + 400:
                self.last_retreat_origin = None
                self.recent_retreat_cells.clear()
            if self.current_retreat_drainers:
                for target in self.current_retreat_drainers:
                    self.avoided_drainers[target] += 1
                self.current_retreat_drainers.clear()

    def observe_stair(self, turn: Turn) -> None:
        if arrival := self.crossings.observe(turn):
            self.record_stair_arrival(turn, arrival)

    def record_stair_arrival(self, turn: Turn, pending: PendingStair) -> None:
        attempt = pending.attempt
        landing = attempt.landing or turn.cell.key
        self.foe_clocks.left_floor()
        self.walk_goal = None
        self.steps_since_attack = 0
        self.outrun_steps = 0
        self.recovering_on_the_run, self.last_recovery_run = False, None
        self.unseen_flights = 0
        self.recent_steps.clear()
        # Climbing straight back is sound after an ordinary descent, but not back to the foes just escaped.
        self.last_outrun_stair = (
            (self.depth + (1 if attempt.direction is Direction.DOWN else -1), landing) if pending.pursuers else None
        )
        self.retreat_pursuit_until = 0
        if self.last_unseen_attack and turn.cell and self.last_unseen_attack[0] != turn.cell.key:
            self.last_unseen_attack = None
        if pending.pursuers:
            if attempt.direction is Direction.UP and len(pending.pursuers) == 1:
                self.last_guarded_landing = attempt.origin, pending.pursuers[0]
            reverse = Direction.UP if attempt.direction is Direction.DOWN else Direction.DOWN
            self.unsafe_stairs[landing, reverse] = self.danger_until.get(
                attempt.origin, turn.tick)
        self.food_scouts.finish(self.depth)
        if attempt.direction is Direction.DOWN:
            self.travel_times.record_descent(self.depth, self.maps[self.depth], attempt, turn.tick)
            self.depth += 1
            self.recent_descent = (self.depth, landing, turn.tick)
        else:
            self.depth -= 1
            self.recent_descent = None
            health = turn.health
            self.recovering_from_pursuit = bool(
                health
                and recovery_deficit(health) > 0
                and not self.carrying_objective(turn)
            )
        self.recovery_landing = (
            landing if attempt.direction is Direction.UP and self.recovering_from_pursuit else None
        )
        self.travel_times.entered_at = turn.tick

    def step_refused(self, turn: Turn, action: Move) -> None:
        """Avoid the square behind a refused step for a while. An unseen body is probably in the way."""
        if (target := turn.cell_at(action.direction.offset)) is not None:
            self.danger_until[target.key] = turn.tick + REFUSED_STEP_TICKS
            self.blame({target.key}, {None})

    def admitted(self, turn: Turn, action: Action, receipt: Result | None = None,
                 *, reason: str | None = None) -> None:
        """Record the policy decision and the admitted action, which can both change memory."""
        self.arrow_recovery.admitted(reason)
        self.fetching_food = reason == "forage"
        if reason in (MemoryReason.STEP_CLEAR, MemoryReason.AWAIT_APPROACH):
            self.steps_since_attack += 1
            self.last_footwork = turn.tick
        elif reason == "melee" or turn.tick - self.last_footwork > FOOTWORK_MEMORY_TICKS:
            self.steps_since_attack = 0
        if reason == MemoryReason.OUTRUN:
            self.outrun_steps += 1
        elif reason == "melee":
            self.outrun_steps = 0
        if isinstance(action, Move) and turn.cell is not None:
            self.recent_steps.append(turn.cell.key)
        self.timed_action = None
        if isinstance(action, UseAbility) and action.ability.reach == "melee":
            self.timed_action = "attack", turn.tick
            self.foe_clocks.attack_admitted(turn.tick, self.attack_ticks, self.opponents.species_timing)
        elif isinstance(action, Move) and action.direction in (
                Direction.NORTH, Direction.SOUTH, Direction.EAST, Direction.WEST):
            self.timed_action = "step", turn.tick
        self.opened_exploration_door = (
            action.door.target if reason == MemoryReason.EXPLORE and isinstance(action, OpenDoor) else None
        )
        match reason:
            case MemoryReason.SCOUT_FOR_FOOD:
                self.food_scouts.start_if_new(self.depth, turn)
            case MemoryReason.SEEK_STAIRS:
                self.food_scouts.finish(self.depth)
            case MemoryReason.CANCEL_STALLED_SCROLL:
                self.scroll_trials.interrupted(turn)
            case MemoryReason.CANCEL_STALLED_STAIR:
                self.crossings.record_cancellation()

        if reason == "change_weapon":
            slot = primary_weapon_slot(turn)
            if slot is not None and slot.occupant is not None and slot.occupant.identity != "item.weapon.shortbow":
                # A weapon stowed to free the hand for the bow leaves no better one waiting. Drawing it again when
                # the foe slips out of view would start the swap over at the next glimpse.
                self.pending_melee_upgrade = ready_weapon(turn, bow=False) is not None
        elif reason in {"equip_melee", "equip_bow"}:
            self.pending_melee_upgrade = False

        if not isinstance(action, (ActivityChoice, Identify)):
            self.crossings.deferred_departure = None

        if not isinstance(action, Move):
            self.last_step_destination = None
        match action:
            case Pickup() if action.item.category == "food":
                self.food_scouts.before_food_pickup(self.depth, turn)
            case Drop() if reason == MemoryReason.WARD_SCARE_MONSTER and turn.cell:
                self.scare_wards.setdefault(self.depth, {})[turn.cell.key] = turn.tick
            case Zap():
                self.remember_zap(turn, action, receipt, reason)
            case Move():
                self.remember_move(turn, action, receipt, reason)
            case UseItem():
                self.remember_item_use(turn, action, receipt, reason)
            case UseAbility() if action.ability.identity == "rogue.search" and turn.cell:
                self.search_history.admit(turn, turn.cell, receipt, self.maps.get(self.depth))
                self.dangers_since_search.clear()
                self.search_goal = None
            case Shot():
                self.last_shot_tick = turn.tick

    def remember_item_use(self, turn: Turn, action: UseItem, receipt: Result | None, reason: str | None) -> None:
        item = action.item
        # An unidentified read can arm the same single charge as a known scroll.
        if (action.use is ItemUse.READ and receipt is not None and self.confusion_read is None
                and item.identity in (None, "item.scroll.monster-confusion")):
            self.confusion_read = item, receipt
        if action.use is ItemUse.DRINK and item.identity is None:
            self.potion_trials.admitted(turn, item, receipt)
        elif action.use is ItemUse.READ and item.identity is None:
            trial = reason in {MemoryReason.TEST_UNKNOWN_MAGIC, MemoryReason.STUDY_SCROLL_AT_EXIT}
            self.scroll_trials.admitted(turn, self.depth, item, receipt if trial else None)
        elif action.use is ItemUse.EAT:
            self.meals.admitted(turn, item, receipt)

    def remember_move(self, turn: Turn, action: Move, receipt: Result | None, reason: str | None) -> None:
        if turn.cell is None:
            return
        if action.direction.offset[2] == 0:
            dest = turn.cell_at(action.direction.offset)
            self.last_step_destination = dest.key if dest else None
        else:
            self.last_step_destination = None
            if reason == MemoryReason.RETREAT_UPSTAIRS and self.recent_descent is not None:
                d_depth, d_key, d_tick = self.recent_descent
                if d_depth == self.depth and d_key == turn.cell.key and turn.tick - d_tick <= 2500:
                    self.stair_bounces[(self.depth, turn.cell.key)] += 1
        self.last_exploration_origin = turn.cell.key if reason == MemoryReason.EXPLORE else None
        self.corridor_stand = None
        if reason == MemoryReason.TAKE_CORRIDOR and (entrance := turn.cell_at(action.direction.offset)):
            # Allow pursuers to reach the choke even when the doorway breaks sight.
            self.corridor_stand = entrance.key, turn.tick + 600
        if reason in {MemoryReason.RETREAT_TO_STAIRS, MemoryReason.RETREAT_UPSTAIRS} and turn.hostiles:
            for foe in turn.hostiles:
                self.current_retreat_drainers.add(foe.target)
        is_retreat = reason in {
            MemoryReason.RETREAT_TO_STAIRS, MemoryReason.RETREAT, MemoryReason.BREAK_CONTACT, "evade_unseen_attack",
        }
        self.last_retreat_origin = turn.cell.key if is_retreat else None
        if is_retreat and action.direction not in (Direction.UP, Direction.DOWN):
            self.recent_retreat_cells.append(turn.cell.key)
            del self.recent_retreat_cells[:-4]
        else:
            self.recent_retreat_cells.clear()
        if (reason in {MemoryReason.RETREAT_TO_STAIRS, MemoryReason.RETREAT, MemoryReason.BREAK_CONTACT}
                and turn.hostiles and turn.health is not None and recovery_deficit(turn.health) > 0):
            self.retreat_pursuit_until = max(self.retreat_pursuit_until, turn.tick + 400)
        if (reason in {MemoryReason.RETREAT_TO_STAIRS, MemoryReason.RETREAT, MemoryReason.BREAK_CONTACT}
                and below_half_health(turn.health)):
            self.recovering_from_pursuit = True
        if action.direction in (Direction.UP, Direction.DOWN):
            pursuers = ()
            if reason in {MemoryReason.RETREAT_UPSTAIRS, MemoryReason.RETREAT_DOWNSTAIRS}:
                pursuers = tuple(foe.target for foe in turn.hostiles)
            self.crossings.pending = PendingStair(turn.stair_attempt(action, receipt), pursuers)

    def remember_zap(self, turn: Turn, action: Zap, receipt: Result | None, reason: str | None) -> None:
        self.wand_trials.admitted(
            action.device,
            experiment=reason == MemoryReason.TEST_UNKNOWN_DEVICE,
            receipt=receipt,
            tick=turn.tick,
        )
        if reason == MemoryReason.LIGHT_ROOM:
            self.attempted_room_light.add(self.depth)
        elif isinstance(action.target, Cell):
            targets = (foe.target for foe in turn.hostiles if action.target in turn.cells_of(foe))
            if reason == MemoryReason.CANCEL_DRAINER:
                self.attempted_cancellation.update(targets)
            elif reason == MemoryReason.SLOW_APPROACH:
                self.attempted_slow.update(targets)
            elif reason == MemoryReason.POLYMORPH_THREAT:
                self.polymorph.admitted(targets)

    def carrying_objective(self, turn: Turn) -> bool:
        return any(item.identity == self.objective for item in turn.inventory)

    def objective_stair_direction(self, *, returning: bool) -> Direction | None:
        """Ascend with the objective, or descend until the retrieval floor is reached."""
        if returning:
            return Direction.UP
        if self.depth < self.retrieval_depth:
            return Direction.DOWN
        return None

    @staticmethod
    def trapped(turn: Turn) -> bool:
        return turn.has_condition("rogue.bear_trap")

    def restrained(self, turn: Turn) -> bool:
        """A bear trap or a creature's hold prevents an ordinary retreat step."""
        return self.trapped(turn) or bool(turn.holds)

    def can_use_stairs(self, turn: Turn) -> bool:
        return not (self.restrained(turn) or turn.has_condition("rogue.levitation"))

    @staticmethod
    def respond_to_bear_trap(turn: Turn) -> tuple[Action, str]:
        """Choose how to spend a turn while pinned by an active bear trap."""
        if not turn.holds:
            for condition in turn.conditions:
                if condition.identity == "rogue.bear_trap" and condition.active and condition.remaining_ticks is None:
                    # Any direction attempts escape in place, even on an isolated tile.
                    return Move(Direction.NORTH), "escape_bear_trap"
        return Wait(), "wait_for_restraint"

    def on_scare_ward(self, turn: Turn) -> bool:
        """Whether the player stands on a scare-monster scroll they dropped that still works."""
        if turn.cell is None:
            return False
        dropped = self.scare_wards.get(self.depth, {}).get(turn.cell.key)
        return (dropped is not None and turn.tick - dropped < SCARE_WARD_TICKS
                and not turn.has_condition("rogue.levitation")
                and any(ground.item.identity == SCARE_SCROLL and ground.cell is not None
                        and ground.cell.key == turn.cell.key for ground in turn.ground_items))

    def shelter_on_ward(self, turn: Turn) -> tuple[Action, str] | None:
        """Drop a scare-monster scroll underfoot in a dangerous fight, then fight and rest on it.

        No melee attack reaches the player there. A dragon's breath still does.
        """
        if turn.cell is None or not turn.hostiles or any(foe.name.casefold() == "dragon" for foe in turn.hostiles):
            return None
        if self.on_scare_ward(turn):
            if any(map(turn.in_contact, turn.hostiles)):
                if weapon := ready_weapon(turn, bow=False):
                    return weapon
                if attack := self.melee_attack(turn, make_space=False):
                    return attack, "melee"
            hurt = turn.health is not None and turn.health.current < turn.health.maximum
            return (Wait(), "hold_ward") if hurt else None
        close = [foe for foe in turn.hostiles if turn.distance_to(foe) <= 2]
        scroll = next((item for item in turn.inventory if item.identity == SCARE_SCROLL), None)
        if scroll is None or turn.health is None or turn.has_condition("rogue.levitation"):
            return None
        pressed = below_half_health(turn.health) or self.opponents.melee_exposure(turn).threatens(
            turn.health, rounds=2)
        dangerous = any(self.opponents.is_heavy_threat(foe)
                        or 2 * self.opponents.damage_estimate(foe) >= turn.health.current for foe in close)
        return (Drop(scroll, quantity=1), MemoryReason.WARD_SCARE_MONSTER) if pressed and dangerous else None

    def under_unseen_attack(self, turn: Turn) -> bool:
        if turn.hostiles or self.last_unseen_attack is None:
            return False
        _, attack_tick = self.last_unseen_attack
        return attack_tick <= turn.tick < attack_tick + 250

    def survival_consumable(self, turn: Turn, exposure: MeleeExposure) -> tuple[Action, str] | None:
        """Heal first, then ward/teleport/hold under lethal pressure or eat under urgent hunger."""
        health = turn.health
        if potion := exposure.healing_potion(turn):
            return UseItem(potion, ItemUse.DRINK), "heal"

        if exposure.threatens(health, rounds=1):
            if teleport := offered_item_use(turn, "item.scroll.teleportation", ItemUse.READ):
                return teleport, "escape_pursuit"
            if any(turn.distance_to(foe) <= 2 for foe in turn.hostiles):
                if hold := offered_item_use(turn, "item.scroll.hold-monster", ItemUse.READ):
                    return hold, "hold_threat"
        elif self.under_unseen_attack(turn) and health is not None and (
            below_half_health(health) or health.current <= 20
        ):
            if potion := choose_healing_potion(turn, two_hit_threat=health.current <= 24):
                return UseItem(potion, ItemUse.DRINK), "heal"
            if self.restrained(turn) or health.current <= 16:
                if teleport := offered_item_use(turn, "item.scroll.teleportation", ItemUse.READ):
                    return teleport, "escape_pursuit"
                if hold := offered_item_use(turn, "item.scroll.hold-monster", ItemUse.READ):
                    return hold, "hold_threat"
                if self.restrained(turn) and health.current <= 20:
                    if not self.scroll_trials.tried_in_encounter and (trial := self.scroll_trial(turn)):
                        return trial
                    if trial := self.sample_unknown_potion(turn):
                        return trial
        elif turn.hostiles and turn.hunger in URGENT_HUNGER:
            if meal := choose_meal(turn, self.meals.gains):
                return UseItem(meal, ItemUse.EAT), "eat"
        return None

    def continue_retreat_to_stairs(self, turn: Turn) -> tuple[Action, str] | None:
        """Finish reaching safe stairs when a pursuer briefly drops out of sight during a retreat."""
        if (turn.hostiles or turn.tick >= self.retreat_pursuit_until or self.depth <= 1
                or self.carrying_objective(turn) or not self.can_use_stairs(turn)):
            return None
        health = turn.health
        if health is None or recovery_deficit(health) == 0 or self.depth not in self.maps:
            return None
        exits = self.safe_stairs(turn, Direction.UP)
        onward = self.safe_stairs(turn, Direction.DOWN) if self.depth < self.retrieval_depth else set()
        if turn.cell and turn.cell.key in exits:
            return Move(Direction.UP), MemoryReason.RETREAT_UPSTAIRS
        if turn.cell and turn.cell.key in onward:
            return Move(Direction.DOWN), MemoryReason.RETREAT_DOWNSTAIRS
        all_exits = exits | onward
        if not all_exits:
            return None
        avoid = self.hostile_cells_until.keys() | self.hazard_sites
        step = stair_retreat_step(turn, self.maps[self.depth], all_exits, self.last_retreat_origin, avoid=avoid)
        if step is None:
            return None
        return step, MemoryReason.RETREAT_TO_STAIRS

    def engagement(self, turn: Turn) -> Engagement | None:
        """Describe the nearby fight for the footwork planner, or None when it cannot predict one."""
        memory = self.maps.get(self.depth)
        if memory is None or turn.health is None or turn.cell is None or self.restrained(turn):
            return None
        if any(turn.has_condition(name) for name in UNSTEADY_CONDITIONS):
            return None
        engaged = [foe for foe in turn.hostiles
                   if turn.in_contact(foe) or (foe.target in self.approaching and turn.distance_to(foe) <= 3)]
        engaged.sort(key=turn.distance_to)
        located = [(foe, ground_square(turn, foe)) for foe in engaged]
        located += [(seen.foe, seen.cell) for seen in self.foe_clocks.unseen_pursuers(turn.tick)]
        if not located:
            return None
        hit_chance = HIT_CHANCE_SHALLOW if self.depth < 8 else HIT_CHANCE_DEEP
        squares, opponents = [], []
        attacks = []
        for foe, square in located[:4]:
            if square == turn.cell.key:
                # A flyer straight overhead strikes from there, as it would from any square beside the player.
                taken = {key for _, key in located} | {key for key, _ in squares}
                square = min((key for key in memory.passages(turn.cell.key) if key not in taken), default=None)
            if square is None:
                return None
            attacks.append(self.opponents.attacks_to_kill(foe, hit_chance, depth=self.depth))
            squares.append((square, self.foe_clocks.ready_in(foe, turn.tick)))
            opponents.append(Opponent(
                self.opponents.species_timing(foe),
                self.opponents.expected_harm(foe, depth=self.depth),
                mobile=not self.foe_clocks.is_rooted(foe, turn.tick),
                tie_risk=self.foe_clocks.tie_risk(foe),
            ))
        # Foes fall nearest first and each stops striking then, so later attacks meet only part of the harm.
        harms = [opponent.harm for opponent in opponents]
        attacks_needed = sum(count * sum(harms[index:]) for index, count in enumerate(attacks)) / (sum(harms) or 1)
        pacing = {key for key, visits in Counter(self.recent_steps).items() if visits >= PACING_VISITS}
        planner = FootworkPlanner(memory, step_ticks=self.step_ticks, attack_ticks=self.attack_ticks,
                                  rest_ticks=turn.recovery.period_ticks if turn.recovery else 900,
                                  avoid=self.hazard_sites | pacing)
        return Engagement(planner, tuple(squares), tuple(opponents), attacks_needed)

    def is_pinned(self, turn: Turn) -> bool:
        """Do foes on two sides leave neither a way past them nor a fight that Health can pay for?"""
        if sum(map(turn.in_contact, turn.hostiles)) < 2 or (fight := self.engagement(turn)) is None:
            return False
        if self.plan_footwork(turn) is not None or self.outrun(turn) is not None:
            return False
        plan = fight.planner.cheapest_exchange(turn.cell.key, fight.squares, fight.opponents)
        return plan is not None and fight.attacks_needed * plan.harm / plan.attacks >= turn.health.current

    def plan_footwork(self, turn: Turn) -> Footwork | None:
        """Plan an exchange of blows and steps when the predicted cost of winning is affordable."""
        fight = self.engagement(turn)
        if fight is None or len(fight.squares) > 3:
            return None
        health = turn.health.current
        # Real damage swings well above its average, which matters more as Health runs low.
        caution = 1 + 2 * sum(opponent.harm for opponent in fight.opponents) / health
        # A slightly better chance can always lie one step further on. Stop looking for it after a few steps.
        # A foe that never follows gains nothing from the space, so trade blows with it.
        rooted = not any(opponent.mobile for opponent in fight.opponents)
        settle = rooted or self.steps_since_attack >= MAX_STEPS_BETWEEN_ATTACKS
        if settle and not any(map(turn.in_contact, turn.hostiles)):
            return None
        plan = fight.planner.cheapest_exchange(turn.cell.key, fight.squares, fight.opponents, caution=caution,
                                               attack_first=settle)
        if plan is None:
            return None
        rate = plan.harm / plan.attacks
        share = 0.25 if self.carrying_objective(turn) else ROOTED_FIGHT_SHARE if rooted else 0.5
        # Footwork can break off at any step, so a slow enough loss of Health is also acceptable.
        sustainable = 20 * rate <= health and not self.carrying_objective(turn)
        # Running on from full Health gains nothing once it has failed to shake the foe.
        if self.outrun_steps > MAX_OUTRUN_STEPS and 10 * turn.health.current >= 9 * turn.health.maximum:
            share = 0.9
        if not sustainable and rate * fight.attacks_needed > share * health:
            return None
        if plan.harm_first > 0 and 3 * plan.harm_first >= health:
            return None
        return plan

    def stand_against_faster_foe(self, turn: Turn) -> tuple[Action, str] | None:
        """Trade blows with a foe that strikes a walking player anyway, unless a way out is close or winning is hopeless."""
        fight = self.engagement(turn)
        if (fight is None or self.carrying_objective(turn) or turn.health is None
                or not any(map(turn.in_contact, turn.hostiles))):
            return None
        here, harm = turn.cell.key, sum(opponent.harm for opponent in fight.opponents)
        if fight.attacks_needed * harm > LAST_STAND_SHARE * turn.health.current:
            return None
        if fight.planner.plan(here, fight.squares, fight.opponents, attack_value=0).harm < harm:
            return None
        # That plan treats the edge of the map as a wall, which on arrival is a few squares away. A follower no
        # faster than the player can be led on past it.
        if (any(foe.target in self.foe_clocks.followers for foe in turn.hostiles)
                and all(opponent.timing.step >= self.step_ticks for opponent in fight.opponents)):
            edge = dict.fromkeys(self.maps[self.depth].frontier - {here}, 0.0)
            run = fight.planner.run_for(here, fight.squares, fight.opponents, edge) if edge else None
            if run and run[1] < harm:
                return None
        if self.can_use_stairs(turn) and self.depth < self.retrieval_depth:
            exits = dict.fromkeys(self.maps[self.depth].stairs(Direction.DOWN), 0.0)
            if exits and (run := fight.planner.run_for(here, fight.squares, fight.opponents, exits)):
                if run[1] <= 0.25 * turn.health.current:
                    return None
        if weapon := ready_weapon(turn, bow=False):
            return weapon
        attack = self.melee_attack(turn, make_space=False)
        return (attack, "melee") if attack else None

    def on_escape_stairs(self, turn: Turn) -> bool:
        """Leaving by the stairs underfoot costs no more than a drink and ends the exchange."""
        return turn.cell is not None and bool(
            (turn.cell.stairs_up and (self.depth > 1 or self.carrying_objective(turn))
             and self.last_outrun_stair != (self.depth, turn.cell.key))
            or (turn.cell.stairs_down and not self.carrying_objective(turn) and self.depth < self.retrieval_depth))

    def leave_by_stairs_underfoot(self, turn: Turn) -> tuple[Action, str] | None:
        """Take an exit already reached rather than fight a drainer, or fight at all while carrying the objective."""
        if not self.on_escape_stairs(turn) or not self.can_use_stairs(turn):
            return None
        returning = self.carrying_objective(turn)
        if not returning and not any(self.opponents.nearby_drainer(turn, foe) for foe in turn.hostiles):
            return None
        if guard := self.fight_stair_guard(turn, [foe for foe in turn.hostiles if turn.in_contact(foe)]):
            return guard
        decision = self.retreat_to_stairs(turn)
        leaving = decision and decision[1] in (MemoryReason.RETREAT_UPSTAIRS, MemoryReason.RETREAT_DOWNSTAIRS)
        return decision if leaving else None

    def outrun(self, turn: Turn, *, desperate: bool = False) -> tuple[Action, str] | None:
        """Keep moving from a fight that costs too much: to stairs, new ground, or around open floor."""
        fight = self.engagement(turn)
        if fight is None or not any(opponent.mobile for opponent in fight.opponents):
            return None
        here, memory = turn.cell.key, self.maps[self.depth]
        returning = self.carrying_objective(turn)
        goals: dict[str, float] = {}
        # Unexplored ground can end in a trap or another monster, so a hurt player circles known ground instead.
        if not returning and not self.recovering_on_the_run:
            goals.update(dict.fromkeys(memory.frontier, 4.0))
        if self.can_use_stairs(turn):
            if self.depth > 1 or returning:
                goals.update(dict.fromkeys(memory.stairs(Direction.UP), 0.0 if returning else 3.0))
            if not returning and self.depth < self.retrieval_depth:
                goals.update(dict.fromkeys(memory.stairs(Direction.DOWN), 0.0))
            if here in goals:
                if turn.cell.stairs_down and not returning and self.depth < self.retrieval_depth:
                    return Move(Direction.DOWN), MemoryReason.RETREAT_DOWNSTAIRS
                if turn.cell.stairs_up:
                    if returning or self.last_outrun_stair != (self.depth, here):
                        return Move(Direction.UP), MemoryReason.RETREAT_UPSTAIRS
                    del goals[here]
        budget = float("inf") if desperate else (0.1 if self.recovering_on_the_run else 0.4) * turn.health.current
        if goals and (run := fight.planner.run_for(here, fight.squares, fight.opponents, goals)):
            route, harm = run
            if harm <= budget and len(route) > 1 and (direction := direction_to(turn, route[1])):
                return Move(direction), MemoryReason.OUTRUN
        plan = fight.planner.plan(here, fight.squares, fight.opponents, attack_value=0)
        if plan.square not in (None, here) and plan.harm <= budget:
            if direction := direction_to(turn, plan.square):
                return Move(direction), MemoryReason.OUTRUN
        return None

    def recover_on_the_run(self, turn: Turn) -> tuple[Action, str] | None:
        """Keep ahead of a foe that cannot strike a walking player until Health has largely come back."""
        health, nutrition, fight = turn.health, turn.nutrition, self.engagement(turn)
        self.recovering_on_the_run = self.circling_ground_sought = False
        running = (self.last_recovery_run is not None
                   and turn.tick - self.last_recovery_run <= RECOVERY_RUN_MEMORY_TICKS)
        if (fight is None or nutrition is None or self.carrying_objective(turn)
                or not any(opponent.mobile for opponent in fight.opponents)):
            return None
        packed = estimate_carried_food(edible_items(turn), self.meals.gains)
        if nutrition.reserve + packed.known_reserve < RECOVERY_RUN_RESERVE:
            return None
        if running:
            if 10 * health.current >= 9 * health.maximum:
                self.last_recovery_run = None
                return None
        else:
            worst = sum(self.opponents.damage_estimate(foe) for foe in turn.hostiles if turn.distance_to(foe) <= 3)
            if health.current > min(health.maximum / 2, 1.5 * worst):
                # Circling that costs nothing is worth starting at half Health, or as soon as one blow could kill.
                if (health.current > max(health.maximum / 2, worst)
                        or self.circle_on_open_ground(turn, fight) is None):
                    return None
        exchange = fight.planner.cheapest_exchange(turn.cell.key, fight.squares, fight.opponents)
        if exchange is not None and fight.attacks_needed * exchange.harm / exchange.attacks <= 0.3 * health.current:
            return None
        if step := self.circle_on_open_ground(turn, fight):
            self.recovering_on_the_run = self.circling_ground_sought = True
            self.last_recovery_run = turn.tick
            return step
        circle = fight.planner.plan(turn.cell.key, fight.squares, fight.opponents, attack_value=0)
        if circle.square in (None, turn.cell.key) or circle.harm > min(2.0, 0.1 * health.current):
            return None
        self.recovering_on_the_run, self.last_recovery_run = True, turn.tick
        return self.outrun(turn)

    def circle_on_open_ground(self, turn: Turn, fight: Engagement) -> tuple[Action, str] | None:
        """Lead foes that can be circled for nothing to known open ground, and walk around it there."""
        planner, here = fight.planner, turn.cell.key
        if not planner.circles_freely(fight.opponents) or not (ground := planner.open_ground()):
            return None
        # Getting into the circle may cost a blow. Once in it, the player is not struck again.
        budget, square = 0.4 * turn.health.current, None
        if any(planner.distances_to(here).get(middle, 99) <= CIRCLING_RADIUS for middle in ground):
            circle = planner.plan(here, fight.squares, fight.opponents, attack_value=0,
                                  within=planner.block_around(ground))
            if circle.harm <= budget and circle.square != here:
                square = circle.square
        elif run := planner.run_for(here, fight.squares, fight.opponents, dict.fromkeys(ground, 0.0)):
            route, harm = run
            if harm <= budget and len(route) > 1:
                square = route[1]
        direction = direction_to(turn, square) if square else None
        return (Move(direction), MemoryReason.OUTRUN) if direction else None

    def footwork(self, turn: Turn) -> tuple[Action, str] | None:
        """Carry out the first action of an affordable melee plan."""
        if run := self.recover_on_the_run(turn):
            return run
        plan = self.plan_footwork(turn)
        if plan is None or turn.cell is None:
            return None
        if plan.square is None:
            if weapon := ready_weapon(turn, bow=False):
                return weapon
            attack = self.melee_attack(turn, make_space=False)
            # An unseen pursuer has to come back into view before it can be attacked.
            return (attack, "melee") if attack else (Wait(), MemoryReason.AWAIT_APPROACH)
        if weapon := self.ready_weapon_before_contact(turn):
            return weapon
        if plan.square == turn.cell.key:
            return Wait(), MemoryReason.AWAIT_APPROACH
        direction = direction_to(turn, plan.square)
        return (Move(direction), MemoryReason.STEP_CLEAR) if direction else None

    def ready_weapon_before_contact(self, turn: Turn) -> tuple[Action, str] | None:
        """Use the time before a closing foe arrives to put a melee weapon in hand. Beside it, a swap costs blows."""
        slot = primary_weapon_slot(turn)
        if (slot is None or (slot.occupant is not None and melee_score(slot.occupant) >= 0)
                or any(map(turn.in_contact, turn.hostiles))
                or not any(foe.target in self.approaching for foe in turn.hostiles)):
            return None
        return ready_weapon(turn, bow=False)

    def combat(self, turn: Turn) -> tuple[Action, str] | None:
        pursued = bool(turn.hostiles or self.foe_clocks.unseen_pursuers(turn.tick))
        if turn.hostiles and (decision := self.leave_by_stairs_underfoot(turn)):
            return decision
        if turn.hostiles and turn.hunger in URGENT_HUNGER and (meal := choose_meal(turn, self.meals.gains)):
            # A run of fights must not postpone an urgent meal, unless a single exchange could be fatal.
            if not self.opponents.melee_exposure(turn).threatens(turn.health, rounds=2):
                return UseItem(meal, ItemUse.EAT), "eat"
        if decision := self.shelter_on_ward(turn):
            return decision
        if pursued and (decision := self.footwork(turn)):
            return self.read_before_losing(turn, decision)
        exposure = self.opponents.melee_exposure(turn)
        if pursued and self.on_escape_stairs(turn) and (decision := self.outrun(turn)):
            return decision
        if decision := self.survival_consumable(turn, exposure):
            return decision
        if pursued and exposure.foes and exposure.threatens(turn.health, rounds=2):
            if decision := self.counter_threat(turn, turn.health.current, in_melee=True):
                return decision
        if pursued and (decision := self.stand_against_faster_foe(turn)):
            return self.read_before_losing(turn, decision)
        if pursued and (decision := self.outrun(turn)):
            return decision
        if decision := self.escape_by_scroll(turn):
            return decision

        if step := self.approach_blocker(turn):
            return step, "engage_blocker"
        if turn.hostiles and (decision := self.fight_visible_hostiles(turn, exposure)):
            return decision
        if decision := self.strike_unseen_body(turn):
            return decision
        if decision := self.respond_to_unseen_attack(turn):
            return decision
        if decision := self.continue_retreat_to_stairs(turn):
            return decision

        if turn.holds:
            return Escape(turn.holds[0]), "escape_hold"
        return None

    def escape_by_scroll(self, turn: Turn) -> tuple[Action, str] | None:
        """Read a known teleportation scroll once two more exchanges of blows could kill.

        Reading takes about as long as one exchange, so leave while a further exchange is still survivable.
        """
        exposure = self.opponents.melee_exposure(turn)
        if exposure.foes and exposure.threatens(turn.health, rounds=2) and not self.nearly_beaten(exposure.foes):
            if teleport := offered_item_use(turn, "item.scroll.teleportation", ItemUse.READ):
                return teleport, "escape_pursuit"
        return None

    def read_before_losing(self, turn: Turn, decision: tuple[Action, str]) -> tuple[Action, str]:
        """Escape or heal rather than trade another blow that the player may not be able to afford."""
        if decision[1] != "melee":
            return decision
        return self.escape_by_scroll(turn) or self.drink_before_losing(turn) or decision

    def drink_before_losing(self, turn: Turn) -> tuple[Action, str] | None:
        """Drink a known healing potion once two more exchanges of blows could kill.

        A fight judged affordable on average damage can still go badly, and drinking costs an exchange itself.
        """
        exposure = self.opponents.melee_exposure(turn)
        if (exposure.foes and exposure.threatens(turn.health, rounds=2) and not self.nearly_beaten(exposure.foes)
                and (potion := exposure.healing_potion(turn))):
            return UseItem(potion, ItemUse.DRINK), "heal"
        return None

    def nearly_beaten(self, foes: Sequence[Creature]) -> bool:
        """Whether the next blow to land should finish the only foe in contact."""
        return len(foes) == 1 and self.opponents.attacks_to_kill(foes[0], 1.0, depth=self.depth) <= 1.0

    def approach_blocker(self, turn: Turn) -> Move | None:
        """Close with a lone foe that has held one square for a long time instead of turning back from it again."""
        health = turn.health
        if len(turn.hostiles) != 1 or health is None or 10 * health.current < 7 * health.maximum:
            return None
        foe = turn.hostiles[0]
        square = ground_square(turn, foe)
        memory = self.maps.get(self.depth)
        if square is None or memory is None:
            return None
        in_the_way = self.foe_clocks.has_stayed(foe, turn.tick) and self.way_on_is_blocked(turn, memory)
        if (turn.in_contact(foe) or not (in_the_way or self.foe_clocks.is_holding_post(foe, turn.tick))
                or self.carrying_objective(turn) or self.opponents.is_drainer(foe)
                or self.opponents.species_speed(foe) > 2):
            return None
        # Walk up only to a fight that the footwork planner will then accept, or the player just comes and goes.
        timing = self.opponents.species_timing(foe)
        blows = self.attack_ticks / (timing.wind_up + timing.recovery)
        attacks = self.opponents.attacks_to_kill(foe, HIT_CHANCE_DEEP if self.depth >= 8 else HIT_CHANCE_SHALLOW,
                                                 depth=self.depth)
        if attacks * blows * self.opponents.expected_harm(foe, depth=self.depth) > ROOTED_FIGHT_SHARE * health.current:
            return None
        beside = {key for key in memory.passages(square) if key not in self.hazard_sites}
        # A foe that fills the only way on is worth a longer walk. Turning back would bring the player here again.
        max_steps = None if in_the_way else 4
        step = memory.toward_avoiding_traps(turn, beside, max_steps=max_steps)
        return step if isinstance(step, Move) else None

    def way_on_is_blocked(self, turn: Turn, memory: FloorMap) -> bool:
        """Whether a visible body closes every known route to the stairs, or else to unexplored ground."""
        goals = self.safe_stairs(turn, Direction.DOWN) or memory.frontier
        return (turn.cell is not None and turn.cell.key not in goals
                and memory.distance(turn.cell.key, goals) is not None and memory.toward(turn, goals) is None)

    def fight_visible_hostiles(self, turn: Turn, exposure: MeleeExposure) -> tuple[Action, str] | None:
        health = turn.health
        adjacent = exposure.foes
        surrounded = len(adjacent) >= 2
        injured = below_half_health(health)
        two_hit_threat = exposure.threatens(health, rounds=2)
        if adjacent and (two_hit_threat or injured or surrounded):
            if zap := self.aim_combat_wand(turn, adjacent, {"item.wand.wand-teleport-away"}):
                return zap, "displace_threat"
        elif not adjacent:
            ranged_displace = [
                foe for foe in turn.hostiles
                if turn.distance_to(foe) <= ELEMENTAL_RAY_RANGE and (
                    injured
                    or (health is not None and 2 * self.opponents.damage_estimate(foe) >= health.current)
                    or (turn.distance_to(foe) <= 3 and (
                        self.opponents.is_heavy_threat(foe) or self.opponents.is_drainer(foe)
                    ))
                )
            ]
            if ranged_displace and (zap := self.aim_combat_wand(turn, ranged_displace, {"item.wand.wand-teleport-away"})):
                return zap, "displace_threat"

        if any(self.opponents.is_rust_threat(turn, foe) for foe in turn.hostiles):
            if protect := offered_item_use(turn, "item.scroll.protect-armor", ItemUse.READ):
                return protect, "protect_armor"

        if adjacent and health and (decision := self.counter_threat(turn, health.current, in_melee=True)):
            return decision
        if decision := self.fight_stair_guard(turn, adjacent):
            return decision

        # When healthy and clear of melee, use ranged weapons/wands before retreating upstairs.
        if (not adjacent and not injured and not self.recovering_from_pursuit
                and not self.carrying_objective(turn)
                and min(turn.distance_to(foe) for foe in turn.hostiles) >= 3):
            onward = self.safe_stairs(turn, Direction.DOWN) if self.depth < self.retrieval_depth else set()
            if not (turn.cell and turn.cell.key in onward):
                if zap := self.aim_combat_wand(turn, turn.hostiles, ELEMENTAL_WANDS,
                                               reflected_ray_range=ELEMENTAL_RAY_RANGE):
                    return zap, "elemental_ray"
                if zap := self.aim_combat_wand(turn, turn.hostiles, {"item.wand.wand-magic-missile"}):
                    return zap, "magic_missile"
                if trial := self.try_unknown_wand(turn):
                    return trial, MemoryReason.TEST_UNKNOWN_DEVICE
                if self.has_arrows(turn) and (self.last_shot_tick is None or turn.tick > self.last_shot_tick):
                    slot = primary_weapon_slot(turn)
                    if slot and slot.occupant and slot.occupant.identity == "item.weapon.shortbow":
                        aim_distance = max(8, slot.occupant.launch_range.short_cells if slot.occupant.launch_range else 8)
                        shot = choose_projectile(clear_shots(turn, aim_distance))
                        if shot is not None and shot.launcher is not None:
                            return shot, "launch_projectile"

        if decision := self.respond_to_pursuit(turn, in_contact=bool(adjacent), injured=injured,
                                               two_hit_threat=two_hit_threat):
            return decision

        if adjacent and (surrounded or two_hit_threat):
            if hold := offered_item_use(turn, "item.scroll.hold-monster", ItemUse.READ):
                return hold, "hold_threat"

        fight_blocker = self.should_fight_blocking_threat(turn)
        needs_distance = (
            injured or self.recovering_from_pursuit or surrounded or two_hit_threat
            or (not fight_blocker and any(
                self.avoids_drainer(turn, foe)
                or (self.opponents.is_rust_threat(turn, foe) and turn.distance_to(foe) <= 2)
                for foe in turn.hostiles
            ))
        )
        if needs_distance and not self.restrained(turn):
            if decision := self.evade(turn):
                offset = decision[0].direction.offset
                if not (exposure.threatens(health, rounds=1)
                        and self.opponents.melee_exposure(turn, offset).threatens(health, rounds=1)):
                    return decision

        # Magic takes several turns to help, so a player who cannot win or leave has to start while still healthy.
        if surrounded and self.is_pinned(turn):
            if teleport := offered_item_use(turn, "item.scroll.teleportation", ItemUse.READ):
                return teleport, "escape_pursuit"
            if zap := self.try_desperate_wand(turn, adjacent):
                return zap, MemoryReason.TEST_UNKNOWN_DEVICE
            if not self.scroll_trials.tried_in_encounter and (trial := self.scroll_trial(turn)):
                return trial

        make_space = surrounded or two_hit_threat
        if decision := self.ranged_combat(turn, adjacent, make_space=make_space):
            return decision

        desperate = (
            exposure.threatens(health, rounds=1)
            and health is not None
            and (injured or health.current <= 25)
        )
        if desperate:
            if zap := self.drain_life_wand(turn, emergency=True):
                return zap, "drain_life"
            if zap := self.try_desperate_wand(turn, exposure.foes):
                return zap, MemoryReason.TEST_UNKNOWN_DEVICE
            if not self.scroll_trials.tried_in_encounter:
                if trial := self.scroll_trial(turn):
                    return trial
            if trial := self.sample_unknown_potion(turn):
                return trial

        if exposure.threatens(health, rounds=2):
            if decision := self.outrun(turn, desperate=True):
                return decision

        if not (self.has_arrows(turn) and can_wield_shortbow(turn)):
            if decision := ready_weapon(turn, bow=False):
                return decision

        if attack := self.melee_attack(turn, make_space=make_space):
            return attack, "melee"

        return None

    def drain_life_wand(self, turn: Turn, *, emergency: bool = False) -> Zap | None:
        """Zap a known wand of drain life when healthy enough, or as a last-resort burst when cornered."""
        health = turn.health
        if health is None:
            return None
        if emergency:
            if health.current < 12:
                return None
        elif health.current * 5 < health.maximum * 3 or health.current < 20:
            return None
        for device in turn.devices:
            if (device.item.identity == "item.wand.wand-drain-life"
                    and device.activation is not DeviceActivation.DIRECTION
                    and self.wand_trials.can_spend_charge(device)):
                return Zap(device, None)
        return None

    def respond_to_pursuit(self, turn: Turn, *, in_contact: bool, injured: bool,
                           two_hit_threat: bool) -> tuple[Action, str] | None:
        health = turn.health
        distances = [(foe, turn.distance_to(foe)) for foe in turn.hostiles]
        close_pursuit = in_contact and sum(distance <= 2 for _, distance in distances) >= 2
        pressed = injured or close_pursuit or two_hit_threat or (not in_contact and converging_pursuers(turn, distances))
        if escape := self.retreat_to_stairs(turn, pressed=pressed):
            return escape
        pursuers = [(foe, distance) for foe, distance in distances if distance <= 3]
        approaching_group = not in_contact and len(pursuers) >= 2
        if approaching_group and not self.restrained(turn):
            if step := take_corridor(turn, pursuers):
                return step, MemoryReason.TAKE_CORRIDOR
        if turn.hostiles and not in_contact and health and (decision := self.counter_threat(turn, health.current)):
            return decision

        heavy_foe = any(self.opponents.is_heavy_threat(foe) for foe, _ in pursuers)
        fast_pursuer = any(self.opponents.species_speed(foe) > 2 for foe, _ in pursuers)
        wants_haste = (
            (not injured and (approaching_group or two_hit_threat or heavy_foe))
            or (injured and (two_hit_threat or fast_pursuer))
        )
        if (wants_haste and health
                and not turn.has_condition("rogue.hasted")
                and not turn.has_condition("rogue.haste_exhaustion")):
            if haste := offered_item_use(turn, "item.potion.haste", ItemUse.DRINK):
                return haste, "combat_haste"
        if (approaching_group or two_hit_threat or heavy_foe) and (zap := self.drain_life_wand(turn)):
            return zap, "drain_life"
        return None

    def fight_stair_guard(self, turn: Turn, adjacent: list[Creature]) -> tuple[Action, str] | None:
        """Fight a lone drainer when using this stair already failed to shake it."""
        if len(turn.hostiles) != 1 or not adjacent or turn.cell is None or not turn.cell.stairs_up:
            return None
        if not self.can_use_stairs(turn):
            return None
        guard = adjacent[0]
        if self.last_guarded_landing != (turn.cell.key, guard.target) or not self.opponents.is_drainer(guard):
            return None
        health = turn.health
        if health is None or health.current * 4 < health.maximum * 3 or self.carrying_objective(turn):
            return None
        damage_over_four_hits = 4 * self.opponents.damage_estimate(guard)
        if not 0 < damage_over_four_hits < health.current:
            return None
        attack = choose_melee_attack(turn, (guard,), make_space=False)
        if attack is None:
            return None
        return ready_weapon(turn, bow=False) or (attack, "melee")

    def ranged_combat(self, turn: Turn, adjacent: list[Creature], *, make_space: bool = False) -> tuple[Action, str] | None:
        if not turn.hostiles:
            return None
        if zap := self.aim_combat_wand(turn, turn.hostiles, ELEMENTAL_WANDS, reflected_ray_range=ELEMENTAL_RAY_RANGE):
            return zap, "elemental_ray"
        if not adjacent and (zap := self.aim_combat_wand(turn, turn.hostiles, {"item.wand.wand-magic-missile"})):
            return zap, "magic_missile"
        if trial := self.try_unknown_wand(turn):
            return trial, MemoryReason.TEST_UNKNOWN_DEVICE

        aim_distance = 8
        if self.has_arrows(turn):
            nearest = min(turn.distance_to(foe) for foe in turn.hostiles)
            closing = any(foe.target in self.approaching and turn.distance_to(foe) == nearest for foe in turn.hostiles)
            # A foe that stays behind a corner is no reason to draw the bow. Aiming past it needs a little more reach.
            wants_bow = closing or any(turn.clear_aim(foe, foe.distance + 2) for foe in turn.hostiles)
            if (self.depth < 12 or nearest <= 2) and (
                    weapon := ready_weapon_for_range(turn, nearest, closing=closing, wants_bow=wants_bow)):
                return weapon
            slot = primary_weapon_slot(turn)
            if slot and slot.occupant and slot.occupant.launch_range:
                aim_distance = max(aim_distance, slot.occupant.launch_range.short_cells)

        if self.last_shot_tick is not None and turn.tick <= self.last_shot_tick:
            return None
        shot = choose_projectile(clear_shots(turn, aim_distance))
        if shot is None:
            return None
        if shot.launcher is not None:
            return shot, "launch_projectile"
        if choose_melee_attack(turn, adjacent, make_space=make_space) is not None:
            return None
        return shot, "throw_projectile"

    def melee_attack(self, turn: Turn, *, make_space: bool) -> UseAbility | None:
        returning = self.carrying_objective(turn)
        can_ascend = returning or self.depth > 1
        can_descend = self.objective_stair_direction(returning=returning) is Direction.DOWN

        stairs_accessible = self.can_use_stairs(turn)

        def blocks_usable_exit(foe: Creature) -> bool:
            return stairs_accessible and any(
                (cell.stairs_up and can_ascend and self.stair_is_safe(cell.key, Direction.UP, turn.tick))
                or (cell.stairs_down and can_descend and self.stair_is_safe(cell.key, Direction.DOWN, turn.tick))
                for cell in turn.cells_of(foe)
            )

        targets = ranked_melee_targets(turn, self.opponents, blocks_usable_exit)
        return choose_melee_attack(turn, targets, make_space=make_space)

    def strike_unseen_body(self, turn: Turn) -> tuple[Action, str] | None:
        """Fight a body felt in the next square but not seen, such as a phantom, while Health allows.

        The server gives such a body neither a name nor an attitude, so it is never among the hostiles.
        Left alone it can stand in the only way out, or follow and strike for a whole floor.
        """
        health = turn.health
        if turn.hostiles or health is None or self.carrying_objective(turn):
            return None
        body = next((c for c in turn.creatures if not c.name and c.hostile is None and turn.in_contact(c)), None)
        if body is None or (attack := turn.attack(body)) is None:
            return None
        if 10 * health.current < 6 * health.maximum:
            # It follows a player who runs, so finish a fight that is mostly won.
            landed = self.unseen_hits[body.target]
            if not landed or health.current < UNSEEN_BODY_BLOW_COST * max(1, UNSEEN_BODY_BLOWS - landed):
                return None
        self.unseen_hits.setdefault(body.target, 0)
        if self.under_unseen_attack(turn) and (action := reveal_unseen_attacker(turn)):
            return action, "reveal_attacker"
        return ready_weapon(turn, bow=False) or (attack, "strike_unseen")

    def respond_to_unseen_attack(self, turn: Turn) -> tuple[Action, str] | None:
        if self.last_unseen_attack is None or any(map(turn.in_contact, turn.hostiles)):
            return None
        origin, attack_tick = self.last_unseen_attack
        if not attack_tick <= turn.tick < attack_tick + UNSEEN_HUNT_TICKS:
            return None
        # Running each time at good Health lets one invisible foe guard a search site forever.
        if (self.unseen_flights > MAX_UNSEEN_FLIGHTS and turn.health
                and 10 * turn.health.current >= 7 * turn.health.maximum):
            return None

        if action := reveal_unseen_attacker(turn):
            return action, "reveal_attacker"

        if self.restrained(turn):
            return None
        # Route directly to safe stairs to break pursuit from an invisible Phantom instead of waiting in place.
        if self.can_use_stairs(turn) and self.depth in self.maps:
            returning = self.carrying_objective(turn)
            exits: set[str] = set()
            if self.depth > 1 or returning:
                exits.update(self.safe_stairs(turn, Direction.UP))
            if not returning and self.depth < self.retrieval_depth:
                exits.update(self.safe_stairs(turn, Direction.DOWN))
            if turn.cell and turn.cell.key in exits:
                if turn.cell.stairs_up and (self.depth > 1 or returning) and self.stair_is_safe(turn.cell.key, Direction.UP, turn.tick):
                    return Move(Direction.UP), MemoryReason.RETREAT_UPSTAIRS
                if turn.cell.stairs_down and not returning and self.depth < self.retrieval_depth:
                    return Move(Direction.DOWN), MemoryReason.RETREAT_DOWNSTAIRS
            if exits:
                avoid = self.hazard_sites | ({origin} - exits)
                if step := stair_retreat_step(turn, self.maps[self.depth], exits, self.last_retreat_origin, avoid=avoid):
                    return step, MemoryReason.RETREAT_TO_STAIRS
        # An attacker that must keep walking to stay in reach rarely lands a blow, so keep covering new ground.
        if self.depth in self.maps and (step := self.explore_frontier(turn, self.maps[self.depth])):
            if isinstance(step, Move) and not self.returns_to(turn, origin, step):
                return step, "evade_unseen_attack"
        if step := self.walk_away(turn, origin):
            return step, "evade_unseen_attack"
        if turn.tick < attack_tick + 400:
            if step := evade_unseen_attacker(turn, origin, self.maps.get(self.depth), recent=set(self.recent_retreat_cells)):
                return step, "evade_unseen_attack"
        return None

    def returns_to(self, turn: Turn, origin: str, step: Move) -> bool:
        """True for a step back toward the nearby square where an unseen attacker last struck."""
        nearby = {}
        for cell, distance in self.maps[self.depth].reachable(origin):
            if distance > 4:
                break
            nearby[cell.key] = distance
        destination = turn.cell_at(step.direction.offset)
        return (destination is not None and turn.cell is not None and turn.cell.key in nearby
                and nearby.get(destination.key, 5) < nearby[turn.cell.key])

    def walk_away(self, turn: Turn, origin: str | None = None) -> Move | None:
        """Cross the known floor so that an invisible pursuer must keep walking instead of striking."""
        memory = self.maps.get(self.depth)
        if memory is None or turn.cell is None:
            return None
        if self.walk_goal == turn.cell.key:
            self.walk_goal = None
        # Recent attacks can close off the only way out of a dead end. Then cross those squares anyway.
        around_danger = self.danger_until.keys() | self.hazard_sites | ({origin} if origin else set())
        avoid = around_danger if len(memory.travel_costs(turn, avoid=around_danger)) >= 6 else self.hazard_sites
        for _ in range(2):
            if self.walk_goal is None:
                costs = memory.travel_costs(turn, avoid=avoid)
                if len(costs) < 2:
                    return None
                clearance = {cell.key: distance for cell, distance in memory.reachable(origin)} if origin else {}
                self.walk_goal = max(costs, key=lambda key: (clearance.get(key, 0), costs[key], key))
            step = memory.toward_avoiding_traps(turn, {self.walk_goal}, avoid=avoid)
            if isinstance(step, Move):
                return step
            self.walk_goal = None
        return None

    def wand_can_hurt(self, device: Device, foe: Creature) -> bool:
        """Whether a species is open to an elemental wand. Hallucination hides what it really is."""
        immune = ELEMENT_IMMUNE_SPECIES.get(device.item.identity or "", ())
        return self.opponents.hallucinating or foe.name.casefold() not in immune

    def aim_combat_wand(self, turn: Turn, foes: Iterable[Creature], identities: set[str],
                        *, reflected_ray_range: int | None = None) -> Zap | None:
        # These wands share a ray range, so the first usable offer can test every target.
        foes = list(foes)
        device = next((wand for wand in turn.devices
                       if wand.item.identity in identities and wand.activation is not DeviceActivation.SELF_TARGET
                       and self.wand_trials.can_spend_charge(wand)
                       and any(self.wand_can_hurt(wand, foe) for foe in foes)), None)
        if device is None:
            return None
        for foe in sorted(foes, key=self.opponents.damage_estimate, reverse=True):
            if not self.wand_can_hurt(device, foe):
                continue
            if zap := turn.aim_device(device, foe, clear_horizontal_ray=True, reflected_ray_range=reflected_ray_range):
                return zap
        return None

    def ray_instead_of_blow(self, turn: Turn, decision: tuple[Action, str]) -> tuple[Action, str]:
        """Fire a known elemental wand in place of a blow, or of waiting for a foe, in a fight that would cost much.

        A ray takes little longer than a blow and does the damage of several.
        """
        if decision[1] not in ("melee", MemoryReason.AWAIT_APPROACH) or turn.health is None:
            return decision
        chance = HIT_CHANCE_DEEP if self.depth >= 8 else HIT_CHANCE_SHALLOW
        costly = []
        for foe in turn.hostiles:
            attacks = self.opponents.attacks_to_kill(foe, chance, depth=self.depth)
            cost = attacks * self.opponents.expected_harm(foe, depth=self.depth)
            if turn.distance_to(foe) <= ELEMENTAL_RAY_RANGE and attacks >= 2 and cost >= RAY_FIGHT_SHARE * turn.health.current:
                costly.append(foe)
        # The ray ends at the first body it hurts, so it only bounces back when the foe dodges it both ways.
        safe_range = None if turn.health.current > RAY_REFLECTION_HEALTH else ELEMENTAL_RAY_RANGE
        if costly and (zap := self.aim_combat_wand(turn, costly, ELEMENTAL_WANDS, reflected_ray_range=safe_range)):
            return zap, "elemental_ray"
        return decision

    def try_unknown_wand(self, turn: Turn) -> Zap | None:
        health = turn.health
        if not health or below_half_health(health) or self.carrying_objective(turn):
            return None
        # All eligible trial wands use the same directional aim and reflection range.
        device = next((wand for wand in turn.devices if self.wand_trials.can_experiment(wand)), None)
        if device is None:
            return None
        targets = []
        for foe in turn.hostiles:
            distance = turn.distance_to(foe)
            if distance < 2:
                return None
            if distance <= ELEMENTAL_RAY_RANGE:
                targets.append(foe)
        for foe in targets:
            if zap := turn.aim_device(device, foe, reflected_ray_range=ELEMENTAL_RAY_RANGE):
                return zap
        return None

    def try_desperate_wand(self, turn: Turn, foes: Iterable[Creature]) -> Zap | None:
        """When facing a lethal melee hit, gamble an unidentified wand against an adjacent threat."""
        device = next((wand for wand in turn.devices if self.wand_trials.can_experiment(wand)), None) or next(
            (wand for wand in turn.devices if self.wand_trials.can_repeat(wand)), None)
        if device is None:
            return None
        ranked = sorted(foes, key=self.opponents.damage_estimate, reverse=True)
        for foe in ranked:
            if zap := turn.aim_device(device, foe, reflected_ray_range=ELEMENTAL_RAY_RANGE):
                return zap
        for foe in ranked:
            if zap := turn.aim_device(device, foe):
                return zap
        return None

    def counter_threat(self, turn: Turn, health: int, *, in_melee: bool = False) -> tuple[Zap, str] | None:
        drainers = [foe for foe in turn.hostiles
                    if (self.opponents.is_drainer(foe) or self.opponents.is_rust_threat(turn, foe))
                    and foe.target not in self.attempted_cancellation and turn.distance_to(foe) <= ELEMENTAL_RAY_RANGE]
        if drainers and (zap := self.aim_combat_wand(turn, drainers, {"item.wand.wand-cancellation"})):
            return zap, MemoryReason.CANCEL_DRAINER

        can_survive_one_round = not self.opponents.melee_exposure(turn).threatens(turn.health, rounds=1)
        devices = self.control_devices(turn, in_melee=in_melee, can_survive_one_round=can_survive_one_round)
        if not devices:
            return None
        for foe, damage in self.control_targets(turn, health):
            for device, reason in devices:
                if reason == MemoryReason.SLOW_APPROACH and foe.target in self.attempted_slow:
                    continue
                if reason == MemoryReason.POLYMORPH_THREAT:
                    lethal = damage >= health or (2 * damage >= health and self.opponents.is_heavy_threat(foe))
                    if not self.polymorph.permits_cast(turn, foe, device, lethal=lethal):
                        continue
                if zap := turn.aim_device(device, foe, clear_horizontal_ray=True):
                    return zap, reason
        return None

    def control_devices(self, turn: Turn, *, in_melee: bool, can_survive_one_round: bool = True) -> list[tuple[Device, str]]:
        """List usable control wands in policy order, preserving inventory order within each kind."""
        devices = []
        for identity, reason in CONTROL_DEVICES:
            if in_melee and reason != MemoryReason.POLYMORPH_THREAT:
                if not (reason == MemoryReason.SLOW_APPROACH and can_survive_one_round):
                    continue
            for device in turn.devices:
                if device.item.identity == identity and self.wand_trials.can_spend_charge(device):
                    devices.append((device, reason))
        return devices

    def control_targets(self, turn: Turn, health: int) -> list[tuple[Creature, int]]:
        """Rank nearby drainers, heavy threats, and potential two-hit threats within wand range."""
        targets = []
        for foe in turn.hostiles:
            if turn.distance_to(foe) <= ELEMENTAL_RAY_RANGE:
                damage = self.opponents.damage_estimate(foe)
                if 2 * damage >= health or self.opponents.is_drainer(foe) or self.opponents.is_heavy_threat(foe):
                    targets.append((foe, damage))
        return sorted(targets, key=lambda target: target[1], reverse=True)

    def stair_is_safe(self, key: str, direction: Direction, tick: int) -> bool:
        return (self.unsafe_stairs.get((key, direction), 0) <= tick
                and not (direction is Direction.DOWN and key == self.recovery_landing))

    def safe_stairs(self, turn: Turn, direction: Direction) -> set[str]:
        return {key for key in self.maps[self.depth].stairs(direction)
                if self.stair_is_safe(key, direction, turn.tick)}

    def avoids_drainer(self, turn: Turn, foe: Creature) -> bool:
        """Keep away from a close drainer, unless a healthy player is only pacing in front of one that stays put."""
        if not self.opponents.nearby_drainer(turn, foe):
            return False
        health = turn.health
        healthy = health is not None and health.current * 4 >= health.maximum * 3
        return not healthy or max(Counter(self.recent_steps).values(), default=0) < PACING_VISITS

    def should_fight_blocking_threat(self, turn: Turn) -> bool:
        """Fight threats we have already fled repeatedly when healthy enough to engage safely."""
        if not turn.hostiles or self.carrying_objective(turn):
            return False
        min_avoids = min(self.avoided_drainers[foe.target] for foe in turn.hostiles)
        if min_avoids < 2:
            return False
        health = turn.health
        if health is None or health.current * 4 < health.maximum * 3:
            return False
        total_damage = sum(self.opponents.damage_estimate(foe) for foe in turn.hostiles)
        margin = 2 if min_avoids >= 4 else 3
        return margin * total_damage < health.current

    def retreat_to_stairs(self, turn: Turn, *, pressed: bool = False) -> tuple[Action, str] | None:
        if not turn.hostiles or not self.can_use_stairs(turn):
            return None
        returning = self.carrying_objective(turn)
        direction = self.objective_stair_direction(returning=returning)
        onward = self.safe_stairs(turn, direction) if direction is not None else set()
        rejected = set()
        if onward and (returning or pressed or self.recovering_from_pursuit):
            if turn.cell and turn.cell.key in onward:
                if returning:
                    return Move(Direction.UP), MemoryReason.RETREAT_UPSTAIRS
                return Move(Direction.DOWN), MemoryReason.RETREAT_DOWNSTAIRS
            step, rejected = assess_adjacent_retreat_stairs(turn, onward, self.opponents)
            if step:
                return step, MemoryReason.RETREAT_TO_STAIRS
        if returning:
            if not onward:
                return None
            return self.route_to_retreat_stairs(turn, onward, avoid=rejected)
        if self.depth <= 1:
            return None
        fight_blocker = self.should_fight_blocking_threat(turn)
        health = turn.health
        dangerous = not fight_blocker and any(
            (turn.distance_to(foe) <= 3 and (
                foe.name.casefold() in {"griffin", "dragon", "jabberwock", "wraith", "vampire"}
                or self.opponents.is_rust_threat(turn, foe)
                or (self.opponents.is_heavy_threat(foe)
                    and health is not None and 2 * self.opponents.damage_estimate(foe) >= health.current)
            ))
            or self.avoids_drainer(turn, foe)
            for foe in turn.hostiles
        )
        if not (dangerous or pressed or self.recovering_from_pursuit):
            return None
        exits = self.safe_stairs(turn, Direction.UP)
        if turn.cell and turn.cell.key in exits:
            if (self.stair_bounces[(self.depth, turn.cell.key)] >= 2
                    and not self.recovering_from_pursuit
                    and health is not None and health.current * 4 >= health.maximum * 3
                    and not self.opponents.melee_exposure(turn).threatens(health, rounds=1)):
                return None
            return Move(Direction.UP), MemoryReason.RETREAT_UPSTAIRS
        if (dangerous or pressed) and onward:
            if turn.cell and turn.cell.key in onward:
                return Move(Direction.DOWN), MemoryReason.RETREAT_DOWNSTAIRS
            exits.update(onward)
        return self.route_to_retreat_stairs(turn, exits, avoid=rejected)

    def route_to_retreat_stairs(self, turn: Turn, exits: set[str], *,
                              avoid: Set[str] = frozenset()) -> tuple[Action, str] | None:
        """Choose a stair approach while accounting for pursuit and immediate melee risk."""
        recent = set(self.recent_retreat_cells) - exits
        step = stair_retreat_step(turn, self.maps[self.depth], exits, self.last_retreat_origin, avoid=avoid | recent)
        if step is None and recent:
            step = stair_retreat_step(turn, self.maps[self.depth], exits, self.last_retreat_origin, avoid=avoid)
        if step is None:
            return None
        approach = step, MemoryReason.RETREAT_TO_STAIRS
        # Opening a door spends the turn in the current cell.
        destination = step.direction.offset if isinstance(step, Move) else (0, 0, 0)
        dest_cell = turn.cell_at(destination) if isinstance(step, Move) else turn.cell
        dest_is_exit = dest_cell is not None and dest_cell.key in exits
        dest_exposure = self.opponents.melee_exposure(turn, destination)
        in_contact_now = any(turn.in_contact(foe) for foe in turn.hostiles)
        injured = below_half_health(turn.health)
        enters_risky_melee = (
            not dest_is_exit and not in_contact_now and bool(dest_exposure.foes)
            and injured
        )
        stays_in_risky_melee = (
            not dest_is_exit and in_contact_now and bool(dest_exposure.foes)
            and injured
        )
        closes_on_threat = (
            isinstance(step, Move) and not dest_is_exit and turn.health is not None
            and any(
                (dest_dist := turn.distance_to(foe, from_offset=destination)) < turn.distance_to(foe)
                and dest_dist <= 2
                and (injured or self.opponents.is_heavy_threat(foe)
                     or 2 * self.opponents.damage_estimate(foe) >= turn.health.current)
                for foe in turn.hostiles
            )
        )
        risky_diagonal = (
            isinstance(step, Move) and not dest_is_exit and turn.health is not None
            and destination[0] != 0 and destination[1] != 0
            and any(
                turn.distance_to(foe) <= 2
                and (injured or 2 * self.opponents.damage_estimate(foe) >= turn.health.current)
                for foe in turn.hostiles
            )
        )
        if (not dest_exposure.threatens(turn.health, rounds=2) and not enters_risky_melee
                and not stays_in_risky_melee and not closes_on_threat and not risky_diagonal):
            return approach

        lethal_approach = (
            isinstance(step, Move) and not dest_is_exit
            and (dest_exposure.threatens(turn.health, rounds=1) or enters_risky_melee or closes_on_threat)
        )
        escape = self.evade(turn)
        if escape is None:
            return None if lethal_approach else approach
        offset = escape[0].direction.offset
        remaining = self.opponents.melee_exposure(turn, offset)
        if not remaining.foes:
            return escape
        if turn.cell_at(offset).trap or remaining.threatens(turn.health, rounds=2):
            return None if lethal_approach else approach
        # Stay in contact only with opponents whose damage is known and who do not drain.
        if any(self.opponents.damage_estimate(foe) == 0 or self.opponents.is_drainer(foe)
               for foe in remaining.foes):
            return None if lethal_approach else approach
        return escape

    def step_onto_retreat_stair(self, turn: Turn, exits: set[str]) -> Move | None:
        step, _ = assess_adjacent_retreat_stairs(turn, exits, self.opponents)
        return step

    def evade(self, turn: Turn) -> tuple[Move, str] | None:
        memory = self.maps.get(self.depth)
        exits: set[str] = set()
        if memory is not None and self.can_use_stairs(turn):
            if self.depth > 1 or self.carrying_objective(turn):
                exits.update(self.safe_stairs(turn, Direction.UP))
            if not self.carrying_objective(turn) and self.depth < self.retrieval_depth:
                exits.update(self.safe_stairs(turn, Direction.DOWN))
        step = choose_retreat_step(
            turn,
            self.opponents.damage_estimate,
            memory=memory,
            exits=exits,
            recent=set(self.recent_retreat_cells),
            speed_of=self.opponents.species_speed,
        )
        if step is None:
            return None
        if free := self.unanswered_step(turn, step.direction, exits):
            return Move(free), MemoryReason.RETREAT
        reason = MemoryReason.RETREAT if step.improves_immediately else MemoryReason.BREAK_CONTACT
        return Move(step.direction), reason

    def unanswered_step(self, turn: Turn, chosen: Direction, exits: set[str]) -> Direction | None:
        """A step out of reach that no foe can strike at, when the chosen one gives a follower time to."""
        fight, cell = self.engagement(turn), turn.cell_at(chosen.offset)
        if fight is None or cell is None or cell.key in exits:
            return None
        if fight.planner.harm_along([turn.cell.key, cell.key], fight.squares, fight.opponents) == 0:
            return None
        plan = fight.planner.plan(turn.cell.key, fight.squares, fight.opponents, attack_value=0)
        if plan.harm_first > 0 or plan.square in (None, turn.cell.key):
            return None
        direction = direction_to(turn, plan.square)
        # The planner only knows the foes in this fight, so the step must also stay clear of any others.
        if direction is None or any(turn.in_contact(foe, from_offset=direction.offset) for foe in turn.hostiles):
            return None
        return direction

    def can_afford_wait(self, turn: Turn, memory: FloorMap, direction: Direction, ticks: int,
                        *, returning: bool = False) -> bool:
        """Leave enough food for the wait and the estimated travel through remembered stairs."""
        nutrition = turn.nutrition
        if nutrition is None:
            return True
        packed = estimate_carried_food(edible_items(turn), self.meals.gains)
        if not memory.stairs(direction):
            if returning:
                return ticks < nutrition.ticks_until_empty
            # Never burn down to 0 food standing still before finding the stairs.
            return ticks < packed.spare_ticks_after_travel(nutrition, 35_000)
        travel = self.travel_times.return_ticks(through_floor=self.depth if direction is Direction.UP else None)
        if not returning:
            # Outbound floors still generate food ahead; cap the reserve so we do not enter deep combat injured.
            food_ticks = nutrition.ticks_until_empty + packed.known_reserve * nutrition.ticks_per_unit
            if packed.known_reserve > 0 and food_ticks > 35_000:
                travel = min(travel, 35_000)
        return ticks < packed.spare_ticks_after_travel(nutrition, travel)

    def recovery_action(self, turn: Turn) -> tuple[Action, str] | None:
        if turn.cell is None:
            return None
        health, clock = turn.health, turn.recovery
        if health is None or clock is None or clock.stopped:
            return None
        returning = self.carrying_objective(turn)
        missing = recovery_deficit(health)
        if missing == 0:
            return None

        # Never stand still pressing Wait() while a pursuer or invisible attacker is actively chasing us.
        if (turn.tick < self.retreat_pursuit_until
                or (self.last_unseen_attack is not None
                    and self.last_unseen_attack[1] <= turn.tick < self.last_unseen_attack[1] + UNSEEN_HUNT_TICKS)):
            return None

        memory = self.maps[self.depth]
        direction = self.objective_stair_direction(returning=returning)
        # On the retrieval floor, rest still needs to leave food for the return trip.
        budget_direction = direction or Direction.UP

        # Stationary waiting burns food without advancing the map; tighten Wait() HP targets when food is lean
        # or before hitting the fast HD-11 regeneration rate (period < 500).
        wait_missing = missing
        if not returning:
            target = health.maximum
            if clock.period_ticks >= 500:
                target = min(target, (4 * health.maximum + 4) // 5)  # 80% HP while slow regen; walk off the rest.
            if turn.nutrition is not None:
                packed = estimate_carried_food(edible_items(turn), self.meals.gains)
                total_food_ticks = (
                    turn.nutrition.ticks_until_empty
                    + packed.known_reserve * turn.nutrition.ticks_per_unit
                )
                if not packed.has_unmeasured_meals:
                    if total_food_ticks < 60_000:
                        target = min(target, (3 * health.maximum + 4) // 5)  # 60% HP when lean.
                    elif total_food_ticks < 100_000:
                        target = min(target, (3 * health.maximum + 3) // 4)  # 75% HP with moderate food.
            wait_missing = max(0, target - health.current)

        def rest_if_affordable(points: int) -> tuple[Wait, str] | None:
            if points <= 0:
                return None
            ticks = clock.ticks_to_regain(points)
            if ticks is not None and self.can_afford_wait(turn, memory, budget_direction, ticks, returning=returning):
                return Wait(), "recover"
            return None

        if self.trapped(turn):
            response = self.respond_to_bear_trap(turn)
            if isinstance(response[0], Move):
                return response
            return rest_if_affordable(missing)

        danger = self.danger_until.keys() | self.hostile_cells_until.keys()
        if turn.cell.key in danger and wait_missing > 0 and rest_if_affordable(1) is not None:
            if action := route_to_recovery_shelter(turn, memory, danger):
                return action, "reposition_to_recover"
        # Recover along the food route while scouting away from the stairs.
        food_route = None
        if not returning and self.depth in self.food_scouts.by_floor:
            food_route = self.provision(turn, memory, returning)
        if food_route:
            action, reason = food_route
        else:
            stairs = self.safe_stairs(turn, direction) if direction is not None else set()
            action = recovery_stair_step(turn, memory, stairs, danger)
            reason = "recover_en_route"
        if isinstance(action, Move) and (cell := turn.cell_at(action.direction.offset)):
            if cell.key not in danger and cell.trap is None:
                return action, reason
            if turn.cell.key not in danger and wait_missing > 0:
                # Stay in shelter while a single point of recovery is still affordable.
                return rest_if_affordable(1)
        if wait_missing > 0 and (rest := rest_if_affordable(wait_missing)):
            return rest
        if below_half_health(health) and (
            returning or turn.nutrition is None or turn.nutrition.reserve >= 250
            or any(edible_items(turn))
        ):
            return rest_if_affordable(1)
        return None

    def prepare(self, turn: Turn) -> tuple[Action, str] | None:
        if turn.restorable_losses and turn.restorable_losses.strength:
            if restore := offered_item_use(turn, "item.potion.restore-strength", ItemUse.DRINK):
                return restore, "restore_strength"
        if upgrade := choose_armor(turn) or choose_ring(turn):
            return upgrade
        if action := self.recovery_action(turn):
            if self.defer_potion_sampling and action[1] == "recover" and not self.carrying_objective(turn):
                return self.sample_unknown_potion(turn) or action
            return action
        if consumable := choose_growth_or_identification(turn):
            return consumable
        if self.confusion_read is None:
            if scroll := offered_item_use(turn, "item.scroll.monster-confusion", ItemUse.READ):
                return scroll, "arm_confusion"
        if improvement := improve_worn_gear(turn, depth=self.depth):
            return improvement
        if (any(slot.kind == "body_armor" and slot.occupant for slot in turn.equipment)
                and (copy := self.scroll_trials.spare_copy(turn))):
            return UseItem(copy, ItemUse.READ), "read_spare_copy"
        slot = primary_weapon_slot(turn)
        if slot is not None and turn.hunger not in URGENT_HUNGER:
            if slot.occupant is not None:
                self.pending_melee_upgrade = False
            # Drawing the bow from a wielded melee weapon would cost two quiet turns.
            # On deep floors, prefer keeping a melee weapon ready to avoid 2-turn ambush swaps.
            prefer_deep_melee = self.depth >= 12 and any(usable_melee_weapon(item) for item in turn.inventory)
            bow = (
                not prefer_deep_melee
                and not self.pending_melee_upgrade
                and (slot.occupant is None or slot.occupant.identity == "item.weapon.shortbow")
                and self.has_arrows(turn)
            )
            if weapon := ready_weapon(turn, bow=bow):
                return weapon

        health = turn.health
        if health is None or self.carrying_objective(turn):
            return None
        healthy_for_trials = recovery_deficit(health) == 0 or (
            not below_half_health(health) and health.current * 4 >= health.maximum * 3
        )
        if not healthy_for_trials:
            return None
        if not self.defer_potion_sampling and (trial := self.sample_unknown_potion(turn)):
            return trial
        return self.study_scroll_at_exit(turn)

    def sample_unknown_potion(self, turn: Turn) -> tuple[UseItem, str] | None:
        if potion := self.potion_trials.choose(turn):
            return UseItem(potion, ItemUse.DRINK), "test_unknown_potion"
        return None

    def study_scroll_at_exit(self, turn: Turn) -> tuple[UseItem, MemoryReason] | None:
        """Try an unidentified scroll with a usable escape stair and something to identify."""
        here = turn.cell
        if not 3 <= self.depth < self.retrieval_depth or here is None or not here.stairs_down:
            return None
        if here.key in self.danger_until or not self.stair_is_safe(here.key, Direction.DOWN, turn.tick):
            return None
        if not self.can_use_stairs(turn):
            return None
        unidentified_scrolls = sum(
            1 for item in turn.inventory if item.identity is None and item.category == "scroll"
        )
        has_target = (
            unidentified_scrolls >= 2
            or any(
                (item.identity is None and item.category in {"wand", "ring", "potion"})
                or (item.category in {"armor", "weapon"} and needs_identification(item, turn))
                for item in turn.inventory
            )
        )
        if has_target:
            return self.scroll_trial(turn, at_exit=True)
        return None

    @staticmethod
    def has_arrows(turn: Turn) -> bool:
        return any(item.identity == "item.weapon.arrow" for item in turn.inventory)

    @staticmethod
    def ready_search(turn: Turn) -> UseAbility | None:
        return next((UseAbility(ability) for ability in turn.abilities
                     if ability.identity == "rogue.search" and ability.ready), None)

    def search_dead_end(self, turn: Turn, memory: FloorMap) -> UseAbility | None:
        here = turn.cell
        if here is None or turn.hostiles or not self.search_history.remaining_dead_end_searches(here, memory):
            return None
        # A newly disclosed doorway can be the only passage out of this square.
        for direction in (Direction.NORTH, Direction.SOUTH, Direction.EAST, Direction.WEST):
            exit_cell = turn.cell_at(direction.offset)
            if (exit_cell and exit_cell.door and not exit_cell.trap and exit_cell.key not in memory.visited
                    and turn.step(direction) is not None):
                return None
        return self.ready_search(turn)

    def step_toward_objective(self, turn: Turn, memory: FloorMap) -> Action | None:
        """Avoid combat sites and prefer routes that also bypass recently guarded supplies."""
        goals = remembered_item_destinations(turn, memory, lambda item: item.identity == self.objective)
        if not goals:
            return None
        danger = self.danger_until.keys()
        guarded = self.supplies_guarded_until.keys()
        if not guarded:
            return memory.toward(turn, goals, avoid=danger)
        exclusions = (danger | guarded, danger)
        # A remembered guard is a softer warning than a disclosed trap.
        for avoid in exclusions:
            if step := memory.toward_avoiding_traps(turn, goals, avoid=avoid):
                return step
        if memory.known_traps:
            for avoid in exclusions:
                if step := memory.toward(turn, goals, avoid=avoid, prefer_safe=False):
                    return step
        return None

    def _remembered_return_route(self, turn: Turn, avoid: Set[str]) -> Action | None:
        """Follow a remembered upstairs route across floor maps when a fall shifted depth."""
        if turn.cell is None:
            return None
        if self.return_stair is not None:
            floor, stair = self.return_stair
            if floor in self.maps and self.stair_is_safe(stair, Direction.UP, turn.tick):
                if step := self.maps[floor].toward_avoiding_traps(turn, {stair}, avoid=avoid):
                    return step
            self.return_stair = None
        for floor, known in self.maps.items():
            if floor == self.depth or turn.cell.key not in known.visited:
                continue
            upstairs = {key for key in known.stairs(Direction.UP) if self.stair_is_safe(key, Direction.UP, turn.tick)}
            if route := known.route_avoiding_traps(turn, upstairs, avoid=avoid):
                step, stair = route
                self.return_stair = floor, stair
                return step
        return None

    def follow_stairs(self, turn: Turn, memory: FloorMap, *, returning: bool) -> tuple[Action, str] | None:
        """Descend toward the retrieval floor or follow upstairs with the objective."""
        direction = self.objective_stair_direction(returning=returning)
        if turn.cell is None or direction is None:
            return None
        avoid_hazards = self.danger_until.keys() | self.hostile_cells_until.keys() | self.hazard_sites
        if returning and self.return_stair is not None:
            if step := self._remembered_return_route(turn, avoid_hazards):
                return step, MemoryReason.SEEK_STAIRS
        stairs = self.safe_stairs(turn, direction)
        if not stairs:
            if returning and (step := self._remembered_return_route(turn, avoid_hazards)):
                return step, MemoryReason.SEEK_STAIRS
            # A temporary warning on the only exit can expire while we wait on this side.
            if returning and turn.cell.stairs_up and not turn.hostiles and turn.cell.key not in self.danger_until:
                wait_ticks = self.unsafe_stairs.get((turn.cell.key, Direction.UP), 0) - turn.tick
                if wait_ticks > 0 and self.can_afford_wait(turn, memory, direction, wait_ticks, returning=returning):
                    return Wait(), "wait_for_safe_ascent"
            return None
        if turn.cell.key in stairs:
            if turn.has_condition("rogue.levitation"):
                return Wait(), "wait_for_ground_contact"
            # A foe seen at the foot of the stairs holds the landing. The player arrives beside it, off the stairs.
            if (not returning and any(z < 0 for foe in turn.hostiles for _, _, z in foe.cells)
                    and (weapon := ready_weapon(turn, bow=False))):
                return weapon
            return Move(direction), "ascend" if returning else "descend"
        if returning and not turn.hostiles and avoid_hazards and memory.known_traps:
            if step := route_around_danger(turn, memory, stairs, avoid_hazards, avoid_traps=True):
                return step, MemoryReason.SEEK_STAIRS
        if step := route_around_danger(turn, memory, stairs, avoid_hazards):
            # After fleeing a hostile that just dropped out of sight, do not step straight back into its tile.
            if (not returning and not turn.hostiles and isinstance(step, Move)
                    and turn.tick < self.retreat_pursuit_until
                    and (dest := turn.cell_at(step.direction.offset)) is not None
                    and dest.key in self.hostile_cells_until
                    and dest.key not in stairs):
                return None
            return step, MemoryReason.SEEK_STAIRS
        if returning and (step := self._remembered_return_route(turn, avoid_hazards)):
            return step, MemoryReason.SEEK_STAIRS
        if not turn.hostiles:
            return self.search_stair_connection(turn, memory, stairs)
        return None

    def search_stair_connection(self, turn: Turn, memory: FloorMap, stairs: set[str],
                                *, limit: int = ORDINARY_WALL_SEARCHES) -> tuple[Action, str] | None:
        """Search where one opening could reconnect the route to a remembered staircase."""
        search = self.ready_search(turn)
        if turn.cell is None or search is None:
            return None
        sites = self.search_history.stair_connection_sites(memory, turn.cell.key, stairs, limit=limit)
        return self.search_at_sites(turn, memory, sites, search)

    def search_promising_site(self, turn: Turn, memory: FloorMap, *,
                              thorough: bool = False) -> tuple[Action, str] | None:
        """Search where the floor plan and earlier failures leave the best chance of a hidden door."""
        search = self.ready_search(turn)
        if any(turn.distance_to(foe) < DISTANT_FOE for foe in turn.hostiles):
            goal, health = self.search_goal, turn.health
            if goal is not None:
                healthy = health is not None and 10 * health.current >= 7 * health.maximum
                if (healthy and self.search_retreats[goal] >= MAX_SEARCH_RETREATS
                        and (step := self.step_past_distant_bodies(turn, memory))):
                    self.steps_since_search += 1
                    return step, "search"
                self.search_retreats[goal] += 1
            self.search_goal = None
            return None
        if search is None:
            return None
        if self.search_goal is not None and self.steps_since_search < MAX_SEARCH_APPROACH_STEPS:
            decision = self.search_at_sites(turn, memory, {self.search_goal}, search)
            if decision is None and turn.hostiles and (step := self.step_past_distant_bodies(turn, memory)):
                decision = step, "search"
            if decision:
                self.steps_since_search = 0 if isinstance(decision[0], UseAbility) else self.steps_since_search + 1
                return decision
        avoid = self.danger_until.keys() | self.hazard_sites | self.hostile_cells_until.keys()
        for _ in range(4):
            barred = {key for key, until in self.barred_search_sites.items() if turn.tick < until}
            site = (self.search_history.promising_site(turn, memory, avoid=avoid | self.dangers_since_search,
                                                       barred=barred, thorough=thorough)
                    or self.search_history.promising_site(turn, memory, avoid=avoid, barred=barred, thorough=thorough))
            if site is None:
                return None
            decision = self.search_at_sites(turn, memory, {site}, search, strict_safe=bool(self.danger_until))
            # A body in the way can turn the player back to other sites each time it comes into view.
            if decision is not None and self.steps_since_search < MAX_SEARCH_APPROACH_STEPS:
                self.steps_since_search = 0 if isinstance(decision[0], UseAbility) else self.steps_since_search + 1
                self.search_goal = site
                return decision
            self.steps_since_search = 0
            self.search_goal = None
            self.barred_search_sites[site] = turn.tick + BARRED_SITE_TICKS
        return None

    def step_past_distant_bodies(self, turn: Turn, memory: FloorMap) -> Move | None:
        """Walk on toward the search goal although a distant creature stands on the way, as it may well move."""
        avoid = self.hazard_sites | memory.known_traps
        ahead = {direction: memory.distance(cell.key, {self.search_goal}, avoid=avoid)
                 for direction in turn.walkable_directions
                 if (cell := turn.cell_at(direction.offset)) is not None and cell.key not in avoid}
        ahead = {direction: steps for direction, steps in ahead.items() if steps is not None}
        now = memory.distance(turn.cell.key, {self.search_goal}, avoid=avoid)
        if not ahead or now is None:
            return None
        best = min(ahead, key=lambda direction: ahead[direction])
        return Move(best) if ahead[best] < now else None

    def search_at_sites(self, turn: Turn, memory: FloorMap, sites: set[str],
                        search: UseAbility, *, strict_safe: bool = False) -> tuple[Action, str] | None:
        """Search here if eligible, otherwise approach an eligible site."""
        if turn.cell.key in sites:
            return search, "search"
        avoid = self.danger_until.keys() | self.hazard_sites
        if strict_safe or below_half_health(turn.health) or turn.tick < self.retreat_pursuit_until:
            strict_avoid = avoid | self.hostile_cells_until.keys()
            safe_sites = sites - strict_avoid
            if not safe_sites:
                return None
            if step := memory.toward(turn, safe_sites, avoid=strict_avoid):
                return step, "search"
            return None
        if step := route_around_danger(turn, memory, sites, avoid):
            return step, "search"
        return None

    def search(self, turn: Turn, memory: FloorMap, returning: bool, *,
               allow_unseen: bool = True, wall_limit: int = ORDINARY_WALL_SEARCHES,
               likely: Set[str] | None = None) -> tuple[Action, str] | None:
        if returning and (action := self.search_dead_end(turn, memory)):
            return action, "search"
        search = self.ready_search(turn)
        if search is None or turn.cell is None:
            return None
        avoid = self.danger_until.keys() | self.hazard_sites
        if self.danger_until or self.hostile_cells_until:
            strict_avoid = avoid | self.hostile_cells_until.keys()
            for sites in self.search_history.ranked_search_sites(
                turn, memory, returning=returning, allow_unseen=allow_unseen,
                wall_limit=wall_limit, avoid=strict_avoid, likely=likely,
            ):
                if decision := self.search_at_sites(turn, memory, sites, search, strict_safe=True):
                    return decision
        for sites in self.search_history.ranked_search_sites(
            turn, memory, returning=returning, allow_unseen=allow_unseen,
            wall_limit=wall_limit, avoid=avoid, likely=likely,
        ):
            if decision := self.search_at_sites(turn, memory, sites, search):
                return decision
        return None

    def estimated_journey_ticks(self, returning: bool) -> int:
        """Budget the shallower return legs and the round trips still ahead."""
        return self.travel_times.journey_ticks(self.depth, self.retrieval_depth, returning=returning)

    def respond_to_hunger(self, turn: Turn, memory: FloorMap, ground_items: tuple[GroundItem, ...],
                          *, can_forage: bool) -> tuple[Action, str] | None:
        if turn.hunger not in MEAL_HUNGER:
            return None
        if meal := choose_meal(turn, self.meals.gains):
            return UseItem(meal, ItemUse.EAT), "eat"
        reachable_food = (ground.item for ground in ground_items if ground.reachable and ground.item.category == "food")
        if meal := choose_meal(turn, self.meals.gains, candidates=reachable_food):
            return Pickup(meal), "take"
        if can_forage and (step := self.route_to_food(turn, memory)):
            return step, "forage"
        return None

    def route_to_food(self, turn: Turn, memory: FloorMap) -> Action | None:
        food_cells = remembered_item_destinations(turn, memory, lambda item: item.category == "food")
        if not food_cells:
            return None
        avoid = self.danger_until.keys() | self.supplies_guarded_until.keys() | self.hazard_sites
        if turn.hunger not in MEAL_HUNGER:
            avoid = avoid | self.food_guards.keys()
            safe_food = food_cells - avoid
            if not safe_food:
                return None
            return memory.toward(turn, safe_food, avoid=avoid)
        return route_around_danger(turn, memory, food_cells, avoid)

    def provision(self, turn: Turn, memory: FloorMap, returning: bool) -> tuple[Action, str] | None:
        nutrition = turn.nutrition
        if nutrition is None or turn.has_condition("rogue.levitation"):
            return None
        required = self.estimated_journey_ticks(returning)
        if nutrition.ticks_until_empty >= required:
            return None
        packed = estimate_carried_food(edible_items(turn), self.meals.gains)
        if packed.has_unmeasured_meals:
            return None
        if packed.spare_ticks_after_travel(nutrition, required) >= 0:
            return None
        if (self.broken_food_trips[self.depth] < MAX_BROKEN_FOOD_TRIPS
                and (step := self.route_to_food(turn, memory))):
            return step, "forage"
        if returning or self.depth >= self.retrieval_depth:
            return None
        if not self.food_scouts.can_explore(self.depth, turn):
            return None
        if ChartKind.FOOD in turn.supported_charts:
            if self.drawn_here(turn, ChartKind.FOOD):
                try:
                    food_chart = turn.chart(ChartKind.FOOD)
                except RuntimeError:
                    food_chart = None
                if food_chart is not None and not food_chart.marks:
                    self.food_scouts.finish(self.depth)
                    return None
            elif food_scroll := offered_item_use(turn, "item.scroll.food-detection", ItemUse.READ):
                return food_scroll, "detect_food"
        if not self.scouts_for_food:
            return None
        avoid = self.danger_until.keys() | self.hazard_sites
        if step := route_around_danger(turn, memory, memory.frontier, avoid, avoid_traps=True):
            return step, MemoryReason.SCOUT_FOR_FOOD
        return None

    def scroll_trial(self, turn: Turn, *, at_exit: bool = False) -> tuple[UseItem, MemoryReason] | None:
        scroll = self.scroll_trials.choose(turn, self.depth, at_exit=at_exit)
        if scroll is None:
            return None
        reason = MemoryReason.STUDY_SCROLL_AT_EXIT if at_exit else MemoryReason.TEST_UNKNOWN_MAGIC
        return UseItem(scroll, ItemUse.READ), reason

    def route_scroll(self, turn: Turn, memory: FloorMap, returning: bool) -> tuple[UseItem, str] | None:
        """When cut off from remembered upstairs, prefer mapping or a known teleport to a trial."""
        if mapping := self.map_scroll(turn):
            return mapping
        if returning and memory.stairs(Direction.UP):
            if teleport := offered_item_use(turn, "item.scroll.teleportation", ItemUse.READ):
                return teleport, "find_return_route"
        if (turn.hostiles or below_half_health(turn.health)
                or turn.tick < self.retreat_pursuit_until
                or (turn.cell is not None and turn.cell.key in self.danger_until)):
            return None
        return self.scroll_trial(turn)

    def stalled(self, turn: Turn, previous: Result | None) -> tuple[Action | None, str]:
        if (previous is None or not turn.can_cancel or len(turn.activities) != 1
                or turn.outcome_of(previous) is not ActivityPhase.QUEUED):
            return None, "readiness_timeout"
        if self.scroll_trials.pending and self.scroll_trials.pending.receipt == previous:
            return ActivityChoice.CANCEL, MemoryReason.CANCEL_STALLED_SCROLL
        if self.crossings.can_cancel(previous):
            return ActivityChoice.CANCEL, MemoryReason.CANCEL_STALLED_STAIR
        return None, "readiness_timeout"

    def _non_ward_ground_items(self, ground_items: tuple[GroundItem, ...]) -> tuple[GroundItem, ...]:
        """Exclude dropped scare-monster wards so picking them up does not crumble them."""
        wards = self.scare_wards.get(self.depth)
        if not wards:
            return ground_items
        return tuple(
            ground for ground in ground_items
            if not (
                ground.item.identity == SCARE_SCROLL
                and ground.cell is not None
                and ground.cell.key in wards
            )
        )

    def choose_pickup(self, turn: Turn, ground_items: tuple[GroundItem, ...], *, returning: bool) -> Item | None:
        return preferred_pickup(turn, self._non_ward_ground_items(ground_items), objective=self.objective, returning=returning)

    def paces_after_supplies(self, turn: Turn, decision: tuple[Action, str]) -> bool:
        """Leave loot alone for a while once it keeps dropping out of view and pulling the player back."""
        action, _ = decision
        if not isinstance(action, Move):
            return False
        ahead = turn.cell_at(action.direction.offset)
        if ahead is not None and self.recent_steps.count(ahead.key) >= PACING_VISITS:
            self.supplies_paused_until = turn.tick + SUPPLY_PAUSE_TICKS
        return turn.tick < self.supplies_paused_until

    def loot_goals(self, turn: Turn, ground_items: tuple[GroundItem, ...], returning: bool) -> LootGoals:
        if self.depth in XEROC_FLOORS:
            # A guised xeroc looks exactly like a mace and strikes whoever touches it. Real maces are far rarer there.
            ground_items = tuple(ground for ground in ground_items if ground.item.name != "mace")
        return loot_goals(turn, self._non_ward_ground_items(ground_items), returning=returning, objective=self.objective,
                          guarded=self.supplies_guarded_until.keys(), blocked_arrows=self.arrow_recovery.guards.keys())

    def light_dark_room(self, turn: Turn) -> tuple[Zap, MemoryReason] | None:
        if turn.cell is None or turn.cell.lit is not False or turn.hostiles:
            return None
        if turn.has_condition("rogue.blindness"):
            return None
        if self.depth not in self.attempted_room_light:
            for device in turn.devices:
                if (device.item.identity == "item.wand.wand-light" and device.activation is DeviceActivation.SELF_TARGET
                        and self.wand_trials.can_spend_charge(device)):
                    return Zap(device, None), MemoryReason.LIGHT_ROOM
        # Unknown SELF_TARGET wands are only wand-light or wand-drain-life; sample once safely when healthy.
        health = turn.health
        if (health is not None and health.current >= 20 and health.current * 5 >= health.maximum * 4
                and not self.carrying_objective(turn)):
            for device in turn.devices:
                if (device.item.identity is None and device.item.category == "wand"
                        and device.activation is DeviceActivation.SELF_TARGET
                        and self.wand_trials.can_spend_charge(device)
                        and trial_appearance(device.item) not in self.wand_trials.sampled):
                    return Zap(device, None), MemoryReason.TEST_UNKNOWN_DEVICE
        return None

    def can_lose_half_health(self, turn: Turn, foe: Creature) -> bool:
        health = turn.health
        return health is not None and 2 * self.opponents.damage_estimate(foe) >= health.current

    def _toward_useful_unexplored(self, turn: Turn, memory: FloorMap, *, avoid: Set[str] = frozenset()) -> Action | None:
        """Head for the unexplored edge that costs least to reach and lies closest to a room that may hold stairs.

        Once the way down is known, the nearest leftovers come first instead.
        """
        frontier = memory.frontier
        here = memory.coordinates(turn.cell.key) if turn.cell else None
        if here is not None and len(frontier) > 1:
            costs = memory.travel_costs(turn, avoid=avoid)
            reachable = frontier & costs.keys()
            if len(reachable) > 1:
                if charted := self.charted_distances(turn, memory, reachable):
                    extra = {key: charted.get(key, OFF_CHART_STEPS) for key in reachable}
                elif memory.stairs(Direction.DOWN):
                    extra = {key: -value for key, value in leftover_value(memory, reachable).items()}
                else:
                    beyond = frontier_scores(memory, here[0], reachable)
                    farthest = max(beyond.values(), default=0.0)
                    # An edge with more unknown sides shows more for the same walk.
                    extra = {key: FRONTIER_DISTANCE_WEIGHT * beyond.get(key, farthest) + len(memory.adjacent(key))
                             for key in reachable if beyond}
                if extra:
                    best = min(reachable, key=lambda key: (costs[key] / 10 + extra[key], key))
                    if step := memory.toward_avoiding_traps(turn, {best}, avoid=avoid):
                        return step
        return memory.toward(turn, frontier, avoid=avoid)

    @staticmethod
    def sweep_unvisited(turn: Turn, memory: FloorMap, *, avoid: Set[str] = frozenset()) -> Action | None:
        """Walk seen but unvisited squares beside walls, where a first close look can reveal a hidden door."""
        unvisited = {
            key for key, cell in memory.cells.items()
            if not cell.wall and key not in memory.visited
            and (not cell.lit or any(neighbor.wall for neighbor in memory.adjacent(key)))
        }
        return memory.toward(turn, unvisited, avoid=avoid) if unvisited else None

    def explore_before_descending(self, turn: Turn, memory: FloorMap) -> Action | None:
        """Finish mapping a floor whose monsters are easy prey, for the experience and supplies on it."""
        if (self.depth not in FULLY_EXPLORED_FLOORS or turn.hostiles or turn.nutrition is None
                or turn.has_condition("rogue.levitation") or not memory.stairs(Direction.DOWN)
                or turn.tick < self.retreat_pursuit_until or self.under_unseen_attack(turn)):
            return None
        health = turn.health
        if health is None or 10 * health.current < 7 * health.maximum:
            return None
        if self.short_of_food(turn):
            return None
        if turn.tick - self.map_grew_at[1] > FRUITLESS_EXPLORATION_TICKS:
            return None
        return self.explore_frontier(turn, memory)

    def explore_frontier(self, turn: Turn, memory: FloorMap) -> Action | None:
        avoid = self.danger_until.keys() | self.hostile_cells_until.keys() | self.dangers_since_growth | self.hazard_sites
        if self.opened_exploration_door and not turn.hostiles:
            doorway = {cell.key for cell in turn.visible_cells if cell.door and cell.door.open
                       and cell.door.target == self.opened_exploration_door and cell.key not in memory.visited}
            if step := memory.toward_avoiding_traps(turn, doorway, avoid=avoid, max_steps=1):
                return step
        step = self._toward_useful_unexplored(turn, memory, avoid=avoid)
        if step is None and avoid:
            if turn.tick < self.crossing_barred_until:
                return None
            if turn.cell and not turn.hostiles:
                self.crossings_since_growth[turn.cell.key] += 1
                if self.crossings_since_growth[turn.cell.key] > MAX_REPEATED_CROSSINGS:
                    self.crossings_since_growth.clear()
                    self.crossing_barred_until = turn.tick + BARRED_SITE_TICKS
                    return None
            # Avoid known holes and bait before crossing recent combat danger.
            if self.hazard_sites:
                step = self._toward_useful_unexplored(turn, memory, avoid=self.hazard_sites)
            if step is None:
                step = self._toward_useful_unexplored(turn, memory)
        elif isinstance(step, Move) and self.last_exploration_origin is not None:
            destination = turn.cell_at(step.direction.offset)
            if destination and destination.key == self.last_exploration_origin:
                # Only avoid doubling back when the whole detour is clear.
                blocked = avoid | {destination.key}
                detour = memory.toward_avoiding_traps(turn, memory.frontier, avoid=blocked, max_steps=3)
                step = detour or step
        if isinstance(step, Move) and turn.hostiles:
            return self.explore_around_pursuers(turn, memory, step)
        return step

    def explore_around_pursuers(self, turn: Turn, memory: FloorMap, step: Move) -> Move:
        threats = [foe for foe in turn.hostiles
                   if turn.distance_to(foe) == 2 and self.can_lose_half_health(turn, foe)]

        def closes_distance(direction: Direction) -> bool:
            return any(turn.distance_to(foe, from_offset=direction.offset) < 2 for foe in threats)

        if not closes_distance(step.direction):
            return step

        # Exclude every unsafe first step before looking for another frontier.
        avoid = set(self.danger_until) | self.hazard_sites
        for direction in turn.walkable_directions:
            cell = turn.cell_at(direction.offset)
            if (cell.trap or closes_distance(direction)
                    or any(turn.in_contact(foe, from_offset=direction.offset) for foe in turn.hostiles)):
                avoid.add(cell.key)
        detour = self._toward_useful_unexplored(turn, memory, avoid=avoid)
        return detour if isinstance(detour, Move) else step

    def explore(self, turn: Turn, memory: FloorMap, *, returning: bool) -> tuple[Action | None, str]:
        """Find a route when remembered stairs and supplies offer no next step."""
        if light := self.light_dark_room(turn):
            return light
        exit_direction = Direction.UP if returning else Direction.DOWN
        # Where only the way on matters, a map is worth most before the walking starts.
        if (not turn.hostiles and not memory.stairs(exit_direction)
                and (returning or self.depth not in FULLY_EXPLORED_FLOORS or self.short_of_food(turn))
                and (mapping := self.map_scroll(turn))):
            return mapping
        wall = junction_wall(turn)
        plan = self.floor_plans.get(self.depth)
        # A chart that has been placed shows every hidden door, so no other wall is worth trying.
        if (wall and not (plan and plan.placed and wall.key not in self.search_history.charted_entrances)
                and self.search_history.direct_wall_searches[wall.key] < ORDINARY_WALL_SEARCHES
                and not memory.stairs(exit_direction) and (ability := self.ready_search(turn))):
            return ability, "search"
        if action := self.explore_frontier(turn, memory):
            return action, MemoryReason.EXPLORE
        if not memory.stairs(exit_direction) and (mapping := self.map_scroll(turn)):
            return mapping
        here = memory.coordinates(turn.cell.key) if turn.cell else None
        # A teleport can leave the player sealed off from stairs already seen, which is no better than not knowing them.
        cut_off = turn.cell is None or memory.distance(turn.cell.key, memory.stairs(exit_direction)) is None
        if here is not None and not returning and cut_off:
            # A search can outlast the food. A starving player leaves the sealed area while it still can.
            if turn.hunger in URGENT_HUNGER and not turn.hostiles:
                if teleport := offered_item_use(turn, "item.scroll.teleportation", ItemUse.READ):
                    return teleport, "find_exit_route"
            if decision := self.search_promising_site(turn, memory):
                return decision
            if likely := hidden_doorway_walls(memory, here[0]):
                if decision := self.search(turn, memory, returning, allow_unseen=False,
                                           wall_limit=LIKELY_WALL_SEARCHES, likely=likely):
                    return decision
        scroll = self.route_scroll(turn, memory, returning)
        # Look further only while food is known to remain, as an open-ended search could otherwise never stop.
        fed = turn.nutrition is not None and turn.nutrition.reserve > -600
        if here is not None and not returning and cut_off and fed and scroll is None:
            if not turn.hostiles and (teleport := offered_item_use(turn, "item.scroll.teleportation", ItemUse.READ)):
                return teleport, "find_exit_route"
            if decision := self.search_promising_site(turn, memory, thorough=True):
                return decision
        if decision := self.search(turn, memory, returning, allow_unseen=scroll is None):
            return decision
        if scroll is not None:
            return scroll
        # A stairless arrival can leave the player on either leg without a known exit.
        if cut_off and not any(turn.in_contact(foe) for foe in turn.hostiles):
            if decision := self.search(turn, memory, returning, allow_unseen=False, wall_limit=6):
                return decision
            # Retry corridor dead ends before scanning overlooked wall faces.
            if turn.cell and (ability := self.ready_search(turn)):
                if not turn.hostiles:
                    ends = self.search_history.retry_dead_end_sites(memory)
                    if decision := self.search_at_sites(turn, memory, ends, ability):
                        return decision
                sites = self.search_history.overlooked_boundary_sites(memory, turn.cell.key)
                if decision := self.search_at_sites(turn, memory, sites, ability):
                    return decision
            # Escalate search passes while food remains rather than quitting healthy on a stubborn secret door.
            if turn.nutrition is not None and turn.nutrition.reserve > -600:
                if not turn.hostiles and (teleport := offered_item_use(turn, "item.scroll.teleportation", ItemUse.READ)):
                    return teleport, "find_exit_route"
                for limit in (9, 12, 16):
                    if turn.cell and (ability := self.ready_search(turn)):
                        if returning and (stairs := memory.stairs(Direction.UP)):
                            if decision := self.search_stair_connection(turn, memory, stairs, limit=limit):
                                return decision
                        if not turn.hostiles:
                            ends = self.search_history.retry_dead_end_sites(memory, max_searches=limit)
                            if decision := self.search_at_sites(turn, memory, ends, ability):
                                return decision
                    if decision := self.search(turn, memory, returning, allow_unseen=False, wall_limit=limit):
                        return decision
                    if turn.cell and (ability := self.ready_search(turn)):
                        sites = self.search_history.overlooked_boundary_sites(memory, turn.cell.key, limit=limit)
                        if decision := self.search_at_sites(turn, memory, sites, ability):
                            return decision
        if step := self.sweep_unvisited(turn, memory, avoid=self.hazard_sites):
            return step, MemoryReason.EXPLORE
        if turn.tick < self.retreat_pursuit_until or self.saw_hostile_recently(turn.tick):
            return Wait(), "hold_position"
        # Keep looking while there is any food. A wall that has resisted every pass can still hide a door.
        if turn.nutrition is not None and turn.nutrition.reserve > -600 and (ability := self.ready_search(turn)):
            # Search at the end of each walk. Asking for the next step there would only choose another walk.
            if self.walk_goal not in (None, turn.cell.key) and (step := self.walk_away(turn)):
                return step, "search"
            self.walk_away(turn)
            return ability, "search"
        return None, "no_disclosed_route"

    def should_cancel_paused(self, turn: Turn) -> bool:
        """Cancel a paused action only when a concrete non-melee survival or escape action is ready."""
        if not turn.can_cancel:
            return False
        if turn.hunger in URGENT_HUNGER and choose_meal(turn, self.meals.gains) is not None:
            return True
        if not turn.hostiles or self.on_scare_ward(turn):
            return False
        plan = self.plan_footwork(turn)
        if plan is not None:
            return plan.square is not None
        standing = self.stand_against_faster_foe(turn) is not None
        if not standing and self.outrun(turn) is not None:
            return True
        exposure = self.opponents.melee_exposure(turn)
        if exposure.healing_potion(turn) is not None:
            return True
        health = turn.health
        urgent = (
            exposure.needs_healing(health)
            or exposure.threatens(health, rounds=2)
            or len(exposure.foes) >= 2
        )
        if not urgent:
            return False
        if (
            self.shelter_on_ward(turn) is not None
            or offered_item_use(turn, "item.scroll.teleportation", ItemUse.READ) is not None
            or (any(turn.distance_to(foe) <= 2 for foe in turn.hostiles)
                and offered_item_use(turn, "item.scroll.hold-monster", ItemUse.READ) is not None)
            or self.aim_combat_wand(turn, exposure.foes, {"item.wand.wand-teleport-away"}) is not None
            or (exposure.foes and health is not None
                and self.counter_threat(turn, health.current, in_melee=True) is not None)
        ):
            return True
        if exposure.threatens(health, rounds=1):
            if (
                self.try_desperate_wand(turn, exposure.foes) is not None
                or (not self.scroll_trials.tried_in_encounter and self.scroll_trial(turn) is not None)
                or self.sample_unknown_potion(turn) is not None
            ):
                return True
        if not self.restrained(turn) and not standing:
            if self.retreat_to_stairs(turn, pressed=True) is not None:
                return True
            if escape := self.evade(turn):
                offset = escape[0].direction.offset
                if not (exposure.threatens(health, rounds=1)
                        and self.opponents.melee_exposure(turn, offset).threatens(health, rounds=1)):
                    return True
        return False

    def choose(self, turn: Turn) -> tuple[Action | None, str]:
        if turn.needs_identification and (prompt := turn.identification):
            return prompt.select(identification_target(turn, prompt.items)), "identify"
        if turn.can_resume:
            if self.should_cancel_paused(turn):
                return ActivityChoice.CANCEL, "cancel_for_survival"
            return ActivityChoice.RESUME, "resume"
        if not turn.can_act or turn.cell is None:
            return None, "busy"
        if self.pending_stair:
            return None, "uncertain_stair_landing"
        if turn.falling:
            return Wait(), "settle_fall"
        return self.choose_ready_action(turn)

    def choose_ready_action(self, turn: Turn) -> tuple[Action | None, str]:
        """Choose a gameplay action once prompts, interruptions and falling are handled."""
        decision = self.combat(turn)
        if decision:
            decision = self.ray_instead_of_blow(turn, decision)
        if (foe := turn.held_up_by) and (decision is None or isinstance(decision[0], Move | Wait)):
            # The server refuses every step from here, so the way down is through the creature.
            if foe in turn.hostiles and (attack := turn.attack(foe)):
                return attack, "strike_underfoot"
        if decision:
            action, _ = decision
            if not (isinstance(action, Move) and self.crossings.deferred_departure == (turn.cell.key, action.direction)):
                return decision
        if self.crossings.deferred_departure is not None:
            return Wait(), MemoryReason.WAIT_AFTER_CANCEL

        trapped = self.trapped(turn)
        if not trapped and self.holding_corridor(turn.cell, turn.tick) and turn.hunger not in URGENT_HUNGER:
            return Wait(), "hold_corridor"

        memory = self.maps[self.depth]
        hovering = turn.has_condition("rogue.levitation")
        ground_items = () if hovering else turn.ground_items
        if decision := self.respond_to_hunger(turn, memory, ground_items, can_forage=not hovering and not trapped):
            return decision

        returning = self.carrying_objective(turn)
        if item := self.choose_pickup(turn, ground_items, returning=returning):
            return Pickup(item), "take"
        if not returning and not hovering and not turn.hostiles and not trapped:
            if step := self.step_toward_objective(turn, memory):
                return step, "seek_objective"
        if not turn.hostiles and (decision := self.prepare(turn)):
            return decision
        if trapped:
            return self.respond_to_bear_trap(turn)
        if self.search_history.pending_search is not None:
            return Wait(), "await_search_result"
        loot = self.loot_goals(turn, ground_items, returning)
        if decision := route_to_loot(turn, memory, loot, self.danger_until.keys() | self.hazard_sites,
                                     guarded=self.supplies_guarded_until.keys(), recovery=self.arrow_recovery):
            if not self.paces_after_supplies(turn, decision):
                return decision
            self.arrow_recovery.proposed = None

        if not turn.hostiles and (decision := self.provision(turn, memory, returning)):
            return decision

        if not returning and (step := self.explore_before_descending(turn, memory)):
            return step, MemoryReason.EXPLORE
        if decision := self.follow_stairs(turn, memory, returning=returning):
            return decision

        if (not returning and not any(g.item.identity == self.objective for g in ground_items)
                and not below_half_health(turn.health)
                and turn.tick >= self.retreat_pursuit_until
                and (turn.cell is None or turn.cell.key not in self.danger_until)):
            if search := self.search_dead_end(turn, memory):
                return search, "search"
        return self.explore(turn, memory, returning=returning)


def __getattr__(name: str):
    """Support callers that imported runner functions from the original policy module."""
    if name in {"play", "trace_result"}:
        import rogue_runner
        return getattr(rogue_runner, name)
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
