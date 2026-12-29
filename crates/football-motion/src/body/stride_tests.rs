use super::*;

#[test]
fn slight_overreach_lifts_the_heel_without_sliding_the_support() {
    let hip = [0., LEG + 0.07, 0.];
    let ankle = reachable(hip, [0.08, 0.07, -0.09]);
    assert_eq!([ankle[0], ankle[2]], [0.08, -0.09]);
    assert!(ankle[1] > 0.07 && ankle[1] < 0.08);
    for a in [ankle, reachable(hip, [1.2, hip[1] - 0.003, 0.])] {
        assert!((len(sub(a, hip)) - LEG).abs() < 1e-6);
    }
}

fn stride(y: f32) -> Pose {
    let mut pose = [[0.; 3]; JOINTS];
    pose[0] = [0., 0.8, 0.];
    for j in 0..2 {
        let x = HIPS * (1. - 2. * j as f32);
        pose[11 + 4 * j] = [x, 0.8, 0.];
        pose[13 + 4 * j] = [x, y, 0.28];
        pose[14 + 4 * j] = [x, y, 0.43];
    }
    pose
}

#[test]
fn changing_course_steers_the_swing_but_keeps_the_support_point() {
    let mut feet = [Foot::default(); 2];
    let mut drop = 0.;
    let ground = |root, steering| Ground {
        root,
        heading: 0.,
        along: [0., 1.],
        long: 1.,
        down: [true, false],
        steering,
    };
    let mut pose = stride(0.17);
    plant(&mut pose, &mut feet, &mut drop, ground([0., 0.], 0.));
    let anchored = pose[13];
    let mut steered = stride(0.17);
    plant(
        &mut steered,
        &mut feet,
        &mut drop,
        ground([0.04, 0.02], 0.35),
    );
    assert!((steered[13][0] + 0.04 - anchored[0]).abs() < 1e-6);
    assert!((steered[13][2] + 0.02 - anchored[2]).abs() < 1e-6);
    assert!(steered[17][0] > pose[17][0] + 0.02);
}

#[test]
fn swing_easing_respects_contacts_stance_and_both_sides_of_a_restart() {
    let track: Vec<_> = (0..7)
        .map(|i| At {
            face: [0., 1.],
            points: [[if i % 2 == 0 { 0. } else { 0.1 }, 0., 0.]; 7],
            strides: 0.,
            hard: false,
            touchdown: None,
        })
        .collect();
    let mut out: Vec<_> = (0..7)
        .map(|i| Shown {
            pose: stride(if i == 5 { 0.07 } else { 0.18 }),
            legs: if i == 2 { 1. } else { 0. },
            trunk: 0.,
            source: 0,
        })
        .collect();
    let original: Vec<_> = out.iter().map(|s| s.pose).collect();
    smooth_swings(
        &mut out,
        &track,
        &[false, false, false, false, true, false, false],
    );
    assert!(out[1].pose[13][0] < original[1][13][0] - 0.04);
    for f in [0, 2, 3, 4, 5, 6] {
        assert_eq!(out[f].pose, original[f]);
    }
}
