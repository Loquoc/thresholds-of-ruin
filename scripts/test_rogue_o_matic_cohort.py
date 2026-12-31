"""Report conventions for fixed bot cohorts."""

import json
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch

import rogue_runner as runner
from tor_client_bot import ActivityPhase, Direction, Move, Outcome, Result, Wait

from rogue_o_matic_cohort import summarize


def refusal(status=Outcome.REJECTED, code="save_behind", intention=None):
    return Result(status, intention, "message is not part of control flow", code=code)



class CohortSummaryTests(unittest.TestCase):
    def test_binding_snapshot_preserves_the_selected_python_and_native_code(self):
        import hashlib
        import os
        import tempfile
        from pathlib import Path
        from importlib.machinery import EXTENSION_SUFFIXES
        from unittest.mock import Mock, patch
        from rogue_o_matic_cohort import play_on_server, snapshot_bindings

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source, policy = root / "installed/tor_client_bot", root / "policy"
            source.mkdir(parents=True)
            policy.mkdir()
            native = "_native" + EXTENSION_SUFFIXES[0]
            contents = {"__init__.py": b"", "game.py": b"current = True", native: b"binary fixture"}
            for name, data in contents.items():
                (source / name).write_bytes(data)
            (source / "_native.pyi").write_text("stub only")
            hashes = snapshot_bindings(source, policy)
            (source / "game.py").write_text("current = False")
            for name, data in contents.items():
                self.assertEqual((policy / "tor_client_bot" / name).read_bytes(), data)
            self.assertEqual(hashes, {name: hashlib.sha256(data).hexdigest() for name, data in contents.items()})
            entry = policy / "player.py"
            terminal = json.dumps({"terminal": "action_budget"})
            entry.write_text("from tor_client_bot.game import current\nassert current\n"
                             f"print({terminal!r})\nraise SystemExit(1)\n")
            server = Mock()
            server.until.return_value = '{"address":"localhost:1"}'
            with patch.dict(os.environ, {"PYTHONPATH": str(source.parent), "PYTHONSAFEPATH": "1"}):
                result = play_on_server(server, "test", 1, 1, 15, root / "turns.jsonl", 26, "amulet", entry, False)
            self.assertEqual(result["terminal"], "action_budget")

    def test_each_game_uses_one_hash_seed_so_that_a_seed_can_be_replayed(self):
        import json
        import os
        from pathlib import Path
        import tempfile
        from unittest.mock import Mock, patch
        from rogue_o_matic_cohort import play_on_server

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            client = root / "client.py"
            client.write_text("import json\nprint(json.dumps({'terminal': 'action_budget', 'order': hash('cell')}))\n"
                              "raise SystemExit(1)\n")
            server = Mock()
            server.until.return_value = '{"address":"localhost:1"}'
            orders = set()
            for inherited in ("1", "2"):
                with patch.dict(os.environ, {"PYTHONHASHSEED": inherited}):
                    play_on_server(server, "test", 1, 1, 15, root / "turns.jsonl", 26, "amulet", client, False)
                orders.add(json.loads((root / "turns.jsonl").read_text())["order"])
            self.assertEqual(len(orders), 1)

    def test_unknown_request_outcome_survives_a_legacy_client_report(self):
        import tempfile
        from pathlib import Path
        from unittest.mock import Mock
        from rogue_o_matic_cohort import play_on_server

        message = "The client could not confirm the outcome of this request."
        action = {"floor": 1, "action": {"type": "wait"},
                  "result": {"status": "unknown_outcome", "message": message}}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            client = root / "client.py"
            server = Mock()
            server.until.return_value = '{"address":"localhost:1"}'
            for gap in (False, True):
                with self.subTest(gap=gap):
                    rows = [json.dumps(action)] + (["broken row"] if gap else []) + [json.dumps({"terminal": message})]
                    client.write_text(f"print({chr(10).join(rows)!r})\nraise SystemExit(1)\n")
                    report = play_on_server(server, "test", 1, 1, 15, root / "turns.jsonl", 26, "amulet", client, False)
                    self.assertEqual(report["terminal"], message if gap else "unknown_outcome")
                    if not gap:
                        self.assertEqual(report["result_message"], message)

    def test_mismatched_client_exit_keeps_observed_progress_and_discards_terminal_claim(self):
        from pathlib import Path
        import tempfile
        from unittest.mock import Mock, patch
        from rogue_o_matic_cohort import play_on_server

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            client = root / "client.py"
            server = Mock()
            server.until.return_value = '{"address":"localhost:1"}'
            for terminal, code in (("victory", 1), ("death", 0), ("action_budget", 2)):
                with self.subTest(terminal=terminal, code=code):
                    rows = [{"floor": 4, "action": {"type": "wait"}}, {"terminal": terminal, "max_depth": 99}]
                    client.write_text("".join(f"print({json.dumps(row)!r})\n" for row in rows)
                                      + f"raise SystemExit({code})\n", encoding="utf-8")
                    with patch("rogue_o_matic_cohort.verify_victory") as verify:
                        report = play_on_server(server, "test", 1, 1, 15, root / "turns.jsonl",
                                                26, "amulet", client, False)
                    self.assertEqual((report["terminal"], report["exit_code"], report["max_depth"], report["actions"]),
                                     ("client_error", code, 4, 1))
                    verify.assert_not_called()

    def test_accepted_client_exit_preserves_depth_and_acquisition_evidence(self):
        from pathlib import Path
        import tempfile
        from unittest.mock import Mock
        from rogue_o_matic_cohort import play_on_server

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            client = root / "client.py"
            server = Mock()
            server.until.return_value = '{"address":"localhost:1"}'
            cases = [(2, 4, True, False), (7, 7, False, True), (None, 4, False, "false")]
            for claimed, expected, in_trace, in_summary in cases:
                with self.subTest(claimed=claimed, in_trace=in_trace, in_summary=in_summary):
                    rows = [{"floor": 4, "action": {"type": "wait"}, "amulet_acquired": in_trace},
                            {"terminal": "action_budget", "max_depth": claimed, "amulet_acquired": in_summary}]
                    client.write_text("".join(f"print({json.dumps(row)!r})\n" for row in rows)
                                      + "raise SystemExit(1)\n", encoding="utf-8")
                    report = play_on_server(server, "test", 1, 1, 15, root / "turns.jsonl",
                                            26, "amulet", client, False)
                    self.assertEqual(report["max_depth"], expected)
                    self.assertIs(report["amulet_acquired"], in_trace or in_summary is True)
                    self.assertEqual(set(report["floors"]), {"4"})

    def test_startup_failure_counts_each_scheduled_seed_in_the_cli_report(self):
        from pathlib import Path
        import subprocess
        import sys
        import tempfile

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "scenario.toml").write_text("id = 'fixture'\n", encoding="utf-8")
            output = root / "campaign"
            # Python exits immediately on the server's --listen argument.
            result = subprocess.run([sys.executable, str(Path(__file__).with_name("rogue_o_matic_cohort.py")),
                                     "--server", sys.executable, "--scenario", str(root), "--output", str(output),
                                     "47", "49"], capture_output=True, text=True, timeout=40)
            self.assertEqual(result.returncode, 1, result.stderr)
            report = json.loads((output / "summary.json").read_text(encoding="utf-8"))
            self.assertEqual(report["runs"], 2, result.stderr)
            self.assertEqual([(r["seed"], r["terminal"]) for r in report["results"]],
                             [(47, "server_startup_error"), (49, "server_startup_error")])
            self.assertEqual(report["victories"], 0)
            self.assertEqual(report["deaths_by_cause"], {})

    def test_shutdown_timeout_preserves_the_observed_campaign_result(self):
        import subprocess
        import tempfile
        from pathlib import Path
        from unittest.mock import patch

        from rogue_o_matic_cohort import play

        def client(*args, stdout, **kwargs):
            print(json.dumps({"terminal": "action_budget", "actions": 1, "max_depth": 3}), file=stdout)
            return subprocess.CompletedProcess(args, 1)

        with tempfile.TemporaryDirectory() as temp, patch("rogue_o_matic_cohort.Process") as process:
            server = process.return_value
            server.until.return_value = '{"address":"localhost:1"}'
            server.stop.side_effect = subprocess.TimeoutExpired("server", 10)
            with patch("rogue_o_matic_cohort.subprocess.run", side_effect=client):
                result = play(47, "server", "scenario", 1, 1, 60, Path(temp), 26, "amulet", "bot.py")
        self.assertEqual(result["terminal"], "action_budget")
        self.assertEqual(result["max_depth"], 3)
        self.assertEqual(result["server_cleanup"], "timeout")

    def test_campaign_inputs_identify_scenario_and_policy(self):
        from pathlib import Path
        import tempfile

        from rogue_o_matic_cohort import campaign_inputs

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scenario = root / "scenario"
            scenario.mkdir()
            (scenario / "scenario.toml").write_text("id = 'example'\n", encoding="utf-8")
            policy = root / "policy.py"
            policy.write_text("pass\n", encoding="utf-8")
            server = root / "server"
            rules = scenario / "rules.toml"
            certificate = scenario / "validation.json"
            server.write_bytes(b"old server")
            rules.write_text("import = 'old'\n", encoding="utf-8")
            certificate.write_text("{}", encoding="utf-8")
            before = campaign_inputs(server, scenario, 3, policy)
            server.write_bytes(b"new server")
            rules.write_text("import = 'new'\n", encoding="utf-8")
            certificate.write_text('{"ruleset": "new"}', encoding="utf-8")
            policy.write_text("print(1)\n", encoding="utf-8")
            after = campaign_inputs(server, scenario, 3, policy)
        self.assertEqual(before["actor"], 3)
        self.assertEqual(before["scenario"], str(scenario))
        self.assertEqual(before["scenario_manifest_sha256"], after["scenario_manifest_sha256"])
        self.assertNotEqual(before["policy_sha256"], after["policy_sha256"])
        for name in ("server_sha256", "scenario_rules_sha256", "scenario_validation_sha256"):
            self.assertNotEqual(before[name], after[name])

    def test_policy_snapshot_preserves_sources_after_workspace_edits(self):
        import hashlib
        from pathlib import Path
        import tempfile

        from rogue_o_matic_cohort import POLICY_FILES, snapshot_policy

        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "source"
            source.mkdir()
            output = Path(directory) / "output"
            output.mkdir()
            for name in POLICY_FILES:
                (source / name).write_bytes(f"# Original {name}\r\n".encode())
            script, hashes = snapshot_policy(source, output)
            for name in POLICY_FILES:
                (source / name).write_text("# Edited", encoding="utf-8")
                data = (script.parent / name).read_bytes()
                self.assertEqual(data, f"# Original {name}\r\n".encode())
                self.assertEqual(hashes[name], hashlib.sha256(data).hexdigest())
            self.assertEqual(script.name, "rogue_o_matic.py")

    def test_policy_snapshot_includes_local_imports_even_inside_functions(self):
        import ast
        from pathlib import Path
        from rogue_o_matic_cohort import POLICY_FILES

        scripts = Path(__file__).resolve().parent
        for name in POLICY_FILES:
            tree = ast.parse((scripts / name).read_bytes(), filename=name)
            for node in ast.walk(tree):
                if isinstance(node, ast.Import):
                    imports = [alias.name for alias in node.names]
                elif isinstance(node, ast.ImportFrom) and node.module:
                    imports = [node.module]
                else:
                    continue
                for module in imports:
                    dependency = module.split(".")[0] + ".py"
                    if (scripts / dependency).is_file():
                        self.assertIn(dependency, POLICY_FILES, f"{name}:{node.lineno} imports {module}")

    def test_snapshot_loads_policy_and_runner_without_workspace_scripts(self):
        import subprocess
        import sys
        import tempfile
        from pathlib import Path
        from rogue_o_matic_cohort import snapshot_policy

        scripts = Path(__file__).resolve().parent
        with tempfile.TemporaryDirectory() as directory:
            cli, _ = snapshot_policy(scripts, Path(directory))
            probe = """import sys
from importlib import import_module
from typing import get_type_hints
sys.path[:0] = sys.argv[2:]
import_module(sys.argv[1])
from rogue_player import Adventurer, play
from rogue_runner import play as run_session
assert play is run_session
assert get_type_hints(play)["player"] is Adventurer
"""
            for first in ("rogue_player", "rogue_runner"):
                with self.subTest(first=first):
                    result = subprocess.run([sys.executable, "-I", "-c", probe, first, str(cli.parent),
                                             str(scripts.parent / "crates/client-bot/python")],
                                            cwd=directory, capture_output=True, text=True)
                    self.assertEqual(result.returncode, 0, result.stderr)

    def test_verified_victory_counts_the_objective_even_if_the_client_omits_acquisition(self):
        from pathlib import Path
        import tempfile
        from unittest.mock import Mock, patch
        from rogue_o_matic_cohort import play_on_server

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            client = root / "client.py"
            terminal = json.dumps({"terminal": "victory"})
            client.write_text(f"print({terminal!r})", encoding="utf-8")
            server = Mock()
            server.until.return_value = '{"address":"localhost:1"}'
            for verified in (True, False):
                with self.subTest(verified=verified), patch("rogue_o_matic_cohort.verify_victory", return_value=verified):
                    result = play_on_server(server, "token", 1, 1, 15, root / "turns.jsonl", 26, "amulet", client, False)
                    self.assertIs(result["amulet_acquired"], verified)
                    summary = summarize([result])
                    self.assertEqual((summary["victories"], summary["amulets_acquired"]), (int(verified), int(verified)))

    def test_fresh_victory_verification_requires_the_configured_identity(self):
        from types import SimpleNamespace
        from unittest.mock import patch

        from rogue_o_matic_cohort import verify_victory

        from unittest.mock import MagicMock

        session = MagicMock()
        turn = session.__enter__.return_value.observe.return_value
        turn.victorious = True
        turn.inventory = (SimpleNamespace(identity="item.amulet.fixture.seal"),)
        extension = SimpleNamespace(Session=SimpleNamespace(connect=lambda *args: session))
        with patch.dict("sys.modules", {"tor_client_bot": extension}):
            self.assertTrue(verify_victory("example", "token", 1, "item.amulet.fixture.seal"))
            self.assertFalse(verify_victory("example", "token", 1, "item.amulet.fixture.lookalike"))
        self.assertEqual(session.__exit__.call_count, 2)

    def test_incomplete_policy_directory_is_rejected_before_creating_output(self):
        from contextlib import redirect_stderr
        from io import StringIO
        from pathlib import Path
        import tempfile
        from unittest.mock import patch
        from rogue_o_matic_cohort import main

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = root / "run"
            errors = StringIO()
            args = ["cohort", "--server", "unused", "--policy-dir", str(root), "--output", str(output), "1"]
            with patch("sys.argv", args), redirect_stderr(errors), self.assertRaises(SystemExit) as stopped:
                main()
            self.assertEqual(stopped.exception.code, 2)
            self.assertIn("rogue_player.py", errors.getvalue())
            self.assertFalse(output.exists())

    def test_cli_reports_readiness_timeout_as_failure_and_keeps_the_report(self):
        from contextlib import redirect_stdout
        from io import StringIO
        from pathlib import Path
        import tempfile
        from unittest.mock import patch

        from rogue_o_matic_cohort import main

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "scenario.toml").write_text("id = 'fixture'\n", encoding="utf-8")
            (root / "server").write_bytes(b"fixture server")
            args = ["cohort", "--server", str(root / "server"), "--scenario", str(root),
                    "--output", str(root / "output"), "50"]
            result = {"seed": 50, "terminal": "readiness_timeout", "max_depth": 11}
            def play(*_):
                initial = json.loads((output / "summary.json").read_text(encoding="utf-8"))
                self.assertEqual(initial["inputs"]["seeds"], [50])
                self.assertEqual(initial["results"], [])
                return result

            for terminal in ("readiness_timeout", "unknown_outcome"):
                result["terminal"] = terminal
                output = root / terminal
                args[-2] = str(output)
                with self.subTest(terminal=terminal), patch("sys.argv", args), \
                        patch("rogue_o_matic_cohort.play", side_effect=play), redirect_stdout(StringIO()):
                    self.assertEqual(main(), 1)
                summary = json.loads((output / "summary.json").read_text(encoding="utf-8"))
                self.assertEqual(summary["results"], [result])

    def test_equipment_totals_sum_each_reported_stage_across_runs(self):
        rows = [
            {"terminal": "death", "equipment_opportunities": {"weapon": {"carried": 2, "pickup_admitted": 1}}},
            {"terminal": "victory", "equipment_opportunities": {"weapon": {"carried": 1, "equip_admitted": 1},
                                                                "food": {"pickup_admitted": 3}}},
            {"terminal": "action_budget", "equipment_opportunities": {}},
            {"terminal": "wall_timeout"},
        ]
        report = summarize(rows)
        self.assertEqual(report["runs_reporting_equipment"], 3)
        self.assertEqual(report["equipment_opportunity_totals"], {
            "weapon": {"carried": 3, "pickup_admitted": 1, "equip_admitted": 1},
            "food": {"pickup_admitted": 3},
        })
        self.assertEqual(rows[0]["equipment_opportunities"]["weapon"]["carried"], 2)

    def test_counts_victory_and_distinguishes_disclosed_and_undisclosed_deaths(self):
        rows = [
            {"seed": 42, "terminal": "victory", "max_depth": 26, "amulet_acquired": True,
             "victory_verified": True},
            {"seed": 43, "terminal": "death", "max_depth": 19, "last_combat_events": [
                {"type": "ability", "target": "observer", "outcome": "applied",
                 "ability": {"id": "rogue.energy_drain"}},
                {"type": "died", "actor": "observer"},
            ]},
            {"seed": 44, "terminal": "death", "max_depth": 15},
            {"seed": 45, "terminal": "wall_timeout"},
        ]
        result = summarize(rows)
        self.assertEqual(result["victories"], 1)
        self.assertEqual(result["amulets_acquired"], 1)
        self.assertEqual(result["max_depth"], 26)
        self.assertEqual(result["deaths_by_cause"], {"rogue.energy_drain": 1, "undisclosed": 1})
        self.assertEqual(result["results"], rows)

    def test_counts_each_disclosed_condition_once_in_the_final_action_interval(self):
        faint = {"type": "condition", "condition": {"id": "rogue.faint"}}
        slow = {"type": "condition", "condition": {"id": "rogue.slow"}}
        death = {"terminal": "death", "actions": 1}
        rows = [
            {**death, "events_since_previous_action": [faint, slow, faint]},
            {**death, "events_since_previous_action": [], "last_combat_events": [faint]},
            {**death, "last_combat_events": [slow]},
            {**death, "actions": 0, "events_since_previous_action": [slow]},
            {"terminal": "action_budget", "actions": 1, "events_since_previous_action": [faint]},
        ]
        result = summarize(rows)
        self.assertEqual(result["deaths_reporting_final_action_events"], 2)
        self.assertEqual(result["deaths_with_final_condition_event"], {"rogue.faint": 1, "rogue.slow": 1})

    def test_attributes_injury_through_the_players_interrupted_intention(self):
        from rogue_o_matic_cohort import death_cause

        events = [
            {"type": "effect", "ability": {"id": "rogue.venomous_bite"}},
            {"type": "ability", "caster": "snake", "target": "player", "outcome": "applied",
             "ability": {"id": "rogue.venomous_bite"}},
            {"type": "interrupted", "actor": "player"},
            {"type": "died", "actor": "player", "cause": "injury"},
        ]
        self.assertEqual(death_cause({"last_combat_events": events}), "rogue.venomous_bite")
        self.assertEqual(death_cause({"last_combat_events": events[-1:]}), "injury")
        events.append({"type": "died", "actor": "other", "cause": "starvation"})
        self.assertEqual(death_cause({"last_combat_events": events, "self_target": "player"}),
                         "rogue.venomous_bite")

    def test_death_summary_can_use_the_final_journal_when_the_snapshot_is_missing(self):
        attack = {"type": "ability", "caster": "snake", "target": "hero", "outcome": "applied",
                  "ability": {"id": "rogue.venomous_bite"}}
        death = {"type": "died", "actor": "hero", "cause": "injury"}
        journal_only = {"terminal": "death", "self_target": "hero", "events_since_previous_action": [attack, death]}
        snapshot = {**journal_only, "last_combat_events": [{**death, "cause": "starvation"}]}
        self.assertEqual(summarize([journal_only, snapshot])["deaths_by_cause"],
                         {"rogue.venomous_bite": 1, "starvation": 1})

    def test_incomplete_combat_events_preserve_only_supported_death_causes(self):
        death = {"type": "died", "actor": "hero", "cause": "injury"}
        strike = {"type": "ability", "caster": "orc", "target": "hero", "outcome": "applied",
                  "ability": {"id": "strike"}}
        for history, expected in (([strike, {}, death], "injury"), ([strike, None, death], "injury"),
                                  ([{**strike, "ability": "unknown"}, death], "unidentified_ability"),
                                  ([death, {"type": "died"}], "undisclosed"), (None, "undisclosed")):
            with self.subTest(history=history):
                row = {"terminal": "death", "last_combat_events": history}
                self.assertEqual(summarize([row])["deaths_by_cause"], {expected: 1})

    def test_malformed_actor_ids_cannot_identify_the_player_in_death_reports(self):
        for victim in (True, 1, {}, []):
            death = {"type": "died", "actor": victim, "cause": "injury"}
            for identity in ({}, {"self_target": victim}):
                with self.subTest(victim=victim, identity=identity):
                    row = {"terminal": "death", "last_combat_events": [death], **identity}
                    self.assertEqual(summarize([row])["deaths_by_cause"], {"undisclosed": 1})

    def test_multiple_deaths_without_a_player_target_leave_attack_attribution_unresolved(self):
        from rogue_o_matic_cohort import death_cause

        events = [
            {"type": "died", "actor": "snake", "cause": "starvation"},
            {"type": "ability", "caster": "orc", "target": "hero", "outcome": "applied",
             "ability": {"id": "strike"}},
            {"type": "died", "actor": "hero", "cause": "injury"},
        ]
        report = {"last_combat_events": events}
        self.assertEqual(death_cause(report), "undisclosed")
        self.assertEqual(death_cause(dict(report, self_target="snake")), "starvation")
        self.assertEqual(death_cause(dict(report, self_target="hero")), "strike")

    def test_depth_distribution_counts_each_run_and_preserves_missing_observations(self):
        rows = [{"terminal": "death", "max_depth": floor} for floor in (2, 12, 2)]
        rows.extend([{"terminal": "client_error"}, {"terminal": "wall_timeout", "max_depth": 0}])
        rows.extend({"terminal": "client_error", "max_depth": value} for value in (None, True, "26", 1.5, -1))
        summary = summarize(rows)
        self.assertEqual(summary["runs_by_max_depth"], {"2": 2, "12": 1, "unobserved": 7})
        self.assertEqual((summary["runs"], summary["max_depth"]), (10, 12))
        self.assertEqual(summarize([])["runs_by_max_depth"], {})

    def test_only_the_players_interruptions_can_bridge_an_attack_and_death(self):
        from rogue_o_matic_cohort import death_cause

        attack = {"type": "ability", "caster": "snake", "target": "hero", "outcome": "applied",
                  "ability": {"id": "rogue.venomous_bite"}}
        death = {"type": "died", "actor": "hero", "cause": "injury"}
        for actor, expected in (("hero", "rogue.venomous_bite"), ("other", "injury")):
            with self.subTest(actor=actor):
                events = [attack, {"type": "interrupted", "actor": actor},
                          {"type": "interrupted", "actor": "hero"}, death]
                self.assertEqual(death_cause({"self_target": "hero", "last_combat_events": events}), expected)

    def test_attributes_an_applied_unseen_attack_without_inventing_its_identity(self):
        from rogue_o_matic_cohort import death_cause

        attack = {"type": "unseen_ability", "caster": None, "target": "hero", "outcome": "applied"}
        death = {"type": "died", "actor": "hero", "cause": "injury"}
        report = {"self_target": "hero", "last_combat_events": [
            attack, {"type": "interrupted", "actor": "hero"}, death,
        ]}
        self.assertEqual(death_cause(report), "unseen_ability")
        attack["outcome"] = "miss"
        self.assertEqual(death_cause(report), "injury")
        attack.update(outcome="applied", target="other")
        self.assertEqual(death_cause(report), "injury")

    def test_latest_applied_hit_before_death_distinguishes_reflection_from_unseen_damage(self):
        from rogue_o_matic_cohort import death_cause

        reflected = {"type": "ability", "caster": "hero", "target": "hero", "outcome": "applied",
                     "ability": {"id": "rogue.wand_fire"}}
        unseen = {"type": "unseen_ability", "target": "hero", "outcome": "applied"}
        death = {"type": "died", "actor": "hero", "cause": "injury"}
        for events, expected in (([reflected, unseen, death], "unseen_ability"),
                                 ([unseen, reflected, death], "rogue.wand_fire")):
            with self.subTest(expected=expected):
                self.assertEqual(death_cause({"self_target": "hero", "last_combat_events": events}), expected)

    def test_anonymous_effect_between_an_attack_and_death_preserves_the_reported_injury(self):
        from rogue_o_matic_cohort import death_cause

        events = [
            {"type": "ability", "caster": "snake", "target": "hero", "outcome": "applied",
             "ability": {"id": "rogue.venomous_bite"}},
            {"type": "anonymous_ability", "caster": "mage", "target": "hero", "outcome": "applied"},
            {"type": "died", "actor": "hero", "cause": "injury"},
        ]
        report = {"self_target": "hero", "last_combat_events": events,
                  "last_nutrition": {"kind": "required", "reserve": -3, "starve_at": -3}}
        self.assertEqual(death_cause(report), "injury")

    def test_reports_starvation_instead_of_the_last_self_targeted_search(self):
        events = [{"type": "ability", "caster": "player", "target": "player",
                   "outcome": "applied", "ability": {"id": "rogue.search"}},
                  {"type": "died", "actor": "player"}]
        rows = [
            {"terminal": "death", "last_combat_events": events,
             "last_nutrition": {"kind": "required", "reserve": -3, "starve_at": -3}},
            {"terminal": "death", "last_combat_events": events},
            {"terminal": "death", "last_combat_events": [
                {**events[0], "ability": {"id": "rogue.wand_lightning"}}, events[1]]},
        ]
        self.assertEqual(summarize(rows)["deaths_by_cause"],
                         {"starvation": 1, "undisclosed": 1, "rogue.wand_lightning": 1})

    def test_missing_nutrition_measurements_leave_the_cause_of_death_undisclosed(self):
        partial_readings = [
            None, {"kind": "required", "reserve": -3}, {"kind": "required", "starve_at": -3},
            {"kind": "required", "reserve": None, "starve_at": -3},
        ]
        rows = [{"terminal": "death", "last_nutrition": reading} for reading in partial_readings]
        rows.append({"terminal": "death", "last_nutrition": {"kind": "required", "reserve": 0, "starve_at": 0}})
        self.assertEqual(summarize(rows)["deaths_by_cause"], {"undisclosed": 4, "starvation": 1})

    def test_closest_return_floor_excludes_outbound_travel(self):
        from pathlib import Path
        import tempfile

        from rogue_o_matic_cohort import trace_report

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "turns.jsonl"
            rows = []
            for floor, acquired, expected in [(1, False, None), (26, True, 26),
                                              (12, True, 12), (13, True, 12)]:
                rows.append({"floor": floor, "amulet_acquired": acquired, "action": {"type": "wait"}})
                path.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
                _, report = trace_report(path)
                self.assertEqual(report["closest_return_floor"], expected)

    def test_longest_unchanged_map_requires_consecutive_observations_on_one_floor(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        action = {"type": "wait"}
        samples = [(1, 10, 0), (1, 10, 20), (2, 10, 500), (2, 11, 1000),
                   (2, 11, 1030), None, (2, 11, 5000), (2, None, 6000),
                   (2, 11, 7000), (2, 11, 7010), (2, 11, 3), (2, 11, 35)]
        rows = []
        for sample in samples:
            if sample is None:
                rows.append(None)
            else:
                floor, cells, tick = sample
                rows.append({"floor": floor, "tick": tick, "known_cells": cells, "action": action})
        rows[-1] = {"floor": 2, "tick": 35, "known_cells": 11, "terminal": "action_budget"}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "trace.jsonl"
            path.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
            _, progress = trace_report(path)
        self.assertEqual(progress["longest_unchanged_map"], {"floor": 2, "known_cells": 11,
                         "start_tick": 3, "end_tick": 35, "elapsed_ticks": 32})

    def test_counts_decision_reasons_across_gaps_and_legacy_rows(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        action = {"floor": 1, "action": {"type": "wait"}}
        rows = [dict(action, reason="recover"), None, action, dict(action, reason=[]),
                dict(action, reason="recover"), {"terminal": "action_budget", "reason": "done"}]
        with tempfile.TemporaryDirectory() as directory:
            trace = Path(directory) / "turns.jsonl"
            trace.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
            _, progress = trace_report(trace)
        self.assertEqual(progress["actions"], 4)
        self.assertEqual(progress["actions_by_reason"], {"recover": 2})

    def test_elapsed_ticks_by_reason_use_only_consecutive_observations(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        def action(tick, reason):
            return {"tick": tick, "floor": 1, "action": {"type": "wait"}, "reason": reason}

        rows = [action(10, "recover"), action(110, "recover"), None, action(500, "search"),
                action(490, "explore"), action(True, "legacy"), action(600, "search"),
                {"terminal": "death", "tick": 660}]
        with tempfile.TemporaryDirectory() as directory:
            trace = Path(directory) / "turns.jsonl"
            trace.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
            _, progress = trace_report(trace)
        self.assertEqual(progress["elapsed_ticks_by_reason"], {"recover": 100, "search": 60})
        self.assertEqual(progress["elapsed_ticks_by_reason_and_action"], {"recover": {"wait": 100}, "search": {"wait": 60}})

    def test_search_elapsed_time_separates_walking_from_using_the_ability(self):
        import tempfile
        from pathlib import Path
        from rogue_o_matic_cohort import trace_report

        rows = [{"tick": 10, "floor": 1, "reason": "search", "action": {"type": "move"}},
                {"tick": 151, "floor": 1, "reason": "search", "action": {"type": "use_ability", "id": "rogue.search"}},
                {"tick": 251, "terminal": "no_disclosed_route"}]
        with tempfile.TemporaryDirectory() as directory:
            trace = Path(directory) / "turns.jsonl"
            trace.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
            _, progress = trace_report(trace)
        self.assertEqual(progress["elapsed_ticks_by_reason_and_action"], {"search": {"move": 141, "use_ability": 100}})
        self.assertEqual(progress["elapsed_ticks_by_reason"], {"search": 241})

    def test_terminal_acquisition_survives_without_a_final_position(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        rows = [{"action": {"type": "pickup"}, "floor": 3, "cell": "vault", "amulet_acquired": False},
                {"terminal": "victory", "amulet_acquired": True, "max_depth": 3}]
        with tempfile.TemporaryDirectory() as directory:
            trace = Path(directory) / "turns.jsonl"
            trace.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
            _, progress = trace_report(trace)
        self.assertTrue(progress["amulet_acquired"])
        self.assertIsNone(progress["closest_return_floor"])
        self.assertEqual(progress["actions"], 1)

    def test_final_landing_updates_return_distance_and_food_reserve(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        departing = {"floor": 3, "action": {"type": "move", "direction": "up"},
                     "amulet_acquired": True, "nutrition_reserve": 20}
        arriving = {"terminal": "action_budget", "floor": 2, "cell": "landing",
                    "known_cells": 5, "tick": 150, "nutrition_reserve": 18, "amulet_acquired": True}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "turns.jsonl"
            path.write_text("\n".join(map(json.dumps, (departing, arriving))), encoding="utf-8")
            _, progress = trace_report(path)
        self.assertEqual(progress["actions"], 1)
        self.assertEqual(progress["closest_return_floor"], 2)
        self.assertEqual(progress["stair_transitions"], [
            {"from": 3, "to": 2, "before_reserve": 20, "after_reserve": 18},
        ])
        self.assertEqual(progress["floors"]["2"]["first_reserve"], 18)

    def test_acquisition_count_requires_a_boolean_observation(self):
        rows = [{"terminal": "action_budget", "amulet_acquired": value} for value in (True, False, "false", None)]
        self.assertEqual(summarize(rows)["amulets_acquired"], 1)

    def test_verified_victories_in_older_reports_count_as_one_acquisition_each(self):
        verified = {"terminal": "victory", "victory_verified": True}
        rows = [verified, {**verified, "amulet_acquired": False}, {**verified, "amulet_acquired": True},
                {"terminal": "victory"}, {"terminal": "client_error", "victory_verified": True},
                {"terminal": "death", "amulet_acquired": True}]
        summary = summarize(rows)
        self.assertEqual((summary["victories"], summary["amulets_acquired"]), (3, 4))
        self.assertNotIn("amulet_acquired", verified)

    def test_unverified_claim_does_not_count_as_a_victory(self):
        self.assertEqual(summarize([{"terminal": "victory"}])["victories"], 0)

    def test_counts_confirmed_search_and_travel_and_records_reserve_by_floor(self):
        from pathlib import Path
        import tempfile

        from rogue_o_matic_cohort import trace_report

        def turn(floor, action, status, reserve):
            return {"floor": floor, "action": action, "result": {"status": status}, "nutrition_reserve": reserve}

        rows = [turn(1, {"type": "wait"}, "confirmed", None),
                turn(1, {"type": "use_ability", "id": "rogue.search"}, "confirmed", 300),
                turn(1, {"type": "use_ability", "id": "rogue.search"}, "rejected", 280),
                turn(1, {"type": "move", "direction": "down"}, "confirmed", 250),
                turn(2, {"type": "move", "direction": "west"}, "confirmed", 240),
                turn(2, {"type": "wait"}, "confirmed", None),
                turn(1, {"type": "wait"}, "confirmed", 310)]
        with tempfile.TemporaryDirectory() as directory:
            trace = Path(directory) / "turns.jsonl"
            trace.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
            _, progress = trace_report(trace)
        self.assertEqual(progress["floors"], {
            "1": {"searches_admitted": 1, "searches_resolved": 0, "searches_failed": 0, "moves_admitted": 1, "first_reserve": 300,
                  "last_reserve": 310, "lowest_reserve": 250},
            "2": {"searches_admitted": 0, "searches_resolved": 0, "searches_failed": 0, "moves_admitted": 1, "first_reserve": 240,
                  "last_reserve": 240, "lowest_reserve": 240},
        })
        self.assertEqual(progress["stair_transitions"], [
            {"from": 1, "to": 2, "before_reserve": 250, "after_reserve": 240},
            {"from": 2, "to": 1, "before_reserve": None, "after_reserve": 310},
        ])

    def test_prices_resolved_supply_steps_and_counts_reversals_without_new_terrain(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        rows = [{"floor": 1, "tick": tick, "cell": square, "known_cells": size,
                 "action": {"type": "move"}, "reason": reason, "nutrition_reserve": reserve,
                 "result": {"status": "confirmed", "receipt": {"intention": str(tick)}},
                 "previous_intention_id": str(tick - 100), "previous_intention_phase": "resolved"}
                for tick, square, size, reason, reserve in [
                    (0, "a", 9, "seek_supplies", 20), (100, "b", 9, "explore", 18),
                    (200, "a", 9, "explore", 17), (300, "b", 10, "explore", 16)]]
        rows[-1]["reason"] = "seek_supplies"
        rows.append({**rows[-1], "cell": "a", "tick": 400, "nutrition_reserve": 10,
                     "previous_intention_id": "300", "previous_intention_phase": "cancelled",
                     "action": {"type": "wait"}})
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "turns.jsonl"
            log.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")
            _, progress = trace_report(log)
        self.assertEqual(progress["supply_detours"], {"ticks": 100, "reserve_spent": 2, "resolved_steps": 1})
        self.assertEqual(progress["reversals_without_new_terrain"], 1)

    def test_supply_cost_survives_missing_terrain_samples_on_a_round_trip(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        rows = [
            {"floor": 1, "cell": cell, "tick": tick, "reason": "seek_supplies",
             "action": {"type": "move"}, "result": {"status": "confirmed", "receipt": {"intention": str(tick)}},
             "previous_intention_id": str(tick - 10), "previous_intention_phase": "resolved"}
            for tick, cell in [(10, "hall"), (20, "door"), (30, "hall")]
        ]
        with tempfile.TemporaryDirectory() as directory:
            trace = Path(directory) / "turns.jsonl"
            trace.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
            _, progress = trace_report(trace)
        self.assertEqual(progress["supply_detours"], {"ticks": 20, "reserve_spent": 0, "resolved_steps": 2})
        self.assertEqual(progress.get("reversals_without_new_terrain", 0), 0)

    def test_move_without_a_receipt_preserves_floor_totals_and_has_no_resolved_cost(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        move = {"floor": 1, "tick": 10, "cell": "hall", "known_cells": 2, "reason": "seek_supplies",
                "action": {"type": "move"}, "result": {"status": "confirmed", "receipt": None}}
        final = {"terminal": "action_budget", "floor": 1, "tick": 20, "cell": "door", "known_cells": 2}
        with tempfile.TemporaryDirectory() as directory:
            log = Path(directory) / "turns.jsonl"
            log.write_text(json.dumps(move) + "\n" + json.dumps(final), encoding="utf-8")
            terminal, progress = trace_report(log)
        self.assertEqual(terminal, final)
        self.assertEqual(progress["floors"]["1"]["moves_admitted"], 1)
        self.assertEqual(progress["supply_detours"]["resolved_steps"], 0)

    def test_final_position_prices_the_last_supply_step_without_another_action(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        move = {"floor": 2, "cell": "hall", "known_cells": 5, "tick": 100, "nutrition_reserve": 90,
                "action": {"type": "move"}, "reason": "seek_supplies",
                "result": {"status": "confirmed", "receipt": {"intention": "step"}}}
        final = {"terminal": "action_budget", "floor": 2, "cell": "door", "known_cells": 5,
                 "tick": 220, "nutrition_reserve": 87, "previous_intention_id": "step",
                 "previous_intention_phase": "resolved"}
        with tempfile.TemporaryDirectory() as directory:
            trace = Path(directory) / "turns.jsonl"
            for start_tick, end_tick, ticks, untimed in ((100, 220, 120, 0), (None, 220, 0, 1),
                                                        (100, None, 0, 1), (220, 100, 0, 1)):
                with self.subTest(start_tick=start_tick, end_tick=end_tick):
                    rows = [dict(move, tick=start_tick), dict(final, tick=end_tick)]
                    for row in rows:
                        if row["tick"] is None:
                            del row["tick"]
                    trace.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
                    _, progress = trace_report(trace)
                    self.assertEqual(progress["actions"], 1)
                    expected = {"ticks": ticks, "reserve_spent": 3, "resolved_steps": 1}
                    if untimed:
                        expected["untimed_steps"] = untimed
                    self.assertEqual(progress["supply_detours"], expected)

    def test_invalid_reserve_readings_preserve_detour_timing_and_valid_floor_samples(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        move = {"floor": 1, "cell": "hall", "known_cells": 2, "tick": 10, "reason": "seek_supplies",
                "action": {"type": "move"}, "result": {"status": "confirmed", "receipt": {"intention": "move"}}}
        end = {"floor": 1, "cell": "shelf", "known_cells": 2, "tick": 35, "terminal": "action_budget",
               "previous_intention_id": "move", "previous_intention_phase": "resolved"}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "turns.jsonl"
            for before, after in ((90, "bad"), (True, 90)):
                with self.subTest(before=before, after=after):
                    rows = [dict(move, nutrition_reserve=before), dict(end, nutrition_reserve=after)]
                    path.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
                    terminal, progress = trace_report(path)
                    self.assertEqual(terminal, rows[-1])
                    self.assertEqual(progress["supply_detours"], {"ticks": 25, "reserve_spent": 0, "resolved_steps": 1})
                    floor = progress["floors"]["1"]
                    self.assertEqual((floor["first_reserve"], floor["lowest_reserve"], floor["last_reserve"]),
                                     (90, 90, 90))

    def test_trace_gap_breaks_movement_costs_and_floor_transitions(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        move = {"floor": 1, "cell": "start", "known_cells": 4, "tick": 100, "nutrition_reserve": 30,
                "reason": "seek_supplies", "action": {"type": "move"},
                "result": {"status": "confirmed", "receipt": {"intention": "step"}}}
        end = {"terminal": "action_budget", "cell": "landing", "known_cells": 5, "tick": 500,
               "nutrition_reserve": 20, "previous_intention_id": "step", "previous_intention_phase": "resolved"}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "turns.jsonl"
            for gap in ('{"action":', "null", "{}", '{"action":{"type":"move"}}'):
                for floor in (1, 2):
                    with self.subTest(gap=gap, floor=floor):
                        path.write_text("\n".join((json.dumps(move), gap, json.dumps(dict(end, floor=floor)))),
                                        encoding="utf-8")
                        terminal, progress = trace_report(path)
                        self.assertEqual(terminal["floor"], floor)
                        self.assertEqual(progress["actions"], 1)
                        self.assertEqual(progress["supply_detours"]["resolved_steps"], 0)
                        self.assertEqual(progress["stair_transitions"], [])

    def test_correlates_search_resolution_with_its_admission_floor(self):
        from pathlib import Path
        import tempfile

        from rogue_o_matic_cohort import trace_report

        def search(intention):
            return {"floor": 1, "action": {"type": "use_ability", "id": "rogue.search"},
                    "result": {"status": "confirmed", "receipt": {"intention": intention}}}

        rows = [search("first"), search("second"), search("third"),
                {"floor": 1, "action": {"type": "wait"}, "previous_intention_id": "third",
                 "previous_intention_phase": "cancelled"},
                {"floor": 2, "action": {"type": "wait"}, "previous_intention_id": "third",
                 "previous_intention_phase": "resolved"},
                {"floor": 1, "action": {"type": "wait"}, "previous_intention_id": "first",
                 "previous_intention_phase": "started"},
                {"floor": 1, "action": {"type": "wait"}, "previous_intention_id": "second",
                 "previous_intention_phase": "queued"},
                {"floor": 2, "action": {"type": "wait"}, "previous_intention_id": "first",
                 "previous_intention_phase": "resolved"},
                {"terminal": "action_budget", "previous_intention_id": "second",
                 "previous_intention_phase": "failed"}]
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "turns.jsonl"
            path.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
            _, progress = trace_report(path)
        floor = progress["floors"]["1"]
        self.assertEqual((floor["searches_admitted"], floor["searches_resolved"],
                          floor["searches_failed"]), (3, 1, 1))

    def test_trace_reader_preserves_complete_rows_around_invalid_utf8(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        first = b'{"floor":1,"action":{"type":"wait"}}\n'
        last = b'{"terminal":"action_budget","floor":1,"cell":"end","known_cells":3}'
        broken = b'{"reason":"\xe2\x82'
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "turns.jsonl"
            for tail, expected_terminal in ((broken, None), (broken + b'"}\n' + last, "action_budget")):
                with self.subTest(expected_terminal=expected_terminal):
                    path.write_bytes(first + tail)
                    terminal, progress = trace_report(path)
                    self.assertEqual(terminal and terminal["terminal"], expected_terminal)
                    self.assertEqual(progress["actions"], 1)
                    self.assertEqual(progress["max_depth"], 1)

    def test_client_trace_keeps_intact_turns_around_malformed_action_results(self):
        from pathlib import Path
        import tempfile
        from unittest.mock import Mock
        from rogue_o_matic_cohort import play_on_server

        rows = [
            {"floor": 1, "action": {"type": "wait"}},
            {"floor": 8, "cell": "bad", "action": {"type": "move"}, "result": None},
            {"floor": 9, "cell": "bad", "action": {"type": "move"},
             "result": {"status": "confirmed", "receipt": ["bad"]}},
            {"floor": 10, "action": {}, "result": {"status": "confirmed"}},
            {"floor": 3, "cell": "stairs", "action": {"type": "wait"}},
            {"terminal": "action_budget"},
        ]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            client = root / "client.py"
            client.write_text("".join(f"print({json.dumps(row)!r})\n" for row in rows)
                              + "raise SystemExit(1)\n", encoding="utf-8")
            server = Mock()
            server.until.return_value = '{"address":"localhost:1"}'
            report = play_on_server(server, "test", 1, 2, 15, root / "turns.jsonl", 26, "amulet", client, False)
        self.assertEqual((report["terminal"], report["actions"], report["max_depth"]), ("action_budget", 2, 3))
        self.assertEqual(report["stair_transitions"], [])

    def test_invalid_floor_rows_do_not_erase_progress_from_valid_observations(self):
        import tempfile
        from pathlib import Path
        from rogue_o_matic_cohort import trace_report

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "turns.jsonl"
            path.write_text(
                '{"floor":1,"action":{"type":"wait"}}\n'
                '{"floor":true,"action":{"type":"wait"}}\n'
                '{"floor":"2","cell":"bad","terminal":"death"}\n'
                '{"floor":3,"cell":"end","terminal":"action_budget"}\n', encoding="utf-8")
            terminal, progress = trace_report(path)
        self.assertEqual(terminal["terminal"], "action_budget")
        self.assertEqual((progress["actions"], progress["max_depth"]), (1, 3))
        self.assertEqual(set(progress["floors"]), {"1", "3"})
        self.assertEqual(progress["stair_transitions"], [])

    def test_partial_trace_preserves_depth_and_actions_when_the_last_row_is_incomplete(self):
        from pathlib import Path
        import tempfile
        from rogue_o_matic_cohort import trace_report

        with tempfile.TemporaryDirectory() as directory:
            trace = Path(directory) / "turns.jsonl"
            trace.write_text(
                '{"action":{"type":"wait"},"floor":1}\n'
                '{"action":{"type":"move"},"floor":3,"amulet_acquired":true}\n'
                '{"action":', encoding="utf-8")
            terminal, progress = trace_report(trace)
        self.assertIsNone(terminal)
        self.assertEqual((progress["actions"], progress["max_depth"]), (2, 3))
        self.assertTrue(progress["amulet_acquired"])
        self.assertIsNone(progress["floors"]["1"]["lowest_reserve"])

    def run_policy(self, results, budget):
        events = []
        turns = []
        actions = (Move(Direction.EAST), Move(Direction.WEST))
        bot = Mock()
        bot.depth = 3
        bot.carrying_objective.return_value = False
        bot.ready_to_train.return_value = False
        bot.travel_times.ascent = {}

        def choose(turn):
            events.append(("choose", turn.tick))
            return actions[(turn.tick - 100) % 2], "explore"

        bot.choose.side_effect = choose

        def decisions():
            for index, result in enumerate([*results, None]):
                tick = 100 + index
                events.append(("observe", tick))
                turn = Mock(terminal=False, tick=tick, devices=(), inventory=(), ground_items=(), equipment=())
                turn.submit.return_value = result
                turns.append(turn)
                yield SimpleNamespace(turn=turn, previous=None, stalled=False, combat=None)

        records = []
        with (
            patch.multiple(runner, trace_decision=Mock(return_value={}),
                           trace_health=Mock(return_value={}),
                           trace_position=Mock(return_value={}),
                           trace_first_sightings=Mock(return_value={})),
            patch.object(runner, "sleep", side_effect=lambda seconds: events.append(("wait", seconds))),
        ):
            report = runner.play(None, bot, budget, records.append, decisions=decisions())
        return report, events, turns, bot, records

    def test_only_definite_pre_admission_refusal_waits_then_replans(self):
        good = Result(Outcome.CONFIRMED, "new", None)
        report, events, turns, bot, records = self.run_policy([refusal(), good], 2)
        self.assertEqual(events, [("observe", 100), ("choose", 100), ("wait", .25),
                                  ("observe", 101), ("choose", 101), ("observe", 102)])
        turns[0].submit.assert_called_once_with(Move(Direction.EAST))
        turns[1].submit.assert_called_once_with(Move(Direction.WEST))
        turns[2].submit.assert_not_called()
        self.assertEqual(bot.admitted.call_count, 1)
        self.assertEqual(bot.admitted.call_args.args[2], good)
        self.assertEqual(report["terminal"], "action_budget")
        self.assertEqual([x["result"]["status"] for x in records], ["rejected", "confirmed"])

    def test_uncertain_outcome_and_unrelated_refusal_are_not_retried(self):
        for result in (refusal(status=Outcome.UNKNOWN), refusal(code="invalid_request"),
                       refusal(intention="already-admitted")):
            with self.subTest(result=result):
                _, events, turns, bot, _ = self.run_policy([result], 2)
                self.assertEqual(events, [("observe", 100), ("choose", 100)])
                self.assertEqual(len(turns), 1)
                bot.admitted.assert_not_called()

    def test_a_refused_step_is_replanned_without_repeating_it_or_waiting_forever(self):
        blocked = refusal(code="invalid_action")
        report, _, turns, bot, _ = self.run_policy([blocked, blocked, Result(Outcome.CONFIRMED, "new", None)], 3)
        # The stub alternates directions, so each refused step differs from the one before.
        self.assertEqual([call.args[1] for call in bot.step_refused.call_args_list],
                         [Move(Direction.EAST), Move(Direction.WEST)])
        self.assertEqual(bot.admitted.call_count, 1)
        self.assertEqual(report["terminal"], "action_budget")

        report, _, turns, bot, _ = self.run_policy([blocked] * 8, 20)
        # Two refused steps, then a refused wait, which nothing can improve on.
        self.assertEqual(len(turns), 3)
        turns[2].submit.assert_called_once_with(Wait())
        self.assertEqual(bot.step_refused.call_count, 2)
        bot.admitted.assert_not_called()

    def test_a_player_refused_in_every_direction_waits_and_then_walks_on(self):
        blocked, good = refusal(code="invalid_action"), Result(Outcome.CONFIRMED, "new", None)
        report, _, turns, bot, records = self.run_policy([blocked, blocked, good, blocked, good], 5)
        self.assertEqual([turn.submit.call_args.args[0] for turn in turns[:5]], [
            Move(Direction.EAST), Move(Direction.WEST), Wait(), Move(Direction.WEST), Move(Direction.EAST)])
        self.assertEqual([row["reason"] for row in records],
                         ["explore", "explore", "wait_after_refusal", "explore", "explore"])
        self.assertEqual(report["terminal"], "action_budget")

    def play_steps(self, phases, *, elapsed=0, actions=(Move(Direction.EAST),)):
        """Admit every action, then report each phase in turn with `elapsed` ticks spent on it."""
        bot = Mock(depth=3)
        bot.carrying_objective.return_value = bot.ready_to_train.return_value = False
        bot.travel_times.ascent = {}
        choices = iter(actions * len(phases))
        bot.choose.side_effect = lambda turn: (next(choices), "seek_stairs")
        turns = []

        def decisions():
            previous = None
            for index, phase in enumerate([None, *phases]):
                turn = Mock(terminal=False, tick=100 + index * elapsed, devices=(), inventory=(), ground_items=(),
                            equipment=())
                turn.outcome_of.return_value = phase
                turn.submit.return_value = Result(Outcome.CONFIRMED, f"step {index}", None)
                turns.append(turn)
                yield SimpleNamespace(turn=turn, previous=previous, stalled=False, combat=None)
                previous = turn.submit.return_value

        with patch.multiple(runner, trace_decision=Mock(return_value={}), trace_health=Mock(return_value={}),
                            trace_position=Mock(return_value={}), trace_previous_intention=Mock(return_value={}),
                            trace_first_sightings=Mock(return_value={})):
            runner.play(None, bot, len(phases), lambda row: None, decisions=decisions())
        return bot, [turn.submit.call_args.args[0] for turn in turns[:-1]]

    def test_an_admitted_step_that_fails_in_no_time_is_not_repeated_forever(self):
        failed, resolved = ActivityPhase.FAILED, ActivityPhase.RESOLVED
        east = Move(Direction.EAST)
        bot, submitted = self.play_steps([failed, resolved, failed, failed])
        # The policy always wants the same step. A wait lets time pass between two attempts at it.
        self.assertEqual(submitted, [east, Wait(), east, Wait()])
        self.assertEqual([call.args[1] for call in bot.step_refused.call_args_list], [east, east])

        for phases, elapsed in (([resolved] * 3, 100), ([failed] * 3, 100)):
            with self.subTest(phases=phases, elapsed=elapsed):
                bot, submitted = self.play_steps(phases, elapsed=elapsed)
                self.assertEqual(submitted, [east] * 3)
                bot.step_refused.assert_not_called()

    def test_repeated_refusals_stop_at_bounded_limit(self):
        _, events, turns, bot, _ = self.run_policy([refusal()] * 6, 20)
        self.assertEqual([value for name, value in events if name == "wait"], [.25, .5, 1, 2, 4])
        self.assertEqual(len(turns), 6)
        bot.admitted.assert_not_called()

    def test_no_wait_past_action_budget(self):
        _, events, turns, _, _ = self.run_policy([refusal()], 1)
        self.assertEqual(events, [("observe", 100), ("choose", 100)])
        self.assertEqual(len(turns), 1)

