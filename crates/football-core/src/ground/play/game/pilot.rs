use super::*;

mod assist;

/// What a player with the ball is told to do with it.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Act {
    #[default]
    Keep,
    Pass,
    Through,
    Long,
    Cross,
    Shot,
    Knock,
}
impl Act {
    pub const ALL: [Act; 7] = [
        Act::Keep,
        Act::Pass,
        Act::Through,
        Act::Long,
        Act::Cross,
        Act::Shot,
        Act::Knock,
    ];
    fn of(kind: &str) -> Self {
        match kind {
            "pass" | "one_two" | "throw_in" => Act::Pass,
            "through" => Act::Through,
            "long" => Act::Long,
            "cross" | "cutback" => Act::Cross,
            "shot" => Act::Shot,
            "knock" => Act::Knock,
            _ => Act::Keep,
        }
    }
}
/// When to leave the ground for a ball in the air.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Jump {
    /// Left to the body, which jumps when it can meet the ball.
    #[default]
    Reflex,
    Stay,
    Now,
}
impl Jump {
    pub const ALL: [Jump; 3] = [Jump::Reflex, Jump::Stay, Jump::Now];
}
/// How hard the ball is headed.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Power {
    /// By purpose: hard at goal and away from the own goal, soft to a mate.
    #[default]
    Usual,
    Soft,
    Firm,
    Hard,
}
impl Power {
    pub const ALL: [Power; 4] = [Power::Usual, Power::Soft, Power::Firm, Power::Hard];
}
/// Orders for one player until the next decision, seen from their own side:
/// `ahead` is towards the opponents' goal.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Command {
    pub across: f32,
    pub ahead: f32,
    pub sprint: bool,
    pub act: Act,
    /// Receiver of a pass, 0 to 10 within the team.
    pub mate: usize,
    pub jump: Jump,
    pub power: Power,
    /// Target of a header at goal. None leaves it to the usual choice.
    pub aim: Option<Aim>,
}
impl Command {
    /// Wanted direction on the pitch, no longer than one.
    pub(super) fn way(self, dir: V) -> V {
        (V::new(self.across, 0., self.ahead) * dir.z).clamp_length_max(1.)
    }
}
/// Speeds of an ordered run without a sprint, off and on the ball.
pub(super) const JOG: f32 = 4.8;
const GUIDE: f32 = 2.65;

