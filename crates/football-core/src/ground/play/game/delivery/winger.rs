//! A service chosen by a model for the winger on the ball: when to kick,
//! what flight, which area and how hard. Only the order is stored. The usual
//! dribble goes on until then and the boot still has to meet the ball.
use super::*;

/// Latest release after the choice (s).
pub const WAIT: f32 = 1.5;
/// An order the feet cannot carry out is dropped after this time.
const PATIENCE: u32 = 3 * HZ / 2;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Flight {
    Style(CrossStyle),
    Cutback,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Serve {
    /// Time until the kick (s).
    delay: f32,
    flight: Flight,
    /// 0 near post, 1 centre, 2 far post.
    area: usize,
    /// Pace of the flight against the usual one.
    pace: f32,
}

impl Serve {
    /// `flight` counts driven, half, inswing, outswing, lofted, cutback.
    pub fn new(delay: f32, flight: usize, area: usize, pace: f32) -> Option<Self> {
        let flight = match flight {
            0 => Flight::Style(CrossStyle::Driven),
            1 => Flight::Style(CrossStyle::Half),
            2 => Flight::Style(CrossStyle::Inswing),
            3 => Flight::Style(CrossStyle::Outswing),
            4 => Flight::Style(CrossStyle::Lofted),
            5 => Flight::Cutback,
            _ => return None,
        };
        ((0. ..=WAIT).contains(&delay) && area < 3 && (0.8..=1.2).contains(&pace)).then_some(Self {
            delay,
            flight,
            area,
            pace,
        })
    }
}

/// An order on its way to the boot of one player.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Booked {
    player: usize,
    serve: Serve,
    due: u32,
}

impl Match {
    /// Whether this player is on the ball on the wing and free to cross.
    pub(in super::super) fn may_serve(&self, i: usize, ball: V) -> bool {
        let f = self.field;
        let team = i / f.n;
        self.full_physics
            && self.realistic_physics
            && f.n == 11
            && self.owner == Some(i)
            && !i.is_multiple_of(f.n)
            && !self.held
            && self.booked.is_none()
            && self.strike.is_none()
            && self.pilot[i].is_none()
            && self.halt.is_none()
            && self.dead.is_none()
            && f.flank(team, flat(ball)).is_some()
            && (0.5..32.).contains(&(f.z - ball.dot(f.dir(team))))
    }

    pub(in super::super) fn book(&mut self, i: usize, ball: V, serve: Serve) -> bool {
        let may = self.may_serve(i, ball);
        if may {
            self.booked = Some(Booked {
                player: i,
                serve,
                due: self.tick + (serve.delay * HZ as f32) as u32,
            });
        }
        may
    }

    pub(in super::super) fn booked_by(&self, i: usize) -> bool {
        self.booked.is_some_and(|b| b.player == i)
    }

    /// Drop an order that somebody else, a whistle or the feet overtook.
    pub(in super::super) fn check_booked(&mut self) {
        self.booked = self.booked.filter(|b| {
            self.owner.is_none_or(|o| o == b.player)
                && self.halt.is_none()
                && self.dead.is_none()
                && self.tick < b.due + PATIENCE
        });
    }

    /// The kick of a pending order. Until it is due the player keeps the ball.
    pub(in super::super) fn serve_booked(&mut self, i: usize, p: V) -> bool {
        let Some(b) = self.booked.filter(|b| b.player == i) else {
            return false;
        };
        if self.tick >= b.due
            && self.strike.is_none()
            && self.players[i].pos.distance(flat(p)) < 0.54
            && let Some(zone) = self.booked_order(flat(p), i).map(|o| o.zone)
        {
            let f = self.field;
            let illegal = f.offside(i / f.n, flat(p), &self.players);
            let lead = |j: usize| self.players[j].pos + self.players[j].vel * 0.44;
            let to = f
                .ids(i / f.n)
                .skip(1)
                .filter(|&j| j != i && !f.gone(j) && illegal & (1 << j) == 0)
                .min_by(|&a, &b| lead(a).distance(zone).total_cmp(&lead(b).distance(zone)));
            if let Some(j) = to {
                let plan = Plan {
                    kind: "cross",
                    target: zone,
                    receiver: Some(j),
                };
                self.strike = Some((i, plan, self.tick));
            }
        }
        true
    }

    pub(super) fn booked_order(&self, from: V, player: usize) -> Option<manual::WingOrder> {
        let serve = self.booked.filter(|b| b.player == player)?.serve;
        let f = self.field;
        let team = player / f.n;
        let d = f.dir(team);
        let flank = f.flank(team, flat(from))?;
        let k = serve.area;
        let (kind, x, depth, mut profile) = match serve.flight {
            Flight::Style(kind) => (
                kind,
                [3.2, 0., -4.8][k],
                [5.5, 9., 6.5][k],
                kind.profile(true),
            ),
            Flight::Cutback => (
                CrossStyle::Driven,
                [4., 0., -4.][k],
                // Behind the winger, never forward.
                (f.z - from.dot(d) + 3.).max([11., 14., 12.][k]),
                Profile {
                    pace: 23.,
                    hang: 0.58,
                    height: 0.45,
                    lead: 0.,
                    top: -7.,
                    curl: 0.,
                },
            ),
        };
        profile.pace *= serve.pace;
        profile.hang /= serve.pace;
        let zone = f.clamp(d * (f.z - depth) + V::X * (flank * x));
        Some(manual::WingOrder {
            kind,
            zone,
            profile,
        })
    }
}

/// What became of one choice, from the moment it was made. `None` as the
/// choice leaves the ball to the built-in tactics.
pub const OUTCOMES: [&str; 11] = [
    "struck", "first", "headed", "cut_out", "shot", "goal", "points", "conceded", "kept",
    "stopped", "direct",
];

