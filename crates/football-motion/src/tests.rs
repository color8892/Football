use crate::{
    animate,
    bank::{Bank, HIP, JOINTS},
    body::{Shown, level},
    encode,
    replay::{At, Replay},
    vec::*,
};
use std::f32::consts::TAU;

/// One made-up recording: a pace ahead or across, and a full stride.
struct Made {
    name: &'static str,
    vel: V2,
    cycle: f32,
}
const MADE: [Made; 4] = [
    Made {
        name: "100STYLE stand",
        vel: [0., 0.],
        cycle: 1.,
    },
    Made {
        name: "100STYLE walk",
        vel: [0., 1.2],
        cycle: 1.2,
    },
    Made {
        name: "100STYLE run",
        vel: [0., 3.6],
        cycle: 0.8,
    },
    Made {
        name: "100STYLE left",
        vel: [2., 0.],
        cycle: 0.8,
    },
];

pub(crate) fn library() -> Vec<u8> {
    let (mut names, mut rows) = (vec![], Vec::<f32>::new());
    const LEN: usize = 240;
    for (c, m) in MADE.iter().enumerate() {
        names.push(
            serde_json::json!({"name": m.name, "start": c * LEN, "len": LEN, "use": LEN - 30}),
        );
        let pace = dot(m.vel, m.vel).sqrt();
        for f in 0..LEN {
            let t = f as f32 / 30.;
            let mut p = [[0_f32; 3]; JOINTS];
            for (j, y) in [(0, 0.92), (1, 1.32), (2, 1.45), (3, 1.52), (4, 1.72)] {
                p[j] = [0., y, 0.];
            }
            let mut planted = [1., 1.];
            for s in 0..2 {
                let x = 0.1 - 0.2 * s as f32;
                for (j, y) in [(5, 1.4), (6, 1.1), (7, 0.9)] {
                    p[j + 3 * s] = [2. * x, y, 0.];
                }
                // On the ground for a part of the stride, moving back with
                // it. The faster the run, the shorter that part is.
                let duty = if pace > 3. { 0.26 } else { 0.4 };
                let phase = (t / m.cycle + 0.5 * s as f32).rem_euclid(1.);
                let half = duty / 2. * m.cycle * pace;
                let (reach, up) = if pace == 0. {
                    (0., 0.)
                } else if phase < duty {
                    (half * (1. - 2. * phase / duty), 0.)
                } else {
                    let u = (phase - duty) / (1. - duty);
                    planted[s] = 0.;
                    (
                        half * (2. * step(0., 1., u) - 1.),
                        0.2 * (u * TAU / 2.).sin(),
                    )
                };
                let way = if pace > 0. {
                    [m.vel[0] / pace, m.vel[1] / pace]
                } else {
                    [0., 1.]
                };
                let at = [x + way[0] * reach, way[1] * reach - 0.05];
                p[11 + 4 * s] = [x, 0.9, 0.];
                p[12 + 4 * s] = [(x + at[0]) / 2., 0.5, at[1] / 2. + 0.1];
                p[13 + 4 * s] = [at[0], 0.09 + up, at[1]];
                p[14 + 4 * s] = [at[0], 0.03 + up, at[1] + 0.12];
            }
            rows.extend(p.iter().flatten());
            rows.extend([m.vel[0] * t, m.vel[1] * t, 0.]);
            rows.extend(planted);
        }
    }
    let head = serde_json::to_vec(&names).unwrap();
    let mut out = b"GAIT1\0\0\0".to_vec();
    out.extend((head.len() as u32).to_le_bytes());
    out.extend(((MADE.len() * LEN) as u32).to_le_bytes());
    out.extend(head);
    out.extend(rows.iter().flat_map(|v| v.to_le_bytes()));
    out
}

