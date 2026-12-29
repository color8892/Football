//! Horizontal ground reactions for full matches. The gait owns the swing,
//! the ground owns a planted boot, and an actual ball action takes priority.
use super::*;

const G: f32 = 9.81;
const CONTACT: f32 = FLOOR + 0.012;

#[derive(Clone, Default)]
pub(super) struct Feet {
    anchors: [Option<V>; 2],
    // Unspent change in velocity during the flight phase of a running stride.
    pending: V,
    slide: V,
    capture: V,
}

impl Feet {
    /// One horizontal friction ellipse for the supporting feet. Vertical load
    /// is approximated from gait duty. All impulses are per unit mass.
    fn push(&mut self, r: Runner, toes: [V; 2], target: V, accel: f32, fatigue: f32) -> f32 {
        let delta = flat(target - r.vel);
        let dir = delta.normalize_or_zero();
        let demand = delta.length().min(accel * DT);
        let pace = r.vel.length();
        // Extrapolate the COM relative to the new desired velocity. Only
        // anticipate substantial cuts and braking, not ordinary acceleration.
        let changing = -delta.dot(r.vel) > 1. || (r.balance < 0.8 && pace > 0.8);
        self.capture = if changing && delta.length_squared() > 1. {
            (-delta * (0.89 / G).sqrt()).clamp_length_max(0.42)
        } else {
            V::ZERO
        };
        if toes.iter().all(|toe| toe.y > CONTACT) {
            self.pending = (dir * (self.pending.dot(dir).max(0.) + demand)).clamp_length_max(1.2);
            self.slide = V::ZERO;
            return 0.;
        }

        // With 0.56 m stance on each boot the normal force increases when the
        // contact interval shortens. Repay only the requested direction, never
        // a previous command after a change of mind or beyond the target.
        let load = (gait::cycle(pace) / 1.12).clamp(1., 2.8);
        let muscle = accel * (1. - 0.12 * fatigue) * load;
        let extra = self.pending.dot(dir).max(0.);
        let requested = ((demand + extra) / DT).min(muscle).min(delta.length() / DT);
        self.pending = dir * (extra - (requested * DT - demand).max(0.)).max(0.);

        // The boot resists a straight push better than a sideways cut.
        let along = dir.dot(r.face).powi(2).min(1.);
        let mu = (along / 1.22_f32.powi(2) + (1. - along) / 0.91_f32.powi(2))
            .sqrt()
            .recip();
        let limit = mu * G * load * (0.77 + 0.23 * r.balance);
        let sliding = self.slide.length_squared() > 1e-6;
        if requested > limit * if sliding { 0.92 } else { 1. } {
            let kinetic = limit * 0.89;
            // Excess shear moves the boot opposite to the intended push.
            self.slide =
                (self.slide * 0.93 - dir * ((requested - kinetic) * DT)).clamp_length_max(0.65);
            kinetic
        } else {
            self.slide = V::ZERO;
            requested
        }
    }

    /// Return new plants and successful corrective steps, not frames in stance.
    fn place(&mut self, r: &mut Runner, free: [bool; 2]) -> (u32, u32) {
        let mut plants = 0;
        let mut catches = 0;
        for (j, anchor) in self.anchors.iter_mut().enumerate() {
            let toe = &mut r.toes[j];
            let outward = side(r.face) * sign(j);
            let base = r.pos + r.face * 0.11 + UP * FLOOR;
            let socket = base + outward * 0.095;
            if free[j] || toe.y > CONTACT {
                *anchor = None;
                continue;
            }
            if let Some(p) = *anchor {
                let next = p + self.slide * DT;
                // Release at the end of reach, even if the gait has not yet
                // lifted the trailing foot. Never tether an escaping runner.
                if next.distance_squared(socket) > 0.42 * 0.42
                    || (next - base).dot(outward) < -0.035
                {
                    *anchor = None;
                    continue;
                }
                *toe = next;
            } else {
                plants += 1;
                toe.y = FLOOR;
                // Reach for the capture point with the foot on that side.
                // Only reward a real reduction in miss distance on touchdown.
                if self.capture != V::ZERO && self.capture.dot(outward) >= 0. {
                    let goal = base + self.capture;
                    let miss = goal - *toe;
                    let candidate = *toe + miss.clamp_length_max(4. * DT);
                    if miss.length() > 0.13
                        && candidate.distance_squared(socket) <= 0.42 * 0.42
                        && (candidate - base).dot(outward) >= 0.055
                    {
                        *toe = candidate;
                        if r.balance < 0.98 {
                            r.balance =
                                (r.balance + 0.6 * (miss.length() - goal.distance(*toe))).min(1.);
                            catches += 1;
                        }
                    }
                }
            }
            *anchor = Some(*toe);
        }
        (plants, catches)
    }
}

