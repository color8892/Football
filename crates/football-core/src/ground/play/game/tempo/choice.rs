//! AI choices at the end of a controlled touch. Retain the selected receiver
//! throughout the swing. The slower build-up applies only to ordinary outlets.
use super::*;

impl Match {
    pub(in super::super) fn tune_tempo(&self) -> bool {
        self.match_tuning && !self.header_drill && self.routine.is_none()
    }

    pub(super) fn scan_time(&self, i: usize, wait: u32, closing: bool) -> u32 {
        let team = i / self.field.n;
        let r = self.players[i];
        let gap = self.closest(i);
        // A tackle, an open counter and space on the attacking flank are
        // brief windows. Keep their priority over a midfield look around.
        if gap < 1. {
            return wait.min(72);
        }
        if self.breaking(team) {
            return wait.min(if closing { 84 } else { 132 });
        }
        if self.field.flank(team, r.pos).is_some()
            && self.field.z - r.pos.dot(self.field.dir(team)) < 21.
        {
            return wait.min(84);
        }
        if self.realism_pass
            && !closing
            && self.roles[i] == "shield"
            && self.field.z - r.pos.dot(self.field.dir(team)) > 21.
        {
            // A marker already behind a set body can be held off until
            // a forward lane opens. An approaching challenge cancels this.
            return wait + HZ;
        }
        if self.realism_pass && wait >= 180 {
            // Keep advancing until a defender can engage. Re-evaluate on
            // every touch so this budget shrinks as soon as the press moves.
            if closing && gap < 2.5 {
                return wait.min(300);
            }
            let speed = r.vel.dot(self.field.dir(team)).max(0.);
            let space = (gap - 1.8).clamp(0., 5.);
            let advancing = (space * speed * 24.).min(210.) as u32;
            let scan = (space * 50.).min(105.) as u32;
            return wait + advancing + scan;
        }
        if wait < 180 {
            return if wait == 66 { HZ } else { wait };
        }
        if closing {
            return wait.min(216);
        }
        // Advancing into open space is useful. A stationary player shouldn't
        // wait just to run down a timer, especially near the touchline.
        let pace = r.vel.dot(self.field.dir(team));
        let extra = if pace > 1. && gap > 3. { 108 } else { 48 };
        wait + extra
    }

    pub(super) fn can_finish(&self, i: usize, p: V, aim: V) -> bool {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let goal = d * f.z;
        let depth = (goal - p).dot(d);
        let dist = p.distance(goal);
        let line = aim - p;
        let way = line.normalize_or(d);
        let r = self.players[i];
        // Use the angle subtended by both posts, not distance alone. A
        // four-metre shot along the byline offers very little visible net.
        let aperture = (7.32 * depth).atan2(dist * dist - 3.66_f32.powi(2));
        if depth <= 0. || aperture < 0.23 {
            return false;
        }
        for j in f.ids(1 - team).filter(|&j| !j.is_multiple_of(f.n)) {
            let q = self.players[j];
            let gap = q.pos - p;
            let arrival = (gap.dot(way) / 24.).clamp(0., 0.30);
            let projected = gap + q.vel * arrival;
            if (0.05..line.length()).contains(&projected.dot(way))
                && projected.dot(side(way)).abs() < 0.57
            {
                return false;
            }
        }
        if dist < 6. && aperture > 0.65 {
            return true;
        }
        let facing = r.face.dot(way);
        if facing < -0.12 || r.balance < 0.45 {
            return false;
        }
        let keeper = self.players[(1 - team) * f.n];
        let open_net = keeper.pos.distance(goal) > 9. && keeper.pos.distance(p) > 3.;
        let space = self.closest(i);
        let range = 12. + 3.5 * facing + 3. * (r.balance - 0.6) - 1.6 * (2. - space).max(0.);
        let width = (0.40 - 0.07 * facing).max(0.30);
        (open_net && dist < 26.) || (dist < range && aperture > width)
    }
}