/// A player on a given way, facing where told, far from the ball.
fn replay(n: usize, way: impl Fn(usize) -> (V2, f32)) -> Replay {
    let mut strides = 0.;
    let track = (0..n)
        .map(|f| {
            let ([x, z], heading) = way(f);
            let before = way(f.saturating_sub(1)).0;
            let pace = (x - before[0]).hypot(z - before[1]) * 30.;
            strides += pace / 30. / (0.95 + 0.39 * pace);
            let face = [heading.sin(), heading.cos()];
            let at = |y: f32| [x, y, z];
            At {
                face,
                points: [
                    at(1.6),
                    at(1.32),
                    at(HIP),
                    at(0.085),
                    at(0.085),
                    at(1.),
                    at(1.),
                ],
                strides,
                hard: false,
                touchdown: None,
            }
        })
        .collect();
    Replay {
        players: vec![track],
        ball: vec![[90., 0.11, 90.]; n],
        cuts: vec![false; n],
        touches: vec![],
    }
}
fn shown(r: &Replay) -> Vec<Shown> {
    animate(r, &Bank::parse(&library()).unwrap())
        .players
        .remove(0)
}
fn name(s: &Shown) -> &'static str {
    let bank = Bank::parse(&library()).unwrap();
    let id = bank.clip_of[s.source as usize] as usize;
    MADE[id % MADE.len()].name
}
/// Boot marker in the world.
fn boot(r: &Replay, s: &[Shown], f: usize, j: usize) -> V3 {
    let (a, t) = (s[f].pose[13 + 4 * j], s[f].pose[14 + 4 * j]);
    let d = mul(sub(t, a), 1. / len(sub(t, a)));
    let flat = d[0].hypot(d[2]);
    let up = [-d[0] / flat * d[1], flat, -d[2] / flat * d[1]];
    let m = add(a, add(mul(d, 0.11), mul(up, 0.015)));
    let p = &r.players[0][f];
    let at = turn([m[0], m[2]], p.face[0].atan2(p.face[1]));
    [p.points[2][0] + at[0], m[1], p.points[2][2] + at[1]]
}

#[test]
fn picks_the_recording_that_goes_the_same_way() {
    for (vel, heading, want) in [
        ([0., 0.], 0.3, "100STYLE stand"),
        ([0., 1.2], 0., "100STYLE walk"),
        // The same run in another direction of the pitch.
        ([3.6, 0.], TAU / 4., "100STYLE run"),
        ([0., -3.6], TAU / 2., "100STYLE run"),
        ([2., 0.], 0., "100STYLE left"),
        // Mirrored, for which there is no recording of its own.
        ([-2., 0.], 0., "100STYLE left"),
        ([0., 7.5], 0., "100STYLE run"),
    ] {
        let r = replay(150, |f| {
            ([vel[0] * f as f32 / 30., vel[1] * f as f32 / 30.], heading)
        });
        let s = shown(&r);
        let right = s.iter().filter(|s| name(s) == want).count();
        assert!(right > 140, "{vel:?}: {right} of 150 are {want}");
    }
}

#[test]
fn prepares_before_the_player_sets_off() {
    // Standing for two seconds, then running.
    let r = replay(150, |f| ([0., 3.6 * (f as f32 - 60.).max(0.) / 30.], 0.));
    let s = shown(&r);
    assert_eq!(name(&s[20]), "100STYLE stand");
    let start = (0..150).find(|&f| name(&s[f]) != "100STYLE stand").unwrap();
    assert!((35..=62).contains(&start), "{start}");
    // Leaning into the start.
    let lean = |f: usize| s[f].pose[3][2] - s[f].pose[0][2];
    assert!(lean(61) > lean(10) + 0.05, "{} {}", lean(61), lean(10));
}

#[test]
fn a_switch_has_no_first_frame_snap() {
    let r = replay(150, |f| ([0., 3.6 * (f as f32 - 60.).max(0.) / 30.], 0.));
    let mut bank = Bank::parse(&library()).unwrap();
    // A different arm position in every moving clip makes an early decay of
    // the transition offset visible, independently of the foot search.
    for (frame, &id) in bank.frames.iter_mut().zip(&bank.clip_of) {
        frame.pose[7][0] = if bank.clips[id as usize].name == MADE[0].name {
            0.2
        } else {
            0.4
        };
    }
    let s = &animate(&r, &bank).players[0];
    let switch = s
        .iter()
        .position(|p| bank.clips[bank.clip_of[p.source as usize] as usize].name != MADE[0].name)
        .unwrap();
    assert!(switch > 0);
    assert!((s[switch].pose[7][0] - s[switch - 1].pose[7][0]).abs() < 1e-5);
    assert!((s[switch + 20].pose[7][0] - 0.4).abs() < 0.01);
}

