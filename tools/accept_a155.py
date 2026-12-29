"""A155. Compare A139 with composure on the same fixtures and a fresh holdout."""
if __package__:
    from . import accept_a139 as paired
    from .composure_audit import analyze
else:
    import accept_a139 as paired
    from composure_audit import analyze

MODES = ("realism_pass", "composure")
EXTRA = ("yellows", "direct_reds", "second_yellow_reds", "injuries", "fouls", "transition_goals",
         "counter_goals", "rapid_return_passes", "fast_releases", "mean_hold_s")


def fixtures(full):
    return paired.fixtures(full, first_seed=5105)


def check_events(game, counts):
    # An A139 booking can be announced during the shootout. Account for it
    # in the native totals without putting it into regulation statistics.
    events = game["events"]
    stop = next((i for i, e in enumerate(events) if e["kind"] == "shootout"), len(events))
    for key, kind in (("yellows", "yellow"), ("reds", "red"), ("injuries", "injury")):
        late = sum(e["kind"] == kind for e in events[stop:])
        paired.require(counts[key] + late == sum(game["mechanics"][key]), f"inconsistent {key}")
        counts["shootout_" + key] = late
    paired.require(counts["reds"] == counts["direct_reds"] + counts["second_yellow_reds"],
                   "unattributed dismissal")
    # Engine turnovers may include shootouts and break_shots can include an
    # opposing team's first-time shot after a deflection. The event audit
    # deliberately restricts both to regulation and to the winning side.
    for suffix in ("turnovers", "goals", "shots"):
        paired.require(0 <= counts["counter_" + suffix] <= counts["transition_" + suffix],
                       f"invalid transition {suffix}")
    paired.require(counts["rapid_return_completions"] <= counts["rapid_return_passes"]
                   <= counts["return_passes"] <= counts["pass_releases"], "invalid returns")


def evaluate(game, seconds):
    row = paired.evaluate(game, seconds)
    if "stats" in row:
        counts = analyze(game)
        check_events(game, counts)
        row["stats"].update(counts)
    return row


def run(split, seed, blue, red, seconds, mode):
    return evaluate(paired.simulate_match(seed, blue, red, seconds, mode), seconds)


def report(groups, full, simulate=run):
    data = paired.paired_report(groups, full, simulate, fixtures(full), MODES)
    if data["failures"]:
        return data
    # Do not mask a candidate abandonment behind a completed replacement.
    for split in ("overall", "development", "holdout") if full else ():
        abandoned = sum("abandoned" in pair["composure"] for pair in data["forfeits"]
                        if split == "overall" or pair["composure"]["split"] == split)
        data[split]["targets"]["abandoned"] = dict(range=(0, 0), observed=abandoned,
                                                   met=abandoned == 0)
    return data


if __name__ == "__main__":
    paired.benchmark(__doc__, MODES, fixtures, run, report, "target/a155", EXTRA)
