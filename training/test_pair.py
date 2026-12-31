"""A197. The runner's choice, staged copies and the match agree."""
import tempfile
import unittest
from pathlib import Path

import numpy as np

from collect_pair import SETTINGS, receivers, wingers
from collect_winger import situations
from football_env import BUILT_IN, TEAM
from receiver import CHAIN, FEEL, FINISHES, HEADS, SERVICES, USUAL, WISH, chains, feel, results, wishes
from test_winger import mirrored
from winger import OUTCOMES, play

try:
    import torch
    from fit_winger import VERSION, Foresight, Receiver
except ImportError:
    torch = None

SERVICE = SERVICES.index((0., 2, 2, 1.1))


def staged(threads=4, count=40):
    env, lanes, _ = next(situations("wing-1", 9192000, count, threads, SETTINGS))
    return env, lanes, env.sim.begin([(int(n), SERVICES[SERVICE]) for n in lanes], 6.)


def seen(trials, n):
    return np.frombuffer(trials.observe(), np.float32).reshape(n, -1)


class TestPair(unittest.TestCase):
    def test_features_are_the_same_on_both_wings(self):
        _, lanes, trials = staged(count=300)
        who = np.array(trials.runners()) >= 0
        self.assertGreater(who.sum(), 3)
        obs = seen(trials, len(lanes))[who]
        # The way to the drop point turns as well.
        other = mirrored(obs)
        other[:, [-5, -3]] *= -1
        self.assertEqual(feel(obs).shape, (len(obs), FEEL))
        self.assertEqual(wishes(obs).shape, (len(obs), len(FINISHES), WISH))
        np.testing.assert_allclose(feel(other), feel(obs), atol=1e-5)
        np.testing.assert_allclose(wishes(other), wishes(obs), atol=1e-5)

    def test_the_usual_choice_is_the_built_in_play(self):
        env, lanes, trials = staged()
        n = len(lanes)
        ends = [np.array(np.frombuffer(trials.finish([(k, f) for k in range(n)]), np.float32)) for f in (None, FINISHES[USUAL])]
        np.testing.assert_array_equal(*ends)
        old = np.array(play(env, lanes, [[SERVICES[SERVICE]]] * n, 6.))[:, 0]
        np.testing.assert_array_equal(old, ends[0].reshape(n, -1)[:, :len(OUTCOMES)])
        again = staged(1)[2]
        np.testing.assert_array_equal(seen(again, n), seen(trials, n))
        with self.assertRaises(ValueError):
            trials.finish([(0, (3, 0))])
        with self.assertRaises(ValueError):
            trials.finish([(n, None)])

    def test_the_match_asks_the_same_runner_at_the_same_moment(self):
        env, lanes, trials = staged()
        copies, runners, met = seen(trials, len(lanes)), trials.runners(), 0
        self.assertTrue(all(env.sim.serve([(int(n), 0, SERVICES[SERVICE]) for n in lanes])))
        orders = np.tile(BUILT_IN, (env.count, 1, TEAM, 1))
        asked = set()
        for _ in range(25):
            obs, *_ = env.step(orders)
            now = env.sim.receivers()
            for k, n in enumerate(lanes):
                if n not in asked and now[n][0] >= 0:
                    asked.add(n)
                    met += 1
                    self.assertEqual(now[n][0], runners[k])
                    np.testing.assert_array_equal(obs[n, 0, runners[k]], copies[k])
                    self.assertEqual(env.sim.finish([(int(n), 0, FINISHES[1])] * 2), [True, False])
        self.assertEqual(met, sum(r >= 0 for r in runners))

    @unittest.skipIf(torch is None, "needs PyTorch")
    def test_a_model_chooses_and_other_shapes_are_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "receiver.pt"
            net = Foresight(FEEL, WISH)
            saved = dict(version=VERSION, shape=[FEEL, WISH, len(HEADS)], options=[list(o) for o in FINISHES],
                         margin=0., nets=[net.state_dict()])
            torch.save(saved, path)
            model, rng = Receiver(path), np.random.default_rng(1)
            env, lanes, _ = staged()
            out = chains(env, [(int(n), SERVICES[SERVICE]) for n in lanes], 6., model)
            self.assertEqual(out.shape, (len(lanes), len(CHAIN)))
            self.assertEqual(results(out).shape, (len(lanes), len(HEADS)))
            self.assertEqual(wingers("wing-2", 9192500, 6, 4, 3, model, rng)["out"].shape[1:], (4, len(OUTCOMES)))
            torch.save(dict(saved, shape=[FEEL + 1, WISH, len(HEADS)]), path)
            with self.assertRaises(ValueError):
                Receiver(path)

    def test_collection_covers_every_choice(self):
        class Fixed:
            def choose(self, obs, forced):
                return np.full(len(obs), SERVICE)
        d = receivers("wing-1", 9193000, 20, 4, Fixed(), np.random.default_rng(1))
        self.assertEqual(d["out"].shape, (len(d["obs"]), len(FINISHES), len(CHAIN)))
        self.assertGreater(d["own"].sum(), 0)


if __name__ == "__main__":
    unittest.main()
