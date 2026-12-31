"""Winger and runner of several versions against each other in whole matches (A201).

    python league.py validate OUT.json --folder A201 ...   everybody against everybody, picks the champion
    python league.py test OUT.json --league VALIDATE.json  the champion on new seeds, with ways to defend it never met

Every pairing plays each seed twice with the sides changed. Both teams defend the
same way, which changes with the seed. A pair of matches is one observation.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
import os
from pathlib import Path
from time import perf_counter

import numpy as np

from collect_closed import digest
from collect_winger import STARTS
from compare_winger import interval
from football_env import BUILT_IN, TEAM, FootballEnv
from opponents import HELD_OUT, TRAINING, deal
from receiver import CHAIN, FINISHES, SERVICES

STYLES = ("wide", "balanced", "press", "counter")
NEW = ("seed 1", "seed 2", "seed 3")


class Fixed:
    """The same order every time, or none at all."""
    def __init__(self, option):
        self.option = option

    def choose(self, obs):
        return np.full(len(obs), self.option)


def best_fixed(old):
    """Service and finish with the most net points over all the practice data."""
    net = lambda out: out[..., CHAIN.index("points")] - out[..., CHAIN.index("conceded")]
    total, n, ends = np.zeros(len(SERVICES)), np.zeros(len(SERVICES)), []
    for start in STARTS:
        with np.load(old / "winger" / "train" / f"{start}.npz") as d:
            option = d["option"][:, 1:].ravel()
            total += np.bincount(option, net(d["out"][:, 1:]).ravel(), len(SERVICES))
            n += np.bincount(option, minlength=len(SERVICES))
        with np.load(old / "receiver" / "train" / f"{start}.npz") as d:
            ends.append(net(d["out"]))
    return int((total / n).argmax()), int(np.concatenate(ends).mean(0).argmax())


def load(side, what):
    from fit_winger import Receiver, Winger
    if what is None or isinstance(what, int):
        return what if what is None else Fixed(what)
    return (Winger if side == 0 else Receiver)(what)


def play(job):
    """Points and headed goals [match, blue and red] and services of both teams."""
    import torch
    torch.set_num_threads(1)
    teams, seed, defences, seconds = job
    pairs = [[load(k, x) for k, x in enumerate(t)] for t in teams]
    n, rng = len(defences), np.random.default_rng(seed + 1)
    blue, red = rng.choice(STYLES, 2)
    env = FootballEnv(n, seconds=seconds, start="kickoff", blue=str(blue), red=str(red), both=True, seed=seed, threads=1,
                      composure=True, each=defences)
    obs, _ = env.reset()
    orders = np.tile(BUILT_IN, (n, 2, TEAM, 1)).astype(np.float32)
    open_, score, served = np.ones(n, bool), np.zeros((n, 2)), np.zeros((n, 2), int)
    while open_.any():
        for kind, who, options, tell in ((0, env.sim.servers()[0], SERVICES, env.sim.serve),
                                         (1, env.sim.receivers(), FINISHES, env.sim.finish)):
            who = np.array(who)
            for side in range(2):
                model = pairs[side][kind]
                lanes = np.flatnonzero((who[:, side] >= 0) & open_)
                if model is None or not len(lanes):
                    continue
                choice = model.choose(obs[lanes, side, who[lanes, side]])
                jobs = [(int(i), side, options[c]) for i, c in zip(lanes, choice) if c >= 0]
                done = tell(jobs)
                if kind == 0:
                    for (i, *_), ok in zip(jobs, done):
                        served[i, side] += ok
        obs, _, _, done, info = env.step(orders)
        score[open_] = info["score"][open_]
        open_ &= ~done
    return score, served


def meet(entrants, pairings, seed, seeds, pool, seconds, workers, block=2):
    """For every pairing the points of both, [seed, leg, (first, second)]."""
    defences = deal(pool, seeds, seed)
    jobs, place = [], []
    for a, b in pairings:
        for k in range(0, seeds, block):
            for leg, teams in enumerate(((a, b), (b, a))):
                jobs.append(([entrants[t] for t in teams], seed + k, defences[k:k + block], seconds))
                place.append(((a, b), k, leg))
    found = {p: dict(score=np.zeros((seeds, 2, 2)), served=np.zeros((seeds, 2, 2))) for p in pairings}
    begin = perf_counter()
    with ProcessPoolExecutor(workers) as run:
        for i, (where, out) in enumerate(zip(place, run.map(play, jobs)), 1):
            pair, k, leg = where
            for name, x in zip(("score", "served"), out):
                found[pair][name][k:k + len(x), leg] = x[:, ::-1] if leg else x
            if i % (workers * 2) == 0:
                took = perf_counter() - begin
                print(f"{i} of {len(jobs)} blocks, {took / 60:.1f} min, about {took / i * (len(jobs) - i) / 60:.0f} left", flush=True)
    return found, defences


def record(score):
    """Won, drawn, lost, points for and against, a match."""
    diff = score[..., 0] - score[..., 1]
    return dict(matches=int(diff.size), wins=[int((np.sign(diff) == s).sum()) for s in (1, 0, -1)],
                own=float(score[..., 0].mean()), against=float(score[..., 1].mean()))


def table(names, found, rng):
    """Everybody's results. A seed is one observation across all pairings."""
    rows = {}
    for name in names:
        mine = [x["score"] if a == name else x["score"][..., ::-1] for (a, b), x in found.items() if name in (a, b)]
        every = np.stack(mine)
        net = (every[..., 0] - every[..., 1]).mean((0, 2))
        rows[name] = dict(record(every), net=interval(net, rng))
    return dict(sorted(rows.items(), key=lambda r: -r[1]["net"][0]))


