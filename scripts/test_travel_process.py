"""Backend travel through actual server, text observer, headless and native ASCII."""
import json
import os
import shutil
import subprocess
import sqlite3
from pathlib import Path
import time
import threading
import unittest
import tempfile
import tomllib
from types import SimpleNamespace
from unittest.mock import patch

from arena_matrix import toml_source
from process_harness import ProcessTestCase, ROOT, SPECTATOR_TOKEN, non_graphical, read_capture
from stream_relay import StreamRelay


def arrived_picture(frame):
    """Arrival authority, admission and its displayed picture are separate facts."""
    return ((frame.get("travel") or {}).get("phase") == "arrived"
            and frame["can_admit_intention"] and frame["observation_current"])


class TravelJournalProcesses(ProcessTestCase):
    def terminal(self, client):
        terminal = self.frame(client, lambda frame: frame.get("travel") and frame["travel"]["phase"] != "active")
        current = self.request(client, {"type": "observe"})
        self.assertIsNone(current["error"])
        self.assertEqual(current["travel"], terminal["travel"])
        return current

    def _close_door_during_adventure_travel(self, checkpoint_interval):
        package = self.directory / "door-closure-travel"
        shutil.copytree(ROOT / "scenarios/tests/magic-items", package)
        manifest = tomllib.loads((package / "scenario.toml").read_text(encoding="utf-8"))
        region = package / "regions/1.toml"
        layout = tomllib.loads(region.read_text(encoding="utf-8"))
        closer = {**manifest["characters"][0]["creature"], "name": "partner",
                  "corpse_identity": "item.corpse.fixture.partner"}
        layout["actors"] = [{"id": 2, "at": [2, 3, 0], "turn_ticks": 1000,
                             "controller": "external", "creature": closer}]
        layout["doors"] = [{"id": 1, "at": [3, 2, 0], "open": True, "height": 2}]
        region.write_text(toml_source(layout), encoding="utf-8")
        checked = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                 capture_output=True, text=True, timeout=30)
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)

        server = self.server("--checkpoint-interval", checkpoint_interval, scenario=package)
        peer, peer_before = self.client(actor=2, omit_memory=True)
        spectator, before = self.client(SPECTATOR_TOKEN, observe=True, omit_memory=True)
        door, = [cell["door"] for cell in peer_before["state"]["observation"]["visible_cells"]
                 if cell.get("door") and cell["door"]["open"] and cell["position"]["z"] == 0]
        self.assertTrue(door["reachable"])
        self.assertTrue(any(row["name"] == "partner"
                            for row in before["state"]["observation"]["visible_actors"]))
        text, _ = self.adventure()
        # Player 1 is due first. The partner's normal close runs after the first
        # Travel step. Their longer recovery lets the traveller's next turn
        # stop the journey without yielding the Adventure command prematurely.
        accepted = self.command(peer, {"type": "act", "action": {
            "type": "set_door", "door": door["id"], "open": False,
        }})
        self.assertIsNone(accepted["error"])
        told = self.say(text, "go east")
        current = self.terminal(spectator)
        self.assertEqual(current["travel"]["phase"], "blocked")
        self.assertEqual(current["travel"]["completed_steps"], "1")
        final = current["state"]["observation"]
        self.assertTrue(any(cell.get("door") and not cell["door"]["open"]
                            for cell in final["visible_cells"]))
        self.assertTrue(any(row["name"] == "partner" and row["position"]["y"] != 0
                            for row in final["visible_actors"]))
        self.assertIn("a closed door blocks the way", told)
        self.assertNotIn("the way is blocked", told)
        self.assertIn("door to the east swings shut", told)
        self.assertNotIn("bars the way", told)
        return package, server, peer, spectator, text, told

    def test_adventure_does_not_blame_the_off_route_door_closer(self):
        self._close_door_during_adventure_travel(0)

    def test_closed_door_travel_reason_is_private_and_stays_in_text_history_after_restart(self):
        line = "Travel stopped: a closed door blocks the way."
        _, server, peer, spectator, adventure, told = self._close_door_during_adventure_travel(0)
        self.assertEqual(told.count("a closed door blocks the way"), 1)
        observer, _ = self.text_client(SPECTATOR_TOKEN, observe=True)
        self.assertNotIn(line, observer.command("history"))
        adventure.stop(save=False)
        text, _ = self.text_client()
        self.assertEqual(text.command("history").count(line), 1)
        self.flush_save(actor=1)
        for process in (text, observer, peer, spectator):
            process.stop(save=False)
        server.stop(save=False)

        self.server("--checkpoint-interval", 0, seed=None)
        watcher, _ = self.text_client(SPECTATOR_TOKEN, observe=True)
        recovered, _ = self.text_client()
        self.assertEqual(recovered.command("history").count(line), 1)
        self.assertNotIn(line, watcher.command("history"))

    def test_backend_steps_have_private_admission_linked_execution_and_durable_history(self):
        server = self.server(scenario="travel")
        player, initial = self.client()
        watcher, _ = self.client(SPECTATOR_TOKEN)
        destination = next(cell["key"] for cell in initial["state"]["observation"]["visible_cells"]
                           if cell["position"] == {"x": 5, "y": 0, "z": 0})
        accepted = self.request(player, {"type": "command", "context": initial["input_context"], "branch": initial["branch"],
            "command": {"type": "travel", "expected_revision": initial["state"]["revision"],
                        "destination": destination}})
        self.assertIsNone(accepted["error"])
        self.assertEqual(accepted["state"]["observation"]["tick"], '0')
        self.assertEqual(accepted["travel"]["completed_steps"], "0")
        self.assertEqual(accepted["intentions"], [])
        arrived = self.terminal(player)
        self.assertEqual(arrived["travel"]["phase"], "arrived")
        self.assertEqual(arrived["travel"]["completed_steps"], "5")
        self.assertEqual(arrived["state"]["observation"]["tick"], '500')
        observed = self.terminal(watcher)
        self.assertDisclosedStateEqual(observed["state"], arrived["state"])
        self.assertEqual(observed["travel"], arrived["travel"])
        boundary = self.request(player, {"type": "snapshot"})
        actions = [entry for entry in boundary["history"] if entry["content"]["type"] == "action"]
        self.assertEqual(len(actions), 5)
        self.assertTrue(all(entry["author"] == {"type": "backend", "component": "scheduler"}
                            for entry in actions))
        from checkpoint_payload import read_records
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        with sqlite3.connect(self.save) as db:
            records = read_records(db)
        admissions = [record for record in records
                      if record["entry"]["content"]["type"] == "travel_intention_admitted"]
        self.assertEqual(len(admissions), 5)
        self.assertEqual([record["entry"]["content"]["step"] for record in admissions], list(range(1, 6)))
        visible_ids = {entry["id"] for entry in boundary["history"]}
        for admission in admissions:
            entry = admission["entry"]
            self.assertIsNone(admission.get("receipt"))
            self.assertEqual(entry["actor"], 1)
            self.assertEqual(entry["audience"], "private")
            self.assertEqual(entry["author"], {"type": "backend", "component": "scheduler"})
            self.assertEqual(entry["content"]["journey"], arrived["travel"]["id"])
            self.assertNotIn(entry["id"], visible_ids)
            executions = [record for record in records
                          if record["entry"]["content"].get("admission") == entry["id"]]
            self.assertEqual(len(executions), 1)
            execution = executions[0]
            self.assertIsNone(execution.get("receipt"))
            self.assertEqual(execution["entry"]["content"]["type"], "intention_started")
            self.assertEqual(execution["entry"]["content"]["intention"], entry["content"]["intention"])
            self.assertEqual(execution["entry"]["content"]["action"], entry["content"]["action"])
            self.assertIn(execution["entry"]["id"], visible_ids)
        self.assertNotIn('"region"', json.dumps(boundary))
        server.stop(); player.stop(); watcher.stop()
        self.server(scenario="travel")
        _, recovered = self.client(SPECTATOR_TOKEN)
        self.assertDisclosedStateEqual(recovered["state"], boundary["state"])
        self.assertEqual(recovered["history"], boundary["history"])
        self.assertEqual(recovered["intentions"], [])
        self.assertIsNone(recovered["travel"])


