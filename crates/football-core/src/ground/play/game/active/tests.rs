use super::*;

fn config() -> Options {
    Options {
        active_body: true,
        ..Default::default()
    }
}

fn ground() -> Input {
    Input {
        runner: Runner::new(V::ZERO, F, 0),
        support: 1.,
        fatigue: 0.,
        grit: 1.,
        airborne: false,
        descent: 0.,
        phase: None,
        power: 0.,
        can_fall: true,
        full: false,
        axis: F,
        swing: F,
    }
}

#[test]
fn aerial_impulses_conserve_momentum_and_do_not_pull_apart() {
    let mut a = ground().runner;
    let mut b = Runner::new(V::X * 0.24, -F, 1);
    a.vel = V::X * 4. + F;
    b.vel = -V::X * 2.;
    let total = |u: V, v: V| u * mass(1) + v * mass(2);
    let p = total(a.pos, b.pos);
    let v = total(a.vel, b.vel);
    assert!(collide(1, 2, &mut a, &mut b));
    assert!(total(a.pos, b.pos).distance(p) < 1e-4);
    assert!(total(a.vel, b.vel).distance(v) < 1e-4);
    assert!((a.pos.distance(b.pos) - duel::WIDTH).abs() < 1e-5);
    assert!((a.vel.x - b.vel.x).abs() < 1e-5);
    assert_eq!(flat(a.vel).dot(F), 1.);
    assert!(a.vel.x.abs() < 2.);
    a.vel = -V::X;
    b.vel = V::X;
    b.pos = a.pos + V::X * 0.2;
    assert!(collide(1, 2, &mut a, &mut b));
    assert_eq!((a.vel, b.vel), (-V::X, V::X));
}

#[test]
fn supporting_leg_and_fatigue_change_recovery() {
    let mut stats = Stats::default();
    let mut d = Drive::default();
    d.impact(1, 2, V::X * 2.4, 0.);
    let mut tired = d;
    d.step(ground(), &mut stats);
    tired.step(
        Input {
            fatigue: 1.,
            ..ground()
        },
        &mut Stats::default(),
    );
    assert!(tired.strength < d.strength);
    assert!(tired.trunk.v.length() > d.trunk.v.length());
    assert_eq!(stats.steps, 1);
    assert!(d.trunk.q.x > 0. && d.neck.q.x < 0. && d.arms[0].v.x < 0.);
    let mut reach = 0_f32;
    for _ in 0..180 {
        d.step(ground(), &mut stats);
        for j in 0..2 {
            reach = reach.max(d.foot_offset(j).length());
        }
    }
    assert!((0.12..0.23).contains(&reach));
    assert_eq!(stats.falls, 0);
    assert!(d.weight() < 0.01);
    assert_eq!(d.foot_offset(0), V::ZERO);
    assert_eq!(d.foot_offset(1), V::ZERO);
}

#[test]
fn landing_can_collapse_only_after_touchdown_and_recovers_from_ground() {
    let mut m = Match::new(config());
    let i = 4;
    m.tick = 100;
    m.players[i].balance = 0.2;
    m.jump[i] = Some(25);
    m.body_impact(i, 10, V::X * 3.);
    m.advance_drives(UP * 2.);
    assert!(m.drives[i].air && !m.drives[i].down());
    assert_eq!(m.drives[i].support, 0.);
    let mut braced = false;
    let mut rising = false;
    for tick in 101..390 {
        m.tick = tick;
        m.advance_drives(UP * 2.);
        let d = m.drives[i];
        assert!(d.neck.q.length() <= 0.321 && d.trunk.q.length() <= 1.521);
        if d.down() {
            assert!(m.recovery[i] > tick);
            assert!(m.jump[i].is_none());
        }
        if matches!(d.recovery, Recovery::Braced { .. }) {
            let pose = m.pose(i);
            assert!(pose.points[2].y < 0.32 && pose.points[5].y < 0.08);
            braced = true;
        }
        rising |= matches!(d.recovery, Recovery::Rising);
    }
    let stats = m.data.mechanics.active.unwrap();
    assert_eq!(
        (
            stats.airborne_impacts,
            stats.landings,
            stats.falls,
            stats.stood_up
        ),
        (1, 1, 1, 1)
    );
    assert!(braced && rising && !m.drives[i].down());
}