pub(super) struct Possession {
    source: Option<usize>,
    age: u32,
    facing: V,
    pressed: bool,
    breaking: bool,
    // Net depth gained since receiving, not the distance run in circles.
    gain: Option<f32>,
    protected: bool,
}

impl Possession {
    /// Extra value of a pass after the receiver has moved and the opponent
    /// has had time to turn. A late tackle behind the ball should not count
    /// as coverage of the entire passing lane.
    pub(super) fn transfer(&self, m: &Match, j: usize, p: V, target: V, lane: f32) -> Option<f32> {
        let team = j / m.field.n;
        let gap = target - p;
        let distance = gap.length();
        let dir = gap.normalize_or_zero();
        let progress = gap.dot(m.field.dir(team));
        let diagonal = p.x * target.x < 0. && gap.x.abs() > 12. && progress > -4.;
        let run = progress > 7. && m.players[j].vel.dot(dir) > 1.5;
        let facing = self.facing.dot(dir);
        let returning = self.source == Some(j) && progress < 4.;
        let urgent = self.pressed || self.breaking;
        if let Some(gain) = self.gain {
            let opening = run && facing > 0.4 && lane > 1.2;
            // A third player offering an unobstructed angle can get the
            // ball before the carrier has to turn into the approaching press.
            let support = !returning
                && self.age >= 2 * HZ
                && distance < 12.
                && lane > 1.6
                && facing > -0.1
                && progress > -1.;
            if !self.breaking && !opening && !support && (!self.pressed || self.protected) {
                // Make the nearest defender commit before recycling. Release
                // the ball sooner after carrying it past the first line.
                if (returning && gain + progress < 9. && self.age < 6 * HZ)
                    || (progress < 5. && !diagonal && gain < 10. && self.age < 6 * HZ)
                    || (self.protected && gain < 7. && self.age < 4 * HZ)
                {
                    return None;
                }
            }
        }
        if !urgent && !run {
            // Give a third player time to appear instead of bouncing the
            // first touch back to its sender or playing blind across goal.
            if (returning && self.age < 3 * HZ)
                || (self.age < 2 * HZ && !diagonal && progress < 6.)
                || (facing < -0.25 && self.age < 3 * HZ)
            {
                return None;
            }
        }
        // A runner accelerating through a gap has an advantage over a
        // defender coming across. A blind return requires more separation.
        let required = if urgent { 0.45 } else { 0.85 }
            + if distance > 15. { 0.40 } else { 0. }
            + if facing < -0.25 { 0.35 } else { 0. };
        if lane < required && !(self.breaking && run) {
            return None;
        }
        let speed = (6. + 0.55 * distance).min(18.) * 0.81;
        let mut margin = 5_f32;
        for k in m.field.ids(1 - team) {
            let opponent = m.players[k];
            let offset = opponent.pos - p;
            let along = offset.dot(dir);
            if along < 0.5 || along > distance + 4. {
                continue;
            }
            let at = along.min(distance);
            let time = at / speed + 0.08;
            let intercept = offset + opponent.vel * time.min(0.48);
            let on_lane = dir * intercept.dot(dir).clamp(0., distance);
            let miss = intercept.distance(on_lane) - 2.5 * (time - 0.25).max(0.);
            margin = margin.min(miss);
        }
        if margin < (if urgent { 0.20 } else { 0.75 }) {
            return None;
        }
        // A diagonal is useful when it escapes the pressure line. Reward
        // width only when the space on the far side is actually open.
        let switch = if diagonal && margin > 2. && lane > 1.5 {
            2. + (distance - 13.).max(0.) * 0.3
        } else {
            0.
        };
        let breakaway = if self.breaking && run { 4. } else { 0. };
        let blind = (0.15 - facing).max(0.) * 2.;
        let escape = if m.composure && urgent {
            // Prefer a clean pass beyond the first presser to a blind turn
            // or a speculative long ball. Keep a safe retreat available.
            let ahead = progress.clamp(0., 9.) * 0.39;
            let risk = (distance - 13.).max(0.) * 0.44 + (1.5 - margin).max(0.) * 2.;
            ahead
                - risk
                - blind
                - if self.source == Some(j) && !run {
                    3.
                } else {
                    0.
                }
        } else {
            0.
        };
        Some(switch + breakaway + margin.min(3.) - blind + escape)
    }

