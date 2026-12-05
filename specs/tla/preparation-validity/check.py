"""Run the bounded TLC model plus optional broken-variant and witness checks."""
import argparse
from pathlib import Path
import re
import subprocess
import tempfile


HERE = Path(__file__).resolve().parent
MODULE = "PreparationValidity"


def replace_once(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"expected one model fragment: {old!r}")
    return text.replace(old, new)


def run(jar, spec, config, expectation=None):
    with tempfile.TemporaryDirectory(prefix="tor-tlc-") as directory:
        root = Path(directory)
        (root / f"{MODULE}.tla").write_text(spec, encoding="utf-8")
        (root / f"{MODULE}.cfg").write_text(config, encoding="utf-8")
        result = subprocess.run(
            [
                "java", "-Xmx1g", "-XX:+UseParallelGC", "-cp", str(jar), "tlc2.TLC",
                "-workers", "1", "-metadir", "states", "-config", f"{MODULE}.cfg", MODULE,
            ],
            cwd=root,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            check=False,
            timeout=300,
        )
    if expectation is None:
        match = re.search(r"(\d+) distinct states found, 0 states left on queue", result.stdout)
        if result.returncode == 0 and match and "No error has been found" in result.stdout:
            return f"{int(match[1]):,} distinct states, no violations"
    elif result.returncode == 12 and f"Invariant {expectation} is violated" in result.stdout:
        return f"observed expected counterexample to {expectation}"
    raise SystemExit(f"Unexpected TLC result ({result.returncode}):\n{result.stdout}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("jar", type=Path, help="local path to the upstream tla2tools.jar")
    parser.add_argument("--sanity", action="store_true", help="also check mutant and witness cases")
    args = parser.parse_args()
    jar = args.jar.resolve(strict=True)
    spec = (HERE / f"{MODULE}.tla").read_text(encoding="utf-8")
    config = (HERE / f"{MODULE}.cfg").read_text(encoding="utf-8")
    print("Baseline:", run(jar, spec, config))
    if not args.sanity:
        return

    mutants = (
        (
            "Rewind restores the stamp allocator",
            "    /\\ UNCHANGED <<cache, snapNext, lastCheck>>\n    /\\ UNCHANGED nextStamp\n",
            "    /\\ UNCHANGED <<cache, snapNext, lastCheck>>\n    /\\ nextStamp' = snapNext\n",
        ),
        (
            "Witness omits the actor clocks",
            "<<b.stamp[a], b.stamp[Other(a)], Clock(b, a), Clock(b, Other(a)),",
            "<<b.stamp[a], b.stamp[Other(a)], 0, 0,",
        ),
        (
            "Witness omits the target stamp",
            "<<b.stamp[a], b.stamp[Other(a)], Clock(b, a)",
            "<<b.stamp[a], 0, Clock(b, a)",
        ),
        (
            "Witness omits frozen bits",
            "      b.frozen[a], b.frozen[Other(a)], b.wid>>",
            "      FALSE, FALSE, b.wid>>",
        ),
        (
            "Entries do not hold their World allocation",
            "Held == Strong \\cup Weak",
            "Held == Strong",
        ),
    )
    for name, old, new in mutants:
        print(f"{name}:", run(jar, replace_once(spec, old, new), config, "ReuseIsCanonical"))

    witnesses = (
        ("Reuse after a rewind", 'lastCheck = <<"live", "hit", TRUE>> /\\ lastEvent = "rewind"'),
        ("Reuse after a commit", 'lastCheck = <<"live", "hit", TRUE>> /\\ lastEvent = "commit"'),
        ("Reuse in a candidate", 'lastCheck = <<"cand", "hit", TRUE>>'),
        (
            "Recheck after an equal-value republication",
            'lastCheck = <<"live", "miss", TRUE>> /\\ cache[1] # None\n'
            '    /\\ br["live"].rec[1] = 0 /\\ br["live"].stamp[1] > 2 /\\ br["live"].tick = 0\n'
            '    /\\ br["live"].wid = 1 /\\ br["live"].rec[2] = 0 /\\ br["live"].stamp[2] = 2',
        ),
        (
            "Interruption at a frozen boundary",
            'lastCheck = <<"live", "miss", FALSE>> /\\ br["live"].frozen[2]',
        ),
    )
    for name, state in witnesses:
        # Refuting the absence of a state proves that the scenario is reachable.
        witnessed = replace_once(
            spec, "=============================================================================",
            f"WitnessAbsent == ~(\n    {state}\n)\n=============================================================================",
        )
        witness_cfg = config.replace("CHECK_DEADLOCK", "    WitnessAbsent\nCHECK_DEADLOCK")
        print(f"{name}:", run(jar, witnessed, witness_cfg, "WitnessAbsent"))


if __name__ == "__main__":
    main()
