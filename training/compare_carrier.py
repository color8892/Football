"""Whole matches in which one team leads the ball by the model, against the same matches without it (A205).

The game itself takes the decisions, as in a live match. Each team has the
model in turn. With `--winger` and `--receiver` both teams cross by those.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
import os
from pathlib import Path

import numpy as np

import football_sim
from compare_winger import interval
from football_env import BUILT_IN, TEAM, FootballEnv
from opponents import BASE
from receiver import FINISHES, SERVICES
from train_defence import models


def play(job):
    """Final score of matches in which this side (or nobody, None) has the model."""
    model, files, side, seed, count, seconds = job
    crossing = models(files) if files else None
    blue, red = np.random.default_rng(seed + 1).choice(("wide", "balanced", "press", "counter"), 2)
    env = FootballEnv(count, seconds=seconds, start="kickoff", blue=str(blue), red=str(red), both=True, seed=seed, threads=1,
                      composure=True, aerial_ai=BASE, square_up=True)
    if side is not None:
        env.sim.lead_by(football_sim.LiveCarrier(Path(model).read_bytes()), [(i, side) for i in range(count)])
    obs, _ = env.reset()
    orders = np.tile(BUILT_IN, (count, 2, TEAM, 1)).astype(np.float32)
    playing, score = np.ones(count, bool), np.zeros((count, 2))
    while playing.any():
        if crossing:
            for model, who, options, order in zip(crossing, (env.sim.servers()[0], env.sim.receivers()), (SERVICES, FINISHES), (env.sim.serve, env.sim.finish)):
                who = np.array(who)
                lanes, sides = np.nonzero((who >= 0) & playing[:, None])
                if len(lanes):
                    choice = model.choose(obs[lanes, sides, who[lanes, sides]])
                    order([(int(i), int(s), options[o]) for i, s, o in zip(lanes, sides, choice) if o >= 0])
        obs, _, _, done, info = env.step(orders)
        score[playing] = info["score"][playing]
        playing &= ~done
    return score


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("model", type=Path, help="from export_carrier.py")
    p.add_argument("out", type=Path)
    p.add_argument("--winger", type=Path)
    p.add_argument("--receiver", type=Path)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--matches", type=int, required=True)
    p.add_argument("--seconds", type=int, default=5400)
    p.add_argument("--workers", type=int, default=22)
    args = p.parse_args()
    os.environ["OMP_NUM_THREADS"] = "1"
    files = [str(args.winger), str(args.receiver)] if args.winger else None
    jobs = [(str(args.model), files, side, args.seed + k, 2, args.seconds) for side in (None, 0, 1) for k in range(0, args.matches, 2)]
    with ProcessPoolExecutor(args.workers) as run:
        usual, blue, red = np.concatenate(list(run.map(play, jobs))).reshape(3, args.matches, 2)
    # Seen from the team with the model, the mean of both turns of a match.
    rng, led = np.random.default_rng(205), np.stack([blue, red[:, ::-1]])
    diff = (led - np.stack([usual, usual[:, ::-1]])).mean(0)
    results = {}
    for name, x in (("without", np.stack([usual, usual[:, ::-1]])), ("with", led)):
        sign = np.sign(x[..., 0] - x[..., 1])
        results[name] = dict(scored=float(x[..., 0].mean()), conceded=float(x[..., 1].mean()), won_drawn_lost=[int((sign == s).sum()) for s in (1, 0, -1)])
        print(name, results[name])
    gain = {k: interval(v, rng) for k, v in dict(scored=diff[:, 0], conceded=diff[:, 1], net=diff[:, 0] - diff[:, 1]).items()}
    for k, v in gain.items():
        print(f"  {k:9}" + "{:+.2f} [{:+.2f}, {:+.2f}]".format(*v))
    args.out.write_text(json.dumps(dict(seed=args.seed, usual=usual.tolist(), blue=blue.tolist(), red=red.tolist(), results=results, gain=gain)))


if __name__ == "__main__":
    main()
