use super::*;
mod composure;
mod shot_line;
/// How a team sets up against a cross from the wing, before it is struck.
/// The default is the usual defence. Only where players run and how hard
/// changes: pace limits, stamina, traction and contacts stay the same.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wall {
    /// Stand in the way of the cross instead of going for the ball.
    pub block: bool,
    /// Two more players come back to mark in the box.
    pub crowd: bool,
    pub mark: Mark,
    pub read: Reading,
    /// Turn the brow to the ball before a header, as attackers do.
    pub face: bool,
}
/// How defenders tell which attacker will head a cross, and when.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Reading {
    /// From where the attackers are running now.
    #[default]
    Usual,
    /// From who can get to the flight first, given place, pace and direction.
    Reach,
    /// The same, and never go for a ball the attacker meets earlier.
    Strict,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mark {
    #[default]
    Usual,
    /// Run with the attacker, on the goal side.
    Behind,
    /// Run with the attacker, on the side of the ball.
    Before,
}
impl Wall {
    pub const COUNT: usize = 72;
    pub fn new(k: usize) -> Option<Self> {
        (k < Self::COUNT).then(|| Self {
            block: k & 1 != 0,
            crowd: k & 2 != 0,
            mark: [Mark::Usual, Mark::Behind, Mark::Before][k / 4 % 3],
            read: [Reading::Usual, Reading::Reach, Reading::Strict][k / 12 % 3],
            face: k / 36 != 0,
        })
    }
    /// The usual places, with or without squaring up to the ball.
    pub fn usual(square_up: bool) -> Self {
        Self {
            read: if square_up {
                Reading::Strict
            } else {
                Reading::Usual
            },
            face: square_up,
            ..Self::default()
        }
    }
    /// Pace of a marker (m/s), the runners in the box make 6.2.
    pub(super) fn pace(self) -> f32 {
        if self.mark == Mark::Usual { 4.2 } else { 6.2 }
    }
}
/// Pressure and marking assignments in open play.
#[derive(Default)]
pub(super) struct Defence {
    /// Presses the ball instead of the nearest player.
    pub ball: Option<usize>,
    /// Follows the player overlapping the carrier.
    pub cover: Option<(usize, V)>,
    /// Wide deliveries use three zones. In the middle these follow receivers.
    /// The last two only come with `Wall::crowd`.
    pub marks: [Option<(usize, V)>; 5],
    /// Where the player on the ball shuts the cross.
    pub block: Option<V>,
}
impl Match {
    pub(super) fn defend(&self, team: usize, p: V) -> Defence {
        let f = self.field;
        let rival = 1 - team;
        let dir = f.dir(rival);
        let ball = flat(p);
        let mut out = Defence::default();
        let carrier = self
            .owner
            .filter(|&o| o / f.n == rival && !self.held && o % f.n != 0);
        let flank = carrier
            .and_then(|_| f.flank(rival, ball))
            .or(self.crossing.filter(|_| self.last / f.n == rival));
        let Some(s) = flank else {
            if self.match_tuning {
                self.screen_break(team, ball, carrier, &mut out);
            }
            if self.composure
                && self.styles[team] == Style::Press
                && carrier.is_some()
                && out.ball.is_none()
                && self.routine.is_none()
                && self.box_play.is_none()
                && self.press_trigger(team, ball)
            {
                out.ball = f
                    .ids(team)
                    .skip(1)
                    .filter(|&i| self.pilot[i].is_none() && self.tick >= self.recovery[i])
                    .min_by(|&a, &b| {
                        self.pressing_cost(a, ball)
                            .total_cmp(&self.pressing_cost(b, ball))
                    });
            }
            return out;
        };
        let free: Vec<_> = f
            .ids(team)
            .skip(1)
            .filter(|&i| self.tick >= self.recovery[i])
            .collect();
        // Staying in a job is worth a few metres, so jobs do not flicker.
        let keep = |i: usize, role: &str| if self.roles[i] == role { 2.5 } else { 0. };
        let past = carrier.and_then(|o| {
            f.ids(rival)
                .skip(1)
                .filter(|&j| j != o)
                .filter(|&j| {
                    let q = self.players[j].pos;
                    q.x * s > f.x * 0.3 && (q - ball).dot(dir) > -3. && q.distance(ball) < 28.
                })
                .min_by(|&a, &b| {
                    let gap = |j: usize| self.players[j].pos.distance_squared(ball);
                    gap(a).total_cmp(&gap(b))
                })
        });
        if let Some(j) = past {
            // Two defenders for two attackers, by the shortest total run. When
            // the runner goes past, the full back drops off with them and the
            // next player steps out to the ball.
            let r = self.players[j];
            let spot = r.pos + r.vel * 0.4 + dir * 1.6 - V::X * s * 0.7;
            let mut best = f32::MAX;
            for &h in &free {
                for &m in free.iter().filter(|&&m| m != h) {
                    let cost = self.players[h].pos.distance(ball)
                        + if self.winded[h] { 6. } else { 0. }
                        - keep(h, "press")
                        // The runner is at speed, so metres count for more here.
                        + self.players[m].pos.distance(spot) * 1.5
                        - keep(m, "cover");
                    if cost < best {
                        best = cost;
                        out.ball = Some(h);
                        out.cover = Some((m, spot));
                    }
                }
            }
        }
        if f.z - ball.dot(dir) > 24. && self.crossing.is_none() {
            return out;
        }
        let presser = out.ball.or_else(|| {
            free.iter().copied().min_by(|&a, &b| {
                let gap = |i: usize| self.players[i].pos.distance_squared(ball);
                gap(a).total_cmp(&gap(b))
            })
        });
        let wall = self.box_guard[team];
        if wall.block && carrier.is_some() {
            let box_ = dir * (f.z - 8.);
            out.ball = presser;
            out.block = Some(ball + (box_ - ball).normalize_or(dir) * 1.7);
        }
        let mut taken = [None; 5];
        let zones = f.zones(rival, s).map(|z| z.1);
        let more = [
            dir * (f.z - 9.) - V::X * s * 1.5,
            dir * (f.z - 14.) - V::X * s * 4.,
        ];
        let count = if wall.crowd { 5 } else { 3 };
        for (k, zone) in zones.into_iter().chain(more).take(count).enumerate() {
            // Take the attacker arriving there, or guard the space.
            let threat = f
                .ids(rival)
                .skip(1)
                .filter(|&j| Some(j) != carrier && Some(j) != past)
                .filter(|&j| !taken.contains(&Some(j)))
                .map(|j| (j, self.players[j].pos.distance(zone)))
                .filter(|x| x.1 < if k < 3 { 7. } else { 12. })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            taken[k] = threat.map(|x| x.0);
            let at = threat.map_or(zone, |(j, _)| {
                let r = self.players[j];
                r.pos + r.vel * 0.3
            });
            // Goal side, half a step towards the ball.
            let goal = dir * f.z;
            // Or in front of the runner, in the way of the cross.
            let front = self.aerial(team, aerial::contest::LANE);
            let (behind, before) = match wall.mark {
                Mark::Usual if front => (0.3, 1.3),
                Mark::Usual => (1., 0.5),
                Mark::Behind => (0.7, 0.3),
                Mark::Before => (0.2, 0.8),
            };
            let spot = at
                + (goal - at).normalize_or(dir) * behind
                + (ball - at).normalize_or_zero() * before;
            out.marks[k] = free
                .iter()
                .copied()
                .filter(|&i| Some(i) != presser && out.cover.is_none_or(|c| c.0 != i))
                .filter(|&i| out.marks.iter().flatten().all(|m| m.0 != i))
                .min_by(|&a, &b| {
                    let cost = |i: usize| self.players[i].pos.distance(spot) - keep(i, "mark");
                    cost(a).total_cmp(&cost(b))
                })
                .map(|i| (i, spot));
        }
        out
    }
}

