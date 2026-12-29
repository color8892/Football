"""CPU smoke tests with a random, untrained Policy and real composure drills."""
import argparse
import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import torch

import evaluate_headers as ev
from football_env import BUILT_IN, TEAM, FootballEnv
from train import Policy, decide, tensor


class EvaluationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        torch.manual_seed(3)
        torch.set_num_threads(1)
        cls.model = Policy().eval()

    def test_selecting_outfield_players_rejects_duplicates_keeper_and_bad_indices(self):
        self.assertEqual(ev.only_players("1,2,3,4,5,6,7,8,9,10"), list(range(1, TEAM)))
        for bad in ("", "9,9", "0", "1,11", "-1", "2,", "3,,5", "9.5"):
            with self.subTest(bad=bad), self.assertRaises(argparse.ArgumentTypeError):
                ev.only_players(bad)

    def test_orders_match_training_and_leave_other_players_builtin(self):
        env = FootballEnv(2, seconds=4, start="header-3", seed=3, composure=True)
        obs, mask = env.reset()
        with torch.inference_mode():
            for only in ([9], [9, 10], list(range(1, TEAM))):
                other = [i for i in range(TEAM) if i not in only]
                args = SimpleNamespace(built_in=other)
                expected = decide(args, self.model, tensor(obs, "cpu"), tensor(mask, "cpu"),
                                  calm=True).numpy()
                actual = ev.orders(self.model, obs, mask, only, "cpu")
                np.testing.assert_allclose(actual, expected, atol=1e-6)
                self.assertTrue((actual[:, :, other] == BUILT_IN).all())
                self.assertTrue((actual[:, :, only, 3] >= 0).all())
                self.assertTrue((ev.orders(None, obs, mask, only, "cpu") == BUILT_IN).all())

    def test_reflex_only_overrides_jump_timing(self):
        obs, mask = FootballEnv(1, seconds=4, start="header-1", seed=3, composure=True).reset()
        model = Policy().eval()
        with torch.inference_mode():
            model.actor[-1].bias[-5] = 100  # 'now', before the four power logits
            normal = ev.orders(model, obs, np.ones_like(mask), [9], "cpu")
            model.reflex = True
            reflex = ev.orders(model, obs, np.ones_like(mask), [9], "cpu")
        self.assertEqual(normal[0, 0, 9, 5], 2)
        normal[0, 0, 9, 5] = 0
        np.testing.assert_array_equal(reflex, normal)

    def test_real_paired_drills_restore_state_dict_and_replay_first_seed(self):
        with tempfile.TemporaryDirectory() as d:
            checkpoint = Path(d) / "random.pt"
            report = Path(d) / "out" / "headers.json"
            torch.save(self.model.state_dict(), checkpoint)
            with contextlib.redirect_stdout(io.StringIO()):
                ev.main(["--policy", str(checkpoint), "--out", str(report), "--only", "9,10",
                         "--count", "2", "--seconds", "5", "--seed", "3", "--threads", "2",
                         "--device", "cpu"])
            result = json.loads(report.read_text())
        self.assertEqual(result["only"], [9, 10])
        self.assertTrue(result["composure"])
        self.assertEqual(list(result["levels"]), list(ev.LEVELS))
        self.assertEqual(result["overall"]["paired"]["count"], 8)
        for level in result["levels"].values():
            self.assertEqual([r["seed"] for r in level["episodes"]], [3, 4])
            for mode in ("builtin", "policy"):
                self.assertEqual(level["physical_sample"][mode]["seed"], 3)
                rows = [r[mode] for r in level["episodes"]]
                self.assertEqual(level[mode]["points"], sum(r["points"] for r in rows))
                for row in rows:
                    self.assertEqual(row["points"], row["goals"] + row["headed_goals"])
                    self.assertLessEqual(row["selected_play_goals"], row["selected_starts"])
                    self.assertLessEqual(row["headed_goals"], row["attempts"])
        # The first blue cross precedes the first decision. The half-time
        # whistle can void a simulator delivery even after a goal was scored.
        level = result["levels"]["header-1"]
        first = level["episodes"][0]["builtin"]
        self.assertEqual((first["attempts"], first["delivery_counter"]), (2, 1))
        self.assertGreater(first["headed_goals"], 0)
        sample = level["physical_sample"]["builtin"]
        self.assertGreater(sample["selected_headers"], 0)
        self.assertGreater(sample["blue_headers"][0]["speed_mps"], 0)

    def test_no_selected_reception_is_not_a_zero_percent_conversion(self):
        row = dict(attempts=3, selected_starts=0, selected_play_goals=0, headed_goals=1)
        summary = ev.summarize([dict(builtin=row, policy=dict(row, headed_goals=2))])
        self.assertIsNone(summary["policy"]["selected_play_rate"])
        self.assertAlmostEqual(summary["paired"]["rate_delta"], 1 / 3)
        self.assertEqual(summary["paired"]["more"], 1)


if __name__ == "__main__":
    unittest.main()
