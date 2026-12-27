"""A native hostile tap, quiver choice and secondary weapon in an ordinary encounter."""
from contextlib import closing
import sqlite3

from checkpoint_payload import read_records
from discovery_package import fixture, observation, write_package


def range_package(test, *, spare=False, cursed=False, empty=False, sparse=False):
    """A hostile one-cell aquator and a launcher in a lit straight gallery."""
    data = fixture()
    manifest = data["manifest"]
    # A world bow can be randomly cursed. Pin that variable for swaps.
    items = manifest["archetypes"]
    items["rogue.shortbow"]["equipment_generation"] = {"kind": "cursed" if cursed else "authored"}
    hero = manifest["characters"][0]
    hero.update(
        known_identities=["item.weapon.shortbow", "item.weapon.arrow", "item.weapon.mace"],
        loadout=[{"archetype": "rogue.shortbow", "quantity": 1, "equipped_slot": 0},
                 {"archetype": "rogue.arrow", "quantity": 6},
                 {"archetype": "rogue.mace", "quantity": 1}])
    if empty:
        hero["loadout"] = [i for i in hero["loadout"] if i["archetype"] != "rogue.arrow"]
    if spare:
        # Same family and projectile, distinct known identities so the two
        # stacks cannot merge. A single spare makes depletion deterministic.
        items["rogue.spare_arrow"] = dict(items["rogue.arrow"], name="spare arrow",
                                          identity="item.weapon.spare-arrow")
        hero["known_identities"].append("item.weapon.spare-arrow")
        hero["loadout"].append({"archetype": "rogue.spare_arrow", "quantity": 1})
    data["regions"][0].update(doors=[], traps=[], walls=[], actors=[
        {"archetype": "rogue.aquator", "id": 3, "at": [3, 2, 0],
         "turn_ticks": 1000000, "controller": "external"}])
    if sparse:
        # Loadouts and a single pickup both top out at 64 rows. Ground
        # items sort before the starting kit. Put arrows at inventory row 129.
        bow, arrows, mace = hero["loadout"]
        hero["loadout"] = [bow] + [mace] * 62 + [arrows]
        data["regions"][0]["items"] = [
            {"id": i, "at": [1, 2, 0], "archetype": "rogue.mace"} for i in range(100, 165)]
    return write_package(test, data, "sprite-range")


def quantities(view):
    return {item["name"]: int(item["quantity"]) for item in view["inventory"]
            if item["name"] in {"arrow", "spare arrow"}}


def slots(view):
    by_id = {x["id"]: x["name"] for x in view["inventory"]}
    return {by_id[row["item"]]: row["equipped_slot"] for row in view["interactions"]["inventory"]}


