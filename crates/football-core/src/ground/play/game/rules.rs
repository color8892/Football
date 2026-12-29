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
