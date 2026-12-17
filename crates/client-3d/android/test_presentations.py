"""Presentation timing checks with overlapping Android display histories."""
import json
from pathlib import Path
import subprocess
import sys
import unittest

HERE = Path(__file__).resolve().parent


def history(*times, period=16_666_667):
    # Only the middle column indicates when the frame reached the display.
    return str(period) + "\n" + "".join(f"1 {t} 2\n" for t in times)


class Presentations(unittest.TestCase):
    def test_overlapping_histories_exclude_old_frames_and_pending_fences(self):
        from presentations import summarize
        result = summarize([
            history(1, 17_000_000, 50_000_000, 0, 2**63 - 1),
            history(17_000_000, 50_000_000, 83_400_000, 133_300_000),
            history(83_400_000, 133_300_000, 133_300_000, 200_000_000),
        ])
        self.assertEqual(result["intervals"], 3)
        self.assertEqual(result["refresh_counts"], {2: 1, 3: 1, 4: 1})
        self.assertEqual(result["p50_ms"], 49.9)
        self.assertEqual(result["p95_ms"], 66.7)
        self.assertEqual(result["fps"], 20.0)

    def test_refuse_missing_history_rate_changes_and_incomplete_samples(self):
        from presentations import summarize
        for samples in [
            ["Permission denied"],
            [history(0), history(1, 2)],
            [history(1, 2), history(3, 4)],
            [history(1), history(1, 2, period=8_333_333)],
            [history(1), history(1)],
        ]:
            with self.subTest(samples=samples), self.assertRaises(ValueError):
                summarize(samples)

    def test_cli_replays_a_capture_through_the_actual_process(self):
        import tempfile
        root = HERE.parents[2] / ".local"
        root.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=root) as directory:
            files = []
            for i, sample in enumerate([history(1), history(1, 33_333_334, 83_333_334)]):
                path = Path(directory) / f"{i}.txt"
                path.write_text(sample)
                files.append(path)
            report = subprocess.check_output(
                [sys.executable, HERE / "presentations.py", "--replay", *files])
            self.assertEqual(json.loads(report)["refresh_counts"], {"2": 1, "3": 1})


if __name__ == "__main__":
    unittest.main()
