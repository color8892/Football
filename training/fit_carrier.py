"""Learn which way to lead the ball from `lead_ceiling.py` rows (A205).

    python fit_carrier.py TRAIN.npz FRESH.npz OUT

Five models, each blind to a fifth of the matches. Their gain on the matches
they did not see, and that of all five together on fresh matches, is printed.
"""
import argparse
import json
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
import torch

from carrier import NAMES, VERSION, Carrier, Net, decide, see, ways
from lead_ceiling import worths

FOLDS, EPOCHS, MARGIN = 5, 80, 0.
CAP = .15  # a goal in one copy is mostly luck and would drown everything else


def learn(x, c, y, seed, epochs):
    torch.manual_seed(seed)
    net = Net(x.shape[1])
    opt = torch.optim.AdamW(net.parameters(), 1e-3, weight_decay=.05)
    plan = torch.optim.lr_scheduler.CosineAnnealingLR(opt, epochs)
    for _ in range(epochs):
        for ids in torch.randperm(len(x)).split(256):
            loss = (net(x[ids], c[ids]) - y[ids]).square().mean()
            opt.zero_grad()
            loss.backward()
            opt.step()
        plan.step()
    return net.eval()


def load(path):
    d = np.load(path)
    x, side = see(d["obs"], d["idea"])
    return x, ways(side), worths(d["out"], d["table"]), np.unique(d["block"], return_inverse=True)[1], d


def folds(group):
    return np.random.default_rng(205).permutation(group.max() + 1)[group] % FOLDS


def fit(job):
    data, k = job
    torch.set_num_threads(1)
    x, c, value, group, _ = load(data)
    mean = value.clip(-CAP, CAP).mean(2)
    y, seen, tensor = mean - mean.mean(1, keepdims=True), folds(group) != k, lambda v: torch.from_numpy(np.asarray(v, np.float32))
    net = learn(tensor(x[seen]), tensor(c[seen]), tensor((y / y.std())[seen]), k, EPOCHS)
    with torch.no_grad():
        return net.state_dict(), net(tensor(x[~seen]), tensor(c[~seen])).numpy()


def gain(a, group):
    rng, size = np.random.default_rng(1), np.bincount(group)
    ids = rng.integers(0, len(size), (5000, len(size)))
    draws = np.bincount(group, a)[ids].sum(1) / size[ids].sum(1)
    return [float(a.mean()), *np.quantile(draws, [.025, .975]).tolist()]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("data", type=Path)
    p.add_argument("fresh", type=Path)
    p.add_argument("out", type=Path)
    args = p.parse_args()
    with ProcessPoolExecutor(FOLDS) as run:
        nets, own = zip(*run.map(fit, [(args.data, k) for k in range(FOLDS)]))
    args.out.mkdir(parents=True, exist_ok=True)
    torch.save(dict(version=VERSION, options=NAMES, seen=nets[0]["net.0.weight"].shape[1] - 4, margin=MARGIN, nets=list(nets)), args.out / "carrier.pt")
    report = {}
    for name, path in (("unseen fifth", args.data), ("fresh matches", args.fresh)):
        *_, value, group, d = load(path)
        row, mean = np.arange(len(value)), value.mean(2)
        if path is args.data:
            guess, fold = np.zeros(mean.shape), folds(group)
            for k in range(FOLDS):
                guess[fold == k] = own[k]
            choice = decide(guess, MARGIN)
        else:
            choice = Carrier(args.out / "carrier.pt").choose(d["obs"], d["idea"])
        report[name] = dict(situations=len(value), builtin=float(mean[:, 0].mean()), model=gain(mean[row, choice] - mean[:, 0], group),
                            sprint=gain(mean[:, NAMES.index("+0 sprint")] - mean[:, 0], group),
                            picks=dict(zip(NAMES, np.bincount(choice, minlength=len(NAMES)).tolist())))
        print(name, json.dumps(report[name]))
    (args.out / "fit.json").write_text(json.dumps(report, indent=1))


if __name__ == "__main__":
    main()
