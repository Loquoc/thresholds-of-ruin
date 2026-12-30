"""Ordered strike disclosure and input through real, normally validated clients."""
from scalar_wire import u64
import json
import shutil
import sqlite3
import struct
import threading
import unittest
from contextlib import closing
from unittest.mock import Mock, patch

from checkpoint_payload import read_records
from process_harness import ProcessTestCase, ROOT, SPECTATOR_TOKEN, underfoot
from strike_sequence_package import sequence_package
from rogue_test_support import disclosed_frames, ordered_combat_events
from stream_relay import StreamRelay, exact


class ContinuationRetryRelay(StreamRelay):
    """Retain one real client continuation frame and replay its exact wire identity."""
    def __init__(self, upstream):
        self._send_lock = threading.Lock()
        self._captured = threading.Event()
        self._retry_frame = None
        self.retry_request_id = None
        super().__init__(upstream)

    def forward(self, source, target):
        try:
            header = bytearray()
            while not header.endswith(b"\r\n\r\n"):
                header.extend(exact(source, 1))
                if len(header) > 65536:
                    raise ValueError("Oversized client handshake")
            with self._send_lock:
                target.sendall(header)
            while True:
                prefix = exact(source, 2)
                length = prefix[1] & 127
                extra = b""
                if length in (126, 127):
                    extra = exact(source, 2 if length == 126 else 8)
                    length = struct.unpack("!H" if length == 126 else "!Q", extra)[0]
                if length > 16 * 1024 * 1024:
                    raise ValueError("Oversized test client frame")
                if not prefix[1] & 128:
                    raise ValueError("Unmasked client frame")
                mask = exact(source, 4)
                payload = exact(source, length)
                frame = prefix + extra + mask + payload
                if prefix[0] == 0x81 and self._retry_frame is None:
                    message = json.loads(bytes(value ^ mask[index % 4] for index, value in enumerate(payload)))
                    request = message.get("request") or {}
                    command = request.get("command") or {}
                    if request.get("type") == "command" and command.get("type") == "resume_intention":
                        self._retry_frame = frame
                        self.retry_request_id = message["request_id"]
                        self._captured.set()
                with self._send_lock:
                    target.sendall(frame)
        except (EOFError, OSError):
            pass
        except Exception as error:
            self.errors.append(error)
        finally:
            self.close_sockets()

    def retry_continuation(self):
        if not self._captured.wait(15):
            raise AssertionError("No actual headless continuation frame was captured")
        with self._send_lock:
            self._server_socket.sendall(self._retry_frame)


def combat(frame):
    return frame["state"]["observation"]["combat"]


def event(frame, ordinal, *, outcome=None):
    return next((value for value in combat(frame)["events"] if value["type"] == "ability"
        and value["ability"]["id"] == "triple_strike" and value["strike"] == ordinal
        and (outcome is None or value["outcome"] == outcome)), None)


def outcome_event(frame, ordinal):
    return next((value for value in ordered_combat_events([frame])
                 if value["type"] == "ability" and value["ability"]["id"] == "triple_strike"
                 and value["strike"] == ordinal), None)


def prefix(frame):
    progress = combat(frame)["sequence"]
    return progress is not None and progress["completed"] == 1


class StrikeSequenceFixture(ProcessTestCase):
    def sequence_peer_wait(self, target):
        # The owner's lifecycle does not synchronize this independent socket.
        current = self.request(target, {"type": "snapshot"})
        self.assertIsNone(current["error"])
        self.assertTrue(current["state"]["observation"]["ready"])
        self.assertTrue(current["readiness"]["admission"])
        self.assertIsNone(self.act(target, {"type": "wait"})["error"])

    def settle_unavailable_follow_ups(self, player, initial, target, target_initial):
        sentinel = next(actor["id"] for actor in initial["state"]["observation"]["visible_actors"]
                        if actor["name"] == "Sequence sentinel")
        admitted = self.act(player, {"type": "use_ability", "id": "triple_strike",
            "invocation": {"aim": {"kind": "actor_target", "target": sentinel}, "weapon": {"kind": "default"}}})
        self.assertIsNone(admitted["error"])
        self.sequence_peer_wait(target)
        first = self.frame(player, prefix)
        self.assertEqual(combat(first)["sequence"]["completed"], 1)
        before = self.request(target, {"type": "snapshot"})
        self.assertEqual(u64(combat(before)["hp"]), u64(combat(target_initial)["hp"]) - 1)
        self.assertTrue(before["state"]["observation"]["ready"])
        retreat = self.act(target, {"type": "move", "direction": "east"})
        self.assertIsNone(retreat["error"])
        self.assertNotEqual(underfoot(retreat["state"])["key"], underfoot(before["state"])["key"])

        def later(frame):
            if not frame.get("state"):
                return False
            return event(frame, 1) is not None or any(
                cue["type"] == "strike_unavailable" and cue["strike"] == 1
                for cue in combat(frame)["events"]
            )

        follow_up = self.frame(player, later)
        self.assertIsNone(event(follow_up, 1), "an unattempted follow-up is not a resolved miss")
        self.assertEqual(u64(combat(self.request(target, {"type": "snapshot"}))["hp"]),
                         u64(combat(before)["hp"]))
        return follow_up

    def one_history_row(self, client, *, before=None, branch=None):
        request = {"type": "history", "before": before, "limit": 1}
        if branch is not None:
            request.update(type="history_branch", branch=branch)
        client.write(json.dumps({"type": "request", "request": request}))
        result = self.frame(client, lambda frame: (frame.get("message") or {}).get("type")
                            in {"history", "error"})["message"]
        self.frame(client, lambda frame: frame["type"] == "ready")
        return result


