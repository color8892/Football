"""Follow every practice cross from release to recovery and explain lost first balls.

Works on recorded matches only, so controllers and engine flags are compared
on the same evidence: contacts, events and 30 Hz poses. Nothing here feeds
back into decisions.
"""
import argparse
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import hashlib
import json
from pathlib import Path

import numpy as np

import football_sim
from football_env import BUILT_IN, TEAM

HZ = 120
OBS, MASK = football_sim.SHAPE[1:3]
LEVELS = ("header-3", "header-4")
# Classes are exclusive and checked in this order.
OUTCOMES = ("receiver_goal", "mate_goal", "interrupted", "keeper_first", "marker_first",
            "mate_first", "receiver_saved", "receiver_blocked", "receiver_off_target",
            "receiver_other", "nobody_first")
GLOVES = ("catch", "punch", "parry", "spill", "tip")


def record(seed, start, seconds=20, option=None, model=None, **mode):
    """One replay plus the designated receiver of each release, in order."""
    from cross_bundle import GRID
    from cross_options import PENDING, Approach, releases
    ctrl = None
    choose = None
    if model is not None:
        import torch
        from cross_learner import Selector
        torch.set_num_threads(1)
        choose = Selector([model]).choose
    elif option is not None:
        def choose(x):
            return np.full(len(x), option)
    if choose is not None:
        ctrl = Approach(1, GRID)
    receivers = []
    idle = np.tile(BUILT_IN, (TEAM, 1)).astype(np.float32).tobytes()

    def act(o, m):
        obs = np.frombuffer(o, np.float32).reshape(1, 1, TEAM, OBS)
        fresh = releases(obs)[0]
        if fresh:
            receivers.append(int(obs[0, 0, :, PENDING].argmax()))
        if ctrl is None:
            return idle
        if fresh:
            ctrl.begin(obs, np.array([0]), choose)
        return ctrl.orders(obs, np.frombuffer(m, np.float32).reshape(1, 1, TEAM, MASK)).tobytes()

    text = football_sim.record(act, seconds=seconds, start=start, blue="balanced", red="balanced",
                               seed=seed, **({"composure": True} | mode))
    game = json.loads(text)
    if len(services(game["outcome"]["events"], len(receivers))) != len(receivers):
        raise ValueError("services and observed releases disagree")
    return game, receivers


def services(events, observed):
    """Event indices of releases somebody could react to.

    The whistle for half or full time may sound within one decision of a
    release. Nobody ever sees that ball, so it is not a try.
    """
    drills = [i for i, e in enumerate(events) if e["kind"] == "drill"]
    if len(drills) == observed:
        return drills
    whistle = [e["tick"] for e in events if e["kind"] in ("halftime", "fulltime")]
    return [i for i in drills if not any(0 <= t - events[i]["tick"] <= 12 for t in whistle)
            or events[i]["tick"] in whistle]


def closest(frames, player, begin, end):
    """Smallest head to ball distance, with both interpolated between samples."""
    best = (float("inf"), begin, 0., 0.)
    rows = [f for f in frames if begin <= f["tick"] <= end]
    for a, b in zip(rows, rows[1:]):
        # A restart teleports everybody, never interpolate across it.
        gap = [np.subtract(f["ball"], f["players"][player]["points"][0]) for f in (a, b)]
        step = gap[1] - gap[0]
        u = float(np.clip(-gap[0] @ step / max(step @ step, 1e-9), 0, 1))
        near = gap[0] + step * u
        d = float(np.linalg.norm(near))
        if d < best[0]:
            best = (d, a["tick"] + u * (b["tick"] - a["tick"]),
                    float(np.hypot(near[0], near[2])), float(near[1]))
    return best


def takeoff(frames, player, begin, end):
    """First sampled tick in the air (30 Hz, so up to 4 ticks late)."""
    return next((f["tick"] for f in frames if begin <= f["tick"] <= end
                 and f["players"][player]["phase"] in ("rise", "descend")), None)


def classify(row, first, goal):
    receiver = row["receiver"]
    if goal is not None:
        return "receiver_goal" if goal["player"] == receiver else "mate_goal"
    if row["interrupted"]:
        return "interrupted"
    if first is None:
        return "nobody_first"
    if first["player"] == TEAM:
        return "keeper_first"
    if first["player"] > TEAM:
        return "marker_first"
    if first["player"] != receiver:
        return "mate_first"
    if row["then"] in GLOVES:
        return "receiver_saved"
    if row["then"] == "opponent":
        return "receiver_blocked"
    return "receiver_off_target" if row["shot"] else "receiver_other"


