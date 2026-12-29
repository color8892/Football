"""Assemble two independent exploration grids and verify the returned checkpoints."""
import argparse
import hashlib
import json
from pathlib import Path
import zipfile

import numpy as np

from cross_learner import validate, Selector
from cross_options import OPTIONS, FINE

GRID = np.concatenate([OPTIONS, FINE])


def merge(root):
    rows, reports, intervals = [], [], []
    for folder, grid in (("train", OPTIONS), ("fine", FINE)):
        report = json.loads((root / folder / "sampling.json").read_text())
        with np.load(root / folder / "samples.npz", allow_pickle=False) as z:
            data = z["data"]
            if not np.array_equal(z["options"], grid):
                raise ValueError("collection options changed")
        validate(data, grid)
        if [r["level"] for r in report["levels"]] != [1, 2, 3, 4]:
            raise ValueError("missing drill level")
        size = report["count"] * report["steps"]
        if report["env_steps"] != size * 4:
            raise ValueError("step mismatch")
        for level in report["levels"]:
            sample = data[data[:, -1] == level["level"]]
            if (len(sample) != level["attempts"] or not len(sample) or
                    sample[:, -2].sum() != level["goals"] or level["env_steps"] != size):
                raise ValueError("collection totals disagree")
            low = level["seed"]
            high = low + size + report["count"]
            if any(low < b and high > a for a, b in intervals):
                raise ValueError("overlapping sampling seeds")
            intervals.append([low, high])
        data[:, 15] += len(rows) * len(OPTIONS)
        rows.append(data)
        reports.append(report)
    combined = np.concatenate(rows)
    path = root / "cross.npz"
    with path.open("xb") as file:
        np.savez_compressed(file, data=combined, options=GRID)
    report = dict(sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                  env_steps=sum(r["env_steps"] for r in reports), attempts=len(combined),
                  intervals=intervals, grids=reports)
    (root / "dataset.json").write_text(json.dumps(report, indent=2))
    print(report["env_steps"], "steps", len(combined), "examples", path.stat().st_size, "bytes")


def unpack(root):
    with zipfile.ZipFile(root / "models.zip") as z:
        expected = {"fit.json", "model-187.pt", "model-188.pt", "model-189.pt"}
        if (set(z.namelist()) != expected or len(z.namelist()) != len(expected)
                or sum(a.file_size for a in z.infolist()) > 4000000):
            raise ValueError("unexpected result bundle")
        data = {name: z.read(name) for name in expected}
    report = json.loads(data["fit.json"])
    metadata = json.loads((root / "dataset.json").read_text())
    if (report["sha256"] != hashlib.sha256((root / "cross.npz").read_bytes()).hexdigest()
            or report["sha256"] != metadata["sha256"] or report["rows"] != metadata["attempts"]
            or report["device"] != "cuda" or report["updates"] != 1200
            or [r["seed"] for r in report["runs"]] != [187, 188, 189]):
        raise ValueError("training plan or dataset mismatch")
    for item in report["runs"]:
        if (item["file"] != f"model-{item['seed']}.pt" or
                hashlib.sha256(data[item["file"]]).hexdigest() != item["sha256"]):
            raise ValueError("model hash mismatch")
    dest = root / "colab"
    dest.mkdir()
    for name, buf in data.items():
        (dest / name).write_bytes(buf)
    model = Selector(sorted(dest.glob("*.pt")))
    if not np.array_equal(model.choices[:, :4].numpy(), GRID):
        raise ValueError("mismatched option grid")
    print(report["gpu"], report["seconds"], "seconds", report["rows"], "rows")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("job", choices=["merge", "unpack"])
    p.add_argument("root", type=Path)
    args = p.parse_args()
    {"merge": merge, "unpack": unpack}[args.job](args.root)
