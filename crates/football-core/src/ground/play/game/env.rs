//! The match as a training environment: whole teams under outside orders.
//!
//! Every player decides alone from an own view of the pitch, ten times a
//! second. Both teams see themselves attacking the same way, so one policy
//! can play all eleven positions on either side.
use super::aerial::contest::{BOLD, LINE, STANCE};
use super::defence::Wall;
use super::delivery::carrier::{Carrier, Leading};
use super::delivery::receiver::{CHAIN, Chain, Finish};
use super::delivery::winger::Serve;
use super::*;
use std::sync::Arc;

pub const TEAM: usize = 11;
/// Physics ticks between two decisions.
pub const PERIOD: u32 = 12;
pub const OBS: usize = 165;
/// Numbers per player order: across, ahead, sprint, act, mate, jump,
/// power of a header.
pub const ACTION: usize = 7;
pub const MASK: usize = Act::ALL.len() + TEAM + Jump::ALL.len() + Power::ALL.len();
/// Things that happened to a team since the last decision.
pub const SIGNALS: [&str; 13] = [
    "goals",
    "conceded",
    "progress",
    "completed",
    "shots",
    "won",
    "lost",
    "saves",
    // The match itself, once at the end.
    "victory",
    "defeat",
    // Goals scored with the head. Their two points are in "goals" already.
    "headed",
    // Corners and free kicks swung in or played short, or runs at the keeper.
    "deliveries",
    // Controlled recovery of a loose ball, including saves that spill.
    "second_ball",
];

/// How an episode begins.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Start {
    Kickoff,
    /// Open play with the ball anywhere, at the feet of either team.
    Open,
    /// Open play, blue on the ball in the attacking half.
    Attack,
    /// The same for red.
    Defend,
    /// Nothing but corners, by both teams in turn.
    Corner,
    /// Crosses that come down near a blue player in front of goal. Level 1 has
    /// nobody else there, 2 a keeper, 3 also a marker, 4 three against three.
    Header(u8),
    /// A low cross for a single diving attacker.
    HeaderDive,
    /// A blue player with the ball and only the keeper to beat, close to the
    /// goal at level 1 and further out at level 2. At level 3 a teammate comes
    /// along and a defender is in the way. At level 4 the ball is already on
    /// its way to the teammate with the defender left behind, at level 5 the
    /// same without a defender.
    Solo(u8),
    /// The same with a red player on the ball and the blue keeper.
    Guard(u8),
    /// Blue number 8 on the ball on the wing, before the cross. Level 1 has
    /// only the keeper against it, 2 also markers in the box, 3 both teams.
    Wing(u8),
}
/// How long a practised header may take, and how close the ball comes to the
/// player at each level.
const HEADER: u32 = 7 * HZ / 2;
const REACH: [f32; 4] = [1., 1.5, 2., 2.5];
/// How long a player may take to beat the keeper alone.
const SOLO: u32 = 12 * HZ;
/// How long a move down the wing is played on.
const WING: u32 = 9 * HZ;
/// How long a practised corner is played on after the kick.
const DRILL: u32 = 8 * HZ;
impl Start {
    pub fn parse(s: &str) -> Result<Self, &'static str> {
        match s {
            "kickoff" => Ok(Self::Kickoff),
            "open" => Ok(Self::Open),
            "attack" => Ok(Self::Attack),
            "defend" => Ok(Self::Defend),
            "corner" => Ok(Self::Corner),
            "header-1" => Ok(Self::Header(1)),
            "header-2" => Ok(Self::Header(2)),
            "header-3" => Ok(Self::Header(3)),
            "header-4" => Ok(Self::Header(4)),
            "header-dive" => Ok(Self::HeaderDive),
            "solo-1" => Ok(Self::Solo(1)),
            "solo-2" => Ok(Self::Solo(2)),
            "duo" => Ok(Self::Solo(3)),
            "feed-1" => Ok(Self::Solo(5)),
            "feed-2" => Ok(Self::Solo(4)),
            "guard-duo" => Ok(Self::Guard(3)),
            "guard-1" => Ok(Self::Guard(1)),
            "guard-2" => Ok(Self::Guard(2)),
            "wing-1" => Ok(Self::Wing(1)),
            "wing-2" => Ok(Self::Wing(2)),
            "wing-3" => Ok(Self::Wing(3)),
            _ => Err(
                "expected kickoff, open, attack, defend, corner, header-1 to header-4, header-dive, solo-1, solo-2, guard-1, guard-2, duo, guard-duo, feed-1, feed-2 or wing-1 to wing-3",
            ),
        }
    }
}
/// Running totals from which the signals are taken.
#[derive(Clone, Copy)]
struct Totals {
    score: [u32; 2],
    completed: [u32; 2],
    shots: [u32; 2],
    saves: [u32; 2],
    headed: [u32; 2],
    deliveries: [u32; 2],
    winner: Option<usize>,
    control: Option<usize>,
    /// How far the ball is up the pitch for blue, -1 to 1.
    depth: f32,
}
pub struct Env {
    sim: Sim,
    start: Start,
    frames: Option<Vec<Sample>>,
    /// Corners, headers or runs at the keeper practised so far.
    tries: u32,
    /// The pitch with everybody on it.
    whole: Pitch,
    /// Runs at the keeper that count.
    runs: u32,
    /// Tick at which the last one began.
    since: u32,
    /// Where a free ball in the air comes down to head height, and when.
    landing: Option<(V, f32)>,
    /// Who leads the ball by a trained model. Copies play on without it.
    led: [Option<(Arc<Carrier>, Leading)>; 2],
}
/// Height at which a ball can be headed.
const HEAD: f32 = 1.95;
impl Sim {
    /// Where a free ball comes down to head height, as anybody can tell from
    /// seeing it fly.
    pub(super) fn landing(&self) -> Option<(V, f32)> {
        let (ball, m) = (self.ball(), &self.m);
        (m.owner.is_none() && !m.held)
            .then(|| setpiece::drop_point(ball.translation(), ball.linvel(), ball.angvel(), HEAD))
            .flatten()
    }
    /// The outfield player of a team with the ball at the feet, free to choose.
    pub(super) fn carrier(&self, team: usize) -> Option<usize> {
        let m = &self.m;
        let i = m.owner.filter(|i| i / TEAM == team && i % TEAM != 0)?;
        let free = self.running()
            && !m.held
            && m.strike.is_none()
            && m.feint.is_none()
            && m.swerving(i).is_none()
            && m.tick >= m.since + 24
            && m.tick >= m.recovery[i];
        free.then_some(i % TEAM)
    }
    /// What the built-in play has in mind for the carrier of a team right now,
    /// in the order of `IDEA`. Only what that player knows; nothing is played on.
    pub(super) fn carrier_idea(&self, team: usize) -> Option<[f32; IDEA]> {
        let i = team * TEAM + self.carrier(team)?;
        let m = &self.m;
        let f = m.field;
        let s = f.dir(team).z;
        let r = m.players[i];
        let p = flat(self.ball().translation());
        let give = m.wall_pass(i, p);
        let wait = m.patience(i, p, give.is_some());
        let first = f.decide(i, p, &m.players, m.styles[team], None);
        let mut plan = give.unwrap_or(first);
        if m.calibrated {
            plan = m.tempo_plan(i, p, plan);
        }
        let counter = m.counter_outlet(i, p);
        let plan = counter.unwrap_or(plan);
        let age = m.tick - m.since;
        let mut out = [0.; IDEA];
        let kinds = ["carry", "pass", "long", "shot", "cross", "through"];
        if let Some(k) = kinds.iter().position(|&k| k == plan.kind) {
            out[k] = 1.;
        }
        let roles = ["drive", "cut", "shield", "rush", "check", "turn"];
        if let Some(k) = roles.iter().position(|&k| k == m.roles[i]) {
            out[6 + k] = 1.;
        }
        let to = plan.target - r.pos;
        let run = (m.targets[i] - r.pos).clamp_length_max(10.);
        out[12..].copy_from_slice(&[
            to.x * s / 20.,
            to.z * s / 20.,
            run.x * s / 5.,
            run.z * s / 5.,
            f.lane(p, plan.target, team, &m.players).clamp(-3., 4.) / 2.,
            age as f32 / 240.,
            (wait as f32 - age as f32).clamp(-120., 480.) / 240.,
            f32::from(counter.is_some()),
            f32::from(give.is_some()),
            f32::from(first.kind == "shot"),
        ]);
        Some(out)
    }
    /// Whether play goes on, without a whistle, a foul or a restart.
    fn running(&self) -> bool {
        self.next.is_none() && self.m.halt.is_none() && self.m.dead.is_none()
    }
    /// View of player `k` of a team, always playing towards positive z.
    pub(super) fn observe(
        &self,
        landing: Option<(V, f32)>,
        team: usize,
        k: usize,
        out: &mut [f32],
    ) {
        let m = &self.m;
        let f = m.field;
        let i = team * TEAM + k;
        let s = f.dir(team).z;
        let r = m.players[i];
        let ball = self.ball();
        let (p, v) = (ball.translation(), ball.linvel());
        let fit = &m.data.fitness[i];
        let yes = |b: bool| f32::from(b);
        let mut n = 0;
        let mut put = |x: f32| {
            out[n] = x.clamp(-5., 5.);
            n += 1;
        };
        // The player.
        for x in [
            r.pos.x * s / f.x,
            r.pos.z * s / f.z,
            r.vel.x * s / 8.,
            r.vel.z * s / 8.,
            r.face.x * s,
            r.face.z * s,
            fit.energy,
            fit.burst,
            yes(m.winded[i]),
            yes(m.tick < m.recovery[i]),
        ] {
            put(x);
        }
        for j in 0..TEAM {
            put(yes(j == k));
        }
        // The ball and who has it.
        let gap = |j: usize| m.players[j].pos.distance_squared(flat(p));
        let nearer = f.ids(team).skip(1).filter(|&j| gap(j) < gap(i)).count();
        let mates = m.owner.is_some_and(|o| o / TEAM == team);
        for x in [
            (p.x - r.pos.x) * s / 30.,
            (p.z - r.pos.z) * s / 30.,
            p.y / 3.,
            v.x * s / 20.,
            v.y / 10.,
            v.z * s / 20.,
            p.x * s / f.x,
            p.z * s / f.z,
            yes(m.owner == Some(i)),
            yes(mates),
            yes(m.owner.is_some() && !mates),
            yes(m.held),
            yes(m.pending == Some(i)),
            yes(m.strike.is_some_and(|t| t.0 == i)),
            // Close up, where a few centimetres decide the next touch.
            (p.x - r.pos.x) * s,
            (p.z - r.pos.z) * s,
            yes(m.trial.is_some_and(|t| t.0 == i)),
            yes(m.trial.is_some_and(|t| t.0 / TEAM == team)),
            // Time since the last kick or change of possession.
            (m.tick - m.since) as f32 / (3 * HZ) as f32,
            nearer as f32 / 5.,
            m.closest(i) / 5.,
        ] {
            put(x);
        }
        // Everybody else, the own team first.
        let offside = f.offside(team, p, &m.players);
        for j in f.all(team).filter(|&j| j != i) {
            let q = m.players[j];
            put((q.pos.x - r.pos.x) * s / 30.);
            put((q.pos.z - r.pos.z) * s / 30.);
            put(q.vel.x * s / 8.);
            put(q.vel.z * s / 8.);
            put(yes(offside & (1 << j) != 0));
            put(yes(m.owner == Some(j)));
        }
        for j in f.all(1 - team) {
            let q = m.players[j];
            put((q.pos.x - r.pos.x) * s / 30.);
            put((q.pos.z - r.pos.z) * s / 30.);
            put(q.vel.x * s / 8.);
            put(q.vel.z * s / 8.);
            put(yes(m.owner == Some(j)));
        }
        let [us, them] = [m.data.score[team], m.data.score[1 - team]];
        put((us as f32 - them as f32) / 3.);
        put((1. - self.tick as f32 / (self.c.seconds * HZ) as f32).max(0.));
        // Time since leaving the ground.
        put(m.jump[i].map_or(0., |t| (m.tick - t) as f32 / 78.));
        // Way to where the ball comes down, from afar and close up, and the
        // time left. All zero without such a ball.
        let (gap, time) = landing.map_or((V::ZERO, 0.), |(at, t)| ((at - r.pos) * s, t));
        for x in [gap.x / 30., gap.z / 30., gap.x, gap.z, time] {
            put(x);
        }
        debug_assert_eq!(n, OBS);
    }
}
impl Match {
    /// Clear the practice area before placing the participants. Each side
    /// waits in its own row, at the given distance back from halfway.
    pub(super) fn line_up_away(&mut self, team: usize, own: f32, other: f32) {
        let f = self.field;
        for (i, player) in self.players.iter_mut().enumerate() {
            let depth = if i / f.n == team { own } else { other };
            let at = V::X * ((i % f.n) as f32 * 5. - 25.) - f.dir(team) * depth;
            *player = Runner::new(at, f.dir(i / f.n), 0);
        }
    }
}

