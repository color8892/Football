"""Regenerate the contested header or low diving header with the built-in teams."""
import argparse
from pathlib import Path

import numpy as np
from football_env import BUILT_IN, TEAM, football_sim

parser = argparse.ArgumentParser(description=__doc__)
mode = parser.add_mutually_exclusive_group()
mode.add_argument("--dive", action="store_true")
mode.add_argument("--landing", type=int, choices=(16, 188))
args = parser.parse_args()
filename, seed = ("a35/dive.json", 3) if args.dive else (
    (f"a59/header{args.landing}.json", args.landing) if args.landing else ("a34/headers.json", 5)
)
orders = np.tile(BUILT_IN, (TEAM, 1)).tobytes()
path = Path(__file__).resolve().parents[1] / "target" / filename
path.parent.mkdir(parents=True, exist_ok=True)
path.write_text(football_sim.record(lambda *_: orders, seconds=12, start="header-dive" if args.dive else "header-4",
                                    blue="balanced", red="balanced", seed=seed))
