"""Saved intention admission and execution through the real server and clients."""
import json
import shutil
import sqlite3
import subprocess
import tomllib

from arena_matrix import toml_source

from headless_frames import completed_state
from process_harness import ProcessTestCase, ROOT, SPECTATOR_TOKEN, WIZARD_TOKEN, spawned_actor

# The developer console spawns the second actor in region 1 during play.
SPAWNED = spawned_actor(1)


def lifecycle(frame, identity, phase):
    message = frame.get("message") or {}
    body = (message.get("update") or {}).get("body") or {}
    status = body.get("status") or {}
    return (message.get("type") == "update" and body.get("type") == "intention"
            and status.get("intention") == identity and status.get("phase") == phase)


def paged_history(test, client, before=None, *, raw=False):
    client.write(json.dumps({"type": "request", "request": {
        "type": "history", "before": before, "limit": 50}}))
    page = test.frame(client, lambda frame: (frame.get("message") or {}).get("type") == "history")
    # Do not let this request's Ready satisfy the next command's wait.
    ready = test.frame(client, lambda frame: frame["type"] == "ready")
    test.assertIsNone(ready["error"])
    message = page["message"]
    return message if raw else message["page"]["entries"]


class IntentionProcesses(ProcessTestCase):
    def test_refusal_is_recorded_and_replays_without_a_checkpoint(self):
        self.check_refusal(0)

    def test_refusal_is_recorded_and_reopens_from_a_checkpoint(self):
        self.check_refusal(1)

    def pickup_capacity_package(self):
        from transfer_capacity_service_contracts import fixture

        data = fixture()
        package = self.directory / "pickup-capacity"
        (package / "regions").mkdir(parents=True)
        (package / "scenario.toml").write_text(toml_source(data["manifest"]), encoding="utf-8")
        (package / "regions/1.toml").write_text(toml_source(data["regions"][0]), encoding="utf-8")
        (package / "rules.toml").write_text(data["rules"], encoding="utf-8")
        result = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        return package

    def test_admitted_automatic_pickup_explains_capacity_after_replay(self):
        from contextlib import closing

        from checkpoint_payload import read_records
        from transfer_capacity_service_contracts import CAPACITY_MESSAGE, LARGE_PILE
        from utility_potions_package import observation

        package = self.pickup_capacity_package()
        server = self.server("--checkpoint-interval", 0, scenario=package)
        owner, initial = self.client()
        watcher, watched = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertFalse(watched["has_control"])
        setting = self.request(owner, {
            "type": "set_auto_pickup", "context": initial["input_context"],
            "branch": initial["branch"], "revision": "1",
            "policy": {"categories": ["misc"], "recover_own": False},
        })
        self.assertIsNone(setting["error"])
        start = len(owner.transcript)
        walked = self.act(owner, {"type": "move", "direction": "east"})
        def capacity_error(frame):
            m = frame.get("message") or {}
            return m.get("type") == "error" and m.get("message") == CAPACITY_MESSAGE
        if not any(capacity_error(json.loads(line)) for line in owner.transcript[start:]):
            self.frame(owner, capacity_error)
        self.assertIsNone(walked["error"])
        after = observation(self.request(owner, {"type": "observe"}))
        self.assertFalse(any(r["reachable"] for r in observation(initial)["ground_items"]))
        self.assertGreater(int(after["tick"]), int(observation(initial)["tick"]))
        self.assertEqual(after["tick"], observation(walked)["tick"])
        self.assertEqual([i["quantity"] for i in after["inventory"]], ["2"])
        self.assertEqual([r["item"]["quantity"] for r in after["ground_items"] if r["reachable"]],
                         [str(LARGE_PILE)] * 2)

        def reasons(peer):
            return [row for row in paged_history(self, peer)
                    if CAPACITY_MESSAGE in row.get("narration", [])]

        visible = reasons(owner)
        self.assertEqual(len(visible), 1, "the admitted automatic failure was visible live but lost from History")
        reason, = visible
        self.assertEqual(reason["audience"], "private")
        self.assertEqual(reasons(watcher), [])
        self.assertFalse(any(capacity_error(json.loads(line)) for line in watcher.transcript))
        self.flush_save(actor=1)
        owner.stop(save=False)
        watcher.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        with closing(sqlite3.connect(self.save)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM checkpoint").fetchone(), (0,))
            records = read_records(db)
        automatic, = [r["entry"] for r in records
                      if r["entry"]["content"]["type"] == "automatic_pickup_admitted"]
        failure, = [r for r in records if r["entry"]["content"]["type"] == "intention_failed"]
        self.assertEqual(failure["entry"]["id"], reason["id"])
        content = failure["entry"]["content"]
        self.assertEqual(content["admission"], automatic["id"])
        self.assertEqual(content["refusal"], "pickup_stack_capacity")
        self.assertEqual(content["intention"], automatic["content"]["intention"])
        self.assertEqual(failure["before_tick"], failure["after_tick"])
        self.server("--checkpoint-interval", 0, seed=None)
        owner, _ = self.client()
        watcher, _ = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertEqual(reasons(owner), visible)
        self.assertEqual(reasons(watcher), [])

    def check_refusal(self, interval, *, verify_text=True):
        from contextlib import closing

        from transfer_capacity_service_contracts import CAPACITY_MESSAGE, LARGE_PILE
        from utility_potions_package import observation

        package = self.pickup_capacity_package()
        server = self.server("--checkpoint-interval", interval, scenario=package, seed=42)
        player, initial = self.client()
        watcher, _ = self.client(SPECTATOR_TOKEN, observe=True)
        walked = self.act(player, {"type": "move", "direction": "east"})
        self.assertIsNone(walked["error"])
        current = self.request(player, {"type": "observe"})
        if not (current["readiness"]["admission"] and observation(current)["ready"]):
            current = self.frame(player, lambda f: f.get("state") is not None
                                 and f["readiness"]["admission"] and observation(f)["ready"])
        before = observation(current)
        self.assertGreater(int(before["tick"]), int(observation(initial)["tick"]))
        self.assertEqual([i["quantity"] for i in before["inventory"]], ["2"])
        piles = [r["item"] for r in before["ground_items"] if r["reachable"]]
        self.assertEqual([i["quantity"] for i in piles], [str(LARGE_PILE)] * 2)
        before_admission_refusal = paged_history(self, player)
        denied = self.command(player, {"type": "act", "action": {
            "type": "take_batch",
            "selection": [{"item": piles[0]["id"], "quantity": str(LARGE_PILE + 1)}],
        }})
        self.assertIn("selected quantity is unavailable", denied["error"])
        self.assertEqual(denied["intentions"], [])
        self.assertEqual(paged_history(self, player), before_admission_refusal,
                         "a command rejected before admission must not create a failed action")
        start = len(player.transcript)
        accepted = self.command(player, {"type": "act", "action": {
            "type": "take_batch", "selection": [{"item": i["id"], "quantity": None} for i in piles],
        }})
        self.assertIsNone(accepted["error"])
        queued, = accepted["intentions"]
        self.assertEqual(queued["phase"], "queued")
        failed = self.frame(player, lambda f: lifecycle(f, queued["intention"], "failed"))
        self.assertEqual(failed["intentions"], [])
        error = self.frame(player, lambda f: (f.get("message") or {}).get("type") == "error")
        self.assertEqual(error["message"]["message"], CAPACITY_MESSAGE)
        after = self.request(player, {"type": "observe"})
        for field in ("position", "tick", "inventory", "ground_items"):
            self.assertEqual(observation(after)[field], before[field])
        owner_history = paged_history(self, player)
        watched_history = paged_history(self, watcher)
        self.assertEqual(
            [row.get("narration") for row in owner_history
             if CAPACITY_MESSAGE in row.get("narration", [])],
            [[CAPACITY_MESSAGE]], "the live refusal must appear once in player History",
        )
        move, refusal = owner_history
        self.assertEqual(move["content"]["action"]["type"], "move")
        self.assertEqual(watched_history, [move])
        self.assertEqual(refusal["author"], {"type": "backend", "component": "scheduler"})
        self.assertEqual(refusal["audience"], "private")
        self.assertEqual(refusal["content"], {"type": "private_narration", "recipient": "local"})

        def page(observer, scope, before):
            observer.write(json.dumps({"type": "request", "request":
                scope | {"before": before, "limit": 1}}))
            result = self.frame(observer, lambda f: (f.get("message") or {}).get("type")
                                in ("history", "error"))
            ready = self.frame(observer, lambda f: f["type"] == "ready")
            message = result["message"]
            if message["type"] == "error":
                self.assertIsNotNone(ready["error"])
                return message["code"], message["message"]
            self.assertIsNone(ready["error"])
            return message["page"]

        for scope in ({"type": "history"}, {"type": "history_branch", "branch": after["branch"]}):
            self.assertEqual(page(player, scope, None),
                             {"entries": [refusal], "older_before": refusal["id"]})
            self.assertEqual(page(player, scope, refusal["id"]),
                             {"entries": [move], "older_before": None})
            self.assertEqual(page(watcher, scope, None), {"entries": [move], "older_before": None})
            unrelated = refusal["id"][:-1] + ("a" if refusal["id"][-1] != "a" else "b")
            self.assertEqual(page(watcher, scope, refusal["id"]), page(watcher, scope, unrelated))
        note = self.command(player, {"type": "annotate", "audience": "actor",
                            "anchor": {"type": "entry", "id": refusal["id"]},
                            "text": "Do not publish a private refusal as an annotation."})
        self.assertIsNotNone(note["error"])
        self.assertEqual(paged_history(self, player), owner_history)
        self.assertNotIn(CAPACITY_MESSAGE, "\n".join(watcher.transcript))
        self.assertEqual(sum(CAPACITY_MESSAGE in line for line in player.transcript[start:] if
                             (json.loads(line).get("message") or {}).get("type") == "error"), 1)
        self.flush_save()
        player.stop(save=False)
        watcher.stop(save=False)
        server.stop(save=False)
        with closing(sqlite3.connect(self.save)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM checkpoint").fetchone(), (int(interval > 0),))
            from checkpoint_payload import read_records
            failure, = [r["entry"]["content"] for r in read_records(db)
                        if r["entry"]["content"]["type"] == "intention_failed"]
            self.assertEqual(failure.get("refusal"), "pickup_stack_capacity",
                             "A paid walk followed by a refused pickup retains one typed cause")
        shutil.rmtree(package)
        self.server("--checkpoint-interval", interval, scenario="two-room", seed=None)
        restored, read = self.client()
        self.assertDisclosedStateEqual(read["state"], after["state"])
        self.pickup_refusal_history_sample = paged_history(self, restored, raw=True)
        self.assertEqual(self.pickup_refusal_history_sample["page"]["entries"], owner_history)
        self.assertEqual(read["history"], owner_history)
        restored_watcher, watch_read = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertEqual(watch_read["history"], [move])
        self.assertEqual(paged_history(self, restored_watcher), [move])
        self.assertFalse(read["state"]["wizard_game"])
        if not verify_text:
            return
        for token, expected in ((None, 1), (SPECTATOR_TOKEN, 0)):
            args = ["--script", "--observe", "--connect", self.address]
            text = self.launch("tor-client-text", args, **({"token": token} if token else {}))
            text.until(lambda line: line == "Ready.")
            lines = text.command("history")
            self.assertEqual(lines.count(CAPACITY_MESSAGE), expected)
            text.stop(save=False)

    def test_unfunded_execution_preserves_the_same_reason_in_private_history(self):
        from checkpoint_payload import read_records
        from discovery_package import write_package
        from utility_potions_package import fixture, observation

        data = fixture()
        data["manifest"]["characters"][0]["loadout"] = [
            {"archetype": "rogue.mace", "quantity": 1, "equipped_slot": 0},
            {"archetype": "rogue.dart", "quantity": 12},
        ]
        data["regions"][0]["actors"][0].update(archetype="rogue.hobgoblin", at=[4, 2, 0])
        package = write_package(self, data, "unfunded-throw-history")
        server = self.server("--checkpoint-interval", 0, scenario=package)
        player, current = self.client()
        helper, _ = self.client(actor=3)
        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        failure = None
        for attempt in range(12):
            before = observation(current)
            dart = next(item["id"] for item in before["inventory"] if item["name"] == "dart")
            action = {"type": "use_ability", "id": "rogue.throw", "supplies": {"kind": "carried"},
                      "invocation": {"aim": {"kind": "directional_projectile", "direction": "east",
                                             "delivery": {"kind": "throw", "source": {
                                                 "kind": "carried", "item": dart, "socket": 10}}},
                                     "weapon": {"kind": "default"}}}
            accepted = self.command(player, {"type": "act", "action": action})
            self.assertIsNone(accepted["error"], accepted["error"])
            queued = next(i for i in accepted["intentions"] if i["phase"] == "queued")
            if attempt == 0:
                self.assertIsNone(self.command(helper, {"type": "act", "action": {"type": "wait"}})["error"])
            settled = self.frame(player, lambda f: any(lifecycle(f, queued["intention"], phase)
                                                       for phase in ("resolved", "failed")))
            body = settled["message"]["update"]["body"]
            current = self.picture_after(player, self.request(player, {"type": "observe"}))
            if body["status"]["phase"] == "failed":
                failure = body["failure"]
                after = observation(current)
                self.assertEqual(after["tick"], before["tick"])
                self.assertEqual(after["inventory"], before["inventory"])
                self.assertEqual(after["combat"]["own_stats"]["resources"],
                                 before["combat"]["own_stats"]["resources"])
                break
        self.assertEqual(failure, "unfunded")
        cue = "You cannot pay the cost of this action."
        matching = [row for row in paged_history(self, player) if cue in row.get("narration", [])]
        self.assertEqual(len(matching), 1)
        row, = matching
        self.assertEqual(row["audience"], "private")
        self.assertEqual(row["content"], {"type": "private_narration", "recipient": "local"})
        self.assertEqual(row["narration"], [cue])
        spectator_rows = paged_history(self, spectator)
        self.assertNotIn(row["id"], [r["id"] for r in spectator_rows])
        bodies = ((json.loads(raw).get("message") or {}).get("update", {}).get("body", {})
                  for raw in spectator.transcript if raw.startswith("{"))
        self.assertTrue(all(body.get("failure") is None for body in bodies
                            if body.get("type") == "intention"))
        missing = row["id"][:-1] + ("a" if row["id"][-1] != "a" else "b")
        for scope in ({"type": "history"}, {"type": "history_branch", "branch": row["branch"]}):
            def refused_anchor(identity):
                ready = self.request(spectator, scope | {"before": identity, "limit": 1})
                self.assertIsNotNone(ready["error"])
                return ready["error"]

            self.assertEqual(refused_anchor(row["id"]), refused_anchor(missing))

        self.flush_save()
        for client in (spectator, helper, player):
            client.stop(save=False)
        server.stop(save=False)
        with sqlite3.connect(self.save) as archive:
            self.assertEqual(archive.execute("SELECT count(*) FROM checkpoint").fetchone(), (0,))
            stored, = [r["entry"]["content"] for r in read_records(archive)
                       if r["entry"]["id"] == row["id"]]
        self.assertEqual((stored["type"], stored["refusal"]), ("intention_failed", "unfunded"))
        self.assertNotIn(cue, json.dumps(stored))
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 0, seed=None)
        player, _ = self.client()
        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertEqual([r for r in paged_history(self, player) if r["id"] == row["id"]], [row])
        self.assertNotIn(row["id"], [r["id"] for r in paged_history(self, spectator)])
        text = self.launch("tor-client-text", ["--script", "--observe", "--connect", self.address])
        text.until(lambda line: line == "Ready.")
        self.assertEqual(text.command("history").count(cue), 1)
        text.stop(save=False)

    def test_queued_transfer_refusal_survives_journal_replay_privately(self):
        from transfer_capacity_service_contracts import fixture

        data = fixture()
        creature = dict(data["manifest"]["characters"][0]["creature"], name="carrier")
        data["regions"][0]["actors"] = [{"id": 2, "at": [2, 2, 0],
                                         "turn_ticks": 100, "controller": "external",
                                         "creature": creature}]
        package = self.directory / "queued-transfer"
        (package / "regions").mkdir(parents=True)
        (package / "scenario.toml").write_text(toml_source(data["manifest"]), encoding="utf-8")
        (package / "regions/1.toml").write_text(toml_source(data["regions"][0]), encoding="utf-8")
        (package / "rules.toml").write_text(data["rules"], encoding="utf-8")
        subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                       check=True, capture_output=True, text=True, timeout=30)
        server = self.server("--checkpoint-interval", 0, scenario=package, wizard=True)
        wizard = self.wizard()
        first, _ = self.client()
        mover, before = self.client(actor=2)
        spectator, _ = self.client(SPECTATOR_TOKEN, observe=True, actor=2)
        source = before["state"]["observation"]
        pile = next(row["item"] for row in source["ground_items"] if row["reachable"])
        queued = self.command(mover, {"type": "act", "action": {
            "type": "take_batch", "selection": [{"item": pile["id"], "quantity": "1"}]}})
        self.assertIsNone(queued["error"])
        admission, = queued["intentions"]
        self.assertEqual(admission["phase"], "queued")
        self.wizard_command(wizard, "teleport 2 1 3 2 0")
        self.assertIsNone(self.act(first, {"type": "wait"})["error"])
        phase = self.frame(mover, lambda f: lifecycle(f, admission["intention"], "failed"))
        self.assertEqual(phase["intentions"], [])
        denial = self.frame(mover, lambda f: (f.get("message") or {}).get("type") == "error")
        reason = denial["message"]["message"]
        self.assertEqual(reason, "A selected item is unavailable. Refresh the selection and try again.")
        own, = [row for row in paged_history(self, mover) if reason in row.get("narration", ())]
        self.assertEqual(own["narration"], [reason])
        self.assertEqual(own["content"], {"type": "private_narration", "recipient": "local"})
        self.assertFalse(any(reason in row.get("narration", ())
                             for row in paged_history(self, spectator)))
        self.assertNotIn(reason, "\n".join(spectator.transcript))
        self.flush_save()
        for client in (first, mover, wizard, spectator):
            client.stop(save=False)
        server.stop(save=False)
        from checkpoint_payload import read_records
        with sqlite3.connect(self.save) as db:
            refusal, = [row["entry"]["content"] for row in read_records(db)
                        if row["entry"]["content"]["type"] == "intention_failed"]
        self.assertEqual(refusal["refusal"], "transfer_item_unavailable")
        self.assertNotIn(reason, json.dumps(refusal))
        self.server("--checkpoint-interval", 0, seed=None, wizard=True)
        restored, _ = self.client(actor=2)
        restored_spectator, _ = self.client(SPECTATOR_TOKEN, observe=True, actor=2)
        self.assertEqual([row for row in paged_history(self, restored)
                          if reason in row.get("narration", ())], [own])
        self.assertFalse(any(reason in row.get("narration", ())
                             for row in paged_history(self, restored_spectator)))

    def test_decimal_readiness_revisions_cross_digit_boundaries_in_real_play(self):
        self.server(scenario="two-room")
        player, initial = self.client()
        previous = int(initial["readiness"]["revision"])
        for _ in range(12):
            completed = self.act(player, {"type": "wait"})
            self.assertIsNone(completed["error"])
            encoded = completed["readiness"]["revision"]
            self.assertIsInstance(encoded, str)
            self.assertEqual(encoded, str(int(encoded)))
            self.assertGreater(int(encoded), previous)
            previous = int(encoded)
        self.assertGreaterEqual(previous, 10)
        noted = self.request(player, {
            "type": "command", "context": completed["input_context"],
            "branch": completed["branch"], "command": {
                "type": "annotate", "anchor": {
                    "type": "state", "snapshot": completed["state"]["snapshot"]},
                "text": "Exact decimal context after queued execution"}})
        self.assertIsNone(noted["error"])
        self.assertEqual(noted["state"], completed["state"])

    def test_completed_action_returns_current_input_context_for_the_next_command(self):
        self.server(scenario="two-room")
        player, _ = self.client()
        completed = self.act(player, {"type": "wait"})
        self.assertIsNone(completed["error"])
        noted = self.request(player, {
            "type": "command", "context": completed["input_context"], "branch": completed["branch"],
            "command": {"type": "annotate", "anchor": {"type": "state", "snapshot": completed["state"]["snapshot"]},
                        "text": "Current input after execution"}})
        self.assertIsNone(noted["error"])
        self.assertEqual(noted["state"], completed["state"])

    def test_stale_command_context_rejects_without_admission_and_restart_keeps_the_valid_effect(self):
        server = self.server(scenario="two-room")
        player, initial = self.client()
        released = self.request(player, {"type": "release_control"})
        reacquired = self.request(player, {"type": "acquire_control"})
        reset = self.request(player, {"type": "snapshot"})
        self.assertDisclosedStateEqual(reset["state"], initial["state"])
        self.assertEqual(reset["branch"], initial["branch"])
        observer, watched = self.client(SPECTATOR_TOKEN)
        for source in [initial, released, reacquired, watched]:
            denied = self.request(player, {
                "type": "command", "context": source["input_context"], "branch": reset["branch"],
                "command": {"type": "act", "action": {"type": "wait"}}})
            self.assertTrue(denied["error"].startswith("StaleContext:"), denied["error"])
            self.assertEqual(denied["state"], reset["state"])
            self.assertEqual(denied["history"], initial["history"])
            self.assertEqual(denied["intentions"], [])
        self.assertIsNone(self.act(player, {"type": "wait"})["error"])
        boundary = self.request(player, {"type": "snapshot"})
        self.assertEqual(int(boundary["state"]["observation"]["tick"]),
                         int(initial["state"]["observation"]["tick"]) + 100)
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        player.stop(); observer.stop(); server.stop()
        self.server(scenario="two-room")
        _, restored = self.client()
        self.assertDisclosedStateEqual(restored["state"], boundary["state"])
        self.assertEqual(restored["history"], boundary["history"])

    def test_readiness_is_authoritative_across_control_changes_and_simulation_execution(self):
        self.server(scenario="two-room")
        player, initial = self.client()
        observer, watched = self.client(SPECTATOR_TOKEN)
        self.assertTrue(initial["readiness"]["admission"])
        spectator_readiness = {"revision": "0", "admission": False, "resume": [], "cancel": []}
        self.assertEqual(watched["readiness"], spectator_readiness)
        revision = initial["readiness"]["revision"]
        released = self.request(player, {"type": "release_control"})
        self.assertEqual(released["readiness"], {
            "revision": str(int(revision) + 1), "admission": False, "resume": [], "cancel": []})
        reacquired = self.request(player, {"type": "acquire_control"})
        self.assertTrue(reacquired["readiness"]["admission"])
        self.assertEqual(int(reacquired["readiness"]["revision"]), int(revision) + 2)
        self.assertEqual(reacquired["state"], initial["state"])
        self.assertEqual(reacquired["branch"], initial["branch"])
        start = len(player.transcript)
        finished = self.act(player, {"type": "move", "direction": "east"})
        self.assertIsNone(finished["error"])
        self.assertTrue(finished["readiness"]["admission"])
        self.assertEqual(int(finished["readiness"]["revision"]), int(revision) + 4)
        permissions = []
        for line in player.transcript[start:]:
            if line.startswith("{"):
                message = json.loads(line).get("message") or {}
                body = (message.get("update") or {}).get("body") or {}
                if body.get("type") == "readiness":
                    permissions.append(body["readiness"])
        self.assertEqual(len(permissions), 2)
        self.assertFalse(permissions[0]["admission"])
        self.assertEqual(len(permissions[0]["cancel"]), 1)
        self.assertEqual(permissions[1]["cancel"], [])
        reset = self.request(player, {"type": "snapshot"})
        self.assertEqual(reset["readiness"], finished["readiness"])
        watched = self.request(observer, {"type": "snapshot"})
        self.assertEqual(watched["readiness"], spectator_readiness)

    def test_stream_context_and_exact_delta_bases_survive_reset_and_reconnect(self):
        server = self.server(scenario="two-room")
        player, _ = self.client()
        observer, _ = self.client(SPECTATOR_TOKEN)

        def snapshot(client):
            client.write(json.dumps({"type": "request", "request": {"type": "snapshot"}}))
            response = self.frame(client, lambda frame:
                (frame.get("message") or {}).get("type") == "snapshot")
            self.frame(client, lambda frame: frame["type"] == "ready")
            return response["message"]["snapshot"]

        def deltas(client, start, base):
            updates = []
            for line in client.transcript[start:]:
                if not line.startswith("{"):
                    continue
                frame = json.loads(line)
                message = frame.get("message") or {}
                update = message.get("update") or {}
                if (update.get("body") or {}).get("type") == "observation_delta":
                    updates.append(update)
                    # The real client has applied and validated this exact response.
                    # Compare complete envelopes using its reconstructed full state,
                    # without implementing a second delta application in the test.
                    self.assertTrue(frame["synchronized"])
                    self.assertEqual(update["body"]["state"]["revision"], frame["state"]["revision"])
                    full = dict(message, update=dict(update, body=dict(
                        type="observation", state=frame["state"], event=update["body"]["event"])))
                    encoded_size = lambda value: len(json.dumps(value, ensure_ascii=False,
                        separators=(",", ":")).encode("utf-8"))
                    self.assertLess(encoded_size(message), encoded_size(full),
                                    "A delta must be strictly smaller than its complete full response")
                    self.assertLessEqual(encoded_size(message), 16*1024*1024)
            self.assertTrue(updates, "real process must receive an observation delta")
            expected = {"snapshot": base["state"]["snapshot"],
                        "cursor": base["cursor"], "revision": base["state"]["revision"]}
            for update in updates:
                self.assertEqual(update["context"], base["context"])
                self.assertEqual(update["body"]["base"], expected)
                expected = {"snapshot": update["body"]["state"]["snapshot"],
                            "cursor": update["cursor"],
                            "revision": update["body"]["state"]["revision"]}

        first = snapshot(player)
        watched = snapshot(observer)
        self.assertNotEqual(first["context"]["stream"], watched["context"]["stream"])
        for _ in range(2):
            player_start, observer_start = len(player.transcript), len(observer.transcript)
            result = self.act(player, {"type": "move", "direction": "east"})
            self.assertIsNone(result["error"])
            self.frame(observer, lambda frame:
                frame["state"]["observation"] == self.spectatorObservation(result["state"]["observation"])
                and not frame["intentions"])
            deltas(player, player_start, first)
            deltas(observer, observer_start, watched)
            reset = snapshot(player)
            self.assertEqual(reset["context"]["stream"], first["context"]["stream"])
            self.assertEqual(int(reset["context"]["epoch"]), int(first["context"]["epoch"]) + 1)
            self.assertDisclosedStateEqual(completed_state(reset["state"]), result["state"])
            first = reset
            watched = snapshot(observer)
        from checkpoint_payload import read_base, read_journal_entries
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        with sqlite3.connect(self.save) as db:
            dumped = json.dumps({"base": read_base(db), "entries": read_journal_entries(db)})
        for stream in [first["context"]["stream"], watched["context"]["stream"]]:
            self.assertNotIn(stream, dumped)
        player.stop()
        observer.stop()
        server.stop()
        self.server(scenario="two-room")
        resumed, _ = self.client()
        recovered = snapshot(resumed)
        self.assertNotEqual(recovered["context"]["stream"], first["context"]["stream"])
        self.assertDisclosedStateEqual(recovered["state"], first["state"])
        self.assertIsNone(self.act(resumed, {"type": "wait"})["error"])

    def test_autonomous_turn_is_one_self_admitted_backend_record_without_rpc(self):
        server = self.server(scenario="dungeon-loop")
        player, _ = self.client()
        watcher, initial = self.client(SPECTATOR_TOKEN, actor=2)
        self.assertEqual(initial["intentions"], [])
        self.act(player, {"type": "wait"})
        observed = self.frame(watcher, lambda frame: any(
            entry.get("author", {}).get("component") == "scheduler"
            and entry.get("content", {}).get("type") == "action"
            for entry in (frame.get("history") or [])))
        self.assertEqual(observed["intentions"], [])
        self.assertFalse(observed["has_control"])
        boundary = self.request(watcher, {"type": "snapshot"})
        from checkpoint_payload import read_records
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        with sqlite3.connect(self.save) as db:
            records = read_records(db)
        scheduled = [record for record in records
            if record["entry"]["content"].get("admission") == record["entry"]["id"]]
        self.assertGreater(len(scheduled), 0)
        self.assertEqual([record for record in records if record["entry"]["actor"] == 2],
                         scheduled, "no separate AI admission records")
        for turn in scheduled:
            entry = turn["entry"]
            self.assertIsNone(turn.get("receipt"))
            self.assertEqual(entry["actor"], 2)
            self.assertEqual(entry["author"], {"type": "backend", "component": "scheduler"})
            self.assertEqual(entry["audience"], "actor")
            self.assertEqual(entry["content"]["type"], "intention_started")
            # One record admits and executes the decision: it is its own admission.
            self.assertEqual(entry["content"]["admission"], entry["id"])
            references = [record for record in records
                if record["entry"]["content"].get("admission") == entry["id"]]
            self.assertEqual(references, [turn])
        intentions = [turn["entry"]["content"]["intention"] for turn in scheduled]
        self.assertEqual(len(set(intentions)), len(intentions))
        server.stop(); player.stop(); watcher.stop()
        self.server(scenario="dungeon-loop")
        _, recovered = self.client(SPECTATOR_TOKEN, actor=2)
        self.assertDisclosedStateEqual(recovered["state"], boundary["state"])
        self.assertEqual(recovered["history"], boundary["history"])
        self.assertEqual(recovered["intentions"], [])

    def test_running_attack_restart_release_resume_and_cancel_keep_original_identity(self):
        package = self.directory / "paused-attack"
        shutil.copytree(ROOT / "scenarios/tests/dungeon-loop", package)
        region = package / "regions/1.toml"
        source = region.read_text()
        declaration = 'controller = "ai", ai = "tactical"'
        self.assertEqual(source.count(declaration), 1)
        region.write_text(source.replace(declaration, 'controller = "external"')
                          .replace("max_hp = 5", "max_hp = 100"))
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                   capture_output=True, text=True, timeout=15)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        server = self.server(scenario=package)
        player, initial = self.client()
        target = next(actor['id'] for actor in initial['state']['observation']['visible_actors']
                      if actor['name'] == 'ruin guard')
        accepted = self.command(player, {"type": "act", "action": {"type": "use_ability", "id": "basic_melee", "invocation": {"aim": {"kind": "actor_target", "target": target}, "weapon": {"kind": "default"}}, "supplies": {"kind": "carried"}}})
        self.assertIsNone(accepted["error"])
        identity = accepted["intentions"][0]["intention"]
        started = self.frame(player, lambda frame: lifecycle(frame, identity, "started"))
        started = self.picture_after(player, started)
        combat = started["state"]["observation"]["combat"]
        self.assertTrue(combat["preparation_active"])
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        # Stop the server while control remains connected: startup must recover
        # saved active progress without relying on disconnect to pause it first.
        server.stop(); player.stop()
        server = self.server(scenario=package)
        player, restored = self.client()
        self.assertEqual(restored["intentions"][0]["intention"], identity)
        self.assertEqual(restored["intentions"][0]["phase"], "paused")
        self.assertFalse(restored["state"]["observation"]["combat"]["preparation_active"])
        self.assertEqual(restored["state"]["observation"]["combat"]["preparation_remaining"],
                         combat["preparation_remaining"])
        watcher, _ = self.client(SPECTATOR_TOKEN)
        resumed = self.command(player, {"type": "resume_intention"})
        self.assertIsNone(resumed["error"])
        self.assertEqual(resumed["intentions"][0]["intention"], identity)
        self.assertEqual(resumed["intentions"][0]["phase"], "queued")
        self.assertFalse(resumed["state"]["observation"]["combat"]["preparation_active"])
        continued = self.frame(player, lambda frame: lifecycle(frame, identity, "started"))
        continued = self.picture_after(player, continued)
        self.assertTrue(continued["state"]["observation"]["combat"]["preparation_active"])
        self.assertEqual(continued["state"]["observation"]["combat"]["preparation_remaining"],
                         combat["preparation_remaining"])
        self.request(player, {"type": "release_control"})
        suspended = self.frame(watcher, lambda frame: lifecycle(frame, identity, "paused"))
        suspended = self.picture_after(watcher, suspended)
        self.assertFalse(suspended["state"]["observation"]["combat"]["preparation_active"])
        acquired = self.request(player, {"type": "acquire_control"})
        self.assertEqual(acquired["intentions"][0]["phase"], "paused")
        cancelled = self.command(player, {"type": "cancel_intention"})
        self.assertIsNone(cancelled["error"])
        self.assertEqual(cancelled["intentions"], [])
        cancelled = self.picture_after(player, cancelled)
        self.assertIsNone(cancelled["state"]["observation"]["combat"]["preparation_remaining"])
        seen = self.frame(watcher, lambda frame: lifecycle(frame, identity, "cancelled"))
        seen = self.picture_after(watcher, seen)
        self.assertEqual(seen["intentions"], [])
        self.assertSpectatorStateEqual(seen["state"], cancelled["state"])
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        server.stop(); player.stop(); watcher.stop()
        self.server(scenario=package)
        _, recovered = self.client()
        self.assertEqual(recovered["intentions"], [])
        self.assertDisclosedStateEqual(recovered["state"], cancelled["state"])

    def test_control_loss_and_restart_require_explicit_original_intention_resume_or_cancel(self):
        server = self.server(wizard=True)
        wizard = self.wizard()
        self.wizard_command(wizard, "actor 75 1 2 1 0")
        first, _ = self.client()
        second, _ = self.client(WIZARD_TOKEN, actor=SPAWNED)
        accepted = self.command(second, {"type": "act", "action": {"type": "wait"}})
        identity = accepted["intentions"][0]["intention"]
        # Audit admissions are deliberately excluded from selectable history.
        # A disclosed wizard boundary can retain the queued work for rewind.
        self.request(wizard, {"type": "snapshot"})
        marker = self.wizard_command(wizard, "teleport 1 1 1 1 0")
        rewind_target = marker["history"][-1]["id"]
        self.request(second, {"type": "release_control"})
        suspended = self.frame(second, lambda frame: lifecycle(frame, identity, "suspended"))
        self.assertDisclosedStateEqual(suspended["state"], accepted["state"])
        reacquired = self.request(second, {"type": "acquire_control"})
        self.assertEqual(reacquired["intentions"][0]["phase"], "suspended")
        self.assertIsNone(self.request(first, {"type": "save"})["error"])
        first.stop(); second.stop(); wizard.stop(); server.stop()
        server = self.server(wizard=True)
        first, _ = self.client()
        second, restored = self.client(WIZARD_TOKEN, actor=SPAWNED)
        self.assertEqual(restored["intentions"][0]["intention"], identity)
        self.assertEqual(restored["intentions"][0]["phase"], "suspended")
        self.assertDisclosedStateEqual(restored["state"], accepted["state"])
        def change(client, frame, operation, target=identity):
            return self.request(client, {"type": "command", "context": frame["input_context"], "branch": frame["branch"],
                "command": {"type": operation,
                            "intention": target, **({"step": None} if operation == "cancel_intention" else {})}})
        observer, seen = self.client(WIZARD_TOKEN, observe=True, actor=SPAWNED)
        denied = change(observer, seen, "resume_intention")
        self.assertTrue(denied["error"].startswith("NotController:"))
        resumed = self.command(second, {"type": "resume_intention"})
        self.assertIsNone(resumed["error"])
        self.assertEqual(resumed["intentions"][0]["intention"], identity)
        self.assertEqual(resumed["intentions"][0]["phase"], "queued")
        self.act(first, {"type": "wait"})
        resolved = self.frame(second, lambda frame: lifecycle(frame, identity, "resolved"))
        self.assertEqual(resolved["intentions"], [])
        self.act(second, {"type": "wait"})  # Actor 1 is now due; actor 2 can queue future work.
        queued = self.command(second, {"type": "act", "action": {"type": "wait"}})
        next_identity = queued["intentions"][0]["intention"]
        self.assertNotEqual(next_identity, identity)
        cancelled = self.command(second, {"type": "cancel_intention"})
        self.assertIsNone(cancelled["error"])
        self.assertEqual(cancelled["intentions"], [])
        self.assertEqual(cancelled["state"], queued["state"])
        self.assertTrue(any(entry["content"]["type"] == "action" for entry in cancelled["history"]))
        wizard = self.wizard()
        self.request(wizard, {"type": "snapshot"})
        self.wizard_command(wizard, f"rewind {rewind_target}")
        rewound = self.request(second, {"type": "snapshot"})
        self.assertNotEqual(rewound["branch"], cancelled["branch"])
        self.assertEqual(rewound["intentions"][0]["intention"], identity)
        self.assertEqual(rewound["intentions"][0]["phase"], "suspended")
        self.assertDisclosedStateEqual(rewound["state"], accepted["state"])
        self.assertIsNone(change(second, rewound, "cancel_intention")["error"])
        self.assertIsNone(self.request(first, {"type": "save"})["error"])
        first.stop(); second.stop(); observer.stop(); wizard.stop(); server.stop()
        self.server(wizard=True)
        _, recovered = self.client(WIZARD_TOKEN, actor=SPAWNED)
        self.assertEqual(recovered["branch"], rewound["branch"])
        self.assertEqual(recovered["intentions"], [])
        self.assertDisclosedStateEqual(recovered["state"], rewound["state"])

    def test_queued_move_fails_without_reinterpreting_direction_after_teleport(self):
        self.server(wizard=True, scenario="two-room")
        wizard = self.wizard()
        self.wizard_command(wizard, "actor 75 1 2 1 0")
        first, _ = self.client()
        second, _ = self.client(WIZARD_TOKEN, actor=SPAWNED)
        accepted = self.command(second, {"type": "act", "action": {
            "type": "move", "direction": "east"}})
        self.assertIsNone(accepted["error"])
        identity = accepted["intentions"][0]["intention"]
        self.wizard_command(wizard, f"teleport {SPAWNED} 1 3 1 0")
        moved = self.request(second, {"type": "snapshot"})["state"]["observation"]
        east = {**moved["position"], "x": moved["position"]["x"] + 1}
        self.assertFalse(next(cell for cell in moved["visible_cells"]
                              if cell["position"] == east).get("wall", False))
        self.act(first, {"type": "wait"})
        failed = self.frame(second, lambda frame: lifecycle(frame, identity, "failed"))
        self.assertEqual(failed["intentions"], [])
        self.assertFalse(any(entry["content"]["type"] == "action"
                             for entry in failed["history"]))
        self.assertEqual(failed["state"]["observation"]["tick"], "0")
        second.write(json.dumps({"type": "request", "request": {
            "type": "history", "before": None, "limit": 50}}))
        page = self.frame(second, lambda f: (f.get("message") or {}).get("type") == "history")
        self.assertNotIn("A wall blocks your step.", json.dumps(page["message"]["page"]))

    def test_same_origin_door_closes_between_admission_and_execution(self):
        package = self.directory / "interior-door"
        shutil.copytree(ROOT / "scenarios/two-room", package)
        region_file = package / "regions/1.toml"
        region = tomllib.loads(region_file.read_text(encoding="utf-8"))
        region["doors"].append({"id": 77, "at": [3, 1, 0], "open": True, "height": 2})
        region_file.write_text(toml_source(region), encoding="utf-8")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix),
                                    "validate", package],
                                   capture_output=True, text=True, timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
        server = self.server("--checkpoint-interval", 0, wizard=True, scenario=package)
        wizard = self.wizard()
        self.wizard_command(wizard, "actor 75 1 3 0 0")
        self.wizard_command(wizard, "teleport 1 1 2 1 0")
        closer, first = self.client()
        mover, pending = self.client(WIZARD_TOKEN, actor=SPAWNED)
        view = pending["state"]["observation"]
        start = view["position"]
        before_tick = view["tick"]

        def reachable_door(frame):
            cells = frame["state"]["observation"]["visible_cells"]
            target, = [c["door"] for c in cells if c.get("door") and c["door"]["reachable"]]
            return target

        target = reachable_door(first)
        self.assertTrue(target["open"])
        self.assertTrue(reachable_door(pending)["open"])
        accepted = self.command(mover, {"type": "act", "action": {"type": "move", "direction": "south"}})
        self.assertIsNone(accepted["error"])
        identity = accepted["intentions"][0]["intention"]
        self.assertEqual(accepted["state"]["observation"]["position"], start)
        closed = self.act(closer, {"type": "set_door", "door": target["id"], "open": False})
        self.assertIsNone(closed["error"])
        self.assertFalse(reachable_door(closed)["open"])

        live = []

        def finished(frame):
            body = ((frame.get("message") or {}).get("update") or {}).get("body") or {}
            if body.get("type") == "outcome":
                live.extend(s["text"] for f in body["facts"]["facts"]
                            if f["kind"] == "user_message" for s in f["segments"] if "text" in s)
            return lifecycle(frame, identity, "failed")

        failure = self.frame(mover, finished)
        self.assertEqual(failure["intentions"], [])
        self.assertEqual(failure["state"]["observation"]["position"], start)
        self.assertEqual(failure["state"]["observation"]["tick"], before_tick)
        cue = "A closed door blocks your step."
        self.assertEqual(live.count(cue), 1, live)

        def history_rows(client, before=None):
            return [entry for entry in paged_history(self, client, before) if cue in entry.get("narration", [])]

        stored = history_rows(mover)
        self.assertEqual(len(stored), 1, stored)
        narrated, = stored
        self.assertEqual(narrated["content"], {"type": "narration"})
        self.assertEqual(history_rows(mover, narrated["id"]), [])
        self.assertEqual(history_rows(closer), [])
        self.flush_save(actor=1)
        mover.stop(save=False)
        closer.stop(save=False)
        wizard.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        self.server("--checkpoint-interval", 0, wizard=True, seed=None)
        owner, _ = self.client(WIZARD_TOKEN, actor=SPAWNED)
        self.assertEqual(history_rows(owner), stored)

    def test_queued_door_command_explains_visible_already_closed_door(self):
        self.check_queued_door_command_already_satisfied(open_before=True, checkpoint_interval=0)

    def test_queued_door_command_explains_visible_already_open_door(self):
        self.check_queued_door_command_already_satisfied(open_before=False, checkpoint_interval=1)

    def test_displaced_door_request_does_not_name_current_state_out_of_reach(self):
        self.check_queued_door_command_already_satisfied(open_before=True, displaced=True)

    def check_queued_door_command_already_satisfied(self, *, open_before, displaced=False, checkpoint_interval=0):
        package = self.directory / "interior-door"
        shutil.copytree(ROOT / "scenarios/two-room", package)
        region_file = package / "regions/1.toml"
        region = tomllib.loads(region_file.read_text(encoding="utf-8"))
        region["doors"].append({"id": 77, "at": [3, 1, 0], "open": open_before, "height": 2})
        region_file.write_text(toml_source(region), encoding="utf-8")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix),
                                    "validate", package],
                                   capture_output=True, text=True, timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
        server = self.server("--checkpoint-interval", checkpoint_interval, wizard=True, scenario=package)
        wizard = self.wizard()
        self.wizard_command(wizard, "actor 75 1 3 0 0")
        self.wizard_command(wizard, "teleport 1 1 2 1 0")
        mover, _ = self.client()
        closer, first = self.client(WIZARD_TOKEN, actor=SPAWNED)
        self.assertIsNone(self.act(mover, {"type": "wait"})["error"])
        pending = self.request(mover, {"type": "observe"})
        watcher, watched = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertEqual(watched["state"]["observation"]["position"],
                         pending["state"]["observation"]["position"])
        view = pending["state"]["observation"]
        start = view["position"]

        def reachable_door(frame):
            cells = frame["state"]["observation"]["visible_cells"]
            matching, = [c for c in cells if c.get("door") and c["door"]["reachable"]]
            return matching

        first_cell = reachable_door(first)
        pending_cell = reachable_door(pending)
        self.assertEqual(first_cell["position"], {"x": 0, "y": 1, "z": 0})
        self.assertEqual(pending_cell["position"], {"x": 1, "y": 0, "z": 0})
        target = first_cell["door"]
        pending_target = pending_cell["door"]
        self.assertEqual(target["open"], open_before)
        self.assertEqual(pending_target["open"], open_before)
        change = {"type": "set_door", "door": target["id"], "open": not open_before}
        accepted = self.command(mover, {"type": "act", "action": change | {"door": pending_target["id"]}})
        self.assertIsNone(accepted["error"])
        queued, = accepted["intentions"]
        self.assertEqual(queued["phase"], "queued")
        identity = queued["intention"]
        self.assertEqual(accepted["state"]["observation"]["position"], start)
        if displaced:
            self.wizard_command(wizard, "teleport 1 1 0 0 0")
            displaced_view = self.request(mover, {"type": "snapshot"})["state"]["observation"]
            self.assertFalse(any((c.get("door") or {}).get("reachable")
                                 for c in displaced_view["visible_cells"]))
        changed = self.act(closer, change)
        self.assertIsNone(changed["error"])
        self.assertEqual(reachable_door(changed)["door"]["open"], not open_before)
        # The faster closer has one more turn before the queued command is due.
        self.assertIsNone(self.act(closer, {"type": "wait"})["error"])

        live = []

        def finished(frame):
            body = ((frame.get("message") or {}).get("update") or {}).get("body") or {}
            if body.get("type") == "outcome":
                live.extend(s["text"] for f in body["facts"]["facts"]
                            if f["kind"] == "user_message" for s in f["segments"] if "text" in s)
            return lifecycle(frame, identity, "failed")

        failure = self.frame(mover, finished)
        self.assertEqual(failure["intentions"], [])
        if not displaced:
            self.assertEqual(failure["state"]["observation"]["position"], start)

        if not displaced:
            snapshot = self.request(mover, {"type": "snapshot"})
            self.assertEqual(reachable_door(snapshot)["door"]["open"], not open_before)
        if not displaced:
            watched_now = self.request(watcher, {"type": "observe"})
            watched_cell, = [cell for cell in watched_now["state"]["observation"]["visible_cells"]
                             if cell["position"] == pending_cell["position"]]
            self.assertEqual(watched_cell["door"]["open"], not open_before)
        cue = "The door is already closed." if open_before else "The door is already open."
        count = 0 if displaced else 1
        with self.subTest(surface="live"):
            self.assertEqual(live.count(cue), count, live)

        def page(observer, scope, before=None):
            observer.write(json.dumps({"type": "request", "request":
                scope | {"before": before, "limit": 1}}))
            result = self.frame(observer, lambda f: (f.get("message") or {}).get("type")
                                in ("history", "error"))
            ready = self.frame(observer, lambda f: f["type"] == "ready")
            message = result["message"]
            if message["type"] == "error":
                self.assertIsNotNone(ready["error"])
                return message["code"], message["message"]
            self.assertIsNone(ready["error"])
            return message["page"]

        def history_rows(client, before=None):
            return [entry for entry in paged_history(self, client, before) if cue in entry.get("narration", [])]

        stored = history_rows(mover)
        with self.subTest(surface="history"):
            self.assertEqual(len(stored), count, stored)
            if stored:
                narrated, = stored
                self.assertEqual(narrated["content"]["type"], "private_narration")
                self.assertEqual(narrated["audience"], "private")
                self.assertEqual(history_rows(mover, narrated["id"]), [])
        self.assertEqual(history_rows(closer), [])

        scopes = ({"type": "history"},
                  {"type": "history_branch", "branch": pending["branch"]})

        def spectator_pages(spectator, owner):
            rows = paged_history(self, spectator)
            self.assertNotIn(cue, "\n".join(spectator.transcript))
            pages = [page(spectator, scope) for scope in scopes]
            for scope, seen in zip(scopes, pages):
                self.assertIsInstance(seen, dict, seen)
                if stored:
                    private_id = stored[0]["id"]
                    self.assertFalse(any(row["id"] == private_id for row in rows))
                    self.assertNotEqual(seen["older_before"], private_id)
                    self.assertIsInstance(page(owner, scope, private_id), dict)
                    unrelated = private_id[:-1] + ("a" if private_id[-1] != "a" else "b")
                    rejected = page(spectator, scope, private_id)
                    self.assertIsInstance(rejected, tuple)
                    self.assertEqual(rejected, page(spectator, scope, unrelated))
            return rows, pages

        watched_history = spectator_pages(watcher, mover)
        self.flush_save(actor=1)
        for client in (mover, closer, watcher, wizard):
            client.stop(save=False)
        server.stop(save=False)
        from checkpoint_payload import read_records
        with sqlite3.connect(self.save) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM checkpoint").fetchone(),
                             (int(checkpoint_interval > 0),))
            records = read_records(db)
        failed, = [row for row in records if row["entry"]["content"]["type"] == "intention_failed"
                   and row["entry"]["content"]["admission"] == queued["entry_id"]]
        self.assertEqual(failed["before_tick"], failed["after_tick"])
        feedback = [fact for row in records
                    for fact in (row.get("hooks") or {}).get("committed_action_feedback", [])
                    if fact["kind"] == "interrupted"]
        self.assertEqual(feedback, [] if displaced else [{
            "kind": "interrupted", "actor": 1, "intention": failed["entry"]["content"]["intention"],
            "reason": "door_already_closed" if open_before else "door_already_open",
        }])
        shutil.rmtree(package)
        self.server("--checkpoint-interval", checkpoint_interval, wizard=True, seed=None)
        owner, _ = self.client()
        reopened_watcher, _ = self.client(SPECTATOR_TOKEN, observe=True)
        with self.subTest(surface="replay"):
            restored = history_rows(owner)
            self.assertEqual(len(restored), count, restored)
            self.assertEqual(restored, stored)
            self.assertEqual(spectator_pages(reopened_watcher, owner), watched_history)

    def test_queued_step_does_not_blame_a_wall_beside_its_displaced_origin(self):
        server = self.server("--checkpoint-interval", 0, wizard=True, scenario="two-room")
        wizard = self.wizard()
        self.wizard_command(wizard, "actor 75 1 2 1 0")
        first, _ = self.client()
        second, _ = self.client(WIZARD_TOKEN, actor=SPAWNED)
        accepted = self.command(second, {"type": "act", "action": {
            "type": "move", "direction": "east"}})
        self.assertIsNone(accepted["error"])
        identity = accepted["intentions"][0]["intention"]

        # The ordinary east step was open at admission. Change the starting
        # position before the actor gets a turn, leaving an actual visible wall
        # east of the new tile, not in the step that was committed.
        self.wizard_command(wizard, f"teleport {SPAWNED} 1 4 0 0")
        at_failure = self.request(second, {"type": "snapshot"})
        view = at_failure["state"]["observation"]
        def east_cell(observation):
            pos = observation["position"]
            east = {**pos, "x": pos["x"] + 1}
            return next(cell for cell in observation["visible_cells"] if cell["position"] == east)

        self.assertFalse(east_cell(accepted["state"]["observation"]).get("wall", False))
        self.assertTrue(east_cell(view).get("wall", False))

        messages = []

        def finished(frame):
            update = (frame.get("message") or {}).get("update") or {}
            body = update.get("body") or {}
            if body.get("type") == "outcome":
                messages.extend(fact for fact in body["facts"]["facts"]
                                if fact["kind"] == "user_message")
            return lifecycle(frame, identity, "failed")

        self.act(first, {"type": "wait"})
        failed = self.frame(second, finished)
        self.assertEqual(failed["intentions"], [])
        self.assertEqual(failed["state"]["observation"]["tick"], view["tick"])
        self.assertEqual(failed["state"]["observation"]["position"], view["position"])

        reason = "A wall blocks your step."

        def wall_entries(client, before=None):
            return [entry for entry in paged_history(self, client, before) if reason in entry.get("narration", [])]

        self.assertNotIn(reason, json.dumps(messages))
        self.assertEqual(wall_entries(second), [])
        self.assertEqual(wall_entries(first), [])
        self.flush_save(actor=1)
        first.stop(save=False)
        second.stop(save=False)
        wizard.stop(save=False)
        server.stop(save=False)
        self.server("--checkpoint-interval", 0, wizard=True, seed=None)
        reopened, _ = self.client(WIZARD_TOKEN, actor=SPAWNED)
        self.assertEqual(wall_entries(reopened), [])

    def test_acceptance_precedes_effect_and_spectator_receives_ordered_resolution(self):
        self.server(scenario="travel")
        player, initial = self.client()
        watcher, _ = self.client(SPECTATOR_TOKEN)
        player.write(json.dumps({"type": "act", "action": {"type": "move", "direction": "east"}}))
        accepted = self.frame(player, lambda frame: (frame.get("message") or {}).get("type") == "ack")
        receipt = accepted["message"]["receipt"]
        self.assertEqual(receipt["type"], "admitted")
        self.assertEqual(receipt["phase"], "queued")
        self.assertIsInstance(receipt["intention"], str)
        self.assertEqual(accepted["state"], initial["state"])
        self.assertEqual(accepted["intentions"][0]["intention"], receipt["intention"])
        resolved_status = self.frame(player, lambda frame: lifecycle(frame, receipt["intention"], "resolved"))
        self.assertEqual(resolved_status["intentions"], [])
        resolved = self.request(player, {"type": "observe"})
        self.assertIsNone(resolved["error"])
        self.assertGreater(int(resolved["state"]["revision"]), int(initial["state"]["revision"]))
        self.assertGreater(int(resolved["state"]["observation"]["tick"]), int(initial["state"]["observation"]["tick"]))
        self.assertEqual(resolved["intentions"], [])
        queued_watch = self.frame(watcher, lambda frame: lifecycle(frame, receipt["intention"], "queued"))
        self.assertSpectatorStateEqual(queued_watch["state"], initial["state"])
        resolved_status = self.frame(watcher, lambda frame: lifecycle(frame, receipt["intention"], "resolved"))
        self.assertEqual(resolved_status["intentions"], [])
        resolved_watch = self.request(watcher, {"type": "observe"})
        self.assertIsNone(resolved_watch["error"])
        self.assertSpectatorStateEqual(resolved_watch["state"], resolved["state"])
        self.assertEqual(resolved_watch["intentions"], [])

    def combat_pair(self, case, *, dark_landing=False, forced_miss=False, hallucination=False):
        package = self.directory / case
        shutil.copytree(ROOT / "scenarios/tests/dungeon-loop", package)
        path = package / "regions/1.toml"
        region = path.read_text(encoding="utf-8")
        ai = 'controller = "ai", ai = "tactical"'
        self.assertEqual(region.count(ai), 1)
        region = region.replace(ai, 'controller = "external"')
        if dark_landing:
            region += "\n[[lighting]]\nat = [3,1,0]\nlit = false\n"
        path.write_text(region, encoding="utf-8")
        if forced_miss:
            path = package / "scenario.toml"
            manifest = path.read_text(encoding="utf-8")
            bonus = "bonus = 100, wind_up = 20"
            self.assertEqual(manifest.count(bonus), 1)
            path.write_text(manifest.replace(bonus, "bonus = -100, wind_up = 20"), encoding="utf-8")
        if hallucination:
            rules = package / "rules.toml"
            production = tomllib.loads((ROOT / "scenarios/rogue/rules.toml").read_text(encoding="utf-8"))
            condition, = [row for row in production["overrides"]
                          if row["path"] == ["conditions", "rogue.hallucinating"]]
            rules.write_text(rules.read_text(encoding="utf-8")
                             + "\n" + toml_source({"overrides": [condition]}), encoding="utf-8")
        validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix),
                                    "validate", package],
                                   capture_output=True, text=True, timeout=30)
        self.assertEqual(validated.returncode, 0, validated.stdout + validated.stderr)
        server = self.server("--checkpoint-interval", 0, wizard=True, scenario=package)
        # Only the second actor's attachment uses wizard authority. Neither
        # actor uses wizard actions: normal movement crosses the reach boundary.
        return package, server, self.client(), self.client(WIZARD_TOKEN, actor=2)

    def admit_melee(self, client, view, name):
        target, = [a for a in view["visible_actors"]
                   if a["name"] == name and a["position"]["z"] == 0]
        result = self.command(client, {"type": "act", "action": {
            "type": "use_ability", "id": "basic_melee",
            "invocation": {"aim": {"kind": "actor_target", "target": target["id"]},
                           "weapon": {"kind": "default"}},
            "supplies": {"kind": "carried"}}})
        self.assertIsNone(result["error"], result["error"])
        queued, = result["intentions"]
        self.assertEqual(queued["phase"], "queued")
        return target, queued["intention"]

    def finish_melee(self, client, identity):
        facts = []

        def terminal(frame):
            body = ((frame.get("message") or {}).get("update") or {}).get("body") or {}
            if body.get("type") == "outcome":
                facts.extend(body["facts"]["facts"])
            return any(lifecycle(frame, identity, phase)
                       for phase in ("failed", "resolved", "paused", "cancelled", "suspended"))

        frame = self.frame(client, terminal)
        status = frame["message"]["update"]["body"]["status"]
        view = self.request(client, {"type": "observe"})["state"]["observation"]
        return status["phase"], frame["intentions"], view, facts

    @staticmethod
    def message_lines(facts):
        return [segment["text"] for fact in facts if fact["kind"] == "user_message"
                for segment in fact["segments"] if "text" in segment]

    def reopened_history(self, package, server, delver, guard, owner, *, interruption=None):
        self.flush_save(actor=1)
        delver.stop(save=False)
        guard.stop(save=False)
        server.stop(save=False)
        shutil.rmtree(package)
        if interruption is not None:
            from contextlib import closing

            from checkpoint_payload import read_records

            row_id, target_name, settled_elsewhere = interruption
            with closing(sqlite3.connect(self.save)) as db:
                self.assertEqual(db.execute("SELECT count(*) FROM checkpoint").fetchone(), (0,))
                entries = read_records(db)
            admitted, = [row["entry"]["content"]["intention"] for row in entries
                         if row["entry"]["actor"] == owner
                         and row["entry"]["content"]["type"] == "intention_admitted"]
            settled, = [row for row in entries if row["entry"]["id"] == row_id]
            self.assertEqual(settled["entry"]["actor"] != owner, settled_elsewhere)
            self.assertEqual(settled["hooks"]["committed_action_feedback"], [{
                "kind": "interrupted", "actor": owner, "intention": admitted,
                "reason": {"melee_out_of_reach": {"target_name": target_name}},
            }])
        self.server("--checkpoint-interval", 0, wizard=True, seed=None)
        restored, _ = (self.client() if owner == 1 else self.client(WIZARD_TOKEN, actor=2))
        return paged_history(self, restored)

    def assert_retreat_failure(self, identity, attacker, initial, target, delta, expected_starts):
        phase, pending, view, facts = self.finish_melee(attacker, identity)
        self.assertEqual(phase, "failed")
        self.assertEqual(pending, [])
        self.assertEqual(view["tick"], initial["tick"])
        visible, = [a for a in view["visible_actors"]
                    if a["name"] == target["name"] and a["position"]["z"] == 0]
        self.assertEqual(visible["position"]["x"], target["position"]["x"] + delta)
        self.assertFalse(any(fact["kind"] == "combat" for fact in facts))
        history = paged_history(self, attacker)
        self.assertEqual([row["content"]["event"]["type"] for row in history
                          if row["content"]["type"] == "action"], ["ability_started"] * expected_starts)
        cue = f'The {target["name"]} is out of reach before you strike.'
        records = [row for row in history if cue in row.get("narration", [])]
        self.assertEqual((self.message_lines(facts).count(cue), len(records)), (1, 1))
        return cue, records

    def assert_retreat_privacy(self, watcher, cue, records):
        # Reading History also drains the preceding live outcome on this connection.
        rows = paged_history(self, watcher)
        leaked = [line for frame in watcher.transcript for line in json.loads(frame).get("narration", [])
                  if line == cue]
        self.assertEqual(leaked, [], "private failure appeared live")
        self.assertNotIn(records[0]["id"], [row["id"] for row in rows])
        self.assertEqual(records[0]["audience"], "private")
        self.assertEqual(records[0]["content"]["type"], "private_narration")
        return rows

    def test_visible_retreat_before_queued_melee_starts(self):
        package, server, (delver, _), (guard, current) = self.combat_pair("queued-melee-retreat")
        initial = current["state"]["observation"]
        watcher, watched = self.client(SPECTATOR_TOKEN, observe=True, actor=2)
        self.assertFalse(watched["has_control"])
        aim, identity = self.admit_melee(guard, initial, "delver")
        movement = self.act(delver, {"type": "move", "direction": "west"})
        self.assertIsNone(movement["error"], movement["error"])
        cue, records = self.assert_retreat_failure(identity, guard, initial, aim, -1, 0)
        self.assertFalse(any(cue in r.get("narration", []) for r in paged_history(self, delver)))
        watched_history = self.assert_retreat_privacy(watcher, cue, records)
        watcher.stop(save=False)
        restored = self.reopened_history(package, server, delver, guard, 2,
                                         interruption=(records[0]["id"], aim["name"], False))
        self.assertEqual([r for r in restored if cue in r.get("narration", [])], records)
        reopened, _ = self.client(SPECTATOR_TOKEN, observe=True, actor=2)
        self.assertEqual(self.assert_retreat_privacy(reopened, cue, records), watched_history)

    def test_visible_retreat_during_committed_melee_windup(self):
        package, server, (delver, current), (guard, _) = self.combat_pair("started-melee-retreat")
        initial = current["state"]["observation"]
        watcher, watched = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertFalse(watched["has_control"])
        aim, identity = self.admit_melee(delver, initial, "ruin guard")
        self.frame(delver, lambda frame: lifecycle(frame, identity, "started"))
        movement = self.act(guard, {"type": "move", "direction": "east"})
        self.assertIsNone(movement["error"], movement["error"])
        cue, records = self.assert_retreat_failure(identity, delver, initial, aim, 1, 1)
        self.assertFalse(any(cue in r.get("narration", []) for r in paged_history(self, guard)))
        watched_history = self.assert_retreat_privacy(watcher, cue, records)
        watcher.stop(save=False)
        restored = self.reopened_history(package, server, delver, guard, 1,
                                         interruption=(records[0]["id"], aim["name"], True))
        self.assertEqual([r for r in restored if cue in r.get("narration", [])], records)
        reopened, _ = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertEqual(self.assert_retreat_privacy(reopened, cue, records), watched_history)

    def test_visible_retreat_during_hallucination_explains_reach_without_naming_target(self):
        package, server, (delver, current), (guard, _) = self.combat_pair(
            "partly-disclosed-melee-retreat", hallucination=True)
        initial = current["state"]["observation"]
        watcher, _ = self.client(SPECTATOR_TOKEN, observe=True)
        aim, identity = self.admit_melee(delver, initial, "ruin guard")
        self.frame(delver, lambda frame: lifecycle(frame, identity, "started"))
        wizard = self.wizard()
        self.wizard_command(wizard, "condition apply 1 rogue.hallucinating 1000")
        self.assertIsNone(self.act(guard, {"type": "move", "direction": "east"})["error"])
        phase, pending, view, facts = self.finish_melee(delver, identity)
        self.assertEqual((phase, pending, view["tick"]), ("failed", [], initial["tick"]))
        self.assertTrue(any(row["condition"]["id"] == "rogue.hallucinating"
                            for row in view["combat"]["own_stats"]["conditions"]))
        visible, = [row for row in view["visible_actors"] if row["id"] == aim["id"]
                    and row["position"]["z"] == 0]
        self.assertEqual(visible["position"]["x"], aim["position"]["x"] + 1)
        self.assertEqual(visible["name"], "", "the target is trackable but unnamed at failure")
        self.assertFalse(any(fact["kind"] == "combat" for fact in facts))
        cue = "Your target is out of reach before you strike."
        live = [line for line in self.message_lines(facts) if "out of reach" in line]
        self.assertEqual(live, [cue])
        records = [row for row in paged_history(self, delver)
                   if cue in row.get("narration", [])]
        record, = records
        self.assertEqual(record["narration"], [cue])
        watched_history = self.assert_retreat_privacy(watcher, cue, records)
        watcher.stop(save=False)
        wizard.stop(save=False)
        restored = self.reopened_history(package, server, delver, guard, 1,
                                         interruption=(record["id"], None, True))
        self.assertEqual([r for r in restored if r["id"] == record["id"]], records)
        reopened, _ = self.client(SPECTATOR_TOKEN, observe=True)
        self.assertEqual(self.assert_retreat_privacy(reopened, cue, records), watched_history)

    def test_retreat_into_darkness_does_not_disclose_hidden_cause(self):
        package, server, (delver, current), (guard, _) = self.combat_pair(
            "dark-melee-retreat", dark_landing=True)
        initial = current["state"]["observation"]
        aim, identity = self.admit_melee(delver, initial, "ruin guard")
        self.frame(delver, lambda frame: lifecycle(frame, identity, "started"))
        movement = self.act(guard, {"type": "move", "direction": "east"})
        self.assertIsNone(movement["error"], movement["error"])
        phase, pending, view, facts = self.finish_melee(delver, identity)
        self.assertEqual((phase, pending, view["tick"]), ("failed", [], initial["tick"]))
        self.assertFalse(any(a["name"] == aim["name"] for a in view["visible_actors"]))
        failures = [f for f in facts if f["kind"] == "own_work_changed" and f["change"]["kind"] == "failed"]
        self.assertEqual(len(failures), 1)
        self.assertFalse(any("out of reach" in line for line in self.message_lines(facts)))
        restored = self.reopened_history(package, server, delver, guard, 1)
        self.assertFalse(any("out of reach" in line for row in restored for line in row.get("narration", [])))

    def test_in_range_miss_is_not_failed_melee_work(self):
        _, _, (delver, current), (guard, _) = self.combat_pair("ordinary-melee-miss", forced_miss=True)
        aim, identity = self.admit_melee(delver, current["state"]["observation"], "ruin guard")
        self.frame(delver, lambda frame: lifecycle(frame, identity, "started"))
        wait = self.act(guard, {"type": "wait"})
        self.assertIsNone(wait["error"], wait["error"])
        phase, pending, view, facts = self.finish_melee(delver, identity)
        self.assertEqual((phase, pending), ("resolved", []))
        visible, = [a for a in view["visible_actors"]
                    if a["name"] == aim["name"] and a["position"]["z"] == 0]
        self.assertEqual(visible["position"], aim["position"])
        self.assertEqual([f["event"]["outcome"] for f in facts if f["kind"] == "combat"], ["miss"])
        self.assertFalse(any(f["kind"] in ("user_message", "own_work_changed") for f in facts))

