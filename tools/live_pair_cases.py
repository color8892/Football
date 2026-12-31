"""Crosses of the practice scene with and without the trained pair (A203).

The same kick, then either no key at all or K every half second. Seeds, sides,
direction and charge of the kick are the same in every group.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
from pathlib import Path
import random
import subprocess

GROUPS = {"no keys": (False, False), "K": (False, True), "model, no keys": (True, False), "model, K": (True, True)}


def play(job):
    exe, model, seed, group, replay = job
    pair, press = GROUPS[group]
    rng = random.Random(seed)
    side = rng.choice(["left", "right"])
    x, z = rng.uniform(.2, 1) * (1 if side == "left" else -1), rng.uniform(-.7, .5)
    power, at = rng.uniform(.1, 1), rng.randrange(2, 12)
    command = [exe, "--live", "--match", "11", "--seconds", "7", "--seed", str(seed), "--blue", "wide", "--red", "balanced",
               "--aerial-ai", "317", "--wing-start", side]
    command += ["--pair", str(model)] if pair else []
    command += ["--replay", str(replay)] if replay else []
    out = dict(seed=seed, group=group, header=False, points=0, conceded=0, choice=None)
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as p:
        step = 0
        while True:
            state = json.loads(p.stdout.readline())
            if "error" in state:
                raise RuntimeError(state["error"])
            out["header"] |= any(c["action"] == "header" and c["player"] < 11 for c in state.get("contacts", []))
            if pair:
                if not state["pair"]["on"]:
                    raise RuntimeError(state["pair"]["reason"])
                last = state["pair"]["last"]
                if last and last["player"] < 11:
                    out["choice"] = last["choice"]
            if state["done"]:
                out["points"], out["conceded"] = state["score"]
                break
            order = {}
            if step <= at:
                order = dict(x=x, z=z, power=power, action="cross" if step == at else "")
            elif press and step >= at + 15 and step % 15 == 0:
                order = dict(action="shot", power=.5)
            p.stdin.write(json.dumps(order) + "\n")
            p.stdin.flush()
            step += 1
    return out


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("model", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--exe", default="target/release/football-cli")
    p.add_argument("--seed", type=int, default=12_400_000)
    p.add_argument("--count", type=int, default=600)
    p.add_argument("--replays", action="store_true", help="also save one goal and one miss with the model")
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    jobs = [(args.exe, args.model, args.seed + k, g, None) for k in range(args.count) for g in GROUPS]
    with ProcessPoolExecutor(16) as pool:
        rows = list(pool.map(play, jobs, chunksize=8))
        table = {g: [r for r in rows if r["group"] == g] for g in GROUPS}
        base = [r["points"] - r["conceded"] for r in table["K"]]
        rng, report = random.Random(0), dict(seed=args.seed, count=args.count, groups={})
        for g, mine in table.items():
            gain = [r["points"] - r["conceded"] - b for r, b in zip(mine, base)]
            means = sorted(sum(rng.choices(gain, k=len(gain))) / len(gain) for _ in range(5000))
            report["groups"][g] = dict(headers=sum(r["header"] for r in mine), scored=sum(r["points"] > 0 for r in mine),
                                       points=sum(r["points"] for r in mine), conceded=sum(r["conceded"] for r in mine),
                                       net_against_K=[sum(gain) / len(gain), means[124], means[4874]])
            print(f"{g:15}", report["groups"][g])
        if args.replays:
            mine = table["model, no keys"]
            goal = next(r for r in mine if r["points"] == 2)
            miss = next(r for r in mine if r["choice"] is not None and not r["points"])
            report["replays"] = dict(goal=goal["seed"], miss=miss["seed"])
            list(pool.map(play, [(args.exe, args.model, r["seed"], r["group"], args.out / f"{name}.json")
                                 for name, r in (("goal", goal), ("miss", miss))]))
    (args.out / "cases.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
