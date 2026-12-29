//! A finite correction on top of the selected clip. Foot planting and the
//! physics weights are applied afterwards, so they always have final say.
use super::{Bank, JOINTS, Pose, Stride, level};
use crate::vec::{V3, add, len, mul, sub};

const TRUNK: usize = 10;
const LEGS: usize = 6;
const ZERO: Pose = [[0.; 3]; JOINTS];

pub(super) struct Blend {
    pub(super) off: Pose,
    prior: Pose,
    // Residuals in local metres. The final entry stays at zero.
    path: [Pose; TRUNK + 1],
    age: usize,
}

// A bad velocity estimate must not fling a limb out on a switch. Bound
// each tangent to 22 cm per replay frame before fitting the cubic.
fn tangent(delta: V3) -> V3 {
    const LIMIT: f32 = 0.22;
    mul(delta, LIMIT / len(delta).max(LIMIT))
}

impl Blend {
    pub(super) fn new() -> Self {
        Self {
            off: ZERO,
            prior: ZERO,
            path: [ZERO; TRUNK + 1],
            age: TRUNK,
        }
    }

    pub(super) fn jump(
        &mut self,
        bank: &Bank,
        prior: f32,
        from: f32,
        to: usize,
        mut rate: f32,
        gait: &[Stride],
    ) {
        let a = level(bank, prior);
        let b = level(bank, from);
        let last = bank.clips[bank.clip_of[to] as usize].range.end - 1;
        let mut at = to as f32;
        let future = std::array::from_fn(|f| {
            let pose = level(bank, at);
            if let Some(step) = gait.get(f) {
                rate = step.advance(&bank.frames[at.round() as usize], rate).0;
            }
            at = (at + rate).min(last as f32);
            pose
        });
        self.bridge(&a, &b, &future);
    }

    fn bridge(&mut self, prior: &Pose, from: &Pose, future: &[Pose; TRUNK + 2]) {
        for k in 0..JOINTS {
            // Match the motion actually displayed, even if a previous
            // transition is interrupted halfway through its recovery.
            let a = add(from[k], self.off[k]);
            let va = tangent(sub(a, add(prior[k], self.prior[k])));
            // Rejoin the recorded legs sooner, before the next footfall.
            let end = if k >= 11 { LEGS } else { TRUNK };
            let b = future[end][k];
            let vb = tangent(sub(future[end + 1][k], b));
            let span = end as f32;
            for (f, frame) in future.iter().enumerate().take(end) {
                // Cubic Hermite bridge with both endpoint velocities. Keep
                // only the residual over the time-scaled target clip.
                let u = f as f32 / span;
                let q = u * u * (3. - 2. * u);
                let p = add(
                    add(mul(a, 1. - q), mul(b, q)),
                    add(
                        mul(va, span * u * (1. - u) * (1. - u)),
                        mul(vb, -span * u * u * (1. - u)),
                    ),
                );
                self.path[f][k] = sub(p, frame[k]);
            }
        }
        self.age = 0;
        self.off = self.path[0];
    }

    pub(super) fn step(&mut self) {
        self.prior = self.off;
        self.age = (self.age + 1).min(TRUNK);
        self.off = self.path[self.age];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(x: f32) -> Pose {
        [[x, 0., 0.]; JOINTS]
    }

    #[test]
    fn switching_into_a_sprint_meets_the_time_scaled_wrist() {
        let mut bank = Bank::parse(&crate::tests::library()).unwrap();
        // The wrist will have completed this swing before the bridge ends.
        // A constant-rate forecast would still have it raised at frame 10.
        for (i, frame) in bank.frames.iter_mut().take(20).enumerate() {
            frame.vel = [0., 2.];
            frame.phase = 0.;
            frame.pose[7][0] = if (8..=11).contains(&i) { 0.12 } else { 0. };
        }
        let sprint = Stride {
            pace: 6.,
            cadence: 1.,
            strides: 0.25,
        };
        let mut blend = Blend::new();
        blend.jump(&bank, 0., 0., 0, 1., &[sprint; TRUNK + 1]);
        let (mut at, mut rate) = (0_f32, 1.);
        for _ in 0..=TRUNK {
            let wrist = level(&bank, at)[7][0] + blend.off[7][0];
            assert!(wrist.abs() < 1e-5, "frame {at}: {wrist}");
            rate = sprint.advance(&bank.frames[at.round() as usize], rate).0;
            at += rate;
            blend.step();
        }
        assert_eq!(blend.off, ZERO);
    }

    #[test]
    fn a_steady_swing_survives_a_second_switch_and_rejoins_exactly() {
        let mut blend = Blend::new();
        // The new wrist starts far away but meets the old swing after 10
        // frames with the same velocity. Hold it still until that meeting.
        let mut target = [pose(0.2); TRUNK + 2];
        target[TRUNK + 1] = pose(0.22);
        blend.bridge(&pose(-0.02), &ZERO, &target);
        for f in 0..=4 {
            assert!((target[0][7][0] + blend.off[7][0] - f as f32 * 0.02).abs() < 1e-5);
            if f != 4 {
                blend.step();
            }
        }
        // The recording is static here. Only the residual has velocity.
        let mut next = [pose(-0.1); TRUNK + 2];
        next[TRUNK] = pose(0.28);
        next[TRUNK + 1] = pose(0.30);
        blend.bridge(&target[3], &target[4], &next);
        for (f, frame) in next.iter().enumerate() {
            assert!((frame[7][0] + blend.off[7][0] - (0.08 + f as f32 * 0.02)).abs() < 1e-5);
            if f >= LEGS {
                assert_eq!(blend.off[13], [0.; 3]);
            }
            if f >= TRUNK {
                assert_eq!(blend.off, ZERO);
            }
            blend.step();
        }
    }

    #[test]
    fn stationary_retarget_has_no_overshoot_or_infinite_tail() {
        let mut blend = Blend::new();
        let next = [pose(-0.4); TRUNK + 2];
        blend.bridge(&pose(0.2), &pose(0.2), &next);
        let mut last = blend.off[7][0];
        for _ in 0..TRUNK * 2 {
            blend.step();
            let here = blend.off[7][0];
            assert!((0.0..=last).contains(&here));
            last = here;
        }
        assert_eq!(blend.off, ZERO);
        assert!(len(tangent([1., 1., 1.])) < 0.221);
    }
}