impl Match {
    pub(super) fn grip(&mut self, i: usize, target: V, accel: f32) -> (V, f32) {
        if !self.full_physics || i.is_multiple_of(self.field.n) || self.approach_for(i).is_some() {
            return (target, accel);
        }
        let r = self.players[i];
        if self.jump_height(i) > 0. || self.drives[i].down() {
            return (r.vel, 0.);
        }
        let toes = [0, 1].map(|j| r.toes[j] + self.drives[i].foot_offset(j));
        let feet = &mut self.feet[i];
        let old = feet.slide;
        let push = feet.push(r, toes, target, accel, self.data.fitness[i].fatigue());
        if old == V::ZERO && feet.slide != V::ZERO {
            self.data.mechanics.full.as_mut().unwrap().slips += 1;
        }
        (target, push)
    }

    pub(super) fn plant(&mut self) {
        if !self.full_physics {
            return;
        }
        for i in 0..self.feet.len() {
            if i.is_multiple_of(self.field.n) {
                continue;
            }
            if self.field.gone(i)
                || self.jump_height(i) > 0.
                || self.drives[i].down()
                || self.approach_for(i).is_some()
            {
                self.feet[i] = Feet::default();
                continue;
            }
            let r = &mut self.players[i];
            // reach() may choose either foot at the last moment.
            let playing = (self.sight.0.y < 0.50
                && flat(self.sight.0).distance_squared(r.pos) <= 1.2 * 1.2)
                || self.strike.is_some_and(|s| s.0 == i)
                || self.volley.is_some_and(|v| v.0 == i);
            let free = [0, 1].map(|j| {
                playing
                    || (r.cooldown > 0. && j == r.active)
                    || self.drives[i].foot_offset(j) != V::ZERO
            });
            let feet = &mut self.feet[i];
            let (plants, catches) = feet.place(r, free);
            r.balance = (r.balance - feet.slide.length() * DT * 0.65).max(0.);
            let stats = self.data.mechanics.full.as_mut().unwrap();
            stats.plants += plants;
            stats.saves_by_step += catches;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runner() -> Runner {
        Runner::new(V::ZERO, F, 0)
    }

    #[test]
    fn static_grip_kinetic_slip_and_replant() {
        let mut feet = Feet::default();
        let mut r = runner();
        assert_eq!(feet.place(&mut r, [false; 2]), (2, 0));
        let anchored = r.toes;
        let along = feet.push(r, r.toes, F * 6., 10.5, 0.);
        assert!((along - 10.5).abs() < 1e-5);
        r.toes[0] += V::X * 0.04;
        feet.place(&mut r, [false; 2]);
        assert_eq!(r.toes, anchored);
        let sideways = feet.push(r, r.toes, V::X * 6., 10.5, 0.);
        assert!(sideways < along);
        feet.place(&mut r, [false; 2]);
        assert!(r.toes[0].x < anchored[0].x);
        let end = r.toes;
        feet.push(r, r.toes, V::ZERO, 10.5, 0.);
        feet.place(&mut r, [false; 2]);
        assert_eq!(r.toes, end);
        r.toes[1] += UP * 0.04;
        feet.place(&mut r, [false; 2]);
        assert!(feet.anchors[1].is_none());
    }

    #[test]
    fn flight_cannot_steer_or_store_a_kick_after_a_turn() {
        let mut r = runner();
        r.vel = F * 5.;
        let mut feet = Feet::default();
        let toes = r.toes.map(|p| p + UP * 0.10);
        for _ in 0..10 {
            assert_eq!(feet.push(r, toes, F * 7., 10.5, 0.), 0.);
        }
        assert!(feet.pending.dot(F) > 0.);
        let turn = feet.push(r, r.toes, -F * 7., 10.5, 0.);
        assert!((turn - 10.5).abs() < 1e-5);
        assert_eq!(feet.pending, V::ZERO);
        let tired = feet.push(r, r.toes, F * 7., 10.5, 1.);
        assert!(tired <= 10.5);
    }

    #[test]
    fn predictive_step_improves_support_only_on_touchdown() {
        let mut r = runner();
        r.vel = side(r.face) * 4.;
        r.balance = 0.6;
        let mut feet = Feet::default();
        feet.push(r, r.toes, V::ZERO, 9., 0.);
        let capture = r.pos + r.face * 0.11 + feet.capture;
        let before = flat(r.toes[0] - capture).length();
        assert_eq!(feet.place(&mut r, [false; 2]), (2, 1));
        assert!(flat(r.toes[0] - capture).length() < before);
        assert!(r.balance > 0.6);
        let after = r.balance;
        assert_eq!(feet.place(&mut r, [false; 2]), (0, 0));
        assert_eq!(after, r.balance);
    }

    #[test]
    fn planted_leg_releases_for_a_nearby_ball_and_during_jumps() {
        let mut m = Match::new(Options {
            full_physics: true,
            active_body: true,
            ..Default::default()
        });
        m.players[2] = runner();
        m.sight.0 = F * 5.;
        m.plant();
        assert!(m.feet[2].anchors.iter().all(Option::is_some));
        m.sight.0 = F * 0.35 + UP * R;
        m.players[2].toes[1] += V::X * 0.05;
        let expected = m.players[2].toes;
        m.plant();
        assert_eq!(m.players[2].toes, expected);
        assert_eq!(m.feet[2].anchors, [None; 2]);
        m.sight.0 = F * 5.;
        m.jump[2] = Some(0);
        m.tick = 12;
        assert_eq!(m.grip(2, V::X * 8., 10.5), (V::ZERO, 0.));
        m.plant();
        assert_eq!(m.feet[2].anchors, [None; 2]);
    }

    #[test]
    fn grounded_drive_reaches_pace_then_brakes_at_a_finite_distance() {
        let mut r = runner();
        let mut feet = Feet::default();
        let mut top = 0_f32;
        for tick in 0..360 {
            let target = if tick < 180 { F * 7. } else { V::ZERO };
            let accel = feet.push(r, r.toes, target, 10.5, 0.);
            r.steer(target, accel);
            r.run_feet(false);
            feet.place(&mut r, [false; 2]);
            if tick == 179 {
                assert!(r.vel.length() > 6.8);
                top = r.pos.dot(F);
            }
        }
        let distance = r.pos.dot(F) - top;
        assert!(
            r.vel.length() < 0.05 && (1.8..4.8).contains(&distance),
            "{distance}"
        );
    }

    #[test]
    fn boots_hold_through_twenty_seconds_of_turns_and_pace_changes() {
        let mut r = runner();
        let mut feet = Feet::default();
        let (mut samples, mut slide) = (0, 0.);
        // The same curved trajectory as the original gait regression.
        for t in 0..20 * HZ {
            let old = r.toes;
            let s = t as f32 * DT;
            let way = Rotation::from_rotation_y((s * 0.9).sin() * 1.4) * F;
            let target = way * (4. + 2.5 * (s * 1.7).sin());
            let push = feet.push(r, r.toes, target, 10.5, 0.);
            r.steer(target, push);
            r.run_feet(false);
            feet.place(&mut r, [false; 2]);
            for (a, b) in old.iter().zip(&r.toes) {
                if a.y < FLOOR + 0.002 && b.y < FLOOR + 0.002 {
                    samples += 1;
                    slide += a.distance(*b) / DT;
                }
            }
        }
        let mean = slide / samples as f32;
        assert!(
            samples > 900 && mean < 0.05,
            "{samples} samples at {mean} m/s"
        );
    }
}
