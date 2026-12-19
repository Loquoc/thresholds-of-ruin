"""Scenario capability switches and authored growth schedules in real processes.

A locked owner build grows only along its authored schedule; owner choices are
refused by the server, and disabled corpses leave no body item on the ground.
"""
import shutil
import subprocess
import tomllib
import unittest

from arena_matrix import toml_source
from process_harness import ProcessTestCase, ROOT
from scalar_wire import u64
from advancement_package import earned_growth_package, observation


def locked_growth_package(test):
    """The earned-growth encounter with owner choices locked to one scheduled row."""
    source = earned_growth_package(test)
    package = test.directory / "locked-growth"
    shutil.copytree(source, package)
    manifest = tomllib.loads((package / "scenario.toml").read_text(encoding="utf-8"))
    manifest["id"] = "locked-growth"
    manifest["capabilities"] = {"npc_stair_traversal": True, "owner_advancement": False,
                                "corpses": False}
    build = manifest["characters"][0]["creature"]
    build["restoration"] = "authored"
    build["future_growth"] = {"kind": "authored"}
    build["growth_schedule"] = [{"source": "racial", "purchases": [
        {"pool": "practice", "selection": {"kind": "skill_rank", "skill": "persuasion"}}]}]
    (package / "scenario.toml").write_text(toml_source(manifest), encoding="utf-8", newline="\n")
    compiler = test.bin / ("tor-scenario" + test.suffix)
    validated = subprocess.run([str(compiler), "validate", str(package)], capture_output=True,
                               text=True, encoding="utf-8", timeout=60)
    test.assertEqual(validated.returncode, 0, validated.stderr)
    return package


def overview(test, player):
    frame = test.command(player, {"type": "advancement", "command": "overview"})
    test.assertIsNone(frame["error"])
    return frame["advancement_page"]["entries"][0]["value"]


