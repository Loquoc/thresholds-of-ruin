"""Disclosed reach bounds for the production Rogue acceptance drivers."""
import copy
import json
from types import SimpleNamespace
import unittest

from rogue_test_support import (
    assert_room_gold_receipt, cardinal_melee_candidate, disclosed_body_cells, disclosed_melee_candidate,
    disclosed_sight_candidate, ground_sight_candidate, disclosed_frames, resolved_events,
    ordered_combat_events, decision_boundary, fixed_walkthrough_start,
)


def actor(x, y, z=0):
    return {"position": {"x": x, "y": y, "z": z}}


class DisclosedAbilityReceipts(unittest.TestCase):
    @staticmethod
    def frame(sequence, events, *, kind="outcome"):
        return {"state": {"revision": "4", "snapshot": "unchanged-picture", "observation": {
                    "combat": {"events": [{"type": "not-an-ordered-receipt"}]}}},
                "message": {"type": "update", "update": {
                    "context": {"stream": "stream", "epoch": "0"}, "branch": "branch",
                    "cursor": {"sequence": str(sequence), "tick": "10"},
                    "body": {"type": kind, "facts": {"self_target": "caster", "facts": [
                        {"kind": "combat", "event": event} for event in events]}}}}}

    def test_transient_receipts_exclude_stale_and_unrelated_events(self):
        event = {"type": "ability", "ability": {"id": "rust"}, "caster": "caster",
                 "target": "target", "strike": 0, "outcome": "applied"}
        before = {"branch": "branch", "cursor": {"sequence": "4"},
                  "input_context": {"stream": {"stream": "stream", "epoch": "0"}},
                  "state": {"revision": "4", "observation": {"self_target": "caster"}}}
        others = []
        for key, value in (("target", "other"), ("caster", "other"), ("strike", 1),
                           ("ability", {"id": "other"})):
            other = copy.deepcopy(event)
            other[key] = value
            others.append(other)
        current = self.frame(5, others + [event])
        player = SimpleNamespace(transcript=["ignored prefix", json.dumps(self.frame(4, [event])),
                                             "log", "{}", json.dumps(current),
                                             json.dumps(self.frame(6, []))])
        frames = list(disclosed_frames(player, 1))
        self.assertEqual(len(frames), 3)
        self.assertEqual(list(resolved_events(frames, before, "rust", "target")), [event])

    def test_lean_outcome_frames_keep_their_receipts_with_the_held_picture(self):
        event = {"type": "died", "actor": "foe"}
        printed = self.frame(5, [])
        lean = self.frame(6, [event])
        held = lean.pop("state")
        lean["state_unchanged"] = True
        player = SimpleNamespace(transcript=[json.dumps(printed), json.dumps(lean)])
        frames = list(disclosed_frames(player, 1))
        self.assertEqual(len(frames), 1, "the outcome after the start is kept")
        self.assertEqual(frames[0]["state"], held)
        self.assertEqual(list(ordered_combat_events(frames)), [event])

    def test_event_provenance_deduplicates_frames_not_equal_hits_or_same_tick(self):
        event = {"type": "died", "actor": "foe"}
        first = self.frame(1, [event, event])
        second = self.frame(2, [event])
        frames = [self.frame(0, [event], kind="observation"), first, first, second,
                  {"message": {"type": "ack"}, "state": first["state"]}]
        self.assertEqual(list(ordered_combat_events(frames)), [event, event, event])

    def test_conflicting_payloads_at_one_stream_cursor_are_not_hidden(self):
        first = self.frame(1, [{"type": "died", "actor": "foe"}])
        conflicting = self.frame(1, [{"type": "died", "actor": "another"}])
        with self.assertRaisesRegex(AssertionError, "Conflicting"):
            list(ordered_combat_events([first, conflicting]))

    def test_receipts_cannot_reuse_actor_handles_from_another_attachment(self):
        baseline = {"state": {"observation": {"self_target": "caster"}}, "branch": "branch", "input_context": {"stream": {"stream": "other", "epoch": "0"}},
                    "cursor": {"sequence": "0"}}
        with self.assertRaisesRegex(AssertionError, "attachment"):
            list(ordered_combat_events([self.frame(1, [])], after=baseline))

    def test_snapshot_reset_keeps_ordered_receipts_but_rewind_and_old_epochs_do_not(self):
        event = {"type": "died", "actor": "foe"}
        baseline = {"state": {"observation": {"self_target": "caster"}}, "branch": "branch", "input_context": {
            "stream": {"stream": "stream", "epoch": "2"}}, "cursor": {"sequence": "4"}}
        frame = self.frame(5, [event])
        frame["message"]["update"]["context"]["epoch"] = "3"
        self.assertEqual(list(ordered_combat_events([frame], after=baseline)), [event])
        for field, value in (("epoch", "1"), ("branch", "rewound")):
            bad = copy.deepcopy(frame)
            update = bad["message"]["update"]
            (update["context"] if field == "epoch" else update)[field] = value
            with self.assertRaisesRegex(AssertionError, "attachment or branch"):
                list(ordered_combat_events([bad], after=baseline))

    def test_snapshot_issuance_is_not_a_causal_change_but_all_disclosed_state_is(self):
        initial = {"state": {"snapshot": "first", "revision": "1",
                             "observation": {"tick": "10", "items": [1]}},
                   "cursor": {"sequence": "2", "tick": "10"},
                   "readiness": {"revision": "3", "admission": True},
                   "intentions": [], "history": [], "branch": "branch", "has_control": True}
        refreshed = copy.deepcopy(initial)
        refreshed["state"].update(snapshot="second", revision="2")
        refreshed["cursor"]["sequence"] = "3"
        self.assertEqual(decision_boundary(refreshed), decision_boundary(initial))
        for field, value in (("state", {"observation": {"tick": "10", "items": []}}),
                             ("readiness", {"revision": "4", "admission": True}),
                             ("intentions", ["paid"]), ("history", ["event"]),
                             ("branch", "rewound"), ("has_control", False),
                             ("cursor", {"sequence": "3", "tick": "11"})):
            changed = copy.deepcopy(refreshed)
            changed[field] = value
            self.assertNotEqual(decision_boundary(changed), decision_boundary(initial), field)


