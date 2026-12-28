"""Teach taker and keeper penalties by playing against each other.

No fixed answer is best: a keeper who always goes left is beaten to the right.
Both sides therefore learn how often to do what. Shots
and dives are played out in the physics. Then the two meet again and again, and
each does more of what would have worked better (regret matching). The average
over all meetings leaves the other side nothing to exploit.

  PYTHONPATH=target/release python3 training/penalties.py train
  PYTHONPATH=target/release python3 training/penalties.py shootout --blue ai --red rules
"""
import argparse
import itertools
import json
import os
import time

import numpy as np

import football_sim

GOAL = 2
SHOTS = [(s * x, y, t, False)
         for x, y, t in itertools.product((0.0, 0.8, 1.6, 2.2, 2.6, 2.9, 3.2),
                                          (0.25, 0.6, 1.1, 1.6, 2.1), (0.42, 0.47, 0.55, 0.65))
         for s in ((1, -1) if x else (1,))]
SHOTS += [(s * x, y, t, True)
          for x, y, t, s in itertools.product((1.6, 2.2, 2.6, 2.9), (0.25, 0.6, 1.1, 1.6),
                                              (0.47, 0.55, 0.65), (1, -1))]
DIVES = [(s * x, lead, False)
         for x, lead, s in itertools.product((0.9, 1.8, 2.3, 2.6, 3.0),
                                             (0, 6, 12, 18, 24, 30, 36, 48), (1, -1))]
DIVES += [(0.0, 0, False), (0.0, 0, True)]
# A step to one side that invites the other, then after the ball.
DIVES += [(s * x, lead, True) for x, lead, s in itertools.product((0.3, 0.6), (12, 30), (1, -1))]


def play(trials, threads):
    raw = football_sim.penalties(trials, threads=threads)
    return np.frombuffer(raw, np.uint8)


def table(shots, dives, count, seed, threads):
    """Share of goals for every shot against every dive."""
    seeds = range(seed, seed + count)
    out = np.zeros((len(shots), len(dives)))
    for i, shot in enumerate(shots):
        end = play([(shot, d, s) for d in dives for s in seeds], threads)
        out[i] = (end == GOAL).reshape(len(dives), count).mean(1)
    return out


def meet(goals, rounds=60000):
    """Regret matching. Returns the average choices of both sides."""
    regret = [np.zeros(n) for n in goals.shape]
    total = [np.zeros(n) for n in goals.shape]

    def mix(r):
        return r / r.sum() if r.sum() > 0 else np.full(len(r), 1 / len(r))

    for k in range(1, rounds + 1):
        shot, dive = mix(regret[0]), mix(regret[1])
        total[0] += k * shot
        total[1] += k * dive
        value = goals @ dive
        regret[0] = np.maximum(regret[0] + value - shot @ value, 0)
        value = -(shot @ goals)
        regret[1] = np.maximum(regret[1] + value - dive @ value, 0)
    return [t / t.sum() for t in total]


def thin(options, weight, least=0.01):
    """Leave out what hardly ever happens."""
    keep = weight >= least
    return [o for o, k in zip(options, keep) if k], weight[keep] / weight[keep].sum()


def train(args):
    began = time.time()
    played = 0
    # Start with a few choices, then let each side look through all it
    # could do for what beats the other as they are now.
    shots, dives = list(range(0, len(SHOTS), 9)), list(range(0, len(DIVES), 6))
    dives += [k for k in range(len(DIVES) - 10, len(DIVES)) if k not in dives]
    seed = args.seed + 1_000_000

    def tried(s, d):
        nonlocal played
        played += len(s) * len(d) * args.each
        return table([SHOTS[i] for i in s], [DIVES[i] for i in d], args.each, seed, args.threads)

    goals = tried(shots, dives)
    shot, dive = meet(goals)
    dice = np.random.default_rng(args.seed)
    for k in range(args.rounds_of_search):
        first = args.seed + 10_000 * (k + 200)
        mine = dice.choice(dives, args.probe, p=dive)
        many = [(s, DIVES[d], first + j) for s in SHOTS for j, d in enumerate(mine)]
        beats = (play(many, args.threads) == GOAL).reshape(len(SHOTS), -1).mean(1)
        theirs = dice.choice(shots, args.probe, p=shot)
        many = [(SHOTS[s], d, first + 5000 + j) for d in DIVES for j, s in enumerate(theirs)]
        stops = (play(many, args.threads) == GOAL).reshape(len(DIVES), -1).mean(1)
        played += (len(SHOTS) + len(DIVES)) * args.probe
        new = [int(i) for i in np.argsort(-beats) if i not in shots][:args.back]
        goals = np.vstack([goals, tried(new, dives)])
        shots += new
        late = [int(i) for i in np.argsort(stops) if i not in dives][:args.back]
        goals = np.hstack([goals, tried(shots, late)])
        dives += late
        shot, dive = meet(goals)
        print(f"search {k + 1}: goals {shot @ goals @ dive:.3f}, new shots taken "
              f"{shot[-len(new):].sum():5.1%}, new dives {dive[-len(late):].sum():5.1%}, "
              f"{played} penalties, {time.time() - began:.0f} s", flush=True)
    shots, shot = thin([SHOTS[i] for i in shots], shot)
    dives, dive = thin([DIVES[i] for i in dives], dive)
    names = ("x", "y", "time", "look"), ("x", "lead", "wait")
    book = {"shots": [[dict(zip(names[0], s)), round(float(w), 4)] for s, w in zip(shots, shot)],
            "dives": [[dict(zip(names[1], d)), round(float(w), 4)] for d, w in zip(dives, dive)]}
    with open(args.book, "w") as f:
        json.dump(book, f, indent=1)
    show(book)
    evaluate(args)


