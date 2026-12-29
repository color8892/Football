"""Paired headless benchmark. Separate development fixtures from held-out seeds."""
import argparse
from collections import Counter
import json
from pathlib import Path
import subprocess

if __package__:
    from .accept_a99 import TACTICS, batch, require
    from .accept_a131 import match_result, summary
    from .realism_audit import SOURCES, analyze
else:
    from accept_a99 import TACTICS, batch, require
    from accept_a131 import match_result, summary
    from realism_audit import SOURCES, analyze

STYLES = TACTICS + (("counter", "press"), ("balanced", "press"), ("wide", "counter"),
                    ("press", "wide"), ("counter", "balanced"), ("balanced", "wide"),
                    ("press", "press"))
TARGETS = {"match_goals": (2.5, 3.5), "pass_pct": (78, 85), "passes": (850, 1200),
           "match_penalties": (0.15, 0.40), "cross_attack_header_pct": (25, 35)}


def fixtures(full, first_seed=3101):
    dev = [("development", seed, b, r) for seed in range(10) for b, r in TACTICS]
    holdout = [("holdout", seed, b, r) for seed in range(first_seed, first_seed + 7) for b, r in STYLES]
    return [dict(split=split, seed=s, blue=b, red=r, seconds=5400 if full else 90)
            for split, s, b, r in (dev + holdout if full else dev[:3])]


def evaluate(game, seconds):
    if game["abandoned"] is not None:
        team = game["abandoned"]
        event = next((e for e in game["events"] if e["kind"] == "abandoned"), None)
        require(team in (0, 1) and event and event["team"] == team and game["winner"] == 1 - team
                and game["events"][-1]["kind"] == "fulltime", "invalid forfeit")
        return dict(abandoned=team, tick=event["tick"], points=game["score"],
                    reds=game["mechanics"]["reds"], injuries=game["mechanics"]["injuries"])
    row = match_result(game, seconds)
    stats = row["stats"]
    stats.update(analyze(game))
    require(sum(stats["goal_source_" + k] for k in SOURCES) == stats["match_goals"],
            "goal attribution does not match regular play")
    stats["fouls"] = sum(game["mechanics"]["fouls"])
    return row


def simulate_match(seed, blue, red, seconds, mode):
    raw = subprocess.check_output(["target/release/football-cli", "--match", "11",
                                   "--" + mode.replace("_", "-"), "--seconds", str(seconds),
                                   "--seed", str(seed), "--blue", blue, "--red", red], timeout=330)
    return json.loads(raw)


def run(split, seed, blue, red, seconds, mode):
    return evaluate(simulate_match(seed, blue, red, seconds, mode), seconds)


def compare(left, right):
    report = summary(left, right)
    for name, rows in (("before", left), ("after", right)):
        for key, num, den in [("conversion_pct", "foot_shot_goals", "foot_shots"),
                              ("non_penalty_conversion_pct", "non_penalty_shot_goals", "non_penalty_shots")]:
            attempts = sum(r["stats"][den] for r in rows)
            if attempts:
                report[name][key] = 100 * sum(r["stats"][num] for r in rows) / attempts
                if name == "after" and key in report["before"]:
                    report["delta"][key] = report[name][key] - report["before"][key]
    return report


def assess(metrics):
    return {k: dict(range=bounds, observed=metrics.get(k),
                    met=k in metrics and bounds[0] <= metrics[k] <= bounds[1])
            for k, bounds in TARGETS.items()}


def report(groups, full, simulate=run):
    return paired_report(groups, full, simulate, fixtures(full), ("match_tuning", "realism_pass"))


