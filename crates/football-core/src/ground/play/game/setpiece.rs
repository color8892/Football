//! Rehearsed corners, free kicks and penalties for eleven-a-side.
use super::*;
use skills::chance;
/// One player's part in a set piece.
#[derive(Clone, Copy, Debug)]
pub(super) struct Job {
    pub player: usize,
    pub role: &'static str,
    pub start: V,
    /// Where the run ends.
    pub goal: V,
    /// Follow this opponent instead.
    pub mark: Option<usize>,
}
#[derive(Clone, Debug)]
pub(super) struct Routine {
    pub kind: &'static str,
    pub team: usize,
    pub taker: usize,
    pub jobs: Vec<Job>,
    pub plan: Plan,
    /// Launch velocity and spin. None leaves the kick to its usual formula.
    pub serve: Option<(V, V)>,
    /// Height at which the ball should be met.
    pub height: f32,
    /// Ticks before the kick at which the runs begin.
    pub lead: u32,
    pub kicked: Option<u32>,
    /// What a penalty taker has in mind.
    pub shot: Option<penalty::Shot>,
    /// Direction of a run-up.
    pub run: Option<V>,
    /// Ticks after the kick at which the keeper goes for the ball in flight.
    pub seen: Option<u32>,
}
/// Fly the ball without touching anything until `stop` says so.
pub(super) fn fly(
    mut p: V,
    mut v: V,
    mut w: V,
    steps: u32,
    mut stop: impl FnMut(V, V) -> bool,
) -> V {
    for _ in 0..steps {
        v += (flight::acceleration(v, w) - UP * 9.81) * DT;
        w *= 1. / (1. + 0.18 * DT);
        let q = p + v * DT;
        if stop(p, q) {
            return q;
        }
        p = q;
    }
    p
}
/// First turf contact of an unobstructed delivery. Interpolate inside the
/// final tick so a fast cross does not overshoot the grass by a full step.
pub(super) fn landing(p: V, v: V, w: V) -> (V, f32) {
    let mut time = 0.;
    let mut point = p;
    fly(p, v, w, 4 * HZ, |a, b| {
        if b.y <= R && a.y > b.y {
            let fraction = ((a.y - R) / (a.y - b.y)).clamp(0., 1.);
            point = a.lerp(b, fraction);
            time += DT * fraction;
            return true;
        }
        point = b;
        time += DT;
        false
    });
    (point, time)
}
/// Launch velocity that brings a spinning ball to `to` after `time` seconds.
pub(super) fn launch(from: V, to: V, time: f32, w: V) -> V {
    let mut v = (to - from) / time + UP * (4.905 * time);
    for _ in 0..8 {
        let end = fly(from, v, w, (time / DT) as u32, |_, _| false);
        v += (to - end) / time;
    }
    v
}
/// Where a ball in the air comes down to height `h`, and when.
pub(super) fn drop_point(p: V, v: V, w: V, h: f32) -> Option<(V, f32)> {
    if p.y < h && v.y < 0. {
        return None;
    }
    let mut ticks = 0;
    let mut found = false;
    let at = fly(p, v, w, 3 * HZ, |a, b| {
        ticks += 1;
        found = a.y >= h && b.y < h;
        found
    });
    found.then_some((flat(at), ticks as f32 * DT))
}
impl Match {
    /// How long the ball lies dead before it is played.
    pub(super) fn wait(&self, kind: &str) -> u32 {
        let usual = self.usual_wait(kind);
        if self.full && !self.decider && self.laws.entry {
            usual.max(laws::ENTRY)
        } else {
            usual
        }
    }
    fn usual_wait(&self, kind: &str) -> u32 {
        if self.laws.waste > 0 {
            return self.laws.waste;
        }
        match kind {
            "kickoff" | "halftime" => 60,
            "goal" => 840 - Self::aftermath("goal"),
            "throw" => 420,
            "corner" | "goal_kick" => 680,
            // Time to build a wall, or to place the ball on the spot.
            _ if self.routine.is_some() => 420,
            kind => 540 - Self::aftermath(kind),
        }
    }
    /// The best striker of a dead ball.
    pub(super) fn specialist(&self, team: usize) -> usize {
        self.field
            .ids(team)
            .filter(|&i| self.field.posts[i] > 4)
            .max_by(|&a, &b| self.skills[a].guile.total_cmp(&self.skills[b].guile))
            .unwrap()
    }
    pub(super) fn arrange(&self, s: Restart) -> Option<Routine> {
        if self.field.n != 11 {
            return None;
        }
        let f = self.field;
        let mut routine = match s.kind {
            "corner" => self.corner(s),
            "penalty" => self.penalty(s),
            "free_kick" => self.free_kick(s)?,
            _ => return None,
        };
        // Nobody does the job of a player who was sent off.
        routine.jobs.retain(|j| !f.gone(j.player));
        for job in &mut routine.jobs {
            job.mark = job.mark.filter(|&i| !f.gone(i));
        }
        if routine.plan.receiver.is_some_and(|i| f.gone(i)) {
            let other = routine.jobs.iter().find(|j| j.player / f.n == s.team);
            routine.plan.receiver = other.map(|j| j.player);
        }
        Some(routine)
    }
    fn corner(&self, s: Restart) -> Routine {
        let f = self.field;
        let team = s.team;
        let d = f.dir(team);
        let at = s.spot.x.signum();
        let spot = |depth: f32, x: f32| d * (f.z - depth) + V::X * at * x;
        // Players on the ball side come first.
        let taker = f
            .ids(team)
            .filter(|&i| f.posts[i] > 4)
            .min_by(|&a, &b| {
                let gap = |i: usize| (f.anchor(i).x - s.spot.x).abs();
                gap(a).total_cmp(&gap(b))
            })
            .unwrap();
        let mut others: Vec<_> = (5..11)
            .map(|k| f.at(team, k))
            .filter(|&i| i != taker)
            .collect();
        others.sort_by(|&a, &b| {
            // Those sent off come last, so their jobs fall away.
            let depth = |i: usize| f.anchor(i).dot(d) - if f.gone(i) { 200. } else { 0. };
            depth(b).total_cmp(&depth(a))
        });
        let back = |k: usize| f.at(team, k);
        // Centre backs come up for it. A counter team keeps one at home.
        let mut attack = vec![back(2)];
        let mut home = vec![back(1), back(4)];
        if self.styles[team] == Style::Counter {
            home.push(back(3));
        } else {
            attack.push(back(3));
        }
        attack.extend(&others[..3]);
        let (edge, near) = (others[3], others[4]);
        let runs = [
            ("near", spot(14.5, 2.5), spot(5.2, 3.4)),
            ("far", spot(15., -2.), spot(6.2, -4.2)),
            ("spot", spot(13., 0.5), spot(8.2, -0.4)),
            ("near", spot(12.5, 5.), spot(7.4, 2.)),
            ("far", spot(12.5, -5.5), spot(4.6, -1.8)),
        ];
        let roll = chance(self.tick, taker, 11);
        // Target, receiver and height of the delivery.
        let (kind, k, height, time) = match roll {
            r if r < 0.32 => ("near", 0, 1.95, 1.35),
            r if r < 0.62 => ("far", 1, 2., 1.75),
            r if r < 0.76 => ("middle", 2, 1.95, 1.55),
            r if r < 0.88 => ("edge", 5, 0.95, 1.45),
            _ => ("short", 6, 0.3, 0.),
        };
        let mut jobs = Vec::new();
        for (&player, (role, start, goal)) in attack.iter().zip(runs) {
            jobs.push(Job {
                player,
                role,
                start,
                goal,
                mark: None,
            });
        }
        let hold = |player, role, p: V| Job {
            player,
            role,
            start: p,
            goal: p,
            mark: None,
        };
        let arc = spot(16.2, 1.5);
        jobs.push(Job {
            start: spot(21., 0.5),
            ..hold(edge, "spot", arc)
        });
        let option = spot(4.5, f.x - 8.5);
        jobs.push(Job {
            start: spot(9., f.x - 14.),
            goal: if kind == "short" {
                option
            } else {
                spot(9., f.x - 14.)
            },
            ..hold(near, "support", option)
        });
        for (k, &i) in home.iter().enumerate() {
            let x = [-9., 9., 0.][k];
            jobs.push(hold(i, "support", V::X * x - d * [2., 2., 9.][k]));
        }
        // Defenders: one on the near post, one in front of it, the rest pick
        // up a runner. A counter team leaves two up the field.
        let us = |k: usize| f.at(1 - team, k);
        let full = if (f.anchor(us(1)).x - s.spot.x).abs() < f.x {
            [1, 4]
        } else {
            [4, 1]
        };
        jobs.push(hold(us(full[0]), "guard", spot(0.8, 3.)));
        jobs.push(hold(us(6), "guard", spot(4.8, 2.6)));
        jobs.push(hold(us(9), "support", d * 6. - V::X * at * 4.));
        let mut free = vec![2, 3, full[1], 5, 7, 8, 10];
        if self.styles[1 - team] == Style::Counter {
            free.pop();
            jobs.push(hold(us(10), "support", d * 10. + V::X * at * 9.));
        }
        let runners: Vec<_> = jobs[..attack.len()].to_vec();
        for (r, k) in runners.iter().zip(&free) {
            // Goal side, half a step off the runner's line.
            let run = (r.goal - r.start).normalize_or(d);
            let beside = side(run)
                * if side(run).x * r.start.x > 0. {
                    -1.
                } else {
                    1.
                };
            let start = r.start + run * 0.45 + beside * 0.8;
            jobs.push(Job {
                mark: Some(r.player),
                ..hold(us(*k), "mark", start)
            });
        }
        for (k, p) in
            free[runners.len()..]
                .iter()
                .zip([spot(16.5, -1.), spot(8., f.x - 16.5), spot(9., -3.)])
        {
            jobs.push(hold(us(*k), "guard", p));
        }
        let (receiver, target) = match k {
            5 => (edge, arc),
            6 => (near, option),
            k => (jobs[k].player, jobs[k].goal),
        };
        let short = kind == "short";
        // Whipped in towards the goal, or swung away from it.
        let curl = if chance(self.tick, taker, 12) < 0.6 {
            26.
        } else {
            -22.
        };
        let serve = (!short).then(|| {
            let w = (target - s.spot).normalize_or(d).cross(d) * curl;
            (launch(s.spot, target + UP * height, time, w), w)
        });
        Routine {
            kind,
            team,
            taker,
            jobs,
            plan: Plan {
                kind: if short { "pass" } else { "cross" },
                target,
                receiver: Some(receiver),
            },
            serve,
            height,
            // Arrive with the ball: the shorter its flight, the earlier the run.
            lead: if short {
                40
            } else {
                ((2.1 - time) / DT) as u32
            },
            kicked: None,
            shot: None,
            run: None,
            seen: None,
        }
    }
    fn free_kick(&self, s: Restart) -> Option<Routine> {
        let f = self.field;
        let d = f.dir(s.team);
        let left = f.z - s.spot.dot(d);
        let range = flat(s.spot).distance(d * f.z);
        let central = s.spot.x.abs() < left * 0.95;
        if central && (range < 26. || range < 31. && chance(self.tick, s.team, 17) < 0.45) {
            return Some(self.direct(s, range));
        }
        (left < 40. && range > 17.).then(|| self.deliver(s))
    }
    /// Players of a defensive wall, and where they stand.
    fn wall_spots(&self, s: Restart, range: f32) -> Vec<V> {
        let f = self.field;
        let d = f.dir(s.team);
        let count = match range {
            r if r < 21. => 5,
            r if r < 26. => 4,
            _ => 3,
        };
        // The wall takes the near post, the keeper the rest of the goal.
        let near = if s.spot.x.abs() < 0.5 {
            1.
        } else {
            s.spot.x.signum()
        };
        let post = d * f.z + V::X * near * 3.5;
        let way = (post - flat(s.spot)).normalize_or(d);
        let inward = V::X * -near;
        let across = (inward - way * inward.dot(way)).normalize_or(inward);
        (0..count)
            .map(|k| flat(s.spot) + way * 9.25 + across * (k as f32 * 0.57 - 0.4))
            .collect()
    }
    fn direct(&self, s: Restart, range: f32) -> Routine {
        let f = self.field;
        let d = f.dir(s.team);
        let us = |k: usize| f.at(1 - s.team, k);
        let taker = self.specialist(s.team);
        let near = if s.spot.x.abs() < 0.5 {
            1.
        } else {
            s.spot.x.signum()
        };
        let wall = self.wall_spots(s, range);
        // Over the wall into the near corner, or bent into the far one.
        let first = if chance(self.tick, taker, 18) < 0.65 {
            near
        } else {
            -near
        };
        // Topspin brings it down behind the wall, sidespin bends it outwards.
        let goal = d * f.z + V::X * first * 3. + UP * 1.75;
        let way = flat(goal - s.spot).normalize_or(d);
        let bend = V::X * first - way * way.x * first;
        let w = way.cross(-UP) * 34. + way.cross(bend) * 26.;
        let v = launch(s.spot, goal, range / 27., w);
        // Midfielders and forwards stand in the wall, tallest reach first.
        let mut jobs: Vec<_> = [6, 5, 7, 9, 8]
            .iter()
            .zip(&wall)
            .map(|(&k, &p)| Job {
                player: us(k),
                role: "wall",
                start: p,
                goal: p,
                mark: None,
            })
            .collect();
        let cover = d * (f.z - 0.7) - V::X * near * 0.9;
        jobs.push(Job {
            player: us(0),
            role: "keeper",
            start: cover,
            goal: cover,
            mark: None,
        });
        Routine {
            kind: "direct",
            team: s.team,
            taker,
            jobs,
            plan: Plan {
                kind: "shot",
                target: flat(goal),
                receiver: None,
            },
            serve: Some((v, w)),
            height: 0.,
            lead: 0,
            kicked: None,
            shot: None,
            run: None,
            seen: Some(12),
        }
    }
    /// A free kick swung into the box behind a line of defenders.
    fn deliver(&self, s: Restart) -> Routine {
        let f = self.field;
        let team = s.team;
        let d = f.dir(team);
        let us = |k: usize| f.at(1 - team, k);
        let at = if s.spot.x < 0. { -1. } else { 1. };
        let left = f.z - s.spot.dot(d);
        let taker = self.specialist(team);
        // Both teams line up level, never deeper than the ball allows.
        let line = (left - 3.).clamp(9., 17.);
        let spot = |depth: f32, x: f32| d * (f.z - depth) + V::X * at * x;
        let mut attack = vec![f.at(team, 2), f.at(team, 3)];
        let mut others: Vec<_> = (5..11)
            .map(|k| f.at(team, k))
            .filter(|&i| i != taker)
            .collect();
        others.sort_by(|&a, &b| {
            // Those sent off come last, so their jobs fall away.
            let depth = |i: usize| f.anchor(i).dot(d) - if f.gone(i) { 200. } else { 0. };
            depth(b).total_cmp(&depth(a))
        });
        attack.extend(&others[..3]);
        let goals = [
            ("near", spot(8., 2.8)),
            ("far", spot(8.6, -4.5)),
            ("spot", spot(10., -1.)),
            ("near", spot(8.5, 4.5)),
            ("far", spot(8., -6.5)),
        ];
        let mut jobs = Vec::new();
        for (k, (&player, (role, goal))) in attack.iter().zip(goals).enumerate() {
            let x = [3.5, -3., 0.2, 6.5, -6.5][k];
            jobs.push(Job {
                player,
                role,
                start: spot(line + 1.4, x),
                goal,
                mark: None,
            });
        }
        let markers = [2, 3, 5, 1, 4];
        for k in 0..5 {
            let a = jobs[k];
            jobs.push(Job {
                player: us(markers[k]),
                role: "mark",
                start: spot(line, [3.5, -3., 0.2, 6.5, -6.5][k] + 0.3),
                goal: a.goal,
                mark: Some(a.player),
            });
        }
        let k = [0, 1, 2][((chance(self.tick, taker, 19) * 3.) as usize).min(2)];
        let target = jobs[k].goal;
        let gap = flat(s.spot).distance(target);
        let w = (target - s.spot).normalize_or(d).cross(d) * 22.;
        let serve = launch(s.spot, target + UP * 1.95, (gap / 17.).clamp(1.4, 2.3), w);
        Routine {
            kind: "delivery",
            team,
            taker,
            plan: Plan {
                kind: "cross",
                target,
                receiver: Some(jobs[k].player),
            },
            jobs,
            serve: Some((serve, w)),
            height: 1.95,
            lead: 24,
            kicked: None,
            shot: None,
            run: None,
            seen: None,
        }
    }
    /// Launch of a rehearsed kick. Marks the routine as under way.
    pub(super) fn serve(&mut self, restart: Option<&str>, team: usize) -> Option<(V, V)> {
        restart?;
        let m = &mut self.data.mechanics;
        let r = self.routine.as_mut()?;
        r.kicked = Some(self.tick);
        self.served = Some((team, self.tick));
        match r.kind {
            "short" => m.short_corners[team] += 1,
            "direct" => m.direct_free_kicks[team] += 1,
            "penalty" => {}
            _ => m.deliveries[team] += 1,
        }
        r.serve
    }
    /// Runs and jostling while the ball still lies dead.
    pub(super) fn stir(&mut self, left: u32) {
        let Some(mut routine) = self.routine.take() else {
            return;
        };
        if let Some(s) = self.dead {
            let keeper = self.players[(1 - routine.team) * self.field.n].pos;
            let goal = self.field.dir(routine.team) * self.field.z;
            routine.watch(left, keeper, s.spot, goal);
            if left <= penalty::RUN
                && let Some(next) = routine.approach(s.spot, left - 1)
            {
                let r = &mut self.players[routine.taker];
                r.steer((next - r.pos) / DT, 400.);
                r.run_feet(left < 24);
            }
        }
        let going = left <= routine.lead;
        let moving = matches!(
            routine.kind,
            "near" | "far" | "middle" | "edge" | "short" | "delivery"
        );
        if moving || going || self.laws.early.is_some() && left <= 40 {
            for job in &routine.jobs {
                let r = self.players[job.player];
                let sway = || {
                    let t = self.tick as f32 * DT * 1.7 + job.player as f32 * 2.1;
                    V::new(t.sin(), 0., (t * 0.7).cos()) * 0.55
                };
                let (target, pace) = match (job.mark, job.role) {
                    (Some(j), _) => {
                        let gap = job.start - routine.start(j);
                        (self.players[j].pos + gap, if going { 5. } else { 1.6 })
                    }
                    (_, "early") if left <= 40 => (job.goal, 6.2),
                    (_, "keeper") if going => (job.goal, 3.),
                    _ if going && job.start != job.goal => (job.goal, 6.2),
                    (_, "near" | "far" | "spot") if !going => (job.start + sway(), 1.3),
                    _ => continue,
                };
                let dir = self.field.dir(job.player / self.field.n);
                let r2 = &mut self.players[job.player];
                r2.steer((target - r.pos).clamp_length_max(1.) * pace, 8.);
                if job.role == "keeper" {
                    r2.face = dir;
                }
            }
            self.bump();
            // Nobody gets pushed inside the ten yards.
            let spot = self.dead.map_or(V::ZERO, |s| flat(s.spot));
            for i in self.field.ids(1 - routine.team).skip(1) {
                let gap = self.players[i].pos - spot;
                if gap.length() < 9.15 {
                    self.players[i].pos = spot + gap.normalize_or(F) * 9.15;
                }
            }
            for job in &routine.jobs {
                self.players[job.player].run_feet(false);
            }
        }
        self.routine = Some(routine);
    }
    /// Part of a set piece that is still on after the kick.
    pub(super) fn duty(
        &self,
        i: usize,
        drop: Option<(V, f32)>,
        near: &[usize],
    ) -> Option<(&'static str, V)> {
        let routine = self.routine.as_ref()?;
        routine.kicked?;
        let job = routine.jobs.iter().find(|j| j.player == i);
        if let Some(late) = routine.seen
            && i.is_multiple_of(self.field.n)
        {
            // The keeper sees it late, then moves to where it crosses the line.
            let d = self.field.dir(routine.team);
            let (p, v) = self.sight;
            let seen = self.tick >= routine.kicked? + late && v.dot(d) > 4.;
            let j = job?;
            let mut cross = p;
            fly(p, v, self.spin, 2 * HZ, |_, b| {
                cross = b;
                b.dot(d) > self.field.z - 0.6
            });
            let x = if seen {
                cross.x.clamp(-3.4, 3.4)
            } else {
                j.goal.x
            };
            return Some(("keeper", V::new(x, 0., j.goal.z)));
        }
        if matches!(routine.kind, "penalty" | "direct") {
            return job
                .filter(|j| j.role == "wall" || routine.kind == "penalty")
                .map(|j| (j.role, j.goal));
        }
        let (at, time) = drop?;
        let job = job?;
        let goal = self.field.dir(routine.team) * self.field.z;
        // Everybody close to where it comes down goes for the ball.
        if near.contains(&i) {
            if time < 0.3 && self.pending == Some(i) {
                return None;
            }
            // Arrive behind the ball: attackers facing goal, defenders away.
            let way = (goal - at).normalize_or_zero() * 0.3;
            return Some((
                job.role,
                if i / self.field.n == routine.team {
                    at - way
                } else {
                    at + way
                },
            ));
        }
        if let Some(j) = job.mark {
            let r = self.players[j];
            let p = r.pos + r.vel * 0.3;
            return Some(("mark", p + (goal - p).normalize_or_zero() * 0.8));
        }
        Some((job.role, job.goal))
    }
    /// The two players of each side with the shortest way to a dropping ball.
    pub(super) fn contenders(&self, drop: Option<(V, f32)>) -> Vec<usize> {
        let (Some(r), Some((at, _))) = (&self.routine, drop) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for team in 0..2 {
            let mut near: Vec<_> = r
                .jobs
                .iter()
                .map(|j| j.player)
                .filter(|&i| i / self.field.n == team && i % self.field.n != 0)
                .filter(|&i| self.players[i].pos.distance(at) < 9.)
                .collect();
            near.sort_by(|&a, &b| {
                let gap = |i: usize| {
                    self.players[i].pos.distance(at) - if self.pending == Some(i) { 2. } else { 0. }
                };
                gap(a).total_cmp(&gap(b))
            });
            out.extend(near.into_iter().take(2));
        }
        out
    }
    /// A cross for `receiver` is in the air already. The players in `near`
    /// attack it as they would at a corner.
    pub(super) fn crossed(&mut self, taker: usize, receiver: usize, near: &[usize], height: f32) {
        self.routine = Some(Routine {
            kind: "cross",
            team: taker / self.field.n,
            taker,
            jobs: near
                .iter()
                .map(|&player| Job {
                    player,
                    role: "attack",
                    start: self.players[player].pos,
                    goal: self.players[player].pos,
                    mark: None,
                })
                .collect(),
            plan: Plan {
                kind: "cross",
                target: self.players[receiver].pos,
                receiver: Some(receiver),
            },
            serve: None,
            height,
            lead: 0,
            kicked: Some(self.tick),
            shot: None,
            run: None,
            seen: None,
        });
        self.last = taker;
        self.pending = Some(receiver);
        self.data.mechanics.deliveries[taker / self.field.n] += 1;
    }
    /// A set piece is over once somebody else has played the ball.
    pub(super) fn wind_up(&mut self) {
        let over = self.routine.as_ref().is_some_and(|r| {
            r.kicked.is_some_and(|t| {
                self.owner.is_some()
                    || self.trial.is_some()
                    || self.last != r.taker
                    || self.tick - t > 3 * HZ
            })
        });
        if over {
            self.routine = None;
        } else if let Some(r) = &self.routine
            && r.kind == "direct"
            && r.kicked.is_some_and(|t| self.tick == t + 14)
            // Some walls stay down.
            && chance(self.tick, r.taker, 20) < 0.7
        {
            for job in r.jobs.iter().filter(|j| j.role == "wall") {
                self.jump[job.player] = Some(self.tick);
            }
        }
    }
    /// Extra speed of the forehead in m/s. Unless ordered otherwise, players
    /// put everything into headers at goal and clearances.
    pub(super) fn head_snap(&self, i: usize, p: V) -> f32 {
        if let Some((_, snap)) = self.heading_plan(i, p) {
            return snap * self.head_quality(i);
        }
        let order = self.header_order(i).unwrap_or_default();
        let snap = match order.power {
            Power::Soft => 0.,
            Power::Firm => 3.5,
            Power::Hard => 7.,
            Power::Usual if order.act == Act::Pass => 0.,
            Power::Usual => {
                let f = self.field;
                let depth = p.dot(f.dir(i / f.n));
                let near = f.z - depth < 14. && p.x.abs() < 11.;
                let away = f.z + depth < 18.;
                if order.act == Act::Shot || near || away {
                    7.
                } else {
                    0.
                }
            }
        };
        snap * self.head_quality(i)
    }
    /// The forehead turns the ball towards goal, or away from the own one.
    /// The neck can only correct so much of where the ball strikes the head.
    pub(super) fn head_towards(&self, i: usize, p: V, v: V, n: V, head: V) -> V {
        self.aim_header(i, p, v, n, head, None)
    }

