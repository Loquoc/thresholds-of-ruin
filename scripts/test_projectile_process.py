"""Real source pickers, exact previews and projectile payment/recovery.

Default test_*_process discovery registers all methods. The graphical class
places the native keyboard witness in CI's exclusive native lane; only the Text
methods is explicitly non-graphical. No production test API or save mutation.
"""
import copy
import json
import shutil
import sqlite3
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import unittest
from unittest.mock import Mock, patch

from headless_frames import completed_state
from process_harness import (ProcessTestCase, SPECTATOR_TOKEN, hit_die_counts, non_graphical,
                             resource, settle_rogue_action)
from projectile_package import projectile_package
from rogue_roster_package import unrelated_fallback
from status_condition_package import checkpoint
from stream_relay import StreamRelay


def view(frame):
    return frame["state"]["observation"]


def item(frame, name):
    return next(row for row in view(frame)["inventory"] if row["name"] == name)


def physical_missile_sample(messages, name):
    """Select an untouched wire Outcome and require its exact cosmetic payload."""
    if name not in ('dagger', 'arrow'):
        raise ValueError('This production witness owns only dagger and arrow')
    expected = {'form': 'missile', 'visual': 'neutral', 'style': None,
                'object': {'name': name, 'asset': 'item.weapon.' + name,
                           'kind': {'kind': 'item', 'class': 'weapon'}}}
    samples = []
    for message in messages:
        body = message.get('update', {}).get('body', {})
        if message.get('type') != 'update' or body.get('type') != 'outcome':
            continue
        for fact in body['facts']['facts']:
            event = fact.get('event', {})
            if fact['kind'] == 'combat' and event.get('type') == 'effect' and event.get('delivery') == 'projectile':
                if event.get('presentation') != expected or event.get('cue') != 'physical':
                    raise AssertionError('Physical flight must carry the exact public object, not a generic dart or launcher')
                samples.append(message)
    if not samples:
        raise AssertionError('No actual physical projectile Outcome captured')
    return copy.deepcopy(samples[-1])


def preview_lines(preview):
    rows = ["Fresh action: start cost is paid when preparation starts; resolution cost is reserved."]
    if preview["cost"] is None:
        rows.append("No resource charge.")
    else:
        for resource_name in ("stamina", "focus", "mana"):
            cost = preview["cost"][resource_name]
            if cost is not None:
                rows.append(f"Cost {cost['resource']['name']}: start {cost['start']}, resolution {cost['resolution']}")
    rows.append(f"Time to next strike: {preview['preparation']} ticks; recovery: {preview['recovery']} ticks.")
    return rows


