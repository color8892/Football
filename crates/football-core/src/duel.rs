//! Two upright players. Solve horizontal contact as one symmetric pair.
//! The vertical jump is ballistic; only planted feet can change the run.
use super::*;

pub const WIDTH: f32 = 0.54;
const GRAVITY: f32 = 9.81;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Player {
    pub mass: f32,
    pub height: f32,
    pub brace: f32,
    pub jump_ms: u32,
    pub jump_speed: f32,
    pub start: [f32; 2],
    pub target: [f32; 2],
    pub run: f32,
    pub power: f32,
    pub yaw: f32,
    pub press: f32,
    pub forward: f32,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Duel {
    pub players: [Player; 2],
}

impl Duel {
    pub fn new(name: &str, cross: Cross) -> Result<Self, &'static str> {
        let mut a = Player {
            mass: 78.,
            height: 1.80,
            brace: 0.5,
            jump_ms: cross.jump_ms,
            jump_speed: cross.jump_speed,
            run: cross.run,
            power: cross.power,
            yaw: cross.yaw,
            press: cross.press,
            forward: -1.,
            start: [0., 0.25],
            target: [0., 0.25],
        };
        let mut d = Player {
            forward: 1.,
            run: 0.,
            yaw: 0.,
            press: 0.,
            power: 0.85,
            jump_speed: 3.42,
            start: [0., -0.25],
            target: [0., -0.25],
            ..a
        };
        match name {
            "shield" => {
                a.brace = 1.;
                d.start = [1.25, -0.02];
                d.target = [0., -0.02];
            }
            "intercept" => {
                d.brace = 1.;
                a.start = [1.25, 0.02];
                a.target = [0., 0.02];
            }
            "race" => {
                a.start = [-1.35, 0.22];
                a.target = [0., 0.22];
                d.start = [1.35, -0.22];
                d.target = [0., -0.22];
            }
            "aerial" => {
                a.start = [0., 1.85];
                a.target = [0., 0.18];
                d.start = [-0.09, -1.85];
                d.target = [-0.09, -0.18];
            }
            _ => return Err("unknown duel (shield, intercept, race, aerial)"),
        }
        a.start[1] += cross.offset;
        a.target[1] += cross.offset;
        Ok(Self { players: [a, d] })
    }

    pub fn validate(self) -> Result<(), &'static str> {
        for p in self.players {
            if !(50.0..=115.0).contains(&p.mass)
                || !(1.55..=2.10).contains(&p.height)
                || !(0.0..=1.0).contains(&p.brace)
                || p.jump_ms > 1500
                || !(2.0..=4.0).contains(&p.jump_speed)
                || !(0.0..=6.0).contains(&p.run)
                || !(0.0..=1.0).contains(&p.power)
                || !(-45.0..=45.0).contains(&p.yaw)
                || !(-30.0..=30.0).contains(&p.press)
                || p.forward.abs() != 1.
                || !p
                    .start
                    .iter()
                    .chain(&p.target)
                    .all(|x| (-5.0..=5.0).contains(x))
            {
                return Err(
                    "invalid duel player: check mass, height, brace, movement and jump limits",
                );
            }
        }
        let [a, d] = self.players.map(|p| Body::new(p, 1.).pos);
        if a.distance(d) < WIDTH {
            return Err("initial player positions overlap");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Running,
    Planted,
    Rising,
    Falling,
    Landing,
}
#[derive(Clone, Copy, Serialize, Debug, PartialEq)]
pub struct Pose {
    pub feet: [f32; 3],
    pub head: [f32; 3],
    pub velocity: [f32; 3],
    pub balance: f32,
    pub phase: Phase,
}
#[derive(Clone, Copy, Serialize, Debug, Default, PartialEq)]
pub struct Jump {
    pub takeoff_tick: u32,
    pub takeoff_balance: f32,
    pub landing_tick: u32,
    pub takeoff_speed: f32,
    pub peak_m: f32,
    pub min_balance: f32,
}
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Stats {
    pub jumps: [Jump; 2],
    pub first_contact_tick: Option<u32>,
    pub contact_ticks: u32,
    pub aerial_ticks: u32,
    pub impulse_ns: f32,
    pub min_spacing_m: f32,
    pub first_header: Option<Role>,
    pub touches: Vec<Touch>,
}
#[derive(Serialize, Debug, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Attacker,
    Defender,
}
#[derive(Serialize, Debug, PartialEq)]
pub struct Touch {
    pub player: Role,
    pub part: Part,
    pub tick: u32,
    pub impact: Impact,
}
#[derive(Serialize, Debug, PartialEq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Head,
    Body,
}

