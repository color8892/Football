//! A cross that would go in if nobody met it. The keeper otherwise sets for
//! the header of the receiver and stays there while the ball rolls past.
use super::*;
use aerial::contest::GUARD;

/// Sideways reach without a step (m) and time to read and set off (s).
const ARMS: f32 = 0.7;
const START: f32 = 0.30;
/// Leave the angle on the header this much before it is too late (s).
const SPARE: f32 = 0.18;

impl Match {
    /// Where and when the ball passes a line this far in front of the goal
    /// on its present flight, if that flight ends between the posts.
    fn untouched(&self, team: usize, mut p: V, mut v: V, step: f32) -> Option<(V, f32)> {
        let f = self.field;
        let d = f.dir(team);
        let mut w = self.spin;
        let mut met = None;
        for k in 0..5 * HZ / 2 {
            v += (flight::acceleration(v, w) - UP * 9.81) * DT;
            w *= 1. / (1. + 0.18 * DT);
            p += v * DT;
            if p.y < R && v.y < 0. {
                p.y = R;
                v = if v.y < -0.6 {
                    V::new(v.x * 0.85, -v.y * 0.48, v.z * 0.85)
                } else {
                    flat(v) * (1. - 0.4 * DT)
                };
            }
            let depth = f.z + p.dot(d);
            if met.is_none() && depth <= step {
                met = Some((p, (k + 1) as f32 * DT));
            }
            if depth <= 0. {
                return met.filter(|_| p.x.abs() < 3.66 + R && p.y < 2.44 + R);
            }
        }
        None
    }

    /// Leave the angle on the expected header and cover the ball itself, as
    /// late as the way there allows. Only what can be seen now counts.
    pub(in super::super) fn mind_cross(&self, i: usize, p: V, v: V) -> Option<V> {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        if !i.is_multiple_of(f.n)
            || !self.aerial(team, GUARD)
            || !self.full_physics
            || self.crossing.is_none()
            || self.last / f.n == team
            || self.owner.is_some()
            || self.trial.is_some()
            || self.pilot[i].is_some()
            || self.high_ball.is_some_and(|c| c.player == i)
            || self.header_read.is_some()
            || self.jump[i].is_some()
            || v.dot(d) > -2.
            || self.tick < self.since + 14
        {
            return None;
        }
        let r = self.players[i];
        let step = (f.z + r.pos.dot(d)).clamp(0.55, 2.05);
        let (at, left) = self.untouched(team, p, v, step)?;
        let x = at.x.clamp(-3.45, 3.45);
        let pace = 5.2 * self.skills[i].pace * self.data.fitness[i].capacity();
        let need = START + ((x - r.pos.x).abs() - ARMS).max(0.) / pace;
        (left < need + SPARE).then(|| d * (step - f.z) + V::X * x)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::env::{Env, Start};
    use super::*;
    use delivery::winger::Serve;

    /// Red's keeper faces a low ball across the box after blue's cross.
    fn crossed(team: usize, guard: bool) -> (Match, V, V) {
        let mut m = Match::new(Options {
            size: 11,
            composure: true,
            ..Options::default()
        });
        m.aerial_ai = [if guard { GUARD } else { 0 }; 2];
        m.full_physics = true;
        let d = m.field.dir(team);
        m.tick = 1000;
        m.since = 900;
        m.owner = None;
        m.trial = None;
        m.high_ball = None;
        m.header_read = None;
        m.last = m.field.n * (1 - team) + 8;
        m.crossing = Some(1.);
        m.spin = V::ZERO;
        let k = team * m.field.n;
        m.players[k].pos = -d * (m.field.z - 1.5) + V::X * 2.2;
        m.players[k].vel = V::ZERO;
        let p = -d * (m.field.z - 6.) + V::X * 4.5 + UP * R;
        (m, p, V::X * -10. - d * 9.)
    }

    #[test]
    fn keeper_covers_a_ball_that_nobody_meets() {
        for team in 0..2 {
            let (m, p, v) = crossed(team, true);
            let at = m.mind_cross(team * 11, p, v).expect("still on the header");
            assert!(at.x < 1.5, "{at}");
            assert!((m.field.z + at.dot(m.field.dir(team)) - 1.5).abs() < 0.1);
            // Outfield players keep their own duties.
            assert!(m.mind_cross(team * 11 + 1, p, v).is_none());
        }
    }

    #[test]
    fn keeper_stays_on_the_header_until_it_is_time() {
        let (m, p, v) = crossed(1, false);
        assert!(m.mind_cross(11, p, v).is_none());
        let (mut m, p, v) = crossed(1, true);
        // Wide of the goal, going away, or a long way off.
        assert!(m.mind_cross(11, p, V::X * 10. + v.z * V::Z).is_none());
        assert!(m.mind_cross(11, p, -v).is_none());
        let far = p - v * 1.2;
        assert!(m.mind_cross(11, far + UP, v).is_none());
        // Reaction time, and a ball somebody has.
        m.since = m.tick - 5;
        assert!(m.mind_cross(11, p, v).is_none());
        m.since = 900;
        m.owner = Some(8);
        assert!(m.mind_cross(11, p, v).is_none());
    }

    #[test]
    fn straight_cross_is_kept_out_by_the_gloves() {
        let mut goals = [0; 2];
        for seed in [22, 23, 84, 87] {
            for (on, goals) in goals.iter_mut().enumerate() {
                let c = Options {
                    size: 11,
                    seconds: 60,
                    seed: 50_000 + seed,
                    blue: Style::Wide,
                    aerial_ai: aerial::contest::AERIAL_AI,
                    ..Options::default()
                };
                let e = Env::new(c, Start::Wing(3), false).unwrap();
                let mut s = e.sim().fork();
                s.m.aerial_ai[1] |= if on == 1 { GUARD } else { 0 };
                let (i, ball) = (s.m.owner.unwrap(), s.ball().translation());
                assert!(s.m.book(i, ball, Serve::new(0.35, 0, 0, 1.1).unwrap()));
                for _ in 0..500 {
                    s.advance();
                }
                *goals += s.m.data.score[0];
            }
        }
        assert_eq!(goals[0], 4);
        assert!(goals[1] <= 1, "{goals:?}");
    }
}
