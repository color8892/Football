//! Crossing drill. Metres, seconds, Y up, attacking towards negative Z.
pub mod duel;
mod flight;
mod goal;
pub mod ground;
mod header;
#[cfg(test)]
mod tests;

pub use header::Impact;
use rapier3d::prelude::*;
use serde::Serialize;

pub const HZ: u32 = 120;
pub const TICKS: u32 = 3 * HZ;
const DT: f32 = 1.0 / HZ as f32;
const R: f32 = 0.11;
const MASS: f32 = 0.43;
const GOAL_Z: f32 = -8.0;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Cross {
    pub jump_ms: u32,
    pub lift: f32,
    pub spin: f32,
    pub speed: f32,
    pub angle: f32,
    pub backspin: f32,
    pub right: bool,
    pub jump_speed: f32,
    pub run: f32,
    pub offset: f32,
    pub power: f32,
    pub yaw: f32,
    pub press: f32,
    pub no_header: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duel: Option<duel::Duel>,
}

impl Default for Cross {
    fn default() -> Self {
        Self {
            jump_ms: 650,
            lift: 7.43,
            spin: 0.,
            speed: 18.,
            angle: 0.,
            backspin: 0.,
            right: false,
            jump_speed: 3.42,
            run: 0.,
            offset: 0.,
            power: 0.85,
            yaw: 0.,
            press: 0.,
            no_header: false,
            duel: None,
        }
    }
}

impl Cross {
    // Fixed launches only. Never steer the ball towards the receiver in flight.
    pub fn preset(name: &str) -> Result<Self, &'static str> {
        let base = Self::default();
        Ok(match name {
            "standard" => base,
            "low" => Self {
                speed: 25.,
                lift: 3.,
                backspin: -10.,
                ..base
            },
            "driven" => Self {
                speed: 24.,
                lift: 6.9,
                jump_ms: 400,
                ..base
            },
            "lofted" => Self {
                speed: 14.,
                lift: 8.08,
                backspin: 15.,
                jump_ms: 970,
                ..base
            },
            "inswing" => Self {
                angle: -3.87,
                spin: 45.,
                ..base
            },
            "outswing" => Self {
                angle: 3.87,
                spin: -45.,
                ..base
            },
            _ => return Err("unknown delivery preset"),
        })
    }

    pub fn validate(self) -> Result<(), &'static str> {
        if let Some(duel) = self.duel {
            if self.no_header {
                return Err("duel and no_header are incompatible");
            }
            duel.validate()?;
        }
        if self.jump_ms > 1500 {
            return Err("jump_ms must be 0..1500");
        }
        for (value, range, message) in [
            (self.lift, 0.0..=15.0, "lift must be 0..15 m/s"),
            (self.spin, -60.0..=60.0, "spin must be -60..60 rad/s"),
            (self.speed, 8.0..=35.0, "speed must be 8..35 m/s"),
            (self.angle, -30.0..=30.0, "angle must be -30..30 degrees"),
            (
                self.backspin,
                -60.0..=60.0,
                "backspin must be -60..60 rad/s",
            ),
            (self.jump_speed, 2.0..=4.0, "jump_speed must be 2..4 m/s"),
            (self.run, 0.0..=6.0, "run must be 0..6 m/s"),
            (self.offset, -3.0..=3.0, "offset must be -3..3 m"),
            (self.power, 0.0..=1.0, "power must be 0..1"),
            (self.yaw, -45.0..=45.0, "yaw must be -45..45 degrees"),
            (self.press, -30.0..=30.0, "press must be -30..30 degrees"),
        ] {
            if !range.contains(&value) {
                return Err(message);
            }
        }
        Ok(())
    }

    fn side(self) -> f32 {
        if self.right { -1. } else { 1. }
    }

    fn launch(self) -> (Vector, Vector) {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let along = Vector::new(self.side() * cos, 0., -sin);
        let velocity = along * self.speed + self.lift * Vector::Y;
        let spin = self.side() * self.spin * Vector::Y + self.backspin * along.cross(Vector::Y);
        (velocity, spin)
    }
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Frame {
    pub ball: [f32; 3],
    pub head: [f32; 3],
    pub velocity: [f32; 3],
    pub omega: [f32; 3],
    pub base_z: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub players: Option<[duel::Pose; 2]>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Bounce {
    pub tick: u32,
    pub position: [f32; 3],
    pub incoming_y: f32,
    pub outgoing_y: f32,
}

#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Outcome {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duel: Option<duel::Stats>,
    pub header_tick: Option<u32>,
    pub goal_tick: Option<u32>,
    pub closest_m: f32,
    pub cross_peak_m: f32,
    pub impact: Option<Impact>,
    pub first_bounce: Option<Bounce>,
    pub goal_position: Option<[f32; 3]>,
}

#[derive(Serialize)]
pub struct Replay {
    pub version: u32,
    pub hz: u32,
    pub cross: Cross,
    pub outcome: Outcome,
    pub frames: Vec<Frame>,
}

