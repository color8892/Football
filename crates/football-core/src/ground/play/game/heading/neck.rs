//! Timing and recoil of a driven skull. All motion before contact goes
//! through the finite-torque rig and its continuous sweep.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Neck {
    pub recoil_ns: f32,
    pub joint_share: f32,
    // Minimal angular velocity of the skull link about the chest. The
    // articulation sees its pending impulse immediately. The gross motor
    // response, like other body reactions, enters the next integrated pose.
    pub rate_before: [f32; 3],
    pub rate_after: [f32; 3],
}

impl Match {
    pub(in super::super) fn neck_phase(
        &self,
        i: usize,
        ball: V,
        phase: Option<f32>,
    ) -> Option<f32> {
        let phase = phase?;
        // Do not turn the motor after the departing ball. The two existing
        // damped springs dissipate the remaining angular momentum.
        if self
            .data
            .contacts
            .iter()
            .rev()
            .take_while(|hit| self.tick.saturating_sub(hit.tick) < 22)
            .any(|hit| hit.player == i && hit.action == "header")
        {
            return None;
        }
        let r = self.players[i];
        let travel = flat(self.sight.1 - r.vel);
        let pace = travel.length();
        if pace < 3. || !(-0.36..0.08).contains(&phase) {
            return Some(phase);
        }
        let axis = travel / pace;
        let gap = flat(ball - r.pos) - r.face * 0.11;
        let ahead = -gap.dot(axis);
        let miss = (gap + axis * ahead).length();
        // Aim for first contact rather than passage through the skull
        // centre. This estimate never changes the actual collision radius.
        let entry = ((R + 0.11).powi(2) - miss * miss).max(0.).sqrt();
        let arrival = (ahead - entry) / pace;
        let confidence = (1. - smooth((miss - 0.15) / 0.45))
            * smooth((phase + 0.36) / 0.09)
            * (1. - smooth((phase - 0.015) / 0.065))
            * smooth((pace - 3.) / 4.);
        Some(phase + (-arrival - phase).clamp(-0.065, 0.065) * confidence)
    }

    // Motor target only. The impulse needed to redirect a fast cross is
    // closer to the incident axis than that for a slow looping ball.
    pub(super) fn loaded_axis(
        &self,
        i: usize,
        wish: V,
        base: V,
        flick: f32,
        controlled: bool,
    ) -> V {
        let r = self.players[i];
        let desired = if controlled { 8. } else { 13. };
        let push = (wish * desired - flat(self.sight.1 - r.vel)).normalize_or(base);
        let reach = push.dot(r.face);
        // Avoid reversing the skull for a blind contact or ball running on.
        let authority = smooth((reach + 0.15) / 0.70) * (1. - flick);
        let lateral = side(r.face);
        let axis = r.face * reach.max(0.) + lateral * (0.76 * push.dot(lateral));
        let swing = base.lerp(axis, authority * 0.68);
        // Permit slightly deeper eccentric loading, then brake the target
        // when the neck is already swinging rapidly. Existing torque, speed
        // and angular stops still apply.
        let rate = self.drives[i].neck_rate().dot(swing);
        let load = 1. + 0.12 * smooth(-rate / 3.) - 0.14 * smooth(rate / 9.);
        (swing * (1. + (load - 1.) * authority)).clamp_length_max(1.12)
    }

    pub(in super::super) fn skull_rate(&self, i: usize) -> V {
        let body = &self.skeletons[i];
        let points = body.points();
        transfer::swing(points[3] - points[1], body.velocity(3) - body.velocity(1))
    }

