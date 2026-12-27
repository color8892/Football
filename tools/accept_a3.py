"""Replay real Rust snapshots on Godot skeletons without a window or renderer."""
import csv
import json
import math
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
CLIENT = ROOT / "client/godot"
EXTRA = {
    "right": "--duel shield --right --preset inswing --yaw 15 --press 20",
    "tall": "--duel race --attacker-height 2.1 --defender-height 1.55",
    "weak": "--duel shield --attacker-brace 0 --attacker-mass 60",
    "early_jump": "--duel aerial --jump-ms 510 --defender-jump-ms 830",
    "fast": "--run 5 --offset 1.7 --press 18 --yaw -25",
    "block": "--duel shield --lift 6.4",
    "free": "--no-header",
}
BASE = "early demo late low driven lofted inswing outswing shield intercept race aerial deflection"


def main():
    paths = [CLIENT / (key + ".json") for key in BASE.split()]
    for key, options in EXTRA.items():
        path = TARGET / ("a3-" + key + ".json")
        subprocess.run([TARGET / "release/football-cli", *options.split(), "--replay", path],
                       stdout=subprocess.DEVNULL, check=True)
        paths.append(path)
    env = dict(os.environ, XDG_DATA_HOME=str(TARGET / "godot-data"))
    for key in ("DISPLAY", "WAYLAND_DISPLAY"):
        env.pop(key, None)
    cmd = ["godot", "--headless", "--disable-render-loop", "--path", CLIENT,
           "--", "--check", *paths]
    proc = subprocess.run(cmd, env=env, stderr=subprocess.STDOUT, stdout=subprocess.PIPE,
                          text=True, timeout=40)
    (TARGET / "a3-godot.log").write_text(proc.stdout)
    if proc.returncode or "ERROR" in proc.stdout:
        raise RuntimeError(proc.stdout[-2000:])
    rigs = []
    pending = []
    files = iter(paths)
    for line in proc.stdout.splitlines():
        if line.startswith("RIG "):
            pending.append(json.loads(line[4:]))
        if " frames=361 " not in line:
            continue
        path = next(files)
        assert line.startswith(str(path)), line
        data = json.loads(path.read_bytes())
        count = 0 if data["cross"]["no_header"] else 2 if "duel" in data["outcome"] else 1
        assert len(pending) == count
        for idx, row in enumerate(pending):
            assert all(math.isfinite(v) for v in row.values())
            assert row["head_error"] < 1e-5 and row["ground_error"] < 1e-5
            assert row["min_sole"] > -1e-5 and row["max_leg"] < 0.4521
            assert row["flight"] > 25 and row["tuck"] > 0.1
            assert row["head_swing"] > 0.20 and row["landing"] >= 24
            assert row["knee_bend"] > 0.08 and row["max_step"] < 0.22, (path, row)
            if path.stem == "race":
                assert row["run"] > 25 and row["run_stride"] > 0.4
            if path.stem == "shield":
                assert row["brace"] > 15 and row["stance"] > 0.40
            rigs.append(dict(clip=path.stem, player=idx, **row))
        pending.clear()
    assert next(files, None) is None and not pending
    with (TARGET / "a3-rigs.csv").open("w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=rigs[0].keys())
        writer.writeheader()
        writer.writerows(rigs)
    print(f"A3: {len(paths)} clips, {len(rigs)} player tracks, {361*len(rigs)} skeleton frames")
    for key in ("head_error", "ground_error", "max_leg", "max_step"):
        print(f"Maximum {key}: {max(r[key] for r in rigs):.8f}")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Requires Python assertions")
    main()