pub fn replay(cross: Cross) -> Result<Replay, &'static str> {
    let mut frames = Vec::with_capacity(TICKS as usize + 1);
    let outcome = simulate(cross, |frame| frames.push(frame))?;
    Ok(Replay {
        version: 1,
        hz: HZ,
        cross,
        outcome,
        frames,
    })
}

pub fn evaluate(cross: Cross) -> Result<Outcome, &'static str> {
    simulate(cross, |_| {})
}

fn setup(cross: Cross) -> (PhysicsWorld, RigidBodyHandle) {
    setup_pitch(cross, None)
}

fn setup_pitch(cross: Cross, half: Option<f32>) -> (PhysicsWorld, RigidBodyHandle) {
    let mut world = PhysicsWorld::default();
    world.integration_parameters.dt = DT;
    world.integration_parameters.max_ccd_substeps = 4;
    world.insert(
        RigidBodyBuilder::fixed().translation(Vector::new(0., -0.1, 0.)),
        ColliderBuilder::cuboid(120., 0.1, 120.)
            .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
            .contact_force_event_threshold(0.)
            .restitution(0.48)
            .friction(0.55),
    );
    if let Some(z) = half {
        for side in [-1., 1.] {
            goal::add_at(&mut world, z * side, side);
        }
    } else {
        goal::add_goal(&mut world);
    }
    let (velocity, spin) = cross.launch();
    let (ball, _) = world.insert(
        RigidBodyBuilder::dynamic()
            .translation(Vector::new(-16. * cross.side(), 0.14, 0.))
            .linvel(velocity)
            .angvel(spin)
            .ccd_enabled(true)
            .angular_damping(0.18),
        ColliderBuilder::ball(R)
            .mass_properties(MassProperties::new(
                Vector::ZERO,
                MASS,
                Vector::splat(flight::INERTIA),
            ))
            .restitution(0.65)
            .friction(0.32),
    );
    (world, ball)
}

fn simulate(cross: Cross, mut record: impl FnMut(Frame)) -> Result<Outcome, &'static str> {
    cross.validate()?;
    let (mut world, ball) = setup(cross);
    let mut result = Outcome {
        closest_m: f32::INFINITY,
        ..Default::default()
    };
    // Only turf emits force events. Detector works even for impacts wholly
    // inside one CCD step and cannot mistake a header for a ground bounce.
    use std::sync::mpsc::channel;
    let (sender, turf) = channel();
    let events = ChannelEventCollector::new(channel().0, sender, channel().0);
    let (mut h, mut base_z) = cross.pose(0);
    let mut pair = cross
        .duel
        .map(|config| duel::Pair::new(config, cross.side()));
    let mut players = pair.as_mut().map(|p| p.step(0));
    for tick in 0..=TICKS {
        let body = &world.bodies[ball];
        let p = body.translation();
        let v = body.linvel();
        record(Frame {
            ball: p.to_array(),
            head: players.map_or(h.to_array(), |p| p[0].head),
            velocity: v.to_array(),
            omega: body.angvel().to_array(),
            base_z: players.map_or(base_z, |p| p[0].feet[2]),
            players,
        });
        if result.impact.is_none() && result.first_bounce.is_none() {
            result.cross_peak_m = result.cross_peak_m.max(p.y);
        }
        if tick == TICKS {
            break;
        }
        flight::prepare(&mut world.bodies[ball]);
        if result.first_bounce.is_none() {
            world.step_with_events(&(), &events);
        } else {
            world.step();
        }
        if let (Some(pair), Some(before)) = (pair.as_mut(), players) {
            let after = pair.step(tick + 1);
            duel::BallStep {
                tick,
                pos: p,
                velocity: v,
                before,
                after,
            }
            .resolve(&mut world.bodies[ball], &mut result, pair);
            players = Some(after);
        } else {
            let (next_head, next_base_z) = cross.pose(tick + 1);
            header::Segment {
                tick,
                position: p,
                velocity: v,
                head: h,
                next_head,
            }
            .resolve(&mut world.bodies[ball], &mut result, !cross.no_header);
            h = next_head;
            base_z = next_base_z;
        }
        let body = &world.bodies[ball];
        let next = body.translation();
        if result.first_bounce.is_none() && turf.try_recv().is_ok() {
            result.first_bounce = Some(Bounce {
                tick: tick + 1,
                position: next.to_array(),
                incoming_y: v.y,
                outgoing_y: body.linvel().y,
            });
        }
        let line = GOAL_Z - R;
        if result.goal_tick.is_none() && p.z > line && next.z <= line {
            let hit = p.lerp(next, (line - p.z) / (next.z - p.z));
            if goal::inside(hit) {
                result.goal_tick = Some(tick + 1);
                result.goal_position = Some(hit.to_array());
            }
        }
    }
    result.duel = pair.map(|p| p.stats);
    Ok(result)
}
