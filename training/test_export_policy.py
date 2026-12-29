"""Run with PYTHONPATH=training:target/release python3 training/test_export_policy.py."""
from importlib.util import find_spec
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import numpy as np
import torch

from export_policy import Orders, export, main
from football_env import BUILT_IN, MASK, OBS, TEAM
from train import HEADS, Policy


class TestExport(unittest.TestCase):
    def setUp(self):
        torch.set_num_threads(1)
        torch.manual_seed(42)
        self.policy = Policy().eval()

    def test_mask_and_override(self):
        model = Orders(self.policy, [0, 10])
        obs = torch.zeros(3, TEAM, OBS)
        mask = torch.zeros(3, TEAM, MASK)
        # Force the final option of every masked head, then change one batch item.
        for head in mask.split(HEADS[2:], -1):
            head[:2, :, -1] = 1
            head[2, :, 0] = 1
        with torch.no_grad():
            actions = model(obs, mask).numpy()
        np.testing.assert_array_equal(actions[:, [0, 10]], np.broadcast_to(BUILT_IN, (3, 2, 7)))
        np.testing.assert_array_equal(actions[:2, 1:10, 3:],
                                      np.broadcast_to(np.array(HEADS[2:]) - 1, (2, 9, 4)))
        np.testing.assert_array_equal(actions[2, 1:10, 3:], 0)

    @unittest.skipUnless(find_spec("onnx") and find_spec("onnxruntime"), "requires ONNX and ORT")
    def test_checkpoint_only_and_dynamic_teams(self):
        import onnxruntime as ort

        with tempfile.TemporaryDirectory() as folder:
            checkpoint = Path(folder) / "test.pt"
            path = Path(folder) / "model.onnx"
            torch.save(self.policy.state_dict(), checkpoint)
            main(["--policy", str(checkpoint), "--out", str(path), "--only", "9"])
            session = ort.InferenceSession(str(path), providers=["CPUExecutionProvider"])
            mask = np.ones((3, TEAM, MASK), np.float32)
            mask[:, :, 1:HEADS[2]] = 0
            actions, = session.run(["actions"], {"obs": np.zeros((3, TEAM, OBS), np.float32),
                                                  "mask": mask})
            np.testing.assert_array_equal(actions[:, 9, 3], 0)
            np.testing.assert_array_equal(np.delete(actions, 9, axis=1),
                                          np.broadcast_to(BUILT_IN, (3, TEAM - 1, len(BUILT_IN))))
            self.policy.reflex = True
            teams, error = export(self.policy, path, [])
            self.assertEqual(teams, 40)
            self.assertLess(error, 1e-5)

    @unittest.skipUnless(find_spec("onnx"), "requires ONNX")
    def test_failed_verification_keeps_previous_export(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "model.onnx"
            path.write_bytes(b"previous")
            with patch("export_policy.verify", side_effect=AssertionError("mismatch")):
                with self.assertRaisesRegex(AssertionError, "mismatch"):
                    export(self.policy, path, [0])
            self.assertEqual(path.read_bytes(), b"previous")


if __name__ == "__main__":
    unittest.main()
