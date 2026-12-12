"""Capture several wizard waypoints with one Rogue server and one live 3D client."""
import argparse
import json
from pathlib import Path
import shutil
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "scripts"))
from process_harness import ProcessTestCase, WIZARD_TOKEN


def capture_route(harness, renderer, stops, output, *, torch=False):
    if torch:
        wizard = harness.wizard()
        try:
            harness.wizard_command(wizard, "item give self recipe rogue.torch")
        finally:
            wizard.stop(save=False)
        player, _ = harness.adventure()
        try:
            harness.say(player, "wield torch")
            reply = harness.say(player, "ignite torch")
            if "finish igniting" not in reply.lower():
                raise RuntimeError(f"Could not light the review torch: {reply}")
        finally:
            player.stop(save=False)
    records = []
    frames = harness.directory / "waypoint-frames"
    window = harness.launch("tor-client-3d", ["--connect", harness.address, "--actor", "1",
                            "--capture", frames, "--capture-every", "1"], executable=renderer)
    for index, (name, region, x, y, z) in enumerate(stops):
        if region == "here":
            location = f"here offset {int(x):+d} {int(y):+d} {int(z):+d}"
        else:
            location = f"{int(region)} {int(x)} {int(y)} {int(z)}"
        wizard, _ = harness.client(WIZARD_TOKEN, observe=True, actor=1, omit_memory=True, compact_background=True)
        try:
            harness.wizard_command(wizard, f"teleport 1 {location}")
            observed = harness.request(wizard, {"type": "observe"})["state"]["observation"]
        finally:
            wizard.stop(save=False)
        foot = next(c for c in observed["visible_cells"] if c["position"] == {"x": 0, "y": 0, "z": 0})
        frame = harness.frame(window, lambda f: f.get("type") == "3d_frame" and f.get("gpu_readback")
                              and f.get("has_control") and f.get("foot_cell") == foot["key"]
                              and any(a["is_self"] and a["model_ready"] for a in f["actors"]), seconds=120)
        stem = f"{index+1:02d}-{name}"
        shutil.copyfile(frame["png"], output / (stem + ".png"))
        (output / (stem + ".json")).write_text(json.dumps(observed), encoding="utf-8")
        style = observed["cell_styles"][foot["style"]] if foot.get("style") is not None else observed["atmosphere"]
        record = dict(stop=name, level=observed.get("level_name"), location=location,
                      surface=style.get("surface"), mix=style.get("mix"),
                      client_pid=window.child.pid, png=stem + ".png")
        actor = next(a for a in frame["actors"] if a["is_self"])
        record["support_height"] = actor["world"][1] - (frame["world_feet"][2] - 0.5)
        records.append(record)
        print(json.dumps(record), flush=True)
    (output / "route.json").write_text(json.dumps(records, indent=2), encoding="utf-8")
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scenario", type=Path, default=ROOT / "scenarios/rogue")
    parser.add_argument("--torch", action="store_true",
                        help="equip and ignite a held torch for review in a Rogue wizard game")
    parser.add_argument("--seed", type=int, required=True)
    parser.add_argument("--renderer", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True, help="new capture directory")
    parser.add_argument("--stop", action="append", nargs=5, required=True,
                        metavar=("NAME","REGION","X","Y","Z"),
                        help="region-local coordinates, or 'here' and a relative offset")
    args = parser.parse_args()
    for name, region, *xyz in args.stop:
        if not name or any(not (c.isalnum() or c in '_-') for c in name):
            parser.error("stop names may contain letters, digits, underscores and hyphens")
        try:
            if region != "here": int(region)
            for value in xyz: int(value)
        except ValueError:
            parser.error("expected integer region and coordinates, or 'here' and an integer offset")
    renderer = args.renderer.resolve(strict=True)
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    ProcessTestCase.setUpClass()
    harness = ProcessTestCase()
    harness.setUp()
    try:
        harness.server(scenario=args.scenario.resolve(), seed=args.seed, wizard=True)
        capture_route(harness, renderer, args.stop, output, torch=args.torch)
    finally:
        harness.doCleanups()


if __name__ == "__main__":
    main()
