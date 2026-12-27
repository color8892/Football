//! Planted-foot passing. The aiming plane is for measurement only.
use super::*;

use super::strike::{STRIKE, Stance, Swing};

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Short,
    Long,
    Cross,
    Driven,
    Lofted,
    Inswing,
    Outswing,
    Cutback,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Kick {
    pub drill: Kind,
    pub right: bool,
    pub swing: f32,
    pub aim_deg: f32,
    pub height: f32,
    pub brush: f32,
    pub plant: f32,
    pub distance: f32,
    pub receive_speed: Option<f32>,
    pub cushion: f32,
}
impl Kick {
    pub fn preset(name: &str) -> Result<Self, &'static str> {
        use Kind::*;
        // Foot speed (m/s), heading, contact centre height, lateral sweep, gate.
        let (drill, swing, aim_deg, height, brush, distance) = match name {
            "short" => (Short, 7., 0., 0.109, 0., 10.),
            "long" => (Long, 18., 0., 0.051, 0., 30.),
            "cross" => (Cross, 15.7, 10.6, 0.050, 0., 16.),
            "driven" => (Driven, 15., 10.6, 0.085, 0., 16.),
            "lofted" => (Lofted, 16., 10.6, 0.046, 0., 16.),
            "inswing" => (Inswing, 16., 15., 0.050, 0.42, 16.),
            "outswing" => (Outswing, 16., 6., 0.050, -0.42, 16.),
            "cutback" => (Cutback, 10., -22., 0.106, 0., 12.),
            _ => return Err("unknown pass type"),
        };
        Ok(Self {
            drill,
            right: false,
            swing,
            aim_deg,
            height,
            brush,
            plant: 0.,
            distance,
            receive_speed: None,
            cushion: 1.,
        })
    }
    fn validate(self) -> Result<(), &'static str> {
        if !(0.0..=1.).contains(&self.cushion)
            || !(4.0..=21.).contains(&self.swing)
            || !(-40.0..=40.).contains(&self.aim_deg)
            || !(0.045..=0.109).contains(&self.height)
            || !(-0.6..=0.6).contains(&self.brush)
            || !(-0.20..=0.10).contains(&self.plant)
            || !(5.0..=40.).contains(&self.distance)
        {
            return Err(
                "expected swing 4..21, aim -40..40, height 0.045..0.109 m, brush -0.6..0.6, plant -0.20..0.10 and distance 5..40",
            );
        }
        Ok(())
    }
}
#[derive(Serialize, Debug, PartialEq)]
pub struct Arrival {
    pub time_s: f32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
}
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Report {
    pub touches: Vec<Touch>,
    pub launch_spin: Option<[f32; 3]>,
    pub peak_m: f32,
    pub arrival: Option<Arrival>,
    pub first_bounce: Option<Bounce>,
}
#[derive(Serialize, Debug)]
pub struct Replay {
    pub version: u32,
    pub hz: u32,
    pub ground: Kick,
    pub frames: Vec<Snapshot>,
    pub outcome: Report,
}

impl Stance {
    pub(super) fn for_pass(k: Kick) -> Self {
        let mirror = if k.right { -1. } else { 1. };
        let (sin, cos) = k.aim_deg.to_radians().sin_cos();
        Self {
            origin: Vector::new(
                -16. * mirror,
                0.,
                if k.drill == Kind::Cutback { -5. } else { 3. },
            ),
            face: Vector::new(mirror * cos, 0., -sin),
            across: Vector::new(mirror * sin, 0., cos),
            foot: usize::from(!k.right),
        }
    }
}

