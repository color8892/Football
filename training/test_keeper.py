"""A198. The keeper covers crosses that nobody meets."""
import unittest

import numpy as np

from collect_winger import situations
from football_env import AERIAL, AERIAL_AI
from winger import OPTIONS, OUTCOMES, play

GOAL, DIRECT = OUTCOMES.index("goal"), OUTCOMES.index("direct")
# Low and hard towards the near post, with little time to meet it.
NEAR = [k for k in OPTIONS if k[1] in (0, 2) and k[2] == 0 and k[3] == 1.1]


class TestKeeper(unittest.TestCase):
    def test_fewer_crosses_go_straight_in_from_the_same_moments(self):
        found, moments = [], []
        for ai in (AERIAL_AI, AERIAL_AI | AERIAL["guard"]):
            seen, out = [], []
            for env, lanes, obs in situations("wing-1", 9510000, 150, 8, ai):
                seen.append(obs)
                out.extend(play(env, lanes, [NEAR] * len(lanes), 5.))
            moments.append(np.concatenate(seen))
            found.append(np.array(out))
        np.testing.assert_array_equal(*moments)
        old, new = (x[..., DIRECT].sum() for x in found)
        self.assertGreater(old, 3)
        self.assertLess(new, old / 2)
        self.assertLessEqual(found[1][..., GOAL].sum(), found[0][..., GOAL].sum())


if __name__ == "__main__":
    unittest.main()
