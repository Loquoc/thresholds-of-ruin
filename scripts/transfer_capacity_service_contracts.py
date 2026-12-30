"""Encoded Service contract for atomic pickup at the stack quantity limit."""
import json
from perceived_facts import item_name, refused
from pathlib import Path
import tomllib

from utility_potions_package import observation
from utility_potions_service_contracts import UtilityServiceHarness


ROOT = Path(__file__).resolve().parent.parent
LARGE_PILE = (1 << 63) - 1
CAPACITY_MESSAGE = "The destination stack cannot hold the selected amount. Try a smaller amount."
CAPACITY_REFUSAL = refused("pickup_stack_capacity")


def fixture():
    root = ROOT / "scenarios/tests/magic-items"
    manifest = tomllib.loads((root / "scenario.toml").read_text(encoding="utf-8"))
    manifest.pop("scripting")
    manifest["id"] = "pickup-capacity"
    manifest["characters"][0]["loadout"] = [{"archetype": "token", "quantity": 2}]
    manifest["archetypes"]["token"] = {"class": "misc", "name": "stack token",
                                     "identity": "item.misc.stack-token", "stackable": True}
    region = tomllib.loads((root / "regions/1.toml").read_text(encoding="utf-8"))
    region["items"] = [{"id": item, "at": [2, 2, 0], "archetype": "token", "quantity": LARGE_PILE}
                       for item in (100, 101)]
    return {"manifest": manifest, "regions": [region],
            "rules": (root / "rules.toml").read_text(encoding="utf-8"),
            "seed": 42, "wizard": False, "frame_bytes": 65536,
            "client_bytes": 262144, "total_bytes": 524288}