impl Match {
    /// Keep the central backs behind a high outlet during sustained pressure.
    /// Only the fallback "support" run comes here, never a commanded run.
    pub(super) fn rest_defence(&self, i: usize, p: V, spot: V) -> V {
        let f = self.field;
        let team = i / f.n;
        let dir = f.dir(team);
        let base = f.anchor(i);
        if self.routine.is_some() || self.pilot[i].is_some() {
            return spot;
        }
        if self.styles[team] == Style::Counter {
            // Keep a short, staggered outlet between the press and the
            // front line. Do not sprint everyone beyond the next pass.
            if self.realism_pass
                && self.owner.is_some_and(|o| o / f.n == team && o % f.n != 0)
                && p.dot(dir) < 0.
                && base.dot(dir) < -0.12 * f.z
            {
                let depth = (spot - p).dot(dir);
                let support = if base.dot(dir) < -0.45 * f.z { 2. } else { 12. };
                return f.clamp(spot - dir * (depth - support).max(0.));
            }
            // When a high press traps the keeper, clear the central kick
            // corridor and stagger the pivot behind the first line of press.
            // Only unassigned supporting runs are changed, never the kick.
            if self.owner != Some(team * f.n)
                || p.dot(dir) > f.area() - f.z
                || base.dot(dir) > -0.30 * f.z
                || base.x.abs() > f.x * 0.5
                || !f
                    .ids(1 - team)
                    .skip(1)
                    .any(|j| self.players[j].pos.distance(flat(p)) < f.area())
            {
                return spot;
            }
            let side = if base.x.abs() < 0.5 {
                if p.x > 0. { -1. } else { 1. }
            } else {
                base.x.signum()
            };
            let back = base.dot(dir) < -0.48 * f.z;
            let width = if back {
                f.box_width() * 0.62
            } else {
                f.box_width() * 0.32
            };
            let depth = p.dot(dir) + f.area() * if back { 0.48 } else { 1.10 };
            return f.clamp(V::X * (p.x * 0.35 + side * width) + dir * depth);
        }
        if self.held
            || base.dot(dir) > -0.48 * f.z
            || base.x.abs() > f.x * 0.5
            || p.dot(dir) < 0.15 * f.z
        {
            return spot;
        }
        // A runner still in their own half is onside even if the line has
        // pushed past them. Leave a few metres to turn and contest a long pass.
        let outlet = f
            .ids(1 - team)
            .skip(1)
            .filter(|&j| self.players[j].pos.x.abs() < f.x * 0.65)
            .map(|j| (self.players[j].pos + self.players[j].vel * 0.35).dot(dir))
            .fold(f.z, f32::min);
        if outlet > 0.32 * f.z {
            return spot;
        }
        let cushion = if self.composure {
            // A quick outlet needs space to turn. Keep the far centre
            // back a stride deeper while the ball is on the opposite side.
            5.0 + if base.x * p.x < 0. && p.x.abs() > f.x * 0.35 {
                1.6
            } else {
                0.
            }
        } else {
            4.
        };
        let line = (outlet - cushion).clamp(-0.20 * f.z, 0.);
        let depth = spot.dot(dir).min(line);
        f.clamp(dir * depth + V::X * (base.x * 0.72 + p.x * 0.08))
    }
}

