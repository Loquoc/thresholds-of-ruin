"""One bounded production R/restoration composition with the unchanged Warrior.

The production R is autonomous. The unchanged Warrior fights it with disclosed
ordinary melee actions, then picks up and drinks one reachable production potion.
Only geometry and ground stock are fixtures; ordinary XP and growth remain active.
This is one starter-kit recovery witness, not generated-floor placement, an earned
route or balance. Population receipts own finite generation.

Unchanged contract owners, deliberately not multiplied here:
* abilities/restorable_loss_tests.rs: restoration_at_zero_deficit_is_a_successful_
  unchanged_effect; checked_loss_immunity_skips_its_draw_without_suppressing_the_
  primary; ordinary_consumable_restores_recorded_deficits_and_spends_exactly_one_item.
* simulation/tests/it/interactions.rs: drinking_consumes_at_completion_and_
  identifies_only_observable_effects (ineffective use and last-unit knowledge).
* test_restorable_loss_process.RestorableLossProcesses: pending restoration's
  frozen effects/hold and Text stats/drink; RestorableLossAsciiProcesses: native
  stats and Q drinking. Those unchanged clients retain their own real witnesses.
"""
import json
import shutil
import sqlite3
from contextlib import closing
import subprocess
import tomllib
import unittest

from arena_matrix import toml_source
from checkpoint_payload import decode_checkpoint_payload, read_journal_entries, uncompact_history
from process_harness import ProcessTestCase, ROOT, settle_rogue_action, hit_die_counts
from headless_frames import transcript_frames
from process_work_budget import ProcessBudgetExceeded, ProcessWorkBudget
from restorable_loss_harness import losses
from rogue_roster_package import PRODUCTION, encounter
from rogue_test_support import (cardinal_melee_candidate, disclosed_actor_candidates,
                                combat_text, text_observers_for_combat)
from scalar_wire import u64
from status_condition_package import actor_creature, checkpoint, combat, observation
from utility_potions_package import condition


BITE = "rogue.venomous_bite"
POTION = "rogue.restore_strength"
POTION_IDENTITY = "item.potion.restore-strength"
POTION_NAME = "potion of restore strength"
BITE_CUE = "The rattlesnake bites you."
HIDDEN_BITE_CUE = "You feel a sharp bite."
VENOM_CUE = "You feel weaker."
RESIST_CUE = "You resist an effect of the attack."
DISK_LIMIT = 64 * 1024 * 1024


def restoration_package(test, *, blind_drink=False, hidden_attacker=False,
                        force_miss=False, styled_bite=False, with_rattlesnake=True,
                        weak_bite=False):
    """Copy production modules and the actual unspent Warrior preset verbatim."""
    manifest, region = encounter("rattlesnake", character=1, autonomous=True)
    manifest["id"] = "rogue-rattlesnake-restoration"
    if blind_drink:
        # Use the real potion to remove visual perception, not an injected
        # event or a view mask that would leave the simulation sighted.
        manifest["characters"][0]["loadout"].append({"archetype": "rogue.blindness", "quantity": 1})
    region.update(size=[4, 1, 2], anchors={"start": [1, 0, 0]})
    if with_rattlesnake:
        region["actors"][0].update(at=[2, 0, 0])
    else:
        region["actors"].clear()
    # This restoration mechanism needs contact and underfoot pickup, not a
    # chase. Seal R's far end without changing production AI; the player's
    # west cell remains available for the original source-free revisit.
    region["walls"] = [[3, 0, z] for z in range(2)]
    # Explicit reachable stock, not evidence of a generated population attempt.
    region["items"] = [{"id": 1000, "at": [1, 0, 0], "archetype": POTION, "quantity": 1}]
    package = test.directory / "restoration"
    (package / "regions").mkdir(parents=True)
    (package / "catalog").mkdir()
    for module in manifest["modules"]:
        shutil.copy2(PRODUCTION / module, package / module)
    if hidden_attacker or force_miss or weak_bite:
        path = package / "catalog/creatures.toml"
        catalog = tomllib.loads(path.read_text(encoding="utf-8"))
        species = catalog["creatures"]["species"]
        if hidden_attacker:
            species["rogue.rattlesnake"]["modifiers"].append(
                {"scope": "always", "op": {"kind": "perception",
                 "value": {"kind": "invisible", "enabled": True}}})
        if weak_bite:
            # Take back the Speed 2 and rank 1 that join the bite's damage, so
            # that ring mail absorbs some landed blows entirely.
            [strike] = species["rogue.rattlesnake"]["melee"]["strikes"]
            strike["on_success"][0]["damage"]["components"][0]["amount"]["dice"]["bonus"] = -3
            # Last long enough for resisted, absorbed and wounding bites.
            species["rogue.rattlesnake"].setdefault("modifiers", []).append(
                {"scope": "always", "op": {"kind": "add", "value": 20, "stat": {"kind": "health"}}})
        if force_miss:
            player_species = manifest["characters"][0]["creature"]["species"]
            species[player_species].setdefault("modifiers", []).append(
                {"scope": "always", "op": {"kind": "add", "value": 30,
                 "stat": {"kind": "defense", "defense": "physical"}}})
        path.write_text(toml_source(catalog), encoding="utf-8", newline="\n")
    rules = package / "rules.toml"
    shutil.copy2(PRODUCTION / "rules.toml", rules)
    if styled_bite:
        text = rules.read_text(encoding="utf-8")
        anchor = 'id = "rogue.venomous_bite", name = "Venomous Bite", interaction = "hostile_to_target",'
        assert text.count(anchor) == 1
        rules.write_text(text.replace(anchor, anchor + ' effect_visual = "frost", effect_style = "contact.frost",'),
                         encoding="utf-8", newline="\n")
    (package / "scenario.toml").write_text(toml_source(manifest), encoding="utf-8", newline="\n")
    (package / "regions/1.toml").write_text(toml_source(region), encoding="utf-8", newline="\n")
    log = test.directory / "restoration-validation.log"
    test.work_budget.output.paths += (log,)
    test.check_disk()
    with log.open("w", encoding="utf-8") as output:
        result = subprocess.run([test.bin / ("tor-scenario" + test.suffix), "validate", package],
                                stdout=output, stderr=subprocess.STDOUT, timeout=30)
    test.check_disk()
    test.assertEqual(result.returncode, 0, log.read_text(encoding="utf-8")[-2000:])
    return package


