//! Finishing drills. All six techniques play into the same physical goal.
use super::pass::Arrival;
use super::strike::{STRIKE, Stance, Swing};
use super::*;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Technique {
    Place,
    Power,
    Curl,
    Low,
    Volley,
    HalfVolley,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Shot {
    pub drill: Technique,
    pub right: bool,
    pub swing: f32,
    pub aim_deg: f32,
    pub height: f32,
    pub brush: f32,
    pub plant: f32,
    pub distance: f32,
    pub timing_ms: f32,
    pub balance: f32,
    pub pressure: f32,
}
impl Shot {
    pub fn preset(name: &str) -> Result<Self, &'static str> {
        use Technique::*;
        let (drill, swing, aim_deg, height, brush, distance) = match name {
            "place" => (Place, 12., 12., 0.097, 0., 12.),
            "power" => (Power, 20.5, 4., 0.079, 0., 16.),
            "curl" => (Curl, 18., 3., 0.074, 0.52, 18.),
            "low" => (Low, 18., -9., 0.108, 0., 15.),
            "volley" => (Volley, 18., 4., 0.082, 0., 12.),
            "halfvolley" => (HalfVolley, 17., -4., 0.09, 0., 12.),
            _ => return Err("unknown shot technique"),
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
            timing_ms: 0.,
            balance: 1.,
            pressure: 0.,
        })
    }
    fn validate(self) -> Result<(), &'static str> {
        if !(4.0..=21.).contains(&self.swing)
            || !(-40.0..=40.).contains(&self.aim_deg)
            || !(0.045..=0.109).contains(&self.height)
            || !(-0.6..=0.6).contains(&self.brush)
            || !(-0.20..=0.10).contains(&self.plant)
            || !(5.0..=30.).contains(&self.distance)
            || !(-150.0..=150.).contains(&self.timing_ms)
            || !(0.0..=1.).contains(&self.balance)
            || !(0.0..=1.).contains(&self.pressure)
        {
            return Err(
                "shot expects swing 4..21, aim -40..40, height 0.045..0.109, brush -0.6..0.6, plant -0.2..0.1, distance 5..30, timing_ms -150..150, balance and pressure 0..1",
            );
        }
        Ok(())
    }
    // A fixed feed, independent of the strike clock. The boot travels through
    // an anticipated height, never through a sampled future ball position.
    fn feed(self) -> (Vector, Vector, f32) {
        let x = if self.right { -1. } else { 1. };
        match self.drill {
            Technique::Volley => (Vector::new(2.34 * x, 2.23, 0.), Vector::X * (-4. * x), 0.37),
            Technique::HalfVolley => (Vector::new(2.28 * x, 1.40, 0.), Vector::X * (-4. * x), 0.19),
            _ => (Vector::Y * R, Vector::ZERO, 0.),
        }
    }
}
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Report {
    pub touches: Vec<Touch>,
    pub launch_spin: Option<[f32; 3]>,
    pub peak_m: f32,
    pub strike_tick: Option<u32>,
    pub frame_tick: Option<u32>,
    pub feed_bounce_tick: Option<u32>,
    pub first_bounce: Option<Bounce>,
    pub arrival: Option<Arrival>,
    pub goal_tick: Option<u32>,
    pub pressure_ticks: u32,
}
#[derive(Serialize, Debug)]
pub struct Replay {
    pub version: u32,
    pub hz: u32,
    pub ground: Shot,
    pub frames: Vec<Snapshot>,
    pub outcome: Report,
}

