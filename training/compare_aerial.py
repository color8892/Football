"""Paired evaluation of the A191 reads of contested crosses.

The question is asked with the defenders held fixed. A runner that only beats
the old markers proves little, so the main comparison uses the new ones on
both sides: 29 (all recommended parts) against 16 (new defenders only).
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
from types import SimpleNamespace

import numpy as np

import football_sim
from evaluate_headers import run

LEVELS = ("header-3", "header-4")
# (name, engine flag, scripted A187 option, "a187" for the trained scorer, or None)
VARIANTS = {"a155": (0, None), "attack_only": (13, None), "defend_only": (16, None),
            "full": (29, None), "no_body": (25, None), "no_takeoff": (21, None),
            "with_runs": (31, None), "keeper": (61, None), "shared": (125, None),
            "defend_shared": (80, None), "trunk": (189, None), "angle": (317, None), "placed": (829, None), "relay": (1341, None),
            "option67": (0, 67), "option67_defended": (16, 67),
            "a187": (0, "a187"), "a187_defended": (16, "a187")}
PRIMARY = ("full", "defend_only")
PAIRS = (PRIMARY, ("full", "a155"), ("attack_only", "a155"), ("defend_only", "a155"),
         ("full", "no_body"), ("full", "no_takeoff"), ("with_runs", "full"),
         ("defend_only", "option67_defended"), ("keeper", "full"), ("shared", "keeper"),
         ("shared", "defend_shared"), ("keeper", "defend_only"),
         ("trunk", "keeper"), ("angle", "keeper"), ("placed", "keeper"),
         ("relay", "angle"), ("angle", "a155"), ("angle", "option67"), ("angle", "option67_defended"),
         ("angle", "a187"), ("angle", "a187_defended"))
# Used while choosing the parameters, or published with earlier results.
SPENT = ((7100000, 7300000), (7600000, 8001000), (8200000, 8202000), (8300000, 8301000), (8600000, 8602000),
         (8800000, 8802000), (8900000, 8902000), (8950000, 8952000))


def counts(name, level, args):
    ai, option = VARIANTS[name]
    controller = None
    if option is not None:
        from rank_crosses import handler
        choose = lambda x: np.full(len(x), option)
        if option == "a187":
            from cross_learner import Selector
            choose = Selector([args.a187]).choose
        controller = handler(args.count, choose)
    cfg = SimpleNamespace(count=args.count, seed=args.seed, threads=args.threads, device="cpu",
                          only=list(range(1, 11)), seconds=args.seconds, aerial_ai=ai)
    rows, _ = run(cfg, level, None, controller=controller)
    return np.array([[r["headed_goals"], r["attempts"]] for r in rows])


def interval(a, b, draws=5000):
    """Resample whole seeds, keeping both levels and all tries of a seed together."""
    idx = np.random.default_rng(191).integers(a.shape[1], size=(draws, a.shape[1]))

    def rates(x):
        t = np.stack([x[:, i].sum(1) for i in idx])
        return t[..., 0] / t[..., 1]
    d = rates(a) - rates(b)
    point = a.sum(1)[:, 0] / a.sum(1)[:, 1] - b.sum(1)[:, 0] / b.sum(1)[:, 1]
    q = lambda x: np.quantile(x, [.025, .975]).tolist()
    return dict(levels={l: dict(delta=float(point[k]), ci95=q(d[:, k])) for k, l in enumerate(LEVELS)},
                mean=dict(delta=float(point.mean()), ci95=q(d.mean(1))))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--seed", type=int, default=8960000)
    p.add_argument("--count", type=int, default=960)
    p.add_argument("--seconds", type=int, default=20)
    p.add_argument("--threads", type=int, default=5)
    p.add_argument("--jobs", type=int, default=4)
    p.add_argument("--a187", type=Path, default=Path("target/a187/colab/ranking/best.pt"), help="trained scorer")
    p.add_argument("--only", help="comma separated variants, to include the pair they need")
    args = p.parse_args()
    if min(args.count, args.threads, args.jobs) < 1 or args.count > 5000:
        p.error("invalid size")
    # Finished pitches restart by themselves with seed + count.
    if any(args.seed < hi and args.seed + 2 * args.count > lo for lo, hi in SPENT):
        p.error("these seeds were already used for tuning or earlier tests")
    names = args.only.split(",") if args.only else [
        n for n, (_, o) in VARIANTS.items() if o != "a187" or args.a187.exists()]
    with ThreadPoolExecutor(args.jobs) as pool:
        jobs = {(n, l): pool.submit(counts, n, l, args) for n in names for l in LEVELS}
        data = {n: np.stack([jobs[n, l].result() for l in LEVELS]) for n in names}
    report = dict(config=dict(seed=args.seed, count=args.count, seconds=args.seconds),
                  extension=hashlib.sha256(Path(football_sim.__file__).read_bytes()).hexdigest(),
                  primary=PRIMARY, variants={}, pairs={})
    for n, x in data.items():
        t = x.sum(1)
        report["variants"][n] = {l: dict(goals=int(g), services=int(s), rate=g / s)
                                 for l, (g, s) in zip(LEVELS, t)}
        print(f"{n:18}", *(f"{g}/{s} {100 * g / s:.2f}%" for g, s in t))
    for a, b in PAIRS:
        if a in data and b in data:
            r = report["pairs"][f"{a} - {b}"] = interval(data[a], data[b])
            print(f"{a} - {b}:", *(f"{100 * v['delta']:+.2f} [{100 * v['ci95'][0]:+.2f}, {100 * v['ci95'][1]:+.2f}]"
                                   for v in (*r["levels"].values(), r["mean"])))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
