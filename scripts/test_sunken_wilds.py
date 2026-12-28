"""The Sunken Wilds: every current mob, its factions, and stairless regions."""
import tempfile
import tomllib
import unittest
from pathlib import Path

import generate_sunken_wilds

ROOT = Path(__file__).resolve().parents[1]
PACKAGE = ROOT / "scenarios/sunken-wilds"
OPPOSITE = {"east": "west", "west": "east", "north": "south", "south": "north"}


def read(path):
    return tomllib.loads(path.read_text(encoding="utf-8"))


def regions():
    return {int(path.stem): read(path) for path in (PACKAGE / "regions").glob("*.toml")}


def archetypes_placed(region):
    placed = [actor["archetype"] for actor in region.get("actors", [])]
    generate = region.get("generate", {})
    if "actors" in generate:
        placed += generate["actors"]["archetypes"]
    for group in generate.get("groups", []):
        placed += group["archetypes"]
    return placed


class SunkenWilds(unittest.TestCase):
    def test_the_committed_package_is_what_the_generator_writes(self):
        with tempfile.TemporaryDirectory() as scratch:
            written = generate_sunken_wilds.main(Path(scratch))
            for path in sorted(written.rglob("*.toml")):
                relative = path.relative_to(written)
                with self.subTest(file=str(relative)):
                    self.assertEqual(
                        (PACKAGE / relative).read_bytes(), path.read_bytes(),
                        "rerun scripts/generate_sunken_wilds.py",
                    )

    def test_every_current_mob_lives_in_the_wilds(self):
        rogue = read(ROOT / "scenarios/rogue-exploration/catalog/actors.toml")["actors"]
        ruins = read(ROOT / "scenarios/first-dungeon/catalog/actors.toml")["actors"]
        expected = {*rogue, *ruins, "ghost"}
        self.assertEqual(len(expected), 30)
        placed = {name for region in regions().values() for name in archetypes_placed(region)}
        self.assertEqual(placed, expected)

    def test_each_archetype_has_one_faction_and_relations_name_factions(self):
        manifest = read(PACKAGE / "scenario.toml")
        factions = set(manifest["factions"])
        actors = read(PACKAGE / "catalog/actors.toml")["actors"]
        actors |= read(PACKAGE / "catalog/ruins.toml")["actors"]
        actors["ghost"] = manifest["archetypes"]["ghost"]
        for name, actor in actors.items():
            with self.subTest(archetype=name):
                self.assertIn(actor["creature"]["faction"], factions - {"delvers"})
        for foes in manifest["factions"].values():
            self.assertLessEqual(set(foes), factions)
        for kind in ("allies", "wary"):
            for owner, others in manifest["relations"][kind].items():
                self.assertIn(owner, factions)
                self.assertLessEqual(set(others), factions - {owner})
        # The herd hunts nothing, and the scavengers leave delvers alone.
        self.assertEqual(manifest["factions"]["herd"], [])
        self.assertNotIn("delvers", manifest["factions"]["scavengers"])

    def test_regions_join_side_by_side_without_stairs(self):
        manifest = read(PACKAGE / "scenario.toml")
        self.assertNotIn("stair_pairs", manifest)
        self.assertNotIn("procedural_worlds", manifest)
        material = {number: region for number, region in regions().items() if number < 1000}
        for number, region in material.items():
            with self.subTest(region=number):
                self.assertNotIn("stair_anchors", region.get("generate", {}))
                width, depth, _ = region["size"]
                for portal in region.get("portals", []):
                    x, y, _ = portal["at"]
                    edge = {"west": x == 0, "east": x == width - 1,
                            "north": y == 0, "south": y == depth - 1}
                    self.assertTrue(edge[portal["direction"]], portal)
                    target, anchor = portal["to"].split("/")
                    back = material[int(target)]
                    reverse = [p for p in back["portals"] if p["at"] == back["anchors"][anchor]]
                    self.assertEqual(len(reverse), 1, portal)
                    self.assertEqual(reverse[0]["direction"], OPPOSITE[portal["direction"]])
                    self.assertEqual(reverse[0]["to"].split("/")[0], str(number))
        # Every region can be reached from the camp.
        seen, frontier = {1}, [1]
        while frontier:
            for portal in material[frontier.pop()].get("portals", []):
                target = int(portal["to"].split("/")[0])
                if target not in seen:
                    seen.add(target)
                    frontier.append(target)
        self.assertEqual(seen, set(material))

    def test_generated_wilds_place_creatures_as_packs_that_patrol(self):
        generated = [r for r in regions().values() if "generate" in r]
        self.assertEqual(len(generated), 7)
        for region in generated:
            with self.subTest(region=region["id"]):
                groups = region["generate"]["groups"]
                self.assertTrue(any(group.get("pack") for group in groups))
        patrols = [g for r in generated for g in r["generate"]["groups"] if g.get("patrol")]
        self.assertGreaterEqual(len(patrols), 6)
        self.assertTrue(all(2 <= g["patrol"] <= 16 for g in patrols))

    def test_the_heartstone_lies_in_the_roost_and_scripts_bind_its_set_pieces(self):
        roost = regions()[10]
        stone = [item for item in roost["items"] if item["archetype"] == "wilds.heartstone"]
        self.assertEqual([item["id"] for item in stone], [100])
        ids = {actor["id"]: actor["archetype"] for r in regions().values() for actor in r.get("actors", [])}
        self.assertEqual(ids[60], "rogue.vampire")
        self.assertEqual(ids[70], "rogue.dragon")
        self.assertEqual({ids[71], ids[72]}, {"rogue.griffin"})
        script = (PACKAGE / "scripts/wilds.luau").read_text(encoding="utf-8")
        for constant in ('"item:100"', '"actor:60"', '"actor:70"', '"actor:71"', '"actor:72"'):
            self.assertIn(constant, script)
        hooks = read(PACKAGE / "scenario.toml")["scripting"]["hooks"]
        for hook in hooks:
            with self.subTest(handler=hook["handler"]):
                name = hook["handler"].removeprefix("wilds.")
                self.assertIn(f"function wilds.{name}(", script)


if __name__ == "__main__":
    unittest.main()
