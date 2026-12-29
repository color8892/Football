"""Builds the running library for motion matching.

Walking, stopping and turning come from the "Neutral" style of the 100STYLE
dataset (Ian Mason, CC BY 4.0, https://zenodo.org/records/8127870). It was
recorded in a small room and never exceeds about 2 m/s, so the faster gaits are
the looped clips of the local animation pack.

    python3 tools/bake_gait.py loops.json out.bin

Only the needed files are read out of the remote 1.5 GB archive (about 14 MB),
and kept in target/mocap/100style.
"""
import io
import json
from pathlib import Path
import struct
import sys
import urllib.request
import zipfile

import numpy as np

URL = "https://zenodo.org/api/records/8127870/files/100STYLE.zip/content"
SIZE = 1468515354
STORE = Path(__file__).resolve().parents[1] / "target/mocap/100style/neutral"
# Usable frames at 60 Hz, from Frame_Cuts.csv: without the T-pose at both ends.
CUTS = {"BR": (338, 5481), "BW": (380, 8235), "FR": (357, 4227), "FW": (327, 7445),
        "ID": (655, 1555), "SR": (340, 3066), "SW": (354, 5730), "TR1": (304, 6775)}
# Joints of the animation pack, in the order of tools/bake_motion.gd.
BVH = ["Hips", "Chest4", "Neck", "Head", "Head_End",
       "LeftShoulder", "LeftElbow", "LeftWrist", "RightShoulder", "RightElbow", "RightWrist",
       "LeftHip", "LeftKnee", "LeftAnkle", "LeftToe", "RightHip", "RightKnee", "RightAnkle", "RightToe"]
PARENT = [-1, 0, 1, 2, 3, 1, 5, 6, 1, 8, 9, 0, 11, 12, 13, 0, 15, 16, 17]
HZ = 30
CYCLES = 8


class Remote(io.RawIOBase):
    """Random access to the archive, so that only the wanted files are loaded."""
    at = 0

    def seekable(self):
        return True

    def readable(self):
        return True

    def tell(self):
        return self.at

    def seek(self, offset, whence=0):
        self.at = offset + (0, self.at, SIZE)[whence]
        return self.at

    def readinto(self, buffer):
        count = min(len(buffer), SIZE - self.at)
        if count <= 0:
            return 0
        request = urllib.request.Request(URL, headers={"Range": f"bytes={self.at}-{self.at + count - 1}"})
        for attempt in range(4):
            try:
                with urllib.request.urlopen(request, timeout=60) as answer:
                    assert answer.status == 206, answer.status
                    data = answer.read()
                break
            except OSError:
                if attempt == 3:
                    raise
            except Exception as error:  # http.client.IncompleteRead
                if attempt == 3:
                    raise OSError(error) from error
        buffer[:len(data)] = data
        self.at += len(data)
        return len(data)


def fetch():
    missing = [k for k in CUTS if not (STORE / f"Neutral_{k}.bvh").exists()]
    if not missing:
        return
    STORE.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(io.BufferedReader(Remote(), 1 << 20)) as archive:
        for k in missing:
            # `read` checks the CRC stored in the archive.
            data = archive.read(f"100STYLE/Neutral/Neutral_{k}.bvh")
            (STORE / f"Neutral_{k}.bvh").write_bytes(data)


def read_bvh(path):
    """Joint names and their world positions in metres, frames x joints x 3."""
    lines = path.read_text().split("\n")
    names, parents, offsets, channels, stack = [], [], [], [], []
    row = 0
    while not lines[row].startswith("MOTION"):
        word = lines[row].split()
        if word and word[0] in ("ROOT", "JOINT", "End"):
            names.append(word[1] if word[0] != "End" else names[stack[-1]] + "_End")
            parents.append(stack[-1] if stack else -1)
            offsets.append(None)
            channels.append([])
            stack.append(len(names) - 1)
        elif word and word[0] == "OFFSET":
            offsets[stack[-1]] = [float(v) for v in word[1:4]]
        elif word and word[0] == "CHANNELS":
            channels[stack[-1]] = word[2:]
        elif word and word[0] == "}":
            stack.pop()
        row += 1
    count = int(lines[row + 1].split()[1])
    assert abs(float(lines[row + 2].split()[2]) * 60 - 1) < 0.01
    values = np.array(" ".join(lines[row + 3:row + 3 + count]).split(), float).reshape(count, -1)
    at = np.zeros((count, len(names), 3))
    turn = np.zeros((count, len(names), 3, 3))
    column = 0
    for j, parent in enumerate(parents):
        local = np.tile(np.eye(3), (count, 1, 1))
        offset = np.tile(offsets[j], (count, 1)).astype(float)
        for channel in channels[j]:
            value = values[:, column]
            column += 1
            x = "XYZ".index(channel[0])
            if channel.endswith("position"):
                offset[:, x] = value
                continue
            y, z = (x + 1) % 3, (x + 2) % 3
            step = np.zeros((count, 3, 3))
            step[:, x, x] = 1
            step[:, y, y] = step[:, z, z] = np.cos(np.radians(value))
            step[:, z, y] = np.sin(np.radians(value))
            step[:, y, z] = -step[:, z, y]
            local = local @ step
        if parent < 0:
            at[:, j], turn[:, j] = offset, local
        else:
            at[:, j] = at[:, parent] + np.einsum("nij,nj->ni", turn[:, parent], offset)
            turn[:, j] = turn[:, parent] @ local
    return names, at / 100


