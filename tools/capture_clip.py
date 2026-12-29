"""Turn landmarks from capture_pose.py into a clip with the joints of the game.

    python3 tools/capture_clip.py POSE.json CLIP.json --from 8 --to 9.8 --slow 3

Sorts out swapped legs, fills gaps, smooths, uses the limb lengths of the game's
figure, and moves the body so that the foot on the ground stays where it is.
"""
import argparse
import json

import numpy as np

HZ = 60
PARENT = [-1, 0, 1, 2, 3, 1, 5, 6, 1, 8, 9, 0, 11, 12, 13, 0, 15, 16, 17]
# Distance to the parent joint in the clips of the game, in metres.
LENGTH = [0, .361, .155, .065, .248, .214, .259, .241, .214, .259, .241,
          .098, .429, .382, .182, .098, .429, .382, .182]
LEGS = ([23, 25, 27, 29, 31], [24, 26, 28, 30, 32])
ARMS = ([13, 15], [14, 16])
SOLE = {13: .075, 14: .02, 17: .075, 18: .02}


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-9)


def unswap(flat, solid, sure, sides):
    """Left and right are easily mixed up from the side. Keep the assignment
    with the least movement over the whole clip, changing it where that pays."""
    left, right = sides
    size = np.ptp(flat[:, 11:], axis=1).max(1).mean()
    both = [np.concatenate([flat[:, p + q] / size, solid[:, p + q]], 2) for p, q in ((left, right), (right, left))]
    n = len(flat)
    cost, back = np.zeros((n, 2)), np.zeros((n, 2), int)
    trust = np.minimum(sure[:, left].mean(1), sure[:, right].mean(1))
    cost[0] = 0, 0.3
    for i in range(1, n):
        for now in (0, 1):
            step = [cost[i - 1, old] + np.linalg.norm(both[now][i] - both[old][i - 1], axis=1).mean() for old in (0, 1)]
            back[i, now] = int(np.argmin(step))
            cost[i, now] = min(step) + (0.012 * trust[i] if now else 0)
    state = [int(np.argmin(cost[-1]))]
    for i in range(n - 1, 0, -1):
        state.append(back[i, state[-1]])
    state = np.array(state[::-1]) == 1
    for a in (flat, solid, sure):
        a[np.ix_(state, left + right)] = a[np.ix_(state, right + left)]
    return int(state.sum())


NAMES = {"shoulder": 11, "elbow": 13, "wrist": 15, "hip": 23, "knee": 25, "ankle": 27, "heel": 29, "toe": 31}


def number(name):
    side, part = name.split()
    return NAMES[part] + (side == "right")


def correct(fix, seen, flat, solid, sure):
    """Corrections made by eye, for frames in which the landmarks sit on the wrong
    leg or on somebody else. `seen` holds the times in the video. Gives the trust
    in depth separately: a corrected point has none of its own."""
    for side, parts, first, last in fix.get("ahead", []):
        # The picture runs to the right: this leg is the one further along.
        for part in parts:
            group = ["ankle", "heel", "toe"] if part == "ankle" else [part]
            for i in np.flatnonzero((seen >= first) & (seen <= last)):
                one, two = NAMES[part], NAMES[part] + 1
                if (flat[i, two, 0] > flat[i, one, 0]) != (side == "right"):
                    for q in (NAMES[g] for g in group):
                        for a in (flat, solid, sure):
                            a[i, [q, q + 1]] = a[i, [q + 1, q]]
    deep = sure.copy()
    for name, first, last in fix.get("drop", []):
        when = (seen >= first) & (seen <= last)
        sure[when, number(name)] = deep[when, number(name)] = 0
    hips = flat[:, 23:25].mean(1)
    for name, keys in fix.get("points", {}).items():
        q = number(name)
        at = np.array(sorted(float(t) for t in keys))
        spot = np.array([keys[t] for t in sorted(keys, key=float)], float)
        spot -= hips[[np.abs(seen - t).argmin() for t in at]]
        when = (seen >= at[0] - .005) & (seen <= at[-1] + .005)
        for k in (0, 1):
            flat[when, q, k] = np.interp(seen[when], at, spot[:, k]) + hips[when, k]
        sure[when, q], deep[when, q] = 1, 0
        if name.endswith("ankle"):
            deep[when, q + 2] = deep[when, q + 4] = 0
    # Bridge the gaps in a straight line between the good frames on either side.
    for a, trust in ((flat, sure), (solid, deep)):
        middle = a[:, 23:25].mean(1)
        for q in range(a.shape[1]):
            bad = trust[:, q] == 0
            if bad.any() and not bad.all():
                for k in range(a.shape[2]):
                    a[bad, q, k] = np.interp(seen[bad], seen[~bad], (a[:, q, k] - middle[:, k])[~bad]) + middle[bad, k]
                trust[bad, q] = .5
    return deep


