"""A107. Compare paired 11v11 games without enforcing match frequencies.

Run from the project root. --full runs the A99 seed/tactic matrix. For an
independent first pass use --baseline-only, then --baseline <output.json>.
A99 reports are accepted too. Columns they did not record are not compared.
"""
import argparse
from collections import Counter
import json
import math
from pathlib import Path
import subprocess
from time import monotonic

if __package__:
    from .accept_a99 import TACTICS, batch, check_numbers, require, validate
else:
    from accept_a99 import TACTICS, batch, check_numbers, require, validate

HZ = 120
KEY = ("seed", "seconds", "blue", "red")
# A99 omits these counters on individual matches where they were zero.
OPTIONAL = {"challenge_leaps", "keeper_tips", "keeper_pushes", "keeper_spills"}


def scenarios(full):
    return [dict(seed=i, seconds=5400 if full else 60, blue=blue, red=red)
            for i in range(10 if full else 1) for blue, red in TACTICS]


def measure(game, seconds):
    check_numbers(game)
    stats = validate(game, seconds)
    m = game["mechanics"]
    holds = game["holds"]
    # A hold is one uninterrupted spell by one player, not team possession.
    # shots counts shots kicked with the foot. The heading model estimates
    # headed threats separately. Neither is a denominator for all saves.
    stats.update(
        turnovers=game["turnovers"], controlled_ticks=sum(game["possession"]),
        regulation_ticks=HZ * (seconds + sum(game["added"])),
        hold_ticks=sum(holds), holds=len(holds), subsecond_holds=sum(h < HZ for h in holds),
        shots=sum(game["shots"]), headed_shots=sum(m["headed_shots"]),
        pressed=sum(m["pressed"]), pressed_completed=sum(m["pressed_completed"]),
        balance_losses=sum(m["balance_losses"]), falls=m["active"]["falls"],
    )
    return stats


def play(seed, seconds, blue, red, calibrated):
    cmd = ["target/release/football-cli", "--match", "11",
           "--calibrated" if calibrated else "--realistic-physics",
           "--seed", str(seed), "--seconds", str(seconds), "--blue", blue, "--red", red]
    start = monotonic()
    raw = subprocess.check_output(cmd, timeout=300)
    elapsed = round(monotonic() - start, 3)
    game = json.loads(raw)
    return dict(wall_s=elapsed, points=game["score"], stats=measure(game, seconds))


def cached(report, cases):
    """Match by configuration, never row order. Reject incomplete or mixed runs."""
    require(not report["failures"], "failed baseline")
    runs = report["groups"]["matches"]
    require(runs["cases"] == len(runs["results"]) == len(cases), "wrong baseline size")
    expected = {tuple(c[k] for k in KEY) for c in cases}
    totals = Counter()
    for row in runs["results"]:
        key = tuple(row[k] for k in KEY)
        require(key in expected, f"duplicate or unexpected baseline fixture {key}")
        expected.remove(key)
        require(not row.get("calibrated") and row.get("mode", "realistic") == "realistic",
                "expected A99 baseline")
        stats = row["stats"]
        require({"passes", "completed", "goals", "headed_goals", "headers", "saves"} <= stats.keys(),
                "incomplete A99 counters")
        require(all(math.isfinite(v) and v >= 0 for v in stats.values()), "invalid baseline stats")
        totals.update(stats)
    require(dict(totals) == runs["totals"], "baseline totals inconsistent")
    # Older A99 quick logs combined shootout conversions with regular goals.
    # Match points exclude shootouts and count a headed goal twice.
    for row in runs["results"]:
        stats = row["stats"]
        goals = sum(row["points"]) - stats["headed_goals"]
        require(0 <= goals <= stats["goals"] and goals == stats.get("match_goals", goals),
                "inconsistent match points")
        stats["match_goals"] = goals
        stats["shootout_goals"] = stats["goals"] - goals
    for k in ("match_goals", "shootout_goals"):
        runs["totals"][k] = sum(row["stats"][k] for row in runs["results"])
    return runs


