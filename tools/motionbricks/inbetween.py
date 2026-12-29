"""Offline MotionBricks SOMA inbetweening for the football loop library.

Only public tensor conventions are assumed. No inference dependency is needed
by the game. See README.md for the model and the limitations of retargeting.
"""
import argparse
from functools import cache
import json
from pathlib import Path

import numpy as np

CACHE = Path(__file__).resolve().parents[2] / "target/motionbricks"
# The order in tools/bake_gait.py. The 30 model joints do not include HeadEnd.
PARENT = np.array([-1, 0, 1, 2, 3, 1, 5, 6, 1, 8, 9, 0, 11, 12, 13, 0, 15, 16, 17])
MARKERS = [0, 3, 4, 6, 30, 11, 12, 13, 17, 18, 19, 22, 23, 24, 25, 26, 27, 28, 29]
# Collapse the fingers to their wrist for this reduced rig.
SOMA_PARENT = [-1, 0, 1, 2, 3, 4, 5, 6, 6, 6, 3, 10, 11, 12, 13, 13,
               3, 16, 17, 18, 19, 19, 0, 22, 23, 24, 0, 26, 27, 28, 6]


def unit(x):
    return x / np.maximum(np.linalg.norm(x, axis=-1, keepdims=True), 1e-9)


def axes(x, y):
    z = unit(np.cross(x, y))
    x = unit(x)
    return np.stack([x, np.cross(z, x), z], axis=-1)


def rig():
    """Rest positions in metres and world rotations, Y up, +Z forward."""
    from pxr import Usd, UsdSkel

    stage = Usd.Stage.Open(str(CACHE / "skeleton.usd"))
    sk = next(UsdSkel.Skeleton(p) for p in stage.Traverse() if p.IsA(UsdSkel.Skeleton))
    names = [str(path).split("/")[-1] for path in sk.GetJointsAttr().Get()]
    transforms = np.asarray(UsdSkel.ConcatJointTransforms(
        UsdSkel.Topology(sk.GetJointsAttr().Get()), sk.GetRestTransformsAttr().Get()))
    model = json.loads((CACHE / "soma_n1.json").read_text())
    bind = transforms[[names.index(n) for n in model["joint_names"] + ["HeadEnd"]]]
    return bind[:, 3, :3] * 0.01, bind[:, :3, :3].transpose(0, 2, 1)


def retarget(points, rest):
    """Infer approximate rotations because loops contain positions only."""
    from scipy.spatial.transform import Rotation

    r = rest[MARKERS]
    offsets = []
    for p in points:
        hips = axes(p[11] - p[15], p[1] - p[0]) @ axes(r[11] - r[15], r[1] - r[0]).T
        chest = axes(p[5] - p[8], p[2] - p[1]) @ axes(r[5] - r[8], r[2] - r[1]).T
        rot = np.tile(chest, (len(rest), 1, 1))
        rot[0] = hips
        # Use the shortest swing from the bind axis, with twist inherited from
        # the torso. Unmeasured fingers follow the hand, eyes follow the head.
        for j in (3, 5, 6, 8, 9, 11, 12, 13, 15, 16, 17):
            a = unit(chest @ (r[j+1] - r[j]))
            b = unit(p[j+1] - p[j])
            turn = Rotation.from_quat(np.r_[np.cross(a, b), 1.0 + a @ b])
            rot[MARKERS[j]] = turn.as_matrix() @ chest
        for j in (7, 8, 9, 13, 14, 15, 19, 20, 21, 25, 29, 30):
            rot[j] = rot[SOMA_PARENT[j]]
        offsets.append(rot)
    return np.asarray(offsets)


def fk(root, rot, rest):
    poses = [root]
    for j, parent in enumerate(SOMA_PARENT[1:], 1):
        poses.append(poses[parent] + rot[:, parent] @ (rest[j] - rest[parent]))
    return np.stack(poses, axis=1)


def encode(p, track, rest, bind):
    rot = retarget(p, rest)
    xyz = fk(p[:, 0], rot, rest)
    root = p[:, 0].copy()
    root[:, [0, 2]] = track - track[3]
    forward = np.cross([0., 1., 0.], xyz[:, 26] - xyz[:, 22])
    yaw = np.unwrap(np.arctan2(forward[:, 0], forward[:, 2]))
    velocity = np.diff(np.c_[yaw, root[:, [0, 2]]], axis=0, append=[[0., 0., 0.]]) * 30
    velocity[[3, 7]] = 0
    rotation = (rot[:, :30] @ bind[:30]).transpose(0, 1, 3, 2)[:, :, :2]
    inputs = {
        "global_root_values": np.c_[root, np.cos(yaw), np.sin(yaw)],
        "local_root_values": np.c_[velocity, root[:, 1]],
        "local_poses": np.c_[xyz[:, 1:30].reshape(8, -1), rotation.reshape(8, -1)],
    }
    feed = {k: v[None].astype(np.float32) for k, v in inputs.items()}
    feed.update({"has_" + k: np.ones((1, 8), np.int32) for k in inputs})
    # Six tokens are 24 raw frames, including four context and four targets.
    feed["allowed_pred_num_tokens"] = np.eye(11, dtype=np.int32)[:1]
    return feed


@cache
def model():
    import onnxruntime as ort

    rest, bind = rig()
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 4
    ort.disable_telemetry_events()
    session = ort.InferenceSession(str(CACHE / "mmm_v6_soma_fp32.onnx"), opts,
                                   providers=["CPUExecutionProvider"])
    return session, rest, bind


