//! Contested crosses (A188 to A191). Both sides estimate who can reach the
//! falling ball first from what can be seen: its flight, and the positions
//! and velocities of the players. Nobody reads the plan of an opponent.
//!
//! Everything here ends in a run or a decision to jump. Grip, momentum,
//! collisions and the swept head still decide what happens to the ball.
use super::*;

/// The runner weighs arrival times and the open line to goal.
pub(in super::super) const FORECAST: u16 = 1;
/// A step away from the space before attacking it.
pub(in super::super) const RUNS: u16 = 2;
/// Stand between the marker and the contact.
pub(in super::super) const BODY: u16 = 4;
/// Look again on the last planted step and stay down if it is hopeless.
pub(in super::super) const TAKEOFF: u16 = 8;
/// Defenders read the runner as well as the ball.
pub(in super::super) const DEFEND: u16 = 16;
/// The runner also expects the goalkeeper to come for the ball.
pub(in super::super) const KEEPER: u16 = 32;
/// The second defender takes the next runner instead of plain cover.
pub(in super::super) const SHARE: u16 = 64;
/// The trunk swings towards the target of a header, not only straight ahead.
pub(in super::super) const TRUNK: u16 = 128;
/// Stand beside the flight of a ball that already runs towards goal, so
/// that the brow meets the side that turns it there.
pub(in super::super) const ANGLE: u16 = 256;
/// Choose the place in the goal for a header at goal in open play.
pub(in super::super) const PLACE: u16 = 512;
/// Lay a cross off to a teammate who is better placed to score.
pub(in super::super) const RELAY: u16 = 1024;
/// The own keeper covers a cross that nobody meets (A198).
pub(in super::super) const GUARD: u16 = 2048;
/// Other ways to defend a cross, to practise against (A198). They change
/// where players go and what the hands try, never what a contact does.
/// The own keeper never leaves the line for a cross.
pub(in super::super) const LINE: u16 = 4096;
/// The own keeper also comes for crosses further out and into a crowd.
pub(in super::super) const BOLD: u16 = 8192;
/// The own keeper fists a high cross instead of holding it.
pub(in super::super) const FISTS: u16 = 16384;
/// Markers stand on the ball side of their runner, in the way of the cross.
pub(in super::super) const LANE: u16 = 32768;
/// What a team may change for a single cross against it.
pub(in super::super) const STANCE: u16 = DEFEND | SHARE | GUARD | LINE | BOLD | FISTS | LANE;
/// The parts that held up in paired tests. Runs, shared marking and the
/// trunk swing showed no reliable gain. Placement scores beyond the balance
/// of a match (A194).
pub const AERIAL_AI: u16 = FORECAST | BODY | TAKEOFF | DEFEND | KEEPER | ANGLE;
/// Everything that helps. The other ways to defend are not part of it.
pub const AERIAL_AI_ALL: u16 = AERIAL_AI | RUNS | SHARE | TRUNK | PLACE | RELAY | GUARD;

/// Costs are in seconds of delay. Tuned on seeds from 8000000 only.
const DELAY: f32 = 1.5;
const BLOCKED: f32 = 3.;
const BEATEN: f32 = 3.;
/// Reaching the ball after the keeper could.
const CLAIMED: f32 = 3.;
/// A body this far from the line to goal no longer closes it (m).
const CLEAR: f32 = 0.8;
/// How far behind the runner a defender still goes for the ball (s).
const LATE: f32 = 0.10;
/// Distance at which a beaten defender closes the shot (m).
const SCREEN: f32 = 0.55;
/// Lean towards the marker while waiting for the ball (m).
const SHIELD: f32 = 0.6;

/// Gain needed to give up the present plan while running, and after having
/// done so `TURNS` times. Then only a plan out of reach is replaced.
const SETTLED: f32 = 0.5;
const COMMITTED: f32 = 20.;
const TURNS: u8 = 2;

/// Ball centres above the brow that a planned header may meet.
fn in_reach(error: f32) -> bool {
    (-0.10..=0.13).contains(&error)
}

/// Largest angle between the incoming ball and the planned surface normal,
/// as a cosine. Beyond it a small error of the run misses the ball.
const GRAZE: f32 = 0.78;

