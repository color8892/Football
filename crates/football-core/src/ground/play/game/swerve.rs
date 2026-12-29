//! Out of a run at pace: stop hard, drag the ball across and leave the
//! defender running the old way.
use super::skills::chance;
use super::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Step {
    /// Waiting for the next touch of the run.
    Ready,
    Brake,
    Away,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Swerve {
    pub player: usize,
    pub victim: usize,
    pub from: V,
    pub way: V,
    pub step: Step,
    /// Start of the present step.
    pub tick: u32,
    pub sold: bool,
}
impl Swerve {
    /// Slow enough to take the ball the other way.
    const SLOW: f32 = 3.6;
    /// Ticks spent pulling away before play goes on as usual.
    pub const AWAY: u32 = 72;
}
impl Match {
    pub(super) fn swerving(&self, i: usize) -> Option<Swerve> {
        self.swerve
            .filter(|s| s.player == i && self.owner == Some(i))
    }
    /// The nearest opponent coming across a run at pace, and a way out.
    pub(super) fn try_swerve(&self, i: usize, p: V) -> Option<Swerve> {
        let f = self.field;
        let team = i / f.n;
        let r = self.players[i];
        if !self.can_swerve(i) || self.tick < self.swerves[i] {
            return None;
        }
        let victim = self.chaser(i);
        let q = self.players[victim];
        let gap = q.pos - r.pos;
        let to = gap.normalize_or_zero();
        let closing = (r.vel - q.vel).dot(to);
        let from = r.vel.normalize();
        // Stopping takes a moment: neither too early nor too late.
        let left = (gap.length() - 1.2) / closing.max(0.1);
        if to.dot(from) < 0.2 || !(0.2..0.7).contains(&left) {
            return None;
        }
        let corner = p + from * 1.5;
        let (room, way) = [1.0, -1.0, 1.4, -1.4, 1.8, -1.8]
            .map(|a| {
                let way = Rotation::from_rotation_y(a) * from;
                let end = corner + way * 5.;
                let room = f
                    .ids(1 - team)
                    .map(|j| {
                        let q = self.players[j];
                        (q.pos + q.vel * 0.6).distance(end)
                    })
                    .fold(8., f32::min);
                let out = (end.x.abs() - f.x + 2.).max(0.) + (end.z.abs() - f.z + 2.).max(0.);
                // Against the way the defender is running, and forward if possible.
                let cross = q.vel.dot(way) * 0.3 + to.dot(way) * 1.5;
                (room - out * 6. - cross + way.dot(f.dir(team)), way)
            })
            .into_iter()
            .max_by(|a, b| a.0.total_cmp(&b.0))?;
        (room > 4.).then(|| self.swerve_to(i, victim, way))
    }
    /// A run ordered from outside that suddenly points somewhere else.
    pub(super) fn ordered_swerve(&self, i: usize) -> Option<Swerve> {
        let c = self.pilot[i]?;
        let way = c
            .way(self.field.dir(i / self.field.n))
            .try_normalize()
            .filter(|_| c.sprint)?;
        (self.can_swerve(i) && way.dot(self.players[i].vel.normalize()) < 0.5)
            .then(|| self.swerve_to(i, self.chaser(i), way))
    }
    fn can_swerve(&self, i: usize) -> bool {
        self.owner == Some(i)
            && self.roles[i] == "rush"
            && self.rush >= 30
            && self.swerve.is_none()
            && self.strike.is_none()
            && !self.held
            && !self.winded[i]
            && self.players[i].vel.length() > 4.8
    }
    fn chaser(&self, i: usize) -> usize {
        let near = |j: usize| self.players[j].pos.distance(self.players[i].pos);
        self.field
            .ids(1 - i / self.field.n)
            .skip(1)
            .min_by(|&a, &b| near(a).total_cmp(&near(b)))
            .expect("a side has outfield players")
    }
    fn swerve_to(&self, i: usize, victim: usize, way: V) -> Swerve {
        let edge = self.skills[i].guile - self.skills[victim].grit;
        Swerve {
            player: i,
            victim,
            from: self.players[i].vel.normalize(),
            way,
            step: Step::Ready,
            tick: self.tick,
            sold: chance(self.tick, i, victim) < (0.55 + edge * 0.8).clamp(0.1, 0.9),
        }
    }
    /// Role and target of a carrier who is changing direction.
    pub(super) fn swerve_run(&self, i: usize, p: V, v: V) -> Option<(&'static str, V)> {
        let s = self.swerving(i)?;
        let r = self.players[i];
        let gap = flat(p - r.pos);
        let run = match s.step {
            Step::Ready => return Some(("rush", r.pos + s.from * RUSH / 3.6)),
            Step::Brake => {
                let across = side(s.from);
                return Some((
                    "check",
                    r.pos + (s.from * 1.2 + across * gap.dot(across) * 4.) / 3.6,
                ));
            }
            Step::Away => {
                let push = if gap.dot(s.way) > 0.12 { 4.6 } else { 1.65 };
                s.way * push + (gap - s.way * 0.24) * 6. + flat(v) * 0.32
            }
        };
        Some(("turn", r.pos + run / 3.6))
    }
    /// Which way the boot plays the ball.
    pub(super) fn swerve_way(&self, i: usize) -> Option<V> {
        let s = self.swerving(i)?;
        let turning = s.step == Step::Away
            || s.step == Step::Brake && self.players[i].vel.length() < Swerve::SLOW;
        Some(if turning { s.way } else { s.from })
    }
    /// The carrier has touched the ball: go on to the next step. Returns the
    /// velocity the ball should leave with.
    pub(super) fn swerve_touch(&mut self, i: usize) -> Option<V> {
        let s = self.swerving(i)?;
        let speed = self.players[i].vel.length();
        let (step, out) = match s.step {
            // Take the pace off, so that the ball stays with the braking feet.
            Step::Ready => {
                self.data.mechanics.turns[i / self.field.n] += 1;
                (Step::Brake, s.from * speed * 0.68)
            }
            Step::Brake if speed < Swerve::SLOW => {
                // The body still drifts the old way for a moment.
                (Step::Away, s.way * 3.6 + s.from * speed * 0.35)
            }
            Step::Brake => return Some(s.from * speed * 0.68),
            Step::Away => return None,
        };
        self.swerve = Some(Swerve {
            step,
            tick: self.tick,
            ..s
        });
        Some(out)
    }
    /// A defender who bought it keeps running the old way.
    pub(super) fn wrong_footed(&self, j: usize) -> Option<V> {
        let s = self.swerve.filter(|s| s.victim == j && s.sold)?;
        let age = self.tick - s.tick;
        let late = match s.step {
            Step::Ready => false,
            Step::Brake => true,
            Step::Away => age < 24,
        };
        late.then(|| self.players[j].pos + self.players[j].vel * 0.28)
    }
    pub(super) fn settle_swerve(&mut self, p: V) {
        let Some(s) = self.swerve else { return };
        let age = self.tick - s.tick;
        let kept = self.owner == Some(s.player);
        let over = match s.step {
            Step::Ready => age > 36,
            Step::Brake => age > 72,
            Step::Away => age >= Swerve::AWAY,
        };
        if kept && !over {
            return;
        }
        if s.step == Step::Away && kept {
            let gap = self.players[s.victim].pos - flat(p);
            let behind = gap.length() > 3. || gap.length() > 1.5 && gap.dot(s.way) < 0.;
            self.data.mechanics.turns_won[s.player / self.field.n] += u32::from(behind);
        }
        self.swerve = None;
    }
}
