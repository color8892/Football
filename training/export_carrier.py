"""Pack a trained carrier into one file for the game (A205).

    python export_carrier.py CARRIER.pt CARRY.bin

The file holds the size of the features, every option, the margin, the weights
and a checksum. The game refuses it if any of these do not fit.
"""
import argparse
from pathlib import Path

import numpy as np

from carrier import NAMES, Carrier, leads
from export_pair import checksum

MAGIC = b"FBCARRY1"


def pack(model):
    weights = [w.numpy().ravel() for net in model.nets for w in net.state_dict().values()]
    options = np.array([o[:3] for o in leads()[1:]], "<f4").ravel()
    seen = model.nets[0].net[0].in_features - 4
    rest = np.concatenate([options, [model.margin], *weights]).astype("<f4")
    if not np.isfinite(rest).all():
        raise ValueError("the model holds broken numbers")
    body = np.array([seen, len(NAMES), len(model.nets)], "<u4").tobytes() + rest.tobytes()
    return MAGIC + body + checksum(body)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("model", type=Path)
    p.add_argument("out", type=Path)
    args = p.parse_args()
    raw = pack(Carrier(args.model))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(raw)
    print(f"{args.out}: {len(raw)} bytes")


if __name__ == "__main__":
    main()
