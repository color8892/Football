"""How a team defends one cross, chosen just after the kick from what its keeper sees (A204)."""
import numpy as np

import football_sim
from football_env import AERIAL
from fit_winger import Foresight, Model
from opponents import BASE, DEFENCES, KEEPERS
from winger import pick, players

CHAIN = list(football_sim.CHAIN)
PARTS = sum(AERIAL[k] for k in ("defend", "share", "guard", "line", "bold", "fists", "lane"))
COMING = dict(KEEPERS, **{"bold fists": KEEPERS["bold"] + KEEPERS["fists"]})
NAMES = [(k, d) for k in COMING for d in DEFENCES]
STANCES = [(BASE & PARTS) + COMING[k] + DEFENCES[d] for k, d in NAMES]
USUAL = NAMES.index(("usual", "read"))
HEADS = ("met", "on_target", "goal", "headed_goal", "conceded")
SEEN, STANCE = 71, len(COMING) + len(DEFENCES)


def see(obs):
    """The same for both wings and both teams. The own goal is at depth 0."""
    obs = np.asarray(obs, np.float64)
    n = len(obs)
    me = np.stack([obs[:, 0] * 34, 52.5 * (1 + obs[:, 1])], 1)
    # The cross comes from the positive side: the ball moves away from it.
    side = np.where(obs[:, 24] < 0, 1., -1.)
    turn = np.stack([side, np.ones(n)], 1)
    ball = (me + obs[:, 21:23] * 30) * turn
    drop = (me + obs[:, -3:-1]) * turn
    group = lambda a, b, w: obs[:, a:b].reshape(n, -1, w)
    mates, rivals = group(42, 102, 6), group(102, 157, 5)
    place = lambda g: (me[:, None] + g[..., :2] * 30) * turn[:, None]
    speed = lambda g: g[..., 2:4] * turn[:, None]
    mp, mv, rp, rv = place(mates), speed(mates), place(rivals), speed(rivals)
    order = lambda p, k: np.argsort(np.linalg.norm(p - drop[:, None], axis=2), axis=1)[:, :k]
    a, b = order(rp, 5), order(mp, 4)
    parts = [me * turn / [5, 5], obs[:, 2:4] * turn, obs[:, 6:7], ball / [34, 30], obs[:, 23:24],
             obs[:, [24, 26]] * turn, obs[:, 25:26], drop / [10, 10], (drop - me * turn) / 10, obs[:, -1:],
             (pick(rp, a) - drop[:, None]) / 5, pick(rv, a), (pick(mp, b) - drop[:, None]) / 5, pick(mv, b),
             np.linalg.norm(pick(rp, a) - drop[:, None], axis=2) / 5, np.linalg.norm(pick(mp, b) - drop[:, None], axis=2) / 5]
    x = np.concatenate([np.asarray(p, np.float64).reshape(n, -1) for p in parts], 1)
    return np.pad(x, ((0, 0), (0, SEEN - x.shape[1]))).clip(-4, 4).astype(np.float32)


def stances(n):
    out = np.zeros((len(STANCES), STANCE), np.float32)
    for i, (k, d) in enumerate(NAMES):
        out[i, list(COMING).index(k)] = out[i, len(COMING) + list(DEFENCES).index(d)] = 1
    return np.tile(out, (n, 1, 1))


def results(out):
    """HEADS of the attack from raw outcomes. `conceded` is the counter-attack."""
    at = {name: out[..., k] for k, name in enumerate(CHAIN)}
    return np.stack([at["met"], at["on_target"], at["goal"], at["points"] - at["goal"], at["conceded"] > 0], -1).astype(np.float32)


class Defender(Model):
    """`choose` gives an index into STANCES. The usual one unless another promises `margin` fewer points."""
    kind = [SEEN, STANCE, len(HEADS)], NAMES

    def look(self, obs):
        return see(obs), stances(len(obs))

    def choose(self, obs):
        v = -self.values(obs)
        best = v.argmax(1)
        return np.where(v[np.arange(len(v)), best] > v[:, USUAL] + self.margin, best, USUAL)


__all__ = ["Defender", "Foresight", "HEADS", "NAMES", "SEEN", "STANCE", "STANCES", "USUAL", "results", "see", "stances"]
