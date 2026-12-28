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
RUNS = (-1, 0, 1)  # the run-up points to the left, straight on, to the right
SHOTS = [(s * x, y, t, False, r)
         for x, y, t, r in itertools.product((0.0, 1.6, 2.2, 2.6, 3.0), (0.25, 0.7, 1.4, 2.1),
                                             (0.42, 0.48, 0.56, 0.65), RUNS)
         for s in ((1, -1) if x else (1,))]
SHOTS += [(s * x, y, t, True, r)
          for x, y, t, s, r in itertools.product((2.2, 2.6), (0.25, 1.0), (0.48, 0.56), (1, -1), RUNS)]
DIVES = [(s * x, lead, False)
         for x, lead, s in itertools.product((0.9, 1.8, 2.4, 3.0), (0, 12, 20, 28, 36, 48), (1, -1))]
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


def meet(goals, runs, rounds=60000):
    """Regret matching. Returns the average choices of both sides; the keeper
    has one set for every run-up, as that can be seen."""
    runs = np.array(runs)
    seen = np.stack([runs == r for r in RUNS]).astype(float)
    regret = [np.zeros(goals.shape[0]), np.zeros((len(RUNS), goals.shape[1]))]
    total = [np.zeros_like(r) for r in regret]

    def mix(r):
        s = r.sum(-1, keepdims=True)
        return np.where(s > 0, r / np.where(s > 0, s, 1), 1 / r.shape[-1])

    for k in range(1, rounds + 1):
        shot, dive = mix(regret[0]), mix(regret[1])
        total[0] += k * shot
        total[1] += k * dive
        value = (goals * dive[runs + 1]).sum(1)
        regret[0] = np.maximum(regret[0] + value - shot @ value, 0)
        value = -(seen * shot) @ goals
        regret[1] = np.maximum(regret[1] + value - (dive * value).sum(1, keepdims=True), 0)
    return [t / t.sum(-1, keepdims=True) for t in total]


def worth(goals, shot, dive, runs):
    return float(shot @ (goals * dive[np.array(runs) + 1]).sum(1))


def thin(options, weight, least=0.01):
    """Leave out what hardly ever happens."""
    keep = weight >= least
    return [o for o, k in zip(options, keep) if k], weight[keep] / weight[keep].sum()


def leaders(rate, options, known, kind, count):
    """The best that are not in use yet, the best of every kind first."""
    order = [int(i) for i in np.argsort(rate) if i not in known]
    first = {}
    for i in order:
        first.setdefault(kind(options[i]), i)
    front = sorted(first.values(), key=lambda i: rate[i])
    return (front + [i for i in order if i not in front])[:count]


