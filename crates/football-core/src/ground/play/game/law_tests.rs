//! The keeper off the line, and the rarer rules.
use super::tests::{full_match, open_play};
use super::*;

/// A striker alone in front of the keeper. The rest is far behind.
fn duel(x: f32, left: f32, seed: u32, dribble: bool) -> (Option<&'static str>, Match) {
    let mut m = Match::new(Options {
        size: 11,
        seed,
        ..Options::default()
    });
    let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
    m.dead = None;
    m.tick = 600;
    let d = m.field.dir(0);
    let p = d * (m.field.z - left) + V::X * x;
    for (i, r) in m.players.iter_mut().enumerate().take(22) {
        let back = if i < 11 { 25. } else { 12. } + (i % 11) as f32;
        let side = V::X * ((i % 11) as f32 * 3. - 15.);
        *r = Runner::new(p - d * back + side, d, 0);
    }
    m.players[9] = Runner::new(p - d * 0.3, d, 0);
    m.players[9].vel = d * 4.5;
    m.players[11] = Runner::new(d * (m.field.z - 1.25), -d, 0);
    let ball = &mut w.bodies[id];
    ball.set_translation(p + UP * R, true);
    ball.set_linvel(d * 4.5, true);
    m.owner = Some(9);
    m.last = 9;
    m.control = Some(0);
    m.since = 560;
    let mut old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
    for _ in 0..8 * HZ {
        m.tick += 1;
        if dribble {
            m.pilot[9] = Some(Command {
                ahead: 1.,
                sprint: true,
                ..Command::default()
            });
        }
        let next = m.live(&mut w, id, &mut old);
        if let Some(r) = next {
            return (Some(r.kind), m);
        }
        if m.held || m.owner.is_some_and(|o| o >= 11) {
            return (Some("saved"), m);
        }
    }
    (None, m)
}

#[test]
fn the_keeper_comes_out_and_a_blind_run_at_him_never_scores() {
    let (mut goals, mut out) = ([0; 2], 0);
    for seed in 1..=30 {
        for (x, left) in [(0., 24.), (6., 22.), (-9., 20.)] {
            for run in [false, true] {
                let (end, m) = duel(x, left, seed, run);
                goals[usize::from(run)] += u32::from(end == Some("goal"));
                out += m.data.mechanics.charges[1];
            }
        }
    }
    assert!(out > 120, "came out {out} times in 180");
    assert!((1..45).contains(&goals[0]), "{goals:?} of 90");
    assert_eq!(goals[1], 0);
}

#[test]
fn the_keeper_only_leaves_the_goal_for_a_ball_he_reaches_first() {
    let mut m = open_play();
    let d = m.field.dir(1);
    m.owner = None;
    m.last = 9;
    for i in (0..22).filter(|&i| i != 11) {
        m.players[i].pos = d * (i as f32 * 0.5) + V::X * 20.;
    }
    m.players[11] = Runner::new(-d * 50., d, 0);
    // Somebody after it: without a threat the keeper stays.
    m.players[9].pos = -d * 24.;
    let ball = -d * 40. + UP * R;
    let role = |m: &Match, v: V| m.outing(11, ball, v).map(|x| x.0);
    assert_eq!(role(&m, V::ZERO), Some("sweep"));
    // An opponent gets there earlier, a teammate has it, or it is a shot.
    let mut near = m;
    near.players[9].pos = flat(ball) + d * 2.;
    near.last = 14;
    assert_eq!(role(&near, V::ZERO), None);
    near.owner = Some(13);
    assert_eq!(role(&near, V::ZERO), None);
    near.owner = None;
    near.players[9].pos = -d * 24.;
    assert_eq!(role(&near, V::ZERO), Some("sweep"));
    // Slow enough to run after, but only when it is not going in.
    near.players[9].pos = -d * 44. + V::X * 15.;
    assert_eq!(role(&near, -d * 8. + V::X * 5.), Some("sweep"));
    near.players[9].pos = -d * 44. + V::X * 7.;
    assert_eq!(role(&near, -d * 8.), None);
    // Alone with a striker 20 m out: well off the line, not all the way.
    near.players[9].pos = -d * 32.;
    near.owner = Some(9);
    let (kind, at) = near.outing(11, -d * 32.5, V::ZERO).unwrap();
    let out = near.field.z + at.dot(d);
    assert!(kind == "charge" && (3. ..8.).contains(&out), "{out}");
    near.owner = None;
    near.players[9].pos = V::X * 20.;
    assert_eq!(role(&near, V::ZERO), None);
}

