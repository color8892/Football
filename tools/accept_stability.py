"""A49–A52. Compare a rendered replay with the identical no-render CLI run."""
import json
from pathlib import Path
import subprocess

from match_checks import validate


ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/a52"
game = json.loads((OUT / "duels.json").read_bytes())
r = game["outcome"]
validate(r, 11, 90)
o = game["options"]
assert not o["legacy_physics"]
cmd = [ROOT / "target/release/football-cli", "--match", "11", "--seconds", "90",
       "--blue", "press", "--red", "counter", "--seed", "83"]
assert r == json.loads(subprocess.check_output(cmd)), "Recording changed the match"
frames = game["frames"]
assert len(frames) == 2701 and all(len(f["balance"]) == 22 for f in frames)
assert all(0 <= x <= 1 for f in frames for x in f["balance"])
events = r["events"]
losses = []
for k, e in enumerate(events):
    if e["kind"] != "off_balance":
        continue
    t, i = e["tick"], e["player"]
    f = (t + 3) // 4
    assert frames[f - 1]["owner"] == i and frames[f]["owner"] is None
    assert frames[f]["balance"][i] < 0.73
    assert any(h["player"] == i and h["opponent"] is not None for h in frames[f]["reactions"])
    assert not any(c["player"] == i and t <= c["tick"] < t + 12 for c in r["contacts"])
    next_touch = next(x for x in events[k+1:] if x["kind"] in ("receive", "intercept"))
    assert next_touch["tick"] > t
    losses.append(dict(tick=t, player=i, balance=frames[f]["balance"][i],
                       regained_by=next_touch["player"], delay_ticks=next_touch["tick"]-t))
assert sum(r["mechanics"]["balance_losses"]) == len(losses) >= 2
assert any(x["player"] == x["regained_by"] for x in losses)
assert any(x["player"] // 11 != x["regained_by"] // 11 for x in losses)

def executions(result):
    for hit in result["contacts"]:
        if "execution" in hit:
            info = hit["execution"]
            assert all(0 <= x <= 1 for x in info.values())
            assert 0 < info["quality"] <= 1 and hit["part"] in ("head", "left_boot", "right_boot")
            yield hit

kicks = list(executions(r))
assert any(x["execution"]["fatigue"] > 0 and x["execution"]["quality"] < 1 for x in kicks)
assert any(x["execution"]["quality"] == 1 for x in kicks)
aerial = json.loads((ROOT / "target/a34/headers.json").read_bytes())["outcome"]
headers = [x for x in executions(aerial) if x["part"] == "head" and x["execution"]["contest"] > 0]
assert len(headers) == sum(aerial["mechanics"]["contested_headers"]) >= 2
assert all(h["execution"]["quality"] < 1 for h in headers)
baseline = json.loads(subprocess.check_output(cmd + ["--legacy-physics"]))
assert not any(baseline["mechanics"]["balance_losses"])
assert not list(executions(baseline))
report = dict(losses=losses, headers=headers, mechanics=r["mechanics"])
(OUT / "report.json").write_text(json.dumps(report, indent=2))
print("STABILITY OK", len(losses), "loose balls,", len(headers),
      "contested headers, replay identical to unrecorded CLI")
