"""Ordinary encoded Service composition for the production poison/sight potions.

Generic expiry/freeze owners are conditions::tests::extend_duration_preserves_one_
application_and_expires_without_protection and test_status_condition_process.
Perception's illuminated-eye and guise boundaries remain in perception::contract_tests.
"""
import json
import os
import unittest

from rules_draws import start
from service_contract_host import ServiceHost
from unexamined_item_process_support import place_unexamined_start_items
from utility_potions_package import (
    assert_extra_healing, assert_poison, assert_sight, condition, deadline, fixture, initial_items, inventory_item, observation, extra_healing_roll, fixture_roll,
)


POTIONS_SEED = 43


class UtilityServiceHarness(unittest.TestCase):
    make_fixture = staticmethod(fixture)
    actors = (1, 3)

    @classmethod
    def setUpClass(cls):
        executable = os.environ.get("TOR_SERVICE_CONTRACT_HOST")
        digest = os.environ.get("TOR_SERVICE_CONTRACT_SHA256")
        if not executable or not digest:
            raise RuntimeError("A qualified Service host and SHA-256 are required; no auto-build")
        cls.host = ServiceHost(executable, expected_sha256=digest)
        cls.addClassCleanup(cls.host.close)

    def setUp(self):
        self.case = self.host.call("create", **self.make_fixture())["case"]
        self.addCleanup(lambda: self.host.call("close", case=self.case))
        self.peers = {}
        self.serial = 0
        for actor in self.actors:
            peer = self.host.call("connect", case=self.case, role="player",
                                  user=f"owner-{actor}", actors=[actor])["connection"]
            self.peers[actor] = peer
            self.drain(actor)
            self.request(actor, {"type": "attach", "actor": str(actor)})
            self.request(actor, {"type": "acquire_control"})

    def drain(self, actor):
        result = self.host.call("drain", case=self.case, connection=self.peers[actor])
        self.assertTrue(result["live"])
        self.assertIsNone(result["closing"])
        rows = [json.loads(raw) for raw in result["frames"]]
        self.assertFalse([row for row in rows if row["type"] == "error"], rows)
        return rows

    def request(self, actor, request):
        self.serial += 1
        self.host.request(case=self.case, connection=self.peers[actor],
                          request_id=f"potion-{self.serial}", request=request)
        return self.drain(actor)

    def snapshots_from_rows(self, rows):
        snapshots = []
        pending = None
        for row in rows:
            kind = row["type"]
            if kind == "snapshot":
                self.assertIsNone(pending, "snapshot_part sequence interrupted by snapshot")
                snapshots.append(row["snapshot"])
            elif kind == "snapshot_part":
                part = row["part"]
                chunk = part["data"].encode("utf-8")
                if pending is None:
                    self.assertEqual(part["offset"], 0)
                    pending = {
                        "request_id": part["request_id"],
                        "context": part["context"],
                        "total_bytes": part["total_bytes"],
                        "chunks": bytearray(chunk),
                    }
                else:
                    self.assertEqual(part["request_id"], pending["request_id"])
                    self.assertEqual(part["context"], pending["context"])
                    self.assertEqual(part["total_bytes"], pending["total_bytes"])
                    self.assertEqual(part["offset"], len(pending["chunks"]))
                    pending["chunks"].extend(chunk)
                self.assertLessEqual(len(pending["chunks"]), pending["total_bytes"])
                if len(pending["chunks"]) == pending["total_bytes"]:
                    envelope = json.loads(pending["chunks"].decode("utf-8"))
                    self.assertEqual(envelope["type"], "snapshot")
                    snapshots.append(envelope["snapshot"])
                    pending = None
            else:
                self.assertIsNone(pending, f"snapshot_part sequence interrupted by {kind}")
        self.assertIsNone(pending, "incomplete snapshot_part sequence")
        return snapshots

    def snapshot(self, actor=1):
        rows = self.request(actor, {"type": "snapshot"})
        snapshots = self.snapshots_from_rows(rows)
        self.assertEqual(len(snapshots), 1)
        return snapshots[0]

    def take_unexamined_stock(self, category, count):
        frame = self.snapshot()
        for left in range(count, 0, -1):
            items = [row["item"] for row in observation(frame)["ground_items"]
                     if row["reachable"] and row["item"]["class"] == category
                     and not row["item"]["identified"]]
            self.assertEqual(len(items), left)
            frame = self.act(1, {"type": "take", "item": items[0]["id"], "quantity": None})
        # Transfer resolution can precede the end of the last pickup's recovery.
        # Start the witness at the ready boundary, not at the transfer tick.
        for _ in range(16):
            if frame["readiness"]["admission"] and observation(frame)["ready"]:
                return frame
            self.wait_ready_peers(1)
            self.assertEqual(self.step_and_drain(1)[0], {"status": "progress"})
            frame = self.snapshot()
        self.fail("Fixture stock pickup did not finish recovering")

    def wait_ready_peers(self, actor):
        for other in self.actors:
            if other != actor:
                peer = self.snapshot(other)
                if peer["readiness"]["admission"] and observation(peer)["ready"]:
                    self.request(other, self.command(peer, {"type": "wait"}))

    def step_and_drain(self, actor):
        result = self.host.call("step", case=self.case)
        rows = self.drain(actor)
        for other in self.actors:
            if other != actor:
                self.drain(other)
        return result, rows

    @staticmethod
    def command(frame, action):
        return {"type": "command", "context": {"stream": frame["context"],
            "readiness_revision": frame["readiness"]["revision"]}, "branch": frame["branch"],
            "command": {"type": "act", "action": action}}

    def act(self, actor, action):
        current = self.snapshot(actor)
        rows = self.request(actor, self.command(current, action))
        receipts = [row["receipt"] for row in rows if row["type"] == "ack"]
        self.assertEqual(len(receipts), 1)
        self.assertEqual(receipts[0]["type"], "admitted")
        intention = receipts[0]["intention"]
        for _ in range(64):
            statuses = [row["update"]["body"]["status"] for row in rows
                        if row["type"] == "update" and row["update"]["body"]["type"] == "intention"
                        and row["update"]["body"]["status"]["intention"] == intention
                        and row["update"]["body"]["status"]["actor"] == str(actor)]
            self.assertFalse([row for row in statuses if row["phase"] in ("failed", "cancelled")], statuses)
            if any(row["phase"] == "resolved" for row in statuses):
                return self.snapshot(actor)
            self.wait_ready_peers(actor)
            result, rows = self.step_and_drain(actor)
            self.assertEqual(result, {"status": "progress"})
        self.fail("Ordinary utility-item work did not resolve within 64 scheduler boundaries")


