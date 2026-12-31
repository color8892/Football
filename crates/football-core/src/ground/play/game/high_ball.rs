//! Intercept a high delivery before it reaches a forward. Commit to a run
//! using the same drag, Magnus and spin decay as set-piece takers. A plan
//! never reserves the ball: only the first swept collider wins.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) struct Claim {
    pub player: usize,
    pub meet: u32,
    pub ball: V,
    pub base: V,
}

impl Claim {
    pub(super) fn lift_off(self, tick: u32) -> bool {
        self.meet == tick + 34
    }
}

impl Match {
    pub(super) fn curls_toward_goal(&self, v: V, defending: V) -> bool {
        self.composure && v.x.abs() > 4. && self.spin.y * v.cross(-defending).y.signum() > 12.
    }

    /// Decide anew whether to come for the cross, unless already in the air.
    pub(super) fn claim_again(&mut self, team: usize, p: V, v: V) {
        if self.jump[team * self.field.n].is_none() {
            self.high_ball = self.high_claim(p, v);
        }
    }

    fn high_claim(&self, p: V, v: V) -> Option<Claim> {
        let f = self.field;
        let team = 1 - self.last / f.n;
        let i = team * f.n;
        let d = f.dir(team);
        let r = self.players[i];
        if self.legacy_physics
            || self.pilot[i].is_some()
            || f.gone(i)
            || self.aerial(team, aerial::contest::LINE)
            || self.owner.is_some()
            || self.trial.is_some()
            || self.held
            || self.fed == Some(team)
            || self.jump[i].is_some()
            || self.tick < self.recovery[i]
            || self.tick < self.keepers[team].recover
            || r.balance < 0.55
            || self.dead.is_some()
        {
            return None;
        }
        let cap = self.data.fitness[i].capacity();
        // 34 ticks between takeoff and the intended glove contact. Try
        // a slightly lower meeting point if the first one is out of reach.
        let peak = 1.86 + 0.46 * cap * cap;
        // Read the spin of the actual incoming ball. A cross curling into
        // the goalmouth may pass outside the keeper's reach at peak height
        // but cross the runway a fraction later. Sample the descent more
        // closely before leaving this ball for the centre backs.
        let heights: &[f32] = if self.curls_toward_goal(v, d) {
            &[peak, (peak + 2.03) * 0.5, 2.03, 1.86]
        } else {
            &[peak, 2.03]
        };
        for &height in heights {
            let Some((at, t)) = setpiece::drop_point(p, v, self.spin, height) else {
                continue;
            };
            let depth = f.z + at.dot(d);
            if height != peak && height != 2.03 && (depth > 7.5 || at.x.abs() > 5.) {
                continue;
            }
            if !(0.46..=2.25).contains(&t)
                || !(0.72..=10.).contains(&depth)
                || at.x.abs() > 9.5
                || !self.handles(team, at)
            {
                continue;
            }
            let base = at - d * 0.27;
            let offset = base - r.pos;
            let along = r.vel.dot(offset.normalize_or_zero());
            let acceleration = 10.5 * cap;
            let pace = 5.8 * cap * self.skills[i].pace;
            // Read the flight for 0.12s. No further acceleration after launch.
            let run = (t - 0.12 - 34. * DT).max(0.);
            let build = run.min(((pace - along) / acceleration).max(0.));
            let reach = along * t + acceleration * build * (t - 0.12 - build * 0.5);
            if offset.length() > reach + 0.33 {
                continue;
            }
            if self.match_tuning && !self.claim_window(i, at, t) {
                continue;
            }
            return Some(Claim {
                player: i,
                meet: self.tick + (t * HZ as f32).round() as u32,
                ball: at + UP * height,
                base,
            });
        }
        None
    }

    pub(super) fn read_high_ball(&mut self, p: V, v: V) {
        if self.full_physics {
            self.read_header();
        }
        let started = self.routine.as_ref().is_some_and(|r| {
            r.kicked == self.tick.checked_sub(1)
                && r.kicked.is_some()
                && matches!(r.kind, "corner" | "cross")
        });
        if started || self.crossing.is_some() && self.tick == self.since + 1 {
            self.high_ball = self.high_claim(p, v);
        }
        if let Some(c) = self.high_ball {
            let i = c.player;
            if self.tick > c.meet + 10
                || self.owner.is_some()
                || self.trial.is_some()
                || self.pilot[i].is_some()
                || self.fed == Some(i / self.field.n)
                || self.tick < self.recovery[i]
                || self.players[i].balance < 0.40
            {
                self.high_ball = None;
            }
        }
        if self.realistic_physics {
            self.read_challenge(p, v);
        }
    }

    pub(super) fn intercept_for(&self, i: usize) -> Option<Claim> {
        self.high_ball
            .filter(|c| c.player == i && self.tick >= self.since + 14)
    }
}

