"""Header targets: old orders stay valid and neutral, new ones steer the ball."""
import unittest

import numpy as np

from aim_headers import first_header, orders
from football_env import ACTION, AERIAL_AI, BUILT_IN, NEUTRAL, TEAM, FootballEnv


def play(order, **options):
    env = FootballEnv(4, seconds=10, start="header-3", seed=77, threads=2,
                      aerial_ai=AERIAL_AI, **options)
    obs, _ = env.reset()
    out = [obs]
    for _ in range(80):
        obs, _, _, _, info = env.step(np.broadcast_to(order, (4, 1, TEAM, len(order))))
        out += [obs, info["signals"], info["score"]]
    return out


class HeaderTargets(unittest.TestCase):
    def test_every_neutral_order_is_the_built_in_match(self):
        own = play(BUILT_IN)
        off = np.zeros(ACTION + 3, np.float32)
        off[-2:] = 1, -1  # A target that is not switched on.
        for order, options in ((NEUTRAL, dict(assist=True)), (off, dict(assist=True, aim=True)),
                               (np.append(BUILT_IN, [0, 0, 0]).astype(np.float32), dict(aim=True))):
            for a, b in zip(own, play(order, **options), strict=True):
                np.testing.assert_array_equal(a, b)

    def test_shapes_and_values_are_checked(self):
        with self.assertRaises(ValueError):
            play(NEUTRAL, aim=True)
        with self.assertRaises(ValueError):
            play(np.zeros(ACTION + 3, np.float32))
        bad = orders((0, 0))[0].copy()
        bad[-1] = np.nan
        with self.assertRaises(ValueError):
            play(bad, assist=True, aim=True)

    def test_sides_and_heights(self):
        seeds = range(500, 520)
        side, lift = [], []
        for s in seeds:
            hit = {n: first_header((n, "header-1", s, AERIAL_AI))[3] for n in ("left", "right", "low", "high")}
            if all(hit.values()):
                self.assertLess(np.linalg.norm(np.subtract(hit["left"]["head"], hit["right"]["head"])), .05)
                side.append(hit["right"]["side"] - hit["left"]["side"])
                lift.append(hit["high"]["lift"] - hit["low"]["lift"])
        self.assertGreater(len(side), 10)
        self.assertGreater(np.mean(side), 15)
        self.assertGreater(np.mean(lift), 5)


if __name__ == "__main__":
    unittest.main()
