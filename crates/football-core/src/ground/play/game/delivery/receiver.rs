//! One choice of the player a cross is meant for, made when the ball is on
//! its way: when to meet it and what to do with it. Only the wish is stored.
//! The run, the jump and the contact of the head stay the usual ones.
use super::winger::Serve;
use super::*;

/// Shift of the preferred contact, in seconds of delay for each second.
const LEAN: f32 = 3.;
/// Targets inside the posts (m).
const POST: f32 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Goal {
    Usual,
    /// Towards the near (1) or the far (-1) post, and the height (m).
    Post(f32, f32),
    /// To the teammate who is best placed.
    Mate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    /// -1 early, 0 as usual, 1 late.
    when: f32,
    goal: Goal,
}
impl Finish {
    /// `when` counts early, usual, late. `goal` counts usual, near low, near
    /// high, far low, far high, teammate.
    pub fn new(when: usize, goal: usize) -> Option<Self> {
        let goal = match goal {
            0 => Goal::Usual,
            1 => Goal::Post(1., 0.4),
            2 => Goal::Post(1., 1.7),
            3 => Goal::Post(-1., 0.4),
            4 => Goal::Post(-1., 1.7),
            5 => Goal::Mate,
            _ => return None,
        };
        (when < 3).then_some(Self {
            when: when as f32 - 1.,
            goal,
        })
    }
}

/// The order of one player, from the flight of the ball to the header.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Told {
    player: usize,
    finish: Finish,
    /// Side the ball came from.
    flank: f32,
}

impl Match {
    /// The runner of a team who may be told now how to meet a cross.
    pub(in super::super) fn may_finish(&self, team: usize) -> Option<usize> {
        let i = self.approach?.attempt.player;
        (i / self.field.n == team
            && self.composure
            && self.crossing.is_some()
            && self.told.is_none()
            && self.owner.is_none()
            && self.pending == Some(i)
            && self.last / self.field.n == team
            && self
                .data
                .contacts
                .last()
                .is_some_and(|c| c.player == self.last && matches!(c.action, "cross" | "cutback"))
            && self.jump[i].is_none()
            && self.pilot[i].is_none()
            && self.halt.is_none()
            && self.dead.is_none())
        .then_some(i)
    }

    pub(in super::super) fn tell(&mut self, team: usize, finish: Finish) -> bool {
        let Some((player, flank)) = self.may_finish(team).zip(self.crossing) else {
            return false;
        };
        self.told = Some(Told {
            player,
            finish,
            flank,
        });
        true
    }

    /// A person takes this player over, so the order is off.
    pub(in super::super) fn untell(&mut self, i: usize) -> bool {
        let told = self.finish_of(i);
        if let Some(t) = told {
            self.told = None;
            self.placed[i] = None;
            if t.finish.goal == Goal::Mate {
                self.intent[i] = None;
            }
        }
        told.is_some()
    }

    pub(in super::super) fn finish_of(&self, i: usize) -> Option<Told> {
        self.told.filter(|t| t.player == i)
    }

    /// Extra cost of a contact `time` seconds from now.
    pub(in super::super) fn finish_lean(&self, i: usize, time: f32) -> f32 {
        self.finish_of(i)
            .map_or(0., |t| -t.finish.when * LEAN * time)
    }

    /// A chosen target is tried although an opponent is close.
    pub(in super::super) fn finish_at_goal(&self, i: usize) -> bool {
        self.finish_of(i)
            .is_some_and(|t| matches!(t.finish.goal, Goal::Post(..)))
    }

    /// Hand the wish to the neck until shortly before the contact.
    pub(in super::super) fn aim_finish(&mut self) {
        let Some(t) = self.told else { return };
        let i = t.player;
        let over = self.last == i && self.jump[i].is_none();
        let Some(clock) = self.header_clock(i).filter(|_| !over) else {
            self.told = None;
            self.placed[i] = None;
            return;
        };
        if clock >= -heading::aim::LOCK {
            return;
        }
        let d = self.field.dir(i / self.field.n);
        match t.finish.goal {
            Goal::Usual => {}
            Goal::Post(side, height) => {
                self.placed[i] =
                    Some(d * self.field.z + V::X * (t.flank * side * POST) + UP * height);
            }
            Goal::Mate => {
                if self.intent[i].is_none() {
                    self.intent[i] = self.best_mate(i, -clock).map(|(_, _, k)| k);
                }
            }
        }
    }
}

