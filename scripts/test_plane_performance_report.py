"""Contract tests for the dedicated coexisting-planes performance validator."""
import copy
import unittest

import perf_compare
import plane_performance_report as report
from workload_report import InvalidWorkload


def sample_row(case):
    spec = report.CASE_SPECS[case]
    ai_commands = 20 if case.startswith("dense-") else 0
    player = spec["player_commands"]
    commands = player + ai_commands
    row = {
        "workload": "planes",
        "version": 1,
        "case": case,
        "sample": 0,
        "seed": 42,
        "regions": spec["regions"],
        "planes": spec["planes"],
        "actors": spec["actors"],
        "commands": commands,
        "player_commands": player,
        "ai_commands": ai_commands,
        "command_ms": [0.5] * commands,
        "disclosure_projection_ms": [0.2] * player,
        "wire_encode_ms": [0.1] * player,
        "wire_decode_ms": [0.1] * player,
        "simulation_ms": 1.0,
        "perception_ms": 1.0,
        "navigation_ms": 0.5,
        "region_transition_ms": 0.5,
        "region_fallback_read_ms": 0.1,
        "region_fallback_build_ms": 0.2,
        "checkpoint_capture_ms": 0.3,
        "flush_ms": 2.0,
        "reopen_ms": 5.0,
        "plane_shifts": 0,
        "plane_glide_checks": 0,
        "plane_coactivated_regions": 0,
        "plane_channel_cells": 0,
        "plane_channel_actor_scans": 0,
        "plane_empty_shadow_builds": 0,
        "hook_facts_noted": 0,
        "hook_handler_calls": 0,
        "regions_built": 0,
        "region_records_read": 0,
        "prepared_builds": 0,
        "fallback_builds": 0,
        "prepared_reads": 0,
        "fallback_reads": 0,
        "wire_observations": player,
        "wire_deltas": max(player - 1, 0),
        "wire_full_bytes": 10000,
        "wire_sent_bytes": 2500,
        "final_save_bytes": 32768,
        "checkpoint_bytes": 4096,
        "journal_bytes": 2048,
        "checkpoints": 1,
        "records_loaded": commands,
        "records_replayed": commands // 2,
        "checkpoint_sequence": commands - (commands // 2),
        "exact_reopen": True,
    }
    if case.startswith("empty-"):
        row["plane_coactivated_regions"] = 8
        row["regions_built"] = 10
        row["prepared_builds"] = 8
        row["fallback_builds"] = 2
    elif case.startswith("dense-"):
        row["plane_shifts"] = 1
        row["plane_glide_checks"] = 10
        row["plane_channel_cells"] = 400
        row["plane_channel_actor_scans"] = 130 if case == "dense-a8" else 370
        row["hook_facts_noted"] = 1
        row["hook_handler_calls"] = 1
    elif case.startswith("shift-"):
        cycles = 25 if case == "shift-h100" else 250
        row["plane_shifts"] = cycles * 2
        row["plane_glide_checks"] = cycles * 2
        row["plane_channel_cells"] = cycles * 100
        row["plane_channel_actor_scans"] = cycles * 2
        row["hook_facts_noted"] = cycles
        row["hook_handler_calls"] = cycles
    elif case.startswith("topology-"):
        row["plane_coactivated_regions"] = 18
        row["plane_empty_shadow_builds"] = 2
        row["regions_built"] = 24
        row["prepared_builds"] = 20
        row["fallback_builds"] = 4
    elif case == "detach-r32":
        row["plane_coactivated_regions"] = 12
        row["regions_built"] = 16
        row["prepared_builds"] = 14
        row["fallback_builds"] = 2
        row["region_records_read"] = 8
        row["prepared_reads"] = 6
        row["fallback_reads"] = 2
    return row


def all_rows(smoke=False):
    cases = report.SMOKE_CASES if smoke else report.ALL_CASES
    return [sample_row(case) for case in cases]


class PlanePerformanceReportTests(unittest.TestCase):
    def test_full_and_smoke_matrices_validate(self):
        full = report.summarize(all_rows())
        self.assertEqual(len(full), len(report.ALL_CASES))
        smoke = report.summarize(all_rows(smoke=True), smoke=True)
        self.assertEqual(len(smoke), len(report.SMOKE_CASES))

    def test_rejects_missing_case_unknown_field_and_bad_reopen(self):
        rows = all_rows()
        rows.pop()
        with self.assertRaises(InvalidWorkload):
            report.summarize(rows)

        rows = all_rows()
        rows[0]["extra"] = 1
        with self.assertRaises(InvalidWorkload):
            report.summarize(rows)

        rows = all_rows()
        rows[0]["exact_reopen"] = False
        with self.assertRaises(InvalidWorkload):
            report.summarize(rows)

    def test_enforces_cross_case_scaling_invariants(self):
        rows = all_rows()
        by_case = {r["case"]: r for r in rows}
        by_case["empty-r64"]["plane_coactivated_regions"] += 4
        with self.assertRaises(InvalidWorkload):
            report.summarize(rows)

        rows = all_rows()
        by_case = {r["case"]: r for r in rows}
        by_case["topology-r64-p4"]["plane_coactivated_regions"] += 3
        with self.assertRaises(InvalidWorkload):
            report.summarize(rows)

        rows = all_rows()
        by_case = {r["case"]: r for r in rows}
        by_case["dense-a32"]["plane_channel_actor_scans"] = by_case["dense-a8"]["plane_channel_actor_scans"]
        with self.assertRaises(InvalidWorkload):
            report.summarize(rows)

    def test_rejects_broken_build_and_read_partitions(self):
        rows = all_rows(smoke=True)
        by_case = {r["case"]: r for r in rows}
        by_case["detach-r32"]["prepared_reads"] += 1
        with self.assertRaises(InvalidWorkload):
            report.summarize(rows, smoke=True)

        rows = all_rows(smoke=True)
        by_case = {r["case"]: r for r in rows}
        by_case["topology-r16-p4"]["fallback_builds"] += 1
        with self.assertRaises(InvalidWorkload):
            report.summarize(rows, smoke=True)

        rows = copy.deepcopy(all_rows(smoke=True))
        rows[0]["command_ms"].pop()
        with self.assertRaises(InvalidWorkload):
            report.summarize(rows, smoke=True)

        # AI intention admission + execution can emit more journal records than commands.
        rows = all_rows(smoke=True)
        by_case = {r["case"]: r for r in rows}
        by_case["dense-a8"]["records_loaded"] += 5
        by_case["dense-a8"]["records_replayed"] += 5
        self.assertEqual(len(report.summarize(rows, smoke=True)), len(report.SMOKE_CASES))

        by_case["dense-a8"]["records_loaded"] = by_case["dense-a8"]["commands"] - 1
        by_case["dense-a8"]["records_replayed"] = 0
        by_case["dense-a8"]["checkpoint_sequence"] = by_case["dense-a8"]["records_loaded"]
        with self.assertRaises(InvalidWorkload):
            report.summarize(rows, smoke=True)

    def test_perf_compare_registers_planes_workload(self):
        units = perf_compare.parse_cases(["planes:empty-r16", "planes:dense-a32"], cycles=1)
        self.assertEqual(["planes"], [u.id for u in units])
        self.assertEqual(("empty-r16", "dense-a32"), units[0].groups)
        self.assertEqual(["--smoke"], units[0].validator_args(["--smoke", "--unrelated"]))


if __name__ == "__main__":
    unittest.main()