impl Match {
    /// On a turnover one player closes the ball; the others recover on the
    /// goal side of the outlet and the next central runner. Keep tracking
    /// through the pass rather than waiting for the receiver's first touch.
    fn screen_break(&self, team: usize, ball: V, carrier: Option<usize>, out: &mut Defence) {
        let f = self.field;
        let rival = 1 - team;
        let dir = f.dir(rival);
        let depth = ball.dot(dir);
        let transition = self.won.is_some_and(|t| self.tick - t < 6 * HZ);
        if self.control != Some(rival)
            || self.held
            || self.routine.is_some()
            || self.box_play.is_some()
            || self.crossing.is_some()
            || ball.x.abs() > f.x * 0.42
                && !(self.composure && transition && self.styles[team] == Style::Press)
            || (!transition && depth < f.z - 24.)
        {
            return;
        }
        let free = f
            .ids(team)
            .skip(1)
            .filter(|&i| self.tick >= self.recovery[i] && self.pilot[i].is_none());
        let distance = |i: usize| {
            if self.composure {
                return self.pressing_cost(i, ball);
            }
            let r = self.players[i];
            (r.pos + r.vel * 0.18).distance(ball) + if self.winded[i] { 6. } else { 0. }
        };
        // The loose-ball race has its own arrival estimate. Never change
        // that decision, even if the eventual winner is one of our markers.
        if carrier.is_some() {
            out.ball = free
                .clone()
                .min_by(|&a, &b| distance(a).total_cmp(&distance(b)));
        }
        let goal = dir * f.z;
        if self.realism_pass {
            self.guard_shot(team, ball, carrier, out);
        }
        let mut taken = [None; 2];
        for k in 0..2 {
            let threat = f
                .ids(rival)
                .skip(1)
                .filter(|&j| {
                    Some(j) != carrier && self.tick >= self.recovery[j] && !taken.contains(&Some(j))
                })
                .filter_map(|j| {
                    let r = self.players[j];
                    let at = r.pos + r.vel * 0.40;
                    let forward = at.dot(dir);
                    // Include late cutback runners, not midfielders left
                    // behind the play or wide attackers in separate lanes.
                    if at.x.abs() > f.x * 0.48 || forward < (depth - 7.).max(-0.28 * f.z) {
                        return None;
                    }
                    let danger = at.distance(goal) + 0.25 * at.distance(ball);
                    Some((j, at, danger))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2));
            let Some((j, at, _)) = threat else { break };
            taken[k] = Some(j);
            let cushion = ((f.z - at.dot(dir)) * 0.065).clamp(0.9, 3.6);
            let spot = f.clamp(
                at + (goal - at).normalize_or(dir) * cushion
                    + (ball - at).normalize_or_zero() * 0.35,
            );
            let cost = |i: usize| {
                let r = self.players[i];
                let change = if self.roles[i] == "mark" && self.targets[i].distance(spot) < 4. {
                    2.
                } else {
                    0.
                };
                (r.pos + r.vel * 0.30).distance(spot) - change
                    + if self.winded[i] { 1.5 } else { 0. }
            };
            out.marks[k] = free
                .clone()
                .filter(|&i| Some(i) != out.ball)
                .filter(|&i| out.cover.is_none_or(|(j, _)| j != i))
                .filter(|&i| out.marks.iter().flatten().all(|m| m.0 != i))
                .min_by(|&a, &b| cost(a).total_cmp(&cost(b)))
                .map(|i| (i, spot));
        }
        if self.composure && transition {
            self.cover_break(team, ball, out);
        }
    }
}

