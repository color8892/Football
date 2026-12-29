//! Two powered links above a kinematic pelvis. Their rest pose is the current
//! animation. The drives only affect the replay, never the ball or AI inputs.
use super::*;

/// Torso and neck end-point displacements in world metres. The displacement
/// of the head already includes the movement of its parent.
#[derive(Serialize, Debug, PartialEq)]
pub(super) struct Reaction {
    player: usize,
    chest: [f32; 3],
    head: [f32; 3],
    load: f32,
    opponent: Option<usize>,
}

/// Horizontal direction and magnitude (radians) of tilt from the rest axis.
/// Using two swing coordinates avoids a yaw ambiguity at the upright pose.
#[derive(Default, Clone, Copy)]
struct Swing {
    angle: V,
    rate: V,
}

impl Swing {
    fn limit(&mut self, max: f32) {
        if self.angle.length_squared() > max * max {
            let n = self.angle.normalize();
            self.angle = n * max;
            // Absorb only the velocity driving the joint through the stop.
            self.rate -= n * self.rate.dot(n).max(0.);
        }
    }

    fn displacement(angle: V, length: f32) -> V {
        let a = angle.length();
        let (sin, cos) = a.sin_cos();
        (angle * (sin / a.max(1e-6)) + UP * (cos - 1.)) * length
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct Body {
    spine: Swing,
    neck: Swing,
    airborne: bool,
    load: f32,
    opponent: Option<usize>,
}

impl Body {
    // Use the actual change of horizontal velocity from the contact solver.
    // Only part of the impulse acts high on the chest (0.34 m moment arm).
    pub(super) fn impact(&mut self, i: usize, other: usize, delta_v: V) {
        let speed = delta_v.length();
        if speed < 0.025 {
            return;
        }
        let mass = 68. + ((i * 13 + 5) % 19) as f32;
        let inertia = 0.041 * mass;
        let impulse = flat(delta_v) * (77. * 0.22);
        self.spine.rate += impulse * (0.34 / inertia);
        // The head initially lags behind the shoulder.
        self.neck.rate -= impulse * (0.14 / inertia);
        let strength = (speed * 77. / mass * 0.44).min(1.);
        if self.opponent.is_none() || strength >= self.load {
            self.opponent = Some(other);
        }
        self.load = self.load.max(strength);
    }

    fn step(&mut self, face: V, jump: Option<(f32, f32)>) {
        // The same launch speed and gravity as Match::pose. A whistle can
        // cancel a jump, which must not create a fictitious ground impulse.
        let air = jump.is_some_and(|(t, speed)| speed > 4.905 * t);
        if self.airborne
            && !air
            && let Some((_, speed)) = jump
        {
            self.spine.rate += face * (0.63 * speed);
            self.neck.rate -= face * (0.21 * speed);
            self.load = self.load.max(0.14 * speed);
        }
        self.airborne = air;
        if self.load == 0. {
            return;
        }

        // Spring-damper drives relative to the animated torso and neck.
        // Neck coordinates are relative to the spine, so its acceleration
        // appears with opposite sign in the neck's equation of motion.
        let (k, damping) = if air { (86., 12.) } else { (165., 18.) };
        let neck_motor = -self.neck.angle * 420. - self.neck.rate * 30.;
        let spine_accel = -self.spine.angle * k - self.spine.rate * damping - neck_motor * 0.07;
        self.spine.rate += spine_accel * DT;
        self.neck.rate += (neck_motor - spine_accel) * DT;
        self.spine.angle += self.spine.rate * DT;
        self.neck.angle += self.neck.rate * DT;
        self.spine.limit(0.32);
        self.neck.limit(0.21);
        self.load *= 1. - 5. * DT;
        if self.load < 0.004 {
            *self = Self {
                airborne: air,
                ..Default::default()
            };
        }
    }

    fn sample(&self, player: usize) -> Option<Reaction> {
        if self.load == 0. {
            return None;
        }
        let chest = Swing::displacement(self.spine.angle, 0.39);
        let head = chest + Swing::displacement(self.spine.angle + self.neck.angle, 0.29);
        Some(Reaction {
            player,
            chest: chest.to_array(),
            head: head.to_array(),
            load: self.load,
            opponent: self.opponent,
        })
    }
}

impl Match {
    pub(super) fn record_reactions(&mut self) {
        // The live solver already wrote the complete reaction into the rig.
        if self.drives.is_empty() {
            self.bodies = vec![Body::default(); self.players.len()];
        }
    }

    pub(super) fn advance_bodies(&mut self) {
        if self.bodies.is_empty() || self.dive.is_some() {
            return;
        }
        let diver = self
            .approach
            .filter(|a| a.diving())
            .map(|a| a.attempt.player);
        for (i, body) in self.bodies.iter_mut().enumerate() {
            if i % self.field.n == 0
                || self.field.gone(i)
                || self.roles[i] == "down"
                || Some(i) == diver
            {
                *body = Body::default();
                continue;
            }
            let jump = self.jump[i].map(|start| {
                (
                    (self.tick - start) as f32 * DT,
                    3.1 * self.data.fitness[i].capacity(),
                )
            });
            body.step(self.players[i].face, jump);
        }
    }
    pub(super) fn reactions(&self) -> Vec<Reaction> {
        self.bodies
            .iter()
            .enumerate()
            .filter_map(|(i, b)| b.sample(i))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options {
            size: 11,
            blue: Style::Counter,
            red: Style::Balanced,
            ..Options::default()
        }
    }

    #[test]
    fn pair_impulses_drive_both_links_and_recover() {
        let mut body = Body::default();
        body.impact(9, 17, V::X * 2.4);
        body.impact(9, 13, V::Z * 0.3);
        body.step(F, None);
        let first = body.sample(9).unwrap();
        assert_eq!(first.opponent, Some(17));
        assert!(first.chest[0] > 0. && first.head[0] > first.chest[0]);
        assert!(body.neck.angle.x < 0.);
        for _ in 0..2 * HZ {
            body.step(F, None);
        }
        assert!(body.sample(9).is_none());

        // Even extreme shoulder impulses are constrained by the joint stops.
        for _ in 0..HZ {
            body.impact(9, 17, V::X * 7.);
            body.step(F, None);
            let r = body.sample(9).unwrap();
            let trunk = V::from_array(r.chest) + UP * 0.39;
            let neck = V::from_array(r.head) + UP * 0.68 - trunk;
            assert!((trunk.length() - 0.39).abs() < 0.00001);
            assert!((neck.length() - 0.29).abs() < 0.00001);
            assert!(trunk.angle_between(UP) < 0.321);
            assert!(trunk.angle_between(neck) < 0.211);
            assert!((0.0..=1.).contains(&r.load));
        }
    }

    #[test]
    fn a_free_landing_braces_once_but_a_cancelled_jump_does_not() {
        let mut body = Body::default();
        body.step(F, Some((0.4, 3.1)));
        body.step(F, None);
        assert!(body.sample(9).is_none());
        body.step(F, Some((0.62, 3.1)));
        assert!(body.sample(9).is_none());
        body.step(F, Some((0.64, 3.1)));
        let r = body.sample(9).unwrap();
        assert_eq!(r.opponent, None);
        assert!(V::from_array(r.head).dot(F) > 0.);
        body.step(F, Some((0.65, 3.1)));
        assert!(body.load < r.load);
    }

    #[test]
    fn the_drives_never_change_gameplay_and_cuts_reset_them() {
        let mut plain = Sim::new(options()).unwrap();
        let mut recorded = Sim::new(options()).unwrap();
        recorded.m.record_reactions();
        let mut pair = false;
        for _ in 0..5 * HZ {
            plain.advance();
            recorded.advance();
            if recorded.m.tick.is_multiple_of(4) {
                let sample = recorded.sample();
                let other = plain.sample();
                assert!(other.reactions.is_empty());
                assert_eq!(sample.ball, other.ball);
                assert_eq!(sample.players, other.players);
                for r in &sample.reactions {
                    assert!(!r.player.is_multiple_of(11));
                    if let Some(other) = sample
                        .reactions
                        .iter()
                        .find(|s| r.opponent == Some(s.player) && s.opponent == Some(r.player))
                    {
                        pair |= flat(V::from_array(r.head)).dot(flat(V::from_array(other.head)))
                            < -0.0001;
                    }
                }
            }
        }
        assert!(pair);
        assert_eq!(recorded.m.data, plain.m.data);
        let m = &mut recorded.m;
        m.bodies[3].impact(3, 16, V::X);
        m.bodies[0].impact(0, 16, V::X);
        m.advance_bodies();
        assert!(m.reactions().iter().all(|r| r.player != 0));
        assert!(!m.reactions().is_empty());
        m.restart(
            Restart::new("kickoff", 0, V::ZERO),
            &mut recorded.world.bodies[recorded.id],
        );
        assert!(m.reactions().is_empty());
    }

    #[test]
    fn an_excerpt_keeps_the_impulse_history_before_its_first_frame() {
        let game = simulate(options(), true).unwrap();
        let part = excerpt(options(), 2, 4, [None, None]).unwrap();
        assert!(!part.frames[0].reactions.is_empty());
        for (full, short) in game.frames[60..].iter().zip(part.frames.iter()) {
            assert_eq!(full.reactions, short.reactions);
        }
    }
}
