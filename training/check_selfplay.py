"""Paired, CPU-only evaluation of saved policies. No learning or sampling.

PYTHONPATH=target/release python3 training/check_selfplay.py --policy target/policy.pt \
    --only 9 --opponent baseline --count 4 --seconds 12 --threads 2 --out target/pairs.json
"""
import argparse
import hashlib
import json
from pathlib import Path

import numpy as np
import torch

from football_env import ACTION, BUILT_IN, SIGNALS, TEAM, FootballEnv
from train import HEADS, Policy


def load(path):
    policy = Policy()
    policy.restore(path, "cpu")
    return policy.eval().requires_grad_(False)


@torch.inference_mode()
def orders_for(policy, obs, mask, slots):
    """Inputs contain one side only. Never read expert actions or substitute them for invalid ones."""
    orders = np.tile(BUILT_IN, (len(obs), TEAM, 1))
    if policy is None:
        return orders
    view = torch.from_numpy(obs[:, slots, :].copy())
    allowed = torch.from_numpy(mask[:, slots, :].copy())
    heads = policy.heads(view, allowed)
    action = policy.sample(heads, calm=True).numpy()
    if (action.shape != (len(obs), len(slots), ACTION) or not np.isfinite(action).all()
            or not np.isin(action[..., 2], (0, 1)).all()):
        raise ValueError("invalid policy output")
    # The engine interprets negative acts as requests for built-in control
    # and clamps invalid indices. Neither is a valid policy decision here.
    for column, choices in enumerate(allowed.split(HEADS[2:], -1), 3):
        pick = action[..., column]
        if not ((pick == np.floor(pick)) & (pick >= 0) & (pick < choices.shape[-1])).all():
            raise ValueError("invalid policy choice")
        if not np.take_along_axis(choices.numpy(), pick.astype(int)[..., None], -1).all():
            raise ValueError("masked policy choice")
    orders[:, slots, :] = action
    return orders


def leg(players, side, *, count, seconds, seed, slots, threads):
    """Collect exactly one finish per lane, even if some seeds finish earlier."""
    def start(first):
        return FootballEnv(count, seconds=seconds, start="open", seed=first,
                           both=True, composure=True, threads=threads)

    env = start(seed)
    obs, mask = env.reset()
    # The terminal step returns the old score with the new episode's state.
    # reset() alone just observes the current state, so use an independent
    # batch to verify every lane really restarted at seed + count.
    restart_obs, restart_mask = start(seed + count).reset()
    pending = np.ones(count, bool)
    totals = np.zeros((count, 2, len(SIGNALS)), np.float64)
    traces = [hashlib.sha256() for _ in range(count)]
    rows = [None] * count
    controlled = np.zeros((2, TEAM), bool)
    for team, policy in enumerate(players):
        if policy is not None:
            controlled[team, slots] = True
    for step in range(1, 10 * seconds + 2):
        orders = np.stack([orders_for(player, obs[:, t], mask[:, t], slots)
                           for t, player in enumerate(players)], axis=1)
        if not ((orders[..., 3] >= 0) == controlled).all():
            raise RuntimeError("unexpected switch between built-in and policy control")
        obs, mask, reward, done, info = env.step(orders)
        signals = info["signals"]
        if not all(np.isfinite(a).all() for a in (obs, mask, reward, signals, info["score"])):
            raise ValueError("non-finite environment result")
        totals[pending] += signals[pending]
        for k in np.flatnonzero(pending):
            for batch in (orders, obs, mask, signals):
                traces[k].update(batch[k].tobytes())
        for k in np.flatnonzero(pending & done):
            np.testing.assert_array_equal(obs[k], restart_obs[k])
            np.testing.assert_array_equal(mask[k], restart_mask[k])
            score = info["score"][k]
            np.testing.assert_array_equal(score, totals[k, :, SIGNALS.index("goals")])
            np.testing.assert_array_equal(score[::-1], totals[k, :, SIGNALS.index("conceded")])
            rows[k] = dict(seed=seed + int(k), policy_side=("blue", "red")[side],
                           steps=step, reset_seed=seed + count + int(k),
                           policy_points=int(score[side]), opponent_points=int(score[1 - side]),
                           policy_orders=int(controlled[side].sum()) * step,
                           opponent_orders=int(controlled[1 - side].sum()) * step,
                           trace=traces[k].hexdigest())
        pending &= ~done
        if not pending.any():
            return rows
    raise RuntimeError("match did not terminate within the decision budget")


def evaluate(policy, opponent, **options):
    blue = leg((policy, opponent), 0, **options)
    red = leg((opponent, policy), 1, **options)
    return [row for pair in zip(blue, red, strict=True) for row in pair]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--policy", type=Path, required=True)
    parser.add_argument("--opponent", default="self", help="self, baseline, or a second weights file")
    parser.add_argument("--only", help="comma-separated player indices for each policy, default all")
    parser.add_argument("--count", type=int, default=4, help="paired seeds, two matches each")
    parser.add_argument("--seconds", type=int, default=8)
    parser.add_argument("--threads", type=int, default=2)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    if args.count < 1 or args.threads < 1 or not 4 <= args.seconds <= 300:
        parser.error("count and threads must be positive, seconds must be 4..300")
    if args.seed < 0 or args.seed + 2 * args.count > 2**32:
        parser.error("initial and reset seeds must fit u32")
    try:
        slots = list(range(TEAM)) if args.only is None else list(map(int, args.only.split(",")))
    except ValueError:
        parser.error("expected comma-separated player indices")
    if len(set(slots)) != len(slots) or not all(0 <= i < TEAM for i in slots):
        parser.error("player indices must be unique and in 0..10")
    other = args.policy if args.opponent == "self" else Path(args.opponent)
    if args.out.resolve() in (args.policy.resolve(), other.resolve()):
        parser.error("output would overwrite weights")
    torch.set_num_threads(1)
    policy = load(args.policy)
    opponent = None if args.opponent == "baseline" else load(other)
    opt = dict(seed=args.seed, count=args.count, seconds=args.seconds, slots=slots)
    rows = evaluate(policy, opponent, threads=args.threads, **opt)
    if args.threads > 1 and rows != evaluate(policy, opponent, threads=1, **opt):
        raise RuntimeError("parallel and serial match traces differ")
    margin = [r["policy_points"] - r["opponent_points"] for r in rows]
    summary = dict(wins=sum(x > 0 for x in margin), draws=margin.count(0),
                   losses=sum(x < 0 for x in margin), points_difference=sum(margin))
    report = dict(policy=str(args.policy), opponent=args.opponent, composure=True,
                  games=len(rows), rows=rows, summary=summary, threads=args.threads,
                  serial_checked=args.threads > 1, **opt)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print(f"Self-play OK: {len(rows)} games, {summary}")


if __name__ == "__main__":
    main()