def ordinary_potions_fixture():
    data = fixture()
    # Seed 43: under owner-keyed rules draws the poison's Athletics
    # resistance fails, so Strength is lost (as in the process test).
    data["seed"] = POTIONS_SEED
    place_unexamined_start_items(data["manifest"], data["regions"],
                                 {"rogue.poison", "rogue.see_invisible", "rogue.extra_healing"})
    return data


class UtilityPotionsServiceContracts(UtilityServiceHarness):
    make_fixture = staticmethod(ordinary_potions_fixture)

    def drink(self, identity):
        return self.act(1, {"type": "drink", "item": identity})

    def test_poison_is_restorable_and_sight_cures_reveals_extends_without_identification(self):
        initial = self.take_unexamined_stock("potion", 3)
        ids = initial_items(self, initial)
        poisoned = self.drink(ids["poison"])
        assert_poison(self, poisoned, ids["poison"])
        restored = self.drink(ids["restore"])
        self.assertEqual(observation(restored)["combat"]["own_stats"]["restorable_losses"]["attributes"]["strength"], 0)
        blind = self.drink(ids["blind"])
        self.assertIsNotNone(condition(blind, "rogue.blindness"))
        self.assertFalse(any(row["name"] == "phantom" for row in observation(blind)["visible_actors"]))
        first = self.drink(ids["sight"])
        assert_sight(self, first, ids["sight"])
        self.assertEqual(inventory_item(first, ids["sight"])["quantity"], "2")
        self.assertGreaterEqual(int(condition(first, "rogue.see_invisible")["remaining_ticks"]), 80800)
        self.assertLessEqual(int(condition(first, "rogue.see_invisible")["remaining_ticks"]), 89200)
        second = self.drink(ids["sight"])
        assert_sight(self, second, ids["sight"])
        self.assertEqual(inventory_item(second, ids["sight"])["quantity"], "1")
        self.assertGreaterEqual(deadline(second) - deadline(first), 80800)
        self.assertLessEqual(deadline(second) - deadline(first), 89200)
        self.assertFalse(second["state"]["wizard_game"])

    def test_extra_healing_respects_owned_hd_caps_cures_blindness_and_identifies(self):
        ids = initial_items(self, self.take_unexamined_stock("potion", 3))
        blind = self.drink(ids["blind"])
        healed = self.drink(ids["extra"])
        # No attack or poison precedes this dose: the only draw from the
        # drinker's own stream before it is the ordinary blindness duration d85.
        state, _ = fixture_roll(start(POTIONS_SEED, "actor", 1), 85)
        _, rolled_amount = extra_healing_roll(state)
        assert_extra_healing(self, blind, healed, ids["extra"], rolled_amount=rolled_amount)
        self.assertFalse(healed["state"]["wizard_game"])