#[cfg(test)]
mod tests;

impl Match {
    /// Leave braking room when closing a carrier in our own box. Remove
    /// only the unsafe inward component of the requested velocity; cutting
    /// across the lane and retreating stay available. Steering, traction,
    /// collisions and the referee still use the actual motion.
    pub(super) fn contain_in_box(&self, i: usize, wish: V, acceleration: f32) -> V {
        let f = self.field;
        let team = i / f.n;
        if i.is_multiple_of(f.n) || self.pilot[i].is_some() || self.held {
            return wish;
        }
        if self.composure {
            return self.approach_press(i, wish, acceleration);
        }
        let Some(other) = self
            .owner
            .or(self.trial.map(|c| c.0))
            .or_else(|| {
                // Follow through on the braking step after the pass. The
                // previous carrier is still in the path of the challenge.
                (self.realism_pass
                    && self.tick.saturating_sub(self.since) < 48
                    && self.data.contacts.last().is_some_and(|c| {
                        c.player == self.last
                            && c.tick == self.since
                            && matches!(
                                c.action,
                                "pass"
                                    | "shot"
                                    | "cutback"
                                    | "cross"
                                    | "through"
                                    | "long"
                                    | "one_two"
                            )
                    }))
                .then_some(self.last)
            })
            .filter(|o| o / f.n != team)
        else {
            return wish;
        };
        let carrier = self.players[other];
        if carrier.pos.dot(f.dir(team)) > f.area() + 2. - f.z
            || carrier.pos.x.abs() > f.box_width() + 2.
        {
            return wish;
        }
        let gap = carrier.pos - self.players[i].pos;
        let distance = gap.length();
        if distance > 5. {
            return wish;
        }
        let toward = gap.normalize_or_zero();
        let relative = wish - carrier.vel;
        let closing = relative.dot(toward);
        // Allow a shorter, slower step when approaching from behind.
        let follow = carrier.face.dot(toward) > 0.4;
        let terminal: f32 = if follow { 1.6 } else { 3.1 };
        let clearance = (distance - duel::WIDTH - 0.22).max(0.);
        let safe = (terminal.powi(2) + 2. * acceleration * 0.65 * clearance).sqrt();
        // Never turn a stationary defender into a runner just because
        // the attacker is coming towards them.
        let brake = (closing - safe).min(wish.dot(toward)).max(0.);
        wish - toward * brake
    }
}

