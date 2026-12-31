//! Reach-limited decisions for the built-in keeper. This only supplies
//! movement targets. Glove motion and contact still run at the physics rate.
use super::*;

/// Distance covered along the intercept line, including time spent braking
/// when already moving away. There is no ground acceleration after takeoff.
fn reachable(r: Runner, target: V, time: f32, airborne: f32, pace: f32, fit: f32) -> bool {
    let offset = target - r.pos;
    let along = offset.normalize_or_zero();
    let initial = r.vel.dot(along);
    let acceleration = 10.5 * fit * (0.55 + 0.45 * r.balance);
    let travel = (time - 0.12).max(0.);
    let push = (travel - airborne).max(0.);
    let build = push.min(((pace * fit - initial) / acceleration).max(0.));
    let distance = initial * time + acceleration * build * (travel - 0.5 * build);
    // Sideways drift also consumes the available push, even if the target
    // is directly underneath the keeper at the beginning of the approach.
    let drift = (r.vel - along * initial).length() * time;
    let budget = acceleration * push * (travel - 0.5 * push);
    offset.length() <= distance + 0.34
        && (offset.length() - initial * time).hypot(drift) <= budget + 0.34
}

/// Intersect the shooting-angle bisector with the keeper's depth. Aiming
/// at a fixed fraction of the ball's x overprotects the near post.
fn angle(ball: V, depth: f32, step: f32) -> f32 {
    let left = (ball.x + 3.66).hypot(depth);
    let right = (ball.x - 3.66).hypot(depth);
    let line = 3.66 * (left - right) / (left + right);
    (line + (ball.x - line) * (step / depth.max(0.1)).clamp(0., 1.)).clamp(-3.12, 3.12)
}

impl Match {
    /// A high claim needs a clear runway, not just sufficient scalar pace.
    /// Check both teams at the time the keeper crosses each player's path.
    pub(in super::super) fn claim_window(&self, i: usize, at: V, time: f32) -> bool {
        let f = self.field;
        let d = f.dir(i / f.n);
        let r = self.players[i];
        let depth = f.z + at.dot(d);
        let base = at - d * 0.27;
        let bold = self.aerial(i / f.n, aerial::contest::BOLD);
        let (far, wide) = if bold { (10., 9.) } else { (7.5, 6.7) };
        if !(0.72..=far).contains(&depth)
            || at.x.abs() > wide
            || !self.handles(i / f.n, at)
            || !reachable(
                r,
                base,
                time,
                34. * DT,
                5.8 * self.skills[i].pace,
                self.data.fitness[i].capacity(),
            )
        {
            return false;
        }
        let path = base - r.pos;
        if path.length() < 1.1 {
            return true;
        }
        // Keep the entire route clear. Only the last contest at the
        // destination is worth taking against a near-post inswinger.
        let defend_post =
            self.curls_toward_goal(self.sight.1, d) && depth <= 6.6 && at.x.abs() <= 4.3;
        for (j, other) in self.players.iter().enumerate() {
            if j == i || f.gone(j) {
                continue;
            }
            let fraction = ((other.pos - r.pos).dot(path) / path.length_squared()).clamp(0., 1.);
            let on_way = other.pos + other.vel * (time * fraction).min(0.38);
            if fraction > 0.05 && fraction < 0.93 && on_way.distance(r.pos + path * fraction) < 0.58
            {
                return false;
            }
            // Avoid an exposed wide leap into a striker already under the
            // ball. Close to goal a contested punch can still be necessary.
            if j / f.n != i / f.n
                && !bold
                && !defend_post
                && (depth > 5. || at.x.abs() > 4.)
                && (other.pos + other.vel * time.min(0.32)).distance(at) < 0.95
            {
                return false;
            }
        }
        true
    }

