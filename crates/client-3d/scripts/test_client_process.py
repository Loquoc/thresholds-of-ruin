"""Real server + Bevy window + OS input, maintained outside the core gate."""
import hashlib
import json
import math
import os
import re
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import threading
import time
import tomllib
from types import SimpleNamespace
import unittest

CLIENT = Path(__file__).resolve().parents[1]
ROOT = CLIENT.parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
# Shared harness imports require the repository path established above.
from process_harness import ProcessTestCase, SPECTATOR_TOKEN, creature_package, door, non_graphical  # noqa: E402
from arena_matrix import toml_source  # noqa: E402
from stream_relay import StreamRelay  # noqa: E402
import model_generation  # noqa: E402


def floor_band_counts(width, height, channels, rows):
    """Sample vertical profiles from the exposed floor beside the seed-8 alcove."""
    banded = textured = 0
    # This camera is perspective. Screen distances from its center scale with height.
    for offset in range(157, 577, 6):
        x = width // 2 + offset * height // 928
        if x >= width:
            continue
        samples = [rows[y * height // 928][x * channels + 1] for y in range(558, 734)]
        textured += max(samples) - min(samples) >= 14
        for pitch in range(5, 11):
            half = pitch // 2
            crests = [samples[y] - max(samples[y-half], samples[y+half]) >= 5
                      for y in range(half, len(samples)-half)]
            if any(all(crests[y+k*pitch] for k in range(4))
                   for y in range(len(crests) - 3*pitch)):
                banded += 1
                break
    return banded, textured


class AbilityTrace:
    """Bounded read-only evidence from the real server-to-client stream."""
    def __init__(self):
        self.lock = threading.Lock()
        self.events = []

    def observe(self, message):
        if message.get("type") != "update":
            return
        body = message["update"]["body"]
        if body["type"] not in ("observation", "observation_delta"):
            return
        state = body["state"]
        combat = (state["observation"] if body["type"] == "observation" else state).get("combat")
        if not isinstance(combat, dict):
            return
        with self.lock:
            for event in combat.get("events", []):
                if event.get("type") == "ability":
                    self.events.append(event)
            if len(self.events) > 64:
                raise AssertionError("Native attack trace exceeded its bounded evidence budget")

    def attacks(self, caster, target):
        with self.lock:
            return [event for event in self.events if event["ability"]["id"] == "basic_melee"
                    and event["caster"] == caster and event["target"] == target]


class Native3DProcesses(ProcessTestCase):
    graphical = True

    def test_ethereal_step_into_ghost_attacks_its_visible_upper_body(self):
        self.server(scenario="haunted-chapel", seed=7, wizard=True)
        player, _ = self.client()
        wizard = self.wizard()
        for _ in range(3):
            self.act(player, {"type": "move", "direction": "east"})
        self.wizard_command(wizard, "item give self identity item.potion.veil-incense")
        frame = self.request(player, {"type": "snapshot"})
        potion = next(item["id"] for item in frame["state"]["observation"]["inventory"]
                      if item.get("identity") == "item.potion.veil-incense")
        self.act(player, {"type": "drink", "item": potion})
        player.stop()
        wizard.stop()
        attacks = []
        def observe(message):
            if message.get("type") != "update":
                return
            body = message["update"]["body"]
            event = body.get("event") or {}
            action = (event.get("content") or {}).get("action") or {}
            if action.get("type") == "use_ability" and action.get("id") == "basic_melee":
                attacks.append(action)
        relay = StreamRelay(self.address, on_server_message=observe)
        self.addCleanup(relay.close)
        window = self.launch_connected("chapel-ethereal-bump", address=relay.address)
        frame = self.captured(window, lambda f: f["has_control"] and f["can_act"] and not f["busy"])
        native = self.native_keys(window)
        previous = int(frame["tick"])
        frame = self.tap(window, native, "Right", lambda f: int(f["tick"]) > previous)
        ghost = next(actor for actor in frame["actors"] if actor["name"] == "ghost")
        self.assertTrue(ghost["hostile"])
        self.tap(window, native, "Right", lambda f: bool(attacks) or bool(f["status"]))
        self.assertTrue(attacks, "stepping into the ghost must attack its visible body")
        self.assertEqual(attacks[0]["invocation"]["aim"],
                         {"kind": "actor_target", "target": ghost["target"]})
        self.escape_window(window, native)

    def test_chapel_ethereal_glide_and_voluntary_return(self):
        self.server(scenario="haunted-chapel", seed=7, wizard=True)
        player, frame = self.client()
        wizard = self.wizard()
        self.wizard_command(wizard, "teleport 1 2 3 1 0")
        self.wizard_command(wizard, "teleport 2 1002 0 1 0")
        self.wizard_command(wizard, "item give self identity item.potion.veil-incense")
        frame = self.request(player, {"type": "snapshot"})
        potion = next(item["id"] for item in frame["state"]["observation"]["inventory"]
                      if item.get("identity") == "item.potion.veil-incense")
        frame = self.act(player, {"type": "drink", "item": potion})
        plane = frame["state"]["observation"]["plane"]["plane"]["description"]
        self.assertNotEqual(plane, "the material world", "the incense must shift the player")
        player.stop()
        wizard.stop()
        watcher, _ = self.client(token=SPECTATOR_TOKEN, observe=True)
        movements = []
        returns = []
        def observe(message):
            if message.get("type") != "update":
                return
            body = message["update"]["body"]
            event = body.get("event") or {}
            content = event.get("content") or {}
            if content.get("action", {}).get("type") == "move":
                movements.append(content.get("event", {}).get("type"))
            if content.get("action", {}).get("type") == "return_plane":
                returns.append(content.get("event", {}).get("type"))
        relay = StreamRelay(self.address, on_server_message=observe)
        self.addCleanup(relay.close)
        window = self.launch_connected("chapel-ethereal", address=relay.address)
        frame = self.captured(window, lambda f: f["has_control"] and f["can_act"] and not f["busy"])
        origin = frame["world_feet"]
        native = self.native_keys(window)
        for _ in range(6):
            previous = int(frame["tick"])
            frame = self.tap(window, native, "Right", lambda f: int(f["tick"]) > previous
                             or f["status"] == "Caught up. Act again.")
            if "moved" in movements and "waited" in movements:
                break
        self.assertIn("waited", movements, "a failed glide must consume time")
        self.assertIn("moved", movements, "a successful glide must move the player")
        self.assertIn('"status":"You try to move but stay in place."',
                      window.stdout_path.read_text(encoding="utf-8"))
        self.assertNotEqual(frame["world_feet"], origin)
        for _ in range(3):
            self.tap(window, native, "F7", lambda f: "plane_returned" in returns
                     or f["status"] == "Caught up. Act again.")
            if "plane_returned" in returns:
                break
        self.assertIn("plane_returned", returns, "F7 must submit the return after playback catches up")
        observed = self.request(watcher, {"type": "observe"})
        self.assertEqual(observed["state"]["observation"]["plane"]["plane"]["description"],
                         "the material world", "P must request a voluntary return")
        self.escape_window(window, native)

    def chapel_glimpse(self):
        self.server(scenario="haunted-chapel", seed=7)
        player, frame = self.client()
        for _ in range(3):
            frame = self.act(player, {"type": "move", "direction": "east"})
        for _ in range(50):
            observation = frame["state"]["observation"]
            ghost = next((actor for actor in observation["visible_actors"]
                          if actor.get("asset") == "creature.undead.incorporeal.ghost.chapel"), None)
            if ghost is not None:
                break
            frame = self.act(player, {"type": "wait"})
        else:
            self.fail("seed 7 did not produce a ghost glimpse")
        self.assertEqual(ghost["gender"], "male", "the fixed-seed, genuinely glimpsed ghost")
        player.stop()
        return ghost

    @model_generation.local
    def test_spectral_ghost_uses_distance_meshes(self):
        ghost = self.chapel_glimpse()
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--distance", "24", "--capture", self.directory / "ghost-detail",
            "--capture-every", "0.25",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low,lod=on,lod_scale=0.5"})
        frame = self.captured(window, lambda f: f["has_control"] and f["pending_models"] == 0
                              and any(a["target"] == ghost["id"] and a["model_ready"] for a in f["actors"]))
        target = next(a for a in frame["actors"] if a["target"] == ghost["id"])
        self.assertEqual(target["model"], "Ghost")
        self.assertIsNotNone(target["screen"])
        self.assertTrue(target["distant_meshes"])
        self.escape_window(window, self.native_keys(window))

    def test_chapel_glimpsed_ghost_can_be_attacked_with_native_mouse(self):
        ghost = self.chapel_glimpse()
        attacks = []
        def observe(message):
            if message.get("type") == "update":
                body = message["update"]["body"]
                event = body.get("event") or {}
                action = event.get("content", {}).get("action", {})
                if action.get("type") == "use_ability" and action.get("id") == "basic_melee":
                    attacks.append(action)
        relay = StreamRelay(self.address, on_server_message=observe)
        self.addCleanup(relay.close)
        window = self.launch_connected("chapel-attack", address=relay.address)
        initial = self.captured(window, lambda f: f["has_control"] and not f["busy"]
                                and any(a["name"] == "ghost" and a["model_ready"] for a in f["actors"]))
        target = next(actor for actor in initial["actors"] if actor["name"] == "ghost")
        self.assertEqual(target["target"], ghost["id"])
        self.assertEqual(target["presented_plan"], "Biped")
        self.assertEqual(target["presented_biped_body"], "masculine")
        self.assertTrue(target["hostile"], "the glimpsed ghost must be an attackable hostile")
        self.assertIsNotNone(target["screen"])
        mouse = self.native_mouse(window)
        native = self.native_keys(window)
        mouse(target["screen"])
        self.captured(window, lambda f: f["hover"]["title"] == "Ghost")
        try:
            mouse(target["screen"], True)
            self.captured(window, lambda f: "Left" in f["mouse"] and not f["busy"])
        finally:
            mouse(target["screen"], False)
        self.assertEqual(len(attacks), 1, "the click must execute a basic attack")
        self.assertEqual(attacks[0]["invocation"]["aim"],
                         {"kind": "actor_target", "target": target["target"]})
        self.escape_window(window, native)

    def rogue_at_stair(self, depth, stair):
        package = ROOT / "scenarios" / "rogue"
        if depth != 1 or stair != "up":
            # Change only the player's starting stair on the procedural floor.
            target = self.directory / f"rogue-at-{depth}"
            shutil.copytree(package, target, ignore=shutil.ignore_patterns(".compiled", "validation.json"))
            package = target
            source = package / "scenario.toml"
            manifest = source.read_text(encoding="utf-8")
            entrance = 'id = 1\nanchor = "dungeon/1/up"'
            self.assertEqual(manifest.count(entrance), 1)
            source.write_text(manifest.replace(entrance, f'id = 1\nanchor = "dungeon/{depth}/{stair}"'),
                              encoding="utf-8", newline="\n")
            subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                           capture_output=True, check=True, timeout=90)
        return package

    def generated_rogue_contact(self, seed, host, inclusion, *, depth=4, weights=(14, 28), stair="up", wizard=False):
        package = self.rogue_at_stair(depth, stair)
        self.server(scenario=package, seed=seed, wizard=wizard)
        _, frame = self.client(SPECTATOR_TOKEN, observe=True, actor=1)
        view = frame["state"]["observation"]
        styles = view["cell_styles"]
        if stair == "down":
            landing = next(c for c in view["visible_cells"] if c["position"] == {"x": 0, "y": 0, "z": 0})
            self.assertTrue(landing["stairs_down"])
            self.assertEqual(styles[landing["style"]]["surface"], host)
        observed = {(style.get("mix") or {}).get("weight") for cell in view["visible_cells"]
                   if cell.get("style") is not None
                   for style in [styles[cell["style"]]]
                   if style["surface"] == host and (style.get("mix") or {}).get("secondary_surface") == inclusion}
        self.assertTrue(set(weights).issubset(observed), observed)
        window = self.launch_connected(f"rogue-at-{depth}")
        frame = self.captured(window, lambda f: f["has_control"] and not f["busy"]
                              and any(a["is_self"] and a["model_ready"] for a in f["actors"]))
        return view, frame, window

    def test_live_wizard_route_captures_two_regions_in_one_window(self):
        from review_live_route import capture_route
        self.server(scenario=ROOT / "scenarios/haunted-chapel", seed=7, wizard=True)
        out = self.directory / "route"
        out.mkdir()
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        stops = [("nave", 2, 2, 1, 0), ("vestry", 3, 1, 1, 0)]
        records = capture_route(self, renderer, stops, out)
        self.assertEqual([r["surface"] for r in records], ["stone", "wood"])
        self.assertEqual(len({r["client_pid"] for r in records}), 1)
        self.assertEqual(json.loads((out / "route.json").read_text()), records)
        self.assertTrue(all((out / r["png"]).is_file() for r in records))

    def test_grey_nave_has_sourceless_mist_and_clears_on_return(self):
        from render_pixels import decode_png
        from review_live_route import capture_route
        self.server(scenario=ROOT / "scenarios/haunted-chapel", seed=17, wizard=True)
        out = self.directory / "grey-nave"
        out.mkdir()
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        stops = [("before", 2, 2, 1, 0), ("mist", 1002, 2, 1, 0), ("return", 2, 2, 1, 0)]
        shots = capture_route(self, renderer, stops, out)

        def background(record):
            w, h, channels, rows = decode_png((out / record["png"]).read_bytes())
            return [rows[y][x * channels + 1] for y in range(h // 3, h * 2 // 3, 11)
                    for x in range(w // 4, w * 2 // 5, 11)]

        observed = json.loads((out / "02-mist.json").read_text())
        self.assertTrue(any(c["wall"] for echo in observed["plane"]["echoes"] for c in echo["cells"]))
        w, h, channels, rows = decode_png((out / shots[1]["png"]).read_bytes())
        # Clear of the ghost and the player, the material nave's floor joints
        # and wall courses should interrupt the smooth ethereal background.
        edges = sum(abs(rows[y][x * channels + 1] - rows[y][(x - 2) * channels + 1]) > 10
                    for y in range(h // 3, h * 2 // 3, 2)
                    for x in range(w // 4, w * 2 // 5, 2))
        self.assertGreater(edges, 120, "the material-plane cells have no visible contours")
        self.assert_source_joint_alignment(out, shots)
        mist = background(shots[1])
        mist.sort()
        self.assertGreater(mist[len(mist) // 2], 55,
                           "disclosed echoes were shaded as undisclosed black silhouettes")
        self.assertGreater(mist[len(mist) // 10], 24, "the open plane is black")
        self.assertGreater(mist[-len(mist) // 10] - mist[len(mist) // 10], 5,
                           "the mist has no visible layers")
        # Compare the same uncovered sightlines above the material nave walls.
        w, h, channels, original = decode_png((out / shots[0]["png"]).read_bytes())
        _, _, _, returned = decode_png((out / shots[2]["png"]).read_bytes())
        clear = [(x, y) for x in range(w // 10, w * 9 // 10, 11)
                 for y in range(h // 12, h // 4, 11)
                 if max(original[y][x * channels:x * channels + 3]) < 20]
        self.assertGreater(len(clear), 30)
        restored = sum(max(returned[y][x * channels:x * channels + 3]) < 24 for x, y in clear)
        self.assertGreater(restored, len(clear) * 0.8, "mist remained behind the material nave")

    def assert_source_joint_alignment(self, out, shots):
        from render_pixels import decode_png
        w, h, channels, rows = decode_png((out / shots[1]["png"]).read_bytes())
        # The same viewpoint on each plane should put the native joint pattern
        # at the same coordinates. Compare local contrast to ignore the tint.
        _, _, real_channels, real = decode_png((out / shots[0]["png"]).read_bytes())
        for dx, dy in [(4, 0), (0, 3)]:
            matched = sampled = 0
            for y in range(h * 46 // 100, h * 59 // 100, 2):
                for x in range(w * 25 // 100, w * 43 // 100, 2):
                    def contrast(image, stride):
                        return (image[y + dy][(x + dx) * stride + 1]
                                - image[y - dy][(x - dx) * stride + 1])
                    stone = contrast(real, real_channels)
                    if abs(stone) >= 14:
                        sampled += 1
                        matched += stone * contrast(rows, channels) > 2 * abs(stone)
            self.assertGreater(sampled, 50, "missing material reference features")
            self.assertGreater(matched, sampled * 0.60, "echo joints differ from the material plane")

    def test_echo_mist_drifts_while_the_player_and_camera_are_still(self):
        from render_pixels import decode_png
        self.server(scenario=ROOT / "scenarios/haunted-chapel", seed=17, wizard=True)
        wizard = self.wizard()
        self.wizard_command(wizard, "teleport 1 1002 2 1 0")
        wizard.stop(save=False)
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", ["--connect", self.address, "--actor", "1",
                             "--capture", self.directory / "stationary", "--capture-every", "0.4"],
                             executable=renderer)
        def at_rest(frame):
            return (frame.get("gpu_readback") and frame["has_control"] and not frame["busy"]
                    and all(a["model_ready"] for a in frame["actors"]))
        self.captured(window, at_rest)
        first = self.captured(window, at_rest)
        last = first
        for _ in range(7):
            last = self.captured(window, at_rest)
        self.assertEqual(first["world_feet"], last["world_feet"])
        self.assertEqual(first["tick"], last["tick"])
        w, h, stride, before = decode_png(Path(first["png"]).read_bytes())
        _, _, _, after = decode_png(Path(last["png"]).read_bytes())
        # The west wall and its foot are clear of both actors and the HUD.
        changes = [abs(before[y][x * stride + 1] - after[y][x * stride + 1])
                   for x in range(w // 4, w * 2 // 5, 5) for y in range(h // 3, h * 3 // 5, 5)]
        self.assertGreater(sum(d >= 4 for d in changes), len(changes) * 0.12,
                           "the echo looks like a static translucent surface")

    def test_ethereal_echo_retains_timber_finish_on_stone_cells(self):
        from review_live_route import capture_route
        package = self.directory / "timber-chapel"
        shutil.copytree(ROOT / "scenarios/haunted-chapel", package,
                        ignore=shutil.ignore_patterns(".compiled", "validation.json"))
        manifest = package / "scenario.toml"
        source = manifest.read_text(encoding="utf-8")
        self.assertIn('nave = { biome = "hall.stone" }', source)
        manifest.write_text(source.replace('nave = { biome = "hall.stone" }',
                                           'nave = { biome = "room.timber" }'), encoding="utf-8")
        subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                       capture_output=True, check=True, timeout=90)
        self.server(scenario=package, seed=17, wizard=True)
        out = self.directory / "echo-timber"
        out.mkdir()
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        stops = [("timber", 2, 2, 1, 0), ("echo", 1002, 2, 1, 0)]
        shots = capture_route(self, renderer, stops, out)
        self.assertEqual(shots[0]["surface"], "wood")
        echo = json.loads((out / "02-echo.json").read_text())["plane"]["echoes"][0]
        self.assertTrue(any(c.get("material") == "stone" for c in echo["cells"]))
        self.assert_source_joint_alignment(out, shots)

    def test_limestone_stair_deposits_break_between_treads(self):
        from render_pixels import decode_png
        from review_live_route import capture_route
        self.server(scenario=ROOT / "scenarios/rogue", seed=8, wizard=True)
        out = self.directory / "limestone-stair"
        out.mkdir()
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        record, = capture_route(self, renderer, [("stairs", "here", 1, 2, 0)], out)
        self.assertEqual((record["surface"], record["mix"]["weight"]), ("stone.limestone", 40))
        view = json.loads((out / "01-stairs.json").read_text())
        self.assertTrue(any(c.get("stairs_up") and c["position"] == {"x": -1, "y": -2, "z": 0}
                            for c in view["visible_cells"]))
        width, height, channels, rows = decode_png((out / record["png"]).read_bytes())
        scale = height / 928

        def brightness(x, y):
            offset = round(width / 2 + (x - 883) * scale) * channels
            r, g, b = rows[round(y * scale)][offset:offset + 3]
            return (r + 2 * g + b) / 4

        # Follow the curved west shoulder up the stairs in the fixed camera.
        # Compare the lip with the same tread farther in, accounting for its slope.
        shoulder = [(718, 388), (723, 364), (727, 342), (729, 318), (732, 292),
                    (733, 266), (733, 242), (732, 216), (731, 190), (730, 163), (726, 136)]
        highlighted = 0
        for step, (x, y) in enumerate(shoulder):
            rise = round(31 * (0.05 + 0.012 * step))
            contrast = [brightness(x + dx, y + dy) - brightness(x + dx + 31, y + dy + rise)
                        for dx in range(-4, 5, 2) for dy in range(-4, 5, 2)]
            highlighted += sorted(contrast)[len(contrast) // 2] > 12
        self.assertLessEqual(highlighted, 5, "the same pale deposit repeats up the staircase")

    def test_limestone_sandstone_floor_has_broken_mineral_edges(self):
        from render_pixels import decode_png
        from review_live_route import capture_route
        self.server(scenario=ROOT / "scenarios/rogue", seed=8, wizard=True)
        out = self.directory / "limestone-sand"
        out.mkdir()
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        record, = capture_route(self, renderer, [("contact", "here", -8, 0, 0)], out)
        self.assertEqual(record["surface"], "stone.limestone")
        self.assertEqual(record["mix"]["secondary_surface"], "stone.sandstone")
        self.assertEqual(record["mix"]["weight"], 64)
        count, textured = floor_band_counts(*decode_png((out / record["png"]).read_bytes()))
        self.assertGreater(textured, 30, "the exposed floor must retain visible rock detail")
        self.assertLess(count, 14, "regular pale stripes cover too much of the exposed mineral bed")

    def test_generated_rogue_outfall_has_a_shingle_margin(self):
        view, _, _ = self.generated_rogue_contact(100, "stone.sewer_brick", "stone.waterworn",
                                                  depth=1, weights=(18, 38, 85))
        gravel = {}
        for cell in view["visible_cells"]:
            pos = cell["position"]
            if pos["z"] or cell["wall"] or cell.get("style") is None:
                continue
            style = view["cell_styles"][cell["style"]]
            mix = style.get("mix") or {}
            if (style["surface"] == "stone.sewer_brick" and
                    mix.get("secondary_surface") == "stone.waterworn" and 0 < mix["weight"] <= 18):
                gravel[pos["x"]] = mix["weight"]
        self.assertGreaterEqual(len(set(gravel.values())), 4, "gravel margin ends at full width")
        for x, weight in gravel.items():
            if x + 1 in gravel:
                self.assertLessEqual(abs(weight - gravel[x + 1]), 4)

    def test_generated_rogue_timber_wing_bends_across_the_room(self):
        view, _, _ = self.generated_rogue_contact(11, "wood", "stone.sewer_brick", depth=1)
        # This wing runs along Y. A straight stripe has exactly one weight at
        # every X regardless of how far north or south the player moves.
        columns = {}
        for cell in view["visible_cells"]:
            pos = cell["position"]
            if pos["z"] or cell["wall"]:
                continue
            style = view["atmosphere"] if cell.get("style") is None else view["cell_styles"][cell["style"]]
            if style["surface"] == "wood":
                weight = (style.get("mix") or {}).get("weight", 0)
                columns.setdefault(pos["x"], set()).add(weight)
        self.assertGreaterEqual(sum(len(weights) > 1 for weights in columns.values()), 2,
                                "the wing boundary runs straight across every visible row")

    def test_generated_rogue_limestone_basalt_at_play_camera(self):
        self.generated_rogue_contact(31, "stone.limestone", "stone.basalt", depth=1, weights=(16, 40))

    def test_fungal_cups_on_generated_grotto_floor(self):
        from render_pixels import decode_png
        from review_live_route import capture_route
        self.server(scenario=ROOT / "scenarios/rogue", seed=43, wizard=True)
        out = self.directory / "fungal-cups"
        out.mkdir()
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        stops = [("west", "here", 1, 2, 0), ("east", "here", 5, 0, 0), ("door", "here", 2, 0, 0)]
        frames = capture_route(self, renderer, stops, out)
        self.assertEqual([frame["mix"]["weight"] for frame in frames], [14, 28, 28])
        self.assertTrue(all(frame["surface"] == "stone.fungal" for frame in frames))

        def enclosed_interiors(width, height, channels, rows):
            # Sample the visible floor. The inside of a fruiting body is cool green,
            # surrounded on four sides by the paler, yellow-green rolled lip.
            step = max(1, round(height / 464))
            inner = max(2, round(height * 0.005))
            outer = max(inner + 1, round(height * 0.022))
            count = 0
            for y in range(round(height * 0.28), round(height * 0.65), step):
                for x in range(round(width * 0.20), round(width * 0.79), step):
                    pos = x * channels
                    r, g, b = rows[y][pos:pos + 3]
                    if g < r + 10 or g < b + 5 or not 60 < g < 135:
                        continue
                    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                        for distance in range(inner, outer + 1):
                            offset = (x + dx * distance) * channels
                            rr, gg, bb = rows[y + dy * distance][offset:offset + 3]
                            if rr > r + 18 and gg > g + 12 and rr > bb + 6 and gg > bb + 11:
                                break
                        else:
                            break
                    else:
                        count += 1
            return count

        counts = [enclosed_interiors(*decode_png((out / frame["png"]).read_bytes())) for frame in frames]
        self.assertGreater(max(counts), 25, f"raised fungal cup interiors lack visible rims: {counts}")

    def test_generated_rogue_fungal_entrance_at_play_camera(self):
        self.generated_rogue_contact(43, "stone.fungal", "stone.limestone", depth=1)

    def test_generated_clay_runoff_bed_and_bank_at_play_camera(self):
        from render_pixels import decode_png
        from review_live_route import capture_route
        self.server(scenario=ROOT / "scenarios/rogue", seed=4, wizard=True)
        out = self.directory / "clay-runoff"
        out.mkdir()
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        stop, = capture_route(self, renderer, [("clay", "here", 0, 3, 0)], out)
        self.assertEqual((stop["surface"], stop["mix"]), ("earth.clay", None))
        width, height, channels, rows = decode_png((out / stop["png"]).read_bytes())

        # East of the stairs, follow the darker runoff bed between its two dry banks.
        # Sample strips along the channel so isolated mud cracks carry little weight.
        def strip(dx):
            center = round(width * 0.5 + height * dx)
            radius = max(1, round(height * 0.010))
            values = []
            for row in rows[round(height * 0.350):round(height * 0.417)]:
                for x in range(center - radius, center + radius + 1):
                    r, g, b = row[channels * x:channels * x + 3]
                    values.append((r + 2 * g + b) / 4)
            return sum(values) / len(values)

        bed = strip(0.070)
        self.assertGreater(min(strip(-0.040), strip(0.120)) - bed, 8,
                           "the runoff bed blends into the banks at gameplay distance")

    def test_generated_rogue_earth_root_contact_at_play_camera(self):
        self.generated_rogue_contact(2, "earth.clay", "earth.rootbound")

    def test_generated_rogue_sandstone_limestone_contact_at_play_camera(self):
        self.generated_rogue_contact(13, "stone.sandstone", "stone.limestone")

    def test_generated_rogue_megalith_hall_at_play_camera(self):
        self.generated_rogue_contact(86, "stone.megalith", "stone.ashlar", weights=(16, 40, 64))

    def test_generated_megalith_flag_has_an_exposed_flake_plane(self):
        from process_harness import WIZARD_TOKEN
        from render_pixels import decode_png
        _, _, window = self.generated_rogue_contact(65, "stone.megalith", None, weights=(), wizard=True)
        wizard, _ = self.client(WIZARD_TOKEN, observe=True, actor=1)
        for offset in ("-1 -1 +0", "+3 +0 +0"):
            self.wizard_command(wizard, f"teleport 1 here offset {offset}")
            view = self.request(wizard, {"type": "observe"})["state"]["observation"]
            cell = next(c for c in view["visible_cells"] if c["position"] == {"x": 0, "y": 0, "z": 0})
            shot = self.captured(window, lambda f: f.get("gpu_readback") and f["foot_cell"] == cell["key"]
                                 and any(a["is_self"] and a["model_ready"] for a in f["actors"]))
        self.assertEqual(view["cell_styles"][cell["style"]]["surface"], "stone.megalith")
        width, height, channels, rows = decode_png(Path(shot["png"]).read_bytes())

        # The flag northwest of the player has a broad flake at its eastern edge.
        # Compare the shaded break with intact stone immediately above it.
        def patch(y_fraction):
            cx = round(width * 0.5 - 0.427 * height)
            cy = round(y_fraction * height)
            total = 0
            count = 0
            for y in range(cy - 2, cy + 3):
                for x in range(cx - 6, cx + 7):
                    r, g, b = rows[y][x * channels:x * channels + 3]
                    total += r + 2 * g + b
                    count += 4
            return total / count

        self.assertGreater(patch(0.355) - patch(0.365), 8, "the broken edge blends into the flag face")

    def test_generated_rogue_megalith_descent_at_play_camera(self):
        self.generated_rogue_contact(65, "stone.megalith", None, stair="down", weights=())

    def test_generated_rogue_sewer_seep_at_play_camera(self):
        self.generated_rogue_contact(13, "stone", "stone.sewer_brick", depth=1, weights=(16, 40, 64))

    def test_generated_rogue_mine_scree_changes_support_height(self):
        from process_harness import WIZARD_TOKEN
        _, _, window = self.generated_rogue_contact(41, "stone", "stone.talus", wizard=True)
        wizard, _ = self.client(WIZARD_TOKEN, observe=True, actor=1)
        heights = []
        for dx, weight in [(-1, 14), (-5, 28)]:
            self.wizard_command(wizard, f"teleport 1 here offset {dx:+d} +0 +0")
            view = self.request(wizard, {"type": "observe"})["state"]["observation"]
            cell = next(c for c in view["visible_cells"] if c["position"] == {"x": 0, "y": 0, "z": 0})
            self.assertEqual(view["cell_styles"][cell["style"]]["mix"]["weight"], weight)
            frame = self.captured(window, lambda f: f.get("gpu_readback") and f["foot_cell"] == cell["key"]
                                  and any(a["is_self"] and a["model_ready"] for a in f["actors"]))
            actor = next(a for a in frame["actors"] if a["is_self"])
            heights.append(actor["world"][1] - (frame["world_feet"][2] - 0.5))
        self.assertGreater(max(map(abs, heights)), 0.012, f"level scree at both mine stops: {heights}")

    def test_generated_geode_crosses_the_mine_gallery(self):
        view, _, _ = self.generated_rogue_contact(1625, "stone", "stone.geode",
                                                   depth=1, weights=(16, 40, 64))
        core = []
        for cell in view["visible_cells"]:
            pos = cell["position"]
            if pos["z"] or cell["wall"] or cell.get("style") is None:
                continue
            mix = view["cell_styles"][cell["style"]].get("mix") or {}
            if mix.get("secondary_surface") == "stone.geode" and mix["weight"] == 64:
                core.append((pos["x"], pos["y"]))
        self.assertEqual(len(core), 2)
        (x1, y1), (x2, y2) = sorted(core)
        self.assertEqual((x2 - x1, y2 - y1), (0, 1))

    def test_generated_rogue_mine_geode_at_play_camera(self):
        from process_harness import WIZARD_TOKEN
        entry, _, window = self.generated_rogue_contact(
            542, "stone", "stone.geode", depth=1, weights=(16, 40, 64), wizard=True)
        floor = [cell for cell in entry["visible_cells"] if cell["position"]["z"] == 0]
        crystals = [cell for cell in floor if cell.get("style") is not None
                    and (entry["cell_styles"][cell["style"]].get("mix") or {}).get("secondary_surface") == "stone.geode"]
        self.assertLessEqual(len(crystals), 11)
        self.assertGreater(len(floor) - len(crystals), len(crystals))
        wizard, _ = self.client(WIZARD_TOKEN, observe=True, actor=1)
        self.wizard_command(wizard, "teleport 1 here offset -10 +0 +0")
        view = self.request(wizard, {"type": "observe"})["state"]["observation"]
        cell = next(c for c in view["visible_cells"] if c["position"] == {"x": 0, "y": 0, "z": 0})
        self.assertEqual(view["cell_styles"][cell["style"]]["mix"]["weight"], 64)
        shot = self.captured(window, lambda f: f.get("gpu_readback") and f["foot_cell"] == cell["key"]
                             and any(a["is_self"] and a["model_ready"] for a in f["actors"]))
        actor = next(a for a in shot["actors"] if a["is_self"])
        offset = actor["world"][1] - (shot["world_feet"][2] - 0.5)
        self.assertLess(offset, -0.038, f"the exposed geode bed is level with the rails: {offset}")


    def test_generated_forge_basalt_fold_supports_the_player(self):
        self.server(scenario=self.rogue_at_stair(36, "up"), seed=2, wizard=True)
        wizard = self.wizard()
        self.wizard_command(wizard, "item give self recipe rogue.torch")
        wizard.stop(save=False)
        adventurer, _ = self.adventure()
        self.say(adventurer, "wield torch")
        self.assertIn("finish igniting", self.say(adventurer, "ignite torch").lower())
        adventurer.stop(save=False)
        window = self.launch_observing("forge-walk")
        self.captured(window, lambda f: f["foot_cell"] and not f["has_control"])
        player, _ = self.client()
        # Follow the outer edge of the flow, then step south across its crest.
        # The generated forge can place a flush grate over any of these tiles.
        for distance, direction in enumerate(["east"] * 5 + ["south"], start=1):
            step = self.act(player, {"type": "move", "direction": direction})
            self.assertFalse(step.get("error"), step.get("error"))
            view = self.request(player, {"type": "snapshot"})["state"]["observation"]
            cell = next(c for c in view["visible_cells"] if not any(c["position"].values()))
            style = view["cell_styles"][cell["style"]]
            self.assertEqual((style["surface"], style["mix"]["secondary_surface"]),
                             ("metal.iron", "stone.basalt"))
            x, y = min(distance, 5), int(distance == 6)
            frame = self.captured(window, lambda f: f["foot_cell"] == cell["key"]
                                  and f["world_feet"][:2] == [x, y]
                                  and any(a["is_self"] and a["model_ready"]
                                          and abs(a["world"][0] - x) + abs(a["world"][2] - y) < 0.01
                                          for a in f["actors"]))
            if distance >= 4:
                actor = next(a for a in frame["actors"] if a["is_self"])
                height = actor["world"][1] - (frame["world_feet"][2] - 0.5)
                self.assertTrue(abs(height) < 0.001 or height > 0.065,
                                f"expected a flush grate or raised basalt at {(x, y)}, got {height}")

    def test_generated_obsidian_limestone_floor_has_a_recessed_glass_scar(self):
        from review_live_route import capture_route
        self.server(scenario=self.rogue_at_stair(18, "up"), seed=17, wizard=True)
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        out = self.directory / "chipped-obsidian"
        out.mkdir()
        stops = [("glass", "here", 5, 2, 0), ("limestone", "here", -5, 0, 0)]
        records = capture_route(self, renderer, stops, out, torch=True)
        self.assertEqual([r["mix"]["weight"] for r in records], [16, 40])
        self.assertTrue(all(r["surface"] == "stone.obsidian" and
                            r["mix"]["secondary_surface"] == "stone.limestone" for r in records))
        self.assertLess(min(r["support_height"] for r in records), -0.025,
                        "the torchlit obsidian crossing has no recessed flake scar")

    def test_generated_rogue_ashlar_drift_at_play_camera(self):
        from review_live_route import capture_route
        self.server(scenario=self.rogue_at_stair(18, "up"), seed=7, wizard=True)
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        out = self.directory / "lit-drift"
        out.mkdir()
        stops = [("paving", "here", -1, 0, 0), ("drift", "here", 0, -2, 0),
                 ("west", "here", -1, 0, 0), ("far", "here", -1, 0, 0)]
        records = capture_route(self, renderer, stops, out, torch=True)
        self.assertEqual(len({r["client_pid"] for r in records}), 1)
        self.assertEqual([r["mix"]["weight"] for r in records], [16, 40, 40, 40])
        self.assertGreater(max(r["support_height"] for r in records[1:]), 0.015,
                           "the walking surface stays level across the lit drift")
        for record in records:
            self.assertEqual(record["surface"], "stone.ashlar")
            self.assertEqual(record["mix"]["secondary_surface"], "stone.sandstone")
            view = json.loads((out / Path(record["png"]).with_suffix(".json")).read_text())
            foot = next(c for c in view["visible_cells"] if c["position"] == {"x": 0, "y": 0, "z": 0})
            self.assertTrue(foot["lit"])
            self.assertTrue(any((row.get("portable_light") or {}).get("lit")
                                for row in view["interactions"]["inventory"]))

    def assert_megalith_contact(self, seed, secondary, *, host="stone.megalith", depth=4):
        from review_live_route import capture_route
        package = self.rogue_at_stair(depth, "up")
        self.server(scenario=package, seed=seed, wizard=True)
        observer, snapshot = self.client(SPECTATOR_TOKEN, observe=True, actor=1)
        view = snapshot["state"]["observation"]
        observer.stop(save=False)
        bands = {}
        for cell in view["visible_cells"]:
            pos = cell["position"]
            if pos["z"] or cell["wall"] or cell.get("door") or cell.get("style") is None:
                continue
            style = view["cell_styles"][cell["style"]]
            mix = style.get("mix") or {}
            if style["surface"] == host and mix.get("secondary_surface") == secondary:
                bands.setdefault(mix["weight"], []).append((
                    bool(cell.get("stairs_up") or cell.get("stairs_down")), pos["x"], pos["y"]))
        self.assertGreaterEqual(len(bands), 2, f"missing {host} to {secondary} transition: {bands}")
        stops = []
        last = (0, 0)
        for weight, positions in sorted(bands.items()):
            _, x, y = min(positions, key=lambda p: (p[0], abs(p[1]) + abs(p[2]), p))
            stops.append((f"weight-{weight}", "here", x-last[0], y-last[1], 0))
            last = x, y
        out = self.directory / "megalith-contact"
        out.mkdir()
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        route = capture_route(self, renderer, stops, out)
        self.assertEqual([r["mix"]["weight"] for r in route], sorted(bands))
        self.assertEqual({r["surface"] for r in route}, {host})
        self.assertEqual({r["mix"]["secondary_surface"] for r in route}, {secondary})
        self.assertEqual(len({r["client_pid"] for r in route}), 1)

    def test_generated_megalith_contact_glacier(self):
        self.assert_megalith_contact(97, "ice.glacial")
        view = json.loads((self.directory / "megalith-contact/01-weight-16.json").read_text())
        def unmixed_stone(cell):
            style = view["atmosphere"] if cell.get("style") is None else view["cell_styles"][cell["style"]]
            return style["surface"] == "stone.megalith" and not style.get("mix")
        self.assertTrue(any(unmixed_stone(c) for c in view["visible_cells"]
                            if not c["wall"] and c["position"]["z"] == 0),
                        "the glacial fringe reaches every walkable tile in the room")

    def test_generated_megalith_contact_dirt(self):
        self.assert_megalith_contact(5608, "earth.clay")

    def test_generated_megalith_contact_roots(self):
        self.assert_megalith_contact(546, "earth.rootbound")

    def test_generated_megalith_contact_from_glacier(self):
        from render_pixels import decode_png
        from review_live_route import capture_route
        self.server(scenario=self.rogue_at_stair(12, "up"), seed=1008, wizard=True)
        out = self.directory / "glacier-contact"
        out.mkdir()
        renderer = Path(os.environ.get("TOR_3D_TEST_BINARY",
                                       CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        stops = [("ice", "here", 0, -3, 0), ("middle", "here", -1, 3, 0), ("stone", "here", 1, 1, 0)]
        route = capture_route(self, renderer, stops, out, torch=True)
        self.assertEqual([r["mix"]["weight"] for r in route], [16, 40, 64])
        self.assertTrue(all(r["surface"] == "ice.glacial" and r["mix"]["secondary_surface"] == "stone.megalith"
                            for r in route))
        self.assertEqual(len({r["client_pid"] for r in route}), 1)

        # Trace the far ice wall against the dark background while the stone
        # fraction is still low. A flattened edge gives the same Y at every X.
        width, height, channels, rows = decode_png((out / route[0]["png"]).read_bytes())
        scale = height / 928
        contour = []
        for x in range(640, 1160, 4):
            i = round(width / 2 + (x - 883) * scale) * channels
            values = [sum(row[i:i + 3]) for row in rows[round(128 * scale):round(256 * scale)]]
            contour.append(max(range(1, len(values)), key=lambda y: values[y] - values[y-1]))
        contour.sort()
        self.assertGreater(contour[-11] - contour[10], 3 * scale, "the glacier wall has a straight crest")

        record = route[-1]
        width, height, channels, rows = decode_png((out / record["png"]).read_bytes())
        # A solid cut crosses the foreground wall here. Triangular openings
        # expose the dark cavern behind its otherwise evenly lit cross-section.
        scale = height / 928
        dark = total = 0
        for y in range(615, 651, 2):
            row = rows[round(y * scale)]
            for x in range(750, 1270, 2):
                i = round(width / 2 + (x - 883) * scale) * channels
                dark += sum(row[i:i+3]) < 150
                total += 1
        self.assertLess(dark / total, 0.018, "open wedges in the glacial wall cut")

    def test_generated_megalith_contact_from_clay(self):
        self.assert_megalith_contact(271, "stone.megalith", host="earth.clay", depth=8)

    def test_generated_megalith_contact_from_roots(self):
        self.assert_megalith_contact(655, "stone.megalith", host="earth.rootbound")

    def test_generated_rogue_thaw_vent_at_play_camera(self):
        view, frame, window = self.generated_rogue_contact(
            17, "stone.sinter", "ice.glacial", depth=28, weights=(16, 40, 64), wizard=True)
        landing = next(c for c in view["visible_cells"] if c["key"] == frame["foot_cell"])
        self.assertTrue(landing["stairs_up"])
        style = view["cell_styles"][landing["style"]]
        self.assertEqual((style["surface"], style["mix"]["weight"]), ("stone.sinter", 40))
        actor = next(a for a in frame["actors"] if a["is_self"])
        rise = actor["world"][1] - (frame["world_feet"][2] - 0.5)
        self.assertGreater(rise, 0.85, "the actor is buried inside the sinter ascent")
        self.assertLess(rise, 1.8, "the actor overshoots the central tread")

        # Visit the exposed mineral shelf west of the landing in the same window.
        from process_harness import WIZARD_TOKEN
        wizard, _ = self.client(WIZARD_TOKEN, observe=True, actor=1)
        self.wizard_command(wizard, "teleport 1 here offset -3 +0 +0")
        west = self.request(wizard, {"type": "observe"})["state"]["observation"]
        foot = next(c for c in west["visible_cells"] if c["position"] == {"x": 0, "y": 0, "z": 0})
        self.assertFalse(foot["stairs_up"])
        self.assertEqual(west["cell_styles"][foot["style"]]["surface"], "stone.sinter")
        shot = self.captured(window, lambda f: f.get("foot_cell") == foot["key"]
                             and any(a["is_self"] and a["model_ready"] for a in f["actors"]))
        body = next(a for a in shot["actors"] if a["is_self"])
        shelf_rise = body["world"][1] - (shot["world_feet"][2] - 0.5)
        self.assertGreater(shelf_rise, 0.015, "the exposed sinter shelf stays below the floor")
        self.assertLess(shelf_rise, 0.25, "the player floats above the mineral shelf")

        # The cup southeast of the player has a shaded hollow, a raised eastern lip
        # and a dry apron behind it. Average patches to suppress individual grains.
        from render_pixels import decode_png
        width, height, channels, rows = decode_png(Path(shot["png"]).read_bytes())
        radius = max(2, round(height * 0.009))

        def chalk_luminance(dx, y_fraction):
            cx, cy = round(width * 0.5 + height * dx), round(height * y_fraction)
            total = 0
            for y in range(cy - radius, cy + radius + 1):
                for x in range(cx - radius, cx + radius + 1):
                    r, g, b = rows[y][channels * x:channels * x + 3]
                    total += r + 2 * g + b
            return total / (4 * (2 * radius + 1) ** 2)

        hollow = chalk_luminance(0.105, 0.623)
        lip = chalk_luminance(0.16, 0.623)
        apron = chalk_luminance(0.105, 0.582)
        self.assertGreater(min(lip, apron) - hollow, 9,
                           f"dry cup lacks a readable hollow; {hollow=:.1f} {lip=:.1f} {apron=:.1f}")

    def test_haunted_chapel_player_has_human_model(self):
        self.server(scenario="haunted-chapel")
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "chapel-player",
            "--capture-every", "0.5",
        ], executable=executable)
        frame = self.captured(window, lambda f: f["has_control"] and not f["busy"]
                              and any(a["is_self"] and a["model_ready"] for a in f["actors"]))
        player = next(a for a in frame["actors"] if a["is_self"])
        self.assertIn(":Human:", player["appearance_key"])

    def test_dungeon_hall_secondary_motion_reaches_the_rendered_pose(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        source = CLIENT / "review-scripts/dungeon-hall.json"
        scene = json.loads(source.read_text(encoding="utf-8"))
        # Run every form through the same start, stride and stop, including
        # floaters and winged bipeds which normally stand in the hall.
        scene["events"] = [event for event in scene["events"] if event["operation"]["type"] != "velocity"]
        for actor in scene["actors"]:
            flying = actor["id"] in {"fairy", "dark-angel", "fly", "firefly", "magic-eye"}
            if flying:
                for tick, airborne in ((12, True), (53, False)):
                    scene["events"].append({"tick": tick, "actor": actor["id"],
                                            "operation": {"type": "airborne", "value": airborne}})
                for tick, velocity in ((12, [0, 1.5, 0]), (20, [0, 0, 1.15]), (27, [0, 0, 0]),
                                       (48, [0, -1.5, 0]), (56, [0, 0, 0])):
                    scene["events"].append({"tick": tick, "actor": actor["id"],
                                            "operation": {"type": "velocity", "value": velocity}})
            for tick, speed in (() if flying else ((12, 1.15), (34, 0.0))):
                scene["events"].append({"tick": tick, "actor": actor["id"],
                                        "operation": {"type": "velocity", "value": [0, 0, speed]}})
            scene["events"].append({"tick": 65, "actor": actor["id"],
                                    "operation": {"type": "death", "motion": "collapse"}})
        scene["events"].sort(key=lambda event: event["tick"])
        scene["captures"].append({"name": "landed", "camera": "wings", "tick": 64})
        for tick in (78, 103, 113):
            scene["captures"].append({"name": f"fall-{tick}", "camera": "wings", "tick": tick})
        source = self.directory / "performance.json"
        source.write_text(json.dumps(scene), encoding="utf-8")
        output = self.directory / "dungeon-motion"
        process = self.launch("tor-client-3d", ["--scene-script", source, "--offscreen", "--capture", output],
                              executable=executable)
        self.assertEqual(process.child.wait(timeout=300), 0, process.stdout_path.read_text(encoding="utf-8")[-1500:])
        manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["status"], "complete")
        frames = {shot["name"]: shot for shot in manifest["captures"]}
        for group in ("scale", "wings", "brutes", "swarm", "beasts"):
            samples = [frames[f"{group}-{tick}"] for tick in (10, 31, 42)]
            self.assertEqual(len({shot["image_fingerprint_fnv1a64"] for shot in samples}), 3)

        def rotation(actor, parent, child):
            # Compare axes in parent space so walking and camera motion cannot
            # make a rigidly attached part look independently animated.
            first, second = actor["joints"][parent], actor["joints"][child]
            return tuple(sum(u * v for u, v in zip(first[i:i + 3], second[j:j + 3]))
                         for i in (0, 4, 8) for j in (0, 4, 8))

        states = [{actor["id"]: actor for actor in frames[f"swarm-{tick}"]["actors"]} for tick in (10, 31, 42)]
        for name, parent, child in (
            ("bile-demon", "Head", "FlailL"), ("fairy", "Torso", "WingTipR"),
            ("dark-angel", "WingL", "WingTipL"), ("fly", "Body", "Tail"),
            ("firefly", "Body", "WingTipL"), ("spider", "Head", "MandibleL"),
            ("beetle", "Head", "MandibleR"), ("drider", "Crawl0", "Knee0"),
            ("salamander", "Tail", "TailTip"), ("tentacle", "Head", "Tail"),
            ("hellhound", "SecondHead", "SecondJaw"),
        ):
            axes = [rotation(frame[name], parent, child) for frame in states]
            self.assertGreater(max(math.dist(axes[0], pose) for pose in axes[1:]), 0.001, name)

        landed = {actor["id"]: actor for actor in frames["landed"]["actors"]}
        for name, joint in (("fly", "Body"), ("firefly", "Body"), ("magic-eye", "Core"),
                            ("fairy", "FootL"), ("dark-angel", "FootR")):
            heights = [frame[name]["joints"][joint][13] for frame in (states[0], states[1], landed)]
            self.assertGreater(heights[1] - heights[0], 0.45, name)
            self.assertAlmostEqual(heights[0], heights[2], delta=0.16, msg=name)
        for name in ("fairy", "dark-angel"):
            for foot in ("FootL", "FootR"):
                rest, flight = [frame[name]["joints"][foot][13] for frame in states[:2]]
                self.assertGreater(flight - rest, 0.18, (name, foot))
        for name in ("giant", "imp", "goblin", "horned-reaper", "dark-elf", "skeleton", "magic-colossus"):
            self.assertGreater(math.dist(rotation(states[0][name], "Hips", "Torso"),
                                         rotation(states[1][name], "Hips", "Torso")), 0.001, name)
        for name in ("drider", "beetle", "spider"):
            self.assertGreater(math.dist(rotation(states[0][name], "Crawl0", "Knee0"),
                                         rotation(states[1][name], "Crawl0", "Knee0")), 0.001, name)

        falling, down, held = [
            {actor["id"]: actor for actor in frames[f"fall-{tick}"]["actors"]}
            for tick in (78, 103, 113)
        ]
        # A dead Magic Eye should retain its physical bulk on the floor.
        core = down["magic-eye"]["joints"]["Core"]
        self.assertGreater(math.hypot(*core[:3]), 0.45)
        for name in down:
            self.assertNotEqual(falling[name]["joints"], down[name]["joints"], name)
            self.assertEqual(down[name]["joints"], held[name]["joints"], name)
        for name in ("giant", "goblin", "imp", "dark-elf", "dark-angel", "fairy", "drider",
                     "horned-reaper", "bile-demon", "skeleton"):
            self.assertGreater(math.dist(rotation(states[2][name], "Head", "BrowL"),
                                         rotation(down[name], "Head", "BrowL")), 0.001, name)
            if name != "skeleton":
                self.assertIn("Lids", down[name]["joints"])

    def test_dungeon_hall_discloses_and_renders_the_full_study_roster(self):
        hall = CLIENT / "scenarios/dungeon-hall"
        self.server(scenario=hall, seed=7)
        observer, frame = self.client()
        rows = {a["name"]: a for a in frame["state"]["observation"]["visible_actors"]}
        actors = tomllib.loads((hall / "catalog/actors.toml").read_text(encoding="utf-8"))["actors"]
        for actor in actors.values():
            name = actor["creature"]["name"]
            self.assertEqual(rows[name]["asset"].split(".liv1-")[0], actor["asset"])
        for wearer in ("goblin", "giant", "fairy", "drider", "skeleton", "horned reaper"):
            self.assertIn(".liv1-", rows[wearer]["asset"])
        self.assertNotIn(".liv1-", rows["spider"]["asset"])
        self.assertEqual(rows["bile demon"]["gender"], "neither")
        self.assertEqual({p["slot"] for p in rows["skeleton"]["worn"]}, {"weapon", "shield"})
        for wielder, weapon in (("dark elf", "crossbow"), ("horned reaper", "scythe")):
            self.assertTrue(any(p["slot"] == "weapon" and weapon in p["asset"]
                                for p in rows[wielder]["worn"]))
        observer.stop()
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "dungeon-hall", "--capture-every", "0.5",
        ], executable=executable)
        initial = self.captured(window, lambda f: f["has_control"] and not f["busy"]
                                and len(f["actors"]) == 22 and all(a["model_ready"] for a in f["actors"]))
        plans = {a["name"]: a["presented_plan"] for a in initial["actors"]}
        self.assertNotIn("Marker", plans.values())
        self.assertEqual(plans["spider"], "Arthropod")
        self.assertEqual(plans["tentacle"], "Rooted")
        self.assertEqual(plans["magic eye"], "Floater")
        self.assertEqual(plans["giant"], "Biped")

    def test_complete_peaceful_menagerie_renders_and_waits_without_hostility(self):
        self.server(scenario="peaceful-menagerie")
        observer, headless = self.client()
        disclosed = {row["name"]: row for row in headless["state"]["observation"]["visible_actors"]}
        self.assertEqual(disclosed["nymph"]["gender"], "female")
        self.assertEqual(disclosed["venus flytrap"]["gender"], "neither")
        observer.stop()
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "peaceful-hall",
            "--capture-every", "0.5",
        ], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"]
                                and len(frame["actors"]) >= 10
                                and all(actor["model_ready"] for actor in frame["actors"]))
        self.assertTrue(all(not actor["hostile"] for actor in initial["actors"]))
        self.assertEqual(len(initial["actors"]), 27, "all 26 mob types and the visitor must be openly visible")
        self.assertIn("xeroc", {actor["name"] for actor in initial["actors"]})
        self.assertIn("phantom", {actor["name"] for actor in initial["actors"]})
        shown = {actor["target"]: actor for actor in initial["actors"]}
        nymph = shown[disclosed["nymph"]["id"]]
        self.assertEqual(nymph["presented_plan"], "Biped")
        self.assertEqual(nymph["presented_biped_body"], "feminine")
        flytrap = shown[disclosed["venus flytrap"]["id"]]
        self.assertEqual(flytrap["presented_plan"], "Rooted")
        self.assertIsNone(flytrap["presented_biped_body"])
        native = self.native_keys(window)
        previous = initial
        for _ in range(3):
            tick = int(previous["tick"])
            previous = self.tap(window, native, "space",
                                lambda frame: int(frame["tick"]) > tick and frame["playback_drained"])
            self.assertTrue(all(not actor["hostile"] for actor in previous["actors"]))
        self.assertEqual(previous["world_feet"], initial["world_feet"])

    def test_an_unsolicited_warning_then_a_refused_turn_and_an_explicit_retry(self):
        import sqlite3
        from contextlib import closing
        from checkpoint_payload import read_records

        self.server("--save-target-ms", 100, "--save-max-ms", 200,
                    "--save-idle-ms", 100, "--save-reply-ms", 350,
                    "--checkpoint-interval", 0, scenario="two-room", writer_barrier=True)
        observer, _ = self.client(observe=True)
        window = self.launch_connected("writer-checks")
        first = self.captured(window, lambda f: f["has_control"] and f["can_act"]
                              and not f["busy"] and f["playback_drained"])
        native = self.native_keys(window)
        self.flush_save()

        # Wait need not publish a new picture. Synchronize on the actual
        # outcome, then read the clock independently of the last GPU frame.
        def observed_tick():
            return int(self.request(observer, {"type": "snapshot"})["state"]["observation"]["tick"])

        def wait_once():
            shown = self.tap(window, native, "space", lambda f: f["can_act"] and f["playback_drained"])
            self.assertEqual(shown["world_feet"], first["world_feet"])
            self.frame(observer, waited)

        def waited(frame):
            update = (frame.get("message") or {}).get("update") or {}
            event = (update.get("body") or {}).get("event") or {}
            return ((event.get("content") or {}).get("event") or {}).get("type") == "waited"

        initial_tick = observed_tick()
        self.assertEqual(initial_tick, int(first["tick"]))
        with self.held_save_writer() as barrier:
            wait_once()
            barrier.wait()
            paid_tick = observed_tick()
            self.assertGreater(paid_tick, initial_tick)
            request = self.request(observer, {"type": "save"})
            self.assertTrue((request.get("error") or "").startswith("SaveBehind:"), request.get("error"))
            barrier.assert_held()
            warning = self.captured(window, lambda f: "recent play may be lost" in f["status"] and not f["busy"])
            self.assertEqual(observed_tick(), paid_tick)
            self.assertEqual(warning["world_feet"], first["world_feet"])
            self.assertTrue(warning["can_act"])
            declined = self.tap(window, native, "space", lambda f: "request was not admitted" in f["status"])
            self.assertEqual(observed_tick(), paid_tick)
            self.assertEqual(declined["world_feet"], first["world_feet"])
            self.assertTrue(declined["can_act"])
            barrier.assert_held()
        self.flush_save()
        barrier.assert_released()
        self.assertEqual(observed_tick(), paid_tick)
        wait_once()
        self.assertEqual(observed_tick() - paid_tick, paid_tick - initial_tick)
        self.escape_window(window, native)
        self.flush_save()
        with closing(sqlite3.connect(self.save)) as db:
            entries = [r["entry"] for r in read_records(db)]
        actions = [e["content"]["action"]["type"] for e in entries
                   if str(e.get("actor")) == "1" and e["content"]["type"] == "intention_admitted"]
        self.assertEqual(actions, ["wait", "wait"])

    def test_a_whole_turn_arrives_before_input_is_released(self):
        # Every mob's move in a turn must be presented together: input may not
        # return until the server has run everything due before the player's
        # next turn, or later moves fall into another batch and lose simultaneity.
        self.server(scenario="peaceful-menagerie")
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "whole-turn",
            "--capture-every", "0.5",
        ], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"]
                                and all(actor["model_ready"] for actor in frame["actors"]))
        native = self.native_keys(window)
        previous = initial
        for _ in range(3):
            tick = int(previous["tick"])
            # A key while the previous turn is still playing fast-forwards it.
            # Let each completed turn play before requesting the next one.
            previous = self.tap(window, native, "space",
                                lambda frame: int(frame["tick"]) > tick and frame["playback_drained"])
        settled = self.captured(window, lambda frame: frame["png"] != previous["png"] and not frame["busy"])
        self.assertEqual(settled["late_timeline_views"], 0,
                         "mob moves of a turn arrived after input was already released")

    def assert_live_portrait(self, portrait, initial):
        own_actor = next(actor for actor in portrait["actors"] if actor["is_self"])
        self.assertEqual(portrait["portrait"]["target"], own_actor["target"])
        self.assertEqual(len(portrait["actors"]), len(initial["actors"]), "the portrait reuses the live rig rather than adding an actor")
        self.assertLessEqual(portrait["portrait"]["texture_size"][0], 768)
        self.assertLessEqual(portrait["portrait"]["texture_size"][1], 1024)
        from render_pixels import portrait_pixels
        data = Path(portrait["png"]).read_bytes()
        width, height = struct.unpack(">II", data[16:24])
        left, top, right, bottom = portrait["portrait"]["bounds"]
        self.assertGreater(right - left, 0.1)
        self.assertGreater(bottom - top, 0.2)
        colored, figure_height = portrait_pixels(data, (left, top, right, bottom))
        self.assertGreater(colored, 1000, "the actual offscreen portrait must contain the rendered character, not an empty target")
        with self.subTest(portrait="character_scale"):
            self.assertGreater(figure_height, 0.52,
                               "the full character must use a substantial part of the portrait's height")
        with self.subTest(portrait="heading_space"):
            self.assertGreater(top * height - left * width, 20,
                               "the equally inset portrait pane must reserve a visible heading line above its image")

    def test_equipment_screen_browses_locally_and_removes_then_equips_the_disclosed_item(self):
        self.server(scenario=self.fallback_package())
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "equipment", "--capture-every", "0.4",
        ], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        native = self.native_keys(window)
        opened = self.tap(window, native, "i", lambda frame: (frame.get("inventory_browser") or {}).get("page") == "Inventory")
        self.assertTrue(opened["equipment_slots"], "the fixture must disclose actual equipment slots")
        portrait = self.captured(window, lambda frame: (frame.get("portrait") or {}).get("active") and not frame["portrait"]["pending"] and frame["portrait"]["mesh_parts"] > 0)
        self.assert_live_portrait(portrait, initial)
        turn = portrait["portrait"]["turn"]
        rotated = self.tap(window, native, "bracketright", lambda frame: frame["portrait"]["turn"] > turn + 0.5)
        self.assertEqual(rotated["revision"], initial["revision"], "turning the portrait is local")
        self.assertEqual(rotated["world_feet"], initial["world_feet"])
        self.tap(window, native, "bracketleft", lambda frame: abs(frame["portrait"]["turn"] - turn) < 0.01)
        selected = self.tap(window, native, "Right", lambda frame: frame["inventory_browser"]["selected"] is not None)
        target = selected["inventory_browser"]["selected"]
        item = next(item for item in selected["inventory"] if item["id"] == target)
        self.assertIsNotNone(item["equipped"], "positive fixture: first gear item starts equipped")
        slot = next(slot for slot in selected["equipment_slots"] if slot["occupant"] == target)
        self.assertEqual(selected["inventory_browser"]["comparison_slot"], slot["index"])
        slot_controls = [control for control in selected["inventory_browser"]["controls"] if control["control"].startswith("Socket(")]
        self.assertEqual(len(slot_controls), len(selected["equipment_slots"]), "all declared socket controls must be laid out")
        width, height = struct.unpack(">II", Path(selected["png"]).read_bytes()[16:24])
        portrait_right, portrait_bottom = selected["portrait"]["bounds"][2:]
        for control in slot_controls:
            left, top = (center - size / (2 * extent) for center, size, extent in
                         zip(control["screen"], control["size"], (width, height)))
            self.assertTrue(left >= portrait_right or top >= portrait_bottom,
                            f"{control['control']} overlaps the live portrait")
        slot_bottom = max(control["screen"][1] + control["size"][1] / (2 * height) for control in slot_controls)
        self.assertLess(slot_bottom, 0.57, "the slot grid must leave the opening viewport's lower area for item comparisons")
        viewport = selected["panel_viewport"]
        remove_buttons = [button for button in selected["panel_buttons"] if button["target"] == target and button["operation"] == "Unequip"]
        self.assertEqual(len(remove_buttons), 1, "the selected equipped item must have one real Remove button")
        left, top, right, bottom = remove_buttons[0]["bounds"]
        self.assertLess(left, right)
        self.assertLess(top, bottom)
        self.assertGreaterEqual(left, viewport[0] - 0.002)
        self.assertGreaterEqual(top, viewport[1] - 0.002)
        self.assertLessEqual(right, viewport[2] + 0.002)
        self.assertLessEqual(bottom, viewport[3] + 0.002, "Remove must be wholly visible without first scrolling the comparison")
        self.assertEqual(selected["revision"], initial["revision"], "browsing cannot spend a turn")
        self.assertEqual(selected["world_feet"], initial["world_feet"])

        def action_key(frame, label):
            index = next(index for index, (action, identity) in enumerate(zip(frame["panel_actions"], frame["panel_item_targets"]))
                         if identity == target and action.endswith(": " + label))
            self.assertLess(index, 10, "the fixture must keep this action within the numbered hotkeys")
            return str((index + 1) % 10)

        removed = self.tap(window, native, action_key(selected, "Remove"),
                           lambda frame: not frame["busy"] and frame["can_act"] and any(item["id"] == target and item["equipped"] is None for item in frame["inventory"]))
        self.assertGreater(removed["revision"], selected["revision"])
        self.assertIsNone(removed["equipment_slots"][slot["index"]]["occupant"])
        restored = self.tap(window, native, action_key(removed, "Equip"),
                            lambda frame: not frame["busy"] and frame["can_act"] and any(item["id"] == target and item["equipped"] is not None for item in frame["inventory"]))
        self.assertGreater(restored["revision"], removed["revision"])
        self.assertEqual(restored["equipment_slots"][slot["index"]]["occupant"], target)
        inventory = self.tap(window, native, "Tab", lambda frame: frame["inventory_browser"]["page"] == "Inventory")
        self.assertTrue(inventory["portrait"]["active"])
        self.assertEqual(inventory["revision"], restored["revision"])
        self.assertTrue(inventory["has_control"], "Tab inside the panel must not transfer actor control")
        self.tap(window, native, "Escape", lambda frame: not frame["panel_open"] and not frame["portrait"]["active"])
        native("Escape", True)
        self.assertEqual(window.child.wait(timeout=30), 0)

    def test_inventory_reframes_the_player_without_moving_the_actor(self):
        self.server(scenario=self.fallback_package())
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "inventory-framing", "--capture-every", "0.4",
        ], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        original = next(actor for actor in initial["actors"] if actor["is_self"])
        self.assertAlmostEqual(original["screen"][0], 0.5, delta=0.05)
        native = self.native_keys(window)
        opened = self.tap(window, native, "i", lambda frame: frame.get("inventory_browser") is not None)
        actor = next(actor for actor in opened["actors"] if actor["is_self"])
        self.assertLess(actor["screen"][0], 0.4, "the player must remain visible in the uncovered world beside inventory")
        self.assertEqual(actor["world"], original["world"])
        self.assertEqual(opened["revision"], initial["revision"])
        self.tap(window, native, "Escape", lambda frame: not frame["panel_open"])
        restored = self.captured(window, lambda frame: any(actor["is_self"] and 0.45 < actor["screen"][0] < 0.55 for actor in frame["actors"]))
        self.assertEqual(restored["world_feet"], initial["world_feet"])
        native("Escape", True)
        self.assertEqual(window.child.wait(timeout=30), 0)

    def test_inventory_grid_search_and_arrow_selection_do_not_send_world_actions(self):
        self.server(scenario=self.fallback_package())
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "inventory-grid", "--capture-every", "0.4",
        ], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        native = self.native_keys(window)
        opened = self.tap(window, native, "i", lambda frame: frame.get("inventory_browser") is not None)
        self.assertTrue(opened["inventory_browser"]["shown"])
        selected = self.tap(window, native, "Right", lambda frame: frame["inventory_browser"]["selected"] is not None)
        self.assertEqual(selected["inventory_browser"]["selected"], opened["inventory_browser"]["shown"][0])
        native("Control_L", True)
        try:
            self.tap(window, native, "f", lambda frame: frame["inventory_browser"]["search_focused"])
        finally:
            native("Control_L", False)
        self.captured(window, lambda frame: "ControlLeft" not in frame["keys"])
        query = ""
        for letter in "wqm1":
            query += letter
            searched = self.tap(window, native, letter, lambda frame, query=query: frame["inventory_browser"]["query"] == query)
        self.assertEqual(searched["inventory_browser"]["shown"], [])
        self.assertEqual(searched["minimap_open"], initial["minimap_open"], "typing M must not toggle the map")
        self.assertEqual(searched["world_feet"], initial["world_feet"])
        self.assertEqual(searched["revision"], initial["revision"], "search and selection must not submit an item or movement action")
        self.tap(window, native, "Escape", lambda frame: frame["panel_open"] and not frame["inventory_browser"]["search_focused"])
        self.tap(window, native, "Escape", lambda frame: not frame["panel_open"])
        native("Escape", True)
        self.assertEqual(window.child.wait(timeout=30), 0)

    def test_inventory_grid_mouse_filter_selection_and_drop_use_the_disclosed_item(self):
        self.server(scenario=self.fallback_package())
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "inventory-mouse", "--capture-every", "0.4",
        ], executable=executable)
        self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        native = self.native_keys(window)
        self.tap(window, native, "g", lambda frame: any(item["name"] == "unfamiliar relic" for item in frame["inventory"]))
        opened = self.tap(window, native, "i", lambda frame: frame.get("inventory_browser") is not None)
        mouse = self.native_mouse(window)

        def click_control(frame, predicate, done):
            control = next(control for control in frame["inventory_browser"]["controls"] if predicate(control))
            mouse(control["screen"])
            self.captured(window, lambda f: any(predicate(button) and button["hovered"]
                                                for button in f["inventory_browser"]["controls"]))
            try:
                mouse(control["screen"], True)
                self.captured(window, done)
            finally:
                mouse(control["screen"], False)
            return self.captured(window, lambda frame: "Left" not in frame["mouse"] and done(frame))

        gear = click_control(opened, lambda control: control["control"] == "Filter(Gear)",
                             lambda frame: frame["inventory_browser"]["filter"] == "Gear")
        all_items = click_control(gear, lambda control: control["control"] == "Filter(All)",
                                  lambda frame: frame["inventory_browser"]["filter"] == "All")
        index = next(index for index, label in enumerate(all_items["panel_actions"][:10]) if label.endswith(": Drop"))
        item = next(item for item in all_items["inventory"] if item["id"] == all_items["panel_item_targets"][index])
        selected = click_control(all_items, lambda control: control["target"] == item["id"],
                                 lambda frame: frame["inventory_browser"]["selected"] == item["id"])
        self.assertEqual(selected["revision"], opened["revision"])
        self.assertEqual(selected["world_feet"], opened["world_feet"])
        self.tap(window, native, str((index + 1) % 10), lambda frame: all(
            current["id"] != item["id"] or int(current["quantity"]) < int(item["quantity"]) for current in frame["inventory"]))
        self.tap(window, native, "Escape", lambda frame: not frame["panel_open"])
        native("Escape", True)
        self.assertEqual(window.child.wait(timeout=30), 0)

    @model_generation.local
    def test_touch_dock_keeps_both_orbs_inside_a_narrow_window(self):
        self.server(scenario=self.fallback_package())
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--touch-controls", "--capture", self.directory / "touch-dock",
            "--capture-every", "0.4",
        ], executable=executable)
        self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        handle = self._native_window(window)
        if os.name == "nt":
            import ctypes
            from ctypes import wintypes
            user32 = ctypes.WinDLL("user32", use_last_error=True)
            hwnd = wintypes.HWND(handle)
            # Measure in physical pixels even when the test process is DPI virtualized.
            user32.SetThreadDpiAwarenessContext.restype = wintypes.HANDLE
            previous = user32.SetThreadDpiAwarenessContext(wintypes.HANDLE(-4))
            self.assertTrue(previous)
            try:
                outer, inner = wintypes.RECT(), wintypes.RECT()
                self.assertTrue(user32.GetWindowRect(hwnd, ctypes.byref(outer)))
                self.assertTrue(user32.GetClientRect(hwnd, ctypes.byref(inner)))
                self.assertTrue(user32.SetWindowPos(hwnd, None, 0, 0,
                                                   800 + outer.right - outer.left - inner.right,
                                                   540 + outer.bottom - outer.top - inner.bottom,
                                                   0x16))  # Keep position, z-order and focus.
            finally:
                user32.SetThreadDpiAwarenessContext(wintypes.HANDLE(previous))
        else:
            subprocess.run(["xdotool", "windowsize", "--sync", handle, "800", "540"],
                           check=True, timeout=10)
        self.captured(window, lambda f: struct.unpack(">II", Path(f["png"]).read_bytes()[16:24]) == (800, 540))
        hud = self.captured(window)["hud"]
        orbs = sorted(hud["orb_bounds"])
        self.assertEqual(len(orbs), 2)
        self.assertLess(orbs[0][2], orbs[1][0])
        for left, top, right, bottom in orbs:
            self.assertTrue(0 < left < right < 1 and 0.5 < top < bottom < 1, orbs)
        controls = [button for button in hud["buttons"] if button["visible"]]
        self.assertEqual(len(controls), 11)
        for button in controls:
            x, y = button["screen"]
            self.assertTrue(0 < x < 1 and 0.5 < y < 1, button)
        self.escape_window(window, self.native_keys(window))

    def test_framed_hud_dock_opens_inventory_without_a_world_action(self):
        self.server(scenario=self.fallback_package())
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "hud", "--capture-every", "0.4",
        ], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        self.assertTrue("hud" in initial, "the live frame must present the action menu")
        self.assertTrue(initial["can_act"])
        self.assertEqual(initial["hud"]["readiness"], "", "ready play leaves the banner clear")
        dock = {"Menu", "Inventory", "Character", "Map", "Journal", "Charts", "Wait"}
        self.assertEqual({button["action"] for button in initial["hud"]["buttons"]}, dock | {"Screenshot"})
        self.assertFalse(initial["hud"]["menu_open"], "settings start folded away from the world")
        self.assertEqual({button["action"] for button in initial["hud"]["buttons"] if button["visible"]}, dock)
        self.assertFalse(initial["minimap_open"], "the overlay map waits to be asked for")

        def visible(frame, action):
            button = next(button for button in frame["hud"]["buttons"] if button["action"] == action)
            self.assertTrue(button["visible"], button)
            self.assertTrue(all(0 < value < 1 for value in button["screen"]), button)
            self.assertTrue(all(value > 20 for value in button["size"]), button)
            return button

        mouse = self.native_mouse(window)

        def click(point, settled):
            # Let the client see the pointer arrive before pressing: Windows may
            # deliver a button press ahead of the synthesized move, landing the
            # click on the previous target (here, the Menu button).
            mouse(point)
            self.captured(window)
            try:
                mouse(point, True)
                return self.captured(window, settled)
            finally:
                mouse(point, False)

        menu = visible(initial, "Menu")
        unfolded = click(menu["screen"], lambda frame: frame["hud"]["menu_open"])
        self.assertEqual(unfolded["revision"], initial["revision"], "the menu must not click through into the world")
        for action in dock | {"Screenshot"}:
            visible(unfolded, action)
        pack = visible(unfolded, "Inventory")
        opened = click(pack["screen"], lambda frame: frame["panel_open"])
        self.assertEqual(opened["revision"], initial["revision"], "the menu must not click through into the world")
        self.assertEqual(opened["world_feet"], initial["world_feet"])
        self.assertFalse(opened["hud"]["menu_open"], "choosing an action folds the menu")
        self.assertTrue(opened["panel_actions"])
        native = self.native_keys(window)
        closed = self.tap(window, native, "Escape", lambda frame: not frame["panel_open"])
        self.captured(window, lambda frame: "Left" not in frame["mouse"])
        unfolded = click(menu["screen"], lambda frame: frame["hud"]["menu_open"])
        # The padding directly above Screenshot belongs to the settings frame.
        first = visible(unfolded, "Screenshot")
        height = struct.unpack(">I", Path(unfolded["png"]).read_bytes()[20:24])[0]
        gap = [first["screen"][0], first["screen"][1] - (first["size"][1] / 2 + 3) / height]
        blank = click(gap, lambda frame: "Left" in frame["mouse"])
        self.assertEqual(blank["revision"], closed["revision"], "empty menu areas must also block world clicks")
        self.assertTrue(blank["hud"]["menu_open"])
        self.captured(window, lambda frame: "Left" not in frame["mouse"])
        journal = visible(blank, "Journal")
        history = click(journal["screen"], lambda frame: frame["screen"] == "History")
        self.assertEqual(history["revision"], closed["revision"])
        self.tap(window, native, "Escape", lambda frame: frame["screen"] is None)
        overlay = self.tap(window, native, "Tab", lambda frame: frame["minimap_open"])
        self.assertEqual(overlay["revision"], history["revision"], "the overlay map is local presentation")
        self.tap(window, native, "Tab", lambda frame: not frame["minimap_open"])
        self.assertIsNone(window.child.poll())
        native("Escape", True)
        self.assertEqual(window.child.wait(timeout=30), 0)

    @model_generation.local
    def test_art_lineup_presents_generated_bodies_and_accepts_native_close(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "art-lineup"
        captures.mkdir(parents=True)
        window = self.launch("tor-client-3d", [
            "--lineups", "--capture", captures, "--capture-warmup", "2",
        ], executable=executable)
        deadline = time.monotonic() + 90
        image = captures / "00-line-Warrior.png"
        def complete_png():
            if not image.exists() or image.stat().st_size < 12:
                return False
            with image.open("rb") as stream:
                stream.seek(-12, 2)
                return stream.read() == b"\x00\x00\x00\x00IEND\xaeB`\x82"
        while not complete_png() and time.monotonic() < deadline:
            self.assertIsNone(window.child.poll(), "client exited before presenting its generated lineup")
            time.sleep(0.05)
        self.assertTrue(complete_png(), "complete GPU screenshot of the five generated bodies is required")
        data = image.read_bytes()
        self.assertEqual(data[:8], b"\x89PNG\r\n\x1a\n")
        self.assertGreater(len(data), 4096)
        width, height = struct.unpack(">II", data[16:24])
        self.assertGreaterEqual(width, 640)
        self.assertGreaterEqual(height, 480)
        handle = self._native_window(window, expected_title="Thresholds of Ruin \u2014 bestiary")
        if os.name == "nt":
            import ctypes
            from ctypes import wintypes
            user32 = ctypes.WinDLL("user32", use_last_error=True)
            user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
            self.assertTrue(user32.PostMessageW(handle, 0x0010, 0, 0))  # WM_CLOSE
        else:
            # Send the normal close request directly: CI's Xvfb has no window
            # manager, and xdotool windowclose forcibly destroys the surface.
            import ctypes
            import ctypes.util
            class Data(ctypes.Union):
                _fields_ = [("longs", ctypes.c_long * 5)]
            class ClientMessage(ctypes.Structure):
                _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong),
                            ("send_event", ctypes.c_int), ("display", ctypes.c_void_p),
                            ("window", ctypes.c_ulong), ("message_type", ctypes.c_ulong),
                            ("format", ctypes.c_int), ("data", Data)]
            class Event(ctypes.Union):
                _fields_ = [("client", ClientMessage), ("padding", ctypes.c_long * 24)]
            library = ctypes.util.find_library("X11")
            self.assertIsNotNone(library, "native close requires X11")
            x11 = ctypes.CDLL(library)
            x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
            x11.XOpenDisplay.restype = ctypes.c_void_p
            x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
            x11.XInternAtom.restype = ctypes.c_ulong
            x11.XSendEvent.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int,
                                      ctypes.c_long, ctypes.POINTER(Event)]
            x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
            display = x11.XOpenDisplay(None)
            self.assertTrue(display, "native close requires an X11 display")
            try:
                event = Event()
                event.client.type = 33  # ClientMessage
                event.client.display = display
                event.client.window = int(handle, 0)
                event.client.message_type = x11.XInternAtom(display, b"WM_PROTOCOLS", 0)
                event.client.format = 32
                event.client.data.longs[0] = x11.XInternAtom(display, b"WM_DELETE_WINDOW", 0)
                self.assertTrue(x11.XSendEvent(display, int(handle, 0), 0, 0, ctypes.byref(event)))
            finally:
                x11.XCloseDisplay(display)
        self.assertEqual(window.child.wait(timeout=30), 0)
        errors = [line for line in window.stdout_path.read_text(encoding="utf-8").splitlines()
                  if "ERROR" in line and any(term in line.lower() for term in ("shader", "pipeline", "wgpu"))]
        self.assertFalse(errors, "\n".join(errors)[-2500:])

    @model_generation.local
    def test_lineup_family_case_preserves_the_requested_captures(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "family-case"
        captures.mkdir()
        window = self.launch("tor-client-3d", [
            "--women", "--family", "Nymph", "--jump", "--capture", captures,
            "--capture-warmup", "1", "--review-step-hz", "50",
        ], executable=executable, capture_stderr=True, extra_env={"TOR_LINEUP_TIMING": "1"})
        self.assertEqual(window.child.wait(timeout=240), 0)
        self.assertEqual({p.name for p in captures.glob("*.png")},
                         {f"00-{view}-nymph.png" for view in ("line", "close-a", "close-b")})
        frames = self.lineup_timings(window.stdout_path.read_text(encoding="utf-8"))
        self.assertTrue(any(len(f["phases"]) == 5 and any(p is not None for p in f["phases"])
                            and f["motion_ms"]["hair"] > 0 for f in frames))

    @non_graphical
    def test_unknown_lineup_family_is_rejected(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        result = subprocess.run([executable, "--lineups", "--family", "missing-family"],
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=30, encoding="utf-8")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("--family", result.stdout)
        self.assertIn("missing-family", result.stdout)

    @model_generation.local
    def test_rogue_family_lineups_render_their_own_bodies_and_finish(self):
        """Shared humanoid contours, fitted adult eyes and Rogue recipes reach
        real GPU frames, including a glowing vampire, feathered and membrane-winged
        beasts, a compact ground bird, two hinged biting snakes, a reared grasping aberration, a squat amphibian, an armored maw, a broad-leaved rooted trap
        and a spectral body, each in a line-up."""
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "rogue-lineup"
        captures.mkdir(parents=True)
        # Line-ups keep the bestiary's order whatever order the names are given in.
        families = ["vampire", "emu", "snake", "nymph", "medusa", "phantom", "wraith", "bat", "kestrel", "griffin", "dragon", "jabberwock", "aquator", "xeroc", "venus flytrap", "rattlesnake"]
        window = self.launch("tor-client-3d", [
            "--lineups", "--family", ",".join(reversed(families)), "--capture", captures, "--capture-warmup", "2",
        ], executable=executable)
        self.assertEqual(window.child.wait(timeout=240), 0, "line-ups must finish once every family is captured")
        for index, name in enumerate(families):
            for view in ("line", "close-a", "close-b"):
                image = captures / f"{index:02d}-{view}-{name.replace(' ', '_')}.png"
                self.assertTrue(image.exists(), f"missing {image.name}")
                data = image.read_bytes()
                self.assertEqual(data[:8], b"\x89PNG\r\n\x1a\n")
                self.assertEqual(data[-12:], b"\x00\x00\x00\x00IEND\xaeB`\x82", image.name)
                self.assertGreater(len(data), 4096, image.name)
        # Only the named families are lined up.
        self.assertEqual(len(list(captures.glob("*.png"))), len(families) * 3)

    @model_generation.local
    def test_women_lineups_study_each_individuals_own_bust(self):
        """A figure study lines up only women of each people, each with her
        own resolved bust, and renders them to real GPU frames."""
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "women-lineup"
        captures.mkdir(parents=True)
        # Fixed witnesses cover the authored coat openings and chest details;
        # exact recipe-transfer/restoration assertions belong to garment_tests.
        families = ["Warrior", "Mage", "hobgoblin", "zombie", "vampire",
                    "orc", "troll", "leprechaun", "nymph", "medusa", "phantom", "wraith"]
        window = self.launch("tor-client-3d", [
            "--women", "--family", ",".join(families), "--capture", captures, "--capture-warmup", "2",
        ], executable=executable, extra_env={"RUST_LOG": "info"})
        self.assertEqual(window.child.wait(timeout=240), 0, "the study must finish once every family is captured")
        for index, name in enumerate(families):
            for view in ("line", "close-a", "close-b"):
                image = captures / f"{index:02d}-{view}-{name}.png"
                self.assertTrue(image.exists(), f"missing {image.name}")
                self.assertGreater(len(image.read_bytes()), 4096, image.name)
        log = window.stdout_path.read_text(encoding="utf-8")
        for name in families:
            busts = re.findall(rf"Lineup individual family={name} index=\d bust=(\w+):([\d.]+)", log)
            self.assertEqual(len(busts), 5, f"{name}: every individual is a woman with a bust\n{log[-2000:]}")
            self.assertGreater(len(set(busts)), 1, f"{name}: individuals differ: {busts}")
        self.assertNotIn("panicked", log)

    @model_generation.local
    def test_equipment_conflicts_restore_compositions_in_one_native_run(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        source = CLIENT / "review-scripts/equipment-conflicts.json"
        script = json.loads(source.read_text(encoding="utf-8"))
        output = self.directory / "equipment-conflicts"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, extra_env={"RUST_LOG": "info,wgpu_hal=warn"})
        self.assertEqual(window.child.wait(timeout=240), 0, window.stdout_path.read_text(encoding="utf-8")[-3000:])
        manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["status"], "complete")
        shots = manifest["captures"]
        self.assertEqual([(s["name"], s["tick"]) for s in shots],
                         [(s["name"], s["tick"]) for s in script["captures"]])
        by_tick = {}
        for shot in shots:
            if shot["tick"] in by_tick:
                self.assertEqual(shot["actors"], by_tick[shot["tick"]], "camera changes must preserve model state")
            by_tick[shot["tick"]] = shot["actors"]
            image = (output / (shot["name"] + ".png")).read_bytes()
            self.assertEqual(image[:8], b"\x89PNG\r\n\x1a\n")
            self.assertEqual(struct.unpack(">II", image[16:24]), (640, 480))
            self.assertGreater(len(image), 4096)
        snapshots = {tick: {a["id"]: a for a in actors} for tick, actors in by_tick.items()}
        self.assertEqual({a["model"] for a in script["actors"]}, {"Human", "Nymph", "Mage", "RedMage"})
        for requested in script["actors"]:
            initial, bare, restored = (snapshots[t][requested["id"]] for t in (0, 10, 20))
            self.assertEqual(initial["composition"]["equipment"], requested["equipment"])
            self.assertEqual(bare["composition"]["equipment"], [])
            self.assertEqual(restored["composition"], initial["composition"], "unequip/re-equip preserves body and outfit")
            self.assertNotEqual(bare["resolved_key"], initial["resolved_key"])
            self.assertEqual(restored["resolved_key"], initial["resolved_key"])
            self.assertEqual(restored["root_children"], initial["root_children"], "replacement must not accumulate rigs")
            self.assertGreater(initial["root_children"], 0)
            self.assertNotEqual(restored["joints"], initial["joints"], "the equipped model must actually animate")

    @model_generation.local
    def test_belted_tunic_stays_closed_over_the_jump(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [576, 640],
            "actors": [{"id": "jumper", "model": "Human", "seed": 17,
                        "body": {"woman": True, "hair": 0}, "outfit": "commoner",
                        "equipment": [], "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0, 0.91, 2],
                         "target": [0, 0.87, 0], "fov_degrees": 27}],
            "events": [{"tick": 1, "actor": "jumper", "operation": {"type": "action", "name": "jump"}}],
            "captures": [{"tick": tick, "name": name, "camera": "front"}
                         for tick, name in [(12, "crouch"), (30, "tuck"), (48, "landing")]],
        }
        source = self.directory / "tunic.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "tunic"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        w, h, stride, rows = decode_png((output / "tuck.png").read_bytes())
        self.assertEqual((w, h), (576, 640))
        # The buckle locates the raised waist. A dark horizontal opening
        # beneath it exposes the interior of the model at the apex.
        self.assertGreater(rows[268][288 * stride] - rows[268][288 * stride + 2], 65)
        gap = sum(row[x * stride] < 65 for row in rows[280:289] for x in range(240, 336))
        self.assertLess(gap, 100, "open waist under the buckle")
        # Brown trousers have less blue relative to red than the tan cloth.
        # The left panel stays clear of the shadow cast by the hands.
        for name, top in [("crouch", 542), ("tuck", 321), ("landing", 538)]:
            _, _, stride, rows = decode_png((output / f"{name}.png").read_bytes())
            exposed = sum(row[x * stride + 2] < 0.66 * row[x * stride]
                          for row in rows[top:top + 16] for x in range(209, 229))
            self.assertLess(exposed, 30, f"exposed trousers during {name}")

    @model_generation.local
    def test_long_locks_drape_to_the_shoulder_before_parting(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [576, 640],
            "actors": [{"id": "wearer", "model": "Human", "seed": 17,
                        "body": {"woman": True, "hair": 0}, "outfit": "commoner",
                        "equipment": [], "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "side", "position": [1.75, 1.22, 0],
                         "target": [0, 1.17, 0], "fov_degrees": 35}],
            "events": [], "captures": [{"tick": 1, "name": "drape", "camera": "side"}],
        }
        source = self.directory / "drape.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "drape"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        w, h, stride, rows = decode_png((output / "drape.png").read_bytes())
        self.assertEqual((w, h), (576, 640))
        # In profile the cool grey backdrop used to show through a large arch
        # between the warm brown locks and the neck, just below the jaw.
        gaps = []
        for row in rows[348:372]:
            def warm(x):
                return row[x * stride] > row[x * stride + 2] + 2

            hair = [x for x in range(170, 287) if warm(x)]
            self.assertGreater(len(hair), 18)
            gaps.append(sum(not warm(x) for x in range(hair[0], 287)))
        self.assertLess(sum(gaps) / len(gaps), 12, gaps)

    @model_generation.local
    def test_redressed_head_matches_a_cold_render_in_both_outfit_orders(self):
        from render_pixels import decode_png
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        images = {}
        above_choker = {}
        states = {}
        neck_height = 1.122  # The fitted band sits just above this wearer's head joint.
        for initial, final in [("commoner", "commoner"), ("princess", "princess"),
                               ("commoner", "princess"), ("princess", "commoner")]:
            name = f"{initial}-to-{final}"
            script = {
                "version": 1, "hz": 50, "viewport": [320, 320],
                "actors": [{"id": "wearer", "model": "Human", "seed": 17,
                            "body": {"woman": True, "hair": 2}, "outfit": initial,
                            "equipment": [], "position": [0, 0, 0], "yaw": 0}],
                "cameras": [{"id": "neck", "position": [0, neck_height, 1.5],
                             "target": [0, neck_height, 0], "fov_degrees": 10}],
                "events": [{"tick": 1, "actor": "wearer",
                            "operation": {"type": "teleport", "position": [0, 0, 0], "yaw": 0}},
                           {"tick": 1, "actor": "wearer",
                            "operation": {"type": "dress", "outfit": final}}],
                "captures": [{"tick": 0, "name": "initial", "camera": "neck"},
                             {"tick": 1, "name": "head", "camera": "neck"}],
            }
            source = self.directory / f"{name}.json"
            source.write_text(json.dumps(script), encoding="utf-8")
            output = self.directory / name
            window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                                 executable=executable)
            self.assertEqual(window.child.wait(timeout=240), 0,
                             window.stdout_path.read_text(encoding="utf-8")[-3000:])
            manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(manifest["status"], "complete")
            first, last = manifest["captures"]
            before, actor = first["actors"][0], last["actors"][0]
            self.assertEqual(before["composition"]["outfit"], initial)
            self.assertEqual(before["resolved_key"] != actor["resolved_key"], initial != final)
            states[initial, final] = actor
            self.assertEqual(actor["composition"]["outfit"], final)
            self.assertEqual((first["clock_ns"], last["clock_ns"]), ("0", "20000000"))
            width, height, channels, rows = decode_png((output / "head.png").read_bytes())
            self.assertEqual((width, height), (320, 320))
            # The close-up isolates the neck. Quantized darkness tolerates small
            # shading differences while preserving the actual choker silhouette.
            def dark_pixels(top, bottom):
                return [max(rows[y][x * channels:x * channels + 3]) < 80
                        for y in range(int(height * top), int(height * bottom))
                        for x in range(int(width * 0.25), int(width * 0.75))]
            images[initial, final] = dark_pixels(0.46, 0.54)
            if initial == final:
                above_choker[final] = dark_pixels(0.40, 0.44)
        plain, choker = images["commoner", "commoner"], images["princess", "princess"]
        self.assertGreater(sum(choker) - sum(plain), 200,
                           "positive witness: the camera must see the neck ornament")
        self.assertLess(sum(a != b for a, b in zip(above_choker["commoner"], above_choker["princess"])), 50,
                        "changing the outfit must leave the skin above the choker visible")
        for initial, final in [("commoner", "princess"), ("princess", "commoner")]:
            self.assertEqual(states[initial, final]["joints"], states[final, final]["joints"],
                             "compare the same explicit pose, not construction versus refreshed idle")
            expected = images[final, final]
            changed = sum(a != b for a, b in zip(images[initial, final], expected))
            self.assertLess(changed, 50, f"{initial} -> {final}: cached head must match cold render")

    @model_generation.local
    def test_yeti_surface_coat_presents_around_the_body_during_motion(self):
        from render_pixels import decode_png
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        source = CLIENT / "review-scripts/yeti-coat.json"
        output = self.directory / "yeti-coat"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable)
        self.assertEqual(window.child.wait(timeout=240), 0,
                         window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(report["status"], "complete")
        expected = {f"{view}-{pose}" for view in ("front", "side", "back")
                    for pose in ("rest", "walk", "heavy")}
        self.assertEqual({shot["name"] for shot in report["captures"]}, expected)
        snapshots, images = {}, {}
        for shot in report["captures"]:
            tick = shot["tick"]
            self.assertIn(tick, (0, 25, 50))
            self.assertEqual(shot["clock_ns"], str(tick * 20_000_000))
            self.assertEqual(len(shot["actors"]), 1)
            actor = shot["actors"][0]
            self.assertEqual(actor["id"], "yeti")
            self.assertEqual(actor["composition"]["model"], "Yeti")
            self.assertGreater(actor["root_children"], 0)
            self.assertTrue(all(math.isfinite(v) for frame in actor["joints"].values() for v in frame))
            if tick in snapshots:
                self.assertEqual(actor, snapshots[tick], "camera changes hold the same pose")
            snapshots[tick] = actor
            data = (output / (shot["name"] + ".png")).read_bytes()
            width, height, channels, rows = decode_png(data)
            self.assertEqual((width, height), (640, 640))
            # White fur need not be saturated. Compare with both background
            # edges on this row; either edge can cross the finite floor horizon.
            # Keep the control strip above the cast shadow at the screen bottom.
            def foreground(x, y):
                pixel = rows[y][x * channels:x * channels + 3]
                return min(max(abs(a - b) for a, b in
                               zip(pixel, rows[y][edge * channels:edge * channels + 3]))
                           for edge in (8, 632)) > 20

            presented = sum(foreground(x, y) for y in range(80, 520) for x in range(80, 560))
            self.assertGreater(presented, 10_000, "each view must present a substantial body")
            self.assertFalse(any(foreground(x, y) for y in range(80, 520) for x in range(608, 640)),
                             "the same oracle must reject the empty backdrop and floor")
            images[shot["name"]] = hashlib.sha256(data).digest()
        self.assertNotEqual(snapshots[0]["joints"]["HandR"][:12], snapshots[25]["joints"]["HandR"][:12])
        self.assertNotEqual(snapshots[25]["joints"]["Torso"][:12], snapshots[50]["joints"]["Torso"][:12])
        for view in ("front", "side", "back"):
            self.assertNotEqual(images[view + "-rest"], images[view + "-walk"])
            self.assertNotEqual(images[view + "-walk"], images[view + "-heavy"])

    @model_generation.local
    def test_centaur_replacement_tracks_the_animated_model_in_rendered_frames(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        source = CLIENT / "review-scripts/held-rigs.json"
        output = self.directory / "held-rigs"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0, window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(report["status"], "complete")
        frames = {shot["tick"]: next(a for a in shot["actors"] if a["id"] == "rig1")
                  for shot in report["captures"]}
        self.assertEqual(len(frames), 24)
        for tick, actor in frames.items():
            # The asset's local X axis maps to the authored joint's local Z.
            # Both matrices include the same inherited scale.
            self.assertLess(math.dist(actor["held_transform"][:3], actor["joints"]["CentaurSpear"][8:11]),
                            0.0001, f"visible prop separated from the animation at tick {tick}")
        # Ensure the scene actually exercises a rotation distinct from the hand.
        pose = frames[17]["joints"]
        self.assertGreater(math.dist(pose["HandR"][8:11], pose["CentaurSpear"][8:11]), 0.2)

    @model_generation.local
    def test_centaur_rider_builds_present_and_keep_the_grip_during_motion(self):
        from render_pixels import decode_png
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        source = CLIENT / "review-scripts/centaur-builds.json"
        script = json.loads(source.read_text(encoding="utf-8"))
        output = self.directory / "centaur-builds"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable)
        self.assertEqual(window.child.wait(timeout=240), 0,
                         window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(report["status"], "complete")
        self.assertEqual(len(report["captures"]), 12)
        expected_ids = {actor["id"] for actor in script["actors"]}
        self.assertEqual(len(expected_ids), 6)
        snapshots = {}
        images = {}
        for shot in report["captures"]:
            tick = shot["tick"]
            self.assertIn(tick, (1, 26))
            self.assertEqual(shot["clock_ns"], str(tick * 20_000_000))
            actors = {actor["id"]: actor for actor in shot["actors"]}
            self.assertEqual(set(actors), expected_ids)
            if tick in snapshots:
                self.assertEqual(actors, snapshots[tick], "camera changes must hold the same pose")
            snapshots[tick] = actors
            data = (output / (shot["name"] + ".png")).read_bytes()
            width, height, channels, rows = decode_png(data)
            self.assertEqual((width, height), (640, 640))
            colored = sum(max(rows[y][x * channels:x * channels + 3])
                          - min(rows[y][x * channels:x * channels + 3]) > 25
                          for y in range(160, 560) for x in range(160, 480))
            self.assertGreater(colored, 500, "the GPU capture must contain the colored body, not just floor")
            images[shot["name"]] = hashlib.sha256(data).digest()

        def hand_in_torso(actor):
            torso, hand = actor["joints"]["Torso"], actor["joints"]["HandR"]
            self.assertTrue(all(math.isfinite(v) for v in torso + hand))
            delta = [hand[index] - torso[index] for index in range(12, 15)]
            # Bone frames carry uniform creature scale. Project onto their
            # orthogonal axes to compare anatomy independently of world scale.
            return [sum(d * v for d, v in zip(delta, torso[start:start + 3]))
                    / sum(v * v for v in torso[start:start + 3]) for start in (0, 4, 8)]

        for requested in script["actors"]:
            identity = requested["id"]
            rest, walking = snapshots[1][identity], snapshots[26][identity]
            self.assertEqual(rest["composition"]["model"], "Centaur")
            self.assertEqual(rest["composition"]["body"], walking["composition"]["body"])
            self.assertGreater(rest["root_children"], 0)
            self.assertEqual(rest["root_children"], walking["root_children"])
            self.assertEqual(rest["position"], requested["position"], "capture refreshed rest before the first stride")
            self.assertAlmostEqual(walking["position"][2], 24 * 0.65 / 50, places=5)
            self.assertNotEqual(rest["joints"]["HandR"][:12], walking["joints"]["HandR"][:12])
            self.assertNotEqual(images[identity + "-rest"], images[identity + "-walk"])
            for actor in (rest, walking):
                local = hand_in_torso(actor)
                self.assertTrue(0.30 < math.hypot(local[1], local[2]) < 0.65,
                                "the spear grip must stay beyond the elbow during the held pose")
        for sex in ("man", "woman"):
            for tick in (1, 26):
                hands = [hand_in_torso(snapshots[tick][f"{build}-{sex}"])
                         for build in ("slender", "average", "sturdy")]
                widths = [abs(hand[0]) for hand in hands]
                self.assertTrue(widths[1] > widths[0] * 1.04 and widths[2] > widths[1] * 1.04,
                                f"{sex}/{tick}: rendered shoulder spacing must follow build: {widths}")
                for hand in hands:
                    self.assertAlmostEqual(hand[1], hands[1][1], places=4,
                                           msg="fullness must not stretch the arm's reach")
                    self.assertAlmostEqual(hand[2], hands[1][2], places=4,
                                           msg="fullness must not move the weapon out of its grip")

    @model_generation.local
    def test_scripted_review_replays_composition_motion_and_capture_ticks(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [640, 480],
            "actors": [{"id": "woman", "model": "Human", "seed": 7,
                        "body": {"woman": True}, "outfit": "royal-princess",
                        "equipment": [], "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0, 1.2, 3], "target": [0, 0.5, 0], "fov_degrees": 40},
                        {"id": "side", "position": [3, 1.2, 0], "target": [0, 0.5, 0], "fov_degrees": 40}],
            "events": [
                {"tick": 1, "actor": "woman", "operation": {"type": "action", "name": "jump"}},
                {"tick": 1, "actor": "woman", "operation": {"type": "velocity", "value": [1, 0, 0]}},
                {"tick": 5, "actor": "woman", "operation": {"type": "dress", "outfit": "leotard"}},
                {"tick": 5, "actor": "woman", "operation": {"type": "equipment", "items": ["breastplate"]}},
            ],
            "captures": [{"tick": 0, "name": "initial-front", "camera": "front"},
                         {"tick": 0, "name": "initial-side", "camera": "side"},
                         {"tick": 10, "name": "moving", "camera": "front"}],
        }
        source = self.directory / "scene.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        manifests = []
        for index in range(2):
            output = self.directory / f"scene-{index}"
            window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                                 executable=executable, extra_env={"RUST_LOG": "info,wgpu_hal=warn"})
            self.assertEqual(window.child.wait(timeout=240), 0, window.stdout_path.read_text(encoding="utf-8")[-3000:])
            manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(manifest["status"], "complete")
            shots = manifest["captures"]
            self.assertEqual([s["tick"] for s in shots], [0, 0, 10])
            self.assertEqual([s["clock_ns"] for s in shots], ["0", "0", "200000000"])
            self.assertEqual(shots[0]["actors"], shots[1]["actors"], "camera changes cannot age the pose")
            actor = shots[2]["actors"][0]
            # Velocity begins at tick 1; capture tick 10 follows nine intervals.
            self.assertAlmostEqual(actor["position"][0], 9 / 50, places=5)
            self.assertEqual(actor["composition"]["outfit"], "leotard")
            self.assertEqual(actor["composition"]["equipment"], ["breastplate"])
            self.assertEqual(actor["action"]["name"], "Jump")
            self.assertEqual(actor["root_children"], shots[0]["actors"][0]["root_children"], "same-tick changes must not leave duplicate rigs")
            self.assertNotEqual(actor["joints"], shots[0]["actors"][0]["joints"], "joint pose must actually animate")
            self.assertGreater(actor["action"]["phase"], 0)
            for shot in shots:
                image = (output / (shot["name"] + ".png")).read_bytes()
                self.assertEqual(image[:8], b"\x89PNG\r\n\x1a\n")
                self.assertEqual(struct.unpack(">II", image[16:24]), (640, 480))
                self.assertGreater(len(image), 4096)
                self.assertTrue(shot["renderer"]["name"])
            manifests.append(manifest)
        self.assertEqual([s["actors"] for s in manifests[0]["captures"]],
                         [s["actors"] for s in manifests[1]["captures"]], "resolved poses replay independently of renderer delay")

    @model_generation.local
    def test_scripted_motion_events_apply_at_their_timestamp(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        expected = [(0, 0.0), (10, 0.0), (11, 0.02), (19, 0.18),
                    (20, 1.0), (21, 1.04), (30, 1.4), (31, 1.4)]
        script = {
            "version": 1, "hz": 50, "viewport": [640, 480],
            "actors": [{"id": "actor", "model": "Human", "seed": 7,
                        "body": {"woman": False}, "outfit": "ranger", "equipment": [],
                        "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0, 1, 3],
                         "target": [0, 0.5, 0], "fov_degrees": 45}],
            "events": [
                {"tick": 10, "actor": "actor", "operation": {"type": "velocity", "value": [1, 0, 0]}},
                {"tick": 20, "actor": "actor", "operation": {"type": "teleport", "position": [1, 0, 0], "yaw": 90}},
                {"tick": 20, "actor": "actor", "operation": {"type": "velocity", "value": [3, 0, 0]}},
                {"tick": 20, "actor": "actor", "operation": {"type": "velocity", "value": [2, 0, 0]}},
                {"tick": 30, "actor": "actor", "operation": {"type": "velocity", "value": [0, 0, 0]}},
            ],
            "captures": [{"tick": tick, "name": f"boundary-{tick}", "camera": "front"}
                         for tick, _ in expected],
        }
        source = self.directory / "event-boundaries.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "event-boundaries"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable)
        self.assertEqual(window.child.wait(timeout=240), 0,
                         window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(report["status"], "complete")
        self.assertEqual([shot["tick"] for shot in report["captures"]], [tick for tick, _ in expected])
        for shot, (tick, x) in zip(report["captures"], expected):
            with self.subTest(tick=tick):
                position = shot["actors"][0]["position"]
                self.assertAlmostEqual(position[0], x, places=5,
                                       msg="events affect the following interval, never the preceding one")
                self.assertEqual(position[1:], [0.0, 0.0])

    @model_generation.local
    def test_matching_gloves_and_boots_reuse_meshes_across_uniforms(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        scene = json.loads((CLIENT / "review-scripts/faction-wardrobe.json").read_text(encoding="utf-8"))
        scene["actors"] = scene["actors"][:4]
        scene["cameras"] = scene["cameras"][:1]
        scene["captures"] = scene["captures"][:1]
        for i, actor in enumerate(scene["actors"]):
            finish = "royal" if i == 3 else "crimson"
            items = [f"riding-gloves:{finish}", f"riding-boots:{finish}"]
            if i == 2:
                items.append("shield:solar")
            actor.update(model="Human", outfit="native", body={"woman": True, "hair": 1}, equipment=items)
        source = self.directory / "uniforms.json"
        source.write_text(json.dumps(scene), encoding="utf-8")
        output = self.directory / "uniforms"
        window = self.launch("tor-client-3d", [
            "--scene-script", source, "--capture", output, "--offscreen",
        ], executable=executable, extra_env={"TOR_3D_PROFILE_BUILD": "1"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(len(report["captures"][0]["actors"]), 4)
        builds = [line for line in window.stderr_path.read_text(encoding="utf-8").splitlines()
                  if "3d_model_build key=" in line]
        # Two finishes and one closed left grip. All four tunics remain distinct.
        for part, expected in (("torso", 4), ("handl", 3), ("handr", 2), ("foot", 2)):
            with self.subTest(part=part):
                self.assertEqual(sum(f'/{part}"' in line for line in builds), expected)

    @model_generation.local
    def test_accessory_dyes_and_helmet_body_reuse(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        scene = json.loads((CLIENT / "review-scripts/faction-wardrobe.json").read_text(encoding="utf-8"))
        scene["actors"] = scene["actors"][:4]
        scene["cameras"] = scene["cameras"][:1]
        scene["captures"] = scene["captures"][:1]

        def capture(name):
            source = self.directory / (name + ".json")
            source.write_text(json.dumps(scene), encoding="utf-8")
            output = self.directory / name
            window = self.launch("tor-client-3d", [
                "--scene-script", source, "--capture", output, "--offscreen",
            ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low", "TOR_3D_PROFILE_BUILD": "1"},
                capture_stderr=True)
            self.assertEqual(window.child.wait(timeout=180), 0)
            return output, window.stderr_path.read_text(encoding="utf-8")

        for i, actor in enumerate(scene["actors"]):
            items = ["plate-mail:crimson", "hooded-cloak:royal"]
            if i:
                items.append(("", "crested-helmet:royal", "crested-helmet:crimson", "fedora:verdant")[i])
            actor.update(model="Human", outfit="native", livery="solar",
                         body={"woman": True, "hair": 1}, equipment=items)
        _, log = capture("helmets")
        builds = [line for line in log.splitlines() if "3d_model_build key=" in line]
        for part, expected in (("head", 4), ("torso", 2), ("hips", 2), ("template/skirt", 2),
                               ("template/skirt1", 2), ("peplum", 2)):
            with self.subTest(part=part):
                self.assertEqual(sum(f'/{part}"' in line for line in builds), expected)

        styles = (("Human", "pharaoh", "crimson"), ("Human", "genie", "royal"),
                  ("Nymph", "native", "crimson"), ("Leprechaun", "native", "royal"))
        for actor, (model, outfit, dye) in zip(scene["actors"], styles):
            actor.update(model=model, outfit=outfit, livery=dye,
                         body={"woman": model != "Leprechaun", "hair": 1}, equipment=[])
        output, _ = capture("accessories")
        _, _, stride, rows = decode_png((output / "company.png").read_bytes())
        # The close-cut Pharaoh skirt should cover both knees at idle.
        knees = [row[x * stride:x * stride + 3] for row in rows[386:472] for x in range(312, 370)]
        self.assertLess(sum(r > 140 and g > 100 and r > b + 30 for r, g, b in knees), 30)
        # The Nymph's leafy crown and hip panels should follow the crimson bodice.
        for top, bottom in ((245, 257), (377, 406)):
            with self.subTest(top=top):
                pixels = [row[x * stride:x * stride + 3] for row in rows[top:bottom] for x in range(930, 990)]
                self.assertLess(sum(g > r + 15 and g > b + 15 for r, g, b in pixels), 10)
                self.assertGreater(sum(r > g + 35 and r > b + 25 for r, g, b in pixels), 20)

    @model_generation.local
    def test_sentinel_sleeves_retain_house_colors_under_leather(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        scene = json.loads((CLIENT / "review-scripts/faction-wardrobe.json").read_text(encoding="utf-8"))
        scene["actors"] = scene["actors"][:4]
        scene["cameras"] = scene["cameras"][:1]
        scene["captures"] = scene["captures"][:1]
        for i, actor in enumerate(scene["actors"]):
            actor.update(model="Sentinel", outfit="native", body={"woman": i < 2},
                         livery=("royal", "crimson")[i % 2], equipment=["leather"])
        source = self.directory / "guards.json"
        source.write_text(json.dumps(scene), encoding="utf-8")
        output = self.directory / "guards"
        window = self.launch("tor-client-3d", [
            "--scene-script", source, "--capture", output, "--offscreen",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        _, _, stride, rows = decode_png((output / "company.png").read_bytes())
        # Sample both sleeves between the leather shoulder caps and bracers.
        for column, center in enumerate((344, 652, 960, 1268)):
            channel = (2, 0)[column % 2]
            for side in (-1, 1):
                with self.subTest(column=column, side=side):
                    pixels = [row[x * stride:x * stride + 3] for row in rows[316:340]
                              for x in (center + side * offset for offset in range(35, 47))]
                    self.assertGreater(sum(p[channel] > max(p[1], p[2 - channel]) + 25
                                           for p in pixels), 50)

    @model_generation.local
    def test_arm_meshes_follow_plate_and_cuffs_across_cloak_changes(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        scene = json.loads((CLIENT / "review-scripts/faction-wardrobe.json").read_text(encoding="utf-8"))
        scene["actors"] = scene["actors"][:4]
        scene["cameras"] = scene["cameras"][:1]
        scene["captures"] = scene["captures"][:1]
        for i, actor in enumerate(scene["actors"]):
            items = ["plate-mail:royal" if i == 3 else "plate-mail:crimson"]
            if i:
                items.append("opera-cloak:royal" if i == 1 else "hooded-cloak:verdant")
            if i == 2:
                items.append("riding-gloves:solar")
            actor.update(model="Human", outfit="native", livery="solar", body={"woman": True}, equipment=items)
        scene["cameras"].append({"id": "back", "position": [-25, 1.5, -5.3],
                                 "target": [-25, 0.54, 0], "fov_degrees": 32})
        scene["captures"].append({"name": "back", "camera": "back", "tick": 36})
        source = self.directory / "sleeves.json"
        source.write_text(json.dumps(scene), encoding="utf-8")
        output = self.directory / "sleeves"
        window = self.launch("tor-client-3d", [
            "--scene-script", source, "--capture", output, "--offscreen",
        ], executable=executable, extra_env={"TOR_3D_PROFILE_BUILD": "1"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(len(report["captures"][0]["actors"]), 4)
        builds = [line for line in window.stderr_path.read_text(encoding="utf-8").splitlines()
                  if "3d_model_build key=" in line]
        # The front belt point must never emerge through the backs of the
        # green and blue cloaks. Skip the fourth cloak, which is itself gold.
        from render_pixels import decode_png
        width, height, channels, rows = decode_png((output / "back.png").read_bytes())
        self.assertEqual((width, height), (1600, 600))
        for center in (320, 640, 960):
            patch = [rows[y][x * channels:x * channels + 3]
                     for y in range(367, 408) for x in range(center - 25, center + 25)]
            with self.subTest(cloak=center):
                self.assertGreater(sum(max(g, b) > r + 6 for r, g, b in patch), 1200)
                self.assertLess(sum(r > g + 8 and r > b + 30 for r, g, b in patch), 12)
        # Both plate finishes are distinct. Only the forearms carry glove cuffs.
        for part, expected in (("arml", 2), ("armr", 2), ("forel", 3), ("forer", 3)):
            with self.subTest(part=part):
                self.assertEqual(sum(f'/{part}"' in line for line in builds), expected)

    @model_generation.local
    def test_torso_survives_glove_and_boot_swaps_but_changes_with_shirt(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        looks = [["hawaiian-shirt"], ["hawaiian-shirt", "boots"],
                 ["hawaiian-shirt", "riding-gloves"], ["t-shirt", "riding-gloves"],
                 ["t-shirt", "riding-gloves", "riding-boots"],
                 ["t-shirt", "fencing-gloves", "riding-boots"]]
        script = {
            "version": 1, "hz": 50, "viewport": [480, 640],
            "actors": [{"id": "wearer", "model": "Human", "seed": 18,
                        "body": {}, "outfit": "native", "equipment": looks[0],
                        "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0, 1, 3], "target": [0, 0.5, 0], "fov_degrees": 45}],
            "events": [{"tick": i, "actor": "wearer", "operation": {"type": "equipment", "items": items}}
                       for i, items in enumerate(looks) if i],
            "captures": [{"tick": i, "name": f"look{i}", "camera": "front"} for i in range(len(looks))],
        }
        source = self.directory / "swaps.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "swaps"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, extra_env={"TOR_3D_PROFILE_BUILD": "1"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0,
                         window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(report["status"], "complete")
        self.assertEqual(len(report["captures"]), len(looks))
        for shot, items in zip(report["captures"], looks):
            self.assertCountEqual(shot["actors"][0]["composition"]["equipment"], items)
        builds = [line for line in window.stderr_path.read_text(encoding="utf-8").splitlines()
                  if "3d_model_build key=" in line]
        # Native and generic boots differ above the ankle but share the foot.
        # Riding boots change both. Both short shirts expose the same forearm,
        # while bare wrists and each of the two glove cuffs have distinct meshes.
        extra = {"fore", "handl", "handr", "shinl", "shinr"}
        for part in ("torso", "hips", "arml", "armr", "handl", "handr", "shinl", "shinr", "foot", "fore"):
            with self.subTest(part=part):
                matches = [line for line in builds if f'/{part}"' in line]
                self.assertEqual(len(matches), 3 if part in extra else 2, matches)

    @model_generation.local
    def test_moving_actions_keep_the_walking_gait(self):
        names = ("control", "jump", "gesture", "focus")
        script = {
            "version": 1, "hz": 50, "viewport": [640, 360],
            "actors": [{"id": name, "model": "Human", "seed": 17, "body": {"woman": False, "hair": 0},
                        "outfit": "native", "equipment": [], "position": [x, -0.5, -2.4], "yaw": 0}
                       for name, x in zip(names, (-2.1, -0.7, 0.7, 2.1))],
            "cameras": [{"id": "side", "position": [-4, 3, 7], "target": [0, 0.8, 1], "fov_degrees": 45}],
            "events": [{"actor": name, "tick": 1, "operation": {"type": "velocity", "value": [0, 0, 2.96]}}
                       for name in names],
            "captures": [{"tick": t, "name": f"t{t}", "camera": "side"} for t in (*range(39, 47), 60, 69, *range(78, 83), *range(92, 101))],
        }
        for action in names[1:]:
            script["events"].append({"actor": action, "tick": 40, "operation": {"type": "action", "name": action}})
        for action in ("gesture", "focus"):
            script["events"].append({"actor": action, "tick": 101, "operation": {"type": "action", "name": action}})
            script["events"].append({"actor": action, "tick": 103,
                                     "operation": {"type": "velocity", "value": [2.96, 0, 0]}})
        script["events"].sort(key=lambda event: event["tick"])
        script["captures"].append({"tick": 116, "name": "corner", "camera": "side"})
        source = self.directory / "jump.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "jump"
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0, window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        frames = {s["tick"]: {a["id"]: a for a in s["actors"]} for s in report["captures"]}
        self.assertEqual(frames[40]["jump"]["action"], {"name": "Jump", "phase": 0.0})
        self.assertIsNone(frames[98]["jump"]["action"])
        self.assertGreater(frames[69]["jump"]["joints"]["Hips"][13] -
                           frames[69]["control"]["joints"]["Hips"][13], 0.2)

        def offset(tick, actor, joint):
            joints = frames[tick][actor]["joints"]
            return [a - b for a, b in zip(joints[joint][12:15], joints["Hips"][12:15])]

        for joint in ("HandL", "HandR", "FootL", "FootR"):
            for tick in (*range(40, 47), *range(93, 101)):
                # The swing foot already moves up to 0.152 units per 20 ms
                # at this speed. Check both sides of the handoff for spikes.
                travel = math.dist(offset(tick - 1, "jump", joint), offset(tick, "jump", joint))
                self.assertLess(travel, 0.18, (tick, joint, travel))
            for tick in (40, 97, 98, 99):
                with self.subTest(joint=joint, tick=tick):
                    walk, jump = [math.dist(offset(tick - 1, a, joint), offset(tick, a, joint)) for a in names[:2]]
                    self.assertLess(jump, walk + 0.06)

        for action, stop in (("gesture", 80), ("focus", 95)):
            self.assertIsNotNone(frames[116][action]["action"])
            self.assertAlmostEqual(frames[116][action]["yaw"], math.pi / 2, delta=0.15)
            self.assertEqual(frames[40][action]["action"]["phase"], 0.0)
            self.assertGreater(math.dist(offset(60, action, "HandR"), offset(60, "control", "HandR")), 0.12)
            self.assertIsNone(frames[stop + 1][action]["action"])
            for tick in (40, 41, stop - 1, stop, stop + 1):
                for joint in ("FootL", "FootR", "HandL", "HandR"):
                    with self.subTest(action=action, tick=tick, joint=joint):
                        travel = math.dist(offset(tick - 1, action, joint), offset(tick, action, joint))
                        walk = math.dist(offset(tick - 1, "control", joint), offset(tick, "control", joint))
                        self.assertLess(abs(travel - walk), 0.06)

    @model_generation.local
    def test_interrupted_motion_keeps_the_visible_hand_continuous(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = json.loads((CLIENT / "review-scripts/held-interrupt.json").read_text(encoding="utf-8"))
        # Follow the recovery past the end of the transition, including the release frame.
        script["captures"].extend({"tick": t, "name": f"t{t}", "camera": "front"} for t in range(25, 31))
        source = self.directory / "interrupt.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "interrupt"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0, window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        frames = {s["tick"]: {a["id"]: a for a in s["actors"]} for s in report["captures"]}
        self.assertEqual(frames[19]["model1"]["action"], {"name": "Heavy", "phase": 0.0})
        self.assertIsNone(frames[19]["model2"]["action"])

        def rotation_step(a, b):
            # World matrix columns include the actor and hand scales.
            trace = sum(a[i] * b[i] for i in (0, 1, 2, 4, 5, 6, 8, 9, 10))
            trace /= math.hypot(*a[:3]) * math.hypot(*b[:3])
            return math.degrees(math.acos(max(-1, min(1, (trace - 1) / 2))))

        for actor in ("model1", "model2"):
            hands = [frames[t][actor]["joints"]["HandR"] for t in range(18, 31)]
            steps = [rotation_step(a, b) for a, b in zip(hands, hands[1:])]
            # The uninterrupted control already turns 46 degrees per tick.
            self.assertLess(max(steps), 50, (actor, steps))
            self.assertGreater(sum(steps), 65, (actor, steps))
            for joint in ("Hips", "FootL", "FootR"):
                positions = [frames[t][actor]["joints"][joint][12:15] for t in range(18, 31)]
                travel = [math.dist(a, b) for a, b in zip(positions, positions[1:])]
                # The control advances 0.049 units on this tick. Releasing a
                # planted foot used to move it 0.163 units in one frame.
                self.assertLess(max(travel), 0.075, (actor, joint, travel))
                if joint == "FootR":
                    self.assertLess(max(math.dist(p, positions[0]) for p in positions), 0.012)

    @model_generation.local
    def test_humanoid_strike_moves_the_hand_through_the_swing(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [480, 640],
            "actors": [{"id": "actor", "model": "Human", "seed": 7, "body": {"woman": False},
                        "outfit": "native", "equipment": [], "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "side", "position": [-3, 1, 0], "target": [0, 1, 0], "fov_degrees": 45}],
            "events": [{"tick": 1, "actor": "actor", "operation": {"type": "action", "name": "strike"}}],
            "captures": [{"tick": t, "name": f"swing-{t}", "camera": "side"} for t in range(8, 18)],
        }
        source = self.directory / "swing.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "swing"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0, window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        actors = [shot["actors"][0] for shot in report["captures"]]
        self.assertEqual(len(actors), 10)
        self.assertTrue(all(actor["action"]["name"] == "Strike" for actor in actors))
        hand = [actor["joints"]["HandR"][12:15] for actor in actors]
        steps = [math.dist(a, b) for a, b in zip(hand, hand[1:])]
        self.assertGreater(sum(steps), 1.0)
        # No single 20 ms frame should carry a third of the whole swing.
        self.assertLess(max(steps), sum(steps) / 3, steps)

    @model_generation.local
    def test_layered_collar_fits_through_walk_turn_and_strike(self):
        self.check_layered_collar(["hawaiian-shirt", "leather-cloak"])

    @model_generation.local
    def test_short_mantelet_stays_narrow_over_plate(self):
        self.check_layered_collar(["plate-mail", "coarse-mantelet"])

    @model_generation.local
    def test_native_wraps_and_medusa_opening_read_in_the_render(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        models = ("Centaur", "Medusa", "Ghost", "SolidGhost")
        actors = [
            {"id": "a" + str(i), "model": model, "seed": 18,
             "body": {"woman": True, "hair": 2}, "outfit": "native", "equipment": [],
             "position": [(i - 1.5) * 1.24, 0, 0], "yaw": 0}
            for i, model in enumerate(models)
        ]
        script = {
            "version": 1, "hz": 50, "viewport": [1440, 720], "actors": actors,
            "cameras": [{"id": "front", "position": [0, 1.25, 4.3],
                         "target": [0, 1, 0], "fov_degrees": 42}],
            "events": [], "captures": [{"tick": 0, "name": "wraps", "camera": "front"}],
        }
        source = self.directory / "wraps.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "wraps"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        w, h, stride, rows = decode_png((output / "wraps.png").read_bytes())
        self.assertEqual((w, h), (1440, 720))

        def count(left, top, width, height, match):
            return sum(match(*row[x * stride:x * stride + 3])
                       for row in rows[top:top + height] for x in range(left, left + width))

        def gold(r, g, b):
            return r > 122 and r > g + 12 and g > 0.68 * r and g > 1.35 * b

        def teal(r, g, b):
            return g > r + 15 and b > r + 10 and g > 65

        with self.subTest(model="Centaur"):
            self.assertGreater(count(238, 350, 76, 39, gold), 55)
        with self.subTest(model="Medusa"):
            # Keep the gold facing at the sides and the center clear of a bar.
            self.assertLess(count(578, 347, 9, 13, gold), 10)
            self.assertGreater(count(558, 342, 49, 40, gold), 80)
        for model, x in zip(models[2:], (854, 1134)):
            with self.subTest(model=model):
                self.assertGreater(count(x - 23, 358, 46, 45, teal), 30)

    @model_generation.local
    def test_armor_keeps_the_pharaoh_panel_and_sentinel_neckline(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        actors = [
            {"id": "figure" + str(i), "model": model, "seed": 18,
             "body": {"woman": True, "hair": 2}, "outfit": outfit, "equipment": items,
             "position": [(i - 1) * 0.96, 0, 0], "yaw": 0}
            for i, (model, outfit, items) in enumerate((
                ("Human", "pharaoh", ["leather"]), ("Sentinel", "native", []),
                ("Human", "pharaoh", ["plate-mail"])))
        ]
        script = {
            "version": 1, "hz": 50, "viewport": [1200, 800], "actors": actors,
            "cameras": [{"id": "front", "position": [0, 1.1, 2.8],
                         "target": [0, 0.81, 0], "fov_degrees": 42}],
            "events": [], "captures": [{"tick": 0, "name": "armor", "camera": "front"}],
        }
        source = self.directory / "armor.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "armor"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        w, h, stride, rows = decode_png((output / "armor.png").read_bytes())
        self.assertEqual((w, h), (1200, 800))

        def colored_rows(x, y, count, matches):
            return sum(sum(matches(*row[i * stride:i * stride + 3])
                           for i in range(x - 42, x + 42)) >= 12
                       for row in rows[y:y + count])

        for x in (230, 970):
            with self.subTest(panel=x):
                # A broad gold vertical panel must extend well past the tassets.
                def gold(r, g, b):
                    return r > 105 and g > 0.68 * r and g > 1.28 * b
                self.assertGreater(colored_rows(x, 531, 62, gold), 40)
        with self.subTest(model="Sentinel"):
            def skin(r, g, b):
                return r > 120 and r > g + 18 and g > b + 12 and b > 65
            self.assertGreater(colored_rows(600, 280, 65, skin), 10)

    def native_pair_coverage(self, left, right, walking=False):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        actors = [
            {"id": model, "model": model, "seed": 18, "body": {"woman": True, "hair": 2},
             "outfit": "native", "equipment": [], "position": [x, 0, 0], "yaw": 0}
            for model, x in ((left, -0.62), (right, 0.62))
        ]
        script = {
            "version": 1, "hz": 50, "viewport": [800, 720], "actors": actors,
            "cameras": [{"id": "front", "position": [0, 1.25, 4.3],
                         "target": [0, 1, 0], "fov_degrees": 42}],
            "events": [], "captures": [{"tick": 0, "name": "vests", "camera": "front"}],
        }
        if walking:
            script["cameras"].append({"id": "above", "position": [0, 4.2, 5.2],
                                      "target": [0, 1, 0], "fov_degrees": 42})
            script["events"] = [{"tick": 1, "actor": actor["id"],
                                 "operation": {"type": "velocity", "value": [0, 0, 0.6]}}
                                for actor in actors]
            script["captures"] = [{"tick": 26, "name": "vests", "camera": "above"}]
        source = self.directory / "vests.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "vests"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        _, _, stride, rows = decode_png((output / "vests.png").read_bytes())

        # Broad color fields must survive the highlights and hanging hair.
        def coverage(x0, x1, y0, y1, matches):
            return sum(matches(*row[x * stride:x * stride + 3])
                       for row in rows[y0:y1] for x in range(x0, x1))

        return coverage

    @model_generation.local
    def test_native_orc_and_troll_leathers_separate_in_motion(self):
        coverage = self.native_pair_coverage("Orc", "Troll", walking=True)
        # The red belt extends to both sides of the Orc's narrower hanging panel.
        with self.subTest(model="Orc"):
            for x in (279, 313):
                self.assertGreater(coverage(x, x + 9, 428, 443,
                                            lambda r, g, b: r > g * 2 and r > b * 2), 8)
        with self.subTest(model="Troll"):
            # A pale hide strap crosses the dark chest above the waist.
            self.assertGreater(coverage(483, 514, 397, 420,
                                        lambda r, g, b: r > 150 and r > g + 20 and b > 65), 18)
            self.assertGreater(coverage(487, 508, 441, 465,
                                        lambda r, g, b: r > 105 and r > g + 40 and g > b + 10), 60)

    @model_generation.local
    def test_native_wrap_and_coat_facings_read_in_motion(self):
        coverage = self.native_pair_coverage("Phantom", "Leprechaun", walking=True)
        with self.subTest(model="Phantom"):
            # Follow the wrap below the opening, away from the hair and face.
            self.assertGreater(coverage(285, 315, 398, 421,
                                        lambda r, g, b: g > r + 14 and b > r + 25), 24)
        with self.subTest(model="Leprechaun"):
            # The coat frames the plum waistcoat on both sides above the belt.
            for x in (487, 501):
                self.assertGreater(coverage(x, x + 11, 425, 448,
                                            lambda r, g, b: r > 130 and r > g + 8 and g > b + 22), 12)

    @model_generation.local
    def test_female_livery_keeps_the_guard_silhouette_and_markings_without_the_shield(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        output = self.directory / "crimson"
        window = self.launch("tor-client-3d", [
            "--scene-script", CLIENT / "review-scripts/crimson-guard.json", "--capture", output, "--offscreen",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        frames = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        self.assertEqual([f["name"] for f in frames],
                         ["guard", "reverse", "gameplay", "brace", "dodge", "unshielded"])
        _, _, stride, rows = decode_png((output / "unshielded.png").read_bytes())

        def area(x0, x1, y0, y1, pigment):
            return sum(pigment(*row[x * stride:x * stride + 3])
                       for row in rows[y0:y1] for x in range(x0, x1))

        def gold(r, g, b):
            return r > 65 and r > g + 8 and g > b + 24

        def crimson(r, g, b):
            return r > 60 and r > g * 1.7 and r > b * 1.5

        # Check the lower sternum inside the binding. The former shallow
        # opening ended above this band, leaving only gold and plate.
        def skin(r, g, b):
            return r > g + 15 and g > b + 10 and g - b < 45 and b > 53 and r - g < 55

        self.assertGreater(area(463, 485, 388, 400, skin), 70)
        # The chest lion belongs to the bodice, independently of the shield.
        self.assertGreater(area(437, 510, 423, 477, gold), 260)
        self.assertGreater(area(430, 530, 492, 590, crimson), 2600)
        # The sweep of the skirt continues outside the tapered front panel.
        self.assertGreater(area(400, 440, 520, 605, crimson), 120)
        self.assertGreater(area(514, 558, 520, 605, crimson), 120)
        # The upper thigh plate used to cut through the moving side panel.
        exposed = area(511, 526, 511, 530,
                       lambda r, g, b: max(r, g, b) - min(r, g, b) < 36 and b > 52)
        self.assertLess(exposed, 12)
        for x in (449, 505):
            self.assertGreater(area(x - 23, x + 23, 595, 645, gold), 45)
        self.assertGreater(area(430, 525, 255, 328, gold), 75)

    @model_generation.local
    def test_faction_wardrobe_shows_independent_outfit_and_gear_colors(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        output = self.directory / "wardrobe"
        window = self.launch("tor-client-3d", [
            "--scene-script", CLIENT / "review-scripts/faction-wardrobe.json", "--capture", output, "--offscreen",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        captures = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        self.assertEqual(len(captures), 6)
        for frame in captures:
            self.assertEqual(len(frame["actors"]), 24)
            self.assertTrue(all(a["joints"].get("Head") for a in frame["actors"]))

        # The first three columns belong to different houses. In the second
        # line-up their issued equipment deliberately overrides the wearer.
        for name in ("company", "issued"):
            width, _, stride, rows = decode_png((output / (name + ".png")).read_bytes())
            for column, channel in enumerate((0, 2, 1)):
                with self.subTest(group=name, column=column):
                    center = int(width / 2 + (column - 1.5) * 307)
                    pixels = 0
                    for row in rows[125:465]:
                        for x in range(center - 100, center + 100):
                            rgb = row[x * stride:x * stride + 3]
                            if rgb[channel] > max(rgb[(channel + 1) % 3], rgb[(channel + 2) % 3]) + 25:
                                pixels += 1
                    self.assertGreater(pixels, 600)

        # The moving back panels are separate from hoods and harnesses.
        scene = json.loads((CLIENT / "review-scripts/faction-wardrobe.json").read_text(encoding="utf-8"))
        scene["actors"] = scene["actors"][:4]
        scene["cameras"] = scene["cameras"][:1]
        scene["captures"] = scene["captures"][:1]
        for actor, piece in zip(scene["actors"], (
            "hooded-cloak:crimson", "opera-cloak:royal", "piece-of-cloth:verdant", "ornamental-cope:royal"
        )):
            actor.update(model="Human", outfit="native", livery="solar", equipment=[piece], yaw=180)
        script = self.directory / "backs.json"
        script.write_text(json.dumps(scene), encoding="utf-8")
        backs = self.directory / "backs"
        window = self.launch("tor-client-3d", [
            "--scene-script", script, "--capture", backs, "--offscreen",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        width, _, stride, rows = decode_png((backs / "company.png").read_bytes())
        for column, channel in enumerate((0, 2, 1, 2)):
            with self.subTest(cloak=column):
                center = int(width / 2 + (column - 1.5) * 307)
                pixels = 0
                for row in rows[278:360]:
                    for x in range(center - 34, center + 34):
                        rgb = row[x * stride:x * stride + 3]
                        if rgb[channel] > max(rgb[(channel + 1) % 3], rgb[(channel + 2) % 3]) + 20:
                            pixels += 1
                self.assertGreater(pixels, 900)

    @model_generation.local
    def test_silver_and_copper_trim_reach_the_sandal_laces(self):
        from render_pixels import decode_png

        scene = json.loads((CLIENT / "review-scripts/faction-wardrobe.json").read_text(encoding="utf-8"))
        scene["actors"] = scene["actors"][:4]
        scene["cameras"] = scene["cameras"][:1]
        scene["captures"] = scene["captures"][:1]
        for actor, outfit, dye in zip(scene["actors"], ("valkyrie", "valkyrie", "goddess", "goddess"),
                                     ("obsidian", "argent", "obsidian", "argent")):
            actor.update(model="Human", outfit=outfit, livery=dye, body={"woman": True, "hair": 1})
        script = self.directory / "footwear.json"
        script.write_text(json.dumps(scene), encoding="utf-8")
        output = self.directory / "footwear"
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--scene-script", script, "--capture", output, "--offscreen",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        width, _, stride, rows = decode_png((output / "company.png").read_bytes())

        # Inspect the lacing below the split skirts. Skin and the floor
        # contribute almost no bright, cool pixels in this region.
        def silver(column):
            center = int(width / 2 + (column - 1.5) * 307)
            count = 0
            for row in rows[450:478]:
                for x in range(center - 22, center + 22):
                    r, _, b = row[x * stride:x * stride + 3]
                    count += b > 150 and b >= r
            return count

        self.assertGreater(silver(3), silver(2) + 45)

    @model_generation.local
    def test_livery_marks_read_at_distance_and_captured_paint_stays_on_the_shield(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        scene = json.loads((CLIENT / "review-scripts/faction-liveries.json").read_text(encoding="utf-8"))
        # Match the royal guard's recoil with a same-seed control. Change
        # boards partway through the brace, after sampling the captured paint.
        scene["events"].extend([
            {"tick": 58, "actor": "verdant", "operation": {"type": "hit"}},
            {"tick": 61, "actor": "royal", "operation": {"type": "equipment", "items": ["shield:solar"]}},
        ])
        scene["events"].sort(key=lambda event: event["tick"])
        # Sample the interiors of the ten shields, excluding the bright rim.
        centers = (231, 386, 542, 698, 854, 1009, 1164, 1320, 1476, 1632)
        for light in ("daylight", "torch", "shade"):
            output = self.directory / light
            script = self.directory / (light + ".json")
            scene["lighting"] = light
            if light != "daylight":
                scene["events"] = []
                scene["captures"] = [c for c in scene["captures"] if c["name"] == "gameplay"]
            script.write_text(json.dumps(scene), encoding="utf-8")
            window = self.launch("tor-client-3d", [
                "--scene-script", script, "--capture", output, "--offscreen",
            ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
            self.assertEqual(window.child.wait(timeout=180), 0)
            _, _, stride, rows = decode_png((output / "gameplay.png").read_bytes())
            for center, actor in zip(centers, scene["actors"]):
                with self.subTest(light=light, emblem=actor["id"]):
                    levels = []
                    for row in rows[379:391]:
                        for x in range(center - 11, center + 11):
                            r, g, b = row[x * stride:x * stride + 3]
                            levels.append((299 * r + 587 * g + 114 * b) // 1000)
                    levels.sort()
                    low, high = levels[len(levels) // 10], levels[-len(levels) // 10]
                    self.assertGreater(high - low, max(12, high * 0.21))

        frames = json.loads((self.directory / "daylight/manifest.json").read_text(encoding="utf-8"))["captures"]
        poses = {frame["name"]: {a["id"]: a for a in frame["actors"]} for frame in frames}

        def relative(shot, actor, joint):
            state = poses[shot][actor]
            return [p - base for p, base in zip(state["joints"][joint][12:15], state["position"])]

        for joint in ("HandL", "Torso", "Head"):
            with self.subTest(joint=joint):
                brace = relative("brace", "royal", joint)
                self.assertLess(math.dist(brace, relative("brace", "verdant", joint)), 0.002)
                self.assertGreater(math.dist(brace, relative("captured", "royal", joint)), 0.02)

        for shot in ("issued", "captured", "removed"):
            _, _, stride, rows = decode_png((self.directory / "daylight" / (shot + ".png")).read_bytes())
            blue = red = 0
            for row in rows[330:490]:
                for x in range(870, 1070):
                    r, g, b = row[x * stride:x * stride + 3]
                    blue += x < 930 and b > r + 45 and b > g + 25
                    red += x > 950 and r > g + 65 and r > b + 65
            self.assertGreater(blue, 1800, shot)
            if shot == "captured":
                self.assertGreater(red, 5000)
            else:
                self.assertLess(red, 100)

    @model_generation.local
    def test_standing_weight_hit_and_dodge_keep_a_support_foot(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        output = self.directory / "reactions"
        window = self.launch("tor-client-3d", [
            "--scene-script", CLIENT / "review-scripts/standing-reactions.json", "--capture", output,
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        frames = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        self.assertEqual(len(frames), 17)
        from render_pixels import decode_png

        _, _, stride, rows = decode_png((output / "dodge.png").read_bytes())
        # The cream underskirt should stay behind the center of the gray tabard.
        exposed = 0
        for row in rows[333:351]:
            for x in range(630, 646):
                r, g, b = row[x * stride:x * stride + 3]
                exposed += r > 155 and g > 145 and r > b + 20
        self.assertLess(exposed, 18)
        for actor in (0, 1):
            poses = {f["name"]: f["actors"][actor]["joints"] for f in frames}

            def travel(a, b, joint):
                return math.dist(poses[a][joint][12:15], poses[b][joint][12:15])

            feet = ("FootL", "FootR")
            with self.subTest(actor=actor, motion="idle"):
                self.assertGreater(max(travel("stand", f, "Hips") for f in ("breathe", "ready")), 0.005)
                self.assertLess(max(travel("stand", f, foot) for f in ("breathe", "ready") for foot in feet), 0.005)
            with self.subTest(actor=actor, motion="hit"):
                self.assertGreater(travel("ready", "hit", "Head"), 0.09)
                # A sharp chest recoil should lead the hands into the brace.
                onset = ("ready", "impact-1", "impact-2", "impact-3", "hit", "brace", "hit-raised")
                for hand in ("HandL", "HandR"):
                    self.assertLess(max(travel(a, b, hand) for a, b in zip(onset, onset[1:])), 0.070)
                    self.assertGreater(max(travel("ready", f, hand) for f in onset), 0.08)
                self.assertLess(max(travel("ready", "hit", foot) for foot in feet), 0.005)
            with self.subTest(actor=actor, motion="dodge"):
                self.assertGreater(travel("guard", "dodge", "Head"), 0.22)
                planted, step = sorted(travel("guard", "dodge", foot) for foot in feet)
                self.assertLess(planted, 0.005)
                self.assertGreater(step, 0.09)
                self.assertLess(max(travel("guard", "rest", foot) for foot in feet), 0.005)

    @model_generation.local
    def test_cast_and_hex_launch_from_the_posed_hands(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        output = self.directory / "spells"
        window = self.launch("tor-client-3d", [
            "--scene-script", CLIENT / "review-scripts/spell-release.json", "--capture", output,
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        frames = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        shots = {frame["name"]: frame for frame in frames}
        self.assertNotIn("spell_origins", shots["ready"])
        cast, hex_shot = shots["cast"], shots["hex"]
        self.assertEqual(len(cast["spell_origins"]), 1)
        self.assertEqual(len(hex_shot["spell_origins"]), 2)
        self.assertEqual(cast["spell_origins"][0], hex_shot["spell_origins"][0])
        self.assertEqual(hex_shot["spell_origins"], shots["flight"]["spell_origins"])
        right = cast["actors"][0]["joints"]["HandR"][12:15]
        hands = hex_shot["actors"][1]["joints"]
        center = [(a + b) / 2 for a, b in zip(hands["HandL"][12:15], hands["HandR"][12:15])]
        for index, expected in enumerate((right, center)):
            with self.subTest(spell=index):
                self.assertLess(math.dist(hex_shot["spell_origins"][index], expected), 0.001)

    @model_generation.local
    def test_fey_filch_draws_the_reaching_hand_back_to_the_belt(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        output = self.directory / "filch"
        window = self.launch("tor-client-3d", [
            "--scene-script", CLIENT / "review-scripts/fey-filch.json", "--capture", output,
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        frames = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        self.assertEqual(len(frames), 12)
        for actor in (0, 1):
            with self.subTest(actor=actor):
                def forward(frame):
                    pose = frame["actors"][actor]["joints"]
                    return pose["HandR"][14] - pose["Hips"][14]

                reach, pull, pocket = map(forward, frames[4:10:2])
                self.assertGreater(reach, 0.32)
                self.assertGreater(reach, pull)
                self.assertGreater(pull, pocket)
                self.assertLess(pocket, 0.4 * reach)
                self.assertGreater(pocket, 0.04)

    @model_generation.local
    def test_phantom_walk_opens_the_arms_and_shows_the_binding_in_profile(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        output = self.directory / "phantom"
        window = self.launch("tor-client-3d", [
            "--scene-script", CLIENT / "review-scripts/phantom-walk.json", "--capture", output,
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        frames = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        self.assertEqual(len(frames), 7)

        def span(actor):
            joints = actor["joints"]
            return joints["HandL"][12] - joints["HandR"][12]

        gaps = [span(a) - span(b) for a, b in (f["actors"] for f in frames)]
        with self.subTest(motion="drift"):
            self.assertGreater(min(gaps), 0.14, gaps)
            self.assertGreater(max(gaps) - min(gaps), 0.07, gaps)
        _, _, stride, rows = decode_png((output / "profile.png").read_bytes())
        # The near cuff carries the blue of the wrap below the hair.
        blue = 0
        for row in rows[258:299]:
            for x in range(404, 478):
                r, g, b = row[x * stride:x * stride + 3]
                blue += g > r + 22 and b > r + 32
        self.assertGreater(blue, 10)

    @model_generation.local
    def test_zombie_shamble_has_a_staggered_reach_and_a_visible_torn_patch(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        output = self.directory / "shamble"
        window = self.launch("tor-client-3d", [
            "--scene-script", CLIENT / "review-scripts/zombie-walk.json", "--capture", output,
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        frames = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        self.assertEqual(len(frames), 6)
        for index in (0, 1):
            joints = [frame["actors"][index]["joints"] for frame in frames]
            separation = [pose["HandL"][13] - pose["HandR"][13] for pose in joints]
            with self.subTest(actor=index):
                self.assertGreater(max(separation), 0.23, separation)
                self.assertGreater(max(separation) - min(separation), 0.12, separation)
            _, _, stride, rows = decode_png((output / "reach.png").read_bytes())
            # Warm linen below each belt must still show between the reaching arms.
            center = (249, 611)[index]
            linen = 0
            for row in rows[301:339]:
                for x in range(center - 40, center + 41):
                    r, g, b = row[x * stride:x * stride + 3]
                    linen += r > g > 104 and g > b + 10
            with self.subTest(hem=index):
                self.assertGreater(linen, 85)

    @model_generation.local
    def test_native_vest_yoke_and_mended_shirt_read_above_the_belt(self):
        coverage = self.native_pair_coverage("Hobgoblin", "Zombie")
        with self.subTest(model="Hobgoblin"):
            self.assertGreater(coverage(243, 283, 362, 389,
                                        lambda r, g, b: g > r + 30 and b > r + 15), 100)
        with self.subTest(model="Zombie"):
            self.assertGreater(coverage(523, 547, 349, 366,
                                        lambda r, g, b: g > 140 and g > b + 8 and r > g), 60)
            self.assertGreater(coverage(519, 548, 392, 414,
                                        lambda r, g, b: g > 105 and g > b + 8 and r > g), 55)

    @model_generation.local
    def test_scarf_cowl_and_robe_keep_the_front_cut_visible(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        actors = [
            {"id": model, "model": model, "seed": 18, "body": {"woman": True, "hair": 2},
             "outfit": "adventurer" if model == "Human" else "native",
             "equipment": ["robe"] if model == "Human" else [],
             "position": [(i - 1) * 0.96, 0, 0], "yaw": 0}
            for i, model in enumerate(("Scout", "Mage", "Human"))
        ]
        script = {
            "version": 1, "hz": 50, "viewport": [1200, 800], "actors": actors,
            "cameras": [{"id": "front", "position": [0, 1.1, 2.8],
                         "target": [0, 0.81, 0], "fov_degrees": 42}],
            "events": [{"tick": 1, "actor": "Human", "operation": {
                "type": "teleport", "position": [0, 0, 0], "yaw": 180}},
                {"tick": 1, "actor": "Mage", "operation": {
                    "type": "teleport", "position": [0.96, 0, 0], "yaw": 180}}],
            "captures": [{"tick": 0, "name": "cuts", "camera": "front"},
                         {"tick": 5, "name": "back", "camera": "front"}],
        }
        source = self.directory / "cuts.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "cuts"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        w, h, stride, rows = decode_png((output / "cuts.png").read_bytes())
        self.assertEqual((w, h), (1200, 800))

        # Fixed wearer and light. Sample below the chin, above the lacing.
        # Require a continuous patch of warm skin rather than a single glint.
        def skin(row, x):
            r, g, b = row[x * stride:x * stride + 3]
            return r > 120 and r > g + 16 and g > b + 10 and g > 85

        for actor, center in zip(actors, (230, 600, 970)):
            with self.subTest(model=actor["model"]):
                widths = [sum(skin(row, x) for x in range(center - 15, center + 15))
                          for row in rows[294:313]]
                self.assertGreaterEqual(sum(width >= 12 for width in widths), 9)

        # A covered short sleeve must not push a shelf out of the robe.
        def robe_span(y):
            row = rows[y]
            red = [x for x in range(820, 1100) if row[x * stride] > 1.6 * row[x * stride + 1]]
            self.assertTrue(red)
            return max(red) - min(red)

        with self.subTest(view="shoulder"):
            self.assertLess(max(map(robe_span, range(302, 318))), 1.10 * robe_span(343))

        # The full-length wrap covers the trousers across the rear hips.
        _, _, stride, rows = decode_png((output / "back.png").read_bytes())
        with self.subTest(view="back"):
            for row in rows[446:490]:
                self.assertGreater(sum(row[x * stride] > 1.65 * row[x * stride + 1]
                                       for x in range(570, 630)), 50)

    @model_generation.local
    def test_opera_cloak_shows_a_fold_of_red_lining_from_behind(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [480, 640],
            "actors": [{"id": "wearer", "model": "Human", "seed": 18,
                        "body": {"woman": True, "hair": 2}, "outfit": "leotard",
                        "equipment": ["opera-cloak"], "position": [0, 0, 0], "yaw": 180}],
            "cameras": [{"id": "rear", "position": [0, 1.1, 2.8],
                         "target": [0, 0.81, 0], "fov_degrees": 42}],
            "events": [], "captures": [{"tick": 0, "name": "opera", "camera": "rear"}],
        }
        source = self.directory / "opera.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "opera"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        w, h, stride, rows = decode_png((output / "opera.png").read_bytes())
        self.assertEqual((w, h), (480, 640))
        # A broad flash of lining on one side, clear of the neck hardware.
        def crimson(row, x):
            r, g, b = row[x * stride:x * stride + 3]
            return r > 55 and r > 2 * max(g, b)

        exposed = [sum(crimson(row, x) for x in range(65, 230)) for row in rows[336:530]]
        self.assertGreater(sum(width >= 10 for width in exposed), 40)
        self.assertLess(sum(exposed), 8000)

    @model_generation.local
    def test_cope_side_embroidery_is_visible_on_the_fitted_cloth(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [720, 900],
            "actors": [{"id": "wearer", "model": "Human", "seed": 18,
                        "body": {}, "outfit": "native", "equipment": ["plate-mail", "ornamental-cope"],
                        "position": [0, 0, 0], "yaw": 180}],
            "cameras": [{"id": "rear", "position": [0, 1.3, 2.12],
                         "target": [0, 0.945, 0], "fov_degrees": 39}],
            "events": [], "captures": [{"tick": 0, "name": "cope", "camera": "rear"}],
        }
        source = self.directory / "cope.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "cope"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0,
                         window.stdout_path.read_text(encoding="utf-8")[-3000:])
        w, h, stride, rows = decode_png((output / "cope.png").read_bytes())
        self.assertEqual((w, h), (720, 900))

        def warmth(row, x):
            return row[x * stride] - row[x * stride + 2]

        # Either side of the stem, above the navy band. Compare red minus
        # blue across two pixels to ignore slowly varying light on the folds.
        for left in (205, 430):
            edges = sum(abs(warmth(row, x + 2) - warmth(row, x)) > 30
                        for row in rows[700:755] for x in range(left, left + 85))
            self.assertGreater(edges, 50, left)
        blue = sum(warmth(row, x) < -35 for row in rows[810:833] for x in range(210, 510))
        self.assertGreater(blue, 800)

    @model_generation.local
    def test_plate_cope_keeps_attachment_through_strike(self):
        self.check_layered_collar(["plate-mail", "ornamental-cope"])

    def check_layered_collar(self, equipment):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [480, 640],
            "actors": [{"id": "wearer", "model": "Human", "seed": 18,
                        "body": {}, "outfit": "native", "equipment": equipment,
                        "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0, 1, 3], "target": [0, 0.5, 0], "fov_degrees": 45}],
            "events": [{"tick": tick, "actor": "wearer", "operation": operation}
                       for tick, operation in [
                           (1, {"type": "velocity", "value": [0.4, 0, 0]}),
                           (40, {"type": "velocity", "value": [0, 0, -0.4]}),
                           (80, {"type": "velocity", "value": [0, 0, 0]}),
                           (85, {"type": "action", "name": "strike"}),
                       ]],
            "captures": [{"tick": tick, "name": name, "camera": "front"}
                         for tick, name in [(0, "rest"), (28, "walk"), (65, "turn"), (93, "strike")]],
        }
        source = self.directory / "collar.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "collar"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0,
                         window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(report["status"], "complete")
        self.assertEqual([shot["name"] for shot in report["captures"]], ["rest", "walk", "turn", "strike"])
        for shot in report["captures"]:
            self.assertTrue((output / (shot["name"] + ".png")).is_file())
            contact = shot["actors"][0]["cloth_contact"]
            self.assertEqual(contact["cloaks"], [], shot["name"])
            self.assertEqual(contact["solver_fallbacks"], 0, shot["name"])
            panel, = contact["layers"]
            self.assertEqual(panel["layer"], "high_back")
            self.assertEqual(panel.get("skin_joints"), 20)
            self.assertEqual(panel.get("pattern_uvs"), "ornamental-cope" in equipment)
            self.assertLess(panel["pin_error"], 0.0001)
            self.assertEqual(panel["mesh"], report["captures"][0]["actors"][0]["cloth_contact"]["layers"][0]["mesh"])
            self.assertEqual(panel["style"], equipment[-1])
            self.assertEqual(panel["solves"], 0)
            self.assertLess(panel["top_max_z"], -0.1)
            self.assertTrue(0.14 < panel["anchor_width"] < 0.26)
            self.assertGreater(panel["hem_width"], 2 * panel["anchor_width"])
            if "coarse-mantelet" in equipment:
                self.assertLess(panel["hem_width"], 3 * panel["anchor_width"])
            if shot["name"] == "rest":
                rest = panel["hem"]
            elif shot["name"] == "walk":
                self.assertNotEqual(panel["hem"], rest)

    @model_generation.local
    def test_scripted_redress_releasing_a_cloak_still_captures(self):
        # Redressing frees the old outfit's wearer-owned meshes (here the
        # paladin's cloak); readiness must wait only for what is drawn now.
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [480, 640],
            "actors": [{"id": "actor", "model": "Human", "seed": 7,
                        "body": {"woman": True}, "outfit": "paladin", "equipment": [],
                        "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0, 1, 3], "target": [0, 0.5, 0], "fov_degrees": 45}],
            "events": [{"tick": 2, "actor": "actor", "operation": {"type": "dress", "outfit": "barbarian"}}],
            "captures": [{"tick": 1, "name": "paladin", "camera": "front"},
                         {"tick": 3, "name": "barbarian", "camera": "front"}],
        }
        source = self.directory / "redress.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "redress"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable)
        self.assertEqual(window.child.wait(timeout=240), 0,
                         window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(report["status"], "complete")
        self.assertEqual([shot["name"] for shot in report["captures"]], ["paladin", "barbarian"])
        self.assertTrue((output / "barbarian.png").is_file())

    @model_generation.local
    def test_startup_splash_presents_before_world_start_and_enters_with_eggs(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix),
            "--scenario", CLIENT / "scenarios/crowd-hundred", "--seed", "7", "--distance", "34",
            "--save-root", self.directory / "startup-saves", "--capture", self.directory / "startup-captures",
            "--capture-every", "0.4", "--quit-after", "120",
        ], executable=executable, extra_env={"TOR_3D_PROFILE_BUILD": "1"}, capture_stderr=True)
        shown = self.frame(window, lambda frame: frame.get("type") == "startup_splash" and frame.get("event") == "presented", seconds=45)
        self.own_private_backend_cleanup(shown["pid"])
        self.assertNotEqual(shown["pid"], window.child.pid)
        self.assertEqual(shown["completed"], 0)
        self.assertTrue(shown["software_presented"], "the first frame must not depend on the game's GPU initialization")
        initial_png = Path(shown["png"]).read_bytes()
        self.assertEqual(initial_png[:8], b"\x89PNG\r\n\x1a\n")
        self.assertGreater(len(initial_png), 4096)
        started = self.frame(window, lambda frame: frame.get("type") == "local_server", seconds=90)
        self.own_private_backend_cleanup(started["pid"])
        steps = [shown]

        def entering(frame):
            if frame.get("type") == "startup_splash" and frame.get("event") == "presented":
                steps.append(frame)
                return frame["completed"] == frame["total"] == 4
            return False

        ready = self.frame(window, entering, seconds=120)
        self.assertEqual([step["completed"] for step in steps], sorted(step["completed"] for step in steps))
        self.assertTrue(any(0 < step["completed"] < 4 for step in steps), "present an intermediate progress milestone")
        self.assertNotEqual(initial_png, Path(ready["png"]).read_bytes(), "the progress display must actually change its pixels")
        frame = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        self.assertGreater(frame["pending_models"], 0, "entering the dungeon must not wait for all hundred models")
        self.assertEqual(frame["failed_models"], 0)
        native = self.native_keys(window)
        self.tap(window, native, "i", lambda frame: frame["panel_open"])
        self.tap(window, native, "Escape", lambda frame: not frame["panel_open"])
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=40), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)
        reports = [json.loads(line) for line in window.stdout_path.read_text(encoding="utf-8").splitlines() if line.startswith("{")]
        self.assertTrue(any(report.get("type") == "startup_splash" and report.get("event") == "closed"
                            and report["pid"] == shown["pid"] for report in reports))
        trace = window.stderr_path.read_text(encoding="utf-8")
        first_render = trace.find("3d_first_render")
        self.assertGreaterEqual(first_render, 0)
        self.assertGreater(trace.find("3d_scene_build "), first_render,
                           "give the environment maps a render frame before building the cave")

    def test_closing_the_startup_splash_cancels_the_client_and_owned_world(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix), "--scenario", ROOT / "scenarios/two-room",
            "--save-root", self.directory / "cancelled-startup", "--quit-after", "120",
        ], executable=executable)
        shown = self.frame(window, lambda frame: frame.get("type") == "startup_splash" and frame.get("event") == "presented", seconds=45)
        self.own_private_backend_cleanup(shown["pid"])
        helper = SimpleNamespace(child=SimpleNamespace(pid=shown["pid"]))
        native = self.native_keys(helper, expected_title="Thresholds of Ruin — Starting")
        native("Escape", True)
        self.assertEqual(window.child.wait(timeout=90), 0)
        reports = [json.loads(line) for line in window.stdout_path.read_text(encoding="utf-8").splitlines() if line.startswith("{")]
        self.assertTrue(any(report.get("event") == "cancelled" and report.get("pid") == shown["pid"] for report in reports))
        for report in reports:
            if report.get("type") != "local_server":
                continue
            host, port = report["address"].rsplit(":", 1)
            try:
                with socket.create_connection((host, int(port)), timeout=2):
                    self.own_private_backend_cleanup(report["pid"])
                    self.fail("cancelling startup left its private server running")
            except OSError:
                pass

    @model_generation.local
    def test_live_models_show_eggs_accept_input_and_replace_them_without_a_new_view(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix),
            "--scenario", CLIENT / "scenarios/crowd", "--seed", "7", "--distance", "16",
            "--save-root", self.directory / "async-model-saves", "--capture", self.directory / "async-models",
            "--capture-every", "0.4", "--quit-after", "180",
        ], executable=executable)
        started = self.frame(window, lambda frame: frame.get("type") == "local_server", seconds=90)
        self.own_private_backend_cleanup(started["pid"])
        loading = self.captured(window, lambda frame: frame["has_control"] and frame["pending_models"] > 0)
        eggs = {actor["target"] for actor in loading["actors"]
                if not actor["model_ready"] and actor["presented_plan"] == "Marker"}
        self.assertTrue(eggs, "actual GPU capture must contain disclosed actors presented as eggs")
        self.assertEqual(loading["failed_models"], 0)
        first = loading
        if not any(a["model_ready"] for a in first["actors"]):
            first = self.captured(window, lambda f: any(a["model_ready"] for a in f["actors"]))
        player = next(a for a in first["actors"] if a["is_self"])
        self.assertTrue(player["model_ready"], "the player should load before the crowd")
        self.assertNotEqual(player["presented_plan"], "Marker")
        native = self.native_keys(window)
        before = next(actor["world"] for actor in loading["actors"] if actor["is_self"])
        moved = self.tap(window, native, "Left", lambda frame: frame["world_feet"] != loading["world_feet"] and any(
            actor["is_self"] and actor["world"] != before for actor in frame["actors"]))
        self.assertGreater(moved["pending_models"], 0, "both server movement and the presented player must advance while models load")
        opened = self.tap(window, native, "i", lambda frame: frame["panel_open"])
        self.assertGreater(opened["pending_models"], 0, "inventory input must be processed while models are still loading")
        closed = self.tap(window, native, "Escape", lambda frame: not frame["panel_open"])
        ready = self.captured(window, lambda frame: frame["pending_models"] == 0)
        self.assertEqual(ready["failed_models"], 0)
        self.assertEqual(ready["revision"], closed["revision"], "completion must not need another server view after movement")
        replaced = [actor for actor in ready["actors"] if actor["target"] in eggs]
        self.assertEqual(len(replaced), len(eggs))
        self.assertTrue(all(actor["model_ready"] and actor["presented_plan"] != "Marker" for actor in replaced))
        labels = [actor["label_bounds"] for actor in ready["actors"] if actor["label_bounds"]]
        self.assertTrue(labels, "the loaded crowd must still have visible names")
        for i, (left, top, right, bottom) in enumerate(labels):
            self.assertLess(left, right)
            self.assertLess(top, bottom)
            for x0, y0, x1, y1 in labels[:i]:
                self.assertTrue(right <= x0 or x1 <= left or bottom <= y0 or y1 <= top,
                                f"overlapping crowd labels {labels[i]} and {[x0, y0, x1, y1]}")
        self.assertNotEqual(Path(ready["png"]).read_bytes(), Path(loading["png"]).read_bytes())
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=40), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    @model_generation.local
    def test_closing_while_models_load_stops_only_the_owned_private_backend(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix),
            "--scenario", CLIENT / "scenarios/crowd-hundred", "--seed", "7", "--distance", "34",
            "--save-root", self.directory / "unfinished-model-saves", "--capture", self.directory / "unfinished-models",
            "--capture-every", "0.4", "--quit-after", "120",
        ], executable=executable)
        started = self.frame(window, lambda frame: frame.get("type") == "local_server", seconds=90)
        self.own_private_backend_cleanup(started["pid"])
        self.captured(window, lambda frame: frame["has_control"] and frame["pending_models"] > 0)
        native = self.native_keys(window)
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=40), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)
        host, port = started["address"].rsplit(":", 1)
        with self.assertRaises(OSError, msg="quitting with pending models must stop its private server"):
            with socket.create_connection((host, int(port)), timeout=2):
                pass
        self.assertTrue(Path(started["save"]).is_file())

    @model_generation.local
    def test_frame_stats_report_the_crowd_benchmark_and_exit(self):
        self._crowd_stats("--frame-stats", "AutoNoVsync")

    @model_generation.local
    def test_frame_stats_can_keep_normal_presentation(self):
        self._crowd_stats("--frame-stats-vsync", "Fifo")

    def _crowd_stats(self, flag, present_mode):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix), "--scenario", CLIENT / "scenarios/crowd",
            "--save-root", self.directory / "crowd-saves", "--seed", "7", "--distance", "16", flag, "2",
        ], executable=executable, extra_env={"TOR_3D_PROFILE_BUILD": "1"})
        report = self.frame(window, lambda frame: frame.get("type") == "3d_frame_stats", seconds=240)
        self.assertEqual(window.child.wait(timeout=40), 0)
        log = window.stdout_path.read_text(encoding="utf-8")
        if not os.environ.get("TOR_RENDER_PROFILE"):
            self.assertGreater(report["cave_materials"], 0)
            self.assertEqual(report["baked_cave_materials"], report["cave_materials"])
        self.assertIn("3d_cave_pipeline sculpted_only=true", log)
        self.assertNotIn("3d_cave_pipeline sculpted_only=false", log)
        self.assertTrue(re.search(r"3d_model_materials count=[1-9]", log))
        self.assertEqual(re.findall(r"3d_late_materials count=(\d+)", log), [],
                         "new procedural surfaces must be upgraded before darkness is applied")
        self.assertGreater(report["models_ready_ms"], 0)
        self.assertEqual(report["creatures"], 25, "the character and the crowd's 24 creatures")
        self.assertEqual(report["posed_rigs"], 25)
        self.assertEqual(report["frustum_creatures"], {
            "min": 25, "max": 25, "sampled_frames": report["frames"], "unavailable_frames": 0,
        })
        self.assertGreater(report["frames"], 0)
        self.assertLessEqual(report["p50_ms"], report["p95_ms"])
        self.assertLessEqual(report["p95_ms"], report["p99_ms"])
        self.assertLessEqual(report["p99_ms"], report["max_ms"])
        self.assertAlmostEqual(report["fps"], 1000.0 / report["mean_ms"], places=3)
        self.assertEqual(set(report["motion_ms_per_frame"]), {"pose", "robes", "drapes", "hair"})
        self.assertEqual(report["present_mode"], present_mode)
        self.assertLessEqual(report["over_30hz"], report["over_60hz"])
        self.assertLessEqual(report["over_60hz"], report["frames"])
        self.assertEqual(report["over_30hz"] > 0, report["max_ms"] > 1000 / 30)
        uploads = report["asset_work"]
        self.assertGreater(uploads["in_place_meshes"], 0, "the live crowd must reuse animated buffers")
        self.assertLessEqual(uploads["in_place_meshes"], uploads["mesh_count"])
        self.assertGreater(uploads["reused_index_bytes"], 0)
        self.assertLessEqual(uploads["reused_index_bytes"], uploads["index_bytes"])
        stages = report["pipeline_ms"]
        slowest = report["slowest_render_interval_ms"]
        self.assertGreater(slowest["interval"], 0)
        self.assertGreaterEqual(slowest["gap"], 0)
        self.assertLessEqual(slowest["window_prepare"], slowest["views"])
        # Only consecutive render stages partition the interval. Main can overlap.
        total = slowest["gap"] + sum(slowest[name] for name in (
            "commands", "assets", "meshes", "views", "queue_sort", "prepare", "render"))
        self.assertAlmostEqual(total, slowest["interval"], delta=0.01)
        self.assertLessEqual(stages["window_prepare"]["max_ms"], stages["views"]["max_ms"])
        self.assertEqual(set(stages), {
            "main", "handoff", "extract", "commands", "assets", "meshes", "views",
            "queue_sort", "prepare", "render", "window_prepare",
        })
        for name, stage in stages.items():
            self.assertEqual(stage["frames"], report["frames"], name)
            self.assertGreater(stage["mean_ms"], 0, name)
            self.assertLessEqual(stage["p50_ms"], stage["p95_ms"], name)
            self.assertLessEqual(stage["p95_ms"], stage["max_ms"], name)

    def hundred_crowd_stats(self, *, profile=None, seconds=2, check_shared=False):
        environment = {"TOR_RENDER_PROFILE": profile} if profile else {}
        if check_shared:
            environment["TOR_3D_PROFILE_BUILD"] = "1"
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix),
            "--scenario", CLIENT / "scenarios/crowd-hundred",
            "--save-root", self.directory / "hundred-crowd-saves", "--seed", "7",
            "--distance", "34", "--frame-stats", str(seconds),
        ], executable=executable, extra_env=environment or None)
        started = self.frame(window, lambda frame: frame.get("type") == "local_server", seconds=90)
        self.own_private_backend_cleanup(started["pid"])
        report = self.frame(window, lambda frame: frame.get("type") == "3d_frame_stats", seconds=480)
        self.assertEqual(window.child.wait(timeout=40), 0)
        self.assertEqual(report["creatures"], 101)
        self.assertEqual(report["posed_rigs"], 101)
        self.assertEqual(report["cave_materials"], 1, "single-surface cave")
        self.assertGreater(report["hip_wearer_frames"], 0)
        self.assertGreater(report["hip_fit_frames"], 0)
        self.assertLessEqual(report["hip_reuse_frames"], report["hip_fit_frames"])
        self.assertLessEqual(report["hip_bound_reuse_frames"], report["hip_reuse_frames"])
        if check_shared and not os.environ.get("TOR_RENDER_PROFILE"):
            self.assertGreater(report["hip_reuse_frames"], 0)
            self.assertGreater(report["hip_bound_reuse_frames"], 0)
        self.assertLessEqual(report["hip_fit_frames"], report["hip_wearer_frames"])
        uploads = report["asset_work"]
        self.assertEqual(uploads["frames"], report["frames"])
        self.assertGreater(uploads["mesh_count"], 0)
        self.assertGreater(uploads["vertex_bytes"], 0)
        self.assertGreater(uploads["index_bytes"], 0)
        self.assertGreaterEqual(uploads["image_count"], 0)
        self.assertGreaterEqual(uploads["image_bytes"], 0)
        self.assertGreater(uploads["allocator_ms"]["mean_ms"], 0)
        self.assertLessEqual(uploads["allocator_ms"]["max_ms"], report["pipeline_ms"]["assets"]["max_ms"])
        if check_shared:
            lines = window.stdout_path.read_text(encoding="utf-8").splitlines()
            skipped = [int(line.split("=")[-1]) for line in lines if line.startswith("3d_mesh_reuse skipped_bytes=")]
            self.assertGreater(sum(skipped), 0, "live rigs must share previously reduced mesh sources")
            rigid_batches = [dict(pair.split("=") for pair in line.split()[1:])
                             for line in lines if line.startswith("3d_rigid_batch parts=")]
            if not os.environ.get("TOR_RENDER_PROFILE"):
                self.assertTrue(any(int(batch["parts"]) >= 3 for batch in rigid_batches),
                                "live NPC limbs must share render meshes")
                self.assertTrue(any(batch.get("dense") == "true" for batch in rigid_batches),
                                "dense limbs should share draws across zoom levels")
                self.assertTrue(any(line.startswith("3d_rigid_batch_reuse ") for line in lines),
                                "repeated articulated bodies should share their rigid mesh data")
                self.assertTrue(any(line.startswith("3d_rigid_batch_shared ") for line in lines),
                                "workers should skip rebuilding live rigid batches")
            for batch in rigid_batches:
                self.assertEqual(int(batch["vertex_bytes"]), 32 * int(batch["vertices"]))
            hair_batches = [int(line.split("=")[-1]) for line in lines if line.startswith("3d_hair_batch locks=")]
            self.assertTrue(any(count > 1 for count in hair_batches), "live hair locks must share render meshes")
            reused = [line for line in lines if line.startswith("3d_sdf_reuse ")]
            self.assertTrue(any("projected=false" in line for line in reused),
                            "share unpainted surface nets across character appearances")
            self.assertTrue(any("projected=true" in line for line in reused),
                            "reuse refined surfaces without repeating projection")
            keys = [line for line in lines if line.startswith('3d_model_build_begin key="creature/equine/')]
            zombie = [line for line in lines if line.startswith('3d_model_build_begin key="creature/Zombie:Zombie:')]
            arms = [line for line in lines if line.startswith('3d_model_build_begin key="creature/upper-arm/')]
            for side in ("l", "r"):
                self.assertTrue(any(f"/sleeve/{side}/" in key for key in arms))
            self.assertFalse(any(line.startswith('3d_model_build_begin key="creature/Vampire:Vampire:')
                                 and line.endswith(('/arml"', '/armr"')) for line in lines))
            thighs = [line for line in lines if line.startswith('3d_model_build_begin key="creature/trousers/')]
            self.assertTrue(thighs)
            self.assertEqual(len(thighs), len(set(thighs)), "shared trousers rebuilt in this crowd")
            self.assertTrue(zombie)
            self.assertFalse(any(key.endswith(('/leg"', '/legr"', '/legl"')) for key in zombie))
            barrels = [key for key in keys if key.endswith('/body"') and "/Unicorn:" in key]
            self.assertTrue(barrels)
            self.assertLessEqual(len(barrels), 3, "mane variants must share their underlying build")
            self.assertTrue(any(key.endswith('/head"') for key in keys))
            self.assertEqual(len(keys), len(set(keys)), "shared equine parts rebuilt in this crowd")
            self.assertGreater(report["hair_distant_solves"], 0)
            self.assertGreater(report["hair_mesh_reuses"], 0)
            self.assertLessEqual(report["hair_distant_solves"], report["hair_chain_solves"])
        self.assertGreater(report["cloak_wearer_frames"], 0)
        self.assertGreater(report["cloak_fit_frames"], 0)
        self.assertLessEqual(report["cloak_fit_frames"], report["cloak_wearer_frames"])
        self.assertEqual(report["skinned_cloak_frames"], 17 * report["frames"])
        self.assertEqual(report["cloak_wearer_frames"], 18 * report["frames"])
        self.assertLessEqual(report["cloak_fit_frames"] + report["skinned_cloak_frames"],
                             report["cloak_wearer_frames"])
        self.assertGreater(report["frames"], 0)
        self.assertEqual(report["frustum_creatures"], {
            "min": 101, "max": 101, "sampled_frames": report["frames"], "unavailable_frames": 0,
        })
        return report

    @model_generation.local
    def test_touch_zoom_restores_full_rigid_meshes_and_reuses_distance_detail(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix),
            "--scenario", CLIENT / "scenarios/crowd", "--seed", "7", "--distance", "30",
            "--save-root", self.directory / "detail-saves", "--capture", self.directory / "detail",
            "--capture-every", "0.6", "--touch-controls", "--quit-after", "240",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "full,lod=on"})
        started = self.frame(window, lambda f: f.get("type") == "local_server", seconds=90)
        self.own_private_backend_cleanup(started["pid"])
        settled = self.captured(window, lambda f: f["has_control"] and f["pending_models"] == 0)
        self.assertEqual(settled["failed_models"], 0)
        mouse = self.native_mouse(window)

        def reduced(frame):
            player = next(a for a in frame["actors"] if a["is_self"])
            self.assertFalse(player["distant_meshes"])
            return {a["target"] for a in frame["actors"] if a["distant_meshes"]}

        def zoom(frame, action):
            point = next(b["screen"] for b in frame["hud"]["buttons"] if b["action"] == action and b["visible"])
            mouse(point)
            self.captured(window)
            try:
                mouse(point, True)
                self.captured(window, lambda f: "Left" in f["mouse"])
            finally:
                mouse(point, False)
            return self.captured(window, lambda f: "Left" not in f["mouse"])

        original = reduced(settled)
        self.assertTrue(original)
        current = settled
        for steps in range(1, 12):
            current = zoom(current, "Zoom(-2.5)")
            restored = original - reduced(current)
            if restored:
                break
        self.assertTrue(restored, "zooming in must restore at least one detailed actor")
        for _ in range(steps):
            current = zoom(current, "Zoom(2.5)")
        self.assertTrue(restored.intersection(reduced(current)), "zooming out must reuse distant geometry")
        self.assertEqual(current["revision"], settled["revision"])
        native = self.native_keys(window)
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=40), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    @model_generation.local
    def test_low_profile_parallel_loading_finishes_the_entire_crowd(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix), "--scenario", CLIENT / "scenarios/crowd",
            "--save-root", self.directory / "worker-saves", "--seed", "7", "--distance", "9",
            "--frame-stats-vsync", "2",
        ], executable=executable, extra_env={
            "TOR_RENDER_PROFILE": "low,parallel_models=on", "TOR_3D_PROFILE_BUILD": "1",
        })
        report = self.frame(window, lambda f: f.get("type") == "3d_frame_stats", seconds=240)
        self.assertEqual(window.child.wait(timeout=40), 0)
        self.assertEqual(report["creatures"], 25)
        self.assertEqual(report["posed_rigs"], 25)
        self.assertGreater(report["models_ready_ms"], 0)
        dispatches = re.findall(r"3d_model_dispatch worker=(\d+) limit=(\d+)",
                                window.stdout_path.read_text(encoding="utf-8"))
        self.assertGreaterEqual(len(dispatches), 25)
        # A small async pool reserves capacity for hair and runs just one generator.
        limit = int(dispatches[0][1])
        self.assertIn(limit, (1, 2))
        self.assertEqual({(int(worker), int(cap)) for worker, cap in dispatches},
                         {(worker, limit) for worker in range(limit)})

    @model_generation.local
    def test_compact_batching_preserves_distant_geometry(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))

        def capture(batching):
            window = self.launch("tor-client-3d", [
                "--server-bin", self.bin / ("tor-server" + self.suffix), "--scenario", ROOT / "scenarios/peaceful-menagerie",
                "--save-root", self.directory / ("batch-" + batching), "--seed", "7", "--distance", "16", "--frame-stats", "2",
            ], executable=executable, extra_env={
                "TOR_RENDER_PROFILE": f"low,rigid_batches={batching},lod_scale=0.5",
                "TOR_3D_PROFILE_BUILD": "1",
            })
            report = self.frame(window, lambda f: f.get("type") == "3d_frame_stats", seconds=240)
            self.assertEqual(window.child.wait(timeout=40), 0)
            self.assertEqual(report["posed_rigs"], 27)
            self.assertEqual(report["visible_geometry"]["missing"], 0)
            self.assertLessEqual(report["mesh_detail"]["resident_bytes"], 32 * 1024 * 1024)
            if batching == "on":
                lines = window.stdout_path.read_text(encoding="utf-8").splitlines()
                reused = [int(line.split("=")[-1]) for line in lines if line.startswith("3d_cluster_reuse triangles=")]
                self.assertGreater(sum(reused), 0, "avoid clustering the same limb twice during model loading")
            return report

        separate, combined = capture("off"), capture("on")
        self.assertLess(combined["mesh_entities"], separate["mesh_entities"] * 0.85)
        self.assertGreater(combined["mesh_detail"]["player_triangles_saved"], 0)
        # Walking turns can hide a few surfaces at the camera boundary.
        expected = separate["visible_geometry"]["triangles"]["npc_body"]
        self.assertAlmostEqual(combined["visible_geometry"]["triangles"]["npc_body"], expected, delta=expected * 0.04)

    @model_generation.local
    def test_compact_far_menagerie_reduces_small_rigid_parts(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix), "--scenario", ROOT / "scenarios/peaceful-menagerie",
            "--save-root", self.directory / "limb-saves", "--seed", "7", "--distance", "14", "--frame-stats", "2",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low,rigid_batches=off,lod_scale=0.5"})
        report = self.frame(window, lambda f: f.get("type") == "3d_frame_stats", seconds=240)
        self.assertEqual(window.child.wait(timeout=40), 0)
        self.assertEqual(report["posed_rigs"], 27)
        self.assertEqual(report["visible_geometry"]["missing"], 0)
        detail = report["mesh_detail"]
        self.assertGreater(detail["small_mesh_triangles_saved"], 120_000)
        self.assertLessEqual(detail["resident_bytes"], 32 * 1024 * 1024)

    @model_generation.local
    def test_compact_menagerie_halves_visible_body_geometry_at_middle_distance(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix), "--scenario", ROOT / "scenarios/peaceful-menagerie",
            "--save-root", self.directory / "compact-saves", "--seed", "7", "--distance", "12", "--frame-stats", "2",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low,rigid_batches=off"})
        report = self.frame(window, lambda f: f.get("type") == "3d_frame_stats", seconds=240)
        self.assertEqual(window.child.wait(timeout=40), 0)
        self.assertEqual(report["posed_rigs"], 27)
        # Keep stage summaries compact enough for the Android log record.
        for stage in report["pipeline_ms"].values():
            for key in ("p50_ms", "p95_ms", "mean_ms", "max_ms"):
                self.assertEqual(stage[key], round(stage[key], 4))
        geometry = report["visible_geometry"]
        self.assertEqual(geometry["missing"], 0)
        for group in ("player_body", "npc_body", "cave", "loose_hair", "drapes"):
            self.assertGreater(geometry["triangles"][group], 0, group)
        detail = report["mesh_detail"]
        self.assertGreaterEqual(geometry["triangles"]["npc_body"],
                                detail["selected_triangles"] - detail["player_selected_triangles"])
        self.assertGreaterEqual(geometry["triangles"]["player_body"], detail["player_selected_triangles"])
        self.assertGreater(detail.get("small_mid_triangles_saved", 0), 0)
        self.assertGreater(detail["intermediate_parts"], 0)
        self.assertGreater(detail["selected_triangles"], 0)
        self.assertLessEqual(detail["selected_triangles"] * 2, detail["full_triangles"])
        self.assertLessEqual(detail["resident_bytes"], 32 * 1024 * 1024)

    @model_generation.local
    def test_low_profile_selects_intermediate_body_meshes(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix), "--scenario", CLIENT / "scenarios/crowd",
            "--save-root", self.directory / "medium-saves", "--seed", "7", "--distance", "13", "--frame-stats", "2",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"})
        report = self.frame(window, lambda f: f.get("type") == "3d_frame_stats", seconds=240)
        self.assertEqual(window.child.wait(timeout=40), 0)
        detail = report["mesh_detail"]
        self.assertGreater(detail["selected_triangles"], 0)
        self.assertLess(detail["selected_triangles"], detail["full_triangles"])
        self.assertGreater(detail["intermediate_parts"], 0)
        # The player's fitted cloak gets a decision every frame, including
        # frames where the last fit still meets the idle error bound.
        self.assertEqual(report["cloak_fit_frames"], report["frames"])
        self.assertGreater(report["cloak_reuse_frames"], 0)
        self.assertLessEqual(report["cloak_reuse_frames"], report["cloak_fit_frames"])
        self.assertLessEqual(detail["resident_bytes"], 32 * 1024 * 1024)
        smaller = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix), "--scenario", CLIENT / "scenarios/crowd",
            "--save-root", self.directory / "reduced-saves", "--seed", "7", "--distance", "13", "--frame-stats", "2",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low,lod_scale=0.5"})
        reduced = self.frame(smaller, lambda f: f.get("type") == "3d_frame_stats", seconds=240)
        self.assertEqual(smaller.child.wait(timeout=40), 0)
        self.assertEqual(reduced["posed_rigs"], report["posed_rigs"])
        self.assertLess(reduced["mesh_detail"]["selected_triangles"], detail["selected_triangles"])

    @model_generation.local
    def test_close_crowd_skips_unreachable_far_shadows(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix), "--scenario", CLIENT / "scenarios/crowd",
            "--save-root", self.directory / "close-saves", "--seed", "7", "--distance", "8.5", "--frame-stats", "2",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "full"})
        report = self.frame(window, lambda frame: frame.get("type") == "3d_frame_stats", seconds=240)
        self.assertEqual(window.child.wait(timeout=40), 0)
        self.assertGreater(report["frustum_creatures"]["min"], 0)
        self.assertEqual(report["skinned_cloak_frames"], 4 * report["frames"])
        self.assertEqual(report["cloak_fit_frames"], report["frames"])
        self.assertGreater(report["hair_idle_deferrals"], 0)
        self.assertGreater(report["hair_contact_frames"], 0)
        self.assertLess(report["hair_contact_frames"], report["hair_wearer_frames"])
        self.assertGreater(report["hair_chain_solves"], 0)
        self.assertGreater(report["directional_casters_rejected"], 0)
        near, _, far = report["directional_casters"]
        self.assertGreater(near, 0)
        self.assertEqual(far, 0)

    @model_generation.local
    def test_two_cascades_keep_the_whole_crowd(self):
        report = self.hundred_crowd_stats(profile="full,cascades=2")
        detail = report["mesh_detail"]
        self.assertGreater(detail["reduced_parts"], 0)
        self.assertGreater(detail["full_triangles"], 0)
        self.assertGreater(detail["selected_triangles"], 0)
        self.assertLess(detail["selected_triangles"], detail["full_triangles"])
        self.assertGreater(detail["resident_bytes"], 0)
        self.assertLessEqual(detail["resident_bytes"], 32 * 1024 * 1024)
        self.assertGreater(report["hair_chain_solves"], 0)
        shadows = report["directional_casters"]
        self.assertEqual(len(shadows), 2)
        self.assertGreater(sum(shadows), 0, "the crowd must still cast shadows")
        self.assertGreater(report["shadowed_lights"], 0, "preserve point-light shadows")
        self.assertEqual(report["ground_contacts"], 0, "avoid doubling real shadows")

    @model_generation.local
    def test_frame_stats_measure_one_hundred_visible_creatures(self):
        # Sample multiple idle turns. A brief window can catch every loose
        # lock in motion, so no lock is eligible to reuse its last positions.
        report = self.hundred_crowd_stats(check_shared=True, seconds=6)
        if not os.environ.get("TOR_RENDER_PROFILE"):
            self.assertLess(report["cloak_fit_frames"], report["cloak_wearer_frames"])

    @model_generation.local
    def test_rigid_batch_override_reduces_meshes_with_the_same_lighting(self):
        separate = self.hundred_crowd_stats(profile="low,rigid_batches=off")
        combined = self.hundred_crowd_stats(profile="low,rigid_batches=on")
        self.assertGreater(separate["mesh_detail"]["small_mesh_triangles_saved"], 0)
        self.assertGreater(separate["mesh_detail"]["player_triangles_saved"], 0)
        self.assertGreater(combined["mesh_detail"]["player_triangles_saved"], 0)
        self.assertEqual(separate["shadowed_lights"], 0)
        self.assertEqual(combined["shadowed_lights"], 0)
        self.assertGreater(combined["skinned_meshes"], separate["skinned_meshes"])
        self.assertLess(combined["mesh_entities"], separate["mesh_entities"] * 0.85)
        for report in (separate, combined):
            self.assertGreater(report["mesh_detail"]["reduced_parts"], 0)
        automatic = self.hundred_crowd_stats(profile="low")
        # Fresh saves can change the player's cosmetics. The crowd should
        # still land on the expected side of both measured midpoints.
        for field in ("skinned_meshes", "mesh_entities"):
            closer_to_combined = (abs(automatic[field] - combined[field])
                                  < abs(automatic[field] - separate[field]))
            self.assertEqual(closer_to_combined, os.name == "nt", field)

    @model_generation.local
    def test_low_profile_priority_sustains_cloak_fits_in_the_visible_hundred_crowd(self):
        report = self.hundred_crowd_stats(profile="low,cloaks=priority", seconds=4)
        frames = report["frames"]
        wearers = report["cloak_wearer_frames"]
        fits = report["cloak_fit_frames"]
        # Every vampire's free cloak follows every pose. Only the player's
        # fitted ring mail needs a CPU solve, including under priority pacing.
        self.assertGreaterEqual(frames, 9)
        self.assertEqual(report["max_glow_range"], 2.5)
        self.assertGreater(report["ground_contacts"], 0)
        self.assertLessEqual(report["ground_contacts"], report["posed_rigs"])
        self.assertEqual(wearers, 18 * frames)
        self.assertEqual(report["skinned_cloak_frames"], 17 * frames)
        self.assertEqual(fits, frames)

    @model_generation.local
    def test_scripted_action_boundaries_do_not_consume_a_step(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [640, 480],
            "actors": [{"id": "actor", "model": "Human", "seed": 7,
                        "body": {"woman": False}, "outfit": "ranger", "equipment": [],
                        "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0, 1, 3], "target": [0, 0.5, 0], "fov_degrees": 45},
                        {"id": "side", "position": [3, 1, 0], "target": [0, 0.5, 0], "fov_degrees": 45}],
            "events": [{"tick": tick, "actor": "actor", "operation": {"type": "action", "name": name}}
                       for tick, name in [(10, "jump"), (12, "cancel"), (13, "jump")]],
            "captures": [{"tick": tick, "name": name, "camera": camera}
                         for tick, name, camera in [(10, "start-front", "front"), (10, "start-side", "side"),
                                                    (11, "advanced", "front"), (12, "cancelled", "front"),
                                                    (13, "restarted", "front")]],
        }
        source = self.directory / "action-boundaries.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "action-boundaries"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output], executable=executable)
        self.assertEqual(window.child.wait(timeout=240), 0,
                         window.stdout_path.read_text(encoding="utf-8")[-3000:])
        report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(report["status"], "complete")
        shots = report["captures"]
        self.assertEqual([s["tick"] for s in shots], [10, 10, 11, 12, 13])
        self.assertEqual(shots[0]["actors"], shots[1]["actors"], "capture waits cannot re-pose or age actors")
        for index, phase in [(0, 0.0), (2, 0.02 / 1.15), (4, 0.0)]:
            with self.subTest(tick=shots[index]["tick"]):
                self.assertEqual(shots[index]["actors"][0]["action"]["name"], "Jump")
                self.assertAlmostEqual(shots[index]["actors"][0]["action"]["phase"], phase, places=6)
        self.assertIsNone(shots[3]["actors"][0]["action"])

    @model_generation.local
    def test_action_expiry_restores_walking_foot_contact_on_the_first_step(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        # At 24 Hz a gesture lasts 19.2 ticks. Both wearers start walking on
        # the expiry frame. The control releases the gesture just before it.
        actors = ["control", "natural"]
        script = {
            "version": 1, "hz": 24, "viewport": [640, 480],
            "actors": [{"id": actor, "model": "Human", "seed": 7, "body": {"woman": False},
                        "outfit": "ranger", "equipment": [], "position": [x, 0, 0], "yaw": 0}
                       for actor, x in zip(actors, [-0.65, 0.65])],
            "cameras": [{"id": "front", "position": [0, 1, 3], "target": [0, 0.5, 0], "fov_degrees": 45}],
            "events": [{"tick": 1, "actor": actor, "operation": {"type": "action", "name": "gesture"}}
                       for actor in actors] + [
                {"tick": 20, "actor": "control", "operation": {"type": "action", "name": "cancel"}},
            ] + [{"tick": 20, "actor": actor, "operation": {"type": "velocity", "value": [0, 0, 1.2]}}
                 for actor in actors],
            "captures": [{"tick": tick, "name": f"step-{tick}", "camera": "front"}
                         for tick in [20, 21, 22, 26]],
        }
        source = self.directory / "gesture.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "gesture"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output], executable=executable)
        self.assertEqual(window.child.wait(timeout=240), 0, window.stdout_path.read_text(encoding="utf-8")[-2000:])
        shots = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        self.assertEqual([s["tick"] for s in shots], [20, 21, 22, 26])
        control, natural = shots[0]["actors"]
        self.assertIsNone(control["action"])
        self.assertGreater(natural["action"]["phase"], 0.95)

        def ankle(actor, foot):
            return [p - root for p, root in zip(actor["joints"][foot][12:15], actor["position"])]

        for shot in shots[1:]:
            control, natural = shot["actors"]
            self.assertIsNone(natural["action"])
            self.assertAlmostEqual(natural["position"][2], 0.05 * (shot["tick"] - 20), places=5)
            for foot in ("FootL", "FootR"):
                self.assertLess(math.dist(ankle(natural, foot), ankle(control, foot)), 0.0001, (shot["tick"], foot))

    @model_generation.local
    def test_scripted_jump_hands_do_not_snap_at_flight_boundaries(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        ticks = [0, 1, 16, 17, 18, 19, 39, 40, 41, 42, 58, 59]
        script = {
            "version": 1, "hz": 50, "viewport": [640, 480],
            "actors": [{"id": "jumper", "model": "Human", "seed": 7,
                        "body": {"woman": False}, "outfit": "knight",
                        "equipment": [], "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0, 1.2, 3],
                         "target": [0, 0.5, 0], "fov_degrees": 40}],
            "events": [{"tick": 1, "actor": "jumper",
                        "operation": {"type": "action", "name": "jump"}}],
            "captures": [{"tick": tick, "name": f"jump-{tick}", "camera": "front"}
                         for tick in ticks],
        }
        source = self.directory / "jump-boundaries.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "jump-boundaries"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, extra_env={"RUST_LOG": "info,wgpu_hal=warn"})
        self.assertEqual(window.child.wait(timeout=240), 0,
                         window.stdout_path.read_text(encoding="utf-8")[-3000:])
        manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["status"], "complete")
        shots = manifest["captures"]
        self.assertEqual([s["tick"] for s in shots], ticks)
        for first, second in zip(shots, shots[1:]):
            if second["tick"] != first["tick"] + 1:
                continue
            if second["tick"] in (1, 59):
                for joint in ("ShinL", "ShinR", "FootL", "FootR"):
                    start = first["actors"][0]["joints"][joint][12:15]
                    end = second["actors"][0]["joints"][joint][12:15]
                    distance = sum((x - y) ** 2 for x, y in zip(start, end)) ** 0.5
                    self.assertLess(distance, 0.005,
                                    f"{joint} snaps {distance} at tick {second['tick']}")
            for hand in ["HandL", "HandR"]:
                a = first["actors"][0]["joints"][hand][12:15]
                b = second["actors"][0]["joints"][hand][12:15]
                distance = sum((x - y) ** 2 for x, y in zip(a, b)) ** 0.5
                self.assertLess(distance, 0.1,
                                f"{hand} snaps {distance} at tick {second['tick']}")
        for shot in shots:
            image = (output / (shot["name"] + ".png")).read_bytes()
            self.assertEqual(image[:8], b"\x89PNG\r\n\x1a\n")
            self.assertGreater(len(image), 4096)

    @model_generation.local
    def test_live_playlist_loops_in_one_window_with_timing_and_no_capture_holds(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        scene = {
            "version": 1, "hz": 60, "viewport": [640, 480],
            "actors": [{"id": "actor", "model": "Human", "seed": 7,
                        "body": {"woman": False}, "outfit": "ranger", "equipment": [],
                        "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0, 1, 3], "target": [0, 0.5, 0], "fov_degrees": 45},
                        {"id": "side", "position": [2, 1, 2], "target": [0, 0.5, 0], "fov_degrees": 45}],
            "events": [{"tick": 1, "actor": "actor", "operation": {"type": "velocity", "value": [0.2, 0, 0]}},
                       {"tick": 12, "actor": "actor", "operation": {"type": "dress", "outfit": "knight"}},
                       {"tick": 24, "actor": "actor", "operation": {"type": "velocity", "value": [0, 0, 0]}}],
            # Live chapters must not need a dummy screenshot to bound events.
        }
        (self.directory / "scene.json").write_text(json.dumps(scene), encoding="utf-8")
        chapter = {"script": "scene.json", "shots": [
            {"camera": "front", "hold_seconds": 0.3, "transition_seconds": 0.2},
            {"camera": "side", "hold_seconds": 0.3, "transition_seconds": 0.2}]}
        source = self.directory / "live.json"
        source.write_text(json.dumps({"version": 1, "scenes": [chapter, chapter]}), encoding="utf-8")
        report = self.directory / "live-report.json"
        proof = self.directory / "live.png"
        window = self.launch("tor-client-3d", ["--live-playlist", source, "--cycles", "2",
                             "--diagnostics", report, "--proof-frame", proof], executable=executable)
        self.assertEqual(window.child.wait(timeout=240), 0, window.stdout_path.read_text(encoding="utf-8")[-3000:])
        data = json.loads(report.read_text(encoding="utf-8"))
        self.assertEqual(data["status"], "complete")
        self.assertEqual(data["completed_cycles"], 2)
        self.assertEqual(data["windows_seen"], 1)
        self.assertEqual(data["model_builds"], 4, "preload each composition once, never rebuild on loop")
        self.assertEqual([(e["cycle"], e["scene"]) for e in data["scene_entries"]], [(0, 0), (0, 1), (1, 0), (1, 1)])
        self.assertTrue(all(e["positions"] == [[0.0, 0.0, 0.0]] for e in data["scene_entries"]))
        self.assertGreater(data["frame_intervals"]["count"], 10)
        self.assertGreater(data["render_intervals"]["count"], 10)
        self.assertGreater(data["animation_steps"], 10)
        self.assertGreater(data["simulated_seconds"], 3.9)
        self.assertEqual(data["capture_holds"], 0)
        self.assertEqual(data["proof_frames"], 1)
        self.assertEqual(data["actors"][0]["outfit"], "knight")
        self.assertAlmostEqual(data["actors"][0]["position"][0], 0.2 * (0.4 - 1 / 60), places=5)
        self.assertEqual(proof.read_bytes()[:8], b"\x89PNG\r\n\x1a\n")

    def test_live_playlist_rejects_invalid_input_without_creating_diagnostics(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        fixture = CLIENT / "review-scripts/live-showcase.json"
        original = json.loads(fixture.read_text(encoding="utf-8"))
        for chapter in original["scenes"]:
            chapter["script"] = str(fixture.parent / chapter["script"])
        for case in ("version", "camera", "duration", "event_at_chapter_end", "empty", "unknown"):
            data = json.loads(json.dumps(original))
            if case == "version": data["version"] = 999
            elif case == "camera": data["scenes"][0]["shots"][0]["camera"] = "missing"
            elif case == "duration": data["scenes"][0]["shots"][0]["transition_seconds"] = 0
            elif case == "event_at_chapter_end":
                chapter = data["scenes"][0]
                scene = json.loads(Path(chapter["script"]).read_text(encoding="utf-8"))
                scene.pop("captures", None)
                duration = sum(shot["hold_seconds"] + shot["transition_seconds"] for shot in chapter["shots"])
                scene["events"] = [{"tick": round(duration * scene["hz"]),
                                    "actor": scene["actors"][0]["id"],
                                    "operation": {"type": "action", "name": "gesture"}}]
                scene_path = self.directory / "event-at-end-scene.json"
                scene_path.write_text(json.dumps(scene), encoding="utf-8")
                chapter["script"] = str(scene_path)
            elif case == "empty": data["scenes"] = []
            else: data["typo"] = True
            source = self.directory / (case + ".json")
            source.write_text(json.dumps(data), encoding="utf-8")
            report = self.directory / (case + "-report.json")
            process = self.launch("tor-client-3d", ["--live-playlist", source, "--diagnostics", report], executable=executable)
            self.assertNotEqual(process.child.wait(timeout=30), 0, case)
            self.assertFalse(report.exists(), case)
            if case == "event_at_chapter_end":
                self.assertIn("ends before its events", process.stdout_path.read_text(encoding="utf-8"))

    def test_scripted_review_rejects_case_colliding_capture_names_before_output(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [320, 320],
            "actors": [{"id": "actor", "model": "Human", "seed": 7,
                        "body": {"woman": True}, "outfit": "commoner",
                        "equipment": [], "position": [0, 0, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0, 1.2, 3],
                         "target": [0, 0.5, 0], "fov_degrees": 40}],
            "events": [],
            "captures": [{"tick": 0, "name": name, "camera": "front"}
                         for name in ["front", "FRONT"]],
        }
        source = self.directory / "case-collision.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "collision-output"
        process = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output], executable=executable)
        code = process.child.wait(timeout=60)
        self.assertFalse(output.exists(), "capture filename collision must fail before output creation")
        self.assertNotEqual(code, 0)

    def test_scripted_review_rejects_invalid_input_before_creating_output(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        source = self.directory / "invalid.json"
        source.write_text('{"version": 999, "unexpected": true}', encoding="utf-8")
        output = self.directory / "invalid-output"
        process = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output], executable=executable)
        self.assertNotEqual(process.child.wait(timeout=30), 0)
        self.assertFalse(output.exists())

    def test_scripted_review_rejects_unsupported_compositions_before_output(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        for model, outfit, equipment, reason in [
            ("Human", "royal-princess", [], "outfit requires a female body"),
            ("Bat", "native", ["boots"], "cannot wear the requested composition"),
        ]:
            with self.subTest(model=model):
                script = {"version": 1, "hz": 50, "viewport": [640, 480],
                          "actors": [{"id": "subject", "model": model, "seed": 7,
                                      "body": {"woman": False}, "outfit": outfit,
                                      "equipment": equipment, "position": [0, 0, 0], "yaw": 0}],
                          "cameras": [{"id": "front", "position": [0, 1.2, 3],
                                       "target": [0, 0.5, 0], "fov_degrees": 40}],
                          "events": [], "captures": [{"tick": 0, "name": "shot", "camera": "front"}]}
                source = self.directory / (model + ".json")
                source.write_text(json.dumps(script), encoding="utf-8")
                output = self.directory / (model + "-output")
                process = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output], executable=executable)
                self.assertNotEqual(process.child.wait(timeout=30), 0)
                self.assertFalse(output.exists())
                self.assertIn("subject: " + reason, process.stdout_path.read_text(encoding="utf-8"))

    @model_generation.local
    def test_princess_gown_presents_on_female_bodies_in_motion(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "princess"
        captures.mkdir()
        families = ["Warrior", "orc", "nymph"]
        window = self.launch("tor-client-3d", [
            "--women", "--family", ",".join(families), "--outfit", "royal-princess",
            "--jump", "--capture-every", "0.5", "--capture", captures, "--capture-warmup", "2",
        ], executable=executable, extra_env={"RUST_LOG": "info"})
        self.assertEqual(window.child.wait(timeout=420), 0)
        for index, family in enumerate(families):
            motion = sorted(captures.glob(f"{index:02d}-motion-*-{family}.png"))
            self.assertGreaterEqual(len(motion), 4, family)
            self.assertGreater(len({hashlib.sha256(p.read_bytes()).digest() for p in motion}), 1)
            for view in ("line", "close-a", "close-b"):
                image = captures / f"{index:02d}-{view}-{family}.png"
                self.assertTrue(image.exists(), image.name)
                self.assertGreater(image.stat().st_size, 4096)
        log = window.stdout_path.read_text(encoding="utf-8")
        self.assertNotIn("panicked", log)
        for family in families:
            self.assertEqual(len(re.findall(rf"Lineup individual family={family} index=\d bust=", log)), 5)

    @model_generation.local
    def test_jump_preview_renders_each_actor_without_capture(self):
        samples = self._jump_preview("full")
        first = next(s for s in samples if s["family"] is not None)
        self.assertGreater(first["shadow_keys"], 0, "first pose must have shadow pipelines")
        self.assertTrue(all(s["shadow_keys"] <= 3 for s in samples),
                        "the three directional cascades should be the only lineup shadow views")
        self.assertGreater(first["model_materials"], 0, "first pose must use the final model shader")

    @model_generation.local
    def test_low_profile_jump_preview_uses_the_live_lighting_settings(self):
        samples = self._jump_preview("low")
        for sample in samples:
            self.assertEqual(sample["shadow_keys"], 0)
            self.assertEqual(sample["shadow_map_sizes"], [4, 4])
        self.assertTrue(any(s["model_materials"] > 0 for s in samples))

    def _jump_preview(self, profile):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--women", "--family", "Warrior", "--outfit", "sylvan-duelist", "--jump",
            "--capture-warmup", "2",
        ], executable=executable, extra_env={"RUST_LOG": "info", "TOR_LINEUP_TIMING": "1",
                                            "TOR_RENDER_PROFILE": profile})
        self.assertEqual(window.child.wait(timeout=180), 0)
        log = window.stdout_path.read_text(encoding="utf-8")
        samples = self.lineup_timings(log)
        self.assertTrue(samples)
        self.assertIsNone(samples[0]["family"], "upload environment maps before drawing the lineup")
        first = next(s for s in samples if s["family"] is not None)
        self.assertEqual(first["phases"][0], 0)
        self.assertAlmostEqual(first["lead_yaw"], -0.45, delta=0.02, msg="first pose faces the camera")
        self.assertGreater(first["mesh_count"], 0, "attribute first uploads to their own frame")
        # Five embroidered duellists plus stage. Dense thread rings used 53.6 MB.
        self.assertGreater(first["mesh_bytes"], 0)
        if profile == "full":
            self.assertLess(first["mesh_bytes"], 48 * 1024 * 1024)
        for stage in ("main", "extract", "assets", "render"):
            self.assertGreater(first["pipeline_ms"][stage], 0)
        self.assertTrue(any(s["mesh_count"] < first["mesh_count"] for s in samples if s["family"] == 0))
        self.assertFalse(any(s["held"] for s in samples))
        self.assertTrue(any(s["gap_ms"] for s in samples))
        if "device_type: Cpu" not in log:
            actors = [s for s in samples if s["family"] == 0]
            moving = next(i for i, s in enumerate(actors) if s["step_ms"] > 0)
            self.assertGreaterEqual(moving, 5, "let the first model uploads and render queue settle")
            self.assertLessEqual(moving, 14, "a slow renderer must still begin the jump")
            self.assertTrue(all(s["phases"][0] == 0 for s in actors[:moving]))
            for row in actors:
                stages = row["pipeline_ms"]
                self.assertLessEqual(stages["window_prepare"], stages["views"])
            self.assert_jump_progress(samples)
            # A single outlier may change only one of four bounded intervals.
            # Check what reaches the pose clock, independent of renderer speed.
            steps = [s["step_ms"] for s in actors[moving:]]
            self.assertGreater(len(steps), 4)
            raw = [min(s["real_step_ms"], 1000 / 30) for s in actors[moving:]]
            for i in range(3, len(steps)):
                self.assertAlmostEqual(steps[i], sum(raw[i - 3:i + 1]) / 4, delta=0.001)
            self.assertLessEqual(max(abs(a - b) for a, b in zip(steps, steps[1:])), 33.334 / 4)
        return samples

    @staticmethod
    def lineup_timings(log):
        return [json.loads(line) for line in log.splitlines() if line.startswith("{") and '"3d_lineup_frame"' in line]

    def assert_jump_progress(self, samples):
        self.assertLessEqual(max(s["step_ms"] for s in samples), 33.334)
        for actor in range(5):
            phases = [s["phases"][actor] for s in samples if len(s["phases"]) == 5]
            self.assertTrue(any(x is not None and 0.4 < x < 0.6 for x in phases), actor)
            for a, b in zip(phases, phases[1:]):
                if a is not None and b is not None:
                    self.assertLessEqual(b - a, 0.03, actor)

    @model_generation.local
    def test_lineup_readback_holds_and_resumes_the_presentation_clock(self):
        self._check_review_clock()

    @model_generation.local
    def test_fixed_step_lineup_captures_on_the_selected_clock(self):
        self._check_review_clock(50)

    def _check_review_clock(self, hz=None):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "capture-clock"
        captures.mkdir()
        window = self.launch("tor-client-3d", [
            "--women", "--family", "Warrior", "--outfit", "leotard",
            "--jump", "--capture-every", "0.5", "--capture", captures,
            "--capture-warmup", "2",
        ] + ([] if hz is None else ["--review-step-hz", str(hz)]), executable=executable,
            extra_env={"RUST_LOG": "info", "TOR_LINEUP_TIMING": "1"})
        self.assertEqual(window.child.wait(timeout=180), 0)
        log = window.stdout_path.read_text(encoding="utf-8")
        timings = self.lineup_timings(log)
        if hz is None and "device_type: Cpu" not in log:
            self.assert_jump_progress(timings)
        self.assertTrue(timings, "expected renderer completion and jump phase samples")
        self.assertTrue(any(row["held"] for row in timings))
        self.assertTrue(any(not row["held"] and (row["gap_ms"] or 0) > 0 for row in timings))
        for a, b in zip(timings, timings[1:]):
            if b["held"]:
                self.assertEqual(a["phases"], b["phases"])
                self.assertEqual(b["step_ms"], 0)
        events = re.findall(r"Review capture clock (held|resumed) at (\d+) ns", log)
        self.assertGreaterEqual(len(events), 4, log[-2000:])
        if hz is not None:
            for _, timestamp in events:
                self.assertEqual(int(timestamp) % (1_000_000_000 // hz), 0)
        pending = None
        completed = 0
        for kind, tick in events:
            if kind == "held":
                self.assertIsNone(pending)
                pending = tick
            else:
                self.assertEqual(tick, pending, "presentation time changed during GPU readback")
                pending = None
                completed += 1
        self.assertGreaterEqual(completed, 2)
        for view in ("line", "close-a", "close-b"):
            image = captures / f"00-{view}-Warrior.png"
            self.assertEqual(image.read_bytes()[:8], b"\x89PNG\r\n\x1a\n")
            self.assertGreater(image.stat().st_size, 4096)
        self.assertNotIn("panicked", log)

    @model_generation.local
    def test_sylvan_duelist_panels_present_on_women_in_motion(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "sylvan-duelist"
        captures.mkdir()
        families = ["Warrior", "Mage", "orc"]
        window = self.launch("tor-client-3d", [
            "--women", "--family", ",".join(families), "--outfit", "sylvan-duelist",
            "--jump", "--capture-every", "0.5", "--capture", captures, "--capture-warmup", "2",
        ], executable=executable, extra_env={"RUST_LOG": "info"})
        self.assertEqual(window.child.wait(timeout=420), 0)
        for index, family in enumerate(families):
            motion = sorted(captures.glob(f"{index:02d}-motion-*-{family}.png"))
            self.assertGreaterEqual(len(motion), 4, family)
            self.assertGreater(len({hashlib.sha256(p.read_bytes()).digest() for p in motion}), 1)
            for view in ("line", "close-a", "close-b"):
                image = captures / f"{index:02d}-{view}-{family}.png"
                self.assertEqual(image.read_bytes()[:8], b"\x89PNG\r\n\x1a\n")
                self.assertGreater(image.stat().st_size, 4096)
        self.assertNotIn("panicked", window.stdout_path.read_text(encoding="utf-8"))

    @model_generation.local
    def test_rattlesnake_lunge_shows_the_gape_and_closes_at_contact(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = json.loads((CLIENT / "review-scripts/rattlesnake-bite.json").read_text(encoding="utf-8"))
        ticks = range(26, 36)
        script["captures"] = [{"tick": t, "name": f"pose{t}", "camera": "profile"} for t in ticks]
        script["captures"].extend({"tick": t, "name": f"body{t}", "camera": "raised"} for t in (27, 34))
        script["captures"].sort(key=lambda frame: frame["tick"])
        source = self.directory / "bite.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "bite"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        snout, mouth = {}, {}
        for tick in ticks:
            width, _, stride, rows = decode_png((output / f"pose{tick}.png").read_bytes())
            # The olive muzzle leads the silhouette against the cool gray floor.
            front, red = width, 0
            for row in rows:
                for x in range(0, width, 2):
                    r, g, b = row[x * stride:x * stride + 3]
                    if r > 90 and g > 80 and b < 0.8 * g:
                        front = min(front, x)
                    if r > 105 and g < 0.56 * r and b < 0.7 * r:
                        red += 1
            snout[tick], mouth[tick] = front, red
        self.assertGreater(min(snout.values()), 40, "snout must stay inside the frame")
        self.assertGreater(snout[27] - snout[34], 150, snout)
        self.assertLess(max(abs(snout[t + 1] - snout[t]) for t in range(26, 35)), 62, snout)
        self.assertGreater(mouth[29], 1200, mouth)
        self.assertLess(mouth[34], mouth[29] * 0.15, mouth)

        def silhouette(tick):
            width, _, stride, rows = decode_png((output / f"body{tick}.png").read_bytes())
            # Olive head and cream rattle, excluding the blue floor and shadow.
            xs = [x for row in rows for x in range(0, width, 2)
                  if row[x * stride] > 100 and row[x * stride + 1] > row[x * stride + 2] + 15]
            return min(xs), max(xs)

        head, tail = silhouette(27)
        hit, tip = silhouette(34)
        self.assertGreater(head - hit, 65)
        self.assertLess(abs(tail - tip), 38, "the strike must uncoil instead of sliding the tail")

    @model_generation.local
    def test_bat_dive_and_emu_peck_show_the_approach_before_contact(self):
        self.check_attack_approach([
            ("Bat", "strike", 31, 0.35, 0.22, 0.40),
            ("Emu", "strike", 31, 0.54, 0.22, 0.40),
        ])

    @model_generation.local
    def test_grounded_beasts_shift_weight_over_planted_feet(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        output = self.directory / "beast-reactions"
        window = self.launch("tor-client-3d", [
            "--scene-script", CLIENT / "review-scripts/beast-reactions.json", "--capture", output,
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        frames = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        self.assertEqual(len(frames), 12)
        for model in ("Quagga", "Aquator", "Griffin", "Jabberwock"):
            with self.subTest(model=model):
                poses = {f["name"]: next(a["joints"] for a in f["actors"] if a["id"] == model)
                         for f in frames}

                def point(frame, joint):
                    return poses[frame][joint][12:15]

                self.assertIn("Body", poses["guard"])
                self.assertGreater(point("ready", "Body")[2] - point("hit", "Body")[2], 0.025)
                self.assertGreater(abs(point("guard", "Body")[0] - point("dodge", "Body")[0]), 0.05)
                self.assertGreater(point("guard", "Body")[1] - point("dodge", "Body")[1], 0.02)
                feet = ["HoofBL", "HoofBR"]
                if model != "Jabberwock":
                    feet.extend(["HoofFL", "HoofFR"])
                for foot in feet:
                    for start, samples in (("ready", ("recoil", "hit", "brace", "catch")),
                                           ("guard", ("load", "duck", "dodge", "return"))):
                        for frame in samples:
                            self.assertLess(math.dist(point(start, foot), point(frame, foot)),
                                            0.02, (model, foot, frame))

    @model_generation.local
    def test_beast_lunges_show_the_approach_before_contact(self):
        self.check_attack_approach([
            ("Xeroc", "rogue.ambush_from_guise", 32, 0.25, 0.10, 0.17),
            ("Aquator", "rogue.corrode", 34, 0.18, 0.075, 0.13),
            ("Jabberwock", "strike", 31, 0.38, 0.15, 0.26),
        ])

    def check_attack_approach(self, attacks):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        # Sample at 50 Hz so both 25 Hz display offsets are covered.
        for model, action, hit, reach, single, double in attacks:
            ticks = range(hit - 7, hit + 4)
            with self.subTest(model=model):
                script = {
                    "version": 1, "hz": 50, "viewport": [384, 432],
                    "actors": [{"id": "mob", "model": model, "seed": 42,
                                "body": {"woman": False, "build": 1, "hair_tone": 2},
                                "outfit": "native", "equipment": [], "position": [0, -0.5, 0], "yaw": 0}],
                    "cameras": [{"id": "side", "position": [1.9, 0.94, 1.65],
                                 "target": [0, 0.2, 0.18], "fov_degrees": 40}],
                    "events": [{"tick": 18, "actor": "mob", "operation": {"type": "action", "name": action}}],
                    "captures": [{"tick": tick, "name": f"pose{tick}", "camera": "side"} for tick in ticks],
                }
                source = self.directory / f"{model}.json"
                source.write_text(json.dumps(script), encoding="utf-8")
                output = self.directory / model
                window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                                     executable=executable, extra_env={"TOR_RENDER_PROFILE": "low"}, capture_stderr=True)
                self.assertEqual(window.child.wait(timeout=180), 0)
                report = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
                heads = {s["tick"]: s["actors"][0]["joints"]["Head"][12:15] for s in report["captures"]}
                self.assertEqual(sorted(heads), list(ticks))
                self.assertGreater(heads[hit][2] - heads[hit - 6][2], reach)
                self.assertLess(math.dist(heads[hit], heads[hit + 2]), 0.03)
                for step, limit in [(1, single), (2, double)]:
                    peak = max(math.dist(heads[t], heads[t + step]) for t in ticks if t + step in heads)
                    self.assertLess(peak, limit, (model, step, peak))

    @model_generation.local
    def test_emu_scans_in_short_darts_between_holds(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 60, "viewport": [384, 432],
            "actors": [{"id": "mob", "model": "Emu", "seed": 42,
                        "body": {"woman": False, "build": 1, "hair_tone": 2},
                        "outfit": "native", "equipment": [], "position": [0, -0.5, 0], "yaw": 0}],
            "cameras": [{"id": "front", "position": [0.18, 0.86, 1.65],
                         "target": [0, 0.50, 0.22], "fov_degrees": 24}],
            "events": [],
            "captures": [{"tick": tick, "name": f"idle{tick}", "camera": "front"}
                         for tick in range(12, 23)],
        }
        source = self.directory / "scan.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "scan"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)

        def beak(tick):
            # The dark tip crosses the grey backdrop just left of the neck.
            _, _, stride, rows = decode_png((output / f"idle{tick}.png").read_bytes())
            return min(x for row in rows[302:311] for x in range(80, 160) if row[x * stride] < 80)

        tips = [beak(tick) for tick in range(12, 23)]
        self.assertGreater(tips[0] - tips[-1], 13, tips)
        self.assertLessEqual(abs(tips[0] - tips[1]), 1, tips)
        self.assertLessEqual(abs(tips[-1] - tips[-2]), 1, tips)
        self.assertLessEqual(max(abs(a - b) for a, b in zip(tips, tips[1:])), 6, tips)

    @model_generation.local
    def test_quick_gestures_keep_a_visible_continuous_hand_path(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        actions = [(5, "rogue.freezing_touch"), (50, "rogue.fear"), (110, "dislocating_strike")]
        ticks = [*range(13, 23), *range(60, 72), *range(118, 130)]
        script = {
            "version": 1, "hz": 50, "viewport": [384, 432],
            "actors": [{"id": "actor", "model": "Human", "seed": 17,
                        "body": {"woman": False, "hair": 0}, "outfit": "commoner",
                        "equipment": [], "position": [0, -0.5, 0], "yaw": 0}],
            "cameras": [{"id": "side", "position": [-8, 2.9, 0.86],
                         "target": [0, 0.4, 0.22], "fov_degrees": 43},
                        {"id": "front", "position": [0, 3, 8],
                         "target": [0, 0.4, 0], "fov_degrees": 43}],
            "events": [{"tick": tick, "actor": "actor", "operation": {"type": "action", "name": name}}
                       for tick, name in actions],
            "captures": [{"tick": tick, "name": f"pose-{tick}", "camera": "side" if tick < 50 else "front"}
                         for tick in ticks],
        }
        source = self.directory / "gestures.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "gestures"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["status"], "complete")
        hands = {s["tick"]: s["actors"][0]["joints"]["HandR"][12:15] for s in manifest["captures"]}
        self.assertEqual(sorted(hands), ticks)
        for tick in ticks:
            if tick - 1 in hands:
                self.assertLess(math.dist(hands[tick - 1], hands[tick]), 0.15, tick)

        # At gameplay size the hand should extend past the chest without
        # retreating to the hip. Warm skin and cloth stand out from grey.
        def front_edge(tick):
            _, _, stride, rows = decode_png((output / f"pose-{tick}.png").read_bytes())
            return max(x for row in rows[196:228] for x in range(140, 260)
                       if row[x * stride] > row[x * stride + 2] + 20)

        edges = [front_edge(tick) for tick in range(13, 23)]
        self.assertGreater(edges[-1] - edges[0], 18, edges)
        self.assertTrue(all(b >= a - 2 for a, b in zip(edges, edges[1:])), edges)
        self.assertLess(hands[69][0], hands[60][0] - 0.12)
        self.assertGreater(hands[125][1], hands[118][1] + 0.12)

    @model_generation.local
    def test_heavy_swing_and_thrust_recovery(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [384, 432],
            "actors": [{"id": "wearer", "model": "Human", "seed": 17,
                        "body": {"woman": False, "hair": 0}, "outfit": "commoner",
                        "equipment": [], "position": [0, -0.5, 0], "yaw": 0}],
            "cameras": [{"id": "side", "position": [2.5, 0.55, 1.5],
                         "target": [0, 0.45, 0.17], "fov_degrees": 43}],
            "events": [{"tick": tick, "actor": "wearer", "operation": {"type": "action", "name": name}}
                       for tick, name in [(5, "heavy"), (66, "thrust")]],
            "captures": [{"tick": tick, "name": name, "camera": "side"}
                         for tick, name in [(5, "rest"), (21, "raised"), (30, "contact"),
                                            (80, "extended"), (85, "returning"), (89, "landed")]],
        }
        source = self.directory / "swing.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "swing"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)

        def silhouette_top(name):
            # Ignore isolated edge pixels against the dark sky.
            _, _, stride, rows = decode_png((output / f"{name}.png").read_bytes())
            return next(y for y, row in enumerate(rows)
                        if sum(row[x * stride] > 75 for x in range(100, 310)) >= 6)

        rest = silhouette_top("rest")
        self.assertLess(silhouette_top("raised"), rest - 10)
        self.assertGreater(silhouette_top("contact"), rest + 30)

        def toe(name):
            # The leading brown boot moves right toward rest in this view.
            _, _, stride, rows = decode_png((output / f"{name}.png").read_bytes())
            return min(x for row in rows[382:417] for x in range(100, 245)
                       if row[x * stride] > row[x * stride + 2] + 18)

        start, middle, end = map(toe, ("extended", "returning", "landed"))
        self.assertGreater(middle - start, 8)
        self.assertGreater(end - middle, 8)
        self.assertLess(abs(end - toe("rest")), 4)

    @model_generation.local
    def test_leprechaun_keeps_his_fingers_outside_the_cuff_during_the_toss(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        script = {
            "version": 1, "hz": 50, "viewport": [384, 432],
            "actors": [{"id": "wearer", "model": "Leprechaun", "seed": 7,
                        "body": {"woman": False}, "outfit": "native", "equipment": [],
                        "position": [0, -0.5, 0], "yaw": 0}],
            "cameras": [{"id": "hand", "position": [-1.0, 0.42, 1.37],
                         "target": [-0.14, 0.29, 0.1], "fov_degrees": 33}],
            "events": [],
            "captures": [{"tick": tick, "name": f"raising{tick}", "camera": "hand"}
                         for tick in (67, 69)],
        }
        source = self.directory / "toss.json"
        source.write_text(json.dumps(script), encoding="utf-8")
        output = self.directory / "toss"
        window = self.launch("tor-client-3d", ["--scene-script", source, "--capture", output],
                             executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        # The fingers extend to screen right of the palm as it rises
        # against the green coat. A backwards flip tucks them into the cuff.
        for tick, minimum in [(67, 35), (69, 120)]:
            _, _, stride, rows = decode_png((output / f"raising{tick}.png").read_bytes())
            fingers = sum(row[x * stride] > row[x * stride + 1] + 15
                          for row in rows[334:355] for x in range(202, 218))
            self.assertGreater(fingers, minimum, f"tucked fingers at tick {tick}")

    @model_generation.local
    def test_quagga_lap_stays_visible_in_both_close_views(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "quagga-lap"
        captures.mkdir()
        window = self.launch("tor-client-3d", [
            "--antic", "2", "--family", "quagga", "--capture-warmup", "0.1",
            "--review-step-hz", "50", "--capture", captures,
        ], executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=180), 0)
        for view in ("line", "close-a", "close-b"):
            image = captures / f"00-{view}-quagga.png"
            width, height, stride, rows = decode_png(image.read_bytes())
            # The ochre coat stands out against the grey cave. A complete
            # screenshot can still show only the starting position.
            coat = 0
            for y in range(24, 136):
                row = rows[y * height // 160]
                for x in range(32, 224):
                    i = (x * width // 256) * stride
                    if row[i] - row[i + 2] > 40:
                        coat += 1
            self.assertGreater(coat, 100, view)

    @model_generation.local
    def test_macarena_alternates_elbows_and_completes_the_turning_hop(self):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "macarena"
        captures.mkdir()
        window = self.launch("tor-client-3d", [
            "--antic", "3", "--family", "Warrior", "--women", "--outfit", "commoner",
            "--capture-warmup", "0.1", "--review-step-hz", "50", "--capture-every", "0.19",
            "--capture", captures,
        ], executable=executable, capture_stderr=True)
        self.assertEqual(window.child.wait(timeout=240), 0)
        frames = sorted(captures.glob("*-motion-*.png"))
        self.assertGreater(float(frames[-1].name.split("-")[2]), 8.0)

        def sample(index):
            width, height, stride, rows = decode_png(frames[index].read_bytes())

            # Sample in normalized screen space. Tan sleeves stand out from
            # the cool stone behind the head and above the horizon.
            def warm(x, y):
                start = (x * width // 320) * stride
                r, g, b = rows[y * height // 180][start:start + 3]
                return r > b + 22 and g > b + 10 and r > 68

            return warm

        def elbows(index):
            warm = sample(index)
            return tuple(sum(warm(x, y) for x in range(left, left + 40)
                             for y in range(52, 83)) > 320 for left in (100, 180))

        self.assertEqual([elbows(i) for i in (17, 19, 21, 23, 25)],
                         [(False, False), (True, False), (True, True), (False, True), (False, False)])

        def crown(index):
            warm = sample(index)
            return min(y for y in range(45, 125) for x in range(145, 175) if warm(x, y))

        self.assertLess(crown(36) + 3, min(crown(35), crown(37)))

    @model_generation.local
    def test_skinned_lineup_has_no_depth_prepass_speckles(self):
        from render_pixels import dark_fraction
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "skin-depth"
        captures.mkdir()
        window = self.launch("tor-client-3d", [
            "--lineups", "--family", "Warrior", "--outfit", "ranger",
            "--capture", captures, "--capture-warmup", "2",
        ], executable=executable)
        self.assertEqual(window.child.wait(timeout=180), 0)
        # Undecorated skin inside the first Ranger's collar. FXC on the
        # review host left rejected fragments; DXC retains continuous skin.
        image = (captures / "00-close-a-Warrior.png").read_bytes()
        fraction = dark_fraction(image, (0.475, 0.54, 0.512, 0.59))
        self.assertLess(fraction, 0.002, f"dark holes in exposed skin: {fraction:.3%}")

    @model_generation.local
    def test_character_study_outfits_present_paired_bodies(self):
        """Every study recipe reaches real GPU frames on the mixed-sex lineup."""
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        studies = ["elven-ranger", "rogue", "paladin", "barbarian", "valkyrie", "cleric",
                   "druid", "bard", "vampire-noble", "necromancer", "desert"]
        for outfit in studies:
            with self.subTest(outfit=outfit):
                captures = self.directory / ("study-" + outfit)
                captures.mkdir()
                animated = outfit in ("barbarian", "cleric", "druid", "bard", "necromancer")
                arguments = [
                    "--lineups", "--family", "Warrior", "--outfit", outfit,
                    "--capture", captures, "--capture-warmup", "2",
                ]
                if animated:
                    arguments += ["--jump", "--capture-every", "0.5"]
                window = self.launch("tor-client-3d", arguments, executable=executable)
                self.assertEqual(window.child.wait(timeout=180), 0, outfit)
                motion = sorted(captures.glob("00-motion-*-Warrior.png"))
                if animated:
                    self.assertGreaterEqual(len(motion), 4, outfit)
                    self.assertGreater(len({hashlib.sha256(image.read_bytes()).digest() for image in motion}), 1,
                                       f"{outfit}: timed motion must present changing frames")
                images = [captures / f"00-{view}-Warrior.png" for view in ("line", "close-a", "close-b")]
                for image in images + motion:
                    data = image.read_bytes()
                    self.assertEqual(data[:8], b"\x89PNG\r\n\x1a\n")
                    self.assertEqual(data[-12:], b"\x00\x00\x00\x00IEND\xaeB`\x82")
                    self.assertGreater(len(data), 4096, f"{outfit}: {image.name}")
                self.assertNotIn("panicked", window.stdout_path.read_text(encoding="utf-8"))

    @model_generation.local
    def test_wardrobe_dresses_lineups_and_redresses_them_live(self):
        """Humanoids of different kinds are dressed in one outfit from the
        wardrobe, then redressed while they move, reaching real GPU frames."""
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "wardrobe-lineup"
        captures.mkdir(parents=True)
        families = ["Warrior", "blue sentinel", "zombie", "vampire", "orc", "nymph", "medusa", "phantom", "wraith"]
        window = self.launch("tor-client-3d", [
            "--lineups", "--family", ",".join(families), "--outfit", "ranger",
            "--wardrobe-cycle", "1.5", "--capture", captures, "--capture-warmup", "2",
        ], executable=executable)
        self.assertEqual(window.child.wait(timeout=240), 0, "line-ups must finish while being redressed")
        for index, name in enumerate(families):
            for view in ("line", "close-a", "close-b"):
                label = name.replace(" ", "_")
                image = captures / f"{index:02d}-{view}-{label}.png"
                self.assertTrue(image.exists(), f"missing {image.name}")
                data = image.read_bytes()
                self.assertEqual(data[:8], b"\x89PNG\r\n\x1a\n")
                self.assertGreater(len(data), 4096, image.name)
        self.assertEqual(len(list(captures.glob("*.png"))), len(families) * 3)
        log = window.stdout_path.read_text(encoding="utf-8")
        redressed = [line for line in log.splitlines() if line.startswith("Wardrobe redressed")]
        self.assertTrue(redressed, "the wardrobe must redress the line-ups while they run")
        # Nine four-second family studies advance outfits on presented time,
        # not on wall time spent regenerating models or waiting for readback.
        outfits = [line.rsplit(" as ", 1)[-1] for line in redressed]
        self.assertEqual(outfits[:6], ["Knight", "Courtier", "Leotard", "Sarong", "Tavern", "Queen"])
        self.assertLessEqual(len(outfits), 26, "paused capture time must not repeatedly rebuild outfits")
        self.assertTrue(any(" 0 humanoids" not in line for line in redressed), log[-2000:])
        self.assertNotIn("panicked", log)

    @model_generation.local
    def test_both_mages_redress_live_without_losing_their_lineups(self):
        """Both caster palettes accept shared outfits on the mixed-sex lineup."""
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "mage-wardrobe"
        captures.mkdir(parents=True)
        families = ["Mage", "red arcanist"]
        window = self.launch("tor-client-3d", [
            "--lineups", "--family", ",".join(families), "--outfit", "ranger",
            "--wardrobe-cycle", "1.5", "--capture", captures, "--capture-warmup", "2",
        ], executable=executable)
        self.assertEqual(window.child.wait(timeout=240), 0)
        for index, name in enumerate(families):
            for view in ("line", "close-a", "close-b"):
                image = captures / f"{index:02d}-{view}-{name.replace(' ', '_')}.png"
                data = image.read_bytes()
                self.assertEqual(data[:8], b"\x89PNG\r\n\x1a\n")
                self.assertGreater(len(data), 4096, image.name)
        self.assertEqual(len(list(captures.glob("*.png"))), 6)
        log = window.stdout_path.read_text(encoding="utf-8")
        redressed = [line for line in log.splitlines() if line.startswith("Wardrobe redressed")]
        self.assertTrue(redressed, log[-2000:])
        self.assertTrue(all(" 5 humanoids" in line for line in redressed), redressed)
        self.assertEqual([line.rsplit(" as ", 1)[-1] for line in redressed][:2], ["Knight", "Courtier"])
        self.assertNotIn("panicked", log)

    @model_generation.local
    def test_equipment_overlays_present_and_survive_live_wardrobe_changes(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        for outfit, cycle in [("royal-princess", False), ("native", True)]:
            with self.subTest(outfit=outfit):
                captures = self.directory / ("equipment-" + outfit)
                captures.mkdir(parents=True)
                args = ["--lineups", "--family", "Warrior,Mage,wraith", "--outfit", outfit,
                        "--wear", "helm", "--wear", "boots", "--wear", "cloak", "--wear", "breastplate",
                        "--capture", captures, "--capture-warmup", "2"]
                if cycle:
                    args += ["--wardrobe-cycle", "1.5"]
                window = self.launch("tor-client-3d", args, executable=executable)
                self.assertEqual(window.child.wait(timeout=240), 0)
                for index, family in enumerate(["Warrior", "Mage", "wraith"]):
                    for view in ("line", "close-a", "close-b"):
                        image = captures / f"{index:02d}-{view}-{family}.png"
                        data = image.read_bytes()
                        self.assertEqual(data[:8], b"\x89PNG\r\n\x1a\n")
                        self.assertGreater(len(data), 4096, image.name)
                log = window.stdout_path.read_text(encoding="utf-8")
                equipped = [line for line in log.splitlines() if line.startswith("Equipped wardrobe")]
                self.assertGreaterEqual(len(equipped), 10)
                for line in equipped:
                    for item in ["SteelHelm", "LeatherBoots", "TravelCloak", "SteelBreastplate"]:
                        self.assertIn(item, line)
                if cycle:
                    self.assertTrue(any("wardrobe Commoner:" in line for line in equipped))
                    self.assertTrue(any("wardrobe Ranger:" in line for line in equipped))
                    self.assertNotIn("Wardrobe redressed 0 humanoids", log)
                self.assertNotIn("panicked", log)

    @model_generation.local
    def test_held_sword_presents_in_native_bestiary(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        captures = self.directory / "held-sword"
        captures.mkdir()
        # Standard bestiary warriors carry swords; five-person --lineups
        # intentionally omit them and cannot witness a held-item attachment.
        window = self.launch("tor-client-3d", [
            "--bestiary", "--outfit", "ranger",
            "--capture", captures,
            "--capture-every", "1", "--capture-warmup", "2", "--quit-after", "6",
        ], executable=executable)
        self.assertEqual(window.child.wait(timeout=180), 0)
        images = sorted(captures.glob("*.png"))
        self.assertGreaterEqual(len(images), 3)
        for image in images:
            data = image.read_bytes()
            self.assertEqual(data[:8], b"\x89PNG\r\n\x1a\n")
            self.assertGreater(len(data), 4096)
        self.assertGreater(len({hashlib.sha256(p.read_bytes()).digest() for p in images}), 1)
        log = window.stdout_path.read_text(encoding="utf-8")
        self.assertNotIn("panicked", log)

    def test_equipment_preview_rejects_live_and_unknown_selections(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        cases = [
            (["--connect", "127.0.0.1:1", "--wear", "helm"], "live equipment is server-owned"),
            (["--connect", "127.0.0.1:1", "--lineups", "--wear", "boots"], "live equipment is server-owned"),
            (["--lineups", "--wear", "unknown"], "unknown equipment"),
        ]
        for index, (args, expected) in enumerate(cases):
            with self.subTest(args=args):
                log = self.directory / f"equipment-rejected-{index}.log"
                with log.open("w", encoding="utf-8") as output:
                    result = subprocess.run([executable, *args], stdout=output, stderr=subprocess.STDOUT, timeout=10)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(expected, log.read_text(encoding="utf-8"))

    def own_private_backend_cleanup(self, pid):
        """Retain an OS process handle so failed tests cannot leak a backend
        or accidentally terminate a later process that reuses its PID.
        """
        if os.name == "nt":
            import ctypes
            from ctypes import wintypes
            kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
            kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
            kernel32.OpenProcess.restype = wintypes.HANDLE
            kernel32.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
            kernel32.TerminateProcess.argtypes = [wintypes.HANDLE, wintypes.UINT]
            kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
            handle = kernel32.OpenProcess(0x100001, False, pid)
            self.assertTrue(handle, f"cannot retain private server process: {ctypes.get_last_error()}")
            def cleanup():
                try:
                    if kernel32.WaitForSingleObject(handle, 0) == 258:
                        if not kernel32.TerminateProcess(handle, 1):
                            self.assertEqual(kernel32.WaitForSingleObject(handle, 0), 0)
                        self.assertEqual(kernel32.WaitForSingleObject(handle, 10_000), 0)
                finally:
                    kernel32.CloseHandle(handle)
            self.addCleanup(cleanup)
        else:
            import signal
            handle = os.pidfd_open(pid)
            def cleanup():
                import select
                try:
                    if not select.select([handle], [], [], 0)[0]:
                        try:
                            signal.pidfd_send_signal(handle, signal.SIGKILL)
                        except ProcessLookupError:
                            pass
                        self.assertTrue(select.select([handle], [], [], 10)[0])
                finally:
                    os.close(handle)
            self.addCleanup(cleanup)

    def tap(self, window, native, name, done):
        """Type one key once, then wait for the frame showing its effect.

        X delivers a whole keystroke, so nothing is held across slow frames
        for it to auto-repeat. A posted Windows key-down must still be down
        when the client samples input, so it is held only until the client
        reports it pressed."""
        if getattr(native, "stroke", None):
            native.stroke(name)
            return self.captured(window, lambda frame: not frame["busy"] and done(frame))
        code = ("Key" + name.upper() if name.isalpha() and len(name) == 1 else
                "Digit" + name if name.isdigit() else {"Return": "Enter", "space": "Space", "Up": "ArrowUp",
                                                       "Down": "ArrowDown", "Left": "ArrowLeft", "Right": "ArrowRight",
                                                       "bracketleft": "BracketLeft", "bracketright": "BracketRight"}.get(name, name))
        native(name, True)
        try:
            self.captured(window, lambda frame: code in frame["keys"])
        finally:
            native(name, False)
        return self.captured(window, lambda frame: code not in frame["keys"] and not frame["busy"] and done(frame))

    def native_keys(self, client, *, expected_title="Thresholds of Ruin — 3D prototype"):
        handle = self._native_window(client, expected_title=expected_title)
        if os.name == "nt":
            import ctypes
            from ctypes import wintypes
            user32 = ctypes.WinDLL("user32", use_last_error=True)
            user32.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
            user32.MapVirtualKeyW.argtypes = [wintypes.UINT, wintypes.UINT]
            def key(name, down):
                vk = ord(name.upper()) if len(name) == 1 and name.isascii() and name.isalnum() else {
                    "Escape": 0x1B, "space": 0x20, "Return": 0x0D, "Tab": 0x09, "Control_L": 0x11,
                    "Up": 0x26, "Down": 0x28, "Left": 0x25, "Right": 0x27,
                    "PageUp": 0x21, "PageDown": 0x22, "Home": 0x24, "End": 0x23, "F2": 0x71, "F4": 0x73, "F5": 0x74, "F6": 0x75, "F7": 0x76, "F10": 0x79, "F11": 0x7A, "F12": 0x7B,
                    "bracketleft": 0xDB, "bracketright": 0xDD,
                }[name]
                scan = user32.MapVirtualKeyW(vk, 0)
                extended = name in ("Up", "Down", "Left", "Right", "PageUp", "PageDown", "Home", "End")
                self.assertTrue(user32.PostMessageW(handle, 0x100 if down else 0x101, vk,
                    1 | (scan << 16) | (0x01000000 if extended else 0) | (0 if down else 0xC0000000)))
            return key
        def key(name, down):
            # Winit consumes XInput events. Use XTEST on the focused game
            # window instead of synthetic core events sent with --window.
            subprocess.run(["xdotool", "windowfocus", "--sync", handle], check=True, timeout=10)
            subprocess.run(["xdotool", "keydown" if down else "keyup", name], check=True, timeout=10)
        def stroke(name):
            subprocess.run(["xdotool", "windowfocus", "--sync", handle], check=True, timeout=10)
            subprocess.run(["xdotool", "key", name], check=True, timeout=10)
        key.stroke = stroke
        return key

    def test_private_launches_keep_prior_saves_and_stop_their_own_server(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        saves = self.directory / "private-saves"
        prior = None
        for session in range(2):
            window = self.launch("tor-client-3d", [
                "--server-bin", self.bin / ("tor-server" + self.suffix), "--scenario", ROOT / "scenarios/two-room",
                "--save-root", saves, "--seed", "42", "--capture", self.directory / f"private-{session}",
                "--capture-every", "0.4", "--quit-after", "120",
            ], executable=executable)
            started = self.frame(window, lambda frame: frame.get("type") == "local_server", seconds=90)
            self.assertNotEqual(started["pid"], window.child.pid)
            self.own_private_backend_cleanup(started["pid"])
            self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
            native = self.native_keys(window)
            try:
                native("Escape", True)
                self.assertEqual(window.child.wait(timeout=40), 0)
            finally:
                if window.child.poll() is None:
                    native("Escape", False)
            host, port = started["address"].rsplit(":", 1)
            with self.assertRaises(OSError, msg="the private backend must stop with its owning window"):
                with socket.create_connection((host, int(port)), timeout=2):
                    pass
            save = Path(started["save"])
            self.assertTrue(save.is_file())
            if prior:
                path, contents = prior
                self.assertNotEqual(save, path)
                self.assertEqual(path.read_bytes(), contents, "a later launch changed a prior save")
            prior = (save, save.read_bytes())

    @non_graphical
    def test_missing_connection_credential_is_rejected_before_opening_the_splash(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        environment = dict(os.environ)
        environment.pop("TOR_SERVER_TOKEN", None)
        captures = self.directory / "invalid-connection-captures"
        log = self.directory / "invalid-connection.log"
        with log.open("w", encoding="utf-8") as output:
            result = subprocess.run([executable, "--connect", "127.0.0.1:1", "--capture", captures],
                                    env=environment, stdout=output, stderr=subprocess.STDOUT, timeout=30)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(captures.exists(), "invalid credentials must be rejected before splash presentation or capture side effects")
        self.assertIn("TOR_SERVER_TOKEN", log.read_text(encoding="utf-8"))

    @non_graphical
    def test_live_appearance_override_is_rejected_before_connecting(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        log = self.directory / "appearance-option.log"
        with log.open("w", encoding="utf-8") as output:
            result = subprocess.run([executable, "--connect", "127.0.0.1:1", "--appearance", "woman"],
                                    stdout=output, stderr=subprocess.STDOUT, timeout=10)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("live appearance is server-owned", log.read_text(encoding="utf-8"))

    def test_crowd_names_clear_visible_status_frames(self):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix),
            "--scenario", CLIENT / "scenarios/crowd-hundred", "--seed", "7", "--distance", "9",
            "--save-root", self.directory / "name-saves", "--capture", self.directory / "names",
            "--capture-every", "1",
        ], executable=executable)
        started = self.frame(window, lambda f: f.get("type") == "local_server", seconds=90)
        self.own_private_backend_cleanup(started["pid"])
        frame = self.captured(window, lambda f: f["has_control"] and f["hud"]["status_bounds"]
                              and any(a["label_bounds"] for a in f["actors"]))
        for actor in frame["actors"]:
            if actor["label_bounds"]:
                left, top, right, bottom = actor["label_bounds"]
                for x0, y0, x1, y1 in frame["hud"]["status_bounds"]:
                    self.assertTrue(right <= x0 or left >= x1 or bottom <= y0 or top >= y1,
                                    f"{actor['name']} overlaps status frame {[x0, y0, x1, y1]}")

    def test_bedrock_moss_has_small_colonies_and_quartz_tapers(self):
        self.check_bedrock("full")

    def test_tablet_bedrock_preserves_moss_and_quartz(self):
        self.check_bedrock("low")

    def check_bedrock(self, profile):
        from render_pixels import decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--server-bin", self.bin / ("tor-server" + self.suffix),
            "--scenario", CLIENT / "scenarios/menagerie", "--seed", "7", "--distance", "9",
            "--save-root", self.directory / "bedrock-saves", "--capture", self.directory / "bedrock",
            "--capture-every", "1",
        ], executable=executable, extra_env={"TOR_RENDER_PROFILE": profile}, capture_stderr=True)
        started = self.frame(window, lambda f: f.get("type") == "local_server", seconds=90)
        self.own_private_backend_cleanup(started["pid"])
        frame = self.captured(window, lambda f: f["has_control"] and any(
            a["is_self"] and a["model_ready"] for a in f["actors"]))
        width, height, channels, rows = decode_png(Path(frame["png"]).read_bytes())

        output = window.stderr_path.read_text(encoding="utf-8") + window.stdout_path.read_text(encoding="utf-8")
        self.assertEqual([line for line in output.splitlines()
                          if "ERROR" in line and any(term in line.lower() for term in ("shader", "pipeline", "wgpu"))], [])

        # Two exposed patches in the fixed camera, away from labels and actors.
        def rgb(x, y):
            i = channels * (width // 2 + round(x * height / 928))
            return rows[height // 2 + round(y * height / 928)][i:i+3]

        def green(x, y):
            r, g, _ = rgb(x, y)
            return g - r

        # The green channel relative to red separates moss from shadow.
        # Second differences ignore a smooth wash over an entire rock.
        moss = [(x, y) for y in range(-104, -66) for x in range(184, 267)]
        self.assertGreater(sum(green(x, y) > 0 for x, y in moss), len(moss) // 6)
        textured = sum(abs(green(x-3, y) + green(x+3, y) - 2 * green(x, y)) >= 7 for x, y in moss)
        self.assertGreater(textured, len(moss) // 80, "moss lacks small-scale variation")
        seam = [rgb(x, y)[1] for x in range(58, 166) for y in range(10, 66)]
        # Keep both the light tips and the darker, weathered patches.
        # A uniformly painted floor also passes the upper bound alone.
        self.assertGreater(sum(g > 138 for g in seam), 5, "missing pale mineral tips")
        self.assertGreater(sum(g < 115 for g in seam), 10, "missing weathered rock")
        self.assertLess(sum(g > 152 for g in seam), len(seam) // 25, "broad white quartz band")

    def test_tablet_cave_shader_lights_the_menagerie_floor(self):
        self.check_tablet_menagerie("low,shadows=on")

    def test_compact_model_lighting_renders_the_unshadowed_menagerie(self):
        self.check_tablet_menagerie("low")

    def check_tablet_menagerie(self, profile):
        from render_pixels import awareness_luminance, decode_png

        self.server(scenario=CLIENT / "scenarios/menagerie")
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "tablet-cave", "--capture-every", "0.4",
        ], executable=executable, extra_env={
            "TOR_3D_PROFILE_BUILD": "1",
            "TOR_RENDER_PROFILE": profile,
        }, capture_stderr=True)
        frame = self.captured(window, lambda f: f["has_control"] and not f["busy"] and f["lit_cells"] > 0
                              and any(a["is_self"] and a["model_ready"] for a in f["actors"]))
        self.assertGreater(frame["active_point_lights"], 0)
        log = window.stderr_path.read_text(encoding="utf-8")
        self.assertIn("baked=true diffuse=true", log)
        self.assertIn("3d_cave_stone_gaps baked format=Rgba8Unorm", log)
        output = log + window.stdout_path.read_text(encoding="utf-8")
        self.assertRegex(output, r"3d_model_materials count=[1-9]")
        errors = [line for line in output.splitlines() if "failed to process shader" in line]
        self.assertEqual(errors, [])
        observer = next(a for a in frame["actors"] if a["is_self"])
        floor, _ = awareness_luminance(decode_png(Path(frame["png"]).read_bytes()), observer["screen"])
        self.assertGreater(floor, 0)

    def test_dark_awareness_has_no_decorative_lights_and_a_dimmer_presented_scene(self):
        from render_pixels import awareness_luminance, decode_png

        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        luminance = {}
        floor, distant = {}, {}
        for lit in (True, False):
            mode = "lit" if lit else "dark"
            package = self.directory / f"lighting-{mode}"
            shutil.copytree(CLIENT / "scenarios/menagerie", package)
            region = package / "regions/1.toml"
            region.write_text(f'lit = {str(lit).lower()}\n' + region.read_text(encoding="utf-8"),
                              encoding="utf-8", newline="\n")
            log = self.directory / f"lighting-{mode}-validation.log"
            with log.open("w", encoding="utf-8") as output:
                result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                        stdout=output, stderr=subprocess.STDOUT, timeout=90)
            self.assertEqual(result.returncode, 0, log.read_text(encoding="utf-8")[-2500:])
            self.save = self.directory / f"lighting-{mode}.db"
            server = self.server(scenario=package)
            window = self.launch("tor-client-3d", [
                "--connect", self.address, "--capture", self.directory / f"captures-{mode}",
                "--capture-every", "0.4", "--quit-after", "120",
            ], executable=executable)
            frame = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
            self.assertGreater(frame["visible_cells"], 0, "dark body awareness still discloses geometry")
            self.assertIs(frame["torch_visible"], lit)
            if lit:
                self.assertGreater(frame["lit_cells"], 0)
                self.assertGreater(frame["active_point_lights"], 0, "lit positive control must retain artistic lights")
            else:
                self.assertEqual(frame["lit_cells"], 0)
                self.assertEqual(frame["active_point_lights"], 0, "darkness must suppress every decorative point light")
            self.assertIsNotNone(frame["scene_luminance"], "brightness evidence must come from actual GPU pixels")
            luminance[lit] = frame["scene_luminance"]
            observer = next(actor for actor in frame["actors"] if actor["is_self"])
            pixels = decode_png(Path(frame["png"]).read_bytes())
            floor[lit], distant[lit] = awareness_luminance(pixels, observer["screen"])
            native = self.native_keys(window)
            try:
                native("Escape", True)
                self.assertEqual(window.child.wait(timeout=40), 0)
            finally:
                if window.child.poll() is None:
                    native("Escape", False)
            server.stop(save=False)
        self.assertGreater(luminance[True], luminance[False], luminance)
        self.assertLess(floor[False], floor[True], floor)
        self.assertGreater(floor[False], floor[True] * 0.50,
                           f"the currently disclosed floor is too dark to read: {floor}")
        self.assertLess(distant[False], min(distant[True], floor[False]) * 0.10,
                        f"the undisclosed background should stay dark: {distant}")

    def _native_window(self, client, *, expected_title="Thresholds of Ruin \u2014 3D prototype"):
        # The window appears a few frames after the first settled picture,
        # which can take seconds on a software renderer.
        deadline = time.monotonic() + 30
        while not (windows := self._visible_windows(client, expected_title)):
            self.assertIsNone(client.child.poll(), "the client ended before showing its window")
            self.assertLess(time.monotonic(), deadline, "the client never showed its window")
            time.sleep(0.05)
        self.assertEqual(len(windows), 1, "native input needs the client's unique game window")
        return windows[0]

    def _visible_windows(self, client, expected_title):
        if os.name == "nt":
            import ctypes
            from ctypes import wintypes
            user32 = ctypes.WinDLL("user32", use_last_error=True)
            callback_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
            user32.EnumWindows.argtypes = [callback_type, wintypes.LPARAM]
            user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
            user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
            user32.IsWindowVisible.argtypes = [wintypes.HWND]
            handles = []
            @callback_type
            def find(hwnd, _):
                pid = wintypes.DWORD()
                user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
                if pid.value == client.child.pid and user32.IsWindowVisible(hwnd):
                    title = ctypes.create_unicode_buffer(256)
                    user32.GetWindowTextW(hwnd, title, len(title))
                    # Winit may also own a visible IME helper; input belongs to
                    # the unique game window, identified by both PID and title.
                    if title.value == expected_title:
                        handles.append(hwnd)
                return True
            user32.EnumWindows(find, 0)
            return handles
        try:
            return subprocess.check_output([
                "xdotool", "search", "--onlyvisible", "--pid", str(client.child.pid),
            ], text=True, timeout=10).split()
        except subprocess.CalledProcessError as error:
            if error.returncode == 1:  # Nothing matches yet.
                return []
            raise

    def fallback_package(self):
        package = self.directory / "fallback-models"
        shutil.copytree(CLIENT / "scenarios/menagerie", package)
        for relative in ("scenario.toml", "catalog/actors.toml"):
            path = package / relative
            text = path.read_text(encoding="utf-8")
            text = text.replace('"creature.animal.bird.emu"', '"creature.unmodelled"')
            text = text.replace('"creature.animal.equine.quagga"', '"creature.animal.equine.authored"')
            path.write_text(text, encoding="utf-8", newline="\n")
        path = package / "catalog/items.toml"
        with path.open("a", encoding="utf-8", newline="\n") as output:
            output.write('\n[items."rogue.unknown_object"]\nname = "unfamiliar relic"\nclass = "misc"\nidentity = "item.misc.unfamiliar-relic"\n')
        path = package / "regions/1.toml"
        path.write_text(path.read_text(encoding="utf-8").replace(
            "items = [", 'items = [\n  { id = 104, at = [2,4,0], archetype = "rogue.unknown_object" },',
        ), encoding="utf-8", newline="\n")
        log = self.directory / "fallback-validation.log"
        with log.open("w", encoding="utf-8") as output:
            result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                    cwd=ROOT, stdout=output, stderr=subprocess.STDOUT, timeout=90)
        self.assertEqual(result.returncode, 0, log.read_text(encoding="utf-8")[-2500:])
        return package

    def captured(self, client, predicate=lambda frame: True):
        frame = self.frame(client, lambda frame: frame.get("type") == "3d_frame" and predicate(frame), seconds=90)
        self.assertTrue(frame["gpu_readback"])
        self.assertEqual(frame["captures_in_flight"], 1, "GPU capture requests must apply readback backpressure")
        self.assertFalse(frame["fatal"])
        self.assertIsNotNone(frame["renderer"], "GPU evidence must identify its actual renderer")
        if os.name == "nt" and "WGPU_BACKEND" not in os.environ:
            self.assertEqual(frame["renderer"]["backend"], "Dx12", "Windows must use the tested default backend")
        image = Path(frame["png"]).read_bytes()
        self.assertEqual(image[:8], b"\x89PNG\r\n\x1a\n")
        width, height = struct.unpack(">II", image[16:24])
        self.assertGreaterEqual(width, 640)
        self.assertGreaterEqual(height, 480)
        self.assertGreater(len(image), 4096, "capture must contain a rendered scene")
        render_errors = [line for line in client.stdout_path.read_text(encoding="utf-8").splitlines()
                         if "ERROR" in line and any(word in line.lower() for word in ("shader", "pipeline", "wgpu"))]
        self.assertFalse(render_errors, "\n".join(render_errors)[-2500:])
        return frame

    def test_unknown_models_render_and_the_item_remains_usable_with_native_input(self):
        package = self.fallback_package()
        server = self.server(scenario=package)
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "captures", "--capture-every", "0.4",
            "--quit-after", "600",
        ], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        self.assertGreater(initial["visible_cells"], 0)
        self.assertTrue(any(actor["name"] == "emu" and actor["model"] == "Placeholder" for actor in initial["actors"]))
        equine = next(actor for actor in initial["actors"] if actor["name"] == "quagga")
        self.assertEqual(equine["model"], "Equine")
        self.assertRegex(equine["appearance_seed"], r"^p_[0-9a-f]{64}$")
        self.assertIn(":Equine:", equine["appearance_key"])
        self.assertTrue(any(item["name"] == "unfamiliar relic" and item["model"] == "Placeholder"
                            for item in initial["ground_items"]))
        native = self.native_keys(window)
        try:
            native("g", True)
            picked = self.captured(window, lambda frame: "KeyG" in frame["keys"] and any(
                item["name"] == "unfamiliar relic" for item in frame["inventory"]))
        finally:
            native("g", False)
        self.assertTrue(any(item["name"] == "unfamiliar relic" and item["model"] == "Placeholder"
                            for item in picked["inventory"]))
        self.captured(window, lambda frame: "KeyG" not in frame["keys"])
        _, observed = self.client(token=SPECTATOR_TOKEN, observe=True)
        source = next(actor for actor in observed["state"]["observation"]["visible_actors"] if actor["name"] == "quagga")
        self.assertEqual(equine["appearance_seed"], source["appearance_seed"], "the rendered rig must use backend cosmetic identity")
        self.assertTrue(any(item["name"] == "unfamiliar relic" for item in observed["state"]["observation"]["inventory"]))
        try:
            native("Escape", True)
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)
        server.stop(save=False)
        self.server(scenario=package)
        _, restored = self.client(token=SPECTATOR_TOKEN, observe=True)
        source = next(actor for actor in restored["state"]["observation"]["visible_actors"] if actor["name"] == "quagga")
        self.assertEqual(equine["appearance_seed"], source["appearance_seed"])
        self.assertTrue(any(item["name"] == "unfamiliar relic" for item in restored["state"]["observation"]["inventory"]),
                        "the native client's clean exit must persist its action without a helper save")

    def test_native_keys_read_identify_and_zap_magic_items(self):
        """The pack's number keys reach reading, identification and a
        directional zap, all answered by a real server."""
        self.server(scenario="magic-items")
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "captures", "--capture-every", "0.4",
            "--quit-after", "600",
        ], executable=executable, extra_env={"TOR_3D_PROFILE_BUILD": "1"})
        frame = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        native = self.native_keys(window)

        def tap(name, done):
            return self.tap(window, native, name, done)

        def action(frame, label):
            position = next(index for index, text in enumerate(frame["panel_actions"]) if text.endswith(label))
            self.assertLess(position, 10, "the action must have a number key")
            return str((position + 1) % 10)

        # All supplies share a single tile. Only the last pickup frees it.
        def terrain_updates():
            log = window.stdout_path.read_text(encoding="utf-8")
            return [(int(b), int(c)) for b, c in re.findall(r"3d_cave_update blockers=(\d+) chunks=(\d+)", log)]

        self.assertGreater(len(frame["ground_items"]), 1)
        foot = frame["foot_cell"]
        for _ in range(len(frame["ground_items"])):
            held = len(frame["inventory"])
            previous = len(terrain_updates())
            frame = tap("g", lambda frame, held=held: len(frame["inventory"]) > held)
            self.assertEqual(frame["foot_cell"], foot)
            updates = terrain_updates()[previous:]
            self.assertTrue(updates, "each pickup updates the view")
            if frame["ground_items"]:
                self.assertEqual(set(updates), {(1, 0)}, "reuse terrain under the remaining supplies")
            else:
                self.assertTrue(any(b == 0 and c > 0 for b, c in updates), "last pickup unpins the floor")
        self.assertFalse(frame["ground_items"], "every supply is picked up with G")
        frame = tap("i", lambda frame: frame["panel_open"] and any(text.endswith(": Read") for text in frame["panel_actions"]))
        frame = tap(action(frame, ": Read"), lambda frame: any(
            text.endswith(": Identify") for text in frame["panel_actions"]))
        self.assertTrue(frame["panel_open"], "the identification choice opens the pack")
        frame = tap(action(frame, ": Identify"), lambda frame: any(
            "embers" in item["name"] for item in frame["inventory"]))
        frame = tap(action(frame, "embers: Zap"), lambda frame: frame["aiming"] is not None)
        self.assertFalse(frame["panel_open"], "aiming hands the direction to the map")
        # D opens the inventory. Right is the camera-relative movement key.
        resolved = tap("Right", lambda frame: frame["aiming"] is None)
        self.assertFalse(resolved["panel_open"])
        self.assertEqual(resolved["foot_cell"], foot, "choosing a direction must not walk")
        _, observed = self.client(token=SPECTATOR_TOKEN, observe=True)
        view = observed["state"]["observation"]
        wands = [row for row in view["inventory"] if row["class"] == "wand"]
        self.assertTrue(all(row["identified"] for row in wands))
        _, owner = self.client(observe=True)
        charges = sorted(row["charges"] for row in owner["state"]["observation"]["interactions"]["inventory"]
                         if row["charges"] is not None)
        self.assertEqual(charges, [2], "the zap spent one charge of the identified wand east")
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    def test_map_destination_selection_is_local_and_enter_travels_to_the_exact_cell(self):
        self.server()
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", ["--connect", self.address, "--capture", self.directory / "map-route", "--capture-every", "0.4", "--quit-after", "600"], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and frame["can_act"] and not frame["busy"])
        native = self.native_keys(window)
        def route(frame):
            return (frame.get("map_journal") or {}).get("route") or {}
        opened = self.tap(window, native, "m", lambda frame: str(frame["screen"]).startswith("Places") and route(frame).get("options"))
        self.assertIsNone(route(opened)["selected"])
        feet = route(opened)["feet"]
        options = route(opened)["options"]
        adjacent = {row["key"] for row in options if row["label"] == "Known floor" and max(abs(row["position"][axis] - feet[axis]) for axis in (0, 1)) == 1}
        self.assertTrue(adjacent, "positive fixture must contain an adjacent disclosed floor")
        frame = opened
        for _ in range(len(options)):
            previous = route(frame)["selected"]
            frame = self.tap(window, native, "Down", lambda current, previous=previous: route(current)["selected"] != previous)
            if route(frame)["selected"] in adjacent:
                break
        target = route(frame)["selected"]
        self.assertIn(target, adjacent)
        self.assertTrue(route(frame)["can_travel"])
        self.assertEqual(frame["revision"], initial["revision"], "selection must not advance the world")
        self.assertEqual(frame["world_feet"], initial["world_feet"])
        row = next(row for row in options if row["key"] == target)
        from render_pixels import decode_png
        width, height, channels, rows = decode_png(Path(frame["png"]).read_bytes())
        left, top, right, bottom = frame["map_journal"]["picture_bounds"]
        x = round((left + row["point"][0] * (right - left)) * width)
        y = round((top + row["point"][1] * (bottom - top)) * height)
        gold = 0
        for py in range(max(0, y - 12), min(height, y + 13)):
            for px in range(max(0, x - 12), min(width, x + 13)):
                red, green, blue = rows[py][px * channels:px * channels + 3]
                gold += red > 235 and green > 180 and 80 < blue < 160
        self.assertGreater(gold, 10, "the selected destination must have a real visible marker")
        arrived = self.tap(window, native, "Return", lambda current: current["screen"] is None and current["foot_cell"] == target and current["can_act"])
        self.assertGreater(arrived["revision"], initial["revision"])
        self.assertFalse(arrived["map_journal"]["visible"])
        self.assertNotEqual(arrived["world_feet"], initial["world_feet"])
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    def test_travel_walks_its_cells_without_stopping_at_each_one(self):
        # The server runs a journey without pacing; the compositor must play its
        # steps back to back. A step disclosed while the previous one is still
        # walking queues behind it rather than replacing it mid-cell.
        self.assert_travel_walks_without_stopping(scenario=None, name="travel-walk")

    def test_menagerie_travel_walks_the_player_and_mobs_without_stopping(self):
        # Many peaceful mobs wander while the player travels: every body's
        # chained steps must play back to back, not pause at each cell.
        walk = self.assert_travel_walks_without_stopping(scenario="peaceful-menagerie", name="menagerie-walk", seed=7)
        self.assertEqual(walk["own_walk"]["legs"], 12)
        self.assertGreater(walk["mob_walks"]["legs"], 0, "positive fixture: mobs walk while the player travels")
        self.assertEqual(walk["mob_walks"]["stops"], 0, "mobs' chained steps must walk without stopping at each cell")

    def test_menagerie_travel_animates_only_the_steps_before_a_blocker(self):
        # Same hall and destination. Here a wandering jabberwock blocks the
        # third step, so the game should return control two cells north.
        walk = self.assert_travel_walks_without_stopping(
            scenario="peaceful-menagerie", name="menagerie-blocked", seed=42, stop_at=[0, -2, 0])
        self.assertEqual(walk["own_walk"]["legs"], 2)
        self.assertGreater(walk["mob_walks"]["legs"], 0)
        self.assertEqual(walk["mob_walks"]["stops"], 0)

    def assert_travel_walks_without_stopping(self, scenario, name, *, seed=42, stop_at=None):
        self.server(scenario=scenario, seed=seed)
        # Listen to this game's own stream. A second headless client would
        # ask for a full set of observations and map pages while we time it.
        reports, moves, errors = [], [], []

        def observe(message):
            if message["type"] == "error":
                errors.append(message)
            if message["type"] != "update":
                return
            update = message["update"]
            body = update["body"]
            if body["type"] == "travel" and body["status"]["phase"] != "active":
                reports.append(body["status"])
            if body["type"] == "outcome":
                event = body.get("event") or {}
                action = (event.get("content") or {}).get("event") or {}
                if event.get("actor") == update["actor"] and action.get("type") == "moved":
                    moves.append(event["id"])

        address = self.address
        if scenario == "peaceful-menagerie":
            relay = StreamRelay(address, on_server_message=observe)
            self.addCleanup(relay.close)
            address = relay.address
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", ["--connect", address, "--capture", self.directory / name,
                                              "--capture-every", "0.4", "--quit-after", "600"], executable=executable)
        self.captured(window, lambda frame: frame["has_control"] and frame["can_act"] and not frame["busy"])
        native = self.native_keys(window)
        def route(frame):
            return (frame.get("map_journal") or {}).get("route") or {}
        opened = self.tap(window, native, "m", lambda frame: str(frame["screen"]).startswith("Places") and route(frame).get("options"))
        feet = route(opened)["feet"]
        options = route(opened)["options"]
        def distance(row):
            return max(abs(row["position"][axis] - feet[axis]) for axis in (0, 1))
        far = {row["key"]: distance(row) for row in options
               if row["label"] == "Known floor" and row["position"][2] == feet[2] and distance(row) >= 3}
        self.assertTrue(far, "positive fixture must contain a disclosed floor at least three cells away")
        frame = opened
        for _ in range(len(options)):
            previous = route(frame)["selected"]
            frame = self.tap(window, native, "Down", lambda current, previous=previous: route(current)["selected"] != previous)
            if route(frame)["selected"] in far:
                break
        target = route(frame)["selected"]
        self.assertIn(target, far)
        self.assertTrue(route(frame)["can_travel"])
        expected = target
        if scenario == "peaceful-menagerie":
            self.assertEqual(next(row["position"] for row in options if row["key"] == target), [-3, -12, 0])
        if stop_at is not None:
            expected = next(row["key"] for row in options if row["position"] == stop_at)
            self.assertNotEqual(expected, target)
        arrived = self.tap(window, native, "Return", lambda current: current["screen"] is None
                           and current["foot_cell"] == expected and current["can_act"])
        # Playback may trail the server's arrival by its buffer: count the legs
        # once the walk has played out.
        settled = self.captured(window, lambda current: current["png"] != arrived["png"] and not current["busy"]
                                and current["own_walk"] is not None and not current["own_walk"]["walking"])
        settled = self.captured(window, lambda current: current["png"] != settled["png"] and not current["busy"])
        walk = settled["own_walk"]
        if stop_at is None:
            self.assertGreaterEqual(walk["legs"], far[target], "every travelled cell must be walked as a timed leg")
        if scenario == "peaceful-menagerie":
            self.assertFalse(errors)
            self.assertEqual(len(reports), 1)
            report = reports[0]
            self.assertEqual(report["destination"], target)
            self.assertEqual(report["phase"], "arrived" if stop_at is None else "blocked")
            self.assertEqual(len(moves), len(set(moves)))
            self.assertEqual(len(moves), int(report["completed_steps"]))
            self.assertEqual(walk["legs"], len(moves))
            self.assertEqual(settled["foot_cell"], expected)
        self.assertEqual(walk["stops"], 0, "a journey's chained steps must walk without stopping at each cell"
                         f" (own {walk}, mobs {settled.get('mob_walks')})")
        result = settled
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)
        return result

    def test_map_journal_shares_the_disclosed_map_and_preserves_note_typing(self):
        self.server()
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", ["--connect", self.address, "--capture", self.directory / "map-journal", "--capture-every", "0.4", "--quit-after", "600"], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        native = self.native_keys(window)
        opened = self.tap(window, native, "m", lambda frame: (frame["screen"] or "").startswith("Places") and (frame.get("map_journal") or {}).get("visible"))
        left, top, right, bottom = opened["map_journal"]["picture_bounds"]
        self.assertGreater(right - left, 0.25)
        self.assertGreater(bottom - top, 0.3)
        from render_pixels import decode_png
        width, height, channels, rows = decode_png(Path(opened["png"]).read_bytes())
        colored = 0
        for y in range(int(top * height), int(bottom * height), 2):
            for x in range(int(left * width), int(right * width), 2):
                rgb = rows[y][x * channels:x * channels + 3]
                if max(rgb) > 50 and max(rgb) - min(rgb) > 15:
                    colored += 1
        self.assertGreater(colored, 100, "the enlarged map must contain actual disclosed terrain")
        history = self.tap(window, native, "F2", lambda frame: frame["screen"] == "History")
        self.assertTrue(history["map_journal"]["visible"])
        note = self.tap(window, native, "F4", lambda frame: (frame["screen"] or "").startswith("Note"))
        self.assertTrue(note["map_journal"]["visible"])
        typed = self.tap(window, native, "m", lambda frame: frame["typed"] == "m")
        self.assertTrue(typed["screen"].startswith("Note"), "M belongs to the note draft")
        self.assertEqual(typed["revision"], initial["revision"])
        self.assertEqual(typed["world_feet"], initial["world_feet"])
        self.tap(window, native, "Escape", lambda frame: frame["screen"] is None and not frame["map_journal"]["visible"])
        self.tap(window, native, "m", lambda frame: (frame["screen"] or "").startswith("Places"))
        self.tap(window, native, "m", lambda frame: frame["screen"] is None)
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    def test_character_screen_shares_the_live_portrait_and_keeps_command_keys(self):
        self.server(scenario=self.fallback_package())
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", ["--connect", self.address, "--capture", self.directory / "character", "--capture-every", "0.4", "--quit-after", "600"], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        native = self.native_keys(window)
        self.tap(window, native, "F10", lambda frame: frame["screen"] == "Advancement" and not frame["busy"])
        portrait = self.captured(window, lambda frame: (frame.get("portrait") or {}).get("active") and not frame["portrait"]["pending"] and frame["portrait"]["mesh_parts"] > 0)
        self.assert_live_portrait(portrait, initial)
        pane = portrait["advancement"]["pane_bounds"]
        self.assertAlmostEqual(pane[2] - pane[0], 0.54, delta=0.01)
        self.assertLessEqual(portrait["portrait"]["bounds"][2], pane[0], "the live portrait and character controls must not overlap")
        turn = portrait["portrait"]["turn"]
        rotated = self.tap(window, native, "Home", lambda frame: frame["portrait"]["turn"] < turn - 0.1)
        self.assertEqual(rotated["revision"], portrait["revision"])
        self.assertEqual(rotated["world_feet"], portrait["world_feet"])
        self.tap(window, native, "End", lambda frame: abs(frame["portrait"]["turn"] - turn) < 0.01)
        typed = self.tap(window, native, "bracketleft", lambda frame: frame["typed"] == "[")
        self.assertAlmostEqual(typed["portrait"]["turn"], turn)
        held = self.tap(window, native, "Home", lambda frame: frame["typed"] == "[")
        self.assertEqual(held["typed"], "[")
        self.assertAlmostEqual(held["portrait"]["turn"], turn, msg="a command draft keeps navigation keys")
        self.assertEqual(held["revision"], initial["revision"])
        self.assertEqual(held["world_feet"], initial["world_feet"])
        self.tap(window, native, "Escape", lambda frame: frame["screen"] is None and not frame["portrait"]["active"])
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    def test_native_advancement_screen_reads_the_owners_pages(self):
        """F10 opens the owner's advancement pages from the real server, and a
        typed command fetches another; Esc closes it without quitting."""
        self.server(scenario="advancement-owner")
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "captures", "--capture-every", "0.4",
            "--quit-after", "600",
        ], executable=executable)
        self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        native = self.native_keys(window)

        def tap(name, done):
            return self.tap(window, native, name, done)

        def lines(frame):
            return chr(10).join((frame["advancement"] or {}).get("lines", []))

        feet = self.captured(window)["world_feet"]
        frame = tap("F10", lambda frame: "Overview" in lines(frame))
        self.assertNotIn("Open overview to fetch", lines(frame))
        frame = tap("Tab", lambda frame: "Point balances" in lines(frame))
        self.assertEqual(frame["world_feet"], feet, "character navigation is free browsing")
        frame = tap("Tab", lambda frame: "SkillRank catalog" in lines(frame))
        self.assertEqual(frame["world_feet"], feet)
        for letter in "ledger":
            frame = tap(letter, lambda frame, letter=letter: frame["advancement"]["typed"].endswith(letter))
        self.assertEqual(frame["advancement"]["typed"], "ledger")
        frame = tap("Return", lambda frame: "Purchase ledger" in lines(frame) and frame["advancement"]["typed"] == "")
        self.assertEqual(frame["world_feet"], feet, "typing a, d, e and the like never moves the character")
        frame = tap("Escape", lambda frame: frame["advancement"] is None)
        self.assertIsNone(window.child.poll(), "Esc closes the screen, not the game")
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    def test_graphical_advancement_selects_a_pool_previews_and_explicitly_confirms(self):
        """Ordinary keyboard selection previews a disclosed purchase; F7 alone commits it."""
        self.server(scenario="advancement-owner")
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "captures", "--capture-every", "0.4",
        ], executable=executable)
        self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        native = self.native_keys(window)

        def tap(name, done):
            return self.tap(window, native, name, done)

        def lines(frame):
            return chr(10).join((frame.get("advancement") or {}).get("lines", []))

        def choices(frame):
            return (frame.get("advancement") or {}).get("choices") or {}

        def type_line(line, done):
            prefix = ""
            for letter in line:
                prefix += letter
                tap(letter, lambda frame, prefix=prefix: frame["typed"] == prefix)
            return tap("Return", done)

        def select(frame, predicate):
            rows = choices(frame).get("rows", [])
            index = next((index for index, row in enumerate(rows) if predicate(row)), None)
            self.assertIsNotNone(index, f"expected disclosed choice among {rows}")
            for _ in range(len(rows) + 1):
                previous = choices(frame).get("selected")
                if previous == index:
                    return frame
                frame = tap("Down", lambda current, previous=previous: choices(current).get("selected") != previous)
            self.fail("keyboard selection must reach the disclosed row")

        frame = tap("F10", lambda frame: "Overview" in lines(frame))
        feet, revision = frame["world_feet"], int(frame["revision"])
        frame = tap("Tab", lambda frame: "Point balances" in lines(frame))
        self.assertTrue(choices(frame).get("rows"), "Point balances must present graphical funding choices")
        frame = select(frame, lambda row: row.get("pool") == "practice" and row.get("owner") == 0 and row.get("kind") == "SkillRank")
        frame = tap("Return", lambda frame: choices(frame).get("funding") == {"pool": "practice", "owner": 0} and "SkillRank catalog" in lines(frame))
        frame = type_line("supplies", lambda frame: "Ration:" in lines(frame) and frame["typed"] == "")
        self.assertTrue(choices(frame).get("supplies"), "typed supply chooser must replace the retained catalog display")
        self.assertFalse(choices(frame).get("rows"), "supply pages must not contain hidden catalog shortcuts")
        self.assertFalse(frame["panel_open"], "typing supplies stays in the character screen")
        frame = type_line("skills", lambda frame: "SkillRank catalog" in lines(frame) and frame["typed"] == "" and choices(frame).get("rows"))
        self.assertEqual(choices(frame).get("funding"), {"pool": "practice", "owner": 0})
        frame = select(frame, lambda row: row.get("selection") == {"kind": "skill_rank", "skill": "perception"})
        frame = tap("Return", lambda frame: choices(frame).get("can_confirm") and (choices(frame).get("proposal") or {}).get("kind") == "purchase")
        self.assertTrue(choices(frame).get("structured_preview"), "the default preview must show result cards")
        confirmation = choices(frame).get("confirm_button")
        self.assertIsNotNone(confirmation, "the preview must present a confirmation control")
        self.assertIn("Purchase HD 1 / pool practice / skill perception", confirmation["label"])
        bounds, clip = confirmation["bounds"], confirmation["clip"]
        self.assertGreater(bounds[2] - bounds[0], 100)
        self.assertGreater(bounds[3] - bounds[1], 20)
        for axis in (0, 1):
            self.assertGreaterEqual(bounds[axis] + 1, clip[axis], "confirmation starts inside the presented clip")
            self.assertLessEqual(bounds[axis + 2], clip[axis + 2] + 1, "confirmation stays fully visible outside the scrolling body")
        self.assertEqual(int(frame["revision"]), revision, "preview is free and leaves the build unchanged")
        self.assertEqual(frame["world_feet"], feet)
        frame = type_line("ledger", lambda frame: "Purchase ledger" in lines(frame) and frame["typed"] == "")
        self.assertNotIn("skill perception", lines(frame), "preview must not appear in the committed ledger")
        self.assertTrue(choices(frame).get("can_confirm"), "browsing keeps the exact retained preview")
        self.assertFalse(choices(frame).get("structured_preview"), "browsing must keep the requested ledger visible")
        self.assertIn("Purchase HD 1 / pool practice / skill perception", choices(frame)["confirm_button"]["label"], "confirmation must keep naming its exact proposal while browsing")
        frame = tap("F7", lambda frame: not frame["busy"] and int(frame["revision"]) > revision)
        self.assertEqual(frame["world_feet"], feet)
        self.assertFalse(choices(frame).get("can_confirm"), "changed state invalidates the confirmation")
        type_line("overview", lambda frame: "Overview" in lines(frame) and frame["typed"] == "")
        frame = type_line("ledger", lambda frame: "Purchase ledger" in lines(frame) and frame["typed"] == "")
        self.assertEqual(lines(frame).count("skill perception"), 1, "the exact purchase commits once")
        tap("Escape", lambda frame: frame["advancement"] is None)
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    def test_native_screenshot_command_attaches_game_pixels_to_the_shown_private_snapshot(self):
        from test_capture_process import CaptureEvidence, png_rgb
        self.server()
        owner, _ = self.client()
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--observe", "--capture", self.directory / "captures", "--capture-every", "0.4",
            "--quit-after", "600",
        ], executable=executable)
        self.captured(window, lambda frame: not frame["has_control"] and not frame["busy"])
        spectator, _ = self.client(token=SPECTATOR_TOKEN, observe=True)
        native = self.native_keys(window)
        before = self.captured(window, lambda frame: not frame["has_control"] and not frame["busy"])
        captured = self.tap(window, native, "F12", lambda frame: "Screenshot attached privately" in (frame["status"] or ""))
        entries = CaptureEvidence.annotations(self, owner)
        screenshots = [row for row in entries if row["content"]["text"] == "Screenshot"]
        self.assertEqual(len(screenshots), 1, "one explicit keypress creates exactly one attachment")
        entry = screenshots[0]
        self.assertEqual(entry["content"]["anchor"], {"type": "state", "snapshot": before["shown_snapshot"]})
        payload = CaptureEvidence.attachment(self, owner, entry)
        metadata, = entry["content"]["attachments"]
        self.assertEqual(metadata["media_type"], "png")
        width, height, pixels = png_rgb(payload)
        reference_width, reference_height, _ = png_rgb(Path(captured["png"]).read_bytes())
        self.assertEqual((width, height), (reference_width, reference_height), "capture is the game render target, not a desktop reconstruction")
        self.assertGreater(len(set(zip(pixels[::3], pixels[1::3], pixels[2::3]))), 20, "actual scene/UI pixels must not be a blank placeholder")
        self.assertEqual(captured["world_feet"], before["world_feet"], "capturing never moves the character")
        self.assertFalse(any(row["id"] == entry["id"] for row in CaptureEvidence.annotations(self, spectator)), "private screenshot is not spectator history")
        self.assertFalse(any(row["content"]["text"].startswith("PLAY TEST REPORT") for row in entries), "screenshot command is separate from reports")
        window.stop()

    def test_native_screens_rename_a_place_save_a_note_and_read_both_in_history(self):
        """Rename a place on the map and write a note. Read both back in
        history and open the charts without moving the character."""
        self.server()
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "captures", "--capture-every", "0.4",
            "--quit-after", "600",
        ], executable=executable)
        self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        native = self.native_keys(window)

        def tap(name, done):
            return self.tap(window, native, name, done)

        def text(frame):
            return chr(10).join(frame["screen_text"] or [])

        def type_line(line):
            for letter in line:
                frame = tap(letter, lambda frame, letter=letter: (frame["typed"] or "").endswith(letter))
            return frame

        feet = self.captured(window)["world_feet"]
        frame = tap("m", lambda frame: (frame["screen"] or "").startswith("Places"))
        self.assertIn("1 ", text(frame), "the starting place is known")
        frame = tap("1", lambda frame: "New name for" in text(frame))
        type_line("den")
        frame = tap("Return", lambda frame: "den (your name for it)" in text(frame))
        frame = tap("Escape", lambda frame: frame["screen"] is None)

        frame = tap("F5", lambda frame: (frame["screen"] or "").startswith("Note"))
        self.assertIn("Audience: only you", text(frame))
        type_line("ok")
        frame = tap("Tab", lambda frame: "Audience: everyone" in text(frame))
        frame = tap("Return", lambda frame: frame["screen"] is None)

        def toggle_history(done):
            native("Control_L", True)
            try:
                frame = tap("p", done)
            finally:
                native("Control_L", False)
            self.captured(window, lambda f: "ControlLeft" not in f["keys"])
            return frame

        frame = toggle_history(lambda frame: frame["screen"] == "History" and "Note: ok" in text(frame))
        self.assertIn("Place named den.", text(frame))
        toggle_history(lambda frame: frame["screen"] is None)

        frame = tap("F11", lambda frame: frame["screen"] == "Charts" and "Waiting for the charts." not in text(frame))
        frame = tap("F11", lambda frame: frame["screen"] is None)
        self.assertEqual(frame["world_feet"], feet, "typing on the screens never moves the character")
        native("Escape", True)
        try:
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    def test_fresh_window_hydrates_occluded_terrain_after_save_reload(self):
        server = self.server()
        player, _ = self.client()
        seen = self.play(player, [{"move": "east"}] * 3)
        observed = seen["state"]["observation"]
        tablet = next(i for i in observed["ground_items"] if i["item"]["name"] == "stone tablet")
        cell = next(c for c in observed["visible_cells"] if c["position"] == tablet["position"])
        closed = self.act(player, {"type": "set_door", "door": door(seen)["id"], "open": False})
        self.assertIsNone(closed["error"])
        hidden = self.act(player, {"type": "move", "direction": "west"})
        self.assertIsNone(hidden["error"])
        self.assertNotIn(cell["key"], {c["key"] for c in hidden["state"]["observation"]["visible_cells"]})
        self.flush_save()
        player.stop()
        server.stop(save=False)
        self.server()
        map_seen = threading.Event()
        def notice_map(message):
            if message.get("type") == "map_page":
                map_seen.set()
        # Observe the actual hydration reply without holding it behind GPU
        # startup: the shared protocol correctly expires map queries after
        # ten seconds, independently of how fast a native frame renders.
        relay = StreamRelay(self.address, on_server_message=notice_map)
        self.addCleanup(relay.close)
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", relay.address, "--observe", "--capture", self.directory / "map-captures", "--capture-every", "0.4",
            "--quit-after", "120",
        ], executable=executable)
        frame = self.captured(window, lambda f: any(c["key"] == cell["key"] for c in f["remembered_terrain"]))
        self.assertTrue(map_seen.wait(5), "the server must send an actual hydration reply")
        restored = next(c for c in frame["remembered_terrain"] if c["key"] == cell["key"])
        self.assertFalse(restored["lit"], "remembered terrain must not claim current illumination")
        self.assertNotIn(cell["key"], frame["visible_keys"], "map hydration must not manufacture current sight")
        self.assertFalse(any(i["name"] == "stone tablet" for i in frame["ground_items"]),
                         "remembered items must not become live pickable entities")
        native = self.native_keys(window)
        try:
            native("Escape", True)
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    def native_mouse(self, client):
        handle = self._native_window(client)
        if os.name == "nt":
            import ctypes
            import time
            from ctypes import wintypes
            user32 = ctypes.WinDLL("user32", use_last_error=True)
            user32.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
            user32.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
            user32.SetForegroundWindow.argtypes = [wintypes.HWND]
            user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int,
                                          ctypes.c_int, ctypes.c_int, wintypes.UINT]
            user32.WindowFromPoint.argtypes = [wintypes.POINT]
            user32.WindowFromPoint.restype = wintypes.HWND
            original = wintypes.POINT()
            self.assertTrue(user32.GetCursorPos(ctypes.byref(original)))
            self.addCleanup(lambda: user32.SetCursorPos(original.x, original.y))
            self.addCleanup(lambda: user32.mouse_event(0x0004, 0, 0, 0, 0))
            self.assertTrue(user32.SetWindowPos(handle, wintypes.HWND(-1), 0, 0, 0, 0, 0x0041))

            def mouse(point, down=None):
                self.assertTrue(all(0 < component < 1 for component in point))
                rect = wintypes.RECT()
                self.assertTrue(user32.GetClientRect(handle, ctypes.byref(rect)))
                screen = wintypes.POINT(round(point[0] * rect.right), round(point[1] * rect.bottom))
                self.assertTrue(user32.ClientToScreen(handle, ctypes.byref(screen)))
                self.assertTrue(user32.SetCursorPos(screen.x, screen.y),
                                f"SetCursorPos denied: {ctypes.get_last_error()}")
                actual = wintypes.POINT()
                self.assertTrue(user32.GetCursorPos(ctypes.byref(actual)))
                self.assertEqual((actual.x, actual.y), (screen.x, screen.y))
                for _ in range(20):
                    user32.SetForegroundWindow(handle)
                    if user32.WindowFromPoint(actual) == handle:
                        break
                    time.sleep(0.05)
                self.assertEqual(user32.WindowFromPoint(actual), handle, "mouse must hit this client's own window")
                if down is not None:
                    user32.mouse_event(0x0002 if down else 0x0004, 0, 0, 0, 0)
        else:
            self.addCleanup(lambda: subprocess.run(["xdotool", "mouseup", "1"], check=True, timeout=10))

            def mouse(point, down=None):
                self.assertTrue(all(0 < component < 1 for component in point))
                geometry = subprocess.check_output(["xdotool", "getwindowgeometry", "--shell", handle],
                                                   text=True, timeout=10)
                dimensions = dict(line.split("=", 1) for line in geometry.splitlines())
                screen = (int(dimensions["X"]) + round(point[0] * int(dimensions["WIDTH"])),
                          int(dimensions["Y"]) + round(point[1] * int(dimensions["HEIGHT"])))
                subprocess.run(["xdotool", "windowfocus", "--sync", handle], check=True, timeout=10)
                # Relative --sync compares against screen coordinates and can
                # wait forever on a stationary press/release. An absolute warp
                # followed by a same-connection query verifies actual input.
                readback = subprocess.check_output([
                    "xdotool", "mousemove", str(screen[0]), str(screen[1]), "getmouselocation", "--shell",
                ], text=True, timeout=10)
                actual = dict(line.split("=", 1) for line in readback.splitlines())
                self.assertEqual((int(actual["X"]), int(actual["Y"])), screen)
                self.assertEqual(int(actual["WINDOW"]), int(handle), "mouse must hit this client's own window")
                if down is not None:
                    subprocess.run(["xdotool", "mousedown" if down else "mouseup", "1"], check=True, timeout=10)

        return mouse

    def test_middle_drag_accumulates_small_native_movements(self):
        self.server(scenario=ROOT / "scenarios/two-room")
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "orbit", "--capture-every", "0.2",
        ], executable=executable)
        self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        mouse = self.native_mouse(window)
        mouse((0.5, 0.4))
        self.captured(window)
        if os.name == "nt":
            import ctypes
            send = ctypes.WinDLL("user32", use_last_error=True).mouse_event

            def middle(down):
                send(0x0020 if down else 0x0040, 0, 0, 0, 0)

            def move():
                send(0x0001, 5, 0, 0, 0)
        else:
            def middle(down):
                subprocess.run(["xdotool", "mousedown" if down else "mouseup", "2"], check=True, timeout=10)

            def move():
                subprocess.run(["xdotool", "mousemove_relative", "5", "0"], check=True, timeout=10)

        try:
            middle(True)
            start = self.captured(window, lambda f: "Middle" in f["mouse"])
            # Each motion is smaller than one compass step. Wait for a
            # separate presented frame so they cannot arrive as one batch.
            for _ in range(4):
                move()
                self.captured(window)
        finally:
            middle(False)
        end = self.captured(window, lambda f: "Middle" not in f["mouse"])
        self.assertEqual(end["camera_facing"], start["camera_facing"] + 1)
        self.assertEqual(end["revision"], start["revision"])
        self.escape_window(window, self.native_keys(window))

    def test_mouse_picks_the_presented_item_and_inventory_keys_do_not_exit_early(self):
        self.server(scenario=self.fallback_package())
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        # This route verifies Escape-driven exit. Per-step capture/input/exit
        # waits bound failure; an independent auto-close timer can interrupt
        # the route (or falsely satisfy its final exit assertion).
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "mouse-captures", "--capture-every", "0.4",
        ], executable=executable)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        item = next(item for item in initial["ground_items"] if item["name"] == "unfamiliar relic")
        mouse = self.native_mouse(window)
        mouse(item["screen"])
        hovered = self.captured(window, lambda frame: frame["hover"]["title"] == "Unfamiliar relic")
        self.assertEqual(hovered["hover"]["cell"], item["position"])
        try:
            mouse(item["screen"], True)
            picked = self.captured(window, lambda frame: "Left" in frame["mouse"] and any(
                item["name"] == "unfamiliar relic" for item in frame["inventory"]))
        finally:
            mouse(item["screen"], False)
        self.assertFalse(any(item["name"] == "unfamiliar relic" for item in picked["ground_items"]))
        native = self.native_keys(window)
        try:
            native("i", True)
            self.captured(window, lambda frame: frame["panel_open"])
        finally:
            native("i", False)
        self.captured(window, lambda frame: "KeyI" not in frame["keys"])
        try:
            native("Escape", True)
            self.captured(window, lambda frame: not frame["panel_open"] and "Escape" in frame["keys"])
        finally:
            native("Escape", False)
        self.assertIsNone(window.child.poll(), "first Escape closes the pack")
        self.captured(window, lambda frame: "Escape" not in frame["keys"])
        try:
            native("Escape", True)
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    def validate_package(self, package):
        log = self.directory / (package.name + "-validation.log")
        with log.open("w", encoding="utf-8") as output:
            result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                    stdout=output, stderr=subprocess.STDOUT, timeout=90)
        self.assertEqual(result.returncode, 0, log.read_text(encoding="utf-8")[-2500:])

    def launch_connected(self, captures, *, address=None):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        # Native routes below finish with escape_window and retain their
        # bounded per-step waits; their lifetime belongs to the test driver.
        return self.launch("tor-client-3d", [
            "--connect", address or self.address, "--capture", self.directory / captures,
            "--capture-every", "0.1",
        ], executable=executable)

    def escape_window(self, window, native):
        try:
            native("Escape", True)
            self.assertEqual(window.child.wait(timeout=30), 0)
        finally:
            if window.child.poll() is None:
                native("Escape", False)

    def test_ci_loads_and_accepts_native_input(self):
        server = self.server(scenario=ROOT / 'scenarios/two-room')
        # This fixture is disposable. Stop it before the harness's save cleanup,
        # which would require a third executable for persistence verification.
        self.addCleanup(server.stop, save=False)
        window = self.launch_connected('ci-smoke-captures')
        self.captured(window, lambda frame: frame['has_control'] and frame['foot_cell'])
        native = self.native_keys(window)
        try:
            native('h', True)
            self.captured(window, lambda frame: 'KeyH' in frame['keys'])
        finally:
            native('h', False)
        self.escape_window(window, native)

    def launch_observing(self, captures, *, distance=None, frame_stats=False):
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        return self.launch("tor-client-3d", [
            "--connect", self.address, "--actor", "1", "--observe", "--capture", self.directory / captures,
            "--capture-every", "0.5" if frame_stats else "0.15",
            *(["--frame-stats", "300"] if frame_stats else []),
            *(["--distance", str(distance)] if distance is not None else []),
        ], executable=executable, token=SPECTATOR_TOKEN, extra_env={"TOR_3D_DEBUG": "1"})

    def test_hidden_living_rig_stops_posing_then_resumes_on_reentry(self):
        package = self.directory / "parked"
        shutil.copytree(ROOT / "scenarios/tests/sight-3d", package, ignore=shutil.ignore_patterns(".compiled"))
        path = package / "regions/1.toml"
        region = tomllib.loads(path.read_text(encoding="utf-8"))
        region["actors"][0]["at"] = [7, 1, 1]
        region["doors"][0]["open"] = True
        region["lit"] = True
        path.write_text(toml_source(region), encoding="utf-8", newline="\n")
        self.validate_package(package)
        self.server(scenario=package, seed=7)
        window = self.launch_observing("parked-frames", frame_stats=True)

        def check(parked):
            frame = self.captured(window, lambda f: (
                not f["pending_models"] and f["doors"] and f["doors"][0]["open"] == (parked == 0)
            ))
            self.assertEqual(len(frame["actors"]), 2)
            self.assertEqual(sum(a["target"] is None for a in frame["actors"]), parked)
            self.assertEqual(frame["failed_models"], 0)
            self.assertEqual(frame["parked_rigs"], parked)
            self.assertEqual(frame["posed_rigs"], 2 - parked)

        check(0)
        # Keep the same observation stream while the tall door hides the actor.
        player, seen = self.client(actor=1)
        other, _ = self.client(actor=2)
        for opened in (False, True):
            waiting = self.command(other, {"type": "act", "action": {"type": "wait"}})
            self.assertIsNone(waiting["error"])
            seen = self.act(player, {"type": "set_door", "door": door(seen)["id"], "open": opened})
            self.assertIsNone(seen["error"])
            check(int(not opened))

    def walk_understone(self, player, steps):
        for direction in steps:
            result = self.act(player, {"type": "move", "direction": direction})
            self.assertFalse(result.get("error"), result.get("error"))

    def understone_frames(self, player, window):
        for name, surface, steps in [
            ("limestone", "stone.limestone", ()),
            ("basalt", "stone.basalt", ("east",) * 6),
            ("ancient-blocks", "stone.ashlar", ("east", "east", "down", "east", "east", "east")),
        ]:
            self.walk_understone(player, steps)
            ready = self.request(player, {"type": "observe"})
            self.assertTrue(ready["has_control"])
            view = ready["state"]["observation"]
            foot = next(cell for cell in view["visible_cells"] if cell["position"] == view["position"])
            self.assertEqual(view["cell_styles"][foot["style"]]["surface"], surface)
            self.assertTrue(any(cell.get("visible_faces") for cell in view["visible_cells"]))

            def settled(frame):
                return (not frame["has_control"] and frame["foot_cell"] == foot["key"]
                        and frame["tick"] == str(view["tick"]) and frame["lit_cells"] > 0
                        and frame["pending_models"] == frame["failed_models"] == 0
                        and not (frame["own_walk"] or {}).get("walking"))

            shot = self.captured(window, settled)
            self.assertGreater(shot["scene_luminance"], 0, name)
            if name == "limestone":
                self.assertTrue(any(door["open"] for door in shot["doors"]))
            if name == "basalt":
                stair = next(cell for cell in view["visible_cells"] if cell["stairs_down"])
                self.assertIn(stair["key"], shot["visible_keys"])
            yield name, surface, view, shot

    def test_understone_passage_renders_three_disclosed_biomes(self):
        from render_pixels import decode_png

        self.server(scenario="understone-passage", seed=7)
        player, _ = self.client(actor=1)
        self.walk_understone(player, ("east",) * 4)
        window = self.launch_observing("understone")
        for name, surface, view, shot in self.understone_frames(player, window):
            feet = view["position"]
            cells = {tuple(c["position"][a] - feet[a] for a in "xyz"): c for c in view["visible_cells"]}
            if name == "basalt":
                # The stair two east must not project the cistern's west wall
                # onto this row of Cinder Tube floor or the adjacent control row.
                self.assertTrue(cells[2, 0, 0]["stairs_down"])
                for x in (0, 1):
                    for y in range(-2, 4):
                        support = cells[x, y, -1]
                        self.assertTrue(support["wall"] and support.get("visible_faces", 0) & 32)
                        self.assertEqual(view["cell_styles"][support["style"]]["surface"], surface, (x, y, -1))
            if name == "ancient-blocks":
                for y in (-1, 1):
                    headroom = cells[0, y, 1]
                    self.assertFalse(headroom["wall"], (0, y, 1))
                    self.assertEqual(view["cell_styles"][headroom["style"]]["surface"], surface)
            # Sample the playfield on both sides of the centered actor, excluding HUD margins.
            width, height, channels, rows = decode_png(Path(shot["png"]).read_bytes())
            colors = {bytes(rows[y][x * channels:x * channels + 3])
                      for y in range(height // 2, height * 2 // 3, 5)
                      for x in range(width // 3, width * 2 // 3, 5)
                      if abs(x - width // 2) > width // 20}
            self.assertGreater(len(colors), 1, f"{name} terrain readback is flat")

    def oblique_pillar_fixture(self, source):
        package = self.directory / "oblique-pillar"
        shutil.copytree(source, package, ignore=shutil.ignore_patterns(".compiled"))
        path = package / "regions/1.toml"
        region = tomllib.loads(path.read_text(encoding="utf-8"))
        region.update(size=[10, 8, 3], lit=True, gravity=[0, 0, -1],
                      anchors={"start": [1, 5, 0]}, places=[],
                      walls=[[5, 3, 0], [5, 3, 1]],
                      actors=[{"id": 2, "at": [5, 2, 0], "turn_ticks": 100}],
                      items=[{"id": 1, "at": [1, 2, 0], "archetype": "token"}],
                      doors=[{"id": 1, "at": [8, 3, 0], "height": 2, "open": True}])
        path.write_text(toml_source(region), encoding="utf-8", newline="\n")
        self.validate_package(package)
        return package

    def oblique_pillar_frames(self, window, wizard):
        # The player sees the other actor diagonally past the wall. At the
        # initial heading, the camera-to-actor ray crosses the two-block pillar.
        def target(frame):
            return next((actor for actor in frame["actors"] if not actor["is_self"]), None)

        def at_target(frame):
            actor = target(frame)
            return (not frame["has_control"] and actor and actor["model_ready"]
                    and frame["ground_items"] and frame["ground_items"][0]["screen"])

        witness = self.captured(window, at_target)
        start = target(witness)["world"]
        native = self.native_keys(window)

        def stationary(frame):
            return not frame["busy"] and frame["ground_items"] and frame["ground_items"][0]["screen"]

        def settled(predicate):
            frame = self.captured(window, predicate)
            for _ in range(30):
                previous = frame["ground_items"][0]["screen"]
                frame = self.captured(window, predicate)
                if math.dist(previous, frame["ground_items"][0]["screen"]) < 0.0002:
                    return frame
            self.fail("The camera kept moving against the stationary floor token.")

        for heading in ("north", "south"):
            present = settled(at_target)
            point = target(present)["screen"]
            self.wizard_command(wizard, "teleport 2 1 0 0 0")
            absent = settled(lambda f: stationary(f) and (not target(f)
                             or math.dist(target(f)["world"], start) > 3))
            yield heading, present, absent, point
            if heading == "north":
                self.wizard_command(wizard, "teleport 2 1 5 2 0")
                self.captured(window, lambda f: at_target(f) and math.dist(target(f)["world"], start) < 0.01)
                for _ in range(4):
                    self.tap(window, native, "e", stationary)

    def test_oblique_pillar_keeps_disclosed_actor_visible_from_both_camera_sides(self):
        from render_pixels import decode_png, front_rim_gaps

        package = self.oblique_pillar_fixture(ROOT / "scenarios/tests/sight-3d")
        self.server(scenario=package, wizard=True, seed=7)
        wizard = self.wizard()
        window = self.launch_observing("oblique-pillar-frames", distance=14)
        for heading, present, absent, point in self.oblique_pillar_frames(window, wizard):
            # Removing just the actor from a stationary shot must change pixels
            # around its projected torso even on the far side of the pillar.
            width, height, channels, before = decode_png(Path(present["png"]).read_bytes())
            if heading == "north":
                covered, gaps = front_rim_gaps(width, height, channels, before)
                with self.subTest(heading=heading, feature="foreground rock"):
                    self.assertGreaterEqual(covered, 16, "the registered scanlines must cross the foreground rock")
                    self.assertLessEqual(gaps, 1, "a background-colored band split the near wall into strips")
            _, _, _, after = decode_png(Path(absent["png"]).read_bytes())
            cx, cy = round(point[0] * width), round(point[1] * height)
            radius = max(3, round(height * 0.009))
            self.assertTrue(radius <= cx < width - radius and radius <= cy < height - radius)
            changed = sum(max(abs(a - b) for a, b in zip(before[y][x:x + 3], after[y][x:x + 3])) > 24
                          for y in range(cy - radius, cy + radius + 1)
                          for x in range((cx - radius) * channels, (cx + radius + 1) * channels, channels))
            area = (2 * radius + 1) ** 2
            with self.subTest(heading=heading, feature="actor visibility"):
                self.assertGreater(changed, area // 4, "the camera hid the disclosed actor's torso")

    def test_observer_keeps_up_with_external_steps_and_narrates_each_once(self):
        self.server(scenario="travel")
        window = self.launch_observing("observer")
        initial = self.captured(window, lambda frame: frame["foot_cell"] and not frame["has_control"])
        driver, _ = self.client()
        for _ in range(7):
            result = self.act(driver, {"type": "move", "direction": "east"})
            self.assertFalse(result.get("error"), result.get("error"))
        start = initial["world_feet"][0]
        arrived = self.captured(window, lambda frame: frame["world_feet"][0] == start + 7)
        actor = next(actor for actor in arrived["actors"] if actor["is_self"])
        self.assertLessEqual(abs(actor["world"][0] - (start + 7)), 1.0,
                             "the rendered observer must be within its current step")
        self.assertEqual(window.stdout_path.read_text(encoding="utf-8").splitlines().count("log: You move east."), 7)

    def test_dark_awareness_floor_remains_visible_behind_a_pillar(self):
        from render_pixels import decode_png

        package = self.directory / "dark-floor"
        shutil.copytree(ROOT / "scenarios/tests/lighting", package, ignore=shutil.ignore_patterns(".compiled"))
        with (package / "scenario.toml").open("a", encoding="utf-8", newline="\n") as manifest:
            manifest.write('\n[zones.dark_floor]\nbiome = "cave.limestone"\n')
        region = package / "regions/1.toml"
        region.write_text('zone = "dark_floor"\n' + region.read_text(encoding="utf-8"), encoding="utf-8", newline="\n")
        self.validate_package(package)
        self.server(scenario=package, wizard=True, seed=7)
        player, _ = self.client(actor=1)
        wizard = self.wizard()
        # Excavating above the support authors a face override. Body awareness
        # must still disclose only the unlit geometry at and below the target.
        for state in ("closed", "open"):
            self.wizard_command(wizard, f"wall 1 3 2 0 {state}")

        samples = {}
        for closed in (False, True):
            if closed:
                for height in range(2):
                    self.wizard_command(wizard, f"wall 1 3 3 {height} closed")
            view = self.request(player, {"type": "observe"})["state"]["observation"]
            feet = view["position"]
            cells = {tuple(c["position"][a] - feet[a] for a in "xyz"): c for c in view["visible_cells"]}
            floor, support, pillar = (cells[at] for at in ((1, -1, 0), (1, -1, -1), (1, 0, 0)))
            self.assertFalse(floor["wall"])
            self.assertTrue(support["wall"])
            self.assertEqual(pillar["wall"], closed)
            for cell in (floor, support, pillar):
                self.assertFalse(cell["lit"] or cell.get("visible_faces") or cell.get("face_overrides"))
            self.assertFalse(any(item["position"] == floor["position"] for item in view["ground_items"]))
            visible = {c["key"] for c in cells.values()}

            def matches(frame):
                return not frame["has_control"] and set(frame["visible_keys"]) == visible and not frame["pending_models"]

            # Each new observer starts after the world edit, at the same feet.
            window = self.launch_observing("floor-closed" if closed else "floor-open", distance=14)
            self.captured(window, matches)
            for sign in (1, -1):
                if sign == -1:
                    native = self.native_keys(window)
                    for _ in range(4):
                        self.tap(window, native, "e", matches)
                for _ in range(10):  # 0.15 s per readback for the half-turn to settle
                    self.frame(window, lambda f: f.get("type") == "3d_frame" and matches(f), seconds=90)
                shot = self.captured(window, matches)
                width, height, channels, rows = decode_png(Path(shot["png"]).read_bytes())
                # Project the empty floor one east and one north, using the normal
                # gameplay FOV (45°), pitch (0.95 rad) and focus height (0.65).
                focal = height / (2 * math.tan(math.pi / 8))
                depth = 14 + 0.65 * math.sin(0.95) + sign * math.cos(0.95)
                rise = -0.65 * math.cos(0.95) + sign * math.sin(0.95)
                cx, cy = round(width / 2 + sign * focal / depth), round(height / 2 - rise * focal / depth)
                radius = max(3, round(height * 0.009))
                samples[sign, closed] = [rows[y][x * channels:x * channels + 3]
                                         for y in range(cy - radius, cy + radius + 1)
                                         for x in range(cx - radius, cx + radius + 1)]
                if not closed:
                    background = max(rows[round(height * 0.91)][cx * channels:cx * channels + 3])
                    floor_pixels = sorted(max(rgb) for rgb in samples[sign, closed])
                    self.assertGreater(floor_pixels[len(floor_pixels) // 2], background + 24)
            window.stop(save=False)

        def floor_change(sign):
            delta = sorted(max(abs(a - b) for a, b in zip(floor, walled))
                           for floor, walled in zip(samples[sign, False], samples[sign, True]))
            return delta[3 * len(delta) // 4]

        self.assertLessEqual(floor_change(1), max(16, 2 * floor_change(-1)),
                             "the intervening wall hid the dark floor relative to the unobstructed side")

    def test_delayed_queued_pickup_clears_the_wait_on_success(self):
        self.server(scenario="two-room", seed=17)
        receipts = []

        def observe(message):
            if message["type"] == "ack" and message["receipt"]["type"] == "admitted":
                receipts.append(message["receipt"]["phase"])

        relay = StreamRelay(self.address, on_server_message=observe)
        self.addCleanup(relay.close)
        window = self.launch_connected("late-pickup", address=relay.address)
        initial = self.captured(window, lambda f: f["has_control"] and f["can_act"] and not f["busy"])
        self.assertFalse(initial["inventory"])
        native = self.native_keys(window)
        # The server processes the pickup. Hold its real reply through the
        # request timeout and let go of the key before releasing that reply.
        relay.gate.clear()
        try:
            try:
                native("g", True)
                self.captured(window, lambda f: "KeyG" in f["keys"] and f["busy"])
            finally:
                native("g", False)
            self.assertTrue(relay.held.wait(15), "no reply to the pickup")
            waiting = self.captured(window, lambda f: "KeyG" not in f["keys"] and
                                    (f["status"] or not f["busy"]))
            self.assertTrue(waiting["busy"])
            self.assertFalse(waiting["inventory"])
        finally:
            relay.gate.set()
        picked = self.captured(window, lambda f: f["inventory"] and not f["busy"])
        self.assertEqual(receipts, ["queued"])
        self.assertEqual(len(picked["inventory"]), 1)
        self.assertIn("token", picked["inventory"][0]["name"].lower())
        self.assertEqual(picked["status"], "", "the original request has now succeeded")
        self.assertIn("waiting", waiting["status"].lower())
        self.escape_window(window, native)

    def test_native_movement_doors_and_fetch_preserve_disclosed_cells(self):
        package = self.directory / "native-traversal"
        shutil.copytree(ROOT / "scenarios/two-room", package)
        path = package / "regions/1.toml"
        region = tomllib.loads(path.read_text(encoding="utf-8"))
        region["anchors"]["start"] = [4, 1, 0]
        region["items"][0]["at"] = [4, 2, 0]
        region["lit"] = True
        path.write_text(toml_source(region), encoding="utf-8", newline="\n")
        self.validate_package(package)
        self.server(scenario=package)
        window = self.launch_connected("traversal-captures")
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"] and frame["can_act"])
        self.assertTrue(initial["foot_cell"])
        initial_body = next(actor["world"] for actor in initial["actors"] if actor["is_self"])
        door_id = next(door["id"] for door in initial["doors"] if door["open"] and door["reachable"])
        previous_revision = int(initial["revision"])
        native = self.native_keys(window)
        for open_state, key_name, key_code in ((False, "c", "KeyC"), (True, "o", "KeyO")):
            try:
                native(key_name, True)
                changed = self.captured(window, lambda frame: key_code in frame["keys"] and any(
                    door["id"] == door_id and door["open"] == open_state for door in frame["doors"]))
            finally:
                native(key_name, False)
            self.assertGreater(int(changed["revision"]), previous_revision)
            previous_revision = int(changed["revision"])
            self.captured(window, lambda frame: key_code not in frame["keys"] and
                          not frame["busy"] and frame["can_act"])
        def displaced(frame):
            return frame["foot_cell"] != initial["foot_cell"] and any(
                actor["is_self"] and max(abs(a-b) for a,b in zip(actor["world"], initial_body)) > 0.01
                for actor in frame["actors"])
        try:
            native("h", True)
            # Held movement repeats. On a slow renderer every captured frame
            # can already contain the next request; idle belongs after release.
            self.captured(window, lambda frame: "KeyH" in frame["keys"] and displaced(frame))
        finally:
            native("h", False)
        moved = self.captured(window, lambda frame: "KeyH" not in frame["keys"] and
                              not frame["busy"] and frame["can_act"] and displaced(frame))
        self.assertNotEqual(moved["world_feet"], initial["world_feet"], "presented scene must move too")
        previous = None
        for _ in range(12):
            settled = self.captured(window, lambda frame: "KeyH" not in frame["keys"] and not frame["busy"])
            item = next(item for item in settled["ground_items"] if item["cell_key"] != settled["foot_cell"]
                        and "token" in item["name"])
            if previous is not None and max(abs(a-b) for a,b in zip(previous, item["screen"])) < 0.0005:
                break
            previous = item["screen"]
        else:
            self.fail("camera did not settle for a native item pick")
        destination = item["cell_key"]
        self.assertTrue(destination)
        mouse = self.native_mouse(window)
        mouse(item["screen"])
        self.captured(window, lambda frame: frame["hover"]["title"] == item["name"].capitalize())
        try:
            mouse(item["screen"], True)
            fetched = self.captured(window, lambda frame: any(held["name"] == item["name"] for held in frame["inventory"]))
        finally:
            mouse(item["screen"], False)
        self.assertEqual(fetched["foot_cell"], destination, "fetch must reach the actual disclosed item cell")
        self.assertNotEqual(fetched["foot_cell"], moved["foot_cell"])
        self.escape_window(window, native)

    def test_native_click_attacks_the_selected_actor_and_plays_its_motion(self):
        package = creature_package(self, "native-attack", hostile=True, abilities=())
        path = package / "scenario.toml"
        manifest = tomllib.loads(path.read_text(encoding="utf-8"))
        manifest["characters"][0]["turn_ticks"] = 100
        manifest["characters"][0]["asset"] = "creature.humanoid.human.common"
        manifest["factions"] = {"neutral": ["foe"], "foe": ["neutral"]}
        manifest["creatures"]["species"]["human"]["behavior"] = {
            "disposition": "passive", "idle": "wait", "memory_ticks": 1000}
        manifest["ai_profiles"]["practice"] = {"care": False, "equipment": False, "loot": False, "flee_percent": 0}
        for theme in manifest["themes"]:
            manifest.setdefault("assets", {}).setdefault(theme, []).append("creature.humanoid.human.common")
        manifest.setdefault("modules", []).append("native-actors.toml")
        path.write_text(toml_source(manifest), encoding="utf-8", newline="\n")
        (package / "native-actors.toml").write_text(
            'namespace = "native"\n[actors."native.practice"]\nasset = "creature.humanoid.human.common"\n',
            encoding="utf-8", newline="\n")
        path = package / "regions/1.toml"
        region = tomllib.loads(path.read_text(encoding="utf-8"))
        region["actors"][0]["archetype"] = "native.practice"
        region["lit"] = True
        path.write_text(toml_source(region), encoding="utf-8", newline="\n")
        self.validate_package(package)
        self.server(scenario=package)
        trace = AbilityTrace()
        relay = StreamRelay(self.address, on_server_message=trace.observe)
        self.addCleanup(relay.close)
        window = self.launch_connected("attack-captures", address=relay.address)
        initial = self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        caster = next(actor for actor in initial["actors"] if actor["is_self"])["target"]
        target = next(actor for actor in initial["actors"] if actor["name"] == "practice target")
        self.assertTrue(target["hostile"])
        self.assertIsNotNone(target["screen"])
        native = self.native_keys(window)
        mouse = self.native_mouse(window)
        mouse(target["screen"])
        self.captured(window, lambda frame: frame["hover"]["title"] == "Practice target")
        def motion(frame):
            return any(actor["is_self"] and actor["motion"] == "Strike" for actor in frame["actors"])
        try:
            mouse(target["screen"], True)
            clicked = self.captured(window, lambda frame: "Left" in frame["mouse"] and not frame["busy"])
        finally:
            mouse(target["screen"], False)
        saw_motion = motion(clicked)
        for _ in range(8):
            if trace.attacks(caster, target["target"]):
                break
            try:
                native("space", True)
                advanced = self.captured(window, lambda frame: "Space" in frame["keys"] and not frame["busy"])
                saw_motion |= motion(advanced)
            finally:
                native("space", False)
            released = self.captured(window, lambda frame: "Space" not in frame["keys"])
            saw_motion |= motion(released)
        self.assertTrue(trace.attacks(caster, target["target"]), "the real server must execute the selected-target basic attack")
        if not saw_motion:
            self.captured(window, motion)
        self.escape_window(window, native)

    def test_transport_failure_is_reported_and_quit_returns_failure(self):
        server = self.server(scenario=CLIENT / "scenarios/menagerie")
        executable = Path(os.environ.get("TOR_3D_TEST_BINARY", CLIENT / "target/debug" / ("tor-client-3d" + self.suffix)))
        window = self.launch("tor-client-3d", [
            "--connect", self.address, "--capture", self.directory / "failure-captures", "--capture-every", "0.4",
            "--quit-after", "120",
        ], executable=executable)
        self.captured(window, lambda frame: frame["has_control"] and not frame["busy"])
        server.stop(save=False)
        failed = self.frame(window, lambda frame: frame.get("type") == "3d_frame" and frame["fatal"], seconds=30)
        self.assertTrue(failed["gpu_readback"], "the connection error must reach the presented UI")
        native = self.native_keys(window)
        try:
            native("Escape", True)
            self.assertEqual(window.child.wait(timeout=40), 1, "save failure must return the application error code, not a driver crash")
        finally:
            if window.child.poll() is None:
                native("Escape", False)


if __name__ == "__main__":
    unittest.main()
