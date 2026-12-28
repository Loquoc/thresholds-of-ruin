"""The ASCII client's message area and single map through the actual server and
native window: combat reads as messages that stay until the next command, the
map merges heights into one view, and the NetHack-style screens open on demand."""
from scalar_wire import u64
import copy
import json
import shutil
import subprocess
import time
import tomllib
import unittest
from types import SimpleNamespace
from unittest.mock import patch

from rogue_test_support import disclosed_frames, ordered_combat_events
from arena_matrix import toml_source
from stream_relay import StreamRelay
from outcome_scripts import apply
from process_harness import (
    ProcessTestCase, ROOT, ascii_input_completion, headless_fight_completion, non_graphical,
)


def headless_combat_boundary(test, intention=None):
    """Completed combat or permission to resume the same interrupted paid work.

    This fixture policy does not make a paused intention completed. The next
    bounded input must explicitly resume it, rather than replace its attack.
    """
    def stopped(frame):
        nonlocal intention
        if frame.get("error") is not None:
            return True
        view = (frame.get("state") or {}).get("observation")
        if view is None:
            return False
        pending = frame["intentions"]
        test.assertLessEqual(len(pending), 1, "Ambiguous combat work")
        if pending:
            status = pending[0]
            test.assertIn(status["phase"], ("queued", "started", "paused"))
            if intention is None:
                intention = status["intention"]
            test.assertEqual(status["intention"], intention, "Combat work changed identity")
        if headless_fight_completion(frame):
            return True
        combat = view["combat"]
        return (view["ready"] and not combat["preparation_active"]
                and combat["preparation_remaining"] is not None
                and len(pending) == 1 and pending[0]["phase"] == "paused"
                and frame["readiness"]["resume"] == [intention])

    return stopped


# Seed 20: under owner-keyed rules draws (scripts/rules_draws.py) the ruin scout
# survives long enough to interrupt the player's suspended attack.
SCOUT_SEED = 20


