"""Failure replays for levels 3 and 4: the same seed under A155 and A191.

Selects the first service per level in which the A155 receiver heads the ball
into the marker standing behind it, then records that match under both modes.
"""
import argparse
import json
from pathlib import Path

from service_audit import LEVELS, audit, record

CASES = {"a155": 0, "a191": 61}


def find(level, seed, limit):
    for s in range(seed, seed + limit):
        game, receivers = record(s, level, aerial_ai=0)
        for row in audit(game, receivers, seed=s, start=level):
            if row["outcome"] == "receiver_blocked" and row["id"].endswith(":0"):
                return s
    raise ValueError("no such failure in these seeds")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--seed", type=int, default=8400000)
    p.add_argument("--limit", type=int, default=50)
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    report = {}
    for level in LEVELS:
        seed = find(level, args.seed, args.limit)
        for name, ai in CASES.items():
            game, receivers = record(seed, level, aerial_ai=ai)
            rows = audit(game, receivers, seed=seed, start=level)
            first = rows[0]
            contacts = [dict(tick=c["tick"], player=c["player"], action=c["action"], part=c["part"])
                        for c in game["outcome"]["contacts"] if c["tick"] <= first["end"]]
            report[f"{level}/{name}"] = dict(seed=seed, first=first, contacts=contacts,
                                             read=(game["outcome"].get("services") or [None])[0])
            (args.out / f"{level}-{name}.json").write_text(
                json.dumps(dict(title=f"{name.upper()} / {level} / {seed}", start=level, **game)))
    (args.out / "cases.json").write_text(json.dumps(report, indent=2))
    for name, r in report.items():
        f = r["first"]
        print(name, r["seed"], "receiver", f["receiver"], f["outcome"], f["planned"], "jump", f["jump"],
              [(c["tick"], c["player"], c["action"]) for c in r["contacts"]])


if __name__ == "__main__":
    main()
