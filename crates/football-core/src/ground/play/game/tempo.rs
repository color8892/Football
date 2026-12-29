//! Built-in open-play decisions. Evaluate likely passing windows before
//! committing to the backswing. After release the ball remains fully free.
use super::*;

mod choice;

fn lead(receiver: Runner, p: V) -> V {
    let distance = receiver.pos.distance(p);
    // At short range lead a crossing runner. Over longer distances receivers
    // can brake and turn toward the pass. Avoid projecting a full sprint.
    let seconds = (distance / (6. + distance * 0.55)).min(0.50);
    receiver.pos + (receiver.vel * seconds).clamp_length_max(2.4)
}

impl Match {
    fn open_play(&self, i: usize) -> bool {
        self.calibrated
            && !self.held
            && self.dead.is_none()
            && !i.is_multiple_of(self.field.n)
            && self.pilot[i].is_none()
    }

    /// Begin looking for a pass when the presser is about half a second
    /// away, before the foot has to strike through an occupied lane.
    pub(super) fn release_window(&self, i: usize, wait: u32) -> u32 {
        if !self.open_play(i) || wait < 54 {
            return wait;
        }
        let r = self.players[i];
        let closing = self.field.ids(1 - i / self.field.n).any(|j| {
            let q = self.players[j];
            let gap = q.pos - r.pos;
            gap.length_squared() < 6.5 * 6.5
                && (gap + (q.vel - r.vel) * 0.46).length_squared() < 2.2 * 2.2
        });
        if self.tune_tempo() {
            return self.scan_time(i, wait, closing);
        }
        // Leave a carrier who has just received the ball time for the
        // first touch. A defender already within tackle distance still
        // activates the separate emergency path in play_ball.
        if closing { wait.min(180) } else { wait }
    }

    /// A late challenge, an oblique view of the goal and defenders crossing
    /// the strike line require a better opening than an unopposed finish.
    fn shooting_window(&self, i: usize, p: V, aim: V) -> bool {
        if self.tune_tempo() {
            return self.can_finish(i, p, aim);
        }
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let depth = f.z - p.dot(d);
        let distance = p.distance(d * f.z);
        if distance < 7.5 {
            return true;
        }
        let r = self.players[i];
        let way = (aim - p).normalize_or(d);
        let clear = f.ids(1 - team).skip(1).all(|j| {
            let opponent = self.players[j];
            let gap = opponent.pos - p;
            let along = gap.dot(way);
            let predicted = gap + opponent.vel * (along / 25.).clamp(0., 0.22);
            !(0.1..distance - 1.).contains(&along) || side(way).dot(predicted).abs() > 0.54
        });
        let stranded = self.players[(1 - team) * f.n].pos.distance(d * f.z) > 9.;
        let angle = depth / distance;
        let setup = r.face.dot(way) * 0.5 + r.balance - 1.;
        clear && (stranded || distance < 12. + angle * 6. + setup * 3.5)
    }

    /// The long outlet is useful only if the runner can meet the *ball*
    /// in time. Beating the nearest defender to an empty spot isn't enough.
    pub(super) fn counter_outlet(&self, i: usize, p: V) -> Option<Plan> {
        let plan = self.launch(i, p)?;
        if !self.composure || !self.tune_tempo() || !self.open_play(i) {
            return Some(plan);
        }
        let j = plan.receiver?;
        let gap = plan.target - p;
        let dir = gap.normalize_or_zero();
        let runner = self.players[j];
        let arrival =
            (plan.target - runner.pos - runner.vel * 0.4).length() / (6.8 * self.skills[j].pace);
        let long = plan.kind == "long";
        let travel = if long { 1.5 } else { gap.length() / 12. };
        let r = self.players[i];
        let pressured = self.closest(i) < 1.6;
        let ready = self.tick >= self.recovery[j]
            && !self.drives.get(j).is_some_and(active::Drive::down)
            && arrival < travel + 0.55
            && r.face.dot(dir) > if pressured { 0.45 } else { -0.1 }
            && r.balance > 0.5;
        if ready
            && (long
                || self
                    .field
                    .lane(p, plan.target, i / self.field.n, &self.players)
                    > 1.)
        {
            return Some(plan);
        }
        // Look for the intermediate runner instead. Let normal carrying
        // continue if all we have is a square ball or a blind clearance.
        if !pressured && self.tick.saturating_sub(self.since) < HZ {
            return None;
        }
        let short = self.tempo_plan(
            i,
            p,
            Plan {
                kind: "pass",
                ..plan
            },
        );
        (short.kind == "pass"
            && (short.target - p).dot(self.field.dir(i / self.field.n)) > 4.
            && (short.target - p).dot(r.face) > 0.)
            .then_some(short)
    }