/// Facing and place of the brow for a header that leaves along `wish`: the
/// surface normal comes from the same impulse as the contact itself.
/// `rel` is the velocity of the ball seen by a runner moving at `drift`.
fn glancing_approach(r: Runner, rel: V, drift: V, wish: V) -> (V, V) {
    let wish = wish.normalize_or(r.face);
    let incoming = -rel.normalize_or(-wish);
    let mut n = (wish * 11. - rel).normalize_or(incoming);
    for _ in 0..12 {
        let out = rel + drift + header::impulse(rel - n * 2.5, n) / MASS;
        n = (n + (wish - out.normalize_or(wish)) * 0.5).normalize_or(n);
    }
    let along = n.dot(incoming);
    if along < GRAZE {
        let across = (n - incoming * along).normalize_or_zero();
        n = incoming * GRAZE + across * (1. - GRAZE * GRAZE).sqrt();
    }
    let side = flat(n).normalize_or(flat(incoming).normalize_or(r.face));
    let face = if r.face.dot(side) < -0.65 {
        r.face.lerp(-side, 0.48).normalize_or(r.face)
    } else {
        side
    };
    (face, flat(n) * 0.20 + face * 0.11)
}

/// What a body can do about a ball in the air.
struct Reach {
    brow: f32,
    lift: f32,
    max: f32,
    accel: f32,
}
impl Reach {
    /// Share of the available acceleration needed to be at `hip` in `time`,
    /// the last `coast` seconds of it without steering.
    fn effort(&self, r: Runner, hip: V, time: f32, coast: f32) -> Option<f32> {
        let runway = time - coast;
        if runway <= 0.05 || hip.distance(r.pos) > self.max * time {
            return None;
        }
        let change = (hip - r.pos - r.vel * time).length();
        Some(change / (self.accel * runway * (time - 0.5 * runway)))
    }
}

/// Where an opponent is likely to be, and when they could play the ball.
struct Rival {
    player: usize,
    from: V,
    to: V,
    time: f32,
    first: Option<f32>,
}
impl Rival {
    fn at(&self, t: f32) -> V {
        self.from.lerp(self.to, (t / self.time).min(1.))
    }
}

/// Where a defender goes for a cross, when, and whether they jump.
#[derive(Clone, Copy)]
pub(in super::super) struct Duty {
    pub target: V,
    /// The ball at the contact, on the ground plane.
    pub ball: V,
    pub meet: f32,
    pub leap: bool,
    pub wins: bool,
    pub cost: f32,
}

/// One look at the flight, kept when it changes the plan.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Read {
    pub tick: u32,
    pub meet: u32,
    pub choice: Choice,
    /// Hip position wanted at the contact.
    pub spot: [f32; 3],
    /// Opponent expected first at the ball, and the tick they could be there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rival: Option<(usize, u32)>,
    /// Distance to the nearest opponent now.
    pub separation: f32,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct FirstTouch {
    pub tick: u32,
    pub player: usize,
    pub action: &'static str,
    /// Hip of the intended receiver to the planned spot.
    pub error_m: f32,
    /// After the planned contact if positive.
    pub late_ticks: i32,
}
/// The story of one cross, for replays and audits only.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Service {
    pub tick: u32,
    pub receiver: usize,
    pub reads: Vec<Read>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jump: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landing: Option<u32>,
    /// Stayed down on the last step because the ball was out of reach.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aborted: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<FirstTouch>,
}
impl Service {
    pub(in super::super) fn shift(&mut self, by: u32) {
        self.tick -= by;
        for r in &mut self.reads {
            r.tick -= by;
            r.meet -= by;
            if let Some(x) = &mut r.rival {
                x.1 -= by;
            }
        }
        for t in [&mut self.jump, &mut self.landing, &mut self.aborted]
            .into_iter()
            .flatten()
        {
            *t -= by;
        }
        if let Some(x) = &mut self.first {
            x.tick -= by;
        }
    }
}

impl Match {
    pub(in super::super) fn aerial(&self, team: usize, part: u16) -> bool {
        self.aerial_ai[team] & part != 0
    }

    fn reach_of(&self, i: usize) -> Reach {
        let r = self.players[i];
        let cap = self.data.fitness[i].capacity();
        let rise = 3.03 * cap * (0.85 + 0.15 * r.balance);
        Reach {
            brow: 1.60 - 0.09 * (1. - r.balance),
            lift: (rise * 0.30 - 4.905 * 0.30 * 0.30).max(0.),
            max: 7.35 * cap * self.skills[i].pace,
            accel: 10.5 * cap,
        }
    }

    /// The falling part of the flight that a head can meet, as (time, ball).
    pub(in super::super) fn descent(&self, mut p: V, mut v: V, mut w: V) -> Vec<(f32, V)> {
        let f = self.field;
        let mut arc = Vec::new();
        for ticks in 1..=3 * HZ {
            // Same drag, spin decay and gravity as setpiece::drop_point.
            v += (flight::acceleration(v, w) - UP * 9.81) * DT;
            w *= 1. / (1. + 0.18 * DT);
            p += v * DT;
            if v.y >= 0. || p.y > 2.4 {
                continue;
            }
            if p.y < 1.40 {
                break;
            }
            if p.x.abs() <= f.x && p.z.abs() <= f.z {
                arc.push((ticks as f32 * DT, p));
            }
        }
        arc
    }

