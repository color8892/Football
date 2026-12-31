"""The same foresight with another reward for the second ball (A199): nothing, once when it is won,
or once when it is won and kept for two seconds. Only the weights of the choice differ."""
import argparse
from pathlib import Path

import torch

BONUS = .25
REWARDS = dict(none=(0., 0.), won=(BONUS, 0.), kept=(0., BONUS))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("model", type=Path, nargs="+")
    for path in p.parse_args().model:
        saved = torch.load(path, weights_only=True, map_location="cpu")
        for name, bonus in REWARDS.items():
            torch.save({**saved, "bonus": bonus}, path.with_name(f"{path.stem}-{name}.pt"))


if __name__ == "__main__":
    main()
