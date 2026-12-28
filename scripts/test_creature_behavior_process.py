"""Species-owned behavior through real server, headless and Text sessions."""
from scalar_wire import u64
import shutil
import subprocess
import tomllib
from pathlib import Path

from arena_matrix import toml_source
from process_harness import ProcessTestCase, WIZARD_TOKEN, creature_package, underfoot


def observation(frame):
    return frame["state"]["observation"]


class CreatureBehaviorProcesses(ProcessTestCase):
    def test_dungeon_flight_observer_sees_the_five_exploring_fliers(self):
        hall = Path(__file__).resolve().parents[1] / "crates/client-3d/scenarios/dungeon-hall"
        self.server(scenario=hall, seed=7)
        player, initial = self.client()
        names = {"dark angel", "fairy", "firefly", "fly", "magic eye"}

        def positions(frame):
            return {actor["name"]: actor["position"] for actor in observation(frame)["visible_actors"]
                    if actor.get("airborne")}

        start = positions(initial)
        self.assertEqual(set(start), names)
        moved = set()
        for _ in range(6):
            frame = self.act(player, {"type": "wait"})
            self.assertIsNone(frame["error"])
            for name, pos in positions(frame).items():
                self.assertIn(name, names)
                if pos != start[name]:
                    moved.add(name)
        self.assertTrue(moved, "the passive fliers should explore while the player waits")

    def test_dungeon_flight_climbs_crosses_unsupported_air_and_lands(self):
        # Drive a hall Fairy directly. Keep its packaged body and species,
        # without granting the character a spell, item or wizard override.
        hall = Path(__file__).resolve().parents[1] / "crates/client-3d/scenarios/dungeon-hall"
        package = shutil.copytree(hall, self.directory / "flight",
                                  ignore=shutil.ignore_patterns(".compiled", "validation.json", "index.json"))
        actors = tomllib.loads((package / "catalog/actors.toml").read_text(encoding="utf-8"))
        fairy = actors["actors"]["rogue.fairy"]
        path = package / "scenario.toml"
        manifest = tomllib.loads(path.read_text(encoding="utf-8"))
        manifest["characters"] = [dict(fairy, id=1, anchor="1/start", unselected="omit")]
        path.write_text(toml_source(manifest), encoding="utf-8", newline="\n")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=20)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.server(scenario=package, seed=7)
        player, initial = self.client()
        # Observation coordinates are relative to the observer. The passive
        # Goblin waits three tiles north, providing a fixed visible landmark.
        def landmark(frame):
            return next(actor["position"] for actor in observation(frame)["visible_actors"]
                        if actor["name"] == "goblin")

        def airborne(frame):
            return (observation(frame).get("motion") or {}).get("airborne", False)

        self.assertFalse(airborne(initial))
        start = landmark(initial)
        for direction, dx, dz in (("up", 0, 1), ("east", 1, 1), ("down", 1, 0)):
            moved = self.act(player, {"type": "move", "direction": direction})
            self.assertIsNone(moved["error"], direction)
            self.assertEqual(airborne(moved), bool(dz), direction)
            self.assertEqual(landmark(moved),
                             dict(start, x=start["x"] - dx, z=start["z"] - dz), direction)

    def package(self):
        package = creature_package(self, "typed-creature-behavior", abilities=())
        path = package / "scenario.toml"
        manifest = tomllib.loads(path.read_text(encoding="utf-8"))
        species = manifest["creatures"]["species"]["human"]
        species["behavior"] = {"disposition": "passive", "idle": "wait", "memory_ticks": 1000}
        # Guaranteed zero-damage contact still licenses ordinary provocation.
        species["melee"]["bonus"] = 1000
        species["melee"]["strikes"][0]["on_success"][0]["damage"]["components"][0]["amount"] = {
            "kind": "fixed", "amount": 0}
        manifest["ai_profiles"]["practice"] = {"care": False, "equipment": False, "loot": False,
                                                 "flee_percent": 0}
        path.write_text(toml_source(manifest), encoding="utf-8", newline="\n")
        # Keep this witness stationary: AI selection hints do not determine
        # interaction intent, and a counterstrike would create a second grudge.
        rules_path = package / "rules.toml"
        rules = tomllib.loads(rules_path.read_text(encoding="utf-8"))
        next(ability for ability in rules["abilities"] if ability["id"] == "basic_melee")["ai"]["hostile"] = False
        rules_path.write_text(toml_source(rules), encoding="utf-8", newline="\n")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, encoding="utf-8", timeout=20)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        return package

    def test_visible_zero_damage_contact_creates_private_engagement_and_survives_restart(self):
        package = self.package()
        server = self.server("--checkpoint-interval", 1, scenario=package, wizard=True)
        player, initial = self.client()
        observer, calm = self.client(WIZARD_TOKEN, observe=True, actor=2)
        text = self.launch("tor-client-text", ["--script", "--connect", self.address,
                           "--observe", "--actor", "2"], token=WIZARD_TOKEN)
        text.until(lambda line: line == "Ready.")
        target = next(actor["id"] for actor in observation(initial)["visible_actors"]
                      if actor["name"] == "practice target")
        initial_hp = u64(observation(calm)["combat"]["hp"])
        self.assertFalse(any(actor["hostile"] for actor in observation(calm)["combat"]["actors"]))
        self.act(player, {"type": "wait"})
        still_calm = self.request(observer, {"type": "snapshot"})
        self.assertFalse(any(actor["hostile"] for actor in observation(still_calm)["combat"]["actors"]))
        result = self.act(player, {"type": "use_ability", "id": "basic_melee",
                                  "invocation": {"aim": {"kind": "actor_target", "target": target}, "weapon": {"kind": "default"}}})
        self.assertIsNone(result["error"])
        engaged = self.request(observer, {"type": "snapshot"})
        for _ in range(8):
            if any(actor["hostile"] for actor in observation(engaged)["combat"]["actors"]):
                break
            self.act(player, {"type": "wait"})
            engaged = self.request(observer, {"type": "snapshot"})
        self.assertTrue(any(actor["hostile"] for actor in observation(engaged)["combat"]["actors"]))
        self.assertEqual(u64(observation(engaged)["combat"]["hp"]), initial_hp)
        # Text presents the same disclosed resolved contact without inventing
        # an injury or exposing the target's private engagement record.
        contact = text.until(lambda line: line in {
            "The trainee used Attack on you.", "The trainee attacks you.",
        })
        self.assertEqual(contact.splitlines()[-1], "The trainee attacks you.")
        presented = text.command("look")
        self.assertIn(f"HP {initial_hp}/{u64(observation(calm)['combat']['max_hp'])}", presented)
        self.assertNotIn("memory_ticks", presented)
        self.assertNotIn("engagement", presented)
        # The target's private grudge must not reverse the requester's alliance.
        owner = self.request(player, {"type": "snapshot"})
        relation = next(actor for actor in observation(owner)["combat"]["actors"] if actor["actor"] == target)
        self.assertFalse(relation["hostile"])
        self.assertTrue(relation["allied"])
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        saved_tick = observation(engaged)["tick"]
        text.stop()
        observer.stop()
        player.stop()
        server.stop()
        self.server(scenario=package, wizard=True, seed=None)
        _, restored = self.client(WIZARD_TOKEN, observe=True, actor=2)
        self.assertEqual(observation(restored)["tick"], saved_tick)
        self.assertTrue(any(actor["hostile"] for actor in observation(restored)["combat"]["actors"]))
        self.assertEqual(u64(observation(restored)["combat"]["hp"]), initial_hp)

    def test_omitted_behavior_validates_but_missing_interaction_preserves_the_last_certificate(self):
        package = self.package()
        certificate = package / "validation.json"
        manifest = package / "scenario.toml"
        document = tomllib.loads(manifest.read_text(encoding="utf-8"))
        del document["creatures"]["species"]["human"]["behavior"]
        manifest.write_text(toml_source(document), encoding="utf-8", newline="\n")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=20)
        self.assertEqual(result.returncode, 0, result.stderr)
        before = certificate.read_bytes()
        rules_path = package / "rules.toml"
        rules = tomllib.loads(rules_path.read_text(encoding="utf-8"))
        del rules["abilities"][0]["interaction"]
        rules_path.write_text(toml_source(rules), encoding="utf-8", newline="\n")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=20)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("interaction", result.stderr)
        self.assertEqual(certificate.read_bytes(), before)

    def test_default_enrolled_ai_roams_unseen_and_resumes_without_its_source_package(self):
        package = creature_package(self, "default-idle-roaming", abilities=())
        manifest_path = package / "scenario.toml"
        manifest = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        del manifest["creatures"]["species"]["human"]["behavior"]
        manifest["ai_profiles"] = {}
        manifest_path.write_text(toml_source(manifest), encoding="utf-8", newline="\n")
        region_path = package / "regions/1.toml"
        region = tomllib.loads(region_path.read_text(encoding="utf-8"))
        actor = region["actors"][0]
        self.assertEqual(actor["controller"], "ai")
        del actor["ai"]
        actor["at"] = [9, 2, 0]
        # Both sides are one active region, separated by a solid two-high wall.
        # The AI cannot discover the player, and all geometry is authored here.
        region = {
            "id": 1, "name": "Divided idle room", "size": [13, 5, 2],
            "chamber": True, "gravity": [0, 0, -1],
            "anchors": {"start": [1, 2, 0], "hall": [12, 2, 0]},
            "walls": [[5, y, z] for y in range(5) for z in range(2)],
            "actors": [actor],
        }
        region_path.write_text(toml_source(region), encoding="utf-8", newline="\n")
        (package / "regions/2.toml").unlink()
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, encoding="utf-8", timeout=20)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        server = self.server("--checkpoint-interval", 1, scenario=package, wizard=True)
        player, _ = self.client()
        observer, initial = self.client(WIZARD_TOKEN, observe=True, actor=2)
        positions = {underfoot(initial["state"])["key"]}
        for _ in range(6):
            self.assertIsNone(self.act(player, {"type": "wait"})["error"])
            current = self.request(observer, {"type": "snapshot"})
            self.assertFalse(any(actor["name"] == "trainee"
                                 for actor in observation(current)["visible_actors"]))
            positions.add(underfoot(current["state"])["key"])
        self.assertGreater(len(positions), 1, "omitted behavior and profile must produce real roaming")
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        saved = observation(self.request(observer, {"type": "snapshot"}))
        observer.stop()
        player.stop()
        server.stop()
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, wizard=True, seed=None)
        player, _ = self.client()
        observer, reopened = self.client(WIZARD_TOKEN, observe=True, actor=2)
        self.assertEqual(observation(reopened), saved)
        positions = {underfoot(reopened["state"])["key"]}
        for _ in range(3):
            self.assertIsNone(self.act(player, {"type": "wait"})["error"])
            current = self.request(observer, {"type": "snapshot"})
            positions.add(underfoot(current["state"])["key"])
        self.assertGreater(len(positions), 1, "restored default enrollment must continue acting")