    /// The contact an opponent seems to be running to: the point of the arc
    /// that asks for the smallest change of their present velocity.
    pub(in super::super) fn read_run(&self, i: usize, arc: &[(f32, V)]) -> Option<(f32, V)> {
        let r = self.players[i];
        let accel = 10.5 * self.data.fitness[i].capacity();
        arc.iter()
            .filter(|(_, p)| p.y < 2.24)
            .map(|&(t, p)| (((flat(p) - r.pos) / t.max(0.1) - r.vel).length(), t, p))
            .filter(|&(need, t, _)| need < accel * t + 0.8)
            .min_by(|a, b| (a.0 + 0.6 * a.1).total_cmp(&(b.0 + 0.6 * b.1)))
            .map(|(_, t, p)| (t, p))
    }

    /// The earliest contact within reach of a player, as (time, ball).
    pub(in super::super) fn first_header(&self, i: usize, arc: &[(f32, V)]) -> Option<(f32, V)> {
        let duty = self.defend_cross(i, arc, None)?;
        arc.iter().copied().find(|a| a.0 >= duty.meet)
    }

    /// Head the ball clear before the runner if possible, else close the shot.
    pub(in super::super) fn defend_cross(
        &self,
        i: usize,
        arc: &[(f32, V)],
        threat: Option<(f32, V)>,
    ) -> Option<Duty> {
        let f = self.field;
        let r = self.players[i];
        let out = f.dir(i / f.n);
        let own = out * -f.z;
        let body = self.reach_of(i);
        let body = Reach {
            accel: body.accel * (0.75 + 0.25 * r.balance),
            ..body
        };
        let source = self.sight.0;
        let late = if self.box_guard[i / f.n].read == defence::Reading::Strict {
            0.
        } else {
            LATE
        };
        let mut best: Option<Duty> = None;
        for &(time, p) in arc {
            if threat.is_some_and(|(t, _)| time > t + late) {
                break;
            }
            for (leap, height, coast) in
                [(true, body.brow + body.lift, 0.30), (false, body.brow, 0.)]
            {
                if !in_reach(p.y - height) {
                    continue;
                }
                let clear = (flat(p) - own).normalize_or(out);
                let incoming = flat(source - p).normalize_or(clear);
                let target = flat(p) - (incoming + clear).normalize_or(clear) * 0.27;
                let Some(effort) = body.effort(r, target, time, coast).filter(|&e| e <= 1.) else {
                    continue;
                };
                let cost = time + 0.3 * effort * effort;
                if best.is_none_or(|b| cost < b.cost) {
                    best = Some(Duty {
                        target,
                        ball: flat(p),
                        meet: time,
                        leap,
                        wins: true,
                        cost,
                    });
                }
            }
        }
        if best.is_some() {
            return best;
        }
        let (time, p) = threat?;
        let target = flat(p) + (own - flat(p)).normalize_or(-out) * SCREEN;
        let leap = p.y > body.brow + 0.26;
        let effort = body.effort(r, target, time, if leap { 0.30 } else { 0. })?;
        (effort < 1.6).then_some(Duty {
            target,
            ball: flat(p),
            meet: time,
            leap,
            wins: false,
            cost: 2. + time + effort,
        })
    }

    /// Earliest time the goalkeeper of `team` could take the ball at full
    /// stretch, from the keeper's present position and velocity.
    fn keeper_first(&self, team: usize, p: V, v: V, w: V) -> Option<f32> {
        let f = self.field;
        let i = team * f.n;
        let r = self.players[i];
        let d = f.dir(team);
        if f.gone(i) || self.tick < self.recovery[i] || self.tick < self.keepers[team].recover {
            return None;
        }
        let cap = self.data.fitness[i].capacity();
        let body = Reach {
            brow: 0.,
            lift: 0.,
            max: 5.8 * cap * self.skills[i].pace,
            accel: 10.5 * cap,
        };
        self.descent(p, v, w)
            .into_iter()
            .filter(|(_, p)| p.y <= 1.86 + 0.46 * cap * cap)
            .find(|&(t, p)| {
                let at = flat(p);
                (0.72..=10.).contains(&(f.z + at.dot(d)))
                    && at.x.abs() <= 9.5
                    && body
                        .effort(r, at - d * 0.27, t, 0.28)
                        .is_some_and(|e| e <= 1.)
            })
            .map(|(t, _)| t)
    }

