"""A199. The first second ball after a cross counts once, and rewards only change the choice."""
import tempfile
import unittest
from pathlib import Path

import numpy as np

from collect_pair import SETTINGS
from collect_winger import situations
from receiver import CHAIN, SERVICES, chains

try:
    import torch
    from fit_winger import VERSION, Foresight, Receiver, worth
    from reward_second import REWARDS
    from receiver import FEEL, FINISHES, HEADS, SECOND, WISH
except ImportError:
    torch = None


class TestSecond(unittest.TestCase):
    def test_every_cross_has_one_second_ball_at_most(self):
        env, lanes, _ = next(situations("wing-1", 9590000, 200, 8, SETTINGS))
        jobs = [(int(n), SERVICES[k]) for n in lanes for k in range(2, len(SERVICES), 9)]
        out = chains(env, jobs, 12.)
        at = {name: out[:, k] for k, name in enumerate(CHAIN)}
        first = at["regained"] + at["cleared"]
        self.assertGreater(at["regained"].sum(), 20)
        self.assertGreater(at["cleared"].sum(), 20)
        self.assertTrue((first <= at["struck"]).all())
        for name in ("kept_on", "again"):
            self.assertGreater(at[name].sum(), 0)
            self.assertTrue((at[name] <= at["regained"]).all())
        # Points after the second ball are part of the points, not extra.
        self.assertTrue((at["again_points"] <= at["points"]).all())
        self.assertTrue((at["again_points"] <= 2 * at["again"]).all())
        np.testing.assert_array_equal(out, chains(env, jobs, 12.))

    @unittest.skipIf(torch is None, "needs PyTorch")
    def test_only_the_reward_differs(self):
        chances = torch.rand(20, 4, 7)
        base = worth(chances)
        torch.testing.assert_close(worth(chances, REWARDS["none"]), base)
        torch.testing.assert_close(worth(chances, REWARDS["won"]), base + .25 * chances[..., 5])
        torch.testing.assert_close(worth(chances, REWARDS["kept"]), base + .25 * chances[..., 6])
        heads = len(HEADS) + len(SECOND)
        saved = dict(version=VERSION, shape=[FEEL, WISH, heads], options=[list(f) for f in FINISHES], margin=0.,
                     nets=[Foresight(FEEL, WISH, heads).state_dict()], bonus=REWARDS["won"])
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "receiver.pt"
            torch.save(saved, path)
            self.assertEqual(Receiver(path).bonus, REWARDS["won"])
            torch.save({**saved, "shape": [FEEL, WISH, heads + 1]}, path)
            with self.assertRaises(ValueError):
                Receiver(path)


if __name__ == "__main__":
    unittest.main()
