"""Compare actual Rogue population surveys for consecutive fixed seeds."""
import argparse
from collections import Counter
import json
from math import ceil
from pathlib import Path

ARROW = "rogue.generated_arrow"
BOW = "rogue.shortbow"
FLOORS = 15


def summarize(rows, seeds):
    """Require one receipt per requested seed/floor before judging balance."""
    by_seed = {seed: {} for seed in range(seeds)}
    placed, failed = Counter(), Counter()
    sources = Counter()
    for row in rows:
        seed, depth = row["seed"], row["depth"]
        if seed not in by_seed or not 1 <= depth <= FLOORS or depth in by_seed[seed]:
            raise ValueError(f"Unexpected or duplicate receipt: seed {seed}, floor {depth}")
        ordinary = row["ordinary"]
        by_seed[seed][depth] = ordinary.get(ARROW, 0)
        placed.update(ordinary)
        failed.update(row["ordinary_failed"])
        for source in ("treasure_arrow_stacks", "carried_arrow_stacks", "arrow_traps"):
            sources[source] += row[source]
    if any(len(floors) != FLOORS for floors in by_seed.values()):
        raise ValueError("Missing floor receipts")
    first = sorted(next((depth for depth in range(1, FLOORS + 1) if floors[depth]), FLOORS + 1)
                   for floors in by_seed.values())
    droughts = sum(any(not any(floors[d] for d in range(start, start + 10))
                       for start in range(1, FLOORS - 8)) for floors in by_seed.values())
    total_floors = seeds * FLOORS
    def percentile(percent):
        depth = first[ceil(seeds * percent / 100) - 1]
        return depth if depth <= FLOORS else f">{FLOORS}"
    return {
        "seeds": seeds, "floors": total_floors,
        "ordinary_arrow_stacks_per_floor": placed[ARROW] / total_floors,
        "ordinary_shortbows_per_floor": placed[BOW] / total_floors,
        "ordinary_other_loot_per_floor": (placed.total() - placed[ARROW] - placed[BOW]) / total_floors,
        "ordinary_by_archetype": dict(sorted(placed.items())),
        "ordinary_placement_failures": dict(sorted(failed.items())),
        "fraction_with_arrows_by_floor_10": sum(depth <= 10 for depth in first) / seeds,
        "fraction_with_arrows_by_floor_15": sum(depth <= 15 for depth in first) / seeds,
        "first_arrow_floor_median": percentile(50),
        "first_arrow_floor_p90": percentile(90),
        "fraction_with_a_ten_floor_drought": droughts / seeds,
        "other_arrow_sources": sources,
    }


def receipts(paths):
    for path in paths:
        with path.open(encoding="utf-8") as source:
            for line in source:
                if line.startswith('{'):
                    yield json.loads(line)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", type=Path, nargs="+", required=True)
    parser.add_argument("--after", type=Path, nargs="+", required=True)
    parser.add_argument("--seeds", type=int, default=2048)
    args = parser.parse_args(argv)
    if args.seeds <= 0:
        parser.error("--seeds must be positive")
    result = {key: summarize(receipts(paths), args.seeds) for key, paths in (
        ("before", args.before), ("after", args.after))}
    after = result["after"]
    result["meets_placement_targets"] = (
        0.17 <= after["ordinary_arrow_stacks_per_floor"] <= 0.23
        and after["fraction_with_arrows_by_floor_10"] >= 0.85
        and after["fraction_with_arrows_by_floor_15"] >= 0.93
    )
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