class ProjectileProcesses(ProcessTestCase):
    graphical = True

    def setup_encounter(self, **options):
        self.package = projectile_package(self, **options)
        self.game = self.server("--checkpoint-interval", 1, scenario=self.package, seed=42)
        self.probe, initial = self.client(observe=True)
        self.target, target = self.client(actor=3)
        self.assertFalse(initial["state"]["wizard_game"])
        self.target_health = int(view(target)["combat"]["hp"])
        return initial

    def snapshot(self):
        return self.request(self.probe, {"type": "snapshot"})

    def settle(self):
        # The external target takes ordinary waits to advance the player's
        # finite preparation/recovery. Never mistake admission for completion.
        # 16 * 100 ticks covers this fixture's acquisition and equipment work.
        for _ in range(16):
            current = self.snapshot()
            if view(current)["ready"] and not current["intentions"]:
                return current
            peer = self.request(self.target, {"type": "snapshot"})
            if not view(peer)["ready"]:
                # These connections do not share an atomic snapshot. The player
                # can finish between the first snapshot and the target's reply.
                current = self.snapshot()
                if view(current)["ready"] and not current["intentions"]:
                    return current
            self.assertTrue(view(peer)["ready"], "Fixture target cannot advance pending player work")
            self.assertIsNone(self.act(self.target, {"type": "wait"})["error"])
        self.fail("Projectile fixture did not settle within 1600 ticks of ordinary target waits")

    def capture_client(self, native=False, adventure=False):
        self.replies = []
        relay = StreamRelay(self.address, on_server_message=self.replies.append)
        self.addCleanup(relay.close)
        upstream = self.address
        self.address = relay.address
        try:
            if native:
                # --automation consumes stdin instead of native keyboard input.
                window = self.launch("tor-client-ascii", [
                    "--connect", self.address, "--report-frames"])
                frame = self.ascii_frame(window, lambda f: f["state"] is not None and not f["busy"])
                self.assertTrue(frame["window_open"])
                return window, frame
            return self.adventure() if adventure else self.text_client()
        finally:
            self.address = upstream

    def reply(self, kind, since):
        replies = [row for row in self.replies[since:] if row["type"] == kind]
        self.assertEqual(len(replies), 1, (kind, replies))
        return replies[0]

    def admitted_actions(self, *, actor=None):
        # Read-only chronological evidence after a save barrier, never setup.
        from checkpoint_payload import read_records
        self.flush_save()
        with sqlite3.connect(self.save) as db:
            records = [record["entry"] for record in read_records(db)]
        return [entry["content"] for entry in records
                if entry["content"]["type"] == "intention_admitted"
                and (actor is None or int(entry["actor"]) == actor)]

    def admissions(self, ability):
        return [row for row in self.admitted_actions() if row["action"].get("id") == ability]

    def equipment_admissions(self):
        return [row["action"] for row in self.admitted_actions()
                if row["action"]["type"] in ("equip", "unequip")]

    def assert_preview(self, text, reply, ability, delivery):
        preview = reply["preview"]
        self.assertEqual(preview["ability"], ability)
        self.assertEqual(preview["phase"], "fresh")
        self.assertEqual(preview["supplies"], {"kind": "carried"})
        self.assertEqual(preview["invocation"]["aim"]["direction"], "east")
        self.assertEqual(preview["invocation"]["aim"]["delivery"], delivery)
        for line in preview_lines(preview):
            self.assertIn(line, text)
        return preview

    def learn_knife(self, text):
        self.assertEqual(hit_die_counts(view(self.snapshot())["combat"]["own_stats"]["hit_dice"]),
                         {("racial", "racial"): 1, ("class", "warrior"): 1})
        self.assertIn("Starting skills", text.command("advancement"))
        preview = text.command("advancement purchase 2 advancement expertise rogue.knife")
        self.assertIn("expertise rogue.knife", preview)
        self.assertIn("Confirm", preview)
        self.assertNotIn("Server error", text.command("advancement confirm"))
        state = self.settle()
        self.assertIn({"expertise": {"id": "rogue.knife", "name": "Knife"},
                       "status": "active", "source_count": 1},
                      view(state)["combat"]["own_stats"]["expertises"])
        return state

    def text_throw_preview(self, text):
        start = len(self.replies)
        self.assertIn("dagger", text.command("throw"))
        source_reply = self.reply("projectile_choices", start)
        page = source_reply["page"]
        self.assertEqual(page["query"]["phase"], {"kind": "sources"})
        self.assertEqual(len(page["choices"]), 1)
        choice = page["choices"][0]
        self.assertEqual(choice["kind"], "throw")
        self.assertEqual(choice["source"]["socket"], 10)
        self.assertIn("Which direction?", text.command("1"))
        start = len(self.replies)
        output = text.command("east")
        preview = self.assert_preview(output, self.reply("ability_weapon_preview", start),
                                      "rogue.throw", choice)
        self.assertIn("Use this exact weapon action? (yes/no)", output)
        self.assertGreater(sum(cost["start"] + cost["resolution"]
                               for cost in preview["cost"].values() if cost), 0)
        return preview

    @non_graphical
    def test_selected_projectile_range_matches_horizontal_and_vertical_cell_aims(self):
        self.setup_encounter(short_ranges=True)
        owner, _ = self.client()
        spectator, _ = self.client(token=SPECTATOR_TOKEN, observe=True)
        for command in ("overview", "purchase 2 advancement expertise rogue.knife", "confirm"):
            self.assertIsNone(self.command(owner, {"type": "advancement", "command": command})["error"])
        current = self.settle()

        def check(ability, source, delivery, band, expected):
            spectator_view = view(self.request(spectator, {"type": "snapshot"}))
            self.assertNotIn("known_item_uses", spectator_view)
            facts = next(row for row in view(current)["known_item_uses"] if row["item"] == source)
            self.assertEqual(facts[band], {"short_cells": expected - 1, "long_cells": expected})
            visible = {tuple(cell["position"][axis] for axis in "xyz") for cell in view(current)["visible_cells"]}

            def shoot(offset):
                self.assertIn(tuple(offset), visible)
                invocation = {"aim": {"kind": "cell_projectile", "offset": offset, "delivery": delivery},
                              "weapon": {"kind": "default"}}
                return self.act(owner, {"type": "use_ability", "id": ability, "invocation": invocation})

            for too_far in ([expected + 1, 0, 1], [1, 0, expected + 1]):
                result = shoot(too_far)
                self.assertIsNotNone(result["error"], result)
                self.assertDisclosedStateEqual(self.snapshot()["state"], current["state"])
            self.assertIsNone(shoot([1, 0, expected])["error"])
            return self.settle()

        dagger = item(current, "dagger")["id"]
        thrown = {"kind": "throw", "source": {"kind": "equipped", "item": dagger, "socket": 10}}
        current = check("rogue.throw", dagger, thrown, "throw_range", 2)
        self.assertFalse(any(row["id"] == dagger for row in view(current)["inventory"]))
        bow = item(current, "shortbow")["id"]
        self.assertIsNone(self.act(owner, {"type": "equip", "item": bow, "slot": 0})["error"])
        current = self.settle()
        arrows = item(current, "arrow")
        launch = {"kind": "launch", "launcher": {"item": bow, "socket": 0}, "ammunition": arrows["id"]}
        current = check("rogue.launch", bow, launch, "launch_range", 3)
        self.assertEqual(int(item(current, "arrow")["quantity"]), int(arrows["quantity"]) - 1)

    @non_graphical
    def test_projectile_diagnostics_capture_only_actual_collision_checks(self):
        def query(wizard, operation):
            mark = len(wizard.transcript)
            self.wizard_command(wizard, operation)
            messages = (json.loads(line).get("message") for line in wizard.transcript[mark:]
                        if line.startswith("{"))
            report, = [msg["report"] for msg in messages if msg and msg["type"] == "combat_diagnostics"]
            return report

        def play_shot(shot, package, enabled):
            self.save = self.directory / f"{shot}-{enabled}.db"
            server = self.server("--checkpoint-interval", 1, scenario=package, wizard=True, seed=42)
            wizard = self.wizard()
            self.probe, initial = self.client()
            self.target, initial_target = self.client(actor=3)
            baseline = query(wizard, "combat capture on" if enabled else "combat inspect")
            self.assertEqual(baseline["enabled"], enabled)
            self.assertEqual(baseline["records"], [])
            dagger = item(initial, "dagger")["id"]
            self.assertIsNone(self.act(self.probe, {"type": "unequip", "item": dagger})["error"])
            ready = self.settle()
            bow = item(ready, "shortbow")["id"]
            self.assertIsNone(self.act(self.probe, {"type": "equip", "item": bow, "slot": 0})["error"])
            armed = self.settle()
            arrow = item(armed, "arrow")
            self.assertIsNone(self.request(self.probe, {"type": "release_control"})["error"])
            text, _ = self.text_client()
            self.assertIn("shortbow", text.command("launch"))
            self.assertIn("compatible ammunition", text.command("1"))
            self.assertIn("Which direction?", text.command("1"))
            self.assertIn("recovery:", text.command("north" if shot == "empty" else "east"))
            launched = text.command("yes")
            self.assertNotIn("Server error", launched)
            final = self.settle()
            messages = launched + "\n" + text.command("sync")
            # Snapshot actor and item handles are intentionally unique per
            # saved branch. Compare the rendered action cues, not handles.
            narration = [line for line in messages.splitlines()
                         if line.startswith(("You ", "An arrow ", "A missile "))
                         and not line.startswith("You see ")]
            self.assertTrue(narration, messages)
            resolved = [line for line in narration if line.startswith("You used Launch")]
            expected = {
                "hit": ["You used Launch on the emu."],
                "failed_check": ["You used Launch on the kestrel, but missed."],
                "empty": [],
            }
            self.assertEqual(resolved, expected[shot])
            peer = self.request(self.target, {"type": "snapshot"})
            self.assertEqual(int(item(final, "arrow")["quantity"]), int(arrow["quantity"]) - 1)
            self.assertGreater(int(view(final)["tick"]), int(view(armed)["tick"]))
            damage = int(view(initial_target)["combat"]["hp"]) - int(view(peer)["combat"]["hp"])
            self.assertEqual(damage > 0, shot == "hit")
            report = query(wizard, "combat inspect")
            self.assertNotIn('"type":"combat_diagnostics"', "".join(self.probe.transcript).replace(" ", ""))
            saved = checkpoint(self, self.probe)
            text.stop(); self.probe.stop(); self.target.stop(); wizard.stop(); server.stop()
            return saved, narration, damage, report

        for shot in ("hit", "failed_check", "empty"):
            with self.subTest(shot=shot):
                package = projectile_package(self, miss_kestrel=shot == "failed_check")
                stable = package.with_name("diagnostic-" + shot)
                package.rename(stable)
                baseline, baseline_text, damage_base, disabled = play_shot(shot, stable, False)
                final, narration, damage, enabled = play_shot(shot, stable, True)
                self.assertEqual(damage_base, damage)
                # Fresh games correctly issue unrelated branch/token IDs. Compare
                # the authoritative actor/item/RNG ledger and rendered player text.
                self.assertEqual(final, baseline)
                self.assertEqual(narration, baseline_text)
                self.assertEqual(disabled["records"], [])
                if shot == "empty":
                    self.assertEqual(enabled["records"], [], "No body means no attack check")
                    continue
                self.assertEqual(len(enabled["records"]), 1, "Capture one check for the body that intercepted the arrow")
                record, = enabled["records"]
                self.assertEqual((record["actor"], record["target"], record["ability"]["id"]),
                                 ("1", "3", "rogue.launch"))
                self.assertEqual(record["outcome"]["result"], "applied" if shot == "hit" else "miss")
                check, = [step for step in record["trace"]["steps"] if step["id"] == "check"]
                success, = [field["value"] for field in check["fields"] if field["id"] == "success"]
                self.assertEqual(success["value"], shot == "hit")
                self.assertEqual(int(record["target_before"]["health"]) - int(record["target_after"]["health"]), damage)

    @non_graphical
    def test_unseen_rogue_archer_prompts_investigation_only_for_a_visible_flyby(self):
        from checkpoint_payload import read_records

        for lit in (True, False):
            with self.subTest(lit=lit):
                self.save = self.directory / f"flyby-{lit}.db"
                package = projectile_package(self, flyby_lit=lit)
                server = self.server("--checkpoint-interval", 0, scenario=package, seed=42)
                player, initial = self.client()
                witness, watched = self.client(token=SPECTATOR_TOKEN, observe=True, actor=3)
                self.assertFalse(initial["state"]["wizard_game"])
                self.assertFalse(watched["has_control"])
                self.assertFalse(view(watched)["visible_actors"], "the pillar conceals the shooter")
                pos = view(watched)["position"]
                # The eastbound shot crosses the row two north and one below
                # the elevated kestrel. Neither the terrain nor shot differs.
                path = {(pos["x"] + x, pos["y"] - 2, pos["z"] - 1)
                        for x in range(-3, 4)}
                known = {(c["position"]["x"], c["position"]["y"], c["position"]["z"])
                         for c in view(watched)["visible_cells"] if c["lit"] and not c["wall"]}
                disclosed = path & known
                self.assertEqual(any((x + 1, y, z) in disclosed for x, y, z in disclosed), lit)

                bow, arrows = item(initial, "shortbow"), item(initial, "arrow")
                launch = {"kind": "launch", "launcher": {"item": bow["id"], "socket": 0},
                          "ammunition": arrows["id"]}
                invocation = {"aim": {"kind": "directional_projectile", "direction": "east",
                                      "delivery": launch}, "weapon": {"kind": "default"}}
                shot = self.act(player, {"type": "use_ability", "id": "rogue.launch",
                                         "invocation": invocation})
                current = settle_rogue_action(self, player, shot)
                self.assertEqual(int(item(current, "arrow")["quantity"]), int(arrows["quantity"]) - 1)
                released = int(view(current)["tick"])
                for _ in range(3):
                    settle_rogue_action(self, player, self.act(player, {"type": "wait"}))
                self.flush_save()
                before = self.request(witness, {"type": "snapshot"})
                with closing(sqlite3.connect(self.save)) as db:
                    entries = [record["entry"] for record in read_records(db)]
                # An AI turn is one record that names itself as its admission.
                after_shot = [e["content"]["action"] for e in entries
                              if int(e["actor"] or 0) == 3 and e["tick"] >= released
                              and e["content"]["type"] == "intention_started"
                              and e["content"]["admission"] == e["id"]]
                witness.stop()
                player.stop()
                server.stop()
                shutil.rmtree(package)
                server = self.server("--checkpoint-interval", 0,
                                     scenario=unrelated_fallback(self), seed=None)
                witness, restored = self.client(token=SPECTATOR_TOKEN, observe=True, actor=3)
                self.assertDisclosedStateEqual(restored["state"], before["state"])
                witness.stop()
                server.stop()
                shutil.rmtree(self.directory / "unrelated-fallback")
                self.assertTrue(after_shot, "check the executed decision, not merely receipt")
                self.assertEqual(after_shot[0]["type"], "move" if lit else "wait")

    @non_graphical
    def test_headless_projectile_payment_recovery_and_source_free_restart(self):
        initial = self.setup_encounter()
        self.replies = []
        relay = StreamRelay(self.address, on_server_message=self.replies.append)
        self.addCleanup(relay.close)
        upstream, self.address = self.address, relay.address
        try:
            owner, _ = self.client()
        finally:
            self.address = upstream

        def query(command, reply_kind):
            current = self.request(owner, {"type": "snapshot"})
            start = len(self.replies)
            result = self.request(owner, {"type": "command", "context": current["input_context"],
                "branch": current["branch"], "command": {
                    **command, "expected_revision": current["state"]["revision"]}})
            self.assertIsNone(result["error"])
            return self.reply(reply_kind, start)

        def choices(ability, phase):
            return query({"type": "projectile_choices", "query": {
                "ability": ability, "phase": phase, "offset": 0}}, "projectile_choices")["page"]["choices"]

        def fire(ability, delivery, name):
            invocation = {"aim": {"kind": "directional_projectile", "direction": "east", "delivery": delivery},
                          "weapon": {"kind": "default"}}
            before = self.snapshot()
            terms = query({"type": "preview_ability_weapon", "ability": ability,
                           "invocation": invocation, "supplies": {"kind": "carried"}},
                          "ability_weapon_preview")["preview"]
            self.assertEqual(terms["invocation"], invocation)
            self.assertEqual(terms["phase"], "fresh")
            self.assertDisclosedStateEqual(self.snapshot()["state"], before["state"])
            start = len(self.replies)
            admitted = self.act(owner, {"type": "use_ability", "id": ability,
                                       "invocation": invocation, "supplies": {"kind": "carried"}})
            self.assertIsNone(admitted["error"])
            started = self.snapshot()
            focus = terms["cost"]["focus"] if terms["cost"] else None
            if focus:
                self.assertEqual(resource(started, "focus")["balance"],
                                 resource(before, "focus")["balance"] - focus["start"])
                self.assertEqual(resource(started, "focus")["reserved"], focus["resolution"])
            after = self.settle()
            self.assertGreater(int(view(after)["tick"]), int(view(before)["tick"]))
            self.request(owner, {"type": "snapshot"})
            sample = physical_missile_sample(self.replies[start:], name)
            self.assertEqual(len(self.admissions(ability)), 1)
            if ability == "rogue.throw":
                self.assertIsNotNone(focus)
                self.assertGreater(focus["start"] + focus["resolution"], 0)
                self.assertLess(int(view(after)["tick"]), 300)
                self.assertEqual(resource(after, "focus")["balance"],
                                 resource(before, "focus")["balance"] - focus["start"] - focus["resolution"])
                self.assertEqual(resource(after, "focus")["reserved"], 0)
            return after, sample

        untrained_dagger = item(initial, "dagger")["id"]
        self.assertEqual(choices("rogue.throw", {"kind": "sources"}), [{
            "kind": "throw", "source": {"kind": "equipped", "item": untrained_dagger, "socket": 10}
        }])
        for command in ("overview", "purchase 2 advancement expertise rogue.knife", "confirm"):
            self.assertIsNone(self.command(owner, {"type": "advancement", "command": command})["error"])
        learned = self.settle()
        dagger = item(learned, "dagger")["id"]
        source, = choices("rogue.throw", {"kind": "sources"})
        self.assertEqual(source, {"kind": "throw", "source": {"kind": "equipped", "item": dagger, "socket": 10}})
        thrown, dagger_sample = fire("rogue.throw", source, "dagger")
        self.assertFalse(any(row["id"] == dagger for row in view(thrown)["inventory"]))
        self.assertEqual(next(row for row in view(thrown)["ground_items"]
                              if row["item"]["id"] == dagger)["item"]["quantity"], "1")
        self.assertLess(int(view(self.request(self.target, {"type": "snapshot"}))["combat"]["hp"]), self.target_health)
        bow = item(thrown, "shortbow")["id"]
        self.assertIsNone(self.act(owner, {"type": "equip", "item": bow, "slot": 0})["error"])
        equipped = self.settle()
        arrow = item(equipped, "arrow")["id"]
        launcher_choice, = choices("rogue.launch", {"kind": "sources"})
        launcher = launcher_choice["launcher"]
        self.assertEqual(launcher["item"], bow)
        self.assertEqual(choices("rogue.launch", {"kind": "ammunition", "launcher": launcher}),
                         [{"kind": "ammunition", "item": arrow}])
        launched, arrow_sample = fire("rogue.launch", {
            "kind": "launch", "launcher": launcher, "ammunition": arrow}, "arrow")
        self.assertEqual(item(launched, "arrow")["quantity"], "5")
        self.assertEqual(item(launched, "shortbow")["id"], bow)
        self.assertFalse(any(row["item"]["name"] == "arrow" for row in view(launched)["ground_items"]))
        self.assertIsNone(self.command(self.target, {"type": "act", "action": {"type": "move", "direction": "north"}})["error"])
        for action in ({"type": "wait"}, {"type": "move", "direction": "east"},
                       {"type": "take", "item": dagger, "quantity": None}):
            self.assertIsNone(self.act(owner, action)["error"])
            final = self.settle()
        self.assertEqual(item(final, "dagger")["quantity"], "1")
        self.flush_save()
        owner.stop(); self.probe.stop(); self.target.stop(); self.game.stop()
        shutil.rmtree(self.package)
        self.server(scenario=unrelated_fallback(self), seed=None)
        _, restored = self.client()
        self.assertDisclosedStateEqual(restored["state"], final["state"])
        self.assertEqual(restored["history"], final["history"])
        self.assertEqual(restored["intentions"], [])
        self.physical_projectile_samples = {"dagger": dagger_sample, "arrow": arrow_sample}

    @non_graphical
    def test_text_expertise_throw_launch_payment_recovery_and_source_free_restart(self):
        initial = self.setup_encounter()
        text, _ = self.capture_client()
        self.text_throw_preview(text)
        text.command("no")
        self.assertDisclosedStateEqual(self.snapshot()["state"], initial["state"])
        learned = self.learn_knife(text)
        dagger = item(learned, "dagger")["id"]
        self.text_throw_preview(text)
        self.assertDisclosedStateEqual(self.snapshot()["state"], learned["state"])
        text.command("no")
        self.assertDisclosedStateEqual(self.snapshot()["state"], learned["state"])
        self.assertEqual(self.admissions("rogue.throw"), [])
        terms = self.text_throw_preview(text)
        before_focus = resource(learned, "focus")["balance"]
        throw_start = len(self.replies)
        self.assertNotIn("Server error", text.command("yes"))
        started = self.snapshot()
        focus = terms["cost"]["focus"]
        self.assertEqual(resource(started, "focus")["balance"], before_focus - focus["start"])
        self.assertEqual(resource(started, "focus")["reserved"], focus["resolution"])
        thrown = self.settle()
        self.assertNotIn("Server error", text.command("sync"))
        dagger_sample = physical_missile_sample(self.replies[throw_start:], 'dagger')
        # Both start and settlement occur before the production 300-tick Focus
        # recovery period, from the initial full pool (the purchase costs 0 ticks).
        self.assertLess(int(view(thrown)["tick"]), 300)
        self.assertEqual(resource(thrown, "focus")["reserved"], 0)
        self.assertEqual(resource(thrown, "focus")["balance"],
                         before_focus - focus["start"] - focus["resolution"])
        self.assertEqual(len(self.admissions("rogue.throw")), 1)
        self.assertFalse(any(row["id"] == dagger for row in view(thrown)["inventory"]))
        landed = next(row for row in view(thrown)["ground_items"] if row["item"]["id"] == dagger)
        self.assertEqual(landed["item"]["quantity"], "1")
        self.assertLess(int(view(self.request(self.target, {"type": "snapshot"}))["combat"]["hp"]), self.target_health)
        self.assertNotIn("Server error", text.command("equip shortbow"))
        equipped = self.settle()
        # Peer waits settle equipment on the server, not on this Text stream.
        # Establish its completed picture before opening a NEW source menu;
        # never retry or rebind an already issued projectile selection.
        start = len(self.replies)
        self.assertNotIn("Server error", text.command("sync"))
        synchronized = self.reply("snapshot", start)["snapshot"]
        self.assertDisclosedStateEqual(completed_state(synchronized["state"]), equipped["state"])
        bow = item(equipped, "shortbow")["id"]
        arrow = item(equipped, "arrow")["id"]
        start = len(self.replies)
        self.assertIn("shortbow", text.command("launch"))
        launchers = self.reply("projectile_choices", start)["page"]
        self.assertEqual(len(launchers["choices"]), 1)
        launcher = launchers["choices"][0]["launcher"]
        self.assertEqual(launcher["item"], bow)
        start = len(self.replies)
        ammunition_text = text.command("1")
        ammunition = self.reply("projectile_choices", start)["page"]
        self.assertEqual(ammunition["query"]["phase"], {"kind": "ammunition", "launcher": launcher})
        self.assertEqual(ammunition["choices"], [{"kind": "ammunition", "item": arrow}])
        self.assertIn("compatible ammunition", ammunition_text)
        self.assertIn("arrow", ammunition_text)
        self.assertIn("Which direction?", text.command("1"))
        start = len(self.replies)
        self.assert_preview(text.command("east"), self.reply("ability_weapon_preview", start),
                            "rogue.launch", {"kind": "launch", "launcher": launcher, "ammunition": arrow})
        self.assertDisclosedStateEqual(self.snapshot()["state"], equipped["state"])
        launch_start = len(self.replies)
        self.assertNotIn("Server error", text.command("yes"))
        launched = self.settle()
        self.assertNotIn("Server error", text.command("sync"))
        arrow_sample = physical_missile_sample(self.replies[launch_start:], 'arrow')
        final = launched
        self.assertEqual(item(final, "arrow")["quantity"], "5")
        self.assertEqual(item(final, "shortbow")["id"], bow)
        self.assertFalse(any(row["item"]["name"] == "arrow" for row in view(final)["ground_items"]))
        self.assertEqual(len(self.admissions("rogue.launch")), 1)
        self.assertEqual(len(self.admissions("rogue.throw")), 1)
        # Vacate the hit cell through ordinary play, then recover the same
        # durable unit. The target is adjacent; a pickup requires its exact cell.
        moved = self.command(self.target, {"type": "act", "action": {"type": "move", "direction": "north"}})
        self.assertIsNone(moved["error"])
        self.assertNotIn("Server error", text.command("wait"))
        self.settle()
        self.assertNotIn("Server error", text.command("east"))
        at_landing = self.settle()
        self.assertTrue(next(row for row in view(at_landing)["ground_items"]
                             if row["item"]["id"] == dagger)["reachable"])
        self.assertIn("You pick up ", text.command(f"take #{dagger}"))
        final = self.settle()
        self.assertEqual(item(final, "dagger")["quantity"], "1")
        self.flush_save()
        text.stop(); self.probe.stop(); self.target.stop(); self.game.stop()
        shutil.rmtree(self.package)
        self.server(scenario=unrelated_fallback(self), seed=None)
        resumed, restored = self.client()
        self.assertDisclosedStateEqual(restored["state"], final["state"])
        self.assertEqual(restored["history"], final["history"])
        self.assertEqual(restored["intentions"], [])
        self.physical_projectile_samples = {'dagger': dagger_sample, 'arrow': arrow_sample}

    @non_graphical
    def test_adventure_projectile_menu_and_exact_preview_gate(self):
        self.setup_encounter()
        setup, _ = self.text_client()
        self.learn_knife(setup)
        setup.stop()
        text, _ = self.capture_client(adventure=True)
        before = self.snapshot()

        def choose():
            start = len(self.replies)
            self.assertIn("dagger", self.say(text, "throw"))
            source = self.reply("projectile_choices", start)["page"]["choices"][0]
            self.assertIn("Which direction?", self.say(text, "1"))
            start = len(self.replies)
            output = self.say(text, "east")
            self.assert_preview(output, self.reply("ability_weapon_preview", start), "rogue.throw", source)

        choose()
        self.say(text, "no")
        self.assertDisclosedStateEqual(self.snapshot()["state"], before["state"])
        self.assertEqual(self.admissions("rogue.throw"), [])
        choose()
        self.say(text, "yes")
        final = self.settle()
        self.assertEqual(len(self.admissions("rogue.throw")), 1)
        self.assertFalse(any(row["name"] == "dagger" for row in view(final)["inventory"]))
        self.assertEqual(sum(int(row["item"]["quantity"]) for row in view(final)["ground_items"]
                             if row["item"]["name"] == "dagger"), 1)

    def test_ascii_cell_aim_shows_range_and_submits_one_off_axis_shot(self):
        self.setup_encounter(short_ranges=True)
        owner, initial = self.client()
        bow = item(initial, "shortbow")["id"]
        dagger = item(initial, "dagger")["id"]
        self.assertIsNone(self.act(owner, {"type": "unequip", "item": dagger})["error"])
        self.settle()
        self.assertIsNone(self.act(owner, {"type": "equip", "item": bow, "slot": 0})["error"])
        self.settle()
        owner.stop()
        window, before = self.window()
        self.assertEqual(next(row["launch_range"] for row in view(before)["known_item_uses"]
                              if row["item"] == bow), {"short_cells": 2, "long_cells": 3})

        def press(key):
            return self.key(window, key)

        def cursor(frame, x, y, band):
            self.assertEqual(frame["projectile_cursor"], [{"x": x, "y": y, "z": 0}, band])

        aiming = press("fire")
        if not aiming["projectile_prompt"]:
            aiming = self.ascii_frame(window, lambda f: not f["busy"] and f["projectile_prompt"])
        self.assertEqual(aiming["quiver_notice"], "You quiver the uncursed +0 arrow.")
        cursor(press("tab"), 0, 0, "origin")
        cursor(press("north_east"), 1, -1, "short")
        cursor(press("right"), 2, -1, "short")   # Last short-range square.
        cursor(press("right"), 3, -1, "long")    # First long-range square.
        cursor(press("right"), 4, -1, "outside") # First out-of-range square.
        for confirm in ("enter", "period"):
            invalid = press(confirm)
            cursor(invalid, 4, -1, "outside")
            self.assertEqual(view(invalid), view(before))
        cancelled = press("escape")
        self.assertIsNone(cancelled["projectile_cursor"])
        self.assertEqual(view(cancelled), view(before))
        self.assertEqual(self.admissions("rogue.launch"), [])

        aim = press("fire")
        if not aim["projectile_prompt"]:
            aim = self.ascii_frame(window, lambda f: not f["busy"] and f["projectile_prompt"])
        self.assertIn("Tab aims at a square", aim["projectile_prompt"])
        press("tab")
        press("north_east")
        press("right")
        selected = press("right")
        cursor(selected, 3, -1, "long")
        self.assertIn(". or Enter fires", selected["projectile_prompt"])
        cursor(press("wait"), 3, -1, "long")
        off_axis = [3, -1, 0]
        self.assertFalse(any([actor["position"][axis] for axis in "xyz"] == off_axis
                             for actor in view(selected)["visible_actors"]))
        submitted = self.key(window, "period", wait_for_simulation=False)
        self.assertIsNone(submitted["weapon_preview"])
        self.assertIsNone(submitted["projectile_cursor"])
        final = self.settle()
        self.assertEqual(int(item(final, "arrow")["quantity"]), int(item(before, "arrow")["quantity"]) - 1)
        admitted, = self.admissions("rogue.launch")
        aim = admitted["action"]["invocation"]["aim"]
        self.assertEqual(aim["kind"], "cell_projectile")
        self.assertEqual(aim["offset"], off_axis)

    def prepare_elevated_kestrel(self):
        self.setup_encounter(elevated_kestrel=True)
        owner, _ = self.client()
        self.assertIsNone(self.command(self.target, {"type": "act", "action": {
            "type": "move", "direction": "up"}})["error"])
        self.assertIsNone(self.act(owner, {"type": "wait"})["error"])
        ready = self.settle()
        point = {"x": 2, "y": 0, "z": 1}
        self.assertTrue(any(row["name"] == "kestrel" and row["position"] == point
                            for row in view(ready)["visible_actors"]))
        return owner, ready

    @non_graphical
    def test_fixed_elevated_aim_uses_actual_collision_and_does_not_follow_the_target(self):
        for moved in (False, True):
            with self.subTest(moved=moved):
                label = "moving" if moved else "stationary"
                self.save = self.directory / f"{label}.db"
                owner, before = self.prepare_elevated_kestrel()
                bow = item(before, "shortbow")["id"]
                arrow = item(before, "arrow")["id"]
                focus = [2, 0, 1]
                if moved:
                    self.assertIsNone(self.command(self.target, {"type": "act", "action": {
                        "type": "move", "direction": "north"}})["error"])
                invocation = {"aim": {"kind": "cell_projectile", "offset": focus,
                                      "delivery": {"kind": "launch", "launcher": {"item": bow, "socket": 0},
                                                   "ammunition": arrow}},
                              "weapon": {"kind": "default"}}
                self.assertIsNone(self.act(owner, {"type": "use_ability", "id": "rogue.launch",
                                                   "invocation": invocation})["error"])
                final = self.settle()
                admitted, = self.admissions("rogue.launch")
                self.assertEqual(admitted["action"]["invocation"]["aim"]["offset"], focus)
                target = self.request(self.target, {"type": "snapshot"})
                hp = int(view(target)["combat"]["hp"])
                if moved:
                    kestrel = next(row for row in view(final)["visible_actors"] if row["name"] == "kestrel")
                    self.assertEqual(kestrel["position"], {"x": 2, "y": -1, "z": 1})
                    self.assertEqual(hp, self.target_health, "the shot must not follow the moving kestrel")
                else:
                    self.assertLess(hp, self.target_health, "the raised trajectory must hit the hovering kestrel")
                self.assertEqual(int(item(final, "arrow")["quantity"]),
                                 int(item(before, "arrow")["quantity"]) - 1)
                owner.stop(); self.probe.stop(); self.target.stop(); self.game.stop()
                shutil.rmtree(self.package)

    def recovery_fixture(self):
        package = projectile_package(self, short_ranges=True, recovery_piles=True)
        self.server(scenario=package, seed=42)

    @staticmethod
    def arrow_piles(frame):
        return {(row["position"]["x"], row["position"]["y"], row["position"]["z"]):
                int(row["item"]["quantity"]) for row in view(frame)["ground_items"]
                if row["item"]["name"] == "arrow"}

    @staticmethod
    def carried_arrows(frame):
        return sum(int(row["quantity"]) for row in view(frame)["inventory"]
                   if row["name"] == "arrow")

    def mixed_arrow_landing(self, before, after):
        self.assertEqual(self.carried_arrows(before), 6)
        self.assertEqual(self.carried_arrows(after), 5)
        old, new = self.arrow_piles(before), self.arrow_piles(after)
        self.assertEqual(set(old), set(new), "the fired arrow must share an existing pile")
        self.assertEqual(sorted(old.values()), [3] * 9)
        landing, = [position for position in new if new[position] == 4]
        self.assertEqual(new, {**old, landing: 4})
        return landing

    def relative_steps(self, frame, landing):
        pos = view(frame)["position"]
        x, y, z = (landing[i] - pos[axis] for i, axis in enumerate(("x", "y", "z")))
        self.assertEqual(z, 0, "the authored landing and player must share one floor")
        return ([("Right", "right", "east") if x > 0 else ("Left", "left", "west")] * abs(x)
                + [("Down", "down", "south") if y > 0 else ("Up", "up", "north")] * abs(y))

    def assert_mixed_arrow_recovery(self, initial, recovered, landing):
        self.assertEqual(self.carried_arrows(recovered), 6)
        current = view(recovered)["position"]
        shift = tuple(current[axis] - landing[i] for i, axis in enumerate(("x", "y", "z")))
        # Each observation is centered on the viewer; compare the physical
        # piles after re-expressing the original coordinates at the landing.
        expected = {tuple(a + b for a, b in zip(position, shift)): quantity
                    for position, quantity in self.arrow_piles(initial).items()}
        self.assertEqual(self.arrow_piles(recovered), expected)
        self.assertEqual(expected[tuple(current[axis] for axis in ("x", "y", "z"))], 3)

    @non_graphical
    def test_headless_auto_pickup_recovers_only_the_players_arrow_from_a_mixed_pile(self):
        self.recovery_fixture()
        player, initial = self.client()
        self.assertFalse(initial["state"]["wizard_game"])
        settings = self.request(player, {
            "type": "set_auto_pickup", "context": initial["input_context"],
            "branch": initial["branch"], "revision": "1",
            "policy": {"categories": [], "recover_own": True},
        })
        self.assertIsNone(settings["error"])
        self.assertEqual(view(settings)["tick"], view(initial)["tick"])
        launch = {"kind": "launch", "launcher": {"item": item(initial, "shortbow")["id"], "socket": 0},
                  "ammunition": item(initial, "arrow")["id"]}
        invocation = {"aim": {"kind": "cell_projectile", "offset": [3, 0, 0], "delivery": launch},
                      "weapon": {"kind": "default"}}
        shot = self.act(player, {"type": "use_ability", "id": "rogue.launch", "invocation": invocation})
        landed = settle_rogue_action(self, player, shot)
        landing = self.mixed_arrow_landing(initial, landed)
        steps = self.relative_steps(landed, landing)
        self.assertTrue(steps)
        for _, _, direction in steps:
            ready = settle_rogue_action(self, player, self.act(player, {"type": "move", "direction": direction}))

        def pickup_settled(frame):
            return (frame.get("state") is not None and frame["readiness"]["admission"]
                    and view(frame)["ready"] and self.carried_arrows(frame) == 6)

        if not pickup_settled(ready):
            ready = self.frame(player, pickup_settled)
        self.assert_mixed_arrow_recovery(initial, ready, landing)

    def test_native_auto_pickup_recovers_only_the_players_arrow_from_a_mixed_pile(self):
        self.recovery_fixture()
        window = self.launch("tor-client-ascii", [
            "--connect", self.address, "--report-frames", "--recover-own-projectiles",
        ])

        def ready(frame):
            return (frame["state"] is not None and not frame["busy"]
                    and frame["observation_current"] and frame["can_admit_intention"])

        def press(key, reported, *, action=False):
            return self.native_press(window, native, key, reported,
                                     wait_for_simulation=action, wait_for_ready=action,
                                     wait_for_admission=action)

        initial = self.ascii_frame(window, ready)
        native = self.native_keys(window)
        aimed = press("f", "fire")
        if not aimed["projectile_prompt"]:
            self.ascii_frame(window, lambda f: not f["busy"] and f["projectile_prompt"])
        press("Tab", "tab")
        for _ in range(3):
            selected = press("Right", "right")
        pos = view(initial)["position"]
        self.assertEqual(selected["projectile_cursor"][0], {**pos, "x": pos["x"] + 3})

        def shot_settled(frame):
            return (ready(frame) and not frame["effect_glyphs"]
                    and self.carried_arrows(frame) == 5
                    and 4 in self.arrow_piles(frame).values())

        landed = press("Return", "enter")
        if not shot_settled(landed):
            landed = self.ascii_frame(window, shot_settled)
        landing = self.mixed_arrow_landing(initial, landed)
        steps = self.relative_steps(landed, landing)
        self.assertTrue(steps)
        for key, reported, _ in steps:
            recovered = press(key, reported, action=True)
        if not (ready(recovered) and self.carried_arrows(recovered) == 6):
            recovered = self.ascii_frame(window, lambda f: ready(f)
                                         and self.carried_arrows(f) == 6)
        self.assert_mixed_arrow_recovery(initial, recovered, landing)

    def test_native_direction_aims_at_the_visible_elevated_kestrel(self):
        owner, before = self.prepare_elevated_kestrel()
        owner.stop()
        window, _ = self.capture_client(native=True)
        native = self.native_keys(window)
        aimed = self.native_press(window, native, "f", "fire")
        if not aimed["projectile_prompt"]:
            self.ascii_frame(window, lambda row: not row["busy"] and row["projectile_prompt"])
        self.native_press(window, native, "Right", "right", wait_for_simulation=False,
                          wait_for_admission=True)
        final = self.settle()
        admitted, = self.admissions("rogue.launch")
        aim = admitted["action"]["invocation"]["aim"]
        self.assertEqual((aim["kind"], aim["offset"]), ("cell_projectile", [2, 0, 1]))
        self.assertEqual(int(item(final, "arrow")["quantity"]), int(item(before, "arrow")["quantity"]) - 1)
        self.assertLess(int(view(self.request(self.target, {"type": "snapshot"}))["combat"]["hp"]),
                        self.target_health)

    def start_ascii_landing_shot(self, *, occupied_landing=False, miss_kestrel=False):
        self.setup_encounter(short_ranges=True, primary_dagger=True, off_axis_target=True,
                             occupied_landing=occupied_landing, miss_kestrel=miss_kestrel)
        owner, initial = self.client()
        self.assertIsNone(self.act(owner, {"type": "unequip", "item": item(initial, "dagger")["id"]})["error"])
        self.settle()
        self.assertIsNone(self.act(owner, {"type": "equip", "item": item(initial, "shortbow")["id"],
                                           "slot": 0})["error"])
        self.settle()
        owner.stop()
        window, before = self.window()
        destination = {"x": 3, "y": 0 if miss_kestrel else 1, "z": 0}

        aiming = self.key(window, "fire")
        if not aiming["projectile_prompt"]:
            self.ascii_frame(window, lambda frame: not frame["busy"] and frame["projectile_prompt"])
        direction = "right" if miss_kestrel else "south_east"
        for key in ("tab", direction, "right", "right"):
            selected = self.key(window, key)
        self.assertEqual(selected["projectile_cursor"], [destination, "long"])

        return window, before, destination

    @staticmethod
    def drawn_tile(frame, position):
        return next(row for row in frame["map_tiles"] if row["position"] == position)

    @staticmethod
    def arrow_positions(frame):
        return [row["position"] for row in view(frame)["ground_items"]
                if row["item"]["name"] == "arrow"]

    def assert_ascii_landing_order(self, *, occupied_landing=False):
        window, before, destination = self.start_ascii_landing_shot(occupied_landing=occupied_landing)
        expected = "item" if occupied_landing else "floor"
        self.assertEqual(self.drawn_tile(before, destination)["kind"], expected)
        self.assertEqual(self.arrow_positions(before), [])
        frames = []

        def remember(frame, stop):
            frames.append(frame)
            return stop(frame)

        window.write(json.dumps({"type": "key", "key": "period"}))
        self.ascii_frame(window, lambda f: remember(f, lambda x: x["input_done"] == "period"))
        landings = self.arrow_positions(self.settle())
        self.assertEqual(len(landings), 1, "the shot must land a recoverable arrow")
        landing, = landings
        old_tile = self.drawn_tile(before, landing)
        self.assertEqual(old_tile["kind"], expected)
        if occupied_landing:
            old_items = [row for row in view(before)["ground_items"] if row["position"] == landing]
            self.assertEqual(len(old_items), 1, "the landing was already occupied")
            self.assertEqual(old_items[0]["item"]["class"], "coin")
        settled = self.ascii_frame(window, lambda f: remember(f, lambda x: not x["effect_glyphs"]
                                   and self.arrow_positions(x) == [landing]
                                   and self.drawn_tile(x, landing)["kind"] == "item"))

        flight = [frame for frame in frames if frame["projectile_frame"] is not None]
        self.assertTrue(any(frame["effect_glyphs"] for frame in flight),
                        "at least one glyph must be presented before the landing")
        self.assertLess(flight[-1]["frame"], settled["frame"])
        early = [(frame["frame"], self.drawn_tile(frame, landing))
                 for frame in flight if self.drawn_tile(frame, landing) != old_tile]
        self.assertEqual(early, [], "the map underneath a flying arrow must preserve its previous tile")
        self.assertTrue(any(self.arrow_positions(frame) == [landing] for frame in flight),
                        "live observations must keep advancing during playback")

    def test_ascii_projectile_landing_is_not_drawn_during_flight(self):
        self.assert_ascii_landing_order()

    def test_ascii_projectile_landing_preserves_an_existing_ground_item(self):
        self.assert_ascii_landing_order(occupied_landing=True)

    def test_ascii_projectile_escape_fast_forwards_without_an_action(self):
        window, _, _ = self.start_ascii_landing_shot()
        window.write(json.dumps({"type": "key", "key": "period"}))
        self.ascii_frame(window, lambda f: f["input_done"] == "period")
        # Settle on the two peer connections without waiting for recovery
        # before pressing Escape on the window that is actually animating.
        with ThreadPoolExecutor(max_workers=1) as thread:
            completing = thread.submit(self.settle)
            self.ascii_frame(window, lambda f: f["effect_glyphs"] and self.arrow_positions(f))
            skipped = self.key(window, "escape", wait_for_simulation=False)
            completing.result()
        self.assertEqual(skipped["status"], "Skipped projectile playback.")
        self.assertIsNone(skipped["projectile_frame"])
        self.assertFalse(skipped["effect_glyphs"])
        self.assertEqual(skipped["messages"]["turn"].count("You fire an arrow."), 1)
        self.assertNotIn("You begin preparing", skipped["messages"]["turn"])
        self.assertNotIn("arrow flies", skipped["messages"]["turn"])
        landing, = self.arrow_positions(skipped)
        self.assertEqual(self.drawn_tile(skipped, landing)["kind"], "item")
        self.assertEqual(len(self.admissions("rogue.launch")), 1)
        self.assertFalse(any(row["action"]["type"] == "wait" for row in self.admitted_actions(actor=1)))

    def test_ascii_missed_shot_is_one_message_at_arrival_and_in_the_log(self):
        window, before, destination = self.start_ascii_landing_shot(miss_kestrel=True)
        self.assertTrue(any(mob["name"] == "kestrel" and mob["position"] == destination
                            for mob in view(before)["visible_actors"]))
        window.write(json.dumps({"type": "key", "key": "period"}))
        self.ascii_frame(window, lambda f: f["input_done"] == "period")
        frames = []
        def record(frame, predicate):
            frames.append(frame)
            return predicate(frame)

        with ThreadPoolExecutor(max_workers=1) as thread:
            completing = thread.submit(self.settle)
            self.ascii_frame(window, lambda f: record(f, lambda x: x["projectile_frame"] is not None))
            arrived = self.ascii_frame(window, lambda f: record(f, lambda x:
                                       x["projectile_frame"] is None and x["can_admit_intention"]))
            completion = completing.result()
        self.assertEqual(int(view(self.request(self.target, {"type": "snapshot"}))["combat"]["hp"]),
                         self.target_health, "a successful hit would damage the kestrel")
        self.assertEqual(len(self.arrow_positions(completion)), 1, "a missed arrow survives")
        wording = "You fire an arrow at the kestrel, but miss."
        self.assertEqual(arrived["messages"]["turn"].count(wording), 1, arrived["messages"])
        self.assertNotIn("You begin preparing", arrived["messages"]["turn"])
        self.assertNotIn("arrow flies", arrived["messages"]["turn"])
        self.assertTrue(all(wording not in frame["messages"]["turn"] for frame in frames
                            if frame["projectile_frame"] is not None))
        acted = self.key(window, "wait")
        self.assertEqual(sum(row.count(wording) for row in acted["messages"]["log"]), 1)

    @non_graphical
    def test_known_starting_arrows_do_not_identify_or_merge_a_found_stack(self):
        self.setup_encounter(ground_arrows=3)
        owner, initial = self.client()
        starter = item(initial, "arrow")
        self.assertIsNotNone(starter["knowledge"]["enchantments"]["hit"])
        extra, = [row["item"] for row in view(initial)["ground_items"] if row["item"]["name"] == "arrow"]
        self.assertIsNone(extra["knowledge"]["enchantments"]["hit"])
        self.assertIsNone(self.act(owner, {"type": "take", "item": extra["id"], "quantity": None})["error"])
        self.settle()
        after = self.request(owner, {"type": "snapshot"})
        arrows = {row["id"]: row for row in view(after)["inventory"] if row["name"] == "arrow"}
        self.assertCountEqual((row["quantity"] for row in arrows.values()), ["3", "6"])
        self.assertEqual(arrows[starter["id"]], starter)
        self.assertIsNone(next(row for row in arrows.values() if row["quantity"] == "3")
                          ["knowledge"]["enchantments"]["hit"])
        self.assertEqual(self.arrow_positions(after), [])

    @non_graphical
    def test_distinct_arrow_recipes_merge_without_disclosing_bonuses(self):
        self.setup_encounter(distinct_arrow_recipes=True)
        owner, frame = self.client()
        retained = None
        for quantity, expected in (("26", "26"), ("11", "37"), ("14", "51")):
            ground, = [row["item"] for row in view(frame)["ground_items"]
                       if row["item"]["name"] == "arrow" and row["item"]["quantity"] == quantity]
            self.assertIsNone(ground["knowledge"]["enchantments"]["hit"])
            self.assertIsNone(self.act(owner, {"type": "take", "item": ground["id"], "quantity": None})["error"])
            self.settle()
            frame = self.request(owner, {"type": "snapshot"})
            stacks = [row for row in view(frame)["inventory"] if row["name"] == "arrow"]
            self.assertEqual([row["quantity"] for row in stacks], [expected])
            if retained is None:
                retained = stacks[0]["id"]
            self.assertEqual(stacks[0]["id"], retained)
            self.assertIsNone(stacks[0]["knowledge"]["enchantments"]["hit"])
        self.assertEqual(self.arrow_positions(frame), [])

    @non_graphical
    def test_two_unexamined_arrow_stacks_still_merge_without_new_knowledge(self):
        self.setup_encounter(ground_arrows=3, unexamined_carried_arrows=True)
        owner, frame = self.client()
        carried_id = None
        for quantity, total in (("6", "6"), ("3", "9")):
            pile, = [row["item"] for row in view(frame)["ground_items"]
                     if row["item"]["name"] == "arrow" and row["item"]["quantity"] == quantity]
            self.assertIsNone(pile["knowledge"]["enchantments"]["hit"])
            self.assertIsNone(self.act(owner, {"type": "take", "item": pile["id"], "quantity": None})["error"])
            self.settle()
            frame = self.request(owner, {"type": "snapshot"})
            stack, = [row for row in view(frame)["inventory"] if row["name"] == "arrow"]
            self.assertEqual(stack["quantity"], total)
            self.assertIsNone(stack["knowledge"]["enchantments"]["hit"])
            if carried_id is not None:
                self.assertEqual(stack["id"], carried_id)
            carried_id = stack["id"]
        self.assertEqual(self.arrow_positions(frame), [])

    def test_ascii_pickup_merges_into_the_quivered_stack(self):
        self.setup_encounter(primary_dagger=True, ground_arrows=3, unexamined_carried_arrows=True,
                             rolled_ground=True)
        owner, initial = self.client()
        # Equal disclosed instance facts permit consolidation without using the
        # game to reveal a difference between known and unexamined ammunition.
        arrows, = [row["item"] for row in view(initial)["ground_items"]
                   if row["item"]["name"] == "arrow" and row["item"]["quantity"] == "6"]
        self.assertIsNone(self.act(owner, {"type": "take", "item": arrows["id"], "quantity": None})["error"])
        self.settle()
        initial = self.request(owner, {"type": "snapshot"})
        self.assertIsNone(self.act(owner, {"type": "unequip", "item": item(initial, "dagger")["id"]})["error"])
        self.settle()
        self.assertIsNone(self.act(owner, {"type": "equip", "item": item(initial, "shortbow")["id"],
                                           "slot": 0})["error"])
        self.settle()
        owner.stop()
        window, before = self.window()
        original = item(before, "arrow")
        # These were acquired from the floor, not the character's known starting gear.
        # Quivering cannot disclose unlearned curse or enchantment facts.
        self.assertEqual(original["knowledge"]["buc"], "item.buc.unknown")
        enchantments = original["knowledge"]["enchantments"]
        self.assertIsNone(enchantments.get("hit"))
        self.assertIsNone(enchantments.get("damage"))
        self.assertEqual(int(original["quantity"]), 6)
        self.assertEqual(len(self.arrow_positions(before)), 1)

        aim = self.key(window, "fire")
        if not aim["projectile_prompt"]:
            aim = self.ascii_frame(window, lambda f: not f["busy"] and f["projectile_prompt"])
        self.assertEqual(aim["quiver_notice"], "You quiver the arrow.")
        self.key(window, "escape")
        pickup = self.key(window, "pickup", wait_for_simulation=False)
        done = self.settle()
        carried = item(done, "arrow")
        self.assertEqual(int(carried["quantity"]), 9)
        self.assertEqual(carried["id"], original["id"])
        self.assertEqual(self.arrow_positions(done), [])
        # Fire only from the settled picture. The pickup picture (still in
        # recovery) also shows nine arrows, and the paced picture that ends the
        # recovery would then replace the menu's picture and close the menu.
        settled = done["state"]["observation"]["tick"]
        def settled_pickup(frame):
            return (frame["can_admit_intention"] and frame["observation_current"]
                    and view(frame)["tick"] == settled
                    and item(frame, "arrow")["id"] == original["id"]
                    and int(item(frame, "arrow")["quantity"]) == 9)

        # The acknowledgement may itself be the only settled presentation.
        if not settled_pickup(pickup):
            self.ascii_frame(window, settled_pickup)

        aim = self.key(window, "fire")
        if not aim["projectile_prompt"]:
            aim = self.ascii_frame(window, lambda f: not f["busy"] and f["projectile_prompt"])
        self.assertIsNone(aim["quiver_notice"], "the prior quiver must still match without reselecting")

        self.key(window, "escape")
        self.assert_arrow_inventory(window)
        self.flush_save()
        window.stop()
        self.probe.stop()
        self.target.stop()
        self.game.stop()
        shutil.rmtree(self.package)
        self.server(scenario=unrelated_fallback(self), seed=None)
        window, restored = self.window()
        self.assertDisclosedStateEqual(restored["state"], done["state"])
        self.assertEqual(item(restored, "arrow")["id"], original["id"])
        self.assert_arrow_inventory(window)
        # A new client has no quiver history. Its one eligible choice must
        # still be the retained stack and must not disclose a hidden bonus.
        aim = self.key(window, "fire")
        if not aim["projectile_prompt"]:
            aim = self.ascii_frame(window, lambda f: not f["busy"] and f["projectile_prompt"])
        self.assertEqual(aim["quiver_notice"], "You quiver the arrow.")
        self.key(window, "escape")

    def assert_arrow_inventory(self, window):
        rows = self.key(window, "inventory")["inventory_rows"]
        arrow, = [row for row in rows if "arrow" in row]
        self.assertIn("9 x arrow", arrow)
        self.assertNotIn("+0", arrow)
        self.key(window, "escape")

    def test_ascii_reopens_last_accepted_square_after_target_moves_but_not_after_wait(self):
        self.setup_encounter(short_ranges=True, off_axis_target=True, primary_dagger=True)
        owner, starting = self.client()
        dagger = item(starting, "dagger")["id"]
        bow = item(starting, "shortbow")["id"]
        self.assertIsNone(self.act(owner, {"type": "unequip", "item": dagger})["error"])
        self.settle()
        self.assertIsNone(self.act(owner, {"type": "equip", "item": bow, "slot": 0})["error"])
        self.settle()
        owner.stop()
        window, initial = self.window()

        def press(key, **options):
            return self.key(window, key, **options)

        def start_aim():
            aiming = press("fire")
            if not aiming["projectile_prompt"]:
                self.ascii_frame(window, lambda f: not f["busy"] and f["projectile_prompt"])
            return press("tab")

        def location(x, y):
            return {"x": x, "y": y, "z": 0}

        def foe_at(frame, position):
            return any(row["position"] == position for row in view(frame)["visible_actors"])

        previous = location(3, -1)
        self.assertTrue(foe_at(initial, previous))
        self.assertEqual(start_aim()["projectile_cursor"], [location(0, 0), "origin"])
        press("north_east")
        press("right")
        self.assertEqual(press("right")["projectile_cursor"], [previous, "long"])
        press("period", wait_for_simulation=False)
        self.assertEqual(len(self.admissions("rogue.launch")), 1)
        # Use the peer's turn while the accepted shot is pending; after the
        # shooter becomes ready the scheduler awaits the shooter's next input.
        self.assertIsNone(self.act(self.target, {"type": "move", "direction": "west"})["error"])
        self.settle()
        after_move = self.ascii_frame(window, lambda f: not f["busy"] and f["can_admit_intention"]
                                     and foe_at(f, location(2, -1)) and not foe_at(f, previous)
                                     and int(item(f, "arrow")["quantity"]) == 5)
        self.assertEqual(int(item(after_move, "arrow")["quantity"]),
                         int(item(initial, "arrow")["quantity"]) - 1)

        reopened = start_aim()
        self.assertEqual(reopened["projectile_cursor"], [previous, "long"])
        self.assertEqual(view(reopened), view(after_move), "reopening aim is free")
        self.assertEqual(press("left")["projectile_cursor"], [location(2, -1), "short"])
        self.assertEqual(view(press("escape")), view(after_move), "cancelled aim is free")
        self.assertEqual(start_aim()["projectile_cursor"], [previous, "long"])
        press("escape")

        press("wait", wait_for_simulation=False)
        rested = self.settle()
        self.assertGreater(int(view(rested)["tick"]), int(view(after_move)["tick"]))
        self.ascii_frame(window, lambda f: f["can_admit_intention"] and
                         view(f)["tick"] == view(rested)["tick"])
        self.assertEqual(start_aim()["projectile_cursor"], [location(0, 0), "origin"])
        self.assertEqual(len(self.admissions("rogue.launch")), 1)

    def ascii_primary_weapon(self, *, cursed=False, offhand_mace=False):
        self.setup_encounter(primary_dagger=True, cursed_dagger=cursed, offhand_mace=offhand_mace)
        window, before = self.window()
        dagger, bow = (item(before, name)["id"] for name in ("dagger", "shortbow"))
        self.assertEqual(self.sockets(before)[dagger], 0, "ordinary primary held before the attempt")
        self.assertIsNone(self.sockets(before)[bow])
        return window, before, dagger, bow

    @staticmethod
    def sockets(frame):
        return {row["item"]: row["equipped_slot"] for row in view(frame)["interactions"]["inventory"]}

    def choose_shortbow(self, window, before):
        choosing = self.key(window, "wield")
        self.assertEqual(len(choosing["item_rows"]), 1)
        self.assertIn("shortbow", choosing["item_rows"][0])
        self.assertEqual(view(choosing), view(before), "choosing to wield doesn't itself act")
        return self.key(window, "enter", wait_for_simulation=False)

    def settle_weapon_shortcut(self, incoming):
        # There is an ordinary ready boundary after removal and before the
        # ASCII client submits Equip. That first ready boundary is not success.
        for _ in range(60):
            current = self.settle()
            if self.sockets(current)[incoming] == 0:
                return current
            time.sleep(0.05)
        self.fail("Equip never followed the confirmed removal")

    def designate_secondary(self, window, name):
        self.key(window, "commands")
        window.write(json.dumps({"type": "text", "text": "secondary"}))
        command = self.ascii_frame(window, lambda f: f["command_line"] == "secondary")
        self.assertTrue(any("#secondary" in row for row in command["command_rows"]),
                        "The secondary weapon selector must be discoverable")
        choosing = self.key(window, "enter")
        self.assertEqual(len(choosing["item_rows"]), 1)
        self.assertIn(name, choosing["item_rows"][0])
        self.key(window, "enter")
        inventory = self.key(window, "inventory")
        self.assertTrue(any(name in row and "secondary weapon" in row for row in inventory["inventory_rows"]))
        self.key(window, "escape")

    def test_ascii_secondary_weapon_swaps_there_and_back(self):
        window, _, dagger, bow = self.ascii_primary_weapon()
        expected = []
        self.key(window, "swap_weapon", wait_for_simulation=False)
        empty = self.settle()
        self.assertIsNone(self.sockets(empty)[dagger], "x must put the only wielded weapon away")
        self.assertIsNone(self.sockets(empty)[bow])
        expected.append("unequip")
        self.assertEqual([row["type"] for row in self.equipment_admissions()], expected)
        self.ascii_frame(window, lambda f: not f["busy"] and f["can_admit_intention"]
                         and self.sockets(f).get(dagger) is None)
        stowed_inventory = self.key(window, "inventory")
        self.assertTrue(any("dagger" in row and "secondary weapon" in row
                            for row in stowed_inventory["inventory_rows"]))
        self.key(window, "escape")

        self.key(window, "swap_weapon", wait_for_simulation=False)
        equipped = self.settle_weapon_shortcut(dagger)
        self.assertEqual(self.sockets(equipped)[dagger], 0)
        expected.append("equip")
        self.assertEqual([row["type"] for row in self.equipment_admissions()], expected)
        self.ascii_frame(window, lambda f: not f["busy"] and f["can_admit_intention"]
                         and self.sockets(f).get(dagger) == 0)
        wielded_inventory = self.key(window, "inventory")
        self.assertFalse(any("secondary weapon" in row for row in wielded_inventory["inventory_rows"]))
        self.key(window, "escape")

        self.designate_secondary(window, "shortbow")
        self.assertDisclosedStateEqual(self.snapshot()["state"], equipped["state"])
        for incoming, outgoing, next_name in [(bow, dagger, "dagger"), (dagger, bow, "shortbow")]:
            self.key(window, "swap_weapon", wait_for_simulation=False)
            after = self.settle_weapon_shortcut(incoming)
            self.assertEqual(self.sockets(after)[incoming], 0)
            self.assertIsNone(self.sockets(after)[outgoing])
            expected.extend(["unequip", "equip"])
            self.assertEqual([row["type"] for row in self.equipment_admissions()], expected)
            # The observer can see Equip finish before the ASCII window has
            # reconciled its picture and can accept another key.
            self.ascii_frame(window, lambda f: (
                not f["busy"] and f["observation_current"] and f["character_ready"]
                and f["can_admit_intention"] and not f["intentions"]
                and self.sockets(f).get(incoming) == 0
            ))
            inventory = self.key(window, "inventory")
            rows = inventory["inventory_rows"]
            self.assertIsNotNone(rows, "the ready client must open the inventory")
            self.assertTrue(any(next_name in row and "secondary weapon" in row for row in rows))
            self.key(window, "escape")

    def test_ascii_swap_with_only_an_offhand_is_free_and_keeps_it_held(self):
        self.setup_encounter()
        window, before = self.window()
        dagger = item(before, "dagger")["id"]
        self.assertEqual(self.sockets(before)[dagger], 10)
        unchanged = self.key(window, "swap_weapon")
        self.assertIn("Nothing to swap", unchanged["status"])
        self.assertDisclosedStateEqual(unchanged["state"], before["state"])
        self.assertEqual(self.equipment_admissions(), [])

    def test_ascii_secondary_weapon_stays_designated_when_swap_is_blocked(self):
        window, before, dagger, bow = self.ascii_primary_weapon(cursed=True)
        self.designate_secondary(window, "shortbow")
        self.key(window, "swap_weapon", wait_for_simulation=False)
        after = self.settle()
        self.assertEqual(self.sockets(after)[dagger], 0)
        self.assertIsNone(self.sockets(after)[bow])
        # Refusal and readiness may arrive in the same frame; a second wait
        # would look only at later frames, which an idle client need not emit.
        shown = self.ascii_frame(window, lambda f: (
            "it is cursed" in f["messages"]["turn"]
            and not f["busy"] and f["observation_current"] and f["character_ready"]
            and f["can_admit_intention"] and not f["intentions"]
            and self.sockets(f).get(dagger) == 0
        ))
        self.assertIn("dagger", shown["messages"]["turn"])
        inventory = self.key(window, "inventory")
        rows = inventory["inventory_rows"]
        self.assertIsNotNone(rows, "the ready client must open the inventory")
        self.assertTrue(any("shortbow" in row and "secondary weapon" in row for row in rows))

    def test_ascii_wield_one_command_replaces_the_primary_weapon(self):
        window, before, dagger, bow = self.ascii_primary_weapon()
        attempted = self.choose_shortbow(window, before)
        final = self.settle_weapon_shortcut(bow)
        self.assertEqual(self.sockets(final)[bow], 0, attempted["status"])
        self.assertIsNone(self.sockets(final)[dagger], "the old weapon is carried, not dropped")
        self.assertEqual(int(view(final)["tick"]) - int(view(before)["tick"]), 200,
                         "removal and equip both use the published weapon-slot timing")

    def test_ascii_wield_refuses_cursed_primary_without_changing_equipment(self):
        window, before, dagger, bow = self.ascii_primary_weapon(cursed=True)
        self.choose_shortbow(window, before)
        final = self.settle()
        self.assertEqual(self.sockets(final)[dagger], 0)
        self.assertIsNone(self.sockets(final)[bow])
        self.assertEqual(item(final, "shortbow")["quantity"], item(before, "shortbow")["quantity"])
        shown = self.ascii_frame(window, lambda f: "it is cursed" in f["messages"]["turn"])
        self.assertIn("dagger", shown["messages"]["turn"])

    def test_ascii_wield_checkpoint_resumes_only_the_server_removal(self):
        window, before, dagger, bow = self.ascii_primary_weapon()
        attempted = self.choose_shortbow(window, before)
        preparing = attempted if view(attempted)["combat"]["preparation_active"] else self.ascii_frame(
            window, lambda f: view(f)["combat"]["preparation_active"])
        self.assertEqual(self.sockets(preparing)[dagger], 0)
        self.assertIsNone(self.sockets(preparing)[bow])
        identity, = preparing["intentions"]
        self.assertEqual(identity["phase"], "started")

        # Restart restores only the existing Unequip action. The ASCII
        # follow-up is deliberately not persisted or recovered.
        self.flush_save()
        self.game.stop()
        window.stop(); self.probe.stop(); self.target.stop()
        self.server(scenario=self.package, seed=None)
        self.probe, _ = self.client(observe=True)
        self.target, _ = self.client(actor=3)
        window, paused = self.window()
        restored, = paused["intentions"]
        self.assertEqual(restored["intention"], identity["intention"])
        self.assertEqual(restored["phase"], "paused")
        self.assertEqual(self.sockets(paused), self.sockets(before))
        self.assertEqual(view(paused)["combat"]["preparation_remaining"],
                         view(preparing)["combat"]["preparation_remaining"])

        resumed = self.key(window, "resume_intention", wait_for_simulation=False)
        self.assertEqual([row["intention"] for row in resumed["intentions"]], [identity["intention"]])
        final = self.settle()
        self.assertIsNone(self.sockets(final)[dagger])
        self.assertIsNone(self.sockets(final)[bow])
        self.assertEqual(int(view(final)["tick"]) - int(view(before)["tick"]), 100)

    def test_ascii_wield_reports_unfilled_socket_when_server_refuses_equip(self):
        window, before, dagger, bow = self.ascii_primary_weapon(offhand_mace=True)
        self.choose_shortbow(window, before)
        final = self.settle()
        refused = self.ascii_frame(window, lambda f: "new weapon was not equipped" in f["status"])
        self.assertIn("grip", refused["status"])
        self.assertIsNone(self.sockets(final)[dagger])
        self.assertIsNone(self.sockets(final)[bow])
        self.assertEqual(self.sockets(final)[item(final, "mace")["id"]], 10)

    @non_graphical
    def test_invalid_incoming_weapon_does_not_remove_the_current_one(self):
        self.setup_encounter(primary_dagger=True)
        owner, before = self.client()
        arrow = item(before, "arrow")["id"]
        result = self.act(owner, {"type": "equip", "item": arrow, "slot": 0})
        self.assertIsNotNone(result["error"], result)
        self.assertDisclosedStateEqual(self.snapshot()["state"], before["state"])

    def test_native_projectile_source_direction_preview_cancel_and_confirm(self):
        self.setup_encounter()
        setup, _ = self.text_client()
        self.learn_knife(setup)
        setup.stop()
        window, initial = self.capture_client(native=True)
        native = self.native_keys(window)

        def press(name, key):
            if name == "Z":
                native("Shift_L", True)
                try:
                    return self.native_press(window, native, "z", key)
                finally:
                    native("Shift_L", False)
            return self.native_press(window, native, name, key)

        def choose_throw():
            menu = press("Z", "abilities")
            index = [row["id"] for row in menu["ability_choices"]].index("rogue.throw")
            for _ in range(index):
                press("Down", "down")
            sources = press("Return", "enter")
            self.assertIn("dagger", "\n".join(sources["projectile_rows"]))
            aiming = press("Return", "enter")
            self.assertEqual(aiming.get("projectile_prompt"), "Throw the uncursed +0 dagger. Choose a direction; Tab aims at a square.")
            start = len(self.replies)
            preview = press("Right", "right")
            self.assertEqual(preview.get("projectile_prompt"), "Throw the uncursed +0 dagger east? Enter confirms. Esc cancels.")
            server = self.reply("ability_weapon_preview", start)
            self.assertEqual(preview["weapon_preview"]["preview"], server["preview"])
            for line in preview_lines(server["preview"]):
                self.assertIn(line, "\n".join(preview["weapon_preview_rows"]))
            return preview

        preview = choose_throw()
        self.assertEqual(preview["state"], initial["state"])
        cancelled = press("Escape", "escape")
        self.assertIsNone(cancelled["weapon_preview"])
        self.assertEqual(cancelled["state"], initial["state"])
        self.assertEqual(self.admissions("rogue.throw"), [])
        choose_throw()
        committed = press("Return", "enter")
        self.assertTrue(committed["window_open"])
        self.assertEqual(len(self.admissions("rogue.throw")), 1)
        final = self.settle()
        self.assertFalse(any(row["name"] == "dagger" for row in view(final)["inventory"]))
        self.assertEqual(sum(int(row["item"]["quantity"]) for row in view(final)["ground_items"]
                             if row["item"]["name"] == "dagger"), 1)

        # Prepare the launcher with the ordinary headless equipment action,
        # then exercise the separate native launcher → ammunition path.
        window.stop()
        owner, owned = self.client()
        self.assertIsNone(self.act(owner, {"type": "equip", "item": item(owned, "shortbow")["id"], "slot": 0})["error"])
        self.settle()
        owner.stop()
        window, initial = self.capture_client(native=True)
        native = self.native_keys(window)
        # Explicit Launch from the ability menu still asks for exact terms.
        # The separate quick Fire path is covered by the quiver process test.
        menu = press("Z", "abilities")
        index = [row["id"] for row in menu["ability_choices"]].index("rogue.launch")
        for _ in range(index):
            press("Down", "down")
        sources = press("Return", "enter")
        self.assertIn("shortbow", "\n".join(sources["projectile_rows"]))
        start = len(self.replies)
        aiming = press("Return", "enter")
        if not aiming["projectile_prompt"]:
            aiming = self.ascii_frame(window, lambda f: not f["busy"] and f["projectile_prompt"])
        page = self.reply("projectile_choices", start)["page"]
        self.assertEqual(page["query"]["phase"]["kind"], "ammunition")
        self.assertEqual(page["choices"], [{"kind": "ammunition", "item": item(initial, "arrow")["id"]}])
        self.assertEqual(aiming["projectile_selection"]["delivery"]["ammunition"], page["choices"][0]["item"])
        self.assertEqual(aiming["quiver_notice"], "You quiver the uncursed +0 arrow.")
        self.assertEqual(aiming.get("projectile_prompt"), "Fire an uncursed +0 arrow with the uncursed +0 shortbow. Choose a direction; Tab aims at a square.")
        start = len(self.replies)
        preview = press("Right", "right")
        self.assertEqual(preview.get("projectile_prompt"), "Fire an uncursed +0 arrow with the uncursed +0 shortbow east? Enter confirms. Esc cancels.")
        server = self.reply("ability_weapon_preview", start)
        self.assertEqual(preview["weapon_preview"]["preview"], server["preview"])
        for line in preview_lines(server["preview"]):
            self.assertIn(line, "\n".join(preview["weapon_preview_rows"]))
        self.assertEqual(preview["state"], initial["state"])
        press("Return", "enter")
        launched = self.settle()
        self.assertEqual(item(launched, "arrow")["quantity"], "5")
        self.assertEqual(item(launched, "shortbow")["id"], item(initial, "shortbow")["id"])
        self.assertFalse(any(row["item"]["name"] == "arrow" for row in view(launched)["ground_items"]))
        self.assertEqual(len(self.admissions("rogue.launch")), 1)


