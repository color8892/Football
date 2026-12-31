"""The pair of A197 and the pair trained against many opponents (A198), against
opponents met in training and against those kept back."""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
from pathlib import Path
from time import perf_counter

import numpy as np

from collect_winger import SECONDS, STARTS, situations
from compare_winger import interval, season
from fit_winger import Receiver, Winger
from opponents import BASE, HELD_OUT, TRAINING, deal
from receiver import CHAIN, SERVICES, chains

PAIRS = ("before", "pool")
POOLS = dict(usual=dict(usual=BASE), training=TRAINING, held_out=HELD_OUT, every={**TRAINING, **HELD_OUT})
SHOWN = CHAIN[:8] + CHAIN[10:]


def block(job):
    """Net points per match lane and sums of what happened, for both pairs from the same moments."""
    start, name, value, seed, count, threads, pairs = job
    pairs = [(Winger(w), r and Receiver(r)) for w, r in pairs]
    lane, found = [], [[], []]
    for env, lanes, obs in situations(start, seed, count, threads, value):
        lane.extend(lanes)
        for g, (winger, runner) in enumerate(pairs):
            picks = winger.choose(obs, forced=True)
            found[g].append(chains(env, [(int(n), SERVICES[c]) for n, c in zip(lanes, picks)], SECONDS, runner))
    r, lane = np.array([np.concatenate(f) for f in found]), np.array(lane)
    net = r[..., CHAIN.index("points")] - r[..., CHAIN.index("conceded")]
    net = [[x[lane == i].mean() for i in np.unique(lane)] for x in net]
    return start, name, len(lane), net, r.sum(1).tolist()


def practice(pairs, pool, seed, count, matches, workers=7, threads=3):
    jobs = [(start, name, value, seed + 20_000 * k + 1000 * j, matches if start == "match" else count, threads, pairs)
            for k, start in enumerate(STARTS) for j, (name, value) in enumerate(pool.items())]
    with ProcessPoolExecutor(workers) as run:
        parts = list(run.map(block, jobs))
    rng, report = np.random.default_rng(198), {}
    for key in ("all", *STARTS, *pool):
        mine = [p for p in parts if key in ("all", p[0], p[1])]
        net, total = np.concatenate([p[3] for p in mine], 1), np.sum([p[4] for p in mine], 0)
        n = sum(p[2] for p in mine)
        gain = interval(net[1] - net[0], rng)
        report[key] = dict(situations=n, gain=gain,
                           rows={g: dict(zip(CHAIN, map(int, row))) for g, row in zip(PAIRS, total)})
        print(f"{key:18}{n:6} net gain " + "{:+.3f} [{:+.3f}, {:+.3f}]".format(*gain))
        for g, row in report[key]["rows"].items():
            print(f"    {g:7}" + "".join(f" {s} {row[s]}" for s in SHOWN))
    return report


def play(job):
    (winger, runner), rivals, seed, threads, seconds = job
    return season(Winger(winger), seed, len(rivals), threads, seconds, BASE, runner and Receiver(runner), rivals)


def matches(pairs, pool, seed, count, seconds, workers=6, each=4, size=10):
    rivals = deal(pool, count, seed)
    jobs = [(pair, rivals[k:k + size], seed + k, each, seconds) for pair in pairs for k in range(0, count, size)]
    with ProcessPoolExecutor(workers) as run:
        parts = list(run.map(play, jobs))
    n, rows = len(parts) // 2, {}
    score = [np.concatenate([p[0] for p in parts[g * n:g * n + n]]) for g in range(2)]
    for g, name in enumerate(PAIRS):
        diff = score[g] @ [1, -1]
        rows[name] = dict(score=score[g].tolist(), wins=[int((np.sign(diff) == s).sum()) for s in (1, 0, -1)])
        print(f"{name:7} points {score[g].mean(0).round(2)} won, drawn, lost {rows[name]['wins']}")
    rng = np.random.default_rng(198)
    net = score[1] - score[0]
    gain = {k: interval(x, rng) for k, x in dict(net=net @ [1, -1], own=net[:, 0], against=net[:, 1]).items()}
    for k, x in gain.items():
        print(f"  {k:8}" + "{:+.3f} [{:+.3f}, {:+.3f}]".format(*x))
    return dict(matches=count, rivals=rivals, rows=rows, gain=gain)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("mode", choices=("practice", "match"))
    p.add_argument("pool", choices=POOLS)
    p.add_argument("out", type=Path)
    for name in ("old-winger", "old-receiver", "winger", "receiver"):
        p.add_argument(f"--{name}", type=Path, required=True)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--count", type=int, default=200, help="practice situations per level and opponent")
    p.add_argument("--matches", type=int, default=60)
    p.add_argument("--seconds", type=int, default=5400)
    args = p.parse_args()
    begin, pairs = perf_counter(), ((args.old_winger, args.old_receiver), (args.winger, args.receiver))
    pool = POOLS[args.pool]
    found = (practice(pairs, pool, args.seed, args.count, args.matches) if args.mode == "practice"
             else matches(pairs, pool, args.seed, args.matches, args.seconds))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(dict(mode=args.mode, pool=pool, seed=args.seed, pairs=[list(map(str, x)) for x in pairs],
                                        result=found, took=perf_counter() - begin), indent=2))


if __name__ == "__main__":
    main()
