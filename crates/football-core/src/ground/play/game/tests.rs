use super::*;

fn setup_game() -> (Match, PhysicsWorld, RigidBodyHandle) {
    let mut m = Match::new(Options::default());
    let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
    m.restart(Restart::new("kickoff", 0, V::ZERO), &mut world.bodies[id]);
    (m, world, id)
}

#[test]
fn both_ends_require_the_whole_ball_and_swap_at_half_time() {
    let mut f = setup_game().0.field;
    for half in [0, 1] {
        f.half = half;
        for attacking in 0..2 {
            let d = f.dir(attacking);
            let p = d * f.z + UP;
            assert!(f.boundary(p, p + d * 0.1, attacking).is_none());
            let goal = f.boundary(p, p + d * 0.12, attacking).unwrap();
            assert_eq!((goal.kind, goal.team), ("goal", 1 - attacking));
            for miss in [p + V::X * 3.6, p + UP * 1.4] {
                assert_eq!(
                    f.boundary(miss, miss + d, attacking).unwrap().kind,
                    "goal_kick"
                );
                let corner = f.boundary(miss, miss + d, 1 - attacking).unwrap();
                assert_eq!((corner.kind, corner.team), ("corner", attacking));
                assert_eq!(corner.spot.x.abs(), f.x);
            }
        }
    }
}
#[test]
fn corner_uses_first_plane_crossed() {
    let f = setup_game().0.field;
    let p = V::new(f.x, R, f.z);
    let r = f.boundary(p, p + V::new(0.6, 0., 0.2), 0).unwrap();
    assert_eq!((r.kind, r.team), ("throw", 1));
    assert_eq!(
        f.boundary(p, p + V::new(0.2, 0., 0.6), 0).unwrap().kind,
        "corner"
    );
}
#[test]
fn offside_is_frozen_at_release_and_enforced_only_on_involvement() {
    let (mut m, mut w, id) = setup_game();
    let ball = &mut w.bodies[id];
    let d = m.field.dir(0);
    for j in m.field.ids(1) {
        m.players[j].pos = d * 8. + V::X * 5.;
    }
    m.players[7].pos = d * 28.;
    m.players[4].pos = d * 16.;
    m.players[3].pos = d * 8.;
    assert_eq!(m.field.offside(0, V::ZERO, &m.players), 1 << 4);
    assert_eq!(m.field.offside(0, d * 17., &m.players), 0);
    let plan = Plan {
        kind: "pass",
        target: d * 16.,
        receiver: Some(4),
    };
    m.kick(ball, 6, plan);
    assert_eq!(m.offside, 1 << 4);
    m.players[4] = Runner::new(d * 4., d, 0);
    ball.set_translation(d * 4. + UP * R, true);
    let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
    let toe = old[4].points[3];
    ball.set_translation(toe + UP * 0.025, true);
    let call = m.contacts(ball, toe + UP * 0.025 - F * 0.3, &old).unwrap();
    assert_eq!((call.kind, call.team), ("offside", 1));
    for kind in ["throw", "corner", "goal_kick"] {
        m.players[4].pos = d * 16.;
        m.dead = Some(Restart::new(kind, 0, V::ZERO));
        m.kick(ball, 6, plan);
        assert_eq!(m.offside, 0);
    }
}
#[test]
fn late_challenge_inside_and_outside_box() {
    for (depth, kind) in [(26., "penalty"), (14., "free_kick")] {
        let (mut m, mut world, id) = setup_game();
        let pos = F * depth;
        m.tick = 61;
        m.dead = None;
        m.owner = Some(4);
        m.players[4] = Runner::new(pos, F, 0);
        m.players[9] = Runner::new(pos - F * 0.53, F, 0);
        m.players[9].vel = F * 5.;
        let call = m.movement(pos + F * 0.3, V::ZERO).unwrap();
        assert_eq!((call.kind, call.team), (kind, 0));
        m.restart(call, &mut world.bodies[id]);
        assert_eq!(world.bodies[id].translation(), call.spot);
        if kind == "penalty" {
            assert_eq!(call.spot.z, -21.);
            assert_eq!(
                m.field
                    .decide(m.last, call.spot, &m.players, Style::Balanced, Some(kind))
                    .kind,
                "shot"
            );
        }
    }
}
#[test]
fn pass_selection_avoids_blocked_lane() {
    let (mut m, _, _) = setup_game();
    for (i, player) in m.players.iter_mut().enumerate() {
        player.pos = if i < 7 { V::ZERO } else { F * 23. };
    }
    m.players[2].pos = F * 11.;
    m.players[3].pos = F * 9. + V::X * 8.;
    let decide = |m: &Match| {
        m.field
            .decide(6, V::ZERO, &m.players, Style::Balanced, Some("free_kick"))
            .receiver
    };
    assert_eq!(decide(&m), Some(2));
    m.players[9].pos = F * 6.;
    assert_eq!(decide(&m), Some(3));
}
#[test]
fn pressing_commits_an_extra_runner_and_wide_spreads_support() {
    let (mut m, _, _) = setup_game();
    m.owner = Some(6);
    for (style, count) in [(Style::Press, 2), (Style::Balanced, 1)] {
        m.styles[1] = style;
        m.plan(V::ZERO, V::ZERO);
        assert_eq!(m.roles.iter().filter(|&&r| r == "press").count(), count);
    }
    let width = |style| m.field.shape(3, V::ZERO, true, style).x.abs();
    assert!(width(Style::Wide) > width(Style::Balanced));
}
#[test]
fn batch_and_recorded_match_are_identical() {
    let options = Options {
        seconds: 12,
        ..Options::default()
    };
    let a = simulate(options, false).unwrap();
    let b = simulate(options, true).unwrap();
    assert_eq!(a.outcome, b.outcome);
    assert_eq!(b.frames.len(), 361);
    assert!(a.frames.is_empty());
}

#[test]
fn restarts_keep_clearance_and_separate_players() {
    for (size, shapes) in [(7, [231, 321]), (11, [442, 433])] {
        let mut m = Match::new(Options {
            size,
            shapes,
            ..Options::default()
        });
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let f = m.field;
        for team in 0..2 {
            for (kind, spot) in [
                ("kickoff", V::ZERO),
                ("corner", f.dir(team) * f.z + V::X * f.x),
                ("goal_kick", -f.dir(team) * (f.z - 5.5)),
                ("throw", V::X * f.x),
                ("penalty", f.dir(team) * (f.z - 11.)),
                ("free_kick", F * 8.),
            ] {
                let call = Restart::new(kind, team, spot);
                m.restart(call, &mut world.bodies[id]);
                for (j, p) in m.players.iter().enumerate() {
                    for other in &m.players[..j] {
                        assert!(p.pos.distance(other.pos) > 0.53, "{kind} {size}");
                    }
                    if j / size != team && j % size != 0 {
                        assert!(p.pos.distance(spot) >= if kind == "throw" { 1.99 } else { 9.14 });
                    }
                }
                let plan = f.decide(m.last, spot, &m.players, m.styles[team], Some(kind));
                m.kick(&mut world.bodies[id], m.last, plan);
                assert!(m.dead.is_none() && world.bodies[id].linvel().length() > 1.);
            }
        }
    }
}

#[test]
fn repeated_sprints_cost_more_than_jogging_and_rest_recovers_burst() {
    let mut jog = Fitness::default();
    let mut fast = jog;
    for tick in 0..HZ * 12 {
        jog.step(2., 0., false);
        fast.step(7., 8., tick == 5);
    }
    assert!(fast.capacity() < jog.capacity() && fast.energy < jog.energy);
    assert!(fast.sprint_m > 83. && fast.jumps == 1);
    let tired = fast;
    for _ in 0..HZ * 6 {
        fast.step(0., 0., false);
    }
    assert!(fast.burst > tired.burst && fast.energy == tired.energy);
    fast.rest(true);
    assert!(fast.energy <= 1. && fast.burst == 1.);
}

#[test]
fn no_foot_contact_no_pass_or_control() {
    let (mut m, mut w, id) = setup_game();
    let b = &mut w.bodies[id];
    m.dead = None;
    m.owner = Some(4);
    let r = m.players[4];
    let start = r.pos + V::X * 0.5 + UP * R;
    b.set_translation(start, true);
    let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
    m.tick = 360;
    m.strike = Some((
        4,
        Plan {
            kind: "pass",
            target: F * 8.,
            receiver: Some(6),
        },
        345,
    ));
    m.contacts(b, start, &old);
    assert_eq!(m.data.passes, [0, 0]);
    assert!(m.data.contacts.is_empty());
    m.trial = Some((4, 355));
    m.owner = None;
    m.contacts(b, start, &old);
    assert_eq!(m.owner, None);
    b.set_linvel(V::X * 10., true);
    m.contacts(b, start, &old);
    assert_eq!(m.trial, None);
}

#[test]
fn keeper_hand_sweep_catches_soft_ball_and_parries_fast_ball() {
    for (speed, held) in [(8., true), (29., false)] {
        let (mut m, mut w, id) = setup_game();
        m.dead = None;
        m.tick = 100;
        let base = m.players[0].pos + UP * 1.0 + F * 0.48;
        for _ in 0..36 {
            m.reach(base, V::ZERO);
        }
        let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
        let glove = old[0].points[5];
        let b = &mut w.bodies[id];
        let start = glove + F * 0.24;
        b.set_translation(start - F * speed * DT, true);
        b.set_linvel(-F * speed, true);
        m.contacts(b, start, &old);
        assert_eq!(m.held, held);
        assert_eq!(
            m.data.contacts[0].action,
            if held { "catch" } else { "parry" }
        );
        assert_eq!(m.data.saves, [1, 0]);
        assert!(b.linvel().dot(F) >= 0.);
    }
}

#[test]
fn tackle_does_not_immediately_transfer_possession() {
    let (mut m, mut w, id) = setup_game();
    m.dead = None;
    m.owner = Some(4);
    m.control = Some(0);
    m.last = 4;
    m.roles[10] = "press";
    m.tick = 100;
    let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
    let toe = old[10].points[4];
    let b = &mut w.bodies[id];
    let start = toe + UP * 0.025 + F * 0.18;
    b.set_translation(start - F * 0.04, true);
    b.set_linvel(-F * 4.8, true);
    m.contacts(b, start, &old);
    assert!(m.owner.is_none() && m.trial == Some((10, 100)));
    assert_eq!(m.data.turnovers, 0);
    m.tick += 22;
    m.contacts(b, b.translation(), &old);
    assert_eq!(m.owner, Some(10));
    assert_eq!(m.data.turnovers, 1);
}

#[test]
fn header_uses_the_jump_and_nod_velocity() {
    let (mut m, mut w, id) = setup_game();
    m.dead = None;
    // Player 6 heads the ball midway through the nod, clear of everyone else.
    m.players[6] = Runner::new(F * 10. + V::X * 15., F, 0);
    m.targets[6] = m.players[6].pos;
    m.since = 50;
    m.tick = 98;
    m.jump[6] = Some(60);
    let mut old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
    let far = m.players[6].pos + F * 3. + UP * 4.;
    w.bodies[id].set_translation(far, true);
    m.tick = 99;
    assert!(m.live(&mut w, id, &mut old).is_none());
    assert!(m.data.contacts.is_empty());
    let before = m.pose(6).points[0];
    let ball = &mut w.bodies[id];
    ball.set_translation(before + F * (R + 0.115 + 0.03), true);
    ball.set_linvel(-F * 10., true);
    ball.set_angvel(V::ZERO, true);
    m.tick = 100;
    assert!(m.live(&mut w, id, &mut old).is_none());
    let speed = (m.pose(6).points[0] - before) / DT;
    assert!(speed.dot(F) > 1. && speed.y < -0.1, "{speed:?}");
    let [hit] = m.data.contacts.as_slice() else {
        panic!("expected one header: {:?}", m.data.contacts);
    };
    assert_eq!((hit.player, hit.part), (6, "head"));
    let n = (V::from_array(hit.ball) - V::from_array(hit.center)).normalize();
    let v = V::from_array(hit.before);
    let expected = v + header::impulse(v - speed, n) / MASS;
    let error = expected.distance(V::from_array(hit.after));
    assert!(error < 0.02, "{error}");
}

// Roll the ball onto a player's right boot at a controllable speed.
fn roll_onto_boot(m: &mut Match, b: &mut RigidBody, i: usize) {
    let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
    let d = m.field.dir(i / 7);
    let start = old[i].points[4] + UP * 0.025 + d * 0.18;
    b.set_translation(start - d * 0.04, true);
    b.set_linvel(-d * 4.8, true);
    assert!(m.contacts(b, start, &old).is_none());
}

#[test]
fn teammate_touch_is_not_a_tackle() {
    for (toucher, tackled) in [(5, false), (10, true)] {
        let (mut m, mut w, id) = setup_game();
        m.dead = None;
        m.owner = Some(4);
        m.control = Some(0);
        m.last = 4;
        m.roles[toucher] = "press";
        m.tick = 100;
        roll_onto_boot(&mut m, &mut w.bodies[id], toucher);
        assert_eq!(m.trial, Some((toucher, 100)));
        assert_eq!(m.owner, None);
        assert_eq!(m.recovery[4] > m.tick, tackled);
        assert_eq!(m.data.events.iter().any(|e| e.kind == "tackle"), tackled);
    }
}

#[test]
fn touches_refresh_offside_but_a_block_does_not_play_opponents_onside() {
    let flag = 1 << 4;
    // A deliberate trap by either side ends the phase of the earlier pass.
    for toucher in [5, 10] {
        let (mut m, mut w, id) = setup_game();
        m.dead = None;
        m.tick = 100;
        m.last = 6;
        m.offside = flag;
        m.roles[toucher] = "press";
        let b = &mut w.bodies[id];
        roll_onto_boot(&mut m, b, toucher);
        assert_eq!(m.trial, Some((toucher, 100)));
        // Lose it before control is confirmed.
        b.set_linvel(V::X * 12., true);
        let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
        m.contacts(b, b.translation(), &old);
        assert_eq!((m.trial, m.owner), (None, None));
        assert_eq!(m.offside & flag, 0, "toucher {toucher}");
    }
    // An involuntary block refreshes only the blocker's own side.
    for (toucher, kept) in [(5, 0), (10, flag)] {
        let (mut m, mut w, id) = setup_game();
        m.dead = None;
        m.tick = 100;
        m.last = 6;
        m.offside = flag;
        m.roles[toucher] = "support";
        roll_onto_boot(&mut m, &mut w.bodies[id], toucher);
        assert_eq!(m.data.contacts[0].action, "block");
        assert_eq!(m.offside & flag, kept, "toucher {toucher}");
    }
}

