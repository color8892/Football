"""A7–A11. Pair mirrored trials and check the continuous player rigs."""
import json
import math
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/play"
OUT.mkdir(exist_ok=True)
sys.path.insert(0, str(ROOT / "target/release"))
import football_sim

CLI = ROOT / "target/release/football-cli"
groups = {
    7: "near far smash glance layoff dive clearance contest deny",
    8: "poke intercept slide block",
    9: "catch parry punch claim spill rush",
    10: "sequence scramble",
    11: "box break recycle wide",
}
extra = {
    7: [("near", "timing_ms", 350), ("smash", "power", 0.2)],
    8: [(n, "timing_ms", 350) for n in groups[8].split()] + [
        ("slide", "timing_ms", -200), ("slide", "offset", -0.2)],
    9: [("parry", "reaction_ms", 600), ("rush", "reaction_ms", 600),
        ("catch", "grip", 0.1), ("punch", "grip", 0.95)],
    11: [("box", "grip", 1), ("box", "timing_ms", 300), ("box", "power", 0.85),
         ("box", "power", 0.32), ("box", "power", 1), ("recycle", "power", 0.85)],
    10: [("sequence", "grip", 0), ("sequence", "reaction_ms", 700),
         ("sequence", "timing_ms", 300), ("scramble", "reaction_ms", 600)],
}
stages = [int(sys.argv[1])] if len(sys.argv) > 1 else [7,8,9,10]
paths = []
reports = {}
parts = ["head", "chest", "hip", "left_boot", "right_boot", "left_glove", "right_glove"]


def trial(scene, options, right):
    key = scene + "".join(f"-{k}-{v}" for k, v in options.items())
    path = OUT / f"{key}-{'R' if right else 'L'}.json"
    paths.append(path)
    cmd = [CLI, "--play", scene, "--replay", path]
    for k, v in options.items():
        cmd.extend(["--"+k.replace("_", "-"), str(v)])
    if right:
        cmd.append("--right")
    result = json.loads(subprocess.check_output(cmd))
    clip = json.loads(path.read_text())
    assert clip["outcome"] == result
    frames = clip["frames"]
    assert len(frames) == (961 if "teams" in result else 601)
    if not right:
        reports[key] = result
    py, = football_sim.plays(scene, [options], right=right)
    assert py[:5] == tuple(result[k] for k in ("goal_tick", "held", "second_ball", "fall_tick", "recovery_tick"))
    if "teams" in result:
        stats = result["teams"]
        summary, = football_sim.teams(scene, [options], right=right)
        assert summary == (result["goal_tick"], result["second_ball"], stats["second_control"],
                           stats["exit_tick"], stats["reversals"],
                           [(c["tick"], c["side"], c["role"]) for c in stats["controls"]])
        for frame in frames:
            players = frame["players"]
            assert len({p["role"] for p in players}) == len(players) == 10
            for j, player in enumerate(players):
                for other in players[:j]:
                    assert math.dist(player["points"][2][::2], other["points"][2][::2]) > 0.52, (key, j)
            for side in ({"marker", "back", "cover", "outlet"},
                         {"forward", "near_run", "far_run", "pivot", "kicker"}):
                assert sum(p["role"] in side and p["phase"] in {"race", "carry", "finish", "press"}
                           for p in players) <= 1
        for change in stats["controls"]:
            if change["role"] == "keeper":
                assert result["held"]
                continue
            i = change["tick"]
            assert any(i-11 <= e["tick"] <= i and e["role"] == change["role"]
                       and e["part"].endswith("boot") for e in result["events"])
            for f in frames[i-11:i+1]:
                player = next(p for p in f["players"] if p["role"] == change["role"])
                assert math.dist(f["ball"][::2], player["points"][2][::2]) < 0.901
                assert f["ball"][1] < 0.431
            jobs = [p["phase"] for p in frames[i+1]["players"]]
            assert {"carry", "press", "support", "retreat"} <= set(jobs)
    previous = -1
    for e, other in zip(result["events"], py[5], strict=True):
        assert previous <= e["time_s"] <= (len(frames)-1)/120
        previous = e["time_s"]
        assert other[:3] == (e["tick"], e["role"], e["action"])
        assert math.dist(other[3], e["outgoing"]) < 1e-5
        assert abs(math.dist(e["ball"], e["center"]) - 0.11 - e["radius"]) < 0.00002, (key, e)
        tick = e["tick"]
        u = e["time_s"]*120 - tick + 1
        assert -0.0001 <= u <= 1.0001
        if e["role"] == "pitch":
            assert e["outgoing"][1] > 0 and abs(e["ball"][1]-0.11) < 0.00001
            continue
        idx = parts.index(e["part"])
        a, b = [next(p for p in f["players"] if p["role"] == e["role"])["points"][idx]
                for f in frames[tick-1:tick+1]]
        assert math.dist(e["center"], [x+(y-x)*u for x, y in zip(a, b)]) < 0.00002
    for tick, f in enumerate(frames):
        assert f["ball"][1] > 0.08, (key, tick)
        for p in f["players"]:
            radii = [0.115, 0.19, 0.16, p["boot"], p["boot"]]
            if p["role"] == "keeper":
                radii += [0.095, 0.095]
            for pt, radius in zip(p["points"], radii):
                assert math.dist(pt, f["ball"]) >= 0.11+radius-0.0001, (key, tick, p["role"])
    if result["held"]:
        assert result["events"][-1]["action"] == "catch" and not result["goal_tick"]
        for f in frames[result["events"][-1]["tick"]:]:
            gloves = f["players"][-1]["points"][5:]
            assert min(math.dist(g, f["ball"]) for g in gloves) < 0.27
    if result["goal_tick"]:
        i = result["goal_tick"]
        x, y, z = result["goal_position"]
        assert abs(z+8.11) < 1e-5 and abs(x) <= 3.55 and 0 <= y <= 2.33
        assert frames[i-1]["ball"][2] > -8.11 >= frames[i]["ball"][2]
    return clip


