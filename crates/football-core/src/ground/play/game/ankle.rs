//! The sweep supplies the foot actually reaching the ball. The driven boot
//! models the ankle motion within that contact interval. There is one impulse
//! for both launch and spin, with no subsequent course correction.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Sweep {
    pub foot: usize,
    pub normal: V,
    pub velocity: V,
}

impl Match {
    /// Preview the measured boot transfer before an AI cross. Adjust the
    /// swing and brush, never the resulting ball velocity. The request
    /// already includes fatigue, pressure and the kick's random error.
    pub(super) fn strike_service(
        &self,
        i: usize,
        hit: Sweep,
        ball: &RigidBody,
        request: V,
        spin: V,
        pace_limit: f32,
    ) -> (V, V) {
        let (impulse, rotation) = self.strike_ankle(i, hit, ball, request, spin);
        if impulse == V::ZERO {
            return (impulse, rotation);
        }
        let miss = request - (ball.linvel() + impulse / MASS);
        // A late change of the striking face has limited range, especially
        // on a short cross. A poor plant or fast incoming ball can still
        // leave the delivery well short or wide.
        let gain = 0.8 * self.players[i].balance.clamp(0., 1.);
        let swing = request + (miss * gain).clamp_length_max((0.10 * request.length()).min(2.4));
        let aim = flat(swing).clamp_length_max(pace_limit) + UP * swing.y;
        // Only spin transverse to the intended flight produces Magnus
        // acceleration. Rolling spin along the flight axis can be retained.
        let axis = request.normalize_or_zero();
        let error = spin - rotation;
        let brush = spin + ((error - axis * error.dot(axis)) * gain).clamp_length_max(12.);
        self.strike_ankle(i, hit, ball, aim, brush)
    }

    pub(super) fn strike_ankle(
        &self,
        i: usize,
        hit: Sweep,
        ball: &RigidBody,
        target: V,
        spin: V,
    ) -> (V, V) {
        let r = self.players[i];
        let way = flat(target).normalize_or(r.face);
        let plant = if hit.foot == r.active {
            self.plant_quality(i, way)
        } else {
            self.plant_quality_for(i, way, hit.foot)
        };
        hit.strike(r, plant, ball.linvel(), ball.angvel(), target, spin)
    }
}

