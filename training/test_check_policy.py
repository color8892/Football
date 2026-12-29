"""CPU-only audit tests. No optimization or external checkpoints required."""
import json
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import torch

import check_policy as check


class TestAudit(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        old_threads = torch.get_num_threads()
        cls.addClassCleanup(torch.set_num_threads, old_threads)
        torch.set_num_threads(1)

    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.before = Path(tmp.name) / "before.pt"
        self.policy = Path(tmp.name) / "after.pt"
        self.report = Path(tmp.name) / "audit" / "result.json"
        with torch.random.fork_rng(devices=[]):
            torch.manual_seed(4)
            self.weights = check.Policy().state_dict()

    def cli(self):
        with patch.object(sys, "argv", ["check_policy", "--policy", str(self.policy),
                                      "--before", str(self.before), "--out", str(self.report)]):
            code = check.main()
        return code, json.loads(self.report.read_text(encoding="utf-8"))

    def test_actor_only_change_replays_identically_and_scores_exact_delta(self):
        torch.save(self.weights, self.before)
        bias = self.weights["actor.7.bias"]
        bias[0] += 0.25
        torch.save(self.weights, self.policy)
        code, report = self.cli()
        self.assertEqual(code, 0, report)
        self.assertTrue(report["ok"] and report["reload_identical"])
        self.assertEqual(report["delta"]["changed_parameters"], 1)
        self.assertEqual(report["delta"]["by_module"], dict(actor=1, critic=0, spread=0))
        self.assertAlmostEqual(report["delta"]["l2"], 0.25)
        self.assertEqual(report["checked_orders"], report["decisions"] * 11)
        self.assertGreater(report["decisions"], 0)
        self.assertTrue(report["match"]["composure"])
        self.assertGreaterEqual(report["frames"], 241)
        self.assertEqual(len(report["replay_sha256"]), 64)

    def test_critic_only_warmup_is_not_an_actor_update(self):
        torch.save(self.weights, self.before)
        self.weights["critic.7.bias"][0] += 0.25
        torch.save(self.weights, self.policy)
        code, report = self.cli()
        self.assertEqual(code, 1)
        self.assertIn("actor did not change", report["error"])

    def test_unchanged_policy_fails_and_writes_a_report(self):
        torch.save(self.weights, self.policy)
        torch.save(self.weights, self.before)
        code, report = self.cli()
        self.assertEqual(code, 1)
        self.assertFalse(report["ok"])
        self.assertIn("unchanged", report["error"])

    def test_wrong_architecture_nonfinite_and_invalid_variance(self):
        for key, value in [
            ("actor.7.weight", self.weights["actor.7.weight"][:-1]),
            ("critic.7.bias", torch.tensor([float("nan")])),
            ("actor.7.bias", self.weights["actor.7.bias"].double()),
            ("spread", torch.tensor([-1000., 0.])),
        ]:
            with self.subTest(key=key):
                torch.save({**self.weights, key: value}, self.policy)
                with self.assertRaises(ValueError):
                    check.load_policy(self.policy)
        del self.weights["critic.7.bias"]
        torch.save(self.weights, self.policy)
        with self.assertRaisesRegex(ValueError, "keys"):
            check.load_policy(self.policy)

    def test_invalid_mask_cannot_generate_an_accepted_order(self):
        obs, mask = check.FootballEnv(1, **check.MATCH).reset()
        mask = mask.copy()
        mask[0, 0, 0, -check.HEADS[-1]:] = 0
        with self.assertRaisesRegex(ValueError, "illegal"):
            check.infer(check.Policy(), obs, mask)

    def test_whole_module_deserialization_is_refused(self):
        import pickle
        torch.save(check.Policy(), self.policy)
        with self.assertRaises(pickle.UnpicklingError):
            check.load_policy(self.policy)


if __name__ == "__main__":
    unittest.main()
