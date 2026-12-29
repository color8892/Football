"""Teach one policy to play all eleven positions of a team.

First it copies the built-in tactics (imitate), then it improves on them by
playing (improve: PPO with a reward shared by the whole team).

    python3 training/train.py imitate --out target/policy.pt
    python3 training/train.py improve --policy target/policy.pt --out target/better.pt
    python3 training/train.py evaluate --policy target/better.pt
    python3 training/train.py replay --policy target/better.pt --out target/ai-demo.json

Or teach it nothing (selfplay): eleven players who start by moving at random,
know only what the rules allow, and play against earlier selves. Goals and the
result are all that counts.

    python3 training/train.py selfplay --out target/self.pt
"""
import argparse
import copy
import json
import math
import os
from pathlib import Path
import tempfile
import time

import numpy as np
import torch
from torch import nn
from torch.nn import functional as F

import football_sim
from football_env import ACTION, ACTS, BUILT_IN, JUMPS, MASK, OBS, POWERS, REWARDS, SIGNALS, TEAM, WINNING, FootballEnv

# Wanted velocity (two numbers), then one choice each: sprint, act,
# receiver, jump, power of a header.
HEADS = [2, 2, len(ACTS), TEAM, len(JUMPS), len(POWERS)]
BALL = slice(TEAM + 10, TEAM + 12)  # in an observation: way to the ball, in 30 m
PENDING = TEAM + 22  # Env::observe: intended recipient while the ball is travelling
AIMED = torch.tensor([a in ("pass", "through", "long", "cross") for a in ACTS])


def net(out):
    return nn.Sequential(nn.Linear(OBS, 512), nn.LayerNorm(512), nn.ReLU(),
                         nn.Linear(512, 512), nn.ReLU(), nn.Linear(512, 256), nn.ReLU(),
                         nn.Linear(256, out))


class Policy(nn.Module):
    """The same weights for every player. The observation says who they are."""

    def __init__(self):
        super().__init__()
        self.reflex = False  # leave every jump to the body
        self.actor, self.critic = net(sum(HEADS)), net(1)
        self.spread = nn.Parameter(torch.full((2,), -2.0))  # log deviation of the run

    def heads(self, obs, mask):
        if self.reflex:
            mask = mask.clone()
            jumps = len(ACTS) + TEAM
            mask[..., jumps + 1:jumps + len(JUMPS)] = 0
        run, sprint, *picks = self.actor(obs).split(HEADS, -1)
        return [run, sprint, *(x.masked_fill(m == 0, -1e9)
                               for x, m in zip(picks, mask.split(HEADS[2:], -1)))]

    def restore(self, path, device):
        """Weights from a file. Older models lack the last orders (when to jump,
        how hard to head) and the last things to see (time in the air, where the
        ball comes down). They go on without them."""
        state = torch.load(path, map_location=device, weights_only=True)
        check_weights(state)
        for name in ("actor", "critic"):
            first = state[f"{name}.0.weight"]
            state[f"{name}.0.weight"] = F.pad(first, (0, OBS - first.shape[1]))
        new = sum(HEADS) - state["actor.7.bias"].shape[0]
        if new:
            state["actor.7.weight"] = F.pad(state["actor.7.weight"], (0, 0, 0, new))
            # Mostly as before, with a try now and then.
            state["actor.7.bias"] = torch.cat([state["actor.7.bias"], torch.tensor(
                [0.0, -2.0, -2.0, 0.0, -2.0, -2.0, -2.0][-new:], device=device)])
        self.load_state_dict(state)

    def log_prob(self, heads, choice):
        """Choice: across, ahead, sprint, act, mate, jump, power - just as in an order."""
        run = torch.distributions.Normal(heads[0], self.spread.exp())
        total = run.log_prob(choice[..., :2]).sum(-1)
        picks = choice[..., 2:].long()
        for i, x in enumerate(heads[1:]):
            each = F.log_softmax(x, -1).gather(-1, picks[..., i:i + 1]).squeeze(-1)
            # A receiver only matters for a pass.
            total = total + (each * AIMED.to(x.device)[picks[..., 1]] if i == 2 else each)
        return total

    def distance(self, heads, old):
        """How far play has moved from another policy's heads (KL divergence)."""
        apart = ((heads[0] - old[0]) ** 2 / (2 * self.spread.detach().exp() ** 2)).sum(-1)
        for x, y in zip(heads[1:], old[1:]):
            y = F.log_softmax(y, -1)
            apart = apart + (y.exp() * (y - F.log_softmax(x, -1)).clamp(-20, 20)).sum(-1)
        return apart.mean()

    def shut(self, heads, mask, floor):
        """How far acts that are allowed have sunk below the least chance `floor`,
        as a logarithm. Unlike the entropy, or a random act now and then, its pull
        does not fade as the chance goes to nothing."""
        legal = mask[..., :len(ACTS)] > 0
        short = (math.log(floor) - F.log_softmax(heads[2], -1)).clamp(min=0)
        return (short * legal).sum(-1).mean()

    def sample(self, heads, calm=False):
        """Calm: the best guess instead of a try."""
        def pick(x):
            if calm:
                return x.argmax(-1)
            # Gumbel noise. A masked choice can never win.
            return (x - torch.log(-torch.log(torch.rand_like(x).clamp(1e-9, 1 - 1e-7)))).argmax(-1)
        run = heads[0] if calm else heads[0] + torch.randn_like(heads[0]) * self.spread.exp()
        return torch.cat([run, torch.stack([pick(x) for x in heads[1:]], -1).float()], -1)


