use super::*;

#[test]
fn timing_changes_contact_and_finish() {
    let at = |jump_ms| {
        evaluate(Cross {
            jump_ms,
            ..Cross::default()
        })
        .unwrap()
    };
    let early = at(500);
    assert!(early.header_tick.is_some() && early.goal_tick.is_none());
    let good = at(650);
    assert!(good.header_tick.unwrap() < good.goal_tick.unwrap());
    let late = at(850);
    assert!(late.header_tick.is_none() && late.goal_tick.is_none());
}

#[test]
fn replay_matches_evaluation_and_repeats() {
    let cross = Cross::default();
    let data = replay(cross).unwrap();
    assert_eq!(data.outcome, evaluate(cross).unwrap());
    assert_eq!(data.frames.len(), TICKS as usize + 1);
    assert_eq!(data.frames, replay(cross).unwrap().frames);
    assert!(
        data.frames
            .iter()
            .all(|f| f.ball[1] > 0.07 && f.ball.iter().all(|x| x.is_finite()))
    );
}

#[test]
fn sidespin_bends_the_cross_in_opposite_directions() {
    let z = |spin| {
        replay(Cross {
            spin,
            ..Cross::default()
        })
        .unwrap()
        .frames[100]
            .ball[2]
    };
    assert!(z(20.) < -0.1 && z(-20.) > 0.1);
}

#[test]
fn fast_contact_and_net_are_recorded() {
    let clip = replay(Cross {
        jump_ms: 670,
        ..Cross::default()
    })
    .unwrap();
    assert!(clip.outcome.header_tick.unwrap() < clip.outcome.goal_tick.unwrap());
    assert!(clip.frames.iter().all(|f| f.ball[2] > -9.55));
}

#[test]
fn invalid_input_is_rejected() {
    assert!(
        evaluate(Cross {
            lift: f32::NAN,
            ..Cross::default()
        })
        .is_err()
    );
    assert!(
        evaluate(Cross {
            jump_ms: 1501,
            ..Cross::default()
        })
        .is_err()
    );
}

#[test]
fn launch_profiles_have_distinct_flight_times_and_heights() {
    let run = |p| evaluate(Cross::preset(p).unwrap()).unwrap();
    let low = run("low");
    assert!(low.cross_peak_m < 0.8 && low.first_bounce.unwrap().tick < 80 && low.impact.is_none());
    let (fast, normal, high) = (run("driven"), run("standard"), run("lofted"));
    assert!(
        fast.cross_peak_m + 0.25 < normal.cross_peak_m
            && normal.cross_peak_m + 0.5 < high.cross_peak_m
    );
    assert!(fast.impact.unwrap().time_s + 0.2 < normal.impact.as_ref().unwrap().time_s);
    assert!(normal.impact.unwrap().time_s + 0.2 < high.impact.unwrap().time_s);
}

#[test]
fn backspin_increases_carry_and_decays() {
    let shot = |backspin| {
        replay(Cross {
            backspin,
            no_header: true,
            ..Cross::default()
        })
        .unwrap()
    };
    let up = shot(30.);
    let down = shot(-30.);
    let flat = shot(0.);
    let range = |c: &Replay| c.outcome.first_bounce.as_ref().unwrap().position[0];
    assert!(range(&down) < range(&flat) && range(&flat) < range(&up));
    assert!(up.frames[90].omega[2] > 0. && up.frames[90].omega[2] < 30.);
    assert!(up.outcome.cross_peak_m > flat.outcome.cross_peak_m);
    assert!(up.outcome.impact.is_none());
}

#[test]
fn curved_deliveries_return_to_receiver_without_steering() {
    for (name, sign) in [("inswing", 1.), ("outswing", -1.)] {
        let params = Cross::preset(name).unwrap();
        let free = replay(Cross {
            no_header: true,
            ..params
        })
        .unwrap();
        let played = replay(params).unwrap();
        assert_eq!(played.frames[..110], free.frames[..110]);
        assert!(free.frames[60].ball[2] * sign > 0.2);
        assert!(free.frames[120].ball[2].abs() < 0.04);
        assert!(free.frames[120].velocity[2] * sign < -0.5);
        assert!(played.outcome.impact.is_some());
    }
}

