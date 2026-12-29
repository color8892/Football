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

impl Pitch {
    // Synthetic, mirrored shirt profiles until player records carry a foot
    // preference. Substitutes inherit that slot. Toe 0 lies along side(face).
    fn preferred_boot(self, i: usize) -> usize {
        match (self.n, i % self.n) {
            (11, 4 | 7 | 10) | (7, 2 | 5) => 0,
            _ => 1,
        }
    }
}

impl Match {
    /// Extra angular dispersion for an open-play strike. The usual kick noise,
    /// approach bias, fitness and boot impulse are applied separately.
    pub(super) fn shot_execution(
        &self,
        i: usize,
        p: V,
        dir: V,
        speed: f32,
        lift: f32,
        foot: usize,
    ) -> (V, f32, f32) {
        if !self.realism_pass && self.noise.seed == 0 {
            return (dir, speed, lift);
        }
        let r = self.players[i];
        let team = i / self.field.n;
        let goal = self.field.dir(team) * self.field.z - flat(p);
        let oblique = goal.x.abs() / goal.length().max(0.5);

        // Project the nearest challenge over the next 120 ms. Use the
        // closest point on the relative path, including an opponent diving in.
        let clearance = self
            .field
            .ids(1 - team)
            .map(|j| {
                let rival = self.players[j];
                let gap = rival.pos - r.pos;
                let rel = rival.vel - r.vel;
                let t = (-gap.dot(rel) / rel.length_squared().max(0.01)).clamp(0., 0.12);
                (gap + rel * t).length()
            })
            .fold(3., f32::min);
        let pressure = ((3. - clearance) / 2.4).min(1.);
        let lateral = (side(dir).dot(r.vel).abs() / 7.).min(1.);
        let unstable = 1. - r.balance.clamp(0., 1.);
        let support = 1. - self.plant_quality_for(i, dir, foot).clamp(0., 1.);

        // Radians (one standard deviation). A clean central 12 m attempt
        // adds about 0.48 m sideways and 0.36 m vertically at the goal line.
        // The narrow angle and lateral run mainly affect yaw. Lost support
        // makes the height of the instep contact less repeatable.
        let yaw_sd = (0.040
            + 0.063 * pressure
            + 0.045 * oblique
            + 0.047 * lateral
            + 0.044 * unstable
            + 0.020 * support)
            .min(0.16);
        let pitch_sd = (0.030
            + 0.041 * pressure
            + 0.018 * oblique
            + 0.025 * lateral
            + 0.052 * unstable
            + 0.035 * support)
            .min(0.13);
        let (yaw_sd, pitch_sd, speed, lift) = if self.realism_pass {
            // Harder swings trade contact precision for range. A ball on
            // the far side of the standing leg also shortens the backswing.
            let effort = ((goal.length() - 8.) / 12.).clamp(0., 1.);
            let weak = if foot == self.field.preferred_boot(i) {
                0.
            } else {
                1.
            };
            let across = (flat(p) - r.pos).dot(side(r.face)) * sign(foot);
            let crossed = (-across / 0.30).clamp(0., 1.);
            let turned = (1. - dir.dot(r.face)).clamp(0., 1.);
            let awkward = (0.65 * crossed + 0.65 * turned).min(1.);
            let rushed = 0.5 * (pressure + support);
            // Transfer describes lost swing speed only. The ankle still
            // resolves the effective mass, impact angle and actual impulse.
            let transfer =
                1. - weak * (0.06 + 0.05 * effort) - 0.09 * awkward - 0.05 * rushed * effort;
            // Model the standard deviation of the strike point on the ball
            // in metres. For small offsets d, the face normal tilts by d/R.
            // Combine independent errors in quadrature with the approach
            // variance above, then sample one rotation, never a second kick.
            let miss =
                0.010 * effort + 0.006 * weak + 0.005 * awkward + 0.004 * rushed + 0.003 * oblique;
            let yaw = yaw_sd.hypot(miss / R).min(0.21);
            let pitch = pitch_sd.hypot(0.76 * miss / R).min(0.16);
            (yaw, pitch, speed * transfer, lift * transfer)
        } else {
            (yaw_sd, pitch_sd, speed, lift)
        };
        // Seed zero keeps deterministic mechanical losses but no jitter.
        if self.noise.seed == 0 {
            return (dir, speed, lift);
        }
        // A private stream leaves draws for subsequent kicks unchanged.
        let mut draw = self.noise;
        draw.state ^= 0x5348_4f54_4149_4d00 ^ (u64::from(self.tick) << 16) ^ i as u64;
        let yaw = draw.bell() * yaw_sd;
        let pitch = draw.bell() * pitch_sd;
        let (sin, cos) = pitch.sin_cos();
        // Rotate the velocity, conserving its magnitude. Downward misses
        // bounce off the turf through the same contact solver as other kicks.
        (
            Rotation::from_rotation_y(yaw) * dir,
            speed * cos - lift * sin,
            lift * cos + speed * sin,
        )
    }
}

#[cfg(test)]
mod tests;
