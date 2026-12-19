"""The Rogue-only package: one locked build and Rogue's mechanics only.

It shares the rogue-exploration catalog by copy. Divergence is deliberate per
tuning milestone, so any catalog difference must be listed here.
"""
from pathlib import Path
import tomllib
import unittest
import copy

from rogue_identity_contracts import IDENTITIES
from rogue_loot_report import ARROW, BOW, summarize

ROOT = Path(__file__).resolve().parents[1]
PACKAGE = ROOT / "scenarios/rogue"
STARTER = ROOT / "scenarios/rogue-exploration"


def load(path):
    return tomllib.loads(path.read_text(encoding="utf-8"))


def ranks(build):
    counts = {skill: 1 for skill in build["starting_skills"]}
    for row in build["hit_dice"] + build["growth_schedule"]:
        for purchase in row.get("purchases", []):
            if purchase["selection"]["kind"] == "skill_rank":
                skill = purchase["selection"]["skill"]
                counts[skill] = counts.get(skill, 0) + 1
    return counts


def loot_receipts(first_arrow_floor=None):
    for depth in range(1, 16):
        yield {
            "seed": 0, "depth": depth,
            "ordinary": {ARROW: int(depth == first_arrow_floor), BOW: 1, "rogue.ration": 2},
            "ordinary_failed": {ARROW: 1} if depth == 2 else {},
            "treasure_arrow_stacks": 1, "carried_arrow_stacks": 0, "arrow_traps": 2,
        }


