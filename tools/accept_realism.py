"""A15.5 long runs. Use --existing only for the two already-run local candidates."""
from collections import Counter
import json
from pathlib import Path
from statistics import mean, median
import subprocess
import sys

from match_checks import validate

root = Path(__file__).resolve().parents[1]
out = root / "target/matches"
out.mkdir(exist_ok=True, parents=True)
# Frozen metrics from the A15 counter-v-balanced 90-minute run.
baseline = dict(score=[21,9], passes=3370, completed=1963, turnovers=1549,
                shots=106, controlled_ticks=160250, release_seconds=0.30)
summaries = []
for swapped in (False, True):
    blue, red = ("balanced", "counter") if swapped else ("counter", "balanced")
    path = root / "target" / ("swap155.json" if swapped else "long155.json")
    if "--existing" not in sys.argv:
        cmd = [root/"target/release/football-cli", "--match", "11", "--seconds", "5400",
               "--blue", blue, "--red", red]
        if swapped:
            cmd.append("--red-starts")
        with path.open("w") as output:
            subprocess.run(cmd, stdout=output, check=True)
    r = json.loads(path.read_text())
    validate(r,11,5400)
    history = r["events"]
    assert history[0]["team"] == int(swapped) and history[-1]["tick"] == 648000
    assert history[-1]["kind"] == "fulltime"
    counts = Counter(e["kind"] for e in history)
    release = median((b["tick"]-a["tick"])/120 for a,b in zip(history,history[1:])
                     if a["kind"] in ("receive","intercept") and b["kind"] in ("pass","through","cutback","one_two","long","shot"))
    passes, completed = sum(r["passes"]), sum(r["completed"])
    assert baseline["completed"]/baseline["passes"] < completed/passes <= 1
    assert 0 < r["turnovers"] < baseline["turnovers"]
    assert 0 < passes < baseline["passes"] and sum(r["possession"]) > baseline["controlled_ticks"]
    assert release > baseline["release_seconds"]
    assert sum(r["score"]) == counts["goal"] and counts["shot"] > 0
    assert counts["catch"] and counts["parry"] and counts["header"] and counts["second_ball"]
    assert min(f["energy"] for f in r["fitness"]) < .95
    assert any(f["sprint_m"] > 0 and f["jumps"] > 0 for f in r["fitness"])
    # No live foot strike without a corresponding swept boot contact.
    impacts = {(c["tick"],c["player"],c["action"]) for c in r["contacts"]}
    held = set()
    for prev,e in zip(history,history[1:]):
        if e["kind"] == "catch":
            held.add(e["player"])
        if e["kind"] in ("pass","through","cutback","one_two","knock","cross","long","shot"):
            if prev["kind"] not in ("kickoff","halftime","goal_kick","free_kick","corner","offside","penalty") and e["player"] not in held:
                assert (e["tick"],e["player"],e["kind"]) in impacts
            held.clear()
    summary=dict(blue=blue,red=red,red_starts=swapped,score=r["score"],passes=passes,
                 completed=completed,completion=completed/passes,turnovers=r["turnovers"],
                 controlled_ticks=sum(r["possession"]),release_seconds=release,
                 median_hold_seconds=median(r["holds"])/120,glove_saves=r["saves"],
                 mean_metres=mean(f["metres"] for f in r["fitness"]),
                 contacts=len(r["contacts"]),counts=counts,fitness=r["fitness"])
    summaries.append(summary)
    print(blue,red,r["score"],f"{completed}/{passes} ({completed/passes:.1%})",
          "turnovers",r["turnovers"],"release",release)
(out/"realism.json").write_text(json.dumps(dict(baseline=baseline,trials=summaries),indent=2))
print("A15.5 OK: two full-length matches")
