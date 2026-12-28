use super::*;

/// Seeded execution error for kicks. Seed 0 disables it, so unseeded matches
/// stay exactly deterministic. The spreads are game parameters, not measurements.
#[derive(Clone, Copy)]
pub(super) struct Noise {
    pub seed: u32,
    state: u64,
}
const ANGLE: f32 = 0.026;
const POWER: f32 = 0.025;

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            state: seed as u64,
        }
    }
    // SplitMix64. No dependency, and identical on every platform.
    pub fn uniform(&mut self) -> f32 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
    // Sum of uniforms: zero mean, unit variance, bounded at three deviations.
    fn bell(&mut self) -> f32 {
        2. * (0..3).map(|_| self.uniform() - 0.5).sum::<f32>()
    }
    /// Extra error in the height of a rehearsed shot at goal, m/s.
    pub fn lift(&mut self) -> f32 {
        if self.seed == 0 {
            0.
        } else {
            self.bell() * 1.05
        }
    }
    /// Error of a penalty, more of it for a riskier one.
    pub fn aim(&mut self, dir: V, lift: f32, risk: f32) -> (V, f32) {
        if self.seed == 0 {
            return (dir, lift);
        }
        let turn = Rotation::from_rotation_y(self.bell() * ANGLE * risk);
        (turn * dir, lift + self.bell() * 0.6 * (0.5 + risk))
    }
    /// Direction and speed after a small, unbiased execution error.
    pub fn kick(&mut self, dir: V, speed: f32) -> (V, f32) {
        if self.seed == 0 {
            return (dir, speed);
        }
        let turn = Rotation::from_rotation_y(self.bell() * ANGLE);
        (turn * dir, speed * (1. + self.bell() * POWER))
    }
}