impl Match {
    /// Close the shooting lane at a controlled distance. A second presser
    /// screens the return lane instead of trying to make the same tackle.
    pub(super) fn jockey(&self, i: usize, ball: V, second: bool) -> Option<V> {
        let carrier = self.players[self.owner?];
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let goal = -d * f.z;
        let inside = (goal - ball).normalize_or(-d);
        let toward = (self.players[i].pos - ball).normalize_or(inside);
        let depth = f.z + ball.dot(d);
        if second {
            let lane = if self.players[i].pos.x < ball.x {
                -1.
            } else {
                1.
            };
            return Some(f.clamp(ball + inside * 2.1 + V::X * lane * 2.4));
        }
        // Keep chasing an exposed ball, a runner who has passed us or a
        // receiver turning away. Do not stand off an imminent shot.
        if (ball - carrier.pos).length() > 0.62
            || toward.dot(inside) < 0.25
            || carrier.face.dot(inside) < 0.25
            || self.strike.is_some()
        {
            return None;
        }
        let cushion = if depth < f.area() + 3. {
            0.78
        } else if f.flank(1 - team, ball).is_some() {
            // The midfield cushion would let a winger serve unopposed.
            // Close the angle from inside while still allowing a cutback.
            1.40
        } else if self.styles[team] == Style::Press && self.press_trigger(team, ball) {
            1.15
        } else {
            // Give ground to a controlled carry in midfield until there
            // is cover. Keep closing the lane rather than chasing a toe.
            (2.20 + 0.08 * (depth - f.area() - 3.)).clamp(2.2, 3.6)
        };
        Some(f.clamp(ball + inside * cushion + carrier.vel * 0.18))
    }
}

impl Match {
    /// Commit the second presser on a bad touch, a backed-up receiver or
    /// a nearby turnover. Otherwise hold the block and close with one player.
    pub(super) fn press_trigger(&self, team: usize, ball: V) -> bool {
        let f = self.field;
        let d = f.dir(team);
        if self.composure && ball.dot(d) > 0. && self.owner.is_some_and(|o| o / f.n != team) {
            // A second presser leaves space behind. Keep the block if
            // fewer than two outfield players cover the central outlet.
            let cover = f
                .ids(team)
                .skip(1)
                .filter(|&i| {
                    let at = self.players[i].pos;
                    self.tick >= self.recovery[i]
                        && at.x.abs() < f.x * 0.5
                        && (ball - at).dot(d) > 6.
                })
                .take(2)
                .count();
            if cover < 2 {
                return false;
            }
        }
        if ball.dot(d) < 0. || ball.x.abs() > f.x - 5. {
            return true;
        }
        if self
            .won
            .is_some_and(|tick| self.tick.saturating_sub(tick) < 3 * HZ)
            && f.ids(team)
                .skip(1)
                .any(|j| (self.players[j].pos - ball).length_squared() < 36.)
        {
            return true;
        }
        if let Some(o) = self.owner.or(self.trial.map(|c| c.0)) {
            let r = self.players[o];
            r.face.dot(d) > 0.25 || ball.distance(r.pos) > 0.65
        } else {
            self.pending.is_none()
        }
    }
}
