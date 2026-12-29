//! Shoulder contact between opposing outfield jumpers in live play.
//! Resolve the pair at the root. The caller passes each resulting change
//! in velocity to the torso drive and landing balance once, as usual.
use super::*;

pub(in super::super) fn duel(
    [(i, a), (j, b)]: [(usize, &mut Runner); 2],
    heights: [f32; 2],
    offset: u32,
) -> bool {
    let n = (b.pos - a.pos).normalize_or(V::X);
    let rel = flat(a.vel - b.vel);
    let closing = rel.dot(n);
    // The inelastic part also splits overlap correction by inverse mass.
    if !active::collide(i, j, a, b) {
        return false;
    }
    if closing <= 0. {
        return true;
    }

    // A shoulder presents a stiffer surface than a turned back. Staggered
    // takeoffs reduce the common contact patch and increase vertical slip.
    let shoulder = |r: &Runner| side(r.face).dot(n).abs() * r.balance;
    let alignment = (shoulder(a) * shoulder(b)).sqrt();
    let overlap = (1. - (heights[0] - heights[1]).abs() / 0.48).clamp(0., 1.);
    // Same launch speed approximation: g * |delta time|. No vertical
    // impulse or extra lift is applied to the ballistic jump trajectories.
    let slip = 9.81 * DT * offset as f32;
    let contact = overlap * alignment / (1. + slip * 0.4);
    let restitution = 0.035 + 0.115 * contact;
    let friction = 0.09 + 0.17 * contact;

    // The vertical component consumes part of the Coulomb friction cone.
    // Limit the horizontal correction to stick without reversing the slip.
    let tangent = rel - n * closing;
    let limit = friction * (1. + restitution) * closing;
    let speed = (tangent.length_squared() + slip * slip).sqrt().max(1e-6);
    let correction = n * (restitution * closing) + tangent * (limit / speed).min(1.);
    let (ma, mb) = (active::mass(i), active::mass(j));
    a.vel -= correction * (mb / (ma + mb));
    b.vel += correction * (ma / (ma + mb));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Runner, Runner) {
        let mut a = Runner::new(-V::X * 0.25, F, 0);
        let mut b = Runner::new(V::X * 0.25, F, 0);
        a.vel = V::X * 2. + F * 1.5;
        b.vel = -V::X * 2. - F * 1.5;
        (a, b)
    }

    #[test]
    fn oblique_impulses_preserve_momentum_and_remove_relative_energy() {
        let (ma, mb) = (active::mass(2), active::mass(16));
        let energy = |a: Runner, b: Runner| {
            0.5 * (ma * a.vel.length_squared() + mb * b.vel.length_squared())
        };
        let total = |a: V, b: V| a * ma + b * mb;
        for offset in [0, 8, 24, 48] {
            for slide in [0., 0.05, 1., 4., -5.] {
                for speed in [0.01, 1., 4., 6.] {
                    let (mut a, mut b) = pair();
                    a.vel = V::X * speed + F * slide;
                    b.vel = -V::X * speed;
                    let center = total(a.pos, b.pos);
                    let momentum = total(a.vel, b.vel);
                    let before = energy(a, b);
                    assert!(duel([(2, &mut a), (16, &mut b)], [0.25, 0.39], offset));
                    assert!(total(a.pos, b.pos).distance(center) < 1e-4);
                    assert!(total(a.vel, b.vel).distance(momentum) < 2e-4);
                    assert!(energy(a, b) <= before + 1e-4);
                    assert!((a.pos.distance(b.pos) - duel::WIDTH).abs() < 1e-5);
                    assert!((a.vel - b.vel).dot(F) * slide >= -1e-5);
                    assert_eq!((a.vel.y, b.vel.y), (0., 0.));
                }
            }
        }
    }

    #[test]
    fn turning_away_and_late_takeoff_reduce_shoulder_rebound() {
        let trial = |face, heights, offset| {
            let (mut a, mut b) = pair();
            b.face = face;
            assert!(duel([(2, &mut a), (16, &mut b)], heights, offset));
            ((b.vel - a.vel).x, (a.vel - b.vel).dot(F))
        };
        let level = trial(F, [0.35; 2], 0);
        for other in [
            trial(V::X, [0.35; 2], 0),
            trial(F, [0.10, 0.40], 0),
            trial(F, [0.35; 2], 25),
        ] {
            assert!(level.0 > other.0 && level.1 < other.1);
        }
        assert!((level.0 - 0.60).abs() < 0.001);
        assert!((level.1 - 1.804).abs() < 0.001);
    }

    #[test]
    fn the_lighter_body_changes_velocity_more_and_swapping_order_is_symmetric() {
        let (mut a, mut b) = pair();
        let (mut c, mut d) = (a, b);
        assert!(duel([(1, &mut a), (15, &mut b)], [0.19, 0.38], 12));
        assert!(duel([(15, &mut d), (1, &mut c)], [0.38, 0.19], 12));
        assert!(a.vel.distance(c.vel) < 1e-5 && b.vel.distance(d.vel) < 1e-5);
        let (start, end) = pair();
        let ratio = a.vel.distance(start.vel) / b.vel.distance(end.vel);
        assert!((ratio - active::mass(15) / active::mass(1)).abs() < 1e-5);
        assert!(ratio < 1.);
    }

    #[test]
    fn separation_and_clear_air_do_not_pull_runners_together() {
        let (mut a, mut b) = pair();
        let old = (a.vel, b.vel);
        b.pos = V::X;
        assert!(!duel([(1, &mut a), (15, &mut b)], [0.35; 2], 0));
        assert_eq!((a.vel, b.vel), old);
        b.pos = V::X * 0.25;
        (a.vel, b.vel) = (old.1, old.0);
        assert!(duel([(1, &mut a), (15, &mut b)], [0.35; 2], 0));
        assert_eq!((a.vel, b.vel), (old.1, old.0));
    }

    // Use the same movement -> body_impact -> absorb -> advance_drives path
    // as an actual match. The two jumpers meet away from the other players.
    fn flight(live: bool, delay: u32, gap: f32) -> Match {
        let mut m = Match::new(Options {
            size: 11,
            calibrated: true,
            ..Default::default()
        });
        m.live_control = live;
        for (i, r) in m.players.iter_mut().enumerate() {
            *r = Runner::new(V::new(i as f32 * 2. - 21., 0., 22.), F, 0);
            m.targets[i] = r.pos;
        }
        let p = UP * 2.8;
        m.sight = (p, V::ZERO);
        for (i, s) in [(1, -1.), (15, 1.)] {
            m.players[i] = Runner::new(V::X * s * gap * 0.5, F, 0);
            m.skills[i].grit = 1.;
        }
        for t in 64..100 {
            m.tick = t;
            if t == 64 {
                m.jump[1] = Some(t);
            }
            if t == 64 + delay {
                m.jump[15] = Some(t);
            }
            m.advance_drives(p);
        }
        for (i, s) in [(1, -1.), (15, 1.)] {
            let r = &mut m.players[i];
            r.vel = -s * (V::X * 2. + F * 1.5);
            r.pos -= r.vel * DT;
        }
        if m.jump[15].is_none() {
            // Prevent the ordinary free-ball reflex from starting a second
            // jump during the grounded-player control trial.
            m.pilot[15] = Some(Command {
                jump: Jump::Stay,
                ..Default::default()
            });
        }
        for t in 100..=109 {
            m.tick = t;
            assert!(m.movement(p, V::ZERO).is_none());
        }
        m
    }

    #[test]
    fn a_duel_changes_torso_pose_drift_and_landing_balance_without_boosting_lift() {
        let mut live = flight(true, 0, 0.50);
        let mut base = flight(false, 0, 0.50);
        let staggered = flight(true, 18, 0.50);
        let gap = |m: &Match| m.players[15].pos.x - m.players[1].pos.x;
        assert!(gap(&live) > gap(&staggered) && gap(&staggered) > gap(&base));
        assert_eq!(live.data.mechanics.full.as_ref().unwrap().air_duels, 1);
        assert_eq!(staggered.data.mechanics.full.as_ref().unwrap().air_duels, 1);
        assert_eq!(base.data.mechanics.full.as_ref().unwrap().air_duels, 0);
        assert_eq!(
            live.data.mechanics.full.as_ref().unwrap().contested_jumps,
            2
        );
        for i in [1, 15] {
            let trunk = |m: &Match| {
                let pose = m.pose(i);
                pose.points[1] - pose.points[2]
            };
            assert_eq!(live.jump_height(i), base.jump_height(i));
            let change = trunk(&live).distance(trunk(&base));
            assert!(change > 0.001);
            println!("player {i} torso change {change:.5} m");
        }
        println!(
            "separation at 75ms baseline {:.4}, staggered {:.4}, matched {:.4} m",
            gap(&base),
            gap(&staggered),
            gap(&live)
        );
        for m in [&mut live, &mut base] {
            for t in 110..=140 {
                m.tick = t;
                m.movement(UP * 2.8, V::ZERO);
            }
            assert_eq!(m.data.mechanics.active.as_ref().unwrap().landings, 2);
        }
        for i in [1, 15] {
            println!(
                "player {i} landing balance {:.4} vs {:.4}",
                live.players[i].balance, base.players[i].balance
            );
            assert!(live.players[i].balance < base.players[i].balance);
        }
    }

    #[test]
    fn a_grounded_opponent_cannot_trigger_the_two_jumper_response() {
        // The other player's planned start falls after the sample window.
        let live = flight(true, 50, 0.50);
        let base = flight(false, 50, 0.50);
        assert!(live.jump_height(1) > 0. && live.jump[15].is_none());
        assert_eq!(live.data.mechanics.full.as_ref().unwrap().air_duels, 0);
        for i in [1, 15] {
            assert_eq!(live.players[i].vel, base.players[i].vel);
            assert_eq!(live.players[i].balance, base.players[i].balance);
        }
    }

    #[test]
    fn unopposed_jump_is_identical_in_live_play() {
        let live = flight(true, 0, 4.);
        let base = flight(false, 0, 4.);
        for i in [1, 15] {
            assert_eq!(live.players[i].vel, base.players[i].vel);
            assert_eq!(live.players[i].balance, base.players[i].balance);
            assert_eq!(live.pose(i).points, base.pose(i).points);
        }
        assert_eq!(live.data.mechanics.full.unwrap().contested_jumps, 0);
    }
}