#[test]
fn seeds_are_repeatable_and_vary_the_match() {
    let run = |seed| {
        let c = Options {
            size: 11,
            seconds: 40,
            seed,
            ..Options::default()
        };
        simulate(c, false).unwrap().outcome
    };
    assert_eq!(run(7), run(7));
    assert_ne!(run(7), run(8));
    assert_ne!(run(0), run(7));
}
#[test]
fn kick_noise_is_small_unbiased_and_off_for_seed_zero() {
    assert_eq!(Noise::new(0).kick(F, 20.), (F, 20.));
    let mut noise = Noise::new(3);
    let n = 20_000;
    let (mut turn, mut power, mut spread) = (0., 0., 0.);
    for _ in 0..n {
        let (dir, speed) = noise.kick(F, 1.);
        let angle = dir.x.atan2(-dir.z);
        assert!(angle.abs() < 0.079 && (speed - 1.).abs() < 0.076);
        turn += angle / n as f32;
        power += (speed - 1.) / n as f32;
        spread += angle * angle / n as f32;
    }
    assert!(turn.abs() < 0.001 && power.abs() < 0.001);
    assert!((spread.sqrt() - 0.026).abs() < 0.001);
}

// Eleven a side at kickoff shape, blue 9 on the ball near halfway.
pub(super) fn open_play() -> Match {
    let mut m = Match::new(Options {
        size: 11,
        blue: Style::Balanced,
        red: Style::Balanced,
        ..Options::default()
    });
    for i in 0..22 {
        m.players[i] = Runner::new(m.field.anchor(i), m.field.dir(i / 11), 0);
    }
    m.owner = Some(9);
    m.last = 9;
    m.control = Some(0);
    m.tick = 600;
    m
}
fn count(m: &Match, role: &str) -> usize {
    m.roles.iter().filter(|&&r| r == role).count()
}

#[test]
fn a_pressed_carrier_gets_two_separate_passing_options() {
    let mut m = open_play();
    let p = m.players[9].pos;
    m.players[20].pos = p + V::X * 6.;
    m.plan(p, V::ZERO);
    assert_eq!(count(&m, "show"), 0);
    m.players[20].pos = p + F * 2.;
    m.plan(p, V::ZERO);
    let spots: Vec<_> = (0..11).filter(|&i| m.roles[i] == "show").collect();
    assert_eq!(spots.len(), 2);
    let [a, b] = [m.targets[spots[0]], m.targets[spots[1]]];
    assert!(a.distance(b) > 6.9);
    for t in [a, b] {
        assert!(m.field.lane(p, t, 0, &m.players) > 0.);
    }
}

#[test]
fn attackers_hold_the_line_against_a_high_defence() {
    let mut m = open_play();
    let d = m.field.dir(0);
    // The whole red back line steps up to ten metres past halfway.
    for r in &mut m.players[12..] {
        r.pos = d * 10. + V::X * r.pos.x;
    }
    let p = d * 4.;
    m.players[9].pos = p;
    m.plan(p, V::ZERO);
    assert_eq!(count(&m, "run"), 1);
    let line = m.field.line(0, p, &m.players);
    assert!((line - 10.).abs() < 1e-3);
    for i in 1..11 {
        assert!(m.targets[i].dot(d) < line, "{i} {}", m.roles[i]);
    }
}

#[test]
fn through_ball_needs_space_that_the_runner_reaches_first() {
    let mut m = open_play();
    let d = m.field.dir(0);
    for (i, r) in m.players.iter_mut().enumerate().take(11).skip(1) {
        r.pos = -d * 20. + V::X * (i as f32 * 3. - 16.);
    }
    for (i, r) in m.players.iter_mut().enumerate().take(22).skip(12) {
        r.pos = d * 6. + V::X * (12. + i as f32);
    }
    m.players[12].pos = d * 12. + V::X * 20.;
    let p = V::ZERO;
    m.players[9].pos = p;
    m.players[10].pos = d * 11. - V::X * 4.;
    m.players[10].vel = d * 5.;
    let decide = |m: &Match| m.field.decide(9, p, &m.players, Style::Balanced, None);
    let plan = decide(&m);
    assert_eq!((plan.kind, plan.receiver), ("through", Some(10)));
    assert!(plan.target.dot(d) > m.field.line(0, p, &m.players) + 2.);
    // A sweeping goalkeeper takes the same ball away.
    m.players[11].pos = d * 22. - V::X * 4.;
    assert_ne!(decide(&m).kind, "through");
}

#[test]
fn long_pressing_winds_a_player_and_a_fresher_one_takes_over() {
    let mut fit = Fitness::default();
    let mut ticks = 0;
    while fit.burst >= 0.35 {
        fit.press();
        fit.step(3., 0., false);
        ticks += 1;
    }
    assert!((8 * HZ..20 * HZ).contains(&ticks), "{ticks}");

    let mut m = open_play();
    let p = m.players[9].pos;
    m.players[20].pos = p + F * 1.5;
    m.players[21].pos = p + F * 4.;
    m.plan(p, V::ZERO);
    assert_eq!(m.roles[20], "press");
    m.winded[20] = true;
    m.plan(p, V::ZERO);
    assert_eq!(m.roles[21], "press");
    assert_ne!(m.roles[20], "press");
    // With nobody close enough to relieve them, they delay instead.
    m.players[21].pos = p + F * 25.;
    m.plan(p, V::ZERO);
    assert_eq!(m.roles[20], "contain");
}

#[test]
fn carrier_drives_into_space_but_not_into_a_defender() {
    let mut m = open_play();
    let d = m.field.dir(0);
    for (i, r) in m.players.iter_mut().enumerate().take(22).skip(12) {
        r.pos = d * 40. + V::X * (i as f32 * 2. - 34.);
    }
    let p = V::ZERO;
    m.players[9].pos = p;
    m.plan(p, V::ZERO);
    assert_eq!(m.roles[9], "drive");
    m.players[20].pos = d * 6.;
    m.plan(p, V::ZERO);
    assert_eq!(m.roles[9], "carry");
}

/// A carrier on the run with the ball, opponents far behind.
fn runaway() -> (Match, PhysicsWorld, RigidBodyHandle, Vec<Rig>) {
    let mut m = open_play();
    let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
    let d = m.field.dir(0);
    for (i, r) in m.players.iter_mut().enumerate() {
        if i != 9 && i != 11 {
            r.pos = V::X * (i as f32 * 2.5 - 27.) - d * 45.;
        }
    }
    let start = -d * 20.;
    m.players[9] = Runner::new(start, d, 0);
    m.players[9].vel = d * 3.;
    m.since = m.tick.saturating_sub(60);
    let b = &mut w.bodies[id];
    b.set_translation(start + d * 0.35 + UP * R, true);
    b.set_linvel(d * 3., true);
    b.set_angvel(UP.cross(d) * 3. / R, true);
    let old = (0..22).map(|i| m.pose(i)).collect();
    (m, w, id, old)
}

#[test]
fn a_carrier_with_open_grass_runs_at_pace_and_keeps_the_ball() {
    let (mut m, mut w, id, mut old) = runaway();
    let d = m.field.dir(0);
    let from = m.players[9].pos;
    let (mut far, mut top) = (0_f32, 0_f32);
    for _ in 0..3 * HZ {
        m.tick += 1;
        m.live(&mut w, id, &mut old);
        assert_eq!(
            m.owner,
            Some(9),
            "lost after {:.1} m",
            (m.players[9].pos - from).dot(d)
        );
        far = far.max(flat(w.bodies[id].translation()).distance(m.players[9].pos));
        top = top.max(m.players[9].vel.length());
    }
    let run = (m.players[9].pos - from).dot(d);
    assert!(run > 15., "{run} m in three seconds");
    assert!(top > 6. && top < RUSH * m.skills[9].pace + 0.1, "{top} m/s");
    // Off the foot, but never a pass to nobody.
    assert!((0.5..2.4).contains(&far), "{far}");
    let touches = m.data.contacts.iter().filter(|c| c.player == 9).count();
    assert!((4..16).contains(&touches), "{touches}");
    assert_eq!(m.data.mechanics.rushes, [1, 0]);
}

#[test]
fn running_at_pace_needs_room_and_breath() {
    let (mut m, _, _, _) = runaway();
    let d = m.field.dir(0);
    let p = m.players[9].pos;
    assert!(m.open_run(9, p).is_some());
    // Somebody waits ahead: no start, but one already running goes on.
    m.players[20].pos = p + d * 9.;
    m.players[19].pos = p + d * 9. + V::X * 5.;
    m.players[18].pos = p + d * 9. - V::X * 5.;
    assert!(m.open_run(9, p).is_none());
    m.roles[9] = "rush";
    assert!(m.open_run(9, p).is_some());
    m.players[20].pos = p + d * 3.;
    m.players[19].pos = p + d * 3. + V::X * 1.5;
    m.players[18].pos = p + d * 3. - V::X * 1.5;
    assert!(m.open_run(9, p).is_none());
    // The ball is caught up with before anything else.
    assert!(m.open_run(9, p + d * 1.2).is_some());
    let (mut m, _, _, _) = runaway();
    m.data.fitness[9].burst = 0.4;
    assert!(m.open_run(9, p).is_none());
}

#[test]
fn edge_of_box_shot_needs_a_visible_gap() {
    let mut m = open_play();
    let d = m.field.dir(0);
    let p = d * (m.field.z - 22.);
    m.players[9].pos = p;
    for (i, r) in m.players.iter_mut().enumerate().take(22).skip(12) {
        r.pos = p + V::X * (12. + i as f32);
    }
    // One man goal-side but wide: not through on goal, and still a gap.
    m.players[13].pos = p + d * 3. + V::X * 5.;
    let kind = |m: &Match| m.field.decide(9, p, &m.players, Style::Balanced, None).kind;
    assert_eq!(kind(&m), "shot");
    let keeper = m.players[11].pos;
    let aim = d * m.field.z + V::X * if keeper.x > 0. { -1.9 } else { 1.9 };
    m.players[12].pos = p + (aim - p).normalize() * 3.;
    assert_ne!(kind(&m), "shot");
}

#[test]
fn runner_goes_when_the_through_ball_is_being_struck() {
    let mut m = open_play();
    let d = m.field.dir(0);
    let p = m.players[9].pos;
    let target = d * 40.;
    let plan = Plan {
        kind: "through",
        target,
        receiver: Some(10),
    };
    m.plan(p, V::ZERO);
    assert_ne!(m.targets[10], target);
    m.strike = Some((9, plan, m.tick));
    m.plan(p, V::ZERO);
    assert_eq!((m.roles[10], m.targets[10]), ("run", target));
}

#[test]
fn driving_carrier_recovers_a_ball_left_behind() {
    let mut m = open_play();
    let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
    let d = m.field.dir(0);
    for (i, r) in m.players.iter_mut().enumerate() {
        if i != 9 {
            r.pos = V::X * (i as f32 * 2.5 - 27.) - d * 30.;
        }
    }
    // The carrier has overrun a stationary ball with nobody near.
    m.players[9] = Runner::new(d * 0.45, d, 0);
    m.since = m.tick;
    let b = &mut w.bodies[id];
    b.set_translation(UP * R, true);
    b.set_linvel(V::ZERO, true);
    b.set_angvel(V::ZERO, true);
    let mut old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
    for _ in 0..3 * HZ {
        m.tick += 1;
        m.live(&mut w, id, &mut old);
    }
    assert!(!m.data.contacts.is_empty());
    assert!(w.bodies[id].translation().dot(d) > 2.);
}

#[test]
fn a_ball_resting_on_the_touchline_stays_in_play() {
    for owned in [false, true] {
        let mut m = open_play();
        let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let d = m.field.dir(0);
        let spot = V::X * m.field.x + d * 5.;
        m.players[9] = Runner::new(spot - V::X * 0.5, d, 0);
        m.owner = owned.then_some(9);
        m.since = m.tick;
        let b = &mut w.bodies[id];
        b.set_translation(spot + UP * R, true);
        b.set_linvel(V::ZERO, true);
        b.set_angvel(V::ZERO, true);
        let mut old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
        for _ in 0..4 * HZ {
            m.tick += 1;
            if m.live(&mut w, id, &mut old).is_some() {
                break;
            }
        }
        assert!(!m.data.contacts.is_empty(), "owned {owned}");
    }
}

// Blue right winger on the ball, `left` metres from the goal line, with the
// red team parked in front of goal and nobody on that wing.
fn wing_play(left: f32) -> (Match, V, f32) {
    let mut m = open_play();
    let f = m.field;
    let d = f.dir(0);
    let s = f.anchor(10).x.signum();
    let p = V::X * s * 26. + d * (f.z - left);
    for (k, r) in m.players[12..].iter_mut().enumerate() {
        r.pos = d * (f.z - 9.) + V::X * (k as f32 * 2. - 9.);
    }
    for (i, r) in m.players.iter_mut().enumerate().take(11).skip(1) {
        r.pos = f.anchor(i) + d * 30.;
    }
    m.players[10].pos = p;
    m.owner = Some(10);
    m.last = 10;
    m.since = m.tick - 12;
    (m, p, s)
}

#[test]
fn full_back_overlaps_onside_and_ahead_of_the_winger() {
    let (mut m, p, s) = wing_play(28.);
    let d = m.field.dir(0);
    m.players[4].pos = p - d * 10.;
    m.players[1].pos = p - d * 10. - V::X * s * 45.;
    m.plan(p, V::ZERO);
    let who: Vec<_> = (0..11).filter(|&i| m.roles[i] == "overlap").collect();
    assert_eq!(who.len(), 1);
    let i = who[0];
    assert!(m.field.anchor(i).x * s > 0.);
    let t = m.targets[i];
    assert!(t.dot(d) > p.dot(d) + 5. && t.x * s > p.x * s + 3.);
    assert!(t.dot(d) < m.field.line(0, p, &m.players));
    // No overlap from a central position.
    m.plan(d * 24., V::ZERO);
    assert!(m.roles.iter().all(|&r| r != "overlap"));
}

#[test]
fn winger_runs_to_the_byline_then_turns_along_it() {
    let (mut m, p, s) = wing_play(20.);
    let f = m.field;
    let d = f.dir(0);
    let decide = |m: &Match| f.decide(10, p, &m.players, Style::Wide, None).kind;
    assert_eq!(decide(&m), "carry");
    m.players[12].pos = p + d * 2.;
    assert_ne!(decide(&m), "carry");
    let deep = V::X * s * 20. + d * (f.z - 3.);
    assert_eq!(f.heading(0, p), d);
    assert!(f.heading(0, deep).x * s < -0.9);
    // In front of goal the way is always forward.
    assert_eq!(f.heading(0, d * (f.z - 3.)), d);
}

#[test]
fn cutback_goes_behind_the_ball_to_a_free_teammate() {
    let (mut m, _, s) = wing_play(4.);
    let f = m.field;
    let d = f.dir(0);
    let p = V::X * s * 15. + d * (f.z - 4.);
    m.players[10].pos = p;
    for (k, r) in m.players[12..].iter_mut().enumerate() {
        r.pos = d * (f.z - 3.) - V::X * s * (k as f32);
    }
    for (i, r) in m.players.iter_mut().enumerate().take(10).skip(1) {
        r.pos = -d * 10. + V::X * i as f32;
    }
    m.players[7].pos = d * (f.z - 12.) + V::X * s;
    let decide = |m: &Match| f.decide(10, p, &m.players, Style::Wide, None);
    let plan = decide(&m);
    assert_eq!((plan.kind, plan.receiver), ("cutback", Some(7)));
    assert!(plan.target.dot(d) < p.dot(d) - 1.5);
    // A defender on the passing lane takes it away.
    m.players[12].pos = p.lerp(m.players[7].pos, 0.5);
    assert_ne!(decide(&m).kind, "cutback");
}