def metrics(rows):
    """Per-game means and pooled rates. No denominator means no estimate."""
    totals = Counter()
    keys = set.intersection(*(set(row["stats"]) for row in rows)) | OPTIONAL
    for row in rows:
        totals.update(row["stats"])
    out = {k: totals[k] / len(rows) for k in sorted(keys) if not k.endswith("_ticks")}
    for name, num, den, scale in (
        ("pass_pct", "completed", "passes", 100),
        ("under_pressure_pct", "pressed_completed", "pressed", 100),
        ("controlled_pct", "controlled_ticks", "regulation_ticks", 100),
        ("mean_hold_s", "hold_ticks", "holds", 1 / HZ),
        ("subsecond_pct", "subsecond_holds", "holds", 100),
        ("passes_per_min", "passes", "regulation_ticks", HZ * 60),
        ("turnovers_per_min", "turnovers", "regulation_ticks", HZ * 60),
        ("contested_header_pct", "contested_headers", "headers", 100),
    ):
        if {num, den} <= keys and totals[den]:
            out[name] = scale * totals[num] / totals[den]
    return out


def compare(base, candidate):
    """Changes to rates expressed in percentage points, no imputation."""
    before, after = metrics(base), metrics(candidate)
    return dict(before=before, after=after,
                delta={k: v - before[k] for k, v in after.items() if k in before},
                unavailable_before=sorted(after.keys() - before.keys()))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--full", action="store_true")
    p.add_argument("--jobs", type=int, default=4)
    p.add_argument("--out", type=Path)
    sources = p.add_mutually_exclusive_group()
    sources.add_argument("--baseline", type=Path, help="A99 or --baseline-only report")
    sources.add_argument("--baseline-only", action="store_true")
    args = p.parse_args()
    mode = "full" if args.full else "quick"
    suffix = "-base" if args.baseline_only else ""
    path = args.out or Path("target/a107") / f"{mode}{suffix}.json"
    if args.jobs < 1 or (args.baseline and args.baseline.resolve() == path.resolve()):
        p.error("use positive --jobs and different baseline/output paths")
    path.parent.mkdir(parents=True, exist_ok=True)
    cases = scenarios(args.full)
    groups = {}
    if args.baseline:
        groups["matches"] = cached(json.loads(args.baseline.read_bytes()), cases)
    else:
        groups["matches"] = batch(play, [dict(c, calibrated=False) for c in cases], args.jobs)
    if not args.baseline_only:
        groups["calibrated"] = batch(play, [dict(c, calibrated=True) for c in cases], args.jobs)
    failures = [dict(group=k, **r) for k, g in groups.items() for r in g["results"] if "error" in r]
    report = dict(mode=mode, jobs=args.jobs, groups=groups, failures=failures)
    if args.baseline:
        report["baseline"] = str(args.baseline)
    if not failures and not args.baseline_only:
        old, new = (groups[k]["results"] for k in ("matches", "calibrated"))
        report["overall"] = compare(old, new)
        report["by_tactic"] = {
            f"{b}/{r}": compare(*[[x for x in rows if (x["blue"], x["red"]) == (b, r)]
                                  for rows in (old, new)])
            for b, r in TACTICS
        }
        summary = report["overall"]
        for k in ("passes", "pass_pct", "mean_hold_s", "controlled_pct", "turnovers", "shots",
                  "match_goals", "open_crosses", "headers", "contested_headers", "saves"):
            if k in summary["delta"]:
                print(f"{k:20} {summary['before'][k]:8.3f} -> {summary['after'][k]:8.3f}")
        if summary["unavailable_before"]:
            print("No baseline estimate:", ", ".join(summary["unavailable_before"]))
    path.write_text(json.dumps(report, allow_nan=False, indent=2) + "\n")
    if failures:
        raise SystemExit(f"{len(failures)} failures in {path}, first failure {failures[0]}")
    print("A107 OK", path)


if __name__ == "__main__":
    main()
