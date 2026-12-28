"""Real desktop surface, input, local hosting and cross-client acceptance."""
from contextlib import contextmanager
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import unittest

HERE = Path(__file__).resolve().parents[1]
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
sys.path.insert(1, str(HERE / "scripts"))

from process_harness import ProcessTestCase, SPECTATOR_TOKEN, SUFFIX, TOKEN  # noqa: E402
from survival_cases import SurvivalCases  # noqa: E402
from bow_cases import BowCases  # noqa: E402
from touch_cases import TouchCases  # noqa: E402
from travel_cases import TravelCases  # noqa: E402

TITLE = "Thresholds of Ruin | Sprites"


class SpriteProcesses(BowCases, TouchCases, TravelCases, SurvivalCases, ProcessTestCase):
    graphical = True

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        if os.name == "nt":
            # The probe reports physical pixels. Without this, Windows can
            # rescale both ClientToScreen and SetCursorPos at 125% or 150%.
            dpi = ctypes.WinDLL("user32", use_last_error=True).SetThreadDpiAwarenessContext
            dpi.argtypes = [ctypes.c_void_p]
            dpi.restype = ctypes.c_void_p
            previous = dpi(-4)  # DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
            if not previous:
                raise ctypes.WinError(ctypes.get_last_error())
            cls.addClassCleanup(dpi, previous)
        target = Path(os.environ.get("TOR_SPRITE_TARGET", HERE / "target"))
        cls.executable = target / os.environ.get("TOR_TEST_PROFILE", "debug") / ("tor-client-sprite" + SUFFIX)
        if not cls.executable.is_file():
            raise FileNotFoundError(f"Build the sprite client before acceptance: {cls.executable}")

    def _native_window(self, client):
        self.assertIsNone(client.child.poll())
        if os.name != "nt":
            handles = subprocess.check_output([
                "xdotool", "search", "--onlyvisible", "--name", "^" + re.escape(TITLE) + "$"
            ], text=True, timeout=10).split()
            self.assertEqual(len(handles), 1)
            subprocess.run(["xdotool", "windowfocus", "--sync", handles[0]], check=True, timeout=10)
            return handles[0]
        user = ctypes.WinDLL("user32", use_last_error=True)
        user.FindWindowW.argtypes = [wintypes.LPCWSTR, wintypes.LPCWSTR]
        user.FindWindowW.restype = wintypes.HWND
        user.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
        hwnd = user.FindWindowW(None, TITLE)
        self.assertTrue(hwnd)
        pid = wintypes.DWORD()
        user.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
        self.assertEqual(pid.value, client.child.pid, "Never send input to an unrelated window")
        return hwnd

    def open_game(self, *args, token=TOKEN, trace=False, trace_path=False):
        self.probe = self.directory / f"captures-{len(self.processes)}"
        capture = {}
        if trace:
            capture["TOR_SPRITE_TRACE_MOTION"] = "1"
        if trace_path:
            capture["TOR_SPRITE_TRACE_PATH"] = "1"
        self.window_client = self.launch(
            "tor-client-sprite", ["--data", self.directory, "--probe", self.probe, *args],
            executable=self.executable, token=token, capture_stderr=True,
            extra_env=capture or None)
        self.native = None

    def shown(self, page, where=lambda _: True, capture=False):
        def match(line):
            if not line.startswith("{"):
                return False
            payload = json.loads(line)
            if "frame" not in payload:
                return False
            frame = payload["frame"]
            if frame["page"] == "Error":
                self.fail(f"Sprite startup or save failed. See {self.window_client.stderr_path}")
            return (frame["page"] == page and (not capture or payload["capture"]) and where(frame))

        found = self.window_client.until(match, seconds=150, include_transcript=False)
        payload = json.loads(found)
        self.scene = payload["frame"]
        if capture:
            file = self.probe / f"frame-{payload['presented']}.png"
            self.assertGreater(file.stat().st_size, 5000)
            self.assertEqual(file.read_bytes()[:8], b"\x89PNG\r\n\x1a\n")
            if dest := os.environ.get("TOR_SPRITE_CAPTURES"):
                directory = Path(dest)
                directory.mkdir(parents=True, exist_ok=True)
                name = re.sub(r"[^A-Za-z0-9]+", "-", self.scene["title"]).strip("-")
                if page == "Help":
                    name = f"{name or 'Title'}-{self.scene['index'] + 1}"
                (directory / f"{self.id().split('.')[-1]}-{page}-{name}.png").write_bytes(file.read_bytes())
        return self.scene

    def press(self, name):
        if not self.native:
            self.native = self.native_keys(self.window_client)
        self.native(name, True)
        self.native(name, False)

    def picture(self, page):
        self.press("F12")
        self.shown(page, capture=True)

    def click(self, label):
        xy = next((b[1:] for b in self.scene["buttons"] if b[0] == label), None)
        self.assertIsNotNone(xy, (label, self.scene["buttons"]))
        self.click_at(*xy)

    def click_at(self, x, y, button=1):
        if os.name != "nt":
            handle = self._native_window(self.window_client)
            subprocess.run(["xdotool", "mousemove", "--window", handle, str(x), str(y),
                            "click", str(button)], check=True, timeout=10)
            return
        with self.pointer_at(x, y) as user:
            user.mouse_event(2 if button == 1 else 8, 0, 0, 0, 0)
            time.sleep(0.06)
            user.mouse_event(4 if button == 1 else 16, 0, 0, 0, 0)
            time.sleep(0.05)

    @contextmanager
    def pointer_at(self, x, y):
        handle = self._native_window(self.window_client)
        if os.name != "nt":
            subprocess.run(["xdotool", "mousemove", "--window", handle, str(x), str(y)],
                           check=True, timeout=10)
            yield
            return
        user = ctypes.WinDLL("user32", use_last_error=True)
        user.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
        user.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
        bounds = wintypes.RECT()
        self.assertTrue(user.GetClientRect(handle, ctypes.byref(bounds)))
        self.assertEqual([bounds.right, bounds.bottom], self.scene["window"])
        user.SetForegroundWindow.argtypes = [wintypes.HWND]
        user.WindowFromPoint.argtypes = [wintypes.POINT]
        user.WindowFromPoint.restype = wintypes.HWND
        original = wintypes.POINT()
        self.assertTrue(user.GetCursorPos(ctypes.byref(original)))
        point = wintypes.POINT(x, y)
        self.assertTrue(user.ClientToScreen(handle, ctypes.byref(point)))
        user.SetForegroundWindow(handle)
        if user.WindowFromPoint(point) != handle:
            # A newly created test window may open underneath the shell on
            # Windows. Raise only this verified child, then immediately
            # return it to the normal stack before testing visibility.
            user.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int,
                                          ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT]
            flags = 0x0001 | 0x0002 | 0x0010  # NOSIZE, NOMOVE, NOACTIVATE
            self.assertTrue(user.SetWindowPos(handle, -1, 0, 0, 0, 0, flags))
            self.assertTrue(user.SetWindowPos(handle, -2, 0, 0, 0, 0, flags))
            user.SetForegroundWindow(handle)
        # A Windows notification can temporarily cover the lower toolbar.
        # Wait away from the target, so hovering cannot keep a toast open.
        # Never click through an obstruction or move the game past the taskbar.
        until = time.monotonic() + 12
        while user.WindowFromPoint(point) != handle and time.monotonic() < until:
            time.sleep(0.1)
        self.assertEqual(user.WindowFromPoint(point), handle,
                         "Native target is obstructed or outside the work area")
        self.assertTrue(user.SetCursorPos(point.x, point.y))
        try:
            time.sleep(0.05)
            self.assertEqual(user.WindowFromPoint(point), handle, "Pointer must hit the test surface")
            actual = wintypes.POINT()
            self.assertTrue(user.GetCursorPos(ctypes.byref(actual)))
            self.assertEqual((actual.x, actual.y), (point.x, point.y))
            yield user
        finally:
            user.SetCursorPos(original.x, original.y)

    def close_window(self):
        self.native_close_request(self.window_client)
        self.assertEqual(self.window_client.child.wait(timeout=90), 0)
        self.window_client.stop()
        if dest := os.environ.get("TOR_SPRITE_CAPTURES"):
            for image in self.probe.glob("motion-*.png"):
                out = Path(dest) / self.id().split(".")[-1]
                out.mkdir(exist_ok=True, parents=True)
                (out / image.name).write_bytes(image.read_bytes())

    def check_pose_frames(self, pose):
        from test_capture_process import png_rgb

        # Check the actual center of the playfield, independently of the
        # reported pose. Changes to the UI or log alone cannot satisfy this.
        frames = sorted(self.probe.glob(f"motion-{pose}-*.png"))
        patches = set()
        for path in frames:
            w, h, rgb = png_rgb(path.read_bytes())
            rows = [((h // 2 + y) * w + w // 2 - 20) * 3 for y in range(-20, 20)]
            patches.add(b"".join(rgb[row:row + 120] for row in rows))
        self.assertGreaterEqual(len(patches), 2, f"{pose} needs distinct rendered poses")

    def test_native_shortcuts_open_an_item_and_search_only_when_invoked(self):
        import sqlite3
        from contextlib import closing

        from checkpoint_payload import read_records

        self.open_game("--scenario", "rogue-tutorial", "--seed", "42",
                       "--touch-controls", "--size", "960x580")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])

        def buttons(frame):
            return {name: (x, y) for name, x, y in frame["buttons"]}

        self.assertNotIn("1 · Search", buttons(start))
        self.click("Menu")
        menu = self.shown("Pause")
        self.assertIn("Save and quit", buttons(menu))
        self.click("Shortcuts")
        self.shown("Shortcuts")
        for number, kind, page, name in [(1, "a skill", "AssignSkill", "Search"),
                                         (2, "an item", "AssignItem", "Shortbow")]:
            self.click(f"Shortcut {number}")
            self.shown("Assign")
            self.click(f"Choose {kind}")
            self.shown(page)
            self.pick_from_menu(name)
            bound = self.shown("Shortcuts")
            self.assertEqual(bound["time"], start["time"])
        self.click("Done")
        field = self.shown("Field", lambda f: f["ready"])
        self.assertEqual(buttons(field)["Pack"], buttons(start)["Pack"])
        self.assertIn("2 · Shortbow", buttons(field))
        self.picture("Field")
        self.press("2")
        selected = self.shown("Item")
        self.assertEqual(selected["time"], start["time"])
        self.assertEqual(selected["pack"], start["pack"])
        self.assertIn("Wield", buttons(selected))
        self.press("Escape")
        self.shown("Pack")
        self.press("Escape")
        self.shown("Field")
        self.click("1 · Search")
        searched = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
        self.assertEqual(searched["pack"], start["pack"])
        self.click("Menu")
        self.shown("Pause")
        self.click("Save and return to title")
        self.shown("Title")
        save, = self.directory.glob("saves/*/game.db")
        with closing(sqlite3.connect(save)) as db:
            rows = (r["entry"] for r in read_records(db))
            actions = [r["content"]["action"].get("id") for r in rows
                       if str(r.get("actor")) == "1" and r["content"]["type"] == "intention_admitted"]
        self.assertEqual(actions, ["rogue.search"])
        self.click("Continue")
        resumed = self.shown("Field", lambda f: f["ready"])
        self.assertNotIn("1 · Search", buttons(resumed))
        self.assertNotIn("2 · Shortbow", buttons(resumed))
        self.close_window()

    def test_late_wait_keeps_skills_selected_instead_of_taking_stairs(self):
        from stream_relay import StreamRelay

        self.server(scenario="rogue-tutorial", seed=42)
        witness, first = self.client(observe=True)
        home = first["state"]["observation"]
        relay = StreamRelay(self.address)
        self.addCleanup(relay.close)
        self.open_game("--connect", relay.address, "--actor", "1", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])

        def highlight_skills(ready):
            self.press("e")
            menu = self.shown("Actions")
            self.assertEqual(menu["ready"], ready)
            labels = [label for label, *_ in menu["buttons"]]
            self.assertEqual(labels[0], "Ascend")
            self.assertIn("Skills", labels)
            for _ in range(labels.index("Skills") + 1):
                self.press("Down")
            # The normal probe doesn't report a changed keyboard highlight.
            # Capture to ensure these keystrokes have actually been presented.
            self.picture("Actions")
            self.assertEqual(self.scene["ready"], ready)

        # Prove this sequence really selects Skills before introducing a delay.
        highlight_skills(True)
        self.press("Return")
        self.assertEqual(self.shown("Skills")["time"], start["time"])
        self.press("Escape")
        self.shown("Field", lambda f: f["ready"])

        relay.gate.clear()
        try:
            self.press("space")
            self.assertTrue(relay.held.wait(15))
            waited = self.frame(witness, lambda f: f.get("state") and
                                int(f["state"]["observation"]["tick"]) > start["time"],
                                seconds=30)["state"]["observation"]
            self.assertEqual(waited["position"], home["position"])
            busy = self.shown("Field", lambda f: not f["ready"])
            stalled = busy if busy["notice"] else self.shown("Field", lambda f: f["notice"] or f["ready"])
            self.assertFalse(stalled["ready"])
            self.assertEqual(stalled["notice"], "Still waiting. Your action may have worked.")
            highlight_skills(False)
        finally:
            relay.gate.set()

        settled = self.shown("Actions", lambda f: f["ready"] and f["time"] == int(waited["tick"]))
        labels = [label for label, *_ in settled["buttons"]]
        self.assertEqual(labels[0], "Ascend")
        self.assertIn("Skills", labels)
        self.press("Return")
        # Fail promptly on a stray stair command instead of waiting for Skills.
        line = self.window_client.until(
            lambda text: text.startswith("{") and "frame" in (data := json.loads(text))
            and data["frame"]["page"] != "Actions", seconds=30, include_transcript=False)
        result = json.loads(line)["frame"]
        self.assertEqual(result["page"], "Skills", "Enter lost the selection after Wait")
        self.assertTrue(result["ready"])
        self.assertEqual(result["time"], settled["time"])
        after = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertEqual(after["tick"], waited["tick"])
        self.assertEqual(after["level_name"], home["level_name"])
        self.assertEqual(after["position"], home["position"])
        self.close_window()

    def test_hover_preserves_the_keyboard_menu_choice_until_a_click(self):
        self.open_game("--size", "960x580")
        title = self.shown("Title")
        labels = [b[0] for b in title["buttons"]]
        for _ in range(labels.index("How to play") + 1):
            self.press("Down")
        self.picture("Title")
        _, x, y = next(b for b in title["buttons"] if b[0] == "Bestiary")
        with self.pointer_at(x, y):
            self.press("Return")
        line = self.window_client.until(
            lambda text: text.startswith("{") and "frame" in (data := json.loads(text))
            and data["frame"]["page"] != "Title",
            seconds=90, include_transcript=False)
        self.assertEqual(json.loads(line)["frame"]["page"], "Help")
        self.press("Escape")
        self.shown("Title")
        self.press("Down")
        self.picture("Title")
        self.click("Bestiary")
        self.shown("Bestiary")
        self.close_window()

    def test_enter_above_unknown_ground_does_not_select_the_hero(self):
        self.open_game("--scenario", "two-room", "--seed", "42", "--size", "960x580")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.press("x")
        aiming = self.shown("Field", lambda f: f["aiming"])
        x, y, tile = aiming["hero"]
        # The room ends one square to the west. No cursor or tile is
        # highlighted in the dark space beyond it.
        with self.pointer_at(x - 4 * tile, y):
            self.picture("Field")
            self.press("Return")
            self.press("F12")
            line = self.window_client.until(
                lambda text: text.startswith("{") and json.loads(text).get("capture"),
                seconds=30, include_transcript=False)
            after = json.loads(line)["frame"]
            self.assertEqual(after["page"], "Field")
            self.assertTrue(after["aiming"])
            self.assertEqual(after["time"], start["time"])
        with self.pointer_at(x, y):
            self.picture("Field")
            self.press("Return")
        self.assertEqual(self.shown("Inspect")["time"], start["time"])
        self.close_window()

    def test_releasing_an_expired_aim_notice_does_not_fire(self):
        self.server(scenario="rogue-tutorial", seed=42)
        witness, first = self.client(observe=True)

        def item(snapshot, identity):
            return next(i for i in snapshot["state"]["observation"]["inventory"]
                        if i.get("identity") == identity)

        def arrows(snapshot):
            return int(item(snapshot, "item.weapon.arrow")["quantity"])

        bow = item(first, "item.weapon.shortbow")["id"]

        def equipped(frame):
            return frame.get("state") and any(
                row["item"] == bow and row["equipped_slot"] == 0
                for row in frame["state"]["observation"]["interactions"]["inventory"])

        self.open_game("--connect", self.address, "--touch-controls", "--size", "960x580")
        self.shown("Field", lambda f: f["ready"] and f["control"])
        self.press("i")
        self.shown("Pack")
        self.pick_from_menu("Shortbow")
        self.shown("Item")
        self.pick_from_menu("Wield")
        before = self.frame(witness, equipped, seconds=60)
        observation = before["state"]["observation"]
        self.shown("Field", lambda f: f["ready"] and f["time"] >= int(observation["tick"]))
        north = dict(observation["position"], y=observation["position"]["y"] - 1)
        self.assertTrue(any(c["position"] == north and not c["wall"]
                            for c in observation["visible_cells"]))
        for level in (1, 2, 3):
            self.click("Zoom in")
            self.shown("Field", lambda f, expected=level: f["zoom"] == expected)
        self.press("f")
        self.shown("Skills")
        self.pick_from_menu("Launch")
        self.shown("Projectiles", lambda f: f["ready"])
        self.pick_from_menu("Shortbow")
        ammo = self.shown("Projectiles", lambda f: f["ready"] and any(
            b[0].startswith("Arrow") for b in f["buttons"]))
        self.click(next(b[0] for b in ammo["buttons"] if b[0].startswith("Arrow")))
        aim = self.shown("Field", lambda f: f["ready"] and f["aiming"])
        tick = aim["time"]
        x, hero_y, tile = aim["hero"]
        # Launch cannot target the archer's own square. The resulting
        # notice is centered one quarter down the physical client area.
        self.click_at(x, hero_y)
        notice = self.shown("Field", lambda f: f["notice"])
        self.assertEqual(notice["notice"], "Choose a different target.")
        y = notice["window"][1] // 4
        self.assertLess(abs(y - (hero_y - tile)), tile // 2)

        def held_capture(expected_notice):
            # Bound the time we hold the real button even if presentation stalls.
            self.press("F12")
            line = self.window_client.until(
                lambda text: text.startswith("{") and json.loads(text).get("capture"),
                seconds=10, include_transcript=False)
            frame = json.loads(line)["frame"]
            self.assertEqual((frame["page"], frame["notice"]), ("Field", expected_notice))
            self.assertTrue(frame["ready"] and frame["aiming"])
            self.assertEqual(frame["time"], tick)

        def expired(text):
            frame = json.loads(text).get("frame") if text.startswith("{") else None
            return frame and frame["page"] == "Field" and frame["notice"] is None

        with self.pointer_at(x, y) as user:
            if os.name == "nt":
                user.mouse_event(2, 0, 0, 0, 0)
            else:
                subprocess.run(["xdotool", "mousedown", "1"], check=True, timeout=10)
            try:
                time.sleep(0.06)
                held_capture(notice["notice"])
                self.window_client.until(expired, seconds=12, include_transcript=False)
                held_capture(None)
            finally:
                if os.name == "nt":
                    user.mouse_event(4, 0, 0, 0, 0)
                else:
                    subprocess.run(["xdotool", "mouseup", "1"], check=True, timeout=10)
            time.sleep(0.05)
            self.picture("Field")
        self.assertTrue(self.scene["aiming"], "releasing the notice fired the bow")
        self.assertTrue(self.scene["ready"])
        self.assertEqual(self.scene["time"], tick)
        self.assertEqual(arrows(self.request(witness, {"type": "snapshot"})), arrows(before))

        # A fresh, deliberate click on the same pixel should launch one arrow.
        self.click_at(x, y)
        self.shown("Field", lambda f: f["ready"] and not f["aiming"] and f["time"] > tick)
        self.assertEqual(arrows(self.request(witness, {"type": "snapshot"})), arrows(before) - 1)
        self.close_window()

    def test_desktop_zoomed_look_keeps_the_tablet_visible_before_enter(self):
        self.check_field_cursor(touch=False)

    def test_pad_zoomed_look_keeps_the_tablet_visible_before_choose(self):
        self.check_field_cursor(touch=True)

    def check_field_cursor(self, touch):
        options = ["--touch-controls"] if touch else []
        self.open_game("--scenario", "two-room", "--seed", "42", "--size", "960x580", *options)
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertEqual(start["touch"], touch)
        for level in range(1, 4):
            self.click("Zoom in")
            self.shown("Field", lambda f: f["zoom"] == level)
        origin = self.scene["hero"]
        if touch:
            self.click("Look")
        else:
            self.press("x")
        aiming = self.shown("Field", lambda f: f["aiming"])
        # The stone tablet is seven tiles east, beyond the right edge at this zoom.
        self.assertGreater(origin[0] + 7 * origin[2], aiming["window"][0])
        if touch:
            _, cx, cy = next(b for b in aiming["buttons"] if b[0] == "Self")
            east, = [b for b in aiming["buttons"] if b[0] == "Step" and b[1] > cx and b[2] == cy]
            for _ in range(7):
                self.click_at(*east[1:])
                self.picture("Field")
        else:
            for _ in range(7):
                self.press("Right")
            self.picture("Field")
        x, _, tile = self.scene["hero"]
        width = self.scene["window"][0]
        self.assertGreater(x + 7 * tile, 0)
        self.assertLess(x + 7 * tile + tile // 2, width * (1 - 68 / self.scene["size"][0]))
        self.assertEqual(self.scene["time"], start["time"])
        if touch:
            self.click("Choose")
        else:
            # A stray trackpad movement across a control must neither erase
            # the selected tile nor redirect the confirmation to the hero.
            _, mx, my = next(b for b in self.scene["buttons"] if b[0] == "Zoom out")
            with self.pointer_at(mx, my):
                self.picture("Field")
                self.assertEqual(self.scene["guidance"], "target")
                self.press("Return")
        preview = self.shown("Inspect")
        self.assertIn("Fetch stone tablet", [b[0] for b in preview["buttons"]])
        self.assertEqual(preview["time"], start["time"])
        self.press("Escape")
        back = self.shown("Field", lambda f: not f["aiming"])
        self.assertEqual((back["time"], back["hero"]), (start["time"], origin))
        self.close_window()

    def test_closing_while_the_writer_is_late_confirms_the_original_turn_once(self):
        from threading import Event

        from stream_relay import StreamRelay

        self.server("--save-target-ms", 100, "--save-max-ms", 5000, "--save-idle-ms", 100,
                    "--save-reply-ms", 250, "--checkpoint-interval", 0,
                    scenario="two-room", writer_barrier=True)
        witness, _ = self.client(observe=True)
        closing = Event()
        behind = Event()
        waiting_ids, receipts = [], []

        def observe(message):
            if not closing.is_set():
                return
            if message["type"] == "error" and message["code"] == "save_behind":
                waiting_ids.append(message["request_id"])
                behind.set()
            elif message["type"] == "ack":
                receipts.append(message["request_id"])

        relay = StreamRelay(self.address, on_server_message=observe)
        self.addCleanup(relay.close)
        self.open_game("--connect", relay.address, "--size", "1120x700")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.flush_save()
        with self.held_save_writer() as barrier:
            self.press("space")
            waited = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
            barrier.wait()
            closing.set()
            self.native_close_request(self.window_client)
            self.assertTrue(behind.wait(12), "server never reported the queued save")
            barrier.assert_held()
            self.assertEqual(receipts, [])
        self.assertEqual(self.window_client.child.wait(timeout=60), 0)
        self.window_client.stop()
        self.assertEqual(len(receipts), 1)
        self.assertNotIn(receipts[0], waiting_ids)
        barrier.assert_released()
        view = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertEqual(int(view["tick"]), waited["time"], "closing must not replay the wait")

    def test_save_and_quit_after_switching_adventures_preserves_both(self):
        # A return to the title closes one host. A later quit must finish
        # closing the next one, leave the process and keep both adventures.
        self.open_game("--scenario", "two-room", "--seed", "17", "--touch-controls")
        self.shown("Field", lambda f: f["control"] and f["ready"])
        self.click("Wait")
        first = self.shown("Field", lambda f: f["ready"] and f["time"] > 0)
        self.click("Menu")
        self.shown("Pause")
        self.click("Save and return to title")
        self.shown("Title")
        self.click("New adventure")
        self.shown("Scenarios")
        self.click("Rogue")
        self.shown("Seed")
        self.click("7")
        self.shown("Seed", lambda f: f["seed"] == "7")
        self.click("Begin adventure")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        x, y, tile = start["hero"]
        self.click_at(x + 3 * tile, y + tile)
        second = self.shown("Field", lambda f: f["ready"] and f["pack"] == start["pack"] + 1)
        self.click("Menu")
        self.shown("Pause")
        self.click("Save and quit")
        self.assertEqual(self.window_client.child.wait(timeout=90), 0)
        self.window_client.stop()

        self.open_game("--touch-controls")
        self.shown("Title")
        self.click("Continue")
        loaded = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.assertEqual((loaded["pack"], loaded["time"]), (second["pack"], second["time"]))
        self.click("Menu")
        self.shown("Pause")
        self.click("Save and return to title")
        self.shown("Title")
        self.click("Load adventure")
        self.shown("Saves")
        self.click("Two Room")
        older = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.assertEqual((older["pack"], older["time"]), (first["pack"], first["time"]))
        self.close_window()

        # No turn was spent in the older adventure. Continue must still
        # reopen it, even after a cold start and with a newer save on disk.
        self.open_game("--touch-controls")
        self.shown("Title")
        self.picture("Title")
        self.click("Continue")
        continued = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.assertEqual((continued["pack"], continued["time"]), (first["pack"], first["time"]))
        self.close_window()

    def test_seeded_standalone_native_inventory_movement_save_and_reopen(self):
        self.open_game("--scenario", "two-room", "--seed", "17", "--touch-controls", "--size", "1050x640")
        start = self.shown("Field", lambda f: f["ready"])
        self.assertTrue(start["control"] and start["touch"])
        self.assertEqual(start["pack"], 0)
        self.assertGreater(start["cells"], 4)
        self.picture("Field")
        x, y, tile = self.scene["hero"]
        self.click_at(x + tile, y, 3)
        inspected = self.shown("Inspect")
        self.assertEqual(inspected["time"], start["time"])
        self.press("Escape")
        self.shown("Field")
        self.click("Pick up")
        self.shown("Loot")
        self.assertIn("token", self.scene["buttons"][0][0].lower())
        self.press("Return")
        taken = self.shown("Field", lambda f: f["ready"] and f["pack"] == 1)
        self.assertGreater(taken["time"], start["time"])
        self.press("i")
        self.shown("Pack")
        self.picture("Pack")
        self.press("Return")
        self.shown("Item")
        self.press("Escape")
        self.shown("Pack")
        self.press("Escape")
        self.shown("Field")
        self.press("Right")
        walked = self.shown("Field", lambda f: f["ready"] and f["time"] > taken["time"])
        self.click("Menu")
        self.shown("Pause")
        self.click("Save and return to title")
        self.shown("Title")
        saves = set(self.directory.glob("saves/*/game.db"))
        self.assertEqual(len(saves), 1)
        self.press("Return")
        restored = self.shown("Field", lambda f: f["ready"])
        self.assertEqual(restored["time"], walked["time"])
        self.assertEqual(restored["pack"], 1)
        self.close_window()
        self.open_game("--scenario", "two-room", "--seed", "17")
        self.assertEqual(self.shown("Field", lambda f: f["ready"])["pack"], 0)
        self.close_window()
        self.assertTrue(saves < set(self.directory.glob("saves/*/game.db")))

    def test_hunger_warns_before_starvation_and_food_picker_only_changes_on_eat(self):
        from nutrition_package import prepare

        self.server(scenario=prepare(self, initial=3), seed=42)
        witness, first = self.client(observe=True)
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])

        def review(stage, reserve):
            self.click("Character")
            hero = self.shown("Hero")
            row, = [text for text, *_ in hero["buttons"] if "Food reserve" in text]
            self.assertIn(stage, row)
            self.assertIn(f"{reserve} / 12", row)
            return row

        review("Hungry", 3)
        self.click("Back")
        self.shown("Field")
        self.press("space")
        weak = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
        self.click(review("Weak", 2))
        food = self.shown("Food")
        # The pack also holds an inedible item physically categorized as food.
        meal, = [label for label, *_ in food["buttons"] if label != "Back"]
        self.assertEqual(meal.split(), ["Fixture", "meal", "×", "2"])
        self.click(meal)
        self.assertEqual(self.shown("Item")["time"], weak["time"])
        self.click("Eat")
        self.shown("Field", lambda f: f["ready"] and f["time"] > weak["time"])
        final = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        before = first["state"]["observation"]["inventory"]
        edible = next(i["id"] for i in before if i["name"] == "fixture meal")
        self.assertEqual(next(i["quantity"] for i in final["inventory"] if i["id"] == edible), "1")
        food = final["combat"]["own_stats"]["nutrition"]
        self.assertGreater(food["reserve"], 2)
        review(food["hunger"].capitalize(), food["reserve"])
        self.close_window()

    def test_rest_stops_at_the_first_hunger_warning_without_spending_another_turn(self):
        from nutrition_package import prepare

        self.server(scenario=prepare(self, initial=8), seed=42)
        witness, first = self.client(SPECTATOR_TOKEN, observe=True)
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.click("Actions")
        self.shown("Actions")
        self.pick_from_menu("Rest up to 5 turns")
        self.shown("Field", lambda f: any(b[0] == "Stop resting" for b in f["buttons"]))
        hungry = self.shown("Field", lambda f: f["ready"] and f["time"] >= start["time"] + 200)
        self.assertEqual(hungry["time"], start["time"] + 200)
        self.assertNotIn("Stop resting", [b[0] for b in hungry["buttons"]])
        time.sleep(1.5)
        self.picture("Field")
        self.assertEqual(self.scene["time"], hungry["time"])
        final = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertEqual(int(final["tick"]) - int(first["state"]["observation"]["tick"]), 200)
        nutrition = final["combat"]["own_stats"]["nutrition"]
        self.assertEqual((nutrition["hunger"], nutrition["reserve"]), ("hungry", 6))
        self.close_window()

    def test_explicitly_stopping_rest_spends_only_the_turn_already_requested(self):
        from nutrition_package import prepare

        self.server(scenario=prepare(self, initial=12), seed=42)
        witness, first = self.client(SPECTATOR_TOKEN, observe=True)
        self.open_game("--connect", self.address, "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.click("Actions")
        self.shown("Actions")
        self.pick_from_menu("Rest up to 5 turns")
        self.shown("Field", lambda f: any(b[0] == "Stop resting" for b in f["buttons"]))
        self.click("Stop resting")
        self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"] and
                   all(b[0] != "Stop resting" for b in f["buttons"]))
        time.sleep(1.5)
        self.picture("Field")
        self.assertEqual(self.scene["time"], start["time"] + 100)
        final = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertEqual(int(final["tick"]) - int(first["state"]["observation"]["tick"]), 100)
        self.close_window()

    def test_reopening_paused_meal_names_and_resumes_only_that_meal(self):
        from nutrition_package import prepare

        package = prepare(self, peer=True, consume_turns=3, unit_ticks=100000)
        game = self.server("--checkpoint-interval", 1, scenario=package)
        player, before = self.client()
        blocker, _ = self.client(actor=2)
        meal = next(i for i in before["state"]["observation"]["inventory"] if i["name"] == "fixture meal")
        started = self.act(player, {"type": "eat", "item": meal["id"]})
        self.assertTrue(started["state"]["observation"]["combat"]["preparation_active"])
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        game.stop()
        player.stop()
        blocker.stop()

        self.server("--checkpoint-interval", 1, scenario=package, seed=None)
        witness, restored = self.client(observe=True)
        peer, _ = self.client(actor=2)
        self.assertEqual(restored["intentions"][0]["phase"], "paused")
        self.assertEqual(restored["intentions"][0]["intention"], started["intentions"][0]["intention"])
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.assertIn("Resume", [b[0] for b in start["buttons"]])
        self.click("Actions")
        nearby = self.shown("Actions")
        self.assertEqual(nearby["time"], start["time"])
        self.assertFalse(any(b[0].startswith("Stop") for b in nearby["buttons"]))
        self.click("Resume eating the fixture meal")

        # The second player holds time still until the very same meal resumes.
        active = self.frame(witness, lambda f: f.get("state") is not None
                            and f["state"]["observation"]["combat"]["preparation_active"])
        self.assertEqual(active["intentions"][0]["intention"], started["intentions"][0]["intention"])
        self.assertIsNone(self.request(peer, {"type": "snapshot"})["error"])
        self.assertIsNone(self.act(peer, {"type": "wait"})["error"])
        final = self.frame(witness, lambda f: f.get("state") is not None
                           and f["state"]["observation"]["combat"]["own_stats"]["nutrition"]["reserve"] > 8)
        view = final["state"]["observation"]
        self.assertEqual(next(i["quantity"] for i in view["inventory"] if i["id"] == meal["id"]), "1")
        field = self.shown("Field", lambda f: f["ready"] and f["time"] >= int(view["tick"]))
        self.assertNotIn("Resume", [b[0] for b in field["buttons"]])
        self.close_window()

    def test_recover_from_a_save_never_queues_an_extra_wait(self):
        import sqlite3
        from contextlib import closing

        from checkpoint_payload import read_records
        from nutrition_package import prepare

        package = prepare(self, peer=True)
        game = self.server(scenario=package)
        player, _ = self.client()
        blocker, _ = self.client(actor=2)
        # Another character is due now, so the first wait's recovery is preserved.
        self.assertIsNone(self.act(player, {"type": "wait"})["error"])
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        game.stop()
        player.stop()
        blocker.stop()
        self.server(scenario=package, seed=None)
        peer, _ = self.client(actor=2)
        witness, first = self.client(observe=True)
        view = first["state"]["observation"]
        left = int(view["combat"]["recovery_remaining"])
        self.assertGreater(left, 0)
        self.open_game("--connect", self.address, "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.assertIn("Recover", [b[0] for b in start["buttons"]])
        self.click("Recover")
        self.picture("Field")
        self.assertEqual(self.request(witness, {"type": "snapshot"})["intentions"], [])
        self.assertIsNone(self.request(peer, {"type": "snapshot"})["error"])
        self.assertIsNone(self.act(peer, {"type": "wait"})["error"])
        ready = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"]
                           and "Wait" in [b[0] for b in f["buttons"]])
        self.assertEqual(ready["time"], start["time"] + left)
        previous = {b[0]: b[1:] for b in start["buttons"]}
        current = {b[0]: b[1:] for b in ready["buttons"]}
        self.assertEqual(previous["Recover"], current["Wait"])
        for label in ("Pack", "Skills", "Look", "Map", "Actions"):
            self.assertEqual(previous[label], current[label], label)
        self.close_window()
        self.flush_save()
        with closing(sqlite3.connect(self.save)) as db:
            entries = (record["entry"] for record in read_records(db))
            actions = [e["content"]["action"]["type"] for e in entries
                       if e["content"]["type"] == "intention_admitted" and int(e["actor"]) == 1]
        self.assertEqual(actions, ["wait"])

    def test_a_hit_shows_the_health_cost_and_then_clears_without_a_new_turn(self):
        self.server(scenario="mob-arena", seed=7)
        witness, initial = self.client(observe=True, actor=1)
        hp = int(initial["state"]["observation"]["combat"]["hp"])
        self.open_game("--connect", self.address, "--actor", "1", "--touch-controls",
                       "--size", "1120x700")
        first = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertIsNone(first.get("health_change"))
        x, y, step = first["hero"]
        self.click_at(x + 2 * step, y)
        contact = self.shown("Field", lambda f: f["ready"] and f["time"] > first["time"])
        x, y, step = contact["hero"]
        self.click_at(x + step, y)
        # The arena's sentinel deals its opening blow on this step.
        hit = self.shown("Field", lambda f: f["ready"] and f["time"] > contact["time"])
        after = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        cost = int(after["combat"]["hp"]) - hp
        self.assertLess(cost, 0)
        self.assertEqual(hit.get("health_change"), str(cost))
        self.picture("Field")
        if self.scene["health_change"] is not None:
            self.shown("Field", lambda f: f["health_change"] is None)
        self.assertEqual(self.scene["time"], hit["time"])
        self.close_window()

    def test_mob_arena_shows_the_combatants_and_marks_only_the_two_enemies(self):
        self.arena_figures("mob-arena", uniforms=True)

    def test_an_unnamed_appearance_in_the_same_arena_keeps_its_own_cloth(self):
        import shutil
        import tomllib
        from arena_matrix import toml_source

        # Even if the palette includes art for a particular job, a name or
        # faction cannot give away a body the player has not been shown.
        package = self.directory / "plain-clothes"
        shutil.copytree(ROOT / "scenarios/mob-arena", package)
        path = package / "catalog/actors.toml"
        catalog = tomllib.loads(path.read_text(encoding="utf-8"))
        for actor in catalog["actors"].values():
            actor.pop("asset")
        path.write_text(toml_source(catalog), encoding="utf-8", newline="\n")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.arena_figures(package, uniforms=False)

    def arena_figures(self, scenario, *, uniforms):
        from test_capture_process import png_rgb

        self.server(scenario=scenario, seed=7)
        witness, initial = self.client(observe=True, actor=1)
        observed = initial["state"]["observation"]
        at = observed["position"]
        relations = {r["actor"]: r["hostile"] for r in observed["combat"]["actors"]}
        # Two-cell bodies can disclose a second row above the same square.
        figures = {}
        for actor in observed["visible_actors"]:
            if actor["id"] != observed["self_target"]:
                pos = actor["position"]
                figures[pos["x"] - at["x"], pos["y"] - at["y"]] = actor
        self.assertEqual(len(figures), 3)
        self.assertEqual(sum(relations[a["id"]] for a in figures.values()), 2)

        self.open_game("--connect", self.address, "--actor", "1", "--touch-controls",
                       "--size", "1120x700")
        field = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertEqual(field["actors"], 4)
        self.picture("Field")
        shot, = self.probe.glob("frame-*.png")
        width, height, rgb = png_rgb(shot.read_bytes())
        px, py, stride = self.scene["hero"]
        tile = round(stride * width / self.scene["window"][0])
        # Fresh saves can choose the same colours by chance. Check the actual
        # presence of dyed cloth on each body without relying on uniqueness.
        dyes = [bytes.fromhex(code) for code in
                ("347f84", "965375", "9d663d", "577a52", "715b99", "ac5c46", "50749f", "726f74")]
        jobs = {
            "blue sentinel": ("sentinel.blue", "355fc0"),
            "red sentinel": ("sentinel.red", "95203e"),
            "red arcanist": ("mage.red", "cf333d"),
        }
        self.assertEqual({a["name"] for a in figures.values()}, set(jobs))
        for (dx, dy), actor in figures.items():
            if uniforms:
                model, color = jobs[actor["name"]]
                self.assertEqual(actor.get("asset"), "creature.humanoid.human." + model)
            else:
                self.assertIsNone(actor.get("asset"))
            self.assertTrue(actor.get("appearance_seed"))
            x, y = width // 2 + dx * tile, height // 2 + dy * tile
            body = b"".join(rgb[3 * (width * row + x - tile // 3):3 * (width * row + x + tile // 3)]
                            for row in range(y - tile // 3, y + tile // 3))
            cloth = bytes.fromhex(color) if uniforms else max(dyes, key=body.count)
            self.assertGreater(body.count(cloth), 40, (dx, dy))
            corner = b"".join(rgb[3 * (width * row + x + tile // 8):3 * (width * row + x + tile // 2)]
                              for row in range(y - tile * 2 // 3, y - tile // 6))
            rim = corner.count(bytes.fromhex("ff8871"))
            if relations[actor["id"]]:
                self.assertGreater(rim, 30, (dx, dy))
            else:
                self.assertEqual(rim, 0)
                ally = px + dx * stride, py + dy * stride, cloth

        x, y, cloth = ally
        self.click_at(x, y, button=3)
        self.assertEqual(self.shown("Inspect")["time"], field["time"])
        self.picture("Inspect")
        portrait, = set(self.probe.glob("frame-*.png")) - {shot}
        self.assertGreater(png_rgb(portrait.read_bytes())[2].count(cloth), 30)
        self.press("Escape")
        self.shown("Field")
        after = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertEqual(after["tick"], observed["tick"])
        self.close_window()

    def test_camp_goal_does_not_steal_the_tap_on_a_distant_potion(self):
        # This is the tablet path out of camp. One stride northwest and one
        # north picks up food. The bottle is now four squares below the hero,
        # directly under the default position of the objective.
        self.open_game("--scenario", "sunken-wilds", "--seed", "7",
                       "--touch-controls", "--size", "1120x728")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        x, y, tile = start["hero"]
        self.click_at(x - tile, y - 2 * tile)
        landed = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"]
                            and f["guidance"] == "goal")
        self.picture("Field")
        x, y, tile = landed["hero"]
        self.click_at(x + 2 * tile, y + 4 * tile)

        def reacted(line):
            frame = json.loads(line).get("frame") if line.startswith("{") else None
            return frame and (frame["page"] != "Field" or frame["pose"] == "walk")

        reply = self.window_client.until(reacted, seconds=30, include_transcript=False)
        self.assertEqual(json.loads(reply)["frame"]["page"], "Field")
        self.shown("Field", lambda f: f["pose"] == "reach")
        received = self.shown("Field", lambda f: f["ready"] and f["guidance"] == "pickup")
        self.assertGreater(received["time"], landed["time"])
        self.click("Pack")
        pack = self.shown("Pack")
        self.assertTrue(any("potion" in row[0].lower() for row in pack["buttons"]), pack["buttons"])
        self.close_window()

    def test_sunken_wilds_goal_marks_the_exact_return_tile_and_inspection_is_free(self):
        from test_capture_process import png_rgb

        self.server(scenario="sunken-wilds", seed=7, character=1)
        witness, initial = self.client(observe=True, actor=1)

        def at_goal(snapshot):
            observation = snapshot["state"]["observation"]
            key = observation["combat"]["goal"]["cell"]
            goal, = (c for c in observation["visible_cells"] if c["key"] == key)
            return goal["position"] == observation["position"]

        self.assertTrue(at_goal(initial))
        self.open_game("--connect", self.address, "--actor", "1", "--touch-controls",
                       "--size", "1120x700")
        field = self.shown("Field", lambda f: f["ready"] and f["control"])
        for _ in range(2):
            self.press("Right")
            field = self.shown("Field", lambda f, then=field["time"]: f["ready"] and f["time"] > then)
        self.assertFalse(at_goal(self.request(witness, {"type": "snapshot"})))
        # The star must be on the camp square two steps west, independent
        # of the adventurer's ring, and inside the map above its legend.
        for page in ("Field", "Map"):
            if page == "Map":
                self.click("Map")
                self.shown("Map")
            before = set(self.probe.glob("frame-*.png"))
            self.picture(page)
            shot, = set(self.probe.glob("frame-*.png")) - before
            width, height, rgb = png_rgb(shot.read_bytes())
            px, py, stride = self.scene["hero"]
            tile = round(stride * width / self.scene["window"][0])
            x = round(px * width / self.scene["window"][0]) - 2 * tile
            y = round(py * height / self.scene["window"][1])
            radius = tile // 2
            violet = bytes.fromhex("e6a6ff")
            stars = sum(rgb[3 * (width * j + x - radius):3 * (width * j + x + radius)].count(violet)
                        for j in range(y - radius, y + radius))
            self.assertGreater(stars, 3, page)
        self.click("Journal")
        self.shown("Journal")
        self.picture("Journal")
        self.pick_from_menu("Goal location")
        preview = self.shown("Inspect")
        self.assertEqual(preview["time"], field["time"])
        self.assertFalse(at_goal(self.request(witness, {"type": "snapshot"})))
        self.pick_from_menu("Go here")
        self.shown("Field", lambda f: f["ready"] and f["time"] > field["time"])
        self.assertTrue(at_goal(self.request(witness, {"type": "snapshot"})))
        self.close_window()

    def test_native_sunken_wilds_mage_starts_and_resumes_the_selected_character(self):
        import sqlite3
        import tomllib
        from contextlib import closing

        from checkpoint_payload import read_records

        # Both shipped presets use these choices. A change of package content
        # must not leave a stale name, skill or selection behind in the menu.
        choices = {}
        for path in (ROOT / "scenarios").glob("*/scenario.toml"):
            package = tomllib.loads(path.read_text(encoding="utf-8"))
            roster = package.get("characters", [])
            if len(roster) > 1:
                choices[package["id"]] = [(row["id"], row["creature"]["name"],
                                            row["creature"]["starting_skills"]) for row in roster]
        expected = [(1, "Warrior", ["heavy_weaponry", "discipline"]),
                    (2, "Mage", ["spellcasting", "heavy_weaponry"])]
        self.assertEqual(choices, {"sunken-wilds": expected, "rogue-exploration": expected})

        self.open_game("--touch-controls", "--size", "1070x640")
        self.shown("Title")
        self.click("New adventure")
        self.shown("Scenarios")
        self.click("Sunken Wilds")
        self.shown("Seed")
        self.click("Mage")
        self.shown("Seed", lambda s: s["role"] == "Mage")
        self.click("7")
        self.shown("Seed", lambda s: s["seed"] == "7" and s["role"] == "Mage")
        self.picture("Seed")
        self.click("Begin adventure")
        first = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.press("space")
        last = self.shown("Field", lambda f: f["ready"] and f["time"] > first["time"])
        self.close_window()
        save, = self.directory.glob("saves/*/game.db")
        meta = json.loads(save.with_name("launch.json").read_text(encoding="utf-8"))
        self.assertEqual((meta["scenario"], meta["character"], meta["seed"]), ("sunken-wilds", 2, 7))

        self.open_game()
        self.shown("Title")
        self.click("Continue")
        rejoined = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertEqual(rejoined["time"], last["time"])
        self.press("space")
        self.shown("Field", lambda f: f["ready"] and f["time"] > last["time"])
        self.close_window()
        with closing(sqlite3.connect(save)) as db:
            actions = [r["entry"] for r in read_records(db)
                       if r["entry"]["content"]["type"] == "intention_admitted"]
        self.assertEqual([(int(a["actor"]), a["content"]["action"]["type"]) for a in actions],
                         [(2, "wait"), (2, "wait")])

    def test_rapid_keyboard_edits_keep_all_seed_digits_between_redraws(self):
        self.open_game("--size", "1060x640")
        self.shown("Title")
        self.click("New adventure")
        self.shown("Scenarios")
        self.click("Rogue")
        self.shown("Seed")
        for key in "23232323":
            self.press(key)
        self.press("BackSpace")
        self.press("2")
        self.picture("Seed")
        self.assertEqual(self.scene["seed"], "23232322")
        self.close_window()

    def test_high_dpi_start_keeps_title_controls_in_the_work_area(self):
        # A large logical size on a scaled laptop can place the bottom
        # buttons below the taskbar. Check the physical surface before use.
        self.open_game("--size", "1600x1050")
        self.shown("Title")
        if os.name == "nt":
            user = ctypes.WinDLL("user32", use_last_error=True)
            handle = self._native_window(self.window_client)
            work = wintypes.RECT()
            self.assertTrue(user.SystemParametersInfoW(0x0030, 0, ctypes.byref(work), 0))
            origin = wintypes.POINT()
            user.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
            self.assertTrue(user.ClientToScreen(handle, ctypes.byref(origin)))
            width, height = self.scene["window"]
            self.assertGreaterEqual(origin.x, work.left)
            self.assertGreaterEqual(origin.y, work.top)
            self.assertLessEqual(origin.x + width, work.right)
            self.assertLessEqual(origin.y + height, work.bottom)
        self.click("New adventure")
        self.shown("Scenarios")
        self.close_window()

    def test_native_bestiary_browses_the_local_cast_and_keeps_continue(self):
        from test_capture_process import png_rgb

        self.open_game("--scenario", "two-room", "--seed", "17", "--touch-controls",
                       "--size", "960x580")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.click("Menu")
        self.shown("Pause")
        self.click("Save and return to title")
        title = self.shown("Title")
        self.assertEqual(title["buttons"][0][0], "Continue")
        self.assertNotIn("Dragon", [b[0] for b in title["buttons"]])
        saves = set(self.directory.glob("saves/*/game.db"))
        self.assertEqual(len(saves), 1)

        def preview(name, pose, phase=None):
            shown = self.shown("Bestiary", lambda f: f["preview"][:2] == [name, pose]
                               and (phase is None or f["preview"][2] != phase))
            self.assertEqual(shown["pages"], 8)
            self.assertIsNone(shown["time"])
            self.assertIsNone(shown["hero"])
            return shown

        self.click("Bestiary")
        preview("Delver", "Idle")
        self.picture("Bestiary")
        image, = self.probe.glob("frame-*.png")
        _, _, rgb = png_rgb(image.read_bytes())
        # The enlarged delver uses the same dark outline as the field sprite.
        self.assertGreater(rgb.count(bytes((0x11, 0x13, 0x27))), 1800)
        self.click("Walk")
        walking = preview("Delver", "Walk")
        preview("Delver", "Walk", walking["preview"][2])
        self.press("Right")
        preview("Human", "Walk")
        self.press("space")
        attack = preview("Human", "Attack")
        preview("Human", "Attack", attack["preview"][2])
        for page, name in enumerate(("Red mage", "Goblin", "Skeleton", "Bird", "Griffin",
                                     "Beetle", "Horned reaper"), 1):
            if page % 2:
                self.click("Next")
            else:
                self.press("PageDown")
            self.assertEqual(preview(name, "Attack")["index"], page)
            if page == 5:
                self.click("Dragon")
                preview("Dragon", "Attack")
                self.picture("Bestiary")
        self.click("Unknown figure")
        preview("Unknown figure", "Attack")
        self.picture("Bestiary")
        self.press("PageUp")
        preview("Beetle", "Attack")
        self.click("Back")
        back = self.shown("Title")
        self.assertEqual(back["buttons"], title["buttons"])
        self.assertEqual(set(self.directory.glob("saves/*/game.db")), saves)
        self.press("Return")
        resumed = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertEqual((resumed["time"], resumed["pack"]), (start["time"], start["pack"]))
        self.close_window()

    def test_native_illustrated_help_from_title_and_field_spends_no_turn(self):
        from test_capture_process import png_rgb

        self.open_game("--touch-controls", "--size", "960x580")
        self.shown("Title")
        self.click("How to play")
        for index in range(5):
            if index:
                self.click("Next")
            guide = self.shown("Help", lambda f, page=index: f["index"] == page)
            self.assertEqual((guide["pages"], guide["touch"]), (5, True))
            labels = {b[0] for b in guide["buttons"]}
            self.assertEqual("Previous" in labels, index > 0)
            self.assertEqual("Next" in labels, index < 4)
            before = set(self.probe.glob("frame-*.png"))
            self.picture("Help")
            image, = set(self.probe.glob("frame-*.png")) - before
            if index == 1:
                # The map lesson includes the actual four-point goal marker.
                w, h, rgb = png_rgb(image.read_bytes())
                self.assertEqual(guide["size"], [w, h])
                self.assertGreaterEqual(w, 960)
                self.assertGreaterEqual(h, 580)
                self.assertGreater(rgb.count(bytes((0xe6, 0xa6, 0xff))), 80)
        self.click("Previous")
        self.shown("Help", lambda f: f["index"] == 3)
        self.click("Back")
        self.shown("Title")
        self.click("New adventure")
        self.shown("Scenarios")
        self.click("Rogue")
        self.shown("Seed")
        self.click("7")
        self.shown("Seed", lambda f: f["seed"] == "7")
        self.click("Begin adventure")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.press("F1")
        book = self.shown("Help")
        self.assertEqual((book["index"], book["pages"]), (0, 5))
        self.press("PageDown")
        self.shown("Help", lambda f: f["index"] == 1)
        width, height = book["window"]
        self.click_at(width // 2, height // 2)
        self.picture("Help")
        self.assertEqual(self.scene["index"], 1)
        self.press("PageUp")
        self.shown("Help", lambda f: f["index"] == 0)
        self.press("Escape")
        self.shown("Pause")
        self.click("Keep playing")
        back = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertEqual((back["time"], back["pack"]), (start["time"], start["pack"]))
        self.close_window()

    def test_small_tablet_shows_the_tutorial_landing_and_objective(self):
        from test_capture_process import png_rgb

        self.open_game("--touch-controls", "--size", "960x580")
        self.shown("Title")
        self.click("New adventure")
        choices = self.shown("Scenarios")
        self.assertIn("Rogue Tutorial", [b[0] for b in choices["buttons"]])
        self.click("Rogue")
        self.shown("Seed")
        self.click("7")
        self.shown("Seed", lambda f: f["seed"] == "7")
        self.click("Begin adventure")
        field = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertIn("guidance", field)
        self.assertIn("Ascend", [b[0] for b in field["buttons"]])
        self.picture("Field")
        shot, = self.probe.glob("frame-*.png")
        w, h, rgb = png_rgb(shot.read_bytes())
        # The hero covers the stair itself. Its upward badge stays visible
        # in the upper-left corner of the logical 64-pixel landing.
        sea = 0
        badge = {(0x69, 0xe0, 0xcf), (0x4c, 0xa2, 0x99)}  # lit or dim
        for y in range(h // 2 - 32, h // 2 - 8):
            for x in range(w // 2 - 32, w // 2 - 8):
                i = 3 * (w * y + x)
                sea += tuple(rgb[i:i + 3]) in badge
        self.assertGreaterEqual(sea, 24)
        # A mouse parked on the board intentionally previews that tile.
        # Keep it off the board while checking the unprompted objective.
        wait = next(b[1:] for b in self.scene["buttons"] if b[0] == "Wait")
        with self.pointer_at(*wait):
            self.click("Wait")
            waited = self.shown("Field", lambda f: f["ready"] and f["time"] > field["time"])
            self.assertEqual(waited["guidance"], "recent")
            idle = self.shown("Field", lambda f: f["guidance"] == "goal")
            self.assertEqual(idle["time"], waited["time"])
        self.close_window()

    def test_native_title_touch_layout_and_menagerie(self):
        self.open_game("--touch-controls", "--size", "1120x700")
        self.shown("Title")
        self.picture("Title")
        self.click("New adventure")
        self.shown("Scenarios")
        self.picture("Scenarios")
        self.click("Peaceful Menagerie")
        self.shown("Seed")
        self.click("7")
        self.shown("Seed", lambda f: f["seed"] == "7")
        self.click("Begin adventure")
        first = self.shown("Field", lambda f: f["ready"])
        self.assertEqual(first["actors"], 27)  # The hero and all 26 residents.
        self.click("Zoom out")
        self.shown("Field", lambda f: f["zoom"] == -1)
        self.picture("Field")
        self.click("Map")
        self.shown("Map")
        self.picture("Map")
        self.click("Journal")
        self.shown("Journal")
        self.picture("Journal")
        self.press("Escape")
        self.shown("Field")
        self.press("m")
        self.shown("Map")
        self.press("Right")
        self.press("Return")
        preview = self.shown("Inspect")
        self.assertEqual(preview["time"], first["time"])
        self.assertIn("Go here", [b[0] for b in preview["buttons"]])
        self.press("Escape")
        self.shown("Field")
        self.click("Look")
        aiming = self.shown("Field", lambda f: f["aiming"])
        center = next(b for b in aiming["buttons"] if b[0] == "Self")
        self.click_at(*center[1:], button=3)
        self.picture("Field")
        self.assertTrue(self.scene["aiming"])
        self.click_at(*aiming["hero"][:2])
        self.shown("Inspect")
        self.assertEqual(self.scene["time"], first["time"])
        self.close_window()

    def test_mixed_biomes_rogue_and_wilds_present_and_accept_intentions(self):
        for scenario in ("understone-passage", "rogue", "sunken-wilds"):
            with self.subTest(scenario=scenario):
                self.open_game("--scenario", scenario, "--seed", "7")
                before = self.shown("Field", lambda f: f["ready"])
                self.assertGreater(before["cells"], 3)
                self.picture("Field")
                self.press("c")
                self.shown("Hero")
                self.press("Escape")
                self.shown("Field")
                self.press("space")
                self.shown("Field", lambda f: f["ready"] and f["time"] > before["time"])
                self.close_window()

    def test_rogue_map_go_here_leaves_the_potion_on_the_floor(self):
        import sqlite3
        from contextlib import closing

        from checkpoint_payload import read_records

        self.open_game("--scenario", "rogue", "--seed", "7", "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.click("Map")
        atlas = self.shown("Map")
        x, y, tile = atlas["hero"]
        self.click_at(x + 3 * tile, y + tile)
        preview = self.shown("Inspect")
        self.assertEqual(preview["time"], start["time"])
        labels = [button[0] for button in preview["buttons"]]
        self.assertTrue(any(s.startswith("Fetch ") and "potion" in s.lower() for s in labels), labels)
        self.pick_from_menu("Go here")
        self.shown("Field", lambda f: f["pose"] == "walk")
        arrived = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
        self.assertEqual(arrived["pack"], start["pack"])
        self.assertIn("Pick up", [b[0] for b in arrived["buttons"]])
        self.close_window()
        save, = self.directory.glob("saves/*/game.db")
        with closing(sqlite3.connect(save)) as db:
            records = [row["entry"] for row in read_records(db)]
        actions = [row["content"] for row in records if str(row.get("actor")) == "1"]
        self.assertGreaterEqual(sum(c["type"] == "travel_intention_admitted" for c in actions), 3)
        self.assertFalse(any(c["type"] in ("intention_admitted", "automatic_pickup_admitted")
                             and c["action"]["type"] == "take" for c in actions))

    def test_rogue_tapping_the_visible_potion_walks_takes_and_saves_it(self):
        import sqlite3
        from contextlib import closing

        from checkpoint_payload import read_records

        self.open_game("--scenario", "rogue", "--seed", "7", "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        x, y, tile = start["hero"]
        self.click_at(x + 3 * tile, y + tile)
        self.shown("Field", lambda f: f["pose"] == "walk")
        self.shown("Field", lambda f: f["pose"] == "reach")
        received = self.shown("Field", lambda f: f["ready"] and f["pack"] > start["pack"])
        self.assertEqual(received["pack"], start["pack"] + 1)
        self.assertGreater(received["time"], start["time"])
        self.click("Pack")
        pack = self.shown("Pack")
        self.assertTrue(any("potion" in row[0].lower() for row in pack["buttons"]), pack["buttons"])
        self.close_window()
        self.check_pose_frames("walk")
        self.check_pose_frames("reach")
        save, = self.directory.glob("saves/*/game.db")
        with closing(sqlite3.connect(save)) as db:
            records = [row["entry"] for row in read_records(db)]
        actions = [row["content"] for row in records if str(row.get("actor")) == "1"]
        self.assertGreaterEqual(sum(c["type"] == "travel_intention_admitted" for c in actions), 3)
        pickups = [c["action"]["type"] for c in actions
                   if c["type"] in ("intention_admitted", "automatic_pickup_admitted")]
        self.assertEqual(pickups, ["take"])
        self.open_game("--touch-controls")
        self.shown("Title")
        self.click("Continue")
        restored = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertEqual((restored["pack"], restored["time"]), (received["pack"], received["time"]))
        self.close_window()

    def test_rogue_full_map_marks_the_visible_potion_after_zoom(self):
        from test_capture_process import png_rgb

        self.open_game("--scenario", "rogue", "--seed", "7", "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.click("Map")
        self.shown("Map")
        for _ in range(2):
            before = self.scene["hero"][2]
            self.click("Zoom in")
            self.shown("Map", lambda f, old=before: f["hero"][2] > old)
        self.picture("Map")
        self.assertEqual(self.scene["time"], start["time"])
        shot, = self.probe.glob("frame-*.png")
        w, h, rgb = png_rgb(shot.read_bytes())
        # The native pointer coordinates include Windows display scaling.
        pw, ph = self.scene["window"]
        x, y, tile = self.scene["hero"]
        cx, cy = round((x + 3 * tile) * w / pw), round((y + tile) * h / ph)
        radius = round(tile * w / pw / 2)
        colors = []
        for row in range(cy - radius, cy + radius):
            for col in range(cx - radius, cx + radius):
                index = (row * w + col) * 3
                colors.append(tuple(rgb[index:index + 3]))
        self.assertGreater(colors.count((0x80, 0xda, 0xff)), 65)
        self.assertGreater(len(set(colors)), 6, "item art inside the outline")
        self.click_at(x + 3 * tile, y + tile)
        preview = self.shown("Inspect")
        self.assertTrue(any("potion" in b[0].lower() for b in preview["buttons"]))
        self.assertEqual(preview["time"], start["time"])
        self.close_window()

    def test_rogue_sewer_outfall_renders_mixed_tiles(self):
        from test_capture_process import png_rgb

        self.server(scenario="rogue", seed=100)
        _, ready = self.client(SPECTATOR_TOKEN, observe=True, actor=1)
        view = ready["state"]["observation"]
        styles = view["cell_styles"]
        cells = view["visible_cells"]
        foot = view["position"]

        def position(c):
            p = c["position"]
            return p["x"], p["y"], p["z"]

        def outfall(index):
            if index is None:
                return None
            style = styles[index]
            mix = style.get("mix") or {}
            if (style.get("surface") == "stone.sewer_brick" and
                    mix.get("secondary_surface") == "stone.waterworn"):
                self.assertEqual(mix["style"], "layered")
                return mix["weight"]
            return None

        # Existing authoritative first-floor witness in the 3D process suite.
        disclosed = {outfall(c.get("style")) for c in cells}
        self.assertTrue({18, 38, 85} <= disclosed, disclosed)
        self.open_game("--connect", self.address, "--actor", "1", "--size", "1140x680")
        first = self.shown("Field", lambda f: f["ready"] and f["control"])
        for zoom in (-1, -2):
            self.click("Zoom out")
            self.shown("Field", lambda f, z=zoom: f["zoom"] == z)
        self.picture("Field")
        self.assertEqual(first["time"], self.scene["time"])
        shot, = self.probe.glob("frame-*.png")
        w, h, rgb = png_rgb(shot.read_bytes())
        # The PNG is the logical canvas. Button/hero coordinates are physical
        # screen pixels and may differ on high-DPI screens.
        self.assertEqual(self.scene["size"], [w, h])
        self.assertLess(h, 760)
        self.assertFalse(self.scene["touch"])
        self.assertAlmostEqual(self.scene["hero"][2] * w / self.scene["window"][0], 32, delta=1)
        solid = {position(c): c for c in cells if c["wall"]}
        occupied = {position(c)[:2] for c in view["visible_actors"] + view["ground_items"]}
        occupied.add((foot["x"], foot["y"]))
        samples = []
        for cell in cells:
            x, y, z = position(cell)
            if (z != foot["z"] or cell["wall"] or not cell["lit"] or (x, y) in occupied
                    or any(cell.get(k) for k in ("door", "stairs_up", "stairs_down", "trap"))):
                continue
            # Look at the lit supporting face where present. Otherwise the open
            # cell carries the area's material. Never count a ceiling or memory.
            source = solid.get((x, y, z - 1), cell)
            if not source["lit"]:
                continue
            index = source.get("style")
            if source.get("visible_faces", 0) & 32:
                for face in source.get("face_overrides", []):
                    if face["face"] == 5 and face.get("style") is not None:
                        index = face["style"]
            weight = outfall(index)
            if weight is None:
                continue
            px = w // 2 + (x - foot["x"]) * 32 - 16
            py = h // 2 + (y - foot["y"]) * 32 - 16
            if not (0 <= px <= w - 104 and 150 <= py <= h - 180):
                continue
            water = brick = 0
            for row in range(py, py + 32):
                for col in range(px, px + 32):
                    start = 3 * (w * row + col)
                    r, g, b = rgb[start:start + 3]
                    # Broad cool-water and mossy-brick hue ranges tolerate
                    # observer-keyed texture, grates, glints and cast shadows.
                    water += b >= g + 4 and b >= r + 20
                    brick += g >= b + 5 and g >= r + 4
            samples.append((weight, water, brick))
        # A flat tint, pure brick, pure water or a generic unlit tile cannot pass.
        self.assertTrue(any(weight in (38, 85) and wet > 64 and dry > 64
                            for weight, wet, dry in samples), samples)
        self.close_window()

    def pick_from_menu(self, label):
        """Reach off-screen items just as a tablet user would."""
        page = self.scene["page"]
        for _ in range(self.scene["pages"]):
            labels = [b[0] for b in self.scene["buttons"]]
            if label in labels:
                self.click(label)
                return
            if "Next" not in labels:
                break
            index = self.scene["index"]
            self.click("Next")
            self.shown(page, lambda f, previous=index: f["index"] == previous + 1)
        self.fail(f"{label!r} is missing from {page}")

    def test_magic_readings_are_view_only_and_map_separate_layers(self):
        import detection_process_package as detection
        from discovery_package import write_package

        data = detection.fixture(mapping=True)
        region = data["regions"][0]
        region["actors"] = []
        region["items"] = [item for item in region["items"] if item["archetype"] in
                           ("rogue.magic_detection", "rogue.magic_mapping", "rogue.wand_nothing")]
        self.assertEqual(len(region["items"]), 3)
        self.server(scenario=write_package(self, data, "sprite-sight"))
        relay = detection.ChartCaptureRelay(self.address)
        self.addCleanup(relay.close)
        self.open_game("--connect", relay.address, "--touch-controls", "--size", "1100x680")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertEqual(start["pack"], 2)
        for stack, verb, label, elapsed, marks in [
            (4, "Drink", "Magic detection", 100, 1),
            (2, "Read", "Mapping", 200, 1024),
        ]:
            self.click("Pack")
            self.shown("Pack")
            item, = [b[0] for b in self.scene["buttons"] if b[0].endswith(f"× {stack}")]
            self.click(item)
            self.shown("Item")
            self.pick_from_menu(verb)
            turn = start["time"] + elapsed
            self.shown("Field", lambda frame, t=turn: frame["ready"] and frame["time"] == t)
            self.click("Journal")
            self.shown("Journal")
            if label == "Magic detection":
                # Idle time is the input to this regression. The player reads
                # longer than the ten-second reply budget before asking for
                # the first chart. Only its actual signs prove it arrived.
                time.sleep(12)
            self.pick_from_menu(label)
            chart = self.shown("Chart", lambda f, n=marks: f["ready"] and f["signs"] == n)
            self.assertEqual(chart["time"], turn)
            self.picture("Chart")
            if marks == 1024:
                self.assertEqual(chart["pages"], 8)
                # All 128 wall faces in the sample use the same legend
                # symbol. Check the actual drawing of the second row.
                from test_capture_process import png_rgb
                png = max(self.probe.glob("frame-*.png"), key=lambda p: int(p.stem.split("-")[1]))
                w, _, rgb = png_rgb(png.read_bytes())
                def mark(row):
                    index = ((189 + row * 54) * w + w - 316) * 3
                    return rgb[index:index + 3]
                self.assertEqual(mark(0), bytes.fromhex("8596ad"))
                self.assertEqual(mark(1), bytes.fromhex("101c2b"))
                self.click("Next")
                self.shown("Chart", lambda f: f["index"] == 1)
                self.press("PageUp")
                self.shown("Chart", lambda f: f["index"] == 0)
            self.click("Journal")
            self.shown("Journal", lambda f: f["ready"])
            self.press("Escape")
            returned = self.shown("Field", lambda f: f["ready"])
            self.assertEqual(returned["time"], turn)
        with relay.chart_lock:
            self.assertFalse(relay.errors)
            self.assertGreaterEqual(len(relay.chart_replies), 4)
        self.close_window()

    def test_look_under_a_hostile_creature_reads_the_pile_and_preserves_melee(self):
        from discovery_package import fixture, observation, write_package

        data = fixture()
        region = data["regions"][0]
        region["traps"] = []
        region["actors"] = [{"archetype": "rogue.hobgoblin", "id": 3, "at": [2, 2, 0],
                             "turn_ticks": 1000000, "controller": "external"}]
        region["items"] = [
            {"id": 51, "at": [2, 2, 0], "archetype": "rogue.arrow", "quantity": 3},
            {"id": 52, "at": [2, 2, 0], "archetype": "rogue.healing", "quantity": 1}]
        self.server(scenario=write_package(self, data, "sprite-covered-loot"), seed=42)
        witness, before = self.client(observe=True)
        initial = observation(before)
        foe = next(a for a in initial["visible_actors"] if a["name"] == "hobgoblin")
        pile = [r["item"] for r in initial["ground_items"] if r["position"] == foe["position"]]
        self.assertEqual(len(pile), 2)
        potion = next(i for i in pile if i["quantity"] == "1")
        self.assertFalse(potion["identified"])
        self.assertNotIn("healing", potion["name"].lower())
        arrows = next(i for i in pile if i["quantity"] == "3")
        self.open_game("--connect", self.address, "--actor", "1", "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.click("Look")
        x, y, tile = self.shown("Field", lambda f: f["aiming"])["hero"]
        self.click_at(x + tile, y)
        looked = self.shown("Inspect")
        self.assertEqual(looked["buttons"][0][0], "Attack")
        for item, suffix in [(potion, ""), (arrows, "   × 3")]:
            name = item["name"]
            self.pick_from_menu(name[0].upper() + name[1:] + suffix)
            details = self.shown("Ground")
            self.assertEqual([b[0] for b in details["buttons"]], ["Back"])
            self.assertEqual(details["time"], start["time"])
            self.click("Back")
            self.shown("Inspect")
        self.press("Escape")
        self.shown("Field")
        after = observation(self.request(witness, {"type": "snapshot"}))
        for key in ("position", "tick", "inventory", "ground_items"):
            self.assertEqual(after[key], initial[key])

        def attacks(frame):
            return [e["content"]["event"] for e in frame.get("history", [])
                    if e["content"].get("event", {}).get("type") == "ability_started"]

        self.click_at(x + tile, y)
        struck = attacks(self.frame(witness, attacks))
        self.assertEqual(len(struck), 1)
        self.assertEqual(struck[0]["ability"]["id"], "basic_melee")
        self.assertEqual(struck[0]["target"], foe["id"])
        self.close_window()

    def test_launch_chooses_the_bat_above_a_snake_only_after_confirmation(self):
        import sqlite3
        from contextlib import closing
        from checkpoint_payload import read_records
        from discovery_package import fixture, observation, write_package

        data = fixture()
        data["manifest"]["characters"][0].update(
            known_identities=["item.weapon.shortbow", "item.weapon.arrow"],
            loadout=[{"archetype": "rogue.shortbow", "quantity": 1, "equipped_slot": 0},
                     {"archetype": "rogue.arrow", "quantity": 6}])
        region = data["regions"][0]
        region.pop("gravity")
        region.update(doors=[], traps=[], walls=[], actors=[
            {"archetype": "rogue.snake", "id": 3, "at": [3, 2, 0],
             "turn_ticks": 1000000, "controller": "external"},
            {"archetype": "rogue.bat", "id": 4, "at": [3, 2, 1],
             "turn_ticks": 1000000, "controller": "external"}])
        self.server(scenario=write_package(self, data, "sprite-aim-high"), seed=42)
        snake, _ = self.client(actor=3)
        bat, _ = self.client(actor=4)
        witness, before = self.client(observe=True)
        initial = observation(before)
        actors = {a["name"]: a["position"] for a in initial["visible_actors"]}
        self.assertEqual(actors["bat"], dict(actors["snake"], z=actors["snake"]["z"] + 1))
        self.open_game("--connect", self.address, "--actor", "1", "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.click("Skills")
        self.shown("Skills")
        self.pick_from_menu("Launch")
        self.shown("Projectiles", lambda f: f["ready"])
        self.pick_from_menu("Shortbow")
        self.shown("Projectiles", lambda f: any(b[0].startswith("Arrow") for b in f["buttons"]))
        self.click(next(b[0] for b in self.scene["buttons"] if b[0].startswith("Arrow")))
        aimed = self.shown("Field", lambda f: f["ready"] and f["aiming"])
        x, y, tile = aimed["hero"]
        self.click_at(x + tile * 2, y)

        def reacted(line):
            frame = json.loads(line).get("frame") if line.startswith("{") else None
            return frame and (frame["page"] != "Field" or not frame["aiming"] or not frame["ready"])

        response = self.window_client.until(reacted, seconds=30, include_transcript=False)
        picker = json.loads(response)["frame"]
        self.assertEqual(picker["page"], "AimHeight", "a crowded tap must not fire")
        self.assertEqual(picker["time"], start["time"])
        self.assertEqual({b[0] for b in picker["buttons"] if " · " in b[0]},
                         {"At your level · Snake", "1 tile above · Bat"})
        self.picture("AimHeight")
        self.press("Escape")
        self.shown("Field", lambda f: f["ready"] and f["aiming"])
        unchanged = observation(self.request(witness, {"type": "snapshot"}))
        for key in ("tick", "inventory", "position"):
            self.assertEqual(unchanged[key], initial[key])
        self.click_at(x + tile * 2, y)
        self.shown("AimHeight")
        self.click("1 tile above · Bat")
        # Both targets are controlled so the player sees the same pair on
        # every tap. Release their turns only once the chosen shot starts.
        winding_up = self.frame(witness, lambda f: f.get("state") is not None
                                and f["state"]["observation"]["combat"]["preparation_active"])
        self.assertEqual(int(observation(winding_up)["tick"]), start["time"])
        for other in (snake, bat):
            self.assertIsNone(self.request(other, {"type": "snapshot"})["error"])
            self.assertIsNone(self.command(other, {"type": "act", "action": {"type": "wait"}})["error"])
        self.shown("Field", lambda f: f["ready"] and not f["aiming"] and f["time"] > start["time"])
        after = observation(self.request(witness, {"type": "snapshot"}))
        arrows = next(i for i in after["inventory"] if i.get("identity") == "item.weapon.arrow")
        self.assertEqual(int(arrows["quantity"]), 5)
        self.close_window()
        self.flush_save()
        with closing(sqlite3.connect(self.save)) as db:
            shot, = [e["entry"]["content"]["action"] for e in read_records(db)
                     if e["entry"]["content"]["type"] == "intention_admitted"
                     and int(e["entry"]["actor"]) == 1]
        aim = shot["invocation"]["aim"]
        self.assertEqual((aim["kind"], aim["offset"]), ("cell_projectile", [2, 0, 1]))

    def test_hover_reads_ground_and_items_and_right_click_costs_no_turn(self):
        from test_capture_process import png_rgb

        self.server(scenario="two-room", seed=42)
        witness, first = self.client(observe=True)
        before = first["state"]["observation"]
        tablet, = [row for row in before["ground_items"] if row["item"]["name"] == "stone tablet"]
        self.open_game("--connect", self.address, "--size", "1120x700")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        x, y, size = start["hero"]
        target = x + size * tablet["position"]["x"]
        for px, kind in ((x + size, "terrain"), (target, "item")):
            with self.pointer_at(px, y):
                time.sleep(0.4)
                self.picture("Field")
                self.assertEqual(self.scene["time"], start["time"])
                peek = self.scene.get("glance")
                self.assertIsNotNone(peek, "hovering should show the inspection card")
                style, left, top, width, height = peek
                self.assertEqual(style, kind)
                # A detailed icon and two lines of text must actually reach
                # the presented image. A probe flag alone is insufficient.
                picture = max(self.probe.glob("frame-*.png"), key=lambda p: p.stat().st_mtime_ns)
                w, h, rgb = png_rgb(picture.read_bytes())
                self.assertTrue(0 <= left < left + width <= w)
                self.assertTrue(0 <= top < top + height <= h)
                def colours(x0, x1, y0, y1):
                    return {rgb[i:i+3] for yy in range(top+y0, top+y1)
                            for i in range(3*(yy*w+left+x0), 3*(yy*w+left+x1), 3)}
                self.assertGreater(len(colours(6, 58, 6, height-6)), 6)
                self.assertGreater(len(colours(64, width-6, 5, height//2)), 20)
                self.assertGreater(len(colours(64, width-6, height//2, height-5)), 20)
        self.click_at(target, y, button=3)
        self.shown("Inspect", lambda f: any(b[0] == "Go here" for b in f["buttons"]))
        self.press("Escape")
        self.shown("Field", lambda f: f["ready"])
        after = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        for key in ("tick", "position", "inventory", "ground_items"):
            self.assertEqual(before[key], after[key])
        self.close_window()

    def test_an_identified_empty_wand_does_not_offer_to_spend_a_turn(self):
        from discovery_package import fixture, observation, write_package

        data = fixture()
        name = "rogue.wand_nothing"
        wand = data["manifest"]["archetypes"][name]
        wand["device"]["initial_charges"] = {"minimum": 1, "maximum": 1}
        data["manifest"]["characters"][0].update(
            loadout=[{"archetype": name, "quantity": 1}],
            known_identities=[wand["identity"]])
        self.server(scenario=write_package(self, data, "sprite-empty-wand"), seed=42)
        witness, first = self.client(observe=True)
        def balance(frame):
            inventory = observation(frame)["interactions"]["inventory"]
            self.assertEqual(len(inventory), 1)
            self.assertTrue(inventory[0]["zappable"])
            return inventory[0]["charges"]

        self.assertEqual(balance(first), 1)
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])

        def inspect():
            self.click("Pack")
            self.shown("Pack")
            item, = [b[0] for b in self.scene["buttons"] if "of nothing" in b[0].lower()]
            self.click(item)
            self.shown("Item")

        inspect()
        self.pick_from_menu("Zap")
        next_frame = self.shown("Field", lambda f: f["ready"])
        if next_frame["aiming"]:
            self.press("Right")
        self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
        self.assertEqual(balance(self.request(witness, {"type": "snapshot"})), 0)
        inspect()
        self.picture("Item")
        for _ in range(self.scene["pages"]):
            labels = [b[0] for b in self.scene["buttons"]]
            self.assertNotIn("Zap", labels)
            if "Next" not in labels:
                break
            index = self.scene["index"]
            self.click("Next")
            self.shown("Item", lambda f, i=index: f["index"] == i + 1)
        self.close_window()

    def test_inspect_the_disclosed_ground_under_a_bat(self):
        from discovery_package import fixture, observation, write_package

        data = fixture(dc=0)
        region = data["regions"][0]
        # Static geometry keeps the real one-cell bat one layer above the trap
        # until the player chooses to study the floor. No flight timing involved.
        region.pop("gravity")
        region["actors"] = [{"archetype": "rogue.bat", "id": 3, "at": [2, 2, 1],
                            "turn_ticks": 1000000, "controller": "external"}]
        self.server(scenario=write_package(self, data, "sprite-bat-over-trap"), seed=42)
        witness, before = self.client(observe=True)
        initial = observation(before)
        bat = next(a for a in initial["visible_actors"] if a.get("asset") == "creature.rogue.bat")
        trap = next(c for c in initial["visible_cells"] if c.get("trap"))
        ground = trap["position"]
        self.assertEqual(bat["position"], dict(ground, z=ground["z"] + 1))
        self.assertTrue(trap["trap"]["reachable"])
        self.assertIsNone(trap["trap"]["family"])

        self.open_game("--connect", self.address, "--actor", "1", "--size", "1160x760")
        field = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.click("Look")
        x, y, tile = self.shown("Field", lambda f: f["aiming"])["hero"]
        self.click_at(x + tile, y)
        self.shown("Inspect")
        self.pick_from_menu("Ground below")
        self.shown("Inspect", lambda f: any(b[0] == "Study trap" for b in f["buttons"]))
        self.pick_from_menu("Study trap")
        final = self.shown("Field", lambda f: f["ready"])
        self.assertEqual(field["time"], final["time"])
        after = observation(self.request(witness, {"type": "snapshot"}))
        self.assertEqual(after["position"], initial["position"])
        cell = next(c for c in after["visible_cells"] if c["position"] == ground)
        self.assertEqual(cell["trap"]["family"], "rust")
        self.close_window()

    def test_the_altar_reveals_a_read_only_echo_then_a_deliberate_return(self):
        from test_capture_process import png_rgb

        self.server(scenario="planes", seed=7)
        witness, initial = self.client(observe=True)
        home = initial["state"]["observation"]["plane"]["plane"]
        self.open_game("--connect", self.address, "--actor", "1", "--touch-controls",
                       "--size", "1120x700")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.press("Right")
        altar = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
        self.click("Wait")
        away = self.shown("Field", lambda f: f["ready"] and f["time"] > altar["time"])
        observed = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        plane = observed["plane"]
        self.assertNotEqual(plane["plane"]["key"], home["key"])
        self.assertEqual(plane["echoes"][0]["plane"]["key"], home["key"])
        self.assertTrue(any(cell["wall"] for cell in plane["echoes"][0]["cells"]))
        self.picture("Field")
        shot, = self.probe.glob("frame-*.png")
        w, h, rgb = png_rgb(shot.read_bytes())
        # The projected masonry has a broken blue highlight. Compare only
        # the play area so a legend or title alone cannot satisfy this.
        trace = (0x73, 0x9e, 0xb5)
        count = sum(tuple(rgb[i:i + 3]) == trace for y in range(h // 3, 2 * h // 3)
                    for i in range(3 * (y * w + w // 4), 3 * (y * w + 3 * w // 4), 3))
        self.assertGreater(count, 2)
        self.click("Journal")
        self.shown("Journal")
        self.pick_from_menu("Plane sight")
        notes = self.shown("PlaneSight")
        self.assertEqual(notes["time"], away["time"])
        self.assertNotIn("Try to return home", [b[0] for b in notes["buttons"]])
        self.picture("PlaneSight")
        self.press("Escape")
        self.shown("Journal")
        self.press("Escape")
        self.shown("Field")
        self.click("Actions")
        self.shown("Actions")
        self.pick_from_menu("Plane travel")
        travel = self.shown("PlaneTravel")
        self.assertEqual(travel["time"], away["time"])
        self.pick_from_menu("Try to return home")
        self.shown("Field", lambda f: f["ready"] and f["time"] > away["time"])
        restored = self.request(witness, {"type": "snapshot"})["state"]["observation"]["plane"]
        self.assertEqual(restored["plane"]["key"], home["key"])
        self.assertFalse(restored.get("echoes"))
        self.close_window()

    def test_a_map_press_survives_the_late_discovery_of_known_stairs(self):
        self.map_refresh_with_a_press(on_chart=False)

    def test_a_held_map_tile_still_inspects_that_tile_after_background_loading(self):
        self.map_refresh_with_a_press(on_chart=True)

    def map_refresh_with_a_press(self, *, on_chart):
        from threading import Event

        from stream_relay import StreamRelay

        self.folded_hall(local=False)
        held = Event()

        def hold_map(message):
            if message.get("type") == "map_page" and not held.is_set():
                relay.gate.clear()
                held.set()
                relay.gate.wait()

        relay = StreamRelay(self.address, on_server_message=hold_map)
        self.addCleanup(relay.close)
        self.open_game("--connect", relay.address, "--touch-controls", "--size", "1120x700",
                       trace_path=True)
        try:
            start = self.shown("Field", lambda f: f["control"] and f["ready"])
            self.assertTrue(held.wait(15))
            self.assertIsNone(start["trail"]["stair"])
            if on_chart:
                self.click("Map")
                atlas = self.shown("Map")
                self.click("Zoom in")
                zoomed = self.shown("Map", lambda f: f["hero"][2] > atlas["hero"][2])
                # Zoom keeps the hero fixed despite a change of map bounds.
                xy = zoomed["hero"][:2]
            else:
                xy = next(b[1:] for b in start["buttons"] if b[0] == "Map")
            with self.pointer_at(*xy) as user:
                if os.name == "nt":
                    user.mouse_event(2, 0, 0, 0, 0)
                else:
                    subprocess.run(["xdotool", "mousedown", "1"], check=True, timeout=10)
                try:
                    # Confirm an actual presentation with the mouse held
                    # before letting the new terrain reach the window.
                    time.sleep(0.06)
                    page = "Map" if on_chart else "Field"
                    self.picture(page)
                    self.assertNotIn("Known stairs", [b[0] for b in self.scene["buttons"]])
                    relay.gate.set()
                    if on_chart:
                        refreshed = self.shown("Map", lambda f: any(
                            b[0] == "Known stairs" for b in f["buttons"]))
                        self.assertEqual(refreshed["hero"][:2], xy)
                    else:
                        refreshed = self.shown("Field", lambda f: f["trail"]["stair"])
                    self.assertEqual(start["time"], refreshed["time"])
                finally:
                    if os.name == "nt":
                        user.mouse_event(4, 0, 0, 0, 0)
                    else:
                        subprocess.run(["xdotool", "mouseup", "1"], check=True, timeout=10)
        finally:
            relay.gate.set()
        result = self.shown("Inspect" if on_chart else "Map")
        self.assertEqual(result["time"], start["time"])
        if not on_chart:
            self.assertIn("Known stairs", [b[0] for b in result["buttons"]])
        self.close_window()

    def test_explored_map_inspects_then_climbs_the_tutorial_stairs(self):
        self.server(scenario="rogue-tutorial", seed=42)
        witness, initial = self.client(observe=True)
        home = initial["state"]["observation"]["level_name"]
        self.open_game("--connect", self.address, "--actor", "1", "--touch-controls",
                       "--size", "1120x700")
        field = self.shown("Field", lambda f: f["ready"] and f["control"])
        for stairs, verb, level in (("Stairs up", "Ascend", "Surface"),
                                    ("Stairs down", "Descend", home)):
            self.click("Map")
            atlas = self.shown("Map")
            self.click("Zoom in")
            self.shown("Map", lambda f: f["hero"][2] > atlas["hero"][2])
            self.click("Fit map")
            self.shown("Map", lambda f: f["hero"] == atlas["hero"])
            self.click("Known stairs")
            self.shown("Stairs")
            self.pick_from_menu(stairs)
            preview = self.shown("Inspect")
            self.assertEqual(preview["time"], field["time"])
            self.pick_from_menu(verb)
            old = field
            field = self.shown("Field", lambda f: f["ready"] and f["time"] > old["time"])
            self.assertEqual(field["zoom"], old["zoom"])
            current = self.request(witness, {"type": "snapshot"})
            self.assertEqual(current["state"]["observation"]["level_name"], level)
        self.close_window()

    def test_bear_trap_struggle_releases_in_place_then_a_real_step_walks(self):
        self.check_bear_trap_struggle(escape_dc=0, escapes=True)

    def test_bear_trap_struggle_that_fails_reports_the_hold_and_spends_one_turn(self):
        self.check_bear_trap_struggle(escape_dc=100, escapes=False)

    def check_bear_trap_struggle(self, *, escape_dc, escapes):
        from discovery_package import fixture, observation, write_package

        data = fixture()
        data["regions"][0]["traps"] = [{
            "id": 1, "at": [2, 2, 0], "dc": 100, "avoidance_dc": 100,
            "kind": {"kind": "bear_trap_escape", "condition": "rogue.bear_trap", "escape_dc": escape_dc},
        }]
        self.server(scenario=write_package(self, data, "sprite-bear-trap"), seed=42)
        witness, _ = self.client(SPECTATOR_TOKEN, observe=True)
        self.open_game("--connect", self.address, "--touch-controls")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])

        def status():
            view = observation(self.request(witness, {"type": "snapshot"}))
            key = next(c["key"] for c in view["visible_cells"] if c["position"] == view["position"])
            caught = any(c["condition"]["id"] == "rogue.bear_trap" and c["phase"] == "active"
                         for c in view["combat"]["own_stats"]["conditions"])
            return key, caught

        origin, active = status()
        self.assertFalse(active)
        self.press("Right")
        trapped = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
        where, active = status()
        self.assertTrue(active)
        self.assertNotEqual(origin, where)
        self.click("Actions")
        self.shown("Actions")
        self.pick_from_menu("Struggle free")
        result = self.shown("Field", lambda f: f["ready"] and f["time"] > trapped["time"])
        self.assertEqual(result["time"] - trapped["time"], 100)
        self.assertEqual(status(), (where, not escapes))
        expected = ("You break free of the bear trap." if escapes else
                    "You struggle, but the bear trap still holds you.")
        self.assertEqual(result["notice"], expected)
        # A direction is another attempt while caught, and an actual step after release.
        self.press("Left")
        after = self.shown("Field", lambda f: f["ready"] and f["time"] > result["time"])
        self.assertEqual(status(), (origin, False) if escapes else (where, True))
        self.assertEqual(after["notice"], None if escapes else expected)
        self.close_window()

    def test_an_indifferent_creature_requires_a_deliberate_attack(self):
        witness, initial = self.wilds_camp("emu")
        emu = next(a for a in initial["visible_actors"] if a["name"] == "emu")
        relation = next(a for a in initial["combat"]["actors"] if a["actor"] == emu["id"])
        self.assertFalse(relation["hostile"])
        self.open_game("--connect", self.address, "--touch-controls")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        x, y, step = start["hero"]
        self.click_at(x + step, y)
        looked = self.shown("Inspect")
        self.assertEqual(looked["time"], start["time"])
        self.pick_from_menu("Attack emu…")
        warning = self.shown("Challenge")
        self.assertEqual(warning["time"], start["time"])
        self.press("Return")
        self.shown("Inspect")
        self.pick_from_menu("Attack emu…")
        self.shown("Challenge")
        self.pick_from_menu("Attack emu")

        def attacks(frame):
            return [e["content"]["event"] for e in frame.get("history", [])
                    if e["content"].get("event", {}).get("type") == "ability_started"]

        struck = attacks(self.frame(witness, attacks))
        self.assertEqual(len(struck), 1)
        self.assertEqual(struck[0]["ability"]["id"], "basic_melee")
        self.assertEqual(struck[0]["target"], emu["id"])
        self.close_window()

    def test_study_a_discovered_trap_under_an_item_without_stepping_on_it(self):
        from discovery_package import fixture, observation, write_package

        data = fixture(dc=0)
        data["regions"][0]["items"] = [
            {"id": 51, "at": [2, 2, 0], "archetype": "rogue.poison", "quantity": 1}]
        self.server(scenario=write_package(self, data, "sprite-covered-trap"), seed=42)
        witness, before = self.client(observe=True)

        def hazard(frame):
            return next(c for c in observation(frame)["visible_cells"] if c.get("trap"))

        cell = hazard(before)
        self.assertIsNone(cell["trap"]["family"])
        self.assertTrue(cell["trap"]["reachable"])
        item, = observation(before)["ground_items"]
        self.assertEqual(item["position"], cell["position"])
        self.open_game("--connect", self.address, "--actor", "1", "--size", "1160x760")
        self.shown("Field", lambda f: f["ready"] and f["control"])
        self.click("Actions")
        self.shown("Actions")
        self.pick_from_menu("Study trap  ·  east")
        self.shown("Field", lambda f: f["ready"])
        after = self.request(witness, {"type": "snapshot"})
        self.assertEqual(hazard(after)["trap"]["family"], "rust")
        self.assertEqual(hazard(after)["position"], cell["position"])
        self.assertEqual(observation(after)["ground_items"], [item])
        self.assertEqual(observation(after)["inventory"], observation(before)["inventory"])
        self.close_window()

    def test_rogue_automatic_training_is_read_only_and_has_a_record(self):
        self.open_game("--scenario", "rogue", "--seed", "100", "--size", "1160x760")
        turn = self.shown("Field", lambda f: f["ready"])["time"]
        self.press("c")
        self.shown("Hero")
        self.pick_from_menu("Advancement")
        overview = self.shown("Growth", lambda f: f["ready"])
        self.assertNotIn("Choose training", [b[0] for b in overview["buttons"]])
        self.picture("Growth")
        self.pick_from_menu("Training record")
        self.shown("Growth", lambda f: f["ready"] and f["time"] == turn)
        self.pick_from_menu("Overview")
        self.shown("Growth", lambda f: f["ready"])
        self.press("Escape")
        self.assertEqual(self.shown("Hero")["time"], turn)
        self.close_window()

    def test_advancement_previews_the_warriors_talent_before_learning_it(self):
        self.server(scenario="rogue-exploration", seed=42)
        witness, first = self.client(observe=True)

        def knows_blow(frame):
            stats = frame["state"]["observation"]["combat"]["own_stats"]
            return any(t["id"] == "rattling_blow" for t in stats["active_talents"])

        self.assertFalse(knows_blow(first))
        self.open_game("--connect", self.address, "--actor", "1", "--size", "1160x760")
        turn = self.shown("Field", lambda f: f["ready"] and f["control"])["time"]
        self.press("c")
        self.shown("Hero")
        self.pick_from_menu("Advancement")
        for option in ("Choose training", "Talents", "Rattling Blow"):
            self.shown("Growth", lambda f: f["ready"])
            self.assertEqual(self.scene["time"], turn)
            self.pick_from_menu(option)
        preview = self.shown("Growth", lambda f: f["ready"])
        self.assertEqual(preview["time"], turn)
        self.assertFalse(knows_blow(self.request(witness, {"type": "snapshot"})))
        self.pick_from_menu("Confirm advancement")
        self.frame(witness, lambda f: f.get("state") and knows_blow(f), seconds=60)
        self.shown("Field", lambda f: f["ready"])
        self.assertTrue(knows_blow(self.request(witness, {"type": "snapshot"})))
        self.close_window()

    def test_battle_journal_opens_on_recent_events_and_keeps_the_saved_note(self):
        from test_capture_process import png_rgb

        self.server(scenario="dungeon-loop", seed=None)
        owner, _ = self.client(observe=True)
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        x, y, tile = start["hero"]
        self.click_at(x + tile, y)

        def settled(f):
            return f["ready"] and f["time"] > start["time"] and f["pose"] == "idle" and not f["impact"]

        fought = self.shown("Field", settled)
        if any(b[0] == "Recover" for b in fought["buttons"]):
            start = fought
            self.click("Recover")
            fought = self.shown("Field", settled)
        self.click("Journal")
        self.shown("Journal")
        self.pick_from_menu("Write private note")
        self.shown("Writing")
        for n, key in enumerate("gate", 1):
            self.click(key)
            self.shown("Writing", lambda f, length=n: f["characters"] == length)
        self.click("Save note")
        self.shown("Journal", lambda f: f["ready"])
        before = self.request(owner, {"type": "snapshot"})
        notes = [e for e in before["history"] if e["content"]["type"] == "annotation"]
        self.assertEqual([(e["audience"], e["content"]["text"]) for e in notes], [("private", "gate")])
        self.assertTrue(any(e["content"].get("event", {}).get("type") == "ability_started"
                            for e in before["history"]))
        self.pick_from_menu("Notes & history")
        live = self.shown("Entries")
        self.assertEqual(live["index"], 0)
        self.assertIn("Saved history", [b[0] for b in live["buttons"]])

        def paragraph():
            self.picture("Entries")
            png = max(self.probe.glob("frame-*.png"), key=lambda p: int(p.stem.split("-")[1]))
            w, _, rgb = png_rgb(png.read_bytes())
            # Read the first paragraph, clear of the title, paging arrows and playfield.
            return b"".join(rgb[(y * w + w // 2 - 330) * 3:(y * w + w // 2 + 330) * 3]
                            for y in range(135, 172))

        first = paragraph()
        self.click("Saved history")
        saved = self.shown("Entries", lambda f: f["index"] > 0)
        self.assertIn("Recent events", [b[0] for b in saved["buttons"]])
        self.assertTrue(first != paragraph())
        self.click("Recent events")
        self.shown("Entries", lambda f: f["index"] == 0)
        self.press("PageDown")
        self.shown("Entries", lambda f: f["index"] == 1)
        self.press("PageUp")
        returned = self.shown("Entries", lambda f: f["index"] == 0)
        self.assertEqual(returned["time"], fought["time"])
        self.assertTrue(paragraph() == first)
        self.press("Escape")
        self.shown("Journal")
        after = self.request(owner, {"type": "snapshot"})
        self.assertEqual(after["history"], before["history"])
        self.assertEqual(after["state"]["observation"]["tick"], before["state"]["observation"]["tick"])
        self.close_window()

    def test_private_note_and_place_name_from_a_native_journal(self):
        self.server(scenario="understone-passage", seed=7)
        owner, before = self.client(observe=True, actor=1)
        observer, _ = self.client(SPECTATOR_TOKEN, observe=True, actor=1)
        place = next(p for p in before["state"]["observation"]["places"]
                     if p["name"] == "Spring Gallery")

        self.open_game("--connect", self.address, "--actor", "1", "--size", "1140x680")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.click("Journal")
        self.shown("Journal")
        self.pick_from_menu("Write private note")
        self.shown("Writing")
        # Hold the physical Search key through the character event. A queued
        # Windows key-up can otherwise outrun the translated WM_CHAR event.
        # Then type a burst through the native text API and finish by touch.
        # The probe reports length only. Read saved text from the owner later.
        keyboard = self.native_keys(self.window_client)
        keyboard("r", True)
        try:
            self.shown("Writing", lambda f: f["characters"] == 1)
        finally:
            keyboard("r", False)
        self.native_text(self.window_client, "av")
        self.shown("Writing", lambda f: f["characters"] == 3)
        for length, key in enumerate("en", 4):
            self.click(key)
            self.shown("Writing", lambda f: f["characters"] == length)
        self.click("Save note")
        self.shown("Journal", lambda f: f["ready"])
        self.pick_from_menu("Notes & history")
        self.shown("Entries")
        self.click("Back")
        self.shown("Journal")

        self.pick_from_menu("Known places")
        self.shown("Places")
        self.pick_from_menu("Spring Gallery")
        self.shown("Writing")
        self.click("Shift")
        self.shown("Writing", lambda f: any(b[0] == "B" for b in f["buttons"]))
        for length, key in enumerate("Bay", 1):
            self.click(key)
            self.shown("Writing", lambda f: f["characters"] == length)
        self.press("Return")
        done = self.shown("Places", lambda f: f["ready"] and
                          any(b[0] == "Bay" for b in f["buttons"]))
        self.assertEqual(start["time"], done["time"])

        after = self.request(owner, {"type": "snapshot"})
        public = self.request(observer, {"type": "snapshot"})
        notes = [e for e in after["history"] if e["content"]["type"] == "annotation"]
        self.assertEqual([(e["audience"], e["content"]["text"]) for e in notes],
                         [("private", "raven")])
        self.assertFalse(any(e["content"]["type"] == "annotation" for e in public["history"]))
        for frame in (after, public):
            renamed = next(p for p in frame["state"]["observation"]["places"]
                           if p["key"] == place["key"])
            self.assertEqual((renamed["name"], renamed["origin"]), ("Bay", "player"))
        self.close_window()

    def test_native_wield_replaces_the_mace_and_launches_one_arrow(self):
        import sqlite3
        from contextlib import closing
        from threading import Event

        from checkpoint_payload import read_records
        from stream_relay import StreamRelay

        # The tutorial starts in a quiet room with one primary weapon, a
        # shortbow and a variable stack of arrows. Observe without taking control.
        self.server(scenario="rogue-tutorial", seed=42)
        witness, first = self.client(observe=True)

        def item(frame, identity):
            inventory = frame["state"]["observation"]["inventory"]
            return next(i for i in inventory if i.get("identity") == identity)

        def slots(frame):
            rows = frame["state"]["observation"]["interactions"]["inventory"]
            return {row["item"]: row["equipped_slot"] for row in rows}

        mace = item(first, "item.weapon.mace")["id"]
        bow = item(first, "item.weapon.shortbow")["id"]
        arrows = int(item(first, "item.weapon.arrow")["quantity"])
        self.assertEqual(slots(first)[mace], 0)
        self.assertIsNone(slots(first)[bow])
        self.assertGreater(arrows, 1)

        # Let the real acceptance through, then hold the following update.
        # No test hooks, altered replies or timing assumptions in the client.
        firing = Event()

        def pause_after_acceptance(message):
            if firing.is_set() and message["type"] == "ack":
                firing.clear()
                relay.gate.clear()

        relay = StreamRelay(self.address, on_server_message=pause_after_acceptance)
        self.addCleanup(relay.close)
        self.open_game("--connect", relay.address, "--size", "1120x700")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.press("i")
        self.shown("Pack")
        self.pick_from_menu("Shortbow")
        selected = self.shown("Item")
        self.assertEqual(selected["time"], start["time"])
        self.pick_from_menu("Wield")

        # A ready moment between removal and equipping is not the result.
        equipped = self.frame(witness, lambda f: f.get("state") and slots(f).get(bow) == 0, seconds=60)
        self.assertIsNone(slots(equipped)[mace], "the old weapon should still be carried")
        self.assertEqual(int(item(equipped, "item.weapon.arrow")["quantity"]), arrows)
        tick = int(equipped["state"]["observation"]["tick"])
        wielded = self.shown("Field", lambda f: f["ready"] and f["time"] >= tick)
        self.assertGreater(wielded["time"], start["time"])

        self.press("f")
        self.shown("Skills")
        self.pick_from_menu("Launch")
        self.shown("Projectiles", lambda f: f["ready"])
        self.pick_from_menu("Shortbow")
        ammo = self.shown("Projectiles", lambda f: f["ready"] and any(
            label.startswith("Arrow") for label, *_ in f["buttons"]))
        arrow, = [label for label, *_ in ammo["buttons"] if label.startswith("Arrow")]
        self.assertEqual(arrow.split(), ["Arrow", "×", str(arrows)])
        self.click(arrow)
        aiming = self.shown("Field", lambda f: f["ready"] and f["aiming"])
        self.assertNotIn("Read journal", [b[0] for b in aiming["buttons"]])
        self.assertEqual(aiming["time"], wielded["time"], "choosing ammunition should not fire")
        firing.set()
        self.press("Right")
        try:
            self.assertTrue(relay.held.wait(10), "the shot did not reach the server")
            # Force a fresh frame even if waiting looks just like the prior one.
            self.picture("Field")
            self.assertFalse(self.scene["ready"], "input reopened before the shot played")
            self.assertFalse(self.scene["aiming"])
            self.press("Right")
            blocked = self.shown("Field", lambda f: f["notice"] or f["ready"])
            self.assertFalse(blocked["ready"], "a second direction must not start another action")
            self.assertEqual(blocked["notice"], "Finish your current action first.")
        finally:
            relay.gate.set()
        windup = self.shown("Field", lambda f: f["pose"] == "bow" and f["phase"] < 3)
        flight = self.shown("Field", lambda f: f["effect"])
        self.assertFalse(windup["ready"] or flight["ready"])
        self.shown("Field", lambda f: f["ready"] and not f["aiming"] and f["time"] > aiming["time"])
        after = self.request(witness, {"type": "snapshot"})
        self.assertEqual(int(item(after, "item.weapon.arrow")["quantity"]), arrows - 1)
        self.assertEqual(slots(after)[bow], 0)
        self.close_window()
        self.check_pose_frames("bow")
        self.check_pose_frames("reach")

        # Count all of this character's admitted actions, including accidental
        # retries or a stray movement key leaking through aim mode.
        self.flush_save()
        with closing(sqlite3.connect(self.save)) as db:
            entries = (record["entry"] for record in read_records(db))
            actions = [e["content"]["action"] for e in entries
                       if e["content"]["type"] == "intention_admitted" and int(e["actor"]) == 1]
        self.assertEqual([a.get("id", a["type"]) for a in actions], ["unequip", "equip", "rogue.launch"])
        self.assertEqual(actions[2]["invocation"]["aim"]["direction"], "east")

    def click_tablet(self, scenario, *options, distance=7):
        # Use the spectator's item reference only to check the result.
        self.server(scenario=scenario, seed=42)
        witness, initial = self.client(SPECTATOR_TOKEN, observe=True)
        before = initial["state"]["observation"]
        self.assertFalse(before["inventory"])
        tablet, = [row for row in before["ground_items"] if row["item"]["name"] == "stone tablet"]
        self.assertFalse(tablet["reachable"])
        self.assertEqual(tablet["position"], {"x": distance, "y": 0, "z": 0})
        self.open_game("--connect", self.address, "--size", "1120x700", *options)
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.assertEqual((start["actors"], start["pack"], start["time"]), (1, 0, 0))
        x, y, step = start["hero"]
        self.assertLess(x + distance * step, start["window"][0])
        self.click_at(x + distance * step, y)
        return witness, tablet["item"]["id"]

    def check_fetch_save(self, journey, steps, actions):
        import sqlite3
        from contextlib import closing

        from checkpoint_payload import read_records

        self.flush_save()
        with closing(sqlite3.connect(self.save)) as db:
            entries = [r["entry"] for r in read_records(db)]
        own = [e["content"] for e in entries if str(e.get("actor")) == "1"]
        expected = [] if journey is None else [journey]
        self.assertEqual([e["id"] for e in entries if e["content"]["type"] == "travel"], expected)
        moves = [c for c in own if c["type"] == "travel_intention_admitted"]
        self.assertEqual([(m["journey"], m["step"]) for m in moves],
                         [(journey, n) for n in range(1, steps + 1)])
        # No retry, delayed take or accidental action on a different object.
        self.assertEqual([c["action"]["type"] for c in own
                          if c["type"] in ("intention_admitted", "automatic_pickup_admitted")], actions)
        self.assertEqual(sum(c["type"] == "intention_started" for c in own), steps + len(actions))

    def test_native_auto_pickup_after_a_step_and_an_explicit_fetch_pays_once_each(self):
        import sqlite3
        from contextlib import closing

        from checkpoint_payload import read_records

        self.server(scenario="two-room", seed=42)
        witness, first = self.client(SPECTATOR_TOKEN, observe=True)
        before = first["state"]["observation"]
        token, = [row["item"] for row in before["ground_items"] if row["reachable"]]
        tablet, = [row["item"] for row in before["ground_items"]
                   if row["item"]["name"] == "stone tablet"]
        self.assertEqual((token["class"], tablet["class"]), ("misc", "misc"))
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])

        def labels(frame):
            return [name for name, *_ in frame["buttons"]]

        def change(active):
            now = self.scene["time"]
            self.click("Menu")
            self.shown("Pause")
            self.click("Auto-pickup · Off" if active else "Auto-pickup · On")
            self.shown("AutoPickup")

            def heading():
                from test_capture_process import png_rgb
                self.picture("AutoPickup")
                path = max(self.probe.glob("frame-*.png"), key=lambda p: int(p.stem.split("-")[1]))
                w, h, rgb = png_rgb(path.read_bytes())
                x, y = (w - min(w - 48, 960)) // 2 + 84, (h - min(h - 42, 584)) // 2 + 16
                return b"".join(rgb[start:start + 465 * 3]
                                for start in ((w * row + x) * 3 for row in range(y, y + 40)))

            initial = heading()
            self.click("Miscellaneous" if active else "Clear")
            self.shown("AutoPickup", lambda f: "Apply" in labels(f))
            self.assertTrue(heading() != initial, "Distinguish the draft from the saved choice")
            self.click("Apply")
            expected = "Auto-pickup · On" if active else "Auto-pickup · Off"
            self.shown("Pause", lambda f: f["ready"] and expected in labels(f))
            self.click("Keep playing")
            ready = self.shown("Field", lambda f: f["ready"])
            self.assertEqual(ready["time"], now)
            observed = self.request(witness, {"type": "snapshot"})["state"]["observation"]
            self.assertEqual(int(observed["tick"]), now)

        def walk(key, pack):
            now = self.scene["time"]
            self.press(key)
            return self.shown("Field", lambda f: f["ready"] and f["time"] > now and f["pack"] == pack)

        change(True)
        self.assertEqual(self.scene["pack"], 0, "opting in must not pick up underfoot items")
        away = walk("Right", 0)
        landed = walk("Left", 1)
        self.assertGreater(landed["time"] - away["time"], away["time"] - start["time"])
        observed = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertEqual([i["id"] for i in observed["inventory"]], [token["id"]])

        # A tap on the distant tablet requests a fetch. Its final landing also
        # qualifies for the filter. Only one paid transfer may take place.
        x, y, size = landed["hero"]
        self.click_at(x + 7 * size, y)
        arrived = self.shown("Field", lambda f: f["ready"] and f["pack"] == 2)
        self.assertEqual(arrived["time"] - landed["time"], 750)
        self.assertIsNone(arrived["notice"])
        observed = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertEqual({i["id"] for i in observed["inventory"]}, {token["id"], tablet["id"]})

        change(False)
        self.click("Pack")
        self.shown("Pack")
        self.pick_from_menu("Stone tablet")
        self.shown("Item")
        self.pick_from_menu("Drop")
        self.shown("Field", lambda f: f["ready"] and f["pack"] == 1)
        walk("Left", 1)
        walk("Right", 1)
        observed = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertEqual([i["id"] for i in observed["inventory"]], [token["id"]])
        self.assertTrue(any(r["item"]["name"] == "stone tablet" and r["reachable"]
                            for r in observed["ground_items"]))
        self.close_window()
        self.flush_save()
        with closing(sqlite3.connect(self.save)) as db:
            entries = [r["entry"]["content"] for r in read_records(db)]
        self.assertEqual(sum(c["type"] == "automatic_pickup_admitted" for c in entries), 2)
        self.assertFalse(any(c["type"] == "intention_admitted" and
                             c["action"]["type"] in ("take", "take_batch") for c in entries))

    def test_native_tap_fetches_the_selected_tablet_across_the_doorway_once(self):
        # Two Room also starts with a token at our feet. Picking that instead
        # would increase the pack count but fail the identity and journey checks.
        witness, target = self.click_tablet("two-room", "--touch-controls")
        seen = self.frame(witness, lambda f: f.get("state") and
                          f["state"]["observation"]["inventory"], seconds=30)
        self.assertFalse(seen["has_control"])
        after = seen["state"]["observation"]
        self.assertEqual([i["id"] for i in after["inventory"]], [target])
        self.assertNotIn(target, [r["item"]["id"] for r in after["ground_items"]])
        self.assertEqual(seen["travel"]["phase"], "arrived")
        self.assertEqual(seen["travel"]["completed_steps"], "7")
        done = self.shown("Field", lambda f: f["ready"] and f["pack"] == 1)
        self.assertEqual(done["time"], 750)  # Seven moves and one pickup.
        self.assertEqual(done["guidance"], "pickup")
        self.click("View pickup")
        pack = self.shown("Pack")
        self.assertIn("Stone tablet", [b[0] for b in pack["buttons"]])
        self.close_window()
        self.check_fetch_save(seen["travel"]["id"], 7, ["take"])

    def delayed_tablet_walk(self, *, cancel):
        from threading import Event

        from stream_relay import StreamRelay

        self.server(scenario="two-room", seed=42)
        witness, initial = self.client(SPECTATOR_TOKEN, observe=True)
        tablet, = [r for r in initial["state"]["observation"]["ground_items"]
                   if r["item"]["name"] == "stone tablet"]
        self.assertEqual(tablet["position"], {"x": 7, "y": 0, "z": 0})
        target = tablet["item"]["id"]
        walking = Event()

        def pause_after_acceptance(message):
            if walking.is_set() and message["type"] == "ack":
                walking.clear()
                # This receipt goes through. Hold the next real frame.
                relay.gate.clear()

        relay = StreamRelay(self.address, on_server_message=pause_after_acceptance)
        self.addCleanup(relay.close)
        self.open_game("--connect", relay.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        x, y, step = start["hero"]
        walking.set()
        try:
            self.click_at(x + 7 * step, y)
            self.assertTrue(relay.held.wait(15))
            self.assertFalse(walking.is_set())
            busy = self.shown("Field", lambda f: not f["ready"])
            waiting = busy if busy["notice"] else self.shown("Field", lambda f: f["notice"] or f["ready"])
            self.assertFalse(waiting["ready"], "silence ended an accepted walk")
            self.assertEqual(waiting["notice"], "Waiting for your walk. Menu cancels pickup.")
            if cancel:
                self.click("Menu")
                self.shown("Pause")
                self.press("Escape")
                back = self.shown("Field")
                self.assertFalse(back["ready"])
                self.assertEqual(back["notice"], "Waiting for your walk to finish.")
                self.press("Right")
            else:
                # A second tap on the very same item while the journey is
                # pending must not cancel the original pickup or start another.
                self.click_at(x + 7 * step, y)
            self.picture("Field")
            self.assertFalse(self.scene["ready"])
        finally:
            relay.gate.set()

        done = self.shown("Field", lambda f: f["ready"])
        self.assertEqual((done["time"], done["pack"]), (700, 0) if cancel else (750, 1))
        self.assertIsNone(done["notice"])
        seen = self.request(witness, {"type": "snapshot"})
        self.assertEqual(seen["travel"]["phase"], "arrived")
        after = seen["state"]["observation"]
        self.assertEqual([i["id"] for i in after["inventory"]], [] if cancel else [target])
        if cancel:
            tablet, = [r for r in after["ground_items"] if r["item"]["id"] == target]
            self.assertEqual(tablet["position"], after["position"])
        self.close_window()
        self.check_fetch_save(seen["travel"]["id"], 7, [] if cancel else ["take"])

    def test_delayed_journey_preserves_the_selected_pickup_exactly_once(self):
        self.delayed_tablet_walk(cancel=False)

    def test_menu_cancels_pickup_during_a_delayed_journey(self):
        self.delayed_tablet_walk(cancel=True)

    def test_delayed_step_picture_blocks_a_second_tap_until_the_corridor_catches_up(self):
        from threading import Event

        from stream_relay import StreamRelay

        self.server(scenario="two-room", seed=42)
        witness, initial = self.client(SPECTATOR_TOKEN, observe=True)
        held = Event()
        permitted = False

        def tablet_distance(frame):
            items = frame["state"]["observation"]["ground_items"]
            return next(i["position"]["x"] for i in items if i["item"]["name"] == "stone tablet")

        def hold_after_step(message):
            nonlocal permitted
            update = message.get("update", {})
            body = update.get("body", {})
            if body.get("type") == "readiness" and int(update["cursor"]["tick"]) == 100:
                permitted = body["readiness"]["admission"]
            if permitted and body.get("type") in ("observation", "observation_delta") and not held.is_set():
                relay.gate.clear()
                held.set()
                relay.gate.wait()

        self.assertEqual(tablet_distance(initial), 7)
        relay = StreamRelay(self.address, on_server_message=hold_after_step)
        self.addCleanup(relay.close)
        self.open_game("--connect", relay.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        x, y, tile = start["hero"]
        try:
            self.press("Right")
            self.assertTrue(held.wait(15), "no deferred picture after the first step")
            # Keep the real Observe reply in flight past the three-second notification.
            waiting = self.shown("Field", lambda f: f["time"] == 100 and (f["ready"] or f["notice"]))
            self.assertFalse(waiting["ready"], "another step was enabled on the previous picture")
            self.assertEqual(waiting["notice"], "Waiting for a clear view.")
            self.click_at(x + tile, y)
            self.picture("Field")
            self.assertFalse(self.scene["ready"])
            self.assertEqual(tablet_distance(self.request(witness, {"type": "snapshot"})), 6)
        finally:
            relay.gate.set()

        fresh = self.shown("Field", lambda f: f["ready"])
        self.assertEqual(fresh["time"], 100)
        self.assertIsNone(fresh["notice"])
        x, y, tile = fresh["hero"]
        self.click_at(x + tile, y)
        next_step = self.shown("Field", lambda f: f["ready"] and f["time"] > 100)
        self.assertEqual(next_step["time"], 200)
        self.assertIsNone(next_step["notice"])
        self.assertEqual(tablet_distance(self.request(witness, {"type": "snapshot"})), 5)
        self.close_window()
        self.check_fetch_save(None, 0, ["move", "move"])

    def test_delayed_final_picture_after_arrival_preserves_the_selected_pickup(self):
        from threading import Event

        from stream_relay import StreamRelay

        self.server(scenario="two-room", seed=42)
        witness, initial = self.client(SPECTATOR_TOKEN, observe=True)
        tablet, = [row for row in initial["state"]["observation"]["ground_items"]
                   if row["item"]["name"] == "stone tablet"]
        self.assertFalse(tablet["reachable"])
        self.assertEqual(tablet["position"], {"x": 7, "y": 0, "z": 0})
        target = tablet["item"]["id"]
        arrival = None
        permitted = False
        holding_picture = Event()

        def hold_final_picture(message):
            nonlocal arrival, permitted
            update = message.get("update", {})
            body = update.get("body", {})
            kind = body.get("type")
            if kind == "travel" and body["status"]["phase"] == "arrived":
                arrival = body["status"]
            elif arrival and kind == "readiness":
                permitted = body["readiness"]["admission"]
            elif (arrival and permitted and kind in ("observation", "observation_delta")
                  and not holding_picture.is_set()):
                # All seven moves, Arrived and input permission have gone through.
                # Hold this exact picture before the relay forwards it.
                relay.gate.clear()
                holding_picture.set()
                relay.gate.wait()

        relay = StreamRelay(self.address, on_server_message=hold_final_picture)
        self.addCleanup(relay.close)
        self.open_game("--connect", relay.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        x, y, step = start["hero"]
        try:
            self.click_at(x + 7 * step, y)
            self.assertTrue(holding_picture.wait(15), "no deferred picture after arrival")
            self.assertEqual(arrival["completed_steps"], "7")
            waiting = self.shown("Field", lambda f: f["time"] == 700 and (f["ready"] or f["notice"]))
            self.assertFalse(waiting["ready"], "input reopened against a stale arrival picture")
            self.assertEqual(waiting["notice"], "Waiting for your walk. Menu cancels pickup.")
            self.assertEqual(waiting["pack"], 0)
            # The server has finished the journey, but it has not been asked
            # to pick anything up without a fresh, reachable item in view.
            reached = self.request(witness, {"type": "snapshot"})
            self.assertEqual(reached["travel"]["id"], arrival["id"])
            here = reached["state"]["observation"]
            self.assertFalse(here["inventory"])
            ground, = [row for row in here["ground_items"] if row["item"]["id"] == target]
            self.assertEqual(ground["position"], here["position"])
            self.assertTrue(ground["reachable"])
        finally:
            relay.gate.set()

        done = self.shown("Field", lambda f: f["ready"])
        self.assertEqual((done["time"], done["pack"]), (750, 1))
        self.assertIsNone(done["notice"])
        after = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertEqual([i["id"] for i in after["inventory"]], [target])
        self.close_window()
        self.check_fetch_save(arrival["id"], 7, ["take"])

    def test_delayed_pickup_is_not_a_refusal_or_a_chance_to_send_it_again(self):
        from stream_relay import StreamRelay

        self.server(scenario="two-room", seed=17)
        witness, first = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertFalse(first["state"]["observation"]["inventory"])
        relay = StreamRelay(self.address)
        self.addCleanup(relay.close)
        self.open_game("--connect", relay.address, "--touch-controls", "--size", "1050x640")
        self.shown("Field", lambda f: f["ready"] and f["control"])
        self.click("Pick up")
        self.shown("Loot")
        self.assertIn("token", self.scene["buttons"][0][0].lower())
        relay.gate.clear()
        try:
            self.press("Return")
            self.assertTrue(relay.held.wait(15))
            picked = self.frame(witness, lambda f: f.get("state") and
                                f["state"]["observation"]["inventory"], seconds=30)
            # Leave the genuine response in transit past the silence deadline.
            waiting = self.shown("Field", lambda f: f["notice"] or f["ready"])
            self.assertFalse(waiting["ready"])
            self.assertEqual(waiting["notice"], "Still waiting. Your action may have worked.")
            self.press("Right")
            self.picture("Field")
            self.assertFalse(self.scene["ready"])
            self.assertEqual(self.scene["notice"], waiting["notice"])
        finally:
            relay.gate.set()
        settled = self.shown("Field", lambda f: f["ready"] and f["pack"] == 1)
        self.assertIsNone(settled["notice"])
        self.assertEqual(settled["time"], int(picked["state"]["observation"]["tick"]))
        self.close_window()
        self.assertEqual(self.request(witness, {"type": "snapshot"})["state"]["observation"],
                         picked["state"]["observation"])

    def test_native_fetch_stops_when_a_figure_interrupts_the_journey(self):
        # The figure at the end of the corridor first comes into sight after
        # one step. The tablet remains visible, six squares beyond our reach.
        witness, target = self.click_tablet("text-adventure-hazard")
        stopped = self.frame(witness, lambda f: (f.get("travel") or {}).get("phase") == "hazard",
                             seconds=30)
        self.assertEqual(stopped["travel"]["completed_steps"], "1")
        # The other figure is due on this same tick, so wait for the
        # creature to appear instead of assuming time must have advanced.
        done = self.shown("Field", lambda f: f["ready"] and f["actors"] == 2)
        self.assertEqual(done["pack"], 0)
        self.assertEqual(done["notice"], "A creature comes into view. Pickup cancelled.")
        width, height = done["window"]
        self.click_at(width // 2, height // 4)
        after_notice = self.shown("Field", lambda f: f["notice"] is None)
        self.assertEqual((after_notice["time"], after_notice["pack"]), (done["time"], 0))
        after = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertFalse(after["inventory"])
        tablet, = [r for r in after["ground_items"] if r["item"]["id"] == target]
        self.assertFalse(tablet["reachable"])
        self.assertEqual(tablet["position"], {"x": 6, "y": 0, "z": 0})
        self.close_window()
        self.check_fetch_save(stopped["travel"]["id"], 1, [])

    def test_native_fetch_leaves_the_reached_tablet_when_a_figure_appears_on_arrival(self):
        # Same corridor, but this tablet is exactly where the figure becomes
        # visible. Reaching the item alone cannot authorize the follow-up.
        witness, target = self.click_tablet("text-adventure-arrival-hazard", distance=1)
        done = self.shown("Field", lambda f: f["ready"] and f["actors"] == 2)
        self.assertEqual(done["pack"], 0)
        self.assertEqual(done["notice"], "A creature comes into view. Pickup cancelled.")
        width, height = done["window"]
        self.click_at(width // 2, height // 4)
        after_notice = self.shown("Field", lambda f: f["notice"] is None)
        self.assertEqual((after_notice["time"], after_notice["pack"]), (done["time"], 0))
        self.assertIn("Pick up", [b[0] for b in done["buttons"]])
        seen = self.request(witness, {"type": "snapshot"})
        after = seen["state"]["observation"]
        self.assertFalse(after["inventory"])
        tablet, = [r for r in after["ground_items"] if r["item"]["id"] == target]
        self.assertTrue(tablet["reachable"])
        self.assertEqual(tablet["position"], after["position"])
        self.assertTrue(after["visible_actors"])
        self.close_window()
        # The arrival shares a turn with the hazard. The status alone is insufficient.
        journey = seen["travel"]
        self.assertEqual((journey["phase"], journey["completed_steps"]), ("arrived", "1"))
        self.check_fetch_save(journey["id"], 1, [])

    def test_native_walk_then_melee_shows_the_strike_and_the_hit(self):
        from test_rogue_perception_process import perception_package

        # An unarmed hero with the fixture's accuracy bonus and fixed damage
        # faces a real kestrel. The bird has its own input and health display.
        package = perception_package(self, "kestrel", "sprite-melee", distance=2)
        self.server(scenario=package, character=1, seed=42)
        self.open_game("--connect", self.address, "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"] and f["pose"] == "idle")
        self.assertFalse(start["impact"])
        foe, fresh = self.client(actor=3)
        witness, first = self.client(SPECTATOR_TOKEN, observe=True, actor=1)

        def kestrel(frame):
            visible = frame["state"]["observation"]["visible_actors"]
            return next(a for a in visible if a["name"] == "kestrel")

        def health(frame):
            return int(frame["state"]["observation"]["combat"]["hp"])

        def wait_for_player():
            # Queue the bird's ordinary Wait before the hero acts. Waiting
            # here for its execution would deadlock on the player's turn.
            accepted = self.command(foe, {"type": "act", "action": {"type": "wait"}})
            self.assertIsNone(accepted["error"])

        def animation(pose, before):
            # Collect actual presented frames in order. An acknowledgement
            # can precede the end of the pose, and a slow display can skip phases.
            phases = set()
            impact = False

            def settled(frame):
                nonlocal impact
                if frame["pose"] == pose:
                    self.assertIn(frame["phase"], range(8))
                    phases.add(frame["phase"])
                if frame["impact"]:
                    self.assertEqual(pose, "melee")
                    self.assertTrue(phases, "The target reacted before the swing")
                    impact = True
                return (frame["time"] > before["time"] and frame["ready"]
                        and frame["pose"] == "idle" and not frame["impact"])

            rest = self.shown("Field", settled)
            self.assertGreaterEqual(len(phases), 2, f"Only saw {pose} phases {phases}")
            self.assertEqual(impact, pose == "melee", "Only the landed strike should show a hit")
            return rest

        target = kestrel(first)
        self.assertEqual(target["position"], {"x": 2, "y": 0, "z": 0})
        wait_for_player()
        self.press("Right")
        adjacent = animation("walk", start)
        closer = kestrel(self.request(witness, {"type": "snapshot"}))
        self.assertEqual(closer["id"], target["id"])
        self.assertEqual(closer["position"], {"x": 1, "y": 0, "z": 0})
        self.assertEqual(health(self.request(foe, {"type": "snapshot"})), health(fresh))

        # The bird acts again during recovery. Keep it still through that turn.
        wait_for_player()
        x, y, tile = adjacent["hero"]
        self.click_at(x + tile, y)
        finished = animation("melee", adjacent)
        wounded = self.request(foe, {"type": "snapshot"})
        self.assertLess(health(wounded), health(fresh))
        final = self.request(witness, {"type": "snapshot"})
        self.assertEqual(int(final["state"]["observation"]["tick"]), finished["time"])
        starts = [e["content"]["event"] for e in final["history"]
                  if e["content"].get("event", {}).get("type") == "ability_started"]
        self.assertEqual([(e["ability"]["id"], e["target"]) for e in starts],
                         [("basic_melee", target["id"])])
        self.close_window()
        self.check_pose_frames("walk")
        self.check_pose_frames("melee")

    def test_two_matching_foes_offer_a_free_choice_before_the_selected_attack(self):
        witness, initial = self.wilds_camp("hobgoblin", flanked=True)
        adjacent = {a["position"]["x"]: a["id"] for a in initial["visible_actors"]
                    if a["name"] == "hobgoblin"}
        self.assertEqual(len(set(adjacent.values())), 2)
        west = adjacent[initial["position"]["x"] - 1]
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.click("Attack…")
        choice = self.shown("Targets")
        self.assertEqual(choice["time"], start["time"])
        self.picture("Targets")
        labels = [b[0] for b in choice["buttons"] if "Attack" in b[0]]
        self.assertEqual(labels, ["East  ·  Attack hobgoblin", "West  ·  Attack hobgoblin"])
        self.press("Escape")
        self.assertEqual(self.shown("Field")["time"], start["time"])
        self.click("Actions")
        nearby = self.shown("Actions")
        for label in labels:
            self.assertIn(label, [b[0] for b in nearby["buttons"]])
        self.press("Escape")
        self.shown("Field")
        self.click("Attack…")
        self.shown("Targets")
        self.pick_from_menu(labels[1])

        def attacks(frame):
            return [e["content"]["event"] for e in frame.get("history", [])
                    if e["content"].get("event", {}).get("type") == "ability_started"
                    and e["content"]["event"].get("target") in adjacent.values()]

        strikes = attacks(self.frame(witness, attacks))
        self.assertEqual([(e["ability"]["id"], e["target"]) for e in strikes],
                         [("basic_melee", west)])
        self.close_window()

    def wilds_camp(self, creature, *, flanked=False):
        import shutil

        # Keep the campaign's real warrior, kit, skill and factions. Bring a
        # creature or two to camp so the encounter needs no travel.
        package = self.directory / "wilds-camp"
        shutil.copytree(ROOT / "scenarios/sunken-wilds", package,
                        ignore=shutil.ignore_patterns("index.json", "validation.json"))
        with (package / "regions/1.toml").open("a", encoding="utf-8", newline="\n") as camp:
            offsets = [4, 2] if flanked else [4]
            actors = [f'{{ id = {i}, at = [{x}, 4, 0], archetype = "rogue.{creature}", '
                      'controller = "ai", ai = "fearless" }' for i, x in enumerate(offsets, 15)]
            camp.write("\nactors = [" + ", ".join(actors) + "]\n")
        compiler = self.bin / ("tor-scenario" + self.suffix)
        result = subprocess.run([compiler, "validate", package], capture_output=True,
                                text=True, encoding="utf-8", timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.server(scenario=package, character=1, seed=7)
        witness, first = self.client(observe=True, actor=1)
        return witness, first["state"]["observation"]

    def test_native_sunken_wilds_bind_wounds_rejects_a_hostile_then_accepts_self(self):
        witness, initial = self.wilds_camp("hobgoblin")
        enemy = next(a for a in initial["visible_actors"] if a["name"] == "hobgoblin")
        relation = next(a for a in initial["combat"]["actors"] if a["actor"] == enemy["id"])
        self.assertTrue(relation["hostile"] and not relation["allied"])

        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.click("Skills")
        self.shown("Skills")
        self.pick_from_menu("Bind Wounds")
        aimed = self.shown("Field", lambda f: f["ready"] and f["aiming"])
        x, y, step = aimed["hero"]
        self.click_at(x + step, y)

        def reacted(line):
            frame = json.loads(line).get("frame") if line.startswith("{") else None
            return frame and (frame["page"] != "Field" or frame["notice"])

        response = self.window_client.until(reacted, seconds=30, include_transcript=False)
        rejected = json.loads(response)["frame"]
        self.assertEqual(rejected["page"], "Field")
        self.assertTrue(rejected["aiming"] and rejected["ready"])
        self.assertEqual(rejected["notice"], "Choose yourself or an ally.")
        self.click_at(x, y)
        choices = self.shown("Supplies")
        self.assertIsNone(choices["notice"])
        self.assertEqual(choices["time"], start["time"])
        self.assertTrue(any("clean bandage" in name.casefold() for name, *_ in choices["buttons"]))
        self.press("Escape")
        self.shown("Skills")
        untouched = self.request(witness, {"type": "snapshot"})
        self.assertEqual(untouched["state"]["observation"], initial)
        self.close_window()

    def test_touch_pad_chooses_only_the_ally_in_a_shared_column(self):
        import copy
        import tomllib
        from arena_matrix import toml_source
        from supply_package import prepare

        # Use ordinary allied and hostile carers sharing a screen square.
        # One-cell bodies and no gravity keep both targets in view while aiming.
        package = prepare(self)
        path = package / "regions/1.toml"
        region = tomllib.loads(path.read_text(encoding="utf-8"))
        region.pop("gravity")
        partner, = region["actors"]
        partner["at"] = [2, 1, 0]
        partner["body"] = {"cells": [[0, 0, 0]], "eye": [0, 0, 0], "mass": 60}
        enemy = copy.deepcopy(partner)
        enemy.update(id=3, at=[2, 1, 1])
        enemy["creature"].update(name="rival", faction="foe", corpse_identity="item.corpse.fixture.rival")
        region["actors"].append(enemy)
        path.write_text(toml_source(region), encoding="utf-8", newline="\n")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        self.server(scenario=package)
        witness, first = self.client(observe=True)
        initial = first["state"]["observation"]
        actors = {a["name"]: a for a in initial["visible_actors"]}
        self.assertEqual(actors["rival"]["position"], dict(actors["second carer"]["position"], z=1))
        allies = {a["actor"] for a in initial["combat"]["actors"] if a["allied"] and not a["hostile"]}
        self.assertIn(actors["second carer"]["id"], allies)
        self.assertNotIn(actors["rival"]["id"], allies)

        self.open_game("--connect", self.address, "--actor", "1", "--touch-controls", "--size", "960x580")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.click("Skills")
        self.shown("Skills")
        self.pick_from_menu("Bind Wounds")
        aimed = self.shown("Field", lambda f: f["ready"] and f["aiming"])
        _, cx, cy = next(b for b in aimed["buttons"] if b[0] == "Self")
        east, = [b for b in aimed["buttons"] if b[0] == "Step" and b[1] > cx and b[2] == cy]
        self.click_at(*east[1:])
        self.picture("Field")
        self.click("Choose")

        def reacted(line):
            visible = json.loads(line).get("frame") if line.startswith("{") else None
            return visible and (visible["page"] != "Field" or visible["notice"])

        reply = self.window_client.until(reacted, seconds=30, include_transcript=False)
        self.scene = json.loads(reply)["frame"]
        self.assertEqual(self.scene["page"], "AimHeight")
        self.assertFalse(any("rival" in b[0].lower() for b in self.scene["buttons"]))
        self.click("At your level · Second carer")
        self.assertEqual(self.shown("Supplies")["time"], start["time"])
        self.press("Escape")
        self.shown("Skills")
        self.assertEqual(self.request(witness, {"type": "snapshot"})["state"]["observation"], initial)
        self.close_window()

    def test_native_bind_wounds_confirms_exact_ground_supplies_once(self):
        import sqlite3
        from contextlib import closing

        from checkpoint_payload import read_records
        from supply_package import prepare
        from test_capture_process import png_rgb

        self.server(scenario=prepare(self, autonomous=True, isolate_partner=True))
        witness, first = self.client(observe=True)
        initial = first["state"]["observation"]
        bandage, = [g for g in initial["ground_items"] if g["item"]["name"] == "clean bandage"]
        self.assertFalse(bandage["reachable"])
        self.assertTrue(bandage["supply_reachable"])
        item = bandage["item"]["id"]

        self.open_game("--connect", self.address, "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.press("f")
        self.shown("Skills")
        for cancel in (True, False):
            self.pick_from_menu("Bind Wounds")
            aimed = self.shown("Field", lambda f: f["ready"] and f["aiming"])
            self.click_at(*aimed["hero"][:2])
            choices = self.shown("Supplies")
            self.assertEqual(choices["time"], start["time"])
            self.assertNotIn("Use selected supplies", [label for label, *_ in choices["buttons"]])
            source, = [label for label, *_ in choices["buttons"]
                       if "clean bandage" in label.casefold()]
            self.pick_from_menu(source)
            selected = self.shown("Supplies", lambda f: any(
                label == "Use selected supplies" for label, *_ in f["buttons"]))
            self.assertEqual(selected["time"], start["time"])
            if cancel:
                self.press("Escape")
                self.shown("Skills")
                untouched = self.request(witness, {"type": "snapshot"})
                self.assertEqual(untouched["state"]["observation"], initial)
            else:
                self.picture("Supplies")
                self.pick_from_menu("Use selected supplies")

        def completed(frame):
            if not frame.get("state"):
                return False
            o = frame["state"]["observation"]
            return (int(o["tick"]) > start["time"] and o["ready"]
                    and o["combat"]["preparation_remaining"] is None)

        after = self.request(witness, {"type": "snapshot"})
        if not completed(after):
            after = self.frame(witness, completed, seconds=60)
        current = after["state"]["observation"]
        contact = self.shown("Field", lambda f: f["pose"] == "cast" and f["phase"] >= 3)
        self.assertFalse(contact["impact"])
        self.assertEqual(current["combat"]["hp"], initial["combat"]["hp"])
        self.shown("Field", lambda f: f["ready"] and not f["aiming"] and f["time"] >= int(current["tick"]))
        self.assertFalse(after["state"]["wizard_game"])
        self.assertNotIn(item, [g["item"]["id"] for g in current["ground_items"]])
        self.assertNotIn(item, [i["id"] for i in current["inventory"]])
        skill, = [a for a in current["combat"]["own_stats"]["abilities"] if a["id"] == "bind_wounds"]
        self.assertGreater(int(skill["cooldown_remaining"]), 0)
        self.press("f")
        self.shown("Skills")
        self.pick_from_menu("Bind Wounds")
        cooldown = self.window_client.until(
            lambda line: line.startswith("{") and "frame" in (data := json.loads(line))
            and (data["frame"]["notice"] or data["frame"]["page"] != "Skills"),
            seconds=15, include_transcript=False)
        kept = json.loads(cooldown)["frame"]
        self.assertEqual(kept["page"], "Skills")
        self.assertEqual(kept["notice"], "That skill needs time to recover.")
        self.assertFalse(kept["aiming"])
        self.assertEqual(kept["time"], int(current["tick"]))
        self.assertEqual(self.request(witness, {"type": "snapshot"})["state"]["observation"], current)
        action = next(row["content"]["action"] for row in after["history"]
                      if row["content"].get("action", {}).get("id") == "bind_wounds")
        self.assertEqual(action["invocation"]["aim"],
                         {"kind": "actor_target", "target": initial["self_target"]})
        self.assertEqual(action["supplies"],
                         {"kind": "explicit", "items": [{"cost_ordinal": 0, "item": item}]})
        self.close_window()
        self.check_pose_frames("cast")
        # This uninjured hero cannot recover HP. The old teal "Resisted"
        # popup extended beyond both sides of their hood at contact.
        for path in self.probe.glob("motion-cast-*.png"):
            w, h, rgb = png_rgb(path.read_bytes())
            bright = 0
            for dy in range(-60, -19):
                for dx in range(23, 45):
                    for x in (w // 2 - dx, w // 2 + dx):
                        offset = ((h // 2 + dy) * w + x) * 3
                        r, g, b = rgb[offset:offset + 3]
                        bright += g > 165 and b > 145 and g > r + 48
            self.assertLess(bright, 10, path.name)

        # One intention can have several public preparation and resolution events.
        self.flush_save()
        with closing(sqlite3.connect(self.save)) as db:
            entries = (r["entry"] for r in read_records(db))
            actions = [e["content"]["action"] for e in entries
                       if e["content"]["type"] == "intention_admitted" and int(e["actor"]) == 1]
        self.assertEqual([a.get("id", a["type"]) for a in actions], ["bind_wounds"])

    def check_sprite_ending(self, witness, won):
        # The board gets its own presentation before any summary controls.
        beat = self.shown("Finale")
        self.assertNotIn("Read journal", [label for label, *_ in beat["buttons"]])
        self.shown("End")
        self.picture("End")
        summary = self.scene
        if won is None:
            from test_capture_process import png_rgb

            self.assertEqual(summary["guidance"], "complete")
            shot, = self.probe.glob("frame-*.png")
            _, _, rgb = png_rgb(shot.read_bytes())
            self.assertGreater(rgb.count(bytes.fromhex("70dac2")), 160)
        elif won:
            self.assertEqual(summary["guidance"], "victory")
        else:
            self.assertIn(summary["guidance"], ("encounter", "defeat"))
        self.assertEqual([label for label, *_ in summary["buttons"]],
                         ["Read journal", "Look around", "Leave game"])
        final = self.request(witness, {"type": "snapshot"})
        combat = final["state"]["observation"]["combat"]
        self.assertTrue(combat["terminal"])
        if won is None:
            self.assertFalse(combat["victory"] or combat["dead"])
            self.assertGreater(int(combat["hp"]), 0)
            self.assertEqual(int(final["state"]["observation"]["tick"]), 7)
        else:
            self.assertEqual((combat["victory"], combat["dead"]), (won, not won))

        self.click("Read journal")
        self.shown("Journal")
        self.press("Escape")
        self.shown("End")
        self.click("Look around")
        last = self.shown("Field")
        labels = [label for label, *_ in last["buttons"]]
        self.assertIn("Summary", labels)
        self.assertFalse({"Wait", "Attack", "Pack", "Skills"}.intersection(labels))
        self.press("Right")
        self.picture("Field")
        self.click("Summary")
        self.shown("End")
        # Every snapshot request issues a fresh identity and revision.
        # No extra revision, game change or turn may be caused by browsing.
        browsed = self.request(witness, {"type": "snapshot"})["state"]
        self.assertNotEqual(browsed["snapshot"], final["state"]["snapshot"])
        self.assertEqual(browsed, {**final["state"], "snapshot": browsed["snapshot"],
                                   "revision": str(int(final["state"]["revision"]) + 1)})
        self.click("Leave game")
        self.assertEqual(self.window_client.child.wait(timeout=90), 0)
        self.window_client.stop()

    def test_tutorial_recovers_the_amulet_and_escapes_by_the_remembered_stairs(self):
        from process_harness import underfoot

        # Only the graphical player issues commands. A second client checks
        # the destinations, inventory and ending. Use an owner observation to see
        # item identities, which a spectator credential cannot disclose.
        self.server(scenario="rogue-tutorial", seed=7)
        witness, first = self.client(observe=True)
        self.open_game("--connect", self.address, "--actor", "1", "--touch-controls", "--size", "1120x700")
        self.shown("Field", lambda f: f["ready"] and f["control"])

        def state():
            return self.request(witness, {"type": "snapshot"})["state"]

        def view():
            return state()["observation"]

        def paid(send):
            tick = self.scene["time"]
            send()
            self.shown("Field", lambda f: f["ready"] and f["time"] > tick)

        def press(key, count=1):
            for _ in range(count):
                paid(lambda: self.press(key))

        def tap(dx, dy):
            x, y, size = self.scene["hero"]
            paid(lambda: self.click_at(x + dx * size, y + dy * size))

        def return_to_landing():
            self.click("Map")
            self.shown("Map")
            self.click("Known stairs")
            self.shown("Stairs")
            self.pick_from_menu("Stairs up")
            self.shown("Inspect")
            paid(lambda: self.pick_from_menu("Go here"))
            self.assertTrue(underfoot(state())["stairs_up"])

        def east_door():
            return next((cell["door"] for cell in view()["visible_cells"]
                         if cell["position"] == {"x": 1, "y": 0, "z": 0} and cell.get("door")), None)

        def rations(observation):
            return sum(int(i["quantity"]) for i in observation["inventory"] if i["class"] == "food")

        self.assertEqual(first["state"]["observation"]["level_name"], "Practice Hall")
        press("Right", 2)
        self.assertFalse(east_door()["open"])
        press("Right")
        self.assertTrue(east_door()["open"])
        tap(3, 0)  # Crossing the doorway and picking up the ration opens the gate.
        self.assertEqual(rations(view()), rations(first["state"]["observation"]) + 1)
        press("Right", 7)
        self.assertIsNone(east_door())
        for _ in range(15):
            press("r")
            if east_door():
                break
        self.assertIsNotNone(east_door(), "Search never disclosed the dark doorway")
        press("Right", 7)  # Open the door, walk through it and reach the stairs.
        self.assertTrue(underfoot(state())["stairs_down"])
        press("PageDown")
        self.assertEqual(view()["level_name"], "Trial Cellar")
        press("Right", 3)  # Two steps and the guard's door.

        found_guard = False
        for _ in range(25):
            guards = [a for a in view()["visible_actors"] if a.get("asset") == "creature.rogue.emu"]
            if not guards and found_guard:
                break
            if guards:
                found_guard = True
                p = guards[0]["position"]
                if max(abs(p["x"]), abs(p["y"])) == 1:
                    tap(p["x"], p["y"])
                    continue
            press("Right")
        self.assertTrue(found_guard)
        self.assertFalse(guards, "The emu still bars the way to the stairs")
        return_to_landing()
        press("Right", 18)
        self.assertTrue(underfoot(state())["stairs_down"])
        press("PageDown")
        self.assertEqual(view()["level_name"], "The Quiet Vault")

        # The south route uses the visible door. No special items or
        # guaranteed secret checks are needed to reach the Amulet.
        press("Down", 3)
        press("Right", 2)
        self.assertFalse(east_door()["open"])
        press("Right", 6)
        press("Up", 2)
        tap(0, -1)
        carrying = view()
        self.assertIn("item.amulet.amulet-of-yendor", [i.get("identity") for i in carrying["inventory"]])
        self.assertFalse(carrying["combat"]["victory"])
        self.assertFalse(any(c.get("stairs_up") for c in carrying["visible_cells"]))
        for level in ("Trial Cellar", "Practice Hall"):
            return_to_landing()
            press("PageUp")
            self.assertEqual(view()["level_name"], level)
        return_to_landing()
        self.assertFalse(view()["combat"]["victory"])
        self.press("PageUp")
        self.check_sprite_ending(witness, True)

    def test_native_living_arena_finish_shows_a_neutral_summary(self):
        import shutil

        # Stop between decisions while the player and both teams are alive.
        package = self.directory / "brief-arena"
        shutil.copytree(ROOT / "scenarios/mob-arena", package)
        manifest = package / "scenario.toml"
        source = manifest.read_text(encoding="utf-8")
        self.assertEqual(source.count("ticks = 100000"), 1)
        manifest.write_text(source.replace("ticks = 100000", "ticks = 7"),
                            encoding="utf-8", newline="\n")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.server(scenario=package, seed=7)
        witness, _ = self.client(SPECTATOR_TOKEN, observe=True, actor=1)
        self.open_game("--connect", self.address, "--actor", "1", "--touch-controls",
                       "--size", "960x580")
        self.shown("Field", lambda f: f["ready"] and f["control"])
        self.click("Wait")
        self.check_sprite_ending(witness, None)

    def test_a_continuing_victory_keeps_the_game_playable(self):
        # The companion starts on the winning cell with the seal. This
        # scenario celebrates immediately and explicitly lets play continue.
        self.server(scenario="dungeon-characters", seed=42, character=7)
        witness, initial = self.client(SPECTATOR_TOKEN, observe=True, actor=7)
        state = initial["state"]["observation"]
        self.assertTrue(state["combat"]["victory"])
        self.assertFalse(state["combat"]["terminal"])

        def here(o):
            return next(c["key"] for c in o["visible_cells"] if c["position"] == o["position"])

        self.open_game("--connect", self.address, "--actor", "7", "--size", "1050x640")
        line = self.window_client.until(
            lambda line: line.startswith("{") and json.loads(line)["frame"]["ready"],
            seconds=45, include_transcript=False)
        self.scene = json.loads(line)["frame"]
        self.assertEqual(self.scene["page"], "Field")
        self.assertEqual(self.scene["notice"], "Victory! Your adventure continues.")
        self.assertIn("Wait", [b[0] for b in self.scene["buttons"]])
        self.assertNotIn("Summary", [b[0] for b in self.scene["buttons"]])
        self.press("Right")
        self.shown("Field", lambda f: f["ready"] and f["time"] > int(state["tick"]))
        moved = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertNotEqual(here(moved), here(state))
        self.assertFalse(moved["combat"]["terminal"])
        self.close_window()

    def test_native_last_hit_then_read_only_death_summary(self):
        self.server(scenario="dungeon-death", seed=None)
        witness, _ = self.client(SPECTATOR_TOKEN, observe=True)
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        initial = self.shown("Field", lambda f: f["ready"] and f["control"])
        x, y, size = initial["hero"]
        # The adjacent ruin guard has the faster strike in this ordinary fixture.
        self.click_at(x + size, y)
        self.check_sprite_ending(witness, False)

    def test_native_recovered_seal_then_victory_summary(self):
        self.server(scenario="dungeon-loop", seed=None)
        witness, _ = self.client(SPECTATOR_TOKEN, observe=True)
        self.open_game("--connect", self.address, "--size", "1120x700")
        initial = self.shown("Field", lambda f: f["ready"] and f["control"])

        def next_turn(tick):
            def settled(f):
                return f["ready"] and f["time"] > tick and f["pose"] == "idle" and not f["impact"]

            frame = self.shown("Field", settled)
            if any(label == "Recover" for label, *_ in frame["buttons"]):
                tick = frame["time"]
                self.click("Recover")
                frame = self.shown("Field", settled)
            return frame["time"]

        x, y, size = initial["hero"]
        self.click_at(x + size, y)
        tick = next_turn(initial["time"])
        for _ in range(3):
            self.press("Right")
            tick = next_turn(tick)
        self.press("g")
        self.shown("Loot")
        self.pick_from_menu("Dawn seal")
        tick = next_turn(tick)
        for _ in range(2):
            self.press("Left")
            tick = next_turn(tick)
        self.press("Left")
        self.check_sprite_ending(witness, True)

    def test_tap_the_elevated_kestrel_to_attack(self):
        from rogue_roster_package import roster_package

        self.server(scenario=roster_package(self, "kestrel", height=5), seed=42)
        player, _ = self.client()
        foe, _ = self.client(actor=3)
        self.assertIsNone(self.command(foe, {"type": "act", "action": {
            "type": "move", "direction": "up"}})["error"])
        self.assertIsNone(self.act(player, {"type": "wait"})["error"])
        witness, before = self.client(SPECTATOR_TOKEN, observe=True)
        target = next(a for a in before["state"]["observation"]["visible_actors"]
                      if a["name"] == "kestrel")
        self.assertEqual(target["position"], {"x": 1, "y": 0, "z": 1})
        player.stop()
        self.open_game("--connect", self.address, "--touch-controls")
        initial = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.picture("Field")
        x, y, step = initial["hero"]
        self.click_at(x + step, y)

        def started(frame):
            return [e["content"]["event"] for e in frame.get("history", [])
                    if e["content"].get("event", {}).get("type") == "ability_started"]

        after = self.frame(witness, started)
        self.assertEqual(len(started(after)), 1)
        self.assertEqual(started(after)[0]["ability"]["id"], "basic_melee")
        self.assertEqual(started(after)[0]["target"], target["id"])
        self.close_window()

    def test_external_server_and_spectator(self):
        self.server(scenario="two-room")
        witness, initial = self.client(SPECTATOR_TOKEN, observe=True)
        before = initial["state"]["observation"]
        self.open_game("--connect", self.address)
        self.shown("Field", lambda f: f["ready"] and f["control"])
        self.press("g")
        self.shown("Loot")
        self.press("Return")
        picked = self.shown("Field", lambda f: f["ready"] and f["pack"] == 1)
        seen = self.frame(witness, lambda frame: frame.get("state") and
                          len(frame["state"]["observation"]["inventory"]) == 1)
        after = seen["state"]["observation"]
        self.assertEqual(int(after["tick"]), picked["time"])
        self.assertEqual(before["ground_items"][0]["item"]["id"], after["inventory"][0]["id"])
        self.close_window()
        self.open_game("--connect", self.address, "--observe", token=SPECTATOR_TOKEN)
        watched = self.shown("Field", lambda f: f["ready"])
        self.assertFalse(watched["control"])
        self.press("space")
        refused = self.shown("Field", lambda f: f["notice"])
        self.assertEqual(refused["time"], watched["time"])
        self.assertNotIn("Wait", [b[0] for b in refused["buttons"]])
        self.close_window()


    def test_native_pickup_and_drop_choose_amounts_and_commit_one_ordered_batch(self):
        import sqlite3
        from contextlib import closing

        from checkpoint_payload import read_records

        # Two compatible stacks of arrows share the start with a fine stack
        # and two unidentified potions. A further potion is out of reach.
        self.server(scenario="items", seed=42)
        witness, first = self.client(observe=True)
        before = first["state"]["observation"]
        arrows = {int(i["item"]["quantity"]): i["item"]["id"]
                  for i in before["ground_items"] if i["item"]["name"] == "arrow"}
        self.assertEqual(set(arrows), {10, 5, 2})
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])

        def labels(f):
            return [b[0] for b in f["buttons"]]

        self.click("Pick up")
        self.shown("Loot")
        self.click("Choose items and amounts")
        self.shown("Gather")
        self.click("Select all")
        self.shown("Gather", lambda f: "Pick up 5 stacks" in labels(f))
        self.press("Escape")
        self.assertEqual(self.shown("Loot")["time"], start["time"])
        self.assertEqual(self.request(witness, {"type": "snapshot"})["state"]["observation"]["ground_items"],
                         before["ground_items"])
        self.click("Choose items and amounts")
        self.shown("Gather", lambda f: "Select all" in labels(f))
        self.pick_from_menu("Arrow   × 10")
        self.shown("Amount")
        self.press("2")
        self.shown("Amount", lambda f: "Select 2" in labels(f))
        self.press("Return")
        self.shown("Gather", lambda f: "Pick up 1 stack" in labels(f))
        # The public stacks may be listed in either order. Start the second
        # search at the beginning without changing the previous amount.
        for _ in range(self.scene["index"]):
            index = self.scene["index"]
            self.click("Previous")
            self.shown("Gather", lambda f, i=index: f["index"] == i - 1)
        self.pick_from_menu("Arrow   × 5")
        self.shown("Amount")
        self.click("All")
        self.shown("Amount", lambda f: "Select 5" in labels(f))
        self.click("Select 5")
        selected = self.shown("Gather", lambda f: "Pick up 2 stacks" in labels(f))
        self.assertEqual(selected["time"], start["time"])
        self.click("Pick up 2 stacks")
        taken = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"] and f["pack"] == 1)
        view = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        carried, = view["inventory"]
        self.assertEqual((carried["name"], carried["quantity"]), ("arrow", "7"))
        ground = {i["item"]["id"]: i["item"]["quantity"] for i in view["ground_items"]}
        self.assertEqual(ground[arrows[10]], "8")
        self.assertEqual(ground[arrows[2]], "2")
        self.assertNotIn(arrows[5], ground)

        self.click("Pack")
        self.shown("Pack")
        self.click("Arrow   × 7")
        self.shown("Item")
        self.click("Drop")
        self.shown("Amount")
        self.click("3")
        self.shown("Amount", lambda f: "Drop 3" in labels(f))
        self.click("Drop 3")
        dropped = self.shown("Field", lambda f: f["ready"] and f["time"] > taken["time"])
        self.assertEqual(dropped["time"] - taken["time"], taken["time"] - start["time"])
        after = self.request(witness, {"type": "snapshot"})["state"]["observation"]
        self.assertEqual([(i["id"], i["quantity"]) for i in after["inventory"]], [(carried["id"], "4")])
        self.close_window()
        self.flush_save()
        with closing(sqlite3.connect(self.save)) as db:
            actions = [r["entry"]["content"]["action"] for r in read_records(db)
                       if r["entry"]["content"]["type"] == "intention_admitted"
                       and int(r["entry"]["actor"]) == 1]
        self.assertEqual([a["type"] for a in actions], ["transfer_batch", "drop"])
        transfer = actions[0]["batch"]
        self.assertTrue(transfer["taking"])
        self.assertEqual([None if r["quantity"] is None else int(r["quantity"])
                          for r in transfer["rows"]], [2, None])
        self.assertEqual([r["target"] for r in transfer["rows"]], [{"item": 10}, {"item": 11}])
        self.assertEqual(int(actions[1]["quantity"]), 3)


if __name__ == "__main__":
    unittest.main()
