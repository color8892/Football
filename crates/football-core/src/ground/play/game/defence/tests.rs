use super::*;

fn transition(enabled: bool, half: u8) -> Match {
    let mut m = Match::new(Options {
        size: 11,
        blue: Style::Press,
        red: Style::Counter,
        match_tuning: enabled,
        contact_physics: true,
        ..Default::default()
    });
    m.field.half = half;
    let f = m.field;
    let dir = f.dir(1);
    for (i, player) in m.players.iter_mut().enumerate() {
        *player = Runner::new(f.anchor(i), f.dir(i / 11), 0);
    }
    m.tick = 300;
    m.won = Some(290);
    m.control = Some(1);
    m.owner = Some(17);
    m.last = 17;
    m.players[17].pos = V::ZERO;
    m.players[6].pos = dir * 1.5;
    for (back, runner, side) in [(2, 19, -1.), (3, 21, 1.)] {
        m.players[back].pos = dir * 15. + V::X * side * 6.;
        m.players[runner].pos = dir * 13. + V::X * side * 6.;
        m.players[runner].vel = dir * 4.;
    }
    m
}

#[test]
fn turnover_preserves_pressure_and_tracks_two_different_receivers() {
    for half in [0, 1] {
        let mut m = transition(true, half);
        let dir = m.field.dir(1);
        m.plan(V::ZERO, V::ZERO);
        assert_eq!(m.roles[6], "press");
        for (back, runner) in [(2, 19), (3, 21)] {
            assert_eq!(m.roles[back], "mark");
            assert!((m.targets[back] - m.players[runner].pos).dot(dir) > 2.);
            assert!((m.targets[back].x - m.players[runner].pos.x).abs() < 1.);
            assert_eq!(m.players[back].pos.dot(dir), 15.);
        }
        m.owner = None;
        m.pending = Some(19);
        let assignment = m.defend(0, dir * 3.);
        assert_eq!(assignment.ball, None);
        assert_eq!(assignment.marks.iter().flatten().count(), 2);
    }
}

#[test]
fn unavailable_and_manual_players_are_never_committed_to_a_screen() {
    let mut m = transition(true, 0);
    m.recovery[2] = m.tick + 80;
    m.pilot[3] = Some(Command {
        ahead: 1.,
        ..Default::default()
    });
    m.field.out |= 1 << 4;
    let a = m.defend(0, V::ZERO);
    assert_eq!(a.marks.iter().flatten().count(), 2);
    assert!(
        a.marks
            .iter()
            .flatten()
            .all(|(i, _)| ![0, 2, 3, 4, 6].contains(i))
    );
    m.plan(V::ZERO, V::ZERO);
    assert_eq!(m.roles[3], "free");
    assert!((m.targets[3] - m.players[3].pos).dot(m.field.dir(0)) > 9.);
}

#[test]
fn midfield_screen_expires_and_legacy_or_cross_duties_are_unchanged() {
    let mut m = transition(false, 0);
    assert!(m.defend(0, V::ZERO).marks.iter().all(Option::is_none));
    let mut tuned = transition(true, 0);
    tuned.tick = 290 + 6 * HZ;
    assert!(tuned.defend(0, V::ZERO).marks.iter().all(Option::is_none));
    m.crossing = Some(1.);
    tuned.crossing = m.crossing;
    let p = m.field.dir(1) * 39. + V::X * 17.;
    assert_eq!(m.defend(0, p).marks, tuned.defend(0, p).marks);
}

#[test]
fn high_press_keeps_centre_backs_goal_side_of_a_halfway_outlet() {
    for half in [0, 1] {
        let mut m = transition(true, half);
        let d = m.field.dir(0);
        let ball = d * 36.;
        m.owner = Some(9);
        m.players[9].pos = ball;
        m.control = Some(0);
        for (j, player) in m.players.iter_mut().enumerate().skip(12) {
            player.pos = d * 23. + V::X * (j as f32 - 17.);
        }
        m.players[20].pos = V::ZERO;
        m.plan(ball, V::ZERO);
        for i in [2, 3] {
            assert_eq!(m.roles[i], "support");
            assert_eq!(m.targets[i].dot(d), -4.);
        }
        m.match_tuning = false;
        m.plan(ball, V::ZERO);
        assert!(m.targets[2].dot(d) > 10.);
    }
}

