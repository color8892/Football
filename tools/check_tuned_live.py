"""A131. Preserve manual crosses, jump timing, and the live telemetry contract."""
import argparse
from math import dist
from pathlib import Path
from tempfile import TemporaryDirectory

from accept_a107 import check
from check_live_duels import analyze, play


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--realism-pass", action="store_true")
    parser.add_argument("--composure", action="store_true")
    args = parser.parse_args()
    realism = args.realism_pass or args.composure
    label = "A155" if args.composure else "A139" if realism else "A131"
    out = Path("target") / label.lower()
    out.mkdir(exist_ok=True, parents=True)
    with TemporaryDirectory() as folder:
        reference, _, _ = play(Path(folder) / "reference.json", 37, contact=True, power=.82)
        baseline = reference["outcome"]["open_crosses"][0]
    rows = []
    for jump in (37, 39):
        game, cross, start = play(out / f"duel-{jump}.json", jump, tuned=not realism, realism=realism,
                                  composure=args.composure, power=.82)
        check(game["options"]["match_tuning"] and game["options"]["contact_physics"],
              "missing tuned replay settings")
        check(game["options"].get("realism_pass", False) == realism, "wrong mode")
        check(game["options"].get("composure", False) == args.composure, "wrong composure mode")
        service = game["outcome"]["open_crosses"][0]
        for key in ("tick", "kind", "velocity", "spin"):
            check(service[key] == baseline[key], ("manual cross changed", key))
        rows.append(analyze(game, cross, start, jump))
    delta = dist(rows[0]["rebound"], rows[1]["rebound"])
    check(delta > .1, "jump timing had no effect")
    print(label, "manual crosses OK, post-duel velocity difference", round(delta, 3), "m/s")


if __name__ == "__main__":
    main()
