"""The live protocol takes a header target, and old inputs play as before."""
from concurrent.futures import ThreadPoolExecutor
import json
import math
import statistics
import subprocess

CLI = ["target/release/football-cli", "--match", "11", "--live", "--composure", "--seconds", "30",
       "--seed", "5"]


def talk(lines, cli=CLI):
    text = "\n".join(map(json.dumps, [*lines, {"quit": True}])) + "\n"
    run = subprocess.run(cli, input=text, capture_output=True, text=True, check=True, timeout=60)
    return run.stdout.splitlines()


def wing(seed):
    return [*CLI[:4], "--aerial-ai", "--seconds", "30", "--seed", str(seed),
            "--wing-start", "right" if seed % 2 else "left"]


def cross(job):
    """First blue header after a cross from the wing: tick, player and angle."""
    seed, aim = job
    lines = [dict(power=.8) for _ in range(120)]
    lines[8]["action"] = "cross"
    for t in range(30, 120, 15):
        lines[t].update(action="shot", aim_x=aim, aim_y=0)
    states = [json.loads(line) for line in talk(lines, wing(seed))]
    for state in states:
        for c in state.get("contacts", []):
            if c["action"] == "header" and c["player"] < 11:
                x, _, z = c["after"]
                return c["tick"], c["player"], math.degrees(math.atan2(x, z * state["attack_z"]))
    return None


def check_live_aim(count=24):
    jobs = [(s, a) for s in range(count) for a in (-1, 1)]
    with ThreadPoolExecutor(4) as pool:
        hits = dict(zip(jobs, pool.map(cross, jobs)))
    pairs = [(hits[s, -1], hits[s, 1]) for s in range(count)]
    # The same player heads the same ball, only the direction differs.
    turned = [r[2] - l[2] for l, r in pairs if l and r and l[:2] == r[:2]]
    assert len(turned) >= count * 2 // 3, len(turned)
    assert statistics.median(turned) > 12, turned
    return len(turned), statistics.median(turned)


def check_live_relay(count=24):
    """J with a centred stick keeps the run and serves the chosen teammate."""
    def cross(seed):
        rows = [{"power": .5} for _ in range(150)]
        rows[8].update(action="cross", power=.8)
        for t in range(30, 120, 15):
            rows[t]["action"] = "pass"
        seen = {}
        for row in talk(rows, wing(seed)):
            for c in json.loads(row).get("contacts", []):
                seen[c["tick"], c["player"], c["action"]] = c
        hits = [seen[k] for k in sorted(seen)]
        for k, c in enumerate(hits):
            if c["action"] == "header" and c["player"] < 11:
                relay = (c["heading"].get("impact") or {}).get("relay")
                return bool(relay), bool(relay and k + 1 < len(hits) and hits[k + 1]["player"] == relay["mate"])
        return False, False

    with ThreadPoolExecutor(4) as pool:
        found = list(pool.map(cross, range(count)))
    meant, served = (sum(x) for x in zip(*found))
    assert meant >= count * 3 // 4 and served >= count // 2, (meant, served)
    return meant, served


def main():
    for line, error in (({"aim_x": 1.5}, "aim must be in [-1,1]"), ({"aim_y": "up"}, "expected number"),
                        ({"aim_z": 0}, "unknown input field"), ({"aim_x": -1, "aim_y": 1}, None)):
        assert json.loads(talk([line])[1]).get("error") == error, line
    # Targets matter for headers released with a shot only.
    old = [{"x": .3, "z": -1, "action": "pass" if t % 40 == 0 else ""} for t in range(400)]
    assert talk(old) == talk([dict(r, aim_x=1, aim_y=-1) for r in old])
    n, angle = check_live_aim()
    meant, served = check_live_relay()
    print(f"HEADER AIM OK: old inputs unchanged, {n} live headers turned by {angle:.0f} degrees, "
          f"{served} of {meant} lay-offs reached the teammate")


if __name__ == "__main__":
    main()