#[test]
fn the_keeper_takes_the_ball_off_the_feet_with_the_hands() {
    let mut m = open_play();
    let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
    let d = m.field.dir(1);
    for (i, r) in m.players.iter_mut().enumerate() {
        r.pos = d * 20. + V::X * (i as f32 * 1.5 - 16.);
    }
    let spot = -d * 42.;
    m.dead = None;
    m.since = 500;
    m.players[9] = Runner::new(spot + d * 0.35, -d, 0);
    m.players[11] = Runner::new(spot - d * 1.7, d, 0);
    let ball = &mut w.bodies[id];
    ball.set_translation(spot + UP * R, true);
    ball.set_linvel(V::ZERO, true);
    let mut old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
    for _ in 0..HZ {
        m.tick += 1;
        m.pilot[9] = Some(Command::default());
        m.live(&mut w, id, &mut old);
        if m.held {
            break;
        }
    }
    assert!(m.held && m.owner == Some(11));
    assert_eq!(m.data.mechanics.smothers, [0, 1]);
    let c = m.data.contacts.last().unwrap();
    assert!(c.action == "catch" && c.part.ends_with("glove") && c.ball[1] < 0.4);
}

#[test]
fn hands_are_for_the_own_area_and_not_after_putting_it_down() {
    let mut m = open_play();
    let d = m.field.dir(0);
    assert!(m.gloved(0, -d * 45.) && !m.gloved(1, -d * 45.));
    assert!(!m.gloved(0, -d * 30.) && !m.gloved(0, d * 45.));
    assert!(!m.gloved(0, -d * 45. + V::X * 25.));
    let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
    m.owner = Some(0);
    m.held = true;
    m.put_down(&mut w.bodies[id], 0);
    assert!(!m.held && m.pending == Some(0) && !m.handles(0, -d * 45.));
    assert!(m.handles(1, d * 45.));
}

#[test]
fn a_keeper_who_keeps_the_ball_gives_away_a_corner() {
    let found = (1..40).any(|seed| {
        let c = Options {
            size: 11,
            seconds: 60,
            seed,
            ..Options::default()
        };
        let mut sim = Sim::new(c).unwrap();
        while !sim.done() {
            for i in [0, 11] {
                sim.m.pilot[i] = sim.m.held.then(Command::default);
            }
            sim.advance();
        }
        let e = &sim.m.data.events;
        let Some(k) = e.iter().position(|e| e.kind == "eight_seconds") else {
            return false;
        };
        let got = e[..k].iter().rev().find(|e| e.kind == "catch").unwrap();
        assert!((HOLD..HOLD + 30).contains(&(e[k].tick - got.tick)));
        let corner = e[k..].iter().find(|e| e.kind == "corner").unwrap();
        assert_ne!(corner.team, e[k].team);
        true
    });
    assert!(found);
}
use laws::{COUNT, HOLD, PATIENCE};

#[test]
fn a_slow_restart_is_counted_down_and_then_lost() {
    for (kind, lost) in [("throw", "throw"), ("goal_kick", "corner")] {
        let mut m = open_play();
        let s = Restart::new(kind, 0, V::X * 34.);
        m.since = m.tick;
        // At the usual pace nobody counts.
        m.tick += PATIENCE + COUNT;
        assert!(m.count_down(s).is_none());
        m.tick = m.since;
        m.laws.waste = PATIENCE + COUNT + 60;
        for _ in 0..PATIENCE + COUNT {
            assert!(m.count_down(s).is_none());
            m.tick += 1;
        }
        assert_eq!(m.data.mechanics.countdowns, [1, 0]);
        let other = m.count_down(s).unwrap();
        assert_eq!((other.kind, other.team), (lost, 1));
        // A corner is taken at the end of the side that was too slow.
        assert!(kind == "throw" || other.spot.dot(m.field.dir(1)) > 50.);
    }
}

#[test]
fn only_a_leading_side_wastes_time_and_only_near_the_end() {
    let mut m = open_play();
    m.full = true;
    m.length = 5400 * HZ;
    m.data.score = [1, 0];
    m.tick = m.length / 2;
    assert!(!m.stalls(0));
    m.tick = m.length * 9 / 10;
    assert!(m.stalls(0) && !m.stalls(1));
    m.aggregate = [0, 2];
    assert!(!m.stalls(0) && m.stalls(1));
}

