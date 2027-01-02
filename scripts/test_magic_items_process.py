"""Ordinary Text/native magic-item choices, exact charges and source-free work.

Backend contracts own outcome permutations. These witnesses own actual input,
paid-choice UI recovery, spectator presentation and one retained device plan.
"""
from rogue_item_table import resolve_item_recipes
from contextlib import closing
import json
import re
import shutil
import sqlite3
import subprocess
import unittest
import tomllib

from arena_matrix import toml_source
from checkpoint_payload import decode_checkpoint_payload, read_journal_entries, uncompact_history

from perceived_facts import item_name, perceived, perceptions, recorded, told
from process_harness import ProcessTestCase, ROOT, SPECTATOR_TOKEN, WIZARD_TOKEN, non_graphical, read_capture
from headless_frames import completed_state
from status_condition_package import checkpoint, actor_creature
from self_device_package import prepare as prepare_self_device
from nothing_catalog_package import prepare as prepare_imported_nothing
from light_catalog_package import prepare as prepare_imported_light
from drain_catalog_package import prepare as prepare_imported_drain
from first_contact_catalog_package import prepare as prepare_imported_first_contact
from torch_catalog_package import prepare as prepare_imported_torch
from haste_catalog_package import prepare as prepare_imported_haste
from growth_catalog_package import prepare as prepare_imported_growth
from hallucination_catalog_package import acquire_doses as acquire_hallucination_doses, prepare as prepare_imported_hallucination
import detection_process_package as detection
import polymorph_process_package as polymorph
from hallucination_package import FIRST_DISGUISE_TICKS, assert_sample as assert_hallucination_sample, initial_items as hallucination_initial_items
from utility_potions_package import condition as hallucination_condition, deadline as hallucination_deadline, inventory_item as hallucination_item


def observation(frame):
    return frame["state"]["observation"]


def interactions(frame):
    return observation(frame)["interactions"]


def items(frame, category):
    return [row for row in observation(frame)["inventory"] if row["class"] == category]


def charges(frame, item):
    return next(row["charges"] for row in interactions(frame)["inventory"] if row["item"] == item)


def settled(frame):
    view = observation(frame)
    return (view["ready"] and not frame["intentions"]
            and view["combat"]["preparation_remaining"] is None
            and int(view["combat"]["recovery_remaining"]) == 0)


POLYMORPH_CHANGE_CUE = "You see a figure change shape."
POLYMORPH_CHANGE = perceived("figure_changed")


def told_outcomes(client, start):
    for raw in client.transcript[start:]:
        if not raw.startswith("{"):
            continue
        message = json.loads(raw).get("message") or {}
        body = (message.get("update") or {}).get("body") or {}
        if body.get("type") != "outcome":
            continue
        yield from told(body["facts"]["facts"])


def saved_room_lighting(test, actor):
    test.assertIsNone(test.request(actor, {"type": "save"})["error"])
    with closing(sqlite3.connect(test.save)) as db:
        data = json.loads(decode_checkpoint_payload(db.execute("SELECT payload FROM checkpoint").fetchone()[0]))
    worlds = data["shared"]["worlds"]
    geometry = worlds["instances"][data["game"]["world"]]["geometry"]
    return worlds["geometry"][geometry].get("lighting", {}).get("1", {"default": True})


