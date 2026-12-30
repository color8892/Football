"""A107. Drive the actual interactive host over JSON lines, with no display."""
from contextlib import contextmanager
from hashlib import sha256
import json
import math
from pathlib import Path
from subprocess import PIPE, Popen
from tempfile import TemporaryDirectory
from threading import Timer

CLI = Path(__file__).resolve().parents[1] / "target/release/football-cli"
HZ = 120
STEP = 4


def check(ok, message):
    if not ok:
        raise AssertionError(message)


class Controller:
    def __init__(self, proc, size, seconds):
        self.proc = proc
        self.size = size
        self.seconds = seconds
        self.digest = sha256()
        self.events = []
        self.contacts = []
        self.pursuits = []
        self.score = [0, 0]
        self.read(0)

    def read(self, tick):
        raw = self.proc.stdout.readline(1024 * 1024)
        check(raw.endswith(b"\n"), f"missing or truncated reply for tick {tick}")
        state = json.loads(raw)
        check("error" not in state, (tick, state.get("error")))
        self.digest.update(raw)
        self.state = state
        frame = state["frame"]
        check(state["tick"] == frame["tick"] == tick, f"unexpected step at {tick}")
        check(state["seconds"] == self.seconds, "duration changed")
        check(state["done"] is (tick == self.seconds * HZ), f"incorrect done at {tick}")
        check(state["pitch"]["n"] == self.size, "wrong pitch")
        check(len(frame["players"]) == self.size * 2, "incomplete players")
        check(all(map(math.isfinite, frame["ball"])), "invalid ball")
        check(0 <= state["selected"] < self.size, "selection outside blue")
        check(math.isclose(math.hypot(*state["ball_rotation"]), 1., abs_tol=1e-5), "invalid rotation")
        owner = frame["owner"]
        if owner is not None and owner < self.size:
            check(owner == state["selected"], (tick, owner, state["selected"]))
        check(state["attack_z"] == (-1 if tick < self.seconds * 60 else 1),
              f"wrong attacking direction at {tick}")
        for key in ("contacts", "pursuits"):
            for hit in state.get(key, []):
                check(tick - STEP < hit["tick"] <= tick, ("stale sample", key, tick))
                getattr(self, key).append(hit)
        for event in state["events"]:
            check(tick - STEP < event["tick"] <= tick, ("stale event", event))
            if event["kind"] == "goal":
                self.score[event["team"]] += event["points"]
            self.events.append(event)
        check(self.score == state["score"], ("score", tick, state["score"]))
        return state

    def send(self, **command):
        self.proc.stdin.write(json.dumps(command).encode() + b"\n")
        self.proc.stdin.flush()

    def step(self, **command):
        self.send(**command)
        return self.read(self.state["tick"] + STEP)

    def reject(self, invalid):
        self.proc.stdin.write(invalid + b"\n")
        self.proc.stdin.flush()
        error = json.loads(self.proc.stdout.readline(1024 * 1024))
        check(error.get("error") and "frame" not in error, ("not rejected", invalid))

    def finish(self):
        # Keep stdin open at full time. A host awaiting an extra command fails.
        check(self.proc.wait(timeout=5) == 0, "host failed")
        check(not self.proc.stdout.read(), "unexpected trailing output")


@contextmanager
def session(size=11, seconds=30, replay=None, seed=24):
    args = [CLI, "--match", str(size), "--seconds", str(seconds), "--seed", str(seed), "--live"]
    if replay:
        args += ["--replay", replay]
    with Popen(args, stdin=PIPE, stdout=PIPE) as proc:
        # Even a host which forgets to flush its first state must fail quickly.
        guard = Timer(20, proc.kill)
        guard.start()
        try:
            host = Controller(proc, size, seconds)
            yield host
            if proc.poll() is None:
                if not host.state["done"]:
                    host.send(quit=True)
                host.finish()
        finally:
            guard.cancel()
            if proc.poll() is None:
                proc.kill()


