"""Actual clients play a streaming game across detached halls, save, restart,
reconnect, spectate and rewind. Artifact-backed saves retain lazy compiled input
dependencies; saves without an artifact capture their authored inputs up front.
Fixtures select that mode explicitly, independent of ignored local .compiled
directories. See docs/architecture/streaming.md and the scenario package guide.
"""
import json
import os
import shutil
import sqlite3
import subprocess
import time
import unittest
from contextlib import closing

from checkpoint_payload import (
    encode_package_index, encode_region_source, read_package_index, read_region_sources,
)
from perceived_facts import item_name
from process_harness import ProcessTestCase, TOKEN, SPECTATOR_TOKEN, WIZARD_TOKEN, package_path













SCENARIO = "streaming-corridor"
# Two authored halls around two generated caves. Each cave's entries share a
# row, so walking east from the start hall's portal always crosses it.
GENERATED = "generated-filler"
# From the start into the first cave, and through both caves to the far hall.
INTO_CAVE = 20
THROUGH_CAVES = 35
# From the start (x = 2 in hall 1) to the middle of hall 4. There, at the
# default radii, hall 1 is detached and hall 6 is built but frozen.
TO_HALL_4 = 76


class StreamingFixture:
    def corridor_package(self, *, compiled):
        package = self.directory / "package"
        shutil.copytree(package_path(SCENARIO), package, ignore=shutil.ignore_patterns(".compiled"))
        self.assertFalse((package / ".compiled").exists())
        if compiled:
            validated = subprocess.run([self.bin / ("tor-scenario" + self.suffix), "validate", package],
                                       capture_output=True, text=True, encoding="utf-8", timeout=30)
            self.assertEqual(validated.returncode, 0, validated.stderr)
            self.assertTrue((package / ".compiled").is_dir())
        return package


    def copied_inputs(self):
        with closing(sqlite3.connect(self.save)) as db:
            return read_region_sources(db)


    def saved_corridor(self, *, compiled, checkpoint_interval=4):
        package = self.corridor_package(compiled=compiled)
        server = self.server("--checkpoint-interval", checkpoint_interval, scenario=package, seed=5)
        # Long walks assert current state/history, never accumulated diagnostic memory.
        player, _ = self.client(omit_memory=True, compact_background=True)
        far = self.walk(player, "east", 20)
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        player.stop()
        server.stop()
        if compiled:
            self.assertLess(len(self.copied_inputs()), 7, "unvisited inputs must still need the bundle")
        else:
            self.assertEqual([row[0] for row in self.copied_inputs()], list(range(1, 8)))
        return package, far


    def relocated_compiled_corridor(self, *, checkpoint_interval=4):
        package, far = self.saved_corridor(compiled=True, checkpoint_interval=checkpoint_interval)
        moved = self.directory / "moved"
        package.rename(moved)
        return moved, far


    def refuse_resume(self, message, *, scenario=None):
        env = {k: v for k, v in os.environ.items() if k not in ("TOR_WIZARD_TOKEN", "TOR_SPECTATOR_TOKEN")}
        env["TOR_SERVER_TOKEN"] = TOKEN
        before = self.save.read_bytes()
        refused = subprocess.run([self.bin / ("tor-server" + self.suffix), "--listen", "127.0.0.1:0",
            "--save", self.save, *(["--scenario", scenario] if scenario else [])],
            env=env, capture_output=True, text=True, encoding="utf-8", timeout=15)
        (self.directory / "refused-resume.stdout.log").write_text(refused.stdout, encoding="utf-8")
        (self.directory / "refused-resume.stderr.log").write_text(refused.stderr, encoding="utf-8")
        self.assertNotEqual(refused.returncode, 0)
        self.assertNotIn('"address"', refused.stdout)
        self.assertIn(message, refused.stderr)
        self.assertEqual(self.save.read_bytes(), before)
        return refused


    def streaming_server(self, wizard=False, scenario=SCENARIO):
        """A streaming game that checkpoints every four actions."""
        return self.server("--checkpoint-interval", 4, wizard=wizard, scenario=scenario, seed=5)


    def walk(self, client, direction, steps):
        for _ in range(steps):
            moved = self.act(client, {"type": "move", "direction": direction})
            self.assertIsNone(moved.get("error"), moved)
        return moved


    def east_through(self, client, steps):
        """Walk east. The server runs the caves' rats between the
        character's turns, so a move may come before the character is ready:
        try again shortly. While the character is ready, game time waits for
        it, so a fresh snapshot then shows whether a rat blocks the way, and
        the walk waits a turn only then: the same commands every run."""
        for _ in range(steps):
            for _ in range(200):
                moved = self.act(client, {"type": "move", "direction": "east"})
                if moved.get("error") is None:
                    break
                now = self.request(client, {"type": "snapshot"})["state"]["observation"]
                east = {"x": 1, "y": 0, "z": 0}
                if now["ready"] and any(a["position"] == east for a in now["visible_actors"]):
                    self.assertIsNone(self.act(client, {"type": "wait"}).get("error"))
                else:
                    time.sleep(0.05)
            else:
                self.fail("blocked for good: " + str(moved.get("error")))
        # Admission/start is not the final display boundary. The spectator may
        # coalesce intermediate rat turns, so compare only the stable ready view.
        for _ in range(200):
            settled = self.request(client, {"type": "observe"})
            self.assertIsNone(settled["error"])
            if settled["state"]["observation"]["ready"] and not settled["intentions"]:
                return settled
            time.sleep(0.05)
        self.fail("character did not become ready after crossing the caves")


    def rows(self):
        with closing(sqlite3.connect(self.save)) as db:
            return db.execute("SELECT count(*) FROM regions").fetchone()[0]


    def restart_after_kill(self):
        # Windows releases a killed process's file locks asynchronously, so
        # the save lock may still be held for a moment.
        for _ in range(50):
            try:
                return self.streaming_server()
            except AssertionError as error:
                if "cannot be locked" not in str(error):
                    raise
                time.sleep(0.1)
        return self.streaming_server()


    @staticmethod
    def pebble(frame):
        return [i for i in frame["state"]["observation"]["ground_items"] if i["item"]["name"] == "pebble"]


    def palette_of(self, client):
        """The next palette message a headless client printed."""
        frame = self.frame(client, lambda f: (f.get("message") or {}).get("type") == "palette")
        return frame["message"]



