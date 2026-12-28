"""Check the footwork planner's inputs and predictions against the published rules."""

from pathlib import Path
import sys
import tomllib
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
# The planner uses the pure Python client, which loads without the native extension.
sys.path.insert(0, str(ROOT / "crates/client-bot/python"))
from tor_client_bot import Direction, FloorMap, Move  # noqa: E402
from rogue_combat import MELEE_PROFILES, SPECIES_THREAT, OpponentHistory  # noqa: E402
from rogue_gear import _NORMAL_RING_RANKS  # noqa: E402
from rogue_layout import COLUMNS, ROWS, SLOT_HEIGHT, SLOT_WIDTH, frontier_scores, hidden_doorway_walls, mapped_rooms  # noqa: E402
from rogue_o_matic import DEFAULT_OBJECTIVE_IDENTITY  # noqa: E402
from rogue_player import Adventurer  # noqa: E402
from rogue_policy_fixture import cell, player_turn, tile  # noqa: E402
from rogue_tactics import ROOTED_TICKS, FoeClocks, FoeTiming, FootworkPlanner, Opponent, timing_for_speed  # noqa: E402


def catalog_species() -> dict[str, dict]:
    catalog = tomllib.loads((ROOT / "scenarios/rogue/catalog/creatures.toml").read_text("utf-8"))
    return {row["detection_appearance"]["name"]: row for row in catalog["creatures"]["species"].values()
            if "detection_appearance" in row}


def effective_speed(row: dict) -> int:
    """Natural Speed with the species' own constant modifiers."""
    bonuses = [modifier["op"]["value"] for modifier in row.get("modifiers", ())
               if modifier["scope"] == "always" and modifier["op"].get("attribute") == "speed"]
    return row["attributes"]["speed"] + sum(bonuses)


def natural_strikes(row: dict) -> tuple[tuple[int, int], ...]:
    dice = [component["amount"]["dice"]
            for strike in row.get("melee", {}).get("strikes", ())
            for effect in strike["on_success"] if effect["kind"] == "damage"
            for component in effect["damage"]["components"] if "dice" in component["amount"]]
    return tuple((roll["count"], roll["sides"]) for roll in dice)


def attack_bonus(row: dict, build: dict) -> int:
    """Governing attribute plus rank, which join a natural attack's check and its damage."""
    skill = row["melee"]["skill"]
    ranks = (skill in build["starting_skills"]) + sum(
        purchase["selection"].get("skill") == skill
        for hit_die in build["hit_dice"] for purchase in hit_die["purchases"])
    return row["attributes"][{"heavy_weaponry": "strength", "light_weaponry": "speed"}[skill]] + ranks


def racial_hit_dice(node) -> dict[str, int]:
    """Hit dice by creature name, from every actor and shared creature description in the catalog."""
    found = {}
    if isinstance(node, dict):
        if "species" in node and "hit_dice" in node and "name" in node:
            found[node["name"]] = len(node["hit_dice"])
        node = list(node.values())
    if isinstance(node, list):
        for child in node:
            found.update(racial_hit_dice(child))
    return found


