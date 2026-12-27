//! Continuous drills. The pitch, frame, ball, spin and player contact history
//! survive every transition, including a save and the ensuing scramble.
use super::strike::{STRIKE, Stance, Swing};
use super::*;
mod aerial;
mod contact;
mod defence;
pub mod game;
mod keeper;
mod team;

const END: u32 = 5 * HZ;
type V = Vector;
const UP: V = Vector::Y;
const F: V = Vector::NEG_Z;

#[derive(Clone, Copy, Serialize, Debug)]
pub struct Config {
    pub scene: &'static str,
    pub right: bool,
    pub timing_ms: f32,
    pub reaction_ms: f32,
    pub grip: f32,
    pub power: f32,
    pub offset: f32,
}
pub const SCENES: &[&str] = &[
    "near",
    "far",
    "smash",
    "glance",
    "layoff",
    "dive",
    "clearance",
    "contest",
    "deny",
    "poke",
    "intercept",
    "slide",
    "block",
    "catch",
    "parry",
    "punch",
    "claim",
    "spill",
    "rush",
    "sequence",
    "scramble",
    "box",
    "break",
    "recycle",
    "wide",
];
impl Config {
    pub fn preset(name: &str) -> Result<Self, &'static str> {
        let scene = *SCENES
            .iter()
            .find(|&&v| v == name)
            .ok_or("unknown play scene")?;
        Ok(Self {
            scene,
            right: false,
            timing_ms: 0.,
            reaction_ms: 160.,
            grip: if scene == "box" {
                0.
            } else if scene == "spill" {
                0.1
            } else if scene == "punch" {
                0.35
            } else {
                0.95
            },
            power: match scene {
                "box" => 0.65,
                "break" | "recycle" => 0.6,
                _ => 0.85,
            },
            offset: 0.,
        })
    }
    fn validate(self) -> Result<(), &'static str> {
        if !SCENES.contains(&self.scene)
            || !(-400.0..=400.).contains(&self.timing_ms)
            || !(60.0..=700.).contains(&self.reaction_ms)
            || !(0.0..=1.).contains(&self.grip)
            || !(0.0..=1.).contains(&self.power)
            || !(-1.5..=1.5).contains(&self.offset)
        {
            return Err(
                "play expects timing_ms -400..400, reaction_ms 60..700, grip and power 0..1, offset -1.5..1.5",
            );
        }
        Ok(())
    }
    fn mirror(self) -> f32 {
        if self.right { -1. } else { 1. }
    }
    fn x(self) -> V {
        V::X * self.mirror()
    }
    pub fn team(self) -> bool {
        matches!(self.scene, "box" | "break" | "recycle" | "wide")
    }
    fn contest(self) -> Self {
        Self {
            scene: match self.scene {
                "break" | "recycle" => "deny",
                "box" => "sequence",
                "wide" => "far",
                other => other,
            },
            ..self
        }
    }
    fn aerial(self) -> bool {
        self.team()
            || matches!(
                self.scene,
                "near"
                    | "far"
                    | "smash"
                    | "glance"
                    | "layoff"
                    | "dive"
                    | "clearance"
                    | "contest"
                    | "deny"
                    | "sequence"
            )
    }
    fn has_keeper(self) -> bool {
        self.team()
            || matches!(
                self.scene,
                "catch" | "parry" | "punch" | "claim" | "spill" | "rush" | "sequence" | "scramble"
            )
    }
}
fn smooth(t: f32) -> f32 {
    let u = t.clamp(0., 1.);
    u * u * (3. - 2. * u)
}
fn window(t: f32, start: f32, end: f32, ramp: f32) -> f32 {
    smooth((t - start) / ramp) * smooth((end - t) / ramp)
}

