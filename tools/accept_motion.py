"""Every clip of the animation pack has to appear in real matches.

Plays a fixed set of five-minute matches, opens each replay in the headless
viewer, and compares the clips it used with the contents of the pack.
"""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
STYLES = ("counter", "press", "balanced", "wide")
# Rare scenes such as an overhead kick need particular matches.
SEEDS = (1, 4, 18, 21, 24, 33, 51, 57, 86)


def play(seed):
    blue, red = STYLES[seed % 4], STYLES[seed // 4 % 4]
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as folder:
        path = Path(folder) / "match.json"
        subprocess.run([ROOT / "target/release/football-cli", "--match", "11", "--seconds", "300",
                        "--blue", blue, "--red", red, "--seed", str(seed), "--replay", path],
                       stdout=subprocess.DEVNULL, check=True)
        env = dict(os.environ, XDG_DATA_HOME=str(ROOT / "target/godot-data"))
        for var in ("DISPLAY", "WAYLAND_DISPLAY"):
            env.pop(var, None)
        out = subprocess.run(["godot", "--headless", "--disable-render-loop", "--path", ROOT / "client/godot",
                              "res://match_pitch.tscn", "--", path, "--check"], env=env, text=True,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120).stdout
    assert "MATCH OK" in out and "ERROR" not in out, (seed, out[:800])
    clips, = (line[6:] for line in out.splitlines() if line.startswith("CLIPS "))
    return seed, json.loads(clips)


with zipfile.ZipFile(ROOT / "Soccer Game Pack.zip") as pack:
    wanted = {Path(name).stem for name in pack.namelist() if name.endswith(".fbx")}
with ThreadPoolExecutor(4) as pool:
    results = list(pool.map(play, SEEDS))
seen = {clip: [seed for seed, clips in results if clip in clips] for clip in wanted}
missing = sorted(clip for clip, seeds in seen.items() if not seeds)
assert not missing, f"never used: {missing}"
print(f"MOTION OK: {len(wanted)} clips in {len(SEEDS)} matches; most at once",
      max(len(wanted & set(clips)) for _, clips in results))
