"""Whole matches with the trained winger and runner on both sides, in shards (A200).

    python collect_closed.py OUT --winger W.pt --receiver R.pt --steps 10000000 --seed 12600000

One decision (0.1 s) of one match is one step. Copies of a match, which try other
services and finishes from the same moment, are counted apart. Every shard is
written whole with its checksum. Running the same command again checks what is
there, repeats what is missing or damaged, and goes on to the wanted steps.
"""
import argparse
from concurrent.futures import FIRST_COMPLETED, ProcessPoolExecutor, wait
from concurrent.futures.process import BrokenProcessPool
import hashlib
import json
import os
from pathlib import Path
from time import perf_counter

import numpy as np

import football_sim
from football_env import BUILT_IN, TEAM, FootballEnv
from opponents import TRAINING, deal
from receiver import CHAIN, FINISHES, SERVICES, chains

VERSION = 1
STYLES = ("wide", "balanced", "press", "counter")
SEEDS = 100  # between two shards
RETRIES = 3


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def decide(model, obs, rng, explore, options):
    """The choice of the model, now and then another one. -1 is the usual play."""
    pick = np.array(model.choose(obs))
    other = rng.random(len(pick)) < explore
    pick[other] = rng.integers(0, options, int(other.sum()))
    return pick


def play(c, seed):
    """The matches of one shard: rows for the winger, rows for the runner, counts."""
    import torch
    from fit_winger import Receiver, Winger
    torch.set_num_threads(1)
    winger, runner = Winger(c["winger"]), Receiver(c["receiver"])
    rng, n = np.random.default_rng(seed + 1), c["matches"]
    blue, red = rng.choice(STYLES, 2)
    env = FootballEnv(n, seconds=c["seconds"], start="kickoff", blue=str(blue), red=str(red), both=True, seed=seed, threads=1,
                      composure=True, each=deal(TRAINING, n, seed + 2))
    obs, _ = env.reset()
    orders = np.tile(BUILT_IN, (n, 2, TEAM, 1)).astype(np.float32)
    playing, ready = np.ones(n, bool), np.zeros(n, int)
    had = np.full(n, -1)
    count = dict(steps=0, services=0, finishes=0, winger_copies=0, receiver_copies=0)
    serves, runs, step = [], [], 0
    while playing.any():
        who = np.array(env.sim.servers()[0])
        side, k = (who[:, 0] < 0).astype(int), who.max(1)
        lanes = np.flatnonzero(playing & (k >= 0))
        # Half of the wingers decide at once as in a match, the others a little later.
        for i in lanes[had[lanes] != side[lanes] * TEAM + k[lanes]]:
            had[i] = side[i] * TEAM + k[i]
            ready[i] = step + (rng.integers(1, 20) if rng.random() < .5 else 0)
        lanes = lanes[step >= ready[lanes]]
        if len(lanes):
            seen = obs[lanes, side[lanes], k[lanes]].astype(np.float32)
            mine = np.array([np.r_[-1, rng.choice(len(SERVICES), c["tries"], replace=False)] for _ in lanes])
            jobs = [(int(i), None if o < 0 else SERVICES[o]) for i, m in zip(lanes, mine) for o in m]
            out = chains(env, jobs, c["horizon"], runner).reshape(len(lanes), -1, len(CHAIN))
            serves.append((seen, mine.astype(np.int16), out.astype(np.float32)))
            count["winger_copies"] += len(jobs)
            # The runner learns from the service of the model and from random ones.
            jobs = [(int(i), SERVICES[s]) for i, o in zip(lanes, winger.choose(seen, forced=True))
                    for s in (o, *rng.integers(0, len(SERVICES), c["others"]))]
            trials = env.sim.begin(jobs, c["horizon"])
            on = np.flatnonzero(np.array(trials.runners()) >= 0)
            if len(on):
                view = np.frombuffer(trials.observe(), np.float32).reshape(len(jobs), -1)[on]
                ends = np.frombuffer(trials.finish([(int(i), f) for i in on for f in FINISHES]), np.float32)
                runs.append((view, ends.reshape(len(on), len(FINISHES), len(CHAIN))))
                count["receiver_copies"] += len(on) * len(FINISHES)
            choice = decide(winger, seen, rng, c["explore"], len(SERVICES))
            env.sim.serve([(int(i), int(side[i]), SERVICES[o]) for i, o in zip(lanes, choice) if o >= 0])
            count["services"] += int((choice >= 0).sum())
            ready[lanes] = step + 10
        had[k < 0] = -1
        who = np.array(env.sim.receivers())
        lanes, sides = np.nonzero((who >= 0) & playing[:, None])
        if len(lanes):
            choice = decide(runner, obs[lanes, sides, who[lanes, sides]].astype(np.float32), rng, c["explore"], len(FINISHES))
            env.sim.finish([(int(i), int(s), FINISHES[o]) for i, s, o in zip(lanes, sides, choice)])
            count["finishes"] += len(lanes)
        count["steps"] += int(playing.sum())
        obs, _, _, done, _ = env.step(orders)
        playing &= ~done
        step += 1
    rows = {}
    for name, keys, found in (("winger", ("obs", "option", "out"), serves), ("receiver", ("obs", "out"), runs)):
        if found:
            rows |= {f"{name}_{key}": np.concatenate(x) for key, x in zip(keys, zip(*found))}
    return rows, dict(count, winger_situations=sum(len(r[0]) for r in serves), receiver_situations=sum(len(r[0]) for r in runs))