    /// Way from the ball to where this header should go, if anywhere.
    pub(super) fn header_wish(&self, i: usize, p: V) -> Option<V> {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let depth = p.dot(d);
        let order = self.header_order(i);
        let act = order.map_or(Act::Keep, |c| c.act);
        let mate = order.map(|c| team * f.n + c.mate);
        Some(if let Some(target) = self.aim_point(i, p) {
            target - p
        } else if let Some((target, _)) = self.heading_plan(i, p) {
            target - p
        } else if act == Act::Pass
            && let Some(j) = mate.filter(|&j| j != i && j < (team + 1) * f.n)
        {
            // Down to the feet of a teammate.
            let q = self.players[j];
            q.pos + q.vel * 0.4 + UP * 0.3 - p
        } else if act == Act::Shot || f.z - depth < 14. && p.x.abs() < 11. {
            if let Some(point) = self.placed[i] {
                return Some(point - p);
            }
            let keeper = self.players[(1 - team) * f.n].pos;
            let x = if keeper.x > p.x * 0.2 { -2.7 } else { 2.7 };
            d * f.z + V::X * x + UP * 0.8 - p
        } else if f.z + depth < 18. {
            // Clear it high and wide.
            d * 9. + V::X * p.x.signum() * 7. + UP * 5.
        } else {
            return None;
        })
    }

