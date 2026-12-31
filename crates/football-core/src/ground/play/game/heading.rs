//! The swept contact fixes the point on the skull before any aiming assistance.
//! Measure its alignment in the runner's frame at the time of impact.
use super::*;
pub(super) mod aim;
pub use aim::Aim;
mod neck;
mod place;
mod relay;
pub use relay::Laid;
pub(super) use relay::Relay;
mod plan;
mod transfer;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Heading {
    pub zone: &'static str,
    pub alignment: f32,
    pub timing: f32,
    pub drive_mps: f32,
    pub effective_mass_kg: f32,
    /// Only available with the shaped skull and live neck motors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub technique: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normal: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer: Option<transfer::Transfer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neck: Option<neck::Neck>,
    /// What went into and came out of the collision, with `aerial_ai` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub impact: Option<Impact>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Impact {
    /// Velocity of the skin at the contact.
    pub skin: [f32; 3],
    pub spin_before: [f32; 3],
    pub spin_after: [f32; 3],
    /// Seconds after the planned contact, early if negative.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub late_s: Option<f32>,
    /// The point the header was meant for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<[f32; 3]>,
    /// The teammate of a planned lay-off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<Laid>,
}

impl Heading {
    pub(super) fn measure(face: V, n: V, relative: V, snap: f32, timing: f32) -> Self {
        // The rig stores the runner's facing, not a separate gaze. Approximate
        // tracking the incoming flight with at most 33 degrees of yaw. A ball
        // directly behind the player cannot turn their head around.
        let incoming = -flat(relative);
        let tracking = 0.35 * smooth(incoming.length() / 3.);
        let gaze = face
            .lerp(incoming.normalize_or(face), tracking)
            .normalize_or(face);
        // The forehead sits above the eye line. Track a dropping cross by
        // pitching up slightly, so a high frontal hit is distinct from a
        // ball falling straight onto the crown.
        let elevation = -relative.y / relative.length().max(3.);
        let pitch = (0.22 + 0.35 * elevation).clamp(-0.10, 0.50);
        let (sin, cos) = pitch.sin_cos();
        let front = n.dot(gaze * cos + UP * sin);
        let top = n.dot(UP * cos - gaze * sin);
        // Labels are only for replay. Force varies continuously across zones.
        let zone = if top > 0.68 {
            "crown"
        } else if front < -0.48 {
            "back"
        } else if front >= 0.68 {
            "forehead"
        } else {
            "temple"
        };
        let alignment = smooth((front + 0.4) / 1.2) * (1. - 0.7 * smooth((top.abs() - 0.5) / 0.45));
        Self {
            zone,
            patch: None,
            technique: None,
            normal: None,
            transfer: None,
            neck: None,
            impact: None,
            alignment,
            timing,
            drive_mps: snap * alignment * timing,
            // An eccentric strike recoils more easily. This is the inertia
            // coupled into the collision, not a change in anatomical mass.
            effective_mass_kg: header::EFFECTIVE_MASS * (0.56 + 0.44 * alignment),
        }
    }

    pub(super) fn impulse(self, rel: V, n: V) -> V {
        if let Some(t) = self.transfer {
            return t.impulse(rel, n, self.effective_mass_kg);
        }
        header::impulse_with_mass(rel, n, self.effective_mass_kg)
    }
}

// Approximate the swept ball/skull Minkowski sum as a slightly inflated
// ellipsoid. Scale a segment into unit-sphere space, preserving the fraction
// of the tick at impact. Its gradient gives the unassisted surface normal.
fn scale_skull(face: V, d: V) -> V {
    let across = side(face);
    face * (d.dot(face) / (R + 0.115))
        + across * (d.dot(across) / (R + 0.092))
        + UP * (d.y / (R + 0.121))
}

pub(super) fn sweep_head(face: V, start: V, motion: V) -> Option<f32> {
    let start = scale_skull(face, start);
    if start.length_squared() < (1.0_f32 - 0.00045).powi(2) {
        return None;
    }
    header::sweep_radius(start, scale_skull(face, motion), 1.).1
}