def make(job):
    folder, c, k = job
    begin, seed = perf_counter(), c["seed"] + SEEDS * k
    rows, count = play(c, seed)
    path = Path(folder) / f"{k:05d}.npz"
    part = path.with_suffix(".part")
    with open(part, "wb") as f:
        np.savez_compressed(f, **rows)
        f.flush()
        os.fsync(f.fileno())
    note = dict(shard=k, seed=seed, config=c["id"], **count, seconds=perf_counter() - begin, sha256=digest(part))
    os.replace(part, path)
    # Last: without this note the shard does not count.
    part.write_text(json.dumps(note))
    os.replace(part, path.with_suffix(".json"))
    return note


def finished(folder, config):
    """Notes of the shards that are whole and belong to this run."""
    good = {}
    for path in sorted(Path(folder).glob("[0-9]*.json")):
        try:
            note = json.loads(path.read_text())
            if note["config"] == config and digest(path.with_suffix(".npz")) == note["sha256"]:
                good[note["shard"]] = note
        except (OSError, ValueError, KeyError):
            pass
    return good


def collect(folder, c, steps, workers, make=make):
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    keep = folder / "config.json"
    if keep.exists() and json.loads(keep.read_text()) != c:
        raise SystemExit(f"{folder} belongs to other settings, models or another build")
    keep.write_text(json.dumps(c, indent=2))
    good, begin = finished(folder, c["id"]), perf_counter()
    old, failed, tries = sum(n["steps"] for n in good.values()), {}, {}
    if good:
        print(f"{len(good)} shards are there, {old} steps", flush=True)
    pool, running, fresh = ProcessPoolExecutor(workers), {}, 0
    total = old

    def upcoming():
        k = 0
        while True:
            if k not in good and k not in running.values() and tries.get(k, 0) < RETRIES:
                return k
            k += 1

    try:
        while True:
            # Shards on their way count as an average one, so that few are made in vain.
            mean = total / len(good) if good else 0
            broken = False
            while len(running) < workers and total + mean * len(running) < steps:
                k = upcoming()
                try:
                    running[pool.submit(make, (str(folder), c, k))] = k
                except BrokenProcessPool:
                    # A worker died after the last results were read. This shard never started.
                    broken = True
                    break
            if not running and not broken:
                break
            for done in wait(running, return_when=FIRST_COMPLETED)[0] if running else ():
                k = running.pop(done)
                try:
                    good[k] = done.result()
                except Exception as e:  # noqa: BLE001 - any shard may be repeated
                    tries[k] = tries.get(k, 0) + 1
                    failed[k] = repr(e)
                    broken |= isinstance(e, BrokenProcessPool)
                    print(f"shard {k} failed {tries[k]} times: {e!r}", flush=True)
                    if len([1 for t in tries.values() if t >= RETRIES]) > 3:
                        raise SystemExit("too many shards fail")
                    continue
                total, fresh = total + good[k]["steps"], fresh + good[k]["steps"]
                took = perf_counter() - begin
                left = max(0, steps - total) * took / fresh
                (folder / "progress.json").write_text(json.dumps(dict(steps=total, wanted=steps, shards=len(good), seconds=took,
                                                                      left_seconds=left, failed=failed)))
                print(f"{total:>10} of {steps} steps, {len(good)} shards, {took / 60:.1f} min, about {left / 60:.0f} min left", flush=True)
            if broken:
                pool.shutdown(wait=False)
                pool, running = ProcessPoolExecutor(workers), {}
    finally:
        pool.shutdown(wait=True, cancel_futures=True)
    keys = [k for k in next(iter(good.values())) if k.endswith(("steps", "services", "finishes", "copies", "situations"))]
    report = dict(shards=len(good), failed=failed, **{k: sum(n[k] for n in good.values()) for k in keys},
                  core_seconds=sum(n["seconds"] for n in good.values()))
    (folder / "report.json").write_text(json.dumps(report, indent=2))
    return report


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("out", type=Path)
    p.add_argument("--winger", type=Path, required=True)
    p.add_argument("--receiver", type=Path, required=True)
    p.add_argument("--steps", type=int, required=True)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--workers", type=int, default=22)
    p.add_argument("--matches", type=int, default=2, help="of 90 minutes in a shard")
    p.add_argument("--seconds", type=int, default=5400)
    p.add_argument("--tries", type=int, default=12, help="services per situation, besides the usual play")
    p.add_argument("--others", type=int, default=1, help="random services per situation for the runner")
    p.add_argument("--explore", type=float, default=.25, help="share of random choices in the match itself")
    p.add_argument("--horizon", type=float, default=12.)
    args = p.parse_args()
    c = {k: getattr(args, k) for k in ("seed", "matches", "seconds", "tries", "others", "explore", "horizon")}
    c |= dict(version=VERSION, winger=str(args.winger), receiver=str(args.receiver), pool=list(TRAINING.values()),
              files={k: digest(f) for k, f in dict(winger=args.winger, receiver=args.receiver, game=football_sim.__file__).items()})
    c["id"] = hashlib.sha256(json.dumps(c, sort_keys=True).encode()).hexdigest()[:16]
    os.environ["OMP_NUM_THREADS"] = "1"
    print(json.dumps(collect(args.out, c, args.steps, args.workers), indent=2))


if __name__ == "__main__":
    main()
