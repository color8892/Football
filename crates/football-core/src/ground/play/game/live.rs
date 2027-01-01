//! Interactive clock. Four 120 Hz simulation steps per command. Input has
//! world-space axes so half-time never reverses the on-screen controls.
use super::*;

mod dribble;
mod handover;
mod orders;
mod pair;
mod selection;
mod wing;

pub use dribble::Dribble;
pub use pair::Learned;
pub use wing::Wing;
pub(super) use wing::{KICKER, SHAPE};

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub x: f32,
    pub z: f32,
    pub sprint: bool,
    pub act: Act,
    pub jump: bool,
    pub switch: bool,
    pub power: f32,
    /// Header target: world x and height, both -1 to 1 across the goalmouth.
    pub aim: Option<(f32, f32)>,
}

/// What a player is about to do with the ball. Decided already, so a client
/// that draws it reads nothing of the future.
#[derive(Serialize)]
struct Cue {
    player: usize,
    act: &'static str,
    /// Tick of the decision.
    #[serde(skip_serializing_if = "Option::is_none")]
    since: Option<u32>,
    /// Tick at which the ball is to be met. A kick out of a run has none: it
    /// waits for the foot to reach the ball.
    #[serde(skip_serializing_if = "Option::is_none")]
    due: Option<u32>,
}

/// The first touch of a ball that somebody brings under control.
#[derive(Serialize)]
struct Touch {
    player: usize,
    tick: u32,
    part: &'static str,
}

#[derive(Serialize)]
pub struct State<'a> {
    tick: u32,
    seconds: u32,
    pitch: Pitch,
    attack_z: f32,
    ball_rotation: [f32; 4],
    selected: usize,
    score: [u32; 2],
    done: bool,
    frame: &'a Sample,
    events: &'a [Entry],
    #[serde(skip_serializing_if = "<[Contact]>::is_empty")]
    contacts: &'a [Contact],
    #[serde(skip_serializing_if = "<[box_play::Pursuit]>::is_empty")]
    pursuits: &'a [box_play::Pursuit],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cues: Vec<Cue>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    touches: Vec<Touch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pair: Option<pair::Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dribble: Option<dribble::Report>,
}

pub struct Session {
    sim: Sim,
    selection: selection::Selection,
    orders: orders::Orders,
    handover: handover::Handover,
    selected: usize,
    event_start: usize,
    contact_start: usize,
    pursuit_start: usize,
    record: bool,
    frames: Vec<Sample>,
    learned: Option<Learned>,
    dribble: Option<Dribble>,
}

