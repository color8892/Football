"""A198. Opponents that defend crosses in different ways."""
import unittest

import numpy as np

from collect_winger import situations
from football_env import AERIAL, BUILT_IN, TEAM, FootballEnv
from opponents import BASE, HELD_OUT, TRAINING, deal
from receiver import CHAIN, SERVICES, chains

HIGH = [k for k, s in enumerate(SERVICES) if s[0] == 0. and s[3] == 1.1]


def hands(setting):
    """What every service of the same first moments leads to."""
    env, lanes, _ = next(situations("wing-1", 9570000, 120, 8, setting))
    return chains(env, [(int(n), SERVICES[k]) for n in lanes for k in HIGH], 4.)


class TestPool(unittest.TestCase):
    def test_what_is_kept_back_never_appears_in_training(self):
        self.assertFalse(set(TRAINING.values()) & set(HELD_OUT.values()))
        self.assertEqual(len(set(TRAINING.values()) | set(HELD_OUT.values())), len(TRAINING) + len(HELD_OUT))
        dealt = deal(TRAINING, 100, 1)
        self.assertEqual(set(dealt), set(TRAINING.values()))
        self.assertEqual(dealt, deal(TRAINING, 100, 1))

    def test_every_match_gets_its_own_setting(self):
        def run(**more):
            env = FootballEnv(3, seconds=20, start="wing-1", seed=9571000, threads=3, composure=True, **more)
            obs, _ = env.reset()
            orders = np.tile(BUILT_IN, (3, 1, TEAM, 1))
            return np.stack([env.step(orders)[0] for _ in range(60)], 1)
        line = BASE + AERIAL["line"]
        one, other = run(aerial_ai=BASE), run(aerial_ai=line)
        mixed = run(each=[BASE, line, BASE])
        np.testing.assert_array_equal(mixed[[0, 2]], one[[0, 2]])
        np.testing.assert_array_equal(mixed[1], other[1])
        np.testing.assert_array_equal(run(aerial_ai=BASE, rivals=[BASE] * 3), one)
        with self.assertRaises(ValueError):
            run(each=[BASE])

    def test_keepers_use_their_hands_differently(self):
        found = {name: hands(TRAINING[f"{name}+read"]) for name in ("usual", "line", "bold", "fists")}
        total = {name: dict(zip(CHAIN, x.sum(0))) for name, x in found.items()}
        self.assertLess(total["line"]["fisted"], total["usual"]["fisted"] / 2)
        self.assertGreater(total["fists"]["fisted"], total["usual"]["fisted"])
        self.assertLess(total["fists"]["caught"], total["usual"]["caught"])
        self.assertGreater(total["bold"]["cut_out"], total["usual"]["cut_out"])
        for x in found.values():
            again, parried = x[:, CHAIN.index("saved_again")], x[:, CHAIN.index("parried")]
            self.assertTrue((again <= parried).all())


if __name__ == "__main__":
    unittest.main()