def injury(frame):
    return u64(combat(frame)["max_hp"]) - u64(combat(frame)["hp"])


def potions(frame):
    return [item for item in observation(frame)["inventory"] if item["class"] == "potion"]


def bite_resistance_receipts(test):
    """Audit settled saved receipts only after ordinary disclosed actions finish.

    Boundary snapshots repeat events. Deduplicate by the real intention identity,
    and pair a rider with its primary bite, never infer resistance from zero loss.
    These private facts are assertions, not inputs to the gameplay driver.
    """
    with closing(sqlite3.connect(test.save.resolve().as_uri() + "?mode=ro", uri=True)) as database:
        row = database.execute("SELECT payload FROM checkpoint").fetchone()
        test.assertIsNotNone(row)
    saved = json.loads(decode_checkpoint_payload(row[0]))
    primary, riders, event_ticks = {}, {}, {}
    for game in [saved["game"], *(boundary["game"] for boundary in saved["boundaries"])]:
        for event in game["events"]:
            outcome = event.get("Resolved", {}).get("outcome", {})
            if outcome.get("actor") != 3 or outcome.get("target") != 1:
                continue
            if outcome.get("ability") == BITE:
                destination = primary
            elif outcome.get("resistance") is not None:
                destination = riders
            else:
                continue
            intention = outcome["intention"]
            test.assertIsNotNone(intention)
            if intention in destination:
                test.assertEqual(destination[intention], outcome)
            destination[intention] = outcome
            tick = int(game["tick"])
            event_ticks[intention] = min(tick, event_ticks.get(intention, tick))
    test.assertTrue(riders, "The fixed sample must retain actual poison-resistance receipts")
    test.assertTrue(riders.keys() <= primary.keys(), "Every poison receipt needs its actual delivery")
    return [(event_ticks[intention], primary[intention], rider) for intention, rider in sorted(riders.items())]


def live_user_cues(player, start):
    """A transport update is counted once; snapshots can repeat combat events."""
    for frame in transcript_frames(player.transcript, start):
        message = frame.get("message") or {}
        update = message.get("update", {})
        body = update.get("body", {})
        if body.get("type") == "outcome":
            for fact in body["facts"]["facts"]:
                if fact["kind"] == "user_message":
                    yield int(update["cursor"]["tick"]), "".join(
                        segment.get("text", "") for segment in fact["segments"])


def bite_cues(rows):
    return [(tick, line) for tick, line in rows if line in (BITE_CUE, HIDDEN_BITE_CUE, VENOM_CUE)]


def historical_cues(rows):
    return bite_cues((int(row["tick"]), line) for row in rows for line in row.get("narration", []))


def live_user_message_lines(player, start):
    for frame in transcript_frames(player.transcript, start):
        message = frame.get("message") or {}
        body = (message.get("update") or {}).get("body") or {}
        if body.get("type") == "outcome":
            for fact in body["facts"]["facts"]:
                if fact["kind"] == "user_message":
                    yield "".join(segment.get("text", "") for segment in fact["segments"])


# Seed 20: one resisted and one unresisted bite, both wounding, then ordinary
# restoration. Accumulation of repeated losses is witnessed by the creature unit
# tests, and venom from an absorbed blow by the weak-bite text sample.
BITE_SEED = 20
# Seed 17 with the weak bite: one resisted bite, and one absorbed blow whose
# venom is retained.
WEAK_BITE_SEED = 17


