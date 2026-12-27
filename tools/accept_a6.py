"""A6 shots, first contacts, mirror symmetry, scoring, and rig checks."""
import json
import math
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/a6"
OUT.mkdir(exist_ok=True)
sys.path.insert(0, str(ROOT / "target/release"))
import football_sim

CLI = ROOT / "target/release/football-cli"
presets = "place power curl low volley halfvolley".split()
cases = {name: (name, {}) for name in presets}
cases.update({
    "wide": ("power", dict(aim_deg=20)),
    "over": ("power", dict(height=0.048)),
    "post": ("power", dict(aim_deg=13)),
    "inside": ("power", dict(aim_deg=12)),
    "off_balance": ("power", dict(balance=0)),
    "pressure": ("power", dict(pressure=1)),
    "both": ("power", dict(pressure=1, balance=0.5)),
    "early": ("halfvolley", dict(timing_ms=-100)),
    "late": ("volley", dict(timing_ms=50)),
    "plant": ("power", dict(plant=-0.2)),
})
paths = []
errors = []


def run(label, right):
    name, options = cases[label]
    path = OUT / f"{label}-{'R' if right else 'L'}.json"
    paths.append(path)
    cmd = [CLI, "--shot", name, "--replay", path]
    if right:
        cmd.append("--right")
    for key, value in options.items():
        cmd.extend(["--" + key.replace("_", "-"), str(value)])
    r = json.loads(subprocess.check_output(cmd))
    data = json.loads(path.read_text())
    frames = data["frames"]
    assert r == data["outcome"] and len(frames) == 361
    strike = next((t for t in r["touches"] if t["player"] == 0 and t["foot"] != right), None)
    assert (strike and strike["tick"]) == r["strike_tick"]
    py, = football_sim.shots(name, [options], right=right)
    assert py[:3] == (r["strike_tick"], r["goal_tick"], r["frame_tick"])
    assert py[6] == r["pressure_ticks"]
    crossing = r["arrival"]
    for ref, value in zip((strike and strike["outgoing"], r["launch_spin"],
                           crossing and crossing["position"]), py[3:6]):
        assert (value is None if ref is None else math.dist(value, ref) < 1e-5)
    for f in frames:
        players = f["players"]
        assert players[0]["toes"][right] == frames[0]["players"][0]["toes"][right]
        if len(players) == 2:
            assert math.dist(*(p["feet"] for p in players)) >= 0.53998
        for p in players:
            assert min(math.dist(t, f["ball"]) for t in p["toes"]) > 0.15495, label
    for t in r["touches"]:
        errors.append(abs(math.dist(t["ball"], t["toe"]) - 0.155))
        assert errors[-1] < 0.00002
        assert math.isclose(t["impulse_ns"], 0.43*math.dist(t["incoming"], t["outgoing"]), abs_tol=2e-5)
    if crossing:
        x, y, z = crossing["position"]
        assert abs(z+8.11) < 1e-5
        tick = math.ceil(crossing["time_s"]*120)
        assert frames[tick-1]["ball"][2] > -8.11 >= frames[tick]["ball"][2]
        assert r["goal_tick"] == (tick if abs(x) <= 3.55 and 0 <= y <= 2.33 else None)
    else:
        assert r["goal_tick"] is None
    return data


reports = {}
for label in cases:
    left, right = run(label, False), run(label, True)
    r, mirror = left["outcome"], right["outcome"]
    for key in ("strike_tick", "goal_tick", "feed_bounce_tick", "frame_tick", "pressure_ticks"):
        assert r[key] == mirror[key], (label, key)
    for a, b in zip(left["frames"], right["frames"], strict=True):
        x, y, z = a["ball"]
        assert math.dist([-x, y, z], b["ball"]) < 0.0002, label
    reports[label] = r


def kick(name):
    return reports[name]["touches"][0]


def speed(name):
    return math.hypot(*kick(name)["outgoing"])


assert all(reports[name]["goal_tick"] for name in presets)
assert speed("power") > 1.4*speed("place")
assert reports["low"]["peak_m"] < 0.4
vx, _, vz = kick("curl")["outgoing"]
assert reports["curl"]["launch_spin"][1] > 30
assert -vx*18.11/vz - reports["curl"]["arrival"]["position"][0] > 0.75
assert reports["volley"]["feed_bounce_tick"] is None and kick("volley")["incoming"][1] < 0
assert 0 < kick("halfvolley")["tick"]-reports["halfvolley"]["feed_bounce_tick"] <= 15
assert kick("halfvolley")["incoming"][1] > 0
assert reports["pressure"]["pressure_ticks"] > 0 and speed("pressure") < speed("power")
assert reports["pressure"]["arrival"]["position"][0] < 0 < reports["power"]["arrival"]["position"][0]
assert reports["post"]["frame_tick"] and reports["inside"]["goal_tick"]
assert reports["over"]["arrival"]["position"][1] > 2.44
assert reports["wide"]["arrival"]["position"][0] > 3.66
for name in ("post", "wide", "over", "off_balance", "both", "early", "late", "plant"):
    assert reports[name]["goal_tick"] is None
assert not reports["early"]["touches"] and not reports["plant"]["touches"]
assert kick("late")["foot"] == 0 and speed("late") < 5

env = dict(os.environ, XDG_DATA_HOME=str(ROOT / "target/godot-data"))
for key in ("DISPLAY", "WAYLAND_DISPLAY"):
    env.pop(key, None)
proc = subprocess.run(["godot", "--headless", "--disable-render-loop", "--path",
                       ROOT / "client/godot", "--", "--check", *paths],
                      env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=30)
(OUT / "godot.log").write_text(proc.stdout)
assert proc.returncode == 0 and "ERROR" not in proc.stdout, proc.stdout[-1600:]
rigs = [json.loads(s[4:]) for s in proc.stdout.splitlines() if s.startswith("RIG ")]
assert len(rigs) == len(paths) + 4 and proc.stdout.count("GROUND ") == len(paths)
for rig in rigs:
    assert rig["ground_error"] < 0.00002 and rig["max_leg"] < 0.4521 and rig["max_step"] < 0.19, rig
(OUT / "report.json").write_text(json.dumps(reports, indent=2))
print(f"A6 OK: {len(paths)} clips, {len(paths)*361} frames, {len(errors)} touches, max contact error {max(errors):.7f} m")
