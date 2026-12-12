import unittest

import numpy as np

from compare_brightness_actions import choose, uv_offset


class BrightnessActions(unittest.TestCase):
    def test_equal_energy_has_no_chromatic_offset(self):
        np.testing.assert_allclose(uv_offset(np.array([[1/3, 1/3, 48.0]])), 0, atol=1e-15)

    def test_per_anchor_budget_changes_the_question(self):
        lab = np.array([[0, 0, 0], [1, 0, 0], [2, 0, 0], [0.5, 0, 0]])
        y, hues = [1., 2., 3., 4.], ["blue", "blue", "blue", "green"]
        self.assertEqual(choose(y, lab, hues)[0]["to"], 1)
        capped = choose(y, lab, hues, [2., 0., 2., 100.])
        self.assertEqual([r["to"] for r in capped], [2, None, None, None])

    def test_ambiguous_nearest_change_does_not_depend_on_enumeration_order(self):
        lab = np.array([[0, 0, 0], [-1, 0, 0], [1, 0, 0]])
        for scores in ([0., 1., 2.], [0., 2., 1.]):
            self.assertIsNone(choose(scores, lab, ["a"]*3)[0]["to"])
        self.assertIsNone(choose([0., 2., 2.], lab, ["a"]*3, [1.]*3)[0]["to"])


if __name__ == "__main__":
    unittest.main()
