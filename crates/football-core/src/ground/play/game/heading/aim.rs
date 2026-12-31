//! A chosen target for a header, apart from the direction of the run. It
//! only sets where the neck tries to send the ball: the turn it can make and
//! the impulse of the contact are the same as for any other header.
use super::*;

/// The aim is fixed this long before the expected contact (s). The neck
/// reverses its swing shortly after.
pub(in super::super) const LOCK: f32 = 0.10;
/// Farther out an aim at goal is ignored (m).
const RANGE: f32 = 22.;
/// Targets span the goalmouth, just inside the posts and the bar (m).
const WIDE: f32 = 3.35;
const LOW: f32 = 0.20;
const HIGH: f32 = 2.15;

/// Point of the goalmouth from the attacker's side: `x` from the left (-1)
/// to the right (1) post, `y` from the ground (-1) to the bar (1).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Aim {
    x: f32,
    y: f32,
}
impl Aim {
    pub fn new(x: f32, y: f32) -> Option<Self> {
        (x.is_finite() && y.is_finite()).then(|| Self {
            x: x.clamp(-1., 1.),
            y: y.clamp(-1., 1.),
        })
    }
}

impl Match {
    /// Seconds from the expected contact of a header under way.
    pub(in super::super) fn header_clock(&self, i: usize) -> Option<f32> {
        if let Some(start) = self.jump[i] {
            return Some((self.tick - start) as f32 * DT - 0.30);
        }
        self.approach_for(i)
            .map(|a| (self.tick as i64 - a.attempt.meet as i64) as f32 * DT)
    }

    /// Take over the ordered aims, except of those about to meet the ball.
    pub(in super::super) fn lock_aims(&mut self) {
        for i in 0..self.aims.len() {
            if self.header_clock(i).is_none_or(|t| t < -LOCK) {
                self.aims[i] = self.header_order(i).and_then(|c| c.aim);
            }
        }
        self.place_headers();
        self.aim_finish();
        self.relay_headers();
    }

