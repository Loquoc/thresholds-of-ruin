"""Compare alternative first actions in private copies of one live Rogue campaign."""

import argparse
from collections import Counter
from contextlib import closing, contextmanager
from copy import deepcopy
from dataclasses import dataclass
from functools import partial
from hashlib import file_digest, sha256
import json
from pathlib import Path
import secrets
import shutil
import sqlite3
import sys
from tempfile import TemporaryDirectory

from process_harness import Process, ROOT, save_at
from rogue_combat import choose_melee_attack, recovery_deficit
from rogue_fall_study import FallExplorer
from rogue_food import carried_meal_count
from rogue_gear import identification_categories
from rogue_o_matic import DEFAULT_OBJECTIVE_IDENTITY, DEFAULT_RETRIEVAL_DEPTH
from rogue_o_matic_cohort import POLICY_FILES
from rogue_player import Adventurer
from rogue_runner import play
from rogue_wraith_study import WraithExplorer
from tor_client_bot import Direction, ItemUse, Move, Outcome, Session, UseItem, Wait, describe_action


@dataclass
class VampirePursuit:
    """An experiment in turning to fight after two retreats fail to break contact."""

    target: str | None = None
    retreats: int = 0
    engaged: bool = False

    def attack(self, turn, reason):
        if not turn.can_act:
            return None
        foe = turn.hostiles[0] if len(turn.hostiles) == 1 else None
        if (reason not in ("retreat", "break_contact") or foe is None
                or foe.name != "vampire" or turn.distance_to(foe) != 1):
            self.target, self.retreats, self.engaged = None, 0, False
            return None
        if self.target != foe.target:
            self.target, self.retreats, self.engaged = foe.target, 0, False
        self.retreats += 1
        health = turn.health
        if health is None:
            return None
        if self.retreats >= 3 and health.current == health.maximum:
            self.engaged = True
        if self.engaged and 10 * health.current >= 9 * health.maximum:
            return choose_melee_attack(turn, (foe,), make_space=False)
        return None


def identify_instead_of_rest(turn, action, reason, *, wait_inventory=None):
    """Only use a disclosed potion-identifying scroll during a stationary recovery wait."""
    if reason != "recover" or not isinstance(action, Wait) or turn.hostiles:
        return None
    items = turn.inventory
    unknown_potion = any(item.category == "potion" and item.identity is None for item in items)
    scroll = next((item for item in items if set(identification_categories(item)) == {"potion"}), None)
    if wait_inventory is not None:
        if unknown_potion:
            status = "eligible" if scroll is not None else "missing_scroll"
        else:
            status = "missing_potion" if scroll is not None else "missing_both"
        wait_inventory[status] += 1
    if unknown_potion and scroll is not None:
        return UseItem(scroll, ItemUse.READ), "identify_before_rest"
    return None


def potion_choices(turn, player, action, reason, *, wait_inventory=None):
    if identify_instead_of_rest(turn, action, reason, wait_inventory=wait_inventory) is None:
        return None
    return {"rest": lambda t: (Wait(), "recover"),
            "identify": lambda t: identify_instead_of_rest(t, Wait(), "recover")}


def food_stair_choices(turn, player, action, reason):
    """Compare the chosen horizontal scout step with a safe, available descent."""
    if reason != "scout_for_food" or not isinstance(action, Move) or turn.hostiles:
        return None
    if not turn.cell or not turn.cell.stairs_down or not player.can_use_stairs(turn):
        return None
    if turn.cell.key not in player.safe_stairs(turn, Direction.DOWN):
        return None
    return {"scout": lambda t: (action, reason), "descend": lambda t: (Move(Direction.DOWN), "descend")}


def search_move_choices(turn, player, action, reason):
    """Compare approaching the chosen search site with searching the present square once."""
    if reason != "search" or not isinstance(action, Move) or turn.hostiles or player.ready_search(turn) is None:
        return None
    return {"approach": lambda t: (action, reason), "search_here": lambda t: (player.ready_search(t), reason)}


