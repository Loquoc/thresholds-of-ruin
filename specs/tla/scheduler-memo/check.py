"""Run the bounded TLC model plus optional broken-variant and witness checks."""
import argparse
from pathlib import Path
import re
import subprocess
import tempfile


HERE = Path(__file__).resolve().parent
MODULE = "SchedulerMemo"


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
            timeout=600,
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
            "Witness omits the clock",
            "Witness(b) == <<b.head, b.tick, b.frozen, b.bound>>",
            "Witness(b) == <<b.head, 0, b.frozen, b.bound>>",
        ),
        (
            "Witness omits frozen actors",
            "Witness(b) == <<b.head, b.tick, b.frozen, b.bound>>",
            "Witness(b) == <<b.head, b.tick, 0, b.bound>>",
        ),
        (
            "Witness omits input boundaries",
            "Witness(b) == <<b.head, b.tick, b.frozen, b.bound>>",
            "Witness(b) == <<b.head, b.tick, b.frozen, 0>>",
        ),
        (
            "Heads count per branch instead of process-wide",
            "!.head = IF nextStamp <= MaxStamp THEN nextStamp ELSE 0])",
            "!.head = IF br[n].head < MaxStamp THEN br[n].head + 1 ELSE 0])",
        ),
        (
            "Rewind restores the allocator",
            "    /\\ SetBranch(\"live\", br[\"snap\"])\n    /\\ UNCHANGED nextStamp\n",
            "    /\\ SetBranch(\"live\", br[\"snap\"])\n    /\\ nextStamp' = snapNext\n",
        ),
        (
            "An exhausted head is trusted",
            "Eligible(b) == b.head # 0",
            "Eligible(b) == TRUE",
        ),
    )
    for name, old, new in mutants:
        print(f"{name}:", run(jar, replace_once(spec, old, new), config, "ReuseIsCanonical"))

    witnesses = (
        ("Reuse after a rewind", 'lastCheck = <<"live", "hit">> /\\ lastEvent = "rewind"'),
        ("Reuse after a commit", 'lastCheck = <<"live", "hit">> /\\ lastEvent = "commit"'),
        ("Reuse in a candidate", 'lastCheck = <<"cand", "hit">>'),
        (
            "Recheck after a freeze that published nothing",
            'lastCheck = <<"live", "miss">> /\\ lastEvent = "freeze"\n'
            '    /\\ \\E e \\in entries : e.w[1] = br["live"].head /\\ e.w[3] # br["live"].frozen',
        ),
        (
            "Recheck with time alone",
            'lastCheck = <<"live", "miss">> /\\ lastEvent = "tick"\n'
            '    /\\ \\E e \\in entries : e.w[1] = br["live"].head /\\ e.w[2] # br["live"].tick',
        ),
        ("An exhausted allocator", '\\E n \\in Present : br[n].head = 0'),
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
