"""A76–91. Check live match events, segment constraints and training parity."""
import argparse
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

import numpy as np
from football_env import BUILT_IN, FootballEnv, TEAM, football_sim

OUT = Path("target/a91")
CLI = ["target/release/football-cli", "--match", "11", "--full-physics"]
# Seed, start, duration, observed delivery, first play after the service.
PLAYS = {
    "goal":  (152, 33, 7, "inswing", "header"),
    "wide":  (15, 45, 7, "outswing", "header"),
    "save":  (24, 35, 8, "inswing", "header"),
    "catch": (137, 92, 7, "inswing", "header"),
    "punch": (562, 44, 7, "lofted", "punch"),
    "low":   (89, 27, 7, "driven", "header"),
    "half":  (104, 15, 7, "half", "chest"),
}
ORDERS = np.tile(BUILT_IN, (TEAM, 1))
PARENT = [0, 1, 2, 1, 4, 5, 1, 7, 8, 0, 10, 11, 0, 13, 14]
LENGTH = [.40, .10, .18] + [.19, .29, .29] * 2 + [.095, .47, .47] * 2


def wide(seed):
    return CLI + ["--seconds", "135", "--blue", "wide", "--red", "wide", "--seed", str(seed)]


def excerpt(name, cmd, start, duration):
    path = OUT / f"{name}.json"
    result = subprocess.check_output(cmd + ["--from", str(start), "--length", str(duration),
                                            "--replay", path])
    assert json.loads(result) == json.loads(path.read_bytes())["outcome"]


def generate():
    OUT.mkdir(parents=True, exist_ok=True)
    for name, (seed, start, duration, _, _) in PLAYS.items():
        excerpt(name, wide(seed), start, duration)
    excerpt("fall", CLI + ["--seconds", "24", "--seed", "15"], 13, 8)
    drill = football_sim.record(lambda *_: ORDERS.tobytes(), seconds=8, start="header-4",
                                seed=15, blue="balanced", red="balanced", full_physics=True)
    (OUT / "crowd.json").write_text(drill)


def load(name):
    data = json.loads((OUT / f"{name}.json").read_bytes())
    assert data["options"]["full_physics"] and data["options"]["active_body"]
    frames = data["frames"]
    assert len(frames) == 30 * data["options"]["seconds"] + 1
    joints = []
    for index, frame in enumerate(frames):
        assert frame["tick"] == 4 * index
        packets = frame.get("skeletons", [])
        ids = {s["player"] for s in packets}
        assert len(ids) == len(packets) and not ids.intersection({0, TEAM})
        joints.extend(s["points"] for s in packets)
    p = np.asarray(joints)
    assert p.shape[1:] == (16, 3) and np.isfinite(p).all() and p[:, :, 1].min() >= 0
    delta = abs(np.linalg.norm(p[:, 1:] - p[:, PARENT], axis=-1) - LENGTH)
    assert delta.max() < 0.0001, (name, delta.max())
    print(f"{name:6} {len(joints):5} skeletons, peak length error {delta.max()*1000:.4f} mm")
    return data


def check_play(name, game):
    _, _, _, style, action = PLAYS[name]
    result = game["outcome"]
    cross, = result["open_crosses"]
    assert cross["kind"] == style
    hits = [c for c in result["contacts"] if c["tick"] > cross["tick"]]
    first = hits[0]
    assert first["action"] == action and first["tick"] - cross["tick"] < 300
    if action != "header":
        return
    h = first["heading"]
    assert first["player"] == cross["receiver"] and h["patch"]
    assert abs(np.linalg.norm(h["normal"]) - 1) < 1e-4 and 0 < h["effective_mass_kg"] <= 6
    assert h["technique"] == {"save": "dive", "low": "dive", "wide": "glance",
                              "catch": "glance", "goal": "drive"}[name]
    assert result["mechanics"]["full"]["header_reads"] > 0
    if name in ("save", "catch"):
        assert hits[1]["action"] == ("parry" if name == "save" else "catch")
        assert hits[1]["part"].endswith("glove") and hits[1]["tick"] > first["tick"]
    else:
        assert any(e["kind"] == "goal" and e["tick"] > first["tick"] for e in result["events"])
    if name == "goal":
        checks = [s for s in result["box_runs"][0]["checks"] if s]
        assert len({s["player"] for s in checks}) == 2
        assert all(0 < c["release_ticks"] < first["tick"] - cross["tick"] for c in checks)


def compare_match(clip):
    seed, start, *_ = PLAYS["goal"]
    cmd = wide(seed)
    with TemporaryDirectory() as folder:
        path = Path(folder) / "full.json"
        assert subprocess.check_output(cmd) == subprocess.check_output(cmd + ["--replay", path])
        frames = json.loads(path.read_bytes())["frames"]
        for i, frame in enumerate(clip["frames"]):
            assert frames[start*30 + i] == dict(frame, tick=start*120 + i*4)
    print("MATCH OK 135 s with/without recording and frame-exact excerpt")


def trace(threads, full):
    env = FootballEnv(3, start="header-4", seconds=6, seed=15, threads=threads,
                      full_physics=full, active_body=True)
    orders = np.tile(ORDERS, (3, 1, 1, 1))
    env.reset()
    for _ in range(80):
        obs, mask, reward, done, info = env.step(orders)
        for x in (obs, mask, reward, done, info["signals"], info["score"]):
            assert np.isfinite(x).all()
            yield x.tobytes()


def check():
    for name in PLAYS:
        game = load(name)
        check_play(name, game)
        if name == "goal":
            compare_match(game)
    falls = load("fall")
    states = {s["state"] for f in falls["frames"] for s in f.get("drives", [])}
    assert {"fall", "brace", "rise"} <= states
    assert falls["outcome"]["mechanics"]["active"]["stood_up"] >= 2
    crowd = load("crowd")["outcome"]
    stats = crowd["mechanics"]["full"]
    assert all(stats[k] > 0 for k in ("limb_contacts", "self_contacts", "aerial_contacts",
                                      "plants", "saves_by_step", "contested_jumps", "rolls"))
    assert any(c.get("heading", {}).get("technique") == "flick" for c in crowd["contacts"])
    for style in sorted({p[3] for p in PLAYS.values()}):
        # The same open-play opportunity must honour each CLI override.
        match = json.loads(subprocess.check_output(wide(152) + ["--cross-style", style]))
        services = match["open_crosses"]
        assert services and all(c["kind"] == style for c in services)
        text = football_sim.record(lambda *_: ORDERS.tobytes(), seconds=4, start="header-2",
                                   seed=5, blue="balanced", red="balanced",
                                   full_physics=True, cross_style=style)
        crosses = json.loads(text)["outcome"]["open_crosses"]
        assert crosses and all(c["kind"] == style for c in crosses)
    a = list(trace(1, True))
    assert a == list(trace(3, True)) and a != list(trace(1, False))
    print("TRAINING OK all five profiles, 3 environments x 80 steps on 1 vs 3 threads")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generate", action="store_true")
    if parser.parse_args().generate:
        generate()
    else:
        check()
