"""Run the Rogue player session and report decisions and outcomes."""

from __future__ import annotations

from collections import Counter
from collections.abc import Callable, Iterator
from dataclasses import asdict, dataclass
from time import sleep

from rogue_equipment_history import EquipmentHistory
from rogue_player import Adventurer
from tor_client_bot import Action, ActivityPhase, Decision, Direction, Move, Outcome, Result, Session, TrainingRefused, Turn, Wait, describe_action


# An invisible body can make the server refuse a step that looks open. Stop if other steps are refused too.
# After this many refused steps in a row, wait instead. Every direction can be refused right after an impact.
REFUSALS_BEFORE_WAITING = 2


@dataclass(slots=True)
class SaveBackoff:
    """Bound a burst of definitive pre-admission refusals, not lost replies."""

    delays: tuple[float, ...] = (0.25, 0.5, 1.0, 2.0, 4.0)
    refusals: int = 0

    def delay_after(self, result: Result) -> float | None:
        if result.status is Outcome.CONFIRMED:
            self.refusals = 0
        if (result.status is not Outcome.REJECTED or result.code != "save_behind"
                or result.intention is not None or result.activity is not None
                or self.refusals >= len(self.delays)):
            return None
        delay = self.delays[self.refusals]
        self.refusals += 1
        return delay


def is_refused_step(action: Action | None, result: Result) -> bool:
    """True when the server definitely turned down one step before admitting it."""
    return (isinstance(action, Move) and result.status is Outcome.REJECTED and result.code == "invalid_action"
            and result.intention is None)


def failed_in_place(turn: Turn, previous: Result | None, submitted_at: int) -> bool:
    """True when the server admitted a step and then failed it without letting any time pass."""
    return (previous is not None and turn.tick == submitted_at
            and turn.outcome_of(previous) is ActivityPhase.FAILED)


def trace_result(result: Result) -> dict:
    receipt = {"intention": result.intention}
    if result.activity:
        receipt.update(type="admitted", **asdict(result.activity))
    record = {"status": result.status.value, "receipt": receipt,
              "code": result.code, "message": result.reason}
    if result.request_id:
        record["request_id"] = result.request_id
    return record


def terminal_combat_events(turn: Turn, updates: list[dict]) -> list[dict]:
    """Keep earlier journal batches when the final picture repeats only their tail."""
    snapshot = turn.recent_combat.records()
    if not snapshot or updates[-len(snapshot):] == snapshot:
        return updates
    return snapshot


def terminal_outcome(turn: Turn, events: list[dict]) -> tuple[str, dict]:
    """Classify the terminal picture and retain the evidence used by cohort reports."""
    detail = {
        "last_combat_events": terminal_combat_events(turn, events),
        "events_since_previous_action": events,
        "self_target": turn.self_target,
    }
    if turn.victorious:
        return "victory", detail
    if turn.dead:
        threshold = turn.starvation_threshold
        if threshold is not None:
            detail["last_nutrition"] = {"kind": "required", "reserve": turn.food_reserve, "starve_at": threshold}
        return "death", detail
    return "terminal", detail


def trace_health(turn: Turn) -> dict:
    """Keep observed hit points and the recovery clock together, including the final observation."""
    health, clock = turn.health, turn.recovery
    return {
        "health": asdict(health) if health else None,
        "health_recovery": asdict(clock) if clock else None,
    }


def trace_position(turn: Turn, player: Adventurer) -> dict:
    memory = player.maps.get(player.depth)
    return {
        "floor": player.depth,
        "cell": turn.cell.key if turn.cell else None,
        "known_cells": len(memory.cells) if memory is not None else None,
        "nutrition_reserve": turn.food_reserve,
    }


