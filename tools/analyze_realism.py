"""A92. Trace open-play services and measure sampled body overlap.

Use a CLI result or replay. Event and contact counts cover the supplied window.
Passes, completions, saves and mechanics (including header_reads) are cumulative
through the window end. In excerpts earlier goals are carried at tick zero, so
goals here exclude those. Do not add cumulative counters across excerpts.
"""
import argparse
from bisect import bisect_right
from collections import Counter
import json
import math
from pathlib import Path

HZ = 120
RESTARTS = {
    "kickoff", "halftime", "fulltime", "extra_time", "abandoned", "goal",
    "throw_in", "goal_kick", "corner", "free_kick", "penalty", "offside",
    "indirect", "drill", "cross",
}
GLOVES = {"punch", "parry", "catch"}


def contested(contact):
    return contact.get("execution", {}).get("contest", 0) > 0


def trace_crosses(outcome):
    """One row per open_crosses entry. Link only the first touch in flight.

    Stop at the next service or restart. 'unmet' means no observed touch
    through predicted landing, including clips ending during flight. Attribute
    at most one logged second ball within three seconds of the first contact.
    A header-to-glove link requires uninterrupted contact order within 2 s.
    """
    contacts = outcome["contacts"]
    ticks = [c["tick"] for c in contacts]
    services = outcome.get("open_crosses", [])
    boundaries = sorted([c["tick"] for c in services] +
                        [e["tick"] for e in outcome["events"] if e["kind"] in RESTARTS])
    recoveries = [e for e in outcome["events"] if e["kind"] == "second_ball"]
    recover_ticks = [e["tick"] for e in recoveries]
    n = len(outcome["fitness"]) // 2
    for cross in services:
        tick = cross["tick"]
        team = cross["player"] // n
        end = bisect_right(boundaries, tick)
        stop = boundaries[end] if end < len(boundaries) else math.inf
        row = dict(tick=tick, kind=cross["kind"], team=team, result="unmet")
        i = bisect_right(ticks, tick)
        landing = tick + math.ceil(HZ * cross["flight_time"])
        if i < len(ticks) and ticks[i] < stop and ticks[i] <= landing:
            hit = contacts[i]
            action = hit["action"]
            row.update(hit_tick=ticks[i], player=hit["player"], action=action)
            if action == "header":
                side = "attack" if hit["player"] // n == team else "defence"
                row.update(result=side + "_headers", contested=contested(hit))
                if (i + 1 < len(ticks) and ticks[i + 1] < stop
                        and ticks[i + 1] - ticks[i] <= 2 * HZ
                        and contacts[i + 1]["action"] in GLOVES):
                    row["after_header"] = contacts[i + 1]["action"]
            else:
                row["result"] = "keeper" if action in GLOVES else "other"
            j = bisect_right(recover_ticks, ticks[i])
            if (j < len(recoveries) and recover_ticks[j] < stop
                    and recover_ticks[j] - ticks[i] <= HZ * 3):
                row["recovery"] = "attack" if recoveries[j]["team"] == team else "defence"
        yield row


def summarize(outcome):
    """Flat additive counters for independent complete matches."""
    events = outcome["events"]
    kinds = Counter(e["kind"] for e in events)
    goals = [e for e in events if e["kind"] == "goal" and e["tick"] > 0]
    headers = [c for c in outcome["contacts"] if c["action"] == "header"]
    actions = Counter(c["action"] for c in outcome["contacts"])
    full = outcome["mechanics"].get("full", {})
    rows = list(trace_crosses(outcome))
    results = Counter(r["result"] for r in rows)
    stats = dict(
        passes=sum(outcome["passes"]), completed=sum(outcome["completed"]),
        goals=len(goals), headed_goals=sum(e.get("points") == 2 for e in goals),
        cross_events=kinds["cross"], open_crosses=len(rows),
        headers=len(headers), contested_headers=sum(map(contested, headers)),
        second_balls=kinds["second_ball"], saves=sum(outcome["saves"]),
        catches=actions["catch"], punches=actions["punch"], parries=actions["parry"],
        header_reads=full.get("header_reads", 0),
        contested_jumps=full.get("contested_jumps", 0),
        limb_contact_steps=full.get("limb_contacts", 0),
        aerial_contact_steps=full.get("aerial_contacts", 0),
        self_contact_steps=full.get("self_contacts", 0),
        cross_header_gloves=sum("after_header" in r for r in rows),
    )
    for key in ("attack_headers", "defence_headers", "keeper", "other", "unmet"):
        stats["cross_" + key] = results[key]
    for side in ("attack", "defence"):
        stats[f"cross_{side}_contested"] = sum(
            r["result"] == side + "_headers" and r["contested"] for r in rows)
        stats[f"cross_{side}_recoveries"] = sum(r.get("recovery") == side for r in rows)
    for key in ("challenge_leaps", "keeper_tips", "keeper_spills", "keeper_pushes"):
        if key in full:
            stats[key] = full[key]
    return stats