class SpeciesTableTests(unittest.TestCase):
    def test_species_speeds_match_the_catalog(self):
        species = catalog_species()
        for name, threat in SPECIES_THREAT.items():
            with self.subTest(name=name):
                self.assertEqual(threat.speed, effective_speed(species[name]))

    def test_natural_attack_timing_matches_the_catalog(self):
        species = catalog_species()
        for name, threat in SPECIES_THREAT.items():
            with self.subTest(name=name):
                melee, scale = species[name]["melee"], 5 + effective_speed(species[name])
                timing = timing_for_speed(threat.speed, quick=threat.quick)
                self.assertAlmostEqual(timing.wind_up, melee["wind_up"] * 5 / scale, delta=1)
                self.assertAlmostEqual(timing.recovery, melee["recovery"] * 5 / scale, delta=1.5)

    def test_strikes_and_hit_dice_match_the_catalog(self):
        species = catalog_species()
        rules = tomllib.loads((ROOT / "crates/simulation/data/default-ruleset.toml").read_text("utf-8"))
        dice = {row["id"]: row["health_die"] for row in rules["creature_types"]}
        actors = tomllib.loads((ROOT / "scenarios/rogue/catalog/actors.toml").read_text("utf-8"))
        hit_dice = racial_hit_dice(actors)
        builds = {row["creature"]["name"]: row["creature"] for row in actors["actors"].values()}
        for name, profile in MELEE_PROFILES.items():
            with self.subTest(name=name):
                self.assertEqual(profile.strikes, natural_strikes(species[name]))
                self.assertEqual(profile.hit_dice, hit_dice[name])
                self.assertEqual(profile.health_die, dice[species[name]["kind"]])
                if profile.strikes:
                    self.assertEqual(profile.attack, attack_bonus(species[name], builds[name]))

    def test_attacks_to_kill_agree_with_the_arena_encounter_study(self):
        # Landed blows measured per kill at each species' typical depth (docs/plans/rogue-tuning.md).
        for name, depth, blows in (("orc", 9, 1.05), ("troll", 18, 3.9), ("vampire", 24, 5.2),
                                   ("griffin", 25, 7.9), ("jabberwock", 26, 6.8)):
            with self.subTest(name=name):
                foe = SimpleNamespace(name=name, injury=None)
                self.assertAlmostEqual(OpponentHistory().attacks_to_kill(foe, 1.0, depth=depth), blows, delta=1)


STRIKE = {"id": "basic_melee", "name": "Strike", "basic_attack": True, "target_kind": "actor",
          "reach": {"kind": "melee"}, "cooldown_remaining": 0, "cost": None}


def open_floor(radius=4):
    return [tile(x, y) for x in range(-radius, radius + 1) for y in range(-radius, radius + 1)]


def creature(name, x, y=0, *, target=None):
    return {"id": target or name, "name": name, "position": {"x": x, "y": y, "z": 0}}


def seen(cells, foes=(), **observation):
    return player_turn(cells, actors=foes, hostiles=[foe["id"] for foe in foes], abilities=[STRIKE], **observation)


def memory_of(cells) -> FloorMap:
    memory = FloorMap()
    memory.observe(player_turn(cells))
    return memory


# Planner fixtures: foes slower than, as quick as and quicker than a 72-tick attack.
SLOW, EVEN, FAST = FoeTiming(112, 84, 84), FoeTiming(100, 72, 72), FoeTiming(91, 63, 63)


class FootworkPlannerTests(unittest.TestCase):
    def plan(self, timing, *, step=100, attack=72, cells=None, ready=0, mobile=True, foe="1,0"):
        planner = FootworkPlanner(memory_of(cells or open_floor()), step_ticks=step, attack_ticks=attack)
        opponents = (Opponent(timing, 5.0, mobile=mobile),)
        return planner.cheapest_exchange("0,0", ((foe, ready),), opponents)

    def test_published_pace_scales_with_speed_but_attack_tempo_does_not(self):
        self.assertEqual(timing_for_speed(0), (125, 43, 29))
        self.assertEqual(timing_for_speed(2), (100, 43, 29))
        self.assertEqual(timing_for_speed(3, quick=True), (91, 15, 58))

    def test_a_foe_at_the_catalog_tempo_gives_no_free_blows(self):
        slow, steady = self.plan(SLOW), self.plan(timing_for_speed(2))
        self.assertGreater(steady.harm / steady.attacks, 2 * slow.harm / slow.attacks)

    def test_a_slow_foe_is_struck_from_each_new_square_without_reply(self):
        plan = self.plan(SLOW)
        self.assertGreaterEqual(plan.attacks, 8)
        self.assertLess(plan.harm / plan.attacks, 0.7)

    def test_a_foe_as_fast_as_the_player_costs_more_than_a_slow_one(self):
        slow, fast = self.plan(SLOW), self.plan(FAST)
        self.assertGreater(fast.harm / fast.attacks, 2 * slow.harm / slow.attacks)

    def test_extra_player_speed_escapes_the_reply_of_a_fast_foe(self):
        ordinary, quick = self.plan(EVEN), self.plan(EVEN, step=84, attack=57)
        self.assertLess(quick.harm / quick.attacks, 0.5 * ordinary.harm / ordinary.attacks)

    def test_a_boxed_in_player_can_only_trade_blows(self):
        cells = [tile(0, 0), tile(1, 0), tile(2, 0), tile(-1, 0, wall=True), tile(0, -1, wall=True),
                 tile(0, 1, wall=True)]
        plan = self.plan(SLOW, cells=cells)
        self.assertIsNone(plan.square)
        self.assertGreater(plan.harm, 10)

    def test_no_exchange_is_planned_for_a_foe_that_cannot_come_within_reach(self):
        cells = [tile(0, 0), tile(1, 0, wall=True), tile(2, 0)]
        self.assertIsNone(self.plan(SLOW, cells=cells, foe="2,0"))