class TransferCapacityServiceContracts(UtilityServiceHarness):
    actors = (1,)
    make_fixture = staticmethod(fixture)

    def transfer_refusal(self, frame, selection):
        self.serial += 1
        connection = self.peers[1]
        self.host.request(case=self.case, connection=connection, request_id=f"transfer-{self.serial}",
                          request=self.command(frame, {"type": "take_batch", "selection": selection}))
        for _ in range(16):
            result = self.host.call("drain", case=self.case, connection=connection)
            self.assertTrue(result["live"])
            self.assertIsNone(result["closing"])
            errors = [row for raw in result["frames"] if (row := json.loads(raw))["type"] == "error"]
            if errors:
                error, = errors
                self.assertEqual(error["code"], "invalid_action")
                return error["message"]
            self.assertEqual(self.host.call("step", case=self.case), {"status": "progress"})
        self.fail("Pickup did not send a refusal")

    def test_overflow_has_a_distinct_explanation_without_undoing_the_walk(self):
        initial = observation(self.snapshot())
        walked = self.act(1, {"type": "move", "direction": "east"})
        for _ in range(16):
            if walked["readiness"]["admission"] and observation(walked)["ready"]:
                break
            self.assertEqual(self.step_and_drain(1)[0], {"status": "progress"})
            walked = self.snapshot()
        before = observation(walked)
        self.assertFalse(any(row["reachable"] for row in initial["ground_items"]))
        self.assertGreater(int(before["tick"]), int(initial["tick"]))
        self.assertEqual([row["quantity"] for row in before["inventory"]], ["2"])
        piles = [row["item"] for row in before["ground_items"] if row["reachable"]]
        self.assertEqual([row["quantity"] for row in piles], [str(LARGE_PILE)] * 2)
        rows = [{"item": row["id"], "quantity": None} for row in piles]

        wrong_amount = [{"item": piles[0]["id"], "quantity": str(LARGE_PILE + 1)}]
        self.assertIn("selected quantity is unavailable", self.transfer_refusal(walked, wrong_amount))
        overflow = self.transfer_refusal(self.snapshot(), rows)
        after = observation(self.snapshot())
        for field in ("position", "tick", "inventory", "ground_items"):
            self.assertEqual(after[field], before[field], field)
        self.assertEqual(overflow, CAPACITY_MESSAGE)

        # The offered remedy works: leave one unit of room in the request.
        rows[-1]["quantity"] = str(LARGE_PILE - 1)
        accepted = observation(self.act(1, {"type": "take_batch", "selection": rows}))
        self.assertEqual([row["quantity"] for row in accepted["inventory"]], [str((1 << 64) - 1)])
        self.assertEqual([row["item"]["quantity"] for row in accepted["ground_items"]], ["1"])

    def test_handoff_history_follows_the_resumer_not_the_new_current_controller(self):
        first = self.peers[1]

        def query(peer, request, *, allow_error=False):
            self.serial += 1
            self.host.request(case=self.case, connection=peer, request_id=f"handoff-{self.serial}",
                              request=request)
            return drain(peer, allow_error=allow_error)

        def drain(peer, *, allow_error=False):
            result = self.host.call("drain", case=self.case, connection=peer)
            self.assertTrue(result["live"])
            rows = [json.loads(raw) for raw in result["frames"]]
            if not allow_error:
                self.assertFalse([row for row in rows if row["type"] == "error"], rows)
            return rows

        def connect(user, role):
            peer = self.host.call("connect", case=self.case, role=role, user=user,
                                  actors=[1])["connection"]
            query(peer, {"type": "attach", "actor": "1"})
            return peer

        def snapshot(peer):
            current, = self.snapshots_from_rows(query(peer, {"type": "snapshot"}))
            return current

        def page(peer, branch=None, before=None):
            req = {"type": "history", "limit": 1, "before": before}
            if branch is not None:
                req.update(type="history_branch", branch=branch)
            rows = query(peer, req, allow_error=True)
            row, = [r for r in rows if r["type"] in ("history", "error")]
            return row["page"] if row["type"] == "history" else (row["code"], row["message"])

        current = self.act(1, {"type": "move", "direction": "east"})
        for _ in range(16):
            if current["readiness"]["admission"] and observation(current)["ready"]:
                break
            self.assertEqual(self.step_and_drain(1)[0], {"status": "progress"})
            current = self.snapshot()
        self.assertTrue(current["readiness"]["admission"])
        state = observation(current)
        stock = [row["item"] for row in state["ground_items"] if row["reachable"]]
        self.assertEqual([item["quantity"] for item in stock], [str(LARGE_PILE)] * 2)
        rows = query(first, self.command(current, {
            "type": "take_batch",
            "selection": [{"item": item["id"], "quantity": None} for item in stock],
        }))
        queued, = [m["receipt"] for m in rows if m["type"] == "ack"]
        self.assertEqual(queued["phase"], "queued")
        query(first, {"type": "release_control"})

        second = connect("resumer", "player")
        watcher = connect("resumer", "spectator")
        query(second, {"type": "acquire_control"})
        current = snapshot(second)
        self.assertIn(queued["intention"], current["readiness"]["resume"])
        resume = self.command(current, {"type": "wait"})
        resume["command"] = {"type": "resume_intention", "intention": queued["intention"]}
        query(second, resume)
        self.assertEqual(self.host.call("step", case=self.case), {"status": "progress"})
        for peer in (first, second, watcher):
            errors = [row["message"] for row in drain(peer, allow_error=True) if row["type"] == "error"]
            self.assertEqual(errors, [CAPACITY_MESSAGE] if peer == second else [])
        after = observation(snapshot(second))
        for field in ("position", "tick", "inventory", "ground_items"):
            self.assertEqual(state[field], after[field], field)

        # Switch current authority back: neither the original requester nor a
        # same-account spectator gains the private durable explanation.
        query(second, {"type": "release_control"})
        query(first, {"type": "acquire_control"})
        for branch in (None, current["branch"]):
            owner = page(second, branch)
            refusal, = owner["entries"]
            self.assertEqual(refusal.get("facts"), [CAPACITY_REFUSAL])
            self.assertEqual(refusal["content"], {"type": "private_facts", "recipient": "resumer"})
            self.assertEqual(owner["older_before"], refusal["id"])
            older = page(second, branch, refusal["id"])
            self.assertIsNone(older["older_before"])
            self.assertEqual(older["entries"][0]["content"]["action"]["type"], "move")
            for peer in (first, watcher):
                self.assertEqual(page(peer, branch), older)
                invalid = page(peer, branch, refusal["id"])
                self.assertIsInstance(invalid, tuple)

    def test_automatic_pickup_refusal_follows_the_character_not_the_account(self):
        owner = self.peers[1]

        def drain(peer):
            result = self.host.call("drain", case=self.case, connection=peer)
            self.assertTrue(result["live"])
            self.assertIsNone(result["closing"])
            return [json.loads(raw) for raw in result["frames"]]

        def query(peer, request):
            self.serial += 1
            self.host.request(case=self.case, connection=peer, request_id=f"automatic-{self.serial}",
                              request=request)
            return drain(peer)

        def connect(role):
            peer = self.host.call("connect", case=self.case, role=role, user="successor",
                                  actors=[1])["connection"]
            rows = query(peer, {"type": "attach", "actor": "1"})
            self.assertFalse(any(r["type"] == "error" for r in rows))
            return peer

        def page(peer, branch=None, before=None):
            req = {"type": "history", "limit": 1, "before": before}
            if branch is not None:
                req.update(type="history_branch", branch=branch)
            row, = [r for r in query(peer, req) if r["type"] in ("history", "error")]
            return row["page"] if row["type"] == "history" else (row["code"], row["message"])

        successor = connect("player")
        spectator = connect("spectator")
        before = self.snapshot()
        move = self.command(before, {"type": "move", "direction": "east"})
        context = move["context"]
        setting = query(owner, {"type": "set_auto_pickup", "context": context,
                                "branch": before["branch"], "revision": "1",
                                "policy": {"categories": ["misc"], "recover_own": False}})
        self.assertFalse(any(r["type"] == "error" for r in setting))
        move = self.command(self.snapshot(), {"type": "move", "direction": "east"})
        move_receipt, = [r["receipt"] for r in query(owner, move) if r["type"] == "ack"]
        self.assertEqual(move_receipt["phase"], "queued")
        drain(successor)
        drain(spectator)
        errors = [[], [], []]
        for _ in range(16):
            self.assertEqual(self.host.call("step", case=self.case), {"status": "progress"})
            for index, peer in enumerate((owner, successor, spectator)):
                errors[index].extend(r["message"] for r in drain(peer) if r["type"] == "error")
            if errors[0]:
                break
        self.assertEqual(errors, [[CAPACITY_MESSAGE], [], []])
        self.assertFalse(any(r["type"] == "error" for r in query(owner, {"type": "release_control"})))
        self.assertFalse(any(r["type"] == "error" for r in query(successor, {"type": "acquire_control"})))

        for branch in (None, before["branch"]):
            from_owner = page(owner, branch)
            from_successor = page(successor, branch)
            self.assertEqual([r.get("facts") for r in from_owner["entries"]], [[CAPACITY_REFUSAL]])
            self.assertEqual([r.get("facts") for r in from_successor["entries"]], [[CAPACITY_REFUSAL]])
            refusal, = from_successor["entries"]
            self.assertEqual(refusal["id"], from_owner["entries"][0]["id"])
            self.assertEqual(refusal["content"], {"type": "private_facts", "recipient": "successor"})
            watched = page(spectator, branch)
            self.assertEqual(watched, page(successor, branch, refusal["id"]))
            self.assertIsNone(watched["older_before"])
            self.assertEqual([r["content"]["action"]["type"] for r in watched["entries"]], ["move"])
            self.assertIsInstance(page(spectator, branch, refusal["id"]), tuple)

    def test_item_history_belongs_to_the_character_across_controller_handoffs(self):
        first = self.peers[1]

        def drain(peer):
            result = self.host.call("drain", case=self.case, connection=peer)
            self.assertTrue(result["live"])
            self.assertIsNone(result["closing"])
            rows = [json.loads(raw) for raw in result["frames"]]
            self.assertFalse([row for row in rows if row["type"] == "error"], rows)
            return rows

        def query(peer, request):
            self.serial += 1
            self.host.request(case=self.case, connection=peer, request_id=f"label-{self.serial}",
                              request=request)
            return drain(peer)

        def connect(role):
            peer = self.host.call("connect", case=self.case, role=role, user="resumer",
                                  actors=[1])["connection"]
            query(peer, {"type": "attach", "actor": "1"})
            return peer

        def snapshot(peer):
            current, = self.snapshots_from_rows(query(peer, {"type": "snapshot"}))
            return current

        current = self.act(1, {"type": "move", "direction": "east"})
        for _ in range(16):
            if current["readiness"]["admission"] and observation(current)["ready"]:
                break
            self.assertEqual(self.step_and_drain(1)[0], {"status": "progress"})
            current = snapshot(first)
        self.assertTrue(current["readiness"]["admission"])
        stock = [row["item"] for row in observation(current)["ground_items"] if row["reachable"]]
        self.assertEqual(len(stock), 2)
        rows = query(first, self.command(current, {"type": "take", "item": stock[0]["id"],
                                                   "quantity": "1"}))
        queued, = [m["receipt"] for m in rows if m["type"] == "ack"]
        self.assertEqual(queued["phase"], "queued")
        query(first, {"type": "release_control"})

        second = connect("player")
        watched = connect("spectator")
        query(second, {"type": "acquire_control"})
        resumed_frame = snapshot(second)
        self.assertIn(queued["intention"], resumed_frame["readiness"]["resume"])
        resume = self.command(resumed_frame, {"type": "wait"})
        resume["command"] = {"type": "resume_intention", "intention": queued["intention"]}
        query(second, resume)
        self.assertEqual(self.host.call("step", case=self.case), {"status": "progress"})
        for peer in (first, second, watched):
            drain(peer)
        self.assertEqual([row["quantity"] for row in observation(snapshot(second))["inventory"]], ["3"])

        query(second, {"type": "release_control"})
        query(first, {"type": "acquire_control"})
        for branch in (None, resumed_frame["branch"]):
            views = {}
            for label, peer in (("admitter", first), ("resumer", second), ("spectator", watched)):
                req = {"type": "history", "limit": 4}
                if branch is not None:
                    req.update(type="history_branch", branch=branch)
                page, = [m["page"] for m in query(peer, req) if m["type"] == "history"]
                entry, = [row for row in page["entries"]
                          if (row["content"].get("event") or {}).get("type") == "taken"]
                views[label] = (entry["id"], entry.get("facts"))
            entry_id = views["resumer"][0]
            known = (entry_id, [{"kind": "item_taken", "item": item_name("stack token"), "quantity": "1"}])
            self.assertEqual(views, {
                "admitter": known,
                "resumer": known,
                "spectator": (entry_id, None),
            })
