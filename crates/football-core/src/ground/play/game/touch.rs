use super::*;
mod receive;
mod settle;
use goalkeeper::handling::{self, Glove, Handling};

/// Control available at the instant of a deliberate kick or header.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Execution {
    pub balance: f32,
    pub fatigue: f32,
    pub contest: f32,
    pub quality: f32,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Contact {
    pub tick: u32,
    pub fraction: f32,
    pub player: usize,
    pub part: &'static str,
    pub action: &'static str,
    pub ball: [f32; 3],
    pub center: [f32; 3],
    pub before: [f32; 3],
    pub after: [f32; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub execution: Option<Execution>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<heading::Heading>,
}
/// What the keeper does with the hands.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Reach {
    Rest,
    Stand,
    /// Bring the inner edges of the gloves together to brace a hard, low shot.
    Brace,
    /// Relative flight of a descending cross, including the keeper's approach.
    Cradle(V),
    /// Down at the feet of a carrier.
    Dive,
}
#[derive(Clone, Copy, Default)]
pub(super) struct Keeper {
    lean: V,
    hands: [V; 2],
    ready: bool,
    last_push: Option<u32>,
    pub(super) recover: u32,
    pub(super) grounded: u32,
}
impl Keeper {
    pub fn apply(&self, rig: &mut Rig) {
        if !self.ready {
            return;
        }
        // The head stays above the ball when going down.
        rig.points[0] += self.lean + UP * (-0.9 - self.lean.y).max(0.);
        rig.points[1] += self.lean * 0.58;
        rig.points[5] = self.hands[0];
        rig.points[6] = self.hands[1];
    }
    pub(super) fn track(&mut self, rig: Rig, target: V, dir: V, active: Reach, dt: f32) {
        let hip = rig.points[2];
        let offset = target - hip;
        // Upright until there is a ball to reach for.
        let lean = if active == Reach::Dive {
            // Down on the side with the arms out in front.
            V::X * offset.x.clamp(-0.72, 0.72) + dir * 0.6 - UP * 1.3
        } else if matches!(active, Reach::Stand | Reach::Brace | Reach::Cradle(_)) {
            V::X * offset.x.clamp(-0.72, 0.72) + UP * (offset.y - 0.53).clamp(-0.85, 0.08)
        } else {
            V::ZERO
        };
        let pace = if active == Reach::Dive { 5.5 } else { 3.8 };
        self.lean += (lean - self.lean).clamp_length_max(dt * pace);
        let chest = rig.points[1] + self.lean * 0.58;
        let spread = match active {
            Reach::Brace => side(dir) * 0.095,
            Reach::Cradle(relative) => {
                // A sideways cross otherwise reaches one glove much earlier.
                // Rotate the palm pair into the plane across the incoming
                // velocity. Keep left/right order and the same reach limit.
                let across = side(dir);
                let flight = relative.normalize_or_zero();
                let axis = across - flight * flight.dot(across);
                axis.normalize_or(across) * 0.10
            }
            _ => side(dir) * 0.12,
        };
        for k in 0..2 {
            let shoulder = chest + side(rig.face) * sign(k) * 0.19;
            let wanted = target + spread * sign(k);
            let current = if self.ready {
                self.hands[k]
            } else {
                rig.points[5 + k]
            };
            let hand = current + (wanted - current).clamp_length_max(dt * 7.8);
            self.hands[k] = shoulder + (hand - shoulder).clamp_length_max(0.62);
            self.hands[k].y = self.hands[k].y.max(0.10);
        }
        self.ready = true;
    }
}
impl Match {
    fn execution(&self, i: usize, header: bool) -> Option<Execution> {
        if self.legacy_physics {
            return None;
        }
        let contest = if header { self.contest(i) } else { 0. };
        Some(Execution {
            balance: self.players[i].balance,
            fatigue: self.data.fitness[i].fatigue(),
            contest,
            quality: if header {
                self.head_quality(i)
            } else {
                self.technique(i)
            },
        })
    }

