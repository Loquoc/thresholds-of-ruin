"""Check the footwork planner's inputs and predictions against the published rules."""

from itertools import product
from pathlib import Path
import sys
import tomllib
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
# The planner uses the pure Python client, which loads without the native extension.
sys.path.insert(0, str(ROOT / "crates/client-bot/python"))
from tor_client_bot import ChartKind, CombatReport, Direction, FloorMap, Move, Wait  # noqa: E402
from rogue_combat import MELEE_PROFILES, SPECIES_THREAT, OpponentHistory  # noqa: E402
from rogue_gear import _NORMAL_RING_RANKS  # noqa: E402
from rogue_layout import (COLUMNS, LONE_REMNANT_VALUE, ROWS, SLOT_HEIGHT, SLOT_WIDTH, corridor_bends,  # noqa: E402
                          doorway_weights, frontier_scores, hidden_doorway_walls, leftover_value, mapped_rooms)
from rogue_o_matic import DEFAULT_OBJECTIVE_IDENTITY  # noqa: E402
from rogue_player import HIT_CHANCE_DEEP, Adventurer  # noqa: E402
from rogue_policy_fixture import cell, player_turn, tile  # noqa: E402
from rogue_search import FIND_CHANCES, FloorPlan, SearchCoverage, SearchHistory, visit_value  # noqa: E402
from rogue_tactics import ROOTED_TICKS, FoeClocks, FoeTiming, FootworkPlanner, Opponent, _Foe, timing_for_speed  # noqa: E402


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

