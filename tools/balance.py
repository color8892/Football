"""Seeded 11v11 batch: every tactic pairing, both sides, both kickoffs.

Reports what happens on the pitch and exits 1 if a target range is missed.
Results between tactics are printed for information only. The ranges are design
targets, roughly the level of professional 11v11 football. They are not
fitted to this simulator, so a miss is a finding, not a reason to widen them.
"""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import itertools
import json
import os
from pathlib import Path
from statistics import mean, quantiles
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
STYLES = ("balanced", "press", "counter", "wide")
# Both teams together, averaged over a pairing.
RANGES = {"goals": (1.5, 4.5), "shots": (16, 36), "completion": (.70, .90)}
# Every mechanic has to show up somewhere in the batch, per match on average.
CONTENT = ("through", "through_completed", "pressed", "pressed_completed", "winded",
           "driving", "long_shots", "overlaps", "bylines", "cutbacks",
           "cutbacks_completed", "box_arrivals", "box_marked", "overlaps_tracked", "handovers",
           "cuts", "cut_shots", "one_twos", "one_twos_completed",
           "knocks", "knocks_won", "rushes", "rushing", "turns", "turns_won", "sprints",
           "launches", "break_shots", "body_traps", "body_traps_kept", "shielding",
           "feints", "feints_won", "volleys", "headed_shots", "deliveries", "deliveries_won", "short_corners",
           "headed_goals", "direct_free_kicks", "set_piece_goals", "penalties_scored", "advantages", "fouls", "yellows", "reds", "subs", "back_passes",
           "charges", "smothers", "sweeps", "keeper_clears", "punches", "chips", "put_downs",
           "handballs", "dangerous", "countdowns", "injuries", "drop_balls")

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--seeds", type=int, default=8, help="seeds per ordered pairing and kickoff")
parser.add_argument("--seconds", type=int, default=5400)
parser.add_argument("--cli", type=Path, default=ROOT / "target/release/football-cli")
parser.add_argument("--out", type=Path, default=ROOT / "target/matches/balance.json")
parser.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
args = parser.parse_args()
if args.seeds < 1:
    parser.error("--seeds must be at least 1")


def play(job):
    blue, red, red_starts, seed = job
    cmd = [args.cli, "--match", "11", "--seconds", str(args.seconds), "--blue", blue,
           "--red", red, "--seed", str(seed)] + ["--red-starts"] * red_starts
    r = json.loads(subprocess.run(cmd, stdout=subprocess.PIPE, check=True).stdout)
    # Longest time without a touch, call or whistle. Catches a frozen match,
    # which averages would hide.
    ticks = sorted({0, args.seconds * 120} | {e["tick"] for e in r["events"]} | {c["tick"] for c in r["contacts"]})
    quiet = max(b - a for a, b in zip(ticks, ticks[1:])) / 120
    # Nothing happens any more once a side is down to six players.
    if r["abandoned"] is not None:
        quiet = 0
    return dict(blue=blue, red=red, red_starts=red_starts, seed=seed,
                **{k: r[k] for k in ("score", "shots", "passes", "completed", "possession", "turnovers", "mechanics")},
                quiet=quiet, counts=Counter(e["kind"] for e in r["events"]))


def spread(values):
    q = quantiles(values, n=20, method="inclusive") if len(values) > 1 else values * 19
    return dict(mean=mean(values), p5=q[0], median=q[9], p95=q[18])


jobs = list(itertools.product(STYLES, STYLES, (False, True), range(1, args.seeds + 1)))
with ThreadPoolExecutor(args.jobs) as pool:
    matches = list(pool.map(play, jobs))

failures, rows = [], []
print(f"{len(matches)} matches x {args.seconds} s, mean [p5, p95]")
for a, b in itertools.combinations_with_replacement(STYLES, 2):
    games = [m for m in matches if {m["blue"], m["red"]} == {a, b}]
    stats = {
        "goals": spread([sum(m["score"]) for m in games]),
        "shots": spread([sum(m["shots"]) for m in games]),
        "completion": spread([sum(m["completed"]) / max(1, sum(m["passes"])) for m in games]),
    }
    row = dict(pair=[a, b], matches=len(games), stats=stats)
    text = "  ".join(f"{k} {v['mean']:.2f} [{v['p5']:.2f}, {v['p95']:.2f}]" for k, v in stats.items())
    for key, (low, high) in RANGES.items():
        if not low <= stats[key]["mean"] <= high:
            failures.append(f"{a} v {b}: {key} {stats[key]['mean']:.2f} outside {low}..{high}")
    if a != b:
        margin = [(m["score"][0] - m["score"][1]) * (1 if m["blue"] == a else -1) for m in games]
        wdl = [sum(x > 0 for x in margin), margin.count(0), sum(x < 0 for x in margin)]
        share = (wdl[0] + wdl[1] / 2) / len(games)
        row.update(wdl=wdl, share=share)
        text += "  W/D/L " + "/".join(map(str, wdl))
    rows.append(row)
    print(f"{a:>8} v {b:8} {text}")

content = {k: mean(sum(m["mechanics"][k]) for m in matches) for k in CONTENT}
content["driving"] /= 120
content["rushing"] /= 120
events = {k: mean(m["counts"][k] for m in matches)
          for k in ("cross", "header", "corner", "offside", "free_kick", "penalty", "tackle", "second_ball")}
print("per match:", "  ".join(f"{k} {v:.1f}" for k, v in (content | events).items()), " (driving and rushing in seconds)")
frozen = [m for m in matches if m["quiet"] > 12]
print(f"longest quiet spell {max(m['quiet'] for m in matches):.1f} s")
failures += [f"frozen {m['quiet']:.0f} s: {m['blue']} v {m['red']} seed {m['seed']}" for m in frozen]
failures += [f"mechanic never used: {k}" for k, v in content.items() if not v]

mirror = [m for m in matches if m["blue"] == m["red"]]
sides = [mean(m["score"][t] for m in mirror) for t in (0, 1)]
print(f"mirror pairings, goals blue/red: {sides[0]:.2f}/{sides[1]:.2f}")
args.out.parent.mkdir(parents=True, exist_ok=True)
args.out.write_text(json.dumps(dict(seconds=args.seconds, seeds=args.seeds, ranges=RANGES, content=content, events=events,
                                    pairs=rows, mirror_goals=sides, failures=failures, matches=matches), indent=1))
for line in failures:
    print("MISS", line)
print("BALANCE", "FAILED" if failures else "OK", f"{len(failures)} misses")
sys.exit(bool(failures))