fn strike(power: Power) -> Contact {
    let mut m = Match::new(config());
    let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
    m.players[6] = Runner::new(F * 12. + V::X * 8., F, 0);
    m.jump[6] = Some(64);
    m.pilot[6] = Some(Command {
        power,
        ..Default::default()
    });
    for tick in 64..100 {
        m.tick = tick;
        m.advance_drives(UP * 2.);
    }
    let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
    m.tick = 100;
    m.advance_drives(UP * 2.);
    let now = m.pose(6);
    let velocity = (now.points[0] - old[6].points[0]) / DT;
    let center = old[6].points[0].lerp(now.points[0], 0.5);
    let start = center + F * (R + 0.145);
    let ball = &mut world.bodies[id];
    ball.set_translation(start - F * 0.06, true);
    ball.set_linvel(-F * 7.2, true);
    ball.set_angvel(V::ZERO, true);
    let before = m.drives[6].neck.v;
    assert!(m.contacts(ball, start, &old).is_none());
    let c = m.data.contacts[0];
    assert_eq!((c.player, c.action), (6, "header"));
    assert!((c.fraction - 0.5).abs() < 0.001);
    let v = V::from_array(c.before);
    let expected = v + c.heading.unwrap().impulse(v - velocity, F) / MASS;
    assert!(
        expected.distance(V::from_array(c.after)) < 0.001,
        "{:?} vs {:?}",
        expected,
        c.after
    );
    assert_eq!(m.data.mechanics.active.unwrap().recoils, 1);
    assert!(m.drives[6].neck.v.dot(F) < before.dot(F));
    c
}

#[test]
fn forehead_uses_swept_motion_once_then_transmits_recoil() {
    let soft = strike(Power::Soft);
    let hard = strike(Power::Hard);
    assert!(hard.heading.unwrap().drive_mps > soft.heading.unwrap().drive_mps + 0.5);
    assert!(V::from_array(hard.after).dot(F) > V::from_array(soft.after).dot(F) + 0.5);
}

#[test]
fn headless_and_recorded_outcomes_match_and_restart_clears_body_state() {
    assert!(
        simulate(
            Options {
                legacy_physics: true,
                ..config()
            },
            false
        )
        .is_err()
    );
    let c = Options {
        seconds: 30,
        seed: 96,
        ..config()
    };
    let game = simulate(c, true).unwrap();
    assert_eq!(game.outcome, simulate(c, false).unwrap().outcome);
    assert!(game.frames.iter().any(|f| !f.drives.is_empty()));
    assert!(game.frames.iter().all(|f| f.reactions.is_empty()));
    let mut m = Match::new(c);
    let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
    m.body_impact(2, 10, V::X * 2.);
    assert!(!m.drive_samples().is_empty());
    m.restart(Restart::new("kickoff", 0, V::ZERO), &mut world.bodies[id]);
    assert!(m.drive_samples().is_empty());
}

#[test]
fn a_fallen_player_cannot_volley_or_power_a_header_but_can_deflect_the_ball() {
    let mut m = Match::new(config());
    let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
    m.tick = 100;
    m.players[6] = Runner::new(F * 12. + V::X * 8., F, 0);
    m.players[6].balance = 0.1;
    m.volley = Some((6, 98));
    m.body_impact(6, 10, V::X * 5.);
    m.advance_drives(UP * 2.);
    assert!(m.drives[6].down());
    assert!(m.volley.is_none());
    assert!(!m.can_head(6, m.players[6].pos + UP * 1.7));
    let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
    let start = old[6].points[0] + F * (R + 0.145);
    let ball = &mut world.bodies[id];
    ball.set_translation(start - F * 0.06, true);
    ball.set_linvel(-F * 7.2, true);
    ball.set_angvel(V::ZERO, true);
    assert!(m.contacts(ball, start, &old).is_none());
    let c = m.data.contacts[0];
    assert_eq!((c.player, c.action), (6, "block"));
    assert!(c.heading.is_none() && m.owner.is_none());
    assert_ne!(c.before, c.after);
}

#[test]
fn airborne_runner_cannot_accelerate_towards_a_new_target() {
    let mut m = Match::new(config());
    m.tick = 101;
    m.players[6] = Runner::new(F * 12. + V::X * 8., F, 0);
    m.jump[6] = Some(80);
    m.targets[6] = m.players[6].pos - V::X * 4.;
    m.players[6].vel = V::X * 3.;
    let previous = m.players[6].pos;
    m.movement(V::ZERO, V::ZERO);
    assert_eq!(m.players[6].vel, V::X * 3.);
    assert!(m.players[6].pos.distance(previous + V::X * 3. * DT) < 1e-5);
}

