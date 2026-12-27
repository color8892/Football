//! Half-pitch 5v5. Steering only changes player poses. Contact is resolved by
//! the shared moving-sphere solver after both sides have made their decisions.
use super::*;

const ROLES: [&str; 9] = [
    "kicker", "forward", "marker", "near_run", "far_run", "pivot", "back", "cover", "outlet",
];
const RED: [bool; 9] = [false, false, true, false, false, false, true, true, true];
#[derive(Debug, Serialize, PartialEq)]
pub struct Change {
    pub tick: u32,
    pub side: &'static str,
    pub role: &'static str,
}
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Stats {
    pub controls: Vec<Change>,
    pub second_control: Option<&'static str>,
    pub exit_tick: Option<u32>,
    pub challenges: u32,
    pub reversals: u32,
}
pub(super) struct Teams {
    c: Config,
    runners: [Runner; 9],
    released: [bool; 9],
    chase: [Option<usize>; 2],
    owner: Option<usize>,
    red: bool,
    last_touch: Option<usize>,
    stable: u32,
    loose: bool,
    aerial: bool,
    stopped: bool,
}

fn aim(red: bool) -> V {
    if red { -F } else { F }
}
impl Teams {
    pub fn new(c: Config) -> Self {
        // Swap only the midfield starting depths in the clearance comparison.
        let (pivot, outlet) = if c.scene == "recycle" {
            (9., 3.)
        } else {
            (3., 9.)
        };
        let starts = [
            (0., 0.),
            (0., 0.),
            (0., 0.),
            (-9., 5.),
            (8., 4.),
            (4., pivot),
            (-7., -1.),
            (6., -2.),
            (4., outlet),
        ];
        Self {
            c,
            runners: std::array::from_fn(|i| {
                Runner::new(
                    c.x() * starts[i].0 + V::Z * starts[i].1,
                    aim(RED[i]),
                    usize::from(!c.right),
                )
            }),
            released: std::array::from_fn(|i| i >= 3),
            chase: [None; 2],
            owner: None,
            red: false,
            last_touch: None,
            stable: 0,
            loose: false,
            aerial: false,
            stopped: false,
        }
    }
    // Earliest plausible intercept from the current observation. Estimate rolling
    // drag and the first bounce; never read future Rapier frames.
    fn intercept(&self, i: usize, p: V, v: V) -> (f32, V) {
        let r = self.runners[i];
        let mut point = flat(p);
        let mut h = p.y;
        let mut vy = v.y;
        let mut speed = flat(v);
        for step in 1..=40 {
            let t = step as f32 * 0.05;
            vy -= 9.81 * 0.05;
            h += vy * 0.05;
            point += speed * 0.05;
            if h < R {
                h = R;
                vy *= -0.55;
                speed *= if vy < 0.4 { 0.988 } else { 0.83 };
            }
            let d = point - r.pos;
            let dir = d.normalize_or_zero();
            let turn = 0.14 * (1. - dir.dot(r.face));
            let time = (t - turn).max(0.);
            let initial = r.vel.dot(dir);
            let accel = time.min((6.8 - initial).max(0.) / 10.);
            let reach = initial * accel + 5. * accel * accel + 6.8 * (time - accel);
            if h < 0.42 && d.length() <= reach + 0.42 {
                return (t, point);
            }
        }
        (2. + point.distance(r.pos) / 6.8, point)
    }
    fn plan(&self, i: usize, p: V, v: V) -> (&'static str, V, f32) {
        let x = self.c.x();
        let r = self.runners[i];
        if self.stopped {
            return ("reset", r.pos, 0.);
        }
        if !self.loose {
            let shift = (p.x * self.c.mirror() * 0.12).clamp(-1.5, 1.5);
            let (job, lane, depth) = match i {
                0 => ("overlap", -10., 1.),
                3 => ("near", -3.1, -3.2),
                4 => ("far", 3.1, -3.4),
                5 | 8 => (
                    "screen",
                    3.8,
                    if (i == 5) == (self.c.scene == "recycle") {
                        9.
                    } else {
                        3.
                    },
                ),
                6 | 7 => {
                    let mark = self.runners[i - 3].pos;
                    return ("mark", mark * 0.78 + F * 1.45, 5.6);
                }
                _ => ("recover", r.pos.dot(x), r.pos.z),
            };
            return (job, x * (lane + shift) + V::Z * depth, 5.9);
        }
        let red = RED[i];
        let dir = aim(red);
        if self.chase[red as usize] == Some(i) {
            let (_, point) = self.intercept(i, p, v);
            let close = flat(p).distance(r.pos) < 1. && p.y < 0.5;
            let approach = if flat(v).length() > 5. {
                flat(v).normalize() * 0.24
            } else {
                -dir * 0.24
            };
            let job = if self.owner == Some(i) {
                "carry"
            } else if self.owner.is_some() && self.red != red {
                "press"
            } else if !red && p.z < -2. && p.y < 0.6 {
                "finish"
            } else {
                "race"
            };
            return (
                job,
                if job == "carry" {
                    flat(p) + dir * 0.85
                } else if close {
                    flat(p) + flat(v) * 0.07 - dir * 0.16
                } else {
                    point + approach
                },
                if job == "carry" { 4.1 } else { 6.8 },
            );
        }
        let lane = [-10., 0., -1., -5., 5., 2., -6., 6., 3.][i];
        let mut base = flat(p);
        base.x *= 0.42;
        if self.owner.is_none() {
            return ("cover", base + x * lane - dir * (2. + (i % 3) as f32), 5.3);
        }
        if red == self.red {
            (
                "support",
                base + x * lane + dir * if i == 5 || i == 2 { -3. } else { 3.5 },
                6.,
            )
        } else {
            (
                "retreat",
                base + x * (lane * 0.72) - dir * (3. + (i % 3) as f32),
                6.6,
            )
        }
    }
    pub fn step(&mut self, p: V, v: V, goalie: V, actors: &mut Vec<Rig>, report: &mut Report) {
        // Hand off each authored movement from its actual landing/follow-through.
        for (i, a) in actors.iter().enumerate() {
            if !self.released[i] {
                let r = &mut self.runners[i];
                r.pos = flat(a.points[2]);
                r.face = a.face;
                r.toes = [a.points[3], a.points[4]];
                self.released[i] = if i == 0 {
                    a.phase == "recover"
                } else {
                    a.phase == "land"
                };
            }
        }
        if self.loose && !self.stopped {
            for side in 0..2 {
                let score = |i: usize| {
                    self.intercept(i, p, v).0
                        - if self.chase[side] == Some(i) {
                            0.16
                        } else {
                            0.
                        }
                };
                self.chase[side] = self.owner.filter(|&i| RED[i] as usize == side).or_else(|| {
                    (0..9)
                        .filter(|&i| self.released[i] && RED[i] as usize == side)
                        .min_by(|&i, &j| score(i).total_cmp(&score(j)))
                });
            }
        }
        let jobs: [_; 9] = std::array::from_fn(|i| self.plan(i, p, v));
        for (i, r) in self.runners.iter_mut().enumerate() {
            if !self.released[i] {
                continue;
            }
            let (_, mut target, max) = jobs[i];
            target.z = target.z.clamp(-6.05, 20.);
            let desired = ((target - r.pos) * 3.6).clamp_length_max(max);
            r.steer(desired, 10.);
        }
        for pass in 0..3 {
            for i in 0..9 {
                let r = &mut self.runners[i];
                if r.pos.distance(goalie) < duel::WIDTH {
                    let normal = (r.pos - goalie).normalize_or_zero();
                    r.pos = goalie + normal * duel::WIDTH;
                    r.vel -= normal * r.vel.dot(normal).min(0.);
                }
                for j in i + 1..9 {
                    let (left, right) = self.runners.split_at_mut(j);
                    let (a, b) = (&mut left[i], &mut right[0]);
                    if a.pos.distance(b.pos) >= duel::WIDTH {
                        continue;
                    }
                    match (self.released[i], self.released[j]) {
                        (true, true) => {
                            if pressure(a, b, 0.) && RED[i] != RED[j] && pass == 0 {
                                report.teams.get_or_insert_default().challenges += 1;
                            }
                        }
                        (true, false) => {
                            a.pos = b.pos + (a.pos - b.pos).normalize_or_zero() * duel::WIDTH
                        }
                        (false, true) => {
                            b.pos = a.pos + (b.pos - a.pos).normalize_or_zero() * duel::WIDTH
                        }
                        _ => {}
                    }
                }
            }
        }
        for (i, r) in self.runners.iter_mut().enumerate() {
            if !self.released[i] {
                continue;
            }
            let phase = jobs[i].0;
            let active = matches!(phase, "race" | "carry" | "press" | "finish");
            let dir = if phase == "finish" {
                (V::Z * GOAL_Z - flat(p)).normalize_or_zero()
            } else {
                aim(RED[i])
            };
            r.step_feet(
                if active { p } else { UP },
                v,
                dir,
                Settings {
                    right: self.c.right,
                    ..Settings::new(Drill::Turn)
                },
                matches!(phase, "finish" | "press"),
            );
            for toe in &mut r.toes {
                toe.y = toe.y.max(FLOOR);
            }
            let mut a = Rig::runner_pose(*r, ROLES[i], phase, 0.015);
            a.boot = TOE;
            if i < 3 {
                actors[i] = a;
            } else {
                actors.push(a);
            }
        }
    }
    pub fn observe(&mut self, tick: u32, p: V, v: V, r: &mut Report) {
        let stats = r.teams.get_or_insert_default();
        if self.stopped {
            return;
        }
        for e in r.events.iter().filter(|e| e.tick == tick) {
            if e.role == "pitch" {
                continue;
            }
            if e.role == "keeper" {
                if r.held {
                    stats.controls.push(Change {
                        tick,
                        side: "red",
                        role: "keeper",
                    });
                    if !self.red {
                        stats.reversals += 1;
                    }
                    self.stopped = true;
                    return;
                }
                self.loose = true;
                self.owner = None;
                self.last_touch = None;
                self.stable = 0;
                continue;
            }
            let i = ROLES.iter().position(|&name| name == e.role).unwrap();
            if e.action == "strike" {
                continue;
            }
            if e.part == "head" && !self.aerial {
                self.aerial = true;
            } else if self.aerial {
                r.second_ball.get_or_insert(e.role);
            }
            self.loose = true;
            if self.last_touch != Some(i) || !e.part.ends_with("boot") {
                self.stable = 0;
                self.owner = None;
            }
            self.last_touch = e.part.ends_with("boot").then_some(i);
            self.runners[i].cooldown = 0.14;
            if e.part.ends_with("boot") {
                self.runners[i].active = usize::from(e.part == "right_boot");
            }
        }
        if r.goal_tick.is_some() || p.z < GOAL_Z - R || p.x.abs() > 22. || p.z > 20. {
            self.stopped = true;
            return;
        }
        if !self.loose && p.y < 1. && v.y < -1. && r.events.iter().any(|e| e.action == "strike") {
            self.loose = true;
        }
        if let Some(i) = self.last_touch {
            let runner = self.runners[i];
            if p.y < 0.43
                && flat(p).distance(runner.pos) < 0.90
                && v.length() < 6.
                && (v - runner.vel).length() < 4.
            {
                self.stable += 1;
                if self.stable == 12 && self.owner != Some(i) {
                    self.owner = Some(i);
                    if self.red != RED[i] {
                        stats.reversals += 1;
                    }
                    self.red = RED[i];
                    stats.controls.push(Change {
                        tick,
                        side: if self.red { "red" } else { "blue" },
                        role: ROLES[i],
                    });
                    if self.aerial && r.second_ball.is_some() {
                        stats.second_control.get_or_insert(ROLES[i]);
                    }
                }
            } else {
                self.stable = 0;
                self.owner = None;
                self.last_touch = None;
            }
        }
        if self.owner.is_some() && self.red && p.z > 12. {
            stats.exit_tick.get_or_insert(tick);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_wings_move_and_mark_before_the_duel() {
        let clip = simulate(Config::preset("box").unwrap(), true).unwrap();
        let at =
            |tick: usize, i: usize| flat(V::from_array(clip.frames[tick].players[i].points[2]));
        for i in [3, 4] {
            assert!(at(160, i).z < at(0, i).z - 4.);
            assert!(at(160, i).distance(at(160, i + 3)) < at(0, i).distance(at(0, i + 3)));
        }
        assert!(at(160, 3).x < -2. && at(160, 4).x > 2.);
        assert!(at(240, 0).distance(at(120, 0)) > 2.);
    }

    #[test]
    fn second_ball_depends_on_shape_not_on_the_clearance() {
        let run = |scene| {
            simulate(Config::preset(scene).unwrap(), false)
                .unwrap()
                .outcome
        };
        let counter = run("break");
        let retained = run("recycle");
        assert_eq!(counter.events[..2], retained.events[..2]);
        let red = counter.teams.unwrap();
        let blue = retained.teams.unwrap();
        assert_eq!(red.second_control, Some("outlet"));
        assert_eq!(blue.second_control, Some("pivot"));
        assert!(red.exit_tick.unwrap() > red.controls[0].tick);
    }

    #[test]
    fn team_replay_never_changes_the_result() {
        for scene in ["break", "recycle", "wide", "box"] {
            let c = Config::preset(scene).unwrap();
            let batch = simulate(c, false).unwrap();
            assert!(batch.frames.is_empty());
            assert_eq!(batch.outcome, simulate(c, true).unwrap().outcome);
        }
    }
}
