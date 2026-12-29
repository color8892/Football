//! Outfield running profiles. The shirt slot is the stable identity available
//! to the replay, so no random draw or extra POSE1 channel is needed.
use super::{Pose, add, step, sub, turn};

#[derive(Clone, Copy, Default)]
pub(super) struct Style {
    cadence: f32,
    swing: f32,
    width: f32,
}

impl Style {
    pub(super) fn player(i: usize, players: usize) -> Self {
        if i == 0 || i * 2 == players {
            return Self::default(); // Keeper gait is handled by the viewer.
        }
        // Same nominal dimensions as the viewer. These are animation
        // parameters around 1.80 m and 77 kg, not a change to the match.
        let metres = 1.70 + ((i * 11 + 3) % 21) as f32 * 0.01;
        let kg = 68. + ((i * 13 + 5) % 19) as f32;
        let stature = (metres - 1.80) / 0.10;
        let build = (kg - 77.) / 9.;
        Self {
            cadence: -0.060 * stature - 0.018 * build,
            swing: -0.085 * stature + 0.045 * build,
            width: 0.085 * build,
        }
    }

    pub(super) fn rate(self, pace: f32, tied: f32) -> f32 {
        1. + self.cadence * step(0.7, 2.8, pace) * (1. - tied)
    }

    // The opposite foot leads each arm. Derive its excursion from the
    // blended pose, so clip boundaries cannot reset an arm's swing.
    // Rotate around the shoulder to preserve both bones' lengths.
    pub(super) fn arms(self, p: &mut Pose, pace: f32, tied: f32) {
        let weight = step(0.7, 3.5, pace) * (1. - tied);
        if weight <= 0. || (self.swing == 0. && self.width == 0.) {
            return;
        }
        let stride = ((p[13][2] - p[17][2]) / 0.65).clamp(-1., 1.);
        for (arm, side) in [(5, 1.), (8, -1.)] {
            let shoulder = p[arm];
            for joint in &mut p[arm + 1..=arm + 2] {
                let [x, y, z] = sub(*joint, shoulder);
                let [z, y] = turn([z, y], side * weight * self.swing * stride);
                let [x, y] = turn([x, y], -side * weight * self.width);
                *joint = add(shoulder, [x, y, z]);
            }
        }
    }
}

// Only accumulate the difference from the physics clock while moving
// freely. Rejoin by the shortest phase path as the contact weights rise.
pub(super) fn phase(shift: f32, stride_delta: f32, rate: f32, tied: f32) -> f32 {
    let next = shift + stride_delta * (rate - 1.);
    (next - next.round()) * (1. - tied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vec::len;

    #[test]
    fn contact_and_standing_restore_the_reference_stride() {
        let quick = Style::player(15, 22);
        let long = Style::player(5, 22);
        assert!(quick.rate(4., 0.) > 1.04 && long.rate(4., 0.) < 0.97);
        for style in [quick, long] {
            assert_eq!(style.rate(4., 1.), 1.);
            assert_eq!(style.rate(0., 0.), 1.);
            assert_eq!(phase(0.48, 0.1, 1., 1.), 0.);
        }
        for i in [0, 11] {
            assert_eq!(Style::player(i, 22).rate(4., 0.), 1.);
        }
    }

    #[test]
    fn arm_drive_is_opposed_and_never_stretches_a_bone() {
        let mut rest = [[0.; 3]; 19];
        rest[13][2] = 0.32;
        rest[17][2] = -0.32;
        for (i, x) in [(5, 0.18), (8, -0.18)] {
            rest[i] = [x, 1.4, 0.];
            rest[i + 1] = [x, 1.15, 0.];
            rest[i + 2] = [x, 1., 0.20];
        }
        let quick = Style::player(15, 22);
        let mut p = rest;
        quick.arms(&mut p, 4., 1.);
        assert_eq!(p, rest);
        quick.arms(&mut p, 4., 0.);
        assert!(p[7][2] < rest[7][2] - 0.02 && p[10][2] > rest[10][2] + 0.02);
        for i in [5, 6, 8, 9] {
            assert!((len(sub(rest[i], rest[i + 1])) - len(sub(p[i], p[i + 1]))).abs() < 1e-6);
        }
        assert_eq!(&p[11..], &rest[11..]);
    }
}