def audit(game, receivers, **labels):
    """One row per service. Times are ticks of the engine, never frame counts."""
    out, frames = game["outcome"], game["frames"]
    order = services(out["events"], len(receivers))
    drills = [i for i, e in enumerate(out["events"]) if e["kind"] == "drill"]
    after = dict(zip(drills, drills[1:]))
    last = frames[-1]["tick"] + 1
    begins = [out["events"][i]["tick"] for i in order]
    ends = [out["events"][after[i]]["tick"] if i in after else last for i in order]
    rows = []
    for k, (begin, end, receiver) in enumerate(zip(begins, ends, receivers, strict=True)):
        # Window excludes the restart tick, which already belongs to the next try.
        # An event that ends a try carries the same tick as the next drill.
        events = out["events"][order[k] + 1:after.get(order[k])]
        contacts = [c for c in out["contacts"] if begin < c["tick"] <= end]
        play = [f for f in frames if begin < f["tick"] < end]
        row = dict(**labels, id=f"{labels.get('start')}:{labels.get('seed')}:{k}",
                   receiver=receiver, release=begin, end=end)
        row["interrupted"] = any(e["kind"] in ("halftime", "fulltime") for e in events)
        first = contacts[0] if contacts else None
        row["first"] = first and dict(player=first["player"], tick=first["tick"],
                                      action=first["action"], part=first["part"])
        goal = next((e for e in events if e["kind"] == "goal" and e["team"] == 0), None)
        # The benchmark counts headed goals. Any other finish is not one.
        scorer = [c for c in contacts if c["player"] < TEAM]
        row["headed"] = bool(goal and scorer and scorer[-1]["action"] == "header")
        # Second thing to happen to the ball after the receiver's own header.
        second = contacts[1] if len(contacts) > 1 else None
        row["then"] = second and (second["action"] if second["player"] == TEAM
                                  else "opponent" if second["player"] > TEAM else "mate")
        own = [c for c in contacts if c["player"] == receiver and c["action"] == "header"]
        row["receiver_header"] = bool(own)
        row["shot"] = bool(first and first["player"] == receiver and first["action"] == "header")
        plan = next((a for a in out.get("aerials", ())
                     if a["player"] == receiver and a["tick"] == begin), None)
        row["planned"] = plan and dict(meet=plan["meet"], choice=plan["choice"])
        stop = first["tick"] if first else end - 1
        # Look a little beyond the first touch to see whether the receiver
        # would have arrived, without following the deflected ball for long.
        d, tick, flat, high = closest(play, receiver, begin, min(stop, end - 1))
        jump = takeoff(play, receiver, begin, stop)
        row.update(head_gap=round(d, 3), head_tick=round(tick, 1), flat_gap=round(flat, 3),
                   high_gap=round(high, 3), jump=jump,
                   jump_lead=None if jump is None else round((tick - jump) / HZ, 3))
        rivals = [j for j in range(TEAM + 1, 2 * TEAM)]
        if play:
            near = min(play, key=lambda f: abs(f["tick"] - tick))
            hip = np.asarray(near["players"][receiver]["points"][2])
            gaps = {j: float(np.linalg.norm((np.asarray(near["players"][j]["points"][2]) - hip)[[0, 2]]))
                    for j in rivals}
            marker = min(gaps, key=gaps.get)
            row["marker"], row["separation"] = marker, round(gaps[marker], 3)
            row["marker_jump"] = takeoff(play, marker, begin, stop)
        calls = [e["kind"] for e in events if e["kind"] in ("foul", "penalty", "free_kick", "offside")]
        row["calls"] = calls
        row["recovery"] = next((e["team"] for e in events if e["kind"] == "second_ball"), None)
        row["outcome"] = classify(row, first, goal)
        # Why the designated player did not get the first touch.
        if row["outcome"] in ("keeper_first", "marker_first", "nobody_first", "mate_first"):
            row["cause"] = ("no_jump" if jump is None and high > .12 else
                            "early_jump" if jump is not None and row["jump_lead"] > .48 else
                            "late_jump" if jump is not None and row["jump_lead"] < .14 and high > .12 else
                            "wrong_place" if flat > .35 else "beaten_in_the_air")
        rows.append(row)
    return rows


def task(args):
    seed, start, kw = args
    label = {k: kw.pop(k) for k in ("policy",) if k in kw}
    game, receivers = record(seed, start, **kw)
    return audit(game, receivers, seed=seed, start=start, **label)


def summarize(rows):
    n = len(rows)
    won = [r for r in rows if r["first"] and r["first"]["player"] == r["receiver"]]
    mean = lambda k: round(float(np.mean([r[k] for r in rows if r.get(k) is not None] or [np.nan])), 3)
    return dict(services=n, goals=sum(r["headed"] for r in rows),
                receiver_goals=sum(r["outcome"] == "receiver_goal" for r in rows),
                receiver_first=len(won),
                marker_first=sum(bool(r["first"]) and r["first"]["player"] > TEAM for r in rows),
                keeper_first=sum(bool(r["first"]) and r["first"]["player"] == TEAM for r in rows),
                called=sum(bool(r["calls"]) for r in rows),
                outcomes=dict(Counter(r["outcome"] for r in rows).most_common()),
                causes=dict(Counter(r["cause"] for r in rows if "cause" in r).most_common()),
                head_gap_m=mean("head_gap"), separation_m=mean("separation"))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("out", type=Path)
    p.add_argument("--seed", type=int, default=7700000)
    p.add_argument("--count", type=int, default=48)
    p.add_argument("--seconds", type=int, default=20)
    p.add_argument("--workers", type=int, default=12)
    p.add_argument("--levels", default=",".join(LEVELS))
    p.add_argument("--option", type=int, default=67)
    p.add_argument("--model", type=Path, help="A187 selector checkpoint, optional")
    p.add_argument("--mode", default="composure")
    args = p.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    mode = {args.mode: True}
    policies = dict(builtin={}, option=dict(option=args.option))
    if args.model:
        policies["model"] = dict(model=args.model)
    report = dict(config={k: str(v) if isinstance(v, Path) else v for k, v in vars(args).items()},
                  extension=hashlib.sha256(Path(football_sim.__file__).read_bytes()).hexdigest(),
                  summary={})
    with ProcessPoolExecutor(args.workers) as pool, (args.out / "services.jsonl").open("w") as f:
        for policy, kw in policies.items():
            for start in args.levels.split(","):
                jobs = [(args.seed + i, start, dict(kw, policy=policy, seconds=args.seconds, **mode))
                        for i in range(args.count)]
                rows = [r for part in pool.map(task, jobs, chunksize=2) for r in part]
                f.writelines(json.dumps(r) + "\n" for r in rows)
                report["summary"][f"{policy}/{start}"] = s = summarize(rows)
                print(policy, start, json.dumps(s), flush=True)
    (args.out / "summary.json").write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
