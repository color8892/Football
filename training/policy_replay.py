"""Record paired 11v11 or header replays with the same Rust setup and seed.

    PYTHONPATH=training:target/release python3 training/policy_replay.py \
        --policy target/policy.pt --start header-1 --only 9 --out target/pair

Indices are zero-based. A drill may choose another receiver on each service.
The report separates blue team totals from the players selected by --only.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np
import torch

from football_env import ACTION, BUILT_IN, MASK, OBS, TEAM, football_sim
from train import Policy

HZ = 120
STYLES = ("balanced", "press", "counter", "wide")
STARTS = ("kickoff", "open", "attack", "defend", "header-1",
          "header-2", "header-3", "header-4", "header-dive")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def indices(text):
    players = [int(x) for x in text.split(",")]
    if len(set(players)) != len(players) or not all(0 <= i < TEAM for i in players):
        raise argparse.ArgumentTypeError("use distinct blue player indices 0..10")
    return players


class Controller:
    def __init__(self, seconds, selected, policy=None):
        self.duration = seconds * HZ
        self.selected = selected
        self.policy = policy
        self.ticks = []
        self.initial = None
        self.orders = np.tile(BUILT_IN, (TEAM, 1))
        self.actions = hashlib.sha256()

    @torch.inference_mode()
    def __call__(self, obs, mask):
        o = np.frombuffer(obs, np.float32).reshape(TEAM, OBS)
        m = np.frombuffer(mask, np.float32).reshape(TEAM, MASK)
        require(np.isfinite(o).all() and np.abs(o).max() <= 5, "invalid observation")
        require(np.array_equal(o[:, 10:10+TEAM], np.eye(TEAM)), "player order changed")
        require(np.isin(m, (0, 1)).all() and m[:, 0].all(), "invalid action mask")
        # Env::observe stores the remaining fraction before jump and landing.
        # Dead balls and drill restarts can interrupt the normal 12-tick step.
        left = o[0, -7]
        tick = round((1.0 - float(left)) * self.duration)
        require((o[:, -7] == left).all() and 0 <= tick <= self.duration and
                (not self.ticks or tick > self.ticks[-1]), "invalid observation clock")
        if not self.ticks:
            self.initial = hashlib.sha256(obs + mask).hexdigest()
        self.ticks.append(tick)
        if self.policy is not None:
            players = self.selected
            inputs = (torch.from_numpy(o[players]), torch.from_numpy(m[players]))
            result = self.policy.sample(self.policy.heads(*inputs), calm=True).numpy()
            require(result.shape == (len(players), ACTION) and np.isfinite(result).all(),
                    "invalid policy orders")
            self.orders[players] = result
        data = self.orders.tobytes()
        self.actions.update(data)
        return data


def measure(game, selected):
    """Blue KPIs. Contacts, not intended actions, establish head touches."""
    options = game["options"]
    frames = game["frames"]
    end = options["seconds"] * HZ
    require(options["size"] == TEAM and options["composure"], "incorrect physics or team size")
    require(len(frames) == end // 4 + 1, "incomplete replay")
    for n, frame in enumerate(frames):
        require(frame["tick"] == n * 4 and len(frame["players"]) == 2 * TEAM,
                "invalid frame clock or roster")
        require(len(frame["ball"]) == 3 and all(map(math.isfinite, frame["ball"])), "invalid ball")
    out = game["outcome"]
    contacts = out["contacts"]
    headers = []
    previous = -1
    for c in contacts:
        require(0 <= c["tick"] <= end and previous <= c["tick"] and 0 <= c["fraction"] <= 1
                and 0 <= c["player"] < TEAM * 2, "invalid contact time or player")
        previous = c["tick"]
        for field in ("before", "after", "ball", "center"):
            require(len(c[field]) == 3 and all(map(math.isfinite, c[field])), "invalid contact vector")
        if c["action"] == "header":
            require(c["part"] == "head" and math.dist(c["ball"], c["center"]) < 0.5,
                    "invalid head contact")
            if c["player"] < TEAM:
                headers.append(c)
    events = out["events"]
    require(all(0 <= e["tick"] <= end for e in events), "event outside replay")
    goals = [e for e in events if e["kind"] == "goal"]
    return {
        "goals": sum(e["team"] == 0 for e in goals),
        "conceded": sum(e["team"] == 1 for e in goals),
        "points": out["score"][0], "shots": out["shots"][0],
        "passes": out["passes"][0], "completed": out["completed"][0],
        # The engine voids a drill interrupted at the break. Its earlier
        # contacts remain in the replay, so also count physical starts.
        "drill_starts": sum(e["kind"] == "drill" for e in events),
        "deliveries": out["mechanics"]["deliveries"][0],
        "contacts": sum(c["player"] < TEAM for c in contacts),
        "headers": len(headers),
        "selected_headers": sum(c["player"] in selected for c in headers),
        "selected_contacts": sum(c["player"] in selected for c in contacts),
        "header_exit_mps": (sum(math.hypot(*c["after"]) for c in headers) / len(headers)
                            if headers else None),
    }


def compare(args):
    torch.set_num_threads(1)
    policy = Policy()
    policy.restore(args.policy, "cpu")
    policy.eval()
    require(all(torch.isfinite(w).all() for w in policy.parameters()), "non-finite policy weights")
    setup = dict(start=args.start, seed=args.seed, seconds=args.seconds, blue=args.blue,
                 red=args.red, composure=True, cross_style=args.cross_style)
    report = dict(setup=setup, selected=args.only, physics_hz=HZ, replay_hz=30,
                  policy_sha256=hashlib.sha256(args.policy.read_bytes()).hexdigest())
    args.out.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=args.out) as temp:
        folder = Path(temp)
        for label, actor in (("builtin", None), ("policy", policy)):
            controller = Controller(args.seconds, args.only, actor)
            text = football_sim.record(controller, **setup)
            game = json.loads(text)
            require(controller.ticks, "no live decisions in this episode")
            if actor is None:
                initial = controller.initial
                options = game["options"]
            else:
                require(options == game["options"] and initial == controller.initial,
                        "paired initial conditions differ")
            report[label] = dict(kpi=measure(game, args.only), frames=len(game["frames"]),
                                 decisions=len(controller.ticks), first_tick=controller.ticks[0],
                                 last_tick=controller.ticks[-1], initial_sha256=controller.initial,
                                 orders_sha256=controller.actions.hexdigest(),
                                 selected_header_ticks=[c["tick"] for c in game["outcome"]["contacts"]
                                                        if c["action"] == "header"
                                                        and c["player"] in args.only])
            # Keep Rust's numeric representation for the Godot viewer.
            prefix = json.dumps(dict(title=f"{label} / {args.start}", start=args.start))
            (folder / f"{label}.json").write_text(prefix[:-1] + "," + text[1:], encoding="utf-8")
            del game, text
        baseline = report["builtin"]["kpi"]
        report["policy_minus_builtin"] = {
            key: value - baseline[key] if value is not None and baseline[key] is not None else None
            for key, value in report["policy"]["kpi"].items()
        }
        (folder / "comparison.json").write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
        for filename in ("builtin.json", "policy.json", "comparison.json"):
            (folder / filename).replace(args.out / filename)
    return report


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--policy", type=Path, required=True, help="train.Policy state_dict")
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--start", choices=STARTS, default="kickoff")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--seconds", type=int, default=12)
    ap.add_argument("--only", type=indices, default=list(range(TEAM)),
                    help="comma-separated blue indices, default all eleven")
    ap.add_argument("--blue", choices=STYLES, default="balanced")
    ap.add_argument("--red", choices=STYLES, default="balanced")
    ap.add_argument("--cross-style", choices=("driven", "half", "inswing", "outswing", "lofted"))
    args = ap.parse_args(argv)
    if not 4 <= args.seconds <= 300 or not 0 <= args.seed <= 2**32 - 1:
        ap.error("seconds must be 4..300 and seed must be an unsigned 32-bit integer")
    return compare(args)


if __name__ == "__main__":
    print(json.dumps(main(), indent=2, allow_nan=False))
