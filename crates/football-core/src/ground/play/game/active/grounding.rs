//! On a backward or sideways fall, protect the head and transfer the load
//! shoulder-to-palm before extending the legs. Anchors live in pitch space.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Grounding {
    direction: V,
    signed_turn: f32,
    travel: f32,
    pivot: usize,
    anchors: [V; 2],
    loaded: bool,
}

impl Grounding {
    pub(super) fn new(dir: V, r: Runner) -> Self {
        let lateral = dir.dot(side(r.face));
        let turn = if dir.dot(r.face) < 0.45 {
            // Roll from the loaded shoulder towards the front, with the
            // steering side chosen once, even if the runner turns in a slide.
            let sign = if lateral.abs() > 0.05 {
                lateral.signum()
            } else {
                r.vel.dot(side(r.face)).signum()
            };
            -sign * dir.dot(r.face).clamp(-1., 1.).acos().min(2.05)
        } else {
            0.
        };
        Self {
            direction: dir,
            signed_turn: turn,
            travel: 0.,
            pivot: usize::from(lateral < 0.),
            anchors: [V::ZERO; 2],
            loaded: false,
        }
    }

    pub(super) fn roll(&self) -> bool {
        self.signed_turn != 0.
    }
    pub(super) fn moving(&self) -> bool {
        self.roll() && self.travel < 1.
    }
    pub(super) fn lean(&mut self, r: Runner, braced: bool, force: f32) -> V {
        if self.moving() && braced {
            // Momentum helps the initial transfer. Strength supplies the
            // remainder if the player has already come to rest.
            let rate =
                (1.8 + 1.3 * force + 0.28 * r.vel.length()) / (1. + 0.22 * self.signed_turn.abs());
            self.travel = (self.travel + DT * rate).min(1.);
        }
        Rotation::from_rotation_y(smooth(self.travel) * self.signed_turn) * self.direction
    }

    pub(super) fn update(&mut self, rig: &Rig) {
        for j in 0..2 {
            let palm = flat(rig.points[5 + j]) + UP * 0.068;
            // Slide only as far as the arm's finite reach requires.
            let shoulder = rig.points[1] + side(rig.face) * sign(j) * 0.20;
            let reach = (0.55_f32.powi(2) - (shoulder.y - 0.068).powi(2))
                .max(0.)
                .sqrt();
            if !self.loaded || (self.moving() && j != self.pivot) {
                self.anchors[j] = palm;
            }
            let delta = flat(self.anchors[j] - shoulder);
            self.anchors[j] += delta.clamp_length_max(reach) - delta;
        }
        self.loaded = true;
    }

    pub(super) fn pose(&self, rig: &mut Rig, sink: f32) {
        // Leading palm extends before the shoulder reaches the ground;
        // the other arm folds in to protect the skull during a side roll.
        let transfer = if self.roll() {
            smooth(self.travel * 2.) * smooth((1. - self.travel) * 2.)
        } else {
            0.
        };
        for j in 0..2 {
            let lead = j == self.pivot;
            let wrist = rig.points[5 + j];
            let support = if self.loaded {
                self.anchors[j]
            } else {
                flat(wrist) + self.direction * 0.09 + UP * 0.068
            };
            let reach = if lead { 0.21 } else { 0.32 };
            let planted = wrist.lerp(support, smooth((sink - reach) / (0.61 - reach)));
            let protect = rig.points[1] + side(rig.face) * sign(j) * 0.18 + UP * 0.15;
            rig.points[5 + j] = planted.lerp(protect, if lead { 0. } else { transfer });
        }
    }
}
