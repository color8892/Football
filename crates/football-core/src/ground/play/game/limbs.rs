//! Secondary contacts on the live articulated bodies. The runner solver has
//! already handled the central cylinders. Work at the actual points on the
//! limbs, with a shared impulse budget in crowded penalty areas.
use super::*;
use articulation::Skeleton;

mod pressure;
pub(super) use pressure::ground_duel;

#[derive(Clone, Default)]
pub(super) struct State {
    // Reuse storage, not contact history. No warm start through a restart.
    frames: Vec<Frame>,
}

#[derive(Clone, Default)]
struct Frame {
    points: [V; 16],
    min: V,
    max: V,
    air: bool,
    shield: bool,
    inv_mass: f32,
    dv: V,
    budget: f32,
    strongest: f32,
    other: usize,
    realistic: bool,
    stance: pressure::Stance,
    shift: V,
    room: f32,
    deepest: V,
}

impl Frame {
    fn note_hit(&mut self, other: usize, dv: V) {
        if self.air && dv.length_squared() > self.strongest {
            self.strongest = dv.length_squared();
            self.other = other;
        }
    }
}

#[derive(Clone, Copy)]
struct Capsule(usize, usize, f32);

// Torso, neck, head, shoulders, pelvis, arms, thighs, shins and boots.
// The head/boot capsules have zero-length axes, hence are spheres.
const PARTS: [Capsule; 15] = [
    Capsule(0, 1, 0.155),
    Capsule(1, 2, 0.084),
    Capsule(3, 3, 0.115),
    Capsule(4, 7, 0.080),
    Capsule(10, 13, 0.092),
    Capsule(4, 5, 0.052),
    Capsule(5, 6, 0.046),
    Capsule(7, 8, 0.052),
    Capsule(8, 9, 0.046),
    Capsule(10, 11, 0.073),
    Capsule(11, 12, 0.055),
    Capsule(12, 12, 0.075),
    Capsule(13, 14, 0.073),
    Capsule(14, 15, 0.055),
    Capsule(15, 15, 0.075),
];

// Exclude anatomical neighbours. E.g. an upper arm is attached to the
// shoulder, but the free forearm can strike the ribs, head or either thigh.
const SELF_PAIRS: [(usize, usize); 17] = [
    (6, 0),
    (6, 2),
    (6, 9),
    (6, 12),
    (8, 0),
    (8, 2),
    (8, 9),
    (8, 12),
    (6, 8),
    (9, 12),
    (9, 13),
    (10, 12),
    (10, 13),
    (11, 14),
    (11, 13),
    (10, 14),
    (5, 7),
];

// Closest points on two finite segments, including spheres and parallel
// limbs. If t hits an endpoint, project that endpoint back onto segment A.
fn closest(a: V, d: V, b: V, e: V) -> (f32, f32) {
    let r = a - b;
    let aa = d.length_squared();
    let bb = e.length_squared();
    let ab = d.dot(e);
    let ad = d.dot(r);
    let be = e.dot(r);
    let determinant = aa * bb - ab * ab;
    let mut s = if determinant > 1e-7 * aa * bb {
        ((ab * be - bb * ad) / determinant).clamp(0., 1.)
    } else {
        0.
    };
    let t = ((be + ab * s) / bb.max(1e-10)).clamp(0., 1.);
    if t == 0. || t == 1. {
        s = ((ab * t - ad) / aa.max(1e-10)).clamp(0., 1.);
    }
    (s, t)
}

#[derive(Clone, Copy)]
struct Site {
    player: usize,
    part: Capsule,
    t: f32,
}

impl Site {
    fn motion(self, bodies: &[Skeleton], frames: &[Frame]) -> (V, f32) {
        let Capsule(a, b, _) = self.part;
        let body = &bodies[self.player];
        let velocity = body.velocity(a).lerp(body.velocity(b), self.t) + frames[self.player].dv;
        // The two ends share part of their kinematic chain. Convexly
        // interpolating the inverse masses bounds the coupled response.
        let inv = (1. - self.t) * body.inverse_mass(a) + self.t * body.inverse_mass(b);
        (velocity, inv)
    }

    fn apply(self, bodies: &mut [Skeleton], frames: &mut [Frame], impulse: V, internal: bool) {
        let Capsule(a, b, _) = self.part;
        let body = &mut bodies[self.player];
        body.impulse(a, impulse * (1. - self.t));
        body.impulse(b, impulse * self.t);
        if !internal {
            let f = &mut frames[self.player];
            f.dv += flat(impulse) * f.inv_mass;
            f.budget = (f.budget - impulse.length()).max(0.);
        }
    }
}