#[test]
fn counter_backs_split_only_for_a_keeper_under_pressure() {
    let mut m = transition(true, 0);
    let d = m.field.dir(1);
    let p = -d * 48.;
    m.owner = Some(11);
    m.players[11].pos = p;
    m.held = true;
    m.players[9].pos = p + d * 8.;
    m.plan(p, V::ZERO);
    let span = (m.targets[13].x - m.targets[14].x).abs();
    assert!(span > 24.);
    assert!(m.targets[17].x.abs() > 5.);
    assert!((m.targets[17] - m.targets[13]).dot(d) > 8.);
    m.players[9].pos = V::ZERO;
    m.plan(p, V::ZERO);
    assert_eq!(m.targets[13], m.field.shape(13, p, true, Style::Counter));
}

#[test]
fn braking_keeps_lateral_cover_and_still_requires_ground_traction() {
    for half in [0, 1] {
        let mut m = transition(true, half);
        let d = m.field.dir(1);
        let start = d * (m.field.z - 10.);
        let wish = d * 5. + V::X * 1.5;
        m.players[17] = Runner::new(start, d, 0);
        m.players[6] = Runner::new(start - d * 0.85, d, 0);
        m.players[6].vel = d * 5.;
        let safer = m.contain_in_box(6, wish, 10.);
        assert_eq!(safer.x, wish.x);
        assert!((1.5..2.5).contains(&safer.dot(d)));
        let before = m.players[6].vel;
        m.players[6].steer(safer, 10.);
        assert!(m.players[6].vel.distance(before) <= 10. * DT + 1e-5);
        assert!(
            rules::reckless(m.players[6], m.players[17]),
            "too late to brake"
        );
        assert_eq!(m.contain_in_box(6, -wish, 10.), -wish);
        m.players[6].pos = start - d * 6.;
        assert_eq!(m.contain_in_box(6, wish, 10.), wish);
        m.players[6].pos = V::ZERO;
        m.players[17].pos = d * 0.8;
        assert_eq!(m.contain_in_box(6, wish, 10.), wish);
    }
}

fn shooting_lane(half: u8, side: f32) -> (Match, V) {
    let mut m = transition(true, half);
    m.realism_pass = true;
    let d = m.field.dir(1);
    let goal = d * m.field.z;
    let p = goal - d * 12.;
    m.players[17] = Runner::new(p, d, 0);
    m.players[6] = Runner::new(p + V::X * side * 1.2, -d, 0);
    m.players[2] = Runner::new(p + d * 4. - V::X * side * 1.1, -d, 0);
    m.players[3] = Runner::new(goal - d * 2. - V::X * side * 1.9, -d, 0);
    m.players[0] = Runner::new(goal - d * 1.4 + V::X * side * 3., -d, 0);
    m.sight = (p + UP * R, V::ZERO);
    (m, p)
}

#[test]
fn exposed_goal_keeps_pressure_and_separates_block_from_line_cover() {
    for half in [0, 1] {
        for side in [-1., 1.] {
            let (mut m, p) = shooting_lane(half, side);
            let d = m.field.dir(1);
            let start = m.players[2].pos;
            m.plan(p, V::ZERO);
            assert_eq!(
                (m.roles[6], m.roles[2], m.roles[3]),
                ("press", "mark", "cover")
            );
            let block = m.targets[2];
            let cover = m.targets[3];
            assert!((block - p).dot(d) > 3.);
            assert!(cover.x * side < -1.5);
            assert!((m.field.z - cover.dot(d) - 0.92).abs() < 0.001);
            assert!((block - p).normalize().dot((cover - p).normalize()) > 0.9999);
            assert_eq!(start, m.players[2].pos);
            // The movement integrator still limits how quickly they can close.
            let _ = m.movement(p, V::ZERO);
            assert!(m.players[2].pos.distance(start) < 0.003);
            assert!(m.players[2].vel.distance(V::ZERO) < 0.12);
        }
    }
}