def train(args):
    began = time.time()
    played = 0
    # Start with a few choices, then let each side look through all it could do
    # for what beats the other as they are now.
    shots, dives = list(range(0, len(SHOTS), 13)), list(range(0, len(DIVES), 6))
    seed = args.seed + 1_000_000

    def tried(s, d):
        nonlocal played
        played += len(s) * len(d) * args.each
        return table([SHOTS[i] for i in s], [DIVES[i] for i in d], args.each, seed, args.threads)

    def learn():
        return meet(goals, [SHOTS[i][4] for i in shots])

    goals = tried(shots, dives)
    shot, dive = learn()
    dice = np.random.default_rng(args.seed)
    n = args.probe
    for k in range(args.rounds_of_search):
        first = args.seed + 10_000 * (k + 200)
        mine = [dice.choice(dives, n, p=d) for d in dive]
        many = [(s, DIVES[d], first + j) for s in SHOTS for j, d in enumerate(mine[s[4] + 1])]
        beats = (play(many, args.threads) == GOAL).reshape(len(SHOTS), n).mean(1)
        late = []
        for r in RUNS:
            p = shot * [SHOTS[i][4] == r for i in shots]
            if p.sum() < 0.01:
                continue
            theirs = dice.choice(shots, n, p=p / p.sum())
            many = [(SHOTS[s], d, first + 5000 + j) for d in DIVES for j, s in enumerate(theirs)]
            stops = (play(many, args.threads) == GOAL).reshape(len(DIVES), n).mean(1)
            late += leaders(stops, DIVES, dives + late, lambda d: (np.sign(d[0]), d[2]),
                            args.back // 2)
            played += len(many)
        played += len(SHOTS) * n
        new = leaders(-beats, SHOTS, shots, lambda x: (np.sign(x[0]), x[3], x[4]), args.back)
        before = worth(goals, shot, dive, [SHOTS[i][4] for i in shots])
        fresh = tried(new, dives)
        # What the newcomers would have scored against the keeper so far.
        lead = max((f * dive[SHOTS[i][4] + 1]).sum() for i, f in zip(new, fresh)) - before
        goals = np.vstack([goals, fresh])
        shots += new
        if late:
            goals = np.hstack([goals, tried(shots, late)])
            dives += late
        shot, dive = learn()
        value = worth(goals, shot, dive, [SHOTS[i][4] for i in shots])
        print(f"search {k + 1}: goals {value:.3f}, best new shot {lead:+.3f}, "
              f"{played} penalties, {time.time() - began:.0f} s", flush=True)
        if k >= 3 and lead < 0.01:
            break
    kept, weight = thin([SHOTS[i] for i in shots], shot)
    names = ("x", "y", "time", "look", "run"), ("x", "lead", "wait")

    def rows(options, weight, names):
        return [[dict(zip(names, o)), round(float(w), 4)] for o, w in zip(options, weight)]
    book = {"shots": rows(kept, weight, names[0]),
            "dives": [rows(*thin([DIVES[i] for i in dives], d), names[1]) for d in dive]}
    with open(args.book, "w") as f:
        json.dump(book, f, indent=1)
    show(book)
    evaluate(args)


def show(book):
    def side(x):
        return "middle" if abs(x) < 0.25 else ("right" if x > 0 else "left")
    names = ["run to the left", "straight run", "run to the right"]
    for s, w in sorted(book["shots"], key=lambda x: -x[1]):
        print(f"  shot {w:5.1%}  {names[s['run'] + 1]:16}  {side(s['x']):6} {abs(s['x']):.1f} m  height "
              f"{s['y']:.2f}  {11.4 / s['time']:.0f} m/s{'  watches the keeper' if s['look'] else ''}")
    for name, dives in zip(names, book["dives"]):
        print(f"  keeper, {name}:")
        for d, w in sorted(dives, key=lambda x: -x[1]):
            print(f"    dive {w:5.1%}  {side(d['x']):6} {abs(d['x']):.1f} m  {d['lead'] / 120:.2f} s "
                  f"before the kick{', then waits for the ball' if d['wait'] else ''}")


def load(path):
    with open(path) as f:
        book = json.load(f)

    def part(rows):
        w = np.array([w for _, w in rows])
        return [tuple(o.values()) for o, _ in rows], w / w.sum()
    return part(book["shots"]), [part(d) for d in book["dives"]]


def evaluate(args):
    shots, dives = load(args.book)
    dice = np.random.default_rng(args.seed + 7)
    n = args.count
    first = args.seed + 2_000_000

    def pick(part, count):
        return [part[0][k] for k in dice.choice(len(part[0]), count, p=part[1])]

    def answer(taken):
        """What the learned keeper does about each of these shots."""
        ready = [pick(d, len(taken)) for d in dives]
        # The unlearned taker always runs to the right.
        return [ready[(s[4] if s else 1) + 1][k] for k, s in enumerate(taken)]

    def goals(many):
        return play(many, args.threads) == GOAL

    print(f"{n} new penalties each: goals, saved, wide")
    for taker, keeper in itertools.product(("rules", "ai"), repeat=2):
        a = pick(shots, n) if taker == "ai" else [None] * n
        b = answer(a) if keeper == "ai" else [None] * n
        end = play([(x, y, first + k) for k, (x, y) in enumerate(zip(a, b))], args.threads)
        rate = [float((end == k).mean()) for k in (2, 1, 0)]
        print(f"  {taker:5} shoots at {keeper:5}  {rate[0]:.3f} +- "
              f"{(rate[0] * (1 - rate[0]) / n) ** 0.5:.3f}  {rate[1]:.3f}  {rate[2]:.3f}")
    # How well could somebody do who knows the habits of the other side? Found
    # with one set of kicks, measured with another.
    m = args.probe
    for name in ("rules", "ai"):
        def beaten(options, count, seed):
            taken = [o for o in options for _ in range(count)]
            against = answer(taken) if name == "ai" else [None] * len(taken)
            many = [(s, d, seed + k % count) for k, (s, d) in enumerate(zip(taken, against))]
            return goals(many).reshape(len(options), count).mean(1)

        best = SHOTS[int(beaten(SHOTS, m, first + 100_000).argmax())]
        score = beaten([best], n, first + 300_000)[0]
        # The keeper may answer every run-up in its own way.
        held = 0.0
        for r in RUNS:
            if name == "ai":
                mine = [k for k, s in enumerate(shots[0]) if s[4] == r]
                share = float(shots[1][mine].sum())
            else:
                share = float(r == 1)
            if share == 0:
                continue

            def taken(count):
                if name == "rules":
                    return [None] * count
                return pick(([shots[0][k] for k in mine], shots[1][mine] / share), count)
            some = taken(m)
            rate = goals([(s, d, first + 200_000 + k) for d in DIVES
                          for k, s in enumerate(some)]).reshape(len(DIVES), m).mean(1)
            stop = DIVES[int(rate.argmin())]
            held += share * goals([(s, stop, first + 400_000 + k)
                                   for k, s in enumerate(taken(n))]).mean()
        print(f"  best answer to {name:5}  keeper beaten {score:.3f} {best}  taker held to {held:.3f}")


def shootout(args):
    with open(args.book) as f:
        text = f.read()
    sides = [text if x == "ai" else None for x in (args.blue, args.red)]
    game = football_sim.shootout(*sides, rounds=args.rounds, seed=args.seed)
    with open(args.out, "w") as f:
        f.write(game)
    print(f"{args.blue} {args.red}", json.loads(game)["outcome"]["shootout"], args.out)


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=["train", "evaluate", "shootout"])
    ap.add_argument("--book", default="target/penalties.json")
    ap.add_argument("--each", type=int, default=250, help="penalties per pairing")
    ap.add_argument("--rounds-of-search", type=int, default=14)
    ap.add_argument("--back", type=int, default=10, help="new choices per search and side")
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