    // Yield the animated extremities after impact, including the backswing
    // during recovery. Never push the ball a second time to correct a pose.
    pub(super) fn separate_limbs(&mut self, p: V) {
        for (i, r) in self.players.iter_mut().enumerate() {
            if flat(p - r.pos).length_squared() > 4. {
                continue;
            }
            let h = active::lift(
                self.drives.get(i),
                self.data.fitness[i],
                self.jump[i],
                self.tick,
            );
            for (j, toe) in r.toes.iter_mut().enumerate() {
                // Yield the same surface that the sweep tested. Store the
                // correction back in runner coordinates, before the step.
                let offset = self.drives.get(i).map_or(V::ZERO, |d| d.foot_offset(j));
                let delta = *toe + offset + UP * h - p;
                if delta.length_squared() < (R + TOE).powi(2) {
                    let dir = flat(delta).normalize_or(side(r.face) * sign(j));
                    *toe = flat(p - offset)
                        + dir * ((R + TOE + 0.0001).powi(2) - delta.y * delta.y).sqrt()
                        + UP * toe.y;
                }
            }
            if i.is_multiple_of(self.field.n) {
                let k = &mut self.keepers[i / self.field.n];
                for (j, hand) in k.hands.iter_mut().enumerate() {
                    let local = if self.legacy_physics { p } else { p - UP * h };
                    let delta = *hand - local;
                    if delta.length_squared() < (R + 0.095).powi(2) {
                        *hand = local + delta.normalize_or(side(r.face) * sign(j)) * (R + 0.0951);
                        hand.y = hand.y.max(0.10);
                    }
                }
            }
        }
    }
    pub(super) fn reach(&mut self, p: V, v: V) {
        let f = self.field;
        let swerve = self.owner.and_then(|i| Some((i, self.swerve_way(i)?)));
        // Go down at the feet of an opponent, or gather the ball from the own
        // ones before somebody gets there.
        let grab = [0, 1].map(|t| {
            let i = t * f.n;
            let near = flat(p).distance(self.players[i].pos);
            self.handles(t, p)
                && match self.owner {
                    None => near < 10.,
                    Some(o) if o == i => !self.held && self.closest(i) < 7.,
                    Some(o) => o / f.n != t && near < 2.4,
                }
        });
        let reads = if self.full_physics {
            [0, 1].map(|team| self.header_gloves(team, p, v))
        } else {
            [None; 2]
        };
        // An opponent on the ball, or about to be.
        let near_foe = [0, 1].map(|t| {
            f.ids(1 - t)
                .any(|j| self.players[j].pos.distance(flat(p)) < 1.3)
        });
        let winding = self.strike.map(|s| s.0).filter(|&i| self.winding(i));
        for (i, r) in self.players.iter_mut().enumerate() {
            let team = i / f.n;
            let dir = f.dir(team);
            if i.is_multiple_of(f.n) {
                let k = &mut self.keepers[team];
                let base = Rig::runner_pose(*r, "keeper", "set", 0.015);
                let delay = if self.composure
                    && reads[team].is_none()
                    && self.owner.is_none()
                    && self.pilot[i].is_none()
                {
                    handling::reaction(*r, p, v, dir)
                } else {
                    16 + (r.vel.length() * 3.) as u32
                };
                let active =
                    grab[team] && self.tick >= k.recover && self.tick >= self.since + delay;
                let dive = active
                    && reads[team].is_none()
                    && p.y < 0.5
                    && near_foe[team]
                    && flat(p).distance(r.pos) < 2.4
                    && (p - r.pos).dot(dir) > 0.2;
                let high = self
                    .high_ball
                    .filter(|c| c.player == i && active && c.meet <= self.tick + 47);
                let target = if let Some(c) = high {
                    // Track in the pre-jump coordinates of Keeper::track.
                    // Match::pose adds the actual lift to the complete rig.
                    let lift = active::lift(
                        self.drives.get(i),
                        self.data.fitness[i],
                        self.jump[i],
                        self.tick,
                    );
                    c.ball - UP * lift
                } else if let Some(at) = reads[team].filter(|_| active) {
                    at
                } else if dive {
                    let at = p + v * 0.08;
                    let far = flat(at - r.pos).clamp_length_max(1.);
                    r.pos + far + UP * 0.17
                } else if active {
                    // Meet the flight in front of the keeper instead of
                    // chasing the instantaneous ball position through goal.
                    let arrival = ((p - r.pos).dot(dir) - 0.44) / (-v.dot(dir)).max(0.2);
                    let dt = arrival.clamp(0., 0.38);
                    let intercept = p + v * dt - UP * (4.905 * dt * dt);
                    V::new(intercept.x, intercept.y.max(0.17), r.pos.z + dir.z * 0.44)
                } else {
                    r.pos + dir * 0.45 + UP * 1.04
                };
                if self.realistic_physics
                    && active
                    && high.is_none()
                    && !dive
                    && self.jump[i].is_none()
                    && self.pilot[i].is_none()
                    && self.owner.is_none()
                    && v.dot(dir) < -2.
                {
                    let react = self
                        .header_read
                        .and_then(|h| h.reaction(i))
                        .unwrap_or(self.since + 16);
                    let eta = ((p - r.pos).dot(dir) - 0.44) / -v.dot(dir);
                    if let Some(age) = self.tick.checked_sub(react) {
                        let fit = self.data.fitness[i].capacity();
                        let push = if self.realism_pass {
                            handling::save_push(*r, target, eta, fit, age)
                        } else {
                            handling::push(*r, target, eta, fit, age)
                        };
                        if push != 0. {
                            r.vel.x += push;
                            if k.last_push != Some(react) {
                                k.last_push = Some(react);
                                self.data.mechanics.full.as_mut().unwrap().keeper_pushes += 1;
                                self.data.fitness[i].explode();
                            }
                        }
                    }
                }
                k.track(
                    base,
                    target,
                    dir,
                    if dive
                        || (self.realism_pass
                            && active
                            && high.is_none()
                            && reads[team].is_none()
                            && self.jump[i].is_none()
                            && self.owner.is_none()
                            && self.pilot[i].is_none()
                            && handling::low_dive(*r, p, v, dir, target))
                    {
                        Reach::Dive
                    } else if self.match_tuning && high.is_some() && v.y < -1. {
                        Reach::Cradle(v - r.vel)
                    } else if self.match_tuning
                        && active
                        && high.is_none()
                        && self.owner.is_none()
                        && self.pilot[i].is_none()
                        && v.dot(dir) < -12.
                        && target.y < 1.45
                    {
                        Reach::Brace
                    } else if active {
                        Reach::Stand
                    } else {
                        Reach::Rest
                    },
                    DT * self.data.fitness[i].capacity(),
                );
            }
            if p.y > 0.44 || flat(p).distance(r.pos) > 1.15 || self.jump[i].is_some() {
                continue;
            }
            if self.tick < self.recovery[i] {
                continue;
            }
            let carry = self.owner == Some(i);
            let receiving = self.trial.is_some_and(|(j, _)| i == j);
            let strike = self.strike.filter(|(id, _, _)| *id == i);
            let course = if let Some(way) = swerve.filter(|s| s.0 == i).map(|s| s.1) {
                way
            } else if let Some(c) = self.pilot[i] {
                c.way(dir).normalize_or(r.face)
            } else if matches!(self.roles[i], "shield" | "feint" | "beat" | "rush") {
                self.guard
            } else {
                f.course(team, flat(p), self.roles[i])
            };
            let axis = if let Some((_, plan, _)) = strike {
                (plan.target - flat(p)).normalize_or(dir)
            } else if receiving || carry {
                (course * 2. + r.vel).normalize_or(dir)
            } else {
                (-flat(v)).normalize_or((flat(p) - r.pos).normalize_or(dir))
            };
            let lane = (p - r.pos).dot(side(r.face));
            if lane.abs() > 0.055 {
                r.active = usize::from(lane < 0.);
            }
            let j = r.active;
            let hip = r.pos + side(r.face) * 0.095 * sign(j) + r.face * 0.11;
            let behind = if let Some((_, _, t)) = strike {
                if winding == Some(i) {
                    0.30
                } else if self.tick - t < 6 {
                    0.24
                } else {
                    0.06
                }
            } else if carry || receiving {
                if r.cooldown > 0. { 0.29 } else { 0.13 }
            } else {
                0.04
            };
            let aim = flat(p + v * DT) - axis * behind;
            let goal =
                hip + (aim - hip).clamp_length_max(0.37) + UP * (p.y - 0.025).clamp(FLOOR, 0.22);
            // A blocked foot must unload before trying to reach again. The
            // withdrawing toe is still swept by the normal collision pass.
            let goal = if self.composure
                && !carry
                && !receiving
                && strike.is_none()
                && self.pilot[i].is_none()
            {
                receive::unload(&self.data.contacts, self.tick, i, j, hip, goal)
            } else {
                goal
            };
            // Stab at a dead ball. At normal pace the stance pulls the foot back
            // as fast as it reaches, and two players could block each other.
            let pace = if v.length() < 0.3 { 17. } else { 8.2 };
            r.toes[j] += (goal - r.toes[j]).clamp_length_max(pace * DT);
        }
    }
    pub(super) fn contacts(
        &mut self,
        ball: &mut RigidBody,
        start: V,
        old: &[Rig],
    ) -> Option<Restart> {
        if self.held {
            return None;
        }
        let f = self.field;
        let end = ball.translation();
        let mut first = 2.;
        let mut hit = None;
        for (i, prev) in old.iter().enumerate() {
            let down = self.drives.get(i).is_some_and(active::Drive::down);
            if flat(start).distance_squared(self.players[i].pos) > 4.
                || (self.tick < self.recovery[i] && !down)
            {
                continue;
            }
            if self.trial.map_or(self.last, |t| t.0) == i
                && self.tick < self.locked
                && (self.strike.is_none() || self.winding(i))
            {
                continue;
            }
            let rig = self.pose(i);
            let gloves = self.gloved(i, start);
            // Arms of outfield players count only when they give a foul away.
            let arms = !down && !gloves && self.handles_foul(i, start);
            for j in 0..if gloves || arms { 7 } else { 5 } {
                let motion = rig.points[j] - prev.points[j];
                // A lingering overlap after a block is not another strike.
                let delta = start - prev.points[j];
                let relative = end - start - motion;
                let t = if self.full_physics && j == 0 && !i.is_multiple_of(f.n) && !down {
                    heading::sweep_head(prev.face, delta, relative)
                } else {
                    let radius = R + rig.radius(j);
                    if delta.length_squared() < (radius - 0.0001).powi(2) {
                        continue;
                    }
                    header::sweep_radius(delta, relative, radius).1
                };
                if let Some(u) = t
                    && u < first
                {
                    first = u;
                    hit = Some((i, j, prev.points[j] + motion * u, motion / DT));
                }
            }
        }
        if let Some((i, j, center, mut speed)) = hit {
            let p = start.lerp(end, first);
            let high_save =
                self.high_ball.take().is_some_and(|c| c.player == i) && self.jump[i].is_some();
            let team = i / f.n;
            if self.offside & (1 << i) != 0 {
                return Some(Restart::new("offside", 1 - team, p));
            }
            if self.fed.is_some_and(|t| t * f.n != i) {
                self.fed = None;
            }
            if let Some(call) = self.touched(i, p) {
                return Some(call);
            }
            if j >= 5 && !self.gloved(i, start) {
                let v = ball.linvel();
                let call = self.handball(i, p, v);
                ball.set_translation(p, true);
                ball.set_linvel(v * 0.25, true);
                self.data.contacts.push(Contact {
                    tick: self.tick,
                    fraction: first,
                    player: i,
                    part: if j == 5 { "left_hand" } else { "right_hand" },
                    action: "handball",
                    execution: None,
                    heading: None,
                    ball: p.to_array(),
                    center: center.to_array(),
                    before: v.to_array(),
                    after: (v * 0.25).to_array(),
                });
                self.last = i;
                return Some(call);
            }
            let r = self.players[i];
            let v = ball.linvel();
            let mut n = (p - center).normalize_or(f.dir(team));
            // Low headers use the measured diving motion by default. An
            // explicit aiming or power order can add the same neck action
            // as a standing header even below the standing height threshold.
            let ordered_dive = self.dive.is_some_and(|d| d.can_head(i, self.tick))
                && self.header_order(i).is_some_and(|c| {
                    matches!(c.act, Act::Pass | Act::Shot)
                        || c.power != Power::Usual
                        || c.aim.is_some()
                });
            let diving = self.approach_for(i).is_some_and(aerial::Approach::diving);
            let down = self.drives.get(i).is_some_and(active::Drive::down);
            let full_header = self.full_physics && !i.is_multiple_of(f.n);
            let active_header = !down
                && j == 0
                && (p.y > 1.45
                    || ordered_dive
                    || diving
                    || (full_header && self.dive.is_some_and(|d| d.can_head(i, self.tick))));
            let driven =
                !self.drives.is_empty() && !i.is_multiple_of(f.n) && !diving && self.dive.is_none();
            let mut heading = (!down && j == 0 && !self.legacy_physics).then(|| {
                let face = old[i].face.lerp(r.face, first).normalize_or(r.face);
                heading::Heading::measure(
                    face,
                    n,
                    v - speed,
                    if active_header && !driven {
                        self.head_snap(i, p)
                    } else {
                        0.
                    },
                    self.neck_timing(i, first),
                )
            });
            let mut execution = None;
            if active_header {
                execution = self.execution(i, true);
                self.data.mechanics.contested_headers[team] += u32::from(self.contest(i) > 0.);
                if let Some(strike) = heading
                    && full_header
                {
                    let (normal, surface, measured) = self.drive_header(i, p, v, n, speed, strike);
                    n = normal;
                    speed = surface;
                    heading = Some(measured);
                } else if let Some(strike) = heading {
                    n = self.aim_header(i, p, v, n, speed, heading);
                    if driven {
                        // The swept head velocity already contains the motor.
                        // Record its contribution without adding it a second time.
                        heading.as_mut().unwrap().drive_mps = self.drives[i].neck_speed(n);
                    } else {
                        speed += n * strike.drive_mps;
                    }
                } else {
                    n = self.head_towards(i, p, v, n, speed);
                    speed += n * self.head_snap(i, p);
                }
            }
            let arm = -R * n;
            let rel = v + ball.angvel().cross(arm) - speed;
            if let Some((id, plan, t)) = self.strike
                && i == id
                && (3..=4).contains(&j)
                && self.tick >= t + 6
                && !self.winding(i)
            {
                ball.set_translation(p, true);
                // A knock spends sprint reserve. Record the state that
                // produced the kick, before charging for the ensuing run.
                let execution = self.execution(i, false);
                self.kick_contact(
                    ball,
                    i,
                    plan,
                    Some(ankle::Sweep {
                        foot: j - 3,
                        normal: n,
                        velocity: speed,
                    }),
                );
                let after = ball.linvel();
                let mut q = p + after * (DT * (1. - first));
                q.y = q.y.max(R);
                ball.set_translation(q, true);
                self.data.contacts.push(Contact {
                    tick: self.tick,
                    fraction: first,
                    player: i,
                    part: PARTS[j],
                    action: plan.kind,
                    execution,
                    heading: None,
                    ball: p.to_array(),
                    center: center.to_array(),
                    before: v.to_array(),
                    after: after.to_array(),
                });
                return None;
            }
            if self.volley.is_some_and(|(id, _)| id == i) && (3..=4).contains(&j) {
                if let Some(call) = self.dangerous(i, p) {
                    return Some(call);
                }
                ball.set_translation(p, true);
                let execution = self.execution(i, false);
                self.kick(ball, i, self.volley_plan(i));
                self.data.mechanics.volleys[team] += 1;
                let after = ball.linvel();
                ball.set_translation(p + after * (DT * (1. - first)), true);
                self.data.contacts.push(Contact {
                    tick: self.tick,
                    fraction: first,
                    player: i,
                    part: PARTS[j],
                    action: "shot",
                    execution,
                    heading: None,
                    ball: p.to_array(),
                    center: center.to_array(),
                    before: v.to_array(),
                    after: after.to_array(),
                });
                return None;
            }
            let mut impulse = if let Some(strike) = heading {
                strike.impulse(rel, n)
            } else if !down && j == 0 {
                header::impulse(rel, n)
            } else {
                header::contact_impulse(rel, n, if j >= 5 { 0.32 } else { 0.24 }, 8.)
            };
            let mut out = v + impulse / MASS;
            if let Some(r) = &self.routine
                && r.kicked.is_some()
                && r.height > 1.
                && team == r.team
                && i != r.taker
            {
                self.data.mechanics.deliveries_won[team] += 1;
            }
            if j == 0
                && (self.jump[i].is_some() || self.dive.is_some() || self.approach_for(i).is_some())
            {
                let t = (f.z - p.dot(f.dir(team))) / out.dot(f.dir(team)).max(0.1);
                let x = p.x + out.x * t;
                self.data.mechanics.headed_shots[team] += u32::from(t < 1.6 && x.abs() < 5.);
            }
            let old_owner = self.owner;
            let controlling = old_owner == Some(i) || self.trial.is_some_and(|(id, _)| id == i);
            let deliberate = matches!(
                self.roles[i],
                "race" | "press" | "keeper" | "charge" | "sweep" | "free"
            ) || controlling
                || self.pending == Some(i);
            let crowd = j >= 5 && self.crowded(i, p);
            let action = if down {
                "block"
            } else if j >= 5 {
                let high = self.contact_physics && p.y >= 1.45;
                let ready = self.keepers[team].recover <= self.tick;
                let fists = high_save && self.aerial(team, aerial::contest::FISTS);
                let k = &self.keepers[team];
                // Straight at the body, even a firm shot sticks.
                let central = (p - r.pos).dot(side(r.face)).abs() < 0.26;
                let firm = if central { 24.5 } else { 17. };
                let both = k.hands[0].distance(k.hands[1]) < 0.48;
                let pace = (v - r.vel).length();
                // Along the ground only what is slow enough to smother.
                let low = p.y > 0.26
                    || pace
                        < if matches!(self.roles[i], "charge" | "free") {
                            10.
                        } else {
                            7.
                        };
                let secure = !high_save
                    || (r.balance > 0.62
                        && pace < 18.
                        && [5, 6]
                            .iter()
                            .all(|&hand| old[i].points[hand].distance(p) < 0.42));
                let catch = secure && both && ready && pace < firm && low && !crowd;
                if v.dot(f.dir(team)) < -1. {
                    let t = (-f.z - p.dot(f.dir(team))) / v.dot(f.dir(team));
                    let goal_line = p + v * t - UP * (4.905 * t * t);
                    if t >= 0. && goal_line.x.abs() < 3.66 && goal_line.y < 2.44 {
                        self.data.saves[team] += 1;
                    }
                }
                let handling = self.realistic_physics.then(|| {
                    let rig = self.pose(i);
                    let other = 11 - j; // glove indices are 5 and 6
                    let far = old[i].points[other].lerp(rig.points[other], first);
                    let glove = Glove {
                        incoming: v,
                        hand: speed,
                        normal: n,
                        spin: ball.angvel(),
                        // Closed fists leave no second palm behind the ball.
                        far_distance: if fists {
                            f32::INFINITY
                        } else {
                            far.distance(p)
                        },
                        support: r.balance * self.data.fitness[i].capacity(),
                    };
                    if high {
                        let chest = old[i].points[1].lerp(rig.points[1], first);
                        let shoulder = chest + side(r.face) * sign(j - 5) * 0.19;
                        if self.realism_pass {
                            let far_velocity = (rig.points[other] - old[i].points[other]) / DT;
                            let claim = if self.composure {
                                Glove::secure_claim
                            } else {
                                Glove::claim
                            };
                            claim(
                                &glove,
                                center - shoulder,
                                far - center,
                                far_velocity,
                                self.contest(i),
                                ready,
                            )
                        } else {
                            glove.high(center - shoulder, far - center, self.contest(i), ready)
                        }
                    } else if self.composure {
                        glove.redirect(
                            catch,
                            crowd || high_save,
                            p - r.pos,
                            f.dir(team),
                            p.x,
                            ready,
                        )
                    } else if self.realism_pass {
                        glove.save(catch, crowd || high_save, p - r.pos, f.dir(team))
                    } else {
                        glove.handle(catch, crowd || high_save)
                    }
                });
                let k = &mut self.keepers[team];
                if handling
                    .as_ref()
                    .map_or(catch, |h| matches!(h, Handling::Catch))
                {
                    out = r.vel;
                    self.held = true;
                    if high {
                        self.data.mechanics.full.as_mut().unwrap().aerial_catches += 1;
                    }
                    self.data.mechanics.claim_catches[team] += u32::from(high_save);
                    self.data.mechanics.smothers[team] +=
                        u32::from(old_owner.is_some_and(|o| o / f.n != team));
                    "catch"
                } else if handling.as_ref().map_or(crowd || high_save, |h| {
                    matches!(h, Handling::Punch | Handling::Fist(_))
                }) {
                    // Contact mode retains the direction of the glove hit.
                    k.recover = self.tick + 60;
                    let wide = V::X * if p.x < 0. { -0.7 } else { 0.7 };
                    self.data.mechanics.claim_punches[team] += u32::from(high_save);
                    out = if let Some(Handling::Fist(velocity)) = handling {
                        self.data.mechanics.full.as_mut().unwrap().aerial_punches += 1;
                        velocity
                    } else if self.legacy_physics {
                        (f.dir(team) + wide).normalize() * 12. + UP * 5.
                    } else {
                        high_ball::punch(v, r, n, f.dir(team), wide.x.signum())
                    };
                    self.data.mechanics.punches[team] += 1;
                    "punch"
                } else if let Some(rebound) = handling {
                    let stats = self.data.mechanics.full.as_mut().unwrap();
                    let (velocity, ticks) = match rebound {
                        Handling::Spill(v) => {
                            stats.keeper_spills += 1;
                            stats.aerial_spills += u32::from(high);
                            (v, 36)
                        }
                        Handling::Tip(v) => {
                            stats.keeper_tips += 1;
                            (v, 66)
                        }
                        Handling::Parry(v) => (v, 55),
                        _ => unreachable!(),
                    };
                    out = velocity;
                    k.recover = if self.composure && !high {
                        let reset = handling::reset_time(r, p, v - velocity, ticks);
                        k.recover.max(self.tick + reset)
                    } else {
                        self.tick + ticks
                    };
                    // A loose save can also follow a shot without a service.
                    self.box_play = Some(box_play::Phase::Loose {
                        hit: self.tick,
                        cause: "parry",
                        read: false,
                    });
                    "parry"
                } else {
                    k.recover = self.tick + 76;
                    let face = f.dir(team);
                    let push = (n + face * 1.2).normalize_or(face);
                    let parry = header::contact_impulse(v - r.vel, push, 0.36, 10.);
                    out = (v + parry / MASS + face * 1.2).clamp_length_max(v.length() * 0.85 + 1.5);
                    "parry"
                }
            } else if j == 0 {
                "header"
            } else if (3..=4).contains(&j) && deliberate && (v - r.vel).length() < 18. && p.y < 0.36
            {
                // Cushion with a compliant ankle, then meter the next touch.
                // The ball remains free between actual swept foot contacts.
                let ahead = if let Some(way) = self.swerve_way(i) {
                    way
                } else if let Some(way) = self.ordered_way(i) {
                    way
                } else if matches!(self.roles[i], "shield" | "feint" | "beat" | "rush") {
                    self.guard
                } else {
                    f.course(team, flat(p), self.roles[i])
                };
                let lead = (r.vel * 0.45 + ahead).normalize_or(ahead);
                let aim = flat(r.pos + lead * 0.32 - p);
                let stride = if matches!(self.roles[i], "drive" | "cut" | "beat" | "surge")
                    || self.chase == Some(i)
                {
                    5.4
                } else {
                    3.3
                };
                let rush = controlling && self.roles[i] == "rush";
                let swerve = self.swerve_touch(i);
                let desired = if let Some(way) = swerve {
                    way + aim * 1.5
                } else if rush {
                    // Out of the way of the legs, to be met again in stride.
                    let pace = r.vel.length();
                    let side = aim - ahead * aim.dot(ahead);
                    ahead * (pace + 1.7 - 0.1 * pace).min(8.) + side * 1.5
                } else {
                    (r.vel * 0.88 + aim * 2.8).clamp_length_max(stride)
                };
                let limit = if swerve.is_some() {
                    8.
                } else if rush {
                    6.
                } else if controlling {
                    3.8
                } else {
                    15. * self.data.fitness[i].capacity()
                };
                let quality = self.technique(i);
                if quality < 1. && self.data.fitness[i].fatigue() > 0. {
                    self.data.mechanics.tired_touches[team] += 1;
                }
                // A tired or unsteady ankle absorbs less of the incoming pace.
                let (desired, limit) = self
                    .live_carry(i)
                    .map_or((desired, limit), |carry| carry.touch(v, desired, limit));
                out = v + (desired - v).clamp_length_max(limit) * quality;
                if controlling { "dribble" } else { "trap" }
            } else if self.contact_physics && j == 1 {
                self.cushion = None;
                let hit = body::ChestContact {
                    point: p,
                    normal: n,
                    face: old[i].face.lerp(r.face, first).normalize_or(r.face),
                    torso: speed,
                    incoming: v,
                    spin: ball.angvel(),
                };
                if let Some(receive) = self.chest_receive(i, hit) {
                    execution = self.execution(i, false);
                    out = receive.velocity;
                    if receive.controlled { "chest" } else { "block" }
                } else {
                    "block"
                }
            } else if self.cushions(i, j, v, p) {
                out = self.cushioned(i, v);
                if j == 1 { "chest" } else { "thigh" }
            } else {
                "block"
            };
            // A foot pinned in a ricochet cannot generate a second full
            // swing in a few milliseconds. Keep the sweep, but only transfer
            // the supported leg motion as the ankle reloads.
            if self.match_tuning
                && action == "block"
                && (3..=4).contains(&j)
                && let Some(since) = block_age(&self.data.contacts, i, PARTS[j], self.tick)
            {
                let ankle = (speed - r.vel).clamp_length_max(45. * since);
                let surface = v + ball.angvel().cross(arm) - r.vel - ankle;
                out = v + header::contact_impulse(surface, n, 0.12, 3.) / MASS;
            }
            if self.realism_pass && (3..=4).contains(&j) {
                out = self.settle_boot(
                    i,
                    action,
                    settle::Boot {
                        point: p,
                        normal: n,
                        speed,
                        incoming: v,
                        spin: ball.angvel(),
                        fraction: first,
                    },
                    out,
                );
            }
            self.headed = match action {
                "header" => Some(team),
                // A save or a deflection by the others does not undo a header.
                "block" | "parry" | "punch" => self.headed.filter(|&t| t != team),
                _ => None,
            };
            if p.y < R + 0.02 && out.y < 0. {
                out.y = 0.;
            }
            out = out.clamp_length_max(35.);
            impulse = (out - v) * MASS;
            let articulated_share = if self.full_physics && self.skeletons[i].ready() {
                if self.contact_physics
                    && driven
                    && active_header
                    && let Some(h) = &mut heading
                {
                    let neck = self.neck_recoil(i, *h, impulse);
                    h.neck = Some(neck);
                    neck.joint_share
                } else if driven && j < 2 {
                    0.25
                } else {
                    1.
                }
            } else {
                0.
            };
            if articulated_share > 0. {
                self.transmit_ball(i, j, -impulse * articulated_share);
                if let Some(neck) = heading.as_mut().and_then(|h| h.neck.as_mut()) {
                    neck.rate_after = self.skull_rate(i).to_array();
                }
            }
            if driven && j < 2 {
                self.drives[i].recoil(i, -impulse * (1. - articulated_share), j == 0);
                self.data.mechanics.active.get_or_insert_default().recoils += 1;
            }
            let mut q = p + out * (DT * (1. - first));
            if q.y < R {
                q.y = R;
                out.y = out.y.abs() * 0.48;
            }
            ball.set_translation(q, true);
            ball.set_linvel(out, true);
            let spin = match action {
                "catch" => V::ZERO,
                "trap" | "dribble" => UP.cross(flat(out)) / R * 0.78,
                _ => ball.angvel() + arm.cross(impulse) / flight::INERTIA,
            };
            let turning = ball.angvel();
            ball.set_angvel(spin.clamp_length_max(95.), true);
            if self.aerial_ai != [0; 2]
                && let Some(h) = heading.as_mut()
            {
                h.impact = Some(heading::Impact {
                    skin: speed.to_array(),
                    spin_before: turning.to_array(),
                    spin_after: ball.angvel().to_array(),
                    target: self.header_wish(i, p).map(|w| (p + w).to_array()),
                    relay: self.relay_note(i, p),
                    late_s: self.header_clock(i).map(|t| t - (1. - first) * DT),
                });
            }
            self.data.contacts.push(Contact {
                tick: self.tick,
                fraction: first,
                player: i,
                part: PARTS[j],
                action,
                execution,
                heading,
                ball: p.to_array(),
                center: center.to_array(),
                before: v.to_array(),
                after: out.to_array(),
            });
            if matches!(action, "parry" | "punch" | "catch") {
                self.ground_keeper(i, p);
            }
            if let Some(other) = old_owner
                && other != i
            {
                self.finish_hold();
                if other / f.n != team {
                    self.recovery[other] = self.tick + 80;
                    self.log("tackle", team, Some(i), None, p);
                }
                self.owner = None;
            }
            if action == "catch" {
                self.log("catch", team, Some(i), None, p);
                self.acquire(i, ball);
                self.trial = None;
            } else if matches!(action, "trap" | "dribble") {
                if !controlling {
                    self.trial = Some((i, self.tick));
                }
                if self.owner.is_none() {
                    // A deliberate touch starts a new phase for either side,
                    // even if this player then fails to bring it under control.
                    self.offside = f.offside(team, p, &self.players) & !(1 << i);
                }
                let rush = controlling && self.roles[i] == "rush";
                self.players[i].cooldown = 0.14;
                self.locked = self.tick + if rush { 24 } else { 10 };
            } else if matches!(action, "chest" | "thigh") {
                self.cushion = Some(Cushion {
                    player: i,
                    from: self.last,
                    passed: self.pending.is_some(),
                });
                self.data.mechanics.body_traps[team] += 1;
                self.offside = f.offside(team, p, &self.players) & !(1 << i);
                self.last = i;
                self.pending = Some(i);
                self.locked = self.tick + 26;
            } else {
                if self.owner.is_some() {
                    self.finish_hold();
                }
                self.owner = None;
                self.trial = None;
                self.pending = None;
                self.log(action, team, Some(i), None, p);
                self.last = i;
                self.locked = self.tick + 10;
                self.loose = true;
                self.deflected(action);
                let mask = f.offside(team, p, &self.players) & !(1 << i);
                self.offside = if j == 0 && !down {
                    mask
                } else {
                    // A block or save refreshes the toucher's own side. It does
                    // not play opponents onside.
                    let own = ((1 << f.n) - 1) << (team * f.n);
                    self.offside & !own | mask
                };
            }
        }
        if let Some((i, t)) = self.trial {
            let r = self.players[i];
            let p = ball.translation();
            if flat(p).distance(r.pos) > 0.81 || (ball.linvel() - r.vel).length() > 5. || p.y > 0.42
            {
                self.trial = None;
                self.pending = None;
                self.last = i;
            } else if self.tick - t >= self.recovery_ticks(i, p, ball.linvel()) {
                self.acquire(i, ball);
                self.trial = None;
            }
        }
        None
    }
}

