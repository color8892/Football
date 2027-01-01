//! Select a defender for the descending cross. The plan changes the run and
//! takeoff only. Ground traction, airborne momentum and swept contacts still
//! decide whether the ball is won, glanced or missed entirely.
use super::defence::Reading;
use super::*;

/// Time to square up to the ball (ticks).
const SQUARE: u32 = 54;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in super::super) struct Challenge {
    player: usize,
    meet: u32,
    target: V,
    /// Where the brow has to look, if the plan says so.
    look: Option<V>,
    cover: Option<(usize, V)>,
    // Set by the A191 read: whether this contact needs a jump at all.
    leap: Option<bool>,
}

impl Match {
    // Keep the plan scoped to the original service, including header drills.
    fn service_tick(&self) -> Option<u32> {
        if self.held || self.owner.is_some() || self.trial.is_some() || self.dead.is_some() {
            return None;
        }
        match self.box_play {
            Some(Phase::Service(k)) => Some(self.data.box_runs[k].tick),
            Some(_) => None,
            None => {
                self.routine
                    .as_ref()
                    .filter(|r| r.taker == self.last && r.height > 1.5)?
                    .kicked
            }
        }
    }

    fn available_marker(&self, i: usize) -> bool {
        self.pilot[i].is_none()
            && (!self.header_drill
                || self
                    .routine
                    .as_ref()
                    .is_some_and(|r| r.jobs.iter().any(|j| j.player == i)))
            && !self.field.gone(i)
            && self.recovery[i] <= self.tick
            && !self.drives[i].down()
            && self.players[i].balance >= 0.58
    }

    pub(in super::super) fn read_challenge(&mut self, p: V, v: V) {
        // Give a keeper coming for a high catch the lane to the ball.
        if self.high_ball.is_some() || self.service_tick().is_none_or(|s| self.tick < s + 14) {
            self.challenge = None;
            return;
        }
        if let Some(c) = self.challenge {
            if self.tick > c.meet + 5 || !self.available_marker(c.player) {
                self.challenge = None;
            } else if self.jump[c.player].is_some() || self.tick + 44 >= c.meet {
                // Do not switch runners in the plant step.
                return;
            }
        }
        if self.tick.is_multiple_of(6) || self.tick == self.since + 1 {
            self.challenge = self.pick_challenge(p, v);
        }
    }

    /// When and where an attacker will meet the ball, from what can be seen.
    fn read_attacker(&self, team: usize, j: usize, arc: &[(f32, V)]) -> Option<(f32, V)> {
        if self.box_guard[team].read != Reading::Usual
            && let Some(first) = self.first_header(j, arc)
        {
            return Some(first);
        }
        self.read_run(j, arc)
    }

