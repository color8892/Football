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
    full = 648000 + 120*sum(r["added"])
    shootout = [e for e in history if e["kind"] == "shootout"]
    assert all(60 <= x <= 600 for x in r["added"]) and history[0]["team"] == int(swapped)
    assert history[-1]["tick"] == full if not shootout else history[-1]["tick"] > full
    # Somebody always wins, and only a draw needs penalties.
    level = r["score"][0] == r["score"][1]
    assert bool(shootout) == level and r["winner"] in (0, 1)
    decider = r["shootout"] if level else r["score"]
    assert decider[r["winner"]] > decider[1-r["winner"]]
    assert history[-1]["kind"] == "fulltime"
    counts = Counter(e["kind"] for e in history)
    release = median((b["tick"]-a["tick"])/120 for a,b in zip(history,history[1:])
                     if a["kind"] in ("receive","intercept") and b["kind"] in ("pass","through","cutback","one_two","long","shot"))
    passes, completed = sum(r["passes"]), sum(r["completed"])
    assert baseline["completed"]/baseline["passes"] < completed/passes <= 1
    assert 0 < r["turnovers"] < baseline["turnovers"]
    assert 0 < passes < baseline["passes"] and sum(r["possession"]) > baseline["controlled_ticks"]
    assert release > baseline["release_seconds"]
    assert sum(r["score"]) + sum(r["shootout"]) == sum(e.get("points", 0) for e in history) and counts["shot"] > 0
    assert counts["catch"] and counts["parry"] and counts["header"] and counts["second_ball"]
    assert min(f["energy"] for f in r["fitness"]) < .95
    assert any(f["sprint_m"] > 0 and f["jumps"] > 0 for f in r["fitness"])
    # No live foot strike without a corresponding swept boot contact.
    impacts = {(c["tick"],c["player"],c["action"]) for c in r["contacts"]}
    held = set()
    for index,e in enumerate(history[1:], start=1):
        prev = history[index-1]
        if e["kind"] == "catch":
            held.add(e["player"])
        if e["kind"] in ("pass","through","cutback","one_two","knock","cross","long","shot"):
            # A countdown leaves the same restart pending. A 'too_slow'
            # decision instead awards a new restart to the other team.
            if prev["kind"] == "countdown" and index >= 2:
                restart = history[index-2]
                if (restart["kind"] in ("goal_kick", "throw")
                        and restart["player"] == prev["player"] == e["player"]
                        and restart["team"] == prev["team"] == e["team"]):
                    prev = restart
            if prev["kind"] not in ("kickoff","halftime","goal_kick","free_kick","corner","offside","penalty","throw","indirect","drop") and e["player"] not in held:
                assert (e["tick"],e["player"],e["kind"]) in impacts, e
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