// Inelastic normal response plus sliding friction limited by the normal load.
// A positive clearance is the distance still safe to close during this step.
// Never push separating limbs or turn resting overlap into a velocity kick.
fn impulse(relative: V, n: V, clearance: f32, inv: f32, mu: f32, budget: f32) -> V {
    let vn = relative.dot(n);
    let closing = -vn - clearance.max(0.) / DT;
    if closing <= 0. || inv < 1e-6 {
        return V::ZERO;
    }
    let normal = closing / inv;
    let friction = (-relative + n * vn) / inv;
    (n * normal + friction.clamp_length_max(normal * mu)).clamp_length_max(budget)
}

const SKIN: f32 = 0.04;

fn contact(
    bodies: &mut [Skeleton],
    frames: &mut [Frame],
    i: usize,
    j: usize,
    a: Capsule,
    b: Capsule,
) -> bool {
    let fa = &frames[i];
    let fb = &frames[j];
    let p = fa.points[a.0];
    let q = fb.points[b.0];
    let d = fa.points[a.1] - p;
    let e = fb.points[b.1] - q;
    let radius = a.2 + b.2;
    // Cheap AABB before the segment test. Include one step of approach.
    if ((p + 0.5 * d - q - 0.5 * e).abs() - 0.5 * (d.abs() + e.abs())).max_element() > radius + SKIN
    {
        return false;
    }
    let (s, t) = closest(p, d, q, e);
    let delta = q + e * t - (p + d * s);
    if delta.length_squared() > (radius + SKIN).powi(2) {
        return false;
    }
    let left = Site {
        player: i,
        part: a,
        t: s,
    };
    let right = Site {
        player: j,
        part: b,
        t,
    };
    let (va, ia) = left.motion(bodies, frames);
    let (vb, ib) = right.motion(bodies, frames);
    let n = delta.normalize_or((va - vb).normalize_or(V::X));
    let internal = i == j;
    let (inv, mu, limit) = if internal {
        // Shared ancestors can double the relative response. Internal
        // impulses cancel at the root and never consume the duel budget.
        (2. * (ia + ib), 0., 1.8)
    } else {
        let (mu, cap) = if fa.air || fb.air {
            (0.18, 10.)
        } else if fa.realistic {
            pressure::resistance(left, right, frames, n)
        } else if fa.shield || fb.shield {
            (0.47, 10.)
        } else {
            (0.32, 10.)
        };
        (
            ia + ib + fa.inv_mass + fb.inv_mass,
            mu,
            fa.budget.min(fb.budget).min(cap),
        )
    };
    let clearance = delta.length() - radius;
    if !internal && fa.realistic && !fa.air && !fb.air && clearance < -0.006 {
        let correction = pressure::overlap(fa, fb, delta, -clearance);
        if correction.length_squared() > fa.deepest.length_squared() {
            frames[i].deepest = correction;
        }
    }
    let jn = impulse(vb - va, n, clearance, inv, mu, limit);
    if jn.length_squared() < 0.01 * 0.01 {
        return false;
    }
    left.apply(bodies, frames, -jn, internal);
    right.apply(bodies, frames, jn, internal);
    true
}

fn stability_loss(dv: V, air: bool, shield: bool, brace: f32, grit: f32) -> f32 {
    // Shielding helps only while planted. Small persistent rubbing does
    // not drain balance; a glancing or upper-body blow in flight does.
    let gain = if air {
        1.45
    } else {
        1. - brace * if shield { 0.65 } else { 0.32 }
    };
    (dv.length() - 0.012).max(0.) * 0.25 * gain / grit.max(0.5)
}

