"""Small regression checks for paired A107 reporting. No simulator needed."""
import unittest

if __package__:
    from .compare_tempo import cached, compare, metrics, scenarios
else:
    from compare_tempo import cached, compare, metrics, scenarios


def legacy_report():
    stats = dict(passes=12, completed=8, goals=4, headed_goals=1, headers=5, saves=2)
    rows = [dict(case, stats=stats.copy(), points=[2, 1]) for case in scenarios(False)]
    totals = {k: 3 * v for k, v in stats.items()}
    return dict(groups=dict(matches=dict(cases=3, totals=totals, results=rows)), failures=[])


class Tempo(unittest.TestCase):
    def test_unordered_legacy_report_separates_shootout(self):
        report = legacy_report()
        report["groups"]["matches"]["results"].reverse()
        totals = cached(report, scenarios(False))["totals"]
        self.assertEqual((totals["match_goals"], totals["shootout_goals"]), (6, 6))

    def test_wrong_fixture(self):
        for change in (dict(seed=3), dict(seconds=5400), dict(blue="balanced", red="balanced"),
                       dict(calibrated=True)):
            report = legacy_report()
            report["groups"]["matches"]["results"][0].update(change)
            with self.subTest(change=change), self.assertRaises(ValueError):
                cached(report, scenarios(False))

    def test_invalid_aggregate(self):
        report = legacy_report()
        report["groups"]["matches"]["totals"]["passes"] += 1
        with self.assertRaisesRegex(ValueError, "inconsistent"):
            cached(report, scenarios(False))

    def test_pass_rate_pools_counts(self):
        rows = [dict(stats=dict(passes=2, completed=0)), dict(stats=dict(passes=8, completed=7))]
        self.assertEqual(metrics(rows)["pass_pct"], 70)
        self.assertEqual(metrics(rows)["passes"], 5)

    def test_undefined_rate_is_not_zero(self):
        self.assertNotIn("pass_pct", metrics([dict(stats=dict(passes=0, completed=0))]))

    def test_missing_shots_not_imputed(self):
        result = compare([dict(stats=dict(passes=10))], [dict(stats=dict(passes=7, shots=2))])
        self.assertIn("shots", result["unavailable_before"])
        self.assertNotIn("shots", result["delta"])
        self.assertEqual(result["delta"]["passes"], -3)


if __name__ == "__main__":
    unittest.main()