def tensor(x, device):
    return torch.from_numpy(np.array(x)).to(device)


def check_weights(state):
    if not torch.stack([torch.isfinite(x).all() for x in state.values()]).all().item():
        raise FloatingPointError("Policy contains non-finite weights. Use an earlier checkpoint.")


def update(loss, opt, parameters, limit, iteration):
    if not torch.isfinite(loss).item():
        raise FloatingPointError(f"Non-finite loss at iteration {iteration}. Check rewards and learning rate.")
    opt.zero_grad()
    loss.backward()
    nn.utils.clip_grad_norm_(parameters, limit, error_if_nonfinite=True)
    opt.step()


def make(args, **kw):
    kw = {"seconds": args.seconds, "start": args.start, "red": args.red, "seed": args.seed,
          "threads": args.threads,
          "rewards": args.rewards, "active_body": args.active_body,
          "full_physics": args.full_physics, "realistic_physics": args.realistic_physics,
          "calibrated": args.calibrated, "contact_physics": args.contact_physics,
          "match_tuning": args.match_tuning, "realism_pass": args.realism_pass,
          "composure": args.composure, "cross_style": args.cross_style, **kw}
    return FootballEnv(args.count, **kw)


def decide(args, policy, obs, mask, calm=False):
    """Orders of a policy, with some players left to the built-in tactics."""
    out = policy.sample(policy.heads(obs, mask), calm)
    out[..., args.built_in, :] = torch.from_numpy(BUILT_IN).to(out.device)
    return out


def imitation_batch(full, batch, device, receivers, share):
    # Retain ordinary examples even during a receiving drill. Sample with
    # replacement, just like the uniform replay buffer.
    n = min(batch, full)
    focused = int(n * share) if receivers is not None and receivers.numel() else 0
    ordinary = torch.randint(full, (n - focused,), device=device)
    if not focused:
        return ordinary
    index = torch.randint(receivers.numel(), (focused,), device=device)
    return torch.cat((ordinary, receivers[index]))


