use super::*;
use skills::chance;
mod claim;
mod cross;
pub(super) mod handling;
mod positioning;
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
        if self.match_tuning {
            // Leave room to retreat on a turnover or long chip.
            return 1.18 + ((left - 30.) * 0.105).clamp(0., self.field.area() * 0.30);
        }
        1.25 + ((left - 38.) * 0.2).clamp(0., 11.)
    }
    /// On a breakaway, arrive set on the angle the dribbler can create
    /// during our last braking step. Leave the existing race, shot, cover
    /// and high-ball decisions alone. A heavy touch can still be smothered.
    fn set_on_break(&self, i: usize, p: V, v: V) -> (&'static str, V) {
        let plan = self.guard_goal(i, p, v);
        if !self.composure || plan.0 != "charge" {
            return plan;
        }
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let goal = -d * f.z;
        let keeper = self.players[i];
        let carrier = self.owner.or(self.trial.map(|t| t.0)).unwrap_or(self.last);
        let attacker = self.players[carrier];
        let ball = flat(p);
        if carrier / f.n == team || attacker.pos.distance(ball) > 1.05 || self.jump[i].is_some() {
            return plan;
        }
        let gap = ball.distance(keeper.pos);
        let horizon = ((gap - 1.25) / 16.).clamp(0., 0.24);
        let next = ball + attacker.vel.clamp_length_max(7.5) * horizon;
        let depth = (next - goal).dot(d);
        let approach = (-attacker.vel.dot(d) / 6.).clamp(0., 1.);
        let step = (depth * (0.28 + 0.07 * approach)).clamp(1.10, 4.15);
        // Avoid overrunning the block while the attacker is in control.
        let stop = keeper.vel.dot(d).max(0.).powi(2) / (21. * keeper.balance.max(0.55));
        let line = (step - stop.min(0.75)).min(depth - 1.25).max(0.65);
        let rays = [-3.66, 3.66].map(|x| (goal + V::X * x - next).normalize_or(-d));
        let axis = rays[0] + rays[1];
        let x = next.x + axis.x * (depth - line) / (-axis.dot(d)).max(0.1);
        ("charge", goal + d * line + V::X * x.clamp(-3.12, 3.12))
    }
    /// Leave the goal: against a carrier who is through, or for a loose ball
    /// the keeper reaches before every opponent.
    pub(super) fn outing(&self, i: usize, p: V, v: V) -> Option<(&'static str, V)> {
        let f = self.field;
        let team = i / f.n;
        if self.match_tuning {
            // plan() consults outing before filtering out outfield players.
            return (i.is_multiple_of(f.n) && self.pilot[i].is_none())
                .then(|| self.set_on_break(i, p, v));
        }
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

/// Keep the set position and the last reach while the keeper is processing
/// a change of direction. These are fixed at contact, not an extrapolation
/// of the ball after the header.
#[derive(Clone, Copy, Debug)]
pub(super) struct HeaderRead {
    keeper: usize,
    contact: u32,
    react: u32,
    set: V,
    guard: V,
}

impl HeaderRead {
    pub(super) fn reaction(self, keeper: usize) -> Option<u32> {
        (self.keeper == keeper).then_some(self.react)
    }
}

impl Match {
    pub(super) fn waiting_for_header(&self, i: usize) -> bool {
        self.full_physics
            && self
                .header_read
                .is_some_and(|read| read.keeper == i && self.tick < read.react)
    }

    /// Estimate the intercept in front of the hands. Extrapolate in small
    /// steps to follow curl and a single skip on the turf. This only sets a
    /// target, both hands still have to travel to the ball and make contact.
    pub(super) fn header_gloves(&self, team: usize, mut p: V, mut v: V) -> Option<V> {
        let i = team * self.field.n;
        let read = self
            .header_read
            .filter(|h| self.full_physics && h.keeper == i)?;
        let r = self.players[i];
        let d = self.field.dir(team);
        let lift = self.jump_height(i);
        if self.tick < read.react {
            return Some(r.pos + read.guard);
        }
        let plane = r.pos + d * 0.43;
        let mut spin = self.spin;
        let dt = 3. * DT;
        for _ in 0..22 {
            if (p - plane).dot(d) <= 0. || v.dot(d) >= 0. {
                break;
            }
            let step = dt.min((p - plane).dot(d) / -v.dot(d));
            v += (flight::acceleration(v, spin) - UP * 9.81) * step;
            spin /= 1. + 0.18 * step;
            p += v * step;
            if p.y < R {
                p.y = R;
                v.y = v.y.abs() * 0.48;
            }
            if step < dt {
                break;
            }
        }
        Some(V::new(p.x, (p.y - lift).clamp(0.13, 2.04), plane.z))
    }

    /// Register a goal threat once per actual headed touch, including the
    /// second touch of a flick-on. A different player touching it cancels
    /// this read even if the scorer would still be credited with a header.
    pub(super) fn read_header(&mut self) {
        let last = self.data.contacts.last().filter(|c| c.action == "header");
        if self.owner.is_some() || self.trial.is_some() || self.headed.is_none() {
            self.header_read = None;
            return;
        }
        if let Some(h) = self.header_read {
            if self.tick.saturating_sub(h.contact) > HZ * 2
                || last.is_none_or(|c| c.tick != h.contact)
                || self.pilot[h.keeper].is_some()
                || self.field.gone(h.keeper)
            {
                self.header_read = None;
            } else {
                return;
            }
        }
        let Some(c) = last.filter(|x| x.tick + 1 == self.tick) else {
            return;
        };
        let f = self.field;
        let team = 1 - c.player / f.n;
        let i = team * f.n;
        let d = f.dir(team);
        let p = V::from_array(c.ball);
        let v = V::from_array(c.after);
        let depth = f.z + p.dot(d);
        let eta = depth / (-v.dot(d)).max(0.01);
        if self.pilot[i].is_some()
            || f.gone(i)
            || self.fed == Some(team)
            || !(0.0..20.).contains(&depth)
            || v.dot(d) > -2.
            || eta > 1.65
            || (p.x + v.x * eta).abs() > 5.75
        {
            return;
        }
        let r = self.players[i];
        let sight = flat(p - r.pos);
        let screen = (0..2 * f.n).any(|j| {
            if j == i || j == c.player || f.gone(j) {
                return false;
            }
            let offset = self.players[j].pos - r.pos;
            let u = offset.dot(sight) / sight.length_squared().max(0.01);
            (0.08..0.93).contains(&u) && offset.distance(sight * u) < 0.42
        });
        // A keeper already set to the striker reads it earlier than one
        // moving across goal or looking through a crowd.
        let delay = 0.115
            + 0.055 * f32::from(screen)
            + 0.040 * (1. - r.balance)
            + 0.035 * self.data.fitness[i].fatigue()
            + 0.045 * (r.vel.length() / 5.).min(1.);
        let fwd = V::from_array(c.before);
        let predicted = p + fwd * 0.065;
        let guard = V::X * (predicted.x - r.pos.x).clamp(-0.36, 0.36)
            + d * 0.44
            + UP * (predicted.y - self.jump_height(i)).clamp(0.98, 1.72);
        self.header_read = Some(HeaderRead {
            keeper: i,
            contact: c.tick,
            react: c.tick + (delay * HZ as f32).round() as u32,
            set: if self.realistic_physics {
                handling::set_position(r, delay)
            } else {
                r.pos + r.vel * 0.14
            },
            guard,
        });
        self.data.mechanics.full.as_mut().unwrap().header_reads += 1;
    }

    pub(super) fn header_position(&self, i: usize) -> Option<V> {
        let read = self
            .header_read
            .filter(|h| self.full_physics && h.keeper == i)?;
        if self.tick < read.react {
            return Some(read.set);
        }
        let (p, v) = self.sight;
        let target = self.header_gloves(i / self.field.n, p, v)?;
        let r = self.players[i];
        Some(V::new(target.x.clamp(-3.62, 3.62), 0., r.pos.z))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn threat(screen: bool, side: f32) -> Match {
        let mut m = Match::new(Options {
            size: 11,
            full_physics: true,
            ..Default::default()
        });
        let d = m.field.dir(1);
        let at = -d * (m.field.z - 7.) + UP * 1.8;
        m.players[11] = Runner::new(-d * (m.field.z - 1.2), d, 0);
        m.players[9] = Runner::new(flat(at), -d, 0);
        if screen {
            m.players[13] = Runner::new(flat(at) - d * 2., d, 0);
        }
        m.sight = (at, -d * 14. + V::X * side * 4.);
        m.tick = 200;
        m.headed = Some(0);
        m.last = 9;
        m.data.contacts.push(Contact {
            tick: m.tick - 1,
            player: 9,
            part: "head",
            action: "header",
            fraction: 0.7,
            ball: at.to_array(),
            center: (at + d * 0.22).to_array(),
            before: (V::X * 13. - UP * 3.).to_array(),
            after: m.sight.1.to_array(),
            execution: None,
            heading: None,
        });
        m.read_high_ball(m.sight.0, m.sight.1);
        m
    }

    #[test]
    fn a_screen_delays_the_keeper_and_a_second_deflection_cancels_the_read() {
        let mut clean = threat(false, 1.);
        let screened = threat(true, 1.);
        assert!(screened.header_read.unwrap().react > clean.header_read.unwrap().react + 5);
        assert!(!clean.waiting_for_header(0) && clean.waiting_for_header(11));
        clean.read_header();
        assert_eq!(clean.data.mechanics.full.as_ref().unwrap().header_reads, 1);
        let previous = clean.data.contacts[0];
        clean.data.contacts.push(Contact {
            tick: clean.tick,
            player: 13,
            action: "block",
            ..previous
        });
        clean.tick += 1;
        clean.read_header();
        assert!(clean.header_read.is_none());
        assert!(
            clean
                .header_gloves(1, clean.sight.0, clean.sight.1)
                .is_none()
        );
    }

    #[test]
    fn keeper_sets_on_the_incoming_cross_then_reacts_to_the_header_direction() {
        let mut a = threat(false, 1.);
        let mut b = threat(false, -1.);
        let react = a.header_read.unwrap().react;
        while a.tick < react {
            for m in [&mut a, &mut b] {
                m.reach(m.sight.0, m.sight.1);
                m.tick += 1;
            }
            assert_eq!(a.pose(11).points[5], b.pose(11).points[5]);
        }
        for m in [&mut a, &mut b] {
            let (p, v) = m.sight;
            let target = m.header_position(11).unwrap();
            assert!(target.x * v.x > 0.);
            for _ in 0..21 {
                let old = m.pose(11).points[5];
                m.reach(p, v);
                m.tick += 1;
                assert!(m.pose(11).points[5].distance(old) < 0.09);
            }
        }
        assert!(a.pose(11).points[5].x - b.pose(11).points[5].x > 0.85);
        assert_eq!(a.data.saves, [0, 0]);
        assert_eq!(b.data.saves, [0, 0]);
    }

    #[test]
    fn full_keeper_still_needs_an_actual_swept_glove_hit() {
        let mut m = threat(false, 1.);
        let d = m.field.dir(1);
        m.tick = m.header_read.unwrap().react;
        for _ in 0..32 {
            m.reach(m.sight.0, m.sight.1);
            m.tick += 1;
        }
        let old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
        let hand = old[11].points[5];
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        for miss in [true, false] {
            let start = hand + d * 0.265 + if miss { V::X * 1.65 } else { V::ZERO };
            ball.set_translation(start - d * 0.12, true);
            ball.set_linvel(-d * 14.4, true);
            assert!(m.contacts(ball, start, &old).is_none());
            if miss {
                assert_eq!(m.data.contacts.len(), 1);
            }
        }
        let saved = m.data.contacts.last().unwrap();
        assert_eq!(saved.player, 11);
        assert!(saved.part.ends_with("glove"));
        assert_eq!(m.data.saves, [0, 1]);
        assert!(
            (V::from_array(saved.ball).distance(V::from_array(saved.center)) - 0.205).abs()
                < 0.0001
        );
    }

    #[test]
    fn realistic_push_waits_for_the_read_and_uses_one_burst() {
        let mut m = threat(false, 1.);
        m.realistic_physics = true;
        let react = m.header_read.unwrap().react;
        let (p, v) = m.sight;
        m.tick = react - 1;
        m.reach(p, v);
        assert_eq!(m.players[11].vel.x, 0.);
        m.tick += 1;
        m.jump[11] = Some(react - 10);
        m.reach(p, v);
        assert_eq!(m.players[11].vel.x, 0.);
        m.jump[11] = None;
        for _ in 0..6 {
            m.tick += 1;
            m.reach(p, v);
        }
        assert!(m.players[11].vel.x > 0.);
        assert_eq!(m.data.mechanics.full.as_ref().unwrap().keeper_pushes, 1);
        assert_eq!(m.data.fitness[11].burst, 0.85);
    }

    fn save_contact(offset: f32, speed: f32) -> Match {
        let mut m = threat(false, 0.);
        m.realistic_physics = true;
        let d = m.field.dir(1);
        m.tick = m.header_read.unwrap().react;
        for _ in 0..32 {
            m.reach(m.sight.0, m.sight.1);
            m.tick += 1;
        }
        let old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
        let hand = old[11].points[5];
        let away = (hand.x - old[11].points[6].x).signum();
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        let start =
            hand + d * ((0.205_f32.powi(2) - offset * offset).sqrt() + 0.04) + V::X * away * offset;
        ball.set_translation(start - d * (speed * DT), true);
        ball.set_linvel(-d * speed, true);
        assert!(m.contacts(ball, start, &old).is_none());
        assert_eq!(m.data.contacts.last().unwrap().player, 11);
        assert!(m.data.contacts.last().unwrap().part.ends_with("glove"));
        m
    }

    #[test]
    fn grazing_contact_can_still_cross_the_goal_line() {
        let mut m = save_contact(0.19, 15.);
        assert_eq!(m.data.mechanics.full.as_ref().unwrap().keeper_tips, 1);
        assert!(!m.held && m.owner.is_none() && m.loose);
        let c = *m.data.contacts.last().unwrap();
        assert_eq!(c.action, "parry");
        assert!(V::from_array(c.after).dot(m.field.dir(1)) < -8.);
        m.tick += 8;
        assert!(
            m.pursue(V::from_array(c.ball), V::from_array(c.after))
                .iter()
                .all(Option::is_none)
        );
        assert!(m.data.pursuits.is_empty());
    }

    #[test]
    fn an_in_field_spill_starts_one_race_for_both_sides() {
        let mut m = save_contact(0., 24.);
        let c = *m.data.contacts.last().unwrap();
        let p = V::from_array(c.ball);
        let v = V::from_array(c.after);
        m.tick += 7;
        assert!(m.pursue(p, v).iter().all(Option::is_none));
        m.tick += 1;
        assert!(
            m.pursue(V::from_array(c.ball), V::from_array(c.after))
                .iter()
                .all(Option::is_some)
        );
        m.tick += 1;
        m.pursue(p, v);
        assert_eq!(m.data.pursuits.len(), 1);
        assert_eq!(m.data.pursuits.last().unwrap().cause, "parry");
    }

    #[test]
    fn swept_glove_spill_and_catch_have_distinct_possession() {
        let held = save_contact(0., 9.);
        assert!(held.held && held.owner == Some(11));
        let spill = save_contact(0., 24.);
        assert_eq!(spill.data.mechanics.full.as_ref().unwrap().keeper_spills, 1);
        assert!(!spill.held && spill.owner.is_none() && spill.loose);
        assert_eq!(spill.data.contacts.last().unwrap().action, "parry");
    }

    fn breakaway(x: f32, depth: f32) -> (Match, V) {
        let mut m = Match::new(Options {
            size: 11,
            composure: true,
            ..Options::default()
        });
        m.tick = 300;
        let d = m.field.dir(1);
        let ball = d * (depth - m.field.z) + V::X * x + UP * R;
        m.players[12..22].fill(Runner::new(V::X * 16., d, 0));
        m.players[11] = Runner::new(d * (1.25 - m.field.z), d, 0);
        m.players[9] = Runner::new(flat(ball) + d * 0.35, -d, 0);
        m.owner = Some(9);
        (m, ball)
    }

    #[test]
    fn a_controlled_break_tracks_the_next_angle_and_brakes_before_overrunning() {
        for side in [-1., 1.] {
            let (mut m, p) = breakaway(0., 11.);
            let d = m.field.dir(1);
            m.players[9].vel = V::X * side * 3. - d * 5.;
            let (role, at) = m.outing(11, p, V::ZERO).unwrap();
            assert_eq!(role, "charge");
            assert!(at.x * side > 0.1);
            let next = flat(p) + m.players[9].vel * 0.24;
            let axis = (at - next).normalize();
            let sides = [-3.66, 3.66].map(|x| (V::X * x - d * m.field.z - next).normalize());
            assert!((axis.dot(sides[0]) - axis.dot(sides[1])).abs() < 1e-5);
            m.players[11].vel = d * 4.;
            let braking = m.outing(11, p, V::ZERO).unwrap().1;
            assert!((at - braking).dot(d) > 0.5);
            m.composure = false;
            assert_eq!(
                m.outing(11, p, V::ZERO).unwrap(),
                m.guard_goal(11, p, V::ZERO)
            );
        }
    }

    #[test]
    fn set_on_a_controlled_dribble_but_still_attack_a_heavy_touch() {
        let (mut m, p) = breakaway(0., 3.4);
        let d = m.field.dir(1);
        let controlled = m.outing(11, p, V::ZERO).unwrap().1;
        assert!((p - controlled).dot(d) >= 1.25);
        m.players[9].pos += d;
        let loose = m.outing(11, p, V::ZERO).unwrap().1;
        assert!(((p - loose).dot(d) - 0.4).abs() < 1e-5);
        m.players[12].pos = flat(p) - d;
        assert_eq!(m.outing(11, p, V::ZERO).unwrap().0, "keeper");
    }
}
