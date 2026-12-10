"""Real native-window tests. Linux requires DISPLAY (use xvfb-run).

Automation injects UI input events, not OS keystrokes. Frames are reported only
after the real native window successfully presents its pixel buffer.
"""
import json
import os
import shutil
import sqlite3
import subprocess
import time
import tomllib
import unittest

from arena_matrix import toml_source
from process_harness import ProcessTestCase, ROOT, TOKEN, SPECTATOR_TOKEN
from rogue_score_process_cases import RogueScoreCases
from scalar_wire import u64


class AsciiProcesses(ProcessTestCase):
    graphical = True

    def test_ready_reporting_emits_one_connected_native_presentation(self):
        self.game.stop()
        self.game = self.server()
        for role, token, args in [
            ("player", TOKEN, []),
            ("spectator", SPECTATOR_TOKEN, ["--observe"]),
        ]:
            with self.subTest(role=role):
                window = self.launch("tor-client-ascii", [
                    "--connect", self.address, "--report-ready", *args,
                ], token=token)
                presented = self.frame(window, lambda event: event.get("type") == "presented_ready")
                self.assertTrue(presented["connected"])
                self.assertTrue(presented["window_open"])
                self.assertEqual(presented["role"], role)
                self.assertIs(presented["has_control"], role == "player")
                self.assertGreater(presented["presented_unix_ns"], 0)
                window.stop()
                records = [json.loads(line) for line in window.stdout_path.read_text(encoding="utf-8").splitlines()]
                self.assertEqual(records, [presented])

    def test_stats_screen_presents_without_submitting_gameplay(self):
        client, initial = self.ascii()
        opened = self.key(client, "stats")
        self.assertTrue(opened["screen"]["stats"])
        self.assertTrue(opened["window_open"])
        self.assertGreater(opened["frame"], initial["frame"])
        self.assertEqual(opened["stats_rows"], ["No creature stats are available."])
        for key in ["down", "recent_history", "attack"]:
            frame = self.key(client, key)
            self.assertTrue(frame["screen"]["stats"])
            self.assertEqual(frame["state"], initial["state"])
            self.assertEqual(frame["screen"]["stats_scroll"], 0)
        closed = self.key(client, "escape")
        self.assertFalse(closed["screen"]["stats"])
        self.assertEqual(closed["state"], initial["state"])

    def test_ability_menu_requires_a_disclosed_personal_grant(self):
        client, initial = self.ascii(observe=False)
        refused = self.key(client, "abilities")
        self.assertEqual(refused["status"], "No abilities are available.")
        self.assertEqual(refused["ability_choices"], [])
        self.assertIsNone(refused["selected_ability"])
        self.assertEqual(refused["state"], initial["state"])

    def setUp(self):
        super().setUp()
        self.game = self.server(spectator=False)

    def ascii(self, observe=True):
        process = self.launch("tor-client-ascii", ["--connect", self.address, "--automation", *(["--observe"] if observe else [])])
        frame = self.ascii_frame(process, lambda f: f["state"] is not None and not f["busy"])
        self.assertGreater(frame["frame"], 0)
        self.assertTrue(frame["window_open"])
        self.assertNotIn(TOKEN, str(frame))
        return process, frame

    def test_read_only_spectator_window_streams_actions_and_resumes(self):
        self.game.stop()
        self.game = self.server()
        player, _ = self.text_client()
        spectator = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"], token=SPECTATOR_TOKEN)
        initial = self.ascii_frame(spectator, lambda f: f["state"] is not None and not f["busy"])
        self.assertEqual(initial["role"], "spectator")
        self.assertFalse(initial["has_control"])
        self.assertIn("read-only", initial["status"])
        self.assertIn("stone tablet", str(initial))
        actions = ["take token", "wait", "east", "east", "east", "east", "east"]
        for revision, action in enumerate(actions, 1):
            player.command(action)
            watched = self.ascii_frame(spectator, lambda f: len([e for e in f["history"] if e["content"]["type"] == "action"]) == revision
                and (action == "wait" or f["state"]["observation"]["tick"] == str(50 + (revision - 1) * 100)))
            entries = [e for e in watched["history"] if e["content"]["type"] == "action"]
            self.assertEqual(len(entries), revision)
            self.assertIn("event", entries[-1]["content"])
            self.assertEqual(int(entries[-1]["tick"]), 0 if revision == 1 else 50 + (revision - 2) * 100)
            if action == "wait":
                self.assertEqual(entries[-1]["content"]["event"], {"type": "waited"})
            elif action == "east":
                self.assertEqual(entries[-1]["content"]["event"], {"type": "moved", "direction": "east"})
            else:
                self.assertEqual(entries[-1]["content"]["event"]["type"], "taken")
            self.assertFalse(watched["has_control"])
        self.assertEqual(next(i["position"] for i in watched["state"]["observation"]["ground_items"] if i["item"]["name"] == "stone tablet"), {"x":2,"y":0,"z":0})
        player.command("note Secret")
        player.command("annotate user actor note here Public progress")
        shared = self.ascii_frame(spectator, lambda f: "Public progress" in str(f["history"]))
        self.assertNotIn("Secret", str(shared))
        self.flush_save()
        before = self.save.read_bytes()
        for key in ["control", "release", "right", "pickup", "wait", "note", "resume_intention", "cancel_intention"]:
            denied = self.key(spectator, key)
            self.assertIn("read-only", denied["status"])
            self.assertFalse(denied["has_control"])
            self.assertIsNone(denied["note"])
            self.assertEqual(denied["state"], watched["state"])
        history = self.key(spectator, "history")
        self.assertIn("Public progress", str(history))
        self.assertNotIn("Secret", str(history))
        self.key(spectator, "escape")
        self.ascii_save_and_close(spectator)
        self.assertEqual(spectator.child.wait(timeout=10), 0)
        self.assertEqual(self.save.read_bytes(), before)
        player.stop()
        self.game.stop()
        self.game = self.server()
        resumed = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"], token=SPECTATOR_TOKEN)
        restored = self.ascii_frame(resumed, lambda f: f["state"] is not None and not f["busy"])
        self.assertEqual(restored["role"], "spectator")
        self.assertDisclosedStateEqual(restored["state"], watched["state"])
        self.assertEqual(restored["history"], shared["history"])
        self.assertIn("read-only", self.key(resumed, "control")["status"])

    def test_text_to_window_control_transfer_and_save_resume(self):
        text, _ = self.text_client()
        ascii_client, initial = self.ascii()
        self.assertIn("stone tablet", str(initial))
        self.assertFalse(initial["has_control"])
        text.command("take token")
        self.ascii_frame(ascii_client, lambda f: bool(f["state"]["observation"]["inventory"]))
        text.command("note Return through the entry.")
        self.ascii_frame(ascii_client, lambda f: "Return through the entry." in str(f["history"]))
        denied = self.key(ascii_client, "control")
        self.assertEqual(denied["status"], "Another player has control; you can watch until they release it.")
        text.command("release")
        self.assertTrue(self.key(ascii_client, "control")["has_control"])
        for _ in range(5):
            moved = self.key(ascii_client, "right", wait_for_admission=True)
        self.assertEqual(next(i["position"] for i in moved["state"]["observation"]["ground_items"] if i["item"]["name"] == "stone tablet"), {"x":2,"y":0,"z":0})
        self.assertEqual(moved["state"]["observation"]["tick"], '550')
        self.assertIn("stone tablet", str(moved))
        self.assertIn("token", str(moved["state"]["observation"]["inventory"]))
        # Sync is a protocol barrier after all pushes to the observing text client.
        self.assertIn("Your surroundings", text.command("sync"))
        before = moved["state"]
        self.key(ascii_client, "release")
        self.assertIn("Control: yours", text.command("control"))
        self.ascii_save_and_close(ascii_client, wait_for_simulation=False)
        self.assertEqual(ascii_client.child.wait(timeout=10), 0)
        text.stop()
        self.game.stop()
        self.game = self.server(spectator=False)
        resumed_text, welcome = self.text_client(observe=True)
        resumed_ascii, restored = self.ascii()
        self.assertDisclosedStateEqual(restored["state"], before)
        self.assertEqual(restored["history"], moved["history"])
        self.assertEqual(restored["branch"], moved["branch"])
        self.assertIn("Your surroundings", welcome)
        self.assertIn("tick 550.", welcome)
        self.assertIn("token", resumed_text.command("inventory"))
        self.assertIn("Return through the entry.", resumed_text.command("history"))
        self.assertTrue(self.key(resumed_ascii, "control")["has_control"])

    def test_graphical_pickup_notes_invalid_move_and_disconnect(self):
        client, _ = self.ascii(observe=False)
        taken = self.key(client, "pickup")
        self.assertEqual(taken["state"]["observation"]["tick"], '50')
        self.assertIn("token", str(taken["state"]["observation"]["inventory"]))
        self.key(client, "note")
        client.child.stdin.write(json.dumps({"type":"text", "text":"A graphical note"}) + "\n")
        client.child.stdin.flush()
        noted = self.key(client, "enter")
        self.assertIn("A graphical note", str(noted["history"]))
        self.assertEqual(noted["state"], taken["state"])
        invalid = self.key(client, "ascend")
        self.assertEqual(invalid["status"], "You can't go that way.")
        self.assertEqual(invalid["state"], noted["state"])
        self.game.stop()
        self.ascii_frame(client, lambda f: not f["connected"])
        self.assertNotEqual(client.child.wait(timeout=15), 0)

    def test_bad_authentication_discloses_no_state(self):
        result = subprocess.run([str(self.bin / ("tor-client-ascii" + self.suffix)), "--connect", self.address, "--automation"], env={**os.environ, "TOR_SERVER_TOKEN":"wrong-test-token"}, capture_output=True, text=True, timeout=20)
        (self.directory / "bad-authentication.stdout.log").write_text(result.stdout, encoding="utf-8")
        (self.directory / "bad-authentication.stderr.log").write_text(result.stderr, encoding="utf-8")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Connection rejected: Unauthorized", result.stderr)
        self.assertNotIn("Entry chamber", result.stdout)
        self.assertNotIn("wrong-test-token", result.stdout + result.stderr)

    def test_native_note_edits_wrapped_text_and_repeats_only_while_held(self):
        client = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        initial = self.ascii_frame(client, lambda f: f["has_control"] and not f["busy"])
        tick = initial["state"]["observation"]["tick"]
        key_event = self.native_keys(client)
        self.native_press(client, key_event, "F4", "note")
        first = "abc" + "d" * 65
        self.native_text(client, first)
        self.ascii_frame(client, lambda f: f.get("note") == first)
        self.native_press(client, key_event, "Left", "left")
        self.native_press(client, key_event, "Right", "right")
        self.native_press(client, key_event, "Left", "left")
        self.native_press(client, key_event, "Up", "up")
        # Typing a gameplay alias should insert, never move the editor caret.
        self.native_text(client, "h")
        inserted = self.ascii_frame(client, lambda f: len(f.get("note") or "") == len(first) + 1)
        expected = "abch" + "d" * 65
        self.assertEqual(inserted["note"], expected, "the insertion belongs on the previous wrapped row")
        self.assertEqual(inserted["note_caret"], [0, 4])
        down = self.native_press(client, key_event, "Down", "down")
        self.assertEqual(down["note_caret"], [1, 4])
        self.native_press(client, key_event, "Right", "right")
        key_event("Shift_L", True)
        try:
            self.native_press(client, key_event, "Return", "line_break")
        finally:
            key_event("Shift_L", False)
        tail = "tail" + "z" * 24
        self.native_text(client, tail)
        full = expected + "\n" + tail
        self.ascii_frame(client, lambda f: f.get("note") == full)
        try:
            key_event("BackSpace", True)
            released = self.ascii_frame(client, lambda f: len(f.get("note") or "") <= len(full) - 3)
        finally:
            key_event("BackSpace", False)

        def has_released(event):
            nonlocal released
            if event.get("type") == "frame":
                released = event
            return event.get("type") == "native_release"

        self.frame(client, has_released)
        # Idle frames are intentionally suppressed; request a harmless edit key
        # after several repeat intervals to inspect the retained text.
        time.sleep(0.45)
        still = self.native_press(client, key_event, "Right", "right")
        self.assertEqual(still["note"], released["note"])
        self.assertTrue(still["note"].startswith(expected + "\ntail"))
        self.assertTrue(full.startswith(still["note"]))
        saved = self.native_press(client, key_event, "Return", "enter")
        self.assertIsNone(saved["note"])
        self.assertEqual(saved["state"]["observation"]["tick"], tick)
        self.assertTrue(any(row["content"].get("text") == still["note"] for row in saved["history"]))

    def test_native_keyboard_pickup_and_close(self):
        # This path uses real OS key messages, not the JSON automation driver.
        capture = self.save.parent / "native-frame.ppm"
        client = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames", "--capture", capture])
        self.ascii_frame(client, lambda f: f["has_control"] and not f["busy"])
        key_event = self.native_keys(client)
        key_event("comma", True)
        picked = self.ascii_frame(client, lambda f: bool(f["state"]["observation"]["inventory"]) and not f["busy"])
        key_event("comma", False)
        self.assertIn("token", str(picked["state"]["observation"]["inventory"]))
        cancelled = self.native_press(client, key_event, "Escape", "escape")
        self.assertTrue(cancelled["window_open"], "Escape on the map must not quit")
        self.assertIsNone(client.child.poll())
        key_event("Shift_L", True)
        try:
            prompt = self.native_press(client, key_event, "s", "save_quit")
        finally:
            if client.child.poll() is None:
                key_event("Shift_L", False)
        self.assertEqual(prompt.get("close_dialog"), "confirm")
        no = self.native_press(client, key_event, "Return", "enter")
        self.assertIsNone(no.get("close_dialog"))
        self.assertTrue(no["window_open"])

        self.native_close_request(client)
        prompt = self.ascii_frame(client, lambda f: f.get("close_dialog") == "confirm")
        self.assertEqual(prompt["state"], picked["state"])
        no = self.native_press(client, key_event, "Escape", "escape")
        self.assertIsNone(no.get("close_dialog"))
        self.assertTrue(no["window_open"])

        self.native_close_request(client)
        self.ascii_frame(client, lambda f: f.get("close_dialog") == "confirm")
        self.native_text(client, "y")
        self.assertEqual(client.child.wait(timeout=15), 0)
        self.game.stop(save=False)
        self.game = self.server(spectator=False)
        _, reopened = self.ascii()
        self.assertDisclosedStateEqual(reopened["state"], picked["state"])
        self.assertEqual(reopened["history"], picked["history"])
        data = capture.read_bytes()
        self.assertTrue(data.startswith(b"P6\n1200 800\n255\n"))
        pixels = data.split(b"\n", 3)[3]
        self.assertEqual(len(pixels), 1200 * 800 * 3)
        self.assertGreater(len(set(pixels)), 8)


    def test_native_save_failure_keeps_window_open_for_retry(self):
        self.game.stop()
        self.game = self.server("--save-target-ms", 3600000, "--save-max-ms", 7200000,
                                spectator=False)
        client = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        self.ascii_frame(client, lambda f: f["has_control"] and not f["busy"])
        native = self.native_keys(client)
        native("comma", True)
        picked = self.ascii_frame(client, lambda f: not f["busy"]
                                  and f["state"]["observation"]["tick"] == "50"
                                  and f["observation_current"])
        native("comma", False)
        self.assertIn("token", str(picked["state"]["observation"]["inventory"]))
        self.native_close_request(client)
        self.ascii_frame(client, lambda f: f.get("close_dialog") == "confirm")
        with sqlite3.connect(self.save) as db:
            db.execute("BEGIN EXCLUSIVE")
            self.native_text(client, "y")
            failed = self.ascii_frame(client, lambda f: f.get("close_dialog") == "failed")
            self.assertTrue(failed["window_open"])
            self.assertTrue(failed["connected"])
            self.assertRegex(failed["close_error"].lower(), "save failed|database is locked")
            self.assertEqual(failed["state"], picked["state"])
            db.rollback()
        self.native_text(client, "y")
        self.assertEqual(client.child.wait(timeout=15), 0)
        self.game.stop(save=False)
        self.game = self.server(spectator=False)
        _, reopened = self.ascii()
        self.assertDisclosedStateEqual(reopened["state"], picked["state"])
        self.assertEqual(reopened["history"], picked["history"])


    def test_native_close_after_disconnect_requires_separate_consent(self):
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        self.ascii_frame(window, lambda f: f["connected"] and not f["busy"])
        key = self.native_keys(window)
        self.native_close_request(window)
        self.ascii_frame(window, lambda f: f.get("close_dialog") == "confirm")
        self.game.stop(save=False)
        self.ascii_frame(window, lambda f: not f["connected"] and f.get("close_dialog") == "confirm")
        self.native_text(window, "y")
        refused = self.ascii_frame(window, lambda f: f.get("close_dialog") == "failed")
        self.assertTrue(refused["window_open"])
        self.assertIn("not connected", refused["close_error"])
        self.assertIsNone(self.native_press(window, key, "Escape", "escape").get("close_dialog"))
        self.native_close_request(window)
        self.ascii_frame(window, lambda f: f.get("close_dialog") == "confirm_without_save")
        self.native_text(window, "y")
        self.assertEqual(window.child.wait(timeout=15), 0)


