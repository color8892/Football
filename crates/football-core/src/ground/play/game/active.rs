//! Reduced-coordinate active ragdoll for outfield players. The runner owns
//! horizontal translation. Joint moments, knee compression and foot placement
//! are integrated before the ball sweep, even without a replay or renderer.
use super::*;

mod flight;
mod grounding;
mod landing;
use grounding::Grounding;

pub(super) fn lift(drive: Option<&Drive>, fitness: Fitness, jump: Option<u32>, tick: u32) -> f32 {
    flight::height(drive, fitness, jump, tick)
}

#[derive(Clone, Default, Debug, PartialEq, Serialize)]
pub struct Stats {
    pub impacts: u32,
    pub airborne_impacts: u32,
    pub steps: u32,
    pub falls: u32,
    pub stood_up: u32,
    pub interrupted: u32,
    pub landings: u32,
    pub recoils: u32,
    #[serde(skip_serializing_if = "zero")]
    pub impact_landings: u32,
    #[serde(skip_serializing_if = "zero")]
    pub single_foot_landings: u32,
    #[serde(skip_serializing_if = "zero")]
    pub landing_steps: u32,
}

fn zero(value: &u32) -> bool {
    *value == 0
}

#[derive(Serialize)]
pub(super) struct SampleDrive {
    player: usize,
    state: &'static str,
    support: f32,
    margin_m: f32,
    strength: f32,
    tilt: [f32; 3],
    neck: [f32; 3],
    compression_m: f32,
    weight: f32,
    opponent: Option<usize>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    roll: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    launch_mps: Option<f32>,
}

pub(super) fn mass(i: usize) -> f32 {
    68. + ((i * 13 + 5) % 19) as f32
}

// Equal opposite normal impulses. Neither jumper can push off an invisible
// floor. The split also applies to depenetration to keep the centroid fixed.
pub(super) fn collide(i: usize, j: usize, a: &mut Runner, b: &mut Runner) -> bool {
    let delta = b.pos - a.pos;
    let depth = duel::WIDTH - delta.length();
    if depth <= 0. {
        return false;
    }
    let n = delta.normalize_or(V::X);
    let closing = (a.vel - b.vel).dot(n).max(0.);
    let share = mass(j) / (mass(i) + mass(j));
    a.pos -= n * (depth * share);
    b.pos += n * (depth * (1. - share));
    a.vel -= n * (closing * share);
    b.vel += n * (closing * (1. - share));
    true
}

#[derive(Default, Clone, Copy)]
struct Motor {
    // Horizontal swing vector in radians, or metres for a hand.
    q: V,
    v: V,
}

impl Motor {
    fn step(&mut self, target: V, hz: f32, effort: f32, external: V, limit: f32) {
        let drive = ((target - self.q) * hz - self.v * 1.6) * hz;
        self.v += (drive.clamp_length_max(effort) + external) * DT;
        self.v = self.v.clamp_length_max(12.);
        self.q += self.v * DT;
        if self.q.length_squared() > limit * limit {
            let n = self.q.normalize();
            self.q = n * limit;
            self.v -= n * self.v.dot(n).max(0.);
        }
    }
}

#[derive(Clone, Copy, Default)]
enum Recovery {
    #[default]
    Free,
    Step {
        t: u32,
        leg: usize,
        offset: V,
    },
    Falling {
        dir: V,
    },
    Braced {
        dir: V,
        ticks: u32,
    },
    Rising,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Drive {
    trunk: Motor,
    neck: Motor,
    arms: [Motor; 2],
    // Vertical travel of the hip, positive down.
    drop: f32,
    speed: f32,
    disturbance: V,
    opponent: Option<usize>,
    load: f32,
    air: bool,
    support: f32,
    margin: f32,
    strength: f32,
    recovery: Recovery,
    flight: Option<flight::Flight>,
    grounding: Option<Grounding>,
    twist: f32,
    twist_rate: f32,
    momentum: Option<landing::Momentum>,
}

struct Input {
    runner: Runner,
    support: f32,
    fatigue: f32,
    grit: f32,
    airborne: bool,
    descent: f32,
    phase: Option<f32>,
    power: f32,
    can_fall: bool,
    full: bool,
    axis: V,
    /// Direction of the trunk in the swing.
    swing: V,
}

impl Drive {
    pub(super) fn down(&self) -> bool {
        matches!(
            self.recovery,
            Recovery::Falling { .. } | Recovery::Braced { .. } | Recovery::Rising
        )
    }

