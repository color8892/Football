//! A supporting leg transfers momentum through the planted ankle. Near
//! the ball both feet are deliberately free of the gait anchors, so use
//! measured boot positions even when neither anchor is pinned.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Footprint {
    tick: u32,
    toe: V,
    slip: f32,
}

impl Feet {
    pub(super) fn record_support(&mut self, r: Runner, drive: &active::Drive, tick: u32) {
        for (j, previous) in self.footprints.iter_mut().enumerate() {
            let toe = r.toes[j] + drive.foot_offset(j);
            if r.cooldown > 0. && j == r.active {
                *previous = None;
            } else if toe.y <= CONTACT {
                *previous = Some(Footprint {
                    tick,
                    toe,
                    slip: self.slide.length(),
                });
            }
        }
    }

    pub(super) fn quality(
        &self,
        r: Runner,
        way: V,
        toe: V,
        previous: Option<Footprint>,
        body: &articulation::Skeleton,
        tick: u32,
    ) -> f32 {
        // A lifted heel can still transmit some load. An unloaded leg can
        // only carry momentum from the same leg's last push for up to 100 ms.
        // Never add both contributions or move the plant with the player.
        let direct = 1. - smooth((toe.y - CONTACT) / 0.045);
        let mut load = direct;
        let mut base = toe;
        let mut slip = self.slide.length();
        if let Some(p) = previous {
            let age = tick.saturating_sub(p.tick) as f32 * DT;
            let retained = 0.88 * (1. - smooth(age / 0.10));
            if retained > load {
                load = retained;
                base = p.toe;
                slip = p.slip;
            }
        }
        if load <= 0. {
            return 0.;
        }
        let dir = flat(way).normalize_or(r.face);
        let (com, sway, height) = centre(body);
        let ankle = flat(base - r.pos) - r.face * 0.11;
        let drift = com + sway * (height / G).sqrt() - ankle;
        let miss = (drift.length() - 0.17).max(0.);
        let leverage = 1. - smooth(miss / 0.44);
        // A cut or backward strike spends some traction arresting the run.
        // The forward component helps through the ball. Turning on the spot
        // has no run-up penalty, including side-foot passes and set plays.
        let across = r.vel.dot(side(dir)).abs();
        let against = (-r.vel.dot(dir)).max(0.);
        let redirect = (0.025 * across + 0.04 * against).min(0.35);
        let grip = 1. - 0.42 * (slip / 0.65).min(1.);
        // The striking ankle applies the runner's balance separately.
        let reserve = 1. - 0.20 * (self.landing / 3.2).min(1.);
        (load * leverage * grip * reserve * (1. - redirect)).clamp(0., 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Match {
        let mut m = Match::new(Options {
            contact_physics: true,
            ..Default::default()
        });
        m.sight.0 = F * 0.30 + UP * R;
        m.players[2] = Runner::new(V::ZERO, F, 0);
        m
    }

    #[test]
    fn neutral_stance_keeps_full_transfer_even_for_a_cross() {
        let mut m = setup();
        m.plant();
        m.advance_skeletons();
        // Gait anchors release when close to the ball. This must not be
        // confused with either foot losing contact.
        assert_eq!(m.feet[2].anchors, [None; 2]);
        for angle in [-1.57, -0.5, 0., 0.5, 1.57] {
            let d = Rotation::from_rotation_y(angle) * F;
            for kick in [0, 1] {
                assert!(m.plant_quality_for(2, d, kick) > 0.98);
            }
        }
    }

    #[test]
    fn same_ankle_sweep_loses_ball_speed_when_support_is_removed() {
        let mut m = setup();
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        world.bodies[id].set_linvel(V::ZERO, true);
        world.bodies[id].set_angvel(V::ZERO, true);
        let hit = ankle::Sweep {
            foot: 0,
            normal: F,
            velocity: F * 8.,
        };
        let impulse = |m: &Match| {
            m.strike_ankle(2, hit, &world.bodies[id], F * 20., V::ZERO)
                .0
                .dot(F)
                / MASS
        };
        let planted = impulse(&m);
        m.players[2].toes[1].y += 0.15;
        let lifted = impulse(&m);
        println!(
            "A117 identical swing, forward delta-v planted={planted:.3} lifted={lifted:.3} m/s"
        );
        assert!(planted > lifted && lifted > 0.);
    }

    #[test]
    fn swept_boot_overrides_the_planned_foot() {
        let mut m = setup();
        m.players[2].toes[1].y += 0.16;
        assert_eq!(m.plant_quality(2, F), 0.);
        assert_eq!(m.plant_quality_for(2, F, 1), 1.);
        m.players[2].active = 1;
        assert_eq!(m.plant_quality(2, F), 1.);
    }

    #[test]
    fn residual_push_decays_and_cannot_be_transferred_between_legs() {
        let mut m = setup();
        m.players[2].toes[0].y += 0.11;
        m.plant();
        m.players[2].toes[1].y += 0.11;
        let mut last = 1.;
        for tick in 1..=12 {
            m.tick = tick;
            m.plant();
            let quality = m.plant_quality(2, F);
            assert!(quality < last);
            assert_eq!(m.plant_quality_for(2, F, 1), 0.);
            last = quality;
        }
        assert_eq!(last, 0.);
    }

    #[test]
    fn airborne_and_restart_cancel_the_last_push() {
        let mut m = setup();
        m.plant();
        m.jump[2] = Some(0);
        m.tick = 1;
        assert_eq!(m.plant_quality(2, F), 0.);
        m.jump[2] = None;
        m.players[2].toes[1].y += 0.11;
        assert!(m.plant_quality(2, F) > 0.);
        m.reset_full();
        assert_eq!(m.plant_quality(2, F), 0.);
    }

    #[test]
    fn sliding_spends_grip_even_while_the_toe_is_low() {
        let mut m = setup();
        let firm = m.plant_quality(2, F);
        m.feet[2].slide = V::X * 0.4;
        let skid = m.plant_quality(2, F);
        m.plant();
        m.feet[2].slide = V::ZERO;
        m.players[2].toes[1].y += 0.08;
        m.tick += 1;
        assert!(m.plant_quality(2, F) < skid && skid < firm);
        assert!(skid > 0.5);
    }

    #[test]
    fn landing_and_follow_through_both_reduce_usable_load() {
        let mut m = setup();
        m.feet[2].landing = 3.0;
        let landing = m.plant_quality(2, F);
        assert!((0.7..0.9).contains(&landing));
        m.players[2].cooldown = 0.14;
        assert_eq!(m.plant_quality_for(2, F, 1), 0.);
        assert_eq!(m.plant_quality_for(2, F, 0), landing);
    }

    #[test]
    fn moving_trunk_away_from_the_plant_costs_more_than_a_settled_pose() {
        let mut m = setup();
        let mut rig = m.target_pose(2);
        m.skeletons[2].step(&rig, 75., 1., false, false);
        let set = m.plant_quality(2, F);
        rig.points[1] += side(F) * 0.055;
        m.skeletons[2].step(&rig, 75., 1., false, false);
        assert!(m.plant_quality(2, F) < set - 0.1);
    }

    #[test]
    fn output_direction_controls_redirect_cost_independent_of_ball_speed() {
        let mut m = setup();
        m.players[2].vel = F * 6.;
        let [straight, across, reverse] = [F, side(F), -F].map(|d| m.plant_quality(2, d));
        println!(
            "A117 6 m/s transfer forward={straight:.3} lateral={across:.3} reverse={reverse:.3}"
        );
        assert!(straight > across && across > reverse && reverse > 0.);
        assert_eq!(across, m.plant_quality(2, side(F) * 20. + UP * 4.));
    }

    #[test]
    fn measured_running_support_is_finite_and_phase_dependent() {
        let mut m = setup();
        let mut low = 1_f32;
        let mut high = 0_f32;
        let mut sum = 0.;
        for tick in 0..240 {
            m.tick = tick;
            let r = &mut m.players[2];
            r.vel = F * 5.;
            r.steer(r.vel, 0.);
            r.run_feet(true);
            m.sight.0 = r.pos + F * 0.3 + UP * R;
            m.plant();
            m.advance_skeletons();
            let q = m.plant_quality(2, F);
            assert!((0.0..=1.).contains(&q));
            low = low.min(q);
            high = high.max(q);
            sum += q;
        }
        println!(
            "A117 at 5 m/s sampled 240 ticks min={low:.3} mean={:.3} max={high:.3}",
            sum / 240.
        );
        assert!(low < 0.4 && high > 0.9);
    }

    #[test]
    fn older_modes_ignore_plant_modulation() {
        for calibrated in [false, true] {
            let mut m = Match::new(Options {
                calibrated,
                ..Default::default()
            });
            m.players[2].toes[1].y += 0.15;
            assert_eq!(m.plant_quality(2, -F), 1.);
        }
    }
}