impl Session {
    pub fn new(options: Options, record: bool) -> Result<Self, &'static str> {
        Self::start(options, record, None)
    }

    pub fn start(
        mut options: Options,
        record: bool,
        wing: Option<Wing>,
    ) -> Result<Self, &'static str> {
        if options.seconds > 300 {
            return Err("live matches last 4..300 seconds");
        }
        options.calibrated = true;
        options.stage = Stage::League;
        let mut sim = Sim::new(options)?;
        sim.m.live_control = true;
        sim.m.record_reactions();
        if let Some(side) = wing {
            side.place(&mut sim)?;
        } else {
            sim.advance(); // kickoff, sample zero
        }
        let mut selection = selection::Selection::new();
        let selected =
            selection.choose(&sim.m, sim.ball().translation(), sim.ball().linvel(), false);
        let frames = vec![sim.sample()];
        Ok(Self {
            sim,
            selection,
            orders: orders::Orders::default(),
            handover: Default::default(),
            selected,
            frames,
            event_start: 0,
            contact_start: 0,
            pursuit_start: 0,
            record,
            learned: None,
            dribble: None,
        })
    }

    /// Let a trained winger and runner order crosses in this match.
    pub fn learn(&mut self, learned: Learned) {
        self.learned = Some(learned);
    }

    /// Let a trained model lead the ball for red in this match.
    pub fn dribble(&mut self, dribble: Dribble) {
        self.dribble = Some(dribble);
    }

    pub fn state(&self) -> State<'_> {
        let m = &self.sim.m;
        State {
            tick: m.tick,
            seconds: self.sim.c.seconds,
            pitch: m.field,
            attack_z: m.field.dir(0).z,
            ball_rotation: self.sim.ball().rotation().to_array(),
            selected: self.selected,
            score: m.data.score,
            done: self.done(),
            frame: self.frames.last().unwrap(),
            events: &m.data.events[self.event_start..],
            contacts: if m.contact_physics {
                &m.data.contacts[self.contact_start..]
            } else {
                &[]
            },
            pursuits: if m.contact_physics {
                &m.data.pursuits[self.pursuit_start..]
            } else {
                &[]
            },
            cues: self.cues(),
            touches: m.data.contacts[self.contact_start..]
                .iter()
                .filter(|c| matches!(c.action, "trap" | "chest" | "thigh"))
                .map(|c| Touch {
                    player: c.player,
                    tick: c.tick,
                    part: c.part,
                })
                .collect(),
            pair: self.learned.as_ref().map(|l| l.report(&self.sim)),
            dribble: self.dribble.as_ref().map(|d| d.report(m)),
        }
    }

    fn cues(&self) -> Vec<Cue> {
        let m = &self.sim.m;
        let mut out = Vec::new();
        if let Some((player, plan, since)) = m.strike {
            out.push(Cue {
                player,
                act: plan.kind,
                since: Some(since),
                due: None,
            });
        }
        if let Some(s) = m.dead {
            out.push(Cue {
                player: m.last,
                act: s.kind,
                since: Some(m.since),
                due: Some(m.since + m.wait(s.kind)),
            });
        }
        if let Some(a) = m.approach {
            let a = a.attempt;
            out.push(Cue {
                player: a.player,
                act: match a.choice {
                    aerial::Choice::Jump => "jump_header",
                    aerial::Choice::Stand => "stand_header",
                    aerial::Choice::Chest => "chest",
                    aerial::Choice::Dive => "dive_header",
                },
                since: Some(a.tick),
                due: Some(a.meet),
            });
        }
        out
    }

    pub fn done(&self) -> bool {
        self.sim.done()
    }

    pub fn step(&mut self, input: Input) -> Result<(), &'static str> {
        if self.done() {
            return Err("match finished");
        }
        if !(-1.0..=1.0).contains(&input.x)
            || !(-1.0..=1.0).contains(&input.z)
            || !(0.0..=1.0).contains(&input.power)
        {
            return Err("axes must be in [-1,1] and power in [0,1]");
        }
        if let Some((x, y)) = input.aim
            && !((-1.0..=1.0).contains(&x) && (-1.0..=1.0).contains(&y))
        {
            return Err("aim must be in [-1,1]");
        }
        let sim = &mut self.sim;
        self.event_start = sim.m.data.events.len();
        self.contact_start = sim.m.data.contacts.len();
        self.pursuit_start = sim.m.data.pursuits.len();
        let p = sim.ball().translation();
        let v = sim.ball().linvel();
        let m = &mut sim.m;
        m.pilot.fill(None);
        m.assist.fill(None);
        let picked = self.selection.choose(m, p, v, input.switch);
        self.selected = m
            .strike
            .filter(|(i, _, _)| *i < m.field.n && m.owner == Some(*i))
            .map_or(picked, |(i, _, _)| i);
        let i = self.selected;
        if m.dead.is_some() || m.halt.is_some() || sim.next.is_some() {
            self.orders = Default::default();
        } else {
            // A direction kept from the pass still aims a first-time kick.
            let aim = orders::stick(input.x, input.z);
            let input = if self.handover.steers(m, i, input) {
                input
            } else {
                Input {
                    x: 0.,
                    z: 0.,
                    ..input
                }
            };
            let command = self.orders.aimed(m, p, i, input, aim);
            if let Some(header) = self.orders.kept_header(m, i, command, input) {
                m.assist[i] = Some(header);
            } else {
                m.pilot[i] = command;
            }
        }
        // Keep the direction from button release throughout the backswing.
        // A new movement sample must not redirect a committed delivery.
        if !m
            .strike
            .is_some_and(|(id, plan, _)| id == i && plan.kind == "cross")
        {
            m.live_cross = self.orders.cross(i, m.pilot[i]);
        }
        if let Some(learned) = &mut self.learned {
            learned.decide(sim, i);
        }
        if let Some(dribble) = &mut self.dribble {
            dribble.decide(sim);
        }
        for _ in 0..4 {
            sim.advance();
            if sim.done() {
                break;
            }
        }
        // A change of possession, dismissal or half-time can occur between
        // input samples. Publish the player who will receive the next command.
        self.selected =
            self.selection
                .choose(&sim.m, sim.ball().translation(), sim.ball().linvel(), false);
        if sim.done() {
            sim.settle(None);
            let p = sim.ball().translation();
            sim.m
                .log("fulltime", sim.m.last / sim.c.size, None, None, p);
        }
        if !self.record {
            self.frames.clear();
        }
        self.frames.push(sim.sample());
        Ok(())
    }

    pub fn into_replay(self) -> Result<Game, &'static str> {
        if !self.done() || !self.record {
            return Err("no completed recording");
        }
        Ok(Game {
            options: self.sim.c,
            pitch: self.sim.m.field,
            outcome: self.sim.m.data,
            frames: self.frames,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Options {
        Options {
            size: 11,
            seconds: 6,
            seed: 24,
            ..Default::default()
        }
    }

    #[test]
    fn rejects_legacy_and_replay_overflow() {
        for c in [
            Options {
                seconds: 301,
                ..settings()
            },
            Options {
                seconds: 3,
                ..settings()
            },
            Options {
                legacy_physics: true,
                ..settings()
            },
        ] {
            assert!(Session::new(c, false).is_err());
        }
    }

    #[test]
    fn bad_axis_cannot_spend_a_tick_or_switch_a_player() {
        let mut session = Session::new(settings(), true).unwrap();
        let selected = session.selected;
        for x in [f32::NAN, f32::INFINITY, -1.01] {
            assert!(
                session
                    .step(Input {
                        x,
                        switch: true,
                        ..Default::default()
                    })
                    .is_err()
            );
            assert_eq!(session.state().tick, 0);
            assert_eq!(session.selected, selected);
        }
        assert!(session.into_replay().is_err());
    }

    #[test]
    fn recording_never_changes_live_ball_selection_or_score() {
        let mut bare = Session::new(settings(), false).unwrap();
        let mut recorded = Session::new(settings(), true).unwrap();
        let mut events = 0;
        for n in 0..=180 {
            let a = bare.state();
            let b = recorded.state();
            assert_eq!(a.frame.tick, n * 4);
            assert_eq!(a.frame.ball, b.frame.ball);
            assert_eq!(a.ball_rotation, b.ball_rotation);
            assert_eq!(a.selected, b.selected);
            assert_eq!(a.score, b.score);
            assert_eq!(a.events, b.events);
            events += a.events.len();
            assert_eq!(bare.frames.len(), 1);
            if n != 180 {
                let cmd = Input {
                    z: -0.85,
                    sprint: n % 2 == 0,
                    switch: n % 29 == 0,
                    act: if n % 31 == 0 { Act::Cross } else { Act::Keep },
                    ..Default::default()
                };
                bare.step(cmd).unwrap();
                recorded.step(cmd).unwrap();
            }
        }
        assert!(bare.done() && recorded.done());
        assert!(bare.step(Input::default()).is_err());
        assert!(bare.into_replay().is_err());
        let game = recorded.into_replay().unwrap();
        assert_eq!(game.frames.len(), 181);
        assert_eq!(events, game.outcome.events.len());
        assert!(
            game.options.calibrated && game.options.realistic_physics && game.options.full_physics
        );
        assert_eq!(game.outcome.events.last().unwrap().kind, "fulltime");
    }
}