#[test]
fn three_runners_fill_the_box_and_attack_the_ball_when_struck() {
    let (mut m, p, s) = wing_play(16.);
    let f = m.field;
    let d = f.dir(0);
    m.plan(p, V::ZERO);
    let line = f.line(0, p, &m.players);
    let zones = f.zones(0, s);
    let find = |m: &Match, role: &str| (0..11).find(|&i| m.roles[i] == role).unwrap();
    let mut seen = Vec::new();
    for (role, _) in zones {
        let i = find(&m, role);
        assert!(!seen.contains(&i) && f.anchor(i).dot(d) > -f.z * 0.42);
        assert!(m.targets[i].dot(d) < line);
        seen.push(i);
    }
    // Ball in the air: no more waiting on the line.
    m.owner = None;
    m.crossing = Some(s);
    m.pending = Some(seen[1]);
    m.plan(p, V::ZERO);
    let near = find(&m, "near");
    assert_eq!(m.targets[near], zones[0].1);
}

#[test]
fn wing_play_leaves_corners_alone() {
    let (mut m, p, s) = wing_play(16.);
    let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
    let plan = Plan {
        kind: "cross",
        target: m.field.zones(0, s)[1].1,
        receiver: Some(9),
    };
    m.dead = Some(Restart::new("corner", 0, p));
    m.kick(&mut w.bodies[id], 10, plan);
    assert_eq!(m.crossing, None);
    assert_eq!(m.data.mechanics.box_arrivals, [0, 0]);
    m.owner = Some(10);
    m.kick(&mut w.bodies[id], 10, plan);
    assert!(m.crossing.is_some());
}

#[test]
fn foot_reaches_a_dead_ball_faster_than_the_stance_pulls_it_back() {
    // Two players leaning on each other over a dead ball once froze a match:
    // the stance moves a foot back at up to 8.5 m/s, cancelling the reach.
    const STANCE: f32 = 8.5 * DT;
    for (speed, stab) in [(0., true), (3., false)] {
        let mut m = open_play();
        m.owner = None;
        let r = m.players[9];
        let foot = usize::from(r.toes[0].dot(side(r.face)) < r.toes[1].dot(side(r.face)));
        let p = r.pos + r.face * 0.40 + side(r.face) * 0.1 * sign(foot) + UP * R;
        m.reach(p, r.face * speed);
        let moved = (0..2)
            .map(|j| m.players[9].toes[j].distance(r.toes[j]))
            .fold(0., f32::max);
        assert!(moved > 0.);
        assert_eq!(moved > STANCE, stab, "{speed} {moved}");
    }
}

// Red defends `wing_play`: full back on the winger, one midfielder close by.
fn wide_defence() -> (Match, V, f32, usize, usize) {
    let (mut m, p, s) = wing_play(28.);
    let f = m.field;
    let d = f.dir(0);
    let back = (12..16)
        .max_by(|&a, &b| (f.anchor(a).x * s).total_cmp(&(f.anchor(b).x * s)))
        .unwrap();
    m.players[back].pos = p + d * 2.;
    m.players[17].pos = p - V::X * s * 5.;
    for (i, r) in m.players.iter_mut().enumerate().take(10).skip(1) {
        r.pos = -d * 20. + V::X * (i as f32 * 3. - 15.);
    }
    (m, p, s, back, 17)
}

#[test]
fn full_back_hands_the_winger_over_and_follows_the_overlap() {
    let (mut m, p, s, back, mid) = wide_defence();
    let d = m.field.dir(0);
    m.plan(p, V::ZERO);
    assert_eq!(m.roles[back], "press");
    assert!(m.roles.iter().all(|&r| r != "cover"));
    // Somebody runs past the winger on the outside.
    m.players[4].pos = p + d * 6. + V::X * s * 3.;
    m.players[4].vel = d * 5.;
    m.plan(p, V::ZERO);
    assert_eq!((m.roles[back], m.roles[mid]), ("cover", "press"));
    assert_eq!(m.data.mechanics.handovers, [0, 1]);
    // Goal side of the runner, and counted once while it lasts.
    assert!(m.targets[back].dot(d) > m.players[4].pos.dot(d) + 1.);
    m.plan(p, V::ZERO);
    assert_eq!(m.data.mechanics.handovers, [0, 1]);
}

#[test]
fn each_dangerous_zone_in_the_box_gets_its_own_defender() {
    let (mut m, _, s, ..) = wide_defence();
    let f = m.field;
    let d = f.dir(0);
    let p = V::X * s * 24. + d * (f.z - 12.);
    m.players[10].pos = p;
    let zones = f.zones(0, s);
    m.players[9].pos = zones[0].1;
    m.players[8].pos = zones[1].1;
    // One defender is the closest to all three zones; the rest are far away.
    for (k, r) in m.players[12..].iter_mut().enumerate() {
        r.pos = d * 10. + V::X * (k as f32 * 2. - 9.);
    }
    m.players[13].pos = d * (f.z - 8.);
    m.players[17].pos = p + d * 1.5;
    m.plan(p, V::ZERO);
    let marks: Vec<_> = (11..22).filter(|&i| m.roles[i] == "mark").collect();
    assert_eq!(marks.len(), 3);
    for (threat, zone) in [(Some(9), 0), (Some(8), 1), (None, 2)] {
        let at = threat.map_or(zones[zone].1, |i: usize| m.players[i].pos);
        let near: Vec<_> = marks
            .iter()
            .filter(|&&i| m.targets[i].distance(at) < 1.6)
            .collect();
        assert_eq!(near.len(), 1, "zone {zone}");
        assert!(m.targets[*near[0]].dot(d) > at.dot(d));
    }
}

#[test]
fn markers_can_stand_in_the_way_of_the_cross() {
    let (mut m, _, s, ..) = wide_defence();
    let f = m.field;
    let p = V::X * s * 24. + f.dir(0) * (f.z - 12.);
    m.players[10].pos = p;
    let at = f.zones(0, s)[0].1;
    m.players[9].pos = at;
    m.players[9].vel = V::ZERO;
    let [usual, front] = [0, aerial::contest::LANE].map(|bits| {
        m.aerial_ai = [0, bits];
        m.defend(1, p).marks[0].unwrap().1
    });
    let toward = (flat(p) - at).normalize();
    assert!((front - at).dot(toward) > (usual - at).dot(toward) + 0.5);
    assert!(front.distance(at) < 1.7);
}

#[test]
fn counter_defends_in_a_narrow_short_block_behind_the_ball() {
    let mut m = open_play();
    let f = m.field;
    let d = f.dir(0);
    let size = |style| {
        let spots: Vec<_> = (12..22)
            .map(|i| f.shape(i, V::ZERO, false, style))
            .collect();
        let span = |axis: V| {
            let v = spots.iter().map(|q| q.dot(axis));
            v.clone().fold(f32::MIN, f32::max) - v.fold(f32::MAX, f32::min)
        };
        (span(V::X), span(d))
    };
    let (counter, balanced) = (size(Style::Counter), size(Style::Balanced));
    assert!(counter.0 < balanced.0 - 3. && counter.1 < balanced.1 - 4.);
    // Anyone the ball has gone past sprints back; the others jog.
    m.styles[1] = Style::Counter;
    m.owner = Some(9);
    m.last = 9;
    m.players[20].pos = V::X * 20. - d * 20.;
    m.players[14].pos = V::X * 5. + d * 30.;
    m.plan(V::ZERO, V::ZERO);
    assert_eq!((m.roles[20], m.roles[14]), ("drop", "retreat"));
}

#[test]
fn wing_defence_leaves_set_pieces_alone() {
    let (mut m, _, s, ..) = wide_defence();
    let f = m.field;
    let p = V::X * s * 24. + f.dir(0) * (f.z - 12.);
    m.players[10].pos = p;
    assert!(m.defend(1, p).marks[0].is_some());
    m.held = true;
    assert!(m.defend(1, p).marks[0].is_none());
    // A corner in the air has no owner and is not an open-play cross.
    m.held = false;
    m.owner = None;
    m.crossing = None;
    assert!(m.defend(1, p).marks[0].is_none());
    m.crossing = Some(s);
    assert!(m.defend(1, p).marks[0].is_some());
}

#[test]
fn winger_cuts_inside_only_when_the_outside_is_blocked() {
    let (mut m, p, s) = wing_play(24.);
    let f = m.field;
    let d = f.dir(0);
    m.styles[0] = Style::Wide;
    m.plan(p, V::ZERO);
    assert_ne!(m.roles[10], "cut");
    // The full back stands in the way down the line.
    m.players[12].pos = p + d * 3. + V::X * s * 0.8;
    m.plan(p, V::ZERO);
    assert_eq!(m.roles[10], "cut");
    let run = m.targets[10] - p;
    assert!(run.x * s < 0. && run.dot(d) > 0.);
    m.plan(p, V::ZERO);
    assert_eq!(m.data.mechanics.cuts, [1, 0]);
    // A second defender inside closes that way as well.
    m.players[13].pos = p + f.diagonal(0, p) * 2.5;
    m.plan(p, V::ZERO);
    assert_ne!(m.roles[10], "cut");
}

#[test]
fn wide_teams_cut_inside_through_a_smaller_gap() {
    let (mut m, p, s) = wing_play(24.);
    let f = m.field;
    let inward = f.diagonal(0, p);
    m.players[12].pos = p + f.dir(0) * 3. + V::X * s * 0.8;
    m.players[13].pos = p + inward * 2.5 + side(inward) * 1.9;
    m.players[14].pos = p + inward * 2.5 - side(inward) * 1.9;
    let cuts = |style| f.inside(10, p, style, false, &m.players);
    assert!(cuts(Style::Wide) && !cuts(Style::Balanced));
}

// Blue winger 10, closed down, plays a short ball infield to player 7.
fn give_and_go() -> (Match, V, V) {
    let (mut m, p, s) = wing_play(28.);
    let d = m.field.dir(0);
    let q = p - V::X * s * 8.;
    m.players[12].pos = p + d * 1.8;
    m.players[7].pos = q;
    let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
    w.bodies[id].set_translation(p + UP * R, true);
    let pass = Plan {
        kind: "pass",
        target: q,
        receiver: Some(7),
    };
    m.kick(&mut w.bodies[id], 10, pass);
    (m, p, q)
}

#[test]
fn one_two_returns_the_ball_to_the_player_who_ran_on() {
    let (mut m, p, q) = give_and_go();
    let d = m.field.dir(0);
    m.owner = Some(7);
    m.last = 7;
    m.plan(q, V::ZERO);
    assert_eq!(m.roles[10], "burst");
    assert!(m.targets[10].dot(d) > p.dot(d) + 5.);
    assert!(m.targets[10].dot(d) < m.field.line(0, q, &m.players));
    // Not before the runner is past the marker.
    assert!(m.wall_pass(7, q).is_none());
    m.players[10].pos = p + d * 6.;
    m.players[10].vel = d * 6.;
    let back = m.wall_pass(7, q).unwrap();
    assert_eq!((back.kind, back.receiver), ("one_two", Some(10)));
    assert!(back.target.dot(d) > p.dot(d) + 6.);
    // Only the player who was given the ball returns it.
    assert!(m.wall_pass(6, q).is_none());
    // A defender in the lane, or an offside runner, rules it out.
    let marker = m.players[13].pos;
    m.players[13].pos = q.lerp(back.target, 0.5);
    assert!(m.wall_pass(7, q).is_none());
    m.players[13].pos = marker;
    // One step either side of the defensive line.
    let line = m.field.line(0, q, &m.players);
    m.players[10].vel = V::ZERO;
    m.players[10].pos = p + d * (line - 0.5 - p.dot(d));
    assert!(m.wall_pass(7, q).is_some());
    m.players[10].pos += d;
    assert!(m.wall_pass(7, q).is_none());
}

#[test]
fn one_two_ends_on_a_turnover_or_a_dead_ball() {
    let (mut w, id) = setup_pitch(Cross::default(), Some(52.5));
    let (mut m, _, _) = give_and_go();
    assert!(m.wall.is_some());
    m.acquire(7, &mut w.bodies[id]);
    assert!(m.wall.is_some());
    m.acquire(13, &mut w.bodies[id]);
    assert!(m.wall.is_none());
    let (mut m, p, q) = give_and_go();
    m.restart(Restart::new("throw", 0, p), &mut w.bodies[id]);
    assert!(m.wall.is_none());
    // A pass from a set piece never starts one.
    m.players[10].pos = p;
    m.players[12].pos = p + m.field.dir(0) * 1.8;
    m.dead = Some(Restart::new("free_kick", 0, p));
    let pass = Plan {
        kind: "pass",
        target: q,
        receiver: Some(7),
    };
    m.kick(&mut w.bodies[id], 10, pass);
    assert!(m.wall.is_none());
}

// Blue striker carrying at pace with one red defender level with him.
fn breakaway() -> (Match, V) {
    let mut m = open_play();
    let d = m.field.dir(0);
    let p = d * 5.;
    for (i, r) in m.players.iter_mut().enumerate() {
        r.pos = if i < 11 { -d * 20. } else { d * 48. } + V::X * (i % 11) as f32;
        r.vel = V::ZERO;
    }
    m.players[9] = Runner::new(p - d * 0.3, d, 0);
    m.players[9].vel = d * 4.;
    m.players[20].pos = p + V::X * 3. - d;
    m.owner = Some(9);
    m.last = 9;
    m.since = m.tick - 60;
    m.roles[9] = "drive";
    (m, p)
}

#[test]
fn carrier_pushes_the_ball_past_only_when_the_race_can_be_won() {
    let (mut m, p) = breakaway();
    let d = m.field.dir(0);
    let push = m.knock(9, p).unwrap();
    assert_eq!((push.kind, push.receiver), ("knock", Some(9)));
    assert!((push.target - p).dot(d) > 6.);
    // Somebody waiting where the ball would go.
    m.players[13].pos = p + d * 10.;
    m.players[14].pos = p + d * 9. + V::X * 5.;
    m.players[15].pos = p + d * 9. - V::X * 5.;
    assert!(m.knock(9, p).is_none());
    let (mut m, p) = breakaway();
    m.winded[9] = true;
    assert!(m.knock(9, p).is_none());
    m.winded[9] = false;
    m.data.fitness[9].burst = 0.4;
    assert!(m.knock(9, p).is_none());
    // Nobody to get away from.
    let (mut m, p) = breakaway();
    m.players[20].pos = d * 48.;
    assert!(m.knock(9, p).is_none());
}