def smooth(times, values, weights, grid, width):
    """Local straight-line fit, so gaps and doubtful frames lean on neighbours."""
    out = np.empty((len(grid),) + values.shape[1:])
    for i, t in enumerate(grid):
        d = times - t
        for wide in (width, width * 3, width * 9):
            w = np.exp(-0.5 * (d / wide) ** 2)[:, None] * weights
            if (w.sum(0) > 0.8).all():
                break
        w = w + 1e-9
        s0, s1, s2 = w.sum(0), (w * d[:, None]).sum(0), (w * d[:, None] ** 2).sum(0)
        k = (s2[None] - s1[None] * d[:, None]) * w / np.maximum(s0 * s2 - s1 ** 2, 1e-12)
        out[i] = (k[..., None] * values).sum(0)
    return out


def skeleton(p):
    """Landmarks to joints, with the directions of the capture and our lengths."""
    j = np.zeros((len(p), 19, 3))
    hips, neck = (p[:, 23] + p[:, 24]) / 2, (p[:, 11] + p[:, 12]) / 2
    spine, ears = unit(neck - hips), (p[:, 7] + p[:, 8]) / 2
    head = unit(unit(ears - neck) + 0.5 * spine)
    way = {1: spine, 2: unit(spine + 0.4 * head), 3: head, 4: head,
           11: unit(p[:, 23] - p[:, 24]), 15: unit(p[:, 24] - p[:, 23])}
    for s, (elbow, wrist) in enumerate(ARMS):
        way[5 + 3 * s] = unit(unit(p[:, 11 + s] - p[:, 12 - s]) * .17 + spine * .13)
        way[6 + 3 * s] = unit(p[:, elbow] - p[:, 11 + s])
        way[7 + 3 * s] = unit(p[:, wrist] - p[:, elbow])
    for s, (hip, knee, ankle, heel, toe) in enumerate(LEGS):
        way[12 + 4 * s] = unit(p[:, knee] - p[:, hip])
        way[13 + 4 * s] = unit(p[:, ankle] - p[:, knee])
        # Down from the ankle to the ball of the foot, as in the recorded clips.
        way[14 + 4 * s] = unit(unit(p[:, toe] - p[:, heel]) + [0, -.42, 0])
    for i in range(1, 19):
        j[:, i] = j[:, PARENT[i]] + way[i] * LENGTH[i]
    return j


