//! Running for full matches: longer strides at pace, and a boot that stays
//! where it was put down until the hips have passed over it.
use super::*;
/// Phase of `Runner::stride` per metre, shared with the older drills.
const TURN: f32 = 3.8 / std::f32::consts::TAU;
/// How far a boot lands ahead of the hips, and leaves the ground behind them.
const HALF: f32 = 0.28;
/// Hips of a player standing upright on slightly bent knees.
const HIP: f32 = 0.935;
/// Metres covered by one step of each leg.
pub(super) fn cycle(pace: f32) -> f32 {
    0.95 + 0.39 * pace
}
impl Runner {
    /// Completed strides since the restart.
    pub(super) fn strides(&self) -> f32 {
        self.stride * TURN
    }
    /// Call once per tick after `steer`. `near`: a low ball is within reach,
    /// so the boots stay low, and the active one is free to play it. Holding
    /// it down would give defenders a much longer reach for the ball.
    pub(super) fn run_feet(&mut self, near: bool) {
        let pace = self.vel.length();
        let long = cycle(pace);
        // `steer` has counted plain metres.
        self.stride += pace * DT * (1. / (TURN * long) - 1.);
        // Sideways and backwards the legs swing along the run, not the chest.
        let travel = if pace > 0.4 && self.vel.dot(self.face) < 0.8 * pace {
            self.vel / pace
        } else {
            self.face
        };
        let half = if near { 0.22 } else { HALF };
        let duty = 2. * half / long;
        let moving = (pace / 0.8).min(1.);
        let lift = if near {
            0.105
        } else {
            0.04 + 0.034 * pace.min(7.)
        };
        for i in 0..2 {
            let out = side(self.face) * sign(i);
            let under = self.face * 0.11;
            let rest = out * (0.14 - 0.006 * pace.min(7.)) + under;
            let planted = flat(self.toes[i] - self.pos);
            let down = self.toes[i].y < FLOOR + 0.01;
            let t = (self.strides() - 0.25 + 0.5 * i as f32).rem_euclid(1.);
            let mut height = FLOOR;
            let mut offset;
            if self.cooldown > 0. && i == self.active {
                // Follow-through of the foot that has just played the ball.
                offset = out * 0.15 - self.face * 0.14;
            } else if pace < 0.3 {
                // Standing: shuffle only when the feet are out of place.
                offset = rest;
                let gap = (planted - rest).length();
                if !near && down && gap < 0.12 {
                    offset = planted;
                } else if gap > 0.05 {
                    height += 0.03;
                }
            } else if t < duty {
                offset = rest + travel * (half * (1. - 2. * t / duty) * moving);
                let free = near && i == self.active;
                if !free && down && (planted - offset).length() < 0.2 {
                    offset = planted;
                }
            } else {
                let s = (t - duty) / (1. - duty);
                // The leg trails after the push, then comes through.
                let trail = 0.012 * pace * (std::f32::consts::PI * (s / 0.45).min(1.)).sin();
                offset = rest + travel * ((half * (2. * smooth(s) - 1.) - trail) * moving);
                height += lift * moving * (std::f32::consts::PI * s.powf(0.8)).sin();
            }
            let center = out * 0.095 + under;
            offset = center + (offset - center).clamp_length_max(if near { 0.36 } else { 0.42 });
            let target = self.pos + offset + UP * height;
            // A leg coming through is faster than the runner.
            let limit = if near {
                8.5
            } else {
                (2.1 * pace + 2.).max(8.5)
            };
            self.toes[i] += (target - self.toes[i]).clamp_length_max(limit * DT);
        }
    }
}
/// Height of the hips over both boots. The heel of the trailing foot comes
/// up, so the leg behind does not pull the hips down at every step.
pub(super) fn settle_hips(rig: &mut Rig, r: &Runner) {
    let mut hip = r.pos + UP * (HIP - 0.10 * (1. - r.balance));
    let pace = r.vel.length();
    let travel = r.vel / pace.max(0.4);
    for (i, toe) in r.toes.iter().enumerate() {
        let mut ankle = *toe - r.face * 0.11 - UP * 0.015;
        let behind = ((hip - ankle).dot(travel) / 0.3).clamp(0., 1.);
        ankle += (UP * 0.09 + r.face * 0.04) * behind;
        let lateral = flat(ankle - hip) - side(r.face) * sign(i) * 0.095;
        let reach = (0.89_f32.powi(2) - lateral.length_squared()).max(0.).sqrt();
        hip.y = hip.y.min(ankle.y + reach);
    }
    rig.points[1] += (hip - rig.points[2]) * 0.42;
    rig.points[2] = hip;
}