class FoeClockTests(unittest.TestCase):
    def observe(self, clocks, foe, tick, strikers=()):
        turn = seen(open_floor(), [foe], tick=tick)
        clocks.observe(turn, set(strikers), lambda _: SLOW)
        return turn.hostiles[0]

    def test_a_foe_that_stays_put_beside_the_player_is_rooted_whatever_it_is_called(self):
        clocks = FoeClocks()
        self.observe(clocks, creature("centaur", 2), 0)
        foe = self.observe(clocks, creature("yeti", 2, target="centaur"), ROOTED_TICKS)
        self.assertTrue(clocks.is_rooted(foe, ROOTED_TICKS))
        moved = self.observe(clocks, creature("yeti", 3, target="centaur"), ROOTED_TICKS + 100)
        self.assertFalse(clocks.is_rooted(moved, ROOTED_TICKS + 100))

    def test_a_distant_sleeper_is_not_called_rooted(self):
        clocks = FoeClocks()
        self.observe(clocks, creature("troll", 4), 0)
        foe = self.observe(clocks, creature("troll", 4), ROOTED_TICKS)
        self.assertFalse(clocks.is_rooted(foe, ROOTED_TICKS))

    def test_a_foe_lost_in_the_dark_still_counts_as_a_pursuer_for_a_moment(self):
        clocks = FoeClocks()
        self.observe(clocks, creature("troll", 1), 0)
        clocks.observe(seen([tile(0, 0), tile(-1, 0)], tick=100), set(), lambda _: SLOW)
        self.assertEqual([row.cell for row in clocks.unseen_pursuers(100)], ["1,0"])
        clocks.observe(seen([tile(0, 0), tile(-1, 0)], tick=1000), set(), lambda _: SLOW)
        self.assertEqual(clocks.unseen_pursuers(1000), [])

    def test_leaving_the_floor_forgets_the_foes_on_it(self):
        clocks = FoeClocks()
        self.observe(clocks, creature("troll", 1), 0)
        clocks.left_floor()
        clocks.observe(seen([tile(5, 5)], tick=100), set(), lambda _: SLOW)
        self.assertEqual(clocks.unseen_pursuers(100), [])