#[derive(Clone, Copy)]
struct Body {
    spec: Player,
    pos: Vector,
    vel: Vector,
    target: Vector,
    side: f32,
    balance: f32,
    lift: f32,
    vertical: f32,
    takeoff: Option<f32>,
    recovery: f32,
    phase: Phase,
}

impl Body {
    fn new(spec: Player, side: f32) -> Self {
        let coord = |[x, z]: [f32; 2]| Vector::new(x * side, 0., z);
        let vel = Vector::Z * spec.forward * spec.run;
        Self {
            spec,
            pos: coord(spec.start) - vel * (spec.jump_ms as f32 * 0.001),
            vel,
            target: coord(spec.target),
            side,
            balance: 1.,
            lift: 0.,
            vertical: 0.,
            takeoff: None,
            recovery: 0.,
            phase: Phase::Running,
        }
    }

    fn support(&self) -> f32 {
        if self.lift > 0. {
            return 0.;
        }
        self.spec.brace
            * self.balance
            * (1. - self.vel.length() / 4.).max(0.)
            * (1. - self.recovery)
    }

    fn advance(&mut self, tick: u32, report: &mut Jump) {
        let now = tick as f32 * DT;
        let jump = self.spec.jump_ms as f32 * 0.001;
        let s = self.spec;
        let on_ground = self.takeoff.is_none();
        if on_ground {
            let run = Vector::Z * s.forward * s.run;
            let distance = self.target + run * (now - jump) - self.pos;
            let desired = (run + distance * 5.5).clamp_length_max(7.5);
            let brake = self.vel.dot(desired - self.vel) < 0.;
            let accel = if brake { 12. } else { 8. };
            let grip = (0.45 + 0.55 * self.balance) * (1. + 0.65 * self.support());
            if tick > 0 {
                self.vel += (desired - self.vel).clamp_length_max(accel * grip * DT);
            }
            self.phase = if self.vel.length() < 0.4 {
                Phase::Planted
            } else {
                Phase::Running
            };
            if now + 1e-6 >= jump {
                let speed = s.jump_speed * (0.62 + 0.38 * self.balance);
                self.takeoff = Some(jump);
                report.takeoff_tick = tick;
                report.takeoff_balance = self.balance;
                report.takeoff_speed = speed;
            }
        }
        if let Some(start) = self.takeoff {
            let t = (now - start).max(0.);
            self.vertical = report.takeoff_speed - GRAVITY * t;
            self.lift = (t * (report.takeoff_speed - 0.5 * GRAVITY * t)).max(0.);
            report.peak_m = report.peak_m.max(self.lift);
            if self.lift > 0. || t == 0. {
                self.phase = if self.vertical >= 0. {
                    Phase::Rising
                } else {
                    Phase::Falling
                };
            } else {
                if report.landing_tick == 0 {
                    report.landing_tick = tick;
                    self.recovery = 1.;
                    self.balance = (self.balance - 0.04 * self.vertical.abs()).max(0.);
                }
                self.vertical = 0.;
                self.recovery = (self.recovery - DT / 0.22).max(0.);
                self.phase = if self.recovery > 0. {
                    Phase::Landing
                } else if self.vel.length() > 0.4 {
                    Phase::Running
                } else {
                    Phase::Planted
                };
                self.vel -= self
                    .vel
                    .clamp_length_max(DT * 10. * (1. - 0.65 * self.recovery));
            }
        }
        if tick > 0 {
            self.pos += self.vel * DT;
        }
        if self.lift == 0. {
            self.balance = (self.balance + DT * (0.45 + 0.5 * self.support())).min(1.);
        }
    }

