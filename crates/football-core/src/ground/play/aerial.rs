use super::*;

// Preset runs are in field coordinates, independent of the incoming trajectory.
pub(super) struct Pair {
    pair: duel::Pair,
    config: Config,
}
impl Pair {
    pub fn new(c: Config) -> Self {
        let (x, z, ms, speed, press) = match c.contest().scene {
            "near" => (-4., 1.18, 919., 3.30, 0.),
            "far" => (4., -0.32, 1308., 3.53, 0.),
            "glance" => (0., 0.465, 1190., 2.86, 0.),
            "layoff" => (0., -0.34, 1190., 2.8, 0.),
            "clearance" => (0., -0.39, 1190., 2.7, 0.),
            "smash" => (0., 0.39, 1190., 2.95, 5.),
            _ => (0., 0.39, 1190., 2.87, 0.),
        };
        let mut spec = duel::Duel::new("shield", Cross::default()).unwrap();
        let [a, d] = &mut spec.players;
        a.start = [x, z + c.offset];
        a.target = a.start;
        a.jump_ms = (ms + c.timing_ms) as u32;
        a.jump_speed = speed;
        a.power = c.power;
        a.press = press;
        a.brace = 0.92;
        if matches!(c.contest().scene, "near" | "far") {
            a.run = 1.4;
            a.start[1] += 0.46;
            a.target = a.start;
        }
        if c.scene == "layoff" {
            a.forward = 1.;
        }
        d.start = [x + 2.3, -1.9];
        d.target = d.start;
        d.jump_ms = 1190;
        d.jump_speed = 2.87;
        if c.scene == "clearance" {
            std::mem::swap(a, d);
            d.forward = 1.;
            a.forward = -1.;
        } else if c.contest().scene == "deny" {
            a.start = [x + 1.9, 0.86];
            a.target = [x + 0.18, z + c.offset - 0.35];
            d.start = [x - 0.17, -0.35];
            d.target = d.start;
            d.brace = 1.;
            d.jump_speed = 2.7;
        } else if matches!(c.contest().scene, "contest" | "sequence") {
            d.start = [x + 2.2, -0.85];
            d.target = [x + 0.29, -0.01];
            d.jump_ms = 1170;
        }
        if c.scene == "wide" {
            d.start = [6.3, -1.5];
            d.target = [4.31, -0.94];
            d.jump_ms = 1290;
            d.jump_speed = 3.3;
        }
        Self {
            pair: duel::Pair::new(spec, c.mirror()),
            config: c,
        }
    }
    pub fn add(&mut self, tick: u32, actors: &mut Vec<Rig>, r: &mut Report) {
        let c = self.config;
        let t = tick as f32 * DT;
        if c.scene == "dive" {
            let dt = t - 1.31 - c.timing_ms * 0.001;
            let reach = window(dt, -0.42, 1.22, 0.45);
            let travel = 2.8 * smooth((dt + 1.1) / 1.42);
            let base = c.x() * (-3.) + V::Z * (4.04 + c.offset - travel);
            let hip = base + UP * (0.9 - 0.64 * reach + window(dt, -0.25, 0.25, 0.23) * 0.62);
            let angle = reach * 1.48;
            let head = hip
                + 0.80 * (UP * angle.cos() + F * angle.sin())
                + F * 0.11 * c.power * window(dt, -0.11, 0.20, 0.12);
            let toes = std::array::from_fn(|i| {
                base + side(F) * 0.13 * sign(i) - F * 0.62 * reach
                    + UP * (0.06 + 0.48 * window(dt, -0.32, 0.51, 0.29))
            });
            if dt >= 0.24 {
                r.fall_tick.get_or_insert(tick);
            }
            if dt >= 1.22 {
                r.recovery_tick.get_or_insert(tick);
            }
            actors.push(Rig::new(
                "forward",
                if dt < -0.42 {
                    "run"
                } else if dt < 0.24 {
                    "dive"
                } else if dt < 0.77 {
                    "land"
                } else if dt < 1.22 {
                    "rise"
                } else {
                    "ready"
                },
                F,
                hip,
                head,
                toes,
            ));
            return;
        }
        let poses = self.pair.step(tick);
        r.contact_ticks = self.pair.stats.contact_ticks;
        r.aerial_ticks = self.pair.stats.aerial_ticks;
        for (i, p) in poses.into_iter().enumerate() {
            if (i == 0 && c.scene == "clearance")
                || (i == 1
                    && !c.team()
                    && !matches!(c.scene, "deny" | "clearance" | "contest" | "sequence"))
            {
                continue;
            }
            let face = if i == 1 || c.scene == "layoff" { -F } else { F };
            let phase = match p.phase {
                duel::Phase::Running => "run",
                duel::Phase::Planted => "set",
                duel::Phase::Rising => "rise",
                duel::Phase::Falling => "descend",
                duel::Phase::Landing => "land",
            };
            let feet = V::from_array(p.feet);
            let head = V::from_array(p.head);
            let tuck = feet.y.min(0.2);
            let stride = flat(V::from_array(p.velocity)).length().min(2.) * 0.10;
            let toes = std::array::from_fn(|j| {
                let step =
                    sign(j) * if c.team() { c.mirror() } else { 1. } * (t * 12.).sin() * stride;
                feet + side(face) * sign(j) * 0.14
                    + face * (0.10 + step - tuck)
                    + UP * (0.045 + tuck + step.max(0.) * 0.3)
            });
            actors.push(Rig::new(
                if i == 0 { "forward" } else { "marker" },
                phase,
                face,
                feet + UP * 0.89,
                head,
                toes,
            ));
        }
    }
}
