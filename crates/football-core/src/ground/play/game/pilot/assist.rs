//! Orders on top of the built-in tactics. An ordinary order replaces the
//! player's own reading of a cross, marking and aim. These only bend them: a
//! neutral order (`Command::default()`) plays exactly the built-in match.
//!
//! `across` and `ahead` shift the wanted spot, `jump` overrides the takeoff,
//! and `act`, `mate` and `power` aim a header. Kicks and `sprint` stay with
//! the tactics. Grip, momentum and contacts are the same for everybody.
use super::*;

/// Largest shift of a planned contact, and of any other run (m). The head
/// meets the ball within about 0.1 m, beyond that the contact is lost.
const CONTACT: f32 = 0.12;
const RUN: f32 = 2.5;

impl Match {
    fn shift(&self, i: usize, most: f32) -> V {
        self.assist[i].map_or(V::ZERO, |c| c.way(self.field.dir(i / self.field.n)) * most)
    }

    pub(in super::super) fn contact_shift(&self, i: usize) -> V {
        self.shift(i, CONTACT)
    }

    pub(in super::super) fn run_shift(&self, i: usize) -> V {
        self.shift(i, RUN)
    }

    pub(in super::super) fn jump_order(&self, i: usize) -> Jump {
        self.pilot[i]
            .or(self.assist[i])
            .map_or(Jump::Reflex, |c| c.jump)
    }

    /// An aim or effort that takes the place of the built-in header plan.
    pub(in super::super) fn assisted_header(&self, i: usize) -> Option<Command> {
        self.assist[i].filter(|c| {
            matches!(c.act, Act::Pass | Act::Shot) || c.power != Power::Usual || c.aim.is_some()
        })
    }

    pub(in super::super) fn header_order(&self, i: usize) -> Option<Command> {
        self.pilot[i].or_else(|| self.assisted_header(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use env::{Env, Start, TEAM};

    fn options(seed: u32) -> Options {
        Options {
            size: TEAM,
            seconds: 20,
            seed,
            aerial_ai: 61,
            ..Default::default()
        }
    }

    fn play(start: Start, seed: u32, order: Option<Command>) -> ResultData {
        let mut e = Env::new(options(seed), start, false).unwrap();
        while !e.done() {
            e.assist(&[order; 2 * TEAM]);
        }
        e.finish().outcome
    }

    #[test]
    fn neutral_orders_play_the_built_in_match() {
        for start in [
            Start::Header(3),
            Start::Header(4),
            Start::Corner,
            Start::Kickoff,
        ] {
            for seed in [5, 6] {
                let own = play(start, seed, None);
                assert_eq!(play(start, seed, Some(Command::default())), own);
                // Kicks and sprints belong to the tactics.
                let ignored = Command {
                    sprint: true,
                    act: Act::Cross,
                    ..Default::default()
                };
                assert_eq!(play(start, seed, Some(ignored)), own);
            }
        }
    }

    #[test]
    fn shifts_are_bounded_and_seen_from_the_own_side() {
        let mut m = Match::new(options(1));
        for half in [0, 1] {
            m.field.half = half;
            for i in [9, 20] {
                m.assist[i] = Some(Command {
                    across: 30.,
                    ahead: 40.,
                    ..Default::default()
                });
                let d = m.field.dir(i / TEAM);
                assert!((m.contact_shift(i).length() - CONTACT).abs() < 1e-5);
                assert!((m.contact_shift(i).dot(d) - 0.8 * CONTACT).abs() < 1e-5);
                assert!((m.run_shift(i).length() - RUN).abs() < 1e-5);
            }
        }
        assert_eq!(m.contact_shift(3), V::ZERO);
    }

    #[test]
    fn each_part_of_an_order_reaches_the_player() {
        let own = play(Start::Header(3), 5, None);
        for order in [
            Command {
                ahead: -1.,
                ..Default::default()
            },
            Command {
                jump: Jump::Stay,
                ..Default::default()
            },
            Command {
                power: Power::Soft,
                ..Default::default()
            },
        ] {
            assert_ne!(play(Start::Header(3), 5, Some(order)), own, "{order:?}");
        }
        let mut m = Match::new(options(1));
        m.assist[9] = Some(Command {
            act: Act::Pass,
            mate: 7,
            ..Default::default()
        });
        assert!(m.heading_plan(9, m.players[9].pos + UP * 1.8).is_none());
        // Full control still has the last word.
        m.pilot[9] = Some(Command {
            jump: Jump::Stay,
            ..Default::default()
        });
        assert_eq!(m.header_order(9), m.pilot[9]);
        assert_eq!(m.jump_order(9), Jump::Stay);
    }
}
