"""Real opt-in standalone throwing stacks: exact source, payment and recovery.

No tests import another test module. Shared dagger/arrow owners retain their
existing expectations; this owner reaches the newly supported carried stack.
"""
import copy
import json
import tomllib
import unittest
from unittest.mock import Mock

from fruit_catalog_package import remove_sources
from headless_frames import completed_state
from process_harness import ProcessTestCase, SPECTATOR_TOKEN, non_graphical, resource
from rogue_throwing_package import MISSILES, PRODUCTION, fixture, prepare
from status_condition_package import checkpoint, observation
from stream_relay import StreamRelay


def inventory(frame, name):
    return next(row for row in observation(frame)["inventory"] if row["name"] == name)


def focus_frame(tick, available):
    return {"state": {"observation": {"tick": str(tick), "combat": {
        "own_stats": {"resources": [{"resource": {"id": "focus"}, "available": available}]},
    }}}}


def saved_items(saved, identity):
    return [(identity_id, row) for identity_id, row in saved["items"].items()
            if row["spec"]["identity"] == {"rogue.dart": "item.weapon.dart", "rogue.shuriken": "item.weapon.shuriken"}[identity]]


class RogueThrowingFixtureTests(unittest.TestCase):
    def test_fixture_keeps_ordinary_kit_and_expertise_with_three_units_of_each_new_weapon(self):
        production = tomllib.loads((PRODUCTION / "scenario.toml").read_text(encoding="utf-8"))
        manifest, region = fixture()
        selected = copy.deepcopy(production["characters"][0])
        selected["anchor"] = "1/start"
        selected["known_identities"] += ["item.weapon.dart", "item.weapon.shuriken"]
        selected["loadout"] += [{"archetype": "rogue.dart", "quantity": 3},
                                {"archetype": "rogue.shuriken", "quantity": 3}]
        self.assertEqual(manifest["characters"], [selected])
        self.assertEqual(manifest["modules"], production["modules"])
        self.assertEqual(region["actors"], [{"id": 3, "at": [2, 2, 0],
                                             "archetype": "rogue.emu", "controller": "external"}])
        self.assertNotIn("floor_activation", manifest)
        self.assertNotIn("archetypes", manifest)
        self.assertEqual(MISSILES, ("rogue.dart", "rogue.shuriken"))


    def test_recovery_budget_counts_ticks_instead_of_text_waits(self):
        # Cover both Text schedules, including a run where eight waits
        # advance only 352 ticks and cannot restore two Focus from zero.
        for ticks_per_wait, expected_waits in ((44, 14), (100, 6)):
            with self.subTest(ticks_per_wait=ticks_per_wait):
                owner = RogueThrowingProcesses()
                text = Mock()
                text.command.return_value = ""
                start = 400
                frame = focus_frame(start, 0)
                frames = [focus_frame(start + elapsed, elapsed // 300)
                          for elapsed in range(ticks_per_wait,
                                               (expected_waits + 1) * ticks_per_wait,
                                               ticks_per_wait)]
                owner.settle = Mock(side_effect=frames)
                self.assertEqual(owner.recover_focus_with_text_waits(text, frame, 2), frames[-1])
                self.assertEqual(text.command.call_count, expected_waits)
                self.assertTrue(all(call.args == ("wait",) for call in text.command.call_args_list))

    def test_recovery_budget_reports_stuck_and_timed_out_focus(self):
        for ticks_per_wait, expected_waits in ((0, 32), (100, 3)):
            with self.subTest(ticks_per_wait=ticks_per_wait):
                owner = RogueThrowingProcesses()
                text = Mock()
                text.command.return_value = ""
                frame = focus_frame(400, 1)
                owner.settle = Mock(side_effect=[
                    focus_frame(400 + waits * ticks_per_wait, 1)
                    for waits in range(1, expected_waits + 1)
                ])
                with self.assertRaisesRegex(AssertionError, f"and {expected_waits} Text waits"):
                    owner.recover_focus_with_text_waits(text, frame, 2)
                self.assertEqual(text.command.call_count, expected_waits)

    def test_pause_boundary_waits_for_picture_without_advancing_or_resetting_play(self):
        def frame(sequence, kind, active, phase, **body):
            return {"type": "update", "cursor": {"sequence": str(sequence)},
                    "message": {"type": "update", "update": {
                        "body": {"type": kind, **body}}},
                    "state": {"observation": {"combat": {
                        "preparation_active": active, "preparation_remaining": "43"}}},
                    "intentions": [{"phase": phase, "intention": "original"}]}

        class OrderedClient:
            def __init__(self, frames):
                self.lines = [json.dumps(value) for value in frames]
                self.consumed = []

            def until(self, predicate, seconds, include_transcript):
                while self.lines:
                    line = self.lines.pop(0)
                    self.consumed.append(json.loads(line)["cursor"]["sequence"])
                    if predicate(line):
                        return line
                raise AssertionError("Expected picture never arrived")

        for already_paused in (False, True):
            with self.subTest(already_paused=already_paused):
                owner = RogueThrowingProcesses(
                    "test_text_carried_dart_and_shuriken_preserve_exact_pending_payload_after_source_deletion")
                initial = frame(15, "observation", True, "started")
                causal = frame(17, "intention", True, "paused")
                picture = frame(19, "observation_delta", False, "paused")
                frames = [frame(16, "outcome", True, "started", visual_changed=True),
                          causal, frame(18, "readiness", True, "paused"), picture]
                owner.probe = OrderedClient(frames[2:] if already_paused else frames)
                if already_paused:
                    owner.probe._picture_dirty = True
                    owner.probe._picture_stale = True
                owner.snapshot = lambda: causal if already_paused else initial
                actual = owner.paused_picture()
                self.assertEqual(actual, picture)
                self.assertEqual(owner.probe.consumed,
                                 ["18", "19"] if already_paused else ["16", "17", "18", "19"])
                self.assertEqual(owner.probe.lines, [])


class RogueThrowingProcesses(ProcessTestCase):
    graphical = True

    def setup_encounter(self):
        self.package = prepare(self)
        self.game = self.server("--checkpoint-interval", 1, scenario=self.package, seed=42)
        self.probe, first = self.client(observe=True)
        self.peer, target = self.client(actor=3)
        self.target_health = int(observation(target)["combat"]["hp"])
        self.replies = []
        return first

    def snapshot(self):
        return self.request(self.probe, {"type": "snapshot"})

    def settle(self):
        for _ in range(16):
            current = self.snapshot()
            if observation(current)["ready"] and not current["intentions"]:
                return current
            peer = self.request(self.peer, {"type": "snapshot"})
            self.assertTrue(observation(peer)["ready"], "external target must advance pending work")
            self.assertIsNone(self.act(self.peer, {"type": "wait"})["error"])
        self.fail("Throw did not settle within the bounded ordinary peer waits")

    def recover_focus_with_text_waits(self, text, current, required):
        start = int(observation(current)["tick"])
        missing = max(0, required - resource(current, "focus")["available"])
        # The ordinary Rogue fixture uses the shared 300 active ticks per
        # Focus point. One Text command can finish a shorter action recovery
        # instead of committing a full Wait, so it need not advance 100 ticks.
        budget = missing * 300
        for waits in range(33):
            available = resource(current, "focus")["available"]
            if available >= required:
                return current
            elapsed = int(observation(current)["tick"]) - start
            if elapsed >= budget or waits == 32:
                self.fail(f"Focus only reached {available}/{required} after "
                          f"{elapsed}/{budget} ticks and {waits} Text waits")
            self.assertNotIn("Server error", text.command("wait"))
            current = self.settle()

    def await_throw_started(self, name, previous_quantity):
        # Native/Text command acknowledgements need not mean remote execution.
        def started_or_released(frame):
            return (inventory(frame, name)["quantity"] == str(previous_quantity - 1)
                    or any(row["phase"] == "started" for row in frame["intentions"]))
        current = self.snapshot()
        return current if started_or_released(current) else self.frame(self.probe, started_or_released)

    def text(self):
        relay = StreamRelay(self.address, on_server_message=self.replies.append)
        self.addCleanup(relay.close)
        upstream = self.address
        self.address = relay.address
        try:
            return self.text_client()[0]
        finally:
            self.address = upstream

    def reply(self, kind, start):
        rows = [row for row in self.replies[start:] if row["type"] == kind]
        self.assertEqual(len(rows), 1, (kind, rows))
        return rows[0]

    def learn(self, text, expertise="knife"):
        self.assertIn("Starting skills", text.command("advancement"))
        self.assertIn("Confirm", text.command(f"advancement purchase 2 advancement expertise rogue.{expertise}"))
        self.assertNotIn("Server error", text.command("advancement confirm"))
        learned = self.settle()
        self.assertIn({"expertise": {"id": f"rogue.{expertise}", "name": expertise.title()},
                       "status": "active", "source_count": 1},
                      observation(learned)["combat"]["own_stats"]["expertises"])
        return learned

    def choose(self, text, name, direction):
        start = len(self.replies)
        self.assertIn(name, text.command("throw"))
        choices = self.reply("projectile_choices", start)["page"]["choices"]
        item = inventory(self.snapshot(), name)
        matches = [(index, choice) for index, choice in enumerate(choices)
                   if choice["source"]["item"] == item["id"]]
        self.assertEqual(len(matches), 1, choices)
        index, choice = matches[0]
        self.assertEqual(choice, {"kind": "throw", "source": {
            "kind": "carried", "item": item["id"], "socket": 10}})
        self.assertIn("Which direction?", text.command(str(index + 1)))
        start = len(self.replies)
        self.assertIn("Use this exact weapon action?", text.command(direction))
        preview = self.reply("ability_weapon_preview", start)["preview"]
        self.assertEqual(preview["ability"], "rogue.throw")
        self.assertEqual(preview["invocation"]["aim"]["delivery"], choice)
        self.assertEqual(preview["invocation"]["aim"]["direction"], direction)
        self.assertGreater(sum(cost["start"] + cost["resolution"]
                               for cost in preview["cost"].values() if cost), 0)
        return preview

    def paused_picture(self):
        paused = self.snapshot()
        if not any(row["phase"] == "paused" for row in paused["intentions"]):
            paused = self.frame(self.probe, lambda frame: any(
                row["phase"] == "paused" for row in frame["intentions"]))
        # Causal intention updates precede the demanded observation picture.
        return self.picture_after(self.probe, paused)

    @non_graphical
    def test_untrained_shuriken_is_a_normal_text_throw_from_a_carried_stack(self):
        initial = self.setup_encounter()
        expertises = observation(initial)["combat"]["own_stats"]["expertises"]
        self.assertFalse(any(row["expertise"]["id"] in {"rogue.knife", "rogue.shuriken"}
                             for row in expertises))
        text = self.text()
        preview = self.choose(text, "shuriken", "east")
        # The ordinary fixture's Speed scales the authored 60/40 ticks.
        self.assertEqual((preview["preparation"], preview["recovery"]), ("43", "29"))
        self.assertNotIn("Server error", text.command("yes"))
        self.await_throw_started("shuriken", 3)
        final = self.settle()
        self.assertEqual(inventory(final, "shuriken")["quantity"], "2")
        self.assertLess(int(observation(self.request(self.peer, {"type": "snapshot"}))["combat"]["hp"]),
                        self.target_health)

    @non_graphical
    def test_shuriken_expertise_halves_carried_throw_preview_and_captured_timing(self):
        self.setup_encounter()
        text = self.text()
        learned = self.learn(text, "shuriken")
        self.assertFalse(any(row["expertise"]["id"] == "rogue.knife"
                             for row in observation(learned)["combat"]["own_stats"]["expertises"]))
        preview = self.choose(text, "shuriken", "east")
        # The same Speed applies to the halved authored 30/20 ticks.
        self.assertEqual((preview["preparation"], preview["recovery"]), ("22", "15"))
        self.assertNotIn("Server error", text.command("yes"))
        pending = checkpoint(self, self.probe)["actors"]["1"]["pending"]["plan"]
        self.assertEqual((pending["preparation"], pending["recovery"]), (22, 15))
        self.assertTrue(pending["source"]["allocation"]["target"]["expert"])
        self.assertEqual(inventory(self.settle(), "shuriken")["quantity"], "2")

    @non_graphical
    def test_dart_expertise_improves_the_range_of_an_ordinary_dart_throw(self):
        self.setup_encounter()
        text = self.text()
        self.learn(text, "dart")
        self.choose(text, "dart", "east")
        self.assertNotIn("Server error", text.command("yes"))
        saved = checkpoint(self, self.probe)
        plan = saved["actors"]["1"]["pending"]["plan"]
        self.assertEqual(plan["range"], {"short_feet": 20, "long_feet": 60})
        self.assertTrue(plan["source"]["allocation"]["target"]["expert"])

    @non_graphical
    def test_equipping_carried_dart_stack_splits_one_and_preserves_remainder_after_restart(self):
        initial = self.setup_encounter()
        self.assertFalse(initial["state"]["wizard_game"])
        source = inventory(initial, "dart")
        self.assertEqual(source["quantity"], "3")
        owner, _ = self.client()
        accepted = self.act(owner, {"type": "equip", "item": source["id"], "slot": 10})
        self.assertIsNone(accepted["error"])
        equipped = self.settle()
        darts = [row for row in observation(equipped)["inventory"] if row["name"] == "dart"]
        self.assertEqual(sorted(int(row["quantity"]) for row in darts), [1, 2])
        remainder, = [row for row in darts if row["id"] == source["id"]]
        single, = [row for row in darts if row["id"] != source["id"]]
        self.assertEqual(remainder["quantity"], "2")
        self.assertEqual(single["quantity"], "1")
        slots = {row["item"]: row["equipped_slot"]
                 for row in observation(equipped)["interactions"]["inventory"]}
        self.assertIsNone(slots[source["id"]])
        self.assertEqual(slots[single["id"]], 10)
        saved = checkpoint(self, self.probe)
        retained = saved_items(saved, "rogue.dart")
        self.assertEqual(sorted(row["quantity"] for _, row in retained), [1, 2])
        self.assertTrue(all(not row["holds"] for _, row in retained))
        self.assertEqual(retained[0][1]["spec"], retained[1][1]["spec"])
        owner.stop(); self.probe.stop(); self.peer.stop(); self.game.stop(save=False)
        remove_sources(self, self.package)
        self.game = self.server("--checkpoint-interval", 1, seed=None)
        self.probe, restored = self.client(observe=True)
        self.assertDisclosedStateEqual(restored["state"], equipped["state"])
        self.assertEqual(checkpoint(self, self.probe), saved)

    @non_graphical
    def test_text_carried_dart_and_shuriken_preserve_exact_pending_payload_after_source_deletion(self):
        initial = self.setup_encounter()
        self.assertFalse(initial["state"]["wizard_game"])
        # Equip-one has its own acceptance witness below; keep this source stack
        # intact so the throw reservation and restart exercise all three units.
        text = self.text()
        start = len(self.replies)
        self.assertIn("dart", text.command("throw"))
        choices = self.reply("projectile_choices", start)["page"]["choices"]
        self.assertEqual([choice["source"]["item"] for choice in choices],
                         [inventory(initial, name)["id"] for name in ("dart", "shuriken")])
        text.command("cancel")
        self.choose(text, "dart", "east")
        self.assertNotIn("Server error", text.command("no"))
        self.assertDisclosedStateEqual(self.snapshot()["state"], initial["state"])
        learned = self.learn(text)
        self.choose(text, "dart", "east")
        self.assertNotIn("Server error", text.command("no"))
        self.assertDisclosedStateEqual(self.snapshot()["state"], learned["state"])
        terms = self.choose(text, "dart", "east")
        self.assertNotIn("Server error", text.command("yes"))
        started = self.snapshot()
        self.assertEqual(inventory(started, "dart")["quantity"], "3")
        focus = terms["cost"]["focus"]
        self.assertEqual(resource(started, "focus")["reserved"], focus["resolution"])
        self.assertEqual(resource(started, "focus")["balance"],
                         resource(learned, "focus")["balance"] - focus["start"])
        spectator, watched = self.client(token=SPECTATOR_TOKEN, observe=True)
        public = json.dumps([started, watched, self.replies])
        for private_field in ('"thrown_payload"', '"throw_carried"', '"allocation"'):
            self.assertNotIn(private_field, public)
        spectator.stop()
        saved = checkpoint(self, self.probe)
        pending = saved["actors"]["1"]["pending"]
        self.assertIsNotNone(pending)
        plan = pending["plan"]
        self.assertEqual(plan["kind"], "projectile")
        self.assertEqual(plan["source"]["kind"], "throw_carried")
        self.assertEqual(plan["range"], {"short_feet": 15, "long_feet": 45})
        frozen = plan["source"]["allocation"]["target"]
        self.assertFalse(frozen["expert"], "Knife expertise does not apply to darts")
        self.assertEqual(frozen["spec"]["expertise"], "rogue.dart")
        self.assertEqual(frozen["spec"]["base_traits"], [
            {"kind": "thrown", "range": {"short_feet": 15, "long_feet": 45}}
        ])
        payload = frozen["spec"]["thrown_payload"]
        self.assertEqual(payload["recovery"], "consumed_on_hit")
        self.assertIsNone(frozen["spec"]["launcher"])
        self.assertEqual(payload["damage"]["components"][0]["amount"],
                         {"type": "rolled", "count": 1, "sides": 3, "bonus": 0})
        source_id = str(plan["source"]["item"])
        self.assertEqual(saved["items"][source_id]["quantity"], 3)
        self.assertEqual(sum(row["quantity"] for row in saved["items"][source_id]["holds"]), 1)
        # Ordinary owner disconnect queues a pause, not an implicit resume.
        # Capture that authoritative boundary before shutdown/restart.
        text.stop()
        paused = self.paused_picture()
        paused_saved = checkpoint(self, self.probe)
        retained = paused_saved["actors"]["1"]["pending"]
        self.assertFalse(retained["active"])
        for field in ("plan", "hold", "origin", "intention", "progress", "item_payment", "remaining"):
            self.assertEqual(retained[field], pending[field], field)
        self.assertEqual(paused_saved["items"], saved["items"])
        self.assertEqual(paused_saved["rules_rng"], saved["rules_rng"])
        saved = paused_saved
        self.probe.stop(); self.peer.stop(); self.game.stop(save=False)
        remove_sources(self, self.package)
        self.game = self.server("--checkpoint-interval", 1, seed=None)
        self.probe, restored = self.client(observe=True)
        self.peer, _ = self.client(actor=3)
        self.assertDisclosedStateEqual(restored["state"], paused["state"])
        self.assertEqual(restored["intentions"], paused["intentions"])
        self.assertEqual(checkpoint(self, self.probe), saved)
        owner, _ = self.client()
        self.assertEqual(checkpoint(self, self.probe), saved, "acquiring control must not resume")
        resumed = self.command(owner, {"type": "resume_intention"})
        self.assertIsNone(resumed["error"])
        if not observation(resumed)["combat"]["preparation_active"]:
            resumed = self.frame(owner, lambda frame: observation(frame)["combat"]["preparation_active"]
                and any(row["phase"] == "started" and row["intention"] == paused["intentions"][0]["intention"]
                        for row in frame["intentions"]))
        self.assertTrue(observation(resumed)["combat"]["preparation_active"])
        self.assertTrue(any(row["phase"] == "started"
                            and row["intention"] == paused["intentions"][0]["intention"]
                            for row in resumed["intentions"]))
        thrown = self.settle()
        owner.stop()
        text = self.text()
        self.assertEqual(inventory(thrown, "dart")["quantity"], "2")
        self.assertEqual(resource(thrown, "focus")["reserved"], 0)
        target = self.request(self.peer, {"type": "snapshot"})
        self.assertLess(int(observation(target)["combat"]["hp"]), self.target_health)
        hit = checkpoint(self, self.probe)
        self.assertEqual(sum(row["quantity"] for _, row in saved_items(hit, "rogue.dart")), 2)
        self.assertFalse(any(row["item"]["name"] == "dart" for row in observation(thrown)["ground_items"]))
        self.assertEqual(hit["items"][source_id]["holds"], [])
        shuriken_terms = self.choose(text, "shuriken", "west")
        self.assertNotIn("Server error", text.command("yes"))
        pending_shuriken = checkpoint(self, self.probe)["actors"]["1"]["pending"]["plan"]
        shuriken_payload = pending_shuriken["source"]["allocation"]["target"]["spec"]["thrown_payload"]
        self.assertEqual(shuriken_payload["damage"]["components"][0]["amount"],
                         {"type": "rolled", "count": 2, "sides": 4, "bonus": 0})
        missed = self.settle()
        self.assertEqual(inventory(missed, "shuriken")["quantity"], "2")
        self.assertEqual(int(observation(self.request(self.peer, {"type": "snapshot"}))["combat"]["hp"]),
                         int(observation(target)["combat"]["hp"]))
        ground, = [row for row in observation(missed)["ground_items"] if row["item"]["name"] == "shuriken"]
        self.assertEqual(ground["item"]["quantity"], "1")
        self.assertNotEqual(ground["item"]["id"], inventory(missed, "shuriken")["id"])
        final = checkpoint(self, self.probe)
        self.assertEqual(sum(row["quantity"] for _, row in saved_items(final, "rogue.shuriken")), 3)
        self.assertTrue(all(not row["holds"] for _, row in saved_items(final, "rogue.shuriken")))
        # The ordinary Warrior has four Focus, not an unlimited fixture pool.
        # Let actual actor-active recovery fund the third two-Focus throw.
        required = sum(shuriken_terms["cost"]["focus"][key] for key in ("start", "resolution"))
        self.assertEqual(required, 2)
        recovered = self.recover_focus_with_text_waits(text, missed, required)
        self.assertEqual(inventory(recovered, "shuriken")["quantity"], "2")
        target_before_shuriken = self.request(self.peer, {"type": "snapshot"})
        # The probe can observe recovery before the Text client has applied
        # its own picture. A read-only snapshot binds the next picker to the
        # recovered revision; do not retry a throw or spend another turn.
        start = len(self.replies)
        self.assertNotIn("Server error", text.command("sync"))
        synced = self.reply("snapshot", start)["snapshot"]
        self.assertDisclosedStateEqual(completed_state(synced["state"]), recovered["state"])
        self.assertEqual(self.choose(text, "shuriken", "east")["cost"], shuriken_terms["cost"])
        confirmed = text.command("yes")
        self.assertNotIn("Server error", confirmed)
        self.assertNotIn("Action: Failed.", confirmed)
        self.await_throw_started("shuriken", 2)
        shuriken_hit = self.settle()
        self.assertEqual(inventory(shuriken_hit, "shuriken")["quantity"], "1")
        self.assertLess(int(observation(self.request(self.peer, {"type": "snapshot"}))["combat"]["hp"]),
                        int(observation(target_before_shuriken)["combat"]["hp"]))
        self.assertLess(int(observation(self.request(self.peer, {"type": "snapshot"}))["combat"]["hp"]),
                        self.target_health)
        final = checkpoint(self, self.probe)
        self.assertEqual(sum(row["quantity"] for _, row in saved_items(final, "rogue.shuriken")), 2)
        self.assertEqual(sum(int(row["item"]["quantity"]) for row in observation(shuriken_hit)["ground_items"]
                             if row["item"]["name"] == "shuriken"), 1)
        for _ in range(2):
            self.assertDisclosedStateEqual(self.snapshot()["state"], shuriken_hit["state"])
        self.assertEqual(checkpoint(self, self.probe), final)
        text.stop(); self.probe.stop(); self.peer.stop(); self.game.stop()
        self.server("--checkpoint-interval", 1, seed=None)
        self.probe, reopened = self.client(observe=True)
        self.assertDisclosedStateEqual(reopened["state"], shuriken_hit["state"])
        self.assertEqual(checkpoint(self, self.probe), final)


    def test_native_untrained_shuriken_picker_throws_one_unit_from_a_stack(self):
        first = self.setup_encounter()
        self.assertFalse(any(row["expertise"]["id"] in {"rogue.knife", "rogue.shuriken"}
                             for row in observation(first)["combat"]["own_stats"]["expertises"]))
        shuriken = inventory(first, "shuriken")
        self.assertEqual(shuriken["quantity"], "3")
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        initial = self.ascii_frame(window, lambda frame: frame["state"] is not None and not frame["busy"])
        self.assertTrue(initial["window_open"])
        native = self.native_keys(window)

        def press(name, key):
            return self.native_press(window, native, name, key)

        sources = press("t", "throw")
        rows = sources["projectile_selection"]["page"]["choices"]
        matches = [index for index, row in enumerate(rows)
                   if row["source"]["item"] == shuriken["id"]]
        self.assertEqual(len(matches), 1, rows)
        index, = matches
        self.assertEqual(rows[index], {"kind": "throw", "source": {
            "kind": "carried", "item": shuriken["id"], "socket": 10}})
        for _ in range(index):
            press("Down", "down")
        press("Return", "enter")
        preview = press("Right", "right")["weapon_preview"]["preview"]
        self.assertEqual((preview["preparation"], preview["recovery"]), ("43", "29"))
        press("Return", "enter")
        self.await_throw_started("shuriken", 3)
        self.assertEqual(inventory(self.settle(), "shuriken")["quantity"], "2")

    def test_native_carried_stack_picker_cancels_without_holding_and_confirms_one_unit(self):
        self.setup_encounter()
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        initial = self.ascii_frame(window, lambda frame: frame["state"] is not None and not frame["busy"])
        self.assertTrue(initial["window_open"])
        emus = [actor["position"] for actor in observation(initial)["visible_actors"]
                if actor.get("asset") == "creature.bird.emu"]
        glyphs = {tile["glyph"] for tile in initial["map_tiles"]
                  if tile["position"] in emus and tile["kind"] == "creature"}
        self.assertEqual(glyphs, {"E"})
        native = self.native_keys(window)
        dart = inventory(self.snapshot(), "dart")["id"]

        def press(name, key):
            return self.native_press(window, native, name, key)

        def choose(name, key):
            sources = press(name, key)
            rows = sources["projectile_selection"]["page"]["choices"]
            self.assertTrue(any("dart" in row for row in sources["projectile_rows"]))
            self.assertTrue(any("shuriken" in row for row in sources["projectile_rows"]))
            index = next(index for index, row in enumerate(rows) if row["source"]["item"] == dart)
            self.assertEqual(rows[index], {"kind": "throw", "source": {
                "kind": "carried", "item": dart, "socket": 10}})
            for _ in range(index):
                press("Down", "down")
            press("Return", "enter")
            preview = press("Right", "right")
            self.assertEqual(preview["weapon_preview"]["preview"]["ability"], "rogue.throw")
            return preview

        choose("t", "throw")
        cancelled = press("Escape", "escape")
        self.assertIsNone(cancelled["weapon_preview"])
        self.assertDisclosedStateEqual(cancelled["state"], initial["state"])
        self.assertEqual(inventory(self.snapshot(), "dart")["quantity"], "3")
        choose("f", "fire")
        self.assertTrue(press("Return", "enter")["window_open"])
        self.await_throw_started("dart", 3)
        final = self.settle()
        self.assertEqual(inventory(final, "dart")["quantity"], "2")
        saved = checkpoint(self, self.probe)
        self.assertEqual(sum(row["quantity"] for _, row in saved_items(saved, "rogue.dart")), 2)
        self.assertTrue(all(not row["holds"] for _, row in saved_items(saved, "rogue.dart")))


if __name__ == "__main__":
    unittest.main()
