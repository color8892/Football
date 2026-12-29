"""Make finite 60 Hz transitions between football loops without network access."""
import argparse
import json
from pathlib import Path

import numpy as np

from inbetween import CACHE, constrain, generate, lengths

# Six MotionBricks tokens yield 17 intervals at 30 Hz. Leave over a second
# beyond the join for the motion matcher's look-ahead.
START, END, LAST = 42, 76, 146
PAIRS = [
    ("jog forward", "run"),
    ("run", "jog forward"),
    ("run", "jog forward diagonal"),
    ("run", "jog forward diagonal (2)"),
    ("jog strafe left", "jog forward"),
    ("jog strafe right", "jog forward"),
]


def loop(clip, offset=0):
    raw = np.asarray(clip["samples"], dtype=float)
    n = len(raw) - 1
    if (raw.shape != (n + 1, 59) or n < 8 or abs(60 * clip["duration"] - n) > 1e-4
            or not np.isfinite(raw).all() or not clip.get("loop", True)):
        raise ValueError("expected a finite 60 Hz gait cycle with 19 joints and a track")
    laps, index = np.divmod(np.arange(LAST + 1) + offset, n)
    path = raw[index, 57:] + laps[:, None] * (raw[-1, 57:] - raw[0, 57:])
    return raw[index, :57].reshape(-1, 19, 3), path


def align(first, second):
    # Match the phase over the bridge, not just a single coincidental pose.
    a, xa = loop(first)
    interior = slice(START, END + 1)
    legs = [12, 13, 14, 16, 17, 18]

    def cost(offset):
        b, _ = loop(second, offset)
        return np.square(a[interior, legs] - b[interior, legs]).sum()

    phase = min(range(len(second["samples"]) - 1), key=cost)
    b, xb = loop(second, phase)
    t = np.clip((np.arange(LAST + 1) - START) / (END - START), 0., 1.)
    u = (t * t * (3 - 2 * t))[:, None]
    # Integrate blended velocities so the second path starts at the correct
    # location. The network never owns horizontal world displacement.
    v = (u[1:] + u[:-1]) / 2
    velocity = (1 - v) * np.diff(xa, axis=0) + v * np.diff(xb, axis=0)
    track = np.vstack([np.zeros(2), np.cumsum(velocity, axis=0)])
    return a, b, u, track


def transition(first, second, use_model, check):
    a, b, u, track = align(first, second)
    span = slice(START + 1, END)
    out = a.copy()
    out[END:] = b[END:]
    size = ((1 - u) * lengths(a) + u * lengths(b))[span]
    raw = ((1 - u[..., None]) * a + u[..., None] * b)[span]
    baseline = constrain(raw.copy(), size)
    if use_model:
        from scipy.interpolate import CubicSpline

        anchors = np.r_[START-6:START+1:2, END:END+7:2]
        generated = generate(out[anchors], track[anchors])
        predicted = CubicSpline(np.arange(START, END + 1, 2), generated)(np.arange(START + 1, END))
        # Preserve edge slopes, dampen differences in body proportions and
        # leave the planar root at the stadium simulation's origin.
        weight = (2 * u[span] * (1 - u[span]))[..., None]
        out[span] = constrain(raw + weight * (predicted - raw), size)
    else:
        out[span] = baseline
    if not np.isfinite(out).all():
        raise ValueError("non-finite transition")
    if check:
        np.testing.assert_array_equal(out[:START + 1], a[:START + 1])
        np.testing.assert_array_equal(out[END:], b[END:])
        change = np.linalg.norm(out[span] - baseline, axis=-1).mean()
        bone = np.abs(lengths(out[span]) - size).max()
        step = np.linalg.norm(np.diff(out[START:END + 1], axis=0), axis=-1).max()
        print(f"vs blend {change*1000:.2f} mm, bone error {bone*1000:.3f} mm, "
              f"max local step {step:.3f} m")
        if (use_model and change < 1e-4) or change > 0.12 or bone > 0.005 or step > 0.25:
            raise ValueError("transition exceeded pose limits or missed model contribution")
        if out[span, :, 1].min() < -1e-7:
            raise ValueError("transition below ground")
    return {"loop": False, "duration": LAST / 60,
            "samples": np.column_stack([out.reshape(-1, 57), track]).tolist()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=CACHE / "loops.json")
    parser.add_argument("--output", type=Path, default=CACHE / "transitions.json")
    parser.add_argument("--check", action="store_true")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--fallback", action="store_true", help="phase-aligned blend only")
    mode.add_argument("--require-model", action="store_true", help="fail if the model is absent")
    args = parser.parse_args()
    if args.output.resolve() == args.source.resolve():
        parser.error("keep the source library intact")
    library = json.loads(args.source.read_text())
    use_model = False
    if not args.fallback:
        try:
            for name in ("skeleton.usd", "soma_n1.json", "mmm_v6_soma_fp32.onnx"):
                if not (CACHE / name).is_file():
                    raise FileNotFoundError(name)
            from inbetween import model
            import scipy.interpolate
            model()
            use_model = True
        except (FileNotFoundError, ImportError) as error:
            if args.require_model:
                parser.error(str(error))
            print("Missing local MotionBricks assets or packages:", error)
    method = "MotionBricks" if use_model else "Phase blend"
    for source, target in PAIRS:
        name = f"{method} {source} to {target}"
        print(name)
        library[name] = transition(library[source], library[target], use_model, args.check)
    args.output.write_text(json.dumps(library, separators=(",", ":"), allow_nan=False))
    print(f"{len(PAIRS)} finite {method} transitions in {args.output}")


if __name__ == "__main__":
    main()
