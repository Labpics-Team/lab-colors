"""Independent arithmetic and information-boundary checks for the research probe."""
import unittest
from collections import Counter
from fractions import Fraction

import numpy as np

from compare_cleanliness_composition import (
    cross_experiment, field_features, fit, homometric_fixture, physical, predict, rank_reference,
    spatial_fixture,
)


class CompositionResearchTests(unittest.TestCase):
    def setUp(self):
        self.coords = {"a": (50, 0, 0), "b": (30, 20, 10),
                       "c": (70, -10, -20), "d": (60, 12, 5)}
        self.options = {
            s: {k: [(0, 1, i / 4), (1, 2, (3-i) / 4)]
                for i, k in enumerate(self.coords)}
            for s in ("Sato", "Jiang")}
        self.area = ("area", "rectangle", Fraction(1, 2), ("a", "b"), ("a", "c"), [10, 12])
        self.garment = ("garment", "silhouette", Fraction(1, 3), ("a", "b"), ("a", "d"), [-10, -12])

    def test_physical_permutation_and_single_color_limit(self):
        a, b = self.coords["b"], self.coords["c"]
        np.testing.assert_allclose(physical(a, b, .25), physical(b, a, .75))
        np.testing.assert_allclose(physical(a, b, 1), physical(a, a, .25))
        self.assertAlmostEqual(physical(a, b, .25)[2], .25*.75*(.3-.7)**2)

    def test_variogram_against_literal_pair_enumeration(self):
        rng = np.random.default_rng(42)
        field = rng.normal(size=(5, 7, 3))*50
        for lag in (1, 2, 3):
            values = []
            for y in range(field.shape[0]):
                for x in range(field.shape[1]):
                    for dy, dx in ((lag, 0), (0, lag)):
                        if y+dy < field.shape[0] and x+dx < field.shape[1]:
                            d = (field[y, x] - field[y+dy, x+dx])/100
                            values.append([d[0]**2, d[1]**2+d[2]**2])
            np.testing.assert_allclose(field_features(field, [lag])[0], np.mean(values, axis=0))

    def test_layout_fixture(self):
        fields = spatial_fixture()["fields"]
        self.assertEqual(len(fields), 5)
        np.testing.assert_allclose(fields["equal_bands"]["variogram"][0],
                                   fields["unequal_bands"]["variogram"][0])
        self.assertFalse(np.allclose(fields["equal_bands"]["variogram"],
                                     fields["unequal_bands"]["variogram"]))

    def test_equal_variograms_do_not_identify_arrangement(self):
        fixture = homometric_fixture()
        self.assertEqual(fixture["triple_counts_at_offsets_0_1_4"], [64, 0])
        self.assertIsNone(fixture["human_cleanliness_observations"])

    def test_ordinal_rank_ignores_monotone_relabeling(self):
        h = {("g", "a"): Counter({1: 2, 3: 1}), ("g", "b"): Counter({2: 1, 3: 2})}
        changed = {k: Counter({10**v: n for v, n in values.items()}) for k, values in h.items()}
        self.assertEqual(rank_reference(h, ("a", "b")), rank_reference(changed, ("a", "b")))
        # Pairwise win probability against uniform stimulus mixture, with half credit for ties.
        self.assertAlmostEqual(rank_reference(h, ("a", "b"))["a"], 13/36)

    def test_nearest_runner_up_changes_direction(self):
        w = np.ones((1, 2))
        self.assertEqual(predict(self.area, self.coords, self.options, (4,), w, False), 1)
        self.assertEqual(predict(self.area, self.coords, self.options, (4,), w, True), 0)

    def test_shared_paint_does_not_create_mapping_ambiguity(self):
        options = {s: {k: list(v) for k, v in opts.items()} for s, opts in self.options.items()}
        options["Sato"]["b"] = [(0, 1, .2), (1, 2, .3)]
        options["Sato"]["c"] = [(0, 1, .8), (1, 2, .9)]
        self.assertEqual(predict(self.area, self.coords, options, (4,), np.ones((1, 2)), True), 1)

    def test_repeat_block_weight_and_held_out_independence(self):
        # Duplicating one whole contrast block must not upweight it.
        training = [self.area, self.garment]
        np.testing.assert_allclose(fit(training, self.coords, self.options, (0, 2)),
                                   fit(training+[self.area], self.coords, self.options, (0, 2)))
        original = cross_experiment(training, self.coords, self.options)["garment"]
        altered = (*self.garment[:-1], [12, 10])
        changed = cross_experiment([self.area, altered], self.coords, self.options)["garment"]
        self.assertEqual(original["coefficients"], changed["coefficients"])
        self.assertEqual(original["directions"][0]["predictions"], changed["directions"][0]["predictions"])

    def test_rounded_unknown_is_not_training_tie(self):
        uncertain = (*self.area[:-1], [1, 12])
        with self.assertRaises(ValueError):
            fit([uncertain], self.coords, self.options, (0,))


if __name__ == "__main__":
    unittest.main()
