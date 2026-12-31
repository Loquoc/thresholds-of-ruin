"""Run a fixed seed cohort through the installed Python bot and a real server."""

import argparse
import hashlib
from collections import Counter, defaultdict
from dataclasses import dataclass
from importlib.machinery import EXTENSION_SUFFIXES
from importlib.util import find_spec
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
import tomllib

from process_harness import Process, ROOT
from rogue_combat import combat_death_cause
from rogue_o_matic import DEFAULT_OBJECTIVE_IDENTITY, DEFAULT_RETRIEVAL_DEPTH, player_exit_code


POLICY_FILES = (
    "rogue_o_matic.py",
    "rogue_player.py",
    "rogue_combat.py",
    "rogue_activity.py",
    "rogue_runner.py",
    "rogue_gear.py",
    "rogue_equipment_history.py",
    "rogue_food.py",
    "rogue_retreat.py",
    "rogue_search.py",
    "rogue_loot.py",
    "rogue_training.py",
    "rogue_tactics.py",
    "rogue_layout.py",
    "rogue_trials.py",
)


def death_cause(report):
    history = report.get("last_combat_events", report.get("events_since_previous_action", []))
    if cause := combat_death_cause(history, report.get("self_target")):
        return cause
    nutrition = report.get("last_nutrition")
    if isinstance(nutrition, dict) and nutrition.get("kind") == "required":
        reserve = nutrition.get("reserve")
        threshold = nutrition.get("starve_at")
        if type(reserve) is int and type(threshold) is int and reserve <= threshold:
            return "starvation"
    return "undisclosed"


def snapshot_policy(source, output):
    directory = output / "policy"
    directory.mkdir()
    hashes = {}
    for name in POLICY_FILES:
        data = (source / name).read_bytes()
        (directory / name).write_bytes(data)
        hashes[name] = hashlib.sha256(data).hexdigest()
    return directory / "rogue_o_matic.py", hashes


def snapshot_bindings(source, policy_directory):
    """Put the runnable package beside the policy so every seed imports the same bytes."""
    directory = policy_directory / "tor_client_bot"
    directory.mkdir()
    files = sorted(source.glob("*.py"))
    native = next((source / ("_native" + suffix) for suffix in EXTENSION_SUFFIXES
                   if (source / ("_native" + suffix)).is_file()), None)
    if native:
        files.append(native)
    hashes = {}
    for path in files:
        target = directory / path.name
        shutil.copyfile(path, target)
        with target.open("rb") as copied:
            hashes[path.name] = hashlib.file_digest(copied, "sha256").hexdigest()
    return hashes


def campaign_inputs(server, scenario, actor, policy):
    with server.open("rb") as executable:
        server_hash = hashlib.file_digest(executable, "sha256").hexdigest()
    inputs = {
        "server": str(server),
        "server_sha256": server_hash,
        "scenario": str(scenario),
        "actor": actor,
        "scenario_manifest_sha256": hashlib.sha256((scenario / "scenario.toml").read_bytes()).hexdigest(),
        "policy_sha256": hashlib.sha256(policy.read_bytes()).hexdigest(),
    }
    for key, name in (("scenario_rules_sha256", "rules.toml"),
                      ("scenario_validation_sha256", "validation.json")):
        path = scenario / name
        if path.is_file():
            inputs[key] = hashlib.sha256(path.read_bytes()).hexdigest()
    return inputs


def reported_max_depth(row: dict) -> int:
    """Return a positive floor number, or zero when the report supplies no usable depth."""
    depth = row.get("max_depth")
    return depth if type(depth) is int and depth > 0 else 0


def summarize_equipment(rows):
    """Sum per-run item counts. An empty equipment report contributes to coverage."""
    totals = {}
    reported = 0
    for row in rows:
        equipment = row.get("equipment_opportunities")
        if not isinstance(equipment, dict):
            continue
        reported += 1
        for category, stages in equipment.items():
            if isinstance(stages, dict):
                counts = totals.setdefault(category, Counter())
                counts.update({stage: n for stage, n in stages.items() if type(n) is int and n >= 0})
    return {"runs_reporting_equipment": reported, "equipment_opportunity_totals": totals}