#[derive(Clone, Copy)]
struct Rig {
    role: &'static str,
    phase: &'static str,
    face: V,
    points: [V; 7],
    boot: f32,
}
const PARTS: [&str; 7] = [
    "head",
    "chest",
    "hip",
    "left_boot",
    "right_boot",
    "left_glove",
    "right_glove",
];
impl Rig {
    fn new(
        role: &'static str,
        phase: &'static str,
        face: V,
        hip: V,
        head: V,
        toes: [V; 2],
    ) -> Self {
        let chest = hip.lerp(head, 0.58);
        let arm = side(face) * 0.29;
        let mut hand = chest + face * 0.17 - UP * 0.37;
        hand.y = hand.y.max(0.085);
        Self {
            role,
            phase,
            face,
            points: [head, chest, hip, toes[0], toes[1], hand + arm, hand - arm],
            boot: STRIKE.radius,
        }
    }
    fn runner(r: Runner, role: &'static str, phase: &'static str) -> Self {
        Self::runner_pose(
            r,
            role,
            phase,
            if role == "carrier" { 0.015 } else { -0.025 },
        )
    }
    fn runner_pose(r: Runner, role: &'static str, phase: &'static str, anchor_y: f32) -> Self {
        let mut hip = r.pos + UP * (0.89 - 0.10 * (1. - r.balance));
        // Keep both legs within two 45.2 cm segments during the backswing.

        for (i, toe) in r.toes.iter().enumerate() {
            let ankle = *toe - r.face * 0.11 - UP * anchor_y;
            let lateral = flat(ankle - hip) - side(r.face) * sign(i) * 0.095;
            let reach = (0.89_f32.powi(2) - lateral.length_squared()).max(0.).sqrt();
            hip.y = hip.y.min(ankle.y + reach);
        }
        Self::new(
            role,
            phase,
            r.face,
            hip,
            V::from_array(r.pose().head),
            r.toes,
        )
    }
    fn snapshot(self) -> Actor {
        Actor {
            role: self.role,
            phase: self.phase,
            face: self.face.to_array(),
            points: self.points.map(|v| v.to_array()),
            boot: self.boot,
        }
    }
    fn radius(self, i: usize) -> f32 {
        match i {
            0 => 0.115,
            1 => 0.19,
            2 => 0.16,
            3 | 4 => self.boot,
            _ => 0.095,
        }
    }
}
#[derive(Serialize, Debug, PartialEq)]
pub struct Actor {
    pub role: &'static str,
    pub phase: &'static str,
    pub face: [f32; 3],
    pub points: [[f32; 3]; 7],
    pub boot: f32,
}
#[derive(Serialize, Debug, PartialEq)]
pub struct Frame {
    pub ball: [f32; 3],
    pub velocity: [f32; 3],
    pub omega: [f32; 3],
    pub players: Vec<Actor>,
}
#[derive(Serialize, Debug, PartialEq)]
pub struct Event {
    pub tick: u32,
    pub time_s: f32,
    pub role: &'static str,
    pub part: &'static str,
    pub action: &'static str,
    pub ball: [f32; 3],
    pub center: [f32; 3],
    pub radius: f32,
    pub incoming: [f32; 3],
    pub outgoing: [f32; 3],
}
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Report {
    pub events: Vec<Event>,
    pub goal_tick: Option<u32>,
    pub goal_position: Option<[f32; 3]>,
    pub contact_ticks: u32,
    pub aerial_ticks: u32,
    pub fall_tick: Option<u32>,
    pub recovery_tick: Option<u32>,
    pub reaction_tick: Option<u32>,
    pub held: bool,
    pub second_ball: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teams: Option<team::Stats>,
    pub end_ball: [f32; 3],
}
#[derive(Serialize, Debug)]
pub struct Replay {
    pub version: u32,
    pub hz: u32,
    pub play: Config,
    pub outcome: Report,
    pub frames: Vec<Frame>,
}