class ScenarioCapabilityProcesses(ProcessTestCase):
    def test_locked_owner_grows_its_scheduled_row_and_the_kill_leaves_no_corpse(self):
        self.server(scenario=locked_growth_package(self))
        player, initial = self.client()
        partner, _ = self.client(actor=2)
        before = overview(self, player)
        self.assertTrue(before["locked"])
        self.assertFalse(before["ready"])
        self.assertEqual(before["growth"]["future"], {"kind": "authored"})
        refused = self.command(player, {"type": "advancement", "command": "source racial"})
        self.assertIsNotNone(refused["error"])
        self.assertEqual(overview(self, player)["growth"], before["growth"])

        target = next(row["id"] for row in observation(initial)["visible_actors"]
                      if row["name"] == "partner")
        self.assertIsNone(self.act(player, {"type": "use_ability", "id": "basic_melee", "invocation": {
            "aim": {"kind": "actor_target", "target": target}, "weapon": {"kind": "default"}}})["error"])
        # The normal opponent turn advances the authored 100-tick wind-up.
        self.assertIsNone(self.act(partner, {"type": "wait"})["error"])
        after = overview(self, player)
        self.assertEqual(after["growth"]["earned_xp"], "100")
        self.assertEqual(u64(after["growth"]["highest_earned_tier"]), 2)
        # The scheduled row's practice rank is applied, not left for a choice.
        self.assertEqual(u64(after["points"]["spent"]), u64(before["points"]["spent"]) + 1)
        self.assertTrue(after["locked"])
        ground = observation(self.request(player, {"type": "snapshot"}))["ground_items"]
        self.assertFalse([row for row in ground if row["item"]["name"].endswith("corpse")])
        partner.stop()

    def test_visible_enchantment_identifies_surviving_weapon_scroll(self):
        from headless_frames import transcript_frames
        from discovery_package import fixture, write_package
        from process_harness import settle_rogue_action

        data = fixture()
        data["manifest"]["characters"][0]["loadout"] = [
            {"archetype": "rogue.mace", "quantity": 1, "equipped_slot": 0}]
        data["regions"][0]["items"] = [
            {"archetype": "rogue.enchant_weapon", "quantity": 2, "at": [1, 2, 0], "id": 1001}]
        self.server(scenario=write_package(self, data, "weapon-glow"), seed=42)
        player, initial = self.client(omit_memory=True)
        ground, = observation(initial)["ground_items"]
        taken = self.act(player, {"type": "take", "item": ground["item"]["id"], "quantity": "2"})
        scroll, = [row for row in observation(taken)["inventory"] if row["class"] == "scroll"]
        self.assertFalse(scroll["identified"])
        start = len(player.transcript)
        read = self.act(player, {"type": "read", "item": scroll["id"]})
        after = settle_rogue_action(self, player, read)
        lines = [line for frame in transcript_frames(player.transcript, start)
                 for line in frame.get("narration", [])]
        self.assertIn("A brief glow runs along your weapon.", lines)
        remaining, = [row for row in observation(after)["inventory"] if row["class"] == "scroll"]
        self.assertEqual(u64(remaining["quantity"]), 1)
        self.assertTrue(remaining["identified"])
        self.assertEqual(remaining["identity"], "item.scroll.enchant-weapon")

    def test_reading_sleep_scroll_announces_waking_once(self):
        from headless_frames import transcript_frames
        from process_harness import settle_rogue_action

        def give_scroll(manifest):
            manifest["characters"][0]["loadout"].append({"archetype": "rogue.sleep", "quantity": 1})

        self.server(scenario=self.validated_rogue_copy(give_scroll), seed=42)
        player, initial = self.client(omit_memory=True)
        scroll, = [row for row in observation(initial)["inventory"] if row["class"] == "scroll"]
        start = len(player.transcript)
        read = self.act(player, {"type": "read", "item": scroll["id"]})
        after = settle_rogue_action(self, player, read)
        self.assertGreaterEqual(u64(observation(after)["tick"]) - u64(observation(initial)["tick"]), 400)
        self.assertIsNone(self.act(player, {"type": "wait"})["error"])
        lines = [line for frame in transcript_frames(player.transcript, start)
                 for line in frame.get("narration", [])]
        self.assertEqual(lines.count("You wake up."), 1, lines)

    def test_rogue_package_starts_locked_with_rogue_kit_and_no_care(self):
        self.server(scenario=ROOT / "scenarios/rogue", seed=11)
        player, initial = self.client()
        value = overview(self, player)
        self.assertTrue(value["locked"])
        self.assertEqual(value["growth"]["future"], {"kind": "authored"})
        names = sorted(row["name"] for row in observation(initial)["inventory"])
        self.assertIn("shortbow", names)
        arrow, = [row for row in observation(initial)["inventory"] if row["name"] == "arrow"]
        self.assertEqual(u64(arrow["quantity"]), 25)
        self.assertFalse([name for name in names if "bandage" in name])
        abilities = {row["id"] for row in observation(initial)["combat"]["own_stats"]["abilities"]}
        self.assertNotIn("bind_wounds", abilities)
        self.assertIn("basic_melee", abilities)

    def test_room_guards_follow_real_gold_receipts_and_reopen(self):
        from process_harness import inspect_save

        def configure(manifest):
            stages = manifest["floor_activation"]["profiles"]["rogue.low_depth"]["stages"]
            guards = next(stage for stage in stages if stage["id"] == "rogue.eight_species_foes")
            guards["room_chance"]["with_item"] = {"numerator": 1, "denominator": 1}
            guards["room_chance"]["without_item"] = {"numerator": 0, "denominator": 1}

        package = self.validated_rogue_copy(configure)
        server = self.server(scenario=package, seed=42)
        player, initial = self.client()
        self.flush_save()
        record, = inspect_save(self.save)["initial_activations"]
        gold, guards = (stage["result"] for stage in record["decisions"][:2])
        stocked = [row["result"]["decision"]["location"]["region"] for row in gold["rooms"]
                   if row["result"]["kind"] == "attempt" and row["result"]["decision"]["kind"] == "placed"]
        self.assertTrue(0 < len(stocked) < len(gold["rooms"]))
        self.assertEqual(guards["requested"], len(stocked))
        self.assertEqual([row["location"]["region"] for row in guards["attempts"]], stocked)
        player.stop()
        server.stop()
        package.rename(self.directory / "retired-guard-package")
        self.server(seed=None)
        _, reopened = self.client()
        self.assertEqual(observation(initial)["inventory"], observation(reopened)["inventory"])

    def test_rogue_polymorph_wand_draws_a_species_outside_the_old_roster(self):
        from status_condition_package import actor_creature, checkpoint

        def give_wand(manifest):
            manifest["characters"][0]["known_identities"].append("item.wand.wand-polymorph")
            manifest["characters"][0]["loadout"].append(
                {"archetype": "rogue.wand_polymorph", "quantity": 1})

        package = self.validated_rogue_copy(give_wand)
        self.server("--checkpoint-interval", 1, scenario=package, seed=42)
        player, initial = self.client()
        wand, = [row for row in observation(initial)["inventory"] if row["class"] == "wand"]
        self.assertIsNone(self.act(player, {"type": "zap", "item": wand["id"],
                                            "aim": {"kind": "self_target"}})["error"])
        creature = actor_creature(checkpoint(self, player))
        active = creature["build"]["body_build"]["active"]["id"]
        self.assertNotIn(active, {"rogue.body.human", "rogue.body.emu",
                                  "rogue.body.snake", "rogue.body.troll"})

    def test_paired_stairs_belong_to_different_present_rooms(self):
        # Seed 6 put both stairs in room 2 under independent draws.
        self.check_paired_stair_rooms(ROOT / "scenarios/rogue")

    def test_paired_stairs_with_three_omissions_and_dark_mazes(self):
        def force_layout(manifest):
            recipe = manifest["generation_recipes"]["exploration"]
            recipe["room_omissions"] = {"count": [3, 3]}
            recipe["maze_rooms"] = {"one_in": 1}
            recipe["lighting"] = {"darkness_roll": 1, "darkness_start": 0}

        rooms = self.check_paired_stair_rooms(self.validated_rogue_copy(force_layout))
        self.assertEqual(len(rooms), 6)
        def has_interior_wall(room):
            xs, ys = zip(*[(cell["position"]["x"], cell["position"]["y"]) for cell in room["cells"]])
            return len(xs) < (max(xs) - min(xs) + 1) * (max(ys) - min(ys) + 1)
        self.assertTrue(any(has_interior_wall(room) for room in rooms))

    def check_paired_stair_rooms(self, package):
        import sqlite3
        import json
        from checkpoint_payload import decode_checkpoint_payload, authoritative_floor_activation

        self.server("--checkpoint-interval", 1, scenario=package, seed=6)
        player, _ = self.client()
        self.assertIsNone(self.act(player, {"type": "wait"})["error"])
        self.flush_save()
        with sqlite3.connect(self.save) as db:
            payload, = db.execute("SELECT payload FROM checkpoint").fetchone()
        saved = json.loads(decode_checkpoint_payload(payload))
        shared, game = saved["shared"], saved["game"]
        world = shared["worlds"]
        geometry = world["geometry"][world["instances"][game["world"]]["geometry"]]
        activation = authoritative_floor_activation(game["floor_activation"], shared)
        rooms = activation["scopes"]["dungeon/1"]["rooms"]
        stair_rooms = {}
        for room in rooms:
            for cell in room["cells"]:
                anchors = geometry["named_anchors"].get(str(cell["region"]), {})
                for port in ("up", "down"):
                    if anchors.get(port) == cell["position"]:
                        self.assertNotIn(port, stair_rooms)
                        stair_rooms[port] = room["id"]
        self.assertEqual(set(stair_rooms), {"up", "down"})
        self.assertNotEqual(stair_rooms["up"], stair_rooms["down"])
        return rooms

    def test_treasure_room_guards_scale_with_loot(self):
        def force_treasure(manifest):
            stages = manifest["floor_activation"]["profiles"]["rogue.low_depth"]["stages"]
            treasure = next(stage for stage in stages if stage["kind"] == "room_cluster")
            treasure["chance"] = {"numerator": 1, "denominator": 1}

        package = self.validated_rogue_copy(force_treasure)
        server = self.server(scenario=package, seed=42)
        player, _ = self.client()
        receipt, = self.private_receipts()
        stage = next(row for row in receipt["decisions"] if row["id"] == "rogue.treasure_room")
        room = stage["result"]["selection"]
        items, guards, area = (room[k] for k in ("item_requested", "actor_requested", "room_area"))
        self.assertTrue(2 <= items <= max(2, min(area - 1, 9)))
        self.assertTrue(min(items + 2, area) <= guards <= min(11, area))
        self.assertEqual(len(room["actors"]), guards)
        player.stop()
        server.stop()
        package.rename(self.directory / "retired-treasure-package")
        self.server(seed=None)
        self.client()
        self.assertEqual(self.private_receipts(), [receipt])

    def test_carried_amulet_stops_base_digestion_and_keeps_ring_cost(self):
        def pack_amulet(manifest):
            manifest.pop("unique_retrieval")
            manifest.pop("floor_activation")
            character = manifest["characters"][0]
            character["loadout"].append({"archetype": "rogue.amulet_of_yendor", "quantity": 1})
            character["loadout"].append({"archetype": "rogue.ring_sustain_strength",
                                         "quantity": 1, "equipped_slot": 7})

        def reserve(frame):
            return int(observation(frame)["combat"]["own_stats"]["nutrition"]["reserve"])

        package = self.validated_rogue_copy(pack_amulet)
        server = self.server(scenario=package, seed=42)
        player, initial = self.client()
        amulet, = [row for row in observation(initial)["inventory"] if row["class"] == "amulet"]
        def wait():
            self.assertIsNone(self.act(player, {"type": "wait"})["error"])
            return reserve(self.request(player, {"type": "snapshot"}))

        before = reserve(initial)
        self.assertEqual(wait(), before - 1)
        self.flush_save()
        player.stop()
        server.stop()
        package.rename(self.directory / "retired-nutrition-package")
        self.server(seed=None)
        player, restored = self.client()
        self.assertEqual(wait(), reserve(restored) - 1)
        self.assertIsNone(self.act(player, {"type": "drop", "item": amulet["id"]})["error"])
        dropped = reserve(self.request(player, {"type": "snapshot"}))
        self.assertEqual(wait(), dropped - 2)

    def test_rogue_can_start_with_a_full_quiver_of_39_arrows(self):
        server = self.server(scenario=ROOT / "scenarios/rogue", seed=4)
        player, initial = self.client()
        arrow, = [row for row in observation(initial)["inventory"] if row["name"] == "arrow"]
        self.assertEqual(u64(arrow["quantity"]), 39)
        self.flush_save()
        player.stop()
        server.stop()
        self.server(seed=None)
        _, resumed = self.client()
        self.assertEqual(observation(resumed)["inventory"], observation(initial)["inventory"])

    def test_rogue_adventurer_grows_its_scheduled_row_through_ordinary_play(self):
        # A copy of the Rogue package whose kit adds one known Raise Level potion.
        package = self.directory / "rogue-raise"
        shutil.copytree(ROOT / "scenarios/rogue", package, dirs_exist_ok=True)
        manifest = tomllib.loads((package / "scenario.toml").read_text(encoding="utf-8"))
        character = manifest["characters"][0]
        character["loadout"].append({"archetype": "rogue.raise_level", "quantity": 1})
        character["known_identities"].append("item.potion.raise-level")
        (package / "scenario.toml").write_text(toml_source(manifest), encoding="utf-8", newline="\n")
        compiler = self.bin / ("tor-scenario" + self.suffix)
        validated = subprocess.run([str(compiler), "validate", str(package)], capture_output=True,
                                   text=True, encoding="utf-8", timeout=120)
        self.assertEqual(validated.returncode, 0, validated.stderr)
        self.server(scenario=package)
        player, initial = self.client()
        before = overview(self, player)
        stats = observation(initial)["combat"]["own_stats"]
        self.assertEqual(u64(stats["hit_dice"]["total"]), 2)
        potion = next(row for row in observation(initial)["inventory"] if "raise level" in row["name"])
        self.assertIsNone(self.act(player, {"type": "drink", "item": potion["id"]})["error"])
        after_frame = self.request(player, {"type": "snapshot"})
        stats = observation(after_frame)["combat"]["own_stats"]
        self.assertEqual(u64(stats["hit_dice"]["total"]), 3)
        after = overview(self, player)
        self.assertTrue(after["locked"])
        # The first scheduled row buys one Light Weaponry rank automatically.
        self.assertEqual(u64(after["points"]["spent"]), u64(before["points"]["spent"]) + 1)
        self.assertEqual(after["points"]["unspent"], before["points"]["unspent"])
        self.assertEqual(manifest["characters"][0]["creature"]["growth_schedule"][0]["purchases"][0]
                         ["selection"]["skill"], "light_weaponry")

    def validated_rogue_copy(self, edit):
        result = self.check_mutated_rogue(edit, command="validate")
        self.assertEqual(result.returncode, 0, result.stderr)
        return self.directory / "rogue-mutated"

    def check_mutated_rogue(self, edit, command="check"):
        package = self.directory / "rogue-mutated"
        shutil.copytree(ROOT / "scenarios/rogue", package, dirs_exist_ok=True)
        manifest = tomllib.loads((package / "scenario.toml").read_text(encoding="utf-8"))
        edit(manifest)
        (package / "scenario.toml").write_text(toml_source(manifest), encoding="utf-8", newline="\n")
        compiler = self.bin / ("tor-scenario" + self.suffix)
        return subprocess.run([str(compiler), command, str(package)], capture_output=True,
                              text=True, encoding="utf-8", timeout=120)

    def test_compiler_rejects_a_schedule_without_authored_growth_and_unknown_switches(self):
        self.assertEqual(self.check_mutated_rogue(lambda manifest: None).returncode, 0)

        def choose_again(manifest):
            manifest["characters"][0]["creature"]["restoration"] = "choose_again"

        def selected(manifest):
            manifest["characters"][0]["creature"]["future_growth"] = {
                "kind": "selected", "source": {"kind": "class", "class": "warrior"}}

        def over_cap(manifest):
            manifest["characters"][0]["creature"]["growth_schedule"][0]["purchases"] *= 2

        def unknown(manifest):
            manifest["capabilities"]["bandages"] = False

        for edit in (choose_again, selected, over_cap, unknown):
            with self.subTest(edit=edit.__name__):
                self.assertNotEqual(self.check_mutated_rogue(edit).returncode, 0)


if __name__ == "__main__":
    unittest.main()
