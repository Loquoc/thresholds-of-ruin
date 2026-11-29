"""Validate dedicated coexisting-planes performance workload v1."""
import argparse
import json

from workload_report import (is_duration, nonnegative_counts, positive_counts,
                             read_rows, require, summarize_matrix)

ALL_CASES = (
    "empty-r16",
    "empty-r64",
    "dense-a8",
    "dense-a32",
    "shift-h100",
    "shift-h1000",
    "topology-r16-p4",
    "topology-r64-p4",
    "detach-r32",
)
SMOKE_CASES = (
    "empty-r16",
    "dense-a8",
    "shift-h100",
    "topology-r16-p4",
    "detach-r32",
)
CASE_SPECS = {
    "empty-r16": dict(regions=16, planes=2, actors=1, player_commands=100),
    "empty-r64": dict(regions=64, planes=2, actors=1, player_commands=100),
    "dense-a8": dict(regions=1, planes=2, actors=13, player_commands=21),
    "dense-a32": dict(regions=1, planes=2, actors=37, player_commands=21),
    "shift-h100": dict(regions=1, planes=2, actors=1, player_commands=100),
    "shift-h1000": dict(regions=1, planes=2, actors=1, player_commands=1000),
    "topology-r16-p4": dict(regions=16, planes=4, actors=8, player_commands=60),
    "topology-r64-p4": dict(regions=64, planes=4, actors=8, player_commands=60),
    "detach-r32": dict(regions=32, planes=2, actors=17, player_commands=220),
}
VECTOR_TIMINGS = ("command_ms", "disclosure_projection_ms", "wire_encode_ms", "wire_decode_ms")
SCALAR_TIMINGS = (
    "simulation_ms", "perception_ms", "navigation_ms",
    "region_transition_ms", "region_fallback_read_ms", "region_fallback_build_ms",
    "checkpoint_capture_ms", "flush_ms", "reopen_ms",
)
TIMINGS = VECTOR_TIMINGS + SCALAR_TIMINGS
POSITIVE_FIELDS = (
    "regions", "planes", "actors", "commands", "player_commands",
    "wire_observations", "wire_full_bytes", "wire_sent_bytes",
    "final_save_bytes", "records_loaded",
)
NONNEGATIVE_FIELDS = (
    "ai_commands", "plane_shifts", "plane_glide_checks", "plane_coactivated_regions",
    "plane_channel_cells", "plane_channel_actor_scans", "plane_empty_shadow_builds",
    "hook_facts_noted", "hook_handler_calls",
    "regions_built", "region_records_read", "prepared_builds", "fallback_builds",
    "prepared_reads", "fallback_reads", "wire_deltas",
    "checkpoint_bytes", "journal_bytes", "checkpoints",
    "records_replayed", "checkpoint_sequence",
)
COUNTS = POSITIVE_FIELDS + NONNEGATIVE_FIELDS
KEYS = ("case",)
FIELDS = set(
    ("workload", "version", "case", "sample", "seed", "exact_reopen")
    + TIMINGS
    + COUNTS
)