class RogueRoomGoldAudit(unittest.TestCase):
    def stage(self):
        return {"id": "rogue.room_gold", "version": 1, "result": {
            "kind": "rooms_evaluated", "rooms": [
                {"room": 1, "result": {"kind": "chance_miss"}},
                {"room": 2, "result": {"kind": "attempt", "decision": {
                    "kind": "skipped", "content": "rogue.gold", "reason": "no_eligible_cell"}}},
                {"room": 3, "result": {"kind": "attempt", "decision": {
                    "kind": "placed", "content": "rogue.gold",
                    "location": {"region": 3, "position": {"x": 1, "y": 1, "z": 0}},
                    "entity": {"kind": "item", "id": 12, "quantity": 61}}}}]}}

    def test_each_room_outcome_keeps_finite_gold_and_unique_identity(self):
        stage = self.stage()
        before = copy.deepcopy(stage)
        self.assertEqual(assert_room_gold_receipt(self, stage, 1), [("item", 12)])
        self.assertEqual(stage, before)

    def test_wrong_shapes_aliases_duplicates_and_unbounded_gold_fail_closed(self):
        for mutation in ("stage", "result", "duplicate_room", "content", "quantity",
                         "bool_depth", "bool_version", "bool_room", "bool_item", "zero_room",
                         "zero_item", "duplicate_item", "extra_decision", "extra_entity",
                         "extra_location", "bool_coordinate"):
            with self.subTest(mutation=mutation):
                stage = self.stage()
                rooms = stage["result"]["rooms"]
                decision = rooms[-1]["result"]["decision"]
                depth = 1
                if mutation == "stage":
                    stage["id"] = "unreviewed.gold"
                elif mutation == "result":
                    stage["result"]["kind"] = "evaluated"
                elif mutation == "duplicate_room":
                    rooms.append(copy.deepcopy(rooms[-1]))
                elif mutation == "content":
                    rooms[-1]["result"]["decision"]["content"] = "rogue.ration"
                elif mutation == "quantity":
                    decision["entity"]["quantity"] = 62
                elif mutation == "bool_depth":
                    depth = True
                elif mutation == "bool_version":
                    stage["version"] = True
                elif mutation in ("bool_room", "zero_room"):
                    rooms[0]["room"] = True if mutation == "bool_room" else 0
                elif mutation in ("bool_item", "zero_item"):
                    decision["entity"]["id"] = True if mutation == "bool_item" else 0
                elif mutation == "duplicate_item":
                    rooms.append({**copy.deepcopy(rooms[-1]), "room": 4})
                elif mutation == "extra_decision":
                    decision["extra"] = 1
                elif mutation == "extra_entity":
                    decision["entity"]["extra"] = 1
                elif mutation == "extra_location":
                    decision["location"]["extra"] = 1
                else:
                    decision["location"]["position"]["x"] = True
                with self.assertRaises(AssertionError):
                    assert_room_gold_receipt(self, stage, depth)