class AsciiMessageProcesses(ProcessTestCase):
    graphical = True

    def combat_package(self, *, healing_potion=False, doorway=False):
        # Preserve the shipped creatures, equipment and species-owned behavior.
        # Their explore/wake policy may leave the distant dungeon doorway before
        # combat starts. A small closed chamber makes continuous sight a fixture
        # property without changing aggression, retreat or the ordinary fight.
        package = self.directory / "ascii-message-combat"
        shutil.copytree(ROOT / "scenarios/first-dungeon", package)
        manifest = package / "scenario.toml"
        document = tomllib.loads(manifest.read_text(encoding="utf-8"))
        document["id"] = "ascii-message-combat"
        # The replaced chamber has no seal: keep only the death outcome.
        apply(document, package, "death")
        manifest.write_text(toml_source(document), encoding="utf-8", newline="\n")
        for region in (package / "regions").glob("*.toml"):
            region.unlink()
        room = {
            "id": 1, "name": "Combat chamber", "size": [3, 1, 2],
            "chamber": True, "gravity": [0, 0, -1],
            "anchors": {"exit": [0, 0, 0]},
            "actors": [{"id": 3, "at": [2, 0, 0], "archetype": "dungeon.scout",
                        "controller": "ai", "ai": "tactical", "turn_ticks": 80}],
            "items": [{"id": 101, "at": [0, 0, 0], "archetype": "dungeon.delver_blade",
                       "carried_by": 1, "equipped_slot": 0}],
        }
        if doorway:
            room["size"] = [5, 4, 2]
            room["anchors"]["exit"] = [1, 1, 0]
            room["items"][0]["at"] = [1, 1, 0]
            room["actors"][0]["at"] = [2, 2, 0]
            room["walls"] = [[1, 2, 0], [1, 2, 1]]
        (package / "regions/1.toml").write_text(toml_source(room), encoding="utf-8", newline="\n")
        if healing_potion:
            catalog = package / "catalog/items.toml"
            items = tomllib.loads(catalog.read_text(encoding="utf-8"))
            rogue = ROOT / "scenarios/rogue/catalog/items.toml"
            potion = tomllib.loads(rogue.read_text(encoding="utf-8"))["items"]["rogue.healing"]
            del potion["appearance_pool"], potion["asset"]
            potion["consumable"]["effects"] = potion["consumable"]["effects"][:1]
            items["items"]["dungeon.healing"] = potion
            catalog.write_text(toml_source(items), encoding="utf-8", newline="\n")
            region = package / "regions/1.toml"
            document = tomllib.loads(region.read_text(encoding="utf-8"))
            document["items"].append({"id": 102, "at": [0, 0, 0],
                                      "archetype": "dungeon.healing", "carried_by": 1})
            region.write_text(toml_source(document), encoding="utf-8", newline="\n")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, encoding="utf-8", timeout=20)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        return package

    @non_graphical
    def test_combat_fixture_keeps_scout_visible_until_defeated(self):
        # This exercises the native test's combat precondition through the real
        # server without replacing its separate native presentation coverage.
        self.server(scenario=self.combat_package(), seed=SCOUT_SEED)
        player, current = self.client(omit_memory=True)
        self.assertFalse(current["state"]["wizard_game"])
        directions = {(0, -1): "north", (1, -1): "north_east", (1, 0): "east",
                      (1, 1): "south_east", (0, 1): "south", (-1, 1): "south_west",
                      (-1, 0): "west", (-1, -1): "north_west"}
        trace = []
        attack_turns = 0
        death = None
        paused = None
        deadline = time.monotonic() + 30

        for _ in range(32):
            view = current["state"]["observation"]
            before_tick = int(view["tick"])
            target = next((actor for actor in view["visible_actors"]
                           if actor["name"] == "ruin scout" and actor["position"]["z"] == 0), None)
            self.assertIsNotNone(target, f"Scout disappeared before combat completed: {trace!r}")
            self.assertFalse(view["combat"]["dead"], trace)
            remaining = deadline - time.monotonic()
            self.assertGreater(remaining, 0, trace)
            x, y = target["position"]["x"], target["position"]["y"]
            direction = directions[((x > 0) - (x < 0), (y > 0) - (y < 0))]
            # The native direction key chooses Attack for an adjacent creature;
            # headless actions spell out that same ordinary server operation.
            action = ({"type": "use_ability", "id": "basic_melee",
                       "invocation": {"aim": {"kind": "actor_target", "target": target["id"]}, "weapon": {"kind": "default"}}}
                      if max(abs(x), abs(y)) == 1 else {"type": "move", "direction": direction})
            start = len(player.transcript)
            if paused is None:
                current = self.act(player, action)
            else:
                # Resume is an input in this same 32-input/30-second budget,
                # not another attack or an unbounded automatic retry.
                player.write(json.dumps({"type": "resume_intention"}))
                current = self.frame(player, lambda frame: frame["type"] == "ready",
                                     seconds=remaining)
            self.assertIsNone(current["error"])
            stopped = headless_combat_boundary(self, paused)
            if not stopped(current):
                remaining = deadline - time.monotonic()
                self.assertGreater(remaining, 0, trace)
                current = self.frame(player, stopped, seconds=remaining)
            self.assertIsNone(current["error"])
            paused = (current["intentions"][0]["intention"]
                      if current["intentions"] else None)
            current = self.picture_after(player, current)
            view = current["state"]["observation"]
            self.assertGreater(int(view["tick"]), before_tick, trace)
            trace.append({"direction": direction, "tick": view["tick"],
                          "scout": [actor["position"] for actor in view["visible_actors"]
                                    if actor["id"] == target["id"]]})
            events = list(ordered_combat_events(disclosed_frames(player, start)))
            attacked = any(event["type"] == "ability"
                           and event["caster"] == view["self_target"]
                           and event["target"] == target["id"] for event in events)
            death = next((event for event in events if event["type"] == "died"
                          and event["actor"] == target["id"]), death)
            attack_turns += attacked
            if death is not None:
                break
        self.assertIsNotNone(death, trace)
        self.assertFalse(current["state"]["observation"]["combat"]["dead"], trace)
        self.assertFalse(any(actor["id"] == target["id"]
                             for actor in current["state"]["observation"]["visible_actors"]), trace)
        # Native message-log coverage requires a combat turn before the fatal one.
        self.assertGreaterEqual(attack_turns, 2, trace)

    def window(self):
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"])
        frame = self.ascii_frame(window, lambda f: f["state"] is not None and not f["busy"])
        return window, frame

    def test_help_opens_on_play_and_pages_without_taking_a_turn(self):
        self.server()
        window, initial = self.window()
        opened = self.key(window, "help")
        self.assertEqual(opened["screen"].get("help_page"), "Play")
        self.assertEqual(self.key(window, "right")["screen"]["help_page"], "Combat and items")
        self.assertEqual(self.key(window, "right")["screen"]["help_page"], "Map symbols")
        self.assertEqual(self.key(window, "right")["screen"]["help_page"], "History and reports")
        self.assertEqual(self.key(window, "left")["screen"]["help_page"], "Map symbols")
        closed = self.key(window, "escape")
        self.assertFalse(closed["screen"]["help"])
        self.assertEqual(closed["state"], initial["state"])
        self.assertEqual(self.key(window, "help")["screen"]["help_page"], "Play")

    @non_graphical
    def test_headless_drink_replacement_records_authoritative_work_facts(self):
        # Wire ownership only. The unchanged native test below owns menu input
        # and the single combined message; this is not its headless substitute.
        self.server(scenario=self.combat_package(healing_potion=True), seed=SCOUT_SEED)
        wire = []
        relay = StreamRelay(self.address, on_server_message=wire.append)
        self.addCleanup(relay.close)
        self.address = relay.address
        player, current = self.client()
        self.assertFalse(current["state"]["wizard_game"])
        for _ in range(16):
            view = current["state"]["observation"]
            scout = next(actor for actor in view["visible_actors"] if actor["name"] == "ruin scout")
            x = scout["position"]["x"]
            action = ({"type": "use_ability", "id": "basic_melee",
                       "invocation": {"aim": {"kind": "actor_target", "target": scout["id"]},
                                      "weapon": {"kind": "default"}}}
                      if abs(x) == 1 else {"type": "move", "direction": "east" if x > 0 else "west"})
            current = self.act(player, action)
            self.assertIsNone(current["error"])
            stopped = headless_combat_boundary(self)
            if not stopped(current):
                current = self.frame(player, stopped)
            current = self.picture_after(player, current)
            paused = next((row for row in current["intentions"] if row["phase"] == "paused"), None)
            if paused:
                break
        else:
            self.fail("No ordinary suspended attack")
        view = current["state"]["observation"]
        potion, = [item for item in view["inventory"] if item["class"] == "potion"]
        before_tick = int(view["tick"])
        action = {"type": "drink", "item": potion["id"]}
        admitted = self.command(player, {"type": "act", "action": action})
        self.assertIsNone(admitted["error"])
        replacement, = [row["intention"] for row in admitted["intentions"]
                        if row["intention"] != paused["intention"]]
        def spent(frame):
            state = frame.get("state")
            return state is not None and all(item["id"] != potion["id"]
                                             for item in state["observation"]["inventory"])
        completed = admitted if spent(admitted) else self.frame(player, spent)
        self.assertGreater(int(completed["state"]["observation"]["tick"]), before_tick)
        self.assertIsNone(self.request(player, {"type": "snapshot"})["error"])
        facts = [fact for message in wire if message["type"] == "update"
                 for body in [message["update"]["body"]] if body["type"] == "outcome"
                 for fact in body["facts"]["facts"] if fact["kind"] == "own_work_changed"
                 and fact["intention"] == paused["intention"]]
        self.assertEqual([fact["change"]["kind"] for fact in facts], ["paused", "replaced"])
        self.assertEqual([fact["work"]["kind"] for fact in facts], ["attack", "attack"])
        self.assertEqual(facts[-1]["change"]["replacement"], replacement)
        self.assertNotEqual(replacement, paused["intention"])
        self.work_replacement_sample = next(message for message in wire
            if message["type"] == "update" and message["update"]["body"]["type"] == "outcome"
            and facts[-1] in message["update"]["body"]["facts"]["facts"])

    def test_paused_removal_names_equipment_and_f8_finishes_it(self):
        self.server(scenario=self.combat_package(), seed=1)
        window, start = self.window()
        weapon, = [item for item in start["state"]["observation"]["inventory"]
                   if item["name"] == "iron greatsword"]
        sword = weapon["id"]
        self.assertEqual(weapon["knowledge"]["buc"], "item.buc.uncursed")
        enchantments = weapon["knowledge"]["enchantments"]
        self.assertEqual((enchantments["hit"], enchantments["damage"]), (0, 0))

        def equipped(frame):
            rows = frame["state"]["observation"]["interactions"]["inventory"]
            return next(item["equipped_slot"] for item in rows if item["item"] == sword) is not None

        self.assertTrue(equipped(start))
        self.key(window, "right")
        self.key(window, "unequip", wait_for_simulation=False)
        window.write(json.dumps({"type": "key", "key": "enter"}))
        paused = self.ascii_frame(window, lambda f: f["observation_current"]
                                  and "F8 resume" in (f["action_hint"] or ""))
        self.assertTrue(equipped(paused))
        label = "Removing uncursed +0 iron greatsword paused."
        self.assertTrue(paused["action_hint"].startswith(label), paused["action_hint"])
        self.assertEqual(self.key(window, "help")["screen"]["help_paused_action"], label)
        self.key(window, "escape")
        window.write(json.dumps({"type": "key", "key": "resume_intention"}))
        finished = self.ascii_frame(window, lambda f: f["observation_current"] and not equipped(f))
        self.assertIn("You finish removing the uncursed +0 iron greatsword.", finished["messages"]["turn"])
        self.assertNotIn(label, finished["action_hint"] or "")

    def test_paused_action_hud_and_help_agree_and_resume_same_attack(self):
        self.server(scenario=self.combat_package(), seed=SCOUT_SEED)
        wire = []
        relay = StreamRelay(self.address, on_server_message=wire.append)
        self.addCleanup(relay.close)
        self.address = relay.address
        window, frame = self.window()
        for _ in range(16):
            scout = next((actor for actor in frame["state"]["observation"]["visible_actors"]
                          if actor["name"] == "ruin scout"), None)
            self.assertIsNotNone(scout)
            key = "right" if scout["position"]["x"] > 0 else "left"
            window.write(json.dumps({"type": "key", "key": key}))
            frame = self.ascii_frame(window, ascii_input_completion(key, wait_for_ready=True))
            if any(row["phase"] == "paused" for row in frame["intentions"]):
                break
        else:
            self.fail("The ordinary scout did not interrupt the player's attack")

        def resumable(frame):
            return (frame["observation_current"] and not frame["busy"]
                    and "F8 resume" in (frame["action_hint"] or ""))

        if not resumable(frame):
            frame = self.ascii_frame(window, resumable)
        paused, = [row for row in frame["intentions"] if row["phase"] == "paused"]
        label = "Attack on ruin scout paused."
        self.assertTrue(frame["action_hint"].startswith(label), frame["action_hint"])
        tick = frame["state"]["observation"]["tick"]
        opened = self.key(window, "help")
        self.assertEqual(opened["screen"]["help_paused_action"], label)
        self.assertEqual(opened["state"]["observation"]["tick"], tick)
        self.key(window, "escape")
        resume_start = len(wire)
        window.write(json.dumps({"type": "key", "key": "resume_intention"}))
        # Completion or another interruption must still name the original
        # journal admission, never a newly submitted attack.
        def continued(frame):
            return (frame["state"] is not None and not frame["busy"]
                    and int(frame["state"]["observation"]["tick"]) > int(tick))

        settled = self.ascii_frame(window, continued)
        self.assertTrue(all(row["intention"] == paused["intention"]
                            for row in settled["intentions"]), settled["intentions"])
        phases = [body["status"]["phase"]
                  for message in wire[resume_start:] if message["type"] == "update"
                  for body in [message["update"]["body"]] if body["type"] == "intention"
                  and body["status"]["intention"] == paused["intention"]]
        self.assertIn("queued", phases, "F8 must resume the original paid attack")
        self.assertTrue({"resolved", "paused"}.intersection(phases), phases)

    def test_drinking_replaces_a_suspended_attack_in_one_message(self):
        self.server(scenario=self.combat_package(healing_potion=True), seed=SCOUT_SEED)
        wire = []
        relay = StreamRelay(self.address, on_server_message=wire.append)
        self.addCleanup(relay.close)
        window = self.launch("tor-client-ascii", ["--connect", relay.address, "--automation"])
        frame = self.ascii_frame(window, lambda f: f["state"] is not None and not f["busy"])
        trace = []
        for _ in range(16):
            scout = next((actor for actor in frame["state"]["observation"]["visible_actors"]
                          if actor["name"] == "ruin scout"), None)
            self.assertIsNotNone(scout, trace)
            key = "right" if scout["position"]["x"] > 0 else "left"
            window.write(json.dumps({"type": "key", "key": key}))
            frame = self.ascii_frame(window, ascii_input_completion(key, wait_for_ready=True))
            trace.append(frame["messages"]["turn"])
            paused = next((row for row in frame.get("intentions", []) if row["phase"] == "paused"), None)
            if paused is not None:
                break
        else:
            self.fail(f"No suspended attack: {trace!r}")

        self.key(window, "drink", wait_for_simulation=False)
        window.write(json.dumps({"type": "key", "key": "enter"}))
        frame = self.ascii_frame(window, lambda f: "drinking" in f["messages"]["turn"]
                                 or "begin to drink" in f["messages"]["turn"])
        turn = frame["messages"]["turn"]
        self.assertEqual(turn.count("You abandon your attack and begin drinking the potion of healing."), 1)
        self.assertNotIn("Your attack was interrupted.", turn)
        facts = [fact for message in wire if message["type"] == "update"
                 for body in [message["update"]["body"]] if body["type"] == "outcome"
                 for fact in body["facts"]["facts"] if fact["kind"] == "own_work_changed"
                 and fact["intention"] == paused["intention"]]
        self.assertEqual([fact["change"]["kind"] for fact in facts], ["paused", "replaced"])
        self.assertEqual([fact["work"]["kind"] for fact in facts], ["attack", "attack"])
        self.assertNotEqual(facts[-1]["change"]["replacement"], paused["intention"])
        self.work_replacement_sample = next(
            message for message in wire
            if message["type"] == "update"
            and message["update"]["body"]["type"] == "outcome"
            and facts[-1] in message["update"]["body"]["facts"]["facts"]
        )

    @non_graphical
    def test_a_visible_target_out_of_melee_reach_explains_where_to_try(self):
        self.server(scenario=self.combat_package())
        client, initial = self.client()
        view = initial["state"]["observation"]
        scout = next(actor for actor in view["visible_actors"] if actor["name"] == "ruin scout")
        refused = self.act(client, {"type": "use_ability", "id": "basic_melee",
                                    "invocation": {"aim": {"kind": "actor_target",
                                                           "target": scout["id"]},
                                                   "weapon": {"kind": "default"}}})
        self.assertIn("Try from an open adjacent square.", refused["error"])
        after = self.request(client, {"type": "snapshot"})
        self.assertDisclosedStateEqual(after["state"], initial["state"])

    def test_diagonal_melee_reaches_around_one_wall_at_a_doorway(self):
        self.server(scenario=self.combat_package(doorway=True))
        window, initial = self.window()
        view = initial["state"]["observation"]
        scout = next(actor for actor in view["visible_actors"]
                     if actor["name"] == "ruin scout" and actor["position"]["z"] == 0)
        self.assertEqual((scout["position"]["x"] - view["position"]["x"],
                          scout["position"]["y"] - view["position"]["y"]), (1, 1))
        attacked = self.key(window, "south_east")
        starts = [entry["content"]["event"] for entry in attacked["history"]
                  if entry["content"].get("event", {}).get("type") == "ability_started"]
        self.assertTrue(any(event["target"] == scout["id"] for event in starts),
                        (attacked["status"], attacked["messages"]["turn"]))
        self.assertEqual(attacked["state"]["observation"]["position"], view["position"])

    def test_fight_messages_persist_and_the_single_map_names_creatures(self):
        self.server(scenario=self.combat_package())
        window, initial = self.window()
        tiles = initial["map_tiles"]
        # One @, and the player's head (disclosed one cell up) is no creature.
        self.assertEqual([t["glyph"] for t in tiles].count("@"), 1)
        self.assertEqual(len({(t["position"]["x"], t["position"]["y"]) for t in tiles}), len(tiles))
        scout = next(t for t in tiles if t["kind"] == "creature")
        self.assertEqual(scout["glyph"], "&")
        health = initial["state"]["observation"]["combat"]
        self.assertEqual(u64(health["own_stats"]["hit_dice"]["total"]), 4)
        self.assertEqual(initial["status_lines"][1].split()[0],
                         f"HP:{u64(health['hp'])}({u64(health['max_hp'])})")

        # Follow the disclosed scout, including its ordinary low-Health retreat.
        # The closed chamber keeps the encounter visible without replacing AI.
        # Wait through intention completion and recovery before the next input.
        # Keep the bounded input/deadline budget for stale-revision retries,
        # rather than assuming the first hit kills or an acknowledgement ends it.
        # Every turn's messages are only what happened since that command.
        directions = {(0, -1): "up", (1, -1): "north_east", (1, 0): "right",
                      (1, 1): "south_east", (0, 1): "down", (-1, 1): "south_west",
                      (-1, 0): "left", (-1, -1): "north_west"}
        killed = None
        seen = []
        trace = []
        current = initial
        deadline = time.monotonic() + 30
        for _ in range(32):
            view = current["state"]["observation"]
            target = next((a for a in view["visible_actors"]
                           if a["name"] == "ruin scout" and a["position"]["z"] == 0), None)
            self.assertIsNotNone(target, f"Scout disappeared without death narration: {trace!r}")
            self.assertFalse(view["combat"]["dead"], trace)
            remaining = deadline - time.monotonic()
            self.assertGreater(remaining, 0, f"Fight input deadline: {trace!r}")
            x, y = target["position"]["x"], target["position"]["y"]
            key = directions[((x > 0) - (x < 0), (y > 0) - (y < 0))]
            # Use the same native automation event and completion predicate as
            # key(), but cap this wait by the remaining whole-fight deadline.
            window.write(json.dumps({"type": "key", "key": key}))
            frame = self.ascii_frame(window, ascii_input_completion(key, wait_for_ready=True),
                                     seconds=remaining)
            current = frame
            turn = frame["messages"]["turn"]
            self.assertNotIn("You can act again", turn)
            self.assertNotIn("You move east", turn)
            self.assertNotIn("HP ", turn)
            self.assertNotIn("You prepare to use Attack.", turn)
            self.assertNotIn("You used Attack on", turn)
            self.assertNotIn("A flash flares briefly", turn)
            seen.append(turn)
            observation = frame["state"]["observation"]
            trace.append({"key": key, "input_done": frame.get("input_done"),
                          "frame": frame["frame"], "tick": observation["tick"],
                          "ready": observation["ready"], "busy": frame["busy"],
                          "status": frame.get("status"),
                          "intentions": [i["phase"] for i in (frame.get("intentions") or [])],
                          "scout": [a["position"] for a in observation["visible_actors"]
                                    if a["name"] == "ruin scout" and a["position"]["z"] == 0],
                          "turn": turn})
            if "The ruin scout died." in turn:
                killed = frame
                break
        self.assertIsNotNone(killed, {"messages": seen, "input_trace": trace})
        self.assertIn("You hit the ruin scout.", killed["messages"]["turn"])
        self.assertEqual(killed["messages"]["shown"][0][:24], killed["messages"]["turn"][:24])
        # Earlier turns went to the log.
        self.assertTrue(any("ruin scout" in turn for turn in killed["messages"]["log"]))

        # Look costs no time and names what's there.
        before = killed["state"]
        self.key(window, "look")
        looked = self.key(window, "look")
        self.assertEqual(looked["state"], before)
        self.assertEqual(looked["messages"]["turn"].split("  ")[-1], "That's you.")

        # The inventory and message log are screens, not panels.
        shown = self.key(window, "inventory")
        self.assertTrue(shown["screen"]["inventory"])
        closed = self.key(window, "inventory")
        self.assertFalse(closed["screen"]["inventory"])
        logged = self.key(window, "message_log")
        self.assertEqual(logged["screen"]["message_log"], 0)
        self.assertEqual(self.key(window, "escape")["screen"]["message_log"], None)
        self.assertEqual(self.ascii_save_and_close(window)["state"], before)
        self.assertEqual(window.child.wait(timeout=10), 0)