#[test]
fn a_planted_boot_pivots_on_the_contact_as_the_heel_rises() {
    let r = replay(120, |_| ([0., 0.], 0.));
    let mut bank = Bank::parse(&library()).unwrap();
    for (i, f) in bank.frames.iter_mut().enumerate() {
        let clip = &bank.clips[bank.clip_of[i] as usize];
        let roll = 0.35 * (1. + (0.2 * i as f32).sin());
        let pitch = clip.pitch + roll;
        f.pose[14] = add(f.pose[13], [0., -0.15 * pitch.sin(), 0.15 * pitch.cos()]);
    }
    let s = &animate(&r, &bank).players[0];
    let anchor = boot(&r, s, 0, 0);
    let mut lift = 0_f32;
    for f in 0..s.len() {
        lift = lift.max(s[f].pose[13][1]);
        assert!(len(sub(boot(&r, s, f, 0), anchor)) < 1e-5, "slip at {f}");
    }
    assert!(lift > 0.13, "the heel never rose");
}

#[test]
fn feet_on_the_ground_do_not_slide() {
    for pace in [1.2, 2.4, 3.6, 5.5, 7.5] {
        let r = replay(240, |f| ([0., pace * f as f32 / 30.], 0.));
        let s = shown(&r);
        let (mut still, mut low) = (0, 0);
        for f in 30..240 {
            for j in 0..2 {
                let (a, b) = (boot(&r, &s, f - 1, j), boot(&r, &s, f, j));
                assert!(b[1] > 0.084, "boot in the ground: {}", b[1]);
                if a[1] < 0.095 && b[1] < 0.095 {
                    low += 1;
                    still +=
                        i32::from((a[0] - b[0]).hypot(a[2] - b[2]) * 30. < 0.1 * pace.max(3.5));
                }
            }
        }
        assert!(low > 40, "{pace}: {low} frames on the ground");
        assert!(
            still as f32 > 0.85 * low as f32,
            "{pace}: {still} of {low} stand still"
        );
    }
}

#[test]
fn the_physics_keeps_every_touch() {
    let mut r = replay(200, |f| ([0., 3. * f as f32 / 30.], 0.));
    r.touches = vec![(60, 0, 4), (140, 0, 0)];
    let s = shown(&r);
    for (f, s) in s[55..=66].iter().enumerate() {
        assert_eq!((s.legs, s.trunk), (1., 0.), "kick, frame 55 + {f}");
    }
    for (f, s) in s[135..=146].iter().enumerate() {
        assert_eq!((s.legs, s.trunk), (1., 1.), "header, frame 135 + {f}");
    }
    for f in [10, 100, 180] {
        assert_eq!((s[f].legs, s[f].trunk), (0., 0.), "free, frame {f}");
    }
    // It never takes over at once.
    for f in 1..200 {
        assert!((s[f].legs - s[f - 1].legs).abs() < 0.25);
    }
    // A low ball within reach is enough for the legs.
    for f in 90..95 {
        r.ball[f] = add(r.players[0][f].points[2], [0.5, -0.8, 0.5]);
    }
    let s = shown(&r);
    assert_eq!((s[92].legs, s[92].trunk), (1., 0.));
}

#[test]
fn a_restart_does_not_drag_anybody_across_the_pitch() {
    // Running, and then standing 30 metres away.
    let mut r = replay(120, |f| {
        if f < 60 {
            ([0., 3.6 * f as f32 / 30.], 0.)
        } else {
            ([30., 0.], 1.)
        }
    });
    r.cuts[60] = true;
    let s = shown(&r);
    assert_eq!(name(&s[58]), "100STYLE run");
    assert_eq!(name(&s[60]), "100STYLE stand");
    let bank = Bank::parse(&library()).unwrap();
    let fresh = level(&bank, s[60].source as f32);
    assert!(
        len(sub(s[60].pose[13], fresh[13])) < 0.01,
        "the last step is carried over"
    );
    for (f, s) in s.iter().enumerate().skip(60) {
        let lean = s.pose[3][0].hypot(s.pose[3][2]);
        assert!(lean < 0.05, "frame {f}: {lean}");
    }
}