class RogueRestorationProcesses(ProcessTestCase):
    # Shared fixed seed. Owner-keyed rules draws (scripts/rules_draws.py) moved
    # the rattlesnake samples to BITE_SEED below. Zero loss cannot qualify
    # restoration. These permanent regressions never search or retry.
    seed = 7

    def setUp(self):
        super().setUp()
        self.work_budget = ProcessWorkBudget(requests=320, actor_ticks=8000,
                                             transcript_bytes=8 * 1024 * 1024)
        self.disk_peak = 0
        self.sample = {"seed": self.seed, "phase": "setup"}

    def check_disk(self):
        """Sample disk only at compiler, encounter and replay boundaries."""
        size = 0
        for path in self.directory.rglob("*"):
            try:
                size += path.stat().st_size if path.is_file() else 0
            except FileNotFoundError:  # SQLite may finish/remove a transient WAL.
                continue
        self.disk_peak = max(self.disk_peak, size)
        if size > DISK_LIMIT:
            raise ProcessBudgetExceeded("disk_bytes", size, DISK_LIMIT)
        self.work_budget.check()

    def tearDown(self):
        report = {**self.work_budget.report(), "sample": self.sample,
                  "sampled_disk_peak_bytes": self.disk_peak, "disk_limit_bytes": DISK_LIMIT}
        (self.directory / "work-budget.json").write_text(json.dumps(report, indent=2) + "\n",
                                                        encoding="utf-8")
        print("R/restoration budget: " + json.dumps(report, sort_keys=True), flush=True)
        if not self._failed():
            self.check_disk()
        super().tearDown()

    def launch(self, *args, **kwargs):
        self.work_budget.check()
        process = super().launch(*args, **kwargs)
        # Include server output as well as client and compiler output.
        self.work_budget.output.paths += (process.transcript.path,)
        self.work_budget.check()
        return process

    def client(self, *args, **kwargs):
        kwargs["omit_memory"] = True  # No assertion uses accumulated map memory.
        client, frame = super().client(*args, **kwargs)
        self.work_budget.track(client, frame)
        self.work_budget.check()
        return client, frame

    def command(self, client, value):
        self.work_budget.before()
        result = super().command(client, value)
        self.work_budget.after(client, result)
        return result

    def frame(self, client, predicate, seconds=15):
        return self.work_budget.frame_wait(super().frame, client, predicate, seconds=seconds)

    def execute(self, player, action, *, survive=True):
        return settle_rogue_action(self, player, self.act(player, action), survive=survive)

    def restoration_history(self, player):
        self.work_budget.before()
        player.write(json.dumps({"type": "request", "request": {
            "type": "history", "before": None, "limit": 32}}))
        response = self.frame(player, lambda frame: (frame.get("message") or {}).get("type") == "history")
        ready = self.frame(player, lambda frame: frame["type"] == "ready")
        self.work_budget.after(player, ready)
        return [row["narration"] for row in response["message"]["page"]["entries"]
                if "You feel your strength return." in row.get("narration", [])]

    def stop_case(self, server, player):
        # Explicit checkpoint requests own the save; cleanup must add no request.
        server.stop(save=False); player.stop(save=False)
        self.check_disk()

    def history_rows(self, player):
        self.work_budget.before()
        player.write(json.dumps({"type": "request", "request": {
            "type": "history", "before": None, "limit": 100}}))
        page = self.frame(player, lambda frame: (frame.get("message") or {}).get("type") == "history")
        self.frame(player, lambda frame: frame["type"] == "ready")
        result = page["message"]["page"]
        self.assertIsNone(result["older_before"], "The bounded encounter must fit in the History sample")
        return result["entries"]

    def assert_starter(self, player, initial):
        self.assertFalse(initial["state"]["wizard_game"])
        self.assertEqual(hit_die_counts(combat(initial)["own_stats"]["hit_dice"]),
                         {("racial", "racial"): 1, ("class", "warrior"): 1})
        self.assertEqual({row["name"]: int(row["quantity"]) for row in observation(initial)["inventory"]},
                         {"mace": 1, "ring mail": 1, "clean bandage": 3, "food ration": 1})
        names = {row["id"]: row["name"] for row in observation(initial)["inventory"]}
        self.assertEqual({names[row["item"]]: row["slot"]["id"]
                          for row in observation(initial)["interactions"]["inventory"]
                          if row["equipped_slot"] is not None},
                         {"mace": "weapon", "ring mail": "body_armor"})
        overview = self.command(player, {"type": "advancement", "command": "overview"})
        self.assertEqual(overview["advancement_page"]["entries"][0]["value"]["points"],
                         {"earned": "1", "spent": "0", "unspent": "1"})

    def fight_visible_rattlesnake(self, player, current):
        attacks = 0
        for _ in range(24):
            target = next((row for row in disclosed_actor_candidates(observation(current)["visible_actors"])
                           if row["name"] == "rattlesnake"), None)
            if target is None or combat(current)["terminal"]:
                break
            self.assertTrue(cardinal_melee_candidate(target))
            current = self.execute(player, {"type": "use_ability", "id": "basic_melee",
                "invocation": {"aim": {"kind": "actor_target", "target": target["id"]},
                               "weapon": {"kind": "default"}}}, survive=False)
            attacks += 1
        return current, attacks

    def test_visible_bite_renders_once_without_ability_label_in_both_text_modes(self):
        package = restoration_package(self, weak_bite=True)
        self.sample["seed"] = WEAK_BITE_SEED
        server = self.server("--checkpoint-interval", 1, scenario=package, character=1, seed=WEAK_BITE_SEED)
        player, current = self.client(actor=1)
        observers = text_observers_for_combat(self)
        start = len(player.transcript)
        current, _ = self.fight_visible_rattlesnake(player, current)
        written = checkpoint(self, player)
        self.assertTrue(actor_creature(written, 3)["dead"])
        attempts = bite_resistance_receipts(self)
        self.assertEqual({rider["resistance"]["success"] for _, _, rider in attempts}, {False, True})
        self.assertTrue(any(not rider["resistance"]["success"] and not any(
            effect["kind"] == "damage" and effect["amount"] for effect in primary["effects"])
            for _, primary, rider in attempts))
        weakness = sum(not rider["resistance"]["success"] for _, _, rider in attempts)
        live = list(live_user_cues(player, start))
        self.assertEqual(len(bite_cues(live)), len(attempts) + weakness)
        resisted = [tick for tick, _, rider in attempts if rider["resistance"]["success"]]
        self.assertEqual([tick for tick, line in live if line == RESIST_CUE], resisted)
        history_ticks = sorted(int(row["tick"]) for row in self.history_rows(player)
                               for line in row.get("narration", []) if line == RESIST_CUE)
        self.assertEqual(len(history_ticks), len(resisted))
        self.assertTrue(all(0 <= delivery - entry <= 100
                            for entry, delivery in zip(history_ticks, sorted(resisted))))
        scripted, adventure = combat_text(observers)
        self.stop_case(server, player)

        # The player's own strike must survive a passage that also carries a bite.
        self.assertRegex(adventure, r"(?:You strike|You land a blow on|Your attack connects with) "
                                   r"the rattlesnake\.")
        for mode, rendered in (("script", scripted), ("adventure", adventure)):
            with self.subTest(mode=mode):
                self.assertEqual(rendered.count(BITE_CUE), len(attempts))
                self.assertEqual(rendered.count(VENOM_CUE), weakness)
                self.assertEqual(rendered.count(RESIST_CUE), len(resisted))
                self.assertNotIn("Venomous Bite", rendered)

    def wait_for_visible_bite(self, player, current):
        misses = []
        for _ in range(4):
            current = self.execute(player, {"type": "wait"})
            misses = [event for event in combat(current)["events"]
                      if event["type"] == "ability" and event["ability"]["id"] == BITE]
            if misses:
                break
        return current, misses

    def test_visible_bite_miss_uses_an_attempt_not_contact_in_both_text_modes(self):
        package = restoration_package(self, force_miss=True)
        server = self.server("--checkpoint-interval", 1, scenario=package, character=1, seed=self.seed)
        player, before = self.client(actor=1)
        observers = text_observers_for_combat(self)
        current, misses = self.wait_for_visible_bite(player, before)
        self.assertEqual([event["outcome"] for event in misses], ["miss"])
        self.assertEqual(losses(current), losses(before))
        self.assertEqual(injury(current), injury(before))
        rendered_modes = combat_text(observers)
        self.stop_case(server, player)
        for mode, rendered in zip(("script", "adventure"), rendered_modes):
            with self.subTest(mode=mode):
                self.assertNotIn(BITE_CUE, rendered)
                self.assertNotIn(HIDDEN_BITE_CUE, rendered)
                self.assertNotIn(VENOM_CUE, rendered)
                self.assertNotIn(RESIST_CUE, rendered)
                self.assertIn("tries to bite you, but misses.", rendered)
                self.assertNotIn("Venomous Bite", rendered)

    def test_blind_hidden_bite_keeps_only_felt_contact_and_truthful_miss(self):
        package = restoration_package(self, blind_drink=True, hidden_attacker=True)
        server = self.server("--checkpoint-interval", 1, scenario=package, character=1, seed=self.seed)
        player, initial = self.client(actor=1)
        observers = text_observers_for_combat(self)
        start = len(player.transcript)
        other, _ = self.client(observe=True, actor=3)
        other_start = len(other.transcript)
        potion, = potions(initial)
        current = self.execute(player, {"type": "drink", "item": potion["id"]})
        self.assertIsNotNone(condition(current, "rogue.blindness"))
        for _ in range(4):
            current = self.execute(player, {"type": "wait"})
        self.assertIsNotNone(condition(current, "rogue.blindness"))
        self.assertTrue(all(row["name"] != "rattlesnake" for row in observation(current)["visible_actors"]))
        checkpoint(self, player)
        attempts = bite_resistance_receipts(self)
        held_back = [rider["resistance"]["success"] for _, _, rider in attempts]
        self.assertEqual(set(held_back), {False, True})
        live = list(live_user_cues(player, start))
        resisted = [tick for tick, _, rider in attempts if rider["resistance"]["success"]]
        self.assertEqual([tick for tick, line in live if line == RESIST_CUE], resisted)
        expected = [line for _, line in bite_cues(live)]
        self.assertEqual(expected.count(HIDDEN_BITE_CUE), len(attempts))
        self.assertEqual(expected.count(VENOM_CUE), held_back.count(False))
        rendered_modes = combat_text(observers)
        self.assertIsNone(self.request(other, {"type": "observe"})["error"])
        self.assertNotIn(RESIST_CUE, [line for _, line in live_user_cues(other, other_start)])
        self.assertFalse(any(RESIST_CUE in row.get("narration", []) for row in self.history_rows(other)))
        other.stop(save=False)
        self.stop_case(server, player)
        for mode, rendered in zip(("script", "adventure"), rendered_modes):
            with self.subTest(mode=mode):
                self.assertEqual(rendered.count(HIDDEN_BITE_CUE), len(attempts))
                self.assertEqual(rendered.count(VENOM_CUE), held_back.count(False))
                self.assertEqual(rendered.count(RESIST_CUE), len(resisted))
                self.assertIn("Something attacks you, but misses.", rendered)
                self.assertNotIn("rattlesnake", rendered.lower())
                self.assertNotIn("venomous bite", rendered.lower())
                self.assertNotIn("Something attacks you.", rendered)

    def test_missed_bite_does_not_announce_contact_or_flash(self):
        package = restoration_package(self, force_miss=True)
        server = self.server("--checkpoint-interval", 1, scenario=package, character=1, seed=self.seed)
        player, current = self.client(actor=1)
        before = current
        start = len(player.transcript)
        current, misses = self.wait_for_visible_bite(player, current)
        self.assertTrue(misses, "The fixture must deliver an actual resolved bite attempt")
        self.assertTrue(all(event["outcome"] == "miss" for event in misses), misses)
        self.assertEqual(losses(current), losses(before))
        self.assertEqual(injury(current), injury(before))
        disclosed = [event for frame in transcript_frames(player.transcript, start)
                     if frame.get("state") is not None for event in combat(frame)["events"]]
        self.assertEqual(bite_cues(live_user_cues(player, start)), [])
        self.assertEqual(historical_cues(self.history_rows(player)), [])
        self.assert_no_false_bite_flash(disclosed)
        self.stop_case(server, player)

    def test_authored_contact_visual_is_not_suppressed(self):
        package = restoration_package(self, force_miss=True, styled_bite=True)
        server = self.server("--checkpoint-interval", 1, scenario=package, character=1, seed=self.seed)
        player, current = self.client(actor=1)
        for _ in range(4):
            current = self.execute(player, {"type": "wait"})
            effects = [event for event in combat(current)["events"]
                       if event["type"] == "effect" and (event.get("ability") or {}).get("id") == BITE]
            if effects:
                break
        self.assertTrue(effects, "Authored contact styling must remain visible")
        self.assertTrue(all(effect["presentation"]["style"] == "contact.frost"
                            and effect["presentation"]["visual"] == "frost" for effect in effects), effects)
        self.stop_case(server, player)

    def assert_no_false_bite_flash(self, events):
        self.assertFalse(any(event["type"] == "effect" and event["presentation"]["form"] == "flash"
                             and event.get("delivery") == "target" for event in events),
                         "An unstyled natural bite must not manufacture a visible flash")

    def test_blind_warrior_feels_bite_from_a_disclosed_adjacent_attacker(self):
        self.check_blind_contact(hidden_attacker=False)

    def test_blind_warrior_feels_hidden_bite_without_learning_attacker(self):
        self.check_blind_contact(hidden_attacker=True)

    def check_blind_contact(self, *, hidden_attacker):
        package = restoration_package(self, blind_drink=True, hidden_attacker=hidden_attacker)
        server = self.server("--checkpoint-interval", 1, scenario=package, character=1, seed=self.seed)
        player, initial = self.client(actor=1)
        self.assertFalse(initial["state"]["wizard_game"])
        named = [row["id"] for row in observation(initial)["visible_actors"] if row["name"] == "rattlesnake"]
        self.assertEqual(len(named), int(not hidden_attacker))
        potion, = potions(initial)
        current = self.execute(player, {"type": "drink", "item": potion["id"]})
        self.assertIsNotNone(condition(current, "rogue.blindness"))
        blinded_at = int(observation(current)["tick"])
        prior_strength_loss = losses(current)["attributes"]["strength"]
        self.sample["phase"] = "blind contact"
        start = len(player.transcript)
        other = self.client(observe=True, actor=3)[0] if hidden_attacker else None
        other_start = len(other.transcript) if other else 0
        for _ in range(4):
            current = self.execute(player, {"type": "wait"})
            self.assertIsNotNone(condition(current, "rogue.blindness"))
            self.assertEqual([row["id"] for row in observation(current)["visible_actors"]
                              if row["name"] == "rattlesnake"], named,
                             "Blindness alone need not hide the adjacent rattlesnake")
            if losses(current)["attributes"]["strength"] > prior_strength_loss:
                break
        self.assertGreater(losses(current)["attributes"]["strength"], prior_strength_loss,
                           "The fixed blind arm needs a real venom consequence")
        checkpoint(self, player)
        attempts = [(tick, primary, rider) for tick, primary, rider in bite_resistance_receipts(self)
                    if tick > blinded_at]
        self.assertTrue(attempts, "The lost Strength needs its independently stored natural bite")
        expected = []
        for tick, primary, rider in attempts:
            self.assertTrue(primary["check"]["success"])
            expected.append((tick, HIDDEN_BITE_CUE if hidden_attacker else BITE_CUE))
            if not rider["resistance"]["success"]:
                expected.append((tick, VENOM_CUE))
        self.assertIn(VENOM_CUE, [line for _, line in expected])
        disclosed = [event for frame in transcript_frames(player.transcript, start)
                     if frame.get("state") is not None for event in combat(frame)["events"]]
        self.assert_no_false_bite_flash(disclosed)
        if hidden_attacker:
            # A nearby unseen creature may have an anonymous reference. That
            # is not knowledge of its identity and cannot license named prose.
            silhouette, = [row["id"] for row in observation(current)["visible_actors"] if not row["name"]]
            self.assertTrue(any(event["type"] == "unseen_ability" and event["caster"] == silhouette
                                for event in disclosed), "The delivery must retain only an anonymous source")
            self.assertFalse(any(event["type"] == "ability" and event["ability"]["id"] == BITE
                                 for event in disclosed), "The hidden bite must not disclose the ability label")
            for frame in transcript_frames(player.transcript, start):
                message = frame.get("message") or {}
                body = message.get("update", {}).get("body", {})
                if body.get("type") != "outcome":
                    continue
                if any(fact["kind"] == "combat"
                       and fact["event"]["type"] == "unseen_ability"
                       and fact["event"]["caster"] == silhouette
                       and fact["event"].get("prose") == "described_contact"
                       for fact in body["facts"]["facts"]):
                    self.blind_bite_wire_sample = message
                    break
            else:
                self.fail("No committed anonymous bite with its separate contact description")
        else:
            self.assertTrue(any(event["type"] == "ability" and event["caster"] in named
                                and event["ability"]["id"] == BITE for event in disclosed))
        live = bite_cues(live_user_cues(player, start))
        history = [cue for cue in historical_cues(self.history_rows(player)) if cue[0] > blinded_at]
        if other:
            self.assertIsNone(self.request(other, {"type": "observe"})["error"])
            self.assertEqual(bite_cues(live_user_cues(other, other_start)), [])
            self.assertEqual(historical_cues(self.history_rows(other)), [])
            other.stop(save=False)
        self.stop_case(server, player)
        self.assertEqual(live, expected, "a felt bite must name only a disclosed source")
        # History labels an action by its entry/admission tick, not the
        # delivery tick. Keep exact occurrence timing on the live transport;
        # compare ordered lines and the enclosing 100-tick wait here.
        self.assertEqual([line for _, line in history], [line for _, line in expected])
        self.assertTrue(all(0 <= live_tick - entry_tick <= 100
                            for (entry_tick, _), (live_tick, _) in zip(history, expected)),
                        (history, expected))

    def test_full_strength_dose_is_spent_without_discovery_and_replays_one_no_change_cue(self):
        package = restoration_package(self, with_rattlesnake=False)
        server = self.server("--checkpoint-interval", 1, scenario=package, character=1, seed=self.seed)
        player, initial = self.client(actor=1)
        ground, = [row["item"] for row in observation(initial)["ground_items"]
                   if row["item"]["class"] == "potion" and row["reachable"]]
        carried = self.execute(player, {"type": "take", "item": ground["id"], "quantity": None})
        dose, = potions(carried)
        self.assertEqual((dose["quantity"], dose["identified"]), ("1", False))
        before = checkpoint(self, player)
        self.assertEqual(losses(carried)["attributes"].get("strength", 0), 0)
        self.assertNotIn(POTION_IDENTITY, before["actors"]["1"]["knowledge"])
        mark = len(player.transcript)
        after = self.execute(player, {"type": "drink", "item": dose["id"]})
        self.assertEqual(int(observation(after)["tick"]) - int(observation(carried)["tick"]), 100)
        self.assertEqual(potions(after), [])
        self.assertEqual(combat(after)["own_stats"]["attributes"], combat(carried)["own_stats"]["attributes"])
        self.assertEqual(losses(after), losses(carried))
        saved = checkpoint(self, player)
        self.assertNotIn("1000", saved["items"])
        self.assertNotIn(POTION_IDENTITY, saved["actors"]["1"]["knowledge"])

        cue = "Nothing seems to happen."
        related = {cue, "You feel your strength return.", f"You recognize the {POTION_NAME}."}

        def dose_cues(lines):
            return [line for line in lines if line in related]

        def history_cues(client):
            return dose_cues(line for row in self.history_rows(client) for line in row.get("narration", []))

        self.assertEqual(dose_cues(live_user_message_lines(player, mark)), [cue])
        self.assertEqual(history_cues(player), [cue])
        self.stop_case(server, player)
        shutil.rmtree(package)
        with closing(sqlite3.connect(self.save)) as database, database:
            journal = read_journal_entries(database)
            self.assertTrue(journal)
            uncompact_history(database)
            self.assertEqual(database.execute("SELECT count(*) FROM checkpoint").fetchone()[0], 0)
            self.assertEqual(read_journal_entries(database), journal)
        self.server("--checkpoint-interval", 0, scenario=ROOT / "scenarios/two-room", seed=None)
        player, reopened = self.client(actor=1)
        self.assertDisclosedStateEqual(reopened["state"], after["state"])
        self.assertEqual(history_cues(player), [cue])

    def test_unchanged_warrior_recovers_rattlesnake_loss_with_one_ordinary_potion_and_replays(self):
        package = restoration_package(self)
        self.sample["seed"] = BITE_SEED
        server = self.server("--checkpoint-interval", 1, scenario=package, character=1, seed=BITE_SEED)
        player, initial = self.client(actor=1)
        self.assert_starter(player, initial)
        ground = [row for row in observation(initial)["ground_items"] if row["item"]["class"] == "potion"]
        self.assertEqual(len(ground), 1)
        self.assertTrue(ground[0]["reachable"])
        self.assertEqual(ground[0]["position"], {"x": 0, "y": 0, "z": 0})
        self.assertEqual(ground[0]["item"]["quantity"], "1")
        self.assertFalse(ground[0]["item"]["identified"])
        self.assertNotIn(POTION_NAME, json.dumps(initial))
        foe_id = next(row["id"] for row in observation(initial)["visible_actors"]
                      if row["name"] == "rattlesnake")
        self.sample["phase"] = "fight"
        start = len(player.transcript)
        current, attacks = self.fight_visible_rattlesnake(player, initial)
        events = [event for frame in transcript_frames(player.transcript, start)
                  if frame.get("state") is not None
                  and int(frame["state"]["revision"]) > int(initial["state"]["revision"])
                  for event in combat(frame)["events"]]
        self.assert_no_false_bite_flash(events)
        venom = any(event["type"] == "ability" and event["ability"]["id"] == BITE
                    and event["caster"] == foe_id for event in events)
        died = any(event["type"] == "died" and event["actor"] == foe_id for event in events)
        deficit = losses(current)["attributes"]["strength"]
        recovery = combat(current)["own_stats"]["health_recovery"]
        remaining = int(recovery["period_ticks"]) - int(recovery["elapsed_ticks"])
        self.sample.update(attacks=attacks, deficit=deficit, dead=combat(current)["dead"],
                           injury=injury(current), recovery_ticks_remaining=remaining,
                           observed_venom=venom, observed_r_death=died)
        self.check_disk()
        self.assertFalse(combat(current)["dead"], "Fixed starter-kit sample died; do not buff or extend bounds")
        killed = checkpoint(self, player)
        self.assertTrue(actor_creature(killed, 3)["dead"], "R survived the bounded ordinary fight")
        self.assertTrue(venom, "Autonomous production R must disclose a resolved Venomous Bite")
        self.assertTrue(died, "The Warrior must observe R die, not merely disappear")
        self.assertTrue(any(event["type"] == "ability" and event["ability"]["id"] == "basic_melee"
            and event["caster"] == observation(initial)["self_target"] and event["target"] == foe_id
            and event["outcome"] == "applied" for event in events))
        attempts = bite_resistance_receipts(self)
        self.assertEqual({rider["resistance"]["success"] for _, _, rider in attempts}, {False, True})
        retained = 0
        resisted_damage = 0
        expected_bite_cues = []
        self.assertEqual(len({tick for tick, _, _ in attempts}), len(attempts))
        for tick, primary, rider in attempts:
            self.assertEqual(primary["check"], {"actor": "user", "success": True, "opposed": False})
            self.assertIsNone(primary["resistance"])
            self.assertTrue(primary["target_rider_participated"])
            self.assertIsNone(rider["check"], "Poison must not add a second Physical resistance check")
            self.assertIsNone(rider["ability"])
            self.assertEqual(rider["participation"], {"check": "none", "payload": {"kind": "target"}})
            resisted = rider["resistance"]["success"]
            expected_bite_cues.append((tick, BITE_CUE))
            self.assertEqual(rider["resistance"], {"actor": "target", "success": resisted, "opposed": False})
            if resisted:
                self.assertEqual(rider["result"], "unaffected")
                self.assertEqual(rider["effects"], [])
                resisted_damage += sum(effect["amount"] for effect in primary["effects"]
                                       if effect["kind"] == "damage")
            else:
                self.assertEqual(rider["result"], "applied")
                self.assertEqual(rider["effects"], [{"kind": "lose_attribute", "attribute": "strength", "amount": 1}])
                retained += 1
                expected_bite_cues.append((tick, VENOM_CUE))
        self.assertGreater(resisted_damage, 0, "Successful poison resistance must not erase bite damage")
        self.assertEqual(deficit, retained, "Retained loss must equal delivered, unresisted poison payloads")
        self.assertGreater(deficit, 0, "Fixed sample needs actual retained Strength loss")
        self.assertGreater(injury(current), 0, "Fixed sample needs a real surviving injury")
        self.assertGreater(remaining, 200, "Pickup/drink must precede passive Health recovery")
        self.assertGreater(actor_creature(killed)["earned_progress"]["earned_xp"], 0)
        bite_lines = bite_cues(live_user_cues(player, start))
        seen_rows = self.history_rows(player)
        self.sample["phase"] = "restoration"

        # Actions use only current disclosed handles. Private saved IDs below
        # are audit assertions after the choices, never a gameplay oracle.
        ground = next(row for row in observation(current)["ground_items"]
                      if row["item"]["class"] == "potion")
        self.assertTrue(ground["reachable"], "Pickup must use the server's ordinary reach affordance")
        before_take = int(observation(current)["tick"])
        carried = self.execute(player, {"type": "take", "item": ground["item"]["id"], "quantity": None})
        self.assertGreater(int(observation(carried)["tick"]), before_take)
        self.assertEqual(len(potions(carried)), 1)
        item = potions(carried)[0]
        self.assertEqual(item["quantity"], "1")
        self.assertFalse(item["identified"])
        affordance = next(row for row in observation(carried)["interactions"]["inventory"]
                          if row["item"] == item["id"])
        self.assertTrue(affordance["drinkable"], "Physical drinkability does not require identity knowledge")
        self.assertNotIn(POTION_NAME, json.dumps(carried))
        self.assertEqual(losses(carried)["attributes"]["strength"], deficit)
        saved_before = checkpoint(self, player)
        self.assertEqual(saved_before["items"]["1000"]["location"], {"Carried": 1})
        self.assertEqual(saved_before["items"]["1000"]["quantity"], 1)
        self.assertNotIn(POTION_IDENTITY, saved_before["actors"]["1"]["knowledge"])

        # The unchanged item timing is one actual 100-tick Warrior turn. Keep
        # this dose strictly before passive recovery, so injury equality is a
        # causal restoration assertion rather than a claim that Health is fixed.
        before = self.command(player, {"type": "advancement", "command": "overview"})
        growth = before["advancement_page"]["entries"][0]["value"]["growth"]
        self.assertLess(u64(growth["held_xp"]), u64(growth["next_threshold"]),
                        "Restoration may legitimately retry funded blocked growth")
        stats = combat(before)["own_stats"]
        self.assertTrue(all(row["balance"] == row["maximum"] for row in stats["resources"]),
                        "Full pools separate potion effects from ordinary passive recovery")
        recovery = stats["health_recovery"]
        self.assertLess(int(recovery["elapsed_ticks"]) + 100, int(recovery["period_ticks"]))
        start = len(player.transcript)
        restored = self.execute(player, {"type": "drink", "item": item["id"]})
        elapsed = int(observation(restored)["tick"]) - int(observation(before)["tick"])
        self.assertEqual(elapsed, 100)
        self.assertLess(int(recovery["elapsed_ticks"]) + elapsed, int(recovery["period_ticks"]))
        self.assertIn({"type": "drink", "item": item["id"]},
                      observation(restored)["interactions"]["completed"])
        self.assertEqual(losses(restored), losses(initial))
        attributes = dict(combat(before)["own_stats"]["attributes"])
        attributes["strength"] += deficit
        self.assertEqual(combat(restored)["own_stats"]["attributes"], attributes)
        self.assertEqual({row["resource"]["id"]: row["balance"]
                          for row in combat(restored)["own_stats"]["resources"]},
                         {row["resource"]["id"]: row["balance"]
                          for row in combat(before)["own_stats"]["resources"]},
                         "Restoration does not refill resource balances")
        self.assertEqual(u64(combat(restored)["max_hp"]), u64(combat(before)["max_hp"]) + deficit)
        self.assertEqual(injury(restored), injury(before))
        self.assertGreater(injury(restored), 0)
        self.assertFalse(combat(restored)["dead"])
        self.assertEqual(potions(restored), [])
        self.assertFalse(any(row["item"]["class"] == "potion"
                             for row in observation(restored)["ground_items"]))
        saved_after = checkpoint(self, player)
        self.assertNotIn("1000", saved_after["items"], "The sole ordinary unit was consumed")
        self.assertEqual(actor_creature(saved_after)["build"], actor_creature(saved_before)["build"])
        self.assertEqual(actor_creature(saved_after)["earned_progress"],
                         actor_creature(saved_before)["earned_progress"], "Keep legitimate pre-dose XP/growth")
        self.assertEqual(actor_creature(saved_after)["injury"], actor_creature(saved_before)["injury"])
        self.assertEqual(saved_after["draws"], saved_before["draws"], "Fixed restoration draws no dice")
        self.assertIn(POTION_IDENTITY, saved_after["actors"]["1"]["knowledge"],
                      "Observable positive restoration identifies even the consumed final unit")
        self.assertNotIn(POTION_IDENTITY, saved_after["actors"]["3"]["knowledge"],
                         "Another actor does not inherit the Warrior's observed-use knowledge")
        cues = [f"You recognize the {POTION_NAME}.", "You feel your strength return."]
        live = [line for line in live_user_message_lines(player, start) if line in cues]
        self.assertEqual(live, cues, "The final ordinary potion announces both new facts once")
        expected_history = [f"You begin to drink the {item['name']}.", *cues]
        self.assertEqual(self.restoration_history(player), [expected_history])
        self.stop_case(server, player)

        shutil.rmtree(package)
        self.assertFalse(package.exists())
        server = self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        self.sample["phase"] = "replay"
        player, reopened = self.client(actor=1)
        self.assertDisclosedStateEqual(reopened["state"], restored["state"])
        self.assertEqual(checkpoint(self, player), saved_after)
        self.assertEqual(self.restoration_history(player), [expected_history])
        reopened_rows = self.history_rows(player)
        # Include a refused poison payload in the same live fight. Count the
        # primary sensations independently of the victim's actual Strength loss.
        self.assertEqual(bite_lines, expected_bite_cues,
                         "every delivered visible bite needs one sensory cue; only actual loss adds weakness")
        self.assertEqual(historical_cues(seen_rows), expected_bite_cues)
        self.assertEqual(historical_cues(reopened_rows), expected_bite_cues)
        # Only already disclosed neighboring cells choose this local round trip;
        # generated floor revisit/activation behavior has independent owners.
        for direction, x in (("west", -1), ("east", 1)):
            current = self.request(player, {"type": "snapshot"})
            self.assertTrue(any(cell["position"] == {"x": x, "y": 0, "z": 0} and not cell["wall"]
                                for cell in observation(current)["visible_cells"]))
            current = self.execute(player, {"type": "move", "direction": direction})
        for _ in range(2):
            self.assertIsNone(self.command(player, {"type": "inspect"})["error"])
        self.assertEqual(potions(current), [])
        self.assertFalse(any(row["item"]["class"] == "potion"
                             for row in observation(current)["ground_items"]))
        revisited = checkpoint(self, player)
        self.assertNotIn("1000", revisited["items"])
        self.assertIn(POTION_IDENTITY, revisited["actors"]["1"]["knowledge"])
        self.stop_case(server, player)
        self.sample["phase"] = "passed"


if __name__ == "__main__":
    unittest.main()
