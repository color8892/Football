"""A156/A157. Benchmark native simulation, actor inference, rollout and learning.

Example from the repo root:
PYTHONPATH=training:target/release python3 -B training/throughput.py --device cpu

A fresh seeded actor controls one team. Update timing uses one resident batch
from the last rollout transition and a disposable actor/critic Adam optimizer.
It is a per-minibatch cost, not the duration of a complete PPO iteration.
"""
import argparse
import json
from pathlib import Path
from statistics import median
from time import perf_counter

import numpy as np
import torch

from football_env import ACTION, BUILT_IN, TEAM, FootballEnv
from train import Policy, tensor


HZ, PERIOD = 120, 12  # game/env.rs. Pitches.stride changes seeds, not time.


def positive(text):
    value = int(text)
    if value < 1:
        raise argparse.ArgumentTypeError("expected a positive integer")
    return value


def counts(text):
    values = [positive(value) for value in text.split(",")]
    if len(set(values)) != len(values):
        raise argparse.ArgumentTypeError("duplicate counts")
    return values


def arguments(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--counts", type=counts, default="2,8,16")
    p.add_argument("--threads", type=positive, default=2, help="native workers and PyTorch CPU threads")
    p.add_argument("--steps", type=positive, default=16)
    p.add_argument("--warmup", type=int, default=3)
    p.add_argument("--repeats", type=positive, default=2)
    p.add_argument("--device", choices=("cpu", "cuda"), default="cpu")
    p.add_argument("--start", default="header-1,header-2")
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--out", type=Path)
    args = p.parse_args(argv)
    if args.warmup < 0 or not 0 <= args.seed < 2**32:
        p.error("warmup must be nonnegative and seed must be a u32")
    if args.device == "cuda" and not torch.cuda.is_available():
        p.error("CUDA requested but unavailable")
    return args


def clock_ticks(obs, seconds):
    # Normalized time remaining in Env::observe. Restarts may skip dead play.
    return np.rint((1 - obs[:, 0, 0, -7].astype(np.float64)) * seconds * HZ).astype(np.int64)


def measure(step, args, *, warmed=False):
    if not warmed:
        for _ in range(args.warmup):
            step()
    if args.device == "cuda":
        torch.cuda.synchronize()
    begin = perf_counter()
    for _ in range(args.steps):
        step()
    if args.device == "cuda":
        torch.cuda.synchronize()
    return perf_counter() - begin


def rollout(args, count, policy=None):
    # Keep the observable clock away from clipping and automatic episode resets.
    seconds = max(120, args.steps + args.warmup)
    env = FootballEnv(count, seconds=seconds, start=args.start, composure=True,
                      threads=args.threads, seed=args.seed)
    obs, mask = env.reset()
    builtin = np.tile(BUILT_IN, (count, 1, TEAM, 1))
    previous = actions = reward = None
    resets = np.zeros(count, dtype=bool)

    def step():
        nonlocal obs, mask, previous, actions, reward
        previous = (obs, mask)
        actions = builtin if policy is None else infer(policy, obs, mask, args.device)
        obs, mask, reward, done, _ = env.step(actions)
        resets[:] |= done

    for _ in range(args.warmup):
        step()
    start = clock_ticks(obs, seconds)
    resets.fill(False)
    elapsed = measure(step, args, warmed=True)
    end = clock_ticks(obs, seconds)
    if resets.any() or np.any(end >= seconds * HZ) or np.any(end <= start):
        raise ValueError("episode reset or clipped clock, use fewer steps")
    simulated = int((end - start).sum()) / HZ
    transitions = count * args.steps
    result = dict(elapsed_s=elapsed, env_steps=transitions, env_steps_per_s=transitions / elapsed,
                  player_decisions_per_s=transitions * TEAM / elapsed,
                  simulated_seconds=simulated, simulated_seconds_per_s=simulated / elapsed)
    return result, (*previous, actions, reward, obs)


def infer(policy, obs, mask, device):
    heads = policy.heads(tensor(obs, device), tensor(mask, device))
    return policy.sample(heads).cpu().numpy()


def time_update(args, policy, batch):
    obs, mask, actions, reward, next_obs = (tensor(x, args.device) for x in batch)
    optimizer = torch.optim.Adam(policy.parameters(), lr=1e-4)
    with torch.no_grad():
        old = policy.log_prob(policy.heads(obs, mask), actions)
        target = reward[..., None] + 0.99 * policy.critic(next_obs).squeeze(-1)
        advantage = target - policy.critic(obs).squeeze(-1)

    def step():
        ratio = (policy.log_prob(policy.heads(obs, mask), actions) - old).exp()
        gain = torch.minimum(ratio * advantage, ratio.clamp(0.8, 1.2) * advantage)
        loss = (policy.critic(obs).squeeze(-1) - target).square().mean() - gain.mean()
        optimizer.zero_grad(set_to_none=True)
        loss.backward()
        torch.nn.utils.clip_grad_norm_(policy.parameters(), 0.5)
        optimizer.step()

    elapsed = measure(step, args)
    if not all(torch.isfinite(p).all().item() for p in policy.parameters()):
        raise ValueError("non-finite parameters after update")
    return dict(elapsed_s=elapsed, ms_per_update=1000 * elapsed / args.steps,
                updates_per_s=args.steps / elapsed, batch_players=old.numel())


def trial(args, count):
    torch.manual_seed(args.seed)
    policy = Policy().to(args.device)
    with torch.no_grad():
        sim, batch = rollout(args, count)
        elapsed = measure(lambda: infer(policy, batch[0], batch[1], args.device), args)
        actor = dict(elapsed_s=elapsed, ms_per_batch=1000 * elapsed / args.steps,
                     player_decisions_per_s=count * TEAM * args.steps / elapsed)
        torch.manual_seed(args.seed)
        loop, batch = rollout(args, count, policy)
    return dict(simulation=sim, policy=actor, closed_loop=loop, update=time_update(args, policy, batch))


def benchmark(args):
    torch.set_num_threads(args.threads)
    results = []
    for count in args.counts:
        runs = [trial(args, count) for _ in range(args.repeats)]
        row = dict(count=count, runs=runs)
        for name, fields in runs[0].items():
            row[name] = {k: median(run[name][k] for run in runs) for k in fields}
        results.append(row)
    best = max(results, key=lambda row: (row["closed_loop"]["env_steps_per_s"], -row["count"]))
    return dict(config={k: v for k, v in vars(args).items() if k != "out"},
                torch_version=torch.__version__, composure=True, controlled_players=TEAM,
                cuda_device=torch.cuda.get_device_name() if args.device == "cuda" else None,
                physics_hz=HZ, nominal_ticks_per_step=PERIOD,
                start_assignment="one start per four consecutive matches, repeating",
                recommendation_basis="highest median closed_loop.env_steps_per_s",
                recommended_count=best["count"], results=results)


def main(argv=None):
    args = arguments(argv)
    report = benchmark(args)
    output = json.dumps(report, indent=2, allow_nan=False) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(output)
        print("Recommended count", report["recommended_count"], args.out)
    else:
        print(output, end="")


if __name__ == "__main__":
    main()
