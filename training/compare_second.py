"""Three rewards for the second ball (A199) and the pair of A197, from the same moments and seeds."""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
from pathlib import Path
from time import perf_counter

import numpy as np

from collect_winger import STARTS, situations
from compare_pool import play
from compare_winger import interval
from fit_winger import Receiver, Winger
from opponents import BASE, HELD_OUT, TRAINING, deal
from receiver import CHAIN, SERVICES, chains
from reward_second import REWARDS

GROUPS = ("before", *REWARDS)
# Against the pair of A197, then each reward against none.
PAIRS = [(g, "before") for g in REWARDS] + [("won", "none"), ("kept", "none")]
POOL = dict(usual=BASE, **TRAINING, **HELD_OUT)
SECONDS = 12.
SHOWN = ("struck", "met", "goal", "points", "conceded", "regained", "cleared", "kept_on", "again", "again_points",
         "answered", "fouls", "fouled", "direct")


def files(folder, winger, receiver):
    return [(winger, receiver)] + [(folder / f"winger-{r}.pt", folder / f"receiver-{r}.pt") for r in REWARDS]


def block(job):
    start, seed, count, threads, pairs = job
    pairs = [(Winger(w), Receiver(r)) for w, r in pairs]
    lane, found = [], [[] for _ in pairs]
    for env, lanes, obs in situations(start, seed, count, threads, deal(POOL, count, seed + 2)):
        lane.extend(lanes)
        for g, (winger, runner) in enumerate(pairs):
            picks = winger.choose(obs, forced=True)
            found[g].append(chains(env, [(int(n), SERVICES[c]) for n, c in zip(lanes, picks)], SECONDS, runner))
    r, lane = np.array([np.concatenate(f) for f in found]), np.array(lane)
    # Situations of the same match belong together.
    return start, len(lane), np.stack([r[:, lane == i].mean(1) for i in np.unique(lane)], 1), r.sum(1)


def gaps(values, rng, groups=GROUPS):
    """`values`: [group, seed]."""
    return {f"{a} - {b}": interval(values[groups.index(a)] - values[groups.index(b)], rng)
            for a, b in PAIRS if a in groups and b in groups}


def show(title, found):
    print(f"  {title}")
    for name, x in found.items():
        print(f"    {name:15}" + "{:+.4f} [{:+.4f}, {:+.4f}]".format(*x))


def practice(pairs, seed, count, matches, workers=7, threads=3, parts=4):
    jobs = [(start, seed + 20_000 * k + 4000 * j, (matches if start == "match" else count) // parts, threads, pairs)
            for k, start in enumerate(STARTS) for j in range(parts)]
    with ProcessPoolExecutor(workers) as run:
        done = list(run.map(block, jobs))
    rng, report = np.random.default_rng(199), {}
    for key in ("all", *STARTS):
        mine = [d for d in done if key in ("all", d[0])]
        each, total = np.concatenate([d[2] for d in mine], 1), np.sum([d[3] for d in mine], 0)
        n = sum(d[1] for d in mine)
        at = lambda name: each[..., CHAIN.index(name)]
        report[key] = dict(situations=n, rows={g: dict(zip(CHAIN, map(int, t))) for g, t in zip(GROUPS, total)},
                           net=gaps(at("points") - at("conceded"), rng), regained=gaps(at("regained"), rng),
                           kept_on=gaps(at("kept_on"), rng))
        print(f"{key}: {n} situations")
        for g, row in report[key]["rows"].items():
            print(f"  {g:7}" + "".join(f" {s} {row[s]}" for s in SHOWN))
        for name in ("net", "regained", "kept_on"):
            show(name, report[key][name])
    return report


def matches(pairs, groups, seed, count, seconds, workers=6, each=4, size=10):
    rivals = deal(POOL, count, seed)
    jobs = [(pair, rivals[k:k + size], seed + k, each, seconds) for pair in pairs for k in range(0, count, size)]
    with ProcessPoolExecutor(workers) as run:
        done = list(run.map(play, jobs))
    n = len(done) // len(pairs)
    score = np.array([np.concatenate([d[0] for d in done[g * n:g * n + n]]) for g in range(len(pairs))])
    rows = {}
    for name, s in zip(groups, score):
        rows[name] = dict(score=s.tolist(), wins=[int((np.sign(s @ [1, -1]) == x).sum()) for x in (1, 0, -1)])
        print(f"{name:7} points {s.mean(0).round(2)} won, drawn, lost {rows[name]['wins']}")
    found = gaps(score @ [1, -1], np.random.default_rng(199), groups)
    show("net points a match", found)
    return dict(matches=count, rows=rows, net=found)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("mode", choices=("practice", "match"))
    p.add_argument("folder", type=Path, help="with winger-REWARD.pt and receiver-REWARD.pt")
    p.add_argument("out", type=Path)
    p.add_argument("--winger", type=Path, required=True)
    p.add_argument("--receiver", type=Path, required=True)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--count", type=int, default=1600, help="practice situations per level")
    p.add_argument("--matches", type=int, default=400)
    p.add_argument("--seconds", type=int, default=5400)
    p.add_argument("--groups", nargs="+", choices=GROUPS, default=GROUPS, help="for matches")
    args = p.parse_args()
    begin, pairs = perf_counter(), files(args.folder, args.winger, args.receiver)
    found = (practice(pairs, args.seed, args.count, args.matches) if args.mode == "practice"
             else matches([pairs[GROUPS.index(g)] for g in args.groups], args.groups, args.seed, args.matches, args.seconds))
    args.out.write_text(json.dumps(dict(mode=args.mode, seed=args.seed, pool=POOL, groups=args.groups, result=found,
                                        took=perf_counter() - begin), indent=2))


if __name__ == "__main__":
    main()