class FootworkPolicyTests(unittest.TestCase):
    def player(self, depth=10):
        return Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=depth)

    def test_steps_clear_of_a_ready_foe_and_strikes_when_it_arrives(self):
        player = self.player()
        turn = seen(open_floor(), [creature("quagga", 1)], combat={"hp": 60, "max_hp": 60})
        player.observe(turn)
        action, reason = player.choose(turn)
        self.assertIn(reason, ("melee", "step_clear"))
        if reason == "step_clear":
            self.assertFalse(turn.in_contact(turn.hostiles[0], from_offset=action.direction.offset))

    def test_trades_blows_with_a_flytrap_that_cannot_follow(self):
        player = self.player()
        turn = seen(open_floor(), [creature("venus flytrap", 1)], combat={"hp": 60, "max_hp": 60})
        player.observe(turn)
        self.assertEqual(player.choose(turn), (turn.attack(turn.hostiles[0]), "melee"))

    def test_closes_with_a_foe_that_keeps_blocking_one_square(self):
        player = self.player()
        hall = [tile(x, 0) for x in range(-3, 5)] + [tile(x, y, wall=True) for x in range(-3, 5) for y in (-1, 1)]
        health = {"hp": 60, "max_hp": 60}
        player.observe(seen(hall, [creature("centaur", 2)], combat=health, tick=0))
        turn = seen(hall, [creature("centaur", 2)], combat=health, tick=ROOTED_TICKS)
        player.observe(turn)
        action, reason = player.choose(turn)
        self.assertEqual((action.direction.offset, reason), ((1, 0, 0), "engage_blocker"))

    def test_the_objective_carrier_leaves_by_the_stairs_underfoot_instead_of_fighting(self):
        cells = [cell for cell in open_floor() if cell["key"] != "0,0"] + [{**tile(0, 0), "stairs_up": True}]
        for identity, expected in ((DEFAULT_OBJECTIVE_IDENTITY, "retreat_upstairs"), ("item.amulet.other", None)):
            with self.subTest(identity=identity):
                prize = {"id": "prize", "name": "prize", "class": "amulet", "identity": identity, "quantity": 1,
                         "identified": True}
                player = self.player()
                turn = seen(cells, [creature("quagga", 1)], combat={"hp": 60, "max_hp": 60}, inventory=[prize])
                player.observe(turn)
                action, reason = player.choose(turn)
                self.assertEqual(reason == "retreat_upstairs", expected is not None, (action, reason))

    def test_a_weak_player_eats_before_fighting_on(self):
        ration = {"id": "ration", "name": "ration", "class": "food", "identity": "item.food.ration", "quantity": 1,
                  "identified": True}
        for health, eats in ((60, True), (3, False)):
            with self.subTest(health=health):
                player = self.player()
                turn = seen(open_floor(), [creature("yeti", 1)], combat={"hp": health, "max_hp": 60},
                            inventory=[ration], stats={"nutrition": {"hunger": "weak"}},
                            interactions={"inventory": [{"item": "ration", "edible": True}]})
                self.assertEqual(turn.hunger, "weak")
                player.observe(turn)
                self.assertEqual(player.choose(turn)[1] == "eat", eats)

    def test_a_ring_of_dexterity_is_worth_more_than_slow_digestion(self):
        self.assertGreater(_NORMAL_RING_RANKS["item.ring.ring-dexterity"],
                           _NORMAL_RING_RANKS["item.ring.ring-slow-digestion"])

    def test_an_unseen_attack_in_a_dead_end_does_not_return_to_searching(self):
        player = self.player(depth=19)
        pocket = [tile(x, 0) for x in range(0, 7)] + [tile(x, y, wall=True) for x in range(0, 7) for y in (-1, 1)]
        pocket.append(tile(-1, 0, wall=True))
        turn = seen(pocket, tick=1000, combat={"hp": 30, "max_hp": 60})
        player.observe(turn)
        player.maps[19].visited.update(cell.key for cell in turn.visible_cells)
        player.last_unseen_attack = turn.cell.key, 900
        player.danger_until.update({f"{x},0": 5000 for x in range(3)})
        action, reason = player.choose(turn)
        self.assertEqual((action.direction.offset, reason), ((1, 0, 0), "evade_unseen_attack"))

    def test_a_refused_step_is_avoided_for_a_while(self):
        player = self.player()
        turn = seen(open_floor(), tick=100)
        player.observe(turn)
        step = next(Move(direction) for direction in turn.walkable_directions)
        player.step_refused(turn, step)
        self.assertGreater(player.danger_until[turn.cell_at(step.direction.offset).key], 100)