class AsciiHudPickupProcesses(RogueScoreCases, ProcessTestCase):
    """Real-window checks for the HUD, pickup, and Rogue score screens."""

    graphical = True

    def assert_displayed_status(self, frame, gold):
        """Check the fitted rows passed to the real renderer, not the raw model text."""
        rows = frame["rendered_status_lines"]
        self.assertEqual(len(rows), 3)
        self.assertTrue(all(len(row) <= 72 for row in rows), rows)
        observation = frame["state"]["observation"]
        combat = observation["combat"]
        stats = combat["own_stats"]
        attributes = stats["attributes"]
        labels = {"strength": "Str", "speed": "Spd", "intellect": "Int",
                  "willpower": "Wil", "awareness": "Awr", "presence": "Pre"}
        for attribute, label in labels.items():
            self.assertIn(f"{label}:{attributes[attribute]}", rows[0].split())
        self.assertIn(f"HD:{stats['hit_dice']['total']}", rows[0].split())
        fields = " ".join(rows[1:]).split()
        self.assertIn(f"HP:{combat['hp']}({combat['max_hp']})", fields)
        self.assertIn(f"Gold:{gold}", fields)
        resources = {pool["resource"]["id"]: pool for pool in stats["resources"]}
        for resource, label in {"stamina": "Stm", "focus": "Foc", "mana": "Mana"}.items():
            pool = resources[resource]
            expected = f"{label}:{pool['balance']}/{pool['maximum']}"
            if pool["reserved"]:
                expected += f"[-{pool['reserved']}]"
            self.assertIn(expected, fields)

    def test_native_single_stack_pickup_updates_typed_gold_and_fitted_resource_hud(self):
        # Ordinary validated content supplies real personal stats and item capabilities.
        # Keep the original native token test and its two-room assumptions unchanged.
        package = self.directory / "ascii-hud-pickup"
        shutil.copytree(ROOT / "scenarios/tests/interactions", package)
        manifest_path = package / "scenario.toml"
        manifest = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        manifest["id"] = "ascii-hud-pickup"
        manifest["characters"][0]["turn_ticks"] = 100
        manifest["archetypes"]["hud_tender"] = {
            "identity": "item.coin.unusual-tender", "name": "unusual tender", "class": "coin", "stackable": True,
            "currency": "gold"}
        manifest["archetypes"]["hud_decoy"] = {
            "identity": "item.coin.ordinary-disc", "name": "gold coin", "class": "coin", "stackable": True}
        manifest_path.write_text(toml_source(manifest), encoding="utf-8", newline="\n")
        region_path = package / "regions/1.toml"
        region = tomllib.loads(region_path.read_text(encoding="utf-8"))
        region["items"] = [
            {"id": 10, "at": [1, 1, 0], "archetype": "hud_tender", "quantity": 7},
            {"id": 11, "at": [1, 1, 0], "archetype": "hud_decoy", "quantity": 11,
             "carried_by": 1}]
        region_path.write_text(toml_source(region), encoding="utf-8", newline="\n")
        validated = subprocess.run(
            [self.bin / ("tor-scenario" + self.suffix), "validate", package],
            capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        self.server(scenario=package)
        observer, _ = self.client(SPECTATOR_TOKEN)
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        initial = self.ascii_frame(window, lambda frame: frame["has_control"] and not frame["busy"])
        self.assertTrue(initial["window_open"])
        before = initial["state"]["observation"]
        self.assertEqual(len(before["ground_items"]), 1)
        ground = before["ground_items"][0]
        self.assertTrue(ground["reachable"])
        tender = ground["item"]
        self.assertEqual((tender["name"], tender["known_currency"], u64(tender["quantity"])),
                         ("unusual tender", "gold", 7))
        self.assertEqual(len(before["inventory"]), 1)
        decoy = before["inventory"][0]
        self.assertEqual((decoy["name"], decoy["known_currency"], u64(decoy["quantity"])),
                         ("gold coin", None, 11))
        self.assert_displayed_status(initial, gold=0)

        native = self.native_keys(window)
        picked = self.native_press(window, native, "comma", "pickup", wait_for_ready=True)
        self.assertTrue(picked["window_open"])
        self.assertFalse(picked["busy"])
        self.assertFalse(picked["screen"]["pickup"], "one stack must not open a picker")
        after = picked["state"]["observation"]
        self.assertEqual(after["ground_items"], [])
        self.assertEqual(len(after["inventory"]), 2)
        carried = next(item for item in after["inventory"] if item["id"] == tender["id"])
        self.assertEqual((carried["known_currency"], u64(carried["quantity"])), ("gold", 7))
        self.assertEqual(next(item for item in after["inventory"] if item["id"] == decoy["id"]),
                         decoy)
        self.assertEqual(u64(after["tick"]) - u64(before["tick"]), 50,
                         "one ordinary take costs half of the authored 100-tick turn")
        self.assertEqual(picked["intentions"], [])
        self.assert_displayed_status(picked, gold=7)
        actions = [entry["content"] for entry in picked["history"]
                   if entry["content"]["type"] == "action"]
        self.assertEqual(len(actions), 1)
        self.assertEqual(actions[0]["action"],
                         {"type": "take", "item": tender["id"], "quantity": None})
        self.assertEqual(actions[0]["event"],
                         {"type": "taken", "item": tender["id"],
                          "result": carried["id"], "quantity": "7"})
        authoritative = self.request(observer, {"type": "snapshot"})["state"]
        self.assertSpectatorStateEqual(authoritative, picked["state"])

        # The acknowledged native release plus durable admission count catches repeats.
        self.flush_save()
        from checkpoint_payload import read_records
        with sqlite3.connect(self.save) as db:
            records = read_records(db)
        admissions = [record for record in records
                      if record["entry"]["content"]["type"] == "intention_admitted"]
        self.assertEqual(len(admissions), 1, "one native g must admit exactly one take")
        self.assertEqual(admissions[0]["receipt"]["command"]["action"],
                         {"type": "take", "item": 10, "quantity": None})


class DetectionChartAsciiProcesses(ProcessTestCase):
    """Actual native presentation; automation input is not an OS-key claim."""
    graphical = True

    def chart_snapshot(self, owner):
        frame = self.request(owner, {"type": "snapshot"})
        self.assertIsNone(frame["error"])
        return frame

    def chart_settle(self, owner, peer):
        for _ in range(24):
            current = self.chart_snapshot(owner)
            observed = current["state"]["observation"]
            combat = observed["combat"]
            if (observed["ready"] and not current["intentions"]
                    and combat["preparation_remaining"] is None
                    and int(combat["recovery_remaining"]) == 0):
                return current
            partner = self.chart_snapshot(peer)
            if partner["readiness"]["admission"] and partner["state"]["observation"]["ready"]:
                self.assertIsNone(self.act(peer, {"type": "wait"})["error"])
        self.fail("Paid detection did not settle at the fixture decision boundary: " + repr(current))

    def chart_completed_frame(self, window, frame, phrase):
        def complete(value):
            return (value["window_open"] and not value["busy"]
                    and value["screen"]["charts"]
                    and phrase in "\n".join(value.get("chart_rows") or [])
                    and "Loading the complete chart" not in "\n".join(value.get("chart_rows") or []))
        return frame if complete(frame) else self.ascii_frame(window, complete)

    def chart_capture(self, path):
        from process_harness import read_capture
        data = read_capture(path)
        magic, dimensions, maximum, pixels = data.split(b"\n", 3)
        self.assertEqual((magic, maximum), (b"P6", b"255"))
        width, height = map(int, dimensions.split())
        self.assertGreater(width, 0)
        self.assertGreater(height, 0)
        self.assertEqual(len(pixels), width * height * 3)
        self.assertGreater(len(set(pixels)), 8, "capture must contain rendered native content")
        return data

    def chart_wire_pages(self, relay, kind):
        import detection_process_package as detection
        with relay.chart_lock:
            replies = [message for message in relay.chart_replies if message["page"]["kind"] == kind]
            self.assertTrue(replies, "the selected native chart must have actual replies")
            boundary = replies[-1]["page"]
            initials = [message for message in relay.chart_requests
                        if message["request"]["query"]["cursor"] is None
                        and all(message["request"]["query"][key] == boundary[key]
                                for key in ("context", "branch", "base", "chart"))]
            self.assertTrue(initials, "native replies require an actual initial request")
            initial = json.loads(json.dumps(initials[-1]))
        # A modal refresh can reuse its token/base. Select its exact latest
        # initial request, then require every real cursor-linked continuation.
        # The shared selector rejects duplicates, omission, reordering and base
        # changes; neither pages nor equal occurrence rows are deduplicated.
        query = initial["request"]["query"]
        exchange = relay.stream(query, initial["request_id"])
        self.assertGreaterEqual(len(exchange["pages"]), 2,
                                "complete native UI must hydrate genuine wire continuations")
        pages = [reply["page"] for reply in exchange["pages"]]
        return [record for record in detection.validate_pages(pages, query) if record["record"] == "row"]

    def test_paid_mapping_read_refreshes_the_hydrated_native_view_and_survives_restart(self):
        import time

        import detection_process_package as detection
        from discovery_package import write_package
        from process_harness import read_capture
        from stream_relay import StreamRelay

        data = detection.fixture(mapping=True)
        data["regions"][0]["actors"] = []  # no unrelated actor can stall the paid read
        # The mapped-only target really has loot. A floor tile returned with
        # no ground items must mean no disclosure, not an empty fixture.
        data["regions"][0]["items"].append({
            "id": 4000, "at": [31, 14, 0], "archetype": "rogue.ration", "quantity": 1,
        })
        package = write_package(self, data, "live-mapping-viewport")
        self.game = self.server("--checkpoint-interval", 1, scenario=package)
        traffic = []
        relay = StreamRelay(self.address, on_server_message=traffic.append)
        self.addCleanup(relay.close)
        capture = self.directory / "live-mapped-viewport.ppm"
        window = self.launch("tor-client-ascii", ["--connect", relay.address, "--automation", "--capture", capture])

        def view(frame):
            return frame["state"]["observation"]

        def full_map(messages, start=0):
            deadline = time.monotonic() + 12
            while time.monotonic() < deadline:
                pages = [m["page"] for m in messages[start:] if m.get("type") == "map_page"]
                if pages and pages[-1]["complete"] and pages[-1]["next"] is None:
                    return pages
                time.sleep(0.02)
            self.fail("expected a completed ordinary map transfer")

        def native_tile(frame, at):
            return next((tile for tile in frame["map_tiles"] if tile["position"] == at), None)

        def read_scroll(window, frame, tick):
            # The fixture's mapping stack has two doses; other scrolls have five.
            item, = [i for i in view(frame)["inventory"] if i["class"] == "scroll" and i["quantity"] == ("2" if tick == 0 else "1")]
            picker = self.key(window, "read")
            target, = [index for index, row in enumerate(picker["item_rows"]) if item["name"] in row]
            for _ in range(target):
                self.key(window, "down")
            read = self.key(window, "enter", wait_for_admission=True)
            if int(view(read)["tick"]) <= tick:
                read = self.ascii_frame(window, lambda f: f["state"] and not f["busy"] and int(view(f)["tick"]) > tick)
            return read

        ready = self.ascii_frame(window, lambda f: f["state"] and f["can_admit_intention"] and not f["busy"])
        initial_wire = full_map(traffic)
        initial = self.key(window, "inventory")
        self.key(window, "escape")
        origin = view(ready)["position"]
        self.assertEqual(origin, {"x": 0, "y": 0, "z": 0})
        # Authored floor-side anchor on the east wall: absolute (31, 14, 0),
        # relative to player (2, 2, 0). It is in the viewport but beyond sight.
        target = {"x": 29, "y": 12, "z": 0}
        self.assertIsNone(native_tile(initial, target))
        self.assertFalse(any(c["position"] == target for p in initial_wire for c in p["cells"]))
        cut = len(traffic)
        read = read_scroll(window, initial, 0)
        self.assertEqual(view(read)["position"], origin)
        self.assertEqual(int(view(read)["tick"]), 100)
        self.assertTrue(detection.summary(read, "mapping")["chart"])
        wire = full_map(traffic, cut)
        mapped, = [c for p in wire for c in p["cells"] if c["position"] == target]
        # The wire omits a cell's default (empty) items and trap.
        self.assertEqual(mapped.get("ground_items", []), [])
        self.assertIsNone(mapped.get("trap"))
        if native_tile(read, target) is None:
            read = self.ascii_frame(window, lambda f: f["state"] and native_tile(f, target) is not None)
        tile = native_tile(read, target)
        self.assertTrue(tile["remembered"])
        self.assertEqual(tile["glyph"], ".")
        self.assertFalse(any(c["position"] == target for c in view(read)["visible_cells"]))
        pixels = read_capture(capture).split(b"\n", 3)[3]
        cx, cy = tile["center"]
        self.assertTrue(any(
            pixels[(y * 1200 + x) * 3:(y * 1200 + x) * 3 + 3] == b"bbb"
            for y in range(cy - 8, cy + 8) for x in range(cx - 8, cx + 8)
        ), "remembered terrain must render in the real presented framebuffer")

        self.flush_save()
        window.stop()
        self.game.stop(save=False)
        self.game = self.server("--checkpoint-interval", 1, scenario=package, seed=None)
        fresh = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"])
        restored = self.ascii_frame(fresh, lambda f: f["state"] and not f["busy"]
                                    and f["can_admit_intention"] and native_tile(f, target) is not None)
        self.assertTrue(native_tile(restored, target)["remembered"])
        self.assertEqual(view(restored)["position"], origin)
        repeated = read_scroll(fresh, restored, 100)
        if "no new terrain" not in repeated["messages"]["turn"]:
            repeated = self.ascii_frame(fresh, lambda f: "no new terrain" in f["messages"]["turn"])
        self.assertEqual(view(repeated)["position"], origin)
        self.assertTrue(native_tile(repeated, target)["remembered"])

    def test_paid_saved_map_joins_panels_only_after_ordinary_portal_discovery(self):
        import detection_process_package as detection
        from discovery_package import write_package

        data = detection.fixture(mapping=True)
        near = data["regions"][0]
        near["actors"] = []
        near["items"] = [item for item in near["items"] if item["id"] == 34]
        near["items"][0].pop("carried_by")
        near["portals"] = [
            {"at": [31, 2, 0], "direction": "east", "to": "2/landing",
             "kind": "portal", "rotation": 0, "height": 2},
        ]
        data["regions"].append({
            "id": 2, "name": "Far fixture chamber", "size": [8, 8, 2],
            "chamber": True, "lit": True, "gravity": [0, 0, -1],
            "anchors": {"landing": [0, 2, 0]},
        })
        scope = data["manifest"]["spatial_scopes"]["study"]
        scope["members"].append(2)
        scope["rooms"]["2"] = [{"region": 2, "min": [0, 0, 0], "max": [7, 7, 1]}]
        scope["mapping"]["room_frames"].append({"room": 2, "region": 2, "up": "up"})
        package = write_package(self, data, "unseen-mapping-portal")
        server = self.server("--checkpoint-interval", 1, scenario=package)
        owner, initial = self.client(actor=1)
        scroll, = [row["item"] for row in initial["state"]["observation"]["ground_items"]
                   if row["item"]["class"] == "scroll"]
        self.assertFalse(scroll["identified"])
        self.assertIsNone(self.act(owner, {"type": "take", "item": scroll["id"], "quantity": None})["error"])
        ready = self.chart_snapshot(owner)
        inventory, = [item for item in ready["state"]["observation"]["inventory"]
                      if item["class"] == "scroll"]
        tick = int(ready["state"]["observation"]["tick"])
        self.assertIsNone(self.act(owner, {"type": "read", "item": inventory["id"]})["error"])
        mapped = self.chart_snapshot(owner)
        self.assertEqual(int(mapped["state"]["observation"]["tick"]) - tick, 100)
        acquired_at = detection.summary(mapped, "mapping")["acquired_at"]

        def capture_mapping(expected_count, expected_tick):
            relay = detection.ChartCaptureRelay(self.address)
            self.addCleanup(relay.close)
            window = self.launch("tor-client-ascii", [
                "--connect", relay.address, "--actor", "1", "--automation",
            ], token=SPECTATOR_TOKEN)
            initial = self.ascii_frame(window, lambda f: f["state"] and not f["busy"])
            self.assertEqual(initial["role"], "spectator")
            self.key(window, "charts")
            for _ in range(3):
                self.key(window, "down")
            shown = self.chart_completed_frame(window, self.key(window, "enter"), "Saved map 1/")
            self.assertEqual(shown["state"]["observation"]["tick"], expected_tick)
            self.assertEqual(detection.summary(shown, "mapping")["acquired_at"], acquired_at)
            self.assertIn("| Panel 1 |", shown["chart_rows"][0])
            other = self.key(window, "run_right")
            self.assertIn(f"| Panel {expected_count} |", other["chart_rows"][0])
            rows = self.chart_wire_pages(relay, "mapping")
            self.assertEqual(len({row["component"] for row in rows}), expected_count)
            window.stop(save=False)
            relay.close()
            return rows

        split = capture_mapping(2, mapped["state"]["observation"]["tick"])
        for _ in range(29):
            step = self.act(owner, {"type": "move", "direction": "east"})
            self.assertIsNone(step["error"])
        approached = self.chart_snapshot(owner)
        self.assertGreater(int(approached["state"]["observation"]["tick"]), tick + 100)
        before_save = approached["state"]["observation"]["tick"]
        joined = capture_mapping(1, before_save)
        self.assertEqual(len(joined), len(split), "ordinary discovery changes layout, not surveyed marks")
        saved = detection.raw_checkpoint(self, owner)
        owner.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        self.assertEqual(capture_mapping(1, before_save), joined)
        self.assertEqual(detection.raw_checkpoint(self), saved, "viewing or reopening must not rewrite the survey")

    def test_native_saved_floor_picker_switches_two_surveys_after_restart(self):
        import detection_process_package as detection
        from discovery_package import write_package
        from stream_relay import StreamRelay

        data = detection.fixture(mapping=True)
        near = data["regions"][0]
        near.update(name="Lower Halls", actors=[], anchors={"start": [30, 2, 0]})
        mapping_scroll, = [item for item in near["items"] if item["id"] == 34]
        mapping_scroll["at"] = [30, 2, 0]
        near["items"] = [mapping_scroll]
        near["portals"] = [{
            "at": [31, 2, 0], "direction": "east", "to": "2/landing",
            "kind": "portal", "rotation": 0, "height": 2,
        }]
        data["regions"].append({
            "id": 2, "name": "Lower Halls", "size": [8, 8, 2],
            "chamber": True, "lit": True, "gravity": [0, 0, -1],
            "anchors": {"landing": [0, 2, 0]},
        })
        data["manifest"]["spatial_scopes"]["lower"] = {
            "members": [2], "rooms": {"2": [{"region": 2, "min": [0, 0, 0],
                                           "max": [7, 7, 1]}]},
            "passages": [], "doorways": [],
            "mapping": {"room_frames": [{"room": 2, "region": 2, "up": "up"}]},
        }
        package = write_package(self, data, "two-native-saved-floors")
        server = self.server("--checkpoint-interval", 1, scenario=package)
        owner, _ = self.client(actor=1)

        def acquire():
            frame = self.chart_snapshot(owner)
            scroll, = [i for i in frame["state"]["observation"]["inventory"] if i["class"] == "scroll"]
            self.assertIsNone(self.act(owner, {"type": "read", "item": scroll["id"]})["error"])
            return detection.summary(self.chart_snapshot(owner), "mapping")["acquired_at"]

        first = acquire()
        for _ in range(2):
            self.assertIsNone(self.act(owner, {"type": "move", "direction": "east"})["error"])
        second = acquire()
        self.assertGreater(int(second), int(first))
        saved = detection.raw_checkpoint(self, owner)
        owner.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)

        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)
        traffic = []
        relay = StreamRelay(self.address, on_server_message=traffic.append)
        self.addCleanup(relay.close)
        native = self.launch("tor-client-ascii", [
            "--connect", relay.address, "--actor", "1", "--automation",
        ], token=SPECTATOR_TOKEN)
        initial = self.ascii_frame(native, lambda f: f["state"] and not f["busy"])

        def catalog():
            for _ in range(4):
                self.key(native, "down")
            return self.chart_completed_frame(native, self.key(native, "enter"), f"captured at tick {first}")

        self.key(native, "charts")
        listed = catalog()
        self.assertTrue(any(f"captured at tick {second}" in line for line in listed["chart_rows"]))
        self.key(native, "down")
        earlier = self.chart_completed_frame(native, self.key(native, "enter"), "Saved map 1/")
        self.assertTrue(any(f"captured at tick {first}." in line for line in earlier["chart_rows"]))
        self.assertFalse(any("@" in line for line in earlier["chart_rows"]))
        upper = self.key(native, "ascend")
        self.assertNotEqual(earlier["chart_rows"][0], upper["chart_rows"][0])
        self.assertEqual(self.key(native, "descend")["chart_rows"][0], earlier["chart_rows"][0])
        self.key(native, "tab")
        catalog()
        newest = self.chart_completed_frame(native, self.key(native, "enter"), "Saved map 1/")
        self.assertTrue(any(f"captured at tick {second}." in line for line in newest["chart_rows"]))
        self.assertNotEqual(earlier["chart_rows"][0], newest["chart_rows"][0])
        self.assertTrue(any(
            "@" in line and "known location" not in line
            for line in newest["chart_rows"]
        ), "current known location must draw in the map itself")
        self.assertEqual(newest["state"], initial["state"])
        self.assertEqual(newest["history"], initial["history"])
        self.assertEqual(detection.raw_checkpoint(self), saved)
        catalogs = [m for m in traffic if m.get("type") == "saved_mappings"]
        self.assertEqual(len(catalogs), 1, "reopening the list should reuse the current picture's catalog")
        advertised = catalogs[0]["catalog"]["entries"]
        self.assertEqual([entry["acquired_at"] for entry in advertised], [second, first])
        pages = [m["page"] for m in traffic if m.get("type") == "chart_page"]
        self.assertEqual({page["chart"] for page in pages}, {entry["chart"] for entry in advertised})
        for page in pages:
            if page["acquired_at"] == second:
                self.assertEqual(page["player"], {"component": "0", "position": ["0", "2", "0"]})
            else:
                self.assertNotIn("player", page, "an older floor is not the current position")
        native.stop(save=False)

    def test_source_free_food_and_mapping_chart_modal_pages_capture_and_never_submit_actions(self):
        import detection_process_package as detection
        package = detection.prepare(self, paging=True, mapping=True)
        server = self.server("--checkpoint-interval", 1, scenario=package)
        owner, initial = self.client(actor=1)
        peer, _ = self.client(actor=2)
        initial = detection.acquire_doses(self, owner, peer, initial, self.chart_settle,
                                          mapping=True)
        doses = detection.initial_doses(self, initial)
        before = self.chart_snapshot(owner)
        self.assertIsNone(self.act(owner, {"type": "read", "item": doses["food"]})["error"])
        detected = self.chart_settle(owner, peer)
        self.assertEqual(int(detected["state"]["observation"]["tick"])
                         - int(before["state"]["observation"]["tick"]), 100)
        self.assertEqual(detected["state"]["observation"]["ground_items"], [],
                         "513 distinct food cells must be genuinely outside ordinary sight")
        food_scroll, = [item for item in detected["state"]["observation"]["inventory"]
                        if item["id"] == doses["food"]]
        self.assertEqual((food_scroll["class"], food_scroll["quantity"], food_scroll["identified"]),
                         ("scroll", "4", True), "Food detection is an ordinary paid Read")
        scroll, = [item for item in detected["state"]["observation"]["inventory"]
                   if item["class"] == "scroll" and item["quantity"] == "2"]
        self.assertFalse(scroll["identified"])
        self.assertIsNone(self.act(owner, {"type": "read", "item": scroll["id"]})["error"])
        mapped = self.chart_settle(owner, peer)
        self.assertEqual(int(mapped["state"]["observation"]["tick"])
                         - int(detected["state"]["observation"]["tick"]), 100)
        remaining, = [item for item in mapped["state"]["observation"]["inventory"]
                      if item["id"] == scroll["id"]]
        self.assertEqual((remaining["quantity"], remaining["identified"]), ("1", True))
        for kind in ("food", "mapping"):
            summary = detection.summary(mapped, kind)
            self.assertEqual((summary["status"], summary["mode"]), ("available", "historical"))
        saved = detection.raw_checkpoint(self, owner)
        owner.stop()
        peer.stop()
        server.stop(save=False)
        shutil.rmtree(package)
        self.assertFalse(package.exists(), "native witness must reopen without authored package")
        self.server("--checkpoint-interval", 1, scenario=ROOT / "scenarios/two-room", seed=None)

        relay = detection.ChartCaptureRelay(self.address)
        self.addCleanup(relay.close)
        capture = self.directory / "detection-chart-modal.ppm"
        window = self.launch("tor-client-ascii", ["--connect", relay.address, "--actor", "1",
                             "--automation", "--capture", capture], token=SPECTATOR_TOKEN)
        initial = self.ascii_frame(window, lambda frame: frame.get("state") and not frame["busy"]
            and any(frame["map_hydration"][flag] for flag in ("complete", "failed", "limited")))
        self.assertTrue(initial["map_hydration"]["complete"], initial["map_hydration"])
        self.assertFalse(initial["map_hydration"]["failed"] or initial["map_hydration"]["limited"])
        self.assertTrue(initial["window_open"])
        self.assertEqual(initial["role"], "spectator")
        self.assertFalse(initial["has_control"])
        baseline = self.chart_capture(capture)
        opened = self.key(window, "charts")
        self.assertTrue(opened["screen"]["charts"])
        self.assertEqual(opened["state"], initial["state"])
        self.key(window, "down")  # canonical Monsters, Food, Magic, Mapping order
        food = self.chart_completed_frame(window, self.key(window, "enter"), "Occurrences 1–20 of 513")
        self.assertIn("Food detection: historical, available", "\n".join(food["chart_rows"]))
        self.assertEqual(sum(line.startswith("Panel 1 at") for line in food["chart_rows"]), 20)
        self.assertNotEqual(self.chart_capture(capture), baseline, "native modal must change actual pixels")
        food_rows = self.chart_wire_pages(relay, "food")
        self.assertEqual(len(food_rows), 513)
        self.assertEqual(len({tuple(row["position"]) for row in food_rows}), 513)
        later = self.key(window, "recent_history")
        self.assertIn("Occurrences 21–40 of 513", "\n".join(later["chart_rows"]))
        previous = self.key(window, "older_history")
        self.assertIn("Occurrences 1–20 of 513", "\n".join(previous["chart_rows"]))
        for key in ("descend", "ascend", "attack", "pickup", "wait", "right"):
            ignored = self.key(window, key)
            self.assertTrue(ignored["screen"]["charts"])
            self.assertEqual(ignored["state"], initial["state"])
            self.assertEqual(ignored["history"], initial["history"])
            self.assertEqual(ignored["map_tiles"], initial["map_tiles"])

        self.key(window, "tab")
        for _ in range(3):
            self.key(window, "up")
        for _ in range(3):
            self.key(window, "down")
        mapping = self.chart_completed_frame(window, self.key(window, "enter"), "Occurrences 1–20 of 1024")
        text = "\n".join(mapping["chart_rows"])
        self.assertIn("Mapping: historical, available", text)
        self.assertIn("wall face (normal", text)
        self.assertEqual(mapping["chart_rows"][0], "Saved map 1/8 | Panel 1 | Height 0")
        grid = [line for line in mapping["chart_rows"] if len(line) == 64 and "#" in line]
        self.assertEqual(len(grid), 34, "both faces of the entire room must fit at each height")
        self.assertEqual(grid[0].strip(), "#" * 32)
        self.assertEqual(grid[-1].strip(), "#" * 32)
        self.assertEqual(grid[1].strip(), "#" + " " * 32 + "#")
        next_view = self.key(window, "right")
        self.assertEqual(next_view["chart_rows"][0], "Saved map 2/8 | Panel 1 | Height 1")
        self.assertEqual(next_view["state"], initial["state"])
        previous_view = self.key(window, "left")
        self.assertEqual(previous_view["chart_rows"], mapping["chart_rows"])
        higher = self.key(window, "ascend")
        self.assertEqual(higher["chart_rows"], next_view["chart_rows"])
        self.assertEqual(higher["state"], initial["state"])
        unchanged_panel = self.key(window, "run_right")
        self.assertEqual(unchanged_panel["chart_rows"], higher["chart_rows"])
        lower = self.key(window, "descend")
        self.assertEqual(lower["chart_rows"], mapping["chart_rows"])
        self.assertEqual(lower["history"], initial["history"])
        self.assertEqual(mapping["state"], initial["state"])
        self.assertEqual(mapping["map_tiles"], initial["map_tiles"], "opening a historical chart must not mutate map memory")
        self.assertNotEqual(self.chart_capture(capture), baseline)
        mapping_rows = self.chart_wire_pages(relay, "mapping")
        self.assertEqual(len(mapping_rows), 1024, "32x32x8 room: eight heights of four side walls only")
        self.assertTrue(all(row["mark"]["fact"]["kind"] == "wall_face"
                            and row["mark"]["fact"]["normal"][2] == 0 for row in mapping_rows))
        closed = self.key(window, "escape")
        self.assertFalse(closed["screen"]["charts"])
        self.assertIsNone(closed["chart_rows"])
        self.assertTrue(closed["connected"] and closed["window_open"])
        self.assertEqual(closed["state"], initial["state"])
        inventory = self.key(window, "inventory")
        self.assertTrue(inventory["screen"]["inventory"], "ordinary local controls return after chart cancellation")
        self.assertEqual(inventory["state"], initial["state"])
        self.assertEqual(detection.raw_checkpoint(self), saved,
                         "native chart requests, paging, blocked action keys and closing are pure reads")



if __name__ == "__main__":
    unittest.main()
