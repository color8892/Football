//! Grounded shoulder challenges. Bracing against a challenge requires a
//! planted foot and orientation toward the protected side of the ball.
use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Stance {
    face: V,
    cover: V,
    plant: f32,
    slow: f32,
}

impl Stance {
    pub(super) fn new(r: &Runner, carrier: bool, ball: V) -> Self {
        let to_ball = flat(ball - r.pos);
        let cover = if carrier && ball.y < 0.5 && to_ball.length_squared() < 0.90 * 0.90 {
            to_ball.normalize_or_zero()
        } else {
            V::ZERO
        };
        let load = r.toes.map(|p| (1. - (p.y - FLOOR) / 0.075).clamp(0., 1.));
        Self {
            face: r.face,
            cover,
            plant: (load[0] + load[1]) * 0.5 * r.balance,
            slow: (1. - r.vel.length() / 1.2).clamp(0., 1.),
        }
    }

    // dir points toward the other body. A shoulder can take a lateral
    // challenge even without the ball. A back turned to play can shield
    // only when the ball actually lies on the far side.
    fn support(self, dir: V) -> f32 {
        let lateral = side(self.face).dot(dir).abs();
        let rear = (-self.face.dot(dir)).max(0.);
        let protected = (-self.cover.dot(dir)).max(0.);
        self.plant * (0.16 + 0.36 * lateral + protected * (0.28 + 0.51 * rear)).min(1.)
    }

    // An unsupported or extended arm folds away. A planted, bent arm
    // transfers more lateral resistance but cannot act like a rigid pole.
    fn surface(self, part: Capsule, points: &[V; 16], dir: V) -> (f32, f32) {
        let brace = self.support(dir);
        match (part.0, part.1) {
            (4, 7) => (0.32 + 0.22 * brace, 10.),
            (4, 5) | (7, 8) | (5, 6) | (8, 9) => {
                let k = if part.0 <= 5 { 4 } else { 7 };
                let span = points[k + 2].distance(points[k]);
                let bent = ((0.58 - span) / 0.16).clamp(0., 1.);
                let upper = part.0 == k;
                let limit = if upper { 4.8 } else { 2.4 };
                (0.22 + 0.23 * brace * bent, limit + 3. * brace * bent)
            }
            _ => (0.30 + 0.14 * brace, 10.),
        }
    }
}

// Solve the two runner cylinders once. In the normal direction an inelastic
// collision produces the mass-weighted common velocity. A planted runner on
// the receiving side can bleed off some of this velocity through the grass.
// This only brakes; it can never reverse motion or consume more impulse
// than that delivered by the challenge.
pub(in super::super) fn ground_duel(
    [(i, a), (j, b)]: [(usize, &mut Runner); 2],
    owner: Option<usize>,
    ball: V,
) -> bool {
    let delta = b.pos - a.pos;
    let overlap = duel::WIDTH - delta.length();
    if overlap <= 0. {
        return false;
    }
    let n = delta.normalize_or(V::X);
    let sa = Stance::new(a, owner == Some(i), ball).support(n);
    let sb = Stance::new(b, owner == Some(j), ball).support(-n);
    let (ma, mb) = (active::mass(i), active::mass(j));
    let wa = ma * (1. + sa);
    let wb = mb * (1. + sb);
    a.pos -= n * (overlap * wb / (wa + wb));
    b.pos += n * (overlap * wa / (wa + wb));
    let relative = b.vel - a.vel;
    let closing = -relative.dot(n);
    if closing > 0. {
        let mu = 0.11 + 0.16 * sa.max(sb);
        let inv = 1. / ma + 1. / mb;
        let transfer = impulse(relative, n, 0., inv, mu, f32::MAX);
        a.vel -= transfer / ma;
        b.vel += transfer / mb;
        let common = a.vel.dot(n);
        let load = if common > 0. { mb * sb } else { ma * sa };
        let brake = (load * 9.81 * DT).min(closing / inv) / (ma + mb);
        let reaction = n * common.clamp(-brake, brake);
        a.vel -= reaction;
        b.vel -= reaction;
    }
    true
}

