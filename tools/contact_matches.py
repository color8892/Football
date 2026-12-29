"""Compare A107 calibrated and A123 contact modes on matched 11-a-side fixtures."""
import argparse
import json
from pathlib import Path
import subprocess

from accept_a99 import TACTICS, batch, require
from compare_tempo import compare, measure, scenarios


def match(seed, seconds, blue, red, contact):
    mode = "--contact-physics" if contact else "--calibrated"
    raw = subprocess.check_output([
        "target/release/football-cli", "--match", "11", mode,
        "--seconds", str(seconds), "--seed", str(seed), "--blue", blue, "--red", red,
    ], timeout=300)
    game = json.loads(raw)
    stats = measure(game, seconds)
    hits = game["contacts"]
    stats["chest_controls"] = sum(c["action"] == "chest" for c in hits)
    # Only active non-diving headers expose the neck joint feedback.
    stats["neck_recoils"] = sum("neck" in c.get("heading", {}) for c in hits)
    for group, names in [
        ("full", ("air_duels", "aerial_catches", "aerial_punches", "aerial_spills")),
        ("active", ("impact_landings", "single_foot_landings", "landing_steps")),
    ]:
        for name in names:
            stats[name] = game["mechanics"][group].get(name, 0)
    races = game.get("pursuits", [])
    stats["races"] = len({r["tick"] - r["reaction_ticks"] for r in races})
    if contact:
        origins = {(c["tick"], c["action"]) for c in hits}
        for r in races:
            key = (r["tick"] - r["reaction_ticks"], r["cause"])
            require(key in origins and r["reaction_ticks"] > 0, f"invalid rebound origin {key}")
            for team, runner in enumerate(r["runners"]):
                if runner:
                    require(runner["player"] // 11 == team, "incorrect rebound team")
    return dict(points=game["score"], stats=stats)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--full", action="store_true")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("jobs must be positive")
    name = "full" if args.full else "quick"
    path = Path("target/a123") / (name + ".json")
    path.parent.mkdir(exist_ok=True, parents=True)
    cases = scenarios(args.full)
    groups = {}
    for flag in (False, True):
        group = "contact" if flag else "calibrated"
        groups[group] = batch(match, [dict(c, contact=flag) for c in cases], args.jobs)
        print(group, len(cases), "fixtures", flush=True)
    failures = [r for g in groups.values() for r in g["results"] if "error" in r]
    report = dict(groups=groups, failures=failures)
    if not failures:
        a, b = (g["results"] for g in groups.values())
        report["overall"] = compare(a, b)
        report["tactics"] = {
            f"{blue}/{red}": compare(*[[r for r in rows if (r["blue"], r["red"]) == (blue, red)]
                                      for rows in (a, b)])
            for blue, red in TACTICS
        }
        for key in ("passes", "pass_pct", "match_goals", "headers", "open_crosses", "saves"):
            print(key, *(round(report["overall"][k][key], 3) for k in ("before", "after")))
    path.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
    if failures:
        raise SystemExit(f"{len(failures)} failures, first {failures[0]}")
    print("A123 paired games OK", path)


if __name__ == "__main__":
    main()
