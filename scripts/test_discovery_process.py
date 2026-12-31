"""Real Text/native/headless discovery and journal/checkpoint source-free recovery."""
import copy
import json
import os
import shutil
import unittest

from discovery_package import doors, fixture, generated_package, observation, package, traps, write_package
from process_harness import (
    ProcessTestCase, ROOT, SPECTATOR_TOKEN, non_graphical, settle_rogue_action, underfoot,
)
from headless_frames import completed_state
from rogue_test_support import DisclosedFloorGraph, disclosed_frames, ordered_combat_events


def _native_ambiguous_command_letter(case, window, native):
    """Exercise one physical/text edit without injecting a duplicate character."""
    windows = os.name == "nt"
    if windows:
        native("k", True)
    try:
        if not windows:
            case.native_text(window, "k")
        edited = case.ascii_frame(window, lambda frame: frame.get("command_line") not in (None, ""))
        case.assertEqual(edited["command_line"], "k", "one physical letter must produce one edit")
        return edited
    finally:
        if windows:
            native("k", False)


class DiscoveryProcesses(ProcessTestCase):
    graphical = True

    @non_graphical
    def test_secret_door_does_not_glow_down_a_dark_corridor(self):
        data = fixture(dc=100)
        region = data["regions"][0]
        region.update(lit=False, traps=[], lighting=[
            {"at": [x, 2, z], "lit": True} for x in range(3, 7) for z in range(2)])
        data["manifest"]["characters"][0]["anchor"] = "1/start"
        self.server(scenario=write_package(self, data, "dark-corridor"))
        player, initial = self.client(omit_memory=True)

        def column(frame, dx):
            return [cell for cell in observation(frame)["visible_cells"]
                    if cell["position"]["x"] == dx and cell["position"]["y"] == 0]

        self.assertFalse(column(initial, 2), "Room light must not expose the dark back of a secret door")
        near = self.act(player, {"type": "move", "direction": "east"})
        self.assertIsNone(near["error"])
        self.assertTrue(column(near, 1))
        self.assertTrue(all(cell["wall"] and not cell.get("door") for cell in column(near, 1)))

    @non_graphical
    def test_missed_trap_arrow_retains_ordinary_origin_through_pickup(self):
        from status_condition_package import checkpoint
        data = fixture(dc=100)
        region = data["regions"][0]
        region["items"] = []
        region["traps"] = [{"id": 1, "at": [2, 2, 0], "dc": 100, "kind": {
            "kind": "arrow", "attack_bonus": -100, "ammunition": "rogue.arrow"}}]
        package = write_package(self, data, "arrow-origin")
        self.server("--checkpoint-interval", 1, scenario=package)
        owner, _ = self.client()
        stepped = self.act(owner, {"type": "move", "direction": "east"})
        self.assertIsNone(stepped["error"])
        arrow, = [row["item"] for row in observation(stepped)["ground_items"]]
        self.assertEqual((arrow["quantity"], arrow["name"]), ("1", "arrow"))
        self.assertNotIn("origin", arrow)
        before = checkpoint(self, owner)
        item_id, = before["items"]
        shot = before["items"][item_id]
        self.assertEqual(shot["origin"], {"recipe": "rogue.arrow"})
        taken = self.act(owner, {"type": "take", "item": arrow["id"], "quantity": None})
        self.assertIsNone(taken["error"])
        after = checkpoint(self, owner)
        self.assertEqual(list(after["items"]), [item_id])
        carried = after["items"][item_id]
        self.assertEqual(carried["location"], {"Carried": 1})
        for key in ("origin", "spec", "quantity", "condition"):
            self.assertEqual(carried[key], shot[key])

    def snapshot(self, client):
        frame = self.request(client, {"type": "snapshot"})
        self.assertIsNone(frame["error"])
        return frame

    def capture_discovery_snapshot(self, client, name):
        start = len(client.transcript)
        current = self.snapshot(client)
        messages = [json.loads(line).get("message") for line in client.transcript[start:]
                    if line.startswith("{")]
        snapshots = [message for message in messages if message and message["type"] == "snapshot"]
        self.assertEqual(len(snapshots), 1)
        self.assertEqual(completed_state(snapshots[0]["snapshot"]["state"]), current["state"])
        self.discovery_samples[name] = copy.deepcopy(snapshots[0])
        return current

    def reopen(self, checkpoint_interval):
        self.discovery_samples = {}
        source = package(self)
        server = self.server("--checkpoint-interval", checkpoint_interval, scenario=source, seed=42)
        text, welcome = self.adventure()
        self.assertIn("trap", welcome)
        spectator, _ = self.client(SPECTATOR_TOKEN)
        presence = self.capture_discovery_snapshot(spectator, "presence")
        self.assertIsNone(next(iter(traps(presence).values()))["family"])
        self.assertIn("rust trap", self.say(text, "examine trap"))
        initial = self.capture_discovery_snapshot(spectator, "family")
        first = next(iter(traps(initial).values()))
        self.assertEqual(first["family"], "rust")
        self.assertEqual(observation(initial)["tick"], "0", "Explicit examination is not a paid search")
        self.assertIn("not disarmed", self.say(text, "examine trap"))
        for _ in range(3):
            self.assertDisclosedStateEqual(self.snapshot(spectator)["state"], initial["state"])
        self.say(text, "step east")
        self.say(text, "open secret entrance")
        opened = self.capture_discovery_snapshot(spectator, "opened")
        self.assertTrue(next(iter(doors(opened).values()))["open"])
        self.assertEqual(len(traps(opened)), 2)
        # Saved discovery is actor knowledge; spectators of that actor see the
        # same known family, not the other trap's still-unknown mechanism.
        self.assertEqual(sum(trap["family"] is None for trap in traps(opened).values()), 1)
        self.assertIsNone(self.request(spectator, {"type": "snapshot"})["error"])
        self.say(text, "save")
        text.stop(save=False)
        spectator.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(source)
        self.server("--checkpoint-interval", checkpoint_interval, scenario=ROOT / "scenarios/two-room", seed=None)
        restored_client, _ = self.client(SPECTATOR_TOKEN)
        restored = self.capture_discovery_snapshot(restored_client, "restored")
        self.assertDisclosedStateEqual(restored["state"], opened["state"])
        self.assertEqual(traps(restored), traps(opened))
        self.assertFalse(restored["state"]["wizard_game"])

    @non_graphical
    def test_headless_examination_and_secret_open_survive_source_free_checkpoint(self):
        checkpoint_interval = 1
        self.discovery_samples = {}
        source = package(self)
        server = self.server("--checkpoint-interval", checkpoint_interval, scenario=source, seed=42)
        owner, _ = self.client()
        spectator, _ = self.client(SPECTATOR_TOKEN)
        presence = self.capture_discovery_snapshot(spectator, "presence")
        self.assertIsNone(next(iter(traps(presence).values()))["family"])
        trap = next(iter(traps(presence).values()))
        self.assertIsNone(self.act(owner, {"type": "examine_trap", "trap": trap["id"]})["error"])
        initial = self.capture_discovery_snapshot(spectator, "family")
        first = next(iter(traps(initial).values()))
        self.assertEqual(first["family"], "rust")
        self.assertEqual(observation(initial)["tick"], "0", "Explicit examination is not a paid search")
        self.assertIsNone(self.act(owner, {"type": "examine_trap", "trap": trap["id"]})["error"])
        for _ in range(3):
            self.assertDisclosedStateEqual(self.snapshot(spectator)["state"], initial["state"])
        moved = self.act(owner, {"type": "move", "direction": "east"})
        self.assertIsNone(moved["error"])
        adjacent = settle_rogue_action(self, owner, moved)
        entrance = next(iter(doors(adjacent).values()))
        opened_action = self.act(owner, {"type": "set_door", "door": entrance["id"], "open": True})
        self.assertIsNone(opened_action["error"])
        settle_rogue_action(self, owner, opened_action)
        opened = self.capture_discovery_snapshot(spectator, "opened")
        self.assertTrue(next(iter(doors(opened).values()))["open"])
        self.assertEqual(len(traps(opened)), 2)
        # Saved discovery is actor knowledge; spectators of that actor see the
        # same known family, not the other trap's still-unknown mechanism.
        self.assertEqual(sum(trap["family"] is None for trap in traps(opened).values()), 1)
        self.assertIsNone(self.request(spectator, {"type": "snapshot"})["error"])
        self.assertIsNone(self.request(owner, {"type": "save"})["error"])
        owner.stop(save=False)
        spectator.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(source)
        self.server("--checkpoint-interval", checkpoint_interval, scenario=ROOT / "scenarios/two-room", seed=None)
        restored_client, _ = self.client(SPECTATOR_TOKEN)
        restored = self.capture_discovery_snapshot(restored_client, "restored")
        self.assertDisclosedStateEqual(restored["state"], opened["state"])
        self.assertEqual(traps(restored), traps(opened))
        self.assertFalse(restored["state"]["wizard_game"])

    @non_graphical
    def test_text_examination_and_secret_open_survive_source_free_checkpoint(self):
        self.reopen(1)

    @non_graphical
    def test_text_examination_and_secret_open_survive_source_free_journal(self):
        self.reopen(100000)

    def generated_action(self, player, action):
        self.generated_actions += 1
        self.assertLessEqual(self.generated_actions, 512, "Generated witness action budget")
        return settle_rogue_action(self, player, self.act(player, action))

    def explore_generated_floor(self, player, current, expected=None, *, trap_count=2):
        """Visit only disclosed keys; open/examine only disclosed reachable facts."""
        graph = DisclosedFloorGraph()
        visited, entrances, plates = set(), {}, {}
        stairs = {"up": set(), "down": set()}
        for _ in range(128):
            state = current["state"]
            graph.observe(state)
            self.assertLessEqual(len(graph.edges), 32, "Two bounded room interiors and corridor")
            here = underfoot(state)["key"]
            visited.add(here)
            cells = sorted((cell for cell in observation(current)["visible_cells"]
                            if cell["position"]["z"] == 0),
                           key=lambda cell: (cell["position"]["x"], cell["position"]["y"]))
            for cell in cells:
                for direction in stairs:
                    if cell["stairs_" + direction]:
                        stairs[direction].add(cell["key"])
                if door := cell.get("door"):
                    self.assertEqual(door["name"], "secret entrance")
                    if expected is None and door["id"] not in entrances:
                        self.assertFalse(door["open"], "Generated closures must start physically closed")
                    entrances[door["id"]] = {"key": cell["key"], "open": door["open"]}
                    if expected is not None:
                        self.assertEqual(entrances[door["id"]], expected[2][door["id"]])
                if trap := cell.get("trap"):
                    plates[trap["id"]] = {"key": cell["key"], "family": trap["family"]}
                    if expected is not None:
                        self.assertEqual(plates[trap["id"]], expected[3][trap["id"]])
            closed = next((cell["door"] for cell in cells if cell.get("door")
                           and cell["door"]["reachable"] and not cell["door"]["open"]), None)
            if closed:
                current = self.generated_action(player, {
                    "type": "set_door", "door": closed["id"], "open": True})
                continue
            unknown = next((cell["trap"] for cell in cells if cell.get("trap")
                            and cell["trap"]["reachable"] and cell["trap"]["family"] is None), None)
            if unknown:
                current = self.generated_action(player, {"type": "examine_trap", "trap": unknown["id"]})
                continue
            route = graph.route_to_any(here, set(graph.edges) - visited)
            if route is None:
                self.assertEqual(len(entrances), 2, "Both generated corridor closures were exercised")
                self.assertEqual(len(plates), trap_count, "Expected generated trap identities")
                self.assertTrue(all(row["open"] for row in entrances.values()))
                self.assertTrue(all(row["family"] in ("rust", "sleeping_gas") for row in plates.values()))
                self.assertTrue({row["key"] for row in entrances.values()} <= visited,
                                "Opening is insufficient: traverse both real doorway cells")
                self.assertTrue({row["key"] for row in plates.values()} <= visited)
                return current, (graph, stairs, entrances, plates)
            target, direction = route[0]
            current = self.generated_action(player, {"type": "move", "direction": direction})
            self.assertEqual(underfoot(current["state"])["key"], target)
        self.fail("Generated floor exploration exceeded its bounded action count")

    def generated_stair(self, player, current, floor, direction):
        graph, stairs, _, _ = floor
        self.assertTrue(stairs[direction], "Required generated stair was physically discovered")
        route = graph.route_to_any(underfoot(current["state"])["key"], stairs[direction])
        self.assertIsNotNone(route, "All-open disclosed floor must connect its required stairs")
        for target, move in route:
            current = self.generated_action(player, {"type": "move", "direction": move})
            self.assertEqual(underfoot(current["state"])["key"], target)
        self.assertTrue(underfoot(current["state"])["stairs_" + direction])
        return current

    @non_graphical
    def test_depth_scaled_traps_on_two_generated_floors(self):
        self.generated_actions = 0
        source = generated_package(self, depth_roll={"chance_denominator": 2, "count_divisor": 4})
        self.server(scenario=source, seed=0)
        player, current = self.client()
        current, floor = self.explore_generated_floor(player, current, trap_count=0)
        self.generated_stair(player, current, floor, "down")
        current = self.generated_action(player, {"type": "move", "direction": "down"})
        self.explore_generated_floor(player, current, trap_count=1)

    @non_graphical
    def test_generated_features_open_traverse_and_survive_source_free_reopen(self):
        self.generated_actions = 0
        source = generated_package(self)
        self.assertFalse(list((source / "regions").glob("*.toml")), "Feature placement must be generated")
        server = self.server("--checkpoint-interval", 1, scenario=source, seed=42)
        player, current = self.client()
        current, first = self.explore_generated_floor(player, current)
        current = self.generated_stair(player, current, first, "down")
        first_exit = underfoot(current["state"])["key"]
        before = self.snapshot(player)
        self.flush_save()
        player.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(source)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        player, restored = self.client()
        self.assertDisclosedStateEqual(restored["state"], before["state"])
        self.assertEqual(restored["history"], before["history"])
        self.assertFalse(restored["state"]["wizard_game"])

        # These ordinary entries happen only after the package was deleted.
        # In particular, the third floor was not visited before the restart.
        current = self.generated_action(player, {"type": "move", "direction": "down"})
        self.assertTrue(underfoot(current["state"])["stairs_up"])
        current, second = self.explore_generated_floor(player, current)
        current = self.generated_stair(player, current, second, "down")
        second_exit = underfoot(current["state"])["key"]
        current = self.generated_action(player, {"type": "move", "direction": "down"})
        self.assertTrue(underfoot(current["state"])["stairs_up"])
        current, third = self.explore_generated_floor(player, current)
        for feature_index in (2, 3):
            identities = [set(floor[feature_index]) for floor in (first, second, third)]
            self.assertEqual(len(set.union(*identities)), 6, "Different floors cannot alias feature IDs")
        current = self.generated_stair(player, current, third, "up")
        current = self.generated_action(player, {"type": "move", "direction": "up"})
        self.assertEqual(underfoot(current["state"])["key"], second_exit)
        current = self.generated_stair(player, current, second, "up")
        current = self.generated_action(player, {"type": "move", "direction": "up"})
        self.assertEqual(underfoot(current["state"])["key"], first_exit)
        _, returned = self.explore_generated_floor(player, current, expected=first)
        self.assertEqual(returned[2:], first[2:], "Generated openings, trap families and IDs survive return")

    def test_native_search_shortcut_menu_and_extended_commands_preserve_authority(self):
        # Production Rogue grants/timing, ordinary validated geometry. DC 0 may
        # already disclose the features, so this is a paid-input witness, not
        # another discovery-success oracle.
        self.server(scenario=package(self), seed=42)
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        initial = self.ascii_frame(window, lambda frame: frame.get("state")
                                   and frame["has_control"] and not frame["busy"]
                                   and frame["can_admit_intention"])
        native = self.native_keys(window)

        def press(name, reported, *, shift=False, **completion):
            if shift:
                native("Shift_L", True)
            try:
                return self.native_press(window, native, name, reported, **completion)
            finally:
                if shift:
                    native("Shift_L", False)

        def search_actions(frame):
            return [entry["content"]["action"] for entry in frame["history"]
                    if entry["content"].get("action", {}).get("type") == "use_ability"
                    and entry["content"]["action"]["id"] == "rogue.search"]

        if initial["messages"]["more"]:
            initial = press("Escape", "escape")
        self.assertEqual(search_actions(initial), [])
        expected = {"type": "use_ability", "id": "rogue.search", "invocation": {
            "aim": {"kind": "actor_target", "target": observation(initial)["self_target"]},
            "weapon": {"kind": "default"}}, "supplies": {"kind": "carried"}}
        searched = press("s", "search", wait_for_ready=True, wait_for_admission=True)
        self.assertEqual(search_actions(searched), [expected])
        turn = searched["messages"]["turn"]
        self.assertNotIn("prepare to use Search", turn)
        self.assertNotIn("used Search on", turn)
        self.assertNotIn("A flash flares briefly", turn)
        self.assertEqual(observation(searched)["position"], observation(initial)["position"])
        # Search can be causal-only: its accepted outcome does not force the
        # native client's demanded picture to refresh. Read an explicit fresh
        # spectator picture for paid-time evidence, not the retained screen tick.
        clock, paid = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertGreater(int(observation(paid)["tick"]), int(observation(initial)["tick"]))
        self.assertFalse(searched["state"]["wizard_game"])
        self.assertIsNone(searched["selected_ability"])
        self.assertEqual(searched["ability_choices"], [])
        if searched["messages"]["more"]:
            searched = press("Escape", "escape")

        menu = press("z", "abilities", shift=True)
        self.assertEqual(search_actions(menu), [expected])
        cancelled = press("Escape", "escape")
        self.assertEqual(search_actions(cancelled), [expected])

        opened = press("3", "commands", shift=True)
        self.assertEqual(opened["command_line"], "")
        self.native_text(window, "search")
        edited = self.ascii_frame(window, lambda frame: frame.get("command_line") == "search")
        self.assertEqual(search_actions(edited), [expected])
        closed = press("Escape", "escape")
        self.assertIsNone(closed["command_line"])
        self.assertEqual(search_actions(closed), [expected])

        # X11/Win32 report letters as both text and key events. In particular k
        # must not also act as Up and silently choose #attack from this filter.
        press("3", "commands", shift=True)
        # minifb translates Windows KeyDown into WM_CHAR; X11's text driver
        # already emits the native key and text events for one character.
        _native_ambiguous_command_letter(self, window, native)
        ambiguous = press("Return", "enter")
        self.assertEqual(ambiguous["command_line"], "k")
        self.assertIn("ambiguous", ambiguous["status"])
        self.assertEqual(search_actions(ambiguous), [expected])
        press("Escape", "escape")
        # A delayed demand refresh can replace the native screen's older
        # picture while the menus are open. Measure paid time at the server.
        after_menus = self.request(clock, {"type": "observe"})
        self.assertIsNone(after_menus["error"])
        self.assertEqual(observation(after_menus)["tick"], observation(paid)["tick"])

        # The original ability-menu route stays available and uses the same
        # server-disclosed self target without asking for a creature target.
        menu = press("z", "abilities", shift=True)
        index = [ability["id"] for ability in menu["ability_choices"]].index("rogue.search")
        for _ in range(index):
            press("Down", "down")
        again = press("Return", "enter", wait_for_ready=True, wait_for_admission=True)
        expected_again = copy.deepcopy(expected)
        expected_again["invocation"]["aim"]["target"] = observation(menu)["self_target"]
        self.assertEqual(search_actions(again), [expected, expected_again])
        self.assertEqual(observation(again)["position"], observation(initial)["position"])
        paid_again = self.request(clock, {"type": "observe"})
        self.assertIsNone(paid_again["error"])
        self.assertGreater(int(observation(paid_again)["tick"]), int(observation(paid)["tick"]))
        window.stop()

        # A fresh read-only native window cannot submit Search through either
        # entry point. Stop the owner window before selecting the unique OS window.
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"],
                             token=SPECTATOR_TOKEN)
        watched = self.ascii_frame(window, lambda frame: frame.get("state") and not frame["busy"])
        native = self.native_keys(window)
        self.assertEqual(watched["role"], "spectator")
        refused = press("s", "search")
        self.assertIn("read-only", refused["status"])
        self.assertEqual(refused["state"], watched["state"])
        press("3", "commands", shift=True)
        self.native_text(window, "search")
        self.ascii_frame(window, lambda frame: frame.get("command_line") == "search")
        refused = press("Return", "enter")
        self.assertIn("read-only", refused["status"])
        self.assertEqual(refused["state"], watched["state"])
        self.assertEqual(search_actions(refused), search_actions(watched))

    @non_graphical
    def test_rolled_gas_sleep_uses_individual_ticks_after_source_free_restart(self):
        data = fixture()
        # Isolate the duration from resistance, which has separate simulation coverage.
        data["regions"][0]["traps"] = [{
            "id": 1, "at": [2, 2, 0], "dc": 100, "avoidance_dc": 100,
            "kind": {"kind": "sleeping_gas", "condition": "rogue.sleep",
                     "duration": {"ticks": [400, 600]}},
        }]
        source = write_package(self, data, "rolled-sleep")
        server = self.server("--checkpoint-interval", 1, scenario=source, seed=42)
        text, _ = self.adventure()
        self.say(text, "save")
        text.stop(save=False)
        server.stop(save=False)
        source.rename(self.directory / "original-rolled-sleep")
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        text, _ = self.adventure()
        peer, before = self.client(SPECTATOR_TOKEN)
        self.assertEqual(self.say(text, "step east").count("You wake up."), 1)
        after = self.snapshot(peer)
        self.assertNotEqual(underfoot(before["state"])["key"], underfoot(after["state"])["key"])
        elapsed = int(observation(after)["tick"]) - int(observation(before)["tick"])
        self.assertTrue(400 <= elapsed <= 600, elapsed)
        self.assertNotEqual(elapsed % 100, 0, "this seed witnesses a fractional turn")

    @non_graphical
    def test_text_bear_trap_failure_spends_a_turn_and_persists_after_restart(self):
        data = fixture()
        data["regions"][0]["traps"] = [{
            "id": 1, "at": [2, 2, 0], "dc": 100, "avoidance_dc": 100,
            "kind": {"kind": "bear_trap_escape", "condition": "rogue.bear_trap", "escape_dc": 100},
        }]
        source = write_package(self, data, "bear-trap-failed-escape")
        server = self.server("--checkpoint-interval", 100000, scenario=source, seed=42)
        text, _ = self.adventure()
        spectator, _ = self.client(SPECTATOR_TOKEN)
        self.say(text, "step east")
        caught = self.snapshot(spectator)
        trapped_at = underfoot(caught["state"])["key"]
        cue = "You struggle, but the bear trap still holds you."
        for _ in range(4):
            self.assertNotIn(cue, self.say(text, "wait"))
        self.assertEqual(self.say(text, "step west").count(cue), 1)
        before = self.snapshot(spectator)
        self.assertEqual(int(observation(before)["tick"]) - int(observation(caught)["tick"]), 500)
        self.assertEqual(underfoot(before["state"])["key"], trapped_at)
        self.say(text, "save")
        text.stop(save=False)
        spectator.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(source)
        self.server("--checkpoint-interval", 100000, scenario=ROOT / "scenarios/two-room", seed=None)
        text, _ = self.adventure()
        self.assertEqual(self.say(text, "step west").count(cue), 1)
        spectator, restored = self.client(SPECTATOR_TOKEN)
        self.assertEqual(underfoot(restored["state"])["key"], trapped_at)

    @non_graphical
    def test_text_bear_trap_escape_succeeds_in_place_before_normal_movement(self):
        data = fixture()
        data["regions"][0]["traps"] = [{
            "id": 1, "at": [2, 2, 0], "dc": 100, "avoidance_dc": 100,
            "kind": {"kind": "bear_trap_escape", "condition": "rogue.bear_trap", "escape_dc": 0},
        }]
        self.server(scenario=write_package(self, data, "bear-trap-successful-escape"), seed=42)
        text, _ = self.adventure()
        spectator, _ = self.client(SPECTATOR_TOKEN)
        self.say(text, "step east")
        trapped_at = underfoot(self.snapshot(spectator)["state"])["key"]
        self.assertEqual(self.say(text, "step west").count("You break free of the bear trap."), 1)
        self.assertEqual(underfoot(self.snapshot(spectator)["state"])["key"], trapped_at)
        self.say(text, "step west")
        self.assertNotEqual(underfoot(self.snapshot(spectator)["state"])["key"], trapped_at)

    @non_graphical
    def test_persistent_rogue_bear_trap_discloses_the_spring_on_contact(self):
        data = fixture()
        data["regions"][0]["traps"] = [{
            "id": 1, "at": [2, 2, 0], "dc": 100, "avoidance_dc": 100,
            "kind": {"kind": "bear_trap_escape", "condition": "rogue.bear_trap", "escape_dc": 0},
        }]
        self.server(scenario=write_package(self, data, "bear-trap-spring"), seed=42)
        player, before = self.client()
        start = len(player.transcript)
        trapped = settle_rogue_action(self, player, self.act(player, {"type": "move", "direction": "east"}))
        conditions = observation(trapped)["combat"]["own_stats"]["conditions"]
        self.assertTrue(any(row["condition"]["id"] == "rogue.bear_trap" and row["phase"] == "active"
                            for row in conditions))
        events = ordered_combat_events(disclosed_frames(player, start), after=before)
        springs = [event for event in events
                   if event["type"] == "condition" and event["condition"]["id"] == "rogue.bear_trap"]
        self.assertEqual(len(springs), 1)

    def test_native_movement_struggles_free_of_a_bear_trap(self):
        data = fixture()
        # No client may recognize a trap by the bundled Rogue condition's identity.
        self.assertIn("rogue.bear_trap", data["rules"])
        data["rules"] = data["rules"].replace("rogue.bear_trap", "fixture.jaws")
        data["regions"][0]["traps"] = [{
            "id": 1, "at": [2, 2, 0], "dc": 100, "avoidance_dc": 100,
            "kind": {"kind": "bear_trap_escape", "condition": "fixture.jaws", "escape_dc": 0},
        }]
        self.server(scenario=write_package(self, data, "bear-trap"), seed=42)
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        self.ascii_frame(window, lambda frame: frame.get("state") and frame["can_admit_intention"])
        native = self.native_keys(window)

        def step(name):
            return self.native_press(window, native, name.title(), name,
                                     wait_for_ready=True, wait_for_admission=True)

        def underfoot(frame):
            view = observation(frame)
            return next(cell["key"] for cell in view["visible_cells"] if cell["position"] == view["position"])

        def held(frame):
            return any(row["condition"]["id"] == "fixture.jaws" and row["bear_trap"]
                       for row in observation(frame)["combat"]["own_stats"]["conditions"])

        trapped = step("right")
        self.assertTrue(held(trapped))
        self.assertIn("A bear trap snaps shut on your leg.", trapped["messages"]["turn"])
        self.assertNotIn("You recognize a bear trap.", trapped["messages"]["turn"])
        escaped = step("left")
        self.assertGreater(int(observation(escaped)["tick"]), int(observation(trapped)["tick"]))
        self.assertEqual(underfoot(escaped), underfoot(trapped))
        self.assertFalse(held(escaped))
        self.assertEqual(escaped["messages"]["turn"].count("You break free of the bear trap."), 1)
        self.assertNotIn("You get free of the bear trap.", escaped["messages"]["turn"])
        self.assertNotEqual(underfoot(step("left")), underfoot(trapped))

    def test_native_selected_look_examines_only_discovered_adjacent_trap(self):
        self.server(scenario=package(self), seed=42)
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        initial = self.ascii_frame(window, lambda frame: frame["state"] is not None
                                   and not frame["busy"] and frame["can_admit_intention"])
        self.assertTrue(any(tile["kind"] == "trap" and tile["glyph"] == "^" for tile in initial["map_tiles"]))
        self.assertIsNone(next(iter(traps(initial).values()))["family"])
        native = self.native_keys(window)
        self.native_press(window, native, "semicolon", "look")
        self.native_press(window, native, "Right", "right")
        examined = self.native_press(window, native, "Return", "enter", wait_for_ready=True)
        self.assertEqual(next(iter(traps(examined).values()))["family"], "rust")
        self.assertEqual(observation(examined)["tick"], observation(initial)["tick"])
        self.assertIsNone(examined["screen"]["look_cursor"])
        self.assertIn("rust trap", examined["messages"]["turn"])


if __name__ == "__main__":
    unittest.main()