class RogueReachChoices(unittest.TestCase):
    def test_disclosed_own_body_allows_face_contact_with_hovering_foes(self):
        view = {"self_target": "self", "visible_actors": [{"id": "self", **actor(0, 0, 1)}]}
        self.assertEqual(disclosed_body_cells(view), {(0, 0, 0), (0, 0, 1)})
        for point in ((1, 0, 1), (-1, 0, 1), (0, 0, 2), (0, 1, 0)):
            self.assertTrue(disclosed_melee_candidate(view, actor(*point)), point)
        for point in ((1, 1, 1), (1, 0, 2), (0, 0, 3), (0, 0, 1), (0, 0, 0)):
            self.assertFalse(disclosed_melee_candidate(view, actor(*point)), point)

    def test_other_actors_and_undisclosed_body_do_not_extend_reach(self):
        view = {"self_target": "self", "visible_actors": [{"id": "other", **actor(0, 0, 1)}]}
        self.assertEqual(disclosed_body_cells(view), {(0, 0, 0)})
        self.assertFalse(disclosed_melee_candidate(view, actor(1, 0, 1)))
        self.assertFalse(disclosed_melee_candidate(view, actor(0, 0, 2)))
        self.assertTrue(disclosed_melee_candidate(view, actor(1, 0, 0)))

    def test_sight_can_use_a_disclosed_airborne_body_occurrence(self):
        self.assertTrue(disclosed_sight_candidate(actor(4, 2, 1), 6))
        self.assertTrue(disclosed_sight_candidate(actor(-4, -1, 2), 6))
        self.assertFalse(disclosed_sight_candidate(actor(4, 2, 2), 6))
        self.assertFalse(disclosed_sight_candidate(actor(4, 2, 0), 6))

    def test_cardinal_contact_does_not_assume_diagonal_corner_reach(self):
        for x, y in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            self.assertTrue(cardinal_melee_candidate(actor(x, y)))
        for point in ((1, 1, 0), (-1, 1, 0), (0, 0, 0), (2, 0, 0), (1, 0, 1)):
            self.assertFalse(cardinal_melee_candidate(actor(*point)))

    def test_sight_uses_manhattan_distance_from_the_authored_eye(self):
        self.assertTrue(ground_sight_candidate(actor(4, 1), 6))
        self.assertTrue(ground_sight_candidate(actor(-4, -1), 6))
        self.assertFalse(ground_sight_candidate(actor(4, 2), 6))
        self.assertFalse(ground_sight_candidate(actor(4, 4), 6))
        self.assertFalse(ground_sight_candidate(actor(0, 0, 1), 6))


