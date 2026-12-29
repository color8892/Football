//! Active articulated body in reduced coordinates. The runner already owns
//! whole-body translation, takeoff and gravity. Each bone has a world-space
//! rotation relative to its driven pose. A contact loads every joint between
//! the contact and pelvis via J^T p. The inertia approximation is diagonal.
//! Forward kinematics keeps the bones rigid even when motors saturate.
use super::*;

const PARENT: [usize; 16] = [0, 0, 1, 2, 1, 4, 5, 1, 7, 8, 0, 10, 11, 0, 13, 14];
const MARKERS: [usize; 7] = [3, 1, 0, 12, 15, 6, 9];
const ARM: f32 = 0.29;
const LEG: f32 = 0.47; // Includes the boot, whose centre is the terminal marker.

#[derive(Clone, Copy)]
struct Muscle {
    inertia: f32, // kg m² per kg of body mass about proximal joint, including distal links
    rate: f32,    // natural angular frequency (rad/s)
    torque: f32,  // peak N m for a 75 kg player
    limit: f32,   // maximum additional deflection (radians) about the driven pose
}

const fn muscle(inertia: f32, rate: f32, torque: f32, limit: f32) -> Muscle {
    Muscle {
        inertia,
        rate,
        torque,
        limit,
    }
}

// Inertias approximate slender rods (m L² / 3) plus distal point loads
// (sum m r²), rounded for an average stance. The pelvis rotates both legs.
const MUSCLES: [Muscle; 10] = [
    muscle(0.160, 19., 290., 0.085), // pelvis
    muscle(0.073, 23., 220., 0.14),  // lumbar
    muscle(0.0034, 30., 30., 0.12),  // cervical
    muscle(0.0020, 34., 20., 0.13),  // skull
    muscle(0.012, 20., 73., 0.12),   // clavicle
    muscle(0.0051, 22., 57., 0.41),  // upper arm
    muscle(0.00065, 25., 31., 0.52), // forearm and hand
    muscle(0.035, 26., 185., 0.06),  // hip socket
    muscle(0.035, 24., 189., 0.27),  // thigh
    muscle(0.0045, 28., 118., 0.32), // shin and boot
];
const KIND: [usize; 16] = [0, 1, 2, 3, 4, 5, 6, 4, 5, 6, 7, 8, 9, 7, 8, 9];

#[derive(Default, Clone, Copy)]
struct Joint {
    bend: V,
    omega: V,
    // Angular velocity added since the last integration, for subsequent
    // contacts within this same tick.
    pending: V,
}

impl Joint {
    fn advance(&mut self, spec: Muscle, power: f32, acceleration: V) -> Rotation {
        let rate = spec.rate * power.sqrt();
        let cap = spec.torque * power / (75. * spec.inertia);
        let drive = (-self.bend * rate - self.omega * 1.65) * rate;
        self.omega += (drive.clamp_length_max(cap) + acceleration) * DT;
        self.omega = self.omega.clamp_length_max(13.);
        self.pending = V::ZERO;
        self.bend += self.omega * DT;
        if self.bend.length_squared() > spec.limit * spec.limit {
            let axis = self.bend.normalize();
            self.bend = axis * spec.limit;
            self.omega -= axis * self.omega.dot(axis).max(0.);
        }
        Rotation::from_scaled_axis(self.bend)
    }
}

#[derive(Default, Clone)]
pub(super) struct Skeleton {
    mass: f32,
    joints: [Joint; 16],
    points: [V; 16],
    velocity: [V; 16],
    correction: [V; 7],
}

// Analytic equal-link closure. The pole is projected onto the joint
// circle, then constrained to the arc above the grass. This leaves both
// lengths intact even when the player lands on a palm or a knee.
fn close(a: V, b: V, pole: V, length: f32) -> (V, V) {
    let span = (b - a).clamp_length_max(2. * length);
    let axis = span.normalize_or(UP);
    let mid = a + span * 0.5;
    let radius = (length * length - span.length_squared() * 0.25)
        .max(0.)
        .sqrt();
    let mut off =
        (pole - axis * axis.dot(pole)).normalize_or(axis.any_orthonormal_vector()) * radius;
    if mid.y + off.y < 0.045 {
        let up = UP - axis * axis.y;
        if up.length_squared() > 1e-8 {
            let lateral = axis.cross(up).normalize();
            let rise = ((0.045 - mid.y) / up.length()).min(radius);
            off = up.normalize() * rise
                + lateral
                    * (radius * radius - rise * rise).max(0.).sqrt()
                    * lateral.dot(off).signum();
        }
    }
    (mid + off, a + span)
}