#[test]
fn a_ball_straight_into_goal_counts_only_from_some_restarts() {
    let mut m = open_play();
    let f = m.field;
    let ends = |m: &Match, team: usize| {
        let s = m.straight_in(Restart::new("goal", team, V::ZERO), V::X);
        (s.kind, s.team)
    };
    // Player 7 of blue scores: red kicks off.
    assert_eq!(ends(&m, 1), ("goal", 1));
    for (kind, end) in [
        ("throw", ("goal_kick", 1)),
        ("indirect", ("goal_kick", 1)),
        ("drop", ("goal_kick", 1)),
        ("corner", ("goal", 1)),
        ("free_kick", ("goal", 1)),
        ("kickoff", ("goal", 1)),
    ] {
        m.laws.fresh = Some((kind, 7));
        assert_eq!(ends(&m, 1), end, "{kind}");
        // Into the own goal: a corner for the others.
        assert_eq!(ends(&m, 0), ("corner", 1), "{kind}");
    }
    let s = m.straight_in(Restart::new("goal", 0, V::ZERO), V::X);
    assert!(s.spot.dot(f.dir(1)) > 50.);
}

#[test]
fn the_taker_may_not_touch_it_twice() {
    let mut m = open_play();
    m.restarted(Some("corner"), 7);
    let s = m.touched(7, V::X * 9.).unwrap();
    assert_eq!((s.kind, s.team), ("indirect", 1));
    m.restarted(Some("corner"), 7);
    assert!(m.touched(9, V::ZERO).is_none());
    // After somebody else it is an ordinary ball.
    assert!(m.touched(7, V::ZERO).is_none());
}

#[test]
fn handball_is_a_direct_free_kick_or_a_penalty_and_may_cost_a_card() {
    use referee::Card;
    let d = open_play().field.dir(0);
    let foul = |depth: f32, v: V| {
        let mut m = open_play();
        let s = m.handball(3, -d * depth, v);
        assert_eq!((s.team, m.data.mechanics.handballs), (1, [1, 0]));
        (s.kind, m.notes.due.first().map(|x| x.1 == Card::Red))
    };
    assert_eq!(foul(10., V::ZERO), ("free_kick", None));
    assert_eq!(foul(45., V::ZERO), ("penalty", None));
    // On its way into the goal.
    let shot = -d * 25. + UP * 2.;
    assert_eq!(foul(45., shot), ("penalty", Some(false)));
    assert_eq!(foul(30., shot), ("free_kick", Some(true)));
    assert_eq!(foul(45., -shot + UP * 4.), ("penalty", None));
    // The one with the ball at the feet is never called.
    let mut m = open_play();
    m.owner = Some(3);
    assert!((0..9999).all(|t| {
        m.tick = t;
        !m.handles_foul(3, V::ZERO)
    }));
    m.owner = None;
    m.data.contacts.clear();
    let hits = (0..40_000).filter(|&t| {
        m.tick = t;
        m.handles_foul(3, V::ZERO)
    });
    assert!((400..4000).contains(&hits.count()));
}

#[test]
fn a_high_boot_next_to_an_opponent_is_an_indirect_free_kick() {
    let mut m = open_play();
    m.players[14].pos = V::X * 0.6;
    assert!(m.dangerous(9, UP * 0.7).is_none());
    let s = m.dangerous(9, UP * 1.2).unwrap();
    assert_eq!((s.kind, s.team), ("indirect", 1));
    m.players[14].pos = V::X * 4.;
    assert!(m.dangerous(9, UP * 1.2).is_none());
    // Never from inside the goal area.
    let s = m.indirect(0, m.field.dir(0) * 51.);
    assert!((m.field.z - s.spot.dot(m.field.dir(0)) - 5.5).abs() < 0.01);
}

