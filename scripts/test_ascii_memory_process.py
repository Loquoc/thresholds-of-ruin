"""Native ASCII remembered map, using only server-disclosed appearances."""
import json
import os
import shutil
import subprocess
from pathlib import Path
import unittest

from process_harness import ProcessTestCase, ROOT, TOKEN, SPECTATOR_TOKEN, read_capture


class AsciiMemoryProcesses(ProcessTestCase):
    graphical = True

    def test_native_physical_classes_hide_identity_and_draw_unknown_potions(self):
        server = self.server(scenario="items")
        window, frame = self.window()
        items = [entry["item"] for entry in frame["state"]["observation"]["ground_items"]]
        potions = [item for item in items if item["class"] == "potion"]
        self.assertEqual(len(potions), 3)
        self.assertTrue(all(not item["identified"] and item["name"] == "red potion" for item in potions))
        self.assertNotIn("potion of healing", json.dumps(frame["state"]))
        self.assertNotIn("potion of poison", json.dumps(frame["state"]))
        self.assertEqual(self.tile(frame, 2)["glyph"], "!")
        self.assertTrue(any(item["class"] == "weapon" for item in items))
        self.flush_save()
        window.stop()
        server.stop()
        self.server()
        _, resumed = self.window()
        self.assertEqual(resumed["state"]["observation"]["ground_items"], frame["state"]["observation"]["ground_items"])
        self.assertEqual(self.tile(resumed, 2)["glyph"], "!")

    def window(self, token=TOKEN):
        self.capture = self.save.parent / "memory.ppm"
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--automation", "--capture", self.capture], token=token)
        return window, self.frame(window, lambda f: f.get("state") and not f["busy"])

    def tile(self, frame, x, y=0, z=0):
        return next(t for t in frame["map_tiles"] if t["position"] == {"x":x,"y":y,"z":z})

    def test_normal_occlusion_movement_pickup_refresh_and_fresh_resume(self):
        server = self.server()
        observer, _ = self.client(SPECTATOR_TOKEN)
        window, _ = self.window()
        # Input acknowledgement can precede the authoritative admission update.
        # This sequential fixture must settle each action before the next key.
        for _ in range(3): self.key(window, "right", wait_for_admission=True)
        self.key(window, "close_door", wait_for_admission=True)
        closed = self.key(window, "right", wait_for_admission=True)
        remembered = self.tile(closed,4)
        self.assertEqual(remembered["glyph"],"(")
        self.assertTrue(remembered["remembered"])
        self.assertEqual(remembered["color"],0x626262)
        # Verify the actual presented pixels, not only the diagnostic model.
        pixels = read_capture(self.capture).split(b"\n",3)[3]
        cx,cy = remembered["center"]
        colors = [pixels[(y*1200+x)*3:(y*1200+x)*3+3]
                  for y in range(cy-4,cy+4) for x in range(cx-4,cx+4)]
        self.assertIn(bytes([98,98,98]),colors)
        if os.environ.get("TOR_MEMORY_CAPTURE"):
            Path(os.environ["TOR_MEMORY_CAPTURE"]).write_bytes(read_capture(self.capture))
        self.assertNotIn("stone tablet",json.dumps(closed["state"]))
        self.assertSpectatorStateEqual(self.request(observer,{"type":"snapshot"})["state"],closed["state"])
        shifted = self.key(window, "left", wait_for_admission=True)
        self.assertTrue(self.tile(shifted,5)["remembered"])
        self.assertEqual(self.tile(shifted,5)["glyph"],"(")
        self.key(window, "right", wait_for_admission=True)
        self.key(window, "open_door", wait_for_admission=True)
        opened = self.key(window, "right", wait_for_admission=True)
        self.assertFalse(self.tile(opened,4)["remembered"])
        for _ in range(4): self.key(window, "right", wait_for_admission=True)
        self.key(window, "pickup", wait_for_admission=True)
        for _ in range(4): self.key(window, "left", wait_for_admission=True)
        self.key(window, "close_door", wait_for_admission=True)
        refreshed = self.key(window, "right", wait_for_admission=True)
        self.assertEqual(self.tile(refreshed,4)["glyph"],".")
        self.assertTrue(self.tile(refreshed,4)["remembered"])
        self.ascii_save_and_close(window, wait_for_admission=True)
        window.child.wait(timeout=10)
        observer.stop(); server.stop()
        self.server()
        window, resumed = self.window()
        restored_position = {"x": 4, "y": 0, "z": 0}
        def restored_memory(frame):
            return any(tile["position"] == restored_position and tile["remembered"]
                       for tile in frame["map_tiles"])
        if not restored_memory(resumed):
            resumed = self.frame(window, restored_memory)
        self.assertDisclosedStateEqual(resumed["state"], refreshed["state"])
        restored = self.tile(resumed, 4)
        self.assertEqual(restored["glyph"], ".")
        self.assertEqual(restored["color"], 0x626262)
        self.assertNotIn(restored_position, [
            cell["position"] for cell in resumed["state"]["observation"]["visible_cells"]
        ])
        pixels = read_capture(self.capture).split(b"\n", 3)[3]
        cx, cy = restored["center"]
        colors = [pixels[(y * 1200 + x) * 3:(y * 1200 + x) * 3 + 3]
                  for y in range(cy - 4, cy + 4) for x in range(cx - 4, cx + 4)]
        self.assertIn(bytes([98, 98, 98]), colors)

    def test_reopen_projects_known_room_through_offscreen_corridor(self):
        # The west and east halls meet eight rows below the viewport.
        package = self.directory / "returning-room"
        shutil.copytree(ROOT / "scenarios/tests/paired-stairs", package,
                        ignore=shutil.ignore_patterns(".compiled"))
        walls = [[x, y, 0] for x in range(1, 6) for y in range(24)]
        (package / "regions/1.toml").write_text(
            'id = 1\nname = "Folded hall"\nsize = [7, 25, 1]\nchamber = true\n'
            'anchors = { stair = [0, 16, 0] }\n'
            f'walls = {json.dumps(walls)}\n', encoding="utf-8", newline="\n")
        checked = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                 capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(checked.returncode, 0, checked.stderr)
        self.server(scenario=package)
        player, initial = self.client(omit_memory=True)
        start = next(cell["key"] for cell in initial["state"]["observation"]["visible_cells"]
                     if cell["position"] == {"x": 0, "y": 0, "z": 0})
        for direction in ["south"] * 8 + ["east"] * 6 + ["north"] * 24:
            self.assertIsNone(self.act(player, {"type": "move", "direction": direction})["error"])
        player.stop()
        window, frame = self.window()
        if not frame["map_hydration"]["complete"]:
            frame = self.frame(window, lambda f: f.get("map_hydration", {}).get("complete"))
        self.assertNotIn(start, [cell["key"] for cell in frame["state"]["observation"]["visible_cells"]])
        self.assertIn({"x": -6, "y": 16, "z": 0},
                      [tile["position"] for tile in frame["map_tiles"] if tile["remembered"]])
        self.assertEqual(self.tile(frame, -6, 16)["glyph"], ">")

    def test_native_run_draws_a_known_wall_on_the_first_returning_frame(self):
        source = self.directory / "wide-memory-chamber"
        shutil.copytree(ROOT / "scenarios/two-room", source, ignore=shutil.ignore_patterns(".compiled"))
        manifest = source / "scenario.toml"
        manifest.write_text(manifest.read_text(encoding="utf-8").replace('id = "two-room"',
                                                                         'id = "wide-memory-chamber"'),
                            encoding="utf-8")
        (source / "regions/1.toml").write_text("""
id = 1
name = "Wide memory chamber"
size = [24, 5, 2]
chamber = true
gravity = [0, 0, -1]
anchors = { start = [2, 2, 0], east = [23, 2, 0] }
walls = [[2, 1, 0], [2, 1, 1]]
portals = [{ at = [23, 2, 0], direction = "east", to = "2/west", height = 2 }]
""", encoding="utf-8")
        (source / "regions/2.toml").write_text("""
id = 2
name = "Far hall"
size = [22, 5, 2]
chamber = true
gravity = [0, 0, -1]
anchors = { west = [0, 2, 0] }
portals = [{ at = [0, 2, 0], direction = "west", to = "1/east", height = 2 }]
""", encoding="utf-8")
        checked = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", source],
                                 capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        self.server(scenario=source, seed=42)
        window, initial = self.window()
        self.assertEqual(self.tile(initial, 0, -1)["glyph"], "#")
        self.assertFalse(self.tile(initial, 0, -1)["remembered"])

        def tick(frame):
            return int(frame["state"]["observation"]["tick"])

        initial_tick = tick(initial)
        # Issue a single run. The target wall is gone from the viewport for
        # the final 12 steps; it cannot move back in until we retrace the path.
        outbound = self.key(window, "run_right", wait_for_admission=True)
        if outbound["screen"]["running"] is not None:
            outbound = self.ascii_frame(window, lambda f: f["screen"]["running"] is None)
        self.assertEqual(tick(outbound) - initial_tick, 4300)

        window.write(json.dumps({"type": "key", "key": "run_left"}))
        boundary_tick = tick(outbound) + 1200
        # No readiness filter: the very first canvas with the new viewport
        # counts, even if its input has not settled yet.
        first = self.ascii_frame(window, lambda frame:
                                 frame.get("state") is not None and tick(frame) >= boundary_tick)
        self.assertEqual(tick(first), boundary_tick, "the first viewport boundary must be presented")
        self.assertEqual(first["screen"]["running"], "west")
        wall = self.tile(first, -31, -1)
        self.assertEqual(wall["glyph"], "#")
        self.assertTrue(wall["remembered"], "the square is not directly visible on first return")
        stopped = self.key(window, "escape", wait_for_simulation=False)
        self.assertIsNone(stopped["screen"]["running"])
        distance = 43 - (tick(stopped) - tick(outbound)) // 100
        self.assertTrue(self.tile(stopped, -distance, -1)["remembered"])

    def test_rotated_crossing_keeps_item_aligned_and_rewind_clears_chart(self):
        self.server(wizard=True, scenario="ascii-memory-rotated")
        wizard = self.wizard()
        window, initial = self.window()
        self.assertEqual(self.tile(initial,-1)["glyph"],"(")
        self.key(window,"right",wait_for_admission=True)
        self.key(window,"right",wait_for_admission=True)
        self.key(window,"close_door")
        hidden = self.key(window,"left",wait_for_admission=True)
        self.assertEqual(self.tile(hidden,-3)["glyph"],"(")
        self.assertTrue(self.tile(hidden,-3)["remembered"])
        self.wizard_command(wizard, "rewind initial")
        rewound = self.frame(window,lambda f:f.get("branch") != hidden["branch"])
        self.assertFalse(any(t["remembered"] for t in rewound["map_tiles"]))

    def test_spectator_hides_unseen_actor_but_retains_item_and_ignores_hidden_changes(self):
        self.server(wizard=True, scenario="ascii-memory-actors")
        wizard = self.wizard()
        window, initial = self.window(SPECTATOR_TOKEN)
        self.assertEqual(self.tile(initial,4)["glyph"],"&")
        self.wizard_command(wizard, "wall 3 2 0 0 closed")
        hidden = self.frame(window,lambda f:int(f.get("state",{}).get("revision","0"))>int(initial["state"]["revision"]))
        self.assertEqual(self.tile(hidden,4)["glyph"],"(")
        self.assertTrue(self.tile(hidden,4)["remembered"])
        self.assertFalse(any(t["glyph"] == "&" for t in hidden["map_tiles"]))
        self.wizard_command(wizard, "item token 3 3 0 0")
        stale = self.frame(window,lambda f:int(f.get("state",{}).get("revision","0"))>int(hidden["state"]["revision"]))
        self.assertEqual(self.tile(stale,3)["glyph"],".")
        self.assertTrue(self.tile(stale,3)["remembered"])
        # Snapshot refresh cannot disclose the hidden new token.
        self.wizard_command(wizard, "wall 3 2 0 0 open")
        seen = self.frame(window,lambda f:int(f.get("state",{}).get("revision","0"))>=int(hidden["state"]["revision"])+2)
        self.assertEqual(self.tile(seen,3)["glyph"],"(")
        self.assertFalse(self.tile(seen,3)["remembered"])
        self.assertEqual(self.tile(seen,4)["glyph"],"&")


if __name__ == "__main__":
    unittest.main()
