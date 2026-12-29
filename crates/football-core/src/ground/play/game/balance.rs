//! Live, deterministic balance and execution. No dependence on replay samples.
use super::*;

impl Fitness {
    pub(super) fn lift(self, jump: Option<u32>, tick: u32) -> f32 {
        jump.map_or(0., |start| {
            let t = (tick - start) as f32 * DT;
            (3.1 * self.capacity() * t - 4.905 * t * t).max(0.)
        })
    }

    // Repeat sprints can impair control before whole-match energy runs low.
    // Keep a fresh player inside a neutral band and cap the combined loss.
    pub(super) fn fatigue(self) -> f32 {
        let sustained = ((0.92 - self.energy) / 0.46).clamp(0., 1.);
        let sprint = ((0.48 - self.burst) / 0.48).clamp(0., 1.);
        0.64 * sustained + 0.36 * sprint
    }
}

pub(super) fn collide(a: &mut Runner, b: &mut Runner, legacy: bool) -> bool {
    if legacy {
        pressure(a, b, 0.)
    } else {
        resolve_pressure(a, b, 0.).is_some()
    }
}

fn support(r: Runner, airborne: bool) -> f32 {
    if airborne {
        return 0.;
    }
    let foot = |toe: V| (1. - (toe.y - FLOOR) / 0.085).clamp(0., 1.);
    (foot(r.toes[0]) + foot(r.toes[1])) * 0.5
}

impl Match {
    pub(super) fn jump_height(&self, i: usize) -> f32 {
        active::lift(
            self.drives.get(i),
            self.data.fitness[i],
            self.jump[i],
            self.tick,
        )
    }

    // Feet in the running rig are relative to ground level even while
    // jumping. Fade support through push-off and the last 8.5 cm of descent.
    pub(super) fn brace(&self, i: usize) -> f32 {
        support(self.players[i], false) * (1. - self.jump_height(i) / 0.085).max(0.)
    }

    // Steer also advances the generic runner's recovery clock. Replace that
    // increment while off balance, preserving the behaviour of solo drills.
    pub(super) fn regain(&mut self, i: usize, before: f32) {
        if self.legacy_physics || before >= 1. {
            return;
        }
        let r = self.players[i];
        let airborne = self.jump[i].is_some();
        let rate = if airborne {
            0.08
        } else {
            0.48 + 0.83 * support(r, false)
        };
        self.players[i].balance =
            (before + DT * rate * (1. - 0.42 * self.data.fitness[i].fatigue())).min(1.);
    }

    // Return true only for a new, substantial destabilising impulse on
    // the current carrier. A player pushing a static pile cannot farm losses.
    pub(super) fn absorb(&mut self, i: usize, change: V, ball: V, opponent: bool) -> bool {
        let dv = change.length();
        if dv <= 0.04 {
            return false;
        }
        let team = i / self.field.n;
        let r = self.players[i];
        let lateral = change.dot(side(r.face)).abs() / dv;
        // Exclude the tiny impulses of continuing pressure and the part
        // of the jump animation after the player has actually landed.
        if dv >= 0.25 && self.jump_height(i) > 0. {
            let brace = self.brace(i);
            if self.drives.is_empty() {
                self.sway[i].impact(change, lateral, brace, self.skills[i].grit);
            }
            self.data.mechanics.aerial_impacts[team] += 1;
        }
        let plant = support(r, self.jump[i].is_some());
        let fatigue = self.data.fitness[i].fatigue();
        let shielding = self.roles[i] == "shield" && change.dot(flat(ball) - r.pos) > 0.;
        let brace = if shielding { 0.59 } else { 1. };
        let cost = (dv - 0.04)
            * (0.15 + 0.065 * lateral)
            * (1.18 - 0.42 * plant)
            * (1. + 0.32 * fatigue)
            * brace
            / self.skills[i].grit;
        let after = (r.balance - cost).max(0.);
        self.players[i].balance = after;
        if r.balance >= 0.7 && after < 0.7 {
            self.data.mechanics.stumbles[team] += 1;
        }
        if !opponent
            || self.owner != Some(i)
            || self.held
            || self.tick <= self.since + 14
            || ball.y > 0.48
            || dv < 0.85
            || after >= 0.7
        {
            return false;
        }
        self.data.mechanics.carrier_hits[team] += 1;
        let separation = flat(ball) - r.pos;
        // A shove away from the ball exposes it. A compact stance or a
        // push towards the ball lets the carrier ride the same challenge.
        let away = (-change.dot(separation.normalize_or_zero()) / dv).max(0.);
        let exposed = ((separation.length() - 0.22) / 0.46).clamp(0., 1.);
        after < 0.50 + 0.14 * away + 0.16 * exposed
    }

    pub(super) fn spill(&mut self, i: usize, p: V) {
        // Losing control creates a race. Do not invent a touch or give
        // possession to the challenger. Only acquire() counts a turnover.
        let team = i / self.field.n;
        self.finish_hold();
        self.owner = None;
        self.trial = None;
        self.pending = None;
        self.chase = None;
        self.feint = None;
        self.swerve = None;
        self.volley = None;
        self.loose = true;
        self.last = i;
        self.since = self.tick;
        self.recovery[i] = self.tick + 12 + ((1. - self.players[i].balance) * 18.) as u32;
        self.data.mechanics.balance_losses[team] += 1;
        self.log("off_balance", team, Some(i), None, p);
    }

    // A near opponent only interferes when also challenging at head
    // height. A player on the turf beneath a jumper is not a second head.
    pub(super) fn contest(&self, i: usize) -> f32 {
        if self.legacy_physics || self.jump[i].is_none() {
            return 0.;
        }
        let h = self.jump_height(i);
        self.field
            .ids(1 - i / self.field.n)
            .filter_map(|j| {
                self.jump[j]?;
                let other = self.jump_height(j);
                let gap = self.players[i].pos.distance(self.players[j].pos);
                let overlap = ((1.08 - gap) / 0.54).clamp(0., 1.);
                Some(
                    overlap
                        * (1. - (h - other).abs() / 0.36).max(0.)
                        * (h.min(other) / 0.18).min(1.),
                )
            })
            .fold(0., f32::max)
    }

    pub(super) fn technique(&self, i: usize) -> f32 {
        if self.legacy_physics {
            return 1.;
        }
        let loss = (0.94 - self.players[i].balance).max(0.);
        (1. - 0.40 * loss - 0.23 * self.data.fitness[i].fatigue()).max(0.48)
    }
    pub(super) fn head_quality(&self, i: usize) -> f32 {
        self.technique(i) * (1. - 0.32 * self.contest(i))
    }
}