/// What became of a cross and of the choice at its end: the results of a
/// service, then whether the ball reached the runner, whether the runner had
/// the first touch, and whether a shot or header was on target. Then what the
/// other keeper did with the hands (balls held, fisted away and parried, saves
/// after such a parry), a goal after a parry or after jumping past the cross,
/// and the fouls of both teams. Last the first second ball after the cross (A199):
/// won by the attack or by the defence, kept for two seconds by the attack,
/// shots and points of the attack after winning it, and shots of the defence
/// after it. Later second balls of the same cross do not count again.
pub const CHAIN: [&str; 27] = [
    "struck",
    "first",
    "headed",
    "cut_out",
    "shot",
    "goal",
    "points",
    "conceded",
    "kept",
    "stopped",
    "direct",
    "arrived",
    "met",
    "on_target",
    "caught",
    "fisted",
    "parried",
    "saved_again",
    "keeper_error",
    "fouls",
    "fouled",
    "regained",
    "cleared",
    "kept_on",
    "again",
    "again_points",
    "answered",
];

/// Who came out of the first scramble with the ball.
#[derive(Clone, Copy)]
struct Second {
    team: usize,
    tick: u32,
    shots: [u32; 2],
    /// Nobody else has controlled the ball since.
    own: bool,
}
/// Time the ball has to stay with a team to count as kept.
const KEPT: u32 = 2 * HZ;

/// A copy of a match on its way through one cross.
#[derive(Clone)]
pub(in super::super) struct Chain {
    server: usize,
    contacts: usize,
    score: [u32; 2],
    shots: u32,
    saves: u32,
    until: u32,
    runner: Option<usize>,
    arrived: bool,
    stopped: bool,
    void: bool,
    fouls: [u32; 2],
    /// The keeper left the ground for the cross.
    leapt: bool,
    events: usize,
    second: Option<Second>,
    kept: bool,
}

impl Chain {
    pub(in super::super) fn new(s: &mut Sim, serve: Option<Serve>, seconds: f32) -> Option<Self> {
        let server = s.m.owner?;
        let team = server / s.m.field.n;
        let ball = s.ball().translation();
        let void = serve.is_some_and(|x| !s.m.book(server, ball, x));
        let data = &s.m.data;
        Some(Self {
            server,
            contacts: data.contacts.len(),
            score: data.score,
            shots: data.shots[team],
            saves: data.saves[1 - team],
            until: s.tick + (seconds * HZ as f32) as u32,
            runner: None,
            arrived: false,
            stopped: false,
            void,
            fouls: data.mechanics.fouls,
            leapt: false,
            events: data.events.len(),
            second: None,
            kept: false,
        })
    }

    pub(in super::super) fn team(&self) -> usize {
        self.server / env::TEAM
    }

    pub(in super::super) fn tell(&mut self, runner: usize) {
        self.runner = Some(runner);
    }

    pub(in super::super) fn over(&self, s: &Sim) -> bool {
        self.void
            || self.stopped
            || s.done()
            || s.tick >= self.until
            || s.m.data.score != self.score
    }

    /// After every tick of the copy.
    pub(in super::super) fn follow(&mut self, s: &Sim) {
        let m = &s.m;
        self.stopped = s.next.is_some() || m.dead.is_some() || m.halt.is_some();
        let k = (1 - self.team()) * m.field.n;
        self.leapt |= m.jump[k].is_some() && m.high_ball.is_some_and(|c| c.player == k);
        self.follow_second(m);
        if let Some(i) = self.runner
            && !self.arrived
            && m.last == self.server
        {
            let p = s.ball().translation();
            self.arrived = p.y < 2.5 && flat(p).distance(m.players[i].pos) < 1.;
        }
    }

