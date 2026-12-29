"""End-to-end checks of the contact model with unchanged match and live inputs."""
import json
import math
from pathlib import Path
import subprocess

from accept_a99 import check_numbers, validate
from accept_a107 import CLI, check
from check_live_duels import analyze, play

OUT = Path("target/a123")


def fixture(seed, seconds, *opts):
    result = subprocess.check_output([
        CLI, "--contact-physics", "--match", "11", "--seconds", str(seconds),
        "--blue", "wide", "--red", "wide", "--seed", str(seed), *opts,
    ], timeout=60)
    out = json.loads(result)
    check_numbers(out)
    validate(out, seconds)
    return out


def chest():
    out = fixture(20, 60, "--cross-style", "half")
    hit = next(c for c in out["contacts"] if c["action"] == "chest")
    foot = next(c for c in out["contacts"] if c["tick"] > hit["tick"])
    receive = next(e for e in out["events"] if e["tick"] >= hit["tick"] and e["kind"] == "receive")
    check(hit["part"] == "chest" and math.hypot(*hit["after"]) < math.hypot(*hit["before"]),
          "no cushioning")
    check(foot["player"] == receive["player"] == hit["player"], "different player")
    check(foot["part"].endswith("boot") and hit["tick"] < foot["tick"] <= receive["tick"],
          "chest assigned possession before the boot reached the ball")
    return [hit["tick"], foot["tick"], receive["tick"]]


def punch():
    out = fixture(3, 45)
    hit = next(c for c in out["contacts"] if c["action"] == "punch")
    check(hit["ball"][1] >= 1.45 and hit["part"].endswith("glove"), "no high glove contact")
    check(out["mechanics"]["full"]["aerial_punches"] > 0, "unrecorded punch")
    rows = [r for r in out["pursuits"] if r["tick"] - r["reaction_ticks"] == hit["tick"]]
    check(len(rows) == 2 and rows[0]["tick"] < rows[1]["tick"], "both teams dispatched together")
    check([sum(x is not None for x in r["runners"]) for r in rows] == [1, 2],
          "lost runner on delayed reaction")
    check(all(r["cause"] == "punch" for r in rows), "stale reaction")
    return dict(glove=hit, pursuits=rows)


def duel(jump):
    game, cross, start = play(OUT / f"duel-{jump}.json", jump, contact=True, power=.82)
    check(game["options"]["contact_physics"], "wrong replay mode")
    row = analyze(game, cross, start, jump)
    out = game["outcome"]
    deliveries = out["open_crosses"]
    check(math.dist(row["launch"], deliveries[0]["velocity"]) < 1e-4,
          "predicted instead of released velocity")
    check(math.hypot(*deliveries[0]["spin"]) <= 95.001, "spin out of bounds")
    row["landings"] = out["mechanics"]["active"].get("impact_landings", 0)
    check(row["landings"] > 0, "no post-collision support")
    hit = next(c for c in out["contacts"] if c["action"] == "header")
    neck = hit["heading"]["neck"]
    check(0 < neck["joint_share"] < 1 and neck["recoil_ns"] > 0, "invalid recoil")
    check(math.dist(neck["rate_before"], neck["rate_after"]) > .01, "inactive neck")
    row["neck"] = neck
    return row


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    rows = [duel(i) for i in (37, 39)]
    a, b = rows
    check(a["launch"] == b["launch"] and a["cross_tick"] == b["cross_tick"], "different crosses")
    delta = math.dist(a["rebound"], b["rebound"])
    check(delta > .1, "jump ignored")
    data = dict(duels=rows, rebound_delta_mps=delta, chest_ticks=chest(), punch=punch())
    (OUT / "contact.json").write_text(json.dumps(data, allow_nan=False, indent=2) + "\n")
    print("A123 contacts OK", round(delta, 3), "m/s rebound delta, chest ticks", data["chest_ticks"],
          "glove reaction ticks", [r["reaction_ticks"] for r in data["punch"]["pursuits"]])


if __name__ == "__main__":
    main()
