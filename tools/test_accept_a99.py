"""Checks for the acceptance gate itself, independent of CLI artifacts."""
import unittest

if __package__:
    from .accept_a99 import batch, check_numbers, validate
else:
    from accept_a99 import batch, check_numbers, validate


def result():
    return dict(
        abandoned=None, added=[60, 60], fitness=[{}] * 22,
        events=[dict(tick=100, kind="goal", points=2, team=0),
                dict(tick=662400, kind="fulltime")],
        score=[2, 0], shootout=[0, 0], winner=0,
        mechanics={"full": {}, "active": {}}, contacts=[],
        passes=[0, 0], completed=[0, 0], saves=[0, 0],
    )


class HeadlessAcceptance(unittest.TestCase):
    def test_invalid_vector_values(self):
        for value in (None, float("inf"), float("-inf"), float("nan")):
            with self.subTest(value=value), self.assertRaises(ValueError):
                check_numbers({"target": [0, value, 1]})

    def test_vacant_runner_slots_and_unclaimed_ball(self):
        check_numbers(dict(owner=None, lanes=[None], checks=[None], runners=[None]))

    def test_headed_goal_is_one_goal_and_two_points(self):
        self.assertEqual(validate(result(), 5400)["headed_goals"], 1)

    def test_inconsistent_points(self):
        with self.assertRaisesRegex(ValueError, "points"):
            validate(dict(result(), score=[1, 0]), 5400)

    def test_wrong_winner(self):
        with self.assertRaisesRegex(ValueError, "winner"):
            validate(dict(result(), winner=1), 5400)

    def test_tiebreak_resolves_draw(self):
        game = result()
        game["score"] = [0, 0]
        game["shootout"] = [1, 0]
        game["events"] = [dict(tick=662400, kind="shootout"),
                          dict(tick=662405, kind="goal", points=1, team=0),
                          dict(tick=662420, kind="fulltime")]
        stats = validate(game, 5400)
        self.assertEqual((stats["match_goals"], stats["shootout_goals"]), (0, 1))

    def test_missing_added_time(self):
        with self.assertRaisesRegex(ValueError, "whistle"):
            validate(dict(result(), added=[60, 61]), 5400)

    def test_batch_retains_failing_seed_and_continues(self):
        def run(seed):
            if seed == 3:
                raise ValueError("incomplete")
            return {"stats": {"headers": 1}}

        report = batch(run, [dict(seed=s) for s in (2, 3, 4)], 2)
        self.assertEqual(report["totals"]["headers"], 2)
        self.assertEqual(report["results"][1], {"seed": 3, "error": "ValueError: incomplete"})


if __name__ == "__main__":
    unittest.main()