struct Shooters {
    stance: Stance,
    lift: f32,
    shot: Shot,
    drift: Vector,
    recoil: Vector,
    loss: f32,
}
impl Shooters {
    fn pose(&self, time: f32) -> Runner {
        let k = self.shot;
        let swing = Swing {
            swing: k.swing * (1. - 0.35 * self.loss),
            brush: k.brush,
            height: k.height,
            plant: k.plant,
            lift: self.lift,
        };
        let mut p = self.stance.pose(swing, time - k.timing_ms * 0.001);
        p.balance = 1. - self.loss;
        p.pos += self.drift;
        p.vel += self.recoil;
        // A weak plant shifts the swing across the ball. The support stays planted.
        p.toes[p.active] += self.drift + self.stance.across * (0.065 * self.loss);
        p
    }
    fn step(&mut self, players: &mut [Runner], t: f32) -> bool {
        self.recoil -= (self.drift * 90. + self.recoil * 17.) * DT;
        self.drift += self.recoil * DT;
        self.loss = (self.loss - 0.3 * DT).max(1. - self.shot.balance);
        players[0] = self.pose(t);
        let [a, d] = players else {
            return false;
        };
        let target = if t < 0.60 {
            self.stance.across * (3. * self.shot.pressure)
        } else {
            Vector::ZERO
        };
        d.steer(target, 12.);
        let (before, v) = (a.pos, a.vel);
        let contact = pressure(a, d, self.shot.balance);
        self.drift += a.pos - before;
        self.recoil += a.vel - v;
        self.loss = 1. - a.balance;
        a.toes[a.active] += a.pos - before;
        for (i, toe) in d.toes.iter_mut().enumerate() {
            let phase = sign(i) * if self.shot.right { -1. } else { 1. };
            let gait = phase * (d.stride * 6.).sin();
            *toe = d.pos
                + d.face * (0.10 + 0.12 * gait)
                + side(d.face) * sign(i) * 0.13
                + Vector::Y
                    * (0.045
                        + 0.07
                            * (phase * (d.stride * 6.).cos()).max(0.)
                            * (d.vel.length() / 2.).min(1.));
        }
        contact
    }
}
pub fn simulate(k: Shot, record: bool) -> Result<Replay, &'static str> {
    k.validate()?;
    let mirror = if k.right { -1. } else { 1. };
    let (sin, cos) = k.aim_deg.to_radians().sin_cos();
    let origin = Vector::Z * (GOAL_Z + k.distance);
    let across = Vector::new(mirror * cos, 0., sin);
    let stance = Stance {
        origin,
        face: Vector::new(mirror * sin, 0., -cos),
        across,
        foot: usize::from(!k.right),
    };
    let (offset, velocity, lift) = k.feed();
    let mut body = Shooters {
        stance,
        lift,
        shot: k,
        drift: Vector::ZERO,
        recoil: Vector::ZERO,
        loss: 1. - k.balance,
    };
    let mut players = vec![body.pose(0.)];
    if k.pressure > 0. {
        // Vary run-up distance with speed so the shoulder reaches the
        // shooter about 60 ms before the nominal strike.
        let mut d = Runner::new(
            origin - body.stance.face * (0.10 + 0.50 * lift) - across * (0.675 + 1.62 * k.pressure),
            across,
            0,
        );
        d.vel = across * (3. * k.pressure);
        for toe in &mut d.toes {
            toe.y = 0.045;
        }
        players.push(d);
    }
    let mut old = players.clone();
    let (mut world, id) = setup(Cross::default());
    for (_, c) in world.colliders.iter_mut() {
        if c.user_data == goal::FRAME {
            c.set_active_events(ActiveEvents::CONTACT_FORCE_EVENTS);
        }
    }
    let b = &mut world.bodies[id];
    b.set_translation(origin + offset, true);
    b.set_linvel(velocity, true);
    b.set_angvel(Vector::ZERO, true);
    let mut report = Report::default();
    let mut frames = Vec::new();
    let mut contacts = ResultData::default();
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
                players: players.iter().map(|p| p.pose()).collect(),
            });
        }
        if tick == TICKS {
            break;
        }
        old.copy_from_slice(&players);
        if body.step(&mut players, (tick + 1) as f32 * DT) {
            report.pressure_ticks += 1;
        }
        flight::prepare(&mut world.bodies[id]);
        world.step_with_events(&(), &events);
        let mut ground = false;
        for event in turf.try_iter() {
            if report.goal_tick.is_some() {
                continue;
            }
            if [event.collider1, event.collider2]
                .iter()
                .any(|h| world.colliders[*h].user_data == goal::FRAME)
            {
                report.frame_tick.get_or_insert(tick + 1);
            } else {
                ground = true;
            }
        }
        if lift > 0. && contacts.touches.is_empty() && ground {
            report.feed_bounce_tick.get_or_insert(tick + 1);
        }
        let ball = &mut world.bodies[id];
        collide(ball, p, &old, &mut players, tick + 1, STRIKE, &mut contacts);
        if report.strike_tick.is_none()
            && contacts
                .touches
                .iter()
                .any(|t| t.player == 0 && t.foot == body.stance.foot)
        {
            report.strike_tick = Some(tick + 1);
            report.launch_spin = Some(ball.angvel().to_array());
        }
        if !contacts.touches.iter().any(|t| t.player == 0) {
            continue;
        }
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
        let line = GOAL_Z - R;
        if p.z > line && next.z <= line {
            let u = (line - p.z) / (next.z - p.z);
            let hit = p.lerp(next, u);
            report.arrival.get_or_insert(Arrival {
                time_s: (tick as f32 + u) * DT,
                position: hit.to_array(),
                velocity: v.lerp(ball.linvel(), u).to_array(),
            });
            if goal::inside(hit) {
                report.goal_tick.get_or_insert(tick + 1);
            }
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
    fn same_feed_different_timing() {
        let k = Shot::preset("halfvolley").unwrap();
        let early = simulate(
            Shot {
                timing_ms: -100.,
                ..k
            },
            true,
        )
        .unwrap();
        let good = simulate(k, true).unwrap();
        let tick = good.outcome.strike_tick.unwrap();
        assert!(early.outcome.touches.is_empty());
        assert!(good.outcome.feed_bounce_tick.unwrap() < tick);
        for i in 0..tick as usize {
            assert_eq!(early.frames[i].ball, good.frames[i].ball);
        }
        assert!(good.outcome.touches[0].incoming[1] > 0.);
        let volley = simulate(Shot::preset("volley").unwrap(), false)
            .unwrap()
            .outcome;
        assert!(volley.feed_bounce_tick.is_none() && volley.touches[0].incoming[1] < 0.);
    }

    #[test]
    fn post_rebounds_do_not_score() {
        let k = Shot::preset("power").unwrap();
        let clip = simulate(Shot { aim_deg: 13., ..k }, true).unwrap();
        let tick = clip.outcome.frame_tick.unwrap() as usize;
        assert!(clip.frames[tick - 1].velocity[2] < 0. && clip.frames[tick].velocity[2] > 0.);
        assert!(clip.outcome.goal_tick.is_none() && clip.outcome.arrival.is_none());
        let inside = simulate(Shot { aim_deg: 12., ..k }, false).unwrap().outcome;
        assert!(inside.goal_tick.is_some());
    }

    #[test]
    fn pressure_changes_contact_without_steering_free_flight() {
        let k = Shot::preset("power").unwrap();
        let clean = simulate(k, true).unwrap();
        let pressed = simulate(Shot { pressure: 1., ..k }, true).unwrap();
        assert!(pressed.outcome.pressure_ticks > 0);
        let tick = pressed.outcome.strike_tick.unwrap() as usize;
        assert!(pressed.frames[tick].players[0].balance < 1.);
        assert_ne!(
            clean.outcome.touches[0].normal,
            pressed.outcome.touches[0].normal
        );
        let late = simulate(
            Shot {
                timing_ms: -150.,
                pressure: 1.,
                ..k
            },
            false,
        )
        .unwrap();
        let unopposed = simulate(
            Shot {
                timing_ms: -150.,
                ..k
            },
            false,
        )
        .unwrap();
        assert_eq!(late.outcome.touches, unopposed.outcome.touches);
        assert_eq!(late.outcome.arrival, unopposed.outcome.arrival);
    }

    #[test]
    fn invalid_actions_fail() {
        let k = Shot::preset("power").unwrap();
        for bad in [
            Shot {
                timing_ms: f32::NAN,
                ..k
            },
            Shot {
                pressure: 1.01,
                ..k
            },
            Shot { balance: -0.1, ..k },
            Shot { distance: 0., ..k },
        ] {
            assert!(simulate(bad, false).is_err());
        }
    }
}