impl Sim {
    /// Play one choice on in a copy, up to a goal, a whistle or the end of
    /// the time. An evaluation tool, never used in play.
    pub(in super::super) fn try_serve(&self, serve: Option<Serve>, seconds: f32) -> [f32; 11] {
        let mut s = self.fork();
        let mut out = [0.; 11];
        let Some(i) = s.m.owner else { return out };
        let team = i / s.m.field.n;
        let ball = s.ball().translation();
        if let Some(serve) = serve
            && !s.m.book(i, ball, serve)
        {
            return out;
        }
        let data = &mut s.m.data;
        let old = data.contacts.len();
        let (score, shots, headed) = (
            data.score,
            data.shots[team],
            data.mechanics.headed_goals[team],
        );
        let until = s.tick + (seconds * HZ as f32) as u32;
        while !s.done() && s.tick < until && s.m.data.score == score {
            s.advance();
            if s.next.is_some() || s.m.dead.is_some() || s.m.halt.is_some() {
                out[9] = f32::from(s.m.data.score == score);
                break;
            }
        }
        let data = &s.m.data;
        let hits = &data.contacts[old..];
        if let Some(k) = hits
            .iter()
            .position(|c| c.player == i && matches!(c.action, "cross" | "cutback"))
        {
            out[0] = 1.;
            if let Some(c) = hits[k + 1..].first() {
                out[1] = f32::from(c.player / s.m.field.n == team);
                out[2] = f32::from(out[1] > 0. && c.action == "header");
                out[3] = 1. - out[1];
            }
            // Straight in from the wing, or off an opponent. No teammate met it.
            let met = hits[k + 1..].iter().any(|c| c.player / s.m.field.n == team);
            out[10] = f32::from(!met && s.m.data.score[team] > score[team]);
        }
        let more = data.score[team] - score[team];
        out[5] = f32::from(more > 0);
        out[4] = f32::from(data.shots[team] > shots || more > 0);
        out[6] = more as f32;
        debug_assert!(data.mechanics.headed_goals[team] >= headed);
        out[7] = (data.score[1 - team] - score[1 - team]) as f32;
        out[8] = f32::from(s.m.owner.unwrap_or(s.m.last) / s.m.field.n == team);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::env::{Env, Start};
    use super::*;

    fn practice(seed: u32, level: u8) -> Env {
        let c = Options {
            size: 11,
            seconds: 60,
            seed,
            blue: Style::Wide,
            aerial_ai: 317,
            ..Default::default()
        };
        Env::new(c, Start::Wing(level), false).unwrap()
    }

    #[test]
    fn invalid_orders_are_refused() {
        assert!(Serve::new(0., 0, 0, 1.).is_some());
        for (d, f, a, p) in [
            (-0.1, 0, 0, 1.),
            (WAIT + 0.1, 0, 0, 1.),
            (f32::NAN, 0, 0, 1.),
            (0., 6, 0, 1.),
            (0., 0, 3, 1.),
            (0., 0, 0, 1.5),
        ] {
            assert!(Serve::new(d, f, a, p).is_none());
        }
    }

    #[test]
    fn every_flight_leaves_a_boot_and_comes_down_as_ordered() {
        for level in 1..=3 {
            let mut struck = [0; 6];
            for seed in 0..12 {
                for (flight, struck) in struck.iter_mut().enumerate() {
                    let mut e = practice(400 + seed, level);
                    let serve = Serve::new(0.2, flight, 1, 1.).unwrap();
                    assert!(e.serve(0, serve));
                    // A second order cannot replace the first one.
                    assert!(!e.serve(0, serve));
                    let tick = e.game().tick;
                    for _ in 0..14 {
                        e.step(&[None; 22]);
                    }
                    let m = e.game();
                    if let Some(c) = m.data.open_crosses.first() {
                        *struck += 1;
                        assert!(c.tick >= tick + 24, "kicked before it was due");
                        assert!(m.booked.is_none());
                        assert!(m.data.contacts.iter().any(|k| {
                            k.tick == c.tick && k.player == c.player && k.action == "cross"
                        }));
                        let height = c.target[1];
                        assert!(match flight {
                            0 | 5 => height < 1.,
                            1 => (1. ..1.5).contains(&height),
                            _ => height > 1.9,
                        });
                    }
                }
            }
            assert!(struck.iter().all(|&n| n >= 8), "{level} {struck:?}");
        }
    }

    #[test]
    fn a_copy_tells_what_the_order_then_does() {
        let mut e = practice(77, 3);
        let serve = Serve::new(0., 2, 0, 1.).unwrap();
        let said = e.try_serves(&[Some(serve), None], 1.);
        assert_eq!(said, e.try_serves(&[Some(serve), None], 1.));
        assert!(e.game().booked.is_none() && e.serve(0, serve));
        for _ in 0..10 {
            e.step(&[None; 22]);
        }
        let struck = !e.game().data.open_crosses.is_empty();
        assert_eq!(said[0][0] > 0., struck);
    }

    #[test]
    fn practice_starts_mirror_and_nobody_waits_offside() {
        let mut sides = [0; 2];
        for seed in 0..40 {
            let e = practice(900 + seed, 1 + (seed % 3) as u8);
            let m = e.game();
            let f = m.field;
            let i = m.owner.unwrap();
            assert_eq!(i, 8);
            sides[usize::from(m.players[i].pos.x > 0.)] += 1;
            assert_eq!(f.offside(0, m.players[i].pos, &m.players) & 0x7fe, 0);
        }
        assert!(sides[0] > 8 && sides[1] > 8, "{sides:?}");
    }
}
