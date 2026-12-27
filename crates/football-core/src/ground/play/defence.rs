use super::*;

pub(super) struct Defence {
    support: Runner,
    trigger: Option<f32>,
}
impl Defence {
    pub fn new(c: Config) -> Self {
        Self {
            trigger: None,
            support: Runner::new(c.x() * 1.0 + V::Z * (-3.), F, usize::from(c.right)),
        }
    }
    pub fn add(&mut self, c: Config, tick: u32, p: V, v: V, actors: &mut Vec<Rig>, r: &mut Report) {
        let t = tick as f32 * DT;
        let dt = t - c.timing_ms * 0.001;
        let x = c.x();
        let (base, face, phase, lunge, drop) = match c.scene {
            "poke" | "slide" => {
                let slide = c.scene == "slide";
                let u = smooth((dt - 0.43) / 0.58);
                let drop = if slide {
                    window(dt, 0.4, 2.17, 0.47)
                } else {
                    0.
                };
                let base = V::Z * (2.74 + c.offset + if slide { 0.20 } else { 0. })
                    + x * (1.45 - u * if slide { 1.25 } else { 0.91 });
                if flat(actors[0].points[2] - base).length() < duel::WIDTH {
                    r.contact_ticks += 1;
                    if slide {
                        r.fall_tick.get_or_insert(tick);
                    }
                }
                let lunge = window(dt, 0.5, 1.52, 0.35);
                (
                    base,
                    -x,
                    if dt > 1.55 {
                        "rise"
                    } else if slide {
                        "slide"
                    } else {
                        "poke"
                    },
                    lunge,
                    drop,
                )
            }
            "intercept" => {
                let base = V::new(
                    -10. * c.mirror(),
                    0.,
                    4.8 + c.offset - 1.35 * smooth((dt - 0.74) / 0.60),
                );
                (base, F, "intercept", window(dt, 0.89, 1.75, 0.38), 0.)
            }
            "block" => {
                let u = smooth((dt - 0.56) / 0.34);
                (
                    V::Z * (-3.) + x * (1.2 + c.offset - u * 1.05),
                    -F,
                    "block",
                    window(dt, 0.62, 1.34, 0.28),
                    0.,
                )
            }
            "scramble" => {
                // A runner covers the far edge of the six-yard area. Only a
                // loose ball approaching the lane can trigger the return kick.
                if r.events.iter().any(|e| e.role == "keeper")
                    && !r.held
                    && p.dot(x) < -2.06
                    && v.z > 0.
                {
                    self.trigger.get_or_insert(t);
                }
                let angle = (43f32).to_radians();
                let stance = Stance {
                    origin: -x * 3.39 - V::Z * 4.37,
                    face: F * angle.cos() + x * angle.sin(),
                    across: -x * angle.cos() + F * angle.sin(),
                    foot: usize::from(c.right),
                };
                let clock = self
                    .trigger
                    .map_or((t - 0.85).clamp(0., 0.4), |start| 0.40 + t - start);
                let a = stance.pose(
                    Swing {
                        swing: 12.,
                        height: 0.094,
                        brush: 0.,
                        plant: 0.,
                        lift: 0.028,
                    },
                    clock,
                );
                actors.push(Rig::runner(
                    a,
                    "support",
                    if self.trigger.is_none() {
                        "wait"
                    } else if clock < 0.92 {
                        "rebound"
                    } else {
                        "recover"
                    },
                ));
                return;
            }
            "sequence" => {
                let a = &mut self.support;
                let loose = r
                    .events
                    .iter()
                    .any(|e| e.role == "keeper" || e.part == "head");
                if loose && !r.held && r.goal_tick.is_none() && r.second_ball.is_none() {
                    let goal = V::new(0., 0., GOAL_Z);
                    let aim = flat(goal - p).normalize_or_zero();
                    let chase = flat(p + v * 0.14 - a.pos) - aim * 0.32;
                    a.steer((chase * 5.).clamp_length_max(6.), 10.);
                    a.step_feet(
                        p,
                        v,
                        aim,
                        Settings {
                            right: c.right,
                            ..Settings::new(Drill::Dribble)
                        },
                        false,
                    );
                } else {
                    a.steer(V::ZERO, 12.);
                    for i in 0..2 {
                        a.toes[i] +=
                            (a.pos + a.face * 0.13 + side(a.face) * sign(i) * 0.13 + UP * FLOOR
                                - a.toes[i])
                                .clamp_length_max(6. * DT);
                    }
                }
                let mut rig = Rig::runner(*a, "support", if loose { "rebound" } else { "wait" });
                rig.boot = 0.06;
                actors.push(rig);
                return;
            }
            _ => return,
        };
        if r.fall_tick.is_some_and(|f| tick >= f + 144) {
            r.recovery_tick.get_or_insert(tick);
        }
        let hip = base + UP * (0.85 - drop * 0.55 - 0.08 * lunge);
        let head = hip + (UP * (drop * 1.15).cos() - face * (drop * 1.15).sin()) * 0.77;
        let toes = std::array::from_fn(|i| {
            let leading = i == usize::from(c.right);
            let reach = if leading {
                0.405 * lunge + 0.25 * drop
            } else {
                0.12 * drop
            };
            base + face * (0.1 + reach) + side(face) * sign(i) * 0.135 + UP * 0.045
        });
        actors.push(Rig::new("defender", phase, face, hip, head, toes));
    }
}
pub(super) fn fall(a: &mut Rig, t: f32) {
    if t >= 1.2 {
        return;
    }
    let w = window(t, 0., 1.2, 0.39);
    a.phase = if t < 0.39 {
        "fall"
    } else if t < 0.81 {
        "fallen"
    } else if t < 1.2 {
        "rise"
    } else {
        "recover"
    };
    a.points[2] -= UP * 0.68 * w;
    a.points[0] =
        a.points[2] + (UP * (1.54 * w).cos() + F * (1.54 * w).sin()) * 0.76 + F * (0.11 * (1. - w));
    a.points[1] = a.points[2].lerp(a.points[0], 0.58);
    for i in 0..2 {
        a.points[3 + i] = a.points[3 + i].lerp(
            flat(a.points[2]) - F * 0.68 + UP * FLOOR + side(F) * sign(i) * 0.14,
            w,
        );
        a.points[5 + i] =
            a.points[1] + side(F) * sign(i) * 0.32 + F * 0.22 - UP * (0.32 - 0.22 * w);
    }
}
