//! Occupy three distinct lanes on the actual service, then release the
//! runners and read the ball again after each deflection.
use super::*;

mod challenge;
mod rebound;
pub(super) use challenge::Challenge;

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Run {
    pub player: usize,
    pub lane: &'static str,
    pub target: [f32; 3],
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct BoxRuns {
    pub tick: u32,
    pub receiver: usize,
    pub lanes: [Option<Run>; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<[Option<Check>; 3]>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Check {
    pub player: usize,
    pub turn: [f32; 3],
    // Relative to the cross, so excerpts need no additional clock shift.
    pub release_ticks: u32,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Pursuit {
    pub tick: u32,
    pub cause: &'static str,
    pub reaction_ticks: u32,
    /// Snapshot when a team reacts for the first time. Both teams may
    /// respond on the same tick, or the second side may join later.
    pub runners: [Option<Run>; 2],
}

#[derive(Clone, Copy)]
pub(super) enum Phase {
    // Stable index into the unconditional match log.
    Service(usize),
    Volley(u32),
    Rebound(rebound::Rebound),
    Loose {
        hit: u32,
        cause: &'static str,
        read: bool,
    },
}

impl Match {
    pub(super) fn start_runs(&mut self, from: V, ball: &RigidBody, receiver: usize) {
        let f = self.field;
        let team = self.last / f.n;
        let d = f.dir(team);
        let flank = from.x.signum();
        // Read the flight off the boot, including imperfect contact.
        let Some((at, time)) = setpiece::drop_point(from, ball.linvel(), ball.angvel(), 1.5)
            .or_else(|| setpiece::drop_point(from, ball.linvel(), ball.angvel(), 0.65))
        else {
            return;
        };
        let depth = f.z - at.dot(d);
        if !(0.0..=24.).contains(&depth) || at.x.abs() > f.box_width() {
            return;
        }
        let mut zones = f.zones(team, flank);
        // Attack the front post early, arrive beyond the last defender for
        // a flick-on, and leave a late runner behind both for a clearance.
        let short = (depth - 6.).clamp(-2., 4.);
        zones[0].1 -= d * (0.48 * short);
        zones[1].1 += d * (0.85 - 0.36 * short);
        zones[2].1 += V::X * (0.32 * at.x).clamp(-2., 2.) - d * (0.67 * short);
        let primary = (0..3)
            .min_by(|&a, &b| {
                zones[a]
                    .1
                    .distance_squared(at)
                    .total_cmp(&zones[b].1.distance_squared(at))
            })
            .unwrap();
        let mut lanes = [None; 3];
        lanes[primary] = Some(Run {
            player: receiver,
            lane: zones[primary].0,
            target: at.to_array(),
        });
        for (k, (lane, mut target)) in zones.into_iter().enumerate() {
            if k == primary {
                continue;
            }
            // Do not send a supporting runner through the first contact.
            let gap = target - at;
            target = at + gap.normalize_or(-d) * gap.length().max(3.2);
            let cost = |i: usize| {
                let r = self.players[i];
                let inertia = r.vel * time.min(0.36);
                let capacity = self.data.fitness[i].capacity() * self.skills[i].pace;
                target.distance(r.pos + inertia) / capacity + 1.5 * (1. - r.balance)
                    - if self.roles[i] == lane { 2. } else { 0. }
            };
            let pick = f
                .ids(team)
                .skip(1)
                .filter(|&i| i != self.last && self.eligible_for_rebound(i))
                .filter(|&i| f.anchor(i).dot(d) > -f.z * 0.42)
                .filter(|&i| lanes.iter().flatten().all(|r| r.player != i))
                .min_by(|&a, &b| cost(a).total_cmp(&cost(b)));
            lanes[k] = pick.map(|player| Run {
                player,
                lane,
                target: f.clamp(target).to_array(),
            });
        }
        let checks = if self.full_physics {
            let checks = lanes.map(|lane| {
                lane.filter(|r| r.player != receiver)
                    .and_then(|r| self.check_run(r, time, flank, at))
            });
            let n = checks.iter().flatten().count() as u32;
            self.data.mechanics.full.as_mut().unwrap().check_runs += n;
            (n > 0).then_some(checks)
        } else {
            None
        };
        let runs = BoxRuns {
            checks,
            tick: self.tick,
            receiver,
            lanes,
        };
        self.box_play = Some(Phase::Service(self.data.box_runs.len()));
        self.data.box_runs.push(runs);
    }

    // Draw a close marker away from the intended lane before attacking
    // the post, allowing extra time for a far-post flick-on or loose ball.
    fn check_run(&self, lane: Run, time: f32, flank: f32, meet: V) -> Option<Check> {
        let f = self.field;
        let i = lane.player;
        let r = self.players[i];
        let team = i / f.n;
        let forward = f.dir(team);
        let target = V::from_array(lane.target);
        let attack = (target - r.pos).normalize_or(forward);
        let cover = f
            .ids(1 - team)
            .skip(1)
            .map(|j| {
                let m = self.players[j];
                m.pos + m.vel * 0.12
            })
            .min_by(|a, b| {
                a.distance_squared(r.pos)
                    .total_cmp(&b.distance_squared(r.pos))
            })?;
        let gap = target.distance(r.pos);
        let available = time
            + match lane.lane {
                "near" => -0.07,
                "far" => 0.23,
                _ => 0.38,
            };
        let pace = 6.2 * self.skills[i].pace * self.data.fitness[i].capacity();
        let slack = available - (gap - 0.2 * r.vel.dot(attack)).max(0.) / pace;
        // A man who cannot reach his lane on time takes the direct route.
        if cover.distance(r.pos) > 3.4
            || slack < 0.36
            || time < 0.52
            || gap < 0.62
            || r.balance < 0.63
            || r.vel.dot(attack) > 3.
        {
            return None;
        }
        let outside = V::X * flank * if lane.lane == "far" { -1. } else { 1. };
        let lateral = side(attack);
        let feint = |s: f32| {
            let away = (-attack * 0.75 + lateral * s).normalize();
            f.clamp(r.pos + away * 1.32)
        };
        let cost = |point: V| {
            let side_bias = (point - r.pos).dot(outside) * 0.18;
            point.distance(cover) + 0.42 * point.distance(meet).min(3.2) + side_bias
        };
        let turn = [feint(1.), feint(-1.)]
            .into_iter()
            .max_by(|a, b| cost(*a).total_cmp(&cost(*b)))?;
        if turn.distance(meet) < 1.1 || turn.distance(cover) < 0.85 {
            return None;
        }
        let release = (slack * 0.43).clamp(0.15, 0.31);
        Some(Check {
            player: i,
            turn: turn.to_array(),
            release_ticks: (release * HZ as f32).round() as u32,
        })
    }

    fn eligible_for_rebound(&self, i: usize) -> bool {
        self.tick >= self.recovery[i]
            && self.pilot[i].is_none()
            && self.jump[i].is_none()
            && self.approach_for(i).is_none()
            && self.offside & (1 << i) == 0
            && !(self.last == i && self.tick < self.locked)
            && self.laws.fresh.is_none_or(|x| x.1 != i)
    }

    pub(super) fn deflected(&mut self, cause: &'static str) {
        if self.contact_physics && matches!(cause, "parry" | "punch" | "header" | "block") {
            self.read_rebound(cause);
            return;
        }
        if self.box_play.is_some() {
            self.crossing = None;
            self.box_play = Some(Phase::Loose {
                hit: self.tick,
                cause,
                read: false,
            });
        }
    }

    /// A short flight prediction. Estimate the first bounce, then sample
    /// again at the next 20 Hz decision. No changes to the Rapier ball.
    fn chase_point(&self, mut p: V, mut v: V) -> Option<(V, f32)> {
        let mut w = self.spin;
        let mut time = 0.;
        for _ in 0..(HZ * 3 / 2) {
            v += (flight::acceleration(v, w) - UP * 9.81) * DT;
            w /= 1. + 0.18 * DT;
            p += v * DT;
            time += DT;
            if p.x.abs() > self.field.x || p.z.abs() > self.field.z {
                return None;
            }
            if p.y < R {
                p.y = R;
                v.y = v.y.abs() * 0.48;
            }
            if time >= 0.24 && p.y < 0.64 && v.y <= 1.8 {
                break;
            }
        }
        Some((flat(p), time))
    }

    /// The first runner attacks the rebound. Both sides use the same
    /// predicted point. A prior runner gets a small hysteresis advantage.
    pub(super) fn pursue(&mut self, p: V, v: V) -> [Option<Run>; 2] {
        let (hit, cause, read) = match self.box_play {
            Some(Phase::Rebound(state)) => return self.pursue_rebound(state, p, v),
            Some(Phase::Loose { hit, cause, read }) => (hit, cause, read),
            Some(active) => {
                let tick = match active {
                    Phase::Service(index) => self.data.box_runs[index].tick,
                    Phase::Volley(tick) => tick,
                    Phase::Loose { .. } | Phase::Rebound(_) => unreachable!(),
                };
                if self.tick > tick + 3 * HZ {
                    self.box_play = None;
                    self.crossing = None;
                }
                return [None; 2];
            }
            None => return [None; 2],
        };
        let age = self.tick - hit;
        if age > 3 * HZ {
            self.box_play = None;
            return [None; 2];
        }
        if age < 8 || self.trial.is_some() || self.owner.is_some() {
            return [None; 2];
        }
        let Some((at, time)) = self.chase_point(p, v) else {
            return [None; 2];
        };
        let runners = [0, 1].map(|team| {
            let score = |i: usize| {
                let r = self.players[i];
                let fit = self.data.fitness[i].capacity();
                let drift = r.vel * time.min(0.32);
                let reach = (at - r.pos - drift).length() / (7.35 * self.skills[i].pace * fit);
                reach + 0.25 * (1. - r.balance) - if self.roles[i] == "race" { 0.09 } else { 0. }
            };
            self.field
                .ids(team)
                .skip(1)
                .filter(|&i| self.eligible_for_rebound(i))
                .min_by(|&a, &b| score(a).total_cmp(&score(b)))
                .map(|player| Run {
                    player,
                    lane: "race",
                    target: at.to_array(),
                })
        });
        if !read && runners.iter().any(Option::is_some) {
            self.data.pursuits.push(Pursuit {
                tick: self.tick,
                cause,
                reaction_ticks: age,
                runners,
            });
            self.box_play = Some(Phase::Loose {
                hit,
                cause,
                read: true,
            });
        }
        runners
    }

    pub(super) fn box_duty(&self, i: usize, chaser: Option<Run>) -> Option<(&'static str, V)> {
        if self.trial.is_some() || self.owner.is_some() {
            return None;
        }
        if let Some(Phase::Rebound(state)) = self.box_play
            && !i.is_multiple_of(self.field.n)
        {
            return self.rebound_duty(state, i, chaser);
        }
        if let Some(order) = self.challenge_duty(i) {
            return Some(order);
        }
        if self.full_physics && i.is_multiple_of(self.field.n) && self.pilot[i].is_none() {
            if let Some(at) = self.header_position(i) {
                return Some(("keeper", at));
            }
            // If the keeper cannot claim the cross, set on the angle of the
            // expected first contact while the service is still in flight.
            if let Some(Phase::Service(index)) = self.box_play
                && let Some(runs) = self.data.box_runs.get(index)
                && i / self.field.n != runs.receiver / self.field.n
                && self.high_ball.is_none()
                && self.tick >= runs.tick + 14
                && self.tick < runs.tick + 2 * HZ
                && let Some(primary) = runs
                    .lanes
                    .iter()
                    .flatten()
                    .find(|r| r.player == runs.receiver)
            {
                let d = self.field.dir(i / self.field.n);
                let at = V::from_array(primary.target);
                let depth = self.field.z + at.dot(d);
                let step = (depth * 0.23).clamp(0.82, 2.05);
                let x = (at.x * (step / depth.max(1.) + 0.075)).clamp(-2.65, 2.65);
                return Some(("keeper", -d * (self.field.z - step) + V::X * x));
            }
        }
        let role = match self.box_play? {
            Phase::Service(index) => {
                let runs = &self.data.box_runs[index];
                if i == runs.receiver {
                    return None;
                }
                let r = *runs.lanes.iter().flatten().find(|a| a.player == i)?;
                if let Some(checks) = runs.checks
                    && let Some(check) = checks.iter().flatten().find(|c| c.player == i)
                    && self.tick.saturating_sub(runs.tick) < check.release_ticks
                {
                    return Some((r.lane, V::from_array(check.turn)));
                }
                r
            }
            Phase::Loose { .. } => chaser.filter(|c| c.player == i)?,
            _ => return None,
        };
        Some((role.lane, V::from_array(role.target)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_onside_support_runners_keep_separate_lanes_on_both_flanks() {
        for flank in [1., -1.] {
            for half in [0, 1] {
                let mut m = super::super::tests::open_play();
                m.field.half = half;
                m.last = 10;
                m.owner = None;
                m.pending = Some(9);
                m.offside = 1 << 8;
                m.pilot[7] = Some(Command::default());
                let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
                let d = m.field.dir(0);
                let from = d * (m.field.z - 11.) + V::X * flank * 22. + UP * R;
                let to = d * (m.field.z - 6.) + V::X * flank * 3. + UP * 1.5;
                let ball = &mut w.bodies[id];
                ball.set_linvel(setpiece::launch(from, to, 1.3, V::ZERO), true);
                m.start_runs(from, ball, 9);
                let [near, far, spot] = m.data.box_runs[0].lanes.map(Option::unwrap);
                assert_eq!(near.player, 9);
                assert_ne!(far.player, spot.player);
                assert!(V::from_array(far.target).x * flank < -3.);
                assert!(V::from_array(spot.target).dot(d) < m.field.z - 10.);
                for run in [far, spot] {
                    assert!(![0, 7, 8, 9, 10].contains(&run.player));
                    assert!(V::from_array(run.target).distance(flat(to)) > 3.);
                    m.plan(from, ball.linvel());
                    assert_eq!(m.roles[run.player], run.lane);
                    assert_eq!(m.targets[run.player].to_array(), run.target);
                }
            }
        }
    }

    #[test]
    fn a_rebound_reassigns_both_teams_only_after_the_reaction_delay() {
        let mut m = super::super::tests::open_play();
        m.owner = None;
        m.crossing = Some(1.);
        m.box_play = Some(Phase::Volley(m.tick));
        m.deflected("parry");
        assert!(m.crossing.is_none());
        let p = UP * 0.6;
        m.tick += 7;
        assert_eq!(m.pursue(p, V::X), [None; 2]);
        m.tick += 1;
        let first = m.pursue(p, V::X * 12.).map(Option::unwrap);
        assert!(first[0].target[0] > 2. && first[0].target == first[1].target);
        assert!(first[0].player < 11 && first[1].player > 11);
        m.pilot[first[0].player] = Some(Command::default());
        m.offside = 1 << first[1].player;
        m.tick += 6;
        let second = m.pursue(p, -V::X * 12.).map(Option::unwrap);
        for team in 0..2 {
            assert_ne!(first[team].player, second[team].player);
            assert!(second[team].target[0] < -2.);
        }
        assert_eq!(m.data.pursuits.len(), 1);
        m.deflected("block");
        assert_eq!(m.pursue(p, V::ZERO), [None; 2]);
        m.tick += 12;
        m.pursue(p, V::ZERO);
        assert_eq!(m.data.pursuits[1].cause, "block");
        m.tick += 3 * HZ;
        assert_eq!(m.pursue(p, V::ZERO), [None; 2]);
        assert!(m.box_play.is_none());
    }

    #[test]
    fn a_header_lays_the_ball_off_for_a_volley_and_a_new_race_after_the_save() {
        let game = excerpt(
            Options {
                size: 11,
                seconds: 300,
                blue: Style::Wide,
                red: Style::Wide,
                seed: 425,
                ..Default::default()
            },
            195,
            7,
            [None, None],
        )
        .unwrap();
        let data = game.outcome;
        let [first, next] = [data.pursuits[0], data.pursuits[1]];
        assert_eq!((first.cause, next.cause), ("header", "parry"));
        let finisher = first.runners[0].unwrap().player;
        let shot = data.contacts.iter().find(|h| h.tick > first.tick).unwrap();
        assert_eq!((shot.player, shot.action), (finisher, "shot"));
        assert!(
            data.contacts
                .iter()
                .any(|h| h.tick == next.tick - next.reaction_ticks && h.action == "parry")
        );
        assert!(data.contacts.iter().any(|h| h.tick > next.tick
            && h.player == next.runners[1].unwrap().player
            && h.action == "trap"));
        assert!(
            !data
                .events
                .iter()
                .any(|e| e.tick >= first.tick && e.tick <= next.tick && e.kind == "second_ball")
        );
    }

    #[test]
    fn an_uncontested_catch_ends_the_run_instead_of_starting_a_race() {
        let g = excerpt(
            Options {
                size: 11,
                seconds: 300,
                blue: Style::Wide,
                red: Style::Wide,
                seed: 117,
                ..Default::default()
            },
            218,
            7,
            [None, None],
        )
        .unwrap();
        assert_eq!(g.outcome.box_runs.len(), 1);
        assert!(g.outcome.contacts.iter().any(|c| c.action == "catch"));
        assert!(g.outcome.pursuits.is_empty());
    }

    #[test]
    fn marked_runners_check_then_attack_the_posts_and_the_keeper_sets_on_the_cross() {
        for side in [-1., 1.] {
            for half in [0, 1] {
                let mut m = Match::new(Options {
                    size: 11,
                    full_physics: true,
                    ..Default::default()
                });
                m.field.half = half;
                m.tick = 120;
                m.last = 10;
                let f = m.field;
                let d = f.dir(0);
                let zones = f.zones(0, side);
                let from = d * (f.z - 10.) + V::X * side * 22. + UP * R;
                let to = zones[2].1 + UP * 1.5;
                m.pilot[1..7].fill(Some(Command::default()));
                for j in 0..2 {
                    let pos = zones[j].1 - d * 4.;
                    m.players[7 + j] = Runner::new(pos, d, 0);
                    m.players[13 + j] = Runner::new(pos + d, -d, 0);
                }
                let (mut w, id) = setup_pitch(Cross::default(), Some(f.z));
                let ball = &mut w.bodies[id];
                ball.set_linvel(setpiece::launch(from, to, 1.48, V::ZERO), true);
                m.start_runs(from, ball, 9);
                let runs = m.data.box_runs[0];
                let checks = runs.checks.unwrap();
                assert_eq!(m.data.mechanics.full.as_ref().unwrap().check_runs, 2);
                assert!(m.box_duty(11, None).is_none());
                m.tick += 14;
                let (role, wait) = m.box_duty(11, None).unwrap();
                assert_eq!(role, "keeper");
                assert!(wait.x * side > 0. && (0.8..2.1).contains(&(f.z - wait.dot(d))));
                assert!(m.box_duty(9, None).is_none());
                for k in [0, 1] {
                    let run = runs.lanes[k].unwrap();
                    let check = checks[k].unwrap();
                    let dest = V::from_array(run.target);
                    let start = m.players[run.player].pos;
                    m.tick = runs.tick + 1;
                    let (_, turn) = m.box_duty(run.player, None).unwrap();
                    assert!((turn - start).dot(dest - start) < 0.);
                    m.tick = runs.tick + check.release_ticks;
                    assert_eq!(m.box_duty(run.player, None), Some((run.lane, dest)));
                    assert!(m.check_run(run, 0.33, side, flat(to)).is_none());
                }
                m.deflected("block");
                assert!(m.box_duty(7, None).is_none());
                assert!(m.box_duty(11, None).is_none());
            }
        }
    }
}
