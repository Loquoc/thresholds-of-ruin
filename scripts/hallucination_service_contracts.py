"""Independent Python assertions over the production Service encoder.

These are Service witnesses, not transport/native-client or durable-store tests.
"""
import json

from hallucination_package import FIRST_DISGUISE_TICKS, assert_sample, fixture, initial_items
from process_harness import ProcessTestCase
from utility_potions_package import condition, deadline, inventory_item, observation
from utility_potions_service_contracts import UtilityServiceHarness

CONDITION = "rogue.hallucinating"


def ordinary_hallucination_fixture():
    data = fixture()
    # Keep the same object IDs and appearance sample inputs. Only the ordinary
    # drink witness needs unexamined stock, acquired through paid pickup.
    for item in data["regions"][0]["items"]:
        item.pop("carried_by", None)
    return data


class HallucinationServiceContracts(UtilityServiceHarness):
    make_fixture = staticmethod(ordinary_hallucination_fixture)
    actors = (1, 2)

    def drink(self, identity):
        return self.act(1, {"type": "drink", "item": identity})

    def test_exact_visual_sample_preserves_authority_and_queries_do_not_resample(self):
        initial = self.take_unexamined_stock("potion", 5)
        ids = initial_items(self, initial)
        self.assertTrue(any(row["name"] == "actual visible peer" for row in observation(initial)["visible_actors"]))
        self.assertEqual(observation(initial)["ground_items"][0]["item"]["name"], "gold coin")
        self.assertIsNone(observation(initial)["ground_items"][0]["presentation"])
        first = self.drink(ids["hallucination"])
        self.assertEqual(int(observation(first)["tick"]) - int(observation(initial)["tick"]), 100)
        assert_sample(self, observation(first), 0)
        self.assertEqual(inventory_item(first, ids["hallucination"])["name"], "potion of hallucination")
        self.assertEqual(inventory_item(first, ids["hallucination"])["quantity"], "5")
        self.assertTrue(inventory_item(first, ids["hallucination"])["identified"])
        self.assertGreaterEqual(int(condition(first, CONDITION)["remaining_ticks"]), 80800)
        self.assertLessEqual(int(condition(first, CONDITION)["remaining_ticks"]), 89200)
        self.assertEqual(observation(first)["ground_items"][0]["item"]["id"],
                         observation(initial)["ground_items"][0]["item"]["id"])
        for _ in range(4):
            current = self.snapshot()["state"]
            self.assertNotEqual(current["snapshot"], first["state"]["snapshot"])
            self.assertGreater(int(current["revision"]), int(first["state"]["revision"]))
            ProcessTestCase.assertDisclosedStateEqual(self, current, first["state"])
        peer = self.snapshot(2)
        self.assertIsNone(condition(peer, CONDITION))
        self.assertTrue(all(row["presentation"] is None for row in observation(peer)["ground_items"]))
        self.assertFalse(first["state"]["wizard_game"])

    def test_first_blind_on_use_repeat_duration_and_exact_extra_healing_cure(self):
        ids = initial_items(self, self.take_unexamined_stock("potion", 5))
        self.drink(ids["blind"])
        first = self.drink(ids["hallucination"])
        self.assertIsNotNone(condition(first, "rogue.blindness"))
        self.assertIsNotNone(condition(first, CONDITION))
        self.assertTrue(inventory_item(first, ids["hallucination"])["identified"])
        self.assertTrue(all(row["presentation"] is None for row in observation(first)["ground_items"]))
        self.assertTrue(all(row.get("object_presentation") is None for row in observation(first)["visible_cells"]))
        second = self.drink(ids["hallucination"])
        extension = deadline(second, CONDITION) - deadline(first, CONDITION)
        self.assertGreaterEqual(extension, 80800)
        self.assertLessEqual(extension, 89200)
        ordinary = self.drink(ids["healing"])
        self.assertIsNotNone(condition(ordinary, CONDITION))
        self.drink(ids["blind"])
        sight = self.drink(ids["sight"])
        self.assertIsNotNone(condition(sight, CONDITION))
        self.drink(ids["blind"])
        cured = self.drink(ids["extra"])
        self.assertIsNone(condition(cured, CONDITION))
        self.assertIsNone(condition(cured, "rogue.blindness"))
        self.assertEqual(observation(cured)["ground_items"][0]["item"]["name"], "gold coin")
        self.assertIsNone(observation(cured)["ground_items"][0]["presentation"])
        self.assertTrue(any(row["name"] == "actual visible peer" for row in observation(cured)["visible_actors"]))

    def test_peer_time_marks_owner_and_follower_visual_demand_before_requested_phase_pictures(self):
        ids = initial_items(self, self.take_unexamined_stock("potion", 5))
        first = self.drink(ids["hallucination"])
        assert_sample(self, observation(first), 0)
        start = int(observation(first)["tick"])
        next_turn = str(start + 100)
        follower = self.host.call("connect", case=self.case, role="spectator",
            user="hallucination-follower", actors=[1])["connection"]

        def drain_follower():
            result = self.host.call("drain", case=self.case, connection=follower)
            self.assertTrue(result["live"])
            self.assertIsNone(result["closing"])
            rows = [json.loads(raw) for raw in result["frames"]]
            self.assertFalse([row for row in rows if row["type"] == "error"])
            return rows

        drain_follower()
        self.host.request(case=self.case, connection=follower, request_id="follow",
                          request={"type": "attach", "actor": "1"})
        attached = [row["snapshot"] for row in drain_follower() if row["type"] == "snapshot"]
        self.assertEqual(len(attached), 1)
        assert_sample(self, observation(attached[0]), 0)
        self.request(1, self.command(first, {"type": "wait"}))
        owner_updates, follower_updates = [], []

        def collect(rows, output):
            for row in rows:
                for private in ("remaining_to_shift", "palette_index", "presentation_catalog"):
                    self.assertNotIn(private, json.dumps(row))
                if row["type"] == "update":
                    body = row["update"]["body"]
                    self.assertNotIn(body["type"], ("observation", "observation_delta"),
                                     "No picture was requested for this attachment")
                    if body["type"] == "outcome":
                        output.append(row["update"])

        for _ in range(16):
            status = self.host.call("step", case=self.case)["status"]
            collect(self.drain(1), owner_updates)
            collect(drain_follower(), follower_updates)
            self.drain(2)
            if any(row["cursor"]["tick"] == next_turn for row in owner_updates):
                break
            if status == "blocked":
                peer = self.snapshot(2)
                peer_tick = int(observation(peer)["tick"])
                self.assertLessEqual(start, peer_tick)
                self.assertLess(peer_tick, int(next_turn))
                self.assertTrue(peer["readiness"]["admission"])
                self.request(2, self.command(peer, {"type": "wait"}))
            else:
                self.assertEqual(status, "progress")

        for updates in (owner_updates, follower_updates):
            shifted = [row for row in updates if row["cursor"]["tick"] == next_turn]
            self.assertTrue(shifted, "actual unsolicited causal publication is required")
            self.assertTrue(any(row["body"]["visual_changed"] for row in shifted),
                            "The housekeeping boundary must invalidate both attachments' pictures")
        # The base clock advances, but age100 is below the minimum disguise
        # interval. Refresh demand is not itself a cosmetic reroll.
        current = self.snapshot()
        assert_sample(self, observation(current), 0)
        self.host.request(case=self.case, connection=follower, request_id="phase-picture",
                          request={"type": "snapshot"})
        refreshed = [row["snapshot"] for row in drain_follower() if row["type"] == "snapshot"]
        self.assertEqual(len(refreshed), 1)
        self.assertEqual(observation(refreshed[0])["tick"], next_turn)
        assert_sample(self, observation(refreshed[0]), 0)

        # Preserve the actual changed-picture witness at the independently
        # derived first boundary, rather than merely weakening phase-one checks.
        boundary = start + FIRST_DISGUISE_TICKS
        for target, sample in ((boundary - 100, 0), (boundary, 1)):
            owner_updates.clear()
            follower_updates.clear()
            for _ in range(128):
                current = self.snapshot()
                tick = int(observation(current)["tick"])
                self.assertLessEqual(tick, target, "must inspect the exact boundary")
                if tick == target:
                    break
                for actor, frame in ((1, current), (2, self.snapshot(2))):
                    if frame["readiness"]["admission"] and observation(frame)["ready"]:
                        self.request(actor, self.command(frame, {"type": "wait"}))
                self.assertEqual(self.host.call("step", case=self.case)["status"], "progress")
                collect(self.drain(1), owner_updates)
                collect(drain_follower(), follower_updates)
                self.drain(2)
            else:
                self.fail("seeded disguise boundary was not reached")
            assert_sample(self, observation(current), sample)
            self.host.request(case=self.case, connection=follower, request_id=f"picture-{target}",
                              request={"type": "snapshot"})
            pictures = [row["snapshot"] for row in drain_follower() if row["type"] == "snapshot"]
            self.assertEqual(len(pictures), 1)
            self.assertEqual(int(observation(pictures[0])["tick"]), target)
            assert_sample(self, observation(pictures[0]), sample)
            if target == boundary:
                for updates in (owner_updates, follower_updates):
                    self.assertTrue(any(int(row["cursor"]["tick"]) == boundary
                                        and row["body"]["visual_changed"] for row in updates),
                                    "both attachments require actual boundary refresh delivery")