NUTRITION = {"kind": "required", "maximum": 2000, "unit_ticks": 100, "elapsed": 0, "hunger": "nourished"}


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

    def test_every_species_walks_at_the_published_pace(self):
        # The walking rule in docs/reference/combat.md, in feet per Move of 2,500 / feet ticks a step.
        published = {0: 125, 2: 100, 3: 91, 5: 72}
        for name, threat in SPECIES_THREAT.items():
            with self.subTest(name=name):
                self.assertEqual(timing_for_speed(threat.speed).step, published[threat.speed])

    def test_a_rattlesnake_lands_its_bite_fifteen_ticks_after_the_player_stops(self):
        planner = FootworkPlanner(memory_of(open_floor()))
        snake = (Opponent(timing_for_speed(5), 5.0),)
        # Measured on the server: it catches up 72 ticks into the player's step and needs 43 more to strike.
        chasing, harm = planner._advance((_Foe("1,0", 0),), snake, "-1,0", 100, moved_from="0,0")
        self.assertEqual((chasing, harm), ((_Foe("0,0", -28),), 0))
        self.assertEqual(planner._advance(chasing, snake, "-1,0", 14, moved_from=None)[1], 0)
        self.assertEqual(planner._advance(chasing, snake, "-1,0", 16, moved_from=None)[1], 5.0)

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

    def test_a_foe_that_follows_by_the_stairs_has_only_just_arrived(self):
        clocks = FoeClocks()
        upstairs = creature("troll", 1)
        upstairs["position"]["z"] = 16
        clocks.observe(seen(open_floor(), [upstairs], tick=0), set(), lambda _: SLOW)
        foe = self.observe(clocks, creature("troll", 1), 142)
        # It could not start winding up before taking the 112-tick step that brought it here.
        self.assertEqual(clocks.ready_in(foe, 142), -30)

    def test_a_foe_seen_on_an_undisclosed_square_of_this_floor_did_not_come_by_the_stairs(self):
        clocks = FoeClocks()
        clocks.observe(seen(open_floor(), [creature("troll", 6)], tick=0), set(), lambda _: SLOW)
        foe = self.observe(clocks, creature("troll", 1), 142)
        # The player's light may have reached it where it stood, so it could have been winding up all along.
        self.assertEqual(clocks.ready_in(foe, 142), -142)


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

    def test_a_fallen_foe_strikes_no_more_in_the_price_of_a_fight(self):
        # The nearest falls first. Each foe strikes until its own fall, so the order of unequal foes matters.
        for species in (("orc",), ("orc", "orc"), ("hobgoblin", "troll"), ("troll", "hobgoblin"), ("orc", "orc", "orc")):
            with self.subTest(species=species):
                player = self.player()
                foes = [creature(name, x, target=name + str(x)) for name, x in zip(species, (1, -2, 3))]
                turn = seen(open_floor(), foes, combat={"hp": 60, "max_hp": 60})
                player.observe(turn)
                player.approaching = {foe.target for foe in turn.hostiles}
                fight = player.engagement(turn)
                self.assertEqual(len(fight.opponents), len(species))
                taken = elapsed = 0.0
                for foe in sorted(turn.hostiles, key=turn.distance_to):
                    elapsed += player.opponents.attacks_to_kill(foe, HIT_CHANCE_DEEP, depth=10)
                    taken += elapsed * player.opponents.expected_harm(foe, depth=10)
                self.assertAlmostEqual(fight.attacks_needed * sum(foe.harm for foe in fight.opponents), taken)

    def test_a_hurt_player_walks_on_from_a_follower_when_little_of_the_floor_is_known(self):
        health = {"hp": 7, "max_hp": 16}
        stats = {"nutrition": dict(NUTRITION, reserve=1000)}
        for radius in (1, 2, 4):
            with self.subTest(radius=radius):
                player = self.player(depth=3)
                upstairs = creature("hobgoblin", 0)
                upstairs["position"]["z"] = 16
                player.observe(seen(open_floor(radius), [upstairs], tick=0, combat=health, stats=stats))
                turn = seen(open_floor(radius), [creature("hobgoblin", -1)], tick=100, combat=health, stats=stats)
                player.observe(turn)
                action, reason = player.choose(turn)
                self.assertEqual(reason, "outrun")
                self.assertFalse(turn.in_contact(turn.hostiles[0], from_offset=action.direction.offset))

    def test_a_hurt_player_stands_against_a_foe_that_did_not_come_by_the_stairs(self):
        player = self.player(depth=3)
        turn = seen(open_floor(1), [creature("hobgoblin", -1)], tick=100, combat={"hp": 7, "max_hp": 16},
                    stats={"nutrition": dict(NUTRITION, reserve=1000)})
        player.observe(turn)
        self.assertEqual(player.choose(turn), (turn.attack(turn.hostiles[0]), "melee"))

    def test_a_hurt_player_still_stands_where_walking_on_leads_nowhere(self):
        room = [tile(x, 0) for x in (-1, 0, 1)]
        room += [tile(x, y, wall=True) for x in range(-2, 3) for y in (-1, 0, 1) if (x, y) not in ((-1, 0), (0, 0), (1, 0))]
        player = self.player(depth=3)
        upstairs = creature("hobgoblin", 0)
        upstairs["position"]["z"] = 16
        player.observe(seen(room, [upstairs], tick=0, combat={"hp": 7, "max_hp": 16}))
        turn = seen(room, [creature("hobgoblin", -1)], tick=100, combat={"hp": 7, "max_hp": 16})
        player.observe(turn)
        self.assertEqual(player.choose(turn), (turn.attack(turn.hostiles[0]), "melee"))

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

    def test_walks_up_to_a_distant_foe_that_has_long_closed_the_only_way_to_the_stairs(self):
        hall = [cell(f"{x},0", x, down=x == 9) for x in range(-3, 10)]
        walls = [tile(x, y, wall=True) for x in range(-3, 10) for y in (-1, 1)]
        detour = [row for row in walls if row["position"]["y"] != 1 or not 4 <= row["position"]["x"] <= 8]
        detour += [tile(x, 1) for x in range(4, 9)]
        for name, cells, health, waited, engages in (
                ("blocked", hall + walls, 100, 5_000, True),
                ("seen again too soon", hall + walls, 100, 4_900, False),
                ("a way around", hall + detour, 100, 5_000, False),
                ("too costly", hall + walls, 25, 5_000, False)):
            with self.subTest(name):
                player = self.player(depth=18)
                vitals = {"hp": health, "max_hp": health}
                foe = creature("troll", 6)
                player.observe(seen(cells, [foe], combat=vitals, tick=0))
                turn = seen(cells, [foe], combat=vitals, tick=waited)
                player.observe(turn)
                action, reason = player.choose(turn)
                self.assertEqual(reason == "engage_blocker", engages, reason)
                if engages:
                    self.assertEqual(action, Move(Direction.EAST))

    def test_walks_up_to_a_parked_foe_only_when_it_would_then_fight(self):
        hall = [tile(x, 0) for x in range(-3, 5)] + [tile(x, y, wall=True) for x in range(-3, 5) for y in (-1, 1)]
        for health, engages in ((100, True), (25, False)):
            with self.subTest(health=health):
                player = self.player(depth=18)
                vitals = {"hp": health, "max_hp": health}
                player.observe(seen(hall, [creature("troll", 2)], combat=vitals, tick=0))
                turn = seen(hall, [creature("troll", 2)], combat=vitals, tick=ROOTED_TICKS)
                player.observe(turn)
                self.assertEqual(player.approach_blocker(turn) is not None, engages)
                beside = seen(hall, [creature("troll", 1)], combat=vitals, tick=ROOTED_TICKS + 100)
                player.observe(beside)
                with patch.object(player.foe_clocks, "is_rooted", return_value=True):
                    self.assertEqual(player.plan_footwork(beside) is not None, engages)

    def test_a_player_pinned_between_strong_foes_uses_its_magic_while_still_healthy(self):
        hall = [tile(x, 0) for x in range(-12, 13)]
        hall += [tile(x, y, wall=True) for x in range(-12, 13) for y in (-1, 1)]
        wand = {"id": "wand", "name": "oak staff", "class": "wand", "quantity": 1, "identified": False}
        teleport = {"id": "scroll", "name": "scroll", "class": "scroll", "quantity": 1, "identified": True,
                    "identity": "item.scroll.teleportation"}
        offers = {"inventory": [{"item": "wand", "zappable": True, "device_activation": "direction"},
                                {"item": "scroll", "readable": True}]}
        # The first foe stands ahead and the second behind. Health is full in every case.
        for foes, places, items, expected in (
                (("griffin", "vampire"), (1, -1), (wand,), "test_unknown_device"),
                (("griffin", "vampire"), (1, -1), (wand, teleport), "escape_pursuit"),
                (("griffin", "vampire"), (1, -1), (), "melee"),
                (("hobgoblin", "bat"), (1, -1), (wand, teleport), "melee"),
                (("griffin", "vampire"), (1, 2), (wand, teleport), "outrun")):
            with self.subTest(foes=foes, places=places, items=len(items)):
                player = self.player(depth=21)
                turn = seen(hall, [creature(foe, x) for foe, x in zip(foes, places)],
                            combat={"hp": 70, "max_hp": 70}, inventory=items, interactions=offers,
                            stats={"nutrition": dict(NUTRITION, reserve=1000)})
                player.observe(turn)
                self.assertEqual(player.choose(turn)[1], expected)

    def test_a_dropped_scare_scroll_shelters_the_player_who_fights_on_it(self):
        scare = {"id": "scare", "name": "scroll", "class": "scroll", "quantity": 1, "identified": True,
                 "identity": "item.scroll.scare-monster"}
        teleport = {**scare, "id": "escape", "identity": "item.scroll.teleportation"}
        ward = {"item": scare, "position": {"x": 0, "y": 0, "z": 0}, "reachable": True}

        def decide(player, foes, items=(), hp=24, **observation):
            offers = {"inventory": [{"item": item["id"], "readable": True} for item in items]}
            turn = seen(open_floor(), foes, combat={"hp": hp, "max_hp": 60}, inventory=items, interactions=offers,
                        stats={"nutrition": dict(NUTRITION, reserve=1000)}, **observation)
            player.observe(turn)
            return turn, player.choose(turn)

        def warded():
            player = self.player(depth=20)
            player.scare_wards[20] = {"0,0": 0}
            return player

        for places in ((1,), (2,), (1, -1)):
            with self.subTest("dropped in a losing fight", places=places):
                foes = [creature(name, x) for name, x in zip(("griffin", "troll"), places)]
                player = self.player(depth=20)
                turn, (action, reason) = decide(player, foes, (scare,))
                self.assertEqual(reason, "ward_scare_monster")
                player.admitted(turn, action, "drop", reason=reason)
                self.assertEqual(player.scare_wards, {20: {"0,0": 0}})
        with self.subTest("an even fight"):
            self.assertNotEqual(decide(self.player(depth=20), [creature("bat", 1)], (scare,))[1][1],
                                "ward_scare_monster")
        with self.subTest("a dragon breathes across the ward"):
            self.assertNotEqual(decide(self.player(depth=20), [creature("dragon", 1)], (scare,))[1][1],
                                "ward_scare_monster")
        with self.subTest("strikes from the ward instead of escaping"):
            self.assertEqual(decide(warded(), [creature("griffin", 1)], (teleport,), tick=500,
                                    ground=[ward])[1][1], "melee")
        with self.subTest("rests on the ward while a foe waits"):
            self.assertEqual(decide(warded(), [creature("griffin", 2)], tick=500, ground=[ward])[1],
                             (Wait(), "hold_ward"))
        for name, observation in (("expired", {"tick": 10_000, "ground": [ward]}),
                                  ("gone", {"tick": 500}),
                                  ("a dragon joins", {"tick": 500, "ground": [ward]})):
            with self.subTest("a ward no longer enough", case=name):
                foe = "dragon" if name == "a dragon joins" else "griffin"
                situation = ([creature(foe, 1)], (teleport,))
                self.assertEqual(decide(warded(), *situation, **observation)[1],
                                 decide(self.player(depth=20), *situation, **observation)[1])
                self.assertNotIn(decide(warded(), *situation, **observation)[1][1], ("melee", "hold_ward"))

    def test_a_known_teleport_is_read_while_the_player_can_survive_the_reading(self):
        # Reading takes about as long as an exchange of blows, so waiting until one blow can kill is too late.
        hall = [tile(x, 0) for x in range(-6, 7)]
        hall += [tile(x, y, wall=True) for x in range(-6, 7) for y in (-1, 1)]
        scroll = {"id": "escape", "name": "scroll", "class": "scroll", "quantity": 1, "identified": True,
                  "identity": "item.scroll.teleportation"}
        offers = {"inventory": [{"item": "escape", "readable": True}]}
        for foe, damage, health, injury, reads in (
                ("troll", 14, 52, "wounded", False), ("troll", 14, 26, "wounded", True),
                ("bat", 2, 26, "wounded", False), ("troll", 14, 26, "near_death", False)):
            with self.subTest(foe=foe, health=health, injury=injury):
                player = self.player(depth=13)
                player.opponents.damage_by_target[foe] = damage
                turn = seen(hall, [creature(foe, 1)], combat={
                    "hp": health, "max_hp": 52,
                    "actors": [{"actor": foe, "hostile": True, "injury": injury}]},
                            inventory=(scroll,), interactions=offers, stats={"nutrition": dict(NUTRITION, reserve=1000)})
                player.observe(turn)
                with patch.object(player, "outrun", return_value=None):
                    self.assertEqual(player.choose(turn)[1] == "escape_pursuit", reads)

    def test_a_flyer_in_reach_is_planned_for_from_the_square_beneath_it(self):
        room = [tile(x, y) for x in range(-3, 4) for y in range(-3, 4)]
        air = [dict(cell, position=dict(cell["position"], z=level),
                    key=f"{cell['position']['x']},{cell['position']['y']},{level}")
               for cell in room for level in (1, 2)]
        for name, position, expected in (("beside the player", (1, 0, 1), {"1,0"}),
                                         ("on the ground", (1, 0, 0), {"1,0"}),
                                         ("straight overhead", (0, 0, 1), {f"{x},{y}" for x in (-1, 0, 1)
                                                                           for y in (-1, 0, 1) if x or y}),
                                         ("on another floor", (1, 0, 5), None)):
            with self.subTest(name):
                player = self.player(depth=3)
                kestrel = dict(creature("kestrel", 0), position=dict(zip("xyz", position)))
                turn = seen(room + air, [kestrel], combat={"hp": 20, "max_hp": 20})
                player.observe(turn)
                fight = player.engagement(turn)
                if expected is None:
                    self.assertIsNone(fight)
                else:
                    self.assertIn(fight.squares[0][0], expected)
        with self.subTest("above a staircase"):
            stairs = [dict(cell, stairs_up=cell["key"] == "1,0") for cell in room]
            player = self.player(depth=3)
            kestrel = dict(creature("kestrel", 0), position={"x": 1, "y": 0, "z": 1})
            turn = seen(stairs + air, [kestrel], combat={"hp": 20, "max_hp": 20})
            player.observe(turn)
            self.assertIsNone(player.engagement(turn))

    def test_a_known_healing_potion_is_drunk_before_a_planned_fight_can_kill(self):
        # Average damage makes each of these fights look affordable. Two more bad exchanges would end the first.
        hall = [tile(x, 0) for x in range(-6, 7)]
        hall += [tile(x, y, wall=True) for x in range(-6, 7) for y in (-1, 1)]
        potion = {"id": "dose", "name": "potion", "class": "potion", "quantity": 1, "identified": True,
                  "identity": "item.potion.healing"}
        offers = {"inventory": [{"item": "dose", "drinkable": True}]}
        for name, health, injury, expected in (("two exchanges could kill", 11, "wounded", "heal"),
                                               ("three exchanges are affordable", 26, "wounded", "melee"),
                                               ("the next blow should win", 11, "near_death", "melee")):
            with self.subTest(name):
                player = self.player(depth=9)
                player.opponents.damage_by_target["centaur"] = 8
                turn = seen(hall, [creature("centaur", 1)], combat={
                    "hp": health, "max_hp": 29,
                    "actors": [{"actor": "centaur", "hostile": True, "injury": injury}]},
                            inventory=(potion,), interactions=offers,
                            stats={"nutrition": dict(NUTRITION, reserve=1000)})
                player.observe(turn)
                fight = turn.attack(turn.hostiles[0]), "melee"
                with patch.object(player, "footwork", return_value=fight):
                    self.assertEqual(player.choose(turn)[1], expected)

    def test_exploration_does_not_return_to_a_foe_before_reaching_the_other_edge(self):
        # Unexplored ground lies three steps west, past the foe, and eight steps east.
        hall = [tile(x, 0) for x in range(-3, 9)] + [tile(x, y, wall=True) for x in range(-3, 9) for y in (-1, 1)]
        player = self.player(depth=2)

        def direction(foes, tick):
            turn = seen(hall, foes, combat={"hp": 22, "max_hp": 22}, tick=tick)
            player.observe(turn)
            return player.explore_frontier(turn, player.maps[2]).direction

        self.assertEqual(direction([], 0), Direction.WEST)
        self.assertEqual(direction([creature("ice monster", -2)], 3000), Direction.EAST)
        # The usual warning lasts 1,200 ticks, which is less than the walk to a distant edge can take.
        self.assertEqual(direction([], 4300), Direction.EAST)
        # New ground ends the detour.
        hall.append(tile(8, 2))
        self.assertEqual(direction([], 4400), Direction.WEST)

    def test_a_warning_lasts_longer_each_time_the_same_square_earns_it_again(self):
        # A foe that never moves must not draw the player back each time the warning about it lapses.
        player = self.player(depth=2)

        def warned(foes, tick):
            player.observe(seen(open_floor(), foes, combat={"hp": 22, "max_hp": 22}, tick=tick))
            return "3,0" in player.hostile_cells_until

        foe = creature("ice monster", 3)
        # Staying in view is one sighting, however long it lasts.
        self.assertTrue(warned([foe], 0) and warned([foe], 1000))
        self.assertTrue(warned([], 2100))
        self.assertFalse(warned([], 2300))
        self.assertTrue(warned([foe], 3000))
        self.assertTrue(warned([], 5300))
        self.assertFalse(warned([], 5500))
        # Another square starts afresh.
        warned([creature("ice monster", -3)], 6000)
        warned([], 7300)
        self.assertNotIn("-3,0", player.hostile_cells_until)

    def test_exploration_gives_up_for_a_while_on_an_edge_it_keeps_turning_back_from(self):
        hall = [tile(x, 0) for x in range(-3, 9)] + [tile(x, y, wall=True) for x in range(-3, 10) for y in (-1, 0, 1)
                                                     if y or x == 9]
        player = self.player(depth=2)

        def step(foes, tick):
            turn = seen(hall, foes, combat={"hp": 22, "max_hp": 22}, tick=tick)
            player.observe(turn)
            return player.explore_frontier(turn, player.maps[2])

        # The only unexplored ground lies past a foe that shows itself on every approach.
        step([creature("ice monster", -2)], 0)
        steps = [step([], tick) for tick in range(2000, 12_000, 1000)]
        self.assertEqual(steps[0], Move(Direction.WEST))
        self.assertIsNone(steps[-1])
        self.assertEqual(step([], 40_000), Move(Direction.WEST))

    def test_a_hurt_player_stands_against_a_foe_it_cannot_outrun(self):
        # A kestrel outpaces the player and bites at every step, while a hobgoblin only keeps up.
        for foe, health, expected in (("kestrel", 6, "melee"), ("hobgoblin", 6, "outrun"), ("griffin", 6, "outrun")):
            with self.subTest(foe=foe):
                player = self.player(depth=2)
                turn = seen(open_floor(), [creature(foe, 1)], combat={"hp": health, "max_hp": 20},
                            stats={"nutrition": dict(NUTRITION, reserve=1000)})
                player.observe(turn)
                self.assertEqual(player.choose(turn)[1], expected)

    def test_a_last_retreat_step_does_not_give_up_a_free_one_to_avoid_familiar_ground(self):
        # A diagonal takes long enough for a follower to catch up and strike. A straight step does not.
        hall = [tile(x, y, wall=x in (-8, 2) or y in (-2, 2)) for x in range(-8, 3) for y in range(-2, 3)]

        def retreat(foe, recent=(), **changes):
            player = self.player(depth=12)
            turn = seen(hall, [creature(foe, 1)], combat={"hp": 2, "max_hp": 40},
                        stats={"nutrition": dict(NUTRITION, reserve=1000)}, **changes)
            player.observe(turn)
            player.recent_retreat_cells.extend(recent)
            return player.choose(turn)

        for foe in ("yeti", "rattlesnake", "black unicorn"):
            for recent in ((), ("-1,0",)):
                with self.subTest(foe=foe, recent=recent):
                    self.assertEqual(retreat(foe, recent), (Move(Direction.WEST), "retreat"))
        # A hobgoblin winds up slowly enough that the diagonal costs nothing, so fresh ground still wins.
        action, _ = retreat("hobgoblin", ("-1,0",))
        self.assertNotEqual(action, Move(Direction.WEST))

    def test_a_free_retreat_step_yields_to_a_stair_and_to_other_foes(self):
        def replacement(foes, exits=()):
            player = self.player(depth=12)
            turn = seen(open_floor(), foes, combat={"hp": 2, "max_hp": 40})
            player.observe(turn)
            return player.unanswered_step(turn, Direction.SOUTH_WEST, set(exits))

        yeti = creature("yeti", 1)
        self.assertEqual(replacement([yeti]), Direction.WEST)
        self.assertIsNone(replacement([yeti], exits=["-1,1"]))
        # A second foe two squares west stands beside every square that is clear of the first.
        self.assertIsNone(replacement([yeti, creature("ice monster", -2)]))

    def test_a_player_that_stands_does_not_cancel_its_own_blow(self):
        player = self.player(depth=2)
        turn = seen(open_floor(), [creature("kestrel", 1)], combat={"hp": 6, "max_hp": 20},
                    stats={"nutrition": dict(NUTRITION, reserve=1000)})
        turn._can_cancel = True
        player.observe(turn)
        self.assertFalse(player.should_cancel_paused(turn))

    def test_a_hurt_player_circles_open_floor_until_nearly_healed(self):
        def decide(player, health, tick, reserve=1000, foe="griffin", **changes):
            turn = seen(open_floor(), [creature(foe, 1, **changes)], combat={"hp": health, "max_hp": 60}, tick=tick,
                        stats={"nutrition": dict(NUTRITION, reserve=reserve)})
            player.observe(turn)
            return player.choose(turn)

        player = self.player(depth=20)
        action, reason = decide(player, 20, 1000)
        self.assertEqual(reason, "outrun")
        self.assertIsInstance(action, Move)
        # Half Health is where a fresh player would start to run. One already running carries on well past it.
        self.assertEqual(decide(player, 45, 1100)[1], "outrun")
        # The pursuer drops out of sight for a moment, which does not turn the run into exploration.
        player.observe(seen(open_floor(), combat={"hp": 45, "max_hp": 60}, tick=1500))
        self.assertEqual(decide(player, 45, 1600)[1], "outrun")
        self.assertTrue(player.recovering_on_the_run)
        decide(player, 55, 1700)
        self.assertFalse(player.recovering_on_the_run)
        for case, args in {"healthy": (45, 1000), "short of food": (20, 1000, 200),
                           "fight nearly won": (20, 1000, 1000, "kobold")}.items():
            with self.subTest(case):
                player = self.player(depth=20)
                decide(player, *args)
                self.assertFalse(player.recovering_on_the_run)

    def hall_and_passage(self, size=5):
        """A walled room of the given size whose east side opens on a passage four squares long with stairs at its end."""
        half = size // 2
        floor = {(x, y) for x in range(-size, 0) for y in range(-half, size - half)} | {(x, 0) for x in range(5)}
        walls = {(x + dx, y + dy) for x, y in floor for dx in (-1, 0, 1) for dy in (-1, 0, 1)} - floor
        cells = [tile(x, y) for x, y in floor] + [tile(x, y, wall=True) for x, y in walls]
        next(cell for cell in cells if (cell["position"]["x"], cell["position"]["y"]) == (4, 0))["stairs_down"] = True
        return cells

    def flee(self, foe, at, *, foe_at, size=5, hp=4, max_hp=13, depth=2, reserve=1000, blow=0):
        player = self.player(depth=depth)
        player.opponents.damage_estimate = lambda foe: blow
        cells = [{**cell, "position": {**cell["position"], "x": cell["position"]["x"] - at[0],
                                       "y": cell["position"]["y"] - at[1]}} for cell in self.hall_and_passage(size)]
        turn = seen(cells, [creature(foe, foe_at[0] - at[0], foe_at[1] - at[1])], combat={"hp": hp, "max_hp": max_hp},
                    stats={"nutrition": dict(NUTRITION, reserve=reserve)})
        player.observe(turn)
        return player, player.choose(turn)

    def test_a_hurt_player_makes_for_open_ground_to_circle_a_foe_no_faster_than_itself(self):
        # The stairs are two squares east with the hobgoblin behind them, and it would follow the player down.
        for foe in ("hobgoblin", "orc", "troll"):
            with self.subTest(foe=foe):
                player, decision = self.flee(foe, (1, 0), foe_at=(2, 0))
                self.assertEqual(decision, (Move(Direction.WEST), "outrun"))
                self.assertTrue(player.recovering_on_the_run)

    def test_a_player_circling_open_ground_does_not_leave_it_for_the_stairs(self):
        player, (action, reason) = self.flee("hobgoblin", (-2, 0), foe_at=(-1, 0))
        self.assertEqual(reason, "outrun")
        x, y = -2 + action.direction.offset[0], action.direction.offset[1]
        self.assertTrue(-5 <= x < 0 and -2 <= y <= 2, (x, y))
        self.assertTrue(player.recovering_on_the_run)

    def test_a_player_circling_open_ground_does_not_wander_off_down_a_passage(self):
        # Every step here is free, the one into the passage included, but the passage ends in a dead end.
        for foe_at in ((-1, 1), (-1, -1), (-2, 1)):
            with self.subTest(foe_at=foe_at):
                player, (action, reason) = self.flee("hobgoblin", (-1, 0), foe_at=foe_at)
                self.assertEqual(reason, "outrun")
                x, y = -1 + action.direction.offset[0], action.direction.offset[1]
                self.assertTrue(-5 <= x < 0 and -2 <= y <= 2, (x, y))

    def test_a_long_circle_stays_on_its_open_ground_without_being_struck(self):
        planner = FootworkPlanner(memory_of(self.hall_and_passage()))
        ground = planner.open_ground()
        block = planner.block_around(ground)
        self.assertEqual(len(block), 25)
        opponents = (Opponent(timing_for_speed(1), 5.0),)
        at, chasing, harm = "-3,0", (_Foe("-5,0", 0),), 0.0
        for count in range(80):
            step = planner.plan(at, chasing, opponents, attack_value=0, within=block).square
            self.assertIn(step, block)
            ticks = 100 if dict(planner.exits(at)).get(step, True) else 142
            chasing, blows = planner._advance(chasing, opponents, step, ticks, moved_from=at)
            at, harm = step, harm + (blows if count >= 12 else 0)
        self.assertEqual(harm, 0)

    def test_open_ground_is_no_refuge_when_a_turn_can_be_struck_or_food_is_short(self):
        for case, changes in {"room too narrow to turn in": {"size": 4}, "quick striker": {"foe": "yeti"},
                              "faster walker": {"foe": "rattlesnake"}, "short of food": {"reserve": 100}}.items():
            with self.subTest(case):
                player, _ = self.flee(changes.pop("foe", "hobgoblin"), (1, 0), foe_at=(2, 0), **changes)
                self.assertFalse(player.circling_ground_sought)

    def test_a_player_one_blow_from_death_starts_circling_above_half_health(self):
        for hp, blow, circles in ((6, 0, True), (7, 0, False), (8, 8, True), (9, 8, False)):
            with self.subTest(hp=hp, blow=blow):
                player, _ = self.flee("hobgoblin", (1, 0), foe_at=(2, 0), hp=hp, blow=blow)
                self.assertEqual(player.recovering_on_the_run, circles)

    def test_a_circle_on_open_ground_is_never_struck(self):
        memory = memory_of([tile(x, y, wall=max(abs(x), abs(y)) == 3) for x in range(-3, 4) for y in range(-3, 4)])
        planner = FootworkPlanner(memory)
        self.assertEqual(planner.open_ground(), {"0,0"})
        for foe, struck in ((timing_for_speed(1), False), (timing_for_speed(1, quick=True), True)):
            opponents = (Opponent(foe, 1.0),)
            self.assertEqual(planner.circles_freely(opponents), not struck)
            # The foe starts in the middle, the worst place for it to be, so the first few steps may cost a blow.
            at, chasing, harm = "1,0", (_Foe("0,0", 0),), 0.0
            for count in range(60):
                step = planner.plan(at, chasing, opponents, attack_value=0).square
                ticks = 100 if dict(planner.exits(at)).get(step, True) else 142
                chasing, blows = planner._advance(chasing, opponents, step, ticks, moved_from=at)
                at, harm = step, harm + (blows if count >= 12 else 0)
            self.assertEqual(harm > 0, struck)

    def test_a_hurt_player_does_not_run_onto_unexplored_ground(self):
        # The floor to the west is unmapped beyond its edge, which attracts a healthy runner.
        for health, recovering in ((20, True), (59, False)):
            with self.subTest(health=health):
                player = self.player(depth=20)
                turn = seen(open_floor(), [creature("griffin", 1)], combat={"hp": health, "max_hp": 60},
                            stats={"nutrition": dict(NUTRITION, reserve=1000)})
                player.observe(turn)
                goals = []
                with patch.object(FootworkPlanner, "run_for", side_effect=lambda *args: goals.append(args[-1])):
                    player.footwork(turn)
                    player.outrun(turn)
                self.assertTrue(player.maps[20].frontier)
                self.assertEqual(any(goals), not recovering)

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


    def turn(self, x=0, *, tick=0, reserve=1200, hp=20, ground=(), length=5):
        # A corridor with the way down at 0,0 and an unexplored end four squares east.
        cells = [cell(f"{at},0", at - x, 0, down=at == 0) for at in range(length)]
        return player_turn(cells, tick=tick, ground=ground, combat={"hp": hp, "max_hp": 20},
                           stats={"nutrition": dict(NUTRITION, reserve=reserve)})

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

    def test_a_fight_with_an_unseen_body_is_finished_once_it_is_mostly_won(self):
        # Below three fifths of 40 Health a new fight is refused, and an old one goes on while the rest is affordable.
        for landed, health, strikes in ((0, 24, True), (0, 23, False), (1, 24, True), (1, 23, False), (3, 12, True),
                                        (3, 11, False), (6, 6, True), (6, 5, False)):
            with self.subTest(landed=landed, health=health):
                player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=18)

                def turn(tick, hp):
                    body = {"id": "body", "name": "", "position": {"x": 1, "y": 0, "z": 0}}
                    return player_turn([tile(x, 0) for x in range(-2, 4)], tick=tick, actors=[body],
                                       abilities=[self.attack],
                                       combat={"hp": hp, "max_hp": 40})

                player.observe(turn(0, 40))
                self.assertEqual(player.choose(turn(0, 40))[1], "strike_unseen")
                blows = tuple({"type": "ability", "caster": "player", "target": "body", "outcome": outcome,
                               "ability": {"id": "basic_melee"}, "strike": 0}
                              for outcome in ["applied"] * landed + ["miss"] * 4)
                later = turn(500, health)
                player.observe(later, CombatReport("player", blows))
                self.assertEqual(player.choose(later)[1] == "strike_unseen", strikes)


