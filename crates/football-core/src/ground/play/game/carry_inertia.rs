//! Manual ground dribbling. The runner spends its normal traction budget to
//! brake and turn. A different request to the foot only takes effect when
//! the swept collision solver reports a real touch.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Carry {
    stick: V,
    velocity: V,
    gap: V,
    balance: f32,
}

impl Match {
    pub(super) fn live_carry(&self, i: usize) -> Option<Carry> {
        if !self.live_control
            || !(1..self.field.n).contains(&i)
            || self.owner != Some(i)
            || self.held
            || self.dead.is_some()
            || self.strike.is_some()
            || self.swerve.is_some()
            || self.jump[i].is_some()
            || self.tick < self.since + 12
            || self.drives[i].down()
        {
            return None;
        }
        let cmd = self.pilot[i]?;
        (cmd.act == Act::Keep).then(|| Carry {
            stick: cmd.way(self.field.dir(0)),
            velocity: self.players[i].vel,
            gap: flat(self.sight.0 - self.players[i].pos),
            balance: self.players[i].balance,
        })
    }
}

impl Carry {
    fn turn(self, motion: V) -> f32 {
        let chord = motion
            .normalize_or_zero()
            .distance(self.stick.normalize_or_zero());
        smooth((motion.length() - 1.6) / 3.2) * smooth((chord - 0.45) / 1.1)
    }

    // An easy sideways nudge need not have the reach of a running stride.
    fn fine(self) -> f32 {
        smooth((0.9 - self.stick.length()) / 0.65)
    }

    pub(super) fn steer(self, desired: V) -> V {
        if self.stick == V::ZERO {
            return V::ZERO;
        }
        let dir = self.stick.normalize();
        let chord = dir.distance(self.velocity.normalize_or_zero());
        // Required lateral acceleration is approximately v² * |Δdir| / L,
        // with L one stride. A reversal first needs a braking footfall.
        let turn_speed = (9.81 * (0.68 + 0.22 * self.balance) * 1.10 / chord.max(0.05)).sqrt();
        let pivot = dir * turn_speed.min(desired.length());
        let turn = self.turn(self.velocity);
        // When a long touch is beyond the boot, close the space first.
        // The player still needs to catch the ball before attempting a cut.
        let travel = self.velocity.normalize_or_zero();
        let ahead = self.gap.dot(travel);
        let chase = smooth((ahead - 0.45) / 0.18);
        let next = pivot.lerp(travel * (self.velocity.length() + 0.65), chase);
        let target = desired.lerp(next, turn);
        target * (1. - 0.12 * self.fine())
    }