def pair(name, opts):
    left, right = trial(name, opts, False), trial(name, opts, True)
    assert left["outcome"].get("teams") == right["outcome"].get("teams")
    for a, b in zip(left["frames"], right["frames"], strict=True):
        x, y, z = a["ball"]
        assert math.dist([-x, y, z], b["ball"]) < 0.0002, (name, opts)
    for a, b in zip(left["outcome"]["events"], right["outcome"]["events"], strict=True):
        assert (a["tick"], a["role"], a["action"]) == (b["tick"], b["role"], b["action"])


def actions(label):
    return [e["action"] for e in reports[label]["events"]]


for stage in stages:
    for scene in groups[stage].split():
        pair(scene, {})
    for scene, key, value in extra[stage]:
        pair(scene, {key: value})

if 7 in stages:
    assert all(reports[n]["goal_tick"] for n in ("near", "far", "dive", "smash", "contest"))
    assert actions("near-timing_ms-350") == ["strike"]
    assert reports["smash"]["events"][1]["outgoing"][1] < -3
    assert reports["smash-power-0.2"]["goal_tick"] is None
    assert reports["glance"]["events"][1]["outgoing"][0] > 10
    assert 0 < reports["layoff"]["events"][1]["outgoing"][2] < reports["clearance"]["events"][1]["outgoing"][2]
    assert reports["dive"]["fall_tick"] < reports["dive"]["recovery_tick"]
    assert actions("deny")[-1] == "clearance" and reports["deny"]["aerial_ticks"] > 0
if 8 in stages:
    for n in groups[8].split():
        assert n in actions(n) and n not in actions(n+"-timing_ms-350")
    assert not reports["block"]["goal_tick"] and reports["block-timing_ms-350"]["goal_tick"]
    assert reports["slide"]["fall_tick"] < reports["slide"]["recovery_tick"]
    assert reports["slide-timing_ms-350"]["fall_tick"] is None
    assert "deflection" in actions("slide-timing_ms--200")
    assert "slide" in actions("slide-offset--0.2")
