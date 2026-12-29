"""Measure one or more POSE1 tracks against the same 30 Hz match replay.

    python3 tools/measure_gait.py target/match.json before.pose after.pose

Only the recorded gait layer is measured, before Godot's event clips and IK.
Exclude keepers, frames tied to physics, and samples spanning a restart.
"""
import argparse
import filecmp
import json
from pathlib import Path
import struct

import numpy as np

HZ = 30
RESTARTS = {
    "kickoff", "halftime", "goal_kick", "corner", "throw", "penalty", "offside",
    "free_kick", "throw_in", "indirect", "drop", "drill", "solo",
}


def replay(path):
    with path.open("rb") as stream:
        data = json.load(stream)
    frames = data["frames"]
    team = data["pitch"]["n"]
    if team < 2 or len(frames) < 3 or any(len(f["players"]) != team * 2 for f in frames):
        raise ValueError("expected a match replay with two teams and at least three frames")
    root = np.array([[p["points"][2] for p in f["players"]] for f in frames], float)
    root[..., 1] = 0
    face = np.array([[p["face"] for p in f["players"]] for f in frames], float)
    if not np.isfinite(root).all() or not np.isfinite(face).all():
        raise ValueError("invalid replay positions")
    cuts = np.zeros(len(frames), bool)
    for event in data["outcome"]["events"]:
        kind, tick = event["kind"], event["tick"]
        at = (tick + 3) // 4
        if kind in RESTARTS and 0 <= at < len(frames):
            cuts[at] = True
            if kind in ("drill", "solo") and tick % 4 == 0 and at + 1 < len(frames):
                if (np.linalg.norm(root[at + 1] - root[at], axis=-1) > 2).any():
                    cuts[at + 1] = True
    return root, face, cuts


def poses(path, match, root, face):
    # POSE1 has the replay byte count but no digest. Check the source file too
    # when comparing tracks generated next to separate copies of the match.
    source = path.with_suffix("")
    if path.suffix == ".pose" and source.suffix == ".json" and source.exists():
        if not filecmp.cmp(source, match, shallow=False):
            raise ValueError(f"{path}: adjacent replay differs from {match}")
    raw = path.read_bytes()
    if len(raw) < 24 or raw[:8] != b"POSE1\0\0\0":
        raise ValueError(f"{path}: invalid POSE1 header")
    players, frames, size, names = struct.unpack_from("<4I", raw, 8)
    offset = 24 + names
    if ((frames, players) != root.shape[:2] or size != match.stat().st_size
            or len(raw) != offset + frames * players * 59 * 2):
        raise ValueError(f"{path}: dimensions or byte counts do not match {match}")
    rows = np.frombuffer(raw, "<i2", offset=offset).reshape(frames, players, 59)
    if (rows[..., -2:] < 0).any() or (rows[..., -2:] > 1000).any():
        raise ValueError(f"{path}: invalid physics weights")
    free = (rows[..., -2:] == 0).all(axis=-1)
    free[:, ::players // 2] = False
    # Face is the forward axis, UP cross face the lateral axis.
    local = rows[..., :57].reshape(frames, players, 19, 3) * 1e-4
    world = local.copy()
    x, z = face[..., None, 0], face[..., None, 2]
    world[..., 0] = local[..., 0] * z + local[..., 2] * x
    world[..., 2] = local[..., 2] * z - local[..., 0] * x
    return world + root[..., None, :], free


def unit(vector):
    lengths = np.linalg.norm(vector, axis=-1, keepdims=True)
    if (lengths < 1e-8).any():
        raise ValueError("invalid boot orientation")
    return vector / lengths


def measure(joints, free, root, face, cuts):
    ankle = joints[:, :, [13, 17]]
    forward = unit(joints[:, :, [14, 18]] - ankle)
    right = unit(np.cross([0, 1, 0], forward))
    boot = ankle + forward * 0.11 + np.cross(forward, right) * 0.015
    down = boot[..., 1] < 0.095
    slide = np.linalg.norm(np.diff(boot, axis=0)[..., [0, 2]], axis=-1) * HZ
    speed = np.linalg.norm(np.diff(root, axis=0), axis=-1) * HZ
    yaw = np.arccos(np.clip((face[1:] * face[:-1]).sum(-1), -1, 1)) * HZ
    free[cuts] = False
    pairs = free[1:] & free[:-1]
    if not pairs.any():
        raise ValueError("no consecutive outfield frames under motion matching")
    accelerations = [
        np.linalg.norm(np.diff(limb, n=2, axis=0), axis=-1) * HZ**2
        for limb in (joints[:, :, [7, 10]], ankle)
    ]
    print("group     pairs   plants   slide(m/s)   air(%)   wrist_p99   ankle_p99 (m/s²)")
    for label, condition in (("all", True), ("turn", yaw > 1.5), ("sprint", speed > 5.5)):
        pair = pairs & condition
        triple = pair[1:] & free[:-2]
        plants = down[1:] & down[:-1] & pair[..., None]
        drift = f"{slide[plants].mean():.4f}" if plants.any() else "-"
        air = f"{100 * (~down[1:][pair].any(-1)).mean():.2f}" if pair.any() else "-"
        acc = [f"{np.percentile(a[triple], 99):.1f}" if triple.any() else "-" for a in accelerations]
        print(f"{label:7} {pair.sum():7} {plants.sum():8} {drift:>12} {air:>8} {acc[0]:>11} {acc[1]:>11}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("match", type=Path)
    parser.add_argument("tracks", type=Path, nargs="*", help="default: MATCH.pose")
    args = parser.parse_args()
    try:
        root, face, cuts = replay(args.match)
        for track in args.tracks or [Path(str(args.match) + ".pose")]:
            joints, free = poses(track, args.match, root, face)
            print(track)
            measure(joints, free, root, face, cuts)
    except (OSError, KeyError, TypeError, ValueError, IndexError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