def deepen(flat, solid, scale):
    """The picture shows exactly how far a limb reaches across it. With its length
    known, the rest is depth; the landmarks only decide towards or away from us."""
    p = solid.copy()
    p[..., :2] = flat / scale[:, None, None] * [1, -1]
    chain = [(23, 11, .50), (24, 12, .50)]
    chain += [(11 + s, q[0], LENGTH[6]) for s, q in enumerate(ARMS)] + [(q[0], q[1], LENGTH[7]) for q in ARMS]
    chain += [(q[0], q[1], LENGTH[12]) for q in LEGS] + [(q[1], q[2], LENGTH[13]) for q in LEGS]
    out = p.copy()
    # The proportions of this person, as the landmarks show them.
    seen = [np.linalg.norm(p[:, b, :2] - p[:, a, :2], axis=1) for a, b, _ in chain]
    seen = [np.percentile(np.maximum(seen[i], seen[i ^ 1]), 85) for i in range(len(chain))]
    for (a, b, length), own in zip(chain, seen):
        length = np.clip(own, .75 * length, 1.25 * length)
        way = p[:, b] - p[:, a]
        hint = solid[:, b, 2] - solid[:, a, 2]
        # A limb seen a few percent short is an error of measurement. Taken at its
        # word it would already point a third of the way towards the camera.
        depth = np.sqrt(np.maximum(0, (.92 * length) ** 2 - (way[:, :2] ** 2).sum(1)))
        way[:, 2] = np.clip(np.tanh(hint / (0.12 * length)) * depth, -abs(hint) * 1.8 - .02, abs(hint) * 1.8 + .02)
        # Depth is the least certain part: let it change only slowly.
        way[:, 2] = even(way[:, 2], 6)[:, 0]
        out[:, b] = out[:, a] + way
    for hip, knee, ankle, heel, toe in LEGS:
        for q in (heel, toe):
            out[:, q] = out[:, ankle] + solid[:, q] - solid[:, ankle]
    for q in (7, 8):
        out[:, q] = (out[:, 11] + out[:, 12]) / 2 + solid[:, q] - (solid[:, 11] + solid[:, 12]) / 2
    return out


def limbs(j):
    """Give every limb its length back after smoothing."""
    out = j.copy()
    for i in range(1, 19):
        out[:, i] = out[:, PARENT[i]] + unit(j[:, i] - j[:, PARENT[i]]) * LENGTH[i]
    return out


def even(v, half):
    k = np.hanning(2 * half + 3)[1:-1]
    v = v.reshape(len(v), -1)
    return np.stack([np.convolve(np.pad(c, half, "edge"), k / k.sum(), "valid") for c in v.T], 1)


def ground(j, speed):
    """Height from the lowest foot; travel from the foot that rests on the grass.
    `speed` is how fast each foot moves over the background, in metres a second."""
    low = np.stack([np.minimum(j[:, a, 1] - SOLE[a], j[:, a + 1, 1] - SOLE[a + 1]) for a in (13, 17)], 1)
    j = j + [0, 1, 0] * even(-low.min(1), 4)[:, None]
    n = len(j)
    firm = np.exp(-(speed / .7) ** 2) * np.exp(-(low - low.min(1)[:, None]) / 0.08) + 1e-6
    ball = np.stack([(j[:, a] + j[:, a + 1]) / 2 for a in (13, 17)], 1)
    share = (firm[1:] + firm[:-1]) / 2
    total = share.sum(1, keepdims=True)
    step = -(np.diff(ball, axis=0) * (share / total)[..., None]).sum(1) * [1, 0, 1]
    # In the air nothing holds the body back: carry on at the last pace.
    sure = np.clip(total[:, 0] / .25, 0, 1)
    good = np.flatnonzero(sure > .8)
    if len(good):
        fly = np.stack([np.interp(np.arange(n - 1), good, step[good, k]) for k in range(3)], 1)
        step = step * sure[:, None] + fly * (1 - sure[:, None])
    root = np.concatenate([[[0, 0, 0]], np.cumsum(even(step, 3), 0)])
    j = j + root[:, None]
    # While a foot stands, hold it still and bend the leg to reach it.
    planted = np.zeros((n, 2), bool)
    for s, a in enumerate((13, 17)):
        down = (firm[:, s] > .35) & (low[:, s] - low.min(1) < .07)
        i = 0
        while i < n:
            if not down[i]:
                i += 1
                continue
            e = i
            while e + 1 < n and down[e + 1]:
                e += 1
            if e - i >= 4:
                planted[i:e + 1, s] = True
                spot = np.median(j[i:e + 1, a], 0)
                drop = np.median(j[i:e + 1, a, 1]) - np.minimum(j[i:e + 1, a, 1] - SOLE[a], j[i:e + 1, a + 1, 1] - SOLE[a + 1]).mean()
                spot[1] = max(SOLE[a], drop)
                for f in range(max(0, i - 6), min(n, e + 7)):
                    k = 1 if i <= f <= e else 1 - (i - f if f < i else f - e) / 7
                    reach(j[f], a, k * (spot - j[f, a]))
            i = e + 1
    return j, planted


