"""Independent exact oracles for reviewed 21-, 24- and 26-species input.

This is an input adapter contract, not a candidate population or a live-package
loader. Expected selector mass, ordering and policies never come from supplied
content. This pins population policy, not arbitrary supplied catalog/rules
bytes. The generator retains and fingerprints the full declared source closure,
resolved package rules and dependency identities, while still emitting its
retained eighteen-species population.
"""
import copy
import math


# Pinned Rogue selector c7c119f893bd2f8255f2ad78d58a32664ddb9a97.
# Retain historical choice order, appending O/L/N rather than reordering streams.
SELECTOR = "KEBSHIROZLCQANYFTWPXUMVGJD"
ORDER = tuple(zip("KEBSHIRZCQYFTWUVGJOLN", (
    "kestrel", "emu", "bat", "snake", "hobgoblin", "ice_monster",
    "rattlesnake", "zombie", "centaur", "quagga", "yeti", "venus_flytrap",
    "troll", "wraith", "black_unicorn", "vampire", "griffin", "jabberwock",
    "orc", "leprechaun", "nymph"), strict=True))


def reviewed_twenty_one_activation():
    """Build fresh expected values without importing the candidate's band table."""
    stock = {glyph: {"version": 1, "pool": "rogue.vampire_supplies",
                     "chance": {"numerator": numerator, "denominator": denominator}}
             for glyph, numerator, denominator in (
                 ("C", 3, 20), ("Y", 3, 10), ("T", 1, 2),
                 ("V", 1, 5), ("G", 1, 5), ("J", 7, 10))}
    stock["L"] = {"version": 1, "pool": "rogue.leprechaun_gold",
                  "chance": {"numerator": 1, "denominator": 1}}

    def choices(depth):
        # Fifty equiprobable outcomes: a normal index owns five, each of the
        # five low/high boundary replacements owns one. Normalize exactly.
        mass = dict.fromkeys((glyph for glyph, _ in ORDER), 0)
        for offset in range(10):
            index = depth + offset - 6
            indices = range(5) if index < 0 else range(21, 26) if index > 25 else (index,)
            for selected in indices:
                glyph = SELECTOR[selected]
                if glyph in mass:
                    mass[glyph] += 5 // len(indices)
        divisor = math.gcd(*mass.values())
        result = []
        for glyph, name in ORDER:
            if mass[glyph]:
                choice = {"archetype": "rogue." + name, "weight": mass[glyph] // divisor}
                if glyph in stock:
                    choice["carried_loot"] = copy.deepcopy(stock[glyph])
                result.append(choice)
        return result

    bands = []
    for depth in range(1, 31):
        authored = choices(depth)
        if bands and bands[-1]["choices"] == authored:
            bands[-1]["depth"]["maximum"] = depth
        else:
            bands.append({"depth": {"kind": "finite", "minimum": depth, "maximum": depth},
                          "choices": authored})
    bands.append({"depth": {"kind": "open", "minimum": 31}, "choices": choices(31)})

    def singleton(archetype):
        return [{"depth": {"kind": "open", "minimum": 1},
                 "choices": [{"archetype": archetype, "weight": 1}]}]

    quantity = {"kind": "depth_scaled_uniform", "minimum": 2,
                "maximum_base": 51, "per_depth": 10}
    stages = [{"id": "rogue.eight_species_foes", "version": 1, "kind": "actors",
               "count": [4, 4], "bands": bands, "ai": "rogue_hostile",
               "depth_growth": {"kind": "racial_after", "depth": 26},
               "avoid_protagonist_sight": True}]
    stages.extend({"id": identity, "version": 1, "kind": "items", "count": [1, 1],
                   "bands": singleton(archetype), "quantity": count}
                  for identity, archetype, count in (
                      ("rogue.bandages", "rogue.clean_bandage", 2),
                      ("rogue.rations", "rogue.ration", 1),
                      ("rogue.restore_strength", "rogue.restore_strength", 1)))
    stages.append({"id": "rogue.room_gold", "version": 1, "kind": "room_items",
                   "chance": {"numerator": 1, "denominator": 2},
                   "bands": singleton("rogue.gold"), "quantity": copy.deepcopy(quantity)})
    return {"version": 1, "protagonist": "selected_character",
            "families": {"dungeon": "rogue.low_depth"},
            "profiles": {"rogue.low_depth": {"version": 1, "stages": stages}},
            "carried_item_pools": {
                "rogue.vampire_supplies": {"version": 1, "choices": [
                    {"archetype": "rogue.ration", "weight": 1, "quantity": 1},
                    {"archetype": "rogue.clean_bandage", "weight": 1, "quantity": 1}]},
                "rogue.leprechaun_gold": {"version": 1, "choices": [
                    {"archetype": "rogue.gold", "weight": 1, "quantity": quantity}]}}}


def reviewed_twenty_four_activation():
    """Add M/P/X from the pinned selector, preserving the exact21 contract.

    Only the independently authored policy above is reused, never a supplied
    package. M is in the upper-clamp replacement set and retains its open tail.
    """
    activation = reviewed_twenty_one_activation()
    stage = activation["profiles"]["rogue.low_depth"]["stages"][0]
    order = (*ORDER, ("M", "medusa"), ("P", "phantom"), ("X", "xeroc"))
    stock = {choice["archetype"]: copy.deepcopy(choice["carried_loot"])
             for band in stage["bands"] for choice in band["choices"] if "carried_loot" in choice}
    for name, numerator, denominator in (("medusa", 2, 5), ("xeroc", 3, 10)):
        stock["rogue." + name] = {"version": 1, "pool": "rogue.vampire_supplies",
                                  "chance": {"numerator": numerator, "denominator": denominator}}
    bands = []
    for depth in range(1, 32):
        mass = dict.fromkeys((glyph for glyph, _ in order), 0)
        for offset in range(10):
            index = depth + offset - 6
            indices = range(5) if index < 0 else range(21, 26) if index > 25 else (index,)
            for selected in indices:
                glyph = SELECTOR[selected]
                if glyph in mass:
                    mass[glyph] += 5 // len(indices)
        divisor = math.gcd(*mass.values())
        choices = []
        for glyph, name in order:
            if mass[glyph]:
                identity = "rogue." + name
                choice = {"archetype": identity, "weight": mass[glyph] // divisor}
                if identity in stock:
                    choice["carried_loot"] = copy.deepcopy(stock[identity])
                choices.append(choice)
        if depth < 31 and bands and bands[-1]["choices"] == choices:
            bands[-1]["depth"]["maximum"] = depth
        else:
            bounds = ({"kind": "open", "minimum": depth} if depth == 31 else
                      {"kind": "finite", "minimum": depth, "maximum": depth})
            bands.append({"depth": bounds, "choices": choices})
    stage["bands"] = bands
    return activation


def reviewed_twenty_six_activation():
    """Add A/D without changing the historical conditional input contracts.

    All 26 source choices are now present, so no probability mass is discarded.
    The depth-31 Dragon outcome is still direct; the uniform tail starts at 32.
    Current finite magic and equipment stock appends after the five unchanged legacy stages.
    """
    activation = reviewed_twenty_four_activation()
    stage = activation["profiles"]["rogue.low_depth"]["stages"][0]
    order = (*ORDER, ("M", "medusa"), ("P", "phantom"), ("X", "xeroc"),
             ("A", "aquator"), ("D", "dragon"))
    stock = {choice["archetype"]: copy.deepcopy(choice["carried_loot"])
             for band in stage["bands"] for choice in band["choices"] if "carried_loot" in choice}
    stock["rogue.dragon"] = {"version": 1, "pool": "rogue.vampire_supplies",
                             "chance": {"numerator": 1, "denominator": 1}}
    # Provisional TOR tuning: ordinary paid ranks 3/4/5, not automatic HD ranks.
    advancement = [{"ordinal": ordinal, "purchases": [{"pool": "advancement", "selection": {
        "kind": "skill_rank", "skill": "breath"}}]} for ordinal in (15, 20, 25)]
    bands = []
    for depth in range(1, 33):
        mass = dict.fromkeys(SELECTOR, 0)
        for offset in range(10):
            index = depth + offset - 6
            indices = range(5) if index < 0 else range(21, 26) if index > 25 else (index,)
            for selected in indices:
                mass[SELECTOR[selected]] += 5 // len(indices)
        divisor = math.gcd(*mass.values())
        choices = []
        for glyph, name in order:
            if mass[glyph]:
                identity = "rogue." + name
                choice = {"archetype": identity, "weight": mass[glyph] // divisor}
                if identity in stock:
                    choice["carried_loot"] = copy.deepcopy(stock[identity])
                if glyph == "D":
                    choice["advancement"] = copy.deepcopy(advancement)
                choices.append(choice)
        bounds = ({"kind": "open", "minimum": depth} if depth == 32 else
                  {"kind": "finite", "minimum": depth, "maximum": depth})
        bands.append({"depth": bounds, "choices": choices})
    stage["bands"] = bands
    # Independently reviewed provisional TOR stock, not Rogue's probability
    # table. Keep these last so the existing deterministic streams stay owned.
    activation["profiles"]["rogue.low_depth"]["stages"].extend(
        {"id": identity, "version": 1, "kind": "items", "count": [1, 1],
         "bands": [{"depth": {"kind": "open", "minimum": 1},
                    "choices": [{"archetype": "rogue." + name, "weight": 1}
                                for name in names]}], "quantity": 1}
        for identity, names in (
            ("rogue.magic_potions", ("healing", "confusion", "blindness", "poison", "see_invisible", "extra_healing", "levitation")),
            ("rogue.magic_scrolls", ("identify_potion", "identify_scroll", "identify_wand", "sleep", "teleportation")),
            ("rogue.magic_devices", ("wand_fire", "wand_cold", "wand_lightning", "wand_invisibility", "wand_haste", "wand_slow", "wand_teleport_away", "wand_teleport_to")),
            ("rogue.equipment", ("generated_mace", "long_sword", "dagger", "two_handed_sword", "spear",
                                 "leather_armor", "generated_ring_mail", "studded_leather", "scale_mail",
                                 "chain_mail", "splint_mail", "banded_mail", "plate_mail", "shortbow")),
            ("rogue.equipment_scrolls", ("enchant_armor", "protect_armor", "enchant_weapon", "remove_curse",
                                        "identify_weapon", "identify_armor"))))
    # One finite stack attempt; six arrows is explicit provisional TOR tuning.
    activation["profiles"]["rogue.low_depth"]["stages"].append({
        "id": "rogue.ammunition", "version": 1, "kind": "items", "count": [1, 1],
        "bands": [{"depth": {"kind": "open", "minimum": 1},
                   "choices": [{"archetype": "rogue.arrow", "weight": 1}]}], "quantity": 6})
    # Approved append-only ring stock, including searching; keep weights independent.
    activation["profiles"]["rogue.low_depth"]["stages"].append({
        "id": "rogue.rings", "version": 1, "kind": "items", "count": [1, 1], "quantity": 1,
        "bands": [{"depth": {"kind": "open", "minimum": 1}, "choices": [
            {"archetype": "rogue.ring_" + name, "weight": weight} for name, weight in (
                ("protection", 9), ("add_strength", 9), ("sustain_strength", 5),
                ("see_invisible", 10), ("adornment", 1), ("dexterity", 8),
                ("increase_damage", 8), ("regeneration", 4), ("slow_digestion", 9),
                ("maintain_armor", 5), ("searching", 5), ("teleportation", 5),
                ("stealth", 7), ("aggravation", 10))]}]})
    activation["profiles"]["rogue.low_depth"]["stages"].append({
        "id": "rogue.control_scrolls", "version": 1, "kind": "items", "count": [1, 1], "quantity": 1,
        "bands": [{"depth": {"kind": "open", "minimum": 1}, "choices": [
            {"archetype": "rogue." + name, "weight": 1} for name in (
                "aggravate_monster", "create_monster", "hold_monster", "monster_confusion", "scare_monster")]}]})
    activation["wandering"] = {
        "stage_id": "rogue.eight_species_foes",
        "excluded_wandering_content": ["rogue.dragon", "rogue.ice_monster", "rogue.leprechaun",
                                       "rogue.nymph", "rogue.venus_flytrap", "rogue.xeroc"],
        "initial_delay": [6700, 7300], "retry_ticks": 400,
        "chance": {"numerator": 1, "denominator": 6}, "living_cap": 8}
    return activation


def reviewed_live_activation():
    """Append the approved live content; retain all historical source oracles."""
    activation = reviewed_twenty_six_activation()
    stages = activation["profiles"]["rogue.low_depth"]["stages"]
    stages.append({"id": "rogue.expanded_stock", "version": 1, "kind": "items",
        "count": [0, 1], "quantity": 1,
        "bands": [{"depth": {"kind": "open", "minimum": 1}, "choices": [
            {"archetype": "rogue." + name, "weight": 1} for name in (
                "haste", "gain_strength", "raise_level", "hallucination", "monster_detection",
                "magic_detection", "food_detection", "magic_mapping", "wand_nothing", "wand_light",
                "wand_drain_life", "wand_cancellation", "wand_magic_missile", "wand_polymorph",
                "fruit", "dart", "shuriken")]}]})
    stages.append({"id": "rogue.treasure_room", "version": 1, "kind": "room_cluster",
        "chance": {"numerator": 1, "denominator": 20}, "item_count": [2, 4], "actor_count": [1, 3],
        "quantity": 1, "actor_depth_offset": 1, "ai": "rogue_hostile",
        "depth_growth": {"kind": "racial_after", "depth": 26}, "avoid_protagonist_sight": False,
        "item_bands": [{"depth": {"kind": "open", "minimum": 1}, "choices": [
            {"archetype": "rogue." + name, "weight": 1}
            for name in ("gold", "healing", "fruit", "dart", "shuriken")]}],
        "actor_bands": copy.deepcopy(stages[0]["bands"])})
    return activation


def reviewed_birth_item_pool():
    """Independent pinned numeric fixture, never the live catalog/generator."""
    import json
    from pathlib import Path
    reference = json.loads((Path(__file__).parent / "fixtures/rogue-birth-item-reference.json").read_text())
    return {"version": 1, "choices": [
        {"archetype": "rogue.generated_arrow" if row["archetype"] == "rogue.arrow" else row["archetype"], "weight": group["weight"] * row["weight"],
         "quantity": copy.deepcopy(row["quantity"])}
        for group in reference["categories"] for row in group["choices"]]}


def reviewed_birth_inventory_activation():
    """Explicit new policy layered on immutable pre-birth live expectations."""
    activation = reviewed_live_activation()
    activation["carried_item_pools"]["rogue.vampire_supplies"] = reviewed_birth_item_pool()
    for stage in activation["profiles"]["rogue.low_depth"]["stages"]:
        for bands in (stage.get("bands", []), stage.get("actor_bands", []), stage.get("item_bands", [])):
            for band in bands:
                for row in band["choices"]:
                    if row["archetype"] in ("rogue.nymph", "rogue.orc"):
                        numerator, denominator = (1, 1) if row["archetype"] == "rogue.nymph" else (3, 20)
                        row["carried_loot"] = {"version": 1, "pool": "rogue.vampire_supplies",
                                               "chance": {"numerator": numerator, "denominator": denominator}}
                    if row["archetype"] == "rogue.arrow":
                        row["archetype"] = "rogue.generated_arrow"
                    if row["archetype"] == "rogue.dagger":
                        row["quantity"] = {"kind": "uniform", "minimum": 2, "maximum": 5}
    return activation


def reviewed_natural_rest_activation():
    """Current authored rest roster without revising prior exact oracles."""
    activation = reviewed_birth_inventory_activation()
    activation["profiles"]["rogue.low_depth"]["naturally_resting"] = [
        "rogue.bat", "rogue.centaur", "rogue.ice_monster", "rogue.jabberwock",
        "rogue.leprechaun", "rogue.nymph", "rogue.phantom", "rogue.wraith",
        "rogue.yeti",
    ]
    return activation
