//! All coefficients are tuning parameters for the drill, in SI units.
use super::*;

// Thin spherical shell. Use this inertia for both turf and forehead contacts.
pub(super) const INERTIA: f32 = (2. / 3.) * MASS * R * R;
const AIR_FACTOR: f32 = 0.5 * 1.2 * std::f32::consts::PI * R * R / MASS;

pub(super) fn acceleration(v: Vector, omega: Vector) -> Vector {
    let speed = v.length();
    // Blend from higher drag at low speeds to lower drag on driven crosses.
    let cd = 0.225 + 0.16 / (1. + (speed / 12.).powi(4));
    // Only spin perpendicular to the trajectory generates lift. Bound the
    // coefficient even when the ball slows down with a lot of residual spin.
    let transverse = omega.cross(v);
    let ratio = R * transverse.length() / v.length_squared().max(1e-6);
    let lift = transverse * (0.95 * R / (1. + 2.6 * ratio));
    AIR_FACTOR * (lift - cd * speed * v)
}

pub(super) fn prepare(body: &mut RigidBody) {
    let v = body.linvel();
    let omega = body.angvel();
    body.reset_forces(false);
    if body.translation().y <= R + 0.003 && v.y.abs() < 0.12 {
        // Rapier friction handles slip. Rolling resistance dissipates the
        // translational and rotational energies together, without reversing.
        let speed = v.x.hypot(v.z);
        if speed > 0. && (v + omega.cross(-R * Vector::Y)).length() < 0.25 {
            let scale = (1. - 0.95 * DT / speed).max(0.);
            body.set_linvel(Vector::new(v.x * scale, v.y, v.z * scale), false);
            body.set_angvel(
                Vector::new(omega.x * scale, omega.y, omega.z * scale),
                false,
            );
        }
    }
    if !body.is_sleeping() {
        body.add_force(acceleration(body.linvel(), body.angvel()) * MASS, false);
    }
}