    fn rivals(&self, i: usize, p: V, v: V, w: V) -> Vec<Rival> {
        let f = self.field;
        let arc = self.descent(p, v, w);
        let Some(&(_, q)) = arc.first() else {
            return Vec::new();
        };
        f.ids(1 - i / f.n)
            .skip(1)
            .filter(|&j| {
                !f.gone(j)
                    && self.tick >= self.recovery[j]
                    && self.players[j].pos.distance(flat(q)) < 9.
            })
            .map(|j| {
                let r = self.players[j];
                match self.defend_cross(j, &arc, None) {
                    Some(duty) => Rival {
                        player: j,
                        from: r.pos,
                        to: duty.target,
                        time: duty.meet,
                        first: Some(duty.meet),
                    },
                    None => Rival {
                        player: j,
                        from: r.pos,
                        to: r.pos + r.vel * 0.4,
                        time: 0.4,
                        first: None,
                    },
                }
            })
            .collect()
    }

    /// Choose the contact by effort, by the race to it and by whether an
    /// opponent will stand in the line from there to goal.
    pub(super) fn contest_cross(&self, i: usize, p: V, v: V, w: V) -> Option<Approach> {
        let r = self.players[i];
        let f = self.field;
        let d = f.dir(i / f.n);
        let rivals = self.rivals(i, p, v, w);
        let earliest = rivals
            .iter()
            .filter_map(|m| m.first)
            .fold(f32::INFINITY, f32::min);
        let keeper = self.players[(1 - i / f.n) * f.n].pos;
        let claim = self
            .aerial(i / f.n, KEEPER)
            .then(|| self.keeper_first(1 - i / f.n, p, v, w))
            .flatten();
        let body = self.reach_of(i);
        let present = self.approach_for(i).filter(|a| a.attempt.meet > self.tick);
        let turns = present.map_or(0, |a| a.turns);
        let mut best = None;
        let mut score = f32::INFINITY;
        for (time, p) in self.descent(p, v, w) {
            if time < 0.40 {
                continue;
            }
            let aim = flat(d * f.z - p).normalize_or(d);
            let drift = ((flat(p) - r.pos) / time).clamp_length_max(body.max);
            // The arc keeps only positions, its direction barely turns here.
            let incoming = flat(drift - v).normalize_or(d);
            let (face, reach) = if self.aerial(i / f.n, ANGLE) {
                {
                    let target =
                        self.intent[i].map_or(d * f.z + UP * 0.9, |k| self.relay_point(k, p, time));
                    glancing_approach(r, v - drift, drift, target - p)
                }
            } else {
                header_approach(r, incoming, aim)
            };
            let hip = flat(p) - reach;
            let corner = if keeper.x > p.x * 0.2 { -2.7 } else { 2.7 };
            let line = (d * f.z + V::X * corner - flat(p)).normalize_or(d);
            let blocked = rivals
                .iter()
                .map(|m| {
                    let gap = m.at(time + 0.02) - flat(p);
                    let along = gap.dot(line);
                    if !(-0.05..3.).contains(&along) {
                        return 0.;
                    }
                    let aside = (gap - line * along).length();
                    smooth((CLEAR - aside) / 0.4) * (1. - 0.25 * along)
                })
                .fold(0., f32::max);
            let beaten = smooth((time - earliest + 0.05) / 0.10);
            let claimed = claim.map_or(0., |t| smooth((time - t + 0.05) / 0.10));
            for (choice, height, coast) in [
                (Choice::Jump, body.brow + body.lift, 0.30),
                (Choice::Stand, body.brow, 0.),
            ] {
                let error = p.y - height;
                if !in_reach(error) {
                    continue;
                }
                let Some(effort) = body.effort(r, hip, time, coast).filter(|&e| e <= 1.) else {
                    continue;
                };
                let meet = self.tick + (time * HZ as f32).round() as u32;
                // Do not turn back and forth between two similar contacts.
                let change = present.is_some_and(|a| {
                    a.attempt.choice != choice || a.attempt.meet.abs_diff(meet) > 6
                });
                let cost = DELAY * time
                    + self.finish_lean(i, time)
                    + 2. * (error - 0.035).abs()
                    + 0.4 * effort * effort
                    + BLOCKED * blocked
                    + BEATEN * beaten
                    + CLAIMED * claimed
                    + match change {
                        true if turns >= TURNS => COMMITTED,
                        true => SETTLED,
                        false => 0.,
                    };
                if cost < score {
                    score = cost;
                    best = Some(Approach {
                        attempt: Attempt {
                            player: i,
                            tick: self.tick,
                            meet,
                            choice,
                        },
                        hip,
                        face,
                        committed: false,
                        turns: turns + u8::from(change),
                    });
                }
            }
        }
        best
    }

