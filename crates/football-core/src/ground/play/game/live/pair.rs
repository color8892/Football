//! The trained winger and runner in a live match (A202). They only order what
//! `Match::book` and `Match::tell` accept. Red crosses and finishes with them.
//! Blue kicks its own crosses; its runner follows the model while the player
//! leaves the controls alone, and any order of the player ends that at once.
use super::super::{delivery::policy::Pair, env};
use super::*;
use std::time::{Duration, Instant};

/// Longest time for one decision. A command covers 33 ms.
const BUDGET: Duration = Duration::from_millis(8);
/// Late or broken answers before the built-in play takes over for good.
const PATIENCE: u32 = 5;
/// The player needs a moment to let go of the stick after a cross. Until then
/// the direction of the winger does not steer the runner.
const LET_GO: u32 = HZ / 2;

#[derive(Clone, Copy, Debug, Serialize)]
struct Last {
    tick: u32,
    player: usize,
    /// "serve" or "finish".
    kind: &'static str,
    /// Row in the list of services or finishes.
    choice: usize,
    ms: f32,
}

pub struct Learned {
    model: Result<Pair, String>,
    budget: Duration,
    faults: u32,
    last: Option<Last>,
    /// Kick whose runner has had the one decision.
    crossed: Option<u32>,
    /// Direction of the stick while the player had the ball.
    held: V,
}

/// What the display shows. Nothing here goes back into the match.
#[derive(Serialize)]
pub(super) struct Report {
    on: bool,
    /// Why the built-in play decides instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    faults: u32,
    last: Option<Last>,
    /// Who follows an order now.
    runner: Option<usize>,
    airborne: bool,
    /// Where the ball comes down to head height: x, z and seconds.
    landing: Option<[f32; 3]>,
}

impl Learned {
    /// An error keeps the usual play and is shown to the player.
    pub fn new(model: Result<Pair, String>) -> Self {
        Self {
            model,
            budget: BUDGET,
            faults: 0,
            last: None,
            crossed: None,
            held: V::ZERO,
        }
    }

    pub(super) fn report(&self, sim: &Sim) -> Report {
        let m = &sim.m;
        let needs = (!m.composure || m.field.n != env::TEAM)
            .then(|| "needs 11 players a side and --composure".to_string());
        let reason = self.model.as_ref().err().cloned().or(needs);
        let runner = m
            .pending
            .or(m.owner)
            .filter(|&i| m.finish_of(i).is_some() || m.booked_by(i));
        Report {
            on: reason.is_none(),
            reason,
            faults: self.faults,
            last: self.last,
            runner,
            airborne: runner.is_some_and(|i| m.jump[i].is_some()),
            landing: sim.landing().map(|(at, t)| [at.x, at.z, t]),
        }
    }

    fn on(&self, m: &Match) -> bool {
        self.model.is_ok() && m.composure && m.field.n == env::TEAM
    }

    /// The stick as the winger left it says nothing about the runner. Another
    /// direction, any key, or holding on for longer takes the runner over.
    pub(super) fn let_go(&mut self, m: &Match, i: usize, input: Input) -> Input {
        let stick = V::new(input.x, 0., input.z);
        if m.owner == Some(i) {
            self.held = stick;
            return input;
        }
        let same = self.held != V::ZERO && stick.distance(self.held) < 0.35;
        let keys = input.act != Act::Keep || input.jump || input.switch;
        let flying = m.crossing.is_some() && m.last < m.field.n && m.last != i;
        if self.on(m) && flying && same && !keys && m.tick - m.since <= LET_GO {
            return Input {
                x: 0.,
                z: 0.,
                ..input
            };
        }
        self.held = V::ZERO;
        input
    }