# Same skeleton point indices and radii in metres as game/limbs.rs PARTS.
PARTS = (
    (0, 1, .155), (1, 2, .084), (3, 3, .115), (4, 7, .080), (10, 13, .092),
    (4, 5, .052), (5, 6, .046), (7, 8, .052), (8, 9, .046),
    (10, 11, .073), (11, 12, .055), (12, 12, .075),
    (13, 14, .073), (14, 15, .055), (15, 15, .075),
)


MAX_RADIUS = max(r for _, _, r in PARTS)


def _sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def _dot(a, b):
    return a[0]*b[0] + a[1]*b[1] + a[2]*b[2]


def segment_distance(a, b, c, d):
    """Distance between two finite axes, including a point or parallel pair."""
    u, v, w = _sub(b, a), _sub(d, c), _sub(a, c)
    uu, vv, uv = _dot(u, u), _dot(v, v), _dot(u, v)
    uw, vw = _dot(u, w), _dot(v, w)
    det = uu * vv - uv * uv
    s = min(1, max(0, (uv*vw - vv*uw) / det)) if det > 1e-12 * uu * vv else 0
    t = min(1, max(0, (vw + uv*s) / vv)) if vv else 0
    if uu and t in (0, 1):
        s = min(1, max(0, (uv*t - uw) / uu))
    return math.hypot(*(w[k] + s*u[k] - t*v[k] for k in range(3)))


def _bounds(points, radius):
    return tuple((min(axis) - radius, max(axis) + radius) for axis in zip(*points))


def _intersects(a, b):
    return all(lo < high and low < hi for (lo, hi), (low, high) in zip(a, b))


def _capsules(points):
    return [(points[i], points[j], r, _bounds((points[i], points[j]), r)) for i, j, r in PARTS]


def _depths(packets):
    players = {}
    for sk in packets:
        i, points = sk["player"], sk["points"]
        if (i in players or len(points) != 16 or
                not all(len(p) == 3 and all(map(math.isfinite, p)) for p in points)):
            raise ValueError("invalid or repeated skeleton")
        players[i] = _bounds(points, MAX_RADIUS), points
    parts = {}
    for i, (box, points) in players.items():
        for j, (other, joints) in players.items():
            if i >= j or not _intersects(box, other):
                continue
            if i not in parts:
                parts[i] = _capsules(points)
            if j not in parts:
                parts[j] = _capsules(joints)
            depth = max((r + q - segment_distance(a, b, c, d)
                         for a, b, r, x in parts[i] for c, d, q, y in parts[j]
                         if _intersects(x, y)), default=0)
            if depth > 1e-6:
                yield (i, j), depth


def overlap(frames):
    """Count each outfield pair once per sampled frame. Span is time between
    first and last positive samples. An isolated observation has zero span.
    Missing skeletons or a gap in the 30 Hz samples terminate the episode.
    """
    starts = {}
    previous = None
    episodes = pair_frames = peak_span = samples = 0
    peak = 0.
    for frame in frames:
        tick = frame["tick"]
        if previous is not None:
            if tick <= previous:
                raise ValueError("frame ticks must increase")
            if tick != previous + 4:
                starts.clear()
        previous = tick
        packets = frame.get("skeletons", [])
        samples += len(packets)
        current = {}
        for pair, depth in _depths(packets):
            current[pair] = starts.get(pair, tick)
            episodes += pair not in starts
            pair_frames += 1
            peak_span = max(peak_span, tick - current[pair])
            peak = max(peak, depth)
        starts = current
    if not samples:
        raise ValueError("no skeletons; use a full-physics replay")
    return dict(skeleton_samples=samples, overlap_pair_frames=pair_frames,
                overlap_episodes=episodes, max_depth_mm=peak * 1000,
                max_span_ms=peak_span * 1000 / HZ)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file", type=Path)
    parser.add_argument("--overlap", action="store_true", help="scan replay skeletons at 30 Hz")
    args = parser.parse_args()
    data = json.loads(args.file.read_bytes())
    outcome = data.get("outcome", data)
    report = dict(totals=summarize(outcome), crosses=list(trace_crosses(outcome)))
    if args.overlap:
        report["overlap"] = overlap(data.get("frames", []))
    print(json.dumps(report, indent=2, allow_nan=False))