    fn pose(&self, tick: u32, report: &Jump) -> Pose {
        let s = self.spec;
        let apex = if report.takeoff_speed > 0. {
            report.takeoff_speed
        } else {
            s.jump_speed
        } / GRAVITY;
        let phase = tick as f32 * DT - s.jump_ms as f32 * 0.001 - apex + 0.018;
        let nod = header::nod(phase, s.power) * (0.6 + 0.4 * self.balance);
        let yaw = s.yaw.to_radians();
        let pitch = s.press.to_radians();
        let feet = self.pos + Vector::Y * self.lift;
        let head = feet
            + Vector::new(
                self.side * nod * yaw.sin(),
                s.height - 0.16 + nod * pitch.sin(),
                s.forward * nod * pitch.cos() * (1. - 0.58 * yaw.sin()),
            );
        Pose {
            feet: feet.to_array(),
            head: head.to_array(),
            velocity: (self.vel + Vector::Y * self.vertical).to_array(),
            balance: self.balance,
            phase: self.phase,
        }
    }
}

// Both bodies receive equal/opposite impulse. Bracing affects foot traction and
// balance, never an extra airborne drive or an arbitrary bonus for either role.
fn contest([a, b]: &mut [Body; 2], tick: u32, stats: &mut Stats) {
    let delta = b.pos - a.pos;
    let gap = delta.length();
    if gap >= WIDTH {
        return;
    }
    let n = delta / gap;
    let ia = a.spec.mass.recip();
    let ib = b.spec.mass.recip();
    let reduced = (ia + ib).recip();
    let correction = (WIDTH - gap) * reduced * n;
    a.pos -= correction * ia;
    b.pos += correction * ib;
    let relative = b.vel - a.vel;
    let closing = (-relative.dot(n)).max(0.);
    let normal = 1.04 * reduced * closing;
    let tangent = relative - relative.dot(n) * n;
    let j = normal * n - (reduced * tangent).clamp_length_max(0.28 * normal);
    for (body, impulse) in [(&mut *a, -j), (&mut *b, j)] {
        let dv = impulse / body.spec.mass;
        let loss = dv.length()
            * (if body.lift > 0. {
                0.21
            } else {
                0.16 - 0.11 * body.support()
            });
        body.balance = (body.balance - loss).max(0.);
        body.vel += dv;
    }
    stats.first_contact_tick.get_or_insert(tick);
    stats.contact_ticks += 1;
    stats.impulse_ns += j.length();
    if a.lift > 0. && b.lift > 0. {
        stats.aerial_ticks += 1;
    }
}

pub(super) struct Pair {
    bodies: [Body; 2],
    pub stats: Stats,
}

impl Pair {
    pub fn new(setup: Duel, side: f32) -> Self {
        let bodies = setup.players.map(|p| Body::new(p, side));
        Self {
            bodies,
            stats: Stats {
                jumps: [Jump {
                    min_balance: 1.,
                    ..Jump::default()
                }; 2],
                min_spacing_m: bodies[0].pos.distance(bodies[1].pos),
                ..Stats::default()
            },
        }
    }

    pub fn step(&mut self, tick: u32) -> [Pose; 2] {
        for (body, report) in self.bodies.iter_mut().zip(&mut self.stats.jumps) {
            body.advance(tick, report);
        }
        if tick > 0 {
            contest(&mut self.bodies, tick, &mut self.stats);
            self.stats.min_spacing_m = self
                .stats
                .min_spacing_m
                .min(self.bodies[0].pos.distance(self.bodies[1].pos));
        }
        let mut poses = std::array::from_fn(|i| {
            let body = &self.bodies[i];
            let report = &mut self.stats.jumps[i];
            report.min_balance = report.min_balance.min(body.balance);
            body.pose(tick, report)
        });
        // Limit opposing neck reaches before the two forehead volumes overlap.
        let delta = Vector::from_array(poses[1].head) - Vector::from_array(poses[0].head);
        let axis = (self.bodies[1].pos - self.bodies[0].pos).normalize();
        if delta.dot(axis) < 0.24 {
            let adjust = 0.5 * (0.24 - delta.dot(axis)) * axis;
            poses[0].head = (Vector::from_array(poses[0].head) - adjust).to_array();
            poses[1].head = (Vector::from_array(poses[1].head) + adjust).to_array();
        }
        poses
    }
}

