"""Bounded ordinary package for the projectile application boundary.

Uses production Rogue abilities, expertise and item payloads. Encounter-only
changes remove random equipment birth and give the stationary external target
ample Health and low defense, so this is acceptance, never balance evidence.
"""
import shutil
import subprocess
import tomllib

from arena_matrix import toml_source
from rogue_roster_package import PRODUCTION, encounter


def projectile_package(test, *, short_ranges=False, primary_dagger=False, cursed_dagger=False,
                       offhand_mace=False, off_axis_target=False, occupied_landing=False,
                       miss_kestrel=False, ground_arrows=0, elevated_kestrel=False, unexamined_carried_arrows=False,
                       flyby_lit=None, recovery_piles=False, distinct_arrow_recipes=False, rolled_ground=False):
    flyby = flyby_lit is not None
    species_id = "kestrel" if miss_kestrel or elevated_kestrel or flyby else "emu"
    height = 3 if flyby else 6 if short_ranges or elevated_kestrel else 2
    manifest, region = encounter(species_id, height=height, autonomous=flyby)
    if flyby:
        region.update(size=[10, 5, height], lit=flyby_lit, walls=[[3, 2, z] for z in range(height)])
        region["anchors"]["start"] = [1, 1, 0]
        region["actors"][0]["at"] = [5, 3, 1]
    elif elevated_kestrel:
        region["actors"][0]["at"] = [3, 2, 0]
    elif miss_kestrel:
        region["actors"][0]["at"] = [4, 2, 0]
    elif off_axis_target:
        region["actors"][0]["at"] = [4, 1, 0]
    if occupied_landing:
        # A miss can recover anywhere within one square of the trace end.
        # Preserve a distinct existing glyph in every possible landing column.
        region["items"] = [
            {"id": 30 + x + 7 * y, "at": [x, y, 0], "archetype": "rogue.gold"}
            for x in range(3, 6) for y in range(2, 5)
        ]
    if recovery_piles:
        # A three-cell eastbound shot from start ends at (4, 2). Give
        # each possible neighboring landing one identical unowned pile.
        region["actors"] = []
        region["items"] = [
            {"id": 60 + x + 7 * y, "at": [x, y, 0], "archetype": "rogue.arrow", "quantity": 3}
            for x in range(3, 6) for y in range(1, 4)
        ]
    if distinct_arrow_recipes:
        region["items"] = [
            {"id": 51, "at": [1, 2, 0], "archetype": "rogue.arrow", "quantity": 26},
            {"id": 52, "at": [1, 2, 0], "archetype": "rogue.generated_arrow", "quantity": 11},
            {"id": 53, "at": [1, 2, 0], "archetype": "rogue.generated_arrow", "quantity": 14},
        ]
    if ground_arrows:
        region.setdefault("items", []).append(
            {"id": 51, "at": [1, 2, 0], "archetype": "rogue.generated_arrow" if rolled_ground else "rogue.arrow",
             "quantity": ground_arrows}
        )
    manifest["id"] = "projectile-client-acceptance"
    character = manifest["characters"][0]
    character["known_identities"] += ["item.weapon.dagger", "item.weapon.shortbow", "item.weapon.arrow"]
    # Socket 10 is the ordinary secondary weapon socket. Its nonzero Focus
    # price makes cancellation/payment observable with unchanged Rogue rules.
    character["loadout"] = [
        {"archetype": "rogue.dagger", "quantity": 1, "equipped_slot": 0 if primary_dagger else 10},
        {"archetype": "rogue.shortbow", "quantity": 1},
        {"archetype": "rogue.arrow", "quantity": 6},
    ]
    if distinct_arrow_recipes:
        character["loadout"].pop()
    if unexamined_carried_arrows:
        character["loadout"].pop()
        region.setdefault("items", []).append(
            {"id": 52, "at": [1, 2, 0], "archetype": "rogue.arrow", "quantity": 6}
        )
    if elevated_kestrel or flyby or recovery_piles:
        # Start at the ordinary firing boundary without unrelated equip work.
        character["loadout"] = [
            {"archetype": "rogue.shortbow", "quantity": 1, "equipped_slot": 0},
            {"archetype": "rogue.arrow", "quantity": 6},
        ]
    if offhand_mace:
        character["loadout"].append({"archetype": "rogue.mace", "quantity": 1, "equipped_slot": 10})
    package = test.directory / "projectile-client-acceptance"
    (package / "regions").mkdir(parents=True)
    (package / "catalog").mkdir()
    for module in manifest["modules"]:
        shutil.copy2(PRODUCTION / module, package / module)
    shutil.copy2(PRODUCTION / "rules.toml", package / "rules.toml")
    species_path = package / "catalog/creatures.toml"
    species = tomllib.loads(species_path.read_text(encoding="utf-8"))
    specimen = species["creatures"]["species"]["rogue." + species_id]
    # Keep the production flying capability for the elevated witness.
    original_modifiers = specimen["modifiers"] if elevated_kestrel else []
    specimen["modifiers"] = [*original_modifiers,
        {"scope": "always", "op": {"kind": "add", "stat": {"kind": "health"}, "value": 100}},
        {"scope": "always", "op": {"kind": "add", "stat": {"kind": "defense", "defense": "physical"}, "value": 100 if miss_kestrel else -100}},
    ]
    if flyby:
        specimen["behavior"]["idle"] = "wait"
    species_path.write_text(toml_source(species), encoding="utf-8", newline="\n")
    items_path = package / "catalog/items.toml"
    items = tomllib.loads(items_path.read_text(encoding="utf-8"))
    if distinct_arrow_recipes or rolled_ground:
        # Force a mundane result without relying on the random sequence of the encounter.
        policy = items["item_recipes"]["rogue.generated_arrow"]["equipment_generation"]
        policy.update(curse_percent=0, enchant_percent=0)
    for name in ("rogue.dagger", "rogue.shortbow"):
        items["item_recipes"].pop(name)
    if cursed_dagger:
        items["item_recipes"]["rogue.dagger"] = {
            "definition": "rogue.dagger", "equipment_generation": {"kind": "cursed"}}
    if short_ranges:
        # Keep the inside and outside boundaries of both deliveries in sight.
        dagger = items["items"]["rogue.dagger"]["equipment"]["weapon_profile"]
        thrown = next(trait for trait in dagger["base_traits"] if trait["kind"] == "thrown")
        thrown["range"] = {"short_feet": 5, "long_feet": 10}
        bow = items["items"]["rogue.shortbow"]["equipment"]["weapon_profile"]
        bow["launcher"]["range"] = {"short_feet": 10, "long_feet": 15}
    items_path.write_text(toml_source(items), encoding="utf-8", newline="\n")
    (package / "scenario.toml").write_text(toml_source(manifest), encoding="utf-8", newline="\n")
    (package / "regions/1.toml").write_text(toml_source(region), encoding="utf-8", newline="\n")
    result = subprocess.run([test.bin / ("tor-scenario" + test.suffix), "validate", package],
                            capture_output=True, text=True, encoding="utf-8", timeout=30)
    test.assertEqual(result.returncode, 0, result.stderr)
    return package
