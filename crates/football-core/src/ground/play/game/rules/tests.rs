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
