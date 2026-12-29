"""A114. Measure dribbling from an actual --live kickoff.

python3 tools/accept_a115.py
python3 tools/accept_a115.py --baseline target/a115/a107-cli

A hip is actor point 2, projected onto the pitch. Follow the original carrier
even if selection changes. Distances use world X/Z, with forward here meaning
the initial stick direction (-X). Each sample is separated by four 120 Hz ticks.
"""
import argparse
import json
import math
from pathlib import Path
from unittest.mock import patch

if __package__:
    from . import accept_a107 as live
else:
    import accept_a107 as live

ROOT = live.CLI.parents[2]
FPS = live.HZ // live.STEP
CHANGE = FPS
END = CHANGE + 36
SPRINT = dict(x=-1, sprint=True)
JOG = dict(x=-1)
TURN = dict(z=-1, sprint=True)
# Branch at one second, holding the stick constant within each phase.
CASES = {
    "slow": (dict(x=-.3), dict(x=-.3)),
    "jog": (JOG, JOG),
    "sprint": (SPRINT, SPRINT),
    "stop": (SPRINT, {}),
    "turn": (SPRINT, TURN),
    "reverse": (SPRINT, dict(x=1, sprint=True)),
    "accelerate": (JOG, SPRINT),
    "accelerate_turn": (JOG, TURN),
}
MATCHES = [(11, 0), (11, 24), (7, 0)]


def trial(size, seed, first, second):
    with live.session(size=size, seed=seed, seconds=30) as host:
        for _ in range(12 * FPS):
            state = host.step()
            carrier = state["selected"]
            if carrier and state["frame"]["owner"] == carrier:
                break
        else:
            raise AssertionError((size, seed, "no outfield possession"))
        for _ in range(3):  # allow at least 12 physics steps after reception
            state = host.step()
            live.check(state["frame"]["owner"] == carrier, "lost control during reception")
        start = state["tick"]
        rows = []
        for index in range(END + 1):
            if index:
                state = host.step(**(first if index <= CHANGE else second))
            frame = state["frame"]
            hip = live.player(state, carrier)["points"][2][::2]
            ball = frame["ball"][::2]
            nearest = min(math.dist(hip, rival["points"][2][::2])
                          for rival in frame["players"][size:])
            live.check(all(map(math.isfinite, [*hip, *ball, nearest])), (start, index))
            rows.append(dict(hip=hip, ball=ball, owner=frame["owner"],
                             selected=state["selected"], nearest_rival_m=nearest))
    return start, carrier, rows


def metrics(rows, carrier):
    """Compare responses over the same 1.2 s after the switch in every case."""
    window = rows[CHANGE:]
    lost = next((i for i, row in enumerate(rows) if row["owner"] != carrier), None)
    stats = dict(first_loss_frame=lost,
                 controlled_frames=sum(r["owner"] == carrier for r in rows),
                 min_rival_m=min(r["nearest_rival_m"] for r in rows),
                 max_gap_m=max(math.dist(r["hip"], r["ball"]) for r in rows))
    for part in ("hip", "ball"):
        path = [r[part] for r in window]
        stats[part] = dict(
            entry_speed_mps=math.dist(rows[CHANGE - 3][part], path[0]) * FPS / 3,
            coast_100ms_m=path[0][0] - path[3][0],
            forward_m=path[0][0] - path[-1][0],
            turn_m=path[0][1] - path[-1][1],
            exit_speed_mps=math.dist(path[-4], path[-1]) * FPS / 3,
            peak_step_m=max(math.dist(a[part], b[part]) for a, b in zip(rows, rows[1:])),
        )
    return stats


def run(size, seed):
    cases = {}
    prefixes = {}
    for name, commands in CASES.items():
        tick, player, rows = trial(size, seed, *commands)
        if not cases:
            initial = (tick, player, rows[0])
        live.check((tick, player, rows[0]) == initial, (name, "reception changed"))
        prefix = rows[:CHANGE+1]
        key = tuple(sorted(commands[0].items()))
        live.check(prefixes.setdefault(key, prefix) == prefix, (name, "diverged before input change"))
        cases[name] = dict(metrics=metrics(rows, player), trajectory=rows)
    return dict(size=size, seed=seed, tick=tick, player=player, cases=cases)