impl Env {
    pub fn new(c: Options, start: Start, record: bool) -> Result<Self, &'static str> {
        if c.size != TEAM {
            return Err("the environment needs 11 players a side");
        }
        if record && c.seconds > 300 {
            return Err("replay limit 300 seconds");
        }
        let mut sim = Sim::new(c)?;
        sim.m.header_drill = matches!(start, Start::Header(_)) && !c.legacy_physics;
        if record {
            sim.m.record_reactions();
        }
        let mut env = Self {
            whole: sim.m.field,
            sim,
            start,
            frames: record.then(Vec::new),
            tries: 0,
            runs: 0,
            since: 0,
            landing: None,
            led: [None, None],
        };
        env.tick();
        match start {
            Start::Kickoff
            | Start::Corner
            | Start::HeaderDive
            | Start::Header(_)
            | Start::Solo(_)
            | Start::Guard(_)
            | Start::Wing(_) => {}
            _ => env.scatter(),
        }
        env.play_on();
        env.look_ahead();
        Ok(env)
    }
    fn look_ahead(&mut self) {
        self.landing = self.sim.landing();
    }
    pub fn done(&self) -> bool {
        self.sim.done()
    }
    pub fn score(&self) -> [u32; 2] {
        self.sim.m.data.score
    }
    /// Result so far, with the replay if one was asked for.
    pub fn finish(self) -> Game {
        self.sim.finish(self.frames.unwrap_or_default())
    }
    /// Somebody has the ball at their feet in the middle of play.
    fn scatter(&mut self) {
        let Sim {
            m,
            world,
            id,
            old,
            c,
            ..
        } = &mut self.sim;
        // Its own stream, so that kicks do not depend on the start.
        let mut dice = Noise::new(c.seed ^ 0x5EED_BA11);
        let f = m.field;
        let mut roll = |a: f32, b: f32| a + (b - a) * dice.uniform();
        let (team, depth) = match self.start {
            Start::Attack => (0, roll(0.1, 0.72)),
            Start::Defend => (1, roll(0.1, 0.72)),
            _ => (usize::from(roll(0., 1.) < 0.5), roll(-0.6, 0.6)),
        };
        let spot = V::new(roll(-0.8, 0.8) * f.x, 0., 0.) + f.dir(team) * depth * f.z;
        for i in 0..2 * f.n {
            let t = i / f.n;
            let pos = if i.is_multiple_of(f.n) {
                f.anchor(i)
            } else {
                let away = V::new(roll(-3., 3.), 0., roll(-3., 3.));
                let q = f.clamp(f.shape(i, spot, t == team, m.styles[t]) + away);
                // Room for the first touch.
                let gap = q - spot;
                spot + gap.normalize_or(-f.dir(t)) * gap.length().max(4.)
            };
            m.players[i] = Runner::new(pos, f.dir(t), 0);
            m.roles[i] = "shape";
        }
        let i = f
            .ids(team)
            .skip(1)
            .min_by(|&a, &b| {
                let gap = |i: usize| m.players[i].pos.distance_squared(spot);
                gap(a).total_cmp(&gap(b))
            })
            .unwrap();
        m.players[i].pos = spot - f.dir(team) * 0.3;
        m.routine = None;
        m.dead = None;
        m.last = i;
        m.owner = Some(i);
        m.control = Some(team);
        m.since = m.tick;
        let ball = &mut world.bodies[*id];
        ball.set_translation(spot + UP * R, true);
        m.bump();
        m.capture(old);
    }
    /// Whatever would come next, it is another corner.
    fn next_corner(&mut self) {
        let mut dice =
            Noise::new(self.sim.c.seed ^ 0xC0A7_E500 ^ self.tries.wrapping_mul(0x9E37_79B9));
        let side = if dice.uniform() < 0.5 { -1. } else { 1. };
        let team = (self.tries % 2) as usize;
        let f = self.sim.m.field;
        let spot = f.dir(team) * f.z + V::X * f.x * side;
        self.sim.next = Some(Restart::new("corner", team, spot));
        self.tries += 1;
    }
    fn live(&self) -> bool {
        self.sim.running()
    }
    fn tick(&mut self) {
        self.sim.advance();
        if let Some(team) = self.runner() {
            let m = &mut self.sim.m;
            // Fouling somebody who is through must not pay anywhere.
            if let Some(h) = &mut m.halt
                && h.call.kind == "free_kick"
                && h.call.team == team
            {
                let f = m.field;
                h.call = Restart::new("penalty", team, f.dir(team) * (f.z - 11.));
            }
            if m.halt.is_some() || m.dead.is_some() {
                self.since = m.tick;
            }
        }
        if self.sim.m.tick.is_multiple_of(4)
            && let Some(frames) = &mut self.frames
        {
            frames.push(self.sim.sample());
        }
    }
    /// Stoppages and restarts run by themselves. Nobody has to decide then.
    fn play_on(&mut self) {
        while !self.done() {
            if self.try_over() {
                self.void_try();
                match self.start {
                    Start::Header(level) => self.next_header(level),
                    Start::HeaderDive => {
                        self.sim.start_dive(self.tries);
                        self.tries += 1;
                        self.since = self.sim.m.tick;
                    }
                    Start::Solo(level) => self.next_solo(level, 0),
                    Start::Guard(level) => self.next_solo(level, 1),
                    Start::Wing(level) => self.next_wing(level),
                    _ => self.next_corner(),
                }
            } else if self.live() {
                break;
            }
            self.tick();
        }
    }
    /// A try cut short by the halftime whistle does not count.
    fn void_try(&mut self) {
        let whistle = |s: Option<Restart>| s.is_some_and(|s| s.kind == "halftime");
        if whistle(self.sim.next) || whistle(self.sim.m.dead) {
            match self.start {
                Start::HeaderDive if self.sim.m.tick - self.since >= dive::PERIOD => {}
                Start::Header(_) | Start::HeaderDive => {
                    let n = &mut self.sim.m.data.mechanics.deliveries[0];
                    *n = n.saturating_sub(1);
                }
                Start::Solo(_) | Start::Guard(_) => self.runs = self.runs.saturating_sub(1),
                _ => {}
            }
        }
    }
    /// The team that runs at the keeper.
    fn runner(&self) -> Option<usize> {
        match self.start {
            Start::Solo(_) => Some(0),
            Start::Guard(_) => Some(1),
            _ => None,
        }
    }
    /// In practice: the ball went out, somebody whistled, or it has gone on
    /// long enough.
    fn try_over(&self) -> bool {
        let m = &self.sim.m;
        match self.start {
            Start::Corner => {
                self.sim.next.is_some()
                    || m.dead.is_some_and(|s| s.kind != "corner")
                    || self.live() && m.served.is_none_or(|(_, t)| m.tick - t >= DRILL)
            }
            Start::HeaderDive => m.dead.is_some() || m.tick - self.since >= dive::PERIOD,
            Start::Header(_) => {
                self.sim.next.is_some()
                    || m.dead.is_some()
                    // Full mode always simulates the aftermath, including
                    // physical recovery, independent of recording.
                    || m.halt.is_some() && !m.full_physics && self.frames.is_none()
                    || self.live()
                        && (m.tick - self.since >= HEADER
                            // It is about heading: feet may not take over.
                            || m.owner.is_some()
                            || m.strike.is_some()
                            || m.trial.is_some())
            }
            Start::Solo(_) | Start::Guard(_) => {
                let team = usize::from(matches!(self.start, Start::Guard(_)));
                // A foul is only settled by the penalty.
                let spot = |s: Restart| s.kind == "penalty" && s.team == team;
                let halt = m.halt.as_ref().map(|h| h.call);
                if m.late.is_some_and(|l| l.call.team == team)
                    || [self.sim.next, m.dead, halt]
                        .into_iter()
                        .flatten()
                        .any(spot)
                {
                    return false;
                }
                self.sim.next.is_some()
                    || m.dead.is_some()
                    || m.halt.is_some() && !m.full_physics && self.frames.is_none()
                    || self.live()
                        && (m.tick - self.since >= SOLO
                            || m.owner.is_some_and(|i| i / TEAM != team))
            }
            Start::Wing(_) => {
                self.sim.next.is_some()
                    || m.dead.is_some()
                    || self.live() && m.tick - self.since >= WING
            }
            _ => false,
        }
    }
    /// Somebody has the ball in front of goal, and only the keeper is near.
    fn next_solo(&mut self, level: u8, team: usize) {
        let whole = self.whole;
        let Sim {
            m,
            world,
            id,
            old,
            c,
            next,
            ..
        } = &mut self.sim;
        let mut dice = Noise::new(c.seed ^ 0x5010_0000 ^ self.tries.wrapping_mul(0x9E37_79B9));
        let mut roll = |a: f32, b: f32| a + (b - a) * dice.uniform();
        let f = Pitch {
            half: m.field.half,
            ..whole
        };
        let d = f.dir(team);
        *next = None;
        let ball = &mut world.bodies[*id];
        let (from, to, wide) = if level == 1 {
            (6., 20., 8.)
        } else {
            (20., 30., 12.)
        };
        let spot = d * (f.z - roll(from, to)) + V::X * roll(-wide, wide);
        // Cards, injuries and changes belong to the last try.
        m.field = f;
        m.notes = referee::Notes {
            fouls: vec![0; 2 * f.n],
            lost: m.notes.lost,
            ..Default::default()
        };
        m.laws = laws::Laws {
            extra: m.laws.extra,
            ..Default::default()
        };
        m.late = None;
        m.restart(Restart::new("solo", team, spot), ball);
        m.dead = None;
        m.routine = None;
        m.line_up_away(team, 46., 50.);
        let striker = team * f.n + 1 + (roll(0., 9.999) as usize);
        let keeper = (1 - team) * f.n;
        m.players[striker] = Runner::new(spot - d * 0.3, d, 0);
        let mut to = None;
        if level >= 3 {
            // Never offside: the teammate starts level with the ball or behind.
            let side = if spot.x.abs() > 6. {
                -spot.x.signum()
            } else if roll(0., 1.) < 0.5 {
                -1.
            } else {
                1.
            };
            let mate = team * f.n + 1 + (striker - team * f.n + (roll(0., 8.999) as usize)) % 10;
            let at = spot + V::X * side * roll(7., 13.) - d * roll(0., 3.);
            m.players[mate] = Runner::new(at, d, 0);
            if level >= 4 {
                to = Some((mate, at + d * roll(0., 6.), roll(9., 13.)));
            }
            let marker = keeper + 1 + (roll(0., 9.999) as usize);
            let at = if level == 4 {
                // The pass has just left the defender behind.
                spot + d * roll(0.5, 3.) - V::X * side * roll(1., 4.)
            } else {
                spot + d * roll(4., 8.) + V::X * side * roll(0., 5.)
            };
            if level < 5 {
                m.players[marker] = Runner::new(at, -d, 0);
            }
        }
        let line = d * (f.z - roll(0.5, 3.)) + V::X * roll(-1., 1.);
        m.players[keeper] = Runner::new(line, -d, 0);
        ball.set_translation(spot + UP * R, true);
        ball.set_linvel(V::ZERO, true);
        ball.set_angvel(V::ZERO, true);
        m.last = striker;
        m.owner = Some(striker);
        m.control = Some(team);
        m.since = m.tick;
        if let Some((mate, at, speed)) = to {
            // Just kicked, clear of the passer's feet.
            let way = (at - spot).normalize_or(d);
            ball.set_translation(spot + way * 0.6 + UP * R, true);
            ball.set_linvel(way * speed, true);
            m.owner = None;
            m.pending = Some(mate);
        }
        m.bump();
        m.capture(old);
        self.tries += 1;
        self.runs += 1;
        self.since = m.tick;
    }
    /// A cross from the wing is in the air, about to come down on somebody.
    fn next_header(&mut self, level: u8) {
        let Sim {
            m,
            world,
            id,
            old,
            c,
            next,
            ..
        } = &mut self.sim;
        let mut dice = Noise::new(c.seed ^ 0x4EAD_0000 ^ self.tries.wrapping_mul(0x9E37_79B9));
        let mut roll = |a: f32, b: f32| a + (b - a) * dice.uniform();
        let f = m.field;
        let d = f.dir(0);
        *next = None;
        let ball = &mut world.bodies[*id];
        // Everything about the last try is forgotten.
        m.restart(Restart::new("drill", 0, d * (f.z - 20.)), ball);
        m.dead = None;
        let at = |depth: f32, x: f32| d * (f.z - depth) + V::X * x;
        let side = if roll(0., 1.) < 0.5 { -1. } else { 1. };
        let drop = at(roll(4., 10.), roll(-4.5, 4.5));
        let reach = REACH[usize::from(level) - 1];
        // Any of the ten may be the one in front of goal.
        let striker = 1 + (roll(0., 9.999) as usize);
        let crosser = 1 + striker % 10;
        m.line_up_away(0, 14., 20.);
        let mut near = Vec::new();
        let mut put = |i: usize, p: V| {
            m.players[i] = Runner::new(p, f.dir(i / f.n), 0);
            if i != crosser && i != f.n {
                near.push(i);
            }
        };
        let start = drop - d * roll(0., reach) + V::X * roll(-reach, reach);
        put(striker, start);
        let from = at(roll(5., 16.), side * roll(17., 26.));
        put(crosser, from - V::X * side * -0.6);
        if level >= 2 {
            put(f.n, at(1., roll(-1., 1.)));
        }
        if level >= 3 {
            put(f.n + 2, start + d * 0.9 + V::X * roll(-0.6, 0.6));
        }
        if level >= 4 {
            for k in 0..2 {
                let x = [-5.5, 5.5][k] + roll(-1., 1.);
                let spot = at(roll(6., 13.), x);
                put(1 + (striker + 1 + k) % 10, spot);
                put(f.n + 3 + k, spot + d * 1.1);
            }
        }
        let from = from + UP * R;
        let height = roll(1.8, 2.1);
        let to = drop + UP * height;
        let time = (from.distance(to) / 17.).clamp(1., 1.7);
        ball.set_translation(from, true);
        if m.full_physics && m.cross_style.is_some() {
            // Give training the same service profiles as open play. The
            // drill starts at release, so no intervening boot is simulated.
            let service = m.delivery_plan(from, crosser, striker);
            ball.set_linvel(service.velocity, true);
            ball.set_angvel(service.spin.unwrap_or(V::ZERO), true);
            m.record_delivery(service, ball);
            m.crossed(crosser, striker, &near, service.target.y);
        } else {
            ball.set_linvel(setpiece::launch(from, to, time, V::ZERO), true);
            m.crossed(crosser, striker, &near, height);
        }
        // A practice release skips the winger's kick. Give the built-in
        // receiver the same trajectory read as a live cross, including
        // spin, without choosing the contact point or forcing a header.
        if m.realistic_physics {
            m.approach = m.read_cross(striker, from, ball.linvel(), ball.angvel());
            if let Some(a) = m.approach {
                m.data.aerials.push(a.attempt);
            }
        }
        m.bump();
        m.capture(old);
        self.tries += 1;
        self.since = m.tick;
    }
    /// The winger has the ball at the feet and has not kicked it yet.
    fn next_wing(&mut self, level: u8) {
        let mut dice =
            Noise::new(self.sim.c.seed ^ 0x3196_0000 ^ self.tries.wrapping_mul(0x9E37_79B9));
        let Sim {
            m,
            world,
            id,
            old,
            next,
            ..
        } = &mut self.sim;
        let mut roll = |a: f32, b: f32| a + (b - a) * dice.uniform();
        let f = m.field;
        let d = f.dir(0);
        *next = None;
        let ball = &mut world.bodies[*id];
        m.restart(Restart::new("drill", 0, d * (f.z - 20.)), ball);
        m.dead = None;
        m.line_up_away(0, 14., 20.);
        let side = if roll(0., 1.) < 0.5 { -1. } else { 1. };
        let depth = roll(6., 24.);
        let spot = d * (f.z - depth) + V::X * side * roll(18., 27.);
        let face = (d * roll(0.2, 1.) - V::X * side * roll(0., 1.)).normalize_or(d);
        let mut put = |i: usize, p: V, face: V| m.players[i] = Runner::new(p, face, 0);
        put(live::KICKER, spot - face * 0.31, face);
        let (blue, red) = live::SHAPE;
        for (i, (x, back)) in blue.into_iter().chain(red).enumerate() {
            let take = match level {
                1 => matches!(i, 7 | 9 | 10 | 11),
                2 => matches!(i, 5 | 7 | 9 | 10 | 11 | 13 | 14 | 16),
                _ => true,
            };
            if i == live::KICKER || !take {
                continue;
            }
            let loose = if i % f.n == 0 { 0.6 } else { 2.5 };
            let own = i < f.n;
            let mut back = back + roll(-loose, loose);
            if own {
                // Nobody waits ahead of the ball, so all of blue is onside.
                back = back.max(depth + 0.5);
            }
            let mut at = d * (f.z - back) + V::X * (x * side + roll(-loose, loose));
            if i == f.n + 1 {
                // The full-back closes the winger down.
                at = spot + d * roll(0.5, 4.) - V::X * side * roll(1.5, 5.);
            }
            let at = f.clamp(at);
            let face = if own { d } else { (spot - at).normalize_or(-d) };
            put(i, at, face);
        }
        ball.set_translation(spot + UP * R, true);
        ball.set_linvel(V::ZERO, true);
        ball.set_angvel(V::ZERO, true);
        m.last = live::KICKER;
        m.owner = Some(m.last);
        m.control = Some(0);
        m.since = m.tick;
        m.booked = None;
        m.told = None;
        m.bump();
        m.capture(old);
        self.tries += 1;
        self.since = m.tick;
    }
    /// The winger of a team who may be given a service now.
    pub fn server(&self, team: usize) -> Option<usize> {
        let m = &self.sim.m;
        let i = m.owner.filter(|i| i / TEAM == team)?;
        (self.live() && m.may_serve(i, self.sim.ball().translation())).then_some(i % TEAM)
    }
    /// Order one service. It is refused when nobody is there to take it.
    pub fn serve(&mut self, team: usize, serve: Serve) -> bool {
        let ball = self.sim.ball().translation();
        self.server(team)
            .is_some_and(|k| self.sim.m.book(team * TEAM + k, ball, serve))
    }
    /// What each choice would lead to, for the winger now on the ball.
    pub fn try_serves(&self, serves: &[Option<Serve>], seconds: f32) -> Vec<[f32; 11]> {
        serves
            .iter()
            .map(|&s| self.sim.try_serve(s, seconds))
            .collect()
    }
    /// The outfield player of a team with the ball at the feet, free to choose.
    pub fn carrier(&self, team: usize) -> Option<usize> {
        self.sim.carrier(team)
    }
    /// What the built-in play has in mind for that player.
    pub fn carrier_idea(&self, team: usize) -> Option<[f32; IDEA]> {
        self.sim.carrier_idea(team)
    }
    /// A trained model leads the ball for this team from now on (A205).
    pub fn lead_by(&mut self, team: usize, model: Arc<Carrier>) {
        self.led[team] = Some((model, Leading::default()));
    }
    /// Play on in a copy in which the carrier leads the ball this way first
    /// and the built-in tactics then take over. None is the built-in play.
    /// `shake` varies what nobody can foresee: the errors of later kicks and
    /// a few centimetres in the roll of the ball.
    pub fn try_lead(
        &self,
        lead: Option<Lead>,
        shake: u32,
        seconds: f32,
    ) -> Option<[f32; LED.len()]> {
        let mut e = self.copy();
        let i = e.sim.m.owner?;
        let team = i / TEAM;
        let mut dice = Noise::new(shake ^ 0x1EAD_0000);
        e.sim.m.noise = Noise::new(shake.max(1));
        let id = e.sim.id;
        let ball = &mut e.sim.world.bodies[id];
        let nudge = V::new(dice.uniform() - 0.5, 0., dice.uniform() - 0.5) * 0.3;
        ball.set_linvel(ball.linvel() + nudge, true);
        let before = e.totals();
        let mut mine = true;
        let mut kept = false;
        for step in 0..(seconds * HZ as f32 / PERIOD as f32) as u32 {
            let mut orders = [None; 2 * TEAM];
            mine &= e.sim.m.owner == Some(i);
            if let Some(lead) = lead.filter(|l| mine && step < l.steps) {
                orders[i] = Some(Command {
                    across: lead.across,
                    ahead: lead.ahead,
                    sprint: lead.sprint,
                    ..Command::default()
                });
            }
            e.step(&orders);
            if step == 11 {
                kept = e.sim.m.control == Some(team);
            }
            if e.done() {
                break;
            }
        }
        let now = e.totals();
        let f = e.sim.m.field;
        let p = e.sim.ball().translation();
        let more = |t: usize| (now.score[t] - before.score[t]) as f32;
        Some([
            more(team),
            more(1 - team),
            f32::from(kept),
            now.control.map_or(0., |t| if t == team { 1. } else { -1. }),
            p.x.abs() / f.x,
            p.dot(f.dir(team)) / f.z,
            (now.shots[team] - before.shots[team]) as f32,
        ])
    }
    /// The runner of a team who may be told now how to meet a cross.
    pub fn receiver(&self, team: usize) -> Option<usize> {
        let i = self.sim.m.may_finish(team).filter(|_| self.live())?;
        (self.sim.m.tick - self.sim.m.since <= PERIOD).then_some(i % TEAM)
    }
    /// Tell the runner once. It is refused when no cross is on its way.
    pub fn finish_cross(&mut self, team: usize, finish: Finish) -> bool {
        self.receiver(team).is_some() && self.sim.m.tell(team, finish)
    }
    /// Choose how a team defends from now on, as parts of `aerial_ai`. Only
    /// the parts about defending a cross change; refused with any other.
    pub fn defend(&mut self, team: usize, stance: u16) -> bool {
        let Some(now) = self.sim.m.aerial_ai.get_mut(team) else {
            return false;
        };
        if !self::stance(stance) {
            return false;
        }
        let before = std::mem::replace(now, *now & !STANCE | stance);
        // The keeper made up his mind right after the kick. Another way to
        // come for the ball means to look at it again.
        if (before ^ stance) & (LINE | BOLD) != 0 && self.receiver(1 - team).is_some() {
            let ball = self.sim.ball();
            let (p, v) = (ball.translation(), ball.linvel());
            self.sim.m.claim_again(team, p, v);
        }
        true
    }
    /// Choose how a team sets up against crosses from now on.
    pub fn set_wall(&mut self, team: usize, wall: Wall) {
        self.sim.m.box_guard[team] = wall;
    }
    /// A copy that plays one service up to the decision of its runner.
    pub fn begin(&self, serve: Option<Serve>, seconds: f32) -> Option<Trial> {
        self.begin_against(serve, seconds, None)
    }
    /// The same with the other team setting up in its own way from now on.
    pub fn begin_against(
        &self,
        serve: Option<Serve>,
        seconds: f32,
        wall: Option<Wall>,
    ) -> Option<Trial> {
        let mut env = self.copy();
        if let (Some(wall), Some(i)) = (wall, env.sim.m.owner) {
            env.set_wall(1 - i / TEAM, wall);
        }
        let chain = Chain::new(&mut env.sim, serve, seconds)?;
        let mut trial = Trial { env, chain };
        while !trial.chain.over(&trial.env.sim) && trial.runner().is_none() {
            trial.play(PERIOD);
        }
        Some(trial)
    }
    fn copy(&self) -> Self {
        Self {
            sim: self.sim.fork(),
            start: self.start,
            frames: None,
            tries: self.tries,
            whole: self.whole,
            runs: self.runs,
            since: self.since,
            landing: self.landing,
            led: [None, None],
        }
    }
    /// Goals of a team from a cross that no teammate touched on the way.
    pub fn direct_goals(&self, team: usize) -> usize {
        let data = &self.sim.m.data;
        data.events
            .iter()
            .filter(|e| e.kind == "goal" && e.team == team)
            .filter(|e| {
                data.contacts
                    .iter()
                    .rev()
                    .skip_while(|c| c.tick > e.tick)
                    .take_while(|c| c.tick + 6 * HZ > e.tick)
                    .find(|c| c.player / TEAM == team)
                    .is_some_and(|c| c.action == "cross")
            })
            .count()
    }
    /// Practised tries begun so far, to tell one from the next.
    pub fn tries(&self) -> u32 {
        self.tries
    }
    fn totals(&self) -> Totals {
        let m = &self.sim.m;
        Totals {
            score: m.data.score,
            completed: m.data.completed,
            shots: m.data.shots,
            saves: m.data.saves,
            headed: m.data.mechanics.headed_goals,
            deliveries: if matches!(self.start, Start::Solo(_) | Start::Guard(_)) {
                [self.runs, 0]
            } else {
                [0, 1].map(|t| m.data.mechanics.deliveries[t] + m.data.mechanics.short_corners[t])
            },
            winner: m.data.winner,
            control: m.control,
            depth: self.sim.ball().translation().dot(m.field.dir(0)) / m.field.z,
        }
    }
    /// Give the orders and play until the next decision. `None` leaves a
    /// player to the built-in tactics. Returns the signals of both teams.
    /// As `step`, but the built-in tactics keep playing and the orders only
    /// bend them. Neutral orders give the ordinary match.
    pub(super) fn sim(&self) -> &Sim {
        &self.sim
    }
    pub fn assist(&mut self, orders: &[Option<Command>; 2 * TEAM]) -> [[f32; SIGNALS.len()]; 2] {
        self.sim.m.assist.copy_from_slice(orders);
        self.step(&[None; 2 * TEAM])
    }
    pub fn step(&mut self, orders: &[Option<Command>; 2 * TEAM]) -> [[f32; SIGNALS.len()]; 2] {
        let before = self.totals();
        let first_event = self.sim.m.data.events.len();
        self.sim.m.pilot.copy_from_slice(orders);
        for (team, led) in self.led.iter_mut().enumerate() {
            if let Some((model, leading)) = led {
                // A broken view leaves the built-in play.
                let _ = leading.order(model, &mut self.sim, team, true);
            }
        }
        for _ in 0..PERIOD {
            if self.done() || !self.live() || self.try_over() {
                break;
            }
            self.tick();
        }
        self.play_on();
        self.look_ahead();
        let mut now = self.totals();
        if self.done() {
            // Nobody gives orders at a shootout.
            self.sim.m.pilot.fill(None);
            self.sim.m.assist.fill(None);
            now.winner = self.sim.settle(self.frames.as_mut());
        }
        let mut recoveries = [0.; 2];
        for event in &self.sim.m.data.events[first_event..] {
            if event.kind == "second_ball" {
                recoveries[event.team] += 1.;
            }
        }
        [0, 1].map(|t| {
            let more = |a: [u32; 2], b: [u32; 2], t: usize| (a[t] - b[t]) as f32;
            // Counted across restarts too: a ball hit over the goal line comes
            // back with the goal kick, so wild shots gain nothing.
            let gained_ground = now.depth - before.depth;
            // A match that ends before a restart is taken has nobody on the ball.
            let gained = now.control.is_some() && before.control != now.control;
            [
                more(now.score, before.score, t),
                more(now.score, before.score, 1 - t),
                if t == 0 {
                    gained_ground
                } else {
                    -gained_ground
                },
                more(now.completed, before.completed, t),
                more(now.shots, before.shots, t),
                f32::from(gained && now.control == Some(t)),
                f32::from(gained && before.control == Some(t)),
                more(now.saves, before.saves, t),
                f32::from(before.winner.is_none() && now.winner == Some(t)),
                f32::from(before.winner.is_none() && now.winner == Some(1 - t)),
                more(now.headed, before.headed, t),
                more(now.deliveries, before.deliveries, t),
                recoveries[t],
            ]
        })
    }
    #[cfg(test)]
    pub(super) fn game(&self) -> &Match {
        &self.sim.m
    }
    /// What the built-in tactics would order each player of a team now, also
    /// while somebody else gives the orders. Examples to learn from.
    pub fn expert(&self, team: usize) -> [Command; TEAM] {
        std::array::from_fn(|k| self.sim.m.intent(team * TEAM + k))
    }
    /// View of player `k` of a team, always playing towards positive z.
    pub fn observe(&self, team: usize, k: usize, out: &mut [f32]) {
        self.sim.observe(self.landing, team, k, out);
    }
    /// Orders that can do something now: the acts, the receivers, the jumps,
    /// the powers of a header.
    pub fn mask(&self, team: usize, k: usize, out: &mut [f32]) {
        let m = &self.sim.m;
        let i = team * TEAM + k;
        let p = self.sim.ball().translation();
        let on = m.owner == Some(i) && m.strike.is_none();
        for (a, x) in Act::ALL.into_iter().zip(out.iter_mut()) {
            *x = f32::from(match a {
                Act::Keep => true,
                Act::Shot => {
                    let left = m.field.z - p.dot(m.field.dir(team));
                    on && !m.held && left < 35. || m.can_head(i, p)
                }
                Act::Pass => on || m.can_head(i, p),
                // In the hands: put it down and play on with the feet.
                Act::Knock => on && (m.held || m.knock(i, flat(p)).is_some()),
                _ => on,
            });
        }
        for j in 0..TEAM {
            // In a drill those who wait far away take no part.
            let part = self.runner().is_none() || {
                let mate = m.players[team * TEAM + j].pos;
                mate.distance(m.players[i].pos) < 45.
            };
            out[Act::ALL.len() + j] = f32::from(j != k && part);
        }
        for (a, x) in Jump::ALL.into_iter().zip(&mut out[Act::ALL.len() + TEAM..]) {
            *x = f32::from(a == Jump::Reflex || m.can_jump(i, p));
        }
        let powers = &mut out[Act::ALL.len() + TEAM + Jump::ALL.len()..];
        for (a, x) in Power::ALL.into_iter().zip(powers) {
            *x = f32::from(a == Power::Usual || m.can_head(i, p));
        }
    }
}

