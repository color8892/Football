"""Run with PYTHONPATH=target/release python3 -B training/test_check_selfplay.py."""
import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import numpy as np
import torch

import check_selfplay as check
from football_env import BUILT_IN, SIGNALS, TEAM, FootballEnv
from train import Policy


class SelfPlay(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.previous = torch.get_num_threads()
        torch.set_num_threads(1)
        cls.tmp = tempfile.TemporaryDirectory()
        folder = Path(cls.tmp.name)
        cls.one, cls.two = folder / "one.pt", folder / "two.pt"
        cls.report = folder / "reports" / "pairs.json"
        with torch.random.fork_rng(devices=[]):
            torch.manual_seed(8)
            for path in (cls.one, cls.two):
                torch.save(Policy().state_dict(), path)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()
        torch.set_num_threads(cls.previous)

    def run_report(self, *extra):
        args = ["--policy", str(self.one), "--count", "3", "--seed", "0",
                "--seconds", "4", "--threads", "2", "--out", str(self.report)]
        with contextlib.redirect_stdout(io.StringIO()):
            check.main([*args, *extra])
        return json.loads(self.report.read_text())

    def test_self_play_swaps_and_repeats_on_each_seed(self):
        report = self.run_report("--only", "9")
        self.assertTrue(report["serial_checked"] and report["composure"])
        self.assertEqual(report["games"], 6)
        self.assertEqual(report["slots"], [9])
        self.assertEqual(report["rows"], self.run_report("--only", "9", "--threads", "1")["rows"])
        for i, (a, b) in enumerate(zip(report["rows"][::2], report["rows"][1::2], strict=True)):
            self.assertEqual((a["policy_side"], b["policy_side"]), ("blue", "red"))
            self.assertEqual(a["trace"], b["trace"])
            self.assertEqual(a["policy_points"], b["opponent_points"])
            for r in (a, b):
                self.assertEqual((r["seed"], r["reset_seed"]), (i, 3 + i))
                self.assertGreater(r["steps"], 0)
                self.assertEqual(r["policy_orders"], r["steps"])
                self.assertEqual(r["opponent_orders"], r["steps"])

    def test_independent_checkpoints_reverse_the_exact_match(self):
        p, q = check.load(self.one), check.load(self.two)
        self.assertFalse(p.training or q.training)
        options = dict(count=2, seconds=4, seed=2, threads=2, slots=list(range(TEAM)))
        a = check.evaluate(p, q, **options)
        b = check.evaluate(q, p, **options)
        self.assertNotEqual(a[0]["trace"], a[1]["trace"])
        for i, row in enumerate(a):
            other = b[i ^ 1]
            self.assertEqual(row["trace"], other["trace"])
            self.assertEqual(row["policy_points"], other["opponent_points"])
            self.assertEqual(row["policy_orders"], TEAM * row["steps"])
            self.assertEqual(row["opponent_orders"], TEAM * row["steps"])

    def test_baseline_and_explicit_opponent_control_only_designated_slots(self):
        base = self.run_report("--only", "9", "--opponent", "baseline")
        learned = self.run_report("--only", "9", "--opponent", str(self.two))
        for a, b in zip(base["rows"], learned["rows"], strict=True):
            self.assertEqual(a["opponent_orders"], 0)
            self.assertEqual(b["opponent_orders"], b["steps"])
            self.assertNotEqual(a["trace"], b["trace"])

    def test_policy_cannot_see_the_other_side_or_fall_back_silently(self):
        env = FootballEnv(2, seconds=4, seed=0, threads=1, both=True, composure=True)
        obs, mask = env.reset()
        p = check.load(self.one)
        with patch.object(p, "heads", wraps=p.heads) as heads:
            out = check.orders_for(p, obs[:, 1], mask[:, 1], [9])
            seen, legal = heads.call_args.args
            np.testing.assert_array_equal(seen.numpy(), obs[:, 1, 9:10])
            np.testing.assert_array_equal(legal.numpy(), mask[:, 1, 9:10])
        rest = np.delete(out, 9, axis=1)
        np.testing.assert_array_equal(rest, np.broadcast_to(BUILT_IN, rest.shape))
        self.assertTrue((out[:, 9, 3] >= 0).all())
        for axis, bad in [(0, float("nan")), (2, 2), (3, -1), (4, 9)]:
            forged = torch.from_numpy(out[:, 9:10].copy())
            forged[..., axis] = bad
            with patch.object(p, "sample", return_value=forged), self.assertRaises(ValueError):
                check.orders_for(p, obs[:, 1], mask[:, 1], [9])

    def test_staggered_finish_keeps_first_score_from_red_perspective(self):
        # Lane zero already scored again in its next episode by the time lane one ends.
        env = FootballEnv(2, seconds=4, seed=0, both=True, composure=True)
        obs, mask = env.reset()

        def step(done, scores):
            score = np.array(scores, np.float32)
            signals = np.zeros((2, 2, len(SIGNALS)), np.float32)
            signals[..., SIGNALS.index("goals")] = score
            signals[..., SIGNALS.index("conceded")] = score[:, ::-1]
            return obs, mask, np.zeros((2, 2)), np.array(done), dict(score=score, signals=signals)

        with patch.object(check, "FootballEnv") as factory:
            factory.return_value.reset.return_value = (obs, mask)
            factory.return_value.step.side_effect = [
                step([True, False], [[0, 2], [0, 0]]),
                step([False, True], [[1, 0], [1, 0]]),
            ]
            rows = check.leg((None, check.load(self.one)), 1, count=2, seconds=4,
                             seed=0, threads=1, slots=[9])
        self.assertEqual([(r["policy_points"], r["opponent_points"], r["steps"])
                          for r in rows], [(2, 0, 1), (0, 1, 2)])

    def test_invalid_matrix_and_overwriting_policy_are_rejected(self):
        for flag, value in [("--count", "0"), ("--seconds", "3"), ("--threads", "-1"),
                            ("--seed", "4294967295"), ("--only", "9,9"), ("--only", "11"),
                            ("--only", "-1"), ("--out", str(self.one))]:
            with self.subTest(flag=flag, value=value), contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit):
                    self.run_report(flag, value)


if __name__ == "__main__":
    unittest.main()