#[test]
fn legs_never_stretch_and_the_result_is_repeatable() {
    // Sharp turns at speed.
    let way = |f: usize| {
        let t = f as f32 / 30.;
        (
            [4. * (1.7 * t).sin(), 2.5 * (2.3 * t).cos()],
            2. * (1.1 * t).sin(),
        )
    };
    let r = replay(300, way);
    let s = shown(&r);
    for (f, s) in s.iter().enumerate() {
        assert!(s.pose.iter().flatten().all(|v| v.is_finite()));
        for j in 0..2 {
            let leg = len(sub(s.pose[13 + 4 * j], s.pose[11 + 4 * j]));
            assert!(leg < 0.8935, "frame {f}: {leg}");
        }
    }
    let bank = Bank::parse(&library()).unwrap();
    assert_eq!(
        encode(&animate(&r, &bank), 7),
        encode(&animate(&r, &bank), 7)
    );
}

#[test]
fn replay_marks_restarts_and_delayed_training_resets() {
    let frames: Vec<_> = [0., 0., 5., 5., 0., 0., 0., 0., 0., 0., 0.]
        .into_iter()
        .map(|x| {
            let players: Vec<_> = [0., x]
                .into_iter()
                .map(|z| {
                    serde_json::json!({
                        "face":[0,0,1], "points": vec![[0.,0.9,z]; 7]
                    })
                })
                .collect();
            serde_json::json!({"players":players, "strides":[0,0], "ball":[0,0,0]})
        })
        .collect();
    let data = serde_json::json!({
        "pitch":{"n":1}, "frames":frames,
        "outcome":{"events":[
            {"tick":4,"kind":"drill"}, {"tick":12,"kind":"solo"},
            {"tick":20,"kind":"solo"}, {"tick":25,"kind":"indirect"},
            {"tick":33,"kind":"drop"}, {"tick":40,"kind":"drill"}
        ], "contacts":[]}
    });
    let r = Replay::parse(&serde_json::to_vec(&data).unwrap()).unwrap();
    assert_eq!(
        r.cuts,
        [
            false, true, true, true, true, true, false, true, false, true, true
        ]
    );
}