class DisclosedContactApproach(unittest.TestCase):
    def test_current_diagonal_target_uses_open_cardinal_cell_not_stale_contact(self):
        from rogue_test_support import disclosed_contact_step
        target = {"id": "foe", **actor(1, 1)}
        west = {"key": "west", **actor(-1, 0), "wall": False}
        east = {"key": "east", **actor(1, 0), "wall": True}
        south = {"key": "south", **actor(0, 1), "wall": False}
        view = {"self_target": "self", "visible_actors": [target],
                "visible_cells": [west, east, south]}
        self.assertEqual(disclosed_contact_step(view, target), (south, "south"))
        south["door"] = {"open": False}
        with self.assertRaisesRegex(AssertionError, "No disclosed open"):
            disclosed_contact_step(view, target)

    def test_occupied_or_undisclosed_cells_are_not_approaches(self):
        from rogue_test_support import disclosed_contact_step
        target = {"id": "foe", **actor(2, 0)}
        east = {"key": "east", **actor(1, 0), "wall": False}
        view = {"self_target": "self", "visible_actors": [target], "visible_cells": []}
        with self.assertRaisesRegex(AssertionError, "No disclosed open"):
            disclosed_contact_step(view, target)
        view["visible_cells"] = [east]
        view["visible_actors"].append({"id": "other", **actor(1, 0)})
        with self.assertRaisesRegex(AssertionError, "No disclosed open"):
            disclosed_contact_step(view, target)
        view["visible_actors"].pop()
        self.assertEqual(disclosed_contact_step(view, target), (east, "east"))


class RogueCareChoices(unittest.TestCase):
    def test_hovering_contact_still_requires_real_retaliation_before_care(self):
        from rogue_test_support import care_combat_action
        foe = {"id": "bird", **actor(1, 0, 1)}
        view = {"self_target": "self", "visible_actors": [{"id": "self", **actor(0, 0, 1)}, foe]}
        attack = {"type": "use_ability", "id": "basic_melee",
                  "invocation": {"aim": {"kind": "actor_target", "target": "bird"}, "weapon": {"kind": "default"}}}
        self.assertEqual(care_combat_action([foe], injured=False, observation=view), attack)
        self.assertEqual(care_combat_action([foe], injured=False, contacted={"bird"}, observation=view),
                         {"type": "wait"})
        self.assertEqual(care_combat_action([foe], injured=True, contacted={"bird"}, observation=view), attack)

    def action(self, foes, *, injured, contacted=()):
        from rogue_test_support import care_combat_action
        return care_combat_action(foes, injured=injured, contacted=contacted)

    def test_injured_player_approaches_diagonal_foe_instead_of_waiting(self):
        foe = {"id": "visible-snake", **actor(1, 1)}
        self.assertIsNone(self.action([foe], injured=True))

    def test_healthy_player_initiates_cardinal_contact_before_waiting_for_injury(self):
        from rogue_test_support import care_combat_action
        foe = {"id": "visible-snake", **actor(1, 0)}
        self.assertEqual(care_combat_action([foe], injured=False), {
            "type": "use_ability", "id": "basic_melee",
            "invocation": {"aim": {"kind": "actor_target", "target": foe["id"]}, "weapon": {"kind": "default"}}})
        self.assertEqual(self.action([foe], injured=False, contacted={foe["id"]}),
                         {"type": "wait"})

    def test_healthy_player_approaches_distant_or_diagonal_foe_before_waiting(self):
        for position in ((3, 2), (1, 1)):
            with self.subTest(position=position):
                foe = {"id": "visible-snake", **actor(*position)}
                for contacted in (set(), {foe["id"]}):
                    self.assertIsNone(self.action([foe], injured=False, contacted=contacted))

    def test_prior_contact_with_a_gone_foe_does_not_make_a_new_foe_active(self):
        foe = {"id": "new-snake", **actor(1, 0)}
        self.assertEqual(self.action([foe], injured=False, contacted={"gone-emu"}), {
            "type": "use_ability", "id": "basic_melee",
            "invocation": {"aim": {"kind": "actor_target", "target": foe["id"]}, "weapon": {"kind": "default"}}})

    def test_waits_for_an_existing_contact_before_provoking_another_foe(self):
        foes = [{"id": "new-snake", **actor(-1, 0)},
                {"id": "contacted-emu", **actor(1, 0)}]
        self.assertEqual(self.action(foes, injured=False, contacted={"contacted-emu"}),
                         {"type": "wait"})

    def test_injured_player_attacks_only_disclosed_cardinal_contact(self):
        foes = [{"id": "diagonal", **actor(1, 1)},
                {"id": "cardinal", **actor(0, 1)}]
        self.assertEqual(self.action(foes, injured=True), {
            "type": "use_ability", "id": "basic_melee",
            "invocation": {"aim": {"kind": "actor_target", "target": "cardinal"}, "weapon": {"kind": "default"}}})

    def test_contact_choice_uses_public_geometry_not_view_or_opaque_id_order(self):
        for west_id, east_id in (("z-opaque", "a-opaque"), ("a-new", "z-new")):
            west = {"id": west_id, **actor(-1, 0)}
            east = {"id": east_id, **actor(1, 0)}
            for foes in ([east, west], [west, east]):
                for injured in (False, True):
                    with self.subTest(west=west_id, injured=injured, foes=foes):
                        action = self.action(foes, injured=injured)
                        self.assertEqual(action["invocation"]["aim"]["target"], west_id)

    def test_no_visible_foe_keeps_exploration_available(self):
        for injured in (False, True):
            with self.subTest(injured=injured):
                self.assertIsNone(self.action([], injured=injured))


