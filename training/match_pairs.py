"""Full matches in fixed-seed pairs: headed goals and the balance of play.

Both sides use the same options. Every option meets the same seeds and the
ten official pairings of styles. Intervals resample whole seeds.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import accept_a139 as official  # noqa: E402


def play(job):
    binary, option, seed, blue, red, seconds = job
    mode = ["--composure"] if option == 0 else ["--aerial-ai", str(option)]
    raw = subprocess.check_output([binary, "--match", "11", *mode, "--seconds", str(seconds), "--seed", str(seed),
                                   "--blue", blue, "--red", red])
    row = official.evaluate(json.loads(raw), seconds)
    return option, seed, None if "abandoned" in row else row["stats"]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("options", help="comma separated aerial_ai values, 0 for composure alone; the first is the reference")
    p.add_argument("--seed", type=int, required=True)
    p.add_argument("--count", type=int, default=20, help="seeds, ten matches each")
    p.add_argument("--seconds", type=int, default=5400)
    p.add_argument("--binary", default="target/release/football-cli")
    p.add_argument("--workers", type=int, default=22)
    args = p.parse_args()
    options = [int(x) for x in args.options.split(",")]
    jobs = [(args.binary, o, args.seed + s, b, r, args.seconds)
            for s in range(args.count) for b, r in official.STYLES for o in options]
    with ThreadPoolExecutor(args.workers) as pool:
        rows = list(pool.map(play, jobs))
    # A forfeit drops the whole pairing, for every option.
    grid = [rows[k:k + len(options)] for k in range(0, len(rows), len(options))]
    kept = [g for g in grid if all(r[2] for r in g)]
    keys = sorted(k for k in kept[0][0][2] if all(isinstance(r[2].get(k), (int, float)) for g in kept for r in g))
    seeds = np.array([g[0][1] for g in kept]) - args.seed
    draws = np.random.default_rng(194).integers(args.count, size=(5000, args.count))
    report = dict(seed=args.seed, seeds=args.count, matches=len(kept), dropped=len(grid) - len(kept), options={}, delta={})
    size = np.bincount(seeds, minlength=args.count)
    for j, o in enumerate(options):
        report["options"][o] = {k: sum(g[j][2][k] for g in kept) for k in keys}
        if j:
            report["delta"][o] = {}
            for k in keys:
                d = np.bincount(seeds, [g[j][2][k] - g[0][2][k] for g in kept], args.count)
                boot = d[draws].sum(1) / size[draws].sum(1)
                report["delta"][o][k] = dict(per_match=d.sum() / len(kept), ci95=np.quantile(boot, [.025, .975]).tolist())
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2))
    print(f"{len(kept)} pairings, {report['dropped']} dropped for forfeits")
    for k in keys:
        cells = "  ".join(f"{report['options'][o][k] / len(kept):8.3f}" for o in options)
        ci = "  ".join("{:+.3f} [{:+.3f}, {:+.3f}]".format(d["per_match"], *d["ci95"])
                       for d in (report["delta"][o][k] for o in options[1:]))
        print(f"{k:32} {cells}   {ci}")


if __name__ == "__main__":
    main()