def imitate(args, policy, device):
    env = make(args)
    opt = torch.optim.Adam(policy.actor.parameters(), 1e-3)
    obs, mask = env.reset()
    first = copy.deepcopy(policy) if args.only else None
    # The last iterations, kept where the learning happens.
    size = args.count * TEAM
    memory = min(args.memory, args.iterations)
    shape = (memory, args.steps, size)
    half = torch.float16 if device != "cpu" else torch.float32
    O, M, E = (torch.zeros(*shape, k, dtype=half, device=device) for k in (OBS, MASK, ACTION))
    began = time.monotonic()
    for it in range(args.iterations):
        for group in opt.param_groups:
            group["lr"] = 1e-3 * (0.05 + 0.95 * math.cos(it / args.iterations * math.pi / 2))
        # Watch the built-in side first, then play and ask what it would do.
        student = it / max(1, args.iterations * 0.4)
        lead = np.random.random((args.count, 1, 1, 1)) < student
        slot = it % memory
        for t in range(args.steps):
            with torch.no_grad():
                o, m = tensor(obs, device), tensor(mask, device)
                own = policy.sample(policy.heads(o, m)).cpu().numpy()
            obs, mask, _, _, info = env.step(np.where(lead, own, BUILT_IN))
            show = info["expert"]
            if first:
                # The others go on as they were.
                with torch.no_grad():
                    o, m = tensor(obs, device), tensor(mask, device)
                    stay = first.sample(first.heads(o, m), calm=True).cpu().numpy()
                stay[..., args.only, :] = show[..., args.only, :]
                show = stay
            for store, x in zip((O, M, E), (obs, mask, show)):
                store[slot, t] = tensor(x, device).view(size, -1)
        full = min(it + 1, memory) * args.steps * size
        receivers = None
        if args.receiver_share:
            eligible = O.view(-1, OBS)[:full, PENDING] > 0
            if args.only:
                eligible = eligible.view(-1, TEAM)
                eligible[:, [i for i in range(TEAM) if i not in args.only]] = False
            receivers = eligible.flatten().nonzero().flatten()
        total, right = torch.zeros(2, 4, device=device)
        for _ in range(args.updates):
            pick = imitation_batch(full, args.batch, device, receivers, args.receiver_share)
            o, m, e = (x.view(-1, x.shape[-1])[pick].float() for x in (O, M, E))
            heads = policy.heads(o, m)
            picks = e[:, 2:].long()
            # What to do with the ball only counts for the player who has it.
            on = m[:, 1] > 0
            use = [torch.ones_like(on), on, on & AIMED.to(device)[picks[:, 1]]]
            miss = (heads[0] - e[:, :2]).norm(dim=-1)
            # Precise steps matter most around the ball.
            near = 1 + 4 * (o[:, 35:37].norm(dim=-1) < 3)
            loss = 5 * (F.smooth_l1_loss(heads[0], e[:, :2], reduction="none", beta=0.1)
                        .sum(-1) * near).mean()
            total[0] += len(o)
            right[0] += (miss < 0.25).sum()
            for i, (x, u) in enumerate(zip(heads[1:], use)):
                each = F.cross_entropy(x, picks[:, i], reduction="none").clamp(max=20)
                loss = loss + (each * u).sum() / u.sum().clamp(min=1)
                total[i + 1] += u.sum()
                right[i + 1] += ((x.argmax(-1) == picks[:, i]) & u).sum()
            update(loss, opt, policy.actor.parameters(), 1.0, it + 1)
        if it % 10 == 9 or it == args.iterations - 1:
            save(args, policy)
        if it == 0 or it % 10 == 9 or it == args.iterations - 1:
            agrees = " ".join(f"{name} {hit / n:.0%} ({n})" if n else f"{name} n/a (0)"
                              for name, hit, n in zip(("run", "sprint", "act", "receiver"),
                                                      right.tolist(), map(int, total.tolist())))
            print(f"imitate {it + 1}/{args.iterations} {time.monotonic() - began:.1f}s "
                  f"buffer={full} loss {loss.item():.4f} agrees: {agrees}", flush=True)


def save(args, policy):
    """Keep --policy compatible and never truncate a working checkpoint."""
    if not args.out:
        return
    state = policy.state_dict()
    check_weights(state)
    path = Path(args.out)
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = tempfile.NamedTemporaryFile(dir=path.parent, prefix=f".{path.name}.", delete=False)
    try:
        with tmp:
            torch.save(state, tmp)
            tmp.flush()
            os.fsync(tmp.fileno())
        os.replace(tmp.name, path)
    finally:
        Path(tmp.name).unlink(missing_ok=True)


def keep(policy):
    """An earlier self, kept in main memory."""
    return {k: v.detach().cpu().clone() for k, v in policy.state_dict().items()}


class Spells:
    """Now and then a player has to do without some acts for a while.

    One odd decision among many teaches little: carrying the ball only pays when
    it goes on for seconds. During a spell every act is ruled out with even
    chances, whatever it is, so nothing is taught about which one is right."""

    def __init__(self, count, longest, seed):
        self.dice, self.longest = np.random.default_rng(seed), max(1, int(10 * longest))
        self.out = np.zeros((count, TEAM, len(ACTS)), bool)
        self.left = np.zeros((count, TEAM), int)
        self.share = 0.5  # of the time that something is ruled out
        self.next(np.ones(count, bool))

    def next(self, over):
        """One decision later. `over`: matches in which a new try begins."""
        self.left = np.where(over[:, None], 0, self.left - 1)
        new = self.left <= 0
        free = self.dice.random(new.shape) >= self.share
        out = (self.dice.random(self.out.shape) < 0.5) & ~free[..., None]
        self.out = np.where(new[..., None], out, self.out)
        self.left = np.where(new, self.dice.integers(1, self.longest + 1, new.shape), self.left)

    def apply(self, mask):
        """The choices left, or all of them where nothing would be left."""
        acts = mask[..., :len(ACTS)]
        less = acts * ~self.out[:, None]
        mask = mask.copy()
        mask[..., :len(ACTS)] = np.where(less.any(-1, keepdims=True), less, acts)
        return mask