    pub(super) fn new(m: &Match, i: usize, p: V, nearest: f32) -> Self {
        let team = i / m.field.n;
        let r = m.players[i];
        // Only a direct reception counts. A turnover, deflection or restart
        // must not penalise the former passer as an outlet.
        let source = match m.data.events.as_slice() {
            [.., pass, recv]
                if recv.kind == "receive"
                    && recv.player == Some(i)
                    && recv.tick == m.since
                    && pass.kind == "pass"
                    && pass.target == Some(i)
                    && pass.team == team =>
            {
                pass.player
            }
            _ => None,
        };
        // A defender on the shoulder who is falling behind does not demand
        // the same immediate release as one about to reach the ball.
        let trapped = nearest < 0.88
            || (nearest < 2.2
                && m.field.ids(1 - team).any(|k| {
                    let q = m.players[k];
                    (q.pos - p + (q.vel - r.vel) * 0.23).length_squared() < 0.95 * 0.95
                }))
            || (nearest < 1.7 && p.dot(m.field.dir(team)) < -m.field.z + 16.);
        let d = m.field.dir(team);
        let gain = if m.composure && (-m.field.z + 16. ..m.field.z - 20.).contains(&p.dot(d)) {
            m.data
                .events
                .last()
                .filter(|e| {
                    e.tick == m.since
                        && e.player == Some(i)
                        && matches!(e.kind, "receive" | "intercept")
                })
                .map(|e| (p - V::from_array(e.ball)).dot(d))
        } else {
            None
        };
        let protected = gain.is_some()
            && r.balance > 0.6
            && nearest > 0.62
            && m.field.ids(1 - team).all(|k| {
                let q = m.players[k];
                let gap = q.pos - r.pos;
                let next = gap + (q.vel - r.vel) * 0.27;
                next.length_squared() > 1.6 * 1.6
                    || (gap.dot(r.face) < 0.1 && next.dot(r.face) < 0.2)
            });
        Self {
            gain,
            protected,
            source,
            age: m.tick.saturating_sub(m.since),
            facing: r.face,
            pressed: trapped,
            breaking: m.breaking(team),
        }
    }

