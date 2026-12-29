"""A99 headless acceptance. Run from repository root after building CLI and Python.

PYTHONPATH=training:target/release python3 tools/accept_a99.py --full --jobs 6
Use --section matches or drills to run each part independently. Timings are
wall times under the chosen level of concurrency, not isolated benchmarks.
"""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
import math
from pathlib import Path
import subprocess
from time import monotonic

if __package__:
    from .analyze_realism import summarize
else:
    from analyze_realism import summarize

CLI = ["target/release/football-cli", "--match", "11", "--realistic-physics"]
PROFILES = ("inswing", "outswing", "lofted", "driven", "half")
TACTICS = (("wide", "wide"), ("balanced", "balanced"), ("press", "counter"))


def require(ok, message):
    if not ok:
        raise ValueError(message)


def check_numbers(value, key=""):
    # serde_json also serializes non-finite floats as null. Only designated
    # optional fields and vacant runner slots can legitimately contain null.
    if isinstance(value, dict):
        for k, child in value.items():
            check_numbers(child, k)
    elif isinstance(value, list):
        for child in value:
            check_numbers(child, key + "[]")
    elif value is None:
        require(key in {"owner", "opponent", "player", "target", "winner", "abandoned",
                        "lanes[]", "checks[]", "runners[]"}, f"unexpected null in {key}")
    elif isinstance(value, float):
        require(math.isfinite(value), f"non-finite value in {key}")


def validate(outcome, seconds):
    events = outcome["events"]
    require(outcome["abandoned"] is None, "abandoned match")
    end = 120 * (seconds + sum(outcome["added"]))
    require(events and events[-1]["kind"] == "fulltime" and events[-1]["tick"] >= end,
            "missing or premature final whistle")
    # Auto-stage long games settle ties by shootout. Headed goals in
    # regulation count twice, so count the recorded points, not goal events.
    scores = outcome["score"]
    penalties = outcome["shootout"]
    for side in range(2):
        points = sum(e["points"] for e in events if e["kind"] == "goal" and e["team"] == side)
        require(points == scores[side] + penalties[side], "inconsistent points")
    if seconds == 5400:
        tied = scores[0] == scores[1]
        require(tied == any(e["kind"] == "shootout" for e in events), "unexpected tiebreak")
        result = penalties if tied else scores
        winner = outcome["winner"]
        require(winner in (0, 1) and result[winner] > result[1 - winner], "invalid winner")
    require(len(outcome["fitness"]) == 22, "incomplete player list")
    require("full" in outcome["mechanics"] and "active" in outcome["mechanics"],
            "expected full and active mechanics")
    for key in ("events", "contacts", "open_crosses"):
        previous = 0
        for row in outcome.get(key, ()):
            require(previous <= row["tick"] <= events[-1]["tick"], f"invalid {key} tick")
            previous = row["tick"]
    stats = summarize(outcome)
    # Every case here spans the whole game. Keep tiebreak conversions
    # separate for calibration, even though the log uses "goal" for both.
    stats["shootout_goals"] = sum(penalties)
    stats["match_goals"] = stats["goals"] - stats["shootout_goals"]
    require(stats["match_goals"] >= 0, "missing goal events")
    require(all(math.isfinite(v) for v in stats.values()), "invalid summary")
    return stats


def match(seed, seconds, blue, red, mode="realistic"):
    cmd = ["target/release/football-cli", "--match", "11", f"--{mode}-physics",
           "--seed", str(seed), "--seconds", str(seconds), "--blue", blue, "--red", red]
    start = monotonic()
    raw = subprocess.check_output(cmd, timeout=300)
    elapsed = round(monotonic() - start, 3)
    outcome = json.loads(raw)
    check_numbers(outcome)
    return {"wall_s": elapsed, "points": outcome["score"], "stats": validate(outcome, seconds)}


def drill(seed, seconds, start, profile):
    import numpy as np
    from football_env import BUILT_IN, TEAM, football_sim

    orders = np.tile(BUILT_IN, (TEAM, 1)).tobytes()
    raw = football_sim.record(lambda *_: orders, seconds=seconds, start=start, seed=seed,
                              blue="balanced", red="balanced", realistic_physics=True,
                              cross_style=profile)
    data = json.loads(raw)
    check_numbers(data)
    require(all(data["options"][k] for k in ("active_body", "full_physics", "realistic_physics")),
            "missing physics options")
    frames = data["frames"]
    require(len(frames) == 30 * seconds + 1, "wrong frame count")
    require(all(f["tick"] == i * 4 and len(f["players"]) == 22 for i, f in enumerate(frames)),
            "incomplete replay")
    require(any(len(f.get("skeletons", [])) == 20 for f in frames), "missing skeletons")
    outcome = data["outcome"]
    services = outcome["open_crosses"]
    require(services and all(d["kind"] == profile for d in services), "wrong delivery profile")
    require(services[0]["tick"] == 0, "missing initial delivery")
    stats = validate(outcome, seconds)
    # A four-second recording can contain more than one service. Count a
    # scenario once if any trial in it had the corresponding event.
    stats["cases_with_header"] = int(stats["headers"] > 0)
    stats["cases_with_contested_header"] = int(stats["contested_headers"] > 0)
    stats["cases_with_contested_jump"] = int(outcome["mechanics"]["full"]["contested_jumps"] > 0)
    return {"stats": stats}