    fn impact(&mut self, i: usize, other: usize, dv: V, brace: f32) {
        // Contact high on the trunk. Only the angular component remains
        // here, as the pair solver has already updated centre velocity.
        let impulse = flat(dv) * mass(i);
        let turn = impulse * (0.31 * 0.24 / (mass(i) * 0.061)) * (1. - 0.52 * brace);
        self.trunk.v += turn;
        self.neck.v -= turn * 0.61;
        for arm in &mut self.arms {
            arm.v -= dv * 0.48;
        }
        self.disturbance = (self.disturbance + flat(dv)).clamp_length_max(7.);
        let load = (dv.length() * 0.32).min(1.);
        if load >= self.load {
            self.opponent = Some(other);
        }
        self.load = self.load.max(load);
    }

    pub(super) fn recoil(&mut self, i: usize, impulse: V, head: bool) {
        let angular = flat(impulse) * (0.24 / (mass(i) * 0.061));
        self.trunk.v += angular;
        if head {
            self.neck.v += flat(impulse) * (0.15 / 0.36);
        }
        self.load = self.load.max((impulse.length() / 22.).min(1.));
    }

    pub(super) fn neck_rate(&self) -> V {
        self.neck.v
    }

    pub(super) fn neck_speed(&self, normal: V) -> f32 {
        // Tangential speed at the skull. Used only for the contact readout.
        (self.neck.v.dot(normal) * 0.28).max(0.)
    }

    pub(super) fn foot_offset(&self, j: usize) -> V {
        if let Recovery::Step { t, leg, offset } = self.recovery
            && leg == j
        {
            let u = t as f32 / 30.;
            let swing = smooth(u * 2.);
            let reach = swing * (1. - smooth((u - 0.72) / 0.28));
            return offset * reach + UP * (0.26 * swing * (1. - swing));
        }
        V::ZERO
    }

    fn margin(&self, r: Runner, plant: Option<landing::Plant>) -> (f32, V) {
        // Extrapolate residual COM motion relative to the intended run.
        // Use the supporting ankle segment plus a boot-sized contact patch.
        let mut capture = self.trunk.q * 0.35 + (self.disturbance + self.trunk.v * 0.20) * 0.19;
        if let Some(plant) = plant {
            // Replace the usual angular extrapolation with the measured
            // contact moment at landing. Preserve the translation and lean.
            capture += plant.offset - self.trunk.v * (0.20 * 0.19 * plant.severity);
        }
        let toes = [0, 1].map(|j| r.toes[j] + self.foot_offset(j));
        let ankle = |j: usize| flat(toes[j] - r.pos) - r.face * 0.11;
        let mut a = ankle(0);
        let mut b = ankle(1);
        let down = plant.map_or_else(|| toes.map(|toe| toe.y <= FLOOR + 0.045), |p| p.down);
        if self.support <= 0.001 || !down[0] && !down[1] {
            return (-capture.length(), capture);
        }
        if !down[0] {
            a = b;
        }
        if !down[1] {
            b = a;
        }
        let span = b - a;
        let t = ((capture - a).dot(span) / span.length_squared().max(1e-6)).clamp(0., 1.);
        let miss = capture - a.lerp(b, t);
        (0.065 + 0.065 * self.support - miss.length(), miss)
    }