def show(rows):
    for name, r in rows.items():
        print(f"{name:22}" + "won {} drawn {} lost {}".format(*r["wins"]) + f"  points {r['own']:.2f}/{r['against']:.2f}"
              + "  net {:+.2f} [{:+.2f}, {:+.2f}]".format(*r["net"]))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("mode", choices=("validate", "test"))
    p.add_argument("out", type=Path)
    p.add_argument("--entrant", nargs=3, action="append", default=[], metavar=("NAME", "WINGER", "RECEIVER"),
                   help="files, or - for the built-in play")
    p.add_argument("--old", type=Path, help="practice data the fixed choice comes from")
    p.add_argument("--league", type=Path, help="with the entrants and the champion")
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--seeds", type=int, required=True, help="for each pairing, two matches each")
    p.add_argument("--seconds", type=int, default=5400)
    p.add_argument("--workers", type=int, default=22)
    args = p.parse_args()
    os.environ["OMP_NUM_THREADS"] = "1"
    rng, begin = np.random.default_rng(201), perf_counter()
    if args.mode == "validate":
        entrants = {n: [None if x == "-" else x for x in files] for n, *files in args.entrant}
        entrants["fixed"] = list(best_fixed(args.old))
        names = list(entrants)
        pairings = [(a, b) for i, a in enumerate(names) for b in names[i + 1:]]
        pool = TRAINING
    else:
        league = json.loads(args.league.read_text())
        entrants, champion = league["entrants"], league["champion"]
        for name, files in entrants.items():
            if [digest(x) if isinstance(x, str) else x for x in files] != league["files"][name]:
                raise SystemExit(f"{name} has changed since the league")
        pairings, pool = [(champion, b) for b in entrants if b != champion], {**TRAINING, **HELD_OUT}
    found, defences = meet(entrants, pairings, args.seed, args.seeds, pool, args.seconds, args.workers)
    report = dict(mode=args.mode, seed=args.seed, seeds=args.seeds, seconds=args.seconds, defences=defences, entrants=entrants,
                  files={n: [digest(x) if isinstance(x, str) else x for x in f] for n, f in entrants.items()},
                  pairings=[dict(first=a, second=b, **record(x["score"]), net=interval((x["score"] @ [1, -1]).mean(1), rng),
                                 served=x["served"].mean((0, 1)).tolist(), score=x["score"].tolist()) for (a, b), x in found.items()])
    if args.mode == "validate":
        report["table"] = table(names, found, rng)
        # Only the three new ones may be chosen, by net points against everybody.
        report["champion"] = next(n for n in report["table"] if n in NEW)
        show(report["table"])
        print("champion:", report["champion"])
    else:
        report["champion"] = champion
        show({f"{champion} - {r['second']}": r for r in report["pairings"]})
    report["took"] = perf_counter() - begin
    args.out.write_text(json.dumps(report))


if __name__ == "__main__":
    main()
