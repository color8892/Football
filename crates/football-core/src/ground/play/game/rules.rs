//! Decisions for the small-sided simulation. All distances are metres.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Restart {
    pub kind: &'static str,
    pub team: usize,
    pub spot: V,
}
impl Restart {
    pub fn new(kind: &'static str, team: usize, spot: V) -> Self {
        Self {
            kind,
            team,
            spot: flat(spot) + UP * R,
        }
    }
}
impl Pitch {
    // Intersect the two whole-ball planes in temporal order near a corner.
    pub fn boundary(self, p: V, q: V, last: usize) -> Option<Restart> {
        let crossing = |a: f32, b: f32, line: f32| {
            if b.abs() > line + R && a.abs() <= line + R {
                ((line + R) * b.signum() - a) / (b - a)
            } else {
                f32::INFINITY
            }
        };
        let end = crossing(p.z, q.z, self.z);
        let side = crossing(p.x, q.x, self.x);
        if !end.is_finite() && !side.is_finite() {
            return None;
        }
        let hit = p.lerp(q, end.min(side));
        if side < end {
            return Some(Restart::new(
                "throw",
                1 - last,
                V::new(self.x * q.x.signum(), R, hit.z.clamp(-self.z, self.z)),
            ));
        }
        let defending = usize::from(q.z * self.dir(0).z > 0.);
        if goal::inside(hit) {
            return Some(Restart::new("goal", defending, V::ZERO));
        }
        Some(if last == defending {
            Restart::new(
                "corner",
                1 - last,
                V::new(hit.x.signum() * self.x, R, q.z.signum() * self.z),
            )
        } else {
            Restart::new("goal_kick", defending, V::Z * q.z.signum() * (self.z - 5.5))
        })
    }
    pub fn foul(self, team: usize, p: V) -> Restart {
        let dir = self.dir(team);
        if p.dot(dir) > self.z - self.area() && p.x.abs() < self.box_width() {
            Restart::new("penalty", team, dir * (self.z - 11.))
        } else {
            Restart::new("free_kick", team, p)
        }
    }
    /// Depth a player of `team` may occupy without being offside.
    pub fn line(self, team: usize, p: V, players: &[Runner]) -> f32 {
        let dir = self.dir(team);
        let mut first = f32::NEG_INFINITY;
        let mut second = first;
        for i in self.ids(1 - team) {
            let d = players[i].pos.dot(dir);
            if d > first {
                second = first;
                first = d;
            } else {
                second = second.max(d);
            }
        }
        second.max(p.dot(dir)).max(0.)
    }
    pub fn offside(self, team: usize, p: V, players: &[Runner]) -> u32 {
        let dir = self.dir(team);
        let line = self.line(team, p, players);
        let mut mask = 0;
        for i in self.ids(team) {
            if players[i].pos.dot(dir) > line + 0.001 {
                mask |= 1 << i;
            }
        }
        mask
    }
}
/// Speed at which `a` runs into `b`.
pub(super) fn closing(a: Runner, b: Runner) -> f32 {
    (a.vel - b.vel).dot((b.pos - a.pos).normalize_or_zero())
}
pub(super) fn reckless(a: Runner, b: Runner) -> bool {
    let axis = (b.pos - a.pos).normalize_or_zero();
    let closing = closing(a, b);
    closing > 5.8 || (closing > 3. && b.face.dot(axis) > 0.55)
}

/// Judge the pre-impact run, before either player is pushed out of overlap.
/// Distances are in metres, speeds are the components into the collision in
/// m/s. The same test applies on either side of the penalty-area line.
pub(super) fn charge(
    challenger: Runner,
    carrier: Runner,
    ball: V,
    realism_pass: bool,
    in_control: bool,
    played_first: bool,
) -> bool {
    if !realism_pass {
        return reckless(challenger, carrier) && challenger.pos.distance(flat(ball)) > 0.56;
    }

    let axis = (carrier.pos - challenger.pos).normalize_or_zero();
    let drive = challenger.vel.dot(axis);
    let speed = drive - carrier.vel.dot(axis);
    // Relative speed alone also catches a dribbler running into a planted
    // defender. Require a material contribution along the impact normal.
    if speed <= 3. || drive < 2.5 || drive < 0.38 * speed {
        return false;
    }
    // A dangerous follow-through is not excused by an earlier ball touch.
    if speed > 9.5 || (speed > 6.5 && drive > 6.) {
        return true;
    }
    let to_ball = flat(ball) - challenger.pos;
    let reachable = ball.y < 0.75 && to_ball.length() <= 0.88;
    let aligned = reachable && to_ball.dot(challenger.vel) > 0.;
    let back = carrier.face.dot(axis) > 0.6;
    let balanced = challenger.balance >= 0.7;
    // Side contact between runners moving together can be firm. The
    // challenger still needs a play on the ball and control of their body.
    let shoulder = carrier.face.dot(axis).abs() < 0.5
        && challenger.face.dot(axis).abs() < 0.5
        && carrier.face.dot(challenger.face) > 0.55;
    if shoulder && balanced && (reachable || played_first) {
        return false;
    }

    // A ball beyond the carrier is not a clear tackling lane through their
    // back. Reaching it *beside* the carrier or already having played it
    // allows more contact, particularly during a contested first touch.
    let clear = aligned && (!back || to_ball.dot(axis) < 0.35);
    let allowance = if played_first {
        1.6
    } else if clear {
        if in_control { 0.95 } else { 1.35 }
    } else {
        0.
    };
    let threshold = if back { 3.45 } else { 5.8 };
    let limit = threshold + allowance - if balanced { 0. } else { 0.4 };
    // A passer can run across a closing player after releasing the ball.
    // Outside a rear impact, a clash driven mainly by the passer is legal.
    let initiating = back || drive >= speed * if in_control { 0.48 } else { 0.55 };
    initiating && speed > limit
}

#[cfg(test)]
mod tests;
