"""A whole European season between built-in teams.

League phase: 36 teams, eight matches each against eight opponents, one table.
The first eight go on to the last sixteen, the next sixteen play for the other
places. Ties have two legs; the second one goes to extra time and penalties if
the total is level. The final is a single match.

A player misses the next match after a red card and after the 4th, 6th, 8th ...
yellow card. A squad player wears the shirt instead. Yellow cards are wiped out
after the quarter-finals.
"""
import argparse
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import random
import subprocess

ROOT = Path(__file__).resolve().parents[1]
STYLES = ("balanced", "press", "counter", "wide")
SHAPES = (433, 442)


def wearers(result, side, benched):
    """Cards of one side as (yellows, sent off), by person.

    A person is (shirt, k): 0 the first choice, then whoever came on after.
    """
    on = {i: (i, int(i in benched)) for i in range(11)}
    yellow, red = Counter(), set()
    for e in result["events"]:
        if e["player"] is None or e["team"] != side:
            continue
        i = e["player"] % 11
        if e["kind"] == "sub":
            on[i] = (i, on[i][1] + 1)
        elif e["kind"] == "yellow":
            yellow[on[i]] += 1
        elif e["kind"] == "red":
            red.add(on[i])
    # Cards of a match that ends with a red do not count towards a ban.
    return Counter({who: n for who, n in yellow.items() if who not in red}), red