def summarize_deaths(rows):
    causes = Counter()
    conditions = Counter()
    reported = 0
    for row in rows:
        if row["terminal"] != "death":
            continue
        causes[death_cause(row)] += 1
        events = row.get("events_since_previous_action")
        if not isinstance(events, list) or type(row.get("actions")) is not int or row["actions"] < 1:
            continue
        reported += 1
        seen = set()
        for event in events:
            if isinstance(event, dict) and event.get("type") == "condition":
                condition = event.get("condition")
                if isinstance(condition, dict) and isinstance(condition.get("id"), str):
                    seen.add(condition["id"])
        conditions.update(seen)
    return {
        "deaths_by_cause": dict(sorted(causes.items())),
        "deaths_reporting_final_action_events": reported,
        "deaths_with_final_condition_event": dict(sorted(conditions.items())),
    }


def summarize(rows):
    reached = Counter(map(reported_max_depth, rows))
    unobserved = reached.pop(0, 0)
    distribution = {str(floor): reached[floor] for floor in sorted(reached)}
    if unobserved:
        distribution["unobserved"] = unobserved
    victories = 0
    acquisitions = 0
    for row in rows:
        verified = row["terminal"] == "victory" and row.get("victory_verified") is True
        victories += verified
        acquisitions += verified or row.get("amulet_acquired") is True
    return {
        "runs": len(rows),
        "victories": victories,
        "amulets_acquired": acquisitions,
        "max_depth": max(reached, default=0),
        "runs_by_max_depth": distribution,
        **summarize_deaths(rows),
        **summarize_equipment(rows),
        "results": rows,
    }


def observed_reserve(row: dict) -> int | None:
    """Return a signed nutrition reading when the trace contains an integer sample."""
    value = row.get("nutrition_reserve")
    return value if type(value) is int else None


@dataclass(frozen=True)
class TraceSite:
    floor: int
    cell: str
    known_cells: int | None

    @classmethod
    def from_trace(cls, row):
        if row.get("floor") is None or row.get("cell") is None:
            return None
        count = row.get("known_cells")
        return cls(row["floor"], row["cell"], count if type(count) is int and count >= 0 else None)

    def retraces_without_discovery(self, start, via) -> bool:
        """The two steps returned to their start with unchanged map coverage."""
        return self.known_cells is not None and self == start and self.known_cells == via.known_cells


@dataclass(frozen=True)
class AdmittedMove:
    intention: str
    origin: TraceSite
    reason: str | None
    tick: int | None
    reserve: int | None

    @classmethod
    def from_trace(cls, row: dict, origin: TraceSite):
        result = row.get("result", {})
        if row.get("action", {}).get("type") != "move" or result.get("status") != "confirmed":
            return None
        receipt = result.get("receipt") or {}
        if intention := receipt.get("intention"):
            return cls(intention, origin, row.get("reason"), row.get("tick"), observed_reserve(row))
        return None

    def record_supply_cost(self, row: dict, detours: dict) -> None:
        """Count a resolved step even when its elapsed time cannot be measured."""
        detours["resolved_steps"] += 1
        end_tick = row.get("tick")
        if type(self.tick) is int and type(end_tick) is int and end_tick >= self.tick:
            detours["ticks"] += end_tick - self.tick
        else:
            detours["untimed_steps"] = detours.get("untimed_steps", 0) + 1
        end_reserve = observed_reserve(row)
        if end_reserve is not None and self.reserve is not None:
            detours["reserve_spent"] += max(0, self.reserve - end_reserve)

    def resolved_at(self, row, site: TraceSite) -> bool:
        return (row.get("previous_intention_id") == self.intention
                and row.get("previous_intention_phase") == "resolved"
                and self.origin.floor == site.floor and self.origin.cell != site.cell)


