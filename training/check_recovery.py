"""Evaluate second-ball credit on independent corner and open-attack episodes."""
import argparse
import json
from pathlib import Path

import numpy as np
import torch

from check_policy import load_policy
from check_selfplay import orders_for
from football_env import SIGNALS, FootballEnv, TEAM, football_sim


@torch.inference_mode()
def evaluate(policy, start, seed, count, seconds, threads):
    env = FootballEnv(count, start=start, seconds=seconds, composure=True,
                      threads=threads, both=True, seed=seed)
    obs, mask = env.reset()
    if np.any(obs[:, 0, 0, -7] <= 0):
        raise ValueError("episode ended before first decision, increase duration")
    actions = []
    pending = np.ones(count, bool)
    total = np.zeros((count, 2, len(SIGNALS)), np.float64)
    for _ in range(seconds * 20):
        blue = orders_for(policy, obs[:, 0], mask[:, 0], list(range(1, TEAM)))
        red = orders_for(None, obs[:, 1], mask[:, 1], [])
        if pending[0]:
            actions.append(blue[0].tobytes())
        obs, mask, _, done, info = env.step(np.stack((blue, red), 1))
        total[pending] += info["signals"][pending]
        pending &= ~done
        if not pending.any():
            break
    else:
        raise RuntimeError("unfinished match")
    # The replay receives only the controlled side, red stays on native AI.
    stream = iter(actions)
    outcome = json.loads(football_sim.record(lambda *_: next(stream), seconds=seconds,
                         start=start, seed=seed, blue="balanced", red="balanced",
                         composure=True))["outcome"]
    actual = [sum(e["team"] == t and e["kind"] == "second_ball" for e in outcome["events"])
              for t in range(2)]
    if next(stream, None) is not None:
        raise ValueError("missing replay decisions")
    np.testing.assert_array_equal(actual, total[0, :, SIGNALS.index("second_ball")])
    np.testing.assert_array_equal(outcome["score"], total[0, :, SIGNALS.index("goals")])
    return dict(seed=seed, count=count, seconds=seconds, replay_counts=actual,
                totals={name: total[:, :, SIGNALS.index(name)].sum(0).tolist()
                        for name in ("goals", "second_ball", "shots", "completed", "headed")},
                recoveries=total[:, :, SIGNALS.index("second_ball")].tolist())


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("--base", type=Path, default=Path("target/a171/colab/team.pt"))
    args = p.parse_args()
    torch.set_num_threads(2)
    results = {}
    for name, path in (("base", args.base), ("control", args.root / "control.pt"),
                       ("second", args.root / "second.pt")):
        model = load_policy(path)
        results[name] = {}
        for start, seed in (("corner", 7400000), ("attack", 7500000)):
            result = evaluate(model, start, seed, 32, 40, 8)
            results[name][start] = result
            print(name, start, result["totals"], flush=True)
    (args.root / "recovery.json").write_text(json.dumps(results, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
