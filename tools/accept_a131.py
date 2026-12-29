"""A131. Paired 11v11 AI matches, using the same matrix as A123.

python3 tools/accept_a131.py --full --jobs 12 --baseline target/a123/full.json

Quick runs check execution and consistency only. The full gate compares
non-shootout goals per match and the fraction of open crosses first headed by
an attacker. Each delivery counts once, including those nobody reaches.
"""
import argparse
from collections import Counter
import json
import math
from pathlib import Path
import subprocess

if __package__:
    from .accept_a99 import TACTICS, batch, require
    from .compare_tempo import HZ, KEY, compare, measure, scenarios
else:
    from accept_a99 import TACTICS, batch, require
    from compare_tempo import HZ, KEY, compare, measure, scenarios


CROSS_OUTCOMES = ("cross_attack_headers", "cross_defence_headers", "cross_keeper",
                  "cross_other", "cross_unmet")
REQUIRED = {
    "passes", "completed", "pressed", "pressed_completed", "match_goals", "goals",
    "shootout_goals", "headed_goals", "shots", "headed_shots", "headers", "saves",
    "open_crosses", "contested_headers", "turnovers", "controlled_ticks", "regulation_ticks",
    "holds", "hold_ticks", "subsecond_holds", "second_balls", "neck_recoils", "races",
    "chest_controls", "air_duels", "aerial_catches", "aerial_punches", "aerial_spills",
    "impact_landings", "single_foot_landings", "landing_steps", *CROSS_OUTCOMES,
}


def check_counts(stats, points, seconds):
    require(REQUIRED <= stats.keys(), f"missing counters {sorted(REQUIRED - stats.keys())}")
    require(all(type(v) is int and v >= 0 for v in stats.values()), "invalid counter")
    require(len(points) == 2 and all(type(v) is int and v >= 0 for v in points), "invalid score")
    require(stats["match_goals"] + stats["headed_goals"] == sum(points)
            and stats["headed_goals"] <= stats["match_goals"]
            and stats["match_goals"] + stats["shootout_goals"] == stats["goals"],
            "goals inconsistent with score or shootout")
    require(stats["regulation_ticks"] >= seconds * HZ, "short match")
    for num, den in (("completed", "passes"), ("subsecond_holds", "holds"),
                     ("controlled_ticks", "regulation_ticks"), ("pressed_completed", "pressed"),
                     ("contested_headers", "headers")):
        require(stats[num] <= stats[den], f"invalid {num}")
    require(sum(stats[k] for k in CROSS_OUTCOMES) == stats["open_crosses"],
            "inconsistent open cross outcomes")


def cached(report, cases):
    """A123 had no top-level mode field. Validate the entire contact matrix."""
    require(report.get("failures") == [], "failed or incomplete baseline")
    mode = "full" if cases[0]["seconds"] == 5400 else "quick"
    require(report.get("mode", mode) == mode, "wrong baseline mode")
    group = report.get("groups", {}).get("contact")
    require(isinstance(group, dict) and isinstance(group.get("results"), list)
            and {"totals", "cases"} <= group.keys(), "missing baseline contact results")
    require(group["cases"] == len(group["results"]) == len(cases), "wrong baseline size")
    expected = {tuple(c[k] for k in KEY) for c in cases}
    totals = Counter()
    for row in group["results"]:
        key = tuple(row.get(k) for k in KEY)
        require(type(key[0]) is int and type(key[1]) is int and key in expected,
                f"unexpected or duplicate baseline fixture {key}")
        expected.remove(key)
        require(row.get("contact") is True and row.get("match_tuning", False) is False
                and row.get("mode", "contact") == "contact" and "error" not in row,
                f"expected successful contact mode for {key}")
        check_counts(row["stats"], row["points"], row["seconds"])
        totals.update(row["stats"])
    require(dict(totals) == group["totals"], "baseline totals inconsistent")
    return group


def goal_context(game):
    """Supplementary, overlapping counts. Proximity is not causal attribution."""
    counters = dict(penalty_goals=sum(game["mechanics"]["penalties_scored"]),
                    goals_within_3s_of_parry_or_punch=0)
    last = {}
    for event in game["events"]:
        kind = event["kind"]
        if kind == "shootout":
            break
        if kind in ("parry", "punch"):
            last[event["team"]] = event["tick"]
        if kind == "goal":
            t = last.get(1 - event["team"])
            if t is not None and event["tick"] - t <= 3 * HZ:
                counters["goals_within_3s_of_parry_or_punch"] += 1
        if kind in ("goal", "kickoff", "halftime", "corner", "goal_kick", "throw_in",
                    "drop", "free_kick", "indirect", "offside", "penalty", "catch"):
            last.clear()
    return counters


def rapid_blocks(hits):
    """A-B-A ricochets within 50 ms, measured independently of the solver."""
    total = spikes = 0
    for i in range(2, len(hits)):
        hit = hits[i]
        if hit["action"] != "block" or not hit["part"].endswith("boot"):
            continue
        first = hits[i-2]
        if (first["player"] == hit["player"] and first["action"] == "block"
                and hit["tick"] - first["tick"] <= 6):
            total += 1
            spikes += math.hypot(*hit["after"]) - math.hypot(*hit["before"]) > 5.
    return dict(rapid_boot_blocks=total, rapid_boot_gains_over_5_mps=spikes)