def trace_navigation(turn: Turn, player: Adventurer) -> dict:
    """Describe the floor where the player exhausted its disclosed routes."""
    memory = player.maps[player.depth]
    history = player.search_history
    sites = history.overlooked_boundary_sites(memory, turn.cell.key) if turn.cell else set()
    reachable = memory.reachable(turn.cell.key) if turn.cell else ()
    walls = {wall.key for site, _ in reachable for wall in memory.adjacent(site.key) if wall.wall}
    return {
        "floor": player.depth,
        "visited_cells": len(memory.visited),
        "known_up_stairs": len(memory.stairs(Direction.UP)),
        "known_down_stairs": len(memory.stairs(Direction.DOWN)),
        "visible_hostiles": [{"name": foe.name, "distance": turn.distance_to(foe)} for foe in turn.hostiles],
        "overlooked_boundary_sites": len(sites),
        "reachable_boundary_walls": len(walls),
        "boundary_walls_by_direct_searches": dict(Counter(str(history.direct_wall_searches[key]) for key in walls)),
        "unsearched_boundary_walls": sum(history.wall_searches[key] == 0 for key in walls),
        "searches_admitted": sum(player.search_history.admissions[key] for key in memory.cells),
    }


def trace_previous_intention(turn: Turn, previous: Result | None) -> dict:
    activity = turn.activity_for(previous) if previous else None
    detail = {"previous_intention_id": previous.intention if previous else None,
              "previous_intention_phase": activity.phase if activity else None}
    if activity and activity.failure:
        detail["previous_intention_failure"] = activity.failure
        if activity.failed_action:
            detail["previous_failed_action"] = activity.failed_action
    return detail


def trace_first_sightings(turn: Turn, floor: int, seen: set[tuple[int, str]]) -> dict:
    """Record a hostile's first disclosed range on each floor, alongside the archer's supplies."""
    sightings = []
    for foe in turn.hostiles:
        key = (floor, foe.target)
        if key not in seen:
            seen.add(key)
            sightings.append({"target": foe.target, "name": foe.name, "distance": turn.distance_to(foe)})
    if not sightings:
        return {}
    return {
        "floor": floor,
        "first_hostile_sightings": sightings,
        "sighting_cell_lit": turn.cell.lit if turn.cell else None,
        "sighting_equipment": {
            "bow_carried": any(item.identity == "item.weapon.shortbow" for item in turn.inventory),
            "arrows": sum(item.quantity for item in turn.inventory if item.identity == "item.weapon.arrow"),
        },
    }


def trace_threats(turn: Turn) -> dict:
    """List visible hostiles so an encounter can be followed without a full recording."""
    if not turn.hostiles:
        return {}
    return {"hostiles": [
        {"target": foe.target, "name": foe.name, "distance": turn.distance_to(foe), "contact": turn.in_contact(foe)}
        for foe in turn.hostiles
    ]}


def trace_decision(decision: Decision, player: Adventurer, *, record_decisions: bool) -> dict:
    """Describe what was visible when the player chose the current action."""
    turn = decision.turn
    return {
        **({"recording": turn.recording()} if record_decisions else {}),
        **trace_position(turn, player),
        "tick": turn.tick,
        "reachable_pickups": [
            {"item": ground.item.target, "category": ground.item.category,
             "identity": ground.item.identity, "quantity": ground.item.quantity,
             "cell": ground.cell.key if ground.cell else None}
            for ground in turn.ground_items if ground.reachable
        ],
        **({"stalled": True} if decision.stalled else {}),
        **trace_previous_intention(turn, decision.previous),
        **trace_health(turn),
        **trace_threats(turn),
        "events_since_previous_action": decision.combat.records(),
    }


