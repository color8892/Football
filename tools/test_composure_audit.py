"""A147 and A155 checks using short CLI event sequences."""
import unittest

if __package__:
    from .composure_audit import HZ, analyze
else:
    from composure_audit import HZ, analyze


def event(tick, kind, player=8, target=None, z=0, **extra):
    return dict(tick=tick, kind=kind, team=player // 11, player=player,
                target=target, ball=[0, 0, z], **extra)


def audit(*events):
    return analyze({"events": events})


class Discipline(unittest.TestCase):
    def test_previous_caution_is_not_a_second_yellow(self):
        result = audit(event(5, "yellow"), event(6, "red"),
                       event(7, "yellow", 15), event(8, "yellow", 15), event(8, "red", 15),
                       event(9, "injury"), event(15, "returns"), event(16, "shootout"),
                       event(18, "red"), event(19, "injury"))
        self.assertEqual(result["yellows"], 3)
        self.assertEqual(result["direct_reds"], 1)
        self.assertEqual(result["second_yellow_reds"], 1)
        self.assertEqual(result["reds"], 2)
        self.assertEqual(result["injuries"], 1)

    def test_same_tick_requires_same_booked_player(self):
        result = audit(event(1, "yellow"), event(3, "sub"), event(4, "yellow"),
                       event(4, "red"), event(5, "yellow", 7), event(6, "yellow", 7),
                       event(6, "red", 6))
        self.assertEqual(result["second_yellow_reds"], 0)
        self.assertEqual(result["direct_reds"], 2)


class Transition(unittest.TestCase):
    def test_restart_and_change_of_team_not_every_interception(self):
        result = audit(event(0, "kickoff"), event(2, "intercept"),
                       event(6, "receive", 13, z=-5), event(6, "second_ball", 13),
                       event(7, "shot", 13), event(8, "parry"), event(9, "goal", 13, points=2),
                       event(11, "kickoff", 13), event(12, "shot", 13),
                       event(15, "intercept"), event(16, "free_kick"), event(17, "shot"))
        self.assertEqual(result["transition_turnovers"], 2)
        self.assertEqual(result["counter_turnovers"], 1)
        self.assertEqual(result["transition_shots"], 1)
        self.assertEqual(result["counter_shots"], 1)
        self.assertEqual(result["transition_goals"], 1)
        self.assertEqual(result["counter_goals"], 1)

    def test_half_switch_and_strict_ten_second_window(self):
        result = audit(event(0, "receive", 15), event(3, "intercept", z=-2),
                       event(6, "shot"), event(30, "halftime", 15),
                       event(60, "intercept", z=-2), event(60 + 10 * HZ - 1, "shot"),
                       event(60 + 10 * HZ, "goal", points=1), event(61 + 10 * HZ, "shootout"),
                       event(62 + 10 * HZ, "intercept", 15), event(63 + 10 * HZ, "shot", 15))
        self.assertEqual(result["transition_shots"], 2)
        self.assertEqual(result["counter_shots"], 1)
        self.assertEqual(result["transition_goals"], 0)

    def test_new_turnover_replaces_previous_team(self):
        result = audit(event(0, "receive"), event(1, "intercept", 15, z=-1),
                       event(3, "intercept", z=0), event(4, "shot", 15),
                       event(5, "shot"), event(6, "goal", 15, points=1))
        self.assertEqual(result["transition_turnovers"], 2)
        self.assertEqual(result["transition_shots"], 1)
        self.assertEqual(result["counter_shots"], 0)
        self.assertEqual(result["transition_goals"], 0)


class Release(unittest.TestCase):
    def test_exact_thresholds_and_controlled_return(self):
        for delay, fast, rapid in [(HZ-1, 1, 1), (HZ, 0, 1), (2*HZ-1, 0, 1), (2*HZ, 0, 0)]:
            result = audit(event(1, "pass", 0, 9), event(9, "receive", 9),
                           event(9 + delay, "one_two", 9, 0), event(27 + delay, "receive", 0))
            with self.subTest(delay=delay):
                self.assertEqual(result["pass_releases"], 1)
                self.assertEqual(result["fast_releases"], fast)
                self.assertEqual(result["return_passes"], 1)
                self.assertEqual(result["rapid_return_passes"], rapid)
                self.assertEqual(result["rapid_return_completions"], rapid)

    def test_attempt_disrupted_by_interception(self):
        result = audit(event(1, "pass", 7, 9), event(2, "receive", 9), event(3, "pass", 9, 7),
                       event(4, "intercept", 15), event(5, "receive", 7))
        self.assertEqual(result["rapid_return_passes"], 1)
        self.assertEqual(result["rapid_return_completions"], 0)

    def test_no_chain_after_block_or_restart_or_wrong_receiver(self):
        for interruption in (event(3, "block"), event(3, "throw"), event(3, "receive", 6)):
            result = audit(event(1, "pass", 8, 7), interruption, event(5, "receive", 7),
                           event(8, "pass", 7, 8))
            with self.subTest(interruption=interruption):
                self.assertEqual(result["pass_releases"], 1)
                self.assertEqual(result["return_passes"], 0)


if __name__ == "__main__":
    unittest.main()