#[derive(Clone, Copy)]
struct Contact {
    index: usize,
    part: Part,
    u: f32,
    normal: Vector,
    velocity: Vector,
}

fn volumes(p: Pose) -> [(Vector, f32); 5] {
    let feet = Vector::from_array(p.feet);
    let head = Vector::from_array(p.head);
    let spine = head - feet;
    // Head, shoulders, chest, hips and upper legs. Leave feet to a later
    // controlled kick model so an ankle cannot behave like a second head.
    [
        (head, 0.115),
        (feet + spine * 0.77, 0.19),
        (feet + spine * 0.61, 0.185),
        (feet + spine * 0.46, 0.16),
        (feet + spine * 0.30, 0.14),
    ]
}

pub(super) struct BallStep {
    pub tick: u32,
    pub pos: Vector,
    pub velocity: Vector,
    pub before: [Pose; 2],
    pub after: [Pose; 2],
}

impl BallStep {
    fn earliest(
        &self,
        pos: Vector,
        travel: Vector,
        elapsed: f32,
        closest: &mut f32,
    ) -> Option<Contact> {
        let mut first: Option<Contact> = None;
        for i in 0..2 {
            let from = volumes(self.before[i]);
            let to = volumes(self.after[i]);
            for (k, ((start, radius), (end, _))) in from.into_iter().zip(to).enumerate() {
                let motion = end - start;
                let relative = pos - start - motion * elapsed;
                let step = travel - motion * (1. - elapsed);
                let (_, hit) = header::sweep_radius(relative, step, radius + R);
                let Some(u) = hit else { continue };
                // Break exact ties by world-space depth, not array order.
                if first.is_some_and(|old| {
                    old.u < u
                        || (old.u == u && self.before[old.index].feet[2] <= self.before[i].feet[2])
                }) {
                    continue;
                }
                first = Some(Contact {
                    index: i,
                    part: if k == 0 { Part::Head } else { Part::Body },
                    u,
                    normal: (relative + step * u).normalize(),
                    velocity: motion / DT,
                });
            }
        }
        // A body block may make a later predicted header unreachable.
        let fraction = first.map_or(1., |c| c.u);
        for i in 0..2 {
            let start = Vector::from_array(self.before[i].head);
            let motion = Vector::from_array(self.after[i].head) - start;
            let (dist, _) = header::sweep(
                pos - start - motion * elapsed,
                (travel - motion * (1. - elapsed)) * fraction,
            );
            *closest = closest.min(dist);
        }
        first
    }

