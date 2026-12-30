"""A194. The same moment of a real match, played on with other choices.

`targets` starts from every header at goal and changes only where it is
meant to go. `options` starts from every cross and changes `aerial_ai`.
The aim error, shots on target, touches by the goalkeeper and goals are
counted separately. The goalkeeper is the same in every branch.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
from functools import partial
import json
from pathlib import Path
import sys

import numpy as np

import football_sim

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))
from accept_a139 import STYLES  # noqa: E402

# Across from the attacker's left to right post, and height at the line (m).
TARGETS = {"usual": None, "left corner": (-1, 1.), "left": (-.7, 1.), "centre": (0, 1.), "right": (.7, 1.),
           "right corner": (1, 1.), "left down": (-.7, .2), "right down": (.7, .2),
           "left high": (-.7, 1.8), "right high": (.7, 1.8)}
POST, BAR = 3.66, 2.44


def events(job, option=61, flags=(), seconds=5400):
    seed, blue, red, start = job
    text = football_sim.header_branches(list(TARGETS.values()), seconds=seconds, blue=blue, red=red, seed=seed,
                                        aerial_ai=option, start=start, follow=5. if flags else 3., flags=list(flags))
    return [dict(e, seed=seed) for e in json.loads(text)]


def aimed(event, header):
    """The aim error across (degrees), for headers meant for the goal."""
    t = header["target"]
    if t is None or abs(t[2] * event["dir"] - event["goal_z"]) > .1:
        return None
    way, out = np.subtract(t, header["ball"]), header["after"]
    d = event["dir"]
    error = np.degrees(np.arctan2(out[0], out[2] * d) - np.arctan2(way[0], way[2] * d))
    return float(abs((error + 180) % 360 - 180))


def table(found, names, whole=False):
    """One row per choice. With `whole`, crosses without a header count too."""
    if not whole:
        found = [e for e in found if (h := e["branches"][0]["header"]) and aimed(e, h) is not None]
    out = {}
    for k, name in enumerate(names):
        error, on, keeper, headed, goals = [], 0, 0, 0, 0
        for e in found:
            b = e["branches"][k]
            goals += b["goal"]
            h = b["header"]
            if h is None:
                continue
            headed += 1
            if (a := aimed(e, h)) is not None:
                error.append(a)
            on += h["line"] is not None and abs(h["line"][0]) < POST and h["line"][1] < BAR
            keeper += b["next"] is not None and b["next"][0] == (11 if e["player"] < 11 else 0)
        out[name] = dict(situations=len(found), headed=headed, aim_error_deg=float(np.median(error)) if error else None,
                         on_target=on, keeper_touch=keeper, goals=goals)
    return out


def interval(found, k, draws=5000):
    """Goals per hundred situations against the first choice, by seed."""
    seeds, at = np.unique([e["seed"] for e in found], return_inverse=True)
    d = np.bincount(at, [100. * (e["branches"][k]["goal"] - e["branches"][0]["goal"]) for e in found])
    n = np.bincount(at)
    idx = np.random.default_rng(194).integers(len(seeds), size=(draws, len(seeds)))
    return dict(delta=float(d.sum() / n.sum()),
                ci95=np.quantile(d[idx].sum(1) / n[idx].sum(1), [.025, .975]).tolist())


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("mode", choices=("targets", "options"))
    p.add_argument("out", type=Path)
    p.add_argument("--options", default="61,317,573,829", help="aerial_ai values. The first one plays the matches")
    p.add_argument("--seed", type=int, default=20400)
    p.add_argument("--count", type=int, default=4, help="seeds, ten matches each")
    p.add_argument("--workers", type=int, default=20)
    args = p.parse_args()
    options = [int(x) for x in args.options.split(",")]
    whole = args.mode == "options"
    jobs = [(args.seed + s, b, r, None) for s in range(args.count) for b, r in STYLES]
    with ProcessPoolExecutor(args.workers) as pool:
        found = [e for g in pool.map(partial(events, option=options[0], flags=options if whole else ()), jobs)
                 for e in g]
    rows = table(found, options if whole else list(TARGETS), whole)
    kept = found if whole else [e for e in found if len(e["branches"]) > 1]
    for k, r in enumerate(rows.values()):
        r["goals_per_hundred"] = interval(kept, k)
    for name, r in rows.items():
        d = r["goals_per_hundred"]
        error = "   -" if r["aim_error_deg"] is None else f"{r['aim_error_deg']:4.0f}"
        print(f"{name!s:13} n {r['situations']:5}  headed {r['headed']:5}  error {error}  on target {r['on_target']:4}"
              f"  keeper {r['keeper_touch']:4}  goals {r['goals']:4}  {d['delta']:+.2f} [{d['ci95'][0]:+.2f}, {d['ci95'][1]:+.2f}]")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(dict(mode=args.mode, seed=args.seed, seeds=args.count, option=options[0], rows=rows),
                                   indent=2))


if __name__ == "__main__":
    main()
