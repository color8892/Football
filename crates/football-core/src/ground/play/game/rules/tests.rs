use super::*;

fn pair(drive: f32, pace: f32) -> (Runner, Runner) {
    let mut a = Runner::new(-F * 0.53, F, 0);
    let mut b = Runner::new(V::ZERO, F, 0);
    a.vel = F * drive;
    b.vel = F * pace;
    (a, b)
}

#[test]
fn dribbler_cannot_win_a_foul_by_running_into_a_planted_or_retreating_player() {
    for drive in [-0.5, 0., 1.2] {
        let (a, mut b) = pair(drive, -7.);
        b.face = -F;
        let p = V::X * 0.6;
        assert!(charge(a, b, p, false, true, false));
        assert!(!charge(a, b, p, true, true, false));
    }
}

#[test]
fn balanced_shoulder_race_is_distinct_from_a_side_charge() {
    let (mut a, mut b) = pair(3.5, -2.6);
    a.face = V::X;
    b.face = V::X;
    a.vel += V::X * 4.;
    b.vel += V::X * 4.;
    let p = V::X * 0.6 + UP * R;
    assert!(charge(a, b, p, false, true, false));
    assert!(!charge(a, b, p, true, true, false));
    assert!(charge(a, b, p + UP * 2., true, true, false));
    assert!(charge(a, b, V::X * 2., true, true, false));
}

#[test]
fn reaching_the_ball_beside_the_carrier_is_not_running_through_their_back() {
    let (a, b) = pair(5., 1.);
    assert!(charge(a, b, F * 0.25, true, true, false));
    assert!(!charge(
        a,
        b,
        a.pos + F * 0.3 + V::X * 0.48,
        true,
        true,
        false
    ));
    assert!(!charge(a, b, F * 0.25, true, true, true));
}

#[test]
fn recent_touch_is_no_licence_for_a_dangerous_follow_through() {
    let (a, mut b) = pair(5.7, -4.);
    b.face = -F;
    let p = a.pos + F * 0.05;
    assert!(!charge(a, b, p, false, false, true));
    assert!(charge(a, b, p, true, false, true));
    let (a, b) = pair(7., 0.);
    assert!(charge(a, b, p, true, true, true));
}

#[test]
fn momentum_along_the_tangent_does_not_make_a_retreating_challenge_reckless() {
    let (mut a, b) = pair(2., 3.);
    a.vel += V::X * 7.;
    assert!(!charge(a, b, F, true, true, false));
}

#[test]
fn lost_balance_and_an_established_dribble_leave_less_margin() {
    let (mut a, mut b) = pair(5., -2.);
    b.face = -F;
    let p = V::X * 0.35;
    assert!(charge(a, b, p, true, true, false));
    assert!(!charge(a, b, p, true, false, false));
    a.balance = 0.5;
    assert!(charge(a, b, p, true, false, false));
}

#[test]
fn the_same_impact_stays_a_foul_across_the_area_line_and_after_half_time() {
    for half in [0, 1] {
        for (depth, kind) in [(26., "penalty"), (14., "free_kick")] {
            let mut m = Match::new(Options {
                realism_pass: true,
                ..Default::default()
            });
            m.field.half = half;
            let d = m.field.dir(0);
            let pos = d * depth;
            m.tick = 61;
            m.dead = None;
            m.owner = Some(4);
            m.players[4] = Runner::new(pos, d, 0);
            m.players[9] = Runner::new(pos - d * 0.53, d, 0);
            m.players[9].vel = d * 5.;
            let call = m.movement(pos + d * 0.3, V::ZERO).unwrap();
            assert_eq!((call.kind, call.team), (kind, 0));
            assert_eq!(m.data.mechanics.fouls, [0, 1]);
        }
    }
}

#[test]
fn legal_shoulder_race_in_the_box_still_resolves_the_collision() {
    for realism_pass in [false, true] {
        let mut m = Match::new(Options {
            match_tuning: true,
            realism_pass,
            ..Default::default()
        });
        let at = F * 26.;
        m.tick = 61;
        m.dead = None;
        m.owner = Some(4);
        m.players[4] = Runner::new(at, V::X, 0);
        m.players[9] = Runner::new(at - F * 0.53, V::X, 0);
        m.players[4].vel = V::X * 4. - F * 2.6;
        m.players[9].vel = V::X * 4. + F * 3.5;
        let call = m.movement(at + V::X * 0.6 + UP * R, V::ZERO);
        assert_eq!(call.map(|r| r.kind), (!realism_pass).then_some("penalty"));
        assert_eq!(m.data.mechanics.fouls, [0, u32::from(!realism_pass)]);
        assert!(closing(m.players[9], m.players[4]) <= 0.01);
    }
}