    pub(in super::super) fn aim_point(&self, i: usize, p: V) -> Option<V> {
        let aim = self.aims[i]?;
        // A pass to a teammate has a target already.
        if self.header_order(i).is_some_and(|c| c.act == Act::Pass) {
            return None;
        }
        let f = self.field;
        let d = f.dir(i / f.n);
        let goal = d * f.z;
        (goal.distance(flat(p)) < RANGE).then(|| {
            let height = LOW + (HIGH - LOW) * (aim.y + 1.) * 0.5;
            goal + V::X * (aim.x * WIDE * d.z) + UP * height
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use env::{Env, Start, TEAM};

    /// First header of blue in one practice service: tick, direction seen from the
    /// attacking side, and where the header stood. `late` replaces the
    /// order from that tick on.
    fn header(
        seed: u32,
        aim: Option<Aim>,
        late: Option<(u32, Option<Aim>)>,
    ) -> Option<(u32, V, V)> {
        let c = Options {
            size: TEAM,
            seconds: 5,
            seed,
            aerial_ai: 61,
            ..Default::default()
        };
        let mut e = Env::new(c, Start::Header(1), false).unwrap();
        while !e.done() {
            let m = e.game();
            let aim = late.filter(|l| m.tick >= l.0).map_or(aim, |l| l.1);
            let order = Command {
                aim,
                ..Default::default()
            };
            e.assist(&[Some(order); 2 * TEAM]);
            let m = e.game();
            if let Some(c) = m
                .data
                .contacts
                .iter()
                .find(|c| c.action == "header" && c.player < TEAM)
            {
                let d = m.field.dir(0);
                let out = V::from_array(c.after).normalize();
                return Some((
                    c.tick,
                    V::new(out.x * d.z, out.y, out.dot(d)),
                    V::from_array(c.center),
                ));
            }
        }
        None
    }

    #[test]
    fn only_the_aim_changes_and_the_ball_follows_it() {
        let aims = [(-1., 0.), (1., 0.), (0., -1.), (0., 1.)].map(|(x, y)| Aim::new(x, y));
        let mut seen = 0;
        let mut side = 0.;
        let mut lift = 0.;
        for seed in 1..=12 {
            let [l, r, low, high] = aims.map(|a| header(seed, a, None));
            let (Some(l), Some(r), Some(low), Some(high)) = (l, r, low, high) else {
                continue;
            };
            // The same run and nearly the same head position at contact.
            assert!(l.0.abs_diff(r.0) <= 3 && l.2.distance(r.2) < 0.15);
            side += r.1.x - l.1.x;
            lift += high.1.y - low.1.y;
            seen += 1;
        }
        assert!(seen >= 6, "{seen}");
        let n = seen as f32;
        assert!(side / n > 0.05 && lift / n > 0.02, "{side} {lift} {n}");
    }

    #[test]
    fn the_impact_record_shows_no_energy_from_nowhere() {
        let mut seen = 0;
        for (seed, power) in [(1, Power::Soft), (2, Power::Firm), (3, Power::Hard)] {
            let c = Options {
                size: TEAM,
                seconds: 12,
                seed,
                aerial_ai: 189,
                ..Default::default()
            };
            let mut e = Env::new(c, Start::Header(3), false).unwrap();
            let order = Command {
                power,
                ..Default::default()
            };
            while !e.done() {
                e.assist(&[Some(order); 2 * TEAM]);
            }
            for c in e.finish().outcome.contacts {
                if c.action != "header" {
                    continue;
                }
                let hit = c.heading.unwrap().impact.unwrap();
                // Seen from the forehead, which only receives the ball.
                let energy = |v: [f32; 3], w: [f32; 3]| {
                    let v = V::from_array(v) - V::from_array(hit.skin);
                    MASS * v.length_squared() + flight::INERTIA * V::from_array(w).length_squared()
                };
                let before = energy(c.before, hit.spin_before);
                assert!(energy(c.after, hit.spin_after) <= before * 1.001);
                seen += 1;
            }
        }
        assert!(seen > 3, "{seen}");
    }

    #[test]
    fn a_late_aim_changes_nothing() {
        let (left, right) = (Aim::new(-1., 0.), Aim::new(1., 0.));
        let mut seen = 0;
        for seed in 1..=8 {
            let Some(own) = header(seed, left, None) else {
                continue;
            };
            seen += 1;
            // Decisions last 12 ticks. This one falls inside the lock.
            assert_eq!(header(seed, left, Some((own.0 - 6, right))), Some(own));
        }
        assert!(seen >= 4);
    }

    #[test]
    fn targets_mirror_in_the_attacking_frame_and_stay_in_the_goalmouth() {
        assert!(Aim::new(f32::NAN, 0.).is_none());
        let aim = Aim::new(9., -9.).unwrap();
        assert_eq!((aim.x, aim.y), (1., -1.));
        let mut m = Match::new(Options {
            size: TEAM,
            ..Default::default()
        });
        for half in [0, 1] {
            m.field.half = half;
            for i in [9, 20] {
                let d = m.field.dir(i / TEAM);
                let p = d * (m.field.z - 8.);
                let at = |m: &mut Match, x| {
                    m.pilot[i] = Some(Command {
                        aim: Aim::new(x, -1.),
                        ..Default::default()
                    });
                    m.lock_aims();
                    m.aim_point(i, p).unwrap()
                };
                let (l, r) = (at(&mut m, -1.), at(&mut m, 1.));
                assert!((l.x + r.x).abs() < 1e-5 && r.x * d.z > 3.3 && r.x.abs() < 3.66);
                assert!((l.y - LOW).abs() < 1e-5 && (l.z - d.z * m.field.z).abs() < 1e-4);
                // Out of range, or an order to pass.
                assert!(m.aim_point(i, V::ZERO).is_none());
                m.pilot[i].as_mut().unwrap().act = Act::Pass;
                assert!(m.aim_point(i, p).is_none());
            }
        }
    }
}
