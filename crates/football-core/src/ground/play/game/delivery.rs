//! Open-play service. Only the kick is planned. From boot contact onwards
//! both attackers and defenders must read the actual spinning ball.
use super::*;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Driven,
    Inswing,
    Outswing,
}

/// Target is a meeting point above ground. Landing is an uninterrupted
/// flight prediction from the *actual* post-contact velocity and spin.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Delivery {
    pub tick: u32,
    pub player: usize,
    pub receiver: usize,
    pub kind: Kind,
    pub target: [f32; 3],
    pub time: f32,
    pub velocity: [f32; 3],
    pub spin: [f32; 3],
    pub landing: [f32; 3],
    pub flight_time: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Service {
    pub velocity: V,
    // Legacy fixtures generate the spin along the final, noisy kick axis.
    pub spin: Option<V>,
    player: usize,
    receiver: usize,
    kind: Kind,
    target: V,
    time: f32,
}

impl Match {
    // Lead the runner, with a lower, quicker delivery into an open channel.
    // Set pieces and explicitly ordered crosses retain their own targeting.
    pub(super) fn delivery_plan(&self, from: V, player: usize, receiver: usize) -> Service {
        let f = self.field;
        let team = receiver / f.n;
        let d = f.dir(team);
        let r = self.players[receiver];
        let time = (flat(from).distance(r.pos) / 19.).clamp(0.94, 1.72);
        let run = r.vel.dot(d);
        let depth = f.z - r.pos.dot(d);
        let space = self.closest(receiver);
        let low = run > 2.2 && space > 2.4 && depth > 7. && depth < 21. && time < 1.42;
        let height = if low {
            0.80
        } else if space < 2.4 || time > 1.43 {
            2.08
        } else if depth > 17. {
            1.26
        } else {
            1.60
        };
        let time = if low { time } else { time.max(1.12) };
        let ahead = (run * time + if low { 0.68 } else { 0. }).clamp(-1., (depth - 4.).max(0.));
        let mut target = r.pos + d * ahead + V::X * r.vel.x * time * 0.65 + UP * height;

        // If a keeper is already coming out or the winger has reached the
        // byline, bend away from goal. Else bend in behind the defensive line.
        let keeper = (1 - team) * f.n;
        let advanced = !f.gone(keeper) && f.z - self.players[keeper].pos.dot(d) > 4.5;
        let kind = if low {
            Kind::Driven
        } else if advanced || f.z - from.dot(d) < 8. {
            Kind::Outswing
        } else {
            Kind::Inswing
        };
        let quality = self.technique(player);
        if !self.legacy_physics {
            let lead = match kind {
                Kind::Driven => 0.,
                Kind::Inswing => 0.42_f32.min((depth - ahead - 4.).max(0.)),
                Kind::Outswing => -0.55,
            };
            target += d * lead;
        }
        let way = flat(target - from).normalize_or(d);
        // side(way) produces topspin. way × d produces Magnus acceleration
        // towards goal on either flank, also after the change of ends.
        let bend = way.cross(d).y.signum();
        let w = if self.legacy_physics {
            side(way) * 9.
        } else {
            let (top, curl) = match kind {
                Kind::Driven => (14., 0.),
                Kind::Inswing => (-9., 32.),
                Kind::Outswing => (-14., -29.),
            };
            (side(way) * top + UP * (bend * curl)) * quality
        };
        Service {
            velocity: setpiece::launch(from, target, time, w),
            spin: (!self.legacy_physics).then_some(w),
            player,
            receiver,
            kind,
            target,
            time,
        }
    }

