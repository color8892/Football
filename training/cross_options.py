"""Receiver decisions from the live observation. No teacher or future state."""
from itertools import product
import numpy as np

from football_env import BUILT_IN, TEAM

# Lateral offset along the flight, longitudinal offset in goal direction (m),
# takeoff threshold (s, 0 delegates to reflex), forehead effort.
OPTIONS = np.asarray(list(product((0., .28, .56), (-.32, -.12),
                                  (0., .29, .39, .49), (2, 3))), np.float32)
FINE = np.asarray(list(product((-.22, -.10, .08), (-.16, -.06),
                              (0., .29, .39, .49), (2, 3))), np.float32)
PENDING, SINCE = TEAM + 22, TEAM + 28
FEATURES = 15


def releases(obs):
    pending = obs[:, 0, :, PENDING]
    return (obs[:, 0, 0, SINCE] <= 1.01 / 360) & (pending.sum(-1) == 1)


def context(rows):
    """Extract only quantities available at release, reflect right/left crosses."""
    sign = np.where(rows[:, 24] < 0, -1., 1.)
    # 10 other teammates, then keeper and 10 opposition outfield players.
    rivals = rows[:, 107:157].reshape(-1, 10, 5)
    nearest = (rivals[:, :, :2] ** 2).sum(-1).argmin(-1)
    marker = rivals[np.arange(len(rows)), nearest]
    return np.stack([rows[:, 0] * 6 * sign, (1 - rows[:, 1]) * 8,
                     rows[:, 21] * sign, rows[:, 22], rows[:, 24] * sign,
                     rows[:, 25], rows[:, 26], rows[:, -3] * sign, rows[:, -2],
                     rows[:, -1], rows[:, 102] * 5 * sign, rows[:, 103] * 5,
                     marker[:, 0] * 20 * sign, marker[:, 1] * 20,
                     rows[:, 41]], axis=1).clip(-3, 3).astype(np.float32)


class Approach:
    """One committed choice per service. Keep tracking the live drop point."""
    def __init__(self, count, options=OPTIONS):
        self.options = options
        self.lanes = np.arange(count)
        self.player = np.zeros(count, int)
        self.option = np.zeros(count, int)
        self.active = np.zeros(count, bool)

    def begin(self, obs, lanes, choose):
        selected = obs[lanes, 0, :, PENDING].argmax(-1)
        if not np.all(selected > 0):
            raise ValueError("a drill must target an outfield player")
        x = context(obs[lanes, 0, selected])
        choice = np.asarray(choose(x))
        if (choice.shape != (len(lanes),) or choice.dtype.kind not in "iu"
                or np.any(choice < 0) or np.any(choice >= len(self.options))):
            raise ValueError("invalid option")
        self.player[lanes], self.option[lanes], self.active[lanes] = selected, choice, True
        return x, choice

    def orders(self, obs, mask):
        # Only the designated receiver is controlled by the specialist. Keep
        # control through follow-through, even after pending has been cleared.
        out = np.tile(BUILT_IN, (len(obs), 1, TEAM, 1))
        ids = self.lanes[self.active]
        p = self.player[ids]
        x = obs[ids, 0, p]
        m = mask[ids, 0, p]
        lateral, forward, jump, power = self.options[self.option[ids]].T
        left = x[:, -1]
        gap = x[:, -3:-1].copy()
        gap[:, 0] += lateral * np.sign(x[:, 24])
        gap[:, 1] += forward
        # Direct velocity to the projected meeting point. In the air the
        # simulation conserves momentum and still resolves the skull sweep.
        way = gap / (4.8 * np.maximum(.12, left[:, None]))
        way /= np.maximum(1, np.linalg.norm(way, axis=1, keepdims=True))
        way[left <= 0] = 0
        out[ids, 0, p, :2] = way
        out[ids, 0, p, 3] = np.where(m[:, 5] > 0, 5, 0)
        out[ids, 0, p, 4] = np.where(p == 1, 2, 1)
        out[ids, 0, p, 5] = np.where((jump > 0) & (m[:, 20] > 0),
                                     np.where((left > 0) & (left <= jump), 2, 1), 0)
        out[ids, 0, p, 6] = np.where(m[:, -1] > 0, power, 0)
        return out
