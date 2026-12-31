"""A196. Orders for the winger, features and copies."""
import tempfile
import unittest
from pathlib import Path

import numpy as np

from collect_winger import collect, situations
from football_env import BUILT_IN, TEAM, FootballEnv
from winger import CHOICE, HEADS, OPTIONS, OUTCOMES, STATE, choices, play, state, targets

try:
    import torch
    from fit_winger import VERSION, Foresight, Winger
except ImportError:
    torch = None


def practice(start="wing-3", count=6, seed=9191000):
    return next(situations(start, seed, count, 4))


def mirrored(obs):
    out = obs.copy()
    out[:, [0, 2, 4, 21, 24, 27, 35]] *= -1
    for first, players, width in ((42, 10, 6), (102, 11, 5)):
        for j in range(players):
            out[:, [first + j * width, first + j * width + 2]] *= -1
    return out


class TestWinger(unittest.TestCase):
    def test_features_are_the_same_on_both_wings(self):
        _, _, obs = practice()
        every = (None, *OPTIONS)
        self.assertEqual(state(obs).shape, (len(obs), STATE))
        self.assertEqual(choices(obs, every).shape, (len(obs), len(every), CHOICE))
        np.testing.assert_allclose(state(mirrored(obs)), state(obs), atol=1e-6)
        np.testing.assert_allclose(choices(mirrored(obs), every), choices(obs, every), atol=1e-6)

    def test_copies_repeat_on_any_number_of_threads_and_leave_the_match_alone(self):
        env, lanes, _ = practice()
        mine = [[None, *OPTIONS[::9]]] * len(lanes)
        first = np.array(play(env, lanes, mine, 4.))
        np.testing.assert_array_equal(first, play(env, lanes, mine, 4.))
        lone = next(situations("wing-3", 9191000, 6, 1))
        np.testing.assert_array_equal(first, play(lone[0], lone[1], mine, 4.))
        orders = np.tile(BUILT_IN, (6, 1, TEAM, 1))
        np.testing.assert_array_equal(env.step(orders)[0], lone[0].step(orders)[0])

    def test_an_order_ends_in_a_kick_and_only_then_changes_the_match(self):
        env, lanes, _ = practice(count=12)
        told = np.array(play(env, lanes, [[OPTIONS[14]]] * len(lanes), 2.))[:, 0]
        self.assertGreater(told[:, OUTCOMES.index("struck")].mean(), .8)
        lane = int(lanes[0])
        self.assertEqual(env.sim.serve([(lane, 0, OPTIONS[14])]), [True])
        self.assertEqual(env.sim.serve([(lane, 0, OPTIONS[14])]), [False])
        self.assertEqual(env.sim.servers()[0][lane], [-1, -1])
        for bad in ((lane, 2, OPTIONS[0]), (99, 0, OPTIONS[0]), (lane, 0, (9., 0, 0, 1.)), (lane, 0, (0., 7, 0, 1.))):
            with self.assertRaises(ValueError):
                env.sim.serve([bad])

    def test_nobody_can_be_ordered_away_from_the_wing(self):
        env = FootballEnv(3, seconds=30, start="kickoff", composure=True, threads=1)
        env.reset()
        self.assertTrue((np.array(env.sim.servers()[0]) == -1).all())
        self.assertEqual(env.sim.serve([(0, 0, OPTIONS[0])]), [False])

    def test_samples_come_from_both_kinds_of_play(self):
        for start, count in (("wing-1", 6), ("match", 8)):
            obs, option, out = collect(start, 9192000, count, 4, 3, np.random.default_rng(1))
            self.assertTrue((option[:, 0] == -1).all() and option.shape == out.shape[:2])
            y = targets(out)
            self.assertEqual(y.shape[-1], len(HEADS))
            self.assertTrue(np.isin(y, [0, 1]).all())
            self.assertTrue(np.isfinite(obs).all())

    @unittest.skipIf(torch is None, "PyTorch is not installed")
    def test_a_model_leaves_the_ball_unless_it_sees_a_gain(self):
        _, _, obs = practice()
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "winger.pt"
            saved = dict(version=VERSION, shape=[STATE, CHOICE, len(HEADS)], options=[list(o) for o in OPTIONS],
                         margin=0., nets=[Foresight().state_dict()])
            torch.save(saved, path)
            model = Winger(path)
            self.assertTrue((model.choose(obs, forced=True) >= 0).all())
            model.margin = 9.
            self.assertTrue((model.choose(obs) == -1).all())
            torch.save({**saved, "version": 99}, path)
            with self.assertRaises(ValueError):
                Winger(path)


if __name__ == "__main__":
    unittest.main()
