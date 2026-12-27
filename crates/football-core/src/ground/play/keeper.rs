use super::*;

pub(super) struct Keeper {
    launch: Option<(u32, f32)>,
    root: V,
    target: V,
    hands: V,
    ready: Option<u32>,
    attach: Option<V>,
}
impl Keeper {
    pub fn new(c: Config) -> Self {
        let root = V::new(
            c.mirror() * c.offset * if c.aerial() { 0. } else { 1. },
            0.,
            -7.18,
        );
        let hands = root + V::new(0., 1.03, 0.51);
        Self {
            launch: None,
            root,
            hands,
            target: hands,
            ready: None,
            attach: None,
        }
    }
    pub fn step(&mut self, c: Config, tick: u32, p: V, v: V, r: &mut Report) -> Rig {
        let t = tick as f32 * DT;
        // React to observed changes of direction, including the header. Never
        // use the eventual goal coordinates or future simulation samples.
        if let Some(e) = r.events.iter().rev().find(|e| e.role != "pitch")
            && e.role != "keeper"
            && self.ready.is_none_or(|ready| e.tick > ready)
        {
            self.ready = Some(e.tick);
        }
        let since = self
            .ready
            .map_or(-1., |frame| t - frame as f32 * DT - c.reaction_ms * 0.001);
        // A fresh attempt after a parry can be saved again, subject to
        // recovery and the reaction delay for the new strike.
        let last = r
            .events
            .iter()
            .rev()
            .find(|e| e.role == "keeper")
            .filter(|e| self.ready.is_none_or(|start| start <= e.tick) || t - e.time_s < 0.4);
        let after = last.map_or(-1., |e| t - e.time_s);
        let active = !r.held && since >= 0. && after < 0. && r.goal_tick.is_none();
        if active {
            r.reaction_tick.get_or_insert(tick);
            let advance = match c.scene {
                "punch" | "claim" => 1.12,
                "rush" => 2.65,
                _ => 0.,
            };
            let z = (-7.18 + advance).min(p.z - 0.52);
            self.root.z += (z - self.root.z).clamp(0., 6.8 * DT);
            if v.z < -0.2 && p.z > self.root.z + 0.40 && (p.z - self.root.z - 0.51) < -v.z * 1.1 {
                let dt = ((p.z - self.root.z - 0.51) / (-v.z)).clamp(0., 0.85);
                let projected = p + v * dt - UP * (4.905 * dt * dt);
                self.target = V::new(
                    projected.x.clamp(-4., 4.),
                    projected.y.clamp(0.17, 2.39),
                    self.root.z + 0.51,
                );
            }
        }
        let recovering = after > 0.24 || r.goal_tick.is_some();
        if recovering {
            self.target = V::new(self.root.x, 1.05, self.root.z + 0.51);
        }
        let displacement = self.target.x - self.root.x;
        if active || recovering {
            self.root.x += displacement.clamp(-4.6 * DT, 4.6 * DT);
            self.hands += (self.target - self.hands).clamp_length_max(if recovering {
                2.6 * DT
            } else {
                7.8 * DT
            });
        }
        let dx = (self.hands.x - self.root.x).clamp(-0.9, 0.9);
        if self.launch.is_some_and(|(start, _)| tick - start > 166) {
            self.launch = None;
        }
        if active && displacement.abs() > 1.6 && self.launch.is_none() {
            self.launch = Some((tick, displacement.signum()));
        }
        let (age, dir) = self
            .launch
            .map_or((-1., 0.), |(start, dir)| ((tick - start) as f32 * DT, dir));
        let extension = window(age, 0., 1.38, 0.40);
        let flight = window(age, 0.04, 0.65, 0.28);
        let lean = dx * 0.72;
        let low = (1.08 - self.hands.y).clamp(0., 0.9);
        let lift = (self.hands.y - 1.66).max(0.);
        let hip = self.root
            + V::new(
                0.,
                (0.83 - low * 0.61 + lift - 0.58 * (extension - flight)).max(0.23),
                0.,
            );
        let tilt = (lean + low * 0.65 * c.mirror()) * (1. - extension) + dir * extension * 1.26;
        let head = hip + V::new(tilt.sin(), tilt.cos(), 0.12) * 0.77;
        let toes = std::array::from_fn(|i| {
            self.root
                + V::new(
                    sign(i) * (0.23 - 0.14 * extension) - dir * 0.52 * extension,
                    0.045 + lift + 0.42 * flight,
                    0.15,
                )
        });
        let phase = if r.held {
            "hold"
        } else if recovering {
            "recover"
        } else if after >= 0. {
            "land"
        } else if !active {
            "set"
        } else if c.scene == "rush" {
            "rush"
        } else if lift > 0.1 {
            "jump"
        } else if dx.abs() > 0.28 || low > 0.45 {
            "dive"
        } else {
            "reach"
        };
        let mut a = Rig::new("keeper", phase, -F, hip, head, toes);
        let chest = a.points[1];
        for i in 0..2 {
            let axis = (head - hip).normalize();
            let shoulder = chest + (V::X - axis * axis.x).normalize() * sign(i) * 0.19;
            let aim = self.hands + V::X * sign(i) * 0.075;
            a.points[5 + i] = shoulder + (aim - shoulder).clamp_length_max(0.63);
        }
        a
    }
    pub fn carry(&mut self, b: &mut RigidBody, a: &Rig) {
        let mid = (a.points[5] + a.points[6]) * 0.5;
        let offset = *self.attach.get_or_insert_with(|| b.translation() - mid);
        let mut dest = mid + offset;
        // Close the gloves around the ball without letting either hand pass
        // through it while the keeper returns to a standing position.
        for hand in &a.points[5..] {
            let d = dest - *hand;
            let dz = ((R + 0.095).powi(2) - d.x * d.x - d.y * d.y).max(0.).sqrt();
            dest.z = dest.z.max(hand.z + dz);
        }
        b.set_linvel((dest - b.translation()) / DT, true);
        b.set_translation(dest, true);
    }
}
pub(super) fn handling(c: Config, a: Rig, rel: V, n: V) -> &'static str {
    if a.phase == "jump" && (rel.length() > 18. || c.grip < 0.75) {
        return "punch";
    }
    if rel.length() > 19.5 || n.z < 0.45 {
        return "parry";
    }
    if rel.length() <= 6. + 14. * c.grip && a.points[5].distance(a.points[6]) < 0.31 {
        "catch"
    } else {
        "spill"
    }
}
