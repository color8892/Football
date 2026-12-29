//! Low crosses for one diving forward, isolated from open-play tactics.
//! The approach and dive are committed before the cross. The ordinary swept
//! contact solver, not a scheduled event, decides whether the ball is met.
use super::*;

pub(super) const PERIOD: u32 = 3 * HZ;
const STRIKER: usize = 9;
const WINGER: usize = 7;
const PACE: f32 = 4.5;
const LAUNCH: u32 = 96;
pub(super) const LAND: f32 = 0.46;
#[derive(Clone, Copy)]
pub(super) struct Dive {
    pub start: u32,
}

impl Sim {
    pub(super) fn start_dive(&mut self, attempt: u32) {
        let mut noise = Noise::new(self.c.seed ^ 0xd17e_0000 ^ attempt.wrapping_mul(0x9e37_79b9));
        let m = &mut self.m;
        let ball = &mut self.world.bodies[self.id];
        let f = m.field;
        let dir = f.dir(0);
        let flank = sign((attempt % 2) as usize);
        let spot = dir * (f.z - 9.) + side(dir) * (noise.uniform() * 4. - 2.);
        self.next = None;
        m.restart(Restart::new("drill", 0, spot), ball);
        m.dead = None;
        m.headed = None;
        m.line_up_away(0, 14., 20.);
        m.roles.fill("set");
        let time = 1.075;
        let from = spot + side(dir) * flank * 17. - dir * 2. + UP * R;
        let to =
            spot + dir * ((noise.uniform() - 0.5) * 0.34) + UP * (0.67 + noise.uniform() * 0.18);
        m.players[WINGER] =
            Runner::new(flat(from) + side(dir) * flank * 0.8, -side(dir) * flank, 0);
        let mut r = Runner::new(spot - dir * (PACE * time + 0.67), dir, 0);
        r.vel = dir * PACE;
        m.players[STRIKER] = r;
        m.roles[STRIKER] = "run";
        m.dive = Some(Dive { start: m.tick });
        ball.set_translation(from, true);
        ball.set_linvel(setpiece::launch(from, to, time, V::ZERO), true);
        m.crossed(WINGER, STRIKER, &[STRIKER], to.y);
        m.capture(&mut self.old);
    }
}

impl Match {
    // Diving has its own horizontal rig, so the neck extends against the
    // falling chest then flexes into the ball. Its motion stays continuous on
    // a miss. Both the sweep and angular surface velocity use the same phase.
    pub(super) fn diving_phase(&self, i: usize) -> Option<f32> {
        if let Some(dive) = self.dive.filter(|_| i == STRIKER) {
            return Some(dive.age(self.tick) - 0.27);
        }
        self.approach_for(i)
            .filter(|a| a.diving())
            .map(|a| (self.tick as i64 - a.attempt.meet as i64) as f32 * DT)
    }

    fn dive_pitch(&self, i: usize, phase: f32) -> f32 {
        // Keep the line of sight clear on approach. The whole pulse has
        // zero slope at both ends, before the palms begin to bear weight.
        let effort = self.head_snap(i, self.players[i].pos) / 7.;
        let load = smooth((phase + 0.22) / 0.145);
        let release = smooth((phase + 0.075) / 0.13);
        let relax = smooth((phase - 0.055) / 0.15);
        (-0.18 * load + 0.30 * release - 0.12 * relax) * effort
    }

    pub(super) fn dive_neck(&self, i: usize, rig: &mut Rig) {
        if let Some(phase) = self.diving_phase(i) {
            let axis = side(self.players[i].face);
            let angle = self.dive_pitch(i, phase);
            let radius = rig.points[0] - rig.points[1];
            rig.points[0] = rig.points[1] + Rotation::from_scaled_axis(axis * angle) * radius;
        }
    }

    pub(super) fn dive_omega(&self, i: usize) -> V {
        self.diving_phase(i).map_or(V::ZERO, |phase| {
            side(self.players[i].face)
                * ((self.dive_pitch(i, phase) - self.dive_pitch(i, phase - DT)) / DT)
        })
    }
}

impl Dive {
    fn age(self, tick: u32) -> f32 {
        (tick - self.start) as f32 * DT - LAUNCH as f32 * DT
    }

