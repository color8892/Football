//! Map a live winger's world-space stick and charge to one launch request.
//! No flight state is stored here. The actual boot can underhit this ball.
use super::*;

pub(super) struct WingOrder {
    pub kind: CrossStyle,
    pub zone: V,
    pub profile: Profile,
}

impl Match {
    pub(super) fn wing_order(
        &self,
        from: V,
        player: usize,
        stick: V,
        power: f32,
    ) -> Option<WingOrder> {
        let f = self.field;
        if !self.live_control
            || f.n != 11
            || !self.full_physics
            || player >= 2 * f.n
            || self.cross_style.is_some()
        {
            return None;
        }
        let team = player / f.n;
        let flank = f.flank(team, from)?;
        let dir = f.dir(team);
        let depth = f.z - from.dot(dir);
        if !(0.0..35.).contains(&depth) {
            return None;
        }

        let q = power.clamp(0., 1.);
        let stick = flat(stick).clamp_length_max(1.);
        let forward = stick.dot(dir);
        let inward = -flank * stick.x;
        // Forward diagonals favour the near post, a square delivery with a
        // long charge reaches across goal. Neutral uses charge alone.
        let reach = smooth((q + 0.16 * inward - 0.53 * forward.max(0.) - 0.08) / 0.90);
        let (kind, x, distance, height, pace, hang) = if forward < -0.35 {
            // Pull back behind the crosser, low enough for a first-time shot.
            let drop = (depth + 4. + 3. * q).max(10.);
            (
                CrossStyle::Driven,
                3. - 6. * reach,
                drop,
                0.29 + 0.38 * q,
                21.5 + 3.5 * q,
                0.58,
            )
        } else {
            let kind = if depth < 8. {
                CrossStyle::Outswing
            } else {
                CrossStyle::Inswing
            };
            (
                kind,
                4.8 - 10. * reach,
                6.5 + 1.5 * reach - forward,
                1.42 + 0.72 * q,
                15.5 + 4. * q,
                0.93 + 0.27 * q,
            )
        };
        let zone = f.clamp(dir * (f.z - distance) + V::X * (flank * x));
        let mut profile = Profile {
            height,
            pace,
            hang,
            ..kind.profile(false)
        };
        if kind == CrossStyle::Driven {
            // A little backspin carries a flat cutback. Heavy topspin on
            // this flight would require lofting it over the receiver.
            profile.top = -7.;
        }
        Some(WingOrder {
            kind,
            zone,
            profile,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{PASSER, RUNNER, kick, set_up};
    use super::*;

    fn wing(flank: f32, half: u8, ahead: f32, power: f32) -> (Match, V) {
        let (mut m, from) = set_up(flank, half, true);
        m.live_control = true;
        m.pilot[PASSER] = Some(Command::default());
        let aim = -flank * V::X + m.field.dir(0) * ahead;
        m.live_cross = Some((PASSER, aim, power));
        (m, from)
    }

    fn service(m: &Match, from: V) -> Service {
        m.delivery_plan(from, PASSER, RUNNER)
    }

    fn same_service(a: Service, b: Service) {
        assert_eq!(a.target, b.target);
        assert_eq!(a.velocity, b.velocity);
        assert_eq!(a.spin, b.spin);
        assert_eq!(a.time, b.time);
        assert_eq!(a.kind, b.kind);
    }

    #[test]
    fn receiver_preview_is_independent_of_pending_orders_and_matches_release() {
        let (mut m, from) = wing(1., 0, 0., 0.9);
        m.live_cross = None;
        let zone = m.manual_zone(from, PASSER, -V::X, 0.9).unwrap();
        assert!(zone.x < -4. && zone.y == 0.);
        m.live_cross = Some((PASSER, F, 0.1));
        assert_eq!(m.manual_zone(from, PASSER, -V::X, 0.9), Some(zone));
        m.live_cross = Some((PASSER, -V::X, 0.9));
        assert!(flat(service(&m, from).target).distance(zone) < 1.101);
    }

    #[test]
    fn manual_orders_do_not_leak_to_other_players_ai_or_forced_profiles() {
        let (mut m, from) = wing(1., 0, 1., 0.8);
        let order = m.live_cross.take();
        let base = service(&m, from);
        m.live_cross = Some((RUNNER, F, 1.));
        same_service(base, service(&m, from));
        m.live_cross = order;
        m.live_control = false;
        same_service(base, service(&m, from));
        m.live_control = true;
        m.cross_style = Some(CrossStyle::Lofted);
        let forced = service(&m, from);
        assert_eq!(forced.kind, CrossStyle::Lofted);
        m.live_cross = None;
        same_service(forced, service(&m, from));
    }

    #[test]
    fn midfield_and_central_crosses_keep_the_existing_receiver_solution() {
        let (mut m, from) = wing(1., 0, -1., 0.2);
        let other = [V::X * 21. + UP * R, from - F * 21., from - V::X * 11.];
        for p in other {
            let ordered = service(&m, p);
            let saved = m.live_cross.take();
            same_service(ordered, service(&m, p));
            m.live_cross = saved;
        }
        assert!(m.manual_zone(from - F * 20.9, PASSER, -F, 0.2).is_some());
        let mut seven = Match::new(Options {
            size: 7,
            full_physics: true,
            ..Default::default()
        });
        seven.live_control = true;
        seven.live_cross = Some((3, F, 1.));
        assert!(seven.manual_zone(V::X * 15. + F * 18., 3, F, 1.).is_none());
    }

    #[test]
    fn direction_alone_can_select_both_posts_or_pull_the_ball_back() {
        for half in [0, 1] {
            for flank in [-1., 1.] {
                let [near, far, back] = [1., 0., -1.].map(|ahead| {
                    let (m, from) = wing(flank, half, ahead, 0.62);
                    let cross = service(&m, from);
                    let advance = (cross.target - from).dot(m.field.dir(0));
                    (flank * cross.target.x, advance, cross.target.y, cross.kind)
                });
                assert!(near.0 > 1.8 && far.0 < -2.4, "{near:?} {far:?}");
                assert!(near.1 > far.1 && far.1 > 4.);
                assert!(back.1 < -3. && back.2 < 0.6);
                assert_eq!(back.3, CrossStyle::Driven);
            }
        }
    }

    #[test]
    fn charging_a_square_delivery_changes_range_height_and_boot_speed() {
        for aim in [V::ZERO, -V::X] {
            let [near, middle, far] = [0.1, 0.48, 0.95].map(|power| {
                let (mut m, from) = wing(1., 0, 0., power);
                m.live_cross = Some((PASSER, aim, power));
                kick(&mut m, from);
                m.data.open_crosses[0]
            });
            assert!(near.target[0] > middle.target[0] && middle.target[0] > far.target[0]);
            assert!(far.target[1] > near.target[1] + 0.5);
            assert!(far.landing[0] < near.landing[0] - 6.);
            let speed = |c: Delivery| V::from_array(c.velocity).length();
            assert!(speed(far) > speed(near) + 2.);
        }
    }

    #[test]
    fn runner_assist_is_bounded_and_does_not_target_a_faraway_teammate() {
        let (mut m, from) = wing(-1., 0, 0., 0.7);
        let zone = m.manual_zone(from, PASSER, V::X, 0.7).unwrap();
        m.players[RUNNER].pos = zone + V::X * 0.4;
        let close = service(&m, from);
        assert!((close.target.x - zone.x - 0.4).abs() < 1e-5);
        m.players[RUNNER].pos = V::ZERO;
        let far = service(&m, from);
        assert!((flat(far.target).distance(zone) - 1.1).abs() < 0.001);
        assert!(flat(far.target).length() > 40.);
    }

    #[test]
    fn live_cross_reaches_meeting_height_then_lands_under_rapier_alone() {
        for half in [0, 1] {
            for flank in [-1., 1.] {
                for (ahead, power) in [(1., 0.35), (0., 0.9), (-1., 0.4)] {
                    let (mut m, from) = wing(flank, half, ahead, power);
                    let (mut world, id) = kick(&mut m, from);
                    let delivery = m.data.open_crosses[0];
                    let arrival = (delivery.time / DT).round() as u32;
                    let landing = (delivery.flight_time / DT).floor() as u32;
                    assert!(arrival < landing);
                    let mut apex = 0.0_f32;
                    for tick in 1..=landing {
                        flight::prepare(&mut world.bodies[id]);
                        world.step();
                        let p = world.bodies[id].translation();
                        apex = apex.max(p.y);
                        if tick == arrival {
                            let miss = p.distance(V::from_array(delivery.target));
                            assert!(miss < 0.15, "{delivery:?} {p:?}");
                            assert!(world.bodies[id].linvel().y < 0.);
                            if ahead < 0. {
                                assert!(apex < 1.3, "cutback rose to {apex} m");
                            }
                            if half == 0 && flank > 0. {
                                println!(
                                    "aim={ahead} power={power} apex={apex:.3} meet={p:?} miss={miss:.3} {delivery:?}"
                                );
                            }
                        }
                    }
                    let p = world.bodies[id].translation();
                    assert!(p.distance(V::from_array(delivery.landing)) < 0.25);
                }
            }
        }
    }

    #[test]
    fn manual_target_survives_fatigue_but_the_actual_cross_falls_short() {
        let (mut m, from) = wing(-1., 1, 0., 0.95);
        kick(&mut m, from);
        m.data.fitness[PASSER].energy = 0.55;
        m.data.fitness[PASSER].burst = 0.10;
        kick(&mut m, from);
        let fresh = m.data.open_crosses[0];
        let tired = m.data.open_crosses[1];
        assert_eq!(fresh.target, tired.target);
        assert!(fresh.landing[0] > tired.landing[0] + 1.);
        assert!(fresh.spin[1].abs() > tired.spin[1].abs());
    }
}