def paired_report(groups, full, simulate, cases, modes):
    pairs = []
    for mode in modes:
        rows = groups[mode]["results"]
        require(len(rows) == len(cases), f"missing fixtures for {mode}")
        for case, row in zip(cases, rows, strict=True):
            require(row.get("mode") == mode and all(row.get(k) == v for k, v in case.items()),
                    f"wrong pairing for {mode} {case}")
        pairs.append(rows)
    result = dict(full=full, groups=groups, failures=[r for g in pairs for r in g if "error" in r])
    if result["failures"]:
        return result
    # Keep both original results when either side forfeits. Compare only
    # complete pairs, replacing both games with the next fixed seed block.
    # A malformed game is a failure and can never be replaced.
    result["forfeits"] = []
    complete = [[], []]
    for case, original in zip(cases, zip(*pairs, strict=True), strict=True):
        rows = original
        for attempt in range(5):
            if any("error" in r for r in rows):
                result["failures"].extend(r for r in rows if "error" in r)
                return result
            if all("abandoned" not in r for r in rows):
                for dst, row in zip(complete, rows, strict=True):
                    dst.append(row)
                break
            result["forfeits"].append(dict(zip(modes, rows, strict=True)))
            if not full or attempt == 4:
                result["failures"].append(dict(**case, error="no complete pair"))
                return result
            replacement = dict(case, seed=case["seed"] + 100 * (attempt + 1))
            rows = batch(simulate, [dict(replacement, mode=m) for m in modes], 1)["results"]
    result["original"] = {}
    for mode, rows in zip(modes, pairs, strict=True):
        finished = [r for r in rows if "abandoned" not in r]
        result["original"][mode] = dict(complete=len(finished), abandoned=len(rows)-len(finished))
        if finished:
            result["original"][mode]["metrics"] = summary(finished, finished)["after"]
    pairs = complete
    result["groups"] = {}
    for mode, rows in zip(modes, pairs, strict=True):
        totals = Counter()
        for row in rows:
            totals.update(row["stats"])
        result["groups"][mode] = dict(cases=len(rows), results=rows, totals=dict(totals))
    for split in ("overall", "development", "holdout") if full else ("overall",):
        cohort = [[r for r in rows if split == "overall" or r["split"] == split] for rows in pairs]
        data = result[split] = compare(*cohort)
        data["pairs"] = len(cohort[0])
        if full:
            data["targets"] = assess(data["after"])
        data["tactics"] = {
            b + "/" + r: compare(*subsets)
            for b, r in STYLES
            if (subsets := [[x for x in rows if (x["blue"], x["red"]) == (b, r)]
                            for rows in cohort])[0]
        }
    return result


def save(data, path, strict, extra=()):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, allow_nan=False) + "\n")
    if data["failures"]:
        raise SystemExit(f"simulation error in {path}: {data['failures'][0]}")
    print("pairs interrupted by a forfeit", len(data.get("forfeits", [])))
    for split in ("overall", "development", "holdout"):
        if split not in data:
            continue
        group = data[split]
        print(split, group["pairs"], "pairs")
        for key in (*TARGETS, "conversion_pct", "aerial_catches", "aerial_spills",
                    "rapid_boot_blocks", "rapid_boot_gains_over_5_mps", *extra):
            if key in group["delta"]:
                print(f"  {key:31} {group['before'][key]:7.3f} -> {group['after'][key]:7.3f}")
        if "targets" in group:
            print("  outside preferred range", [k for k, v in group["targets"].items() if not v["met"]])
    if strict and any(not v["met"] for split in ("overall", "holdout")
                      for v in data[split]["targets"].values()):
        raise SystemExit(f"tuning targets missed, see {path}")


def benchmark(description, modes, schedule, simulate, summarize, output, extra=()):
    ap = argparse.ArgumentParser(description=description)
    ap.add_argument("--full", action="store_true", help="100 pairs of regulation matches")
    ap.add_argument("--strict", action="store_true", help="require overall and holdout target ranges")
    ap.add_argument("--jobs", type=int, default=4)
    args = ap.parse_args()
    if args.jobs < 1 or (args.strict and not args.full):
        ap.error("jobs must be positive and --strict requires --full")
    groups = {}
    for mode in modes:
        groups[mode] = batch(simulate, [dict(c, mode=mode) for c in schedule(args.full)], args.jobs)
        print(mode, groups[mode]["cases"], "matches", flush=True)
    path = Path(output) / ("full.json" if args.full else "quick.json")
    save(summarize(groups, args.full), path, args.strict, extra)


def main():
    benchmark(__doc__, ("match_tuning", "realism_pass"), fixtures, run, report, "target/a139")


if __name__ == "__main__":
    main()
