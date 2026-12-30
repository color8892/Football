"""Own goals, lay-offs and the teammate's goals never share a count."""
from concurrent.futures import ProcessPoolExecutor
from functools import partial
import unittest

from relay_headers import events, lane, outcome, situation, summary


def branch(chain, goal=False, mate=(8, .9, 1.65), kept=False):
    return dict(header=dict(player=9), chain=chain, goal=goal, mate=mate, kept=kept)


class Relays(unittest.TestCase):
    def test_counts_are_apart(self):
        hit = lambda *a, **k: +outcome({}, branch(*a, **k))
        self.assertEqual(hit([], goal=True)["own_goal"], 1)
        served = hit([(5, 8, "shot"), (9, 11, "parry")], goal=True)
        self.assertEqual((served["received"], served["mate_goal"], served["own_goal"], served["other_goal"]), (1, 1, 0, 0))
        self.assertEqual(hit([(5, 8, "header")], goal=True)["mate_goal"], 1)
        trap = hit([(5, 8, "trap"), (9, 7, "shot")], goal=True)
        self.assertEqual((trap["received"], trap["mate_shot"], trap["other_goal"]), (1, 0, 1))
        lost = hit([(5, 13, "header"), (9, 8, "shot")], goal=True)
        self.assertEqual((lost["cut_out"], lost["received"], lost["mate_goal"], lost["other_goal"]), (1, 0, 0, 1))
        self.assertEqual(outcome({}, dict(header=None))["headed"], 0)

    def test_situations(self):
        body = lambda x, z: dict(pos=[x, 0, z], vel=[0, 0, 0])
        players = [body(40, 40) for _ in range(22)]
        players[8] = body(8, 0)
        e = dict(player=9, players=players, ball=body(0, 0), meet_s=.3)
        self.assertEqual(situation(e, branch([])), "free teammate")
        players[15] = body(4, .2)
        self.assertLess(lane(e, 8)[0], .3)
        self.assertEqual(situation(e, branch([])), "lane closed")
        self.assertEqual(situation(e, branch([], mate=None)), "no teammate")

    def test_branches_aim_at_the_teammate(self):
        # Practice has nobody onside to serve, so this takes real matches.
        with ProcessPoolExecutor(8) as pool:
            found = [e for g in pool.map(partial(events, seconds=900), [(s, "wide", "wide", None) for s in range(20970, 20978)])
                     for e in g]
        pairs = [(e["branches"][0]["header"], b["header"]) for e in found for b in e["branches"][1:]]
        pairs = [(usual["target"], tried["target"]) for usual, tried in pairs if usual and tried]
        self.assertGreater(len(pairs), 10)
        # The try is really carried out, not overruled by the usual plan.
        self.assertGreater(sum(a != b for a, b in pairs), .9 * len(pairs))
        for r in summary(found).values():
            self.assertLessEqual(r["own_goal"] + r["mate_goal"] + r["other_goal"], r["headed"])
            self.assertLessEqual(r["mate_goal"], r["mate_shot"])
            self.assertLessEqual(r["mate_shot"], r["received"])


if __name__ == "__main__":
    unittest.main()