#[test]
fn pushed_ball_is_free_until_somebody_gets_there() {
    let (mut w, id) = setup_pitch(Cross::default(), Some(52.5));
    for (first, won) in [(9, 1), (20, 0)] {
        let (mut m, p) = breakaway();
        w.bodies[id].set_translation(p + UP * R, true);
        let passes = m.data.passes;
        let push = m.knock(9, p).unwrap();
        m.kick(&mut w.bodies[id], 9, push);
        assert_eq!((m.owner, m.chase), (None, Some(9)));
        // The standing start costs breath, so pushes cannot be strung together.
        assert!(m.data.fitness[9].burst < 0.9);
        // Not a pass, for either the count or the completion rate.
        assert_eq!(m.data.passes, passes);
        let v = w.bodies[id].linvel();
        m.plan(p, v);
        assert_eq!((m.roles[9], m.roles[20]), ("race", "race"));
        let completed = m.data.completed;
        m.acquire(first, &mut w.bodies[id]);
        assert_eq!(m.data.mechanics.knocks_won, [won, 0]);
        assert_eq!(m.data.completed, completed);
        assert_eq!(m.chase, None);
    }
}

#[test]
fn push_and_chase_reaches_sprint_speed_and_regains_the_ball() {
    let (mut m, p) = breakaway();
    let d = m.field.dir(0);
    m.players[20].pos = p + V::X * 6. - d * 4.;
    let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
    let b = &mut w.bodies[id];
    b.set_translation(p + UP * R, true);
    b.set_linvel(d * 4., true);
    let push = m.knock(9, p).unwrap();
    m.kick(b, 9, push);
    let mut old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
    let mut top: f32 = 0.;
    for _ in 0..3 * HZ {
        m.tick += 1;
        m.live(&mut w, id, &mut old);
        top = top.max(m.players[9].vel.length());
        if m.data.mechanics.knocks_won[0] > 0 {
            break;
        }
    }
    assert_eq!(m.data.mechanics.knocks_won, [1, 0]);
    assert!(top > 6., "{top}");
    let run = m.players[9].pos.distance(p);
    assert!(run > 3.5, "{run}");
    // Taken in stride, not stopped dead.
    let after = w.bodies[id].linvel().length();
    assert!(after > 3.8, "{after}");
}

#[test]
fn sprints_need_distance_breath_and_a_rest_in_between() {
    let mut m = open_play();
    let d = m.field.dir(0);
    let go = |m: &mut Match, far: f32| {
        m.roles[10] = "burst";
        m.targets[10] = m.players[10].pos + d * far;
        m.choose_sprints(V::ZERO);
        m.sprint[10]
    };
    m.players[10].pos = V::ZERO;
    assert!(!go(&mut m, 4.));
    assert!(go(&mut m, 12.));
    assert!(m.pace(10, 6.4) > 7.);
    // Keeps going until nearly there, then has to wait for the next one.
    assert!(go(&mut m, 4.));
    assert!(!go(&mut m, 1.));
    assert!(!go(&mut m, 12.));
    m.tick += 9 * HZ;
    assert!(go(&mut m, 12.));
    // Out of breath: the run becomes a jog.
    m.winded[10] = true;
    assert!(!go(&mut m, 12.));
    assert!(m.pace(10, 6.4) < 5.);
    assert_eq!(m.data.mechanics.sprints[0], 2);
}

#[test]
fn beaten_defender_sprints_back_but_slower_than_the_attacker() {
    let mut m = open_play();
    let d = m.field.dir(0);
    m.owner = Some(9);
    let p = d * 15.;
    m.roles[14] = "retreat";
    m.targets[14] = d * 35.;
    m.players[14].pos = p - d * 8.;
    m.choose_sprints(p);
    assert!(m.sprint[14]);
    m.roles[9] = "burst";
    m.sprint[9] = true;
    assert!(m.pace(14, 3.45) > 6.5 && m.pace(14, 3.45) < m.pace(9, 6.4));
    // Still goal side: no need.
    let mut m = open_play();
    m.owner = Some(9);
    m.roles[14] = "retreat";
    m.targets[14] = d * 40.;
    m.players[14].pos = p + d * 8.;
    m.choose_sprints(p);
    assert!(!m.sprint[14]);
}

#[test]
fn counter_block_holds_the_box_and_leaves_the_strikers_up() {
    let f = open_play().field;
    let d = f.dir(0);
    // The opponents have the ball on the goal line.
    let depth = |i| f.shape(i, d * -50., false, Style::Counter).dot(d) + f.z;
    for back in 1..5 {
        assert!((8.5..13.).contains(&depth(back)), "{back}: {}", depth(back));
    }
    // The wingers help out. Only the centre forward waits for the break.
    for i in [5, 6, 7, 8, 10] {
        assert!(
            (depth(1) + 2.0..28.).contains(&depth(i)),
            "{i}: {}",
            depth(i)
        );
    }
    assert!(depth(9) > 38., "{}", depth(9));
}

/// Blue counter team has just won the ball; striker 9 is level with a lone
/// defender who stands `off` metres to the side.
fn regain() -> (Match, V, V) {
    let mut m = open_play();
    let d = m.field.dir(0);
    let p = -d * 25.;
    for (i, r) in m.players.iter_mut().enumerate() {
        *r = Runner::new(-d * 30. + V::X * (i as f32 - 10.), d, 0);
    }
    m.players[6] = Runner::new(p, d, 0);
    m.players[9] = Runner::new(-d * 5., d, 0);
    m.players[9].vel = d * 5.;
    m.players[11].pos = d * 50.;
    m.styles[0] = Style::Counter;
    m.owner = Some(6);
    m.control = Some(0);
    m.won = Some(m.tick);
    (m, p, d)
}

#[test]
fn counter_plays_into_space_only_when_the_runner_gets_there_first() {
    let (mut m, p, d) = regain();
    let plan = m.launch(6, p).unwrap();
    assert_eq!(plan.receiver, Some(9));
    assert!((plan.target - m.players[9].pos).dot(d) > 5.);
    // A defender waiting in that space.
    m.players[14].pos = d * 12.;
    m.players[15].pos = d * 2.;
    assert!(m.launch(6, p).is_none());
    // Too late, or not a counter team.
    let (mut m, p, _) = regain();
    m.tick += 7 * HZ;
    assert!(m.launch(6, p).is_none());
    let (mut m, p, _) = regain();
    m.styles[0] = Style::Balanced;
    assert!(m.launch(6, p).is_none());
}

#[test]
fn chest_and_thigh_bring_a_pass_down_but_a_shot_just_hits_the_body() {
    for (part, height, action) in [(1, 0., "chest"), (2, 0., "thigh")] {
        for (speed, clean) in [(9., true), (28., false)] {
            let (mut m, mut w, id) = setup_game();
            m.dead = None;
            m.tick = 100;
            m.owner = None;
            m.last = 6;
            m.pending = Some(5);
            let d = m.field.dir(0);
            m.players[5] = Runner::new(V::ZERO, d, 0);
            m.roles[5] = "race";
            for j in (0..14).filter(|&j| j != 5) {
                m.players[j].pos = V::X * (8. + j as f32);
            }
            let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
            let at = old[5].points[part] + UP * height;
            let start = at + d * 0.42;
            let b = &mut w.bodies[id];
            b.set_translation(start - d * (speed * DT), true);
            b.set_linvel(-d * speed, true);
            let mut from = start;
            for _ in 0..12 {
                m.contacts(b, from, &old);
                if !m.data.contacts.is_empty() {
                    break;
                }
                from = b.translation();
                b.set_translation(from - d * (speed * DT), true);
            }
            let c = &m.data.contacts[0];
            assert_eq!(c.action, if clean { action } else { "block" });
            let after = flat(b.linvel());
            if clean {
                assert!(after.length() < 2., "{after}");
                assert!(after.dot(d) > 0.);
                // The player who chested it down completes the pass.
                m.acquire(5, b);
                assert_eq!(m.data.completed[0], 1);
                assert_eq!(m.data.mechanics.body_traps_kept, [1, 0]);
            }
        }
    }
}

#[test]
fn shielding_keeps_the_body_between_opponent_and_ball() {
    let m = open_play();
    let d = m.field.dir(0);
    // `threat` points from the opponent to the carrier.
    for threat in [V::X, -V::X, -d] {
        let way = m.shield(6, V::ZERO, threat * 1.5).unwrap();
        assert!(way.dot(threat) > 0.5, "{way}");
    }
    // Far away, or already beaten.
    assert!(m.shield(6, V::ZERO, V::X * 4.).is_none());
    assert!(m.shield(6, V::ZERO, d * 1.5).is_none());
    // Not into touch.
    let edge = V::X * (m.field.x - 0.5);
    assert!(m.shield(6, edge, V::X * 1.5).unwrap().x < 0.9);
}

/// Winger 10 faces defender 12 alone.
fn duel_on_the_ball() -> (Match, V, V) {
    let mut m = open_play();
    let d = m.field.dir(0);
    let p = d * 15.;
    for (i, r) in m.players.iter_mut().enumerate() {
        *r = Runner::new(-d * 30. + V::X * (i as f32 - 10.), d, 0);
    }
    m.players[10] = Runner::new(p, d, 0);
    m.players[12] = Runner::new(p + d * 1.8, -d, 0);
    m.owner = Some(10);
    (m, p, d)
}

#[test]
fn feint_needs_one_defender_in_front_and_a_rest_afterwards() {
    let (mut m, p, d) = duel_on_the_ball();
    let t = m.try_feint(10, p).unwrap();
    assert_eq!((t.player, t.victim), (10, 12));
    assert!(t.way.dot(d) > 0.5 && t.way.x.abs() > 0.4);
    // A covering defender close by.
    m.players[13].pos = p + d * 3. + V::X;
    assert!(m.try_feint(10, p).is_none());
    // The defender is already behind.
    let (mut m, p, d) = duel_on_the_ball();
    m.players[12].pos = p - d * 1.8;
    assert!(m.try_feint(10, p).is_none());
    // Just tried one.
    let (mut m, p, _) = duel_on_the_ball();
    m.tricks[10] = m.tick + 100;
    assert!(m.try_feint(10, p).is_none());
}

#[test]
fn fooled_defender_leans_the_wrong_way_and_the_feint_is_counted() {
    let (mut m, p, d) = duel_on_the_ball();
    let t = Feint {
        sold: true,
        ..m.try_feint(10, p).unwrap()
    };
    m.feint = Some(t);
    m.tick += 20;
    assert_eq!(m.trick(10).unwrap().0, "feint");
    let lean = m.fooled(12).unwrap() - m.players[12].pos;
    assert!(lean.dot(t.way - d * t.way.dot(d)) < 0.);
    m.tick += 20;
    assert_eq!(m.trick(10).unwrap().0, "beat");
    // Defender not fooled: carries on as usual.
    m.feint = Some(Feint { sold: false, ..t });
    assert!(m.fooled(12).is_none());
    // Past him with the ball at the end.
    m.players[12].pos = p - d;
    m.tick = t.tick + Feint::END;
    m.settle_feint(p);
    assert_eq!(m.data.mechanics.feints_won, [1, 0]);
    assert!(m.feint.is_none());
}

#[test]
fn players_differ_and_both_teams_get_the_same_eleven() {
    let m = open_play();
    let s = &m.skills;
    assert_eq!(s[..11], s[11..]);
    // Wingers outrun and outwit the centre backs.
    let centre = [2, 3];
    for wing in [8, 10] {
        for back in centre {
            assert!(s[wing].pace > s[back].pace + 0.05);
            assert!(s[wing].guile > s[back].guile + 0.1);
            assert!(s[back].grit > s[wing].grit + 0.1);
        }
    }
    assert!(s.iter().all(|s| (0.85..1.15).contains(&s.pace)));
    assert_ne!(s[2], s[3]);
}

#[test]
fn safe_carrier_waits_for_a_pass_that_gains_ground() {
    // The nearest opponent is close but not on top of the ball.
    for (ahead, early) in [(12., true), (0., false)] {
        let (mut m, mut w, id) = setup_game();
        m.dead = None;
        m.tick = 500;
        let d = m.field.dir(0);
        for (i, r) in m.players.iter_mut().enumerate() {
            // Everybody else is far away, and the opponents are goal side.
            let z = if i < 7 { -50. } else { 28. };
            *r = Runner::new(d * z + V::X * i as f32, d, 0);
        }
        m.players[4] = Runner::new(V::ZERO, d, 0);
        m.players[5] = Runner::new(d * ahead - V::X * 9., d, 0);
        m.players[8] = Runner::new(V::X * 1.9, d, 0);
        m.owner = Some(4);
        m.last = 4;
        m.since = m.tick - 60;
        m.tricks.fill(u32::MAX);
        let b = &mut w.bodies[id];
        b.set_translation(d * 0.3 + UP * R, true);
        m.play_ball(b);
        assert_eq!(m.strike.is_some(), early, "ahead {ahead}");
    }
}

#[test]
fn a_goal_and_a_foul_play_out_before_the_restart() {
    for (kind, role) in [("goal", "beaten"), ("free_kick", "down")] {
        let (mut m, mut w, id) = setup_game();
        m.dead = None;
        m.tick = 1000;
        let d = m.field.dir(0);
        m.players[4].vel = d * 5.;
        m.victim = Some(4);
        let deep = d * (m.field.z + 0.5) + UP;
        let b = &mut w.bodies[id];
        b.set_translation(deep, true);
        b.set_linvel(d * 20., true);
        m.stop(Restart::new(kind, 1, V::ZERO), b);
        let who = if kind == "goal" { m.field.n } else { 4 };
        assert_eq!(m.roles[who], role);
        let until = m.halt.unwrap().until;
        assert_eq!(until - m.tick, Match::aftermath(kind));
        let start = m.players[4].pos;
        for _ in 0..240 {
            m.settle(&mut w, id);
        }
        // Everyone has come to rest, and the net has kept the ball.
        assert!(m.players[4].vel.length() < 0.05);
        assert!((0.5..4.).contains(&m.players[4].pos.distance(start)));
        let p = w.bodies[id].translation();
        assert!(p.dot(d) <= m.field.z + 1.35, "{p}");
        assert!(p.y >= R - 0.001);
    }
    // Out of play carries on at once, as before.
    assert_eq!(Match::aftermath("throw"), 0);
}