    pub(super) fn aim_header(
        &self,
        i: usize,
        p: V,
        v: V,
        n: V,
        head: V,
        strike: Option<heading::Heading>,
    ) -> V {
        let Some(wish) = self.header_wish(i, p) else {
            return n;
        };
        // Turn the forehead until the ball would leave along the wish.
        let wish = wish.normalize_or(self.field.dir(i / self.field.n));
        let snap = strike.map_or_else(|| self.head_snap(i, p), |s| s.drive_mps);
        let mut best = (wish * 11. - v).normalize_or(n);
        for _ in 0..12 {
            let rel = v - head - best * snap;
            let impulse = match strike {
                Some(s) => s.impulse(rel, best),
                None => header::impulse(rel, best),
            };
            let out = v + impulse / MASS;
            best = (best + (wish - out.normalize_or(wish)) * 0.5).normalize_or(best);
        }
        let angle = n.angle_between(best);
        if angle < 0.001 {
            return n;
        }
        let control = strike.map_or(1., |s| s.alignment * s.timing);
        n.lerp(
            best,
            (0.75 * self.head_quality(i) * control / angle).min(1.),
        )
        .normalize_or(n)
    }
}
impl Routine {
    fn start(&self, player: usize) -> V {
        self.jobs
            .iter()
            .find(|j| j.player == player)
            .map_or(V::ZERO, |j| j.start)
    }
    #[cfg(test)]
    pub fn job(&self, player: usize, role: &str) -> bool {
        self.jobs
            .iter()
            .any(|j| j.player == player && j.role == role)
    }
}