    fn step(&mut self, mut cmd: Input, stats: &mut Stats) -> f32 {
        let r = cmd.runner;
        let pending = self.momentum.is_some();
        let plant = self.touchdown(&cmd, stats);
        if let Some(p) = plant {
            cmd.support = if p.down == [true; 2] { 1. } else { 0.5 };
        }
        self.support = cmd.support;
        self.strength =
            ((1. - 0.38 * cmd.fatigue) * cmd.grit * (0.65 + 0.35 * r.balance)).clamp(0.35, 1.15);
        let landing = self.air && !cmd.airborne;
        self.air = cmd.airborne;
        if landing && cmd.descent > 0. {
            stats.landings += 1;
            self.speed += cmd.descent * 0.53 * (1. + 0.25 * cmd.fatigue);
            self.trunk.v += r.face * (0.27 * cmd.descent);
            self.load = self.load.max(0.48);
        }
        let (margin, miss) = self.margin(r, plant);
        self.margin = margin;
        let loss = plant.map_or(0., |p| {
            // Only unrecoverable overhang at a supported landing costs
            // balance. A clean jump has no recorded angular impulse.
            (-margin * 0.36).clamp(0., 0.19) * p.severity / self.strength.max(0.70)
        });
        let falling = self.down();
        let capacity = self.strength * (0.22 + 0.17 * cmd.support);
        if !falling
            && !self.air
            && (!pending || plant.is_some())
            && cmd.can_fall
            && (self.load > 0.17 || plant.is_some())
        {
            // Mild contact is caught with a step. A landing has already
            // spent part of the available leg extension on the descent.
            let limit = if landing || plant.is_some() {
                1.25
            } else {
                3.9
            };
            if -margin > capacity && r.balance - loss < 0.40 && self.disturbance.length() > limit {
                let dir = miss.normalize_or(r.face);
                self.recovery = Recovery::Falling { dir };
                if cmd.full {
                    self.grounding = Some(Grounding::new(dir, r));
                }
                stats.falls += 1;
            } else if margin < -0.085
                && self.disturbance.length() > 0.5
                && matches!(self.recovery, Recovery::Free)
            {
                self.recovery = if let Some(p) = plant {
                    stats.landing_steps += 1;
                    p.recovery(r, miss)
                } else {
                    let leg = usize::from(miss.dot(side(r.face)) < 0.);
                    Recovery::Step {
                        t: 0,
                        leg,
                        offset: miss.clamp_length_max(0.21),
                    }
                };
                stats.steps += 1;
            }
        }
        if self.air && matches!(self.recovery, Recovery::Step { .. }) {
            self.recovery = Recovery::Free;
        }
        let mut lean = -(self.disturbance * 0.058).clamp_length_max(0.18) * cmd.support;
        let mut neck = V::ZERO;
        let mut strength = self.strength;
        let mut knee = 0.;
        let mut gravity = 0.;
        match self.recovery {
            Recovery::Falling { dir } | Recovery::Braced { dir, .. } => {
                // Loss of leg support, then flexion at hip and spine.
                gravity = 9.81;
                knee = 0.68;
                strength = 0.48;
                lean = dir * 1.45;
                neck = -dir * 0.18;
                if let Some(g) = &mut self.grounding {
                    let braced = matches!(self.recovery, Recovery::Braced { .. });
                    let bearing = g.lean(r, braced, self.strength);
                    lean = bearing * 1.45;
                    neck = -bearing * 0.24;
                }
            }
            Recovery::Step { t, leg, offset } => {
                self.recovery = if t >= 30 {
                    Recovery::Free
                } else {
                    Recovery::Step {
                        t: t + 1,
                        leg,
                        offset,
                    }
                };
            }
            Recovery::Rising => {
                lean = self.trunk.q * 0.55;
            }
            Recovery::Free => {}
        }
        if !self.down()
            && let Some(t) = cmd.phase
        {
            // Wind up before the expected meeting time, reverse the motor
            // slightly early so angular velocity peaks around contact.
            let load = smooth((t + 0.23) / 0.11) * (1. - smooth((t + 0.065) / 0.05));
            let send = smooth((t + 0.065) / 0.05) * (1. - smooth((t - 0.04) / 0.14));
            let pulse = (send - load) * cmd.power;
            neck += cmd.axis * (0.27 * pulse);
            lean += cmd.swing * (0.10 * pulse);
        }
        self.turn();
        let old_v = self.trunk.v;
        let frequency = if self.down() {
            10.
        } else {
            9. + 8. * cmd.support
        };
        self.trunk.step(
            lean,
            frequency * strength.sqrt(),
            155. * strength,
            V::ZERO,
            if self.down() { 1.52 } else { 0.39 },
        );
        let coupling = -(self.trunk.v - old_v) * (0.65 / DT);
        self.neck
            .step(neck, 32. * strength.sqrt(), 400. * strength, coupling, 0.32);
        let lift = self.load * 0.14;
        for (j, arm) in self.arms.iter_mut().enumerate() {
            let guard = side(r.face) * sign(j) * lift + UP * lift - self.trunk.q * 0.12;
            arm.step(guard, 15., 65. * strength, V::ZERO, 0.27);
        }
        // Compliant leg extension. During collapse the ground absorbs
        // downward velocity, then the planted arm and legs restore posture.
        let rate = if self.down() { 7. } else { 15. };
        let force = ((knee - self.drop) * rate * rate - self.speed * rate * 1.5)
            .clamp(-32. * strength, 18. * strength);
        self.speed += (force + gravity) * DT;
        self.drop += self.speed * DT;
        if self.drop < 0. {
            self.drop = 0.;
            self.speed = self.speed.max(0.);
        }
        if self.drop >= 0.66 {
            self.drop = 0.66;
            self.speed = self.speed.min(0.);
            if let Recovery::Falling { dir } = self.recovery {
                self.recovery = Recovery::Braced { dir, ticks: 0 };
            }
        }
        if let Recovery::Braced { dir, ticks } = self.recovery {
            self.recovery = if ticks >= 24
                && self.disturbance.length() < 0.6
                && self.grounding.is_none_or(|g| !g.moving())
            {
                Recovery::Rising
            } else {
                Recovery::Braced {
                    dir,
                    ticks: ticks + 1,
                }
            };
        }
        if matches!(self.recovery, Recovery::Rising)
            && self.drop < 0.025
            && self.trunk.q.length() < 0.10
        {
            self.recovery = Recovery::Free;
            self.grounding = None;
            stats.stood_up += 1;
        }
        if self.grounding.is_some() && matches!(self.recovery, Recovery::Braced { .. }) {
            let mut rig = Rig::runner_pose(r, "player", "recover", 0.015);
            // Use the moving shoulder as a reach bound, before the palm lock.
            Self {
                grounding: None,
                ..*self
            }
            .apply(&mut rig);
            if let Some(g) = &mut self.grounding {
                g.update(&rig);
            }
        }
        self.disturbance *= 1. - DT * (if self.air { 1.8 } else { 6. + 5. * cmd.support });
        self.load *= 1. - 4. * DT;
        if self.load < 0.01 {
            self.opponent = None;
        }
        loss
    }

