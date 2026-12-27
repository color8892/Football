"""Check that PyTorch can use the same outcomes as the release CLI (Linux)."""
import json
import math
import subprocess
from pathlib import Path

import football_sim
import torch

cli = Path(__file__).resolve().parents[1] / "target/release/football-cli"
actions = [(t, 7.43, 0.0) for t in range(400, 901, 10)]
results = football_sim.crosses(actions)
assert len(results) == len(actions)
for trial, (header, goal, distance) in zip(actions, results):
    t, lift, spin = map(str, trial)
    output = subprocess.check_output([cli, "--jump-ms", t, "--lift", lift, "--spin", spin])
    expected = json.loads(output)
    assert expected["header_tick"] == header and expected["goal_tick"] == goal
    assert math.isclose(expected["closest_m"], distance, abs_tol=1e-6)

rewards = torch.tensor([float(h is not None) + 2 * (g is not None) for h, g, _ in results])
assert set(rewards.tolist()) == {0, 1, 3}
print(f"{len(results)} trials matched. Scoring takeoffs (ms):",
      [a[0] for a, reward in zip(actions, rewards) if reward == 3])

def check_drills():
    actions = [{"jump_ms": 650}, {"press": 20}, {"yaw": -15}, {"power": 0.25},
               {"run": 3, "offset": 1}, {"jump_speed": 3.2}, {"speed": 24, "lift": 6.9,
               "angle": 1, "backspin": 10, "spin": -5}, {"jump_ms": 850}]
    count = 0
    for preset, right, no_header in [("standard", False, False),
                                      ("inswing", True, False), ("driven", False, True)]:
        args = [cli, "--preset", preset]
        if right:
            args.append("--right")
        if no_header:
            args.append("--no-header")
        batch = football_sim.drills(actions, preset=preset, right=right, no_header=no_header)
        for action, (basic, outgoing, bounce) in zip(actions, batch, strict=True):
            params = [item for k, v in action.items() for item in ("--" + k.replace("_", "-"), str(v))]
            result = json.loads(subprocess.check_output(args + params))
            assert tuple(basic[:2]) == (result["header_tick"], result["goal_tick"])
            assert math.isclose(basic[2], result["closest_m"], abs_tol=1e-6)
            for actual, event, key in [(outgoing, "impact", "outgoing"),
                                       (bounce, "first_bounce", "position")]:
                if result[event] is None:
                    assert actual is None
                else:
                    torch.testing.assert_close(torch.tensor(actual), torch.tensor(result[event][key]))
            count += 1
    for bad in [{"jump_ms": -1}, {"yaw": float("nan")}, {"bad": 1}]:
        try:
            football_sim.drills([bad])
        except ValueError:
            continue
        raise AssertionError(bad)
    print(f"{count} A1 trials matched including impact and bounce vectors.")


check_drills()


def check_duels():
    actions = [{}, {"attacker_mass": 60, "defender_mass": 95},
               {"defender_jump_ms": 850, "attacker_height": 1.94, "yaw": -12},
               {"attacker_brace": 0, "defender_brace": 1, "jump_ms": 470},
               {"defender_height": 1.88, "defender_power": 0.7, "defender_jump_speed": 3.65},
               {"defender_run": 0.5, "power": 0.95, "offset": -0.1}]
    count = 0
    for scene in ("shield", "intercept", "race", "aerial"):
        for right in (False, True):
            batch = football_sim.duels(actions, scene=scene, right=right)
            for action, trial in zip(actions, batch, strict=True):
                cmd = [cli, "--duel", scene]
                if right:
                    cmd.append("--right")
                for key, value in action.items():
                    cmd.extend(["--" + key.replace("_", "-"), str(value)])
                result = json.loads(subprocess.check_output(cmd))
                stats = result["duel"]
                winner, basic, peaks, balances, contact, air = trial
                assert winner == stats["first_header"]
                assert basic[:2] == (result["header_tick"], result["goal_tick"])
                assert math.isclose(basic[2], result["closest_m"], abs_tol=1e-6)
                assert contact == stats["contact_ticks"] and air == stats["aerial_ticks"]
                for values, key in [(peaks, "peak_m"), (balances, "takeoff_balance")]:
                    torch.testing.assert_close(torch.tensor(values), torch.tensor([j[key] for j in stats["jumps"]]))
                count += 1
    for bad in [{"defender_jump_ms": -1}, {"attacker_brace": 2}, {"defender_height": float("nan")}]:
        try:
            football_sim.duels([bad])
        except ValueError:
            continue
        raise AssertionError(bad)
    print(f"{count} A2 trials matched including first header, contacts, balance and jump heights.")


check_duels()
