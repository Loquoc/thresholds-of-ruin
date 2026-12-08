"""Shared real-window Rogue scoring cases for the registered ASCII suite."""

import json
import shutil
import sqlite3
import subprocess
import tomllib

from arena_matrix import toml_source
from process_harness import ROOT, explore_to_stairs, underfoot


AMULET = "item.amulet.amulet-of-yendor"


class RogueScoreCases:
    """Mixin: the owning ProcessTestCase supplies the native harness."""

    def prepare_scored_rogue_room(self, name, *, starvation=False):
        """Keep stock outcomes and the bound Amulet; simplify only test setup."""
        package = self.directory / name
        shutil.copytree(ROOT / "scenarios/rogue", package, ignore=shutil.ignore_patterns(".compiled"))
        manifest_path = package / "scenario.toml"
        manifest = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        manifest["id"] = name
        character, = manifest["characters"]
        if starvation:
            self.assertEqual(character["creature"]["nutrition"]["kind"], "required")
            character["known_identities"].append("item.coin.gold")
            character["loadout"].append({"archetype": "rogue.gold", "quantity": 19})
            rules_path = package / "rules.toml"
            rules = tomllib.loads(rules_path.read_text(encoding="utf-8"))
            nutrition, = [o for o in rules["overrides"] if o["path"] == ["nutrition"]]
            nutrition["value"].update(initial=1, maximum=12, hungry_below=7, weak_below=3,
                                      starve_at=-3, unit_ticks=1)
            trigger, = [o for o in rules["overrides"] if o["path"] == ["nutrition_condition_trigger"]]
            trigger["value"] = {"kind": "disabled"}
            rules_path.write_text(toml_source(rules), encoding="utf-8", newline="\n")
        else:
            character["creature"]["nutrition"] = {"kind": "exempt"}
        manifest["generation_recipes"] = {"exploration": {
            "kind": "grid_rooms", "version": 1, "room_width": [5, 5],
            "room_height": [3, 3], "extra_connections": [0, 0],
        }}
        manifest["procedural_worlds"]["dungeon"].update(
            grid=[1, 1], size=[7, 5, 2], distinct_stair_rooms=False,
        )
        manifest["floor_activation"] = {
            "version": 1, "protagonist": "selected_character",
            "families": {"dungeon": "empty"},
            "profiles": {"empty": {"version": 1, "stages": []}},
        }
        manifest_path.write_text(toml_source(manifest), encoding="utf-8", newline="\n")
        checked = subprocess.run(
            [self.bin / ("tor-scenario" + self.suffix), "validate", package],
            text=True, capture_output=True, timeout=30,
        )
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        return package

    def test_native_abandon_retries_the_same_quit_after_a_blocked_write(self):
        game = self.server(
            "--save-target-ms", 3600000,
            "--save-max-ms", 7200000,
            scenario="rogue",
            spectator=False,
        )
        window = self.launch(
            "tor-client-ascii",
            ["--connect", self.address, "--report-frames"],
            extra_env={"TOR_TIMING_DIAGNOSTICS": "1"},
            capture_stderr=True,
        )
        initial = self.ascii_frame(window, lambda f: f["has_control"] and not f["busy"])
        observation = initial["state"]["observation"]
        initial_tick = observation["tick"]
        gold = sum(int(item["quantity"]) for item in observation["inventory"]
                   if item["known_currency"] == "gold")
        native = self.native_keys(window)
        native("Shift_L", True)
        try:
            self.native_press(window, native, "3", "commands", wait_for_simulation=False)
        finally:
            native("Shift_L", False)
        self.native_text(window, "abandon")
        self.ascii_frame(window, lambda f: f.get("command_line") == "abandon")
        prompt = self.native_press(window, native, "Return", "enter", wait_for_simulation=False)
        self.assertEqual(prompt["rogue_quit_dialog"], "confirm")
        self.assertIsNone(prompt["close_dialog"])

        with sqlite3.connect(self.save) as db:
            db.execute("BEGIN EXCLUSIVE")
            self.native_text(window, "y")
            failure = self.ascii_frame(
                window, lambda f: f.get("rogue_quit_dialog") in ("retry", "finished")
            )
            self.assertEqual(failure["rogue_quit_dialog"], "retry")
            self.assertTrue(failure["window_open"])
            self.assertTrue(failure["connected"])
            self.assertIsNone(failure["close_dialog"])
            self.assertNotIn("Outcome: Abandoned", failure["rogue_summary_lines"])
            self.assertRegex(failure["rogue_quit_error"].lower(), "save|locked|durable")
            db.rollback()

        self.native_text(window, "y")
        completed = self.ascii_frame(
            window, lambda f: f.get("rogue_quit_dialog") == "finished"
                and f["state"]["observation"]["combat"]["terminal"]
        )
        shown = self.ascii_frame(
            window, lambda f: "Outcome: Abandoned" in f.get("rogue_summary_lines", [])
        ) if "Outcome: Abandoned" not in completed["rogue_summary_lines"] else completed
        self.assertEqual(shown["rogue_summary_lines"], [
            "Outcome: Abandoned", "Deepest floor: 1", f"Gold on hand: {gold}", f"Final score: {gold}",
        ])
        self.assertTrue(completed["window_open"])
        self.assertIsNone(completed["close_dialog"])
        self.assertEqual(completed["state"]["observation"]["tick"], initial_tick)

        trace = [
            json.loads(line) for line in window.stderr_path.read_text(encoding="utf-8").splitlines()
            if '"timing_version":1' in line
        ]
        requests = [r["request_id"] for r in trace if r["event"] == "client_request"
                    and r.get("request_kind") == "non_action"]
        committed = {r["request_id"] for r in trace if r["event"] == "client_ack"}
        repeated = {r for r in requests if requests.count(r) == 2}
        self.assertEqual(len(repeated), 1, trace)
        self.assertEqual(repeated & committed, repeated, trace)

        game.child.kill()
        game.stop(save=False)
        window.stop(save=False)
        self.server(scenario="rogue", spectator=False)
        reopened = self.launch(
            "tor-client-ascii",
            ["--connect", self.address, "--report-frames", "--observe"],
        )
        restored = self.ascii_frame(reopened, lambda f: "Outcome: Abandoned" in f.get("rogue_summary_lines", []))
        self.assertEqual(restored["rogue_summary_lines"], shown["rogue_summary_lines"])
        self.assertTrue(restored["state"]["observation"]["combat"]["terminal"])
        self.assertFalse(restored["has_control"])
        self.assertEqual(restored["state"]["observation"]["tick"], initial_tick)

    def test_level_26_retrieval_ends_in_native_victory_with_amulet_value(self):
        package = self.prepare_scored_rogue_room("rogue-score-victory")
        self.server(scenario=package, spectator=False)
        player, initial = self.client(omit_memory=True, compact_background=True)
        reached = explore_to_stairs(self, player, initial["state"], direction="up")
        self.assertTrue(underfoot(reached)["stairs_up"])
        negative = self.act(player, {"type":"move","direction":"up"})
        self.assertIsNone(negative["error"])
        self.assertFalse(negative["state"]["observation"]["combat"]["terminal"])
        state = negative["state"]
        for _ in range(25):
            downstairs = explore_to_stairs(self, player, state, direction="down")
            self.assertTrue(underfoot(downstairs)["stairs_down"])
            next_floor = self.act(player, {"type":"move","direction":"down"})
            self.assertIsNone(next_floor["error"])
            state = next_floor["state"]
        for _ in range(10):
            amulet = next(row for row in state["observation"]["ground_items"]
                          if row["item"]["identity"] == AMULET)
            pos = amulet["position"]
            if (pos["x"], pos["y"]) == (0, 0):
                break
            direction = "east" if pos["x"] > 0 else "west" if pos["x"] < 0 else "south" if pos["y"] > 0 else "north"
            moved = self.act(player, {"type":"move","direction":direction})
            self.assertIsNone(moved["error"])
            state = moved["state"]
        else:
            self.fail("Amulet did not come within reach")
        picked = self.act(player, {"type":"take", "item":amulet["item"]["id"]})
        self.assertIsNone(picked["error"])
        self.assertTrue(any(i["identity"] == AMULET for i in picked["state"]["observation"]["inventory"]))
        state = picked["state"]
        for _ in range(25):
            stairs = explore_to_stairs(self, player, state, direction="up")
            self.assertTrue(underfoot(stairs)["stairs_up"])
            next_floor = self.act(player, {"type":"move","direction":"up"})
            self.assertIsNone(next_floor["error"])
            state = next_floor["state"]
        surface = explore_to_stairs(self, player, state, direction="up")
        self.assertTrue(underfoot(surface)["stairs_up"])
        self.assertFalse(surface["observation"]["combat"]["terminal"])

        self.assertEqual(surface["observation"]["level_name"], "Dungeon Level 1")
        released = self.request(player, {"type":"release_control"})
        self.assertIsNone(released["error"])
        self.assertFalse(released["has_control"])
        window = self.launch(
            "tor-client-ascii",
            ["--connect", self.address, "--report-frames"],
        )
        ready = self.ascii_frame(window, lambda f: f["has_control"] and f["can_admit_intention"] and not f["busy"])
        self.assertFalse(ready["state"]["observation"]["combat"]["terminal"])
        native = self.native_keys(window)
        native("Shift_L", True)
        try:
            shown = self.native_press(window, native, "comma", "ascend", wait_for_simulation=False)
        finally:
            native("Shift_L", False)
        if "Outcome: Victory" not in shown.get("rogue_summary_lines", []):
            shown = self.ascii_frame(window, lambda f: "Outcome: Victory" in f.get("rogue_summary_lines", []))
        lines = shown["rogue_summary_lines"]
        self.assertIn("Deepest floor: 26", lines)
        loot = int(next(line.split(": ")[1] for line in lines if line.startswith("Carried loot: ")))
        self.assertGreaterEqual(loot, 1000)

        shown = self.native_press(window, native, "Tab", "tab", wait_for_simulation=False)
        def amulet_visible(f):
            return "Amulet of Yendor x1" in (f.get("rogue_detail") or {}).get("lines", [])
        view = shown if amulet_visible(shown) else self.ascii_frame(window, amulet_visible)
        lines = view["rogue_detail"]["lines"]
        amulet_row = lines.index("Amulet of Yendor x1")
        self.assertIn("Payout: 1000", lines[amulet_row + 1].strip().split("  |  "))

        auditor, restored = self.client(observe=True)
        self.assertFalse(restored["has_control"])
        self.assertTrue(restored["state"]["observation"]["combat"]["victory"])
        auditor.write(json.dumps({"type":"request","request":{
            "type":"rogue_report","stream":restored["input_context"]["stream"],
            "branch":restored["branch"],"query":{"section":"inventory","offset":0},
        }}))
        reply = self.frame(auditor, lambda f: (f.get("message") or {}).get("type") == "rogue_report")
        page = reply["message"]["payload"]
        self.assertEqual((page["section"], page["offset"], page["next"]), ("inventory", 0, None))
        value, = [row["sale_value"] for row in page["rows"] if row["identity"] == AMULET]
        self.assertEqual(int(value), 1000)

    def test_starvation_from_native_wait_reports_rounded_tax_and_retains_equipped_gear(self):
        package = self.prepare_scored_rogue_room("rogue-score-starvation", starvation=True)
        game = self.server(scenario=package, spectator=False)
        window = self.launch("tor-client-ascii", [
            "--connect", self.address, "--report-frames",
        ])
        initial = self.ascii_frame(window, lambda f: f["has_control"] and not f["busy"])
        observation = initial["state"]["observation"]
        combat = observation["combat"]
        self.assertFalse(combat["dead"])
        self.assertEqual(int(combat["own_stats"]["nutrition"]["reserve"]), 1)
        gold = sum(int(item["quantity"]) for item in observation["inventory"]
                   if item["known_currency"] == "gold")
        self.assertEqual(gold, 19)
        mace, = [row["id"] for row in observation["inventory"]
                 if row["identity"] == "item.weapon.mace"]
        original_slot, = [row["equipped_slot"] for row in observation["interactions"]["inventory"]
                          if row["item"] == mace]
        self.assertEqual(original_slot, 0)
        native = self.native_keys(window)
        result = self.native_press(window, native, "space", "wait", wait_for_simulation=False)
        if "Outcome: Defeat" not in result.get("rogue_summary_lines", []):
            result = self.ascii_frame(window, lambda f: "Outcome: Defeat" in f.get("rogue_summary_lines", []))
        ending = result["state"]["observation"]["combat"]
        self.assertTrue(ending["dead"])
        self.assertTrue(ending["terminal"])
        self.assertEqual(int(ending["own_stats"]["nutrition"]["reserve"]), -3)
        self.assertTrue(any(event["type"] == "died" and event["cause"] == "starvation"
                            for event in ending["events"]))
        self.assertEqual(result["rogue_summary_lines"], [
            "Outcome: Defeat", "Deepest floor: 1", "Gold on hand: 19", "Death tax: 1", "Final score: 18",
        ])

        shown = self.native_press(window, native, "Tab", "tab", wait_for_simulation=False)
        def inventory_visible(f):
            detail = f.get("rogue_detail") or {}
            return any(line.casefold() == "mace x1" for line in detail.get("lines", []))
        shown = shown if inventory_visible(shown) else self.ascii_frame(window, inventory_visible)
        lines = shown["rogue_detail"]["lines"]
        row = next(i for i, line in enumerate(lines) if line.casefold() == "mace x1")
        self.assertIn("Equipped", lines[row + 1])
        self.assertFalse(any("Payout:" in line for line in lines))
        shown = self.native_press(window, native, "Tab", "tab", wait_for_simulation=False)
        def empty_kills_visible(f):
            return (f.get("rogue_detail") or {}).get("lines") == ["No credited kills."]
        if not empty_kills_visible(shown):
            self.ascii_frame(window, empty_kills_visible)

        auditor, restored = self.client(observe=True)
        self.assertFalse(restored["has_control"])
        for section in ("inventory", "kills"):
            auditor.write(json.dumps({"type": "request", "request": {
                "type": "rogue_report", "stream": restored["input_context"]["stream"],
                "branch": restored["branch"], "query": {"section": section, "offset": 0},
            }}))
            reply = self.frame(auditor, lambda f: (f.get("message") or {}).get("type") == "rogue_report")
            page = reply["message"]["payload"]
            self.assertEqual((page["section"], page["offset"], page["next"]), (section, 0, None))
            if section == "inventory":
                (mace_row,) = [row for row in page["rows"] if row["identity"] == "item.weapon.mace"]
                self.assertEqual(mace_row["equipped_slot"], original_slot)
                self.assertIsNone(mace_row["sale_value"])
            else:
                self.assertEqual(page["rows"], [])

        self.flush_save()
        game.child.kill()
        game.stop(save=False)
        window.stop(save=False)
        auditor.stop(save=False)
        self.server(scenario=package, spectator=False)
        reopened = self.launch("tor-client-ascii", [
            "--connect", self.address, "--report-frames", "--observe",
        ])
        same = self.ascii_frame(reopened, lambda f: "Outcome: Defeat" in f.get("rogue_summary_lines", []))
        self.assertFalse(same["has_control"])
        self.assertEqual(same["rogue_summary_lines"], result["rogue_summary_lines"])
