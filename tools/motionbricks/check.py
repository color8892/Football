"""CPU acceptance using the local run loop. No generated files required."""
import argparse
from copy import deepcopy
import json
from pathlib import Path

import numpy as np

from inbetween import CACHE, inbetween, lengths


def check():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=CACHE.parent / "mocap/loops.json")
    source = json.loads(parser.parse_args().source.read_text())["run"]
    rows = np.array(source["samples"])
    expected = rows[:, :57].reshape(-1, 19, 3)
    start = (len(rows) - 8) // 2
    gap = slice(start, start + 8)
    clip = deepcopy(source)
    inbetween(clip, 8)
    out = np.array(clip["samples"])
    assert np.array_equal(out[:, 57:], rows[:, 57:])
    assert np.array_equal(out[:gap.start], rows[:gap.start])
    assert np.array_equal(out[gap.stop:], rows[gap.stop:])
    pose = out[gap, :57].reshape(-1, 19, 3)
    assert np.isfinite(pose).all() and pose[:, :, 1].min() >= -1e-7
    mean = np.linalg.norm(pose - expected[gap], axis=-1).mean()
    assert 0 < mean < 0.025, mean
    assert np.abs(lengths(pose) - lengths(expected[gap])).max() < 0.010
    # Clearing the missing poses must not affect what the model sees. Keep the
    # diagnostic error measured against the real run loop separate from this.
    erased = deepcopy(source)
    for frame in erased["samples"][gap]:
        frame[:57] = [0.0] * 57
    inbetween(erased, 8, report=False)
    np.testing.assert_allclose(out, erased["samples"], atol=1e-6, rtol=0)
    print("MotionBricks run reconstruction OK")


if __name__ == "__main__":
    check()