    pub(super) fn outlet(
        &self,
        j: usize,
        gap: V,
        forward: f32,
        space: f32,
        lane: f32,
    ) -> Option<f32> {
        let returning = self.source == Some(j);
        let early = self.age < HZ;
        let alignment = self.facing.dot(gap.normalize_or_zero());
        let opens_run = forward > 8. && space >= 3. && lane > 1.1 && alignment > 0.55;
        if !self.pressed && !self.breaking {
            if early && !opens_run {
                return None;
            }
            if returning && forward < 3. && self.age < 2 * HZ {
                return None;
            }
        }
        // Prefer a third player over a repeat back-and-forth. An actual
        // one-two with a runner is handled before this ordinary pass search.
        let repeat = if returning && forward < 3. { 4.8 } else { 0. };
        let turn = (0.25 - alignment).max(0.);
        let advance = if opens_run && self.breaking { 3.0 } else { 0. };
        Some(advance - repeat - turn * 1.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Match {
        let mut m = Match::new(Options {
            match_tuning: true,
            size: 11,
            ..Default::default()
        });
        m.owner = Some(1);
        m.control = Some(0);
        let d = m.field.dir(0);
        for (j, r) in m.players.iter_mut().enumerate() {
            *r = if j < 11 {
                Runner::new(-d * 30., d, 0)
            } else {
                Runner::new(d * 44. + V::X * 22., -d, 0)
            };
        }
        m.players[1].pos = V::ZERO;
        m.players[2].pos = V::X * 9.;
        m.players[11].pos = d * m.field.z;
        m.log("pass", 0, Some(2), Some(1), m.players[2].pos);
        m.tick = 100;
        m.log("receive", 0, Some(1), None, V::ZERO);
        m.since = m.tick;
        m.tick += 72;
        m
    }

    fn outlet() -> Plan {
        Plan {
            kind: "pass",
            receiver: Some(2),
            target: V::X * 9.,
        }
    }

    #[test]
    fn no_instant_square_return_when_there_is_time_to_turn() {
        let mut m = game();
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).kind, "carry");
        m.tick = m.since + 3 * HZ;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(2));
    }

    #[test]
    fn third_runner_beats_repeating_the_same_exchange() {
        let mut m = game();
        m.tick = m.since + HZ;
        m.players[3].pos = -V::X * 10.;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(3));
    }

    #[test]
    fn emergency_outlet_depends_on_the_presser_closing_speed() {
        let mut m = game();
        m.players[12].pos = -V::X * 1.6;
        m.players[12].vel = V::X * 4.;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(2));
        m.players[12].vel = -V::X * 4.;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).kind, "carry");
    }

    #[test]
    fn protected_combinations_and_crosses_keep_their_target() {
        let m = game();
        for kind in ["cross", "through", "cutback", "one_two", "knock"] {
            let answer = m.tempo_plan(1, V::ZERO, Plan { kind, ..outlet() });
            assert_eq!(
                (answer.kind, answer.receiver, answer.target),
                (kind, Some(2), V::X * 9.)
            );
        }
        assert_eq!(m.patience(1, V::ZERO, true), 24);
    }

    #[test]
    fn a_clear_forward_run_can_be_released_early() {
        let mut m = game();
        m.players[3].pos = m.field.dir(0) * 12.;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(3));
    }

    #[test]
    fn build_up_slows_in_open_space_but_accelerates_on_turnover() {
        let mut m = game();
        let d = m.field.dir(0);
        m.players[1].vel = d * 3.;
        assert!(m.patience(1, V::ZERO, false) > 324);
        m.styles[0] = Style::Counter;
        m.won = Some(m.tick - 12);
        assert_eq!(m.patience(1, V::ZERO, false), 132);
        m.players[12].pos = -V::X * 0.72;
        assert!(m.patience(1, V::ZERO, false) <= 72);
    }

    #[test]
    fn a_winger_in_delivery_range_does_not_wait_for_midfield_timing() {
        let mut m = game();
        let p = V::X * 22. + m.field.dir(0) * (m.field.z - 19.);
        m.players[1].pos = p;
        assert_eq!(m.patience(1, p, false), 84);
    }

    #[test]
    fn goal_angle_and_an_interposing_defender_override_short_distance() {
        let mut m = game();
        let d = m.field.dir(0);
        let goal = d * m.field.z;
        let p = goal - d * 4.;
        m.players[1].pos = p;
        assert!(m.shooting_window(1, p, goal));
        assert!(!m.shooting_window(1, goal - d * 0.3 + V::X * 6., goal));
        m.players[12].pos = p + d * 2.4 + V::X * 0.78;
        m.players[12].vel = -V::X * 4.;
        assert!(!m.shooting_window(1, p, goal));
        m.players[12].vel = V::X * 4.;
        assert!(m.shooting_window(1, p, goal));
    }

    #[test]
    fn a_closed_shooting_lane_does_not_reopen_on_a_timeout() {
        let mut m = game();
        let d = m.field.dir(0);
        let goal = d * m.field.z;
        let p = goal - d * 13.;
        m.players[1].pos = p;
        m.players[12].pos = p + d * 3.;
        m.tick += 5 * HZ;
        let shot = Plan {
            kind: "shot",
            target: goal,
            receiver: None,
        };
        assert_eq!(m.tempo_plan(1, p, shot).kind, "carry");
        m.players[3].pos = p + V::X * 8.;
        assert_eq!(m.tempo_plan(1, p, shot).receiver, Some(3));
    }

    #[test]
    fn long_range_needs_an_exposed_keeper_and_a_set_player() {
        let mut m = game();
        let d = m.field.dir(0);
        let goal = d * m.field.z;
        let p = goal - d * 23.;
        m.players[1].pos = p;
        assert!(!m.shooting_window(1, p, goal));
        m.players[11].pos = goal - d * 11.;
        assert!(m.shooting_window(1, p, goal));
        m.players[1].balance = 0.3;
        assert!(!m.shooting_window(1, p, goal));
    }

    #[test]
    fn old_drill_and_pilot_paths_do_not_receive_the_new_hold() {
        let mut m = game();
        m.header_drill = true;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(2));
        m.header_drill = false;
        m.pilot[1] = Some(Command::default());
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(2));
        m.pilot[1] = None;
        m.match_tuning = false;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(2));
    }

    #[test]
    fn a_clean_diagonal_can_escape_to_the_other_flank() {
        let mut m = game();
        m.tick = m.since + 3 * HZ;
        let p = V::X * 12.;
        m.players[1].pos = p;
        m.players[2].pos = -p;
        assert_eq!(m.tempo_plan(1, p, outlet()).kind, "carry");
        m.realism_pass = true;
        assert_eq!(m.tempo_plan(1, p, outlet()).receiver, Some(2));
        m.players[12].pos = V::ZERO;
        assert_eq!(m.tempo_plan(1, p, outlet()).kind, "carry");
    }

    #[test]
    fn moving_screen_reaches_the_lane_before_a_slow_pass() {
        let mut m = game();
        m.realism_pass = true;
        m.tick = m.since + 3 * HZ;
        let d = m.field.dir(0);
        let choice = Possession::new(&m, 1, V::ZERO, 8.);
        let target = d * 15.;
        m.players[12].pos = d * 8. + V::X * 3.;
        m.players[12].vel = -V::X * 4.;
        assert!(choice.transfer(&m, 2, V::ZERO, target, 1.5).is_none());
        m.players[12].vel = V::X * 4.;
        assert!(choice.transfer(&m, 2, V::ZERO, target, 1.5).is_some());
    }

    #[test]
    fn counter_run_and_emergency_pass_can_bypass_settling_time() {
        let mut m = game();
        m.realism_pass = true;
        let d = m.field.dir(0);
        m.players[12].pos = -V::X * 0.8;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(2));
        m.players[12].pos = -V::X * 8.;
        m.styles[0] = Style::Counter;
        m.won = Some(m.tick - 6);
        m.players[3].pos = d * 11.;
        m.players[3].vel = d * 3.;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(3));
    }

    #[test]
    fn attacking_the_open_space_is_interrupted_by_an_approaching_defender() {
        let mut m = game();
        m.realism_pass = true;
        let d = m.field.dir(0);
        m.players[1].vel = d * 3.;
        let carry = m.patience(1, V::ZERO, false);
        assert!(carry > 400);
        m.players[12].pos = d * 4.;
        m.players[12].vel = -d * 4.;
        let approaching = m.patience(1, V::ZERO, false);
        assert!(approaching < carry);
        m.players[12].pos = d * 2.;
        let challenge = m.patience(1, V::ZERO, false);
        assert!(challenge < approaching && challenge <= 300);
        m.players[12].vel = d * 5.;
        assert!(m.patience(1, V::ZERO, false) > challenge);
        m.players[12].pos = d * 0.9;
        assert!(m.patience(1, V::ZERO, false) <= 72);
        assert_eq!(m.patience(1, V::ZERO, true), 24);
    }

    #[test]
    fn ordinary_pass_correction_does_not_double_compensate_the_boot() {
        let mut m = game();
        m.sight.1 = m.field.dir(0) * 3.;
        let p = V::ZERO;
        let old = m.release_target(1, p, outlet());
        m.realism_pass = true;
        let aimed = m.release_target(1, p, outlet());
        assert!(aimed.target.z.abs() < old.target.z.abs() && aimed.target.z != 0.);
        m.pilot[1] = Some(Command::default());
        assert_eq!(m.release_target(1, p, outlet()).target, outlet().target);
        m.pilot[1] = None;
        let cross = Plan {
            kind: "cross",
            ..outlet()
        };
        assert_eq!(m.tempo_plan(1, p, cross).kind, "cross");
        assert_eq!(m.release_target(1, p, cross).target, cross.target);
    }

    fn composed() -> Match {
        let mut m = game();
        m.realism_pass = true;
        m.composure = true;
        m
    }

    #[test]
    fn carrying_forward_instead_of_sideways_earns_an_earlier_recycle() {
        let mut m = composed();
        m.tick = m.since + 4 * HZ;
        let d = m.field.dir(0);
        for (p, expected) in [(V::X * -10., "carry"), (d * 10., "pass")] {
            m.players[1].pos = p;
            m.players[2].pos = p + V::X * 9.;
            assert_eq!(m.tempo_plan(1, p, outlet()).kind, expected);
        }
    }

    #[test]
    fn a_clear_third_man_is_available_before_the_return_pass() {
        let mut m = composed();
        m.tick = m.since + 2 * HZ;
        m.players[3].pos = -V::X * 8.;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(3));
        m.players[12].pos = -V::X * 4.;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).kind, "carry");
    }

    #[test]
    fn pass_back_can_reopen_when_the_defence_stays_deep() {
        let mut m = composed();
        m.tick = m.since + 5 * HZ;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).kind, "carry");
        m.tick += HZ;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(2));
    }

    #[test]
    fn body_between_ball_and_opponent_buys_time_until_second_presser_arrives() {
        let mut m = composed();
        let d = m.field.dir(0);
        m.players[12].pos = -d * 0.8;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).kind, "carry");
        m.players[13].pos = d * 0.8;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(2));
    }

    #[test]
    fn under_pressure_choose_the_third_player_past_the_marker() {
        let mut m = composed();
        let d = m.field.dir(0);
        m.players[12].pos = -V::X * 0.8 + d * 0.14;
        m.players[3].pos = d * 8.;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(3));
        m.players[13].pos = d * 5.;
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(2));
    }

    #[test]
    fn counter_skips_unavailable_runner_and_uses_the_intermediate_outlet() {
        let mut m = composed();
        let d = m.field.dir(0);
        m.styles[0] = Style::Counter;
        m.won = Some(m.tick - 6);
        m.tick += HZ;
        m.players[3].pos = d * 21.;
        m.players[4].pos = d * 8. + V::X * 2.;
        let launch = m.launch(1, V::ZERO).unwrap();
        let runner = launch.receiver.unwrap();
        m.recovery[runner] = m.tick + HZ;
        let safe = m.counter_outlet(1, V::ZERO).unwrap();
        assert_eq!(safe.kind, "pass");
        assert_ne!(safe.receiver, Some(runner));
        assert!(safe.target.dot(d) > 4.);
        m.composure = false;
        assert_eq!(m.counter_outlet(1, V::ZERO).unwrap().target, launch.target);
    }

    #[test]
    fn midfield_scan_does_not_change_manual_or_cross_choices() {
        let mut m = composed();
        let cross = Plan {
            kind: "cross",
            ..outlet()
        };
        assert_eq!(m.tempo_plan(1, V::ZERO, cross).kind, "cross");
        m.pilot[1] = Some(Command::default());
        assert_eq!(m.tempo_plan(1, V::ZERO, outlet()).receiver, Some(2));
    }
}