class RogueProfileContent(unittest.TestCase):
    def test_gas_rolls_400_to_600_ticks_with_poison_resistance(self):
        gas = load(PACKAGE / "scenario.toml")["generation_recipes"]["exploration"]["hidden_traps"]
        self.assertEqual(gas["sleep_exposure"], "poison")
        self.assertEqual(gas["sleep_duration"], {"ticks": [400, 600]})

    def test_timed_drop_ward_and_uncapped_wandering(self):
        self.assertNotIn("living_cap", load(PACKAGE / "scenario.toml")["floor_activation"]["wandering"])
        items = load(PACKAGE / "catalog/items.toml")["items"]
        self.assertEqual(items["rogue.scare_monster"]["drop_ward_ticks"], 10000)

    def test_haste_wand_is_not_an_ai_hostile_device_in_either_rogue_package(self):
        definitions = []
        for package in (PACKAGE, STARTER):
            with self.subTest(package=package.name):
                rows = [row for row in load(package / "rules.toml")["overrides"]
                        if row["path"] == ["abilities", "rogue.wand_haste"]]
                self.assertEqual(len(rows), 1)
                self.assertEqual(rows[0]["op"], "add")
                definition = rows[0]["value"]
                # This hint declines autonomous hostile selection, not ordinary
                # player use, target resistance, or the authored haste effect.
                self.assertEqual(definition["interaction"], "hostile_to_target")
                self.assertEqual(definition["invocation"], "directional_contact_ray")
                self.assertEqual(definition["reach"], {"kind": "sight", "range": 6})
                [strike] = definition["strikes"]["strikes"]
                self.assertEqual(strike["on_success"], [])
                self.assertEqual(strike["on_failure"], [{
                    "kind": "apply_persistent_condition", "condition": "rogue.hasted",
                    "cancels": "rogue.slowed"}])
                self.assertEqual(strike["check"]["actor"], "target")
                definitions.append(definition)
                self.assertIs(definition["ai"]["hostile"], False)
        self.assertEqual(definitions[0], definitions[1])

    def setUp(self):
        self.manifest = load(PACKAGE / "scenario.toml")
        self.rules = load(PACKAGE / "rules.toml")

    def test_one_preset_with_a_locked_scheduled_build(self):
        [character] = self.manifest["characters"]
        self.assertEqual(self.manifest["default_character"], character["id"])
        build = character["creature"]
        self.assertEqual(build["restoration"], "authored")
        self.assertEqual(build["future_growth"], {"kind": "authored"})
        self.assertEqual([row["source"] for row in build["hit_dice"]], ["racial", "warrior"])
        schedule = build["growth_schedule"]
        # Rogue's experience table has 20 thresholds after level 1.
        self.assertEqual(len(schedule), 20)
        self.assertTrue(all(row["source"] == "warrior" for row in schedule))
        self.assertTrue(all(len(row["purchases"]) <= 1 for row in schedule))
        self.assertTrue(all(count <= 5 for count in ranks(build).values()), ranks(build))

    def test_capabilities_disable_owner_choices_corpses_and_flight(self):
        self.assertEqual(self.manifest["capabilities"], {
            "npc_stair_traversal": False, "owner_advancement": False, "corpses": False,
            "low_health_flight": False})

    def test_rogue_starting_kit_has_no_bandages(self):
        [character] = self.manifest["characters"]
        kit = {row["archetype"]: row["quantity"] for row in character["loadout"]}
        self.assertEqual(kit, {"rogue.mace": 1, "rogue.ring_mail": 1, "rogue.starting_shortbow": 1,
                               "rogue.arrow": {"kind": "uniform", "minimum": 25, "maximum": 39}, "rogue.ration": 1})
        recipes = load(PACKAGE / "catalog/items.toml")["item_recipes"]
        identities = {IDENTITIES[recipes.get(key, {}).get("definition", key)] for key in kit}
        self.assertTrue(identities <= set(character["known_identities"]))

    def test_linked_treasure_counts_and_carried_amulet(self):
        stages = self.manifest["floor_activation"]["profiles"]["rogue.low_depth"]["stages"]
        treasure = next(s for s in stages if s["kind"] == "room_cluster")
        self.assertEqual(treasure["guards_above_loot"], 2)
        self.assertTrue(treasure["aggressive_guards"])
        amulet = load(PACKAGE / "catalog/items.toml")["items"]["rogue.amulet_of_yendor"]
        self.assertTrue(amulet["suspends_baseline_hunger"])

    def test_room_population_trap_roll_and_polymorph_roster(self):
        stages = self.manifest["floor_activation"]["profiles"]["rogue.low_depth"]["stages"]
        gold, foes = stages[:2]
        self.assertEqual(gold["id"], "rogue.room_gold")
        self.assertEqual(foes["room_chance"], {"item_stage": gold["id"],
                         "with_item": {"numerator": 4, "denominator": 5},
                         "without_item": {"numerator": 1, "denominator": 4}})
        traps = self.manifest["generation_recipes"]["exploration"]["hidden_traps"]
        self.assertEqual(traps["count"], [1, 10])
        self.assertEqual(traps["depth_roll"], {"chance_denominator": 10, "count_divisor": 4})
        actors = load(PACKAGE / "catalog/actors.toml")["actors"]
        forms = [actor["creature"]["body_package"] for actor in actors.values()]
        self.assertEqual(len(set(forms)), 26)
        wand, = [row["value"] for row in self.rules["overrides"]
                 if row["path"] == ["abilities", "rogue.wand_polymorph"]]
        self.assertCountEqual(wand["strikes"]["strikes"][0]["on_failure"][0]["forms"], forms)

    def test_dark_rooms_roll_for_mazes(self):
        recipe = self.manifest["generation_recipes"]["exploration"]
        self.assertEqual(recipe.get("room_omissions"), {"count": [0, 3]})
        self.assertEqual(recipe.get("maze_rooms"), {"one_in": 15})

    def test_no_bandage_stock_or_universal_care(self):
        stages = self.manifest["floor_activation"]["profiles"]["rogue.low_depth"]["stages"]
        self.assertNotIn("rogue.bandages", [stage["id"] for stage in stages])
        for pool in self.manifest["floor_activation"]["carried_item_pools"].values():
            self.assertFalse([row for row in pool["choices"] if "bandage" in row["archetype"]])
        [defaults] = [row["value"] for row in self.rules["overrides"]
                      if row["path"] == ["constants", "default_abilities"]]
        self.assertNotIn("bind_wounds", defaults)

    def test_ordinary_stock_uses_one_roll_per_rogue_attempt(self):
        stages = self.manifest["floor_activation"]["profiles"]["rogue.low_depth"]["stages"]
        stock = [stage for stage in stages if stage["id"] in {"rogue.items", "rogue.items_other"}]
        self.assertEqual(len(stock), 1, "Independent category rolls change the distribution")
        stage, = stock
        self.assertEqual((stage["kind"], stage["attempts"]), ("chance_items", 9))
        chance = stage["chance"]
        self.assertEqual(100 * chance["numerator"], 36 * chance["denominator"])
        import rogue_item_table
        expected = {archetype: weight for archetype, weight, _ in rogue_item_table.choices()}
        actual = {row["archetype"]: row["weight"] for row in stage["bands"][0]["choices"]}
        self.assertEqual(actual.pop("rogue.generated_arrow"), 633)
        self.assertEqual(expected.pop("rogue.generated_arrow"), 84)
        self.assertEqual(actual, expected)

    def test_separates_authoritative_ordinary_placements_from_other_sources(self):
        summary = summarize(loot_receipts(6), 1)
        self.assertEqual(summary["ordinary_arrow_stacks_per_floor"], 1 / 15)
        self.assertEqual(summary["ordinary_shortbows_per_floor"], 1)
        self.assertEqual(summary["ordinary_other_loot_per_floor"], 2)
        self.assertEqual(summary["ordinary_placement_failures"], {ARROW: 1})
        self.assertEqual(summary["other_arrow_sources"]["treasure_arrow_stacks"], 15)
        self.assertEqual(summary["other_arrow_sources"]["arrow_traps"], 30)
        self.assertEqual(summary["first_arrow_floor_median"], 6)
        self.assertEqual(summary["first_arrow_floor_p90"], 6)
        self.assertEqual(summary["fraction_with_a_ten_floor_drought"], 0)

    def test_counts_a_drought_ending_at_floor_15_and_censors_missing_first_stack(self):
        self.assertEqual(summarize(loot_receipts(5), 1)["fraction_with_a_ten_floor_drought"], 1)
        no_arrow = summarize(loot_receipts(), 1)
        self.assertEqual(no_arrow["first_arrow_floor_p90"], ">15")
        self.assertEqual(no_arrow["fraction_with_arrows_by_floor_15"], 0)

    def test_incomplete_and_duplicate_surveys_are_not_evidence(self):
        rows = list(loot_receipts(1))
        for broken in (rows[1:], rows + rows[:1]):
            with self.assertRaises(ValueError):
                summarize(broken, 1)

    def test_item_stages_follow_rogue_generation(self):
        stages = {stage["id"]: stage for stage in
                  self.manifest["floor_activation"]["profiles"]["rogue.low_depth"]["stages"]}
        stage = stages["rogue.items"]
        chance = stage["chance"]["numerator"] / stage["chance"]["denominator"]
        weights = {row["archetype"]: row["weight"] for row in stage["bands"][0]["choices"]}
        expected = {item: stage["attempts"] * chance * weight / sum(weights.values())
                    for item, weight in weights.items()}
        treasure = stages["rogue.treasure_room"]["item_bands"][0]["choices"]
        ordinary = copy.deepcopy(stage["bands"][0]["choices"])
        [arrow] = [row for row in ordinary if row["archetype"] == "rogue.generated_arrow"]
        self.assertEqual(arrow["quantity"], {"kind": "uniform", "minimum": 8, "maximum": 15})
        arrow["weight"] = 84
        self.assertEqual(treasure, ordinary, "Arrow boost is ordinary-only")
        self.assertAlmostEqual(sum(expected.values()), 9 * 0.36)
        food = expected["rogue.ration"] + expected["rogue.fruit"]
        self.assertAlmostEqual(food, 9 * 0.36 * 1600 / sum(weights.values()))
        self.assertAlmostEqual(expected["rogue.ration"] / food, 0.9)
        self.assertAlmostEqual(expected["rogue.healing"], 9 * 0.36 * 338 / sum(weights.values()))
        drought = stages["rogue.food_drought"]
        # TOR's threshold counts earlier floors and places food when more than
        # it were foodless; Rogue's fourth foodless level is forced, so 2.
        self.assertEqual((drought["kind"], drought["threshold"]), ("food_drought", 2))
        self.assertEqual(set(drought["food"]), {"rogue.ration", "rogue.fruit"})
        self.assertEqual(stages["rogue.treasure_room"]["chance"], {"numerator": 1, "denominator": 20})
        # The committed stages are exactly the generator's current output.
        import rogue_item_table
        text = (PACKAGE / "scenario.toml").read_text(encoding="utf-8")
        self.assertEqual(rogue_item_table.rewrite(text), text)

    def test_only_listed_sources_differ_from_the_starter_package(self):
        items = load(PACKAGE / "catalog/items.toml")
        self.assertTrue(items["items"]["rogue.amulet_of_yendor"].pop("suspends_baseline_hunger"))
        self.assertEqual(items["items"]["rogue.scare_monster"].pop("drop_ward_ticks"), 10000)
        self.assertEqual(items["item_recipes"].pop("rogue.starting_shortbow"), {
            "definition": "rogue.shortbow",
            "equipment_generation": {"kind": "authored", "hit_enchantment": 1, "damage_enchantment": 0}})
        self.assertEqual(items, load(STARTER / "catalog/items.toml"))
        self.assertEqual((PACKAGE / "catalog/actors.toml").read_bytes(), (STARTER / "catalog/actors.toml").read_bytes())
        reference = load(STARTER / "catalog/bodies.toml")
        for name, body in reference["creatures"]["body_packages"].items():
            body["polymorph_eligible"] = name != "rogue.body.human"
        self.assertEqual(load(PACKAGE / "catalog/bodies.toml"), reference)
        # Species differ only in tuned values: Health, defense and accuracy
        # modifiers, the melee bonus and damage amounts. Orcs are greedy, as in
        # Rogue, where the starter package keeps them passive.
        def untuned(path):
            species = load(path / "catalog/creatures.toml")["creatures"]["species"]
            species["rogue.orc"]["behavior"]["disposition"] = "greedy"
            for row in species.values():
                row["modifiers"] = [modifier for modifier in row.get("modifiers", [])
                                    if not (modifier["op"].get("kind") == "add"
                                            and modifier["op"]["stat"]["kind"] in ("health", "defense"))
                                    and modifier["op"].get("kind") != "attribute_without_defense"]
                if "bonus" in row.get("melee", {}):
                    row["melee"]["bonus"] = 0
                for strike in row.get("melee", {}).get("strikes", []):
                    strike["riders"] = []  # signature riders are listed below
                    for effect in strike.get("on_success", []):
                        for component in effect.get("damage", {}).get("components", []):
                            # Damage amounts are tuned values (die size and bonus).
                            component["amount"] = "tuned"
            return species
        self.assertEqual(untuned(PACKAGE), untuned(STARTER))
        starter = {tuple(row["path"]): row for row in load(STARTER / "rules.toml")["overrides"]}
        tuned = {tuple(row["path"]): row for row in self.rules["overrides"]}
        self.assertLessEqual(set(starter), set(tuned))
        changed = sorted(path for path in starter if tuned[path] != starter[path])
        self.assertEqual(changed, [("abilities", "rogue.drain_vitality"),
                                   ("abilities", "rogue.energy_drain"),
                                   ("abilities", "rogue.wand_polymorph"),
                                   ("conditions", "rogue.confused"),
                                   ("constants", "default_abilities"), ("nutrition",)])
        self.assertEqual(sorted(set(tuned) - set(starter)), [
            ("abilities", "filch_charm", "strikes"), ("abilities", "filch_gold", "strikes"),
            ("constants", "polymorph_exact_roster"), ("growth", "threshold_base"), ("growth", "threshold_per_tier"), ("health_recovery",)])

    def test_confusion_lengthens_as_in_rogue(self):
        by_path = {tuple(row["path"]): row["value"] for row in self.rules["overrides"]}
        confused = by_path[("conditions", "rogue.confused")]
        self.assertEqual(confused["stacking"], {"kind": "extend"})
        self.assertEqual(confused["timing"], {"kind": "actor_active", "on_expiry": {"kind": "remove"}})

    def test_signature_effects_follow_rogue_rates(self):
        # Rider pairings measured by the encounter study against Rogue's
        # per-attack signature rates.
        by_path = {tuple(row["path"]): row["value"] for row in self.rules["overrides"]}

        def rider(path):
            [row] = by_path[path]["strikes"]["additional_riders"]
            return row["check"]
        self.assertEqual(rider(("abilities", "rogue.energy_drain")),
                         {"skill": {"kind": "named", "skill": "lore"}, "defense": "physical"})
        self.assertEqual(rider(("abilities", "rogue.drain_vitality")),
                         {"skill": {"kind": "named", "skill": "spellcasting"}, "defense": "cognitive"})
        natural = {"skill": {"kind": "natural_attack"}, "defense": "spiritual"}
        for ability in ("filch_gold", "filch_charm"):
            [row] = by_path[("abilities", ability, "strikes")]["additional_riders"]
            self.assertEqual(row["check"], natural)
            self.assertEqual(row["effects"][0]["kind"], "theft")
        species = load(PACKAGE / "catalog/creatures.toml")["creatures"]["species"]
        self.assertTrue(all(not strike["riders"] for strike in species["rogue.medusa"]["melee"]["strikes"]))

    def test_orcs_are_greedy_and_every_other_species_keeps_its_disposition(self):
        tuned = load(PACKAGE / "catalog/creatures.toml")["creatures"]["species"]
        starter = load(STARTER / "catalog/creatures.toml")["creatures"]["species"]
        self.assertEqual(tuned["rogue.orc"]["behavior"]["disposition"], "greedy")
        self.assertTrue(tuned["rogue.orc"]["behavior"]["gold"])
        self.assertEqual(starter["rogue.orc"]["behavior"]["disposition"], "passive")
        changed = [name for name in tuned
                   if tuned[name].get("behavior") != starter[name].get("behavior")]
        self.assertEqual(changed, ["rogue.orc"])

    def test_rogue_monsters_never_flee_on_low_health(self):
        # Rogue 5.4.4 has no monster flight: an attacked monster fights until it
        # dies. The scenario disables the mechanic; species keep their values.
        manifest = load(PACKAGE / "scenario.toml")
        self.assertIs(manifest["capabilities"]["low_health_flight"], False)
        starter = load(STARTER / "scenario.toml")
        self.assertNotIn("low_health_flight", starter.get("capabilities", {}))

    def test_rogue_value_tuning_in_rules(self):
        by_path = {tuple(row["path"]): row["value"] for row in self.rules["overrides"]}
        nutrition = by_path[("nutrition",)]
        # Rogue's food constants; healing never costs food.
        self.assertEqual((nutrition["initial"], nutrition["maximum"], nutrition["hungry_below"],
                          nutrition["weak_below"], nutrition["starve_at"]), (1300, 2000, 300, 150, -852))
        self.assertEqual({key: value for key, value in nutrition["regeneration_cost"].items()
                          if key != "denominator"}, {"health": 0, "stamina": 0, "focus": 0, "mana": 0})
        recovery = by_path[("health_recovery",)]

        def turns_per_hp(level):
            hd = level + 1  # the body's racial HD plus one Warrior HD per level
            period = recovery["base_period"] - recovery["reduction_per_hd"] * (hd - 1)
            return max(recovery["minimum_period"], period) / 100
        # Rogue's doctor: 21 - 2 x level turns per HP below level 8.
        for level in (1, 3, 5, 7):
            self.assertLessEqual(abs(turns_per_hp(level) - (21 - 2 * level)), 2.5, level)


if __name__ == "__main__":
    unittest.main()