def validate(match):
    size, seed = match["size"], match["seed"]
    cases = {name: row["metrics"] for name, row in match["cases"].items()}

    def require(ok, reason):
        live.check(ok, (size, seed, reason))

    for name, row in cases.items():
        lost = row["first_loss_frame"]
        require(lost is None or lost > CHANGE, (name, "no initial carry", lost))
        if size == 11 or name not in ("turn", "stop", "reverse"):
            require(lost is None, (name, "lost control", lost))
        require(row["hip"]["peak_step_m"] < .4, (name, "hip discontinuity"))
        require(row["ball"]["peak_step_m"] < 1.25, (name, "ball discontinuity"))
    if size == 7:
        # The last push has already left the boot. For 100 ms the same ball
        # should keep rolling while the runner starts to react to the stick.
        paths = {k: match["cases"][k]["trajectory"] for k in ("sprint", "stop", "turn", "reverse")}
        start = paths["sprint"][CHANGE]
        require(start["hip"][0] - start["ball"][0] > .5, "missing long touch")
        for name in ("stop", "turn", "reverse"):
            point = paths[name][CHANGE + 3]
            require(math.dist(point["ball"], paths["sprint"][CHANGE + 3]["ball"]) < .01,
                    (name, "remote steering before next touch"))
            require(cases[name]["ball"]["coast_100ms_m"] > .4, (name, "lost ball inertia"))
    for part in ("hip", "ball"):
        straight = cases["sprint"][part]["forward_m"]
        jog = cases["jog"][part]["forward_m"]
        require(0 < cases["slow"][part]["forward_m"] < jog < straight,
                (part, "stick amplitude or sprint ignored"))
        boost = cases["accelerate"][part]
        bend = cases["accelerate_turn"][part]
        require(boost["forward_m"] > jog + .3, (part, "acceleration ignored"))
        require(bend["coast_100ms_m"] > .02 and bend["turn_m"] > boost["turn_m"] + .3,
                (part, "missing inertia or steering when accelerating"))
        # 7v7 is a high-speed loose-ball stress case. A turnover may put the
        # original player back under AI control. Don't credit it as steering.
        if size == 11:
            sprint = cases["sprint"][part]
            stop = cases["stop"][part]
            turn = cases["turn"][part]
            reverse = cases["reverse"][part]
            require(stop["coast_100ms_m"] > .02, (part, "instant stop"))
            require(stop["exit_speed_mps"] < sprint["exit_speed_mps"] * .65,
                    (part, "no braking"))
            require(turn["turn_m"] > sprint["turn_m"] + .3, (part, "turn ignored"))
            require(reverse["coast_100ms_m"] > .02, (part, "instant reversal"))
            require(reverse["forward_m"] < sprint["forward_m"] - .5, (part, "no reversal response"))


def measure(path):
    with patch.object(live, "CLI", path):
        results = [run(size, seed) for size, seed in MATCHES]
    for row in results:
        ms = {name: case["metrics"] for name, case in row["cases"].items()}
        print(f'{path.name}: {row["size"]}v{row["size"]} seed={row["seed"]} tick={row["tick"]} '
              f'stop drift={ms["stop"]["hip"]["forward_m"]:.2f}m '
              f'turn ball={ms["turn"]["ball"]["turn_m"]:.2f}m '
              f'stop control={ms["stop"]["controlled_frames"]}/{END+1}')
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", type=Path, default=live.CLI)
    parser.add_argument("--baseline", type=Path, help="also sample an earlier --live binary")
    parser.add_argument("--out", type=Path, default=ROOT / "target/a115/controls.json")
    args = parser.parse_args()
    report = dict(fps=FPS, change_frame=CHANGE, commands=CASES)
    if args.baseline:
        report["baseline"] = measure(args.baseline)
    report["matches"] = measure(args.cli)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, allow_nan=False) + "\n")
    for row in report["matches"]:
        validate(row)
    print(f"A115 OK {len(CASES)*len(MATCHES)} live dribbles, {args.out}")


if __name__ == "__main__":
    main()
