//! Occupy three distinct lanes on the actual service, then release the
//! runners and read the ball again after each deflection.
use super::*;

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
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Pursuit {
    pub tick: u32,
    pub cause: &'static str,
    pub reaction_ticks: u32,
    pub runners: [Option<Run>; 2],
}

#[derive(Clone, Copy)]
pub(super) enum Phase {
    Service(BoxRuns),
    Volley(u32),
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
        let runs = BoxRuns {
            tick: self.tick,
            receiver,
            lanes,
        };
        self.box_play = Some(Phase::Service(runs));
        self.data.box_runs.push(runs);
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
            Some(Phase::Loose { hit, cause, read }) => (hit, cause, read),
            Some(Phase::Service(BoxRuns { tick, .. }) | Phase::Volley(tick)) => {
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
        let role = match self.box_play? {
            Phase::Service(runs) if i != runs.receiver => {
                *runs.lanes.iter().flatten().find(|a| a.player == i)?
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
}
