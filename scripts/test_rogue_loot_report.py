"""The matched survey treats missing and censored evidence explicitly."""
import unittest

from rogue_loot_report import ARROW, BOW, summarize


def receipts(first_arrow_floor=None):
    for depth in range(1, 16):
        yield {
            "seed": 0, "depth": depth,
            "ordinary": {ARROW: int(depth == first_arrow_floor), BOW: 1, "rogue.ration": 2},
            "ordinary_failed": {ARROW: 1} if depth == 2 else {},
            "treasure_arrow_stacks": 1, "carried_arrow_stacks": 0, "arrow_traps": 2,
        }


class RogueLootReportTests(unittest.TestCase):
    def test_separates_authoritative_ordinary_placements_from_other_sources(self):
        summary = summarize(receipts(6), 1)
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
        self.assertEqual(summarize(receipts(5), 1)["fraction_with_a_ten_floor_drought"], 1)
        no_arrow = summarize(receipts(), 1)
        self.assertEqual(no_arrow["first_arrow_floor_p90"], ">15")
        self.assertEqual(no_arrow["fraction_with_arrows_by_floor_15"], 0)

    def test_incomplete_and_duplicate_surveys_are_not_evidence(self):
        rows = list(receipts(1))
        for broken in (rows[1:], rows + rows[:1]):
            with self.assertRaises(ValueError):
                summarize(broken, 1)
