"""Strength adds speed, the contact never adds energy."""
import unittest

import numpy as np

from football_env import AERIAL_AI
from header_audit import headers


class HeaderAudit(unittest.TestCase):
    def test_power_and_energy(self):
        out = {}
        for power in ("soft", "hard"):
            rows = [r for s in range(700, 712) for r in headers(("header-1", s, power, AERIAL_AI | 128))]
            self.assertGreater(len(rows), 20)
            self.assertLess(max(r["energy"] for r in rows), 1.001)
            self.assertTrue(all(0 <= r["balance"] <= 1 and r["spin_out"] <= 95.01 for r in rows))
            out[power] = np.mean([r["speed_out"] for r in rows])
        self.assertGreater(out["hard"], out["soft"] + 1)

    def test_no_record_without_the_flag(self):
        self.assertEqual(headers(("header-1", 700, "hard", 0)), [])


if __name__ == "__main__":
    unittest.main()
