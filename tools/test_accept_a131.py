"""A131 cache, comparison and goal context checks without a simulator."""
import unittest

if __package__:
    from .accept_a131 import HZ, REQUIRED, cached, goal_context, rapid_blocks, regressions, scenarios, summary
else:
    from accept_a131 import HZ, REQUIRED, cached, goal_context, rapid_blocks, regressions, scenarios, summary


def baseline():
    stats = dict.fromkeys(REQUIRED, 0)
    stats.update(regulation_ticks=60 * HZ, match_goals=1, goals=1, headed_goals=1,
                 headers=1, open_crosses=2, cross_attack_headers=1, cross_unmet=1)
    rows = [dict(c, contact=True, points=[2, 0], stats=stats.copy()) for c in scenarios(False)]
    totals = {key: value * len(rows) for key, value in stats.items()}
    group = dict(cases=len(rows), results=rows, totals=totals)
    return dict(groups=dict(contact=group), failures=[])


def row(crosses, first, goals=1):
    return dict(stats=dict(open_crosses=crosses, cross_attack_headers=first, match_goals=goals))


class CollisionTests(unittest.TestCase):
    def test_rapid_blocks_measures_speed_not_direction(self):
        a = dict(action="block", tick=100, player=2, part="right_boot")
        b = dict(action="block", tick=102, player=0, part="right_boot")
        c = dict(a, tick=106, before=[3., 0., 0.], after=[0., 0., -9.])
        self.assertEqual(rapid_blocks([a, b, c]),
                         dict(rapid_boot_blocks=1, rapid_boot_gains_over_5_mps=1))
        self.assertEqual(rapid_blocks([a, b, dict(c, tick=107)])["rapid_boot_blocks"], 0)
        self.assertEqual(rapid_blocks([a, b, dict(c, after=[-3., 0., 0.])])[
            "rapid_boot_gains_over_5_mps"], 0)


class CacheTests(unittest.TestCase):
    def test_unordered_a123_contact_results(self):
        report = baseline()
        report["groups"]["contact"]["results"].reverse()
        self.assertEqual(cached(report, scenarios(False))["totals"]["match_goals"], 3)
        with self.assertRaises(ValueError):
            cached(report, scenarios(True))

    def test_wrong_fixture_or_invalid_mode(self):
        for change in (dict(seed=1), dict(seconds=5400), scenarios(False)[1],
                       dict(match_tuning=True), dict(contact=False), dict(mode="calibrated"),
                       dict(error="timeout"), dict(points=[1, 0])):
            report = baseline()
            report["groups"]["contact"]["results"][0].update(change)
            with self.subTest(change=change), self.assertRaises(ValueError):
                cached(report, scenarios(False))

    def test_inconsistent_aggregate_or_failed_run(self):
        for change in (dict(mode="full"), dict(failures=["timeout"]), dict(groups={})):
            report = baseline()
            report.update(change)
            with self.subTest(change=change), self.assertRaises(ValueError):
                cached(report, scenarios(False))
        report = baseline()
        group = report["groups"]["contact"]
        group["totals"]["match_goals"] += 1
        with self.assertRaisesRegex(ValueError, "totals"):
            cached(report, scenarios(False))
        group["results"].pop()
        with self.assertRaisesRegex(ValueError, "size"):
            cached(report, scenarios(False))

    def test_bad_stats_even_if_aggregate_matches(self):
        for key, value in (("headers", -1), ("cross_unmet", 0), ("passes", float("nan")),
                           ("regulation_ticks", 59 * HZ), ("completed", 1), ("goals", 2)):
            report = baseline()
            group = report["groups"]["contact"]
            for r in group["results"]:
                r["stats"][key] = value
            group["totals"][key] = value * len(group["results"])
            with self.subTest(key=key), self.assertRaises(ValueError):
                cached(report, scenarios(False))


class MetricsTests(unittest.TestCase):
    def test_pooled_share_and_full_gate(self):
        old = [row(1, 1), row(9, 1)]
        new = [row(10, 2, 2), row(10, 1)]
        result = summary(old, new)
        self.assertEqual(result["before"]["cross_attack_header_pct"], 20)
        self.assertEqual(result["delta"]["cross_attack_header_pct"], -5)
        self.assertEqual(len(regressions(result)), 2)
        self.assertFalse(regressions(summary(new, old)))
        self.assertFalse(regressions(summary(old, old)))

    def test_no_crosses_is_missing_not_zero(self):
        for old, new in (([row(0, 0)], [row(1, 0)]), ([row(1, 0)], [row(0, 0)])):
            result = summary(old, new)
            self.assertNotIn("cross_attack_header_pct", result["delta"])
            self.assertTrue(regressions(result))

    def test_rebound_window_direction_and_stoppages(self):
        events = []
        for i, (barrier, delay, team) in enumerate([
            (None, 3 * HZ, 1), (None, 3 * HZ + 1, 1), (None, HZ, 0),
            ("catch", HZ, 1), ("throw_in", HZ, 1), ("shootout", HZ, 1),
        ]):
            start = 4 * HZ * i
            events.append(dict(kind="parry", tick=start, team=0))
            events.append(dict(kind="punch", tick=start, team=0))
            if barrier:
                events.append(dict(kind=barrier, tick=start+1, team=0))
            events.append(dict(kind="goal", tick=start+delay, team=team))
        result = goal_context(dict(events=events, mechanics=dict(penalties_scored=[1, 1])))
        self.assertEqual(result, dict(penalty_goals=2, goals_within_3s_of_parry_or_punch=1))


if __name__ == "__main__":
    unittest.main()
