"""Check A155 paired scheduling, discipline accounting and replacement policy."""
import unittest

if __package__:
    from . import accept_a155 as audit
else:
    import accept_a155 as audit


class BenchmarkTests(unittest.TestCase):
    def test_fresh_holdout(self):
        new = audit.fixtures(True)
        old = audit.paired.fixtures(True)
        self.assertEqual(new[:30], old[:30])
        self.assertEqual(len(new), 100)
        self.assertEqual(len({(r["seed"], r["blue"], r["red"]) for r in new}), 100)
        self.assertTrue({r["seed"] for r in new[30:]}.isdisjoint(r["seed"] for r in old))
        self.assertEqual({r["seconds"] for r in audit.fixtures(False)}, {90})

    def test_candidate_forfeit_remains_a_miss_after_replacement(self):
        stats = dict(open_crosses=10, cross_attack_headers=3, foot_shots=0, non_penalty_shots=0)
        groups = {mode: dict(results=[dict(c, mode=mode, stats=stats) for c in audit.fixtures(True)])
                  for mode in audit.MODES}
        for mode in audit.MODES:
            rows = groups[mode]["results"]
            original = rows[-1]
            rows[-1] = dict(audit.fixtures(True)[-1], mode=mode, abandoned=0)
            data = audit.report(groups, True, lambda **kw: dict(stats=stats))
            self.assertEqual(data["holdout"]["pairs"], 70)
            for split in ("overall", "holdout"):
                self.assertEqual(data[split]["targets"]["abandoned"]["met"], mode != "composure")
            self.assertTrue(data["development"]["targets"]["abandoned"]["met"])
            rows[-1] = original

    def test_delayed_legacy_card_is_counted_only_in_shootout(self):
        game = dict(mechanics=dict(yellows=[0, 0], reds=[1, 0], injuries=[0, 0]),
                    events=[dict(kind="shootout", tick=1200), dict(kind="red", tick=1201)])
        counts = audit.analyze(game)
        audit.check_events(game, counts)
        self.assertEqual((counts["reds"], counts["shootout_reds"]), (0, 1))

    def test_invalid_discipline_and_event_partitions(self):
        game = dict(mechanics=dict(yellows=[0, 0], reds=[1, 0], injuries=[0, 0]), events=[])
        counts = audit.analyze(game)
        with self.assertRaises(ValueError):
            audit.check_events(game, counts)
        counts.update(reds=1, direct_reds=1)
        audit.check_events(game, counts)
        for bad in (dict(second_yellow_reds=1), dict(counter_goals=1),
                    dict(rapid_return_completions=1)):
            with self.assertRaises(ValueError):
                audit.check_events(game, dict(counts, **bad))


if __name__ == "__main__":
    unittest.main()
