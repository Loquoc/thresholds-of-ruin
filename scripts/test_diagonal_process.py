"""Diagonal gameplay through actual native ASCII, text and headless processes."""
import os
import shutil
import sqlite3
import subprocess
import unittest

from checkpoint_payload import read_records, uncompact_history
from process_harness import (
    ProcessTestCase, SPECTATOR_TOKEN, door, inspect_save, non_graphical, package_path,
)


class DiagonalProcesses(ProcessTestCase):
    graphical = True

    def test_normal_native_keys_notes_spectator_and_resume(self):
        server = self.server()
        observer, _ = self.client(SPECTATOR_TOKEN)
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames", "--capture", os.environ.get("TOR_DIAGONAL_CAPTURE", str(self.save.parent / "diagonal.ppm"))])
        current = self.frame(window, lambda f: f.get("state") and not f["busy"])
        key = self.native_keys(window)
        for name, direction in [("y","north_west"),("n","south_east"),("u","north_east"),("b","south_west")]:
            revision = int(current["state"]["revision"])
            tick = int(current["state"]["observation"]["tick"])
            key(name, True)
            current = self.frame(window, lambda f: int(f.get("state",{}).get("revision","0")) > revision and not f["busy"])
            key(name, False)
            self.assertEqual(int(current["state"]["observation"]["tick"]), tick + 142)
            self.assertEqual(current["history"][-1]["content"]["event"]["direction"], direction)
            self.assertIsNone(current["note"])
        key("F4", True)
        note = self.frame(window, lambda f: f.get("note") == "")
        key("F4", False)
        self.assertEqual(note["state"], current["state"])
        key("Escape", True)
        self.frame(window, lambda f: f.get("note") is None)
        key("Escape", False)
        watched = self.request(observer, {"type":"snapshot"})
        self.assertSpectatorStateEqual(watched["state"], current["state"])
        self.flush_save()
        before = self.save.read_bytes()
        denied = self.act(observer, {"type":"move","direction":"north_east"})
        self.assertIsNotNone(denied["error"])
        self.assertEqual(self.save.read_bytes(),before)
        window.stop(); observer.stop(); server.stop()
        self.server()
        _, resumed = self.client(SPECTATOR_TOKEN)
        self.assertSpectatorStateEqual(resumed["state"],current["state"])
        self.assertEqual(inspect_save(self.save)["ruleset"],"interactions-v73")

    def test_diagonal_doors_corner_travel_and_rewind(self):
        self.server(wizard=True, scenario="diagonal-doors")
        wizard = self.wizard()
        observer, initial = self.client(SPECTATOR_TOKEN)
        player, _ = self.adventure()
        self.assertEqual(self.say(player,"open door"),"You open the wooden door.\n> ")
        opened = self.request(observer,{"type":"snapshot"})
        self.assertEqual(opened["state"]["observation"]["tick"],"100")
        self.assertIn("You walk northeast.",self.say(player,"ne"))
        arrived = self.request(observer,{"type":"snapshot"})
        self.assertEqual(arrived["state"]["observation"]["tick"],"384")
        self.say(player,"step sw")
        self.say(player,"step southwest")
        self.assertEqual(self.say(player,"close door"),"You close the wooden door.\n> ")
        player.stop()
        window = self.launch("tor-client-ascii",["--connect",self.address,"--report-frames"])
        self.frame(window,lambda f:f.get("state") and not f["busy"])
        key = self.native_keys(window)
        key("o",True)
        self.frame(window,lambda f:f.get("door_direction") is True)
        key("o",False)
        key("u",True)
        reopened = self.frame(window,lambda f:f.get("state",{}).get("observation",{}).get("tick")=="868" and not f["busy"])
        key("u",False)
        self.assertTrue(door(reopened)["open"])
        window.stop()
        self.wizard_command(wizard, "wall 3 3 2 0 closed")
        self.assertIsNone(self.request(wizard, {"type": "acquire_control"})["error"])
        before = self.request(observer,{"type":"snapshot"})
        self.assertIsNotNone(self.act(wizard, {"type": "move", "direction": "north_east"})["error"])
        self.assertDisclosedStateEqual(self.request(observer,{"type":"snapshot"})["state"],before["state"])
        self.wizard_command(wizard, "rewind initial")
        rewound = self.request(observer,{"type":"snapshot"})
        self.assertNotEqual(rewound["branch"],initial["branch"])
        self.assertEqual(rewound["state"]["observation"]["tick"],"0")

    @non_graphical
    def test_rotated_crossing_keeps_observer_axes(self):
        self.server(scenario="diagonal-rotated")
        player, _ = self.client()
        moved = self.act(player,{"type":"move","direction":"north_east"})
        self.assertIsNone(moved["error"])
        self.assertEqual(moved["state"]["observation"]["tick"],"142")
        # Observer east is local south after the rotated crossing.
        moved = self.act(player,{"type":"move","direction":"east"})
        self.assertIsNone(moved["error"])
        tablet = next(i for i in moved["state"]["observation"]["ground_items"] if i["item"]["name"]=="stone tablet")
        self.assertTrue(tablet["reachable"])
        self.assertEqual(moved["state"]["observation"]["tick"],"242")

    @non_graphical
    def test_hostile_squeeze_paid_move_and_source_free_replay(self):
        # The stationary Large yeti blocks the west side, with a wall to the
        # north. Southwest has a clear alternative south side. NW uses DC 12.
        cases = (
            (1, "south_west", "moved"),
            (1, "north_west", "waited"),
            (2, "north_west", "moved"),
        )
        for seed, direction, expected in cases:
            with self.subTest(seed=seed, direction=direction):
                package = self.directory / f"witness-{seed}-{direction}"
                shutil.copytree(package_path("diagonal-squeeze"), package)
                subprocess.run(
                    [self.bin / ("tor-scenario" + self.suffix), "validate", package],
                    check=True, capture_output=True, text=True, timeout=30,
                )
                self.save = self.directory / f"squeeze-{seed}-{direction}.db"
                server = self.server(scenario=package, seed=seed)
                player, start = self.client()
                result = self.act(player, {"type": "move", "direction": direction})
                self.assertIsNone(result["error"])
                # Input permission can return before the picture settles;
                # the autonomous turn can still advance between those frames.
                def settled(frame):
                    picture = (frame.get("state") or {}).get("observation")
                    return (picture is not None and picture["ready"]
                            and frame["readiness"]["admission"] and not frame["intentions"])

                if not settled(result):
                    self.frame(player, settled)
                after = self.request(player, {"type": "snapshot"})
                self.assertEqual(int(after["state"]["observation"]["tick"])
                                 - int(start["state"]["observation"]["tick"]), 178)
                self.assertIsNone(self.request(player, {"type": "save"})["error"])
                player.stop()
                server.stop()
                with sqlite3.connect(self.save) as db:
                    events = [
                        row["entry"]["content"]["event"]["type"]
                        for row in read_records(db)
                        if row["entry"]["actor"] == 1
                        and row["entry"]["content"]["type"] == "intention_started"
                    ]
                    self.assertEqual(events, [expected])
                    uncompact_history(db)
                    self.assertEqual(db.execute("SELECT count(*) FROM checkpoint").fetchone()[0], 0)
                shutil.rmtree(package)
                reopened = self.server(seed=None)
                observer, restored = self.client()
                self.assertDisclosedStateEqual(restored["state"], after["state"])
                self.assertEqual(restored["history"], after["history"])
                observer.stop()
                reopened.stop()

    def test_native_diagonal_distinguishes_failed_squeeze_from_step(self):
        cases = (
            (1, "b", "south_west", (-1, 0), (0, -1)),
            (1, "y", "north_west", (-1, 0), (-1, 0)),
            (2, "y", "north_west", (-1, 0), (0, 1)),
        )

        def view(frame):
            return frame["state"]["observation"]

        def yeti_position(frame):
            position = next(actor["position"] for actor in view(frame)["visible_actors"]
                            if actor["name"] == "yeti")
            self.assertEqual(position["z"], 0)
            return position["x"], position["y"]

        for seed, key, direction, initial_position, settled_position in cases:
            with self.subTest(seed=seed, direction=direction):
                self.save = self.directory / f"native-{seed}-{direction}.db"
                server = self.server(scenario="diagonal-squeeze", seed=seed)
                window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
                try:
                    initial = self.ascii_frame(window, lambda f: f.get("state")
                        and f["observation_current"] and f["character_ready"]
                        and f["can_admit_intention"] and not f["busy"])
                    self.assertEqual(yeti_position(initial), initial_position)
                    after = self.native_press(window, self.native_keys(window), key, direction,
                                              wait_for_ready=True, wait_for_admission=True)
                    self.assertTrue(after["observation_current"])
                    self.assertGreater(int(after["state"]["revision"]), int(initial["state"]["revision"]))
                    self.assertEqual(int(view(after)["tick"]) - int(view(initial)["tick"]), 178)
                    self.assertEqual(yeti_position(after), settled_position)
                finally:
                    # No save command should be issued while switching fixtures.
                    window.stop(save=False)
                    server.stop(save=False)

    def test_native_stair_bindings_do_not_also_wait(self):
        self.server(scenario="diagonal-stairs")
        window = self.launch("tor-client-ascii",["--connect",self.address,"--report-frames"])
        self.frame(window,lambda f:f.get("state") and not f["busy"])
        observer, _ = self.client(SPECTATOR_TOKEN)
        key = self.native_keys(window)
        for name, direction, tick in [("comma","up",100),("period","down",200)]:
            key("Shift_L",True)
            key(name,True)
            current = self.frame(window,lambda f:f.get("state",{}).get("observation",{}).get("tick")==str(tick) and not f["busy"])
            key(name,False)
            key("Shift_L",False)
            self.assertEqual(current["history"][-1]["content"]["event"]["direction"],direction)
        watched = self.request(observer,{"type":"snapshot"})
        self.assertEqual(watched["state"]["observation"]["tick"],"200")
        self.assertFalse(any(h["content"].get("event",{}).get("type")=="waited" for h in watched["history"]))


if __name__ == "__main__":
    unittest.main()
