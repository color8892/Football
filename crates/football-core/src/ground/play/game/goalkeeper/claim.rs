//! High balls after the first swept glove hit. All offsets here are in
//! metres at that instant. No intercept prediction or future point is used.
use super::handling::{Glove, Handling};
use super::*;

const REACH: f32 = 0.62; // shoulder to glove centre in Keeper::track
const SEPARATION: f32 = R + 0.095;

impl Glove {
    pub(in super::super) fn high(&self, arm: V, palms: V, contest: f32, ready: bool) -> Handling {
        self.resolve_high(arm, palms, None, contest, ready, false)
    }

    /// Both hand velocities come from this tick's sweep. Never move a
    /// collider to manufacture a contact with a ball beyond either glove.
    pub(in super::super) fn claim(
        &self,
        arm: V,
        palms: V,
        other_velocity: V,
        contest: f32,
        ready: bool,
    ) -> Handling {
        self.resolve_high(arm, palms, Some(other_velocity), contest, ready, false)
    }

    pub(in super::super) fn secure_claim(
        &self,
        arm: V,
        palms: V,
        other_velocity: V,
        contest: f32,
        ready: bool,
    ) -> Handling {
        self.resolve_high(arm, palms, Some(other_velocity), contest, ready, true)
    }

    fn resolve_high(
        &self,
        arm: V,
        palms: V,
        other_velocity: Option<V>,
        contest: f32,
        ready: bool,
        cushion: bool,
    ) -> Handling {
        let n = self.normal;
        let hand = self.hand.clamp_length_max(10.);
        let relative = self.incoming - hand;
        let surface = relative + self.spin.cross(-R * n);
        let closing = -relative.dot(n);
        let incidence = closing / relative.length().max(0.01);
        let stretch = ((arm.length() / REACH - 0.70) / 0.30).clamp(0., 1.);
        // Body collisions already lower balance. A jumping opponent in the
        // same reach corridor also limits the room to bring the palms in.
        let brace = self.support.clamp(0., 1.) * (1. - 0.52 * contest);
        let respond = |speed: V, bounce: f32, mass: f32| {
            let impulse = header::contact_impulse(surface - speed, n, bounce, mass);
            (self.incoming + impulse / MASS).clamp_length_max(30.)
        };
        if incidence < 0.34 || !ready {
            return Handling::Tip(respond(V::ZERO, 0.22, 0.55));
        }

        // The other glove has to flank the ball. Allow 3 cm of flexible
        // finger cover, but reject a second hand behind the first one.
        let spacing = palms.length();
        let between = (n * SEPARATION).dot(palms.normalize_or_zero());
        let cradle = self.far_distance <= SEPARATION + 0.03
            && (0.14..0.38).contains(&spacing)
            && between >= 0.035
            && between <= spacing - 0.035;
        if cradle && contest < 0.5 {
            // Resolve the spin at the second palm as well: spin about the
            // first contact normal is invisible at that point alone.
            let far_n = (n * SEPARATION - palms).normalize_or(n);
            let limit = (10. + 11. * brace) * (1. - 0.24 * stretch);
            let (load, capacity) = if let Some(other) = other_velocity {
                let other = other.clamp_length_max(10.);
                let far_surface = self.incoming - other + self.spin.cross(-R * far_n);
                // A centred ball shares its kinetic load across the two
                // palms. Near the edge one hand has to take the larger load.
                let centre = (1. - 2. * (between / spacing - 0.5).abs()).clamp(0., 1.);
                let cover =
                    centre * (1. - ((self.far_distance - SEPARATION) / 0.03).clamp(0., 1.) * 0.65);
                let peak = surface.length_squared().max(far_surface.length_squared());
                let shared = (surface.length_squared() + far_surface.length_squared()) * 0.5;
                let load = (peak - cover * (peak - shared)).sqrt();
                // As the elbows give, the pair can move back with the
                // incoming ball. A second hand moving away from the first
                // loses that extra stroke and lets the ball slip through.
                let opening = (other - hand).dot(palms / spacing).max(0.);
                // A spinning ball can roll through a static grip. Opposite
                // surface velocities consume some of the available friction.
                let shear = ((surface - far_surface).length_squared() / 100.).min(1.);
                let together = (1. - opening / 3.).clamp(0., 1.) * (1. - 0.60 * shear);
                let stroke = (0.55 - 0.24 * stretch) * cover * together * brace;
                // A keeper can yield through both shoulders after a clean
                // two-palm arrival. Only the closing component is absorbed:
                // spin, imbalance and separating fingers still cause spills.
                let give = if cushion && contest < 0.25 {
                    let stable = ((brace - 0.58) / 0.32).clamp(0., 1.);
                    let paired = ((together - 0.60) / 0.32).clamp(0., 1.);
                    let far_closing = -far_surface.dot(far_n);
                    // Up to 7.5 cm of controlled travel over 30 ms.
                    2.5 * stable * paired * cover * (closing.min(far_closing) / 7.).clamp(0., 1.)
                } else {
                    0.
                };
                let capacity = limit * (1. + stroke).sqrt() * (0.75 + 0.25 * together)
                    + give * incidence.clamp(0., 1.);
                (load, capacity)
            } else {
                let far_surface = relative + self.spin.cross(-R * far_n);
                (surface.length().max(far_surface.length()), limit)
            };
            if brace >= 0.42 && load <= capacity {
                return Handling::Catch;
            }
            return Handling::Spill(respond(V::ZERO, 0.20, 3.2));
        }
        if brace < 0.28 {
            return Handling::Parry(respond(V::ZERO, 0.28, 1.45));
        }
        // One fist drives along the real surface normal. Only the remaining
        // stroke can add speed beyond the swept velocity of that same hand.
        let speed = 7.5 * brace * (1. - 0.68 * stretch);
        let drive = (speed - hand.dot(n).max(0.)).max(0.);
        Handling::Fist(respond(n * drive, 0.38, 1.9 + 0.8 * brace))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_hands(speed: f32) -> (Glove, V) {
        let palms = V::X * 0.24;
        let ball = palms * 0.5 + V::Z * (SEPARATION.powi(2) - 0.12_f32.powi(2)).sqrt();
        let glove = Glove {
            incoming: -V::Z * speed,
            hand: V::ZERO,
            normal: ball.normalize(),
            spin: V::ZERO,
            far_distance: (ball - palms).length(),
            support: 1.,
        };
        (glove, palms)
    }

    #[test]
    fn shoulder_give_is_reserved_for_a_clean_and_balanced_arrival() {
        let (mut g, palms) = two_hands(19.);
        let arm = V::Z * REACH;
        assert!(matches!(
            g.claim(arm, palms, V::ZERO, 0., true),
            Handling::Spill(_)
        ));
        assert!(matches!(
            g.secure_claim(arm, palms, V::ZERO, 0., true),
            Handling::Catch
        ));
        assert!(matches!(
            g.secure_claim(arm, palms, V::X * 4., 0., true),
            Handling::Spill(_)
        ));
        assert!(matches!(
            g.secure_claim(arm, palms, V::ZERO, 0.8, true),
            Handling::Fist(_)
        ));
        g.support = 0.38;
        assert!(matches!(
            g.secure_claim(arm, palms, V::ZERO, 0., true),
            Handling::Spill(_)
        ));
        g.support = 1.;
        g.far_distance = SEPARATION + 0.035;
        assert!(matches!(
            g.secure_claim(arm, palms, V::ZERO, 0., true),
            Handling::Fist(_)
        ));
    }

    #[test]
    fn coupled_palms_absorb_together_but_opening_the_far_hand_spills() {
        let (g, palms) = two_hands(23.);
        let arm = V::Z * 0.4;
        assert!(matches!(g.high(arm, palms, 0., true), Handling::Spill(_)));
        assert!(matches!(
            g.claim(arm, palms, V::ZERO, 0., true),
            Handling::Catch
        ));
        assert!(matches!(
            g.claim(arm, palms, V::X * 3., 0., true),
            Handling::Spill(_)
        ));
        assert!(matches!(
            g.claim(arm, palms, V::ZERO, 0.75, true),
            Handling::Fist(_)
        ));
        assert!(matches!(
            g.claim(arm, palms, V::ZERO, 0., false),
            Handling::Tip(_)
        ));
    }

    #[test]
    fn following_the_flight_with_both_hands_cannot_cancel_imbalance_or_spin() {
        let (mut g, palms) = two_hands(27.);
        let arm = V::Z * 0.4;
        let withdraw = -V::Z * 4.;
        g.hand = withdraw;
        assert!(matches!(
            g.claim(arm, palms, withdraw, 0., true),
            Handling::Catch
        ));
        assert!(matches!(
            g.claim(arm, palms, -withdraw, 0., true),
            Handling::Spill(_)
        ));
        g.spin = g.normal * 90.;
        assert!(matches!(
            g.claim(arm, palms, withdraw, 0., true),
            Handling::Spill(_)
        ));
        g.spin = V::ZERO;
        g.support = 0.3;
        assert!(matches!(
            g.claim(arm, palms, withdraw, 0., true),
            Handling::Spill(_)
        ));
    }

    #[test]
    fn a_tucked_elbow_can_cushion_a_ball_that_spills_at_full_stretch() {
        let (g, palms) = two_hands(18.);
        assert!(matches!(
            g.high(V::Z * 0.4, palms, 0., true),
            Handling::Catch
        ));
        assert!(matches!(
            g.high(V::Z * REACH, palms, 0., true),
            Handling::Spill(_)
        ));
    }

    #[test]
    fn withdrawing_both_palms_reduces_the_load() {
        let (mut g, palms) = two_hands(22.);
        assert!(matches!(
            g.high(V::Z * 0.4, palms, 0., true),
            Handling::Spill(_)
        ));
        g.hand = -V::Z * 3.;
        assert!(matches!(
            g.high(V::Z * 0.4, palms, 0., true),
            Handling::Catch
        ));
    }

    #[test]
    fn axial_spin_can_slip_out_of_the_opposite_hand() {
        let (mut g, palms) = two_hands(20.);
        g.spin = g.normal * 90.;
        assert!(matches!(
            g.high(V::Z * 0.38, palms, 0., true),
            Handling::Spill(_)
        ));
    }

    #[test]
    fn a_contested_ball_needs_a_supported_fist() {
        let (mut g, palms) = two_hands(10.);
        assert!(matches!(
            g.high(UP * 0.5, palms, 0.8, true),
            Handling::Fist(_)
        ));
        g.support = 0.3;
        assert!(matches!(
            g.high(UP * 0.5, palms, 0.8, true),
            Handling::Parry(_)
        ));
        assert!(matches!(
            g.high(UP * 0.5, palms, 0.8, false),
            Handling::Tip(_)
        ));
    }

    #[test]
    fn a_fist_preserves_the_side_of_the_actual_impact() {
        let (mut g, palms) = two_hands(12.);
        g.far_distance = 0.39;
        let Handling::Fist(right) = g.high(UP * 0.4, palms, 0., true) else {
            panic!()
        };
        g.normal.x = -g.normal.x;
        let Handling::Fist(left) = g.high(UP * 0.4, -palms, 0., true) else {
            panic!()
        };
        assert!(right.x > 0. && right.x == -left.x && right.z == left.z);
        let Handling::Fist(stretched) = g.high(UP * REACH, -palms, 0., true) else {
            panic!()
        };
        assert!(stretched.dot(g.normal) < left.dot(g.normal));
    }

    // A cross moves through the actual two glove spheres within a physics
    // step. Change the lateral error, relative pace or contact history only.
    fn crossing(x: f32, speed: f32, bump: bool, enhanced: bool) -> Match {
        crossing_mode(x, speed, bump, enhanced, false)
    }

    fn crossing_mode(x: f32, speed: f32, bump: bool, enhanced: bool, realism_pass: bool) -> Match {
        crossing_with(
            x,
            speed,
            bump,
            Options {
                realism_pass,
                contact_physics: enhanced,
                ..Options::default()
            },
        )
    }

    fn crossing_with(x: f32, speed: f32, bump: bool, options: Options) -> Match {
        let mut m = Match::new(Options {
            size: 11,
            realistic_physics: true,
            ..options
        });
        m.tick = 120;
        m.last = 9;
        let d = m.field.dir(1);
        let root = -d * (m.field.z - 4.);
        m.players[11] = Runner::new(root, d, 0);
        m.jump[11] = Some(m.tick - 33);
        if bump {
            m.absorb(11, V::X * 3.2, root + UP * 2., true);
        }
        let base = Rig::runner_pose(m.players[11], "keeper", "set", 0.015);
        for _ in 0..30 {
            m.keepers[1].track(
                base,
                root + d * 0.33 + UP * 1.61,
                d,
                touch::Reach::Stand,
                DT,
            );
        }
        let old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
        let middle = (old[11].points[5] + old[11].points[6]) * 0.5;
        let start = middle + d * 0.222 + V::X * x;
        m.high_ball = Some(high_ball::Claim {
            player: 11,
            meet: m.tick + 1,
            ball: middle,
            base: root,
        });
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        ball.set_linvel(-d * speed, true);
        ball.set_translation(start - d * speed * DT, true);
        assert!(m.contacts(ball, start, &old).is_none());
        for hit in &m.data.contacts {
            assert_eq!(hit.player, 11);
            assert!(hit.part.ends_with("glove") && hit.ball[1] > 1.9);
            let distance = V::from_array(hit.ball).distance(V::from_array(hit.center));
            assert!((distance - SEPARATION).abs() < 0.0001);
            assert!(hit.fraction > 0. && hit.fraction < 1.);
        }
        m
    }

    #[test]
    fn composure_never_grants_possession_after_a_spill_or_miss() {
        let options = Options {
            composure: true,
            ..Options::default()
        };
        for (x, speed, bump) in [(0., 14., true), (0., 32., false), (0.36, 14., false)] {
            let m = crossing_with(x, speed, bump, options);
            assert!(!m.held && m.owner.is_none());
            if x == 0. {
                assert!(m.loose);
                assert_eq!(m.data.contacts[0].action, "parry");
                assert_eq!(m.data.mechanics.full.unwrap().aerial_spills, 1);
            } else {
                assert!(m.data.contacts.is_empty());
            }
        }
    }

    #[test]
    fn realism_claim_requires_a_sweep_and_two_supported_palms() {
        let previous = crossing_mode(0., 22., false, true, false);
        let live = crossing_mode(0., 22., false, true, true);
        let before = &previous.data.contacts[0];
        let after = &live.data.contacts[0];
        assert_eq!(before.ball, after.ball);
        assert_eq!(before.fraction, after.fraction);
        assert_eq!((before.action, after.action), ("parry", "catch"));
        for (x, bump, expected) in [
            (0., false, Some("catch")),
            (0., true, Some("parry")),
            (0.12, false, Some("punch")),
            (0.36, false, None),
        ] {
            let m = crossing_mode(x, 14., bump, true, true);
            let hit = m.data.contacts.first();
            assert_eq!(hit.map(|c| c.action), expected);
            assert_eq!(m.held, expected == Some("catch"));
            assert_eq!(m.owner.is_some(), m.held);
            if bump {
                assert!(m.loose);
                assert_eq!(m.data.mechanics.full.unwrap().aerial_spills, 1);
            }
        }
    }

    #[test]
    fn a_keeper_who_fists_meets_the_same_ball_and_never_holds_it() {
        let [usual, fists] = [0, aerial::contest::FISTS].map(|bits| {
            let options = Options {
                composure: true,
                aerial_ai_red: Some(bits),
                ..Options::default()
            };
            crossing_with(0., 12., false, options)
        });
        assert!(usual.held && !fists.held && fists.owner.is_none());
        let [a, b] = [&usual, &fists].map(|m| &m.data.contacts[0]);
        assert_eq!((a.action, b.action), ("catch", "punch"));
        assert_eq!((a.ball, a.fraction), (b.ball, b.fraction));
    }

    #[test]
    fn two_palm_catch_and_one_fist_remain_swept_collisions() {
        let clean = crossing(0., 12., false, true);
        assert!(clean.held && clean.owner == Some(11));
        assert_eq!(clean.data.mechanics.full.unwrap().aerial_catches, 1);
        assert_eq!(clean.data.mechanics.claim_catches, [0, 1]);
        let fist = crossing(0.12, 12., false, true);
        assert!(!fist.held && fist.owner.is_none());
        assert_eq!(fist.data.contacts[0].action, "punch");
        assert_eq!(fist.data.mechanics.full.unwrap().aerial_punches, 1);
        assert_eq!(fist.data.mechanics.claim_punches, [0, 1]);
    }

    #[test]
    fn an_air_collision_can_force_a_spill_without_awarding_ownership() {
        let clean = crossing(0., 14., false, true);
        assert!(clean.held);
        let m = crossing(0., 14., true, true);
        assert_eq!(m.data.mechanics.aerial_impacts, [0, 1]);
        assert_eq!(m.data.contacts[0].action, "parry");
        assert!(!m.held && m.loose && m.owner.is_none());
        let stats = m.data.mechanics.full.unwrap();
        assert_eq!((stats.aerial_spills, stats.keeper_spills), (1, 1));
    }

    #[test]
    fn a_missed_claim_cannot_attract_the_cross() {
        let m = crossing(0.36, 12., false, true);
        assert!(m.data.contacts.is_empty() && !m.held && m.owner.is_none());
        assert_eq!(m.data.saves, [0, 0]);
    }

    #[test]
    fn disabling_contact_mode_keeps_the_previous_one_glove_result() {
        let m = crossing(0.12, 12., false, false);
        assert_eq!(m.data.contacts[0].action, "catch");
        assert_eq!(m.data.mechanics.full.unwrap().aerial_catches, 0);
    }

    #[test]
    fn high_ball_grid_records_each_sweep_once_and_only_holds_catches() {
        let mut counts = [0u32; 6];
        let mut peak = 0.0_f32;
        for x in [
            -0.37, -0.32, -0.23, -0.12, -0.04, -0.01, 0., 0.01, 0.04, 0.12, 0.23, 0.32, 0.37,
        ] {
            for speed in [12., 16., 21., 26., 30.] {
                for bump in [false, true] {
                    let m = crossing(x, speed, bump, true);
                    let stats = m.data.mechanics.full.as_ref().unwrap();
                    if let Some(c) = m.data.contacts.first() {
                        assert_eq!(m.data.contacts.len(), 1);
                        let gap = V::from_array(c.ball).distance(V::from_array(c.center));
                        peak = peak.max((gap - SEPARATION).abs());
                        assert!(V::from_array(c.after).length() <= 30.0001);
                        assert_eq!(m.held, c.action == "catch");
                        assert_eq!(m.owner.is_some(), m.held);
                        assert_eq!(m.loose, !m.held);
                        assert_eq!(m.box_play.is_some(), !m.held);
                        assert_eq!(stats.aerial_catches, u32::from(m.held));
                        assert_eq!(stats.aerial_punches, u32::from(c.action == "punch"));
                        counts[0] += stats.aerial_catches;
                        counts[1] += stats.aerial_punches;
                        counts[2] += stats.aerial_spills;
                        counts[3] += stats.keeper_tips;
                        counts[4] += u32::from(c.action == "parry")
                            - stats.aerial_spills
                            - stats.keeper_tips;
                    } else {
                        assert!(!m.held && m.owner.is_none());
                        counts[5] += 1;
                    }
                }
            }
        }
        println!(
            "HIGH BALL GRID [catch,fist,spill,tip,parry,miss]={counts:?} max_gap_error_m={peak}"
        );
        assert_eq!(counts.iter().sum::<u32>(), 130);
        assert!([0, 1, 2, 3, 5].into_iter().all(|i| counts[i] > 0));
    }
}