class BowCases:
    def open_range(self, *layout, hold_writer=False, **options):
        timing = ("--save-target-ms", 100, "--save-max-ms", 200, "--save-idle-ms", 100,
                  "--save-reply-ms", 350, "--checkpoint-interval", 0) if hold_writer else ()
        self.server(*timing, scenario=range_package(self, **options), seed=42, writer_barrier=hold_writer)
        target, _ = self.client(actor=3)
        # Hold the aquator in position using its own ordinary long turn.
        self.assertIsNone(self.command(target, {"type": "act", "action": {"type": "wait"}})["error"])
        if options.get("sparse"):
            owner, frame = self.client(actor=1)
            for count in (64, 1):
                selection = [{"item": i["item"]["id"], "quantity": None}
                             for i in observation(frame)["ground_items"][:count]]
                self.assertEqual(len(selection), count)
                frame = self.act(owner, {"type": "take_batch", "selection": selection})
                self.assertIsNone(frame["error"])
            owner.stop()
        self.range_witness, first = self.client(observe=True)
        self.range_start = observation(first)
        enemy, = [a for a in self.range_start["visible_actors"] if a["name"] == "aquator"]
        self.assertEqual(enemy["position"], {"x": 2, "y": 0, "z": 0})
        self.assertTrue(any(a["actor"] == enemy["id"] and a["hostile"]
                            for a in self.range_start["combat"]["actors"]))
        self.assertEqual(slots(self.range_start)["shortbow"], 0)
        self.open_game("--connect", self.address, "--actor", "1", "--size", "1120x700", *layout)
        self.shown("Field", lambda f: f["control"] and f["ready"])
        x, y, tile = self.scene["hero"]
        self.aquator = (x + 2 * tile, y)

    def range_snapshot(self):
        return observation(self.request(self.range_witness, {"type": "snapshot"}))

    def expect_arrow(self, remaining):
        before = self.scene["time"]
        action = self.shown("Field", lambda f: f["pose"] in ("bow", "walk", "melee") or
                            f["ready"] and f["time"] > before)
        self.assertEqual(action["pose"], "bow", "tapping a hostile with a bow must shoot from here")
        self.shown("Field", lambda f: f["ready"] and not f["aiming"] and f["time"] > before)
        after = self.range_snapshot()
        self.assertEqual(quantities(after), remaining)
        self.assertEqual(slots(after)["shortbow"], 0)
        self.assertEqual(after["position"], self.range_start["position"])

    def close_range(self, expected):
        self.close_window()
        self.flush_save()
        with closing(sqlite3.connect(self.save)) as db:
            entries = (record["entry"] for record in read_records(db))
            own = [e["content"] for e in entries if str(e.get("actor")) == "1"]
        self.assertFalse(any(c["type"] == "travel_intention_admitted" for c in own))
        actions = [c["action"] for c in own if c["type"] == "intention_admitted"]
        self.assertEqual([a.get("id", a["type"]) for a in actions], expected)
        for action in actions:
            if action.get("id") == "rogue.launch":
                aim = action["invocation"]["aim"]
                self.assertEqual((aim["kind"], aim["offset"]), ("cell_projectile", [2, 0, 0]))
                self.assertEqual(aim["delivery"]["kind"], "launch")
        if "rogue.launch" in expected:
            self.check_pose_frames("bow")

    def test_an_overdue_save_declines_the_shot_and_keeps_the_selected_arrow(self):
        self.open_range("--touch-controls", spare=True, hold_writer=True)
        self.click("Quiver")
        self.spare_choice()
        self.click("Spare arrow")
        self.free_range_choice()
        self.flush_save()
        with self.held_save_writer() as barrier:
            before = self.scene["time"]
            self.press("space")
            waited = self.shown("Field", lambda f: f["ready"] and f["time"] > before)
            barrier.wait()
            # A separate save reply takes longer than the maximum unsaved age.
            # It proves the writer stayed overdue without relying on a sleep.
            save = self.request(self.range_witness, {"type": "save"})
            self.assertTrue((save.get("error") or "").startswith("SaveBehind:"), save.get("error"))
            barrier.assert_held()
            warning = waited if waited["notice"] else self.shown(
                "Field", lambda f: f["ready"] and f["notice"])
            self.assertEqual(warning["notice"], "Still saving. Keep the game open.")
            self.assertEqual(warning["time"], waited["time"])
            # Dismissing the warning must neither wait for expiry nor click
            # through to the floor. Check the very next requested picture.
            width, height = warning["window"]
            self.click_at(width // 2, height // 4)
            self.picture("Field")
            self.assertIsNone(self.scene["notice"])
            self.assertEqual(self.scene["time"], waited["time"])
            self.click_at(*self.aquator)
            declined = self.shown("Field", lambda f: f["ready"] and f["notice"]
                                  and f["notice"] != warning["notice"])
            self.assertFalse(declined["aiming"])
            self.assertEqual(declined["time"], waited["time"])
            self.assertEqual(quantities(self.range_snapshot()), quantities(self.range_start))
            barrier.assert_held()
        self.flush_save()
        barrier.assert_released()
        self.assertEqual(int(self.range_snapshot()["tick"]), waited["time"])
        self.click_at(*self.aquator)
        self.expect_arrow({"arrow": 6})
        self.close_range(["wait", "rogue.launch"])
        self.assertEqual(declined["notice"], "Still saving. That action didn't start.")

    def test_tap_a_hostile_with_a_wielded_bow_fires_once_without_approaching(self):
        self.open_range("--touch-controls")
        self.assertEqual(quantities(self.range_start), {"arrow": 6})
        self.click_at(*self.aquator)
        self.expect_arrow({"arrow": 5})
        self.close_range(["rogue.launch"])

    def test_manual_aim_reaches_arrows_after_an_empty_section_without_firing(self):
        self.open_range("--touch-controls", sparse=True)
        self.press("f")
        self.shown("Skills")
        self.pick_from_menu("Launch")
        self.shown("Projectiles", lambda f: f["ready"])
        self.pick_from_menu("Shortbow")
        choices = self.shown("Projectiles", lambda f: f["ready"] and all(
            b[0] != "Shortbow" for b in f["buttons"]))
        labels = [b[0] for b in choices["buttons"]]
        self.assertIn(["Arrow", "×", "6"], [label.split() for label in labels])
        self.assertNotIn("Previous", labels)
        self.click(next(label for label in labels if label.startswith("Arrow")))
        self.shown("Field", lambda f: f["aiming"] and f["ready"])
        self.press("Escape")
        self.free_range_choice()
        self.close_range(["transfer_batch", "transfer_batch"])

    def test_arrows_after_an_empty_page_can_be_fired_and_quivered(self):
        self.open_range("--touch-controls", sparse=True)
        self.assertEqual([i for i, row in enumerate(self.range_start["inventory"])
                          if row["name"] == "arrow"], [128])
        self.click_at(*self.aquator)
        self.expect_arrow({"arrow": 5})
        tick = self.scene["time"]
        self.click("Quiver")
        page = self.shown("Projectiles", lambda f: f["ready"] and any(
            b[0].startswith("Arrow") for b in f["buttons"]))
        self.click(next(b[0] for b in page["buttons"] if b[0].startswith("Arrow")))
        self.shown("Field", lambda f: f["ready"] and not f["aiming"])
        self.assertEqual(self.scene["time"], tick)
        self.close_range(["transfer_batch", "transfer_batch", "rogue.launch"])

    def spare_choice(self):
        options = self.shown("Projectiles", lambda f: f["ready"] and any(
            label == "Spare arrow" for label, *_ in f["buttons"]))
        labels = [label.split() for label, *_ in options["buttons"]]
        self.assertIn(["Arrow", "×", "6"], labels)
        self.assertNotIn(["Shortbow"], labels, "the only equipped launcher is unambiguous")
        self.assertEqual(options["time"], int(self.range_start["tick"]))

    def free_range_choice(self):
        field = self.shown("Field", lambda f: f["ready"] and not f["aiming"])
        self.assertEqual(field["time"], int(self.range_start["tick"]))
        current = self.range_snapshot()
        for key in ("tick", "inventory", "position"):
            self.assertEqual(current[key], self.range_start[key])

    def test_a_tap_with_two_stacks_keeps_the_aim_until_choice_or_cancel(self):
        self.open_range("--touch-controls", spare=True)
        self.click_at(*self.aquator)
        self.spare_choice()
        self.picture("Projectiles")
        self.press("Escape")
        self.free_range_choice()
        self.click_at(*self.aquator)
        self.spare_choice()
        self.click("Spare arrow")
        self.expect_arrow({"arrow": 6})
        # The chosen stack is spent. The only remaining stack is compatible.
        self.click_at(*self.aquator)
        self.expect_arrow({"arrow": 5})
        self.close_range(["rogue.launch", "rogue.launch"])

    def set_secondary_mace(self):
        self.click("Pack")
        self.shown("Pack")
        self.pick_from_menu("Mace")
        self.shown("Item")
        self.pick_from_menu("Set secondary")
        self.free_range_choice()

    def swapped_to(self, incoming, outgoing):
        # A ready frame after removal is not success. Wait for the actual
        # incoming weapon in the independent observation, then catch up.
        equipped = self.frame(self.range_witness, lambda f: f.get("state") and
                              slots(observation(f)).get(incoming) == 0, seconds=60)
        current = observation(equipped)
        self.assertIsNone(slots(current)[outgoing])
        self.assertEqual(quantities(current), quantities(self.range_start))
        self.shown("Field", lambda f: f["ready"] and f["time"] >= int(current["tick"]))

    def test_quiver_is_free_and_survives_a_round_trip_weapon_swap(self):
        self.open_range(spare=True)
        self.press("q")
        self.spare_choice()
        self.click("Spare arrow")
        self.free_range_choice()
        self.set_secondary_mace()
        self.press("v")
        self.swapped_to("mace", "shortbow")
        self.click("Actions")
        self.shown("Actions")
        self.pick_from_menu("Swap weapons")
        self.swapped_to("shortbow", "mace")
        self.click_at(*self.aquator)
        self.expect_arrow({"arrow": 6})
        self.close_range(["unequip", "equip", "unequip", "equip", "rogue.launch"])

    def test_a_cursed_bow_blocks_the_swap_but_can_still_shoot(self):
        self.open_range(cursed=True)
        self.set_secondary_mace()
        self.press("v")
        self.shown("Field", lambda f: f["ready"] and f["time"] > int(self.range_start["tick"]))
        self.assertEqual(slots(self.range_snapshot()), slots(self.range_start))
        self.click_at(*self.aquator)
        self.expect_arrow({"arrow": 5})
        self.close_range(["unequip", "rogue.launch"])

    def test_inspect_during_a_shot_and_return_to_the_same_bow_and_arrow(self):
        import json

        self.open_range()
        self.press("f")
        self.shown("Skills")
        self.pick_from_menu("Launch")
        self.shown("Projectiles", lambda f: f["ready"])
        self.pick_from_menu("Shortbow")
        ammo = self.shown("Projectiles", lambda f: f["ready"] and any(
            label.startswith("Arrow") for label, *_ in f["buttons"]))
        self.click(next(label for label, *_ in ammo["buttons"] if label.startswith("Arrow")))
        self.shown("Field", lambda f: f["ready"] and f["aiming"])
        self.click_at(*self.aquator, button=3)
        self.press("F12")
        capture = self.window_client.until(lambda line: line.startswith("{") and
                                           json.loads(line).get("capture"), seconds=30,
                                           include_transcript=False)
        self.scene = json.loads(capture)["frame"]
        self.assertEqual(self.scene["page"], "Inspect")
        self.assertNotIn("Shoot", [b[0] for b in self.scene["buttons"]])
        self.pick_from_menu("Back to aiming")
        self.shown("Field", lambda f: f["aiming"] and f["ready"])
        self.assertEqual(quantities(self.range_snapshot()), {"arrow": 6})
        self.click_at(*self.aquator)
        self.expect_arrow({"arrow": 5})
        self.close_range(["rogue.launch"])

    def test_a_bow_without_arrows_never_walks_or_throws_the_weapon(self):
        self.open_range("--touch-controls", empty=True)
        self.assertEqual(quantities(self.range_start), {})
        self.click_at(*self.aquator)
        reply = self.shown("Field", lambda f: f["pose"] != "idle" or f["ready"] and
                           (f["notice"] or f["time"] > int(self.range_start["tick"])))
        self.assertEqual(reply["pose"], "idle")
        self.assertIn("ammunition", reply["notice"].lower())
        current = self.range_snapshot()
        for key in ("tick", "inventory", "position"):
            self.assertEqual(current[key], self.range_start[key])
        self.close_range([])

    def test_field_quiver_and_swap_buttons_keep_the_chosen_arrows(self):
        self.open_range("--touch-controls", spare=True)
        self.click("Quiver")
        self.spare_choice()
        self.click("Spare arrow")
        self.free_range_choice()
        self.set_secondary_mace()
        self.picture("Field")
        self.click("Swap")
        self.swapped_to("mace", "shortbow")
        self.assertNotIn("Quiver", [b[0] for b in self.scene["buttons"]])
        self.click("Swap")
        self.swapped_to("shortbow", "mace")
        self.assertIn("Quiver", [b[0] for b in self.scene["buttons"]])
        self.click_at(*self.aquator)
        self.expect_arrow({"arrow": 6})
        self.close_range(["unequip", "equip", "unequip", "equip", "rogue.launch"])