// A fist swings out and across the ball. An off-centre hit retains some
// incoming motion. A glancing touch cannot always clear the penalty area.
pub(super) fn punch(velocity: V, runner: Runner, normal: V, face: V, side: f32) -> V {
    let away = (face + V::X * side * 0.65 + UP * 0.42).normalize();
    let push = (away + normal * 0.50).normalize();
    let fist = runner.vel * 0.45 + away * (6. + 3. * runner.balance);
    let impulse = header::contact_impulse(velocity - fist, push, 0.32, 2.6);
    let tangent = velocity - push * velocity.dot(push);
    (velocity + impulse / MASS - tangent * 0.32).clamp_length_max(23.)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Reach the committed jump in an ordinary 11v11 match. Keep the physics
    // world intact so an altered flight can miss a real pair of hands.
    fn jumping(seed: u32, from: u32) -> (Sim, Claim) {
        let mut sim = Sim::new(Options {
            size: 11,
            seconds: 300,
            seed,
            blue: Style::Wide,
            red: Style::Wide,
            ..Default::default()
        })
        .unwrap();
        while sim.tick < (from + 5) * HZ {
            sim.advance();
            if let Some(c) = sim.m.high_ball
                && sim.tick > from * HZ
                && sim.m.jump[c.player] == Some(sim.m.tick)
            {
                assert!(c.lift_off(sim.m.tick));
                return (sim, c);
            }
        }
        panic!("missing keeper jump at seed {seed}");
    }

    #[test]
    fn clean_and_contested_crosses_require_a_real_glove_contact() {
        for (seed, from, action) in [(117, 218, "catch"), (96, 112, "punch")] {
            let (mut sim, c) = jumping(seed, from);
            let start = sim.m.data.contacts.len();
            while sim.tick < c.meet + 10 && sim.m.data.contacts.len() == start {
                sim.advance();
            }
            let m = &sim.m;
            let hit = &m.data.contacts[start];
            assert_eq!((hit.action, hit.player), (action, c.player));
            assert!(hit.part.ends_with("glove") && hit.ball[1] > 2.2);
            assert!(
                (V::from_array(hit.ball).distance(V::from_array(hit.center)) - 0.205).abs()
                    < 0.00012
            );
            assert_eq!(m.held, action == "catch");
            let team = c.player / 11;
            if m.held {
                assert_eq!(m.owner, Some(c.player));
                assert!(m.data.mechanics.claim_catches[team] >= 1);
            } else {
                assert!(m.data.mechanics.claim_punches[team] >= 1);
                assert!(V::from_array(hit.after).dot(m.field.dir(team)) > 0.);
            }
        }
    }

    #[test]
    fn a_deflection_after_takeoff_can_beat_the_keeper() {
        let (mut sim, c) = jumping(14, 98);
        let start = sim.m.data.contacts.len();
        let velocity = sim.m.players[c.player].vel;
        let ball = &mut sim.world.bodies[sim.id];
        ball.set_linvel(ball.linvel() + UP * 8., true);
        // Keep horizontal momentum until the other runner arrives. Their
        // subsequent body contact can still displace the keeper in mid-air.
        let impacts = sim.m.data.mechanics.aerial_impacts[c.player / 11];
        while sim.tick < c.meet + 14 {
            sim.advance();
            if sim.m.data.mechanics.aerial_impacts[c.player / 11] == impacts {
                assert!(sim.m.players[c.player].vel.distance(velocity) < 0.001);
            }
        }
        assert!(!sim.m.held && sim.m.high_ball.is_none());
        assert!(
            !sim.m.data.contacts[start..]
                .iter()
                .any(|hit| hit.player == c.player)
        );
        assert_ne!(sim.m.data.mechanics.aerial_impacts[c.player / 11], impacts);
        assert!(sim.m.players[c.player].vel.distance(velocity) > 0.25);
    }

    #[test]
    fn trajectory_uses_spin_and_rejects_unreachable_or_illegal_claims() {
        let mut m = super::super::tests::open_play();
        m.owner = None;
        let d = m.field.dir(1);
        let at = -d * (m.field.z - 3.);
        m.players[11] = Runner::new(at, d, 0);
        let p = at + V::X * 17. + UP * R;
        let v = setpiece::launch(p, at + UP * 2.32, 1.35, V::ZERO);
        let straight = m.high_claim(p, v).unwrap();
        m.spin = UP * 36.;
        let curled = m.high_claim(p, v).unwrap();
        assert!(curled.ball.distance(straight.ball) > 0.20);
        m.fed = Some(1);
        assert!(m.high_claim(p, v).is_none());
        m.fed = None;
        m.pilot[11] = Some(Command::default());
        assert!(m.high_claim(p, v).is_none());
        m.pilot[11] = None;
        m.legacy_physics = true;
        assert!(m.high_claim(p, v).is_none());
        m.legacy_physics = false;
        m.players[11].pos += V::X * 12.;
        assert!(m.high_claim(p, v).is_none());
    }
}