#[test]
fn downward_header_bounces_before_crossing_line() {
    let result = evaluate(Cross::default()).unwrap();
    let ground = result.first_bounce.unwrap();
    assert!(result.header_tick.unwrap() < ground.tick && ground.tick < result.goal_tick.unwrap());
    assert!(
        ground.incoming_y < 0. && ground.outgoing_y > 0. && ground.outgoing_y < -ground.incoming_y
    );
    assert!((result.goal_position.unwrap()[2] - (GOAL_Z - R)).abs() < 1e-5);
}

#[test]
fn strike_pose_controls_deflection() {
    let out = |c| evaluate(c).unwrap().impact.unwrap().outgoing;
    let base = Cross::default();
    assert!(out(Cross { press: 20., ..base })[1] < -3.);
    assert!(
        out(Cross {
            press: -20.,
            ..base
        })[1]
            > 0.
    );
    assert!(out(Cross { yaw: 15., ..base })[0] > 0.);
    assert!(out(Cross { yaw: -15., ..base })[0] < -2.);
    assert!(out(Cross { power: 1., ..base })[2] < out(Cross { power: 0., ..base })[2] - 1.);
    assert!(
        out(Cross {
            run: 3.,
            offset: 1.,
            ..base
        })[2]
            < out(base)[2] - 1.
    );
    assert!(
        evaluate(Cross { offset: 1., ..base })
            .unwrap()
            .impact
            .is_none()
    );
}

#[test]
fn sweep_catches_between_frame_glances_but_not_separating_or_missing() {
    let stride = Vector::X * 0.28;
    let (_, t) = header::sweep(Vector::new(-0.14, 0.22, 0.), stride);
    assert!(t.is_some_and(|u| (0.2..0.5).contains(&u)));
    assert!(
        header::sweep(Vector::new(-0.14, 0.226, 0.), stride)
            .1
            .is_none()
    );
    assert!(header::sweep(Vector::X * 0.224, stride).1.is_none());
}

#[test]
fn turf_slip_transitions_to_rolling_and_loses_speed() {
    let clip = replay(Cross {
        speed: 8.,
        lift: 0.,
        no_header: true,
        ..Cross::default()
    })
    .unwrap();
    let v = |i: usize| clip.frames[i].velocity[0];
    assert!(v(0) > v(120) && v(120) > v(240) && v(240) > v(360) && v(360) > 0.);
    assert!((v(240) + R * clip.frames[240].omega[2]).abs() < 0.1);
    assert!(clip.frames[360].ball[1] >= R - 0.01);
}

#[test]
fn flow_resistance_dissipates_energy_and_magnus_is_transverse() {
    let v = Vector::new(18., 7., -3.);
    let zero = flight::acceleration(v, Vector::ZERO);
    let curved = flight::acceleration(v, Vector::new(30., -25., 10.));
    assert!(zero.dot(v) < 0.);
    assert!((curved - zero).dot(v).abs() < 1e-4);
    assert_eq!(
        flight::acceleration(Vector::ZERO, Vector::Y * 30.),
        Vector::ZERO
    );
}

#[test]
fn invalid_a1_input_is_rejected() {
    let d = Cross::default();
    for c in [
        Cross { run: -0.1, ..d },
        Cross { power: 1.1, ..d },
        Cross {
            speed: f32::INFINITY,
            ..d
        },
        Cross {
            backspin: f32::NAN,
            ..d
        },
        Cross { press: -31., ..d },
        Cross { yaw: 46., ..d },
    ] {
        assert!(evaluate(c).is_err());
    }
    assert!(Cross::preset("unknown").is_err());
}
