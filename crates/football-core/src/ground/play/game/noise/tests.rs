use super::*;

fn fixture() -> Match {
    let mut m = Match::new(Options {
        size: 11,
        match_tuning: true,
        seed: 42,
        ..Default::default()
    });
    let p = F * (m.field.z - 12.);
    m.dead = None;
    m.owner = Some(1);
    m.tick = 120;
    m.sight.0 = p + UP * R;
    m.players[1] = Runner::new(p - F * 0.30, F, 0);
    for i in m.field.ids(1) {
        m.players[i] = Runner::new(F * (m.field.z - 1.), -F, 0);
    }
    m
}

fn sample(m: &Match) -> (V, f32, f32) {
    m.shot_execution(1, m.sight.0, F, 26., 3., 0)
}

// RMS angular deviation in radians from the same prescribed shot.
fn spread(m: &mut Match) -> (f32, f32) {
    let (mut y, mut p) = (0., 0.);
    for seed in 1..=512 {
        m.noise = Noise::new(seed);
        let (d, speed, lift) = sample(m);
        y += d.x.atan2(d.dot(F)).powi(2);
        p += (lift.atan2(speed) - 3f32.atan2(26.)).powi(2);
    }
    ((y / 512.).sqrt(), (p / 512.).sqrt())
}

#[test]
fn closing_challenge_matters_but_removed_opponent_does_not() {
    let mut m = fixture();
    let open = spread(&mut m);
    m.players[12].pos = m.players[1].pos + V::X * 2.;
    m.players[12].vel = V::X * 7.;
    let leaving = spread(&mut m);
    m.players[12].vel = -V::X * 7.;
    let closing = spread(&mut m);
    assert!(closing.0 > leaving.0 && leaving.0 > open.0);
    assert!(closing.1 > leaving.1 && leaving.1 > open.1);
    m.field.out |= 1 << 12;
    assert_eq!(spread(&mut m), open);
    println!(
        "A127 yaw/pitch RMS (rad) clean {open:.4?}, retreat {leaving:.4?}, closing {closing:.4?}"
    );
}

#[test]
fn narrow_angle_and_across_body_run_add_symmetric_uncertainty() {
    let mut m = fixture();
    let clean = spread(&mut m);
    m.sight.0.x = 15.;
    let wide = spread(&mut m);
    m.sight.0.x = -15.;
    assert_eq!(spread(&mut m), wide);
    assert!(wide.0 > 1.5 * clean.0 && wide.1 > clean.1);
    m.sight.0.x = 0.;
    m.players[1].vel = F * 7.;
    let straight = spread(&mut m);
    m.players[1].vel = V::X * 7.;
    let across = spread(&mut m);
    assert!(across.0 > 1.5 * straight.0 && across.1 > straight.1);
}

#[test]
fn lost_balance_and_unloaded_opposite_leg_disturb_elevation() {
    let mut m = fixture();
    let clean = spread(&mut m);
    m.players[1].balance = 0.2;
    assert!(spread(&mut m).1 > clean.1 * 1.5);
    m.players[1].balance = 1.;
    m.players[1].toes[0].y += 0.20;
    assert_eq!(spread(&mut m), clean);
    m.players[1].toes[1].y += 0.20;
    assert!(spread(&mut m).1 > clean.1 * 1.5);
}

#[test]
fn no_energy_gain_or_reversed_strike_even_if_all_factors_stack() {
    let mut m = fixture();
    m.players[1].balance = 0.;
    m.players[1].vel = V::X * 9.;
    m.players[12].pos = m.players[1].pos;
    m.sight.0.x = 18.;
    for t in 0..512 {
        m.tick = t;
        let (d, speed, lift) = sample(&m);
        assert!(d.dot(F) > 0.88 && speed > 20.);
        assert!(((d * speed + UP * lift).length() - 26f32.hypot(3.)).abs() < 1e-5);
    }
}

#[test]
fn dispersion_is_independent_of_future_kick_draws() {
    let mut m = fixture();
    let mut control = m.noise;
    let first = sample(&m);
    assert_eq!(sample(&m), first);
    m.tick += 1;
    assert_ne!(sample(&m), first);
    assert_eq!(m.noise.kick(F, 12.), control.kick(F, 12.));
    m.noise = Noise::new(0);
    assert_eq!(sample(&m), (F, 26., 3.));
}

fn strike(mut m: Match, kind: &'static str, aim: f32) -> (V, V, bool) {
    let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
    let ball = &mut world.bodies[id];
    ball.set_translation(m.sight.0, true);
    ball.set_linvel(V::ZERO, true);
    ball.set_angvel(V::ZERO, true);
    let plan = Plan {
        kind,
        target: F * m.field.z + V::X * aim,
        receiver: None,
    };
    let hit = ankle::Sweep {
        foot: 0,
        normal: F,
        velocity: F * 7.,
    };
    m.kick_contact(ball, 1, plan, Some(hit));
    let (v, w) = (ball.linvel(), ball.angvel());
    for _ in 0..120 {
        flight::prepare(&mut world.bodies[id]);
        world.step();
        let p = world.bodies[id].translation();
        if p.dot(F) >= m.field.z + R {
            return (v, w, p.x.abs() < 3.66 && p.y < 2.44);
        }
    }
    (v, w, false)
}

#[test]
fn tuning_respects_pilot_chip_pass_and_seed_zero() {
    let run = |tuned, pilot, chip, kind, seed| {
        let mut m = fixture();
        m.match_tuning = tuned;
        m.noise = Noise::new(seed);
        if pilot {
            m.pilot[1] = Some(Command {
                act: Act::Shot,
                ..Default::default()
            });
        }
        if chip {
            m.players[11].pos = F * (m.field.z - 6.);
            m.tick = (1..1000)
                .find(|&t| skills::chance(t, 1, 47) < 0.55)
                .unwrap();
            assert!(m.chip(1, flat(m.sight.0), F).is_some());
        }
        strike(m, kind, 2.3)
    };
    for (pilot, chip, kind, seed) in [
        (true, false, "shot", 21),
        (false, true, "shot", 21),
        (false, false, "pass", 21),
        (false, false, "shot", 0),
    ] {
        assert_eq!(
            run(true, pilot, chip, kind, seed),
            run(false, pilot, chip, kind, seed)
        );
    }
    assert_ne!(
        run(true, false, false, "shot", 21).0,
        run(false, false, false, "shot", 21).0
    );
}

#[test]
fn ankle_and_free_flight_show_more_misses_when_rushed() {
    let hits = |tuned, rushed| {
        (1..=64)
            .flat_map(|seed| [(seed, -2.3), (seed, 2.3)])
            .filter(|&(seed, aim)| {
                let mut m = fixture();
                m.match_tuning = tuned;
                m.noise = Noise::new(seed);
                if rushed {
                    m.players[12].pos = m.players[1].pos + V::X;
                    m.players[1].vel = V::X * 5.;
                    m.players[1].balance = 0.7;
                }
                strike(m, "shot", aim).2
            })
            .count()
    };
    let clean = hits(true, false);
    let old = hits(false, true);
    let rushed = hits(true, true);
    println!("A127 on frame from 12 m /128: clean {clean}, rushed {rushed}, A123 rushed {old}");
    assert!(clean > 90 && rushed > 0 && rushed + 16 < clean && rushed < old);
}