class TravelProcesses(ProcessTestCase):
    graphical = True

    def terminal(self, client):
        terminal = self.frame(client, lambda frame: frame.get("travel") and frame["travel"]["phase"] != "active")
        current = self.request(client, {"type": "observe"})
        self.assertIsNone(current["error"])
        self.assertEqual(current["travel"], terminal["travel"])
        return current

    def test_ascii_selection_click_skip_and_resume(self):
        server = self.server(wizard=True, scenario="travel")
        spectator, _ = self.client(SPECTATOR_TOKEN)
        # Deliver Active and its command acknowledgement before holding later
        # steps. Automation reads keys only once its command is acknowledged;
        # withholding that reply tests a transport timeout, not Skip-ahead.
        arm_skip = threading.Event()
        active_seen = threading.Event()
        def hold_after_active(message):
            body = message.get("update", {}).get("body", {})
            if (arm_skip.is_set() and body.get("type") == "travel"
                    and body["status"]["phase"] == "active"):
                active_seen.set()
            if arm_skip.is_set() and active_seen.is_set() and message.get("type") == "ack":
                arm_skip.clear()
                relay.gate.clear()
        relay = StreamRelay(self.address, on_server_message=hold_after_active)
        self.addCleanup(relay.close)
        ascii_client = self.launch("tor-client-ascii", ["--connect", relay.address, "--automation", "--pace", "500"])
        initial = self.ascii_frame(ascii_client, lambda f: f["state"] is not None and not f["busy"])
        self.assertTrue(initial["has_control"])
        for confirm in ("period", "enter"):
            opened = self.key(ascii_client, "look")
            self.assertIn(". or Enter examines", opened["status"])
            selected = self.key(ascii_client, "right")
            self.assertEqual(selected["screen"]["look_cursor"], {"x": 1, "y": 0, "z": 0})
            looked = self.key(ascii_client, confirm)
            self.assertIsNone(looked["screen"]["look_cursor"])
            self.assertEqual(looked["state"]["observation"]["tick"], '0')
        opened = self.key(ascii_client, "travel")
        self.assertIn(". or Enter travels", opened["status"])
        for _ in range(5):
            selected = self.key(ascii_client, "right")
        self.assertEqual(selected["state"]["observation"]["tick"], '0')
        self.assertEqual(selected["travel_cursor"], {"x": 5, "y": 0, "z": 0})
        submitted = self.key(ascii_client, "period")
        arrived = submitted if arrived_picture(submitted) else self.ascii_frame(ascii_client, arrived_picture)
        self.assertEqual(arrived["travel"]["completed_steps"], "5")
        self.assertEqual(arrived["state"]["observation"]["tick"], '500')
        watched = self.terminal(spectator)
        self.assertDisclosedStateEqual(watched["state"], arrived["state"])
        self.assertEqual(watched["travel"], arrived["travel"])
        # Click the corridor's first cell (world x=0), five cells west.
        start = next(t for t in arrived["map_tiles"] if t["position"] == {"x": -5, "y": 0, "z": 0})
        ascii_client.child.stdin.write(json.dumps({"type": "click", "x": start["center"][0], "y": start["center"][1]}) + "\n")
        ascii_client.child.stdin.flush()
        # Arrival is authoritative before the optional picture refresh. The
        # position/tick assertion requires the same current-picture barrier as
        # the outbound journey, not just the causal travel status.
        returned = self.ascii_frame(ascii_client, lambda f: arrived_picture(f)
            and f["travel"]["id"] != arrived["travel"]["id"])
        self.assertEqual(returned["state"]["observation"]["tick"], '1000')
        self.key(ascii_client, "travel")
        for _ in range(7): self.key(ascii_client, "right")
        arm_skip.set()
        try:
            # Let the acknowledgement settle, while later server steps stay
            # held so Skip-ahead remains observable independently of CPU speed.
            ascii_client.child.stdin.write('{"type":"key","key":"enter"}\n')
            ascii_client.child.stdin.flush()
            self.ascii_frame(ascii_client, lambda f: f.get("travel")
                and f["travel"]["id"] != returned["travel"]["id"]
                and f["travel"]["phase"] == "active" and not f["busy"])
            self.assertTrue(relay.held.wait(5), "Relay did not hold a later journey frame")
            ascii_client.child.stdin.write('{"type":"key","key":"escape"}\n')
            ascii_client.child.stdin.flush()
            skipped = self.ascii_frame(ascii_client,
                lambda f: f["status"] == "Skipping ahead.")
            self.assertEqual(skipped["travel"]["phase"], "active")
        finally:
            relay.gate.set()
        # Only the server ends a journey. Skip changes presentation, not the
        # seven authoritative steps or their ordered journal.
        finished = self.ascii_frame(ascii_client, lambda f: f.get("travel") and f["travel"]["id"] != returned["travel"]["id"] and f["travel"]["phase"] != "active")
        self.assertEqual(finished["travel"]["phase"], "arrived")
        self.assertEqual(finished["travel"]["completed_steps"], "7")
        synced = self.request(spectator, {"type": "snapshot"})
        self.assertEqual(synced["travel"], finished["travel"])
        self.assertEqual(synced["state"]["observation"]["tick"], '1700')
        self.assertIn("travel", [entry["content"]["type"] for entry in synced["history"]])
        self.assertNotIn("region", json.dumps(synced))
        self.flush_save()
        before = self.save.read_bytes()
        destination = synced["state"]["observation"]["visible_cells"][0]["key"]
        denied = self.request(spectator, {"type":"command", "context": synced["input_context"], "branch":synced["branch"], "command":{"type":"travel", "expected_revision":synced["state"]["revision"], "destination":destination}})
        self.assertIsNotNone(denied["error"])
        self.assertEqual(self.save.read_bytes(), before)
        for client in (ascii_client, spectator): client.stop()
        server.stop()
        self.server(wizard=True)
        observer, resumed = self.client(SPECTATOR_TOKEN)
        self.assertDisclosedStateEqual(resumed["state"], synced["state"])
        self.assertIsNone(resumed["travel"])
        wizard = self.wizard()
        self.wizard_command(wizard, "rewind initial")
        rewound = self.request(observer, {"type":"snapshot"})
        self.assertEqual(rewound["state"]["observation"]["tick"], '0')
        self.assertIsNone(rewound["travel"])
        self.assertNotEqual(rewound["branch"], resumed["branch"])

    @non_graphical
    def test_normal_game_backend_command_and_wizard_discovery(self):
        self.server()
        player, initial = self.client()
        destination = next(c["key"] for c in initial["state"]["observation"]["visible_cells"] if c["position"] == {"x":-1,"y":0,"z":0})
        accepted = self.request(player, {"type":"command", "context": initial["input_context"], "branch":initial["branch"], "command":{"type":"travel", "expected_revision":initial["state"]["revision"], "destination":destination}})
        self.assertIsNone(accepted["error"])
        arrived = self.terminal(player)
        self.assertEqual(arrived["travel"]["phase"], "arrived")
        self.assertEqual(arrived["state"]["observation"]["tick"], '100')
        self.assertFalse(arrived["state"]["wizard_game"])

    def test_native_underscore_and_mouse_click(self):
        self.server(scenario="travel")
        capture = Path(os.environ.get("TOR_TRAVEL_CAPTURE", str(self.save.parent / "travel.ppm")))
        client = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames", "--capture", capture])
        self.ascii_frame(client, lambda f: f["state"] is not None and not f["busy"])
        click = {"x": 0, "y": 0}  # set from the presented map once the target is known
        if os.name == "nt":
            import ctypes
            from ctypes import wintypes
            user32 = ctypes.WinDLL("user32", use_last_error=True)
            hwnd = self._native_window(client)
            user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
            user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
            def underscore():
                self.native_text(client, "_")
            def key(key, down):
                vk = {"Right":0x27, "Return":0x0D}[key]
                scan = user32.MapVirtualKeyW(vk, 0)
                self.assertTrue(user32.PostMessageW(hwnd, 0x100 if down else 0x101, vk, 1 | (scan << 16) | (0x01000000 if key == "Right" else 0) | (0 if down else 0xC0000000)))
            user32.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
            user32.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
            original = wintypes.POINT()
            user32.GetCursorPos(ctypes.byref(original))
            self.addCleanup(lambda: user32.SetCursorPos(original.x, original.y))
            self.addCleanup(lambda: user32.mouse_event(0x0004, 0, 0, 0, 0))
            user32.SetForegroundWindow.argtypes = [wintypes.HWND]
            user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT]
            user32.WindowFromPoint.argtypes = [wintypes.POINT]
            user32.WindowFromPoint.restype = wintypes.HWND
            user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
            def describe(hwnd):
                name = ctypes.create_unicode_buffer(256)
                user32.GetClassNameW(hwnd, name, 256)
                pid = wintypes.DWORD()
                user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
                return f"window {hwnd} (class {name.value!r}, process {pid.value})"
            # Hosted desktops can be smaller than the default game window.
            # Keep the test window and click target on screen and unobscured.
            self.assertTrue(user32.SetWindowPos(hwnd, wintypes.HWND(-1), 0, 0,
                min(1000, user32.GetSystemMetrics(0)), min(700, user32.GetSystemMetrics(1)), 0x0040))
            def mouse(down):
                rect = wintypes.RECT()
                user32.GetClientRect(hwnd, ctypes.byref(rect))
                scale = min(rect.right / 1200, rect.bottom / 800)
                point = wintypes.POINT(int((rect.right - 1200 * scale) / 2 + click["x"] * scale), int((rect.bottom - 800 * scale) / 2 + click["y"] * scale))
                user32.ClientToScreen(hwnd, ctypes.byref(point))
                self.assertTrue(user32.SetCursorPos(point.x, point.y))
                actual = wintypes.POINT()
                self.assertTrue(user32.GetCursorPos(ctypes.byref(actual)))
                self.assertEqual((actual.x, actual.y), (point.x, point.y))
                # The window manager can take a moment to apply the resize and
                # z-order, so re-assert them briefly before requiring the hit.
                for _ in range(20):
                    user32.SetForegroundWindow(hwnd)
                    hit = user32.WindowFromPoint(actual)
                    if hit == hwnd:
                        break
                    user32.SetWindowPos(hwnd, wintypes.HWND(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040)
                    time.sleep(0.05)
                self.assertEqual(hit, hwnd, f"Native click must hit the game window, not {describe(hit)}")
                # Use real button state: synthetic WM_LBUTTONDOWN can be undone
                # by a queued native WM_MOUSEMOVE reporting no held button.
                user32.mouse_event(0x0002 if down else 0x0004, 0, 0, 0, 0)
        else:
            windows = subprocess.check_output(["xdotool", "search", "--onlyvisible", "--name", r"^Thresholds of Ruin \| ASCII$"], text=True, timeout=10).split()
            self.assertEqual(len(windows), 1)
            subprocess.run(["xdotool", "windowfocus", "--sync", windows[0]], check=True, timeout=10)
            def underscore():
                subprocess.run(["xdotool", "key", "--window", windows[0], "underscore"], check=True, timeout=10)
            def key(key, down):
                subprocess.run(["xdotool", "keydown" if down else "keyup", "--window", windows[0], key], check=True, timeout=10)
            def mouse(down):
                subprocess.run(["xdotool", "mousemove", "--window", windows[0], str(click["x"]), str(click["y"]), "mousedown" if down else "mouseup", "1"], check=True, timeout=10)
        underscore()
        selected = self.ascii_frame(client, lambda f: f.get("travel_cursor") is not None)
        self.assertEqual(selected["state"]["observation"]["tick"], '0')
        capture.with_name(capture.stem + "-selection.ppm").write_bytes(read_capture(capture))
        key("Right", True)
        self.ascii_frame(client, lambda f: f.get("travel_cursor") == {"x":1,"y":0,"z":0})
        key("Right", False)
        key("Return", True)
        # Terminal travel status can arrive before its picture or the next
        # admission permission, just as on the automation path above.
        arrived = self.ascii_frame(client, arrived_picture)
        key("Return", False)
        self.assertEqual(arrived["state"]["observation"]["tick"],'100')
        # Click where the map draws the cell travelled from, one step west.
        start = next(t for t in arrived["map_tiles"] if t["position"] == {"x": -1, "y": 0, "z": 0})
        click.update(x=start["center"][0], y=start["center"][1])
        mouse(True)
        returned = self.ascii_frame(client, lambda f: arrived_picture(f)
            and f["travel"]["id"] != arrived["travel"]["id"])
        mouse(False)
        self.assertEqual(returned["state"]["observation"]["tick"],'200')
        self.assertTrue(read_capture(capture).startswith(b"P6\n1200 800\n255\n"))

    def travel_scenario(self, package):
        self.server(scenario=package)
        player, initial = self.client()
        ascii_client = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"], token=SPECTATOR_TOKEN)
        self.ascii_frame(ascii_client, lambda f: f["state"] is not None and not f["busy"])
        destination = next(c["key"] for c in initial["state"]["observation"]["visible_cells"] if c["position"] == {"x":7,"y":0,"z":0})
        self.request(player, {"type":"command", "context": initial["input_context"], "branch":initial["branch"], "command":{"type":"travel", "expected_revision":initial["state"]["revision"], "destination":destination}})
        stopped = self.terminal(player)
        # ASCII is attached as Spectator: wait for the exact role-projected
        # terminal picture, not the owner's private machine item disclosures.
        expected_observation = self.spectatorObservation(stopped["state"]["observation"])
        shown = self.ascii_frame(ascii_client, lambda f: f.get("travel")
                                and f["travel"] == stopped["travel"]
                                and f["state"]["observation"] == expected_observation)
        self.assertEqual(shown["travel"], stopped["travel"])
        self.assertSpectatorStateEqual(shown["state"], stopped["state"])
        self.assertFalse(shown["has_control"])
        return player, initial, stopped

    def test_harmless_discoveries_do_not_interrupt_travel(self):
        _, initial, arrived = self.travel_scenario("travel-harmless-discovery")
        self.assertFalse(initial["state"]["observation"]["ground_items"])
        self.assertFalse(any(c["place_hint"] for c in initial["state"]["observation"]["visible_cells"]))
        self.assertEqual(arrived["travel"]["phase"], "arrived")
        self.assertEqual(arrived["travel"]["completed_steps"], "7")
        self.assertEqual(arrived["state"]["observation"]["tick"], '700')
        self.assertTrue(arrived["state"]["observation"]["ground_items"])
        self.assertTrue(any(c["place_hint"] for c in arrived["state"]["observation"]["visible_cells"]))
        old_keys = {c["key"] for c in initial["state"]["observation"]["visible_cells"]}
        self.assertTrue(any(c["key"] not in old_keys for c in arrived["state"]["observation"]["visible_cells"]))

    def test_new_other_actor_interrupts_travel_as_potential_hazard(self):
        player, initial, stopped = self.travel_scenario("travel-hazard")
        self.assertFalse(initial["state"]["observation"]["visible_actors"])
        self.assertEqual(stopped["travel"]["phase"], "hazard")
        self.assertEqual(stopped["travel"]["completed_steps"], "1")
        self.assertTrue(stopped["state"]["observation"]["visible_actors"])
        synced = self.request(player, {"type":"snapshot"})
        self.assertDisclosedStateEqual(synced["state"], stopped["state"])
        self.assertEqual(synced["travel"], stopped["travel"])


class TravelFrameBarriers(unittest.TestCase):
    """Replay the real native test's waits without qualifying native OS input."""

    def replay_native_journeys(self, *, delayed_leg=None, delayed_fact=None):
        def frame(tick, *, journey=None, phase="arrived", cursor=None,
                  current=True, admission=True):
            return {"type": "frame", "state": {"observation": {"tick": str(tick)}},
                    "busy": False, "travel_cursor": cursor,
                    "travel": None if journey is None else {
                        "id": journey, "phase": phase, "completed_steps": "1"},
                    "observation_current": current, "can_admit_intention": admission,
                    "map_tiles": [{"position": {"x": -1, "y": 0, "z": 0},
                                   "center": [580, 388]}]}

        outbound = frame(100, journey="outbound")
        returned = frame(200, journey="return")
        frames = [frame(0), frame(0, cursor={"x": 0, "y": 0, "z": 0}),
                  frame(0, cursor={"x": 1, "y": 0, "z": 0})]

        def arrival(leg, current):
            if delayed_leg == leg:
                frames.append(frame(
                    (0 if leg == "outbound" else 100) if delayed_fact == "picture"
                    else (100 if leg == "outbound" else 200),
                    journey=leg, current=delayed_fact != "picture",
                    admission=delayed_fact != "admission"))
            frames.append(current)

        arrival("outbound", outbound)
        # A current old arrival and a distinct active journey cannot complete
        # the return wait, even with current pictures and admission permission.
        frames.extend([outbound, frame(100, journey="return", phase="active")])
        arrival("return", returned)
        pending = iter(frames)
        presented = []

        def until(predicate, seconds, *, include_transcript):
            self.assertGreater(seconds, 0)
            for shown in pending:
                presented.append(shown)
                line = json.dumps(shown)
                if predicate(line):
                    return line
            self.fail("Native travel wait exhausted the scripted presented frames")

        commands = []

        def native_input(command, **_):
            commands.append(command)
            if "mousedown" in command or "mouseup" in command:
                self.assertTrue(presented[-1]["can_admit_intention"],
                                "Native journey boundary must wait for admission")

        harness = TravelProcesses("test_native_underscore_and_mouse_click")
        with tempfile.TemporaryDirectory() as directory:
            harness.save = Path(directory) / "game.db"
            harness.address = "scripted-server"
            client = SimpleNamespace(until=until)
            with patch.object(harness, "server") as server, \
                    patch.object(harness, "launch", return_value=client) as launch, \
                    patch(__name__ + ".os", wraps=os) as platform, \
                    patch(__name__ + ".subprocess.check_output", return_value="123\n"), \
                    patch(__name__ + ".subprocess.run", side_effect=native_input), \
                    patch(__name__ + ".read_capture", return_value=b"P6\n1200 800\n255\n"):
                platform.name = "posix"
                platform.environ = {}
                harness.test_native_underscore_and_mouse_click()
            server.assert_called_once_with(scenario="travel")
            launch.assert_called_once_with("tor-client-ascii", [
                "--connect", "scripted-server", "--report-frames", "--capture",
                Path(directory) / "travel.ppm"])
        self.assertIs(presented[-1], returned)
        self.assertEqual(list(pending), [], "The return wait stopped before its complete picture")
        self.assertEqual(commands, [
            ["xdotool", "windowfocus", "--sync", "123"],
            ["xdotool", "key", "--window", "123", "underscore"],
            ["xdotool", "keydown", "--window", "123", "Right"],
            ["xdotool", "keyup", "--window", "123", "Right"],
            ["xdotool", "keydown", "--window", "123", "Return"],
            ["xdotool", "keyup", "--window", "123", "Return"],
            ["xdotool", "mousemove", "--window", "123", "580", "388", "mousedown", "1"],
            ["xdotool", "mousemove", "--window", "123", "580", "388", "mouseup", "1"],
        ])

    def test_current_native_journeys_keep_exact_inputs_and_distinct_arrival(self):
        self.replay_native_journeys()

    def test_native_arrivals_wait_for_current_pictures(self):
        for leg in ("outbound", "return"):
            with self.subTest(leg=leg):
                self.replay_native_journeys(delayed_leg=leg, delayed_fact="picture")

    def test_native_arrivals_wait_for_admission(self):
        for leg in ("outbound", "return"):
            with self.subTest(leg=leg):
                self.replay_native_journeys(delayed_leg=leg, delayed_fact="admission")


if __name__ == "__main__":
    unittest.main()