class RogueActorChoices(unittest.TestCase):
    def candidates(self, actors):
        from rogue_test_support import disclosed_actor_candidates
        return disclosed_actor_candidates(actors)

    def test_body_occurrences_are_deduplicated_with_ground_contact_preferred(self):
        feet = {"id": "emu", **actor(3, 2)}
        torso = {"id": "emu", **actor(3, 2, 1)}
        other = {"id": "snake", **actor(-1, 0)}
        for rows in ([torso, feet, other, feet], [other, feet, torso]):
            self.assertEqual(self.candidates(rows), [other, feet])

    def test_upper_body_only_foe_is_still_visible_but_not_a_melee_candidate(self):
        torso = {"id": "emu", **actor(1, 0, 1)}
        self.assertEqual(self.candidates([torso]), [torso])
        self.assertFalse(cardinal_melee_candidate(self.candidates([torso])[0]))

    def test_candidate_order_is_unchanged_when_opaque_ids_and_input_order_change(self):
        for west_id, east_id in (("z-opaque", "a-opaque"), ("a-new", "z-new")):
            west = {"id": west_id, **actor(-1, 0)}
            east = {"id": east_id, **actor(1, 0)}
            for rows in ([east, west], [west, east]):
                self.assertEqual(self.candidates(rows), [west, east])


def cell(key, x, y, *, z=0, wall=False, down=False):
    return {"key": key, "position": {"x": x, "y": y, "z": z},
            "wall": wall, "stairs_down": down, "stairs_up": False}