class StrikeSequenceProcesses(StrikeSequenceFixture):
    def resume_with_peer_wait(self, player, target, identity):
        def active(frame):
            self.assertIsNone(frame["error"])
            self.assertNotEqual((frame.get("message") or {}).get("type"), "error")
            self.assertFalse(combat(frame)["terminal"])
            self.assertEqual(len(frame["intentions"]), 1)
            pending, = frame["intentions"]
            self.assertEqual(pending["intention"], identity)
            self.assertIn(pending["phase"], ("queued", "started"))
            self.assertTrue(prefix(frame))
            return pending["phase"] == "started" and combat(frame)["preparation_active"]

        resumed = self.command(player, {"type": "resume_intention"})
        if not active(resumed):
            self.frame(player, active)
        self.sequence_peer_wait(target)

    def test_headless_saved_prefix_reconnect_resume_and_spectator_disclosure(self):
        package = sequence_package(self, autonomous=False)
        server = self.server(scenario=package)
        player, initial = self.client()
        target, target_initial = self.client(actor=2)
        sentinel = next(actor["id"] for actor in initial["state"]["observation"]["visible_actors"]
                        if actor["name"] == "Sequence sentinel")
        admitted = self.act(player, {"type": "use_ability", "id": "triple_strike", "invocation": {"aim": {"kind": "actor_target", "target": sentinel}, "weapon": {"kind": "default"}}})
        self.assertIsNone(admitted["error"])
        identity = admitted["intentions"][0]["intention"]
        self.sequence_peer_wait(target)
        first = self.frame(player, prefix)
        self.assertEqual(combat(first)["sequence"]["total"], 3)
        self.assertEqual(first["intentions"][0]["phase"], "started")
        boundary = self.request(player, {"type": "snapshot"})
        self.assertTrue(prefix(boundary))
        self.assertEqual(boundary["state"]["observation"]["tick"], "150")
        self.assertEqual(combat(boundary)["sequence"], {"completed": 1, "total": 3,
            "next_strike_remaining": "50", "cancel_recovery_remaining": "250"})
        # The two-cell-tall body cannot step above this two-cell-tall chamber.
        invalid = self.command(player, {"type": "cancel_intention", "step": "up"})
        self.assertIsNotNone(invalid["error"])
        for field in ("state", "intentions", "history"):
            self.assertEqual(invalid[field], boundary[field], "invalid escape must preserve the whole prefix")
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        server.stop(); player.stop(); target.stop()
        server = self.server(scenario=package, seed=None)
        upstream = self.address
        relay = ContinuationRetryRelay(upstream)
        self.addCleanup(relay.close)
        self.address = relay.address
        try:
            player, restored = self.client()
        finally:
            self.address = upstream
        target, _ = self.client(actor=2)
        self.assertTrue(prefix(restored))
        self.assertEqual(combat(restored)["sequence"], combat(boundary)["sequence"])
        self.assertFalse(combat(restored)["preparation_active"])
        self.assertEqual(restored["intentions"][0]["intention"], identity)
        self.assertEqual(restored["intentions"][0]["phase"], "paused")
        observer, watched = self.client(SPECTATOR_TOKEN)
        self.assertEqual(combat(watched)["sequence"], combat(restored)["sequence"])
        self.assertEqual(watched["readiness"]["cancel"], [])
        denied = self.command(observer, {"type": "cancel_intention", "step": "north_west"})
        self.assertEqual(denied["error"], "Spectator access is read-only")
        resumed = self.command(player, {"type": "resume_intention"})
        self.assertIsNone(resumed["error"])
        self.assertEqual(resumed["intentions"][0]["intention"], identity)
        acknowledgements = [json.loads(line).get("message") for line in player.transcript
                            if line.startswith("{")]
        acknowledgements = [message for message in acknowledgements if message
                            and message["type"] == "ack" and message["request_id"] == relay.retry_request_id]
        self.assertEqual(len(acknowledgements), 1)
        resume_receipt = acknowledgements[0]["receipt"]
        self.assertEqual(resume_receipt["type"], "immediate")
        self.assertEqual(resume_receipt["actor"], "1")
        self.assertEqual(resume_receipt["branch"], restored["branch"])
        self.assertIsNotNone(resume_receipt["entry_id"])
        self.assertNotEqual(resume_receipt["entry_id"], identity)
        started = self.frame(player, lambda frame: prefix(frame) and combat(frame)["preparation_active"])
        repeated = self.command(player, {"type": "resume_intention"})
        self.assertEqual(repeated["error"], "No suspended action to resume")
        self.assertEqual(repeated["state"], started["state"], "repeated input must not replay the paid prefix")
        saved = self.request(player, {"type": "save"})
        self.assertIsNone(saved["error"])
        relay.retry_continuation()
        retry = self.frame(player, lambda frame: (frame.get("message") or {}).get("type") == "ack"
            and frame["message"]["request_id"] == relay.retry_request_id)
        self.assertEqual(retry["message"]["receipt"], resume_receipt)
        self.assertEqual(retry["state"], saved["state"], "same wire request must not replay a strike")
        self.assertEqual(retry["intentions"], saved["intentions"])
        self.assertEqual(retry["intentions"][0]["intention"], identity)
        self.assertEqual(retry["history"], saved["history"])
        self.assertEqual(retry["cursor"], saved["cursor"])
        self.assertEqual(retry["message"]["context"]["cursor"], saved["cursor"])
        # The other ordinary controlled actor permits the remaining due strikes.
        self.sequence_peer_wait(target)
        # The peer's 150-tick Wait permits both remaining strikes (200 and
        # 300). Their ordered event/lifecycle frames retain the paid sequence;
        # a later demanded picture may already show its completion.
        second = self.frame(player, lambda frame: outcome_event(frame, 1) is not None)
        self.assertEqual(second["intentions"][0]["phase"], "started")
        if outcome_event(second, 2) is None:
            self.frame(player, lambda frame: outcome_event(frame, 2) is not None)
        resolved = self.frame(player, lambda frame: not frame["intentions"])
        finished = self.picture_after(player, resolved)
        self.assertIsNone(combat(finished)["sequence"])
        self.assertIsNone(finished["error"])
        target_final = self.request(target, {"type": "snapshot"})
        self.assertEqual(u64(combat(target_final)["hp"]), u64(combat(target_initial)["hp"]) - 3)
        # The resumed stream never presents strike zero a second time.
        ordinals = [value["strike"] for value in ordered_combat_events(disclosed_frames(player, 0))
                    if value["type"] == "ability" and value["ability"]["id"] == "triple_strike"]
        self.assertEqual(ordinals, [1, 2])

    def test_natural_source_saved_prefix_resumes_only_unpaid_strikes(self):
        package = sequence_package(self, autonomous=False, natural_source=True)
        server = self.server(scenario=package)
        player, initial = self.client()
        target, target_initial = self.client(actor=2)
        def stock(frame):
            return sum(int(item["quantity"]) for item in frame["state"]["observation"]["inventory"]
                       if (item["known_supply"] or {}).get("id") == "bandage")
        self.assertEqual(stock(initial), 2)
        sentinel = next(actor["id"] for actor in initial["state"]["observation"]["visible_actors"]
                        if actor["name"] == "Sequence sentinel")
        admitted = self.act(player, {"type": "use_ability", "id": "triple_strike",
            "invocation": {"aim": {"kind": "actor_target", "target": sentinel}, "weapon": {"kind": "default"}}})
        self.assertIsNone(admitted["error"])
        identity = admitted["intentions"][0]["intention"]
        self.sequence_peer_wait(target)
        boundary = self.frame(player, prefix)
        self.assertEqual(stock(boundary), 1, "first resolution spends one finite charge")
        self.assertEqual(u64(combat(self.request(target, {"type": "snapshot"}))["hp"]),
                         u64(combat(target_initial)["hp"]) - 6)
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        server.stop(); player.stop(); target.stop()
        # Saved compiled sources are sufficient even after original text is gone.
        import shutil
        import subprocess
        shutil.rmtree(package)
        fallback = self.directory / "unrelated-fallback"
        shutil.copytree(ROOT / "scenarios/two-room", fallback)
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", fallback],
                                   capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        server = self.server(scenario=fallback, seed=None)
        player, restored = self.client()
        target, _ = self.client(actor=2)
        self.assertEqual(combat(restored)["sequence"], combat(boundary)["sequence"])
        self.assertEqual(stock(restored), 1)
        self.assertEqual(restored["intentions"][0]["intention"], identity)
        observer, watched = self.client(SPECTATOR_TOKEN)
        self.assertEqual(combat(watched)["sequence"], combat(restored)["sequence"])
        self.resume_with_peer_wait(player, target, identity)
        self.frame(player, lambda frame: outcome_event(frame, 1) is not None)
        self.sequence_peer_wait(target)
        finished = self.frame(player, lambda frame: combat(frame)["sequence"] is None and not frame["intentions"])
        self.assertEqual(stock(finished), 1, "resumed riders and strikes do not repay the finite cost")
        self.assertEqual(u64(combat(self.request(target, {"type": "snapshot"}))["hp"]),
                         u64(combat(target_initial)["hp"]) - 18)

    def test_rewind_clears_client_prefix_and_rejects_old_escape_context(self):
        package = sequence_package(self, autonomous=False)
        self.server(scenario=package, wizard=True)
        player, initial = self.client()
        target, _ = self.client(actor=2)
        sentinel = next(actor["id"] for actor in initial["state"]["observation"]["visible_actors"]
                        if actor["name"] == "Sequence sentinel")
        self.act(player, {"type": "use_ability", "id": "triple_strike", "invocation": {"aim": {"kind": "actor_target", "target": sentinel}, "weapon": {"kind": "default"}}})
        self.sequence_peer_wait(target)
        self.frame(player, prefix)
        old = self.request(player, {"type": "snapshot"})
        identity = old["intentions"][0]["intention"]
        wizard = self.wizard()
        self.wizard_command(wizard, "rewind initial")
        reset = self.request(player, {"type": "snapshot"})
        self.assertIsNone(combat(reset)["sequence"])
        self.assertEqual(reset["intentions"], [])
        self.assertNotEqual(reset["branch"], old["branch"])
        denied = self.request(player, {"type": "command", "context": old["input_context"],
            "branch": old["branch"], "command": {"type": "cancel_intention", "intention": identity,
            "step": "north_west"}})
        self.assertIsNotNone(denied["error"])
        self.assertEqual(denied["state"], reset["state"])

    def test_real_text_presents_prefix_debt_and_executes_explicit_escape(self):
        package = sequence_package(self, autonomous=False)
        self.server(scenario=package)
        player, initial = self.client()
        target, _ = self.client(actor=2)
        sentinel = next(actor["id"] for actor in initial["state"]["observation"]["visible_actors"]
                        if actor["name"] == "Sequence sentinel")
        self.act(player, {"type": "use_ability", "id": "triple_strike", "invocation": {"aim": {"kind": "actor_target", "target": sentinel}, "weapon": {"kind": "default"}}})
        self.sequence_peer_wait(target)
        self.frame(player, prefix)
        self.request(player, {"type": "release_control"})
        text, welcome = self.adventure()
        self.assertIn("Sequence paused after strike 1 of 3", welcome)
        boundary = self.request(player, {"type": "snapshot"})
        debt = combat(boundary)["sequence"]["cancel_recovery_remaining"]
        self.assertIn(f"Cancel leaves {debt} ticks of recovery", welcome)
        before = underfoot(boundary["state"])["key"]
        result = self.say(text, "escape northwest")
        self.assertNotIn("not available", result)
        after = self.request(player, {"type": "snapshot"})
        self.assertIsNone(combat(after)["sequence"])
        self.assertNotEqual(underfoot(after["state"])["key"], before)
        self.assertGreaterEqual(int(combat(after)["recovery_remaining"]), int(debt))


    def test_later_out_of_reach_strike_does_not_become_a_miss(self):
        package = sequence_package(self, autonomous=False)
        self.server(scenario=package)
        player, initial = self.client()
        target, target_initial = self.client(actor=2)
        owner, player_welcome = self.text_client(observe=True)
        script, spectator_welcome = self.text_client(SPECTATOR_TOKEN, observe=True)
        adventure, _ = self.adventure(SPECTATOR_TOKEN)
        self.assertIn("Attached to actor 1.", player_welcome)
        self.assertNotIn("Spectator access is read-only.", player_welcome)
        self.assertIn("Attached to actor 1.", spectator_welcome)
        self.assertIn("Spectator access is read-only.", spectator_welcome)
        self.settle_unavailable_follow_ups(player, initial, target, target_initial)
        for client, suffix in ((owner, ": the target was out of reach."), (script, ".")):
            text = client.until(lambda line: f"couldn't complete strike 3{suffix}" in line)
            for strike in (2, 3):
                self.assertEqual(text.count(f"couldn't complete strike {strike}{suffix}"), 1, text)
            if client is script:
                self.assertNotIn("the target was out of reach", text)
        adventure.until(lambda line: "couldn't complete strike 2." in line)

    def test_unattempted_strike_in_history_after_journal_replay(self):
        self.check_history(checkpoint_interval=0)

    def test_unattempted_strike_in_history_after_checkpoint_reload(self):
        self.check_history(checkpoint_interval=1)

    def test_ai_turn_settles_unattempted_strikes_before_journal_replay(self):
        self.check_history(checkpoint_interval=0, autonomous_settler=True)

    def test_ai_turn_settles_unattempted_strikes_before_checkpoint_reload(self):
        self.check_history(checkpoint_interval=1, autonomous_settler=True)

    def check_history(self, *, checkpoint_interval, autonomous_settler=False):
        package = sequence_package(self, autonomous=False, autonomous_settler=autonomous_settler)
        server = self.server("--checkpoint-interval", checkpoint_interval, scenario=package)
        player, initial = self.client()
        peer, opening = self.client(actor=2)
        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        baseline = self.one_history_row(spectator)["page"]
        settled = self.settle_unavailable_follow_ups(player, initial, peer, opening)
        self.assertEqual(int(settled["message"]["update"]["cursor"]["tick"]), 338)
        self.flush_save(actor=1)
        with closing(sqlite3.connect(self.save.resolve().as_uri() + "?mode=ro", uri=True)) as db:
            records = read_records(db)
        settlement_start, settler = (188, 3) if autonomous_settler else (150, 2)
        settlements = [row for row in records
                       if (row["before_tick"], row["after_tick"]) == (settlement_start, 338)]
        self.assertEqual(len(settlements), 1)
        settling, = settlements
        entry = settling["entry"]
        self.assertEqual((entry["actor"], entry["content"]["type"]), (settler, "intention_started"))
        if autonomous_settler:
            self.assertEqual(entry["content"]["admission"], entry["id"])
            retreats = [row for row in records
                        if (row["before_tick"], row["after_tick"]) == (150, settlement_start)]
            retreat, = retreats
            self.assertEqual(retreat["entry"]["actor"], 2)
            self.assertEqual(retreat["entry"]["content"]["action"]["type"], "move")
            self.assertFalse(retreat.get("hooks", {}).get("committed_action_feedback"))
            peer_row = retreat["entry"]["id"]
        else:
            self.assertEqual(entry["content"]["action"]["type"], "move")
            peer_row = entry["id"]
        detail = settling["hooks"]["committed_action_feedback"]
        original = next(row["entry"]["content"]["intention"] for row in records
                        if row["entry"]["actor"] == 1 and row["entry"]["content"]["type"] == "intention_started")
        self.assertEqual(detail, [{"kind": "strike_unavailable", "actor": 1,
                                   "intention": original, "strike": ordinal,
                                   "reason": "melee_out_of_reach"} for ordinal in (1, 2)])
        phrases = [f"You couldn't complete strike {number}: the target was out of reach."
                   for number in (2, 3)]
        reasons = [{"kind": "strike_unavailable", "strike": strike, "reason": "melee_out_of_reach"}
                   for strike in (1, 2)]
        page = self.one_history_row(player)["page"]
        private, = page["entries"]
        self.assertEqual((private["id"], int(private["tick"]), private["facts"]),
                         (entry["id"], 338, reasons))
        self.assertEqual(page["older_before"], entry["id"])
        self.assertEqual(self.one_history_row(player, before=entry["id"])["type"], "history")
        spectator_page = self.one_history_row(spectator)["page"]
        self.assertEqual(spectator_page["older_before"], baseline["older_before"])
        self.assertFalse(any(row["id"] == entry["id"] for row in spectator_page["entries"]))
        self.assertEqual(self.one_history_row(spectator, before=entry["id"])["type"], "error")
        fellow, = self.one_history_row(peer)["page"]["entries"]
        self.assertEqual(fellow["id"], peer_row)
        self.assertNotIn("facts", fellow)
        player.stop(save=False)
        text, _ = self.text_client()
        live = text.command("history")
        for process in (text, peer, spectator, server):
            process.stop(save=False)
        with closing(sqlite3.connect(self.save.resolve().as_uri() + "?mode=ro", uri=True)) as db:
            self.assertEqual(bool(db.execute("SELECT count(*) FROM checkpoint").fetchone()[0]),
                             bool(checkpoint_interval))
        shutil.rmtree(package)
        self.server("--checkpoint-interval", checkpoint_interval, scenario=ROOT / "scenarios/two-room", seed=None)
        restored, _ = self.text_client()
        reopened = restored.command("history")
        restored.stop(save=False)
        reopened_owner, _ = self.client()
        reopened_spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertEqual(self.one_history_row(reopened_owner)["page"], page)
        self.assertEqual(self.one_history_row(reopened_owner, before=entry["id"])["type"], "history")
        self.assertEqual(self.one_history_row(reopened_spectator)["page"], spectator_page)
        self.assertEqual(self.one_history_row(reopened_spectator, before=entry["id"])["type"], "error")
        branch = initial["branch"]
        self.assertEqual(self.one_history_row(reopened_owner, branch=branch)["page"], page)
        self.assertEqual(self.one_history_row(reopened_spectator, branch=branch)["page"], spectator_page)
        self.assertEqual(self.one_history_row(reopened_spectator, before=entry["id"], branch=branch)["type"],
                         "error")
        self.assertEqual([[history.count(line) for line in phrases] for history in (live, reopened)],
                         [[1, 1], [1, 1]], (live, reopened))


