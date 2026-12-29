"""A147 / A155 additive counters from a complete CLI match, excluding shootouts.

Pool fast_releases and rapid_return_passes over pass_releases. A rapid return
is an attempt. Divide rapid_return_completions by rapid_return_passes for its
success rate. A transition can contain multiple shots and a goal can be a
header, so transition_goals / transition_shots is not a conversion rate.
Native turnovers can include shootout contacts, and break_shots can count
opponents' first-time attempts before the next acquisition. Omit both here.
"""
if __package__:
    from .compare_tempo import HZ
else:
    from compare_tempo import HZ


RESTARTS = {
    "kickoff", "halftime", "corner", "throw", "goal_kick", "penalty",
    "free_kick", "indirect", "offside", "drop",
}
PASSES = {"pass", "one_two", "through", "long", "cross", "cutback"}
INTERRUPTIONS = {
    "shot", "knock", "tackle", "block", "header", "parry", "punch", "catch",
    "handball", "throw_in",
}


def analyze(game) -> dict[str, int]:
    """Reconstruct control changes as in Match::acquire, not from tackle counts.

    A transition belongs to the team winning control for strictly less than
    ten seconds, until the next turnover or restart. Counter events form the
    subset starting in that team's own half. Count goal events, not points.
    """
    stats = dict(yellows=0, reds=0, second_yellow_reds=0, direct_reds=0, injuries=0,
                 transition_turnovers=0, transition_shots=0, transition_goals=0,
                 counter_turnovers=0, counter_shots=0, counter_goals=0,
                 pass_releases=0, fast_releases=0, return_passes=0,
                 rapid_return_passes=0, rapid_return_completions=0)
    booked = set()
    second = None
    half = 0
    control = won = None
    deep = False
    # Last directed pass, verified ball acquisition and previous passer.
    sent = possession = giver = None
    rapid = False
    for event in game["events"]:
        kind, tick = event["kind"], event["tick"]
        if kind == "shootout":
            break
        team, player = event["team"], event["player"]
        shirt = (team, player)
        if kind == "red":
            # show_cards logs a second caution immediately before dismissal.
            # A straight red for a previously booked player remains direct.
            stats["reds"] += 1
            stats["second_yellow_reds" if second == (tick, shirt) else "direct_reds"] += 1
            booked.discard(shirt)
        second = None
        if kind == "yellow":
            stats["yellows"] += 1
            if shirt in booked:
                second = (tick, shirt)
            booked.add(shirt)
        elif kind == "sub":
            booked.discard(shirt)
        elif kind == "injury":
            stats["injuries"] += 1

        if kind in ("shot", "goal") and control == team and won is not None and tick - won < 10 * HZ:
            stats["transition_" + kind + "s"] += 1
            stats["counter_" + kind + "s"] += deep

        if kind in RESTARTS or kind in ("goal", "extra_time"):
            if kind == "halftime":
                half = 1
            elif kind == "extra_time":
                half = 0
            control = team if kind in RESTARTS else None
            won = sent = possession = giver = None
        elif kind in ("receive", "intercept"):
            if control is not None and control != team:
                won = tick
                # Team zero attacks toward negative Z before halftime.
                deep = event["ball"][2] * (1 if team == half else -1) > 0
                stats["transition_turnovers"] += 1
                stats["counter_turnovers"] += deep
            control = team
            possession = event
            giver = None
            if (sent and kind == "receive" and sent["team"] == team
                    and sent["target"] == player and sent["player"] != player):
                giver = sent["player"]
                stats["rapid_return_completions"] += rapid
            sent = None
        elif kind in PASSES:
            rapid = False
            if possession and (possession["team"], possession["player"]) == shirt:
                age = tick - possession["tick"]
                stats["pass_releases"] += 1
                stats["fast_releases"] += age < HZ
                if giver is not None and event["target"] == giver:
                    stats["return_passes"] += 1
                    rapid = age < 2 * HZ
                    stats["rapid_return_passes"] += rapid
            sent = event
            possession = giver = None
        elif kind in INTERRUPTIONS:
            sent = possession = giver = None

    return stats
