"""Check the eleven-player environment from Python."""
import json
import subprocess

import numpy as np

import football_sim
from football_env import ACTION, ACTS, AERIAL_AI, BUILT_IN, MASK, OBS, SIGNALS, TEAM, FootballEnv


def play(threads, steps=200, both=True, **kw):
    env = FootballEnv(6, seconds=20, both=both, seed=4, stride=3, threads=threads, **kw)
    obs, mask = env.reset()
    assert obs.shape == (6, env.sides, TEAM, OBS) and mask.shape == (6, env.sides, TEAM, MASK)
    rng = np.random.default_rng(1)
    rows = []
    for _ in range(steps):
        orders = np.zeros((6, env.sides, TEAM, ACTION), np.float32)
        orders[..., :2] = rng.normal(size=orders.shape[:-1] + (2,))
        n = len(ACTS)
        orders[..., 3] = (rng.random(orders.shape[:-1] + (n,)) * mask[..., :n]).argmax(-1)
        orders[..., 4] = (rng.random(orders.shape[:-1] + (TEAM,)) * mask[..., n:n + TEAM]).argmax(-1)
        orders[..., 5] = (rng.random(orders.shape[:-1] + (3,)) * mask[..., n + TEAM:n + TEAM + 3]).argmax(-1)
        orders[..., 6] = (rng.random(orders.shape[:-1] + (4,)) * mask[..., n + TEAM + 3:]).argmax(-1)
        obs, mask, reward, done, info = env.step(orders)
        assert np.isfinite(obs).all() and reward.shape == (6, env.sides)
        rows.append((obs, mask, reward, done, info["score"]))
    return [np.stack(x) for x in zip(*rows)]


one, many = play(1), play(4)
# The number of threads must not matter, and nothing may be random.
for a, b in zip(one, many):
    np.testing.assert_array_equal(a, b)
assert one[3].sum() >= 6, "matches end and start again"

# Built-in orders are the ordinary match, as the batch interface plays it.
env = FootballEnv(4, seconds=60, start="kickoff", blue="wide", red="press", seed=11)
env.reset()
orders = np.tile(BUILT_IN, (4, 1, TEAM, 1))
signals, scores = np.zeros((4, len(SIGNALS))), [None] * 4
while any(s is None for s in scores):
    _, _, _, done, info = env.step(orders)
    for i in range(4):
        if scores[i] is None:
            signals[i] += info["signals"][i, 0]
            if done[i]:
                scores[i] = info["score"][i].tolist()
results = football_sim.matches([(11, "wide", "press", 0, 0, False)] * 4, seconds=60,
                               seeds=[11, 12, 13, 14])
for i, r in enumerate(results):
    assert scores[i] == r[0] and signals[i][3] == r[3][0] and signals[i][4] == r[4][0]

for bad in (np.zeros((4, 1, TEAM, 4)), np.full((4, 1, TEAM, ACTION), np.nan)):
    try:
        env.step(bad)
    except ValueError:
        continue
    raise AssertionError("accepted bad orders")

text = football_sim.record(lambda o, m: np.tile(BUILT_IN, (TEAM, 1)).tobytes(), seconds=10,
                           start="kickoff", blue="balanced", red="balanced")
frames = json.loads(text)["frames"]
assert len(frames) == 301 and len(frames[0]["players"]) == 22, len(frames)
print("ENV OK: repeatable, equal to ordinary matches, replays recorded")

# Exercise all levels of opponent decisions through the policy and replay paths.
for mode in ("calibrated", "contact_physics", "match_tuning", "realism_pass", "composure",
             "aerial_ai"):
    flags = {mode: AERIAL_AI if mode == "aerial_ai" else True}
    for a, b in zip(play(1, 40, **flags), play(3, 40, **flags), strict=True):
        np.testing.assert_array_equal(a, b)
    game = json.loads(football_sim.record(
        lambda *_: np.tile(BUILT_IN, (TEAM, 1)).tobytes(), seconds=30, seed=24,
        start="kickoff", blue="wide", red="balanced", **flags))
    assert all(game["options"][k] for k in (mode, "calibrated", "realistic_physics",
                                            "full_physics", "active_body"))
    assert ("contact_physics" in game["options"]) == (mode != "calibrated")
    assert ("match_tuning" in game["options"]) == (mode in ("match_tuning", "realism_pass", "composure", "aerial_ai"))
    assert ("realism_pass" in game["options"]) == (mode in ("realism_pass", "composure", "aerial_ai"))
    assert ("composure" in game["options"]) == (mode in ("composure", "aerial_ai"))
    assert game["options"].get("aerial_ai", 0) == (AERIAL_AI if mode == "aerial_ai" else 0)
    cli = json.loads(subprocess.check_output([
        "target/release/football-cli", "--" + mode.replace("_", "-"), "--match", "11",
        "--seconds", "30", "--seed", "24", "--blue", "wide", "--red", "balanced"]))
    assert game["outcome"] == cli, f"{mode} replay differs from native game"
    print(f"ENV OK: {mode}, parallel controls and CLI parity")
