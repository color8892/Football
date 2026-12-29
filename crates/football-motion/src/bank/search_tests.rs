use super::*;
use crate::{
    body,
    replay::{At, Replay},
};

// A single eligible entry per clip isolates the pose search from playback.
fn clips(paths: &[fn(usize) -> V2]) -> Bank {
    let mut bank = Bank {
        clips: vec![],
        frames: vec![],
        features: vec![],
        clip_of: vec![],
        usable: vec![],
    };
    for (i, path) in paths.iter().enumerate() {
        let mut rows = vec![0.; 40 * COLUMNS];
        for (f, row) in rows.as_chunks_mut::<COLUMNS>().0.iter_mut().enumerate() {
            let p = path(f);
            row[57] = p[0] * 0.924 / HIP;
            row[58] = p[1] * 0.924 / HIP;
            row[60 + i % 2] = 1.;
        }
        bank.add(format!("100STYLE {i}"), &rows, 1, false);
    }
    bank
}

fn pick(bank: &Bank, path: fn(usize) -> V2, cut: Option<usize>) -> u32 {
    let actor = (0..40)
        .map(|f| {
            let [x, z] = path(f);
            At {
                face: [0., 1.],
                points: [[x, HIP, z]; 7],
                strides: 0.25,
                hard: false,
                touchdown: None,
            }
        })
        .collect();
    let mut replay = Replay {
        players: vec![actor],
        ball: vec![[60., 0., 0.]; 40],
        cuts: vec![false; 40],
        touches: vec![],
    };
    if let Some(f) = cut {
        replay.cuts[f] = true;
    }
    body::follow(&replay, 0, bank)[0].source
}

#[test]
fn support_carries_over_only_when_continuing_a_stride() {
    let bank = clips(&[|_| [0.; 2], |_| [0.; 2]]);
    let want = &bank.features[40];
    assert_eq!(bank.search(want, f32::MAX, false), Some(0));
    assert_eq!(bank.search(want, f32::MAX, true), Some(40));
}

// Both players are at exactly the same spot in frames 8, 16 and 28.
// Only the incoming velocity distinguishes an abrupt stop from a walk.
fn walk(f: usize) -> V2 {
    [0., 2. * f.min(6) as f32 / HZ]
}
fn brake(f: usize) -> V2 {
    [0., 3. * f.min(4) as f32 / HZ]
}

#[test]
fn matching_distinguishes_braking_from_walking_over_the_same_distance() {
    let bank = clips(&[walk, brake]);
    assert_eq!(&bank.features[0][..12], &bank.features[40][..12]);
    assert_eq!(pick(&bank, brake, None), 40);
    assert_eq!(pick(&bank, walk, None), 0);
}

// A side step crosses the stationary recording at the first future sample.
// Entry velocity and all three trajectory samples agree.
fn step(f: usize) -> V2 {
    [
        ((f as f32 - 8.) * (6. - (f as f32 - 8.).abs()).max(0.)) / (2. * HZ),
        0.,
    ]
}

#[test]
fn anticipates_lateral_footwork_without_peeking_across_a_cut() {
    let bank = clips(&[|_| [0.; 2], step]);
    assert_eq!(&bank.features[0][..12], &bank.features[40][..12]);
    assert_eq!(pick(&bank, step, None), 40);
    assert_eq!(pick(&bank, step, Some(3)), 0);
}

#[test]
fn early_braking_and_a_delayed_start_can_share_every_longer_sample() {
    let early = |f: usize| [0., 3. * f.saturating_sub(1).min(2) as f32 / HZ];
    let late = |f: usize| [0., 2. * f.saturating_sub(3).min(3) as f32 / HZ];
    let bank = clips(&[early, late]);
    // The entry velocity, phase, and 8 / 16 / 28 frame samples all agree.
    assert_eq!(&bank.features[0][..12], &bank.features[40][..12]);
    assert_eq!(&bank.features[0][26..32], &bank.features[40][26..32]);
    assert_eq!(pick(&bank, early, None), 0);
    assert_eq!(pick(&bank, late, None), 40);
    assert_eq!(pick(&bank, late, Some(3)), 0);
}

#[test]
fn short_pivots_distinguish_chest_rotation_from_a_sideways_push() {
    use std::f32::consts::FRAC_PI_2;
    // Rightward turn while still travelling in the original direction.
    let pivot = motion(0., [0., 2.], [-2., 0.], [0., 2.], FRAC_PI_2);
    assert!(distance(&pivot[8..10], &[0.; 2]) < 1e-9);
    let step = motion(0., [0., 2.], [-2., 0.], [0., 2.], 0.);
    assert!(distance(&step[8..10], &[0.; 2]) > 1.);
    assert!(distance(&pivot[10..], &step[10..]) > 1.);
}

#[test]
fn turns_across_the_yaw_seam_are_neighbours() {
    let turn = |yaw| route(|k| ([0.; 2], if k == 0 { 0. } else { yaw }));
    assert!(distance(&turn(3.13), &turn(-3.13)) < 0.002);
}

#[test]
fn touchdown_reselects_even_between_regular_searches() {
    let mut bank = clips(&[|_| [0.; 2], |_| [0.; 2]]);
    for clip in &mut bank.clips {
        clip.last = clip.range.end - 1;
    }
    let mut actor = vec![
        At {
            face: [0., 1.],
            points: [[0., HIP, 0.]; 7],
            strides: 0.25,
            hard: false,
            touchdown: None
        };
        40
    ];
    actor[3].touchdown = Some([false, true]);
    let r = Replay {
        players: vec![actor],
        ball: vec![[60., 0., 0.]; 40],
        cuts: vec![false; 40],
        touches: vec![],
    };
    let result = body::follow(&r, 0, &bank);
    assert_eq!(
        bank.frames[result[2].source as usize].planted,
        [true, false]
    );
    assert_eq!(
        bank.frames[result[3].source as usize].planted,
        [false, true]
    );
}
