//! Ground drills. A controller moves the feet, never the ball. Y up, metres.
use super::*;
pub mod pass;
pub mod play;
pub mod shot;
mod strike;

const TOE: f32 = 0.060;
const FLOOR: f32 = 0.085;
const FORWARD: Vector = Vector::NEG_Z;

#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Drill {
    Dribble,
    Sprint,
    Turn,
    Trap,
    Shield,
}
impl Drill {
    pub fn parse(s: &str) -> Result<Self, &'static str> {
        match s {
            "dribble" => Ok(Self::Dribble),
            "sprint" => Ok(Self::Sprint),
            "turn" => Ok(Self::Turn),
            "trap" => Ok(Self::Trap),
            "shield" => Ok(Self::Shield),
            _ => Err("unknown ground drill"),
        }
    }
}

#[derive(Serialize, Debug, Clone, Copy)]
pub struct Settings {
    pub drill: Drill,
    pub right: bool,
    pub pace: f32,
    pub turn_deg: f32,
    pub receive_speed: f32,
    pub cushion: f32,
    pub brace: f32,
}

impl Settings {
    pub fn new(drill: Drill) -> Self {
        Self {
            drill,
            right: false,
            pace: if drill == Drill::Sprint { 6.3 } else { 2.6 },
            turn_deg: 55.,
            receive_speed: 7.,
            cushion: 1.,
            brace: 1.,
        }
    }
    fn validate(self) -> Result<(), &'static str> {
        if !(1.0..=7.0).contains(&self.pace)
            || !(0.0..=100.).contains(&self.turn_deg)
            || !(4.0..=14.).contains(&self.receive_speed)
            || !(0.0..=1.).contains(&self.cushion)
            || !(0.0..=1.).contains(&self.brace)
        {
            return Err(
                "expected pace 1..7, turn 0..100, receive speed 4..14, cushion and brace 0..1",
            );
        }
        Ok(())
    }
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Touch {
    pub tick: u32,
    pub time_s: f32,
    pub player: usize,
    pub foot: usize,
    pub ball: [f32; 3],
    pub toe: [f32; 3],
    pub normal: [f32; 3],
    pub foot_velocity: [f32; 3],
    pub incoming: [f32; 3],
    pub outgoing: [f32; 3],
    pub impulse_ns: f32,
}
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct ResultData {
    pub touches: Vec<Touch>,
    pub max_lead: f32,
    pub end_distance: f32,
    pub end_speed: f32,
    pub pressure_ticks: u32,
    pub defender_touch: bool,
}
#[derive(Serialize, Debug, PartialEq, Clone, Copy)]
pub struct Pose {
    pub feet: [f32; 3],
    pub head: [f32; 3],
    pub velocity: [f32; 3],
    pub face: [f32; 3],
    pub toes: [[f32; 3]; 2],
    pub balance: f32,
}
#[derive(Serialize, Debug, PartialEq)]
pub struct Snapshot {
    pub ball: [f32; 3],
    pub velocity: [f32; 3],
    pub omega: [f32; 3],
    pub players: Vec<Pose>,
}
#[derive(Serialize, Debug)]
pub struct Clip {
    pub version: u32,
    pub hz: u32,
    pub ground: Settings,
    pub frames: Vec<Snapshot>,
    pub outcome: ResultData,
}

#[derive(Clone, Copy)]
struct Runner {
    pos: Vector,
    vel: Vector,
    face: Vector,
    toes: [Vector; 2],
    stride: f32,
    active: usize,
    cooldown: f32,
    balance: f32,
}

fn flat(v: Vector) -> Vector {
    Vector::new(v.x, 0., v.z)
}
fn side(face: Vector) -> Vector {
    Vector::Y.cross(face)
}
fn sign(i: usize) -> f32 {
    if i == 0 { 1. } else { -1. }
}