fn referee() -> Match {
    let mut m = Match::new(Options {
        size: 11,
        composure: true,
        ..Default::default()
    });
    m.tick = 601;
    m.line_up_away(0, 14., 20.);
    m.sight = (V::X * 3., V::ZERO);
    m
}

#[test]
fn equal_closing_speeds_do_not_make_equal_dangerous_charges() {
    use referee::Card;
    for (drive, expected) in [(5., Card::Yellow), (7., Card::Red)] {
        let mut m = referee();
        let (a, mut b) = pair(drive, drive - 10.);
        b.face = -F;
        assert!(charge(a, b, m.sight.0, true, false, false));
        m.offence(13, 9, a, b);
        assert_eq!(m.notes.due, vec![(13, expected)]);
        assert_eq!(m.judge(13, 9, 10.), Some(Card::Red));
    }
}

#[test]
fn running_through_the_back_at_speed_earns_a_red_even_in_the_area() {
    let mut m = referee();
    let (mut a, mut b) = pair(7., 0.);
    b.pos += F * 42.;
    a.pos += F * 42.;
    m.sight = (b.pos + F * 0.25, V::ZERO);
    assert_eq!(m.field.foul(0, b.pos).kind, "penalty");
    m.offence(13, 9, a, b);
    assert_eq!(m.notes.due, vec![(13, referee::Card::Red)]);
}

#[test]
fn denial_requires_a_controllable_ball_and_an_uncovered_run_on_goal() {
    use referee::Card;
    let (mut a, mut b) = pair(6.1, 2.5);
    a.pos += F * 27.;
    b.pos += F * 27.;
    for (owner, pace, cover, card) in [
        (None, 2.5, 0, None),
        (Some(9), 14., 0, None),
        (Some(9), 2.5, 2, None),
        (Some(9), 2.5, 1, Some(Card::Yellow)),
        (Some(9), 2.5, 0, Some(Card::Red)),
    ] {
        let mut m = referee();
        m.owner = owner;
        m.last = 9;
        m.sight = (b.pos + F * 0.45, F * pace);
        for k in 0..cover {
            m.players[14 + k].pos = b.pos + F * 4. + V::X * k as f32;
        }
        assert!(charge(a, b, m.sight.0, true, owner.is_some(), false));
        m.offence(13, 9, a, b);
        assert_eq!(m.notes.due.first().map(|c| c.1), card);
    }
}

#[test]
fn an_attempt_on_the_ball_in_the_box_mitigates_denial_but_not_a_rear_charge() {
    use referee::Card;
    for (back, expected) in [(true, Card::Red), (false, Card::Yellow)] {
        let mut m = referee();
        m.owner = Some(9);
        let mut b = Runner::new(F * 40., F, 0);
        b.vel = F * 2.5;
        let axis = if back { F } else { -F };
        let mut a = Runner::new(b.pos - axis * 0.53, axis, 0);
        a.vel = axis * 6.1;
        m.sight = (b.pos + F * 0.25, b.vel);
        assert!(charge(a, b, m.sight.0, true, true, false));
        assert_eq!(m.field.foul(0, b.pos).kind, "penalty");
        m.offence(13, 9, a, b);
        assert_eq!(m.notes.due, vec![(13, expected)]);
    }
}

#[test]
fn persistent_fouls_start_a_fresh_count_but_a_second_reckless_charge_still_dismisses() {
    let mut m = referee();
    let (a, b) = pair(4., 0.);
    for _ in 0..5 {
        m.offence(13, 9, a, b);
        m.show_cards(V::ZERO);
        m.tick += 600;
    }
    assert_eq!(m.data.mechanics.yellows, [0, 1]);
    assert_eq!(m.data.mechanics.reds, [0, 0]);
    assert_eq!(m.notes.fouls[13], 1);
    assert!(m.booked(13));
    let (a, b) = pair(5.5, 0.);
    m.offence(13, 9, a, b);
    assert_eq!(m.data.mechanics.reds, [0, 0]);
    m.show_cards(V::ZERO);
    assert_eq!(m.data.mechanics.yellows, [0, 2]);
    assert_eq!(m.data.mechanics.reds, [0, 1]);
    assert_eq!(m.notes.leaving, vec![13]);
    m.change_players("free_kick");
    assert!(m.field.gone(13));
}

#[test]
fn five_distinct_violent_charges_still_end_the_match() {
    let mut m = referee();
    let (a, b) = pair(7., 0.);
    for by in 12..17 {
        assert!(m.data.abandoned.is_none());
        m.offence(by, 9, a, b);
        m.show_cards(V::ZERO);
        m.change_players("free_kick");
        m.tick += 600;
    }
    assert_eq!(m.data.mechanics.reds, [0, 5]);
    assert_eq!(m.data.abandoned, Some(1));
}
