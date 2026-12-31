//! The trained carrier in a live match (A205). Red leads the ball by it when
//! somebody closes in; blue players on the ball belong to the player.
use super::super::{
    delivery::carrier::{Carrier, Leading},
    env,
};
use super::*;
use std::time::{Duration, Instant};

/// Longest time for one decision. A command covers 33 ms.
const BUDGET: Duration = Duration::from_millis(8);
/// Late or broken answers before the built-in play takes over for good.
const PATIENCE: u32 = 5;
const RED: usize = 1;

#[derive(Clone, Copy, Debug, Serialize)]
struct Last {
    tick: u32,
    player: usize,
    /// 0 for the built-in play, then every direction at a jog and a sprint.
    choice: usize,
    ms: f32,
}

pub struct Dribble {
    model: Result<Carrier, String>,
    leading: Leading,
    budget: Duration,
    faults: u32,
    last: Option<Last>,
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
    /// Who is led now.
    runner: Option<usize>,
}

impl Dribble {
    /// An error keeps the usual play and is shown to the player.
    pub fn new(model: Result<Carrier, String>) -> Self {
        Self {
            model,
            leading: Leading::default(),
            budget: BUDGET,
            faults: 0,
            last: None,
        }
    }

    pub(super) fn report(&self, m: &Match) -> Report {
        let needs = (!fits(m)).then(|| "needs 11 players a side and --composure".to_string());
        let reason = self.model.as_ref().err().cloned().or(needs);
        Report {
            on: reason.is_none(),
            reason,
            faults: self.faults,
            last: self.last,
            runner: self.leading.now().map(|x| x.0),
        }
    }

    /// Before the ticks of one command, after the player and the winger.
    pub(super) fn decide(&mut self, sim: &mut Sim) {
        let Ok(model) = self.model.as_ref() else {
            return;
        };
        if !fits(&sim.m) {
            return;
        }
        let start = Instant::now();
        let on_time = sim.m.tick.is_multiple_of(env::PERIOD);
        let answer = self.leading.order(model, sim, RED, on_time);
        let late = matches!(answer, Ok(Some(_))) && start.elapsed() > self.budget;
        if late && let Some((i, _)) = self.leading.stop() {
            sim.m.pilot[i] = None;
        }
        if late || answer.is_err() {
            self.faults += 1;
            if self.faults >= PATIENCE {
                self.leading.stop();
                self.model = Err("too many late or broken answers".into());
            }
        } else if let Ok(Some((player, choice))) = answer {
            self.last = Some(Last {
                tick: sim.m.tick,
                player,
                choice,
                ms: start.elapsed().as_secs_f32() * 1000.,
            });
        }
    }
}

fn fits(m: &Match) -> bool {
    m.composure && m.field.n == env::TEAM
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground::play::game::delivery::carrier::tests::file;

    /// The ball at every step, and red players who were led.
    fn play(dribble: Option<Dribble>, composure: bool) -> (Vec<[f32; 3]>, Vec<usize>, Session) {
        let options = Options {
            size: 11,
            seconds: 60,
            seed: 24,
            composure,
            red_starts: true,
            ..Default::default()
        };
        let mut s = Session::new(options, false).unwrap();
        if let Some(d) = dribble {
            s.dribble(d);
        }
        let (mut balls, mut led) = (vec![], vec![]);
        while !s.done() {
            s.step(Input::default()).unwrap();
            balls.push(s.frames.last().unwrap().ball);
            led.extend(
                s.dribble
                    .as_ref()
                    .and_then(|d| d.leading.now())
                    .map(|x| x.0),
            );
        }
        (balls, led, s)
    }
    fn model(choice: usize) -> Result<Carrier, String> {
        Ok(Carrier::read(&file(choice)).unwrap())
    }

    #[test]
    fn only_red_is_led_and_only_when_the_model_wants_to() {
        let usual = play(None, true).0;
        let (balls, led, s) = play(Some(Dribble::new(model(2))), true);
        assert!(!led.is_empty() && led.iter().all(|&i| i > env::TEAM));
        assert_ne!(balls, usual);
        assert!(s.state().dribble.unwrap().last.unwrap().choice == 2);
        // Asked as often, but the built-in play is always the choice.
        let (balls, led, s) = play(Some(Dribble::new(model(0))), true);
        assert!(led.is_empty() && s.state().dribble.unwrap().last.is_some());
        assert_eq!(balls, usual);
    }

    #[test]
    fn a_missing_late_or_unsupported_model_leaves_the_usual_play() {
        let usual = play(None, true).0;
        let (balls, _, s) = play(Some(Dribble::new(Err("no file".into()))), true);
        assert_eq!(balls, usual);
        assert_eq!(s.state().dribble.unwrap().reason.unwrap(), "no file");
        let mut slow = Dribble::new(model(2));
        slow.budget = Duration::ZERO;
        slow.faults = PATIENCE - 1;
        let (balls, _, s) = play(Some(slow), true);
        assert_eq!(balls, usual);
        assert!(s.dribble.unwrap().model.is_err());
        let plain = play(None, false).0;
        let (balls, _, s) = play(Some(Dribble::new(model(2))), false);
        assert_eq!(balls, plain);
        assert!(!s.state().dribble.unwrap().on);
    }
}