    /// Ground velocity on the way to a contested contact, `left` seconds
    /// ahead. None keeps the ordinary run.
    pub(super) fn contest_pace(&self, i: usize, hip: V, left: f32, max: f32) -> Option<V> {
        let team = i / self.field.n;
        if !self.aerial(team, RUNS | BODY)
            || self.jump[i].is_some()
            || self.last == i
            || left < 0.30
        {
            return None;
        }
        let r = self.players[i];
        let f = self.field;
        let gap = |j: &usize| self.players[*j].pos.distance_squared(hip);
        let marker = f
            .ids(1 - i / f.n)
            .skip(1)
            .filter(|&j| !f.gone(j))
            .min_by(|a, b| gap(a).total_cmp(&gap(b)))
            .filter(|j| gap(j) < 3.5 * 3.5)?;
        if self.aerial(team, RUNS) && left > 0.6 + 1.3 * hip.distance(r.pos) / max {
            // Only while there is time to brake, turn and still arrive. The
            // limit falls with `left`, so the run cannot change back.
            let away = (r.pos - hip).normalize_or(-f.dir(i / f.n));
            return Some(((hip + away * 1.5 - r.pos) / 0.35).clamp_length_max(max * 0.6));
        }
        if !self.aerial(team, BODY) {
            return None;
        }
        // Hold the side the marker comes from, then step into the contact.
        // Bodies meet through the ordinary collisions and may be penalised.
        let m = self.players[marker];
        let toward = (m.pos + m.vel * 0.15 - hip).normalize_or_zero();
        let spot = hip + toward * (SHIELD * smooth((left - 0.36) / 0.3));
        Some(((spot - r.pos) / left.max(0.12)).clamp_length_max(max))
    }

    /// Is the planned header still on, seen from the last planted step?
    pub(in super::super) fn worth_jumping(&self, i: usize, p: V, v: V, ticks: u32) -> bool {
        let r = self.players[i];
        let body = self.reach_of(i);
        let at = setpiece::fly(p, v, self.spin, ticks, |_, _| false);
        let error = at.y - body.brow - body.lift;
        (-0.24..0.30).contains(&error)
            && flat(at).distance(r.pos + r.vel * (ticks as f32 * DT)) < 0.94
    }

    /// Read the flight and the opponents again until the last strides, and
    /// keep the record of the service.
    pub(in super::super) fn refresh_contest(&mut self, p: V, v: V) {
        if self.aerial_ai.iter().all(|x| x & FORECAST == 0) {
            return;
        }
        let n = self.field.n;
        let read = |a: &Approach| self.aerial(a.attempt.player / n, FORECAST);
        if let Some(a) = self.approach.filter(read) {
            let i = a.attempt.player;
            let team = i / n;
            // A closed record is not opened again while the runner lands.
            let known = self.data.services.last().map(|s| s.tick);
            if known != Some(a.attempt.tick) {
                self.service = Some(self.data.services.len());
                self.data.services.push(Service {
                    tick: a.attempt.tick,
                    receiver: i,
                    reads: Vec::new(),
                    jump: None,
                    landing: None,
                    aborted: None,
                    first: None,
                });
                self.note_read(a, p, v);
                // Without the choice a lay-off tried by an audit stays.
                if self.aerial(team, RELAY) {
                    self.intent[i] = self.choose_relay(i, a.left(self.tick));
                }
            }
            let ahead = a.left(self.tick);
            let free = !a.committed && self.jump[i].is_none();
            if free && ahead >= 0.42 && self.tick.is_multiple_of(6) {
                if let Some(mut b) = self.read_cross(i, p, v, self.spin) {
                    b.attempt.tick = a.attempt.tick;
                    self.approach = Some(b);
                    if b.hip.distance(a.hip) > 0.25 || b.attempt.choice != a.attempt.choice {
                        self.note_read(b, p, v);
                    }
                }
            } else if free
                && self.aerial(team, TAKEOFF)
                && a.jump(self.tick)
                && !self.worth_jumping(i, p, v, 36)
            {
                // Feet stay on the ground, so they can still meet a lower ball.
                self.approach = Some(Approach {
                    attempt: Attempt {
                        choice: Choice::Stand,
                        ..a.attempt
                    },
                    ..a
                });
                let k = self.data.services.len() - 1;
                self.data.services[k].aborted = Some(self.tick);
            }
        }
        self.follow_service();
    }

