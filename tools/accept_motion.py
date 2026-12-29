"""Every clip of the animation pack has to appear in real matches.

Plays a fixed set of five-minute matches, opens each replay in the headless
viewer, and compares the clips it used with the contents of the pack. With a
gait library (make gait) every replay is checked again on recorded running.
"""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
GAIT = ROOT / "target/gait.bin"
STYLES = ("counter", "press", "balanced", "wide")
# Replay the A48 physics for these historical seeds, including rare overhead kicks.
# New live-match contacts and skeletons are covered in accept-a52 and accept-a36.
SEEDS = (4, 9, 16, 17, 29, 53, 78)
# Short open-play excerpts cover a standing header and three keeper clips.
EXCERPTS = ((63, 14), (37, 44), (120, 133))
# Seed, first second, number of walks and event: a red card, substitutes, one who has
# to wait, and an injury. The scenes last two minutes of a full match.
SCENES = ((6, 2780, 1, "red"), (3, 3250, 8, "sub"), (16, 3215, 7, "slow_exit"), (2, 1475, 1, "injury"))


def play(case):
    if isinstance(case, tuple):
        seed, start = case
        blue = red = "wide"
        window = ["--from", str(start), "--length", "16"]
    else:
        seed = case
        blue, red = STYLES[seed % 4], STYLES[seed // 4 % 4]
        window = []
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as folder:
        path = Path(folder) / "match.json"
        subprocess.run([ROOT / "target/release/football-cli", "--match", "11", "--legacy-physics", "--seconds", "300",
                        "--blue", blue, "--red", red, "--seed", str(seed), "--replay", path, *window],
                       stdout=subprocess.DEVNULL, check=True)
        env = dict(os.environ, XDG_DATA_HOME=str(ROOT / "target/godot-data"))
        for var in ("DISPLAY", "WAYLAND_DISPLAY"):
            env.pop(var, None)
        views = [["--no-poses"]]
        if GAIT.exists():
            subprocess.run([ROOT / "target/release/football-motion", GAIT, path], stdout=subprocess.DEVNULL, check=True)
            views.append([])
        jobs = [subprocess.Popen(["godot", "--headless", "--disable-render-loop", "--path", ROOT / "client/godot",
                                  "res://match_pitch.tscn", "--", path, "--check", *view], env=env, text=True,
                                 stdout=subprocess.PIPE, stderr=subprocess.STDOUT) for view in views]
        clips = []
        try:
            for view, job in zip(views, jobs):
                out = job.communicate(timeout=120)[0]
                assert "MATCH OK" in out and "ERROR" not in out, (seed, view, out[:800])
                assert view or "RECORDED" in out, (seed, "the poses were not used", out[:800])
                line, = (line[6:] for line in out.splitlines() if line.startswith("CLIPS "))
                clips.append(json.loads(line))
        finally:
            for job in jobs:
                job.kill()
    return seed, clips


def scene(job):
    """Part of a long match in which players leave, come on or come back."""
    seed, start, walks, event = job
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as folder:
        path = Path(folder) / "scene.json"
        subprocess.run([ROOT / "target/release/football-cli", "--match", "11", "--legacy-physics", "--seconds", "5400",
                        "--blue", STYLES[seed % 4], "--red", STYLES[seed // 4 % 4], "--seed", str(seed),
                        "--from", str(start), "--replay", path], stdout=subprocess.DEVNULL, check=True)
        env = dict(os.environ, XDG_DATA_HOME=str(ROOT / "target/godot-data"))
        for var in ("DISPLAY", "WAYLAND_DISPLAY"):
            env.pop(var, None)
        events = json.loads(path.read_bytes())["outcome"]["events"]
        assert any(e["kind"] == event for e in events), (job, "missing event", event)
        out = subprocess.run(["godot", "--headless", "--disable-render-loop", "--path", ROOT / "client/godot",
                              "res://match_pitch.tscn", "--", path, "--check", "--no-poses"], env=env, text=True,
                             stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120).stdout
    assert "MATCH OK" in out and "ERROR" not in out, (job, out[:800])
    assert f"WALKS {walks}\n" in out, (job, out[:800])


with zipfile.ZipFile(ROOT / "Soccer Game Pack.zip") as pack:
    wanted = {Path(name).stem for name in pack.namelist() if name.endswith(".fbx")}
with ThreadPoolExecutor(4) as pool:
    results = list(pool.map(play, SEEDS + EXCERPTS))
    list(pool.map(scene, SCENES))
for k in range(len(results[0][1])):
    seen = set().union(*(clips[k] for _, clips in results))
    missing = sorted(wanted - seen)
    assert not missing, f"never used: {missing}"
    print(f"MOTION OK: {len(wanted)} clips in {len(SEEDS)} matches + {len(EXCERPTS)} excerpts,", ("older gait", "recorded running")[k])
if len(results[0][1]) == 1:
    print("no target/gait.bin: recorded running not checked (make gait)")
