"""Pack a trained winger and runner into one file for live play (A202).

    python export_pair.py WINGER.pt RECEIVER.pt PAIR.bin

The file holds the size of the features, every option in its order, the margin,
the weights and a checksum. The game refuses it if any of these do not fit.
"""
import argparse
import hashlib
import json
from pathlib import Path

import numpy as np

from fit_winger import Receiver, Winger

MAGIC = b"FBPAIR01"
LAYERS = 5


def checksum(raw):
    h = 0xCBF29CE484222325
    for b in raw:
        h = (h ^ b) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return h.to_bytes(8, "little")


def part(model):
    shape, options = model.kind
    heads = 0
    numbers = []
    for net in model.nets:
        weights = list(net.state_dict().values())
        if len(weights) != 2 * LAYERS:
            raise ValueError("unknown network")
        heads = weights[-1].numel()
        numbers += [w.numpy().ravel() for w in weights]
    options = np.array(options, "<f4")
    head = np.array([*shape[:2], heads, len(model.nets), options.size], "<u4")
    rest = np.concatenate([options.ravel(), [model.margin, *model.bonus], *numbers]).astype("<f4")
    if not np.isfinite(rest).all():
        raise ValueError("the model holds broken numbers")
    return head.tobytes() + rest.tobytes()


def pack(winger, receiver):
    body = part(winger) + part(receiver)
    return MAGIC + body + checksum(body)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("winger", type=Path)
    p.add_argument("receiver", type=Path)
    p.add_argument("out", type=Path)
    args = p.parse_args()
    raw = pack(Winger(args.winger), Receiver(args.receiver))
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(raw)
    sums = {k: hashlib.sha256(b).hexdigest() for k, b in
            dict(winger=args.winger.read_bytes(), receiver=args.receiver.read_bytes(), pair=raw).items()}
    args.out.with_suffix(".json").write_text(json.dumps(sums, indent=2))
    print(f"{args.out}: {len(raw)} bytes", sums["pair"][:12])


if __name__ == "__main__":
    main()