#[test]
fn broken_files_are_refused() {
    let good = library();
    assert!(Bank::parse(&good).is_ok());
    assert!(Bank::parse(&good[..good.len() - 4]).is_err());
    assert!(Bank::parse(b"nothing").is_err());
    assert!(Replay::parse(b"{}").is_err());
    assert!(Replay::parse(br#"{"pitch":{},"frames":[{"players":[{}],"ball":[0,0,0]}]}"#).is_err());
}

#[test]
fn running_with_the_ball_borrows_the_legs_only_for_the_touch() {
    let mut r = replay(120, |f| ([0., 6.5 * f as f32 / 30.], 0.));
    for f in 0..120 {
        r.ball[f] = add(r.players[0][f].points[2], [0.1, -0.8, 0.5]);
    }
    r.touches = vec![(40, 0, 3), (62, 0, 4)];
    let s = shown(&r);
    for (f, s) in s.iter().enumerate() {
        let away = [40_i32, 41, 62, 63]
            .iter()
            .map(|t| (f as i32 - t).abs())
            .min()
            .unwrap();
        match away {
            0 | 1 => assert_eq!(s.legs, 1., "touch, frame {f}"),
            2..=4 => assert!(s.legs > 0. && s.legs < 1., "frame {f}: {}", s.legs),
            _ => assert_eq!(s.legs, 0., "stride, frame {f}"),
        }
        assert_eq!(s.trunk, 0.);
    }
}

#[test]
fn a_hard_stop_leans_back_over_bent_knees() {
    // Six metres a second down to one within a third of a second.
    let way = |f: usize| {
        let t = f as f32 / 30.;
        let z = if t < 2. {
            6. * t
        } else {
            let s = (t - 2.).min(1. / 3.);
            12. + 6. * s - 7.5 * s * s + (t - 2. - s)
        };
        ([0., z], 0.)
    };
    let plain = replay(120, way);
    let mut braking = replay(120, way);
    for p in &mut braking.players[0][60..80] {
        p.hard = true;
    }
    let (a, b) = (shown(&plain), shown(&braking));
    let tilt = |s: &Shown| s.pose[4][2] - s.pose[0][2];
    assert!(tilt(&b[65]) < tilt(&a[65]) - 0.05);
    assert!(b[65].pose[0][1] < a[65].pose[0][1] - 0.04);
    for f in (0..52).chain(90..120) {
        assert!(len(sub(a[f].pose[0], b[f].pose[0])) < 0.01, "frame {f}");
    }
}

#[test]
fn same_run_different_stature_changes_cadence_but_keeps_the_ball_and_feet() {
    // Slots 5 and 15 have the same search schedule, but are 1.86 and 1.70 m.
    let mut r = replay(600, |f| ([0., 3.6 * f as f32 / 30.], 0.));
    r.players.resize(22, r.players[0].clone());
    let bank = Bank::parse(&library()).unwrap();
    let mut steps = [0; 2];
    for (row, i) in [5, 15].into_iter().enumerate() {
        r.touches.push((580, i, 3));
        let run = crate::body::follow(&r, i, &bank);
        assert_eq!(run[580].legs, 1.);
        let (mut planted, mut still) = (0, 0);
        for f in 30..550 {
            for j in 0..2 {
                let a = boot(&r, &run, f - 1, j);
                let b = boot(&r, &run, f, j);
                assert!(b[1] > 0.084);
                if b[1] < 0.095 {
                    if a[1] >= 0.095 {
                        steps[row] += 1;
                    } else {
                        planted += 1;
                        still += usize::from((b[0] - a[0]).hypot(b[2] - a[2]) < 0.01);
                    }
                }
            }
        }
        assert!(planted > 100 && still * 10 >= planted * 9);
    }
    assert!(steps[1] > steps[0], "footfalls {steps:?}");
}

fn landing_case(
    options: bool,
    left: [f32; 3],
    right: [f32; 3],
    event: Option<&str>,
    touch: bool,
) -> Replay {
    use serde_json::json;
    let frames: Vec<_>=(0..7).map(|f| {
        let drives=if (1..=2).contains(&f) {vec![json!({"player":0,"state":"air"})]} else {vec![]};
        let mut p=[[0.,1.,0.];7];
        p[3]=left;
        p[4]=right;
        json!({"ball":[0.,1.,1.],"strides":[0.],"players":[{"face":[0.,0.,1.],"points":p}],"drives":drives})
    }).collect();
    let events: Vec<_> = event
        .map(|k| json!({"kind":k,"tick":12}))
        .into_iter()
        .collect();
    let contacts = if touch {
        vec![json!({"tick":12,"player":0,"part":"left_boot"})]
    } else {
        vec![]
    };
    let bytes=serde_json::to_vec(&json!({"options":{"realistic_physics":options},"pitch":{},"frames":frames,"outcome":{"events":events,"contacts":contacts}})).unwrap();
    Replay::parse(&bytes).unwrap()
}

#[test]
fn landing_uses_first_stable_support_only_once() {
    for (left, right, stance) in [
        (0.085, 0.17, [true, false]),
        (0.14, 0.092, [false, true]),
        (0.085, 0.085, [true, true]),
    ] {
        let r = landing_case(true, [0., left, 0.], [0., right, 0.], None, false);
        let touches: Vec<_> = r.players[0]
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.touchdown.map(|s| (i, s)))
            .collect();
        assert_eq!(touches, vec![(3, stance)]);
    }
}

#[test]
fn landing_cannot_leak_into_ordinary_play_or_a_restart() {
    for (enabled, event, kick) in [
        (false, None, false),
        (true, Some("throw_in"), false),
        (true, None, true),
    ] {
        let r = landing_case(enabled, [0., 0.085, 0.], [0., 0.15, 0.], event, kick);
        assert!(r.players[0].iter().all(|p| p.touchdown.is_none()));
    }
}

#[test]
fn flight_with_no_ground_support_preserves_free_matching() {
    let r = landing_case(true, [0., 0.11, 0.], [0., 0.14, 0.], None, false);
    assert!(r.players[0].iter().all(|p| p.touchdown.is_none()));
}
