"""Record the live host under fixed commands: the reference for the UE client.

    python tools/record_live.py [--check]

Writes commands and replies to target/ue/live-*.jsonl, and their hashes to
tools/live_baseline.json. Every case runs twice and must repeat exactly.
With --check nothing is written; the hashes must match the stored ones.
"""
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha1, sha256
import json
from pathlib import Path
from subprocess import PIPE, Popen
import sys

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target/ue"
BOOK = ROOT / "tools/live_baseline.json"
AERIAL = ["--aerial-ai", "317", "--square-up"]
# name: seconds, seed, further arguments
CASES = {
    "plain-30": (30, 39, []),
    "aerial-120": (120, 39, AERIAL),
    "wing-20": (20, 24, ["--contact-physics", "--wing-start", "right"]),
    # Tackles, shots, crosses and a save with contact physics, then saves without it.
    "duel-120": (120, 66, AERIAL),
    "saves-120": (120, 71, []),
    # Tackles at a run, which the UE client shows as slides.
    "slides-120": (120, 106, []),
}


def commands(count):
    """Runs, turns, every kick, jumps and a switch, the same on each call."""
    kicks = ["cross", "pass", "shot", "through", "long", "knock"]
    for i in range(count):
        part = i // 45 % 4
        command = {"x": [0.3, 1, -0.6, 0][part], "z": [-1, -0.4, -0.8, 0][part], "sprint": part < 2}
        if i % 60 == 50:
            command |= {"action": kicks[i // 60 % 6], "power": 0.8}
        if i % 60 == 58:
            command["jump"] = True
        if i % 150 == 149:
            command["switch"] = True
        yield json.dumps(command, separators=(",", ":")).encode() + b"\n"


def play(name):
    seconds, seed, extra = CASES[name]
    cli = ROOT / "target/release" / ("football-cli" + (".exe" if sys.platform == "win32" else ""))
    args = [str(cli), "--live", "--match", "11", "--seconds", str(seconds), "--seed", str(seed),
            "--blue", "wide", "--red", "balanced", *extra]
    sent, got = [], []
    with Popen(args, stdin=PIPE, stdout=PIPE) as host:
        for command in commands(seconds * 30):
            got.append(host.stdout.readline())
            state = json.loads(got[-1])
            if "error" in state or state["tick"] != 4 * len(sent):
                raise SystemExit(f"{name}: bad reply {len(sent)}: {got[-1][:200]}")
            host.stdin.write(command)
            host.stdin.flush()
            sent.append(command)
        got.append(host.stdout.readline())
        host.stdin.close()
    if not json.loads(got[-1])["done"]:
        raise SystemExit(f"{name}: the match did not end")
    return args[1:], b"".join(sent), b"".join(got)


def main():
    with ThreadPoolExecutor(6) as pool:
        runs = list(pool.map(play, [n for n in CASES for _ in range(2)]))
    book = {}
    for i, name in enumerate(CASES):
        (args, sent, got), again = runs[2 * i], runs[2 * i + 1]
        if got != again[2]:
            raise SystemExit(f"{name}: two runs differ")
        book[name] = {"args": args, "states": got.count(b"\n"),
                      "commands_sha256": sha256(sent).hexdigest(), "states_sha256": sha256(got).hexdigest(),
                      # Unreal has no portable SHA-256; its tests compare these.
                      "commands_sha1": sha1(sent).hexdigest(), "states_sha1": sha1(got).hexdigest()}
        if "--check" not in sys.argv:
            OUT.mkdir(parents=True, exist_ok=True)
            (OUT / f"live-{name}.in.jsonl").write_bytes(sent)
            (OUT / f"live-{name}.out.jsonl").write_bytes(got)
        print(name, book[name]["states"], "states", book[name]["states_sha256"][:12])
    if "--check" in sys.argv:
        if book != json.loads(BOOK.read_text()):
            raise SystemExit("the host no longer matches tools/live_baseline.json")
        print("matches the baseline")
    else:
        BOOK.write_text(json.dumps(book, indent=1) + "\n", newline="\n")


if __name__ == "__main__":
    main()
