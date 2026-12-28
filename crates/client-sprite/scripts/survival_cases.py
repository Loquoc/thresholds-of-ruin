"""Sprite decisions on a real server, checked from an independent client."""
from linked_hold_package import NAMES
from process_harness import underfoot
from restorable_loss_harness import LossHelpers, losses
from restorable_loss_package import prepare as loss_package
from rules_draws import ZERO_ROLL_SEED
from strike_sequence_package import sequence_package
from test_linked_hold_process import LinkedHoldProcesses, holds, settled
from test_strike_sequences_process import StrikeSequenceFixture, combat, prefix


class SurvivalCases(LossHelpers):
    # Reuse the existing bounded peer driver. Only the sprite controls the hero
    # once the ordinary setup client has released it.
    advance = LinkedHoldProcesses.advance

    def test_native_character_lists_both_restorable_losses_until_the_dose_works(self):
        self.server(scenario=loss_package(self), seed=ZERO_ROLL_SEED)
        player, _ = self.client()
        injured = self.apply_losses(player)
        self.assertIsNone(self.request(player, {"type": "release_control"})["error"])
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.click("Character")
        hero = self.shown("Hero")
        label = "Restorable · Strength 1, maximum health 1"
        self.assertIn(label, [b[0] for b in hero["buttons"]])
        self.picture("Hero")
        self.click(label)
        pack = self.shown("Pack")
        bottle, = [b[0] for b in pack["buttons"] if b[0].startswith("Fixture restoration")]
        self.click(bottle)
        self.shown("Item")
        self.assertDisclosedStateEqual(self.snapshot(player)["state"], injured["state"])
        self.pick_from_menu("Drink")
        self.shown("Field", lambda f: f["ready"] and f["time"] > start["time"])
        final = self.snapshot(player)
        self.assertEqual(losses(final)["attributes"]["strength"], 0)
        self.assertEqual(losses(final)["maximum_health"], 0)
        self.assertEqual(int(combat(final)["max_hp"]) - int(combat(final)["hp"]), 2)
        self.assertEqual(final["state"]["observation"]["inventory"][0]["quantity"], "1")
        self.press("c")
        restored = self.shown("Hero")
        self.assertFalse(any("Restorable" in b[0] for b in restored["buttons"]))
        self.close_window()

    def test_native_choose_second_hold_without_struggling_against_the_first(self):
        _, _, peers, initial = LinkedHoldProcesses.establish(self)
        witness = peers.pop(1)
        first, second = holds(initial)
        self.assertIsNone(self.request(witness, {"type": "release_control"})["error"])
        self.open_game("--connect", self.address, "--touch-controls", "--size", "1120x700")
        start = self.shown("Field", lambda f: f["control"] and f["ready"])
        self.assertIn("Escape…", [b[0] for b in start["buttons"]])
        self.click("Escape…")
        menu = self.shown("Holds")
        choices = [b[0] for b in menu["buttons"] if b[0].startswith(("1.", "2."))]
        self.assertEqual(choices, [f"1. {NAMES[1]}", f"2. {NAMES[2]}"])
        self.assertNotIn(second["target"], str(menu))
        self.assertDisclosedStateEqual(self.snapshot(witness)["state"], initial["state"])
        self.click(choices[1])
        self.shown("Field")
        self.advance(witness, peers, lambda f: holds(f) == [first] and settled(f))
        self.shown("Field", lambda f: f["ready"] and any(b[0] == "Escape" for b in f["buttons"]))
        self.assertEqual(holds(self.snapshot(witness)), [first])
        self.close_window()

    def test_native_choose_breakaway_after_reviewing_strike_timing_and_recovery(self):
        self.server(scenario=sequence_package(self, autonomous=False))
        witness, initial = self.client()
        peer, _ = self.client(actor=2)
        sentinel = next(a["id"] for a in initial["state"]["observation"]["visible_actors"]
                        if a["name"] == "Sequence sentinel")
        action = {"type": "use_ability", "id": "triple_strike", "invocation": {
            "aim": {"kind": "actor_target", "target": sentinel}, "weapon": {"kind": "default"}}}
        self.assertIsNone(self.act(witness, action)["error"])
        StrikeSequenceFixture.sequence_peer_wait(self, peer)
        self.frame(witness, prefix)
        self.assertIsNone(self.request(witness, {"type": "release_control"})["error"])
        self.open_game("--connect", self.address, "--size", "1120x700")
        self.shown("Field", lambda f: f["control"] and f["ready"])
        boundary = self.snapshot(witness)
        self.assertEqual(combat(boundary)["sequence"], {
            "completed": 1, "total": 3, "next_strike_remaining": "50", "cancel_recovery_remaining": "250"})
        before = underfoot(boundary["state"])["key"]
        self.press("e")
        menu = self.shown("Actions")
        choices = [b[0] for b in menu["buttons"]]
        self.assertIn("Resume · Next strike in 50 moments", choices)
        self.assertIn("Stop · 250 moments to recover", choices)
        self.click("Break away")
        self.shown("Field", lambda f: f["aiming"])
        self.press("Escape")
        self.shown("Field", lambda f: not f["aiming"])
        self.assertDisclosedStateEqual(self.snapshot(witness)["state"], boundary["state"])
        self.press("e")
        self.shown("Actions")
        self.click("Break away")
        self.shown("Field", lambda f: f["aiming"])
        self.press("y")  # NW, an ordinary directional key
        self.frame(witness, lambda f: f.get("state") and combat(f)["sequence"] is None
                   and underfoot(f["state"])["key"] != before)
        after = self.snapshot(witness)
        self.assertIsNone(combat(after)["sequence"])
        self.assertNotEqual(underfoot(after["state"])["key"], before)
        self.assertGreaterEqual(int(combat(after)["recovery_remaining"]), 250)
        self.close_window()