    fn weight(&self) -> f32 {
        if self.down() {
            return 1.;
        }
        (self.load * 1.8 + self.drop * 4. + self.trunk.q.length() * 2. + self.neck.q.length() * 2.)
            .min(1.)
    }

    pub(super) fn apply(&self, rig: &mut Rig) {
        if self.weight() == 0. && matches!(self.recovery, Recovery::Free) {
            return;
        }
        let hip = rig.points[2];
        let chest = rig.points[1];
        let mut spine = Rotation::from_scaled_axis(UP.cross(self.trunk.q));
        if self.twist != 0. {
            spine *= Rotation::from_rotation_y(self.twist);
        }
        let neck = Rotation::from_scaled_axis(UP.cross(self.neck.q));
        let sink = self.drop.min((hip.y - 0.19).max(0.));
        rig.points[2] -= UP * sink;
        rig.points[1] = rig.points[2] + spine * (chest - hip);
        rig.points[0] = rig.points[1] + spine * (neck * (rig.points[0] - chest));
        for j in 0..2 {
            let hand = rig.points[1] + spine * (rig.points[5 + j] - chest) + self.arms[j].q;
            let plant = rig.points[1] + side(rig.face) * sign(j) * 0.24 + self.trunk.q * 0.12;
            let palm = flat(plant) + UP * 0.068;
            let w = smooth((sink - 0.32) / 0.31);
            rig.points[5 + j] = hand.lerp(palm, w);
            rig.points[5 + j].y = rig.points[5 + j].y.max(0.068);
            rig.points[3 + j] += self.foot_offset(j);
        }
        if let Some(g) = self.grounding {
            g.pose(rig, sink);
        }
        if self.down() {
            rig.phase = if matches!(self.recovery, Recovery::Rising) {
                "body_rise"
            } else {
                "body_fall"
            };
        }
    }

