"""Whole matches in which red defends crosses in another way than usual (A204). Both teams attack with the same models."""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
import os
from pathlib import Path

import numpy as np

from compare_winger import interval
from train_defence import play


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--winger", type=Path, required=True)
    p.add_argument("--receiver", type=Path, required=True)
    p.add_argument("--wall", type=int, default=60)
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--matches", type=int, required=True)
    p.add_argument("--workers", type=int, default=20)
    args = p.parse_args()
    os.environ["OMP_NUM_THREADS"] = "1"
    files = [str(args.winger), str(args.receiver)]
    jobs = [(files, None, args.seed + k, 2, 5400, wall) for wall in (0, args.wall) for k in range(0, args.matches, 2)]
    with ProcessPoolExecutor(args.workers) as run:
        usual, other = np.concatenate(list(run.map(play, jobs))).reshape(2, args.matches, 2)
    rng, diff = np.random.default_rng(204), other - usual
    for name, x in (("usual", usual), ("other", other)):
        won = np.sign(x @ [-1, 1])
        print(f"{name}: red conceded {x[:, 0].mean():.2f} scored {x[:, 1].mean():.2f} won, drawn, lost {[int((won == s).sum()) for s in (1, 0, -1)]}")
    gain = {k: interval(v, rng) for k, v in dict(conceded=diff[:, 0], scored=diff[:, 1], net=diff @ [-1, 1]).items()}
    for k, v in gain.items():
        print(f"  {k:9}" + "{:+.2f} [{:+.2f}, {:+.2f}]".format(*v))
    args.out.write_text(json.dumps(dict(wall=args.wall, seed=args.seed, usual=usual.tolist(), other=other.tolist(), gain=gain)))


if __name__ == "__main__":
    main()