impl Runner {
    fn new(pos: Vector, face: Vector, active: usize) -> Self {
        let toes = std::array::from_fn(|i| {
            pos + face * 0.13 + side(face) * 0.13 * sign(i) + Vector::Y * FLOOR
        });
        Self {
            pos,
            vel: Vector::ZERO,
            face,
            toes,
            stride: 0.,
            active,
            cooldown: 0.,
            balance: 1.,
        }
    }
    fn pose(self) -> Pose {
        Pose {
            feet: self.pos.to_array(),
            head: (self.pos + self.face * 0.11 + Vector::Y * (1.60 - 0.09 * (1. - self.balance)))
                .to_array(),
            velocity: self.vel.to_array(),
            face: self.face.to_array(),
            toes: self.toes.map(|v| v.to_array()),
            balance: self.balance,
        }
    }
    fn steer(&mut self, target: Vector, accel: f32) {
        self.vel += (target - self.vel).clamp_length_max(accel * DT);
        self.pos += self.vel * DT;
        self.stride += self.vel.length() * DT;
        if self.vel.length() > 0.3 {
            let angle = self
                .face
                .cross(self.vel)
                .y
                .atan2(self.face.dot(self.vel))
                .clamp(-5. * DT, 5. * DT);
            self.face = Rotation::from_rotation_y(angle) * self.face;
        }
        self.cooldown = (self.cooldown - DT).max(0.);
        self.balance = (self.balance + DT * 0.35).min(1.);
    }
    fn step_feet(&mut self, ball: Vector, v: Vector, aim: Vector, s: Settings, defender: bool) {
        let trap = s.drill == Drill::Trap;
        let pace = self.vel.length();
        // Sideways and backwards the legs swing along the run, not the chest.
        let travel = if pace > 0.4 && self.vel.dot(self.face) < 0.8 * pace {
            self.vel / pace
        } else {
            self.face
        };
        let near = flat(ball - self.pos);
        let attack = self.cooldown <= 0. && near.length() < 0.90 && ball.y < 0.35;
        let desired = aim * (pace + if defender { 4. } else { 1.25 + 0.24 * pace });
        let normal = (desired - flat(v)).normalize_or_zero();
        let behind = near - normal * 0.23 + flat(v) * DT;
        let lane = if s.drill == Drill::Turn { behind } else { near }.dot(side(self.face));
        if attack && lane.abs() > 0.07 {
            self.active = usize::from(lane < 0.);
        }
        let foot = self.active;
        for i in 0..2 {
            let phase = sign(i) * if s.right { -1. } else { 1. };
            let gait = phase * (self.stride * 3.8).sin();
            let swing = (pace / 2.).min(1.);
            let mut offset = side(self.face) * sign(i) * 0.14
                + self.face * 0.09
                + travel * (0.22 * gait * swing);
            let mut height = FLOOR + 0.105 * swing * (phase * (self.stride * 3.8).cos()).max(0.);
            let mut limit = 8.5;
            if trap {
                offset = side(self.face) * sign(i) * 0.13
                    + self.face * if i == foot { 0.36 } else { 0. };
                if i == foot && (near.length() < 0.66 || self.cooldown > 0.) {
                    offset -= self.face
                        * if self.cooldown > 0. {
                            0.46
                        } else {
                            0.19 * s.cushion
                        };
                    limit = (v.length() * 0.11).clamp(0.5, 1.5);
                }
            } else if attack && i == foot {
                // Approach behind the ball. Align laterally before swinging through.
                let err = behind - flat(self.toes[i] - self.pos) - flat(v) * DT - self.vel * DT;
                let lateral = err - normal * err.dot(normal);
                offset = behind;
                if lateral.length() < 0.05 && near.length() < 0.61 {
                    offset += normal * 0.14;
                    limit = (pace + 0.63 + 0.36 * (pace - 3.).max(0.)).max(1.85);
                    if aim != FORWARD && !defender && aim.dot(self.face) < 0.94 {
                        limit *= 0.86;
                    }
                }
                height = FLOOR;
            } else if (self.cooldown > 0. && i == foot)
                || (s.drill == Drill::Turn && aim.dot(self.face) < 0.96 && i != foot)
            {
                offset = side(self.face) * sign(i) * 0.15 - self.face * 0.14;
                height = FLOOR;
            }
            let hip = side(self.face) * 0.095 * sign(i);
            let center = hip + self.face * 0.11;
            offset = center
                + (offset - center).clamp_length_max(if s.drill == Drill::Turn {
                    0.445
                } else {
                    0.36
                });
            // Keep the support boot in world space during stance until the hip
            // reaches the end of its stride. The striking boot remains free.
            let planted = self.toes[i] - self.pos;
            if !trap
                && i != foot
                && height == FLOOR
                && self.toes[i].y <= FLOOR + 0.008
                && flat(planted - center).length() < 0.36
                && planted.dot(side(self.face)) * sign(i) > 0.065
            {
                offset = flat(planted);
            }
            let target = self.pos + offset + Vector::Y * height;
            self.toes[i] += (target - self.toes[i]).clamp_length_max(limit * DT);
        }
    }
}

// The solo drills have one designated attacker. Full matches use the
// same collision response and handle both players' stability separately.
fn pressure(a: &mut Runner, d: &mut Runner, brace: f32) -> bool {
    let Some(change) = resolve_pressure(a, d, brace) else {
        return false;
    };
    a.balance = (a.balance - change * 0.13).max(0.);
    true
}