    fn sweep_target(&self, i: usize, p: V, v: V) -> Option<V> {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let r = self.players[i];
        if self.tick < self.keepers[team].recover
            || self.jump[i].is_some()
            || self.fed == Some(team)
            || r.balance < 0.55
            || p.y > 0.5
            || v.y > 1.
            || r.pos.distance(flat(p)) > 12. + flat(v).length() * 1.4
        {
            return None;
        }
        // Test the earliest reachable ground intercept. The opponent must
        // lose the race to this point, not merely to the current ball.
        for step in 1..=14 {
            let time = step as f32 * 0.1;
            let at = roll(flat(p), v, time);
            let depth = f.z + at.dot(d);
            if depth < 0. {
                return None;
            }
            if depth > f.area() * 0.77 || at.x.abs() > 7.5 {
                continue;
            }
            let target = at - d * 0.32;
            if !reachable(
                r,
                target,
                time,
                0.,
                OUT * self.skills[i].pace,
                self.data.fitness[i].capacity(),
            ) {
                continue;
            }
            let margin = if self.roles[i] == "sweep" { 0.09 } else { 0.20 };
            let arrival = |j: usize| {
                let runner = self.players[j];
                let lead = runner.vel * time.min(0.24);
                let pace = 7.35 * self.skills[j].pace * self.data.fitness[j].capacity();
                ((runner.pos + lead).distance(at) - 0.55).max(0.) / pace
            };
            let foe = f
                .ids(1 - team)
                .filter(|&j| self.tick >= self.recovery[j])
                .map(arrival)
                .fold(f32::INFINITY, f32::min);
            if foe <= time + margin || (foe > 2.6 && r.pos.distance(at) > 2.8) {
                return None;
            }
            if f.ids(team)
                .skip(1)
                .any(|j| self.tick >= self.recovery[j] && arrival(j) < time + 0.08)
            {
                return None;
            }
            return Some(target);
        }
        None
    }

