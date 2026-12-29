"""A115. Two timed manual jumps against a marker in a live 11v11 game.

Use the standard right-wing fixture. Cross, jump and finish all use the live
player input path. The defenders react autonomously to the ball in flight.
"""
import json
import math
from pathlib import Path
from subprocess import PIPE, Popen
from tempfile import TemporaryDirectory
from threading import Timer

if __package__:
    from .accept_a107 import CLI, HZ, STEP, Controller, check
    from .accept_a99 import check_numbers, validate
else:
    from accept_a107 import CLI, HZ, STEP, Controller, check
    from accept_a99 import check_numbers, validate

OUT = Path("target/a115/duels.json")
SECONDS = 8
SEED = 0
FPS = HZ // STEP


def play(path, jump, *, contact=False, power=.9, tuned=False, realism=False, composure=False):
    args = [CLI, "--match", "11", "--seconds", str(SECONDS), "--seed", str(SEED),
            "--live", "--wing-start", "right", "--replay", path]
    if composure:
        args.append("--composure")
    elif realism:
        args.append("--realism-pass")
    elif tuned:
        args.append("--match-tuning")
    elif contact:
        args.append("--contact-physics")
    with Popen(args, stdin=PIPE, stdout=PIPE) as proc:
        guard = Timer(20, proc.kill)
        guard.start()
        try:
            host = Controller(proc, 11, SECONDS)
            for _ in range(10):
                host.step()
            winger = host.state["selected"]
            check(host.state["frame"]["owner"] == winger, "expected wing possession")
            host.step(action="cross", x=-1, power=power)
            for _ in range(6):
                if any(e["kind"] == "cross" for e in host.events):
                    break
                host.step()
            cross = next(e for e in host.events if e["kind"] == "cross")
            check(cross["player"] == winger, "wrong crosser")
            release = host.state["tick"]
            while not host.state["done"]:
                elapsed = (host.state["tick"] - release) // STEP
                if elapsed in (jump, 45):
                    check(host.state["selected"] == cross["target"], "wrong receiver")
                if elapsed == jump:
                    host.step(jump=True)
                elif elapsed == 45:
                    host.step(action="shot", power=1.)
                else:
                    host.step()
            host.finish()
        finally:
            guard.cancel()
            if proc.poll() is None:
                proc.kill()
    game = json.loads(path.read_bytes())
    outcome = game["outcome"]
    check(outcome["events"] == host.events, "stream/replay event mismatch")
    if contact or tuned or realism or composure:
        check(host.contacts == outcome["contacts"], "contact stream/replay mismatch")
        check(host.pursuits == outcome.get("pursuits", []), "rebound stream/replay mismatch")
    else:
        check(not host.contacts and not host.pursuits, "extended packets in compatibility mode")
    check_numbers(game)
    validate(outcome, SECONDS)
    return game, cross, release // STEP


def check_jump(frames, i):
    body = [f["players"][i] for f in frames]
    hips = [a["points"][2] for a in body]
    heights = [p[1] for p in hips]
    check(all(0 < y < 1.65 for y in heights), ("hip height", i))
    speed = max(math.dist(a, b) * FPS for a, b in zip(hips, hips[1:]))
    check(speed < 12, ("hip spike", i, speed))
    peak = max(heights)
    high = heights.index(peak)
    check(peak > 1.15 and peak > max(heights[0], heights[-1]) + .2, ("jump height", i))
    check(any(a["phase"] == "rise" for a in body[:high]), ("no rise", i))
    check(any(a["phase"] == "descend" for a in body[high:]), ("no descent", i))
    # The runner may already be airborne in another stride at the end of
    # the window. Find the first supported landing after the jump apex.
    landing = next((f["tick"] for f in frames[high:]
                    if min(p[1] for p in f["players"][i]["points"][3:5]) < .15
                    and any(d["player"] == i and d["support"] > 0
                            for d in f.get("drives", []))), None)
    check(landing is not None and heights[-1] < 1.05, ("landing", i))
    return dict(player=i, peak_hip_m=peak, landing_tick=landing,
                end_hip_m=heights[-1], max_hip_mps=speed)