class FloorVisits:
    """Accumulate travel, nutrition, and search outcomes by floor across repeat visits."""

    def __init__(self) -> None:
        self.floors: dict[str, dict[str, int | None]] = {}
        self.transitions: list[dict[str, int | None]] = []
        self.previous_floor: int | None = None
        self.previous_reserve: int | None = None
        self.pending_searches: dict[str, str] = {}

    def resolve_search(self, row: dict) -> None:
        phase = row.get("previous_intention_phase")
        if phase in {"resolved", "failed", "cancelled"}:
            search_floor = self.pending_searches.pop(row.get("previous_intention_id"), None)
            if search_floor is not None and phase != "cancelled":
                self.floors[search_floor][f"searches_{phase}"] += 1

    def record_observation(self, row: dict) -> None:
        floor = row["floor"]
        reserve = observed_reserve(row)
        metrics = self.floors.setdefault(str(floor), {
            "searches_admitted": 0, "searches_resolved": 0, "searches_failed": 0,
            "moves_admitted": 0,
            "first_reserve": None, "last_reserve": None, "lowest_reserve": None,
        })
        if reserve is not None:
            if metrics["first_reserve"] is None:
                metrics["first_reserve"] = reserve
            metrics["last_reserve"] = reserve
            low = metrics["lowest_reserve"]
            metrics["lowest_reserve"] = reserve if low is None else min(low, reserve)
        if "action" in row and row.get("result", {}).get("status") == "confirmed":
            action = row["action"]
            if action["type"] == "move":
                metrics["moves_admitted"] += 1
            elif action["type"] == "use_ability" and action.get("id") == "rogue.search":
                metrics["searches_admitted"] += 1
                receipt = row["result"].get("receipt") or {}
                if intention := receipt.get("intention"):
                    self.pending_searches[intention] = str(floor)
        if self.previous_floor is not None and self.previous_floor != floor:
            self.transitions.append({
                "from": self.previous_floor, "to": floor,
                "before_reserve": self.previous_reserve, "after_reserve": reserve,
            })
        self.previous_floor = floor
        self.previous_reserve = reserve


def is_trace_row(row) -> bool:
    """Check the action and receipt shapes consumed by the progress counters."""
    if not isinstance(row, dict):
        return False
    floor = row.get("floor")
    if floor is not None and type(floor) is not int:
        return False
    if any(row.get(key) is not None and not isinstance(row[key], str)
           for key in ("previous_intention_phase", "previous_intention_id")):
        return False
    if "terminal" in row and not isinstance(row["terminal"], str):
        return False
    if "action" not in row:
        return "terminal" in row
    action = row["action"]
    if floor is None or not isinstance(action, dict) or not isinstance(action.get("type"), str):
        return False
    result = row.get("result", {})
    if not isinstance(result, dict):
        return False
    receipt = result.get("receipt")
    return receipt is None or (isinstance(receipt, dict) and
                               (receipt.get("intention") is None or isinstance(receipt["intention"], str)))


def trace_rows(log):
    """Yield an action or terminal report per nonblank line, with None marking a gap."""
    for line in log:
        if not line.strip():
            continue
        try:
            row = json.loads(line.decode("utf-8"))
        except ValueError:
            row = None
        yield row if is_trace_row(row) else None


class MapCoverage:
    """Find the longest observed time spent on one floor with no increase in mapped cells."""

    def __init__(self):
        self.previous_map = None
        self.previous_tick = 0
        self.start_tick = 0
        self.longest = None

    def observe(self, row):
        if row is None or row.get("floor") is None:
            self.previous_map = None
            return
        cells, tick = row.get("known_cells"), row.get("tick")
        if type(cells) is not int or cells < 0 or type(tick) is not int:
            self.previous_map = None
            return
        current_map = row["floor"], cells
        if current_map != self.previous_map or tick < self.previous_tick:
            self.start_tick = tick
        elif tick > self.start_tick:
            elapsed = tick - self.start_tick
            if self.longest is None or elapsed > self.longest["elapsed_ticks"]:
                self.longest = {"floor": row["floor"], "known_cells": cells, "start_tick": self.start_tick,
                                "end_tick": tick, "elapsed_ticks": elapsed}
        self.previous_map = current_map
        self.previous_tick = tick


class DecisionTiming:
    """Charge game time between adjacent observations to the earlier decision."""

    def __init__(self):
        self.actions: Counter[str] = Counter()
        self.ticks: dict[str, Counter[str]] = defaultdict(Counter)
        self.previous_decision: tuple[str, str] | None = None
        self.previous_tick: int | None = None

    def observe(self, row):
        tick = row.get("tick") if row else None
        reason = row.get("reason") if row and "terminal" not in row else None
        if (self.previous_decision and type(tick) is int and self.previous_tick is not None
                and tick >= self.previous_tick):
            previous_reason, action = self.previous_decision
            self.ticks[previous_reason][action] += tick - self.previous_tick
        self.previous_tick = tick if type(tick) is int else None
        self.previous_decision = None
        if isinstance(reason, str) and reason:
            self.actions[reason] += 1
            self.previous_decision = reason, row["action"]["type"]

    def report(self):
        totals = Counter({reason: costs.total() for reason, costs in self.ticks.items()})
        return {"actions_by_reason": dict(self.actions.most_common()),
                "elapsed_ticks_by_reason": dict(totals.most_common()),
                "elapsed_ticks_by_reason_and_action": {reason: dict(costs) for reason, costs in self.ticks.items()}}


