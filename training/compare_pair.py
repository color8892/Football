"""Winger and runner, each as before or newly trained (A197): four groups from the same moments and seeds."""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
from pathlib import Path
from time import perf_counter

import numpy as np

from collect_pair import SETTINGS
from collect_winger import SECONDS, STARTS, situations
from compare_winger import interval, season
from fit_winger import Receiver, Winger
from receiver import CHAIN, SERVICES, chains

GROUPS = ("both fixed", "new winger", "new runner", "both new")
SHOWN = ("struck", "arrived", "first", "met", "headed", "on_target", "goal", "direct", "points", "conceded")


def gains(net, base=0):
    """Per seed differences from the first group, and of both from the better single change."""
    rng = np.random.default_rng(197)
    out = {name: interval(net[k] - net[base], rng) for k, name in enumerate(GROUPS) if k}
    one = 1 + int(net[2].mean() > net[1].mean())
    out["both over " + GROUPS[one]] = interval(net[3] - net[one], rng)
    for name, x in out.items():
        print(f"  {name:22}" + "{:+.3f} [{:+.3f}, {:+.3f}]".format(*x))
    return out


def practice(wingers, runners, seed, count, matches, threads):
    report = {}
    for k, start in enumerate(STARTS):
        found, lane = [[] for _ in GROUPS], []
        for env, lanes, obs in situations(start, seed + 20_000 * k, matches if start == "match" else count, threads, SETTINGS):
            lane.extend(lanes)
            for g in range(4):
                picks = wingers[g % 2].choose(obs, forced=True)
                found[g].append(chains(env, [(int(n), SERVICES[c]) for n, c in zip(lanes, picks)], SECONDS, runners[g // 2]))
        r, lane = np.array([np.concatenate(f) for f in found]), np.array(lane)
        print(f"{start}: {len(lane)} situations")
        rows = {}
        for g, name in enumerate(GROUPS):
            rows[name] = {s: int(r[g][:, CHAIN.index(s)].sum()) for s in SHOWN}
            print(f"  {name:11}" + "".join(f" {s} {n:4}" for s, n in rows[name].items()))
        net = r[..., CHAIN.index("points")] - r[..., CHAIN.index("conceded")]
        net = np.array([[x[lane == i].mean() for i in np.unique(lane)] for x in net])
        report[start] = dict(situations=len(lane), rows=rows, gains=gains(net))
    return report


def block(job):
    winger, runner, seed, count, threads, seconds = job
    return season(Winger(winger), seed, count, threads, seconds, SETTINGS, runner and Receiver(runner))


def matches(wingers, runners, seed, count, seconds, workers=6, each=4, size=10):
    jobs = [(wingers[g % 2], runners[g // 2], seed + k, min(size, count - k), each, seconds)
            for g in range(4) for k in range(0, count, size)]
    with ProcessPoolExecutor(workers) as pool:
        parts = list(pool.map(block, jobs))
    n = len(parts) // 4
    score, _, direct = ([np.concatenate([p[j] for p in parts[g * n:g * n + n]]) for g in range(4)] for j in range(3))
    rows = {}
    for g, name in enumerate(GROUPS):
        diff = score[g] @ [1, -1]
        rows[name] = dict(score=score[g].tolist(), direct=direct[g].tolist(), wins=[int((np.sign(diff) == s).sum()) for s in (1, 0, -1)])
        print(f"{name:11} points {score[g].mean(0).round(2)} direct {direct[g].sum(0)} won, drawn, lost {rows[name]['wins']}")
    return dict(matches=count, rows=rows, gains=gains(np.array(score) @ [1, -1]))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("mode", choices=("practice", "match"))
    p.add_argument("out", type=Path)
    p.add_argument("--old-winger", type=Path, required=True)
    p.add_argument("--winger", type=Path, required=True)
    p.add_argument("--old-receiver", type=Path, help="the built-in one otherwise")
    p.add_argument("--receiver", type=Path, required=True)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--count", type=int, default=400)
    p.add_argument("--matches", type=int, default=120)
    p.add_argument("--seconds", type=int, default=5400)
    p.add_argument("--threads", type=int, default=22)
    args = p.parse_args()
    begin = perf_counter()
    wingers, runners = (args.old_winger, args.winger), (args.old_receiver, args.receiver)
    if args.mode == "practice":
        found = practice([Winger(w) for w in wingers], [r and Receiver(r) for r in runners], args.seed, args.count,
                         args.matches, args.threads)
    else:
        found = matches(wingers, runners, args.seed, args.matches, args.seconds)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(dict(mode=args.mode, seed=args.seed, aerial_ai=SETTINGS, wingers=list(map(str, wingers)),
                                        runners=list(map(str, runners)), result=found, took=perf_counter() - begin), indent=2))


if __name__ == "__main__":
    main()
