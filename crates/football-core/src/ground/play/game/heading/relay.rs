//! Lay-offs with the head. The runner decides on the way to the ball, so the
//! stance already suits the pass. The teammate still has to get there.
use super::*;

/// Pace of the ball off a cushioned header (m/s).
const PACE: f32 = 9.5;
/// Height for a first-time shot (m), and the little effort of a cushion.
const VOLLEY: f32 = 0.9;
const SOFT: f32 = 1.65;
/// A lay-off has to be this much more likely to bring a goal.
const MARGIN: f32 = 0.01;
/// A lane closed by this much is not tried at all.
const CUT_OUT: f32 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Laid {
    pub mate: usize,
    pub kind: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in super::super) struct Relay {
    pub mate: usize,
    /// Height at which the teammate should meet the ball (m).
    pub height: f32,
    pub effort: f32,
}

impl Match {
    /// Where the ball should be headed, `left` seconds from now at `p`, to
    /// drop to the teammate. Lifted by what it falls on the way.
    pub(in super::super) fn relay_point(&self, k: Relay, p: V, left: f32) -> V {
        let q = self.players[k.mate];
        let mut flight = q.pos.distance(flat(p)) / PACE;
        let mut at = q.pos;
        for _ in 0..2 {
            at = q.pos + q.vel * (left + flight).min(0.9);
            flight = at.distance(flat(p)) / PACE;
        }
        self.field.clamp(at) + UP * (k.height + 4.905 * flight * flight)
    }

    /// What a lay-off is for: a ball set up nearby, one across the box, or
    /// one to the far post.
    fn relay_kind(&self, i: usize, p: V, q: V) -> &'static str {
        let f = self.field;
        let d = f.dir(i / f.n);
        let gap = q - flat(p);
        if p.x * q.x < 0. && gap.length() > 5. && q.distance(d * f.z) < 9. {
            "far_post"
        } else if gap.length() > 5. && gap.x.abs() > gap.z.abs() {
            "across"
        } else {
            "set_up"
        }
    }

    /// Note on the contact who the ball was meant for.
    pub(in super::super) fn relay_note(&self, i: usize, p: V) -> Option<Laid> {
        let k = self.intent[i]?;
        self.relayed[i].map(|(at, _)| Laid {
            mate: k.mate,
            kind: self.relay_kind(i, p, flat(at)),
        })
    }

    /// Take over ordered lay-offs, keep the target on the moving teammate
    /// and forget it once the header is over.
    pub(super) fn relay_headers(&mut self) {
        for i in 0..self.intent.len() {
            if !self.aerial(i / self.field.n, aerial::contest::ANGLE) {
                continue;
            }
            let clock = self.header_clock(i);
            let done = self.last == i && self.jump[i].is_none();
            let Some(t) = clock.filter(|_| !done) else {
                self.intent[i] = None;
                self.relayed[i] = None;
                continue;
            };
            if t >= -aim::LOCK {
                continue;
            }
            if let Some(c) = self.assisted_header(i) {
                let mate = i / self.field.n * self.field.n + c.mate;
                self.intent[i] = (c.act == Act::Pass && mate != i && c.mate < self.field.n)
                    .then_some(Relay {
                        mate,
                        height: match c.power {
                            Power::Usual | Power::Soft => 0.3,
                            Power::Firm => VOLLEY,
                            Power::Hard => 1.8,
                        },
                        effort: SOFT,
                    });
            }
            self.relayed[i] = self.intent[i].map(|k| {
                let p = self.sight.0 + self.sight.1 * -t;
                (self.relay_point(k, p, -t), k.effort)
            });
        }
    }

    /// Lay the ball off if a teammate is more likely to score than the
    /// runner. `left` seconds remain until the contact.
    pub(in super::super) fn choose_relay(&self, i: usize, left: f32) -> Option<Relay> {
        if !self.aerial(i / self.field.n, aerial::contest::RELAY) {
            return None;
        }
        self.best_mate(i, left)
            .filter(|&(value, own, _)| value > own + MARGIN)
            .map(|(_, _, k)| k)
    }

    /// The teammate most likely to score from a lay-off, with the chance of
    /// that and of the runner.
    pub(in super::super) fn best_mate(&self, i: usize, left: f32) -> Option<(f32, f32, Relay)> {
        if !self.ai_heading(i) {
            return None;
        }
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let goal = d * f.z;
        let (ball, v) = self.sight;
        let p = flat(ball + v * left);
        if p.distance(goal) > 20. {
            return None;
        }
        let course = flat(v).normalize_or(-d);
        let turn = |way: V| course.angle_between(way) / std::f32::consts::PI;
        let keeper = self.players[(1 - team) * f.n];
        let rivals = |lead: f32| {
            f.ids(1 - team)
                .skip(1)
                .filter(|&j| !f.gone(j))
                .map(move |j| self.players[j].pos + self.players[j].vel * lead)
        };
        // Closest a body comes to the line, from `from` to `to` along it.
        let shut = |way: V, from: f32, to: f32, lead: f32, near: f32, wide: f32| {
            rivals(lead)
                .map(|q| ((q - p).dot(way), q - p))
                .filter(|&(along, _)| along > from && along < to)
                .map(|(along, q)| smooth((near - (q - way * along).length()) / wide))
                .fold(0., f32::max)
        };
        let line = goal - p;
        let length = line.length();
        let way = line / length;
        let k = keeper.pos + keeper.vel * 0.3 - p;
        let aside = (k - way * k.dot(way).clamp(0., length)).length();
        let own = odds(&[
            (-1.57, 1.),
            (-0.87, length / 10.),
            (-0.45, (length / 10.).powi(2)),
            (1.43, turn(way)),
            (0.94, aside.min(3.) / 3.),
            (-0.36, shut(way, 0.3, length, 0.2, 0.9, 0.6)),
        ]);
        let offside = f.offside(team, p, &self.players);
        f.ids(team)
            .skip(1)
            .filter(|&j| j != i && !f.gone(j) && offside & (1 << j) == 0)
            .filter_map(|mate| {
                let q = self.players[mate];
                let at = q.pos + q.vel * (left + q.pos.distance(p) / PACE).min(0.9);
                let gap = at - p;
                let far = gap.length();
                if !(2.2..14.).contains(&far) {
                    return None;
                }
                let way = gap / far;
                let shut = shut(way, 0.5, far - 0.3, 0.3, 1.1, 0.7);
                if shut > CUT_OUT {
                    return None;
                }
                let room = rivals(0.4).map(|r| r.distance(at)).fold(4., f32::min);
                let value = odds(&[
                    (-1.98, 1.),
                    (0.24, far / 10.),
                    (-0.38, (at.distance(goal) / 10.).powi(2)),
                    (0.34, turn(way)),
                    (0.22, room / 4.),
                    (-0.33, shut),
                    (-0.31, keeper.pos.distance(at).min(10.) / 10.),
                ]);
                Some((value, mate))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(value, mate)| {
                let relay = Relay {
                    mate,
                    height: VOLLEY,
                    effort: SOFT,
                };
                (value, own, relay)
            })
    }
}

