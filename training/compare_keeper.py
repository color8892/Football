"""The keeper's cover of crosses that nobody meets (A198), against the winger of A196.

`practice` plays the same cross from the same moment with both keepers: the
built-in service, the learned winger and a spread of random choices.
`match` plays whole matches with the winger in blue, twice from the same seed:
with the built-in keepers and with both keepers covering crosses.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
from pathlib import Path
from time import perf_counter

import numpy as np

from collect_winger import SECONDS, STARTS, situations
from compare_winger import interval, season
from fit_winger import Winger
from football_env import AERIAL, AERIAL_AI
from winger import OPTIONS, OUTCOMES, credit, play

SHOWN = ("goal", "direct", "headed_goal", "shot", "kept", "conceded")
KINDS = ("built-in", "learned", "random")
RANDOM = 6


def served(model, start, seed, count, threads, aerial_ai):
    """{(lane, observation): outcomes [2 + RANDOM, len(OUTCOMES)]}."""
    rng, out = np.random.default_rng(seed + 7), {}
    pool = rng.integers(0, len(OPTIONS), (count, RANDOM))
    for env, lanes, obs in situations(start, seed, count, threads, aerial_ai):
        picks = model.choose(obs, forced=True)
        mine = [[None, OPTIONS[a], *(OPTIONS[k] for k in pool[n])] for n, a in zip(lanes, picks)]
        for n, o, r in zip(lanes, obs, play(env, lanes, mine, SECONDS)):
            out[int(n), o.tobytes()] = np.array(r)
    return out


def values(r):
    at = {k: r[..., j].astype(float) for j, k in enumerate(OUTCOMES)}
    at["headed_goal"] = at["points"] - at["goal"]
    at["conceded"] = at["conceded"].astype(float)
    return at


def practice(model, new, seed, count, matches, threads):
    report, rng = {}, np.random.default_rng(198)
    for k, start in enumerate(STARTS):
        n = matches if start == "match" else count
        a, b = (served(model, start, seed + 20_000 * k, n, threads, ai) for ai in (AERIAL_AI, new))
        # An earlier cross may have sent a match elsewhere. Only equal moments count.
        same = [key for key in a if key in b]
        lane = np.array([key[0] for key in same])
        x, y = (np.array([d[key] for key in same]) for d in (a, b))
        rows = {}
        for name, cut in zip(KINDS, (slice(0, 1), slice(1, 2), slice(2, None))):
            old, now = values(x[:, cut]), values(y[:, cut])
            per = lambda g: np.array([g[lane == i].mean() for i in np.unique(lane)])
            rows[name] = dict(crosses=int(x[:, cut].shape[0] * x[:, cut].shape[1]),
                              old={s: int(old[s].sum()) for s in SHOWN}, new={s: int(now[s].sum()) for s in SHOWN},
                              goals=interval(per(now["goal"] - old["goal"]), rng),
                              points=interval(per(credit(y[:, cut]) - credit(x[:, cut])), rng))
            r = rows[name]
            print(f"{start:7}{name:9}{r['crosses']:6} " + " ".join(f"{s} {r['old'][s]}>{r['new'][s]}" for s in SHOWN)
                  + "  goals {:+.3f} [{:+.3f}, {:+.3f}]".format(*r["goals"]), flush=True)
        report[start] = dict(situations=len(same), dropped=len(a) - len(same), rows=rows)
    return report


def block(job):
    path, seed, count, threads, seconds, aerial_ai = job
    return season(Winger(path), seed, count, threads, seconds, aerial_ai)


def matches(path, new, seed, count, seconds, workers=6, each=4, size=10):
    """Points and direct goals of both teams with the winger in blue, for either keeper."""
    starts = range(0, count, size)
    jobs = [(path, seed + k, min(size, count - k), each, seconds, ai) for ai in (AERIAL_AI, new) for k in starts]
    with ProcessPoolExecutor(workers) as pool:
        parts = list(pool.map(block, jobs))
    old, now = ([np.concatenate(x) for x in zip(*half)] for half in (parts[:len(starts)], parts[len(starts):]))
    rng, report = np.random.default_rng(198), {}
    for name, a, b in (("points", old[0], now[0]), ("direct", old[2], now[2])):
        report[name] = dict(old=a.tolist(), new=b.tolist(), blue=interval((b - a)[:, 0], rng), red=interval((b - a)[:, 1], rng))
        print(f"{name}: blue and red {a.sum(0)} > {b.sum(0)} in {count} matches"
              + "".join("  {} {:+.2f} [{:+.2f}, {:+.2f}]".format(t, *report[name][t]) for t in ("blue", "red")))
    return report


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("mode", choices=("practice", "match"))
    p.add_argument("model", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--count", type=int, default=400)
    p.add_argument("--matches", type=int, default=100)
    p.add_argument("--seconds", type=int, default=5400)
    p.add_argument("--threads", type=int, default=20)
    args = p.parse_args()
    begin = perf_counter()
    new = AERIAL_AI | AERIAL["guard"]
    if args.mode == "practice":
        found = practice(Winger(args.model), new, args.seed, args.count, args.matches, args.threads)
    else:
        found = matches(args.model, new, args.seed, args.matches, args.seconds)
    report = dict(mode=args.mode, seed=args.seed, sets=[AERIAL_AI, new], groups=found)
    report["took"] = perf_counter() - begin
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2))
    print(f"{report['took']:.0f} s")


if __name__ == "__main__":
    main()