    /// Before the ticks of one command, after the player's own orders.
    pub(super) fn decide(&mut self, sim: &mut Sim, selected: usize) {
        if sim.m.pilot[selected].is_some() || sim.m.assist[selected].is_some() {
            sim.m.untell(selected);
        }
        if !self.on(&sim.m) || !sim.m.tick.is_multiple_of(env::PERIOD) || sim.next.is_some() {
            return;
        }
        let Ok(pair) = &self.model else { return };
        let ball = sim.ball().translation();
        let since = sim.m.since;
        let server = sim
            .m
            .owner
            .filter(|&i| i >= env::TEAM && sim.m.may_serve(i, ball));
        let runner = (0..2)
            .find_map(|team| sim.m.may_finish(team))
            .filter(|&i| sim.m.assist[i].is_none() && self.crossed != Some(since))
            .filter(|_| sim.m.tick - since <= env::PERIOD);
        let Some(i) = server.or(runner) else { return };
        let start = Instant::now();
        let mut obs = [0.; env::OBS];
        sim.observe(sim.landing(), i / env::TEAM, i % env::TEAM, &mut obs);
        let mut say = |kind, choice| {
            self.last = Some(Last {
                tick: sim.m.tick,
                player: i,
                kind,
                choice,
                ms: start.elapsed().as_secs_f32() * 1000.,
            });
        };
        let fine = if server.is_some() {
            let answer = pair.serve(&obs);
            let fine = answer.is_ok() && start.elapsed() <= self.budget;
            if fine && let Ok(Some((k, serve))) = answer {
                say("serve", k);
                sim.m.book(i, ball, serve);
            }
            fine
        } else {
            self.crossed = Some(since);
            let answer = pair.finish(&obs);
            let fine = answer.is_ok() && start.elapsed() <= self.budget;
            if fine && let Ok((k, finish)) = answer {
                say("finish", k);
                sim.m.tell(i / env::TEAM, finish);
            }
            fine
        };
        if !fine {
            self.faults += 1;
            if self.faults >= PATIENCE {
                self.model = Err("too many late or broken answers".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground::play::game::delivery::policy::tests::file;

    fn session(composure: bool) -> Session {
        Session::start(
            Options {
                size: 11,
                seconds: 12,
                seed: 24,
                composure,
                ..Default::default()
            },
            false,
            Some(Wing::Right),
        )
        .unwrap()
    }
    fn model() -> Result<Pair, String> {
        Ok(Pair::read(&file(5, |_| ())).unwrap())
    }
    /// Cross at once, then leave the controls alone or run.
    fn play(s: &mut Session, after: Input) -> Vec<([f32; 3], Option<usize>)> {
        play_from(s, after, 6)
    }
    fn play_from(s: &mut Session, after: Input, keep: usize) -> Vec<([f32; 3], Option<usize>)> {
        let mut out = vec![];
        for n in 0..120 {
            let cross = Input {
                x: -0.6,
                act: if n == 2 { Act::Cross } else { Act::Keep },
                ..Default::default()
            };
            s.step(if n < keep { cross } else { after }).unwrap();
            let told = (0..11).find(|&i| s.sim.m.finish_of(i).is_some());
            out.push((s.frames.last().unwrap().ball, told));
        }
        out
    }

    #[test]
    fn a_runner_of_the_player_follows_until_the_player_steers() {
        let mut free = session(true);
        free.learn(Learned::new(model()));
        assert!(
            play(&mut free, Input::default())
                .iter()
                .any(|x| x.1.is_some())
        );
        let learned = free.learned.as_ref().unwrap();
        assert!(
            learned
                .last
                .is_some_and(|l| l.kind == "finish" && l.player < 11)
        );
        let mut steered = session(true);
        steered.learn(Learned::new(model()));
        let run = Input {
            z: 1.,
            ..Default::default()
        };
        // The ball leaves the boot after its backswing. A stick held since
        // before that is not steering yet, so change it after the kick.
        let seen = play_from(&mut steered, run, 16);
        assert!(seen[16..].iter().all(|x| x.1.is_none()));
    }

    #[test]
    fn an_order_already_given_ends_with_the_first_touch_of_the_controls() {
        let mut s = session(true);
        s.learn(Learned::new(model()));
        for n in 0..120 {
            let act = if n == 2 { Act::Cross } else { Act::Keep };
            let x = if n < 6 { -0.6 } else { 0. };
            s.step(Input {
                x,
                act,
                ..Default::default()
            })
            .unwrap();
            if let Some(i) = (0..11).find(|&i| s.sim.m.finish_of(i).is_some()) {
                assert_eq!(s.selected, i);
                s.step(Input {
                    z: 1.,
                    ..Default::default()
                })
                .unwrap();
                assert!(s.sim.m.finish_of(i).is_none() && s.sim.m.placed[i].is_none());
                return;
            }
        }
        panic!("no runner was told");
    }

    #[test]
    fn the_stick_of_the_winger_does_not_cancel_the_run_unless_it_is_kept() {
        let hold = Input {
            x: -0.6,
            ..Default::default()
        };
        let mut s = session(true);
        s.learn(Learned::new(model()));
        let seen = play(&mut s, hold);
        assert!(seen.iter().any(|x| x.1.is_some()));
        assert!(seen.last().unwrap().1.is_none());
    }

    #[test]
    fn a_missing_late_or_unsupported_model_leaves_the_usual_play() {
        let mut usual = session(true);
        let usual = play(&mut usual, Input::default());
        let mut missing = session(true);
        missing.learn(Learned::new(Err("no file".into())));
        assert_eq!(play(&mut missing, Input::default()), usual);
        assert_eq!(missing.state().pair.unwrap().reason.unwrap(), "no file");

        let mut late = session(true);
        let mut slow = Learned::new(model());
        slow.budget = Duration::ZERO;
        slow.faults = PATIENCE - 1;
        late.learn(slow);
        assert_eq!(play(&mut late, Input::default()), usual);
        assert!(late.learned.as_ref().unwrap().model.is_err());

        let mut plain = session(false);
        let before = play(&mut plain, Input::default());
        let mut plain = session(false);
        plain.learn(Learned::new(model()));
        assert_eq!(play(&mut plain, Input::default()), before);
        assert!(!plain.state().pair.unwrap().on);
    }
}