class Season:
    def __init__(self, args):
        self.args = args
        rng = random.Random(args.seed)
        self.teams = list(range(args.teams))
        self.name = {t: f"Team {t + 1:02d}" for t in self.teams}
        self.style = {t: STYLES[t % 4] for t in self.teams}
        self.shape = {t: rng.choice(SHAPES) for t in self.teams}
        self.rng = rng
        self.yellow = defaultdict(Counter)
        self.banned = defaultdict(set)
        self.seed = args.seed * 10_000
        self.bans = 0
        self.log = []

    def play(self, pairs, stage, first=None):
        """Matches of one round, at the same time. Returns their results."""
        jobs = []
        for k, (home, away) in enumerate(pairs):
            self.seed += 1
            out = [{i for i, who in self.banned[t] if who == 0} for t in (home, away)]
            command = [str(self.args.cli), "--match", "11", "--seconds", str(self.args.seconds),
                       "--seed", str(self.seed), "--stage", stage,
                       "--blue", self.style[home], "--red", self.style[away],
                       "--blue-shape", str(self.shape[home]), "--red-shape", str(self.shape[away])]
            if first:
                command += ["--first-leg", "%d-%d" % first[k]]
            shirts = sorted(out[0]) + sorted(i + 11 for i in out[1])
            if shirts:
                command += ["--benched", ",".join(map(str, shirts))]
            jobs.append((command, out, self.seed))
        with ThreadPoolExecutor(self.args.jobs) as pool:
            results = list(pool.map(lambda j: json.loads(subprocess.check_output(j[0])), jobs))
        for (home, away), (_, out, seed), r in zip(pairs, jobs, results):
            for side, t in enumerate((home, away)):
                yellow, red = wearers(r, side, out[side])
                self.banned[t] = set(red)
                for who, n in yellow.items():
                    for _ in range(n):
                        self.yellow[t][who] += 1
                        if self.yellow[t][who] >= 4 and self.yellow[t][who] % 2 == 0:
                            self.banned[t].add(who)
                self.bans += len(self.banned[t])
            self.log.append({"home": self.name[home], "away": self.name[away], "stage": stage,
                             "score": r["score"], "shootout": r["shootout"], "winner": r["winner"],
                             "abandoned": r["abandoned"], "seed": seed,
                             "missing": [sorted(x) for x in out]})
        return results

    def league(self):
        n = len(self.teams)
        order = self.teams[:]
        self.rng.shuffle(order)
        # Around a circle everybody meets the four on either side, two rounds
        # for each distance: once at home, once away.
        rounds = [[] for _ in range(8)]
        for gap in range(1, 5):
            for i in range(n):
                rounds[self.free(rounds, order[i], order[(i + gap) % n])].append(
                    (order[i], order[(i + gap) % n]))
        table = {t: Counter() for t in self.teams}
        for pairs in rounds:
            for (home, away), r in zip(pairs, self.play(pairs, "league")):
                score = r["score"]
                if r["abandoned"] is not None:
                    score = [3, 0] if r["abandoned"] == 1 else [0, 3]
                for t, a, b in ((home, *score), (away, *score[::-1])):
                    row = table[t]
                    row["played"] += 1
                    row["won"] += a > b
                    row["drawn"] += a == b
                    row["lost"] += a < b
                    row["for"] += a
                    row["against"] += b
                    row["points"] += 3 * (a > b) + (a == b)
        rank = sorted(self.teams, key=lambda t: (
            table[t]["points"], table[t]["for"] - table[t]["against"], table[t]["for"],
            table[t]["won"], -t), reverse=True)
        return rank, table

    @staticmethod
    def free(rounds, home, away):
        """The emptiest round in which neither side plays yet."""
        busy = [any({home, away} & set(p) for p in r) for r in rounds]
        open_ = [k for k in range(len(rounds)) if not busy[k]]
        if not open_:
            rounds.append([])
            return len(rounds) - 1
        return min(open_, key=lambda k: len(rounds[k]))

    def ties(self, pairs, label):
        """Two legs; the better placed team, named first, is at home second."""
        first = self.play([(b, a) for a, b in pairs], "league")
        goals = []
        for r in first:
            score = r["score"]
            if r["abandoned"] is not None:
                score = [3, 0] if r["abandoned"] == 1 else [0, 3]
            goals.append((score[1], score[0]))
        second = self.play(pairs, "cup", goals)
        through = []
        print(f"\n{label}")
        for (a, b), leg, r in zip(pairs, goals, second):
            total = [leg[0] + r["score"][0], leg[1] + r["score"][1]]
            note = ""
            if any(r["shootout"]):
                note = "  pens %d-%d" % tuple(r["shootout"])
            elif any(e["kind"] == "extra_time" for e in r["events"]):
                note = "  after extra time"
            through.append((a, b)[r["winner"]])
            print(f"  {self.name[a]} {total[0]}-{total[1]} {self.name[b]}{note}"
                  f"   -> {self.name[through[-1]]}")
        return through

    def run(self):
        rank, table = self.league()
        print("League phase\n      team     style      P  W  D  L   F-A   Pts")
        for k, t in enumerate(rank):
            r = table[t]
            print(f"  {k + 1:2}  {self.name[t]}  {self.style[t]:9} {r['played']:2} {r['won']:2} "
                  f"{r['drawn']:2} {r['lost']:2}  {r['for']:2}-{r['against']:<2}  {r['points']:3}")
            if k in (7, 23):
                print("  " + "-" * 46)
        place = {t: k for k, t in enumerate(rank)}
        ahead = lambda pairs: [tuple(sorted(p, key=place.get)) for p in pairs]
        playoff = [(rank[8 + k], rank[23 - k]) for k in range(8)]
        left = self.ties(playoff, "Play-offs")
        # The best eight wait for the winners, the first for the last of them.
        left = self.ties(ahead(zip(rank[:8], left[::-1])), "Last sixteen")
        left = self.ties(ahead((left[k], left[7 - k]) for k in range(4)), "Quarter-finals")
        # A ban already earned still has to be served.
        self.yellow.clear()
        left = self.ties(ahead([(left[0], left[3]), (left[1], left[2])]), "Semi-finals")
        final = self.play([tuple(left)], "cup")[0]
        winner = left[final["winner"]]
        print(f"\nFinal\n  {self.name[left[0]]} {final['score'][0]}-{final['score'][1]} "
              f"{self.name[left[1]]}" + ("  pens %d-%d" % tuple(final["shootout"])
                                         if any(final["shootout"]) else ""))
        print(f"\nChampions: {self.name[winner]} ({self.style[winner]})")
        print(f"{len(self.log)} matches, {self.bans} bans")
        return {"champions": self.name[winner], "bans": self.bans, "matches": self.log,
                "table": [{"team": self.name[t], "style": self.style[t], **table[t]} for t in rank]}


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--teams", type=int, default=36)
    ap.add_argument("--seconds", type=int, default=5400)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    ap.add_argument("--cli", type=Path, default=ROOT / "target/release/football-cli")
    ap.add_argument("--out", type=Path, default=ROOT / "target/matches/champions.json")
    args = ap.parse_args()
    if args.teams < 24 or args.seed < 1:
        ap.error("at least 24 teams, and a seed of 1 or more")
    result = Season(args).run()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=1))


if __name__ == "__main__":
    main()
