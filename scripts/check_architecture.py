"""Enforce reviewed workspace edges, including optional/build/dev dependencies,
and keep deliberately mirrored sources identical."""

import argparse
import json
from pathlib import Path
import subprocess
import sys


ALLOWED = {
    "tor-world": set(),
    "tor-simulation": {"tor-world"},
    "tor-protocol": set(),
    "tor-scripting": {"tor-world", "tor-simulation"},
    "tor-server": {"tor-world", "tor-simulation", "tor-protocol", "tor-scripting"},
    "tor-client-common": {"tor-protocol"},
    "tor-client-bot": {"tor-client-common", "tor-protocol"},
    "tor-client-ascii": {"tor-client-common", "tor-protocol"},
    "tor-client-text": {"tor-client-common", "tor-protocol"},
    "tor-client-headless": {"tor-client-common", "tor-protocol"},
    "tor-client-3d": {"tor-client-3d-model", "tor-client-common", "tor-protocol"},
    "tor-client-sprite": {"tor-client-3d-model", "tor-client-common", "tor-protocol"},
    "tor-client-3d-model": {"tor-client-common", "tor-protocol"},
    "tor-test-support": {
        "tor-world", "tor-simulation", "tor-protocol", "tor-server",
        "tor-client-common", "tor-client-ascii", "tor-client-text",
    },
}

# Cargo metadata reports a normal dependency with kind None.
ALLOWED_BY_KIND = {
    # The native menu starts and shuts down its private loopback server.
    ("tor-client-3d", None): {"tor-server"},
    ("tor-client-sprite", None): {"tor-server"},
    # Server performance examples compose clients only in development targets.
    ("tor-server", "dev"): {"tor-client-common", "tor-client-ascii", "tor-test-support"},
}

# The wire and simulation crates may not depend on each other, yet both validate
# the same item identity and knowledge syntax. Each keeps its own types from one
# shared text: edit both copies together.
MIRRORED_SOURCES = (
    ("crates/protocol/src/item_identity.rs", "crates/simulation/src/item_identity.rs"),
    ("crates/protocol/src/item_knowledge.rs", "crates/simulation/src/item_knowledge.rs"),
)


def violations(metadata):
    members = set(metadata["workspace_members"])
    packages = [p for p in metadata["packages"] if p["id"] in members]
    names = {p["name"] for p in packages}
    errors = []
    for package in packages:
        name = package["name"]
        if name not in ALLOWED:
            errors.append(f"{name} has no dependency policy")
            continue
        for dependency in package["dependencies"]:
            target = dependency["name"]  # Cargo preserves the real name for aliases.
            if target in ALLOWED_BY_KIND.get((name, dependency.get("kind")), ()):
                continue
            if target in names or dependency.get("path") is not None:
                if target not in ALLOWED[name]:
                    errors.append(f"{name} -> {target} is forbidden")
    return sorted(set(errors))


def mirror_violations(root, pairs=MIRRORED_SOURCES):
    errors = []
    for original, mirror in pairs:
        source, copy = Path(root) / original, Path(root) / mirror
        if not copy.is_file():
            errors.append(f"{mirror} is missing; it mirrors {original}")
        elif not source.is_file():
            errors.append(f"{original} is missing; it mirrors {mirror}")
        elif source.read_bytes() != copy.read_bytes():
            errors.append(f"{mirror} differs from its mirror {original}")
    return errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cargo", default="cargo", help="Path to the Cargo executable")
    parser.add_argument("--manifest-path", help="Check an independently maintained workspace")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    command = [args.cargo, "metadata", "--format-version", "1", "--no-deps", "--locked"]
    if args.manifest_path:
        command.extend(["--manifest-path", args.manifest_path])
    result = subprocess.run(
        command,
        cwd=root, check=True, capture_output=True, text=True, encoding="utf-8",
    )
    errors = violations(json.loads(result.stdout))
    if errors:
        print("Dependency boundary violations:\n" + "\n".join(errors), file=sys.stderr)
        return 1
    if not args.manifest_path:
        drift = mirror_violations(root)
        if drift:
            print("Mirrored source drift:\n" + "\n".join(drift), file=sys.stderr)
            return 1
    print("Workspace dependency boundaries passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