def corridor_end_choices(turn, player, action, reason):
    """Compare backtracking with stepping into an adjacent dead end that still merits searching."""
    if reason != "explore" or not isinstance(action, Move) or turn.hostiles or not turn.cell:
        return None
    destination = turn.cell_at(action.direction.offset)
    if not destination or destination.key != player.last_exploration_origin or player.ready_search(turn) is None:
        return None
    memory = player.maps[player.depth]
    ends = {cell.key for cell in memory.adjacent(turn.cell.key)
            if cell.key not in memory.visited and player.search_history.remaining_dead_end_searches(cell, memory)}
    step = memory.toward_avoiding_traps(turn, ends, avoid=player.danger_until.keys(), max_steps=1)
    if step is None:
        return None
    return {"reverse": lambda t: (action, reason), "visit_end": lambda t: (step, reason)}


# The original "pairs" mode predates named comparisons.
PAIR_MODES = {"pairs": "potion", "food-pairs": "food", "search-pairs": "search", "corridor-pairs": "corridor"}
COMPARISONS = {"potion": ("eligible_waits", potion_choices),
               "food": ("eligible_scout_steps", food_stair_choices),
               "search": ("eligible_search_moves", search_move_choices),
               "corridor": ("eligible_corridor_ends", corridor_end_choices),
               "wraith": ("explore_away_from_wraith", None)}


@contextmanager
def campaign(server, scenario, seed, database):
    database = database.resolve()
    token = secrets.token_urlsafe(32)
    process = Process(server, ["--listen", "127.0.0.1:0", "--save", database, "--scenario", scenario,
                               "--character", "1", "--seed", str(seed)], token=token,
                      diagnostics=database.parent / f"server-{secrets.token_hex(16)}")
    try:
        # Restoring a late-game save can spend tens of seconds replaying before the listener starts.
        line = process.until(lambda text: text.startswith("{") and '"address"' in text,
                             seconds=120, include_transcript=False)
        address = json.loads(line)["address"]
        with Session.connect(address, token, 1) as game:
            yield game, address, token
            # The session also saves on close. Drain queued writes before it disconnects.
            save_at(address, token, 1)
    finally:
        process.stop(save=False)


def observation(turn):
    # Chart handles include the server revision. Compare the disclosed pages behind them.
    for kind in turn.available_charts:
        if turn.chart(kind) is None:
            raise RuntimeError(f"Advertised chart {kind.value} could not be read")
    picture = json.loads(turn.recording())
    view = picture["state"]["observation"]
    for summary in view.get("charts", []):
        if summary["chart"] is not None:
            summary["chart"] = picture["queried_charts"][summary["kind"]]
    return view


def file_hash(path):
    with path.open("rb") as data:
        return file_digest(data, "sha256").hexdigest()


def study_policy_hashes(mode):
    modules = [sys.modules[Path(name).stem] for name in POLICY_FILES]
    if mode in ("pursued-vampire", "remember-falls"):
        modules.append(sys.modules[__name__])
    if mode == "remember-falls":
        modules.append(sys.modules[FallExplorer.__module__])
    if mode == "wraith-memory":
        modules.append(sys.modules[WraithExplorer.__module__])
    sources = [Path(module.__file__) for module in modules]
    return {source.name: file_hash(source) for source in sources}


def save_world(source, destination, address, token):
    save_at(address, token, 1)
    with closing(sqlite3.connect(source.resolve().as_uri() + "?mode=ro", uri=True)) as original:
        with closing(sqlite3.connect(destination)) as copy:
            original.backup(copy)