impl Match {
    /// Where the ball is taken, for a player under orders.
    pub(super) fn ordered_way(&self, i: usize) -> Option<V> {
        let c = self.pilot[i]?;
        let dir = self.field.dir(i / self.field.n);
        Some(c.way(dir).normalize_or(self.players[i].face))
    }
    /// Role and target that carry out an order. Feet, balance and tackles
    /// stay with the body: they work on their own near the ball.
    pub(super) fn obey(
        &self,
        i: usize,
        role: &'static str,
        p: V,
        v: V,
    ) -> Option<(&'static str, V)> {
        let c = self.pilot[i]?;
        if matches!(role, "recover" | "hold" | "trap") {
            return None;
        }
        let r = self.players[i];
        let way = c.way(self.field.dir(i / self.field.n));
        if self.owner != Some(i) {
            return Some(("free", r.pos + way * 10.));
        }
        // Once begun, a hard change of direction is carried through.
        if let Some(run) = self.swerve_run(i, p, v) {
            return Some(run);
        }
        // Same stride behind the rolling ball as any other carrier.
        let wish = way.normalize_or(r.face);
        let gap = flat(p - r.pos);
        let fast = c.sprint && !self.winded[i] && way.length() > 0.5;
        let push = match (fast, gap.dot(wish) > 0.12) {
            (true, true) => 4.2,
            _ => 1.65 * way.length(),
        };
        let chase = (gap - wish * 0.24) * 6.;
        // With open grass ahead a sprint becomes a run with longer touches.
        let role = match fast {
            true if self.open_run(i, flat(p)).is_some() => "rush",
            true => "surge",
            false => "guide",
        };
        let push = if role == "rush" && push > 4. {
            RUSH
        } else {
            push
        };
        let desired = wish * push + chase + flat(v) * 0.32;
        let target = self
            .live_carry(i)
            .map_or(desired, |carry| carry.steer(desired));
        Some((role, r.pos + target / 3.6))
    }
    /// A free ball in the air that this player could meet with the head. Then
    /// a shot or a pass can be ordered before having the ball.
    pub(super) fn can_head(&self, i: usize, p: V) -> bool {
        self.owner.is_none()
            && !self.held
            && !i.is_multiple_of(self.field.n)
            && !self.drives.get(i).is_some_and(active::Drive::down)
            && self.dive.map_or(p.y > 1.2, |d| d.can_head(i, self.tick))
            && flat(p).distance(self.players[i].pos) < 8.
    }
    /// The same ball, for a player who stands on the ground and could jump.
    pub(super) fn can_jump(&self, i: usize, p: V) -> bool {
        self.dive.is_none()
            && !self.approach_for(i).is_some_and(aerial::Approach::diving)
            && self.can_head(i, p)
            && self.jump[i].is_none()
            && self.tick >= self.recovery[i]
    }
    pub(super) fn ordered_pace(&self, i: usize) -> f32 {
        let way = self.pilot[i].map_or(0., |c| V::new(c.across, 0., c.ahead).length());
        if self.roles[i] == "guide" {
            GUIDE
        } else {
            JOG * way.min(1.)
        }
    }
    /// Kick that carries out an order, if there is one and it is possible.
    pub(super) fn order(&self, i: usize, p: V) -> Option<Plan> {
        let c = self.pilot[i]?;
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let p = flat(p);
        if c.act == Act::Keep {
            return None;
        }
        if c.act == Act::Knock && !self.held {
            return self.knock(i, p);
        }
        if c.act == Act::Shot {
            if self.held {
                return None;
            }
            let keeper = self.players[(1 - team) * f.n].pos;
            return Some(Plan {
                kind: "shot",
                target: f.corner(team, p, keeper),
                receiver: None,
            });
        }
        let j = team * f.n + c.mate;
        if c.mate >= f.n || j == i {
            return None;
        }
        let r = self.players[j];
        let dist = p.distance(r.pos);
        let lead = r.pos + r.vel * (dist / 26.).min(0.44);
        let (kind, target) = match c.act {
            Act::Through => ("through", lead + d * (6. + r.vel.dot(d).max(0.) * 0.8)),
            Act::Long => ("long", lead),
            Act::Cross => ("cross", lead.lerp(d * (f.z - 7.), 0.45)),
            _ => ("pass", lead),
        };
        Some(Plan {
            kind,
            target: f.clamp(target),
            receiver: Some(j),
        })
    }
    /// Carry out the order of the player on the ball.
    pub(super) fn serve_order(&mut self, ball: &mut RigidBody, i: usize) {
        let p = ball.translation();
        let near = self.held || self.players[i].pos.distance(flat(p)) < 0.54;
        if self.strike.is_some() || self.tick - self.since < 12 || !near {
            return;
        }
        if self.held && self.pilot[i].is_some_and(|c| c.act == Act::Knock) {
            // Out of the hands and down to the feet.
            self.put_down(ball, i);
            return;
        }
        let Some(plan) = self.order(i, p) else { return };
        if self.held {
            self.kick(ball, i, plan);
        } else {
            self.strike = Some((i, plan, self.tick));
        }
        // One kick per order.
        if let Some(c) = &mut self.pilot[i] {
            c.act = Act::Keep;
        }
    }
    /// The run the built-in tactics want, put as an order.
    pub(super) fn advise(&self, i: usize, role: &str, target: V, p: V, v: V) -> Command {
        let f = self.field;
        let dir = f.dir(i / f.n);
        let r = self.players[i];
        let go = target - r.pos;
        let far = go.length();
        let style = self.styles[i / f.n];
        let swerve = self.swerving(i).or_else(|| self.try_swerve(i, flat(p)));
        let way = if let Some(s) = swerve {
            s.way
        } else if self.owner == Some(i) {
            // Take the steps that only follow the ball out of the target.
            let gap = flat(p - r.pos);
            (go * 3.6 - gap * 6. - flat(v) * 0.32).normalize_or_zero()
        } else {
            let (gain, top) = match role {
                "support" | "retreat" => (0.8, 3.45),
                "mark" | "contain" => (3.6, 4.2),
                _ => (3.6, JOG),
            };
            (go * gain).clamp_length_max(top) / JOG
        } * dir.z;
        let sprint = match role {
            "race" | "charge" | "sweep" => far > 0.5,
            "press" => style == Style::Press && far > 0.5,
            "drive" | "beat" | "cut" | "rush" | "check" | "turn" => true,
            "run" | "burst" | "break" | "overlap" | "near" | "far" | "spot" => far > 2.,
            "cover" | "mark" | "drop" => far > 8.,
            _ => false,
        };
        Command {
            across: way.x,
            ahead: way.z,
            sprint,
            ..Command::default()
        }
    }
    /// How long the built-in tactics let a carrier wait before playing the ball.
    pub(super) fn patience(&self, i: usize, p: V, give: bool) -> u32 {
        let f = self.field;
        let team = i / f.n;
        let nearest = self.closest(i);
        let wait = if self.held {
            if self.stalls(team) { 780 } else { 300 }
        } else if i.is_multiple_of(f.n) && nearest < 6. {
            30
        } else if give {
            // The return only works while the runner is getting away.
            24
        } else if !i.is_multiple_of(f.n) && f.byline(team, p) {
            // The pitch ends here: pull it back as soon as somebody is free.
            36
        } else if self.roles[i] == "shield" {
            // Safe behind the body: time to find somebody.
            150
        } else if p.dot(f.dir(team)) > f.z - 15. && p.x.abs() < 9. && !i.is_multiple_of(f.n) {
            // In front of goal: shoot as soon as the ball is under control.
            30
        } else if nearest < 1.7 {
            66
        } else if p.dot(f.dir(team)) > f.z - 18. {
            95
        } else if self.styles[team] == Style::Counter {
            248
        } else {
            324
        };
        self.release_window(i, wait)
    }
    /// The kick the built-in tactics would choose for the carrier now.
    fn advised_kick(&self, i: usize) -> Option<Plan> {
        let f = self.field;
        let p = flat(self.sight.0);
        let age = self.tick - self.since;
        if age < 24 {
            return None;
        }
        if self.held && (90..114).contains(&age) && self.quiet(i) {
            return Some(Plan {
                kind: "knock",
                target: p,
                receiver: Some(i),
            });
        }
        if let Some(plan) = self.counter_outlet(i, p) {
            return Some(plan);
        }
        let give = self.wall_pass(i, p).filter(|_| !self.held);
        if age >= 36
            && give.is_none()
            && (self.roles[i] != "rush" || self.closest(i) < 3.)
            && let Some(plan) = self.knock(i, p)
        {
            return Some(plan);
        }
        let team = i / f.n;
        let nearest = self.closest(i);
        let wait = self.patience(i, p, give.is_some());
        let early = !self.held && nearest < 2.2;
        if age < if early { wait.min(54) } else { wait } {
            return None;
        }
        let plan = give
            .or_else(|| self.distribute(i, p).filter(|_| self.held))
            .unwrap_or_else(|| f.decide(i, p, &self.players, self.styles[team], None));
        let plan = if i.is_multiple_of(f.n)
            && (self.held && plan.kind == "carry"
                || !self.held
                    && nearest < 5.
                    && (plan.kind == "carry" || f.lane(p, plan.target, team, &self.players) < 1.))
        {
            self.clearance(i, p)
        } else {
            plan
        };
        let plan = if self.calibrated {
            self.tempo_plan(i, p, plan)
        } else {
            plan
        };
        let ready = age >= wait
            || matches!(plan.kind, "pass" | "through")
                && f.lane(p, plan.target, team, &self.players) > 0.8
                && (nearest < 1.2 || (plan.target - p).dot(f.dir(team)) > 5.);
        (plan.kind != "carry" && ready).then_some(plan)
    }
    /// The order that does what the built-in tactics would do now.
    pub(super) fn intent(&self, i: usize) -> Command {
        let called = if self.owner != Some(i) || self.strike.is_some() {
            None
        } else {
            self.advised_kick(i)
        };
        Command {
            act: called.map_or(Act::Keep, |c| Act::of(c.kind)),
            // A kick without a receiver still needs somebody to aim at.
            mate: called
                .and_then(|c| c.receiver.or_else(|| self.nearest_to(i, c.target)))
                .map_or(0, |j| j % self.field.n),
            ..self.advice[i]
        }
    }
    fn nearest_to(&self, i: usize, spot: V) -> Option<usize> {
        let gap = |j: usize| self.players[j].pos.distance_squared(spot);
        self.field
            .ids(i / self.field.n)
            .skip(1)
            .filter(|&j| j != i)
            .min_by(|&a, &b| gap(a).total_cmp(&gap(b)))
    }
}
