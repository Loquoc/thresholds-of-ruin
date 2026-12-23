"""Issued arms retain their visible finish through ordinary play and source-free recovery."""
import json
import subprocess
import tomllib
import unittest

from arena_matrix import toml_source
from process_harness import ProcessTestCase, creature_package, non_graphical, settle_rogue_action
from status_condition_package import checkpoint, observation


GUARD = "creature.humanoid.human.sentinel"
SHIELD = "item.armor.shield"
SCOUT = "creature.humanoid.human.scout"
PLATE = "item.armor.plate"
CRIMSON = ".liv1-aa162c-201d23-1-efbf56-201d23-1"
ROYAL = ".liv1-224aa7-faf8ee-2-d7e0e8-814427-2"
ASSIGNMENTS = {"private-west": "royal", "private-east": "crimson", "private-hill": "generate"}


def livery_package(test):
    """A Royal player faces an equipped Crimson guard and two stationary witnesses."""
    package = creature_package(test, "faction-livery", abilities=("fixture_mana_bolt",),
                               idle_behavior="wait")
    manifest_path = package / "scenario.toml"
    region_path = package / "regions/1.toml"
    rules_path = package / "rules.toml"
    manifest = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
    region = tomllib.loads(region_path.read_text(encoding="utf-8"))
    rules = tomllib.loads(rules_path.read_text(encoding="utf-8"))
    manifest["factions"] = {name: [] for name in ASSIGNMENTS}
    manifest["liveries"] = {"assignments": ASSIGNMENTS}
    manifest["assets"] = {"stone": [GUARD, SHIELD, SCOUT, PLATE]}
    manifest["characters"][0]["asset"] = GUARD
    manifest["characters"][0]["creature"]["faction"] = "private-west"
    species = manifest["creatures"]["species"]["human"]
    species["anatomy"] = rules["constants"]["default_anatomy"]
    species["behavior"] = {"disposition": "passive", "idle": "wait", "memory_ticks": 1000}
    manifest["ai_profiles"]["practice"] = {
        "care": False, "equipment": False, "loot": False, "flee_percent": 0,
    }
    template = region["actors"][0]
    region["actors"] = []
    for actor, name, faction, at in (
        (2, "watchman", "private-east", [2, 1, 0]),
        (3, "outrider", "private-hill", [3, 0, 0]),
        (4, "sentry", "private-west", [2, 2, 0]),
    ):
        build = {**template["creature"], "name": name, "faction": faction,
                 "corpse_identity": f"item.corpse.fixture.{name}"}
        manifest["archetypes"][name] = {"creature": build, "asset": GUARD}
        region["actors"].append({"id": actor, "archetype": name, "at": at,
                                 "controller": "ai", "ai": "practice"})
    manifest["archetypes"]["shield"] = {
        "class": "armor", "name": "shield", "identity": "item.armor.fixture.shield",
        "asset": SHIELD, "equipment": {"slot": "shield", "modifiers": [],
                                      "armor": {"physical_reduction": 2, "material": "nonmetal"}},
    }
    manifest["archetypes"]["outrider"]["asset"] = SCOUT
    manifest["archetypes"]["plate"] = {
        "class": "armor", "name": "plate", "identity": "item.armor.fixture.plate",
        "asset": PLATE, "equipment": {"slot": "body_armor", "modifiers": [],
                                     "armor": {"physical_reduction": 2, "material": "nonmetal"}},
    }
    # The loose shield is a control for physical properties and lack of issuance.
    region["items"] = [
        {"id": 20, "at": [2, 1, 0], "archetype": "shield", "carried_by": 2, "equipped_slot": 1},
        {"id": 21, "at": [0, 1, 0], "archetype": "shield"},
        {"id": 22, "at": [3, 0, 0], "archetype": "plate", "carried_by": 3, "equipped_slot": 2},
    ]
    # A guaranteed lethal strike produces ordinary death loot without privileged commands.
    bolt = next(a for a in rules["abilities"] if a["id"] == "fixture_mana_bolt")
    bolt["timing"] = {"source": {"kind": "fixed", "prepare": 1, "recover": 1}, "scaled_by": "speed"}
    strike = bolt["strikes"]["strikes"][0]
    strike.pop("check")
    strike["on_success"] = [{"kind": "damage", "damage": {"kind": "components", "components": [
        {"category": "energy", "amount": {"kind": "fixed", "amount": 1000}}]}}]
    for path, document in ((manifest_path, manifest), (region_path, region), (rules_path, rules)):
        path.write_text(toml_source(document), encoding="utf-8", newline="\n")
    validated = subprocess.run([test.bin / ("tor-scenario" + test.suffix), "validate", package],
                               capture_output=True, text=True, encoding="utf-8", timeout=30)
    test.assertEqual(validated.returncode, 0, validated.stderr)
    return package


def guard(view, name):
    return next(actor for actor in view["visible_actors"] if actor["name"] == name)


def issued_shield(view):
    return next(row["item"] for row in view["ground_items"] if row["item"].get("asset") == SHIELD + CRIMSON)