def analyze(game, cross, start, jump):
    out = game["outcome"]
    contacts = out["contacts"]
    boot = next(c for c in contacts if c["tick"] == cross["tick"] and c["action"] == "cross")
    check(boot["part"].endswith("boot") and abs(boot["ball"][0]) > 9, "wing contact")
    service = next(s for s in out["open_crosses"] if s["tick"] == boot["tick"])
    check(service["kind"] == "inswing" and service["receiver"] == cross["target"], "service")
    hit, reply = [c for c in contacts if c["tick"] > boot["tick"]][:2]
    for c in (hit, reply):
        check(c["action"] == "header" and c["part"] == "head", c)
        check(c["execution"]["contest"] > 0, "unopposed header")
        check(math.dist(c["before"], c["after"]) > 1, "no change from header")
    check(0 < reply["tick"] - hit["tick"] <= STEP, "missing immediate counter-header")
    check(hit["before"][1] < 0 < boot["after"][1], "wrong arc")
    check(all(math.hypot(*v) < 36 for c in (boot, hit, reply) for v in (c["before"], c["after"])),
          "contact velocity spike")
    end = (reply["tick"] + STEP - 1) // STEP
    check(start + jump < end < start + 2 * FPS, "outside flight")
    frames = game["frames"][start:end + FPS // 2 + 1]
    balls = [f["ball"] for f in frames]
    check(max(p[1] for p in balls) > hit["ball"][1] + 1, "missing loft")
    check(max(math.dist(a, b) * FPS for a, b in zip(balls, balls[1:])) < 36, "ball spike")
    receiver = cross["target"]
    check(frames[jump]["players"][receiver]["phase"] != "rise"
          and frames[jump+1]["players"][receiver]["phase"] == "rise", "ignored jump command")
    # Link the pair on the actual contact frame instead of relying only
    # on game-wide counts, which include unrelated collisions.
    pair = {d["player"]: d["opponent"] for d in game["frames"][end]["drives"]
            if d["state"] == "air"}
    rival = pair[receiver]
    check(rival is not None and rival > 11 and pair.get(rival) == receiver, ("air duel", pair))
    check((hit["player"], reply["player"]) == (receiver, rival), "wrong duel participants")
    air_gap = math.dist(game["frames"][end]["players"][receiver]["points"][2][::2],
                        game["frames"][end]["players"][rival]["points"][2][::2])
    check(.48 <= air_gap < 1.1, ("unphysical horizontal spacing", air_gap))
    bodies = [check_jump(frames[-FPS:], i) for i in (receiver, rival)]
    stats = out["mechanics"]["full"]
    check(stats["aerial_contacts"] > 0 and stats.get("challenge_leaps", 0) > 0
          and stats.get("air_duels", 0) > 0 and stats["contested_jumps"] >= 2,
          "missing airborne impact or defensive jump")
    return dict(seed=SEED, jump_frame=jump, cross_tick=boot["tick"], launch=boot["after"],
                header_tick=hit["tick"], first=hit["player"], before=hit["before"],
                reply_tick=reply["tick"], defender=reply["player"], rebound=reply["after"],
                after=hit["after"], pressure=hit["execution"]["contest"], players=bodies,
                hip_gap_at_header_m=air_gap,
                aerial_contacts=stats["aerial_contacts"], air_duels=stats["air_duels"],
                contested_jumps=stats["contested_jumps"])


def main():
    rows = []
    with TemporaryDirectory() as folder:
        for jump in (35, 36):
            rows.append(analyze(*play(Path(folder) / "match.json", jump), jump))
    a, b = rows
    check(a["launch"] == b["launch"] and a["cross_tick"] == b["cross_tick"], "different service")
    check(math.dist(a["rebound"], b["rebound"]) > .1, "timing did not change rebound")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(rows, allow_nan=False, indent=2) + "\n")
    print("11v11 live duels OK", [(r["header_tick"], r["reply_tick"]) for r in rows], OUT)


if __name__ == "__main__":
    main()