def wizard_hallucination_fixture():
    data = fixture()
    data["wizard"] = True
    return data


class WizardHallucinationServiceContracts(UtilityServiceHarness):
    make_fixture = staticmethod(wizard_hallucination_fixture)
    actors = (1, 2)

    def private_frames(self, connection):
        result = self.host.call("drain", case=self.case, connection=connection)
        self.assertTrue(result["live"])
        self.assertIsNone(result["closing"])
        frames = [json.loads(raw) for raw in result["frames"]]
        self.assertFalse([row for row in frames if row["type"] == "error"], frames)
        return frames

    def private_request(self, connection, request):
        self.serial += 1
        self.host.request(case=self.case, connection=connection,
                          request_id=f"wizard-hallucination-{self.serial}", request=request)
        return self.private_frames(connection)

    def attach_private(self, role, user):
        connection = self.host.call("connect", case=self.case, role=role, user=user,
                                    actors=[1])["connection"]
        attached = self.private_request(connection, {"type": "attach", "actor": "1"})
        return connection, self.picture(attached)

    @staticmethod
    def picture(frames):
        [picture] = [row["snapshot"] for row in frames if row["type"] == "snapshot"]
        return picture

    def test_wizard_applied_hallucination_reaches_exact_owner_follower_cadence(self):
        wizard, basis = self.attach_private("wizard", "cadence-wizard")
        follower, native = self.attach_private("spectator", "cadence-follower")
        self.assertEqual(observation(native)["tick"], "0")
        self.assertIsNone(condition(native, CONDITION))
        request = self.command(basis, {"type": "wait"})
        request["command"] = {"type": "wizard", "expected_revision": basis["state"]["revision"],
                              "operation": f"condition apply self {CONDITION} 5000"}
        receipt, = [row["receipt"] for row in self.private_request(wizard, request)
                    if row["type"] == "ack"]
        self.assertEqual(receipt["type"], "immediate")

        def public_outcomes(rows):
            for row in rows:
                self.assertNotIn('"type": "wizard"', json.dumps(row))
                for private in ("remaining_to_shift", "palette_index", "presentation_catalog"):
                    self.assertNotIn(private, json.dumps(row))
            return [row["update"] for row in rows if row["type"] == "update"
                    and row["update"]["body"]["type"] == "outcome"]

        for rows in (self.drain(1), self.drain(2), self.private_frames(follower)):
            public_outcomes(rows)
        wizard_history = self.host.call("audit", case=self.case, actor=1, user="cadence-wizard")["history"]
        self.assertIn('"type": "wizard"', json.dumps(wizard_history))
        self.assertIn(CONDITION, json.dumps(wizard_history))
        owner_history = self.host.call("audit", case=self.case, actor=1, user="owner-1")["history"]
        self.assertNotIn('"type": "wizard"', json.dumps(owner_history))

        # Use exact, independently fixed seed42 generation0 samples also
        # asserted by the ordinary-drink witness, anchored at age zero here.
        for target, sample in ((0, 0), (100, 0), (FIRST_DISGUISE_TICKS - 100, 0),
                               (FIRST_DISGUISE_TICKS, 1)):
            owner_updates, follower_updates = [], []
            for _ in range(128):
                owner = self.snapshot()
                tick = int(observation(owner)["tick"])
                self.assertLessEqual(tick, target)
                if tick == target:
                    break
                for actor, frame in ((1, owner), (2, self.snapshot(2))):
                    if frame["readiness"]["admission"] and observation(frame)["ready"]:
                        self.request(actor, self.command(frame, {"type": "wait"}))
                self.assertEqual(self.host.call("step", case=self.case)["status"], "progress")
                owner_updates.extend(public_outcomes(self.drain(1)))
                follower_updates.extend(public_outcomes(self.private_frames(follower)))
                public_outcomes(self.drain(2))
            else:
                self.fail("Exact wizard hallucination sample was not reached")
            followed = self.picture(self.private_request(follower, {"type": "snapshot"}))
            for frame in (owner, followed):
                self.assertEqual(int(observation(frame)["tick"]), target)
                self.assertEqual(int(condition(frame, CONDITION)["remaining_ticks"]), 5000 - target)
                assert_sample(self, observation(frame), sample)
            peer = self.snapshot(2)
            self.assertIsNone(condition(peer, CONDITION))
            self.assertEqual(observation(peer)["ground_items"][0]["item"]["name"], "gold coin")
            self.assertIsNone(observation(peer)["ground_items"][0]["presentation"])
            if target == FIRST_DISGUISE_TICKS:
                for updates in (owner_updates, follower_updates):
                    self.assertTrue(any(int(update["cursor"]["tick"]) == target
                                        and update["body"]["visual_changed"] for update in updates),
                                    "both attachments require actual boundary refresh delivery")

        for _ in range(2):
            repeat = self.snapshot()
            ProcessTestCase.assertDisclosedStateEqual(self, repeat["state"], owner["state"])
            repeat = self.picture(self.private_request(follower, {"type": "snapshot"}))
            ProcessTestCase.assertDisclosedStateEqual(self, repeat["state"], followed["state"])
        self.host.call("disconnect", case=self.case, connection=follower)
        _, reopened = self.attach_private("spectator", "cadence-follower")
        self.assertEqual(int(observation(reopened)["tick"]), FIRST_DISGUISE_TICKS)
        assert_sample(self, observation(reopened), 1)
        ProcessTestCase.assertDisclosedStateEqual(self, reopened["state"], followed["state"])
