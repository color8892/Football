//! A99. Test the public simulation, recording and training paths together.
use super::*;

fn settings() -> Options {
    Options {
        realistic_physics: true,
        size: 11,
        seconds: 8,
        blue: Style::Balanced,
        red: Style::Balanced,
        seed: 15,
        ..Default::default()
    }
}

fn drill(c: Options, level: u8, record: bool) -> Game {
    let mut e = env::Env::new(c, env::Start::Header(level), record).unwrap();
    while !e.done() {
        e.step(&[None; 2 * env::TEAM]);
    }
    e.finish()
}

#[test]
fn a_single_switch_enables_all_three_layers_in_replays() {
    let c = settings();
    let implicit = simulate(c, true).unwrap();
    let explicit = simulate(
        Options {
            full_physics: true,
            active_body: true,
            ..c
        },
        false,
    )
    .unwrap();
    let opts = implicit.options;
    assert!(opts.realistic_physics && opts.full_physics && opts.active_body);
    assert_eq!(implicit.outcome, explicit.outcome);
    assert!(implicit.frames.iter().any(|s| s.skeletons.len() == 20));
}

#[test]
fn legacy_conflict_is_rejected_before_training_or_play() {
    let c = Options {
        legacy_physics: true,
        ..settings()
    };
    assert!(simulate(c, false).is_err());
    assert!(env::Env::new(c, env::Start::Header(4), false).is_err());
}

#[test]
fn seven_a_side_keeps_its_two_keepers_out_of_the_outfield_solver() {
    let c = Options {
        size: 7,
        ..settings()
    };
    let game = simulate(c, true).unwrap();
    assert_eq!(game.outcome, simulate(c, false).unwrap().outcome);
    assert!(game.frames.iter().any(|f| f.skeletons.len() == 12));
    assert!(
        game.frames
            .iter()
            .all(|f| f.players.len() == 14 && f.ball.iter().all(|x| x.is_finite()))
    );
    assert!(
        simulate(
            Options {
                cross_style: Some(CrossStyle::Half),
                ..c
            },
            false
        )
        .is_err()
    );
}

#[test]
fn drill_and_live_receivers_read_the_released_ball() {
    let game = drill(
        Options {
            cross_style: Some(CrossStyle::Inswing),
            ..settings()
        },
        2,
        true,
    );
    let read = game.outcome.aerials.first().unwrap();
    let pass = game.outcome.open_crosses.first().unwrap();
    assert_eq!((read.tick, read.player), (pass.tick, pass.receiver));
    assert!(read.meet > read.tick);
    assert!(
        game.outcome
            .contacts
            .iter()
            .any(|c| c.action == "header" && c.player == pass.receiver)
    );
}

#[test]
fn body_control_can_cancel_an_automatic_approach() {
    let c = Options {
        cross_style: Some(CrossStyle::Inswing),
        ..settings()
    };
    let mut e = env::Env::new(c, env::Start::Header(2), true).unwrap();
    let commands = [Some(Command {
        jump: Jump::Stay,
        ..Default::default()
    }); 2 * env::TEAM];
    while !e.done() {
        e.step(&commands);
    }
    let game = e.finish();
    assert!(!game.outcome.open_crosses.is_empty());
    assert_eq!(game.outcome.mechanics.full.unwrap().challenge_leaps, 0);
    assert_eq!(game.outcome.mechanics.contested_headers, [0; 2]);
}

#[test]
fn all_training_profiles_replay_the_same_physics_and_spin() {
    for style in [
        CrossStyle::Lofted,
        CrossStyle::Inswing,
        CrossStyle::Outswing,
        CrossStyle::Half,
        CrossStyle::Driven,
    ] {
        let c = Options {
            cross_style: Some(style),
            seconds: 4,
            ..settings()
        };
        let game = drill(c, 4, true);
        assert_eq!(game.outcome, drill(c, 4, false).outcome);
        let crosses = game.outcome.open_crosses;
        assert!(!crosses.is_empty());
        assert!(
            crosses.iter().all(|s| s.kind == style
                && s.flight_time > 0.
                && V::from_array(s.spin).length() > 0.)
        );
    }
}

#[test]
fn head_transfer_is_logged_only_for_the_new_solver() {
    for enabled in [false, true] {
        let mut headers = 0;
        for seed in 0..5 {
            let g = drill(
                Options {
                    realistic_physics: enabled,
                    full_physics: true,
                    cross_style: Some(CrossStyle::Inswing),
                    seconds: 4,
                    seed,
                    ..settings()
                },
                4,
                false,
            );
            for c in g.outcome.contacts.iter().filter(|c| c.action == "header") {
                headers += 1;
                let h = c.heading.unwrap();
                assert_eq!(h.transfer.is_some(), enabled);
                assert!((V::from_array(h.normal.unwrap()).length() - 1.).abs() < 1e-4);
                assert!(h.effective_mass_kg > 0. && h.effective_mass_kg.is_finite());
            }
        }
        assert!(headers > 0);
    }
}

#[test]
fn an_excerpt_preserves_contacts_and_support_under_rebased_ticks() {
    let c = Options {
        seconds: 16,
        ..settings()
    };
    let game = simulate(c, true).unwrap();
    let clip = excerpt(c, 3, 6, [None, None]).unwrap();
    assert_eq!(clip.frames.len(), 181);
    for (i, f) in clip.frames.iter().enumerate() {
        let original = &game.frames[90 + i];
        assert_eq!(f.tick + 3 * HZ, original.tick);
        assert_eq!(f.ball, original.ball);
        assert_eq!(f.balance, original.balance);
        assert_eq!(f.strides, original.strides);
    }
    let contacts: Vec<_> = game
        .outcome
        .contacts
        .into_iter()
        .filter(|c| (3 * HZ..=9 * HZ).contains(&c.tick))
        .map(|mut c| {
            c.tick -= 3 * HZ;
            c
        })
        .collect();
    assert!(!contacts.is_empty());
    assert_eq!(clip.outcome.contacts, contacts);
}

#[test]
fn contested_contacts_reconcile_with_the_match_counters() {
    let mut seen = 0;
    for seed in 0..6 {
        let game = drill(
            Options {
                seed,
                cross_style: Some(CrossStyle::Outswing),
                ..settings()
            },
            4,
            false,
        );
        let mut counts = [0; 2];
        for c in &game.outcome.contacts {
            if c.action == "header" && c.execution.is_some_and(|e| e.contest > 0.) {
                counts[c.player / 11] += 1;
                seen += 1;
            }
        }
        assert_eq!(counts, game.outcome.mechanics.contested_headers);
    }
    assert!(seen > 0);
}
