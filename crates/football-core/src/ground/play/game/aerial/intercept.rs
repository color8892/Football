//! Find a playable forehead contact along the measured flight of a cross.
//! Only the run and its clock are planned. The normal ground steering,
//! takeoff, duel, and swept contact are still responsible for execution.
use super::*;

impl Match {
    pub(super) fn intercept_cross(
        &self,
        i: usize,
        mut p: V,
        mut v: V,
        mut w: V,
    ) -> Option<Approach> {
        let r = self.players[i];
        let f = self.field;
        let d = f.dir(i / f.n);
        let capacity = self.data.fitness[i].capacity();
        let max = 7.35 * capacity * self.skills[i].pace;
        let accel = 10.5 * capacity;
        let brow = 1.60 - 0.09 * (1. - r.balance);
        // Approximate the supported takeoff at the end of the approach.
        // A moving plant can add lift, but is never required to make the plan.
        let rise = 3.03 * capacity * (0.85 + 0.15 * r.balance);
        let lift = (rise * 0.30 - 4.905 * 0.30 * 0.30).max(0.);
        let mut best = None;
        let mut score = f32::INFINITY;
        for ticks in 1..=3 * HZ {
            // Same drag, gravity and spin decay as setpiece::drop_point, but
            // retain the local velocity and sample the whole descending arc.
            v += (flight::acceleration(v, w) - UP * 9.81) * DT;
            w *= 1. / (1. + 0.18 * DT);
            p += v * DT;
            if v.y >= 0. {
                continue;
            }
            if p.y < brow - 0.10 {
                break;
            }
            let time = ticks as f32 * DT;
            if time < 0.48 || p.x.abs() > f.x || p.z.abs() > f.z {
                continue;
            }
            let aim = flat(d * f.z - p).normalize_or(d);
            let drift = ((flat(p) - r.pos) / time).clamp_length_max(max);
            let incoming = flat(drift - v).normalize_or(d);
            let (face, reach) = header_approach(r, incoming, aim);
            let hip = flat(p) - reach;
            let travel = hip - r.pos;
            if travel.length() > max * time {
                continue;
            }
            for (choice, height, coast) in
                [(Choice::Jump, brow + lift, 0.30), (Choice::Stand, brow, 0.)]
            {
                let error = p.y - height;
                if !(-0.10..=0.13).contains(&error) {
                    continue;
                }
                // A runner may accelerate only up to the plant. The velocity
                // then carries through the entire airborne part of the run.
                let delta = travel - r.vel * time;
                let runway = time - coast;
                let available = accel * runway * (time - 0.5 * runway);
                let effort = delta.length() / available;
                if effort > 1. {
                    continue;
                }
                // Prefer a timely hit above the brow to waiting for a chest
                // trap. Leave a margin for a final check step or a shoulder.
                let mut target_height = 0.035;
                let mut waiting = 0.;
                if self.ai_heading(i) {
                    // A marker arriving at the planned landing lane will
                    // challenge the next, lower part of the descending arc.
                    // Attack earlier, still within the same reach envelope.
                    let gap = f
                        .ids(1 - i / f.n)
                        .map(|j| {
                            let other = self.players[j];
                            (other.pos + other.vel * time.min(0.55)).distance(hip)
                        })
                        .fold(2.5, f32::min);
                    let pressure = smooth((2.5 - gap) / 1.7);
                    target_height += 0.072 * pressure;
                    if choice == Choice::Stand {
                        waiting = 0.22 * pressure;
                    }
                }
                let cost = 1.5 * time
                    + 2. * (error - target_height).abs()
                    + 0.4 * effort * effort
                    + waiting;
                if cost < score {
                    score = cost;
                    best = Some(Approach {
                        attempt: Attempt {
                            player: i,
                            tick: self.tick,
                            meet: self.tick + ticks,
                            choice,
                        },
                        hip,
                        face,
                        committed: false,
                        turns: 0,
                    });
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(flank: f32, half: u8) -> (Match, V, V, V) {
        let mut m = Match::new(Options {
            size: 11,
            match_tuning: true,
            ..Default::default()
        });
        m.field.half = half;
        m.line_up_away(0, 14., 20.);
        let d = m.field.dir(0);
        let at = d * (m.field.z - 11.);
        m.players[9] = Runner::new(at, d, 0);
        m.players[11] = Runner::new(d * (m.field.z - 1.), -d, 0);
        let p = at + V::X * (22. * flank) + UP * R;
        let w = UP * (flank * 30.);
        let v = setpiece::launch(p, at + UP * 1.15, 1.5, w);
        (m, p, v, w)
    }

    #[test]
    fn attacks_the_descending_arc_before_a_chest_reception() {
        let (mut m, p, v, w) = service(1., 0);
        let a = m.read_cross(9, p, v, w).unwrap();
        assert_eq!(a.attempt.choice, Choice::Jump);
        assert!(a.attempt.meet < 180 && a.jump(a.attempt.meet - 36));
        let b = m.read_cross(9, p, v, -w).unwrap();
        assert!(a.hip.distance(b.hip) > 1.);
        m.match_tuning = false;
        let old = m.read_cross(9, p, v, w).unwrap();
        assert_eq!(old.attempt.choice, Choice::Chest);
        m.match_tuning = true;
        m.header_drill = true;
        assert_eq!(m.read_cross(9, p, v, w).unwrap().attempt, old.attempt);
        m.header_drill = false;
        m.live_control = true;
        m.live_cross = Some((10, F, 0.8));
        assert_eq!(m.read_cross(9, p, v, w).unwrap().attempt, old.attempt);
        m.pilot[14] = Some(Command::default());
        m.live_cross = Some((14, F, 0.8));
        assert_eq!(m.read_cross(9, p, v, w).unwrap().attempt, a.attempt);
        m.live_cross = None;
        m.pilot[8] = Some(Command::default());
        assert_eq!(m.read_cross(9, p, v, w).unwrap().attempt, a.attempt);
        m.approach = Some(a);
        m.pending = Some(9);
        m.pilot[9] = Some(Command::default());
        assert!(m.read_cross(9, p, v, w).is_none());
        m.update_approach();
        assert!(m.approach.is_none());
    }

    #[test]
    fn anticipates_a_closing_challenge_without_changing_manual_service() {
        for flank in [-1., 1.] {
            let (mut m, p, v, w) = service(flank, 0);
            m.composure = true;
            let free = m.read_cross(9, p, v, w).unwrap();
            m.players[12] = Runner::new(free.hip + F * 3., -F, 0);
            m.players[12].vel = -F * 5.;
            let marked = m.read_cross(9, p, v, w).unwrap();
            println!(
                "A145 free/pressed meet: {} / {}",
                free.attempt.meet, marked.attempt.meet
            );
            assert_eq!(marked.attempt.choice, Choice::Jump);
            assert!(marked.attempt.meet < free.attempt.meet);
            assert!(marked.jump(marked.attempt.meet - 36));
            m.live_control = true;
            assert_eq!(m.read_cross(9, p, v, w).unwrap().attempt, free.attempt);
            m.pilot[9] = Some(Command::default());
            assert!(m.read_cross(9, p, v, w).is_none());
        }
    }

    #[test]
    fn low_or_unreachable_balls_do_not_generate_a_header_window() {
        let (mut m, p, v, w) = service(1., 0);
        assert!(m.intercept_cross(9, p, flat(v), w).is_none());
        m.players[9].pos += V::X * 18.;
        assert!(m.intercept_cross(9, p, v, w).is_none());
        m.offside = 1 << 9;
        assert!(m.read_cross(9, p, v, w).is_none());
    }

    #[test]
    fn the_swept_skull_reaches_a_spinning_delivery_on_either_flank() {
        for flank in [-1., 1.] {
            for half in [0, 1] {
                let (mut m, p, v, w) = service(flank, half);
                let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
                let ball = &mut world.bodies[id];
                ball.set_translation(p, true);
                ball.set_linvel(v, true);
                ball.set_angvel(w, true);
                m.last = 10;
                m.owner = None;
                m.pending = Some(9);
                m.approach = m.read_cross(9, p, v, w);
                let a = m.approach.unwrap();
                let mut poses = (0..22).map(|i| m.pose(i)).collect::<Vec<_>>();
                for t in 1..=190 {
                    m.tick = t;
                    if m.live(&mut world, id, &mut poses).is_some() || !m.data.contacts.is_empty() {
                        break;
                    }
                }
                let hit = m.data.contacts.first().unwrap();
                assert_eq!((hit.player, hit.action), (9, "header"));
                assert!(hit.tick.abs_diff(a.attempt.meet) <= 5);
                assert!(hit.ball[1] > 1.90);
                assert_eq!(m.jump[9], Some(a.attempt.meet - 36));
            }
        }
    }
}