#[test]
fn who_moved_early_decides_whether_a_penalty_is_taken_again() {
    let judge = |player: usize, goal: bool| {
        let mut m = open_play();
        m.laws.early = Some(laws::Early {
            player,
            team: 0,
            kicked: m.tick,
        });
        // Still on its way: no decision yet.
        assert!(m.review(None).is_none() && m.laws.early.is_some());
        let kind = if goal { "goal" } else { "goal_kick" };
        let s = m.review(Some(Restart::new(kind, 1, V::ZERO))).unwrap();
        (s.kind, s.team)
    };
    // The keeper or a defender: again if it was missed.
    assert_eq!(judge(11, false), ("penalty", 0));
    assert_eq!(judge(14, true), ("goal", 1));
    // A teammate of the taker: again if it went in.
    assert_eq!(judge(4, true), ("penalty", 0));
    assert_eq!(judge(4, false), ("indirect", 1));
}

#[test]
fn a_dropped_ball_goes_to_the_last_touch_or_the_keeper() {
    let mut m = open_play();
    m.last = 14;
    assert_eq!(m.drop_ball(V::ZERO).team, 1);
    m.last = 3;
    assert_eq!(m.drop_ball(V::ZERO).team, 0);
    let own = m.field.dir(1) * -45.;
    assert_eq!(m.drop_ball(own).team, 1);
}

#[test]
fn an_injured_player_is_treated_off_the_pitch_for_a_minute() {
    let mut m = open_play();
    m.laws.hurt = Some((5, false, false));
    m.treat();
    assert!(m.field.gone(5) && m.field.lost(0) == 0);
    m.tick += 60 * HZ - 1;
    m.come_back(true);
    assert!(m.field.gone(5));
    m.tick += 1;
    m.come_back(true);
    assert!(!m.field.gone(5));
    // Back over the touchline.
    assert!(m.players[5].pos.x.abs() > m.field.x - 1.);
    // After a foul that brought a card he may stay.
    m.laws.hurt = Some((5, false, true));
    m.treat();
    assert!(!m.field.gone(5));
    // Too bad to go on: a substitute, or one fewer when none is left.
    m.laws.hurt = Some((5, true, false));
    m.treat();
    assert_eq!((m.data.mechanics.subs[0], m.field.lost(0)), (1, 0));
    m.notes.subs[0] = 5;
    m.laws.hurt = Some((5, true, false));
    m.treat();
    assert_eq!((m.data.mechanics.subs[0], m.field.lost(0)), (1, 1));
}

#[test]
fn six_players_are_too_few() {
    let mut sim = full_match(3);
    for _ in 0..400 {
        sim.advance();
    }
    for i in 15..19 {
        sim.m.leave(i);
    }
    assert!(sim.m.data.abandoned.is_none());
    assert_eq!(sim.m.field.ids(1).count(), 7);
    sim.m.leave(19);
    assert_eq!(sim.m.data.abandoned, Some(1));
    // The others win, whatever the score was.
    sim.m.data.score = [0, 3];
    while !sim.done() {
        sim.advance();
    }
    assert_eq!(sim.settle(None), Some(0));
}