#[test]
fn covering_player_is_released_when_the_keeper_recovers() {
    let (mut m, p) = shooting_lane(0, 1.);
    m.players[0].pos.x = 0.;
    assert!(m.defend(0, p).cover.is_none());
    m.keepers[0].recover = m.tick + 12;
    assert!(m.defend(0, p).cover.is_some());
    m.tick += 12;
    assert!(m.defend(0, p).cover.is_none());
    m.players[0].pos = p + m.field.dir(1) * 4.;
    assert!(m.defend(0, p).cover.is_some());
    m.realism_pass = false;
    let legacy = m.defend(0, p);
    assert!(legacy.cover.is_none() && legacy.marks[2].is_none());
}

#[test]
fn observed_shot_is_screened_only_when_reachable_and_on_target() {
    let (mut m, p) = shooting_lane(0, 1.);
    let d = m.field.dir(1);
    m.owner = None;
    m.sight.1 = d * 22. + V::X * 3.;
    m.players[2].pos = p + d * 4. + V::X * 0.7;
    let (i, at) = m.defend(0, p).marks[2].unwrap();
    assert_eq!(i, 2);
    assert!((at - p).normalize().dot(m.sight.1.normalize()) > 0.9999);
    m.players[2].pos.x = 8.;
    assert!(m.defend(0, p).marks[2].is_none());
    m.players[2].pos.x = 0.;
    m.sight.1 = d * 22. + V::X * 15.;
    assert!(m.defend(0, p).marks[2].is_none());
}

#[test]
fn shot_duties_do_not_override_ordered_players_or_crosses() {
    let (mut m, p) = shooting_lane(0, 1.);
    m.pilot[2] = Some(Command::default());
    m.recovery[3] = m.tick + 12;
    let a = m.defend(0, p);
    assert!(
        [a.cover, a.marks[2]]
            .into_iter()
            .flatten()
            .all(|(i, _)| i != 2 && i != 3)
    );
    m.crossing = Some(1.);
    m.sight.0.y = 2.;
    let aerial = m.defend(0, p);
    m.realism_pass = false;
    let legacy = m.defend(0, p);
    assert_eq!(
        (aerial.ball, aerial.cover, aerial.marks),
        (legacy.ball, legacy.cover, legacy.marks)
    );
}

#[test]
fn a_set_receiver_draws_one_marker_but_loose_touches_trigger_the_press() {
    for half in [0, 1] {
        let mut m = transition(true, half);
        m.realism_pass = true;
        m.won = None;
        let d = m.field.dir(0);
        let p = d * 15.;
        m.players[17] = Runner::new(p, -d, 0);
        m.players[6] = Runner::new(p - d * 3., d, 0);
        assert!(!m.press_trigger(0, p));
        assert!(m.press_trigger(0, p - d));
        m.won = Some(m.tick - 20);
        assert!(m.press_trigger(0, p));
        m.won = None;
        let front = m.jockey(6, p, false).unwrap();
        let cover = m.jockey(6, p, true).unwrap();
        assert!(cover.distance(front) > 2.);
        assert!(m.jockey(6, p - d, false).is_none());
        m.players[17].face = d;
        assert!(m.press_trigger(0, p));
        assert!(m.jockey(6, p, false).is_none());
    }
}

#[test]
fn counter_backs_offer_a_short_route_out_of_pressure() {
    let mut m = transition(true, 0);
    m.realism_pass = true;
    let d = m.field.dir(1);
    let p = -d * 25.;
    let far = d * 6.;
    let short = m.rest_defence(13, p, far);
    assert!((short - p).dot(d) <= 12.);
    m.realism_pass = false;
    assert_eq!(m.rest_defence(13, p, far), far);
}

#[test]
fn wide_service_draws_a_closer_marker_than_midfield_buildup() {
    for half in [0, 1] {
        let mut m = transition(true, half);
        m.realism_pass = true;
        m.styles[0] = Style::Balanced;
        let d = m.field.dir(1);
        let goal = d * m.field.z;
        let mut distances = Vec::new();
        for x in [0., 24., -24.] {
            let ball = d * 18. + V::X * x;
            let way = (goal - ball).normalize();
            m.players[17] = Runner::new(ball, way, 0);
            m.players[6] = Runner::new(ball + way * 4., -way, 0);
            distances.push(m.jockey(6, ball, false).unwrap().distance(ball));
        }
        assert!(distances[0] > distances[1] + 1.);
        assert!((distances[1] - distances[2]).abs() < 1e-5);
    }
}
