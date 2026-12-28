"""Follow one person through a video clip and save the body landmarks.

    target/capture/env/bin/python tools/capture_pose.py CLIP.mp4 OUT.json \\
        --from 0.4 --to 1.5 --box 0.36,0.1,0.56,0.9 [--sheet OUT.jpg]

The box is where the person is in the first frame, as parts of the picture:
left, top, right, bottom. Everything runs on this computer.
"""
import argparse
import json
from pathlib import Path

import cv2
import mediapipe as mp
import numpy as np
from mediapipe.tasks.python import BaseOptions, vision

ROOT = Path(__file__).resolve().parents[1]
MODEL = ROOT / "target/capture/model/pose_heavy.task"
BODY = [0, 11, 12, 13, 14, 15, 16, 23, 24, 25, 26, 27, 28, 31, 32]
LINES = [(11, 13), (13, 15), (12, 14), (14, 16), (11, 12), (23, 24), (11, 23), (12, 24),
         (23, 25), (25, 27), (27, 31), (24, 26), (26, 28), (28, 32)]


def crop(image, centre, size):
    """A square around the person, padded where it leaves the picture."""
    half = size / 2
    scale = 512 / size
    move = np.float32([[scale, 0, (half - centre[0]) * scale], [0, scale, (half - centre[1]) * scale]])
    return cv2.warpAffine(image, move, (512, 512), flags=cv2.INTER_LINEAR)


def camera(before, after, person):
    """How the background moved between two pictures, leaving the person out."""
    mask = np.full(before.shape, 255, np.uint8)
    (x, y), half = person[0], person[1] / 2
    mask[max(0, int(y - half)):max(0, int(y + half)), max(0, int(x - half * .7)):max(0, int(x + half * .7))] = 0
    old = cv2.goodFeaturesToTrack(before, 500, 0.004, 8, mask=mask)
    if old is None or len(old) < 12:
        return None
    new, ok, _ = cv2.calcOpticalFlowPyrLK(before, after, old, None, winSize=(31, 31), maxLevel=4)
    ok = ok[:, 0] == 1
    if ok.sum() < 12:
        return None
    move, used = cv2.estimateAffinePartial2D(new[ok], old[ok], ransacReprojThreshold=1.5)
    return np.vstack([move, [0, 0, 1]]) if move is not None and used.sum() >= 10 else None


def main():
    ask = argparse.ArgumentParser()
    ask.add_argument("clip")
    ask.add_argument("out")
    ask.add_argument("--from", dest="first", type=float, default=0)
    ask.add_argument("--to", type=float, default=1e9)
    ask.add_argument("--box", required=True)
    ask.add_argument("--sheet")
    a = ask.parse_args()
    film = cv2.VideoCapture(a.clip)
    rate = film.get(cv2.CAP_PROP_FPS)
    wide, high = film.get(cv2.CAP_PROP_FRAME_WIDTH), film.get(cv2.CAP_PROP_FRAME_HEIGHT)
    left, top, right, bottom = np.array([float(x) for x in a.box.split(",")]) * [wide, high, wide, high]
    centre = np.array([(left + right) / 2, (top + bottom) / 2])
    size = max(right - left, bottom - top) * 1.35
    finder = vision.PoseLandmarker.create_from_options(vision.PoseLandmarkerOptions(
        base_options=BaseOptions(model_asset_path=str(MODEL)), num_poses=3,
        min_pose_detection_confidence=0.3, min_pose_presence_confidence=0.3))
    frames, views, last, number = [], [], None, 0
    grey, still, blind = None, np.eye(3), 0
    while True:
        ok, image = film.read()
        if not ok or number / rate > a.to:
            break
        time, number = number / rate, number + 1
        if time < a.first:
            continue
        # Takes a point of this picture to where it was in the first one.
        now = cv2.cvtColor(image, cv2.COLOR_BGR2GRAY)
        if grey is not None:
            move = camera(grey, now, (centre, size))
            blind += move is None
            still = still @ (np.eye(3) if move is None else move)
        grey = now
        view = crop(image, centre, size)
        found = finder.detect(mp.Image(image_format=mp.ImageFormat.SRGB, data=cv2.cvtColor(view, cv2.COLOR_BGR2RGB)))
        best = None
        for flat, solid in zip(found.pose_landmarks, found.pose_world_landmarks):
            spot = np.array([[p.x, p.y] for p in flat]) * size + centre - size / 2
            sure = np.array([p.visibility for p in flat])
            # The same person as in the last frame, or the one in the box.
            off = (np.abs(spot[BODY] - last[BODY]).mean() if last is not None
                   else np.linalg.norm((spot[11:13].mean(0) + spot[23:25].mean(0)) / 2 - centre)) / size
            if best is None or off < best[0]:
                best = off, spot, sure, np.array([[p.x, p.y, p.z] for p in solid])
        if best is not None and best[0] < 0.18:
            _, last, sure, solid = best
            frames.append({"time": time, "flat": last.round(2).tolist(), "sure": sure.round(3).tolist(),
                           "solid": solid.round(4).tolist(), "still": still.round(5).tolist()})
            low, up = last[BODY].min(0), last[BODY].max(0)
            centre = 0.6 * centre + 0.4 * (low + up) / 2
            size = 0.85 * size + 0.15 * max(up - low) * 1.5
            for p, q in LINES:
                cv2.line(image, tuple(map(int, last[p])), tuple(map(int, last[q])),
                         (60, 60, 255) if p % 2 else (255, 200, 0), max(2, int(size / 150)), cv2.LINE_AA)
        else:
            frames.append({"time": time, "flat": None})
        view = crop(image, centre, size)
        cv2.putText(view, f"{time:.2f}", (8, 40), 0, 1.2, (0, 255, 255) if frames[-1]["flat"] else (0, 0, 255), 3)
        views.append(cv2.resize(view, (240, 240)))
    lost = sum(f["flat"] is None for f in frames)
    json.dump({"rate": rate, "frames": frames}, open(a.out, "w"))
    print(f"{Path(a.clip).stem}: {len(frames)} frames, {lost} lost, background lost in {blind}")
    if a.sheet:
        pick = [views[round(i)] for i in np.linspace(0, len(views) - 1, 24)]
        cv2.imwrite(a.sheet, np.vstack([np.hstack(pick[i:i + 8]) for i in (0, 8, 16)]))


if __name__ == "__main__":
    main()
