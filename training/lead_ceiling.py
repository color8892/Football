"""How much a carrier could gain by leading the ball another way than the built-in play (A205). A short measurement, no training.

Every situation is played on in copies: the built-in play and each way of leading, each several times with
small shakes nobody can foresee. Where a copy ends is worth what such a state brought over the next 20 s of play.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
import os
from pathlib import Path
from time import perf_counter

import numpy as np

from carrier import CLOSEST, NAMES, leads
from collect_winger import STYLES
from football_env import BUILT_IN, SIGNALS, TEAM, FootballEnv
from football_sim import LED
from opponents import BASE

AHEAD, DEEP, WIDE = 200, 12, 3  # steps to look ahead, zones


def matches(seed, count, seconds):
    env = FootballEnv(count, seconds=seconds, start="open,attack,defend", blue=STYLES[0], red=STYLES[1], both=True,
                      seed=seed, threads=1, composure=True, aerial_ai=BASE, square_up=True)
    obs, _ = env.reset()
    return env, obs, np.tile(BUILT_IN, (count, 2, TEAM, 1)).astype(np.float32)


def zone(control, width, depth):
    """Index of a state seen by one team; control is 1, 0 or -1."""
    d = np.clip((np.asarray(depth) + 1) / 2 * DEEP, 0, DEEP - 1).astype(int)
    w = np.clip(np.asarray(width) * WIDE, 0, WIDE - 1).astype(int)
    return ((np.asarray(control).astype(int) + 1) * DEEP + d) * WIDE + w


def played(job):
    """Sums and counts per zone of the net points that followed."""
    seed, limit = job
    begin, total, seen = perf_counter(), np.zeros(3 * DEEP * WIDE), np.zeros(3 * DEEP * WIDE)
    while perf_counter() - begin < limit:
        env, obs, orders = matches(seed, 8, 120)
        zones, net, control = [], [], np.zeros((8, 2), int)
        for _ in range(1190):
            view = obs[:, :, 1]
            own, other = view[..., 30] > 0, view[..., 31] > 0
            # As the match counts it: the side that had the ball last.
            control = np.where(own | other, own * 1 - other * 1, control)
            zones.append(zone(control, np.abs(view[..., 27]), view[..., 28]))
            obs, _, _, _, info = env.step(orders)
            net.append(info["signals"][..., SIGNALS.index("goals")] - info["signals"][..., SIGNALS.index("conceded")])
        after = np.concatenate([np.zeros((1, 8, 2)), np.cumsum(net, 0)])
        zones, gain = np.array(zones)[:-AHEAD], after[AHEAD:-1] - after[:-AHEAD - 1]
        np.add.at(total, zones.ravel(), gain.ravel())
        np.add.at(seen, zones.ravel(), 1)
        seed += 1
    return total, seen


def worth(jobs, run):
    total, seen = (sum(x) for x in zip(*run.map(played, jobs)))
    # Neighbouring zones lend support where little was seen.
    t, n = (x.reshape(3, DEEP, WIDE) for x in (total, seen))
    near = lambda x: x + .25 * (np.pad(x, ((0, 0), (1, 1), (0, 0)))[:, :-2] + np.pad(x, ((0, 0), (1, 1), (0, 0)))[:, 2:])
    return (near(t) / near(n).clip(1)).ravel(), seen


def tried(job):
    seed, limit, steps, shakes, horizon, near, deep = job
    begin, rng, rows, block, options = perf_counter(), np.random.default_rng(seed), [], 0, leads(steps)
    while perf_counter() - begin < limit:
        env, obs, orders = matches(seed + 10 * block, 6, 120)
        ready = rng.integers(0, 60, 6)
        for step in range(1190):
            who = np.array(env.sim.carriers())
            side, k = np.where(who[:, 0] >= 0, 0, 1), who.max(1)
            view = obs[np.arange(6), side, k.clip(0)]
            for i in np.flatnonzero((k >= 0) & (step >= ready) & (view[:, CLOSEST] * 5 < near) & (view[:, 1] >= deep)):
                idea = np.frombuffer(env.sim.ideas(), np.float32).reshape(6, 2, -1)[i, side[i]]
                shake = [int(x) for x in rng.integers(1, 2**31, shakes)]
                raw = env.sim.try_leads([(int(i), o, x) for o in options for x in shake], horizon)
                rows.append((view[i], np.frombuffer(raw, np.float32).reshape(len(options), shakes, len(LED)), seed * 1000 + block, idea))
                ready[i] = step + rng.integers(60, 200)
            if perf_counter() - begin >= limit:
                break
            obs, *_ = env.step(orders)
        block += 1
    return [np.array(x) for x in zip(*rows)]


def worths(out, table):
    at = lambda name: out[..., LED.index(name)]
    return at("points") - at("conceded") + table[zone(at("control"), at("width"), at("depth"))]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--minutes", type=float, default=.7)
    p.add_argument("--workers", type=int, default=22)
    p.add_argument("--steps", type=int, default=10)
    p.add_argument("--shakes", type=int, default=4)
    p.add_argument("--horizon", type=float, default=6)
    p.add_argument("--warm", type=float, default=20, help="seconds of play that tell what a state is worth")
    p.add_argument("--near", type=float, default=5, help="only with an opponent this close (m)")
    p.add_argument("--deep", type=float, default=-2, help="only this far up the pitch: 0 is halfway, 1 the goal line")
    args = p.parse_args()
    os.environ["OMP_NUM_THREADS"] = "1"
    with ProcessPoolExecutor(args.workers) as run:
        table, seen = worth([(args.seed + 500_000 + 1000 * k, args.warm) for k in range(args.workers)], run)
        jobs = [(args.seed + 1000 * k, args.minutes * 60, args.steps, args.shakes, args.horizon, args.near, args.deep) for k in range(args.workers)]
        obs, out, block, idea = (np.concatenate(x) for x in zip(*run.map(tried, jobs)))
    np.savez_compressed(args.out, obs=obs, out=out, block=block, table=table, seen=seen, idea=idea)
    report(out, block, table)


def report(out, block, table):
    at = lambda name: out[..., LED.index(name)]
    value = worths(out, table)
    print("worth of the ball by depth, own and theirs (centre):", *(np.round(table.reshape(3, DEEP, WIDE)[c, :, 0], 2) for c in (2, 0)))
    rng = np.random.default_rng(205)
    _, group = np.unique(block, return_inverse=True)
    ids = rng.integers(0, group.max() + 1, (4000, group.max() + 1))
    size = np.bincount(group)[ids].sum(1)

    def gain(x):
        low, high = np.quantile(np.bincount(group, x)[ids].sum(1) / size, [.025, .975])
        return f"{x.mean():+.4f} [{low:+.4f}, {high:+.4f}]"
    mean = value.mean(2)
    print(f"{len(out)} situations. Worth, difference to the built-in play, ball kept after 1.2 s, own ball at the end, shots, points, conceded")
    for k in np.argsort(-mean.mean(0)):
        print(f"{NAMES[k]:12} {mean[:, k].mean():.4f} {gain(mean[:, k] - mean[:, 0])}  {at('kept')[:, k].mean():.3f} {(at('control')[:, k] > 0).mean():.3f} "
              f"{at('shots')[:, k].mean():.3f} {at('points')[:, k].mean():.3f} {at('conceded')[:, k].mean():.3f}")
    # Chosen on some shakes, judged on the others: what somebody who knew the averages would get at least.
    shakes, row, fair = value.shape[2], np.arange(len(value)), 0
    for s in range(shakes if shakes > 1 else 0):
        rest = np.delete(value, s, 2).mean(2)
        fair = fair + (value[row, rest.argmax(1), s] - value[:, 0, s]) / shakes
    if shakes < 2:
        return
    print("best way, chosen without seeing the result:", gain(fair))
    print("best way by hindsight (too high):          ", gain(mean.max(1) - mean[:, 0]))


if __name__ == "__main__":
    main()
