use super::*;
use skills::chance;
impl Match {
    /// Where the keeper can take a high ball out of the air in front of goal.
    pub(super) fn claim(&self, i: usize, p: V, v: V) -> Option<V> {
        let f = self.field;
        let d = f.dir(i / f.n);
        if self.owner.is_some() || self.trial.is_some() || p.y < 1.1 {
            return None;
        }
        // The ball comes down to hand height after this time.
        let height = 1.75;
        let root = v.y * v.y + 2. * 9.81 * (p.y - height);
        let t = (v.y + root.max(0.).sqrt()) / 9.81;
        let at = flat(p + v * t);
        let depth = at.dot(d) + f.z;
        let hands = at - d * 0.45;
        let far = hands.distance(self.players[i].pos);
        // Only close to goal, and only when there is time to get there.
        ((0.6..8.5).contains(&depth)
            && at.x.abs() < 8.
            && (0.12..1.8).contains(&t)
            && flat(v).length() < 17.
            && far < 4.6 * t + 0.4)
            .then_some(hands)
    }
    /// Roll it out, throw it, or kick it long: depends on who is free and on
    /// how the team wants to play.
    pub(super) fn distribute(&self, i: usize, p: V) -> Option<Plan> {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let roll = chance(self.tick, i, 3);
        let far = if self.styles[team] == Style::Counter {
            0.55
        } else {
            0.25
        };
        let (near, limit) = if roll < far {
            (36., 58.)
        } else if roll < far + 0.4 {
            (18., 32.)
        } else {
            return None;
        };
        f.ids(team)
            .skip(1)
            .filter_map(|j| {
                let r = self.players[j];
                let b = f.clamp(r.pos + r.vel * 0.6);
                let dist = b.distance(p);
                let space = f
                    .ids(1 - team)
                    .map(|k| self.players[k].pos.distance(b))
                    .fold(9., f32::min);
                let long = near > 30.;
                let open = f.lane(p, b, team, &self.players);
                ((near..limit).contains(&dist)
                    && space > if long { 1.2 } else { 3.5 }
                    && (long || open > 0.8))
                    .then_some((
                        space + (b - p).dot(d) * 0.05,
                        Plan {
                            kind: if long { "long" } else { "pass" },
                            target: b,
                            receiver: Some(j),
                        },
                    ))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    }
}
