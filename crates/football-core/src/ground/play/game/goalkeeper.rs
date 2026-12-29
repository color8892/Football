use super::*;
use skills::chance;
/// Rough place of a rolling ball after some time.
fn roll(p: V, v: V, t: f32) -> V {
    let speed = flat(v).length();
    let slow = 0.7_f32;
    let t = t.min(speed / slow);
    p + flat(v).normalize_or_zero() * (speed * t - slow * t * t * 0.5)
}
/// Share of the way to the ball at which a keeper waits for the shot.
const STAND: f32 = 0.22;
/// Off the line at full stretch, m/s.
pub(super) const OUT: f32 = 6.6;
impl Match {
    /// The keeper may use the hands on a ball at this spot.
    pub(super) fn handles(&self, team: usize, p: V) -> bool {
        let f = self.field;
        self.fed != Some(team) && f.z + p.dot(f.dir(team)) < f.area() && p.x.abs() < f.box_width()
    }
    pub(super) fn gloved(&self, i: usize, p: V) -> bool {
        i.is_multiple_of(self.field.n) && self.handles(i / self.field.n, p)
    }
    /// Where the keeper waits: off the line to narrow the angle, and far out
    /// behind a team that plays in the other half.
    pub(super) fn post(&self, team: usize, p: V) -> f32 {
        let left = self.field.z + p.dot(self.field.dir(team));
        1.25 + ((left - 38.) * 0.2).clamp(0., 11.)
    }
    /// Leave the goal: against a carrier who is through, or for a loose ball
    /// the keeper reaches before every opponent.
    pub(super) fn outing(&self, i: usize, p: V, v: V) -> Option<(&'static str, V)> {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let r = self.players[i];
        if self.held || self.routine.is_some() || self.owner.is_some_and(|o| o / f.n == team) {
            return None;
        }
        let ball = flat(p);
        let left = f.z + ball.dot(d);
        let out = matches!(self.roles[i], "charge" | "sweep");
        // Between two touches the ball still belongs to whoever runs with it.
        let pushed = || {
            let q = self.players[self.last];
            self.last / f.n != team && q.pos.distance(ball) < 3.5 && flat(v).length() < 9.
        };
        if self.owner.or(self.trial.map(|t| t.0)).is_some()
            || pushed() && self.race_out(i, p, v, out).is_none()
        {
            // One on one: nobody between the ball and the goal.
            let goal = -d * f.z;
            let way = (goal - ball).normalize_or(-d);
            let alone = f.ids(team).skip(1).all(|j| {
                let gap = self.players[j].pos - ball;
                let on = gap.dot(way);
                on < if out { -0.5 } else { -1.5 } || (gap - way * on).length() > 2.5
            });
            let gap = ball.distance(r.pos);
            let limit = if out { 24. } else { 21. };
            if !alone || left > limit || ball.x.abs() > 14. {
                return None;
            }
            // Halfway the angle is smallest for the time left to react. Go to
            // ground only for a ball that is there to be taken.
            let loose = self
                .owner
                .is_none_or(|o| self.players[o].pos.distance(ball) > 0.8);
            let next = ball + flat(v) * (gap / 7.).clamp(0.08, 0.6);
            let far = next.distance(goal);
            return Some((
                "charge",
                if gap < 3. || loose && gap < 5. {
                    next
                } else {
                    goal - way * (far * STAND).max(1.25)
                },
            ));
        }
        // A shot has to be saved, not chased.
        if v.dot(d) < -7. {
            let x = p.x - v.x * left / v.dot(d);
            if x.abs() < 5. && left < 30. {
                return None;
            }
        }
        self.race_out(i, p, v, out).map(|at| ("sweep", at))
    }
    /// Where the keeper gets to a loose ball before anybody else.
    fn race_out(&self, i: usize, p: V, v: V, out: bool) -> Option<V> {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let ball = flat(p);
        // First moment at which each side can be at the ball.
        let first = |j: usize, pace: f32, wait: f32, high: f32| {
            let q = self.players[j];
            (0..26).map(|k| 0.1 * k as f32).find(|&t| {
                let y = p.y + v.y * t - 4.905 * t * t;
                let at = roll(ball, v, t);
                // After the first bounce the ball stays low enough.
                (y < high || v.y * t - 4.905 * t * t < -p.y)
                    && (q.pos + q.vel * 0.2).distance(at) < 0.5 + pace * (t - wait).max(0.)
            })
        };
        let inside = |t: f32| self.handles(team, roll(ball, v, t));
        let mine = first(i, OUT, 0.15, if inside(0.4) { 1.9 } else { 0.5 })?;
        let at = roll(ball, v, mine);
        let far = f.z + at.dot(d);
        if far > 32. || far < 0. || at.x.abs() > 24. {
            return None;
        }
        // Leave it to a teammate who is there in time.
        let ours = f
            .ids(team)
            .skip(1)
            .filter(|&j| self.tick >= self.recovery[j])
            .filter_map(|j| first(j, 6.6, 0.1, 0.5))
            .fold(9., f32::min);
        let theirs = f
            .ids(1 - team)
            .filter(|&j| self.tick >= self.recovery[j])
            .filter_map(|j| first(j, 7., 0.05, 0.8))
            .fold(9., f32::min);
        let spare = if out { 0. } else { 0.25 };
        (mine + spare < theirs && (mine < ours || ours + 0.2 > theirs) && theirs < 3.).then_some(at)
    }
    /// Over a keeper who has come out: forward and upward speed of the ball.
    pub(super) fn chip(&self, i: usize, p: V, way: V) -> Option<(f32, f32)> {
        let f = self.field;
        let rival = 1 - i / f.n;
        let d = f.dir(rival);
        let r = self.players[rival * f.n];
        let gap = r.pos - p;
        let on = gap.dot(way);
        let goal = (f.z + p.dot(d)) / (-way.dot(d)).max(0.3);
        if f.z + r.pos.dot(d) < 4.
            || !(4.5..18.).contains(&on)
            || !(on + 3.5..32.).contains(&goal)
            || (gap - way * on).length() > 2.8
            || chance(self.tick, i, 47) > 0.55
        {
            return None;
        }
        // Above the raised hands, then down again below the bar.
        let (high, low) = (2.9 / on, 1.3 / goal);
        let bend = (high - low) / (goal - on);
        let rise = low + bend * goal;
        let speed = (4.905 / bend).sqrt();
        (8.0..24.).contains(&speed).then_some((speed, speed * rise))
    }
    /// Hit it away before an opponent arrives, wide rather than central.
    pub(super) fn clearance(&self, i: usize, p: V) -> Plan {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let best = f
            .ids(team)
            .skip(1)
            .filter(|&j| {
                let gap = self.players[j].pos - p;
                gap.dot(d) > 18. && gap.length() < 55.
            })
            .max_by(|&a, &b| {
                let worth = |j: usize| self.closest(j) + self.players[j].pos.x.abs() * 0.08;
                worth(a).total_cmp(&worth(b))
            });
        let side = if p.x < 0. { -1. } else { 1. };
        Plan {
            kind: "long",
            target: best.map_or(f.clamp(p + d * 38. + V::X * side * 14.), |j| {
                self.players[j].pos
            }),
            receiver: best,
        }
    }
    /// A sweeping keeper with an opponent on the way plays it first time.
    pub(super) fn sweep(&mut self, p: V) {
        let f = self.field;
        if let Some((i, _, t)) = self.strike
            && self.owner != Some(i)
            && (self.owner.is_some() || self.tick - t > 40)
        {
            self.strike = None;
        }
        if self.owner.is_some() || self.strike.is_some() || self.routine.is_some() {
            return;
        }
        for team in 0..2 {
            let i = team * f.n;
            if self.pilot[i].is_none()
                && self.roles[i] == "sweep"
                && !self.handles(team, p)
                && p.y < 0.4
                && self.closest(i) < 6.
                && self.players[i].pos.distance(flat(p)) < 1.3
            {
                let plan = self.clearance(i, flat(p));
                self.data.mechanics.keeper_clears[team] += 1;
                self.strike = Some((i, plan, self.tick));
            }
        }
    }
    /// Nobody near: put the ball down and play on with the feet.
    pub(super) fn put_down(&mut self, ball: &mut RigidBody, i: usize) {
        let team = i / self.field.n;
        self.finish_hold();
        self.held = false;
        self.owner = None;
        self.trial = None;
        self.pending = Some(i);
        self.last = i;
        self.since = self.tick;
        self.locked = self.tick + 8;
        // The hands are out of the game until somebody else plays it.
        self.fed = Some(team);
        ball.set_linvel(self.field.dir(team) * 1.2 - UP, true);
        self.data.mechanics.put_downs[team] += 1;
    }
    /// Room for the built-in keeper to play from the feet.
    pub(super) fn quiet(&self, i: usize) -> bool {
        self.styles[i / self.field.n] != Style::Counter
            && self.closest(i) > 9.9
            && chance(self.since, i, 41) < 0.45
    }
    /// A crowd around a high ball: fists instead of fingers.
    pub(super) fn crowded(&self, i: usize, p: V) -> bool {
        let f = self.field;
        p.y > 1.45
            && f.ids(1 - i / f.n)
                .any(|j| self.players[j].pos.distance(flat(p)) < 1.5)
    }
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
        ((0.6..11.).contains(&depth)
            && at.x.abs() < 10.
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
