"""Record A99 match excerpts and check their actual physical contacts."""
import json
from pathlib import Path
import subprocess

import numpy as np

from accept_a99 import CLI, check_numbers, require
from analyze_realism import overlap, trace_crosses
from football_env import BUILT_IN, TEAM, football_sim

OUT = Path("target/a99")
# Each excerpt runs from kickoff, including all the previous contacts.
CLIPS = {"duel": (24, 44), "catch": (35, 46), "flick": (3, 96), "spill": (53, 54)}


def record(name, path):
    if name == "crowd":
        orders = np.tile(BUILT_IN, (TEAM, 1)).tobytes()
        data = football_sim.record(lambda *_: orders, seconds=4, start="header-4", seed=67,
                                   blue="balanced", red="balanced", cross_style="lofted",
                                   realistic_physics=True)
        path.write_text(data)
    else:
        seed, start = CLIPS[name]
        cmd = CLI + ["--blue", "wide", "--red", "wide", "--seed", str(seed), "--seconds", "135",
                     "--from", str(start), "--length", "8", "--replay", path]
        result = json.loads(subprocess.check_output(cmd))
        require(result == json.loads(path.read_bytes())["outcome"], "CLI/replay mismatch")
    replay = json.loads(path.read_bytes())
    check_numbers(replay)
    require(replay["options"].get("realistic_physics"), "missing realism mode")
    return replay


def check(name, replay):
    data = replay["outcome"]
    stats = data["mechanics"]["full"]
    contacts = data["contacts"]
    heads = [c for c in contacts if c["action"] == "header"]
    gloves = [c for c in contacts if c["part"].endswith("glove")]
    rows = list(trace_crosses(data))
    for hit in heads:
        h = hit["heading"]
        require("transfer" in h and abs(np.linalg.norm(h["normal"]) - 1) < 1e-4,
                f"{name} missing physical contact")
    if name in ("duel", "catch"):
        require(any(r.get("contested") for r in rows), "missing contested service")
        require({c["player"] // TEAM for c in heads} == {0, 1}, "both teams must touch the ball")
        require(stats["challenge_leaps"] > 0, "missing defensive takeoff")
        if name == "catch":
            require(any(c["action"] == "catch" and c["tick"] > heads[-1]["tick"]
                        for c in gloves), "keeper missed the deflection")
    elif name == "flick":
        require(any(c["heading"]["technique"] == "flick" for c in heads), "no flick-on")
    elif name == "spill":
        require(stats.get("keeper_spills") and any(c["action"] == "parry" for c in gloves),
                "missing spill")
    else:
        require(stats.get("keeper_tips") and gloves and heads, "missing crowd tip")
    return dict(headers=len(heads), gloves=len(gloves), crosses=rows, **overlap(replay["frames"]))


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True, parents=True)
    report = {}
    for case in (*CLIPS, "crowd"):
        replay = record(case, OUT / f"{case}.json")
        row = report[case] = check(case, replay)
        print(case, "headers", row["headers"], "gloves", row["gloves"],
              "peak overlap mm", round(row["max_depth_mm"], 2))
    (OUT / "gallery.json").write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