def check_row(row):
    require(set(row) == FIELDS, "missing or unexpected planes benchmark fields")
    require(row["seed"] == 42, "planes workload uses fixed seed 42")
    require(row["exact_reopen"] is True, "reopen state equality must be verified")
    positive_counts(row, POSITIVE_FIELDS)
    nonnegative_counts(row, NONNEGATIVE_FIELDS)

    spec = CASE_SPECS[row["case"]]
    for field in ("regions", "planes", "actors", "player_commands"):
        require(row[field] == spec[field], f"{row['case']} {field} must equal {spec[field]}")
    require(row["commands"] == row["player_commands"] + row["ai_commands"],
            "commands must equal player_commands + ai_commands")
    require(row["wire_observations"] == row["player_commands"],
            "each player command records one wire observation")
    require(row["wire_deltas"] <= row["wire_observations"],
            "wire_deltas cannot exceed wire_observations")
    require(row["records_loaded"] >= row["commands"],
            "reopen must load at least every committed command")
    require(row["records_replayed"] + row["checkpoint_sequence"] == row["records_loaded"],
            "recovery replay + checkpoint_sequence must equal records_loaded")

    require(isinstance(row["command_ms"], list) and len(row["command_ms"]) == row["commands"],
            "command_ms must have one entry per command")
    for field in ("disclosure_projection_ms", "wire_encode_ms", "wire_decode_ms"):
        require(isinstance(row[field], list) and len(row[field]) == row["player_commands"],
                f"{field} must have one entry per player command")
    for field in TIMINGS:
        values = row[field] if isinstance(row[field], list) else [row[field]]
        require(all(is_duration(v) for v in values), f"invalid {field} duration")

    # Case-specific behavioral witness invariants.
    case = row["case"]
    if case.startswith("empty-"):
        require(row["plane_coactivated_regions"] > 0, "empty derived corridor must coactivate shadow regions")
        require(row["regions_built"] > 0, "empty derived corridor must stream and build regions ahead")
        require(row["prepared_builds"] + row["fallback_builds"] == row["regions_built"],
                "regions_built must partition cleanly into prepared + fallback builds")
    elif case.startswith("dense-"):
        require(row["ai_commands"] > 0, "dense native population must execute AI turns")
        require(row["plane_shifts"] >= 1, "dense case must shift onto the Ethereal plane")
        require(row["plane_channel_cells"] > 0, "mirror channel must project material echo cells")
        require(row["plane_channel_actor_scans"] > 0, "mirror channel must scan loaded actors")
    elif case.startswith("shift-"):
        expected_cycles = 25 if case == "shift-h100" else 250
        require(row["plane_shifts"] == expected_cycles * 2,
                "shift churn must shift to Ethereal and return each cycle")
        require(row["plane_glide_checks"] == expected_cycles * 2,
                "shift churn must roll two ether-glide checks per cycle")
        require(row["checkpoints"] > 0 and row["checkpoint_bytes"] > 0,
                "shift churn must emit durable checkpoints")
    elif case.startswith("topology-"):
        require(row["plane_coactivated_regions"] > 0, "multi-plane topology must coactivate overlap partners")
        require(row["regions_built"] > 0, "multi-plane topology must stream and build overlap groups ahead")
        require(row["prepared_builds"] + row["fallback_builds"] == row["regions_built"],
                "regions_built must partition cleanly into prepared + fallback builds")
    elif case == "detach-r32":
        require(row["plane_coactivated_regions"] > 0, "detach case must coactivate overlap partners")
        require(row["regions_built"] > 0, "detach case must stream and build populated overlap groups")
        require(row["region_records_read"] > 0, "detach case must re-read detached overlap groups from disk")
        require(row["region_records_read"] == row["prepared_reads"] + row["fallback_reads"],
                "region_records_read must partition into prepared + fallback reads")


def summarize(rows, *, smoke=False):
    require(type(smoke) is bool, "smoke selection must be explicit")
    rows = list(rows)
    cases = {(case,) for case in (SMOKE_CASES if smoke else ALL_CASES)}
    reports = summarize_matrix(
        rows,
        matches=lambda r: r.get("workload") == "planes" and r.get("version") == 1,
        key_fields=KEYS,
        cases=cases,
        check_row=check_row,
        sample_ids=(0,),
        timings=TIMINGS,
        counts=COUNTS,
    )
    # Cross-case deterministic scaling assertions when full matrix is present.
    if not smoke:
        by_case = {r["case"]: r for r in rows}
        require(
            by_case["empty-r64"]["plane_coactivated_regions"]
            == by_case["empty-r16"]["plane_coactivated_regions"],
            "empty derived streaming coactivation must not scale with corridor length",
        )
        require(
            by_case["topology-r64-p4"]["plane_coactivated_regions"]
            == by_case["topology-r16-p4"]["plane_coactivated_regions"],
            "multi-plane topology coactivation must not scale with total regions",
        )
        require(
            by_case["dense-a32"]["plane_channel_actor_scans"]
            > by_case["dense-a8"]["plane_channel_actor_scans"],
            "dense-a32 must scan more actors than dense-a8",
        )
    return reports


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("samples")
    parser.add_argument("--smoke", action="store_true", help="require only the 5-case smoke subset")
    args = parser.parse_args()
    print(json.dumps(summarize(read_rows(args.samples), smoke=args.smoke), indent=2))
