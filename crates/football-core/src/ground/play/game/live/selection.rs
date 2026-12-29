//! Blue's controlled player. All timing is in simulation ticks. Choosing a
//! receiver does not itself issue an order or cancel a planned aerial run.
use super::*;

pub(super) struct Selection {
    current: Option<usize>,
    changed: u32,
    locked_until: u32,
    half: u8,
}

impl Selection {
    pub(super) fn new() -> Self {
        Self {
            current: None,
            changed: 0,
            locked_until: 0,
            half: 0,
        }
    }

    fn select(&mut self, player: usize, tick: u32) -> usize {
        if self.current != Some(player) {
            self.current = Some(player);
            self.changed = tick;
        }
        player
    }

    /// A manual edge skips the current player and holds the replacement for
    /// 0.65 s. Actual possession, a dismissal or a restart break that lock.
    pub(super) fn choose(&mut self, m: &Match, ball: V, velocity: V, manual: bool) -> usize {
        let f = m.field;
        if self.half != f.half || m.tick < self.changed {
            *self = Self::new();
            self.half = f.half;
        }
        let blue = |i: usize| i < f.n && !f.gone(i);
        let ready = |i: usize| {
            i != 0
                && blue(i)
                && m.tick >= m.recovery[i]
                && !m.drives.get(i).is_some_and(active::Drive::down)
        };
        if let Some(i) = m.owner.filter(|&i| blue(i)) {
            self.locked_until = 0;
            return self.select(i, m.tick);
        }
        if let Some(dead) = m.dead {
            self.locked_until = 0;
            if dead.team == 0 && ready(m.last) {
                return self.select(m.last, m.tick);
            }
        }
        let current = self.current.filter(|&i| ready(i));
        if let Some(i) = current
            && !manual
            && m.tick < self.locked_until
        {
            return i;
        }
        self.locked_until = 0;

        // A teammate cushioning the ball takes precedence over a stale pass
        // target. Keep the address of a planned header while the ball is up.
        if !manual && m.owner.is_none() && m.dead.is_none() {
            if let Some((i, _)) = m.trial.filter(|&(i, _)| ready(i)) {
                return self.select(i, m.tick);
            }
            if let Some(i) = m.pending.filter(|&i| ready(i))
                && m.last < f.n
                && m.offside & (1 << i) == 0
            {
                let gap = m.players[i].pos - flat(ball);
                let age = m.tick.saturating_sub(m.since);
                // A long touch runs away from the player by design. For
                // ordinary passes discard stale targets after an overshoot.
                let chasing = m.chase == Some(i) && age < 2 * HZ;
                let approaching = gap.dot(flat(velocity)) > 0. && age < 3 * HZ;
                if m.approach_for(i).is_some() || gap.length() < 1.8 || chasing || approaching {
                    return self.select(i, m.tick);
                }
            }
        }

        // Predict the carrier's line of travel, or the next playable point
        // of a free ball. For high balls use the same spin and drag as AI.
        let at = if let Some(red) = m.owner {
            let runner = m.players[red];
            f.clamp(runner.pos + runner.vel * 0.32 - f.dir(0) * 0.5)
        } else {
            let aerial = if ball.y > 1.8 || velocity.y > 5. {
                setpiece::drop_point(ball, velocity, m.spin, 1.8)
            } else {
                None
            };
            f.clamp(aerial.map_or_else(|| flat(ball + velocity * 0.32), |(p, _)| p))
        };
        let score = |i: usize| {
            let r = m.players[i];
            let fit = m.data.fitness[i].capacity();
            let turn = (at - r.pos).normalize_or_zero();
            let approach = (r.pos + r.vel * 0.22).distance(at);
            let distance = r.pos.distance(at);
            let facing = 0.24 * (1. - r.face.dot(turn));
            let behind = if m.owner.is_some() {
                (r.pos - at).dot(f.dir(0)).clamp(0., 3.) * 0.35
            } else {
                0.
            };
            let offside = if m.owner.is_none() && m.offside & (1 << i) != 0 {
                8.
            } else {
                0.
            };
            (0.65 * approach + 0.35 * distance) / (fit * m.skills[i].pace)
                + facing
                + behind
                + offside
        };
        let best = f
            .ids(0)
            .filter(|&i| ready(i) && (!manual || current != Some(i)))
            .map(|i| (i, score(i)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((best, cost)) = best else {
            // All field players recovering, or just one available for a
            // manual switch. A terminated game may have no legal outfielder.
            let fallback = current.or_else(|| f.ids(0).find(|&i| i != 0)).unwrap_or(0);
            return self.select(fallback, m.tick);
        };
        if manual {
            self.locked_until = m.tick.saturating_add(HZ * 65 / 100);
        } else if let Some(i) = current {
            // Ignore small changes in the ordering. Larger gaps still allow
            // an immediate switch after an interception or a deflection.
            let margin = if m.tick - self.changed < HZ / 5 {
                2.6
            } else {
                0.90
            };
            if score(i) <= cost + margin {
                return i;
            }
        }
        self.select(best, m.tick)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> Match {
        let mut m = Match::new(Options {
            size: 11,
            realistic_physics: true,
            ..Default::default()
        });
        m.tick = 120;
        for i in 1..11 {
            m.players[i].pos = V::X * (20. + i as f32);
            m.skills[i].pace = 1.;
        }
        m.players[2].pos = V::ZERO;
        m.players[3].pos = V::X * 4.;
        m
    }

    #[test]
    fn the_keeper_only_takes_over_in_possession() {
        let mut m = field();
        let mut s = Selection::new();
        m.pending = Some(0);
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 2);
        m.owner = Some(0);
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, true), 0);
        m.owner = None;
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 2);
    }

    #[test]
    fn a_switch_skips_the_current_player_and_expires_in_match_time() {
        let mut m = field();
        let mut s = Selection::new();
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 2);
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, true), 3);
        m.tick += 76;
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 3);
        m.tick += 4;
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 2);
    }

    #[test]
    fn a_new_owner_breaks_the_manual_lock() {
        let mut m = field();
        let mut s = Selection::new();
        s.choose(&m, V::ZERO, V::ZERO, false);
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, true), 3);
        m.owner = Some(6);
        m.tick += 4;
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 6);
        m.owner = Some(15);
        m.tick += 4;
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 2);
    }

    #[test]
    fn the_target_of_a_pass_gives_way_to_the_actual_first_touch() {
        let mut m = field();
        let mut s = Selection::new();
        m.last = 2;
        m.pending = Some(7);
        assert_eq!(s.choose(&m, V::ZERO, V::X * 12., false), 7);
        m.trial = Some((3, m.tick));
        assert_eq!(s.choose(&m, V::ZERO, V::X * 12., false), 3);
        m.trial = None;
        m.offside = 1 << 7;
        assert_ne!(s.choose(&m, V::ZERO, V::X * 12., false), 7);
    }

    #[test]
    fn poor_service_can_run_past_an_intended_receiver() {
        let mut m = field();
        m.last = 7;
        m.pending = Some(2);
        m.players[3].pos = V::X * 10.;
        let mut s = Selection::new();
        assert_eq!(s.choose(&m, V::X * 6., V::X * 12., false), 3);
        m.last = 2;
        m.chase = Some(2);
        assert_eq!(s.choose(&m, V::X * 6., V::X * 12., false), 2);
    }

    #[test]
    fn an_aerial_run_is_selected_without_cancelling_the_automatic_jump() {
        let mut m = field();
        m.last = 2;
        m.pending = Some(3);
        let p = m.players[3].pos + UP * R + V::X * 14.;
        let v = setpiece::launch(p, m.players[3].pos + UP * 2.08, 1.2, V::ZERO);
        m.players[13].pos = m.players[3].pos + V::Z;
        m.approach = m.read_cross(3, p, v, V::ZERO);
        let approach = m.approach.unwrap();
        assert_eq!(approach.attempt.choice, aerial::Choice::Jump);
        let mut s = Selection::new();
        let mut orders = orders::Orders::default();
        for t in (m.tick..approach.attempt.meet).step_by(4) {
            m.tick = t;
            let i = s.choose(&m, p, v, false);
            assert_eq!(i, 3);
            m.pilot[i] = orders.command(&m, p, i, Input::default());
            m.update_approach();
            assert!(m.pilot[3].is_none());
        }
        assert!(m.approach.unwrap().jump(approach.attempt.meet - 36));
    }

    #[test]
    fn a_lofted_loose_ball_is_read_at_head_height() {
        let mut m = field();
        m.last = 13;
        m.players[3].pos = V::X * 15.;
        m.players[4].pos = V::X * 5.;
        let p = UP * R;
        m.spin = UP * 25.;
        let v = setpiece::launch(p, m.players[3].pos + UP * 1.8, 1.2, m.spin);
        assert_eq!(Selection::new().choose(&m, p, v, false), 3);
    }

    #[test]
    fn the_only_fit_outfielder_stays_selected_on_switch() {
        let mut m = field();
        for i in 1..m.field.n {
            if i != 7 {
                m.recovery[i] = m.tick + 8;
            }
        }
        let mut s = Selection::new();
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 7);
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, true), 7);
        m.tick += 8;
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 2);
    }

    #[test]
    fn a_driven_ball_is_met_ahead_of_its_current_position() {
        let m = field();
        assert_eq!(Selection::new().choose(&m, V::ZERO, V::X * 14., false), 3);
    }

    #[test]
    fn a_defender_meets_the_carrier_goal_side_in_either_half() {
        for half in [0, 1] {
            let mut m = field();
            m.field.half = half;
            let dir = m.field.dir(0);
            m.owner = Some(13);
            m.players[13].vel = -dir * 6.;
            m.players[3].pos = -dir * 2.4;
            assert_eq!(Selection::new().choose(&m, V::ZERO, V::ZERO, false), 3);
        }
    }

    #[test]
    fn tiny_distance_changes_do_not_toggle_a_pair_of_defenders() {
        let mut m = field();
        let mut s = Selection::new();
        assert_eq!(s.choose(&m, V::X * 1.9, V::ZERO, false), 2);
        for t in 0..60 {
            m.tick += 4;
            let p = V::X * if t % 2 == 0 { 2.15 } else { 1.85 };
            assert_eq!(s.choose(&m, p, V::ZERO, false), 2);
        }
        assert_eq!(s.choose(&m, V::X * 3., V::ZERO, false), 3);
    }

    #[test]
    fn dismissal_treatment_and_recovery_are_checked_even_during_a_lock() {
        let mut m = field();
        let mut s = Selection::new();
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, true), 2);
        m.field.dismiss(2);
        m.field.away |= 1 << 3;
        m.recovery[1] = m.tick + 10;
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 4);
    }

    #[test]
    fn half_time_and_restarts_release_manual_selection() {
        let mut m = field();
        let mut s = Selection::new();
        s.choose(&m, V::ZERO, V::ZERO, false);
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, true), 3);
        m.field.half = 1;
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 2);
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, true), 3);
        m.dead = Some(Restart::new("throw", 0, V::ZERO));
        m.last = 5;
        assert_eq!(s.choose(&m, V::ZERO, V::ZERO, false), 5);
    }
}