    /// Read the runner as well as the ball: head it first, or shut the line.
    fn read_threat(&self, p: V, v: V) -> Option<Challenge> {
        let f = self.field;
        let team = 1 - self.last / f.n;
        let d = f.dir(1 - team);
        let arc = self.descent(p, v, self.spin);
        let (_, at) = *arc.last()?;
        let depth = f.z - at.dot(d);
        if !(0.15..=22.).contains(&depth) || at.x.abs() > f.box_width() {
            return None;
        }
        let mut threats: Vec<_> = f
            .ids(1 - team)
            .skip(1)
            .filter(|&j| j != self.last && !f.gone(j) && self.tick >= self.recovery[j])
            .filter_map(|j| self.read_attacker(team, j, &arc))
            .collect();
        threats.sort_by(|a, b| a.0.total_cmp(&b.0));
        let threat = threats.first().copied();
        let free = || {
            f.ids(team)
                .skip(1)
                .filter(|&i| self.available_marker(i) && self.jump[i].is_none())
        };
        let (player, duty) = free()
            .filter_map(|i| {
                let mut duty = self.defend_cross(i, &arc, threat)?;
                if self.challenge.is_some_and(|c| c.player == i) {
                    duty.cost -= 0.10;
                }
                Some((i, duty))
            })
            .min_by(|a, b| a.1.cost.total_cmp(&b.1.cost))?;
        // Another runner further along the flight needs a defender as well.
        let second = self
            .aerial(team, aerial::contest::SHARE)
            .then(|| {
                threats
                    .iter()
                    .copied()
                    .find(|t| threat.is_some_and(|a| flat(t.1 - a.1).length() > 0.7))
            })
            .flatten();
        let shared = second.and_then(|t| {
            free()
                .filter(|&i| i != player)
                .filter_map(|i| Some((i, self.defend_cross(i, &arc, Some(t))?)))
                .min_by(|a, b| a.1.cost.total_cmp(&b.1.cost))
                .map(|(i, duty)| (i, f.clamp(duty.target)))
        });
        // The next defender keeps the goal side of the contact.
        let line = (d * f.z - flat(at)).normalize_or(d);
        let behind = threat.map_or(flat(at) + line * 1.9, |(_, p)| {
            flat(p) + line * if duty.wins { 0.6 } else { 1.7 }
        });
        let cover = free()
            .filter(|&i| i != player)
            .map(|i| (i, self.players[i].pos.distance(behind)))
            .filter(|&(_, gap)| gap < 2. + duty.meet * 5.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| (i, f.clamp(behind)));
        let cover = shared.or(cover);
        Some(Challenge {
            player,
            target: duty.target,
            look: self.box_guard[team]
                .face
                .then(|| (duty.ball - duty.target).normalize_or(-d)),
            meet: self.tick + (duty.meet * HZ as f32).round() as u32,
            cover,
            leap: Some(duty.leap),
        })
    }

    fn pick_challenge(&self, p: V, v: V) -> Option<Challenge> {
        if self.aerial(1 - self.last / self.field.n, aerial::contest::DEFEND) {
            return self.read_threat(p, v);
        }
        let f = self.field;
        let team = 1 - self.last / f.n;
        let d = f.dir(1 - team);
        let (at, time) = setpiece::drop_point(p, v, self.spin, 2.02)?;
        let depth = f.z - at.dot(d);
        if !(0.32..=2.4).contains(&time)
            || !(0.15..=22.).contains(&depth)
            || at.x.abs() > f.box_width()
        {
            return None;
        }
        // Occupy the goal side of the flight, just inside the attacker's
        // path. Delay the second defender for a flick or a loose ball.
        let goalward = (d * f.z - at).normalize_or(d);
        let target = at + goalward * 0.29 + flat(p - at).normalize_or_zero() * 0.09;
        let available = || {
            f.ids(team)
                .skip(1)
                .filter(|&i| self.available_marker(i) && self.jump[i].is_none())
        };
        let cost = |i: usize| {
            let r = self.players[i];
            let cap = self.data.fitness[i].capacity();
            let max = 7.35 * cap * self.skills[i].pace;
            let ground = (time - 0.30).max(0.);
            // Required velocity change before launch, followed by coasting.
            // Using a vector residual also rejects a runner moving rapidly
            // across the flight who would have to reverse too late.
            let change = (target - r.pos - r.vel * time).length();
            let accel = 10.5 * cap * (0.75 + 0.25 * r.balance);
            let reach = accel * ground * (time - 0.5 * ground);
            let distance = target.distance(r.pos);
            if change > reach + 0.88 || distance > max * time + 0.88 {
                return None;
            }
            let prior = self.challenge.is_some_and(|c| c.player == i);
            let delay = if self.contact_physics {
                let pace = ((target - r.pos) / (time * 0.86).max(0.29)).clamp_length_max(max);
                self.jump_lane(i, pace, p, time).delay
            } else {
                0.
            };
            Some((
                i,
                (change * 0.65 + distance * 0.35) / max + 0.35 * (1. - r.balance) + delay
                    - if prior { 0.15 } else { 0. },
            ))
        };
        let (player, _) = available()
            .filter_map(cost)
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let behind = f.clamp(at + goalward * 1.55 + flat(at - p).normalize_or_zero() * 1.75);
        let cover = available()
            .filter(|&i| i != player)
            .map(|i| {
                (
                    i,
                    (self.players[i].pos + self.players[i].vel * 0.2).distance(behind),
                )
            })
            .filter(|&(_, distance)| distance < 2. + time * 5.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| (i, behind));
        Some(Challenge {
            player,
            target,
            look: None,
            meet: self.tick + (time * HZ as f32).round() as u32,
            cover,
            leap: None,
        })
    }

