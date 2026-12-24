"""Use ordinary character actions to exercise the authored Rogue tutorial."""
import tomllib
import unittest
from pathlib import Path

from headless_frames import transcript_frames
from process_harness import ProcessTestCase, settle_rogue_action, underfoot


def view(frame):
    return frame["state"]["observation"]


def goal(frame):
    current = view(frame)["combat"].get("goal")
    return "".join(part["text"] for part in current["segments"]) if current else None


class TutorialContent(unittest.TestCase):
    def test_stock_content_except_training_food_reserve_and_device_charges(self):
        scenarios = Path(__file__).resolve().parents[1] / "scenarios"
        rules = (scenarios / "rogue" / "rules.toml").read_bytes()
        old = b"initial = 1300, maximum = 2000"
        self.assertEqual(rules.count(old), 1)
        self.assertEqual((scenarios / "rogue-tutorial" / "rules.toml").read_bytes(),
                         rules.replace(old, b"initial = 304, maximum = 2000"))
        for name in ("catalog/actors.toml", "catalog/bodies.toml",
                     "catalog/creatures.toml", "catalog/items.toml"):
            with self.subTest(name=name):
                stock = (scenarios / "rogue" / name).read_bytes()
                if name == "catalog/items.toml":
                    charges = b'definition = "rogue.wand_light"\ninitial_charges = { minimum = 10, maximum = 19 }'
                    self.assertEqual(stock.count(charges), 1)
                    stock = stock.replace(charges, charges.replace(b"10, maximum = 19", b"14, maximum = 14"))
                self.assertEqual(stock, (scenarios / "rogue-tutorial" / name).read_bytes())


    def test_character_differences_are_only_for_teaching(self):
        scenarios = Path(__file__).resolve().parents[1] / "scenarios"

        def manifest(name):
            return tomllib.loads((scenarios / name / "scenario.toml").read_text(encoding="utf-8"))

        rogue, tutorial = manifest("rogue"), manifest("rogue-tutorial")
        self.assertTrue(rogue["capabilities"].pop("npc_stair_traversal"))
        self.assertFalse(tutorial["capabilities"].pop("npc_stair_traversal"))
        for key in ("modules", "ruleset", "capabilities", "factions", "ai_profiles"):
            self.assertEqual(tutorial[key], rogue[key], key)
        original, apprentice = rogue["characters"][0], tutorial["characters"][0]
        self.assertEqual(apprentice.pop("anchor"), "1/start")
        original.pop("anchor")
        self.assertEqual(apprentice["creature"].pop("name"), "Apprentice")
        original["creature"].pop("name")
        for identity in ("item.scroll.identify-potion", "item.scroll.remove-curse", "item.scroll.identify-wand",
                         "item.potion.blindness", "item.potion.see-invisible", "item.ring.ring-sustain-strength"):
            apprentice["known_identities"].remove(identity)
        original["loadout"].remove({"archetype": "rogue.ration", "quantity": 1})
        # The firing line demonstrates a stuck weapon and ordinary Remove Curse.
        bow = original["loadout"].index({"archetype": "rogue.starting_shortbow", "quantity": 1})
        original["loadout"][bow] = {"archetype": "rogue.shortbow", "quantity": 1}
        self.assertEqual(apprentice, original)


