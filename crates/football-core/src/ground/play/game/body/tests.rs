use super::*;

// Intersect the live swept chest halfway between two physics ticks. Vary
// chest motion relative to the runner without moving the impact point.
#[derive(Clone, Copy)]
struct Feed {
    speed: f32,
    normal: V,
    spin: V,
    chest_speed: f32,
    balance: f32,
    contact_physics: bool,
}

fn square() -> Feed {
    Feed {
        speed: 12.,
        normal: F,
        spin: V::ZERO,
        chest_speed: 0.,
        balance: 1.,
        contact_physics: true,
    }
}

fn receive(feed: Feed) -> Sim {
    let mut sim = Sim::new(Options {
        calibrated: true,
        contact_physics: feed.contact_physics,
        ..Default::default()
    })
    .unwrap();
    let m = &mut sim.m;
    m.tick = 100;
    m.players[5] = Runner::new(F * 10. + V::X * 8., F, 0);
    m.players[5].balance = feed.balance;
    m.last = 6;
    m.pending = Some(5);
    m.roles[5] = "race";
    m.capture(&mut sim.old);
    let chest_step = F * (feed.chest_speed * DT);
    let point = sim.old[5].points[1] - chest_step * 0.5 + feed.normal * (R + sim.old[5].radius(1));
    sim.old[5].points[1] -= chest_step;
    let v = -feed.normal * feed.speed;
    let start = point - v * (0.5 * DT);
    let ball = &mut sim.world.bodies[sim.id];
    ball.set_translation(point + v * (0.5 * DT), true);
    ball.set_linvel(v, true);
    ball.set_angvel(feed.spin, true);
    assert!(m.contacts(ball, start, &sim.old).is_none());
    let [hit] = m.data.contacts.as_slice() else {
        panic!("missing chest contact")
    };
    assert_eq!((hit.player, hit.part), (5, "chest"));
    assert!((hit.fraction - 0.5).abs() < 0.001);
    assert_eq!(ball.linvel().to_array(), hit.after);
    assert!(m.owner.is_none() && m.trial.is_none() && !m.held);
    sim
}

#[test]
fn soft_chest_releases_to_the_air_without_crediting_a_pass() {
    let mut sim = receive(square());
    let hit = sim.m.data.contacts[0];
    assert_eq!(hit.action, "chest");
    assert!(hit.execution.is_some());
    assert_eq!(sim.m.data.mechanics.body_traps, [1, 0]);
    assert_eq!(sim.m.cushion.unwrap().from, 6);
    assert_eq!(sim.m.data.completed, [0, 0]);
    assert_eq!(sim.m.data.mechanics.active.as_ref().unwrap().recoils, 1);
    let velocity = sim.ball().linvel();
    assert!((0.1..1.).contains(&velocity.dot(F)));
    let at = sim.ball().translation();
    for _ in 0..24 {
        flight::prepare(&mut sim.world.bodies[sim.id]);
        sim.world.step();
    }
    let drift = sim.ball().translation() - at;
    assert!(drift.dot(F) > 0.08 && drift.y < -0.16, "{drift}");
}

#[test]
fn swept_torso_withdrawal_reduces_rebound_once() {
    let [back, still, forward] = [-0.4, 0., 0.4].map(|chest_speed| {
        receive(Feed {
            chest_speed,
            ..square()
        })
        .ball()
        .linvel()
        .dot(F)
    });
    assert!(back > 0. && forward > still && still > back);
    assert!((0.39..0.46).contains(&(still - back)));
    assert!((0.39..0.46).contains(&(forward - still)));
    println!(
        "12 m/s chest, withdrawing / stationary / advancing: {back:.3} / {still:.3} / {forward:.3} m/s"
    );
}

#[test]
fn speed_balance_and_chest_angle_can_each_spoil_the_first_touch() {
    for feed in [
        Feed {
            speed: 21.,
            ..square()
        },
        Feed {
            balance: 0.25,
            ..square()
        },
        Feed {
            normal: (F * 0.3 + V::X).normalize(),
            ..square()
        },
    ] {
        let sim = receive(feed);
        let hit = sim.m.data.contacts[0];
        assert_eq!(hit.action, "block");
        assert!(hit.execution.is_some());
        assert!(sim.ball().linvel().dot(feed.normal) > 2.);
        assert!(sim.m.pending.is_none() && sim.m.cushion.is_none() && sim.m.loose);
        assert_eq!(sim.m.data.mechanics.body_traps, [0, 0]);
    }
}