#[test]
fn whistle_allows_recovery_but_a_restart_counts_an_interruption() {
    for wait in [false, true] {
        let mut m = Match::new(config());
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let restart = Restart::new("kickoff", 0, V::ZERO);
        m.tick = 100;
        m.players[6].balance = 0.1;
        m.body_impact(6, 10, V::X * 5.);
        m.advance_drives(UP * 2.);
        m.stop(restart, &mut world.bodies[id]);
        assert!(m.drives[6].down());
        if wait {
            for tick in 101..350 {
                m.tick = tick;
                m.settle(&mut world, id);
            }
            assert!(!m.drives[6].down());
        }
        m.restart(restart, &mut world.bodies[id]);
        let stats = m.data.mechanics.active.unwrap();
        assert_eq!(stats.falls, 1);
        assert_eq!(stats.stood_up, u32::from(wait));
        assert_eq!(stats.interrupted, u32::from(!wait));
    }
}

fn full_match() -> Match {
    Match::new(Options {
        full_physics: true,
        ..config()
    })
}

#[test]
fn run_up_converts_horizontal_speed_at_takeoff_then_gravity_alone_changes_height() {
    let mut m = full_match();
    m.tick = 8;
    for i in 1..=3 {
        m.players[i] = Runner::new(V::X * i as f32 * 3., F, 0);
        m.jump[i] = Some(m.tick);
    }
    m.players[2].vel = F * 5.;
    m.players[3].vel = V::X * 5.;
    m.advance_drives(UP * 2.);
    let speeds = [1, 2, 3].map(|i| m.drives[i].flight.unwrap().speed);
    assert!(speeds[1] > speeds[0]);
    assert_eq!(speeds[0], speeds[2]);
    assert!(m.players[2].vel.length() < 5.);
    assert!(
        (m.players[2].vel.length_squared() + speeds[1].powi(2) - 25. - speeds[0].powi(2)).abs()
            < 0.001
    );
    // Draining stamina after takeoff must not change the ballistic trajectory.
    m.data.fitness[2].energy = 0.;
    m.data.fitness[2].burst = 0.;
    let post = m.players[2].vel;
    for age in 1..=78 {
        m.tick += 1;
        m.advance_drives(UP * 2.);
        let t = age as f32 * DT;
        let expected = (speeds[1] * t - 4.905 * t * t).max(0.);
        assert_eq!(m.players[2].vel, post);
        assert!((m.jump_height(2) - expected).abs() < 1e-5);
        if expected > 0. {
            assert_eq!(m.drives[2].support, 0.);
        }
    }
    assert_eq!(m.jump_height(2), 0.);
    assert_eq!(m.data.mechanics.active.unwrap().landings, 3);
}

#[test]
fn multi_player_challenges_change_head_pose_without_counting_each_impact_as_another_jump() {
    let mut m = full_match();
    for i in [3, 8, 9] {
        m.players[i] = Runner::new(F * 5. + V::X * (i as f32), F, 0);
        m.jump[i] = Some(0);
    }
    m.advance_drives(UP * 2.);
    m.tick = 25;
    m.advance_drives(UP * 2.);
    let head = m.pose(3).points[0];
    m.body_impact(3, 8, V::X * 1.1);
    m.body_impact(3, 9, V::X * 1.2);
    m.body_impact(8, 3, -V::X * 1.1);
    m.body_impact(9, 3, -V::X * 1.2);
    let speed = m.drives[3].flight.unwrap().speed;
    for _ in 0..5 {
        m.tick += 1;
        m.advance_drives(UP * 2.);
    }
    let time = m.tick as f32 * DT;
    assert_eq!(m.jump_height(3), speed * time - 4.905 * time * time);
    assert!(m.drives[3].twist.abs() > 0.01);
    assert!(flat(m.pose(3).points[0] - head).length() > 0.01);
    assert_eq!(m.data.mechanics.full.unwrap().contested_jumps, 3);
    assert_eq!(m.data.mechanics.active.unwrap().airborne_impacts, 4);
}

