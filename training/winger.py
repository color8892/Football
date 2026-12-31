"""A196. The winger's choice before the kick: when, which flight, where to, how hard.

Everything here comes from the winger's own observation. `None` as the choice
leaves the ball to the built-in play.
"""
from itertools import product

import numpy as np

import football_sim

OUTCOMES = list(football_sim.OUTCOMES)
FLIGHTS = ("driven", "half", "inswing", "outswing", "lofted", "cutback")
AREAS = ("near", "centre", "far")
# Delay until the kick (s), flight, area, pace against the usual one.
OPTIONS = tuple(product((0., .35, .7), range(6), range(3), (.9, 1.1)))
# What the network learns to foresee. Points = goals + headed goals. A cross that goes straight in is a goal like
# any other: stopping it is up to the keeper (A198). Reports count those apart.
HEADS = ("first", "shot", "goal", "headed_goal", "conceded")
# Usual pace (m/s) and shortest flight (s) of each flight, for the features only.
PACE = np.array([23.5, 20.5, 18.8, 18., 14.3, 23.])
HANG = np.array([.60, .78, 1.04, 1.10, 1.58, .58])
SPOTS = np.array([[3.2, 5.5], [0., 9.], [-4.8, 6.5]])
CUTBACKS = np.array([[4., 11.], [0., 14.], [-4., 12.]])
HALF_X, HALF_Z = 34., 52.5
STATE, CHOICE = 69, 21


def players(obs):
    """Positions as (x towards the winger's side, depth from the goal line) in metres, speeds likewise."""
    obs = np.asarray(obs, np.float64)
    side = np.where(obs[:, 27] < 0, -1., 1.)
    turn = np.stack([side, -np.ones_like(side)], 1)
    me = np.stack([obs[:, 0] * HALF_X * side, HALF_Z * (1 - obs[:, 1])], 1)
    mates, rivals = obs[:, 42:102].reshape(-1, 10, 6), obs[:, 102:157].reshape(-1, 11, 5)
    place = lambda g: me[:, None] + g[..., :2] * 30 * turn[:, None]
    speed = lambda g: g[..., 2:4] * 8 * turn[:, None]
    return me, obs[:, 2:4] * 8 * turn, obs[:, 4:6] * turn, (place(mates), speed(mates), mates[..., 4] > .5), \
        (place(rivals), speed(rivals))


def pick(values, order):
    return np.take_along_axis(values, order[..., None], 1)


def state(obs):
    """The same for both wings and both teams."""
    me, v, face, (mp, mv, off), (rp, rv) = players(obs)
    n = len(me)
    near = np.argsort(np.linalg.norm(rp - me[:, None], axis=2), axis=1)[:, :2]
    front = np.argsort(mp[..., 1], axis=1)[:, :5]
    back = 1 + np.argsort(rp[:, 1:, 1], axis=1)[:, :6]
    parts = [me / [34, 30], v / 8, face, obs[:, 6:8],
             (pick(rp, near) - me[:, None]) / 10, pick(rv, near) / 8,
             rp[:, 0] / [10, 10], rv[:, 0] / 8,
             pick(mp, front) / [20, 30], pick(mv, front) / 8, np.take_along_axis(off, front, 1),
             pick(rp, back) / [20, 30], pick(rv, back) / 8]
    x = np.concatenate([np.asarray(p, np.float64).reshape(n, -1) for p in parts], 1)
    return x.clip(-4, 4).astype(np.float32)


def choices(obs, options):
    """What each option means in this situation: [row, option, CHOICE]. None gives zeros and a flag."""
    me, _, _, (mp, mv, off), (rp, rv) = players(obs)
    out = np.zeros((len(me), len(options), CHOICE), np.float32)
    for k, option in enumerate(options):
        if option is None:
            out[:, k, -1] = 1
            continue
        delay, flight, area, pace = option
        spot = np.tile(SPOTS[area], (len(me), 1))
        if flight == 5:
            spot = np.stack([np.full(len(me), CUTBACKS[area, 0]), np.maximum(CUTBACKS[area, 1], me[:, 1] + 3)], 1)
        way = spot - me
        span = np.linalg.norm(way, axis=1)
        air = np.maximum(span / (PACE[flight] * pace), HANG[flight] / pace)
        t = (delay + air)[:, None, None]
        reach = lambda p, v, t: np.linalg.norm(p + v * np.minimum(t, 1.) - spot[:, None], axis=2)
        ours = np.sort(np.where(off, 40., reach(mp, mv, t)), 1)
        theirs = np.sort(reach(rp, rv, t)[:, 1:], 1)
        # Opponents beside the path at the kick, a danger to low balls.
        gap = rp + rv * delay - me[:, None]
        along = (gap * way[:, None]).sum(2) / span[:, None]
        aside = np.abs(gap[..., 0] * way[:, None, 1] - gap[..., 1] * way[:, None, 0]) / span[:, None]
        lane = np.where((along > .3) & (along < span[:, None] * .85), aside, 9.).min(1)
        out[:, k, 0] = delay
        out[:, k, 1 + flight] = 1
        out[:, k, 7 + area] = 1
        out[:, k, 10] = (pace - 1) * 10
        out[:, k, 11:20] = np.stack([spot[:, 0] / 10, spot[:, 1] / 20, span / 30, air, ours[:, 0] / 5, ours[:, 1] / 5,
                                     theirs[:, 0] / 5, np.linalg.norm(rp[:, 0] - spot, axis=1) / 10,
                                     np.minimum(lane, 3) / 3], 1).clip(0 - 4, 4)
    return out


def targets(out):
    """HEADS from raw outcomes [..., len(OUTCOMES)]."""
    at = {name: out[..., k] for k, name in enumerate(OUTCOMES[:out.shape[-1]])}
    return np.stack([at["first"], at["shot"], at["goal"], at["points"] - at["goal"], at["conceded"] > 0],
                    -1).astype(np.float32)


def credit(out, straight=True):
    """Points less those against, with or without goals that no teammate touched."""
    points, conceded = (out[..., OUTCOMES.index(k)] for k in ("points", "conceded"))
    return points * (1 if straight else 1 - out[..., OUTCOMES.index("direct")]) - conceded


def play(env, lanes, options, seconds):
    """Every lane with every option of its own list, in copies: list of [option, outcome]."""
    jobs = [(int(k), o) for k, mine in zip(lanes, options) for o in mine]
    flat = np.frombuffer(env.sim.try_serves(jobs, seconds), np.float32).reshape(len(jobs), -1)
    ends = np.cumsum([len(o) for o in options])
    return np.split(flat, ends[:-1])
