"""Fast Rust format and lint gate before expensive CI lanes; never qualification.

The commands come from the verifier's complete debug Rust partition, so the
gate checks exactly what that partition checks. Partitions still run their own
fmt and clippy steps: a passing preflight only lets expensive lanes start, and
a failing one stops a run that would need another push anyway.
"""
import argparse
import os
from pathlib import Path
import shlex
import subprocess
import sys

import verify

ROOT = Path(__file__).resolve().parent.parent
STAGES = ("fmt", "clippy")


def commands():
    """Exact fmt and clippy steps of the full debug Rust partition, in order."""
    steps = verify.plan("full", set(), [], ci_profile="debug", ci_partition="rust")
    found = {name: (command, environment) for name, command, environment in steps if name in STAGES}
    if set(found) != set(STAGES):
        raise ValueError("verifier partition no longer defines " + ", ".join(sorted(set(STAGES) - set(found))))
    return {name: found[name] for name in STAGES}


def run(stage, runner=subprocess.run):
    if stage not in STAGES:
        raise ValueError(f"unknown preflight stage: {stage}")
    command, environment = commands()[stage]
    print("$ " + shlex.join(command), flush=True)
    result = runner(command, cwd=ROOT, env={**os.environ, **environment}, check=False)
    if result.returncode:
        print(f"::error title=Rust {stage} preflight::{stage} failed; expensive lanes did not start. "
              f"Run `{shlex.join(command)}` locally.", flush=True)
    return result.returncode


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", choices=STAGES)
    args = parser.parse_args(argv)
    return run(args.stage)


if __name__ == "__main__":
    sys.exit(main())
