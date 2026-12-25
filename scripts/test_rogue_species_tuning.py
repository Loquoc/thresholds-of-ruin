"""Species builds are priced from Hit Dice, stats, ranks and talents alone."""
from types import SimpleNamespace
import unittest

import rogue_species_tuning as tuning


def target(level=1, hit=0.5, kill=2.0, foe=0.5):
    return SimpleNamespace(player_level=level, player_hit=hit, player_actions_to_kill=kill,
                           foe_hits=[foe], foe_level=1, foe_damage_per_action=0)


class SpeciesTuning(unittest.TestCase):
    def test_unpaid_health_defense_accuracy_and_damage_are_named(self):
        def add(stat):
            return {"scope": "always", "op": {"kind": "add", "stat": stat, "value": 1}}
        flag = {"scope": "always", "op": {"kind": "flag", "flag": "natural_sequence"}}
        self.assertEqual(tuning.hidden_modifiers({"modifiers": [flag], "melee": {"bonus": 0}}), [])
        self.assertEqual(tuning.hidden_modifiers({}), [])
        self.assertEqual(tuning.hidden_modifiers({
            "modifiers": [add({"kind": "health"}), add({"kind": "defense", "defense": "physical"}),
                          {"scope": "always", "op": {"kind": "attribute_without_defense"}}],
            "melee": {"bonus": -1}}), ["health", "defense", "accuracy", "melee bonus"])

        def strike(bonus):
            return {"on_success": [{"kind": "damage", "damage": {"components": [
                {"amount": {"kind": "rolled", "dice": {"count": 1, "sides": 8, "bonus": bonus}}}]}}]}
        self.assertEqual(tuning.hidden_modifiers({"melee": {"bonus": 0, "strikes": [strike(0)]}}), [])
        self.assertEqual(tuning.hidden_modifiers({
            "modifiers": [add({"kind": "attack_damage_roll_bonus"})],
            "melee": {"bonus": 0, "strikes": [strike(0), strike(2)]}}), ["damage", "damage bonus"])

    def test_health_is_a_full_first_die_plus_rolled_dice_plus_strength(self):
        self.assertEqual(tuning.health_distribution(8, 1, 3), {11: 1.0})
        two = tuning.health_distribution(8, 2, 0)
        self.assertEqual((min(two), max(two), len(two)), (9, 16, 8))
        self.assertAlmostEqual(sum(two.values()), 1)

    def test_prediction_by_hand(self):
        # Defense 10 + 1 + 2 + 2 against Strength 2, rank 2 and the +1 mace needs
        # 10 on 3d6 (135 of 216); attack 4 against defense 14 is the same roll.
        hit, kill, foe, damage = tuning.predict(target(), 8, 1, 1, 2, 4, hide=2, strikes=((1, 2), (0, 0)))
        self.assertAlmostEqual(hit, 135 / 216)
        self.assertAlmostEqual(foe, 135 / 216)
        # 2d4 + 1 with attribute and rank 4 deals 7 to 13: 9 Health survives one
        # blow only on a 7 or 8 (3 of 16), and never two.
        self.assertAlmostEqual(kill * hit, 1 + 3 / 16)
        # 1d2 + 4 less the ring mail's 2 averages 3.5.
        self.assertAlmostEqual(damage, 3.5 * 135 / 216)

    def test_candidates_spend_no_more_points_than_their_hit_dice(self):
        rows = tuning.candidates(target(), 8, 1, 1, limit=10_000)
        for _, hit_dice, _, _, hides, _, rank, _ in rows:
            self.assertLessEqual(1 + hides + max(0, rank - 1), hit_dice)
        self.assertEqual([row[0] for row in rows], sorted(row[0] for row in rows))

    def test_committed_builds_match_their_targets(self):
        species, actors, dice = tuning.load()
        for row in tuning.reference.targets():
            if row.foe_level < 3:
                continue  # A full first Hit Die outweighs Rogue's one or two.
            name = "rogue." + row.species.replace(" ", "_")
            build = tuning.current(row, species[name], actors[name], dice[species[name]["kind"]])
            with self.subTest(species=row.species):
                for got, want in zip(tuning.predict(row, **build), tuning.wanted(row)):
                    if want:
                        self.assertLess(abs(got / want - 1), 0.4)


if __name__ == "__main__":
    unittest.main()