class FloorClearingTests(unittest.TestCase):
    """When the player maps a whole floor, and when it stops spending time on one."""

    nutrition = {"kind": "required", "maximum": 2000, "unit_ticks": 100, "elapsed": 0, "hunger": "nourished"}

    def turn(self, x=0, *, tick=0, reserve=1200, hp=20, ground=(), length=5):
        # A corridor with the way down at 0,0 and an unexplored end four squares east.
        cells = [cell(f"{at},0", at - x, 0, down=at == 0) for at in range(length)]
        return player_turn(cells, tick=tick, ground=ground, combat={"hp": hp, "max_hp": 20},
                           stats={"nutrition": dict(self.nutrition, reserve=reserve)})

    def choose(self, turn, *, depth=6, player=None):
        player = player or Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=depth)
        player.observe(turn)
        return player.choose(turn)

    def test_a_healthy_fed_player_maps_a_middle_floor_before_descending(self):
        explore, descend = (Move(Direction.EAST), "explore"), (Move(Direction.DOWN), "descend")
        for case, depth, changes, expected in (
            ("middle floor", 6, {}, explore),
            ("last cheap floor", 14, {}, explore),
            ("dangerous floor", 15, {}, descend),
            ("just enough food", 6, {"reserve": 700}, explore),
            ("too little food", 6, {"reserve": 699}, descend),
            ("healthy enough", 6, {"hp": 14}, explore),
        ):
            with self.subTest(case=case):
                self.assertEqual(self.choose(self.turn(**changes), depth=depth), expected)

    def test_exploration_ends_when_the_map_has_stopped_growing(self):
        player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=6)
        self.assertEqual(self.choose(self.turn(tick=100), player=player)[1], "explore")
        self.assertEqual(self.choose(self.turn(tick=12_100), player=player)[1], "explore")
        self.assertEqual(self.choose(self.turn(tick=12_101), player=player)[1], "descend")

    def test_a_square_that_leaves_and_reenters_the_map_does_not_count_as_growth(self):
        player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=6)
        player.observe(self.turn(tick=100))
        del player.maps[6].cells["4,0"]
        for tick, length in ((200, 4), (300, 5)):
            player.observe(self.turn(tick=tick, length=length))
            self.assertEqual(player.map_grew_at, ((6, 5), 100))
        player.observe(self.turn(tick=400, length=6))
        self.assertEqual(player.map_grew_at, ((6, 6), 400))

    def test_supplies_that_keep_slipping_out_of_view_are_left_alone(self):
        potion = {"id": "vial", "class": "potion", "name": "blue potion", "quantity": 1, "identified": False}
        ground = [{"item": potion, "reachable": False, "position": {"x": 2, "y": 0, "z": 0}}]
        player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=6)
        turn = self.turn(tick=100, ground=ground)
        self.assertEqual(self.choose(turn, player=player), (Move(Direction.EAST), "seek_supplies"))
        player.recent_steps.extend(["0,0", "1,0"] * 3)
        self.assertNotEqual(self.choose(turn, player=player)[1], "seek_supplies")
        player.recent_steps.clear()
        self.assertNotEqual(self.choose(self.turn(tick=5_099, ground=ground), player=player)[1], "seek_supplies")
        self.assertEqual(self.choose(self.turn(tick=5_100, ground=ground), player=player)[1], "seek_supplies")


class UnseenBodyTests(unittest.TestCase):
    """The server discloses a body felt in the next square with no name and no attitude."""

    attack = {"id": "basic_melee", "name": "Attack", "basic_attack": True, "cost": None, "cooldown_remaining": 0,
              "target_kind": "actor", "reach": {"kind": "melee"}}

    def choose(self, *, name="", hp=20, at=1, depth=18, inventory=(), struck=False):
        body = {"id": "body", "name": name, "position": {"x": at, "y": 0, "z": 0}}
        turn = player_turn([tile(x, 0) for x in range(-2, 4)], actors=[body], abilities=[self.attack],
                           inventory=inventory, combat={"hp": hp, "max_hp": 20})
        player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=depth)
        player.observe(turn)
        if struck:
            player.last_unseen_attack = turn.cell.key, turn.tick
        return player.choose(turn)

    def test_a_healthy_player_strikes_a_body_it_can_feel(self):
        action, reason = self.choose()
        self.assertEqual((action.target.target, reason), ("body", "strike_unseen"))
        self.assertEqual(self.choose(hp=12)[1], "strike_unseen")

    def test_an_attacker_is_revealed_before_it_is_struck(self):
        reveal = object()
        with patch("rogue_player.reveal_unseen_attacker", return_value=reveal):
            self.assertEqual(self.choose()[1], "strike_unseen")
            self.assertEqual(self.choose(struck=True), (reveal, "reveal_attacker"))

    def test_other_bodies_and_an_injured_or_laden_player_are_left_out(self):
        amulet = {"id": "goal", "identity": DEFAULT_OBJECTIVE_IDENTITY, "name": "Amulet", "class": "amulet",
                  "identified": True, "quantity": 1}
        for case, changes in (("named", {"name": "shopkeeper"}), ("out of reach", {"at": 2}), ("injured", {"hp": 11}),
                              ("carrying the objective", {"inventory": [amulet]})):
            with self.subTest(case=case):
                self.assertNotEqual(self.choose(**changes)[1], "strike_unseen")


