"""Validate continuous play independently of event frequency."""
import math

RADII = {"left_boot": .06, "right_boot": .06, "head": .115, "chest": .19,
         "hip": .16, "left_glove": .095, "right_glove": .095,
         "left_hand": .095, "right_hand": .095}


def validate(result, n, seconds):
    events, contacts = result["events"], result["contacts"]
    assert len(result["fitness"]) == 2*n
    for f in result["fitness"]:
        assert 0 < f["energy"] <= 1 and 0 <= f["burst"] <= 1
        assert 0 <= f["sprint_m"] <= f["metres"] <= 8*seconds
    assert all(a["tick"] < b["tick"] for a,b in zip(contacts,contacts[1:]))
    for c in contacts:
        assert 0 <= c["fraction"] <= 1 and 0 <= c["player"] < n*2
        assert abs(math.dist(c["ball"], c["center"]) - RADII[c["part"]] - .11) < .00012, c
        assert math.hypot(*c["after"]) <= 36
        if c["action"] in ("parry", "catch", "punch"):
            assert c["player"] % n == 0 and c["part"].endswith("glove")
        assert (c["action"] == "handball") == c["part"].endswith("hand"), c
        if c["action"] in ("pass", "through", "cutback", "one_two", "knock", "long", "cross", "shot", "dribble", "trap"):
            assert c["part"].endswith("boot")
    for a,b in zip(events,events[1:]):
        assert a["tick"] <= b["tick"]
        if b["tick"] - a["tick"] >= 1200:
            timeline = [a] + [c for c in contacts if a["tick"] < c["tick"] < b["tick"]] + [b]
            assert max(y["tick"]-x["tick"] for x,y in zip(timeline,timeline[1:])) < 1200
            for point in timeline:
                if b["tick"]-point["tick"] < 1200:
                    break
                assert any(math.dist(point["ball"], y["ball"]) > 1 for y in timeline
                           if 0 < y["tick"]-point["tick"] <= 1200), point
