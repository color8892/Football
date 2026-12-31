"""The audit must agree with the official counter, for every engine flag."""
import subprocess
import sys
from types import SimpleNamespace
import unittest

import numpy as np

from compare_aerial import interval
from evaluate_headers import run
from football_env import AERIAL, AERIAL_AI
from service_audit import OUTCOMES, audit, record, services


class ServiceAudit(unittest.TestCase):
    def test_goals_and_services_match_the_evaluator(self):
        for ai in (0, AERIAL_AI):
            cfg = SimpleNamespace(count=6, seed=31, threads=2, device="cpu",
                                  only=list(range(1, 11)), seconds=20, aerial_ai=ai)
            for level in ("header-3", "header-4"):
                official, _ = run(cfg, level, None)
                for seed, row in enumerate(official, cfg.seed):
                    game, receivers = record(seed, level, aerial_ai=ai)
                    rows = audit(game, receivers, seed=seed, start=level)
                    self.assertEqual(len(rows), row["attempts"])
                    self.assertEqual(sum(r["headed"] for r in rows), row["headed_goals"])
                    self.assertEqual(len({r["id"] for r in rows}), len(rows))
                    for r in rows:
                        self.assertIn(r["outcome"], OUTCOMES)
                        self.assertLess(r["release"], r["end"])
                    log = game["outcome"].get("services", [])
                    self.assertEqual(bool(log), bool(ai))
                    self.assertTrue(all(s["receiver"] in receivers for s in log))

    def test_a_release_nobody_saw_is_not_a_try(self):
        events = [dict(kind=k, tick=t) for k, t in (
            ("drill", 0), ("drill", 1199), ("halftime", 1200), ("drill", 1200),
            ("drill", 2399), ("fulltime", 2400))]
        self.assertEqual(services(events, 2), [0, 3])
        self.assertEqual(len(services(events, 4)), 4)

    def test_interval_is_paired_by_seed(self):
        a = np.array([[[1, 4], [0, 4], [2, 5]]] * 2)
        same = interval(a, a, draws=50)["mean"]
        self.assertEqual((same["delta"], same["ci95"]), (0, [0, 0]))
        b = a.copy()
        b[..., 0] += 1
        self.assertGreater(interval(b, a, draws=50)["mean"]["ci95"][0], 0)

    def test_tuning_seeds_are_refused(self):
        for seed in ("8000100", "7200000"):
            done = subprocess.run([sys.executable, "-B", "training/compare_aerial.py",
                                   "/dev/null", "--seed", seed], capture_output=True, text=True)
            self.assertNotEqual(done.returncode, 0)
            self.assertIn("already used", done.stderr)

    def test_recommended_parts(self):
        self.assertEqual(AERIAL_AI, sum(AERIAL.values()) - sum(AERIAL[k] for k in ("runs", "share", "trunk", "place", "relay", "guard", "line", "bold", "fists", "lane")))


if __name__ == "__main__":
    unittest.main()
