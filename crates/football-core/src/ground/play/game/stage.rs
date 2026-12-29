use super::*;
/// Play has stopped, but nobody has gone to the restart yet.
#[derive(Clone, Copy)]
pub(super) struct Halt {
    pub call: Restart,
    /// The player who was brought down.
    pub victim: Option<usize>,
    pub until: u32,
}
/// A foul seen, but not yet whistled.
#[derive(Clone, Copy)]
pub(super) struct Late {
    pub call: Restart,
    pub victim: usize,
    pub tick: u32,
}
impl Match {
    /// Play on while the fouled side may still profit.
    pub(super) fn whistle(&mut self) -> Option<Restart> {
        let late = self.late?;
        let holder = self.owner.or(self.trial.map(|t| t.0));
        let team = late.call.team;
        if holder.is_some_and(|i| i / self.field.n == team && i != late.victim)
            || self.owner == Some(late.victim)
        {
            self.data.mechanics.advantages[team] += 1;
            self.late = None;
            return None;
        }
        if holder.is_none_or(|i| i == late.victim) && self.tick - late.tick < 60 {
            return None;
        }
        self.late = None;
        self.victim = Some(late.victim);
        Some(late.call)
    }
    /// The ball went dead before the advantage came: a goal stands, anything
    /// else goes back to the foul.
    pub(super) fn recall(&mut self, next: Option<Restart>) -> Option<Restart> {
        let call = next?;
        let Some(late) = self.late.take() else {
            return next;
        };
        if call.kind == "goal" && call.team != late.call.team {
            return next;
        }
        self.victim = Some(late.victim);
        Some(late.call)
    }
    /// How long a call lets the scene play out. The wait at the restart is
    /// shorter by the same amount, so stoppages take as long as before.
    pub(super) fn aftermath(kind: &str) -> u32 {
        match kind {
            "goal" => 300,
            "free_kick" | "penalty" | "indirect" | "drop" => 400,
            _ => 0,
        }
    }
    pub(super) fn stop(&mut self, call: Restart, ball: &mut RigidBody) {
        self.finish_hold();
        self.show_cards(ball.translation());
        self.held = false;
        self.halt = Some(Halt {
            call,
            victim: self.victim.take(),
            until: self
                .dive
                .map_or(self.tick + Self::aftermath(call.kind), |d| {
                    d.start + dive::PERIOD
                }),
        });
        self.jump.fill(None);
        self.high_ball = None;
        self.box_play = None;
        self.sway.fill(Default::default());
        self.approach = self.approach.filter(|a| a.diving());
        self.owner = None;
        ball.set_gravity_scale(1., true);
        for i in 0..self.players.len() {
            if self.field.gone(i) {
                continue;
            }
            let keeper = i.is_multiple_of(self.field.n);
            self.roles[i] = if self.halt.is_some_and(|h| h.victim == Some(i)) {
                "down"
            } else if keeper && call.kind == "goal" && i / self.field.n == call.team {
                "beaten"
            } else {
                "halt"
            };
        }
    }
    /// Runners slow down, the ball rolls out or drops into the net.
    pub(super) fn settle(&mut self, world: &mut PhysicsWorld, id: RigidBodyHandle) {
        let ball = &mut world.bodies[id];
        flight::prepare(ball);
        world.step();
        // The goal net is part of the world and catches the ball.
        let ball = &mut world.bodies[id];
        ball.set_linvel(ball.linvel() * (1. - 1.4 * DT), true);
        if let Some(dive) = self.dive {
            dive.advance(self);
            return;
        }
        let f = self.field;
        for i in 0..self.players.len() {
            if let Some(a) = self.approach_for(i).filter(|a| a.diving()) {
                a.steer(self, 7.35, 1.);
                continue;
            }
            let r = &mut self.players[i];
            r.steer(V::ZERO, if self.roles[i] == "down" { 7. } else { 4.5 });
            if i.is_multiple_of(f.n) {
                r.face = f.dir(i / f.n);
            }
            let speed = r.vel.length();
            self.data.fitness[i].step(speed, 0., false);
        }
        self.bump();
        for r in &mut self.players {
            r.run_feet(false);
        }
        self.advance_drives(ball.translation());
        // The keepers straighten up again.
        for (team, k) in self.keepers.iter_mut().enumerate() {
            let r = self.players[team * f.n];
            let base = Rig::runner_pose(r, "keeper", "set", 0.015);
            let dir = f.dir(team);
            k.track(
                base,
                r.pos + dir * 0.45 + UP * 1.04,
                dir,
                touch::Reach::Rest,
                DT,
            );
        }
    }
    /// Bodies cannot pass through each other.
    pub(super) fn bump(&mut self) {
        for i in 0..self.players.len() {
            for j in i + 1..self.players.len() {
                let (l, r) = self.players.split_at_mut(j);
                let (a, b) = (&mut l[i], &mut r[0]);
                if (b.pos - a.pos).length_squared() <= duel::WIDTH.powi(2) {
                    balance::collide(a, b, self.legacy_physics);
                }
            }
        }
    }
    /// Off the ball and in no hurry: watch the play and step sideways or
    /// backwards instead of turning away from it.
    pub(super) fn watches(&self, i: usize, p: V) -> Option<V> {
        let r = self.players[i];
        let calm = matches!(
            self.roles[i],
            "support" | "retreat" | "contain" | "mark" | "cover" | "shape" | "drop" | "show"
        );
        let to = flat(p) - r.pos;
        let look = to.try_normalize()?;
        let speed = r.vel.length();
        // Nobody runs backwards at pace.
        let limit = if r.vel.dot(look) < -0.3 * speed {
            2.7
        } else {
            3.7
        };
        (calm && !self.sprint[i] && self.owner != Some(i) && to.length() > 1. && speed < limit)
            .then_some(look)
    }
    /// A ball dropping in front of an attacker near goal is hit first time.
    pub(super) fn try_volley(&mut self, p: V, v: V) {
        let f = self.field;
        if let Some((i, t)) = self.volley {
            let r = self.players[i];
            let gone = flat(p).distance(r.pos) > 1.6 || p.y < 0.3;
            if self.owner.is_some() || self.tick - t > 50 || gone {
                self.volley = None;
            }
            return;
        }
        if self.owner.is_some() || self.trial.is_some() || self.strike.is_some() {
            return;
        }
        // Where the ball will be when the boot gets there.
        let dt = 0.14;
        let at = p + v * dt - UP * (4.905 * dt * dt);
        if !(0.55..1.45).contains(&at.y) || v.y > 2. {
            return;
        }
        let team = self.last / f.n;
        let d = f.dir(team);
        if f.z - at.dot(d) > 17. || at.x.abs() > 13. {
            return;
        }
        let best = f
            .ids(team)
            .skip(1)
            .filter(|&i| {
                let r = self.players[i];
                let gap = flat(at) - r.pos - r.vel * dt;
                i != self.last
                    && self.offside & (1 << i) == 0
                    && self.approach_for(i).is_none()
                    && self.jump[i].is_none()
                    && self.tick >= self.recovery[i]
                    && (0.2..0.85).contains(&gap.length())
            })
            .min_by(|&a, &b| {
                let gap = |i: usize| self.players[i].pos.distance(flat(at));
                gap(a).total_cmp(&gap(b))
            });
        if let Some(i) = best {
            self.volley = Some((i, self.tick));
        }
    }
    /// Swing the boot up at the dropping ball.
    pub(super) fn swing(&mut self, p: V, v: V) {
        let Some((i, _)) = self.volley else { return };
        let r = &mut self.players[i];
        let near = flat(p) - r.pos;
        let j = usize::from(near.dot(side(r.face)) < 0.);
        r.active = j;
        let aim = p + v * DT * 2.;
        let hip = r.pos + UP * 0.89;
        let goal = hip + (aim - hip).clamp_length_max(0.86);
        r.toes[j] += (goal - r.toes[j]).clamp_length_max(19. * DT);
    }
    pub(super) fn volley_plan(&self, i: usize) -> Plan {
        let f = self.field;
        let team = i / f.n;
        let keeper = self.players[(1 - team) * f.n].pos;
        Plan {
            kind: "shot",
            target: f.dir(team) * f.z + V::X * if keeper.x > 0. { -2.4 } else { 2.4 },
            receiver: None,
        }
    }
}