    fn follow_second(&mut self, m: &Match) {
        let data = &m.data;
        if let Some(s) = &mut self.second {
            s.own &= m.control == Some(s.team);
            self.kept |= s.own && !self.stopped && m.tick == s.tick + KEPT;
            return;
        }
        let from = std::mem::replace(&mut self.events, data.events.len());
        let Some(e) = data.events[from..].iter().find(|e| e.kind == "second_ball") else {
            return;
        };
        let struck = data.contacts[self.contacts..]
            .iter()
            .any(|c| c.player == self.server && matches!(c.action, "cross" | "cutback"));
        if struck {
            self.second = Some(Second {
                team: e.team,
                tick: m.tick,
                shots: data.shots,
                own: true,
            });
        }
    }

    pub(in super::super) fn result(&self, s: &Sim) -> [f32; CHAIN.len()] {
        let mut out = [0.; CHAIN.len()];
        if self.void {
            return out;
        }
        let data = &s.m.data;
        let n = s.m.field.n;
        let team = self.team();
        let hits = &data.contacts[self.contacts..];
        let more = data.score[team] - self.score[team];
        out[9] = f32::from(self.stopped && data.score == self.score);
        if let Some(k) = hits
            .iter()
            .position(|c| c.player == self.server && matches!(c.action, "cross" | "cutback"))
        {
            out[0] = 1.;
            let after = &hits[k + 1..];
            if let Some(c) = after.first() {
                out[1] = f32::from(c.player / n == team);
                out[2] = f32::from(out[1] > 0. && c.action == "header");
                out[3] = 1. - out[1];
                out[12] = f32::from(self.runner == Some(c.player));
            }
            let met = after.iter().any(|c| c.player / n == team);
            out[10] = f32::from(!met && more > 0);
            let hands = |c: &&Contact| c.player == (1 - team) * n && c.part.ends_with("glove");
            let count = |name: &str| {
                after
                    .iter()
                    .filter(hands)
                    .filter(|c| c.action == name)
                    .count()
            };
            out[14] = count("catch") as f32;
            out[15] = count("punch") as f32;
            out[16] = count("parry") as f32;
            let loose = after.iter().position(|c| hands(&c) && c.action == "parry");
            if let Some(k) = loose {
                // Only after somebody of the attack had the ball again.
                let next = after[k + 1..].iter().skip_while(|c| c.player / n != team);
                out[17] = f32::from(next.clone().any(|c| hands(&c)));
            }
            let missed = self.leapt && !after.iter().any(|c| hands(&c));
            out[18] = f32::from(more > 0 && (loose.is_some() || missed));
        }
        let fouls = data.mechanics.fouls;
        if let Some(s) = self.second {
            let mine = s.team == team;
            // A goal ends the wait.
            let kept = self.kept || s.own && data.score[team] > self.score[team];
            out[21] = f32::from(mine);
            out[22] = f32::from(!mine);
            out[23] = f32::from(mine && kept);
            out[24] = f32::from(mine && (data.shots[team] > s.shots[team] || more > 0));
            out[25] = if mine { more as f32 } else { 0. };
            out[26] = f32::from(data.shots[1 - team] > s.shots[1 - team]);
        }
        out[19] = (fouls[team] - self.fouls[team]) as f32;
        out[20] = (fouls[1 - team] - self.fouls[1 - team]) as f32;
        out[5] = f32::from(more > 0);
        out[4] = f32::from(data.shots[team] > self.shots || more > 0);
        out[6] = more as f32;
        out[7] = (data.score[1 - team] - self.score[1 - team]) as f32;
        out[8] = f32::from(s.m.owner.unwrap_or(s.m.last) / n == team);
        out[11] = f32::from(self.arrived || out[12] > 0.);
        out[13] = f32::from(more > 0 || data.saves[1 - team] > self.saves);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::env::{Env, Start, TEAM, Trial};
    use super::*;

    fn options(seed: u32) -> Options {
        Options {
            size: TEAM,
            seconds: 60,
            seed,
            blue: Style::Wide,
            aerial_ai: aerial::contest::AERIAL_AI | aerial::contest::GUARD,
            ..Default::default()
        }
    }

    fn trials(level: u8, seeds: std::ops::Range<u32>) -> Vec<Trial> {
        seeds
            .map(|seed| {
                let e = Env::new(options(seed), Start::Wing(level), false).unwrap();
                e.begin(Serve::new(0., 2, 2, 1.), 8.).unwrap()
            })
            .filter(|t| t.runner().is_some())
            .collect()
    }

    #[test]
    fn invalid_choices_are_refused() {
        assert!(Finish::new(2, 5).is_some());
        assert!(Finish::new(3, 0).is_none() && Finish::new(0, 6).is_none());
    }

    #[test]
    fn the_usual_choice_changes_nothing_and_copies_repeat() {
        let trials = trials(1, 700..730);
        assert!(trials.len() > 5, "{}", trials.len());
        for t in &trials {
            let none = t.finish(None);
            assert_eq!(none, t.finish(Finish::new(1, 0)));
            assert_eq!(none, t.finish(None));
        }
    }

    #[test]
    fn a_chosen_post_is_where_headers_go() {
        let mut across = [0.; 2];
        let mut seen = 0;
        for t in trials(1, 700..760) {
            let ends = [1, 3].map(|goal| {
                let mut e = t.stage();
                assert!(e.finish_cross(0, Finish::new(1, goal).unwrap()));
                // Told once only.
                assert!(!e.finish_cross(0, Finish::new(1, goal).unwrap()));
                let flank = e.game().crossing.unwrap();
                for _ in 0..30 {
                    e.step(&[None; 2 * TEAM]);
                    let hit = e.game().data.contacts.iter().find(|c| c.action == "header");
                    if let Some(c) = hit.filter(|c| c.player < TEAM) {
                        return Some(V::from_array(c.after).normalize().x * flank);
                    }
                }
                None
            });
            if let [Some(near), Some(far)] = ends {
                across[0] += near;
                across[1] += far;
                seen += 1;
            }
        }
        assert!(seen >= 8, "{seen}");
        assert!(across[0] > across[1] + 0.1 * seen as f32, "{across:?}");
    }

    #[test]
    fn nobody_is_told_without_a_cross() {
        let c = Options {
            size: TEAM,
            seconds: 20,
            seed: 5,
            composure: true,
            ..Default::default()
        };
        let mut e = Env::new(c, Start::Wing(3), false).unwrap();
        assert_eq!(e.receiver(0), None);
        assert!(!e.finish_cross(0, Finish::new(0, 1).unwrap()));
        assert_eq!(e.receiver(1), None);
    }

    #[test]
    fn defence_may_change_for_one_cross() {
        use super::super::super::aerial::contest::{BOLD, DEFEND, GUARD, LINE, RUNS};
        let usual = DEFEND | GUARD;
        let (mut kept, mut other) = (0, 0);
        for t in trials(3, 0..40) {
            if t.runner().is_none() {
                continue;
            }
            // The way it already defends changes nothing.
            let now = t.stage().game().aerial_ai[1] & (usual | LINE | BOLD);
            assert_eq!(t.finish_against(None, Some(now)), t.finish(None));
            kept += 1;
            other += usize::from(
                t.finish_against(None, Some(usual | LINE))
                    != t.finish_against(None, Some(usual | BOLD)),
            );
        }
        assert!(kept > 10 && other > 0, "{kept} {other}");
        let mut e = trials(3, 0..1).remove(0).stage();
        let before = e.game().aerial_ai;
        assert!(!e.defend(1, RUNS) && !e.defend(2, LINE));
        assert_eq!(e.game().aerial_ai, before);
        assert!(e.defend(1, LINE));
        assert_eq!(e.game().aerial_ai[0], before[0]);
    }

    #[test]
    fn walls_are_optional_and_change_only_where_defenders_go() {
        use super::super::super::defence::Wall;
        assert!(Wall::new(Wall::COUNT).is_none());
        assert_eq!(Wall::new(0), Some(Wall::default()));
        let mut other = [0; Wall::COUNT];
        for seed in 0..12 {
            let e = Env::new(options(seed), Start::Wing(3), false).unwrap();
            let serve = Serve::new(0.35, 2, 2, 1.);
            let play = |wall| e.begin_against(serve, 8., wall).unwrap().finish(None);
            let usual = e.begin(serve, 8.).unwrap().finish(None);
            for (k, n) in other.iter_mut().enumerate() {
                let out = play(Wall::new(k));
                assert_eq!(out, play(Wall::new(k)));
                *n += usize::from(out != usual);
            }
        }
        assert_eq!(other[0], 0);
        assert!(other.iter().skip(1).any(|&n| n > 0), "{other:?}");
    }
}