/// Lead the ball one way for a while (A205). Directions as in `Command`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead {
    pub across: f32,
    pub ahead: f32,
    pub sprint: bool,
    /// Decisions it lasts, a tenth of a second each.
    pub steps: u32,
}
/// Length of `Env::carrier_idea`: the plan (carry, pass, long, shot, cross,
/// through), the way of running (drive, cut, shield, rush, check, turn), where
/// the plan and the run lead, the free lane, time on the ball and time left,
/// and whether a counter, a return pass or a shot is on.
pub const IDEA: usize = 22;
/// What `Env::try_lead` returns, for the team of the carrier.
pub const LED: [&str; 7] = [
    "points", "conceded", "kept", "control", "width", "depth", "shots",
];

/// Whether these parts of `aerial_ai` are only about defending a cross.
pub fn stance(parts: u16) -> bool {
    parts & !STANCE == 0
}

/// A cross in a copy of a match, stopped where its runner has to decide.
/// Never used in play.
pub struct Trial {
    env: Env,
    chain: Chain,
}
impl Trial {
    fn play(&mut self, ticks: u32) {
        for _ in 0..ticks {
            if self.chain.over(&self.env.sim) {
                break;
            }
            self.env.sim.advance();
            self.chain.follow(&self.env.sim);
        }
        self.env.look_ahead();
    }
    /// Who has to decide, if the cross got that far.
    pub fn runner(&self) -> Option<usize> {
        if self.chain.over(&self.env.sim) {
            return None;
        }
        self.env.receiver(self.chain.team())
    }
    #[cfg(test)]
    pub(super) fn stage(&self) -> Env {
        self.env.copy()
    }
    /// What the runner sees at that moment.
    pub fn observe(&self, out: &mut [f32]) {
        if let Some(k) = self.runner() {
            self.env.observe(self.chain.team(), k, out);
        }
    }
    /// What the keeper of the other team sees at that moment.
    pub fn observe_keeper(&self, out: &mut [f32]) {
        if self.runner().is_some() {
            self.env.observe(1 - self.chain.team(), 0, out);
        }
    }
    /// Play on to the end with this choice. The trial itself stays.
    pub fn finish(&self, finish: Option<Finish>) -> [f32; CHAIN.len()] {
        self.finish_against(finish, None)
    }
    /// The same against another way to defend, chosen at this moment.
    pub fn finish_against(
        &self,
        finish: Option<Finish>,
        stance: Option<u16>,
    ) -> [f32; CHAIN.len()] {
        let mut t = Self {
            env: self.env.copy(),
            chain: self.chain.clone(),
        };
        let team = t.chain.team();
        if let Some(k) = t.runner() {
            t.chain.tell(team * TEAM + k);
            if let Some(finish) = finish {
                t.env.finish_cross(team, finish);
            }
        }
        if let Some(stance) = stance {
            t.env.defend(1 - team, stance);
        }
        while !t.chain.over(&t.env.sim) {
            t.play(PERIOD);
        }
        t.chain.result(&t.env.sim)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn options(seconds: u32, seed: u32) -> Options {
        Options {
            size: TEAM,
            seconds,
            seed,
            ..Options::default()
        }
    }
    fn view(e: &Env, team: usize, k: usize) -> Vec<f32> {
        let mut out = vec![9.; OBS];
        e.observe(team, k, &mut out);
        out
    }
    const NOBODY: [Option<Command>; 2 * TEAM] = [None; 2 * TEAM];

    #[test]
    fn second_ball_signals_count_each_recorded_recovery_once() {
        let index = SIGNALS.iter().position(|s| *s == "second_ball").unwrap();
        let mut observed = 0;
        for seed in 1..=4 {
            let mut c = options(60, seed);
            c.composure = true;
            let mut e = Env::new(c, Start::Corner, false).unwrap();
            let mut total = [0.; 2];
            while !e.done() {
                let step = e.step(&NOBODY);
                for t in 0..2 {
                    total[t] += step[t][index];
                }
            }
            let mut expected = [0.; 2];
            for event in e.finish().outcome.events {
                if event.kind == "second_ball" {
                    expected[event.team] += 1.;
                    observed += 1;
                }
            }
            assert_eq!(total, expected);
        }
        assert!(observed > 0);
    }

    #[test]
    fn a_match_without_orders_is_the_ordinary_match() {
        let c = options(120, 5);
        let mut e = Env::new(c, Start::Kickoff, false).unwrap();
        while !e.done() {
            e.step(&NOBODY);
        }
        assert_eq!(e.finish().outcome, simulate(c, false).unwrap().outcome);
    }

    #[test]
    fn orders_repeat_exactly_and_signals_add_up() {
        let play = |seed| {
            let mut e = Env::new(options(120, seed), Start::Open, false).unwrap();
            let mut sum = [[0.; SIGNALS.len()]; 2];
            let from = e.totals().depth;
            while !e.done() {
                let orders = std::array::from_fn(|i| Some(e.expert(i / TEAM)[i % TEAM]));
                for (a, b) in sum.iter_mut().zip(e.step(&orders)) {
                    a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
                }
            }
            // Progress adds up to where the ball went, whatever happened between.
            let way = e.totals().depth - from;
            assert!((sum[0][2] - way).abs() < 1e-3, "{} {way}", sum[0][2]);
            let end = e.finish().outcome;
            (sum, end)
        };
        // One with a goal kick, so that a restart is part of the sums.
        let kick = |x: &Entry| x.kind == "goal_kick";
        let (seed, (sum, end)) = (1..40)
            .map(|seed| (seed, play(seed)))
            .find(|(_, (_, end))| end.events.iter().any(kick))
            .unwrap();
        assert_eq!((sum, &end), (play(seed).0, &play(seed).1));
        for t in 0..2 {
            assert_eq!(sum[t][0], end.score[t] as f32);
            assert_eq!(sum[t][1], end.score[1 - t] as f32);
            assert_eq!(sum[t][3], end.completed[t] as f32);
            assert_eq!(sum[t][4], end.shots[t] as f32);
            // What one side wins, the other loses.
            assert_eq!(sum[t][5], sum[1 - t][6]);
            assert_eq!(sum[t][2], -sum[1 - t][2]);
        }
        assert!(end.completed[0] > 2, "{:?}", end.completed);
    }

    #[test]
    fn a_goal_counts_for_one_side_and_against_the_other() {
        // Red stands still, so blue soon scores.
        let still = std::array::from_fn(|i| (i >= TEAM).then(Command::default));
        let scored = (1..30).any(|seed| {
            let mut e = Env::new(options(30, seed), Start::Attack, false).unwrap();
            while !e.done() {
                let [blue, red] = e.step(&still);
                if blue[0] == 1. {
                    assert_eq!((blue[1], red[0], red[1]), (0., 0., 1.));
                    return true;
                }
            }
            false
        });
        assert!(scored);
    }

    #[test]
    fn victory_and_defeat_come_once_at_the_end() {
        for (decide, seed) in [(true, 2), (false, 2)] {
            let c = Options {
                decide,
                ..options(20, seed)
            };
            let mut e = Env::new(c, Start::Open, false).unwrap();
            let mut last = [[0.; SIGNALS.len()]; 2];
            while !e.done() {
                last = e.step(&NOBODY);
                if !e.done() {
                    assert!(last.iter().all(|s| s[8] == 0. && s[9] == 0.));
                }
            }
            let end = e.finish().outcome;
            for t in 0..2 {
                assert_eq!(last[t][8] == 1., end.winner == Some(t));
                assert_eq!(last[t][8], last[1 - t][9]);
            }
            assert!(!decide || end.winner.is_some());
        }
    }

    #[test]
    fn players_run_where_they_are_told() {
        for (sprint, low, high) in [(false, 3., 5.), (true, 5.8, 7.7)] {
            let mut e = Env::new(options(60, 3), Start::Kickoff, false).unwrap();
            let far = |m: &Match| {
                let p = m.sight.0;
                (0..2 * TEAM)
                    .filter(|&i| !i.is_multiple_of(TEAM) && m.owner != Some(i))
                    .max_by(|&a, &b| {
                        let gap = |i: usize| m.players[i].pos.distance(flat(p));
                        gap(a).total_cmp(&gap(b))
                    })
                    .unwrap()
            };
            let i = far(&e.sim.m);
            let from = e.sim.m.players[i].pos;
            let s = e.sim.m.field.dir(i / TEAM).z;
            // Towards the middle, away from the touchline.
            let across = -from.x.signum() * s;
            let mut orders = NOBODY;
            orders[i] = Some(Command {
                across,
                sprint,
                ..Command::default()
            });
            for _ in 0..15 {
                e.step(&orders);
            }
            let r = e.sim.m.players[i];
            // To the same side of their own view for both teams.
            assert!(
                (r.pos - from).x * s * across > 3.,
                "{i}: {}",
                (r.pos - from).x
            );
            let v = r.vel.length();
            assert!((low..high).contains(&v), "{sprint}: {v}");
        }
    }

    #[test]
    fn a_carrier_passes_to_the_ordered_mate_and_only_when_told() {
        let start = || Env::new(options(60, 12), Start::Open, false).unwrap();
        let mut e = start();
        let o = e.sim.m.owner.unwrap();
        let (team, k) = (o / TEAM, o % TEAM);
        let mate = (1..TEAM).rev().find(|&j| j != k).unwrap();
        for (act, kind) in [(Act::Pass, "pass"), (Act::Long, "long"), (Act::Keep, "")] {
            let mut e = start();
            let mut orders = NOBODY;
            for _ in 0..8 {
                orders[o] = Some(Command {
                    ahead: 0.6,
                    act,
                    mate,
                    ..Command::default()
                });
                e.step(&orders);
                if e.sim
                    .m
                    .data
                    .events
                    .iter()
                    .any(|x| x.player == Some(o) && x.kind == kind)
                {
                    break;
                }
            }
            let mut kicks = e
                .sim
                .m
                .data
                .events
                .iter()
                .filter(|x| x.player == Some(o) && matches!(x.kind, "pass" | "long" | "shot"));
            if act == Act::Keep {
                assert!(kicks.next().is_none());
            } else {
                let x = kicks.next().expect("kick");
                assert_eq!((x.kind, x.target), (kind, Some(team * TEAM + mate)));
            }
        }
        // Only the carrier may choose an act.
        let mut mask = [0.; MASK];
        e.mask(team, k, &mut mask);
        assert_eq!((mask[1], mask[7 + k], mask[7 + mate]), (1., 0., 1.));
        e.mask(1 - team, 4, &mut mask);
        assert_eq!(mask[..7], [1., 0., 0., 0., 0., 0., 0.]);
        // Someone without the ball cannot kick it.
        let idle = team * TEAM + mate;
        let mut orders = NOBODY;
        orders[idle] = Some(Command {
            act: Act::Shot,
            ..Command::default()
        });
        e.step(&orders);
        assert!(e.sim.m.strike.is_none_or(|t| t.0 != idle));
    }

    #[test]
    fn both_teams_see_themselves_playing_the_same_way() {
        let mut e = Env::new(options(60, 1), Start::Kickoff, false).unwrap();
        for _ in 0..30 {
            e.step(&NOBODY);
        }
        // Turn the whole position round and swap the teams.
        let before: Vec<_> = (0..TEAM).map(|k| view(&e, 0, k)).collect();
        let m = &mut e.sim.m;
        let turned = |v: V| V::new(-v.x, v.y, -v.z);
        m.players.rotate_left(TEAM);
        m.data.fitness.rotate_left(TEAM);
        m.winded.rotate_left(TEAM);
        m.recovery.rotate_left(TEAM);
        for r in &mut m.players {
            (r.pos, r.vel, r.face) = (turned(r.pos), turned(r.vel), turned(r.face));
        }
        m.owner = m.owner.map(|o| (o + TEAM) % (2 * TEAM));
        m.pending = m.pending.map(|o| (o + TEAM) % (2 * TEAM));
        m.strike = m.strike.map(|(o, p, t)| ((o + TEAM) % (2 * TEAM), p, t));
        m.trial = m.trial.map(|(o, t)| ((o + TEAM) % (2 * TEAM), t));
        m.data.score.swap(0, 1);
        let id = e.sim.id;
        let ball = &mut e.sim.world.bodies[id];
        ball.set_translation(turned(ball.translation()), true);
        ball.set_linvel(turned(ball.linvel()), true);
        for (k, a) in before.iter().enumerate() {
            for (n, (a, b)) in a.iter().zip(view(&e, 1, k)).enumerate() {
                assert!((a - b).abs() < 1e-4, "player {k}, value {n}: {a} {b}");
            }
        }
    }

    #[test]
    fn starts_put_the_ball_at_the_right_feet() {
        let mut teams = [0; 2];
        for seed in 1..40 {
            for (start, team) in [(Start::Attack, 0), (Start::Defend, 1)] {
                let e = Env::new(options(60, seed), start, false).unwrap();
                let p = e.sim.ball().translation();
                assert_eq!(e.sim.m.owner.map(|o| o / TEAM), Some(team));
                assert!(p.z * e.sim.m.field.dir(team).z > 0., "{}", p.z);
            }
            let e = Env::new(options(60, seed), Start::Open, false).unwrap();
            teams[e.sim.m.owner.unwrap() / TEAM] += 1;
            for i in 0..22 {
                assert!(view(&e, i / 11, i % 11).iter().all(|x| x.is_finite()));
            }
        }
        assert!(teams[0] > 8 && teams[1] > 8, "{teams:?}");
        assert!(
            Env::new(
                Options {
                    size: 7,
                    ..options(60, 1)
                },
                Start::Open,
                false
            )
            .is_err()
        );
    }

    /// A cross dropping onto player 9, eight metres in front of goal.
    fn dropping(act: Act, mate: usize) -> Env {
        let mut e = Env::new(options(60, 1), Start::Attack, false).unwrap();
        let id = e.sim.id;
        let m = &mut e.sim.m;
        let d = m.field.dir(0);
        for (i, r) in m.players.iter_mut().enumerate() {
            // Everybody else is out of the way.
            *r = Runner::new(-d * 20. + V::X * (i as f32 - 10.) * 2., d, 0);
        }
        let spot = d * (m.field.z - 8.);
        m.players[9] = Runner::new(spot, d, 0);
        m.players[10] = Runner::new(spot - d * 6. - V::X * 5., d, 0);
        m.owner = None;
        m.trial = None;
        m.pending = None;
        m.last = 8;
        let ball = &mut e.sim.world.bodies[id];
        ball.set_translation(spot + d * 1.6 + UP * 2.7, true);
        ball.set_linvel(-d * 4., true);
        ball.set_angvel(V::ZERO, true);
        let mut mask = [0.; MASK];
        e.mask(0, 9, &mut mask);
        assert_eq!(mask[..7], [1., 1., 0., 0., 0., 1., 0.]);
        let mut orders = [Some(Command::default()); 2 * TEAM];
        orders[9] = Some(Command {
            act,
            mate,
            ..Command::default()
        });
        for _ in 0..12 {
            e.step(&orders);
            if e.sim.m.data.contacts.iter().any(|c| c.action == "header") {
                break;
            }
        }
        e
    }

    #[test]
    fn a_headed_goal_counts_twice_and_the_header_goes_where_it_is_ordered() {
        let mut e = dropping(Act::Shot, 0);
        let d = e.sim.m.field.dir(0);
        assert!(e.sim.ball().linvel().dot(d) > 3.);
        assert_eq!(e.sim.m.headed, Some(0));
        let mut sum = [0.; 3];
        for _ in 0..30 {
            let [blue, red] = e.step(&[Some(Command::default()); 2 * TEAM]);
            sum[0] += blue[0];
            sum[1] += red[1];
            sum[2] += blue[10];
        }
        let data = &e.sim.m.data;
        assert_eq!((data.score, sum), ([HEADED, 0], [2., 2., 1.]));
        assert_eq!(data.mechanics.headed_goals, [1, 0]);
        let goal = data.events.iter().find(|x| x.kind == "goal").unwrap();
        assert_eq!(goal.points, Some(2));
        // Laid off to a teammate instead.
        let e = dropping(Act::Pass, 10);
        assert!(e.sim.ball().linvel().dot(d) < 0.);
    }

    #[test]
    fn a_kick_after_a_header_makes_it_an_ordinary_goal() {
        let mut e = dropping(Act::Shot, 0);
        let Sim { m, world, id, .. } = &mut e.sim;
        let plan = Plan {
            kind: "shot",
            target: m.field.dir(0) * m.field.z,
            receiver: None,
        };
        let ball = &mut world.bodies[*id];
        m.kick(ball, 9, plan);
        assert_eq!(m.headed, None);
        // Whatever the aim, this one goes in.
        let d = m.field.dir(0);
        ball.set_translation(d * (m.field.z - 1.) + UP, true);
        ball.set_linvel(d * 20., true);
        for _ in 0..30 {
            e.step(&[Some(Command::default()); 2 * TEAM]);
        }
        assert_eq!(e.sim.m.data.score, [1, 0]);
        assert_eq!(e.sim.m.data.mechanics.headed_goals, [0, 0]);
    }

    #[test]
    fn corner_practice_gives_both_teams_corners_and_nothing_else() {
        let mut e = Env::new(options(150, 3), Start::Corner, false).unwrap();
        let mut taken = [1., 0.];
        while !e.done() {
            // The orders start with the ball in the air or just played.
            let m = &e.sim.m;
            assert!(
                m.served.is_some_and(|(_, t)| m.tick - t <= DRILL + PERIOD),
                "{} {:?} {:?}",
                m.tick,
                m.served,
                m.data.events
            );
            for (n, s) in taken.iter_mut().zip(e.step(&NOBODY)) {
                *n += s[11];
            }
        }
        assert!(
            taken[0] >= 4. && (taken[0] - taken[1]).abs() <= 1.,
            "{taken:?}"
        );
        let end = e.finish().outcome;
        let kinds = ["kickoff", "goal_kick", "throw", "penalty", "free_kick"];
        let others = end.events.iter().filter(|x| kinds.contains(&x.kind));
        assert!(others.count() <= 1, "{:?}", end.events);
    }

    #[test]
    fn solo_practice_leaves_one_player_alone_with_the_keeper() {
        for (level, team) in [(1, 0), (2, 0), (1, 1), (2, 1)] {
            let mut e = Env::new(
                options(120, 5),
                if team == 0 {
                    Start::Solo(level)
                } else {
                    Start::Guard(level)
                },
                false,
            )
            .unwrap();
            let (mut tries, mut signalled) = (0, 1.);
            while !e.done() {
                let m = &e.sim.m;
                if e.tries != tries {
                    tries = e.tries;
                    let owner = m.owner.unwrap();
                    let keeper = (1 - team) * TEAM;
                    assert!((1..TEAM).contains(&(owner - team * TEAM)));
                    let ball = flat(e.sim.ball().translation());
                    let gap = |i: usize| m.players[i].pos.distance(ball);
                    let others = (0..2 * TEAM).filter(|&i| i != owner && i != keeper);
                    assert!(gap(owner) < 1. && gap(keeper) < 35.);
                    assert!(others.map(gap).all(|x| x > 64.));
                }
                assert!(m.tick - e.since <= SOLO + PERIOD);
                signalled += e.step(&NOBODY)[0][11];
            }
            assert!(tries >= 8, "{tries}");
            assert!(
                e.sim.m.data.shots[team] * 2 > tries,
                "{:?}",
                e.sim.m.data.shots
            );
            // The one at halftime is taken again.
            assert_eq!((e.runs, signalled), (tries - 1, e.runs as f32));
            assert_eq!(e.sim.m.data.shots[1 - team], 0);
        }
    }

    #[test]
    fn a_pair_meets_one_defender_and_the_keeper() {
        for team in 0..2 {
            let start = [Start::Solo(3), Start::Guard(3)][team];
            let mut e = Env::new(options(120, 5), start, false).unwrap();
            let mut tries = 0;
            while !e.done() {
                if e.tries != tries {
                    tries = e.tries;
                    let m = &e.sim.m;
                    let f = m.field;
                    let owner = m.owner.unwrap();
                    let ball = flat(e.sim.ball().translation());
                    let near = |t: usize| {
                        f.ids(t)
                            .filter(|&i| m.players[i].pos.distance(ball) < 40.)
                            .collect::<Vec<_>>()
                    };
                    let (us, them) = (near(team), near(1 - team));
                    assert_eq!((us.len(), them.len()), (2, 2), "{us:?} {them:?}");
                    assert!(us.contains(&owner) && them.contains(&((1 - team) * TEAM)));
                    let mate = us.into_iter().find(|&i| i != owner).unwrap();
                    let off = f.offside(team, ball, &m.players);
                    assert_eq!(off & (1 << mate), 0, "offside at the start");
                    let mut mask = vec![0.; MASK];
                    e.mask(team, owner % TEAM, &mut mask);
                    let to = &mask[Act::ALL.len()..Act::ALL.len() + TEAM];
                    assert_eq!((to[mate % TEAM], to.iter().sum::<f32>()), (1., 1.));
                }
                e.step(&NOBODY);
            }
            assert!(tries >= 8, "{tries}");
        }
    }

    #[test]
    fn a_feed_reaches_the_teammate() {
        for level in [4, 5] {
            let mut e = Env::new(options(120, 5), Start::Solo(level), false).unwrap();
            let (mut tries, mut got, mut mate) = (0, 0, None);
            while !e.done() {
                if e.tries != tries {
                    tries = e.tries;
                    assert_eq!(e.sim.m.owner, None);
                    mate = e.sim.m.pending;
                    assert!(mate.is_some_and(|i| i < TEAM && i != e.sim.m.last));
                }
                e.step(&NOBODY);
                if e.tries == tries && mate.is_some() && e.sim.m.owner == mate {
                    got += 1;
                    mate = None;
                }
            }
            assert!(tries >= 8 && got * 4 > tries * 3, "{got} of {tries}");
        }
    }

    #[test]
    fn a_foul_on_a_lone_runner_gives_a_penalty_and_no_card_lasts() {
        for team in 0..2 {
            let start = [Start::Solo(2), Start::Guard(2)][team];
            let mut e = Env::new(options(60, 3), start, false).unwrap();
            let (runner, keeper) = (e.sim.m.owner.unwrap(), (1 - team) * TEAM);
            // Outside the box: a sending-off, which alone would cost nothing.
            let m = &mut e.sim.m;
            m.notes.due.push((keeper, referee::Card::Red));
            m.victim = Some(runner);
            let call = Restart::new("free_kick", team, m.players[runner].pos);
            m.stop(call, &mut e.sim.world.bodies[e.sim.id]);
            e.tick();
            let tries = e.tries;
            e.step(&NOBODY);
            // The ball has just left the spot, and it is still the same try.
            assert_eq!(e.tries, tries);
            let m = &e.sim.m;
            assert!(m.routine.as_ref().is_some_and(|r| r.kind == "penalty"));
            assert_eq!(
                (m.data.mechanics.reds[1 - team], m.field.lost(1 - team)),
                (1, 1)
            );
            while e.tries == tries {
                e.step(&NOBODY);
            }
            assert_eq!([0, 1].map(|t| e.sim.m.field.lost(t)), [0, 0]);
        }
    }

    #[test]
    fn header_practice_brings_the_ball_to_somebody_in_front_of_goal() {
        for level in 1..=4 {
            let mut e = Env::new(options(60, 5), Start::Header(level), false).unwrap();
            let mut met = 0;
            let mut tries = 0;
            while !e.done() {
                if e.tries != tries {
                    tries = e.tries;
                    let m = &e.sim.m;
                    let d = m.field.dir(0);
                    let near = |team: usize| {
                        let deep = |&i: &usize| m.players[i].pos.dot(d) > m.field.z - 14.;
                        let x = |&i: &usize| m.players[i].pos.x.abs() < 12.;
                        m.field.ids(team).filter(|i| deep(i) && x(i)).count()
                    };
                    let red = [0, 1, 2, 4][usize::from(level) - 1];
                    assert_eq!((near(0), near(1)), (if level == 4 { 3 } else { 1 }, red));
                }
                e.step(&NOBODY);
                let hits = &e.sim.m.data.contacts;
                met = hits.iter().filter(|c| c.part == "head").count();
            }
            assert!(tries >= 15, "{tries}");
            assert_eq!(e.sim.m.data.shots, [0, 0], "feet may not shoot");
            // The one at halftime is taken again.
            assert_eq!(e.sim.m.data.mechanics.deliveries[0], e.tries - 1);
            assert!(met * 4 >= tries as usize, "level {level}: {met} of {tries}");
        }
    }

    #[test]
    fn players_jump_when_told_to_and_only_then() {
        for jump in Jump::ALL {
            let mut e = Env::new(options(60, 5), Start::Header(1), false).unwrap();
            let c = Command {
                jump,
                ..Command::default()
            };
            let mut off = 0;
            let mut allowed = false;
            for _ in 0..200 {
                let mut mask = [0.; MASK];
                let ready = std::array::from_fn::<_, TEAM, _>(|k| {
                    e.mask(0, k, &mut mask);
                    assert_eq!((mask[18], mask[21]), (1., 1.));
                    mask[20] == 1.
                });
                allowed |= ready.contains(&true);
                let tries = e.tries;
                e.step(&[Some(c); 2 * TEAM]);
                if e.tries != tries || e.done() {
                    continue;
                }
                for (k, ready) in ready.into_iter().enumerate() {
                    let up = e.sim.m.jump[k].is_some();
                    off += u32::from(up);
                    match jump {
                        Jump::Reflex => {}
                        Jump::Stay => assert!(!up),
                        Jump::Now => assert!(up || !ready),
                    }
                }
            }
            assert!(allowed);
            assert_eq!(off > 0, jump != Jump::Stay);
        }
    }

    #[test]
    fn players_see_where_a_cross_comes_down() {
        for seed in 1..=5 {
            let mut e = Env::new(options(60, seed), Start::Header(1), false).unwrap();
            let v = view(&e, 0, 4);
            let r = e.sim.m.players[4].pos;
            let s = e.sim.m.field.dir(0).z;
            let at = r + V::new(v[OBS - 5], 0., v[OBS - 4]) * 30. * s;
            let ticks = (v[OBS - 1] * HZ as f32).round() as u32;
            assert!((60..300).contains(&ticks), "{ticks}");
            // Nobody gets in the way.
            for r in &mut e.sim.m.players {
                r.pos.x = -30.;
            }
            for _ in 0..ticks {
                e.tick();
            }
            let p = e.sim.ball().translation();
            assert!((p.y - HEAD).abs() < 0.1, "{p}");
            assert!(flat(p).distance(at) < 0.2, "{p} {at}");
        }
        let e = Env::new(options(60, 1), Start::Open, false).unwrap();
        assert_eq!(view(&e, 0, 4)[OBS - 5..], [0.; 5]);
    }

    #[test]
    fn headers_are_as_hard_as_ordered() {
        // Average speed of the ball after headers of the same crosses.
        let speed = |power| {
            let mut e = Env::new(options(120, 5), Start::Header(1), false).unwrap();
            let c = Command {
                power,
                act: Act::Shot,
                ..Command::default()
            };
            while !e.done() {
                e.step(&[Some(c); 2 * TEAM]);
            }
            let hits = &e.sim.m.data.contacts;
            let out: Vec<_> = hits
                .iter()
                .filter(|c| c.action == "header")
                .map(|c| V::from_array(c.after).length())
                .collect();
            assert!(out.len() >= 5, "{}", out.len());
            out.iter().sum::<f32>() / out.len() as f32
        };
        let [usual, soft, firm, hard] = Power::ALL.map(speed);
        assert!(
            soft + 1.5 < firm && firm + 1.5 < hard,
            "{soft} {firm} {hard}"
        );
        assert!(hard < 24., "{hard}");
        assert_eq!(usual, hard);
    }
}
