"""Small CPU runs through the same optimizer and native environment as Colab."""
from contextlib import redirect_stdout
import io
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import torch

import train


class TestTraining(unittest.TestCase):
    def setUp(self):
        torch.set_num_threads(1)
        self.folder = TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.path = Path(self.folder.name) / "test.pt"

    def fit(self, *args):
        argv = ["train.py", *args, "--threads", "1", "--count", "2", "--steps", "4",
                "--iterations", "2", "--device", "cpu", "--batch", "32",
                "--composure", "--out", str(self.path)]
        with patch("sys.argv", argv), redirect_stdout(io.StringIO()):
            train.main()
        return torch.load(self.path, weights_only=True, map_location="cpu")

    def test_actor_and_critic_after_warmup_and_mixed_selfplay(self):
        before = self.fit("imitate", "--start", "header-1", "--updates", "2")
        after = self.fit("improve", "--start", "attack", "--mirror", "0.5",
                         "--policy", str(self.path), "--warm", "1", "--epochs", "1")
        for kind in ("actor.", "critic."):
            self.assertTrue(any(not torch.equal(before[k], after[k])
                                for k in after if k.startswith(kind)))
        policy = train.Policy()
        policy.restore(self.path, "cpu")
        for k, v in policy.state_dict().items():
            self.assertTrue(torch.isfinite(v).all() and torch.equal(v, after[k]))

    def test_failed_save_keeps_checkpoint(self):
        model = train.Policy()
        args = SimpleNamespace(out=self.path)
        train.save(args, model)
        previous = self.path.read_bytes()
        with patch("train.torch.save", side_effect=OSError("disk full")), self.assertRaises(OSError):
            train.save(args, model)
        with torch.no_grad():
            model.spread.fill_(float("nan"))
        with self.assertRaises(FloatingPointError):
            train.save(args, model)
        self.assertEqual(list(self.path.parent.iterdir()), [self.path])
        self.assertEqual(previous, self.path.read_bytes())

    def test_empty_near_selection_cannot_produce_checkpoint(self):
        with self.assertRaisesRegex(ValueError, "No PPO samples"):
            self.fit("improve", "--start", "header-1", "--near", "0.00001", "--warm", "0")
        self.assertFalse(self.path.exists())

    def test_receivers_in_batch_and_uniform_fallback(self):
        selected = train.imitation_batch(30, 10, "cpu", torch.tensor([4, 8]), 0.5)
        self.assertEqual(selected.shape, (10,))
        self.assertTrue(all(i in (4, 8) for i in selected[-5:].tolist()))
        torch.manual_seed(13)
        ordinary = train.imitation_batch(10, 30, "cpu", None, 0)
        torch.manual_seed(13)
        empty = train.imitation_batch(10, 30, "cpu", torch.tensor([], dtype=torch.long), 1)
        self.assertTrue(torch.equal(ordinary, empty))
        self.fit("imitate", "--start", "header-1", "--receiver-share", "0.5",
                 "--only", "9,10", "--updates", "1")


if __name__ == "__main__":
    unittest.main()
