//! Footwork before a contested jump. Only suggest a ground velocity. The
//! existing steering, takeoff and collision stages own all physical movement.
use super::*;

pub(in super::super) struct Lane {
    pub(in super::super) pace: V,
    pub(in super::super) delay: f32,
}

impl Match {
    /// Compare a direct run with either shoulder of the nearest obstruction
    /// and a check step. A marker behind the runner is no reason to yield.
    pub(in super::super) fn jump_lane(&self, i: usize, pace: V, ball: V, left: f32) -> Lane {
        let direct = Lane { pace, delay: 0. };
        let horizon = (left - 0.30).min(0.68);
        let speed = pace.length();
        if horizon < 0.065 || speed < 0.4 {
            return direct;
        }
        let f = self.field;
        let r = self.players[i];
        let forward = pace / speed;
        let lateral = side(forward);
        let source = flat(ball - r.pos).normalize_or_zero();
        let limit = duel::WIDTH + 0.045;
        let free = |wish: V| {
            // A cut needs time to develop. Estimate mean velocity with a
            // bounded acceleration ramp instead of an instantaneous turn.
            let dv = wish - r.vel;
            let accel = 10.5 * self.data.fitness[i].capacity();
            let ramp = (dv.length() / accel).min(horizon);
            let avg = r.vel + dv.clamp_length_max(accel * horizon) * (1. - 0.5 * ramp / horizon);
            let mut room = limit;
            for j in f.ids(1 - i / f.n).skip(1) {
                let other = self.players[j];
                let gap = other.pos - r.pos;
                if gap.dot(forward) < 0. || gap.length_squared() > 12. * 12. {
                    continue;
                }
                let rel = avg - other.vel;
                let closing = gap.dot(rel);
                if closing <= 0. {
                    continue;
                }
                let t = (closing / rel.length_squared().max(1e-6)).min(horizon);
                room = room.min((gap - rel * t).length());
            }
            room
        };
        let clearance = free(pace);
        if clearance >= limit {
            return direct;
        }
        // If either side offers similar clearance, reach the ball-facing
        // shoulder first. Never cut through a second player for that bonus.
        let mut best = pace;
        let mut score = clearance;
        for candidate in [
            (forward * 0.90 + lateral * 0.42) * speed,
            (forward * 0.90 - lateral * 0.42) * speed,
            (forward * 0.66 + lateral * 0.74) * speed,
            (forward * 0.66 - lateral * 0.74) * speed,
            pace * 0.28,
        ] {
            let gap = free(candidate);
            if gap <= clearance {
                continue;
            }
            let progress = candidate.dot(forward) / speed;
            let inside = candidate.dot(lateral) * source.dot(lateral) / speed;
            let cost = (1. - progress) * 0.11 - inside * 0.025;
            if gap - cost > score {
                score = gap - cost;
                best = candidate;
            }
        }
        // A second defender with a clear line can beat a nearer teammate
        // who would need to brake or approach across the receiver's back.
        let lost = 1. - best.dot(forward) / speed;
        let turn = 1. - r.face.dot(source).max(0.);
        let delay = horizon * lost.max(0.) + (limit - clearance) * (0.21 + 0.10 * turn);
        Lane { pace: best, delay }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> Match {
        let mut m = Match::new(Options {
            size: 11,
            contact_physics: true,
            ..Default::default()
        });
        m.line_up_away(0, 14., 20.);
        m.players[9] = Runner::new(V::ZERO, F, 0);
        m.players[9].vel = F * 3.;
        m.players[13] = Runner::new(F * 1.45, -F, 0);
        m.sight = (V::X * 12. + UP * 3., -V::X * 15.);
        m
    }

    #[test]
    fn free_shoulders_favour_the_ball_side_without_adding_speed() {
        let m = field();
        let run = F * 3.;
        for side in [-1., 1.] {
            let plan = m.jump_lane(9, run, V::X * side * 15., 1.1);
            assert!(plan.delay > 0. && plan.pace.x * side > 1.);
            assert!(plan.pace.dot(F) > 0. && plan.pace.length() <= run.length());
        }
    }

    #[test]
    fn do_not_turn_across_a_second_marker_for_the_ball_side() {
        let mut m = field();
        m.players[14] = Runner::new(F * 1.1 + V::X * 0.7, -F, 0);
        let plan = m.jump_lane(9, F * 3., m.sight.0, 1.1);
        assert!(plan.pace.x < 0.);
    }

    #[test]
    fn a_trailing_opponent_or_an_open_run_needs_no_change() {
        let mut m = field();
        let pace = F * 3.;
        for (pos, vel) in [
            (-F * 0.7, F * 4.),
            (F * 1.45, F * 3.),
            (F * 1.45, V::X * 4.),
        ] {
            m.players[13].pos = pos;
            m.players[13].vel = vel;
            let plan = m.jump_lane(9, pace, m.sight.0, 1.1);
            assert_eq!((plan.pace, plan.delay), (pace, 0.));
        }
        m.players[13].pos = F * 1.45;
        m.players[13].vel = V::ZERO;
        m.field.out = 1 << 13;
        assert_eq!(m.jump_lane(9, pace, m.sight.0, 1.1).pace, pace);
    }

    #[test]
    fn a_crossing_marker_only_blocks_a_simultaneous_intersection() {
        let mut m = field();
        let pace = F * 3.;
        m.players[13].pos = F * 1.5 + V::X * 1.5;
        assert_eq!(m.jump_lane(9, pace, m.sight.0, 1.1).delay, 0.);
        m.players[13].vel = -V::X * 3.;
        assert!(m.jump_lane(9, pace, m.sight.0, 1.1).delay > 0.);
        assert_eq!(m.jump_lane(9, pace, m.sight.0, 0.34).pace, pace);
    }

    fn run(contact: bool, marked: bool) -> (f32, f32) {
        let mut m = field();
        m.contact_physics = contact;
        if !marked {
            m.players[13].pos += V::X * 3.;
        }
        let run = Approach {
            attempt: Attempt {
                player: 9,
                tick: 0,
                meet: 144,
                choice: Choice::Jump,
            },
            hip: F * 3.6,
            face: F,
            committed: false,
            turns: 0,
        };
        let mut closest = f32::INFINITY;
        let mut lateral = 0_f32;
        for t in 0..108 {
            m.tick = t;
            let before = m.players[9];
            run.steer(&mut m, 7.35, 1.);
            let after = m.players[9];
            assert!(before.vel.distance(after.vel) <= 10.5 * DT + 1e-5);
            assert!((after.pos - before.pos).distance(after.vel * DT) < 1e-5);
            closest = closest.min(after.pos.distance(m.players[13].pos));
            lateral = lateral.max(after.pos.x);
        }
        (closest, lateral)
    }

    #[test]
    fn a_live_far_post_cross_can_still_be_contested_in_the_air() {
        let mut session = live::Session::start(
            Options {
                size: 11,
                seconds: 8,
                contact_physics: true,
                ..Default::default()
            },
            true,
            Some(live::Wing::Right),
        )
        .unwrap();
        for frame in 0..240 {
            let mut input = live::Input::default();
            match frame {
                // The kick needs its backswing before the same jump.
                4 => {
                    input.act = Act::Cross;
                    input.x = -1.;
                    input.power = 0.82;
                }
                49 => input.jump = true,
                57 => {
                    input.act = Act::Shot;
                    input.power = 1.;
                }
                _ => {}
            }
            session.step(input).unwrap();
        }
        let result = session.into_replay().unwrap().outcome;
        let service = result.open_crosses.first().unwrap();
        assert!(service.target[0] < -3.);
        let stats = result.mechanics.full.unwrap();
        assert!(stats.air_duels > 0 && stats.contested_jumps >= 2);
        let hit = result
            .contacts
            .iter()
            .find(|c| c.tick > service.tick)
            .unwrap();
        assert_eq!((hit.player, hit.action), (service.receiver, "header"));
        assert!(hit.execution.as_ref().unwrap().contest > 0.);
    }

    #[test]
    fn the_run_bends_before_takeoff_without_warp_or_air_steering() {
        let open = run(false, false);
        assert_eq!(run(true, false), open);
        let (direct, _) = run(false, true);
        let (around, offset) = run(true, true);
        println!(
            "minimum planned gap {direct:.4} -> {around:.4} m, peak lateral displacement {offset:.4} m"
        );
        assert!(around > direct + 0.4 && offset > 0.4);
        let mut m = field();
        m.jump[9] = Some(0);
        m.tick = 1;
        let approach = Approach {
            attempt: Attempt {
                player: 9,
                tick: 0,
                meet: 37,
                choice: Choice::Jump,
            },
            hip: V::X * 3.,
            face: V::X,
            committed: false,
            turns: 0,
        };
        let vel = m.players[9].vel;
        approach.steer(&mut m, 7.35, 1.);
        assert_eq!(m.players[9].vel, vel);
    }
}
