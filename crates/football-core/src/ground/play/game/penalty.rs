//! Penalties as a duel of two choices: where the ball goes, and what the
//! keeper does about it. Both can be learned; see `training/penalties.py`.
use super::*;
use serde::Deserialize;
use setpiece::Job;
use skills::chance;

/// A shot, seen by the taker: `x` to the right of the middle of the goal.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    pub x: f32,
    pub y: f32,
    /// Seconds from the spot to the line.
    pub time: f32,
    /// Watch the keeper and take the other side if they go early. Less exact.
    pub look: bool,
    /// Side the run-up points to: 1 right, -1 left, 0 straight at the ball.
    pub run: i8,
}
/// What the keeper does, `x` as for the shot.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dive {
    pub x: f32,
    /// Ticks before the kick at which the keeper sets off.
    pub lead: u32,
    /// Go no further than `x` until the flight of the ball can be seen.
    pub wait: bool,
}
/// Learned choices and how often to make them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Book {
    pub shots: Vec<(Shot, f32)>,
    /// By the run-up the keeper sees: to the left, straight, to the right.
    pub dives: [Vec<(Dive, f32)>; 3],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Wide,
    Saved,
    Goal,
}
/// Ticks and metres of a run-up, and its angle to the pitch.
pub(super) const RUN: u32 = 144;
const FAR: f32 = 3.5;
const ANGLE: f32 = 0.5;
/// Hips behind the ball when it is struck.
const REACH: f32 = 0.32;
/// Last moment at which the taker can change sides.
const LATE: u32 = 14;
/// Ticks a keeper needs to see where a penalty goes.
const SEEN: u32 = 24;
/// How far a keeper has to be off the middle to give the side away.
const SHOWN: f32 = 0.15;

