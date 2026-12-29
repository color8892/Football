"""Local A155 physics sampler for the offline crossing bandit."""
import argparse
import json
from pathlib import Path
from time import perf_counter

import numpy as np

from cross_options import Approach, OPTIONS, FINE, FEATURES, releases
from football_env import FootballEnv, SIGNALS


def collect(level, seed, count, steps, threads, options=OPTIONS):
    rng = np.random.default_rng(seed)
    env = FootballEnv(count, seconds=120, start=f"header-{level}", seed=seed,
                      threads=threads, composure=True)
    obs, mask = env.reset()
    ctrl = Approach(count, options)
    current = np.zeros((count, FEATURES), np.float32)
    goals = np.zeros(count, np.float32)
    completed = np.zeros(count, bool)
    chunks = []
    for _ in range(steps):
        new = releases(obs)
        # Discard truncated attempts at halftime, episode end and shard end.
        # Native delivery increments exclude the voided halftime service.
        finished = new & ctrl.active & completed
        if finished.any():
            chunks.append(np.column_stack((current[finished], ctrl.option[finished],
                                           goals[finished], np.full(finished.sum(), level))))
        if new.any():
            ids = np.flatnonzero(new)
            current[ids], _ = ctrl.begin(obs, ids, lambda x: rng.integers(len(options), size=len(x)))
            goals[ids] = 0
        obs, mask, _, done, info = env.step(ctrl.orders(obs, mask))
        goals += info["signals"][:, 0, SIGNALS.index("headed")]
        completed = info["signals"][:, 0, SIGNALS.index("deliveries")] > 0
        ctrl.active[done] = False
    if not chunks:
        raise ValueError("collect more steps to finish a service")
    return np.concatenate(chunks).astype(np.float32)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--count", type=int, default=64)
    p.add_argument("--steps", type=int, default=4096)
    p.add_argument("--threads", type=int, default=12)
    p.add_argument("--seed", type=int, default=1870000)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--fine", action="store_true", help="explore closer to the drop point")
    args = p.parse_args()
    options = FINE if args.fine else OPTIONS
    if (min(args.count, args.steps, args.threads) < 1 or args.seed < 0
            or args.seed + args.count * (args.steps + 1) * 4 > 2**32):
        p.error("invalid size or seed range")
    args.out.mkdir(parents=True, exist_ok=False)
    rows, reports = [], []
    start = perf_counter()
    for level in range(1, 5):
        seed = args.seed + (level - 1) * args.count * (args.steps + 1)
        begin = perf_counter()
        shard = collect(level, seed, args.count, args.steps, args.threads, options)
        dt = perf_counter() - begin
        rows.append(shard)
        reports.append(dict(level=level, seed=seed, seconds=dt, attempts=len(shard),
                            goals=int(shard[:, -2].sum()), env_steps=args.steps * args.count,
                            steps_per_second=args.steps * args.count / dt))
        print(reports[-1], flush=True)
    data = np.concatenate(rows)
    if not np.isfinite(data).all() or not np.isin(data[:, -2], [0, 1]).all():
        raise ValueError("invalid observations or header rewards")
    np.savez_compressed(args.out / "samples.npz", data=data, options=options)
    report = dict(fine=args.fine, threads=args.threads, count=args.count, steps=args.steps, levels=reports,
                  seconds=perf_counter() - start, env_steps=4 * args.count * args.steps)
    (args.out / "sampling.json").write_text(json.dumps(report, indent=2))
    print("rows", len(data), "seconds", report["seconds"])


if __name__ == "__main__":
    main()
