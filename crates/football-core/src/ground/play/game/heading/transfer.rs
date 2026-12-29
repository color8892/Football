//! During the brief impact the torso adds reflected inertia. Its *linear*
//! contribution is already present in the swept skull centre velocity.
use super::*;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Transfer {
    pub support: f32,
    pub trunk_rad_s: f32,
    pub press_rad: f32,
    pub brush: f32,
}

// Minimal angular velocity of a link. Subtract the parent velocity first:
// translating the entire body cannot manufacture angular speed.
pub(super) fn swing(arm: V, velocity: V) -> V {
    arm.cross(velocity) / arm.length_squared().max(0.0001)
}

impl Match {
    pub(super) fn header_transfer(
        &self,
        i: usize,
        strike: &mut Heading,
        surface: V,
        grazing: f32,
        dive: bool,
        fallback: V,
    ) -> V {
        let body = &self.skeletons[i];
        let face = self.players[i].face;
        let (trunk, skull) = if body.ready() && !dive {
            let points = body.points();
            let spine = swing(points[1] - points[0], body.velocity(1) - body.velocity(0));
            let neck = swing(points[3] - points[1], body.velocity(3) - body.velocity(1));
            // This link already rotates with the trunk. Do not add the
            // motor rate or the angular velocity of its parent a second time.
            (spine.clamp_length_max(9.), neck.clamp_length_max(17.))
        } else {
            (V::ZERO, fallback)
        };
        let support = if dive { 0. } else { self.brace(i) };
        let trunk_rad_s = trunk.dot(side(face));
        let loading = (trunk_rad_s / 3.).clamp(-1., 1.);
        let quality = self.head_quality(i) * strike.alignment * strike.timing;
        // Brush depends on incidence and lateral eccentricity, not the
        // discrete technique label. A centre hit can still skim across.
        let brush = smooth((0.85 - grazing) / 0.64)
            .max(smooth((surface.dot(side(face)).abs() - 0.20) / 0.62));
        let braced = quality * (1. - brush);
        // Approximate the fraction of upper body inertia locked to the
        // neck. Support is lost in flight but flexion can still brace it.
        let coupled = 1. + braced * (0.32 * support + 0.16 * loading);
        strike.effective_mass_kg *= coupled;
        // Mean orientation during compliance, half of an estimated 12 ms
        // contact. Positive sagittal flexion carries the brow down. A back
        // header, crown or glancing strike cannot borrow this control.
        let frontal = smooth((surface.dot(face) - 0.45) / 0.45);
        let press_rad = 0.006 * skull.dot(side(face)).clamp(0., 16.) * braced * frontal;
        strike.transfer = Some(Transfer {
            support,
            trunk_rad_s,
            press_rad,
            brush,
        });
        skull
    }
}

impl Transfer {
    pub(super) fn press(self, normal: V, face: V) -> V {
        Rotation::from_scaled_axis(side(face) * self.press_rad) * normal
    }