def smooth(x, width):
    """Gaussian along the first axis, straight on past both ends."""
    pad = 3 * width
    kernel = np.exp(-0.5 * (np.arange(-pad, pad + 1) / width) ** 2)
    kernel /= kernel.sum()
    steps = np.arange(1, pad + 1)[:, None]
    flat = x.reshape(len(x), -1)
    first, last = flat[:1] - (flat[1] - flat[0]) * steps[::-1], flat[-1:] + (flat[-1] - flat[-2]) * steps
    long = np.concatenate([first, flat, last])
    return np.stack([np.convolve(c, kernel, "valid") for c in long.T], 1).reshape(x.shape)


def retarget(at, bones):
    """The directions of the recorded actor with the bone lengths of the pack."""
    out = np.zeros_like(at)
    leg = np.linalg.norm(at[0, 12] - at[0, 11]) + np.linalg.norm(at[0, 13] - at[0, 12])
    scale = (bones[12] + bones[13]) / leg
    out[:, 0] = at[:, 0] * scale
    for j, parent in enumerate(PARENT):
        if parent >= 0:
            way = at[:, j] - at[:, parent]
            out[:, j] = out[:, parent] + way / np.linalg.norm(way, axis=1, keepdims=True) * bones[j]
    return out


def describe(at):
    """World joints to: joints around a smooth path, the path, planted feet."""
    path = smooth(at[:, 0][:, [0, 2]], 9)
    across = (at[:, 11] - at[:, 15]) + (at[:, 5] - at[:, 8])
    heading = np.unwrap(np.arctan2(-across[:, 2], across[:, 0]))
    heading = smooth(heading, 9)
    local = at.copy()
    local[:, :, 0] -= path[:, None, 0]
    local[:, :, 2] -= path[:, None, 1]
    c, s = np.cos(heading)[:, None], np.sin(heading)[:, None]
    x, z = local[..., 0].copy(), local[..., 2].copy()
    local[..., 0], local[..., 2] = c * x - s * z, s * x + c * z
    pace = np.linalg.norm(np.gradient(path, 1 / 60, axis=0), axis=1)
    planted = []
    for ankle, toe in ((13, 14), (17, 18)):
        speed = np.linalg.norm(np.gradient(at[:, toe], 1 / 60, axis=0), axis=1)
        low = np.percentile(at[:, toe, 1], 5)
        planted.append((at[:, toe, 1] < low + 0.045) & (speed < 0.35 + 0.3 * pace))
    return local, path, heading, np.stack(planted, 1)


def pack(at):
    local, path, heading, planted = describe(at)
    rows = np.concatenate([local.reshape(len(at), -1), path, heading[:, None], planted], 1)
    return rows[::60 // HZ].astype("<f4")


def main(loops, out):
    fetch()
    loops = json.loads(Path(loops).read_text())
    pack_joints = {k: np.array(v["samples"]) for k, v in loops.items()}
    sample = pack_joints["jog forward"][:, :57].reshape(-1, 19, 3)
    bones = [0 if p < 0 else np.linalg.norm(sample[:, j] - sample[:, p], axis=1).mean() for j, p in enumerate(PARENT)]
    names, rows = [], []

    def add(name, data, usable):
        names.append({"name": name, "start": sum(map(len, rows)), "len": len(data), "use": usable})
        rows.append(data)

    for k, (start, stop) in CUTS.items():
        joints, at = read_bvh(STORE / f"Neutral_{k}.bvh")
        at = retarget(at[start:stop, [joints.index(n) for n in BVH]], bones)
        data = pack(at)
        add("100STYLE " + k, data, len(data) - HZ)
    for k, raw in pack_joints.items():
        joints = raw[:, :57].reshape(-1, 19, 3)
        length = loops[k]["duration"]
        track = raw[:, 57:]
        # A finite transition has distinct entry/exit poses. Repeating this
        # track as a cycle would introduce a discontinuity in the search data.
        if loops[k].get("loop", True) is False:
            if abs(length * 60 - (len(raw) - 1)) > 1e-4 or length <= 1:
                raise ValueError(f"{k}: expected a finite 60 Hz motion over one second")
            at = joints.copy()
            at[:, :, 0] += track[:, None, 0]
            at[:, :, 2] += track[:, None, 1]
            data = pack(at)
            add(k, data, len(data) - HZ)
            continue
        ends = track[-1]
        cycles = 1 if "idle" in k else CYCLES
        # Exact 60 Hz over many cycles, whatever the length of the clip is.
        t = np.arange(int(length * cycles * 60)) / 60
        phase = (t / length % 1) * (len(raw) - 1)
        i = np.minimum(phase.astype(int), len(raw) - 2)
        u = (phase - i)[:, None]
        at = joints[i] * (1 - u[..., None]) + joints[i + 1] * u[..., None]
        way = track[i] * (1 - u) + track[i + 1] * u + np.floor(t / length)[:, None] * ends
        at[:, :, 0] += way[:, None, 0]
        at[:, :, 2] += way[:, None, 1]
        data = pack(at)
        add(k, data, len(data) - HZ)
    rows = np.concatenate(rows)
    assert np.isfinite(rows).all()
    head = json.dumps(names).encode()
    with open(out, "wb") as file:
        file.write(b"GAIT1\0\0\0" + struct.pack("<II", len(head), len(rows)) + head + rows.tobytes())
    for n in names:
        part = rows[n["start"]:n["start"] + n["len"]]
        pace = np.linalg.norm(np.gradient(part[:, 57:59], 1 / HZ, axis=0), axis=1)
        toes = part[:, :57].reshape(-1, 19, 3)[:, [14, 18], 1]
        print(f"{n['name']:26} {len(part) / HZ:6.1f} s  pace {np.median(pace):.2f} max {pace.max():.2f}  "
              f"hip {np.median(part[:, 1]):.3f}  toe {np.percentile(toes, 5):.3f}  planted {part[:, 60:].mean():.2f}")
    print("GAIT OK", len(rows), "frames")


if __name__ == "__main__":
    main(*sys.argv[1:])
