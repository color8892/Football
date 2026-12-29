"""A139 additive counters for one complete CLI match, before the shootout.

Only goal_source_* partition goals. Other counters describe overlapping context,
not proof of an error by the keeper. Divide summed foot_shot_goals by summed
foot_shots (or non_penalty_shot_goals by non_penalty_shots). Omit the rate
when the denominator is zero. A headed threat estimate is not a shot event.
"""
from bisect import bisect_left, bisect_right

if __package__:
    from .accept_a131 import HZ, goal_context, rapid_blocks, require
else:
    from accept_a131 import HZ, goal_context, rapid_blocks, require


SOURCES = ("header", "penalty", "free_kick", "open_shot", "cross", "other")
RESTARTS = {
    "kickoff", "halftime", "extra_time", "corner", "goal_kick", "throw", "throw_in",
    "drop", "free_kick", "indirect", "offside", "penalty", "catch", "goal",
}
PLAYS = {
    "shot", "cross", "header", "pass", "one_two", "cutback", "through", "long",
    "knock", "receive", "intercept", "tackle", "second_ball",
}
DEFLECTIONS = ("parry", "punch", "block")


def analyze(game) -> dict[str, int]:
    """Use shot events (including contactless restarts) and actual ball contacts.

    A two-point goal is one header. Otherwise trace back to the last shot or
    cross by the scoring side through deflections only. An intervening trap or
    dribble invalidates the link even if no possession event was emitted.

    A direct cross may originate at a restart. An open shot is any shot other
    than a direct penalty or free kick, including follow-ups. The 3 s risk
    counters cover the last deflection (opposing glove or either side's block)
    and the latest second-ball recovery by the scoring team without an
    intervening restart or opponent play. A131's wider keeper window includes
    subsequent attacking touches too.
    """
    events = game["events"]
    hits = game["contacts"]
    stop = next((e["tick"] for e in events if e["kind"] == "shootout"), None)
    if stop is not None:
        hits = hits[:bisect_left(hits, stop, key=lambda hit: hit["tick"])]
    # The shootout restores penalty counters but leaves contacts in the log.
    stats = goal_context(game)
    stats.update(rapid_blocks(hits))
    stats.update(dict.fromkeys(("goal_source_" + kind for kind in SOURCES), 0))
    stats.update(dict.fromkeys(("goals_last_touch_" + kind for kind in DEFLECTIONS), 0))
    stats.update(match_penalties=0, non_penalty_shots=0,
                 goals_within_3s_of_second_ball=0)

    # A goal's player may be the keeper who deflected it. Use the scoring team.
    points = [0, 0]
    shots = [0, 0]
    restart = kick = recovery = last_touch = None
    for event in events:
        kind, tick = event["kind"], event["tick"]
        if kind == "shootout":
            break
        team = event["team"]
        if kind == "goal":
            require(event["points"] in (1, 2), "unexpected goal value")
            points[team] += event["points"]
            end = bisect_right(hits, tick, key=lambda hit: hit["tick"])
            final_tick = hits[end - 1]["tick"] if end else -1
            source = "other"
            if event["points"] == 2:
                source = "header"
            elif kick and kick["team"] == team:
                start = bisect_right(hits, kick["tick"], hi=end, key=lambda hit: hit["tick"])
                if all(h["action"] in DEFLECTIONS for h in hits[start:end]):
                    source = kick["source"]
            stats["goal_source_" + source] += 1

            # No unlogged control touch between a deflection and the goal.
            if (last_touch and final_tick <= last_touch["tick"]
                    and tick - last_touch["tick"] <= 3 * HZ
                    and (last_touch["kind"] == "block" or last_touch["team"] != team)):
                stats["goals_last_touch_" + last_touch["kind"]] += 1
            if recovery and recovery["team"] == team and tick - recovery["tick"] <= 3 * HZ:
                stats["goals_within_3s_of_second_ball"] += 1

        if kind in RESTARTS:
            restart = event
            kick = recovery = last_touch = None
            stats["match_penalties"] += kind == "penalty"
        elif kind in DEFLECTIONS:
            last_touch = event
        elif kind in PLAYS:
            if kind == "second_ball":
                recovery = event
            elif recovery and recovery["team"] != team:
                recovery = None
            kick = last_touch = None
            if kind == "shot":
                origin = restart["kind"] if restart and restart["team"] == team else None
                source = origin if origin in ("penalty", "free_kick") else "open_shot"
                shots[team] += 1
                stats["non_penalty_shots"] += source != "penalty"
                kick = dict(tick=tick, team=team, source=source)
            elif kind == "cross":
                kick = dict(tick=tick, team=team, source="cross")
            restart = None

    require(points == game["score"], "regular goal points inconsistent with score")
    require(shots == game["shots"], "inconsistent shot events")
    stats["foot_shots"] = sum(shots)
    stats["non_penalty_shot_goals"] = stats["goal_source_open_shot"] + stats["goal_source_free_kick"]
    stats["foot_shot_goals"] = stats["non_penalty_shot_goals"] + stats["goal_source_penalty"]
    return stats