    pub(super) fn impulse(self, rel: V, n: V, mass: f32) -> V {
        // Keep the normal restitution law of the ball. A brush also recoils
        // about the neck, so less shear is needed to bring slip to rest.
        let normal = header::impulse_with_mass(rel, n, mass).dot(n);
        if normal <= 0. {
            return V::ZERO;
        }
        let slip = rel - n * rel.dot(n);
        let lever = 0.11 + 0.12 * self.brush;
        let inertia = 0.11 + 0.07 * self.support;
        let compliance = lever * lever / inertia;
        let inverse = MASS.recip() + mass.recip() + R * R / flight::INERTIA + compliance;
        let friction = 0.23 - 0.10 * self.brush;
        n * normal - (slip / inverse).clamp_length_max(friction * normal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Match {
        let mut m = Match::new(Options {
            realistic_physics: true,
            ..Default::default()
        });
        m.players[6] = Runner::new(F * 12. + V::X * 8., F, 0);
        m.tick = 100;
        m
    }

    fn drive(m: &Match, n: V, v: V) -> (V, V, Heading) {
        let p = m.players[6].pos + UP * 1.65;
        m.drive_header(6, p, v, n, V::ZERO, Heading::measure(F, n, v, 0., 1.))
    }

    fn flex(m: &mut Match, angle: f32) {
        let mut rig = m.target_pose(6);
        let body = &mut m.skeletons[6];
        body.step(&rig, 76., 1., false, false);
        let rot = Rotation::from_scaled_axis(side(F) * angle);
        for i in [0, 1] {
            rig.points[i] = rig.points[2] + rot * (rig.points[i] - rig.points[2]);
        }
        body.step(&rig, 76., 1., false, false);
    }

    #[test]
    fn reflected_mass_depends_on_foot_support_and_drops_in_flight() {
        let mut m = setup();
        let two = drive(&m, F, -F * 12.).2;
        m.players[6].toes[1].y += 0.15;
        let one = drive(&m, F, -F * 12.).2;
        m.jump[6] = Some(64);
        let air = drive(&m, F, -F * 12.).2;
        assert_eq!(
            [two, one, air].map(|h| h.transfer.unwrap().support),
            [1., 0.5, 0.]
        );
        assert!(two.effective_mass_kg > one.effective_mass_kg);
        assert!(one.effective_mass_kg > air.effective_mass_kg);
        assert!(two.impulse(-F * 12., F).length() > air.impulse(-F * 12., F).length());
    }

    #[test]
    fn angular_measurement_ignores_whole_body_translation_and_extension() {
        let mut m = setup();
        let mut rig = m.target_pose(6);
        // In free flight the root translates without a planted-leg
        // acceleration, which would itself induce a real trunk lag.
        m.skeletons[6].step(&rig, 76., 1., true, false);
        for p in &mut rig.points {
            *p += (V::X * 6. + F * 2.) * DT;
        }
        m.skeletons[6].step(&rig, 76., 1., true, false);
        let (_, skin, strike) = drive(&m, F, -F * 12.);
        assert!(skin.length() < 0.0001);
        assert!(strike.transfer.unwrap().trunk_rad_s.abs() < 0.0001);
        assert_eq!(swing(UP * 0.4, UP * 3.), V::ZERO);
    }

    #[test]
    fn trunk_flexion_locks_more_mass_than_extension() {
        let [forward, still, back] = [0.024, 0., -0.024].map(|angle| {
            let mut m = setup();
            flex(&mut m, angle);
            drive(&m, F, -F * 12.).2
        });
        assert!(forward.effective_mass_kg > still.effective_mass_kg);
        assert!(back.effective_mass_kg < still.effective_mass_kg);
        assert!(forward.transfer.unwrap().trunk_rad_s > 2.);
        assert!(back.transfer.unwrap().trunk_rad_s < -2.);
    }

    #[test]
    fn forward_nod_presses_the_ball_down_but_does_not_add_a_second_drive() {
        let mut m = setup();
        flex(&mut m, 0.04);
        let (n, skin, strike) = drive(&m, F, -F * 12.);
        let t = strike.transfer.unwrap();
        assert!((0.015..0.040).contains(&t.press_rad));
        assert!(n.y < -0.015 && skin.y < -0.35);
        // A 0.115 m brow lever, without a second neck or trunk lever.
        assert!(skin.dot(F).abs() < 0.0001 && skin.length() < 0.60);
        let out = -F * 12. + strike.impulse(-F * 12. - skin, n) / MASS;
        assert!(out.y < -0.4 && out.dot(F) > 0.);
    }

    #[test]
    fn jump_uses_the_live_swing_without_an_extra_power_impulse() {
        let mut m = setup();
        m.jump[6] = Some(64);
        m.pilot[6] = Some(Command {
            power: Power::Hard,
            ..Command::default()
        });
        let v = -F * 10.;
        let p = m.players[6].pos + UP * 2.;
        m.sight = (p, v);
        for tick in 64..100 {
            m.tick = tick;
            m.advance_drives(p);
            m.advance_skeletons();
        }
        let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
        m.tick = 100;
        m.advance_drives(p);
        m.advance_skeletons();
        let head = m.pose(6).points[0];
        let center_speed = (head - old[6].points[0]) / DT;
        let body = &m.skeletons[6];
        let link = body.points()[3] - body.points()[1];
        let omega = swing(link, body.velocity(3) - body.velocity(1));
        let meet = head.lerp(old[6].points[0], 0.5) + F * (R + 0.115);
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        ball.set_translation(meet + v * (0.5 * DT), true);
        ball.set_linvel(v, true);
        ball.set_angvel(V::ZERO, true);
        assert!(m.contacts(ball, meet - v * (0.5 * DT), &old).is_none());
        let hit = m.data.contacts[0];
        let h = hit.heading.unwrap();
        let t = h.transfer.unwrap();
        assert!(
            t.trunk_rad_s > 0. && t.press_rad > 0. && t.support == 0.,
            "{t:?}"
        );
        let rel = v - center_speed - omega.cross(F * 0.115);
        let j = h.impulse(rel, V::from_array(h.normal.unwrap()));
        assert!(ball.linvel().distance(v + j / MASS) < 0.002);
    }

    #[test]
    fn reversing_flexion_or_turning_away_suppresses_the_press() {
        for (angle, normal) in [(-0.04, F), (0.04, -F), (0.04, UP)] {
            let mut m = setup();
            flex(&mut m, angle);
            let (n, _, strike) = drive(&m, normal, -normal * 12.);
            assert_eq!(strike.transfer.unwrap().press_rad, 0.);
            assert!(n.distance(normal) < 1e-5);
        }
    }

    #[test]
    fn nearby_challenger_must_be_at_heading_height_to_weaken_the_nod() {
        let mut m = setup();
        m.jump[6] = Some(64);
        flex(&mut m, 0.04);
        let unchallenged = drive(&m, F, -F * 12.).2;
        m.players[8] = Runner::new(m.players[6].pos + V::X * 0.54, -F, 1);
        assert_eq!(unchallenged, drive(&m, F, -F * 12.).2);
        m.jump[8] = Some(64);
        let challenged = drive(&m, F, -F * 12.).2;
        assert!(challenged.transfer.unwrap().press_rad < unchallenged.transfer.unwrap().press_rad);
        assert!(challenged.effective_mass_kg < unchallenged.effective_mass_kg);
    }

    #[test]
    fn lateral_grip_changes_continuously_across_the_technique_label() {
        let m = setup();
        let [left, right] = [0.3299, 0.3301].map(|x: f32| {
            // Invert the ellipsoid gradient for a given surface normal.
            let n = (F * (1. - x * x).sqrt() * (R + 0.115).powi(2)
                + side(F) * x * (R + 0.092).powi(2))
            .normalize();
            drive(&m, n, -F * 12.).2
        });
        assert_eq!(
            [left.technique, right.technique],
            [Some("drive"), Some("glance")]
        );
        assert!((left.transfer.unwrap().brush - right.transfer.unwrap().brush).abs() < 0.001);
        let j = |h: Heading| h.impulse(-F * 12., V::from_array(h.normal.unwrap()));
        assert!(j(left).distance(j(right)) < 0.01);
    }

    #[test]
    fn dive_uses_its_own_angular_rate_and_has_no_boot_support() {
        let mut m = setup();
        flex(&mut m, 0.04);
        let mut h = Heading::measure(F, F, -F * 11., 0., 1.);
        let omega = side(F) * 1.2;
        assert_eq!(m.header_transfer(6, &mut h, F, 1., true, omega), omega);
        let t = h.transfer.unwrap();
        assert_eq!((t.trunk_rad_s, t.support), (0., 0.));
    }

    #[test]
    fn oblique_slip_saturates_without_reversing_or_accelerating_the_ball() {
        let h = drive(&setup(), F, -F * 1.5 + V::X * 16.).2;
        assert!(h.transfer.unwrap().brush > 0.99);
        let impulse = h.impulse(-F * 1.5 + V::X * 16., F);
        assert!((impulse.x / impulse.dot(F) + 0.13).abs() < 1e-5);
        assert_eq!(h.impulse(F + V::X * 16., F), V::ZERO);
        assert_eq!(h.impulse(V::X * 16., F), V::ZERO);
    }

    #[test]
    fn passive_impacts_dissipate_energy_including_spin_and_head_recoil() {
        let m = setup();
        let arm = -F * R;
        for normal in [0.1, 3., 14., 28.] {
            for slip in [-15., -0.2, 0., 0.4, 16.] {
                for spin in [-75., 0., 86.] {
                    let v = -F * normal + V::X * slip;
                    let omega = UP * spin;
                    let (_, _, h) = drive(&m, F, v);
                    let rel = v + omega.cross(arm);
                    let j = h.impulse(rel, F);
                    let out = v + j / MASS;
                    let out_spin = omega + arm.cross(j) / flight::INERTIA;
                    let recoil = -j / h.effective_mass_kg;
                    let energy = |u: V, w: V| {
                        MASS * u.length_squared() + flight::INERTIA * w.length_squared()
                    };
                    assert!(
                        energy(out, out_spin) + h.effective_mass_kg * recoil.length_squared()
                            <= energy(v, omega) + 1e-5
                    );
                    let after = out + out_spin.cross(arm) - recoil;
                    assert!(after.x * rel.x >= -1e-5 && after.x.abs() <= rel.x.abs() + 1e-5);
                    assert!(after.dot(F) > 0.);
                }
            }
        }
    }

    // Contacts through the live continuous collision solver, including its
    // final ball angular velocity and coupled recoil.
    fn hit(n: V, spin: V, realistic: bool) -> (Contact, V) {
        let mut m = setup();
        m.realistic_physics = realistic;
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
        let v = -F * 12.;
        let meet = old[6].points[0] + n * scale_skull(F, n).length().recip();
        let start = meet - v * (0.5 * DT);
        let ball = &mut world.bodies[id];
        ball.set_translation(meet + v * (0.5 * DT), true);
        ball.set_linvel(v, true);
        ball.set_angvel(spin, true);
        assert!(m.contacts(ball, start, &old).is_none());
        assert_eq!(m.data.contacts.len(), 1);
        assert_eq!(m.data.mechanics.active.unwrap().recoils, 1);
        let c = m.data.contacts[0];
        assert_eq!((c.player, c.action), (6, "header"));
        (c, ball.angvel())
    }

    #[test]
    fn opt_in_keeps_the_same_sweep_and_changes_only_the_response() {
        let [(base, _), (new, _)] = [false, true].map(|flag| hit(F, V::ZERO, flag));
        assert_eq!((base.ball, base.fraction), (new.ball, new.fraction));
        assert!(base.heading.unwrap().transfer.is_none());
        assert_eq!(new.heading.unwrap().transfer.unwrap().support, 1.);
        assert!(V::from_array(new.after).dot(F) > V::from_array(base.after).dot(F));
    }

    #[test]
    fn mirrored_brow_contacts_reverse_deflection_and_sidespin() {
        let [(l, wl), (r, wr)] =
            [-0.62, 0.62].map(|x| hit((F + V::X * x).normalize(), V::ZERO, true));
        let [vl, vr] = [l, r].map(|c| V::from_array(c.after));
        assert!(vl.x < -1. && (vl.x + vr.x).abs() < 0.001);
        assert!(wl.y.abs() > 1. && (wl.y + wr.y).abs() < 0.001);
        assert!((vl.z - vr.z).abs() < 0.001);
        for (c, spin) in [(l, wl), (r, wr)] {
            let h = c.heading.unwrap();
            assert_eq!(h.technique, Some("glance"));
            let n = V::from_array(h.normal.unwrap());
            let j = (V::from_array(c.after) - V::from_array(c.before)) * MASS;
            assert!(((-R * n).cross(j) / flight::INERTIA).distance(spin) < 0.001);
        }
    }

    #[test]
    fn incoming_spin_changes_shear_but_not_normal_rebound() {
        let [(l, wl), (r, wr)] = [-30., 30.].map(|w| hit(F, UP * w, true));
        assert!((l.after[0] + r.after[0]).abs() < 0.001 && l.after[0].abs() > 0.1);
        assert!(wl.y < 0. && wr.y > 0. && wr.y < 30.);
        assert!((l.after[2] - r.after[2]).abs() < 0.001);
    }
}
