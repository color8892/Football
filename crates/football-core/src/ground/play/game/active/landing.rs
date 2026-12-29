//! Angular momentum carried into the first supported stance after a hit.
//! Do not apply a second horizontal impulse: the runner already received it.
use super::*;

#[derive(Default, Clone, Copy)]
pub(super) struct Momentum {
    // Specific angular momentum, world coordinates, m²/s. Internal trunk
    // motors can change the pose but cannot erase this in free flight.
    angular: V,
    waiting: u8,
}

#[derive(Clone, Copy)]
pub(super) struct Plant {
    pub(super) down: [bool; 2],
    pub(super) offset: V,
    pub(super) severity: f32,
}

impl Drive {
    pub(super) fn record_turn(&mut self, tilt_rate: V, yaw_rate: f32) {
        // Use the same mass-normalised inertias as impact() and challenge().
        let delta = UP.cross(tilt_rate) * 0.061 + UP * (yaw_rate * 0.053);
        if delta.length_squared() < 1e-10 {
            return;
        }
        let state = self.momentum.get_or_insert_default();
        state.angular = (state.angular + delta).clamp_length_max(0.72);
        state.waiting = 0;
        if state.angular.length_squared() < 1e-9 {
            self.momentum = None;
        }
    }

    pub(super) fn touchdown(&mut self, cmd: &Input, stats: &mut Stats) -> Option<Plant> {
        let mut hit = self.momentum?;
        if cmd.airborne {
            return None;
        }
        // Ballistic height can reach zero with both gait feet still in
        // swing. Wait up to 100 ms for a genuine plant. No fictitious pivot.
        let r = cmd.runner;
        let down =
            [0, 1].map(|j| r.toes[j].y <= FLOOR + 0.012 && !(r.cooldown > 0. && r.active == j));
        if down == [false; 2] {
            hit.waiting += 1;
            self.momentum = (hit.waiting < 12).then_some(hit);
            return None;
        }
        self.momentum = None;
        stats.impact_landings += 1;
        let single = down[0] != down[1];
        stats.single_foot_landings += u32::from(single);
        // Integrated ground torque m*g*x*dt cancels the incoming angular
        // momentum. A single boot has less time and leverage before toe-off.
        let time = if single { 0.115 } else { 0.175 };
        let lean = hit.angular.cross(UP) / (9.81 * time);
        // A yaw moment around the grounded ankle moves the pelvis sideways.
        // Opposite feet give opposite tangential velocities. With two boots
        // the torsional couple is shared about their midpoint.
        let pivot = if single {
            r.toes[usize::from(down[1])]
        } else {
            (r.toes[0] + r.toes[1]) * 0.5
        };
        let radius = flat(r.pos - pivot) + r.face * 0.11;
        let turn = (hit.angular.y / 0.053 * time * 0.5).clamp(-0.42, 0.42);
        let tangent = UP.cross(radius.clamp_length_max(0.30)) * turn;
        // Fade tiny, nearly cancelling contacts. The horizontal component
        // of the impulse remains in disturbance and never re-enters velocity.
        let severity = smooth(hit.angular.length() / 0.13);
        Some(Plant {
            down,
            offset: (lean + tangent).clamp_length_max(0.36) * severity,
            severity,
        })
    }
}

impl Plant {
    pub(super) fn recovery(self, r: Runner, miss: V) -> Recovery {
        // Keep the grounded leg loaded. With both available, step on the
        // side of the miss. Prevent the swing foot crossing its partner.
        let leg = if self.down[0] != self.down[1] {
            usize::from(self.down[0])
        } else {
            usize::from(miss.dot(side(r.face)) < 0.)
        };
        let outward = side(r.face) * sign(leg);
        let mut offset = miss.clamp_length_max(0.22);
        let width = (r.toes[leg] - r.toes[1 - leg]).dot(outward);
        offset += outward * ((0.08 - width).min(0.) - offset.dot(outward)).max(0.);
        Recovery::Step { t: 0, leg, offset }
    }
}
