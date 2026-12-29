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
    let force = 11.5 * support * r.balance * fit;
    let room = (5.8 * fit - r.vel.x * side).max(0.);
    side * (force * DT).min(shortage / eta).min(room)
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
}