#[test]
fn stoppages_keep_their_length_and_the_goal_counts_at_once() {
    let mut seen = [0; 2];
    // Short matches, eight at a time until both have happened.
    for batch in 0..5 {
        let matches: Vec<_> = std::thread::scope(|scope| {
            let runs: Vec<_> = (1..=8)
                .map(|seed| {
                    scope.spawn(move || {
                        let c = Options {
                            size: 11,
                            seconds: 120,
                            blue: Style::Press,
                            red: Style::Counter,
                            seed: batch * 8 + seed,
                            ..Options::default()
                        };
                        simulate(c, false).unwrap().outcome.events
                    })
                })
                .collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        for events in matches {
            for (a, b) in events.iter().zip(&events[1..]) {
                // Half time and full time cut a stoppage short.
                if matches!(b.kind, "halftime" | "fulltime") {
                    continue;
                }
                let gap = b.tick - a.tick;
                match a.kind {
                    "goal" => {
                        assert!((300..=301).contains(&gap));
                        seen[0] += 1;
                    }
                    "kickoff" if a.tick > 0 => assert_eq!(gap, 540),
                    "free_kick" => {
                        // Longer when a wall or a delivery is set up.
                        assert!(gap == 140 || gap == 420, "{gap}");
                        seen[1] += 1;
                    }
                    _ => {}
                }
            }
        }
        if seen[0] > 1 && seen[1] > 0 {
            break;
        }
    }
    assert!(seen[0] > 0 && seen[1] > 0, "{seen:?}");
}

#[test]
fn support_players_watch_the_ball_and_turn_only_to_run() {
    let mut m = open_play();
    let d = m.field.dir(0);
    let ball = d * 20.;
    m.roles[4] = "retreat";
    m.players[4] = Runner::new(V::ZERO, d, 0);
    // Jogging back towards the own goal with the eyes on the ball.
    m.players[4].vel = -d * 2.2;
    assert!(m.watches(4, ball).unwrap().dot(d) > 0.99);
    // At pace nobody runs backwards, but a sideways shuffle still works.
    m.players[4].vel = -d * 3.2;
    assert!(m.watches(4, ball).is_none());
    m.players[4].vel = V::X * 3.2;
    assert!(m.watches(4, ball).is_some());
    m.roles[4] = "run";
    assert!(m.watches(4, ball).is_none());
}

#[test]
fn a_dropping_ball_near_goal_is_volleyed_by_a_real_boot_contact() {
    for (range, tried) in [(10., true), (26., false)] {
        let (mut m, mut w, id) = setup_game();
        m.dead = None;
        m.tick = 400;
        let d = m.field.dir(0);
        for (i, r) in m.players.iter_mut().enumerate() {
            *r = Runner::new(-d * 20. + V::X * (i as f32 - 7.), d, 0);
        }
        let at = d * (m.field.z - range);
        m.players[5] = Runner::new(at, d, 0);
        m.last = 6;
        let b = &mut w.bodies[id];
        b.set_translation(at + d * 0.55 + V::X * 0.1 + UP * 1.75, true);
        b.set_linvel(-UP * 1.5, true);
        for _ in 0..60 {
            let b = &w.bodies[id];
            let (p, v) = (b.translation(), b.linvel());
            let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
            m.try_volley(p, v);
            m.swing(p, v);
            w.step();
            m.contacts(&mut w.bodies[id], p, &old);
            m.tick += 1;
            if m.data.shots[0] > 0 {
                break;
            }
        }
        assert_eq!(m.data.mechanics.volleys, [u32::from(tried), 0]);
        if tried {
            let c = m.data.contacts.last().unwrap();
            assert!(c.part.ends_with("boot") && c.ball[1] > 0.45);
            assert!(w.bodies[id].linvel().dot(d) > 12.);
        }
    }
}

#[test]
fn keeper_comes_for_a_cross_only_when_it_can_be_reached() {
    let mut m = open_play();
    let d = m.field.dir(0);
    m.owner = None;
    m.trial = None;
    let goal = -d * (m.field.z - 1.);
    m.players[0].pos = goal;
    // A slow cross dropping four metres out.
    let cross = |z: f32| (goal + d * z + V::X * 7. + UP * 3., -V::X * 7. + UP * 2.);
    let (p, v) = cross(3.);
    let at = m.claim(0, p, v).unwrap();
    assert!((at - goal).dot(d) > 1.5, "{at}");
    // Too far out, too flat and hard, or a teammate has it.
    let (p, v) = cross(14.);
    m.players[0].pos = goal + d * 12.;
    assert!(m.claim(0, p, v).is_none());
    m.players[0].pos = goal;
    let (p, _) = cross(3.);
    assert!(m.claim(0, p, -V::X * 22.).is_none());
    m.owner = Some(4);
    assert!(m.claim(0, p, v).is_none());
}

#[test]
fn keeper_mixes_long_kicks_throws_and_short_balls() {
    let mut m = open_play();
    let d = m.field.dir(0);
    let p = -d * (m.field.z - 5.);
    for (i, r) in m.players.iter_mut().enumerate() {
        let far = if i < 11 { 6. + 4.5 * i as f32 } else { 80. };
        *r = Runner::new(p + d * far + V::X * (i % 3) as f32 * 8., d, 0);
    }
    let mut kinds = [0; 3];
    for t in 0..400 {
        m.tick = 1000 + t;
        match m.distribute(0, p) {
            None => kinds[0] += 1,
            Some(plan) => {
                let far = plan.target.distance(p);
                let long = plan.kind == "long";
                assert!(if long {
                    far >= 36.
                } else {
                    (18. ..32.).contains(&far)
                });
                kinds[if long { 1 } else { 2 }] += 1;
            }
        }
    }
    assert!(kinds.iter().all(|&k| k > 60), "{kinds:?}");
    // Counter teams go long more often.
    m.styles[0] = Style::Counter;
    let long = (0..400)
        .filter(|&t| {
            m.tick = 1000 + t;
            m.distribute(0, p).is_some_and(|x| x.kind == "long")
        })
        .count();
    assert!(long > kinds[1] + 60, "{long}");
}

#[test]
fn keeper_faces_the_field_and_stands_upright_away_from_the_ball() {
    let (mut m, _, _) = setup_game();
    m.dead = None;
    m.tick = 500;
    m.roles[0] = "hold";
    m.players[0].vel = V::X * 2.;
    for _ in 0..60 {
        m.movement(V::ZERO, V::ZERO);
        m.tick += 1;
    }
    assert!(m.players[0].face.dot(m.field.dir(0)) > 0.999);
    let rig = m.pose(0);
    assert!(rig.points[0].y > 1.55, "{}", rig.points[0].y);
}

/// Play one set piece from the whistle to whatever ends it.
fn set_piece(call: Restart, tick: u32, seed: u32) -> (Match, Option<Restart>, Vec<V>) {
    let mut m = Match::new(Options {
        size: 11,
        blue: Style::Balanced,
        red: Style::Balanced,
        seed,
        ..Options::default()
    });
    let (mut w, id) = setup_pitch(Cross::default(), Some(m.field.z));
    m.tick = tick;
    for i in 0..22 {
        m.players[i].pos = m.field.anchor(i);
    }
    m.restart(call, &mut w.bodies[id]);
    let mut old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
    let wait = m.wait(call.kind);
    let start = m.tick;
    while m.tick - start < wait {
        m.stir(wait - (m.tick - start));
        m.tick += 1;
        for (i, r) in m.players.iter().enumerate() {
            let far = r.pos.distance(call.spot);
            if i / 11 != call.team && i % 11 != 0 {
                assert!(far > 9.1, "{} {i} {far}", call.kind);
            }
        }
    }
    m.capture(&mut old);
    let plan = m.routine.as_ref().unwrap().plan;
    m.control = Some(call.team);
    m.kick(&mut w.bodies[id], m.last, plan);
    let mut path = Vec::new();
    for _ in 0..3 * HZ {
        m.tick += 1;
        let next = m.live(&mut w, id, &mut old);
        path.push(w.bodies[id].translation());
        if next.is_some() || m.held {
            return (m, next, path);
        }
    }
    (m, None, path)
}

#[test]
fn penalties_and_direct_free_kicks_score_at_a_sensible_rate() {
    let f = open_play().field;
    let d = f.dir(0);
    let mut goals = [0; 2];
    let mut direct = 0;
    for t in 0..240u32 {
        let goal = |next: Option<Restart>| {
            u32::from(next.is_some_and(|n| n.kind == "goal" && n.team == 1))
        };
        let call = Restart::new("penalty", 0, d * (f.z - 11.));
        let (m, next, _) = set_piece(call, 1000 + t * 37, t + 1);
        assert!(m.data.shots[0] >= 1);
        goals[0] += goal(next);
        let x = (t % 9) as f32 * 4. - 16.;
        let call = Restart::new("free_kick", 0, d * (f.z - 18. - (t % 7) as f32) + V::X * x);
        let (m, next, _) = set_piece(call, 1000 + t * 37, t + 1);
        if m.data.mechanics.direct_free_kicks[0] == 1 {
            direct += 1;
            goals[1] += goal(next);
        }
    }
    let rate = [goals[0] as f32 / 240., goals[1] as f32 / direct as f32];
    assert!(direct > 180, "{direct}");
    assert!((0.62..0.85).contains(&rate[0]), "{rate:?}");
    assert!((0.05..0.21).contains(&rate[1]), "{rate:?}");
}

#[test]
fn corners_fill_the_box_and_are_met_in_the_air() {
    let f = open_play().field;
    let mut kinds = std::collections::BTreeSet::new();
    let (mut high, mut met, mut ours) = (0, 0, 0);
    for t in 0..80u32 {
        let team = (t % 2) as usize;
        let d = f.dir(team);
        let s = sign((t / 2 % 2) as usize);
        let call = Restart::new("corner", team, d * f.z + V::X * f.x * s);
        let mut m = open_play();
        m.tick = 1000 + t * 37;
        let r = m.arrange(call).unwrap();
        kinds.insert(r.kind);
        let deep = |p: V| f.z - p.dot(d) < 10. && p.x.abs() < 9.;
        let runs = |e: usize| {
            r.jobs
                .iter()
                .filter(|j| {
                    j.player / 11 == e && matches!(j.role, "near" | "far" | "spot" | "mark")
                })
                .count()
        };
        assert!(runs(team) >= 5 && runs(1 - team) >= 5);
        // Nobody is given two jobs, and somebody stays behind on both sides.
        let mut ids: Vec<_> = r.jobs.iter().map(|j| j.player).collect();
        ids.push(r.taker);
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), r.jobs.len() + 1);
        assert!(
            r.jobs
                .iter()
                .any(|j| j.player / 11 == team && j.goal.dot(d) < 0.)
        );
        let (m, _, path) = set_piece(call, 1000 + t * 37, t + 1);
        if r.kind == "short" {
            assert_eq!(m.data.mechanics.short_corners[team], 1);
            continue;
        }
        assert_eq!(m.data.mechanics.deliveries[team], 1);
        if r.kind == "edge" {
            continue;
        }
        high += 1;
        assert!(path.iter().any(|p| deep(*p)));
        if let Some(c) = m.data.contacts.first()
            && c.ball[1] > 0.9
        {
            met += 1;
            ours += u32::from(c.player / 11 == team);
        }
    }
    assert_eq!(kinds.len(), 5, "{kinds:?}");
    assert!(met * 10 >= high * 8, "{met} of {high}");
    // Both sides win their share.
    assert!(ours * 5 > met && ours * 5 < met * 4, "{ours} of {met}");
}

#[test]
fn a_wall_stands_ten_yards_off_and_the_shot_clears_it() {
    let f = open_play().field;
    let d = f.dir(0);
    let mut cases = vec![(16.6, 0., 5), (19., 5., 5), (24., -6., 4), (27., 3., 3)];
    for k in 0..24 {
        let (range, x) = (16.6 + (k / 6) as f32, (k % 6) as f32 * 3. - 7.5);
        let gap = V::new(x, 0., range).length();
        cases.push((range, x, if gap < 21. { 5 } else { 4 }));
    }
    for (range, x, count) in cases {
        let spot = d * (f.z - range) + V::X * x;
        let call = Restart::new("free_kick", 0, spot);
        let mut m = open_play();
        // Some kicks from far out are crossed instead.
        let r = (0..40)
            .find_map(|t| {
                m.tick = 1000 + t;
                m.arrange(call).filter(|r| r.kind == "direct")
            })
            .unwrap();
        let (mut w, id) = setup_pitch(Cross::default(), Some(f.z));
        m.restart(call, &mut w.bodies[id]);
        let wall: Vec<_> = (0..22).filter(|&i| r.job(i, "wall")).collect();
        assert_eq!(wall.len(), count);
        for &i in &wall {
            let p = m.players[i].pos;
            assert!((9.15..10.2).contains(&p.distance(flat(call.spot))));
            assert!(wall.iter().any(|&j| {
                let gap = m.players[j].pos.distance(p);
                j != i && gap < 0.62
            }));
        }
        // The flight in the real world: over or past every head, into goal.
        let (v, spin) = r.serve.unwrap();
        // The spin makes it dip.
        let push = flight::acceleration(v, spin) - flight::acceleration(v, V::ZERO);
        assert!(push.y < -2., "{push}");
        let b = &mut w.bodies[id];
        b.set_linvel(v, true);
        b.set_angvel(spin, true);
        let mut last = call.spot;
        for _ in 0..2 * HZ {
            flight::prepare(&mut w.bodies[id]);
            w.step();
            let p = w.bodies[id].translation();
            for &i in &wall {
                // Standing, and at the top of a jump.
                for head in [1.6, 2.07] {
                    let gap = p.distance(m.players[i].pos + UP * head);
                    assert!(gap > R + 0.115, "{range} {x} {gap}");
                }
            }
            last = p;
            if p.dot(d) > f.z {
                break;
            }
        }
        assert!(last.x.abs() < 3.5 && (0.3..2.3).contains(&last.y), "{last}");
    }
}

#[test]
fn a_late_hit_is_whistled_unless_the_side_keeps_the_ball() {
    // What happens to the ball, and what the referee makes of it.
    for (then, whistled) in [("ours", false), ("theirs", true), ("nobody", true)] {
        let mut m = open_play();
        let d = m.field.dir(0);
        m.owner = None;
        m.last = 9;
        m.tick = 1000;
        m.since = 980;
        for (i, r) in m.players.iter_mut().enumerate() {
            r.pos = -d * 30. + V::X * (i as f32 * 2. - 20.);
        }
        m.players[9] = Runner::new(V::ZERO, d, 0);
        m.players[14] = Runner::new(-d * 0.53, d, 0);
        m.players[14].vel = d * 5.;
        let p = d * 9. + UP * R;
        assert!(m.movement(p, V::ZERO).is_none());
        assert_eq!(m.late.unwrap().victim, 9);
        m.tick += 1;
        match then {
            "ours" => m.owner = Some(7),
            "theirs" => m.owner = Some(15),
            _ => {}
        }
        let call = (0..70).find_map(|_| {
            m.tick += 1;
            m.whistle()
        });
        assert_eq!(call.is_some(), whistled, "{then}");
        assert_eq!(m.data.mechanics.advantages, [u32::from(!whistled), 0]);
        if let Some(c) = call {
            assert_eq!((c.kind, c.team, m.victim), ("free_kick", 0, Some(9)));
        }
    }
    // A goal stands; anything else that stops play goes back to the foul.
    for (kind, team, back) in [
        ("goal", 1, false),
        ("goal", 0, true),
        ("goal_kick", 1, true),
    ] {
        let mut m = open_play();
        m.late = Some(Late {
            call: Restart::new("free_kick", 0, V::ZERO),
            victim: 9,
            tick: 0,
        });
        let next = m.recall(Some(Restart::new(kind, team, V::ZERO))).unwrap();
        assert_eq!(next.kind == "free_kick", back);
    }
}