pub fn simulate(k: Kick, record: bool) -> Result<Replay, &'static str> {
    k.validate()?;
    let stance = Stance::for_pass(k);
    let pose = |t| {
        stance.pose(
            Swing {
                swing: k.swing,
                height: k.height,
                brush: k.brush,
                plant: k.plant,
                lift: 0.,
            },
            t,
        )
    };
    let (mut world, id) = setup(Cross::default());
    let ball = &mut world.bodies[id];
    // Optional two-stage drill. Transform the actual A4 final ball state into
    // this stance. The plant assumes an 8 cm forward gap even on a bad trap.
    let (offset, velocity, spin) = if let Some(speed) = k.receive_speed {
        let trap = Settings {
            drill: Drill::Trap,
            right: k.right,
            receive_speed: speed,
            cushion: k.cushion,
            ..Settings::new(Drill::Trap)
        };
        let mut clip = super::simulate_frames(trap, |tick| tick == TICKS)?;
        let last = clip.frames.pop().unwrap();
        let gap = Vector::from_array(last.ball) - Vector::from_array(last.players[0].feet);
        let turn =
            Rotation::from_rotation_y(FORWARD.cross(stance.face).y.atan2(FORWARD.dot(stance.face)));
        let planned = FORWARD * 0.08 + Vector::X * if k.right { -0.13 } else { 0.13 };
        (
            turn * (gap - planned),
            turn * Vector::from_array(last.velocity),
            turn * Vector::from_array(last.omega),
        )
    } else {
        (Vector::Y * R, Vector::ZERO, Vector::ZERO)
    };
    ball.set_translation(stance.origin + offset, true);
    ball.set_linvel(velocity, true);
    ball.set_angvel(spin, true);
    let mut frames = Vec::new();
    let mut report = Report::default();
    let mut contacts = ResultData::default();
    let mut runner = pose(0.);
    let (sender, turf) = std::sync::mpsc::channel();
    let events = ChannelEventCollector::new(
        std::sync::mpsc::channel().0,
        sender,
        std::sync::mpsc::channel().0,
    );
    let mut airborne = false;
    for tick in 0..=TICKS {
        let b = &world.bodies[id];
        let p = b.translation();
        let v = b.linvel();
        if record {
            frames.push(Snapshot {
                ball: p.to_array(),
                velocity: v.to_array(),
                omega: b.angvel().to_array(),
                players: vec![runner.pose()],
            });
        }
        if tick == TICKS {
            break;
        }
        let old = runner;
        runner = pose((tick + 1) as f32 * DT);
        flight::prepare(&mut world.bodies[id]);
        world.step_with_events(&(), &events);
        let ground = turf.try_iter().count() > 0;
        let ball = &mut world.bodies[id];
        collide(
            ball,
            p,
            &[old],
            std::slice::from_mut(&mut runner),
            tick + 1,
            STRIKE,
            &mut contacts,
        );
        if contacts.touches.is_empty() {
            continue;
        }
        report.launch_spin.get_or_insert(ball.angvel().to_array());
        let next = ball.translation();
        report.peak_m = report.peak_m.max(next.y);
        if airborne && ground && report.first_bounce.is_none() {
            report.first_bounce = Some(Bounce {
                tick: tick + 1,
                position: next.to_array(),
                incoming_y: v.y,
                outgoing_y: ball.linvel().y,
            });
        }
        airborne |= next.y > R + 0.025;
        let axis = if k.right { -Vector::X } else { Vector::X };
        let remaining = k.distance - (p - stance.origin).dot(axis);
        let advance = (next - p).dot(axis);
        if report.arrival.is_none() && remaining > 0. && advance >= remaining {
            let u = remaining / advance;
            report.arrival = Some(Arrival {
                time_s: (tick as f32 + u) * DT,
                position: p.lerp(next, u).to_array(),
                velocity: v.lerp(ball.linvel(), u).to_array(),
            });
        }
    }
    report.touches = contacts.touches;
    Ok(Replay {
        version: 2,
        hz: HZ,
        ground: k,
        frames,
        outcome: report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measurement_plane_cannot_guide_the_ball() {
        let k = Kick::preset("cross").unwrap();
        let a = simulate(k, true).unwrap();
        let b = simulate(Kick { distance: 12., ..k }, true).unwrap();
        assert_eq!(a.frames, b.frames);
        assert!(a.outcome.arrival.unwrap().time_s > b.outcome.arrival.unwrap().time_s);
    }
    #[test]
    fn plant_error_and_heavy_first_touch_can_miss() {
        let k = Kick::preset("cross").unwrap();
        for miss in [
            Kick { plant: -0.20, ..k },
            Kick {
                receive_speed: Some(7.),
                cushion: 0.,
                ..k
            },
        ] {
            let r = simulate(miss, false).unwrap().outcome;
            assert!(r.touches.is_empty() && r.arrival.is_none() && r.launch_spin.is_none());
        }
        let r = simulate(
            Kick {
                receive_speed: Some(7.),
                ..k
            },
            false,
        )
        .unwrap()
        .outcome;
        assert_eq!(r.touches.len(), 1);
        assert!(r.arrival.is_some());
    }
    // Replay A5 flight against an independently timed A1 receiver. The probe
    // never passes a receiver position back to the player making the cross.
    #[test]
    fn a1_header_window_depends_on_jump_timing() {
        let k = Kick::preset("cross").unwrap();
        let clip = simulate(k, true).unwrap();
        let can_head = |jump_ms| {
            let receiver = Cross {
                jump_ms,
                offset: -0.14,
                ..Cross::default()
            };
            clip.frames.windows(2).enumerate().any(|(i, pair)| {
                let (a, _) = receiver.pose(i as u32);
                let (b, _) = receiver.pose(i as u32 + 1);
                let p = Vector::from_array(pair[0].ball);
                let q = Vector::from_array(pair[1].ball);
                header::sweep(p - a, q - p - (b - a)).1.is_some()
            })
        };
        assert!(can_head(1280));
        assert!(!can_head(700) && !can_head(1600));
    }

    #[test]
    fn invalid_inputs_are_rejected() {
        let k = Kick::preset("long").unwrap();
        for invalid in [
            Kick {
                swing: f32::NAN,
                ..k
            },
            Kick { height: 0.04, ..k },
            Kick {
                receive_speed: Some(17.),
                ..k
            },
        ] {
            assert!(simulate(invalid, false).is_err());
        }
    }
}
