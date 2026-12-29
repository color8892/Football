//! Less common decisions of the referee: handballs, indirect free kicks,
//! retaken penalties, time limits, injuries and dropped balls. The odds are
//! game parameters, not measurements.
use super::*;
use skills::chance;

/// The keeper has to let go of the ball after this long.
pub(super) const HOLD: u32 = 8 * HZ;
/// A slow restart: the referee starts counting, and then the ball is lost.
pub(super) const PATIENCE: u32 = 8 * HZ;
pub(super) const COUNT: u32 = 5 * HZ;
/// Time off the pitch after treatment, or for leaving it too slowly.
const AWAY: u32 = 60 * HZ;
/// Shortest stoppage with a player coming on, in a full match.
pub(super) const ENTRY: u32 = 9 * HZ;

/// A player who stepped out of the pitch and will be back.
#[derive(Clone, Copy)]
pub(super) struct Absent {
    pub player: usize,
    pub until: u32,
    /// May come back while the ball is in play.
    pub live: bool,
}
/// Somebody who moved too early at a penalty.
#[derive(Clone, Copy)]
pub(super) struct Early {
    pub player: usize,
    pub team: usize,
    pub kicked: u32,
}
#[derive(Clone, Default)]
pub(super) struct Laws {
    /// A restart nobody else has touched yet, and its taker.
    pub fresh: Option<(&'static str, usize)>,
    pub absent: Vec<Absent>,
    /// Hurt in the last collision: who, how badly, and may they stay on?
    pub hurt: Option<(usize, bool, bool)>,
    /// Ticks this restart takes on purpose, 0 for the usual time.
    pub waste: u32,
    pub early: Option<Early>,
    /// The call for something that happened away from the ball's path.
    pub call: Option<Restart>,
    /// Extra time is being played.
    pub extra: bool,
    /// Somebody comes on at this restart and needs time to get there.
    pub entry: bool,
}
impl Match {
    fn strict(&self) -> bool {
        self.field.n == 11
    }
    fn ahead(&self, team: usize) -> bool {
        self.data.score[team] + self.aggregate[team]
            > self.data.score[1 - team] + self.aggregate[1 - team]
    }
    /// In front and near the end: no hurry at all.
    pub(super) fn stalls(&self, team: usize) -> bool {
        self.full && !self.decider && self.ahead(team) && self.tick * 5 > self.length * 4
    }
    /// How far opponents stay away from a restart.
    pub(super) fn apart(kind: &str) -> f32 {
        match kind {
            "throw" => 2.,
            "drop" => 4.,
            _ => 9.15,
        }
    }
    /// Free kick to `team` that must touch a second player before a goal.
    pub(super) fn indirect(&self, team: usize, p: V) -> Restart {
        let f = self.field;
        let d = f.dir(team);
        let mut spot = flat(p);
        // Not from inside the goal area.
        spot -= d * (spot.dot(d) - (f.z - 5.5)).max(0.);
        spot += d * (-spot.dot(d) - (f.z - 5.5)).max(0.);
        Restart::new("indirect", team, f.clamp(spot))
    }
    /// The ball was put back into play.
    pub(super) fn restarted(&mut self, kind: Option<&'static str>, i: usize) {
        self.laws.fresh = kind.map(|k| (k, i));
        if let Some(e) = &mut self.laws.early {
            e.kicked = self.tick;
        }
    }
    /// The first touch after a restart. The taker may not have it.
    pub(super) fn touched(&mut self, i: usize, p: V) -> Option<Restart> {
        let (_, taker) = self.laws.fresh.take()?;
        if taker != i || !self.strict() {
            return None;
        }
        let team = 1 - i / self.field.n;
        self.data.mechanics.double_touches[1 - team] += 1;
        self.log("double_touch", 1 - team, Some(i), None, p);
        Some(self.indirect(team, p))
    }
    /// A ball straight into goal from a restart does not always count.
    pub(super) fn straight_in(&self, s: Restart, p: V) -> Restart {
        let Some((kind, taker)) = self
            .laws
            .fresh
            .filter(|_| s.kind == "goal" && self.strict())
        else {
            return s;
        };
        let f = self.field;
        let scorer = 1 - s.team;
        let line = |team: usize| f.dir(team) * f.z;
        if taker / f.n != scorer {
            // Into the own goal.
            let x = if p.x < 0. { -f.x } else { f.x };
            Restart::new("corner", scorer, line(scorer) + V::X * x)
        } else if matches!(kind, "throw" | "offside" | "indirect" | "drop") {
            Restart::new("goal_kick", s.team, line(scorer) * ((f.z - 5.5) / f.z))
        } else {
            s
        }
    }
    /// The arm of an outfield player in the way of the ball, not held close
    /// to the body and with time to take it away.
    pub(super) fn handles_foul(&self, i: usize, p: V) -> bool {
        let f = self.field;
        if !self.strict() || self.decider || self.owner == Some(i) {
            return false;
        }
        let team = i / f.n;
        // An attacker near the goal gets away with less.
        let close = p.dot(f.dir(team)) > f.z - f.area() && p.x.abs() < f.box_width();
        let odds = if close { 0.12 } else { 0.04 };
        let near = self
            .data
            .contacts
            .last()
            .is_some_and(|c| self.tick - c.tick < 34);
        !near && chance(self.tick / 40, i, 61) < odds
    }
    pub(super) fn handball(&mut self, i: usize, p: V, v: V) -> Restart {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let call = f.foul(1 - team, p);
        self.data.mechanics.handballs[team] += 1;
        self.data.mechanics.fouls[team] += 1;
        self.notes.fouls[i] += 1;
        self.log("handball", team, Some(i), None, p);
        if v.dot(d) < -4. {
            let t = (-f.z - p.dot(d)) / v.dot(d);
            let at = p + v * t - UP * (4.905 * t * t);
            if t >= 0. && at.x.abs() < 3.66 && at.y < 2.44 {
                // Kept out of the goal. The penalty makes up for most of it.
                self.notes.due.push((
                    i,
                    if call.kind == "penalty" {
                        referee::Card::Yellow
                    } else {
                        referee::Card::Red
                    },
                ));
            }
        }
        call
    }
    /// A boot at head height with an opponent right there.
    pub(super) fn dangerous(&mut self, i: usize, p: V) -> Option<Restart> {
        let f = self.field;
        let team = i / f.n;
        let near = f
            .ids(1 - team)
            .skip(1)
            .any(|j| self.players[j].pos.distance(flat(p)) < 0.85);
        if !self.strict() || p.y < 1. || !near {
            return None;
        }
        self.data.mechanics.dangerous[team] += 1;
        self.log("dangerous_play", team, Some(i), None, p);
        Some(self.indirect(1 - team, p))
    }
    /// The keeper has had the ball in the hands for too long.
    pub(super) fn too_long(&mut self, i: usize, p: V) {
        let f = self.field;
        let team = i / f.n;
        self.data.mechanics.held_too_long[team] += 1;
        self.log("eight_seconds", team, Some(i), None, p);
        self.laws.call = Some(self.corner_near(1 - team, p));
    }
    fn corner_near(&self, team: usize, p: V) -> Restart {
        let f = self.field;
        let x = if p.x < 0. { -f.x } else { f.x };
        Restart::new("corner", team, f.dir(team) * f.z + V::X * x)
    }
    /// Decide how long this restart is going to take.
    pub(super) fn dawdle(&mut self, s: Restart) {
        self.laws.waste = 0;
        if !matches!(s.kind, "throw" | "goal_kick") || !self.stalls(s.team) {
            return;
        }
        if chance(self.tick, s.team, 67) < 0.5 {
            self.laws.waste = 700 + (chance(self.tick, s.team, 68) * 950.) as u32;
            self.notes.lost += (self.laws.waste - 420) / HZ;
        }
    }
    /// The referee counts down a slow restart. Out of time, the other side
    /// gets the throw-in, or a corner instead of a goal kick.
    pub(super) fn count_down(&mut self, s: Restart) -> Option<Restart> {
        let age = self.tick - self.since;
        if self.laws.waste == 0 {
            return None;
        }
        if age == PATIENCE && self.laws.waste > PATIENCE {
            self.data.mechanics.countdowns[s.team] += 1;
            self.log("countdown", s.team, Some(self.last), None, s.spot);
        }
        if age < PATIENCE + COUNT {
            return None;
        }
        self.data.mechanics.delays[s.team] += 1;
        self.log("too_slow", s.team, Some(self.last), None, s.spot);
        Some(if s.kind == "throw" {
            Restart::new("throw", 1 - s.team, s.spot)
        } else {
            let x = V::X * (chance(self.tick, s.team, 69) - 0.5);
            self.corner_near(1 - s.team, x)
        })
    }
    /// Somebody goes too early at a penalty now and then.
    pub(super) fn jumps_the_gun(&mut self, routine: &mut Routine) {
        self.laws.early = None;
        if routine.kind != "penalty" || !self.full || self.decider {
            return;
        }
        let f = self.field;
        let d = f.dir(routine.team);
        let roll = chance(self.tick, routine.taker, 71);
        let rival = 1 - routine.team;
        let player = if roll < 0.05 {
            // Off the line before the kick.
            for job in &mut routine.jobs {
                if job.role == "keeper" {
                    job.goal -= d * 0.8;
                }
            }
            routine.lead += 14;
            rival * f.n
        } else if roll < 0.17 {
            let team = if roll < 0.11 { routine.team } else { rival };
            let Some(i) = f
                .ids(team)
                .skip(1)
                .filter(|&i| i != routine.taker)
                .max_by(|&a, &b| {
                    let near = |i: usize| f.anchor(i).dot(d);
                    near(a).total_cmp(&near(b))
                })
            else {
                return;
            };
            let start = d * (f.z - 16.9) + V::X * if roll < 0.08 { 7. } else { -7. };
            routine.jobs.push(setpiece::Job {
                player: i,
                role: "early",
                start,
                goal: start + d * 6.,
                mark: None,
            });
            i
        } else {
            return;
        };
        self.laws.early = Some(Early {
            player,
            team: routine.team,
            kicked: u32::MAX,
        });
    }
    /// Once the penalty is scored or not: does it count?
    pub(super) fn review(&mut self, next: Option<Restart>) -> Option<Restart> {
        let Some(e) = self.laws.early else {
            return next;
        };
        let f = self.field;
        let goal = next.is_some_and(|s| s.kind == "goal" && s.team != e.team);
        let over = next.is_some() || self.held || self.tick > e.kicked.saturating_add(HZ);
        if !over {
            return next;
        }
        self.laws.early = None;
        let own = e.player / f.n == e.team;
        if own != goal {
            // Whoever broke the rule gained nothing from it.
            return if own {
                let p = self.players[e.player].pos;
                self.log("encroachment", e.team, Some(e.player), None, p);
                Some(self.indirect(1 - e.team, p))
            } else {
                next
            };
        }
        self.data.mechanics.retakes[e.team] += 1;
        let spot = f.dir(e.team) * (f.z - 11.);
        self.log("retake", e.player / f.n, Some(e.player), None, spot);
        self.held = false;
        Some(Restart::new("penalty", e.team, spot))
    }
    /// A hard collision may hurt somebody.
    pub(super) fn collision(&mut self, victim: usize, hit: f32, carded: bool) {
        if !self.full || self.decider || self.laws.hurt.is_some() {
            return;
        }
        let odds = ((hit - 4.5) * 0.035).clamp(0., 0.2);
        if chance(self.tick, victim, 81) < odds {
            let bad = chance(self.tick, victim, 82) < 0.2;
            self.laws.hurt = Some((victim, bad, carded));
        }
    }
    /// Two opponents run into each other away from any foul: the game stops
    /// only when somebody stays down, and goes on with a dropped ball.
    pub(super) fn clash(&mut self, a: usize, b: usize, hit: f32, p: V) -> Option<Restart> {
        if !self.full || self.decider || self.held || self.laws.hurt.is_some() || hit < 4.5 {
            return None;
        }
        let i = if chance(self.tick, a, 83) < 0.5 { a } else { b };
        if chance(self.tick, i, 84) > 0.0015 {
            return None;
        }
        self.laws.hurt = Some((i, chance(self.tick, i, 82) < 0.2, false));
        self.victim = Some(i);
        Some(self.drop_ball(p))
    }
    /// To the side that touched it last, or the keeper inside a penalty area.
    pub(super) fn drop_ball(&mut self, p: V) -> Restart {
        let f = self.field;
        let mut team = self.last / f.n;
        for side in 0..2 {
            if f.z + p.dot(f.dir(side)) < f.area() && p.x.abs() < f.box_width() {
                team = side;
            }
        }
        self.data.mechanics.drop_balls[team] += 1;
        Restart::new("drop", team, f.clamp(p))
    }
    /// Look after the player who was hurt before play goes on.
    pub(super) fn treat(&mut self) {
        let Some((i, bad, stay)) = self.laws.hurt.take() else {
            return;
        };
        let f = self.field;
        if f.gone(i) {
            return;
        }
        let team = i / f.n;
        let p = self.players[i].pos;
        self.data.mechanics.injuries[team] += 1;
        self.notes.lost += 45;
        self.log("injury", team, Some(i), None, p);
        if bad {
            if !self.replace(i) {
                // Nobody left to come on.
                self.leave(i);
            }
        } else if !stay && !i.is_multiple_of(f.n) {
            self.step_out(i, true);
        }
    }
    pub(super) fn step_out(&mut self, player: usize, live: bool) {
        self.field.away |= 1 << player;
        self.laws.absent.push(Absent {
            player,
            until: self.tick + AWAY,
            live,
        });
    }
    /// Players whose minute is over come back, some of them in open play.
    pub(super) fn come_back(&mut self, playing: bool) {
        let f = self.field;
        let tick = self.tick;
        let mut back = Vec::new();
        self.laws.absent.retain(|a| {
            let stays = tick < a.until || playing && !a.live;
            if !stays {
                back.push(a.player);
            }
            stays
        });
        for i in back {
            self.field.away &= !(1 << i);
            let team = i / f.n;
            self.log("returns", team, Some(i), None, self.players[i].pos);
            self.laws.entry |= !playing;
            if playing {
                let depth = f.anchor(i).z;
                let at = V::X * (f.x - 0.6) * sign(team) + V::Z * depth;
                self.players[i] = Runner::new(at, f.dir(team), 0);
                self.roles[i] = "support";
                self.targets[i] = at;
            }
        }
    }
    /// Too few players to go on.
    pub(super) fn abandon(&mut self, team: usize) {
        if self.data.abandoned.is_none() {
            self.data.abandoned = Some(team);
            self.log("abandoned", team, None, None, V::ZERO);
        }
    }
}
