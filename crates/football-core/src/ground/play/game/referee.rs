//! Cards, players leaving the pitch and substitutes. The figures are game
//! parameters, not measurements.
use super::*;
use skills::chance;

/// Players a team may lose. Without seven the match is over.
const LOST: u32 = 4;
const SUBS: u32 = 5;
const WINDOWS: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Card {
    Yellow,
    Red,
}
/// What the referee keeps in the book.
#[derive(Clone, Default)]
pub(super) struct Notes {
    /// Shown when play stops.
    pub due: Vec<(usize, Card)>,
    pub booked: u32,
    pub fouls: Vec<u32>,
    /// Off at the next restart.
    pub leaving: Vec<usize>,
    pub subs: [u32; 2],
    pub windows: [u32; 2],
    pub last: [u32; 2],
    /// Seconds to be added to this half.
    pub lost: u32,
}
impl Pitch {
    /// Everybody of a team, also those sent off.
    pub fn all(self, team: usize) -> std::ops::Range<usize> {
        team * self.n..(team + 1) * self.n
    }
    pub fn gone(self, i: usize) -> bool {
        (self.out | self.away) & (1 << i) != 0
    }
    pub fn lost(self, team: usize) -> u32 {
        self.all(team).filter(|&i| self.out & (1 << i) != 0).count() as u32
    }
    /// The player who fills a position of the formation.
    pub fn at(self, team: usize, post: usize) -> usize {
        self.all(team)
            .find(|&i| self.posts[i] as usize == post)
            .expect("every post is taken")
    }
    /// Positions given up one after the other, then the midfield that stays.
    fn cut(self, team: usize) -> ([usize; 4], [usize; 5]) {
        if self.shapes[team] == 442 {
            ([9, 6, 5, 8], [9, 5, 6, 7, 8])
        } else {
            ([8, 10, 5, 7], [8, 5, 6, 7, 10])
        }
    }
    /// Place in a formation that is `lost` players short: always a back four
    /// and one striker, with the midfield closing up.
    pub fn short(self, team: usize, post: usize, lost: u32) -> Option<(f32, f32)> {
        let (cut, middle) = self.cut(team);
        let cut = &cut[..(lost as usize).min(4)];
        if lost == 0 || post < 5 || cut.contains(&post) {
            return None;
        }
        let rest: Vec<_> = middle.iter().filter(|k| !cut.contains(k)).collect();
        let Some(k) = rest.iter().position(|&&k| k == post) else {
            return Some((0., -0.045));
        };
        Some(match rest.len() {
            4 => [(-0.76, -0.2), (-0.25, -0.32), (0.25, -0.32), (0.76, -0.2)][k],
            3 => [(-0.45, -0.25), (0., -0.34), (0.45, -0.25)][k],
            2 => [(-0.25, -0.3), (0.25, -0.3)][k],
            _ => (0., -0.3),
        })
    }
    /// Take a player off. Somebody moves back if a defender is missing, and
    /// the position given up is one further forward.
    pub fn dismiss(&mut self, i: usize) {
        let team = i / self.n;
        let spare = self.cut(team).0[self.lost(team) as usize];
        self.out |= 1 << i;
        if (self.posts[i] as usize) < 5 {
            let x = self.anchor(i).x;
            let near = self
                .ids(team)
                .filter(|&j| (5..8).contains(&self.posts[j]))
                .min_by(|&a, &b| {
                    let gap = |j: usize| (self.anchor(j).x - x).abs();
                    gap(a).total_cmp(&gap(b))
                });
            if let Some(j) = near {
                self.posts.swap(i, j);
            }
        }
        let j = self.at(team, spare);
        self.posts.swap(i, j);
    }
    /// Beside the pitch, out of everybody's way.
    pub fn bench(self, i: usize) -> V {
        V::X * (self.x + 9.) * sign(i / self.n) + V::Z * (4. + (i % self.n) as f32 * 1.2)
    }
}
impl Match {
    fn cards(&self) -> bool {
        self.field.n == 11
    }
    pub(super) fn booked(&self, i: usize) -> bool {
        self.notes.booked & (1 << i) != 0
    }
    /// Keep the two runners as they were before the impulse.
    pub(super) fn offence(&mut self, by: usize, victim: usize, a: Runner, b: Runner) {
        let hit = rules::closing(a, b);
        let f = self.field;
        self.data.mechanics.fouls[by / f.n] += 1;
        self.notes.fouls[by] += 1;
        if !self.cards() {
            return;
        }
        let card = if self.composure {
            self.assess_charge(by, victim, a, b, hit)
        } else {
            self.judge(by, victim, hit)
        };
        if let Some(card) = card {
            self.notes.due.push((by, card));
        }
        self.collision(victim, hit, card.is_some());
    }
    // Use the pre-impact velocities. A head-on closing speed of 10 m/s
    // can come from two ordinary runs or one player launching into another.
    fn assess_charge(
        &self,
        by: usize,
        victim: usize,
        a: Runner,
        b: Runner,
        hit: f32,
    ) -> Option<Card> {
        let axis = (b.pos - a.pos).normalize_or_zero();
        let drive = a.vel.dot(axis);
        let rear = b.face.dot(axis) > 0.6;
        let (p, v) = self.sight;
        let ball = flat(p);
        let reachable = p.y < 0.75
            && ball.distance(a.pos) <= 0.88
            && (ball - a.pos).dot(a.vel) > 0.
            && (!rear || (ball - a.pos).dot(axis) < 0.35);
        let uncontrolled = a.balance < 0.65;
        // Excessive force remains a dismissal even in the area or if the
        // ball was within reach. Do not use the victim's speed alone.
        let violent = drive > 6.2
            && (hit > 12.5
                || hit > 9.5 && (uncontrolled || drive > 0.62 * hit && !reachable)
                || rear && hit > 6.2 && !reachable);
        if violent {
            return Some(Card::Red);
        }

        let f = self.field;
        let team = victim / f.n;
        let d = f.dir(team);
        let goal = d * f.z - b.pos;
        let toward = goal.normalize_or(d);
        // Last touch alone includes blocks and passes already on their way
        // to somebody else. Require control and a continuing run on goal.
        let control = self.owner == Some(victim) || self.trial.is_some_and(|t| t.0 == victim);
        if control
            && p.y < 1.
            && ball.distance(b.pos) < 1.5
            && flat(v - b.vel).length() < 6.
            && b.vel.dot(toward) > 2.
            && b.vel.dot(d) > 1.5
            && goal.length() < 40.
        {
            let cover = f
                .ids(1 - team)
                .skip(1)
                .filter(|&j| {
                    if j == by {
                        return false;
                    }
                    let gap = self.players[j].pos - b.pos;
                    let ahead = gap.dot(toward);
                    ahead > 0.
                        && ahead < goal.length()
                        && gap.dot(side(toward)).abs() < (2. + 0.6 * ahead).min(11.)
                })
                .count();
            let penalty = f.foul(team, b.pos).kind == "penalty";
            let obvious = cover == 0 && goal.length() < 31. && toward.dot(d) > 0.72;
            if obvious {
                return Some(if penalty && reachable {
                    Card::Yellow
                } else {
                    Card::Red
                });
            }
            if cover < 2 && !penalty {
                return Some(Card::Yellow);
            }
        }
        // Apply the same standard after a caution. A new reckless challenge
        // warrants a second yellow; a minor foul doesn't inherit the first
        // caution's entire history of persistent infringements.
        let reckless = (hit > 9.5 && drive > 4.5)
            || (drive > 5.8 && hit > 6.5 && (!reachable || uncontrolled))
            || (rear && hit > 5. && drive > 5. && !reachable);
        (reckless || self.notes.fouls[by] >= 4).then_some(Card::Yellow)
    }

