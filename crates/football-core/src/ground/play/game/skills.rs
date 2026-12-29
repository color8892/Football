use super::*;
/// What sets one player apart from another. One is average.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Skill {
    /// Top speed.
    pub pace: f32,
    /// Selling a feint and turning away.
    pub guile: f32,
    /// Reading a feint and staying on the feet.
    pub grit: f32,
}
/// A feint or turn in progress.
#[derive(Clone, Copy, Debug)]
pub(super) struct Feint {
    pub player: usize,
    pub victim: usize,
    pub way: V,
    pub tick: u32,
    pub sold: bool,
}
impl Feint {
    /// Ticks before the player bursts away.
    pub const SELL: u32 = 26;
    pub const END: u32 = 100;
}
/// Reproducible number in 0..1 from the match situation.
pub(super) fn chance(a: u32, b: usize, c: usize) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ (b as u32 * 7919 + c as u32 * 104_729 + 1);
    x = (x ^ (x >> 15)).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 13)).wrapping_mul(0xC2B2_AE35);
    ((x ^ (x >> 16)) >> 8) as f32 / (1u32 << 24) as f32
}
impl Pitch {
    /// Wingers are quick and tricky, centre backs slower and hard to fool.
    /// Shirt numbers add a small personal difference.
    /// `who` tells substitutes apart.
    pub fn skill(self, i: usize, who: u32) -> Skill {
        if i.is_multiple_of(self.n) {
            return Skill {
                pace: 1.,
                guile: 0.7,
                grit: 1.,
            };
        }
        let a = self.anchor(i);
        let depth = a.dot(self.dir(i / self.n)) / self.z;
        let wide = a.x.abs() > self.x * 0.5;
        let (pace, guile, grit) = match (depth > -0.2, depth > -0.45, wide) {
            (true, _, true) => (1.07, 1.2, 0.82),
            (true, _, false) => (1.04, 1.1, 0.85),
            (_, true, true) => (1.03, 1.1, 0.95),
            (_, true, false) => (0.99, 1.05, 1.),
            (_, _, true) => (1.03, 0.95, 1.05),
            _ => (0.95, 0.8, 1.2),
        };
        let own = |k| chance(17 + who, i % self.n, k) - 0.5;
        Skill {
            pace: pace + own(1) * 0.05,
            guile: guile + own(2) * 0.2,
            grit: grit + own(3) * 0.2,
        }
    }
}
impl Match {
    /// Take on a single defender who stands in the way.
    pub(super) fn try_feint(&self, i: usize, p: V) -> Option<Feint> {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let r = self.players[i];
        if self.held
            || i.is_multiple_of(f.n)
            || self.winded[i]
            || self.data.fitness[i].burst < 0.45
            || self.tick < self.tricks[i]
            // Nobody dribbles every time: now and then per team.
            || f.ids(team).any(|j| self.tricks[j] > self.tick + 30 * HZ)
            || p.dot(d) < -0.3 * f.z
            || f.byline(team, p)
        {
            return None;
        }
        let near = |j: usize| self.players[j].pos.distance(r.pos);
        let victim = f
            .ids(1 - team)
            .skip(1)
            .min_by(|&a, &b| near(a).total_cmp(&near(b)))?;
        let gap = self.players[victim].pos - r.pos;
        // Close enough to commit, and between the player and the goal.
        if !(0.9..2.6).contains(&gap.length()) || gap.normalize_or_zero().dot(d) < 0.25 {
            return None;
        }
        // Not into a crowd.
        if f.ids(1 - team).any(|j| j != victim && near(j) < 4.2) {
            return None;
        }
        // Go past on the side with more room.
        let way = [1., -1.]
            .map(|s| (d + side(d) * s * 0.85).normalize())
            .into_iter()
            .map(|w| {
                let end = p + w * 5.5;
                let room = f
                    .ids(1 - team)
                    .filter(|&j| j != victim)
                    .map(|j| self.players[j].pos.distance(end))
                    .fold(9., f32::min);
                let out = (end.x.abs() - f.x + 1.5).max(0.) + (end.z.abs() - f.z + 1.5).max(0.);
                (room - out * 6. - gap.dot(w) * 0.8, w)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|x| x.0 > 1.5)?
            .1;
        let edge = self.skills[i].guile - self.skills[victim].grit;
        Some(Feint {
            player: i,
            victim,
            way,
            tick: self.tick,
            sold: chance(self.tick, i, victim) < (0.5 + edge * 0.8).clamp(0.1, 0.9),
        })
    }
    /// Role and direction of a player in the middle of a feint.
    pub(super) fn trick(&self, i: usize) -> Option<(&'static str, V)> {
        let t = self.feint.filter(|t| t.player == i)?;
        Some(if self.tick - t.tick < Feint::SELL {
            ("feint", t.way)
        } else {
            ("beat", t.way)
        })
    }
    /// A fooled defender goes the wrong way for a moment.
    pub(super) fn fooled(&self, j: usize) -> Option<V> {
        let t = self.feint.filter(|t| t.victim == j && t.sold)?;
        let age = self.tick - t.tick;
        let d = self.field.dir(t.player / self.field.n);
        let wrong = -(t.way - d * t.way.dot(d)).normalize_or_zero();
        (8..56)
            .contains(&age)
            .then_some(self.players[j].pos + wrong * 1.4)
    }
    /// Ends the feint and counts it as won when the opponent is left behind.
    pub(super) fn settle_feint(&mut self, p: V) {
        let Some(t) = self.feint else { return };
        let f = self.field;
        let kept = self.owner == Some(t.player);
        if kept && self.tick - t.tick < Feint::END {
            return;
        }
        let gap = self.players[t.victim].pos - flat(p);
        if kept && gap.dot(t.way) < 0.3 {
            self.data.mechanics.feints_won[t.player / f.n] += 1;
        }
        self.feint = None;
    }
}