class MagicItemProcesses(ProcessTestCase):
    graphical = True

    def snapshot(self, client):
        frame = self.request(client, {"type": "snapshot"})
        self.assertIsNone(frame["error"])
        return frame

    def package(self, *, peer=False):
        package = self.directory / "magic-items"
        shutil.copytree(ROOT / "scenarios/tests/magic-items", package)
        if peer:
            # A real externally controlled peer holds a finite preparation boundary.
            with (package / "regions/1.toml").open("a", encoding="utf-8") as output:
                output.write('''
actors = [{ id = 2, at = [1, 3, 0], turn_ticks = 100, controller = "external", creature = { species = "figure", name = "partner", corpse_identity = "item.corpse.fixture.partner", faction = "neutral", binding = "intellect", starting_skills = ["deception", "persuasion"], restoration = "choose_again", nutrition = { kind = "exempt" }, hit_dice = [{ source = "racial", purchases = [] }] } }]
''')
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
        return package

    @non_graphical
    def test_public_gauge_is_not_an_identify_target(self):
        package = self.package()
        manifest_path = package / "scenario.toml"
        manifest = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        manifest["archetypes"]["identify"]["readable"]["identify"] = ["tool"]
        manifest["archetypes"].update({
            "gauge": {"name": "brass gauge", "identity": "item.tool.brass-gauge", "class": "tool"},
            "needle": {"name": "deciphering needle", "identity": "item.tool.deciphering-needle",
                       "class": "tool", "magical": True, "appearance_pool": "needles"},
        })
        manifest["appearance_pools"]["needles"] = {"appearances": [{"name": "sealed tool"}]}
        manifest_path.write_text(toml_source(manifest), encoding="utf-8")
        region_path = package / "regions/1.toml"
        region = tomllib.loads(region_path.read_text(encoding="utf-8"))
        for occurrence, archetype in zip((90, 91), ("gauge", "needle"), strict=True):
            region["items"].append({"id": occurrence, "at": [1, 2, 0], "archetype": archetype})
        region_path.write_text(toml_source(region), encoding="utf-8")
        checked = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                 capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        server = self.server("--checkpoint-interval", 0, scenario=package)
        player, initial = self.client()
        ground = {row["item"]["name"]: row["item"] for row in observation(initial)["ground_items"]}
        gauge, mystery = (ground[name] for name in ("brass gauge", "sealed tool"))
        self.assertEqual((gauge["identified"], mystery["identified"]), (True, False))
        scroll, = [item for item in ground.values() if item["class"] == "scroll"]
        for thing in (gauge, mystery, scroll):
            move = self.act(player, {"type": "take", "item": thing["id"], "quantity": "1"})
            self.assertIsNone(move["error"], move["error"])
        carried = self.snapshot(player)
        plain = next(thing for thing in items(carried, "tool") if thing["identified"])
        hidden = next(thing for thing in items(carried, "tool") if not thing["identified"])
        paid, = items(carried, "scroll")
        read = self.act(player, {"type": "read", "item": paid["id"]})
        self.assertIsNone(read["error"], read["error"])
        active = self.snapshot(player)
        pending = interactions(active)["identification"]
        self.assertIsNotNone(pending, "choice must follow actual paid reading")
        self.assertEqual(pending["classes"], ["tool"])
        labels = {plain["id"]: plain["name"], hidden["id"]: hidden["name"]}
        offered = [labels[item] for item in pending["items"]]
        self.assertEqual(offered, ["sealed tool"], "only the item with a learnable fact ought to be offered")
        denied = self.act(player, {"type": "identify", "choice": pending["choice"], "item": plain["id"]})
        self.assertIsNotNone(denied["error"])
        intact = self.snapshot(player)
        self.assertEqual(interactions(intact)["identification"], pending)
        result = self.act(player, {"type": "identify", "choice": pending["choice"], "item": hidden["id"]})
        self.assertIsNone(result["error"], result["error"])
        settled = self.snapshot(player)
        self.assertIsNone(interactions(settled)["identification"])
        learned, = [thing for thing in items(settled, "tool") if thing["id"] == hidden["id"]]
        self.assertEqual((learned["identified"], learned["name"]), (True, "deciphering needle"))
        self.assertEqual(observation(active)["tick"], observation(settled)["tick"])
        self.flush_save(actor=1)
        player.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)

        self.server("--checkpoint-interval", 0, seed=None)
        _, restored = self.client()
        self.assertIsNone(interactions(restored)["identification"])
        self.assertEqual(observation(restored)["tick"], observation(settled)["tick"])
        self.assertEqual(
            [(row["id"], row["name"], row["identified"]) for row in items(restored, "tool")],
            [(row["id"], row["name"], row["identified"]) for row in items(settled, "tool")],
        )


    @non_graphical
    def test_speed_five_walks_in_72_ticks(self):
        package = self.package()
        path = package / "scenario.toml"
        manifest = tomllib.loads(path.read_text(encoding="utf-8"))
        manifest["creatures"]["species"]["figure"]["attributes"]["speed"] = 5
        manifest["characters"][0]["turn_ticks"] = 100
        path.write_text(toml_source(manifest), encoding="utf-8")
        checked = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                 capture_output=True, text=True, timeout=30)
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        self.server(scenario=package)
        player, start = self.client()
        moved = self.act(player, {"type": "move", "direction": "east"})
        self.assertIsNone(moved["error"])
        self.assertEqual(int(observation(moved)["tick"]) - int(observation(start)["tick"]), 72)

    def starting_wand_package(self, *, peer=False):
        package = self.package(peer=peer)
        path = package / "scenario.toml"
        manifest = tomllib.loads(path.read_text(encoding="utf-8"))
        manifest["characters"][0]["loadout"] = [{"archetype": "ember", "quantity": 1}]
        path.write_text(toml_source(manifest), encoding="utf-8")
        checked = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                 capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        return package

    @non_graphical
    def test_starting_item_facts_are_private_instance_knowledge_and_replay(self):
        package = self.starting_wand_package()
        game = self.server("--checkpoint-interval", 0, scenario=package)
        player, initial = self.client()
        starter, = items(initial, "wand")
        self.assertTrue(starter["identified"], "the first frame knows the starting identity")
        self.assertEqual(charges(initial, starter["id"]), 3)

        ground = next(row["item"] for row in observation(initial)["ground_items"]
                      if row["item"]["class"] == "wand")
        self.assertTrue(ground["identified"], "type knowledge extends to copies")
        taken = self.act(player, {"type": "take", "item": ground["id"], "quantity": None})
        self.assertIsNone(taken["error"])
        carried = self.snapshot(player)
        known, unknown = sorted((charges(carried, item["id"]) for item in items(carried, "wand")),
                                key=lambda n: n is None)
        self.assertEqual((known, unknown), (3, None), "fresh copies do not inherit charge facts")
        unexamined, = [item for item in items(carried, "wand")
                       if charges(carried, item["id"]) is None]
        scroll = next(row["item"] for row in observation(carried)["ground_items"]
                      if row["item"]["class"] == "scroll")
        taken = self.act(player, {"type": "take", "item": scroll["id"], "quantity": "1"})
        self.assertIsNone(taken["error"])
        inventory_scroll, = items(taken, "scroll")
        read = self.act(player, {"type": "read", "item": inventory_scroll["id"]})
        self.assertIsNone(read["error"])
        pending = interactions(self.snapshot(player))["identification"]
        self.assertEqual(pending["items"], [unexamined["id"]],
                         "fully known starting gear is not offered")
        cancelled = self.act(player, {"type": "identify", "choice": pending["choice"], "item": None})
        self.assertIsNone(cancelled["error"])
        self.flush_save()
        player.stop(save=False)
        game.stop(save=False)
        self.server("--checkpoint-interval", 0, seed=None)
        _, reopened = self.client()
        restored = [item for item in items(reopened, "wand") if item["identified"]]
        self.assertEqual(len(restored), 2)
        self.assertCountEqual([charges(reopened, item["id"]) for item in restored], [3, None])

    @non_graphical
    def test_returned_device_can_be_reidentified_without_any_other_actor_using_it(self):
        package = self.starting_wand_package()
        game = self.server("--checkpoint-interval", 0, scenario=package)
        player, initial = self.client()
        device, = items(initial, "wand")
        target = device["id"]
        self.assertEqual(charges(initial, target), 3)
        scroll, = [row["item"]["id"] for row in observation(initial)["ground_items"]
                   if row["item"]["class"] == "scroll"]
        for action in ({"type": "take", "item": scroll, "quantity": "1"},
                       {"type": "drop", "item": target},
                       {"type": "take", "item": target}):
            self.assertIsNone(self.act(player, action)["error"])
        returned = self.snapshot(player)
        self.assertIsNone(charges(returned, target))
        self.assertEqual(observation(returned)["remembered_charge_facts"],
                         [{"item": target, "charges": 3}])
        spectator, followed = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertIsNone(charges(followed, target))
        self.assertNotIn("remembered_charge_facts", observation(followed))
        inventory_scroll, = items(returned, "scroll")
        self.assertIsNone(self.act(player, {"type": "read", "item": inventory_scroll["id"]})["error"])
        self.flush_save()
        spectator.stop(save=False)
        player.stop(save=False)
        game.stop(save=False)
        shutil.rmtree(package)

        self.server("--checkpoint-interval", 0, seed=None)
        player, waiting = self.client()
        pending = interactions(waiting)["identification"]
        self.assertEqual(pending["items"], [target])
        self.assertIsNone(charges(waiting, target))
        self.assertIsNone(self.act(player, {"type": "identify", "choice": pending["choice"],
                                           "item": target})["error"])
        result = self.snapshot(player)
        self.assertEqual(charges(result, target), 3)
        self.assertIsNone(interactions(result)["identification"])
        self.assertEqual(observation(result)["tick"], observation(waiting)["tick"])


    @non_graphical
    def test_returned_known_empty_wand_does_not_waste_identify(self):
        package = self.starting_wand_package()
        server = self.server("--checkpoint-interval", 0, scenario=package)
        player, initial = self.client()
        device, = items(initial, "wand")
        known = device["id"]
        ground = [row["item"] for row in observation(initial)["ground_items"]]
        twin = next(item["id"] for item in ground if item["class"] == "wand")
        scroll = next(item["id"] for item in ground if item["class"] == "scroll")
        for item in (twin, scroll):
            self.assertIsNone(self.act(player, {"type": "take", "item": item, "quantity": "1"})["error"])
        for remaining in (2, 1, 0):
            spent = self.recorded_action(player, {"type": "zap", "item": known,
                                                  "aim": {"kind": "direction", "direction": "east"}})
            self.assertEqual(charges(spent, known), remaining)
            self.assertIsNone(charges(spent, twin))
        self.assertIsNone(self.act(player, {"type": "drop", "item": known})["error"])
        self.assertIsNone(self.act(player, {"type": "take", "item": known})["error"])
        recalled = self.snapshot(player)
        self.assertEqual(observation(recalled)["remembered_charge_facts"],
                         [{"item": known, "charges": 0}])
        witness, viewed = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertNotIn("remembered_charge_facts", observation(viewed))
        witness.stop(save=False)
        carried_scroll, = items(recalled, "scroll")
        self.assertIsNone(self.act(player, {"type": "read", "item": carried_scroll["id"]})["error"])
        self.flush_save()
        player.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)

        self.server("--checkpoint-interval", 0, seed=None)
        player, waiting = self.client()
        choice = interactions(waiting)["identification"]
        self.assertEqual(choice["items"], [twin], "the returned known zero teaches nothing")
        self.assertEqual(charges(waiting, known), 0)
        self.assertIsNone(charges(waiting, twin))
        refused = self.act(player, {"type": "identify", "choice": choice["choice"], "item": known})
        self.assertIsNotNone(refused["error"])
        self.assertEqual(interactions(self.snapshot(player))["identification"], choice)
        carried = {item["id"]: item for item in items(waiting, "wand")}
        self.assertEqual(carried[known]["name"], carried[twin]["name"])
        noun = carried[twin]["name"]
        player.stop(save=False)
        probe, _ = self.client(observe=True)
        text, _ = self.text_client()
        self.assertIn("not an available identification choice", text.command(f"identify #{known}"))
        self.assertEqual(interactions(self.snapshot(probe))["identification"], choice)
        resolved = text.command(f"identify {noun}")
        self.assertIn("You identify the ", resolved)
        self.assertNotIn("Which item?", resolved)
        result = self.snapshot(probe)
        self.assertIsNone(interactions(result)["identification"])
        self.assertEqual(charges(result, known), 0)
        self.assertEqual(charges(result, twin), 3)
        self.assertEqual(observation(result)["tick"], observation(waiting)["tick"])

    @non_graphical
    def test_rogue_starting_equipped_gear_discloses_actual_enchantments_and_condition(self):
        self.server(scenario="rogue")
        _, initial = self.client()
        mace, = [item for item in items(initial, "weapon")
                 if item["identity"] == "item.weapon.mace"]
        armor, = items(initial, "armor")
        bow, = [item for item in items(initial, "weapon")
                if item["identity"] == "item.weapon.shortbow"]
        self.assertEqual(bow["knowledge"]["buc"], "item.buc.uncursed")
        self.assertEqual((bow["knowledge"]["enchantments"]["hit"],
                          bow["knowledge"]["enchantments"]["damage"]), (1, 0))
        self.assertEqual(mace["knowledge"]["buc"], "item.buc.uncursed")
        self.assertEqual((mace["knowledge"]["enchantments"]["hit"],
                          mace["knowledge"]["enchantments"]["damage"]), (1, 1))
        self.assertEqual(armor["knowledge"]["buc"], "item.buc.uncursed")
        self.assertEqual(armor["knowledge"]["condition"]["corrosion"], 0)
        self.assertEqual(armor["knowledge"]["condition"]["armor_deterioration"], 0)
        self.assertEqual(armor["knowledge"]["condition"]["protected"], False)
        carried = {row["item"]: row for row in interactions(initial)["inventory"]}
        self.assertIsNotNone(carried[mace["id"]]["equipped_slot"])
        self.assertIsNotNone(carried[armor["id"]]["equipped_slot"])

    @non_graphical
    def test_first_dungeon_region_carried_blade_is_identified_from_first_frame(self):
        game = self.server("--checkpoint-interval", 0, scenario="first-dungeon")
        player, initial = self.client()

        def starter_facts(frame):
            blade, = items(frame, "weapon")
            self.assertTrue(blade["identified"], "region-carried gear is also starting gear")
            self.assertEqual(blade["identity"], "item.weapon.delver-blade")
            self.assertEqual(blade["knowledge"]["buc"], "item.buc.uncursed")
            self.assertEqual(blade["knowledge"]["enchantments"]["damage"], 0)
            carried = {row["item"]: row for row in interactions(frame)["inventory"]}
            self.assertEqual(carried[blade["id"]]["equipped_slot"], 0)

        starter_facts(initial)
        self.assertIsNone(self.act(player, {"type": "wait"})["error"])
        self.flush_save()
        player.stop(save=False)
        game.stop(save=False)
        self.server("--checkpoint-interval", 0, seed=None)
        _, reopened = self.client()
        starter_facts(reopened)

    def advance(self, subject, peers, predicate=settled):
        for _ in range(24):
            current = self.snapshot(subject)
            if predicate(current):
                return current
            for peer in peers:
                frame = self.snapshot(peer)
                if frame["readiness"]["admission"] and observation(frame)["ready"]:
                    self.assertIsNone(self.act(peer, {"type": "wait"})["error"])
        self.fail("Magic item fixture did not reach its bounded ordinary decision: " + repr(current))

    def collect(self, subject, initial, peers=()):
        for ground in observation(initial)["ground_items"]:
            taken = self.act(subject, {"type": "take", "item": ground["item"]["id"], "quantity": None})
            self.assertIsNone(taken["error"])
            self.advance(subject, peers)
        return self.snapshot(subject)

    @non_graphical
    def test_adventure_groups_named_wands_without_sharing_charge_knowledge(self):
        package = self.package()
        region_path = package / "regions/1.toml"
        region = tomllib.loads(region_path.read_text(encoding="utf-8"))
        region["items"].append({"id": 32, "at": [1, 2, 0], "archetype": "ember"})
        region_path.write_text(toml_source(region), encoding="utf-8")
        validated = subprocess.run(
            [self.bin / ("tor-scenario" + self.suffix), "validate", package],
            capture_output=True, text=True, encoding="utf-8", timeout=30,
        )
        self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
        self.server("--checkpoint-interval", 0, scenario=package)
        player, first = self.client()
        full = self.collect(player, first)
        wands = items(full, "wand")
        self.assertEqual(len(wands), 3)
        self.assertEqual(len({wand["id"] for wand in wands}), 3)
        for wand in wands[:2]:
            scroll, = items(self.snapshot(player), "scroll")
            read = self.act(player, {"type": "read", "item": scroll["id"]})
            self.assertIsNone(read["error"])
            pending = interactions(read)["identification"]
            self.assertIn(wand["id"], pending["items"])
            learned = self.act(player, {
                "type": "identify", "choice": pending["choice"], "item": wand["id"],
            })
            self.assertIsNone(learned["error"])
            self.assertEqual(charges(learned, wand["id"]), 3)
            self.assertIsNone(charges(learned, wands[2]["id"]))

        player.stop(save=False)
        text, _ = self.adventure()
        inventory = self.say(text, "inventory")
        plain = "the wand of embers"
        known = f"{plain} [last known charges: 3]"

        def choice_number(client, command, label):
            prompt = self.say(client, command)
            question, = [line for line in prompt.splitlines() if line.startswith("Which do you mean, ")]
            labels = question.removeprefix("Which do you mean, ").removesuffix("?").split(" or ")
            self.assertCountEqual(labels, [plain, known])
            return str(labels.index(label) + 1)

        unknown_option = choice_number(text, "drop wand of embers", plain)
        self.assertIn("You drop", self.say(text, unknown_option))
        text.stop(save=False)

        player, after_choice = self.client()
        self.assertCountEqual([wand["id"] for wand in items(after_choice, "wand")],
                              [wand["id"] for wand in wands[:2]])
        for wand in wands[:2]:
            self.assertIsNone(self.act(player, {"type": "drop", "item": wand["id"]})["error"])
        spectator, watched = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertEqual(len([row for row in observation(watched)["ground_items"]
                              if row["item"]["class"] == "wand"]), 3)
        self.assertNotIn("remembered_charge_facts", observation(watched))
        spectator.stop(save=False)
        player.stop(save=False)

        text, _ = self.adventure()
        floor = self.say(text, "look")
        known_option = choice_number(text, "take wand of embers", known)
        self.assertIn("You pick up", self.say(text, known_option))
        text.stop(save=False)
        player, picked_up = self.client()
        carried, = items(picked_up, "wand")
        self.assertIn(carried["id"], {wand["id"] for wand in wands[:2]})
        # The label uses the character's remembered count, not the action offer.
        self.assertIn({"item": carried["id"], "charges": 3},
                      observation(picked_up)["remembered_charge_facts"])
        player.stop(save=False)

        for surface, body in (("inventory", inventory), ("floor", floor)):
            with self.subTest(surface=surface):
                self.assertIn("two wands of embers [last known charges: 3]", body.lower())
                self.assertIn("a wand of embers", body.lower())
                self.assertEqual(body.count("[last known charges: 3]"), 1)

    @non_graphical
    def test_adventure_inventory_reports_disclosed_wand_charges(self):
        self.check_adventure_inventory_reports_disclosed_wand_charges(3)

    @non_graphical
    def test_adventure_inventory_reports_disclosed_zero_after_paid_use(self):
        self.check_adventure_inventory_reports_disclosed_wand_charges(0)

    def check_adventure_inventory_reports_disclosed_wand_charges(self, count):
        server = self.server("--checkpoint-interval", 0, scenario=self.package())
        player, first = self.client()
        carried = self.collect(player, first)
        wand, other = items(carried, "wand")
        scroll, = items(carried, "scroll")
        pending_frame = self.act(player, {"type": "read", "item": scroll["id"]})
        self.assertIsNone(pending_frame["error"])
        pending = interactions(pending_frame)["identification"]
        self.assertCountEqual(pending["items"], [wand["id"], other["id"]])
        learned = self.act(player, {"type": "identify", "choice": pending["choice"], "item": wand["id"]})
        self.assertIsNone(learned["error"])
        self.assertEqual(charges(learned, wand["id"]), 3)
        self.assertIsNone(charges(learned, other["id"]))
        for remaining in range(2, count - 1, -1):
            self.recorded_action(player, {"type": "zap", "item": wand["id"],
                                          "aim": {"kind": "direction", "direction": "east"}})
            self.assertEqual(charges(self.snapshot(player), wand["id"]), remaining)
        dropped = self.act(player, {"type": "drop", "item": wand["id"]})
        self.assertIsNone(dropped["error"])
        self.assertTrue(any(row["item"]["id"] == wand["id"]
                            for row in observation(dropped)["ground_items"]))
        spectator, watched = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertTrue(any(row["item"]["class"] == "wand"
                            for row in observation(watched)["ground_items"]))
        self.assertNotIn("remembered_charge_facts", observation(watched))
        spectator.stop(save=False)
        player.stop(save=False)

        text, _ = self.adventure()
        floor = self.say(text, "look")
        self.assertIn(f"wand of embers [last known charges: {count}]", floor)
        self.assertIn("You pick up ", self.say(text, "take wand of embers"))
        report = self.say(text, "inventory")
        self.assertIn(f"a wand of embers [last known charges: {count}]", report)
        self.assertIn("and a wand of embers", report)
        self.assertEqual(report.count(f"[last known charges: {count}]"), 1)
        self.assertNotIn(f"has {count} charges", report)
        text.stop(save=False)
        server.stop(save=False)

    def check_named_charge_receipts(self, adventure):
        scenario = self.package()
        server = self.server("--checkpoint-interval", 1, scenario=scenario)
        player, first = self.client()
        full = self.collect(player, first)
        known, twin = items(full, "wand")
        scroll, = items(full, "scroll")
        pending = interactions(self.act(player, {"type": "read", "item": scroll["id"]}))["identification"]
        learned = self.act(player, {"type": "identify", "choice": pending["choice"], "item": known["id"]})
        self.assertEqual(charges(learned, known["id"]), 3)
        self.assertIsNone(charges(learned, twin["id"]))
        self.assertIsNone(self.act(player, {"type": "drop", "item": twin["id"]})["error"])
        player.stop(save=False)
        probe, _ = self.client(SPECTATOR_TOKEN, observe=True)
        out_start = len(probe.transcript)
        text, _ = self.adventure() if adventure else self.text_client()
        send = (lambda line: self.say(text, line)) if adventure else text.command
        unknown = send("take wand of embers")
        self.assertIn("You pick up", unknown)
        self.assertNotIn("charges:", unknown)
        if adventure:
            text.stop(save=False)
            player, _ = self.client()
            self.assertIsNone(self.act(player, {"type": "drop", "item": known["id"]})["error"])
            player.stop(save=False)
            text, _ = self.adventure()
            send = lambda line: self.say(text, line)
            dropped = None
        else:
            dropped = send("drop #" + known["id"])
            self.assertIn("You drop", dropped)
        floor = send("look")
        self.assertIn("[last known charges: 3]", floor)
        taken = send("take wand of embers")
        self.assertIn("You pick up", taken)
        self.snapshot(probe)
        actions = []
        for raw in probe.transcript[out_start:]:
            if not raw.startswith("{"):
                continue
            message = json.loads(raw).get("message") or {}
            body = (message.get("update") or {}).get("body") or {}
            event = (body.get("event") or {}).get("content", {}).get("event", {})
            if body.get("type") == "outcome" and event.get("type") in ("taken","dropped","batch_transferred"):
                self.assertNotIn("charges", json.dumps(body))
                actions.append(event.get("type"))
        self.assertEqual(actions, ["taken", "dropped", "taken"])
        hist_rows = [entry for entry in self.snapshot(probe)["history"]
                     if (entry["content"].get("event") or {}).get("type") in ("dropped", "taken")]
        last_three = hist_rows[-3:]
        self.assertEqual([entry["content"]["event"]["type"] for entry in last_three], actions)
        self.assertTrue(all(not entry.get("facts") for entry in last_three))
        text.stop(save=False)
        probe.stop(save=False)
        player, reopened_live = self.client()
        remembered = [{"item": known["id"], "charges": 3}]

        def assert_uncertain_wands(frame):
            self.assertIsNone(charges(frame, known["id"]))
            self.assertIsNone(charges(frame, twin["id"]))
            self.assertEqual(observation(frame)["remembered_charge_facts"], remembered)

        # Reacquiring a device does not reveal whether anyone spent a charge
        # while it was out of the character's custody. A paid use from an
        # uncertain balance must change the device without revealing the total.
        assert_uncertain_wands(reopened_live)
        before_payment = checkpoint(self, player)
        paid = self.recorded_action(player, {"type": "zap", "item": known["id"],
                                              "aim": {"kind": "direction", "direction": "east"}})
        assert_uncertain_wands(paid)
        after_payment = checkpoint(self, player)
        self.assertEqual([before_payment["items"][str(i)]["charges"] for i in (30, 31)], [3, 3])
        self.assertEqual(sorted(after_payment["items"][str(i)]["charges"] for i in (30, 31)), [2, 3])
        self.flush_save()
        player.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(scenario)
        restart = self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        player, reopened = self.client()
        assert_uncertain_wands(reopened)
        original_entries = {entry["id"]:entry for entry in reopened["history"]}
        owner_lines = []
        for entry in last_three:
            owner_entry = dict(original_entries[entry["id"]])
            owner_lines.append(owner_entry.pop("facts"))
            self.assertEqual(owner_entry, entry)
        self.assertEqual(owner_lines, [
            [{"kind": kind, "item": item_name("wand of embers", **known_charges), "quantity": "1"}]
            for kind, known_charges in (("item_taken", {}), ("item_dropped", {"last_known_charges": 3}),
                                        ("item_taken", {"last_known_charges": 3}))
        ])
        identification, = perceptions(recorded(reopened["history"]), "identified")
        self.assertEqual(identification["item"], item_name("wand of embers", last_known_charges=3))
        player.stop(save=False)
        restart.stop(save=False)
        pickup = next(line for line in taken.splitlines() if line.startswith("You pick up "))
        drop = None if dropped is None else next(line for line in dropped.splitlines() if line.startswith("You drop "))
        self.assertIn("[last known charges: 3]", pickup)
        if drop is not None:
            self.assertIn("[last known charges: 3]", drop)

    @non_graphical
    def test_owner_receives_known_zero_but_spectator_never_does(self):
        self.server("--checkpoint-interval", 0, scenario=self.package())
        player, first = self.client()
        peer, _ = self.client(SPECTATOR_TOKEN, observe=True)
        full = self.collect(player, first)
        known, twin = items(full, "wand")
        scroll, = items(full, "scroll")
        pending = interactions(self.act(player, {"type": "read", "item": scroll["id"]}))["identification"]
        self.assertIsNone(self.act(player, {"type": "identify", "choice": pending["choice"],
                                             "item": known["id"]})["error"])
        self.snapshot(peer)
        own_at, peer_at = len(player.transcript), len(peer.transcript)
        for count in (2, 1, 0):
            paid = self.recorded_action(player, {"type": "zap", "item": known["id"],
                                                 "aim": {"kind": "direction", "direction": "east"}})
            self.assertEqual(charges(paid, known["id"]), count)
        self.assertIsNone(charges(paid, twin["id"]))
        self.snapshot(peer)  # Consume the preparation outcomes before the transfer outcomes.
        self.assertIsNone(self.act(player, {"type": "drop", "item": known["id"]})["error"])
        self.assertIsNone(self.act(player, {"type": "take", "item": known["id"]})["error"])
        self.snapshot(peer)
        self.snapshot(player)

        def item_receipts(client, start):
            result = []
            for raw in client.transcript[start:]:
                if not raw.startswith("{"):
                    continue
                message = json.loads(raw).get("message") or {}
                body = (message.get("update") or {}).get("body") or {}
                if body.get("type") != "outcome":
                    continue
                for fact in body["facts"]["facts"]:
                    if fact.get("kind") == "own_action" and fact["event"].get("type") in ("item_started", "dropped", "taken"):
                        result.append((message, fact["event"]["type"],
                                       (fact["name"] or {}).get("last_known_charges")))
            return result
        owner_messages = item_receipts(player, own_at)
        starts = [("item_started", count) for count in (3, 2, 1)]
        self.assertEqual([row[1:] for row in owner_messages], starts + [("dropped", 0), ("taken", 0)])
        self.assertEqual([row[1:] for row in item_receipts(peer, peer_at)],
                         [("item_started", None)] * 3 + [("dropped", None), ("taken", None)])
        self.known_zero_pickup_sample = owner_messages[-1][0]

    @staticmethod
    def item_work_phases(client, start, work):
        phases = []
        for raw in client.transcript[start:]:
            if not raw.startswith("{"):
                continue
            message = json.loads(raw).get("message") or {}
            body = (message.get("update") or {}).get("body") or {}
            if body.get("type") != "outcome":
                continue
            for fact in body["facts"]["facts"]:
                if fact["kind"] == "own_action":
                    event = fact["event"]
                    if event["type"] == "item_started" and event["action"]["type"] == work:
                        phases.append(("start", fact["name"]))
                elif fact["kind"] == "item_completed" and fact["work"] == work:
                    phases.append(("completion", fact["name"]))
        return phases

    @non_graphical
    def test_paid_last_zap_retains_its_start_count_separate_from_settlement(self):
        package = self.package()
        server = self.server("--checkpoint-interval", 0, scenario=package)
        player, initial = self.client()
        carried = self.collect(player, initial)
        known, twin = items(carried, "wand")
        scroll, = items(carried, "scroll")
        pending = interactions(self.act(player, {"type": "read", "item": scroll["id"]}))["identification"]
        self.assertIsNone(self.act(player, {"type": "identify", "choice": pending["choice"],
                                             "item": known["id"]})["error"])
        action = {"type": "zap", "item": known["id"], "aim": {"kind": "direction", "direction": "east"}}
        for remaining in (2, 1):
            paid = self.recorded_action(player, action)
            self.assertEqual(charges(paid, known["id"]), remaining)
        self.assertIsNone(charges(paid, twin["id"]))

        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        marks = len(player.transcript), len(spectator.transcript)
        settled = self.recorded_action(player, action)
        self.snapshot(spectator)
        self.assertEqual(charges(settled, known["id"]), 0)
        self.assertIsNone(charges(settled, twin["id"]))

        own = self.item_work_phases(player, marks[0], "zap")
        observed = self.item_work_phases(spectator, marks[1], "zap")

        def begun_wand_rows(frame):
            rows = [entry for entry in frame["history"]
                    if (entry["content"].get("event") or {}).get("type") == "item_started"
                    and entry["content"]["event"]["action"]["type"] == "zap"]
            return sorted(rows, key=lambda entry: int(entry["tick"]))

        history = begun_wand_rows(self.snapshot(player))
        public = begun_wand_rows(self.snapshot(spectator))
        self.assertEqual(len(history), 3)
        self.assertEqual([entry["id"] for entry in history], [entry["id"] for entry in public])
        self.assertTrue(all("last_known_charges" not in str(entry.get("facts", []))
                            for entry in public))
        self.flush_save()
        player.stop(save=False)
        spectator.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)

        self.server("--checkpoint-interval", 0, seed=None)
        _, reopened = self.client()
        self.assertEqual(begun_wand_rows(reopened), history)
        self.assertEqual(charges(reopened, known["id"]), 0)
        self.assertIsNone(charges(reopened, twin["id"]))
        with self.subTest(surface="history"):
            for row, count in zip(history, (3, 2, 1), strict=True):
                self.assertEqual(row["facts"][0]["item"]["last_known_charges"], count)

        self.assertEqual([phase for phase, _ in own], ["start", "completion"])
        self.assertEqual([phase for phase, _ in observed], ["start", "completion"])
        self.assertEqual(own[0][1]["text"], "wand of embers")
        self.assertEqual(observed[0][1]["text"], "wand of embers")
        self.assertIsNone(observed[0][1].get("last_known_charges"))
        self.assertEqual(own[0][1].get("last_known_charges"), 1,
                         "the paid start should retain the character's count before the charge is spent")
        self.assertEqual(own[1][1], "wand of embers [last known charges: 1]",
                         "completion must keep the count from the committed start, not settlement zero")
        self.assertEqual(observed[1][1], "wand of embers",
                         "the same-PC spectator must not see the owner's committed count")

    @non_graphical
    def test_consumed_reading_keeps_the_prepared_operands_disclosed_name(self):
        self.server("--checkpoint-interval", 0, scenario=self.package())
        player, initial = self.client()
        ground, = [row["item"] for row in observation(initial)["ground_items"]
                   if row["item"]["class"] == "scroll"]
        self.assertIsNone(self.act(player, {"type": "take", "item": ground["id"], "quantity": "1"})["error"])
        before = self.snapshot(player)
        scroll, = items(before, "scroll")
        self.assertEqual(scroll["quantity"], "1")
        self.assertFalse(scroll["identified"])
        start = len(player.transcript)
        used = self.recorded_action(player, {"type": "read", "item": scroll["id"]})
        self.assertEqual(items(used, "scroll"), [])
        receipts = self.item_work_phases(player, start, "read")
        self.assertEqual([phase for phase, _ in receipts], ["start", "completion"])
        self.assertEqual((receipts[0][1] or {}).get("text"), scroll["name"],
                         "the consumed scroll must still have its apparent name at start")
        self.assertEqual(receipts[1][1], scroll["name"])

    @non_graphical
    def test_read_starts_use_the_prepared_name_even_when_the_stack_survives(self):
        package = self.package()
        server = self.server("--checkpoint-interval", 0, scenario=package)
        owner, initial = self.client()
        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        ground, = [entry["item"] for entry in observation(initial)["ground_items"]
                   if entry["item"]["class"] == "scroll"]
        carried = self.recorded_action(owner, {"type": "take", "item": ground["id"], "quantity": None})
        apparent = ground["name"]
        identity = "scroll of identify wand"
        self.assertNotEqual(apparent, identity)
        phases = []
        spectator_phases = []
        for remaining in (2, 1, 0):
            before, = items(carried, "scroll")
            expected_name = apparent if remaining == 2 else identity
            self.assertEqual(before["name"], expected_name)
            self.assertEqual(before["identified"], remaining != 2)
            owner_start, spectator_start = len(owner.transcript), len(spectator.transcript)
            used = self.recorded_action(owner, {"type": "read", "item": before["id"]})
            self.snapshot(spectator)
            phases.append(self.item_work_phases(owner, owner_start, "read"))
            spectator_phases.append(self.item_work_phases(spectator, spectator_start, "read"))
            if remaining:
                after, = items(used, "scroll")
                self.assertEqual((after["id"], after["quantity"], after["identified"], after["name"]),
                                 (before["id"], str(remaining), True, identity))
            else:
                self.assertEqual(items(used, "scroll"), [])
            choice = interactions(used)["identification"]
            self.assertIsNone(self.act(owner, {"type": "identify", "choice": choice["choice"],
                                               "item": None})["error"])
            carried = self.advance(owner, ())

        def started_reads(state):
            rows = [row for row in state["history"]
                    if (row["content"].get("event") or {}).get("type") == "item_started"
                    and row["content"]["event"]["action"]["type"] == "read"]
            return sorted(rows, key=lambda row: int(row["tick"]))

        history = started_reads(self.snapshot(owner))
        public = started_reads(self.snapshot(spectator))
        self.assertEqual(len(history), 3)
        self.assertEqual([row["id"] for row in history], [row["id"] for row in public])
        self.flush_save()
        owner.stop(save=False)
        spectator.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 0, seed=None)
        _, reopened = self.client()
        self.assertEqual(started_reads(reopened), history)
        self.assertEqual(items(reopened, "scroll"), [])

        recognition = perceived("recognized", name=identity)
        self.assertEqual(recorded(history).count(recognition), 1)
        for ordinal, expected in enumerate((apparent, identity, identity)):
            for audience, observed in (("controller", phases), ("spectator", spectator_phases)):
                with self.subTest(surface="live", reader=audience, ordinal=ordinal):
                    steps = observed[ordinal]
                    self.assertEqual([phase for phase, _ in steps], ["start", "completion"])
                    self.assertEqual((steps[0][1] or {}).get("text"), expected)
                    self.assertEqual(steps[1][1], expected)
            with self.subTest(surface="history", ordinal=ordinal):
                started = history[ordinal]["facts"][0]
                self.assertEqual((started["kind"], started["item"]["text"]), ("item_started", expected))

    @non_graphical
    def test_reader_identity_is_not_used_for_other_pcs_consumed_scroll(self):
        package = self.package(peer=True)
        region_file = package / "regions/1.toml"
        region_file.write_text(region_file.read_text().replace("turn_ticks = 100", "turn_ticks = 1000"),
                               encoding="utf-8")
        checked = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                 capture_output=True, text=True, timeout=30)
        self.assertEqual(checked.returncode, 0, checked.stderr)
        self.server("--checkpoint-interval", 0, scenario=package)
        peer, seen = self.client(actor=2)
        reader, first = self.client(actor=1)
        scroll, = [row["item"] for row in observation(first)["ground_items"]
                   if row["item"]["class"] == "scroll"]
        peer_scroll, = [row["item"] for row in observation(seen)["ground_items"]
                        if row["item"]["class"] == "scroll"]
        apparent = peer_scroll["name"]
        self.assertEqual(scroll["name"], apparent)
        self.assertFalse(peer_scroll["identified"])
        self.assertIsNone(self.act(reader, {"type": "take", "item": scroll["id"], "quantity": "2"})["error"])
        before = self.advance(reader, [peer])
        held, = items(before, "scroll")
        self.assertFalse(held["identified"])
        self.snapshot(peer)
        first_mark = len(peer.transcript)
        self.assertIsNone(self.act(reader, {"type": "read", "item": held["id"]})["error"])
        learned = self.advance(reader, [peer])
        self.snapshot(peer)
        initial_handling, = self.visible_reads(peer, first_mark)
        self.assertEqual(initial_handling.get("name"), apparent)
        last, = items(learned, "scroll")
        self.assertTrue(last["identified"])
        self.assertEqual(last["quantity"], "1")
        self.assertNotEqual(last["name"], apparent)
        choice = interactions(learned)["identification"]
        self.assertIsNone(self.act(reader, {"type": "identify", "choice": choice["choice"], "item": None})["error"])
        self.advance(reader, [peer])
        refreshed_peer = self.snapshot(peer)
        still_unknown, = [row["item"] for row in observation(refreshed_peer)["ground_items"]
                          if row["item"]["class"] == "scroll"]
        self.assertEqual((still_unknown["name"], still_unknown["identified"]), (apparent, False))
        self.assertTrue(any(row["name"] == "figure"
                            for row in observation(refreshed_peer)["visible_actors"]),
                        observation(refreshed_peer)["visible_actors"])
        mark = len(peer.transcript)
        self.assertIsNone(self.act(reader, {"type": "read", "item": last["id"]})["error"])
        final = self.advance(reader, [peer])
        self.assertEqual(items(final, "scroll"), [])
        self.snapshot(peer)
        self.flush_save(actor=1)
        witness, = self.visible_reads(peer, mark)
        self.assertEqual(witness.get("name"), apparent,
                         "preserve the witness's own apparent identity after the item is consumed")

    @staticmethod
    def visible_reads(peer, mark):
        handling = []
        for raw in peer.transcript[mark:]:
            if not raw.startswith("{"):
                continue
            body = (((json.loads(raw).get("message") or {}).get("update") or {}).get("body") or {})
            if body.get("type") != "outcome":
                continue
            handling.extend(fact["activity"] for fact in body["facts"]["facts"]
                            if fact["kind"] == "activity"
                            and fact["activity"].get("type") == "item_handling"
                            and fact["activity"].get("work") == "read")
        return handling

    def underfoot_movement_items(self, peer, start):
        receipts = []
        for raw in peer.transcript[start:]:
            if not raw.startswith("{"):
                continue
            body = (json.loads(raw).get("message") or {}).get("update", {}).get("body", {})
            if body.get("type") == "outcome":
                receipts.extend(fact for fact in body["facts"]["facts"]
                                if fact["kind"] == "own_action" and fact["event"]["type"] == "moved")
        moved, = receipts
        return moved["underfoot"]["items"]

    @non_graphical
    def test_return_step_reports_the_owners_known_zero_not_an_unexamined_twin(self):
        self.server("--checkpoint-interval", 0, scenario=self.package())
        player, first = self.client()
        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        full = self.collect(player, first)
        known, twin = items(full, "wand")
        scroll, = items(full, "scroll")
        pending = interactions(self.act(player, {"type": "read", "item": scroll["id"]}))["identification"]
        learned = self.act(player, {"type": "identify", "choice": pending["choice"], "item": known["id"]})
        self.assertEqual(charges(learned, known["id"]), 3)
        self.assertIsNone(charges(learned, twin["id"]))
        for count in (2, 1, 0):
            paid = self.recorded_action(player, {"type": "zap", "item": known["id"],
                                                 "aim": {"kind": "direction", "direction": "east"}})
            self.assertEqual(charges(paid, known["id"]), count)

        for device, expected in [(known, {"last_known_charges": 0}), (twin, {})]:
            self.assertIsNone(self.act(player, {"type": "drop", "item": device["id"]})["error"])
            self.assertIsNone(self.act(player, {"type": "move", "direction": "east"})["error"])
            self.snapshot(spectator)
            starts = [(player, len(player.transcript)), (spectator, len(spectator.transcript))]
            landed = self.act(player, {"type": "move", "direction": "west"})
            self.assertIsNone(landed["error"])
            self.assertTrue(any(row["position"] == observation(landed)["position"]
                                and row["item"]["id"] == device["id"]
                                for row in observation(landed)["ground_items"]))
            self.snapshot(spectator)
            self.snapshot(player)
            for (peer, start), facts in zip(starts, (expected, {})):
                self.assertEqual(self.underfoot_movement_items(peer, start),
                                 [{"name": "wand of embers", "quantity": "1", **facts}])
            self.assertIsNone(self.act(player, {"type": "take", "item": device["id"]})["error"])

    @non_graphical
    def test_occluded_twins_keep_only_observed_charge_facts_after_reopen(self):
        from process_harness import door

        package = self.package()
        region_path = package / "regions/1.toml"
        region = tomllib.loads(region_path.read_text(encoding="utf-8"))
        region["walls"] = [[5, y, z] for y in (0, 1, 3, 4) for z in (0, 1)]
        region["doors"] = [{"id": 1, "at": [5, 2, 0], "open": True, "height": 2}]
        region_path.write_text(toml_source(region), encoding="utf-8")
        validated = subprocess.run(
            [self.bin / ("tor-scenario" + self.suffix), "validate", package],
            capture_output=True, text=True, encoding="utf-8", timeout=30,
        )
        self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
        server = self.server("--checkpoint-interval", 0, scenario=package)
        owner, first = self.client()
        full = self.collect(owner, first)
        known, twin = items(full, "wand")
        scroll, = items(full, "scroll")
        choice = interactions(self.act(owner, {"type": "read", "item": scroll["id"]}))["identification"]
        learned = self.act(owner, {"type": "identify", "choice": choice["choice"], "item": known["id"]})
        self.assertEqual(charges(learned, known["id"]), 3)
        self.assertIsNone(charges(learned, twin["id"]))
        for count in (2, 1, 0):
            paid = self.recorded_action(owner, {"type": "zap", "item": known["id"],
                                               "aim": {"kind": "direction", "direction": "east"}})
            self.assertEqual(charges(paid, known["id"]), count)
        for device in (known, twin):
            self.assertIsNone(self.act(owner, {"type": "drop", "item": device["id"]})["error"])
        frame = self.snapshot(owner)
        position = observation(frame)["position"]
        key, = [row["key"] for row in observation(frame)["visible_cells"] if row["position"] == position]
        self.assertEqual(sorted(
            row["item"]["id"] for row in observation(frame)["ground_items"]
            if row["position"] == position), sorted([known["id"], twin["id"]]))

        for _ in range(5):
            frame = self.act(owner, {"type": "move", "direction": "east"})
            self.assertIsNone(frame["error"])
        hidden = self.act(owner, {"type": "set_door", "door": door(frame)["id"], "open": False})
        self.assertIsNone(hidden["error"])
        self.assertNotIn(key, {row["key"] for row in observation(hidden)["visible_cells"]})
        self.assertNotIn(known["id"], {row["item"]["id"] for row in observation(hidden)["ground_items"]})

        def private_counts(view, expected):
            memory, = [row for row in view["memory"] if row["key"] == key]
            twins = [row["item"] for row in memory["ground_items"]]
            self.assertEqual(len(twins), 2)
            self.assertEqual({item["name"] for item in twins}, {"wand of embers"})
            self.assertTrue(all("id" not in item for item in twins))
            self.assertEqual([item["last_known_charges"] for item in twins
                              if "last_known_charges" in item], expected)

        private_counts(hidden, [0])
        self.flush_save()
        owner.stop(save=False)
        server.stop(save=False)
        from headless_frames import transcript_frames

        def pages(peer):
            return [frame["message"]["page"] for frame in transcript_frames(peer.transcript)
                    if (frame.get("message") or {}).get("type") == "map_page"]

        public_orders = []
        for spectator_first in (False, True):
            reopened = self.server("--checkpoint-interval", 0, "--outbound-frame-bytes", 4096, seed=None)
            roles = (True, False) if spectator_first else (False, True)
            peers = []
            collected = {}
            for is_spectator in roles:
                peer, view = (self.client(SPECTATOR_TOKEN, observe=True) if is_spectator
                              else self.client())
                peers.append(peer)
                if not view["map_hydration"]["complete"]:
                    view = self.frame(peer, lambda value: value.get("map_hydration", {}).get("complete"))
                self.assertNotIn(key, {row["key"] for row in observation(view)["visible_cells"]})
                private_counts(view, [] if is_spectator else [0])
                result = pages(peer)
                self.assertGreaterEqual(len(result), 2, result)
                self.assertIsNone(result[-1]["next"])
                self.assertTrue(all(page["complete"] and not page["limited"] for page in result))
                collected[is_spectator] = result
                if not spectator_first:
                    # Record an actual page with the occluded twin cell, not
                    # an invented fixture or a page reconstructed from state.
                    # Reparse so normalization below cannot mutate evidence.
                    sample = next(frame["message"] for frame in transcript_frames(peer.transcript)
                                  if (frame.get("message") or {}).get("type") == "map_page"
                                  and any(cell.get("key") == key
                                          for cell in frame["message"]["page"]["cells"]))
                    if not is_spectator:
                        self.remembered_floor_samples = {}
                    role = "spectator" if is_spectator else "owner"
                    self.remembered_floor_samples[role] = sample
            owner_rows = [cell for page in collected[False] for cell in page["cells"]]
            public_rows = [cell for page in collected[True] for cell in page["cells"]]
            for cell in owner_rows:
                for item in cell.get("ground_items", ()):
                    item.pop("last_known_charges", None)
                    item.pop("knowledge", None)
            self.assertEqual(public_rows, owner_rows)
            public_orders.append([(page["start"], page["total_cells"], page["cells"])
                                  for page in collected[True]])
            for peer in peers:
                peer.stop(save=False)
            reopened.stop(save=False)
        self.assertEqual(public_orders[0], public_orders[1])

    @non_graphical
    def test_travel_retains_the_characters_known_empty_wand_label(self):
        self.server("--checkpoint-interval", 0, scenario=self.package())
        owner, first = self.client()
        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        full = self.collect(owner, first)
        known, twin = items(full, "wand")
        scroll, = items(full, "scroll")
        pending = interactions(self.act(owner, {"type": "read", "item": scroll["id"]}))["identification"]
        identified = self.act(owner, {"type": "identify", "choice": pending["choice"], "item": known["id"]})
        self.assertEqual(charges(identified, known["id"]), 3)
        self.assertIsNone(charges(identified, twin["id"]))
        for count in (2, 1, 0):
            paid = self.recorded_action(owner, {"type": "zap", "item": known["id"],
                                               "aim": {"kind": "direction", "direction": "east"}})
            self.assertEqual(charges(paid, known["id"]), count)
        self.assertIsNone(self.act(owner, {"type": "drop", "item": known["id"]})["error"])
        away = self.act(owner, {"type": "move", "direction": "east"})
        self.assertIsNone(away["error"])
        floor, = [row for row in observation(away)["ground_items"] if row["item"]["id"] == known["id"]]
        self.assertEqual(floor["position"], {"x": -1, "y": 0, "z": 0})
        destination, = [cell["key"] for cell in observation(away)["visible_cells"]
                        if cell["position"] == floor["position"]]
        self.snapshot(spectator)
        current = self.snapshot(owner)
        offsets = len(owner.transcript), len(spectator.transcript)
        accepted = self.request(owner, {"type": "command", "context": current["input_context"],
                                        "branch": current["branch"], "command": {
                                            "type": "travel", "expected_revision": current["state"]["revision"],
                                            "destination": destination,
                                        }})
        self.assertIsNone(accepted["error"])
        arrived = self.frame(owner, lambda f: (f.get("travel") or {}).get("phase") == "arrived")
        self.assertEqual(arrived["travel"]["completed_steps"], "1")
        for client in (owner, spectator):
            self.snapshot(client)
        public = {"name": "wand of embers", "quantity": "1"}
        self.assertEqual(self.underfoot_movement_items(owner, offsets[0]),
                         [{**public, "last_known_charges": 0}])
        self.assertEqual(self.underfoot_movement_items(spectator, offsets[1]), [public])

        from checkpoint_payload import read_records

        self.flush_save()
        with sqlite3.connect(self.save) as db:
            records = read_records(db)
        admission, = [r["entry"] for r in records
                      if r["entry"]["content"]["type"] == "travel_intention_admitted"]
        self.assertEqual(admission["content"]["journey"], arrived["travel"]["id"])
        committed, = [r for r in records if r["entry"]["content"].get("admission") == admission["id"]]
        entry_id = committed["entry"]["id"]
        self.assertEqual(committed["entry"]["content"]["event"]["type"], "moved")
        self.assertEqual(committed["item_presentation"]["last_known_charges"], 0)
        self.assertNotIn("recipient", committed["item_presentation"])
        for client, expected in (
            (owner, [{"kind": "item_found", "direction": "west", "quantity": "1",
                      "item": item_name("wand of embers", last_known_charges=0)}]),
            (spectator, None),
        ):
            entry, = [row for row in self.snapshot(client)["history"] if row["id"] == entry_id]
            self.assertEqual(entry.get("facts"), expected)


    @non_graphical
    def test_landing_uses_instance_knowledge_known_before_equip(self):
        self.server("--checkpoint-interval", 0, scenario=self.damage_ring_package())
        owner, first = self.client()
        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        initial = self.collect(owner, first)
        known, twin = items(initial, "ring")
        scroll, = items(initial, "scroll")
        for candidate in (known, twin):
            self.assertEqual(candidate["name"], "agate ring")
            self.assertEqual(candidate["knowledge"]["buc"], "item.buc.unknown")
        pending = self.act(owner, {"type": "read", "item": scroll["id"]})
        choice = interactions(pending)["identification"]
        self.assertEqual(set(choice["items"]), {known["id"], twin["id"], items(initial, "wand")[0]["id"]})
        learned = self.act(owner, {"type": "identify", "choice": choice["choice"], "item": known["id"]})
        self.assertIsNone(learned["error"])
        own_specs = {i["id"]: i for i in items(learned, "ring")}
        self.assertEqual(own_specs[known["id"]]["knowledge"]["buc"], "item.buc.cursed")
        self.assertEqual(own_specs[twin["id"]]["knowledge"]["buc"], "item.buc.unknown")
        self.assertTrue(all(row["equipped_slot"] is None for row in interactions(learned)["inventory"]))
        public = "ring of increase damage"
        name_only = {"name": public, "quantity": "1"}
        seen = {}
        known_floor = None
        for candidate, expected_buc in ((known, "item.buc.cursed"), (twin, "item.buc.unknown")):
            target = candidate["id"]
            self.assertIsNone(self.act(owner, {"type": "drop", "item": target})["error"])
            self.assertIsNone(self.act(owner, {"type": "move", "direction": "east"})["error"])
            self.snapshot(spectator)
            owner_start, spectator_start = len(owner.transcript), len(spectator.transcript)
            landed = self.act(owner, {"type": "move", "direction": "west"})
            self.assertIsNone(landed["error"])
            at_feet = observation(landed)
            floor, = [row["item"] for row in at_feet["ground_items"]
                      if row["position"] == at_feet["position"] and row["item"]["id"] == target]
            self.assertEqual(floor["name"], public)
            self.assertEqual(floor["knowledge"]["buc"], expected_buc)
            if target == known["id"]:
                known_floor = floor["knowledge"]
            spectator_floor, = [row["item"] for row in observation(self.snapshot(spectator))["ground_items"]
                                if row["item"]["id"] == target]
            self.assertEqual(spectator_floor["name"], public)
            self.assertEqual(spectator_floor["knowledge"]["buc"], "item.buc.unknown")
            self.snapshot(owner)
            self.assertEqual(self.underfoot_movement_items(spectator, spectator_start), [name_only])
            seen[expected_buc] = self.underfoot_movement_items(owner, owner_start)
            self.assertIsNone(self.act(owner, {"type": "take", "item": target})["error"])
        self.assertEqual(seen["item.buc.unknown"], [name_only])
        # The known actor's committed landing must contain enough disclosed
        # event-time evidence to label the ring without looking at another picture.
        self.assertEqual(seen["item.buc.cursed"], [{**name_only, "knowledge": known_floor}])

    @non_graphical
    def test_item_labels_follow_authored_capabilities_after_identify(self):
        package = self.package()
        manifest = package / "scenario.toml"
        document = tomllib.loads(manifest.read_text(encoding="utf-8"))
        rogue = resolve_item_recipes(tomllib.loads((ROOT / "scenarios/rogue/catalog/items.toml").read_text(encoding="utf-8")))["items"]
        archetypes = ("ring_add_strength", "ring_sustain_strength", "ring_maintain_armor", "generated_arrow")
        for archetype in archetypes:
            spec = dict(rogue[f"rogue.{archetype}"])
            spec.pop("asset")
            if "appearance_pool" in spec:
                spec["appearance_pool"] = "fixture_rings"
            if archetype == "ring_add_strength":
                # Keep the authored potency channel but explicitly test a known zero.
                del spec["equipment_generation"]
            document["archetypes"][archetype] = spec
        document["appearance_pools"]["fixture_rings"] = {
            "appearances": [{"name": f"{stone} ring"} for stone in ("agate", "ruby", "slate")],
        }
        document["archetypes"]["identify"]["readable"]["identify"] = ["weapon", "ring"]
        manifest.write_text(toml_source(document), encoding="utf-8")
        region = package / "regions/1.toml"
        area = tomllib.loads(region.read_text(encoding="utf-8"))
        area["items"] = [
            {"id": 20, "at": [1, 2, 0], "archetype": "identify", "quantity": 5},
            *({"id": i, "at": [1, 2, 0], "archetype": archetype} for i, archetype in enumerate(archetypes, 30)),
        ]
        region.write_text(toml_source(area), encoding="utf-8")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
        server = self.server(scenario=package)
        owner, initial = self.client()
        carried = self.collect(owner, initial)
        candidates = items(carried, "ring") + items(carried, "weapon")
        self.assertEqual(len(candidates), 4)
        for ring in items(carried, "ring"):
            self.assertFalse(ring["identified"])
            self.assertTrue(all(value is None for value in ring["knowledge"]["enchantments"].values()))
        learned = set()
        for item in candidates:
            scroll, = items(self.snapshot(owner), "scroll")
            pending = interactions(self.act(owner, {"type": "read", "item": scroll["id"]}))["identification"]
            self.assertIn(item["id"], pending["items"])
            self.assertFalse(learned.intersection(pending["items"]))
            self.assertIsNone(self.act(owner, {"type": "identify", "choice": pending["choice"],
                                              "item": item["id"]})["error"])
            learned.add(item["id"])
        known = self.snapshot(owner)
        catalog = {item["name"]: item for item in items(known, "ring") + items(known, "weapon")}
        details = {item["item"]: item for item in interactions(known)["inventory"]}
        self.assertEqual(set(catalog), {"ring of add strength", "ring of sustain strength",
                                        "ring of maintain armor", "arrow"})
        self.assertEqual(catalog["ring of add strength"]["knowledge"]["enchantments"],
                         {"hit": None, "damage": None, "armor": None, "potency": 0})
        for name in ("ring of sustain strength", "ring of maintain armor"):
            item = catalog[name]
            self.assertTrue(all(value is None for value in item["knowledge"]["enchantments"].values()))
            self.assertTrue(all(value is None for value in item["knowledge"]["condition"].values()))
            self.assertIsNone(details[item["id"]]["known_protected"])
        arrow = catalog["arrow"]["knowledge"]["enchantments"]
        self.assertIsNotNone(arrow["hit"])
        self.assertIsNotNone(arrow["damage"])
        self.assertIsNone(arrow["armor"])
        self.assertIsNone(arrow["potency"])
        owner.stop(save=False)
        server.stop(save=False)

    @non_graphical
    def test_known_item_labels_on_committed_transfers(self):
        self.server(scenario=self.damage_ring_package())
        owner, first = self.client()
        initial = self.collect(owner, first)
        ring, _ = items(initial, "ring")
        scroll, = items(initial, "scroll")
        pending = self.act(owner, {"type": "read", "item": scroll["id"]})
        choice = interactions(pending)["identification"]
        self.assertIsNone(self.act(owner, {"type": "identify", "choice": choice["choice"],
                                          "item": ring["id"]})["error"])
        owner.stop(save=False)
        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        mark = len(spectator.transcript)
        text, _ = self.text_client()
        noun = "cursed -1 potency ring of increase damage"
        self.assertIn(noun, text.command("inventory"))
        dropped = text.command("drop #" + ring["id"])
        self.assertIn(noun, text.command("look"))
        picked_up = text.command("take ring of increase damage")
        self.assertIn(noun, dropped)
        self.assertIn(noun, picked_up)
        text.stop(save=False)
        owner, _ = self.client()
        self.assertIsNone(self.act(owner, {"type": "drop", "item": ring["id"]})["error"])
        owner.stop(save=False)
        adventure, _ = self.adventure()
        self.assertIn(noun, self.say(adventure, "take ring of increase damage"))
        self.snapshot(spectator)
        seen = []
        for raw in spectator.transcript[mark:]:
            if not raw.startswith("{"):
                continue
            body = (json.loads(raw).get("message") or {}).get("update", {}).get("body", {})
            if body.get("type") == "outcome":
                seen.extend(f for f in body["facts"]["facts"] if f["kind"] == "own_action"
                            and f["event"]["type"] in ("taken", "dropped"))
        self.assertEqual([f["event"]["type"] for f in seen], ["dropped", "taken", "dropped", "taken"])
        self.assertTrue(all(f["name"]["text"] == "ring of increase damage"
                            and "knowledge" not in f["name"] for f in seen))

    def check_committed_item_history(self, checkpoint):
        package = self.damage_ring_package()
        game = self.server("--checkpoint-interval", checkpoint, scenario=package)
        owner, first = self.client()
        initial = self.collect(owner, first)
        ring, _ = items(initial, "ring")
        scroll, = items(initial, "scroll")

        def transfer_and_cross():
            for action in ({"type": "drop", "item": ring["id"]},
                           {"type": "move", "direction": "east"},
                           {"type": "move", "direction": "west"},
                           {"type": "take", "item": ring["id"]}):
                self.assertIsNone(self.act(owner, action)["error"])

        def committed_cues(peer):
            history = self.snapshot(peer)["history"]
            transfers = [row for row in history if row["content"].get("event", {}).get("type")
                         in ("dropped", "taken") and row["content"]["event"].get("item") == ring["id"]]
            self.assertEqual(len(transfers), 5, "including the initial collection")
            landings = [row for row in history if row["content"].get("event", {}).get("type") == "moved"
                        and any(fact["kind"] == "item_found" for fact in row.get("facts", ()))]
            self.assertEqual(len(landings), 2)
            return sorted([*transfers[1:], *landings], key=lambda row: int(row["tick"]))

        live_start = len(owner.transcript)
        transfer_and_cross()
        choice = interactions(self.act(owner, {"type": "read", "item": scroll["id"]}))["identification"]
        self.assertIsNone(self.act(owner, {"type": "identify", "choice": choice["choice"],
                                          "item": ring["id"]})["error"])
        transfer_and_cross()
        original = committed_cues(owner)
        # Existing attachments retain the stream entry. Verify it carries the
        # same description even before making the snapshot/History request.
        live = {}
        for raw in owner.transcript[live_start:]:
            if raw.startswith("{"):
                body = ((json.loads(raw).get("message") or {}).get("update") or {}).get("body", {})
                if body.get("type") == "outcome" and body.get("event") is not None:
                    entry = body["event"]
                    live[entry["id"]] = entry
        for row in original:
            self.assertEqual(live[row["id"]], row)
        self.assertIsNone(self.request(owner, {"type": "save"})["error"])
        owner.stop(save=False)
        game.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", checkpoint, seed=None)
        owner, _ = self.client()
        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        replay = committed_cues(owner)
        self.assertEqual(replay, original)
        # The new item narration is owner-only; the existing action rows and
        # their cursors remain visible without the new labels.
        public = {row["id"]: row for row in self.snapshot(spectator)["history"]}
        for row in replay:
            self.assertIn(row["id"], public)
            self.assertFalse(public[row["id"]].get("facts"))
        for row in replay[:3]:
            named = row["facts"][0]["item"]
            self.assertEqual(named["text"], "agate ring")
            self.assertNotIn("item.buc.cursed", str(named))
        for row in replay[3:]:
            named = row["facts"][0]["item"]
            self.assertEqual((named["text"], named["knowledge"]["buc"], named["knowledge"]["enchantments"]["potency"]),
                             ("ring of increase damage", "item.buc.cursed", -1))

    @non_graphical
    def test_committed_item_labels_survive_journal_replay(self):
        self.check_committed_item_history(0)

    @non_graphical
    def test_committed_item_labels_survive_checkpoint_reload(self):
        self.check_committed_item_history(1)

    @non_graphical
    def test_script_named_wand_receipts(self):
        self.check_named_charge_receipts(False)

    @non_graphical
    def test_adventure_named_wand_receipts(self):
        self.check_named_charge_receipts(True)

    @non_graphical
    def test_text_ordinary_pickup_drink_read_identify_and_zap(self):
        self.server(scenario="magic-items")
        probe, initial = self.client(observe=True)
        text, _ = self.text_client()
        for ground in observation(initial)["ground_items"]:
            self.assertIn("You pick up ", text.command("take #" + ground["item"]["id"]))
        carried = self.snapshot(probe)
        potion, = items(carried, "potion")
        scroll, = items(carried, "scroll")
        first, second = items(carried, "wand")
        self.assertFalse(first["identified"])
        self.assertIsNone(charges(carried, first["id"]))
        self.assertIsNone(charges(carried, second["id"]))
        text.command("drink #" + potion["id"])
        drank = self.snapshot(probe)
        self.assertEqual(items(drank, "potion")[0]["quantity"], "1")
        self.assertTrue(items(drank, "potion")[0]["identified"])
        text.command("read #" + scroll["id"])
        pending = self.snapshot(probe)
        self.assertEqual(interactions(pending)["identification"]["classes"], ["wand"])
        cancelled = text.command("identify cancel")
        self.assertNotIn("You identify the ", cancelled)
        after_cancel = self.snapshot(probe)
        self.assertIsNone(interactions(after_cancel)["identification"])
        self.assertTrue(all(not item["identified"] for item in items(after_cancel, "wand")))
        self.assertIsNone(charges(after_cancel, first["id"]))
        self.assertIsNone(charges(after_cancel, second["id"]))
        remaining_scroll, = items(after_cancel, "scroll")
        text.command("read #" + remaining_scroll["id"])
        reply = text.command("identify #" + first["id"])
        learned = self.snapshot(probe)
        self.assertIsNone(interactions(learned)["identification"])
        self.assertTrue(all(item["identified"] for item in items(learned, "wand")))
        renamed = next(item["name"] for item in items(learned, "wand") if item["id"] == first["id"])
        cue = f'You identify the {first["name"]}: {renamed} [charges: 3].'
        self.assertEqual(reply.count(cue), 1, reply)
        history = text.command("history")
        self.assertEqual(history.count(cue), 1, history)
        self.assertEqual(charges(learned, first["id"]), 3)
        self.assertIsNone(charges(learned, second["id"]), "type knowledge must not invent another instance's charges")
        self.assertIn("[last known charges: 3]", text.command("inventory"))
        reply = text.command("zap #" + first["id"] + " east")
        self.assertIn("You zap the ", reply)
        self.assertNotIn("You finish zapping", reply)
        zapped = self.snapshot(probe)
        self.assertEqual(charges(zapped, first["id"]), 2)
        self.assertEqual(len(items(zapped, "wand")), 2)
        self.assertFalse(zapped["state"]["wizard_game"])

    @non_graphical
    def test_ordinary_directional_visible_change_history(self):
        live, history = self.directional_polymorph_case(lit=True, fits=True)
        self.assertEqual(live.count(POLYMORPH_CHANGE), 1, live)
        self.assertEqual(len(history), 1, history)

    @non_graphical
    def test_ordinary_directional_hidden_change_and_blocked_are_indistinguishable(self):
        hidden_changed = self.directional_polymorph_case(lit=False, fits=True)
        hidden_blocked = self.directional_polymorph_case(lit=False, fits=False)
        self.assertEqual(hidden_changed, hidden_blocked)
        self.assertNotIn(POLYMORPH_CHANGE, hidden_changed[0])
        self.assertEqual(hidden_changed[1], [])

    def directional_polymorph_case(self, *, lit, fits):
        # Separate fixtures in one unit-test directory also get fresh saves.
        if self.save.exists():
            self.save.unlink()
        package = polymorph.prepare_directional_observer_case(self, lit=lit, fits=fits)

        server = self.server("--checkpoint-interval", 1, scenario=package)
        owner, initial = self.client()
        # Spectators follow a specific actor's disclosed perspective. A viewer
        # attached to the caster can see that perspective; the target cannot.
        caster_viewer, _ = self.client(SPECTATOR_TOKEN, observe=True)
        other_viewer, _ = self.client(SPECTATOR_TOKEN, observe=True, actor=polymorph.RAY_RECIPIENT_ID)
        initial_names = [row["name"] for row in observation(initial)["visible_actors"]]
        self.assertEqual(polymorph.RAY_RECIPIENT_NAME in initial_names, lit, initial_names)
        carried = self.collect(owner, initial)
        wand, = items(carried, "wand")
        self.assertFalse(wand["identified"])
        before = checkpoint(self, owner)
        self.assertEqual(actor_creature(before, polymorph.RAY_RECIPIENT_ID)["build"]["body_build"]["active"]["id"],
                         polymorph.BASE)
        self.assertEqual(before["items"]["30"]["charges"], 3)
        mark = len(owner.transcript)
        caster_watch_mark = len(caster_viewer.transcript)
        other_watch_mark = len(other_viewer.transcript)
        self.recorded_action(owner, {"type": "zap", "item": wand["id"],
                                            "aim": {"kind": "direction", "direction": "east"}})
        after = self.snapshot(owner)
        saved = checkpoint(self, owner)
        self.assertFalse(after["state"]["wizard_game"])
        self.assertGreater(saved["tick"], before["tick"])
        self.assertEqual(saved["items"]["30"]["charges"], 2)
        self.assertEqual(actor_creature(saved, polymorph.RAY_RECIPIENT_ID)["build"]["body_build"]["active"]["id"],
                         polymorph.FORM if fits else polymorph.BASE)
        self.assertEqual(items(after, "wand")[0]["identified"], lit and fits)

        live = list(told_outcomes(owner, mark))
        self.assertEqual(live.count(POLYMORPH_CHANGE), int(lit and fits), live)
        self.snapshot(caster_viewer)
        self.snapshot(other_viewer)
        self.assertEqual(list(told_outcomes(caster_viewer, caster_watch_mark)).count(POLYMORPH_CHANGE),
                         int(lit and fits))
        self.assertNotIn(POLYMORPH_CHANGE, list(told_outcomes(other_viewer, other_watch_mark)))
        self.assertTrue(all(polymorph.RAY_RECIPIENT_NAME not in str(line) and polymorph.FORM not in str(line) for line in live))
        owner.stop(save=False)
        caster_viewer.stop(save=False)
        other_viewer.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)

        with closing(sqlite3.connect(self.save)) as database, database:
            entries = read_journal_entries(database)
            self.assertGreater(len(entries), 0)
            self.assertEqual(database.execute("SELECT count(*) FROM checkpoint").fetchone()[0], 1)
            uncompact_history(database)
            self.assertEqual(read_journal_entries(database), entries)
            self.assertEqual(database.execute("SELECT count(*) FROM checkpoint").fetchone()[0], 0)
        reopened = self.server("--checkpoint-interval", 0, scenario=ROOT / "scenarios/two-room", seed=None)
        text, _ = self.text_client()
        retained = text.command("history")
        self.assertNotIn(polymorph.FORM, retained)
        text.stop(save=False)
        reopened.stop(save=False)
        # Compare only cue-bearing History lines, not generic physical/clock events.
        return live, [line.strip() for line in retained.splitlines() if POLYMORPH_CHANGE_CUE in line]


    @non_graphical
    def test_headless_paid_self_polymorph_reopens_and_retries_without_source_or_private_ledger(self):
        package = polymorph.prepare(self)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client(observe=True)

        def owner_through_relay():
            relay = polymorph.PolymorphRetryRelay(self.address)
            self.addCleanup(relay.close)
            upstream, self.address = self.address, relay.address
            try:
                owner, _ = self.client()
            finally:
                self.address = upstream
            return owner, relay

        def private_projection(frame):
            public = json.dumps(frame)
            for secret in (polymorph.BASE, polymorph.FORM, "body_build", "personal_seed_offset",
                           "purchase_highwater", "health_root"):
                self.assertNotIn(secret, public)

        owner, relay = owner_through_relay()
        for ground in observation(initial)["ground_items"]:
            self.assertIsNone(self.act(owner, {"type": "take", "item": ground["item"]["id"], "quantity": None})["error"])
            self.advance(owner, [])
        carried = self.snapshot(probe)
        wand, = items(carried, "wand")
        scroll, = items(carried, "scroll")
        self.assertFalse(wand["identified"])
        before_read = checkpoint(self, probe)
        self.assertIsNone(self.act(owner, {"type": "read", "item": scroll["id"]})["error"])
        pending = self.advance(owner, [])
        after_read = checkpoint(self, probe)
        read_ticks = after_read["tick"] - before_read["tick"]
        self.assertGreater(read_ticks, 0)
        choice = interactions(pending)["identification"]
        self.assertEqual(choice["classes"], ["wand"])
        self.assertEqual(choice["items"], [wand["id"]])
        self.assertIsNone(self.act(owner, {"type": "identify", "choice": choice["choice"], "item": wand["id"]})["error"])
        self.advance(owner, [])
        known = self.snapshot(probe)
        self.assertTrue(items(known, "wand")[0]["identified"])
        self.assertEqual(charges(known, wand["id"]), 3)
        affordance = next(row for row in interactions(known)["inventory"] if row["item"] == wand["id"])
        self.assertEqual(affordance["device_activation"], "direction_or_self")
        raw = [json.loads(line).get("message") for line in probe.transcript if line.startswith("{")]
        affordance_sample = next(row for row in reversed(raw) if row and row["type"] == "snapshot")
        self.assertEqual(completed_state(affordance_sample["snapshot"]["state"]), known["state"])
        before = checkpoint(self, probe)
        born = actor_creature(before)
        self.assertEqual(born["build"]["body_build"]["active"]["id"], polymorph.BASE)
        self.assertEqual(len(born["build"]["hd"]), 2)
        self.assertEqual(len(polymorph.personal(born)), 1)
        self.assertIsNone(self.act(owner, {"type": "zap", "item": wand["id"],
                                           "aim": {"kind": "self_target"}})["error"])
        self.assertTrue(relay.captured.wait(15), "real headless self-Zap must be captured")
        changed = self.advance(probe, [])
        saved = checkpoint(self, probe)
        transformed = actor_creature(saved)
        self.assertEqual(saved["tick"] - before["tick"], read_ticks)
        self.assertEqual(charges(changed, wand["id"]), 2)
        self.assertEqual(saved["items"]["30"]["charges"], 2)
        self.assertEqual(transformed["build"]["body_build"]["active"]["id"], polymorph.FORM)
        self.assertEqual(transformed["build"]["body_build"]["base"]["id"], polymorph.BASE)
        self.assertEqual(len(transformed["build"]["hd"]), 3)
        self.assertEqual(polymorph.personal(transformed), polymorph.personal(born))
        self.assertEqual(transformed["earned_progress"], born["earned_progress"])
        self.assertEqual(transformed["injury"], born["injury"])
        self.assertEqual(transformed["build"]["starting_skills"], born["build"]["starting_skills"])
        attributes = observation(changed)["combat"]["own_stats"]["attributes"]
        self.assertEqual(attributes["strength"], 3)
        for attribute in ("intellect", "willpower", "awareness", "presence"):
            self.assertEqual(attributes[attribute], 0)
        self.assertFalse(changed["state"]["wizard_game"])
        private_projection(changed)
        original_frame, original_id = relay.saved_frame, relay.request_id
        self.assertFalse(relay.errors)
        owner.stop(save=False)
        probe.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.assertFalse(package.exists())
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        probe, restored = self.client(observe=True)
        self.assertEqual(checkpoint(self, probe), saved)
        self.assertEqual(charges(restored, wand["id"]), 2)
        private_projection(restored)
        owner, reopened_relay = owner_through_relay()
        receipt = reopened_relay.retry(original_frame, original_id)
        self.assertEqual(receipt["phase"], "resolved")
        self.assertEqual(checkpoint(self, probe), saved, "exact retry cannot pay, draw or transform twice")
        spectator, watched = self.client(SPECTATOR_TOKEN, observe=True)
        private_projection(watched)
        self.assertFalse(reopened_relay.errors)
        self.polymorph_samples = {"affordance": affordance_sample, "request": relay.saved_message}

    @non_graphical
    def test_headless_detection_history_empty_retention_source_free_spectator(self):
        package = detection.prepare(self, mapping=True)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        owner, initial, relay = self.detection_client()
        peer, _ = self.client(actor=2)
        initial = detection.acquire_doses(self, owner, peer, initial,
                                          lambda a, b: self.advance(a, [b]), mapping=True)
        ids = detection.initial_doses(self, initial)
        ground = {row["item"]["class"]: row["item"]["id"] for row in observation(initial)["ground_items"]}
        positive = {}
        for kind in ("food", "magic"):
            frame = self.detection_use(owner, peer, ids[kind])
            self.assertTrue(hallucination_item(frame, ids[kind])["identified"])
            if kind == "food":
                self.assertEqual((hallucination_item(frame, ids[kind])["class"],
                                  hallucination_item(frame, ids[kind])["name"]),
                                 ("scroll", "scroll of food detection"))
            self.assertEqual(detection.summary(frame, kind)["mode"], "historical")
            _, requested, pages = self.detection_pages(owner, kind)
            self.assertEqual(len(detection.rows(pages)), 1)
            positive[kind] = detection.historical_payload(pages)
            if kind == "magic":
                original_query, original_page = relay.pair(requested, self.detection_last_request)
        before_mapping = self.snapshot(owner)
        ordinary_memory = self.detection_memory(owner, before_mapping)
        scroll, = [row for row in items(before_mapping, "scroll") if row["quantity"] == "2"]
        self.assertFalse(scroll["identified"])
        self.assertIsNone(self.act(owner, {"type": "read", "item": scroll["id"]})["error"])
        mapped = self.advance(owner, [peer])
        self.assertEqual(int(observation(mapped)["tick"]) - int(observation(before_mapping)["tick"]), 100)
        remaining = hallucination_item(mapped, scroll["id"])
        self.assertEqual((remaining["quantity"], remaining["name"], remaining["identified"]),
                         ("1", "scroll of magic mapping", True))
        self.assert_mapping_adds_only_terrain(owner, before_mapping, mapped, ordinary_memory)
        _, mapping_requested, mapping_pages = self.detection_pages(owner, "mapping")
        self.assertGreaterEqual(len(mapping_pages), 3, "Mapping must cross real wire page boundaries")
        mapping_rows = detection.rows(mapping_pages)
        self.assertEqual(len(mapping_rows), 1024, "32x32x8 room: eight heights of four wall faces, no floor/ceiling")
        self.assertTrue(all(row["mark"]["fact"]["kind"] == "wall_face"
                            and row["mark"]["fact"]["normal"][2] == 0 for row in mapping_rows))
        self.assertTrue(any(int(row["position"][0]) > 20 for row in mapping_rows),
                        "chart genuinely includes remote walls not ordinarily observed")
        positive["mapping"] = detection.historical_payload(mapping_pages)
        mapping_exchange = relay.stream(mapping_requested, self.detection_last_request)
        for item in (ground["food"], ground["wand"]):
            self.assertIsNone(self.act(owner, {"type": "take", "item": item, "quantity": None})["error"])
            self.advance(owner, [peer])
        self.assertIsNone(self.act(owner, {"type": "move", "direction": "east"})["error"])
        self.advance(owner, [peer])
        for kind in ("food", "magic"):
            frame = self.detection_use(owner, peer, ids[kind])
            status = detection.summary(frame, kind)
            self.assertEqual((status["mode"], status["status"]), ("historical", "available"))
            self.assertEqual(status["latest_attempt"], {"attempted_at": observation(frame)["tick"], "status": "empty"})
            _, _, pages = self.detection_pages(owner, kind)
            self.assertEqual(detection.historical_payload(pages), positive[kind],
                             "empty attempts and owner movement retain the complete acquired positive")
        saved = detection.raw_checkpoint(self, owner)
        pool = saved["shared"]["chart_history"]
        current = pool["owners"][saved["game"]["chart_history"]]
        binding, = [row for row in current if str(row["actor"]) == "1"]
        for kind in ("food", "magic"):
            slot = binding["slots"][kind]
            self.assertIsNotNone(slot["latest"])
            self.assertEqual(slot["attempt"]["status"], {"kind": "empty"})
            self.assertEqual(pool["roots"][slot["latest"]]["kind"], kind)
        mapped_slot = binding["slots"]["mapping"]
        self.assertIsNotNone(mapped_slot["latest"])
        self.assertEqual(mapped_slot["attempt"]["status"], {"kind": "positive"})
        self.assertEqual(pool["roots"][mapped_slot["latest"]]["kind"], "mapping")
        self.assertTrue(all(point["mapping"] is not None
                            for point in pool["roots"][mapped_slot["latest"]]["points"]))
        payload = detection.checkpoint_payload(self)
        self.assertEqual(detection.raw_checkpoint(self, owner), saved)
        owner.stop(save=False)
        peer.stop(save=False)
        relay.close()
        server.stop(save=False)
        shutil.rmtree(package)
        self.assertFalse(package.exists())
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        spectator, restored, replay = self.detection_client(SPECTATOR_TOKEN, observe=True)
        self.assertEqual(spectator is owner, False)
        self.assertEqual(detection.raw_checkpoint(self), saved)
        self.assertEqual(restored["role"], "spectator")
        self.assertFalse(restored["has_control"])
        for kind in ("food", "magic", "mapping"):
            _, requested, pages = self.detection_pages(spectator, kind)
            self.assertEqual(detection.historical_payload(pages), positive[kind])
            if kind == "magic":
                restored_query, restored_page = replay.pair(requested, self.detection_last_request)
            if kind == "mapping":
                restored_mapping_exchange = replay.stream(requested, self.detection_last_request)
        current = self.snapshot(spectator)
        chart = detection.query(current, "mapping")
        query = {key: chart[key] for key in ("context", "branch", "base")}
        self.assertIsNone(self.request(spectator, {"type": "saved_mappings", "query": query})["error"])
        catalog_query, catalog_reply = replay.catalog_pair(query)
        entry, = catalog_reply["catalog"]["entries"]
        self.assertEqual(entry["acquired_at"], positive["mapping"]["acquired_at"])
        self.assertEqual(detection.raw_checkpoint(self), saved)
        self.assertFalse(current["state"]["wizard_game"])
        # Published by recorder only after this case AND all cleanup succeeds.
        # Payload bytes are the real production writer's source-free book, not
        # hand-authored save DTOs or a copied previous-epoch artifact.
        self.detection_samples = {"query": original_query, "page": original_page,
            "restored_query": restored_query, "restored_page": restored_page,
            "mapping": mapping_exchange, "restored_mapping": restored_mapping_exchange,
            "catalog_query": catalog_query, "catalog_reply": catalog_reply,
            "checkpoint_payload": payload}

    @non_graphical
    def test_text_paid_self_polymorph_reopens_and_retries_without_source_or_private_ledger(self):
        package = polymorph.prepare(self)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client(observe=True)

        def text_through_relay():
            relay = polymorph.PolymorphRetryRelay(self.address)
            self.addCleanup(relay.close)
            upstream, self.address = self.address, relay.address
            try:
                text, _ = self.text_client()
            finally:
                self.address = upstream
            return text, relay

        def private_projection(frame):
            public = json.dumps(frame)
            for secret in (polymorph.BASE, polymorph.FORM, "body_build", "personal_seed_offset",
                           "purchase_highwater", "health_root"):
                self.assertNotIn(secret, public)

        text, relay = text_through_relay()
        for ground in observation(initial)["ground_items"]:
            self.assertIn("You pick up ", text.command("take #" + ground["item"]["id"]))
        carried = self.snapshot(probe)
        wand, = items(carried, "wand")
        scroll, = items(carried, "scroll")
        self.assertFalse(wand["identified"])
        before_read = checkpoint(self, probe)
        text.command("read #" + scroll["id"])
        after_read = checkpoint(self, probe)
        read_ticks = after_read["tick"] - before_read["tick"]
        self.assertGreater(read_ticks, 0)
        text.command("identify #" + wand["id"])
        known = self.snapshot(probe)
        self.assertTrue(items(known, "wand")[0]["identified"])
        self.assertEqual(charges(known, wand["id"]), 3)
        affordance = next(row for row in interactions(known)["inventory"] if row["item"] == wand["id"])
        self.assertEqual(affordance["device_activation"], "direction_or_self")
        raw = [json.loads(line).get("message") for line in probe.transcript if line.startswith("{")]
        affordance_sample = next(row for row in reversed(raw) if row and row["type"] == "snapshot")
        self.assertEqual(completed_state(affordance_sample["snapshot"]["state"]), known["state"])
        before = checkpoint(self, probe)
        born = actor_creature(before)
        self.assertEqual(born["build"]["body_build"]["active"]["id"], polymorph.BASE)
        self.assertEqual(len(born["build"]["hd"]), 2)
        self.assertEqual(len(polymorph.personal(born)), 1)
        self.assertNotIn("Server error", text.command("zap #" + wand["id"] + " self"))
        self.assertTrue(relay.captured.wait(15), "real Text self-Zap must be captured")
        changed = self.advance(probe, [])
        saved = checkpoint(self, probe)
        transformed = actor_creature(saved)
        self.assertEqual(saved["tick"] - before["tick"], read_ticks)
        self.assertEqual(charges(changed, wand["id"]), 2)
        self.assertEqual(saved["items"]["30"]["charges"], 2)
        self.assertEqual(transformed["build"]["body_build"]["active"]["id"], polymorph.FORM)
        self.assertEqual(transformed["build"]["body_build"]["base"]["id"], polymorph.BASE)
        self.assertEqual(len(transformed["build"]["hd"]), 3)
        self.assertEqual(polymorph.personal(transformed), polymorph.personal(born))
        self.assertEqual(transformed["earned_progress"], born["earned_progress"])
        self.assertEqual(transformed["injury"], born["injury"])
        self.assertEqual(transformed["build"]["starting_skills"], born["build"]["starting_skills"])
        attributes = observation(changed)["combat"]["own_stats"]["attributes"]
        self.assertEqual(attributes["strength"], 3)
        for attribute in ("intellect", "willpower", "awareness", "presence"):
            self.assertEqual(attributes[attribute], 0)
        self.assertFalse(changed["state"]["wizard_game"])
        private_projection(changed)
        original_frame, original_id = relay.saved_frame, relay.request_id
        self.assertFalse(relay.errors)
        text.stop(save=False)
        probe.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.assertFalse(package.exists())
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        probe, restored = self.client(observe=True)
        self.assertEqual(checkpoint(self, probe), saved)
        self.assertEqual(charges(restored, wand["id"]), 2)
        private_projection(restored)
        text, reopened_relay = text_through_relay()
        receipt = reopened_relay.retry(original_frame, original_id)
        self.assertEqual(receipt["phase"], "resolved")
        self.assertEqual(checkpoint(self, probe), saved, "exact retry cannot pay, draw or transform twice")
        spectator, watched = self.client(SPECTATOR_TOKEN, observe=True)
        private_projection(watched)
        self.assertFalse(reopened_relay.errors)
        self.polymorph_samples = {"affordance": affordance_sample, "request": relay.saved_message}

    @non_graphical
    def test_paid_self_device_captures_one_private_resolution_not_the_identify_picker(self):
        package = polymorph.prepare(self)
        self.server(scenario=package, wizard=True)
        owner, initial = self.client()
        wizard = self.wizard()

        def report(command):
            mark = len(wizard.transcript)
            self.wizard_command(wizard, command)
            messages = (json.loads(line).get("message") for line in wizard.transcript[mark:]
                        if line.startswith("{"))
            result, = [entry["report"] for entry in messages
                       if entry and entry["type"] == "combat_diagnostics"]
            return result

        self.assertTrue(report("combat capture on")["enabled"])
        carried = self.collect(owner, initial)
        wand, = items(carried, "wand")
        scroll, = items(carried, "scroll")
        self.assertIsNone(self.act(owner, {"type": "read", "item": scroll["id"]})["error"])
        pending = self.advance(owner, [])
        choice = interactions(pending)["identification"]
        self.assertEqual(report("combat inspect")["records"], [])
        self.assertIsNone(self.act(owner, {"type": "identify", "choice": choice["choice"],
                                           "item": wand["id"]})["error"])
        known = self.advance(owner, [])
        self.assertEqual(charges(known, wand["id"]), 3)
        self.assertEqual(report("combat inspect")["records"], [])
        self.assertIsNone(self.act(owner, {"type": "zap", "item": wand["id"],
                                           "aim": {"kind": "self_target"}})["error"])
        after = self.advance(owner, [])
        self.assertEqual(charges(after, wand["id"]), 2)
        self.assertGreater(int(observation(after)["tick"]), int(observation(known)["tick"]))
        records = report("combat inspect")["records"]
        self.assertEqual(len(records), 1, "The paid self-effect resolves once and needs its own capture")
        record, = records
        self.assertEqual((record["actor"], record["target"]), ("1", "1"))
        effect, = [row for row in record["outcome"]["effects"] if row["type"] == "baleful_polymorph"]
        self.assertEqual(effect, {"type": "baleful_polymorph", "target": "1", "changed": True})
        self.assertNotIn("check", [step["id"] for step in record["trace"]["steps"]])
        self.assertNotIn('"type":"combat_diagnostics"', "".join(owner.transcript).replace(" ", ""))

    @non_graphical
    def test_polymorph_self_ability_privileged_capture_has_changed_only_effect(self):
        package = polymorph.prepare(self, diagnostic_ability=True)
        self.server("--checkpoint-interval", 1, scenario=package, wizard=True)
        owner, initial = self.client()
        wizard, _ = self.client(WIZARD_TOKEN, observe=True)
        enabled = self.command(wizard, {"type": "wizard", "command": "combat capture on"})
        self.assertIsNone(enabled["error"])
        # Refresh the owner's attachment/revision after capture configuration;
        # never reuse an opaque target from before another connection's command.
        initial = self.snapshot(owner)
        self.assertTrue(settled(initial))
        ability, = [row for row in observation(initial)["combat"]["own_stats"]["abilities"]
                    if row["id"] == "fixture.polymorph"]
        self.assertEqual(ability["reach"], {"kind": "self_only"})
        before = observation(initial)["tick"]
        result = self.act(owner, {"type": "use_ability", "id": "fixture.polymorph",
            "invocation": {"aim": {"kind": "actor_target", "target": observation(initial)["self_target"]},
                           "weapon": {"kind": "default"}}})
        self.assertIsNone(result["error"])
        after = self.advance(owner, [])
        self.assertGreater(int(observation(after)["tick"]), int(before))
        self.assertEqual(actor_creature(checkpoint(self, owner))["build"]["body_build"]["active"]["id"], polymorph.FORM)
        # A new inspection requests a current picture; continuation pages stay frozen.
        self.snapshot(wizard)
        queried = self.command(wizard, {"type": "wizard", "command": "combat inspect"})
        self.assertIsNone(queried["error"])
        messages = [json.loads(line).get("message") for line in wizard.transcript if line.startswith("{")]
        sample = next(row for row in reversed(messages) if row and row["type"] == "combat_diagnostics")
        record, = [row for row in sample["report"]["records"] if row.get("ability", {}).get("id") == "fixture.polymorph"]
        effect, = [row for row in record["outcome"]["effects"] if row["type"] == "baleful_polymorph"]
        self.assertEqual(effect, {"type": "baleful_polymorph", "target": "1", "changed": True})
        for secret in (polymorph.BASE, polymorph.FORM, "body_build", "personal_seed_offset", "purchase_highwater"):
            self.assertNotIn(secret, json.dumps(sample))
        self.assertNotIn('"type":"combat_diagnostics"', "".join(owner.transcript).replace(" ", ""))
        self.polymorph_diagnostic_sample = sample

    def armor_package(self, *, peer=False):
        package = self.package()
        path = package / "scenario.toml"
        manifest = tomllib.loads(path.read_text(encoding="utf-8"))
        manifest["archetypes"].update({
            "mail": {"name": "ring mail", "identity": "item.armor.mail", "class": "armor",
                     "equipment": {"slot": "body_armor", "armor": {"physical_reduction": 2, "material": "metal", "rustproof": False}, "modifiers": []},
                     "equipment_generation": {"kind": "armor", "curse_percent": 100, "enchant_percent": 0, "minimum": 1, "maximum": 1}},
            "armor_identify": {"name": "scroll of identify armor", "identity": "item.scroll.identify-armor", "class": "scroll", "stackable": True,
                               "appearance_pool": "armor_pages", "readable": {"identify": ["armor"], "discovery": "on_use"}},
            "armor_enchant": {"name": "scroll of enchant armor", "identity": "item.scroll.enchant-armor", "class": "scroll", "stackable": True,
                              "appearance_pool": "enchant_pages", "readable": {"discovery": "never", "effects": [
                                  {"kind": "alter_equipment", "selection": {"kind": "slot", "slot": "body_armor", "class": "armor", "last": False}, "alteration": "enchant_armor"}]}},
        })
        manifest["appearance_pools"].update({"armor_pages": {"appearances": [{"name": "indigo page"}]}, "enchant_pages": {"appearances": [{"name": "silver page"}]}})
        # These items must begin unexamined; starting gear is fully known.
        manifest["characters"][0]["known_identities"] = ["item.armor.mail"]
        if peer:
            manifest["creatures"]["species"]["figure"]["behavior"].update(disposition="passive", idle="wait")
        path.write_text(toml_source(manifest), encoding="utf-8")
        region_path = package / "regions/1.toml"
        region = tomllib.loads(region_path.read_text(encoding="utf-8"))
        region["items"] = [
            {"id": i, "at": [1, 2, 0], "archetype": name, "quantity": quantity}
            for i, (name, quantity) in enumerate(
                [("mail", 1), ("mail", 1), ("armor_identify", 1), ("armor_enchant", 2)], 10)
        ]
        if peer:
            creature = dict(manifest["characters"][0]["creature"], name="partner",
                            corpse_identity="item.corpse.fixture.partner")
            region["actors"] = [{"id": 2, "at": [1, 3, 0], "controller": "ai", "creature": creature}]
        region_path.write_text(toml_source(region), encoding="utf-8")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
        return package

    def equip_unexamined_armor(self, text, probe):
        for name in ("first ring mail", "ring mail", "indigo page", "silver page"):
            self.assertIn("You pick up ", self.say(text, "take " + name))
        before = {row["id"]: row["knowledge"] for row in items(self.snapshot(probe), "armor")}
        self.assertEqual(len(before), 2)
        for knowledge in before.values():
            self.assertEqual(knowledge["buc"], "item.buc.unknown")
            self.assertIsNone(knowledge["enchantments"]["armor"])

        finished = self.say(text, "wear first ring mail").lower()
        self.assertIn("you finish equipping the ring mail.", finished)
        self.assertNotIn("you recognize ", finished)

        after = self.snapshot(probe)
        worn, = [row["item"] for row in interactions(after)["inventory"] if row["equipped_slot"] == 1]
        learned = {row["id"]: row["knowledge"] for row in items(after, "armor")}
        self.assertEqual(learned.keys(), before.keys())
        self.assertIsNotNone(learned[worn]["enchantments"]["armor"])
        self.assertEqual(learned[worn]["buc"], before[worn]["buc"])
        for item in before.keys() - {worn}:
            self.assertEqual(learned[item], before[item])
        return after

    def test_native_inventory_explains_known_armor_protection(self):
        self.server(scenario=self.armor_package())
        text, _ = self.adventure()
        probe, _ = self.client(observe=True)
        initial = self.equip_unexamined_armor(text, probe)
        self.send(text, "read indigo page")
        text.until(lambda line: "choose an item to identify" in line.lower())
        worn = next(row["item"] for row in interactions(initial)["inventory"] if row["equipped_slot"] == 1)
        self.send(text, "identify #" + worn)
        text.until(lambda line: "you identify the ring mail" in line.lower())
        text.stop()
        window, _ = self.window()
        inventory = self.key(window, "inventory")
        worn = next(row for row in inventory["inventory_rows"] if "(being worn)" in row)
        self.assertIn("Impact damage -1, Keen damage -1", worn)
        self.assertNotIn("Scope:", worn)

    @non_graphical
    def test_text_cursed_armor_enchantment_and_source_free_reopen(self):
        package = self.armor_package(peer=True)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, _ = self.client(observe=True)
        text, _ = self.adventure()
        initial = self.equip_unexamined_armor(text, probe)
        worn = next(row["item"] for row in interactions(initial)["inventory"] if row["equipped_slot"] == 1)
        spare = next(row["id"] for row in items(initial, "armor") if row["id"] != worn)
        self.assertTrue(any(row["name"] == "indigo page" for row in items(initial, "scroll")))
        enchant = next(row["id"] for row in items(initial, "scroll") if row["name"] == "silver page")
        def said(command, expected):
            # Paid identification can refresh its prompt independently. Wait for
            # this command's narration before using another client's snapshot.
            self.send(text, command)
            output = text.until(lambda line: expected in line.lower())
            output += text.until(lambda line: line == "> ")
            return output
        def knowledge(frame, item):
            return next(armor["knowledge"] for armor in items(frame, "armor") if armor["id"] == item)
        def row(frame, item):
            return next(r for r in interactions(frame)["inventory"] if r["item"] == item)
        self.assertIsNone(row(initial, worn)["known_cursed"])
        failed_text = said("remove first ring mail", "it is cursed")
        self.assertIn("curs", failed_text.lower())
        failed = self.snapshot(probe)
        self.assertEqual(row(failed, worn)["equipped_slot"], 1)
        self.assertTrue(row(failed, worn)["known_cursed"])
        # Wearing normally measures armor reduction; the failed removal
        # reveals the curse, not more numbers or the protection state.
        self.assertIsNotNone(row(initial, worn)["known_equipment"])
        self.assertEqual(row(failed, worn)["known_equipment"], row(initial, worn)["known_equipment"])
        self.assertIsNone(row(failed, worn)["known_protected"])
        prompt = said("read indigo page", "choose an item to identify")
        options = prompt.split("Choose an item to identify: ", 1)[1].split(". Use identify", 1)[0].split(", ")
        worn_label, = [label for label in options if label.endswith(f" (#{worn})")]
        self.assertTrue(worn_label.startswith("cursed "), prompt)
        self.assertIn(f"ring mail (#{spare})", options)
        spectator_live, _ = self.client(SPECTATOR_TOKEN, observe=True)
        spectator_start = len(spectator_live.transcript)
        other_live, _ = self.client(observe=True, actor=2)
        other_mark = len(other_live.transcript)
        start = len(text.transcript)
        said("identify #" + worn, "you identify ")
        cue, = [line for line in text.transcript[start:] if line.startswith("You identify ")]
        generic = perceived("identified", before="ring mail", item=item_name("ring mail"), unprotected=False)
        # The read barrier drains earlier outcomes on the same connection.
        self.assertIsNone(self.request(spectator_live, {"type": "observe"})["error"])
        self.assertEqual(perceptions(told_outcomes(spectator_live, spectator_start), "identified"),
                         [generic["perceived"]])
        spectator_live.stop(save=False)
        self.assertIsNone(self.request(other_live, {"type": "observe"})["error"])
        self.assertEqual(perceptions(told_outcomes(other_live, other_mark), "identified"), [])
        other_live.stop(save=False)
        identified = self.snapshot(probe)
        self.assertIsNotNone(row(identified, worn)["known_equipment"])
        self.assertEqual(row(identified, worn)["known_protected"], False)
        self.assertIsNone(row(identified, spare)["known_equipment"])
        self.assertEqual(knowledge(identified, spare), knowledge(initial, spare))
        before_enchant = int(knowledge(identified, worn)["enchantments"]["armor"])
        self.assertEqual(knowledge(failed, worn)["enchantments"]["armor"], before_enchant)
        self.assertEqual(knowledge(identified, worn)["condition"]["protected"], False)
        said("read silver page", "finish reading the silver page")
        enchanted = self.snapshot(probe)
        self.assertFalse(row(enchanted, worn)["known_cursed"])
        self.assertNotEqual(row(identified, worn)["known_equipment"], row(enchanted, worn)["known_equipment"])
        after_enchant = int(knowledge(enchanted, worn)["enchantments"]["armor"])
        self.assertNotEqual(after_enchant, before_enchant)
        remaining = next(i for i in items(enchanted, "scroll") if i["id"] == enchant)
        self.assertEqual(remaining["quantity"], "1")
        self.assertFalse(remaining["identified"])
        self.assertEqual(knowledge(enchanted, worn)["buc"], "item.buc.uncursed")
        said("remove first ring mail",
             f"you finish removing the uncursed worn {after_enchant:+d} ring mail.")
        removed = self.snapshot(probe)
        self.assertIsNone(row(removed, worn)["equipped_slot"])
        self.assertIsNone(self.request(probe, {"type": "save"})["error"])
        text.stop()
        probe.stop()
        server.stop(save=False)
        shutil.rmtree(package)
        self.assertFalse(package.exists())
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        probe, restored = self.client(observe=True)
        restored_text, _ = self.text_client(observe=True)
        history = restored_text.command("history")
        self.assertEqual(history.count(cue), 1, history)
        # History must echo the instance at Identify time, not its now-uncursed
        # and enchanted state after the restore.
        self.assertRegex(cue, r"\bcursed\b")
        self.assertRegex(cue, r"\bnot rust(?:[- ]protected|proof)\b")
        self.assertEqual(re.findall(r"[+\-]\d+", cue), [f"{before_enchant:+d}"])
        self.assertNotIn("potency", cue)
        self.assertNotRegex(cue, rf"(?<![+\-\d]){re.escape(f'{after_enchant:+d}')}(?!\d)")
        self.assertNotRegex(cue, r"\buncursed\b")
        self.assertEqual(interactions(restored)["inventory"], interactions(removed)["inventory"])
        self.assertEqual(items(restored, "armor"), items(removed, "armor"))
        remembered = next(item for item in items(restored, "armor") if item["id"] == worn)
        untouched = next(item for item in items(restored, "armor") if item["id"] == spare)
        self.assertEqual(remembered["identity"], "item.armor.mail")
        self.assertEqual(remembered["knowledge"]["buc"], "item.buc.uncursed")
        self.assertIsNotNone(remembered["knowledge"]["enchantments"]["armor"])
        self.assertEqual(untouched["identity"], "item.armor.mail")
        self.assertEqual(untouched["knowledge"]["buc"], "item.buc.unknown")
        self.assertIsNone(untouched["knowledge"]["enchantments"]["armor"])
        spectator, hidden = self.client(SPECTATOR_TOKEN, observe=True)

        def exchange(client, request, expected):
            client.write(json.dumps({"type": "request", "request": request}))
            frame = self.frame(client, lambda f: (f.get("message") or {}).get("type") == expected)
            ready = self.frame(client, lambda f: f["type"] == "ready")
            self.assertIsNone(ready["error"])
            return frame["message"]

        def identify_lines(page):
            return [(row["id"], fact) for row in page["entries"] for fact in perceptions(recorded([row]), "identified")]

        # Current pages, a repair snapshot, and pagination through the named
        # branch all select one rendering of the same frozen journal entry.
        entry_ids = []
        private = perceived("identified", before="ring mail", unprotected=True,
                            item=item_name("ring mail", knowledge=knowledge(identified, worn)))
        for client, attached, fact in ((probe, restored, private), (spectator, hidden, generic)):
            expected = fact["perceived"]
            self.assertEqual([line for _, line in identify_lines({"entries": attached["history"]})],
                             [expected])
            page = exchange(client, {"type": "history", "before": None, "limit": 100}, "history")["page"]
            (entry_id, line), = identify_lines(page)
            self.assertEqual(line, expected)
            entry_ids.append(entry_id)
            reset = exchange(client, {"type": "snapshot"}, "snapshot")["snapshot"]
            self.assertEqual(identify_lines(reset["history"]), [(entry_id, expected)])
            self.assertNotEqual(page["entries"][-1]["id"], entry_id)
            branch = exchange(client, {"type": "history_branch", "branch": reset["branch"],
                                       "before": page["entries"][-1]["id"], "limit": 100}, "history")
            self.assertEqual(identify_lines(branch["page"]), [(entry_id, expected)])
        self.assertEqual(entry_ids[0], entry_ids[1])
        other, attached = self.client(observe=True, actor=2)
        self.assertEqual(identify_lines({"entries": attached["history"]}), [])
        branched = exchange(other, {"type": "history_branch", "branch": attached["branch"],
                                    "before": None, "limit": 100}, "history")
        self.assertEqual(identify_lines(branched["page"]), [])
        denied = self.request(other, {"type": "history_branch", "branch": attached["branch"],
                                      "before": entry_ids[0], "limit": 100})
        self.assertIn("InvalidAnchor", denied["error"])

        for item in interactions(hidden)["inventory"]:
            self.assertIsNone(item["known_cursed"])
            self.assertIsNone(item["known_protected"])
            self.assertIsNone(item["known_equipment"])
        for item in items(hidden, "armor"):
            self.assertEqual(item["identity"], "item.unknown")
            self.assertEqual(item["knowledge"]["buc"], "item.buc.unknown")
            self.assertTrue(all(value is None for value in item["knowledge"]["enchantments"].values()))
            self.assertTrue(all(value is None for value in item["knowledge"]["condition"].values()))
        self.assertFalse(restored["state"]["wizard_game"])

    def damage_ring_package(self):
        package = self.package()
        path = package / "scenario.toml"
        manifest = tomllib.loads(path.read_text(encoding="utf-8"))
        # A bounded birth policy forces the negative branch without wizard edits.
        # Exhaustive -1/+1/+2 distribution belongs to equipment_generation tests.
        manifest["archetypes"]["ring"] = {
            "name": "ring of increase damage", "identity": "item.ring.damage",
            "class": "ring", "magical": True, "stackable": False,
            "appearance_pool": "rings",
            "equipment_generation": {"kind": "signed_potency", "negative": 1, "positive": 0},
            "equipment": {"slot": "ring", "modifiers": [], "potency_modifiers": [
                {"scope": "always", "op": {"kind": "add",
                 "stat": {"kind": "attack_damage_roll_bonus"}, "value": 1}}]},
        }
        manifest["appearance_pools"]["rings"] = {"appearances": [{"name": "agate ring"}]}
        manifest["archetypes"]["identify"]["readable"]["identify"] = ["ring", "wand"]
        path.write_text(toml_source(manifest), encoding="utf-8")
        region_path = package / "regions/1.toml"
        region = tomllib.loads(region_path.read_text(encoding="utf-8"))
        # Ordinary pickup keeps the two rings and the device genuinely unknown.
        region["items"] = [
            {"id": i, "at": [1, 2, 0], "archetype": name, "quantity": quantity}
            for i, (name, quantity) in enumerate(
                [("ring", 1), ("ring", 1), ("ember", 1), ("identify", 2)], 10)
        ]
        region_path.write_text(toml_source(region), encoding="utf-8")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
        return package

    @non_graphical
    def test_ring_wear_paid_union_choice_curse_and_source_free_restart(self):
        package = self.damage_ring_package()
        server = self.server("--checkpoint-interval", 1, scenario=package)
        owner, first = self.client()
        initial = self.collect(owner, first)
        ring, spare = [item["id"] for item in items(initial, "ring")]
        wand = items(initial, "wand")[0]["id"]
        scroll = items(initial, "scroll")[0]["id"]

        def row(frame, item):
            return next(value for value in interactions(frame)["inventory"] if value["item"] == item)

        def execute(action):
            result = self.act(owner, action)
            self.assertIsNone(result["error"])
            return self.advance(owner, [])

        worn = execute({"type": "equip", "item": ring, "slot": 2})
        self.assertEqual(row(worn, ring)["equipped_slot"], 2)
        self.assertTrue(all(not item["identified"] for item in items(worn, "ring")))
        self.assertTrue(all(item["name"] == "agate ring" for item in items(worn, "ring")))
        self.assertIsNone(row(worn, ring)["known_cursed"])
        self.assertIsNone(row(worn, ring)["known_equipment"])
        pending = self.act(owner, {"type": "read", "item": scroll})
        self.assertIsNone(pending["error"])
        choice = interactions(pending)["identification"]
        self.assertEqual(choice["classes"], ["ring", "wand"])
        self.assertEqual(set(choice["items"]), {ring, spare, wand})
        self.assertEqual(items(pending, "scroll")[0]["quantity"], "1")
        self.assertIsNone(self.request(owner, {"type": "save"})["error"])
        owner.stop()
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        owner, restored = self.client()
        self.assertEqual(interactions(restored)["identification"], choice)
        self.assertEqual(interactions(restored)["inventory"], interactions(pending)["inventory"])
        spectator, hidden = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertIsNone(interactions(hidden)["identification"])
        self.assertTrue(all(value["known_equipment"] is None and value["known_cursed"] is None
                            for value in interactions(hidden)["inventory"]))
        learned = self.act(owner, {"type": "identify", "choice": choice["choice"], "item": ring})
        self.assertIsNone(learned["error"])
        self.assertEqual(observation(learned)["tick"], observation(restored)["tick"])
        self.assertIsNone(interactions(learned)["identification"])
        self.assertTrue(all(item["identified"] for item in items(learned, "ring")))
        self.assertIsNotNone(row(learned, ring)["known_equipment"])
        modifiers = row(learned, ring)["known_equipment"]["modifiers"]
        self.assertEqual(len(modifiers), 1)
        fields = {field["id"]: field["value"] for field in modifiers[0]["fields"]}
        self.assertEqual(fields["stat"], {"type": "text", "value": "attack_damage_roll_bonus"})
        self.assertEqual(fields["value"], {"type": "signed", "value": "-1"})
        self.assertTrue(row(learned, ring)["known_cursed"])
        self.assertIsNone(row(learned, spare)["known_equipment"])
        self.assertIsNone(row(learned, spare)["known_cursed"])
        self.assertIsNone(charges(learned, wand))
        # Failure to remove an unknown second ring reveals only that instance's
        # curse, never its numeric modifier; type knowledge is already shared.
        second = execute({"type": "equip", "item": spare, "slot": 3})
        self.assertIsNone(row(second, spare)["known_cursed"])
        failed = self.act(owner, {"type": "unequip", "item": spare})
        self.assertEqual(row(failed, spare)["equipped_slot"], 3)
        self.assertTrue(row(failed, spare)["known_cursed"])
        self.assertIsNone(row(failed, spare)["known_equipment"])
        hidden = self.snapshot(spectator)
        # Per-instance facts belong to the controlling observer, even though
        # the established public name and identified affordance remain visible.
        self.assertTrue(any(item["knowledge"]["buc"] == "item.buc.cursed"
                            for item in items(failed, "ring")))
        unknown_knowledge = {
            "buc": "item.buc.unknown",
            "enchantments": {"hit": None, "damage": None, "armor": None, "potency": None},
            "condition": {"corrosion": None, "armor_deterioration": None, "protected": None},
        }
        for item in items(hidden, "ring"):
            self.assertEqual(item["knowledge"], unknown_knowledge)
            self.assertEqual(item["identity"], "item.unknown")
            source = next(value for value in items(failed, "ring") if value["id"] == item["id"])
            for field in ("name", "identified", "known_currency", "known_supply"):
                self.assertEqual(item[field], source[field])
        for value in interactions(hidden)["inventory"]:
            self.assertIsNone(value["known_cursed"])
            self.assertIsNone(value["known_equipment"])
        self.assertFalse(failed["state"]["wizard_game"])

    def test_native_polymorph_direction_or_self_cancel_and_paid_self_reopen(self):
        # One genuine OS-key boundary owns the new dual-aim affordance. Text's
        # separate process owner covers source deletion and exact-request retry.
        package = polymorph.prepare(self)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client()
        carried = self.collect(probe, initial)
        wand, = items(carried, "wand")
        scroll, = items(carried, "scroll")
        before_read = checkpoint(self, probe)
        read = self.act(probe, {"type": "read", "item": scroll["id"]})
        self.assertIsNone(read["error"])
        pending = self.advance(probe, [])
        read_ticks = checkpoint(self, probe)["tick"] - before_read["tick"]
        self.assertGreater(read_ticks, 0)
        choice = interactions(pending)["identification"]
        self.assertEqual(choice["classes"], ["wand"])
        self.assertEqual(choice["items"], [wand["id"]])
        learned = self.act(probe, {"type": "identify", "choice": choice["choice"], "item": wand["id"]})
        self.assertIsNone(learned["error"])
        known = self.advance(probe, [])
        self.assertTrue(items(known, "wand")[0]["identified"])
        self.assertEqual(charges(known, wand["id"]), 3)
        affordance = next(row for row in interactions(known)["inventory"] if row["item"] == wand["id"])
        self.assertEqual(affordance["device_activation"], "direction_or_self")
        self.assertIsNone(self.request(probe, {"type": "release_control"})["error"])
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        shown = self.ascii_frame(window, lambda frame: frame["has_control"] and not frame["busy"]
                                 and frame["can_admit_intention"])
        native = self.native_keys(window)
        if shown["messages"]["more"]:
            shown = self.native_press(window, native, "Escape", "escape")
        before = checkpoint(self, probe)
        born = actor_creature(before)
        self.assertEqual(born["build"]["body_build"]["active"]["id"], polymorph.BASE)
        menu = self.native_press(window, native, "z", "zap")
        self.assertEqual(len(menu["item_rows"]), 1)
        self.assertIn("charges: 3", menu["item_rows"][0])
        aimed = self.native_press(window, native, "Return", "enter")
        self.assertEqual(aimed["zap_item"], wand["id"])
        self.assertEqual(aimed["state"], shown["state"], "opening dual aim is free")
        cancelled = self.native_press(window, native, "Escape", "escape")
        self.assertIsNone(cancelled["zap_item"])
        self.assertEqual(cancelled["state"], shown["state"])
        self.assertEqual(charges(cancelled, wand["id"]), 3)
        self.assertEqual(checkpoint(self, probe), before, "Escape spends no time, charge or form draw")
        self.native_press(window, native, "z", "zap")
        aimed = self.native_press(window, native, "Return", "enter")
        self.assertEqual(aimed["zap_item"], wand["id"])
        # Unshifted period selects explicit Self in dual aim instead of
        # waiting or emitting a zero direction.
        changed = self.native_press(window, native, "period", "period",
                                    wait_for_ready=True, wait_for_admission=True)
        self.assertIsNone(changed["zap_item"])
        self.assertEqual(charges(changed, wand["id"]), 2)
        self.assertTrue(changed["window_open"])
        self.assertFalse(changed["state"]["wizard_game"])
        self.assertEqual(observation(changed)["combat"]["own_stats"]["attributes"]["strength"], 3)
        saved = checkpoint(self, probe)
        transformed = actor_creature(saved)
        self.assertEqual(saved["tick"] - before["tick"], read_ticks)
        self.assertEqual(transformed["build"]["body_build"]["active"]["id"], polymorph.FORM)
        self.assertEqual(polymorph.personal(transformed), polymorph.personal(born))
        self.assertEqual(transformed["earned_progress"], born["earned_progress"])
        window.stop(save=False)
        probe.stop(save=False)
        server.stop(save=False)
        self.server("--checkpoint-interval", 1, scenario=package, seed=None)
        probe, restored = self.client(observe=True)
        self.assertEqual(checkpoint(self, probe), saved)
        self.assertEqual(charges(restored, wand["id"]), 2)
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        reopened = self.ascii_frame(window, lambda frame: frame["has_control"] and not frame["busy"]
                                    and frame["can_admit_intention"])
        self.assertTrue(reopened["window_open"])
        self.assertIsNone(reopened["zap_item"])
        self.assertEqual(charges(reopened, wand["id"]), 2)
        self.assertEqual(observation(reopened)["combat"]["own_stats"]["attributes"]["strength"], 3)
        self.assertEqual(checkpoint(self, probe), saved, "reopening the native UI cannot pay twice")

    def test_native_scroll_read_announces_only_newly_learned_identity(self):
        server = self.server("--checkpoint-interval", 0, wizard=True, scenario="rogue", seed=42)
        wizard = self.wizard()
        self.wizard_command(wizard, "item give self identity item.scroll.aggravate-monster")
        window, first = self.window()
        initial, = items(first, "scroll")
        self.assertFalse(initial["identified"])
        self.assertNotIn("aggravate monster", json.dumps(first["state"]))

        def settled_window(frame):
            # Queue admission can reopen while the old observation still
            # shows pickup recovery. A later replacement can close the picker.
            return (frame["state"] and not frame["busy"] and frame["can_admit_intention"]
                    and frame["observation_current"] and frame["character_ready"]
                    and not frame["intentions"]
                    and int(observation(frame)["combat"]["recovery_remaining"]) == 0)

        def read_only_scroll(frame):
            previous, = items(frame, "scroll")
            tick = int(observation(frame)["tick"])
            if frame["messages"]["more"]:
                self.key(window, "escape")
            picker = self.key(window, "read")
            self.assertEqual(len(picker["item_rows"]), 1)
            self.assertIn(previous["name"], picker["item_rows"][0])
            def finished(current):
                return (settled_window(current) and int(observation(current)["tick"]) > tick
                        and not items(current, "scroll") and not current["intentions"])
            after = self.key(window, "enter")
            return after if finished(after) else self.ascii_frame(window, finished)

        learned = read_only_scroll(first)
        if learned["messages"]["more"]:
            self.key(window, "escape")
        self.key(window, "commands")
        window.write(json.dumps({"type": "text", "text": "discoveries"}))
        self.ascii_frame(window, lambda f: f.get("command_line") == "discoveries")
        window.write(json.dumps({"type": "key", "key": "enter"}))
        discoveries = self.ascii_frame(window, lambda f: f["discovery_rows"] is not None and not f["busy"])
        self.assertIn(f'{initial["name"]} -> scroll of aggravate monster', discoveries["discovery_rows"])
        self.key(window, "escape")

        self.wizard_command(wizard, "item spawn here identity item.scroll.scare-monster")
        visible = self.ascii_frame(window, lambda f: settled_window(f) and any(
            row["position"] == observation(f)["position"] and row["item"]["class"] == "scroll"
            for row in observation(f)["ground_items"]))
        ground, = [row["item"] for row in observation(visible)["ground_items"]
                   if row["position"] == observation(visible)["position"] and row["item"]["class"] == "scroll"]
        self.assertFalse(ground["identified"])
        picked = self.key(window, "pickup")
        if not (settled_window(picked) and items(picked, "scroll")):
            picked = self.ascii_frame(window, lambda f: settled_window(f) and items(f, "scroll"))
        carried, = items(picked, "scroll")
        self.assertEqual(carried["name"], ground["name"])
        self.assertFalse(carried["identified"])
        # A normal transfer curses a scare scroll. The reversal wail, not
        # ordinary laughter, is the observable witness to that exact path.
        scare = read_only_scroll(picked)
        self.assertIn("You hear a drawn-out wail", scare["messages"]["turn"])
        self.assertNotIn("scare monster", scare["messages"]["turn"])
        self.assertNotIn("scare monster", json.dumps(scare["history"]))

        self.wizard_command(wizard, "item give self identity item.scroll.aggravate-monster")
        again = self.ascii_frame(window, lambda f: settled_window(f) and items(f, "scroll"))
        known, = items(again, "scroll")
        self.assertTrue(known["identified"])
        reread = read_only_scroll(again)
        announcement = "You recognize the scroll of aggravate monster."
        self.flush_save()
        self.assertEqual(learned["messages"]["turn"].count(announcement), 1)
        self.assertNotIn(announcement, reread["messages"]["turn"])
        def history_cues():
            probe, _ = self.client(observe=True)
            probe.write(json.dumps({"type": "request", "request": {
                "type": "history", "before": None, "limit": 50}}))
            page = self.frame(probe, lambda f: (f.get("message") or {}).get("type") == "history")
            probe.stop(save=False)
            return recorded(page["message"]["page"]["entries"])

        # The live snapshot need not contain a foreign action's private cue;
        # query the actual History page, as the ASCII History screen does.
        archived = history_cues()
        self.assertEqual(archived.count(perceived("recognized", name="scroll of aggravate monster")), 1)
        self.assertEqual([sound["sound"] for sound in perceptions(archived, "magic_sound")], ["wail"])

        # No checkpoint: verify literal narration by replaying the paid journal,
        # then reading it from a newly connected ASCII process.
        wizard.stop(save=False)
        window.stop(save=False)
        server.stop(save=False)
        self.server("--checkpoint-interval", 0, seed=None)
        self.assertEqual(history_cues(), archived)

    def test_native_discoveries_retains_consumed_scroll_appearance(self):
        package = self.package()
        server = self.server(scenario=package)
        owner, initial = self.client()
        scroll = next(row["item"] for row in observation(initial)["ground_items"]
                      if row["item"]["class"] == "scroll")
        self.assertIsNone(self.act(owner, {"type": "take", "item": scroll["id"], "quantity": None})["error"])
        frame = self.advance(owner, ())
        for _ in range(3):
            carried, = items(frame, "scroll")
            self.assertIsNone(self.act(owner, {"type": "read", "item": carried["id"]})["error"])
            choice = interactions(self.advance(owner, ()))["identification"]
            self.assertIsNone(self.act(owner, {"type": "identify", "choice": choice["choice"],
                                               "item": None})["error"])
            frame = self.advance(owner, ())
        self.assertEqual(items(frame, "scroll"), [])
        self.assertIsNone(self.request(owner, {"type": "save"})["error"])
        owner.stop()
        server.stop(save=False)
        shutil.rmtree(package)
        self.server(seed=None)
        window, before = self.window()
        self.key(window, "commands")
        window.write(json.dumps({"type": "text", "text": "discoveries"}))
        self.ascii_frame(window, lambda f: f.get("command_line") == "discoveries")
        window.write(json.dumps({"type": "key", "key": "enter"}))
        page = self.ascii_frame(window, lambda f: f.get("discovery_rows") is not None and not f["busy"])
        self.assertIn(f'{scroll["name"]} -> scroll of identify wand', page.get("discovery_rows") or [])
        self.assertEqual(page["state"], before["state"])
        self.key(window, "escape")
        self.key(window, "commands")
        window.write(json.dumps({"type": "text", "text": "discoveries"}))
        self.ascii_frame(window, lambda f: f.get("command_line") == "discoveries")
        window.write(json.dumps({"type": "key", "key": "enter"}))
        reopened = self.ascii_frame(window, lambda f: f.get("discovery_rows") is not None and not f["busy"])
        self.assertEqual(reopened["discovery_rows"], page["discovery_rows"])
        self.assertEqual(reopened["discovery_rows"], [f'{scroll["name"]} -> scroll of identify wand'])

    def test_native_identify_scroll_explains_empty_choice(self):
        self.server(scenario=self.package())
        owner, initial = self.client()
        scroll = next(row["item"] for row in observation(initial)["ground_items"]
                      if row["item"]["class"] == "scroll")
        self.assertIsNone(self.act(owner, {"type": "take", "item": scroll["id"], "quantity": None})["error"])
        self.advance(owner, ())
        self.assertIsNone(self.request(owner, {"type": "release_control"})["error"])
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"])
        self.ascii_frame(window, lambda frame: frame["has_control"] and not frame["busy"])
        self.key(window, "read")
        window.write(json.dumps({"type": "key", "key": "enter"}))
        choice = self.ascii_frame(window, lambda frame: frame.get("identification") is not None)
        self.assertEqual(choice["identification"]["classes"], ["wand"])
        self.assertEqual(choice["identification_rows"], [])
        self.assertEqual(choice.get("identification_empty_message"),
                         "No wands in your pack can be identified.")
        self.assertNotIn("It was an item.", choice["messages"]["turn"])
        self.key(window, "escape")

    def test_native_paid_choice_reopens_and_direction_cancel_keeps_exact_charges(self):
        package = self.package()
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client()
        carried = self.collect(probe, initial)
        self.assertEqual(len(items(carried, "wand")), 2)
        self.assertIsNone(self.request(probe, {"type": "release_control"})["error"])
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        shown = self.ascii_frame(window, lambda frame: frame["has_control"] and not frame["busy"])
        native = self.native_keys(window)
        if shown["messages"]["more"]:
            self.native_press(window, native, "Escape", "escape")
        opened = self.native_press(window, native, "r", "read")
        self.assertEqual(len(opened["item_rows"]), 1)
        self.assertEqual(opened["state"], shown["state"], "opening Read preserves the exact native picture")
        self.assertDisclosedStateEqual(opened["state"], carried["state"])
        choice = self.native_press(window, native, "Return", "enter", wait_for_ready=True)
        self.assertEqual(choice["identification"]["classes"], ["wand"])
        self.assertEqual(len(choice["identification_rows"]), 2)
        self.assertEqual(items(choice, "scroll")[0]["quantity"], "2")
        aborted = self.native_press(window, native, "Escape", "escape", wait_for_ready=True)
        self.assertIsNone(aborted["identification"])
        self.assertNotIn("You identify the ", aborted["messages"]["turn"])
        self.assertEqual(items(aborted, "scroll")[0]["quantity"], "2", "paid cancellation cannot refund a scroll")
        self.assertEqual(observation(aborted)["tick"], observation(choice)["tick"], "answering a paid choice costs no second turn")
        self.native_press(window, native, "r", "read")
        choice = self.native_press(window, native, "Return", "enter", wait_for_ready=True)
        choice_token = choice["identification"]["choice"]
        self.assertEqual(items(choice, "scroll")[0]["quantity"], "1")
        self.assertIsNone(self.request(probe, {"type": "save"})["error"])
        window.stop()
        probe.stop()
        server.stop(save=False)
        shutil.rmtree(package)
        self.assertFalse(package.exists())
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)

        # The actual spectator window cannot present or answer the owner's paid choice.
        spectator, viewed = self.window(token=SPECTATOR_TOKEN)
        self.assertIsNone(viewed["identification"])
        self.assertEqual(viewed["identification_rows"], [])
        self.assertTrue(all(row["charges"] is None for row in interactions(viewed)["inventory"]))
        self.assertIn("read-only", self.key(spectator, "read")["status"])
        spectator.stop()

        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        restored = self.ascii_frame(window, lambda frame: frame["has_control"] and not frame["busy"])
        self.assertEqual(restored["identification"], choice["identification"])
        self.assertDisclosedStateEqual(restored["state"], choice["state"])
        native = self.native_keys(window)
        self.native_press(window, native, "Down", "down")
        identified = self.native_press(window, native, "Return", "enter", wait_for_ready=True)
        first, second = items(identified, "wand")
        self.assertIsNone(identified["identification"])
        old_name = next(item["name"] for item in items(restored, "wand") if item["id"] == second["id"])
        cue = f'You identify the {old_name}: {second["name"]} [charges: 3].'
        self.assertEqual(identified["messages"]["turn"].count(cue), 1, identified["messages"])
        self.assertEqual(charges(identified, second["id"]), 3)
        self.assertIsNone(charges(identified, first["id"]))
        self.assertTrue(first["identified"] and second["identified"])
        self.assertEqual(restored["identification"]["choice"], choice_token)
        menu = self.native_press(window, native, "z", "zap")
        self.assertEqual(len(menu["item_rows"]), 2)
        self.assertNotIn("charges", menu["item_rows"][0])
        self.assertIn("charges: 3", menu["item_rows"][1])
        self.native_press(window, native, "Down", "down")
        aimed = self.native_press(window, native, "Return", "enter")
        self.assertEqual(aimed["zap_item"], second["id"])
        cancelled = self.native_press(window, native, "Escape", "escape")
        self.assertEqual(cancelled["state"], identified["state"], "aim cancellation is free")
        self.assertIsNone(cancelled["zap_item"])
        self.native_press(window, native, "z", "zap")
        self.native_press(window, native, "Down", "down")
        self.native_press(window, native, "Return", "enter")
        fired = self.native_press(window, native, "Right", "right", wait_for_ready=True)
        self.assertEqual(charges(fired, second["id"]), 2)
        self.assertIsNone(charges(fired, first["id"]))
        completion = f'You zap the {second["name"]} [last known charges: 3].'
        self.assertEqual(fired["messages"]["turn"].count(completion), 1,
                         fired["messages"])
        self.assertEqual(len(items(fired, "wand")), 2)
        self.assertIsNone(fired["zap_item"])
        self.assertTrue(fired["window_open"])
        self.assertFalse(fired["state"]["wizard_game"])

    @non_graphical
    def test_paid_device_preparation_reopens_without_sources_or_second_charge(self):
        package = self.package(peer=True)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        peer, _ = self.client(actor=2)
        subject, initial = self.client()
        carried = self.collect(subject, initial, [peer])
        wand = items(carried, "wand")[0]
        started = self.act(subject, {"type": "zap", "item": wand["id"], "aim": {"kind": "direction", "direction": "east"}})
        self.assertIsNone(started["error"])
        self.assertIsNotNone(observation(started)["interactions"]["preparation"])
        self.assertIsNone(self.request(subject, {"type": "release_control"})["error"])
        paused = self.snapshot(subject)
        if not any(row["phase"] == "paused" for row in paused["intentions"]):
            paused = self.frame(subject, lambda frame: any(row["phase"] == "paused" for row in frame["intentions"]))
        saved = checkpoint(self, subject)
        pending = saved["actors"]["1"]["pending"]
        self.assertFalse(pending["active"])
        self.assertEqual(pending["plan"]["kind"], "zap")
        self.assertEqual(pending["plan"]["charges"], 3)
        self.assertGreater(pending["remaining"], 0)
        subject.stop()
        peer.stop()
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        peer, _ = self.client(actor=2)
        subject, restored = self.client()
        self.assertEqual(restored["intentions"], paused["intentions"])
        self.assertEqual(checkpoint(self, subject), saved, "source-free reopen must preserve the exact paid ray plan and RNG")
        resume_mark = len(subject.transcript)
        self.assertIsNone(self.command(subject, {"type": "resume_intention"})["error"])
        completed = self.advance(subject, [peer])
        phases = self.item_work_phases(subject, resume_mark, "zap")
        self.assertEqual([name for phase, name in phases if phase == "completion"], [wand["name"]])
        final = checkpoint(self, subject)
        self.assertIsNone(final["actors"]["1"]["pending"])
        device = final["items"][str(pending["plan"]["item"])]
        self.assertEqual(device["charges"], 2)
        self.assertEqual(device["origin"], {"recipe": "ember"})
        self.assertEqual(device["spec"]["device"]["capacity"], 3)
        self.assertNotIn("initial_charges", device["spec"]["device"])
        self.assertNotIn("equipment_generation", device["spec"])
        self.assertNotIn("initialization", device)
        self.assertEqual(len(items(completed, "wand")), 2)
        self.assertFalse(completed["state"]["wizard_game"])


    @non_graphical
    def test_known_paid_device_completion_follows_character_after_control_handoff(self):
        self.server(scenario=self.starting_wand_package(peer=True))
        peer, _ = self.client(actor=2)
        original, initial = self.client(actor=1)
        watcher, _ = self.client(SPECTATOR_TOKEN, observe=True, actor=1)
        wand, = items(initial, "wand")
        self.assertEqual(charges(initial, wand["id"]), 3)
        started = self.act(original, {"type": "zap", "item": wand["id"],
                                      "aim": {"kind": "direction", "direction": "east"}})
        self.assertIsNone(started["error"])
        self.assertIsNotNone(interactions(started)["preparation"])
        self.assertIsNone(self.request(original, {"type": "release_control"})["error"])
        paused = self.snapshot(original)
        if not any(row["phase"] == "paused" for row in paused["intentions"]):
            paused = self.frame(original, lambda f: any(row["phase"] == "paused" for row in f["intentions"]))
        successor, attached = self.client(actor=1)
        self.assertEqual(attached["intentions"], paused["intentions"])
        self.assertEqual(charges(attached, wand["id"]), 3)
        self.snapshot(watcher)
        self.snapshot(peer)
        marks = len(successor.transcript), len(watcher.transcript), len(peer.transcript)
        self.assertIsNone(self.command(successor, {"type": "resume_intention"})["error"])
        final = self.advance(successor, [peer])
        self.snapshot(watcher)
        self.snapshot(peer)
        self.assertEqual(charges(final, wand["id"]), 2)
        own = self.item_work_phases(successor, marks[0], "zap")
        observed = self.item_work_phases(watcher, marks[1], "zap")
        self.assertEqual([phase for phase, _ in own], ["start", "completion"])
        self.assertEqual([phase for phase, _ in observed], ["start", "completion"])
        self.assertEqual(own[0][1].get("last_known_charges"), 3)
        self.assertNotIn("last_known_charges", observed[0][1])
        self.assertEqual(own[1][1], "wand of embers [last known charges: 3]")
        self.assertEqual(observed[1][1], "wand of embers")
        self.assertEqual(self.item_work_phases(peer, marks[2], "zap"), [])

    def recorded_action(self, owner, action):
        self.assertIsNone(self.act(owner, action)["error"])
        return self.advance(owner, [])

    @non_graphical
    def test_headless_nothing_direction_and_identified_self(self):
        package = prepare_self_device(self)
        self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client()
        for ground in observation(initial)["ground_items"]:
            self.recorded_action(probe, {"type": "take", "item": ground["item"]["id"], "quantity": None})
        carried = self.snapshot(probe)
        first, second = items(carried, "wand")
        scroll, = items(carried, "scroll")
        self.assertTrue(all(not row["identified"] for row in items(carried, "wand")))
        modes = {row["item"]: row["device_activation"] for row in interactions(carried)["inventory"]}
        self.assertEqual(modes[first["id"]], "direction")
        self.assertEqual(modes[second["id"]], "direction")
        before = checkpoint(self, probe)
        self.assertEqual(before["actors"]["1"]["turn_ticks"], 100)
        self.assertEqual(sorted(before["items"][str(i)]["charges"] for i in (30, 31)), [3, 3])
        self.recorded_action(probe, {"type": "zap", "item": first["id"], "aim": {"kind": "direction", "direction": "east"}})
        spent = self.snapshot(probe)
        after = checkpoint(self, probe)
        self.assertEqual(int(observation(spent)["tick"]), int(observation(carried)["tick"]) + 100)
        self.assertEqual(sorted(after["items"][str(i)]["charges"] for i in (30, 31)), [2, 3])
        self.assertEqual(after["draws"], before["draws"])
        self.assertEqual(observation(spent)["combat"]["own_stats"]["conditions"],
                         observation(carried)["combat"]["own_stats"]["conditions"])
        self.assertTrue(all(not row["identified"] for row in items(spent, "wand")))
        self.assertIsNone(charges(spent, first["id"]))
        self.recorded_action(probe, {"type": "read", "item": scroll["id"]})
        self.assertIsNotNone(interactions(self.snapshot(probe))["identification"])
        choice = interactions(self.snapshot(probe))["identification"]
        self.recorded_action(probe, {"type": "identify", "choice": choice["choice"], "item": first["id"]})
        learned = self.snapshot(probe)
        self.assertEqual(charges(learned, first["id"]), 2)
        self.assertIsNone(charges(learned, second["id"]))
        self.assertTrue(all(row["identified"] for row in items(learned, "wand")))
        modes = {row["item"]: row["device_activation"] for row in interactions(learned)["inventory"]}
        self.assertEqual(modes[first["id"]], "self_target")
        self.assertEqual(modes[second["id"]], "self_target")
        spectator, followed = self.client(SPECTATOR_TOKEN, observe=True)
        followed_modes = {row["item"]: row["device_activation"] for row in interactions(followed)["inventory"]}
        self.assertEqual(followed_modes, modes)
        known_before = checkpoint(self, probe)
        self.assertEqual(known_before["actors"]["1"]["turn_ticks"], 100)
        self.recorded_action(probe, {"type": "zap", "item": first["id"], "aim": {"kind": "self_target"}})
        final = self.snapshot(probe)
        self.assertEqual(int(observation(final)["tick"]), int(observation(learned)["tick"]) + 100)
        self.assertEqual(charges(final, first["id"]), 1)
        self.assertIsNone(charges(final, second["id"]))
        self.assertFalse(final["state"]["wizard_game"])
        messages = [json.loads(line).get("message") for line in probe.transcript if line.startswith("{")]
        self.self_device_sample = next(message for message in reversed(messages)
                                      if message and message["type"] == "snapshot")

    @non_graphical
    def test_headless_drain_weak_attempt_spends_time_not_charge_or_identity(self):
        package = prepare_imported_drain(self, weak=True)
        self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client()
        self.collect(probe, initial)
        before = self.snapshot(probe)
        self.assertEqual(len(items(before, "wand")), 2)
        self.assertEqual(len(items(before, "scroll")), 1)
        self.assertEqual(observation(before)["ground_items"], [])
        wand = items(before, "wand")[0]
        self.assertEqual(int(observation(before)["combat"]["hp"]), 1)
        self.assertEqual(int(observation(before)["combat"]["max_hp"]), 1)
        self.assertEqual(observation(before)["combat"]["own_stats"]["attributes"]["speed"], 0)
        saved = checkpoint(self, probe)
        self.assertEqual(saved["actors"]["1"]["turn_ticks"], 100)
        self.assertTrue(all(3 <= saved["items"][key]["charges"] <= 7 for key in ("30", "31")))
        for attempt in range(2):
            self.recorded_action(probe, {"type": "zap", "item": wand["id"],
                                         "aim": {"kind": "direction", "direction": "east"}})
            after = self.snapshot(probe)
            after_saved = checkpoint(self, probe)
            self.assertEqual(int(observation(after)["tick"]), int(observation(before)["tick"]) + 100 * (attempt + 1))
            self.assertEqual(int(observation(after)["combat"]["hp"]), 1)
            self.assertEqual(after_saved["draws"], saved["draws"])
            for key in ("30", "31"):
                self.assertEqual(after_saved["items"][key]["charges"], saved["items"][key]["charges"])
            self.assertTrue(all(not item["identified"] for item in items(after, "wand")))
            self.assertTrue(all(row["device_activation"] == "direction" for row in interactions(after)["inventory"] if row["zappable"]))
            self.assertIsNone(charges(after, wand["id"]))
            self.assertFalse(after["state"]["wizard_game"])
        messages = [json.loads(line).get("message") for line in probe.transcript if line.startswith("{")]
        self.drain_refusal_sample = next(message for message in reversed(messages)
            if message and message["type"] == "snapshot"
            and message["snapshot"]["state"]["observation"]["interactions"]["refused"])

    @non_graphical
    def test_headless_hallucination_visual_cadence_and_source_free_reopen(self):
        package = prepare_imported_hallucination(self)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client(actor=1)
        peer, _ = self.client(actor=2)
        initial = acquire_hallucination_doses(self, probe, peer, initial,
                                              lambda a, b: self.advance(a, [b]))
        start_tick = int(observation(initial)["tick"])
        ids = hallucination_initial_items(self, initial)
        initial_ground = observation(initial)["ground_items"][0]["item"]["id"]
        initial_actor = next(row["id"] for row in observation(initial)["visible_actors"]
                             if row["name"] == "actual visible peer")
        pending = self.act(probe, {"type": "drink", "item": ids["hallucination"]})
        # Admission captures paid work at the post-pickup tick. The external
        # peer holds completion, so this is a genuine pre-draw baseline.
        self.assertIsNone(pending["error"])
        self.assertIn(int(observation(pending)["tick"]), (start_tick, start_tick + 50))
        self.assertIsNone(hallucination_condition(pending, "rogue.hallucinating"))
        self.assertTrue(pending["intentions"], "the first paid dose must be admitted")
        before = checkpoint(self, probe)
        self.assertEqual(before["tick"], start_tick + 50)
        self.assertIsNone(before["actors"]["1"]["hallucination"])
        first = self.advance(probe, [peer])
        self.assertEqual(int(observation(first)["tick"]) - start_tick, 100)
        assert_hallucination_sample(self, observation(first), 0)
        self.assertEqual(hallucination_item(first, ids["hallucination"])["quantity"], "5")
        self.assertEqual(hallucination_item(first, ids["hallucination"])["name"], "potion of hallucination")
        self.assertTrue(hallucination_item(first, ids["hallucination"])["identified"])
        self.assertEqual(observation(first)["ground_items"][0]["item"]["id"], initial_ground)
        self.assertEqual({row["id"] for row in observation(first)["visible_actors"]
                          if row["id"] != observation(first)["self_target"]}, {initial_actor})
        saved_first = checkpoint(self, probe)
        self.assertNotEqual(saved_first["draws"], before["draws"])
        clock = saved_first["actors"]["1"]["hallucination"]
        self.assertEqual((clock["phase"], clock["period"], clock["remaining_to_shift"]), (0, 100, 100))
        for _ in range(3):
            self.assertDisclosedStateEqual(self.snapshot(probe)["state"], first["state"])
            self.assertEqual(checkpoint(self, probe), saved_first)
        first = self.snapshot(probe)
        self.hallucination_samples = {"visual": self.hallucination_snapshot_sample(probe, first)}
        self.assertIsNone(self.act(probe, {"type": "drink", "item": ids["hallucination"]})["error"])
        second = self.advance(probe, [peer])
        self.assertEqual(int(observation(second)["tick"]) - start_tick, 200)
        assert_hallucination_sample(self, observation(second), 0)
        extension = hallucination_deadline(second, "rogue.hallucinating") - hallucination_deadline(first, "rogue.hallucinating")
        self.assertIn(extension, range(80800, 89201, 100))
        saved = checkpoint(self, probe)
        next_clock = saved["actors"]["1"]["hallucination"]
        self.assertEqual(next_clock["generation"], clock["generation"])
        self.assertEqual((next_clock["phase"], next_clock["period"], next_clock["remaining_to_shift"]), (1, 100, 100))
        self.assertNotEqual(saved["draws"], saved_first["draws"])
        before_redraw = int(observation(first)["tick"]) + FIRST_DISGUISE_TICKS - 100
        unchanged = self.hallucination_wait_until(probe, peer, before_redraw)
        assert_hallucination_sample(self, observation(unchanged), 0)
        shifted = self.hallucination_wait_until(probe, peer, before_redraw + 100)
        assert_hallucination_sample(self, observation(shifted), 1)
        shifted_saved = checkpoint(self, probe)
        self.assertEqual(shifted_saved["draws"], saved["draws"])
        self.assertEqual(shifted_saved["actors"]["1"]["hallucination"]["generation"], clock["generation"])
        saved = shifted_saved
        shifted = self.snapshot(probe)
        self.hallucination_samples["extended"] = self.hallucination_snapshot_sample(probe, shifted)
        remembered = self.hallucination_memory(probe, shifted)
        probe.stop(save=False)
        peer.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        probe, restored = self.client(actor=1)
        self.assertEqual(checkpoint(self, probe), saved, "source-free reopen keeps real cadence and RNG")
        assert_hallucination_sample(self, observation(restored), 1)
        self.assertEqual(self.hallucination_memory(probe, restored), remembered)
        peer, _ = self.client(actor=2)
        self.assertIsNone(self.act(probe, {"type": "drink", "item": ids["extra"]})["error"])
        cured = self.advance(probe, [peer])
        self.assertIsNone(hallucination_condition(cured, "rogue.hallucinating"))
        self.assertIsNone(checkpoint(self, probe)["actors"]["1"]["hallucination"])
        self.assertIsNone(observation(cured)["ground_items"][0]["presentation"])
        self.assertEqual(observation(cured)["ground_items"][0]["item"]["name"], "gold coin")
        self.assertTrue(any(row["name"] == "actual visible peer" for row in observation(cured)["visible_actors"]))
        cured = self.snapshot(probe)
        self.hallucination_samples["cured"] = self.hallucination_snapshot_sample(probe, cured)
        self.assertFalse(cured["state"]["wizard_game"])

    @non_graphical
    def test_headless_torch_control_fuel_drop_and_source_free_reopen(self):
        package = prepare_imported_torch(self)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client()
        self.collect(probe, initial)
        carried = self.snapshot(probe)
        torch, = observation(carried)["inventory"]
        target = torch["id"]
        self.assertEqual(torch["class"], "tool")
        self.assertEqual(torch["name"], "torch")
        self.assertEqual(observation(carried)["combat"]["own_stats"]["attributes"]["speed"], 0)
        def light(frame):
            return next(row for row in interactions(frame)["inventory"] if row["item"] == target)["portable_light"]
        def ticks(frame):
            return int(observation(frame)["tick"])
        def lit_cell(frame):
            return any(cell["position"] == {"x": 3, "y": 0, "z": 0} and cell["lit"]
                       for cell in observation(frame)["visible_cells"])
        self.assertEqual(light(carried), {"remaining": "100000", "lit": False,
                                         "ignitable": False, "extinguishable": False})
        self.assertFalse(lit_cell(carried))
        self.assertEqual(checkpoint(self, probe)["actors"]["1"]["turn_ticks"], 100)
        refused = self.act(probe, {"type": "ignite", "item": target})
        self.assertIsNotNone(refused["error"])
        self.assertEqual(ticks(self.snapshot(probe)), ticks(carried))
        self.recorded_action(probe, {"type": "equip", "item": target, "slot": 5})
        held = self.snapshot(probe)
        self.assertFalse(light(held)["lit"], "equipping never auto-ignites")
        self.assertTrue(light(held)["ignitable"])
        self.assertFalse(lit_cell(held))
        self.recorded_action(probe, {"type": "ignite", "item": target})
        burning = self.snapshot(probe)
        self.assertEqual(ticks(burning), ticks(held) + 100)
        self.assertTrue(light(burning)["lit"])
        self.assertEqual(int(light(burning)["remaining"]), 100000)
        self.assertTrue(lit_cell(burning))
        def snapshot_message():
            messages = [json.loads(line).get("message") for line in probe.transcript if line.startswith("{")]
            return next(message for message in reversed(messages) if message and message["type"] == "snapshot")
        lit_sample = snapshot_message()
        self.recorded_action(probe, {"type": "wait"})
        elapsed = self.snapshot(probe)
        self.assertEqual(ticks(elapsed), ticks(burning) + 100)
        self.assertEqual(int(light(elapsed)["remaining"]), 99900)
        self.recorded_action(probe, {"type": "extinguish", "item": target})
        off = self.snapshot(probe)
        self.assertEqual(ticks(off), ticks(elapsed) + 100)
        self.assertFalse(light(off)["lit"])
        self.assertEqual(int(light(off)["remaining"]), 99800)
        self.assertFalse(lit_cell(off))
        self.torch_samples = {"lit": lit_sample, "off": snapshot_message()}
        self.recorded_action(probe, {"type": "ignite", "item": target})
        relit = self.snapshot(probe)
        self.recorded_action(probe, {"type": "unequip", "item": target})
        stowed = self.snapshot(probe)
        self.assertFalse(light(stowed)["lit"])
        self.assertFalse(light(stowed)["ignitable"])
        self.assertEqual(int(light(stowed)["remaining"]),
                         int(light(relit)["remaining"]) - (ticks(stowed) - ticks(relit)))
        self.recorded_action(probe, {"type": "equip", "item": target, "slot": 5})
        self.recorded_action(probe, {"type": "ignite", "item": target})
        before_drop = self.snapshot(probe)
        self.recorded_action(probe, {"type": "drop", "item": target})
        dropped = self.snapshot(probe)
        self.assertEqual(observation(dropped)["inventory"], [])
        self.assertTrue(lit_cell(dropped), "dropped flame remains a ground light source")
        saved = checkpoint(self, probe)
        self.assertTrue(saved["items"]["30"]["fuel"]["lit"])
        self.assertEqual(int(saved["items"]["30"]["fuel"]["remaining"]),
                         int(light(before_drop)["remaining"]) - (ticks(dropped) - ticks(before_drop)))
        self.assertFalse(dropped["state"]["wizard_game"])
        probe.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        reopened, restored = self.client()
        self.assertEqual(checkpoint(self, reopened), saved)
        self.assertTrue(lit_cell(restored))

    @non_graphical
    def test_text_nothing_unknown_direction_and_identified_self_skip(self):
        package = prepare_self_device(self)
        self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client(observe=True)
        text, _ = self.text_client()
        for ground in observation(initial)["ground_items"]:
            self.assertIn("You pick up ", text.command("take #" + ground["item"]["id"]))
        carried = self.snapshot(probe)
        first, second = items(carried, "wand")
        scroll, = items(carried, "scroll")
        self.assertTrue(all(not row["identified"] for row in items(carried, "wand")))
        modes = {row["item"]: row["device_activation"] for row in interactions(carried)["inventory"]}
        self.assertEqual(modes[first["id"]], "direction")
        self.assertEqual(modes[second["id"]], "direction")
        before = checkpoint(self, probe)
        self.assertEqual(before["actors"]["1"]["turn_ticks"], 100)
        self.assertEqual(sorted(before["items"][str(i)]["charges"] for i in (30, 31)), [3, 3])
        self.assertIn("direction", text.command("zap #" + first["id"]).lower())
        self.assertEqual(checkpoint(self, probe), before, "unsubmitted missing aim costs nothing")
        text.command("zap #" + first["id"] + " east")
        spent = self.snapshot(probe)
        after = checkpoint(self, probe)
        self.assertEqual(int(observation(spent)["tick"]), int(observation(carried)["tick"]) + 100)
        self.assertEqual(sorted(after["items"][str(i)]["charges"] for i in (30, 31)), [2, 3])
        self.assertEqual(after["draws"], before["draws"])
        self.assertEqual(observation(spent)["combat"]["own_stats"]["conditions"],
                         observation(carried)["combat"]["own_stats"]["conditions"])
        self.assertTrue(all(not row["identified"] for row in items(spent, "wand")))
        self.assertIsNone(charges(spent, first["id"]))
        text.command("read #" + scroll["id"])
        self.assertIsNotNone(interactions(self.snapshot(probe))["identification"])
        text.command("identify #" + first["id"])
        learned = self.snapshot(probe)
        self.assertEqual(charges(learned, first["id"]), 2)
        self.assertIsNone(charges(learned, second["id"]))
        self.assertTrue(all(row["identified"] for row in items(learned, "wand")))
        modes = {row["item"]: row["device_activation"] for row in interactions(learned)["inventory"]}
        self.assertEqual(modes[first["id"]], "self_target")
        self.assertEqual(modes[second["id"]], "self_target")
        spectator, followed = self.client(SPECTATOR_TOKEN, observe=True)
        followed_modes = {row["item"]: row["device_activation"] for row in interactions(followed)["inventory"]}
        self.assertEqual(followed_modes, modes)
        known_before = checkpoint(self, probe)
        self.assertEqual(known_before["actors"]["1"]["turn_ticks"], 100)
        text.command("zap #" + first["id"])
        final = self.snapshot(probe)
        self.assertEqual(int(observation(final)["tick"]), int(observation(learned)["tick"]) + 100)
        self.assertEqual(charges(final, first["id"]), 1)
        self.assertIsNone(charges(final, second["id"]))
        self.assertFalse(final["state"]["wizard_game"])
        messages = [json.loads(line).get("message") for line in probe.transcript if line.startswith("{")]
        self.self_device_sample = next(message for message in reversed(messages)
                                      if message and message["type"] == "snapshot")

    @non_graphical
    def test_self_condition_reaches_user_not_direction_recipient(self):
        package = prepare_self_device(self, peer=True, condition=True)
        self.server("--checkpoint-interval", 1, scenario=package)
        peer, _ = self.client(actor=2)
        subject, initial = self.client()
        carried = self.collect(subject, initial, [peer])
        wand = items(carried, "wand")[0]
        def selected(frame):
            return [row for row in observation(frame)["combat"]["own_stats"]["conditions"]
                    if row["condition"]["id"] == "fixture.self_device"]
        self.assertEqual(selected(carried), [])
        self.assertEqual(selected(self.snapshot(peer)), [])
        before = checkpoint(self, subject)
        started = self.act(subject, {"type": "zap", "item": wand["id"],
                                    "aim": {"kind": "direction", "direction": "east"}})
        self.assertIsNone(started["error"])
        completed = self.advance(subject, [peer])
        self.assertEqual(len(selected(completed)), 1)
        self.assertEqual(selected(self.snapshot(peer)), [], "supplied direction is not self-effect target authority")
        after = checkpoint(self, subject)
        self.assertEqual(sorted(after["items"][str(i)]["charges"] for i in (30, 31)), [2, 3])
        self.assertEqual(after["draws"], before["draws"])
        self.assertTrue(all(not row["identified"] for row in items(completed, "wand")))
        self.assertFalse(completed["state"]["wizard_game"])


    @non_graphical
    def test_imported_nothing_unknown_direction_paid_identity_and_self_skip(self):
        package = prepare_imported_nothing(self)
        self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client(observe=True)
        text, _ = self.text_client()
        for ground in observation(initial)["ground_items"]:
            self.assertIn("You pick up ", text.command("take #" + ground["item"]["id"]))
        carried = self.snapshot(probe)
        self.assertEqual(observation(carried)["combat"]["own_stats"]["attributes"]["speed"], 0,
                         "effective compiled speed must preserve exact base-turn timing")
        first, second = items(carried, "wand")
        scroll, = items(carried, "scroll")
        self.assertTrue(all(not row["identified"] for row in items(carried, "wand")))
        modes = {row["item"]: row["device_activation"] for row in interactions(carried)["inventory"]}
        self.assertEqual(modes[first["id"]], "direction")
        self.assertEqual(modes[second["id"]], "direction")
        before = checkpoint(self, probe)
        self.assertEqual(before["actors"]["1"]["turn_ticks"], 100)
        initial_counts = {str(i): before["items"][str(i)]["charges"] for i in (30, 31)}
        self.assertTrue(all(3 <= count <= 7 for count in initial_counts.values()))
        self.assertIn("direction", text.command("zap #" + first["id"]).lower())
        self.assertEqual(checkpoint(self, probe), before, "unsubmitted missing aim costs nothing")
        text.command("zap #" + first["id"] + " east")
        spent = self.snapshot(probe)
        after = checkpoint(self, probe)
        self.assertEqual(int(observation(spent)["tick"]), int(observation(carried)["tick"]) + 100)
        spent_ids = [key for key in initial_counts if after["items"][key]["charges"] == initial_counts[key] - 1]
        self.assertEqual(len(spent_ids), 1)
        selected_physical = spent_ids[0]
        for key in initial_counts:
            self.assertEqual(after["items"][key]["charges"], initial_counts[key] - (key == selected_physical))
        remaining = initial_counts[selected_physical] - 1
        self.assertEqual(after["draws"], before["draws"])
        self.assertEqual(observation(spent)["combat"]["own_stats"]["conditions"],
                         observation(carried)["combat"]["own_stats"]["conditions"])
        self.assertTrue(all(not row["identified"] for row in items(spent, "wand")))
        self.assertIsNone(charges(spent, first["id"]))
        text.command("read #" + scroll["id"])
        self.assertIsNotNone(interactions(self.snapshot(probe))["identification"])
        text.command("identify #" + first["id"])
        learned = self.snapshot(probe)
        self.assertEqual(charges(learned, first["id"]), remaining)
        self.assertIsNone(charges(learned, second["id"]))
        self.assertTrue(all(row["identified"] for row in items(learned, "wand")))
        modes = {row["item"]: row["device_activation"] for row in interactions(learned)["inventory"]}
        self.assertEqual(modes[first["id"]], "self_target")
        self.assertEqual(modes[second["id"]], "self_target")
        spectator, followed = self.client(SPECTATOR_TOKEN, observe=True)
        followed_modes = {row["item"]: row["device_activation"] for row in interactions(followed)["inventory"]}
        self.assertEqual(followed_modes, modes)
        known_before = checkpoint(self, probe)
        self.assertEqual(known_before["actors"]["1"]["turn_ticks"], 100)
        text.command("zap #" + first["id"])
        final = self.snapshot(probe)
        self.assertEqual(int(observation(final)["tick"]), int(observation(learned)["tick"]) + 100)
        self.assertEqual(charges(final, first["id"]), remaining - 1)
        self.assertIsNone(charges(final, second["id"]))
        self.assertFalse(final["state"]["wizard_game"])



    def exercise_imported_light(self, *, passage):
        package = prepare_imported_light(self, passage=passage)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client(observe=True)
        text, _ = self.text_client()
        self.assertEqual(len(observation(initial)["ground_items"]), 1)
        wand = observation(initial)["ground_items"][0]["item"]["id"]
        self.assertIn("You pick up ", text.command("take #" + wand))
        carried = self.snapshot(probe)
        self.assertEqual(observation(carried)["combat"]["own_stats"]["attributes"]["speed"], 0)
        self.assertFalse(items(carried, "wand")[0]["identified"])
        before = checkpoint(self, probe)
        count = before["items"]["30"]["charges"]
        self.assertTrue(10 <= count <= 19)
        self.assertEqual(before["actors"]["1"]["turn_ticks"], 100)
        initial_cells = {cell["key"]: cell for cell in observation(carried)["visible_cells"]}
        self.assertTrue(initial_cells)
        self.assertEqual(observation(carried)["position"], {"x": 0, "y": 0, "z": 0})
        # Wire cell positions are observer-frame offsets, not source coordinates
        # (server adapt::offset(cell.offset)). This stationary, unrotated chamber
        # starts at the asserted source anchor [1, 2, 0].
        def is_room_surface(cell):
            offset = cell["position"]
            x, y, z = offset["x"] + 1, offset["y"] + 2, offset["z"]
            interior = 0 <= x <= 6 and 0 <= y <= 4 and 0 <= z <= 1
            x_face = x in (-1, 7) and 0 <= y <= 4 and 0 <= z <= 1
            y_face = y in (-1, 5) and 0 <= x <= 6 and 0 <= z <= 1
            z_face = z in (-1, 2) and 0 <= x <= 6 and 0 <= y <= 4
            return interior or x_face or y_face or z_face
        self.assertTrue(any(is_room_surface(cell) for cell in initial_cells.values()))
        self.assertTrue(all(not cell["lit"] for cell in initial_cells.values()))
        text.command("zap #" + wand + " east")
        first = self.snapshot(probe)
        saved = checkpoint(self, probe)
        self.assertEqual(saved["items"]["30"]["charges"], count - 1)
        self.assertEqual(saved["draws"], before["draws"])
        self.assertEqual(int(observation(first)["tick"]), int(observation(carried)["tick"]) + 100)
        self.assertTrue(items(first, "wand")[0]["identified"], "OnUse identifies even when no room changes")
        offer = next(row for row in interactions(first)["inventory"] if row["item"] == wand)
        self.assertEqual(offer["device_activation"], "self_target")
        self.assertIsNone(offer["charges"], "OnUse identity is not paid exact-instance identification")
        first_cells = {cell["key"]: cell for cell in observation(first)["visible_cells"]}
        self.assertTrue(initial_cells.keys() <= first_cells.keys())
        # Interior and six face shells only: an observed diagonal shell corner
        # is explicitly excluded, rather than broadening canonical illumination.
        for cell in first_cells.values():
            expected_lit = not passage and is_room_surface(cell)
            self.assertEqual(cell["lit"], expected_lit, cell["position"])
        for key, cell in initial_cells.items():
            if not is_room_surface(cell):
                self.assertFalse(first_cells[key]["lit"], "diagonal shell must stay dark")
        text.command("zap #" + wand)
        second = self.snapshot(probe)
        second_saved = checkpoint(self, probe)
        self.assertEqual(second_saved["items"]["30"]["charges"], count - 2)
        self.assertEqual(int(observation(second)["tick"]), int(observation(first)["tick"]) + 100)
        self.assertEqual(second_saved["draws"], saved["draws"])
        self.assertEqual(observation(second)["visible_cells"], observation(first)["visible_cells"],
                         "already-lit room and passage are paid illumination no-ops")
        self.assertIsNone(charges(second, wand))
        self.assertFalse(second["state"]["wizard_game"])
        text.stop(save=False)
        probe.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        reopened, restored = self.client(observe=True)
        self.assertEqual(checkpoint(self, reopened), second_saved)
        self.assertEqual(observation(restored)["visible_cells"], observation(second)["visible_cells"])
        self.assertTrue(items(restored, "wand")[0]["identified"])

    @non_graphical
    def test_imported_room_light_identifies_illuminates_and_persists_without_sources(self):
        self.exercise_imported_light(passage=False)

    @non_graphical
    def test_imported_passage_light_identifies_and_spends_without_illumination(self):
        self.exercise_imported_light(passage=True)


    def exercise_staff_light_feedback(self, *, lit, blind, portable=False):
        package = prepare_imported_light(self)
        path = package / "regions/1.toml"
        region = tomllib.loads(path.read_text(encoding="utf-8"))
        region["lit"] = lit
        if portable:
            # Cover the whole authored room with a fixture-strength torch.
            # The Light staff and its rules stay byte-for-byte stock.
            manifest_path = package / "scenario.toml"
            manifest = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
            manifest["creatures"]["species"]["figure"]["anatomy"]["slots"].append("held_light")
            manifest_path.write_text(toml_source(manifest), encoding="utf-8")
            catalog = package / "catalog/items.toml"
            catalog_text = catalog.read_text(encoding="utf-8")
            old = "held_light = { radius = 4, fuel_ticks = 100000 }"
            self.assertEqual(catalog_text.count(old), 1)
            catalog.write_text(catalog_text.replace(old, old.replace("radius = 4", "radius = 12")), encoding="utf-8")
            region["items"].append({"id":33,"at":[1,2,0],"archetype":"rogue.torch"})
        if blind:
            for number, archetype in [(31, "rogue.blindness"), (32, "rogue.extra_healing")]:
                region["items"].append({"id":number,"at":[1,2,0],"archetype":archetype,"quantity":number-30})
        path.write_text(toml_source(region), encoding="utf-8")
        checked = subprocess.run([self.bin / "tor-scenario", "validate", package],
                                 capture_output=True, text=True, timeout=30)
        self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
        # This seed independently assigns the imported Light device its staff form.
        server = self.server("--checkpoint-interval", 1, scenario=package, seed=1)
        owner, initial = self.client()
        carried = self.collect(owner, initial)
        wand, = items(carried, "wand")
        self.assertFalse(wand["identified"], wand)
        if blind:
            potions = items(carried, "potion")
            self.assertEqual(len(potions), 2)
            first = next(p for p in potions if p["quantity"] == "1")
            cure = next(p for p in potions if p["quantity"] == "2")
            self.recorded_action(owner, {"type":"drink","item":first["id"]})
            before = self.snapshot(owner)
            states = observation(before)["combat"]["own_stats"]["conditions"]
            self.assertTrue(any(c["condition"]["id"] == "rogue.blindness" for c in states), states)
        elif portable:
            torch, = items(carried, "tool")
            self.recorded_action(owner, {"type":"equip","item":torch["id"],"slot":5})
            self.recorded_action(owner, {"type":"ignite","item":torch["id"]})
            before = self.snapshot(owner)
        else:
            before = carried
        self.assertTrue(wand["name"].endswith(" staff"), wand["name"])
        before_world = saved_room_lighting(self, owner)
        if not blind:
            self.assertEqual(any(c["lit"] for c in observation(before)["visible_cells"]), lit or portable)
        count = checkpoint(self, owner)["items"]["30"]["charges"]
        mark = len(owner.transcript)
        self.recorded_action(owner, {"type":"zap","item":wand["id"],"aim":{"kind":"direction","direction":"east"}})
        after = self.snapshot(owner)
        self.assertEqual(checkpoint(self, owner)["items"]["30"]["charges"], count-1)
        self.assertEqual(int(observation(after)["tick"]) - int(observation(before)["tick"]), 100)
        revealed, = items(after, "wand")
        self.assertTrue(revealed["identified"])
        self.assertEqual(revealed["name"],"staff of light")
        after_world = saved_room_lighting(self, owner)
        self.assertEqual(before_world == after_world, lit)
        if not lit:
            self.assertFalse(before_world["default"])
            self.assertFalse(before_world.get("cells"))
            self.assertIn([1, 2, 0, True], after_world["cells"])
        if blind:
            self.assertTrue(any(c["condition"]["id"] == "rogue.blindness"
                                for c in observation(after)["combat"]["own_stats"]["conditions"]))

        if not blind:
            self.assertTrue(any(c["lit"] for c in observation(after)["visible_cells"]))
        lines = list(told_outcomes(owner, mark))
        cure_lines = []
        if blind:
            later_mark = len(owner.transcript)
            self.recorded_action(owner, {"type":"drink","item":cure["id"]})
            cured = self.snapshot(owner)
            self.assertTrue(any(c["lit"] for c in observation(cured)["visible_cells"]))
            self.assertTrue(items(cured, "wand")[0]["identified"])
            self.assertEqual(saved_room_lighting(self, owner), after_world)
            cure_lines = list(told_outcomes(owner, later_mark))
        owner.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        with closing(sqlite3.connect(self.save)) as db, db:
            entries = read_journal_entries(db)
            uncompact_history(db)
            self.assertEqual(read_journal_entries(db), entries)
        self.server("--checkpoint-interval", 0, scenario=ROOT / "scenarios/two-room", seed=None)
        view, frame = self.client(observe=True)
        self.assertTrue(items(frame, "wand")[0]["identified"])
        text, _ = self.text_client()
        history = text.command("history")
        # A generic zap flash or independently authored identity notice does
        # not assert that the room got brighter. Check the lighting cue alone.
        cue = "The room lights up."
        if portable:
            self.assertEqual(
                {c["key"] for c in observation(before)["visible_cells"] if c["lit"]},
                {c["key"] for c in observation(after)["visible_cells"] if c["lit"]},
                "the fixture's torch already makes the room's whole optical picture visible")
        expected = int(not lit and not blind and not portable)
        self.assertNotIn(perceived("room_lit"), cure_lines)
        self.assertEqual((lines.count(perceived("room_lit")), history.count(cue)), (expected, expected),
                         "the caster should hear about newly visible room light once, live and after journal replay")

    @non_graphical
    def test_staff_dark_sighted(self):
        self.exercise_staff_light_feedback(lit=False, blind=False)

    @non_graphical
    def test_staff_initially_lit(self):
        self.exercise_staff_light_feedback(lit=True, blind=False)

    @non_graphical
    def test_staff_dark_blind(self):
        self.exercise_staff_light_feedback(lit=False, blind=True)


    @non_graphical
    def test_staff_already_optically_lit_by_torch(self):
        self.exercise_staff_light_feedback(lit=False, blind=False, portable=True)

    @non_graphical
    def test_imported_drain_empty_unknown_identified_self_and_source_free_reopen(self):
        package = prepare_imported_drain(self)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client(observe=True)
        text, _ = self.text_client()
        for ground in observation(initial)["ground_items"]:
            self.assertIn("You pick up ", text.command("take #" + ground["item"]["id"]))
        carried = self.snapshot(probe)
        self.assertEqual(observation(carried)["combat"]["own_stats"]["attributes"]["speed"], 0,
                         "effective compiled speed must preserve exact base-turn timing")
        self.assertEqual(int(observation(carried)["combat"]["hp"]), 21)
        self.assertEqual(int(observation(carried)["combat"]["max_hp"]), 21)
        first, second = items(carried, "wand")
        scroll, = items(carried, "scroll")
        self.assertTrue(all(not row["identified"] for row in items(carried, "wand")))
        modes = {row["item"]: row["device_activation"] for row in interactions(carried)["inventory"]}
        self.assertEqual(modes[first["id"]], "direction")
        self.assertEqual(modes[second["id"]], "direction")
        before = checkpoint(self, probe)
        self.assertEqual(before["actors"]["1"]["turn_ticks"], 100)
        initial_counts = {str(i): before["items"][str(i)]["charges"] for i in (30, 31)}
        self.assertTrue(all(3 <= count <= 7 for count in initial_counts.values()))
        self.assertIn("direction", text.command("zap #" + first["id"]).lower())
        self.assertEqual(checkpoint(self, probe), before, "unsubmitted missing aim costs nothing")
        text.command("zap #" + first["id"] + " east")
        spent = self.snapshot(probe)
        after = checkpoint(self, probe)
        self.assertEqual(int(observation(spent)["tick"]), int(observation(carried)["tick"]) + 100)
        spent_ids = [key for key in initial_counts if after["items"][key]["charges"] == initial_counts[key] - 1]
        self.assertEqual(len(spent_ids), 1)
        selected_physical = spent_ids[0]
        for key in initial_counts:
            self.assertEqual(after["items"][key]["charges"], initial_counts[key] - (key == selected_physical))
        self.assertEqual(int(observation(spent)["combat"]["hp"]), 21, "empty scope charges without caster loss")
        remaining = initial_counts[selected_physical] - 1
        self.assertEqual(after["draws"], before["draws"])
        self.assertEqual(observation(spent)["combat"]["own_stats"]["conditions"],
                         observation(carried)["combat"]["own_stats"]["conditions"])
        self.assertTrue(all(not row["identified"] for row in items(spent, "wand")))
        self.assertIsNone(charges(spent, first["id"]))
        text.command("read #" + scroll["id"])
        self.assertIsNotNone(interactions(self.snapshot(probe))["identification"])
        text.command("identify #" + first["id"])
        learned = self.snapshot(probe)
        self.assertEqual(charges(learned, first["id"]), remaining)
        self.assertIsNone(charges(learned, second["id"]))
        self.assertTrue(all(row["identified"] for row in items(learned, "wand")))
        modes = {row["item"]: row["device_activation"] for row in interactions(learned)["inventory"]}
        self.assertEqual(modes[first["id"]], "self_target")
        self.assertEqual(modes[second["id"]], "self_target")
        spectator, followed = self.client(SPECTATOR_TOKEN, observe=True)
        followed_modes = {row["item"]: row["device_activation"] for row in interactions(followed)["inventory"]}
        self.assertEqual(followed_modes, modes)
        known_before = checkpoint(self, probe)
        self.assertEqual(known_before["actors"]["1"]["turn_ticks"], 100)
        text.command("zap #" + first["id"])
        final = self.snapshot(probe)
        self.assertEqual(int(observation(final)["tick"]), int(observation(learned)["tick"]) + 100)
        self.assertEqual(charges(final, first["id"]), remaining - 1)
        self.assertIsNone(charges(final, second["id"]))
        self.assertFalse(final["state"]["wizard_game"])
        self.assertEqual(int(observation(final)["combat"]["hp"]), 21)
        final_saved = checkpoint(self, probe)
        self.assertEqual(final_saved["draws"], known_before["draws"])
        text.stop(save=False)
        probe.stop(save=False)
        spectator.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        reopened, restored = self.client(observe=True)
        self.assertEqual(checkpoint(self, reopened), final_saved)
        self.assertEqual(int(observation(restored)["combat"]["hp"]), 21)
        self.assertEqual(charges(restored, first["id"]), remaining - 1)

    @non_graphical
    def test_imported_drain_weak_text_attempt_spends_time_not_charge_or_identity(self):
        package = prepare_imported_drain(self, weak=True)
        self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client(observe=True)
        # Human narration belongs to adventure mode; --script is diagnostic output.
        text, _ = self.adventure()
        self.say(text, "take all")
        before = self.snapshot(probe)
        self.assertEqual(len(items(before, "wand")), 2)
        self.assertEqual(len(items(before, "scroll")), 1)
        self.assertEqual(observation(before)["ground_items"], [])
        wand = items(before, "wand")[0]
        self.assertEqual(int(observation(before)["combat"]["hp"]), 1)
        self.assertEqual(int(observation(before)["combat"]["max_hp"]), 1)
        self.assertEqual(observation(before)["combat"]["own_stats"]["attributes"]["speed"], 0)
        saved = checkpoint(self, probe)
        self.assertEqual(saved["actors"]["1"]["turn_ticks"], 100)
        self.assertTrue(all(3 <= saved["items"][key]["charges"] <= 7 for key in ("30", "31")))
        for attempt in range(2):
            reply = self.say(text, "zap #" + wand["id"] + " east")
            self.assertIn("too weak", reply.lower())
            self.assertNotIn("You zap the ", reply)
            self.assertNotIn("You finish zapping", reply)
            after = self.snapshot(probe)
            after_saved = checkpoint(self, probe)
            self.assertEqual(int(observation(after)["tick"]), int(observation(before)["tick"]) + 100 * (attempt + 1))
            self.assertEqual(int(observation(after)["combat"]["hp"]), 1)
            self.assertEqual(after_saved["draws"], saved["draws"])
            for key in ("30", "31"):
                self.assertEqual(after_saved["items"][key]["charges"], saved["items"][key]["charges"])
            self.assertTrue(all(not item["identified"] for item in items(after, "wand")))
            self.assertTrue(all(row["device_activation"] == "direction" for row in interactions(after)["inventory"] if row["zappable"]))
            self.assertIsNone(charges(after, wand["id"]))
            self.assertFalse(after["state"]["wizard_game"])
        messages = [json.loads(line).get("message") for line in probe.transcript if line.startswith("{")]
        self.drain_refusal_sample = next(message for message in reversed(messages)
            if message and message["type"] == "snapshot"
            and message["snapshot"]["state"]["observation"]["interactions"]["refused"])


    @non_graphical
    def test_imported_drain_nonempty_odd_health_pays_once_and_reopens_without_sources(self):
        package = prepare_imported_drain(self, target=True)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        peer, _ = self.client(actor=2)
        subject, initial = self.client()
        carried = self.collect(subject, initial, [peer])
        self.assertTrue(settled(carried), "measured Zap begins at a settled ordinary decision")
        target_before = self.snapshot(peer)
        for frame in (carried, target_before):
            self.assertEqual(int(observation(frame)["combat"]["hp"]), 21)
            self.assertEqual(int(observation(frame)["combat"]["max_hp"]), 21)
            self.assertEqual(observation(frame)["combat"]["own_stats"]["attributes"]["speed"], 0)
            self.assertGreater(int(observation(frame)["combat"]["own_stats"]["health_recovery"]["period_ticks"]), 100)
        wand = items(carried, "wand")[0]
        before = checkpoint(self, subject)
        self.assertEqual(set(before["actors"]), {"1", "2"})
        for actor in (1, 2):
            self.assertEqual(before["actors"][str(actor)]["turn_ticks"], 100)
            self.assertEqual(actor_creature(before, actor)["injury"], 0)
        counts = {key: before["items"][key]["charges"] for key in ("30", "31")}
        self.assertTrue(all(3 <= count <= 7 for count in counts.values()))
        accepted = self.act(subject, {"type": "zap", "item": wand["id"],
                                     "aim": {"kind": "direction", "direction": "west"}})
        self.assertIsNone(accepted["error"])
        completed = self.advance(subject, [peer])
        after = checkpoint(self, subject)
        target_after = self.snapshot(peer)
        self.assertEqual(int(observation(completed)["tick"]), int(observation(carried)["tick"]) + 100)
        self.assertEqual(int(observation(completed)["combat"]["hp"]), 10)
        self.assertEqual(int(observation(target_after)["combat"]["hp"]), 11)
        self.assertEqual(actor_creature(after, 1)["injury"], 11)
        self.assertEqual(actor_creature(after, 2)["injury"], 10)
        changed = [key for key in counts if after["items"][key]["charges"] != counts[key]]
        self.assertEqual(len(changed), 1)
        self.assertEqual(after["items"][changed[0]]["charges"], counts[changed[0]] - 1)
        self.assertEqual(after["draws"], before["draws"])
        self.assertTrue(all(not item["identified"] for item in items(completed, "wand")))
        self.assertIsNone(charges(completed, wand["id"]))
        self.assertFalse(completed["state"]["wizard_game"])
        subject.stop(save=False)
        peer.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        reopened, restored = self.client(observe=True)
        self.assertEqual(checkpoint(self, reopened), after)
        self.assertEqual(int(observation(restored)["combat"]["hp"]), 10)
        self.assertTrue(all(not item["identified"] for item in items(restored, "wand")))


    def exercise_imported_first_contact(self, *, missile):
        package = prepare_imported_first_contact(self, missile=missile)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        peer, _ = self.client(actor=2)
        collector, initial = self.client()
        self.collect(collector, initial, [peer])
        collector.stop(save=False)
        probe, _ = self.client(observe=True)
        text, _ = self.text_client()
        carried = self.advance(probe, [peer])
        self.assertTrue(settled(carried))
        target_before = self.snapshot(peer)
        for frame in (carried, target_before):
            self.assertEqual(int(observation(frame)["combat"]["hp"]), 50)
            self.assertEqual(int(observation(frame)["combat"]["max_hp"]), 50)
            self.assertEqual(observation(frame)["combat"]["own_stats"]["attributes"]["speed"], 0)
            self.assertGreater(int(observation(frame)["combat"]["own_stats"]["health_recovery"]["period_ticks"]), 100)
        owner_stats = observation(carried)["combat"]["own_stats"]
        target_stats = observation(target_before)["combat"]["own_stats"]
        before_names = [row["name"] for row in observation(carried)["visible_actors"]]
        if missile:
            self.assertIn("contact recipient", before_names)
        else:
            self.assertNotIn("contact recipient", before_names,
                             "the actual physical recipient must begin visually invisible")
        def rank(stats, skill):
            return next(row["rank"] for row in stats["skills"] if row["skill"]["id"] == skill)
        if missile:
            # Every retained 3d6 Lore result beats every target Agility save.
            # These are actual compiled public stats, not an ungranted CheckBonus.
            self.assertGreater(owner_stats["attributes"]["intellect"] + rank(owner_stats, "lore") + 3,
                               target_stats["attributes"]["speed"] + rank(target_stats, "agility") + 18)
        wand, = items(carried, "wand")
        scroll, = items(carried, "scroll")
        self.assertFalse(wand["identified"])
        self.assertNotIn("cancellation", wand["name"].lower())
        self.assertNotIn("magic missile", wand["name"].lower())
        offer = next(row for row in interactions(carried)["inventory"] if row["item"] == wand["id"])
        self.assertEqual(offer["device_activation"], "direction")
        self.assertIsNone(offer["charges"])
        before = checkpoint(self, probe)
        self.assertFalse(actor_creature(before, 2)["cancelled"])
        self.assertEqual(actor_creature(before, 2)["injury"], 0)
        self.assertEqual(before["actors"]["1"]["turn_ticks"], 100)
        count = before["items"]["30"]["charges"]
        self.assertTrue(3 <= count <= 7)
        self.assertIn("direction", text.command("zap #" + wand["id"]).lower())
        self.assertEqual(checkpoint(self, probe), before)
        text.command("zap #" + wand["id"] + " east")
        completed = self.advance(probe, [peer])
        after = checkpoint(self, probe)
        self.assertEqual(int(observation(completed)["tick"]), int(observation(carried)["tick"]) + 100)
        self.assertEqual(after["items"]["30"]["charges"], count - 1)
        self.assertEqual(int(observation(completed)["combat"]["hp"]), 50)
        self.assertFalse(completed["state"]["wizard_game"])
        self.assertIsNone(charges(completed, wand["id"]), "OnUse never grants paid instance charge knowledge")
        self.assertEqual(items(completed, "wand")[0]["identified"], missile)
        if missile:
            loss = actor_creature(after, 2)["injury"]
            # 1d4 + 1, and the zapper's own Intellect and Lore from the save contest.
            power = owner_stats["attributes"]["intellect"] + rank(owner_stats, "lore")
            self.assertEqual(owner_stats["attributes"]["intellect"], 30)
            self.assertIn(loss - power, (2, 3, 4, 5))
            self.assertEqual(int(observation(self.snapshot(peer))["combat"]["hp"]), 50 - loss)
            self.assertFalse(actor_creature(after, 2)["cancelled"])
        else:
            self.assertTrue(actor_creature(after, 2)["cancelled"])
            self.assertIn("contact recipient", [row["name"] for row in observation(completed)["visible_actors"]],
                          "cancellation removes the same body's authored invisibility")
            self.assertEqual(actor_creature(after, 2)["injury"], 0)
            self.assertEqual(after["draws"], before["draws"])
        # Paid Identify, unlike OnUse, discloses exact remaining instance charges.
        text.command("read #" + scroll["id"])
        self.advance(probe, [peer])
        self.assertIsNotNone(interactions(self.snapshot(probe))["identification"])
        text.command("identify #" + wand["id"])
        learned = self.advance(probe, [peer])
        self.assertTrue(items(learned, "wand")[0]["identified"])
        self.assertEqual(charges(learned, wand["id"]), count - 1)
        self.assertEqual(next(row for row in interactions(learned)["inventory"]
                              if row["item"] == wand["id"])["device_activation"], "direction")
        known = checkpoint(self, probe)
        self.assertIn("direction", text.command("zap #" + wand["id"]).lower())
        self.assertEqual(checkpoint(self, probe), known, "identified contact devices still require direction")
        text.stop(save=False)
        probe.stop(save=False)
        peer.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        reopened, restored = self.client(observe=True)
        self.assertEqual(checkpoint(self, reopened), known)
        self.assertTrue(items(restored, "wand")[0]["identified"])
        self.assertEqual(charges(restored, wand["id"]), count - 1)

    @non_graphical
    def test_imported_cancellation_text_hits_invisible_body_and_reopens_without_sources(self):
        self.exercise_imported_first_contact(missile=False)

    def test_native_short_range_magic_missile_names_the_zap_and_hit(self):
        package = prepare_imported_first_contact(self, missile=True)
        self.server(scenario=package)
        peer, _ = self.client(actor=2)
        collector, initial = self.client()
        carried = self.collect(collector, initial, [peer])
        wand, = items(carried, "wand")
        self.assertIsNone(self.request(collector, {"type": "release_control"})["error"])
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        self.ascii_frame(window, lambda frame: frame["has_control"] and frame["can_admit_intention"])
        native = self.native_keys(window)
        self.native_press(window, native, "z", "zap")
        aimed = self.native_press(window, native, "Return", "enter")
        self.assertEqual(aimed["zap_item"], wand["id"])
        self.native_press(window, native, "Right", "right", wait_for_simulation=False)
        self.advance(collector, [peer])
        fired = self.ascii_frame(window, lambda frame: "magic missile hits" in frame["messages"]["turn"].lower()
                                 or "used Magic Missile" in frame["messages"]["turn"])
        turn = fired["messages"]["turn"]
        self.assertIn("You zap the " + wand["name"] + ".", turn)
        self.assertIn("The magic missile hits the contact recipient.", turn)
        self.assertNotIn("You finish zapping", turn)
        self.assertNotIn("You used Magic Missile", turn)
        self.assertNotIn("Your bolt streaks through view.", turn)
        self.assertNotIn("You begin to zap", turn)

    @non_graphical
    def test_imported_magic_missile_text_fails_one_save_and_reopens_without_sources(self):
        self.exercise_imported_first_contact(missile=True)

    @non_graphical
    def test_imported_cancellation_privileged_capture_records_actual_reach_and_effect(self):
        package = prepare_imported_first_contact(self, missile=False, grant=True)
        self.server("--checkpoint-interval", 1, scenario=package, wizard=True)
        peer, _ = self.client(actor=2)
        owner, initial = self.client()
        carried = self.collect(owner, initial, [peer])
        self.assertTrue(settled(carried))
        ability = next(row for row in observation(carried)["combat"]["own_stats"]["abilities"]
                       if row["id"] == "rogue.wand_cancellation")
        self.assertEqual(ability["reach"], {"kind": "until_obstruction"})
        self.assertEqual(ability["target_kind"], "directional_ray")
        self.assertFalse(ability["basic_attack"])
        self.assertFalse(ability["weapon_selection"])
        self.snapshot(owner)
        def message(client, kind):
            messages = [json.loads(line).get("message") for line in client.transcript if line.startswith("{")]
            return next(row for row in reversed(messages) if row and row["type"] == kind)
        reach_sample = message(owner, "snapshot")
        wizard, _ = self.client(WIZARD_TOKEN, observe=True)
        enabled = self.command(wizard, {"type": "wizard", "command": "combat capture on"})
        self.assertFalse(enabled.get("error"), enabled.get("error"))
        self.assertTrue(message(wizard, "combat_diagnostics")["report"]["enabled"])
        wand, = items(carried, "wand")
        before = checkpoint(self, owner)
        self.assertFalse(actor_creature(before, 2)["cancelled"])
        self.assertNotIn("contact recipient", [row["name"] for row in observation(carried)["visible_actors"]])
        accepted = self.act(owner, {"type": "zap", "item": wand["id"],
                                    "aim": {"kind": "direction", "direction": "east"}})
        self.assertIsNone(accepted["error"])
        completed = self.advance(owner, [peer])
        after = checkpoint(self, owner)
        self.assertEqual(after["items"]["30"]["charges"], before["items"]["30"]["charges"] - 1)
        self.assertTrue(actor_creature(after, 2)["cancelled"])
        self.assertEqual(after["draws"], before["draws"])
        self.assertFalse(items(completed, "wand")[0]["identified"])
        # A new inspection requests a current picture; continuation pages stay frozen.
        self.snapshot(wizard)
        queried = self.command(wizard, {"type": "wizard", "command": "combat inspect"})
        self.assertFalse(queried.get("error"), queried.get("error"))
        effect_sample = message(wizard, "combat_diagnostics")
        effects = [effect for record in effect_sample["report"]["records"]
                   for effect in record["outcome"]["effects"] if effect["type"] == "cancel_specials"]
        self.assertEqual(len(effects), 1)
        self.assertTrue(effects[0]["changed"])
        self.assertEqual(str(effects[0]["target"]), "2")
        self.assertNotIn('"type":"combat_diagnostics"', "".join(owner.transcript).replace(" ", ""))
        self.first_contact_samples = {"reach": reach_sample, "effect": effect_sample}

    def exercise_imported_growth_adventure(self, kind):
        package, policy = prepare_imported_growth(self, kind)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, _ = self.client(observe=True)
        text, _ = self.adventure()
        self.say(text, "take all")
        carried = self.snapshot(probe)
        self.assertTrue(settled(carried))
        potion, = items(carried, "potion")
        count = 3 if kind == "gain_strength" else 2
        self.assertEqual(int(potion["quantity"]), count)
        self.assertFalse(potion["identified"])
        stats = observation(carried)["combat"]["own_stats"]
        self.assertEqual(stats["attributes"]["strength"], 5)
        self.assertEqual(stats["attributes"]["speed"], 0)
        initial = checkpoint(self, probe)
        original = actor_creature(initial)
        self.assertEqual(original["build"]["initial_attributes"]["strength"], 5)
        self.assertEqual(original["build"]["strength_acquired"], 0)
        self.assertEqual(original["build"]["future_growth"], {"kind": "disabled"})
        self.assertEqual(len(original["build"]["hd"]), 1)
        self.assertEqual(original["earned_progress"]["held_xp"], 0)
        self.assertNotIn("Permanent potion Strength", self.say(text, "advancement"))
        current = carried
        expected_held = 0
        for dose in range(1, count + 1):
            selected, = items(current, "potion")
            reply = self.say(text, "drink " + selected["name"])
            self.assertIn("finish drinking", reply.lower())
            current = self.snapshot(probe)
            self.assertTrue(settled(current))
            self.assertEqual(int(observation(current)["tick"]) - int(observation(carried)["tick"]), dose * 100)
            remaining = items(current, "potion")
            self.assertEqual(sum(int(row["quantity"]) for row in remaining), count - dose)
            if remaining:
                self.assertTrue(remaining[0]["identified"])
                self.assertEqual(remaining[0]["name"], "potion of " + kind.replace("_", " "))
            saved = checkpoint(self, probe)
            creature = actor_creature(saved)
            self.assertEqual(saved["draws"], initial["draws"])
            self.assertEqual(creature["build"]["initial_attributes"], original["build"]["initial_attributes"])
            self.assertEqual(creature["build"]["hd"], original["build"]["hd"])
            self.assertEqual(creature["build"]["choices"], original["build"]["choices"])
            overview = self.say(text, "advancement")
            if kind == "gain_strength":
                acquired = min(dose, 2)
                self.assertEqual(creature["build"]["strength_acquired"], acquired)
                self.assertEqual(observation(current)["combat"]["own_stats"]["attributes"]["strength"], 5 + acquired)
                self.assertEqual(creature["earned_progress"], original["earned_progress"])
                self.assertIn(f"Permanent potion Strength owned: {acquired} (not refundable; capped effect)", overview)
            else:
                # Independent authored curve prices at tiers one and two; blocked
                # first dose remains banked, so the second funds the next tier.
                expected_held += policy["threshold_base"] + policy["threshold_per_tier"] * (dose - 1)
                progress = creature["earned_progress"]
                self.assertEqual(progress["held_xp"], expected_held)
                self.assertEqual(progress["earned_xp"], expected_held)
                self.assertEqual(progress["spent_xp"], 0)
                self.assertEqual(progress["highest_applied_tier"], 1)
                self.assertEqual(creature["build"]["strength_acquired"], 0)
                self.assertIn(f"XP: held {expected_held} / next threshold {policy['threshold_base']}", overview)
                self.assertNotIn("Permanent potion Strength", overview)
            self.assertFalse(current["state"]["wizard_game"])
            if dose == 1:
                text.stop(save=False)
                probe.stop(save=False)
                server.stop(save=False)
                shutil.rmtree(package)
                server = self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
                probe, current = self.client(observe=True)
                self.assertEqual(checkpoint(self, probe), saved)
                text, _ = self.adventure()
        self.assertNotIn('"type":"combat_diagnostics"', "".join(probe.transcript).replace(" ", ""))

    @non_graphical
    def test_imported_gain_strength_adventure_dual_cap_and_source_free_reopen(self):
        self.exercise_imported_growth_adventure("gain_strength")

    @non_graphical
    def test_imported_raise_level_adventure_repeated_blocked_funding_and_source_free_reopen(self):
        self.exercise_imported_growth_adventure("raise_level")

    @non_graphical
    def test_growth_self_abilities_privileged_capture_records_actual_acquisition_and_credit(self):
        package, policy = prepare_imported_growth(self, "gain_strength", diagnostic_abilities=True)
        self.server("--checkpoint-interval", 1, scenario=package, wizard=True)
        owner, initial = self.client()
        carried = self.collect(owner, initial)
        self.assertTrue(settled(carried))
        abilities = observation(carried)["combat"]["own_stats"]["abilities"]
        for kind in ("gain_strength", "raise_level"):
            ability, = [row for row in abilities if row["id"] == "fixture." + kind]
            self.assertEqual(ability["reach"], {"kind": "self_only"})
        self.assertEqual(observation(carried)["combat"]["own_stats"]["attributes"]["strength"], 5)
        self.assertEqual(observation(carried)["combat"]["own_stats"]["attributes"]["speed"], 0)
        baseline = checkpoint(self, owner)
        self.assertEqual(actor_creature(baseline)["earned_progress"]["held_xp"], 0)
        self.assertEqual(actor_creature(baseline)["build"]["strength_acquired"], 0)
        wizard, _ = self.client(WIZARD_TOKEN, observe=True)
        def message(client):
            rows = [json.loads(line).get("message") for line in client.transcript if line.startswith("{")]
            return next(row for row in reversed(rows) if row and row["type"] == "combat_diagnostics")
        enabled = self.command(wizard, {"type": "wizard", "command": "combat capture on"})
        self.assertFalse(enabled.get("error"), enabled.get("error"))
        self.assertTrue(message(wizard)["report"]["enabled"])
        self.growth_samples = {}
        for kind in ("gain_strength", "raise_level"):
            before = self.snapshot(owner)
            self.assertTrue(settled(before))
            result = self.act(owner, {"type": "use_ability", "id": "fixture." + kind,
                "invocation": {"aim": {"kind": "actor_target", "target": observation(before)["self_target"]},
                               "weapon": {"kind": "default"}}})
            self.assertIsNone(result["error"])
            after = self.advance(owner, [])
            self.assertGreater(int(observation(after)["tick"]), int(observation(before)["tick"]))
            self.assertEqual(items(after, "potion"), items(carried, "potion"), "ability capture is not a Drink receipt")
            saved = checkpoint(self, owner)
            self.assertEqual(saved["draws"], baseline["draws"])
            self.assertEqual(actor_creature(saved)["build"]["hd"], actor_creature(baseline)["build"]["hd"])
            # A new inspection requests a current picture; continuation pages stay frozen.
            self.snapshot(wizard)
            queried = self.command(wizard, {"type": "wizard", "command": "combat inspect"})
            self.assertFalse(queried.get("error"), queried.get("error"))
            sample = message(wizard)
            record, = [row for row in sample["report"]["records"]
                       if row.get("ability", {}).get("id") == "fixture." + kind]
            effect, = [row for row in record["outcome"]["effects"] if row["type"] == kind]
            self.assertEqual(str(effect["target"]), "1")
            if kind == "gain_strength":
                self.assertEqual(effect["change"], "acquired")
                self.assertEqual(actor_creature(saved)["build"]["strength_acquired"], 1)
                self.assertEqual(observation(after)["combat"]["own_stats"]["attributes"]["strength"], 6)
            else:
                self.assertEqual(effect["amount"], str(policy["threshold_base"]))
                self.assertEqual(actor_creature(saved)["earned_progress"]["held_xp"], policy["threshold_base"])
            self.growth_samples[kind] = sample
        self.assertNotIn('"type":"combat_diagnostics"', "".join(owner.transcript).replace(" ", ""))

    def detection_client(self, token=None, *, observe=False):
        relay = detection.ChartCaptureRelay(self.address)
        self.addCleanup(relay.close)
        upstream, self.address = self.address, relay.address
        try:
            client, frame = self.client(*(() if token is None else (token,)), observe=observe, actor=1, compact_background=True)
        finally:
            self.address = upstream
        if not hasattr(self, "detection_relays"):
            self.detection_relays = {}
        self.detection_relays[id(client)] = relay
        if not hasattr(self, "detection_selected"):
            self.detection_selected = {}
        self.detection_selected[id(client)] = None
        if not hasattr(self, "detection_boundaries"):
            self.detection_boundaries = {}
        return client, frame, relay

    def detection_pages(self, client, kind):
        frame = self.snapshot(client)
        requested = detection.query(frame, kind)
        relay = self.detection_relays[id(client)]
        selected = getattr(self, "detection_selected", {}).get(id(client))
        initial = None
        if selected == kind:
            self.assertNotEqual(requested["context"], self.detection_boundaries[id(client)],
                                "same-kind read requires this snapshot's fresh attachment epoch")
            # Snapshot advances the attachment epoch even if base/token do not
            # change. Common ChartPages rehydrates the selected kind itself.
            # Its request may already be locally bound before it hits the wire;
            # never compete with it by writing another initial Request::Chart.
            actual_request = relay.initial_request(requested)
            while actual_request is None:
                received = self.frame(client, lambda value: (value.get("message") or {}).get("type")
                                      in ("chart_page", "error"))
                self.assertNotEqual((received.get("message") or {}).get("type"), "error", received)
                actual_request = relay.initial_request(requested)
            initial_id = actual_request["request_id"]
        else:
            start = len(client.transcript)
            ready = self.request(client, {"type": "chart", "query": requested})
            self.assertIsNone(ready["error"])
            frames = [json.loads(line) for line in client.transcript[start:] if line.startswith("{")]
            initial = detection.explicit_chart_reply(frames, requested)
            initial_id = initial["request_id"]
        while True:
            exchange = relay.stream(requested, initial_id, complete=False)
            pages = [message["page"] for message in exchange["pages"]]
            if pages and pages[-1]["next"] is None:
                complete = relay.stream(requested, initial_id)
                if initial is not None:
                    self.assertEqual(complete["pages"][0], initial)
                # Initial/continuation messages remain genuine raw captures,
                # including managed same-kind reads; recorder uses this exact ID.
                self.detection_last_request = initial_id
                if not hasattr(self, "detection_selected"):
                    self.detection_selected = {}
                self.detection_selected[id(client)] = kind
                if not hasattr(self, "detection_boundaries"):
                    self.detection_boundaries = {}
                self.detection_boundaries[id(client)] = dict(requested["context"])
                return frame, requested, pages
            received = self.frame(client, lambda value: (value.get("message") or {}).get("type")
                                  in ("chart_page", "error"))
            self.assertNotEqual((received.get("message") or {}).get("type"), "error", received)

    def detection_memory(self, client, frame):
        if not frame["map_hydration"]["complete"]:
            frame = self.frame(client, lambda value: any(value.get("map_hydration", {}).get(key)
                for key in ("complete", "failed", "limited")))
        self.assertTrue(frame["map_hydration"]["complete"], frame["map_hydration"])
        self.assertFalse(frame["map_hydration"]["failed"] or frame["map_hydration"]["limited"])
        if frame.get("state_omitted", False):
            # Local Inspect exposes already-hydrated memory without resetting it.
            frame = self.command(client, {"type": "inspect"})
            self.assertIsNone(frame["error"])
        return sorted(json.dumps({key: value for key, value in cell.items()
                                  if key not in ("last_seen_tick", "last_seen_revision")}, sort_keys=True)
                      for cell in frame["memory"])

    def assert_mapping_adds_only_terrain(self, client, before, after, prior_memory):
        prior = set(prior_memory)
        mapped = set(self.detection_memory(client, after))
        self.assertTrue(prior <= mapped, "Mapping must preserve already observed facts")
        fresh = [json.loads(row) for row in mapped - prior]
        self.assertTrue(fresh, "the certified room adds previously unknown terrain")
        self.assertTrue(any(row["position"] == {"x": 29, "y": 12, "z": 0} for row in fresh),
                        "the far floor-side wall anchor must be mapped")
        for row in fresh:
            self.assertEqual(row["ground_items"], [])
            self.assertIsNone(row["object_presentation"])
            self.assertIsNone(row["trap"])
            self.assertIsNone(row["door"])
            self.assertFalse(row["place_hint"] or row["stairs_up"] or row["stairs_down"])
        for field in ("position", "visible_cells", "visible_actors", "ground_items"):
            self.assertEqual(observation(after)[field], observation(before)[field],
                             "Mapping must not acquire current sight or action targets")

    def detection_use(self, owner, peer, identity):
        before = self.snapshot(owner)
        selected = hallucination_item(before, identity)
        action = "read" if selected["class"] == "scroll" else "drink"
        self.assertIsNone(self.act(owner, {"type": action, "item": identity})["error"])
        after = self.advance(owner, [peer])
        self.assertEqual(int(observation(after)["tick"]) - int(observation(before)["tick"]), 100)
        return after

    @non_graphical
    def test_imported_detection_monsters_adventure_hallucination_channel_and_refresh(self):
        package = detection.prepare(self)
        self.server("--checkpoint-interval", 1, scenario=package)
        owner, initial, _ = self.detection_client()
        peer, _ = self.client(actor=2)
        initial = detection.acquire_doses(self, owner, peer, initial,
                                          lambda a, b: self.advance(a, [b]))
        ids = detection.initial_doses(self, initial)
        actual = {row["id"] for row in observation(initial)["visible_actors"]
                  if row["name"] == "PRIVATE detection peer"}
        self.assertEqual(len(actual), 1)
        # The external peer holds the first real paid completion at the post-pickup tick.
        pending = self.act(owner, {"type": "drink", "item": ids["monsters"]})
        self.assertIsNone(pending["error"])
        self.assertIsNone(hallucination_condition(pending, "rogue.detecting_monsters"))
        before = detection.raw_checkpoint(self, owner)
        first = self.advance(owner, [peer])
        self.assertEqual(int(observation(first)["tick"]) - int(observation(initial)["tick"]), 100)
        self.assertEqual(hallucination_condition(first, "rogue.detecting_monsters")["remaining_ticks"], "2000")
        self.assertEqual(hallucination_item(first, ids["monsters"])["name"], "potion of monster detection")
        self.assertTrue(hallucination_item(first, ids["monsters"])["identified"])
        first_saved = detection.raw_checkpoint(self, owner)
        self.assertEqual(first_saved["game"]["draws"], before["game"]["draws"])
        _, _, factual = self.detection_pages(owner, "monsters")
        self.assertEqual(detection.rows(factual)[0]["mark"],
                         {"kind": "monster", "name": "human", "asset": "creature.humanoid.human.common"})
        hallucinating = self.detection_use(owner, peer, ids["hallucination"])
        phase0, _, first_chart = self.detection_pages(owner, "monsters")
        detection.assert_monster_sample(self, phase0, first_chart, 0)
        saved = detection.raw_checkpoint(self, owner)
        # Attach at the witnessed phase0 boundary. Adventure emits prompts for
        # asynchronous paid narration; an older attachment would still have the
        # preceding drink prompts queued ahead of this genuine chart command.
        text, _ = self.adventure(SPECTATOR_TOKEN)
        self.assertIn("Monster detection: live, available", self.say(text, "charts"))
        shown = self.say(text, "chart monsters")
        self.assertIn("snake", shown)
        self.assertNotIn("PRIVATE detection peer", shown)
        self.assertNotIn("emu", shown)
        self.say(text, "chart cancel")
        for _ in range(2):
            _, _, repeat = self.detection_pages(owner, "monsters")
            self.assertEqual(detection.historical_payload(repeat), detection.historical_payload(first_chart))
        self.assertEqual(detection.raw_checkpoint(self, owner), saved, "chart reads create no paid/save mutation")
        start = int(observation(hallucinating)["tick"])
        self.assertEqual(checkpoint(self, owner)["actors"]["1"]["hallucination"]["generation"], 1)
        self.hallucination_wait_until(owner, peer, start + 100)
        stable, _, stable_chart = self.detection_pages(owner, "monsters")
        detection.assert_monster_sample(self, stable, stable_chart, 0)
        self.hallucination_wait_until(owner, peer, start + detection.FIRST_SENSE_DISGUISE_TICKS - 100)
        stable, _, stable_chart = self.detection_pages(owner, "monsters")
        detection.assert_monster_sample(self, stable, stable_chart, 0)
        self.hallucination_wait_until(owner, peer, start + detection.FIRST_SENSE_DISGUISE_TICKS)
        sense_changed, _, next_chart = self.detection_pages(owner, "monsters")
        detection.assert_monster_sample(self, sense_changed, next_chart, 0, 1)
        self.hallucination_wait_until(owner, peer, start + detection.FIRST_VISIBLE_DISGUISE_TICKS - 100)
        stable, _, stable_chart = self.detection_pages(owner, "monsters")
        detection.assert_monster_sample(self, stable, stable_chart, 0, 1)
        self.hallucination_wait_until(owner, peer, start + detection.FIRST_VISIBLE_DISGUISE_TICKS)
        visible_changed, _, next_chart = self.detection_pages(owner, "monsters")
        detection.assert_monster_sample(self, visible_changed, next_chart, 1)
        self.assertEqual({row["id"] for row in observation(visible_changed)["visible_actors"]
                          if row["id"] != observation(visible_changed)["self_target"]}, actual)
        # A subsequent ordinary paid no-draw Wait materializes a fresh writer
        # checkpoint, catching illicit chart-read RNG consumption as well.
        shifted_saved = detection.raw_checkpoint(self, owner)
        self.assertEqual(shifted_saved["game"]["draws"], saved["game"]["draws"])
        refreshed = self.detection_use(owner, peer, ids["monsters"])
        self.assertEqual(hallucination_condition(refreshed, "rogue.detecting_monsters")["remaining_ticks"], "2000")
        self.assertEqual(detection.raw_checkpoint(self, owner)["game"]["draws"], saved["game"]["draws"])
        self.assertFalse(refreshed["state"]["wizard_game"])
        cured = self.detection_use(owner, peer, ids["extra"])
        self.assertIsNone(hallucination_condition(cured, "rogue.hallucinating"))
        self.assertIsNotNone(hallucination_condition(cured, "rogue.detecting_monsters"))
        _, _, factual_after_cure = self.detection_pages(owner, "monsters")
        self.assertEqual(detection.rows(factual_after_cure)[0]["mark"],
                         {"kind": "monster", "name": "human", "asset": "creature.humanoid.human.common"})
        self.assertEqual({row["id"] for row in observation(cured)["visible_actors"]
                          if row["id"] != observation(cured)["self_target"]}, actual)

    @non_graphical
    def test_imported_detection_history_empty_retention_source_free_spectator(self):
        package = detection.prepare(self, mapping=True)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        owner, initial, relay = self.detection_client()
        peer, _ = self.client(actor=2)
        initial = detection.acquire_doses(self, owner, peer, initial,
                                          lambda a, b: self.advance(a, [b]), mapping=True)
        ids = detection.initial_doses(self, initial)
        ground = {row["item"]["class"]: row["item"]["id"] for row in observation(initial)["ground_items"]}
        positive = {}
        for kind in ("food", "magic"):
            frame = self.detection_use(owner, peer, ids[kind])
            self.assertTrue(hallucination_item(frame, ids[kind])["identified"])
            if kind == "food":
                self.assertEqual((hallucination_item(frame, ids[kind])["class"],
                                  hallucination_item(frame, ids[kind])["name"]),
                                 ("scroll", "scroll of food detection"))
            self.assertEqual(detection.summary(frame, kind)["mode"], "historical")
            _, requested, pages = self.detection_pages(owner, kind)
            self.assertEqual(len(detection.rows(pages)), 1)
            positive[kind] = detection.historical_payload(pages)
            if kind == "magic":
                original_query, original_page = relay.pair(requested, self.detection_last_request)
        before_mapping = self.snapshot(owner)
        ordinary_memory = self.detection_memory(owner, before_mapping)
        scroll, = [row for row in items(before_mapping, "scroll") if row["quantity"] == "2"]
        self.assertFalse(scroll["identified"])
        self.assertIsNone(self.act(owner, {"type": "read", "item": scroll["id"]})["error"])
        mapped = self.advance(owner, [peer])
        self.assertEqual(int(observation(mapped)["tick"]) - int(observation(before_mapping)["tick"]), 100)
        remaining = hallucination_item(mapped, scroll["id"])
        self.assertEqual((remaining["quantity"], remaining["name"], remaining["identified"]),
                         ("1", "scroll of magic mapping", True))
        self.assert_mapping_adds_only_terrain(owner, before_mapping, mapped, ordinary_memory)
        _, mapping_requested, mapping_pages = self.detection_pages(owner, "mapping")
        self.assertGreaterEqual(len(mapping_pages), 3, "Mapping must cross real wire page boundaries")
        mapping_rows = detection.rows(mapping_pages)
        self.assertEqual(len(mapping_rows), 1024, "32x32x8 room: eight heights of four wall faces, no floor/ceiling")
        self.assertTrue(all(row["mark"]["fact"]["kind"] == "wall_face"
                            and row["mark"]["fact"]["normal"][2] == 0 for row in mapping_rows))
        self.assertTrue(any(int(row["position"][0]) > 20 for row in mapping_rows),
                        "chart genuinely includes remote walls not ordinarily observed")
        positive["mapping"] = detection.historical_payload(mapping_pages)
        mapping_exchange = relay.stream(mapping_requested, self.detection_last_request)
        for item in (ground["food"], ground["wand"]):
            self.assertIsNone(self.act(owner, {"type": "take", "item": item, "quantity": None})["error"])
            self.advance(owner, [peer])
        self.assertIsNone(self.act(owner, {"type": "move", "direction": "east"})["error"])
        self.advance(owner, [peer])
        for kind in ("food", "magic"):
            frame = self.detection_use(owner, peer, ids[kind])
            status = detection.summary(frame, kind)
            self.assertEqual((status["mode"], status["status"]), ("historical", "available"))
            self.assertEqual(status["latest_attempt"], {"attempted_at": observation(frame)["tick"], "status": "empty"})
            _, _, pages = self.detection_pages(owner, kind)
            self.assertEqual(detection.historical_payload(pages), positive[kind],
                             "empty attempts and owner movement retain the complete acquired positive")
        text, _ = self.adventure(SPECTATOR_TOKEN)
        for kind, title in (("food", "Food"), ("magic", "Magic"), ("mapping", "Mapping")):
            rendered = self.say(text, "chart " + kind)
            self.assertIn((title + " detection" if kind != "mapping" else title) + ": historical, available", rendered)
            self.assertIn("Latest attempt at tick", rendered)
            if kind != "mapping":
                self.assertIn(": empty.", rendered)
            self.assertIn("Panel 1 at", rendered)
            self.say(text, "chart cancel")
        saved = detection.raw_checkpoint(self, owner)
        pool = saved["shared"]["chart_history"]
        current = pool["owners"][saved["game"]["chart_history"]]
        binding, = [row for row in current if str(row["actor"]) == "1"]
        for kind in ("food", "magic"):
            slot = binding["slots"][kind]
            self.assertIsNotNone(slot["latest"])
            self.assertEqual(slot["attempt"]["status"], {"kind": "empty"})
            self.assertEqual(pool["roots"][slot["latest"]]["kind"], kind)
        mapped_slot = binding["slots"]["mapping"]
        self.assertIsNotNone(mapped_slot["latest"])
        self.assertEqual(mapped_slot["attempt"]["status"], {"kind": "positive"})
        self.assertEqual(pool["roots"][mapped_slot["latest"]]["kind"], "mapping")
        self.assertTrue(all(point["mapping"] is not None
                            for point in pool["roots"][mapped_slot["latest"]]["points"]))
        payload = detection.checkpoint_payload(self)
        self.assertEqual(detection.raw_checkpoint(self, owner), saved)
        text.stop(save=False)
        owner.stop(save=False)
        peer.stop(save=False)
        relay.close()
        server.stop(save=False)
        shutil.rmtree(package)
        self.assertFalse(package.exists())
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        spectator, restored, replay = self.detection_client(SPECTATOR_TOKEN, observe=True)
        self.assertEqual(spectator is owner, False)
        self.assertEqual(detection.raw_checkpoint(self), saved)
        self.assertEqual(restored["role"], "spectator")
        self.assertFalse(restored["has_control"])
        text, _ = self.adventure(SPECTATOR_TOKEN)
        for kind in ("food", "magic", "mapping"):
            _, requested, pages = self.detection_pages(spectator, kind)
            self.assertEqual(detection.historical_payload(pages), positive[kind])
            shown = self.say(text, "chart " + kind)
            self.assertIn("historical, available", shown)
            self.assertIn("Latest attempt at tick", shown)
            if kind != "mapping":
                self.assertIn(": empty.", shown)
            self.say(text, "chart cancel")
            if kind == "magic":
                restored_query, restored_page = replay.pair(requested, self.detection_last_request)
            if kind == "mapping":
                restored_mapping_exchange = replay.stream(requested, self.detection_last_request)
        self.assertEqual(detection.raw_checkpoint(self), saved)
        self.assertFalse(self.snapshot(spectator)["state"]["wizard_game"])
        # Published by recorder only after this case AND all cleanup succeeds.
        # Payload bytes are the real production writer's source-free book, not
        # hand-authored save DTOs or a copied previous-epoch artifact.
        self.detection_samples = {"query": original_query, "page": original_page,
            "restored_query": restored_query, "restored_page": restored_page,
            "mapping": mapping_exchange, "restored_mapping": restored_mapping_exchange,
            "checkpoint_payload": payload}

    @non_graphical
    def test_imported_mapping_uncertified_rejects_before_payment_or_identification(self):
        package = detection.prepare(self, mapping=True, certified=False)
        self.server("--checkpoint-interval", 1, scenario=package)
        owner, initial, _ = self.detection_client()
        peer, _ = self.client(actor=2)
        initial = detection.acquire_doses(self, owner, peer, initial,
                                          lambda a, b: self.advance(a, [b]), mapping=True)
        self.assertIsNone(self.act(owner, {"type": "wait"})["error"])
        self.advance(owner, [peer])
        before = self.snapshot(owner)
        saved = detection.raw_checkpoint(self, owner)
        self.assertFalse(detection.summary(before, "mapping")["supported"])
        scroll, = [row for row in items(before, "scroll") if row["quantity"] == "2"]
        self.assertFalse(scroll["identified"])
        self.act(owner, {"type": "read", "item": scroll["id"]})
        after = self.snapshot(owner)
        self.assertEqual(observation(after)["tick"], observation(before)["tick"])
        self.assertEqual(detection.summary(after, "mapping"), detection.summary(before, "mapping"))
        self.assertEqual(observation(after)["combat"]["own_stats"], observation(before)["combat"]["own_stats"])
        self.assertEqual(hallucination_item(after, scroll["id"]), scroll)
        self.assertFalse(any(status["phase"] in ("queued", "started", "paused", "suspended")
                             for status in after["intentions"]), "unsupported read cannot remain paid pending work")
        rejected_save = detection.raw_checkpoint(self, owner)
        self.assertEqual(rejected_save["game"]["tick"], saved["game"]["tick"])
        self.assertEqual(rejected_save["game"]["draws"], saved["game"]["draws"])
        # Ordinary refusal may journal its failed admission/receipt; that is not
        # payment, item loss, learning, or a chart acquisition attempt.

    @non_graphical
    def test_imported_detection_food_complete_multipage_adventure_and_pure_reads(self):
        package = detection.prepare(self, paging=True)
        self.server("--checkpoint-interval", 1, scenario=package)
        owner, initial, _ = self.detection_client()
        peer, _ = self.client(actor=2)
        initial = detection.acquire_doses(self, owner, peer, initial,
                                          lambda a, b: self.advance(a, [b]))
        ids = detection.initial_doses(self, initial)
        frame = self.detection_use(owner, peer, ids["food"])
        self.assertEqual(observation(frame)["ground_items"], [], "513 food instances are genuinely out of view")
        saved = detection.raw_checkpoint(self, owner)
        _, _, pages = self.detection_pages(owner, "food")
        self.assertGreaterEqual(len(pages), 2, "actual wire continuation, not only UI pagination")
        found = detection.rows(pages)
        self.assertEqual(len(found), 513)
        self.assertEqual(len({tuple(row["position"]) for row in found}), 513,
                         "513 distinct true cells produce513 presence rows")
        text, _ = self.adventure(SPECTATOR_TOKEN)
        shown = self.say(text, "chart food")
        self.assertIn("Occurrences 1–20 of 513", shown)
        self.assertEqual(shown.count("Panel 1 at"), 20)
        next_page = self.say(text, "chart next")
        self.assertIn("Occurrences 21–40 of 513", next_page)
        self.assertEqual(next_page.count("Panel 1 at"), 20)
        previous = self.say(text, "chart previous")
        self.assertIn("Occurrences 1–20 of 513", previous)
        self.say(text, "chart cancel")
        self.assertEqual(detection.raw_checkpoint(self, owner), saved)
        self.assertIsNone(self.act(owner, {"type": "wait"})["error"])
        self.advance(owner, [peer])
        self.assertEqual(detection.raw_checkpoint(self, owner)["game"]["draws"], saved["game"]["draws"])
        _, _, again = self.detection_pages(owner, "food")
        self.assertEqual(detection.historical_payload(again), detection.historical_payload(pages))

    def hallucination_drink(self, owner, peer, identity):
        self.assertIsNone(self.act(owner, {"type": "drink", "item": identity})["error"])
        return self.advance(owner, [peer])

    def hallucination_memory(self, client, frame):
        if not frame["map_hydration"]["complete"]:
            frame = self.frame(client, lambda value: any(value.get("map_hydration", {}).get(flag)
                               for flag in ("complete", "failed", "limited")))
        self.assertTrue(frame["map_hydration"]["complete"], frame["map_hydration"])
        self.assertFalse(frame["map_hydration"]["failed"] or frame["map_hydration"]["limited"])
        cells = [cell for cell in frame["memory"] if any(
            row["item"]["class"] == "coin" and row["item"]["quantity"] == "7"
            for row in cell["ground_items"])]
        self.assertEqual(len(cells), 1)
        # Complete remembered appearance, including the frozen presentation and
        # factual stair bits; never a live target or an inferred palette phase.
        # Hydration deliberately has no client-local last-seen timestamps.
        # Compare every saved appearance field, not those local cache receipts.
        return {key: value for key, value in cells[0].items()
                if key not in ("last_seen_tick", "last_seen_revision")}

    def hallucination_wait_until(self, owner, peer, tick, *, text=None):
        """Advance ordinary 100-tick owner/peer decisions to an exact boundary."""
        frame = self.snapshot(owner)
        start = int(observation(frame)["tick"])
        self.assertIn(tick - start, range(0, 2001, 100))
        for expected in range(start + 100, tick + 1, 100):
            if text is None:
                self.assertIsNone(self.act(owner, {"type": "wait"})["error"])
            else:
                self.send(text, "wait")
            frame = self.advance(owner, [peer],
                lambda value: settled(value) and int(observation(value)["tick"]) >= expected)
            self.assertEqual(int(observation(frame)["tick"]), expected)
            if text is not None:
                text.until(lambda line: line == "> ")
        return frame

    def hallucination_snapshot_sample(self, probe, frame):
        messages = [json.loads(line).get("message") for line in probe.transcript if line.startswith("{")]
        sample = next(message for message in reversed(messages) if message and message["type"] == "snapshot")
        self.assertEqual(completed_state(sample["snapshot"]["state"]), frame["state"])
        for private in ("remaining_to_shift", "presentation_catalog", "palette_index"):
            self.assertNotIn(private, json.dumps(sample))
        return sample

    def hallucination_adventure_begin(self, text, probe, before, identity):
        # The interactive Adventure interface resolves the currently disclosed
        # label. Do not wait for its final prompt while an external peer holds
        # the paid action; establish actual admission through the owner stream.
        name = hallucination_item(before, identity)["name"]
        self.send(text, "drink " + name)
        return self.frame(probe, lambda frame: frame.get("state")
            and observation(frame)["tick"] == observation(before)["tick"]
            and any(status["phase"] == "started" for status in frame.get("intentions", [])))

    def hallucination_adventure_finish(self, text, probe, peer):
        after = self.advance(probe, [peer])
        told = text.until(lambda line: "finish drinking" in line.lower())
        told += text.until(lambda line: line == "> ")
        self.assertIn("finish drinking", told.lower())
        return after

    @non_graphical
    def test_imported_hallucination_text_visual_cadence_and_source_free_reopen(self):
        package = prepare_imported_hallucination(self)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        setup, initial = self.client(actor=1)
        peer, _ = self.client(actor=2)
        acquire_hallucination_doses(self, setup, peer, initial, lambda a, b: self.advance(a, [b]))
        self.assertIsNone(self.request(setup, {"type": "release_control"})["error"])
        setup.stop()
        probe, initial = self.client(observe=True, actor=1)
        text, _ = self.adventure()
        start_tick = int(observation(initial)["tick"])
        ids = hallucination_initial_items(self, initial)
        initial_ground = observation(initial)["ground_items"][0]["item"]["id"]
        initial_actor = next(row["id"] for row in observation(initial)["visible_actors"]
                             if row["name"] == "actual visible peer")
        pending = self.hallucination_adventure_begin(text, probe, initial, ids["hallucination"])
        # Admission captures paid work at the post-pickup tick. The external
        # peer holds completion, so this is a genuine pre-draw baseline.
        self.assertIn(int(observation(pending)["tick"]), (start_tick, start_tick + 50))
        self.assertIsNone(hallucination_condition(pending, "rogue.hallucinating"))
        self.assertTrue(pending["intentions"], "the first paid dose must be admitted")
        before = checkpoint(self, probe)
        self.assertEqual(before["tick"], start_tick + 50)
        self.assertIsNone(before["actors"]["1"]["hallucination"])
        first = self.hallucination_adventure_finish(text, probe, peer)
        self.assertEqual(int(observation(first)["tick"]) - start_tick, 100)
        assert_hallucination_sample(self, observation(first), 0)
        self.assertEqual(hallucination_item(first, ids["hallucination"])["quantity"], "5")
        self.assertEqual(hallucination_item(first, ids["hallucination"])["name"], "potion of hallucination")
        self.assertTrue(hallucination_item(first, ids["hallucination"])["identified"])
        self.assertEqual(observation(first)["ground_items"][0]["item"]["id"], initial_ground)
        self.assertEqual({row["id"] for row in observation(first)["visible_actors"]
                          if row["id"] != observation(first)["self_target"]}, {initial_actor})
        saved_first = checkpoint(self, probe)
        self.assertNotEqual(saved_first["draws"], before["draws"])
        clock = saved_first["actors"]["1"]["hallucination"]
        self.assertEqual((clock["phase"], clock["period"], clock["remaining_to_shift"]), (0, 100, 100))
        seen = self.say(text, "look")
        self.assertIn("emu", seen.lower())
        self.assertIn("gold wand", seen.lower())
        self.assertNotIn("actual visible peer", seen.lower())
        self.assertNotIn("gold coin", seen.lower())
        for _ in range(3):
            self.assertDisclosedStateEqual(self.snapshot(probe)["state"], first["state"])
            self.assertEqual(checkpoint(self, probe), saved_first)
        first = self.snapshot(probe)
        self.hallucination_samples = {"visual": self.hallucination_snapshot_sample(probe, first)}
        self.hallucination_adventure_begin(text, probe, first, ids["hallucination"])
        second = self.hallucination_adventure_finish(text, probe, peer)
        self.assertEqual(int(observation(second)["tick"]) - start_tick, 200)
        assert_hallucination_sample(self, observation(second), 0)
        extension = hallucination_deadline(second, "rogue.hallucinating") - hallucination_deadline(first, "rogue.hallucinating")
        self.assertIn(extension, range(80800, 89201, 100))
        saved = checkpoint(self, probe)
        next_clock = saved["actors"]["1"]["hallucination"]
        self.assertEqual(next_clock["generation"], clock["generation"])
        self.assertEqual((next_clock["phase"], next_clock["period"], next_clock["remaining_to_shift"]), (1, 100, 100))
        self.assertNotEqual(saved["draws"], saved_first["draws"])
        before_redraw = int(observation(first)["tick"]) + FIRST_DISGUISE_TICKS - 100
        unchanged = self.hallucination_wait_until(probe, peer, before_redraw, text=text)
        assert_hallucination_sample(self, observation(unchanged), 0)
        shifted = self.hallucination_wait_until(probe, peer, before_redraw + 100, text=text)
        assert_hallucination_sample(self, observation(shifted), 1)
        shifted_saved = checkpoint(self, probe)
        self.assertEqual(shifted_saved["draws"], saved["draws"])
        self.assertEqual(shifted_saved["actors"]["1"]["hallucination"]["generation"], clock["generation"])
        saved = shifted_saved
        shifted = self.snapshot(probe)
        self.hallucination_samples["extended"] = self.hallucination_snapshot_sample(probe, shifted)
        remembered = self.hallucination_memory(probe, shifted)
        text.stop(save=False)
        probe.stop(save=False)
        peer.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        probe, restored = self.client(observe=True, actor=1)
        self.assertEqual(checkpoint(self, probe), saved, "source-free reopen keeps real cadence and RNG")
        assert_hallucination_sample(self, observation(restored), 1)
        self.assertEqual(self.hallucination_memory(probe, restored), remembered)
        peer, _ = self.client(actor=2)
        text, _ = self.adventure()
        self.hallucination_adventure_begin(text, probe, restored, ids["extra"])
        cured = self.hallucination_adventure_finish(text, probe, peer)
        self.assertIsNone(hallucination_condition(cured, "rogue.hallucinating"))
        self.assertIsNone(checkpoint(self, probe)["actors"]["1"]["hallucination"])
        self.assertIsNone(observation(cured)["ground_items"][0]["presentation"])
        self.assertEqual(observation(cured)["ground_items"][0]["item"]["name"], "gold coin")
        self.assertTrue(any(row["name"] == "actual visible peer" for row in observation(cured)["visible_actors"]))
        cured = self.snapshot(probe)
        self.hallucination_samples["cured"] = self.hallucination_snapshot_sample(probe, cured)
        self.assertFalse(cured["state"]["wizard_game"])

    @non_graphical
    def test_imported_hallucination_first_blind_on_use_extend_and_exact_cure(self):
        package = prepare_imported_hallucination(self)
        self.server("--checkpoint-interval", 1, scenario=package)
        owner, initial = self.client(actor=1)
        peer, _ = self.client(actor=2)
        initial = acquire_hallucination_doses(self, owner, peer, initial,
                                              lambda a, b: self.advance(a, [b]))
        ids = hallucination_initial_items(self, initial)
        self.hallucination_drink(owner, peer, ids["blind"])
        first = self.hallucination_drink(owner, peer, ids["hallucination"])
        self.assertIsNotNone(hallucination_condition(first, "rogue.blindness"))
        self.assertIsNotNone(hallucination_condition(first, "rogue.hallucinating"))
        self.assertTrue(hallucination_item(first, ids["hallucination"])["identified"])
        self.assertTrue(all(row["presentation"] is None for row in observation(first)["ground_items"]))
        self.assertTrue(all(row["object_presentation"] is None for row in observation(first)["visible_cells"]))
        generation = checkpoint(self, owner)["actors"]["1"]["hallucination"]["generation"]
        second = self.hallucination_drink(owner, peer, ids["hallucination"])
        extension = hallucination_deadline(second, "rogue.hallucinating") - hallucination_deadline(first, "rogue.hallucinating")
        self.assertIn(extension, range(80800, 89201, 100))
        self.assertEqual(checkpoint(self, owner)["actors"]["1"]["hallucination"]["generation"], generation)
        ordinary = self.hallucination_drink(owner, peer, ids["healing"])
        self.assertIsNotNone(hallucination_condition(ordinary, "rogue.hallucinating"))
        self.hallucination_drink(owner, peer, ids["blind"])
        sight = self.hallucination_drink(owner, peer, ids["sight"])
        self.assertIsNotNone(hallucination_condition(sight, "rogue.hallucinating"))
        self.hallucination_drink(owner, peer, ids["blind"])
        cured = self.hallucination_drink(owner, peer, ids["extra"])
        self.assertIsNone(hallucination_condition(cured, "rogue.blindness"))
        self.assertIsNone(hallucination_condition(cured, "rogue.hallucinating"))
        self.assertIsNone(checkpoint(self, owner)["actors"]["1"]["hallucination"])
        self.assertEqual(observation(cured)["ground_items"][0]["item"]["name"], "gold coin")
        self.assertIsNone(observation(cured)["ground_items"][0]["presentation"])
        self.assertFalse(cured["state"]["wizard_game"])

    @non_graphical
    def test_imported_hallucination_acquired_map_and_paid_history_survive_door_cure_reopen(self):
        package = prepare_imported_hallucination(self, historical=True)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        owner, initial = self.client(actor=1)
        peer, _ = self.client(actor=2)
        initial = acquire_hallucination_doses(self, owner, peer, initial,
                                              lambda a, b: self.advance(a, [b]))
        ids = hallucination_initial_items(self, initial)
        first = self.hallucination_drink(owner, peer, ids["hallucination"])
        assert_hallucination_sample(self, observation(first), 0)
        target, = {row["id"] for row in observation(first)["visible_actors"]
                   if row["id"] != observation(first)["self_target"]}
        self.assertIsNone(self.act(owner, {"type": "use_ability", "id": "fixture.hallucination_plan",
            "invocation": {"aim": {"kind": "actor_target", "target": target}, "weapon": {"kind": "default"}}})["error"])
        acquired = self.advance(owner, [peer])
        plan = observation(acquired)["combat"]["public_plan"]
        self.assertEqual((int(plan["observed_at"]) - int(observation(first)["tick"]),
                          plan["subject_name"]), (100, "emu"))
        remembered = self.hallucination_memory(owner, acquired)
        self.assertTrue(any(row["item"]["presentation"] is not None for row in remembered["ground_items"]))
        door, = {cell["door"]["id"] for cell in observation(acquired)["visible_cells"] if cell.get("door")}
        self.assertIsNone(self.act(owner, {"type": "set_door", "door": door, "open": False})["error"])
        hidden = self.advance(owner, [peer])
        self.assertEqual(observation(hidden)["ground_items"], [])
        self.assertNotIn(remembered["key"], {cell["key"] for cell in observation(hidden)["visible_cells"]})
        self.assertEqual(self.hallucination_memory(owner, hidden), remembered)
        # Advance past the exact redraw while the source is hidden; paid
        # history and map memory must retain the captured initial guise.
        shifted = self.hallucination_wait_until(owner, peer,
            int(observation(first)["tick"]) + FIRST_DISGUISE_TICKS)
        self.assertEqual(observation(shifted)["ground_items"], [])
        self.assertEqual(observation(shifted)["combat"]["public_plan"], plan)
        self.assertEqual(self.hallucination_memory(owner, shifted), remembered)
        cured = self.hallucination_drink(owner, peer, ids["extra"])
        self.assertIsNone(hallucination_condition(cured, "rogue.hallucinating"))
        self.assertEqual(observation(cured)["ground_items"], [])
        self.assertEqual(observation(cured)["combat"]["public_plan"], plan)
        self.assertEqual(self.hallucination_memory(owner, cured), remembered)
        saved = checkpoint(self, owner)
        owner.stop(save=False)
        peer.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        owner, restored = self.client(actor=1)
        self.assertEqual(checkpoint(self, owner), saved)
        self.assertEqual(observation(restored)["combat"]["public_plan"], plan)
        self.assertEqual(self.hallucination_memory(owner, restored), remembered)
        self.assertEqual(observation(restored)["ground_items"], [])

    @non_graphical
    def test_imported_haste_adventure_paid_doses_and_source_free_reopen(self):
        package = prepare_imported_haste(self)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, _ = self.client(observe=True)
        text, _ = self.adventure()
        self.say(text, "take all")
        carried = self.snapshot(probe)
        self.assertTrue(settled(carried))
        potion, = items(carried, "potion")
        self.assertEqual(int(potion["quantity"]), 2)
        self.assertFalse(potion["identified"])
        self.assertEqual(observation(carried)["combat"]["own_stats"]["attributes"]["speed"], 0)
        def condition(frame, identity):
            return [row for row in observation(frame)["combat"]["own_stats"]["conditions"]
                    if row["condition"]["id"] == identity]
        self.assertEqual(condition(carried, "rogue.hasted"), [])
        before = checkpoint(self, probe)
        self.assertEqual(before["actors"]["1"]["turn_ticks"], 100)
        reply = self.say(text, "drink " + potion["name"])
        self.assertIn("finish drinking", reply.lower())
        hasted = self.snapshot(probe)
        remaining_potion, = items(hasted, "potion")
        self.assertEqual(int(remaining_potion["quantity"]), 1)
        self.assertTrue(remaining_potion["identified"])
        self.assertEqual(remaining_potion["name"], "potion of haste")
        active, = condition(hasted, "rogue.hasted")
        self.assertGreater(int(active["remaining_ticks"]), 0)
        self.assertLessEqual(int(active["remaining_ticks"]), 700)
        self.assertGreater(int(observation(hasted)["tick"]), int(observation(carried)["tick"]))
        self.assertEqual(observation(hasted)["combat"]["own_stats"]["attributes"]["speed"], 0)
        self.assertEqual(condition(hasted, "rogue.haste_exhaustion"), [])
        saved = checkpoint(self, probe)
        self.assertNotEqual(saved["draws"], before["draws"], "the real duration draw must be recorded")
        text.stop(save=False)
        probe.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        probe, restored = self.client(observe=True)
        self.assertEqual(checkpoint(self, probe), saved)
        self.assertEqual(condition(restored, "rogue.hasted"), condition(hasted, "rogue.hasted"))
        text, _ = self.adventure()
        # Re-resolve the new disclosed name after first-dose OnUse identification.
        second, = items(restored, "potion")
        reply = self.say(text, "drink " + second["name"])
        self.assertIn("finish drinking", reply.lower())
        overdosed = self.snapshot(probe)
        self.assertEqual(items(overdosed, "potion"), [])
        self.assertEqual(condition(overdosed, "rogue.hasted"), [])
        self.assertGreater(int(observation(overdosed)["tick"]), int(observation(restored)["tick"]))
        self.assertEqual(observation(overdosed)["combat"]["own_stats"]["attributes"]["speed"], 0)
        self.assertNotEqual(checkpoint(self, probe)["draws"], saved["draws"])
        self.assertFalse(overdosed["state"]["wizard_game"])
        self.assertNotIn('"type":"combat_diagnostics"', "".join(probe.transcript).replace(" ", ""))

    @non_graphical
    def test_haste_self_ability_privileged_capture_records_both_real_branches(self):
        package = prepare_imported_haste(self, diagnostic_ability=True)
        self.server("--checkpoint-interval", 1, scenario=package, wizard=True)
        owner, initial = self.client()
        carried = self.collect(owner, initial)
        self.assertTrue(settled(carried))
        ability, = [row for row in observation(carried)["combat"]["own_stats"]["abilities"]
                    if row["id"] == "fixture.haste_dose"]
        self.assertEqual(ability["reach"], {"kind": "self_only"})
        self.assertEqual(observation(carried)["combat"]["own_stats"]["attributes"]["speed"], 0)
        self.assertEqual(checkpoint(self, owner)["actors"]["1"]["turn_ticks"], 100)
        wizard, _ = self.client(WIZARD_TOKEN, observe=True)
        def message(client, kind):
            rows = [json.loads(line).get("message") for line in client.transcript if line.startswith("{")]
            return next(row for row in reversed(rows) if row and row["type"] == kind)
        enabled = self.command(wizard, {"type": "wizard", "command": "combat capture on"})
        self.assertFalse(enabled.get("error"), enabled.get("error"))
        self.assertTrue(message(wizard, "combat_diagnostics")["report"]["enabled"])
        self.haste_samples = {}
        for branch in ("hasted", "overdose"):
            before = self.snapshot(owner)
            self.assertTrue(settled(before))
            result = self.act(owner, {"type": "use_ability", "id": "fixture.haste_dose",
                "invocation": {"aim": {"kind": "actor_target", "target": observation(before)["self_target"]},
                               "weapon": {"kind": "default"}}})
            self.assertIsNone(result["error"])
            after = self.advance(owner, [])
            self.assertGreater(int(observation(after)["tick"]), int(observation(before)["tick"]))
            self.assertEqual(items(after, "potion"), items(carried, "potion"), "ability capture never impersonates potion consumption")
            # A new inspection requests a current picture; continuation pages stay frozen.
            self.snapshot(wizard)
            queried = self.command(wizard, {"type": "wizard", "command": "combat inspect"})
            self.assertFalse(queried.get("error"), queried.get("error"))
            sample = message(wizard, "combat_diagnostics")
            records = [record for record in sample["report"]["records"]
                       if any(effect["type"] == "haste_dose" and effect["outcome"]["type"] == branch
                              for effect in record["outcome"]["effects"])]
            record, = records
            self.assertEqual(record["ability"]["id"], "fixture.haste_dose")
            effect, = [effect for effect in record["outcome"]["effects"] if effect["type"] == "haste_dose"]
            self.assertEqual(str(effect["target"]), "1")
            self.assertEqual(effect["condition"]["id"], "rogue.hasted")
            self.assertEqual(effect["rest"]["id"], "rogue.haste_exhaustion")
            ticks = int(effect["outcome"]["duration" if branch == "hasted" else "rest"])
            self.assertIn(ticks, range(400, 701, 100) if branch == "hasted" else range(0, 701, 100))
            conditions = observation(after)["combat"]["own_stats"]["conditions"]
            self.assertEqual(any(row["condition"]["id"] == "rogue.hasted" for row in conditions), branch == "hasted")
            self.haste_samples[branch] = sample
        self.assertNotIn('"type":"combat_diagnostics"', "".join(owner.transcript).replace(" ", ""))

    @non_graphical
    def test_imported_torch_text_explicit_control_fuel_drop_and_source_free_reopen(self):
        package = prepare_imported_torch(self)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        probe, initial = self.client(observe=True)
        text, _ = self.adventure()
        self.say(text, "take all")
        carried = self.snapshot(probe)
        torch, = observation(carried)["inventory"]
        target = torch["id"]
        self.assertEqual(torch["class"], "tool")
        self.assertEqual(torch["name"], "torch")
        # Adventure binds disclosed nouns; probe handles are only for state lookup.
        self.assertEqual(observation(carried)["combat"]["own_stats"]["attributes"]["speed"], 0)
        def light(frame):
            return next(row for row in interactions(frame)["inventory"] if row["item"] == target)["portable_light"]
        def ticks(frame):
            return int(observation(frame)["tick"])
        def lit_cell(frame):
            return any(cell["position"] == {"x": 3, "y": 0, "z": 0} and cell["lit"]
                       for cell in observation(frame)["visible_cells"])
        self.assertEqual(light(carried), {"remaining": "100000", "lit": False,
                                         "ignitable": False, "extinguishable": False})
        self.assertFalse(lit_cell(carried))
        self.assertEqual(checkpoint(self, probe)["actors"]["1"]["turn_ticks"], 100)
        refused = self.say(text, "ignite torch")
        self.assertIn("can't ignite", refused.lower())
        self.assertEqual(ticks(self.snapshot(probe)), ticks(carried))
        self.say(text, "wield torch")
        held = self.snapshot(probe)
        self.assertFalse(light(held)["lit"], "equipping never auto-ignites")
        self.assertTrue(light(held)["ignitable"])
        self.assertFalse(lit_cell(held))
        self.assertIn("finish igniting", self.say(text, "ignite torch").lower())
        burning = self.snapshot(probe)
        self.assertEqual(ticks(burning), ticks(held) + 100)
        self.assertTrue(light(burning)["lit"])
        self.assertEqual(int(light(burning)["remaining"]), 100000)
        self.assertTrue(lit_cell(burning))
        def snapshot_message():
            messages = [json.loads(line).get("message") for line in probe.transcript if line.startswith("{")]
            return next(message for message in reversed(messages) if message and message["type"] == "snapshot")
        lit_sample = snapshot_message()
        self.assertIn("fuel:", self.say(text, "inventory").lower())
        self.say(text, "wait")
        elapsed = self.snapshot(probe)
        self.assertEqual(ticks(elapsed), ticks(burning) + 100)
        self.assertEqual(int(light(elapsed)["remaining"]), 99900)
        self.assertIn("finish extinguishing", self.say(text, "extinguish torch").lower())
        off = self.snapshot(probe)
        self.assertEqual(ticks(off), ticks(elapsed) + 100)
        self.assertFalse(light(off)["lit"])
        self.assertEqual(int(light(off)["remaining"]), 99800)
        self.assertFalse(lit_cell(off))
        self.torch_samples = {"lit": lit_sample, "off": snapshot_message()}
        self.say(text, "ignite torch")
        relit = self.snapshot(probe)
        self.say(text, "remove torch")
        stowed = self.snapshot(probe)
        self.assertFalse(light(stowed)["lit"])
        self.assertFalse(light(stowed)["ignitable"])
        self.assertEqual(int(light(stowed)["remaining"]),
                         int(light(relit)["remaining"]) - (ticks(stowed) - ticks(relit)))
        self.say(text, "wield torch")
        self.say(text, "ignite torch")
        before_drop = self.snapshot(probe)
        self.say(text, "drop torch")
        dropped = self.snapshot(probe)
        self.assertEqual(observation(dropped)["inventory"], [])
        self.assertTrue(lit_cell(dropped), "dropped flame remains a ground light source")
        saved = checkpoint(self, probe)
        self.assertTrue(saved["items"]["30"]["fuel"]["lit"])
        self.assertEqual(int(saved["items"]["30"]["fuel"]["remaining"]),
                         int(light(before_drop)["remaining"]) - (ticks(dropped) - ticks(before_drop)))
        self.assertFalse(dropped["state"]["wizard_game"])
        text.stop(save=False)
        probe.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        reopened, restored = self.client(observe=True)
        self.assertEqual(checkpoint(self, reopened), saved)
        self.assertTrue(lit_cell(restored))


    def test_native_ascii_torch_choices_explicit_ignite_extinguish_and_cancel(self):
        package = prepare_imported_torch(self)
        self.server(scenario=package)
        capture = self.directory / "torch.ppm"
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames", "--capture", capture])
        initial = self.ascii_frame(window, lambda frame: frame.get("state") and not frame["busy"]
                                   and frame["can_admit_intention"])
        self.assertTrue(initial["window_open"])
        native = self.native_keys(window)
        def press(name, action, **completion):
            return self.native_press(window, native, name, action, **completion)
        press("comma", "pickup")
        carried = press("Return", "enter", wait_for_ready=True, wait_for_admission=True)
        torch, = observation(carried)["inventory"]
        def light(frame):
            return next(row for row in interactions(frame)["inventory"]
                        if row["item"] == torch["id"])["portable_light"]
        self.assertFalse(light(carried)["lit"])
        self.assertFalse(light(carried)["ignitable"])
        # Tools are equipped through the generic extended command, not weapon-only w.
        native("Shift_L", True)
        try:
            press("3", "commands")
        finally:
            native("Shift_L", False)
        self.native_text(window, "equip")
        self.ascii_frame(window, lambda frame: frame.get("command_line") == "equip")
        press("Return", "enter")
        held = press("Return", "enter", wait_for_ready=True, wait_for_admission=True)
        self.assertFalse(light(held)["lit"])
        self.assertTrue(light(held)["ignitable"])
        asking = press("a", "apply")
        self.assertEqual(observation(asking), observation(held), "opening chooser is free")
        cancelled = press("Escape", "escape")
        self.assertEqual(observation(cancelled), observation(held))
        press("a", "apply")
        lit = press("Return", "enter", wait_for_ready=True, wait_for_admission=True)
        self.assertTrue(light(lit)["lit"])
        self.assertTrue(light(lit)["extinguishable"])
        self.assertEqual(int(observation(lit)["tick"]), int(observation(held)["tick"]) + 100)
        self.assertTrue(any(cell["position"] == {"x": 3, "y": 0, "z": 0} and cell["lit"]
                            for cell in observation(lit)["visible_cells"]))
        self.assertEqual(lit["messages"]["turn"].count("You finish igniting the torch."), 1)
        press("a", "apply")
        off = press("Return", "enter", wait_for_ready=True, wait_for_admission=True)
        self.assertFalse(light(off)["lit"])
        self.assertEqual(int(light(off)["remaining"]), 99900)
        self.assertEqual(off["messages"]["turn"].count("You finish extinguishing the torch."), 1)
        pixels = read_capture(capture).split(b"\n", 3)[3]
        self.assertEqual(len(pixels), 1200 * 800 * 3)
        self.assertGreater(len(set(pixels)), 8)



if __name__ == "__main__":
    unittest.main()
