"""Motion checks for the frames presented by the actual sprite client."""
import json
import shutil
import subprocess

from process_harness import ROOT, SPECTATOR_TOKEN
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

    def folded_hall(self, *, local):
        # Transpose the ASCII map-memory fixture so the entire return route
        # fits the ordinary chart (31 cells either way horizontally, 16
        # vertically). Neither bend is visible at the start of the return.
        package = self.directory / "returning-room"
        shutil.copytree(ROOT / "scenarios/tests/paired-stairs", package,
                        ignore=shutil.ignore_patterns(".compiled"))
        walls = [[x, y, 0] for x in range(24) for y in range(1, 6)]
        (package / "regions/1.toml").write_text(
            'id = 1\nname = "Folded hall"\nsize = [25, 7, 1]\nchamber = true\n'
            'anchors = { stair = [16, 0, 0] }\n'
            f'walls = {json.dumps(walls)}\n', encoding="utf-8", newline="\n")
        checked = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                 capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(checked.returncode, 0, checked.stderr)
        if local:
            self.save = self.directory / "saves" / "game-42-0" / "game.db"
            self.save.parent.mkdir(parents=True)
        server = self.server(scenario=package, seed=42)
        player, initial = self.client(omit_memory=True)
        stair, = [cell["key"] for cell in initial["state"]["observation"]["visible_cells"]
                  if cell.get("stairs_down")]
        for direction in ["east"] * 8 + ["south"] * 6 + ["west"] * 24:
            self.assertIsNone(self.act(player, {"type": "move", "direction": direction})["error"])
        far = self.request(player, {"type": "snapshot"})
        self.assertIsNone(far["error"])
        self.assertNotIn(stair, [cell["key"] for cell in far["state"]["observation"]["visible_cells"]])
        self.flush_save()
        player.stop()
        if local:
            # Seed the same slot that Continue will open, using the actual
            # saved journal and the exact package that produced it.
            server.stop()
            launch = {"scenario": "paired-stairs", "scenario_path": str(package.resolve()),
                      "seed": 42, "created": 0}
            self.save.with_name("launch.json").write_text(json.dumps(launch), encoding="utf-8")
        return stair

    def walk_to_known_stairs(self):
        start = self.shown("Field", lambda f: f["ready"] and f["control"] and f["trail"]["stair"])
        self.click("Map")
        self.shown("Map")
        self.click("Known stairs")
        self.shown("Stairs")
        self.pick_from_menu("Stairs down")
        self.shown("Inspect")
        self.pick_from_menu("Go here")
        frames = [start["trail"]]

        def settled(frame):
            frames.append(frame["trail"])
            return frame["ready"] and frame["time"] > start["time"] and frame["pose"] == "idle"

        self.shown("Field", settled)
        return frames

    def test_long_return_lights_both_bends_and_walks_the_last_cells(self):
        stair = self.folded_hall(local=False)
        observer, first = self.client(SPECTATOR_TOKEN, observe=True, omit_memory=True)
        self.assertNotIn(stair, [cell["key"] for cell in first["state"]["observation"]["visible_cells"]])
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700",
                       trace_path=True)
        frames = self.walk_to_known_stairs()
        steps = []

        def arrived(frame):
            body = (frame.get("message") or {}).get("update", {}).get("body", {})
            if body.get("type") == "outcome":
                steps.extend(fact["event"]["direction"] for fact in body["facts"]["facts"]
                             if fact["kind"] == "own_action" and fact["event"]["type"] == "moved")
            return frame.get("travel") and frame["travel"]["phase"] != "active"

        trip = self.frame(observer, arrived)["travel"]
        self.close_window()
        self.assertEqual((trip["destination"], trip["phase"]), (stair, "arrived"))
        self.assertEqual(len(steps), int(trip["completed_steps"]))
        self.check_folded_hall(frames, steps, live=False)

    def test_resumed_long_return_reveals_each_bend_during_travel(self):
        from contextlib import closing
        import sqlite3
        from checkpoint_payload import read_records

        stair = self.folded_hall(local=True)
        self.open_game("--touch-controls", "--size", "1120x700", trace_path=True)
        self.shown("Title")
        self.click("Continue")
        frames = self.walk_to_known_stairs()
        self.close_window()
        with closing(sqlite3.connect(self.save)) as db:
            entries = [row["entry"] for row in read_records(db)]
        journey, = [e for e in entries if e["content"]["type"] == "travel"]
        self.assertEqual(journey["content"]["destination"], stair)
        admissions = [e for e in entries if e["content"]["type"] == "travel_intention_admitted"]
        self.assertEqual([e["content"]["step"] for e in admissions], list(range(1, 37)))
        self.assertEqual({e["content"]["journey"] for e in admissions}, {journey["id"]})
        ids = {e["id"] for e in admissions}
        executions = [e["content"] for e in entries if e["content"]["type"] == "intention_started"
                      and e["content"]["admission"] in ids]
        self.assertEqual([e["admission"] for e in executions], [e["id"] for e in admissions])
        self.assertEqual({e["event"]["type"] for e in executions}, {"moved"})
        self.check_folded_hall(frames, [e["action"]["direction"] for e in executions], live=True)

    def check_folded_hall(self, frames, steps, *, live):
        self.assertEqual(steps, ["east"] * 23 + ["north_east"] + ["north"] * 4
                         + ["north_west"] + ["west"] * 7)
        # Every offset in this U belongs to just one path distance.
        tile = frames[0]["size"]
        x, y = 0, 6 * tile
        route = {(x, y): 0}
        directions = {"east": (1, 0), "north_east": (1, -1), "north": (0, -1),
                      "north_west": (-1, -1), "west": (-1, 0)}
        for step in steps:
            dx, dy = directions[step]
            for _ in range(tile):
                x, y = x + dx, y + dy
                route[x, y] = len(route)
        self.assertEqual((x, y), (16 * tile, 0))

        # Each floor square is concealed behind a bend. Compare its own dim
        # map memory to the presented pixels as we approach, before the hero
        # covers it. The first 160 PNG captures alone would miss both turns.
        lights = {(24, 3): [], (21, 0): []}
        distances = []
        for frame in frames:
            self.assertEqual(frame["size"], tile)
            if frame["stair"] is None:
                # Don't invent intermediate positions during map hydration.
                continue
            sx, sy = frame["stair"]
            hx, hy = frame["hero"]
            position = hx - sx + 16 * tile, hy - sy
            self.assertTrue(position in route, ("off the disclosed path", position, distances[-3:]))
            at = route[position]
            distances.append(at)
            for x, y, seen, luma in frame["samples"]:
                point = x - sx + 16 * tile, y - sy
                key = point[0] // tile, point[1] // tile
                if key in lights:
                    self.assertEqual(point, (key[0] * tile, key[1] * tile))
                    lights[key].append((route[point] - at, seen, luma))
        self.assertTrue(distances, "lost the stair landmark throughout travel")
        self.check_motion([-d for d in distances], 0, len(steps), tile)
        for point, samples in lights.items():
            dim = [luma for gap, seen, luma in samples if 4 * tile <= gap <= 5 * tile and not seen]
            # A remote server can advance through both bends between
            # pictures. Its mapped floor should brighten near the camera,
            # but only the local host promises a fresh view on every step.
            lit = [luma for gap, seen, luma in samples
                   if tile <= gap <= 2 * tile and (seen or not live)]
            self.assertTrue(dim and lit, ("late or missing reveal", point, samples))
            self.assertGreater(max(lit), min(dim) + 5, ("no on-screen lighting change", point, dim, lit))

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

    def test_resumed_fetch_takes_the_tablet_after_one_step(self):
        self.resumed_tablet_fetch(1)

    def test_resumed_fetch_takes_the_tablet_after_crossing_the_arch(self):
        self.resumed_tablet_fetch(7)

    def resumed_tablet_fetch(self, distance):
        import sqlite3
        from contextlib import closing

        from checkpoint_payload import read_records

        self.save = self.directory / "saves" / "game-42-0" / "game.db"
        self.save.parent.mkdir(parents=True)
        package = ROOT / "scenarios" / "two-room"
        server = self.server(scenario=package, seed=42)
        owner, _ = self.client(omit_memory=True)
        approach = 7 - distance
        for _ in range(approach):
            self.assertIsNone(self.act(owner, {"type": "move", "direction": "east"})["error"])
        before = self.request(owner, {"type": "snapshot"})
        self.assertIsNone(before["error"])
        scene = before["state"]["observation"]
        tablet, = [row for row in scene["ground_items"] if row["item"]["name"] == "stone tablet"]
        self.assertEqual(tablet["position"], {"x": distance, "y": 0, "z": 0})
        self.assertFalse(tablet["reachable"])
        goal, = [cell["key"] for cell in scene["visible_cells"] if cell["position"] == tablet["position"]]
        self.flush_save()
        owner.stop()
        server.stop()
        launch = {"scenario": "two-room", "scenario_path": str(package), "seed": 42, "created": 0}
        self.save.with_name("launch.json").write_text(json.dumps(launch), encoding="utf-8")

        # Resume with the private host. Its step pictures must never make
        # the arrival stale before the matching follow-up gets submitted.
        self.open_game("--touch-controls", "--size", "1120x700")
        self.shown("Title")
        self.click("Continue")
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.assertEqual((start["time"], start["pack"]), (int(scene["tick"]), 0))
        x, y, tile = start["hero"]
        self.click_at(x + distance * tile, y)
        done = self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
        self.assertEqual((done["time"], done["pack"]), (750, 1), done.get("notice"))
        self.assertEqual(done["guidance"], "pickup")

        # Use the newly released input immediately. A late second picture
        # must not swallow it or submit the pickup a second time.
        self.press("Left")
        back = self.shown("Field", lambda f: f["ready"] and f["time"] > done["time"])
        self.assertEqual((back["time"], back["pack"]), (850, 1))
        self.close_window()
        with closing(sqlite3.connect(self.save)) as db:
            entries = [r["entry"] for r in read_records(db)]
        route, = [e for e in entries if e["content"]["type"] == "travel"]
        self.assertEqual(route["content"]["destination"], goal)
        own = [e["content"] for e in entries if str(e.get("actor")) == "1"]
        legs = [c for c in own if c["type"] == "travel_intention_admitted"]
        self.assertEqual([(c["journey"], c["step"]) for c in legs],
                         [(route["id"], n) for n in range(1, distance + 1)])
        actions = [c["action"] for c in own if c["type"] in ("intention_admitted", "automatic_pickup_admitted")]
        self.assertEqual([a["type"] for a in actions], ["move"] * approach + ["take", "move"])
        self.assertEqual(actions[-1]["direction"], "west")
        self.assertEqual([c["action"]["type"] for c in own if c["type"] == "intention_started"],
                         ["move"] * 7 + ["take", "move"])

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

    def test_arrow_trap_sparks_stay_on_the_walking_hero(self):
        from discovery_package import fixture, observation, write_package
        from process_harness import underfoot

        # The unarmoured character walks east in an otherwise empty room.
        # No other actor can hurt them or contribute a red threat marker.
        data = fixture(dc=100)
        data["regions"][0]["traps"] = [{
            "id": 1, "at": [2, 2, 0], "dc": 100, "avoidance_dc": 100,
            "kind": {"kind": "arrow", "attack_bonus": 100, "ammunition": "rogue.arrow"},
        }]
        self.server(scenario=write_package(self, data, "sprite-arrow-step"), seed=42)
        witness, first = self.client(SPECTATOR_TOKEN, observe=True)
        before = observation(first)
        east, = [cell["key"] for cell in before["visible_cells"]
                 if cell["position"] == {"x": 1, "y": 0, "z": 0}]
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700",
                       trace=True)
        start = self.shown("Field", lambda f: f["ready"] and f["control"])
        self.press("Right")
        self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
        after = self.request(witness, {"type": "snapshot"})
        self.assertEqual(underfoot(after["state"])["key"], east)
        self.assertLess(int(observation(after)["combat"]["hp"]), int(before["combat"]["hp"]))
        self.close_window()
        self.check_pose_frames("walk")

        # The three rose sparks span both shoulders. Only inspect the upper
        # half, away from the trap badge. Include the entire destination tile
        # so a burst that rides the scrolling floor cannot escape the check.
        rose = bytes.fromhex("ff8871")
        centers = []
        for w, h, rgb in self.travel_pictures():
            xs = []
            for y in range(h // 2 - 40, h // 2):
                row = 3 * (y * w + w // 2 - 40)
                strip = rgb[row:row + 3 * 144]
                if rose in strip:
                    xs.extend(i // 3 - 40 for i in range(0, len(strip), 3) if strip[i:i + 3] == rose)
            if xs:
                centers.append((min(xs) + max(xs)) // 2)
        self.assertTrue(centers, "no injury sparks on the step")
        self.assertTrue(all(abs(x) <= 6 for x in centers), centers)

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