class ScoutProgress:
    """Food actually added to inventory before the first departure from the starting floor."""

    def __init__(self, turn, floor):
        self.floor = floor
        self.start_tick = turn.tick
        self.start_reserve = turn.food_reserve
        self.portions = carried_meal_count(turn)
        self.gained = 0
        self.departure = None

    def observe(self, turn, floor):
        if self.departure is not None:
            return
        if floor != self.floor:
            self.departure = {"floor": floor, "after_ticks": turn.tick - self.start_tick,
                              "nutrition_reserve": turn.food_reserve}
            return
        portions = carried_meal_count(turn)
        self.gained += max(0, portions - self.portions)
        self.portions = portions

    def report(self):
        return {"starting_reserve": self.start_reserve, "portions_gained_before_departure": self.gained,
                "first_departure": self.departure}


class SavedPosition:
    """Durable world snapshot plus the observed player's in-memory policy state."""

    def __init__(self, database, turn, player):
        self.database = database
        self.player = deepcopy(player)
        self.observation = observation(turn)

    @classmethod
    def capture(cls, directory, source, address, token, turn, player):
        database = directory / "position.db"
        position = cls(database, turn, player)
        save_world(source, database, address, token)
        return position

    def run(self, directory, server, scenario, seed, first_action, horizon):
        """Apply the alternative once, then resume the normal policy and combat journal."""
        directory.mkdir()
        database = directory / "campaign.db"
        shutil.copyfile(self.database, database)
        player = deepcopy(self.player)
        with campaign(server, scenario, seed, database) as (game, _, _):
            decisions = game.decisions(include_stalls=True)
            turn = next(decisions).turn
            restored = observation(turn)
            if restored != self.observation:
                changed = [key for key in restored.keys() | self.observation.keys()
                           if self.observation.get(key) != restored.get(key)]
                raise RuntimeError(f"Restored player observation differs in {changed}")
            action, reason = first_action(turn)
            receipt = turn.submit(action)
            if receipt.status is not Outcome.CONFIRMED:
                raise RuntimeError(f"Branch action {reason} refused: {receipt}")
            player.admitted(turn, action, receipt, reason=reason)
            counts = Counter([reason])
            unknown = {item.target for item in turn.inventory if item.category == "potion" and item.identity is None}
            identified = {}
            starting_health = turn.health
            target_health = starting_health.current + recovery_deficit(starting_health) if starting_health else None
            recovered_at = 0 if starting_health and starting_health.current == target_health else None

            scouting = ScoutProgress(turn, player.depth) if reason in {"scout_for_food", "descend"} else None
            occupied = {turn.cell.key} if turn.cell else set()
            current = turn

            def following_decisions():
                nonlocal recovered_at, current
                for decision in decisions:
                    after = current = decision.turn
                    if after.cell:
                        occupied.add(after.cell.key)
                    for item in after.inventory:
                        if item.target in unknown and item.identity is not None:
                            identified.setdefault(item.identity, after.tick - turn.tick)
                    if recovered_at is None and target_health is not None and after.health:
                        if after.health.current >= target_health:
                            recovered_at = after.tick - turn.tick
                    yield decision

            def count(row):
                counts[row["reason"]] += 1
                if scouting is not None:
                    scouting.observe(current, player.depth)

            report = play(game, player, horizon - 1, count, decisions=following_decisions())
            outcome = {key: report.get(key) for key in ("terminal", "tick", "floor", "max_depth", "health", "nutrition_reserve")}
            start_map = self.player.maps.get(self.player.depth)
            end_map = player.maps.get(self.player.depth)
            if start_map is not None and end_map is not None:
                outcome["new_cells_on_starting_floor"] = len(end_map.cells.keys() - start_map.cells.keys())
            if scouting is not None:
                scouting.observe(current, player.depth)
                outcome["food_scout"] = scouting.report()
            return {**outcome, "first_action": describe_action(action), "reasons": dict(counts),
                    "distinct_occupied_cells": len(occupied),
                    "identified_after_ticks": identified, "recovered_after_ticks": recovered_at,
                    "elapsed_ticks": report["tick"] - turn.tick, "actions": report["actions"] + 1}


