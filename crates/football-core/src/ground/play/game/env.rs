//! The match as a training environment: whole teams under outside orders.
//!
//! Every player decides alone from an own view of the pitch, ten times a
//! second. Both teams see themselves attacking the same way, so one policy
//! can play all eleven positions on either side.
use super::*;

pub const TEAM: usize = 11;
/// Physics ticks between two decisions.
pub const PERIOD: u32 = 12;
pub const OBS: usize = 159;
/// Numbers per player order: across, ahead, sprint, act, mate.
pub const ACTION: usize = 5;
pub const MASK: usize = Act::ALL.len() + TEAM;
/// Things that happened to a team since the last decision.
pub const SIGNALS: [&str; 12] = [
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
    // Corners and free kicks swung in or played short.
    "deliveries",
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
}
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
            _ => Err("expected kickoff, open, attack, defend or corner"),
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
    /// Corners practised so far.
    corners: u32,
}
impl Env {
    pub fn new(c: Options, start: Start, record: bool) -> Result<Self, &'static str> {
        if c.size != TEAM {
            return Err("the environment needs 11 players a side");
        }
        if record && c.seconds > 300 {
            return Err("replay limit 300 seconds");
        }
        let mut env = Self {
            sim: Sim::new(c)?,
            start,
            frames: record.then(Vec::new),
            corners: 0,
        };
        env.tick();
        match start {
            Start::Kickoff | Start::Corner => {}
            _ => env.scatter(),
        }
        env.play_on();
        Ok(env)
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
            Noise::new(self.sim.c.seed ^ 0xC0A7_E500 ^ self.corners.wrapping_mul(0x9E37_79B9));
        let side = if dice.uniform() < 0.5 { -1. } else { 1. };
        let team = (self.corners % 2) as usize;
        let f = self.sim.m.field;
        let spot = f.dir(team) * f.z + V::X * f.x * side;
        self.sim.next = Some(Restart::new("corner", team, spot));
        self.corners += 1;
    }
    fn live(&self) -> bool {
        let sim = &self.sim;
        sim.next.is_none() && sim.m.halt.is_none() && sim.m.dead.is_none()
    }
    fn tick(&mut self) {
        self.sim.advance();
        if self.sim.m.tick.is_multiple_of(4)
            && let Some(frames) = &mut self.frames
        {
            frames.push(self.sim.sample());
        }
    }
    /// Stoppages and restarts run by themselves. Nobody has to decide then.
    fn play_on(&mut self) {
        while !self.done() {
            if self.start == Start::Corner && self.corner_over() {
                self.next_corner();
            } else if self.live() {
                break;
            }
            self.tick();
        }
    }
    /// The ball went out, somebody whistled, or it has gone on long enough.
    fn corner_over(&self) -> bool {
        let m = &self.sim.m;
        self.sim.next.is_some()
            || m.dead.is_some_and(|s| s.kind != "corner")
            || self.live() && m.served.is_none_or(|(_, t)| m.tick - t >= DRILL)
    }
    fn totals(&self) -> Totals {
        let m = &self.sim.m;
        Totals {
            score: m.data.score,
            completed: m.data.completed,
            shots: m.data.shots,
            saves: m.data.saves,
            headed: m.data.mechanics.headed_goals,
            deliveries: [0, 1]
                .map(|t| m.data.mechanics.deliveries[t] + m.data.mechanics.short_corners[t]),
            winner: m.data.winner,
            control: m.control,
            depth: self.sim.ball().translation().dot(m.field.dir(0)) / m.field.z,
        }
    }
    /// Give the orders and play until the next decision. `None` leaves a
    /// player to the built-in tactics. Returns the signals of both teams.
    pub fn step(&mut self, orders: &[Option<Command>; 2 * TEAM]) -> [[f32; SIGNALS.len()]; 2] {
        let before = self.totals();
        self.sim.m.pilot.copy_from_slice(orders);
        for _ in 0..PERIOD {
            if self.done() || !self.live() {
                break;
            }
            self.tick();
        }
        self.play_on();
        let mut now = self.totals();
        if self.done() {
            // Nobody gives orders at a shootout.
            self.sim.m.pilot.fill(None);
            now.winner = self.sim.settle(self.frames.as_mut());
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
            ]
        })
    }
    /// What the built-in tactics would order each player of a team now, also
    /// while somebody else gives the orders. Examples to learn from.
    pub fn expert(&self, team: usize) -> [Command; TEAM] {
        std::array::from_fn(|k| self.sim.m.intent(team * TEAM + k))
    }
    /// View of player `k` of a team, always playing towards positive z.
    pub fn observe(&self, team: usize, k: usize, out: &mut [f32]) {
        let m = &self.sim.m;
        let f = m.field;
        let i = team * TEAM + k;
        let s = f.dir(team).z;
        let r = m.players[i];
        let ball = self.sim.ball();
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
        put((1. - self.sim.tick as f32 / (self.sim.c.seconds * HZ) as f32).max(0.));
        debug_assert_eq!(n, OBS);
    }
    /// Orders that can do something now: the acts, then the receivers.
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
            out[Act::ALL.len() + j] = f32::from(j != k);
        }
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
}
