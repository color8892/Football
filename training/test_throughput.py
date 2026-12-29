"""Run with PYTHONPATH=training:target/release python3 -B training/test_throughput.py."""
import io
import json
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import numpy as np

import throughput as bench


class Throughput(unittest.TestCase):
    def test_cpu_report_excludes_warmup_and_does_not_save_weights(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "report.json"
            with redirect_stdout(io.StringIO()), patch.object(bench.torch, "save") as save:
                bench.main(["--counts", "1,2", "--steps", "2", "--warmup", "1",
                            "--device", "cpu", "--threads", "1", "--repeats", "2",
                            "--start", "header-1,header-2", "--out", str(path)])
                save.assert_not_called()
            report = json.loads(path.read_text())
        self.assertTrue(report["composure"])
        rows = report["results"]
        self.assertEqual([r["count"] for r in rows], [1, 2])
        for row in rows:
            self.assertEqual(len(row["runs"]), 2)
            for run in row["runs"]:
                for phase in ("simulation", "closed_loop"):
                    m = run[phase]
                    self.assertEqual(m["env_steps"], row["count"] * 2)
                    self.assertAlmostEqual(m["simulated_seconds"], row["count"] * 0.2)
                    self.assertAlmostEqual(m["player_decisions_per_s"], m["env_steps_per_s"] * 11)
                    self.assertAlmostEqual(m["simulated_seconds_per_s"] * m["elapsed_s"],
                                           m["simulated_seconds"])
                self.assertGreater(run["policy"]["player_decisions_per_s"], 0)
                self.assertEqual(run["update"]["batch_players"], row["count"] * 11)
                self.assertGreater(run["update"]["ms_per_update"], 0)
            self.assertAlmostEqual(row["closed_loop"]["env_steps_per_s"], sum(
                run["closed_loop"]["env_steps_per_s"] for run in row["runs"]) / 2)
        winner = max(rows, key=lambda r: r["closed_loop"]["env_steps_per_s"])
        self.assertEqual(report["recommended_count"], winner["count"])

    def test_clock_includes_skipped_time_and_only_one_player_per_match(self):
        obs = np.zeros((2, 1, 11, 165), np.float32)
        obs[:, :, :, -7] = np.array([1 - 12 / 14400, 1 - 513 / 14400])[:, None, None]
        np.testing.assert_array_equal(bench.clock_ticks(obs, 120), [12, 513])

    def test_reject_invalid_sizes_and_missing_gpu(self):
        with redirect_stderr(io.StringIO()), patch.object(bench.torch.cuda, "is_available",
                                                          return_value=False):
            for arg in ("--counts=0,1", "--counts=2,2", "--threads=0", "--steps=0",
                        "--warmup=-1", "--repeats=0", "--device=cuda"):
                with self.subTest(arg=arg), self.assertRaises(SystemExit):
                    bench.arguments([arg])


if __name__ == "__main__":
    unittest.main()