#[test]
fn fall_direction_selects_palm_support_or_a_shoulder_roll_before_rising() {
    for (direction, rolling) in [(F, false), (-F, true), (V::X, true), (-V::X, true)] {
        let mut m = full_match();
        let i = 5;
        m.tick = 90;
        m.players[i] = Runner::new(V::ZERO, F, 0);
        m.players[i].balance = 0.1;
        m.body_impact(i, 9, direction * 5.);
        let mut braced = 0;
        let mut carried = false;
        let mut hip = 1.0_f32;
        let mut front = -1.0_f32;
        let mut first = None;
        for _ in 0..360 {
            m.tick += 1;
            m.advance_drives(UP * 2.);
            let pose = m.pose(i);
            let d = &m.drives[i];
            if let Recovery::Braced { .. } = d.recovery {
                braced += 1;
                let lead = usize::from(direction.dot(side(F)) < 0.);
                let palm = pose.points[5 + lead];
                assert!(palm.y < 0.08);
                if braced < 6 {
                    assert!(first.get_or_insert(palm).distance(palm) < 0.001);
                }
                carried |= pose.points[6 - lead].y > 0.20;
                hip = hip.min(pose.points[2].y);
                front = front.max((pose.points[1] - pose.points[2]).dot(F));
                assert!(pose.points[0].y > 0.11);
                assert_eq!(d.sample(i).unwrap().roll, rolling);
            }
        }
        assert_eq!(m.data.mechanics.full.unwrap().rolls, u32::from(rolling));
        assert_eq!(m.data.mechanics.active.unwrap().stood_up, 1);
        assert!(hip < 0.28 && braced >= 24 && !m.drives[i].down());
        assert_eq!(carried, rolling);
        if rolling {
            assert!(braced > 36 && front > -0.25);
        }
    }
}

fn landing_after(dv: V, down: [bool; 2], enabled: bool) -> Match {
    let mut m = Match::new(Options {
        full_physics: true,
        contact_physics: enabled,
        ..config()
    });
    let i = 3;
    m.jump[i] = Some(10);
    m.players[i] = Runner::new(V::ZERO, F, 0);
    m.skills[i].grit = 1.;
    for tick in 10..=90 {
        m.tick = tick;
        if tick == 69 {
            assert!(m.jump_height(i) > 0.);
            m.body_impact(i, 9, dv);
        }
        for (j, loaded) in down.into_iter().enumerate() {
            if tick > 10 && !loaded {
                m.players[i].toes[j].y = FLOOR + 0.08;
            }
        }
        m.advance_drives(UP * 4.);
        if m.data
            .mechanics
            .active
            .as_ref()
            .is_some_and(|s| s.landings > 0)
        {
            return m;
        }
        assert!(!m.drives[i].down());
    }
    panic!("no landing")
}

#[test]
fn contact_landing_uses_impulse_direction_and_actual_support() {
    for j in 0..2 {
        let dir = side(F) * sign(j);
        let mut single = landing_after(dir * 2.2, [j != 0, j != 1], true);
        let double = landing_after(dir * 2.2, [true; 2], true);
        for (m, count) in [(&single, 1), (&double, 0)] {
            let d = m.drives[3];
            let s = m.data.mechanics.active.as_ref().unwrap();
            println!(
                "single={count} margin={} balance={} steps={}",
                d.margin, m.players[3].balance, s.landing_steps
            );
            assert_eq!(
                (s.impact_landings, s.single_foot_landings, s.landing_steps),
                (1, count, 1)
            );
            let Recovery::Step { leg, offset, .. } = d.recovery else {
                panic!("missing step")
            };
            assert_eq!(leg, j);
            assert!((0.10..0.221).contains(&offset.dot(dir)));
            assert_eq!(m.players[3].vel, V::ZERO);
        }
        assert!(single.players[3].balance < double.players[3].balance);
        assert!(single.drives[3].margin < double.drives[3].margin);
        single.jump[3] = None;
        single.players[3].toes[j].y = FLOOR;
        for _ in 0..120 {
            single.tick += 1;
            single.advance_drives(UP * 4.);
        }
        assert!(matches!(single.drives[3].recovery, Recovery::Free));
        assert_eq!(single.data.mechanics.active.unwrap().impact_landings, 1);
    }
}

#[test]
fn clean_jump_and_legacy_mode_do_not_charge_landing_balance() {
    for m in [
        landing_after(V::ZERO, [true; 2], true),
        landing_after(side(F) * 2.2, [true; 2], false),
    ] {
        let s = m.data.mechanics.active.unwrap();
        assert_eq!((s.landings, s.impact_landings, s.landing_steps), (1, 0, 0));
        if s.impacts == 0 {
            assert_eq!(m.players[3].balance, 1.);
        }
    }
}

