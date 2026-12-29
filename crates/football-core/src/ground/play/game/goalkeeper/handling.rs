//! Goalkeeper-specific loading and handling in realistic mode.
//! The swept hand colliders in touch.rs remain the only way to win a save.
use super::*;

/// While loading the far leg, the centre of mass continues moving until
/// horizontal ground force can brake it. Do not read the outgoing header yet.
pub(super) fn set_position(r: Runner, delay: f32) -> V {
    let brake = 10.5 * (0.45 + 0.55 * r.balance);
    let t = delay.min(r.vel.length() / brake);
    r.pos + r.vel * t - r.vel.normalize_or_zero() * (0.5 * brake * t * t)
}

/// One short push, in addition to ordinary steering, during the first
/// 150 ms of the reaction. Returns the extra change in lateral velocity.
/// No teleportation of the root or hand. A late dive can still miss.
pub(in super::super) fn push(r: Runner, target: V, eta: f32, fit: f32, age: u32) -> f32 {
    if age >= 18 || !(DT..0.55).contains(&eta) {
        return 0.;
    }
    loaded_push(r, target, eta, fit, 11.5)
}

/// Low shots leave less time for a step before the trunk goes down. A
/// planted foot builds force then unloads over a single 200 ms stance.
pub(in super::super) fn save_push(r: Runner, target: V, eta: f32, fit: f32, age: u32) -> f32 {
    if target.y >= 1.45 {
        return push(r, target, eta, fit, age);
    }
    if age >= 24 || !(DT..0.55).contains(&eta) {
        return 0.;
    }
    let phase = (age as f32 + 0.5) / 24.;
    let load = (phase * 5.).min(1.).min((1. - phase) * 4.);
    let low = (1. - target.y / 1.45).clamp(0., 1.);
    loaded_push(r, target, eta, fit, (12. + 4. * low) * load)
}

/// Use the existing speed- and arm-limited diving pose for a low free
/// shot. Only commit after the ball enters the final approach and can
/// still be met in front of the keeper. This does not award a touch.
pub(in super::super) fn low_dive(r: Runner, p: V, v: V, dir: V, target: V) -> bool {
    let closing = -v.dot(dir);
    if closing < 4. || target.y > 0.50 {
        return false;
    }
    let eta = ((p - r.pos).dot(dir) - 0.44) / closing;
    if !(-0.06..=0.38).contains(&eta) || (p - r.pos).dot(dir) <= 0. {
        return false;
    }
    let t = eta.max(0.);
    let gap = (target.x - r.pos.x - r.vel.x * t).abs();
    // Side lean, shoulder and arm, plus travel during ground contact.
    gap <= 1.20 + 0.5 * 14. * r.balance * t * t
}

fn loaded_push(r: Runner, target: V, eta: f32, fit: f32, acceleration: f32) -> f32 {
    let gap = target.x - r.pos.x;
    // The upper palm cannot simultaneously cover maximum height and width.
    let height = ((target.y - 1.28) / 1.3).clamp(-1., 1.);
    let reach = 0.42 + 0.45 * (1. - height * height).sqrt();
    let side = gap.signum();
    let shortage = gap.abs() - reach - r.vel.x * side * eta;
    if shortage <= 0. || gap.abs() < 0.45 {
        return 0.;
    }
    // The far foot must be loaded to push the body across the goal.
    let support = r
        .toes
        .iter()
        .filter(|foot| foot.y <= FLOOR + 0.055)
        .map(|foot| ((r.pos.x - foot.x) * side / 0.15).clamp(0., 1.))
        .fold(0., f32::max);
    let force = acceleration * support * r.balance * fit;
    let room = (5.8 * fit - r.vel.x * side).max(0.);
    side * (force * DT).min(shortage / eta).min(room)
}

/// A set keeper can move both hands first on a close shot without
/// waiting for the whole body to brake. No anticipation before release.
pub(in super::super) fn reaction(r: Runner, p: V, v: V, dir: V) -> u32 {
    let old = 16 + (r.vel.length() * 3.) as u32;
    let forward = (p - r.pos).dot(dir);
    if p.y >= 1.45 || forward <= 0. || -v.dot(dir) < 5. || r.balance < 0.55 {
        return old;
    }
    let set = (r.balance - 0.55) / 0.45;
    let motion = (r.vel.length() * (3. - set)) as u32;
    16 - (2. * set) as u32 + motion
}