#[test]
fn back_and_overpowered_passes_remain_passive_deflections() {
    for feed in [
        Feed {
            normal: -F,
            ..square()
        },
        Feed {
            speed: 28.,
            ..square()
        },
    ] {
        let sim = receive(feed);
        let hit = sim.m.data.contacts[0];
        assert_eq!(hit.action, "block");
        assert!(hit.execution.is_none() && sim.m.cushion.is_none());
        assert!(sim.ball().linvel().dot(feed.normal) > 0.);
    }
}

#[test]
fn opposite_spin_mirrors_lateral_release_and_retains_angular_momentum() {
    let [left, right] = [-30., 30.].map(|rad_s| {
        let spin = UP * rad_s;
        let sim = receive(Feed { spin, ..square() });
        let ball = sim.ball();
        let impulse = (ball.linvel() + F * square().speed) * MASS;
        let expected = spin + (-R * F).cross(impulse) / flight::INERTIA;
        assert!(ball.angvel().distance(expected) < 0.001);
        assert!(ball.angvel().length() < spin.length());
        ball.linvel()
    });
    assert!(left.x.abs() > 0.5 && (left.x + right.x).abs() < 0.001);
    assert!((left.z - right.z).abs() < 0.001);
}

#[test]
fn disabling_contact_mode_keeps_the_original_chest_velocity() {
    let sim = receive(Feed {
        contact_physics: false,
        ..square()
    });
    let hit = sim.m.data.contacts[0];
    assert_eq!(hit.action, "chest");
    assert_eq!(sim.ball().linvel(), F * 1.1 + UP * 0.3);
    assert!(hit.execution.is_none());
}

#[test]
fn stationary_chest_never_increases_total_ball_energy() {
    for speed in [4., 12., 21., 28.] {
        for rate in [0., 35., 70.] {
            let spin = UP * rate;
            let sim = receive(Feed {
                speed,
                spin,
                ..square()
            });
            let ball = sim.ball();
            let before = MASS * speed.powi(2) + flight::INERTIA * spin.length_squared();
            let after = MASS * ball.linvel().length_squared()
                + flight::INERTIA * ball.angvel().length_squared();
            assert!(after < before, "{speed} m/s, {rate} rad/s");
        }
    }
}

#[test]
fn live_throw_needs_a_real_foot_touch_before_the_chest_pass_is_complete() {
    // Red throws down the touchline. Do not inject a pose or assign a receiver.
    let mut sim = Sim::new(Options {
        contact_physics: true,
        seed: 20,
        seconds: 60,
        size: 11,
        blue: Style::Wide,
        red: Style::Wide,
        cross_style: Some(CrossStyle::Half),
        ..Default::default()
    })
    .unwrap();
    let mut reception = None;
    while sim.tick < 10 * HZ {
        sim.advance();
        let m = &sim.m;
        if let Some(hit) = m.data.contacts.last()
            && hit.tick == m.tick
            && hit.action == "chest"
        {
            let team = hit.player / m.field.n;
            assert!(m.owner.is_none() && m.trial.is_none());
            assert!(
                m.data
                    .events
                    .iter()
                    .any(|e| e.kind == "throw_in" && e.target == Some(hit.player))
            );
            reception = Some((hit.tick, hit.player, m.data.completed[team]));
        }
        if let Some((tick, player, passes)) = reception
            && m.owner == Some(player)
        {
            let team = player / m.field.n;
            assert!(m.data.contacts.iter().any(|c| c.tick > tick
                && c.player == player
                && c.action == "trap"
                && c.part.ends_with("boot")));
            assert_eq!(m.data.completed[team], passes + 1);
            assert_eq!(m.data.mechanics.body_traps_kept[team], 1);
            return;
        }
    }
    panic!("no completed chest reception from the throw");
}
