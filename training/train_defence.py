"""Collect crosses against every way to defend, learn which one to choose, try it in whole matches (A204).

    python train_defence.py collect OUT --winger W --receiver R --seed S --minutes 3.5
    python train_defence.py fit OUT
    python train_defence.py match OUT --winger W --receiver R --seed S --matches N
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
import os
from pathlib import Path
from time import perf_counter

import numpy as np

from collect_winger import STARTS, STYLES, situations
from compare_winger import interval
from defender import CHAIN, HEADS, NAMES, STANCES, USUAL, Defender, results, see, stances
from football_env import BUILT_IN, TEAM, FootballEnv
from opponents import BASE
from receiver import FINISHES, SERVICES

HORIZON = 8.
VALIDATE = 4  # every fourth block of situations


def models(files):
    import torch
    from fit_winger import Receiver, Winger
    torch.set_num_threads(1)
    return Winger(files[0]), Receiver(files[1])


def crosses(job):
    """Rows of one worker until the time is over: what the keeper saw and all results."""
    files, seed, seconds = job
    winger, runner = models(files)
    begin, rng, rows, block = perf_counter(), np.random.default_rng(seed + 1), [], 0
    while perf_counter() - begin < seconds:
        start = STARTS[(block + seed // 1000) % 4]
        match = start == "match"
        for env, lanes, obs in situations(start, seed + 10 * block, 4 if match else 8, 1, aerial_ai=BASE):
            serves = [(int(i), SERVICES[o]) for i, c in zip(lanes, winger.choose(obs, forced=True))
                      for o in (c, rng.integers(len(SERVICES)))]
            trials = env.sim.begin(serves, HORIZON)
            on = np.flatnonzero(np.array(trials.runners()) >= 0)
            if not len(on):
                continue
            view = lambda raw: np.frombuffer(raw, np.float32).reshape(len(serves), -1)[on]
            how = runner.choose(view(trials.observe()))
            tries = [(int(i), FINISHES[f], s) for i, f in zip(on, how) for s in STANCES]
            out = np.frombuffer(trials.finish_against(tries), np.float32).reshape(len(on), len(STANCES), len(CHAIN))
            rows.append((view(trials.observe_keepers()), out, np.full(len(on), block), np.full(len(on), STARTS.index(start)), on % 2))
            if perf_counter() - begin >= seconds:
                break
        block += 1
    found = [np.concatenate(x) for x in zip(*rows)]
    found[2] += seed * 1000
    return found


def collect(args):
    jobs = [([str(args.winger), str(args.receiver)], args.seed + 1000 * k, args.minutes * 60) for k in range(args.workers)]
    with ProcessPoolExecutor(args.workers) as run:
        found = [np.concatenate(x) for x in zip(*run.map(crosses, jobs))]
    args.out.mkdir(parents=True, exist_ok=True)
    np.savez_compressed(args.out / "crosses.npz", **dict(zip(("obs", "out", "block", "start", "random"), found)))
    net = points(found[1])
    print(f"{len(net)} crosses, {net.size} copies, points against: usual {net[:, USUAL].mean():.3f}, "
          f"best fixed {net.mean(0).min():.3f} {NAMES[net.mean(0).argmin()]}, best by hindsight {net.min(1).mean():.3f}")


def points(out):
    """For the attack, less what it concedes."""
    return out[..., CHAIN.index("points")] - out[..., CHAIN.index("conceded")]


def fit(args):
    import torch
    from fit_winger import VERSION, fit as learn
    torch.set_num_threads(16)
    d = np.load(args.out / "crosses.npz")
    held = d["block"] % VALIDATE == 0
    x, c, y = see(d["obs"]), stances(len(d["obs"])), results(d["out"])
    part = lambda m: [torch.from_numpy(v[m]) for v in (x, c, y)] + [None]
    nets, runs = zip(*[learn(part(~held), part(held), s, args.epochs) for s in (204, 205, 206)])
    path = args.out / "defender.pt"
    torch.save(dict(version=VERSION, shape=[x.shape[-1], c.shape[-1], len(HEADS)], options=[list(o) for o in NAMES], margin=args.margin,
                    nets=[n.state_dict() for n in nets]), path)
    net, rng = points(d["out"]), np.random.default_rng(204)
    fixed = int(net[~held].mean(0).argmin())
    pick = Defender(path).choose(d["obs"][held])
    mine, seen = net[held][np.arange(held.sum()), pick], net[held]
    # Crosses of one block belong together.
    _, group = np.unique(d["block"][held], return_inverse=True)
    size = np.bincount(group)

    def gain(a, b):
        total = np.bincount(group, a - b)
        ids = rng.integers(0, len(size), (10_000, len(size)))
        draws = total[ids].sum(1) / size[ids].sum(1)
        return [float((a - b).mean()), *np.quantile(draws, [.025, .975]).tolist()]
    report = dict(train=int((~held).sum()), val=int(held.sum()), epochs=[r["best_epoch"] for r in runs], loss=[r["loss"] for r in runs],
                  usual=float(seen[:, USUAL].mean()), fixed=[NAMES[fixed], float(seen[:, fixed].mean())], model=float(mine.mean()),
                  hindsight=float(seen.min(1).mean()), model_less_usual=gain(mine, seen[:, USUAL]), model_less_fixed=gain(mine, seen[:, fixed]),
                  picks={" ".join(NAMES[k]): int(n) for k, n in enumerate(np.bincount(pick, minlength=len(NAMES))) if n},
                  each={" ".join(NAMES[k]): float(v) for k, v in enumerate(net.mean(0))})
    (args.out / "fit.json").write_text(json.dumps(report, indent=2))
    print(json.dumps(report, indent=1))


def play(job):
    """Red defends by the model, as usual, or in one fixed way. Both teams attack with the same models."""
    files, how, seed, count, seconds, *wall = job
    winger, runner = models(files)
    guard = Defender(how) if isinstance(how, str) else None
    rng = np.random.default_rng(seed + 1)
    blue, red = rng.choice(("wide", "balanced", "press", "counter"), 2)
    env = FootballEnv(count, seconds=seconds, start="kickoff", blue=str(blue), red=str(red), both=True, seed=seed, threads=1,
                      composure=True, aerial_ai=BASE)
    if wall:
        env.sim.set_walls([(i, 1, wall[0]) for i in range(count)])
    obs, _ = env.reset()
    orders = np.tile(BUILT_IN, (count, 2, TEAM, 1)).astype(np.float32)
    playing, score, until, step = np.ones(count, bool), np.zeros((count, 2)), np.full(count, -1), 0
    while playing.any():
        for i in np.flatnonzero(playing & (until == step)):
            env.sim.defend([(int(i), 1, STANCES[USUAL])])
        who = np.array(env.sim.servers()[0])
        lanes, side = np.nonzero((who >= 0) & playing[:, None])
        if len(lanes):
            choice = winger.choose(obs[lanes, side, who[lanes, side]])
            env.sim.serve([(int(i), int(s), SERVICES[o]) for i, s, o in zip(lanes, side, choice) if o >= 0])
        who = np.array(env.sim.receivers())
        # The defence and the runner decide at the same moment.
        mine = np.flatnonzero((who[:, 0] >= 0) & playing)
        if how is not None and len(mine):
            pick = guard.choose(obs[mine, 1, 0]) if guard else np.full(len(mine), how)
            env.sim.defend([(int(i), 1, STANCES[k]) for i, k in zip(mine, pick)])
            until[mine] = step + int(HORIZON * 10)
        lanes, side = np.nonzero((who >= 0) & playing[:, None])
        if len(lanes):
            choice = runner.choose(obs[lanes, side, who[lanes, side]])
            env.sim.finish([(int(i), int(s), FINISHES[o]) for i, s, o in zip(lanes, side, choice)])
        obs, _, _, done, info = env.step(orders)
        score[playing] = info["score"][playing]
        playing &= ~done
        step += 1
    return score


def match(args):
    files = [str(args.winger), str(args.receiver)]
    fixed = NAMES.index(tuple(json.loads((args.out / "fit.json").read_text())["fixed"][0]))
    ways = dict(usual=None, fixed=fixed, model=str(args.out / "defender.pt"))
    jobs = [(files, how, args.seed + k, 2, 5400) for how in ways.values() for k in range(0, args.matches, 2)]
    with ProcessPoolExecutor(args.workers) as run:
        found = np.concatenate(list(run.map(play, jobs))).reshape(len(ways), args.matches, 2)
    rng, report = np.random.default_rng(204), dict(seed=args.seed, matches=args.matches, ways={})
    for k, name in enumerate(ways):
        diff = found[k] - found[0]
        won = np.sign(found[k] @ [-1, 1])
        report["ways"][name] = row = dict(conceded=float(found[k, :, 0].mean()), scored=float(found[k, :, 1].mean()),
                                          wins=[int((won == s).sum()) for s in (1, 0, -1)], conceded_less=interval(diff[:, 0], rng),
                                          net=interval(diff @ [-1, 1], rng), score=found[k].tolist())
        print(f"{name:6} conceded {row['conceded']:.2f} scored {row['scored']:.2f} won, drawn, lost {row['wins']}"
              + "  conceded {:+.2f} [{:+.2f}, {:+.2f}]".format(*row["conceded_less"]) + "  net {:+.2f} [{:+.2f}, {:+.2f}]".format(*row["net"]))
    (args.out / "match.json").write_text(json.dumps(report))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("mode", choices=("collect", "fit", "match"))
    p.add_argument("out", type=Path)
    p.add_argument("--winger", type=Path)
    p.add_argument("--receiver", type=Path)
    p.add_argument("--seed", type=int, default=13_400_000)
    p.add_argument("--minutes", type=float, default=3.5)
    p.add_argument("--epochs", type=int, default=20)
    p.add_argument("--margin", type=float, default=0.)
    p.add_argument("--matches", type=int, default=44)
    p.add_argument("--workers", type=int, default=22)
    args = p.parse_args()
    os.environ["OMP_NUM_THREADS"] = "1" if args.mode != "fit" else "16"
    begin = perf_counter()
    dict(collect=collect, fit=fit, match=match)[args.mode](args)
    print(f"{perf_counter() - begin:.0f} s")


if __name__ == "__main__":
    main()