#[test]
fn touchdown_requires_a_loaded_ankle_and_expires_without_one() {
    let mut d = Drive::default();
    let mut stats = Stats::default();
    d.record_turn(V::X * 2., 0.);
    let mut cmd = ground();
    cmd.airborne = true;
    for _ in 0..30 {
        assert!(d.touchdown(&cmd, &mut stats).is_none());
    }
    cmd.airborne = false;
    cmd.runner.active = 0;
    cmd.runner.cooldown = 0.1;
    cmd.runner.toes[1].y = FLOOR + 0.05;
    let mut expired = d;
    for _ in 0..12 {
        assert!(expired.touchdown(&cmd, &mut stats).is_none());
    }
    assert!(d.touchdown(&cmd, &mut stats).is_none());
    cmd.runner.toes[1].y = FLOOR;
    assert!(expired.touchdown(&cmd, &mut stats).is_none());
    assert_eq!(d.touchdown(&cmd, &mut stats).unwrap().down, [false, true]);
    assert!(d.touchdown(&cmd, &mut stats).is_none());
    assert_eq!(stats.impact_landings, 1);
}

#[test]
fn opposing_torques_cancel_and_yaw_pivots_about_the_planted_foot() {
    let mut d = Drive::default();
    d.record_turn(F, 3.);
    d.record_turn(-F, -3.);
    assert!(d.momentum.is_none());
    let offsets = [0, 1].map(|j| {
        let mut cmd = ground();
        cmd.runner.toes[j].y = FLOOR + 0.05;
        d.record_turn(V::ZERO, 3.);
        d.touchdown(&cmd, &mut Stats::default())
            .unwrap()
            .offset
            .dot(F)
    });
    assert!(offsets[0].abs() > 0.005 && (offsets[0] + offsets[1]).abs() < 1e-6);
}

#[test]
fn severe_contact_waits_for_support_before_collapse_or_restart() {
    let dir = side(F);
    let mut m = landing_after(dir * 3.5, [false; 2], true);
    let i = 3;
    let pending = m.drives[i];
    assert!(pending.momentum.is_some());
    m.reset_drives();
    assert!(m.drives[i].momentum.is_none());
    m.drives[i] = pending;
    m.players[i].balance = 0.36;
    for _ in 0..5 {
        m.tick += 1;
        m.advance_drives(UP * 4.);
        assert!(matches!(m.drives[i].recovery, Recovery::Free));
        assert_eq!(m.players[i].balance, 0.36);
    }
    m.players[i].toes[1].y = FLOOR;
    m.tick += 1;
    m.advance_drives(UP * 4.);
    let Recovery::Falling { dir: lean } = m.drives[i].recovery else {
        panic!("expected loss of support")
    };
    assert!(lean.dot(dir) > 0.90);
    assert!(m.recovery[i] > m.tick);
    let s = m.data.mechanics.active.unwrap();
    assert_eq!(
        (s.impact_landings, s.single_foot_landings, s.falls, s.steps),
        (1, 1, 1, 0)
    );
}

#[test]
fn the_trunk_swings_towards_the_target_only_when_opted_in() {
    let lean = |flag: u16, x: f32| {
        let mut m = Match::new(Options {
            contact_physics: true,
            ..Default::default()
        });
        m.aerial_ai = [flag; 2];
        m.field.half = 0;
        let d = m.field.dir(0);
        m.players[6] = Runner::new(d * (m.field.z - 5.), d, 0);
        m.jump[6] = Some(64);
        m.pilot[6] = Some(Command {
            power: Power::Hard,
            aim: Aim::new(x, 0.),
            ..Default::default()
        });
        let p = m.players[6].pos + UP * 2.;
        m.sight = (p, -d * 12.);
        let mut side = 0_f32;
        let mut most = 0_f32;
        for tick in 64..100 {
            m.tick = tick;
            m.lock_aims();
            m.advance_drives(p);
            let q = m.drives[6].trunk.q;
            side += q.x * d.z;
            most = most.max(q.length());
        }
        (side, most)
    };
    let (l, r) = (lean(128, -1.), lean(128, 1.));
    assert!(
        (l.0 + r.0).abs() < 0.02 && (l.0 - r.0).abs() > 0.01,
        "{l:?} {r:?}"
    );
    for x in [-1., 1.] {
        assert!(lean(0, x).0.abs() < (l.0 - r.0).abs() * 0.1);
        // No more swing than straight ahead.
        assert!((lean(128, x).1 - lean(0, x).1).abs() < 0.02);
    }
}
