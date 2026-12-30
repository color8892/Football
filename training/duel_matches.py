"""Two settings of `aerial_ai` against each other in whole matches.

Every fixture is played twice with the same seed and styles, the settings
changing sides in between, so neither side nor style favours either. Results
count points as the match does (two for a headed goal) and plain goals.
Intervals resample whole seeds.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from accept_a139 import STYLES  # noqa: E402

KEYS = ("points", "goals", "headed", "other", "fouls", "passes", "completed", "saves")


def play(binary, blue_ai, red_ai, seed, blue, red, seconds):
    mode = ["--composure", "--red-aerial-ai", str(red_ai)] + (["--aerial-ai", str(blue_ai)] if blue_ai else [])
    raw = subprocess.check_output([binary, "--match", "11", *mode, "--seconds", str(seconds), "--seed", str(seed),
                                   "--blue", blue, "--red", red])
    return sides(json.loads(raw))


def sides(game):
    """Counts of both teams, or None after a forfeit."""
    if game["abandoned"] is not None:
        return None
    out = []
    for team in (0, 1):
        # Shootouts are kept apart from the score, so a level match stays level.
        points, headed = game["score"][team], game["mechanics"]["headed_goals"][team]
        goals = points - headed
        if not 0 <= headed <= goals:
            raise ValueError("headed goals do not fit the score")
        out.append(dict(points=points, goals=goals, headed=headed, other=goals - headed,
                        fouls=game["mechanics"]["fouls"][team], passes=game["passes"][team],
                        completed=game["completed"][team], saves=game["saves"][team]))
    return out


def report(fixtures, first, count, draws=5000):
    """`fixtures` holds (seed, game with A in blue, game with A in red)."""
    kept = [f for f in fixtures if f[1] and f[2]]
    seeds = np.array([f[0] for f in kept]) - first
    size = 2 * np.bincount(seeds, minlength=count)
    idx = np.random.default_rng(196).integers(count, size=(draws, count))
    pairs = [((x[0], x[1]), (y[1], y[0])) for _, x, y in kept]

    def interval(values):
        d = np.bincount(seeds, values, count)
        total = size[idx].sum(1)
        boot = d[idx].sum(1)[total > 0] / total[total > 0]
        return dict(per_match=float(sum(values) / size.sum()), ci95=np.quantile(boot, [.025, .975]).tolist())

    result = {}
    for rule in ("points", "goals"):
        signs = [[np.sign(a[rule] - b[rule]) for a, b in p] for p in pairs]
        flat = [s for p in signs for s in p]
        result[rule] = dict(wins=flat.count(1), draws=flat.count(0), losses=flat.count(-1),
                            win_minus_loss=interval([sum(p) for p in signs]))
    stats = {k: dict(a=sum(a[k] for p in pairs for a, _ in p) / size.sum(),
                     b=sum(b[k] for p in pairs for _, b in p) / size.sum(),
                     **interval([sum(a[k] - b[k] for a, b in p) for p in pairs])) for k in KEYS}
    return dict(matches=int(size.sum()), dropped=len(fixtures) - len(kept), result=result, stats=stats)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("a", type=int, help="aerial_ai of the first setting, 0 for the built-in player alone")
    p.add_argument("b", type=int)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--count", type=int, default=20, help="seeds, twenty matches each")
    p.add_argument("--seconds", type=int, default=5400)
    p.add_argument("--binary", default="target/release/football-cli")
    p.add_argument("--workers", type=int, default=22)
    args = p.parse_args()
    jobs = [(args.binary, x, y, args.seed + s, b, r, args.seconds) for s in range(args.count) for b, r in STYLES
            for x, y in ((args.a, args.b), (args.b, args.a))]
    with ThreadPoolExecutor(args.workers) as pool:
        games = list(pool.map(lambda j: play(*j), jobs))
    fixtures = [(jobs[k][3], games[k], games[k + 1]) for k in range(0, len(jobs), 2)]
    raw = [dict(seed=j[3], blue=j[4], red=j[5], sets=j[1:3], sides=g) for j, g in zip(jobs, games)]
    r = dict(a=args.a, b=args.b, seed=args.seed, seeds=args.count, **report(fixtures, args.seed, args.count), games=raw)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(r, indent=2))
    show = lambda d: "{:+.3f} [{:+.3f}, {:+.3f}]".format(d["per_match"], *d["ci95"])
    print(f"{args.a} against {args.b}: {r['matches']} matches, {r['dropped']} fixtures dropped for forfeits")
    for rule, x in r["result"].items():
        print(f"by {rule:7} {x['wins']} won, {x['draws']} drawn, {x['losses']} lost   {show(x['win_minus_loss'])}")
    for k, x in r["stats"].items():
        print(f"{k:10} {x['a']:8.3f} {x['b']:8.3f}   {show(x)}")


if __name__ == "__main__":
    main()