def paired_outcomes(position, directory, server, scenario, seed, horizon, choices):
    fingerprint = sha256(json.dumps(position.observation, sort_keys=True).encode()).hexdigest()
    result = {"observation_sha256": fingerprint, "floor": position.player.depth,
              "tick": int(position.observation["tick"])}
    for name, choose in choices.items():
        result[name] = position.run(directory / name, server, scenario, seed, choose, horizon)
    return result


class Revisited(Exception):
    """End a prefix replay after its captured decision has been compared."""


def study(server, scenario, seed, directory, mode, budget, horizon, positions=None, opening=None, *, at_tick=None):
    directory.mkdir()
    results = []
    decisions = Counter()
    with TemporaryDirectory(dir=directory) as scratch:
        scratch = Path(scratch)
        database = scratch / "campaign.db"
        if opening is not None:
            shutil.copyfile(opening, database)
        reference = None
        if mode == "revisit":
            source = positions / f"seed-{seed}"
            reference = json.loads((source / "capture.json").read_text(encoding="utf-8"))
            for filename in ("opening.db", "position.db"):
                if file_hash(source / filename) != reference["databases"][filename]:
                    raise RuntimeError("Saved campaign database differs from the capture")
            shutil.copyfile(source / "opening.db", database)
        policy_hashes = study_policy_hashes(mode)
        comparison = reference.get("comparison", "potion") if reference else PAIR_MODES.get(mode, "potion")
        pursuit = VampirePursuit() if mode in ("pursued-vampire", "remember-falls") else None
        if mode == "corridor-ends" or pursuit is not None:
            comparison = "corridor"
        wait_inventory = Counter()
        if mode == "wraith-memory":
            comparison = "wraith"
        eligibility, available_choices = COMPARISONS[comparison]
        if comparison == "potion":
            available_choices = partial(available_choices, wait_inventory=wait_inventory)
        capture_pair = mode in PAIR_MODES or mode == "revisit"
        if reference is not None:
            at_tick = reference["decision"]["tick"]
        prefix = sha256()
        with campaign(server, scenario, seed, database) as (game, address, token):
            if mode in PAIR_MODES:
                save_world(database, scratch / "opening.db", address, token)

            def compare(turn, player, action, reason):
                if pursuit is not None and (attack := pursuit.attack(turn, reason)):
                    decisions["attack_pursuing_vampire"] += 1
                    return attack, "melee"
                choices = available_choices(turn, player, action, reason)
                if choices is None:
                    return action, reason
                decisions[eligibility] += 1
                if mode == "identify":
                    return choices["identify"](turn)
                if mode == "corridor-ends" or pursuit is not None:
                    return choices["visit_end"](turn)
                if capture_pair and not results and (at_tick is None or at_tick == turn.tick):
                    capture = {"tick": turn.tick, "prefix_sha256": prefix.hexdigest(), "seed": seed,
                               "policy_sha256": policy_hashes}
                    if reference is not None and capture != reference["decision"]:
                        raise RuntimeError("Campaign prefix differs from the captured decision")
                    if reference is None:
                        position = SavedPosition.capture(directory, database, address, token, turn, player)
                        shutil.copyfile(scratch / "opening.db", directory / "opening.db")
                        hashes = {name: file_hash(directory / name) for name in ("opening.db", "position.db")}
                        manifest = {"decision": capture, "databases": hashes,
                                    "comparison": comparison}
                        (directory / "capture.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
                    else:
                        position = SavedPosition(source / "position.db", turn, player)
                    pair = paired_outcomes(position, scratch, server, scenario, seed, horizon, choices)
                    (directory / "pair.json").write_text(json.dumps(pair, indent=2), encoding="utf-8")
                    results.append(pair)
                    if reference is not None:
                        raise Revisited
                return action, reason

            def compare_fall_routes(turn, player, action, reason):
                action, reason = compare(turn, player, action, reason)
                if step := player.detour_from_fall(turn, action, reason):
                    return step, "detour_from_fall"
                return action, reason

            policy = {"wraith-memory": WraithExplorer, "remember-falls": FallExplorer}.get(mode, Adventurer)
            before_submit = compare if available_choices is not None else None
            if policy is FallExplorer:
                before_submit = compare_fall_routes
            player = policy(DEFAULT_RETRIEVAL_DEPTH, DEFAULT_OBJECTIVE_IDENTITY,
                            defer_potion_sampling=mode == "defer-sampling")

            submissions = 0

            def record(row):
                nonlocal submissions
                submissions += 1
                if submissions % 500 == 0:
                    # Drain background writes before a late-game backlog can stall the next observation.
                    save_at(address, token, 1)
                decisions[row["reason"]] += 1
                if capture_pair and not results:
                    prefix.update(json.dumps([row["tick"], row["action"], row["reason"],
                                              row["result"]["status"]], sort_keys=True).encode())
            try:
                report = play(game, player, budget, record, before_submit=before_submit)
            except Revisited:
                report = {"terminal": "revisited", "max_depth": player.depth}
            if reference is not None and not results:
                raise RuntimeError("Campaign ended before the captured decision")
    summary = {"seed": seed, "mode": mode, "comparison": comparison, "budget": budget, "horizon": horizon,
               "pairs": results, "counts": dict(decisions), "campaign": report, "policy_sha256": policy_hashes}
    if isinstance(player, FallExplorer):
        summary["remembered_fall_sites"] = len(player.fall_sites)
    if isinstance(player, WraithExplorer):
        summary["wraiths_by_floor"] = {floor: len(seen) for floor, seen in player.sightings.items()}
    if comparison == "potion":
        summary["recovery_wait_inventory"] = dict(wait_inventory)
    if at_tick is not None:
        summary["requested_tick"] = at_tick
    (directory / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=[*PAIR_MODES, "rest", "identify", "defer-sampling",
                                         "wraith-memory", "corridor-ends", "pursued-vampire", "remember-falls", "revisit"])
    parser.add_argument("seeds", nargs="+", type=int)
    parser.add_argument("--server", required=True, type=Path)
    parser.add_argument("--scenario", type=Path, default=ROOT / "scenarios/rogue")
    parser.add_argument("--opening", type=Path, help="start a fresh policy at a closed scenario save")
    parser.add_argument("--positions", type=Path, help="previous pairs output for revisit mode")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--budget", type=int, default=1_000_000)
    parser.add_argument("--horizon", type=int, default=200)
    parser.add_argument("--at-tick", type=int, help="capture only an eligible decision at this exact game tick")
    args = parser.parse_args()
    if args.at_tick is not None and (args.at_tick < 0 or args.mode not in PAIR_MODES):
        parser.error("--at-tick requires a nonnegative tick and a pairs mode")
    if min(args.budget, args.horizon) < 1 or min(args.seeds) < 0 or len(set(args.seeds)) != len(args.seeds):
        parser.error("Use positive action limits and distinct nonnegative seeds")
    if (args.mode == "revisit") != (args.positions is not None):
        parser.error("revisit requires --positions, which applies only to that mode")
    if args.opening is not None and (len(args.seeds) != 1 or args.mode == "revisit"):
        parser.error("--opening requires one seed and a fresh study")
    args.output.mkdir()
    for seed in args.seeds:
        result = study(args.server.resolve(), args.scenario.resolve(), seed, args.output / f"seed-{seed}",
                       args.mode, args.budget, args.horizon, args.positions, args.opening, at_tick=args.at_tick)
        count_key = {"pursued-vampire": "attack_pursuing_vampire", "remember-falls": "detour_from_fall"}.get(
            args.mode, COMPARISONS[result["comparison"]][0])
        print(seed, result["campaign"]["terminal"], result["campaign"]["max_depth"],
              result["counts"].get(count_key, 0), flush=True)
        if args.at_tick is not None and not result["pairs"]:
            print(f"No eligible decision at tick {args.at_tick}", flush=True)


if __name__ == "__main__":
    main()
