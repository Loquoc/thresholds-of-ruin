"""Touch the Windows game surface and check what the player sees."""
from contextlib import contextmanager
import ctypes
from ctypes import wintypes as win
import json
import os
import time
import unittest


class PointerInfo(ctypes.Structure):
    _fields_ = [
        ("kind", win.DWORD), ("id", win.DWORD), ("frame", win.DWORD),
        ("flags", win.DWORD), ("source", win.HANDLE), ("window", win.HWND),
        ("position", win.POINT), ("himetric", win.POINT), ("raw", win.POINT),
        ("raw_himetric", win.POINT), ("time", win.DWORD), ("history", win.DWORD),
        ("data", ctypes.c_int32), ("keys", win.DWORD),
        ("counter", ctypes.c_uint64), ("button", win.DWORD),
    ]


class TouchInfo(ctypes.Structure):
    _fields_ = [
        ("pointer", PointerInfo), ("flags", win.DWORD), ("mask", win.DWORD),
        ("contact", win.RECT), ("raw", win.RECT), ("orientation", win.DWORD),
        ("pressure", win.DWORD),
    ]


class TouchCases:
    @contextmanager
    def finger_on(self, x, y, seconds):
        """Bracket a contact. A capture inside the block precedes the lift."""
        with self.pointer_at(x, y) as user:
            handle = self._native_window(self.window_client)
            point = win.POINT()
            self.assertTrue(user.GetCursorPos(ctypes.byref(point)))
            user.GetForegroundWindow.restype = win.HWND
            self.assertEqual(user.GetForegroundWindow(), handle)
            user.InjectTouchInput.argtypes = [win.UINT, ctypes.POINTER(TouchInfo)]
            if not getattr(self, "_touch_ready", False):
                if not user.InitializeTouchInjection(2, 3):  # use pointer ID 1, no feedback
                    raise ctypes.WinError(ctypes.get_last_error())
                self._touch_ready = True
            finger = TouchInfo()
            finger.pointer.kind = 2  # PT_TOUCH
            finger.pointer.id = 1
            finger.pointer.position = point
            finger.mask = 1  # TOUCH_MASK_CONTACTAREA
            finger.contact = win.RECT(point.x - 2, point.y - 2, point.x + 2, point.y + 2)

            def send(flags):
                finger.pointer.flags = flags
                if not user.InjectTouchInput(1, ctypes.byref(finger)):
                    raise ctypes.WinError(ctypes.get_last_error())

            time.sleep(0.08)
            self.assertEqual(user.WindowFromPoint(point), handle)
            send(0x10006)  # DOWN | INRANGE | INCONTACT
            try:
                until = time.monotonic() + seconds
                while time.monotonic() < until:
                    time.sleep(0.026)
                    self.assertEqual(user.GetForegroundWindow(), handle)
                    self.assertEqual(user.WindowFromPoint(point), handle)
                    send(0x20006)  # UPDATE | INRANGE | INCONTACT
                yield
            finally:
                time.sleep(0.018)
                send(0x40000)  # UP

    @unittest.skipUnless(os.name == "nt", "Uses Windows touch contacts")
    def test_a_finger_previews_the_creature_even_after_choosing_a_different_tile(self):
        self.open_range("--touch-controls")
        self.click("Look")
        self.shown("Field", lambda f: f["aiming"])
        self.press("Right")
        self.shown("Field", lambda f: f["aiming"] and f["glance"] and f["glance"][0] == "terrain")
        with self.finger_on(*self.aquator, 0.625):
            self.picture("Field")
            self.assertIsNotNone(self.scene["glance"])
            self.assertEqual(self.scene["glance"][0], "creature")
        self.shown("Inspect")
        self.assertIn("Shoot", [b[0] for b in self.scene["buttons"]])
        self.press("Escape")
        self.free_range_choice()
        with self.finger_on(*self.aquator, 0.09):
            pass
        self.expect_arrow({"arrow": 5})
        self.close_range(["rogue.launch"])

    @unittest.skipUnless(os.name == "nt", "Uses Windows touch contacts")
    def test_mouse_motion_during_touch_suppression_sets_the_next_click_position(self):
        self.open_range("--touch-controls")
        look = next(b[1:] for b in self.scene["buttons"] if b[0] == "Look")
        with self.finger_on(*look, 0.09):
            pass
        # Move immediately after lifting, then click without a second move.
        with self.pointer_at(*self.aquator) as user:
            self.shown("Field", lambda f: f["aiming"])
            time.sleep(0.7)
            handle = self._native_window(self.window_client)
            point = win.POINT()
            self.assertTrue(user.GetCursorPos(ctypes.byref(point)))
            self.assertEqual(user.WindowFromPoint(point), handle)
            user.GetForegroundWindow.restype = win.HWND
            self.assertEqual(user.GetForegroundWindow(), handle)
            user.mouse_event(2, 0, 0, 0, 0)
            time.sleep(0.06)
            user.mouse_event(4, 0, 0, 0, 0)
            time.sleep(0.05)
        self.press("F12")
        capture = self.window_client.until(lambda line: line.startswith("{") and
                                           json.loads(line).get("capture"), seconds=30,
                                           include_transcript=False)
        frame = json.loads(capture)["frame"]
        self.assertEqual(frame["page"], "Inspect")
        self.assertIn("Shoot", [b[0] for b in frame["buttons"]])
        self.press("Escape")
        self.free_range_choice()
        self.close_range([])