/// Logistic score of weighted features. Fitted on seeds 20700 to 20727 only.
fn odds(terms: &[(f32, f32)]) -> f32 {
    let x: f32 = terms.iter().map(|(w, x)| w * x).sum();
    1. / (1. + (-x).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: usize = 9;
    const MATE: usize = 8;

    /// A header eleven metres out, wide of goal, with one teammate free in
    /// front of it.
    fn fixture(flags: u16) -> Match {
        let mut m = Match::new(Options {
            size: 11,
            aerial_ai: flags,
            ..Default::default()
        });
        m.line_up_away(0, 14., 20.);
        let d = m.field.dir(0);
        let at = d * (m.field.z - 13.) + V::X * 11.;
        m.players[ME] = Runner::new(at, d, 0);
        m.players[MATE] = Runner::new(d * (m.field.z - 6.) + V::X * 2., d, 0);
        m.players[11] = Runner::new(d * (m.field.z - 1.) + V::X * 2., -d, 0);
        // Keeps the teammate onside.
        m.players[12] = Runner::new(d * (m.field.z - 2.) - V::X * 12., -d, 0);
        m.players[13] = Runner::new(d * (m.field.z - 2.) - V::X * 14., -d, 0);
        m.tick = 100;
        m.jump[ME] = Some(90);
        m.last = 7;
        let v = d * 9. - V::X * 6. - UP * 3.;
        m.sight = (at + UP * 2.3 - flat(v) * 0.22, v);
        m
    }

    #[test]
    fn a_free_mate_in_a_better_place_gets_it_and_nobody_else_does() {
        let on = AERIAL_AI | aerial::contest::RELAY;
        assert_eq!(fixture(on).choose_relay(ME, 0.22).unwrap().mate, MATE);
        assert!(fixture(AERIAL_AI).choose_relay(ME, 0.22).is_none());
        // Nobody there.
        let mut m = fixture(on);
        m.players[MATE].pos = V::ZERO;
        assert!(m.choose_relay(ME, 0.22).is_none());
        // Offside.
        let mut m = fixture(on);
        m.players[MATE].pos = m.field.dir(0) * (m.field.z - 0.6);
        assert!(m.choose_relay(ME, 0.22).is_none());
        // Someone in the way lowers the value of the pass.
        let mut m = fixture(on);
        let free = m.players[ME].pos.lerp(m.players[MATE].pos, 0.5);
        m.players[14].pos = free;
        assert!(m.choose_relay(ME, 0.22).is_none());
    }

    #[test]
    fn an_ordered_lay_off_follows_the_mate_and_ends_with_the_header() {
        let mut m = fixture(AERIAL_AI);
        m.live_control = true;
        m.assist[ME] = Some(Command {
            act: Act::Pass,
            mate: MATE,
            power: Power::Firm,
            ..Default::default()
        });
        m.lock_aims();
        let (first, _) = m.relayed[ME].unwrap();
        assert!(flat(first).distance(m.players[MATE].pos) < 0.1 && first.y > VOLLEY);
        assert_eq!(m.relay_note(ME, m.sight.0).unwrap().mate, MATE);
        m.players[MATE].pos.x -= 2.;
        m.lock_aims();
        assert!(m.relayed[ME].unwrap().0.x < first.x - 1.);
        // Kept without the key, dropped for a shot, over after the header.
        m.assist[ME] = None;
        m.lock_aims();
        assert!(m.relayed[ME].is_some());
        m.assist[ME] = Some(Command {
            act: Act::Shot,
            ..Default::default()
        });
        m.lock_aims();
        assert!(m.relayed[ME].is_none());
        m.jump[ME] = None;
        m.intent[ME] = Some(Relay {
            mate: MATE,
            height: 0.3,
            effort: SOFT,
        });
        m.lock_aims();
        assert!(m.intent[ME].is_none());
    }

    #[test]
    fn the_point_makes_up_for_the_fall_of_the_ball() {
        let m = fixture(AERIAL_AI);
        let p = m.players[ME].pos + UP * 2.;
        let k = Relay {
            mate: MATE,
            height: VOLLEY,
            effort: SOFT,
        };
        let to = m.relay_point(k, p, 0.) - p;
        let t = flat(to).length() / PACE;
        let drop = p.y + to.y - 4.905 * t * t;
        assert!((drop - VOLLEY).abs() < 0.05, "{drop}");
    }
}