    pub(super) fn tempo_plan(&self, i: usize, p: V, plan: Plan) -> Plan {
        let f = self.field;
        if !self.open_play(i)
            || !matches!(plan.kind, "pass" | "long" | "shot")
            || plan.receiver.is_some_and(|j| j.is_multiple_of(f.n))
            || (plan.kind == "shot" && self.shooting_window(i, p, plan.target))
        {
            return plan;
        }
        let team = i / f.n;
        let d = f.dir(team);
        let illegal = f.offside(team, p, &self.players);
        let wide = self.styles[team] == Style::Wide;
        let nearest = self.closest(i);
        let choice = self
            .tune_tempo()
            .then(|| choice::Possession::new(self, i, p, nearest));
        let option = f
            .ids(team)
            .skip(1)
            .filter(|&j| j != i && self.tick >= self.recovery[j] && illegal & (1 << j) == 0)
            .filter(|&j| !self.drives.get(j).is_some_and(active::Drive::down))
            .filter_map(|j| {
                let target = f.clamp(lead(self.players[j], p));
                let gap = target - p;
                let dist = gap.length();
                // A clear diagonal to the opposite side is worth looking
                // beyond the usual short outlet radius.
                let range = if self.realism_pass && choice.is_some() && target.x * p.x < 0. {
                    26.
                } else {
                    22.
                };
                if !(3.5..range).contains(&dist) {
                    return None;
                }
                let lane = f.lane(p, target, team, &self.players);
                // A marked receiver must turn toward the pass while the
                // opponent only needs to get a foot in its path.
                let space = f
                    .ids(1 - team)
                    .map(|k| {
                        let q = self.players[k];
                        (q.pos + q.vel * 0.32).distance(target)
                    })
                    .fold(7., f32::min);
                if space < 1.8 || lane < 0.26 {
                    return None;
                }
                let forward = gap.dot(d);
                let bias = if let Some(ref timing) = choice {
                    let value = timing.outlet(j, gap, forward, space, lane)?;
                    if self.realism_pass {
                        value + timing.transfer(self, j, p, target, lane)?
                    } else {
                        value
                    }
                } else {
                    0.
                };
                let touchline = (target.x.abs() + 3.5 - f.x).max(0.);
                let diagonal = wide && target.x.abs() > f.x * 0.42 && forward > 1.;
                // A long diagonal has more time to be intercepted. When
                // two receivers are open, prefer a short, supported outlet.
                let risk = if self.composure {
                    (dist - 7.).max(0.) * 0.92 + (3.5 - space).max(0.) * 2.1
                } else {
                    0.
                };
                let score = lane.min(3.) * 2.1 + space * 0.72 + forward * 0.34
                    - dist * 0.28
                    - (dist - 13.).max(0.) * 0.5
                    + if diagonal { 2.8 } else { 0. }
                    - touchline * 1.2;
                Some((
                    score + bias - risk,
                    Plan {
                        kind: "pass",
                        receiver: Some(j),
                        target,
                    },
                ))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((score, pass)) = option
            && (score > 0. || nearest < 2.2)
        {
            return pass;
        }
        if choice.is_some() {
            // A rejected shot or screened pass must not become safe merely
            // because the carrier has held the ball for four seconds.
            if plan.kind == "long" && nearest < 1.75 && p.dot(d) < 0. {
                return plan;
            }
        } else if nearest < 1.75 && plan.kind != "shot" || self.tick - self.since > 4 * HZ {
            return plan;
        }
        Plan {
            kind: "carry",
            receiver: None,
            target: f.clamp(p + d * 3.),
        }
    }

    /// Recheck the same receiver at foot contact. Account for the lateral
    /// speed the finite-mass boot cannot cancel. Do not retarget another
    /// runner or redirect a free ball after the strike.
    pub(super) fn release_target(&self, i: usize, p: V, mut plan: Plan) -> Plan {
        let Some(j) = plan.receiver else { return plan };
        if !self.open_play(i) || plan.kind != "pass" || j.is_multiple_of(self.field.n) {
            return plan;
        }
        let target = self.field.clamp(lead(self.players[j], p));
        let delta = target - p;
        let way = delta.normalize_or_zero();
        let lateral = flat(self.sight.1) - way * self.sight.1.dot(way);
        let residual = lateral - lateral.clamp_length_max(2.2) * 0.68;
        let travel = delta.length() / (6. + 0.55 * delta.length()).clamp(7., 18.);
        // The contact-aware swing now accounts for the incoming velocity
        // itself. Only anticipate the residual beyond its limited adjustment.
        let correction = if self.realism_pass && self.tune_tempo() {
            0.20
        } else {
            1.
        };
        let aim = target - residual.clamp_length_max(1.75) * travel * correction;
        plan.target += (aim - plan.target).clamp_length_max(2.6);
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Match {
        let mut m = Match::new(Options {
            calibrated: true,
            size: 11,
            ..Options::default()
        });
        let d = m.field.dir(0);
        m.tick = 120;
        m.owner = Some(1);
        for (i, r) in m.players.iter_mut().enumerate() {
            *r = if i < 11 {
                Runner::new(-d * 35., d, 0)
            } else {
                Runner::new(d * 44. + V::X * 20., -d, 0)
            };
        }
        m.players[1].pos = V::ZERO;
        m.players[11].pos = d * m.field.z;
        m
    }

    fn pass(target: V) -> Plan {
        Plan {
            kind: "pass",
            receiver: Some(2),
            target,
        }
    }

    #[test]
    fn presser_approach_advances_decision_but_not_one_two() {
        let mut m = setup();
        m.players[12].pos = V::X * 4.;
        m.players[12].vel = -V::X * 5.;
        assert_eq!(m.patience(1, V::ZERO, false), 180);
        assert_eq!(m.patience(1, V::ZERO, true), 24);
        m.players[12].vel = V::X * 5.;
        assert_eq!(m.patience(1, V::ZERO, false), 324);
    }

    #[test]
    fn teammate_behind_defender_loses_to_open_square_pass() {
        let mut m = setup();
        let d = m.field.dir(0);
        m.players[2].pos = d * 10.;
        m.players[3].pos = V::X * 9.;
        let original = pass(m.players[2].pos);
        assert_eq!(m.tempo_plan(1, V::ZERO, original).receiver, Some(2));
        m.players[12].pos = d * 5.;
        let result = m.tempo_plan(1, V::ZERO, original);
        assert_eq!(result.receiver, Some(3));
        assert_eq!(result.target, m.players[3].pos);
    }

    #[test]
    fn no_pass_to_offside_or_recovering_teammate() {
        let mut m = setup();
        let d = m.field.dir(0);
        m.players[2].pos = d * 10.;
        m.players[3].pos = V::X * 9.;
        for r in &mut m.players[12..] {
            r.pos = d * 8. + V::X * 20.;
        }
        let original = pass(m.players[2].pos);
        assert_eq!(m.tempo_plan(1, V::ZERO, original).receiver, Some(3));
        m.recovery[3] = m.tick + 12;
        let plan = m.tempo_plan(1, V::ZERO, original);
        assert_eq!((plan.kind, plan.receiver), ("carry", None));
    }

    #[test]
    fn long_effort_depends_on_keeper_position_and_visible_lane() {
        let mut m = setup();
        let d = m.field.dir(0);
        let goal = d * m.field.z;
        let p = goal - d * 24.;
        m.players[1].pos = p;
        m.players[2].pos = p + V::X * 9.;
        let shot = Plan {
            kind: "shot",
            receiver: None,
            target: goal,
        };
        assert_eq!(m.tempo_plan(1, p, shot).kind, "pass");
        m.players[11].pos = goal - d * 12.;
        assert_eq!(m.tempo_plan(1, p, shot).kind, "shot");
        m.players[12].pos = p + d * 4.;
        assert_eq!(m.tempo_plan(1, p, shot).kind, "pass");
    }

    #[test]
    fn balance_and_facing_affect_shooting_range() {
        let mut m = setup();
        let d = m.field.dir(0);
        let goal = d * m.field.z;
        let p = goal - d * 17.;
        assert!(m.shooting_window(1, p, goal));
        m.players[1].balance = 0.1;
        assert!(!m.shooting_window(1, p, goal));
        m.players[1].balance = 1.;
        m.players[1].face = -d;
        assert!(!m.shooting_window(1, p, goal));
        assert!(m.shooting_window(1, goal - d * 4., goal));
    }

    #[test]
    fn switch_of_ends_preserves_pass_choice() {
        let mut m = setup();
        let d = m.field.dir(0);
        m.players[2].pos = d * 10.;
        m.players[2].vel = d * 3.;
        m.players[3].pos = V::X * 9.;
        let plan = m.tempo_plan(1, V::ZERO, pass(m.players[2].pos));
        m.field.half = 1;
        for r in &mut m.players {
            r.pos = -r.pos;
            r.vel = -r.vel;
            r.face = -r.face;
        }
        let mirrored = m.tempo_plan(1, V::ZERO, pass(m.players[2].pos));
        assert_eq!(plan.receiver, mirrored.receiver);
        assert_eq!(plan.target, -mirrored.target);
    }

    #[test]
    fn recheck_at_strike_leads_runner_with_bounded_aim_shift() {
        let mut m = setup();
        let d = m.field.dir(0);
        let original = pass(d * 12.);
        m.players[2].pos = original.target;
        m.players[2].vel = V::X * 5.;
        let led = m.release_target(1, V::ZERO, original);
        assert!(led.target.x > 1. && led.target.x <= 2.4);
        m.players[2].pos += V::X * 6.;
        let fixed = m.release_target(1, V::ZERO, original);
        assert!((fixed.target.distance(original.target) - 2.6).abs() < 1e-5);
        assert_eq!(fixed.receiver, original.receiver);
    }

    #[test]
    fn aim_offsets_residual_transverse_motion_only() {
        let mut m = setup();
        let d = m.field.dir(0);
        let original = pass(d * 10.);
        m.players[2].pos = original.target;
        m.sight.1 = d * 4. + UP;
        assert_eq!(
            m.release_target(1, V::ZERO, original).target,
            original.target
        );
        m.sight.1 += V::X * 3.;
        let corrected = m.release_target(1, V::ZERO, original);
        assert!(corrected.target.x < 0.);
        assert_eq!(corrected.target.z, original.target.z);
        assert_eq!(corrected.target.y, 0.);
    }

    #[test]
    fn old_modes_pilots_restarts_and_keeper_keep_the_original_plan() {
        let mut m = setup();
        let original = pass(V::X * 12.);
        m.players[2].pos = V::X * 9.;
        let untouched = |m: &Match, i| {
            assert_eq!(m.tempo_plan(i, V::ZERO, original).target, original.target);
            assert_eq!(
                m.release_target(i, V::ZERO, original).target,
                original.target
            );
        };
        assert_ne!(m.tempo_plan(1, V::ZERO, original).target, original.target);
        untouched(&m, 0);
        m.held = true;
        untouched(&m, 1);
        m.held = false;
        m.pilot[1] = Some(Command {
            act: Act::Pass,
            ..Command::default()
        });
        untouched(&m, 1);
        m.pilot[1] = None;
        m.dead = Some(Restart::new("throw", 0, V::ZERO));
        untouched(&m, 1);
        m.dead = None;
        m.calibrated = false;
        untouched(&m, 1);
    }

    #[test]
    fn cross_through_and_combination_targets_stay_intentional() {
        let m = setup();
        for kind in ["cross", "cutback", "through", "one_two", "knock"] {
            let plan = Plan {
                kind,
                ..pass(V::X * 12.)
            };
            let chosen = m.tempo_plan(1, V::ZERO, plan);
            assert_eq!((chosen.kind, chosen.receiver), (kind, plan.receiver));
            assert_eq!(m.release_target(1, V::ZERO, chosen).target, plan.target);
        }
    }
}