// Contact coordinates are measured before any aim assistance. Broad zone
// names remain the same for the existing viewer.
fn patch(zone: &'static str, lateral: f32, elevation: f32) -> &'static str {
    if zone != "forehead" {
        zone
    } else if lateral.abs() > 0.30 {
        if lateral > 0. { "left" } else { "right" }
    } else if elevation > 0.46 {
        "high"
    } else if elevation < -0.08 {
        "low"
    } else {
        "center"
    }
}

impl Match {
    // Supply the *target* swing of the finite-torque motor. A ball running
    // on over a player can be flicked with extension rather than flexion.
    // Lateral flexion and extension have less range than forward flexion.
    pub(super) fn neck_axis(&self, i: usize, ball: V) -> V {
        let r = self.players[i];
        let d = self.field.dir(i / self.field.n);
        let cmd = self.header_order(i).unwrap_or_default();
        let mate = i / self.field.n * self.field.n + cmd.mate.min(self.field.n - 1);
        let plan = self.heading_plan(i, ball);
        let target = if let Some(target) = self.aim_point(i, ball) {
            target
        } else if let Some((target, _)) = self.relayed[i] {
            target
        } else if let Some((target, _)) = plan {
            target
        } else if cmd.act == Act::Pass && mate != i {
            self.players[mate].pos
        } else {
            self.placed[i].unwrap_or(d * self.field.z)
        };
        let wish = flat(target - ball).normalize_or(d);
        let incoming = flat(r.vel - self.sight.1).normalize_or(r.face);
        let axis = (incoming + wish).normalize_or(r.face);
        let lateral = side(r.face);
        let run_on = smooth((-incoming.dot(wish) - 0.68) / 0.3);
        let turn = r.face.lerp(axis, 0.74).normalize_or(r.face);
        let reach = turn.dot(r.face);
        let forward = reach * (if reach < 0. { 0.56 } else { 1. });
        let swing = r.face * forward + lateral * (0.65 * turn.dot(lateral));
        let base = swing.lerp(-incoming * 0.51, run_on);
        if self.contact_physics {
            let controlled =
                cmd.act == Act::Pass || self.relayed[i].or(plan).is_some_and(|(_, snap)| snap < 2.);
            self.loaded_axis(i, wish, base, run_on, controlled)
        } else {
            base
        }
    }

    /// Refine the swept normal and coupled head mass, then add only the
    /// tangential skin velocity about the *moving* skull centre. The neck
    /// motor already displaced that centre before the continuous sweep.
    pub(super) fn drive_header(
        &self,
        i: usize,
        p: V,
        v: V,
        n: V,
        speed: V,
        mut strike: Heading,
    ) -> (V, V, Heading) {
        let face = self.players[i].face;
        let surface = scale_skull(face, scale_skull(face, n)).normalize_or(n);
        let lateral = surface.dot(side(face));
        let incoming = v - speed;
        let grazing = -surface.dot(incoming.normalize_or(-surface));
        let dive = self.dive.is_some_and(|d| d.can_head(i, self.tick))
            || self.approach_for(i).is_some_and(aerial::Approach::diving);
        strike.patch = Some(patch(strike.zone, lateral, surface.y));
        strike.technique = Some(if dive {
            "dive"
        } else if strike.zone == "back" {
            "back"
        } else if strike.zone == "crown" || (surface.y > 0.42 && grazing < 0.65) {
            "flick"
        } else if lateral.abs() > 0.33 || grazing < 0.63 {
            "glance"
        } else {
            "drive"
        });

        // The head and cervical spine recoil more freely when off-axis.
        // A glancing impulse sees the extra inverse mass |r x n|² / I.
        let coactivation = self.head_quality(i) * strike.timing;
        let coupling = 0.80 + 0.20 * coactivation;
        let pivot = face * 0.105 + UP * 0.044;
        let lever = pivot.cross(surface);
        let mut compliance = lever.length_squared() / 0.12;
        if self.open_header(i) {
            // Replace the vertical component of the isotropic inertia.
            // An off-centre blow twists a relaxed neck more easily than a
            // braced one. A centred forehead has zero yaw moment arm.
            let yaw_inertia = 0.045 + 0.045 * coactivation * strike.alignment;
            compliance += lever.y.powi(2) * (yaw_inertia.recip() - 1. / 0.12);
        }
        strike.effective_mass_kg =
            ((strike.effective_mass_kg * coupling).recip() + compliance).recip();
        let omega = if dive {
            self.dive_omega(i)
        } else {
            self.drives
                .get(i)
                .map_or(V::ZERO, |d| UP.cross(d.neck_rate()))
        };
        let omega = if self.realistic_physics {
            self.header_transfer(i, &mut strike, surface, grazing, dive, omega)
        } else {
            omega
        };
        // Subtract the ball radius from the centre-to-centre arm.
        let distance = scale_skull(face, n).length().recip();
        let arm = n * distance - surface * R;
        let skin = omega.cross(arm);
        let contact = speed + skin;
        // Aim once, with no synthetic snap term in the steering solve.
        strike.drive_mps = 0.;
        let mut control = strike;
        if self.open_header(i) {
            // Steering authority falls as the hit moves outside the brow.
            let eccentric = smooth((lever.y.abs() - 0.018) / 0.070);
            control.alignment *= 1. - 0.72 * eccentric;
        }
        let aligned = self.aim_header(i, p, v, surface, contact, Some(control));
        let aligned = if let Some(t) = strike.transfer {
            // A grazing hit retains more of the incoming line. Limit
            // steering before applying the measured change in brow pitch.
            let steered = aligned.lerp(surface, 0.65 * t.brush).normalize_or(surface);
            t.press(steered, face)
        } else {
            aligned
        };
        let hit = if (v - contact).dot(aligned) < 0. {
            aligned
        } else {
            surface
        };
        strike.normal = Some(hit.to_array());
        let axis = if dive { face } else { UP };
        strike.drive_mps = omega.cross(axis * 0.28 + arm).dot(hit).max(0.);
        (hit, contact, strike)
    }

    pub(super) fn neck_timing(&self, i: usize, fraction: f32) -> f32 {
        // Use the same animation clocks as the swept head. The velocity of
        // the rig itself always contributes, even when the extra drive fades.
        let phase = if self.full_physics
            && let Some(t) = self.diving_phase(i)
        {
            t
        } else if let Some(start) = self.jump[i] {
            (self.tick - start) as f32 * DT - 0.30
        } else if let Some(a) = self.approach_for(i) {
            (self.tick as i64 - a.attempt.meet as i64) as f32 * DT
        } else {
            return 1.;
        };
        let phase = if self.contact_physics && self.diving_phase(i).is_none() {
            self.neck_phase(i, self.sight.0, Some(phase))
                .unwrap_or(phase)
        } else {
            phase
        };
        let error = (phase - (1. - fraction) * DT).abs();
        1. - 0.85 * smooth((error - 0.035) / 0.155)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shaped() -> Match {
        let mut m = Match::new(Options {
            full_physics: true,
            ..Default::default()
        });
        m.players[6] = Runner::new(F * 12. + V::X * 8., F, 0);
        m.tick = 100;
        m
    }

    #[test]
    fn full_skull_sweep_tracks_temples_crown_and_face_without_retriggering() {
        for (axis, radius) in [
            (F, 0.115),
            (-F, 0.115),
            (UP, 0.121),
            (V::X, 0.092),
            (-V::X, 0.092),
        ] {
            let start = axis * (R + radius + 0.04);
            let t = sweep_head(F, start, -axis * 0.16).unwrap();
            assert!((t - 0.25).abs() < 1e-4);
            assert!(sweep_head(F, start, axis * 0.16).is_none());
            assert!(sweep_head(F, start - axis * 0.05, -axis * 0.16).is_none());
        }
        let grazing = V::X * (R + 0.104) + F * 0.20;
        assert!(sweep_head(F, grazing, -F * 0.40).is_none());
        assert!(sweep_head(V::X, grazing, -F * 0.40).is_some());
    }

    // Exercise the same shape and impulse path used in a real match. No
    // target velocity, artificial snap or preselected heading style.
    fn impact(n: V, incoming: V) -> Contact {
        let mut m = shaped();
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
        let radius = scale_skull(F, n).length().recip();
        let meet = old[6].points[0] + n * radius;
        let start = meet - incoming * (0.5 * DT);
        let ball = &mut world.bodies[id];
        ball.set_translation(meet + incoming * (0.5 * DT), true);
        ball.set_linvel(incoming, true);
        ball.set_angvel(V::ZERO, true);
        assert!(m.contacts(ball, start, &old).is_none());
        let c = m.data.contacts[0];
        assert_eq!((c.player, c.action), (6, "header"));
        assert!((c.fraction - 0.5).abs() < 0.001);
        c
    }

    #[test]
    fn full_brow_offsets_change_recoil_and_mirror_the_deflection() {
        let center = impact(F, -F * 13.).heading.unwrap();
        assert_eq!(center.patch, Some("center"));
        assert_eq!(center.technique, Some("drive"));
        assert_eq!(center.drive_mps, 0.);
        let [high, low] = [0.56, -0.24].map(|height| {
            impact((F + UP * height).normalize(), -F * 13.)
                .heading
                .unwrap()
                .patch
        });
        assert_eq!([high, low], [Some("high"), Some("low")]);
        let [left, right] =
            [1., -1.].map(|sign| impact((F + side(F) * 0.45 * sign).normalize(), -F * 13.));
        assert_eq!(left.heading.unwrap().patch, Some("left"));
        assert_eq!(right.heading.unwrap().patch, Some("right"));
        for hit in [left, right] {
            let h = hit.heading.unwrap();
            assert_eq!(h.technique, Some("glance"));
            assert!(h.effective_mass_kg < center.effective_mass_kg);
            assert!(V::from_array(hit.after).length() < 13.);
        }
        let l = V::from_array(left.after);
        let r = V::from_array(right.after);
        assert!(l.dot(side(F)) > 1. && (l.dot(side(F)) + r.dot(side(F))).abs() < 0.001);
        assert!((l.dot(F) - r.dot(F)).abs() < 0.001);
    }

    #[test]
    fn full_run_on_flick_keeps_forward_momentum_and_rear_header_returns_the_ball() {
        let flick = impact(UP, F * 12. - UP * 4.);
        assert_eq!(flick.heading.unwrap().technique, Some("flick"));
        let out = V::from_array(flick.after);
        assert!(out.dot(F) > 8. && out.y > 0.);
        let back = impact(-F, F * 10.);
        assert_eq!(back.heading.unwrap().technique, Some("back"));
        assert!(V::from_array(back.after).dot(F) < -1.);
    }

    #[test]
    fn full_extension_and_lateral_flexion_are_weaker_than_straight_drive() {
        let mut m = shaped();
        let p = m.players[6].pos + UP * 2.;
        m.sight.1 = -F * 10.;
        let straight = m.neck_axis(6, p);
        m.players[6].face = -F;
        let reverse = m.neck_axis(6, p);
        m.players[6].face = V::X;
        let side = m.neck_axis(6, p);
        assert!(straight.dot(F) > 0.9 && reverse.dot(F) > 0. && reverse.length() < 0.60);
        assert!(side.length() < straight.length() && side.dot(F) > 0.3);
    }

    #[test]
    fn full_motor_continuously_drives_the_head_without_a_second_snap_at_impact() {
        let [soft, firm, hard] = [Power::Soft, Power::Firm, Power::Hard].map(|power| {
            let mut m = shaped();
            m.jump[6] = Some(64);
            m.pilot[6] = Some(Command {
                power,
                ..Default::default()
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
            let velocity = (head - old[6].points[0]) / DT;
            let omega = UP.cross(m.drives[6].neck_rate());
            let meet = head.lerp(old[6].points[0], 0.5) + F * (R + 0.115);
            let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
            let ball = &mut world.bodies[id];
            ball.set_translation(meet + v * (0.5 * DT), true);
            ball.set_linvel(v, true);
            ball.set_angvel(V::ZERO, true);
            assert!(m.contacts(ball, meet - v * (0.5 * DT), &old).is_none());
            let hit = m.data.contacts[0];
            let strike = hit.heading.unwrap();
            let rel = v - velocity - omega.cross(F * 0.115);
            let out = V::from_array(hit.after);
            assert!(out.distance(v + strike.impulse(rel, F) / MASS) < 0.002);
            (strike.drive_mps, out.dot(F))
        });
        assert!(
            soft.0 < firm.0 && firm.0 < hard.0,
            "{soft:?} {firm:?} {hard:?}"
        );
        assert!(
            soft.1 < firm.1 && firm.1 < hard.1,
            "{soft:?} {firm:?} {hard:?}"
        );
    }

    // Hold the pose fixed for a single swept contact. Every trial has the
    // same closing speed so the differences come only from neck mechanics.
    fn strike(n: V, age: u32, power: Power, legacy: bool) -> Contact {
        let mut m = Match::new(Options {
            legacy_physics: legacy,
            ..Options::default()
        });
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        m.tick = 100;
        m.players[6] = Runner::new(F * 12. + V::X * 8., F, 0);
        m.jump[6] = Some(m.tick - age);
        m.pilot[6] = Some(Command {
            power,
            ..Command::default()
        });
        let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
        let start = old[6].points[0] + n * (R + 0.145);
        let ball = &mut world.bodies[id];
        ball.set_translation(start - n * 0.06, true);
        ball.set_linvel(-n * 7.2, true);
        ball.set_angvel(V::ZERO, true);
        assert!(m.contacts(ball, start, &old).is_none());
        assert_eq!(m.data.contacts.len(), 1);
        let c = m.data.contacts[0];
        assert_eq!((c.player, c.action), (6, "header"));
        assert!((c.fraction - 0.5).abs() < 0.001);
        c
    }

    #[test]
    fn heading_zone_changes_recoil_and_drive_before_the_aim_correction() {
        let [front, side, top, rear] = [F, V::X, UP, -F].map(|n| strike(n, 36, Power::Hard, false));
        let hits = [front, side, top, rear];
        let names = hits.map(|c| c.heading.unwrap().zone);
        assert_eq!(names, ["forehead", "temple", "crown", "back"]);
        for hit in hits {
            let h = hit.heading.unwrap();
            println!(
                "HEADING {} incoming={:.2} drive={:.2} outgoing={:.2} m/s",
                h.zone,
                V::from_array(hit.before).length(),
                h.drive_mps,
                V::from_array(hit.after).length()
            );
        }
        for pair in hits.windows(2) {
            let a = pair[0].heading.unwrap();
            let b = pair[1].heading.unwrap();
            assert!(a.effective_mass_kg > b.effective_mass_kg);
            assert!(a.drive_mps > b.drive_mps);
            assert!(V::from_array(pair[0].after).length() > V::from_array(pair[1].after).length());
        }
        assert_eq!(front.heading.unwrap().drive_mps, 7.);
        assert_eq!(rear.heading.unwrap().drive_mps, 0.);
        assert_eq!(rear.after, strike(-F, 36, Power::Soft, false).after);
        let other = strike(-V::X, 36, Power::Hard, false);
        assert!((V::from_array(side.after) + V::from_array(other.after)).length() < 0.001);
    }

    #[test]
    fn heading_out_of_phase_loses_extra_drive_but_keeps_the_passive_rebound() {
        let [early, on_time, late] = [13, 36, 60].map(|age| strike(F, age, Power::Hard, false));
        assert_eq!(on_time.heading.unwrap().timing, 1.);
        let speed = |c: Contact| V::from_array(c.after).length();
        let passive = strike(F, 36, Power::Soft, false);
        for c in [early, late] {
            assert!(c.heading.unwrap().timing < 0.2);
            assert!(speed(c) < speed(on_time));
            assert!(speed(c) > speed(passive));
        }
        assert_eq!(passive.heading.unwrap().drive_mps, 0.);
        assert!(speed(passive) > 1.);
    }

    #[test]
    fn heading_an_oblique_touch_has_less_steering_for_the_same_shot() {
        let mut m = Match::new(Options::default());
        m.pilot[6] = Some(Command {
            act: Act::Shot,
            ..Command::default()
        });
        let p = F * (m.field.z - 8.) + UP * 2.;
        let v = -V::X * 14. - UP * 3.;
        let n = (V::X - F * 0.8).normalize();
        // Same incoming velocity and contact normal, three different yaw angles.
        let [front, side, back] = [n, side(n), -n].map(|face| {
            let strike = Heading::measure(face, n, v, m.head_snap(6, p), 1.);
            m.aim_header(6, p, v, n, V::ZERO, Some(strike))
        });
        assert!(n.angle_between(front) > n.angle_between(side));
        assert!(n.angle_between(side) > 0.01);
        assert!(back.distance(n) < 0.00001);
    }

    #[test]
    fn heading_legacy_retains_the_old_full_speed_rear_strike() {
        let c = strike(-F, 60, Power::Hard, true);
        assert!(c.heading.is_none() && c.execution.is_none());
        let v = V::from_array(c.before);
        let old = v + header::impulse(v + F * 7., -F) / MASS;
        assert!(old.distance(V::from_array(c.after)) < 0.001);
    }
}
