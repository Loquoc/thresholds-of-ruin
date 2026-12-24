"""Propose Rogue species builds from Hit Dice, stats, ranks and talents.

A species in `scenarios/rogue` gets its Health, defense, accuracy and damage only from
the ordinary creature-building system: racial Hit Dice, birth attributes, and
the starting skills and purchases those Hit Dice pay for. It never carries a
Health, defense, accuracy or damage modifier, a melee bonus or a bonus on its
dice; `hidden_modifiers` names any that slip in, and a content test keeps the
list empty. Extra innate defense is the Tough Hide talent, bought with a Hit Die
point. The attribute and rank behind an attack join both its check and its
damage, for the adventurer and the foe alike.

This computes each build's expected hit chances, adventurer actions to kill and
foe damage per attack beside the Rogue targets, and lists the closest affordable alternatives. It is a
starting point only: rogue_encounter_study.py measures the real fights and
decides.

    python scripts/rogue_species_tuning.py --species JD
"""
import argparse
from functools import lru_cache
import math
from pathlib import Path
import tomllib

import rogue_reference_model as model
import rogue_reference_targets as reference

ROOT = Path(__file__).resolve().parents[1]
PACKAGE = ROOT / "scenarios/rogue"
DEFAULT_RULES = ROOT / "crates/simulation/data/default-ruleset.toml"
GOVERNING = {"heavy_weaponry": "strength", "light_weaponry": "speed"}
# Innate-defense talents: physical defense each, and the Hit Dice they need.
HIDES = {"rogue.tough_hide": (2, 1)}
BASE_DEFENSE = 10
RANK_CAP = ATTRIBUTE_CAP = 5
# The locked adventurer: +1/+1 mace, Strength 2, Physical defense 14, ring mail.
PLAYER_DEFENSE = 14
PLAYER_STRENGTH = 2
PLAYER_ARMOR = 2
MACE = {amount + 1: float(chance) for amount, chance in model.dice_distribution(2, 4).items()}


def hidden_modifiers(species):
    """Health, defense, accuracy or damage a species has without paying for it."""
    found = []
    for row in species.get("modifiers", []):
        operation = row["op"]
        if operation["kind"] == "attribute_without_defense":
            found.append("accuracy")
        elif operation["kind"] == "add" and operation["stat"]["kind"] in ("health", "defense"):
            found.append(operation["stat"]["kind"])
        elif operation["kind"] == "add" and "damage" in operation["stat"]["kind"]:
            found.append("damage")
    if species.get("melee", {}).get("bonus", 0):
        found.append("melee bonus")
    if any(count and bonus for count, _, bonus in natural_dice(species)):
        found.append("damage bonus")
    return found


@lru_cache(maxsize=None)
def at_least(need):
    """Chance that 3d6 reaches `need`."""
    return float(sum(chance for total, chance in model.dice_distribution(3, 6).items() if total >= need))


def player_rank(level):
    """Heavy Weaponry on the locked build's growth schedule."""
    return 2 + (level >= 3) + (level >= 7) + (level >= 11)


@lru_cache(maxsize=None)
def health_distribution(die, hit_dice, strength):
    """The first Hit Die is maximum; later ones roll; Strength adds once."""
    total = {die + strength: 1.0}
    for _ in range(hit_dice - 1):
        following = {}
        for health, chance in total.items():
            for face in range(1, die + 1):
                following[health + face] = following.get(health + face, 0) + chance / die
        total = following
    return total


@lru_cache(maxsize=None)
def landed_blows(die, hit_dice, strength, player_attack):
    """Mace blows that kill, each adding the adventurer's attribute and rank."""
    blow = {amount + player_attack: chance for amount, chance in MACE.items()}
    return reference.expected_actions_to_kill(health_distribution(die, hit_dice, strength), blow)


def landed_damage(strikes, attack):
    """Mean damage through ring mail when every strike of an attack lands."""
    return sum(float(chance) * max(0, amount + attack - PLAYER_ARMOR)
               for count, sides in strikes if count
               for amount, chance in model.dice_distribution(count, sides).items())


def predict(target, die, hit_dice, strength, speed, attack, hide=0, strikes=()):
    """(adventurer hit chance, adventurer actions to kill, foe hit chance, foe damage per attack)."""
    defense = BASE_DEFENSE + strength + speed + hide
    player_attack = PLAYER_STRENGTH + player_rank(target.player_level)
    hit = at_least(defense - player_attack - 1)
    foe = at_least(PLAYER_DEFENSE - attack)
    return (hit, landed_blows(die, hit_dice, strength, player_attack) / hit, foe,
            foe * landed_damage(strikes, attack))


