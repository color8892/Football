"""Fixture isolation, goal-rate aggregation and range validation."""
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

if __package__:
    from .accept_a139 import assess, compare, fixtures, report, save
else:
    from accept_a139 import assess, compare, fixtures, report, save


class PairedAuditTests(unittest.TestCase):
    def test_disjoint_holdout(self):
        matrix = fixtures(True)
        self.assertEqual(len({(c["seed"], c["blue"], c["red"]) for c in matrix}), 100)
        dev = [c["seed"] for c in matrix if c["split"] == "development"]
        independent = [c["seed"] for c in matrix if c["split"] == "holdout"]
        self.assertEqual((len(dev), len(independent)), (30, 70))
        self.assertFalse(set(dev).intersection(independent))
        self.assertTrue(all(c["seconds"] == 5400 for c in matrix))

    def test_mismatched_opponents_and_modes_rejected(self):
        groups = {mode: dict(results=[dict(c, mode=mode, error="test") for c in fixtures(False)])
                  for mode in ("match_tuning", "realism_pass")}
        self.assertEqual(len(report(groups, False)["failures"]), 6)
        row = groups["realism_pass"]["results"][0]
        for k, val in (("red", "press"), ("seed", 100), ("mode", "match_tuning")):
            old = row[k]
            row[k] = val
            with self.assertRaises(ValueError):
                report(groups, False)
            row[k] = old

    def test_forfeit_preserves_original_and_replaces_both_sides(self):
        modes = ("match_tuning", "realism_pass")
        stats = dict(open_crosses=0, cross_attack_headers=0, foot_shots=0, non_penalty_shots=0)
        groups = {m: dict(results=[dict(c, mode=m, stats=stats) for c in fixtures(True)])
                  for m in modes}
        groups[modes[0]]["results"][-1] = dict(fixtures(True)[-1], mode=modes[0], abandoned=0)
        calls = []

        def reserve(**case):
            calls.append(case)
            return dict(stats=stats)

        data = report(groups, True, reserve)
        self.assertEqual(calls, [dict(fixtures(True)[-1], seed=3207, mode=m) for m in modes])
        self.assertEqual(data["forfeits"][0][modes[1]]["seed"], 3107)
        self.assertEqual(data["original"][modes[0]]["complete"], 99)
        self.assertEqual(data["original"][modes[1]]["complete"], 100)
        self.assertEqual(data["holdout"]["pairs"], 70)
        self.assertTrue(all(data["groups"][m]["results"][-1]["seed"] == 3207 for m in modes))

        def broken(**case):
            raise ValueError("malformed reserve")

        invalid = report(groups, True, broken)
        self.assertEqual(len(invalid["failures"]), 2)
        self.assertNotIn("overall", invalid)

    def test_pooled_shot_conversion(self):
        def row(attempts, goals):
            return dict(stats=dict(open_crosses=0, cross_attack_headers=0, foot_shots=attempts,
                                   foot_shot_goals=goals, non_penalty_shots=0, non_penalty_shot_goals=0))
        metrics = compare([row(1, 1), row(9, 1)], [row(2, 1), row(8, 0)])
        self.assertEqual(metrics["after"]["conversion_pct"], 10.)
        self.assertEqual(metrics["delta"]["conversion_pct"], -10.)
        self.assertNotIn("non_penalty_conversion_pct", metrics["after"])
        self.assertFalse(assess(metrics["after"])["cross_attack_header_pct"]["met"])

    def test_strict_rejects_a_miss_even_on_holdout_alone(self):
        met = dict(match_goals=3., pass_pct=80., passes=1050, cross_attack_header_pct=30.,
                   match_penalties=.3)
        good = dict(before=met, after=met, delta={}, pairs=100, targets=assess(met))
        bad = dict(good, pairs=70, targets=assess(dict(met, match_goals=4.)))
        with TemporaryDirectory() as folder:
            path = Path(folder) / "result.json"
            with redirect_stdout(StringIO()), self.assertRaises(SystemExit):
                save(dict(overall=good, holdout=bad, failures=[]), path, True)
            self.assertTrue(path.exists())


if __name__ == "__main__":
    unittest.main()