class IntentionNativeProcesses(ProcessTestCase):
    graphical = True

    def test_completed_action_clears_queue_and_refreshes_presented_status(self):
        self.server(scenario="travel")
        window, initial = self.window()
        completed = self.key(window, "wait")
        self.assertEqual(completed["intentions"], [])
        self.assertIsNone(completed["action_hint"])
        self.assertEqual(completed["status"], "")
        previous = {entry["id"] for entry in initial["history"]}
        def committed_wait(frame):
            return any(entry["id"] not in previous
                       and entry["actor"] == initial["state"]["observation"]["actor"]
                       and entry["content"].get("event") == {"type": "waited"}
                       for entry in frame["history"])
        if not committed_wait(completed):
            completed = self.ascii_frame(window, committed_wait)
        actions = [entry for entry in completed["history"]
                   if entry["id"] not in previous and entry["content"]["type"] == "action"]
        self.assertEqual(len(actions), 1)
        self.assertEqual(actions[0]["content"]["event"], {"type": "waited"})
        self.assertEqual(actions[0]["tick"], initial["state"]["observation"]["tick"])
        self.assertEqual(completed["intentions"], [])
        self.assertIsNone(completed["action_hint"])
        self.assertEqual(completed["status"], "")

    def test_native_resume_and_cancel_keys_preserve_original_queue_identity(self):
        self.server(wizard=True)
        wizard = self.wizard()
        self.wizard_command(wizard, "actor 75 1 2 1 0")
        self.client()  # Keep actor 1 due, so the spawn's work remains queued.
        second, _ = self.client(WIZARD_TOKEN, actor=SPAWNED)
        accepted = self.command(second, {"type": "act", "action": {"type": "wait"}})
        identity = accepted["intentions"][0]["intention"]
        self.request(second, {"type": "release_control"})
        self.frame(second, lambda frame: lifecycle(frame, identity, "suspended"))
        second.stop()
        window = self.launch("tor-client-ascii", ["--connect", self.address, "--actor", str(SPAWNED),
            "--report-frames"], token=WIZARD_TOKEN)
        initial = self.ascii_frame(window, lambda frame: frame["state"] is not None
            and frame["has_control"] and not frame["busy"])
        self.assertEqual(initial["intentions"][0]["intention"], identity)
        self.assertEqual(initial["intentions"][0]["phase"], "suspended")
        self.assertIn("F8 resume", initial["action_hint"])
        key = self.native_keys(window)
        key("F8", True)
        try:
            resumed = self.ascii_frame(window, lambda frame: not frame["busy"]
                and any(status["intention"] == identity and status["phase"] == "queued"
                        for status in (frame.get("intentions") or [])))
        finally:
            key("F8", False)
        self.assertEqual(resumed["state"], initial["state"])
        self.assertIn("F9 cancel", resumed["action_hint"])
        key("F9", True)
        try:
            cancelled = self.ascii_frame(window, lambda frame: not frame["busy"]
                and frame.get("intentions") == [])
        finally:
            key("F9", False)
        self.assertEqual(cancelled["state"], initial["state"])
        self.assertEqual(cancelled["history"], initial["history"])
        self.assertIsNone(cancelled["action_hint"])
