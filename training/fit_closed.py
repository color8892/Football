"""Train winger and runner on the shards of whole matches (A200).

    python fit_closed.py RUN --old A199_RUN --base-winger W.pt --base-receiver R.pt

RUN holds train/ and val/. `new` learns from those matches alone, `mixed` also from
the practice data of A199. What a model is worth is measured on validation matches:
the points its favourite among the tried choices really brought.
"""
import argparse
import json
from pathlib import Path
from time import perf_counter

import numpy as np
import torch

from collect_closed import digest, finished
from collect_winger import STARTS
from compare_winger import interval
from fit_winger import OPTIONS, VERSION, Receiver, Winger, fit, targets, worth
from receiver import CHAIN, USUAL, feel, results, wishes
from winger import OUTCOMES, choices, state

SEEDS = (200, 201, 202)
DATA = ("new", "mixed")


def shards(folder, side):
    """Rows of all shards, with the shard each row came from."""
    notes = finished(folder, json.loads((folder / "config.json").read_text())["id"])
    parts, group = [], []
    for k in sorted(notes):
        with np.load(folder / f"{k:05d}.npz") as d:
            if f"{side}_obs" in d:
                parts.append({key: d[f"{side}_{key}"] for key in (("obs", "option", "out") if side == "winger" else ("obs", "out"))})
                group.append(np.full(len(parts[-1]["obs"]), k))
    return {k: np.concatenate([p[k] for p in parts]) for k in parts[0]}, np.concatenate(group)


def practice(folder, side, tries):
    """The data of A199, cut into rows with as many choices as the new ones."""
    rows = []
    for start in STARTS:
        with np.load(folder / f"{start}.npz") as d:
            obs, out = d["obs"], d["out"]
            if side == "receiver":
                rows.append(dict(obs=obs, out=out))
                continue
            option, half = d["option"], tries - 1
            for k in range(1, option.shape[1] - half + 1, half):
                at = np.r_[0, k:k + half]
                rows.append(dict(obs=obs, option=option[:, at], out=out[:, at]))
    return {k: np.concatenate([r[k] for r in rows]) for k in rows[0]}


def tensors(d):
    if "option" in d:
        every = choices(d["obs"], (None, *OPTIONS))
        x = state(d["obs"]), np.take_along_axis(every, d["option"][..., None].astype(int) + 1, 1), targets(d["out"][..., :len(OUTCOMES)])
    else:
        x = feel(d["obs"]), wishes(d["obs"]), results(d["out"])
    return [torch.from_numpy(v) for v in x]


def value(nets, val, out):
    """Points for less points against, of the usual play and of the favourite choice, per situation."""
    with torch.inference_mode():
        v = worth(torch.stack([n(val[0], val[1]).sigmoid() for n in nets]).mean(0)).numpy()
    net = out[..., CHAIN.index("points")] - out[..., CHAIN.index("conceded")]
    return net[np.arange(len(v)), v.argmax(1)]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("run", type=Path)
    p.add_argument("--old", type=Path, required=True)
    p.add_argument("--base-winger", type=Path, required=True)
    p.add_argument("--base-receiver", type=Path, required=True)
    p.add_argument("--seeds", type=int, nargs="+", default=SEEDS, help="of the networks")
    p.add_argument("--epochs", type=int, default=30)
    p.add_argument("--threads", type=int, default=16)
    args = p.parse_args()
    torch.set_num_threads(args.threads)
    report, rng = {}, np.random.default_rng(200)
    for side, kind, base in (("winger", Winger, args.base_winger), ("receiver", Receiver, args.base_receiver)):
        begin = perf_counter()
        fresh, _ = shards(args.run / "train", side)
        held, group = shards(args.run / "val", side)
        val, usual = tensors(held), 0 if side == "winger" else USUAL
        old = practice(args.old / side / "train", side, held["out"].shape[1])
        first = held["out"][:, usual]
        first = first[:, CHAIN.index("points")] - first[:, CHAIN.index("conceded")]
        mean = lambda x: np.array([x[group == g].mean() for g in np.unique(group)])
        worths = dict(before=value(kind(base).nets, val, held["out"]))
        report[side] = dict(situations=dict(new=len(fresh["obs"]), old=len(old["obs"]), val=len(held["obs"])), usual=float(first.mean()))
        for name in DATA:
            train = tensors(fresh if name == "new" else {k: np.concatenate([fresh[k], old[k]]) for k in fresh})
            nets, runs = zip(*(fit([*train, None], [*val, None], s, args.epochs) for s in args.seeds))
            worths[name] = value(nets, val, held["out"])
            path = args.run / f"{side}-{name}.pt"
            shape, options = kind.kind
            torch.save(dict(version=VERSION, shape=[*shape[:2], train[2].shape[-1]], options=[list(o) for o in options], margin=0.,
                            nets=[n.state_dict() for n in nets]), path)
            report[side][name] = dict(sha256=digest(path), loss=[r["loss"] for r in runs], best_epoch=[r["best_epoch"] for r in runs])
        gains = {n: dict(value=float(w.mean()), over_before=interval(mean(w) - mean(worths["before"]), rng)) for n, w in worths.items()}
        best = max(DATA, key=lambda n: gains[n]["value"])
        report[side] |= dict(value=gains, chosen=best, seconds=perf_counter() - begin)
        (args.run / f"{side}.pt").write_bytes((args.run / f"{side}-{best}.pt").read_bytes())
        print(side, json.dumps(report[side], indent=1), flush=True)
    (args.run / "fit.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