class NativeStrikeSequenceProcesses(StrikeSequenceFixture):
    graphical = True

    def test_native_striker_explanation_matches_committed_history_not_spectator(self):
        self.server(scenario=sequence_package(self, autonomous=False))
        player, initial = self.client()
        target, target_initial = self.client(actor=2)
        owner, owner_initial = self.window(observe=True)
        spectator, spectator_initial = self.window(token=SPECTATOR_TOKEN, observe=True)
        striker = initial["state"]["observation"]["self_target"]
        self.assertIsNotNone(striker)
        for first, role in ((owner_initial, "player"), (spectator_initial, "spectator")):
            self.assertEqual(first["role"], role)
            self.assertEqual(first["state"]["observation"]["self_target"], striker)
            self.assertFalse(first["has_control"])
            self.assertFalse(first["can_admit_intention"])

        self.settle_unavailable_follow_ups(player, initial, target, target_initial)

        def prose(frame):
            messages = frame["messages"]
            return " ".join([*messages["log"], messages["turn"]])

        opened = []
        for window in (owner, spectator):
            frame = self.ascii_frame(window, lambda f: not f["busy"]
                                     and "couldn't complete strike 3" in prose(f))
            self.assertTrue(frame["window_open"])
            self.assertGreater(frame["presented_unix_ns"], 0)
            self.assertFalse(frame["has_control"])
            opened.append(frame)

        owner_frame, spectator_frame = opened
        owner_prose, spectator_prose = map(prose, opened)
        expected = [f"You couldn't complete strike {strike}: the target was out of reach."
                    for strike in (2, 3)]
        for strike, line in zip((2, 3), expected, strict=True):
            neutral = f"couldn't complete strike {strike}."
            self.assertEqual(owner_prose.count(line), 1, owner_prose)
            self.assertNotIn(f"{line} (x", owner_prose)
            self.assertNotIn(neutral, owner_prose)
            self.assertEqual(spectator_prose.count(neutral), 1, spectator_prose)
            self.assertNotIn(f"{neutral} (x", spectator_prose)
        self.assertNotIn("the target was out of reach", spectator_prose)
        history, = self.one_history_row(player)["page"]["entries"]
        self.assertEqual(history["facts"], [
            {"kind": "strike_unavailable", "strike": strike, "reason": "melee_out_of_reach"} for strike in (1, 2)])

        # The frame's message buffer may have wrapped this line onto a later
        # page. Read presented rows, paging locally without controlling the PC.
        drawn = []
        for _ in range(8):
            drawn.extend(row.removesuffix(" --More--") for row in owner_frame["messages"]["shown"])
            if not owner_frame["messages"]["more"]:
                break
            owner_frame = self.key(owner, "enter", wait_for_simulation=False)
            self.assertFalse(owner_frame["has_control"])
        self.assertIn(expected[0], " ".join(" ".join(drawn).split()))
        self.assertIn("couldn't complete strike 3.",
                      " ".join(" ".join(spectator_frame["messages"]["shown"]).split()))

    def test_native_escape_between_enemy_strikes_presents_unavailable_and_preserves_health(self):
        package = sequence_package(self, autonomous=True)
        self.server(scenario=package)
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--report-frames"])
        initial = self.ascii_frame(window, lambda frame: frame["has_control"] and not frame["busy"])
        observer, _ = self.client(SPECTATOR_TOKEN)
        narrator, _ = self.adventure(SPECTATOR_TOKEN)
        key = self.native_keys(window)
        key("period", True)
        try:
            first = self.ascii_frame(window, lambda frame: event(frame, 0, outcome="applied") is not None)
        finally:
            key("period", False)
        hp = u64(combat(first)["hp"])
        self.assertLess(hp, u64(combat(initial)["hp"]))
        self.assertIsNone(combat(first)["sequence"], "opponent totals must stay private")
        key("y", True)  # Genuine native northwest movement, supported on both hosts.
        try:
            unavailable = self.ascii_frame(window, lambda frame: any(
                cue["type"] == "strike_unavailable" and cue["strike"] == 1
                for cue in combat(frame)["events"]))
        finally:
            key("y", False)
        self.assertEqual(u64(combat(unavailable)["hp"]), hp)
        self.assertNotEqual(underfoot(unavailable["state"])["key"], underfoot(initial["state"])["key"])
        self.assertIsNone(event(unavailable, 1), "an unavailable primary isn't a resolved attack")
        prose = " ".join(unavailable["messages"]["log"] + [unavailable["messages"]["turn"]])
        self.assertIn("couldn't complete strike 2.", prose)
        self.assertNotIn("Triple Strike (strike 2)", prose)
        heard = narrator.until(lambda line: "couldn't complete strike 2." in line)
        self.assertNotIn("miss", heard)
        authoritative = self.request(observer, {"type": "snapshot"})
        self.assertEqual(u64(combat(authoritative)["hp"]), hp)
        self.assertFalse(authoritative["state"]["wizard_game"])