fn above_floor(start: V, link: V, floor: f32) -> V {
    if start.y + link.y >= floor {
        return start + link;
    }
    let dy = floor - start.y;
    start + flat(link).normalize_or(F) * (link.length_squared() - dy * dy).max(0.).sqrt() + UP * dy
}

impl Skeleton {
    pub(super) fn ready(&self) -> bool {
        self.mass > 0.
    }
    pub(super) fn translate(&mut self, shift: V) {
        for p in &mut self.points {
            *p += shift;
        }
    }
    pub(super) fn points(&self) -> [V; 16] {
        self.points
    }

    // Each point on the chain moves under all ancestor rotations, including
    // the pelvis. Return the joint, its pivot-to-contact lever and 1/I.
    fn chain(&self, joint: usize) -> impl Iterator<Item = (usize, V, f32)> + '_ {
        std::iter::successors(Some(joint), |&i| (i != 0).then_some(PARENT[i])).map(move |i| {
            let lever = self.points[joint] - self.points[PARENT[i]];
            (i, lever, 1. / (self.mass * MUSCLES[KIND[i]].inertia))
        })
    }

    pub(super) fn velocity(&self, joint: usize) -> V {
        let mut v = self.velocity[joint];
        for (i, lever, _) in self.chain(joint) {
            v += self.joints[i].pending.cross(lever);
        }
        v
    }

    // Upper bound on the normal component of J M^-1 J^T. The pair solver
    // adds translational inverse mass separately.
    pub(super) fn inverse_mass(&self, joint: usize) -> f32 {
        if !self.ready() {
            return 0.;
        }
        self.chain(joint)
            .map(|(_, r, inv)| r.length_squared() * inv)
            .sum()
    }

    pub(super) fn impulse(&mut self, joint: usize, impulse: V) {
        if !self.ready() {
            return;
        }
        let mut i = joint;
        loop {
            let lever = self.points[joint] - self.points[PARENT[i]];
            let change = lever.cross(impulse) / (self.mass * MUSCLES[KIND[i]].inertia);
            let j = &mut self.joints[i];
            let next = (j.omega + change).clamp_length_max(13.);
            j.pending += next - j.omega;
            j.omega = next;
            if i == 0 {
                break;
            }
            i = PARENT[i];
        }
    }

    pub(super) fn step(&mut self, rig: &Rig, mass: f32, strength: f32, air: bool, down: bool) {
        let p = rig.points;
        let reset = !self.ready() || self.points[0].distance_squared(p[2]) > 1.;
        if reset {
            self.joints.fill(Joint::default());
        }
        self.mass = mass.max(1.);
        let old = self.points;
        let power = strength.clamp(0.25, 1.2) * if down { 0.76 } else { 1. };
        let across = side(rig.face);
        let trunk = (p[1] - p[2]).normalize_or(UP);
        let neck = (p[0] - p[1]).normalize_or(trunk);
        // Minimal swing carries the shoulder line into a dive without a
        // left/right flip when the spine leans along the shoulder line.
        let shoulder_line = across - (trunk + UP) * (across.dot(trunk) / (1. + trunk.y).max(1e-5));
        let mut pose = [V::ZERO; 16];
        pose[0] = p[2];
        pose[1] = pose[0] + trunk * 0.40;
        pose[2] = pose[1] + neck * 0.10;
        pose[3] = pose[2] + neck * 0.18;
        for j in 0..2 {
            let a = 4 + 3 * j;
            let h = 10 + 3 * j;
            pose[a] = pose[1] + shoulder_line.normalize_or(across) * sign(j) * 0.19;
            pose[h] = pose[0] + across * sign(j) * 0.095;
            (pose[a + 1], pose[a + 2]) =
                close(pose[a], p[5 + j], across * sign(j) * 0.55 - rig.face, ARM);
            (pose[h + 1], pose[h + 2]) =
                close(pose[h], p[3 + j], rig.face + across * sign(j) * 0.16, LEG);
        }
        // Resolve only the residual acceleration in the moving pelvic
        // frame. The base rig already incorporates its weight and jump.
        let accel = if reset || air {
            V::ZERO
        } else {
            flat(((p[2] - old[0]) / DT - self.velocity[0]) / DT).clamp_length_max(12.)
        };
        let mut rot = [Rotation::IDENTITY; 16];
        self.points[0] = p[2];
        for i in 0..16 {
            let parent = PARENT[i];
            let link = pose[i] - pose[parent];
            let inertia = if KIND[i] >= 4 { 1.8 } else { 0.32 };
            let residual = accel.cross(link) * inertia;
            let q = self.joints[i].advance(MUSCLES[KIND[i]], power, residual);
            rot[i] = q * rot[parent];
            if i != 0 {
                let floor = if i == 3 { 0.115 } else { 0.045 };
                self.points[i] = above_floor(self.points[parent], rot[i] * link, floor);
            }
        }
        // Release the endpoint continuously as a toe lifts or palm leaves
        // the pitch. A hard switch would add spurious impact velocity to a
        // boot on the first free step. During takeoff the anchor travels
        // with the target, so this never creates a planted foot in the air.
        let mut free = [1.; 7];
        for j in 0..2 {
            free[3 + j] = smooth((p[3 + j].y - FLOOR - 0.015) / 0.095);
            if down {
                free[5 + j] = smooth((p[5 + j].y - 0.09) / 0.14);
            }
            for (k, len, release) in [
                (10 + 3 * j, LEG, free[3 + j]),
                (4 + 3 * j, ARM, free[5 + j]),
            ] {
                if release < 1. {
                    let socket = self.points[k];
                    let end = pose[k + 2].lerp(self.points[k + 2], release);
                    let pole = self.points[k + 1] - socket;
                    (self.points[k + 1], self.points[k + 2]) = close(socket, end, pole, len);
                }
            }
        }
        for (i, old_point) in old.into_iter().enumerate() {
            self.velocity[i] = if reset {
                V::ZERO
            } else {
                (self.points[i] - old_point) / DT
            };
        }
        // Sweep the original rig plus only its dynamic deviation. This
        // cancels differences in the nominal bone lengths, so an unopposed
        // header retains its driven velocity and a planted boot stays put.
        for (i, k) in MARKERS.into_iter().enumerate() {
            let cap = [0.10, 0.08, 0., 0.06, 0.06, 0.13, 0.13][i];
            self.correction[i] = (self.points[k] - pose[k]).clamp_length_max(cap * free[i]);
        }
    }

    pub(super) fn apply(&self, rig: &mut Rig) {
        if !self.ready() {
            return;
        }
        for (p, delta) in rig.points.iter_mut().zip(self.correction) {
            *p += delta;
            p.y = p.y.max(0.045);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stance() -> Rig {
        let runner = Runner::new(V::ZERO, F, 0);
        let mut rig = Rig::runner_pose(runner, "player", "run", 0.015);
        gait::settle_hips(&mut rig, &runner);
        rig
    }

    #[test]
    fn contact_velocity_matches_inertia_and_loads_the_parent_chain() {
        let mut body = Skeleton::default();
        let rig = stance();
        body.step(&rig, 75., 1., false, false);
        assert_eq!(body.velocity(6), V::ZERO);
        let impulse = V::X * 0.25;
        body.impulse(6, impulse);
        let speed = body.velocity(6).x;
        assert!(speed > 0. && speed <= body.inverse_mass(6) * impulse.x + 1e-5);
        assert!(body.joints[0].omega.length() > 0.);
        assert!(body.joints[1].omega.length() > 0.);
        assert!(body.joints[5].omega.length() > 0.);
        assert_eq!(body.joints[8].omega, V::ZERO);
        assert_eq!(body.velocity(0), V::ZERO);
        let mut heavy = Skeleton::default();
        heavy.step(&rig, 90., 1., false, false);
        heavy.impulse(6, impulse);
        assert!((heavy.velocity(6).x / speed - 75. / 90.).abs() < 0.0001);
        body.impulse(6, -impulse);
        assert!(body.velocity(6).length() < 1e-6);
    }

    #[test]
    fn motors_recover_after_an_impact_and_fatigue_slows_recovery() {
        let rig = stance();
        let mut body = Skeleton::default();
        body.step(&rig, 75., 1., false, false);
        let initial = body.points();
        body.impulse(3, V::X * 2.);
        let mut tired = body.clone();
        for _ in 0..8 {
            body.step(&rig, 75., 1., false, false);
            tired.step(&rig, 75., 0.35, false, false);
        }
        let mut struck = rig;
        body.apply(&mut struck);
        assert!(struck.points[0].x > rig.points[0].x + 0.001);
        assert!(tired.points()[3].x > body.points()[3].x);
        assert_eq!(&struck.points[3..5], &rig.points[3..5]);
        for _ in 0..120 {
            body.step(&rig, 75., 1., false, false);
        }
        assert!(initial[3].distance(body.points()[3]) < 0.00001);
    }

    #[test]
    fn rigid_lengths_and_motor_stops_survive_repeated_impacts_and_a_fall() {
        let lengths = [
            0., 0.40, 0.10, 0.18, 0.19, ARM, ARM, 0.19, ARM, ARM, 0.095, LEG, LEG, 0.095, LEG, LEG,
        ];
        let mut body = Skeleton::default();
        let rig = stance();
        for t in 0..240 {
            let mut next = rig;
            let down = t > 119;
            if down {
                next.points[2] = UP * 0.20;
                next.points[1] = next.points[2] + V::X * 0.39;
                next.points[0] = next.points[1] + V::X * 0.27;
                next.points[5] = UP * 0.068 + F * 0.31 + V::X * 0.55;
                next.points[6] = UP * 0.068 - F * 0.31 + V::X * 0.55;
            }
            body.step(&next, 68., 0.35, t < 60, down);
            let p = body.points();
            for i in 0..16 {
                assert!(p[i].is_finite() && p[i].y >= 0.0449);
                assert!(
                    (p[i].distance(p[PARENT[i]]) - lengths[i]).abs() < 0.00001,
                    "tick={t} joint={i}"
                );
                assert!(body.joints[i].bend.length() <= MUSCLES[KIND[i]].limit + 0.00001);
            }
            body.impulse([3, 6, 9, 12, 15][t % 5], V::new(-120., -130., 55.));
        }
    }

    #[test]
    fn lifting_a_loaded_boot_cannot_inject_a_velocity_jump_at_release() {
        let mut body = Skeleton::default();
        let rig = stance();
        body.step(&rig, 75., 1., false, false);
        body.impulse(12, V::X * 18.);
        let sample = |lift: f32| {
            let mut next = body.clone();
            let mut target = rig;
            target.points[3].y += lift;
            next.step(&target, 75., 1., false, false);
            let original = target.points[3];
            next.apply(&mut target);
            target.points[3] - original
        };
        assert_eq!(sample(0.0149), V::ZERO);
        assert!(sample(0.0151).length() < 0.00002);
        assert!(sample(0.14).length() > 0.001);
    }

    #[test]
    fn a_driven_jump_is_not_reapplied_and_teleports_reset_inertia() {
        let mut body = Skeleton::default();
        let rig = stance();
        body.step(&rig, 75., 1., false, false);
        let mut jump = rig;
        for p in &mut jump.points {
            *p += UP * 0.1;
        }
        jump.points[0] += F * 0.078;
        body.step(&jump, 75., 1., true, false);
        let desired = jump.points[0];
        body.apply(&mut jump);
        assert!(jump.points[0].distance(desired) < 1e-6);
        body.impulse(3, F * 12.);
        for p in &mut jump.points {
            *p += V::X * 20.;
        }
        body.step(&jump, 75., 1., true, false);
        assert!(body.joints.iter().all(|j| j.omega == V::ZERO));
        assert_eq!(body.velocity(3), V::ZERO);
    }
}
