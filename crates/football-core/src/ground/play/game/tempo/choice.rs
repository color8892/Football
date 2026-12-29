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
}

impl Possession {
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
        Self {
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
}
