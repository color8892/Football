//! Horizontal ground reactions for full matches. The gait owns the swing,
//! the ground owns a planted boot, and an actual ball action takes priority.
use super::*;

mod footing;

const G: f32 = 9.81;
const CONTACT: f32 = FLOOR + 0.012;

#[derive(Clone, Default)]
pub(super) struct Feet {
    anchors: [Option<V>; 2],
    // Unspent change in velocity during the flight phase of a running stride.
    pending: V,
    slide: V,
    capture: V,
    // Downward velocity to absorb after a jump (m/s), not running flight.
    landing: f32,
    // The boot chosen by the ball sweep can differ from the intended boot.
    footprints: [Option<footing::Footprint>; 2],
}

/// Approximate mass-weighted centre relative to the moving pelvis. Use the
/// previous physical pose, never an interpolated replay. The pelvis carries
/// the remaining 30% of the lumped mass. Limit velocity to the relative
/// trunk motion so an ordinary swing foot doesn't look like a body impact.
fn centre(body: &articulation::Skeleton) -> (V, V, f32) {
    if !body.ready() {
        return (V::ZERO, V::ZERO, 0.95);
    }
    let p = body.points();
    let link = |i: usize| p[i] - p[0];
    let offset = link(1) * 0.24
        + link(3) * 0.08
        + (link(5) + link(8)) * 0.05
        + (link(11) + link(14)) * 0.10
        + (link(12) + link(15)) * 0.04;
    let sway = flat(body.velocity(1) - body.velocity(0)) * 0.42;
    (
        flat(offset),
        sway.clamp_length_max(1.2),
        (p[0].y + offset.y).clamp(0.65, 1.12),
    )
}

