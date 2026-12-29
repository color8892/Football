//! Additional degrees of freedom during takeoff, shoulder contact and recovery.
//! Gravity acts on the launch velocity captured at toe-off, never on a new
//! estimate of stamina or run-up speed sampled partway through a jump.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Flight {
    pub(super) start: u32,
    pub(super) speed: f32,
    contested: bool,
}

impl Flight {
    pub(super) fn launch(start: u32, runner: &mut Runner, fitness: Fitness, support: f32) -> Self {
        let forward = runner.vel.dot(runner.face).max(0.);
        let extension = (0.85 + 0.15 * runner.balance) * (0.95 + 0.05 * support);
        let standing = 3.03 * fitness.capacity() * extension;
        // Redirect a fraction of the forward kinetic energy at the plant.
        // The upper limit keeps touchdown within the runner's 78-tick cycle.
        let transfer = (forward * forward * 0.095).min(3.18_f32.powi(2) - standing.powi(2));
        let speed = (standing * standing + transfer).sqrt();
        runner.vel -= runner.face * (forward - (forward * forward - transfer).max(0.).sqrt());
        Self {
            start,
            speed,
            contested: false,
        }
    }
}

impl Drive {
    pub(super) fn takeoff_speed(&self, fitness: Fitness) -> f32 {
        self.flight
            .map_or_else(|| 3.1 * fitness.capacity(), |f| f.speed)
    }

    pub(super) fn challenge(&mut self, dv: V, face: V, height_diff: f32, opponent: bool) -> bool {
        let Some(flight) = &mut self.flight else {
            return false;
        };
        // A shoulder below the point of impact has a larger pitch lever.
        // Offset contact on a shoulder also generates yaw around the spine.
        self.trunk.v += dv * (height_diff.clamp(-0.3, 0.3) * (0.12 / 0.061));
        let right = side(face);
        let lateral = dv.dot(right);
        let lever = right * (-0.19 * (lateral / 0.65).clamp(-1., 1.)) + face * 0.055;
        self.twist_rate += lever.cross(dv).y * (0.24 / 0.053);
        let first = opponent && !flight.contested;
        flight.contested |= opponent;
        first
    }

    pub(super) fn turn(&mut self) {
        if self.twist_rate == 0. && self.twist == 0. {
            return;
        }
        let rate = if self.air { 6. } else { 14. };
        self.twist_rate -= rate * (rate * self.twist + 1.55 * self.twist_rate) * DT;
        self.twist_rate = self.twist_rate.clamp(-5., 5.);
        self.twist += self.twist_rate * DT;
        if self.twist.abs() > 0.48 {
            self.twist = self.twist.clamp(-0.48, 0.48);
            self.twist_rate = 0.;
        }
    }
}

pub(super) fn height(drive: Option<&Drive>, fitness: Fitness, jump: Option<u32>, tick: u32) -> f32 {
    if let Some(f) = drive.and_then(|d| d.flight)
        && jump == Some(f.start)
    {
        let age = tick.saturating_sub(f.start) as f32 * DT;
        return (f.speed * age - 4.905 * age * age).max(0.);
    }
    fitness.lift(jump, tick)
}
