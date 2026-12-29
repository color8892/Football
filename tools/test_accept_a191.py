"""Check that the A191 holdout is new and a forfeit stays visible."""
import unittest

if __package__:
    from . import accept_a155, accept_a191 as audit
else:
    import accept_a155
    import accept_a191 as audit


class BenchmarkTests(unittest.TestCase):
    def test_fresh_holdout(self):
        new, old = audit.fixtures(True), accept_a155.fixtures(True)
        self.assertEqual((new[:30], len(new)), (old[:30], 100))
        # Forfeits are replaced in steps of one hundred seeds.
        used = {r["seed"] + 100 * k for r in old[30:] for k in range(6)}
        self.assertTrue({r["seed"] for r in new[30:]}.isdisjoint(used))

    def test_candidate_forfeit_is_reported(self):
        stats = dict(open_crosses=10, cross_attack_headers=3, foot_shots=0, non_penalty_shots=0)
        groups = {mode: dict(results=[dict(c, mode=mode, stats=stats) for c in audit.fixtures(True)])
                  for mode in audit.MODES}
        groups["aerial_ai"]["results"][-1] = dict(audit.fixtures(True)[-1], mode="aerial_ai", abandoned=0)
        data = audit.report(groups, True, lambda **kw: dict(stats=stats))
        self.assertFalse(data["holdout"]["targets"]["abandoned"]["met"])
        self.assertTrue(data["development"]["targets"]["abandoned"]["met"])


if __name__ == "__main__":
    unittest.main()
