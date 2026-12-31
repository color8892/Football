"""Does the game choose what PyTorch chooses, and how fast (A202)?

    python check_live_pair.py WINGER.pt RECEIVER.pt PAIR.bin WINGER_DATA RECEIVER_DATA [--out REPORT.json]
"""
import argparse
import json
from pathlib import Path

import numpy as np

import football_sim
from export_pair import pack
from fit_winger import Receiver, Winger
from winger import players

# Practice starts put waiting players in a line. Which of two at the same depth comes first is up to
# the sorting, so such views are counted but not compared. Nobody stands like that in a match.
def in_line(obs):
    _, _, _, (mates, _, _), (rivals, _) = players(obs)
    same = lambda depth, k: (np.diff(np.sort(depth, 1)[:, :k + 1], axis=1) == 0).any(1)
    return same(mates[..., 1], 5) | same(rivals[:, 1:, 1], 6)


# Rounding differs between the two. A choice may differ only if both are worth the same.
CLOSE = 2e-5


def compare(pair, model, kind, obs):
    line = in_line(obs) if kind == "serve" else np.zeros(len(obs), bool)
    skipped, obs = int(line.sum()), obs[~line]
    want = model.values(obs)
    raw, taken, time = pair.choose(kind, obs.astype(np.float32).tobytes())
    got = np.frombuffer(raw, np.float32).reshape(want.shape)
    chosen, taken = model.choose(obs), np.array(taken)
    differ = np.flatnonzero(chosen != taken)
    first = 1 if kind == "serve" else 0
    # -1 is the usual play, the first column of a winger. The margin decides about it.
    gap = [abs(float(want[i, chosen[i] + first] - want[i, taken[i] + first])) for i in differ
           if min(chosen[i], taken[i]) >= 0]
    usual = [i for i in differ if min(chosen[i], taken[i]) < 0]
    gap += [abs(float(want[i, 1:].max() - want[i, 0] - model.margin)) for i in usual]
    ms = np.array(time) * 1000
    return dict(situations=len(obs), in_line=skipped, largest_error=float(np.abs(want - got).max()), other_choice=len(differ),
                largest_gap=max(gap, default=0.), ms=dict(zip(("p50", "p95", "p99", "max"),
                                                              map(float, [*np.percentile(ms, (50, 95, 99)), ms.max()]))))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("winger", "receiver", "pair", "winger_data", "receiver_data"):
        p.add_argument(name, type=Path)
    p.add_argument("--out", type=Path)
    p.add_argument("--rows", type=int, default=1500, help="situations of each start")
    args = p.parse_args()
    winger, receiver, raw = Winger(args.winger), Receiver(args.receiver), args.pair.read_bytes()
    if raw != pack(winger, receiver):
        raise SystemExit("the file was not made from these models")
    pair, report = football_sim.LivePair(raw), {}
    for kind, model, folder in (("serve", winger, args.winger_data), ("finish", receiver, args.receiver_data)):
        obs = np.concatenate([np.load(f)["obs"][:args.rows] for f in sorted(folder.glob("*.npz"))])
        report[kind] = compare(pair, model, kind, obs)
        print(kind, report[kind])
    if args.out:
        args.out.write_text(json.dumps(report, indent=2))
    if any(r["largest_error"] > CLOSE or r["largest_gap"] > 2 * CLOSE for r in report.values()):
        raise SystemExit("the game and PyTorch do not agree")


if __name__ == "__main__":
    main()
