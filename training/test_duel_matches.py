"""Sides, forfeits and pairing of the matches between two settings."""
from concurrent.futures import ThreadPoolExecutor
import subprocess
import unittest

from duel_matches import report, sides

CLI = "target/release/football-cli"


def game(score, headed=(0, 0), abandoned=None):
    return dict(abandoned=abandoned, score=score, passes=[5, 6], completed=[4, 5], saves=[1, 2],
                shootout=[5, 4], mechanics=dict(fouls=[3, 1], headed_goals=headed))


class Duels(unittest.TestCase):
    def test_a_headed_goal_counts_two_points_and_one_goal(self):
        blue, red = sides(game([3, 1], [1, 0]))
        self.assertEqual((blue["points"], blue["goals"], blue["headed"], blue["other"]), (3, 2, 1, 1))
        self.assertEqual((red["points"], red["headed"]), (1, 0))
        self.assertIsNone(sides(game([0, 0], abandoned=1)))
        with self.assertRaises(ValueError):
            sides(game([1, 0], [1, 0]))

    def test_the_first_setting_is_followed_across_sides(self):
        strong, weak = sides(game([1, 0]))
        r = report([(50, [strong, weak], [weak, strong]), (51, [strong, weak], None)], 50, 2)
        self.assertEqual((r["matches"], r["dropped"]), (2, 1))
        self.assertEqual((r["result"]["points"]["wins"], r["result"]["points"]["losses"]), (2, 0))
        # The side alone decides nothing.
        r = report([(50, [strong, weak], [strong, weak])], 50, 1)
        self.assertEqual((r["result"]["goals"]["wins"], r["result"]["goals"]["losses"]), (1, 1))
        self.assertEqual(r["stats"]["goals"]["per_match"], 0)

    def test_equal_sets_play_the_shared_match(self):
        # Without --red-aerial-ai both teams share one set, as before.
        shared = [CLI, "--match", "11", "--composure", "--aerial-ai", "317", "--seconds", "2700", "--seed", "7",
                  "--blue", "wide", "--red", "press"]
        run = lambda *extra: subprocess.check_output([*shared, *extra])
        with ThreadPoolExecutor(3) as pool:
            same, equal, mixed = pool.map(lambda x: run(*x), ((), ("--red-aerial-ai", "317"), ("--red-aerial-ai", "0")))
        self.assertEqual(same, equal)
        self.assertNotEqual(same, mixed)


if __name__ == "__main__":
    unittest.main()