    pub(super) fn guard_goal(&self, i: usize, p: V, v: V) -> (&'static str, V) {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let r = self.players[i];
        let depth = f.z + p.dot(d);
        let here = f.z + r.pos.dot(d);
        let carrier = self.owner.or(self.trial.map(|t| t.0));
        let mut step = self.post(team, p);
        if carrier.is_some_and(|j| j / f.n != team)
            && p.x.abs() > 10.
            && depth < 24.
            && self.aerial(team, aerial::contest::BOLD)
        {
            // Wait for the cross well off the line, open to a direct ball.
            step = step.max(3.2);
        }
        let mut x = angle(p, depth, step);
        if self.held || self.routine.is_some() || carrier.is_some_and(|j| j / f.n == team) {
            return ("keeper", d * (step - f.z) + V::X * x);
        }
        let toward = -v.dot(d);
        let free = carrier.is_none();
        // Cover the goal first on a shot. Never race it toward the line or
        // drift further forward while a chip is sailing overhead.
        if free && toward > 3. && (p.x + v.x * depth / toward).abs() < 5.2 && depth < 30. {
            if depth > here && p.y <= 2.4 {
                step = here.clamp(0.55, 4.);
            } else {
                step = 0.65;
            }
            let t = ((depth - step - 0.44) / toward).clamp(0., 0.62);
            x = (p.x + v.x * t).clamp(-3.45, 3.45);
        } else if free && self.high_ball.is_some_and(|c| c.player == i) {
            // The accepted claim controls steering once its read delay ends.
            return ("keeper", r.pos);
        } else if free && let Some(at) = self.sweep_target(i, p, v) {
            return ("sweep", at);
        } else if (1.2..19.).contains(&depth)
            && p.x.abs() < depth * 0.75
            && r.balance > 0.55
            && self.tick >= self.keepers[team].recover
            && p.y < 0.65
            && (carrier.is_some()
                || self.last / f.n != team && self.players[self.last].pos.distance(flat(p)) < 2.5)
        {
            let line = (flat(p) + d * f.z).normalize_or(d);
            let covered = f.ids(team).skip(1).any(|j| {
                let gap = flat(p) - self.players[j].pos;
                let along = gap.dot(line);
                along > 0. && along < depth && (gap - line * along).length() < 2.2
            });
            if !covered {
                // Stay between the posts until a close-range block. Do not
                // follow the carrier sideways out of the goal mouth.
                step = (depth * 0.28).clamp(1.10, 4.25);
                x = angle(p, depth, step);
                if r.pos.distance(flat(p)) < 2.3 && depth > here && self.handles(team, p) {
                    return ("charge", flat(p) - d * 0.4);
                }
                return ("charge", d * (step - f.z) + V::X * x);
            }
        }
        ("keeper", d * (step - f.z) + V::X * x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn match_at(size: usize) -> Match {
        let mut m = Match::new(Options {
            size,
            match_tuning: true,
            ..Options::default()
        });
        m.tick = 600;
        m.last = 2;
        for j in 0..2 * size {
            m.players[j] = Runner::new(V::X * (12. + j as f32 * 0.2), m.field.dir(j / size), 0);
        }
        m.players[size] = Runner::new(at(&m, 1.3), m.field.dir(1), 0);
        m
    }

    fn at(m: &Match, depth: f32) -> V {
        m.field.dir(1) * (depth - m.field.z)
    }

    #[test]
    fn angle_splits_the_two_posts_and_mirrors_at_half_time() {
        let mut m = match_at(11);
        let p = at(&m, 15.) + V::X * 9.;
        m.owner = Some(15);
        let (role, point) = m.outing(11, p, V::ZERO).unwrap();
        assert_eq!(role, "keeper");
        assert!((0.5..2.).contains(&point.x));
        let rays = [-3.66, 3.66].map(|x| (at(&m, 0.) + V::X * x - p).normalize());
        let axis = (point - p).normalize();
        assert!((axis.dot(rays[0]) - axis.dot(rays[1])).abs() < 0.0001);
        m.field.half = 1;
        let mirrored = m.outing(11, -p, V::ZERO).unwrap().1;
        assert!(mirrored.distance(-point) < 1e-5);
    }

    #[test]
    fn a_high_line_keeps_the_keeper_in_recovery_range() {
        for size in [7, 11] {
            let m = match_at(size);
            let depth = m.post(1, at(&m, m.field.z * 2.));
            assert!(depth > 2. && depth < m.field.area() * 0.4);
        }
    }

    #[test]
    fn a_covered_striker_does_not_draw_the_keeper_from_goal() {
        let mut m = match_at(11);
        let p = at(&m, 14.);
        m.owner = Some(2);
        m.players[2].pos = p;
        let (role, point) = m.outing(11, p, V::ZERO).unwrap();
        assert_eq!(role, "charge");
        let depth = m.field.z + point.dot(m.field.dir(1));
        assert!((3.0..4.3).contains(&depth));
        m.players[13].pos = at(&m, 7.);
        assert_eq!(m.outing(11, p, V::ZERO).unwrap().0, "keeper");
        assert_eq!(m.outing(11, p + V::X * 14., V::ZERO).unwrap().0, "keeper");
    }

    #[test]
    fn a_sweep_needs_a_clear_advantage_over_both_teams() {
        let mut m = match_at(11);
        let p = at(&m, 5.) + UP * R;
        m.players[2].pos = at(&m, 18.);
        assert_eq!(m.outing(11, p, V::ZERO).unwrap().0, "sweep");
        m.players[2].pos = at(&m, 7.);
        // The last attacker is still within a running touch. Narrow the
        // angle close to goal rather than sprinting out to the loose ball.
        let (role, spot) = m.outing(11, p, V::ZERO).unwrap();
        assert_eq!(role, "charge");
        assert!(spot.distance(at(&m, 0.)) < 2.);
        m.last = 13;
        assert_eq!(m.outing(11, p, V::ZERO).unwrap().0, "keeper");
        m.players[2].pos = at(&m, 18.);
        m.players[13].pos = at(&m, 6.);
        assert_eq!(m.outing(11, p, V::ZERO).unwrap().0, "keeper");
    }

    #[test]
    fn recovery_and_a_backpass_disable_hand_interceptions() {
        let mut m = match_at(7);
        let p = at(&m, 5.) + UP * R;
        m.players[2].pos = at(&m, 18.);
        assert!(m.sweep_target(7, p, V::ZERO).is_some());
        m.keepers[1].recover = m.tick + 15;
        assert!(m.sweep_target(7, p, V::ZERO).is_none());
        m.keepers[1].recover = 0;
        m.fed = Some(1);
        assert!(m.sweep_target(7, p, V::ZERO).is_none());
        assert!(!m.claim_window(7, flat(p), 1.5));
    }

    #[test]
    fn a_chip_behind_a_charge_triggers_retreat_not_another_sweep() {
        let mut m = match_at(11);
        let d = m.field.dir(1);
        m.players[11].pos = at(&m, 6.);
        m.roles[11] = "charge";
        let (role, point) = m.outing(11, at(&m, 4.) + UP * 3., -d * 8.).unwrap();
        assert_eq!(role, "keeper");
        assert!(m.field.z + point.dot(d) < 1.);
    }

    #[test]
    fn a_cross_requires_room_to_brake_before_launch() {
        let mut m = match_at(11);
        let p = at(&m, 3.);
        assert!(m.claim_window(11, p, 0.78));
        m.players[11].vel = V::X * 5.5;
        assert!(!m.claim_window(11, p, 0.78));
        m.players[11].vel = V::ZERO;
        assert!(!m.claim_window(11, p, 0.42));
    }

    #[test]
    fn either_side_can_block_the_runway() {
        for j in [2, 16] {
            let mut m = match_at(11);
            let p = at(&m, 5.);
            assert!(m.claim_window(11, p, 1.28));
            m.players[j].pos = at(&m, 3.);
            assert!(!m.claim_window(11, p, 1.28));
        }
    }

    #[test]
    fn high_claim_plan_refuses_a_blocked_delivery_without_touching_the_ball() {
        for blocked in [false, true] {
            let mut m = match_at(11);
            let at = at(&m, 5.);
            let p = at + V::X * 18. + UP * R;
            let v = setpiece::launch(p, at + UP * 2.32, 1.35, V::ZERO);
            if blocked {
                m.players[13].pos = m.players[11].pos + m.field.dir(1) * 1.8;
            }
            m.since = m.tick - 1;
            m.crossing = Some(1.);
            m.read_high_ball(p, v);
            assert_eq!(m.high_ball.is_some(), !blocked);
            assert!(m.data.contacts.is_empty() && m.owner.is_none());
        }
    }

    #[test]
    fn one_keeper_stays_on_the_line_and_another_comes_further_out() {
        use aerial::contest::{BOLD, LINE};
        let claim = |bits: u16, depth: f32| {
            let mut m = match_at(11);
            // Red's own setting; blue's must not matter.
            m.aerial_ai = [LINE | BOLD, bits];
            m.players[11].pos = at(&m, 3.2);
            let at = at(&m, depth);
            let p = at + V::X * 18. + UP * R;
            let v = setpiece::launch(p, at + UP * 2.32, 1.5, V::ZERO);
            m.since = m.tick - 1;
            m.crossing = Some(1.);
            m.read_high_ball(p, v);
            assert!(m.data.contacts.is_empty() && m.owner.is_none());
            m.high_ball.is_some()
        };
        assert_eq!([0, LINE, BOLD].map(|b| claim(b, 5.)), [true, false, true]);
        assert_eq!([0, LINE, BOLD].map(|b| claim(b, 8.5)), [false, false, true]);
    }

    #[test]
    fn an_inswinger_warrants_a_contest_at_the_post_but_never_a_blocked_runway() {
        for side in [-1., 1.] {
            let mut m = match_at(11);
            let d = m.field.dir(1);
            let arrival = at(&m, 5.6) + V::X * side * 2.;
            m.players[2].pos = arrival;
            m.sight.1 = -V::X * side * 16.;
            m.spin = UP * 32. * m.sight.1.cross(-d).y.signum();
            assert!(!m.claim_window(11, arrival, 1.6));
            m.composure = true;
            assert!(m.claim_window(11, arrival, 1.6));
            m.spin = -m.spin;
            assert!(!m.claim_window(11, arrival, 1.6));
            m.spin = -m.spin;
            m.players[15].pos = m.players[11].pos.lerp(arrival, 0.5);
            assert!(!m.claim_window(11, arrival, 1.6));
        }
    }

    #[test]
    fn a_lower_inswinger_can_be_intercepted_without_overriding_manual_timing() {
        let mut m = match_at(11);
        let d = m.field.dir(1);
        let p = at(&m, 1.7) + V::X * 5.2 + UP;
        let v = -V::X * 9. + UP * 4.45;
        m.since = m.tick - 1;
        m.crossing = Some(1.);
        m.sight = (p, v);
        m.spin = UP * 32. * v.cross(-d).y.signum();
        m.read_high_ball(p, v);
        assert!(m.high_ball.is_none());
        m.composure = true;
        m.read_high_ball(p, v);
        let claim = m.high_ball.unwrap();
        assert!((claim.ball.y - 1.86).abs() < 0.01);
        assert!(m.owner.is_none() && m.data.contacts.is_empty());
        m.pilot[11] = Some(Command::default());
        m.read_high_ball(p, v);
        assert!(m.high_ball.is_none());
    }

    #[test]
    fn pilots_and_outfielders_do_not_receive_ai_keeper_orders() {
        let mut m = match_at(11);
        let ball = at(&m, 8.);
        assert!(m.outing(13, ball, V::ZERO).is_none());
        m.pilot[11] = Some(Command::default());
        assert!(m.outing(11, ball, V::ZERO).is_none());
    }
}