/// Getting hands back into position costs time proportional to the impulse
/// absorbed, lateral extension, and whether the keeper has gone to ground.
pub(in super::super) fn reset_time(r: Runner, p: V, delta: V, nominal: u32) -> u32 {
    let reach = ((p.x - r.pos.x).abs() / 1.2).min(1.);
    let down = ((0.85 - p.y) / 0.70).clamp(0., 1.);
    let load = (MASS * delta.length() / 12.).min(1.);
    let rest =
        0.50 * nominal as f32 + 11. * load + 13. * reach + 16. * down + 15. * (1. - r.balance);
    rest.round().clamp(22., 84.) as u32
}

pub(in super::super) struct Glove {
    pub incoming: V,
    pub hand: V,
    pub spin: V,
    pub normal: V,
    pub far_distance: f32,
    pub support: f32,
}

pub(in super::super) enum Handling {
    Catch,
    Punch,
    Fist(V),
    Tip(V),
    Spill(V),
    Parry(V),
}

impl Glove {
    /// Guide a firm save toward the near sideline. Outer-arm extension
    /// limits how far a wrist can turn back across the body. If the keeper
    /// is still recovering only passive contact is available.
    pub(in super::super) fn redirect(
        &self,
        can_hold: bool,
        punch: bool,
        offset: V,
        dir: V,
        x: f32,
        ready: bool,
    ) -> Handling {
        if !ready {
            return self.handle(false, false);
        }
        let wide = (x / 0.85).clamp(-1., 1.);
        let hand_side = (offset.x / 0.32).clamp(-1., 1.);
        let extended = ((offset.x.abs() - 0.40) / 0.65).clamp(0., 1.);
        let side = hand_side + (wide - hand_side) * wide.abs() * (1. - extended);
        self.parry_toward(can_hold, punch, side, dir)
    }

    /// Resolve a shot only after a swept glove hit. The existing grip
    /// calculation still decides catches, spills and fingertip deflections.
    /// A braced palm can yield and turn a parry away from the keeper's body.
    pub(in super::super) fn save(
        &self,
        can_hold: bool,
        punch: bool,
        offset: V,
        dir: V,
    ) -> Handling {
        self.parry_toward(can_hold, punch, (offset.x / 0.32).clamp(-1., 1.), dir)
    }

    fn parry_toward(&self, can_hold: bool, punch: bool, side: f32, dir: V) -> Handling {
        let contact = self.handle(can_hold, punch);
        if !matches!(contact, Handling::Parry(_)) || self.incoming.dot(dir) >= -2. {
            return contact;
        }
        let n = self.normal;
        let hand = self.hand.clamp_length_max(10.);
        let incident = self.incoming - hand;
        let closing = -incident.dot(n);
        let incidence = closing / incident.length().max(0.01);
        let backing = self.support.clamp(0., 1.);
        let purchase = ((incidence - 0.54) / 0.36).clamp(0., 1.) * backing;
        let two_hands = ((0.45 - self.far_distance) / 0.18).clamp(0., 1.);
        // Wrist compression removes normal rebound. A withdrawing hand
        // absorbs more, while an unsupported arm folds under a hard shot.
        let mass = 1.4 + backing * (2.6 + two_hands);
        let bounce = 0.22 + 0.10 * purchase;
        let impulse = |axis: V| {
            let relative = incident + self.spin.cross(-R * axis);
            header::contact_impulse(relative, axis, bounce, mass)
        };
        let passive = impulse(n);
        // The wrist can angle the pad by at most ~17 degrees. Limit the
        // extra impulse (N s) separately so faster shots cannot grant the
        // arm unlimited leverage. Central contact has no preferred side.
        let lateral = V::X - n * n.x;
        let pad = (n + lateral * (0.30 * side * purchase)).normalize_or(n);
        let turn = (impulse(pad) - passive).clamp_length_max(1.65 * purchase);
        let velocity = self.incoming + (passive + turn) / MASS;
        Handling::Parry(velocity.clamp_length_max(self.incoming.length() + hand.length() * 0.65))
    }