class ProjectileSettle(unittest.TestCase):
    """Deterministic cross-client snapshot schedules; no server or native window."""

    @staticmethod
    def observed(tick, ready, intentions=()):
        return {"state": {"observation": {"tick": str(tick), "ready": ready}},
                "intentions": list(intentions)}

    def test_player_completion_between_snapshots_does_not_require_target_wait(self):
        harness = ProjectileProcesses()
        harness.target = object()
        pending = self.observed(300, False)
        finished = self.observed(344, True)
        with patch.object(harness, "snapshot", side_effect=[pending, finished]) as snapshot, \
                patch.object(harness, "request", return_value=self.observed(344, False)) as request, \
                patch.object(harness, "act") as act:
            self.assertIs(harness.settle(), finished)
        self.assertEqual(snapshot.call_count, 2)
        request.assert_called_once_with(harness.target, {"type": "snapshot"})
        act.assert_not_called()

    def test_unready_target_and_still_pending_player_remain_a_failure(self):
        for fresh in (self.observed(344, False), self.observed(344, True, [{"phase": "queued"}])):
            harness = ProjectileProcesses()
            harness.target = object()
            with self.subTest(fresh=fresh), \
                    patch.object(harness, "snapshot", side_effect=[self.observed(300, False), fresh]), \
                    patch.object(harness, "request", return_value=self.observed(344, False)), \
                    patch.object(harness, "act") as act:
                with self.assertRaisesRegex(AssertionError, "Fixture target cannot advance pending player work"):
                    harness.settle()
                act.assert_not_called()

    def test_ready_target_advances_player_with_an_ordinary_wait(self):
        harness = ProjectileProcesses()
        harness.target = object()
        finished = self.observed(344, True)
        with patch.object(harness, "snapshot", side_effect=[self.observed(300, False), finished]), \
                patch.object(harness, "request", return_value=self.observed(300, True)), \
                patch.object(harness, "act", return_value={"error": None}) as act:
            self.assertIs(harness.settle(), finished)
        act.assert_called_once_with(harness.target, {"type": "wait"})

    def test_initially_finished_player_needs_no_peer_request(self):
        harness = ProjectileProcesses()
        finished = self.observed(344, True)
        with patch.object(harness, "snapshot", return_value=finished), \
                patch.object(harness, "request") as request, patch.object(harness, "act") as act:
            self.assertIs(harness.settle(), finished)
        request.assert_not_called()
        act.assert_not_called()

    def test_wait_errors_and_finite_progress_bound_remain_failures(self):
        harness = ProjectileProcesses()
        harness.target = object()
        with patch.object(harness, "snapshot", return_value=self.observed(300, False)), \
                patch.object(harness, "request", return_value=self.observed(300, True)), \
                patch.object(harness, "act", return_value={"error": "rejected"}) as act:
            with self.assertRaises(AssertionError):
                harness.settle()
            self.assertEqual(act.call_count, 1)
        with patch.object(harness, "snapshot", return_value=self.observed(300, False)), \
                patch.object(harness, "request", return_value=self.observed(300, True)), \
                patch.object(harness, "act", return_value={"error": None}) as act:
            with self.assertRaisesRegex(AssertionError, "did not settle within 1600 ticks"):
                harness.settle()
            self.assertEqual(act.call_count, 16)


