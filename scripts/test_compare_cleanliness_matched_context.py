"""Independent tests of ordinal constraints and crossed-fold isolation."""
import unittest
from fractions import Fraction
from itertools import product

from compare_cleanliness_matched_context import (
    GROUPS, STUDY_SHAPES, area_audit, crossed_holdout, ordered_endpoints,
    physical_sign, range_audit, range_relation, weighted,
)


class MatchedContextTests(unittest.TestCase):
    def test_internal_range_excludes_all_convex_weights(self):
        for a, b in product((-20, 0, 20), repeat=2):
            for p in (Fraction(0), Fraction(1, 3), Fraction(1)):
                self.assertGreaterEqual(weighted((a, b), p), min(a, b))
                self.assertLessEqual(weighted((a, b), p), max(a, b))
            self.assertEqual(range_relation((a, b), max(a, b)+2), "above_both")
            self.assertEqual(range_relation((a, b), min(a, b)-2), "below_both")
            self.assertEqual(range_relation((a, b), max(a, b)+1), "rounding_boundary")

    def test_ordinal_range_is_not_a_cardinal_fit(self):
        self.assertEqual(range_relation((10, 30), 40), range_relation((10**2, 30**2), 40**2))
        self.assertEqual(range_relation((10, 30), 5), "below_both")

    def test_pareto_requires_identity_or_resolved_difference(self):
        q = {("Rectangle", "Male", k): v for k, v in zip("abcde", (10, 20, 20, 21, 40))}
        f = lambda a, b: ordered_endpoints(q, "Rectangle", "Male", a, b)
        self.assertEqual(f(("a", "b"), ("a", "e")), 1)
        self.assertEqual(f(("a", "e"), ("a", "b")), -1)
        self.assertEqual(f(("a", "b"), ("e", "c")), 0)
        self.assertEqual(f(("a", "b"), ("e", "d")), 0)
        self.assertEqual(f(("a", "e"), ("e", "a")), 0)
        self.assertEqual(f(("a", "b"), ("e", "e")), 1)

    def test_lightness_precision_and_permutation(self):
        coords = {"a": (50, 0, 0), "b": (50.01, 0, 0), "c": (70, 0, 0)}
        self.assertEqual(physical_sign(coords, Fraction(1, 2), ("a", "c"), ("b", "c")), 0)
        self.assertEqual(physical_sign(coords, Fraction(1, 2), ("a", "b"), ("c", "b")), 1)
        self.assertEqual(physical_sign(coords, Fraction(1, 2), ("b", "a"), ("b", "c")), 1)

    def test_area_reversal_has_no_endpoint_assumption(self):
        ratios = [Fraction(i, 8) for i in range(1, 8)]
        pair = ("a", "b")
        rows = {(pair, p, g): y for g in GROUPS for p, y in zip(ratios, (0, 10, 20, 30, 20, 10, 0))}
        v = area_audit(rows)
        self.assertEqual(len(v["both_groups_nonmonotonic"]), 1)
        for group in v["by_pair_and_group"]:
            self.assertEqual(group["oracle_minimum_strict_order_violations"], 9)
            self.assertEqual(group["unresolved"], 3)

    def test_joint_range_counts_and_group_separation(self):
        pair = ("a", "b")
        single = {(s, g, k): i for s in STUDY_SHAPES for g in GROUPS for k, i in zip(pair, (0, 10))}
        rows = {(s, g, pair): ("0.500", 20 if g == "Male" else -10) for s in STUDY_SHAPES for g in GROUPS}
        report = range_audit(rows, single, [pair])
        self.assertEqual(len(report["cells"]), 12)
        self.assertEqual(report["joint"]["above_both / below_both"], 6)

    def test_crossed_holdout_excludes_both_shape_and_neighbor(self):
        palettes = [("a", "b"), ("a", "c"), ("b", "c"), ("b", "d"), ("c", "d")]
        coords = {k: (10+10*i, i*5, 0) for i, k in enumerate("abcd")}
        ratios = {s: "0.500" for s in STUDY_SHAPES}
        single = {(s, g, k): i*100 for s in STUDY_SHAPES for g in GROUPS for i,k in enumerate("abcd")}
        rows = {(s, g, pair): ("0.500", i*120) for s in STUDY_SHAPES for g in GROUPS for i,pair in enumerate(palettes)}
        extract = lambda v: next(r for r in v["records"] if r["shape"] == "Rectangle"
                                 and r["a"] == palettes[0] and r["b"] == palettes[1])
        original = extract(crossed_holdout(rows, single, palettes, ratios, coords))
        modified = dict(rows)
        for s, g, pair in rows:
            if s == "Rectangle" or "a" in pair:
                modified[s, g, pair] = ("0.500", -rows[s, g, pair][1]+500)
        updated = extract(crossed_holdout(modified, single, palettes, ratios, coords))
        self.assertNotEqual(original["gaps"], updated["gaps"])
        self.assertEqual(original["directions"], updated["directions"])
        self.assertEqual(original["train_pairs"], 3)
        self.assertNotIn("Rectangle", original["train_shapes"])


if __name__ == "__main__":
    unittest.main()