class RogueTutorialProcesses(ProcessTestCase):
    def play(self, player, action, *, survive=True):
        frame = self.act(player, action)
        self.assertIsNone(frame["error"], action)
        return settle_rogue_action(self, player, frame, survive=survive)

    def walk(self, player, direction, count=1):
        for _ in range(count):
            frame = self.play(player, {"type": "move", "direction": direction})
        return frame

    @staticmethod
    def adjacent_door(frame, x=1):
        return next((cell["door"] for cell in view(frame)["visible_cells"]
                     if cell.get("door") and cell["position"] == {"x": x, "y": 0, "z": 0}), None)

    def open(self, player, frame, x=1):
        door = self.adjacent_door(frame, x)
        self.assertIsNotNone(door, "expected a disclosed adjacent door")
        return self.play(player, {"type": "set_door", "door": door["id"], "open": True})

    def take(self, player, frame, item_class, *, identity=None):
        objects = [row["item"] for row in view(frame)["ground_items"]
                   if row["position"] == {"x": 0, "y": 0, "z": 0}
                   and row["item"]["class"] == item_class
                   and (identity is None or row["item"]["identity"] == identity)]
        self.assertEqual(len(objects), 1, objects)
        return self.play(player, {"type": "take", "item": objects[0]["id"]})

    @staticmethod
    def item(frame, item_class):
        return next(item for item in view(frame)["inventory"] if item["class"] == item_class)

    @staticmethod
    def identity(frame, identity):
        return next(item for item in view(frame)["inventory"] if item["identity"] == identity)

    def use(self, player, ability, aim):
        return self.play(player, {"type": "use_ability", "id": ability,
                                  "invocation": {"aim": aim, "weapon": {"kind": "default"}}})

    def discover_door(self, player, frame):
        for _ in range(15):
            if self.adjacent_door(frame):
                return frame
            frame = self.use(player, "rogue.search",
                             {"kind": "actor_target", "target": view(frame)["self_target"]})
        self.fail("ordinary Search did not reveal the secret entrance")

    def provisions(self, player):
        frame = self.walk(player, "east", 2)
        self.assertEqual(goal(frame), "Open the east door: press o, then Right Arrow.")
        self.open(player, frame)
        frame = self.walk(player, "east", 5)
        refused = self.open(player, frame)
        self.assertFalse(self.adjacent_door(refused)["open"])
        frame = self.walk(player, "west", 2)
        frame = self.take(player, frame, "food")
        self.assertEqual(goal(frame), "If hungry, press e and choose the ration. Then go east.")
        return frame

    def approach_secret(self, player):
        frame = self.walk(player, "east", 7)
        self.assertEqual(goal(frame), "At the dark east wall: s to Search, then o to open.")
        self.assertIsNone(self.adjacent_door(frame))
        return frame

    def descend(self, player):
        frame = self.approach_secret(player)
        frame = self.open(player, self.discover_door(player, frame))
        self.assertEqual(goal(frame), "Go east and find the down stairs.")
        stair = self.walk(player, "east", 6)
        self.assertEqual(goal(stair), "Stand on > and press > to go down.")
        frame = self.walk(player, "down")
        self.assertEqual(view(frame)["level_name"], "Trial Cellar")
        return frame

    def fight(self, player):
        frame = self.open(player, self.walk(player, "east", 2))
        for _ in range(25):
            if goal(frame) == "Look for supplies beyond the guard.":
                return frame
            enemies = [row for row in view(frame)["visible_actors"]
                       if row.get("asset") == "creature.rogue.emu"]
            adjacent = next((row for row in enemies if row["position"]["z"] == 0
                             and max(abs(row["position"][axis]) for axis in ("x", "y")) == 1), None)
            if adjacent:
                frame = self.use(player, "basic_melee", {"kind": "actor_target", "target": adjacent["id"]})
            else:
                frame = self.walk(player, "east")
        self.fail("normal combat did not open the guard gate")

    def to_cellar(self, *, seed=42):
        server = self.server(scenario="rogue-tutorial", seed=seed)
        player, frame = self.client()
        self.assertEqual(goal(frame), "Press Right Arrow to walk east to the door.")
        self.provisions(player)
        self.descend(player)
        return server, player

    def to_cellar_stairs(self, player, frame):
        stairs = next(row["position"] for row in view(frame)["visible_cells"] if row.get("stairs_up"))
        return self.walk(player, "west", -stairs["x"])

    def test_hunger_appears_on_normal_walk_and_eating_clears_it(self):
        self.server(scenario="rogue-tutorial", seed=42)
        player, initial = self.client()

        def nutrition(frame):
            return view(frame)["combat"]["own_stats"]["nutrition"]

        self.assertEqual(nutrition(initial)["hunger"], "nourished")
        ration = self.provisions(player)
        self.assertEqual(nutrition(ration)["hunger"], "hungry")
        food = self.item(ration, "food")
        ate = self.play(player, {"type": "eat", "item": food["id"]})
        self.assertGreater(int(nutrition(ate)["reserve"]), int(nutrition(ration)["reserve"]))
        self.assertEqual(nutrition(ate)["hunger"], "nourished")
        self.assertTrue(all(item["id"] != food["id"] for item in view(ate)["inventory"]))
        self.descend(player)

    def test_provision_gate_and_objective_survive_restart(self):
        server = self.server(scenario="rogue-tutorial", seed=42)
        player, _ = self.client()
        self.provisions(player)
        player.stop()
        server.stop()
        self.server(seed=None)
        player, restored = self.client()
        self.assertEqual(goal(restored), "If hungry, press e and choose the ration. Then go east.")
        self.assertEqual(view(restored)["combat"]["own_stats"]["nutrition"]["hunger"], "hungry")
        self.assertEqual(self.item(restored, "food")["quantity"], "1")
        self.descend(player)

    def test_dark_teaching_door_requires_paid_search_on_former_passive_seed(self):
        server = self.server(scenario="rogue-tutorial", seed=2)
        player, _ = self.client()
        self.provisions(player)
        self.approach_secret(player)
        for _ in range(7):
            frame = self.play(player, {"type": "wait"})
            self.assertIsNone(self.adjacent_door(frame))
        self.walk(player, "west")
        frame = self.walk(player, "east")
        self.assertIsNone(self.adjacent_door(frame))
        # The transient search reminder has passed. The next action must
        # still be understandable after the client and server both restart.
        player.stop()
        server.stop()
        self.server(seed=None)
        player, restored = self.client()
        self.assertEqual(goal(restored), "At the dark east wall: s to Search, then o to open.")
        self.assertIsNone(self.adjacent_door(restored))
        found = self.discover_door(player, restored)
        door = self.adjacent_door(found)
        self.assertFalse(door["open"], "finding the door does not open it")
        opened = self.open(player, found)
        self.assertTrue(self.adjacent_door(opened)["open"])
        self.assertEqual(goal(opened), "Go east and find the down stairs.")

    def test_paid_identify_and_escape(self):
        self.complete_trial(identify=True)

    def test_declining_paid_identify_does_not_block_escape(self):
        self.complete_trial(identify=False)

    def complete_trial(self, *, identify):
        server, player = self.to_cellar()
        frame = self.fight(player)
        self.to_cellar_stairs(player, frame)
        self.walk(player, "up")
        self.walk(player, "west", 18)
        empty = self.walk(player, "up")
        self.assertEqual(view(empty)["level_name"], "Surface")
        self.assertFalse(view(empty)["combat"]["victory"])
        self.walk(player, "down")
        self.walk(player, "east", 18)
        self.walk(player, "down")
        frame = self.walk(player, "east", 13)
        frame = self.take(player, frame, "potion")
        old = self.item(frame, "potion")
        self.assertFalse(old["identified"])
        frame = self.take(player, frame, "scroll")
        frame = self.play(player, {"type": "read", "item": self.item(frame, "scroll")["id"]})
        pending = view(frame)["interactions"]["identification"]
        self.assertIsNotNone(pending)
        self.assertFalse(any(item["class"] == "scroll" for item in view(frame)["inventory"]))
        target = self.item(frame, "potion")["id"] if identify else None
        frame = self.play(player, {"type": "identify", "choice": pending["choice"], "item": target})
        self.assertIsNone(view(frame)["interactions"]["identification"])
        new = self.item(frame, "potion")
        self.assertEqual(new["identified"], identify)
        self.assertEqual(new["appearance"], old["appearance"])
        self.assertEqual(new["asset"], old["asset"])
        if identify:
            self.assertEqual(new["identity"], "item.potion.healing")
            self.assertNotEqual(new["name"], old["name"])
        else:
            self.assertEqual(new["name"], old["name"])
        self.walk(player, "east", 5)
        vault = self.walk(player, "down")
        self.assertEqual(view(vault)["level_name"], "The Quiet Vault")
        frame = self.walk(player, "east", 2)
        self.open(player, self.discover_door(player, frame))
        frame = self.walk(player, "east", 5)
        frame = self.take(player, frame, "amulet")
        dropped = self.play(player, {"type": "drop", "item": self.item(frame, "amulet")["id"]})
        self.assertEqual(goal(dropped), "Recover the dropped Amulet before leaving.")
        carrying = self.take(player, dropped, "amulet")
        player.stop()
        server.stop()
        self.server(seed=None)
        player, restored = self.client()
        self.assertEqual(goal(restored), goal(carrying))
        self.assertEqual(self.item(restored, "amulet")["identity"], "item.amulet.amulet-of-yendor")
        self.walk(player, "west", 3)
        frame = self.walk(player, "south", 3)
        self.open(player, frame, x=-1)
        self.walk(player, "west", 4)
        self.walk(player, "north", 3)
        self.walk(player, "up")
        self.walk(player, "west", 18)
        self.walk(player, "up")
        exit_stair = self.walk(player, "west", 18)
        self.assertEqual(goal(exit_stair), "Carry the Amulet onto the final < and press < to climb.")
        self.assertFalse(view(exit_stair)["combat"]["victory"])
        won = self.play(player, {"type": "move", "direction": "up"}, survive=False)
        self.assertEqual(view(won)["level_name"], "Surface")
        self.assertTrue(view(won)["combat"]["victory"])
        self.assertIsNone(goal(won))

    def test_escape_via_visible_route_and_remembered_stairs_without_optional_lessons(self):
        server, player = self.to_cellar(seed=7)
        frame = self.fight(player)
        self.to_cellar_stairs(player, frame)
        self.walk(player, "east", 18)
        vault = self.walk(player, "down")
        self.assertEqual(view(vault)["level_name"], "The Quiet Vault")
        stairs, = [cell["key"] for cell in view(vault)["visible_cells"] if cell["stairs_up"]]
        # The sighted doorway is on the south route. No Search, loot from the
        # bench, bow practice, or practice rooms are needed for the finale.
        self.walk(player, "south", 3)
        frame = self.walk(player, "east", 2)
        self.open(player, frame)
        self.walk(player, "east", 5)
        frame = self.walk(player, "north", 3)
        before_pickup = len(player.transcript)
        carrying = self.take(player, frame, "amulet")
        guidance = [message["text"]
                    for row in transcript_frames(player.transcript, before_pickup)
                    for message in row.get("user_messages", []) if message["style"] == "tutorial"]
        self.assertTrue(any("_ then <" in message and "does not climb" in message
                            for message in guidance), guidance)
        self.assertFalse(view(carrying)["combat"]["victory"])
        self.assertFalse(any(cell["key"] == stairs for cell in view(carrying)["visible_cells"]))
        player.stop()
        server.stop()
        self.server(seed=None)
        player, restored = self.client()
        if not restored["map_hydration"]["complete"]:
            restored = self.frame(player, lambda row: any(
                row.get("map_hydration", {}).get(status)
                for status in ("complete", "failed", "limited")))
        self.assertTrue(restored["map_hydration"]["complete"], restored["map_hydration"])
        self.assertFalse(any(cell["key"] == stairs for cell in view(restored)["visible_cells"]))
        remembered, = [cell for cell in restored["memory"] if cell["key"] == stairs]
        self.assertTrue(remembered["stairs_up"])
        current = self.request(player, {"type": "snapshot"})
        accepted = self.request(player, {
            "type": "command", "context": current["input_context"], "branch": current["branch"],
            "command": {"type": "travel", "expected_revision": current["state"]["revision"],
                        "destination": remembered["key"]},
        })
        self.assertIsNone(accepted["error"])

        def settled(row):
            travel = row.get("travel")
            return travel and travel["phase"] != "active"

        if not settled(accepted):
            self.frame(player, settled)
        arrived = self.request(player, {"type": "snapshot"})
        self.assertIsNone(arrived["error"])
        self.assertEqual(arrived["travel"]["phase"], "arrived")
        self.assertEqual(view(arrived)["level_name"], "The Quiet Vault")
        self.assertEqual(underfoot(arrived["state"])["key"], stairs)
        self.assertFalse(view(arrived)["combat"]["victory"])
        self.walk(player, "up")
        self.walk(player, "west", 18)
        self.walk(player, "up")
        self.walk(player, "west", 18)
        won = self.play(player, {"type": "move", "direction": "up"}, survive=False)
        self.assertTrue(view(won)["combat"]["victory"])

    def test_retreat_recovers_health_and_waiting_spends_food(self):
        server, player = self.to_cellar()
        self.walk(player, "east", 2)
        self.walk(player, "west", 2)
        healthy = self.walk(player, "up")
        self.assertEqual(view(healthy)["combat"]["hp"], view(healthy)["combat"]["max_hp"])
        self.assertEqual(goal(healthy), "Open the guard's door: o, then Right Arrow.")
        self.walk(player, "down")
        frame = self.open(player, self.walk(player, "east", 2))
        self.assertEqual(goal(frame), "Get past the cellar guard.")

        def health(picture):
            return int(view(picture)["combat"]["hp"])

        def reserve(picture):
            return view(picture)["combat"]["own_stats"]["nutrition"]["reserve"]

        for _ in range(20):
            if health(frame) < int(view(frame)["combat"]["max_hp"]):
                break
            frame = self.play(player, {"type": "wait"})
        else:
            self.fail("standard emu must injure the character in the doorway")
        self.walk(player, "west", 2)
        landing = self.walk(player, "up")
        self.assertEqual(view(landing)["level_name"], "Practice Hall")
        recovery_goal = "Wait here to recover, then return to the guard."
        self.assertEqual(goal(landing), recovery_goal)
        self.assertLess(health(landing), int(view(landing)["combat"]["max_hp"]))
        player.stop()
        server.stop()
        self.server(seed=None)
        player, frame = self.client()
        self.assertEqual(goal(frame), recovery_goal)
        self.assertEqual(health(frame), health(landing))
        for _ in range(80):
            frame = self.play(player, {"type": "wait"})
            self.assertGreaterEqual(health(frame), health(landing))
            if health(frame) > health(landing):
                break
        else:
            self.fail("safe waiting did not restore Health")
        self.assertLess(reserve(frame), reserve(landing))
        meal = self.item(frame, "food")
        ate = self.play(player, {"type": "eat", "item": meal["id"]})
        self.assertGreater(reserve(ate), reserve(frame))
        self.assertFalse(any(item["class"] == "food" for item in view(ate)["inventory"]))
        returned = self.walk(player, "down")
        self.assertEqual(view(returned)["level_name"], "Trial Cellar")
        self.assertEqual(goal(returned), "Get past the cellar guard.")

    def test_optional_bow_practice_uses_one_arrow_and_curse_can_be_removed(self):
        _, player = self.to_cellar()
        frame = self.walk(player, "north")
        mace = self.identity(frame, "item.weapon.mace")
        bow = self.identity(frame, "item.weapon.shortbow")
        self.play(player, {"type": "unequip", "item": mace["id"]})
        self.play(player, {"type": "equip", "item": bow["id"], "slot": 0})
        self.walk(player, "north")
        line = self.walk(player, "east")
        arrows = self.identity(line, "item.weapon.arrow")
        bow = self.identity(line, "item.weapon.shortbow")
        self.assertTrue(any(cell["position"] == {"x": 0, "y": 3, "z": 0} and not cell["wall"]
                            for cell in view(line)["visible_cells"]))
        launch = {"kind": "launch", "launcher": {"item": bow["id"], "socket": 0},
                  "ammunition": arrows["id"]}
        fired = self.use(player, "rogue.launch",
                         {"kind": "cell_projectile", "offset": [0, 3, 0], "delivery": launch})
        self.assertEqual(int(self.identity(fired, "item.weapon.arrow")["quantity"]), int(arrows["quantity"]) - 1)
        self.assertGreater(int(view(fired)["tick"]), int(view(line)["tick"]))
        bow = self.identity(fired, "item.weapon.shortbow")
        stuck = self.play(player, {"type": "unequip", "item": bow["id"]})
        self.assertIn(bow["id"], view(stuck)["interactions"]["curse_blocked"])
        with_scroll = self.take(player, stuck, "scroll")
        cured = self.play(player, {"type": "read", "item": self.item(with_scroll, "scroll")["id"]})
        bow = self.identity(cured, "item.weapon.shortbow")
        cleared = self.play(player, {"type": "unequip", "item": bow["id"]})
        self.assertFalse(any(row["equipped_slot"] == 0 for row in view(cleared)["interactions"]["inventory"]))
        mace = self.identity(cleared, "item.weapon.mace")
        self.play(player, {"type": "equip", "item": mace["id"], "slot": 0})
        self.walk(player, "west")
        self.walk(player, "south", 2)
        self.fight(player)

    def test_optional_gear_practice_uses_ordinary_equipment_and_ring_hunger(self):
        _, player = self.to_cellar()
        self.to_cellar_stairs(player, self.fight(player))
        self.walk(player, "east", 13)
        before_practice = len(player.transcript)
        frame = self.walk(player, "north")
        objective = "Continue east toward the vault stairs."
        self.assertEqual(goal(frame), objective)

        def interaction(frame, item):
            return next(row for row in view(frame)["interactions"]["inventory"] if row["item"] == item)

        for identity in ("item.armor.ring-mail", "item.weapon.mace"):
            item = self.identity(frame, identity)["id"]
            slot = interaction(frame, item)["equipped_slot"]
            self.assertIsNotNone(slot)
            frame = self.play(player, {"type": "unequip", "item": item})
            self.assertIsNone(interaction(frame, item)["equipped_slot"])
            frame = self.play(player, {"type": "equip", "item": item, "slot": slot})
            self.assertEqual(interaction(frame, item)["equipped_slot"], slot)

        frame = self.walk(player, "north")
        frame = self.take(player, frame, "ring")
        ring = self.identity(frame, "item.ring.ring-sustain-strength")["id"]
        slot_id = interaction(frame, ring)["slot"]["id"]
        slot = next(i for i, row in enumerate(view(frame)["interactions"]["slots"])
                    if row["id"] == slot_id)

        def spending(frame):
            def reserve(picture):
                return view(picture)["combat"]["own_stats"]["nutrition"]["reserve"]

            after = frame
            for _ in range(4):
                after = self.play(player, {"type": "wait"})
            self.assertEqual(int(view(after)["tick"]) - int(view(frame)["tick"]), 400)
            return after, reserve(frame) - reserve(after)

        frame, bare = spending(frame)
        frame = self.play(player, {"type": "equip", "item": ring, "slot": slot})
        self.assertEqual(interaction(frame, ring)["equipped_slot"], slot)
        frame, wearing = spending(frame)
        self.assertGreater(wearing, bare)
        frame = self.play(player, {"type": "unequip", "item": ring})
        self.assertIsNone(interaction(frame, ring)["equipped_slot"])
        frame, removed = spending(frame)
        self.assertEqual(removed, bare)
        self.assertEqual(goal(frame), objective)
        guidance = [message["text"]
                    for row in transcript_frames(player.transcript, before_practice)
                    for message in row.get("user_messages", []) if message["style"] == "tutorial"]
        for expected in ("uppercase T", "#remove", "Uppercase P", "extra food"):
            self.assertTrue(any(expected in message for message in guidance), guidance)

    def test_optional_trap_search_examination_and_detour(self):
        # A seed whose passive perception misses the trap, leaving it to Search.
        _, player = self.to_cellar(seed=5)
        self.to_cellar_stairs(player, self.fight(player))
        self.walk(player, "east", 16)
        self.walk(player, "south")
        frame = self.walk(player, "down")
        self.assertEqual(view(frame)["level_name"], "The Crooked Passage")
        frame = self.walk(player, "east")

        def trap_now(picture):
            return next((row["trap"] for row in view(picture)["visible_cells"]
                         if row.get("trap") and row["trap"]["reachable"]), None)

        self.assertIsNone(trap_now(frame))
        for _ in range(15):
            frame = self.use(player, "rogue.search",
                             {"kind": "actor_target", "target": view(frame)["self_target"]})
            trap = trap_now(frame)
            if trap:
                break
        else:
            self.fail("ordinary Search did not disclose the trap")
        self.assertIsNone(trap["family"])
        tick = view(frame)["tick"]
        examined = self.play(player, {"type": "examine_trap", "trap": trap["id"]})
        self.assertEqual(view(examined)["tick"], tick)
        self.assertEqual(trap_now(examined)["family"], "rust")
        self.walk(player, "south")
        self.walk(player, "east", 3)
        cache = self.walk(player, "north")
        coins = self.take(player, cache, "coin")
        self.assertEqual(self.item(coins, "coin")["quantity"], "5")

    def test_optional_lamp_wand_charges_and_blindness(self):
        self.check_lamp_drill(seed=42, form="wand")

    def test_optional_lamp_staff_charges_and_blindness(self):
        self.check_lamp_drill(seed=1, form="staff")

    def check_lamp_drill(self, *, seed, form):
        _, player = self.to_cellar(seed=seed)
        self.to_cellar_stairs(player, self.fight(player))
        self.walk(player, "east", 15)
        start = self.walk(player, "down")
        self.assertEqual(view(start)["level_name"], "Lamp Practice")

        def sees_coins(frame):
            return any(row["item"]["class"] == "coin" for row in view(frame)["ground_items"])

        self.assertFalse(sees_coins(start))
        carried = self.take(player, start, "tool")
        torch = self.item(carried, "tool")["id"]
        slots = view(carried)["interactions"]["slots"]
        held = next(i for i, slot in enumerate(slots) if slot["id"] == "held_light")
        equip = self.play(player, {"type": "equip", "item": torch, "slot": held})
        self.assertFalse(sees_coins(equip))
        lit = self.play(player, {"type": "ignite", "item": torch})
        self.assertTrue(sees_coins(lit))
        dark = self.play(player, {"type": "extinguish", "item": torch})
        self.assertFalse(sees_coins(dark))

        before_device = len(player.transcript)
        spot = self.walk(player, "south")
        carried = self.take(player, spot, "wand")
        device = self.item(carried, "wand")
        self.assertFalse(device["identified"])
        self.assertTrue(device["appearance"].endswith(f" {form}"), device)
        guidance = [message["text"]
                    for row in transcript_frames(player.transcript, before_device)
                    for message in row.get("user_messages", []) if message["style"] == "tutorial"]
        self.assertTrue(any("Press z to zap a wand or staff" in message for message in guidance),
                        guidance)
        lit = self.play(player, {"type": "zap", "item": device["id"],
                                 "aim": {"kind": "direction", "direction": "east"}})
        self.assertTrue(sees_coins(lit))
        self.assertEqual(self.item(lit, "wand")["identity"], "item.wand.wand-light")
        self.assertEqual(self.item(lit, "wand")["name"], f"{form} of light")
        self.walk(player, "north")
        self.walk(player, "up")
        self.assertTrue(sees_coins(self.walk(player, "down")))
        self.walk(player, "south")
        bench = self.walk(player, "east")
        pair = self.take(player, self.take(player, bench, "wand"), "scroll")
        devices = [row for row in view(pair)["inventory"] if row["class"] == "wand"]
        self.assertEqual(len(devices), 2)
        self.assertTrue(all(row["identity"] == "item.wand.wand-light" for row in devices))
        first, twin = (row["id"] for row in devices)

        def charges(frame):
            return {row["item"]: row["charges"] for row in view(frame)["interactions"]["inventory"]
                    if row["item"] in (first, twin)}

        self.assertEqual(charges(pair), {first: None, twin: None})
        reading = self.play(player, {"type": "read", "item": self.item(pair, "scroll")["id"]})
        pending = view(reading)["interactions"]["identification"]
        learned = self.play(player, {"type": "identify", "choice": pending["choice"], "item": first})
        count = charges(learned)[first]
        self.assertGreater(count, 0)
        self.assertIsNone(charges(learned)[twin])
        used = self.play(player, {"type": "zap", "item": first, "aim": {"kind": "self_target"}})
        self.assertEqual(charges(used), {first: count - 1, twin: None})

        bench = self.walk(player, "east", 3)
        blindness, remedy = "item.potion.blindness", "item.potion.see-invisible"
        for identity in (blindness, remedy):
            bench = self.take(player, bench, "potion", identity=identity)

        def drink(frame, identity):
            return self.play(player, {"type": "drink", "item": self.identity(frame, identity)["id"]})

        blind = drink(bench, blindness)
        self.assertLess(len(view(blind)["visible_cells"]), len(view(bench)["visible_cells"]))
        restored = drink(blind, remedy)
        self.assertEqual(view(restored)["visible_cells"], view(bench)["visible_cells"])