    // The approach is fixed, but the direction and power of the header can
    // still be ordered on the way in, including below standing head height.
    pub fn can_head(self, player: usize, tick: u32) -> bool {
        player == STRIKER && self.age(tick) < LAND
    }

    // Preserve horizontal momentum in the air. Grass friction arrests the
    // slide even if the referee has already signalled a goal or a ball out.
    pub fn advance(self, m: &mut Match) {
        let t = self.age(m.tick);
        let r = &mut m.players[STRIKER];
        let old = r.vel;
        r.steer(if t < LAND { r.face * PACE } else { V::ZERO }, 9.5);
        r.run_feet(false);
        m.data.fitness[STRIKER].step(
            r.vel.length(),
            (r.vel - old).length() / DT,
            m.tick == self.start + LAUNCH,
        );
    }

    pub fn apply(self, m: &Match, i: usize, rig: &mut Rig) {
        let t = self.age(m.tick);
        if i != STRIKER || !(-0.2..1.8).contains(&t) {
            return;
        }
        Self::pose_at(m.players[i], t, rig);
    }

    pub(super) fn pose_at(r: Runner, t: f32, rig: &mut Rig) {
        rig.phase = "dive_header";
        let weight = window(t, -0.2, 1.8, 0.2);
        let rise = smooth((t - 0.85) / 0.80);
        let fall = smooth((t + 0.14) / 0.45);
        // At release the hips have 0.96 m/s upward speed. From then until
        // landing their height follows gravity; the arms absorb the last drop.
        let air = t.clamp(0., LAND);
        let height = 0.79 + 0.96 * air - 4.905 * air * air + 0.72 * rise;
        let hip = r.pos + UP * height;
        let pitch = (0.16 + 1.30 * fall) * (1. - smooth((t - 0.62) / 0.92));
        let axis = UP * pitch.cos() + r.face * pitch.sin();
        let head = hip + axis * 0.68;
        let chest = hip.lerp(head, 0.58);
        let mut points = rig.points;
        points[0] = head;
        points[1] = chest;
        points[2] = hip;
        for j in 0..2 {
            let out = side(r.face) * sign(j);
            let follow =
                smooth((t + 0.06) / 0.38) * (1. - smooth((t - 0.80 - 0.12 * j as f32) / 0.60));
            let trail = r.pos + out * 0.14 - r.face * 0.72
                + UP * (0.09 + window(t, -0.08, 0.74, 0.30) * (0.42 + 0.12 * sign(j)));
            points[3 + j] = rig.points[3 + j].lerp(trail, follow);
            let catch = window(t, 0.10, 1.42, 0.32);
            let reach = r.face * (-0.14 + 0.40 * catch) + out * 0.12 - UP * 0.43;
            let mut hand = chest + out * 0.19 + reach;
            hand.y = hand.y.max(0.10);
            points[5 + j] = hand;
        }
        for (marker, target) in rig.points.iter_mut().zip(points) {
            *marker = marker.lerp(target, weight);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use env::{Env, Start, TEAM};

    #[test]
    fn full_dive_power_moves_the_neck_before_actual_contact_and_still_recovers() {
        let play = |power: Power| {
            let mut env = Env::new(
                Options {
                    size: TEAM,
                    seconds: 6,
                    seed: 3,
                    full_physics: true,
                    ..Options::default()
                },
                Start::parse("header-dive").unwrap(),
                true,
            )
            .unwrap();
            let mut orders = [None; 2 * TEAM];
            orders[STRIKER] = Some(Command {
                act: Act::Shot,
                power,
                ..Command::default()
            });
            while !env.done() {
                env.step(&orders);
            }
            env.finish()
        };
        let [soft, hard] = [Power::Soft, Power::Hard].map(play);
        let skull =
            |game: &Game, f: usize| V::from_array(game.frames[f].players[STRIKER].points[0]);
        assert!(skull(&hard, 30).y > skull(&soft, 30).y + 0.015);
        for game in [&soft, &hard] {
            let hits: Vec<_> = game
                .outcome
                .contacts
                .iter()
                .filter(|c| c.action == "header")
                .collect();
            assert_eq!(hits.len(), 2);
            for c in hits {
                assert_eq!(c.player, STRIKER);
                assert_eq!(c.heading.unwrap().technique, Some("dive"));
                assert!(V::from_array(c.center).y < 1.);
                assert!(V::from_array(c.after).is_finite());
            }
            assert!(skull(game, 81).y > 1.45);
        }
        let difference = V::from_array(hard.outcome.contacts[0].after)
            .distance(V::from_array(soft.outcome.contacts[0].after));
        assert!(difference > 0.1);
    }

    fn run() -> Env {
        let options = Options {
            size: TEAM,
            seconds: 12,
            seed: 3,
            ..Options::default()
        };
        Env::new(options, Start::parse("header-dive").unwrap(), true).unwrap()
    }

    #[test]
    fn low_cross_hits_the_diving_forehead_in_both_directions() {
        let mut env = run();
        while !env.done() {
            env.step(&[None; 2 * TEAM]);
        }
        let game = env.finish();
        assert_eq!(game.frames.len(), 361);
        assert_eq!(game.outcome.mechanics.deliveries[0], 4);
        let hits = &game.outcome.contacts;
        assert_eq!(hits.len(), 4);
        for (k, c) in hits.iter().enumerate() {
            assert_eq!((c.action, c.player, c.part), ("header", STRIKER, "head"));
            let center = V::from_array(c.center);
            assert!((0.6..1.).contains(&center.y));
            let dist = center.distance(V::from_array(c.ball));
            assert!((dist - (R + 0.115)).abs() < 0.0001);
            assert_ne!(c.before, c.after);
            let base = k * PERIOD as usize / 4;
            let at = |f: usize| &game.frames[base + f].players[STRIKER];
            let hip = |f: usize| V::from_array(at(f).points[2]);
            let forward = V::from_array(at(32).face);
            assert_eq!(forward.z.is_sign_positive(), k >= 2);
            assert!((center - hip(32)).dot(forward) > 0.55);
            assert!(hip(40).y < 0.25);
            assert!((hip(52) - hip(40)).dot(forward) > 0.50);
            assert!(hip(81).y > 0.89);
            assert_ne!(at(81).phase, "dive_header");
            for f in 20..76 {
                let p = at(f);
                assert_eq!(p.phase, "dive_header");
                assert!(
                    p.points
                        .iter()
                        .all(|v| V::from_array(*v).is_finite() && v[1] > 0.03)
                );
                let chest = V::from_array(p.points[1]);
                for j in 0..2 {
                    let shoulder = chest + side(forward) * sign(j) * 0.19;
                    assert!(shoulder.distance(V::from_array(p.points[5 + j])) < 0.58);
                }
            }
        }
    }

    #[test]
    fn a_low_header_obeys_the_power_order() {
        let speed = |power| {
            let mut env = run();
            let mut orders = [None; 2 * TEAM];
            orders[STRIKER] = Some(Command {
                act: Act::Shot,
                power,
                ..Command::default()
            });
            while !env.done() {
                env.step(&orders);
            }
            let game = env.finish();
            let hits = &game.outcome.contacts;
            assert_eq!(hits.len(), 4);
            hits.iter()
                .map(|c| V::from_array(c.after).length())
                .sum::<f32>()
                / hits.len() as f32
        };
        let [usual, soft, firm, hard] = Power::ALL.map(speed);
        assert!(soft < firm && firm < hard, "{soft} {firm} {hard}");
        assert_eq!(usual, hard);
    }

    #[test]
    fn an_overhit_cross_misses_and_the_forward_still_recovers() {
        let mut sim = Sim::new(Options {
            size: TEAM,
            seconds: 12,
            seed: 3,
            ..Options::default()
        })
        .unwrap();
        sim.advance();
        sim.start_dive(0);
        let ball = &mut sim.world.bodies[sim.id];
        ball.set_linvel(ball.linvel() * 1.55, true);
        while sim.tick < PERIOD {
            sim.advance();
        }
        assert!(!sim.m.data.contacts.iter().any(|c| c.action == "header"));
        let recovered = sim.m.pose(STRIKER);
        assert_ne!(recovered.phase, "dive_header");
        assert!(recovered.points[2].y > 0.89);
    }
}
