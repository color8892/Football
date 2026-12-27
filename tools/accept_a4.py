"""Exercise the same drills via CLI, PyO3 and a headless Godot Skeleton3D."""
import json
import math
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/a4"
OUT.mkdir(exist_ok=True)
sys.path.insert(0, str(ROOT / "target/release"))
import football_sim

CLI = ROOT / "target/release/football-cli"
cases = ["dribble", "sprint", "turn", "turn --turn-deg 30", "turn --turn-deg 90",
         "trap", "trap --receive-speed 4", "trap --receive-speed 14",
         "trap --cushion 0", "shield", "shield --brace 0"]
paths = []
clips = {}
errors = []


def check(case, right):
    path = OUT / f"{len(paths):02}.json"
    paths.append(path)
    args = [CLI, "--ground", *case.split(), "--replay", path]
    if right:
        args.append("--right")
    result = json.loads(subprocess.check_output(args))
    clip = json.loads(path.read_text())
    assert result == clip["outcome"]
    frames = clip["frames"]
    settings = clip["ground"]
    keys = ("pace", "turn_deg", "receive_speed", "cushion", "brace")
    action = tuple(settings[k] for k in keys)
    py, = football_sim.ground(settings["drill"], [action], right=right)
    taps = result["touches"]
    assert py[0] == len(taps) > 0
    for value, key in zip(py[1:], ("max_lead", "end_distance", "end_speed",
                                   "pressure_ticks", "defender_touch")):
        assert math.isclose(value, result[key], abs_tol=1e-5)
    for f in frames:
        assert f["ball"][1] >= 0.10
        for p in f["players"]:
            for toe in p["toes"]:
                assert math.dist(toe, f["ball"]) >= 0.1699, (case, toe)
        if len(f["players"]) == 2:
            assert math.dist(*(p["feet"] for p in f["players"])) >= 0.53999
    for t in taps:
        tick = t["tick"]
        u = t["time_s"] * 120 - tick + 1
        assert -0.0001 <= u <= 1.0001
        a, b = [f["players"][t["player"]]["toes"][t["foot"]] for f in frames[tick-1:tick+1]]
        assert math.dist([x+(y-x)*u for x, y in zip(a, b)], t["toe"]) < 1e-5
        errors.append(abs(math.dist(t["ball"], t["toe"]) - 0.17))
        assert errors[-1] < 0.0001, (case, tick, errors[-1])
        assert math.isclose(0.43 * math.dist(t["incoming"], t["outgoing"]),
                            t["impulse_ns"], abs_tol=1e-5)
        assert sum((v-w)*n for v, w, n in zip(t["incoming"], t["foot_velocity"], t["normal"])) < 0
    return clip


for case in cases:
    left, right = check(case, False), check(case, True)
    for a, b in zip(left["frames"], right["frames"], strict=True):
        x, y, z = a["ball"]
        assert math.dist([-x, y, z], b["ball"]) < 0.0001, case
    for a, b in zip(left["outcome"]["touches"], right["outcome"]["touches"], strict=True):
        assert a["tick"] == b["tick"] and a["foot"] != b["foot"]
    clips[case] = left
r = {key: clip["outcome"] for key, clip in clips.items()}
assert len(r["dribble"]["touches"]) >= 4 and r["dribble"]["max_lead"] < 0.8
assert r["sprint"]["max_lead"] > 1.7 * r["dribble"]["max_lead"]
assert r["sprint"]["end_speed"] > 5
sprint = clips["sprint"]["frames"]
assert math.dist(sprint[90]["ball"], sprint[90]["players"][0]["feet"]) < 0.8
assert max(math.hypot(*f["omega"][::2]) for f in sprint) > 25
for case in cases:
    if case.startswith("turn"):
        assert r[case]["end_distance"] < 0.9
        assert clips[case]["frames"][-1]["ball"][0] > 1
    if case.startswith("trap") and "cushion" not in case:
        assert r[case]["end_distance"] < 0.5 and r[case]["end_speed"] < 0.3
assert r["trap --cushion 0"]["end_distance"] > 1.5
assert r["trap"]["touches"][0]["foot_velocity"][2] > 0.5
assert clips["shield"]["frames"][0] == clips["shield --brace 0"]["frames"][0]
assert r["shield"]["pressure_ticks"] > 240 and not r["shield"]["defender_touch"]
assert r["shield --brace 0"]["defender_touch"] and r["shield"]["end_distance"] < 0.8

env = dict(os.environ, XDG_DATA_HOME=str(ROOT / "target/godot-data"))
for key in ("DISPLAY", "WAYLAND_DISPLAY"):
    env.pop(key, None)
proc = subprocess.run(["godot", "--headless", "--disable-render-loop", "--path",
                       ROOT / "client/godot", "--", "--check", *paths],
                      env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=25)
(OUT / "godot.log").write_text(proc.stdout)
assert not proc.returncode and "ERROR" not in proc.stdout and proc.stdout.count("GROUND ") == len(paths), proc.stdout[-1600:]
rigs = [json.loads(line[4:]) for line in proc.stdout.splitlines() if line.startswith("RIG ")]
assert len(rigs) == sum(len(c["frames"][0]["players"]) for c in clips.values()) * 2
for rig in rigs:
    assert rig["min_sole"] >= -0.00002 and rig["ground_error"] < 0.04, rig
    assert rig["max_leg"] <= 0.4521 and rig["max_step"] < 0.14, rig
assert max(rig["brace"] for rig in rigs) > 240
print(f"A4 OK: {len(paths)} clips, {len(paths)*361} frames, {len(errors)} touches, max contact error {max(errors):.7f} m")
