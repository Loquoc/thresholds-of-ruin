"""Find the longest same-floor sequence of selected decisions in each Rogue bot trace."""

import argparse
from itertools import groupby
import json
from pathlib import Path

from rogue_o_matic_cohort import trace_rows


def longest_streak(log, reasons, *, required=frozenset(), stable_cell_count=False):
    """Find the earliest longest sequence containing every required reason."""
    allowed = set(reasons) | required

    def group_key(row):
        if row is None or "terminal" in row or not isinstance(row.get("cell"), str):
            return None
        reason = row.get("reason")
        if not isinstance(reason, str) or reason not in allowed:
            return None
        if stable_cell_count:
            known = row.get("known_cells")
            if type(known) is not int or known < 0:
                return None
            return row["floor"], known
        return row["floor"]

    best = None
    for key, streak in groupby(trace_rows(log), group_key):
        if key is None:
            continue
        first = next(streak)
        last = first
        missing = set(required)
        missing.discard(first["reason"])
        origins = {first["cell"]}
        decisions = 1
        for last in streak:
            missing.discard(last["reason"])
            origins.add(last["cell"])
            decisions += 1
        if missing:
            continue
        if best is None or decisions > best["decisions"]:
            best = {"floor": first["floor"], "decisions": decisions, "distinct_origins": len(origins),
                    "first_tick": first.get("tick"), "last_tick": last.get("tick")}
    return best


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("traces", type=Path, nargs="+")
    parser.add_argument("--reason", action="append", default=[],
                        help="include this policy decision reason (repeatable)")
    parser.add_argument("--require-reason", action="append", default=[],
                        help="include this reason and require it to occur in the sequence (repeatable)")
    parser.add_argument("--stable-cell-count", action="store_true",
                        help="split on changes or missing samples in the number of mapped cells")
    args = parser.parse_args()
    if not (args.reason or args.require_reason):
        parser.error("select at least one --reason or --require-reason")
    reasons = set(args.reason)
    required = set(args.require_reason)
    for path in args.traces:
        with path.open("rb") as log:
            streak = longest_streak(log, reasons, required=required, stable_cell_count=args.stable_cell_count)
            print(json.dumps({"trace": str(path), "longest_streak": streak}))


if __name__ == "__main__":
    main()