def improve(args, policy, device):
    # In the first matches red is an earlier self, in the rest the built-in side.
    # Several earlier selves take turns, so that no single trick is enough.
    args.explore = args.explore or 0.01
    mirror = int(args.count * (args.mirror or 0))
    shown = mirror % args.count  # the log is about matches with the built-in side, if any
    env = make(args, both=mirror > 0)
    sides = 1
    # Reward alone soon trades passing for hopeful shots. Staying close to the
    # play it started from keeps the team a team.
    first = copy.deepcopy(policy)
    rival = copy.deepcopy(policy)
    past = [keep(policy)]
    begin = np.array([{**REWARDS, **args.rewards}[k] for k in SIGNALS], np.float32)
    goal = np.array([args.win * WINNING[k] for k in SIGNALS], np.float32)
    recent = []
    # Every run at the keeper stands alone. If the next one counted too, a quick
    # shot from anywhere would pay, because it gives more tries. Starts take turns
    # every four matches.
    starts = args.start.split(",")
    alone = np.array([starts[k // 4 % len(starts)].startswith(("solo", "guard", "duo", "feed")) for k in range(args.count)])
    # Decisions left in which nobody may kick, in most of these runs. Whoever
    # shoots at once never finds out what carrying the ball is good for.
    dice = np.random.default_rng(args.seed)

    def wait():
        return (alone * (dice.random(args.count) < 0.8) * dice.uniform(0, 10 * args.hold, args.count)).astype(int)
    held = wait()
    spells = Spells(args.count, args.spell, args.seed) if args.spell else None
    kicks = slice(1, len(ACTS))
    learners = [k for k in range(TEAM) if k not in args.built_in]
    opt = torch.optim.Adam([{"params": [*policy.actor.parameters(), policy.spread], "lr": args.lr},
                            {"params": policy.critic.parameters(), "lr": 1e-3}])
    both, both_mask = env.reset()
    obs, mask = both[:, :1], both_mask[:, :1]
    gamma, lam = args.gamma, 0.95
    began = time.time()
    spent = np.zeros(3)  # playing, choosing orders, learning
    trained = 0
    for it in range(args.iterations):
        # The critic learns the value of the present play before it is changed.
        warm = it < args.warm
        # Both helps also spoil good play: an odd kick ends most long runs. So
        # they go once they have done their work.
        aid = 1.0
        if args.fade:
            begins, ends = args.fade
            aid = float(np.clip((ends - (it + 1) / args.iterations) / (ends - begins), 0, 1))
        floor = args.floor * aid
        if spells:
            spells.share = 0.5 * aid
        if it % args.refresh == 0:
            past.append(keep(policy))
        if mirror:
            rival.load_state_dict(past[-1 if np.random.random() < 0.5 else
                                       np.random.randint(len(past))])
        if args.win:
            # From rewards for playing well to the result alone.
            share = min(1.0, it / max(1, args.iterations * args.shift))
            env.weights = (1 - share) * begin + goal
        shape = (args.steps, args.count, sides, TEAM)
        O = torch.empty(*shape, OBS, device=device)
        M = torch.empty(*shape, MASK, device=device)
        C = torch.empty(*shape, ACTION, device=device)
        P = torch.empty(*shape, device=device)
        V = torch.empty(args.steps + 1, *shape[1:], device=device)
        R = torch.empty(args.steps, args.count, sides, device=device)
        D = torch.empty(args.steps, args.count, device=device)
        signals = 0
        start, played = time.time(), 0.0
        with torch.no_grad():
            for t in range(args.steps):
                O[t] = tensor(obs, device)
                M[t] = tensor(spells.apply(mask) if spells else mask, device)
                # A spell can forbid Keep. While all kicks are held back
                # Keep must remain legal, or sampling has no valid action.
                if args.hold:
                    waiting = tensor(held > 0, device)
                    M[t][waiting, ..., kicks] = 0
                    M[t][waiting, ..., 0] = 1
                heads = policy.heads(O[t], M[t])
                C[t] = policy.sample(heads)
                P[t] = policy.log_prob(heads, C[t])
                V[t] = policy.critic(O[t]).squeeze(-1)
                # On CPU numpy shares storage with C. Keep the sampled order
                # paired with its old log probability in the rollout.
                out = C[t].cpu().numpy()
                if C.device.type == "cpu" and args.built_in:
                    out = out.copy()
                out[:, :, args.built_in] = BUILT_IN
                if mirror:
                    them = decide(args, rival, tensor(both[:, 1], device),
                                  tensor(both_mask[:, 1], device)).cpu().numpy()
                    them[mirror:] = BUILT_IN
                    out = np.concatenate([out, them[:, None]], 1)
                tick = time.time()
                both, both_mask, reward, done, info = env.step(out)
                played += time.time() - tick
                obs, mask, reward = both[:, :1], both_mask[:, :1], reward[:, :1]
                over = done | alone & (info["signals"][:, 0, SIGNALS.index("deliveries")] > 0)
                held = np.where(over, wait(), held - 1)
                if spells:
                    spells.next(over)
                R[t], D[t] = tensor(reward, device), tensor(over, device).float()
                signals = signals + info["signals"][shown:, 0].sum(0)
            V[-1] = policy.critic(tensor(obs, device)).squeeze(-1)
            A = torch.empty_like(P)
            last = 0
            for t in reversed(range(args.steps)):
                live = (1 - D[t])[:, None, None]
                delta = R[t][..., None] + gamma * V[t + 1] * live - V[t]
                last = A[t] = delta + gamma * lam * live * last
            G = A + V[:-1]
        middle = time.time()
        flat = [x[:, :, :, learners].flatten(0, 3) for x in (O, M, C, P, A, G)]
        if args.near:
            # Those far from the ball had no part in what happened.
            close = flat[0][:, BALL].norm(dim=-1) * 30 < args.near
            flat = [x[close] for x in flat]
        samples = len(flat[0])
        # Normalize over the rollout, so even a final minibatch of one has a
        # useful advantage. A single eligible player keeps the raw advantage.
        if samples > 1:
            a = flat[4]
            flat[4] = (a - a.mean()) / (a.std(unbiased=False) + 1e-6)
        kls, errors = [], []
        for _ in range(args.epochs if samples else 0):
            for pick in torch.randperm(samples, device=device).split(args.batch):
                o, m, c, p, a, g = (x[pick] for x in flat)
                value = F.mse_loss(policy.critic(o).squeeze(-1), g)
                loss = value
                if not warm:
                    heads = policy.heads(o, m)
                    new = policy.log_prob(heads, c)
                    ratio = (new - p).exp()
                    gain = torch.min(ratio * a, ratio.clamp(0.8, 1.2) * a).mean()
                    spread = sum(-(F.softmax(x, -1) * F.log_softmax(x, -1)).sum(-1).mean()
                                 for x in heads[1:])
                    loss = value - gain - args.entropy * spread
                    if floor:
                        loss = loss + 0.1 * policy.shut(heads, m, floor)
                    if args.anchor:
                        with torch.no_grad():
                            old = first.heads(o, m)
                        loss = loss + args.anchor * policy.distance(heads, old)
                    kls.append(((ratio - 1) - (new - p)).mean().item())
                update(loss, opt, policy.parameters(), 0.5, it + 1)
                # Runs that hardly vary teach nothing new.
                with torch.no_grad():
                    policy.spread.clamp_(min=math.log(args.explore))
                errors.append(value.item())
            if kls and np.mean(kls[-8:]) > 0.03:
                break
        spent += played, middle - start - played, time.time() - middle
        recent.append(signals)
        trained += len(errors)
        if not samples:
            print(f"{args.job} {it + 1}/{args.iterations} skipped: no players within "
                  f"--near {args.near:g}m", flush=True)
        if it == args.iterations - 1 and not trained:
            raise ValueError("No PPO samples selected. Increase --near or use --near 0 for all players.")
        if it % 10 == 9 or it == args.iterations - 1:
            if trained:
                save(args, policy)
        if it == 0 or it % 10 == 9 or it == args.iterations - 1:
            minutes = args.steps * (args.count - shown) / 600 * len(recent)
            signals, recent = sum(recent), []
            kl = f"{np.mean(kls):.5f}" if kls else "n/a"
            error = f"{np.mean(errors):.5f}" if errors else "n/a"
            print(f"{args.job} {it + 1}/{args.iterations} {time.time() - began:.1f}s "
                  f"{'critic' if warm else 'ppo'} samples={samples} updates={len(errors)} "
                  "per minute: " + " ".join(
                f"{k} {v / minutes:.3f}" for k, v in zip(SIGNALS, signals))
                + f"  kl {kl} value error {error}"
                f"  time {' / '.join(f'{x:.0%}' for x in spent / max(spent.sum(), 1e-9))}",
                flush=True)


def selfplay(args, policy, device):
    """No examples, no built-in players and no reward for style."""
    args.built_in, args.anchor, args.warm = [], 0.0, 0
    args.mirror = 1.0 if args.mirror is None else args.mirror
    args.explore = args.explore or 0.2
    args.rewards = {**dict.fromkeys(REWARDS, 0.0), "goals": 1.0, "conceded": -1.0,
                    **args.rewards}
    if not args.policy:
        # Every choice equally likely, and runs in all directions.
        with torch.no_grad():
            policy.actor[-1].weight *= 0.01
            policy.actor[-1].bias.zero_()
            policy.spread.fill_(-0.5)
    # Kicking every other moment never gets a player anywhere.
    with torch.no_grad():
        policy.actor[-1].bias[sum(HEADS[:2]) + 1:sum(HEADS[:3])] -= args.patient
        # What it never does any more it cannot learn about.
        for act, x in args.urge.items():
            policy.actor[-1].bias[sum(HEADS[:2]) + ACTS.index(act)] += x
    improve(args, policy, device)


def practice(args):
    """One kind of situation again and again instead of whole matches."""
    return args.start == "corner" or args.start.startswith(("header", "solo", "guard", "duo", "feed"))


def evaluate(args, policy, device):
    """Whole short matches from the kickoff, against the built-in tactics."""
    result = {}
    for red in args.red.split(","):
        for name in args.whom.split(","):
            env = make(args, start=args.start if practice(args) else "kickoff", red=red, seed=args.seed + 900_000)
            obs, mask = env.reset()
            ended = np.zeros(args.count, bool)
            score, signals = np.zeros((args.count, 2)), 0
            while not ended.all():
                if name == "policy":
                    with torch.no_grad():
                        out = decide(args, policy, tensor(obs, device), tensor(mask, device),
                                     calm=True).cpu().numpy()
                else:
                    out = np.tile(BUILT_IN, (args.count, 1, TEAM, 1))
                obs, mask, _, done, info = env.step(out)
                signals = signals + info["signals"][~ended, 0].sum(0)
                score[done & ~ended] = info["score"][done & ~ended]
                ended |= done
            diff = score[:, 0] - score[:, 1]
            per = 5400 / args.seconds
            error = diff.std() / math.sqrt(args.count) * per
            # A draw goes to penalties, which are even: half a win.
            points = (np.sign(diff) + 1) / 2
            result[red, name] = points.mean()
            if practice(args):
                # A new one means the last is over. The final whistle cuts one
                # short in every match, and the first is not reported: even.
                taken = signals[SIGNALS.index("deliveries")]
                headed = signals[SIGNALS.index("headed")]
                if taken == 0:
                    print(f"{name:9} v {red:8} no completed deliveries. Increase --seconds.",
                          flush=True)
                    continue
                rate = signals[0] / taken
                print(f"{name:9} v {red:8} {taken:.0f} tries. In 100: scored"
                      f" {100 * rate:.1f} +- {100 * math.sqrt(rate / taken):.1f},"
                      f" conceded {100 * signals[1] / taken:.1f}, headed goals"
                      f" {100 * headed / taken:.1f}, shots {100 * signals[4] / taken:.0f}",
                      flush=True)
                continue
            print(f"{name:9} v {red:8} wins {points.mean():.1%}"
                  f" +- {points.std() / math.sqrt(args.count):.1%}"
                  f" (won {(diff > 0).mean():.0%} drawn {(diff == 0).mean():.0%})"
                  f"  per 90 min goals {score[:, 0].mean() * per:.2f}"
                  f" conceded {score[:, 1].mean() * per:.2f}"
                  f" difference {diff.mean() * per:+.2f} +- {error:.2f}"
                  f"  shots {signals[4] / args.count * per:.1f}"
                  f" passes completed {signals[3] / args.count * per:.0f}"
                  f" headed goals {signals[SIGNALS.index('headed')] / args.count * per:.2f}",
                  flush=True)
    return result


def replay(args, policy, device):
    def act(obs, mask):
        with torch.no_grad():
            o = tensor(np.frombuffer(obs, np.float32).reshape(-1, OBS), device)
            m = tensor(np.frombuffer(mask, np.float32).reshape(-1, MASK), device)
            return decide(args, policy, o, m, calm=True).cpu().numpy().tobytes()
    text = football_sim.record(act, seconds=min(args.seconds, 300),
                               start=args.start if practice(args) else "kickoff",
                               blue="balanced", red=args.red, seed=args.seed,
                               active_body=args.active_body, full_physics=args.full_physics,
                               realistic_physics=args.realistic_physics, calibrated=args.calibrated,
                               contact_physics=args.contact_physics, match_tuning=args.match_tuning,
                               realism_pass=args.realism_pass, composure=args.composure,
                               cross_style=args.cross_style)
    # Its name on the front page of the viewer.
    style = {"balanced": "平衡", "press": "高壓逼搶", "counter": "反擊", "wide": "邊路"}[args.red]
    text = json.dumps({"title": f"AI vs {style}", "start": args.start}, ensure_ascii=False)[:-1] + "," + text[1:]
    with open(args.out, "w", encoding="utf-8") as f:
        f.write(text)
    print("wrote", args.out)


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("job", choices=["imitate", "improve", "selfplay", "evaluate", "replay"])
    ap.add_argument("--policy")
    ap.add_argument("--out")
    ap.add_argument("--count", type=int, default=256, help="matches side by side")
    ap.add_argument("--threads", type=int, help="FootballEnv simulation workers (default: automatic)")
    ap.add_argument("--iterations", type=int, default=150)
    ap.add_argument("--steps", type=int, default=64)
    ap.add_argument("--updates", type=int, default=60)
    ap.add_argument("--memory", type=int, default=30, help="iterations kept for imitation")
    ap.add_argument("--receiver-share", type=float, default=0.,
                    help="imitate: fraction of each batch reserved for intended recipients")
    ap.add_argument("--batch", type=int, default=16384)
    ap.add_argument("--epochs", type=int, default=3)
    ap.add_argument("--warm", type=int, default=10)
    ap.add_argument("--lr", type=float, default=1e-4)
    ap.add_argument("--entropy", type=float, default=0.002)
    ap.add_argument("--anchor", type=float, default=0.01,
                    help="cost of moving away from the first policy")
    ap.add_argument("--built-in", type=lambda s: [int(x) for x in s.split(",") if x],
                    default=[0], help="players left to the built-in tactics, 0 is the keeper."
                    " Empty: the policy plays all eleven")
    ap.add_argument("--only", type=lambda s: [int(x) for x in s.split(",") if x], default=[],
                    help="with imitate, teach only these players and keep the others as they are")
    ap.add_argument("--rewards", default={},
                    type=lambda s: {k: float(v) for k, v in (x.split("=") for x in s.split(","))},
                    help="changes to the reward, as in shots=-0.03,completed=0.02")
    ap.add_argument("--win", type=float, default=0.0,
                    help="reward for winning a match, and as much against losing one")
    ap.add_argument("--shift", type=float, default=0.7,
                    help="with --win, share of the training after which only the result counts")
    ap.add_argument("--gamma", type=float, default=0.995, help="weight of the next decision")
    ap.add_argument("--mirror", type=float,
                    help="share of matches against an earlier self: 0, with selfplay 1")
    ap.add_argument("--refresh", type=int, default=20, help="iterations between earlier selves")
    ap.add_argument("--near", type=float, default=0.0,
                    help="learn only from players this close to the ball, in metres")
    ap.add_argument("--explore", type=float,
                    help="least deviation of a run while learning, full speed being 1:"
                         " 0.01, with selfplay 0.2")
    ap.add_argument("--patient", type=float, default=0.0,
                    help="make kicks that much rarer at the start, as a logit")
    ap.add_argument("--urge", default={},
                    type=lambda s: {k: float(v) for k, v in (x.split("=") for x in s.split(","))},
                    help="make acts more likely at the start, as logits: pass=11,through=11")
    ap.add_argument("--floor", type=float, default=0.0,
                    help="least chance of every act that is allowed, while learning: 0.01")
    ap.add_argument("--spell", type=float, default=0.0,
                    help="now and then rule out some acts for up to so many seconds,"
                    " in training only")
    ap.add_argument("--fade", type=lambda s: [float(x) for x in s.split(",")], default=[],
                    help="shares of the training between which --floor and --spell die away:"
                    " 0.5,0.8. After that it is ordinary practice")
    ap.add_argument("--hold", type=float, default=0.0,
                    help="solo: in most runs no kick for up to so many seconds, in training only")
    ap.add_argument("--reflex", action="store_true", help="the AI may not decide when to jump")
    ap.add_argument("--whom", default="built-in,policy", help="sides to evaluate")
    ap.add_argument("--seconds", type=int, default=60)
    ap.add_argument("--start", default="open",
                    help="kickoff, open, attack, defend, corner, header-1 to header-4, header-dive, solo-1,"
                    " solo-2, guard-1, guard-2, duo, guard-duo, feed-1,"
                    " feed-2, or"
                    " several with commas")
    ap.add_argument("--red", default="balanced")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--active-body", action="store_true", help="enable live body drives")
    ap.add_argument("--full-physics", action="store_true",
                    help="include live drives, segment contacts, footing and advanced headers")
    ap.add_argument("--realistic-physics", action="store_true",
                    help="enable full physics with support, duels and contested headers")
    ap.add_argument("--calibrated", action="store_true",
                    help="realistic physics with pressure-aware AI passing and finishing")
    ap.add_argument("--contact-physics", action="store_true",
                    help="calibrated play with contact physics and second-ball reactions")
    ap.add_argument("--match-tuning", action="store_true",
                    help="contact physics with adjusted AI tempo, crossing, finishing and defending")
    ap.add_argument("--composure", action="store_true",
                    help="A155 possession, pressing, challenges and saves")
    ap.add_argument("--realism-pass", action="store_true",
                    help="A139 open-play physics, defensive decisions and tempo")
    ap.add_argument("--cross-style", choices=["driven", "half", "inswing", "outswing", "lofted"],
                    help="override open play and header-1 to header-4 deliveries in full physics")
    ap.add_argument("--device", default="cuda" if torch.cuda.is_available() else "cpu")
    args = ap.parse_args()
    for key in ("count", "threads", "iterations", "steps", "updates", "memory", "batch",
                "epochs", "refresh", "seconds"):
        n = getattr(args, key)
        if n is not None and n < 1:
            ap.error(f"--{key} must be positive")
    for key, value in vars(args).items():
        if isinstance(value, float) and not math.isfinite(value):
            ap.error(f"--{key} must be finite")
    if any(i not in range(TEAM) for i in args.built_in + args.only):
        ap.error(f"--built-in and --only require player indices 0..{TEAM - 1}")
    if args.job == "improve" and len(set(args.built_in)) == TEAM:
        ap.error("--built-in must leave at least one learner")
    if args.mirror is not None and not 0 <= args.mirror <= 1:
        ap.error("--mirror must be in [0, 1]")
    if not 0 <= args.receiver_share <= 1 or (args.receiver_share and args.job != "imitate"):
        ap.error("--receiver-share is for imitation only and must be in [0, 1]")
    if args.fade and (len(args.fade) != 2 or not 0 <= args.fade[0] < args.fade[1] <= 1):
        ap.error("--fade must be two increasing fractions, e.g. 0.5,0.8")
    if min(args.near, args.warm, args.hold, args.spell, args.explore or 0, args.floor) < 0:
        ap.error("--near, --warm, --hold, --spell, --explore and --floor must be nonnegative")
    for name, choices in (("rewards", SIGNALS), ("urge", ACTS)):
        for key, value in getattr(args, name).items():
            if key not in choices or not math.isfinite(value):
                ap.error(f"--{name} needs finite values for {', '.join(choices)}")
    if args.cross_style and not (args.full_physics or args.realistic_physics or args.calibrated or args.contact_physics
                                 or args.match_tuning or args.realism_pass or args.composure):
        ap.error("--cross-style requires --full-physics, --realistic-physics, --calibrated, --contact-physics, --match-tuning, --realism-pass or --composure")
    torch.manual_seed(args.seed)
    np.random.seed(args.seed)
    policy = Policy().to(args.device)
    policy.reflex = args.reflex
    if args.policy:
        policy.restore(args.policy, args.device)
    if args.job in ("imitate", "improve", "selfplay"):
        print(f"{args.job} device={args.device} count={args.count} threads={args.threads or 'auto'} "
              f"steps={args.steps} iterations={args.iterations} batch={args.batch} seed={args.seed}",
              flush=True)
        if args.job == "improve" and args.warm >= args.iterations:
            print("Only the critic will train. Use --warm 0 to update the actor immediately.",
                  flush=True)
    globals()[args.job](args, policy, args.device)
    if args.job in ("imitate", "improve", "selfplay") and args.out:
        print("saved", args.out)


if __name__ == "__main__":
    main()