#[test]
fn the_forehead_turns_a_ball_only_so_far() {
    let mut m = open_play();
    let d = m.field.dir(0);
    let goal = d * m.field.z;
    m.players[11].pos = goal;
    let p = goal - d * 7. + V::X * 2. + UP * 2.;
    let v = -V::X * 14. - UP * 3.;
    let hard = (V::X - d * 0.8).normalize();
    let n = m.head_towards(9, p, v, hard, V::ZERO);
    assert!(
        (0.6..0.8).contains(&n.angle_between(hard)),
        "{}",
        n.angle_between(hard)
    );
    assert!(n.dot(d) > hard.dot(d) + 0.5);
    // A defender heads the same ball away from goal.
    let n = m.head_towards(13, p, v, hard, V::ZERO);
    assert!(n.dot(d) < -0.1 && n.y > 0.);
    // In midfield the ball goes where it hits the head.
    assert_eq!(m.head_towards(9, UP * 2., v, hard, V::ZERO), hard);
}

#[test]
fn a_routine_ends_with_the_next_touch_and_seven_a_side_has_none() {
    let (m, _, _) = setup_game();
    let d = m.field.dir(0);
    let spot = d * m.field.z + V::X * m.field.x;
    assert!(m.arrange(Restart::new("corner", 0, spot)).is_none());
    let mut m = open_play();
    let f = m.field;
    let (mut w, id) = setup_pitch(Cross::default(), Some(f.z));
    // The first corner aimed at the near post.
    let call = Restart::new("corner", 0, d * f.z + V::X * f.x);
    while m.arrange(call).unwrap().kind != "near" {
        m.tick += 1;
    }
    m.restart(call, &mut w.bodies[id]);
    let r = m.routine.clone().unwrap();
    let from: Vec<_> = m.players.iter().map(|p| p.pos).collect();
    let moved = |m: &Match, role: &str| {
        let mut far: Vec<_> = (0..11)
            .filter(|&i| r.job(i, role))
            .map(|i| m.players[i].pos.distance(from[i]))
            .collect();
        far.sort_by(f32::total_cmp);
        far[0]
    };
    // Jostling at first, then a run timed to the kick.
    for left in (1..=400).rev() {
        m.stir(left);
        m.tick += 1;
        if left == 95 {
            assert!(moved(&m, "near") < 1.6);
        }
    }
    assert!(moved(&m, "near") > 1.5, "{}", moved(&m, "near"));
    m.kick(&mut w.bodies[id], m.last, r.plan);
    m.wind_up();
    assert!(m.routine.is_some() && m.offside == 0);
    m.last = 13;
    m.wind_up();
    assert!(m.routine.is_none());
    // A quick free kick in the own half needs no routine.
    assert!(m.arrange(Restart::new("free_kick", 0, -d * 20.)).is_none());
}

#[test]
fn a_whipped_free_kick_is_harder_to_place_than_a_pass() {
    let f = open_play().field;
    let d = f.dir(0);
    let call = Restart::new("free_kick", 0, d * (f.z - 20.) + V::X * 2.);
    let (mut turn, mut rise) = (Vec::new(), Vec::new());
    for seed in 0..80 {
        let mut m = Match::new(Options {
            size: 11,
            seed,
            ..Options::default()
        });
        m.tick = 1000;
        let (mut w, id) = setup_pitch(Cross::default(), Some(f.z));
        m.restart(call, &mut w.bodies[id]);
        let r = m.routine.clone().unwrap();
        assert_eq!(r.kind, "direct");
        m.kick(&mut w.bodies[id], m.last, r.plan);
        let v = w.bodies[id].linvel();
        let wish = r.serve.unwrap().0;
        turn.push(flat(v).angle_between(flat(wish)));
        rise.push(v.y - wish.y);
    }
    // Without noise the kick is exact.
    assert!(turn[0] < 0.01 && rise[0].abs() < 0.05);
    let spread = |x: &[f32]| (x.iter().map(|a| a * a).sum::<f32>() / x.len() as f32).sqrt();
    assert!((0.04..0.07).contains(&spread(&turn)), "{}", spread(&turn));
    assert!((0.7..1.6).contains(&spread(&rise)), "{}", spread(&rise));
}

/// Steps per second, share of time each boot is down, its speed while down
/// and the longest leg, for a steady run.
fn steady_run(pace: f32, near: bool) -> [f32; 4] {
    let mut r = Runner::new(V::ZERO, F, 0);
    let (mut steps, mut down, mut slide, mut leg) = (0, 0, 0., 0_f32);
    let mut low: f32 = 1.;
    for t in 0..10 * HZ {
        let old = r.toes;
        r.steer(F * pace, 20.);
        r.run_feet(near);
        if t < 2 * HZ {
            continue;
        }
        let mut rig = Rig::runner_pose(r, "player", "run", 0.015);
        gait::settle_hips(&mut rig, &r);
        low = low.min(rig.points[2].y);
        for (i, (a, b)) in old.iter().zip(&r.toes).enumerate() {
            let on = |p: &V| p.y < FLOOR + 0.002;
            if on(a) && on(b) {
                down += 1;
                slide += a.distance(*b) / DT;
            }
            steps += u32::from(on(b) && !on(a));
            let hip = rig.points[2] + side(F) * 0.095 * sign(i);
            // The heel may rise behind the runner, never in front.
            let heel = if (hip - *b).dot(F) > 0. { 0.10 } else { 0. };
            let ankle = *b - F * 0.11 + UP * (heel - 0.015);
            leg = leg.max(hip.distance(ankle));
        }
    }
    let time = (8 * HZ) as f32;
    // Hardly any bobbing: neither foot drags the hips down.
    assert!(low > 0.911, "{pace}: {low}");
    [
        steps as f32 / 8.,
        down as f32 / time / 2.,
        slide / down as f32,
        leg,
    ]
}

#[test]
fn strides_lengthen_with_pace_and_planted_boots_do_not_slide() {
    let mut before = 0.;
    for (pace, steps) in [
        (1.5, 1.6..2.4),
        (3.5, 2.6..3.4),
        (5.5, 3.1..3.9),
        (7.5, 3.5..4.4),
    ] {
        let [rate, down, slide, leg] = steady_run(pace, false);
        assert!(steps.contains(&rate), "{pace}: {rate} steps/s");
        let long = 2. * pace / rate;
        assert!(long > before + 0.3, "{pace}: {long}");
        before = long;
        assert!((0.08..0.45).contains(&down), "{pace}: {down}");
        assert!(slide < 0.05, "{pace}: slides at {slide}");
        assert!(leg < 0.895, "{pace}: {leg}");
    }
}

#[test]
fn boots_stay_low_and_ready_when_the_ball_is_near() {
    let peak = |near: bool| {
        let mut r = Runner::new(V::ZERO, F, 0);
        let mut top: f32 = 0.;
        let mut free = true;
        for _ in 0..4 * HZ {
            r.steer(F * 5., 20.);
            // The foot has just been stretched towards the ball.
            r.run_feet(near);
            top = top.max(r.toes[0].y).max(r.toes[1].y);
            free &= r.active == 0;
        }
        assert!(free);
        top
    };
    // Low enough to meet the middle of a rolling ball.
    assert!(peak(true) < FLOOR + 0.11);
    assert!(peak(false) > FLOOR + 0.17);
    // A reaching foot goes back to its stance unless it carries weight.
    let back = |near: bool| {
        let mut r = Runner::new(V::ZERO, F, 0);
        r.toes[0] += F * 0.09;
        let from = r.toes[0];
        for _ in 0..12 {
            r.run_feet(near);
        }
        r.toes[0].distance(from)
    };
    assert!(back(true) > 0.05 && back(false) < 0.001);
}

#[test]
fn a_replay_carries_the_stride_of_every_player() {
    let c = Options {
        size: 11,
        seconds: 8,
        ..Options::default()
    };
    let g = simulate(c, true).unwrap();
    let mut most: f32 = 0.;
    for w in g.frames.windows(2) {
        assert_eq!(w[1].strides.len(), 22);
        for (a, b) in w[0].strides.iter().zip(&w[1].strides) {
            // Forwards, by less than a tenth, or back to zero at a restart.
            assert!((0. ..0.1).contains(&(b - a)) || *b < 0.1, "{a} {b}");
            most = most.max(*b);
        }
    }
    assert!(most > 5., "{most}");
}

#[test]
fn planted_boots_hold_through_turns_and_changes_of_pace() {
    let mut r = Runner::new(V::ZERO, F, 0);
    let (mut down, mut slide) = (0, 0.);
    for t in 0..20 * HZ {
        let old = r.toes;
        let s = t as f32 * DT;
        let way = Rotation::from_rotation_y((s * 0.9).sin() * 1.4) * F;
        r.steer(way * (4. + 2.5 * (s * 1.7).sin()), 10.5);
        r.run_feet(false);
        for (a, b) in old.iter().zip(&r.toes) {
            if a.y < FLOOR + 0.002 && b.y < FLOOR + 0.002 {
                down += 1;
                slide += a.distance(*b) / DT;
            }
        }
    }
    let slide = slide / down as f32;
    assert!(slide < 0.1, "{slide}");
}

/// Carrier 9 at full pace, defender 17 coming to meet them.
fn head_on() -> (Match, PhysicsWorld, RigidBodyHandle, Vec<Rig>) {
    let (mut m, mut w, id, _) = runaway();
    let d = m.field.dir(0);
    let p = m.players[9].pos;
    m.players[9].vel = d * 6.4;
    m.owner = Some(9);
    m.roles[9] = "rush";
    m.guard = d;
    m.rush = 60;
    m.players[17] = Runner::new(p + d * 7. + V::X * 0.5, -d, 0);
    m.players[17].vel = -d * 5.;
    let b = &mut w.bodies[id];
    b.set_linvel(d * 6.6, true);
    b.set_angvel(UP.cross(d) * 6.6 / R, true);
    let old = (0..22).map(|i| m.pose(i)).collect();
    (m, w, id, old)
}

#[test]
fn a_run_met_by_a_defender_stops_hard_and_leaves_another_way() {
    let (mut m, mut w, id, mut old) = head_on();
    let d = m.field.dir(0);
    let (mut slow, mut steps) = (9_f32, vec![]);
    for _ in 0..2 * HZ {
        m.tick += 1;
        m.live(&mut w, id, &mut old);
        assert_eq!(m.owner, Some(9), "{steps:?}");
        if let Some(s) = m.swerve
            && steps.last() != Some(&s.step)
        {
            steps.push(s.step);
        }
        slow = slow.min(m.players[9].vel.length());
        if !steps.is_empty() && m.swerve.is_none() {
            break;
        }
    }
    use swerve::Step::*;
    assert_eq!(steps, [Ready, Brake, Away]);
    assert!(m.swerve.is_none());
    assert!(slow < 3., "{slow} m/s");
    let v = m.players[9].vel;
    assert!(v.length() > 3.5 && v.normalize().dot(d) < 0.7, "{v}");
    assert_eq!(m.data.mechanics.turns, [1, 0]);
    // Not again straight away.
    assert!(m.swerves[9] > m.tick + 10 * HZ);
}

#[test]
fn a_hard_turn_needs_pace_and_a_defender_at_the_right_distance() {
    let (m, ..) = head_on();
    let p = m.players[9].pos;
    let d = m.field.dir(0);
    let s = m.try_swerve(9, p).unwrap();
    assert_eq!((s.player, s.victim), (9, 17));
    assert!(s.way.dot(d) < 0.6 && s.from.dot(d) > 0.99);
    let not = |change: &dyn Fn(&mut Match)| {
        let (mut m, ..) = head_on();
        change(&mut m);
        m.try_swerve(9, p).is_none()
    };
    assert!(not(&|m| m.players[17].pos = p + d * 14.), "too early");
    assert!(not(&|m| m.players[17].pos = p + d * 1.5), "too late");
    assert!(not(&|m| m.players[17].pos = p - d * 5.), "already past");
    assert!(not(&|m| m.players[9].vel = d * 4.), "slow");
    assert!(not(&|m| m.rush = 10), "hardly started");
    assert!(not(&|m| m.swerves[9] = m.tick + 5), "just done");
    assert!(not(&|m| m.winded[9] = true), "winded");
    // Near touch the only way is inside.
    let (mut m, ..) = head_on();
    let edge = V::X * (m.field.x - 3.);
    for i in [9, 17] {
        m.players[i].pos += edge - V::X * p.x;
    }
    let s = m.try_swerve(9, m.players[9].pos).unwrap();
    assert!(s.way.x < 0., "{}", s.way);
    // With the defender coming from there, no turn at all.
    m.players[17].pos -= V::X * 2.5;
    assert!(m.try_swerve(9, m.players[9].pos).is_none());
}

#[test]
fn only_a_fooled_defender_runs_on_and_losing_the_ball_ends_the_turn() {
    let (mut m, mut w, id, _) = head_on();
    let p = m.players[9].pos;
    let d = m.field.dir(0);
    let s = m.try_swerve(9, p).unwrap();
    for sold in [true, false] {
        m.swerve = Some(Swerve {
            sold,
            step: swerve::Step::Brake,
            ..s
        });
        let on = m.wrong_footed(17).map(|t| (t - m.players[17].pos).dot(-d));
        assert_eq!(on.is_some_and(|x| x > 1.), sold);
        assert!(m.wrong_footed(16).is_none());
    }
    m.owner = Some(17);
    m.play_ball(&mut w.bodies[id]);
    assert!(m.swerve.is_none());
    assert_eq!(m.data.mechanics.turns_won, [0, 0]);
}

#[test]
fn an_order_the_other_way_at_full_pace_is_a_hard_turn() {
    let (mut m, ..) = head_on();
    let order = |across: f32, ahead: f32, sprint| {
        Some(Command {
            across,
            ahead,
            sprint,
            ..Command::default()
        })
    };
    m.pilot[9] = order(1., 0., true);
    let s = m.ordered_swerve(9).unwrap();
    assert!(s.way.x.abs() > 0.99);
    m.swerve = Some(s);
    assert_eq!(m.swerve_way(9), Some(s.from));
    m.swerve = None;
    m.pilot[9] = order(0.3, 1., true);
    assert!(m.ordered_swerve(9).is_none());
    m.pilot[9] = order(1., 0., false);
    assert!(m.ordered_swerve(9).is_none());
}