class FactionLiveryProcesses(ProcessTestCase):
    graphical = True

    def play_action(self, client, **action):
        return observation(settle_rogue_action(self, client, self.act(client, action)))

    def check_mixed(self, view):
        self.assertEqual(view["self_appearance"]["asset"], GUARD + ROYAL)
        mark, = [w for w in view["self_appearance"]["worn"] if w["slot"] == "shield"]
        self.assertEqual(mark["asset"], SHIELD + CRIMSON)
        for private in ASSIGNMENTS:
            self.assertNotIn(private, json.dumps(view))

    @non_graphical
    def test_capture_equip_drop_and_recover_without_scenario_source(self):
        package = livery_package(self)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        client, initial = self.client()
        view = observation(initial)
        self.assertEqual(view["self_appearance"]["asset"], GUARD + ROYAL)
        self.assertEqual(view["interactions"]["slots"][1]["id"], "shield")
        guard_asset = guard(view, "outrider")["asset"]
        self.assertTrue(guard_asset.startswith(SCOUT + ".liv1-"))
        plate_asset = PLATE + guard_asset.removeprefix(SCOUT)
        self.assertEqual(guard(view, "outrider")["worn"][0]["asset"], plate_asset)
        self.assertNotIn(guard_asset.rsplit("-", 1)[-1], ("1", "2"))
        view = self.play_action(client, type="wait")
        enemy = guard(view, "watchman")
        self.assertEqual(enemy["asset"], GUARD + CRIMSON)
        self.assertEqual(enemy["worn"][0]["asset"], SHIELD + CRIMSON)
        saved = checkpoint(self, client)
        issued, plain = (saved["items"][i] for i in ("20", "21"))
        self.assertEqual(issued["location"], {"Carried": 2})
        self.assertEqual(plain["spec"]["asset"], SHIELD)
        self.assertEqual(issued["spec"], {**plain["spec"], "asset": SHIELD + CRIMSON})
        self.assertEqual(issued["condition"], plain["condition"])
        self.assertEqual(issued["spec"]["equipment"]["armor"]["physical_reduction"], 2)

        view = self.play_action(client, type="use_ability", id="fixture_mana_bolt",
                                invocation={"aim": {"kind": "actor_target", "target": enemy["id"]},
                                            "weapon": {"kind": "default"}})
        self.assertTrue(any(row["item"].get("corpse", {}).get("asset") == GUARD + CRIMSON
                            for row in view["ground_items"]))
        self.assertEqual(issued_shield(view)["name"], "shield")
        view = self.play_action(client, type="move", direction="east")
        view = self.play_action(client, type="take", item=issued_shield(view)["id"])
        loot, = [row for row in view["inventory"] if row.get("asset") == SHIELD + CRIMSON]
        view = self.play_action(client, type="equip", item=loot["id"], slot=1)
        self.check_mixed(view)
        worn = checkpoint(self, client)["items"]["20"]
        self.assertEqual(worn["location"], {"Carried": 1})
        self.assertEqual(worn["spec"], issued["spec"])
        client.stop()
        server.stop(save=False)
        package.rename(package.with_name("retired-package"))
        self.server("--checkpoint-interval", 1, seed=None)
        resumed, current = self.client()
        view = observation(current)
        self.check_mixed(view)
        self.assertEqual(guard(view, "outrider")["asset"], guard_asset)
        self.assertEqual(guard(view, "outrider")["worn"][0]["asset"], plate_asset)
        item = next(row["id"] for row in view["inventory"] if row.get("asset") == SHIELD + CRIMSON)
        self.play_action(resumed, type="unequip", item=item)
        view = self.play_action(resumed, type="drop", item=item)
        self.assertEqual(issued_shield(view)["name"], "shield")
        self.assertFalse(view["self_appearance"].get("worn"))
        self.assertEqual(view["self_appearance"]["asset"], GUARD + ROYAL)
        dropped = checkpoint(self, resumed)["items"]["20"]
        self.assertIn("Ground", dropped["location"])
        self.assertEqual(dropped["spec"], issued["spec"])
        self.assertEqual(dropped["condition"], issued["condition"])

    @non_graphical
    def test_text_describes_only_visible_markings(self):
        self.server(scenario=livery_package(self))
        player, _ = self.adventure()
        watchman = self.say(player, "examine watchman")
        sentry = self.say(player, "examine sentry")
        self.assertIn("crimson with a lion", watchman)
        self.assertIn("shield (crimson with a lion)", watchman)
        self.assertIn("royal blue with a fleur-de-lis", sentry)
        for private in ASSIGNMENTS:
            self.assertNotIn(private, watchman + sentry)

    def test_native_ascii_distinguishes_lion_and_fleur_de_lis(self):
        self.server(scenario=livery_package(self))
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        frame = self.ascii_frame(window, lambda f: f["state"] is not None and not f["busy"]
                                 and f["palette"]["revision"] == 1)
        glyphs = {tile["glyph"] for tile in frame["map_tiles"] if tile["kind"] == "creature"}
        self.assertTrue({"L", "F"} <= glyphs, glyphs)
        self.assertEqual(guard(observation(frame), "watchman")["worn"][0]["asset"], SHIELD + CRIMSON)


if __name__ == "__main__":
    unittest.main()
