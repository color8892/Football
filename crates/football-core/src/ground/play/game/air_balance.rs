//! Deflection of a jumper's upper body in the live collision rig.
use super::*;

/// Radians of tilt towards each horizontal direction. The runner already
/// receives the translational impulse: only the moment about the hips is new.
#[derive(Clone, Copy, Default)]
pub(super) struct Sway {
    tilt: V,
    rate: V,
}

const STOP: f32 = 0.16;

impl Sway {
    pub(super) fn impact(&mut self, change: V, lateral: f32, brace: f32, grit: f32) {
        // Approximate a high shoulder hit: 20% of the normal impulse at
        // 0.32 m, divided by a mass-specific inertia of 0.080 m². Lateral
        // blows have less opposition from the trunk than frontal blows.
        let turn = (0.20 * 0.32 / 0.080) * (0.76 + 0.24 * lateral) * (1. - 0.58 * brace) / grit;
        self.rate += flat(change) * turn;
    }

    fn step(&mut self, brace: f32) {
        // Critically damped torso. Bracing after touchdown restores posture
        // more quickly. Cap angular speed even under simultaneous impacts.
        let frequency = 8. + 10. * brace;
        let accel = -(self.tilt * frequency + self.rate * 2.) * frequency;
        self.rate = (self.rate + accel * DT).clamp_length_max(4.5);
        self.tilt += self.rate * DT;
        if self.tilt.length_squared() > STOP * STOP {
            let outward = self.tilt.normalize();
            self.tilt = outward * STOP;
            self.rate -= outward * self.rate.dot(outward).max(0.);
        }
        if self.tilt.length_squared() < 1e-10 && self.rate.length_squared() < 1e-8 {
            *self = Self::default();
        }
    }

    pub(super) fn apply(&self, rig: &mut Rig) {
        if self.tilt == V::ZERO {
            return;
        }
        // Rigidly rotate the trunk and attached hands about the pelvis.
        // Match::contacts sweeps these same points, including their velocity.
        let rotation = Rotation::from_scaled_axis(UP.cross(self.tilt));
        let hip = rig.points[2];
        for k in [0, 1, 5, 6] {
            rig.points[k] = hip + rotation * (rig.points[k] - hip);
        }
    }
}

impl Match {
    pub(super) fn advance_sway(&mut self) {
        if self.legacy_physics {
            return;
        }
        for i in 0..self.sway.len() {
            let sway = &self.sway[i];
            if sway.tilt == V::ZERO && sway.rate == V::ZERO {
                continue;
            }
            if self.field.gone(i) {
                self.sway[i] = Sway::default();
                continue;
            }
            let brace = self.brace(i);
            self.sway[i].step(brace);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn challenge(legacy_physics: bool) -> Match {
        let mut m = Match::new(Options {
            legacy_physics,
            ..Options::default()
        });
        m.tick = 100;
        for i in 0..m.players.len() {
            let at = V::X * (i as f32 * 2. - 13.);
            m.players[i] = Runner::new(at, F, 0);
            m.targets[i] = at;
        }
        for (i, side) in [(4, -1.), (9, 1.)] {
            let at = F * 12. + V::X * 0.27 * side;
            m.players[i] = Runner::new(at, F, 0);
            m.players[i].vel = -V::X * 2.1 * side;
            m.targets[i] = at;
            m.skills[i].grit = 1.;
            m.jump[i] = Some(75);
        }
        assert!(m.movement(UP * 3., V::ZERO).is_none());
        m
    }

    #[test]
    fn live_collision_tilts_both_jumpers_and_leaves_feet_fixed() {
        let old = challenge(true);
        assert_eq!(old.data.mechanics.aerial_impacts, [0; 2]);
        assert_eq!(old.sway[4].tilt, V::ZERO);

        let mut m = challenge(false);
        assert_eq!(m.data.mechanics.aerial_impacts, [1, 1]);
        for _ in 0..10 {
            m.tick += 1;
            m.advance_sway();
        }
        assert!((m.sway[4].tilt + m.sway[9].tilt).length() < 1e-6);
        for (i, side) in [(4, -1.), (9, 1.)] {
            let after = m.pose(i).points;
            m.sway[i] = Sway::default();
            let before = m.pose(i).points;
            let head = (after[0].x - before[0].x) * side;
            let chest = (after[1].x - before[1].x) * side;
            assert!(head > chest && chest > 0.01);
            assert_eq!(&before[2..5], &after[2..5]);
            for j in [0, 1, 5, 6] {
                let length = |p: [V; 7]| p[j].distance(p[2]);
                assert!((length(before) - length(after)).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn the_same_grazing_cross_hits_only_the_displaced_head() {
        // Keep the exact same balance loss, player velocity and ball path
        // while removing only the rotational response in the control.
        for tilted in [false, true] {
            let mut m = challenge(false);
            let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
            let ball = &mut world.bodies[id];
            for _ in 0..9 {
                m.tick += 1;
                m.advance_sway();
            }
            let sway = std::mem::take(&mut m.sway[9]);
            let origin = m.pose(9).points[0] + V::X * (R + 0.115 + 0.015);
            if tilted {
                m.sway[9] = sway;
            }
            let old: Vec<_> = (0..m.players.len()).map(|i| m.pose(i)).collect();
            let start = origin + F * 0.20;
            ball.set_translation(origin, true);
            ball.set_linvel(-F * 0.20 / DT, true);
            m.tick += 1;
            m.advance_sway();
            assert!(m.contacts(ball, start, &old).is_none());
            if tilted {
                let hit = m.data.contacts.last().unwrap();
                assert_eq!((hit.player, hit.part), (9, "head"));
                let center = old[9].points[0].lerp(m.pose(9).points[0], hit.fraction);
                assert!(center.distance(V::from_array(hit.center)) < 1e-5);
            } else {
                assert!(m.data.contacts.is_empty());
            }
        }
    }

    #[test]
    fn support_reduces_response_and_landing_damps_repeated_impacts() {
        let mut m = Match::new(Options::default());
        m.tick = 100;
        for (i, start, speed) in [(1, 99, 2.), (2, 65, 2.), (3, 22, 2.), (4, 65, 0.15)] {
            m.jump[i] = Some(start);
            m.skills[i].grit = 1.;
            m.absorb(i, V::X * speed, UP * 2., true);
        }
        m.advance_sway();
        assert!(m.sway[1].tilt.x > 0. && m.sway[1].tilt.x < m.sway[2].tilt.x);
        assert_eq!(m.sway[3].tilt, V::ZERO);
        assert_eq!(m.sway[4].tilt, V::ZERO);
        assert_eq!(m.data.mechanics.aerial_impacts, [2, 0]);
        for _ in 0..24 {
            m.tick += 1;
            m.absorb(2, V::X * 7., UP * 2., true);
            m.advance_sway();
            assert!(m.sway[2].tilt.length() <= STOP + 1e-6);
        }
        assert!((m.sway[2].tilt.length() - STOP).abs() < 1e-6);
        m.jump.fill(None);
        for _ in 0..HZ {
            m.tick += 1;
            m.advance_sway();
        }
        assert_eq!(m.sway[2].tilt, V::ZERO);
        assert_eq!(m.sway[2].rate, V::ZERO);
    }
}
