//! Sweep the two moving spheres and resolve the impulse at the time of impact.
//! Only the ball is dynamic. Head recoil is represented by an effective mass.
use super::*;
use flight::INERTIA;

const HEAD_RADIUS: f32 = 0.115;
const SEPARATION: f32 = R + HEAD_RADIUS;
pub(super) const EFFECTIVE_MASS: f32 = 5.0;
const FRICTION: f32 = 0.23;

pub(super) fn nod(phase: f32, power: f32) -> f32 {
    0.16 * ((phase * (5. + 12. * power)).tanh() - ((phase - 0.23) * 14.).tanh())
}

impl Cross {
    pub(crate) fn pose(self, tick: u32) -> (Vector, f32) {
        let t = tick as f32 * DT - self.jump_ms as f32 * 0.001;
        let apex = self.jump_speed / 9.81;
        let height = (self.jump_speed * t - 4.905 * t * t).max(0.);
        // Reach the same strike pose just before the apex. Power controls the rate
        // through that pose. The head then retracts over the landing phase.
        let phase = t - apex + 0.018;
        let nod = nod(phase, self.power);
        let yaw = self.yaw.to_radians();
        let pitch = self.press.to_radians();
        // Limit the approach to this single jump. Ease to a stop after landing.
        let landed = (t - 2. * apex).clamp(0., 0.5);
        let stride = t.min(2. * apex) + landed * (1. - landed);
        // The forehead sweeps diagonally across the path of the incoming ball.
        let forward = 0.32 - self.run * stride - nod * pitch.cos() * (1. - 0.58 * yaw.sin());
        let head = Vector::new(
            self.side() * nod * yaw.sin(),
            1.64 + height + nod * pitch.sin(),
            (self.offset + forward).max(GOAL_Z + 0.75),
        );
        (
            head,
            (self.offset + 0.32 - self.run * stride).max(GOAL_Z + 0.75),
        )
    }
}

#[derive(Clone, Copy, Serialize, Debug, PartialEq)]
pub struct Impact {
    pub time_s: f32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub incoming: [f32; 3],
    pub outgoing: [f32; 3],
    pub head_velocity: [f32; 3],
    pub impulse_ns: f32,
}

// Return the closest approach on this segment and the first closing contact.
// Working in relative coordinates also catches a grazing hit between samples.
pub(super) fn sweep(start: Vector, delta: Vector) -> (f32, Option<f32>) {
    sweep_radius(start, delta, SEPARATION)
}

pub(super) fn sweep_radius(start: Vector, delta: Vector, radius: f32) -> (f32, Option<f32>) {
    let length2 = delta.length_squared();
    let closing = -start.dot(delta);
    if closing <= 0. || length2 < 1e-14 {
        return (start.length(), None);
    }
    let closest = (start + delta * (closing / length2).min(1.)).length();
    if closest >= radius {
        return (closest, None);
    }
    let gap = (start.length_squared() - radius * radius).max(0.);
    let fraction = gap / (closing + (closing * closing - length2 * gap).max(0.).sqrt());
    (closest, Some(fraction.min(1.)))
}

pub(super) fn impulse(relative: Vector, normal: Vector) -> Vector {
    impulse_with_mass(relative, normal, EFFECTIVE_MASS)
}

pub(super) fn impulse_with_mass(relative: Vector, normal: Vector, effective_mass: f32) -> Vector {
    let vn = relative.dot(normal);
    let restitution = 0.74 - 0.12 * (-vn / 25.).clamp(0., 1.);
    contact_impulse(relative, normal, restitution, effective_mass)
}

pub(super) fn contact_impulse(
    relative: Vector,
    normal: Vector,
    restitution: f32,
    effective_mass: f32,
) -> Vector {
    let vn = relative.dot(normal);
    if vn >= 0. {
        return Vector::ZERO;
    }
    let inv_mass = MASS.recip() + effective_mass.recip();
    let jn = -(1. + restitution) * vn / inv_mass;
    // Clamp tangential impulse by both the sticking solution and Coulomb friction.
    let jt = -(relative - vn * normal) / (inv_mass + R * R / INERTIA);
    normal * jn + jt.clamp_length_max(FRICTION * jn)
}

pub(super) struct Segment {
    pub tick: u32,
    pub position: Vector,
    pub velocity: Vector,
    pub head: Vector,
    pub next_head: Vector,
}

impl Segment {
    pub fn resolve(&self, ball: &mut RigidBody, outcome: &mut Outcome, enabled: bool) {
        let delta = ball.translation() - self.position;
        let motion = self.next_head - self.head;
        let (closest, contact) = sweep(self.position - self.head, delta - motion);
        let Some(u) = contact.filter(|_| enabled) else {
            outcome.closest_m = outcome.closest_m.min(closest);
            return;
        };
        outcome.closest_m = outcome.closest_m.min(SEPARATION);
        let center = self.position + u * delta;
        let normal = (center - self.head - u * motion).normalize();
        let arm = -R * normal;
        let incoming = self.velocity.lerp(ball.linvel(), u);
        let head_speed = motion / DT;
        let relative = incoming + ball.angvel().cross(arm) - head_speed;
        let j = impulse(relative, normal);
        if j == Vector::ZERO {
            return;
        }
        // Head is isolated from the ground and goal. Rapier has advanced free
        // flight for this tick. Apply the velocity delta for its remaining time.
        let dv = j / MASS;
        ball.set_translation(ball.translation() + dv * ((1. - u) * DT), true);
        ball.set_linvel(ball.linvel() + dv, true);
        ball.set_angvel(ball.angvel() + arm.cross(j) / INERTIA, true);
        if outcome.impact.is_none() {
            outcome.header_tick = Some(self.tick + 1);
            outcome.impact = Some(Impact {
                time_s: (self.tick as f32 + u) * DT,
                point: (center + arm).to_array(),
                normal: normal.to_array(),
                incoming: incoming.to_array(),
                outgoing: (incoming + dv).to_array(),
                head_velocity: head_speed.to_array(),
                impulse_ns: j.length(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glancing_blow_is_weaker_and_friction_cannot_add_slip() {
        let normal = Vector::Y;
        let incoming = Vector::new(12., -2., 0.);
        let glance = impulse(incoming, normal);
        let full = impulse(-incoming.length() * normal, normal);
        assert!(glance.y < full.y && glance.x < 0. && -glance.x <= FRICTION * glance.y + 1e-5);
        assert_eq!(impulse(-incoming, normal), Vector::ZERO);
        let inverse = MASS.recip() + EFFECTIVE_MASS.recip();
        let after = incoming + glance * inverse;
        assert!(after.y > 0. && after.y < -incoming.y);
        assert!(after.x + glance.x * R * R / INERTIA >= -1e-5);
    }
}
