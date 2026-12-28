"""A12–A15 continuous match acceptance. No display server or graphics loop."""
from collections import Counter
from match_checks import validate
import json
import math
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "target/release"
OUT = ROOT / "target/matches"
OUT.mkdir(exist_ok=True)
sys.path.insert(0, str(BUILD))
import football_sim

tests = [
    (7, "wide", "press", 231, 231, False, 60),
    (11, "counter", "balanced", 433, 433, False, 60),
    (7, "wide", "press", 321, 231, False, 120),
    (11, "counter", "wide", 433, 442, False, 120),
    (11, "counter", "balanced", 433, 433, False, 180),
    (7, "counter", "press", 231, 231, True, 180),
    (7, "balanced", "press", 231, 231, False, 180),
    (11, "press", "wide", 433, 433, False, 300),
    # Long enough to include offside, which now takes a mistimed run.
    (11, "press", "balanced", 433, 442, False, 1800),
]
totals = Counter()
rows = []
for index, trial in enumerate(tests):
    n, blue, red, bs, rs, starts, seconds = trial
    cmd = [BUILD / "football-cli", "--match", str(n), "--seconds", str(seconds),
           "--blue", blue, "--red", red, "--blue-shape", str(bs), "--red-shape", str(rs)]
    if starts:
        cmd.append("--red-starts")
    result = json.loads(subprocess.check_output(cmd))
    history = result["events"]
    assert history[0]["kind"] == "kickoff" and history[0]["team"] == int(starts)
    assert history[-1]["kind"] == "fulltime" and history[-1]["tick"] == seconds * 120
    assert [(e["tick"], e["team"]) for e in history if e["kind"] == "halftime"] == [(seconds*60, 1-int(starts))]
    validate(result, n, seconds)
    assert result["turnovers"] and all(result["passes"]) and all(result["completed"])
    assert 0 < sum(result["possession"]) <= seconds*120
    for team in (0,1):
        assert result["completed"][team] <= result["passes"][team]
        goals = [e for e in history if e["team"] == team and e["kind"] == "goal"]
        assert sum(e["points"] for e in goals) == result["score"][team]
        for goal in goals:
            end = (1 if team else -1) * (-1 if goal["tick"] >= seconds*60 else 1)
            assert goal["ball"][2]*end >= (32 if n==7 else 52.5)+0.109
    for e in history:
        assert all(math.isfinite(x) for x in e["ball"])
        if e["target"] is not None:
            assert (e["target"] == e["player"]) == (e["kind"] == "knock") and e["target"]//n == e["team"]
    py, = football_sim.matches([trial[:-1]], seconds=seconds)
    assert py[:-1] == tuple(result[k] for k in ("score","possession","passes","completed","shots","turnovers"))
    assert py[-1] == [(e["tick"],e["kind"],e["team"]) for e in history]
    counts = Counter(e["kind"] for e in history)
    totals.update(counts)
    rows.append(dict(trial=trial, counts=counts, **result))
    if index < 2:
        path = ROOT / f"client/godot/match-{n}.json"
        clip = json.loads(path.read_text())
        assert clip["outcome"] == result
        assert len(clip["frames"]) == seconds*30+1
        gap = math.inf
        for j, frame in enumerate(clip["frames"]):
            assert frame["tick"] == j*4 and len(frame["players"]) == 2*n
            assert frame["ball"][1] >= 0.08
            hips = [actor["points"][2][::2] for actor in frame["players"]]
            for k, hip in enumerate(hips):
                for other in hips[:k]:
                    gap = min(gap, math.dist(hip, other))
        assert gap > 0.52, gap
        rows[-1]["min_gap_m"] = gap
        del clip
        env = dict(os.environ, XDG_DATA_HOME=str(ROOT/"target/godot-data"))
        for var in ("DISPLAY","WAYLAND_DISPLAY"):
            env.pop(var, None)
        proc = subprocess.run(["godot","--headless","--disable-render-loop","--path",ROOT/"client/godot",
                               "res://match_pitch.tscn","--",path,"--check"], env=env,
                              stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=120)
        (OUT/f"godot-{n}.log").write_text(proc.stdout)
        assert proc.returncode == 0 and "MATCH OK" in proc.stdout and "ERROR" not in proc.stdout, proc.stdout[-600:]
    print(n, blue, red, seconds, result["score"], "passes", result["passes"], "turnovers", result["turnovers"])
assert all(totals[k] for k in ("goal","corner","throw","throw_in","offside","free_kick","parry",
                               "tackle","cross","long","through","header","second_ball","shot"))
(OUT/"report.json").write_text(json.dumps(dict(totals=totals,matches=rows),indent=2))
print("A12-A15 OK",len(rows),"matches",sum(t[-1]*120 for t in tests),"physics steps",totals)
