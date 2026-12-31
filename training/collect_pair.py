"""One side of the winger and the runner learns while the other is fixed (A197).

`winger` tries many services, each finished by the fixed runner. `receiver` tries
every way to meet the services of the fixed winger, and a few others.
"""
import argparse
import json
from pathlib import Path
from time import perf_counter

import numpy as np

from collect_winger import SECONDS, STARTS, situations
from fit_winger import Receiver, Winger
from football_env import AERIAL, AERIAL_AI
from opponents import TRAINING, deal
from receiver import BLOCK, CHAIN, FINISHES, SERVICES, chains

SETTINGS = AERIAL_AI | AERIAL["guard"]
OTHERS = 2


def wingers(start, seed, count, threads, tries, receiver, rng, settings=SETTINGS, seconds=SECONDS):
    rows = []
    for env, lanes, obs in situations(start, seed, count, threads, settings):
        mine = np.array([np.r_[-1, rng.choice(len(SERVICES), tries, replace=False)] for _ in lanes])
        jobs = [(int(n), None if k < 0 else SERVICES[k]) for n, m in zip(lanes, mine) for k in m]
        out = chains(env, jobs, seconds, receiver)
        rows.append((obs.astype(np.float32), mine.astype(np.int16), out.reshape(len(lanes), -1, len(CHAIN))))
    return dict(zip(("obs", "option", "out"), (np.concatenate(x) for x in zip(*rows))))


def receivers(start, seed, count, threads, winger, rng, settings=SETTINGS, seconds=SECONDS):
    rows = []
    for env, lanes, obs in situations(start, seed, count, threads, settings):
        jobs = [(int(n), SERVICES[k]) for n, c in zip(lanes, winger.choose(obs, forced=True))
                for k in (c, *rng.integers(0, len(SERVICES), OTHERS))]
        for k in range(0, len(jobs), BLOCK):
            trials = env.sim.begin(jobs[k:k + BLOCK], seconds)
            who = np.flatnonzero(np.array(trials.runners()) >= 0)
            if not len(who):
                continue
            seen = np.frombuffer(trials.observe(), np.float32).reshape(-1, obs.shape[1])[who]
            out = np.frombuffer(trials.finish([(int(i), f) for i in who for f in FINISHES]), np.float32)
            # Services of one situation belong together.
            rows.append((seen, out.reshape(len(who), len(FINISHES), len(CHAIN)), who % (1 + OTHERS) == 0,
                         np.array([jobs[k + i][0] for i in who])))
    return dict(zip(("obs", "out", "own", "lane"), (np.concatenate(x) for x in zip(*rows))))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("learner", choices=("winger", "receiver"))
    p.add_argument("out", type=Path)
    p.add_argument("--winger", type=Path, help="the fixed winger")
    p.add_argument("--receiver", type=Path, help="the fixed runner, the built-in one otherwise")
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--count", type=int, default=2500, help="practice situations per level")
    p.add_argument("--matches", type=int, default=800, help="stretches of 120 s of match play")
    p.add_argument("--tries", type=int, default=24, help="services per situation, besides the built-in play")
    p.add_argument("--threads", type=int, default=22)
    p.add_argument("--seconds", type=float, default=SECONDS, help="each cross is followed for")
    p.add_argument("--pool", action="store_true", help="many ways to defend instead of one (A198)")
    args = p.parse_args()
    if args.learner == "receiver" and not args.winger:
        p.error("the runner needs a winger")
    args.out.mkdir(parents=True, exist_ok=False)
    report = dict({k: str(v) if isinstance(v, Path) else v for k, v in vars(args).items()}, aerial_ai=TRAINING if args.pool else SETTINGS, shards=[])
    winger, receiver = args.winger and Winger(args.winger), args.receiver and Receiver(args.receiver)
    for k, start in enumerate(STARTS):
        begin, seed = perf_counter(), args.seed + 20_000 * k
        count = args.matches if start == "match" else args.count
        rng = np.random.default_rng(seed + 1)
        settings = deal(TRAINING, count, seed + 2) if args.pool else SETTINGS
        data = (wingers(start, seed, count, args.threads, args.tries, receiver, rng, settings, args.seconds) if args.learner == "winger"
                else receivers(start, seed, count, args.threads, winger, rng, settings, args.seconds))
        np.savez_compressed(args.out / f"{start}.npz", **data)
        took, branches = perf_counter() - begin, int(np.prod(data["out"].shape[:2]))
        report["shards"].append(dict(start=start, seed=seed, situations=len(data["obs"]), branches=branches, seconds=took))
        print(f"{start}: {len(data['obs'])} situations, {branches} branches, {took:.0f} s", flush=True)
    (args.out / "report.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