fn stage(stage: Stage, aggregate: [u32; 2]) -> Vec<ResultData> {
    std::thread::scope(|s| {
        let runs: Vec<_> = (1..=18)
            .map(|seed| {
                s.spawn(move || {
                    let c = Options {
                        size: 11,
                        seconds: 5400,
                        seed,
                        stage,
                        aggregate,
                        ..Options::default()
                    };
                    simulate(c, false).unwrap().outcome
                })
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    })
}

#[test]
fn a_league_match_may_be_drawn_and_a_tie_goes_to_extra_time() {
    let extra = |o: &ResultData| o.events.iter().any(|e| e.kind == "extra_time");
    let side = |s: [u32; 2]| (s[0] != s[1]).then(|| usize::from(s[1] > s[0]));
    let mut seen = 0;
    for o in stage(Stage::League, [0, 0]) {
        assert!(!extra(&o) && o.shootout == [0, 0]);
        if o.abandoned.is_none() {
            assert_eq!(o.winner, side(o.score));
        }
        seen += u32::from(o.winner.is_none());
    }
    assert!(seen > 0, "no draw");
    let mut long = 0;
    for o in stage(Stage::Cup, [1, 0])
        .into_iter()
        .filter(|o| o.abandoned.is_none())
    {
        let total = [o.score[0] + 1, o.score[1]];
        let [a, b] = o.added;
        let regular = (5400 + a + b) * HZ;
        let goals = |t: usize| {
            let own = |e: &&Entry| e.kind == "goal" && e.team == t && e.tick <= regular;
            o.events
                .iter()
                .filter(own)
                .filter_map(|e| e.points)
                .sum::<u32>()
        };
        // Level over both matches after the regular time, not in this one.
        let level = goals(0) + 1 == goals(1);
        assert_eq!(extra(&o), level);
        assert_eq!(o.winner, side(total).or(side(o.shootout)));
        assert_eq!(total[0] == total[1], o.shootout != [0, 0]);
        if level {
            long += 1;
            let [c, d] = o.extra_added;
            let end = o.events.iter().rfind(|e| e.kind != "fulltime").unwrap();
            assert!(end.tick > regular);
            if o.shootout == [0, 0] {
                assert!(end.tick <= regular + (1800 + c + d) * HZ + 2 * HZ);
            }
        }
    }
    assert!(long > 0, "no extra time");
}

#[test]
fn extra_time_brings_one_more_substitute() {
    let mut m = open_play();
    m.notes.subs[0] = 5;
    m.notes.windows[0] = 3;
    assert!(!m.replace(4));
    m.laws.extra = true;
    assert!(m.replace(4) && !m.replace(5));
}

#[test]
fn an_excerpt_is_a_piece_of_the_same_match() {
    let c = Options {
        size: 11,
        seconds: 900,
        seed: 4,
        ..Options::default()
    };
    let whole = simulate(c, false).unwrap().outcome;
    let part = excerpt(c, 400, 60, [None, None]).unwrap();
    assert_eq!((part.frames.len(), part.options.seconds), (1801, 60));
    assert!(part.frames[0].tick == 0 && part.frames[1800].tick == 60 * HZ);
    let from = 400 * HZ;
    let same: Vec<_> = whole
        .contacts
        .iter()
        .filter(|c| (from..=from + 60 * HZ).contains(&c.tick))
        .map(|c| (c.tick - from, c.player, c.ball))
        .collect();
    let cut: Vec<_> = part
        .outcome
        .contacts
        .iter()
        .map(|c| (c.tick, c.player, c.ball))
        .collect();
    assert!(same.len() > 20);
    assert_eq!(same, cut);
    assert!(excerpt(c, 880, 60, [None, None]).is_err());
}

#[test]
fn a_stoppage_leaves_time_for_whoever_comes_on() {
    let mut m = open_play();
    m.full = true;
    let usual = m.wait("throw");
    assert!(usual < laws::ENTRY);
    m.notes.subs[0] = 0;
    assert!(m.replace(4));
    assert_eq!(m.wait("throw"), laws::ENTRY);
    // Only at that restart, and never in a short match.
    m.full = false;
    assert_eq!(m.wait("throw"), usual);
    m.full = true;
    m.change_players("throw");
    assert_eq!(m.wait("throw"), usual);
    // Back after treatment: at a restart it counts, in open play it does not.
    for (playing, wait) in [(true, usual), (false, laws::ENTRY)] {
        m.step_out(5, true);
        m.tick += 60 * HZ;
        m.come_back(playing);
        assert_eq!(m.wait("throw"), wait);
    }
}

#[test]
fn delayed_dismissal_precedes_the_shootout_order() {
    let mut sim = Sim::new(Options {
        size: 11,
        composure: true,
        decide: true,
        ..Options::default()
    })
    .unwrap();
    let striker = (1..11)
        .max_by(|&a, &b| sim.m.skills[a].guile.total_cmp(&sim.m.skills[b].guile))
        .unwrap();
    sim.m.notes.due.push((striker, referee::Card::Red));
    sim.settle(None);
    assert!(sim.m.field.gone(striker));
    let events = &sim.m.data.events;
    let pos = |kind: &str| events.iter().position(|e| e.kind == kind).unwrap();
    assert!(pos("red") < pos("shootout"));
    assert!(events.iter().any(|e| e.kind == "penalty"));
    assert!(
        !events
            .iter()
            .any(|e| e.kind == "penalty" && e.player == Some(striker))
    );
}

#[test]
fn fifth_dismissal_on_the_whistle_ends_even_a_draw() {
    let mut sim = Sim::new(Options {
        size: 11,
        composure: true,
        decide: true,
        ..Options::default()
    })
    .unwrap();
    for i in 15..19 {
        sim.m.leave(i);
    }
    sim.m.notes.due.push((19, referee::Card::Red));
    assert_eq!(sim.settle(None), Some(0));
    assert_eq!(sim.m.data.abandoned, Some(1));
    assert!(!sim.m.data.events.iter().any(|e| e.kind == "shootout"));
}