impl Sweep {
    fn strike(self, r: Runner, plant: f32, incoming: V, omega: V, target: V, spin: V) -> (V, V) {
        let aim = target.normalize_or(r.face);
        let run = r.vel.clamp_length_max(9.);
        let swing = (self.velocity - run).clamp_length_max(12.);
        let clean = self.normal.dot(aim).clamp(0., 1.);
        let support = plant.clamp(0., 1.) * r.balance.clamp(0., 1.);
        let mass = 4.5 + 2.5 * support;
        // Aim into part of the incoming lateral motion. Limit the correction
        // on a bad first touch so the boot cannot reverse a fast escape.
        let lateral = incoming - aim * incoming.dot(aim);
        let axis = (target - lateral.clamp_length_max(4.) * 0.76).normalize_or(aim);
        // Solve I Δω = (-R n) × J for the intended offset from the impulse
        // axis. The spin component along that axis cannot be commanded.
        let change = (target - incoming).dot(axis).max(0.);
        let offset = ((spin - omega).cross(axis) * (flight::INERTIA / (R * MASS * change.max(4.))))
            .clamp_length_max(0.19);
        let nominal = axis * (1. - offset.length_squared()).sqrt() + offset;
        // A spherical toe gives the impact location but does not describe
        // the flat striking face. Use the oblique part to bias that face.
        let miss = self.normal - aim * self.normal.dot(aim);
        let n = (nominal + miss * (0.035 + 0.045 * (1. - support))).normalize_or(aim);
        let arm = -R * n;
        let surface = incoming + omega.cross(arm);
        let gain = (1. + STRIKE.restitution) / (1. + MASS / 7.);
        let transfer = 0.88 + 0.07 * support + 0.05 * clean;
        let pace = target.dot(n) * transfer / gain
            + 0.17 * incoming.dot(n)
            + 0.09 * run.dot(n)
            + 0.08 * swing.dot(n);
        // Friction converts a tangential brush of the boot into spin.
        // The swept foot motion is world-space, so remove the runner's
        // speed before adding the swing contribution.
        let brush = (axis - nominal * axis.dot(nominal))
            * change
            * (1. + MASS / mass + MASS * R * R / flight::INERTIA);
        // Even a straight swing slides across an off-centre contact.
        let slip = brush + (nominal - n) * pace + surface * 0.80 + swing * 0.12 + run * 0.06;
        let boot = n * pace.clamp(0., 22.) + (slip - n * slip.dot(n)).clamp_length_max(16.);
        let impulse = header::contact_impulse(surface - boot, n, STRIKE.restitution, mass);
        let outgoing = (incoming + impulse / MASS).clamp_length_max(35.);
        let applied = (outgoing - incoming) * MASS;
        let rotation = (omega + arm.cross(applied) / flight::INERTIA).clamp_length_max(95.);
        (applied, rotation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boot() -> Sweep {
        Sweep {
            foot: 0,
            normal: F,
            velocity: F * 6.,
        }
    }

    #[test]
    fn approach_and_relative_foot_swing_each_transfer_momentum() {
        let speed = |run, swing, plant, balance| {
            let mut r = Runner::new(V::ZERO, F, 0);
            r.vel = F * run;
            r.balance = balance;
            let hit = Sweep {
                velocity: r.vel + F * swing,
                ..boot()
            };
            hit.strike(r, plant, V::ZERO, V::ZERO, F * 20., V::ZERO)
                .0
                .dot(F)
                / MASS
        };
        let good = speed(4., 6., 1., 1.);
        let reverse = speed(-4., 6., 1., 1.);
        let soft = speed(4., 1., 1., 1.);
        let sliding = speed(4., 6., 0., 1.);
        let off = speed(4., 6., 1., 0.3);
        println!(
            "A116 m/s aligned={good:.3} reverse={reverse:.3} slow_swing={soft:.3} sliding={sliding:.3} off_balance={off:.3}"
        );
        assert!(good > reverse + 0.8 && good > soft + 0.4);
        assert!(good > off && off > sliding && sliding > 12.);
    }

    #[test]
    fn oblique_contacts_mirror_direction_and_sidespin() {
        let off = |x: f32| {
            Sweep {
                normal: (F + V::X * x).normalize(),
                ..boot()
            }
            .strike(
                Runner::new(V::ZERO, F, 0),
                1.,
                V::ZERO,
                V::ZERO,
                F * 20.,
                V::ZERO,
            )
        };
        let (straight, _) = off(0.);
        let (a, wa) = off(1.);
        let (b, wb) = off(-1.);
        assert!(a.x > 0. && (a.x + b.x).abs() < 1e-6);
        assert!(wa.y.abs() > 1. && (wa.y + wb.y).abs() < 1e-5);
        assert!(a.dot(F) < straight.dot(F));
    }

    #[test]
    fn crossing_brush_produces_spin_from_the_same_impulse() {
        let r = Runner::new(V::ZERO, F, 0);
        // Isolate the requested brush first, then add measured swing.
        let neutral = Sweep {
            velocity: V::ZERO,
            ..boot()
        };
        let (j, spin) = neutral.strike(r, 1., V::ZERO, V::ZERO, F * 20., UP * 32.);
        assert!((j.x / MASS).abs() < 0.1);
        assert!((spin.y - 32.).abs() < 0.1);
        let (j2, opposite) = neutral.strike(r, 1., V::ZERO, V::ZERO, F * 20., -UP * 32.);
        assert_eq!(j.dot(F), j2.dot(F));
        assert!((opposite.y + spin.y).abs() < 1e-4);
        let (_, driven) = boot().strike(r, 1., V::ZERO, V::ZERO, F * 20., UP * 32.);
        assert!(driven.y > spin.y);
        println!(
            "A116 brush {:.3} rad/s, with measured swing {:.3} rad/s",
            spin.y, driven.y
        );
    }

    #[test]
    fn incoming_speed_changes_impulse_and_overtaking_ball_is_not_pulled() {
        let hit = |incoming| {
            boot()
                .strike(
                    Runner::new(V::ZERO, F, 0),
                    1.,
                    F * incoming,
                    V::ZERO,
                    F * 14.,
                    V::ZERO,
                )
                .0
                .dot(F)
        };
        assert!(hit(-3.) > hit(0.) && hit(0.) > hit(3.));
        assert_eq!(hit(18.), 0.);
    }

    #[test]
    fn extreme_contact_has_bounded_speed_and_spin() {
        for v in [-35., -15., 0., 15., 34.] {
            let hit = Sweep {
                velocity: V::X * 200. + F * 120.,
                ..boot()
            };
            let (j, w) = hit.strike(
                Runner::new(V::ZERO, F, 0),
                1.,
                F * v,
                UP * 90.,
                F * 120.,
                UP * 500.,
            );
            assert!((F * v + j / MASS).length() <= 35.0001);
            assert!(w.length() <= 95.0001);
        }
    }

    #[test]
    fn kick_requires_measured_foot_and_preserves_restarts_and_previous_mode() {
        let kick = |enabled, restart: bool, hit| {
            let mut m = Match::new(Options {
                contact_physics: enabled,
                calibrated: true,
                ..Default::default()
            });
            m.dead = restart.then_some(Restart::new("kickoff", 0, V::ZERO));
            let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
            let ball = &mut world.bodies[id];
            ball.set_translation(UP * R, true);
            m.kick_contact(
                ball,
                1,
                Plan {
                    kind: "pass",
                    target: F * 12.,
                    receiver: Some(2),
                },
                hit,
            );
            (ball.linvel(), ball.angvel())
        };
        let hit = Some(Sweep {
            normal: V::X,
            ..boot()
        });
        let ordinary = kick(false, false, None);
        assert_eq!(ordinary, kick(false, false, hit));
        assert_eq!(ordinary, kick(true, false, None));
        assert_eq!(kick(true, true, hit), kick(false, true, None));
        let measured = kick(true, false, hit);
        assert_ne!(measured.0, ordinary.0);
        assert_ne!(measured.1, ordinary.1);
    }
}
