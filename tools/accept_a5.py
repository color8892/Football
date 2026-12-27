"""Run A5 through the CLI, Python and actual Godot player bones without rendering."""
import json
import math
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/a5"
OUT.mkdir(exist_ok=True)
sys.path.insert(0, str(ROOT / "target/release"))
import football_sim

CLI = ROOT / "target/release/football-cli"
PRESETS = "short long cross lofted driven inswing outswing cutback".split()
cases = {name: (name, {}) for name in PRESETS}
cases.update({
    "early_drop": ("cross", dict(swing=12)),
    "fast": ("cross", dict(swing=18)),
    "near": ("cross", dict(distance=12)),
    "far": ("cross", dict(distance=20)),
    "plant": ("cross", dict(plant=0.01)),
    "slight": ("cross", dict(plant=0.001)),
    "wide": ("cross", dict(plant=-0.20)),
    "soft": ("cross", dict(receive_speed=7)),
    "hard": ("cross", dict(receive_speed=7, cushion=0)),
    "slow": ("short", dict(swing=4, distance=30)),
})
paths = []
errors = []


def match(a, b):
    if a is None or b is None:
        assert a is b
    elif isinstance(a, (list, tuple)):
        for x, y in zip(a, b, strict=True):
            match(x, y)
    else:
        assert math.isclose(a, b, abs_tol=1e-5), (a, b)


def run(label, right):
    kind, options = cases[label]
    path = OUT / f"{label}-{'R' if right else 'L'}.json"
    paths.append(path)
    args = [CLI, "--pass", kind, "--replay", path]
    if right:
        args.append("--right")
    for key, value in options.items():
        args.extend(["--" + key.replace("_", "-"), str(value)])
    r = json.loads(subprocess.check_output(args))
    data = json.loads(path.read_text())
    assert data["outcome"] == r
    frames = data["frames"]
    touch = r["touches"]
    a, b = r["arrival"], r["first_bounce"]
    py, = football_sim.passes(kind, [options], right=right)
    match(py, [touch[0]["outgoing"] if touch else None, r["launch_spin"], r["peak_m"],
               (a["time_s"], a["position"]) if a else None, b["position"] if b else None])
    support = int(right)
    for f in frames:
        toes = f["players"][0]["toes"]
        assert toes[support] == frames[0]["players"][0]["toes"][support]
        assert min(math.dist(f["ball"], toe) for toe in toes) > 0.15495, label
    if label in ("wide", "hard"):
        assert not touch and a is None and b is None and r["launch_spin"] is None
        return data
    assert len(touch) == 1, label
    t = touch[0]
    assert t["foot"] == 1-support and 0.58 < t["time_s"] < 0.62
    errors.append(abs(math.dist(t["ball"], t["toe"]) - 0.155))
    assert errors[-1] < 0.00002
    match(t["impulse_ns"], 0.43*math.dist(t["incoming"], t["outgoing"]))
    match(t["outgoing"], frames[t["tick"]]["velocity"])
    match(r["launch_spin"], frames[t["tick"]]["omega"])
    if label == "slow":
        assert a is None
    else:
        assert a and a["time_s"] > t["time_s"]
        match(a["position"][0], (16-data["ground"]["distance"])*(1 if right else -1))
        at = a["time_s"]*120
        i = int(at)
        pos = [x+(y-x)*(at-i) for x, y in zip(frames[i]["ball"], frames[i+1]["ball"])]
        assert math.dist(a["position"], pos) < 0.00005
    return data


reports = {}
for label in cases:
    left, right = run(label, False), run(label, True)
    for f, g in zip(left["frames"], right["frames"], strict=True):
        x, y, z = f["ball"]
        assert math.dist([-x, y, z], g["ball"]) < 0.0002, label
    reports[label] = left["outcome"]


def gate(label):
    return reports[label]["arrival"]["position"]


def time(label):
    return reports[label]["arrival"]["time_s"]


assert reports["short"]["peak_m"] < 0.14 and reports["cutback"]["peak_m"] < 0.14
assert reports["cutback"]["touches"][0]["outgoing"][2] > 4
assert reports["long"]["first_bounce"]["position"][0] > 14
assert gate("driven")[1] < 0.5 and 1.85 < gate("cross")[1] < 2.25 < gate("lofted")[1]
assert time("near") < time("cross") < time("far")
assert time("fast") < time("cross") < time("early_drop")
assert abs(gate("plant")[2]) > 0.5 and abs(gate("slight")[1]-gate("cross")[1]) < 0.04
for name, sign in [("inswing", -1), ("outswing", 1)]:
    r = reports[name]
    vx, _, vz = r["touches"][0]["outgoing"]
    assert r["launch_spin"][1] * sign < -20
    assert (gate(name)[2] - (3 + vz*16/vx)) * sign > 0.5
    assert abs(gate(name)[2]) < 0.2

env = dict(os.environ, XDG_DATA_HOME=str(ROOT / "target/godot-data"))
for key in ("DISPLAY", "WAYLAND_DISPLAY"):
    env.pop(key, None)
proc = subprocess.run(["godot", "--headless", "--disable-render-loop", "--path", ROOT / "client/godot",
                       "--", "--check", *paths], env=env, text=True, stdout=subprocess.PIPE,
                      stderr=subprocess.STDOUT, timeout=30)
(OUT / "godot.log").write_text(proc.stdout)
assert not proc.returncode and "ERROR" not in proc.stdout, proc.stdout[-1300:]
rigs = [json.loads(s[4:]) for s in proc.stdout.splitlines() if s.startswith("RIG ")]
assert len(rigs) == len(paths) == proc.stdout.count("GROUND ")
for rig in rigs:
    assert rig["ground_error"] < 0.00002 and rig["max_leg"] < 0.4521 and rig["max_step"] < 0.19, rig
(OUT / "report.json").write_text(json.dumps(reports, indent=2))
print(f"A5 OK: {len(paths)} clips, {len(paths)*361} frames, {len(errors)} touches, max contact error {max(errors):.7f} m")
