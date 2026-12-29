//! A ricochet starts a new perception clock. Only the reaction delays are
//! frozen at contact. Each 20 Hz decision uses the current free ball.
use super::*;

mod protection;
use protection::Protection;

#[derive(Clone, Copy)]
pub(in super::super) struct Rebound {
    hit: u32,
    cause: &'static str,
    delay: [u8; 22],
    reacted: [bool; 2],
    cover: [Option<usize>; 2],
    protection: Option<Protection>,
}

impl Match {
    fn read_delay(&self, i: usize, p: V) -> u8 {
        let r = self.players[i];
        let line = flat(p) - r.pos;
        let dist = line.length();
        let blind = 0.5 * (1. - r.face.dot(line.normalize_or(r.face)));
        // Screen the ray from eye height to the actual impact. A nearby
        // defender need not obstruct the view of a high header.
        let screened = dist > 1.
            && (0..self.players.len()).any(|j| {
                if j == i || self.field.gone(j) {
                    return false;
                }
                let offset = self.players[j].pos - r.pos;
                let u = offset.dot(line) / line.length_squared();
                (0.05..0.95).contains(&u)
                    && offset.distance_squared(line * u) < 0.32 * 0.32
                    && 1.55 + u * (p.y - 1.55) < 1.76 + self.jump_height(j)
            });
        let seconds = 0.085
            + 0.13 * blind
            + 0.06 * f32::from(screened)
            + 0.06 * (1. - r.balance)
            + 0.05 * self.data.fitness[i].fatigue()
            + 0.002 * dist.min(20.);
        (seconds * HZ as f32).round() as u8
    }

    pub(super) fn read_rebound(&mut self, cause: &'static str) {
        self.crossing = None;
        self.challenge = None;
        let Some(hit) = self
            .data
            .contacts
            .last()
            .filter(|c| c.tick == self.tick && c.action == cause)
        else {
            self.box_play = None;
            return;
        };
        let mut delay = [0; 22];
        for team in 0..2 {
            for i in self.field.ids(team).skip(1) {
                delay[i] = self.read_delay(i, V::from_array(hit.ball));
            }
        }
        self.box_play = Some(Phase::Rebound(Rebound {
            hit: self.tick,
            cause,
            delay,
            reacted: [false; 2],
            cover: [None; 2],
            protection: self.box_protection(V::from_array(hit.ball)),
        }));
    }

    // Estimate travel time under bounded forward acceleration. Coasting
    // through the initial turn penalizes both sideways and retreating runs.
    fn arrival(&self, i: usize, point: V) -> f32 {
        let r = self.players[i];
        let fit = self.data.fitness[i].capacity();
        let direction = (point - r.pos).normalize_or(r.face);
        let turn = 0.095 * (1. - r.face.dot(direction));
        let gap = point - (r.pos + turn * r.vel);
        let distance = (gap.length() - 0.55).max(0.);
        if distance == 0. {
            return turn;
        }
        let pace = 7.35 * self.skills[i].pace * fit;
        let speed = r.vel.dot(gap.normalize()).clamp(-pace, pace);
        let accel = 10.5 * fit * (0.55 + 0.45 * r.balance);
        let top = ((speed * speed + 2. * accel * distance).sqrt()).min(pace);
        let ramp = (top - speed) / accel;
        turn + ramp + (distance - (top + speed) * 0.5 * ramp).max(0.) / pace
    }

    pub(super) fn pursue_rebound(&mut self, mut state: Rebound, p: V, v: V) -> [Option<Run>; 2] {
        let age = self.tick - state.hit;
        if age > 3 * HZ
            || self.trial.is_some()
            || self.owner.is_some()
            || self.pending.is_some()
            || self.held
            || self.dead.is_some()
            || self.halt.is_some()
        {
            self.box_play = None;
            return [None; 2];
        }
        let landing = self.chase_point(p, v);
        let runners = landing.map_or([None; 2], |(at, time)| {
            self.assign_races(&mut state, p, v, at, time)
        });
        // An unreachable clearance still needs cover while the ball is live.
        if let Some(guard) = state.protection {
            state.protection = self.protect_rebound(guard.team, &state, p, runners);
        }
        self.box_play = Some(Phase::Rebound(state));
        runners
    }