#[test]
fn penalty_choices_matter_as_on_the_pitch() {
    use penalty::{Dive, Ending, Shot, duel};
    let rate = |shot: Shot, dive: Dive| {
        let goals = (1..=150).filter(|&s| duel(Some(shot), Some(dive), s) == Ending::Goal);
        goals.count() as f32 / 150.
    };
    let shot = |x, y, time, look| Shot {
        x,
        y,
        time,
        look,
        run: 1,
    };
    let dive = |x, lead| Dive {
        x,
        lead,
        wait: false,
    };
    let low = shot(2.6, 0.3, 0.5, false);
    // The right side saves many, the wrong one hardly any.
    assert!(rate(low, dive(2.6, 24)) < 0.45);
    assert!(rate(low, dive(-2.6, 24)) > 0.85);
    // Down the middle beats a dive but not a keeper who stays.
    let middle = shot(0., 0.3, 0.5, false);
    assert!(rate(middle, dive(2.6, 24)) > 0.7);
    // Not under the gloves either.
    assert!(rate(middle, dive(0., 0)) < 0.3);
    assert!(rate(shot(0., 1., 0.5, false), dive(0., 0)) < 0.15);
    // Leaving early gives the side away to somebody who is watching.
    let look = shot(2.6, 0.3, 0.55, true);
    for side in [2.6, -2.6] {
        assert!(rate(look, dive(side, 40)) > 0.8);
    }
    // Power into the top corner often goes over.
    assert!(rate(shot(3.2, 2.1, 0.42, false), dive(-2.6, 12)) < 0.6);
    // Low beside the post: the harder, the more often past it.
    let past = |time| {
        let shot = Some(shot(3.2, 0.25, time, false));
        let wide = (1..=300).filter(|&s| duel(shot, Some(dive(-2.6, 12)), s) == Ending::Wide);
        wide.count()
    };
    let (hard, soft) = (past(0.42), past(0.65));
    assert!(hard > soft + 40, "{hard} {soft}");
    // The same kick always ends the same way.
    assert_eq!(duel(None, None, 9), duel(None, None, 9));
}

#[test]
fn a_waiting_keeper_moves_only_once_the_ball_is_seen() {
    use penalty::{Book, Dive, Shot};
    let shot = Shot {
        x: 2.,
        y: 0.4,
        time: 0.6,
        look: false,
        run: 1,
    };
    let dive = Dive {
        x: 0.,
        lead: 0,
        wait: true,
    };
    let mut sim = Sim::new(Options {
        size: 11,
        seed: 3,
        ..Options::default()
    })
    .unwrap();
    sim.m.books = [0, 1].map(|_| {
        Some(Book {
            shots: vec![(shot, 1.)],
            dives: [0, 1, 2].map(|_| vec![(dive, 1.)]),
        })
    });
    let d = sim.m.field.dir(0);
    sim.next = Some(Restart::new("penalty", 0, d * (sim.m.field.z - 11.)));
    while sim.m.routine.as_ref().is_none_or(|r| r.kicked.is_none()) {
        sim.advance();
    }
    let kicked = sim.m.tick;
    let mut moved = None;
    for _ in 0..70 {
        sim.advance();
        if moved.is_none() && sim.m.players[11].pos.x.abs() > 0.05 {
            moved = Some(sim.m.tick - kicked);
            assert!(sim.m.players[11].pos.x * d.z > 0.);
        }
    }
    assert!((24..45).contains(&moved.unwrap()), "{moved:?}");
}

#[test]
fn learned_penalties_are_checked_and_mixed_as_told() {
    use penalty::{Book, Dive, Shot};
    let shot = |x| Shot {
        x,
        y: 0.4,
        time: 0.5,
        look: false,
        run: 1,
    };
    let dive = Dive {
        x: 1.,
        lead: 24,
        wait: false,
    };
    let good = Book {
        shots: vec![(shot(2.), 3.), (shot(-1.), 1.)],
        dives: [0, 1, 2].map(|_| vec![(dive, 1.)]),
    };
    assert!(good.clone().checked().is_ok());
    assert!(Book::default().checked().is_err());
    for bad in [shot(f32::NAN), shot(9.)] {
        let shots = vec![(bad, 1.)];
        assert!(
            Book {
                shots,
                ..good.clone()
            }
            .checked()
            .is_err()
        );
    }
    for weight in [-1., f32::NAN] {
        let dives = [vec![(dive, 1.)], vec![(dive, weight)], vec![(dive, 1.)]];
        assert!(
            Book {
                dives,
                ..good.clone()
            }
            .checked()
            .is_err()
        );
    }
    let mut m = open_play();
    m.books = [Some(good), None];
    for team in 0..2 {
        let d = m.field.dir(team);
        let mut right = 0;
        for t in 0..1000 {
            m.tick = 5000 + t * 13;
            let r = m.penalty(Restart::new("penalty", team, d * (m.field.z - 11.)));
            let x = r.plan.target.x * d.z;
            right += u32::from((x - 2.).abs() < 0.01);
            assert_eq!(r.lead, if team == 1 { 24 } else { 12 });
        }
        // Three out of four for the side that learned it.
        assert!(
            if team == 0 {
                (690..810).contains(&right)
            } else {
                right == 0
            },
            "{right}"
        );
    }
}

#[test]
fn a_shootout_takes_turns_at_one_goal() {
    let game = penalty::shootout([None, None], 5, 4).unwrap();
    let o = &game.outcome;
    assert_eq!(o.score, [0, 0]);
    assert!(o.shootout.iter().all(|&s| s <= 5) && o.shootout.iter().sum::<u32>() >= 4);
    let kicks: Vec<_> = o.events.iter().filter(|e| e.kind == "shot").collect();
    assert!(kicks.len() >= 10);
    let goals = o.events.iter().filter(|e| e.kind == "goal").count() as u32;
    assert_eq!(goals, o.shootout.iter().sum::<u32>());
    assert!(game.frames.iter().all(|f| f.players.len() == 22));
    // The viewer counts on it.
    assert_eq!(game.frames.len() as u32, game.options.seconds * 30 + 1);
    assert!(penalty::shootout([None, None], 0, 1).is_err());
}

#[test]
fn a_penalty_taker_runs_up_and_the_keeper_answers_the_run() {
    use penalty::{Book, Dive, Ending, Shot, duel};
    let shot = |x, run| Shot {
        x,
        y: 0.25,
        time: 0.48,
        look: false,
        run,
    };
    let dive = |x| Dive {
        x,
        lead: 24,
        wait: false,
    };
    for (team, run) in [(0, -1), (0, 0), (0, 1), (1, 1)] {
        let mut sim = Sim::new(Options {
            size: 11,
            seed: 3,
            ..Options::default()
        })
        .unwrap();
        let book = Book {
            shots: vec![(shot(2., run), 1.)],
            dives: [-1., 0., 1.].map(|x| vec![(dive(x), 1.)]),
        };
        sim.m.books = [Some(book.clone()), Some(book)];
        let d = sim.m.field.dir(team);
        let spot = d * (sim.m.field.z - 11.);
        sim.next = Some(Restart::new("penalty", team, spot));
        let (mut path, mut keeper) = (Vec::new(), 0.);
        while sim.m.routine.as_ref().is_none_or(|r| r.kicked.is_none()) {
            sim.advance();
            if let Some(r) = &sim.m.routine {
                path.push(sim.m.players[r.taker].pos - spot);
                keeper = r.jobs[0].goal.x * d.z;
            }
        }
        // Every run-up has its own answer.
        assert!((keeper - f32::from(run)).abs() < 0.01, "{keeper}");
        // From behind the ball, on the side away from where the run points.
        let (from, to) = (path[0], path[path.len() - 1]);
        assert!((3.5..4.1).contains(&from.length()) && from.dot(d) < -3.);
        let side = from.x * d.z;
        assert!((side + 1.83 * f32::from(run)).abs() < 0.1, "{side}");
        // Close enough to strike it, still running, never faster than people.
        assert!(to.length() < 0.5, "{to}");
        let speed: Vec<_> = path
            .windows(2)
            .map(|w| w[0].distance(w[1]) * HZ as f32)
            .collect();
        assert!(speed[speed.len() - 6] > 2., "{speed:?}");
        assert!(speed.iter().all(|&v| v < 7.), "{speed:?}");
    }
    // Across the run is less exact than along it, straight on in between.
    let wide = |run| {
        let ends = (1..=600).map(|s| duel(Some(shot(2.9, run)), Some(dive(-2.6)), s));
        ends.filter(|&e| e == Ending::Wide).count()
    };
    let (along, straight, across) = (wide(1), wide(0), wide(-1));
    assert!(
        along + 8 < straight && straight + 8 < across,
        "{along} {straight} {across}"
    );
    let beyond = Shot {
        run: 2,
        ..shot(1., 0)
    };
    assert!(!beyond.valid());
}

pub(super) fn full_match(seed: u32) -> Sim {
    Sim::new(Options {
        size: 11,
        seconds: 5400,
        seed,
        ..Options::default()
    })
    .unwrap()
}

#[test]
fn the_team_closes_up_when_somebody_is_sent_off() {
    for shape in [433, 442] {
        let mut m = Match::new(Options {
            size: 11,
            shapes: [shape; 2],
            ..Options::default()
        });
        for (k, i) in [3, 9, 6, 2].into_iter().enumerate() {
            m.field.dismiss(i);
            let f = m.field;
            assert_eq!(f.lost(0), k as u32 + 1);
            if k == 0 {
                // A midfielder drops back for the centre back, not a winger.
                assert!((5..8).contains(&f.at(0, 3)), "{shape}");
            }
            assert_eq!((f.ids(0).count(), f.ids(1).count()), (10 - k, 11));
            assert!(f.ids(0).all(|j| j != i));
            // Still four at the back and somebody up front, nobody twice.
            let d = f.dir(0);
            let depth = |j: usize| f.anchor(j).dot(d) / f.z;
            let men: Vec<_> = f.ids(0).skip(1).collect();
            let back = men.iter().filter(|&&j| depth(j) < -0.5).count();
            assert_eq!(back, 4, "{shape} {k}");
            assert!(men.iter().any(|&j| depth(j) > -0.1), "{shape} {k}");
            for (n, &a) in men.iter().enumerate() {
                assert!(
                    men[..n]
                        .iter()
                        .all(|&b| f.anchor(a).distance(f.anchor(b)) > 5.)
                );
            }
            let mut posts: Vec<_> = f.posts[..11].to_vec();
            posts.sort_unstable();
            assert!(posts.iter().enumerate().all(|(a, &b)| a == b as usize));
        }
    }
}

#[test]
fn set_pieces_work_with_seven_players() {
    let (_, id) = setup_pitch(Cross::default(), Some(52.5));
    for team in 0..2 {
        let mut m = Match::new(Options {
            size: 11,
            ..Options::default()
        });
        for i in [1, 3, 6, 9, 12, 16, 18, 21] {
            m.field.dismiss(i);
        }
        let d = m.field.dir(team);
        for t in 0..40 {
            for (kind, spot) in [
                ("corner", V::X * 34. + d * 52.5),
                ("free_kick", d * 32.),
                ("free_kick", d * 18. + V::X * 20.),
                ("penalty", d * 41.5),
                ("throw", V::X * 34.),
                ("goal_kick", d * -47.),
            ] {
                let (mut w, _) = setup_pitch(Cross::default(), Some(52.5));
                m.tick = 5000 + t * 97;
                m.restart(Restart::new(kind, team, spot), &mut w.bodies[id]);
                assert!(!m.field.gone(m.last));
                if let Some(r) = &m.routine {
                    assert!(r.jobs.iter().all(|j| !m.field.gone(j.player)));
                    assert!(r.plan.receiver.is_none_or(|i| !m.field.gone(i)));
                }
                for i in (0..22).filter(|&i| m.field.gone(i)) {
                    assert!(m.players[i].pos.x.abs() > 40. && m.roles[i] == "out");
                }
            }
        }
    }
}

#[test]
fn cards_follow_the_offence() {
    use referee::Card;
    let scene = |cover: bool, depth: f32| {
        let mut m = open_play();
        let d = m.field.dir(0);
        for r in &mut m.players {
            r.pos = V::X * 30. - d * 20.;
        }
        let at = d * depth;
        m.players[9] = Runner::new(at, d, 0);
        m.players[9].vel = d * 6.;
        m.players[13] = Runner::new(at - d * 0.4, d, 0);
        m.players[11].pos = d * 52.;
        if cover {
            for j in [12, 14, 15] {
                m.players[j].pos = at + d * 8. + V::X * (j as f32 - 14.) * 3.;
            }
        }
        m.last = 9;
        m.sight = (at + d * 0.4, d * 6.);
        m
    };
    let count = |m: &mut Match, hit| {
        let mut n = [0; 3];
        for t in 0..1000 {
            m.tick = 3000 + t * 7;
            match m.judge(13, 9, hit) {
                None => n[0] += 1,
                Some(Card::Yellow) => n[1] += 1,
                Some(Card::Red) => n[2] += 1,
            }
        }
        n
    };
    // The last man, but not when it is a penalty anyway.
    assert_eq!(count(&mut scene(false, 25.), 4.)[2], 1000);
    assert_eq!(count(&mut scene(false, 40.), 4.)[2], 0);
    // With others behind the ball it is a yellow at worst, unless violent.
    let n = count(&mut scene(true, 25.), 4.);
    assert!(n[2] == 0 && (5..120).contains(&n[1]), "{n:?}");
    assert_eq!(count(&mut scene(true, 25.), 9.8)[2], 1000);
    let hard = count(&mut scene(true, 25.), 8.);
    assert!(hard[1] > n[1] + 100, "{hard:?} {n:?}");
    // Again and again costs a card, but a booked player gets the benefit.
    let mut m = scene(true, 25.);
    m.notes.fouls[13] = 6;
    let often = count(&mut m, 4.);
    assert!(often[1] > n[1] + 300, "{often:?}");
    m.notes.booked = 1 << 13;
    let again = count(&mut m, 4.);
    assert!(again[1] < often[1] / 2 + 60, "{again:?}");
}

#[test]
fn two_yellows_are_a_red_and_the_player_leaves_at_the_restart() {
    use referee::Card;
    let mut sim = full_match(3);
    for _ in 0..400 {
        sim.advance();
    }
    let spot = V::Z * 3.;
    for (k, cards) in [(1, vec![Card::Yellow]), (2, vec![Card::Yellow])] {
        sim.m.notes.due = cards.into_iter().map(|c| (14, c)).collect();
        sim.next = Some(Restart::new("throw", 0, V::X * 34. + spot));
        assert!(!sim.m.field.gone(14));
        sim.advance();
        assert_eq!(sim.m.data.mechanics.yellows, [0, k]);
        assert_eq!(sim.m.data.mechanics.reds, [0, k - 1]);
        assert_eq!(sim.m.field.gone(14), k == 2);
    }
    // A keeper sent off: another one comes on and an outfield player leaves.
    sim.m.notes.due = vec![(0, Card::Red)];
    sim.next = Some(Restart::new("throw", 1, V::X * 34. + spot));
    sim.advance();
    let f = sim.m.field;
    assert!(!f.gone(0) && f.lost(0) == 1 && sim.m.data.mechanics.subs[0] == 1);
    // Down to seven the match goes on.
    sim.m.notes.due = (15..18).map(|i| (i, Card::Red)).collect();
    sim.next = Some(Restart::new("throw", 1, V::X * 34. + spot));
    sim.advance();
    assert_eq!(sim.m.field.ids(1).count(), 7);
    assert!(sim.m.data.abandoned.is_none());
    // Nobody who left touches the ball again.
    let (gone, from) = (sim.m.field.out, sim.m.data.contacts.len());
    for _ in 0..90 * HZ {
        sim.advance();
    }
    let after = &sim.m.data.contacts[from..];
    assert!(after.len() > 50 && after.iter().all(|c| gone & (1 << c.player) == 0));
}

