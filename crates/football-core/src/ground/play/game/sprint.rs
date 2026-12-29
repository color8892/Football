use super::*;
/// Off-ball sprint speeds at full fitness, m/s.
const ATTACK: f32 = 7.5;
const DEFENCE: f32 = 7.1;
/// Top speed with the ball, still slower than without it.
pub(super) const RUSH: f32 = 6.8;
impl Match {
    /// Open grass to run into with the ball at the feet, and the way through
    /// it. Harder to start than to keep up.
    pub(super) fn open_run(&self, i: usize, p: V) -> Option<V> {
        let f = self.field;
        let team = i / f.n;
        let r = self.players[i];
        let going = self.roles[i] == "rush";
        // A ball pushed ahead has to be caught up with first.
        if going && !self.held && p.distance(r.pos) > 0.75 {
            return Some(self.guard);
        }
        let (room, breath, pace) = if going {
            (5., 0.35, 0.)
        } else {
            (15., 0.65, 2.2)
        };
        if self.held
            || i.is_multiple_of(f.n)
            || self.winded[i]
            || self.data.fitness[i].burst < breath
            || r.vel.length() < pace
            // Settle the ball first.
            || !going && self.tick < self.since + 24
        {
            return None;
        }
        let ahead = f.heading(team, p);
        let mut best = None;
        let mut high = room;
        for angle in [0., 0.25, -0.25, 0.5, -0.5] {
            let way = Rotation::from_rotation_y(angle) * ahead;
            let end = p + way * room.min(8.);
            // Up to the shot when central, to the byline runs elsewhere.
            let last = if p.x.abs() < 9. { 2. } else { 9. };
            if end.x.abs() > f.x - 2. || end.dot(f.dir(team)) > f.z - last {
                continue;
            }
            // Distance to the first opponent who can step into the way.
            let clear = f
                .ids(1 - team)
                .filter_map(|j| {
                    let gap = self.players[j].pos - r.pos;
                    let on = gap.dot(way);
                    let off = (gap - way * on).length();
                    (on > -0.5 && off < 1.8 + on * 0.3).then_some(gap.length())
                })
                .fold(20., f32::min);
            // Straight on unless another way is clearly better.
            let worth = clear - angle.abs() * 6.;
            if clear >= room && worth > high - f32::from(angle == 0.) * 3. {
                high = worth;
                best = Some(way);
            }
        }
        best
    }
    /// Push the ball into space and run after it. Nobody owns the ball on the
    /// way, so it is only offered when the carrier should win the race.
    pub(super) fn knock(&self, i: usize, p: V) -> Option<Plan> {
        let f = self.field;
        let team = i / f.n;
        let r = self.players[i];
        let depth = p.dot(f.dir(team));
        if self.held
            || i.is_multiple_of(f.n)
            || self.roles[i] == "cut"
            || self.winded[i]
            || self.data.fitness[i].burst < 0.55
            || depth < -0.25 * f.z
            || r.vel.length() < 1.8
            // Nobody to get away from: just carry it.
            || self.closest(i) > 8.
        {
            return None;
        }
        let ahead = f.heading(team, p);
        let mut best = None;
        // Slightly generous: a close race is worth trying, and can be lost.
        let mut high = -0.1;
        for angle in [0., 0.3, -0.3, 0.6, -0.6] {
            let way = Rotation::from_rotation_y(angle) * ahead;
            for reach in [9., 6.5] {
                let target = p + way * reach;
                if target.x.abs() > f.x - 2. || target.dot(f.dir(team)) > f.z - 7. {
                    continue;
                }
                // Opponents need a moment to turn before they can chase.
                let rival = f
                    .ids(1 - team)
                    .map(|j| {
                        let q = self.players[j];
                        let pace = 6.6 * self.skills[j].pace;
                        0.3 + ((q.pos + q.vel * 0.3).distance(target) - 0.7).max(0.) / pace
                    })
                    .fold(f32::MAX, f32::min);
                let margin =
                    rival - (0.15 + reach / (6.2 * self.skills[i].pace)) - angle.abs() * 0.3;
                if margin > high && f.lane(p, target, team, &self.players) > 0.9 {
                    high = margin;
                    best = Some(Plan {
                        kind: "knock",
                        target,
                        receiver: Some(i),
                    });
                }
            }
        }
        best
    }
    /// Decide who sprints. A run is chosen, not automatic: it needs a reason,
    /// some distance to cover and breath to do it with.
    pub(super) fn choose_sprints(&mut self, p: V) {
        let f = self.field;
        for i in (0..2 * f.n).filter(|&i| !f.gone(i)) {
            let r = self.players[i];
            let dir = f.dir(i / f.n);
            let far = self.targets[i].distance(r.pos);
            let reason = match self.roles[i] {
                "burst" | "overlap" | "near" | "far" | "spot" | "run" | "break" => {
                    (self.targets[i] - r.pos).dot(dir) > 2.
                }
                "cover" | "mark" | "drop" => true,
                // Ball gone past: chase back when it matters.
                "press" | "contain" | "retreat" => {
                    let gap = r.pos - flat(p);
                    !self.held
                        && self.owner.is_some_and(|o| o / f.n != i / f.n)
                        && gap.dot(dir) > 1.
                        && gap.length() < 25.
                        && p.dot(dir) < 0.1 * f.z
                }
                _ => false,
            };
            if let Some(c) = self.pilot[i] {
                // Anybody goes flat out for a loose ball nearby.
                let loose = self.owner.is_none() && flat(p).distance(r.pos) < 15.;
                self.sprint[i] = c.sprint && self.roles[i] == "free" && (loose || !self.winded[i]);
                continue;
            }
            let going = self.sprint[i];
            self.sprint[i] = reason
                && !self.winded[i]
                && if going {
                    far > 1.5
                } else {
                    far > 8. && self.data.fitness[i].burst > 0.7 && self.tick >= self.ready[i]
                };
            if going && !self.sprint[i] {
                self.ready[i] = self.tick + 8 * HZ;
            }
            self.data.mechanics.sprints[i / f.n] += u32::from(self.sprint[i] && !going);
        }
    }
    /// Top speed for a player's job, before fatigue.
    pub(super) fn pace(&self, i: usize, usual: f32) -> f32 {
        let attack = matches!(
            self.roles[i],
            "burst" | "overlap" | "near" | "far" | "spot" | "run" | "break" | "free"
        );
        if self.sprint[i] {
            if attack { ATTACK } else { DEFENCE }
        } else if self.winded[i] && attack {
            // Spent: jog until the breath comes back.
            usual.min(4.4)
        } else {
            usual
        }
    }
}