    pub(in super::super) fn neck_recoil(&self, i: usize, h: Heading, impulse: V) -> Neck {
        // A braced forehead transfers more load to the trunk. An eccentric
        // contact or sideways shear loads the segment chain more directly.
        // Bound the joint-mode energy by the effective recoil energy used
        // in the rigid contact solve, E = |J|² / (2 m_eff).
        let brush = h.transfer.map_or(0., |t| t.brush);
        let shear = impulse
            .normalize_or_zero()
            .dot(side(self.players[i].face))
            .abs();
        let brace = self.brace(i) * h.timing * h.alignment;
        let mut share = 0.36 + 0.15 * brush + 0.12 * shear - 0.11 * brace;
        if self.open_header(i) {
            // Route more of an oblique shock through the moving skull.
            // The total recoil and its energy ceiling remain unchanged.
            share += 0.10 * shear * (1. - brace);
        }
        let inverse = self.skeletons[i].inverse_mass(3);
        let limit = (0.85 / (h.effective_mass_kg * inverse).max(0.001)).sqrt();
        Neck {
            recoil_ns: impulse.length(),
            joint_share: share.min(limit),
            rate_before: self.skull_rate(i).to_array(),
            rate_after: [0.; 3],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const I: usize = 6;
    const HIT: u32 = 100;
    const INBOUND: V = V::Z;

    fn setup(enabled: bool, power: Power) -> Match {
        let mut m = Match::new(Options {
            calibrated: true,
            contact_physics: enabled,
            ..Default::default()
        });
        m.players[I] = Runner::new(F * 12. + V::X * 8., F, 0);
        m.tick = 64;
        m.jump[I] = Some(m.tick);
        m.pilot[I] = Some(Command {
            power,
            ..Default::default()
        });
        m
    }

    fn set_up_swing(m: &mut Match, until: u32) {
        let start = if m.skeletons[I].ready() {
            m.tick + 1
        } else {
            m.tick
        };
        for tick in start..=until {
            m.tick = tick;
            let velocity = INBOUND * 12.;
            let p = m.players[I].pos + UP * 2.1 + F * (0.11 + R + 0.11)
                - velocity * ((HIT as f32 - tick as f32) * DT);
            m.sight = (p, velocity);
            m.advance_drives(p);
            m.advance_skeletons();
        }
    }

    fn link(m: &Match) -> V {
        let points = m.skeletons[I].points();
        points[3] - points[1]
    }

    fn release(m: &mut Match, n: V, offset: V) -> (V, V) {
        set_up_swing(m, HIT - 1);
        let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
        set_up_swing(m, HIT);
        let head = m.pose(I).points[0];
        let speed = (head - old[I].points[0]) / DT;
        let meet =
            head.lerp(old[I].points[0], 0.5) + n * scale_skull(F, n).length().recip() + offset;
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        let v = INBOUND * 12.;
        ball.set_translation(meet + v * (0.5 * DT), true);
        ball.set_linvel(v, true);
        ball.set_angvel(V::ZERO, true);
        assert!(m.contacts(ball, meet - v * (0.5 * DT), &old).is_none());
        (speed, ball.linvel())
    }

    #[test]
    fn measured_forehead_and_oblique_impacts_load_the_neck_differently() {
        let strike = |n: V, enabled| {
            let mut m = setup(true, Power::Hard);
            m.pilot[I] = None;
            m.composure = enabled;
            let (_, out) = release(&mut m, n, V::ZERO);
            let h = m.data.contacts.last().unwrap().heading.unwrap();
            let neck = h.neck.unwrap();
            assert!((neck.recoil_ns - (out - INBOUND * 12.).length() * MASS).abs() < 0.001);
            (h.effective_mass_kg, out, neck.joint_share)
        };
        let front = strike(F, true);
        let edge = (F + V::X * 0.84).normalize();
        let glancing = strike(edge, true);
        let prior = strike(edge, false);
        println!(
            "A153 effective kg, release m/s, recoil share: front {front:?}, edge {glancing:?}, prior {prior:?}"
        );
        assert!(front.0 > glancing.0 && prior.0 > glancing.0);
        assert!(front.1.dot(F) > glancing.1.dot(F));
        assert!(glancing.2 > front.2);
    }

    #[test]
    fn closing_flight_adjusts_neck_clock_but_does_not_reschedule_the_jump() {
        let mut m = setup(true, Power::Hard);
        let p = m.players[I].pos + UP * 2. + F * (0.11 + R + 0.11 + 1.2);
        m.sight = (p, INBOUND * 12.);
        assert!((m.neck_phase(I, p, Some(-0.14)).unwrap() + 0.10).abs() < 1e-5);
        assert!((m.neck_phase(I, p, Some(-0.21)).unwrap() + 0.145).abs() < 1e-5);
        assert_eq!(m.neck_phase(I, p + V::X, Some(-0.14)), Some(-0.14));
        m.sight.1 = UP;
        assert_eq!(m.neck_phase(I, p, Some(-0.14)), Some(-0.14));
        assert_eq!(m.jump[I], Some(64));
    }

    #[test]
    fn load_release_and_braking_are_visible_on_the_real_skull_link() {
        let mut hard = setup(true, Power::Hard);
        let mut soft = setup(true, Power::Soft);
        set_up_swing(&mut hard, HIT - 12);
        set_up_swing(&mut soft, HIT - 12);
        let wound = link(&hard);
        let load = (link(&soft) - wound).dot(F);
        set_up_swing(&mut hard, HIT);
        // Flexion should already be fast when the ball meets the skull.
        // The link need not have passed the relaxed pose at this instant.
        let forward = (link(&hard) - wound).dot(F);
        let rate = hard.skull_rate(I).dot(side(F));
        println!(
            "A119 loading {:.2} cm, release {:.2} cm, flexion {:.2} rad/s",
            100. * load,
            100. * forward,
            rate
        );
        assert!(load > 0.035 && forward > 0.04 && rate > 3.);
        set_up_swing(&mut hard, HIT + 16);
        assert!(link(&hard).dot(F) > wound.dot(F) + 0.07);
        assert!(hard.skull_rate(I).dot(side(F)).abs() < rate);
        assert!((link(&hard).length() - 0.28).abs() < 0.0001);
    }

    #[test]
    fn passing_to_the_other_side_reverses_the_measured_lateral_swing() {
        let [left, right] = [-1., 1.].map(|sign| {
            let mut m = setup(true, Power::Hard);
            m.pilot[I].as_mut().unwrap().act = Act::Pass;
            m.pilot[I].as_mut().unwrap().mate = 4;
            m.players[4].pos = m.players[I].pos + F * 2. + V::X * (sign * 12.);
            set_up_swing(&mut m, HIT - 12);
            let loaded = link(&m);
            set_up_swing(&mut m, HIT);
            (link(&m) - loaded).x
        });
        assert!(
            left < -0.015 && right > 0.015 && (left + right).abs() < 0.0001,
            "{left} {right}"
        );
    }

    #[test]
    fn the_same_contact_impulse_drives_ball_and_recoil_once() {
        let mut m = setup(true, Power::Hard);
        let (speed, out) = release(&mut m, F, V::ZERO);
        let [c] = m.data.contacts[..] else { panic!() };
        assert_eq!(c.action, "header");
        let h = c.heading.unwrap();
        let neck = h.neck.unwrap();
        let before = V::from_array(neck.rate_before);
        let after = V::from_array(neck.rate_after);
        let v = INBOUND * 12.;
        let normal = V::from_array(h.normal.unwrap());
        let j = h.impulse(v - speed - before.cross(F * 0.115), normal);
        println!(
            "A119 recoil {:.3} Ns, share {:.3}, angular before {:.3} after {:.3} rad/s, exit {:.3} m/s",
            neck.recoil_ns,
            neck.joint_share,
            before.dot(side(F)),
            after.dot(side(F)),
            out.length()
        );
        assert!(out.distance(v + j / MASS) < 0.002);
        assert!((j.length() - neck.recoil_ns).abs() < 0.001);
        assert_eq!(m.data.mechanics.active.as_ref().unwrap().recoils, 1);
        assert!(after.dot(side(F)) < before.dot(side(F)) - 0.1);
        assert!(
            neck.joint_share.powi(2) * m.skeletons[I].inverse_mass(3)
                <= h.effective_mass_kg.recip()
        );
    }

    #[test]
    fn harder_swing_redirects_more_ball_momentum() {
        let [soft, firm, hard] = [Power::Soft, Power::Firm, Power::Hard].map(|power| {
            let mut m = setup(true, power);
            let (_, out) = release(&mut m, F, V::ZERO);
            assert_eq!(m.data.contacts[0].heading.unwrap().technique, Some("drive"));
            out.dot(F)
        });
        println!("A119 forward rebound soft {soft:.3}, firm {firm:.3}, hard {hard:.3} m/s");
        assert!(soft > 0. && soft < firm && firm < hard);
    }

    #[test]
    fn a_ball_running_on_keeps_the_extension_axis() {
        let mut m = setup(true, Power::Hard);
        m.players[I].pos = F * 10.;
        m.sight = (F * 10. + UP * 2., F * 14.);
        let axis = m.neck_axis(I, m.sight.0);
        assert!(axis.dot(F) > 0. && axis.length() < 0.60);
        m.contact_physics = false;
        assert_eq!(m.neck_axis(I, m.sight.0), axis);
    }

    #[test]
    fn glancing_impact_shifts_recoil_to_the_segment_chain() {
        let [front, side] = [F, (F + V::X * 0.68).normalize()].map(|axis| {
            let mut m = setup(true, Power::Hard);
            release(&mut m, axis, V::ZERO);
            let h = m.data.contacts[0].heading.unwrap();
            (h.technique, h.neck.unwrap().joint_share)
        });
        assert_eq!(front.0, Some("drive"));
        assert_eq!(side.0, Some("glance"));
        assert!(side.1 > front.1);
    }

    #[test]
    fn missing_the_temple_does_not_apply_impulse_or_log_a_header() {
        let mut m = setup(true, Power::Hard);
        let (_, out) = release(&mut m, F, V::X * 0.35);
        assert_eq!(out, INBOUND * 12.);
        assert!(m.data.contacts.is_empty());
        assert_eq!(m.data.mechanics.active.as_ref().unwrap().recoils, 0);
        assert!(m.neck_phase(I, m.sight.0, Some(0.)).is_some());
    }

    #[test]
    fn hit_suppresses_chasing_the_rebound_but_not_inertial_follow_through() {
        let mut m = setup(true, Power::Hard);
        release(&mut m, F, V::ZERO);
        let initial = link(&m);
        let mut travel = 0_f32;
        for tick in HIT + 1..=HIT + 22 {
            m.tick = tick;
            let p = m.players[I].pos + UP * 2. + V::X * 1.2;
            m.sight = (p, V::X * 15.);
            assert_eq!(m.neck_phase(I, p, Some(0.)).is_none(), tick < HIT + 22);
            m.advance_drives(p);
            m.advance_skeletons();
            travel = travel.max(link(&m).distance(initial));
            assert!((link(&m).length() - 0.28).abs() < 0.0001);
        }
        println!("A119 follow-through {:.2} cm", travel * 100.);
        assert!(travel > 0.005 && travel < 0.20);
    }

    #[test]
    fn old_contact_mode_does_not_emit_neck_feedback() {
        let mut m = setup(false, Power::Hard);
        release(&mut m, F, V::ZERO);
        let h = m.data.contacts[0].heading.unwrap();
        assert!(h.transfer.is_some() && h.neck.is_none());
    }
}
