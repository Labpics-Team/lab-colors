import csv
import hashlib
import json
import tempfile
import unittest
from collections import Counter
from pathlib import Path

from PIL import Image
import numpy as np

from generate_cleanliness_spatial_pilot import (
    CONTRASTS, PALETTES, assert_design, generate, schedule, rgb_stats,
)


class SpatialPilotTests(unittest.TestCase):
    def test_schedule_is_counterbalanced_and_has_no_observations(self):
        a, b = schedule(19, 0), schedule(19, 1)
        self.assertEqual(len(a), 20)
        self.assertEqual(len({t["trial_id"] for t in a}), 20)
        self.assertEqual([t["trial_id"] for t in a], [t["trial_id"] for t in b])
        for x, y in zip(a, b):
            self.assertEqual((x["left"], x["right"]), (y["right"], y["left"]))
            self.assertEqual(x["response"], "")
        counts = Counter((x["palette"], x["contrast"]) for x in a)
        for palette in PALETTES:
            for contrast in CONTRASTS:
                self.assertEqual(counts[palette, contrast],
                                 2 if contrast == "arrangement-at-fixed-edges" else 1)
            repeated = [x for x in a if x["palette"] == palette and x["contrast"] == "arrangement-at-fixed-edges"]
            self.assertEqual(repeated[0]["left"], repeated[1]["right"])

    def test_actual_pngs_match_and_are_reproducible(self):
        with tempfile.TemporaryDirectory() as tmp:
            a, b = Path(tmp)/"a", Path(tmp)/"b"
            self.assertEqual(generate(a, 19, 0), 20)
            generate(b, 19, 0)
            paths = [p.relative_to(a) for p in a.rglob("*") if p.is_file()]
            self.assertEqual(len(paths), 30)
            for p in paths:
                self.assertEqual((a/p).read_bytes(), (b/p).read_bytes())
            manifest = json.loads((a/"manifest.json").read_text())
            for palette, p in manifest["palettes"].items():
                stats = {}
                for name, expected in p["stimuli"].items():
                    path = a/palette/f"{name}.png"
                    self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(), expected["file_sha256"])
                    with Image.open(path) as image:
                        self.assertEqual(image.info["srgb"], 0)
                        stats[name] = rgb_stats(np.asarray(image), *map(tuple, p["rgb8"]))
                    self.assertEqual(stats[name], {k: v for k, v in expected.items() if k != "file_sha256"})
                assert_design(stats)
            with (a/"trials.csv").open(newline="", encoding="utf-8") as stream:
                trials = list(csv.DictReader(stream))
            self.assertTrue(all((a/t[k]).is_file() for t in trials for k in ("left", "right")))
            with self.assertRaises(ValueError):
                generate(a, 19, 1)

    def test_matching_failure_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            generate(out, 19, 0)
            stats = json.loads((out/"manifest.json").read_text())["palettes"]["neutral-strong"]["stimuli"]
            stats["homometric-b"]["horizontal_mismatches"][5] += 1
            with self.assertRaises(ValueError):
                assert_design(stats)


if __name__ == "__main__":
    unittest.main()
