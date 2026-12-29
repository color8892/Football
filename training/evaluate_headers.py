"""Paired evaluation of a train.Policy checkpoint on the four header drills.

Reserve the --count seeds starting at --seed outside training. Each level
uses the same seed range for both sides of the comparison. Equal match time
can yield different delivery counts, so compare paired episodes, not tries.
"""
import argparse
import json
import math
from pathlib import Path

import numpy as np
import torch

import football_sim
from football_env import BUILT_IN, SIGNALS, TEAM, FootballEnv
from train import PENDING, Policy, tensor


LEVELS = tuple(f"header-{n}" for n in range(1, 5))
# Env::observe: ten player features, eleven shirt flags, then the ball.
SINCE = TEAM + 28


def orders(policy, obs, mask, only, device):
    """One blue side. Negative act delegates the complete order to the simulator."""
    out = np.tile(BUILT_IN, (len(obs), 1, TEAM, 1))
    if policy is not None:
        o = tensor(obs[:, 0, only, :], device)
        m = tensor(mask[:, 0, only, :], device)
        choice = policy.sample(policy.heads(o, m), calm=True)
        out[:, 0, only, :] = choice.cpu().numpy()
    return out


def replay(actions, start, args, first):
    """Reapply the exact first row, avoiding any batch-dependent network rounding."""
    stream = iter(actions)
    text = football_sim.record(lambda *_: next(stream), seconds=args.seconds,
                               start=start, blue="balanced", red="balanced",
                               seed=args.seed, composure=True,
                               aerial_ai=getattr(args, "aerial_ai", 0), **getattr(args, "env", {}))
    outcome = json.loads(text)["outcome"]
    mechanics = outcome["mechanics"]
    if (next(stream, None) is not None or outcome["score"][0] != first["points"]
            or mechanics["headed_goals"][0] != first["headed_goals"]
            or mechanics["deliveries"][0] != first["delivery_counter"]
            or sum(e["kind"] == "drill" for e in outcome["events"]) != first["attempts"]):
        raise RuntimeError(f"Record diverged from batch for {start} seed {args.seed}")
    contacts = []
    for hit in outcome["contacts"]:
        if hit["action"] != "header" or hit["player"] >= TEAM:
            continue
        head = hit.get("heading") or {}
        contacts.append(dict(tick=hit["tick"], player=hit["player"],
                             selected=hit["player"] in args.only, zone=head.get("zone"),
                             technique=head.get("technique"), timing=head.get("timing"),
                             speed_mps=math.hypot(*hit["after"])))
    return dict(seed=args.seed, blue_headers=contacts,
                selected_headers=sum(c["selected"] for c in contacts))


def run(args, start, policy, *, controller=None):
    env = FootballEnv(args.count, start=start, seconds=args.seconds, seed=args.seed,
                      threads=args.threads, composure=True,
                      aerial_ai=getattr(args, "aerial_ai", 0), **getattr(args, "env", {}))
    obs, mask = env.reset()
    ended = np.zeros(args.count, bool)
    signals = np.zeros((args.count, len(SIGNALS)))
    scores = np.zeros(args.count)
    attempts = np.zeros(args.count, int)
    selected = np.zeros(args.count, int)
    on_selected = np.zeros(args.count, bool)
    selected_goals = np.zeros(args.count, int)
    actions = []
    while not ended.all():
        # In a header drill the first observation after release is one
        # physics tick in. Other players can also win the ensuing contest.
        just_served = (~ended & (obs[:, 0, 0, SINCE] <= 1.01 / 360)
                       & obs[:, 0, :, PENDING].any(axis=-1))
        receiver = obs[:, 0, args.only, PENDING].any(axis=-1)
        attempts += just_served
        selected += just_served & receiver
        on_selected[just_served] = receiver[just_served]
        out = (orders(policy, obs, mask, args.only, args.device) if controller is None
               else controller(obs, mask))
        if not ended[0]:
            actions.append(out[0].tobytes())
        obs, mask, _, done, info = env.step(out)
        # Pitches starts another episode immediately on done. Ignore it.
        signals[~ended] += info["signals"][~ended, 0]
        headed = info["signals"][:, 0, SIGNALS.index("headed")]
        selected_goals += (~ended & on_selected) * headed.astype(int)
        scores[done & ~ended] = info["score"][done & ~ended, 0]
        ended |= done

    rows = []
    for i, row in enumerate(signals):
        totals = dict(zip(SIGNALS, row))
        if totals["goals"] != scores[i]:
            raise RuntimeError("Point signals disagree with terminal score")
        # Env::new releases the first cross before any signal. The official
        # counter voids a try interrupted by half-time, but includes the last
        # delivery even if the final whistle sounds before contact.
        if not 0 <= totals["headed"] <= attempts[i]:
            raise RuntimeError("Invalid attempt count in header drill")
        rows.append(dict(attempts=int(attempts[i]), delivery_counter=int(totals["deliveries"]) + 1,
                         selected_starts=int(selected[i]), selected_play_goals=int(selected_goals[i]),
                         headed_goals=int(totals["headed"]), points=int(scores[i]),
                         goals=int(scores[i] - totals["headed"])))
    return rows, replay(actions, start, args, rows[0])


