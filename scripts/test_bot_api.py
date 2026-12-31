"""Public decisions can be tested without loading the native client or opening a socket."""

from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "crates/client-bot/python"))
from tor_client_bot import Direction, FloorMap, ItemUse, Move, OpenDoor, Outcome, Turn, UseItem


def attached(session, snapshot):
    from tor_client_bot import Session

    session.observe.return_value = snapshot
    return Session(session).observe()


class BotApiTests(unittest.TestCase):
    def test_session_exit_preserves_action_error_when_save_also_fails(self):
        from tor_client_bot import Session

        connection = Mock()
        connection.close.side_effect = RuntimeError("save deadline exceeded")
        action_error = TimeoutError("movement outcome unknown")
        with self.assertLogs('tor_client_bot.game', level='ERROR') as logged:
            with self.assertRaises(TimeoutError) as raised:
                with Session(connection):
                    raise action_error
        self.assertIn('save deadline exceeded', logged.output[0])
        self.assertIs(raised.exception, action_error)
        connection.close.assert_called_once()

    def test_session_exit_propagates_save_failure_after_normal_play(self):
        from tor_client_bot import Session

        connection = Mock()
        save_error = RuntimeError("save deadline exceeded")
        connection.close.side_effect = save_error
        with self.assertRaises(RuntimeError) as raised:
            with Session(connection):
                pass
        self.assertIs(raised.exception, save_error)
        connection.close.assert_called_once()


    def test_falling_uses_only_downward_velocity_and_supports_older_recordings(self):
        for motion, expected in [(None, False), ({"velocity": ["4", "0", "0"]}, False),
                                 ({"velocity": [0, 0, 2]}, False), ({"velocity": ["0", "0", "-1"]}, True)]:
            with self.subTest(motion=motion):
                view = {"motion": motion} if motion else {}
                self.assertEqual(Turn({"state": {"observation": view}, "readiness": {}}).falling, expected)

    def test_map_retains_unseen_traps_and_updates_reobserved_cells(self):
        memory = FloorMap()
        def observe(key, *, trapped):
            cell = {"key": key, "position": {"x": 0, "y": 0, "z": 0}, "wall": False,
                    "stairs_up": False, "stairs_down": False}
            if trapped:
                cell["trap"] = {"id": "pit", "family": None, "reachable": True}
            memory.observe(Turn({"readiness": {}, "state": {"observation": {
                "visible_cells": [cell], "ground_items": [], "interactions": {},
            }}}))

        observe("passage", trapped=True)
        observe("stairs", trapped=True)
        earlier = memory.known_traps
        observe("passage", trapped=False)
        self.assertEqual(earlier, {"passage", "stairs"})
        self.assertEqual(memory.known_traps, {"stairs"})

    def test_map_remembers_stairs_by_direction_until_the_cell_is_seen_again(self):
        def observe(*stairs):
            cells = [{"key": key, "position": {"x": i, "y": 0, "z": 0}, "wall": False,
                      "stairs_up": up, "stairs_down": down} for i, (key, up, down) in enumerate(stairs)]
            memory.observe(Turn({"readiness": {}, "state": {"observation": {
                "visible_cells": cells, "ground_items": [], "interactions": {},
            }}}))

        memory = FloorMap()
        observe(("up", True, False), ("both", True, True))
        observe(("room", False, False))
        self.assertEqual(memory.stairs(Direction.UP), {"up", "both"})
        self.assertEqual(memory.stairs(Direction.DOWN), {"both"})
        observe(("both", False, False))
        self.assertEqual(memory.stairs(Direction.UP), {"up"})
        self.assertEqual(memory.stairs(Direction.DOWN), set())
        with self.assertRaises(ValueError):
            memory.stairs(Direction.EAST)

    def test_remembered_diagonal_tracks_a_door_seen_without_the_rest_of_the_corner(self):
        memory = FloorMap()
        cells = [{"key": key, "position": {"x": x, "y": y, "z": 0}, "wall": key == "hall",
                  "stairs_up": False, "stairs_down": False}
                 for key, x, y in (("start", 0, 0), ("gate", 1, 0), ("hall", 0, 1), ("exit", 1, 1))]

        def observe(visible):
            memory.observe(Turn({"readiness": {}, "state": {"observation": {
                "visible_cells": visible, "ground_items": [], "interactions": {},
            }}}))

        observe([cells[0], cells[3]])
        self.assertIsNone(memory.distance("start", {"exit"}))
        observe(cells)
        observe([cells[0], cells[1], cells[3]])
        self.assertEqual(memory.distance("start", {"exit"}), 1)
        for opened, steps in ((False, 2), (True, 1)):
            with self.subTest(opened=opened):
                observe([{**cells[1], "door": {"id": "door", "reachable": True, "open": opened}}])
                self.assertEqual(memory.distance("start", {"exit"}), steps)
                self.assertEqual(memory.distance("exit", {"start"}), steps)

        observe([cells[0], {**cells[1], "key": "replacement-wall", "wall": True}, cells[3]])
        self.assertIsNone(memory.distance("start", {"exit"}))
        self.assertIsNone(memory.distance("exit", {"start"}))
        observe(cells)
        observe([cells[0], {**cells[3], "key": "different-exit"}])
        self.assertIsNone(memory.distance("start", {"different-exit"}))
        self.assertEqual(memory.distance("start", {"exit"}), 2)

    def test_reobserved_diagonal_uses_replacement_corners_not_stale_ones(self):
        cells = [{"key": key, "position": {"x": x, "y": y, "z": 0}, "wall": False}
                 for key, x, y in (("start", 0, 0), ("gate", 1, 0), ("hall", 0, 1), ("exit", 1, 1))]
        memory = FloorMap()

        def observe(visible):
            memory.observe(Turn({"readiness": {}, "state": {"observation": {"visible_cells": visible}}}))

        observe(cells)
        observe(cells)
        self.assertEqual(memory.distance("start", {"exit"}), 1)

        # A replacement at the same offset must update both cardinal and diagonal edges.
        replacement = {**cells[1], "key": "new-gate", "wall": True}
        observe([cells[0], replacement, {**cells[2], "wall": True}, cells[3]])
        self.assertIsNone(memory.distance("start", {"exit"}))
        observe([{**replacement, "wall": False}])
        self.assertEqual(memory.distance("start", {"exit"}), 1)
        self.assertEqual(memory.distance("exit", {"start"}), 1)

    def test_revealed_door_reconnects_both_remembered_sides_outside_the_current_view(self):
        cells = [{"key": key, "position": {"x": x, "y": 0, "z": 0}, "wall": key == "door",
                  "stairs_up": False, "stairs_down": False} for x, key in enumerate(("west", "door", "east"))]
        memory = FloorMap()

        def observe(visible):
            memory.observe(Turn({"readiness": {}, "state": {"observation": {
                "visible_cells": visible, "ground_items": [], "interactions": {},
            }}}))

        observe(cells)
        self.assertIsNone(memory.distance("west", {"east"}))
        observe([{**cells[1], "wall": False, "door": {"id": "gate", "reachable": True, "open": False}}])
        self.assertEqual(memory.distance("west", {"east"}), 2)
        self.assertEqual(memory.distance("east", {"west"}), 2)
        observe([cells[1]])
        self.assertIsNone(memory.distance("east", {"west"}))

    def test_reachable_can_leave_an_excluded_origin_but_cannot_cross_an_excluded_passage(self):
        cells = [{"key": str(x), "position": {"x": x, "y": 0, "z": 0}, "wall": False,
                  "stairs_up": False, "stairs_down": False} for x in range(4)]
        memory = FloorMap()
        memory.observe(Turn({"readiness": {}, "state": {"observation": {
            "visible_cells": cells, "ground_items": [], "interactions": {},
        }}}))
        route = memory.reachable("0", avoid={"0", "2"})
        self.assertEqual([(cell.key, steps) for cell, steps in route], [("0", 0), ("1", 1)])
        self.assertEqual(memory.distance("0", {"3"}), 3)
        self.assertIsNone(memory.distance("0", {"3"}, avoid={"2"}))
        self.assertEqual(memory.distance("0", {"0", "3"}, avoid={"2"}), 0)

    def test_two_views_of_a_pile_preserve_each_distinct_stack_once(self):
        cells = [{"key": "pantry", "position": {"x": x, "y": 0, "z": 0}, "wall": False,
                  "stairs_up": False, "stairs_down": False} for x in (0, 4)]
        ground = [{"position": cell["position"], "reachable": cell is cells[0],
                   "item": {"id": target, "name": "ration", "identified": False, "class": "food", "quantity": 2}}
                  for cell in cells for target in ("first", "second")]
        turn = Turn({"readiness": {}, "state": {"observation": {"visible_cells": cells, "ground_items": ground}}})
        memory = FloorMap()
        memory.observe(turn)
        self.assertEqual([item.quantity for item in memory.items["pantry"]], [2, 2])
        self.assertEqual(len(turn.ground_items), 4)

    def test_pile_memory_updates_on_revisiting_its_square(self):
        def view(key, quantity):
            position = {"x": 0, "y": 0, "z": 0}
            cell = {"key": key, "position": position, "wall": False, "stairs_up": False, "stairs_down": False}
            item = {"id": "ration", "name": "ration", "identified": False, "class": "food", "quantity": quantity}
            pile = [{"position": position, "reachable": True, "item": item}] if quantity else []
            return Turn({"readiness": {}, "state": {"observation": {"visible_cells": [cell], "ground_items": pile}}})

        memory = FloorMap()
        memory.observe(view("pantry", 3))
        memory.observe(view("hall", 0))
        self.assertEqual(memory.items["pantry"][0].quantity, 3)
        memory.observe(view("pantry", 1))
        self.assertEqual(memory.items["pantry"][0].quantity, 1)
        memory.observe(view("pantry", 0))
        self.assertNotIn("pantry", memory.items)

    def test_item_search_finds_matches_anywhere_in_a_remembered_pile(self):
        from tor_client_bot.navigation import RememberedItem

        ration = RememberedItem("ration", None, "food", 1)
        arrow = RememberedItem("arrow", "item.weapon.arrow", "weapon", 3)
        memory = FloorMap()
        memory.items.update(mixed=(arrow, ration), pantry=(ration,), quiver=(arrow,))
        self.assertEqual(memory.cells_with_item(lambda item: item.category == "food"), {"mixed", "pantry"})
        self.assertEqual(memory.cells_with_item(lambda item: item.identity == arrow.identity), {"mixed", "quiver"})

    def test_recovery_estimate_accounts_for_elapsed_ticks_and_a_stopped_clock(self):
        from tor_client_bot import Recovery

        running = Recovery(period_ticks=1000, elapsed_ticks=250, stopped=False, reset_percent=100)
        paused = Recovery(period_ticks=1000, elapsed_ticks=250, stopped=True, reset_percent=100)
        self.assertEqual(running.ticks_to_regain(1), 750)
        self.assertEqual(running.ticks_to_regain(3), 2750)
        self.assertEqual(paused.ticks_to_regain(0), 0)
        self.assertIsNone(paused.ticks_to_regain(1))
        with self.assertRaises(ValueError):
            running.ticks_to_regain(-1)

    def test_floor_map_dead_end_requires_four_observed_sides_and_updates_after_discovery(self):
        def tile(key, x, y, wall=False):
            return {"key": key, "position": {"x": x, "y": y, "z": 0}, "wall": wall,
                    "stairs_up": False, "stairs_down": False}

        cells = [tile("end", 0, 0), tile("west", -1, 0), tile("north", 0, -1, True),
                 tile("south", 0, 1, True)]
        memory = FloorMap()

        def observe():
            memory.observe(Turn({"readiness": {}, "state": {"observation": {
                "visible_cells": cells, "visible_actors": [], "self_target": "me"}}}))

        observe()
        self.assertFalse(memory.is_dead_end("end"))
        self.assertFalse(memory.is_dead_end("unknown"))
        cells.append(tile("east", 1, 0, True))
        observe()
        self.assertTrue(memory.is_dead_end("end"))
        cells[0]["wall"] = True
        observe()
        self.assertFalse(memory.is_dead_end("end"))
        cells[0]["wall"] = False
        cells[-1]["wall"] = False
        cells[-1]["door"] = {"id": "door", "reachable": True, "open": False}
        observe()
        self.assertFalse(memory.is_dead_end("end"))

    def test_route_respects_an_unnamed_body_until_it_leaves_the_passage(self):
        cells = [{"key": str(x), "position": {"x": x, "y": 0, "z": 0}, "wall": False,
                  "stairs_up": False, "stairs_down": False} for x in range(4)]
        body = {"id": "other", "name": "", "position": cells[2]["position"]}
        memory = FloorMap()
        for actors in ([body], []):
            turn = Turn({"state": {"observation": {"visible_cells": cells, "visible_actors": actors,
                                                   "self_target": "player"}}, "readiness": {}})
            memory.observe(turn)
            for target in ("2", "3"):
                with self.subTest(occupied=bool(actors), target=target):
                    expected = None if actors else Move(Direction.EAST)
                    self.assertEqual(memory.toward(turn, {target}), expected)

    def test_distant_diagonal_cannot_squeeze_between_a_creature_and_a_wall(self):
        cells = [{"key": f"{x},{y}", "position": {"x": x, "y": y, "z": 0}, "wall": (x, y) == (1, 1),
                  "stairs_up": False, "stairs_down": False}
                 for x, y in ((0, 0), (1, 0), (2, 0), (1, 1), (2, 1))]
        body = {"id": "guard", "name": "guard", "position": cells[2]["position"]}
        turn = Turn({"state": {"observation": {"visible_cells": cells, "visible_actors": [body],
                                               "self_target": "player"}}, "readiness": {}})
        memory = FloorMap()
        memory.observe(turn)
        self.assertIsNone(memory.toward(turn, {"2,1"}))
        memory.observe(Turn({"readiness": {}, "state": {"observation": {
            "visible_cells": [{**cell, "wall": False} for cell in cells]}}}))
        self.assertEqual(memory.toward(turn, {"2,1"}, max_steps=2), Move(Direction.EAST))

    def test_a_diagonal_needs_only_one_clear_side_for_movement_routes_and_contact(self):
        def scene(east, south):
            tiles = {"start": (0, 0, "floor"), "east": (1, 0, east), "south": (0, 1, south), "goal": (1, 1, "floor")}
            cells = [{"key": key, "position": {"x": x, "y": y, "z": 0}, "wall": kind == "wall",
                      "stairs_up": False, "stairs_down": False,
                      **({"door": {"id": key, "reachable": True, "open": False}} if kind == "door" else {})}
                     for key, (x, y, kind) in tiles.items()]
            bodies = [{"id": key, "name": key, "position": {"x": x, "y": y, "z": 0}}
                      for key, (x, y, kind) in tiles.items() if kind == "body"]
            return cells, bodies

        def picture(cells, bodies):
            player = {"id": "player", "name": "player", "position": {"x": 0, "y": 0, "z": 0}}
            return Turn({"state": {"observation": {"visible_cells": cells, "visible_actors": [player, *bodies],
                                                   "self_target": "player"}}, "readiness": {}})

        sides = ("floor", "wall", "door", "body")
        for east in sides:
            for south in sides:
                with self.subTest(east=east, south=south):
                    open_side = "floor" in (east, south)
                    cells, bodies = scene(east, south)
                    turn = picture(cells, bodies)
                    self.assertEqual(turn.step(Direction.SOUTH_EAST), Move(Direction.SOUTH_EAST) if open_side else None)
                    memory = FloorMap()
                    memory.observe(turn)
                    occupied = {body["id"] for body in bodies}
                    self.assertEqual("goal" in memory.passages("start", occupied=occupied), open_side)
                    self.assertEqual("start" in memory.passages("goal", occupied=occupied), open_side)
                    foe = {"id": "foe", "name": "foe", "position": {"x": 1, "y": 1, "z": 0}}
                    meeting = picture(cells, [*bodies, foe])
                    self.assertEqual(meeting.in_contact(next(c for c in meeting.creatures if c.target == "foe")), open_side)

    def test_a_body_hanging_above_a_low_creature_can_strike_what_holds_it_up(self):
        def hang(*below, feet=False):
            rows = [("me", z) for z in ((0, 1) if feet else (1,))] + [("foe", z) for z in below]
            actors = [{"id": name, "name": name, "position": {"x": 0, "y": 0, "z": z}} for name, z in rows]
            cells = [{"key": str(z), "position": {"x": 0, "y": 0, "z": z}, "wall": False,
                      "stairs_up": False, "stairs_down": False} for z in range(-2, 2)]
            return Turn({"state": {"observation": {"visible_cells": cells, "visible_actors": actors,
                                                   "self_target": "me"}}, "readiness": {}})

        # The server's picture leaves out the feet, which hang in the opening.
        for feet in (False, True):
            with self.subTest(feet=feet):
                turn = hang(-1, feet=feet)
                foe, = turn.creatures
                self.assertEqual(turn.body, ((0, 0, 0), (0, 0, 1)))
                self.assertEqual(turn.distance_to(foe), 1)
                self.assertTrue(turn.in_contact(foe))
                self.assertEqual(turn.held_up_by, foe)
        self.assertIsNone(hang(-1, -2).held_up_by)
        self.assertIsNone(hang(-2).held_up_by)

    def test_travel_costs_weigh_diagonals_and_skip_blocked_squares(self):
        cells = [{"key": f"{x},{y}", "position": {"x": x, "y": y, "z": 0}, "wall": False,
                  "stairs_up": False, "stairs_down": False}
                 for x in range(4) for y in range(2)]
        body = {"id": "guard", "name": "guard", "position": {"x": 3, "y": 0, "z": 0}}
        turn = Turn({"state": {"observation": {"visible_cells": cells, "visible_actors": [body],
                                               "self_target": "player"}}, "readiness": {}})
        memory = FloorMap()
        memory.observe(turn)
        self.assertEqual(memory.travel_costs(turn, avoid={"1,1"}), {
            "0,0": 0, "0,1": 10, "1,0": 10, "2,0": 20, "2,1": 24, "3,1": 34,
        })
        self.assertEqual(FloorMap().travel_costs(turn), {})

    def test_bounded_route_keeps_costlier_paths_that_use_fewer_steps(self):
        rows = (".....G",
                ".#....",
                "S#....",
                "....#.",
                "....#.")
        # The cheapest route goes north in six steps and costs 64. A five-step route south costs 66.
        cells = [{"key": f"{x},{y}", "position": {"x": x, "y": y - 2, "z": 0},
                  "wall": tile == "#"}
                 for y, row in enumerate(rows) for x, tile in enumerate(row)]
        turn = Turn({"state": {"observation": {"visible_cells": cells, "visible_actors": [],
                                               "self_target": "player"}}, "readiness": {}})
        memory = FloorMap()
        memory.observe(turn)
        goals = {"5,0"}
        self.assertEqual(memory.toward(turn, goals), Move(Direction.NORTH))
        self.assertIsNone(memory.toward(turn, goals, max_steps=4))
        self.assertEqual(memory.toward(turn, goals, max_steps=5), Move(Direction.SOUTH_EAST))

    def test_exploration_prefers_a_frontier_and_respects_excluded_routes(self):
        cells = [{"key": key, "position": {"x": x, "y": y, "z": 0}, "wall": wall,
                  "stairs_up": False, "stairs_down": False}
                 for key, x, y, wall in (("home", 0, 0, False), ("alcove", -1, 0, False),
                                         ("wall", -2, 0, True), ("north", -1, -1, True),
                                         ("south", -1, 1, True), ("frontier", 1, 0, False))]
        turn = Turn({"state": {"observation": {"visible_cells": cells, "visible_actors": []}}, "readiness": {}})
        memory = FloorMap()
        memory.observe(turn)
        route = memory.route_avoiding_traps(turn, {"alcove", "frontier"}, avoid={"alcove"})
        self.assertEqual(route, (Move(Direction.EAST), "frontier"))
        self.assertEqual(memory.toward_unexplored(turn), Move(Direction.EAST))
        self.assertEqual(memory.toward_unexplored(turn, avoid={"frontier"}), Move(Direction.WEST))
        memory.visited.add("alcove")
        self.assertIsNone(memory.toward_unexplored(turn, avoid={"frontier"}))

    def test_named_melee_requires_contact_an_actor_target_and_disclosed_costs(self):
        actor = {"id": "foe", "name": "opponent", "position": {"x": 1, "y": 0, "z": 0}}
        technique = {"id": "tech", "name": "Attack", "target_kind": "actor", "reach": {"kind": "melee"},
                     "basic_attack": False, "cooldown_remaining": 0,
                     "cost": {"resource": {"id": "stamina"}, "start": 1, "resolution": 1},
                     "supply_costs": [{"supply": "stone", "quantity": 1}]}
        basic = dict(technique, id="basic", basic_attack=True, cost=None, supply_costs=[])
        resource = {"resource": {"id": "stamina"}, "available": 2}
        stock = {"known_supply": {"id": "stone"}, "quantity": 1, "identified": True}
        observer = {"id": "me", "name": "player", "position": {"x": 0, "y": 0, "z": 0}}
        view = {"visible_actors": [observer, actor], "visible_cells": [], "self_target": "me", "inventory": [stock],
                "combat": {"own_stats": {"abilities": [basic, technique], "resources": [resource]}}}
        def picture():
            return Turn({"readiness": {}, "state": {"observation": view}})

        turn = picture()
        foe, = turn.creatures
        self.assertEqual(turn.attack(foe).ability.identity, "basic")
        self.assertEqual(turn.attack(foe, technique="tech").ability.identity, "tech")
        self.assertIsNone(turn.attack(foe, technique="Attack"))
        self.assertIsNone(picture().attack(foe, technique="tech"))
        for row, field, value in ((resource, "available", 1), (stock, "quantity", 0), (stock, "identified", False),
                                  (technique, "cooldown_remaining", 1), (technique, "target_kind", "self_or_ally"),
                                  (technique, "reach", {"kind": "projectile"}), (actor["position"], "x", 2)):
            with self.subTest(field=field):
                original, row[field] = row[field], value
                turn = picture()
                self.assertIsNone(turn.attack(turn.creatures[0], technique="tech"))
                row[field] = original

    def test_cell_illumination_survives_recording_and_a_missing_field_is_unlit(self):
        import json
        # The wire omits cell fields that hold their default, `lit: false` included.
        cells = [{"key": str(x), "position": {"x": x, "y": 0, "z": 0}} for x in range(3)]
        cells[0]["lit"], cells[1]["lit"] = False, True
        turn = Turn({"state": {"observation": {"visible_cells": cells}}, "readiness": {}})
        for picture in (turn, Turn(json.loads(turn.recording()))):
            self.assertEqual([cell.lit for cell in picture.visible_cells], [False, True, False])
            self.assertEqual([cell.wall for cell in picture.visible_cells], [False] * 3)

    def test_clear_horizontal_device_aim_can_choose_another_visible_body_cell(self):
        def tile(x, y, wall=False):
            return {"key": f"{x},{y}", "position": {"x": x, "y": y, "z": 0}, "wall": wall,
                    "stairs_up": False, "stairs_down": False}

        wand = {"id": "w", "name": "staff", "quantity": 1, "class": "wand", "identified": False}
        offer = {"item": "w", "zappable": True, "device_activation": "direction"}
        for side_open in (True, False):
            cells = [tile(1, 0, True), tile(2, 0), tile(0, 1, not side_open), tile(1, 1), tile(2, 1), tile(2, 2)]
            actors = [{"id": "foe", "name": "large creature", "position": c["position"]} for c in (cells[1], cells[-1])]
            turn = Turn({"readiness": {}, "state": {"observation": {"self_target": "self", "visible_cells": cells,
                        "visible_actors": actors, "inventory": [wand], "interactions": {"inventory": [offer]}}}})
            device, = turn.devices
            foe, = turn.creatures
            self.assertEqual(turn.aim_device(device, foe).target.offset, (2, 0, 0))
            aimed = turn.aim_device(device, foe, clear_horizontal_ray=True)
            self.assertEqual(aimed.target.offset if aimed else None, (2, 2, 0) if side_open else None)

    @staticmethod
    def firing_range(foe, *, walls=(), bystanders=(), closed=(), opened=(), unseen=()):
        """Six squares by six with the shooter in a corner. Returns the turn and the foe."""
        def position(at):
            return {"x": at[0], "y": at[1], "z": 0}

        cells = [{"key": f"{x},{y}", "position": position((x, y)), "wall": (x, y) in walls,
                  "stairs_up": False, "stairs_down": False,
                  **({"door": {"id": f"{x},{y}", "reachable": False, "open": (x, y) in opened}}
                     if (x, y) in {*closed, *opened} else {})}
                 for x in range(6) for y in range(6) if (x, y) not in unseen]
        actors = [{"id": name, "name": name, "position": position(at)}
                  for name, places in (("self", [(0, 0)]), ("foe", foe), ("bystander", bystanders)) for at in places]
        view = {"self_target": "self", "visible_cells": cells, "visible_actors": actors}
        turn = Turn({"state": {"observation": view}, "readiness": {}})
        return turn, next(creature for creature in turn.creatures if creature.target == "foe")

    def test_line_of_flight_stops_at_walls_doors_and_bodies(self):
        def reaches(*foe, **surroundings):
            turn, target = self.firing_range(foe, **surroundings)
            return turn.flight_reaches((*foe[-1], 0), target)

        self.assertTrue(reaches((4, 0)))
        self.assertFalse(reaches((4, 0), walls=[(2, 0)]))
        self.assertTrue(reaches((4, 0), walls=[(5, 0), (2, 1)]))
        self.assertFalse(reaches((4, 0), closed=[(2, 0)]))
        self.assertTrue(reaches((4, 0), opened=[(2, 0)]))
        self.assertFalse(reaches((4, 0), bystanders=[(2, 0)]))
        self.assertTrue(reaches((4, 0), bystanders=[(5, 0)]))
        self.assertTrue(reaches((3, 0), (4, 0)))
        self.assertTrue(reaches((4, 0), unseen=[(2, 0)]))
        # A line to (3, 1) passes (1, 0) and (2, 1), and slants between them around (2, 0) and (1, 1).
        self.assertFalse(reaches((3, 1), walls=[(2, 1)]))
        self.assertTrue(reaches((3, 1), walls=[(2, 0)]))
        self.assertTrue(reaches((3, 1), walls=[(1, 1)]))
        self.assertFalse(reaches((3, 1), walls=[(2, 0), (1, 1)]))
        with self.assertRaises(ValueError):
            turn, foe = self.firing_range([(4, 0)])
            turn.flight_reaches((0, 0, 0), foe)

    def test_aims_beside_a_foe_when_a_corner_stops_the_direct_line(self):
        turn, foe = self.firing_range([(4, 2)])
        self.assertEqual(turn.clear_aim(foe, 5), (4, 2, 0))
        # The direct line begins (1, 1). Aiming at (5, 2) passes (1, 0), (2, 1), (3, 1) and (4, 2) instead.
        turn, foe = self.firing_range([(4, 2)], walls=[(1, 1)])
        self.assertFalse(turn.flight_reaches((4, 2, 0), foe))
        self.assertEqual(list(turn.flight((5, 2, 0))), [(1, 0, 0), (2, 1, 0), (3, 1, 0), (4, 2, 0), (5, 2, 0)])
        self.assertEqual(turn.clear_aim(foe, 5), (5, 2, 0))
        self.assertIsNone(turn.clear_aim(foe, 4), "The aimed cell has to be within reach")
        turn, foe = self.firing_range([(4, 0)], walls=[(2, 0), (2, 1)])
        self.assertIsNone(turn.clear_aim(foe, 5))

    def test_reflecting_device_requires_disclosed_clearance_for_the_shooters_body(self):
        def aim(terrain, target, body=((0, 0),), *, steps=6):
            def position(xy):
                return {"x": xy[0], "y": xy[1], "z": 0}

            cells = [{"key": str(at), "position": position(at), "wall": blocked, "stairs_up": False,
                      "stairs_down": False} for at, blocked in terrain.items()]
            actors = [{"id": "self", "name": "self", "position": position(at)} for at in body]
            actors.append({"id": "enemy", "name": "foe", "position": position(target)})
            view = {"self_target": "self", "visible_cells": cells, "visible_actors": actors,
                    "inventory": [{"id": "w", "name": "staff", "class": "wand", "quantity": 1, "identified": False}],
                    "interactions": {"inventory": [{"item": "w", "zappable": True, "device_activation": "direction"}]}}
            turn = Turn({"state": {"observation": view}, "readiness": {}})
            return turn.aim_device(turn.devices[0], turn.creatures[0], reflected_ray_range=steps)

        lane = {(x, 0): False for x in range(7)}
        self.assertIsNotNone(aim(lane, (2, 0)))
        self.assertIsNone(aim({**lane, (4, 0): True}, (2, 0)))
        self.assertIsNone(aim({(x, 0): False for x in range(4)}, (2, 0)))
        self.assertIsNone(aim({**lane, (5, 0): True}, (3, 0), body=((0, 0), (1, 0), (2, 0))))
        diagonal = {(x, y): False for x in range(5) for y in range(5)}
        self.assertIsNotNone(aim(diagonal, (2, 2)))
        self.assertIsNone(aim({**diagonal, (3, 4): True}, (2, 2)))
        self.assertIsNone(aim(lane, (5, 0), steps=4))
        with self.assertRaises(ValueError):
            aim(lane, (2, 0), steps=0)

    def test_training_balances_require_the_build_seen_in_the_overview(self):
        from tor_client_bot import Session, TrainingRefused

        def page(epoch, entries):
            basis = {"actor": 1, "stream": "s", "branch": "b", "reset": "0", "build_epoch": str(epoch)}
            return {"status": "confirmed", "page": {"basis": basis, "next": None, "entries": entries}}

        overview = [{"value": {"locked": False, "points": {"unspent": "1"}, "starting_skills": []}}]
        transport = Mock()
        transport.advancement.side_effect = [page(4, overview), page(5, []), page(5, overview), page(5, [])]
        training = Session(transport).training
        training.overview()
        with self.assertRaises(TrainingRefused) as refusal:
            training.pools()
        self.assertTrue(refusal.exception.result.stale)
        self.assertEqual(refusal.exception.operation, "balances")
        self.assertEqual(training.pools(), ())
        self.assertEqual([call.args for call in transport.advancement.call_args_list],
                         [("overview",), ("balances",), ("overview",), ("balances",)])

    def test_training_preview_rejects_old_choices_after_a_new_overview(self):
        from tor_client_bot import PointPool, Session, TrainingKind, TrainingOption, TrainingRefused

        transport = Mock()
        basis = {"actor": 1, "stream": "s", "branch": "b", "reset": "0", "build_epoch": "5"}
        overview = {"locked": False, "points": {"unspent": "1"}, "starting_skills": []}
        transport.advancement.return_value = {"status": "confirmed", "page": {
            "basis": basis, "next": None, "entries": [{"value": overview}]}}
        training = Session(transport).training
        training.overview()
        old = (1, "b", "s", 0, 4)
        kind = TrainingKind.TALENT
        pool = PointPool(2, "advancement", "Advancement", 1, (kind,), old)
        talent = TrainingOption(kind, "strike", "Strike", (), old)
        with self.assertRaises(TrainingRefused) as refusal:
            training.preview(pool, talent)
        self.assertTrue(refusal.exception.result.stale)
        self.assertEqual(refusal.exception.operation, "preview")
        transport.advancement.assert_called_once_with("overview")

    def test_rejected_training_preview_reopens_before_another_selection(self):
        from tor_client_bot import Session, TrainingKind, TrainingRefused
        basis = {"actor": 1, "stream": "s", "branch": "b", "reset": "0", "build_epoch": "4"}
        def page(value):
            return {"status": "confirmed", "page": {"basis": basis, "next": None, "entries": [{"value": value}]}}
        overview = page({"locked": False, "points": {"unspent": "1"}, "starting_skills": []})
        transport = Mock()
        transport.advancement.side_effect = [
            overview, page({"owner": "1", "pool": {"id": "xp", "name": "XP"}, "unspent": 1, "allowed": ["talent"]}),
            page({"name": "Strike", "selection": {"talent": "strike"}, "form_choices": []}),
            {"status": "rejected", "code": "invalid_purchase"}, overview,
            page({"health": {"current": "8", "maximum": "9", "dead": False}}),
        ]
        training = Session(transport).training
        pool, = training.pools()
        choice, = training.options(TrainingKind.TALENT)
        with self.assertRaises(TrainingRefused):
            training.preview(pool, choice)
        self.assertFalse(training.preview(pool, choice).would_die)
        self.assertEqual(transport.advancement.call_args_list[-2].args, ("overview",))

    def test_result_recognizes_local_and_server_stale_contexts(self):
        from tor_client_bot import Result
        for status, code, expected in [
            ("stale_observation", None, True), ("rejected", "stale_context", True),
            ("rejected", "invalid_target", False), ("unknown_outcome", None, False),
        ]:
            result = Result.from_reply({"status": status, "code": code})
            self.assertEqual(result.stale, expected)

    def test_device_offers_preserve_hidden_charges_and_bind_the_aim_to_its_observation(self):
        from tor_client_bot import Zap, describe_action

        wand = {"id": "device", "name": "ash wand", "identified": False, "quantity": 1, "class": "wand"}
        target = {"key": "east", "position": {"x": 1, "y": 0, "z": 0}, "wall": False,
                  "stairs_up": False, "stairs_down": False}
        offer = {"item": "device", "zappable": True, "device_activation": "direction", "charges": None}
        enemy = {"id": "foe", "name": "serpent", "position": target["position"]}
        view = {"inventory": [wand], "visible_cells": [target], "interactions": {"inventory": [offer]},
                "visible_actors": [enemy], "self_target": "player"}
        snap, transport = Mock(), Mock()
        snap.data.return_value = {"state": {"observation": view}, "readiness": {}}
        transport.act.return_value = {"status": "confirmed"}
        old = attached(transport, snap)
        new = attached(transport, snap)
        device, = new.devices
        self.assertIs(device.item, new.inventory[0])
        self.assertIsNone(device.item.identity)
        self.assertIsNone(device.charges)
        with self.assertRaises(ValueError):
            Zap(device, None)
        current = new.cell_at((1, 0, 0))
        self.assertIs(new.submit(Zap(old.devices[0], current)).status, Outcome.STALE)
        self.assertIs(new.submit(Zap(device, old.cell_at((1, 0, 0)))).status, Outcome.STALE)
        transport.act.assert_not_called()
        action = Zap(device, current)
        self.assertEqual(new.aim_device(device, new.creatures[0]), action)
        self.assertIsNone(new.aim_device(device, old.creatures[0]))
        expected = {"type": "zap", "item": "device", "aim": {"kind": "cell", "offset": [1, 0, 0]}}
        self.assertEqual(describe_action(action), expected)
        self.assertIs(new.submit(action).status, Outcome.CONFIRMED)
        transport.act.assert_called_once_with(expected, snap)
        offer.update(device_activation="self_target", charges="0")
        self_only = attached(transport, snap).devices[0]
        self.assertEqual(self_only.charges, 0)
        self.assertEqual(describe_action(Zap(self_only, None))["aim"], {"kind": "self_target"})
        with self.assertRaises(ValueError):
            Zap(self_only, Direction.EAST)
        offer.update(device_activation="direction_or_self", charges="2")
        flexible = attached(transport, snap).devices[0]
        self.assertEqual(describe_action(Zap(flexible, Direction.EAST))["aim"],
                         {"kind": "direction", "direction": "east"})
        self.assertEqual(describe_action(Zap(flexible, None))["aim"], {"kind": "self_target"})

    def test_wait_for_decision_skips_a_prompt_while_its_answer_is_queued(self):
        from tor_client_bot import Session

        def snapshot(choice, admission):
            snap = Mock()
            snap.data.return_value = {
                "readiness": {"admission": admission},
                "state": {"observation": {"tick": 100, "ready": False, "inventory": [], "interactions": {
                    "identification": {"choice": choice, "items": []},
                }}},
            }
            return snap

        transport = Mock()
        transport.observe.side_effect = [snapshot("answered", False), snapshot("next", True)]
        turn = Session(transport).wait_for_decision()
        self.assertEqual(turn.identification.choice, "next")
        self.assertTrue(turn.needs_identification)

    def test_repeatable_cells_have_the_same_keys_in_two_games_with_different_server_keys(self):
        from tor_client_bot import Session

        def play(server_key, *, repeatable, reverse=False):
            """Keys by square for a view of squares 0 to 2, then of 1 to 3 after one step east."""
            pictures = []
            for origin in (0, 1):
                cells = [{"key": server_key(square), "position": {"x": square - origin, "y": 0, "z": 0}}
                         for square in range(origin, origin + 3)]
                pictures.append(Mock(**{"data.return_value": {"readiness": {}, "state": {"observation": {
                    "visible_cells": cells[::-1] if reverse else cells}}}}))
            transport = Mock()
            transport.observe.side_effect = pictures
            game = Session(transport, repeatable_cells=repeatable)
            return [{origin + cell.offset[0]: cell.key for cell in game.observe().visible_cells} for origin in (0, 1)]

        first, second = play("a{}".format, repeatable=True)
        self.assertEqual([first, second], play("z{}".format, repeatable=True, reverse=True))
        self.assertEqual({square: first[square] for square in (1, 2)}, {square: second[square] for square in (1, 2)})
        self.assertEqual(len(set({**first, **second}.values())), 4)
        # Without the option the server's own keys stand.
        self.assertEqual(play(str, repeatable=False), [{0: "0", 1: "1", 2: "2"}, {1: "1", 2: "2", 3: "3"}])

    def test_repeatable_cells_do_not_depend_on_pictures_passed_over_while_waiting(self):
        from tor_client_bot import Session

        def play(*pictures):
            """Keys of the squares in each decision, where a picture is whether the player may act and what they see."""
            transport = Mock()
            transport.observe.side_effect = [
                Mock(**{"data.return_value": {"readiness": {"admission": can_act}, "state": {"observation": {
                    "ready": can_act, "tick": str(tick), "visible_cells": [
                        {"key": f"s{square}", "position": {"x": square, "y": 0, "z": 0}} for square in squares]}}}})
                for tick, (can_act, squares) in enumerate(pictures)]
            game = Session(transport, repeatable_cells=True)
            with patch("tor_client_bot.game.time.sleep"):
                return [{cell.offset[0]: cell.key for cell in game.wait_for_decision().visible_cells}
                        for _ in range(sum(can_act for can_act, _ in pictures))]

        start, arrival = (True, (0, 1)), (True, (2, 3, 4))
        expected = play(start, arrival)
        self.assertEqual(len({key for keys in expected for key in keys.values()}), 5)
        self.assertEqual(play(start, (False, (4,)), arrival), expected)
        self.assertEqual(play(start, (False, (9,)), (False, (3, 4)), arrival), expected)

    def test_readiness_timeout_retains_the_last_observed_turn(self):
        from tor_client_bot import ReadinessTimeout, Session

        transport = Mock()
        transport.observe.return_value.data.return_value = {
            "state": {"observation": {"ready": False, "tick": "17"}},
            "readiness": {"admission": False},
        }
        with self.assertRaises(ReadinessTimeout) as caught:
            Session(transport).wait_for_decision(timeout=0)
        self.assertIsInstance(caught.exception, TimeoutError)
        self.assertEqual(caught.exception.turn.tick, 17)
        self.assertFalse(caught.exception.turn.can_act)

    def test_unknown_result_keeps_its_request_id_without_claiming_admission(self):
        from tor_client_bot import Result
        result = Result.from_reply({"status": "unknown_outcome", "request_id": "lost-reply"})
        self.assertIs(result.status, Outcome.UNKNOWN)
        self.assertEqual(result.request_id, "lost-reply")
        self.assertIsNone(result.activity)
        self.assertIsNone(Result.from_reply({"status": "unknown_outcome"}).request_id)

    def test_command_receipt_preserves_exact_id_and_admitted_phase_without_sending_an_action(self):
        from tor_client_bot import ActivityPhase, Session

        connection = Mock()
        connection.command_receipt.return_value = {
            "status": "confirmed", "request_id": "original-move",
            "receipt": {"type": "admitted", "actor": "1", "branch": "earlier-branch",
                        "entry_id": "entry-42", "intention": "intention-9", "phase": "resolved"},
        }
        receipt = Session(connection).command_receipt("original-move")
        self.assertIs(receipt.status, Outcome.CONFIRMED)
        self.assertEqual(receipt.request_id, "original-move")
        self.assertEqual(receipt.intention, "intention-9")
        self.assertEqual(receipt.activity.branch, "earlier-branch")
        self.assertIs(receipt.activity.phase, ActivityPhase.RESOLVED)
        connection.command_receipt.assert_called_once_with("original-move")
        connection.act.assert_not_called()

    def test_command_receipt_distinguishes_absence_and_lookup_failure(self):
        from tor_client_bot import Session

        connection = Mock()
        failure = RuntimeError("Command receipt lookup was interrupted")
        connection.command_receipt.side_effect = [None, failure]
        game = Session(connection)
        self.assertIsNone(game.command_receipt("not-found"))
        with self.assertRaises(RuntimeError) as raised:
            game.command_receipt("lost-query")
        self.assertIs(raised.exception, failure)
        connection.act.assert_not_called()

    def test_readiness_timeout_reports_the_scoped_server_notice(self):
        from tor_client_bot import ReadinessTimeout, Turn
        notice = {"code": "storage_failure", "message": "Could not commit the game journal"}
        turn = Turn({"state": {"observation": {"tick": 17}}, "readiness": {},
                     "server_notice": notice})
        timeout = ReadinessTimeout(Turn.replay(turn.recording()))
        self.assertIn("storage_failure", str(timeout))
        self.assertIn(notice["message"], str(timeout))
        self.assertEqual(timeout.turn.server_notice.code, "storage_failure")

    def test_optional_stalled_decision_preserves_receipt_and_continues_the_same_iterator(self):
        from tor_client_bot import ActivityPhase, ReadinessTimeout, Session, Wait

        receipt = {"actor": 1, "branch": "game", "intention": "down", "phase": "queued"}
        transport = Mock()
        transport.act.return_value = {"status": "confirmed", "receipt": {"type": "admitted", **receipt}}
        def frame(ready, phase):
            return Turn({"state": {"observation": {"tick": 17, "ready": ready}},
                         "readiness": {"admission": ready}, "intentions": [dict(receipt, phase=phase)]},
                        connection=transport, snapshot=Mock())
        first, blocked, following = frame(True, "queued"), frame(False, "queued"), frame(True, "cancelled")
        session = Session(Mock())
        session.wait_for_decision = Mock(side_effect=[first, ReadinessTimeout(blocked), following])
        decisions = session.decisions(include_stalls=True)
        initial = next(decisions)
        initial.turn.submit(Wait())
        stall = next(decisions)
        self.assertTrue(stall.stalled)
        self.assertIs(stall.turn, blocked)
        self.assertIs(stall.previous_phase, ActivityPhase.QUEUED)
        self.assertFalse(next(decisions).stalled)

    def test_recording_retains_the_disclosed_reason_only_for_the_matching_failure(self):
        from tor_client_bot import ActivityPhase
        rows = [dict(actor=1, branch="game", intention=str(index), phase=phase)
                for index, phase in enumerate(("failed", "resolved", "failed"))]
        picture = {"state": {"observation": {"tick": 17}}, "readiness": {}, "finished_intentions": rows}
        legacy = Turn(picture)
        self.assertTrue(all(activity.failure is None for activity in legacy.finished_activities))
        picture["intention_failures"] = {"2": "unfunded"}
        replay = Turn.replay(Turn(picture).recording())
        self.assertEqual([(a.intention, a.phase, a.failure) for a in replay.finished_activities],
                         [("0", ActivityPhase.FAILED, None), ("1", ActivityPhase.RESOLVED, None),
                          ("2", ActivityPhase.FAILED, "unfunded")])

    def test_rollback_exposes_the_attempted_action(self):
        from tor_client_bot.models import Activity
        row = {"actor": "1", "branch": "branch", "intention": "2", "phase": "failed"}
        result = Activity.from_row(row, {"rolled_back": "read"})
        self.assertEqual((result.failure, result.failed_action), ("rolled_back", "read"))

    def test_identification_accepts_only_items_from_its_own_offer(self):
        from dataclasses import replace
        from tor_client_bot import Identification, Item

        item = Item("carried", "scroll", None, 1, (), "scroll")
        prompt = Identification("choose", (item,))
        self.assertIs(prompt.select(item).item, item)
        self.assertIsNone(prompt.select(None).item)
        with self.assertRaises(ValueError):
            prompt.select(replace(item))

    def test_decision_iterator_carries_the_previous_receipt_into_the_terminal_picture(self):
        from tor_client_bot import ActivityPhase, Session, Wait
        transport = Mock()
        receipt = dict(actor=1, branch="game", intention="7", phase="queued")
        transport.act.return_value = {"status": "confirmed", "receipt": {"type": "admitted", **receipt}}
        def snapshot(terminal):
            snap = Mock()
            snap.data.return_value = {
                "readiness": {"admission": True}, "state": {"observation": {
                    "ready": True, "combat": {"terminal": terminal}, "tick": 0}},
                "finished_intentions": [dict(receipt, phase="resolved")] if terminal else [],
            }
            return snap
        transport.observe.side_effect = [snapshot(False), snapshot(True)]
        decisions = Session(transport).decisions()
        first = next(decisions)
        self.assertIsNone(first.previous)
        result = first.turn.submit(Wait())
        last = next(decisions)
        self.assertIs(last.previous, result)
        self.assertIs(last.previous_phase, ActivityPhase.RESOLVED)
        self.assertTrue(last.turn.terminal)
        with self.assertRaises(StopIteration):
            next(decisions)

    def test_decline_from_an_earlier_prompt_cannot_answer_a_fresh_prompt(self):
        snap = Mock()
        snap.data.return_value = {"state": {"observation": {
            "inventory": [], "interactions": {"identification": {"choice": "offer", "items": []}},
        }}, "readiness": {}}
        session = Mock()
        session.act.return_value = {"status": "confirmed"}
        first = attached(session, snap)
        current = attached(session, snap)
        self.assertIs(current.submit(first.identification.select(None)).status, Outcome.STALE)
        session.act.assert_not_called()
        self.assertIs(current.submit(current.identification.select(None)).status, Outcome.CONFIRMED)

    def test_condition_query_distinguishes_active_expired_and_protected(self):
        def condition(identity, phase, remaining):
            return {"condition": {"id": identity, "name": identity}, "phase": phase,
                    "remaining_ticks": remaining}
        rows = [condition("timed", "active", "2"), condition("persistent", "active", None),
                condition("expired", "active", "0"), condition("protected", "protection", "3")]
        view = {"combat": {"own_stats": {"conditions": rows}}}
        turn = Turn({"state": {"observation": view}, "readiness": {}})
        self.assertTrue(turn.has_condition("timed"))
        self.assertTrue(turn.has_condition("persistent"))
        for key in ("expired", "protected", "undisclosed"):
            self.assertFalse(turn.has_condition(key))

    def test_action_description_uses_player_visible_operands(self):
        from tor_client_bot import Wait, describe_action

        session, snapshot = Mock(), Mock()
        snapshot.data.return_value = {"state": {"observation": {}}, "readiness": {"admission": True}}
        session.act.return_value = {"status": "confirmed"}
        turn = attached(session, snapshot)
        for action, expected in [(Move(Direction.DOWN), {"type": "move", "direction": "down"}),
                                 (Wait(), {"type": "wait"})]:
            with self.subTest(action=action):
                self.assertEqual(describe_action(action), expected)
                self.assertIs(turn.submit(action).status, Outcome.CONFIRMED)
                session.act.assert_called_with(expected, snapshot)

    def test_journal_interprets_incoming_abilities_without_inventing_a_hidden_caster(self):
        from tor_client_bot import AbilityOutcome, CombatJournal

        rows = [
            {"type": "unseen_ability", "target": "me", "caster": None, "outcome": "miss"},
            {
                "type": "ability",
                "target": "me",
                "caster": "foe",
                "ability": {"id": "sting"},
                "outcome": "applied",
                "strike": 0,
            },
            {"type": "anonymous_ability", "target": None, "caster": None, "outcome": "unaffected"},
            {"type": "ability", "target": "me", "caster": "me", "outcome": "applied"},
        ]
        data = {
            "state": {"observation": {"self_target": "me"}},
            "readiness": {},
            "stream": "one",
            "combat_updates": [{"cursor": {"sequence": "1"}, "events": rows}],
        }
        journal = CombatJournal()
        report = journal.read(Turn(data))
        unseen, sting = report.incoming
        self.assertEqual(
            (unseen.unseen, unseen.caster, unseen.ability, unseen.outcome),
            (True, None, None, AbilityOutcome.MISS),
        )
        self.assertEqual(
            (sting.caster, sting.ability, sting.outcome), ("foe", "sting", AbilityOutcome.APPLIED)
        )
        self.assertEqual(journal.read(Turn(data)).incoming, ())
        self.assertEqual(journal.read(Turn({**data, "stream": "two"})).incoming, report.incoming)

    def test_outgoing_abilities_preserve_disclosure_order_and_journal_cursor(self):
        from tor_client_bot import AbilityOutcome, CombatJournal

        rows = [
            {"type": "ability", "caster": "me", "target": "troll", "ability": {"id": "polymorph"},
             "outcome": "unaffected", "strike": 0},
            {"type": "anonymous_ability", "caster": "me", "target": None, "outcome": "miss"},
            {"type": "ability", "caster": "me", "target": "me", "ability": {"id": "mend"}, "outcome": "applied"},
            {"type": "unseen_ability", "target": "me", "outcome": "miss"},
            {"type": "ability", "caster": "other", "target": "troll", "outcome": "applied"},
        ]
        data = {"state": {"observation": {"self_target": "me"}}, "readiness": {}, "stream": "one",
                "combat_updates": [{"cursor": {"sequence": "1"}, "events": rows}]}
        journal = CombatJournal()
        effects = journal.read(Turn(data)).outgoing
        self.assertEqual([(e.target, e.ability, e.outcome, e.strike) for e in effects], [
            ("troll", "polymorph", AbilityOutcome.UNAFFECTED, 0), (None, None, AbilityOutcome.MISS, None),
            ("me", "mend", AbilityOutcome.APPLIED, None),
        ])
        self.assertEqual(journal.read(Turn(data)).outgoing, ())
        self.assertEqual(CombatJournal().read(Turn({**data, "state": {"observation": {}}})).outgoing, ())

    def test_activity_lookup_tracks_phase_only_for_receipts_from_same_actor_and_branch(self):
        from tor_client_bot import ActivityPhase, Result

        row = dict(actor=1, branch="main", intention="7", entry_id="initial", phase="queued")
        result = Result.from_reply({"status": "confirmed", "receipt": {"type": "admitted", **row}})
        self.assertIs(result.activity.phase, ActivityPhase.QUEUED)

        def observe(active=(), finished=()):
            return Turn(
                {
                    "state": {"observation": {}},
                    "readiness": {},
                    "intentions": active,
                    "finished_intentions": finished,
                }
            )

        paused = observe([dict(row, phase="paused")])
        self.assertIs(paused.outcome_of(result), ActivityPhase.PAUSED)
        final = observe(finished=[dict(row, phase="resolved", entry_id="later")])
        self.assertIs(Turn.replay(final.recording()).outcome_of(result), ActivityPhase.RESOLVED)
        failed = Turn({"state": {"observation": {}}, "readiness": {},
                       "finished_intentions": [dict(row, phase="failed")],
                       "intention_failures": {"7": {"rolled_back": "read"}}})
        activity = failed.activity_for(result)
        self.assertEqual((activity.phase, activity.failure, activity.failed_action),
                         (ActivityPhase.FAILED, "rolled_back", "read"))
        wire = Result.from_reply({"status": "confirmed", "receipt": {
            "type": "admitted", **row, "actor": "1"}})
        self.assertEqual(wire.activity.actor, 1)
        self.assertIs(final.outcome_of(wire), ActivityPhase.RESOLVED)
        for other in (dict(row, branch="other"), dict(row, actor=2)):
            self.assertIsNone(observe([other]).outcome_of(result))
        self.assertIsNone(observe().outcome_of(result))
        refused = Result.from_reply({"status": "rejected", "code": "unavailable", "message": "busy"})
        self.assertEqual(refused.code, "unavailable")
        self.assertIsNone(paused.outcome_of(refused))

    def test_decision_uses_relative_origin_and_submits_with_original_attachment(self):
        session = Mock()
        snapshot = session.observe()
        cells = [
            {
                "key": str(x),
                "position": {"x": x, "y": 0, "z": 0},
                "stairs_down": x == 0,
                "stairs_up": False,
                "wall": False,
            }
            for x in (1, 0)
        ]
        snapshot.data.return_value = {
            "state": {
                "observation": {
                    "ready": True,
                    "visible_cells": cells,
                    "combat": {"hp": "7", "max_hp": "12", "terminal": False},
                }
            },
            "readiness": {"admission": True, "resume": [], "cancel": []},
        }
        session.act.return_value = {"status": "confirmed", "receipt": {"intention": "12"}}
        turn = attached(session, snapshot)
        self.assertEqual((turn.health.current, turn.health.maximum), (7, 12))
        self.assertTrue(turn.cell.stairs_down)
        self.assertTrue(turn.can_act)
        action = Move(Direction.DOWN)
        session.act.assert_not_called()
        result = turn.submit(action)
        self.assertEqual(result.status, Outcome.CONFIRMED)
        self.assertEqual(result.intention, "12")
        session.act.assert_called_once_with({"type": "move", "direction": "down"}, snapshot)
        snapshot.data.assert_called_once_with()

    def test_groups_body_cells_and_distinguishes_undisclosed_from_nonhostile(self):
        def body(target, x):
            return {"id": target, "name": target, "position": {"x": x, "y": 0, "z": 0}}

        view = {
            "self_target": "self",
            "visible_actors": [body("self", 0), body("ogre", 3), body("ogre", 2), body("shade", 1)],
            "combat": {
                "actors": [{"actor": "ogre", "hostile": True, "allied": False, "injury": "wounded"}]
            },
        }
        snapshot = Mock()
        snapshot.data.return_value = {"state": {"observation": view}, "readiness": {}}
        turn = attached(Mock(), snapshot)
        ogre, shade = turn.creatures
        self.assertEqual(turn.hostiles, (ogre,))
        self.assertEqual((ogre.distance, ogre.injury, len(ogre.cells)), (2, "wounded", 2))
        self.assertIsNone(shade.hostile)
        self.assertIsNone(shade.injury)

    def test_item_offers_join_by_target_and_hide_unknown_identity(self):
        snap = Mock()
        carried = [
            {
                "id": "a",
                "name": "flask",
                "quantity": "3",
                "identity": "item.potion.unknown",
                "identified": False,
            },
            {
                "id": "b",
                "name": "ration",
                "quantity": "1",
                "identity": "item.food.ration",
                "identified": True,
            },
        ]
        view = {
            "inventory": carried,
            "interactions": {
                "inventory": [{"item": "b", "edible": True}, {"item": "a", "drinkable": True}]
            },
        }
        snap.data.return_value = {"state": {"observation": view}, "readiness": {}}
        session = Mock()
        turn = attached(session, snap)
        flask, food = turn.inventory
        self.assertEqual((flask.identity, flask.quantity, flask.uses), (None, 3, (ItemUse.DRINK,)))
        with self.assertRaises(ValueError):
            UseItem(flask, ItemUse.EAT)
        session.act.return_value = {"status": "rejected", "message": "out of reach"}
        result = turn.submit(UseItem(food, ItemUse.EAT))
        self.assertEqual((result.status, result.reason), (Outcome.REJECTED, "out of reach"))
        session.act.assert_called_once_with({"type": "eat", "item": "b"}, snap)

    def test_horizontal_move_rejects_an_overhang_at_head_height(self):
        def position(x, z):
            return {"x": x, "y": 0, "z": z}

        cells = [
            {
                "key": f"{x}-{z}",
                "position": position(x, z),
                "wall": x == z == 1,
                "stairs_up": False,
                "stairs_down": False,
            }
            for x in (0, 1)
            for z in (0, 1)
        ]
        body = [{"id": "me", "name": "you", "position": position(0, z)} for z in (0, 1)]
        turn = Turn(
            {
                "state": {
                    "observation": {"visible_cells": cells, "visible_actors": body, "self_target": "me"}
                },
                "readiness": {},
            }
        )
        self.assertIsNone(turn.step(Direction.EAST))

    def test_uses_the_reachable_part_of_a_door_that_spans_two_heights(self):
        rows = [
            {
                "key": str(z),
                "position": {"x": -1, "y": 0, "z": z},
                "wall": False,
                "stairs_up": False,
                "stairs_down": False,
                "door": {"id": "entrance", "open": False, "reachable": z == 0},
            }
            for z in (0, 1)
        ]
        view = {
            "self_target": "me",
            "visible_cells": rows,
            "visible_actors": [{"id": "me", "position": {"x": 0, "y": 0, "z": 1}}],
        }
        turn = Turn({"state": {"observation": view}, "readiness": {}})
        self.assertEqual(turn.step(Direction.WEST), OpenDoor(turn.visible_cells[0].door))
        self.assertIs(turn.visible_cells[0].door, turn.visible_cells[1].door)
        # A different unreachable door has its own reachability.
        rows[1]["door"]["id"] = "other"
        self.assertIsNone(Turn({"state": {"observation": view}, "readiness": {}}).step(Direction.WEST))
        rows[1]["door"] = None
        rows[0]["door"] = None
        rows[0]["wall"] = True
        self.assertIsNone(Turn({"state": {"observation": view}, "readiness": {}}).step(Direction.WEST))

    def test_route_starts_from_the_live_destination_when_the_origin_has_two_views(self):
        cells = [{"key": key, "position": {"x": x, "y": 0, "z": 0}, "wall": False,
                  "stairs_up": False, "stairs_down": False}
                 for x, key in ((0, "home"), (1, "east"), (5, "home"), (6, "other"))]
        turn = Turn({"state": {"observation": {"visible_cells": cells, "visible_actors": [],
                                               "ground_items": [], "interactions": {}}}, "readiness": {}})
        memory = FloorMap()
        memory.observe(turn)
        self.assertIsNone(memory.toward(turn, {"other"}, max_steps=1))
        self.assertEqual(memory.toward(turn, {"east"}, max_steps=1), Move(Direction.EAST))
        self.assertIsNone(memory.toward(turn, {"other"}, avoid={"east"}))

    def test_navigation_opens_reachable_door_and_never_cuts_unknown_corner(self):
        def tile(key, x, y, door=None):
            return {
                "key": key,
                "position": {"x": x, "y": y, "z": 0},
                "wall": False,
                "stairs_up": False,
                "stairs_down": False,
                "door": door,
            }

        snap = Mock()
        door = {"id": "oak", "open": False, "reachable": True}
        view = {
            "visible_cells": [tile("home", 0, 0), tile("exit", 1, 0, door), tile("corner", 1, 1)],
            "visible_actors": [],
            "self_target": "me",
        }
        snap.data.return_value = {"state": {"observation": view}, "readiness": {}}
        turn = attached(Mock(), snap)
        memory = FloorMap()
        memory.observe(turn)
        first = memory.toward(turn, {"exit"})
        self.assertIsInstance(first, OpenDoor)
        self.assertEqual(first.door.target, "oak")
        self.assertIsNone(memory.toward(turn, {"corner"}, max_steps=1))
        self.assertEqual(memory.toward(turn, {"corner"}, max_steps=2), first)
        self.assertIsNone(memory.toward(turn, {"exit"}, max_steps=0))
        for prefer_safe in (True, False):
            self.assertIsNone(memory.toward(turn, {"corner"}, avoid={"exit"}, prefer_safe=prefer_safe))
        self.assertIsNone(turn.step(Direction.SOUTH_EAST))
        self.assertIsNone(turn.health)
        self.assertEqual(memory.visited, {"home"})

    def test_projectile_options_page_past_empty_matches_and_retain_exact_launcher(self):
        snap, session = Mock(), Mock()
        view = {
            "visible_actors": [{"id": "foe", "name": "kobold", "position": {"x": 2, "y": 0, "z": 0}}],
            "self_target": "me",
            "visible_cells": [],
            "inventory": [],
            "combat": {
                "actors": [{"actor": "foe", "hostile": True}],
                "own_stats": {
                    "abilities": [
                        {
                            "id": "shoot",
                            "name": "Shoot",
                            "target_kind": "directional_projectile",
                            "basic_attack": False,
                            "reach": {"kind": "projectile"},
                            "cost": None,
                            "cooldown_remaining": "0",
                        }
                    ]
                },
            },
        }
        for x in range(3):
            view["visible_cells"].append(
                {
                    "key": str(x),
                    "position": {"x": x, "y": 0, "z": 0},
                    "stairs_down": False,
                    "stairs_up": False,
                    "wall": False,
                }
            )
        for height in (1, 3):
            position = {"x": 2, "y": 0, "z": height}
            view["visible_actors"].append({"id": "foe", "name": "kobold", "position": position})
            view["visible_cells"].append(
                {**view["visible_cells"][-1], "key": f"upper-{height}", "position": position}
            )
        for key in ("bow", "arrow", "scroll"):
            view["inventory"].append(
                {"id": key, "name": key, "quantity": "1", "identity": key, "identified": True}
            )
        view["known_item_uses"] = [
            {"item": "bow", "launch_range": {"short_cells": 1, "long_cells": 2}},
            {"item": "scroll", "identifies": ["ring", "wand"]},
        ]
        snap.data.return_value = {"state": {"observation": view}, "readiness": {}}
        launcher = {"item": "bow", "socket": 3}
        session.projectile_choices.side_effect = [
            {"choices": [], "next_offset": 8},
            {"choices": [{"kind": "launcher", "launcher": launcher}], "next_offset": None},
            {"choices": [{"kind": "ammunition", "item": "arrow"}], "next_offset": None},
        ]
        turn = attached(session, snap)
        shot, upper = turn.ranged_attacks(max_distance=2)
        self.assertEqual((shot.range.short_cells, shot.range.long_cells), (1, 2))
        self.assertEqual(turn.inventory[-1].identifies, ("ring", "wand"))
        replay = Turn.replay(turn.recording())
        self.assertEqual(tuple(replay.ranged_attacks()), (shot, upper))
        self.assertEqual(tuple(replay.ranged_attacks(max_distance=1)), ())
        self.assertEqual(tuple(replay.ranged_attacks(max_distance=2)), (shot, upper))
        import json
        mixed = json.loads(turn.recording())
        mixed["state"]["observation"]["visible_actors"].append(
            {"id": "friend", "name": "bystander", "position": {"x": 1, "y": 0, "z": 0}}
        )
        mixed_turn = Turn(mixed)
        self.assertEqual({s.target.target for s in mixed_turn.ranged_attacks()}, {"foe", "friend"})
        self.assertEqual(tuple(mixed_turn.ranged_attacks(hostile_only=True)), (shot, upper))
        self.assertIs(shot.target, upper.target)
        self.assertEqual(upper.offset, (2, 0, 1))
        self.assertEqual(session.projectile_choices.call_count, 3)
        self.assertEqual(
            (shot.target.name, shot.launcher.name, shot.projectile.name), ("kobold", "bow", "arrow")
        )
        session.act.return_value = {"status": "confirmed"}
        turn.submit(shot)
        command, source = session.act.call_args.args
        self.assertIs(source, snap)
        self.assertEqual(
            command["invocation"]["aim"],
            {
                "kind": "cell_projectile",
                "offset": [2, 0, 0],
                "delivery": {"kind": "launch", "launcher": launcher, "ammunition": "arrow"},
            },
        )

    def test_policy_eats_an_offered_item_when_hungry(self):
        from rogue_player import Adventurer

        snap = Mock()
        view = {
            "ready": True,
            "self_target": "me",
            "visible_actors": [],
            "combat": {
                "hp": "8",
                "max_hp": "8",
                "terminal": False,
                "actors": [],
                "own_stats": {"nutrition": {"hunger": "hungry"}},
            },
            "visible_cells": [
                {
                    "key": "home",
                    "position": {"x": 0, "y": 0, "z": 0},
                    "stairs_up": False,
                    "stairs_down": False,
                    "wall": False,
                }
            ],
            "interactions": {"inventory": [{"item": "food", "edible": True}]},
            "tick": "100",
            "inventory": [
                {
                    "id": "food",
                    "name": "ration",
                    "identity": "item.food.ration",
                    "identified": True,
                    "quantity": "2",
                }
            ],
        }
        snap.data.return_value = {
            "state": {"observation": view},
            "readiness": {"admission": True, "resume": [], "cancel": []},
        }
        turn = attached(Mock(), snap)
        player = Adventurer(26, "relic")
        player.observe(turn)
        action, reason = player.choose(turn)
        self.assertEqual((action, reason), (UseItem(turn.inventory[0], ItemUse.EAT), "eat"))

    def test_action_from_another_snapshot_cannot_retarget_an_identical_item(self):
        session, snap = Mock(), Mock()
        item = {"id": "same-token", "identity": "food", "identified": True, "name": "meal", "quantity": "1"}
        view = {
            "inventory": [item],
            "interactions": {"inventory": [{"item": "same-token", "edible": True}]},
        }
        snap.data.return_value = {"state": {"observation": view}, "readiness": {}}
        first, second = attached(session, snap), attached(session, snap)
        result = second.submit(UseItem(first.inventory[0], ItemUse.EAT))
        self.assertIs(result.status, Outcome.STALE)
        session.act.assert_not_called()

    def test_chart_coordinates_remain_in_the_original_component(self):
        from tor_client_bot import ChartKind

        session, snap = Mock(), Mock()
        snap.data.return_value = {
            "state": {
                "observation": {
                    "charts": [{"kind": "mapping", "chart": "token", "acquired_at": "120"},
                               {"kind": "monsters", "chart": None, "acquired_at": None}]
                }
            },
            "readiness": {},
        }
        session.chart.return_value = {
            "mode": "historical",
            "acquired_at": "120",
            "components": [{"component": "4", "alignment": "aligned"}],
            "rows": [
                {
                    "component": "4",
                    "position": ["5", "-1", "0"],
                    "mark": {"kind": "mapping", "fact": {"kind": "secret_door"}},
                }
            ],
        }
        turn = attached(session, snap)
        self.assertEqual(turn.available_charts, (ChartKind.MAPPING,))
        self.assertEqual([turn.chart_acquired_at(kind) for kind in (ChartKind.MAPPING, ChartKind.MONSTERS, ChartKind.FOOD)],
                         [120, None, None])
        session.chart.assert_not_called()
        chart = turn.chart(ChartKind.MAPPING)
        (mark,) = chart.marks
        self.assertEqual(
            (chart.acquired_at, mark.component, mark.position, mark.feature),
            (120, 4, (5, -1, 0), "secret_door"),
        )
        self.assertEqual(Turn.replay(turn.recording()).chart(ChartKind.MAPPING), turn.chart(ChartKind.MAPPING))
        session.chart.assert_called_once_with(snap, "mapping")

    def test_replay_runs_the_same_local_policy_without_a_connection(self):
        from tor_client_bot import Wait

        snap = Mock()
        view = {"ready": True, "combat": {"terminal": False, "hp": "4", "max_hp": "9"}}
        snap.data.return_value = {"state": {"observation": view}, "readiness": {"admission": True}}
        live = attached(Mock(), snap)
        replay = Turn.replay(live.recording())
        self.assertEqual(replay.health, live.health)
        self.assertTrue(replay.can_act)
        with self.assertRaisesRegex(RuntimeError, "live player connection"):
            replay.submit(Wait())

    def test_training_reports_a_missing_confirmed_page(self):
        from unittest.mock import Mock
        from tor_client_bot import Session

        transport = Mock()
        transport.advancement.return_value = {"status": "confirmed", "page": None}
        with self.assertRaisesRegex(ValueError, "no page"):
            Session(transport).training.overview()

    def test_training_pages_and_one_use_purchase_confirmation(self):
        from tor_client_bot import Session, TrainingKind

        basis = {"actor": 1, "stream": "fixture", "branch": "a", "reset": "0", "build_epoch": "1"}

        def page(rows, successor=None):
            return {
                "status": "confirmed",
                "page": {"basis": basis, "next": successor, "entries": [{"value": row} for row in rows]},
            }

        overview = page([{"locked": False, "points": {"unspent": "1"}, "starting_skills": []}])
        balance = page(
            [
                {
                    "owner": "2",
                    "pool": {"id": "trained", "name": "Training"},
                    "unspent": 1,
                    "allowed": ["skill_rank"],
                }
            ]
        )
        catalog = page([{"name": "Defense", "selection": {"skill": "defense"}, "form_choices": []}])
        summary = page([{"health": {"current": "10", "maximum": "12", "dead": False}}])
        transport = Mock()
        transport.advancement.side_effect = [
            overview,
            balance,
            page([], 8),
            catalog,
            summary,
            overview,
            summary,
            {"status": "confirmed"},
        ]
        training = Session(transport).training
        (pool,) = training.pools()
        (choice,) = training.options(TrainingKind.SKILL)
        first = training.preview(pool, choice)
        self.assertEqual((pool.hit_die, first.resulting_health.current), (3, 10))
        training.overview()
        self.assertIs(training.confirm(first).status, Outcome.STALE)
        second = training.preview(pool, choice)
        self.assertIs(training.confirm(second).status, Outcome.CONFIRMED)
        self.assertIs(training.confirm(second).status, Outcome.STALE)
        self.assertEqual(
            [call.args[0] for call in transport.advancement.call_args_list],
            [
                "overview",
                "balances",
                "skills",
                "next",
                "purchase 3 trained skill defense",
                "overview",
                "purchase 3 trained skill defense",
                "confirm",
            ],
        )

    def test_result_save_behind_matches_only_save_behind_rejections(self):
        from tor_client_bot import Result

        self.assertTrue(Result.from_reply({"status": "rejected", "code": "save_behind", "message": "lagging"}).save_behind)
        self.assertFalse(Result.from_reply({"status": "rejected", "code": "stale_context"}).save_behind)
        self.assertFalse(Result.from_reply({"status": "confirmed", "receipt": {"intention": "1"}}).save_behind)

    def test_item_exposes_disclosed_nutrition_rate_delta_and_equipment_bonus(self):
        def field(fid, value):
            return {"id": fid, "value": {"value": value}}

        ring_dmg = {
            "id": "r1",
            "name": "ring of increase damage",
            "quantity": 1,
            "class": "ring",
            "identity": "item.ring.ring-increase-damage",
            "identified": True,
        }
        ring_prot = {
            "id": "r2",
            "name": "ring of protection",
            "quantity": 1,
            "class": "ring",
            "identity": "item.ring.ring-protection",
            "identified": True,
        }
        ring_unknown = {
            "id": "r3",
            "name": "opal ring",
            "quantity": 1,
            "class": "ring",
            "identified": False,
        }
        offers = [
            {
                "item": "r1",
                "known_equipment": {
                    "modifiers": [
                        {"id": "add", "fields": [field("scope", "always"), field("stat", "nutrition_rate_thirtieths"), field("value", 10)]},
                        {"id": "add", "fields": [field("scope", "always"), field("stat", "attack_damage_roll_bonus"), field("value", 2)]},
                    ]
                },
            },
            {
                "item": "r2",
                "known_equipment": {
                    "modifiers": [
                        {"id": "add", "fields": [field("scope", "always"), field("stat", "nutrition_rate_thirtieths"), field("value", 30)]},
                        {"id": "signed_reduction", "fields": [field("scope", "always"), field("category", {"id": "impact"}), field("amount", -1)]},
                        {"id": "signed_reduction", "fields": [field("scope", "always"), field("category", {"id": "keen"}), field("amount", -1)]},
                    ]
                },
            },
            {"item": "r3"},
        ]
        turn = Turn({"state": {"observation": {"inventory": [ring_dmg, ring_prot, ring_unknown],
                                               "interactions": {"inventory": offers}}}, "readiness": {}})
        first, second, third = turn.inventory
        self.assertEqual((first.nutrition_rate_delta, first.equipment_bonus), (10, 2))
        self.assertEqual((second.nutrition_rate_delta, second.equipment_bonus), (30, -1))
        self.assertEqual((third.nutrition_rate_delta, third.equipment_bonus), (None, None))

    def test_turn_supported_charts_and_remembered_cell_lit(self):
        from tor_client_bot import ChartKind

        cells = [
            {"key": "lit-room", "position": {"x": 0, "y": 0, "z": 0}, "wall": False,
             "stairs_up": False, "stairs_down": False, "lit": True},
            {"key": "dark-hall", "position": {"x": 1, "y": 0, "z": 0}, "wall": False,
             "stairs_up": False, "stairs_down": False, "lit": False},
        ]
        charts = [
            {"kind": "mapping", "supported": True, "chart": None},
            {"kind": "food", "supported": True, "chart": {"acquired_at": "10"}},
            {"kind": "monsters", "supported": False, "chart": None},
        ]
        turn = Turn({"state": {"observation": {"visible_cells": cells, "charts": charts}}, "readiness": {}})
        self.assertEqual(turn.supported_charts, (ChartKind.MAPPING, ChartKind.FOOD))
        self.assertEqual(turn.available_charts, (ChartKind.FOOD,))
        memory = FloorMap()
        memory.observe(turn)
        self.assertTrue(memory.cells["lit-room"].lit)
        self.assertFalse(memory.cells["dark-hall"].lit)

    def test_wait_for_decision_backs_off_adaptively_and_resets_on_tick_advance(self):
        from unittest.mock import patch
        from tor_client_bot import Session

        def snap(tick, *, ready=False):
            m = Mock()
            m.data.return_value = {
                "state": {"observation": {"tick": str(tick), "ready": ready}},
                "readiness": {"admission": ready, "resume": [], "cancel": []},
            }
            return m

        transport = Mock()
        transport.observe.side_effect = [snap(1), snap(1), snap(2), snap(2, ready=True)]
        sleeps = []
        with patch("tor_client_bot.game.time.sleep", side_effect=sleeps.append):
            turn = Session(transport).wait_for_decision(timeout=5.0)
        self.assertTrue(turn.can_act)
        self.assertEqual(sleeps, [0.002, 0.004, 0.002])


if __name__ == "__main__":
    unittest.main()
