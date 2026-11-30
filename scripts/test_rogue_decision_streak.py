"""Decision streaks in ordinary player traces."""

import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from rogue_decision_streak import longest_streak


def move(floor, cell, reason, tick):
    return dict(floor=floor, cell=cell, reason=reason, tick=tick, action={"type": "move"})


class DecisionStreakTests(unittest.TestCase):
    def test_gaps_floor_changes_and_other_decisions_split_streaks(self):
        rows = [move(1, "a", "retreat", 1), None, move(1, "b", "retreat", 2),
                move(2, "c", "retreat", 3), move(2, "d", "break_contact", 4),
                move(2, "c", "retreat", 5), move(2, "d", "eat", 6),
                move(2, "d", "retreat", 7), {"terminal": "death", "tick": 8}]
        trace = io.BytesIO("\n".join(map(json.dumps, rows)).encode())
        self.assertEqual(longest_streak(trace, {"break_contact", "retreat"}),
                         {"floor": 2, "decisions": 3, "distinct_origins": 2,
                          "first_tick": 3, "last_tick": 5})

    def test_a_missing_origin_breaks_a_tie_in_favor_of_the_first_sequence(self):
        rows = [move(1, "a", "retreat", 1), move(1, None, "retreat", 2), move(1, "b", "retreat", 3)]
        trace = io.BytesIO("\n".join(map(json.dumps, rows)).encode())
        result = longest_streak(trace, {"retreat"})
        self.assertEqual((result["decisions"], result["first_tick"]), (1, 1))

    def test_longer_uninterrupted_exploration_does_not_mask_a_retreat_streak(self):
        reasons = ["explore"] * 5 + ["eat", "explore", "retreat", "explore", "eat", "retreat"]
        rows = [move(2, str(i % 2), reason, i) for i, reason in enumerate(reasons)]

        def find(required):
            log = io.BytesIO("\n".join(map(json.dumps, rows)).encode())
            return longest_streak(log, {"explore"}, required=required)

        result = find({"explore", "retreat"})
        self.assertEqual((result["first_tick"], result["decisions"]), (6, 3))
        self.assertIsNone(find({"explore", "search"}))

    def test_cli_can_require_all_named_reasons(self):
        with tempfile.TemporaryDirectory() as temp:
            trace = Path(temp) / "turns.jsonl"
            rows = [dict(move(1, "a", "explore", 1), known_cells=3),
                    dict(move(1, "b", "retreat", 2), known_cells=4),
                    dict(move(1, "a", "explore", 3), known_cells=4),
                    move(1, "a", "explore", 4), move(1, "b", "retreat", 5), move(1, "a", "explore", 6)]
            trace.write_text("\n".join(map(json.dumps, rows)), encoding="utf-8")
            proc = subprocess.run([sys.executable, str(Path(__file__).with_name("rogue_decision_streak.py")),
                                   str(trace), "--require-reason", "explore", "--require-reason", "retreat", "--stable-cell-count"],
                                  check=True, capture_output=True, text=True)
            report = json.loads(proc.stdout)["longest_streak"]
            self.assertEqual((report["first_tick"], report["last_tick"], report["decisions"]), (2, 3, 2))

    def test_cli_handles_an_interrupted_trace_and_no_matches(self):
        with tempfile.TemporaryDirectory() as temp:
            trace = Path(temp) / "turns.jsonl"
            trace.write_text(json.dumps(move(3, "a", "retreat", 10)) + "\n{", encoding="utf-8")
            for reason, count in (("retreat", 1), ("recover", 0)):
                proc = subprocess.run([sys.executable, str(Path(__file__).with_name("rogue_decision_streak.py")),
                                       str(trace), "--reason", reason], check=True, capture_output=True, text=True)
                report = json.loads(proc.stdout)
                self.assertEqual(report["trace"], str(trace))
                self.assertEqual(report["longest_streak"]["decisions"] if report["longest_streak"] else 0, count)