    pub(super) fn record_delivery(&mut self, cross: Service, ball: &RigidBody) {
        if self.legacy_physics {
            return;
        }
        let velocity = ball.linvel();
        let spin = ball.angvel();
        let (landing, flight_time) = setpiece::landing(ball.translation(), velocity, spin);
        self.data.open_crosses.push(Delivery {
            tick: self.tick,
            player: cross.player,
            receiver: cross.receiver,
            kind: cross.kind,
            target: cross.target.to_array(),
            time: cross.time,
            velocity: velocity.to_array(),
            spin: spin.to_array(),
            landing: landing.to_array(),
            flight_time,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSER: usize = 7;
    const RUNNER: usize = 9;
    fn wing(flank: f32, half: u8) -> (Match, V) {
        let mut m = Match::new(Options {
            size: 11,
            ..Default::default()
        });
        m.field.half = half;
        let d = m.field.dir(0);
        let goal = d * m.field.z;
        let from = goal - d * 14. + V::X * 21. * flank + UP * 0.15;
        m.players[PASSER].pos = flat(from);
        m.players[RUNNER].pos = goal - d * 12.;
        m.players[11].pos = goal - d * 2.;
        (m, from)
    }
    fn kick(m: &mut Match, from: V) -> (PhysicsWorld, RigidBodyHandle) {
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        ball.set_translation(from, true);
        ball.set_linvel(V::ZERO, true);
        ball.set_angvel(V::ZERO, true);
        m.owner = Some(PASSER);
        m.kick(
            ball,
            PASSER,
            Plan {
                kind: "cross",
                receiver: Some(RUNNER),
                target: m.players[RUNNER].pos,
            },
        );
        (world, id)
    }

    #[test]
    fn keeper_position_reverses_the_magnus_force_on_both_wings_and_after_half_time() {
        for half in [0, 1] {
            for flank in [-1., 1.] {
                let (mut m, from) = wing(flank, half);
                let d = m.field.dir(0);
                kick(&mut m, from);
                m.players[11].pos -= d * 4.;
                kick(&mut m, from);
                let [inward, outward] = m.data.open_crosses[..] else {
                    panic!()
                };
                assert_eq!((inward.kind, outward.kind), (Kind::Inswing, Kind::Outswing));
                let curve = |c: Delivery| {
                    let v = V::from_array(c.velocity);
                    let w = V::from_array(c.spin);
                    (flight::acceleration(v, w) - flight::acceleration(v, V::ZERO)).dot(d)
                };
                assert!(curve(inward) > 1. && curve(outward) < -1.);
                let gap = |a, b| (V::from_array(a) - V::from_array(b)).dot(d);
                assert!(gap(inward.target, outward.target) > 0.9);
                assert!(gap(inward.landing, outward.landing) > 0.9);
            }
        }
    }

    #[test]
    fn driven_cross_leads_a_free_runner_but_a_marker_requires_more_height() {
        let (mut m, from) = wing(1., 0);
        let d = m.field.dir(0);
        m.players[RUNNER].vel = d * 3.;
        kick(&mut m, from);
        m.players[12].pos = m.players[RUNNER].pos - d;
        kick(&mut m, from);
        let [driven, high] = m.data.open_crosses[..] else {
            panic!()
        };
        assert_eq!(driven.kind, Kind::Driven);
        assert_eq!(driven.spin[1], 0.);
        assert!(driven.target[1] < 1. && high.target[1] > 2.);
        assert!(driven.flight_time < high.flight_time);
        let lead = (V::from_array(driven.target) - m.players[RUNNER].pos).dot(d);
        assert!(lead > driven.time * 3.);
    }

    #[test]
    fn rapier_reaches_target_and_then_predicted_grass_without_steering() {
        for kind in [Kind::Inswing, Kind::Outswing, Kind::Driven] {
            let (mut m, from) = wing(-1., 0);
            let d = m.field.dir(0);
            match kind {
                Kind::Inswing => (),
                Kind::Outswing => m.players[11].pos -= d * 4.,
                Kind::Driven => m.players[RUNNER].vel = d * 3.,
            }
            let (mut world, id) = kick(&mut m, from);
            let c = m.data.open_crosses[0];
            assert_eq!(kind, c.kind);
            let reach = (c.time / DT) as u32;
            let land = (c.flight_time / DT) as u32;
            assert!(land > reach && land < 3 * HZ);
            assert!((c.landing[1] - R).abs() < 1e-5);
            for step in 1..=land {
                flight::prepare(&mut world.bodies[id]);
                world.step();
                let p = world.bodies[id].translation();
                if step == reach {
                    assert!(p.distance(V::from_array(c.target)) < 0.15, "{c:?} {p:?}");
                }
                if step == land {
                    assert!(p.distance(V::from_array(c.landing)) < 0.23, "{c:?} {p:?}");
                }
            }
        }
    }

    #[test]
    fn fatigue_reduces_curl_and_changes_actual_landing_without_moving_the_target() {
        let (mut m, from) = wing(1., 0);
        kick(&mut m, from);
        m.data.fitness[PASSER].energy = 0.55;
        m.data.fitness[PASSER].burst = 0.10;
        kick(&mut m, from);
        let [fresh, tired] = m.data.open_crosses[..] else {
            panic!()
        };
        assert_eq!(fresh.target, tired.target);
        assert!(fresh.spin[1].abs() > tired.spin[1].abs());
        assert!(fresh.landing[0] + 1. < tired.landing[0]);
    }

    #[test]
    fn explicit_and_legacy_crosses_keep_the_original_spin() {
        for legacy in [true, false] {
            let (mut m, from) = wing(-1., 0);
            m.legacy_physics = legacy;
            if !legacy {
                m.pilot[PASSER] = Some(Command::default());
            }
            let (world, id) = kick(&mut m, from);
            let ball = &world.bodies[id];
            let original = side(flat(ball.linvel()).normalize()) * 9.;
            assert!(ball.angvel().distance(original) < 1e-5);
            assert!(m.data.open_crosses.is_empty());
        }
    }
}
