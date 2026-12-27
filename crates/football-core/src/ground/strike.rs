//! Shared planted-foot kinematics for passes and shots.
use super::*;

pub(super) const STRIKE: Boot = Boot {
    radius: 0.045,
    restitution: 0.58,
    friction_scale: 1.,
    recovery: 0.3,
};
const CONTACT: f32 = 0.6;

fn ease(x: f32) -> f32 {
    let u = x.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

pub(super) struct Stance {
    pub origin: Vector,
    pub face: Vector,
    pub across: Vector,
    pub foot: usize,
}
pub(super) struct Swing {
    pub swing: f32,
    pub height: f32,
    pub brush: f32,
    pub plant: f32,
    pub lift: f32,
}
impl Stance {
    pub(super) fn pose(&self, k: Swing, t: f32) -> Runner {
        let dt = t - CONTACT;
        let centre = self.origin + self.across * k.plant;
        let transfer = ease((dt + 0.45) / 0.62);
        let root =
            centre - self.across * 0.135 + self.face * (-0.37 + (0.35 - 0.50 * k.lift) * transfer);
        let mut p = Runner::new(root, self.face, self.foot);
        let u = ((dt + 0.45) / 0.62).clamp(0., 1.);
        p.vel = self.face * ((0.35 - 0.50 * k.lift) / 0.62 * 6. * u * (1. - u));
        p.toes[1 - self.foot] = centre - self.across * 0.26 - self.face * 0.035 + Vector::Y * 0.045;
        // A backswing, accelerating arc through the ball, then a lifted follow-through.
        // No ball state is sampled by the swing controller.
        let reach = ((R + STRIKE.radius).powi(2) - (R - k.height).powi(2)).sqrt();
        let phase = (dt * k.swing / 0.35).clamp(-1.57, 1.57);
        let travel = phase.sin() * 0.35;
        let load = ease((dt + 0.46) / 0.29);
        let settle = ease((dt - 0.10) / 0.34);
        // Keep a level tangent on both sides of contact for a full physics
        // step. A millimetre of plant error must not switch to a rising chord.
        let rise = (travel.abs() - 0.175).max(0.).powi(2);
        // An aerial strike raises the thigh during the swing. Keeping the
        // ground kick's full heel lift would fold the knee at the top.
        let heel = if k.lift > 0. {
            if dt < 0. { -1.5 } else { 1.5 }
        } else if dt < 0. {
            3.8
        } else {
            5.
        };
        let arc = centre
            + self.face * (travel - reach)
            + self.across * (travel * k.brush)
            + Vector::Y * (k.lift + k.height + rise * heel);
        let start = centre - self.face * 0.335 + Vector::Y * 0.045;
        let end = centre + self.face * 0.10 + Vector::Y * 0.045;
        p.toes[self.foot] = start.lerp(arc, load).lerp(end, settle);
        p
    }
}
