"""Render the Dungeon Hall's native forms without issued clothing or weapons."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import subprocess
import tomllib

CLIENT = Path(__file__).resolve().parents[1]

# Width occupied by one model, standing height and turn toward the viewer.
# Each pair shares one camera. Frame the full wingspan and tail in profile.
FRAMING = {
    "beetle": (1.62, 0.62, 31), "bile-demon": (2.4, 1.50, 15),
    "dark-angel": (2.90, 1.88, 19), "dark-elf": (1.10, 1.42, 14),
    "dragon-whelp": (1.67, 1.08, 48), "drider": (1.89, 1.44, 26),
    "fairy": (1.31, 1.31, 11), "firefly": (1.26, 0.97, 77),
    "fly": (1.35, 0.99, 58), "giant": (2.36, 3.18, 16),
    "goblin": (0.91, 1.16, 15), "hellhound": (1.91, 1.11, 42),
    "horned-reaper": (1.50, 1.87, 14), "imp": (0.88, 1.01, 30),
    "magic-colossus": (1.57, 1.83, 20), "magic-eye": (1.98, 1.49, 24),
    "salamander": (2.43, 1.44, 53), "skeleton": (1.12, 1.40, 17),
    "spider": (1.69, 0.66, 27), "tentacle": (1.66, 1.34, 72),
    "unicorn": (1.98, 1.66, 47),
}


def studies():
    source = json.loads((CLIENT / "review-scripts/dungeon-hall.json").read_text(encoding="utf-8"))
    species = tomllib.loads((CLIENT / "scenarios/dungeon-hall/catalog/creatures.toml")
                            .read_text(encoding="utf-8"))["creatures"]["species"]
    return [(actor["id"], actor["model"], species["rogue." + actor["id"].replace("-", "_")]["gender_choices"])
            for actor in source["actors"]]


def scene(rows, profile=False):
    actors, cameras, captures = [], [], []
    for i, (name, model, genders) in enumerate(rows):
        spacing, height, yaw = FRAMING[name]
        if profile:
            yaw = 90
            spacing = max(spacing, {"salamander": 3.16, "dragon-whelp": 2.31,
                                    "unicorn": 2.43, "drider": 2.17,
                                    "hellhound": 2.43, "spider": 1.91,
                                    "beetle": 1.91, "firefly": 1.79, "fly": 1.79}.get(name, 0))
        x = (i - (len(rows) - 1) / 2) * 8
        for index, gender in enumerate(genders):
            offset = (index - (len(genders) - 1) / 2) * spacing
            actors.append(dict(id=f"{name}-{gender}", model=model, seed=29 if name == "unicorn" else 7,
                               body=dict(woman=gender == "female", build=1, hair=0, shade=2),
                               outfit="native", equipment=[], position=[x + offset, -0.5, 0],
                               yaw=yaw if index == 0 else -yaw))
        # Leave room above the crest and below the foremost supporting foot.
        view = max(height * 1.34, spacing * len(genders) * 0.745)
        y = height * 0.475 - 0.5
        elevation = 0.46 if name in ("spider", "beetle", "fly", "firefly") else 0.24
        views = [("-side", 1)] if profile else [("", 1), ("-back", -1)]
        for suffix, side in views:
            camera = name + suffix
            cameras.append(dict(id=camera, position=[x, y + view * elevation, side * view * 2.12],
                                target=[x, y, 0], fov_degrees=27))
            captures.append(dict(name=camera, camera=camera, tick=9))
    return dict(version=1, hz=30, viewport=[1440, 900], actors=actors, cameras=cameras, events=[],
                captures=captures, floor_color=[0.13, 0.15, 0.19])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    roster = studies()
    for profile in (False, True):
        render_groups(args, roster, profile)


def render_groups(args, roster, profile):
    for start in range(0, len(roster), 5):
        script = scene(roster[start:start + 5], profile)
        prefix = "profile" if profile else "group"
        source = args.output / f"{prefix}-{start}.json"
        source.write_text(json.dumps(script, indent=2) + "\n", encoding="utf-8")
        folder = source.with_suffix("")
        subprocess.run([args.executable.resolve(), "--scene-script", source, "--offscreen", "--capture", folder],
                       check=True)
        manifest = json.loads((folder / "manifest.json").read_text(encoding="utf-8"))
        if manifest["status"] != "complete" or len(manifest["captures"]) != len(script["captures"]):
            raise RuntimeError(f"Incomplete captures in {folder}")
        print(folder, flush=True)


if __name__ == "__main__":
    main()

