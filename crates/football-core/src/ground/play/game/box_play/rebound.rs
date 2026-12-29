//! A ricochet starts a new perception clock. Only the reaction delays are
//! frozen at contact. Each 20 Hz decision uses the current free ball.
use super::*;

#[derive(Clone, Copy)]
pub(in super::super) struct Rebound {
    hit: u32,
    cause: &'static str,
    delay: [u8; 22],
    reacted: [bool; 2],
    cover: [Option<usize>; 2],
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
        let Some((landing, time)) = self.chase_point(p, v) else {
            return [None; 2];
        };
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
                self.field.ids(team).skip(1).filter(|&i| {
                    age >= u32::from(state.delay[i])
                        && self.eligible_for_rebound(i)
                        && !self.drives.get(i).is_some_and(active::Drive::down)
                })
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
        self.box_play = Some(Phase::Rebound(state));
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
        if let Some(run) = chaser {
            let at = V::from_array(run.target);
            if run.player == i {
                return Some(("race", at));
            }
            if state.cover[team] == Some(i) {
                let side = if r.pos.x < at.x { -1. } else { 1. };
                return Some(("cover", f.clamp(at - 2.7 * f.dir(team) + side * V::X * 2.2)));
            }
        }
        let attack = self.last / f.n == team;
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
        m.last = m.field.n;
        m.loose = true;
        m.data.contacts.push(Contact {
            tick: m.tick,
            action,
            player: m.last,
            part: "left_glove",
            fraction: 0.,
            ball: BALL.to_array(),
            center: V::ZERO.to_array(),
            before: V::ZERO.to_array(),
            after: V::ZERO.to_array(),
            execution: None,
            heading: None,
        });
        m.deflected(action);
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