def generate(points, track):
    session, rest, bind = model()
    prediction, count = session.run(["pred_global_motions", "pred_num_tokens"],
                                    encode(points, track, rest, bind))
    if int(count[0]) != 6:
        raise ValueError("MotionBricks did not return the requested duration")
    valid = prediction[0, 3:21].astype(float)
    # Ignore predicted planar displacement: the simulation owns the root track.
    root = np.zeros((18, 3))
    root[:, 1] = valid[:, 1]
    basis = valid[:, 92:272].reshape(18, 30, 2, 3)
    rot = axes(basis[:, :, 0], basis[:, :, 1]) @ bind[:30].transpose(0, 2, 1)
    return fk(root, rot, rest)[:, MARKERS]


def lengths(poses):
    return np.linalg.norm(poses[:, 1:] - poses[:, PARENT[1:]], axis=-1)


def bridge(poses, left, right):
    from scipy.interpolate import CubicHermiteSpline

    edges = poses[[left, right]]
    slopes = edges - poses[[left - 1, right + 1]]
    slopes[1] *= -1
    return CubicHermiteSpline([left, right], edges, slopes)(np.arange(left + 1, right))


def constrain(patch, size):
    """Restore segment lengths, including the mobile clavicles."""
    directions = unit(patch[:, 1:] - patch[:, PARENT[1:]])
    for j in range(1, 19):
        patch[:, j] = patch[:, PARENT[j]] + size[:, j-1:j] * directions[:, j-1]
    # A downward velocity just before planting must not pull the toe below
    # the pitch. Pivot the foot at the ankle rather than lifting the pelvis.
    for toe in (14, 18):
        ankle = patch[:, toe-1]
        dy = np.maximum(patch[:, toe, 1], 0.) - ankle[:, 1]
        horizontal = unit(patch[:, toe, [0, 2]] - ankle[:, [0, 2]])
        distance = np.sqrt(np.maximum(0., size[:, toe-1]**2 - dy**2))
        patch[:, toe, [0, 2]] = ankle[:, [0, 2]] + distance[:, None] * horizontal
        patch[:, toe, 1] = ankle[:, 1] + dy
    patch[:, :, 1] -= np.minimum(0, patch[:, :, 1].min(axis=1, keepdims=True))
    return patch


def inbetween(clip, gap, *, report=True):
    from scipy.interpolate import CubicSpline

    raw = np.array(clip["samples"], dtype=float)
    if raw.ndim != 2 or raw.shape[1] != 59 or not np.isfinite(raw).all():
        raise ValueError("expected finite samples of 19 joint positions and an XZ track")
    fps = (len(raw) - 1) / clip["duration"]
    pos = raw[:, :57].reshape(-1, 19, 3)
    left = (len(pos) - gap) // 2 - 1
    right = left + gap + 1
    # Model context is wider than this patch. Wrap the loop for context and
    # continue the root track by the distance covered in one cycle.
    centre = (left + right) / 2
    times = centre + np.arange(-11.5, 12) * (fps / 30)
    edges = times[np.r_[0:4, 20:24]]
    if left < 1 or right >= len(pos) - 1 or edges[3] > left - 1 or edges[4] < right + 1:
        raise ValueError("patch needs more surrounding motion")
    laps, index = np.divmod(edges, len(raw) - 1)
    i = np.floor(index).astype(int)
    if np.any((i >= left) & (i < right)):
        raise ValueError("loop too short for independent context")
    samples = raw[i] + (index - i)[:, None] * (raw[i+1] - raw[i])
    track = samples[:, -2:] + laps[:, None] * (raw[-1, -2:] - raw[0, -2:])
    generated = generate(samples[:, :57].reshape(-1, 19, 3), track)
    predicted = CubicSpline(times[3:21], generated, extrapolate=False)(np.arange(len(pos)))
    # Fit position and velocity at the two known endpoints. The interior
    # curvature comes from the network, not the held-out original poses.
    # The network works over 17 intervals at 30 Hz. Dampen its contribution
    # for short gaps where the measured boundary velocities are more reliable.
    fraction = (right - left) / (times[20] - times[3])
    detail = predicted[left+1:right] - bridge(predicted, left, right)
    patch = bridge(pos, left, right) + fraction * detail
    size = bridge(lengths(pos), left, right)
    patch = constrain(patch, size)
    if report:
        baseline = constrain(bridge(pos, left, right), size)
        original = pos[left+1:right]

        def error(x):
            return np.linalg.norm(x - original, axis=-1).mean() * 1000

        print(f"{fps:.2f} Hz, replaced frames {left+1}..{right-1}, 6 tokens at 30 Hz")
        print(f"Mean joint error vs held-out clip: {error(patch):.2f} mm, "
              f"Hermite baseline: {error(baseline):.2f} mm")
        print(f"Max segment length change: {np.abs(lengths(patch) - lengths(original)).max()*1000:.2f} mm")
    if not np.isfinite(patch).all():
        raise ValueError("invalid generated motion")
    for n, pose in enumerate(patch, left+1):
        clip["samples"][n][:57] = pose.ravel().tolist()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=CACHE.parent / "mocap/loops.json")
    parser.add_argument("--clip", default="run")
    parser.add_argument("--gap", type=int, default=8, choices=range(4, 13))
    args = parser.parse_args()
    output = CACHE / "preview.json"
    if args.source.resolve() == output.resolve():
        parser.error("source must differ from preview.json")
    library = json.loads(args.source.read_text())
    inbetween(library[args.clip], args.gap)
    output.write_text(json.dumps(library, separators=(",", ":"), allow_nan=False))
    print(output)
