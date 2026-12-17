"""Measure visible frame cadence on Fire OS without changing the running app."""
import argparse
from collections import Counter
import json
import math
from pathlib import Path
import subprocess
import time


def parse(snapshot):
    lines = snapshot.splitlines()
    if not lines or not lines[0].isdigit() or int(lines[0]) <= 0:
        raise ValueError("No display period. Check adb access and SurfaceFlinger support.")
    times = set()
    for row in lines[1:]:
        if row.strip():
            _, presented, _ = map(int, row.split())
            if 0 < presented < 2**63 - 1:
                times.add(presented)
    if not times:
        raise ValueError("No presented frames. Check the package and active layer.")
    return int(lines[0]), times


def summarize(snapshots):
    snapshots = iter(snapshots)
    period, initial = parse(next(snapshots, ""))
    # Treat the last completed frame as the origin. Don't count the history
    # from before sampling, and don't clear global display statistics.
    times = [max(initial)]
    for snapshot in snapshots:
        refresh, current = parse(snapshot)
        if refresh != period:
            raise ValueError("Display refresh period changed during sampling.")
        if times[-1] not in current:
            raise ValueError("Display history gap. Check the layer or poll more frequently.")
        times.extend(sorted(t for t in current if t > times[-1]))
    if len(times) < 2:
        raise ValueError("No new presentations during sampling.")
    intervals = sorted(b - a for a, b in zip(times, times[1:]))
    counts = Counter(round(delta / period) for delta in intervals)
    n = len(intervals)
    return {
        "refresh_hz": round(1e9 / period, 2),
        "intervals": n,
        "duration_s": round(sum(intervals) / 1e9, 3),
        "fps": round(n * 1e9 / sum(intervals), 2),
        "p50_ms": round(intervals[math.ceil(n * 0.50) - 1] / 1e6, 3),
        "p95_ms": round(intervals[math.ceil(n * 0.95) - 1] / 1e6, 3),
        "max_ms": round(intervals[-1] / 1e6, 3),
        "refresh_counts": dict(sorted(counts.items())),
    }


def capture(args):
    package = "org.example.torprobe" + (".perftest" if args.separate else "")
    layer = package + "/android.app.NativeActivity#0"
    command = [args.adb, "shell", "dumpsys", "SurfaceFlinger", "--latency", layer]
    if args.save:
        args.save.mkdir(parents=True, exist_ok=False)
    end = time.monotonic() + args.seconds
    index = 0
    while True:
        snapshot = subprocess.check_output(command, text=True, timeout=10)
        if args.save:
            (args.save / f"{index:06}.txt").write_text(snapshot, encoding="utf-8")
        yield snapshot
        remaining = end - time.monotonic()
        if remaining <= 0:
            return
        time.sleep(min(0.5, remaining))
        index += 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--adb", default="adb")
    parser.add_argument("--separate", action="store_true", help="sample the .perftest app")
    parser.add_argument("--seconds", type=float, default=15)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--save", type=Path, help="new folder for raw snapshots")
    source.add_argument("--replay", type=Path, nargs="+", help="snapshots in capture order")
    args = parser.parse_args()
    if not math.isfinite(args.seconds) or args.seconds <= 0:
        parser.error("Duration must be positive and finite.")
    snapshots = (p.read_text(encoding="utf-8") for p in args.replay) if args.replay else capture(args)
    try:
        print(json.dumps(summarize(snapshots)))
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
