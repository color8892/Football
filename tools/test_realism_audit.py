"""Headless A139 goal accounting. No native binary or fixtures required."""
import unittest

if __package__:
    from .realism_audit import HZ, SOURCES, analyze
else:
    from realism_audit import HZ, SOURCES, analyze


def event(tick, kind, team=0, **extra):
    return dict(tick=tick, kind=kind, team=team, **extra)


def touch(tick, action, player=11):
    return dict(tick=tick, action=action, player=player, part="right_boot",
                before=[0, 0, 2], after=[0, 0, -8])


def game(events, score, shots, hits=(), penalties=0):
    return dict(events=events, contacts=hits, score=score, shots=shots,
                mechanics=dict(penalties_scored=[penalties, 0]))


class GoalAudit(unittest.TestCase):
    def test_single_header_despite_deflections_and_shootout(self):
        events = [
            event(10, "cross"), event(50, "header"), event(70, "punch", 1),
            event(73, "parry", 1), event(90, "goal", points=2, player=11),
            event(91, "shootout"), event(92, "penalty"), event(93, "shot"),
            event(98, "goal", points=1),
        ]
        hits = [touch(50, "header", 8), touch(70, "punch"), touch(73, "parry"),
                touch(91, "block"), touch(92, "block", 9), touch(93, "block")]
        stats = analyze(game(events, [2, 0], [0, 0], hits))
        self.assertTrue(all(type(v) is int and v >= 0 for v in stats.values()))
        self.assertEqual(sum(stats["goal_source_" + key] for key in SOURCES), 1)
        self.assertEqual(stats["goal_source_header"], 1)
        self.assertEqual(stats["goals_within_3s_of_parry_or_punch"], 1)
        self.assertEqual(stats["goals_last_touch_parry"], 1)
        for key in ("goals_last_touch_punch", "rapid_boot_blocks", "match_penalties",
                    "foot_shots", "foot_shot_goals"):
            self.assertEqual(stats[key], 0, key)

    def test_shot_conversion_excludes_cross_and_penalty_rebound(self):
        events = [
            event(2, "penalty"), event(10, "shot"), event(20, "parry", 1),
            event(25, "second_ball"), event(28, "shot"), event(31, "goal", points=1),
            event(45, "penalty"), event(50, "shot"), event(55, "goal", points=1),
            event(60, "free_kick"), event(65, "sub"), event(72, "shot"),
            event(82, "punch", 1), event(91, "goal", points=1, player=11),
            event(100, "free_kick"), event(110, "cross"), event(145, "goal", points=1),
        ]
        hits = [touch(20, "parry"), touch(28, "shot", 7), touch(82, "punch")]
        stats = analyze(game(events, [4, 0], [4, 0], hits, penalties=1))
        for kind in ("open_shot", "penalty", "free_kick", "cross"):
            self.assertEqual(stats["goal_source_" + kind], 1, kind)
        self.assertEqual((stats["foot_shot_goals"], stats["foot_shots"]), (3, 4))
        self.assertEqual((stats["non_penalty_shot_goals"], stats["non_penalty_shots"]), (2, 2))
        self.assertEqual((stats["match_penalties"], stats["penalty_goals"]), (2, 1))
        self.assertEqual(stats["goals_last_touch_punch"], 1)
        self.assertEqual(stats["goals_last_touch_parry"], 0)
        self.assertEqual(stats["goals_within_3s_of_second_ball"], 1)

    def test_non_event_contact_ends_shot_and_keeper_link(self):
        events = [event(3, "shot"), event(7, "parry", 1), event(21, "goal", points=1)]
        for action in ("trap", "dribble", "chest", "thigh"):
            with self.subTest(action=action):
                hits = [touch(7, "parry"), touch(10, action, 13)]
                stats = analyze(game(events, [1, 0], [1, 0], hits))
                self.assertEqual(stats["goal_source_other"], 1)
                self.assertEqual(stats["foot_shot_goals"], 0)
                self.assertEqual(stats["goals_last_touch_parry"], 0)
                self.assertEqual(stats["goals_within_3s_of_parry_or_punch"], 1)

    def test_last_recovery_team_window_and_interruption(self):
        for middle, delay, expected in [
            (event(2, "pass"), 3 * HZ, 1),
            (event(2, "pass"), 3 * HZ + 1, 0),
            (event(2, "second_ball", 1), 10, 0),
            (event(2, "intercept", 1), 10, 0),
            (event(2, "catch", 1), 10, 0),
            (event(2, "corner"), 10, 0),
        ]:
            with self.subTest(middle=middle, delay=delay):
                events = [event(1, "second_ball"), middle, event(3, "shot"),
                          event(delay + 1, "goal", points=1)]
                stats = analyze(game(events, [1, 0], [1, 0]))
                self.assertEqual(stats["goals_within_3s_of_second_ball"], expected)

    def test_ricochet_does_not_convert_opposing_shot(self):
        hits = [touch(4, "block", 3), touch(6, "block", 15), touch(10, "block", 3)]
        events = [event(1, "shot", 1), event(4, "block"), event(6, "block", 1),
                  event(10, "block"), event(13, "goal", points=1)]
        stats = analyze(game(events, [1, 0], [0, 1], hits))
        self.assertEqual(stats["goal_source_other"], 1)
        self.assertEqual(stats["goals_last_touch_block"], 1)
        self.assertEqual(stats["rapid_boot_blocks"], 1)
        self.assertEqual(stats["rapid_boot_gains_over_5_mps"], 1)

    def test_keeper_last_touch_is_opposing_and_recent(self):
        for team, delay, expected in [(0, 5, 0), (1, 3 * HZ, 1), (1, 3 * HZ + 1, 0)]:
            with self.subTest(team=team, delay=delay):
                events = [event(1, "punch", team), event(1 + delay, "goal", points=1)]
                stats = analyze(game(events, [1, 0], [0, 0], [touch(1, "punch", team * 11)]))
                self.assertEqual(stats["goals_last_touch_punch"], expected)

    def test_inconsistent_score_or_shot_counts(self):
        with self.assertRaisesRegex(ValueError, "score"):
            analyze(game([event(2, "goal", points=2)], [0, 2], [0, 0]))
        with self.assertRaisesRegex(ValueError, "shot"):
            analyze(game([event(2, "shot")], [0, 0], [0, 1]))


if __name__ == "__main__":
    unittest.main()