fn resolve_pressure(a: &mut Runner, d: &mut Runner, brace: f32) -> Option<f32> {
    let delta = d.pos - a.pos;
    if delta.length() >= duel::WIDTH {
        return None;
    }
    let n = delta.normalize_or(Vector::X);
    let correction = n * (duel::WIDTH - delta.length());
    let closing = (a.vel - d.vel).dot(n).max(0.);
    let share = 0.5 - 0.30 * brace;
    a.pos -= correction * share;
    d.pos += correction * (1. - share);
    a.vel -= n * closing * share;
    d.vel += n * closing * (1. - share);
    Some(closing * share)
}

#[derive(Clone, Copy)]
struct Boot {
    radius: f32,
    restitution: f32,
    friction_scale: f32,
    recovery: f32,
}
impl Boot {
    fn control(s: Settings) -> Self {
        if s.drill == Drill::Trap {
            Self {
                radius: TOE,
                restitution: 0.55 - 0.12 * s.cushion,
                friction_scale: 0.06,
                recovery: 4.,
            }
        } else {
            Self {
                radius: TOE,
                restitution: 0.38,
                friction_scale: 0.58,
                recovery: 0.16,
            }
        }
    }
}

fn collide(
    ball: &mut RigidBody,
    start: Vector,
    old: &[Runner],
    new: &mut [Runner],
    tick: u32,
    boot: Boot,
    result: &mut ResultData,
) {
    let mut end = ball.translation();
    let mut pos = start;
    let mut elapsed = 0.;
    for _ in 0..4 {
        let mut first = None;
        let mut fraction = 2.;
        for (index, p) in new.iter().enumerate() {
            for i in 0..2 {
                let motion = p.toes[i] - old[index].toes[i];
                let origin = old[index].toes[i] + motion * elapsed;
                let (_, hit) = header::sweep_radius(
                    pos - origin,
                    end - pos - motion * (1. - elapsed),
                    R + boot.radius,
                );
                if let Some(u) = hit
                    && u < fraction
                {
                    fraction = u;
                    first = Some((index, i, motion));
                }
            }
        }
        let Some((index, i, motion)) = first else {
            break;
        };
        pos = pos.lerp(end, fraction);
        elapsed += fraction * (1. - elapsed);
        let toe = old[index].toes[i] + motion * elapsed;
        let n = (pos - toe).normalize();
        let arm = -R * n;
        let incoming = ball.linvel();
        let foot_velocity = motion / DT;
        let relative = incoming + ball.angvel().cross(arm) - foot_velocity;
        let raw = header::contact_impulse(relative, n, boot.restitution, 7.);
        let impulse = raw.lerp(n * raw.dot(n), 1. - boot.friction_scale);
        if impulse == Vector::ZERO {
            break;
        }
        let dv = impulse / MASS;
        end += dv * ((1. - elapsed) * DT);
        ball.set_translation(end, true);
        ball.set_linvel(incoming + dv, true);
        ball.set_angvel(ball.angvel() + arm.cross(impulse) / flight::INERTIA, true);
        result.touches.push(Touch {
            tick,
            time_s: (tick as f32 - 1. + elapsed) * DT,
            player: index,
            foot: i,
            ball: pos.to_array(),
            toe: toe.to_array(),
            normal: n.to_array(),
            foot_velocity: foot_velocity.to_array(),
            incoming: incoming.to_array(),
            outgoing: (incoming + dv).to_array(),
            impulse_ns: impulse.length(),
        });
        result.defender_touch |= index == 1;
        new[index].cooldown = boot.recovery;
        new[index].active = i;
        if elapsed >= 1. {
            break;
        }
    }
}

pub fn simulate(s: Settings, record: bool) -> Result<Clip, &'static str> {
    simulate_frames(s, |_| record)
}