    pub fn resolve(self, ball: &mut RigidBody, out: &mut Outcome, pair: &mut Pair) {
        let mut pos = self.pos;
        let mut end = ball.translation();
        let mut elapsed = 0.;
        let accel_delta = ball.linvel() - self.velocity;
        // Re-sweep the remaining trajectory after each deflection. A single
        // tick can include both a header and a block by the other player.
        for _ in 0..4 {
            let travel = end - pos;
            let Some(hit) = self.earliest(pos, travel, elapsed, &mut out.closest_m) else {
                break;
            };
            pos += hit.u * travel;
            elapsed += hit.u * (1. - elapsed);
            let n = hit.normal;
            let arm = -R * n;
            let incoming = ball.linvel() - (1. - elapsed) * accel_delta;
            let relative = incoming + ball.angvel().cross(arm) - hit.velocity;
            let impulse = if hit.part == Part::Head {
                header::impulse(relative, n)
            } else {
                header::contact_impulse(relative, n, 0.32, 15.)
            };
            if impulse == Vector::ZERO {
                break;
            }
            let dv = impulse / MASS;
            end += dv * ((1. - elapsed) * DT);
            ball.set_translation(end, true);
            ball.set_linvel(ball.linvel() + dv, true);
            ball.set_angvel(ball.angvel() + arm.cross(impulse) / flight::INERTIA, true);
            let player = [Role::Attacker, Role::Defender][hit.index];
            let impact = Impact {
                time_s: (self.tick as f32 + elapsed) * DT,
                point: (pos + arm).to_array(),
                normal: n.to_array(),
                incoming: incoming.to_array(),
                outgoing: (incoming + dv).to_array(),
                head_velocity: hit.velocity.to_array(),
                impulse_ns: impulse.length(),
            };
            if hit.part == Part::Head && out.impact.is_none() {
                out.header_tick = Some(self.tick + 1);
                out.impact = Some(impact);
                pair.stats.first_header = Some(player);
            }
            pair.stats.touches.push(Touch {
                player,
                part: hit.part,
                tick: self.tick + 1,
                impact,
            });
            // Only apply recoil to the next movement step, never teleport the
            // recorded contact point or add a second positional correction.
            let body = &mut pair.bodies[hit.index];
            body.vel -= Vector::new(impulse.x, 0., impulse.z) / body.spec.mass;
            if elapsed >= 1. {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drill(scene: &str) -> Cross {
        let mut cross = Cross::default();
        cross.duel = Some(Duel::new(scene, cross).unwrap());
        cross
    }

    #[test]
    fn unequal_masses_conserve_horizontal_momentum_and_dissipate_energy() {
        let mut setup = drill("shield").duel.unwrap();
        setup.players[0].mass = 61.;
        setup.players[1].mass = 98.;
        let mut pair = Pair::new(setup, 1.);
        let players = &mut pair.bodies;
        players[0].pos = Vector::ZERO;
        players[1].pos = Vector::X * 0.525;
        players[0].vel = Vector::new(3., 0., 1.);
        players[1].vel = Vector::new(-2., 0., -1.);
        let momentum = |p: &[Body; 2]| p[0].vel * p[0].spec.mass + p[1].vel * p[1].spec.mass;
        let energy = |p: &[Body; 2]| {
            p.iter()
                .map(|b| b.vel.length_squared() * b.spec.mass)
                .sum::<f32>()
        };
        let initial = *players;
        contest(players, 1, &mut pair.stats);
        assert!(momentum(players).distance(momentum(&initial)) < 0.0001);
        assert!(energy(players) < energy(&initial));
        assert!(initial[0].vel.distance(players[0].vel) > initial[1].vel.distance(players[1].vel));
        assert!((players[0].pos.distance(players[1].pos) - WIDTH).abs() < 1e-6);
        let mut swapped = [initial[1], initial[0]];
        contest(&mut swapped, 1, &mut Stats::default());
        assert_eq!(players[0].vel, swapped[1].vel);
        assert_eq!(players[1].pos, swapped[0].pos);
    }

    #[test]
    fn bracing_resists_displacement_and_preserves_takeoff() {
        let cross = drill("shield");
        let strong = replay(cross).unwrap();
        let mut weak = cross;
        weak.duel.as_mut().unwrap().players[0].brace = 0.;
        let loose = replay(weak).unwrap();
        let a = strong.outcome.duel.unwrap();
        let b = loose.outcome.duel.unwrap();
        let displacement = |frames: &[Frame]| {
            let at = |t: usize| Vector::from_array(frames[t].players.unwrap()[0].feet);
            at(0).distance(at(77))
        };
        assert!(displacement(&strong.frames) < displacement(&loose.frames));
        assert!(a.jumps[0].takeoff_balance > b.jumps[0].takeoff_balance);
        assert!(a.jumps[0].peak_m > b.jumps[0].peak_m + 0.08);
        assert_eq!(a.first_header, Some(Role::Attacker));
        assert_eq!(b.first_header, None);
    }

    #[test]
    fn planted_player_can_win_from_either_side() {
        let shield = evaluate(drill("shield")).unwrap();
        let intercept = evaluate(drill("intercept")).unwrap();
        let a = shield.duel.unwrap();
        let b = intercept.duel.unwrap();
        assert_eq!(a.first_header, Some(Role::Attacker));
        assert_eq!(b.first_header, Some(Role::Defender));
        assert_eq!(a.jumps[0], b.jumps[1]);
        assert!(shield.goal_tick.is_some() && intercept.goal_tick.is_none());
        assert!(shield.impact.unwrap().outgoing[2] < -0.1);
        assert!(intercept.impact.unwrap().outgoing[2] > 0.1);
    }

    #[test]
    fn jump_is_ballistic_and_landing_recovers() {
        let s = drill("race").duel.unwrap().players[0];
        let mut b = Body::new(s, 1.);
        let mut report = Jump::default();
        let mut at_launch = Vector::ZERO;
        let mut previous = Vector::ZERO;
        for tick in 0..=TICKS {
            b.advance(tick, &mut report);
            if tick < 78 {
                assert!(b.vel.distance(previous) < 0.17);
            }
            if tick == 78 {
                at_launch = b.vel;
                b.target = Vector::new(-4., 0., 4.);
            }
            if b.lift > 0. {
                assert_eq!(at_launch, b.vel);
            }
            previous = b.vel;
        }
        assert!(report.peak_m > 0.59 && report.peak_m < 0.60);
        assert_eq!(report.takeoff_tick, 78);
        assert!((161..=163).contains(&report.landing_tick));
        assert_eq!(b.phase, Phase::Planted);
        assert_eq!(b.vel, Vector::ZERO);
        assert_eq!(b.balance, 1.);
    }

    #[test]
    fn airborne_collision_costs_balance_without_a_second_jump() {
        let clip = replay(drill("aerial")).unwrap();
        let stats = clip.outcome.duel.unwrap();
        assert!(stats.aerial_ticks > 0);
        let t = stats.first_contact_tick.unwrap() as usize;
        for i in 0..2 {
            let before = clip.frames[t - 1].players.unwrap()[i];
            let after = clip.frames[t].players.unwrap()[i];
            assert!(after.feet[1] > 0. && after.balance < before.balance);
            assert!((after.velocity[1] - before.velocity[1] + GRAVITY * DT).abs() < 1e-4);
        }
    }

    #[test]
    fn earliest_header_is_independent_of_storage_order() {
        let mut c = Cross::preset("driven").unwrap();
        c.duel = Some(Duel::new("shield", c).unwrap());
        let first = evaluate(c).unwrap().duel.unwrap();
        c.duel.as_mut().unwrap().players.swap(0, 1);
        let swapped = evaluate(c).unwrap().duel.unwrap();
        assert_eq!(first.touches.len(), 2);
        assert_eq!(first.touches[0].tick, first.touches[1].tick);
        assert!(first.touches[0].impact.time_s < first.touches[1].impact.time_s);
        assert_ne!(first.first_header, swapped.first_header);
        for (a, b) in first.touches.iter().zip(swapped.touches.iter()) {
            assert_ne!(a.player, b.player);
            assert_eq!(a.impact, b.impact);
        }
    }

    #[test]
    fn body_block_is_not_reported_as_header() {
        let mut c = drill("shield");
        c.lift = 6.4;
        let r = evaluate(c).unwrap();
        let stats = r.duel.unwrap();
        assert_eq!(stats.touches[0].part, Part::Body);
        assert!(r.header_tick.is_none() && stats.first_header.is_none());
    }

    #[test]
    fn invalid_duel_setup_is_rejected() {
        let mut c = drill("race");
        c.duel.as_mut().unwrap().players[0].mass = f32::NAN;
        assert!(evaluate(c).is_err());
        let mut setup = drill("shield").duel.unwrap();
        setup.players[1].start = setup.players[0].start;
        assert!(setup.validate().is_err());
        assert!(
            evaluate(Cross {
                no_header: true,
                ..drill("shield")
            })
            .is_err()
        );
    }
}
