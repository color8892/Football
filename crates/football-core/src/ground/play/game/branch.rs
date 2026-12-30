//! Headers at goal replayed from one and the same moment of a match. Every
//! branch shares the past up to the start of the header, so a difference
//! can only come from the target. An evaluation tool, never used in play.
use super::*;

/// Start of the comparison before the expected contact (s). The neck has
/// not begun its swing.
const LEAD: f32 = 0.30;
/// Attempts from farther out are not headers at goal (m).
const RANGE: f32 = 15.;
/// A player starts at most one attempt in this time.
const APART: u32 = HZ;

/// Where a branch tries to send the ball.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Usual,
    /// Across the goal from the attacker's left (-1) to right (1) post, and
    /// height at the line (m). Below zero the ball should bounce first.
    Point(f32, f32),
    /// Another set of `aerial_ai`, from the delivery on.
    Flags(u16),
    /// Head it to where this teammate will be, at a height and an effort.
    Mate(usize, f32, f32),
    /// The usual plan, from the delivery on.
    Service,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Body {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Event {
    pub tick: u32,
    pub player: usize,
    /// +1 or -1: the direction of attack along z.
    pub dir: f32,
    pub goal_z: f32,
    pub meet_s: f32,
    pub ball: Body,
    pub face: [f32; 3],
    pub balance: f32,
    pub players: Vec<Body>,
    pub branches: Vec<Outcome>,
}

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    /// The attempt itself, if this player headed the ball first.
    pub header: Option<Header>,
    /// First touch after the header: player, part and action.
    pub next: Option<(usize, &'static str, &'static str)>,
    pub goal: bool,
    pub conceded: bool,
    /// The chain after the header, as (tick, player, action).
    pub chain: Vec<(u32, usize, &'static str)>,
    /// Whether the side has the ball two seconds after the header.
    pub kept: Option<bool>,
    /// Teammate and height of a tried lay-off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mate: Option<(usize, f32, f32)>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Header {
    pub player: usize,
    pub tick: u32,
    pub ball: [f32; 3],
    pub before: [f32; 3],
    pub after: [f32; 3],
    pub normal: Option<[f32; 3]>,
    pub zone: &'static str,
    pub technique: Option<&'static str>,
    pub target: Option<[f32; 3]>,
    /// Where the free flight, bounces included, meets the goal line.
    pub line: Option<[f32; 2]>,
}

/// Goal-line crossing of the ball if nobody else touches it.
fn crossing(mut p: V, mut v: V, mut w: V, goal: f32) -> Option<[f32; 2]> {
    for _ in 0..4 * HZ {
        v += (super::super::super::super::flight::acceleration(v, w) - UP * 9.81) * DT;
        w *= 1. / (1. + 0.18 * DT);
        let q = p + v * DT;
        if (p.z - goal) * (q.z - goal) <= 0. && p.z != q.z {
            let at = p.lerp(q, (goal - p.z) / (q.z - p.z));
            return Some([at.x, at.y]);
        }
        p = q;
        if p.y < R && v.y < 0. {
            p.y = R;
            v = if v.y < -0.6 {
                V::new(v.x * 0.85, -v.y * 0.48, v.z * 0.85)
            } else {
                flat(v) * (1. - 0.4 * DT)
            };
        }
    }
    None
}

impl Match {
    fn attempt(&self, i: usize) -> Option<f32> {
        let f = self.field;
        if i.is_multiple_of(f.n) || f.gone(i) || self.halt.is_some() || self.dead.is_some() {
            return None;
        }
        let d = f.dir(i / f.n);
        let r = self.players[i];
        let near = r.pos.distance(d * f.z) < RANGE && f.z - r.pos.dot(d) > 0.5;
        let t = self.header_clock(i)?;
        (near && (-LEAD..-0.12).contains(&t)).then_some(t)
    }
}

impl Match {
    /// Where teammate `j` can be when a header of player `i` gets there.
    fn meeting(&self, i: usize, j: usize, effort: f32) -> V {
        let left = self.header_clock(i).map_or(0., |t| (-t).max(0.));
        let p = flat(self.sight.0 + self.sight.1 * left);
        let q = self.players[j];
        let flight = q.pos.distance(p) / (7. + 0.6 * effort);
        q.pos + q.vel * (left + flight).min(0.9)
    }

    /// Every teammate that could be served, at the feet, for a volley and
    /// for another header.
    fn mates(&self, i: usize) -> Vec<Target> {
        let f = self.field;
        let team = i / f.n;
        let p = self.players[i].pos;
        let offside = f.offside(team, p, &self.players);
        f.ids(team)
            .skip(1)
            .filter(|&j| j != i && !f.gone(j) && offside & (1 << j) == 0)
            .filter(|&j| (2.2..14.).contains(&self.meeting(i, j, 3.).distance(p)))
            .flat_map(|j| {
                [(0.3, 1.65), (0.9, 1.65), (1.8, 1.65)]
                    .map(|(height, effort)| Target::Mate(j, height, effort))
            })
            .collect()
    }

    /// A cross on its way to a runner in front of goal, on its first tick.
    fn delivery(&self, i: usize) -> Option<f32> {
        let f = self.field;
        let a = self.approach_for(i)?.attempt;
        let near = self.players[i].pos.distance(f.dir(i / f.n) * f.z) < RANGE + 5.;
        (near && a.tick + 1 >= self.tick).then_some((self.tick as f32 - a.meet as f32) * DT)
    }
}

impl Sim {
    fn body(p: V, v: V) -> Body {
        Body {
            pos: p.to_array(),
            vel: v.to_array(),
        }
    }

    fn run_branch(&self, i: usize, target: Target, seconds: f32) -> Outcome {
        let mut s = self.fork();
        let f = s.m.field;
        let team = i / f.n;
        let d = f.dir(team);
        match target {
            Target::Usual | Target::Service => {}
            Target::Point(x, y) => {
                s.m.placed[i] = Some(d * f.z + V::X * (x * 3.35 * d.z) + UP * y);
            }
            Target::Flags(flags) => s.m.aerial_ai = [flags; 2],
            Target::Mate(j, height, effort) => {
                s.m.intent[i] = Some(heading::Relay {
                    mate: j,
                    height,
                    effort,
                });
            }
        }
        let services = matches!(target, Target::Flags(_) | Target::Service);
        let (score, seen) = (s.m.data.score, s.m.data.contacts.len());
        let (mut header, mut kept) = (None, None);
        let until = s.tick + (seconds * HZ as f32) as u32;
        while !s.done() && s.tick < until && s.m.data.score == score {
            s.advance();
            if header.is_none() {
                let hits = &s.m.data.contacts[seen..];
                header = hits
                    .first()
                    .filter(|c| c.action == "header")
                    .map(|c| c.tick);
            }
            if header.is_some_and(|t| s.tick == t + 2 * HZ) {
                kept = Some(s.m.owner.unwrap_or(s.m.last) / f.n == team);
            }
        }
        let mut out = Outcome {
            goal: s.m.data.score[team] > score[team],
            conceded: s.m.data.score[1 - team] > score[1 - team],
            mate: match target {
                Target::Mate(j, height, effort) => Some((j, height, effort)),
                _ => None,
            },
            kept,
            ..Default::default()
        };
        let hits = &s.m.data.contacts[seen..];
        if let Some(c) = hits.first().filter(|c| {
            c.action == "header" && (c.player == i || services && c.player / f.n == team)
        }) {
            let h = c.heading;
            let spin = h
                .and_then(|h| h.impact)
                .map_or(V::ZERO, |x| V::from_array(x.spin_after));
            let (p, v) = (V::from_array(c.ball), V::from_array(c.after));
            out.header = Some(Header {
                player: c.player,
                tick: c.tick,
                ball: c.ball,
                before: c.before,
                after: c.after,
                normal: h.and_then(|h| h.normal),
                zone: h.map_or("", |h| h.zone),
                technique: h.and_then(|h| h.technique),
                target: h.and_then(|h| h.impact).and_then(|x| x.target),
                line: crossing(p, v, spin, d.z * f.z),
            });
            out.chain = hits[1..]
                .iter()
                .take(8)
                .map(|c| (c.tick, c.player, c.action))
                .collect();
            out.next = hits.get(1).map(|c| (c.player, c.part, c.action));
        }
        out
    }

    fn event(&self, i: usize, t: f32, targets: &[Target], seconds: f32) -> Event {
        let m = &self.m;
        let mut base = self.fork();
        // Only the last few contacts matter to play. Copying all of them
        // for every branch would dominate the run.
        let old = base.m.data.contacts.len().saturating_sub(40);
        base.m.data.contacts.drain(..old);
        let d = m.field.dir(i / m.field.n);
        // Without a header by this player the target does not matter.
        let mut branches = vec![base.run_branch(i, targets[0], seconds)];
        if branches[0].header.is_some() || matches!(targets[0], Target::Flags(_) | Target::Service)
        {
            branches.extend(targets[1..].iter().map(|&t| base.run_branch(i, t, seconds)));
            if matches!(targets[0], Target::Service) {
                let mates = base.m.mates(i);
                branches.extend(mates.iter().map(|&t| base.run_branch(i, t, seconds)));
            }
        }
        Event {
            tick: self.tick,
            player: i,
            dir: d.z,
            goal_z: m.field.z,
            meet_s: -t,
            ball: Self::body(self.ball().translation(), self.ball().linvel()),
            face: m.players[i].face.to_array(),
            balance: m.players[i].balance,
            players: m.players.iter().map(|r| Self::body(r.pos, r.vel)).collect(),
            branches,
        }
    }
}

/// Play a match, or the practice `drill`, and branch every header at goal.
pub fn headers(
    c: Options,
    drill: Option<env::Start>,
    targets: &[Target],
    seconds: f32,
) -> Result<Vec<Event>, &'static str> {
    if targets.is_empty() {
        return Err("at least one target");
    }
    let mut events = Vec::new();
    let mut last = vec![None::<u32>; 2 * c.size];
    let mut look = |s: &Sim| {
        for (i, last) in last.iter_mut().enumerate() {
            let services = matches!(targets[0], Target::Flags(_) | Target::Service);
            let start = if services {
                s.m.delivery(i)
            } else {
                s.m.attempt(i)
            };
            if let Some(t) = start
                && last.is_none_or(|l| s.tick >= l + APART)
            {
                *last = Some(s.tick);
                events.push(s.event(i, t, targets, seconds));
            }
        }
    };
    if let Some(start) = drill {
        let mut e = env::Env::new(c, start, false)?;
        while !e.done() {
            e.step(&[None; 2 * env::TEAM]);
            look(e.sim());
        }
    } else {
        let mut s = Sim::new(c)?;
        while !s.done() {
            s.advance();
            look(&s);
        }
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fork_continues_exactly_like_the_match_it_came_from() {
        let c = Options {
            size: 11,
            seconds: 60,
            seed: 5,
            aerial_ai: 61,
            ..Default::default()
        };
        let mut a = Sim::new(c).unwrap();
        for _ in 0..1500 {
            a.advance();
        }
        let mut b = a.fork();
        for _ in 0..3000 {
            a.advance();
            b.advance();
        }
        assert_eq!(a.ball().translation(), b.ball().translation());
        assert!(a.m.data == b.m.data);
    }

    #[test]
    fn branches_share_the_attempt_and_differ_in_the_target() {
        let c = Options {
            size: 11,
            seconds: 12,
            seed: 3,
            aerial_ai: 61,
            ..Default::default()
        };
        let t = [
            Target::Usual,
            Target::Usual,
            Target::Point(-0.9, 0.5),
            Target::Point(0.9, 0.5),
        ];
        let found = headers(c, Some(env::Start::Header(1)), &t, 2.).unwrap();
        assert!(!found.is_empty());
        let mut apart = 0;
        for e in &found {
            if e.branches[0].header.is_none() {
                assert_eq!(e.branches.len(), 1);
                continue;
            }
            assert_eq!(e.branches[0], e.branches[1]);
            if let (Some(l), Some(r)) = (&e.branches[2].header, &e.branches[3].header) {
                assert!(l.tick.abs_diff(r.tick) <= 3);
                apart += u32::from((l.after[0] - r.after[0]).abs() > 0.5);
            }
        }
        assert!(apart > 0);
    }
}
