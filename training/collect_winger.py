"""Situations with a winger on the ball and what several choices lead to, from the same moment on."""
import argparse
import json
from pathlib import Path
from time import perf_counter

import numpy as np

from football_env import BUILT_IN, TEAM, FootballEnv
from winger import OPTIONS, OUTCOMES, credit, play

STARTS = ("wing-1", "wing-2", "wing-3", "match")
SECONDS = 8.
STYLES = ("wide,balanced,press,counter", "balanced,press,wide,counter,balanced")


def situations(start, seed, count, threads, aerial_ai=317, steps=1200):
    """(env, lanes, observations of the players on the ball), once per situation.
    `aerial_ai` is one setting, or one for every match."""
    match = start == "match"
    rng = np.random.default_rng(seed)
    each = () if isinstance(aerial_ai, int) else aerial_ai
    env = FootballEnv(count, seconds=150, start="open,attack,defend" if match else start, blue=STYLES[0],
                      red=STYLES[1], both=match, seed=seed, threads=threads, composure=True, aerial_ai=0 if each else aerial_ai, each=each)
    obs, _ = env.reset()
    orders = np.tile(BUILT_IN, (count, 1 + match, TEAM, 1))
    # Practice gives one situation each, somewhere in the first 1.2 seconds.
    ready = rng.integers(0, 12, count)
    for step in range(steps if match else 30):
        who = np.array(env.sim.servers()[0])
        side = np.where(who[:, 0] >= 0, 0, 1)
        k = who.max(1)
        lanes = np.flatnonzero((k >= 0) & (step >= ready))
        if len(lanes):
            yield env, lanes, obs[lanes, side[lanes], k[lanes]]
            ready[lanes] = step + rng.integers(15, 40, len(lanes)) if match else 99
        if not match and (ready == 99).all():
            return
        obs, *_ = env.step(orders)


def collect(start, seed, count, threads, tries, rng):
    rows = []
    for env, lanes, obs in situations(start, seed, count, threads):
        mine = [np.r_[-1, rng.choice(len(OPTIONS), tries, replace=False)] for _ in lanes]
        found = play(env, lanes, [[None if k < 0 else OPTIONS[k] for k in m] for m in mine], SECONDS)
        rows.append((obs.astype(np.float32), np.array(mine, np.int16), np.array(found, np.float32)))
    return [np.concatenate(x) for x in zip(*rows)]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--count", type=int, default=3000, help="practice situations per level")
    p.add_argument("--matches", type=int, default=400, help="stretches of 120 s of match play")
    p.add_argument("--tries", type=int, default=24, help="choices per situation, besides the built-in play")
    p.add_argument("--threads", type=int, default=20)
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    report = dict(vars(args), out=str(args.out), outcomes=OUTCOMES, seconds=SECONDS, options=OPTIONS, shards=[])
    for k, start in enumerate(STARTS):
        begin = perf_counter()
        count = args.matches if start == "match" else args.count
        seed = args.seed + 20_000 * k
        obs, option, out = collect(start, seed, count, args.threads, args.tries, np.random.default_rng(seed + 1))
        np.savez_compressed(args.out / f"{start}.npz", obs=obs, option=option, out=out)
        took = perf_counter() - begin
        report["shards"].append(dict(start=start, seed=seed, situations=len(obs), branches=int(option.size), seconds=took))
        usual, others = credit(out[:, 0]).mean(), credit(out[:, 1:]).mean()
        print(f"{start}: {len(obs)} situations, {option.size} branches, {took:.0f} s, points {usual:.3f} built-in,"
              f" {others:.3f} random choice", flush=True)
    (args.out / "report.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
