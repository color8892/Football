"""Generate a checkpoint chain for train.py without starting an optimizer.

From the repository root:
  PYTHONPATH=target/release python3 training/curriculum.py --out target/train --smoke
  sh target/train/commands.sh

The JSON graph and shell script are deterministic for the same arguments. Seeded
training can still vary by hardware. Each stage starts with the previous weights
and a fresh optimizer. The defaults are a small pilot, not a convergence target.
"""
import argparse
import json
from pathlib import Path
import shlex

TEAM = tuple(range(11))
FIELD = TEAM[1:]
# Weight overrides. Goals already award two points for a headed finish.
# 'deliveries' also counts drill resets, so never reward it in practice.
POSSESSION = dict(completed=0.035, progress=0.25, lost=-0.05, won=0.025)
AERIAL = dict(headed=0.35, progress=0.0, completed=0.0, won=0.0, lost=0.0)
GUARD = dict(saves=0.08, conceded=-1.25, progress=0.0, completed=0.0)
OPEN = dict(completed=0.02, headed=0.15, saves=0.04, progress=0.3)


def stages():
    # A single start per stage also works with counts < 5. The simulator
    # assigns comma-separated starts in groups of four, not per episode.
    yield "base", "imitate", "open", TEAM, {}, None
    yield "receive", "imitate", "feed-1", FIELD, {}, None
    yield "combine", "improve", "duo", FIELD, POSSESSION, None
    # Random strikers 1..10, except in the scripted dive (blue 9).
    yield "flight", "imitate", "header-1", FIELD, {}, None
    yield "finish", "improve", "header-2", FIELD, AERIAL, "lofted"
    yield "marked", "improve", "header-3", FIELD, AERIAL, "outswing"
    yield "contest", "improve", "header-4", FIELD, AERIAL, "inswing"
    yield "dive", "improve", "header-dive", (9,), AERIAL, None
    # Header drills start AFTER the kick. Learn actual service in open attack.
    yield "cross", "improve", "attack", FIELD, dict(OPEN, deliveries=0.01), None
    yield "set", "imitate", "guard-1", (0,), {}, None
    yield "save", "improve", "guard-2", (0,), GUARD, None
    yield "rebound", "improve", "guard-duo", (0,), GUARD, None
    yield "team", "improve", "open", TEAM, OPEN, None
    yield "selfplay", "selfplay", "kickoff", TEAM, {}, None


def arguments(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--count", type=int, default=8)
    ap.add_argument("--threads", type=int, default=2)
    ap.add_argument("--device", choices=["cpu", "cuda"], default="cpu")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--steps", type=int, default=64)
    ap.add_argument("--iterations", type=int, default=4, help="per stage")
    ap.add_argument("--out", type=Path, default=Path("target/train"), help="output directory")
    ap.add_argument("--format", choices=["json", "shell"], default="json", help="stdout format")
    ap.add_argument("--smoke", action="store_true", help="exercise each start on CPU before writing")
    args = ap.parse_args(argv)
    if min(args.count, args.threads, args.iterations) < 1 or args.steps < 2:
        ap.error("count, threads and iterations must be positive and steps >= 2")
    if not 0 <= args.seed < 2**32:
        ap.error("seed must be an unsigned 32-bit integer")
    return args


def plan(args):
    result = []
    previous = None
    for name, job, start, players, rewards, style in stages():
        out = str(args.out / f"{name}.pt")
        options = dict(start=start, count=args.count, threads=args.threads, device=args.device,
                       seed=args.seed, steps=args.steps, iterations=args.iterations,
                       seconds=45, composure=True, out=out)
        if previous is not None:
            options["policy"] = previous
        if style:
            options["cross_style"] = style
        if job == "imitate":
            options.update(memory=2, updates=8, batch=512)
            if players != TEAM:
                options["only"] = list(players)
        else:
            # A critic-only warmup must leave at least one actor update.
            options.update(batch=min(2048, args.steps * args.count * len(players)),
                           epochs=2, warm=min(3, args.iterations // 4))
            if job == "improve":
                options["built_in"] = [i for i in TEAM if i not in players]
                options["rewards"] = rewards
            else:
                # selfplay disables all built-ins and shaping in train.py.
                options.update(mirror=1.0, refresh=max(1, args.iterations // 4), explore=0.02)
        argv = ["python3", "-B", "training/train.py", job]
        for key, value in options.items():
            argv.append("--" + key.replace("_", "-"))
            if isinstance(value, list):
                argv.append(",".join(map(str, value)))
            elif isinstance(value, dict):
                argv.append(",".join(f"{k}={v}" for k, v in value.items()))
            elif value is not True:
                argv.append(str(value))
        result.append(dict(name=name, job=job, players=list(players), options=options,
                           argv=argv, command=shlex.join(argv)))
        previous = out
    return dict(version=1, environment={"PYTHONPATH": "target/release",
                                       "OMP_NUM_THREADS": str(args.threads),
                                       "MKL_NUM_THREADS": str(args.threads)}, stages=result)


def shell(manifest):
    lines = ["#!/bin/sh", "set -eu", "# Run from the repository root."]
    lines += [f"export {k}={shlex.quote(v)}" for k, v in manifest["environment"].items()]
    lines += [stage["command"] for stage in manifest["stages"]]
    return "\n".join(lines) + "\n"


def smoke(manifest):
    """Check starts, live signals and shapes with rule-based orders, no Torch."""
    import numpy as np
    from football_env import ACTION, BUILT_IN, MASK, OBS, SIGNALS, FootballEnv

    for stage in manifest["stages"]:
        cfg = stage["options"]
        keys = ("seconds", "threads", "start", "seed", "composure", "cross_style", "rewards")
        kw = {k: cfg[k] for k in keys if k in cfg}
        unknown = set(kw.get("rewards", {})).difference(SIGNALS)
        if unknown:
            raise ValueError(f"unknown rewards: {sorted(unknown)}")
        count = min(2, cfg["count"])
        both = stage["job"] == "selfplay"
        env = FootballEnv(count, both=both, **kw)
        shape = (count, 1 + both, len(TEAM))
        obs, mask = env.reset()
        if obs.shape != (*shape, OBS) or mask.shape != (*shape, MASK):
            raise ValueError(f"unexpected observation or mask shape in {stage['name']}")
        orders = np.broadcast_to(BUILT_IN, (*shape, ACTION))
        for _ in range(16):
            obs, mask, reward, done, info = env.step(orders)
            if not all(np.isfinite(x).all() for x in (obs, mask, reward, info["expert"])):
                raise ValueError(f"non-finite rollout in {stage['name']}")


def main(argv=None):
    args = arguments(argv)
    manifest = plan(args)
    if args.smoke:
        smoke(manifest)
    encoded = json.dumps(manifest, indent=2) + "\n"
    commands = shell(manifest)
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "curriculum.json").write_text(encoded, encoding="utf-8")
    (args.out / "commands.sh").write_text(commands, encoding="utf-8")
    print(encoded if args.format == "json" else commands, end="")


if __name__ == "__main__":
    main()
