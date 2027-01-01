"""Make dives for the Unreal client that are back on their feet sooner than the recorded ones.

Reads the recordings in client/unreal/Content/Local/motion.bin, without network access, and writes
bricks.bin next to them, in the format of tools/export_motion.gd: "... (quick)". Between lying and
getting up the model fills 17/30 s. Changes from one stride into another were tried as well and left
out: they fit the feet of the simulator worse than going from stride to stride, see
docs/UE59-移植計畫.md.
"""
import argparse
from pathlib import Path
import struct

import numpy as np

from inbetween import constrain, generate, lengths

LOCAL = Path(__file__).resolve().parents[2] / "client/unreal/Content/Local"
SPAN = 34  # Samples at 60 Hz between the two sides: what the model makes at least.
SIDE = 6  # Samples on either side that it sees.
# Seconds: lying after the landing, and on the way up.
DIVES = {
    "goalkeeper diving save": (1.38, 2.46),
    "goalkeeper diving save (2)": (1.38, 2.55),
}


def read(path):
    data, clips, at = path.read_bytes(), {}, 12
    if data[:8] != b"MOTION01":
        raise ValueError(f"{path} is not a motion library")
    for _ in range(struct.unpack_from("<I", data, 8)[0]):
        size, = struct.unpack_from("<I", data, at)
        name = data[at + 4:at + 4 + size].decode()
        seconds, count, joints = struct.unpack_from("<dII", data, at + 4 + size)
        at += size + 20
        rows = np.frombuffer(data, "<f4", count * (joints + 1) * 3, at).astype(float).reshape(-1, 3)
        at += rows.size * 4
        clips[name] = seconds, rows[:count * joints].reshape(count, joints, 3), rows[count * joints:][:, [0, 2]]
    return clips


def write(path, clips):
    out = bytearray(b"MOTION01" + struct.pack("<I", len(clips)))
    for name, (poses, track) in clips.items():
        text = name.encode()
        out += struct.pack("<I", len(text)) + text
        out += struct.pack("<dII", (len(poses) - 1) / 60, *poses.shape[:2])
        out += poses.astype("<f4").tobytes()
        out += np.column_stack([track[:, 0], 0 * track[:, 0], track[:, 1]]).astype("<f4").tobytes()
    path.write_bytes(out)


def bridge(before, after, moved_before, moved_after):
    """The poses between the last of before and the first of after, which hold SIDE + 1 samples each.

    moved_*: metres per sample on either side.
    """
    u = np.linspace(0, 1, SPAN + 1)
    speed = (1 - u[:, None]) * moved_before + u[:, None] * moved_after
    path = np.vstack([np.zeros(2), np.cumsum((speed[1:] + speed[:-1]) / 2, axis=0)])
    ahead = np.arange(0, SIDE + 1, 2)[:, None] * moved_after + path[-1]
    behind = np.arange(-SIDE, 1, 2)[:, None] * moved_before
    made = generate(np.concatenate([before[::2], after[::2]]), np.concatenate([behind, ahead]))
    from scipy.interpolate import CubicHermiteSpline, CubicSpline

    made = CubicSpline(np.arange(0, SPAN + 1, 2), made)(np.arange(SPAN + 1))
    # Its proportions differ a little. Lead what is off at either end, and how fast, to nothing.
    off = np.stack([before[-1] - made[0], after[0] - made[-1]])
    drift = np.stack([(before[-1] - before[-2]) - (made[1] - made[0]), (after[1] - after[0]) - (made[-1] - made[-2])])
    made += CubicHermiteSpline([0, SPAN], off, drift)(np.arange(SPAN + 1))
    share = (u * u * (3 - 2 * u))[:, None]
    size = (1 - share) * lengths(before[-1:]) + share * lengths(after[:1])
    made = constrain(made, size)
    return made[1:-1], path


def check(name, poses, first, last):
    """No joint may move further in one sample than the recordings around it do, or under the grass."""
    steps = np.linalg.norm(np.diff(poses, axis=0), axis=-1).max(axis=1)
    inside = steps[first - 1:last + 1].max()
    bends = np.linalg.norm(np.diff(poses, 2, axis=0), axis=-1).max(axis=1)
    bend = bends[first - 2:last + 1].max()
    print(f"{name}: at most {inside * 100:.1f} cm a sample, change {bend * 100:.1f} cm, "
          f"recorded {np.r_[steps[:first - 1], steps[last + 1:]].max() * 100:.1f} and "
          f"{np.r_[bends[:first - 2], bends[last + 1:]].max() * 100:.1f}")
    if not np.isfinite(poses).all() or inside > 0.25 or bend > 0.10 or poses[first:last + 1, :, 1].min() < -0.02:
        raise ValueError(f"{name} exceeds the limits")


def dive(clips, name, down, up):
    seconds, poses, track = clips[name]
    rate = (len(poses) - 1) / seconds
    i, j = round(down * rate), round(up * rate)
    before, after = poses[i - SIDE:i + 1], poses[j:j + SIDE + 1]
    between, path = bridge(before, after, (track[i] - track[i - SIDE]) / SIDE, (track[j + SIDE] - track[j]) / SIDE)
    made = np.concatenate([poses[:i + 1], between, poses[j:]])
    way = np.concatenate([track[:i + 1], track[i] + path[1:-1], track[j:] - track[j] + track[i] + path[-1]])
    return made, way, i


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source", type=Path, default=LOCAL / "motion.bin")
    parser.add_argument("--output", type=Path, default=LOCAL / "bricks.bin")
    args = parser.parse_args()
    if args.output.resolve() == args.source.resolve():
        parser.error("keep the recordings")
    clips, out = read(args.source), {}
    for name, (down, up) in DIVES.items():
        poses, track, i = dive(clips, name, down, up)
        out[f"{name} (quick)"] = poses, track
        check(f"{name} (quick)", poses, i + 1, i + SPAN - 1)
    write(args.output, out)
    print(f"{len(out)} dives in {args.output}")


if __name__ == "__main__":
    main()