    fn sample(&self, player: usize) -> Option<SampleDrive> {
        let weight = self.weight();
        let state = match self.recovery {
            Recovery::Falling { .. } => "fall",
            Recovery::Braced { .. } => "brace",
            Recovery::Rising => "rise",
            Recovery::Step { .. } => "step",
            Recovery::Free if self.air => "air",
            Recovery::Free if weight > 0.01 => "balance",
            _ => return None,
        };
        Some(SampleDrive {
            player,
            state,
            support: self.support,
            margin_m: self.margin,
            strength: self.strength,
            tilt: self.trunk.q.to_array(),
            neck: self.neck.q.to_array(),
            compression_m: self.drop,
            weight,
            opponent: self.opponent,
            roll: matches!(self.recovery, Recovery::Braced { .. })
                && self.grounding.is_some_and(|g| g.roll()),
            launch_mps: self.flight.filter(|_| self.air).map(|f| f.speed),
        })
    }
}

impl Match {
    pub(super) fn body_impact(&mut self, i: usize, other: usize, dv: V) {
        if dv.length_squared() < 0.12 * 0.12 {
            return;
        }
        let airborne = self.jump_height(i) > 0.;
        let support = if airborne { 0. } else { self.brace(i) };
        let before = (self.drives[i].trunk.v, self.drives[i].twist_rate);
        self.drives[i].impact(i, other, dv, support);
        if airborne && self.full_physics {
            let diff = self.jump_height(other) - self.jump_height(i);
            let opponent = i / self.field.n != other / self.field.n;
            if self.drives[i].challenge(dv, self.players[i].face, diff, opponent) {
                self.data.mechanics.full.as_mut().unwrap().contested_jumps += 1;
            }
        }
        if airborne && self.contact_physics {
            let drive = &mut self.drives[i];
            drive.record_turn(drive.trunk.v - before.0, drive.twist_rate - before.1);
        }
        let stats = self.data.mechanics.active.get_or_insert_default();
        stats.impacts += 1;
        stats.airborne_impacts += u32::from(airborne);
    }

    // A standing player without a planned cross can still read a ball
    // approaching the forehead. Estimate time to closest horizontal pass.
    fn standing_meet(&self, i: usize, ball: V) -> Option<f32> {
        let r = self.players[i];
        if !self.can_head(i, ball) || flat(ball - r.pos).length_squared() > 16. {
            return None;
        }
        let v = flat(self.sight.1 - r.vel);
        if v.length_squared() < 4. {
            return None;
        }
        let d = flat(ball - r.pos) - r.face * 0.11;
        let t = -d.dot(v) / v.length_squared();
        let y = ball.y + self.sight.1.y * t - 4.905 * t * t;
        ((0.0..0.23).contains(&t) && (d + v * t).length() < 0.38 && (1.33..1.91).contains(&y))
            .then_some(-t)
    }

    pub(super) fn reset_drives(&mut self) {
        if let Some(stats) = self.data.mechanics.active.as_mut() {
            stats.interrupted += self.drives.iter().filter(|d| d.down()).count() as u32;
        }
        self.drives.fill(Drive::default());
    }

