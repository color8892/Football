"""Paired legacy receiver and cluster bootstrap for the frozen test set."""
import argparse
import hashlib
import json
from pathlib import Path
from types import SimpleNamespace

import numpy as np
import torch

from check_policy import load_policy
from cross_options import releases, PENDING
from evaluate_headers import LEVELS, run, summarize


def paired_interval(test, other):
    # Each seed supplies all four scenarios. Resample seed groups together so
    # repeated attempts within an episode are never treated as independent.
    def counts(policy):
        episodes = [policy["levels"][name]["episodes"] for name in LEVELS]
        seed = [r["seed"] for r in episodes[0]]
        if not all([r["seed"] for r in level] == seed for level in episodes):
            raise ValueError("levels are not paired")
        return seed, np.array([[[r["policy"]["headed_goals"], r["policy"]["attempts"]]
                                for r in level] for level in episodes])
    seed, a = counts(test)
    compared, b = counts(other)
    if seed != compared:
        raise ValueError("unpaired seeds")
    idx = np.random.default_rng(187).integers(len(seed), size=(5000, len(seed)))

    def rates(rows):
        totals = rows[:, idx].sum(2)
        return totals[..., 0] / totals[..., 1]

    diff = rates(a) - rates(b)
    return dict(resampled_seeds=len(seed), draws=len(idx),
                defended_delta_95=np.quantile(diff[1:].mean(0), [.025, .975]).tolist())


def legacy(cfg, model):
    selected = np.ones(cfg.count, int)

    def play(obs, mask):
        change = releases(obs)
        selected[change] = obs[change, 0, :, PENDING].argmax(-1)
        # One designated player throughout the attempt, just as in A187.
        lanes = np.arange(cfg.count)
        from football_env import BUILT_IN, TEAM
        out = np.tile(BUILT_IN, (cfg.count, 1, TEAM, 1))
        o = torch.from_numpy(obs[lanes, 0, selected])
        m = torch.from_numpy(mask[lanes, 0, selected])
        out[lanes, 0, selected] = model.sample(model.heads(o, m), calm=True).numpy()
        return out
    return play


@torch.inference_mode()
def compare(folder, checkpoint):
    torch.set_num_threads(1)
    test = json.loads((folder / "test.json").read_text())
    cfg = SimpleNamespace(**test["config"])
    model = load_policy(checkpoint)
    levels, pairs = {}, []
    for name in LEVELS:
        rows, physical = run(cfg, name, None, controller=legacy(cfg, model))
        paired = [dict(seed=r["seed"], builtin=r["builtin"], policy=row)
                  for r, row in zip(test["learned"]["levels"][name]["episodes"], rows, strict=True)]
        levels[name] = dict(**summarize(paired), episodes=paired, physical_sample=physical)
        pairs.extend(paired)
    result = dict(levels=levels, overall=summarize(pairs), policy=str(checkpoint),
                  sha256=hashlib.sha256(checkpoint.read_bytes()).hexdigest())
    result["vs_legacy"] = paired_interval(test["learned"], result)
    result["vs_constant"] = paired_interval(test["learned"], test["constant"])
    (folder / "legacy.json").write_text(json.dumps(result, indent=2, allow_nan=False))
    print(result["overall"]["policy"], result["vs_legacy"], result["vs_constant"])


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("ranking", type=Path)
    p.add_argument("legacy", type=Path)
    args = p.parse_args()
    compare(args.ranking, args.legacy)