    pub(super) fn challenge_duty(&self, i: usize) -> Option<(&'static str, V)> {
        let c = self.challenge?;
        if !self.available_marker(i) {
            return None;
        }
        if c.player == i {
            let r = self.players[i];
            let left = (c.meet.saturating_sub(self.tick) as f32 * DT).max(0.29);
            // Convert desired arrival velocity into the race controller's
            // target. Leave space to brake on long runs.
            let mut pace = (c.target - r.pos) / (left * 0.86).max(0.29);
            if self.contact_physics && self.jump[i].is_none() {
                let max = 7.35 * self.data.fitness[i].capacity() * self.skills[i].pace;
                let lane = self.jump_lane(i, pace.clamp_length_max(max), self.sight.0, left);
                if lane.delay > 0. {
                    pace = lane.pace;
                }
            }
            return Some(("race", r.pos + pace / 3.6));
        }
        c.cover
            .filter(|&(j, _)| j == i)
            .map(|(_, target)| ("cover", target))
    }

    /// Facing for the last strides before a header.
    pub(in super::super) fn challenge_look(&self, i: usize) -> Option<V> {
        let c = self.challenge.filter(|c| c.player == i)?;
        c.look
            .filter(|_| c.meet.saturating_sub(self.tick) <= SQUARE)
    }

