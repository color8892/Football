import unittest

import numpy as np

from league import meet, record, table
from opponents import TRAINING


class League(unittest.TestCase):
    def test_sides_change_and_the_same_pair_of_equals_mirrors(self):
        same = dict(a=[None, None], b=[None, None], c=[5, 6])
        found, defences = meet(same, [("a", "b"), ("a", "c")], 12_570_000, 2, TRAINING, 240, 2, block=2)
        self.assertEqual(len(defences), 2)
        x = found["a", "b"]["score"]
        # Equal teams: what the first one does as blue, the second does as blue in the other leg.
        self.assertTrue((x[:, 0] == x[:, 1, ::-1]).all())
        self.assertTrue((found["a", "b"]["served"] == 0).all())
        served = found["a", "c"]["served"]
        self.assertTrue((served[..., 0] == 0).all())
        self.assertGreater(served[..., 1].sum(), 0)

    def test_the_table_adds_up(self):
        score = np.array([[[2., 1.], [0., 0.]], [[3., 1.], [1., 4.]]])
        self.assertEqual(record(score)["wins"], [2, 1, 1])
        rows = table(["a", "b"], {("a", "b"): dict(score=score)}, np.random.default_rng(0))
        self.assertEqual(rows["a"]["net"][0], -rows["b"]["net"][0])
        self.assertEqual(rows["b"]["wins"], [1, 1, 2])
        self.assertEqual(list(rows), ["a", "b"] if rows["a"]["net"][0] >= 0 else ["b", "a"])


if __name__ == "__main__":
    unittest.main()