/// The desired centre of pressure is behind the COM for propulsion and
/// ahead for braking. Project it onto the line between grounded ankles.
/// Outside the boot patch, the player has to wait for a better plant to
/// apply full force. Constants are gameplay tuning, not calibrated anatomy.
fn support(
    r: Runner,
    toes: [V; 2],
    target: V,
    body: &articulation::Skeleton,
    landing: f32,
) -> (f32, V) {
    let delta = flat(target - r.vel);
    let (com, sway, height) = centre(body);
    let span_time = (height / G).sqrt();
    // Only unspent braking and lateral velocity belong to the capture
    // point. A forward sprint must not place the next foot behind the hips.
    let along = r.vel.normalize_or_zero();
    let cut = delta - along * delta.dot(along).max(0.);
    let braking = -delta.dot(along) > 0.2;
    let drift = if braking || r.vel.length_squared() > 0.64 {
        cut.clamp_length_max(1.25)
    } else {
        V::ZERO
    };
    let capture = (com + (sway - drift) * span_time).clamp_length_max(0.42);
    let reach = if capture.length_squared() > 0.13 * 0.13 {
        capture
    } else {
        V::ZERO
    };
    let ankle = |j: usize| flat(toes[j] - r.pos) - r.face * 0.11;
    let (a, b, single) = match toes.map(|toe| toe.y <= CONTACT) {
        [true, true] => (ankle(0), ankle(1), false),
        [true, false] => (ankle(0), ankle(0), true),
        [false, true] => (ankle(1), ankle(1), true),
        [false, false] => return (1., reach), // push stores demand until the next stance
    };
    let span = b - a;
    let desired = com + sway * span_time - delta.clamp_length_max(1.) * 0.12;
    let t = ((desired - a).dot(span) / span.length_squared().max(1e-6)).clamp(0., 1.);
    let miss = desired - a.lerp(b, t);
    let outside = (miss.length() - 0.09).max(0.);
    let side_load = delta.normalize_or_zero().dot(side(r.face)).abs();
    // Less reserve for a cut on one leg, especially on landing. Longitudinal
    // acceleration on a running stride remains close to the gait model.
    let effort = 0.08 + 0.17 * side_load + if braking { 0.10 } else { 0. };
    let leverage = effort * (outside / 0.24).min(1.);
    let reserve = if single { 0.05 + 0.09 * side_load } else { 0. };
    let compression = (landing / 3.2).min(1.) * if single { 0.39 } else { 0.25 };
    ((1. - leverage - reserve) * (1. - compression), reach)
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
    /// Quality for the intended kicking foot, before a contact is selected.
    pub(super) fn plant_quality(&self, i: usize, way: V) -> f32 {
        self.plant_quality_for(i, way, self.players[i].active)
    }

    /// At the sweep, use the opposite boot to the one that actually struck.
    pub(super) fn plant_quality_for(&self, i: usize, way: V, kicking_foot: usize) -> f32 {
        if !self.contact_physics {
            return 1.;
        }
        if self.field.gone(i) || self.jump_height(i) > 0. || self.drives[i].down() {
            return 0.;
        }
        let leg = 1 - kicking_foot;
        let r = self.players[i];
        if r.cooldown > 0. && r.active == leg {
            return 0.;
        }
        let toe = self.pose(i).points[3 + leg];
        self.feet[i].quality(
            r,
            way,
            toe,
            self.feet[i].footprints[leg],
            &self.skeletons[i],
            self.tick,
        )
    }

    pub(super) fn grip(&mut self, i: usize, target: V, accel: f32) -> (V, f32) {
        if !self.full_physics || i.is_multiple_of(self.field.n) || self.approach_for(i).is_some() {
            return (target, accel);
        }
        let r = self.players[i];
        if self.jump_height(i) > 0. || self.drives[i].down() {
            return (r.vel, 0.);
        }
        let mut toes = [0, 1].map(|j| r.toes[j] + self.drives[i].foot_offset(j));
        let feet = &mut self.feet[i];
        let old = feet.slide;
        let fatigue = self.data.fitness[i].fatigue();
        let push = if self.realistic_physics {
            // A striking boot in follow-through cannot also push on the turf.
            if r.cooldown > 0. {
                toes[r.active].y = CONTACT + 0.01;
            }
            let (capacity, reach) = support(r, toes, target, &self.skeletons[i], feet.landing);
            let push = feet.push(r, toes, target, accel * capacity, fatigue);
            feet.capture = reach;
            push
        } else {
            feet.push(r, toes, target, accel, fatigue)
        };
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
            let height = self.jump_height(i);
            if self.field.gone(i)
                || height > 0.
                || self.drives[i].down()
                || self.approach_for(i).is_some()
            {
                // At touchdown v² = 2gh. Keep peak height across the entire
                // flight but release the old boot anchors and pending push.
                let landing = if self.realistic_physics && height > 0. {
                    self.feet[i].landing.max((2. * G * height).sqrt())
                } else {
                    0.
                };
                self.feet[i] = Feet {
                    landing,
                    ..Default::default()
                };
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
            if self.contact_physics {
                feet.record_support(*r, &self.drives[i], self.tick);
            }
            if self.realistic_physics && feet.landing > 0. {
                // Absorb vertical momentum over several supported steps.
                // A boot released for ball control still bears weight when
                // grounded unless it is following through after a strike.
                let loaded = (0..2)
                    .filter(|&j| {
                        !(r.cooldown > 0. && j == r.active)
                            && (r.toes[j] + self.drives[i].foot_offset(j)).y <= CONTACT
                    })
                    .count();
                let decel = [0., 17., 24.][loaded] * (1. - 0.25 * self.data.fitness[i].fatigue());
                feet.landing = (feet.landing - decel * DT).max(0.);
            }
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

#[cfg(test)]
mod support_tests {
    use super::*;

    fn pitch() -> Match {
        let mut m = Match::new(Options {
            realistic_physics: true,
            ..Default::default()
        });
        m.sight.0 = F * 12.;
        m
    }

    #[test]
    fn the_opposite_leg_drives_a_cut_with_greater_leverage() {
        let mut m = pitch();
        let s = side(F);
        let both = m.grip(2, s * 5., 8.).1;
        m.players[2].toes[0].y += 0.10;
        let push = m.grip(2, s * 5., 8.).1;
        let across = m.grip(2, -s * 5., 8.).1;
        assert!(both > push && push > across && across > 0.);
    }

    #[test]
    fn kicking_foot_cannot_act_as_the_last_support() {
        let mut m = pitch();
        m.players[2].active = 0;
        m.players[2].cooldown = 0.1;
        m.players[2].toes[1].y += 0.10;
        assert_eq!(m.grip(2, F * 5., 9.).1, 0.);
        m.players[2].cooldown = 0.;
        assert!(m.grip(2, F * 5., 9.).1 > 0.);
    }

    #[test]
    fn foot_ahead_brakes_better_than_a_trailing_foot() {
        let mut m = pitch();
        m.players[2].vel = F * 6.;
        m.players[2].toes[0].y += 0.10;
        m.players[2].toes[1] += F * 0.12;
        let ahead = m.grip(2, V::ZERO, 10.).1;
        m.players[2].toes[1] -= F * 0.35;
        let behind = m.grip(2, V::ZERO, 10.).1;
        assert!(behind < ahead && behind > 0.);
        assert!(m.feet[2].capture.dot(F) > 0.3);
    }

    #[test]
    fn accelerated_forward_run_does_not_reach_backward() {
        let mut m = pitch();
        m.players[2].vel = F * 3.;
        m.grip(2, F * 7., 10.);
        assert_eq!(m.feet[2].capture, V::ZERO);
        m.grip(2, side(F) * 5., 10.);
        let reach = m.feet[2].capture;
        assert!(reach.dot(F) > 0. && reach.dot(side(F)) < 0.);
        assert!(reach.length() < 0.421);
    }

    #[test]
    fn live_torso_velocity_moves_capture_point_before_the_next_step() {
        let mut m = pitch();
        let mut rig = Rig::runner_pose(m.players[2], "player", "run", 0.015);
        let body = &mut m.skeletons[2];
        body.step(&rig, 75., 1., false, false);
        let (old, _, _) = centre(body);
        let s = side(F);
        rig.points[1] += s * 0.04;
        body.step(&rig, 75., 1., false, false);
        let (new, sway, _) = centre(body);
        assert!((new - old).dot(s) > 0. && sway.dot(s) > 0.);
        m.grip(2, V::ZERO, 9.);
        assert!(m.feet[2].capture.dot(s) > 0.13);
    }

    #[test]
    fn touchdown_improves_a_sideways_miss_once() {
        let mut m = pitch();
        m.players[2].vel = side(F) * 3.;
        m.players[2].balance = 0.7;
        m.grip(2, V::ZERO, 9.);
        let before = m.players[2].toes;
        m.plant();
        assert!((m.players[2].toes[0] - before[0]).dot(side(F)) > 0.);
        assert_eq!(m.players[2].toes[1], before[1]);
        let balance = m.players[2].balance;
        assert!(balance > 0.7);
        m.plant();
        assert_eq!(m.players[2].balance, balance);
        assert_eq!(m.data.mechanics.full.unwrap().saves_by_step, 1);
    }

    #[test]
    fn jump_removes_the_anchor_then_temporarily_reduces_push() {
        let mut m = pitch();
        let push = m.grip(2, F * 6., 9.).1;
        m.plant();
        assert!(m.feet[2].anchors[0].is_some());
        m.jump[2] = Some(0);
        m.tick = 38;
        m.plant();
        assert_eq!(m.feet[2].anchors, [None; 2]);
        let peak = m.feet[2].landing;
        assert!((2.9..3.2).contains(&peak));
        m.tick = 70;
        m.plant();
        assert_eq!(m.feet[2].landing, peak);
        m.jump[2] = None;
        let first = m.grip(2, F * 6., 9.).1;
        assert!(first > 0. && first < push);
        for _ in 0..25 {
            m.plant();
        }
        assert_eq!(m.grip(2, F * 6., 9.).1, push);
    }

    #[test]
    fn landing_requires_support_and_two_feet_recover_faster() {
        let mut m = pitch();
        for feet in &mut m.feet[2..5] {
            feet.landing = 3.;
        }
        m.players[2].toes[0].y += 0.10;
        m.players[2].toes[1].y += 0.10;
        m.players[3].toes[1].y += 0.10;
        m.plant();
        assert_eq!(m.feet[2].landing, 3.);
        assert!(m.feet[4].landing < m.feet[3].landing && m.feet[3].landing < 3.);
        m.reset_full();
        assert_eq!(m.feet[2].landing, 0.);
    }

    #[test]
    fn tired_legs_take_longer_to_absorb_the_same_landing() {
        let mut m = pitch();
        m.data.fitness[2].energy = 0.3;
        m.data.fitness[2].burst = 0.1;
        m.feet[2].landing = 3.;
        m.feet[3].landing = 3.;
        for _ in 0..16 {
            m.plant();
        }
        assert!(m.feet[2].landing > 0.);
        assert_eq!(m.feet[3].landing, 0.);
    }

    #[test]
    fn a_sprinting_player_needs_ground_contact_and_distance_to_reverse() {
        let mut m = pitch();
        let mut distance = 0_f32;
        let mut turning = 0;
        let mut free_steps = 0;
        for tick in 0..480 {
            let target = if tick < 180 { F * 7. } else { -F * 7. };
            let old = m.players[2];
            if tick == 180 {
                assert!(old.vel.dot(F) > 6.8);
                distance = old.pos.dot(F);
            }
            let (_, accel) = m.grip(2, target, 10.5);
            let r = &mut m.players[2];
            r.steer(target, accel);
            if old.toes.iter().all(|toe| toe.y > CONTACT) {
                assert_eq!(old.vel, r.vel);
                free_steps += 1;
            }
            if tick >= 180 && old.vel.dot(F) > 0. && r.vel.dot(F) <= 0. {
                turning += 1;
                let braking = r.pos.dot(F) - distance;
                assert!((1.8..5.5).contains(&braking), "{braking} m");
            }
            r.run_feet(false);
            m.plant();
            m.advance_skeletons();
        }
        assert_eq!(turning, 1);
        assert!(free_steps > 10);
        assert!(m.players[2].vel.dot(F) < -6.8);
    }

    #[test]
    fn translating_runner_and_boot_world_coordinates_preserves_leverage() {
        let mut m = pitch();
        m.players[2].vel = F * 5.;
        m.players[2].toes[0].y += 0.10;
        let target = -side(F) * 4.;
        let first = m.grip(2, target, 9.).1;
        let shift = F * 27. + side(F) * 12.;
        m.players[2].pos += shift;
        m.players[2].toes = m.players[2].toes.map(|p| p + shift);
        assert!((m.grip(2, target, 9.).1 - first).abs() < 1e-4);
    }

    #[test]
    fn full_mode_keeps_original_follow_through_traction() {
        let mut m = Match::new(Options {
            full_physics: true,
            ..Default::default()
        });
        m.players[2].cooldown = 0.1;
        m.players[2].toes[1].y += 0.10;
        assert_eq!(m.grip(2, F * 5., 9.).1, 9.);
    }
}