class InitialSequencePeerTests(unittest.TestCase):
    METHODS = (
        "test_headless_saved_prefix_reconnect_resume_and_spectator_disclosure",
        "test_natural_source_saved_prefix_resumes_only_unpaid_strikes",
        "test_rewind_clears_client_prefix_and_rejects_old_escape_context",
        "test_real_text_presents_prefix_debt_and_executes_explicit_escape",
    )

    class PrefixReached(Exception):
        """Stop the pure driver witness before save/reconnect or UI work."""

    def harness(self, method, *, wait_error=None):
        owner = StrikeSequenceProcesses(method)
        initial = {"state": {"observation": {
            "visible_actors": [{"name": "Sequence sentinel", "id": "sentinel"}],
            "inventory": [{"quantity": "2", "known_supply": {"id": "bandage"}}]}}}
        owner.server = Mock()
        owner.client = Mock(side_effect=[("player", initial), ("peer", {})])
        state = {"started": False, "fresh": False, "wait_accepted": False}
        calls = []

        def request(client, value):
            self.assertEqual((client, value), ("peer", {"type": "snapshot"}))
            self.assertTrue(state["started"])
            state["fresh"] = True
            calls.append("peer snapshot")
            return {"error": None, "state": {"observation": {"ready": True}},
                    "readiness": {"admission": True}}

        def act(client, action):
            if client == "player":
                self.assertEqual(action, {"type": "use_ability", "id": "triple_strike",
                    "invocation": {"aim": {"kind": "actor_target", "target": "sentinel"},
                                   "weapon": {"kind": "default"}}})
                self.assertFalse(state["started"])
                state["started"] = True
                calls.append("owner started")
                return {"error": None, "intentions": [{"intention": "original", "phase": "started"}]}
            self.assertEqual((client, action), ("peer", {"type": "wait"}))
            self.assertTrue(state["started"])
            calls.append("peer Wait")
            error = wait_error if state["fresh"] else "StaleRevision: peer observation is stale"
            state["wait_accepted"] = error is None
            return {"error": error}

        def frame(client, predicate, seconds=15):
            self.assertEqual((client, seconds), ("player", 15))
            self.assertTrue(state["wait_accepted"],
                            "Peer Wait was not admitted before waiting for the prefix")
            self.assertTrue(predicate({"state": {"observation": {
                "combat": {"sequence": {"completed": 1}}}}}))
            calls.append("owner prefix")
            raise self.PrefixReached

        owner.request = Mock(side_effect=request)
        owner.act = Mock(side_effect=act)
        owner.frame = Mock(side_effect=frame)
        return owner, calls

    def test_every_initial_prefix_refreshes_peer_then_submits_exactly_one_checked_wait(self):
        for method in self.METHODS:
            with self.subTest(method=method):
                owner, calls = self.harness(method)
                with patch(f"{type(owner).__module__}.sequence_package", return_value="fixture"):
                    with self.assertRaises(self.PrefixReached):
                        getattr(owner, method)()
                self.assertEqual(calls, ["owner started", "peer snapshot", "peer Wait", "owner prefix"])
                owner.request.assert_called_once_with("peer", {"type": "snapshot"})
                self.assertEqual(owner.act.call_count, 2)
                owner.frame.assert_called_once()

    def test_every_initial_prefix_refuses_rejected_peer_wait_without_retry_or_prefix_wait(self):
        for method in self.METHODS:
            with self.subTest(method=method):
                owner, calls = self.harness(method, wait_error="StaleRevision: Wait rejected")
                with patch(f"{type(owner).__module__}.sequence_package", return_value="fixture"):
                    with self.assertRaisesRegex(AssertionError, "StaleRevision"):
                        getattr(owner, method)()
                self.assertEqual(calls, ["owner started", "peer snapshot", "peer Wait"])
                self.assertEqual(owner.act.call_count, 2)
                owner.frame.assert_not_called()