def play(size, seconds, replay=None, reference=None):
    with session(size, seconds, replay) as host:
        if not replay:
            for invalid in (b"{", b"[]", b'{"x":"bad"}', b'{"action":"teleport"}',
                            b'{"sprint":1}', b'{"power":1.1}', b'{"x":-2}', b'{"typo":1}'):
                host.reject(invalid)
        for step in range(30 * seconds + 1):
            state = host.state
            if reference:
                check(state["frame"] == reference["frames"][step], ("replay frame", step))
            if state["done"]:
                break
            if step % 90 == 0:
                host.step()
            else:
                host.step(x=.4 if step % 120 < 60 else -.4, z=state["attack_z"],
                          sprint=step % 60 < 30, jump=step % 91 == 30, switch=step % 127 == 60,
                          action="pass" if step % 45 == 12 else "", power=.7)
        host.finish()
        for kind, tick in [("kickoff", 0), ("halftime", seconds*60), ("fulltime", seconds*120)]:
            check(any(e["tick"] == tick and e["kind"] == kind for e in host.events), (kind, tick))
        if reference:
            check(host.events == reference["outcome"]["events"], "stream/replay events diverged")
            check(host.score == reference["outcome"]["score"], "stream/replay score diverged")
        return host.digest.digest()


def replay_parity(path):
    initial = play(11, 30, replay=path)
    game = json.loads(path.read_bytes())
    check(game["options"]["size"] == 11 and game["options"]["seconds"] == 30, "replay options")
    check(all(game["options"][key] for key in ("calibrated", "realistic_physics",
                                              "full_physics", "active_body")), "physics modes")
    check(len(game["frames"]) == 901, "replay frame count")
    check(initial == play(11, 30, reference=game), "non-repeatable state stream")
    print("11v11 OK 901 states, identical replay, events, scores and seed after invalid inputs")


def player(state, index):
    return state["frame"]["players"][index]


def selection_on_receive(size, **command):
    # In particular, a switch requested just before possession changes must
    # not leave the previous player highlighted on the new carrier's frame.
    with session(size) as host:
        touched = set()
        while not host.state["done"]:
            state = host.step(**command)
            owner = state["frame"]["owner"]
            if owner is not None and owner < size:
                touched.add(owner)  # Controller.read already checked the selection.
        check(touched, ("no blue possession in switching drill", size))
        host.finish()


def switch_run(x, z, sprint, second_half=False):
    with session(seconds=8) as host:
        # Let the centre kick take place, then switch away from the receiver.
        for _ in range(17 + 120 * second_half):
            host.step()
        original = host.state["selected"]
        switched = host.step(switch=True)
        selected = switched["selected"]
        check(original != selected, ("switch", original))
        start = player(switched, selected)["points"][2]
        for _ in range(16):
            state = host.step(x=x, z=z, sprint=sprint)
            check(state["selected"] == selected, ("lost selection", state["tick"]))
        end = player(state, selected)["points"][2]
        travel = (end[0]-start[0])*x + (end[2]-start[2])*z
        host.send(quit=True)
        host.finish()
        check(travel > .25, ("world direction", x, z, travel))
        return travel


def kick(host, action, power):
    # Wait for genuine open-play possession so the AI restart does not count.
    for _ in range(400):
        state = host.step()
        i = state["selected"]
        if i and state["frame"]["owner"] == i:
            break
    else:
        raise AssertionError("no playable blue possession")
    tick = state["tick"]
    for step in range(30):
        state = host.step(action=action, power=power, z=-1) if step == 0 else host.step()
        for key in ("contacts", "pursuits"):
            for hit in state.get(key, []):
                check(tick - STEP < hit["tick"] <= tick, ("stale sample", key, tick))
                getattr(self, key).append(hit)
        for event in state["events"]:
            if event["player"] == i and event["kind"] == action:
                return event
    raise AssertionError((action, tick, i, [e["kind"] for e in host.events]))


