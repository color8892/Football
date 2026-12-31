"""Record the same scenes with the winger and runner as before and newly trained (A197).

Writes SEED-old.json and SEED-new.json for the player in Godot, and cases.json with
what happened in every scene that was looked at, shown or not.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
import json
from pathlib import Path

import numpy as np

from collect_pair import SETTINGS
from fit_winger import Receiver, Winger
from football_env import BUILT_IN, TEAM, football_sim
from receiver import FINISHES, GOALS, SERVICES, WHEN
from winger import AREAS, FLIGHTS



def scene(job):
    winger, runner, start, seed, seconds, path = job
    winger, runner, said = Winger(winger), runner and Receiver(runner), {}
    row = lambda b: np.frombuffer(b, np.float32)[None]

    def serve(obs):
        delay, flight, area, pace = SERVICES[winger.choose(row(obs), forced=True)[0]]
        said.setdefault("service", f"{FLIGHTS[flight]} to the {AREAS[area]}, pace {pace}, after {delay} s")
        return delay, flight, area, pace

    def finish(obs):
        when, goal = FINISHES[runner.choose(row(obs))[0]]
        said.setdefault("finish", f"{WHEN[when]}, {GOALS[goal]}")
        return when, goal

    idle = np.tile(BUILT_IN, (TEAM, 1)).astype(np.float32).tobytes()
    raw = football_sim.record(lambda *_: idle, seconds=seconds, start=start, blue="wide", red="balanced", seed=seed,
                              composure=True, aerial_ai=SETTINGS, server=serve, runner=finish if runner else None)
    game = json.loads(raw)
    if path:
        Path(path).write_text(raw)
    first = [dict(tick=c["tick"], player=c["player"], action=c["action"]) for c in game["outcome"]["contacts"]
             if c["action"] != "dribble"][:6]
    goals = [e["tick"] for e in game["outcome"]["events"] if e["kind"] == "goal" and e["team"] == 0]
    return dict(said, seed=seed, goals=goals, contacts=first, first_frame=game["frames"][0]["ball"])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--old-winger", type=Path, required=True)
    p.add_argument("--winger", type=Path, required=True)
    p.add_argument("--receiver", type=Path, required=True)
    p.add_argument("--start", default="wing-3")
    p.add_argument("--seed", type=int, default=11_000_000)
    p.add_argument("--count", type=int, default=40)
    p.add_argument("--seconds", type=int, default=7)
    p.add_argument("--save", type=int, nargs="*", default=[], help="seeds to write as replays")
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    seeds = args.save or range(args.seed, args.seed + args.count)
    sets = dict(old=(args.old_winger, None), new=(args.winger, args.receiver))
    jobs = [(*pair, args.start, s, args.seconds, args.out / f"{s}-{name}.json" if args.save else None)
            for s in seeds for name, pair in sets.items()]
    with ProcessPoolExecutor(16) as pool:
        found = list(pool.map(scene, jobs))
    pairs = [dict(seed=s, old=found[2 * k], new=found[2 * k + 1]) for k, s in enumerate(seeds)]
    if any(x["old"]["first_frame"] != x["new"]["first_frame"] for x in pairs):
        raise ValueError("the scenes do not begin alike")
    if not args.save:
        (args.out / "cases.json").write_text(json.dumps(pairs, indent=2))
    for x in pairs:
        print(x["seed"], *(f"| {name}: {x[name].get('service')} > {x[name].get('finish', 'as usual')}"
                           f" goals {x[name]['goals']} {[(c['player'], c['action']) for c in x[name]['contacts']]}" for name in sets))


if __name__ == "__main__":
    main()
