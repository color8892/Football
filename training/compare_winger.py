"""The learned winger against the built-in play and one fixed choice.

`practice` plays every new situation three times from the same moment.
`match` plays whole matches twice, blue with and without the learned winger.
"""
import argparse
import json
from pathlib import Path
from time import perf_counter

import numpy as np

from collect_winger import SECONDS, STARTS, STYLES, situations
from fit_winger import Winger
from football_env import BUILT_IN, TEAM, FootballEnv
from receiver import FINISHES
from winger import OPTIONS, OUTCOMES, credit, play

SHOWN = ("struck", "first", "headed", "cut_out", "shot", "goal", "direct", "points", "conceded")


def interval(gain, rng, draws=10_000):
    """Mean and 95% interval over independent seeds."""
    gain = np.asarray(gain, float)
    means = np.concatenate([gain[rng.integers(0, len(gain), (100, len(gain)))].mean(1) for _ in range(draws // 100)])
    return [float(gain.mean()), *map(float, np.quantile(means, [.025, .975]))]


def fixed_choice(folder):
    """The option with the most points over all practice situations of the training data."""
    total, n = np.zeros(len(OPTIONS)), np.zeros(len(OPTIONS))
    for start in STARTS[:3]:
        d = np.load(folder / "train" / f"{start}.npz")
        option, points = d["option"][:, 1:].ravel(), credit(d["out"][:, 1:]).ravel()
        total += np.bincount(option, points, len(OPTIONS))
        n += np.bincount(option, minlength=len(OPTIONS))
    return int((total / n).argmax())


def practice(model, fixed, seed, count, matches, threads):
    out = {}
    rng = np.random.default_rng(196)
    for k, start in enumerate(STARTS):
        found, picked = [], []
        for env, lanes, obs in situations(start, seed + 20_000 * k, matches if start == "match" else count, threads):
            free, forced = model.choose(obs), model.choose(obs, forced=True)
            mine = [[None, OPTIONS[fixed], OPTIONS[a], None if b < 0 else OPTIONS[b]] for a, b in zip(forced, free)]
            found.append(np.array(play(env, lanes, mine, SECONDS)))
            picked.extend(zip(lanes.tolist(), free.tolist()))
        r = np.concatenate(found)
        lane = np.array([p[0] for p in picked])
        points, met = credit(r), credit(r, straight=False)
        # Situations of the same match belong together.
        per = lambda gain: np.array([gain[lane == i].mean() for i in np.unique(lane)])
        rows = {name: {o: int(r[:, j, OUTCOMES.index(o)].sum()) for o in SHOWN}
                for j, name in enumerate(("built-in", "fixed", "always", "learned"))}
        for j, row in enumerate(rows.values()):
            row["credit"] = float(points[:, j].sum())
        out[start] = dict(situations=len(r), left_alone=int(sum(p[1] < 0 for p in picked)), rows=rows,
                          over_built_in=interval(per(points[:, 3] - points[:, 0]), rng),
                          over_fixed=interval(per(points[:, 3] - points[:, 1]), rng),
                          without_direct=interval(per(met[:, 3] - met[:, 0]), rng))
        print(f"{start}: {len(r)} situations, left to the built-in play {out[start]['left_alone']}")
        for name, row in rows.items():
            print(f"  {name:9}" + "".join(f" {o} {row[o]:5}" for o in (*SHOWN, "credit")))
        for name in ("over_built_in", "over_fixed", "without_direct"):
            print(f"  {name} " + "{:+.3f} [{:+.3f}, {:+.3f}]".format(*out[start][name]), flush=True)
    return out


def season(model, seed, count, threads, seconds, aerial_ai=317, receiver=None, rivals=()):
    """Points of both teams, services ordered and goals straight from a cross, for every match."""
    env = FootballEnv(count, seconds=seconds, start="kickoff", blue=STYLES[0], red=STYLES[1], seed=seed,
                      threads=threads, composure=True, aerial_ai=aerial_ai, rivals=rivals)
    obs, _ = env.reset()
    orders = np.tile(BUILT_IN, (count, 1, TEAM, 1))
    score, served, open_ = np.zeros((count, 2)), np.zeros(count, int), np.ones(count, bool)
    direct = np.zeros((count, 2))
    while open_.any():
        if model:
            k = np.array(env.sim.servers()[0])[:, 0]
            lanes = np.flatnonzero((k >= 0) & open_)
            if len(lanes):
                choice = model.choose(obs[lanes, 0, k[lanes]])
                jobs = [(int(n), 0, OPTIONS[c]) for n, c in zip(lanes, choice) if c >= 0]
                for (n, *_), ok in zip(jobs, env.sim.serve(jobs)):
                    served[n] += ok
        if receiver:
            k = np.array(env.sim.receivers())[:, 0]
            lanes = np.flatnonzero((k >= 0) & open_)
            if len(lanes):
                choice = receiver.choose(obs[lanes, 0, k[lanes]])
                env.sim.finish([(int(n), 0, FINISHES[c]) for n, c in zip(lanes, choice)])
        obs, _, _, done, info = env.step(orders)
        # A finished match has already begun again and forgot its goals.
        going = open_ & ~done
        scored = (info["score"] != score)[going].any()
        score[open_] = info["score"][open_]
        if scored:
            direct[going] = np.array(env.sim.direct_goals())[going]
        open_ = going
    return score, served, direct


def verdict(base, new, served, base_direct, direct):
    rng = np.random.default_rng(196)
    gain, straight = new - base, direct - base_direct
    rows = dict(net=gain @ [1, -1], without_direct=(gain - straight) @ [1, -1], own=gain[:, 0], against=gain[:, 1])
    wins = [int((np.sign(x @ [1, -1]) == s).sum()) for x in (base, new) for s in (1, 0, -1)]
    print(f"{len(base)} matches, services {served.mean():.1f} a match, points built-in {base.mean(0)}, learned {new.mean(0)}")
    print(f"goals straight from a cross, blue and red: built-in {base_direct.sum(0)}, learned {direct.sum(0)}")
    print(f"won, drawn, lost: built-in {wins[:3]}, learned {wins[3:]}")
    out = {name: interval(x, rng) for name, x in rows.items()}
    for name, x in out.items():
        print(f"  {name} " + "{:+.3f} [{:+.3f}, {:+.3f}]".format(*x))
    return dict(out, wins=wins, built_in=base.tolist(), learned=new.tolist(), served=served.tolist(),
                built_in_direct=base_direct.tolist(), learned_direct=direct.tolist())


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("mode", choices=("practice", "match", "merge"))
    p.add_argument("folder", type=Path)
    p.add_argument("--seed", type=int, default=0)
    p.add_argument("--count", type=int, default=1000)
    p.add_argument("--matches", type=int, default=300)
    p.add_argument("--seconds", type=int, default=5400)
    p.add_argument("--threads", type=int, default=20)
    p.add_argument("--margin", type=float)
    p.add_argument("--name", required=True, help="of the report; merge joins NAME-*.json")
    args = p.parse_args()
    if args.mode == "merge":
        parts = [json.loads(f.read_text()) for f in sorted(args.folder.glob(f"{args.name}-*.json"))]
        report = verdict(*(np.concatenate([p[k] for p in parts]) for k in
                           ("built_in", "learned", "served", "built_in_direct", "learned_direct")))
        report.update(mode="match", seeds=[p["seed"] for p in parts], margin=parts[0]["margin"])
        (args.folder / f"{args.name}.json").write_text(json.dumps(report, indent=2))
        return
    model = Winger(args.folder / "winger.pt")
    if args.margin is not None:
        model.margin = args.margin
    begin = perf_counter()
    if args.mode == "practice":
        fixed = fixed_choice(args.folder)
        print("fixed choice", OPTIONS[fixed])
        report = dict(fixed=OPTIONS[fixed], groups=practice(model, fixed, args.seed, args.count, args.matches, args.threads))
    else:
        base, _, base_direct = season(None, args.seed, args.count, args.threads, args.seconds)
        new, served, direct = season(model, args.seed, args.count, args.threads, args.seconds)
        report = verdict(base, new, served, base_direct, direct)
    report.update(mode=args.mode, seed=args.seed, margin=model.margin, took=perf_counter() - begin)
    (args.folder / f"{args.name}.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
