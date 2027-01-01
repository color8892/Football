//! Exercise the swept boot, recorded delivery and unassisted Rapier flight.
use super::tests::{PASSER, RUNNER, set_up};
use super::*;

fn winger(flank: f32, tuned: bool) -> Match {
    let (mut m, from) = set_up(flank, 0, true);
    m.contact_physics = true;
    m.match_tuning = tuned;
    m.calibrated = true;
    m.realistic_physics = true;
    m.dead = None;
    m.tick = 10;
    m.owner = Some(PASSER);
    m.strike = Some((
        PASSER,
        Plan {
            kind: "cross",
            receiver: Some(RUNNER),
            target: m.players[RUNNER].pos,
        },
        4,
    ));
    let face = -V::X * flank;
    m.players[PASSER] = Runner::new(flat(from), face, usize::from(flank > 0.));
    m.players[PASSER].vel = m.field.dir(0) * 4.;
    m
}

fn deliver(m: &mut Match) -> (Delivery, f32, f32) {
    let r = m.players[PASSER];
    let incoming = r.vel;
    let boot = incoming + r.face * 7.;
    let mut old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
    let toe = &mut old[PASSER].points[3 + r.active];
    *toe -= boot * DT;
    // Ball rolling down the wing. The boot sweeps across it halfway through
    // this tick, at an oblique angle to the intended direction of flight.
    let n = (r.face + m.field.dir(0) * 0.55 + UP * 0.22).normalize();
    let start = *toe + n * (R + TOE) + (boot - incoming) * (0.5 * DT);
    let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
    let ball = &mut world.bodies[id];
    ball.set_translation(start + incoming * DT, true);
    ball.set_linvel(incoming, true);
    ball.set_angvel(UP.cross(incoming) / R, true);
    assert!(m.contacts(ball, start, &old).is_none());
    let contact = &m.data.contacts[0];
    assert_eq!(contact.action, "cross");
    assert!((contact.fraction - 0.5).abs() < 0.001);
    let cross = m.data.open_crosses[0];
    assert_eq!(cross.velocity, ball.linvel().to_array());
    assert_eq!(cross.spin, ball.angvel().to_array());
    let p = V::from_array(contact.ball);
    let plan = m.delivery_plan(p, PASSER, RUNNER);
    let ideal = setpiece::landing(p, plan.velocity, plan.spin.unwrap()).0;
    // Start the full-tick flight at the fractional time of contact.
    ball.set_translation(p, true);
    for _ in 0..(cross.time / DT).round() as u32 {
        flight::prepare(&mut world.bodies[id]);
        world.step();
    }
    let miss = world.bodies[id]
        .translation()
        .distance(V::from_array(cross.target));
    (cross, miss, V::from_array(cross.landing).distance(ideal))
}

#[test]
fn pre_aim_reduces_meeting_and_turf_error_on_both_wings() {
    for style in [
        CrossStyle::Driven,
        CrossStyle::Half,
        CrossStyle::Inswing,
        CrossStyle::Outswing,
        CrossStyle::Lofted,
    ] {
        for flank in [-1., 1.] {
            let run = |tuned| {
                let mut m = winger(flank, tuned);
                m.cross_style = Some(style);
                deliver(&mut m)
            };
            let (old, a, b) = run(false);
            let (new, c, d) = run(true);
            println!("A124 {style:?} {flank} meet {a:.3}->{c:.3} m, turf {b:.3}->{d:.3} m");
            assert_eq!((old.target, old.time), (new.target, new.time));
            assert!(c < 0.5 * a && d < 0.6 * b);
        }
    }
}

#[test]
fn manual_wing_order_keeps_the_original_ankle_response() {
    let run = |tuned| {
        let mut m = winger(1., tuned);
        m.live_control = true;
        m.tick = 40; // after the backswing
        m.pilot[PASSER] = Some(Command::default());
        m.live_cross = Some((PASSER, -V::X, 0.8));
        deliver(&mut m)
    };
    assert_eq!(run(false), run(true));
}

#[test]
fn aiming_does_not_remove_random_error_or_loss_of_balance() {
    let run = |seed, balance| {
        let mut m = winger(-1., true);
        m.noise = noise::Noise::new(seed);
        m.players[PASSER].balance = balance;
        deliver(&mut m)
    };
    let (clean, miss, _) = run(0, 1.);
    assert_ne!(clean.velocity, run(27, 1.).0.velocity);
    assert!(run(0, 0.45).1 > miss + 1.);
}