// A follow-on drill can keep the final state without building the whole replay.
fn simulate_frames(s: Settings, record: impl Fn(u32) -> bool) -> Result<Clip, &'static str> {
    s.validate()?;
    let (mut world, id) = setup(Cross::default());
    let side = if s.right { -1. } else { 1. };
    let trap = s.drill == Drill::Trap;
    let shield = s.drill == Drill::Shield;
    let origin = Vector::Z * 10.;
    let x = Vector::X * side;
    let mut players = vec![Runner::new(origin, FORWARD, usize::from(!s.right))];
    if shield {
        players.push(Runner::new(origin - x * 1.3, x, usize::from(s.right)));
    }
    let start =
        origin + FORWARD * if trap { 3.5 } else { 0.43 } + x * if shield { -0.13 } else { 0.13 };
    let velocity = if trap {
        -FORWARD * s.receive_speed
    } else {
        Vector::ZERO
    };
    let b = &mut world.bodies[id];
    b.set_translation(start + Vector::Y * R, true);
    b.set_linvel(velocity, true);
    b.set_angvel(Vector::Y.cross(velocity) / R, true);
    let mut previous = players.clone();
    let mut frames = Vec::new();
    let mut result = ResultData::default();
    for tick in 0..=TICKS {
        let body = &world.bodies[id];
        let p = body.translation();
        let v = body.linvel();
        let gap = flat(p - players[0].pos);
        result.end_distance = gap.length();
        result.end_speed = v.length();
        result.max_lead = result.max_lead.max(gap.dot(players[0].face));
        if record(tick) {
            frames.push(Snapshot {
                ball: p.to_array(),
                velocity: v.to_array(),
                omega: body.angvel().to_array(),
                players: players.iter().map(|p| p.pose()).collect(),
            });
        }
        if tick == TICKS {
            break;
        }
        previous.copy_from_slice(&players);
        let turning = s.drill == Drill::Turn && s.turn_deg > 0. && tick >= 144;
        let aim = if turning {
            let (sin, cos) = s.turn_deg.to_radians().sin_cos();
            FORWARD * cos + x * sin
        } else {
            FORWARD
        };
        let pace = if trap {
            0.
        } else if shield {
            1.25
        } else if s.drill == Drill::Sprint && tick < 90 {
            2.2
        } else {
            s.pace
        };
        let mut target = aim * pace;
        if shield {
            target += x * ((gap.dot(x) - 0.18) * 5.).clamp(-1.2, 0.) * s.brace;
        }
        if !trap && !shield {
            // Close the gap before committing the hips to the new direction.
            if turning && v.dot(x) < 0.8 * aim.dot(x) {
                target = FORWARD * (pace + 0.6) + x * 0.25;
            } else {
                let lateral = gap - aim * gap.dot(aim);
                target += (lateral - (x - aim * aim.dot(x)) * 0.10).clamp_length_max(0.55) * 3.;
            }
        }
        players[0].steer(target, 8.5);
        if let [a, d] = players.as_mut_slice() {
            d.steer(
                (a.pos + x * 0.15 + FORWARD * 0.365 - d.pos).clamp_length_max(1.) * 3.5,
                9.,
            );
            if pressure(a, d, s.brace) {
                result.pressure_ticks += 1;
            }
            d.step_feet(p, v, x, s, true);
        }
        players[0].step_feet(p, v, aim, s, false);
        flight::prepare(&mut world.bodies[id]);
        world.step();
        collide(
            &mut world.bodies[id],
            p,
            &previous,
            &mut players,
            tick + 1,
            Boot::control(s),
            &mut result,
        );
    }
    Ok(Clip {
        version: 2,
        hz: HZ,
        ground: s,
        frames,
        outcome: result,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sweep_catches_a_fast_toe_and_ignores_a_miss() {
        let s = Settings::new(Drill::Dribble);
        for (offset, hit) in [(0., true), (0.18, false)] {
            let (mut world, id) = setup(Cross::default());
            let ball = &mut world.bodies[id];
            ball.set_translation(Vector::ZERO, true);
            ball.set_linvel(Vector::ZERO, true);
            ball.set_angvel(Vector::ZERO, true);
            let mut p = Runner::new(Vector::X, FORWARD, 0);
            p.toes[0] = Vector::new(offset, 0., 0.2);
            let mut next = p;
            next.toes[0].z = -0.2;
            let mut r = ResultData::default();
            collide(
                ball,
                Vector::ZERO,
                &[p],
                &mut [next],
                1,
                Boot::control(s),
                &mut r,
            );
            assert_eq!(r.touches.len(), usize::from(hit));
            if hit {
                assert!((r.touches[0].time_s / DT - 0.075).abs() < 1e-5);
                assert!(ball.linvel().z < 0.);
            } else {
                assert_eq!(ball.linvel(), Vector::ZERO);
            }
        }
    }

    #[test]
    fn direction_command_cannot_steer_a_free_ball() {
        let s = Settings::new(Drill::Turn);
        let turn = simulate(s, true).unwrap();
        let straight = simulate(Settings { turn_deg: 0., ..s }, true).unwrap();
        let hit = turn.outcome.touches.iter().find(|t| t.tick > 144).unwrap();
        assert!(hit.tick > 150 && hit.outgoing[0] > 1.);
        for i in 144..hit.tick as usize {
            assert_eq!(turn.frames[i].ball, straight.frames[i].ball);
        }
        for pair in turn.frames.windows(2) {
            let v = |i: usize| Vector::from_array(pair[i].players[0].velocity);
            assert!(v(1).distance(v(0)) <= 8.5 * DT + 1e-5);
        }
    }

    #[test]
    fn replay_is_optional_and_deterministic() {
        for drill in [
            Drill::Turn,
            Drill::Dribble,
            Drill::Shield,
            Drill::Sprint,
            Drill::Trap,
        ] {
            let s = Settings::new(drill);
            let a = simulate(s, false).unwrap();
            let b = simulate(s, true).unwrap();
            assert!(a.frames.is_empty());
            assert_eq!(a.outcome, b.outcome);
        }
    }
}
