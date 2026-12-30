"""A193. What a header does to the ball, by contact zone and by timing.

Energy is judged in the frame of the moving forehead. There the head only
receives the ball, so its kinetic energy, spin included, cannot grow.
"""
import argparse
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
import json
from pathlib import Path

import numpy as np

import football_sim
from football_env import ACTION, AERIAL_AI, POWERS, TEAM

MASS, R = 0.43, 0.11
INERTIA = 2 / 3 * MASS * R * R
ON_TIME = 0.025


def headers(job):
    level, seed, power, ai = job
    order = np.zeros((TEAM, ACTION), np.float32)
    order[:, 6] = POWERS.index(power)
    text = football_sim.record(lambda *_: order.tobytes(), seconds=20, start=level, seed=seed,
                               blue="balanced", red="balanced", aerial_ai=ai, assist=True)
    rows = []
    for c in json.loads(text)["outcome"]["contacts"]:
        h = c.get("heading")
        if c["action"] != "header" or c["player"] >= TEAM or not h or "impact" not in h:
            continue
        i = h["impact"]
        before, after, skin = (np.array(x) for x in (c["before"], c["after"], i["skin"]))
        w0, w1 = np.array(i["spin_before"]), np.array(i["spin_after"])

        def energy(v, w):
            return .5 * MASS * (v - skin) @ (v - skin) + .5 * INERTIA * w @ w
        turn = before @ after / max(np.linalg.norm(before) * np.linalg.norm(after), 1e-6)
        late = i.get("late_s")
        rows.append(dict(
            level=level, seed=seed, tick=c["tick"], zone=h["zone"], technique=h["technique"],
            timing="unplanned" if late is None else "early" if late < -ON_TIME
            else "late" if late > ON_TIME else "on time",
            speed_in=float(np.linalg.norm(before)), speed_out=float(np.linalg.norm(after)),
            head=float(np.linalg.norm(skin)), turn_deg=float(np.degrees(np.arccos(np.clip(turn, -1, 1)))),
            spin_in=float(np.linalg.norm(w0)), spin_out=float(np.linalg.norm(w1)),
            balance=c["execution"]["balance"], energy=float(energy(after, w1) / energy(before, w0))))
    return rows


def table(rows, key):
    groups = defaultdict(list)
    for r in rows:
        groups[r[key]].append(r)
    out = {}
    for name, g in sorted(groups.items(), key=lambda x: -len(x[1])):
        out[name] = dict(count=len(g), energy_max=max(r["energy"] for r in g),
                         **{k: float(np.mean([r[k] for r in g])) for k in (
                             "speed_in", "speed_out", "head", "turn_deg", "spin_in", "spin_out", "balance", "energy")})
    return out


def show(title, data):
    print(title)
    for n, d in data.items():
        print(f"  {n:10} n {d['count']:5}  in {d['speed_in']:4.1f}  out {d['speed_out']:4.1f}  head {d['head']:3.1f} m/s"
              f"  turn {d['turn_deg']:5.1f}  spin {d['spin_in']:4.1f} -> {d['spin_out']:4.1f}"
              f"  balance {d['balance']:.2f}  energy {d['energy']:.2f} max {d['energy_max']:.2f}")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--seed", type=int, default=8040000)
    p.add_argument("--count", type=int, default=160)
    p.add_argument("--aerial-ai", type=int, default=AERIAL_AI)
    p.add_argument("--workers", type=int, default=20)
    args = p.parse_args()
    jobs = [(f"header-{l}", args.seed + s, power, args.aerial_ai) for power in POWERS[1:]
            for l in (1, 2, 3, 4) for s in range(args.count)]
    with ProcessPoolExecutor(args.workers) as pool:
        found = list(pool.map(headers, jobs, chunksize=8))
    report = {}
    for power in POWERS[1:]:
        rows = [r for job, g in zip(jobs, found) if job[2] == power for r in g]
        report[power] = {k: table(rows, k) for k in ("zone", "technique", "timing")}
        for k, d in report[power].items():
            show(f"{power}, by {k}", d)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
