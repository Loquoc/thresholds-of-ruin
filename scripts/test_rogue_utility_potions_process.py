"""Actual server/headless utility doses and source-free recovery.

The source potion effects/conditions and Phantom remain unchanged. Geometry,
finite carried stock, exempt fixture nutrition and the stationary external foe
are explicit test setup. Service owns dose permutations; existing
test_magic_items_process and test_restorable_loss_process retain Text/native
Drink input. This witness adds no new frontend control or balance claim.
"""
import json
import sqlite3
import tomllib
from contextlib import closing
import shutil
import subprocess
import unittest

from arena_matrix import toml_source
from checkpoint_payload import read_journal_entries, uncompact_history
from headless_frames import transcript_frames
from process_harness import ProcessTestCase, ROOT
from rules_draws import actor_stream
from status_condition_package import actor_creature, checkpoint
from utility_potions_package import (
    assert_extra_healing, assert_poison, assert_sight, condition, deadline, fixture, initial_items, inventory_item, observation, extra_healing_roll, fixture_roll,
)

from unexamined_item_process_support import place_unexamined_start_items, take_unexamined_start_items

def literal_outcomes(player, start):
    lines = []
    for frame in transcript_frames(player.transcript, start):
        message = frame.get("message") or {}
        body = (message.get("update") or {}).get("body") or {}
        if body.get("type") == "outcome":
            lines.extend("".join(part.get("text", "") for part in fact["segments"])
                         for fact in body["facts"]["facts"] if fact["kind"] == "user_message")
    return lines


