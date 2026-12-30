"""A195. Lay-offs with the head, tried on every teammate at every cross.

Each try starts from the delivery of a real match, so the runner can still
choose the stance. The outcome is read from the contacts that follow. Goals
of the header itself, balls that reach the teammate, and goals of the
teammate are counted apart.
"""
import argparse
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from functools import partial
import json
from pathlib import Path
import sys

import numpy as np

import football_sim

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tools"))
from accept_a139 import STYLES  # noqa: E402

SHOTS = ("shot", "header", "volley")
FIELDS = ("tries", "headed", "own_goal", "received", "side", "cut_out", "kept", "mate_shot", "mate_goal", "other_goal")


def events(job, option=317, seconds=5400):
    seed, blue, red, start = job
    text = football_sim.header_branches([None], seconds=seconds, blue=blue, red=red, seed=seed, aerial_ai=option,
                                        start=start, follow=5., mates=True)
    return [dict(e, seed=seed) for e in json.loads(text)]


def lane(event, mate):
    """Closest an opponent stands to the line of the lay-off, and to its end (m)."""
    at = lambda p, t=0.: np.array([p["pos"][0] + t * p["vel"][0], p["pos"][2] + t * p["vel"][2]])
    p, q = at(event["ball"], event["meet_s"]), at(event["players"][mate], min(event["meet_s"] + .6, .9))
    gap = q - p
    length = max(np.linalg.norm(gap), .1)
    rivals = event["players"][12:] if event["player"] < 11 else event["players"][1:11]
    r = np.array([at(x, .3) for x in rivals])
    along = (r - p) @ gap / length
    aside = np.linalg.norm(r - p - np.outer(along, gap / length), axis=1)
    between = (along > .5) & (along < length - .3)
    return aside[between].min(initial=9.), np.linalg.norm(r - q, axis=1).min()


def situation(event, branch):
    if branch.get("mate") is None:
        return "no teammate"
    aside, room = lane(event, branch["mate"][0])
    return "lane closed" if aside < .7 else "free teammate" if aside > 1.1 and room > 2 else "contested"


def outcome(event, branch):
    """What became of one header, as counts."""
    out = Counter(tries=1)
    h = branch["header"]
    if h is None:
        return out
    chain, team = branch["chain"], h["player"] // 11
    out.update(headed=1, kept=bool(branch["kept"]) or branch["goal"])
    if chain:
        first = chain[0][1]
        out["side"] = first // 11 == team
        out["cut_out"] = first // 11 != team
        if branch.get("mate") and first == branch["mate"][0] != h["player"]:
            out["received"] = 1
            # The teammate's own play, until somebody else has the ball.
            own = []
            for _, player, action in chain:
                if player != first:
                    break
                own.append(action)
            shot = any(a in SHOTS for a in own)
            out["mate_shot"] = shot
            # A save or a post on the way still makes it the teammate's goal.
            out["mate_goal"] = shot and branch["goal"]
    if branch["goal"] and not out["mate_goal"]:
        out["own_goal" if not chain else "other_goal"] = 1
    return out


def summary(found):
    rows = {}
    for e in found:
        first = e["branches"][0]
        if first["header"] is None:
            continue
        rows.setdefault("usual plan", Counter()).update(outcome(e, first))
        if len(e["branches"]) == 1:
            rows.setdefault("no teammate", Counter()).update(outcome(e, first))
        for b in e["branches"][1:]:
            for name in (situation(e, b), f"height {b['mate'][1]:.1f} m"):
                rows.setdefault(name, Counter()).update(outcome(e, b))
    return {k: {f: int(v[f]) for f in FIELDS} for k, v in rows.items()}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--seed", type=int, default=20800)
    p.add_argument("--count", type=int, default=4, help="seeds, ten matches each")
    p.add_argument("--aerial-ai", type=int, default=317)
    p.add_argument("--workers", type=int, default=20)
    args = p.parse_args()
    jobs = [(args.seed + s, b, r, None) for s in range(args.count) for b, r in STYLES]
    with ProcessPoolExecutor(args.workers) as pool:
        found = [e for g in pool.map(partial(events, option=args.aerial_ai), jobs) for e in g]
    rows = summary(found)
    for name, r in rows.items():
        n = max(r["headed"], 1)
        print(f"{name:14} tries {r['tries']:5}  headed {r['headed']:5}  received {100 * r['received'] / n:5.1f}%"
              f"  cut out {100 * r['cut_out'] / n:5.1f}%  kept {100 * r['kept'] / n:5.1f}%  mate shot {r['mate_shot']:4}"
              f"  goals: header {r['own_goal']}, teammate {r['mate_goal']}, later {r['other_goal']}")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(dict(seed=args.seed, seeds=args.count, aerial_ai=args.aerial_ai, rows=rows), indent=2))


if __name__ == "__main__":
    main()