def play(game: Session, player: Adventurer, budget: int, emit: Callable[[dict], None],
         *, record_decisions: bool = False,
         before_submit: Callable[[Turn, Adventurer, Action, str], tuple[Action, str]] | None = None,
         decisions: Iterator[Decision] | None = None) -> dict:
    """Observe the outcome after the last budgeted submission, including victory."""
    count = 0
    deepest = player.depth
    acquired = False
    detail: dict[str, object] = {}
    equipment = EquipmentHistory()
    save_backoff = SaveBackoff()
    refused_steps = 0
    refused_action: Action | None = None
    admitted_step: tuple[int, Move] | None = None
    seen_hostiles: set[tuple[int, str]] = set()
    if decisions is None:
        decisions = game.decisions(include_stalls=True)
    for decision in decisions:
        turn, combat = decision.turn, decision.combat
        equipment.observe(turn)
        if player.training_checked_at is None:
            player.training_checked_at = turn.hit_dice
        previous = decision.previous
        acquired |= player.carrying_objective(turn)
        if turn.terminal:
            player.observe_stair(turn)
            deepest = max(deepest, player.depth)
            reason, detail = terminal_outcome(turn, combat.records())
            detail["floor"] = player.depth
            break
        player.observe(turn, combat)
        deepest = max(deepest, player.depth)
        if admitted_step is not None:
            submitted_at, step = admitted_step
            admitted_step = None
            if failed_in_place(turn, previous, submitted_at):
                # The view has not changed, so the policy would choose this step again.
                player.step_refused(turn, step)
                refused_steps, refused_action = refused_steps + 1, step
            else:
                refused_steps, refused_action = 0, None
        if count >= budget:
            reason = "action_budget"
            break
        purchase = None
        action = None
        if player.ready_to_train(turn, stalled=decision.stalled):
            try:
                purchase = player.train(turn, game.training)
            except TrainingRefused as error:
                purchase = {"type": f"training_{error.operation}"}, error.result
        if purchase:
            command, result = purchase
            reason = "earned_training"
        else:
            action, reason = player.stalled(turn, previous) if decision.stalled else player.choose(turn)
            if action is None:
                if decision.stalled:
                    detail["conditions"] = [asdict(condition) for condition in turn.conditions]
                elif reason == "no_disclosed_route":
                    detail["navigation"] = trace_navigation(turn, player)
                break
            if action == refused_action or refused_steps >= REFUSALS_BEFORE_WAITING:
                # A refused step takes no time, so let the unseen obstacle move on, or a brief impact pass.
                action, reason = Wait(), "wait_after_refusal"
            if before_submit is not None:
                action, reason = before_submit(turn, player, action, reason)
            result = turn.submit(action)
            command = describe_action(action)
        count += 1
        emit({
            **trace_decision(decision, player, record_decisions=record_decisions),
            **trace_first_sightings(turn, player.depth, seen_hostiles),
            "reason": reason,
            "action": command,
            "result": trace_result(result),
            "amulet_acquired": acquired,
        })
        delay = save_backoff.delay_after(result) if action is not None or result.status is Outcome.CONFIRMED else None
        if delay is not None and count < budget:
            # Do not replay the rejected command or mark it admitted. The iterator
            # observes the server again and the policy chooses from that fresh view.
            sleep(delay)
            continue
        if count < budget and is_refused_step(action, result):
            player.step_refused(turn, action)
            refused_steps += 1
            refused_action = action
            continue
        if result.status is Outcome.CONFIRMED:
            if action is not None:
                if isinstance(action, Move):
                    admitted_step = turn.tick, action
                else:
                    refused_steps, refused_action = 0, None
                player.admitted(turn, action, result, reason=reason)
                equipment.admitted(action)
        elif not result.stale:
            previous = result
            if result.status is Outcome.UNKNOWN:
                reason = result.status.value
                detail["result_message"] = result.reason
            else:
                reason = result.reason or result.status.value
            break
    else:
        raise RuntimeError("The decision stream ended before a terminal picture")
    if not turn.terminal:
        detail.update(trace_position(turn, player))
    ascent_by_floor = player.travel_times.ascent.copy()
    detail.update(
        **trace_health(turn),
        **equipment.report(),
        **trace_first_sightings(turn, player.depth, seen_hostiles),
        estimated_ascent_ticks_by_floor=ascent_by_floor,
        estimated_ascent_ticks=sum(ascent_by_floor.values()),
    )
    if record_decisions:
        detail["recording"] = turn.recording()
    if previous:
        detail.update(trace_previous_intention(turn, previous))
    return {
        "terminal": reason,
        "actions": count,
        "max_depth": deepest,
        "amulet_acquired": acquired,
        "tick": turn.tick,
        **detail,
    }