class RogueUtilityPotionsProcesses(ProcessTestCase):
    def snapshot(self, client):
        frame = self.request(client, {"type": "snapshot"})
        self.assertIsNone(frame["error"])
        return frame

    def package(self, *, second_restriction=False):
        source = fixture()
        if second_restriction:
            rules = tomllib.loads(source["rules"])
            blind = next(row for row in rules["overrides"]
                         if row["path"] == ["conditions", "rogue.blindness"])["value"]
            restriction = "fixture.second_sight_block"
            rules["overrides"].append({"op": "add", "path": ["conditions", restriction],
                                       "value": {**blind, "id": restriction, "family": restriction,
                                                 "name": "Second sight block"}})
            source["rules"] = toml_source(rules)
            potion = "fixture.sight_block"
            item = "item.potion.fixture.sight-block"
            source["manifest"]["archetypes"][potion] = {
                "name": "fixture sight blocker", "identity": item, "class": "potion",
                "consumable": {"effects": [{"kind": "apply_condition_for_turns", "condition": restriction,
                                           "duration": {"kind": "fixed", "amount": 100}}]}}
            runner = source["manifest"]["characters"][0]
            runner["loadout"].append({"archetype": potion, "quantity": 1})
            runner["known_identities"].append(item)
        place_unexamined_start_items(source["manifest"], source["regions"], {"rogue.poison", "rogue.see_invisible", "rogue.extra_healing"})
        package = self.directory / "utility-potions"
        (package / "regions").mkdir(parents=True)
        (package / "scenario.toml").write_text(toml_source(source["manifest"]), encoding="utf-8")
        (package / "regions/1.toml").write_text(toml_source(source["regions"][0]), encoding="utf-8")
        (package / "rules.toml").write_text(source["rules"], encoding="utf-8")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return package

    def drink(self, player, phantom, identity):
        self.assertIsNone(self.act(player, {"type": "drink", "item": identity})["error"])
        for _ in range(24):
            current = self.snapshot(player)
            combat = observation(current)["combat"]
            if (observation(current)["ready"] and not current["intentions"]
                    and combat["preparation_remaining"] is None and int(combat["recovery_remaining"]) == 0):
                return current
            peer = self.snapshot(phantom)
            if observation(peer)["ready"] and peer["readiness"]["admission"]:
                self.assertIsNone(self.act(phantom, {"type": "wait"})["error"])
        self.fail("Ordinary potion work exceeded its bounded external-peer decisions")

    def test_poison_sight_cure_extension_and_unknown_identity_survive_source_free_reopen(self):
        package = self.package()
        # Seed 43: the poison's Athletics resistance fails, so Strength is lost.
        server = self.server("--checkpoint-interval", 1, scenario=package, character=1, seed=43)
        player, initial = self.client(actor=1, omit_memory=True)
        phantom, _ = self.client(actor=3, omit_memory=True)
        initial = take_unexamined_start_items(self, player, (phantom,), initial, "potion", 3)
        ids = initial_items(self, initial)
        sight_appearance = inventory_item(initial, ids["sight"])["name"]
        poisoned = self.drink(player, phantom, ids["poison"])
        deficit = assert_poison(self, poisoned, ids["poison"])
        blind = self.drink(player, phantom, ids["blind"])
        before_healing = checkpoint(self, player)
        _, rolled_amount = extra_healing_roll(actor_stream(before_healing, 1))
        original_rows = actor_creature(before_healing)["build"]["hd"]
        self.assertEqual([row["owner"] for row in original_rows], [
            {"kind": "body", "form": "rogue.body.human", "ordinal": 0},
            {"kind": "personal", "id": 1}])
        self.assertEqual([row["health_policy"] for row in original_rows], ["maximized", "seeded"])
        self.assertEqual([row["health_origin"]["die"] for row in original_rows], [8, 10])
        _, personal_roll = fixture_roll(original_rows[1]["health_seed"], 10)
        self.assertEqual([row["health_improvement"] for row in original_rows], [0, 0])
        self.assertEqual([row["source"] for row in original_rows], [
            {"kind": "racial"}, {"kind": "class", "id": "warrior"}])
        healing_start = len(player.transcript)
        healed = self.drink(player, phantom, ids["extra"])
        improvement = assert_extra_healing(self, blind, healed, ids["extra"], rolled_amount=rolled_amount)
        self.assertEqual(improvement, min(10 - personal_roll - original_rows[1]["health_improvement"],
            int(rolled_amount > 0) + int(rolled_amount > 3)))
        self.assertEqual(observation(blind)["combat"]["hp"], observation(blind)["combat"]["max_hp"],
                         "This cure fixture has no damage; all rolled healing is excess")
        expected_rows = [dict(row) for row in original_rows]
        expected_rows[1]["health_improvement"] += improvement
        self.assertEqual(actor_creature(checkpoint(self, player))["build"]["hd"], expected_rows)
        live = literal_outcomes(player, healing_start)
        sight_cue = "Your sight returns."
        self.assertEqual(live.count(sight_cue), 1, live)
        blind = self.drink(player, phantom, ids["blind"])
        self.assertIsNotNone(condition(blind, "rogue.blindness"))
        sight_start = len(player.transcript)
        first = self.drink(player, phantom, ids["sight"])
        assert_sight(self, first, ids["sight"])
        self.assertEqual(inventory_item(first, ids["sight"])["name"], sight_appearance)
        first_sight_lines = literal_outcomes(player, sight_start)
        self.assertEqual(first_sight_lines.count(sight_cue), 1, first_sight_lines)
        already_sighted = len(player.transcript)
        second = self.drink(player, phantom, ids["sight"])
        assert_sight(self, second, ids["sight"])
        self.assertNotIn(sight_cue, literal_outcomes(player, already_sighted))
        self.assertEqual(inventory_item(second, ids["sight"])["quantity"], "1")
        self.assertGreaterEqual(deadline(second) - deadline(first), 80800)
        self.assertLessEqual(deadline(second) - deadline(first), 89200)
        self.assertEqual(observation(second)["combat"]["own_stats"]["restorable_losses"]["attributes"]["strength"], deficit)
        self.assertFalse(second["state"]["wizard_game"])
        self.flush_save(actor=1)
        player.stop(save=False)
        phantom.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        with closing(sqlite3.connect(self.save)) as database, database:
            journal = read_journal_entries(database)
            self.assertTrue(journal)
            uncompact_history(database)
            self.assertEqual(database.execute("SELECT count(*) FROM checkpoint").fetchone()[0], 0)
            self.assertEqual(read_journal_entries(database), journal)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        player, restored = self.client(actor=1, omit_memory=True)
        assert_poison(self, restored, ids["poison"])
        assert_sight(self, restored, ids["sight"])
        self.assertEqual(observation(restored)["inventory"], observation(second)["inventory"])
        self.assertEqual(observation(restored)["combat"]["own_stats"]["conditions"],
                         observation(second)["combat"]["own_stats"]["conditions"])
        self.assertEqual(deadline(restored), deadline(second))
        self.assertFalse(restored["state"]["wizard_game"])
        self.assertEqual(observation(restored)["combat"]["own_stats"]["hit_dice"],
                         observation(second)["combat"]["own_stats"]["hit_dice"])
        self.assertEqual(observation(restored)["combat"]["max_hp"], observation(second)["combat"]["max_hp"])
        player.write(json.dumps({"type": "request", "request": {
            "type": "history", "before": None, "limit": 50}}))
        response = self.frame(player, lambda frame: (frame.get("message") or {}).get("type") == "history")
        entries = response["message"]["page"]["entries"]
        # Extra healing and the first see-invisible dose cured separate episodes.
        self.assertEqual(sum(row.get("narration", []).count(sight_cue) for row in entries), 2)


    def test_extra_healing_when_sighted_does_not_claim_sight_returned(self):
        package = self.package()
        self.server(scenario=package, character=1, seed=42)
        player, initial = self.client(actor=1, omit_memory=True)
        phantom, _ = self.client(actor=3, omit_memory=True)
        carried = take_unexamined_start_items(self, player, (phantom,), initial, "potion", 3)
        extra = initial_items(self, carried)["extra"]
        self.assertIsNone(condition(carried, "rogue.blindness"))
        start = len(player.transcript)
        completed = self.drink(player, phantom, extra)
        self.assertEqual(inventory_item(completed, extra)["quantity"], "4")
        self.assertIsNone(condition(completed, "rogue.blindness"))
        self.assertNotIn("Your sight returns.", literal_outcomes(player, start))

    def test_removing_one_condition_while_sight_stays_blocked_does_not_announce_a_cure(self):
        package = self.package(second_restriction=True)
        self.server(scenario=package, character=1, seed=42)
        player, initial = self.client(actor=1, omit_memory=True)
        phantom, _ = self.client(actor=3, omit_memory=True)
        carried = take_unexamined_start_items(self, player, (phantom,), initial, "potion", 3)
        ids = initial_items(self, carried)
        blocker, = [row for row in observation(carried)["inventory"]
                    if row["name"] == "fixture sight blocker"]
        first = self.drink(player, phantom, blocker["id"])
        second = self.drink(player, phantom, ids["blind"])
        self.assertIsNotNone(condition(first, "fixture.second_sight_block"))
        self.assertIsNotNone(condition(second, "fixture.second_sight_block"))
        self.assertIsNotNone(condition(second, "rogue.blindness"))
        start = len(player.transcript)
        after = self.drink(player, phantom, ids["sight"])
        self.assertIsNone(condition(after, "rogue.blindness"))
        self.assertIsNotNone(condition(after, "fixture.second_sight_block"))
        self.assertIsNotNone(condition(after, "rogue.see_invisible"))
        self.assertFalse(inventory_item(after, ids["sight"])["identified"])
        self.assertNotIn("Your sight returns.", literal_outcomes(player, start))


if __name__ == "__main__":
    unittest.main()