    pub(super) fn advance_drives(&mut self, ball: V) {
        for i in 0..self.drives.len() {
            let approach = self.approach_for(i);
            if i.is_multiple_of(self.field.n)
                || self.field.gone(i)
                || approach.is_some_and(aerial::Approach::diving)
            {
                if self.drives[i].down() {
                    self.data
                        .mechanics
                        .active
                        .get_or_insert_default()
                        .interrupted += 1;
                }
                self.drives[i] = Drive::default();
                continue;
            }
            // After the whistle only finish reactions already in progress.
            // Nobody should begin a header, a fall or a new chase.
            let stopped = self.halt.is_some();
            if self.full_physics {
                if self.jump[i].is_none() {
                    self.drives[i].flight = None;
                } else if self.jump[i] == Some(self.tick)
                    && self.drives[i].flight.is_none_or(|f| f.start != self.tick)
                {
                    let support = self.brace(i);
                    self.drives[i].momentum = None;
                    self.drives[i].flight = Some(flight::Flight::launch(
                        self.tick,
                        &mut self.players[i],
                        self.data.fitness[i],
                        support,
                    ));
                }
            }
            let phase = if stopped {
                None
            } else {
                self.jump[i]
                    .map(|s| (self.tick - s) as f32 * DT - 0.30)
                    .or_else(|| {
                        approach
                            .filter(|a| a.attempt.choice == aerial::Choice::Stand)
                            .map(|a| (self.tick as i64 - a.attempt.meet as i64) as f32 * DT)
                    })
                    .or_else(|| self.standing_meet(i, ball))
            };
            let phase = if self.contact_physics && phase.is_some() {
                self.neck_phase(i, ball, phase)
            } else {
                phase
            };
            let air = self.jump_height(i) > 0.;
            if phase.is_none()
                && !self.drives[i].air
                && self.drives[i].load < 0.001
                && matches!(self.drives[i].recovery, Recovery::Free)
                && self.drives[i].weight() < 0.001
            {
                self.drives[i] = Drive::default();
                continue;
            }
            let r = self.players[i];
            let support = if air { 0. } else { self.brace(i) };
            let axis = if self.full_physics && phase.is_some() {
                self.neck_axis(i, ball)
            } else {
                r.face
            };
            let cmd = Input {
                runner: r,
                support,
                swing: if self.aerial(i / self.field.n, aerial::contest::TRUNK) {
                    axis.normalize_or(r.face)
                } else {
                    r.face
                },
                airborne: air,
                descent: self.jump[i].map_or(0., |start| {
                    (9.81 * (self.tick - start) as f32 * DT
                        - self.drives[i].takeoff_speed(self.data.fitness[i]))
                    .clamp(0., 3.2)
                }),
                fatigue: self.data.fitness[i].fatigue(),
                grit: self.skills[i].grit,
                phase,
                power: if phase.is_some() {
                    self.head_snap(i, ball) / 7.
                } else {
                    0.
                },
                axis,
                full: self.full_physics,
                can_fall: !stopped
                    && self.owner != Some(i)
                    && self.trial.is_none_or(|t| t.0 != i)
                    && self.strike.is_none_or(|s| s.0 != i)
                    && (approach.is_none() || self.full_physics && self.jump[i].is_some())
                    && self.tick >= self.recovery[i],
            };
            let body = &mut self.drives[i];
            let was_down = body.down();
            let falling = matches!(body.recovery, Recovery::Falling { .. });
            let loss = body.step(cmd, self.data.mechanics.active.get_or_insert_default());
            if falling
                && matches!(body.recovery, Recovery::Braced { .. })
                && body.grounding.is_some_and(|g| g.roll())
            {
                self.data.mechanics.full.as_mut().unwrap().rolls += 1;
            }
            // Control and contact eligibility are restored by actual recovery,
            // not an animation length. Never shorten a tackle lockout.
            if stopped {
                continue;
            }
            if body.down() {
                self.recovery[i] = self.recovery[i].max(self.tick + 2);
                self.players[i].balance = self.players[i].balance.min(0.45);
                self.jump[i] = None;
                if self.volley.is_some_and(|(k, _)| k == i) {
                    self.volley = None;
                }
            } else if was_down {
                self.players[i].balance = self.players[i].balance.max(0.52);
            } else if matches!(body.recovery, Recovery::Step { .. }) {
                self.players[i].balance =
                    (r.balance + DT * (body.margin * 1.8).clamp(-0.6, 0.18)).clamp(0., 1.);
            }
            if loss > 0. {
                self.players[i].balance = (self.players[i].balance - loss).max(0.);
            }
        }
    }

    pub(super) fn drive_samples(&self) -> Vec<SampleDrive> {
        self.drives
            .iter()
            .enumerate()
            .filter_map(|(i, d)| d.sample(i))
            .collect()
    }
}

#[cfg(test)]
mod tests;