impl Match {
    pub(super) fn resolve_limbs(&mut self) {
        if self.skeletons.is_empty() || self.halt.is_some() {
            return;
        }
        self.limb_state.frames.clear();
        for (i, body) in self.skeletons.iter().enumerate() {
            if !body.ready() || self.field.gone(i) {
                self.limb_state.frames.push(Frame::default());
                continue;
            }
            let points = body.points();
            let mut min = points[0];
            let mut max = min;
            for p in points {
                min = min.min(p);
                max = max.max(p);
            }
            self.limb_state.frames.push(Frame {
                points,
                min,
                max,
                air: self.jump_height(i) > 0.,
                shield: self.owner == Some(i) && self.roles[i] == "shield",
                inv_mass: 1. / active::mass(i),
                budget: 18.,
                realistic: self.realistic_physics,
                stance: if self.realistic_physics {
                    pressure::Stance::new(&self.players[i], self.owner == Some(i), self.sight.0)
                } else {
                    Default::default()
                },
                room: 0.24 * DT,
                ..Default::default()
            });
        }
        let frames = &mut self.limb_state.frames;
        let mut own = 0;
        let mut external = 0;
        let mut aerial = 0;
        for i in 0..frames.len() {
            if frames[i].inv_mass == 0. {
                continue;
            }
            for (a, b) in SELF_PAIRS {
                own += u32::from(contact(
                    &mut self.skeletons,
                    frames,
                    i,
                    i,
                    PARTS[a],
                    PARTS[b],
                ));
            }
            for j in i + 1..frames.len() {
                let gap = (frames[i].min - frames[j].max).max(frames[j].min - frames[i].max);
                if gap.max_element() > 2. * PARTS[0].2 + SKIN || frames[j].inv_mass == 0. {
                    continue;
                }
                let before = [frames[i].dv, frames[j].dv];
                // Several segments can strike the same rival. Leave room
                // for another opponent in a three-way challenge.
                let reserve_i = (frames[i].budget - 12.).max(0.);
                let reserve_j = (frames[j].budget - 12.).max(0.);
                frames[i].budget -= reserve_i;
                frames[j].budget -= reserve_j;
                let mut count = 0;
                for a in PARTS {
                    for b in PARTS {
                        count += u32::from(contact(&mut self.skeletons, frames, i, j, a, b));
                    }
                }
                if frames[i].deepest != V::ZERO {
                    let shift = std::mem::take(&mut frames[i].deepest);
                    let (l, r) = frames.split_at_mut(j);
                    pressure::project(&mut l[i], &mut r[0], shift);
                }
                frames[i].budget += reserve_i;
                frames[j].budget += reserve_j;
                external += count;
                if frames[i].air || frames[j].air {
                    aerial += count;
                    let delta = [frames[i].dv - before[0], frames[j].dv - before[1]];
                    frames[i].note_hit(j, delta[0]);
                    frames[j].note_hit(i, delta[1]);
                }
            }
        }
        for i in 0..self.limb_state.frames.len() {
            let f = &self.limb_state.frames[i];
            if f.shift != V::ZERO {
                // Shift the skeleton with its root, without feeding the
                // projection into the next step's velocity estimate.
                self.players[i].pos += f.shift;
                self.skeletons[i].translate(f.shift);
            }
            if f.dv == V::ZERO {
                continue;
            }
            let loss = stability_loss(f.dv, f.air, f.shield, self.brace(i), self.skills[i].grit);
            let r = &mut self.players[i];
            r.vel += f.dv;
            let before = r.balance;
            r.balance = (before - loss).max(0.);
            if before >= 0.7 && r.balance < 0.7 {
                self.data.mechanics.stumbles[i / self.field.n] += 1;
            }
            // Pass only angular feedback into the existing contest logic.
            // Linear momentum has already been exchanged above.
            if f.air && f.strongest > 0. && !i.is_multiple_of(self.field.n) {
                self.body_impact(i, f.other, f.dv);
            }
        }
        let stats = self.data.mechanics.full.as_mut().unwrap();
        stats.limb_contacts += external;
        stats.self_contacts += own;
        stats.aerial_contacts += aerial;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mid_segment_contact_and_parallel_caps_are_symmetric() {
        let p = V::new(1., 0.08, -1.);
        let (s, t) = closest(V::ZERO, 2. * V::X, p, 2. * V::Z);
        assert_eq!((s, t), (0.5, 0.5));
        for (a, b) in [
            (V::X, 2. * V::X),
            (V::X, V::ZERO),
            (V::ZERO, V::X),
            (V::ZERO, V::ZERO),
        ] {
            let q = V::new(0.75, 0.1, 0.);
            let (s, t) = closest(V::ZERO, a, q, b);
            let (u, v) = closest(q, b, V::ZERO, a);
            let gap = (a * s - q - b * t).length();
            assert!((gap - (q + b * u - a * v).length()).abs() < 1e-6);
            if a != V::ZERO {
                assert!((gap - 0.1).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn speculative_response_neither_pulls_nor_injects_energy() {
        let inv = 0.21;
        let mu = 0.37;
        for speed in [-12., -2., -0.1, 0., 2., 12.] {
            for gap in [-0.12, 0., 0.012, 0.04] {
                let v = V::new(speed, 0.3, -2.6);
                let p = impulse(v, V::X, gap, inv, mu, 6.);
                assert!(p.x >= 0. && p.length() <= 6.00001);
                assert!((p - V::X * p.x).length() <= mu * p.x + 1e-6);
                assert!((v + p * inv).length_squared() <= v.length_squared() + 1e-6);
                if speed >= 0. || gap >= -speed * DT {
                    assert_eq!(p, V::ZERO);
                } else {
                    assert!(p.x > 0.);
                }
            }
        }
    }

    #[test]
    fn bracing_reduces_stability_loss_only_with_ground_support() {
        let loss = |air, shield, plant| stability_loss(V::X * 0.18, air, shield, plant, 1.);
        assert!(loss(false, true, 1.) < loss(false, false, 1.));
        assert_eq!(loss(false, true, 0.), loss(false, false, 0.));
        assert_eq!(loss(true, true, 1.), loss(true, false, 0.));
        assert!(loss(true, true, 1.) > loss(false, false, 0.));
        assert_eq!(stability_loss(V::X * 0.01, false, false, 1., 1.), 0.);
    }

    fn skeleton() -> Skeleton {
        let mut body = Skeleton::default();
        let r = Runner::new(V::ZERO, F, 0);
        body.step(
            &Rig::runner_pose(r, "player", "run", 0.015),
            75.,
            1.,
            false,
            false,
        );
        body
    }

    #[test]
    fn opposing_arms_exchange_equal_momentum_under_a_shared_limit() {
        let mut bodies = [skeleton(), skeleton()];
        let mut frames = [
            Frame {
                inv_mass: 1. / 70.,
                budget: 0.4,
                dv: V::X * 3.,
                ..Default::default()
            },
            Frame {
                inv_mass: 1. / 85.,
                budget: 10.,
                dv: -V::X * 2.,
                ..Default::default()
            },
        ];
        // Cross between the elbows and wrists, away from both endpoints.
        frames[0].points[5] = -V::Z * 0.13;
        frames[0].points[6] = V::Z * 0.13;
        frames[1].points[8] = V::X * 0.08 - UP * 0.13;
        frames[1].points[9] = V::X * 0.08 + UP * 0.13;
        let total = |f: &[Frame; 2]| f[0].dv * 70. + f[1].dv * 85.;
        let before = total(&frames);
        assert!(contact(&mut bodies, &mut frames, 0, 1, PARTS[6], PARTS[8]));
        assert!(frames[0].dv.x < 3. && frames[1].dv.x > -2.);
        assert!(frames[0].budget < 0.4 && frames[0].budget >= 0.);
        assert!((frames[0].dv - V::X * 3.).length() * 70. <= 0.4001);
        assert!(total(&frames).distance(before) < 0.0001);
    }

    #[test]
    fn self_contact_has_no_external_impulse() {
        let mut bodies = [skeleton()];
        let mut frames = [Frame {
            inv_mass: 1. / 75.,
            budget: 18.,
            ..Default::default()
        }];
        let a = Site {
            player: 0,
            part: PARTS[6],
            t: 1.,
        };
        let b = Site {
            player: 0,
            part: PARTS[0],
            t: 0.,
        };
        // A forearm driven into the pelvis must not translate the runner.
        bodies[0].impulse(6, -V::X * 1.5);
        let relative = b.motion(&bodies, &frames).0 - a.motion(&bodies, &frames).0;
        let n = -relative.normalize();
        frames[0].points[0] = n * 0.18;
        frames[0].points[1] = n * 0.65;
        frames[0].points[5] = -n * 0.24;
        assert!(contact(&mut bodies, &mut frames, 0, 0, a.part, b.part));
        assert_eq!(frames[0].dv, V::ZERO);
        assert_eq!(frames[0].budget, 18.);
        let after = b.motion(&bodies, &frames).0 - a.motion(&bodies, &frames).0;
        assert!(after.dot(n) > relative.dot(n));
    }

    #[test]
    fn three_way_aerial_contact_preserves_momentum_and_charges_balance() {
        let mut m = Match::new(Options {
            full_physics: true,
            ..Default::default()
        });
        m.tick = 50;
        let players = [(1, -1.), (8, 0.), (2, 1.)];
        for (i, side) in players {
            m.jump[i] = Some(15);
            m.players[i].vel = -V::X * side * 4.;
            for distance in [0.56 + 4. * DT, 0.56] {
                let r = Runner::new(V::X * (side * distance), F, 0);
                let pose = Rig::runner_pose(r, "player", "run", 0.015);
                m.skeletons[i].step(&pose, active::mass(i), 1., true, false);
            }
        }
        let momentum = |m: &Match| {
            players.iter().fold(V::ZERO, |acc, (i, _)| {
                acc + m.players[*i].vel * active::mass(*i)
            })
        };
        let before = momentum(&m);
        m.resolve_limbs();
        let stats = m.data.mechanics.full.as_ref().unwrap();
        assert_eq!(stats.limb_contacts, stats.aerial_contacts);
        assert!(stats.limb_contacts >= 2);
        assert!(momentum(&m).distance(before) < 1e-4);
        for (i, side) in [players[0], players[2]] {
            let r = m.players[i];
            assert!(
                r.vel.x * side > -4. && r.balance < 1.,
                "{i} {:?} {} {:?} {:?}",
                r.vel,
                r.balance,
                stats,
                m.limb_state.frames[i].dv
            );
            assert!((r.vel.x * side + 4.) * active::mass(i) <= 18.001);
        }
    }
}
