"""Encoded Service contract for atomic pickup at the stack quantity limit."""
import json
from pathlib import Path
import tomllib

from utility_potions_package import observation
from utility_potions_service_contracts import UtilityServiceHarness


ROOT = Path(__file__).resolve().parent.parent
LARGE_PILE = (1 << 63) - 1
CAPACITY_MESSAGE = "The destination stack cannot hold the selected amount. Try a smaller amount."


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