def match(seed, seconds, blue, red, match_tuning):
    flag = "--match-tuning" if match_tuning else "--contact-physics"
    raw = subprocess.check_output([
        "target/release/football-cli", "--match", "11", flag,
        "--seconds", str(seconds), "--seed", str(seed), "--blue", blue, "--red", red,
    ], timeout=300)
    return match_result(json.loads(raw), seconds)


def match_result(game, seconds):
    """Shared full-match validation for current and subsequent tuning passes."""
    stats = measure(game, seconds)
    hits = game["contacts"]
    stats["chest_controls"] = sum(c["action"] == "chest" for c in hits)
    stats["neck_recoils"] = sum("neck" in c.get("heading", {}) for c in hits)
    for group, names in [
        ("full", ("air_duels", "aerial_catches", "aerial_punches", "aerial_spills")),
        ("active", ("impact_landings", "single_foot_landings", "landing_steps")),
    ]:
        for name in names:
            stats[name] = game["mechanics"][group].get(name, 0)
    origins = {(c["tick"], c["action"]) for c in hits}
    races = set()
    for r in game.get("pursuits", []):
        tick = r["tick"] - r["reaction_ticks"]
        require((tick, r["cause"]) in origins and r["reaction_ticks"] > 0,
                f"invalid rebound origin at {tick}")
        for team, runner in enumerate(r["runners"]):
            if runner:
                require(runner["player"] // 11 == team, "incorrect rebound team")
        races.add(tick)
    stats["races"] = len(races)
    check_counts(stats, game["score"], seconds)
    stats.update(goal_context(game))
    stats.update(rapid_blocks(hits))
    stats["match_penalties"] = 0
    for event in game["events"]:
        if event["kind"] == "shootout":
            break
        stats["match_penalties"] += event["kind"] == "penalty"
    return dict(contact=True, points=game["score"], stats=stats)


def summary(before, after):
    result = compare(before, after)
    for name, rows in (("before", before), ("after", after)):
        total = sum(row["stats"]["open_crosses"] for row in rows)
        won = sum(row["stats"]["cross_attack_headers"] for row in rows)
        if total:
            result[name]["cross_attack_header_pct"] = 100 * won / total
    key = "cross_attack_header_pct"
    if key in result["before"] and key in result["after"]:
        result["delta"][key] = result["after"][key] - result["before"][key]
    elif key in result["after"]:
        result["unavailable_before"].append(key)
    return result


def regressions(overall):
    issues = []
    if overall["delta"]["match_goals"] > 0:
        issues.append("more match goals per game")
    share = overall["delta"].get("cross_attack_header_pct")
    if share is None:
        issues.append("cannot compare attacking headers without open crosses in both modes")
    elif share < 0:
        issues.append("lower attacking first-header share of open crosses")
    return issues


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--full", action="store_true")
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--baseline", type=Path, help="reuse A123 contact fixtures")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    mode = "full" if args.full else "quick"
    path = args.out or Path("target/a131") / (mode + ".json")
    if args.jobs < 1 or (args.baseline and args.baseline.resolve() == path.resolve()):
        parser.error("use positive --jobs and different baseline/output paths")
    cases = scenarios(args.full)
    groups = {}
    report = dict(mode=mode, jobs=args.jobs, groups=groups, failures=[])
    for group in ("contact", "match_tuning"):
        if group == "contact" and args.baseline:
            groups[group] = cached(json.loads(args.baseline.read_bytes()), cases)
            report["baseline"] = str(args.baseline)
        else:
            fixtures = [dict(c, match_tuning=group == "match_tuning") for c in cases]
            groups[group] = batch(match, fixtures, args.jobs)
        rows = groups[group]["results"]
        report["failures"].extend(dict(group=group, **row) for row in rows if "error" in row)
        print(group, len(rows), "fixtures", flush=True)
    if not report["failures"]:
        old, new = (groups[k]["results"] for k in ("contact", "match_tuning"))
        overall = report["overall"] = summary(old, new)
        report["tactics"] = {
            f"{blue}/{red}": summary(*[[r for r in rows if (r["blue"], r["red"]) == (blue, red)]
                                         for rows in (old, new)])
            for blue, red in TACTICS
        }
        for key in ("match_goals", "headed_goals", "shots", "headed_shots", "open_crosses",
                    "cross_attack_headers", "cross_attack_header_pct", "passes", "pass_pct",
                    "turnovers_per_min", "mean_hold_s", "controlled_pct", "saves"):
            if key in overall["delta"]:
                print(f"{key:26} {overall['before'][key]:8.3f} -> {overall['after'][key]:8.3f}")
        report["regressions"] = regressions(overall) if args.full else None
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
    if report["failures"]:
        raise SystemExit(f"match failed, see {path}: {report['failures'][0]}")
    if report["regressions"]:
        raise SystemExit(f"regression in {path}: {report['regressions']}")
    print("A131 paired games OK", path)


if __name__ == "__main__":
    main()