pub(super) fn resistance(a: Site, b: Site, frames: &[Frame], normal: V) -> (f32, f32) {
    let left = &frames[a.player];
    let right = &frames[b.player];
    let (mu_a, cap_a) = left.stance.surface(a.part, &left.points, normal);
    let (mu_b, cap_b) = right.stance.surface(b.part, &right.points, -normal);
    ((mu_a + mu_b) * 0.5, cap_a.min(cap_b))
}

// Residual overlap after the runner solver. A pair can have dozens of
// overlapping capsules, so keep only the deepest outward correction per
// pair. Limit the sum across the whole crowd, independently of velocity.
pub(super) fn overlap(a: &Frame, b: &Frame, delta: V, depth: f32) -> V {
    let excess = (depth - 0.006) * a.stance.slow.min(b.stance.slow);
    if excess <= 0. {
        return V::ZERO;
    }
    let out = flat(b.points[0] - a.points[0]).normalize_or(V::X);
    let along = delta.normalize_or(out).dot(out);
    out * (excess * along.max(0.))
}

pub(super) fn project(a: &mut Frame, b: &mut Frame, separation: V) {
    let correction = (separation * (0.32 / (a.inv_mass + b.inv_mass)))
        .clamp_length_max((a.room / a.inv_mass).min(b.room / b.inv_mass));
    let da = correction * a.inv_mass;
    let db = correction * b.inv_mass;
    a.shift -= da;
    b.shift += db;
    a.room = (a.room - da.length()).max(0.);
    b.room = (b.room - db.length()).max(0.);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn challenge() -> (Runner, Runner) {
        let a = Runner::new(V::ZERO, -V::X, 0);
        let mut b = Runner::new(V::X * 0.51, -V::X, 0);
        b.vel = -V::X * 2.;
        (a, b)
    }

    #[test]
    fn rear_shield_requires_the_ball_on_the_protected_side() {
        let displaced = |owner, ball| {
            let (mut a, mut b) = challenge();
            assert!(ground_duel([(1, &mut a), (8, &mut b)], owner, ball));
            assert!((b.pos.distance(a.pos) - duel::WIDTH).abs() < 1e-6);
            (-a.pos.x, -a.vel.x)
        };
        let bare = displaced(None, -V::X * 0.36);
        let covered = displaced(Some(1), -V::X * 0.36);
        assert!(covered.0 < bare.0 && covered.1 < bare.1);
        assert_eq!(bare, displaced(Some(1), V::X * 0.36));
        assert_eq!(bare, displaced(Some(1), -V::X * 1.6));
        assert_eq!(bare, displaced(Some(1), -V::X * 0.36 + UP));
    }

    #[test]
    fn lateral_shoulder_load_depends_on_foot_support_and_balance() {
        let (mut r, _) = challenge();
        let support = |r: &Runner, dir| Stance::new(r, false, V::ZERO).support(dir);
        let lateral = support(&r, V::Z);
        assert!(lateral > support(&r, V::X));
        r.toes[1].y += 0.2;
        assert_eq!(support(&r, V::Z), lateral * 0.5);
        r.balance = 0.5;
        assert_eq!(support(&r, V::Z), lateral * 0.25);
        r.toes[0].y += 0.2;
        assert_eq!(support(&r, V::Z), 0.);
    }

    #[test]
    fn exchanging_runner_order_preserves_ground_challenge() {
        let (mut a, mut b) = challenge();
        a.vel = V::Z * 1.1;
        let (mut c, mut d) = (a, b);
        let ball = -V::X * 0.42;
        ground_duel([(1, &mut a), (8, &mut b)], Some(1), ball);
        ground_duel([(8, &mut d), (1, &mut c)], Some(1), ball);
        for (x, y) in [(a, c), (b, d)] {
            assert!(x.pos.distance(y.pos) < 1e-6 && x.vel.distance(y.vel) < 1e-6);
        }
        assert!(b.vel.z > 0. && a.vel.z < 1.1);
    }

    #[test]
    fn crowded_ground_contact_only_dissipates_energy() {
        let energy = |a: Runner, b: Runner| {
            active::mass(1) * a.vel.length_squared() + active::mass(8) * b.vel.length_squared()
        };
        for vx in [-8., -1., 0., 2., 7.] {
            for vz in [-5., 0., 4.] {
                let (mut a, mut b) = challenge();
                a.vel = V::X * vx + V::Z * vz;
                let before = energy(a, b);
                let original = (a.vel, b.vel);
                ground_duel([(1, &mut a), (8, &mut b)], Some(1), -V::X * 0.32);
                assert!(energy(a, b) <= before + 1e-4);
                if vx <= -2. {
                    assert_eq!(original, (a.vel, b.vel));
                } else {
                    assert!((a.vel.x - b.vel.x).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn no_support_implies_no_external_momentum() {
        let (mut a, mut b) = challenge();
        for r in [&mut a, &mut b] {
            for p in &mut r.toes {
                p.y += 0.2;
            }
        }
        let total = |a: Runner, b: Runner| a.vel * active::mass(1) + b.vel * active::mass(8);
        let before = total(a, b);
        ground_duel([(1, &mut a), (8, &mut b)], Some(1), -V::X * 0.36);
        assert!(total(a, b).distance(before) < 1e-4);
    }

    #[test]
    fn bent_forearm_can_brace_but_never_hits_like_a_shoulder() {
        let (a, _) = challenge();
        let stance = Stance::new(&a, true, -V::X * 0.4);
        let mut points = [V::ZERO; 16];
        points[6] = V::X * 0.39;
        let bent = stance.surface(PARTS[6], &points, V::X);
        let upper = stance.surface(PARTS[5], &points, V::X);
        let shoulder = stance.surface(PARTS[3], &points, V::X);
        points[6] = V::X * 0.58;
        let straight = stance.surface(PARTS[6], &points, V::X);
        assert!(straight.0 < bent.0 && straight.1 < bent.1);
        assert!(bent.1 < upper.1 && upper.1 < shoulder.1);
    }

    #[test]
    fn crowded_projection_respects_shared_budget_and_centroid() {
        let frame = |id| Frame {
            inv_mass: 1. / active::mass(id),
            room: 0.24 * DT,
            ..Default::default()
        };
        let (mut a, mut b, mut c) = (frame(1), frame(8), frame(9));
        project(&mut a, &mut b, V::X * 0.14);
        project(&mut a, &mut c, V::Z * 0.14);
        assert!(a.shift.length() > 0.);
        let mut weighted = V::ZERO;
        for f in [a, b, c] {
            assert!(f.shift.length() <= 0.24 * DT + 1e-7);
            weighted += f.shift / f.inv_mass;
        }
        assert!(weighted.length() < 1e-6);
    }

    fn pile(realistic: bool, air: bool) -> Match {
        let mut m = Match::new(Options {
            full_physics: true,
            realistic_physics: realistic,
            ..Default::default()
        });
        m.tick = 40;
        for i in [1, 8] {
            if air {
                m.jump[i] = Some(6);
            }
            m.players[i] = Runner::new(if i == 1 { V::ZERO } else { V::X * 0.18 }, F, 0);
            let rig = m.target_pose(i);
            m.skeletons[i].step(&rig, active::mass(i), 1., air, false);
        }
        m
    }

    #[test]
    fn resting_pile_separates_without_kick_or_skeleton_lag() {
        let mut m = pile(true, false);
        let old = m.skeletons[1].points();
        m.resolve_limbs();
        assert!(m.players[8].pos.distance(m.players[1].pos) > 0.18);
        assert_eq!(m.players[1].vel, V::ZERO);
        assert_eq!(m.players[8].vel, V::ZERO);
        assert_eq!(m.data.mechanics.full.unwrap().limb_contacts, 0);
        for (p, q) in old.into_iter().zip(m.skeletons[1].points()) {
            assert!((q - p).distance(m.players[1].pos) < 1e-6);
        }
    }

    #[test]
    fn no_projection_in_flight_or_previous_mode() {
        for (realistic, air) in [(true, true), (false, false)] {
            let mut m = pile(realistic, air);
            m.resolve_limbs();
            assert_eq!(m.players[1].pos, V::ZERO);
            assert_eq!(m.players[8].pos, V::X * 0.18);
        }
    }
}