    fn ready_for_rebound(&self, state: &Rebound, i: usize) -> bool {
        self.tick - state.hit >= u32::from(state.delay[i])
            && self.eligible_for_rebound(i)
            && !self.drives.get(i).is_some_and(active::Drive::down)
    }

    fn assign_races(
        &mut self,
        state: &mut Rebound,
        p: V,
        v: V,
        landing: V,
        time: f32,
    ) -> [Option<Run>; 2] {
        let age = self.tick - state.hit;
        // Once low, allow short additional rolling leads for players who
        // cannot reach the very first bounce. A new deflection cancels these.
        let drift = if p.y <= 0.64 {
            flat(v)
        } else {
            (landing - flat(p)) / time
        };
        let mut changed = false;
        let runners = [0, 1].map(|team| {
            let eligible = || {
                self.field
                    .ids(team)
                    .skip(1)
                    .filter(|&i| self.ready_for_rebound(state, i))
            };
            let pick = eligible()
                .filter_map(|i| {
                    for lead in [0., 0.2, 0.45, 0.75, 1.1, 1.55] {
                        let at = landing + drift * lead * (1. - lead * 0.18);
                        if at.x.abs() > self.field.x || at.z.abs() > self.field.z {
                            break;
                        }
                        let arrival = self.arrival(i, at);
                        if arrival <= time + lead {
                            if self.leaves_goal_open(state, i, at) {
                                return None;
                            }
                            let keep = if self.roles[i] == "race" { 0.08 } else { 0. };
                            return Some((arrival + lead - keep, i, at));
                        }
                    }
                    None
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let (_, player, at) = pick?;
            state.cover[team] = eligible()
                .filter(|&i| i != player)
                .filter(|&i| self.players[i].pos.distance_squared(at) < 12. * 12.)
                .min_by(|&i, &j| self.arrival(i, at).total_cmp(&self.arrival(j, at)));
            changed |= !state.reacted[team];
            state.reacted[team] = true;
            Some(Run {
                player,
                lane: "race",
                target: at.to_array(),
            })
        });
        if changed {
            self.data.pursuits.push(Pursuit {
                tick: self.tick,
                cause: state.cause,
                reaction_ticks: age,
                runners,
            });
        }
        runners
    }

    // Override generic free-ball hunting during the perception window.
    // The second man protects the near passing lane rather than chasing the
    // same ball. Other outfield players keep their team shape.
    pub(super) fn rebound_duty(
        &self,
        state: Rebound,
        i: usize,
        chaser: Option<Run>,
    ) -> Option<(&'static str, V)> {
        if self.pilot[i].is_some() {
            return None;
        }
        let f = self.field;
        let team = i / f.n;
        let r = self.players[i];
        if self.tick - state.hit < u32::from(state.delay[i]) {
            return Some(("support", r.pos + r.vel / 0.8));
        }
        let guard = state.protection.filter(|g| g.team == team);
        if let Some(guard) = guard {
            if let Some((_, spot)) = guard.screen.filter(|&(j, _)| i == j) {
                return Some(("cover", spot));
            }
            if let Some((_, spot)) = guard.marker.filter(|&(j, _)| i == j) {
                return Some(("mark", spot));
            }
        }
        if let Some(run) = chaser {
            let at = V::from_array(run.target);
            if run.player == i {
                return Some(("race", at));
            }
            if guard.is_none() && state.cover[team] == Some(i) {
                let side = if r.pos.x < at.x { -1. } else { 1. };
                return Some(("cover", f.clamp(at - 2.7 * f.dir(team) + side * V::X * 2.2)));
            }
        }
        // A block or a punch isn't possession for the defending side.
        let attack = state
            .protection
            .map_or(self.last / f.n == team, |g| g.team != team);
        let spot = f.shape(i, self.sight.0, attack, self.styles[team]);
        Some((if attack { "support" } else { "retreat" }, spot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BALL: V = V::new(0., 0.2, 0.);

    fn field(size: usize) -> Match {
        let mut m = Match::new(Options {
            size,
            blue: Style::Press,
            red: Style::Press,
            contact_physics: true,
            ..Default::default()
        });
        m.tick = 120;
        for i in 0..size * 2 {
            m.players[i] = Runner::new(m.field.dir(i / size) * 25., V::X, 0);
        }
        m.players[1] = Runner::new(-V::X * 2., V::X, 0);
        m.players[size + 1] = Runner::new(V::X * 2., V::X, 0);
        m
    }

    fn touch(m: &mut Match, action: &'static str) {
        touch_at(m, action, BALL, m.field.n);
    }

    fn touch_at(m: &mut Match, action: &'static str, p: V, last: usize) {
        m.last = last;
        m.sight.0 = p;
        m.loose = true;
        m.data.contacts.push(Contact {
            tick: m.tick,
            action,
            player: m.last,
            part: "left_glove",
            fraction: 0.,
            ball: p.to_array(),
            center: V::ZERO.to_array(),
            before: V::ZERO.to_array(),
            after: V::ZERO.to_array(),
            execution: None,
            heading: None,
        });
        m.deflected(action);
    }

    fn scramble(n: usize, team: usize, half: u8, tuned: bool) -> (Match, V) {
        let mut m = field(n);
        m.match_tuning = tuned;
        m.field.half = half;
        let d = m.field.dir(team);
        let goal = -d * m.field.z;
        let p = goal + d * 8. + V::X * 9. + BALL;
        let back = team * n;
        let front = (1 - team) * n;
        for r in &mut m.players {
            *r = Runner::new(V::ZERO, d, 0);
        }
        m.players[back + 1] = Runner::new(flat(p) + d, -d, 0);
        m.players[back + 2] = Runner::new(goal + d * 4. + V::X * 2., V::X, 0);
        m.players[back + 3] = Runner::new(goal + d * 6. - V::X * 5., V::X, 0);
        m.players[front + 1] = Runner::new(flat(p) - d, d, 0);
        m.players[front + 2] = Runner::new(goal + d * 7. - V::X * 5., V::X, 0);
        touch_at(&mut m, "block", p, back + 4);
        (m, p)
    }

    #[test]
    fn a_block_is_not_possession_and_preserves_the_far_post() {
        for n in [7, 11] {
            for team in 0..2 {
                for half in 0..2 {
                    let back = team * n;
                    let (mut m, p) = scramble(n, team, half, true);
                    m.tick += 6;
                    m.plan(p, V::ZERO);
                    assert_eq!(m.roles[back + 2], "support");
                    assert_eq!(m.roles[back + 3], "support");
                    m.tick += 54;
                    m.plan(p, V::ZERO);
                    let d = m.field.dir(team);
                    let goal = -d * m.field.z;
                    let threat = m.players[(1 - team) * n + 2].pos;
                    assert_eq!(m.roles[back + 1], "race");
                    assert_eq!(m.roles[back + 2], "cover");
                    assert_eq!(m.roles[back + 3], "mark");
                    assert_eq!(m.roles[back + 4], "retreat");
                    let cover = m.targets[back + 2];
                    let marker = m.targets[back + 3];
                    assert!(cover.distance(goal) < 6. && cover.x > 0.);
                    assert!(marker.distance(goal) < threat.distance(goal));
                    assert!((marker.distance(threat) - 1.1).abs() < 0.01);
                    let (mut old, p) = scramble(n, team, half, false);
                    old.tick += 60;
                    old.plan(p, V::ZERO);
                    assert_eq!(old.roles[back + 3], "support");
                    assert_eq!(old.roles[back + 4], "support");
                }
            }
        }
    }

    #[test]
    fn guard_a_high_clearance_until_it_leaves_the_box_then_release() {
        let (mut m, p) = scramble(11, 0, 0, true);
        m.pilot[2] = Some(Command::default());
        m.tick += 60;
        let runners = m.pursue(p, V::X * 28. + UP * 10.);
        assert_eq!(runners, [None; 2]);
        assert!(m.box_duty(2, None).is_none());
        assert!(
            [1, 3]
                .iter()
                .any(|&i| m.box_duty(i, None).unwrap().0 == "cover")
        );
        m.tick += 90;
        m.pursue(p + V::X * 21., V::X * 12.);
        assert_eq!(m.box_duty(3, None).unwrap().0, "support");
    }

    #[test]
    fn last_defender_holds_the_middle_but_attacks_a_close_rebound() {
        let (mut m, p) = scramble(11, 0, 0, true);
        m.players[1].pos = V::ZERO;
        m.players[3].pos = V::ZERO;
        let d = m.field.dir(0);
        m.players[2].pos = -d * (m.field.z - 6.) + V::X * 7.;
        m.tick += 60;
        let wide = p + V::X * 4.;
        assert!(m.arrival(2, flat(wide)) < 1.55);
        assert!(m.pursue(wide, V::ZERO)[0].is_none());
        assert_eq!(m.box_duty(2, None).unwrap().0, "cover");
        m.tick += 6;
        assert_eq!(m.pursue(p, V::ZERO)[0].unwrap().player, 2);
    }

    #[test]
    fn no_race_before_perception_even_under_press() {
        for n in [7, 11] {
            let mut m = field(n);
            touch(&mut m, "parry");
            m.tick += 6;
            m.plan(BALL, V::ZERO);
            assert!(!m.roles.contains(&"race"));
            assert!(m.data.pursuits.is_empty());
            m.tick += 6;
            m.plan(BALL, V::ZERO);
            assert_eq!(m.roles[1], "race");
            assert_ne!(m.roles[n + 1], "race");
            m.tick += 18;
            m.plan(BALL, V::ZERO);
            assert_eq!(m.roles[n + 1], "race");
            assert_eq!(m.roles.iter().filter(|&&r| r == "race").count(), 2);
            let [first, second] = &m.data.pursuits[..] else {
                panic!("expected two decisions")
            };
            assert_eq!([first.reaction_ticks, second.reaction_ticks], [12, 30]);
            assert_eq!(first.runners[0].unwrap().player, 1);
            assert!(first.runners[1].is_none());
            assert_eq!(second.runners.map(|x| x.unwrap().player), [1, n + 1]);
            println!(
                "{n}v{n} forward/back: {} / {} ticks",
                first.reaction_ticks, second.reaction_ticks
            );
        }
    }

    #[test]
    fn screening_depends_on_the_actual_line_of_sight() {
        let mut m = field(11);
        let clear = m.read_delay(1, BALL);
        m.players[2].pos = -V::X;
        let hidden = m.read_delay(1, BALL);
        assert!(hidden > clear);
        assert_eq!(m.read_delay(1, UP * 2.5), clear);
        m.field.away = 1 << 2;
        assert_eq!(m.read_delay(1, BALL), clear);
        m.data.fitness[1].energy = 0.1;
        m.players[1].balance = 0.3;
        assert!(m.read_delay(1, BALL) > clear);
        println!("clear/screened: {clear} / {hidden} ticks");
    }

    #[test]
    fn an_already_moving_teammate_can_beat_a_nearer_runner_facing_away() {
        let mut m = field(11);
        m.players[1].face = -V::X;
        m.players[1].vel = -V::X * 4.;
        m.players[2] = Runner::new(-V::X * 4., V::X, 0);
        m.players[2].vel = V::X * 4.;
        touch(&mut m, "header");
        m.tick += 60;
        assert!(m.arrival(2, V::ZERO) < m.arrival(1, V::ZERO));
        let race = m.pursue(BALL, V::ZERO)[0];
        assert_eq!(race.unwrap().player, 2);
        let (role, at) = m.box_duty(1, race).unwrap();
        assert_eq!(role, "cover");
        assert!(at.distance(V::from_array(race.unwrap().target)) > 3.);
        assert_eq!(m.box_duty(3, race).unwrap().0, "retreat");
    }

    #[test]
    fn a_new_contact_cancels_an_earlier_read_and_reverses_the_chase() {
        let mut m = field(11);
        for (i, cause) in ["parry", "punch", "header", "block"]
            .into_iter()
            .enumerate()
        {
            let sign = if i % 2 == 0 { 1. } else { -1. };
            touch(&mut m, cause);
            assert_eq!(m.pursue(BALL, V::X * sign), [None; 2]);
            m.tick += 48;
            let runners = m.pursue(BALL, V::X * sign);
            assert!(runners.iter().flatten().all(|r| r.target[0] * sign > 0.));
            let last = m.data.pursuits.last().unwrap();
            assert_eq!((last.cause, last.reaction_ticks), (cause, 48));
            assert_eq!(m.data.pursuits.len(), i + 1);
            m.tick += 6;
            m.pursue(BALL, V::X * sign);
            assert_eq!(m.data.pursuits.len(), i + 1);
        }
    }

    #[test]
    fn manual_control_offside_recovery_and_absence_are_respected() {
        for reason in 0..6 {
            let mut m = field(11);
            touch(&mut m, "block");
            m.tick += 60;
            match reason {
                0 => m.pilot[1] = Some(Command::default()),
                1 => m.offside = 1 << 1,
                2 => m.recovery[1] = m.tick + 10,
                3 => m.field.out = 1 << 1,
                4 => m.jump[1] = Some(m.tick),
                _ => {
                    m.last = 1;
                    m.locked = m.tick + 3;
                }
            }
            let [blue, red] = m.pursue(BALL, V::ZERO);
            assert!(blue.is_none());
            assert_eq!(red.unwrap().player, 12);
        }
    }

    #[test]
    fn no_run_through_touch_or_after_control() {
        let mut m = field(11);
        touch(&mut m, "punch");
        m.tick += 48;
        assert_eq!(m.pursue(BALL + V::X * 33., V::X * 12.), [None; 2]);
        m.owner = Some(11);
        m.held = true;
        assert_eq!(m.pursue(BALL, V::ZERO), [None; 2]);
        assert!(m.box_play.is_none() && m.data.pursuits.is_empty());
    }

    #[test]
    fn pre_contact_physics_does_not_start_a_new_phase_for_an_unrelated_block() {
        let mut m = field(11);
        m.contact_physics = false;
        touch(&mut m, "block");
        assert!(m.box_play.is_none());
    }

    #[test]
    fn each_live_assignment_follows_a_real_contact_and_replays_identically() {
        let cfg = Options {
            size: 11,
            contact_physics: true,
            seconds: 45,
            seed: 3,
            blue: Style::Wide,
            red: Style::Wide,
            ..Default::default()
        };
        let game = simulate(cfg, false).unwrap();
        let reads = game.outcome.pursuits;
        assert!(!reads.is_empty());
        for r in &reads {
            assert!(r.reaction_ticks >= 10);
            assert!(
                game.outcome
                    .contacts
                    .iter()
                    .any(|c| c.tick + r.reaction_ticks == r.tick && c.action == r.cause)
            );
            assert!(
                r.runners
                    .iter()
                    .flatten()
                    .all(|run| V::from_array(run.target).is_finite())
            );
        }
        assert_eq!(reads, simulate(cfg, true).unwrap().outcome.pursuits);
        println!("45s: {} dispatch snapshots", reads.len());
    }
}
