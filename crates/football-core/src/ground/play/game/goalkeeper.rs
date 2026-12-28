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
    /// Closed down near the own goal with nothing better on: the keeper is
    /// always behind the ball.
    pub(super) fn back_pass(&self, i: usize, p: V, plan: Plan) -> Option<Plan> {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let poor = plan.kind != "pass" || f.lane(p, plan.target, team, &self.players) < 0.6;
        if self.held || i.is_multiple_of(f.n) || !poor || p.dot(d) > -0.1 * f.z {
            return None;
        }
        let keeper = self.players[team * f.n].pos;
        // Wide of the far post if the keeper misses it.
        let way = (keeper - p).normalize_or(-d);
        let far = (f.z + p.dot(d)) / (-way.dot(d)).max(0.2);
        let x = (p + way * far).x;
        let aim = p + way * far + V::X * (if p.x > 0. { 4.6 } else { -4.6 } - x);
        let target = p + (aim - p).normalize_or(way) * keeper.distance(p);
        let near = |at: V| {
            f.ids(1 - team)
                .map(|j| self.players[j].pos.distance(at))
                .fold(30., f32::min)
        };
        (near(p) < 3.
            && (7.0..30.).contains(&target.distance(p))
            && near(target) > 9.
            && f.lane(p, target, team, &self.players) > 1.)
            .then_some(Plan {
                kind: "pass",
                target,
                receiver: Some(team * f.n),
            })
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
