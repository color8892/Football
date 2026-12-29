"""Small, local acceptance for sampling, learning and second-ball credit."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import numpy as np
import torch

from check_recovery import evaluate
from collect_crosses import collect
from compare_receiver import paired_interval
from cross_bundle import GRID, merge
from cross_learner import Selector, train, validate
from cross_options import Approach, FEATURES, OPTIONS, FINE, PENDING, releases
from football_env import BUILT_IN, FootballEnv
from rank_crosses import select_best
from train import Policy


class CrossTraining(unittest.TestCase):
    def setUp(self):
        torch.set_num_threads(1)
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_live_context_option_lock_and_legal_orders(self):
        env = FootballEnv(8, start="header-3", seed=48, composure=True, threads=2)
        obs, mask = env.reset()
        self.assertTrue(releases(obs).all())
        ctrl = Approach(8, GRID)
        ids = np.arange(8)
        x, _ = ctrl.begin(obs, ids, lambda x: np.arange(8))
        self.assertEqual(x.shape, (8, FEATURES))
        self.assertTrue(np.isfinite(x).all())
        selected = obs[:, 0, :, PENDING].argmax(-1)
        for _ in range(10):
            orders = ctrl.orders(obs, mask)
            received = orders[ids, 0, selected]
            self.assertTrue((np.linalg.norm(received[:, :2], axis=1) <= 1.00001).all())
            for col, offset in enumerate((0, 7, 18, 21), 3):
                self.assertTrue(mask[ids, 0, selected, offset + received[:, col].astype(int)].all())
            orders[ids, 0, selected] = BUILT_IN
            self.assertTrue((orders == BUILT_IN).all())
            obs, mask, *_ = env.step(ctrl.orders(obs, mask))
        np.testing.assert_array_equal(ctrl.option, ids)
        with self.assertRaises(ValueError):
            fresh = FootballEnv(8, start="header-3", seed=3, composure=True).reset()[0]
            ctrl.begin(fresh, ids, lambda x: np.full(8, -1))

    def test_handoff_fit_reload_and_no_seed_overlap(self):
        for i, (name, grid) in enumerate((("train", OPTIONS), ("fine", FINE))):
            folder = self.root / name
            folder.mkdir()
            data, levels = [], []
            for level in range(1, 5):
                seed = i * 100000 + level * 1000
                a = collect(level, seed, 2, 42, 1, grid)
                if level == 1:
                    np.testing.assert_array_equal(a, collect(level, seed, 2, 42, 2, grid))
                data.append(a)
                levels.append(dict(level=level, attempts=len(a), seed=seed, env_steps=84,
                                   goals=int(a[:, -2].sum())))
            np.savez(folder / "samples.npz", data=np.concatenate(data), options=grid)
            (folder / "sampling.json").write_text(json.dumps(
                dict(levels=levels, env_steps=336, count=2, steps=42)))
        path = self.root / "fine/sampling.json"
        original = path.read_text()
        invalid = json.loads(original)
        invalid["levels"][0]["seed"] = 1000
        path.write_text(json.dumps(invalid))
        with self.assertRaisesRegex(ValueError, "overlapping"):
            merge(self.root)
        path.write_text(original)
        merge(self.root)
        out = self.root / "cpu"
        train(self.root / "cross.npz", out, "cpu", seeds=(187,), steps=3, batch=8)
        checkpoint = out / "model-187.pt"
        x = np.zeros((3, FEATURES), np.float32)
        model = Selector([checkpoint])
        np.testing.assert_array_equal(model.choose(x), Selector([checkpoint]).choose(x))
        self.assertEqual(model(torch.tensor(x)).shape, (3, len(GRID)))
        state = torch.load(checkpoint, weights_only=True)
        state["std"][1] = 0.
        torch.save(state, checkpoint)
        with self.assertRaises(ValueError):
            Selector([checkpoint])

    def test_reject_malformed_trials(self):
        rows = np.zeros((5, FEATURES + 3))
        rows[:, -1] = 1
        validate(rows, GRID)
        for col, value in ((0, np.nan), (15, len(GRID)), (16, 2), (17, 0)):
            bad = rows.copy()
            bad[0, col] = value
            with self.assertRaises(ValueError):
                validate(bad, GRID)

    def test_selection_and_seed_bootstrap(self):
        self.assertEqual(select_best(dict(b=dict(score=.1), a=dict(score=.1))), "a")
        row = dict(seed=5, policy=dict(headed_goals=1, attempts=2))
        trial = dict(levels={f"header-{n}": dict(episodes=[row]) for n in range(1, 5)})
        self.assertEqual(paired_interval(trial, trial)["defended_delta_95"], [0., 0.])

    def test_second_ball_replay(self):
        torch.manual_seed(7)
        model = Policy().eval()
        with self.assertRaisesRegex(ValueError, "before first decision"):
            evaluate(model, "corner", 33, 2, 8, 2)
        report = evaluate(model, "corner", 33, 2, 20, 2)
        self.assertEqual(report["replay_counts"], report["recoveries"][0])


if __name__ == "__main__":
    unittest.main()