def shot_distance(power):
    with session() as host:
        event = kick(host, "shot", power)
        for _ in range(4):
            state = host.step()
        distance = math.dist(event["ball"], state["frame"]["ball"])
        host.proc.stdin.close()
        host.finish()
        return distance


def aerial(jump):
    with session() as host:
        kick(host, "long", 1)
        for _ in range(80):
            state = host.step()
            i = state["selected"]
            ball = state["frame"]["ball"]
            hip = player(state, i)["points"][2]
            if (i and state["frame"]["owner"] is None and ball[1] > 1.2
                    and math.dist(hip[::2], ball[::2]) < 7.8):
                break
        else:
            raise AssertionError("no reachable high ball")
        phases = []
        heights = []
        for step in range(22):
            state = host.step(jump=jump and step == 0)
            actor = player(state, i)
            phases.append(actor["phase"])
            heights.append(actor["points"][2][1])
        if jump:
            check("rise" in phases and "descend" in phases, ("jump", phases))
            check(heights[-1] < max(heights) - .2, ("landing", heights))
        return heights


def meet_cross(jump_at, power):
    # Same ball from the wing. Change only the take-off time or the finish.
    with session(seed=39) as host:
        cross = kick(host, "cross", .7)
        check(abs(cross["ball"][0]) > 9, "service did not originate out wide")
        receiver = cross["target"]
        peak = 0.
        for n in range(65):
            if n in (43, jump_at):
                check(host.state["selected"] == receiver, "lost target during service")
            state = host.step(action="shot" if n == 43 else "", jump=n == jump_at, power=power)
            peak = max(peak, state["frame"]["ball"][1])
            if n == jump_at:
                check(player(state, receiver)["phase"] == "rise", "jump never started")
            if state["events"]:
                contact = state["events"][0]
                check(n >= jump_at and peak > 3 and contact["player"] == receiver, contact)
                for _ in range(4):
                    state = host.step()
                return contact, state["frame"]["ball"]
        raise AssertionError("missing contact after cross")


def main():
    with TemporaryDirectory() as folder:
        replay_parity(Path(folder) / "live.json")
        partial = Path(folder) / "interrupted.json"
        with session(replay=partial) as host:
            host.step()
            host.send(quit=True)
            host.finish()
        check(not partial.exists(), "interrupted match exported an incomplete replay")
    play(7, 8)
    print("7v7 OK halftime and fulltime")
    selection_on_receive(7, x=-1, sprint=True)
    selection_on_receive(11, switch=True)
    jog = switch_run(1, 0, False)
    sprint = switch_run(1, 0, True)
    check(sprint > jog, ("sprint", sprint, jog))
    for x, z in [(-1, 0), (0, -1), (0, 1)]:
        switch_run(x, z, False)
    switch_run(1, 0, False, second_half=True)
    switch_run(0, 1, False, second_half=True)
    print("Switch OK four world directions, both halves, sprint and quit")
    for action in ("pass", "through", "cross", "knock"):
        with session() as host:
            kick(host, action, .7)
    soft, hard = shot_distance(.2), shot_distance(1.)
    check(hard > soft + .25, ("charge", hard, soft))
    print(f"Kicks OK pass, through, cross, knock, shot distances {soft:.2f}/{hard:.2f} m, EOF")
    idle, jump = aerial(False), aerial(True)
    check(max(a-b for a, b in zip(jump, idle)) > .08, "jump ignored")
    print("Aerial OK long pass, manual rise, descent and landing")
    hard, after = meet_cross(48, 1.)
    soft, eased = meet_cross(48, .1)
    # The run to the ball stays built in since A193, so only a clearly early
    # jump still misses the forehead.
    off, _ = meet_cross(41, 1.)
    check(hard["kind"] == soft["kind"] == "header" and off["kind"] == "block", (hard, soft, off))
    check(math.dist(after, eased) > .35, "heading power ignored")
    print(f"Cross OK manual header, mistimed block, power separates paths by {math.dist(after, eased):.2f} m")


if __name__ == "__main__":
    main()