class StreamingProcesses(StreamingFixture, ProcessTestCase):
    def test_saved_inputs_without_a_bundle_resume_after_sources_are_deleted(self):
        package, far = self.saved_corridor(compiled=False)
        for region, compiled in self.copied_inputs():
            self.assertEqual(compiled["format"], 12)
            self.assertEqual(compiled["region"]["id"], region)
        shutil.rmtree(package)
        server = self.server(seed=None)
        player, resumed = self.client(omit_memory=True, compact_background=True)
        self.assertDisclosedStateEqual(resumed["state"], far["state"])
        self.assertEqual(resumed["history"], far["history"])
        # Continue into previously unvisited halls without a source or bundle.
        continued = self.walk(player, "east", 20)
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        player.stop()
        server.stop()
        self.server(seed=None)
        _, restored = self.client()
        self.assertDisclosedStateEqual(restored["state"], continued["state"])
        self.assertEqual(restored["history"], continued["history"])


    def test_missing_compiled_bundle_refuses_until_matching_relocated_inputs_are_named(self):
        moved, far = self.relocated_compiled_corridor()
        refused = self.refuse_resume("isn't available")
        self.assertIn("--scenario", refused.stderr)
        self.streaming_server(scenario=moved)
        player, resumed = self.client(omit_memory=True, compact_background=True)
        self.assertDisclosedStateEqual(resumed["state"], far["state"])
        self.walk(player, "east", 20)
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        self.assertEqual([row[0] for row in self.copied_inputs()], [1, 2, 3, 4, 5, 6])


    def test_corrupt_saved_input_is_not_replaced_by_a_matching_relocated_bundle(self):
        # Full replay must demand the input; a checkpoint can restore existing
        # terrain without reading the original construction input again.
        moved, _ = self.relocated_compiled_corridor(checkpoint_interval=0)
        with closing(sqlite3.connect(self.save)) as db:
            region, compiled = read_region_sources(db)[0]
            compiled["region"]["name"] = "tampered compiled input"
            raw = json.dumps(compiled, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
            db.execute("UPDATE region_sources SET source=? WHERE region=?",
                       (encode_region_source(region, raw, compress=True), region))
            db.commit()
        # The intact moved bundle must never mask a corrupt save-owned input.
        self.refuse_resume("Compiled region input hash mismatch", scenario=moved)


    def test_oversized_saved_index_chunk_rejects_restart_without_changing_save(self):
        server = self.server(scenario="two-room")
        player, _ = self.client()
        self.act(player, {"type": "wait"})
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        player.stop()
        server.stop()
        with sqlite3.connect(self.save) as db:
            raw = read_package_index(db)
            self.assertIsNotNone(raw)
            # Valid JSON with identical facts/hash after parsing; only the
            # stored package index's byte bound is violated.
            padded = raw + b" " * (64 * 1024 * 1024 + 1 - len(raw))
            db.execute("UPDATE package SET payload=?1 WHERE slot=1",
                       (encode_package_index(padded, compress=True),))
        before = self.save.read_bytes()
        rejected = self.launch("tor-server", ["--listen", "127.0.0.1:0", "--save", self.save])
        try:
            status = rejected.child.wait(timeout=10)
        except subprocess.TimeoutExpired:
            listening = rejected.until(lambda line: line.startswith("{"), seconds=2)
            self.assertIn("address", json.loads(listening))
            self.fail("server advertised a listener after accepting an oversized saved-index chunk")
        self.assertNotEqual(status, 0)
        self.assertEqual(self.save.read_bytes(), before)


    def test_drained_source_copies_do_not_exhaust_small_save_queue(self):
        package = self.corridor_package(compiled=True)

        def start():
            return self.server("--checkpoint-interval", 4, "--save-queue-bytes", 1024,
                scenario=package, seed=5)

        def assert_history_view(shown, controlled):
            # The pebble encounter belongs to the character's History, not
            # the spectator stream. Every other field and row must match.
            expected = []
            saw_encounter = False
            for row in controlled["history"]:
                event = row["content"].get("event", {})
                direction = event.get("direction")
                if (event.get("type") == "moved" and direction in ("east", "west")
                        and row.get("facts") == [{"kind": "item_found", "direction": direction,
                                                  "item": item_name("pebble"), "quantity": "1"}]):
                    row = {key: value for key, value in row.items() if key != "facts"}
                    saw_encounter = True
                expected.append(row)
            self.assertEqual(shown["history"], expected)
            return saw_encounter

        server = start()
        player, _ = self.client(omit_memory=True, compact_background=True)
        observer, _ = self.client(SPECTATOR_TOKEN, omit_memory=True, compact_background=True)
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        initial_copies = len(self.copied_inputs())
        self.assertGreater(initial_copies, 0)
        self.assertLess(initial_copies, 7, "the fixture must not capture all inputs before queue pressure")
        saw_encounter = False
        for _ in range(TO_HALL_4):
            self.assertIsNone(self.request(player, {"type": "save"})["error"])
            moved = self.act(player, {"type": "move", "direction": "east"})
            self.assertIsNone(moved.get("error"), moved.get("error"))
            shown = self.frame(observer,
                lambda f: f.get("state", {}).get("observation", {}).get("tick")
                    == moved["state"]["observation"]["tick"])
            self.assertSpectatorStateEqual(shown["state"], moved["state"])
            saw_encounter |= assert_history_view(shown, moved)
        self.assertTrue(saw_encounter, "the route must exercise character-only narration")
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        expected = self.request(player, {"type": "snapshot"})["state"]
        self.assertGreater(len(self.copied_inputs()), initial_copies)
        player.stop()
        observer.stop()
        server.stop()
        start()
        player, resumed = self.client()
        self.assertDisclosedStateEqual(resumed["state"], expected)
        observer, seen = self.client(SPECTATOR_TOKEN)
        self.assertSpectatorStateEqual(seen["state"], expected)
        continued = self.act(player, {"type": "move", "direction": "west"})
        self.assertIsNone(continued.get("error"), continued)
        shown = self.frame(observer,
            lambda f: f.get("state", {}).get("observation", {}).get("tick")
                == continued["state"]["observation"]["tick"])
        self.assertSpectatorStateEqual(shown["state"], continued["state"])
        assert_history_view(shown, continued)
        self.assertIsNone(self.request(player, {"type": "save"})["error"])


    def test_palettes_reach_real_clients_whole_on_attach_and_on_request(self):
        """Delta palettes, which need regions farther apart than this
        fixture's default radii reach, are covered over WebSocket in
        crates/server/tests/it/palettes.rs."""
        self.streaming_server(scenario=GENERATED)
        everything = {"terrain.floor.stone", "terrain.wall.stone", "terrain.floor.cave",
            "terrain.wall.cave", "creature.animal.rodent.rat", "item.currency.coin", "terrain.floor.marble",
            "terrain.wall.marble", "creature.humanoid.human.delver"}
        # Observing sends no control request, so the palette that follows
        # attaching comes after the ready line rather than inside it.
        player = self.launch("tor-client-headless", ["--connect", self.address, "--observe"])
        first = self.frame(player, lambda f: f["type"] == "ready")
        palette = self.palette_of(player)
        self.assertIsNone(palette["request_id"])
        self.assertEqual(palette["palette"]["revision"], '1')
        self.assertEqual(palette["palette"]["body"]["type"], "full")
        self.assertEqual(set(palette["palette"]["body"]["assets"]), everything)
        cells = first["state"]["observation"]["visible_cells"]
        self.assertTrue(any(c.get("asset") == "terrain.floor.stone" for c in cells))
        # Spectators get the palette too, and may ask for it again.
        spectator, _ = self.client(SPECTATOR_TOKEN)
        self.assertEqual(self.palette_of(spectator)["palette"]["body"]["type"], "full")
        spectator.child.stdin.write(json.dumps({"type": "request", "request": {"type": "palette"}}) + "\n")
        spectator.child.stdin.flush()
        answered = self.palette_of(spectator)
        self.assertIsNotNone(answered["request_id"])
        self.assertEqual(answered["palette"]["revision"], '2')
        self.assertEqual(set(answered["palette"]["body"]["assets"]), everything)
        done = self.frame(spectator, lambda f: f["type"] == "ready")
        self.assertIsNone(done["error"])
        # Reconnecting starts over with the whole palette.
        spectator.stop()
        again, _ = self.client(SPECTATOR_TOKEN)
        self.assertEqual(self.palette_of(again)["palette"]["revision"], '1')


    def test_real_clients_describe_and_report_from_their_palettes(self):
        self.streaming_server(scenario=GENERATED)
        everything = sorted({"terrain.floor.stone", "terrain.wall.stone", "terrain.floor.cave",
            "terrain.wall.cave", "creature.animal.rodent.rat", "item.currency.coin", "terrain.floor.marble",
            "terrain.wall.marble", "creature.humanoid.human.delver"})
        # The text client takes control first, and the attach palette arrives
        # before that's acknowledged, so even the first description uses it.
        # The hall's stone floor has no word of its own: terrain.floor's.
        player, welcome = self.adventure()
        self.assertIn("flagstone floor", welcome)
        examined = self.say(player, "examine floor")
        self.assertIn("The floor is made of flagstone.", examined)
        # The headless client reports the palette it holds, not just messages.
        observer = self.launch("tor-client-headless", ["--connect", self.address, "--observe"])
        before = self.frame(observer, lambda f: f["type"] == "ready")
        self.assertIsNone(before["palette"]["revision"])
        held = self.frame(observer, lambda f: f["palette"]["revision"] == 1)
        self.assertEqual(held["palette"], {"revision": 1, "assets": everything, "stale": False})
        self.assertEqual(held["message"]["type"], "palette")
        self.assertIs(type(held["palette"]["revision"]), int)
        self.assertEqual(held["message"]["palette"]["revision"], "1")
        # Asking again replaces it with the answer's revision.
        answered = self.request(observer, {"type": "palette"})
        self.assertEqual(answered["palette"], {"revision": 2, "assets": everything, "stale": False})


    def test_rewind_past_a_detach_then_a_different_future_survives_restart(self):
        server = self.streaming_server(wizard=True)
        wizard, initial = self.client(WIZARD_TOKEN, omit_memory=True, compact_background=True)
        self.walk(wizard, "east", TO_HALL_4)
        self.assertIsNone(self.request(wizard, {"type": "save"})["error"])
        self.assertGreaterEqual(self.rows(), 1)
        rewound = self.command(wizard, {"type": "wizard", "command": "rewind initial"})
        self.assertIsNone(rewound["error"], rewound)
        now = self.request(wizard, {"type": "snapshot"})
        self.assertEqual(now["state"]["observation"]["tick"], initial["state"]["observation"]["tick"])
        # A different future: take the pebble before leaving hall 1, so its
        # new record differs from the abandoned one still on disk.
        near = self.walk(wizard, "east", 6)
        pebble = next(ground['item']['id'] for ground in near['state']['observation']['ground_items']
                      if ground['item']['name'] == 'pebble')
        taken = self.act(wizard, {"type": "take", "item": pebble})
        self.assertIsNone(taken.get("error"), taken)
        far = self.walk(wizard, "east", TO_HALL_4 - 6)
        self.assertIsNone(self.request(wizard, {"type": "save"})["error"])
        wizard.stop()
        server.stop()
        self.streaming_server(wizard=True)
        _, resumed = self.client(WIZARD_TOKEN)
        self.assertEqual(resumed["state"]["observation"], far["state"]["observation"])
        self.assertTrue(any(i["name"] == "pebble" for i in resumed["state"]["observation"]["inventory"]))



class NativeStreamingProcesses(StreamingFixture, ProcessTestCase):
    graphical = True

    def test_play_across_detached_halls_with_spectators_crash_and_restart(self):
        server = self.streaming_server()
        player, initial = self.client(omit_memory=True)
        self.assertEqual(len(self.pebble(initial)), 1)
        spectator, _ = self.client(SPECTATOR_TOKEN, omit_memory=True)
        native = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"],
            token=SPECTATOR_TOKEN)
        self.ascii_frame(native, lambda f: f["state"] is not None)

        far = self.walk(player, "east", TO_HALL_4)
        seen = self.frame(spectator, lambda f: f["state"]["observation"] == self.spectatorObservation(far["state"]["observation"]))
        self.assertSpectatorStateEqual(seen["state"], far["state"])
        shown = self.ascii_frame(native,
            lambda f: f["state"]["observation"]["tick"] == far["state"]["observation"]["tick"])
        self.assertSpectatorStateEqual(shown["state"], far["state"])
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        # Hall 1 left the horizon: its record is a row on disk.
        self.assertGreaterEqual(self.rows(), 1)
        self.assertEqual(self.pebble(far), [])

        server.child.kill()
        server.child.wait(timeout=10)
        server = self.restart_after_kill()
        player, resumed = self.client(omit_memory=True)
        self.assertDisclosedStateEqual(resumed["state"], far["state"])
        spectator, observing = self.client(SPECTATOR_TOKEN, omit_memory=True)
        self.assertSpectatorStateEqual(observing["state"], far["state"])

        # Walking back reattaches hall 1 from its row, exactly as it was.
        back = self.walk(player, "west", TO_HALL_4)
        pebble = self.pebble(back)
        self.assertEqual(len(pebble), 1)
        self.assertEqual(pebble, self.pebble(initial))
        seen = self.frame(spectator, lambda f: f["state"]["observation"] == self.spectatorObservation(back["state"]["observation"]))
        self.assertSpectatorStateEqual(seen["state"], back["state"])
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        player.stop()
        spectator.stop()
        server.stop()
        self.streaming_server()
        _, again = self.client()
        self.assertDisclosedStateEqual(again["state"], back["state"])


    def test_a_moved_compiled_bundle_is_named_to_resume_and_every_client_plays_on(self):
        moved, far = self.relocated_compiled_corridor()
        refused = self.refuse_resume("isn't available")
        self.assertIn("--scenario", refused.stderr)

        self.streaming_server(scenario=moved)
        native = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"])
        shown = self.ascii_frame(native, lambda f: f["state"] is not None)
        self.assertEqual(shown["state"]["observation"], far["state"]["observation"])
        native.stop()
        text, _ = self.text_client()
        self.assertIn("Time passes.", text.command("wait"))
        text.stop()
        # Walking on builds hall 5 from the explicitly compiled moved bundle.
        player, _ = self.client(omit_memory=True)
        self.walk(player, "east", 20)
        self.assertIsNone(self.request(player, {"type": "save"})["error"])
        self.assertEqual([row[0] for row in self.copied_inputs()], [1, 2, 3, 4, 5, 6])


    def test_generated_caves_are_played_spectated_rewound_and_resumed(self):
        server = self.streaming_server(wizard=True, scenario=GENERATED)
        wizard, _ = self.client(WIZARD_TOKEN, omit_memory=True)
        native = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"],
            token=SPECTATOR_TOKEN)
        self.ascii_frame(native, lambda f: f["state"] is not None)
        # Into the first cave. Rewinding and walking in again builds the same
        # caves, so the same commands see exactly the same thing.
        inside = self.east_through(wizard, INTO_CAVE)
        rewound = self.command(wizard, {"type": "wizard", "command": "rewind initial"})
        self.assertIsNone(rewound["error"], rewound["error"])
        again = self.east_through(wizard, INTO_CAVE)
        self.assertEqual(again["state"]["observation"], inside["state"]["observation"])
        far = self.east_through(wizard, THROUGH_CAVES - INTO_CAVE)
        shown = self.ascii_frame(native,
            lambda f: f["state"]["observation"]["ready"]
            and f["state"]["observation"]["tick"] == far["state"]["observation"]["tick"])
        self.assertSpectatorStateEqual(shown["state"], far["state"])
        settled = far["state"]["observation"]
        self.assertTrue(settled["ready"])
        self.assertIsNone(self.request(wizard, {"type": "save"})["error"])
        with closing(sqlite3.connect(self.save)) as db:
            copied = [r[0] for r in db.execute("SELECT region FROM region_sources ORDER BY region")]
        self.assertEqual(copied, [1, 2, 3, 4])
        native.stop()
        wizard.stop()
        server.stop()
        self.streaming_server(wizard=True, scenario=GENERATED)
        _, resumed = self.client(WIZARD_TOKEN)
        self.assertEqual(resumed["state"]["observation"], settled)




if __name__ == "__main__":
    unittest.main()