class ResumedSequencePeerTests(unittest.TestCase):
    @staticmethod
    def frame(*, active=False, phase="queued", identity="original", revision="3",
              error=None):
        return {"error": error, "state": {"observation": {"tick": "150", "ready": False,
                "combat": {"preparation_active": active, "terminal": False,
                           "sequence": {"completed": 1}}}},
                "intentions": [{"intention": identity, "phase": phase}],
                "readiness": {"revision": revision, "admission": True}}

    def harness(self, *, already_active=False, resumed=None, wait_error=None,
                peer_error=None, peer_ready=True, peer_admission=True):
        owner = StrikeSequenceProcesses("test_natural_source_saved_prefix_resumes_only_unpaid_strikes")
        queued = self.frame()
        started = self.frame(active=True, phase="started", revision="4")
        state = {"active": already_active, "fresh": already_active}
        calls = []
        accepted = started if already_active else queued
        owner.command = Mock(return_value=accepted)

        def frame(_player, predicate, seconds=15):
            self.assertEqual(seconds, 15)
            for current in [queued, resumed or started]:
                if predicate(current):
                    state["active"] = True
                    calls.append("started")
                    return current
            raise RuntimeError("Resumed original intention was never selected")

        def request(peer, value):
            self.assertEqual((peer, value), ("peer", {"type": "snapshot"}))
            self.assertTrue(state["active"], "peer refresh happened before owner start")
            state["fresh"] = True
            calls.append("peer snapshot")
            return {"error": peer_error, "state": {"observation": {"tick": "150", "ready": peer_ready}},
                    "readiness": {"admission": peer_admission, "revision": "73"}}

        def act(peer, action):
            self.assertEqual((peer, action), ("peer", {"type": "wait"}))
            self.assertTrue(state["active"], "peer Wait raced ahead of resumed owner start")
            self.assertTrue(state["fresh"], "peer Wait reused stale observation despite admission")
            calls.append("peer Wait")
            return {"error": wait_error}

        owner.frame = Mock(side_effect=frame)
        owner.request = Mock(side_effect=request)
        owner.act = Mock(side_effect=act)
        return owner, calls

    def test_already_started_positive_keeps_exactly_one_resume_and_wait(self):
        owner, _ = self.harness(already_active=True)
        owner.resume_with_peer_wait("player", "peer", "original")
        owner.command.assert_called_once_with("player", {"type": "resume_intention"})
        owner.act.assert_called_once_with("peer", {"type": "wait"})
        owner.frame.assert_not_called()

    def test_delayed_start_precedes_fresh_peer_context_and_one_checked_wait(self):
        owner, calls = self.harness()
        owner.resume_with_peer_wait("player", "peer", "original")
        self.assertEqual(calls, ["started", "peer snapshot", "peer Wait"])
        owner.command.assert_called_once_with("player", {"type": "resume_intention"})
        owner.act.assert_called_once_with("peer", {"type": "wait"})
        owner.frame.assert_called_once()

    def test_already_started_saved_prefix_refreshes_peer_without_another_resume(self):
        owner, calls = self.harness(already_active=True)
        owner.sequence_peer_wait("peer")
        self.assertEqual(calls, ["peer snapshot", "peer Wait"])
        owner.command.assert_not_called()
        owner.frame.assert_not_called()
        owner.request.assert_called_once_with("peer", {"type": "snapshot"})
        owner.act.assert_called_once_with("peer", {"type": "wait"})

    def test_rejected_wait_is_not_ignored_or_retried(self):
        owner, _ = self.harness(already_active=True, wait_error="StaleRevision")
        with self.assertRaises(AssertionError):
            owner.resume_with_peer_wait("player", "peer", "original")
        owner.command.assert_called_once()
        owner.act.assert_called_once()

    def test_terminal_and_raw_error_owner_frames_refuse_peer_action(self):
        terminal = self.frame(active=True, phase="started")
        terminal["state"]["observation"]["combat"]["terminal"] = True
        raw_error = self.frame(active=True, phase="started")
        raw_error["message"] = {"type": "error", "message": "resume rejected"}
        for resumed in [terminal, raw_error]:
            with self.subTest(resumed=resumed):
                owner, _ = self.harness(resumed=resumed)
                with self.assertRaises(AssertionError):
                    owner.resume_with_peer_wait("player", "peer", "original")
                owner.frame.assert_called_once()
                owner.request.assert_not_called()
                owner.act.assert_not_called()

    def test_invalid_fresh_peer_snapshot_refuses_wait(self):
        for values in ({"peer_error": "snapshot rejected"}, {"peer_ready": False},
                       {"peer_admission": False}):
            with self.subTest(values=values):
                owner, _ = self.harness(already_active=True, **values)
                with self.assertRaises(AssertionError):
                    owner.resume_with_peer_wait("player", "peer", "original")
                owner.command.assert_called_once()
                owner.request.assert_called_once_with("peer", {"type": "snapshot"})
                owner.act.assert_not_called()

    def test_changed_identity_and_resume_error_refuse_peer_action(self):
        for resumed in [self.frame(active=True, phase="started", identity="replacement"),
                        self.frame(active=True, phase="started", error="resume rejected")]:
            with self.subTest(resumed=resumed):
                owner, _ = self.harness(resumed=resumed)
                with self.assertRaises(AssertionError):
                    owner.resume_with_peer_wait("player", "peer", "original")
                owner.frame.assert_called_once()
                owner.request.assert_not_called()
                owner.act.assert_not_called()


if __name__ == "__main__":
    unittest.main()