def reach(body, ankle, move):
    """Move one ankle; the knee follows in the plane it already bends in."""
    hip, knee = body[ankle - 2], body[ankle - 1].copy()
    end = body[ankle] + move
    gap = end - hip
    far = np.linalg.norm(gap)
    a, b = LENGTH[12], LENGTH[13]
    if far > a + b - 1e-3:
        gap *= (a + b - 1e-3) / far
        far = a + b - 1e-3
    axis = gap / far
    along = (a * a - b * b + far * far) / (2 * far)
    out = knee - hip
    out -= axis * out.dot(axis)
    size = np.linalg.norm(out)
    shift = hip + gap - body[ankle]
    if size > 1e-4:
        body[ankle - 1] = hip + axis * along + out / size * np.sqrt(max(0, a * a - along * along))
    body[ankle] += shift
    body[ankle + 1] += shift


def main():
    ask = argparse.ArgumentParser()
    ask.add_argument("pose")
    ask.add_argument("out")
    ask.add_argument("--from", dest="first", type=float, default=0)
    ask.add_argument("--to", type=float, default=1e9)
    ask.add_argument("--slow", type=float, default=1, help="how many times slower than life the video runs")
    ask.add_argument("--pitch", type=float, help="how far the camera looks down, in degrees")
    ask.add_argument("--fix", help="JSON with corrections made by eye: points, drop, ahead, planted")
    ask.add_argument("--check", help="also write the corrected landmarks here")
    ask.add_argument("--width", type=float, default=0.035, help="smoothing in seconds of real time")
    a = ask.parse_args()
    frames = [f for f in json.load(open(a.pose))["frames"] if f["flat"] and a.first <= f["time"] <= a.to]
    times = np.array([f["time"] for f in frames])
    a.first0 = times[0]
    times = (times - times[0]) / a.slow
    flat, solid, sure = (np.array([f[k] for f in frames], float) for k in ("flat", "solid", "sure"))
    still = np.array([f["still"] for f in frames])
    seen, fix = np.array([f["time"] for f in frames]), json.load(open(a.fix)) if a.fix else {}
    if fix:
        swaps = "by eye", "by eye"
        deep = correct(fix, seen, flat, solid, sure)
    else:
        swaps = [unswap(flat, solid, sure, sides) for sides in (LEGS, ARMS)]
        deep = sure.copy()
    solid = solid * [1, -1, -1]
    grid = np.arange(0, times[-1], 1 / HZ)
    weight, deep = (np.where(w > 0, np.clip(w, .05, 1) ** 2, 1e-6) for w in (sure, deep))
    # Pixels to the metre, frame by frame, set so that limbs just reach their length.
    middle = lambda v: v - v[:, 23:25].mean(1, keepdims=True)
    raw = (middle(flat)[:, 11:29] * [1, -1] * middle(solid)[:, 11:29, :2]).sum((1, 2))
    raw /= (middle(solid)[:, 11:29, :2] ** 2).sum((1, 2))
    smoothed = lambda v, w, k: smooth(times, v, w, grid, k)
    scale = smoothed(raw[:, None, None], np.ones((len(raw), 1)), .12)[:, 0, 0]
    flat2, solid = smoothed(middle(flat), weight, a.width), smoothed(solid, deep, a.width)
    long = [np.linalg.norm(flat2[:, q] - flat2[:, p], axis=1) / scale / size
            for leg in LEGS for p, q, size in ((leg[0], leg[1], LENGTH[12]), (leg[1], leg[2], LENGTH[13]))]
    scale *= np.percentile(np.max(long, 0), 90)
    p = deepen(flat2, solid, scale)
    # Feet against the background, in metres: the camera's own movement is taken out.
    fixed = lambda q: np.einsum("nij,nj->ni", still, np.c_[flat[:, q].mean(1), np.ones(len(flat))])[:, :2]
    zoom = np.interp(grid, times, np.sqrt(np.abs(np.linalg.det(still[:, :2, :2]))))
    speed = []
    for leg in LEGS:
        path = smoothed(np.repeat(fixed(leg[2:])[:, None], 1, 1), np.ones((len(flat), 1)), a.width)[:, 0]
        speed.append(np.linalg.norm(np.gradient(path, axis=0), axis=1) / (scale * zoom) * HZ)
    speed = np.stack(speed, 1)
    # One foot is nearly always down. What both seem to move is camera error,
    # unless it is as fast as a run.
    slow = speed.min(1, keepdims=True)
    speed = speed - slow * (slow < 3)
    if "planted" in fix:
        moment = a.first0 + grid * a.slow
        speed = np.full(speed.shape, 3.)
        for side, first, last in fix["planted"]:
            speed[(moment >= first) & (moment <= last), int(side == "right")] = 0
        speed = even(speed, 2)
    across = smoothed(fixed([23, 24])[:, None], np.ones((len(flat), 1)), a.width)[:, 0, 0]
    across = (across[-1] - across[0]) / np.mean(scale * zoom)
    # A person leans to every side about equally often. Away from the camera and
    # towards it, whatever is left over the clip is the tilt of the camera.
    spine = unit((p[:, 11] + p[:, 12]) / 2 - (p[:, 23] + p[:, 24]) / 2)
    tilt = np.degrees(np.arctan2(spine[:, 2].mean(), spine[:, 1].mean()))
    turn = np.radians(-tilt if a.pitch is None else a.pitch)
    c, s = np.cos(turn), np.sin(turn)
    p = p @ np.array([[1, 0, 0], [0, c, s], [0, -s, c]])
    rough = skeleton(p)
    j, planted = ground(limbs(even(rough, 2).reshape(rough.shape)), speed)
    side = float((j[-1, 0] - j[0, 0])[0])
    # Face +Z, like the other clips.
    left = (j[:, 11] - j[:, 15]).mean(0)
    face = np.cross(left, [0, 1, 0])
    yaw = -np.arctan2(face[0], face[2])
    c, s = np.cos(yaw), np.sin(yaw)
    j = j @ np.array([[c, 0, -s], [0, 1, 0], [s, 0, c]])
    track = j[:, 0] * [1, 0, 1]
    track = track - track[0]
    slide = [np.linalg.norm(np.diff(j[:, q], axis=0)[planted[1:, k] & planted[:-1, k]][:, [0, 2]], axis=1) * HZ
             for k, q in enumerate((13, 17))]
    slide = np.concatenate(slide)
    bones = np.linalg.norm(j[:, 1:] - j[:, PARENT[1:]], axis=2)
    report = {"seconds": round(len(j) / HZ, 2), "legs swapped": swaps[0], "arms swapped": swaps[1],
              "frames": len(frames), "spine tilt": round(float(tilt), 1), "used pitch": round(float(np.degrees(turn)), 1),
              "travel": np.round(track[-1], 2).tolist(), "across picture": [round(side, 2), round(float(across), 2)],
              "planted": planted.mean(0).round(2).tolist(), "slide cm/s": round(float(slide.mean()) * 100, 1) if len(slide) else None,
              "limb error mm": round(float(np.abs(bones - LENGTH[1:]).max()) * 1000, 1)}
    if a.check:
        # What the clip is made from, for drawing over the video.
        json.dump({"frames": [dict(f, flat=q.tolist()) for f, q in zip(frames, flat)]}, open(a.check, "w"))
    json.dump({"duration": (len(j) - 1) / HZ, "samples": (j - (j[:, 0] * [1, 0, 1])[:, None]).round(4).tolist(),
               "track": track.round(4).tolist()}, open(a.out, "w"))
    print(report)


if __name__ == "__main__":
    main()
