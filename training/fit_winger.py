"""Learn what each choice of the winger, or of the runner, leads to. Offline, from copies of matches."""
import argparse
import hashlib
import json
from pathlib import Path
from time import perf_counter

import numpy as np
import torch
from torch import nn
from torch.nn import functional as F

from collect_winger import STARTS
from receiver import FEEL, FINISHES, HEADS as ENDS, SECOND, USUAL, WISH, feel, results, second, wishes
from winger import CHOICE, HEADS, OPTIONS, OUTCOMES, STATE, choices, state, targets

VERSION = 1


class Foresight(nn.Module):
    """Chances of HEADS for a situation and a choice."""
    def __init__(self, state=STATE, choice=CHOICE, heads=len(HEADS), wide=128):
        super().__init__()
        self.see = nn.Sequential(nn.Linear(state, wide), nn.SiLU(), nn.Dropout(.1), nn.Linear(wide, wide), nn.SiLU())
        self.weigh = nn.Sequential(nn.Linear(wide + choice, wide), nn.SiLU(), nn.Dropout(.1),
                                   nn.Linear(wide, wide // 2), nn.SiLU(), nn.Linear(wide // 2, heads))

    def forward(self, x, c):
        seen = self.see(x)[:, None].expand(-1, c.shape[1], -1)
        return self.weigh(torch.cat([seen, c], -1))


def worth(chances, bonus=(0., 0.)):
    """Points for the own team minus points against it. A headed goal counts twice.
    `bonus` is paid once for the first second ball won, and once if it is kept for two seconds (A199)."""
    value = chances[..., 2] + chances[..., 3] - chances[..., 4]
    if any(bonus):
        value = value + bonus[0] * chances[..., 5] + bonus[1] * chances[..., 6]
    return value


def ends(first, out, more):
    """Outcomes to learn, with the second ball if asked for."""
    return np.concatenate([first, second(out)], -1) if more else first


def load(folder, more=False):
    x, c, y, group = [], [], [], []
    for k, start in enumerate(STARTS):
        d = np.load(folder / f"{start}.npz")
        obs, option = d["obs"], d["option"]
        every = choices(obs, (None, *OPTIONS))
        x.append(state(obs))
        c.append(np.take_along_axis(every, option[..., None].astype(int) + 1, 1))
        y.append(ends(targets(d["out"][..., :len(OUTCOMES)]), d["out"], more))
        group.append(np.full(len(obs), k))
    return [torch.from_numpy(np.concatenate(v)) for v in (x, c, y, group)]


def load_runs(folder, more=False):
    x, c, y, group = [], [], [], []
    for k, start in enumerate(STARTS):
        d = np.load(folder / f"{start}.npz")
        x.append(feel(d["obs"]))
        c.append(wishes(d["obs"]))
        y.append(ends(results(d["out"]), d["out"], more))
        group.append(np.full(len(d["obs"]), k))
    return [torch.from_numpy(np.concatenate(v)) for v in (x, c, y, group)]


def loss(logits, y):
    # The rare results decide, the frequent ones only help to read a situation.
    each = F.binary_cross_entropy_with_logits(logits, y, reduction="none").mean((0, 1))
    return each @ each.new_tensor([.25, .5, 1., 1., .5, .5, .5][:len(each)])


def fit(train, val, seed, epochs, rows=256):
    torch.manual_seed(seed)
    x, c, y, _ = train
    net = Foresight(x.shape[-1], c.shape[-1], y.shape[-1])
    steps = epochs * (len(x) // rows)
    adam = torch.optim.AdamW(net.parameters(), 2e-3, weight_decay=.02)
    plan = torch.optim.lr_scheduler.OneCycleLR(adam, 4e-3, total_steps=steps)
    best = (np.inf, None, 0)
    curve = []
    for epoch in range(epochs):
        net.train()
        for ids in torch.randperm(len(x))[:len(x) // rows * rows].view(-1, rows):
            adam.zero_grad()
            now = loss(net(x[ids], c[ids]), y[ids])
            now.backward()
            nn.utils.clip_grad_norm_(net.parameters(), 1.)
            adam.step()
            plan.step()
        net.eval()
        with torch.inference_mode():
            seen = float(loss(net(val[0], val[1]), val[2]))
        curve.append((float(now.detach()), seen))
        if seen < best[0]:
            best = (seen, {k: v.clone() for k, v in net.state_dict().items()}, epoch)
    net.load_state_dict(best[1])
    return net.eval(), dict(seed=seed, best_epoch=best[2], loss=best[0], curve=curve)


class Model:
    """Average of several networks."""
    def __init__(self, path):
        shape, options = self.kind
        saved = torch.load(path, weights_only=True, map_location="cpu")
        heads = saved["shape"][2]
        if (saved["version"] != VERSION or saved["shape"][:2] != shape[:2] or heads not in (shape[2], shape[2] + len(SECOND))
                or saved["options"] != [list(o) for o in options]):
            raise ValueError("this model belongs to other features or options")
        self.margin, self.bonus, self.nets = saved["margin"], saved.get("bonus", (0., 0.)), []
        for weights in saved["nets"]:
            net = Foresight(*shape[:2], heads)
            net.load_state_dict(weights)
            self.nets.append(net.eval())

    @torch.inference_mode()
    def values(self, obs):
        x, c = map(torch.from_numpy, self.look(obs))
        return worth(torch.stack([n(x, c).sigmoid() for n in self.nets]).mean(0), self.bonus).numpy()


class Winger(Model):
    """`choose` gives an index into OPTIONS or -1 for the built-in play, which comes first in `values`."""
    kind = [STATE, CHOICE, len(HEADS)], OPTIONS

    def look(self, obs):
        return state(obs), choices(obs, (None, *OPTIONS))

    def choose(self, obs, forced=False):
        v = self.values(obs)
        best = v[:, 1:].argmax(1)
        better = v[np.arange(len(v)), 1 + best] > v[:, 0] + self.margin
        return best if forced else np.where(better, best, -1)


class Receiver(Model):
    """`choose` gives an index into FINISHES. The usual one is the built-in play."""
    kind = [FEEL, WISH, len(ENDS)], FINISHES

    def look(self, obs):
        return feel(obs), wishes(obs)

    def choose(self, obs):
        v = self.values(obs)
        best = v.argmax(1)
        return np.where(v[np.arange(len(v)), best] > v[:, USUAL] + self.margin, best, USUAL)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("folder", type=Path, help="with train/ and val/, gets winger.pt or receiver.pt and fit.json")
    p.add_argument("--learner", choices=("winger", "receiver"), default="winger")
    p.add_argument("--epochs", type=int, default=30)
    p.add_argument("--seeds", type=int, nargs="+", default=[196, 197, 198])
    p.add_argument("--margin", type=float, default=0., help="gain needed to overrule the built-in play")
    p.add_argument("--second", action="store_true", help="also foresee the second ball (A199)")
    p.add_argument("--threads", type=int, default=16)
    args = p.parse_args()
    torch.set_num_threads(args.threads)
    begin = perf_counter()
    kind, read = (Winger, load) if args.learner == "winger" else (Receiver, load_runs)
    train, val = (read(args.folder / part, args.second) for part in ("train", "val"))
    nets, runs = [], []
    for seed in args.seeds:
        net, run = fit(train, val, seed, args.epochs)
        nets.append(net)
        runs.append(run)
        print(f"seed {seed}: epoch {run['best_epoch']}, validation loss {run['loss']:.4f}", flush=True)
    with torch.inference_mode():
        told = torch.stack([n(val[0], val[1]).sigmoid() for n in nets]).mean(0)
    base = loss(torch.logit(train[2].mean((0, 1)), 1e-5).expand_as(told), val[2])
    report = dict(version=VERSION, runs=runs, constant_loss=float(base), situations=[len(train[0]), len(val[0])],
                  seconds=perf_counter() - begin, groups={})
    print(f"without looking {float(base):.4f}")
    skip = int(kind is Winger)
    for k, start in enumerate(STARTS):
        mine = val[3] == k
        v, y = worth(told[mine])[:, skip:].flatten(), worth(val[2][mine])[:, skip:].flatten()
        fifths = [float(y[i].mean()) for i in v.argsort().chunk(5)]
        report["groups"][start] = dict(fifths=fifths, told=float(v.mean()), seen=float(y.mean()))
        print(f"{start}: told {v.mean():.3f}, seen {y.mean():.3f}, seen by fifths of the forecast",
              " ".join(f"{f:.3f}" for f in fifths))
    path = args.folder / f"{args.learner}.pt"
    shape, options = kind.kind
    torch.save(dict(version=VERSION, shape=[*shape[:2], train[2].shape[-1]], options=[list(o) for o in options],
                    margin=args.margin, nets=[n.state_dict() for n in nets]), path)
    report["sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
    (args.folder / "fit.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