    // None leaves the existing reflex and manual-control paths untouched.
    pub(in super::super) fn challenge_jump(&self, i: usize, p: V, v: V) -> Option<bool> {
        let c = self.challenge.filter(|c| c.player == i)?;
        if !self.available_marker(i) {
            return None;
        }
        let left = c.meet.saturating_sub(self.tick);
        if let Some(leap) = c.leap {
            if !leap || left != 36 || !self.can_jump(i, p) {
                return Some(false);
            }
            // The same last look as the runner takes.
            return Some(self.worth_jumping(i, p, v, left));
        }
        let cap = self.data.fitness[i].capacity();
        let launch = (37. * cap).round() as u32;
        if left != launch || !self.can_jump(i, p) {
            return Some(false);
        }
        // Re-read the live ball on the last planted step. Reject a late
        // deflection, a lost stride, or a higher flight than we can reach.
        let r = self.players[i];
        let height = 1.57 + (3.03 * cap).powi(2) / 19.62;
        let possible = setpiece::drop_point(p, v, self.spin, height).is_some_and(|(at, time)| {
            (time - left as f32 * DT).abs() < 0.10 && at.distance(r.pos + r.vel * time) < 0.94
        });
        Some(possible)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The cross is already in flight. Use the real drag predictor, including
    // interpolation onto the 120 Hz step of the descending branch.
    fn setup(flank: f32, half: u8, time: f32) -> (Match, V, V, V) {
        let mut m = Match::new(Options {
            size: 11,
            realistic_physics: true,
            ..Default::default()
        });
        m.field.half = half;
        let d = m.field.dir(0);
        let at = d * (m.field.z - 8.);
        let p = at + V::X * (14. * time * flank) + UP * 2.8;
        let v = setpiece::launch(p, at + UP * 2.02, time, V::ZERO);
        m.players[9] = Runner::new(at - d * 0.7, d, 0);
        m.players[13] = Runner::new(at + d * 0.4, -d, 0);
        m.players[14] = Runner::new(at + d * 2.5, -d, 0);
        m.crossed(10, 9, &[9, 13, 14], 2.02);
        m.tick = 18;
        (m, p, v, at)
    }

    #[test]
    fn an_unblocked_marker_can_reach_the_service_before_a_screened_teammate() {
        let (mut m, p, v, _) = setup(1., 0, 1.1);
        let (_, time) = setpiece::drop_point(p, v, m.spin, 2.02).unwrap();
        let target = m.pick_challenge(p, v).unwrap().target;
        let d = m.field.dir(0);
        m.players[13].pos = target - d * 3.;
        m.players[13].vel = d * 2.5;
        m.players[14].pos = target + V::X * 3.25;
        m.players[14].vel = -V::X * 2.5;
        m.players[9].pos = target - d * 1.55;
        m.skills[13].pace = 1.;
        m.skills[14].pace = 1.;
        m.sight = (p, v);
        let base = m.pick_challenge(p, v).unwrap();
        assert_eq!(base.player, 13);
        m.contact_physics = true;
        let routed = m.pick_challenge(p, v).unwrap();
        assert_eq!(routed.player, 14);
        m.players[9].vel = d * 3.;
        let clear = m.pick_challenge(p, v).unwrap();
        assert_eq!(clear.player, base.player);
        assert_eq!(clear.meet, m.tick + (time * HZ as f32).round() as u32);
    }

    #[test]
    fn open_play_chooses_a_marker_on_the_actual_spinning_cross() {
        let mut m = Match::new(Options {
            size: 11,
            realistic_physics: true,
            cross_style: Some(CrossStyle::Inswing),
            ..Default::default()
        });
        let d = m.field.dir(0);
        let at = d * (m.field.z - 11.);
        let from = at + V::X * 21. + UP * R;
        m.players[9] = Runner::new(at, d, 0);
        m.players[10] = Runner::new(flat(from), -V::X, 0);
        m.players[13] = Runner::new(at + d * 0.85, -d, 0);
        m.players[11] = Runner::new(d * (m.field.z - 1.), -d, 0);
        m.owner = Some(10);
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        ball.set_translation(from, true);
        ball.set_linvel(V::ZERO, true);
        ball.set_angvel(V::ZERO, true);
        m.kick(
            ball,
            10,
            Plan {
                kind: "cross",
                target: at,
                receiver: Some(9),
            },
        );
        assert!(matches!(m.box_play, Some(Phase::Service(_))));
        let mut poses = (0..22).map(|i| m.pose(i)).collect::<Vec<_>>();
        for tick in 1..200 {
            m.tick = tick;
            if m.live(&mut world, id, &mut poses).is_some() || m.jump[13].is_some() {
                break;
            }
        }
        assert_eq!(m.data.mechanics.full.unwrap().challenge_leaps, 1);
        assert_eq!(m.jump[13], Some(m.tick));
    }

    #[test]
    fn header_practice_puts_live_defenders_in_the_air_only_when_present() {
        let mut contested = 0;
        let mut clearances = 0;
        for level in [2, 4] {
            for seed in [0, 5, 7, 8] {
                let mut sim = env::Env::new(
                    Options {
                        size: 11,
                        realistic_physics: true,
                        seconds: 4,
                        seed,
                        ..Default::default()
                    },
                    env::Start::Header(level),
                    false,
                )
                .unwrap();
                while !sim.done() {
                    sim.step(&[None; 22]);
                }
                let data = sim.finish().outcome;
                if level == 2 {
                    assert_eq!(data.mechanics.full.unwrap().challenge_leaps, 0);
                } else {
                    contested += data.mechanics.contested_headers.iter().sum::<u32>();
                    clearances += data
                        .contacts
                        .iter()
                        .filter(|c| c.action == "header" && c.player > 11)
                        .count();
                }
            }
        }
        assert!(contested > 0 && clearances > 0);
    }

    #[test]
    fn reads_only_after_seeing_the_service_and_only_in_realism_mode() {
        let (mut m, p, v, _) = setup(1., 0, 0.95);
        m.tick = 12;
        m.read_high_ball(p, v);
        assert!(m.challenge.is_none());
        m.tick = 18;
        m.realistic_physics = false;
        m.read_high_ball(p, v);
        assert!(m.challenge.is_none());
        m.realistic_physics = true;
        m.read_high_ball(p, v);
        assert_eq!(m.challenge.unwrap().player, 13);
    }

    #[test]
    fn both_flanks_and_halves_leave_cover_beyond_the_first_challenge() {
        for side in [-1., 1.] {
            for half in [0, 1] {
                let (mut m, p, v, at) = setup(side, half, 0.85);
                m.read_high_ball(p, v);
                let c = m.challenge.unwrap();
                let (back, cover) = c.cover.unwrap();
                assert_eq!((c.player, back), (13, 14));
                assert!((c.target - at).dot(m.field.dir(0)) > 0.);
                assert!((cover - c.target).dot(m.field.dir(0)) > 0.);
                assert!(cover.x * side < -1.);
                m.plan(p, v);
                assert_eq!((m.roles[13], m.roles[14]), ("race", "cover"));
            }
        }
    }

    #[test]
    fn a_late_runner_cannot_accelerate_after_takeoff() {
        let (mut m, p, v, at) = setup(1., 0, 0.43);
        m.players[13].pos = at + V::X * 2.;
        assert!(m.pick_challenge(p, v).is_none());
        m.players[13].vel = -V::X * 4.7;
        assert_eq!(m.pick_challenge(p, v).unwrap().player, 13);
        m.players[13].vel *= -1.;
        assert!(m.pick_challenge(p, v).is_none());
    }

    #[test]
    fn the_defending_team_reads_with_its_own_set() {
        let new = aerial::contest::AERIAL_AI;
        let pick = |sets| {
            let (mut m, p, v, _) = setup(1., 0, 0.95);
            m.aerial_ai = sets;
            m.pick_challenge(p, v)
        };
        assert!(pick([new, 0]).is_some());
        assert_eq!(pick([new, 0]), pick([0, 0]));
        assert_eq!(pick([0, new]), pick([new, new]));
        assert_ne!(pick([new, 0]), pick([0, new]));
    }

    #[test]
    fn recovery_balance_and_absence_filter_out_the_nearest_marker() {
        let (mut m, p, v, _) = setup(1., 0, 0.95);
        m.recovery[13] = m.tick + 1;
        assert_eq!(m.pick_challenge(p, v).unwrap().player, 14);
        m.field.away = 1 << 14;
        assert!(m.pick_challenge(p, v).is_none());
        m.recovery[13] = m.tick;
        m.players[13].balance = 0.31;
        assert!(m.pick_challenge(p, v).is_none());
    }

    #[test]
    fn a_manual_command_releases_the_assignment_immediately() {
        let (mut m, p, v, _) = setup(1., 0, 0.8);
        m.read_high_ball(p, v);
        m.tick += 1;
        m.pilot[13] = Some(Command {
            jump: Jump::Stay,
            ..Default::default()
        });
        assert_eq!(m.challenge_jump(13, p, v), None);
        m.read_high_ball(p, v);
        assert!(m.challenge.is_none());
        assert!(m.challenge_duty(13).is_none());
    }

    #[test]
    fn a_keeper_claim_owns_the_approach_lane() {
        let (mut m, p, v, at) = setup(1., 0, 0.95);
        m.read_high_ball(p, v);
        assert!(m.challenge.is_some());
        m.high_ball = Some(high_ball::Claim {
            player: 11,
            meet: 125,
            ball: at + UP * 2.35,
            base: at,
        });
        m.read_high_ball(p, v);
        assert!(m.challenge.is_none());
    }

    #[test]
    fn low_service_and_excess_depth_have_no_aerial_assignment() {
        let (m, p, v, _) = setup(-1., 1, 0.75);
        assert!(m.pick_challenge(flat(p) + UP * 1.3, flat(v)).is_none());
        assert!(m.pick_challenge(p - m.field.dir(0) * 40., v).is_none());
    }

    #[test]
    fn a_deflection_releases_both_markers_before_the_next_planning_tick() {
        let (mut m, p, v, _) = setup(-1., 1, 0.75);
        m.read_high_ball(p, v);
        assert!(m.challenge.is_some());
        m.tick += 1;
        m.last = 9;
        m.read_high_ball(p, v);
        assert!(m.challenge.is_none());
        assert!(m.challenge_duty(14).is_none());
    }

    #[test]
    fn takeoff_requires_a_reachable_live_flight() {
        let (mut m, p, v, _) = setup(1., 1, 37. * DT);
        m.challenge = Some(Challenge {
            leap: None,
            player: 13,
            meet: m.tick + 37,
            target: m.players[13].pos,
            look: None,
            cover: None,
        });
        assert_eq!(m.challenge_jump(13, p, v), Some(true));
        assert_eq!(m.challenge_jump(13, p, -v), Some(false));
        m.players[13].vel = V::X * 6.;
        assert_eq!(m.challenge_jump(13, p, v), Some(false));
        m.players[13].vel = V::ZERO;
        m.tick -= 1;
        assert_eq!(m.challenge_jump(13, p, v), Some(false));
    }

    #[test]
    fn the_movement_loop_launches_the_marker_without_warping_to_the_ball() {
        let (mut m, p, v, at) = setup(1., 1, 37. * DT);
        m.challenge = Some(Challenge {
            leap: None,
            player: 13,
            meet: m.tick + 37,
            target: at,
            look: None,
            cover: None,
        });
        let start = m.players[13].pos;
        m.movement(p, v);
        assert_eq!(m.jump[13], Some(m.tick));
        assert!(m.players[13].pos.distance(start) < 0.02);
        assert!(m.jump[14].is_none());
    }

    /// Crosses from the wing with a full box: headers by defenders, and how
    /// many of those who jumped for the ball had their back to it.
    fn contested(wall: usize) -> (usize, usize, usize) {
        use super::super::super::env::{Env, Start, TEAM};
        let (mut headed, mut jumps, mut turned) = (0, 0, 0);
        for seed in 0..40 {
            let c = Options {
                size: TEAM,
                seconds: 60,
                seed: 13_900_000 + seed,
                blue: Style::Wide,
                aerial_ai: aerial::contest::AERIAL_AI,
                ..Options::default()
            };
            let mut e = Env::new(c, Start::Wing(3), false).unwrap();
            e.set_wall(1, defence::Wall::new(wall).unwrap());
            for _ in 0..20 {
                if e.server(0).is_some() {
                    break;
                }
                e.step(&[None; 2 * TEAM]);
            }
            if !e.serve(0, delivery::winger::Serve::new(0., 2, 2, 1.).unwrap()) {
                continue;
            }
            let mut s = e.sim().fork();
            let from = s.m.data.contacts.len();
            for _ in 0..3 * HZ {
                s.advance();
                if let Some(c) = s.m.challenge
                    && s.m.tick == c.meet
                    && s.m.jump[c.player].is_some()
                {
                    jumps += 1;
                    let r = s.m.players[c.player];
                    let ball = flat(s.ball().translation() - r.pos);
                    turned += usize::from(r.face.dot(ball) < 0.);
                }
                // The cross itself, then whoever meets it.
                if let Some(c) = s.m.data.contacts.get(from + 1) {
                    headed += usize::from(c.action == "header" && c.player > TEAM);
                    break;
                }
            }
        }
        (headed, jumps, turned)
    }

    #[test]
    fn defenders_face_the_ball_they_jump_for() {
        let (usual, _, away) = contested(0);
        let (squared, jumps, turned) = contested(60);
        assert!(away > 0 && jumps > 5, "{away} {jumps}");
        assert!(turned * 5 <= jumps, "{turned} of {jumps}");
        assert!(squared > usual, "{squared} {usual}");
    }
}