#[test]
fn a_booked_player_keeps_a_distance() {
    let mut m = open_play();
    m.owner = Some(9);
    m.players[9].pos = V::ZERO;
    m.players[9].vel = V::ZERO;
    m.players[13].pos = V::X * 2.;
    assert_eq!(m.careful(13, 7.), 7.);
    m.notes.booked = 1 << 13 | 1 << 5;
    assert!(m.careful(13, 7.) < 3.);
    assert_eq!(m.careful(5, 7.), 7.);
    m.players[13].pos = V::X * 5.;
    assert_eq!(m.careful(13, 7.), 7.);
}

#[test]
fn a_full_match_has_changes_added_time_and_a_winner() {
    let games = std::thread::scope(|s| {
        let runs: Vec<_> = (1..=8)
            .map(|seed| {
                s.spawn(move || {
                    let mut sim = full_match(seed);
                    while !sim.done() {
                        sim.advance();
                        assert!(sim.m.notes.subs.iter().all(|&n| n <= 5));
                        assert!(sim.m.notes.windows.iter().all(|&n| n <= 3));
                    }
                    let end = sim.tick - 1;
                    sim.settle(None);
                    (end, sim.finish(Vec::new()).outcome)
                })
            })
            .collect();
        runs.into_iter()
            .map(|r| r.join().unwrap())
            .collect::<Vec<_>>()
    });
    for (end, o) in games {
        let [a, b] = o.added;
        assert!((60..=600).contains(&a) && (60..=600).contains(&b));
        assert_eq!(end, (5400 + a + b) * HZ);
        let half = o.events.iter().find(|e| e.kind == "halftime").unwrap();
        assert_eq!(half.tick, (2700 + a) * HZ);
        let subs: Vec<_> = o.events.iter().filter(|e| e.kind == "sub").collect();
        // Early ones only replace somebody who is hurt.
        let hurt = |s: &Entry| {
            let same = |e: &&Entry| e.kind == "injury" && e.player == s.player;
            o.events.iter().filter(same).any(|e| e.tick == s.tick)
        };
        assert!(!subs.is_empty());
        assert!(subs.iter().all(|e| e.tick >= 5400 * HZ * 3 / 5 || hurt(e)));
        let side = |s: [u32; 2]| usize::from(s[1] > s[0]);
        if o.score[0] == o.score[1] {
            assert_ne!(o.shootout[0], o.shootout[1]);
            assert_eq!(o.winner, Some(side(o.shootout)));
        } else {
            assert_eq!((o.shootout, o.winner), ([0, 0], Some(side(o.score))));
        }
    }
    // Short matches keep to the clock.
    let o = simulate(
        Options {
            size: 11,
            ..Options::default()
        },
        false,
    )
    .unwrap()
    .outcome;
    assert_eq!((o.added, o.events.last().unwrap().tick), ([0, 0], 60 * HZ));
}

#[test]
fn a_shootout_ends_when_it_is_decided() {
    use penalty::decided;
    // Three behind with three to come, then with two.
    assert!(!decided([3, 0], 5, 5));
    assert!(decided([3, 0], 6, 5));
    // The first side has one left, the second two.
    assert!(decided([0, 2], 7, 5) && !decided([2, 0], 7, 5));
    // The second side still has its fifth.
    assert!(!decided([4, 3], 9, 5));
    assert!(decided([4, 2], 8, 5) && decided([5, 3], 9, 5));
    assert!(!decided([4, 4], 10, 5));
    // Sudden death: both have to have taken one.
    assert!(!decided([5, 4], 11, 5) && decided([5, 4], 12, 5) && !decided([5, 5], 12, 5));
    // A drawn short match, with a replay the viewer accepts.
    let c = Options {
        size: 11,
        seconds: 4,
        decide: true,
        ..Options::default()
    };
    let game = simulate(c, true).unwrap();
    let o = &game.outcome;
    assert_eq!(o.score, [0, 0]);
    assert_ne!(o.shootout[0], o.shootout[1]);
    assert_eq!(game.frames.len() as u32, game.options.seconds * 30 + 1);
    // Either side can win it.
    let won = |seed| {
        let o = simulate(Options { seed, ..c }, false).unwrap().outcome;
        assert_eq!(o.winner, Some(usize::from(o.shootout[1] > o.shootout[0])));
        o.winner.unwrap()
    };
    let red: usize = (1..=12).map(won).sum();
    assert!((1..12).contains(&red), "{red}");
    // Different players take them, and they do not count as shots in the match.
    let mut takers: Vec<_> = o
        .events
        .iter()
        .filter(|e| e.kind == "penalty")
        .map(|e| e.player)
        .collect();
    assert!(takers.len() >= 6);
    takers.truncate(20);
    let n = takers.len();
    takers.sort_unstable();
    takers.dedup();
    assert_eq!(takers.len(), n);
    assert_eq!(o.shots, [0, 0]);
    assert!(
        simulate(Options { decide: false, ..c }, false)
            .unwrap()
            .outcome
            .winner
            .is_none()
    );
}

#[test]
fn a_ball_played_back_is_taken_with_the_feet() {
    let play = |by: usize| {
        let mut m = open_play();
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let d = m.field.dir(0);
        for (i, r) in m.players.iter_mut().enumerate() {
            r.pos = V::X * (i as f32 * 1.2 - 13.) + d * 25.;
        }
        m.players[0] = Runner::new(d * -51., d, 0);
        let from = d * -33. + V::X * 4.;
        m.players[by].pos = from - d * 0.3 * if by < 11 { -1. } else { 1. };
        let ball = &mut world.bodies[id];
        ball.set_translation(from + UP * R, true);
        ball.set_linvel(V::ZERO, true);
        ball.set_angvel(V::ZERO, true);
        m.last = by;
        m.tick = 1000;
        let plan = Plan {
            kind: "pass",
            target: d * -50.5,
            receiver: (by < 11).then_some(0),
        };
        m.kick(ball, by, plan);
        assert_eq!(m.fed, (by < 11).then_some(0));
        let mut old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
        for _ in 0..3 * HZ {
            m.tick += 1;
            if m.live(&mut world, id, &mut old).is_some() || m.owner.is_some() {
                break;
            }
        }
        let hands = m
            .data
            .contacts
            .iter()
            .any(|c| c.player == 0 && c.part.contains("glove"));
        (m.owner, hands, m.data.mechanics.back_passes[0])
    };
    assert_eq!(play(3), (Some(0), false, 1));
    // An opponent's ball may be handled.
    let (_, hands, back) = play(14);
    assert!(hands && back == 0);
}

#[test]
fn a_closed_down_defender_can_use_the_keeper() {
    let mut m = open_play();
    let d = m.field.dir(0);
    for (i, r) in m.players.iter_mut().enumerate() {
        r.pos = d * 30. + V::X * (i as f32 * 1.2 - 13.);
    }
    let p = d * -30. + V::X * 10.;
    m.players[0].pos = d * -51.;
    m.players[2].pos = p;
    m.players[20].pos = p + d * 1.5;
    let plan = Plan {
        kind: "carry",
        target: p,
        receiver: None,
    };
    let back = m.back_pass(2, p, plan).unwrap();
    assert_eq!(back.receiver, Some(0));
    // Past the post if everybody misses it.
    let way = (back.target - p).normalize();
    let x = (p + way * ((-52.5 - p.dot(d)) / way.dot(d))).x;
    assert!(x > 4., "{x}");
    // Not with an opponent close to the keeper, or without pressure.
    m.players[21].pos = d * -46.;
    assert!(m.back_pass(2, p, plan).is_none());
    m.players[21].pos = d * 30.;
    m.players[20].pos = p + d * 9.;
    assert!(m.back_pass(2, p, plan).is_none());
}

#[test]
fn balance_is_symmetric_and_recovers_on_support() {
    let (mut m, _, _) = setup_game();
    m.dead = None;
    m.tick = 71;
    m.players[4] = Runner::new(V::ZERO, F, 0);
    m.players[9] = Runner::new(V::X * 0.53, -F, 0);
    m.players[4].vel = V::X * 2.;
    m.players[9].vel = -V::X * 2.;
    m.skills[9] = m.skills[4];
    let (a, b) = m.players.split_at_mut(9);
    assert!(balance::collide(&mut a[4], &mut b[0], false));
    for (i, velocity) in [(4, V::X * 2.), (9, -V::X * 2.)] {
        m.absorb(i, m.players[i].vel - velocity, V::ZERO, true);
    }
    let level = m.players[4].balance;
    assert!((0.2..0.9).contains(&level));
    assert_eq!(level, m.players[9].balance);
    m.jump[9] = Some(m.tick);
    m.regain(4, level);
    m.regain(9, level);
    assert!(m.players[4].balance > m.players[9].balance && m.players[9].balance >= level);
    let fresh = m.players[4].balance;
    m.data.fitness[4].burst = 0.;
    m.data.fitness[4].energy = 0.52;
    m.regain(4, level);
    assert!(m.players[4].balance < fresh);
    for _ in 0..2 * HZ {
        m.regain(4, m.players[4].balance);
    }
    assert_eq!(m.players[4].balance, 1.);
}

#[test]
fn balance_loss_releases_a_free_ball_only_after_a_legal_hit() {
    let (mut m, mut w, id) = setup_game();
    m.dead = None;
    m.tick = 61;
    m.since = 1;
    m.owner = Some(4);
    m.control = Some(0);
    m.last = 4;
    let pos = F * 13.;
    let p = pos + V::X * 0.48 + UP * R;
    m.players[4] = Runner::new(pos, F, 0);
    m.players[9] = Runner::new(pos + V::X * 0.53, -V::X, 0);
    m.players[9].vel = -V::X * 5.4;
    m.roles[4] = "carry";
    m.skills[4].grit = 1.;
    let b = &mut w.bodies[id];
    b.set_translation(p, true);
    b.set_linvel(F * 2., true);
    assert_eq!(m.movement(p, b.linvel()).map(|s| s.kind), None);
    m.play_ball(b);
    assert!(m.owner.is_none() && m.loose && m.recovery[4] > m.tick);
    assert!(m.strike.is_none() && m.data.contacts.is_empty());
    assert_eq!(m.data.mechanics.balance_losses, [1, 0]);
    assert_eq!(m.data.events.last().unwrap().kind, "off_balance");
    assert_eq!(b.translation(), p);
    assert_eq!(b.linvel(), F * 2.);
    assert_eq!(m.data.turnovers, 0);
    m.acquire(9, b);
    assert_eq!(m.data.turnovers, 1);
    assert_eq!(m.data.events.last().unwrap().kind, "second_ball");
}

#[test]
fn balance_shielding_and_a_whistle_protect_the_carrier() {
    let (mut m, _, _) = setup_game();
    m.dead = None;
    m.tick = 61;
    m.owner = Some(4);
    m.roles[4] = "shield";
    let pos = F * 13.;
    let p = pos + V::X * 0.37 + UP * R;
    m.players[4] = Runner::new(pos, F, 0);
    let runner = m.players[4];
    assert!(!m.absorb(4, V::X * 2.1, p, true));
    let defended = m.players[4].balance;
    m.players[4] = runner;
    m.roles[4] = "carry";
    m.absorb(4, V::X * 2.1, p, true);
    assert!(m.players[4].balance < defended);
    m.players[4] = runner;
    m.players[9] = Runner::new(pos - F * 0.53, F, 0);
    m.players[9].vel = F * 7.;
    let call = m.movement(pos + F * 0.5, V::ZERO).unwrap();
    assert_eq!(call.kind, "free_kick");
    assert_eq!(m.data.mechanics.balance_losses, [0; 2]);
    assert_eq!(m.owner, Some(4));
}

#[test]
fn balance_contested_header_uses_less_neck_speed_at_the_same_contact() {
    let (mut m, mut w, id) = setup_game();
    m.dead = None;
    m.tick = 100;
    let origin = F * (m.field.z - 9.);
    m.players[6] = Runner::new(origin, F, 0);
    m.players[9] = Runner::new(origin + V::X * 0.6, -F, 0);
    m.jump[6] = Some(63);
    let center = m.pose(6).points[0];
    let free = m.head_snap(6, center);
    assert_eq!(free, 7.);
    let mut hits = Vec::new();
    for contested in [false, true] {
        m.jump[9] = contested.then_some(63);
        m.locked = 0;
        let old: Vec<_> = (0..14).map(|i| m.pose(i)).collect();
        let b = &mut w.bodies[id];
        let start = center + F * (R + 0.125);
        b.set_translation(start - F * 0.06, true);
        b.set_linvel(-F * 7.2, true);
        b.set_angvel(V::ZERO, true);
        assert!(m.contacts(b, start, &old).is_none());
        hits.push(*m.data.contacts.last().unwrap());
    }
    assert_eq!(m.data.contacts.len(), 2);
    let (a, b) = (hits[0], hits[1]);
    assert_eq!(a.action, "header");
    assert_eq!(b.center, a.center);
    assert_eq!(b.ball, a.ball);
    assert_eq!(a.execution.unwrap().contest, 0.);
    assert!(b.execution.unwrap().contest > 0.8);
    assert!(V::from_array(b.after).length() < V::from_array(a.after).length());
    assert_eq!(m.data.mechanics.contested_headers, [1, 0]);
}

#[test]
fn balance_fatigue_reduces_boot_control_and_delivery() {
    let run = |tired: bool| {
        let (mut m, mut w, id) = setup_game();
        m.dead = None;
        m.tick = 120;
        m.roles[4] = "race";
        m.owner = None;
        if tired {
            m.data.fitness[4].energy = 0.55;
            m.data.fitness[4].burst = 0.10;
        }
        let ball = &mut w.bodies[id];
        roll_onto_boot(&mut m, ball, 4);
        let after = ball.linvel().length();
        assert_eq!(m.data.contacts.last().unwrap().action, "trap");
        let p = m.players[4].pos + V::X * 0.23 + UP * R;
        ball.set_translation(p, true);
        ball.set_linvel(V::ZERO, true);
        m.owner = Some(4);
        m.kick(
            ball,
            4,
            Plan {
                kind: "cross",
                target: flat(p) + F * 20.,
                receiver: None,
            },
        );
        assert_eq!(m.data.mechanics.tired_kicks[0], u32::from(tired));
        assert_eq!(m.data.mechanics.tired_touches[0], u32::from(tired));
        (after, ball.linvel())
    };
    let (clean, fresh) = run(false);
    let (heavy, tired) = run(true);
    assert!(heavy > clean);
    assert!(tired.length() < fresh.length());
    assert!(tired.x.abs() > fresh.x.abs());
}