class DisclosedStepActions(unittest.TestCase):
    def action(self, cells, direction="east"):
        from rogue_test_support import disclosed_step_action
        return disclosed_step_action({"visible_cells": cells}, direction)

    def gate(self, *, x=1, y=0, z=0, opened=False, reachable=True, wall=False):
        result = cell("gate", x, y, z=z, wall=wall)
        result["door"] = {"id": "observed-gate", "open": opened, "reachable": reachable}
        return result

    def test_paid_restraint_wait_is_opt_in_and_requires_a_current_active_timer(self):
        from rogue_test_support import disclosed_step_action
        view = {"visible_cells": [], "combat": {"own_stats": {"conditions": []}}}
        ordinary = {"type": "move", "direction": "east"}
        self.assertEqual(disclosed_step_action(view, "east", wait_for_restraint=True), ordinary)
        row = {"condition": {"id": "rogue.bear_trap"}, "phase": "active", "remaining_ticks": "200"}
        view["combat"]["own_stats"]["conditions"] = [row]
        before = copy.deepcopy(view)
        self.assertEqual(disclosed_step_action(view, "east"), ordinary)
        self.assertEqual(disclosed_step_action(view, "east", wait_for_restraint=True), {"type": "wait"})
        self.assertEqual(view, before)
        for change in ({"phase": "pending"}, {"phase": "expired"}, {"remaining_ticks": "0"},
                       {"remaining_ticks": None}, {"condition": {"id": "unrelated"}}):
            with self.subTest(change=change):
                view["combat"]["own_stats"]["conditions"] = [{**row, **change}]
                self.assertEqual(disclosed_step_action(view, "east", wait_for_restraint=True), ordinary)

    def test_escape_move_precedes_paid_opening_for_a_persistent_trap(self):
        from rogue_test_support import disclosed_step_action
        row = {"condition": {"id": "rogue.bear_trap"}, "phase": "active", "remaining_ticks": None}
        view = {"visible_cells": [self.gate()], "combat": {"own_stats": {"conditions": [row]}}}
        self.assertEqual(disclosed_step_action(view, "east", wait_for_restraint=True),
                         {"type": "move", "direction": "east"})
        view["combat"]["own_stats"]["conditions"] = []
        self.assertEqual(disclosed_step_action(view, "east", wait_for_restraint=True),
                         {"type": "set_door", "door": "observed-gate", "open": True})

    def test_restraint_expiry_and_a_new_contact_are_reobserved_not_cached(self):
        from rogue_test_support import disclosed_step_action
        row = {"condition": {"id": "rogue.bear_trap"}, "phase": "active", "remaining_ticks": "200"}
        view = {"visible_cells": [], "combat": {"own_stats": {"conditions": [row]}}}
        for remaining, expected in [("200", "wait"), ("100", "wait"), ("0", "move"), ("200", "wait")]:
            row["remaining_ticks"] = remaining
            self.assertEqual(disclosed_step_action(view, "east", wait_for_restraint=True)["type"], expected)

    def test_closed_reachable_destination_opens_without_mutating_the_view(self):
        cells = [cell("here", 0, 0), self.gate()]
        before = copy.deepcopy(cells)
        self.assertEqual(self.action(cells),
                         {"type": "set_door", "door": "observed-gate", "open": True})
        self.assertEqual(cells, before)

    def test_open_destination_moves_normally(self):
        self.assertEqual(self.action([self.gate(opened=True)]),
                         {"type": "move", "direction": "east"})

    def test_other_direction_distance_height_and_hidden_wall_never_select_a_door(self):
        for row in [self.gate(x=-1), self.gate(x=2), self.gate(z=1),
                    cell("unknown-wall", 1, 0, wall=True)]:
            with self.subTest(row=row):
                self.assertEqual(self.action([row]), {"type": "move", "direction": "east"})

    def test_unreachable_closed_destination_is_not_silently_walked_or_opened(self):
        with self.assertRaisesRegex(AssertionError, "not reachable"):
            self.action([self.gate(reachable=False)])


class DisclosedFloorRoutes(unittest.TestCase):
    def test_fixed_entry_changes_only_the_character_anchor(self):
        manifest = {"characters": [
            {"id": 1, "anchor": "dungeon/1/up", "equipment": ["weapon"]},
            {"id": 2, "anchor": "dungeon/1/up", "equipment": ["staff"]},
        ], "generation_recipes": {"exploration": {"hidden_traps": {"dc": 12}}}}
        expected = copy.deepcopy(manifest)
        for character in expected["characters"]:
            character["anchor"] = "dungeon/1/start"
        fixed_walkthrough_start(manifest)
        self.assertEqual(manifest, expected)

    def graph(self, *cells):
        from rogue_test_support import DisclosedFloorGraph
        graph = DisclosedFloorGraph()
        graph.observe({"observation": {"visible_cells": list(cells)}})
        return graph

    def test_revisit_routes_only_to_recorded_keys_and_skips_unrelated_branch(self):
        graph = self.graph(cell("stairs", 0, 0), cell("supply", 1, 0),
                           cell("combat", 2, 0), cell("unrelated", -1, 0))
        self.assertEqual(graph.route_through("stairs", {"supply", "combat"}),
                         [("supply", "east"), ("combat", "east")])
        self.assertEqual(graph.route_through("combat", {"combat"}), [])

    def test_observed_links_survive_viewpoint_changes_and_stair_round_trip(self):
        graph = self.graph(cell("combat", 0, 0), cell("middle", 1, 0))
        graph.observe({"observation": {"visible_cells": [
            cell("middle", -1, 0), cell("supply", 0, 0), cell("stairs", 1, 0, down=True)]}})
        self.assertEqual(graph.route_to_any("combat", graph.stairs_down),
                         [("middle", "east"), ("supply", "east"), ("stairs", "east")])
        # Re-entering from another floor changes relative origin, not opaque keys.
        graph.observe({"observation": {"visible_cells": [cell("stairs", 0, 0, down=True)]}})
        self.assertEqual(graph.route_through("stairs", {"combat", "supply"}),
                         [("supply", "west"), ("middle", "west"), ("combat", "west")])

    def test_walls_height_and_unseen_gaps_never_become_routes(self):
        graph = self.graph(cell("start", 0, 0), cell("wall", 1, 0, wall=True),
                           cell("gap", 2, 0), cell("upper", 0, 1, z=1))
        self.assertIsNone(graph.route_to_any("start", {"gap", "wall", "upper"}))
        with self.assertRaisesRegex(ValueError, "No disclosed path.*gap"):
            graph.route_through("start", {"gap"})
        with self.assertRaisesRegex(ValueError, "No disclosed path.*missing"):
            graph.route_through("start", {"missing"})

    def test_deterministic_cover_is_bounded_by_twice_the_disclosed_tree(self):
        graph = self.graph(cell("start", 0, 0), cell("west", -1, 0),
                           cell("east", 1, 0), cell("north", 0, -1), cell("south", 0, 1))
        required = {"south", "north", "east", "west"}
        route = graph.route_through("start", required)
        self.assertEqual(route, [("west", "west"), ("start", "east"),
                                 ("east", "east"), ("start", "west"),
                                 ("north", "north"), ("start", "south"),
                                 ("south", "south")])
        self.assertLessEqual(len(route), 2 * (len(graph.edges) - 1))
        self.assertTrue(required.issubset(key for key, _ in route))


