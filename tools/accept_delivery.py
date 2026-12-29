"""A53–A56. Compare five live 11v11 replay excerpts to unrecorded matches."""
import json
from pathlib import Path
import subprocess

from match_checks import validate

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/a56"
scenes = [
    ("duel", 19, "inswing", "header", "forehead"),
    ("glance", 195, "driven", "header", "temple"),
    ("catch", 218, "inswing", "catch", None),
    ("punch", 112, "outswing", "punch", None),
    ("dive", 28, "driven", "header", "forehead"),
]
report = {}
for name, start, kind, action, zone in scenes:
    game = json.loads((OUT / f"{name}.json").read_bytes())
    opts, data = game["options"], game["outcome"]
    assert not opts["legacy_physics"] and len(game["frames"]) == 211
    full = json.loads(subprocess.check_output([
        ROOT / "target/release/football-cli", "--match", "11", "--seconds", "300",
        "--blue", "wide", "--red", "wide", "--seed", str(opts["seed"]),
    ]))
    validate(full, 11, 300)
    offset = start * 120
    for field in ("open_crosses", "contacts", "box_runs", "pursuits"):
        assert data.get(field, []) == [dict(c, tick=c["tick"] - offset) for c in full.get(field, [])
                               if offset <= c["tick"] <= offset + 840], (name, field)
    cross, = data["open_crosses"]
    assert cross["kind"] == kind and cross["flight_time"] > 0
    assert abs(cross["landing"][1] - 0.11) < 1e-4
    kick = next(c for c in data["contacts"] if c["tick"] == cross["tick"])
    assert kick["action"] == "cross" and kick["part"].endswith("boot")
    assert kick["player"] == cross["player"] and kick["after"] == cross["velocity"]
    assert (abs(cross["spin"][1]) < 1.) == (kind == "driven")
    hit, *after = (c for c in data["contacts"] if c["tick"] > kick["tick"])
    assert hit["action"] == action
    assert hit["tick"] - kick["tick"] < 120 * cross["flight_time"]
    if zone:
        assert hit["part"] == "head" and hit["heading"]["zone"] == zone
        assert 0 <= hit["heading"]["drive_mps"] <= 7.001
        if name == "duel":
            assert hit["execution"]["contest"] > 0
            assert min(data["mechanics"]["aerial_impacts"]) > 0
        if name == "dive":
            assert hit["ball"][1] < 1. and [c["action"] for c in after[:2]] == ["parry", "trap"]
    else:
        assert hit["part"].endswith("glove") and hit["ball"][1] > 2.2
        team = hit["player"] // 11
        stat = "claim_catches" if action == "catch" else "claim_punches"
        assert data["mechanics"][stat][team] >= 1
        assert game["frames"][hit["tick"] // 4]["players"][hit["player"]]["phase"] in ("rise", "descend")
        owner = game["frames"][(hit["tick"] + 3) // 4]["owner"]
        assert (owner == hit["player"]) == (action == "catch")
    runs, = data["box_runs"]
    lanes = runs["lanes"]
    assert runs["tick"] == cross["tick"] and runs["receiver"] == cross["receiver"]
    assert [x["lane"] for x in lanes] == ["near", "far", "spot"]
    assert len({x["player"] for x in lanes}) == 3
    assert all(x["player"] // 11 == kick["player"] // 11 and x["player"] != kick["player"] for x in lanes)
    for run in lanes:
        if run["player"] != runs["receiver"]:
            assert any(f["players"][run["player"]]["phase"] == run["lane"] for f in game["frames"]
                       if kick["tick"] + 6 <= f["tick"] < hit["tick"])
    reads = data.get("pursuits", [])
    for read in reads:
        assert read["reaction_ticks"] >= 8
        assert any(c["tick"] == read["tick"]-read["reaction_ticks"] and c["action"] == read["cause"]
                   for c in data["contacts"])
        assert [r["player"] // 11 for r in read["runners"]] == [0, 1]
    if name == "catch":
        assert not reads
    if name == "glance":
        assert [r["cause"] for r in reads[:2]] == ["header", "parry"]
        assert after[0]["player"] == reads[0]["runners"][0]["player"] and after[0]["action"] == "shot"
        assert after[1]["action"] == "parry" and after[2]["action"] == "trap"
        assert after[2]["player"] == reads[1]["runners"][1]["player"]
    if name == "dive":
        winner = next(e for e in data["events"] if e["kind"] == "second_ball" and e["tick"] > hit["tick"])
        assert winner["tick"] > after[1]["tick"]
        assert reads[0]["runners"][1]["player"] == after[1]["player"] == winner["player"]
    report[name] = dict(seed=opts["seed"], start=start, delivery=cross, hit=hit, runs=runs, pursuits=reads)
    print("CROSS OK", name, kind, action, zone or hit["part"], round(hit["ball"][1], 3), "m")
assert report["glance"]["hit"]["heading"]["drive_mps"] < report["duel"]["hit"]["heading"]["drive_mps"]
(OUT / "report.json").write_text(json.dumps(report, indent=2))
print("A56 OK 5 replay excerpts agree with CLI contacts and deliveries")