if 9 in stages:
    assert reports["catch"]["held"] and reports["claim"]["held"]
    assert actions("punch")[-1] == "punch" and reports["punch-grip-0.95"]["held"]
    assert "spill" in actions("catch-grip-0.1") and not reports["spill"]["held"]
    for n in ("parry", "rush"):
        assert not reports[n]["goal_tick"] and reports[n+"-reaction_ms-600"]["goal_tick"]
    assert reports["rush"]["events"][1]["ball"][2] > -6.4
if 10 in stages:
    assert actions("sequence") == ["strike", "header", "catch"]
    assert reports["sequence-reaction_ms-700"]["goal_tick"]
    assert actions("sequence-timing_ms-300") == ["strike"]
    for n in ("sequence-grip-0", "scramble"):
        assert reports[n]["second_ball"] == "support" and actions(n)[-1] == "follow_up"
        assert reports[n]["goal_tick"] > reports[n]["events"][-1]["tick"]
    assert actions("scramble-reaction_ms-600") == ["strike"]

if 11 in stages:
    assert reports["break"]["events"][:2] == reports["recycle"]["events"][:2]
    for name, role in [("break", "outlet"), ("recycle", "pivot")]:
        result = reports[name]
        assert result["aerial_ticks"] and actions(name)[1] == "clearance"
        assert result["second_ball"] == result["teams"]["second_control"] == role
    assert reports["break"]["teams"]["exit_tick"] and "tackle" in actions("break")
    assert reports["recycle-power-0.85"]["teams"]["reversals"] >= 2
    assert reports["wide"]["held"] and reports["wide"]["events"][1]["tick"] > reports["box"]["events"][1]["tick"]
    for name, role in [("box", "forward"), ("box-power-0.32", "far_run")]:
        assert reports[name]["second_ball"] == role
        assert actions(name)[:3] == ["strike", "header", "spill"]
        assert next(e for e in reports[name]["events"] if e["action"] == "follow_up")["outgoing"][2] < 0
    assert reports["box"]["goal_tick"] and not reports["box-power-0.32"]["goal_tick"]
    assert "miscue" in actions("box-power-1")
    assert reports["box-power-0.85"]["teams"]["second_control"] is None
    assert reports["box-grip-1"]["held"] and not reports["box-grip-1"]["second_ball"]
    assert actions("box-timing_ms-300") == ["strike"]

env = dict(os.environ, XDG_DATA_HOME=str(ROOT / "target/godot-data"))
for name in ("DISPLAY", "WAYLAND_DISPLAY"):
    env.pop(name, None)
proc = subprocess.run(["godot", "--headless", "--disable-render-loop", "--path", ROOT/"client/godot",
                       "res://play.tscn", "--", "--check", *paths], env=env, text=True,
                      stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=180)
suffix = "all" if len(stages)>1 else str(stages[0])
(OUT / f"godot-{suffix}.log").write_text(proc.stdout)
assert not proc.returncode and "ERROR" not in proc.stdout, proc.stdout[-1500:]
rows = [s.split() for s in proc.stdout.splitlines() if s.startswith("PLAY ")]
assert len(paths) == len(rows)
for row in rows:
    metrics = dict(field.split("=") for field in row[2:])
    assert float(metrics["step"]) < 0.19 and float(metrics["error"]) < 0.00003, row
    assert float(metrics["arm"]) < 0.3201 and float(metrics["leg"]) < 0.4521, row
(OUT / f"results-{suffix}.json").write_text(json.dumps(reports, indent=2))
print(f"Stages {stages}: {len(paths)} clips, {len(paths)*(961 if 11 in stages else 601)} frames, "
      f"{sum(len(r['events']) for r in reports.values())*2} contacts")