    fn note_read(&mut self, a: Approach, p: V, v: V) {
        let i = a.attempt.player;
        let rival = self
            .rivals(i, p, v, self.spin)
            .iter()
            .filter_map(|m| Some((m.player, m.first?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(j, t)| (j, self.tick + (t * HZ as f32).round() as u32));
        let separation = self.closest(i);
        let read = Read {
            tick: self.tick,
            meet: a.attempt.meet,
            choice: a.attempt.choice,
            spot: a.hip.to_array(),
            rival,
            separation,
        };
        let k = self.data.services.len() - 1;
        self.data.services[k].reads.push(read);
    }

    fn follow_service(&mut self) {
        let Some(k) = self.service else { return };
        let s = &self.data.services[k];
        let i = s.receiver;
        let jump = s.jump.or(self.jump[i].filter(|&t| t >= s.tick));
        let landed = jump.is_some_and(|t| self.tick > t + 12) && self.jump_height(i) <= 0.;
        let first = s.first.or_else(|| {
            let c = self.data.contacts.iter().rev();
            let c = c.take_while(|c| c.tick > s.tick).last()?;
            let read = s.reads.last()?;
            Some(FirstTouch {
                tick: c.tick,
                player: c.player,
                action: c.action,
                error_m: self.players[i].pos.distance(V::from_array(read.spot)),
                late_ticks: c.tick as i32 - read.meet as i32,
            })
        });
        let tick = self.tick;
        let s = &mut self.data.services[k];
        s.jump = jump;
        s.first = first;
        if landed && s.landing.is_none() {
            s.landing = Some(tick);
        }
        let over = tick > s.tick + 4 * HZ;
        if over || s.first.is_some() && (s.jump.is_none() || s.landing.is_some()) {
            self.service = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CROSS: f32 = 1.3;

    /// A cross on its way to blue 9, with red 13 at `marker` from that player
    /// (across towards the crosser, then goalwards).
    fn service(flank: f32, half: u8, marker: Option<(f32, f32)>) -> (Match, V, V) {
        let mut m = Match::new(Options {
            size: 11,
            aerial_ai: AERIAL_AI,
            ..Default::default()
        });
        m.header_drill = true;
        m.field.half = half;
        m.line_up_away(0, 14., 20.);
        let d = m.field.dir(0);
        let at = d * (m.field.z - 8.) + V::X * flank;
        m.players[9] = Runner::new(at - d * 0.8, d, 0);
        m.players[11] = Runner::new(d * (m.field.z - 1.) + V::X * (0.4 * flank), -d, 0);
        if let Some((x, z)) = marker {
            m.players[13] = Runner::new(m.players[9].pos + V::X * (flank * x) + d * z, -d, 0);
        }
        let p = at + V::X * (20. * flank) + UP * R;
        let v = setpiece::launch(p, at + UP * 1.95, CROSS, V::ZERO);
        m.last = 10;
        m.pending = Some(9);
        m.sight = (p, v);
        (m, p, v)
    }

    #[test]
    fn the_flag_implies_composure_and_logs_nothing_when_off() {
        let on = Match::new(Options {
            aerial_ai: 1,
            ..Default::default()
        });
        assert!(on.composure && on.contact_physics);
        let (mut m, p, v) = service(1., 0, None);
        m.aerial_ai = [0; 2];
        m.approach = m.read_cross(9, p, v, V::ZERO);
        m.refresh_contest(p, v);
        assert!(m.data.services.is_empty() && m.service.is_none());
    }

    #[test]
    fn each_team_plays_with_its_own_set() {
        let set = |blue, red| {
            let m = Match::new(Options {
                aerial_ai: blue,
                aerial_ai_red: red,
                ..Default::default()
            });
            (m.composure, m.aerial_ai)
        };
        assert_eq!(set(AERIAL_AI, None), (true, [AERIAL_AI; 2]));
        assert_eq!(set(AERIAL_AI, Some(0)), (true, [AERIAL_AI, 0]));
        assert_eq!(set(0, Some(AERIAL_AI)), (true, [0, AERIAL_AI]));
        assert_eq!(set(0, Some(0)), (false, [0, 0]));
        // The run of blue 9 follows the set of blue, whatever red has.
        let plan = |sets| {
            let (mut m, p, v) = service(1., 0, Some((0.3, 0.9)));
            m.aerial_ai = sets;
            m.approach = m.read_cross(9, p, v, V::ZERO);
            m.refresh_contest(p, v);
            let a = m.approach.unwrap();
            (a.hip, a.face, a.attempt.meet, m.data.services.len())
        };
        let (new, old) = (FORECAST | ANGLE, 0);
        assert_eq!(plan([new, old]), plan([new, new]));
        assert_eq!(plan([old, new]), plan([old, old]));
        assert_ne!(plan([new, old]), plan([old, new]));
    }

    #[test]
    fn plans_mirror_across_the_pitch_and_after_half_time() {
        for marker in [None, Some((0.3, 0.9)), Some((-0.4, -0.8))] {
            let plans: Vec<_> = [(1., 0), (-1., 0), (1., 1), (-1., 1)]
                .into_iter()
                .map(|(flank, half)| {
                    let (m, p, v) = service(flank, half, marker);
                    let a = m.contest_cross(9, p, v, V::ZERO).unwrap();
                    let d = m.field.dir(0);
                    (
                        a.attempt.meet,
                        a.attempt.choice,
                        a.hip.x * flank,
                        a.hip.dot(d),
                    )
                })
                .collect();
            for q in &plans[1..] {
                assert_eq!((q.0, q.1), (plans[0].0, plans[0].1));
                assert!((q.2 - plans[0].2).abs() < 2e-3 && (q.3 - plans[0].3).abs() < 2e-3);
            }
        }
    }

    #[test]
    fn only_visible_state_changes_a_read() {
        let (mut m, p, v) = service(1., 0, Some((0.2, 0.9)));
        let a = m.contest_cross(9, p, v, V::ZERO).unwrap();
        // Orders, intentions and roles of the opponent are private.
        m.pilot[13] = Some(Command {
            across: 1.,
            jump: Jump::Now,
            ..Default::default()
        });
        m.targets[13] = V::X * 9.;
        m.roles[13] = "race";
        m.advice[13].ahead = 1.;
        let b = m.contest_cross(9, p, v, V::ZERO).unwrap();
        assert_eq!((a.attempt, a.hip), (b.attempt, b.hip));
        // The same for a defender reading the runner.
        let arc = m.descent(p, v, V::ZERO);
        let seen = m.read_run(9, &arc);
        m.approach = Some(a);
        m.pilot[9] = Some(Command::default());
        assert_eq!(m.read_run(9, &arc), seen);
    }

    #[test]
    fn a_marker_in_the_line_to_goal_moves_the_contact() {
        let (m, p, v) = service(1., 0, None);
        let free = m.contest_cross(9, p, v, V::ZERO).unwrap();
        let (m, p, v) = service(1., 0, Some((0., 0.9)));
        let marked = m.contest_cross(9, p, v, V::ZERO).unwrap();
        assert!(free.hip.distance(marked.hip) > 0.2);
        assert!(m.rivals(9, p, v, V::ZERO).iter().any(|r| r.player == 13));
    }

    #[test]
    fn a_keeper_who_can_come_is_expected_first_and_a_fallen_one_is_not() {
        let (mut m, p, v) = service(1., 0, None);
        let d = m.field.dir(0);
        m.players[11] = Runner::new(m.players[9].pos + d * 2.5, -d, 0);
        let near = m.keeper_first(1, p, v, V::ZERO).unwrap();
        m.players[11].pos = d * (m.field.z - 1.) + V::X * 3.;
        assert!(m.keeper_first(1, p, v, V::ZERO).is_none_or(|t| t >= near));
        // The keeper's private plan plays no part, being on the ground does.
        m.players[11].pos = m.players[9].pos + d * 2.5;
        m.high_ball = None;
        assert_eq!(m.keeper_first(1, p, v, V::ZERO), Some(near));
        m.recovery[11] = 999;
        assert!(m.keeper_first(1, p, v, V::ZERO).is_none());
    }

    #[test]
    fn a_defender_heads_clear_when_first_and_screens_when_beaten() {
        let (m, p, v) = service(1., 0, Some((0., 0.6)));
        let arc = m.descent(p, v, V::ZERO);
        let first = m.defend_cross(13, &arc, None).unwrap();
        assert!(first.wins);
        // Somebody attacks a ball long before this defender can be there.
        let threat = (first.meet - 0.3, arc[0].1);
        let late = m.defend_cross(13, &arc, Some(threat));
        assert!(late.is_none_or(|d| !d.wins));
        let d = m.field.dir(0);
        if let Some(duty) = late {
            assert!((duty.target - flat(threat.1)).dot(d) > 0.3);
        }
    }

    #[test]
    fn a_deflection_is_read_again_and_logged_once() {
        let (mut m, p, v) = service(1., 0, None);
        m.approach = m.read_cross(9, p, v, V::ZERO);
        m.refresh_contest(p, v);
        assert_eq!(m.data.services.len(), 1);
        let before = m.approach.unwrap();
        m.tick = 6;
        // Unchanged flight: same spot, nothing new to note.
        let (q, u) = {
            let mut u = v;
            let mut q = p;
            for _ in 0..6 {
                u += (flight::acceleration(u, V::ZERO) - UP * 9.81) * DT;
                q += u * DT;
            }
            (q, u)
        };
        m.sight = (q, u);
        m.refresh_contest(q, u);
        assert_eq!(m.data.services[0].reads.len(), 1);
        assert!(m.approach.unwrap().hip.distance(before.hip) < 0.12);
        // A touch on the way takes speed off the ball.
        m.tick = 12;
        m.refresh_contest(q, u * 0.93);
        let s = &m.data.services[0];
        assert_eq!((m.data.services.len(), s.reads.len()), (1, 2));
        assert_eq!(m.approach.unwrap().attempt.tick, before.attempt.tick);
    }

    #[test]
    fn the_shield_leans_to_the_marker_without_extra_speed() {
        for side in [1., -1.] {
            let (m, _, _) = service(1., 0, Some((side, 0.)));
            let hip = m.players[9].pos;
            let pace = m.contest_pace(9, hip, 0.8, 6.).unwrap();
            assert!(pace.x * side > 0. && pace.length() <= 6.);
        }
        let (mut m, _, _) = service(1., 0, None);
        let hip = m.players[9].pos;
        assert!(m.contest_pace(9, hip, 0.8, 6.).is_none());
        m.players[13].pos = hip + V::X;
        m.jump[9] = Some(m.tick);
        assert!(m.contest_pace(9, hip, 0.8, 6.).is_none());
    }

    #[test]
    fn a_decoy_run_changes_direction_once_at_most() {
        let (mut m, _, _) = service(1., 0, Some((0.5, 0.8)));
        m.aerial_ai = [AERIAL_AI_ALL; 2];
        let hip = m.players[9].pos + m.field.dir(0) * 1.2;
        let mut turns = 0;
        let mut attack = false;
        for step in 0..150 {
            let left = 1.6 - step as f32 * DT;
            let pace = m.contest_pace(9, hip, left, 7.).unwrap();
            let now = pace.dot(hip - m.players[9].pos) > 0.;
            turns += u32::from(step > 0 && now != attack);
            attack = now;
        }
        assert!(attack && turns <= 1);
    }

    #[test]
    fn a_hopeless_jump_is_called_off_and_a_good_one_is_not() {
        let (mut m, _, _) = service(1., 0, None);
        let body = m.reach_of(9);
        let r = m.players[9];
        let meet = r.pos + UP * (body.brow + body.lift);
        let back = |lead: u32| {
            let t = lead as f32 * DT;
            let v = setpiece::launch(meet + V::X * 4., meet, t, V::ZERO);
            (meet + V::X * 4., v)
        };
        // Scan the takeoff against the same ball, early to late.
        let (p, v) = back(36);
        let fine: Vec<_> = (0..=72).filter(|&n| m.worth_jumping(9, p, v, n)).collect();
        assert!(fine.contains(&36) && !fine.contains(&0) && !fine.contains(&72));
        m.players[9].vel = -V::X * 5.;
        assert!(!m.worth_jumping(9, p, v, 36));
        m.approach = Some(Approach {
            attempt: Attempt {
                player: 9,
                tick: 0,
                meet: 36,
                choice: Choice::Jump,
            },
            hip: r.pos,
            face: r.face,
            committed: false,
            turns: 0,
        });
        m.refresh_contest(p, v);
        assert_eq!(m.approach.unwrap().attempt.choice, Choice::Stand);
        assert_eq!(m.data.services[0].aborted, Some(0));
    }

    #[test]
    fn a_followed_cross_has_one_jump_then_a_landing_and_repeats_exactly() {
        let play = |seed| {
            let c = Options {
                size: 11,
                aerial_ai: AERIAL_AI,
                blue: Style::Balanced,
                red: Style::Balanced,
                seconds: 12,
                seed,
                ..Default::default()
            };
            let mut e = env::Env::new(c, env::Start::Header(4), false).unwrap();
            while !e.done() {
                e.step(&[None; 22]);
            }
            e.finish().outcome
        };
        let mut jumps = 0;
        for seed in [3, 4, 5] {
            let game = play(seed);
            assert_eq!(game.services, play(seed).services);
            assert!(!game.services.is_empty());
            let ticks: Vec<_> = game.services.iter().map(|s| s.tick).collect();
            assert!(ticks.windows(2).all(|w| w[0] < w[1]), "{ticks:?}");
            for s in &game.services {
                assert!(s.reads.iter().all(|r| r.meet > r.tick && r.tick >= s.tick));
                let turns = s.reads.windows(2).filter(|w| w[0].choice != w[1].choice);
                assert!(turns.count() <= 2, "undecided runner: {s:?}");
                if let Some(t) = s.jump {
                    jumps += 1;
                    assert!(s.landing.is_none_or(|l| l > t));
                }
                if let Some(c) = s.first {
                    assert!(c.tick > s.tick && c.error_m.is_finite());
                }
            }
        }
        assert!(jumps > 0);
    }
}