    pub(super) fn touch(self, incoming: V, desired: V, limit: f32) -> (V, f32) {
        let turn = self.turn(flat(incoming)).max(self.turn(self.velocity));
        // A stopping boot still moves with the body. Killing the ball
        // under a running player strands it behind the supporting heel.
        let guided = desired * (1. - 0.10 * self.fine());
        // The first contact in a cut checks the ball's speed. A second
        // contact may still be needed to take it across the body.
        let checked = self.velocity * 0.80 + self.stick * 0.95;
        let budget = limit.min(2.2 + 0.60 * self.balance);
        (guided.lerp(checked, turn), limit + (budget - limit) * turn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(stick: V) -> Match {
        let mut m = Match::new(Options {
            calibrated: true,
            ..Default::default()
        });
        m.live_control = true;
        m.owner = Some(1);
        m.last = 1;
        m.tick = 120;
        m.roles[1] = "rush";
        for (i, r) in m.players.iter_mut().enumerate() {
            *r = Runner::new(V::X * ((i as f32 - 1.) * 3.), F, 0);
        }
        m.players[1].vel = F * 5.5;
        m.sight = (F * 0.24 + UP * R, F * 5.4);
        let local = stick * m.field.dir(0).z;
        m.pilot[1] = Some(Command {
            across: local.x,
            ahead: local.z,
            sprint: true,
            ..Default::default()
        });
        m
    }

    #[test]
    fn manual_carrier_only_after_first_control() {
        let mut m = setup(V::X);
        assert!(m.live_carry(1).is_some());
        m.live_control = false;
        assert!(m.live_carry(1).is_none());
        m.live_control = true;
        m.since = 110;
        assert!(m.live_carry(1).is_none());
        m.since = 0;
        let command = m.pilot[1].take();
        assert!(m.live_carry(1).is_none());
        for i in [0, 2, 7, 8] {
            m.pilot[i] = command;
            assert!(m.live_carry(i).is_none());
            if i != 2 {
                m.owner = Some(i);
                assert!(m.live_carry(i).is_none());
            }
        }
    }

    #[test]
    fn aerial_and_kick_windups_keep_their_own_touch() {
        let mut m = setup(-F);
        for act in [
            Act::Pass,
            Act::Cross,
            Act::Long,
            Act::Knock,
            Act::Shot,
            Act::Through,
        ] {
            m.pilot[1].as_mut().unwrap().act = act;
            assert!(m.live_carry(1).is_none());
        }
        m.pilot[1].as_mut().unwrap().act = Act::Keep;
        m.jump[1] = Some(100);
        assert!(m.live_carry(1).is_none());
        m.jump[1] = None;
        m.strike = Some((
            1,
            Plan {
                kind: "cross",
                target: V::ZERO,
                receiver: Some(3),
            },
            119,
        ));
        assert!(m.live_carry(1).is_none());
    }

    #[test]
    fn tighter_turn_calls_for_lower_speed_before_ground_traction() {
        let request = |way: V| setup(way).live_carry(1).unwrap().steer(way * 5.5).length();
        let straight = request(F);
        let right = request(V::X);
        let reverse = request(-F);
        assert_eq!(straight, 5.5);
        assert!(reverse < right && right < 3.);
        assert_eq!(right, request(-V::X));
        let mut tired = setup(V::X).live_carry(1).unwrap();
        tired.balance = 0.45;
        assert!(tired.steer(V::X * 5.5).length() < right);
    }

    #[test]
    fn momentum_survives_one_braking_footfall() {
        let mut m = setup(-F);
        let (_, target) = m.obey(1, "rush", m.sight.0, m.sight.1).unwrap();
        let requested = (target - m.players[1].pos) * 3.6;
        assert!(requested.dot(F) < 0.);
        let (v, accel) = m.grip(1, requested, 10.5);
        m.players[1].steer(v, accel);
        let forward = m.players[1].vel.dot(F);
        assert!((5.2..5.5).contains(&forward), "{forward}");
        assert!(m.players[1].pos.dot(F) > 0.);
    }

    #[test]
    fn long_touch_requires_a_catch_up_but_release_brakes() {
        let mut c = setup(V::X).live_carry(1).unwrap();
        c.gap = F * 0.72;
        let chase = c.steer(V::X * 4.);
        assert!(chase.dot(F) > 5. && chase.x < 0.4);
        c.stick = V::ZERO;
        assert_eq!(c.steer(F * 4.), V::ZERO);
    }

    #[test]
    fn small_inputs_reduce_the_stride_and_follow_through() {
        let mut c = setup(F).live_carry(1).unwrap();
        c.velocity = F * 0.9;
        let pace = c.steer(F * 1.5);
        let (touch, _) = c.touch(F, F * 1.1, 3.8);
        c.stick = F * 0.25;
        assert!(c.steer(F * 1.5).length() < pace.length());
        let (soft, _) = c.touch(F, F * 1.1, 3.8);
        assert!(soft.length() > 0. && soft.length() < touch.length());
    }

    #[test]
    fn a_cut_changes_the_ball_only_at_a_swept_boot_contact() {
        let mut m = setup(V::X);
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
        let v = m.sight.1;
        ball.set_linvel(v, true);
        let far = F * 0.70 + UP * R;
        ball.set_translation(far + v * DT, true);
        assert!(m.contacts(ball, far, &old).is_none());
        assert!(m.data.contacts.is_empty());
        assert_eq!(ball.linvel(), v);
        let start = old[1].points[4] + UP * 0.025 - F * 0.18;
        ball.set_translation(start + v * DT, true);
        assert!(m.contacts(ball, start, &old).is_none());
        let contact = &m.data.contacts[0];
        assert_eq!((contact.player, contact.action), (1, "dribble"));
        let out = ball.linvel();
        assert!(
            out.dot(F) > 2.6 && out.dot(F) < v.dot(F) && out.x > 0.,
            "{out:?}"
        );
        assert!(out.distance(v) <= 2.81);
        assert_eq!(contact.after, out.to_array());
    }
}
