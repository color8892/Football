"""Generate the three live body replays and check the native and Python paths."""
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

import numpy as np
from football_env import BUILT_IN, FootballEnv, TEAM, football_sim

OUT = Path("target/a75")
CLI = ["target/release/football-cli", "--match", "11", "--seconds", "180",
       "--blue", "wide", "--red", "wide", "--seed", "324", "--active-body"]
WINDOWS = {"cross": (119, 8), "fall": (161, 9)}
ORDERS = np.tile(BUILT_IN, (TEAM, 1))


def generate():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, (start, length) in WINDOWS.items():
        path = OUT / f"{name}.json"
        args = CLI + ["--from", str(start), "--length", str(length), "--replay", path]
        result = json.loads(subprocess.check_output(args))
        assert result == json.loads(path.read_bytes())["outcome"]
    raw = football_sim.record(lambda *_: ORDERS.tobytes(), seconds=12, start="header-4",
                              seed=15, blue="balanced", red="balanced", active_body=True)
    (OUT / "h15.json").write_text(raw)


def check_frames(game):
    assert game["options"]["active_body"]
    down = {"fall", "brace", "rise"}
    states = set()
    for f in game["frames"]:
        assert "reactions" not in f
        for s in f.get("drives", []):
            i = s["player"]
            states.add(s["state"])
            assert 0 <= s["weight"] <= 1 and 0 <= s["compression_m"] <= 0.661
            assert np.linalg.norm(s["neck"]) <= 0.321
            assert np.linalg.norm(s["tilt"]) <= 1.521
            if s["state"] == "air":
                assert s["support"] == 0
            if s["state"] in down:
                assert f["owner"] != i
                assert f["players"][i]["phase"] in ("body_fall", "body_rise")
                assert min(p[1] for p in f["players"][i]["points"]) >= 0
    return states


def training(threads, active=True):
    env = FootballEnv(3, start="header-4", seconds=6, seed=15, active_body=active,
                      threads=threads)
    env.reset()
    orders = np.tile(ORDERS, (3, 1, 1, 1))
    trace = []
    for _ in range(80):
        obs, mask, reward, done, info = env.step(orders)
        for a in (obs, mask, reward, done, info["signals"], info["score"]):
            assert np.isfinite(a).all()
            trace.append(a.tobytes())
    return trace


def check():
    games = {n: json.loads((OUT / f"{n}.json").read_bytes()) for n in (*WINDOWS, "h15")}
    with TemporaryDirectory() as folder:
        path = Path(folder) / "full.json"
        bare = subprocess.check_output(CLI)
        assert bare == subprocess.check_output(CLI + ["--replay", path])
        full = json.loads(path.read_bytes())
        assert full["outcome"] == json.loads(bare)
        for name, (start, length) in WINDOWS.items():
            frames = games[name]["frames"]
            assert len(frames) == length * 30 + 1
            for i, frame in enumerate(frames):
                assert dict(frame, tick=i * 4 + start * 120) == full["frames"][start * 30 + i]
    states = {k: check_frames(g) for k, g in games.items()}
    assert {"fall", "brace", "rise"} <= states["fall"]
    assert {"air", "fall", "brace", "rise", "step"} <= states["h15"]
    stats = games["h15"]["outcome"]["mechanics"]["active"]
    assert stats["falls"] == stats["stood_up"] > 0
    assert stats["airborne_impacts"] and stats["landings"] and stats["recoils"]
    hits = games["cross"]["outcome"]["contacts"]
    cross = next(c for c in hits if c["action"] == "cross")
    head = next(c for c in hits if c["action"] == "header")
    assert 0 < head["tick"] - cross["tick"] < 300
    assert head["player"] != cross["player"] and head["player"] // TEAM == cross["player"] // TEAM
    assert head["heading"]["zone"] == "forehead" and head["heading"]["drive_mps"] > 0.5
    print("ACTIVE OK 11v11, 180s with/without recording, both excerpts identical")
    print("HEADER", head["heading"], "speed m/s", np.linalg.norm(head["after"]))
    print("DRILL", stats)
    one = training(1)
    assert one == training(3) and one != training(1, False)
    print("TRAINING OK 3 matches x 80 steps, 1 vs 3 threads")


if __name__ == "__main__":
    if sys.argv[1:] == ["--generate"]:
        generate()
    else:
        check()
