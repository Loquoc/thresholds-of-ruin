"""Real image-target rendering without a native display or OS input.

Requires a built 3D client and a working wgpu adapter (software is sufficient).
Unlike native acceptance tests, this class must not request a display. Failure
artifacts use the shared process harness; this owner never builds binaries.
"""
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

CLIENT = Path(__file__).resolve().parents[1]
ROOT = CLIENT.parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from process_harness import ProcessTestCase  # noqa: E402
from render_pixels import decode_png  # noqa: E402


def scene():
    """One actual showcase actor, held at the same tick for both captures."""
    return {
        "version": 1, "hz": 20, "viewport": [641, 479],
        "actors": [{"id": "duelist", "model": "RedMage", "seed": 7,
                    "body": {"woman": True, "hair": 2, "build": 1, "skin": 2},
                    "outfit": "sylvan-duelist", "equipment": [],
                    "position": [0, -0.5, 0], "yaw": 0}],
        "cameras": [{"id": "front", "position": [0, 1, 3.3],
                     "target": [0, 0.22, 0], "fov_degrees": 48}],
        "events": [],
        "captures": [{"tick": 0, "name": name, "camera": "front"}
                     for name in ("first", "repeat")],
    }


class Offscreen3DProcesses(ProcessTestCase):
    @classmethod
    def setUpClass(cls):
        # Do not invoke ProcessTestCase's unrelated core-workspace build.
        profile = os.environ.get("TOR_TEST_PROFILE", "debug")
        if profile not in ("debug", "release"):
            raise ValueError("TOR_TEST_PROFILE must be debug or release")
        suffix = ".exe" if sys.platform == "win32" else ""
        cls.executable = Path(os.environ.get(
            "TOR_3D_TEST_BINARY", CLIENT / "target" / profile / ("tor-client-3d" + suffix)))
        if not cls.executable.is_file():
            raise FileNotFoundError(f"Build the 3D client or set TOR_3D_TEST_BINARY: {cls.executable}")

    def source(self, value=None, name="scene"):
        path = self.directory / f"{name}.json"
        path.write_text(json.dumps(scene() if value is None else value), encoding="utf-8")
        return path

    def invoke(self, label, arguments, timeout=30):
        environment = {key: value for key, value in os.environ.items()
                       if key not in ("DISPLAY", "WAYLAND_DISPLAY", "TOR_SPECTATOR_TOKEN", "TOR_WIZARD_TOKEN")}
        command = [str(self.executable), *map(str, arguments)]
        metadata = {"command": command, "profile": os.environ.get("TOR_TEST_PROFILE", "debug"),
                    "cwd": str(ROOT), "timeout_seconds": timeout,
                    "display_environment": {key: environment.get(key)
                                            for key in ("DISPLAY", "WAYLAND_DISPLAY")}}
        receipt = self.directory / f"{label}.process.json"
        receipt.write_text(json.dumps(metadata, indent=2), encoding="utf-8")
        log_path = self.directory / f"{label}.log"
        # subprocess.run kills and waits on timeout before harness cleanup can
        # preserve the evidence directory. Adapter startup is bounded as well.
        with log_path.open("wb") as log:
            try:
                result = subprocess.run(command, cwd=ROOT, env=environment,
                                        stdout=log, stderr=subprocess.STDOUT,
                                        timeout=timeout, check=False)
                metadata["returncode"] = result.returncode
            except subprocess.TimeoutExpired:
                metadata["timed_out"] = True
                raise
            finally:
                receipt.write_text(json.dumps(metadata, indent=2), encoding="utf-8")
        return result.returncode, log_path.read_text(encoding="utf-8", errors="replace")

    def test_quaggas_share_meshes_but_keep_independent_motion_and_coats(self):
        value = scene()
        value["actors"] = [
            {"id": name, "model": "Quagga", "seed": 14,
             "body": {"build": i, "pattern": i, "shade": 2},
             "outfit": "native", "equipment": [],
             "position": [i * 1.4 - 0.7, -0.5, 0], "yaw": 0}
            for i, name in enumerate(("walker", "idle"))
        ]
        value["events"] = [{"tick": 1, "actor": "walker",
                            "operation": {"type": "velocity", "value": [0, 0, 1]}}]
        value["captures"] = [{"tick": 6, "name": "herd", "camera": "front"}]
        output = self.directory / "herd"
        with patch.dict(os.environ, TOR_3D_PROFILE_BUILD="1"):
            code, log = self.invoke("herd", ["--scene-script", self.source(value),
                                              "--offscreen", "--capture", output], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        actors = {a["id"]: a for a in manifest["captures"][0]["actors"]}
        self.assertGreater(actors["walker"]["position"][2], 0.1)
        self.assertAlmostEqual(actors["idle"]["position"][2], 0)
        self.assertNotEqual(actors["walker"]["resolved_key"], actors["idle"]["resolved_key"])
        parts = [line.rsplit("/", 1)[-1].rstrip('"') for line in log.splitlines()
                 if line.startswith('3d_model_build_begin key="creature/')]
        self.assertEqual(parts.count("body"), 2, parts)
        for part in ("neck", "head", "tail", "hoof"):
            self.assertEqual(parts.count(part), 1, parts)

    def test_odd_sized_image_and_repeated_capture_without_display(self):
        source = self.source()
        output = self.directory / "rendered"
        code, log = self.invoke("render", ["--scene-script", source, "--offscreen", "--capture", output],
                                timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["status"], "complete")
        self.assertEqual(manifest["capture_mode"], "offscreen")
        shots = manifest["captures"]
        self.assertEqual([(shot["name"], shot["tick"], shot["clock_ns"]) for shot in shots],
                         [("first", 0, "0"), ("repeat", 0, "0")])
        camera = shots[0]["camera"]
        requested_camera = scene()["cameras"][0]
        self.assertEqual(camera["id"], requested_camera["id"])
        self.assertEqual(camera["fov_degrees"], requested_camera["fov_degrees"])
        for field in ("position", "target"):
            for actual, requested in zip(camera[field], requested_camera[field], strict=True):
                self.assertAlmostEqual(actual, requested, places=6)
        self.assertEqual(shots[0]["camera"], shots[1]["camera"])
        self.assertEqual(shots[0]["actors"], shots[1]["actors"], "readback must not advance the held scene")
        actor = shots[0]["actors"][0]
        requested_actor = scene()["actors"][0]
        for field, expected in requested_actor.items():
            if field == "body":
                for feature, value in expected.items():
                    self.assertEqual(actor["composition"]["body"][feature], value)
            else:
                self.assertEqual(actor["composition"][field], expected)
        self.assertGreater(actor["root_children"], 0)
        self.assertTrue(actor["joints"], "capture must contain the actual procedural rig")
        for shot in shots:
            self.assertTrue(shot["renderer"]["name"], "record the adapter that rendered the image")
            width, height, channels, rows = decode_png((output / f'{shot["name"]}.png').read_bytes())
            self.assertEqual((width, height), (641, 479), "odd-width readback must strip row alignment")
            pixels = [tuple(rows[y][x * channels:x * channels + 3])
                      for y in range(height // 5, height * 4 // 5, 2)
                      for x in range(width // 3, width * 2 // 3, 2)]
            self.assertGreater(len(set(pixels)), 64, "the character region must not be a cleared target")
            colored = sum(max(rgb) > 55 and max(rgb) - min(rgb) > 10 for rgb in pixels)
            self.assertGreater(colored, 100, "the real dressed actor must be visible")
        self.assertEqual(sorted(path.name for path in output.glob("*.png")), ["first.png", "repeat.png"])
        # Exact pixels are intentionally not compared across frames/adapters;
        # deterministic state and decoded nonblank images are separate contracts.

    def test_surface_detail_follows_translated_actor(self):
        spec = scene()
        spec["viewport"] = [640, 640]
        model = dict(spec["actors"][0], model="Human", outfit="native")
        spec["actors"], spec["cameras"] = [], []
        # Translate perpendicular to the key light to avoid mutual shadows.
        for name, x, z in (("front", 0, 0), ("moved", 3.4375, -2.578125)):
            spec["actors"].append(dict(model, id=name, position=[x, -0.5, z]))
            spec["cameras"].append(dict(id=name, position=[x, 0.3, z + 1.4],
                                        target=[x, 0.3, z], fov_degrees=30))
        spec["captures"].append(dict(name="moved", tick=0, camera="moved"))
        output = self.directory / "translated"
        code, log = self.invoke("translate", ["--scene-script", self.source(spec),
                                             "--offscreen", "--capture", output], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        shots = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        self.assertEqual([s["clock_ns"] for s in shots], ["0"] * 3)

        def pixels(name):
            _, _, stride, rows = decode_png((output / f"{name}.png").read_bytes())
            return [tuple(row[x * stride:x * stride + 3])
                    for row in rows[160:480] for x in range(230, 410)]

        first, repeat, moved = map(pixels, ("first", "repeat", "moved"))
        self.assertGreater(len(set(first)), 256)

        def drift(frame):
            return sum(any(abs(a - b) >= 3 for a, b in zip(p, q))
                       for p, q in zip(first, frame)) / len(first)

        self.assertLess(drift(moved), drift(repeat) + 0.05)

    def test_forge_deck_tread_survives_basalt_encroachment(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec["viewport"] = [480, 320]
        frames = []
        for study in ("surface_11", "forge_basalt_gradient"):
            spec["biome_mix_study"] = study
            out = self.directory / study
            code, log = self.invoke(study, ["--scene-script", self.source(spec, study),
                                    "--offscreen", "--capture", out], timeout=240)
            self.assertEqual(code, 0, log[-4000:])
            frames.append(decode_png((out / "mine-geode.png").read_bytes()))

        # Beyond the middle of the room, compare local highlights and shadows to
        # the same tread on an uncovered iron plate under identical lighting.
        def profile(frame, x, y):
            _, _, channels, rows = frame
            def light(col, row):
                r, g, b = rows[row][col * channels:col * channels + 3]
                return (r + 2 * g + b) / 4
            center = light(x, y)
            return [light(x + dx, y + dy) - center for dx, dy in ((-2, 0), (2, 0), (0, -2), (0, 2))]

        tread = matched = 0
        for y in range(193, 278, 2):
            for x in range(224, 277, 2):
                ref = profile(frames[0], x, y)
                if max(ref) - min(ref) < 11:
                    continue
                tread += 1
                actual = profile(frames[1], x, y)
                error = sum((a - b) ** 2 for a, b in zip(ref, actual))
                matched += error < 0.32 * sum(a * a for a in ref)
        self.assertGreater(tread, 200)
        self.assertGreater(matched, tread * 0.08, "iron tread vanishes at the basalt front")

    def test_obsidian_floor_has_a_lit_curved_flake_edge(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[480, 320], biome_mix_study="surface_17")
        out = self.directory / "glass-floor"
        code, log = self.invoke("glass-floor", ["--scene-script", self.source(spec, "glass-floor"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((out / "mine-geode.png").read_bytes())
        # The curved lip immediately beyond the actor catches light, with darker
        # glass on both sides. A single tile seam cannot cover this much area.
        highlights = 0
        for row in rows[178:211]:
            for x in range(138, 168):
                values = []
                for col in (x - 3, x, x + 3):
                    r, g, b = row[col * channels:col * channels + 3]
                    values.append(r + 2 * g + b)
                highlights += values[1] - max(values[0], values[2]) > 24
        self.assertGreater(highlights, 84, "glass flake lip disappears at play distance")

    def test_sand_feathers_across_exposed_ashlar(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[480, 320], biome_mix_study="ancient_sand_ruined")
        spec["captures"][0]["name"] = "drift"
        output = self.directory / "ashlar-drift"
        code, log = self.invoke("ashlar-drift", ["--scene-script", self.source(spec, "drift"),
                                "--offscreen", "--capture", output], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((output / "drift.png").read_bytes())
        # Across the open middle of the room, broken ripple lips and exposed paving
        # give short, distinct edges against the broad stretches of sand.
        edges = 0
        for row in rows[178:221]:
            for x in range(170, 270):
                start = channels * x
                r, g, b = row[start:start + 3]
                rr, gg, bb = row[start + channels:start + channels + 3]
                edges += abs(299 * (r-rr) + 587 * (g-gg) + 114 * (b-bb)) >= 10000
        self.assertGreater(edges, 105, "windrows fade into smooth sand at play distance")

    def test_megalith_contacts_retain_stone_and_separate_toward_the_deposit(self):
        spec = json.loads((CLIENT / "review-scripts/mine-geode.json").read_text(encoding="utf-8"))
        spec["viewport"] = [480, 320]
        samples = []
        for deposit in ("glacier", "dirt", "roots"):
            study = "megalith_" + deposit
            spec["biome_mix_study"] = study
            spec["captures"][0]["name"] = study
            target = self.directory / (study + "-render")
            code, log = self.invoke(study, ["--scene-script", self.source(spec, study),
                                    "--offscreen", "--capture", target], timeout=240)
            self.assertEqual(code, 0, log[-4000:])
            _, _, stride, rows = decode_png((target / (study + ".png")).read_bytes())
            if deposit == "dirt":
                # At the same position across the gradient, the bank covers the
                # footing while the cooler grey crowns remain above the soil.
                def ochre(start_y):
                    values = [rows[y][stride*x] - rows[y][stride*x+2]
                              for x in range(282, 324) for y in range(start_y, start_y+8)]
                    return sum(values)/len(values)
                self.assertGreater(ochre(119) - ochre(88), 8,
                                   "clay coats the upper blocks as heavily as the footing")
            if deposit == "glacier":
                # In the host-side foreground, allow an occasional straight ice edge.
                # A comb of parallel ribbons crosses successive unrelated flagstones.
                def icy(x, y):
                    r, _, b = rows[y][stride*x:stride*x+3]
                    return b > r + 6
                ribbons = sum(all(icy(x+j, y-round(j*0.30)) and
                                  not icy(x+j, y-round(j*0.30)-4) for j in range(0, 25, 4))
                              for x in range(125, 165, 5) for y in range(184, 281))
                self.assertLessEqual(ribbons, 8, "parallel ribbons crossing exposed megalith flags")
            def patch(x0, x1):
                return [tuple(row[stride*x:stride*x+3]) for row in rows[163:208:2]
                        for x in range(x0, x1, 2)]
            samples.append((patch(80, 145), patch(300, 365)))
        for i, (host, outer) in enumerate(samples):
            for other_host, other_outer in samples[:i]:
                def difference(a, b):
                    return sum(max(abs(x-y) for x, y in zip(p,q)) for p,q in zip(a,b))/len(a)
                self.assertGreater(difference(outer, other_outer), 6)
                self.assertGreater(difference(outer, other_outer), difference(host, other_host))

    def test_mine_contacts_show_different_deposits_in_the_same_room(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec["viewport"] = [480, 320]
        samples = []
        for study in ("mine_geode", "mine_fall"):
            spec["biome_mix_study"] = study
            source = self.source(spec, study)
            output = self.directory / (study + "-render")
            code, log = self.invoke(study, ["--scene-script", source, "--offscreen", "--capture", output],
                                    timeout=240)
            self.assertEqual(code, 0, log[-4000:])
            width, height, channels, rows = decode_png((output / "mine-geode.png").read_bytes())
            self.assertEqual((width, height), (480, 320))
            if study == "mine_geode":
                # On the back wall near the geode end, the lower quartz lip
                # catches more light than the overhanging stone lets into the hollow.
                def patch(x, y):
                    total = 0
                    for row in rows[y - 1:y + 2]:
                        for col in range(x - 2, x + 3):
                            r, g, b = row[channels * col:channels * col + 3]
                            total += r + 2 * g + b
                    return total / 60

                hollow = patch(327, 122)
                lip = patch(329, 127)
                self.assertGreater(lip - hollow, 17, "quartz wall pocket lacks a shaded recess")
            if study == "mine_fall":
                # A loose slate plate has a quiet face and a sharp broken edge.
                # Measure both at gameplay distance in the open scree beyond the rails.
                def luminance(x, y):
                    r, g, b = rows[y][x * channels:x * channels + 3]
                    return (r + 2 * g + b) // 4

                # On the mine side, cool shale faces should break through the
                # warm dirt before the continuous rubble fan begins.
                exposed = 0
                for y in range(224, 282):
                    for x in range(168, 193):
                        r, _, b = rows[y][x * channels:x * channels + 3]
                        exposed += r - b < 10
                self.assertGreater(exposed, 40, "mine-side floor buries the slate faces")

                contrast = []
                fines = 0
                for y in range(height * 61 // 100, height * 72 // 100):
                    for x in range(width * 65 // 100, width * 81 // 100):
                        red, _, blue = rows[y][x * channels:x * channels + 3]
                        fines += red - blue > 10
                        center = luminance(x, y)
                        contrast.append(max(abs(center - luminance(x + 2, y)),
                                            abs(center - luminance(x, y + 2))))
                self.assertGreater(sum(delta <= 5 for delta in contrast), len(contrast) * 3 // 10,
                                   "broad slate faces should remain visible through the fine scree")
                self.assertGreater(sum(delta > 20 for delta in contrast), len(contrast) // 10,
                                   "fractured edges should stand out between the broad faces")
                # Warm gravel separates the cooler shale even within this dense deposit.
                self.assertGreater(fines, len(contrast) * 2 // 5,
                                   "loose rock should leave exposed fines between its faces")
            # Both scenes approach through the same mine. Sample the exposed deposit on the right.
            samples.append([tuple(rows[y][x * channels:x * channels + 3])
                            for y in range(height // 2, height * 3 // 4, 2)
                            for x in range(width * 3 // 5, width * 4 // 5, 2)])
        changed = sum(max(abs(a - b) for a, b in zip(left, right)) > 12
                      for left, right in zip(*samples))
        self.assertGreater(changed, len(samples[0]) // 5, "the two deposits must read differently")

    def test_sewer_runoff_passes_below_the_adjacent_paving(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 420], biome_mix_study="surface_15", cameras=[], captures=[])
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        for tick, x in enumerate((-1.15, 1.15)):
            name = f"bank-{tick}"
            spec["cameras"].append(dict(id=name, position=[x, 4.5, 0.02],
                                        target=[x, -0.5, 0.0], fov_degrees=50))
            spec["captures"].append(dict(tick=tick, name=name, camera=name))
        out = self.directory / "sewer-runoff"
        code, log = self.invoke("sewer-runoff", ["--scene-script", self.source(spec, "sewer-runoff"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        width, height, channels, left = decode_png((out / "bank-0.png").read_bytes())
        right = decode_png((out / "bank-1.png").read_bytes())[3]
        # Parallel views move features below the surface plane a shorter distance.
        flat = round(2.3 * height / (2 * math.tan(math.radians(25)) * 5.0))
        def sunken_fraction(rows):
            submerged = samples = 0
            for y in rows:
                a, b = left[y][1::channels], right[y][1::channels]
                for x in range(width // 3, width * 3 // 4, 3):
                    patch = a[x-4:x+5]
                    if max(patch) - min(patch) < 8:
                        continue
                    def error(shift):
                        return sum(abs(v-w) for v,w in zip(patch, b[x-shift-4:x-shift+5]))
                    shallow = min(error(i) for i in range(flat-3, flat+4))
                    deep = min(error(i) for i in range(flat-13, flat-5))
                    submerged += deep + 9 < shallow and deep < 0.65 * shallow
                    samples += 1
            self.assertGreater(samples, 35)
            return submerged / samples
        center = sunken_fraction(range(height//2-12, height//2+13, 2))
        bank = sunken_fraction(range(height//2+62, height//2+87, 2))
        self.assertGreater(center-bank, 0.18, f"drain bed {center:.2f}, adjacent paving {bank:.2f}")

    def test_fungal_floor_cords_split_into_fine_hyphae(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 420], biome_mix_study="surface_16")
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        spec["cameras"] = [dict(id="bed", position=[1.15, 4.5, 0.02],
                                target=[1.15, -0.5, 0.0], fov_degrees=50)]
        spec["captures"] = [dict(tick=0, name="hyphae", camera="bed")]
        out = self.directory / "fungal-cords"
        code, log = self.invoke("fungal-cords", ["--scene-script", self.source(spec, "fungal-cords"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((out / "hyphae.png").read_bytes())
        # Across the exposed fan, distinguish separate pale filaments from a
        # broad highlight on one cord and from the surrounding teal ground.
        branched = 0
        for y in range(238, 274):
            ends = []
            for x in range(375, 447):
                i = x * channels
                r, g = rows[y][i:i+2]
                if r >= 92 and r >= g - 2 and r > min(rows[y][i-3*channels], rows[y][i+3*channels]) + 9:
                    if ends and x - ends[-1] <= 3:
                        ends[-1] = x
                    else:
                        ends.append(x)
            branched += len(ends) >= 4
        self.assertGreaterEqual(branched, 6, "the colony ends in three unbranched strokes")

    def test_misty_nave_lower_courses_hold_broken_mineral_rims(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 420], biome_mix_study="surface_5")
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        spec["cameras"] = [dict(id="wall", position=[1.15, 0.56, 2.5],
                                target=[1.15, 0.56, -3.5], fov_degrees=50)]
        spec["captures"] = [dict(tick=0, name="courses", camera="wall")]
        out = self.directory / "misty-courses"
        code, log = self.invoke("misty-courses", ["--scene-script", self.source(spec, "misty-courses"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((out / "courses.png").read_bytes())

        def light(x, y):
            r, g, b = rows[y][x*channels:x*channels+3]
            return (r + 2*g + b) // 4

        # A mineral rim runs along the stone, between its dry face above
        # and darker damp bed below. Isolated bits of grit do not count.
        rims = {(x, y) for y in range(250, 283) for x in range(325, 719)
                if light(x, y) > light(x, y+3) + 20 and light(x, y) > light(x, y-3) + 5}
        continuous = sum(all(any((x+dx, y+dy) in rims for dy in (-1, 0, 1)) for dx in (-2, 2))
                         for x, y in rims)
        self.assertGreater(continuous, 85, "lower courses have no readable mineral rims")

    def test_megalith_flags_have_weathered_stone_between_joints(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 420], biome_mix_study="surface_23")
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        spec["cameras"] = [dict(id="floor", position=[1.15, 4.5, 0.02],
                                target=[1.15, -0.5, 0.0], fov_degrees=50)]
        spec["captures"] = [dict(tick=0, name="flags", camera="floor")]
        out = self.directory / "weathered-flags"
        code, log = self.invoke("weathered-flags", ["--scene-script", self.source(spec, "weathered-flags"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((out / "flags.png").read_bytes())
        # Follow the dark bed between adjoining flags through the middle of
        # each course. Raked ends should lean in both directions in this room.
        def bed_x(center, y):
            def brightness(x):
                return sum(rows[y + dy][(x + dx) * channels + 1]
                           for dy in range(-2, 3) for dx in range(-1, 2))
            return min(range(center - 18, center + 19), key=brightness)

        joints = [(244, 56), (412, 55), (511, 55), (673, 55),
                  (233, 165), (383, 162), (521, 165), (672, 165)]
        lean = [bed_x(x, y + 22) - bed_x(x, y - 22) for x, y in joints]
        self.assertGreater(max(lean), 3, f"no right-leaning flag ends: {lean}")
        self.assertLess(min(lean), -3, f"no left-leaning flag ends: {lean}")

        # Sample three intact slab faces. Leave out joints, fractures and carved cups.
        pitted = 0
        for left, top, right, bottom in [(260, 20, 393, 90), (250, 125, 355, 196), (540, 132, 650, 193)]:
            for y in range(top, bottom):
                for x in range(left, right):
                    i = x * channels
                    rim = min(rows[y][i-4*channels], rows[y][i+4*channels])
                    pitted += rim - rows[y][i] > 10
        self.assertGreater(pitted, 30, "intact slab faces have no local pits")
        self.assertLess(pitted, 2000, "weathering covers the worn slab faces")

    def test_clay_cutbank_has_exposed_root_fibres(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 420], biome_mix_study="surface_13")
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        spec["cameras"] = [dict(id="bank", position=[1.15, 0.56, 2.5],
                                target=[1.15, 0.56, -3.5], fov_degrees=50)]
        spec["captures"] = [dict(tick=0, name="clay-bank", camera="bank")]
        out = self.directory / "clay-bank"
        code, log = self.invoke("clay-bank", ["--scene-script", self.source(spec, "clay-bank"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((out / "clay-bank.png").read_bytes())
        # A narrow root catches light across its width for several rows.
        # This excludes isolated pebbles and the horizontal bands of silt.
        ridges = set()
        for y in range(145, 263):
            for x in range(323, 718):
                i = x * channels
                r, g, b = rows[y][i:i+3]
                shoulders = max(rows[y][i-3*channels], rows[y][i+3*channels])
                if r > g + 10 and g > b + 4 and r - shoulders >= 12:
                    ridges.add((x, y))
        continuous = sum(all(any((x + dx, y + dy) in ridges for dx in range(-2, 3))
                             for dy in (-3, 3)) for x, y in ridges)
        self.assertGreater(continuous, 25, "no elongated raised fibres on the clay cutbank")

    def test_soil_follows_visible_sewer_joints(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 720], biome_mix_study="sewer_earth_gradient")
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        spec["cameras"] = [dict(id="floor", position=[-0.55, 4.5, 0.02],
                                target=[-0.55, -0.5, 0.0], fov_degrees=50)]
        spec["captures"] = [dict(tick=0, name="floor", camera="floor")]
        out = self.directory / "sewer-soil"
        code, log = self.invoke("sewer-soil", ["--scene-script", self.source(spec, "sewer-soil"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((out / "floor.png").read_bytes())
        # Near-vertical camera, 5 units above the floor. The two staggered
        # courses put joints at multiples of half a 0.52-unit slab. Allow
        # six pixels for relief, perspective and the width of the mortar.
        pixels = 360 / (5 * math.tan(math.radians(25)))
        aligned = strips = 0
        for y in (*range(55, 271), *range(449, 665)):
            row = rows[y]
            warmth = [r - g for r, g in zip(row[::channels], row[1::channels])]
            for x in range(200, 515):
                # Thin brown deposits with green paving visible on both sides.
                if warmth[x] > 8 and warmth[x-7] < 0 and warmth[x+7] < 0:
                    strips += 1
                    phase = ((x + 0.5 - 480) / pixels - 0.55) / 0.26
                    aligned += abs(phase - round(phase)) * 0.26 * pixels < 6
        self.assertGreater(strips, 500, "expected visible deposits in the paving")
        self.assertGreater(aligned / strips, 0.80, "soil cuts across intact sewer slabs")

    def test_broken_boards_show_recessed_edges_over_sewer_paving(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 420], biome_mix_study="wood_sewer_gradient")
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        spec["cameras"] = [dict(id="floor", position=[-1.15, 4.5, 0.02],
                                target=[-1.15, -0.5, 0.0], fov_degrees=50)]
        spec["captures"] = [dict(tick=0, name="breaks", camera="floor")]
        out = self.directory / "broken-board-edges"
        code, log = self.invoke("broken-boards", ["--scene-script", self.source(spec, "breaks"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((out / "breaks.png").read_bytes())
        # Across a broken end, pale wood is followed by a dark cut face and
        # then the less saturated masonry underneath. Check both orientations.
        lips = 0
        for row in rows[45:375:2]:
            for x in range(260, 775):
                center = row[x * channels]
                for direction in (-1, 1):
                    i = (x - 3 * direction) * channels
                    j = (x + 4 * direction) * channels
                    wood, bed = row[i:i + 3], row[j:j + 3]
                    lips += (wood[0] > wood[1] + 24 and wood[0] > center + 55
                             and bed[0] < bed[1] + 14 and bed[0] > center + 28)
        self.assertGreater(lips, 100, "missing dark cut faces between board ends and masonry")

    def test_geode_floor_shows_crystal_faces_around_dark_hollows(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 420], biome_mix_study="mine_geode")
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        spec["cameras"] = [dict(id="floor", position=[1.15, 4.5, 0.02],
                                target=[1.15, -0.5, 0.0], fov_degrees=50)]
        spec["captures"] = [dict(tick=0, name="pockets", camera="floor")]
        spec["cameras"].append(dict(id="across", position=[1.15, 0.56, 2.5],
                                    target=[1.15, 0.56, -3.5], fov_degrees=50))
        spec["captures"].append(dict(tick=1, name="rim", camera="across"))
        out = self.directory / "floor-quartz"
        code, log = self.invoke("floor-quartz", ["--scene-script", self.source(spec, "quartz"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((out / "pockets.png").read_bytes())
        # Two differently sized floor sockets, clear of rails and loose props.
        for x0, y0, x1, y1 in [(490, 363, 545, 407), (552, 155, 605, 194)]:
            bright = dark = 0
            for row in rows[y0:y1]:
                for x in range(x0, x1):
                    r, g, b = row[x * channels:x * channels + 3]
                    bright += b > 120 and b > g + 23 and r > g + 10
                    dark += b > g + 10 and g < 85
            self.assertGreater(bright, 35, "the quartz facets disappear against the host")
            self.assertGreater(dark, 35, "the shaded cavity between the crystals is missing")

        # From just above the bed, the near prism rises in front of bare host rock.
        _, _, channels, rows = decode_png((out / "rim.png").read_bytes())
        exposed = 0
        for row in rows[363:407]:
            for x in range(248, 280):
                r, g, b = row[x * channels:x * channels + 3]
                exposed += b > r and r > g + 10 and b > g + 15
        self.assertGreater(exposed, 200, "the near rim lost its raised crystal silhouette")

    def test_mine_ore_stops_at_the_shoring_post(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 420], biome_mix_study="surface_12")
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        spec["cameras"] = [dict(id="post", position=[1.15, 0.56, 2.5],
                                target=[1.15, 0.56, -3.5], fov_degrees=50)]
        spec["captures"] = [dict(tick=0, name="shoring", camera="post")]
        out = self.directory / "mine-shoring"
        code, log = self.invoke("mine-shoring", ["--scene-script", self.source(spec, "shoring"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((out / "shoring.png").read_bytes())
        # The diagonal lode meets the right side of the upright and reappears
        # on the wall. A narrow, bright stripe belongs only on the exposed rock.
        def stripe(x, y):
            return rows[y][x * channels] - (rows[y - 6][x * channels] + rows[y + 6][x * channels]) / 2
        self.assertGreater(stripe(502, 228), 40, "the wall lost its ore vein")
        self.assertLess(stripe(470, 216), 20, "the vein continues across the wooden post")

    def test_worn_floorboards_catch_light_across_their_width(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 420], biome_mix_study="surface_2")
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        spec["cameras"] = [dict(id="floor", position=[1.15, 4.5, 0.02],
                                target=[1.15, -0.5, 0.0], fov_degrees=50)]
        spec["captures"] = [dict(tick=0, name="boards", camera="floor")]
        out = self.directory / "cupped-boards"
        code, log = self.invoke("cupped-boards", ["--scene-script", self.source(spec, "boards"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        _, _, channels, rows = decode_png((out / "boards.png").read_bytes())
        # Two interior strips on opposite shoulders of each board. Average
        # along the grain so a knot or an individual fibre cannot carry a strip.
        shaped = 0
        for top in (98, 120, 143, 165, 188, 210, 233, 255):
            for x in range(160, 700, 60):
                difference = sum(rows[top + 5][i * channels] - rows[top + 16][i * channels]
                                 for i in range(x, x + 40)) / 40
                shaped += abs(difference) > 8
        self.assertGreater(shaped, 20, "too few board faces have distinct shoulders")

    def test_rootwork_floor_and_wall_bark_stand_out_from_their_beds(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec.update(viewport=[960, 420], biome_mix_study="surface_19", cameras=[], captures=[])
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        for face in ("floor", "wall"):
            for sign in (-1, 1):
                x = 1.15 * sign
                name = f"{face}-{sign}"
                position, target = ([x, 4.5, 0.02], [x, -0.5, 0.0]) if face == "floor" else (
                    [x, 0.56, 2.5], [x, 0.56, -3.5])
                spec["cameras"].append(dict(id=name, position=position, target=target, fov_degrees=50))
                spec["captures"].append(dict(tick=len(spec["captures"]), name=name, camera=name))
        out = self.directory / "root-relief"
        code, log = self.invoke("root-relief", ["--scene-script", self.source(spec, "root-relief"),
                                "--offscreen", "--capture", out], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        for face, distance in [("floor", 5.0), ("wall", 6.0)]:
            frames = [decode_png((out / f"{face}-{sign}.png").read_bytes()) for sign in (-1, 1)]
            self.assert_raised_bark(frames, distance, face)

            # Cross-sections of two painted runners under the fixed oblique
            # studio light. Follow the curve of the floor runner and the
            # upright wall fork, away from the projecting mesh roots.
            _, _, channels, rows = frames[1]
            if face == "floor":
                samples = [(y, round(423 + (y - 315) * 0.90), 7) for y in range(312, 332)]
                minimum = 64
            else:
                samples = [(y, 651, 4) for y in range(242, 252)]
                minimum = 12
            contrast = sum(rows[y][x * channels] - rows[y][(x + dx) * channels]
                           for y, x, dx in samples) / len(samples)
            with self.subTest(painted_face=face):
                self.assertGreater(contrast, minimum, f"flat painted bark shoulder on {face}")

        # Across the thick foreground fork, a groove has bark on both shoulders.
        # Reject the silhouette against the soil by sampling only within the bark.
        _, _, channels, rows = decode_png((out / "wall--1.png").read_bytes())
        recessed = 0
        for x in range(851, 921):
            col = x * channels
            for y in range(350, 394):
                upper, center, lower = [rows[y + dy][col:col + 3] for dy in (-3, 0, 3)]
                if all(r > g + 7 and g > b + 4 for r, g, b in (upper, center, lower)):
                    recessed += min(upper[0], lower[0]) - center[0] > 9
        self.assertGreater(recessed, 78, "exposed bark lacks a shaded longitudinal groove")

    def assert_raised_bark(self, frames, distance, face):
        width, height, channels, left = frames[0]
        right = frames[1][3]
        bed = round(2.3 * height / (2 * math.tan(math.radians(25)) * distance))
        raised = 0
        for y in range(150, 272, 3):
            left_row, right_row = left[y], right[y]
            for x in range(320, 709, 3):
                i = x * channels
                r, g, b = left_row[i:i+3]
                if r <= g + 8 or g <= b + 5:
                    continue
                offsets = range(-4, 5)
                patch = [left_row[(x + dx)*channels] for dx in offsets]
                if max(patch) - min(patch) < 12:
                    continue
                def error(shift):
                    return sum(abs(v - right_row[(x+dx-shift)*channels]) for v, dx in zip(patch, offsets))
                flat = min(error(bed+d) for d in (-1, 0, 1))
                near = min(error(bed+d) for d in range(3, 11))
                raised += near + 16 < flat and near < 0.62 * flat
        self.assertGreater(raised, 28, f"{face} needs bark visibly proud of the bed")

    def test_root_runners_cross_the_paving_at_the_soil_edge(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        captures = []
        for study in ("surface_19", "rooted_stone"):
            spec["biome_mix_study"] = study
            output = self.directory / study
            code, log = self.invoke(study, ["--scene-script", self.source(spec, study),
                                           "--offscreen", "--capture", output], timeout=240)
            self.assertEqual(code, 0, log[-4000:])
            frame = output / (spec["captures"][0]["name"] + ".png")
            captures.append(decode_png(frame.read_bytes()))
        self.assert_root_runner_continues(*captures)

    def assert_root_runner_continues(self, pure, mixed):
        # The central runner forks across the pavers. Locate its lit bark in
        # the pure soil view, then check the same positions in the mixed floor.
        width, height, channels, source = pure
        self.assertEqual(mixed[:3], pure[:3])
        target = mixed[3]
        visible = total = 0
        for y in range(488 * height // 760, 536 * height // 760):
            for x in range(551 * width // 1120, 615 * width // 1120):
                i = channels * x
                r, g, b = source[y][i:i+3]
                if r > 108 and r > g + 15 and g > b + 10:
                    total += 1
                    r, g, b = target[y][i:i+3]
                    visible += r > g + 9 and g > b + 5
        self.assertGreater(total, 40, "reference must contain the visible fork")
        self.assertGreater(visible, total * 0.55, "bark should continue across the stone surface")

    def test_rough_coursed_walls_have_uneven_mortar_beds(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        for study in ("surface_5", "surface_1"):
            spec["biome_mix_study"] = study
            output = self.directory / study
            code, log = self.invoke(study, ["--scene-script", self.source(spec, study),
                                           "--offscreen", "--capture", output], timeout=240)
            self.assertEqual(code, 0, log[-4000:])
            frame = output / (spec["captures"][0]["name"] + ".png")
            self.assert_rough_mortar_beds(*decode_png(frame.read_bytes()))

    def assert_rough_mortar_beds(self, width, height, channels, rows):
        # Follow a mortar bed across the middle of the back wall. Each short
        # horizontal average suppresses vertical joints and isolated pits.
        depths = []
        for x in range(width * 40 // 100, width * 68 // 100, 9):
            def shade(y):
                return sum(rows[y][i * channels + 1] for i in range(x - 3, x + 4))
            middle = 262 * height // 760
            depths.append(min(range(middle - 6, middle + 7), key=shade))
        depths.sort()
        self.assertGreaterEqual(depths[-5] - depths[4], 4,
                                "a rough mortar bed should rise and fall across the wall")

    def test_megalith_stones_project_in_front_of_the_wall_bed(self):
        textured, nearer, _ = self.wall_parallax("surface_23")
        self.assertGreater(nearer, textured // 5, "stone shoulders should have measurable parallax")

    def test_misty_nave_masonry_has_raised_and_recessed_beds(self):
        textured, nearer, farther = self.wall_parallax("surface_5", baseline=2.6)
        self.assertGreater(nearer, textured * 0.035, "misty nave courses need projecting shoulders")
        self.assertGreater(farther, textured * 0.035, "misty nave courses need recessed faces")

    def wall_parallax(self, study, baseline=1.7):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec["actors"][0]["position"] = [-4.1, -0.5, 0.0]
        spec.update(viewport=[960, 420], biome_mix_study=study, cameras=[], captures=[])
        # Parallel views of the back wall at z=-3.5. A painted seam moves with
        # the bed. An actual shoulder or stone face travels farther in pixels.
        for tick, (name, x) in enumerate([("left", -baseline / 2), ("right", baseline / 2)]):
            spec["cameras"].append({"id": name, "position": [x, 0.55, 2.5],
                                    "target": [x, 0.55, -3.5], "fov_degrees": 52})
            spec["captures"].append({"tick": tick, "name": name, "camera": name})
        output = self.directory / study
        code, log = self.invoke(study, ["--scene-script", self.source(spec, "relief"),
                                "--offscreen", "--capture", output], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        strips = []
        for name in ("left", "right"):
            width, height, channels, rows = decode_png((output / f"{name}.png").read_bytes())
            self.assertEqual((width, height), (960, 420))
            strips.append([[sum(row[x:x+3]) // 3 for x in range(0, width * channels, channels)]
                           for row in rows[165:246:3]])
        focal = height / (2 * math.tan(math.radians(26)))
        bed_shift = round(baseline * focal / 6)
        projected = recessed = textured = 0
        for left, right in zip(*strips):
            for x in range(250, 710, 3):
                patch = left[x-3:x+4]
                if max(patch)-min(patch) < 14:
                    continue
                def mismatch(shift):
                    start = x - 3 - shift
                    return sum(abs(a-b) for a,b in zip(patch, right[start:start+7]))
                flat = min(mismatch(bed_shift+d) for d in (-1, 0, 1))
                nearer = min(mismatch(bed_shift+d) for d in range(2, 9))
                projected += nearer + 12 < flat and nearer * 3 < flat * 2
                farther = min(mismatch(bed_shift-d) for d in range(2, 9))
                recessed += farther + 12 < flat and farther * 3 < flat * 2
                textured += 1
        self.assertGreater(textured, 100, "the sampled wall must contain readable detail")
        return textured, projected, recessed

    def assert_megalith_paving_has_visible_fractures(self, width, height, channels, rows):
        # Two broad foreground flags in the fixed room, sampled inside their bevels.
        # A split leaves a narrow shadow between lighter stone on both sides.
        def light(x, y):
            r, g, b = rows[y][x * channels:x * channels + 3]
            return (r + 2 * g + b) // 4

        for x0, x1, y0, y1 in [(480, 620, 548, 607), (404, 553, 640, 717)]:
            hits = 0
            samples = range(x0 * width // 1120, x1 * width // 1120, 3)
            offset = max(2, 9 * height // 760)
            for x in samples:
                contrast = max(min(light(x, y - offset), light(x, y + offset)) - light(x, y)
                               for y in range(y0 * height // 760, y1 * height // 760))
                hits += contrast >= 9
            self.assertGreater(hits, len(samples) // 2, "fracture must cross the flag interior")

    def assert_megalith_floor_cups(self, width, height, channels, rows):
        # Two intact foreground flags have a worn depression surrounded by exposed stone.
        def light(x, y):
            x, y = round(x * width / 1120), round(y * height / 760)
            total = 0
            for row in rows[y - 2:y + 3]:
                for col in range(x - 2, x + 3):
                    r, g, b = row[col * channels:col * channels + 3]
                    total += r + 2 * g + b
            return total / 100

        for x, y, radius in [(700, 573, 26), (600, 512, 20)]:
            outer = (light(x - radius, y) + light(x + radius, y)) * 0.5
            self.assertGreater(outer - light(x, y), 6, "cup disappears into the paving")

    def assert_megalith_capstones_span_uprights(self, width, height, channels, rows):
        def brightness(x, y):
            r, g, b = rows[y][x * channels:x * channels + 3]
            return (r + 2 * g + b) // 4

        def joints(y):
            last_dark = -width
            count = 0
            for x in range(width * 27 // 100, width * 74 // 100):
                offset = width // 140
                shade = min(brightness(x - offset, y), brightness(x + offset, y)) - brightness(x, y)
                if shade >= 12:
                    count += x - last_dark > 3
                    last_dark = x
            return count

        # Across the same stretch of back wall, upper stones bridge several lower stones.
        def typical_joint_count(percent):
            middle = height * percent // 100
            return sorted(joints(y) for y in range(middle - 2, middle + 3))[2]

        uprights = typical_joint_count(38)
        self.assertGreaterEqual(uprights, 4)
        self.assertIn(typical_joint_count(28), range(1, uprights - 1))

    def test_megalith_room_is_distinct_from_ancient_ashlar_at_play_distance(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        samples = []
        for study in ("surface_23", "surface_6", "surface_0"):
            spec["biome_mix_study"] = study
            output = self.directory / study
            code, log = self.invoke(study, ["--scene-script", self.source(spec, study), "--offscreen",
                                            "--capture", output], timeout=240)
            self.assertEqual(code, 0, log[-4000:])
            name = spec["captures"][0]["name"]
            width, height, channels, rows = decode_png((output / f"{name}.png").read_bytes())
            if study == "surface_23":
                self.assert_megalith_capstones_span_uprights(width, height, channels, rows)
                self.assert_megalith_paving_has_visible_fractures(width, height, channels, rows)
                self.assert_megalith_floor_cups(width, height, channels, rows)
            # Sample the back wall and the open floor separately at the same camera and exposure.
            samples.append([[tuple(rows[y][x * channels:x * channels + 3])
                             for y in range(height * top // 100, height * bottom // 100, 3)
                             for x in range(width * 4 // 10, width * 7 // 10, 3)]
                            for top, bottom in [(32, 55), (73, 91)]])
        # Also compare the ordinary cave. An unregistered room selector can fall back to it.
        for reference in samples[1:]:
            for megalith, other in zip(samples[0], reference):
                self.assertGreater(len(set(megalith)), 64)
                changed = sum(max(abs(a - b) for a, b in zip(u, v)) > 12
                              for u, v in zip(megalith, other))
                self.assertGreater(changed, len(other) // 4)

    def test_granite_exposes_feldspar_in_the_gray_rock(self):
        spec = json.loads((CLIENT / "review-scripts" / "landmarks.json").read_text(encoding="utf-8"))
        spec["biome_mix_study"] = "landmarks_2"
        output = self.directory / "granite-render"
        code, log = self.invoke("granite", ["--scene-script", self.source(spec, "granite"),
                                            "--offscreen", "--capture", output], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        width, height, channels, rows = decode_png((output / "landmarks.png").read_bytes())
        # The upper face of the third sample is bare granite, above the moss line.
        # Warm feldspar should stand out as occasional grains in the grey stone.
        grains = []
        for y in range(height * 14 // 100, height * 31 // 100, 2):
            for x in range(width * 53 // 100, width * 65 // 100, 2):
                red, green, blue = rows[y][x * channels:x * channels + 3]
                grains.append(red - green > 4 and red - blue > 6)
        self.assertGreater(sum(grains), len(grains) // 160, "exposed granite should show feldspar grains")
        self.assertLess(sum(grains), len(grains) // 4, "the grey host must remain visible around inclusions")

    def test_glacial_floor_exposes_long_stress_fractures_at_play_distance(self):
        spec = json.loads((CLIENT / "review-scripts" / "mine-geode.json").read_text(encoding="utf-8"))
        spec["viewport"] = [1120, 760]
        spec["biome_mix_study"] = "surface_8"
        output = self.directory / "glacial-ice"
        name = spec["captures"][0]["name"]
        code, log = self.invoke("glacial-ice", ["--scene-script", self.source(spec, "ice"),
                                                 "--offscreen", "--capture", output], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        width, height, channels, rows = decode_png((output / f"{name}.png").read_bytes())
        self.assertEqual((width, height), (1120, 760))

        def cross_fracture(x, y):
            row = rows[y]
            dark = row[x * channels:x * channels + 3]
            light = row[(x + 7) * channels:(x + 7) * channels + 3]
            if min(dark[2] - dark[0], light[2] - light[0]) < 8:
                return 0
            return sum(k * (b - a) for a, b, k in zip(dark, light, (1, 2, 1))) / 4

        # The open centre of this fixture contains only ice. A dark cleft and
        # its pale upper lip produce a sustained edge across successive scanlines.
        edges = 0
        for y in range(height * 74 // 100, height * 91 // 100, 3):
            for x in range(width * 4 // 10, width * 8 // 10, 3):
                contrast = [cross_fracture(x, y + dy) for dy in (0, 2, 4)]
                edges += min(contrast) > 18 or max(contrast) < -18
        self.assertGreater(edges, 30, "bare ice should expose fractures at gameplay scale")

    def test_landmark_gallery_shows_relief_and_contacts_at_the_wall(self):
        spec = json.loads((CLIENT / "review-scripts" / "landmarks.json").read_text(encoding="utf-8"))
        spec["viewport"] = [800, 320]
        samples = []
        for study in ("landmarks_4", "contacts_4"):
            spec["biome_mix_study"] = study
            output = self.directory / (study + "-output")
            code, log = self.invoke(study, ["--scene-script", self.source(spec, study),
                                            "--offscreen", "--capture", output], timeout=240)
            self.assertEqual(code, 0, log[-4000:])
            width, height, channels, rows = decode_png((output / "landmarks.png").read_bytes())
            self.assertEqual((width, height), (800, 320))
            samples.append([tuple(rows[y][x * channels:x * channels + 3])
                            for y in range(138, 222, 2) for x in range(100, 700, 3)])
        for pixels in samples:
            self.assertGreater(len(set(pixels)), 128)
        self.assertGreater(sum(max(abs(a - b) for a, b in zip(u, v)) > 12
                               for u, v in zip(*samples)), len(samples[0]) // 5)

    def test_iron_deck_has_discrete_lit_treads_and_quiet_plate_between_them(self):
        spec = json.loads((CLIENT / "review-scripts" / "landmarks.json").read_text(encoding="utf-8"))
        spec["biome_mix_study"] = "landmarks_2"
        output = self.directory / "iron-deck"
        code, log = self.invoke("iron-deck", ["--scene-script", self.source(spec), "--offscreen",
                                              "--capture", output], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        width, height, channels, rows = decode_png((output / "landmarks.png").read_bytes())
        self.assertEqual((width, height), (1400, 560))

        def brightness(x, y):
            red, green, blue = rows[y][x * channels:x * channels + 3]
            return (red + 2 * green + blue) / 4

        # Exposed iron deck in the fourth bay, clear of the actor and props.
        samples = crowns = plate = 0
        for y in range(height * 69 // 100, height * 90 // 100, 2):
            for x in range(width * 78 // 100, width * 91 // 100, 2):
                center = brightness(x, y)
                ring = [brightness(x + dx, y + dy) for dx, dy in ((4, 0), (-4, 0), (0, 4), (0, -4))]
                contrasts = sorted(center - neighbor for neighbor in ring)
                crowns += contrasts[1] > 8 and contrasts[2] > 12
                plate += max(center, *ring) - min(center, *ring) < 4
                samples += 1
        self.assertGreater(crowns, samples // 100, "raised tread crowns must catch light")
        self.assertGreater(plate, samples // 20, "bare plate must separate neighboring treads")

    def test_idle_hand_rests_outside_studded_leather(self):
        value = json.loads((CLIENT / "review-scripts" / "rogue-armor-closeup.json").read_text(encoding="utf-8"))
        value.update(viewport=[640, 640], events=value["events"][:2],
                     captures=[dict(tick=5, name="hip", camera="three-quarter")])
        output = self.directory / "hip"
        code, log = self.invoke("render", ["--scene-script", self.source(value), "--offscreen",
                                           "--capture", output], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        shot, = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        actor, = shot["actors"]
        joints = actor["joints"]
        torso, hand = joints["Torso"], joints["HandL"]
        # Project the grip and a point down the fingers into the torso frame.
        # This camera catches the idle pose with the left arm fully bent.
        def local(distance):
            delta = [hand[12+i] - distance * hand[4+i] - torso[12+i] for i in range(3)]
            return [sum(a*b for a, b in zip(axis, delta)) / sum(a*a for a in axis)
                    for axis in (torso[0:3], torso[4:7], torso[8:11])]

        x, y, z = local(0)
        self.assertTrue(0.14 < x < 0.21 and 0.05 < y < 0.15 and z > 0.065, (x, y, z))
        self.assertGreater(local(0.09)[2], 0.12, "fingers should wrap around the front of the waist")

    def test_slow_walk_turns_the_rendered_torso_at_high_frame_rates(self):
        value = scene()
        value["hz"] = 100
        value["actors"] = [
            dict(id="vest", model="Hobgoblin", body={"build": 2}, seed=22,
                 outfit="native", equipment=[], position=[-0.55, -0.5, 0], yaw=0),
            dict(id="armor", model="Human", body={"woman": True}, seed=7,
                 outfit="adventurer", equipment=["studded-leather"], position=[0.55, -0.5, 0], yaw=0),
        ]
        value["events"] = [dict(tick=1, actor=a["id"], operation=dict(type="velocity", value=[0.1, 0, 0]))
                           for a in value["actors"]]
        value["captures"][1].update(tick=51, name="turned")
        output = self.directory / "slow-walk"
        code, log = self.invoke("render", ["--scene-script", self.source(value), "--offscreen",
                                           "--capture", output], timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        start, end = json.loads((output / "manifest.json").read_text(encoding="utf-8"))["captures"]
        self.assertEqual(len(end["actors"]), 2)
        for before, after in zip(start["actors"], end["actors"], strict=True):
            self.assertEqual(before["id"], after["id"])
            self.assertAlmostEqual(after["position"][0] - before["position"][0], 0.05, delta=0.002)
            # The forward column of each posed torso should point along travel.
            x, _, z = after["joints"]["Torso"][8:11]
            self.assertGreater(x, 0.9 * math.hypot(x, z), after["id"])

    def test_tick_zero_rig_honors_authored_yaw(self):
        value = scene()
        forward = value["actors"][0]
        turned = dict(forward, id="turned", position=[1, -0.5, 0], yaw=90)
        value["actors"].append(turned)
        value["captures"] = value["captures"][:1]
        source = self.source(value)
        output = self.directory / "turned"
        code, log = self.invoke("render", ["--scene-script", source, "--offscreen", "--capture", output],
                                timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["status"], "complete")
        shot, = manifest["captures"]
        self.assertEqual((shot["tick"], shot["clock_ns"]), (0, "0"))
        actors = {actor["id"]: actor for actor in shot["actors"]}
        rest, side = actors["duelist"], actors["turned"]
        self.assertEqual(rest["position"], forward["position"])
        self.assertEqual(side["position"], turned["position"])
        self.assertIsNone(side["action"])
        # Compare rendered world-space transforms, not the reported yaw, which
        # can be correct even when the generated rig never received the turn.
        for joint in ("Torso", "Head", "HandR"):
            straight, rotated = rest["joints"][joint], side["joints"][joint]
            for start in (0, 4, 8, 12):
                x, y, z = straight[start:start + 3]
                offset = 1 if start == 12 else 0
                for actual, expected in zip(rotated[start:start + 3], (z + offset, y, -x), strict=True):
                    self.assertAlmostEqual(actual, expected, places=5,
                                           msg=f"{joint} column {start // 4} must follow yaw at tick zero")

    def test_tick_zero_wardrobe_edits_share_the_preconfigured_rest_pose(self):
        value = scene()
        direct = value["actors"][0]
        direct["equipment"] = ["boots"]
        switched = dict(direct, id="switched", outfit="native", equipment=[],
                        position=[1.25, -0.5, 0], yaw=45)
        value["actors"].append(switched)
        velocity = {"type": "velocity", "value": [0, 0, 0.55]}
        value["events"] = [
            {"tick": 0, "actor": actor, "operation": operation}
            for actor, operation in (
                ("duelist", velocity),
                ("switched", velocity),
                ("switched", {"type": "dress", "outfit": "sylvan-duelist"}),
                ("switched", {"type": "equipment", "items": ["helm"]}),
                ("switched", {"type": "teleport", "position": [1, -0.5, 0], "yaw": 0}),
                ("switched", {"type": "equipment", "items": ["boots"]}),
            )
        ]
        value["captures"][1]["tick"] = 1
        output = self.directory / "initial-wardrobe"
        code, log = self.invoke("render", ["--scene-script", self.source(value), "--offscreen", "--capture", output],
                                timeout=240)
        self.assertEqual(code, 0, log[-4000:])
        manifest = json.loads((output / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["status"], "complete")
        shots = manifest["captures"]
        self.assertEqual([(shot["tick"], shot["clock_ns"]) for shot in shots], [(0, "0"), (1, "50000000")])
        for shot, z in zip(shots, (0, 0.0275), strict=True):
            actors = {actor["id"]: actor for actor in shot["actors"]}
            a, b = actors["duelist"], actors["switched"]
            self.assertEqual(a["resolved_key"], b["resolved_key"], "both actors must wear the same final layers")
            self.assertEqual(b["composition"]["outfit"], "sylvan-duelist")
            self.assertEqual(b["composition"]["equipment"], ["boots"])
            self.assertAlmostEqual(b["position"][0], 1)
            self.assertAlmostEqual(b["position"][2], z)
            self.assertEqual(a["yaw"], b["yaw"])
            self.assertAlmostEqual(b["yaw"], 0)
            for joint in ("Torso", "Head", "HandR", "FootL"):
                for i, (expected, actual) in enumerate(zip(a["joints"][joint], b["joints"][joint], strict=True)):
                    self.assertAlmostEqual(actual, expected + (i == 12), places=5,
                                           msg=f"{joint} rest basis must match at tick {shot['tick']}")

    def test_existing_output_is_refused_without_touching_sentinel(self):
        source = self.source()
        output = self.directory / "existing"
        output.mkdir()
        sentinel = output / "sentinel.bin"
        sentinel.write_bytes(b"preserve previous capture\x00\xff")
        code, log = self.invoke("existing", ["--scene-script", source, "--offscreen", "--capture", output])
        self.assertNotEqual(code, 0, log)
        self.assertEqual(sentinel.read_bytes(), b"preserve previous capture\x00\xff")
        self.assertEqual(list(output.iterdir()), [sentinel])

    def test_invalid_script_and_cli_do_not_create_output(self):
        source = self.source()
        invalid = scene()
        invalid["viewport"] = [0, 479]
        invalid_source = self.source(invalid, "invalid")
        for label, path, extra in [("invalid-script", invalid_source, []),
                                   ("duplicate-offscreen", source, ["--offscreen"]),
                                   ("unknown-option", source, ["--not-a-review-option"])]:
            with self.subTest(case=label):
                output = self.directory / label
                code, log = self.invoke(label, ["--scene-script", path, "--offscreen", "--capture", output, *extra])
                self.assertNotEqual(code, 0, log)
                self.assertFalse(output.exists(), "invalid input must fail before creating capture artifacts")
                self.assertNotIn("panicked at", log, "rejection must be a normal CLI error")


if __name__ == "__main__":
    unittest.main()
