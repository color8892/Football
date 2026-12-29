"""Run with PYTHONPATH=training:target/release python3 training/test_policy_replay.py."""
import argparse
import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import numpy as np
import torch

from football_env import ACTION, BUILT_IN, TEAM, FootballEnv
from policy_replay import Controller, indices, main, measure
from train import Policy


class ReplayTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        tmp = TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        cls.root = Path(tmp.name)
        cls.path = cls.root / "fixture.pt"
        with torch.random.fork_rng(devices=[]):
            torch.manual_seed(1)
            torch.save(Policy().state_dict(), cls.path)

    def pair(self, start, *extra):
        out = self.root / start
        summary = main(["--policy", str(self.path), "--start", start, "--seed", "2",
                        "--seconds", "12", "--out", str(out), *extra])
        self.assertEqual(json.loads((out / "comparison.json").read_text()), summary)
        obs, mask = FootballEnv(count=1, **summary["setup"]).reset()
        initial = hashlib.sha256(obs.tobytes() + mask.tobytes()).hexdigest()
        for key in ("builtin", "policy"):
            self.assertEqual(summary[key]["initial_sha256"], initial)
            self.assertEqual(summary[key]["frames"], 361)
        self.assertNotEqual(summary["builtin"]["orders_sha256"], summary["policy"]["orders_sha256"])
        return summary

    def test_drill_selected_player_and_reproducibility(self):
        report = self.pair("header-1", "--only", "9")
        self.assertEqual(report, self.pair("header-1", "--only", "9"))
        self.assertEqual(report["selected"], [9])
        self.assertGreater(report["builtin"]["kpi"]["selected_headers"], 0)
        for key in ("builtin", "policy"):
            game = json.loads((self.root / "header-1" / (key + ".json")).read_text())
            contacts = game["outcome"]["contacts"]
            headers = [c for c in contacts if c["action"] == "header" and c["player"] < TEAM]
            self.assertEqual(report[key]["kpi"]["selected_headers"],
                             sum(c["player"] == 9 for c in headers))
            self.assertEqual(report[key]["kpi"]["headers"], len(headers))
            self.assertTrue(all(c["part"] == "head" for c in headers))
            self.assertEqual(report[key]["kpi"]["goals"],
                             sum(e["kind"] == "goal" and e["team"] == 0
                                 for e in game["outcome"]["events"]))
        with self.assertRaisesRegex(ValueError, "contact"):
            contacts[0]["fraction"] = 2.0
            measure(game, [9])
        with self.assertRaisesRegex(ValueError, "clock"):
            game["frames"][3]["tick"] += 1
            measure(game, [9])

    def test_eleven_players(self):
        report = self.pair("kickoff", "--blue", "press", "--red", "counter")
        self.assertEqual(report["selected"], list(range(TEAM)))
        self.assertEqual(report["policy_minus_builtin"]["contacts"],
                         report["policy"]["kpi"]["contacts"] - report["builtin"]["kpi"]["contacts"])

    def test_masking_and_observation_clock(self):
        obs, mask = FootballEnv(count=1, seconds=12, start="header-dive", composure=True).reset()
        policy = Policy()
        policy.restore(self.path, "cpu")
        act = Controller(12, [9], policy.eval())
        orders = np.frombuffer(act(obs.tobytes(), mask.tobytes()), np.float32).reshape(TEAM, ACTION)
        np.testing.assert_array_equal(np.delete(orders, 9, axis=0), np.tile(BUILT_IN, (TEAM - 1, 1)))
        self.assertGreaterEqual(orders[9, 3], 0)
        with self.assertRaisesRegex(ValueError, "clock"):
            act(obs.tobytes(), mask.tobytes())
        with self.assertRaisesRegex(ValueError, "mask"):
            act(obs.tobytes(), np.zeros_like(mask).tobytes())
        with self.assertRaisesRegex(ValueError, "observation"):
            act(np.full_like(obs, np.nan).tobytes(), mask.tobytes())
        for invalid in ("-1", "11", "2,2"):
            with self.assertRaises(argparse.ArgumentTypeError):
                indices(invalid)


if __name__ == "__main__":
    unittest.main()