/// Consecutive passive contacts only. An intervening kick, save or
/// controlled touch starts a new contest.
fn block_age(hits: &[Contact], player: usize, part: &str, now: u32) -> Option<f32> {
    hits.iter()
        .rev()
        .take_while(|c| c.action == "block" && now.saturating_sub(c.tick) <= 6)
        .find(|c| c.player == player && c.part == part)
        .map(|c| (now - c.tick) as f32 * DT)
}

#[cfg(test)]
mod tuning_tests {
    use super::*;

    #[test]
    fn both_gloves_can_meet_a_descending_cross_from_either_wing() {
        for d in [F, -F] {
            for flank in [-1., 1.] {
                let r = Runner::new(V::ZERO, d, 0);
                let rig = Rig::runner_pose(r, "keeper", "set", 0.015);
                let target = d * 0.27 + UP * 1.62;
                let flight = V::X * (flank * 12.) - d * 3. - UP * 8.;
                let mut k = Keeper::default();
                for _ in 0..45 {
                    k.track(rig, target, d, Reach::Cradle(flight), DT);
                }
                let spacing = k.hands[0] - k.hands[1];
                assert!(spacing.dot(side(d)) > 0.);
                assert!(spacing.dot(flight).abs() < 1e-4);
                let ball =
                    target - flight.normalize() * ((R + 0.095).powi(2) - 0.10_f32.powi(2)).sqrt();
                for palm in k.hands {
                    assert!((palm.distance(ball) - (R + 0.095)).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn only_one_passive_boot_in_the_same_scramble_is_reloading() {
        let a = Contact {
            tick: 200,
            fraction: 0.5,
            player: 4,
            part: PARTS[3],
            action: "block",
            ball: [0.; 3],
            center: [0.; 3],
            before: [0.; 3],
            after: [0.; 3],
            execution: None,
            heading: None,
        };
        let b = Contact {
            tick: 201,
            player: 11,
            ..a
        };
        assert_eq!(block_age(&[a, b], 4, PARTS[3], 202), Some(2. * DT));
        assert_eq!(block_age(&[a, b], 4, PARTS[4], 202), None);
        assert_eq!(block_age(&[a, b], 4, PARTS[3], 207), None);
        let kick = Contact {
            action: "shot",
            ..b
        };
        assert_eq!(block_age(&[a, kick], 4, PARTS[3], 202), None);
    }

    #[test]
    fn bracing_closes_the_gap_between_gloves_without_extending_the_arm() {
        for d in [F, -F] {
            let r = Runner::new(V::ZERO, d, 0);
            let rig = Rig::runner_pose(r, "keeper", "set", 0.015);
            let target = d * 0.38 + UP * 1.22;
            let mut k = Keeper::default();
            for _ in 0..45 {
                k.track(rig, target, d, Reach::Stand, DT);
            }
            let gap = k.hands[0].distance(k.hands[1]);
            let previous = k.hands;
            k.track(rig, target, d, Reach::Brace, DT);
            assert!((gap - 0.24).abs() < 1e-4);
            assert!((k.hands[0].distance(k.hands[1]) - 0.19).abs() < 1e-4);
            for (j, old) in previous.iter().enumerate() {
                let shoulder = rig.points[1] + k.lean * 0.58 + side(d) * sign(j) * 0.19;
                assert!(k.hands[j].distance(*old) <= DT * 7.8);
                assert!(k.hands[j].distance(shoulder) <= 0.62001);
            }
        }
    }
}