def show(book):
    def side(x):
        return "middle" if abs(x) < 0.5 else ("right" if x > 0 else "left")
    for s, w in sorted(book["shots"], key=lambda x: -x[1]):
        print(f"  shot {w:5.1%}  {side(s['x']):6} {abs(s['x']):.1f} m  height {s['y']:.2f}  "
              f"{11.4 / s['time']:.0f} m/s{'  watches the keeper' if s['look'] else ''}")
    for d, w in sorted(book["dives"], key=lambda x: -x[1]):
        what = f"waits for the ball {abs(d['x']):.1f} m {side(d['x'] * 9)}" if d["wait"] else \
            f"{side(d['x']):6} {abs(d['x']):.1f} m  {d['lead'] / 120:.2f} s before the kick"
        print(f"  dive {w:5.1%}  {what}")


def load(path):
    with open(path) as f:
        book = json.load(f)
    return ([tuple(s.values()) for s, _ in book["shots"]], np.array([w for _, w in book["shots"]]),
            [tuple(d.values()) for d, _ in book["dives"]], np.array([w for _, w in book["dives"]]))


def evaluate(args):
    shots, shot, dives, dive = load(args.book)
    dice = np.random.default_rng(args.seed + 7)
    n = args.count
    first = args.seed + 2_000_000

    def pick(options, weight):
        return [options[k] for k in dice.choice(len(options), n, p=weight / weight.sum())]

    print(f"{n} new penalties each: goals, saved, wide")
    for taker, keeper in itertools.product(("rules", "ai"), repeat=2):
        a = pick(shots, shot) if taker == "ai" else [None] * n
        b = pick(dives, dive) if keeper == "ai" else [None] * n
        end = play([(x, y, first + k) for k, (x, y) in enumerate(zip(a, b))], args.threads)
        rate = [float((end == k).mean()) for k in (2, 1, 0)]
        print(f"  {taker:5} shoots at {keeper:5}  {rate[0]:.3f} +- "
              f"{(rate[0] * (1 - rate[0]) / n) ** 0.5:.3f}  {rate[1]:.3f}  {rate[2]:.3f}")
    # How well could somebody do who knows the habits of the other side? Found
    # with one set of kicks, measured with another.
    m = args.probe
    for name in ("rules", "ai"):
        def against(options, taking, count, seed):
            many = []
            for o in options:
                other = [None] * count
                if name == "ai":
                    pool, w = (dives, dive) if taking else (shots, shot)
                    other = [pool[k] for k in dice.choice(len(pool), count, p=w / w.sum())]
                many += [(o, x, seed + k) if taking else (x, o, seed + k)
                         for k, x in enumerate(other)]
            return (play(many, args.threads) == GOAL).reshape(len(options), count).mean(1)
        best = SHOTS[int(against(SHOTS, True, m, first + 100_000).argmax())]
        stop = DIVES[int(against(DIVES, False, m, first + 200_000).argmin())]
        print(f"  best answer to {name:5}  {best} {stop}  keeper beaten {against([best], True, n, first + 300_000)[0]:.3f}"
              f"  taker held to {against([stop], False, n, first + 400_000)[0]:.3f}")


def shootout(args):
    with open(args.book) as f:
        text = f.read()
    sides = [text if x == "ai" else None for x in (args.blue, args.red)]
    game = football_sim.shootout(*sides, rounds=args.rounds, seed=args.seed)
    with open(args.out, "w") as f:
        f.write(game)
    print(f"{args.blue} {args.red}", json.loads(game)["outcome"]["score"], args.out)


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=["train", "evaluate", "shootout"])
    ap.add_argument("--book", default="target/penalties.json")
    ap.add_argument("--each", type=int, default=300, help="penalties per pairing")
    ap.add_argument("--rounds-of-search", type=int, default=4)
    ap.add_argument("--back", type=int, default=8, help="new choices per search and side")
    ap.add_argument("--count", type=int, default=20000, help="penalties per comparison")
    ap.add_argument("--probe", type=int, default=300)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--threads", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    ap.add_argument("--blue", default="ai", choices=["ai", "rules"])
    ap.add_argument("--red", default="rules", choices=["ai", "rules"])
    ap.add_argument("--rounds", type=int, default=5)
    ap.add_argument("--out", default="target/shootout.json")
    args = ap.parse_args()
    {"train": train, "evaluate": evaluate, "shootout": shootout}[args.what](args)


if __name__ == "__main__":
    main()
