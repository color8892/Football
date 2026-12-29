"""A192. The same services and runs, only the header target changes.

Direction is measured on the first header of each match, where every variant
still shares its history. Goals are counted over whole practice matches.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
from pathlib import Path
from types import SimpleNamespace

import numpy as np

import football_sim
from evaluate_headers import run
from football_env import ACTION, AERIAL_AI, TEAM

AIMS = {"usual": None, "left": (-1, 0), "centre": (0, 0), "right": (1, 0),
        "low": (0, -1), "high": (0, 1)}


def orders(aim, lead=()):
    out = np.zeros((*lead, TEAM, ACTION + 3), np.float32)
    if aim:
        out[..., ACTION:] = (1, *aim)
    return out


def first_header(job):
    """Direction of the first header by the intended receiver, or None."""
    name, level, seed, ai = job
    order = orders(AIMS[name]).tobytes()
    text = football_sim.record(lambda *_: order, seconds=6, start=level, blue="balanced",
                               red="balanced", seed=seed, aerial_ai=ai, assist=True, aim=True)
    game = json.loads(text)["outcome"]
    service = next(iter(game.get("services", [])), None)
    if service is None:
        return name, level, seed, None
    contacts = [c for c in game["contacts"] if c["tick"] > service["tick"] + 3]
    if not contacts or contacts[0]["action"] != "header" or contacts[0]["player"] != service["receiver"]:
        return name, level, seed, None
    c = contacts[0]
    # Blue attacks negative z in the first half, so its right is negative x.
    x, z = -c["after"][0], -c["after"][2]
    out = dict(tick=c["tick"], head=c["center"], side=float(np.degrees(np.arctan2(x, z))),
               lift=float(np.degrees(np.arctan2(c["after"][1], np.hypot(x, z)))),
               speed=float(np.linalg.norm(c["after"])))
    return name, level, seed, out


def goals(job):
    """Goals and attempts as in the official evaluation."""
    name, level, seed, count, threads, ai = job
    order = orders(AIMS[name], (count, 1))
    cfg = SimpleNamespace(count=count, seed=seed, threads=threads, device="cpu", seconds=20,
                          only=list(range(1, 11)), aerial_ai=ai,
                          env=dict(assist=True, aim=True))
    rows, _ = run(cfg, level, None, controller=lambda *_: order)
    return name, level, np.array([[r["headed_goals"], r["attempts"]] for r in rows])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--seed", type=int, default=8030000)
    p.add_argument("--count", type=int, default=480)
    p.add_argument("--levels", default="header-1,header-3,header-4")
    p.add_argument("--aerial-ai", type=int, default=AERIAL_AI)
    p.add_argument("--workers", type=int, default=20)
    args = p.parse_args()
    levels = args.levels.split(",")
    with ProcessPoolExecutor(args.workers) as pool:
        rows = list(pool.map(first_header, [(n, l, args.seed + s, args.aerial_ai) for l in levels for n in AIMS
                                            for s in range(args.count)], chunksize=16))
    with ProcessPoolExecutor(max(1, args.workers // 4)) as pool:
        counted = list(pool.map(goals, [(n, l, args.seed, args.count, 4, args.aerial_ai) for l in levels for n in AIMS]))
    report = {}
    for level in levels:
        hit = {n: {s: r for m, l, s, r in rows if m == n and l == level and r} for n in AIMS}
        same = set.intersection(*(set(h) for h in hit.values()))
        entry = report[level] = dict(services=args.count, compared=len(same), aims={})
        for n in AIMS:
            side, lift, speed = (np.array([hit[n][s][k] for s in sorted(same)]) for k in ("side", "lift", "speed"))
            moved = np.array([np.linalg.norm(np.subtract(hit[n][s]["head"], hit["usual"][s]["head"]))
                              for s in sorted(same)])
            total = next(t for m, l, t in counted if (m, l) == (n, level)).sum(0)
            entry["aims"][n] = dict(headers=len(hit[n]), side_deg=float(side.mean()), side_sd=float(side.std()),
                                    lift_deg=float(lift.mean()), speed=float(speed.mean()),
                                    head_moved_m=float(np.median(moved)),
                                    goals=int(total[0]), attempts=int(total[1]))
        a = entry["aims"]
        print(f"{level}: {len(same)} services headed under every aim")
        for n, r in a.items():
            print(f"  {n:7} side {r['side_deg']:+6.1f} sd {r['side_sd']:4.1f}  lift {r['lift_deg']:+6.1f}"
                  f"  speed {r['speed']:4.1f}  head {r['head_moved_m']:.3f} m"
                  f"  goals {r['goals']}/{r['attempts']} {100 * r['goals'] / r['attempts']:.2f}%")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