class LayoutTests(unittest.TestCase):
    def room(self, left, top, width, height, *, stairs=False):
        cells = [tile(x, y, wall=x in (left, left + width - 1) or y in (top, top + height - 1))
                 for x in range(left, left + width) for y in range(top, top + height)]
        if stairs:
            next(cell for cell in cells if not cell["wall"])["stairs_up"] = True
        return cells

    def test_slot_grid_matches_the_scenario(self):
        scenario = tomllib.loads((ROOT / "scenarios/rogue/scenario.toml").read_text("utf-8"))
        dungeon = scenario["procedural_worlds"]["dungeon"]
        self.assertEqual((dungeon["grid"], dungeon["size"][:2]), ([COLUMNS, ROWS], [SLOT_WIDTH, SLOT_HEIGHT]))
        self.assertTrue(dungeon["distinct_stair_rooms"])

    def test_corridors_are_not_mistaken_for_rooms(self):
        cells = self.room(-3, -2, 8, 5) + [tile(5 + x, 0) for x in range(6)]
        room, = mapped_rooms(memory_of(cells), 0)
        self.assertEqual((room.west, room.north, room.east, room.south), (-2, -1, 3, 1))

    def test_hidden_doors_are_sought_toward_slots_without_a_room(self):
        # A room in the north-west corner of a floor whose full extent is known from a wall in the far corner.
        cells = [*self.room(0, 0, 10, 6, stairs=True), tile(77, 20, wall=True)]
        memory = memory_of([{**cell, "position": {**cell["position"], "x": cell["position"]["x"] - 1,
                                                  "y": cell["position"]["y"] - 1}} for cell in cells])
        walls = {memory.coordinates(key)[1:] for key in hidden_doorway_walls(memory, 0)}
        self.assertTrue(any(x == 8 for x, _ in walls))
        self.assertTrue(any(y == 4 for _, y in walls))
        self.assertFalse(any(x == -1 or y == -1 for x, y in walls))

    def test_an_explored_room_is_searched_along_its_likely_walls_first(self):
        # The room sits in the north-west corner, so its west and north walls cannot hide a door.
        cells = [*self.room(0, 0, 9, 5), tile(77, 20, wall=True)]
        cells = [{**cell, "position": {**cell["position"], "x": cell["position"]["x"] - 1,
                                       "y": cell["position"]["y"] - 1}} for cell in cells]
        ability = {"id": "rogue.search", "name": "Search", "basic_attack": False, "target_kind": "self_only",
                   "reach": {"kind": "self_only"}, "cooldown_remaining": 0, "cost": None}
        turn = player_turn(cells, abilities=[ability])
        player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY)
        player.observe(turn)
        memory = player.maps[1]
        memory.visited.update(memory.cells)
        likely = hidden_doorway_walls(memory, 0)
        player.search_history.wall_searches.update({key: 3 for key, cell in memory.cells.items() if cell.wall})
        action, reason = player.choose(turn)
        self.assertEqual(reason, "search")
        self.assertIsInstance(action, Move)
        x, y = action.direction.offset[:2]
        self.assertTrue(x > 0 or y > 0, (action, sorted(memory.coordinates(key)[1:] for key in likely)))

    def test_frontiers_near_an_unmapped_slot_score_better(self):
        cells = [*self.room(0, 0, 10, 6, stairs=True), tile(77, 20, wall=True)]
        memory = memory_of([{**cell, "position": {**cell["position"], "x": cell["position"]["x"] - 1,
                                                  "y": cell["position"]["y"] - 1}} for cell in cells])
        scores = frontier_scores(memory, 0, {"1,1", "8,4"})
        self.assertLess(scores["8,4"], scores["1,1"])


if __name__ == "__main__":
    unittest.main()