class HeadlessCombatFixtureContracts(unittest.TestCase):
    """Run the actual visibility fixture against ordered public publications."""

    def run_fixture(self, mode="complete", order="lifecycle_first"):
        case = AsciiMessageProcesses("test_combat_fixture_keeps_scout_visible_until_defeated")
        player = SimpleNamespace(transcript=[])
        inputs, pending, clock = [], [], [0.0]
        state = {"resumed": False, "last_tick": 0, "waits": [], "sequence": 0}
        caster, scout = "a_" + "11" * 32, "a_" + "22" * 32

        def frame(tick, *, phase=None, remaining=None, active=False, ready=True,
                  resume=(), identity="paid-attack", events=(), dead_scout=False, kind="update"):
            value = {"type": kind, "error": None,
                    "state": {"wizard_game": False, "revision": str(tick), "observation": {
                        "tick": str(tick), "ready": ready, "self_target": caster,
                        "visible_actors": [] if dead_scout else [{
                            "id": scout, "name": "ruin scout", "position": {"x": 1, "y": 0, "z": 0}}],
                        "combat": {"dead": False, "preparation_active": active,
                                   "preparation_remaining": remaining, "events": []}}},
                    "intentions": [] if phase is None else [{"intention": identity, "phase": phase}],
                    "readiness": {"admission": True, "resume": list(resume),
                                  "cancel": [identity] if phase else [], "revision": str(tick)}}
            if events:
                # Real headless output retains the received Outcome independently
                # of its picture. Keep complete event-time fact fields here: an
                # observation's combat.events is never a completion receipt.
                value["message"] = {"type": "update", "update": {
                    "context": {"stream": "mock-combat", "epoch": "0"},
                    "actor": "1", "branch": "mock-branch",
                    "cursor": {"sequence": "0", "tick": str(tick)},
                    "body": {"type": "outcome", "visual_changed": True, "event": None,
                             "facts": {"self_target": caster,
                                       "status": {"hp": "50", "max_hp": "50", "dead": False,
                                                  "victory": False, "terminal": False,
                                                  "sequence": None, "preparation_remaining": remaining,
                                                  "preparation_active": active, "recovery_remaining": "0"},
                                       "actor_names": [{"actor": scout, "name": "ruin scout", "asset": None,
                                                        "current_disclosed_appearance": None if dead_scout else {
                                                            "name": "ruin scout", "asset": None}}],
                                       "facts": [{"kind": "combat", "event": event,
                                                  "basic_attack": event["type"] == "ability"}
                                                 for event in events]}}}}
            return value

        hit = {"type": "ability", "caster": caster, "target": scout, "strike": None,
               "ability": {"id": "basic_melee", "name": "Basic Melee"}, "outcome": "applied"}
        death = {"type": "died", "actor": scout}

        def publish(value):
            state["sequence"] += 1
            if "message" in value:
                update = value["message"]["update"]
                update["cursor"]["sequence"] = str(state["sequence"])
                if mode == "picture_only":
                    value["state"]["observation"]["combat"]["events"] = [
                        fact["event"] for fact in update["body"]["facts"]["facts"]]
                    del value["message"]
            state["last_tick"] = int(value["state"]["observation"]["tick"])
            if mode == "elapsed" and value["readiness"]["resume"] == ["paid-attack"]:
                clock[0] = 20
            player.transcript.append(json.dumps(value))
            return value

        def act(_player, action):
            self.assertIs(_player, player)
            self.assertEqual(action["type"], "use_ability")
            self.assertEqual(action["id"], "basic_melee")
            self.assertEqual(action["invocation"]["aim"]["target"], scout)
            self.assertFalse(pending, "A new attack replaced unresolved paid work")
            inputs.append("attack")
            if mode == "bound":
                self.assertEqual(len(inputs), 1, "Paused work must be resumed, not attacked again")
                return publish(frame(1, phase="paused", remaining="41", resume=("paid-attack",)))
            if len(inputs) == 1:
                if mode == "deadline":
                    clock[0] = 31
                elif mode == "elapsed":
                    clock[0] = 5
                return publish(frame(100, events=(hit,)))
            self.assertEqual(len(inputs), 2, "Only the original two attacks may be admitted")
            if mode in ("complete", "picture_only"):
                return publish(frame(200, events=(hit, death), dead_scout=True))
            if mode == "elapsed":
                clock[0] = 12
            paused = frame(102, phase="paused", remaining="41", resume=("paid-attack",))
            if mode == "already_paused":
                return publish(paused)
            observation = frame(102, phase="started", remaining="41")
            lifecycle = frame(102, phase="paused", remaining="41")
            if mode == "wrong_identity":
                paused["intentions"][0]["intention"] = "other-paid-work"
                paused["readiness"]["resume"] = ["other-paid-work"]
            elif mode == "ambiguous":
                paused["intentions"].append({"intention": "other-paid-work", "phase": "paused"})
            elif mode == "wrong_permission":
                paused["readiness"]["resume"] = ["other-paid-work"]
            if order == "permission_first":
                early_permission = copy.deepcopy(observation)
                early_permission["readiness"]["resume"] = ["paid-attack"]
                pending.extend((observation, early_permission, paused))
            else:
                pending.extend((observation, lifecycle, paused))
            return publish(frame(101, phase="started", remaining="43", active=True, ready=False))

        def write(line):
            self.assertEqual(json.loads(line), {"type": "resume_intention"})
            self.assertFalse(pending, "Resume preceded its ordered permission boundary")
            latest = json.loads(player.transcript[-1])
            self.assertEqual(latest["intentions"], [{"intention": "paid-attack", "phase": "paused"}])
            self.assertEqual(latest["readiness"]["resume"], ["paid-attack"])
            inputs.append("resume")
            state["resumed"] = True
            tick = state["last_tick"]
            pending.append(frame(tick, phase="queued", remaining="41", kind="ready"))
            if mode == "bound":
                pending.append(frame(tick + 1, phase="paused", remaining="40", resume=("paid-attack",)))
            else:
                pending.extend((frame(103, phase="started", remaining="40", active=True, ready=False),
                                frame(200, events=(hit, death), dead_scout=True)))

        def wait(_player, predicate, seconds=15):
            self.assertIs(_player, player)
            self.assertGreater(seconds, 0)
            self.assertLessEqual(seconds, 30 - clock[0], "Whole-fight deadline was reset")
            state["waits"].append(seconds)
            while pending:
                value = publish(pending.pop(0))
                if predicate(value):
                    return value
            case.fail("Paid work needs its explicit authorized Resume, not another passive wait")

        player.write = write
        case.combat_package = lambda: "unchanged-combat-package"
        case.server = lambda **kwargs: self.assertEqual(kwargs, {"scenario": "unchanged-combat-package",
                                                                  "seed": SCOUT_SEED})
        case.client = lambda **kwargs: (player, frame(0))
        case.act, case.frame = act, wait
        self.inputs, self.publications, self.fixture_state = inputs, player.transcript, state
        with patch(__name__ + ".time.monotonic", side_effect=lambda: clock[0]):
            case.test_combat_fixture_keeps_scout_visible_until_defeated()

    def test_already_completed_baseline_needs_two_attacks_and_no_resume(self):
        self.run_fixture()
        self.assertEqual(self.inputs, ["attack", "attack"])

    def test_ordered_outcomes_not_picture_events_certify_combat_completion(self):
        self.run_fixture()
        frames = [json.loads(line) for line in self.publications]
        self.assertTrue(all(not frame["state"]["observation"]["combat"]["events"] for frame in frames))
        self.assertEqual([event["type"] for event in ordered_combat_events(frames)],
                         ["ability", "ability", "died"])
        sequences = [frame["message"]["update"]["cursor"]["sequence"]
                     for frame in frames if "message" in frame]
        self.assertEqual(len(sequences), len(set(sequences)))
        with self.assertRaisesRegex(AssertionError, "Scout disappeared before combat completed"):
            self.run_fixture("picture_only")
        self.assertEqual(self.inputs, ["attack", "attack"])

    def test_actual_fixture_resumes_only_after_matching_lifecycle_and_permission(self):
        for order in ("lifecycle_first", "permission_first"):
            with self.subTest(order=order):
                self.run_fixture("interrupted", order)
                self.assertEqual(self.inputs, ["attack", "attack", "resume"])

    def test_already_published_pause_resumes_without_waiting_for_nonexistent_completion(self):
        self.run_fixture("already_paused")
        self.assertEqual(self.inputs, ["attack", "attack", "resume"])

    def test_changed_identity_ambiguous_work_and_unrelated_permission_never_resume(self):
        for mode, message in (("wrong_identity", "changed identity"),
                              ("ambiguous", "Ambiguous combat work"),
                              ("wrong_permission", "explicit authorized Resume")):
            with self.subTest(mode=mode), self.assertRaisesRegex(AssertionError, message):
                self.run_fixture(mode)
            self.assertEqual(self.inputs, ["attack", "attack"])

    def test_resumes_are_charged_to_the_original_32_input_ceiling(self):
        with self.assertRaisesRegex(AssertionError, "unexpectedly None"):
            self.run_fixture("bound")
        self.assertEqual(self.inputs, ["attack"] + ["resume"] * 31)

    def test_original_absolute_deadline_cannot_be_restarted(self):
        with self.assertRaisesRegex(AssertionError, "not greater than 0"):
            self.run_fixture("deadline")
        self.assertEqual(self.inputs, ["attack"])

    def test_interruption_and_resume_share_the_remaining_original_deadline(self):
        self.run_fixture("elapsed")
        self.assertEqual(self.inputs, ["attack", "attack", "resume"])
        self.assertEqual(self.fixture_state["waits"], [18, 10, 10])


if __name__ == "__main__":
    unittest.main()