struct Feed {
    stance: Stance,
    swing: f32,
    height: f32,
    brush: f32,
    dribble: Option<Runner>,
}
impl Feed {
    fn new(c: Config) -> Self {
        if c.aerial() || matches!(c.scene, "intercept" | "punch" | "claim") {
            let mut k = pass::Kick::preset(match c.scene {
                "intercept" => "short",
                "dive" => "driven",
                _ => "cross",
            })
            .unwrap();
            k.right = c.right;
            match c.scene {
                "far" => k.swing = 17.0,
                "dive" => {
                    k.height = 0.066;
                    k.swing = 15.0;
                }
                "punch" | "claim" => {
                    k.aim_deg = 29.;
                    k.swing = 16.5;
                }
                _ => {}
            }
            return Self {
                stance: Stance::for_pass(k),
                swing: k.swing,
                height: k.height,
                brush: k.brush,
                dribble: None,
            };
        }
        let mut k = shot::Shot::preset(match c.scene {
            "parry" => "power",
            "block" => "low",
            _ => "place",
        })
        .unwrap();
        match c.scene {
            "parry" => k.aim_deg = 9.,
            "block" => k.aim_deg = 0.,
            "rush" => {
                k.aim_deg = 0.;
                k.distance = 7.;
            }
            "scramble" => {
                k.aim_deg = 2.;
                k.height = 0.088;
                k.swing = 18.;
            }
            _ => {
                k.aim_deg = 0.;
                k.height = 0.079;
            }
        }
        let foot = usize::from(!c.right);
        let mut origin = V::Z * (GOAL_Z + k.distance);
        let dribble = if matches!(c.scene, "poke" | "slide") {
            origin = V::Z * 5. + F * 0.43 + c.x() * 0.13;
            Some(Runner::new(V::Z * 5., F, foot))
        } else {
            None
        };
        let (sin, cos) = k.aim_deg.to_radians().sin_cos();
        Self {
            stance: Stance {
                origin,
                face: c.x() * sin + F * cos,
                across: c.x() * cos - F * sin,
                foot,
            },
            swing: k.swing,
            height: k.height,
            brush: k.brush,
            dribble,
        }
    }
    fn pose(&mut self, c: Config, t: f32, p: V, v: V, fall: Option<u32>) -> Rig {
        if let Some(r) = &mut self.dribble {
            let elapsed = fall.map(|f| t - f as f32 * DT);
            if let Some(dt) = elapsed
                && dt < 1.2
            {
                // Slide with the challenge, then carry the displaced stance
                // into recovery. Don't keep reaching for the ball mid-fall.
                let shift =
                    (F * 0.83 - c.x() * 0.44) * (smooth(dt / 0.41) - smooth((dt - DT) / 0.41));
                r.pos += shift;
                for toe in &mut r.toes {
                    *toe += shift;
                }
                r.cooldown = 0.12;
                r.steer(V::ZERO, 8.5);
                for (i, toe) in r.toes.iter_mut().enumerate() {
                    let rest = r.pos + F * 0.1 + side(F) * sign(i) * 0.14 + UP * FLOOR;
                    *toe += (rest - *toe).clamp_length_max(4. * DT);
                }
            } else if t > 0. {
                r.steer(F * 2.6, 8.5);
                r.step_feet(
                    p,
                    v,
                    F,
                    Settings {
                        right: c.right,
                        ..Settings::new(Drill::Dribble)
                    },
                    false,
                );
            }
            let mut rig = Rig::runner(*r, "carrier", "dribble");
            rig.boot = 0.06;
            if let Some(dt) = elapsed {
                defence::fall(&mut rig, dt);
            }
            return rig;
        }
        let runner = self.stance.pose(
            Swing {
                swing: self.swing,
                height: self.height,
                brush: self.brush,
                plant: 0.,
                lift: 0.,
            },
            t,
        );
        Rig::runner(
            runner,
            "kicker",
            if t < 0.49 {
                "windup"
            } else if t < 0.92 {
                "strike"
            } else {
                "recover"
            },
        )
    }
}

