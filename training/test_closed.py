from concurrent.futures import ProcessPoolExecutor
from concurrent.futures.process import BrokenProcessPool
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import numpy as np
import torch

from collect_closed import collect, finished, play
from collect_closed import digest
from football_env import OBS
from opponents import TRAINING
from receiver import CHAIN, FINISHES
from test_live_pair import model
from fit_winger import Receiver, Winger


def fake(job):
    """A shard without a match. The marks ask for one failure, or for a killed worker."""
    folder, c, k = job
    mark = Path(folder) / f"mark{k}"
    if k in c["fail"] and not mark.exists():
        mark.touch()
        if c["kill"]:
            os._exit(1)
        raise OSError("disk")
    path = Path(folder) / f"{k:05d}.npz"
    np.savez(path, x=np.full(3, k))
    note = dict(shard=k, seed=k, config=c["id"], steps=10, seconds=.1, sha256=digest(path))
    path.with_suffix(".json").write_text(json.dumps(note))
    return note


class Shards(unittest.TestCase):
    def run_it(self, folder, steps, fail=(), kill=False):
        c = dict(id="a", fail=list(fail), kill=kill)
        (Path(folder) / "config.json").unlink(missing_ok=True)
        return collect(folder, c, steps, 2, make=fake)

    def test_goes_on_where_it_stopped_and_repeats_what_is_damaged(self):
        with tempfile.TemporaryDirectory() as folder:
            self.assertEqual(self.run_it(folder, 40)["steps"], 40)
            times = {p.name: p.stat().st_mtime_ns for p in Path(folder).glob("*.npz")}
            (Path(folder) / "00001.npz").write_bytes(b"cut")
            (Path(folder) / "00002.json").unlink()
            self.assertEqual(sorted(finished(folder, "a")), [0, 3])
            self.assertEqual(finished(folder, "other"), {})
            self.assertEqual(self.run_it(folder, 60)["steps"], 60)
            now = {p.name: p.stat().st_mtime_ns for p in Path(folder).glob("*.npz")}
            self.assertEqual([k for k in times if times[k] == now[k]], [k for k in times if k in ("00000.npz", "00003.npz")])
            self.assertEqual(np.load(Path(folder) / "00001.npz")["x"].tolist(), [1, 1, 1])

    def test_a_failure_or_a_killed_worker_is_repeated(self):
        for kill in (False, True):
            with self.subTest(kill=kill), tempfile.TemporaryDirectory() as folder:
                report = self.run_it(folder, 50, fail=(1, 3), kill=kill)
                self.assertGreaterEqual(report["steps"], 50)
                self.assertTrue(report["failed"])

    def test_a_worker_that_dies_before_the_next_shard_is_handed_out(self):
        class Dying(ProcessPoolExecutor):
            left = [3]

            def submit(self, *args, **kwargs):
                self.left[0] -= 1
                if self.left[0] == 0:
                    raise BrokenProcessPool("a worker died")
                return super().submit(*args, **kwargs)

        with tempfile.TemporaryDirectory() as folder, patch("collect_closed.ProcessPoolExecutor", Dying):
            self.assertGreaterEqual(self.run_it(folder, 50)["steps"], 50)
            self.assertEqual(Dying.left[0] < 0, True)

    def test_other_settings_are_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            self.run_it(folder, 20)
            with self.assertRaises(SystemExit):
                collect(folder, dict(id="b", fail=[], kill=False), 20, 2, make=fake)


class Play(unittest.TestCase):
    def test_a_shard_repeats_and_counts_only_the_matches(self):
        torch.manual_seed(1)
        with tempfile.TemporaryDirectory() as folder:
            for kind in (Winger, Receiver):
                model(kind, folder, 5, (0., 0.))
            c = dict(winger=f"{folder}/Winger.pt", receiver=f"{folder}/Receiver.pt", matches=2, seconds=240, tries=2, others=1,
                     explore=.5, horizon=2., pool=list(TRAINING.values()))
            (a, count), (b, again) = play(c, 12_580_000), play(c, 12_580_000)
        self.assertEqual(count, again)
        self.assertTrue(all((a[k] == b[k]).all() for k in a))
        self.assertLessEqual(count["steps"], 2 * 240 * 10 + 2)
        n = count["winger_situations"]
        self.assertGreater(n, 0)
        self.assertEqual(a["winger_obs"].shape, (n, OBS))
        self.assertEqual(a["winger_out"].shape, (n, 3, len(CHAIN)))
        self.assertEqual(count["winger_copies"], 3 * n)
        if count["receiver_situations"]:
            self.assertEqual(a["receiver_out"].shape[1:], (len(FINISHES), len(CHAIN)))


if __name__ == "__main__":
    unittest.main()
