use super::*;

/// Two time scales: repeat-sprint recovery and accumulated match load.
/// These are game parameters, not physiological measurements.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Fitness {
    pub energy: f32,
    pub burst: f32,
    pub metres: f64,
    pub sprint_m: f64,
    pub jumps: u32,
}
impl Default for Fitness {
    fn default() -> Self {
        Self {
            energy: 1.,
            burst: 1.,
            metres: 0.,
            sprint_m: 0.,
            jumps: 0,
        }
    }
}
impl Fitness {
    pub(super) fn capacity(self) -> f32 {
        0.52 + 0.27 * self.energy + 0.21 * self.burst
    }
    /// Closing down costs more than the distance covered: short steps, turns
    /// and duels. Roughly fifteen seconds of it empties the sprint reserve.
    pub(super) fn press(&mut self) {
        self.burst = (self.burst - DT * 0.06).max(0.);
    }
    /// Standing start after a pushed ball: one is cheap, a string of them not.
    pub(super) fn explode(&mut self) {
        self.burst = (self.burst - 0.15).max(0.);
    }
    pub(super) fn rest(&mut self, half: bool) {
        self.burst = if half {
            1.
        } else {
            (self.burst + 0.04).min(1.)
        };
        if half {
            self.energy = (self.energy + 0.065).min(1.);
        }
    }
    pub(super) fn step(&mut self, speed: f32, accel: f32, jump: bool) {
        let metres = (speed * DT) as f64;
        self.metres += metres;
        if speed > 5.5 {
            self.sprint_m += metres;
        }
        let sprint = ((speed - 4.) / 3.).clamp(0., 1.);
        let effort = (speed / 4.).powi(2) + 0.28 * (accel / 10.).min(1.);
        self.energy = (self.energy - DT * (effort * 0.00015 + 0.00022 * sprint)).max(0.);
        self.burst =
            (self.burst + DT * (0.038 * (1. - speed / 4.).max(0.) - 0.092 * sprint)).clamp(0., 1.);
        if jump {
            self.jumps += 1;
            self.burst = (self.burst - 0.08).max(0.);
            self.energy = (self.energy - 0.001).max(0.);
        }
    }
}
