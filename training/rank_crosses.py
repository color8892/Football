"""Choose on validation matches, then evaluate the frozen receiver on new seeds."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
from types import SimpleNamespace

import numpy as np
import torch

from cross_bundle import GRID
from cross_learner import Selector
from cross_options import Approach, releases
from evaluate_headers import LEVELS, run, summarize


def handler(count, choose):
    ctrl = Approach(count, GRID)

    def orders(obs, mask):
        lanes = np.flatnonzero(releases(obs))
        if len(lanes):
            ctrl.begin(obs, lanes, choose)
        return ctrl.orders(obs, mask)
    return orders


def evaluate(config, baseline, choose):
    result, overall = {}, []
    for name in LEVELS:
        reference, physical = baseline[name]
        rows, sample = run(config, name, None, controller=handler(config.count, choose))
        pairs = [dict(seed=config.seed + idx, builtin=a, policy=b)
                 for idx, (a, b) in enumerate(zip(reference, rows, strict=True))]
        result[name] = dict(**summarize(pairs), episodes=pairs,
                            physical_sample=dict(builtin=physical, policy=sample))
        overall.extend(pairs)
    rates = [level["policy"]["headed_goals_per_attempt"] for level in result.values()]
    # Give a goalkeeper, one marker and a crowded box equal importance.
    return dict(levels=result, overall=summarize(overall), score=float(np.mean(rates[1:])))


def fixed_option(dataset):
    # Non-neural comparison chosen from training outcomes, without validation labels.
    difficult = dataset[dataset[:, -1] >= 2]
    index = difficult[:, 15].astype(int)
    goals = np.bincount(index, weights=difficult[:, 16], minlength=len(GRID))
    seen = np.bincount(index, minlength=len(GRID))
    return int(np.argmax((goals + 1) / (seen + 20)))


def select_best(metrics):
    # Explicit tie break independent of execution order.
    return min(metrics, key=lambda k: (-metrics[k]["score"], k))


def config(seed, count, threads, seconds):
    return SimpleNamespace(count=count, seed=seed, threads=threads, device="cpu",
                           only=list(range(1, 11)), seconds=seconds)


def baseline(cfg):
    return {name: run(cfg, name, None) for name in LEVELS}


def describe(name, report):
    print(name, [v["policy"]["headed_goals"] for v in report["levels"].values()],
          "marked score", round(report["score"], 4), flush=True)


def save(path, result):
    path.write_text(json.dumps(result, indent=2, allow_nan=False))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("--source", choices=("cpu", "colab"), default="colab")
    p.add_argument("--threads", type=int, default=8)
    p.add_argument("--count", type=int, default=24, help="test uses twice this many seeds")
    p.add_argument("--seconds", type=int, default=20)
    args = p.parse_args()
    if min(args.threads, args.count) < 1 or args.count > 1000 or not 4 <= args.seconds <= 300:
        p.error("invalid evaluation size")
    torch.set_num_threads(1)
    root = args.root
    validation = config(7100000, args.count, args.threads, args.seconds)
    test = config(7200000, args.count * 2, args.threads, args.seconds)
    metadata = json.loads((root / "dataset.json").read_text())
    for cfg in (validation, test):
        if any(cfg.seed < hi and cfg.seed + cfg.count > lo for lo, hi in metadata["intervals"]):
            raise ValueError("training/evaluation seeds overlap")
    with np.load(root / "cross.npz", allow_pickle=False) as z:
        fixed = fixed_option(z["data"])
    src = root / args.source
    fit = json.loads((src / "fit.json").read_text())
    if fit["sha256"] != hashlib.sha256((root / "cross.npz").read_bytes()).hexdigest():
        raise ValueError("unexpected dataset")
    paths = {}
    for item in fit["runs"]:
        path = src / f"model-{int(item['seed'])}.pt"
        if item["sha256"] != hashlib.sha256(path.read_bytes()).hexdigest():
            raise ValueError("invalid weights")
        paths[path.stem] = path
    model = Selector(list(paths.values()))
    if not np.array_equal(model.choices[:, :4].numpy(), GRID):
        raise ValueError("unsupported grid")
    dest = src / "ranking"
    dest.mkdir()
    reference = baseline(validation)
    reports = {}
    for name, path in paths.items():
        reports[name] = evaluate(validation, reference, Selector([path]).choose)
        describe(name, reports[name])
    winner = select_best(reports)
    shutil.copyfile(paths[winner], dest / "best.pt")
    save(dest / "validation.json", dict(config=vars(validation), candidates=reports,
                                        winner=winner, fixed=fixed))
    # Only the selected checkpoint is allowed to see this second seed range.
    reference = baseline(test)
    chosen = evaluate(test, reference, Selector([dest / "best.pt"]).choose)
    constant = evaluate(test, reference, lambda x: np.full(len(x), fixed))
    describe("frozen " + winner, chosen)
    describe("fixed " + str(fixed), constant)
    save(dest / "test.json", dict(config=vars(test), winner=winner, fixed=fixed,
                                   learned=chosen, constant=constant))


if __name__ == "__main__":
    main()
