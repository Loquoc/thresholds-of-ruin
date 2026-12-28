"""Equipment and consumption through the ASCII client's native keyboard."""
import json
import re
import shutil
import subprocess
import tomllib
import unittest

from process_harness import ROOT, ProcessTestCase, read_capture
from interactions_process_support import acquire_unexamined_potions


class AsciiInteractionProcesses(ProcessTestCase):
    graphical = True

    def test_inventory_pages_and_inspects_a_long_name_in_the_native_window(self):
        from arena_matrix import toml_source

        package = self.directory / "inventory-pages"
        shutil.copytree(ROOT / "scenarios/tests/interactions", package)
        scenario = package / "scenario.toml"
        definition = tomllib.loads(scenario.read_text(encoding="utf-8"))
        definition["id"] = "inventory-pages"
        loadout = []
        suffix = "with words that extend past the edge of the visible inventory row"
        for i in range(31):
            key = f"inventory-page-{i:02d}"
            definition["archetypes"][key] = {
                "identity": f"item.misc.{key}", "class": "misc", "name": f"keepsake {i:02d} {suffix}",
            }
            loadout.append({"archetype": key, "quantity": 1})
        definition["characters"][0]["loadout"] = loadout
        scenario.write_text(toml_source(definition), encoding="utf-8")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        self.server(scenario=package)
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        initial = self.ascii_frame(window, lambda frame: frame["state"] and not frame["busy"])
        native = self.native_keys(window)
        first = self.native_press(window, native, "i", "inventory")
        self.assertEqual(first["inventory_page"], "Page 1/2")
        self.assertEqual(len(first["inventory_rows"]), 25)
        native("Shift_L", True)
        try:
            later = self.native_press(window, native, "period", "descend")
        finally:
            native("Shift_L", False)
        self.assertEqual(later["inventory_page"], "Page 2/2")
        total = len(initial["state"]["observation"]["inventory"])
        self.assertGreaterEqual(total, len(loadout))
        self.assertEqual(len(later["inventory_rows"]), total - 25)
        self.assertTrue(set(first["inventory_item_ids"]).isdisjoint(later["inventory_item_ids"]))
        inspected = self.native_press(window, native, "Return", "enter")
        details = inspected["inventory_detail_rows"]
        self.assertGreater(len(details), 1)
        self.assertEqual(" ".join(details), later["inventory_rows"][later["inventory_highlight"]])
        self.assertTrue(" ".join(details).endswith(suffix))
        self.assertTrue(all(len(line) <= 64 for line in details))
        self.assertEqual(inspected["state"], initial["state"])
        self.assertEqual(inspected["history"], initial["history"])

    def test_understone_look_inspects_limestone_in_a_presented_frame(self):
        self.server(scenario="understone-passage", seed=7)
        window, initial = self.window()
        observation = initial["state"]["observation"]
        feet = observation["position"]
        # Inspect the nearest disclosed wall at foot height through the normal cursor.
        walls = [cell for cell in observation["visible_cells"]
                 if cell["wall"] and cell["lit"] and cell.get("visible_faces")
                 and cell["position"]["z"] == feet["z"]]
        self.assertTrue(walls)
        wall = min(walls, key=lambda c: abs(c["position"]["x"] - feet["x"])
                   + abs(c["position"]["y"] - feet["y"]))
        self.key(window, "look")
        for axis, negative, positive in (("x", "left", "right"), ("y", "up", "down")):
            distance = wall["position"][axis] - feet[axis]
            for _ in range(abs(distance)):
                self.key(window, negative if distance < 0 else positive)
        looked = self.key(window, "look")
        self.assertIn("pale limestone", looked["messages"]["turn"])
        self.assertEqual(looked["state"], initial["state"])

    def test_batch_transfers_two_pages_once_and_cancel_is_free(self):
        from arena_matrix import toml_source

        package = self.directory / "ascii-batch-transfer"
        shutil.copytree(ROOT / "scenarios/tests/magic-items", package)
        manifest = package / "scenario.toml"
        definition = tomllib.loads(manifest.read_text(encoding="utf-8"))
        definition["id"] = "ascii-batch-transfer"
        room = package / "regions/1.toml"
        region = tomllib.loads(room.read_text(encoding="utf-8"))
        region["items"] = []
        for i in range(32):
            key = f"batch-token-{i:02d}"
            definition["archetypes"][key] = {
                "identity": f"item.misc.{key}", "class": "misc", "name": f"batch token {i:02d}",
            }
            region["items"].append({"id": 100 + i, "at": region["anchors"]["start"], "archetype": key})
        manifest.write_text(toml_source(definition), encoding="utf-8")
        room.write_text(toml_source(region), encoding="utf-8")
        validation = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                    capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(validation.returncode, 0, validation.stderr)
        self.server(scenario=package)
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        initial = self.ascii_frame(window, lambda frame: frame["state"] and not frame["busy"]
                                   and frame["observation_current"] is True
                                   and frame["can_admit_intention"] is True)

        def view(frame):
            return frame["state"]["observation"]

        native = self.native_keys(window)

        def press(name):
            keys = {"pickup": "comma", "drop": "d", "wait": "space", "tab": "Tab",
                    "enter": "Return", "escape": "Escape", "descend": "period"}
            if name != "descend":
                return self.native_press(window, native, keys[name], name,
                                         wait_for_simulation=False)
            native("Shift_L", True)
            try:
                return self.native_press(window, native, keys[name], name,
                                         wait_for_simulation=False)
            finally:
                native("Shift_L", False)

        def elapsed(before, after):
            return int(view(after)["tick"]) - int(view(before)["tick"])

        def settled_count(frame, count):
            def settled(candidate):
                return (candidate["state"] is not None
                        and not candidate["screen"]["pickup"]
                        and len(view(candidate)["inventory"]) == count
                        and candidate["observation_current"] is True
                        and candidate["character_ready"] is True
                        and candidate["can_admit_intention"] is True)
            return frame if settled(frame) else self.ascii_frame(window, settled)

        self.assertEqual(len(view(initial)["ground_items"]), 32)
        self.assertEqual(view(initial)["inventory"], [])
        press("pickup")
        self.assertEqual(press("descend")["item_picker_page"], "Page 2/3")
        self.assertEqual(press("wait")["transfer_mark_count"], 1)
        self.assertEqual(elapsed(initial, press("escape")), 0)
        self.assertEqual(view(initial)["ground_items"], view(press("pickup"))["ground_items"])

        # An ordinary single pickup gives the cost oracle for the same actor.
        ordinary = settled_count(press("enter"), 1)
        single_cost = elapsed(initial, ordinary)
        self.assertGreater(single_cost, 0)
        press("pickup")
        self.assertEqual(press("wait")["transfer_mark_count"], 1)
        self.assertEqual(press("descend")["item_picker_page"], "Page 2/3")
        self.assertEqual(press("wait")["transfer_mark_count"], 2)
        picked = settled_count(press("enter"), 3)
        self.assertEqual(elapsed(ordinary, picked), single_cost)

        press("drop")
        self.assertEqual(press("tab")["transfer_mark_count"], 3)
        dropped = settled_count(press("enter"), 0)
        self.assertEqual(elapsed(picked, dropped), single_cost)
        self.assertEqual(len(view(dropped)["ground_items"]), len(view(initial)["ground_items"]))

    def pickup_stack_package(self, *, pile_quantity=None, landing_x=2):
        from arena_matrix import toml_source
        from transfer_capacity_service_contracts import fixture

        data = fixture()
        for pile in data["regions"][0]["items"]:
            pile["at"][0] = landing_x
            if pile_quantity is not None:
                pile["quantity"] = pile_quantity
        package = self.directory / "ascii-stack-pickup"
        (package / "regions").mkdir(parents=True)
        (package / "scenario.toml").write_text(toml_source(data["manifest"]), encoding="utf-8")
        (package / "regions/1.toml").write_text(toml_source(data["regions"][0]), encoding="utf-8")
        (package / "rules.toml").write_text(data["rules"], encoding="utf-8")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        return package

    def test_pickup_batch_capacity_explains_refusal_and_preserves_walk(self):
        from transfer_capacity_service_contracts import CAPACITY_MESSAGE

        package = self.pickup_stack_package()
        self.server(scenario=package)
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        initial = self.ascii_frame(window, lambda f: f["state"] and not f["busy"]
                                   and f["observation_current"] and f["can_admit_intention"])
        native = self.native_keys(window)
        walked = self.native_press(window, native, "Right", "right", wait_for_ready=True)
        if not (walked["observation_current"] and walked["can_admit_intention"]):
            walked = self.ascii_frame(window, lambda f: f["observation_current"] and f["can_admit_intention"])
        before = walked["state"]["observation"]
        self.assertFalse(any(row["reachable"] for row in initial["state"]["observation"]["ground_items"]))
        self.assertGreater(int(before["tick"]), int(initial["state"]["observation"]["tick"]))
        self.assertEqual(sum(row["reachable"] for row in before["ground_items"]), 2)
        self.native_press(window, native, "comma", "pickup", wait_for_simulation=False)
        marked = self.native_press(window, native, "Tab", "tab", wait_for_simulation=False)
        self.assertEqual(marked["transfer_mark_count"], 2)
        refused = self.native_press(window, native, "Return", "enter", wait_for_simulation=False)
        refusal_texts = (CAPACITY_MESSAGE, "A selected quantity is unavailable.")
        if not any(text in refused["status"] for text in refusal_texts):
            refused = self.ascii_frame(window, lambda f: any(text in f["status"] for text in refusal_texts))
        self.assertEqual(refused["status"], CAPACITY_MESSAGE)
        after = refused["state"]["observation"]
        for field in ("position", "tick", "inventory", "ground_items"):
            self.assertEqual(after[field], before[field], field)

    def test_auto_pickup_capacity_matches_an_independent_opt_out_walk(self):
        from transfer_capacity_service_contracts import CAPACITY_MESSAGE, LARGE_PILE

        package = self.pickup_stack_package()

        def ready(frame):
            return (frame["state"] is not None and not frame["busy"]
                    and frame["observation_current"] and frame["can_admit_intention"])

        def facts(frame):
            view = frame["state"]["observation"]
            # Fresh saves use different opaque operand IDs. Compare the
            # disclosed quantities, names, positions, and reach instead.
            def item(row):
                return row["class"], row["name"], int(row["quantity"])
            return {
                "position": view["position"], "tick": int(view["tick"]),
                "inventory": sorted(item(row) for row in view["inventory"]),
                "floor": sorted((row["position"]["x"], row["position"]["y"],
                                 row["position"]["z"], row["reachable"], item(row["item"]))
                                for row in view["ground_items"]),
            }

        def walk(label, options):
            self.save = self.directory / (label + ".db")
            server = self.server(scenario=package)
            window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames", *options])
            initial = facts(self.ascii_frame(window, ready))
            native = self.native_keys(window)
            frame = self.native_press(window, native, "Right", "right", wait_for_ready=True)
            if options and frame["status"] != CAPACITY_MESSAGE:
                frame = self.ascii_frame(window, lambda f: f["status"] == CAPACITY_MESSAGE and ready(f))
            elif not ready(frame):
                frame = self.ascii_frame(window, ready)
            final = facts(frame)
            window.stop(save=False)
            server.stop(save=False)
            return initial, final

        before, baseline = walk("without-auto-pickup", [])
        with_setting, refused = walk("with-auto-pickup", ["--auto-pickup", "misc"])
        self.assertEqual(with_setting, before, "configuring auto-pickup spent time or changed stock")
        self.assertGreater(baseline["tick"], before["tick"], "ordinary walk did not settle")
        self.assertEqual([row[2] for row in baseline["inventory"]], [2])
        self.assertEqual([row[-1][-1] for row in baseline["floor"] if row[3]], [LARGE_PILE] * 2)
        self.assertEqual(refused, baseline, "auto-pickup refusal changed the paid walk boundary")

    def test_control_transfer_restores_live_auto_pickup_instead_of_launch_filters(self):
        self.server(scenario=self.pickup_stack_package(pile_quantity=3))
        window = self.launch("tor-client-ascii", [
            "--connect", self.address, "--automation", "--auto-pickup", "wand",
        ])
        self.ascii_frame(window, lambda f: f["has_control"] and not f["busy"])
        self.assertEqual(self.key(window, "pickup_options")["pickup_options"]["categories"], ["wand"])
        self.key(window, "wait")  # Space adds Miscellaneous to the launch filters.
        self.assertTrue(self.key(window, "enter")["auto_pickup_on"])
        self.assertFalse(self.key(window, "release")["has_control"])
        self.assertFalse(self.key(window, "toggle_auto_pickup")["auto_pickup_on"])
        self.assertTrue(self.key(window, "control")["auto_pickup_on"])
        options = self.key(window, "pickup_options")["pickup_options"]
        self.assertCountEqual(options["categories"], ["misc", "wand"])
        self.key(window, "escape")
        self.assertFalse(self.key(window, "toggle_auto_pickup")["auto_pickup_on"])
        self.key(window, "release")
        self.assertFalse(self.key(window, "control")["auto_pickup_on"])

    def test_live_auto_pickup_toggle_preserves_filters_and_costs_no_turn(self):
        self.server(scenario=self.pickup_stack_package(pile_quantity=3))
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])

        def ready(frame):
            return (frame["state"] and not frame["busy"] and frame["observation_current"]
                    and frame["can_admit_intention"])

        initial = self.ascii_frame(window, ready)
        native = self.native_keys(window)

        def press(name, reported, *, shift=False):
            if shift:
                native("Shift_L", True)
            try:
                return self.native_press(window, native, name, reported, wait_for_simulation=False)
            finally:
                if shift:
                    native("Shift_L", False)

        def applied(frame, on):
            if not ready(frame) or frame["auto_pickup_on"] != on:
                frame = self.ascii_frame(window, lambda f: ready(f) and f["auto_pickup_on"] == on)
            self.assertIsNone(frame["pickup_options"])
            return frame["state"]["observation"]["tick"]

        def walk(name, total):
            def collected(frame):
                return ready(frame) and sum(int(item["quantity"]) for item in
                                            frame["state"]["observation"]["inventory"]
                                            if item["name"] == "stack token") == total
            frame = self.native_press(window, native, name, name.lower(), wait_for_ready=True,
                                      wait_for_admission=True)
            return frame if collected(frame) else self.ascii_frame(window, collected)

        self.assertFalse(initial["auto_pickup_on"])
        tick = initial["state"]["observation"]["tick"]
        options = press("o", "pickup_options", shift=True)
        self.assertEqual(len(options["pickup_options"]["categories"]), 14)
        press("Tab", "tab")
        selected = press("space", "wait")
        self.assertEqual(selected["pickup_options"]["categories"], ["misc"])
        self.assertEqual(applied(press("Return", "enter"), True), tick)
        self.assertEqual(applied(press("2", "toggle_auto_pickup", shift=True), False), tick)
        walk("Right", 2)
        back = walk("Left", 2)
        self.assertEqual(applied(press("2", "toggle_auto_pickup", shift=True), True),
                         back["state"]["observation"]["tick"])
        restored = press("o", "pickup_options", shift=True)
        self.assertEqual(restored["pickup_options"], selected["pickup_options"])
        press("Tab", "tab")
        press("Escape", "escape")
        walk("Right", 8)

    def test_auto_pickup_applies_on_the_first_landing_but_not_immediately_after_drop(self):
        package = self.pickup_stack_package(pile_quantity=3)
        self.server(scenario=package)
        window = self.launch("tor-client-ascii", [
            "--connect", self.address, "--report-frames", "--auto-pickup", "misc",
        ])

        def ready(frame):
            return (frame["state"] is not None and not frame["busy"]
                    and frame["observation_current"] and frame["can_admit_intention"])

        def view(frame):
            return frame["state"]["observation"]

        def foot_cell(frame):
            observed = view(frame)
            return next(cell["key"] for cell in observed["visible_cells"]
                        if cell["position"] == observed["position"])

        def quantity(rows):
            return sum(int(row["quantity"]) for row in rows if row["name"] == "stack token")

        def stock(frame):
            observation = view(frame)
            return quantity(observation["inventory"]), quantity(
                row["item"] for row in observation["ground_items"])

        initial = self.ascii_frame(window, ready)
        self.assertEqual(stock(initial), (2, 6))
        native = self.native_keys(window)

        def press(name, reported, *, action=True):
            return self.native_press(window, native, name, reported,
                                     wait_for_simulation=action, wait_for_ready=action,
                                     wait_for_admission=action)

        def settled(frame, expected):
            if ready(frame) and stock(frame) == expected:
                return frame
            return self.ascii_frame(window, lambda f: ready(f) and stock(f) == expected)

        first = settled(press("Right", "right"), (8, 0))
        self.assertNotEqual(foot_cell(first), foot_cell(initial))
        press("d", "drop", action=False)
        marked = press("Tab", "tab", action=False)
        self.assertEqual(marked["transfer_mark_count"], 1)
        dropped = settled(press("Return", "enter", action=False), (0, 8))
        self.assertEqual(foot_cell(dropped), foot_cell(first))
        waited = press("space", "wait")
        self.assertEqual(stock(waited), (0, 8), "standing still must not pick up the dropped stack")
        # A quiet Wait can deliver its committed outcome without a new picture.
        # Check that outcome rather than the retained picture's clock.
        self.assertNotIn("Time passes.", dropped["narration"])
        self.assertEqual(waited["narration"].count("Time passes."), 1)
        self.assertEqual(foot_cell(waited), foot_cell(dropped))
        departed = press("Left", "left")
        self.assertEqual(foot_cell(departed), foot_cell(initial))
        self.assertEqual(stock(departed), (0, 8), "leaving must not pick up the stack either")
        returned = settled(press("Right", "right"), (8, 0))
        self.assertEqual(foot_cell(returned), foot_cell(first))

    def test_native_run_uses_the_same_paid_pickup_on_its_second_landing(self):
        package = self.pickup_stack_package(pile_quantity=3, landing_x=3)
        self.server(scenario=package)
        window = self.launch("tor-client-ascii", [
            "--connect", self.address, "--report-frames", "--auto-pickup", "misc",
        ])

        def ready(frame):
            return (frame["state"] is not None and not frame["busy"]
                    and frame["observation_current"] and frame["can_admit_intention"])

        initial = self.ascii_frame(window, ready)
        observation = initial["state"]["observation"]
        self.assertEqual([int(item["quantity"]) for item in observation["inventory"]], [2])
        self.assertEqual([int(row["item"]["quantity"]) for row in observation["ground_items"]], [3, 3])
        self.assertFalse(any(row["reachable"] for row in observation["ground_items"]))
        native = self.native_keys(window)
        prefix = self.native_press(window, native, "g", "run_prefix", wait_for_simulation=False)
        self.assertEqual(prefix["state"], initial["state"])
        self.assertIn("Run in which direction", prefix["status"])

        def run_settled(frame):
            return (ready(frame) and frame["screen"]["running"] is None
                    and any(entry["content"].get("action", {}).get("type") == "take_batch"
                            for entry in frame["history"]))

        # One directional key, no additional movement input. The second step
        # can only be a continuation of Run, not a manually driven walk.
        final = self.native_press(window, native, "Right", "right", wait_for_ready=True,
                                  wait_for_admission=True)
        if not run_settled(final):
            final = self.ascii_frame(window, run_settled)
        actions = [entry["content"]["action"] for entry in final["history"]
                   if entry["content"].get("action", {}).get("type") in {"move", "take_batch"}]
        self.assertEqual([action["type"] for action in actions], ["move", "move", "take_batch"])
        self.assertEqual([action["direction"] for action in actions[:2]], ["east", "east"])
        self.assertEqual([int(row["quantity"]) for row in actions[-1]["selection"]], [3, 3])
        after = final["state"]["observation"]
        self.assertEqual([int(item["quantity"]) for item in after["inventory"]], [8])
        self.assertEqual(after["ground_items"], [])
        # This fixture’s ordinary actions cost 125 ticks per step and 50 per pickup.
        self.assertEqual(int(after["tick"]) - int(observation["tick"]), 300)

    def test_fire_quiver_depletion_replacement_and_cancel(self):
        package = self.directory / "rogue-quiver"
        shutil.copytree(ROOT / "scenarios/rogue", package)
        manifest = package / "scenario.toml"
        definition = manifest.read_text()
        swaps = {
            'archetype = "rogue.mace", quantity = 1, equipped_slot = 0':
                'archetype = "rogue.mace", quantity = 1',
            'archetype = "rogue.starting_shortbow", quantity = 1 },\n  # Rogue':
                'archetype = "rogue.starting_shortbow", quantity = 1, equipped_slot = 0 },\n  # Rogue',
            '{ archetype = "rogue.arrow", quantity = { kind = "uniform", minimum = 25, maximum = 39 } },':
                '{ archetype = "rogue.arrow", quantity = 2 },\n'
                '  { archetype = "rogue.spare_arrow", quantity = 3 },',
            '"item.weapon.arrow", "item.food.ration"':
                '"item.weapon.arrow", "item.weapon.spare-arrow", "item.food.ration"',
        }
        for original, replacement in swaps.items():
            self.assertEqual(definition.count(original), 1, original)
            definition = definition.replace(original, replacement)
        manifest.write_text(definition)
        catalog = package / "catalog/items.toml"
        items = catalog.read_text()
        definition = items.split('[items."rogue.arrow"]', 1)[1].split("# Generated loot", 1)[0]
        definition = definition.replace('name = "arrow"', 'name = "spare arrow"')
        definition = definition.replace('identity = "item.weapon.arrow"', 'identity = "item.weapon.spare-arrow"')
        catalog.write_text(items + '\n[items."rogue.spare_arrow"]' + definition)

        validation = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                    capture_output=True, text=True, encoding="utf-8", timeout=120)
        self.assertEqual(validation.returncode, 0, validation.stderr)
        self.server(scenario=package)
        window, initial = self.window()

        def view(frame):
            return frame["state"]["observation"]

        def quantities(frame):
            return {item["name"]: int(item["quantity"]) for item in view(frame)["inventory"]
                    if item["name"] in {"arrow", "spare arrow"}}

        def press(key):
            return self.key(window, key)

        def wait_for(predicate):
            return self.ascii_frame(window, lambda f: not f["busy"] and predicate(f))

        def known_ammo_label(name):
            return f"uncursed +0 {name}"

        def offers_ammo(frame, name):
            return any(row[2:] == known_ammo_label(name) for row in frame["projectile_rows"])

        def choose_ammo(frame, name):
            rows = frame["projectile_rows"]
            for _ in range(next(i for i, row in enumerate(rows) if row[2:] == known_ammo_label(name))):
                press("down")
            return press("enter")

        def aim(frame, name):
            prompt = frame["projectile_prompt"] or ""
            return prompt.startswith(f"Fire an {known_ammo_label(name)} with the ")

        def fire_ready(name):
            frame = press("fire")
            return frame if aim(frame, name) else wait_for(lambda f: aim(f, name))

        def launch_ready(name):
            choices = press("abilities")
            index = [row["id"] for row in choices["ability_choices"]].index("rogue.launch")
            for _ in range(index):
                press("down")
            sources = press("enter")
            if not any("shortbow" in row for row in sources["projectile_rows"]):
                wait_for(lambda f: any("shortbow" in row for row in f["projectile_rows"]))
            frame = press("enter")
            return frame if aim(frame, name) else wait_for(lambda f: aim(f, name))

        def shot(before, remaining, *, confirm=False):
            if confirm:
                preview = press("right")
                if preview["weapon_preview"] is None or preview["busy"]:
                    preview = wait_for(lambda f: f["weapon_preview"] and
                                       "Enter confirms." in (f["projectile_prompt"] or ""))
                self.assertIn("Enter confirms.", preview["projectile_prompt"])
                self.assertEqual(view(preview), view(before))
                frame = self.key(window, "enter", wait_for_admission=True)
            else:
                frame = self.key(window, "right", wait_for_admission=True)
            # The arrow leaves before recovery ends, and another creature's turn can show that moment.
            def settled(f):
                return quantities(f) == remaining and int(view(f)["combat"]["recovery_remaining"]) == 0

            if not settled(frame):
                frame = wait_for(lambda f: settled(f) and f["can_admit_intention"])
            self.assertGreater(int(view(frame)["tick"]), int(view(before)["tick"]))
            self.assertIsNone(frame["weapon_preview"], "direction must not open a confirmation")
            self.assertIsNone(frame["projectile_selection"])
            self.assertEqual(quantities(frame), remaining)
            return frame

        self.assertEqual(quantities(initial), {"arrow": 2, "spare arrow": 3})
        opened = press("fire")
        if not offers_ammo(opened, "arrow"):
            opened = wait_for(lambda f: offers_ammo(f, "arrow"))
        self.assertEqual(view(opened), view(initial), "opening Fire with an empty quiver is free")
        self.assertNotIn("shortbow", " ".join(opened["projectile_rows"]), "launcher was auto-selected")
        self.assertEqual(view(press("escape")), view(initial))

        press("commands")
        window.write(json.dumps({"type": "text", "text": "quiver"}))
        wait_for(lambda f: any("#quiver" in row for row in f["command_rows"]))
        selection = press("enter")
        if not offers_ammo(selection, "arrow"):
            selection = wait_for(lambda f: offers_ammo(f, "arrow"))
        quivered = choose_ammo(selection, "arrow")
        self.assertIsNone(quivered["projectile_selection"])
        self.assertEqual(view(quivered), view(initial), "quivering is free")

        before = fire_ready("arrow")
        self.assertEqual(view(press("escape")), view(before), "cancelled aim is free")
        shot(fire_ready("arrow"), {"arrow": 1, "spare arrow": 3})
        depleted = shot(fire_ready("arrow"), {"spare arrow": 3})
        # Both launch paths share the new preference after depletion. The
        # ability itself retains its normal exact-terms confirmation.
        replacement = launch_ready("spare arrow")
        announcement = f"You quiver the {known_ammo_label('spare arrow')}."
        self.assertEqual(replacement["quiver_notice"], announcement)
        self.assertEqual(view(replacement), view(depleted))
        cancelled = press("escape")
        self.assertEqual(view(cancelled), view(depleted), "replacement does not fire")
        self.assertIsNone(cancelled["quiver_notice"])
        self.assertEqual(cancelled["messages"]["turn"].count(announcement), 1)

        quick = fire_ready("spare arrow")
        self.assertIsNone(quick["quiver_notice"])
        self.assertEqual(view(press("escape")), view(depleted))
        reusing = launch_ready("spare arrow")
        self.assertIsNone(reusing["quiver_notice"])
        first = shot(reusing, {"spare arrow": 2}, confirm=True)
        self.assertEqual(" ".join(first["messages"]["log"]).count(announcement), 1)
        shot(fire_ready("spare arrow"), {"spare arrow": 1})
        empty = shot(fire_ready("spare arrow"), {})
        unavailable = press("fire")
        refusal = "No compatible ammunition for this launcher."
        if unavailable["status"] != refusal:
            unavailable = wait_for(lambda f: f["status"] == refusal)
        self.assertIsNone(unavailable["projectile_selection"])
        self.assertIsNone(unavailable["quiver_notice"])
        self.assertEqual(view(unavailable), view(empty))

    def test_native_item_palette_matches_viewport_and_inventory(self):
        self.server(wizard=True, scenario="rogue", seed=42)
        wizard = self.wizard()
        capture = self.directory / "item-palette.ppm"
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--automation", "--capture", capture])

        def view(frame):
            return frame["state"]["observation"]

        def assert_pixels_at(pixels, x, y, color):
            expected = color.to_bytes(3, "big")
            self.assertTrue(any(
                pixels[start:start + 3] == expected
                for row in range(y, y + 16)
                for col in range(x, x + 16)
                for start in [(row * 1200 + col) * 3]
            ), f"expected RGB {color:06x} at ({x}, {y})")

        def palette_setup(command):
            # A passive map-page update can issue a newer picture between
            # Observe and the wizard request. Only resubmit a confirmed
            # pre-admission picture rejection, never an unknown outcome.
            scope = None
            previous_revision = None
            for _ in range(4):
                current = self.request(wizard, {"type": "observe"})
                self.assertIsNone(current["error"], command)
                current_scope = (current["input_context"], current["branch"], view(current)["position"])
                revision = int(current["state"]["revision"])
                if scope is not None:
                    self.assertEqual(current_scope, scope, command)
                    self.assertGreater(revision, previous_revision, command)
                scope, previous_revision = current_scope, revision
                result = self.command(wizard, {"type": "wizard", "command": command})
                if result["error"] != "StaleContext: Refresh the observation before inspecting":
                    self.assertIsNone(result["error"], command)
                    return result
            self.fail(f"Wizard setup never acquired a stable picture: {command}")

        initial = self.ascii_frame(window, lambda f: f["state"] and not f["busy"])
        # Seed 42 discloses the fire device as a staff and light as a wand.
        samples = [
            ("identity item.wand.wand-fire", "staff", "/", None),
            ("identity item.wand.wand-light", "wand", "/", None),
            ("recipe rogue.generated_mace", "mace", ")", 0xF2A084),
            ("recipe rogue.generated_ring_mail", "ring mail", "[", 0x92C4F4),
            ("identity item.scroll.teleportation", "scroll titled", "?", 0xFFFFFF),
            ("identity item.potion.hallucination", "potion", "!", None),
        ]
        # Nearby known empty floor columns so no creature, door or pre-existing item
        # can hide a sample. The wizard changes fixtures, not the client's palette.
        origin = view(initial)["position"]
        tiles = sorted(
            (tile["position"] for tile in initial["map_tiles"]
             if tile["kind"] == "floor" and not tile["remembered"] and tile["position"]["z"] == origin["z"]),
            key=lambda p: (abs(p["x"] - origin["x"]) + abs(p["y"] - origin["y"]), p["y"], p["x"]),
        )
        self.assertGreaterEqual(len(tiles), len(samples))
        places = tiles[:len(samples)]
        prior_inventory = {item["id"] for item in view(initial)["inventory"]}
        for (selector, *_), at in zip(samples, places):
            dx = at["x"] - origin["x"]
            dy = at["y"] - origin["y"]
            palette_setup(f"item spawn here offset {dx:+d} {dy:+d} +0 {selector}")
            given = palette_setup(f"item give self {selector}")
            if selector == "identity item.potion.hallucination":
                # Use the privileged creation receipt, not the ordinary
                # player's opaque item handle, for the identification fixture.
                potion_actor, potion_id = next(
                    (match[2], match[1])
                    for entry in reversed(given["history"])
                    if entry["content"]["type"] == "wizard"
                    and (match := re.fullmatch(
                        r"Gave item (\d+) to actor (\d+)\.", entry["content"]["summary"]
                    ))
                )

        def setup_presented(frame):
            if not frame["state"] or frame["busy"] or frame["palette"]["stale"]:
                return False
            observed = view(frame)
            return (sum(item["id"] not in prior_inventory for item in observed["inventory"]) == len(samples)
                    and all(any(row["position"] == at for row in observed["ground_items"]) for at in places))

        present = self.ascii_frame(window, setup_presented)
        ground = view(present)["ground_items"]
        map_tiles = {tuple(tile["position"][axis] for axis in "xyz"): tile for tile in present["map_tiles"]}
        map_pixels = read_capture(capture).split(b"\n", 3)[3]
        witnesses = []
        for (_, label, glyph, color), at in zip(samples, places):
            item, = [row["item"] for row in ground if row["position"] == at]
            tile = map_tiles[tuple(at[axis] for axis in "xyz")]
            self.assertIn(label, item["name"])
            if label in {"staff", "wand", "scroll titled", "potion"}:
                self.assertFalse(item["identified"])
            self.assertEqual((tile["kind"], tile["glyph"]), ("item", glyph), item["name"])
            if color is not None:
                self.assertEqual(tile["color"], color, item["name"])
            if label == "potion":
                self.assertTrue(item["asset"].startswith("item.consumable.potion."))
                self.assertNotEqual(tile["color"], 0xD98CF0, "keep the disclosed potion hue")
            cx, cy = tile["center"]
            assert_pixels_at(map_pixels, cx - 8, cy - 8, tile["color"])
            witnesses.append((item, glyph, tile["color"]))

        inventory = self.key(window, "inventory")
        self.assertTrue(inventory["screen"]["inventory"])
        self.assertEqual(view(inventory)["tick"], view(initial)["tick"], "no gameplay input required")
        pixels = read_capture(capture).split(b"\n", 3)[3]
        owned = view(inventory)["inventory"]
        for item, glyph, color in witnesses:
            row, = [i for i, entry in enumerate(owned) if entry["id"] not in prior_inventory
                    and entry["name"] == item["name"]]
            self.assertEqual(owned[row].get("asset"), item.get("asset"))
            visible_row = inventory["inventory_item_ids"].index(owned[row]["id"])
            text = inventory["inventory_rows"][visible_row]
            self.assertEqual(text[4], glyph)
            self.assertIn(item["name"], text, "item remains recognizable by name without color")
            assert_pixels_at(pixels, 136, 156 + visible_row * 22, color)

        potion_before, glyph, color = witnesses[-1]
        self.assertEqual(potion_before["class"], "potion")
        owned_before, = [entry for entry in owned if entry["name"] == potion_before["name"]]
        potion_at = places[-1]
        self.key(window, "escape")
        palette_setup(f"identify {potion_actor} {potion_id}")

        def identified(frame):
            if not frame["state"] or frame["busy"] or frame["palette"]["stale"]:
                return False
            observed = view(frame)
            return (any(row["position"] == potion_at and row["item"]["identified"]
                        for row in observed["ground_items"])
                    and any(entry["id"] == owned_before["id"] and entry["identified"]
                            for entry in observed["inventory"]))

        after = self.ascii_frame(window, identified)
        ground_after, = [row["item"] for row in view(after)["ground_items"]
                         if row["position"] == potion_at]
        self.assertEqual(ground_after["identity"], "item.potion.hallucination")
        self.assertNotEqual(ground_after["name"], potion_before["name"])
        self.assertEqual(ground_after["appearance"], potion_before["appearance"])
        self.assertEqual(ground_after["asset"], potion_before["asset"])
        tile_after, = [row for row in after["map_tiles"] if row["position"] == potion_at]
        self.assertEqual((tile_after["glyph"], tile_after["color"]), (glyph, color))
        cx, cy = tile_after["center"]
        assert_pixels_at(read_capture(capture).split(b"\n", 3)[3], cx - 8, cy - 8, color)

        inventory_after = self.key(window, "inventory")
        row_after, = [i for i, entry in enumerate(view(inventory_after)["inventory"])
                      if entry["id"] == owned_before["id"]]
        item_after = view(inventory_after)["inventory"][row_after]
        self.assertEqual(item_after["identity"], ground_after["identity"])
        self.assertEqual(item_after["asset"], owned_before["asset"])
        visible_row = inventory_after["inventory_item_ids"].index(item_after["id"])
        self.assertEqual(inventory_after["inventory_rows"][visible_row][4], glyph)
        self.assertIn(ground_after["name"], inventory_after["inventory_rows"][visible_row])
        assert_pixels_at(read_capture(capture).split(b"\n", 3)[3], 136, 156 + visible_row * 22, color)

    def test_native_equipment_removal_and_unknown_potion_choices(self):
        self.server(scenario="interactions")
        setup, ground = self.client()
        acquire_unexamined_potions(self, setup, ground)
        self.request(setup, {"type": "release_control"})
        setup.stop()
        capture = self.save.parent / "interactions.ppm"
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames", "--capture", capture])
        initial = self.ascii_frame(window, lambda f: f["state"] and not f["busy"] and f["can_admit_intention"])
        native = self.native_keys(window)

        def press(name, action, **completion):
            if name in ("W", "T"):
                native("Shift_L", True)
                try:
                    return self.native_press(window, native, name.lower(), action, **completion)
                finally:
                    native("Shift_L", False)
            return self.native_press(window, native, name, action, **completion)

        def view(frame):
            return frame["state"]["observation"]

        start_tick = int(view(initial)["tick"])
        armor, = [item for item in view(initial)["inventory"] if item["name"] == "mail"]
        # The server identifies the selected character's authored starting kit.
        self.assertEqual(armor["knowledge"]["buc"], "item.buc.uncursed")
        self.assertEqual(armor["knowledge"]["enchantments"]["armor"], 0)
        mail = armor["id"]
        # W always asks, even with one eligible armor item.
        asking = press("W", "wear")
        self.assertEqual(view(asking), view(initial), "opening a selection costs no turn")
        equipped = press("Return", "enter", wait_for_ready=True, wait_for_admission=True)
        self.assertEqual(next(item for item in view(equipped)["interactions"]["inventory"] if item["item"] == mail)["equipped_slot"], 1)
        self.assertEqual(int(view(equipped)["tick"]), start_tick + 300)
        # The armor was known before equip; coalescing must preserve its known
        # label without inventing a separate discovery.
        self.assertEqual(equipped["messages"]["turn"], "You finish equipping the uncursed +0 mail.")
        selected = press("T", "take_off")
        self.assertEqual(view(selected), view(equipped), "opening a selection costs no turn")
        self.assertEqual(len(selected["item_rows"]), 1, "T excludes equipped weapons and accessories")
        def screenshot_accepted(frame):
            return "Screenshot accepted into game history" in frame["status"] and not frame["busy"]

        captured = press("F1", "screenshot", seconds=8, wait_for_simulation=False)
        if not screenshot_accepted(captured):
            captured = self.ascii_frame(window, screenshot_accepted)
        self.assertEqual(captured["item_rows"], selected["item_rows"])
        self.assertEqual(view(captured), view(selected))
        self.assertIn("b -", selected["item_rows"][0])
        native("b", True)
        try:
            removed = self.ascii_frame(
                window, lambda f: f["can_admit_intention"] and not f["busy"] and int(view(f)["tick"]) >= start_tick + 600
            )
        finally:
            native("b", False)
        self.assertIsNone(next(item for item in view(removed)["interactions"]["inventory"] if item["item"] == mail)["equipped_slot"])
        self.assertNotEqual(removed["input_done"], "south_west")
        self.assertEqual(view(removed)["position"], view(equipped)["position"])
        self.assertEqual(int(view(removed)["tick"]), start_tick + 600)
        choosing = press("q", "drink")
        self.assertEqual(view(choosing), view(removed))
        self.assertNotIn("potion of healing", json.dumps(choosing["state"]))
        self.assertNotIn("potion of poison", json.dumps(choosing["state"]))
        cancelled = press("Escape", "escape")
        self.assertEqual(view(cancelled), view(removed))
        press("q", "drink")
        consumed = press("Return", "enter", wait_for_ready=True, wait_for_admission=True)
        potions = [item for item in view(consumed)["inventory"] if item["class"] == "potion"]
        self.assertEqual(sorted(int(item["quantity"]) for item in potions), [1, 2])
        self.assertEqual(int(view(consumed)["tick"]), start_tick + 700)
        self.assertEqual(consumed["messages"]["turn"].count("You finish drinking the red potion."), 1)
        first_potion = potions[0]["id"]
        press("q", "drink")
        final_unit = press("Return", "enter", wait_for_ready=True, wait_for_admission=True)
        self.assertFalse(any(item["id"] == first_potion for item in view(final_unit)["inventory"]))
        self.assertEqual(final_unit["messages"]["turn"].count("You finish drinking the red potion."), 1)
        pixels = read_capture(capture).split(b"\n", 3)[3]
        self.assertEqual(len(pixels), 1200 * 800 * 3)
        self.assertGreater(len(set(pixels)), 8)


if __name__ == "__main__":
    unittest.main()
