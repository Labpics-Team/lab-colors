"""Small executable checks for the retrospective choice experiment."""
import hashlib
import json
import unittest
from fractions import Fraction as Q
import numpy as np

from compare_cleanliness_local_choice import (
    Catalog, nominal_features, separated, ranks, local_features, local_design,
    cases_for, fit_models, choose, cheapest_consensus, readout,
)
from compare_cleanliness_guarded_choice import uniform_ticks, choice, public_controls


def catalog(name="test"):
    cells = np.array([np.tile([l, 0, 0], (16, 1)) for l in (30, 40, 45)])
    return Catalog(name, (0, 1, 2), cells,
                   np.array([nominal_features(c) for c in cells]),
                   np.ones((3, 3), dtype=bool), {"g": np.array([0., 1., 2.])},
                   "rank", "synthetic")


class LocalChoiceTests(unittest.TestCase):
    def test_uniform_has_no_context(self):
        field = np.tile([47., -19., 23.], (16, 1))
        f = nominal_features(field)
        self.assertEqual(len(f), 27)
        self.assertAlmostEqual(f[0], .47)
        np.testing.assert_allclose(separated(f)[10:], 0, atol=1e-14)
        np.testing.assert_allclose(local_features(field, field), 0)

    def test_orientation(self):
        field = np.tile([30., 0, 0], (16, 1))
        field[:8, 0] = 60
        f = nominal_features(field)
        self.assertAlmostEqual(f[21], .3)
        self.assertAlmostEqual(f[24], 0)
        np.testing.assert_allclose(f[18:21], 0, atol=1e-14)

    def test_pair_features(self):
        before = np.tile([40., 10., 0], (16, 1))
        after = before.copy()
        after[5] = [41, 12, 0]
        np.testing.assert_allclose(local_features(before, after),
                                   -local_features(after, before), atol=1e-14)
        rot = lambda f: np.rot90(f.reshape(4, 4, 3)).reshape(16, 3)
        np.testing.assert_allclose(local_features(before, after),
                                   local_features(rot(before), rot(after)), atol=1e-14)
        self.assertGreater(np.linalg.norm(local_features(before, after)[12:]), 0)

    def test_guard_and_stay(self):
        c = catalog()
        a = c.alternatives(10)
        d = c.distance()
        np.testing.assert_array_equal(choose([0, 1, 5], a, d), [1, 2, 2])
        np.testing.assert_array_equal(choose([0, 0, 0], a, d), [0, 1, 2])
        np.testing.assert_array_equal(choose([0, 2, 2], c.alternatives(None), d), [1, 1, 2])
        np.testing.assert_array_equal(choose(np.array([[0, 1, 5], [1, 0, 1], [1, 1, 0]]), a, d),
                                      [1, 2, 1])
        with self.assertRaises(ValueError):
            choose([0, 1, 2], [[1], [1], [2]], d)
        with self.assertRaises(ValueError):
            choose([0, float("nan"), 2], a, d)

    def test_consensus(self):
        c = catalog()
        a = c.alternatives(None)
        d = c.distance()
        np.testing.assert_array_equal(cheapest_consensus([[0, 1, 4], [0, 3, 1]], a, d),
                                      [1, 1, 2])
        np.testing.assert_array_equal(cheapest_consensus([[0, 1, 4], [4, 1, 0]], a, d),
                                      [0, 1, 2])
        with self.assertRaises(ValueError):
            cheapest_consensus([], a, d)

    def test_rank_and_training(self):
        np.testing.assert_array_equal(ranks([2, 2, 4]), ranks([10, 10, 20]))
        c = catalog()
        models = fit_models({"test": c}, {})
        self.assertEqual(len(models), 8)
        self.assertTrue(all(np.isfinite(m["weights"]).all() for m in models.values()))
        self.assertAlmostEqual(sum(w for _, _, w in cases_for({"test": c}, {})), 1)
        self.assertAlmostEqual(np.linalg.norm(local_design(c)[0, 0]), 0)
        d = c.distance()
        a = c.alternatives(10)
        r = readout(c, choose([0, 1, 2], a, d), a, d)
        self.assertEqual(r["moves"], 2)
        self.assertEqual(r["outcomes"]["g"]["gain"], 2)
        self.assertAlmostEqual(r["outcomes"]["g"]["mean_delta"], 2/3)

    def test_invalid_domain(self):
        c = catalog()
        c.allowed[0, 1] = False
        with self.assertRaises(ValueError):
            c.__post_init__()
        with self.assertRaises(ValueError):
            nominal_features(np.zeros((15, 3)))

    def test_exact_uniform_ticks(self):
        model = {"columns": [0], "beta": ["1"], "centers": ["0"], "scales": ["1"]}
        self.assertEqual(uniform_ticks(model, [Q(50), Q(0), Q(0)]), 5_000_000_000)

    def test_public_guarded_readouts_match_the_historical_controls(self):
        # Includes every target, exact cost, group outcome and the forced-edge
        # diagnostic, with its abstention and harmful cases. Runs offline.
        report = public_controls()
        for key, expected in {
            "policy_readouts": "1f6387fec0a2e7983625cdb83c3edbb03d57c38d1df22cbc5f09aaa9ceff0e73",
            "q0_equal_pair_diagnostic": "2d24fcb1c77b84a0a1716a713ab6da6027bc29f2abd54f2e909fa85c6d723b49",
        }.items():
            with self.subTest(section=key):
                raw = json.dumps(report[key], sort_keys=True, separators=(",", ":")).encode()
                self.assertEqual(hashlib.sha256(raw).hexdigest(), expected)

    def test_historical_recourse_before_veto(self):
        scores = {"a": list(range(32)), "b": list(range(32))}
        guards = {(i, j): Q(0) if j == i+2 else Q(1)
                  for i in range(32) for j in range(i+1, 32) if i//4 == j//4}
        costs = {(i, j): (i-j)**2 for i in range(32) for j in range(32)}
        self.assertEqual(choice(scores, costs, guards, Q(0), "recourse")[:4], [2, 3, 2, 3])
        self.assertEqual(choice(scores, costs, guards, Q(0), "veto")[:4], [0, 1, 2, 3])


if __name__ == "__main__":
    unittest.main()
