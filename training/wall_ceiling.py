"""How much a defence could gain by setting up differently before a cross (A204). A short measurement, no training."""
import argparse
from concurrent.futures import ProcessPoolExecutor
import os
from pathlib import Path
from time import perf_counter

import numpy as np

from collect_winger import STARTS, situations
from opponents import BASE
from receiver import CHAIN, FINISHES, SERVICES
from train_defence import HORIZON, models, points

MARKS = ("usual", "behind", "before")
READS = ("", "reach", "strict")
WALLS = [" ".join(x for x, on in (("block", k & 1), ("crowd", k & 2), (MARKS[k // 4 % 3], True), (READS[k // 12 % 3], k // 12 % 3), ("face", k > 35)) if on) for k in range(72)]


def tries(env, serves, runner, walls=range(12)):
    """[service, wall, CHAIN]; the runner sees each defence and chooses anew."""
    n = len(serves) * len(walls)
    trials = env.sim.begin_against([(i, s, k) for i, s in serves for k in walls], HORIZON)
    told, on = [None] * n, np.flatnonzero(np.array(trials.runners()) >= 0)
    if len(on):
        obs = np.frombuffer(trials.observe(), np.float32).reshape(n, -1)[on]
        for i, c in zip(on, runner.choose(obs)):
            told[i] = FINISHES[c]
    return np.frombuffer(trials.finish(list(enumerate(told))), np.float32).reshape(len(serves), len(walls), -1)


def crosses(job):
    files, seed, seconds, walls = job
    winger, runner = models(files)
    begin, rows, block = perf_counter(), [], 0
    while perf_counter() - begin < seconds:
        start = STARTS[(block + seed // 1000) % 4]
        for env, lanes, obs in situations(start, seed + 10 * block, 4 if start == "match" else 8, 1, aerial_ai=BASE):
            serves = [(int(i), SERVICES[c]) for i, c in zip(lanes, winger.choose(obs, forced=True))]
            rows.append((tries(env, serves, runner, walls), np.full(len(lanes), seed * 1000 + block), np.full(len(lanes), STARTS.index(start))))
            if perf_counter() - begin >= seconds:
                break
        block += 1
    return [np.concatenate(x) for x in zip(*rows)]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--winger", type=Path, required=True)
    p.add_argument("--receiver", type=Path, required=True)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--minutes", type=float, default=.9)
    p.add_argument("--workers", type=int, default=22)
    p.add_argument("--walls", type=int, nargs="+", default=list(range(12)), help="0, the usual one, first")
    args = p.parse_args()
    os.environ["OMP_NUM_THREADS"] = "1"
    jobs = [([str(args.winger), str(args.receiver)], args.seed + 1000 * k, args.minutes * 60, args.walls) for k in range(args.workers)]
    with ProcessPoolExecutor(args.workers) as run:
        out, block, start = (np.concatenate(x) for x in zip(*run.map(crosses, jobs)))
    net, rng = points(out), np.random.default_rng(204)
    _, group = np.unique(block, return_inverse=True)
    ids = rng.integers(0, group.max() + 1, (4000, group.max() + 1))
    size = np.bincount(group)[ids].sum(1)
    at = lambda name: out[..., CHAIN.index(name)].mean(0)
    print(f"{len(net)} crosses. Net points against, difference to the usual defence, share cut out, shots, fouls")
    for k in np.argsort(net.mean(0)):
        draws = np.bincount(group, net[:, k] - net[:, 0])[ids].sum(1) / size
        low, high = np.quantile(draws, [.025, .975])
        each = " ".join(f"{net[start == s, k].mean() - net[start == s, 0].mean():+.3f}" for s in range(4))
        print(f"{WALLS[args.walls[k]]:20} {net[:, k].mean():.3f}  {net[:, k].mean() - net[:, 0].mean():+.3f} [{low:+.3f}, {high:+.3f}]  "
              f"{at('cut_out')[k]:.3f} {at('shot')[k]:.3f} {at('fouled')[k]:.4f} {at('fouls')[k]:.4f} {at('conceded')[k]:.4f}   {each}")
    print(f"best by hindsight {net.min(1).mean():.3f}, same for every way {(net.std(1) == 0).mean():.3f}")


if __name__ == "__main__":
    main()
