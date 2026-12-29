"""PYTHONPATH=training:target/release python3 -B training/test_curriculum.py"""
from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import shlex
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import curriculum
import train


class Curriculum(unittest.TestCase):
    def setUp(self):
        self.plan = curriculum.plan(curriculum.arguments(["--count", "2", "--steps", "8",
                                                          "--threads", "1", "--iterations", "1"]))
        self.by_start = {s["options"]["start"]: s for s in self.plan["stages"]}

    def test_real_simulator_smoke_and_reproducible_files(self):
        with TemporaryDirectory() as tmp:
            out = Path(tmp) / "pilot's folder"
            args = ["--out", str(out), "--count", "2", "--threads", "1", "--smoke"]
            with redirect_stdout(io.StringIO()) as stdout:
                curriculum.main(args)
            manifest = (out / "curriculum.json").read_text()
            self.assertEqual(manifest, stdout.getvalue())
            with redirect_stdout(io.StringIO()) as commands:
                curriculum.main(args[:-1] + ["--format", "shell"])
            self.assertEqual(manifest, (out / "curriculum.json").read_text())
            self.assertEqual(commands.getvalue(), (out / "commands.sh").read_text())
            self.assertFalse(list(out.glob("*.pt")))
            previous = None
            for stage in json.loads(manifest)["stages"]:
                self.assertEqual(stage["options"].get("policy"), previous)
                self.assertEqual(shlex.split(stage["command"]), stage["argv"])
                previous = stage["options"]["out"]

    def test_every_command_passes_train_parser_without_training(self):
        # Keep real argument parsing and validation. Substitute both the
        # network and the actual trainer, including checkpoint loading.
        for stage in self.plan["stages"]:
            job = stage["job"]
            with self.subTest(stage=stage["name"]), patch.object(train, job) as run, \
                    patch.object(train, "Policy"), patch.object(sys, "argv", stage["argv"][2:]), \
                    patch.object(train.np.random, "seed"), patch.object(train.torch, "manual_seed"), \
                    redirect_stdout(io.StringIO()):
                train.main()
                args = run.call_args.args[0]
                for key, value in stage["options"].items():
                    self.assertEqual(getattr(args, key), value, key)
                if job == "improve":
                    self.assertLess(args.warm, args.iterations)
                    self.assertEqual([i for i in range(11) if i not in args.built_in], stage["players"])
                    self.assertFalse(args.only)

    def test_random_roles_and_keeper_are_not_confused_with_fixed_diver(self):
        for level in range(1, 5):
            stage = self.by_start[f"header-{level}"]
            self.assertEqual(stage["players"], list(range(1, 11)))
            self.assertNotIn("deliveries", stage["options"].get("rewards", {}))
        self.assertEqual(self.by_start["header-dive"]["players"], [9])
        self.assertEqual(self.by_start["guard-1"]["options"]["only"], [0])
        for start in ("guard-2", "guard-duo"):
            cfg = self.by_start[start]["options"]
            self.assertEqual(cfg["built_in"], list(range(1, 11)))
            self.assertGreater(cfg["rewards"]["saves"], 0)
            self.assertLess(cfg["rewards"]["conceded"], 0)
        self.assertGreater(self.by_start["attack"]["options"]["rewards"]["deliveries"], 0)
        self.assertEqual(self.by_start["open"]["options"]["built_in"], [])
        self.assertEqual(self.plan["stages"][-1]["job"], "selfplay")

    def test_missing_reward_signal_is_caught_before_launch(self):
        self.plan["stages"][0]["options"]["rewards"] = {"headers": 1}
        with self.assertRaisesRegex(ValueError, "headers"):
            curriculum.smoke(self.plan)

    def test_gpu_scale_changes_commands_without_needing_a_gpu(self):
        args = curriculum.arguments(["--count", "128", "--threads", "6", "--device", "cuda",
                                     "--iterations", "40", "--seed", "5"])
        for stage in curriculum.plan(args)["stages"]:
            cfg = stage["options"]
            self.assertEqual((cfg["count"], cfg["threads"], cfg["device"], cfg["seed"]),
                             (128, 6, "cuda", 5))
            self.assertTrue(cfg["composure"])

    def test_rejects_invalid_rollouts(self):
        for key, value in (("count", "0"), ("steps", "1"), ("threads", "-1"),
                           ("seed", str(2**32)), ("iterations", "0")):
            with self.subTest(key=key), redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                curriculum.arguments(["--" + key, value])


if __name__ == "__main__":
    unittest.main()