def trace_report(path):
    progress = {"actions": 0, "max_depth": 0, "amulet_acquired": False,
                "closest_return_floor": None}
    coverage = MapCoverage()
    timing = DecisionTiming()
    visits = FloorVisits()
    terminal = None
    last_move = None
    previous_origin = None
    unknown_message = None
    with path.open("rb") as log:
        for row in trace_rows(log):
            coverage.observe(row)
            timing.observe(row)
            if row and unknown_message and row.get("terminal") == unknown_message:
                row = {**row, "terminal": "unknown_outcome", "result_message": unknown_message}
            result = row.get("result", {}) if row and "action" in row else {}
            unknown_message = result.get("message") if result.get("status") == "unknown_outcome" else None
            terminal = None
            if row is None:
                # Costs and transitions need consecutive observations. Totals from intact rows survive.
                last_move = previous_origin = None
                visits.previous_floor = None
                visits.previous_reserve = None
                continue
            site = TraceSite.from_trace(row)
            if site is not None:
                detours = progress.setdefault("supply_detours", {"ticks": 0, "reserve_spent": 0, "resolved_steps": 0})
                if site.known_cells is not None:
                    progress.setdefault("reversals_without_new_terrain", 0)
                if last_move and last_move.resolved_at(row, site):
                    if site.retraces_without_discovery(previous_origin, last_move.origin):
                        progress["reversals_without_new_terrain"] += 1
                    previous_origin = last_move.origin
                    if last_move.reason == "seek_supplies":
                        last_move.record_supply_cost(row, detours)
                else:
                    previous_origin = None
                last_move = AdmittedMove.from_trace(row, site)
            else:
                last_move = previous_origin = None
            visits.resolve_search(row)
            progress["amulet_acquired"] |= row.get("amulet_acquired") is True
            if "terminal" in row:
                terminal = row
                # Older summaries have no observed position. Their max_depth is a run total.
                if row.get("cell") is None or row.get("floor") is None:
                    continue
            else:
                progress["actions"] += 1
            visits.record_observation(row)
            floor = row["floor"]
            progress["max_depth"] = max(progress["max_depth"], floor)
            if progress["amulet_acquired"]:
                closest = progress["closest_return_floor"]
                progress["closest_return_floor"] = floor if closest is None else min(closest, floor)
    if coverage.longest is not None:
        progress["longest_unchanged_map"] = coverage.longest
    progress.update(floors=visits.floors, stair_transitions=visits.transitions, **timing.report())
    return terminal, progress


def verify_victory(address, token, actor, objective_identity):
    from tor_client_bot import Session

    with Session.connect(address, token, actor) as game:
        turn = game.observe()
        return turn.victorious and any(item.identity == objective_identity for item in turn.inventory)


def play(seed, server_path, scenario, actor, budget, timeout, output, retrieval_depth,
         objective_identity, policy_path, record_decisions=False):
    directory = output / f"seed-{seed}"
    directory.mkdir()
    token = secrets.token_urlsafe(32)
    server = Process(server_path,
                     ["--listen", "127.0.0.1:0", "--save", directory / "campaign.db",
                      "--scenario", scenario, "--character", str(actor), "--seed", str(seed)],
                     token=token, diagnostics=directory / "server")
    trace = directory / "turns.jsonl"
    report = {}
    try:
        report = play_on_server(server, token, actor, budget, timeout, trace, retrieval_depth,
                                objective_identity, policy_path, record_decisions)
    finally:
        try:
            server.stop(save=False)
        except subprocess.TimeoutExpired:
            report["server_cleanup"] = "timeout"
    return {"seed": seed, **report}


