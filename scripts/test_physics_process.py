"""Gravity, body disclosure, and resume through the real text and ASCII clients."""
import json
import sqlite3
import subprocess
import unittest
from contextlib import closing

from headless_frames import transcript_frames
from process_harness import ProcessTestCase, non_graphical
from rogue_test_support import disclosed_frames, ordered_combat_events


class PhysicsProcesses(ProcessTestCase):
    graphical = True

    def setUp(self):
        super().setUp()
        self.start()

    def start(self, package="physics"):
        self.game = self.server(scenario=package, seed=None, spectator=False)

    @non_graphical
    def test_text_falling_narration_and_saved_continuation(self):
        player, _ = self.adventure()
        self.assertIn("can't go", self.say(player, 'step east').lower(), 'unsupported walking is free')
        self.assertIn('moved against your will', self.say(player, 'wait'))
        self.say(player, 'save')
        player.stop()
        self.game.stop()
        self.start()
        player, _ = self.adventure()
        transcript = '\n'.join(self.say(player, 'wait') for _ in range(5))
        self.assertIn('slam into something solid', transcript)
        self.assertIn('You step east.', self.say(player, 'step east'))

    def test_ascii_discloses_body_cells_and_updates_falling_state(self):
        player = self.launch('tor-client-ascii', ['--connect', self.address, '--automation'])
        initial = self.ascii_frame(player, lambda f: f['state'] is not None and not f['busy'])
        view = initial['state']['observation']
        self.assertTrue(any(a['id'] == view['self_target'] and a['position']['z'] == 1 for a in view['visible_actors']))
        # The single map draws the body once, as @, never its head as a creature.
        here=[t for t in initial['map_tiles'] if (t['position']['x'],t['position']['y'])==(0,0)]
        self.assertEqual([t['glyph'] for t in here],['@'])
        self.assertFalse(any(t['kind']=='creature' for t in here))
        falling = self.key(player, 'wait', wait_for_admission=True)['state']['observation']
        self.assertTrue(falling['motion']['displaced'])
        self.assertLess(int(falling['motion']['velocity'][2]), 0)
        impacted = False
        for _ in range(5):
            current = self.key(player, 'wait', wait_for_admission=True)
            impacted |= current['state']['observation']['motion']['impacted']
        self.assertTrue(impacted)
        self.assertEqual(current['state']['observation']['motion']['velocity'], ['0', '0', '0'])
        self.assertTrue(current['window_open'])

    def test_ascii_trapdoor_opening_then_fall_reaches_lower_floor(self):
        self.game.stop()
        self.save = self.save.with_name("trapdoor.db")
        package = self.directory / "trapdoor"
        (package / "regions").mkdir(parents=True)
        (package / "scenario.toml").write_text(
            """format = 38
id = "trapdoor-acceptance"
version = "1.0"
ruleset = "rules.toml"
default_character = 1
characters = [{ id = 1, anchor = "1/start", turn_ticks = 100, body = { cells = [[0,0,0],[0,0,1]], eye = [0,0,1], mass = 80 } }]
""", encoding="utf-8")
        (package / "rules.toml").write_text('import = "interactions-v73"\n', encoding="utf-8")
        (package / "regions/1.toml").write_text(
            """id = 1
name = "upper room"
size = [6,4,2]
chamber = true
gravity = [0,0,-1]
anchors = { start = [1,1,0] }
traps = [{ id = 1, at = [2,1,0], dc = 99, kind = { kind = "trap_door", destination = { region = 2, name = "landing" }, open = false } }]
""", encoding="utf-8")
        (package / "regions/2.toml").write_text(
            """id = 2
name = "lower room"
size = [6,4,2]
chamber = true
gravity = [0,0,-1]
anchors = { landing = [3,1,1] }
items = [{ identity = "item.misc.landing-marker", id = 1, at = [3,1,0], name = "landing marker" }]
""", encoding="utf-8")
        validated = subprocess.run(
            [str(self.bin / ("tor-scenario" + self.suffix)), "validate", str(package)],
            capture_output=True, text=True, encoding="utf-8", timeout=20)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        self.game = self.server("--checkpoint-interval", 0, scenario=package, seed=None, spectator=False)
        player = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"])

        def on_landing_marker(frame):
            return any(item["item"]["name"] == "landing marker"
                       and item["position"] == {"x": 0, "y": 0, "z": 0}
                       for item in frame["state"]["observation"]["ground_items"])

        initial = self.ascii_frame(player, lambda f: f["state"] is not None and not f["busy"])
        self.assertFalse(on_landing_marker(initial))
        opened = self.key(player, "right", wait_for_admission=True)
        frames = [opened]
        for _ in range(5):
            if on_landing_marker(frames[-1]):
                break
            frames.append(self.key(player, "wait", wait_for_admission=True))
        self.assertTrue(on_landing_marker(frames[-1]), "the player must land in the lower room")
        opening = "A trapdoor opens beneath you."
        fall = "You fall through the trapdoor."
        viewport = "\n".join(f["messages"]["turn"] for f in frames)
        self.assertIn(opening, viewport)
        self.assertIn(fall, viewport)
        self.assertLess(viewport.index(opening), viewport.index(fall))
        def check_rendered_history(window):
            history = self.key(window, "history")
            if history["history_rows"] is None:
                history = self.ascii_frame(window, lambda f: f["history_rows"] is not None)
            rendered = " ".join(" ".join(history["history_rows"]).split())
            self.assertEqual(rendered.count(opening), 1, rendered)
            self.assertEqual(rendered.count(fall), 1, rendered)
            self.assertLess(rendered.index(opening), rendered.index(fall))

        check_rendered_history(player)
        self.flush_save()
        player.stop()
        self.game.stop()
        with closing(sqlite3.connect(self.save)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM checkpoint").fetchone()[0], 0)
            self.assertGreater(db.execute("SELECT count(*) FROM journal WHERE sequence > 0")
                               .fetchone()[0], 0)
        self.game = self.server("--checkpoint-interval", 0, seed=None, spectator=False)
        replayed = self.launch("tor-client-ascii", ["--connect", self.address, "--automation"])
        resumed = self.ascii_frame(replayed, lambda f: f["state"] is not None and not f["busy"])
        self.assertTrue(on_landing_marker(resumed))
        check_rendered_history(replayed)

    def start_teleport_trap(self, *, lit=True):
        self.game.stop()
        self.save = self.save.with_name("teleport-trap.db")
        package = self.directory / "teleport-trap"
        (package / "regions").mkdir(parents=True)
        (package / "scenario.toml").write_text(
            """format = 38
id = "teleport-trap-acceptance"
version = "1.0"
ruleset = "rules.toml"
default_character = 1
[[characters]]
id = 1
anchor = "1/start"
turn_ticks = 100
body = { cells = [[0,0,0],[0,0,1]], eye = [0,0,1], mass = 80 }
[characters.creature]
corpse_identity = "item.corpse.persona.figure"
species = "human"
name = "figure"
faction = "neutral"
binding = "intellect"
hit_dice = [{ source = "racial", purchases = [] }]
starting_skills = ["deception", "persuasion"]
restoration = "choose_again"
nutrition = { kind = "exempt" }

[creatures.species.human]
behavior = { disposition = "mean", idle = "explore", memory_ticks = 1000 }
kind = "humanoid"
attributes = { strength = 1, speed = 0, intellect = 0, willpower = 1, awareness = 1, presence = 0 }
melee = { skill = "light_weaponry", bonus = 0, wind_up = 40, recovery = 60, strikes = [{ offset = 0, check = { actor = "user", skill = { kind = "selected_weapon" }, against = { kind = "defense", defense = "physical" } }, on_success = [{ kind = "damage", damage = { kind = "components", components = [{ category = "impact", amount = { kind = "rolled", dice = { count = 1, sides = 3, bonus = 0 } } }] } }], on_failure = [], descriptors = [], riders = [] }] }
modifiers = [{ scope = "always", op = { kind = "add", stat = { kind = "health" }, value = 20 } }]
""", encoding="utf-8")
        (package / "rules.toml").write_text('import = "interactions-v73"\n', encoding="utf-8")
        (package / "regions/1.toml").write_text(
            f"""id = 1
name = "teleporter room"
lit = {str(lit).lower()}
size = [6,4,2]
chamber = true
gravity = [0,0,-1]
anchors = {{ start = [1,1,0] }}
traps = [{{ id = 1, at = [2,1,0], dc = 99, kind = {{ kind = "teleport" }} }}]
""", encoding="utf-8")
        validated = subprocess.run(
            [str(self.bin / ("tor-scenario" + self.suffix)), "validate", str(package)],
            capture_output=True, text=True, encoding="utf-8", timeout=20)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        self.game = self.server("--checkpoint-interval", 0, scenario=package, seed=43, spectator=False)

    @non_graphical
    def test_text_teleport_trap_narration_survives_journal_replay(self):
        self.start_teleport_trap()
        player, _ = self.adventure()
        cue = "You suddenly find yourself somewhere else."
        turn = self.say(player, "step east")
        self.assertNotIn("trapdoor", turn.lower())

        def history():
            probe, _ = self.client(observe=True)
            probe.write(json.dumps({"type": "request", "request": {
                "type": "history", "before": None, "limit": 50}}))
            frame = self.frame(probe, lambda f: (f.get("message") or {}).get("type") == "history")
            probe.stop(save=False)
            return [line for row in frame["message"]["page"]["entries"]
                    for line in row.get("narration", [])]

        live_history = history()
        self.flush_save()
        player.stop(save=False)
        self.game.stop(save=False)
        with closing(sqlite3.connect(self.save)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM checkpoint").fetchone()[0], 0)
            self.assertGreater(db.execute("SELECT count(*) FROM journal WHERE sequence > 0")
                               .fetchone()[0], 0)
        self.game = self.server("--checkpoint-interval", 0, seed=None, spectator=False)
        replayed_history = history()
        self.assertEqual(turn.count(cue), 1, turn)
        self.assertEqual(live_history.count(cue), 1)
        self.assertEqual(replayed_history, live_history)

    @non_graphical
    def test_lit_teleport_trap_announces_separate_unattributed_endpoints_over_the_wire(self):
        self.start_teleport_trap()
        player, before = self.client()
        previous = before["state"]["observation"]
        trap, = [cell for cell in previous["visible_cells"]
                 if cell["position"] == {"x": 1, "y": 0, "z": 0}]
        start = len(player.transcript)
        moved = self.act(player, {"type": "move", "direction": "east"})
        self.assertIsNone(moved["error"])
        view = moved["state"]["observation"]
        self.assertGreater(int(view["tick"]), int(previous["tick"]))
        cues = [event for event in ordered_combat_events(disclosed_frames(player, start), after=before)
                if event["type"] == "effect"]
        self.assertEqual([cue["presentation"]["style"] for cue in cues],
                         ["teleport.departure", "teleport.arrival"], cues)
        departure, arrival = cues
        for cue, form in ((departure, "flash"), (arrival, "halo")):
            self.assertEqual((cue["caster"], cue["ability"]), (None, None))
            self.assertEqual((cue["delivery"], cue["timing"]), ("area", "instant"))
            self.assertEqual(cue["presentation"]["form"], form)
            anchor, = cue["anchors"]
            self.assertEqual(cue["segments"], [[anchor["position"]]])
            self.assertTrue(any(cell["position"] == anchor["position"] and cell["key"] == anchor["key"]
                                and cell["lit"] for cell in view["visible_cells"]))
        self.assertEqual(departure["anchors"][0]["key"], trap["key"])
        self.assertNotEqual(departure["anchors"][0]["position"], view["position"])
        self.assertEqual(arrival["anchors"][0]["position"], view["position"])

    @non_graphical
    def test_dark_teleport_trap_narrates_without_a_visual_cue(self):
        self.start_teleport_trap(lit=False)
        player, before = self.client()
        start = len(player.transcript)
        moved = self.act(player, {"type": "move", "direction": "east"})
        self.assertIsNone(moved["error"])
        self.assertGreater(int(moved["state"]["observation"]["tick"]),
                           int(before["state"]["observation"]["tick"]))
        player.write(json.dumps({"type": "request", "request": {
            "type": "history", "before": None, "limit": 50}}))
        history = self.frame(player, lambda f: (f.get("message") or {}).get("type") == "history")
        narration = [line for entry in history["message"]["page"]["entries"]
                     for line in entry.get("narration", [])]
        self.assertEqual(narration.count("You suddenly find yourself somewhere else."), 1)
        cues = ordered_combat_events(disclosed_frames(player, start), after=before)
        self.assertFalse(any(event["type"] == "effect" and event["presentation"]["style"]
                             in ("teleport.departure", "teleport.arrival") for event in cues))

    def test_ascii_teleport_trap_shows_relocation_narration_and_history(self):
        self.start_teleport_trap()
        player, initial = self.window()
        self.assertEqual(initial["effect_glyphs"], [])
        start = len(player.transcript)
        moved = self.key(player, "right", wait_for_admission=True)
        cue = "You suddenly find yourself somewhere else."
        self.assertIn(cue, moved["messages"]["turn"])
        self.assertNotIn("trapdoor", moved["messages"]["turn"].lower())

        def landed_halo(frame):
            observation = (frame.get("state") or {}).get("observation")
            return (frame.get("type") == "frame" and observation is not None
                    and int(observation["tick"]) > int(initial["state"]["observation"]["tick"])
                    and any(glyph["glyph"] == "o" and glyph["position"] == observation["position"]
                            for glyph in frame.get("effect_glyphs") or []))

        halo = next((frame for frame in transcript_frames(player.transcript, start)
                     if landed_halo(frame)), None)
        if halo is None:
            halo = self.ascii_frame(player, landed_halo)
        settled = self.ascii_frame(player, lambda f: f["frame"] > halo["frame"] and not f["effect_glyphs"])
        self.assertTrue(settled["can_admit_intention"], "the cue does not require another action")

        history = self.key(player, "history")
        if history["history_rows"] is None:
            history = self.ascii_frame(player, lambda f: f["history_rows"] is not None)
        self.assertEqual(" ".join(" ".join(history["history_rows"]).split()).count(cue), 1)

    def test_ascii_sideways_portal_preserves_observer_axes(self):
        self.game.stop()
        self.save=self.save.with_name('portal.db')
        self.start('physics-portal')
        player=self.launch('tor-client-ascii',['--connect',self.address,'--automation'])
        self.ascii_frame(player,lambda f:f['state'] is not None and not f['busy'])
        crossed=self.key(player,'wait')['state']['observation']
        self.assertTrue(crossed['motion']['displaced'])
        self.assertGreater(int(crossed['motion']['velocity'][0]),4096)
        self.assertEqual(crossed['motion']['velocity'][2],'0')
        self.assertTrue(any(a['id']==crossed['self_target'] and a['position']['z']==1 for a in crossed['visible_actors']))
        self.assertNotIn('region',json.dumps(crossed))


if __name__ == '__main__':
    unittest.main()