impl Shot {
    pub fn valid(&self) -> bool {
        (-1..=1).contains(&self.run)
            && self.x.abs() <= 3.6
            && (0.12..=2.4).contains(&self.y)
            && (0.38..=0.9).contains(&self.time)
    }
    /// Aiming error compared with an ordinary kick: hard shots and late
    /// decisions cost precision.
    pub(super) fn risk(&self) -> f32 {
        // Across the run is harder than along it. A straight run gives nothing
        // away, but leaves the hips no room to swing.
        let across = (f32::from(self.run) * ANGLE - (self.x / 11.).atan()).abs();
        let awkward = (across - 0.3).max(0.) * 1.8 + if self.run == 0 { 0.4 } else { 0. };
        (0.55 / self.time).powi(3) - 0.4 + if self.look { 0.5 } else { 0. } + awkward
    }
}
impl Dive {
    pub fn valid(&self) -> bool {
        self.x.abs() <= 3. && self.lead <= 60
    }
}
fn draw<T: Copy>(from: &[(T, f32)], roll: f32) -> Option<T> {
    let mut left = roll * from.iter().map(|x| x.1).sum::<f32>();
    for (x, w) in from {
        left -= w;
        if left < 0. {
            return Some(*x);
        }
    }
    from.last().map(|x| x.0)
}
impl Book {
    /// Refuses shots, dives and weights that cannot be.
    pub fn checked(self) -> Result<Self, &'static str> {
        let fine = |w: f32| w.is_finite() && w > 0.;
        if self.shots.is_empty()
            || self.dives.iter().any(Vec::is_empty)
            || !self.shots.iter().all(|(s, w)| s.valid() && fine(*w))
            || !self
                .dives
                .iter()
                .flatten()
                .all(|(d, w)| d.valid() && fine(*w))
        {
            return Err("penalty book: impossible shot, dive or weight");
        }
        Ok(self)
    }
    /// The unlearned habits: a guess to either side, now and then the middle.
    fn habit_shot(tick: u32, taker: usize) -> Shot {
        let x = match chance(tick, taker, 13) {
            r if r < 0.45 => -2.95,
            r if r < 0.9 => 2.95,
            _ => 0.2,
        };
        Shot {
            x,
            y: 0.35 + 1.3 * chance(tick, taker, 14),
            time: 0.45 + 0.08 * chance(tick, taker, 15),
            look: false,
            // Everybody has a favourite foot.
            run: 1,
        }
    }
    fn habit_dive(tick: u32, taker: usize) -> Dive {
        let guess = match chance(tick, taker, 16) {
            r if r < 0.44 => -1.,
            r if r < 0.88 => 1.,
            _ => 0.,
        };
        Dive {
            x: 2.6 * guess,
            lead: 12,
            wait: false,
        }
    }
}
impl Match {
    pub(super) fn penalty(&self, s: Restart) -> Routine {
        let taker = self.kicker.unwrap_or_else(|| self.specialist(s.team));
        // Another seed, other choices at the same moment.
        let t = self.tick.wrapping_add(self.noise.seed.wrapping_mul(7919));
        let learned = |team: usize| self.books[team].as_ref();
        let shot = learned(s.team)
            .and_then(|b| draw(&b.shots, chance(t, taker, 17)))
            .unwrap_or_else(|| Book::habit_shot(t, taker));
        let dive = learned(1 - s.team)
            .and_then(|b| draw(&b.dives[(shot.run + 1) as usize], chance(t, taker, 18)))
            .unwrap_or_else(|| Book::habit_dive(t, taker));
        self.spot_kick(s, taker, shot, dive)
    }
    fn spot_kick(&self, s: Restart, taker: usize, shot: Shot, dive: Dive) -> Routine {
        let f = self.field;
        let d = f.dir(s.team);
        let line = d * (f.z - 0.3);
        let right = V::X * d.z;
        let (across, along) = (f32::from(shot.run) * ANGLE).sin_cos();
        let mut routine = Routine {
            kind: "penalty",
            team: s.team,
            taker,
            jobs: vec![Job {
                player: (1 - s.team) * f.n,
                role: "keeper",
                start: line,
                goal: line - d * 0.3 + right * dive.x,
                mark: None,
            }],
            plan: Plan {
                kind: "shot",
                target: d * f.z,
                receiver: None,
            },
            serve: None,
            height: 0.,
            lead: dive.lead,
            kicked: None,
            shot: Some(shot),
            run: Some(d * along + right * across),
            seen: dive.wait.then_some(SEEN),
        };
        routine.aim(s.spot, d * f.z, shot);
        routine
    }
}
impl Routine {
    fn aim(&mut self, spot: V, goal: V, shot: Shot) {
        let target = goal + V::X * goal.z.signum() * shot.x;
        self.plan.target = target;
        let v = setpiece::launch(spot, target + UP * shot.y, shot.time, V::ZERO);
        self.serve = Some((v, V::ZERO));
    }
    /// A taker who is watching puts it where the keeper is not going.
    pub(super) fn watch(&mut self, left: u32, keeper: V, spot: V, goal: V) {
        if left != LATE {
            return;
        }
        let Some(shot) = self.shot.filter(|s| s.look) else {
            return;
        };
        let gone = keeper.x * goal.z.signum();
        if gone.abs() > SHOWN {
            let shot = Shot {
                x: -gone.signum() * shot.x.abs(),
                ..shot
            };
            self.aim(spot, goal, shot);
            self.shot = Some(shot);
        }
    }
    /// Where the taker is on the way to the ball, with `left` ticks to go.
    pub(super) fn approach(&self, spot: V, left: u32) -> Option<V> {
        let u = 1. - left as f32 / RUN as f32;
        // Quick steps at first, still at pace when the ball is struck.
        let done = if u > 0. {
            u * u * (1.63 - 0.63 * u)
        } else {
            0.
        };
        Some(flat(spot) - self.run? * (REACH + FAR * (1. - done)))
    }
}
/// One penalty by itself. `None` leaves a side to its habits.
pub fn duel(shot: Option<Shot>, dive: Option<Dive>, seed: u32) -> Ending {
    let mut m = Match::new(Options {
        size: 11,
        blue: Style::Balanced,
        red: Style::Balanced,
        seed: seed.max(1),
        ..Options::default()
    });
    let f = m.field;
    let (mut world, id) = setup_pitch(Cross::default(), Some(f.z));
    let call = Restart::new("penalty", 0, f.dir(0) * (f.z - 11.));
    m.tick = 1000 + seed % 100_000 * 37;
    m.restart(call, &mut world.bodies[id]);
    let taker = m.last;
    m.routine = Some(m.spot_kick(
        call,
        taker,
        shot.unwrap_or_else(|| Book::habit_shot(m.tick, taker)),
        dive.unwrap_or_else(|| Book::habit_dive(m.tick, taker)),
    ));
    for left in (1..=RUN + 6).rev() {
        m.stir(left);
        m.tick += 1;
    }
    let mut old: Vec<_> = (0..2 * f.n).map(|i| m.pose(i)).collect();
    let plan = m.routine.as_ref().expect("set above").plan;
    m.control = Some(0);
    m.kick(&mut world.bodies[id], taker, plan);
    for _ in 0..5 * HZ / 2 {
        m.tick += 1;
        match m.live(&mut world, id, &mut old) {
            Some(r) if r.kind == "goal" && r.team == 1 => return Ending::Goal,
            Some(_) => break,
            None if m.held => break,
            None => {}
        }
    }
    if m.data.saves[1] > 0 {
        Ending::Saved
    } else {
        Ending::Wide
    }
}
/// Penalties in turn at the same goal, with a replay: `rounds` each, whatever
/// the score.
pub fn shootout(books: [Option<Book>; 2], rounds: u32, seed: u32) -> Result<Game, &'static str> {
    if !(1..=15).contains(&rounds) {
        return Err("a shootout has 1 to 15 rounds");
    }
    let mut sim = Sim::new(Options {
        size: 11,
        seconds: 600,
        blue: Style::Balanced,
        red: Style::Balanced,
        seed,
        ..Options::default()
    })?;
    sim.m.books = books;
    let mut frames = Vec::new();
    sim.shootout(rounds, false, Some(&mut frames));
    Ok(sim.finish(frames))
}
/// Whether the side that is behind can no longer catch up. `taken` counts the
/// penalties so far, by turns.
pub(super) fn decided(score: [u32; 2], taken: u32, rounds: u32) -> bool {
    if taken >= 2 * rounds {
        return taken.is_multiple_of(2) && score[0] != score[1];
    }
    let left = [rounds - taken.div_ceil(2), rounds - taken / 2];
    score[0] > score[1] + left[1] || score[1] > score[0] + left[0]
}
impl Sim {
    /// Penalties by turns until one side has won, or a fixed number of them.
    /// They count for the result only, not for shots, saves or goals.
    pub(super) fn shootout(
        &mut self,
        rounds: u32,
        settle: bool,
        mut frames: Option<&mut Vec<Sample>>,
    ) {
        let m = &mut self.m;
        m.decider = true;
        let kept = (
            m.data.shots,
            m.data.saves,
            m.data.mechanics.penalties_scored,
        );
        m.finish_hold();
        m.owner = None;
        m.late = None;
        m.dead = None;
        m.log("shootout", 0, None, None, V::ZERO);
        // The best strikers first, everybody once before anybody again.
        let order = [0, 1].map(|team| {
            let mut all: Vec<_> = m.field.ids(team).skip(1).collect();
            all.sort_by(|&a, &b| m.skills[b].guile.total_cmp(&m.skills[a].guile));
            all
        });
        let mut k = 0;
        while if settle {
            !decided(self.m.data.shootout, k, rounds) && k < 100
        } else {
            k < 2 * rounds
        } {
            let team = (k % 2) as usize;
            let turn = (k / 2) as usize;
            self.m.kicker = settle.then(|| order[team][turn % order[team].len()]);
            self.m.field.half = team as u8;
            let spot = self.m.field.dir(team) * (self.m.field.z - 11.);
            self.m.halt = None;
            self.next = Some(Restart::new("penalty", team, spot));
            // Placing the ball, the kick, and a moment to see what came of it.
            let last = self.tick + 420 + 5 * HZ / 2;
            while self.tick < last {
                self.advance();
                // The ball is dead: everybody waits for the next penalty.
                if let Some(over) = self.next.take() {
                    self.m.stop(over, &mut self.world.bodies[self.id]);
                }
                if let Some(h) = &mut self.m.halt {
                    h.until = u32::MAX;
                }
                if self.m.tick.is_multiple_of(4)
                    && let Some(frames) = &mut frames
                {
                    frames.push(self.sample());
                }
            }
            k += 1;
        }
        self.m.kicker = None;
        let data = &mut self.m.data;
        (data.shots, data.saves, data.mechanics.penalties_scored) = kept;
        self.next = None;
        if let Some(frames) = frames {
            // Replays end with a frame on the last second.
            while !self.tick.is_multiple_of(HZ) {
                self.advance();
                if self.m.tick.is_multiple_of(4) {
                    frames.push(self.sample());
                }
            }
            self.c.seconds = self.tick / HZ;
            self.advance();
            frames.push(self.sample());
        }
    }
}