def play_on_server(server, token, actor, budget, timeout, trace, retrieval_depth,
                   objective_identity, policy_path, record_decisions):
    try:
        line = server.until(lambda text: text.startswith("{") and '"address"' in text, include_transcript=False)
        address = json.loads(line)["address"]
    except (AssertionError, ValueError, KeyError) as error:
        return {"terminal": "server_startup_error", "startup_error": str(error), "actions": 0}
    try:
        with trace.open("w", encoding="utf-8") as log, trace.with_name("bot.stderr").open("w", encoding="utf-8") as errors:
            policy_imports = [str(Path(policy_path).resolve().parent)]
            if inherited := os.environ.get("PYTHONPATH"):
                policy_imports.append(inherited)
            result = subprocess.run(
                [sys.executable, str(policy_path), "--connect", address,
                 "--actor", str(actor), "--budget", str(budget), "--retrieval-depth", str(retrieval_depth),
                 "--objective-identity", objective_identity, *(["--record-decisions"] if record_decisions else [])],
                cwd=ROOT, stdout=log, stderr=errors, timeout=timeout,
                env={**os.environ, "PYTHONPATH": os.pathsep.join(policy_imports), "TOR_SERVER_TOKEN": token,
                     # A policy may walk a set of cells. One order for every game lets a seed be replayed.
                     "PYTHONHASHSEED": "0"},
            )
        report, progress = trace_report(trace)
        if report is None or result.returncode != player_exit_code(report["terminal"]):
            return {"terminal": "client_error", "exit_code": result.returncode, **progress}
        deepest = max(progress["max_depth"], reported_max_depth(report))
        report = {**progress, **report, "max_depth": deepest, "amulet_acquired": progress["amulet_acquired"]}
        if report["terminal"] != "victory":
            return report
        try:
            if verify_victory(address, token, actor, objective_identity):
                return {**report, "victory_verified": True, "amulet_acquired": True}
            message = "Fresh player observation did not confirm victory with the retrieval item"
        except RuntimeError as error:
            message = str(error)
        return {**report, "terminal": "client_error", "victory_verified": False, "verification_error": message}
    except subprocess.TimeoutExpired:
        _, progress = trace_report(trace)
        return {"terminal": "wall_timeout", **progress}


def write_summary(output, inputs, rows):
    summary = {"inputs": inputs, **summarize(rows)}
    draft = output / "summary.json.tmp"
    draft.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    draft.replace(output / "summary.json")
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--scenario", type=Path, default=ROOT / "scenarios/rogue")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--policy-dir", type=Path, default=ROOT / "scripts",
                        help="directory of Rogue policy modules to snapshot and run")
    parser.add_argument("--actor", type=int, default=1)
    parser.add_argument("--budget", type=int, default=20_000)
    parser.add_argument("--timeout", type=int, default=900)
    parser.add_argument("--objective-identity", default=DEFAULT_OBJECTIVE_IDENTITY)
    parser.add_argument("seeds", type=int, nargs="+")
    parser.add_argument("--record-decisions", action="store_true",
                        help="save replayable player observations in each seed trace")
    args = parser.parse_args()
    if len(args.seeds) != len(set(args.seeds)) or min(args.seeds) < 0:
        parser.error("Seeds must be unique nonnegative integers")
    if args.budget < 1 or args.timeout < 1:
        parser.error("Budget and timeout must be positive")

    policy_source = args.policy_dir.resolve()
    missing = [name for name in POLICY_FILES if not (policy_source / name).is_file()]
    if missing:
        parser.error(f"Missing policy files in {policy_source}: {', '.join(missing)}")

    output = args.output.resolve()
    output.mkdir(parents=True)
    server, scenario = args.server.resolve(), args.scenario.resolve()
    policy_path, policy_hashes = snapshot_policy(policy_source, output)
    inputs = campaign_inputs(server, scenario, args.actor, policy_path)
    inputs["policy_sources_sha256"] = policy_hashes
    bindings = find_spec("tor_client_bot")
    inputs["bot_bindings_sha256"] = (
        snapshot_bindings(Path(bindings.origin).parent, policy_path.parent)
        if bindings and bindings.origin else None
    )
    with (scenario / "scenario.toml").open("rb") as manifest:
        objective = tomllib.load(manifest).get("unique_retrieval", {})
    retrieval_depth = objective.get("minimum_depth", DEFAULT_RETRIEVAL_DEPTH)
    inputs.update(retrieval_depth=retrieval_depth, objective_identity=args.objective_identity,
                  seeds=args.seeds, action_budget=args.budget, timeout_seconds=args.timeout,
                  record_decisions=args.record_decisions)
    rows = []
    write_summary(output, inputs, rows)
    for seed in args.seeds:
        rows.append(play(seed, server, scenario, args.actor, args.budget, args.timeout, output,
                         retrieval_depth, args.objective_identity, policy_path, args.record_decisions))
        summary = write_summary(output, inputs, rows)
    print(json.dumps(summary))
    return int(any(row.get("server_cleanup") or row["terminal"] in
                   {"client_error", "server_startup_error", "unknown_outcome", "wall_timeout", "readiness_timeout"}
                   for row in rows))


if __name__ == "__main__":
    raise SystemExit(main())
