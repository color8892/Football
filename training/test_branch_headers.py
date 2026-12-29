"""Branches share their past, and the stance turns more headers at goal."""
import unittest

from branch_headers import TARGETS, events, interval, table

DRILL = [(s, "balanced", "balanced", "header-3") for s in range(40)]


class Branches(unittest.TestCase):
    def test_same_choice_gives_the_same_branch(self):
        found = [e for j in DRILL[:12] for e in events(j, flags=(61, 61, 317), seconds=8)]
        self.assertGreater(len(found), 8)
        for e in found:
            self.assertEqual(e["branches"][0], e["branches"][1])
        self.assertTrue(any(e["branches"][0] != e["branches"][2] for e in found))
        self.assertEqual(interval(found, 1), dict(delta=0., ci95=[0., 0.]))

    def test_targets_are_counted_apart(self):
        rows = table([e for j in DRILL for e in events(j, seconds=8)], list(TARGETS))
        self.assertGreater(rows["usual"]["headed"], 10)
        for r in rows.values():
            self.assertLessEqual(r["headed"], r["situations"])
            self.assertLessEqual(max(r["on_target"], r["keeper_touch"]), r["headed"])


if __name__ == "__main__":
    unittest.main()
