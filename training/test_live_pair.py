import tempfile
import unittest
from pathlib import Path

import numpy as np
import torch

import football_sim
from check_live_pair import CLOSE, compare
from export_pair import pack
from fit_winger import VERSION, Foresight, Receiver, Winger
from football_env import OBS


def model(kind, folder, heads, bonus):
    shape, options = kind.kind
    nets = [Foresight(*shape[:2], heads) for _ in range(2)]
    path = Path(folder) / f"{kind.__name__}.pt"
    torch.save(dict(version=VERSION, shape=[*shape[:2], heads], options=[list(o) for o in options], margin=.01,
                    bonus=bonus, nets=[n.state_dict() for n in nets]), path)
    return kind(path)


class LivePair(unittest.TestCase):
    def test_the_game_chooses_what_torch_chooses(self):
        torch.manual_seed(3)
        obs = np.random.default_rng(3).uniform(-1, 1, (200, OBS)).astype(np.float32)
        for heads, bonus in ((5, (0., 0.)), (7, (.25, .1))):
            with self.subTest(heads=heads), tempfile.TemporaryDirectory() as folder:
                both = [model(k, folder, heads, bonus) for k in (Winger, Receiver)]
                pair = football_sim.LivePair(pack(*both))
                for kind, m in zip(("serve", "finish"), both):
                    r = compare(pair, m, kind, obs)
                    self.assertEqual(r["situations"], len(obs))
                    self.assertLess(r["largest_error"], CLOSE)
                    self.assertLess(r["largest_gap"], 2 * CLOSE)

    def test_a_damaged_file_or_view_is_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            raw = pack(*(model(k, folder, 5, (0., 0.)) for k in (Winger, Receiver)))
        with self.assertRaisesRegex(ValueError, "damaged"):
            football_sim.LivePair(raw[:900] + b"x" + raw[901:])
        with self.assertRaisesRegex(ValueError, "broken"):
            football_sim.LivePair(raw).choose("serve", np.full(OBS, np.nan, np.float32).tobytes())


if __name__ == "__main__":
    unittest.main()
