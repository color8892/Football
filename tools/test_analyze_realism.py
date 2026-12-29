"""A92 regression cases. No generated replays or native extension required."""
import math
import unittest

if __package__:
    from .analyze_realism import overlap, segment_distance, summarize, trace_crosses
else:
    from analyze_realism import overlap, segment_distance, summarize, trace_crosses


def result(*contacts, events=(), services=(20,), size=11):
    return dict(
        contacts=[dict(tick=t, action=k, player=i) for t, k, i in contacts],
        events=[dict(tick=t, kind=k, team=i) for t, k, i in events],
        open_crosses=[dict(tick=t, kind="half", player=4, flight_time=1.) for t in services],
        fitness=[{}] * (2 * size), mechanics={}, passes=[0, 1], completed=[0, 1], saves=[0, 0],
    )


class Attribution(unittest.TestCase):
    def test_contact_is_not_added_to_event(self):
        match = result((20, "cross", 4), (140, "header", 3),
                       events=[(20, "cross", 0), (140, "header", 0)])
        match["contacts"][1]["execution"] = {"contest": .5}
        stats = summarize(match)
        self.assertEqual(stats["open_crosses"], 1)
        self.assertEqual(stats["headers"], 1)
        self.assertEqual(stats["cross_attack_contested"], 1)

    def test_first_opponent_header_wins(self):
        for size in (7, 11):
            match = result((21, "header", size+1), (22, "header", 4), size=size)
            match["contacts"][0]["execution"] = {"contest": .8}
            stats = summarize(match)
            self.assertEqual(stats["headers"], 2)
            self.assertEqual(stats["cross_attack_headers"], 0)
            self.assertEqual(stats["cross_defence_contested"], 1)

    def test_after_landing_is_unmet(self):
        self.assertEqual(summarize(result((141, "header", 2)))["cross_unmet"], 1)

    def test_no_double_credit_on_next_service(self):
        match = result((120, "header", 2), services=(20, 80))
        stats = summarize(match)
        self.assertEqual((stats["cross_unmet"], stats["cross_attack_headers"]), (1, 1))

    def test_restart_terminates_chain(self):
        for stop in ("offside", "corner", "drill", "goal", "kickoff", "halftime", "throw_in"):
            with self.subTest(stop=stop):
                match = result((50, "header", 2), events=[(40, stop, 1)])
                self.assertEqual(summarize(match)["cross_unmet"], 1)

    def test_keeper_first_touch_is_not_header_save(self):
        match = result((99, "punch", 11), (115, "header", 3))
        stats = summarize(match)
        self.assertEqual(stats["cross_keeper"], 1)
        self.assertEqual(stats["cross_header_gloves"], 0)
        self.assertEqual(stats["saves"], 0)

    def test_parry_and_first_recovery(self):
        match = result((70, "header", 1), (99, "parry", 11),
                       events=[(105, "second_ball", 0), (150, "second_ball", 1)])
        stats = summarize(match)
        self.assertEqual(stats["cross_header_gloves"], 1)
        self.assertEqual(stats["cross_attack_recoveries"], 1)
        self.assertEqual(stats["cross_defence_recoveries"], 0)
        self.assertEqual(stats["second_balls"], 2)

    def test_other_touch_ends_keeper_link(self):
        match = result((70, "header", 1), (85, "shot", 3), (99, "catch", 11))
        self.assertNotIn("after_header", next(trace_crosses(match)))

    def test_no_recovery_across_restart_or_timeout(self):
        for events in ([(60, "goal", 0), (85, "second_ball", 1)], [(411, "second_ball", 1)]):
            match = result((50, "header", 1), events=events)
            self.assertNotIn("recovery", next(trace_crosses(match)))

    def test_clip_goals_and_contests_are_local(self):
        match = result(events=[(0, "goal", 0), (42, "goal", 1)])
        match["events"][1]["points"] = 2
        match["mechanics"] = {"contested_headers": [5, 4], "full": {"limb_contacts": 345}}
        stats = summarize(match)
        self.assertEqual((stats["goals"], stats["headed_goals"]), (1, 1))
        self.assertEqual(stats["contested_headers"], 0)
        self.assertEqual(stats["limb_contact_steps"], 345)

    def test_omitted_empty_services(self):
        match = result()
        del match["open_crosses"]
        self.assertEqual(summarize(match)["open_crosses"], 0)

    def test_optional_realistic_counters(self):
        match = result()
        counters = dict(challenge_leaps=4, keeper_tips=3, keeper_spills=1, keeper_pushes=5)
        self.assertTrue(counters.keys().isdisjoint(summarize(match)))
        match["mechanics"]["full"] = counters
        self.assertTrue(counters.items() <= summarize(match).items())


def frame(tick, *offsets):
    return dict(tick=tick, skeletons=[dict(player=i+1, points=[(x, 1, 0)]*16)
                                      for i, x in enumerate(offsets)])


class Geometry(unittest.TestCase):
    def test_skew_interior(self):
        d = segment_distance((-2, 1, 0), (2, 1, 0), (0, 0, -2), (0, 0, 2))
        self.assertAlmostEqual(d, 1.)

    def test_parallel_disjoint(self):
        d = segment_distance((0, 0, 0), (2, 0, 0), (3, 0, 1), (4, 0, 1))
        self.assertAlmostEqual(d, math.sqrt(2))

    def test_sphere_and_segment(self):
        p, a, b = (0, 2, 0), (0, 1, 0), (0, 4, 0)
        self.assertEqual(segment_distance(p, p, a, b), 0)
        self.assertEqual(segment_distance(b, a, p, p), 0)

    def test_one_episode_per_player_pair(self):
        samples = [frame(0, 0, .21), frame(4, 0, .2), frame(8, 0, .25)]
        samples[1]["skeletons"].reverse()
        stats = overlap(samples)
        self.assertEqual(stats["overlap_episodes"], 1)
        self.assertEqual(stats["overlap_pair_frames"], 3)
        self.assertAlmostEqual(stats["max_span_ms"], 1000/15)
        self.assertAlmostEqual(stats["max_depth_mm"], 110)

    def test_three_distinct_pairs(self):
        stats = overlap([frame(0, 0, .05, .1)])
        self.assertEqual(stats["overlap_episodes"], 3)
        self.assertEqual(stats["max_span_ms"], 0)

    def test_no_self_overlap_or_tangent(self):
        self.assertEqual(overlap([frame(0, 0, .31)])["max_depth_mm"], 0.)

    def test_missing_or_gapped_samples_break_continuity(self):
        data = [frame(0, 0, .1), frame(4), frame(8, 0, .1), frame(16, 0, .1)]
        stats = overlap(data)
        self.assertEqual(stats["overlap_episodes"], 3)
        self.assertEqual(stats["max_span_ms"], 0)

    def test_invalid_samples(self):
        duplicate = frame(0, 0, .1)
        duplicate["skeletons"][1]["player"] = 1
        for data in [[frame(0)], [frame(0, math.nan)], [duplicate], [frame(1, 1), frame(1, 2)]]:
            with self.assertRaises(ValueError):
                overlap(data)


if __name__ == "__main__":
    unittest.main()