    pub(super) fn judge(&self, by: usize, victim: usize, hit: f32) -> Option<Card> {
        let f = self.field;
        let team = victim / f.n;
        let d = f.dir(team);
        let r = self.players[victim];
        let depth = r.pos.dot(d);
        // Defenders who could still have stopped the attack.
        let cover = f
            .ids(1 - team)
            .skip(1)
            .filter(|&j| j != by)
            .filter(|&j| {
                let gap = self.players[j].pos - r.pos;
                gap.dot(d) > 0. && gap.x.abs() < 12.
            })
            .count();
        let ball = self.last / f.n == team && flat(self.sight.0).distance(r.pos) < 2.5;
        let chase = ball && depth > 0.1 * f.z && r.vel.dot(d) > 2.;
        let penalty = f.foul(team, r.pos).kind == "penalty";
        if hit > 9.5 || chase && cover == 0 && r.pos.x.abs() < 18. && !penalty {
            return Some(Card::Red);
        }
        let odds = 0.04
            + (hit - 5.).max(0.) * 0.08
            + if chase && cover < 3 { 0.35 } else { 0. }
            + (self.notes.fouls[by].saturating_sub(2)) as f32 * 0.15;
        // Nobody is sent off for a trifle.
        let odds = odds * if self.booked(by) { 0.4 } else { 1. };
        (chance(self.tick, by, 21) < odds).then_some(Card::Yellow)
    }
    /// Play has stopped: out come the cards.
    pub(super) fn show_cards(&mut self, p: V) {
        for (i, card) in std::mem::take(&mut self.notes.due) {
            let team = i / self.field.n;
            if self.notes.leaving.contains(&i) || self.field.gone(i) {
                continue;
            }
            self.notes.lost += 20;
            let second = card == Card::Yellow && self.booked(i);
            if card == Card::Yellow {
                self.notes.booked |= 1 << i;
                if self.composure {
                    self.notes.fouls[i] = 0;
                }
                self.data.mechanics.yellows[team] += 1;
                self.log("yellow", team, Some(i), None, p);
            }
            let left = self.field.lost(team) + self.notes.off(team, self.field.n);
            if card == Card::Red || second {
                self.data.mechanics.reds[team] += 1;
                self.log("red", team, Some(i), None, p);
                if left < LOST {
                    self.notes.leaving.push(i);
                } else {
                    self.abandon(team);
                }
            }
        }
    }
    /// Players who were sent off go, and those who are tired are replaced.
    pub(super) fn change_players(&mut self, kind: &str) {
        self.laws.entry = false;
        for i in std::mem::take(&mut self.notes.leaving) {
            self.leave(i);
        }
        self.treat();
        self.come_back(false);
        if !self.full || self.decider || kind == "penalty" || self.tick * 5 < self.length * 3 {
            return;
        }
        let (subs, windows) = self.quota();
        for team in 0..2 {
            let n = &self.notes;
            let used = n.windows[team];
            if n.subs[team] >= subs || used >= windows || self.tick < n.last[team] + 480 * HZ {
                continue;
            }
            // The last window takes everybody who is left.
            let many = if used + 1 == windows { subs } else { 2 }.min(subs - n.subs[team]);
            // A booked player is one tackle away from leaving ten.
            let left =
                |i: usize| self.data.fitness[i].energy - if self.booked(i) { 0.08 } else { 0. };
            let mut tired: Vec<_> = self
                .field
                .ids(team)
                .skip(1)
                .filter(|&i| left(i) < 0.74)
                .collect();
            tired.sort_by(|&a, &b| left(a).total_cmp(&left(b)));
            tired.truncate(many as usize);
            if tired.is_empty() {
                continue;
            }
            self.notes.windows[team] += 1;
            self.notes.last[team] = self.tick;
            self.notes.lost += 30;
            for i in tired {
                self.notes.subs[team] += 1;
                self.fresh(i);
                // Ten seconds to leave the pitch, or the other one waits.
                let slow = if self.stalls(team) { 0.2 } else { 0.02 };
                if skills::chance(self.tick, i, 91) < slow {
                    self.data.mechanics.slow_subs[team] += 1;
                    self.log("slow_exit", team, Some(i), None, self.players[i].pos);
                    self.step_out(i, false);
                }
            }
        }
    }
    /// One more substitute and one more window in extra time.
    fn quota(&self) -> (u32, u32) {
        let more = u32::from(self.laws.extra);
        (SUBS + more, WINDOWS + more)
    }
    /// Off for good, with one player fewer from now on.
    pub(super) fn leave(&mut self, i: usize) {
        let f = self.field;
        let team = i / f.n;
        if f.lost(team) >= LOST {
            self.abandon(team);
        } else if i.is_multiple_of(f.n) {
            // Another keeper comes on for an outfield player.
            let spare = f.cut(team).0[f.lost(team) as usize];
            let j = f.at(team, spare);
            self.field.dismiss(j);
            self.fresh(i);
        } else {
            self.field.dismiss(i);
        }
    }
    /// A substitute for an injured player, if the team has one left.
    pub(super) fn replace(&mut self, i: usize) -> bool {
        let team = i / self.field.n;
        let (subs, windows) = self.quota();
        if self.notes.subs[team] >= subs || self.notes.windows[team] >= windows {
            return false;
        }
        self.notes.subs[team] += 1;
        self.notes.windows[team] += 1;
        self.fresh(i);
        true
    }
    /// Somebody else takes over the shirt.
    fn fresh(&mut self, i: usize) {
        self.laws.entry = true;
        let team = i / self.field.n;
        self.notes.booked &= !(1 << i);
        self.notes.fouls[i] = 0;
        let fit = &mut self.data.fitness[i];
        fit.energy = 1.;
        fit.burst = 1.;
        self.winded[i] = false;
        self.data.mechanics.subs[team] += 1;
        self.skills[i] = self.field.skill(i, self.data.mechanics.subs[team]);
        self.log("sub", team, Some(i), None, self.players[i].pos);
    }
    /// A booked player does not fly into the next challenge.
    pub(super) fn careful(&self, i: usize, max: f32) -> f32 {
        let Some(o) = self.owner.or(self.trial.map(|t| t.0)) else {
            return max;
        };
        if !self.booked(i) || o / self.field.n == i / self.field.n {
            return max;
        }
        let gap = self.players[o].pos - self.players[i].pos;
        if gap.length() > 3. {
            return max;
        }
        let away = self.players[o].vel.dot(gap.normalize_or_zero());
        max.min((away + 2.6).max(1.5))
    }
}
impl Notes {
    fn off(&self, team: usize, n: usize) -> u32 {
        self.leaving
            .iter()
            .filter(|&&i| i / n == team && !i.is_multiple_of(n))
            .count() as u32
    }
    /// Seconds of stoppage time for what happened, at least one minute.
    pub fn added(&mut self) -> u32 {
        (60 + std::mem::take(&mut self.lost)).min(600)
    }
}
