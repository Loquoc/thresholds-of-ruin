"""The authored model showcase and the crowd benchmark use the same asset
channel as gameplay."""
from pathlib import Path
import hashlib
import json
import tomllib
import unittest

CLIENT = Path(__file__).resolve().parents[1]
HALL = CLIENT / "scenarios/dungeon-hall"
PACKAGES = [CLIENT / "scenarios/menagerie", CLIENT / "scenarios/crowd", HALL]
CROWD = CLIENT / "scenarios/crowd"


def document(package, relative):
    return tomllib.loads((package / relative).read_text(encoding="utf-8"))


class ShowcaseAssets(unittest.TestCase):
    def test_dungeon_native_gallery_covers_the_deployed_bodies(self):
        import dungeon_studies

        rows = dungeon_studies.studies()
        self.assertEqual({name for name, _, _ in rows}, set(dungeon_studies.FRAMING))
        self.assertEqual([g for name, _, g in rows if name == "bile-demon"], [["neither"]])
        species = document(HALL, "catalog/creatures.toml")["creatures"]["species"]
        slots = species["rogue.bile_demon"]["anatomy"]["slots"]
        self.assertNotIn("feet_armor", slots)
        self.assertTrue(slots)
        scene = dungeon_studies.scene(rows)
        self.assertEqual(len(scene["actors"]), 37)
        self.assertEqual(len(scene["captures"]), 42)
        profiles = dungeon_studies.scene(rows, profile=True)
        self.assertEqual(len(profiles["captures"]), 21)
        self.assertTrue(all(abs(a["yaw"]) == 90 for a in profiles["actors"]))
        for name, model, genders in rows:
            pair = [actor for actor in scene["actors"] if actor["model"] == model]
            self.assertEqual([actor["body"]["woman"] for actor in pair],
                             [gender == "female" for gender in genders], name)
            self.assertTrue(all(a["outfit"] == "native" and not a["equipment"]
                                and "livery" not in a for a in pair))

    def test_dungeon_hall_has_unique_bodies_and_player_visible_equipment(self):
        region = document(HALL, "regions/1.toml")
        actors = document(HALL, "catalog/actors.toml")["actors"]
        self.assertEqual(len(region["actors"]), 21)
        self.assertEqual({row["archetype"] for row in region["actors"]}, set(actors))
        self.assertEqual(len({row["asset"] for row in actors.values()}), 21)
        self.assertEqual(len({row["creature"]["species"] for row in actors.values()}), 21)
        self.assertEqual(actors["rogue.giant"]["body"]["cells"], [[0, 0, z] for z in range(3)])
        self.assertEqual(actors["rogue.giant"]["body"]["eye"], [0, 0, 2])
        for name in ("fairy", "goblin"):
            self.assertEqual(actors[f"rogue.{name}"]["body"]["cells"], [[0, 0, 0]])
        owners = {a["id"]: a["archetype"] for a in region["actors"]}
        gear = {(owners[i["carried_by"]], i["equipped_slot"]): i["archetype"] for i in region["items"] if "equipped_slot" in i}
        self.assertEqual(gear["rogue.horned_reaper", 0], "rogue.scythe")
        self.assertEqual(gear["rogue.dark_elf", 0], "rogue.crossbow")
        self.assertEqual(gear["rogue.goblin", 0], "rogue.mace")
        self.assertEqual(gear["rogue.skeleton", 0], "rogue.long_sword")
        self.assertEqual(gear["rogue.skeleton", 1], "rogue.shield")

    def test_dungeon_hall_flight_is_innate_to_the_flying_species(self):
        species = document(HALL, "catalog/creatures.toml")["creatures"]["species"]
        flight = {"scope": "always", "op": {"kind": "locomotion", "value": {"kind": "flying", "enabled": True}}}
        self.assertEqual(
            {name for name, build in species.items() if flight in build.get("modifiers", [])},
            {"rogue.dark_angel", "rogue.fairy", "rogue.firefly", "rogue.fly", "rogue.magic_eye"},
        )

        for actor in document(HALL, "regions/1.toml")["actors"]:
            entry = species[actor["archetype"]]
            if flight in entry.get("modifiers", []):
                self.assertEqual(actor["at"][2], 1)
                self.assertEqual(entry["behavior"]["idle"], "explore")

    def test_certificate_matches_normalized_source_bytes(self):
        for package in PACKAGES:
            certificate = json.loads((package / "validation.json").read_text(encoding="utf-8"))
            for relative, expected in certificate["files"].items():
                with self.subTest(package=package.name, file=relative):
                    source = (package / relative).read_bytes().replace(b"\r\n", b"\n")
                    self.assertEqual(hashlib.sha256(source).hexdigest(), expected,
                                     "regenerate the package certificate after source edits")

    def test_showcase_models_are_explicitly_disclosed_and_forecast(self):
        for package in PACKAGES:
            manifest = document(package, "scenario.toml")
            actors = document(package, "catalog/actors.toml")["actors"]
            items = document(package, "catalog/items.toml")["items"]
            entries = list(actors.values()) + list(items.values()) + manifest["characters"]
            available = set()
            for theme in manifest.get("themes", []):
                available.update(manifest.get("assets", {}).get(theme, []))
            for entry in entries:
                name = entry.get("creature", {}).get("name", entry.get("name", entry.get("id")))
                with self.subTest(package=package.name, entry=name):
                    self.assertIn("asset", entry, "a package cannot select its anatomy from an English name")
                    self.assertIn(entry["asset"], available, "the palette must forecast each disclosed model")

    def test_crowd_fills_one_chamber_with_twenty_four_wandering_creatures(self):
        region = document(CROWD, "regions/1.toml")
        actors = document(CROWD, "catalog/actors.toml")["actors"]
        width, depth, _ = region["size"]
        placed = region["actors"]
        self.assertEqual(len(placed), 24, "with the character, the benchmark draws 25 creatures")
        cells = {tuple(actor["at"]) for actor in placed}
        self.assertEqual(len(cells), len(placed), "each creature stands on its own cell")
        self.assertNotIn(tuple(region["anchors"]["start"]), cells)
        for actor in placed:
            with self.subTest(actor=actor["id"]):
                x, y, z = actor["at"]
                self.assertTrue(0 < x < width - 1 and 0 < y < depth - 1 and z == 0,
                                "inside the chamber's walls, on its floor")
                self.assertEqual((actor["controller"], actor["ai"]), ("ai", "wander"))
                self.assertIn(actor["archetype"], actors)


if __name__ == "__main__":
    unittest.main()