class CompactAdvancementFrames(unittest.TestCase):
    def wait_for_full_settlement(self, queued, settled):
        frames = [{"message": {"type": kind}, "state_omitted": True}
                  for kind in ("map_page", "palette", "waiting")]
        frames.extend([queued, settled])

        def wait(player, predicate):
            selected = next((frame for frame in frames if predicate(frame)), None)
            self.assertIs(selected, settled)
            return selected
        return wait

    def test_playable_advancement_ignores_compact_background_until_full_settlement(self):
        from unittest.mock import patch
        import test_rogue_playable_process as playable
        driver = playable.RoguePlayableProcesses()
        queued = {"error": None, "intentions": [{"phase": "queued"}]}
        settled = {"error": None, "intentions": [{"phase": "resolved"}]}
        with patch.object(driver, "command", return_value=queued), \
                patch.object(driver, "frame", side_effect=self.wait_for_full_settlement(queued, settled)):
            self.assertIs(driver.advance(object(), "confirm"), settled)

    def test_technique_purchase_ignores_compact_background_until_full_settlement(self):
        from unittest.mock import patch
        import test_rogue_techniques_process as techniques
        driver = techniques.RogueTechniquesProcesses()
        # Current PC: the racial body row is not the personal purchase target.
        before = {"error": None, "state": {"observation": {"combat": {
            "own_stats": {"abilities": [], "hit_dice": {"total": "2", "sources": [
                {"source_kind": "racial", "source": {"id": "racial"}, "count": "1"},
                {"source_kind": "class", "source": {"id": "warrior"}, "count": "1"}]}}}}}}
        after = copy.deepcopy(before)
        after["state"]["observation"]["combat"]["own_stats"]["abilities"] = [{"id": "learned"}]
        queued = {"error": None, "intentions": [{"phase": "queued"}]}
        settled = {"error": None, "intentions": [{"phase": "resolved"}]}
        ledger = {"error": None, "advancement_page": {"entries": [{"value": {
            "points": {"earned": "1", "spent": "1", "unspent": "0"}}}]}}
        with patch.object(driver, "request", side_effect=[before, after]), \
                patch.object(driver, "command", side_effect=[before, before, queued, ledger]) as command, \
                patch.object(driver, "frame", side_effect=self.wait_for_full_settlement(queued, settled)), \
                patch.object(driver, "settled") as settle:
            self.assertIs(driver.buy_first(object(), "talent learned", "learned"), after)
            self.assertIs(settle.call_args.args[1], settled)
            self.assertEqual(command.call_args_list[1].args[1],
                             {"type": "advancement", "command": "purchase 2 advancement talent learned"})


if __name__ == "__main__":
    unittest.main()