def placed(turn):
    memory = FloorMap()
    memory.observe(turn)
    plan = FloorPlan(turn.chart(ChartKind.MAPPING))
    plan.place(turn.cell.key, memory)
    return plan, memory


class LayoutTests(unittest.TestCase):
    # One room with a passage leaving it east and another south, for the magic mapping tests.
    ROOM = [(x, y) for x in range(1, 6) for y in range(1, 4)]
    EAST_DOOR, SOUTH_DOOR = (6, 2), (3, 4)
    EAST_END, SOUTH_END = (16, 2), (3, 9)
    PASSAGES = [*((x, 2) for x in range(7, 17)), *((3, y) for y in range(5, 10))]
    SCROLL = {"id": "map", "name": "scroll of magic mapping", "identity": "item.scroll.magic-mapping",
              "class": "scroll", "identified": True, "quantity": 1}

    def chart_rows(self, stairs, *, secret=(), shift=(0, 0), passages=True):
        """One room as the server charts it: wall faces, openings and passages, but no room floor."""
        facts = [((x, y), {"kind": "wall_face", "normal": normal}) for x, y, normal in (
            *((x, 0, [0, 1, 0]) for x in range(1, 6)), *((x, 4, [0, -1, 0]) for x in range(1, 6)),
            *((0, y, [1, 0, 0]) for y in range(1, 4)), *((6, y, [-1, 0, 0]) for y in range(1, 4)))]
        facts += [(at, {"kind": "doorway"}) for at in (self.EAST_DOOR, self.SOUTH_DOOR)]
        facts += [(at, {"kind": "secret_door"}) for at in secret]
        facts += [(at, {"kind": "passage"}) for at in self.PASSAGES if passages]
        facts += [(at, {"kind": "stairs"}) for at in stairs]
        return [{"component": 0, "position": [x + 40 + shift[0], y + 11 + shift[1], 0],
                 "mark": {"kind": "mapping", "fact": fact}} for (x, y), fact in facts]

    def charted_turn(self, rows=None, *, at=(3, 2), tick=1000, drawn=None, unseen=(), carried=False, up=None, reserve=1200,
             kind="mapping", **extra):
        walls = {(x, y) for x in range(7) for y in range(5)} - {*self.ROOM, self.EAST_DOOR, self.SOUTH_DOOR} | {*unseen}
        cells = [cell(f"{x},{y}", x - at[0], y - at[1], wall=(x, y) in walls, up=(x, y) == up)
                 for x in range(7) for y in range(5)]
        inventory = [self.SCROLL] if carried else []
        turn = player_turn(cells, tick=tick, inventory=inventory, combat={"hp": 20, "max_hp": 20},
                           interactions={"inventory": [{"item": "map", "readable": True}]} if carried else None,
                           stats={"nutrition": dict(NUTRITION, reserve=reserve)}, **extra)
        chart = {"kind": kind, "supported": True, "chart": None, "acquired_at": None}
        if rows is not None:
            chart.update(chart="token", acquired_at=str(tick if drawn is None else drawn))
            turn._chart_pages[kind] = {"mode": "historical", "acquired_at": chart["acquired_at"], "rows": rows,
                                       "components": [{"component": 0, "alignment": "aligned"}]}
        turn._view["charts"] = [chart]
        return turn

    def choose(self, *turns, depth=15):
        player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=depth)
        for turn in turns:
            player.observe(turn)
        return player.choose(turns[-1])

    def test_exploration_follows_the_chart_to_stairs_out_of_sight(self):
        for stairs, direction in ((self.EAST_END, Direction.EAST), (self.SOUTH_END, Direction.SOUTH)):
            with self.subTest(stairs=stairs):
                self.assertEqual(self.choose(self.charted_turn(self.chart_rows([stairs]))), (Move(direction), "explore"))

    def test_stairs_known_to_lead_the_wrong_way_are_not_sought(self):
        # The player stands on the way up, which is charted as stairs too and is far closer than the way down.
        for stairs, direction in ((self.EAST_END, Direction.EAST), (self.SOUTH_END, Direction.SOUTH)):
            with self.subTest(stairs=stairs):
                turn = self.charted_turn(self.chart_rows([(3, 2), stairs]), up=(3, 2))
                self.assertEqual(self.choose(turn), (Move(direction), "explore"))

    def test_the_chart_is_used_only_where_one_place_fits(self):
        twins = self.chart_rows([self.EAST_END]) + self.chart_rows([], shift=(30, 0))
        plan, _ = placed(self.charted_turn(twins))
        self.assertFalse(plan.placed)
        plan, memory = placed(self.charted_turn(self.chart_rows([self.EAST_END])))
        self.assertTrue(plan.placed)
        # Ten steps of passage and the door lie between the room's east side and the stairs.
        self.assertEqual(plan.distances(["5,2", "6,2", "0,0"], memory, returning=False), {"5,2": 11, "6,2": 10})

    def test_a_charted_hidden_door_is_marked_and_costs_searching(self):
        hidden = self.EAST_DOOR
        plan, memory = placed(self.charted_turn(self.chart_rows([self.EAST_END], secret=[hidden]), unseen=[hidden]))
        self.assertEqual(plan.secret_doors(memory), {"6,2"})
        self.assertEqual(plan.distances(["5,2"], memory, returning=False), {"5,2": 11 + plan.SECRET_DOOR_STEPS})

    def test_a_map_is_read_first_where_only_the_way_down_matters(self):
        for case, depth, changes, expected in (
            ("deep floor", 15, {}, "map_floor"),
            ("floor worth exploring", 14, {}, "explore"),
            ("just enough food", 6, {"reserve": 700}, "explore"),
            ("too little food", 6, {"reserve": 699}, "map_floor"),
        ):
            with self.subTest(case=case):
                self.assertEqual(self.choose(self.charted_turn(carried=True, **changes), depth=depth)[1], expected)

    def test_a_chart_of_an_earlier_floor_does_not_count_as_a_map_of_this_one(self):
        rows = self.chart_rows([self.EAST_END])
        self.assertEqual(self.choose(self.charted_turn(rows, drawn=999, carried=True))[1], "map_floor")
        self.assertEqual(self.choose(self.charted_turn(rows, drawn=1000, carried=True))[1], "explore")
        player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=15)
        player.observe(self.charted_turn(rows, drawn=999))
        self.assertFalse(player.floor_plans)
        self.assertFalse(player.drawn_here(self.charted_turn(rows, drawn=999, kind="food"), ChartKind.FOOD))
        self.assertTrue(player.drawn_here(self.charted_turn(rows, drawn=1000, kind="food"), ChartKind.FOOD))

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

    def test_find_chances_match_the_published_search_check(self):
        scenario = tomllib.loads((ROOT / "scenarios/rogue/scenario.toml").read_text("utf-8"))
        difficulty = scenario["generation_recipes"]["exploration"]["secret_entrances"]["dc"]
        # Three dice, or the best or worst three of four, for an adventurer with no Perception bonus.
        for chance, count, best in zip(FIND_CHANCES, (4, 3, 4), (True, True, False)):
            rolls = [sum(sorted(roll, reverse=best)[:3]) for roll in product(range(1, 7), repeat=count)]
            self.assertAlmostEqual(chance, sum(total >= difficulty for total in rolls) / len(rolls), places=2)

    def test_a_search_covers_lit_walls_by_distance_and_only_adjoining_dark_ones(self):
        hall = [tile(0, 0), *(tile(x, 0) for x in range(1, 5)), tile(-1, 0, wall=True), tile(5, 0, wall=True),
                tile(2, 1, wall=True)]
        chances = dict(SearchCoverage.from_turn(player_turn(hall)).chances)
        self.assertEqual(chances, {"-1,0": FIND_CHANCES[1]})
        chances = dict(SearchCoverage.from_turn(player_turn([{**cell, "lit": True} for cell in hall])).chances)
        self.assertEqual(chances, dict(zip(("-1,0", "2,1", "5,0"), FIND_CHANCES)))

    def searchable_room(self, *, lit):
        cells = [*self.room(0, 0, 9, 5), tile(77, 20, wall=True)]
        cells = [{**cell, "lit": lit, "position": {**cell["position"], "x": cell["position"]["x"] - 1,
                                                    "y": cell["position"]["y"] - 1}} for cell in cells]
        turn = player_turn(cells)
        memory = FloorMap()
        memory.observe(turn)
        return turn, memory

    def test_failed_searches_send_the_player_to_other_walls(self):
        turn, memory = self.searchable_room(lit=False)
        history = SearchHistory()
        first = history.promising_site(turn, memory)
        walls = {cell.key for cell in memory.adjacent(first) if cell.wall}
        self.assertTrue(walls)
        history.missed.update(dict.fromkeys(walls, 0.05))
        self.assertNotEqual(history.promising_site(turn, memory), first)
        history.missed.update({key: 0.001 for key, cell in memory.cells.items() if cell.wall})
        self.assertIsNone(history.promising_site(turn, memory))

    def test_a_thorough_search_returns_to_the_wall_that_is_still_likeliest(self):
        turn, memory = self.searchable_room(lit=False)
        history = SearchHistory()
        likely = history.promising_site(turn, memory)
        walls = {cell.key for cell in memory.adjacent(likely) if cell.wall}
        everywhere = {key: 0.001 for key, cell in memory.cells.items() if cell.wall}
        # Every likely wall has failed often, but the likeliest has failed a little less than its odds deserve.
        history.missed.update(everywhere | dict.fromkeys(walls, 0.009))
        self.assertIsNone(history.promising_site(turn, memory))
        self.assertEqual(history.promising_site(turn, memory, thorough=True), likely)
        history.missed.update(dict.fromkeys(everywhere, 1e-9))
        self.assertIsNone(history.promising_site(turn, memory, thorough=True))

    def test_bad_luck_does_not_rule_out_a_corridor_that_ends_beside_a_room(self):
        # Two hidden doors stood back to back. The first is open, and its square now looks like a dead end.
        room = [{**square, "lit": False} for square in self.room(-1, -1, 10, 6)]
        stub = {(8, 2)}
        # Corridors that run together can look like a small room, and one that ends beside them is an ordinary dead end.
        clump = {(x, 2) for x in range(8, 13)} | {(x, y) for x in (10, 11, 12) for y in (1, 2, 3)} | {(13, 2)}
        for end, halls, expected in (("8,2", stub, True), ("13,2", clump, False)):
            cells = {square["key"]: square for square in room} | {f"{x},{y}": tile(x, y) for x, y in halls}
            for (x, y), dx, dy in product(halls, (-1, 0, 1), (-1, 0, 1)):
                cells.setdefault(f"{x + dx},{y + dy}", tile(x + dx, y + dy, wall=True))
            cells["76,19"] = tile(76, 19, wall=True)
            turn, memory, history = player_turn(cells.values()), memory_of(cells.values()), SearchHistory()
            # Nine failed searches there, and none anywhere else.
            walls = [cell.key for cell in memory.adjacent(end) if cell.wall]
            history.missed.update(dict.fromkeys(walls, 0.625 ** 9))
            with self.subTest(end=end):
                self.assertNotEqual(history.promising_site(turn, memory), end)
                self.assertEqual(history.promising_site(turn, memory, thorough=True) == end, expected)

    def test_a_thorough_search_covers_corridor_sides(self):
        cells = [tile(x, 0) for x in range(-2, 3)] + [tile(x, y, wall=True) for x in range(-2, 3) for y in (-1, 1)]
        turn = player_turn(cells)
        memory = memory_of(cells)
        self.assertIsNone(SearchHistory().promising_site(turn, memory))
        self.assertEqual(SearchHistory().promising_site(turn, memory, thorough=True), "0,0")

    def bent_corridor(self, *, room_in_the_corner):
        """One corridor runs east and one north from a bend, which lies in the south-west slot of the floor."""
        halls = {(x, 17) for x in range(10, 40)} | {(10, y) for y in range(13, 17)}
        cells = {f"{x},{y}": tile(x, y) for x, y in halls}
        for x, y in halls:
            for dx, dy in product((-1, 0, 1), repeat=2):
                cells.setdefault(f"{x + dx},{y + dy}", tile(x + dx, y + dy, wall=True))
        for room in ((3, 8, 14, 12), (40, 15, 48, 19)) + (((3, 15, 8, 19),) if room_in_the_corner else ()):
            cells |= {square["key"]: square for square in self.room(room[0], room[1], room[2] - room[0] + 1,
                                                                     room[3] - room[1] + 1)
                      if square["key"] not in cells or cells[square["key"]]["wall"]}
        cells["77,0"] = tile(77, 0, wall=True)
        return [{**square, "position": {**square["position"], "x": square["position"]["x"] - 10,
                                        "y": square["position"]["y"] - 17}} for square in cells.values()]

    def test_a_corridor_bend_without_a_room_can_hide_the_way_into_one(self):
        # Two corridors meet at the bend on their way to a room. With its door hidden, only the bend shows.
        memory = memory_of(self.bent_corridor(room_in_the_corner=False))
        self.assertEqual({key: set(walls) for key, (walls, _) in corridor_bends(memory, 0).items()},
                         {"10,17": {"9,17", "10,18"}})
        self.assertEqual(corridor_bends(memory_of(self.bent_corridor(room_in_the_corner=True)), 0), {})

    def test_the_player_searches_a_bend_after_likelier_places(self):
        cells = self.bent_corridor(room_in_the_corner=False)
        turn, memory, history = player_turn(cells), memory_of(cells), SearchHistory()
        bend = {"9,17", "10,18"}
        others = {key: 0.001 for key, square in memory.cells.items() if square.wall and key not in bend}
        history.missed.update(others)
        self.assertEqual(history.promising_site(turn, memory), "10,17")
        history.missed.update(dict.fromkeys(bend, 0.001))
        self.assertIsNone(history.promising_site(turn, memory))

    def test_a_staircase_square_is_searched_for_the_door_beside_it(self):
        # In the dark a wall is felt only from the square beside it, which here holds the stairs.
        stairs = "4,3"
        cells = [{**square, "position": {**square["position"], "x": square["position"]["x"] - 1,
                                         "y": square["position"]["y"] - 1},
                  "stairs_up": square["key"] == stairs, "lit": False}
                 for square in [*self.room(0, 0, 9, 5), tile(77, 20, wall=True)]]
        turn, memory, history = player_turn(cells), memory_of(cells), SearchHistory()
        history.missed.update({key: 1e-9 for key, square in memory.cells.items() if square.wall and key != "4,4"})
        for thorough in (False, True):
            with self.subTest(thorough=thorough):
                self.assertEqual(history.promising_site(turn, memory, thorough=thorough), stairs)

    def test_a_visit_counts_every_search_worth_making_there(self):
        # One search finds the door half the time. The walk of nine steps pays off only over several searches.
        self.assertAlmostEqual(visit_value(0.5, 1.0, 0), 0.5)
        self.assertAlmostEqual(visit_value(0.5, 1.0, 9), 0.875 / 12)
        # A single search per visit would have preferred the poorer site underfoot.
        self.assertGreater(0.06, 0.5 / 10)
        self.assertGreater(visit_value(0.5, 1.0, 9), visit_value(0.06, 0.12, 0))

    def searching_player(self, foes=(), tick=0, player=None, **options):
        """A dark hall with a dead end three squares west and another ten squares east."""
        hall = [{**tile(x, 0), "lit": False} for x in range(-3, 11)]
        hall += [tile(x, y, wall=True) for x in range(-4, 12) for y in (-1, 0, 1) if y or x in (-4, 11)]
        search = {"id": "rogue.search", "name": "Search", "cooldown_remaining": 0, "cost": None,
                  "basic_attack": False, "target_kind": "self_only", "reach": {"kind": "self_only"}}
        player = player or Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=2)
        turn = player_turn(hall, actors=foes, hostiles=[foe["id"] for foe in foes], abilities=[search], tick=tick,
                           **options)
        player.observe(turn)
        return player, player.search_promising_site(turn, player.maps[2])

    def test_a_distant_foe_does_not_interrupt_the_walk_to_a_search(self):
        self.assertEqual(self.searching_player()[1], (Move(Direction.WEST), "search"))
        self.assertEqual(self.searching_player([creature("snake", 10)])[1], (Move(Direction.WEST), "search"))
        self.assertIsNone(self.searching_player([creature("snake", 4)])[1])

    def test_the_player_keeps_to_a_chosen_search_site_unless_a_foe_comes_near(self):
        player, _ = self.searching_player()
        west = {"-4,0", "-4,1", "-4,-1", "-3,1", "-3,-1"}
        player.search_history.missed.update(dict.fromkeys(west, 0.2))
        player.search_goal = None
        self.assertEqual(self.searching_player(tick=100, player=player)[1], (Move(Direction.EAST), "search"))
        # A foe seen far off at the chosen site would make the other end look better.
        self.assertEqual(self.searching_player([creature("bat", 10)], tick=200, player=player)[1],
                         (Move(Direction.EAST), "search"))
        self.assertIsNone(self.searching_player([creature("bat", 6)], tick=300, player=player)[1])
        self.assertEqual(self.searching_player(tick=400, player=player)[1], (Move(Direction.WEST), "search"))

    def test_a_creature_that_never_leaves_does_not_bar_a_search_site_forever(self):
        # The creature stands five squares off, near enough to turn the player back and too far to fight.
        for health, expected in ((20, (Move(Direction.WEST), "search")), (13, None)):
            with self.subTest(health=health):
                combat = {"hp": health, "max_hp": 20}
                player = None
                for visit in range(3):
                    player, step = self.searching_player(tick=1000 * visit, player=player, combat=combat)
                    self.assertEqual(step, (Move(Direction.WEST), "search"))
                    _, met = self.searching_player([creature("guard", 5)], tick=1000 * visit + 100, player=player,
                                                   combat=combat)
                    self.assertEqual(met, expected if visit == 2 else None)
                    # A long absence, after which the bot has forgotten the danger.
                    player.dangers_since_search.clear()

    def test_a_search_does_not_return_to_a_foe_before_trying_elsewhere(self):
        player, _ = self.searching_player([creature("snake", -2)])
        # The usual warning has lapsed long before this, but nothing has been searched since the snake was seen.
        self.assertEqual(self.searching_player(tick=5000, player=player)[1], (Move(Direction.EAST), "search"))
        # A completed search clears both.
        player.dangers_since_search.clear()
        player.search_goal = None
        self.assertEqual(self.searching_player(tick=5100, player=player)[1], (Move(Direction.WEST), "search"))

    def test_a_foe_beside_every_search_site_does_not_end_the_search(self):
        player, _ = self.searching_player([creature("snake", -1), creature("emu", 1)])
        self.assertEqual(self.searching_player(tick=5000, player=player)[1], (Move(Direction.WEST), "search"))

    def test_a_sealed_floor_is_searched_thoroughly_before_the_blind_sweeps(self):
        cells = [{**square, "lit": True} for square in self.room(-3, -2, 7, 5)]
        search = {"id": "rogue.search", "name": "Search", "cooldown_remaining": 0, "cost": None,
                  "basic_attack": False, "target_kind": "self_only", "reach": {"kind": "self_only"}}
        scroll = {"id": "scroll", "name": "scroll", "class": "scroll", "identity": "item.scroll.teleportation",
                  "quantity": 1, "identified": True}
        for inventory, expected in (((), "search"), ((scroll,), "find_exit_route")):
            with self.subTest(expected=expected):
                player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=5)
                turn = player_turn(cells, abilities=[search], inventory=inventory,
                                   interactions={"inventory": [{"item": "scroll", "readable": True}]},
                                   stats={"nutrition": dict(NUTRITION, reserve=1000)})
                player.observe(turn)
                memory = player.maps[5]
                walls = [key for key, cell in memory.cells.items() if cell.wall]
                player.search_history.missed.update(dict.fromkeys(walls, 0.001))
                player.search_history.wall_searches.update(dict.fromkeys(walls, 6))
                with (patch.object(player, "explore_frontier", return_value=None),
                      patch.object(player, "search", return_value=None) as sweep):
                    self.assertEqual(player.explore(turn, memory, returning=False)[1], expected)
                self.assertFalse([call for call in sweep.call_args_list if not call.kwargs.get("likely")])

    def test_a_starving_player_on_a_sealed_floor_teleports_before_searching(self):
        cells = [{**square, "lit": True} for square in self.room(-3, -2, 7, 5)]
        search = {"id": "rogue.search", "name": "Search", "cooldown_remaining": 0, "cost": None,
                  "basic_attack": False, "target_kind": "self_only", "reach": {"kind": "self_only"}}
        scroll = {"id": "scroll", "name": "scroll", "class": "scroll", "identity": "item.scroll.teleportation",
                  "quantity": 1, "identified": True}
        for hunger, reserve, expected in (("nourished", 1000, "search"), ("weak", 100, "find_exit_route"),
                                          ("empty", -800, "find_exit_route")):
            with self.subTest(hunger=hunger, reserve=reserve):
                turn = player_turn(cells, abilities=[search], inventory=[scroll],
                                   interactions={"inventory": [{"item": "scroll", "readable": True}]},
                                   stats={"nutrition": dict(NUTRITION, reserve=reserve, hunger=hunger)})
                player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=5)
                player.observe(turn)
                with patch.object(player, "explore_frontier", return_value=None):
                    self.assertEqual(player.explore(turn, player.maps[5], returning=False)[1], expected)

    def test_a_lit_room_is_searched_from_where_the_player_stands_before_its_walls(self):
        turn, memory = self.searchable_room(lit=True)
        self.assertEqual(SearchHistory().promising_site(turn, memory), turn.cell.key)

    def test_a_square_whose_searches_cover_nothing_new_is_left(self):
        # A search can cover fewer walls than the room's outline promises, and must not then be repeated forever.
        turn, memory = self.searchable_room(lit=True)
        history = SearchHistory()
        site = history.promising_site(turn, memory)
        history.admit(player_turn([tile(0, 0)]), turn.cell, None, memory)
        self.assertNotEqual(history.promising_site(turn, memory), site)

    def test_every_side_of_a_lone_room_can_hide_a_doorway(self):
        # A full-height room fits only every seventh row, so regular sampling of floor positions can miss whole rows.
        for width in range(6, 25):
            with self.subTest(width=width):
                memory = FloorMap()
                turn = player_turn(self.room(0, 0, width, SLOT_HEIGHT))
                memory.observe(turn)
                component = memory.coordinates(turn.cell.key)[0]
                weights = doorway_weights(memory, component)
                sides = {}
                for key, weight in weights.items():
                    _, x, y = memory.coordinates(key)
                    sides.setdefault((x, y), weight)
                rows = {y for _, y in sides}
                top, bottom = min(rows), max(rows)
                self.assertEqual(bottom - top, SLOT_HEIGHT - 1)
                above = sum(weight for (_, y), weight in sides.items() if y == top)
                below = sum(weight for (_, y), weight in sides.items() if y == bottom)
                self.assertGreater(above, 0.3)
                self.assertAlmostEqual(above, below, delta=0.05)

    def test_doorways_are_expected_on_the_middle_lines_of_rooms(self):
        # The interior is nine by four with its middle at (4, 2). A corridor to a neighbour leaves on that row or column unless it turns
        # inside the room.
        cells = [*self.room(0, 0, 11, 6), tile(77, 20, wall=True)]
        memory = memory_of([{**cell, "position": {**cell["position"], "x": cell["position"]["x"] - 1,
                                                  "y": cell["position"]["y"] - 1}} for cell in cells])
        weights = {memory.coordinates(key)[1:]: weight for key, weight in doorway_weights(memory, 0).items()}
        east = {at: weight for at, weight in weights.items() if at[0] == 9}
        south = {at: weight for at, weight in weights.items() if at[1] == 4}
        self.assertEqual(max(east, key=east.get), (9, 2))
        self.assertEqual(max(south, key=south.get), (4, 4))
        self.assertGreater(south[4, 4], 5 * south[0, 4])

    def test_a_seen_room_out_of_reach_is_still_worth_a_door(self):
        # A teleport can leave both rooms known with no route between them.
        cells = [*self.room(0, 0, 11, 6), *self.room(30, 0, 11, 6), tile(77, 20, wall=True)]
        memory = memory_of([{**cell, "position": {**cell["position"], "x": cell["position"]["x"] - 1,
                                                  "y": cell["position"]["y"] - 1}} for cell in cells])
        near = {key for key in memory.cells if not memory.cells[key].wall and memory.coordinates(key)[1] < 15}
        both = {key for key in memory.cells if not memory.cells[key].wall}

        def facing_the_other_room(reachable):
            return sum(weight for key, weight in doorway_weights(memory, 0, reachable).items()
                       if memory.coordinates(key)[1] == 9)
        # A corridor to the slot below can also leave by the east wall, so some weight remains either way.
        self.assertGreater(facing_the_other_room(near), 3 * facing_the_other_room(both))

    def test_a_search_site_that_cannot_be_approached_is_set_aside(self):
        turn, memory = self.searchable_room(lit=False)
        player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=4)
        offered = []

        def approach(_turn, _memory, sites, *_args, **_kwargs):
            offered.append(*sites)
            return None if len(offered) == 1 else (Move(Direction.WEST), "search")

        with patch.object(player, "ready_search", return_value=object()), \
                patch.object(player, "search_at_sites", side_effect=approach):
            self.assertEqual(player.search_promising_site(turn, memory), (Move(Direction.WEST), "search"))
            self.assertEqual(len(set(offered)), 2)
            # Walking between sites without ever searching is not progress either.
            for _ in range(200):
                player.search_promising_site(turn, memory)
        self.assertGreater(len(set(offered)), 2)

    def test_a_side_that_shows_a_doorway_is_a_poorer_prospect(self):
        # The room fills the squares around the origin, so its east wall stands at x = 5.
        cells = [*self.room(-3, -2, 9, 5), tile(74, 18, wall=True)]
        opened = [{**square, "wall": False} if square["key"] == "5,0" else square for square in cells]
        closed, partly = (doorway_weights(memory_of(floor), 0) for floor in (cells, opened))
        self.assertLess(partly["5,1"], closed["5,1"])
        self.assertEqual(partly["0,2"], closed["0,2"])

    def test_frontiers_near_an_unmapped_slot_score_better(self):
        cells = [*self.room(0, 0, 10, 6, stairs=True), tile(77, 20, wall=True)]
        memory = memory_of([{**cell, "position": {**cell["position"], "x": cell["position"]["x"] - 1,
                                                  "y": cell["position"]["y"] - 1}} for cell in cells])
        scores = frontier_scores(memory, 0, {"1,1", "8,4"})
        self.assertLess(scores["8,4"], scores["1,1"])

    def test_leftover_value_favours_wide_views_and_small_remnants(self):
        # A row of three edges and a lone one. The row's middle square is unknown on one side only.
        memory = memory_of([tile(x, y) for x in range(5) for y in range(2)] + [tile(20, 0)])
        frontier = {"1,1", "2,1", "3,1", "20,0"}
        value = leftover_value(memory, frontier)
        self.assertEqual(value.keys(), frontier)
        self.assertAlmostEqual(value["2,1"], 1 + LONE_REMNANT_VALUE / 3)
        self.assertAlmostEqual(value["20,0"], 4 + LONE_REMNANT_VALUE)

    def test_a_floor_whose_stairs_are_known_is_finished_without_chasing_rooms(self):
        # The nearer edge to the west is a leftover. The far one to the east faces the unmapped rooms.
        for stairs, expected in ((False, "5,0"), (True, "-3,0")):
            with self.subTest(stairs=stairs):
                cells = [tile(x, 0) for x in range(-3, 6)]
                cells += [tile(x, y, wall=True) for x in range(-3, 6) for y in (-1, 1)]
                cells = [{**square, "stairs_down": stairs and square["key"] == "1,0"} for square in cells]
                player = Adventurer(26, DEFAULT_OBJECTIVE_IDENTITY, depth=5)
                turn = player_turn(cells)
                player.observe(turn)
                memory = player.maps[5]
                with (patch("rogue_player.frontier_scores", return_value={"-3,0": 9.0, "5,0": 0.0}),
                      patch.object(memory, "toward_avoiding_traps", return_value=None) as route):
                    player._toward_useful_unexplored(turn, memory)
                self.assertEqual(route.call_args_list[0].args[1], {expected})


if __name__ == "__main__":
    unittest.main()
