//! Choose a controllable approach before contact. Steering and ground grip
//! still determine the acceleration actually available to a player.
use super::*;

impl Match {
    fn caution(&self, i: usize) -> f32 {
        let warned = self.booked(i) || self.notes.due.iter().any(|&(j, _)| i == j);
        let repeats = self.notes.fouls[i].min(3) as f32;
        (0.35 * self.data.fitness[i].fatigue()
            + 0.12 * repeats
            + if warned { 0.60 } else { 0. }
            + 0.28 * (1. - self.players[i].balance))
            .min(1.)
    }

    pub(super) fn approach_press(&self, i: usize, mut wish: V, acceleration: f32) -> V {
        let n = self.field.n;
        let challenger = self.players[i];
        let receiving = self.owner.or(self.trial.map(|t| t.0));
        // Until the pass is settled, the previous carrier may still be in
        // the path of a player trying to close down the receiver.
        let passer = (self.owner.is_none()
            && self.tick.saturating_sub(self.since) < 48
            && Some(self.last) != receiving)
            .then_some(self.last);
        for other in [receiving, passer].into_iter().flatten() {
            if other / n == i / n || self.field.gone(other) {
                continue;
            }
            let r = self.players[other];
            let gap = r.pos - challenger.pos;
            if gap.length_squared() > 8. * 8. {
                continue;
            }
            let axis = gap.normalize_or_zero();
            let drive = wish.dot(axis);
            if drive <= 0. {
                continue;
            }
            let relative = wish - r.vel;
            let closing = relative.dot(axis);
            if closing <= 0. {
                continue;
            }
            let distance = gap.length();
            let rear = r.face.dot(axis) > 0.42;
            let caution = self.caution(i);
            let box_risk = r.pos.dot(self.field.dir(i / n)) < self.field.area() + 2. - self.field.z
                && r.pos.x.abs() < self.field.box_width() + 2.;
            // Passing alongside a runner is safe. Check both current and
            // intended trajectories so a late cut cannot cancel braking.
            let miss =
                |v: V| (gap - v * (gap.dot(v) / v.length_squared().max(0.01)).max(0.)).length();
            if miss(relative).min(miss(challenger.vel - r.vel)) > duel::WIDTH + 0.34 {
                continue;
            }
            let terminal = if rear {
                1.65
            } else if box_risk {
                3.45
            } else {
                4.35
            };
            let terminal = terminal * (1. - 0.45 * caution);
            // Reserve one gait response before the next loaded foot can
            // brake. Use actual relative motion as well as intended pace.
            let incoming = (challenger.vel - r.vel).dot(axis).max(0.);
            let delay = 0.08 + 0.10 * caution;
            let room = (distance - duel::WIDTH - 0.20 - incoming * delay).max(0.);
            let decel = acceleration * (0.55 - 0.17 * caution);
            let safe = (terminal * terminal + 2. * room * decel).sqrt();
            wish -= axis * (closing - safe).clamp(0., drive);
        }
        wish
    }

    /// Cover the quickest central route after a turnover. Do not use the
    /// ball presser or either of the two assigned markers as the spare.
    pub(super) fn cover_break(&self, team: usize, ball: V, out: &mut Defence) {
        let f = self.field;
        let dir = f.dir(1 - team);
        let depth = ball.dot(dir);
        if self.styles[team] != Style::Press
            || depth > f.z - 22.
            || out.cover.is_some()
            || out.marks[2].is_some()
        {
            return;
        }
        let outlet = out
            .marks
            .iter()
            .flatten()
            .map(|(_, at)| at.dot(dir))
            .fold(depth, f32::max);
        let line = (outlet + 3.8).max(depth + 8.).clamp(0., f.z - 10.);
        let spot = f.clamp(dir * line + V::X * (ball.x * 0.26));
        let cost = |i: usize| {
            let r = self.players[i];
            let continuity = if self.roles[i] == "cover" && self.targets[i].distance(spot) < 4. {
                2.
            } else {
                0.
            };
            (r.pos + r.vel * 0.3).distance(spot) / self.data.fitness[i].capacity() - continuity
        };
        out.cover = f
            .ids(team)
            .skip(1)
            .filter(|&i| {
                self.pilot[i].is_none() && self.tick >= self.recovery[i] && Some(i) != out.ball
            })
            .filter(|&i| out.marks.iter().flatten().all(|m| m.0 != i))
            .filter(|&i| {
                f.anchor(i).dot(dir) > 0.24 * f.z && self.players[i].pos.distance(spot) < 24.
            })
            .min_by(|&a, &b| cost(a).total_cmp(&cost(b)))
            .map(|i| (i, spot));
    }

    /// Exchange a risky tackle for a fresh teammate's close-down if the
    /// two would arrive within a stride or two of each other.
    pub(super) fn pressing_cost(&self, i: usize, ball: V) -> f32 {
        let r = self.players[i];
        let dist = (r.pos + r.vel * 0.18).distance(ball);
        dist + if self.winded[i] { 6. } else { 0. } + self.caution(i) * 3.2
    }
}
