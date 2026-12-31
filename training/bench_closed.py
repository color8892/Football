"""Steps a second of whole matches played by the built-in players (A200)."""
import argparse
from concurrent.futures import ProcessPoolExecutor
from time import perf_counter

import numpy as np

from football_env import BUILT_IN, TEAM, FootballEnv
from opponents import BASE


def run(job):
    seed, seconds, count = job
    env = FootballEnv(count, seconds=5400, start="kickoff", both=True, seed=seed, threads=1, composure=True, aerial_ai=BASE)
    env.reset()
    orders, n, begin = np.tile(BUILT_IN, (count, 2, TEAM, 1)).astype(np.float32), 0, perf_counter()
    while perf_counter() - begin < seconds:
        env.step(orders)
        n += count
    return n / (perf_counter() - begin)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--workers", type=int, nargs="+", default=[1, 12, 22])
    p.add_argument("--seconds", type=float, default=7)
    args = p.parse_args()
    for w in args.workers:
        with ProcessPoolExecutor(w) as pool:
            speed = sum(pool.map(run, [(12_500_000 + 1000 * k, args.seconds, 16) for k in range(w)]))
        print(f"{w} processes: {speed:.0f} steps a second, ten million in {1e7 / speed / 60:.1f} min", flush=True)


if __name__ == "__main__":
    main()
