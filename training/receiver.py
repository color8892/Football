"""A197. The runner's choice while a cross is in the air: when to meet it and what to do with it.

Everything here comes from the runner's own observation at the first decision after the kick.
"""
from itertools import product

import numpy as np

import football_sim
from winger import OPTIONS as SERVICES, players, pick

CHAIN = list(football_sim.CHAIN)
WHEN = ("early", "usual", "late")
GOALS = ("usual", "near low", "near high", "far low", "far high", "teammate")
FINISHES = tuple(product(range(3), range(6)))
USUAL = FINISHES.index((1, 0))
HEADS = ("met", "on_target", "goal", "headed_goal", "conceded")
# Also foreseen by models that know about the second ball (A199).
SECOND = ("regained", "kept_on")
FEEL, WISH = 54, 14
POST = 2.5
# Copies held at the same time.
BLOCK = 1500


def feel(obs):
    """The same for both wings and both teams."""
    me, v, face, (mp, mv, off), (rp, rv) = players(obs)
    n = len(me)
    turn = np.stack([np.where(obs[:, 27] < 0, -1., 1.), -np.ones(n)], 1)
    ball = me + obs[:, 21:23] * 30 * turn
    # Where the ball comes down to head height, and in how many seconds.
    drop = me + obs[:, -3:-1] * turn
    near = np.argsort(np.linalg.norm(rp[:, 1:] - me[:, None], axis=2), axis=1)[:, :3] + 1
    race = np.argsort(np.linalg.norm(rp[:, 1:] - drop[:, None], axis=2), axis=1)[:, :2] + 1
    mates = np.argsort(np.where(off, 99., np.linalg.norm(mp - drop[:, None], axis=2)), axis=1)[:, :3]
    parts = [me / [20, 20], v / 8, face, obs[:, 6:7], ball / [34, 30], obs[:, 23:24],
             obs[:, [24, 26]] * turn, obs[:, 25:26], (drop - me) / 5, drop / [10, 10], obs[:, -1:],
             rp[:, 0] / [5, 5], rv[:, 0] / 8,
             (pick(rp, near) - me[:, None]) / 5, pick(rv, near) / 8,
             (pick(rp, race) - drop[:, None]) / 5, pick(rv, race) / 8,
             (pick(mp, mates) - drop[:, None]) / 10, pick(mv, mates) / 8]
    x = np.concatenate([np.asarray(p, np.float64).reshape(n, -1) for p in parts], 1)
    return x.clip(-4, 4).astype(np.float32)


def wishes(obs, options=FINISHES):
    """What each choice means here: [row, option, WISH]."""
    me, _, _, _, (rp, rv) = players(obs)
    turn = np.stack([np.where(obs[:, 27] < 0, -1., 1.), -np.ones(len(me))], 1)
    drop = me + obs[:, -3:-1] * turn
    out = np.zeros((len(me), len(options), WISH), np.float32)
    for k, (when, goal) in enumerate(options):
        out[:, k, when] = 1
        out[:, k, 3 + goal] = 1
        if goal not in (0, 5):
            to = np.array([POST if goal < 3 else -POST, 0.])
            way = to - drop
            span = np.maximum(np.linalg.norm(way, axis=1), .1)
            gap = rp + rv * .3 - drop[:, None]
            along = (gap * way[:, None]).sum(2) / span[:, None]
            aside = np.abs(gap[..., 0] * way[:, None, 1] - gap[..., 1] * way[:, None, 0]) / span[:, None]
            lane = np.where((along > .3) & (along < span[:, None]), aside, 3.)
            out[:, k, 9:14] = np.stack([span / 10, way[:, 0] / span, np.minimum(aside[:, 0], 4) / 4,
                                        np.minimum(lane[:, 1:].min(1), 3) / 3, np.abs(rp[:, 0, 0] - to[0]) / 4], 1).clip(-4, 4)
    return out


def results(out):
    """HEADS from raw outcomes [..., len(CHAIN)]."""
    at = {name: out[..., k] for k, name in enumerate(CHAIN)}
    return np.stack([at["met"], at["on_target"], at["goal"], at["points"] - at["goal"], at["conceded"] > 0],
                    -1).astype(np.float32)


def second(out):
    return np.stack([out[..., CHAIN.index(k)] for k in SECOND], -1).astype(np.float32)


def chains(env, jobs, seconds, receiver=None):
    """Play (match, service) on, the runner choosing by the model or as usual: [job, len(CHAIN)]."""
    done = []
    for k in range(0, len(jobs), BLOCK):
        trials = env.sim.begin(jobs[k:k + BLOCK], seconds)
        size = len(jobs[k:k + BLOCK])
        told = [None] * size
        if receiver is not None:
            who = np.flatnonzero(np.array(trials.runners()) >= 0)
            if len(who):
                obs = np.frombuffer(trials.observe(), np.float32).reshape(size, -1)[who]
                for i, c in zip(who, receiver.choose(obs)):
                    told[i] = FINISHES[c]
        done.append(np.frombuffer(trials.finish(list(enumerate(told))), np.float32).reshape(size, -1))
    return np.concatenate(done)


__all__ = ["CHAIN", "FEEL", "FINISHES", "GOALS", "HEADS", "SECOND", "SERVICES", "USUAL", "WHEN", "WISH", "chains", "feel",
           "results", "second", "wishes"]