def training(seed, steps):
    import numpy as np
    from football_env import BUILT_IN, FootballEnv, TEAM

    def trace(threads):
        env = FootballEnv(3, start="header-4", seconds=6, seed=seed, threads=threads,
                          both=True, realistic_physics=True)
        orders = np.tile(BUILT_IN, (3, 2, TEAM, 1))
        for array in env.reset():
            require(np.isfinite(array).all(), "non-finite reset")
            yield array.tobytes()
        for _ in range(steps):
            obs, mask, reward, done, info = env.step(orders)
            for array in (obs, mask, reward, done, info["signals"], info["score"], info["expert"]):
                require(np.isfinite(array).all(), "non-finite training tensor")
                yield array.tobytes()

    for i, (a, b) in enumerate(zip(trace(1), trace(3), strict=True)):
        require(a == b, f"parallel training diverged at tensor {i}")
    return {"environments": 3, "threads": [1, 3]}


def replay(seed, seconds):
    cmd = CLI + ["--seed", str(seed), "--seconds", str(seconds)]
    first = subprocess.check_output(cmd, timeout=60)
    require(first == subprocess.check_output(cmd, timeout=60), "non-repeatable CLI")
    return {"identical": True}


def batch(func, cases, jobs):
    def run(case):
        try:
            return {**case, **func(**case)}
        except Exception as exc:
            return {**case, "error": f"{type(exc).__name__}: {exc}"}

    totals = Counter()
    with ThreadPoolExecutor(jobs) as pool:
        results = list(pool.map(run, cases))
    for row in results:
        totals.update(row.get("stats", {}))
    return {"cases": len(results), "totals": dict(totals), "results": results}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--full", action="store_true", help="30 full games and 100 cases per drill")
    parser.add_argument("--section", choices=("all", "matches", "drills"), default="all")
    parser.add_argument("--jobs", type=int, default=4, help="concurrent native matches")
    parser.add_argument("--compare", action="store_true",
                        help="compare A91 and A99 over the same 24 ten-minute games each")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be positive")
    if args.compare and (args.full or args.section != "all"):
        parser.error("--compare is a separate benchmark, use without --full and --section")
    mode = "compare" if args.compare else "full" if args.full else "quick"
    suffix = "" if args.section == "all" else f"-{args.section}"
    path = args.out or Path("target/a99") / f"{mode}{suffix}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    groups = {}
    if args.compare:
        for physics in ("full", "realistic"):
            for style in ("wide", "balanced"):
                cases = [dict(seed=i, seconds=600, blue=style, red=style, mode=physics)
                         for i in range(12)]
                groups[f"{physics}/{style}"] = batch(match, cases, args.jobs)
    elif args.section != "drills":
        games = [dict(seed=i, seconds=5400 if args.full else 60, blue=blue, red=red)
                 for i in range(10 if args.full else 1) for blue, red in TACTICS]
        groups["repeat"] = batch(replay, [dict(seed=324, seconds=60)], 1)
        groups["matches"] = batch(match, games, args.jobs)
    if not args.compare and args.section != "matches":
        groups["training"] = batch(training, [dict(seed=15, steps=80)], 1)
        for start in ("header-2", "header-4"):
            cases = [dict(seed=i, seconds=4, start=start, profile=PROFILES[i % len(PROFILES)])
                     for i in range(100 if args.full else 5)]
            groups[start] = batch(drill, cases, 1)
    failures = []
    for name, group in groups.items():
        for row in group["results"]:
            if "error" in row:
                failures.append({"group": name, **row})
        totals = group["totals"]
        print(name, group["cases"], "cases", {k: totals[k] for k in (
            "open_crosses", "headers", "contested_headers", "header_reads",
            "cases_with_header", "cases_with_contested_header", "cases_with_contested_jump"
        ) if k in totals})
        # Coverage floors for these fixed seeds, not goals for in-game probabilities.
        if name.startswith("header-") and args.full and totals.get("cases_with_header", 0) < 40:
            failures.append({"group": name, "error": "insufficient receiver contact coverage"})
        if name == "header-4" and args.full and (
                totals.get("cases_with_contested_header", 0) < 20
                or not totals.get("cases_with_contested_jump") or not totals.get("challenge_leaps")):
            failures.append({"group": name, "error": "missing aerial challenge coverage"})
        if name == "matches" and args.full:
            for key in ("cross_attack_headers", "cross_defence_headers", "header_reads",
                        "keeper_pushes", "keeper_tips", "keeper_spills", "second_balls"):
                if not totals.get(key):
                    failures.append({"group": name, "error": f"no coverage for {key}"})
    report = dict(mode=mode, jobs=args.jobs, groups=groups, failures=failures)
    path.write_text(json.dumps(report, allow_nan=False, separators=(",", ":")) + "\n")
    if failures:
        raise SystemExit(f"{len(failures)} failures in {path}, first failure {failures[0]}")
    print("A99 OK", path)


if __name__ == "__main__":
    main()
