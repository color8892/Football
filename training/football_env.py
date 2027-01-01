"""Eleven players a side as a training environment, many matches at once.

Every player is an agent with its own observation and orders. All arrays are
float32. Dimensions: match, side (blue, then red if `both`), player, values.
"""
import os

import numpy as np

import football_sim

SIGNALS = list(football_sim.SIGNALS)
TEAM, OBS, MASK, ACTION = football_sim.SHAPE
ACTS = ["keep", "pass", "through", "long", "cross", "shot", "knock"]
JUMPS = ["reflex", "stay", "now"]
POWERS = ["usual", "soft", "firm", "hard"]
# "goals" and "conceded" are points: a headed goal is worth two of them.
# What a team gets for the things that happened since the last decision.
REWARDS = {"goals": 1.0, "conceded": -1.0, "progress": 0.4, "completed": 0.01,
           "shots": 0.0, "won": 0.02, "lost": -0.02, "saves": 0.0,
           "victory": 0.0, "defeat": 0.0, "headed": 0.0, "deliveries": 0.0,
           "second_ball": 0.0}
# Only the result counts, however it comes about.
WINNING = {**dict.fromkeys(REWARDS, 0.0), "victory": 1.0, "defeat": -1.0}
# Parts of `aerial_ai`. The recommended set leaves out decoy runs, shared marking and the trunk
# swing, which showed no reliable gain. Placement scores beyond the balance of a match (A194), lay-offs are A195.
# The last four are other ways to defend a cross, for opponents (A198).
AERIAL = dict(forecast=1, runs=2, body=4, takeoff=8, defend=16, keeper=32, share=64, trunk=128, angle=256, place=512, relay=1024, guard=2048,
              line=4096, bold=8192, fists=16384, lane=32768)
AERIAL_AI = 317
NEUTRAL = np.zeros(ACTION, np.float32)
BUILT_IN = np.array([0, 0, 0, -1, 0, 0, 0], np.float32)


class FootballEnv:
    """`reset()` gives (obs, mask); `step(orders)` (obs, mask, reward, done, info).

    An order is (across, ahead, sprint, act, mate, jump, power). Directions are seen from
    the team's own side; act indexes ACTS, or is -1 to leave that player to the
    built-in tactics; mate is the receiver, 0 to 10. jump indexes JUMPS:
    by itself when the ball can be met, not at all, or at once. power
    indexes POWERS, for headers. The mask holds 7 acts, 11 receivers, 3 jumps and
    4 powers. Reward is shared by the team: [match, side].
    Styles and starts may be several, as in red="press,wide"; matches take them
    in turn. With start="corner" there are only corners, by both teams in turn,
    and with "header-1" to "header-4" only crosses for blue to head in.
    "header-dive" gives blue 9 a fixed approach to a low cross, with the
    aim and power of the header still selectable.
    With "solo-1" (close) and "solo-2" (20 to 30 m out) a blue player has the ball
    and only the keeper to beat; with "guard-1" and "guard-2" the blue keeper faces a red one.
    "duo" and "guard-duo" add a teammate and a defender;
    in "feed-1" (no defender) and "feed-2" the ball is already on its way to that teammate.
    `aerial_ai` adds the A191 reads of contested crosses, as a sum of AERIAL.
    With `assist` an order no longer replaces the built-in player but bends
    it: across and ahead shift the wanted spot (0.12 m at a planned header),
    jump overrides the takeoff, act (pass, shot), mate and power aim headers.
    NEUTRAL, all zeros, then plays exactly the built-in match.
    With `aim` every order carries three more values (on, x, y): the point of
    the goalmouth a header goes for, from the left (-1) to the right (1) post
    and from the ground (-1) to the bar (1). It is fixed 0.10 s before the
    contact. Zeros leave the choice to the player.
    `each` gives every match its own `aerial_ai`, `rivals` its own for red alone.
    `square_up` lets defenders of both teams turn to a cross before they jump (A204).
    `victory` and `defeat` come with the last step. With `decide` a draw goes to
    penalties first; matches of 45 minutes or more always do that.
    A finished match starts again by itself; `done` marks that step.
    """

    def __init__(self, count=32, *, seconds=60, start="open", blue="balanced",
                 red="balanced", both=False, seed=1, stride=1, threads=None, rewards=None,
                 decide=False, active_body=False, full_physics=False, cross_style=None,
                 realistic_physics=False, calibrated=False, contact_physics=False,
                 match_tuning=False, realism_pass=False, composure=False, aerial_ai=0, assist=False, aim=False,
                 each=(), rivals=(), square_up=False):
        threads = threads or max(1, min(count, (os.cpu_count() or 2) - 2))
        self.count, self.sides = count, 1 + both
        self.weights = np.array([{**REWARDS, **(rewards or {})}[k] for k in SIGNALS], np.float32)
        self.sim = football_sim.Pitches(count, seconds=seconds, start=start, blue=blue, red=red,
                                        both=both, seed=seed, stride=stride, threads=threads,
                                        decide=decide, active_body=active_body,
                                        full_physics=full_physics, cross_style=cross_style,
                                        realistic_physics=realistic_physics, calibrated=calibrated,
                                        contact_physics=contact_physics, match_tuning=match_tuning,
                                        realism_pass=realism_pass, composure=composure,
                                        aerial_ai=aerial_ai, square_up=square_up, assist=assist, aim=aim, each=list(each), rivals=list(rivals))
        self.width = ACTION + 3 * bool(aim)

    def _step(self, orders):
        obs, mask, expert, signals, done, score = (
            np.frombuffer(b, np.float32) for b in self.sim.step(orders))
        lead = (self.count, self.sides)
        return (obs.reshape(*lead, TEAM, OBS), mask.reshape(*lead, TEAM, MASK),
                expert.reshape(*lead, TEAM, ACTION), signals.reshape(*lead, len(SIGNALS)),
                done.astype(bool), score.reshape(self.count, 2))

    def reset(self):
        """Observations as they are now. Matches in progress carry on."""
        return self._step(None)[:2]

    def step(self, orders):
        orders = np.ascontiguousarray(orders, np.float32)
        if orders.shape != (self.count, self.sides, TEAM, self.width):
            raise ValueError(f"orders have shape {orders.shape}")
        obs, mask, expert, signals, done, score = self._step(orders.tobytes())
        info = {"expert": expert, "signals": signals, "score": score}
        return obs, mask, signals @ self.weights, done, info