class ProjectileCaptureLaunch(unittest.TestCase):
    """Launch wiring checks do not start a server or a native window."""

    def test_native_capture_keeps_os_input_and_relayed_frame_reports(self):
        harness = ProjectileProcesses()
        harness.address = "127.0.0.1:41001"
        window = object()
        initial = {"state": {"observation": {}}, "busy": False, "window_open": True}
        relay = Mock(address="127.0.0.1:41002")

        def presented(client, predicate):
            self.assertIs(client, window)
            self.assertFalse(predicate({**initial, "state": None}))
            self.assertFalse(predicate({**initial, "busy": True}))
            self.assertTrue(predicate(initial))
            return initial

        with patch(f"{__name__}.StreamRelay", return_value=relay) as capture, \
                patch.object(harness, "launch", return_value=window) as launch, \
                patch.object(harness, "ascii_frame", side_effect=presented):
            self.addCleanup(harness.doCleanups)
            self.assertEqual(harness.capture_client(native=True), (window, initial))
        launch.assert_called_once_with("tor-client-ascii", [
            "--connect", relay.address, "--report-frames"])
        self.assertEqual(harness.address, "127.0.0.1:41001")
        self.assertEqual(capture.call_args.args, (harness.address,))
        message = {"type": "projectile_choices"}
        capture.call_args.kwargs["on_server_message"](message)
        self.assertEqual(harness.replies, [message])
        harness.doCleanups()
        relay.close.assert_called_once_with()


if __name__ == "__main__":
    unittest.main()
