"""Motion checks for the frames presented by the actual sprite client."""
from process_harness import SPECTATOR_TOKEN
from test_capture_process import png_rgb


class TravelCases:
    def travel_pictures(self):
        # The client flushes its asynchronous PNG writer during a clean close.
        shots = sorted(self.probe.glob("trace-*.png"))
        self.assertTrue(shots, "no presented field frames")
        for shot in shots:
            yield png_rgb(shot.read_bytes())

    def check_motion(self, positions, start, steps, tile):
        # Allow repeated pictures, high refresh rates and variable frame times.
        # Every cell must include actual forward travel BETWEEN its endpoints.
        covered = [start - x for x in positions]
        self.assertEqual((covered[0], covered[-1]), (0, steps * tile), covered)
        for a, b in zip(covered, covered[1:]):
            self.assertLessEqual(a, b, covered)
            self.assertLessEqual(b - a, tile // 2, covered)
        for n in range(steps):
            between = {x for x in covered if n * tile < x < (n + 1) * tile}
            self.assertGreaterEqual(len(between), 2, (n, covered))
            self.assertTrue(any(tile // 8 <= x - n * tile <= 7 * tile // 8 for x in between),
                            (n, covered))

    def test_map_walk_reaches_the_far_wall_among_moving_creatures(self):
        self.menagerie_walk(7, "arrived", 12, None)

    def test_map_walk_explains_a_blocker_after_the_last_step(self):
        # A jabberwock wanders into the third square on this seed.
        self.menagerie_walk(42, "blocked", 2, "Your path is blocked.")

    def menagerie_walk(self, seed, phase, steps, notice):
        from itertools import groupby

        self.server(scenario="peaceful-menagerie", seed=seed)
        observer, first = self.client(SPECTATOR_TOKEN, observe=True)
        destination, = [cell["key"] for cell in first["state"]["observation"]["visible_cells"]
                        if cell["position"] == {"x": -3, "y": -12, "z": 0}]
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertEqual(start["actors"], 27)
        self.click("Map")
        atlas = self.shown("Map")
        x, y, tile = atlas["hero"]
        # Undo the physical pixel rounding before scaling twelve squares
        # on a high-DPI screen. The avatar and map share the same lens.
        width, height = atlas["window"]
        w, h = atlas["size"]
        logical = (tile * w + width - 1) // width
        self.click_at(x - round(3 * logical * width / w), y - round(12 * logical * height / h))
        self.assertEqual(self.shown("Inspect")["time"], start["time"])
        self.pick_from_menu("Go here")
        walking = []

        def settled(frame):
            if frame["pose"] == "walk":
                walking.append(frame["phase"])
            return frame["ready"] and frame["time"] > start["time"] and frame["pose"] == "idle"

        finish = self.shown("Field", settled)
        report = self.frame(observer, lambda f: f.get("travel") and f["travel"]["phase"] != "active")
        self.picture("Field")
        self.close_window()
        self.assertEqual(report["travel"]["destination"], destination)
        self.assertEqual(report["travel"]["phase"], phase)
        self.assertEqual(int(report["travel"]["completed_steps"]), steps)
        # Each stride has four poses. Consecutive feet use opposite halves.
        strides = [set(poses) for _, poses in groupby(walking, key=lambda p: p // 4)]
        self.assertEqual(len(strides), steps, walking)
        self.assertTrue(all(len(poses) >= 2 for poses in strides), walking)
        self.assertEqual(finish["notice"], notice)

    def test_every_step_scrolls_the_arch_on_the_way_to_the_tablet(self):
        self.server(scenario="two-room", seed=42)
        witness, first = self.client(SPECTATOR_TOKEN, observe=True)
        tablet, = [row for row in first["state"]["observation"]["ground_items"]
                   if row["item"]["name"] == "stone tablet"]
        self.assertEqual(tablet["position"], {"x": 7, "y": 0, "z": 0})
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700",
                       trace=True)
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        x, y, stride = start["hero"]
        self.click_at(x + 7 * stride, y)
        self.shown("Field", lambda f: f["ready"] and f["pack"] == 1)
        seen = self.request(witness, {"type": "snapshot"})
        self.assertEqual(seen["travel"]["phase"], "arrived")
        self.assertEqual(seen["travel"]["completed_steps"], "7")
        self.assertEqual([i["id"] for i in seen["state"]["observation"]["inventory"]],
                         [tablet["item"]["id"]])
        self.close_window()

        # The arch is four tiles east of the starting hero, then three west.
        # The two edges have different glints. At least one remains visible
        # while the hero is passing through the doorway between regions.
        tile = 64  # default touch zoom in logical pixels
        left = bytes.fromhex("111221111221e5d5aee5d5ae")
        right = bytes.fromhex("69758b69758b8e98a08e98a0111221111221")
        arch = []
        for w, h, rgb in self.travel_pictures():
            row = 3 * w * (h // 2 - 16)
            strip = rgb[row:row + 3 * w]
            a, b = strip.find(left), strip.find(right)
            self.assertTrue(a >= 0 or b >= 0, ("arch not visible", len(arch), arch[-3:]))
            arch.append((a // 3 + 30 if a >= 0 else b // 3 - 24) - w // 2)
            if a >= 0 and b >= 0:
                self.assertEqual(b - a, 3 * 54, "the arch changed width")
        self.check_motion(arch, 4 * tile, 7, tile)

    def test_the_kestrel_flies_through_each_square_while_the_player_waits(self):
        from test_rogue_perception_process import perception_package

        # A second real player drives a single hostile bird. The camera is
        # stationary, so its red marker must move with the actual sprite.
        package = perception_package(self, "kestrel", "sprite-travel", distance=4, turn_ticks=100)
        self.server(scenario=package, character=1, seed=42)
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700",
                       trace=True)
        first = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.assertEqual(first["time"], 0)
        bird, _ = self.client(actor=3)
        witness, initial = self.client(SPECTATOR_TOKEN, observe=True, actor=1)

        def kestrel(frame):
            return next(a for a in frame["state"]["observation"]["visible_actors"]
                        if a["name"] == "kestrel")

        target = kestrel(initial)
        self.assertEqual(target["position"], {"x": 4, "y": 0, "z": 0})
        for turn in range(1, 4):
            reply = self.command(bird, {"type": "act", "action": {"type": "move", "direction": "west"}})
            self.assertIsNone(reply["error"])
            self.press("space")
            self.shown("Field", lambda f: f["ready"] and f["time"] == turn * 100)
            after = kestrel(self.request(witness, {"type": "snapshot"}))
            self.assertEqual(after["id"], target["id"])
            self.assertEqual(after["position"], {"x": 4 - turn, "y": 0, "z": 0})
        self.close_window()

        tile = 64
        centers = []
        for w, h, rgb in self.travel_pictures():
            rim = bytes.fromhex("ff8871")
            pixels = []
            for y in range(h // 2 - tile, h // 2):
                base = 3 * (w * y + w // 2)
                row = rgb[base:base + 3 * tile * 5]
                if rim in row:
                    pixels.extend((row.find(rim) // 3, row.rfind(rim) // 3))
            self.assertTrue(pixels, ("kestrel missing", len(centers), centers[-3:]))
            self.assertEqual(max(pixels) - min(pixels), 14)
            # Threat badge centre is nine pixels from the right of the sprite.
            centers.append((max(pixels) + min(pixels)) // 2 - (tile // 2 - 9))
        self.check_motion(centers, 4 * tile, 3, tile)

    def test_the_camp_pillar_follows_a_diagonal_step_and_a_turn(self):
        # The food is one west and two north of camp. Watch the stone pillar at
        # camp to distinguish the two real steps from cutting the corner.
        self.open_game("--scenario", "sunken-wilds", "--seed", "7",
                       "--touch-controls", "--size", "1120x728", trace=True)
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        x, y, stride = start["hero"]
        self.click_at(x - stride, y - 2 * stride)
        self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
        self.close_window()

        # At the default touch zoom, the stone pillar three east and two
        # north has a thin sunlit cap. Lighting varies as the hero moves.
        tile = 64
        positions = []
        for w, h, rgb in self.travel_pictures():
            left, top = w // 2 + 2 * tile, h // 2 - 3 * tile
            corner = None
            for y in range(top, h // 2):
                row = 3 * (y * w + left)
                run = 0
                for i in range(row, row + 3 * 3 * tile, 3):
                    r, g, b = rgb[i:i + 3]
                    run = run + 1 if r > 125 and r - g > 6 and g - b > 12 else 0
                    if run == tile // 2:
                        corner = (left + (i - row) // 3 - run + 1, y)
                        break
                if corner:
                    break
            self.assertIsNotNone(corner, ("missing pillar", len(positions), positions[-3:]))
            x, y = corner
            # At rest the cap starts two pixels inside the tile edges.
            positions.append((x - (w // 2 + 5 * tile // 2 + 2),
                              y - (h // 2 - 5 * tile // 2 + 2)))
        self.check_motion([-y for x, y in positions], 0, 2, tile)
        self.check_motion([-x for x, y in positions], 0, 1, tile)
        diagonal_first = all(x == min(y, tile) for x, y in positions)
        diagonal_last = all(x == max(0, y - tile) for x, y in positions)
        self.assertTrue(diagonal_first or diagonal_last, positions)

    def test_scrolling_under_an_idle_mouse_does_not_replace_the_pickup_card(self):
        self.open_game("--scenario", "sunken-wilds", "--seed", "7",
                       "--touch-controls", "--size", "1120x728")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        x, y, stride = start["hero"]
        food = (x - stride, y - 2 * stride)
        with self.pointer_at(*food):
            self.click_at(*food)
            landed = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
            self.assertIsNone(landed["glance"], "the mouse has not moved since the click")
            self.assertEqual(landed["guidance"], "pickup")
            # New movement should still allow a look without a turn.
            with self.pointer_at(x + stride, y):
                self.picture("Field")
                self.assertEqual(self.scene["glance"][0], "terrain")
                self.assertEqual(self.scene["time"], landed["time"])
        self.close_window()