    /// Incidence and the support of the other palm at the *impact fraction*
    /// decide whether the hand can trap the shot. Finger edges have less
    /// effective mass and retain most of the incoming tangential speed.
    pub(in super::super) fn handle(&self, can_hold: bool, punch: bool) -> Handling {
        let n = self.normal;
        let hand = self.hand.clamp_length_max(10.);
        let incident = self.incoming - hand;
        let closing = (-incident.dot(n)).max(0.);
        let incidence = closing / incident.length().max(0.01);
        let slip = incident + self.spin.cross(-R * n) - n * incident.dot(n);
        let tip = incidence < 0.54;
        let grip = ((0.45 - self.far_distance) / 0.18).clamp(0., 1.);
        // Two palms can absorb a firmer impact; sliding and spin spend
        // part of their finite friction budget before the ball is secure.
        let capacity = (8. + 15. * grip) * (0.60 + 0.40 * self.support);
        let load = closing.hypot(1.4 * slip.length());
        if can_hold && !tip && grip > 0.12 && load <= capacity {
            return Handling::Catch;
        }
        if punch && !tip {
            return Handling::Punch;
        }
        let spill = can_hold && !tip;
        let (mass, restitution) = if tip {
            (0.50, 0.30)
        } else if spill {
            (2.6, 0.17)
        } else {
            (5.0, 0.41)
        };
        let rel = incident + self.spin.cross(-R * n);
        let impulse = header::contact_impulse(rel, n, restitution, mass);
        let v = (self.incoming + impulse / MASS)
            .clamp_length_max(self.incoming.length() + hand.length() * 0.65);
        if tip {
            Handling::Tip(v)
        } else if spill {
            Handling::Spill(v)
        } else {
            Handling::Parry(v)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn keeper() -> Runner {
        Runner::new(V::ZERO, V::Z, 0)
    }
    fn gloves() -> Glove {
        Glove {
            incoming: -V::Z * 15.,
            hand: V::ZERO,
            spin: V::ZERO,
            normal: V::Z,
            far_distance: 0.26,
            support: 1.,
        }
    }
    #[test]
    fn braking_stops_at_rest_without_reversing_the_keeper() {
        let mut r = keeper();
        assert_eq!(set_position(r, 0.2), V::ZERO);
        r.vel = V::X;
        assert!((set_position(r, 0.2).x - 1. / 21.).abs() < 1e-5);
        r.balance = 0.15;
        assert!(set_position(r, 0.2).x > 1. / 21.);
    }

    #[test]
    fn lateral_launch_needs_the_opposite_foot_on_the_turf() {
        let mut r = keeper();
        let target = V::X * 2. + UP;
        let speed = push(r, target, 0.3, 1., 0);
        assert!(speed > 0. && speed < 11.5 * DT);
        assert_eq!(push(r, -V::X * 2. + UP, 0.3, 1., 0), -speed);
        r.toes[1].y += 0.2;
        assert_eq!(push(r, target, 0.3, 1., 0), 0.);
        assert_eq!(push(r, -V::X * 2. + UP, 0.3, 1., 0), -speed);
    }

    #[test]
    fn only_a_loaded_keeper_with_a_reach_deficit_can_push() {
        let mut r = keeper();
        let target = V::X * 1.25 + UP;
        let speed = push(r, target, 0.3, 1., 0);
        assert!(push(r, target, 0.3, 0.65, 0) < speed);
        assert_eq!(push(r, target, 0.3, 1., 18), 0.);
        assert_eq!(push(r, target, 0., 1., 0), 0.);
        r.vel.x = 2.;
        assert_eq!(push(r, target, 0.3, 1., 0), 0.);
    }

    #[test]
    fn a_high_shot_needs_more_lateral_movement_than_a_chest_high_one() {
        let r = keeper();
        let x = V::X * 0.78;
        assert_eq!(push(r, x + UP * 1.28, 0.2, 1., 0), 0.);
        assert!(push(r, x + UP * 2.4, 0.2, 1., 0) > 0.);
    }

    #[test]
    fn spin_can_disrupt_a_two_handed_catch() {
        let mut g = gloves();
        g.incoming.z = -20.;
        assert!(matches!(g.handle(true, false), Handling::Catch));
        g.spin = UP * 90.;
        assert!(matches!(g.handle(true, false), Handling::Spill(_)));
    }

    #[test]
    fn a_far_second_palm_makes_a_clean_hold_impossible() {
        let mut g = gloves();
        g.far_distance = 0.48;
        let Handling::Spill(v) = g.handle(true, false) else {
            panic!("missing spill")
        };
        assert!(v.length() < 1.);
        assert!(matches!(g.handle(false, true), Handling::Punch));
    }

    #[test]
    fn a_grazing_touch_cannot_become_a_full_fist_clearance() {
        let mut g = gloves();
        g.normal = V::new(0.91, 0., 0.414).normalize();
        let Handling::Tip(v) = g.handle(false, true) else {
            panic!("missing tip")
        };
        assert!(v.z < -10. && v.x > 0. && v.length() <= 15.);
        g.normal.x *= -1.;
        let Handling::Tip(left) = g.handle(true, false) else {
            panic!("missing tip")
        };
        assert_eq!(left.x, -v.x);
    }

    #[test]
    fn a_retreating_palm_absorbs_more_than_a_forward_parry() {
        let mut g = gloves();
        let Handling::Parry(still) = g.handle(false, false) else {
            panic!()
        };
        g.hand.z = -2.;
        let Handling::Parry(soft) = g.handle(false, false) else {
            panic!()
        };
        assert!(still.z > soft.z && soft.z > 0.);
    }

    #[test]
    fn low_push_builds_and_unloads_once_and_requires_the_far_foot() {
        let mut r = keeper();
        let target = V::X * 2. + UP * 0.17;
        let peak = save_push(r, target, 0.3, 1., 9);
        assert!(peak > push(r, target, 0.3, 1., 9));
        assert!(save_push(r, target, 0.3, 1., 0) < peak);
        assert!(save_push(r, target, 0.3, 1., 23) < peak);
        assert_eq!(save_push(r, target, 0.3, 1., 24), 0.);
        assert!(save_push(r, target, 0.3, 0.5, 9) < peak);
        r.toes[1].y += 0.2;
        assert_eq!(save_push(r, target, 0.3, 1., 9), 0.);
        assert_eq!(save_push(r, -V::X * 2. + UP * 0.17, 0.3, 1., 9), -peak);
    }

    #[test]
    fn dive_needs_a_low_reachable_inbound_trajectory() {
        let r = keeper();
        for d in [V::Z, -V::Z] {
            let target = d * 0.44 + UP * 0.17;
            let p = target + d * 4.;
            let v = -d * 20.;
            assert!(low_dive(r, p, v, d, target));
            assert!(!low_dive(r, p, -v, d, target));
            assert!(!low_dive(r, p, v, d, target + UP));
            assert!(!low_dive(r, p, v, d, target + V::X * 3.));
            assert!(!low_dive(r, p + d * 6., v, d, target));
            assert!(!low_dive(r, -p, v, d, target));
        }
    }

    fn parry(g: &Glove, x: f32) -> V {
        let Handling::Parry(v) = g.save(false, false, V::X * x, V::Z) else {
            panic!("expected a loose parry");
        };
        v
    }

    #[test]
    fn wrist_turn_is_mirrored_and_has_a_finite_impulse_budget() {
        let mut g = gloves();
        for speed in [9., 21., 39.] {
            g.incoming = -V::Z * speed;
            let straight = parry(&g, 0.);
            let right = parry(&g, 0.55);
            let left = parry(&g, -0.55);
            assert_eq!(left.x, -right.x);
            assert!(right.x > 0. && right.z > 0. && straight.x == 0.);
            assert!((right - straight).length() * MASS <= 1.65001);
            assert!(right.length() < speed);
        }
        g.support = 0.;
        assert_eq!(parry(&g, 0.55), parry(&g, 0.));
        assert!(parry(&g, 0.).z < 0.);
    }

    #[test]
    fn yielding_wrist_softens_rebound_without_upgrading_a_tip() {
        let mut g = gloves();
        let Handling::Parry(old) = g.handle(false, false) else {
            panic!()
        };
        let still = parry(&g, 0.);
        g.hand.z = -1.;
        assert!(parry(&g, 0.).z < still.z && still.z < old.z);
        assert!(matches!(
            g.save(true, false, V::ZERO, V::Z),
            Handling::Catch
        ));
        g.normal = V::new(0.91, 0., 0.414).normalize();
        let Handling::Tip(v) = g.save(true, false, V::X, V::Z) else {
            panic!()
        };
        assert!(v.z < -10.);
    }

    // Send a rolling shot through the real pose and contact loop. The
    // keeper stands still laterally here to isolate the timed hand reach.
    fn roller(enabled: bool, x: f32, steps: u32) -> Match {
        rolling_shot(enabled, false, x, steps)
    }

    fn rolling_shot(enabled: bool, composure: bool, x: f32, steps: u32) -> Match {
        let mut m = Match::new(Options {
            size: 11,
            realistic_physics: true,
            contact_physics: true,
            match_tuning: true,
            realism_pass: enabled,
            composure,
            ..Options::default()
        });
        m.last = 9;
        let d = m.field.dir(1);
        let root = -d * (m.field.z - 3.);
        m.players[11] = Runner::new(root, d, 0);
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        let v = -d * 18.;
        ball.set_linvel(v, true);
        for frame in 0..steps {
            m.tick = 120 + frame;
            let p = root + V::X * x + d * ((steps - frame) as f32 * DT * 18.) + UP * R;
            let old: Vec<_> = (0..22).map(|i| m.pose(i)).collect();
            m.reach(p, v);
            ball.set_translation(p + v * DT, true);
            assert!(m.contacts(ball, p, &old).is_none());
            if !m.data.contacts.is_empty() {
                break;
            }
        }
        m
    }

    #[test]
    fn early_dive_reaches_a_roller_only_on_a_real_swept_glove_hit() {
        for x in [-0.55, 0.55] {
            let m = roller(true, x, 48);
            assert_eq!(m.data.contacts.len(), 1);
            let hit = m.data.contacts[0];
            assert!(
                hit.part.ends_with("glove") && hit.action == "parry",
                "{hit:?}"
            );
            assert!(
                (V::from_array(hit.ball).distance(V::from_array(hit.center)) - R - 0.095).abs()
                    < 1e-4
            );
            assert!(hit.fraction > 0. && hit.fraction < 1.);
            assert!(!m.held && m.owner.is_none());
            // An upright brace can still graze this ball. Dropping
            // the shoulder brings the glove lower for firmer contact.
            let brace = roller(false, x, 48);
            let old = brace.data.contacts[0];
            assert!(
                old.part.ends_with("glove") && hit.center[1] < old.center[1],
                "{hit:?} vs {old:?}"
            );
            let dir = m.field.dir(1);
            let outgoing = V::from_array(hit.after).dot(dir);
            assert!(
                outgoing > V::from_array(old.after).dot(dir),
                "{hit:?} vs {old:?}"
            );
            let late = roller(true, x, 8);
            // At point blank range a boot may still graze the shot,
            // but the hands must not teleport down in eight ticks.
            assert!(late.data.contacts.iter().all(|h| h.part.ends_with("boot")));
            assert!(!late.held);
            assert!(roller(true, x * 5., 48).data.contacts.is_empty());
        }
    }

    #[test]
    fn only_a_set_keeper_gets_the_short_hand_reaction() {
        let mut r = keeper();
        let p = V::Z * 4. + UP * R;
        let shot = -V::Z * 17.;
        assert_eq!(reaction(r, p, shot, V::Z), 14);
        assert_eq!(reaction(r, p, -shot, V::Z), 16);
        assert_eq!(reaction(r, p + UP * 2., shot, V::Z), 16);
        r.vel = V::X * 3.;
        assert!(reaction(r, p, shot, V::Z) > 16);
        r.balance = 0.4;
        assert_eq!(reaction(r, p, shot, V::Z), 25);
    }

    #[test]
    fn redirect_favours_the_touchline_within_the_reach_of_the_wrist() {
        let g = gloves();
        for s in [-1., 1.] {
            let shot = |reach, ready| {
                let Handling::Parry(v) =
                    g.redirect(false, false, V::X * (-s * reach), V::Z, s * 2., ready)
                else {
                    panic!()
                };
                v
            };
            let close = shot(0.3, true);
            assert!(close.x * s > 0. && close.x.abs() * MASS < 1.66);
            assert!(shot(1.1, true).x * s < 0.);
            assert_eq!(shot(0.3, false).x, 0.);
            assert!(matches!(
                g.redirect(true, false, V::ZERO, V::Z, s, false),
                Handling::Parry(_)
            ));
        }
    }

    #[test]
    fn recovery_tracks_load_extension_and_floor_contact() {
        let r = keeper();
        let central = reset_time(r, UP, V::Z * 9., 55);
        let hard = reset_time(r, UP, V::Z * 27., 55);
        let dive = reset_time(r, V::X + UP * R, V::Z * 27., 55);
        assert!(central < hard && hard < 55 && dive > 55);
    }

    #[test]
    fn real_glove_rebound_locks_out_a_second_reach_until_the_body_resets() {
        let m = rolling_shot(true, true, 0.55, 48);
        let hit = m.data.contacts[0];
        assert_eq!(hit.action, "parry");
        assert!(hit.part.ends_with("glove"));
        assert!(!m.held && m.owner.is_none());
        let delta = V::from_array(hit.before) - V::from_array(hit.after);
        let reset = reset_time(m.players[11], V::from_array(hit.ball), delta, 55);
        assert_eq!(m.keepers[1].recover, m.tick + reset);
        assert!(rolling_shot(true, true, 2.75, 48).data.contacts.is_empty());
    }
}
