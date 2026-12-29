//! The swept contact fixes the point on the skull before any aiming assistance.
//! Measure its alignment in the runner's frame at the time of impact.
use super::*;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Heading {
    pub zone: &'static str,
    pub alignment: f32,
    pub timing: f32,
    pub drive_mps: f32,
    pub effective_mass_kg: f32,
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
            alignment,
            timing,
            drive_mps: snap * alignment * timing,
            // An eccentric strike recoils more easily. This is the inertia
            // coupled into the collision, not a change in anatomical mass.
            effective_mass_kg: header::EFFECTIVE_MASS * (0.56 + 0.44 * alignment),
        }
    }

    pub(super) fn impulse(self, rel: V, n: V) -> V {
        header::impulse_with_mass(rel, n, self.effective_mass_kg)
    }
}

impl Match {
    pub(super) fn neck_timing(&self, i: usize, fraction: f32) -> f32 {
        // Use the same animation clocks as the swept head. The velocity of
        // the rig itself always contributes, even when the extra drive fades.
        let phase = if let Some(start) = self.jump[i] {
            (self.tick - start) as f32 * DT - 0.30
        } else if let Some(a) = self.approach_for(i) {
            (self.tick as i64 - a.attempt.meet as i64) as f32 * DT
        } else {
            return 1.;
        };
        let error = (phase - (1. - fraction) * DT).abs();
        1. - 0.85 * smooth((error - 0.035) / 0.155)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
