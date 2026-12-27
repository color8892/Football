"""No graphics, no cloud. Exercise the release CLI as a separate process."""
import csv
import json
import math
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / "target/release/football-cli"
OUT = ROOT / "target/a1-matrix.csv"
KINDS = ("standard", "low", "driven", "lofted", "inswing", "outswing")


def simulate(path, args):
    cmd = [CLI, *map(str, args), "--replay", path]
    result = json.loads(subprocess.check_output(cmd))
    data = json.loads(path.read_bytes())
    frames = data["frames"]
    assert data["outcome"] == result and data["hz"] == 120 and len(frames) == 361
    # Independent checks of telemetry against the sampled path and contact kinematics.
    for frame in frames:
        for field in ("ball", "head", "velocity", "omega"):
            assert all(map(math.isfinite, frame[field])), (args, field)
        assert frame["ball"][1] >= 0.075, (args, frame["ball"])
        assert math.dist(frame["ball"], frame["head"]) >= 0.223, (args, frame)
    hit, goal = result["header_tick"], result["goal_tick"]
    impact = result["impact"]
    assert (hit is None) == (impact is None)
    if impact:
        u = impact["time_s"] * 120 - hit + 1
        assert -0.0001 <= u <= 1.0001
        head = [a + u * (b - a) for a, b in zip(frames[hit-1]["head"], frames[hit]["head"])]
        assert abs(math.dist(head, impact["point"]) - 0.115) < 1e-4
        w = impact["head_velocity"]
        vin, vout = impact["incoming"], impact["outgoing"]
        assert abs(0.43 * math.dist(vin, vout) - impact["impulse_ns"]) < 1e-4
        # A moving head can add world-space speed. Test restitution in its frame.
        def normal_speed(v):
            return sum((x-y)*n for x, y, n in zip(v, w, impact["normal"]))
        assert normal_speed(vin) < 0 < normal_speed(vout) < -normal_speed(vin), args
    if goal:
        assert frames[goal-1]["ball"][2] > -8.11 >= frames[goal]["ball"][2]
        x, y, z = result["goal_position"]
        assert abs(x) <= 3.55 and 0 < y <= 2.33 and abs(z + 8.11) < 1e-5
    return result


def main():
    rows = []
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "clip.json"
        for kind in KINDS:
            default = json.loads((ROOT / f"client/godot/{'demo' if kind == 'standard' else kind}.json").read_bytes())
            baseline = default["cross"]["jump_ms"]
            hits = goals = 0
            for delta in range(-150, 151, 25):
                for press in (-15, 0, 15):
                    args = ["--preset", kind, "--jump-ms", baseline+delta, "--press", press]
                    left = simulate(path, args)
                    right = simulate(path, args + ["--right"])
                    for key in ("header_tick", "goal_tick"):
                        assert left[key] == right[key], (args, key, left[key], right[key])
                    if left["impact"]:
                        a, b = left["impact"]["outgoing"], right["impact"]["outgoing"]
                        assert math.dist(a, [-b[0], b[1], b[2]]) < 1e-4, args
                    for side, result in [("left", left), ("right", right)]:
                        hits += result["impact"] is not None
                        goals += result["goal_tick"] is not None
                        rows.append([kind, side, baseline+delta, press, result["header_tick"],
                                     result["goal_tick"], result["cross_peak_m"], result["closest_m"],
                                     *(result["impact"]["outgoing"] if result["impact"] else [None]*3)])
            print(f"{kind:10} 78 trials   {hits:2} headers   {goals:2} goals")
            if kind == "low":
                assert hits == goals == 0
            else:
                assert 0 < goals < hits < 78
        for speed in (8, 35):
            for lift in (0, 15):
                for spin in (-60, 60):
                    for back in (-60, 60):
                        simulate(path, ["--speed",speed,"--lift",lift,"--spin",spin,"--backspin",back])
        # Repeat a custom strike, including every saved frame, across fresh processes.
        args = ["--preset", "outswing", "--yaw", 14, "--press", -8]
        simulate(path, args)
        original = path.read_bytes()
        simulate(path, args)
        assert path.read_bytes() == original
    with OUT.open("w", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["delivery","wing","jump_ms","press_deg","header_tick","goal_tick",
                         "peak_m","closest_m","vx_after","vy_after","vz_after"])
        writer.writerows(rows)
    print(f"{len(rows)} mirrored trials, 16 extremes and replay repeat passed. {OUT}")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run acceptance with Python assertions enabled")
    main()
