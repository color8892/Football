"""Which way to lead the ball, chosen from what the carrier sees and had in mind (A205)."""
import numpy as np
import torch
from torch import nn

from winger import pick

VERSION, WAYS = 2, [(a, s) for a in (0, 45, -45, 90, -90, 180) for s in (False, True)]
NAMES = ["built-in"] + [f"{a:+d} {'sprint' if s else 'jog'}" for a, s in WAYS]
CLOSEST = 41  # in the view of a player: distance to the nearest opponent / 5
STEPS, NEAR, DEEP = 10, 5., .33  # how long a choice lasts, how close an opponent (m) and how far up the pitch (0 halfway, 1 goal line)


def leads(steps=STEPS):
    """In the order of NAMES, for `Pitches.try_leads`."""
    return [None] + [(float(np.sin(np.radians(a))), float(np.cos(np.radians(a))), s, steps) for a, s in WAYS]


def see(obs, idea):
    """Mirrored so that the carrier is on the positive side. Returns the sign too. `idea` is from `Pitches.ideas`."""
    obs, idea = np.asarray(obs, np.float64), np.array(idea, np.float32)
    n, side = len(obs), np.where(obs[:, 0] < 0, -1., 1.)
    turn = np.stack([side, np.ones(n)], 1)
    mates, rivals = obs[:, 42:102].reshape(n, 10, 6), obs[:, 102:157].reshape(n, 11, 5)
    near = lambda g, k: np.argsort(np.linalg.norm(g[..., :2], axis=2), axis=1)[:, :k]
    a, b = near(rivals, 5), near(mates, 5)
    rp, rv = pick(rivals[..., :2], a) * turn[:, None] * 5, pick(rivals[..., 2:4], a) * turn[:, None]
    mp, mv = pick(mates[..., :2], b) * turn[:, None] * 2, pick(mates[..., 2:4], b) * turn[:, None]
    parts = [obs[:, :2] * turn, obs[:, 2:4] * turn, obs[:, 4:6] * turn, obs[:, 6:10], obs[:, 35:37] * turn * 2, obs[:, [24, 26]] * turn * 2,
             obs[:, [39, 40, 41]], rp, rv, np.linalg.norm(rp, axis=2), mp, mv, pick(mates[..., 4:5], b)]
    idea[:, [12, 14]] *= side[:, None]
    return np.concatenate([np.concatenate([p.reshape(n, -1) for p in parts], 1).clip(-4, 4).astype(np.float32), idea], 1), side


def ways(side):
    """[situation, choice, 4]: across, ahead, sprint, own idea, mirrored like the view."""
    out = np.zeros((len(side), len(NAMES), 4), np.float32)
    for k, o in enumerate(leads()):
        out[:, k] = (0, 0, 0, 1) if o is None else (o[0], o[1], o[2], 0)
    out[..., 0] *= side[:, None]
    return out


class Net(nn.Module):
    def __init__(self, seen, wide=96):
        super().__init__()
        self.net = nn.Sequential(nn.Linear(seen + 4, wide), nn.SiLU(), nn.Dropout(.1), nn.Linear(wide, wide), nn.SiLU(), nn.Linear(wide, 1))

    def forward(self, x, c):
        """How much better each choice is than the average one."""
        v = self.net(torch.cat([x[:, None].expand(-1, c.shape[1], -1), c], -1))[..., 0]
        return v - v.mean(1, keepdim=True)


class Carrier:
    """`choose` gives an index into NAMES. The built-in play unless another promises `margin` more."""

    def __init__(self, path):
        d = torch.load(path, weights_only=True)
        if d["version"] != VERSION or d["options"] != NAMES:
            raise ValueError("another version of the model")
        self.margin, self.nets = d["margin"], []
        for state in d["nets"]:
            net = Net(d["seen"])
            net.load_state_dict(state)
            self.nets.append(net.eval())

    def values(self, obs, idea):
        x, side = see(obs, idea)
        with torch.no_grad():
            return np.mean([n(torch.from_numpy(x), torch.from_numpy(ways(side))).numpy() for n in self.nets], 0)

    def choose(self, obs, idea):
        return decide(self.values(obs, idea), self.margin)


def decide(v, margin):
    best = v.argmax(1)
    return np.where(v[np.arange(len(v)), best] > v[:, 0] + margin, best, 0)