pub fn simulate(c: Config, record: bool) -> Result<Replay, &'static str> {
    c.validate()?;
    let mut feed = Feed::new(c.contest());
    let mut teams = c.team().then(|| team::Teams::new(c));
    let mut aerial = c.aerial().then(|| aerial::Pair::new(c));
    let mut keeper = keeper::Keeper::new(c);
    let mut defence = defence::Defence::new(c);
    let (mut world, id) = setup(Cross::default());
    let ball = &mut world.bodies[id];
    ball.set_translation(feed.stance.origin + UP * R, true);
    ball.set_linvel(V::ZERO, true);
    ball.set_angvel(V::ZERO, true);
    let mut report = Report::default();
    let mut frames = Vec::new();
    let mut old = Vec::with_capacity(10);
    let mut actors = Vec::with_capacity(10);
    for tick in 0..=if c.team() { 8 * HZ } else { END } {
        let t = tick as f32 * DT;
        let b = &world.bodies[id];
        let p = b.translation();
        let v = b.linvel();
        actors.clear();
        actors.push(feed.pose(c, t, p, v, report.fall_tick));
        if let Some(pair) = &mut aerial {
            pair.add(tick, &mut actors, &mut report);
        }
        if let Some(sides) = &mut teams {
            let goalie = keeper.step(c, tick, p, v, &mut report);
            sides.step(p, v, flat(goalie.points[2]), &mut actors, &mut report);
            actors.push(goalie);
        } else {
            defence.add(c, tick, p, v, &mut actors, &mut report);
            if c.has_keeper() {
                actors.push(keeper.step(c, tick, p, v, &mut report));
            }
        }
        if tick > 0 {
            let ball = &mut world.bodies[id];
            if report.held {
                keeper.carry(ball, actors.last().unwrap());
            } else {
                flight::prepare(ball);
                world.step();
                let ball = &mut world.bodies[id];
                contact::resolve(c, tick, p, ball, &old, &actors, &mut report);
                let q = ball.translation();
                let line = GOAL_Z - R;
                if report.goal_tick.is_none() && p.z > line && q.z <= line {
                    let hit = p.lerp(q, (line - p.z) / (q.z - p.z));
                    if goal::inside(hit) {
                        report.goal_tick = Some(tick);
                        report.goal_position = Some(hit.to_array());
                    }
                }
            }
            if let Some(r) = &mut feed.dribble
                && let Some(e) = report
                    .events
                    .last()
                    .filter(|e| e.tick == tick && e.action == "dribble")
            {
                r.cooldown = 0.16;
                r.active = usize::from(e.part == "right_boot");
            }
        }
        let b = &world.bodies[id];
        if let Some(sides) = &mut teams {
            sides.observe(tick, b.translation(), b.linvel(), &mut report);
        }
        if record {
            frames.push(Frame {
                ball: b.translation().to_array(),
                velocity: b.linvel().to_array(),
                omega: b.angvel().to_array(),
                players: actors.iter().map(|a| a.snapshot()).collect(),
            });
        }
        report.end_ball = b.translation().to_array();
        std::mem::swap(&mut old, &mut actors);
    }
    Ok(Replay {
        version: 3,
        hz: HZ,
        play: c,
        outcome: report,
        frames,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene(name: &str) -> Config {
        Config::preset(name).unwrap()
    }

    #[test]
    fn earlier_stages_reproduce_the_launch() {
        let pass = pass::simulate(pass::Kick::preset("cross").unwrap(), true).unwrap();
        let sequence = simulate(scene("sequence"), true).unwrap();
        let head = sequence
            .outcome
            .events
            .iter()
            .find(|e| e.part == "head")
            .unwrap();
        for i in 0..head.tick as usize {
            assert_eq!(pass.frames[i].ball, sequence.frames[i].ball);
            assert_eq!(pass.frames[i].omega, sequence.frames[i].omega);
        }
        let shot = shot::simulate(
            shot::Shot {
                aim_deg: 9.,
                ..shot::Shot::preset("power").unwrap()
            },
            true,
        )
        .unwrap();
        let save = simulate(scene("parry"), true).unwrap();
        for i in 0..save.outcome.events[1].tick as usize {
            assert_eq!(shot.frames[i].ball, save.frames[i].ball);
        }
    }

    #[test]
    fn attack_and_defence_can_win_the_same_delivery() {
        let a = simulate(scene("contest"), false).unwrap().outcome;
        let d = simulate(scene("deny"), false).unwrap().outcome;
        assert!(a.aerial_ticks > 0 && d.aerial_ticks > 0);
        assert_eq!(a.events[0], d.events[0]);
        assert_eq!(a.events[1].role, "forward");
        assert_eq!(d.events[1].role, "marker");
        assert!(a.events[1].outgoing[2] < 0. && d.events[1].outgoing[2] > 0.);
    }

    #[test]
    fn changing_grip_cannot_change_the_incoming_header() {
        let c = scene("sequence");
        let catch = simulate(c, true).unwrap();
        let rebound = simulate(Config { grip: 0., ..c }, true).unwrap();
        let tick = catch.outcome.events[2].tick as usize;
        assert_eq!(catch.frames[..tick], rebound.frames[..tick]);
        assert!(catch.outcome.held && catch.outcome.goal_tick.is_none());
        assert_eq!(rebound.outcome.second_ball, Some("support"));
        assert!(!rebound.outcome.held);
        assert!(rebound.outcome.goal_tick.unwrap() > rebound.outcome.events.last().unwrap().tick);
    }

    #[test]
    fn late_challenge_is_not_a_tackle() {
        for name in ["poke", "slide", "block", "intercept"] {
            let c = scene(name);
            let clean = simulate(c, false).unwrap().outcome;
            let late = simulate(
                Config {
                    timing_ms: 350.,
                    ..c
                },
                false,
            )
            .unwrap()
            .outcome;
            assert!(clean.events.iter().any(|e| e.action == name));
            assert!(late.events.iter().all(|e| e.role != "defender"));
            if name == "slide" {
                assert!(clean.recovery_tick.unwrap() > clean.fall_tick.unwrap());
                assert!(late.fall_tick.is_none());
            }
        }
    }

    #[test]
    fn rush_save_resolves_turf_inside_the_same_tick() {
        let clip = simulate(scene("rush"), true).unwrap();
        let hits = clip.outcome.events;
        assert!(hits.windows(2).any(|pair| pair[0].role == "keeper"
            && pair[1].role == "pitch"
            && pair[0].tick == pair[1].tick));
        for f in clip.frames {
            assert!(f.ball[1] > 0.09);
        }
    }

    #[test]
    fn reject_nonfinite_and_out_of_bounds() {
        let c = scene("near");
        for k in [
            Config {
                reaction_ms: 0.,
                ..c
            },
            Config {
                offset: f32::NAN,
                ..c
            },
            Config { grip: 1.1, ..c },
            Config {
                timing_ms: -500.,
                ..c
            },
        ] {
            assert!(simulate(k, false).is_err());
        }
    }
}