def wanted(target):
    foe = (sum(target.foe_hits) / len(target.foe_hits) if target.foe_hits
           else float(reference.hit_chance(target.foe_level, reference.PLAYER_AC)))
    return target.player_hit, target.player_actions_to_kill, foe, target.foe_damage_per_action


def cost(predicted, target):
    return sum(math.log(max(got, 0.01) / want) ** 2 for got, want in zip(predicted, wanted(target)) if want)


def natural_dice(species, talents=None):
    """(count, sides, bonus) of each natural strike's wounding roll, (0, 0, 0) for none.

    With `talents`, only the strikes those talents unlock.
    """
    found = []
    for strike in species.get("melee", {}).get("strikes", []):
        if talents is not None and "unlock" in strike and strike["unlock"] not in talents:
            continue
        rolls = [component["amount"]["dice"] for effect in strike["on_success"] if effect["kind"] == "damage"
                 for component in effect["damage"]["components"] if "dice" in component["amount"]]
        found += [(roll["count"], roll["sides"], roll["bonus"]) for roll in rolls] or [(0, 0, 0)]
    return found


def purchases(actor):
    """Purchased talents and skill ranks, starting skills included."""
    ranks = {skill: 1 for skill in actor["creature"]["starting_skills"]}
    talents = []
    for row in actor["creature"]["hit_dice"]:
        for purchase in row["purchases"]:
            selection = purchase["selection"]
            if selection["kind"] == "skill_rank":
                ranks[selection["skill"]] = ranks.get(selection["skill"], 0) + 1
            else:
                talents.append(selection["talent"])
    return talents, ranks


def current(target, species, actor, die):
    """The committed build in the terms `predict` takes."""
    talents, ranks = purchases(actor)
    skill = species["melee"]["skill"]
    stats = species["attributes"]
    return {"die": die, "hit_dice": len(actor["creature"]["hit_dice"]),
            "strength": stats["strength"], "speed": stats["speed"],
            "attack": stats[GOVERNING[skill]] + ranks.get(skill, 0),
            "hide": sum(HIDES[talent][0] for talent in talents if talent in HIDES),
            "strikes": tuple((count, sides) for count, sides, _ in natural_dice(species, talents))}


def candidates(target, die, required, minimum_dice, speeds=(2, 2), limit=5, strikes=()):
    """Closest builds with these strikes whose points cover `required` talents, ranks and hides."""
    found = []
    for hit_dice in range(minimum_dice, 21):
        for strength in range(ATTRIBUTE_CAP + 1):
            for speed in range(speeds[0], speeds[1] + 1):
                for hides in range(len(HIDES) + 1):
                    if any(need > hit_dice for _, need in list(HIDES.values())[:hides]):
                        continue
                    hide = sum(amount for amount, _ in list(HIDES.values())[:hides])
                    for skill, attribute in (("heavy_weaponry", strength), ("light_weaponry", speed)):
                        for rank in range(RANK_CAP + 1):
                            # The first rank is a starting skill.
                            if required + hides + max(0, rank - 1) > hit_dice:
                                continue
                            predicted = predict(target, die, hit_dice, strength, speed,
                                                attribute + rank, hide, strikes)
                            found.append((cost(predicted, target), hit_dice, strength, speed, hides,
                                          skill, rank, predicted))
    return sorted(found)[:limit]


def load():
    def read(path):
        return tomllib.loads(path.read_text(encoding="utf-8"))
    dice = {row["id"]: row["health_die"] for row in read(DEFAULT_RULES)["creature_types"]}
    return (read(PACKAGE / "catalog/creatures.toml")["creatures"]["species"],
            read(PACKAGE / "catalog/actors.toml")["actors"], dice)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--species", default=model.POPULATION_ORDER)
    args = parser.parse_args(argv)
    species, actors, dice = load()
    for target in reference.targets():
        if target.glyph not in args.species:
            continue
        name = "rogue." + target.species.replace(" ", "_")
        row, actor = species[name], actors[name]
        build = current(target, row, actor, dice[row["kind"]])
        talents, _ = purchases(actor)
        required = [talent for talent in talents if talent not in HIDES]
        print(f"{target.glyph} {target.species}: wanted (hit, kill, foe hit, damage) "
              + " ".join(f"{value:.2f}" for value in wanted(target)))
        print("  now ", build, " ".join(f"{value:.2f}" for value in predict(target, **build)))
        speed = row["attributes"]["speed"]
        for score, hit_dice, strength, fast, hides, skill, rank, predicted in candidates(
                target, build["die"], len(required), 1, (speed, speed), strikes=build["strikes"]):
            print(f"  {score:.3f} HD {hit_dice} Str {strength} Spd {fast} hides {hides} {skill} {rank}:",
                  " ".join(f"{value:.2f}" for value in predicted))


if __name__ == "__main__":
    main()