def summarize(pairs):
    def totals(name):
        counts = {k: sum(p[name][k] for p in pairs) for k in pairs[0][name]}
        counts["headed_goals_per_attempt"] = counts["headed_goals"] / counts["attempts"]
        counts["selected_play_rate"] = (counts["selected_play_goals"] / counts["selected_starts"]
                                        if counts["selected_starts"] else None)
        return counts

    policy, builtin = totals("policy"), totals("builtin")
    diff = [p["policy"]["headed_goals"] - p["builtin"]["headed_goals"] for p in pairs]
    return dict(policy=policy, builtin=builtin, paired=dict(
        count=len(pairs), more=sum(d > 0 for d in diff), same=diff.count(0),
        fewer=sum(d < 0 for d in diff), mean_headed_goal_delta=sum(diff) / len(diff),
        rate_delta=policy["headed_goals_per_attempt"] - builtin["headed_goals_per_attempt"]))


@torch.inference_mode()
def evaluate(args):
    torch.set_num_threads(args.threads)
    policy = Policy().to(args.device)
    policy.restore(args.policy, args.device)
    policy.reflex = args.reflex
    policy.eval()
    levels, all_pairs = {}, []
    for start in LEVELS:
        base, base_sample = run(args, start, None)
        trained, sample = run(args, start, policy)
        pairs = [dict(seed=args.seed + i, builtin=b, policy=p)
                 for i, (b, p) in enumerate(zip(base, trained, strict=True))]
        levels[start] = dict(**summarize(pairs), episodes=pairs,
                             physical_sample=dict(builtin=base_sample, policy=sample))
        all_pairs.extend(pairs)
    return dict(policy_path=str(args.policy), composure=True, only=args.only, reflex=args.reflex,
                count=args.count, seed=args.seed, seconds=args.seconds, device=args.device,
                threads=args.threads, levels=levels, overall=summarize(all_pairs),
                notes=[
                    "Blue team totals include teammates on built-in orders. A headed goal is two points.",
                    "Attempts count all observed drill releases including interrupted tries. The simulator delivery counter voids a start at half-time.",
                    "Selected play goals are blue headed goals on deliveries to the specified shirts, regardless of the final scorer.",
                    "Physical samples replay the first paired seed only. Deltas are policy minus builtin.",
                ])


def only_players(value):
    try:
        players = [int(s) for s in value.split(",")]
    except ValueError as exc:
        raise argparse.ArgumentTypeError("expected comma-separated player numbers") from exc
    if any(i < 1 or i >= TEAM for i in players):
        raise argparse.ArgumentTypeError("outfield players must be numbered 1 through 10")
    if len(set(players)) != len(players):
        raise argparse.ArgumentTypeError("duplicate player number")
    return players


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--policy", type=Path, required=True)
    parser.add_argument("--only", type=only_players, default="9,10",
                        help="comma-separated blue outfield players, e.g. 9,10 or 1,2,3,4,5,6,7,8,9,10")
    parser.add_argument("--count", type=int, default=16, help="paired seeds per drill")
    parser.add_argument("--seconds", type=int, default=30)
    parser.add_argument("--seed", type=int, default=900001, help="first reserved evaluation seed")
    parser.add_argument("--threads", type=int, default=1)
    parser.add_argument("--device", default="cpu")
    parser.add_argument("--reflex", action="store_true",
                        help="keep running and aiming learned, delegate jump timing to physics")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    if args.count < 1 or args.threads < 1 or not 4 <= args.seconds <= 300:
        parser.error("count and threads must be positive and seconds must be 4..300")
    if args.seed < 0 or args.seed + args.count > 2**32:
        parser.error("evaluation seeds must fit in u32")
    if args.policy.resolve() == args.out.resolve():
        parser.error("the report path must differ from the checkpoint")
    report = evaluate(args)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print(json.dumps(report["overall"], allow_nan=False))


if __name__ == "__main__":
    main()
