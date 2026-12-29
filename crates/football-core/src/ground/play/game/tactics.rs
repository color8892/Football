use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    Balanced,
    Press,
    Counter,
    Wide,
}
impl Style {
    pub fn parse(s: &str) -> Result<Self, &'static str> {
        match s {
            "balanced" => Ok(Self::Balanced),
            "press" => Ok(Self::Press),
            "counter" => Ok(Self::Counter),
            "wide" => Ok(Self::Wide),
            _ => Err("style: balanced, press, counter or wide"),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Plan {
    pub kind: &'static str,
    pub target: V,
    pub receiver: Option<usize>,
}
impl Pitch {
    pub fn anchor(self, i: usize) -> V {
        let team = i / self.n;
        let k = self.posts[i] as usize;
        let (x, d) = if let Some(at) = self.short(team, k, self.lost(team)) {
            at
        } else if self.shapes[team] == 321 {
            [
                (0., -0.94),
                (-0.6, -0.54),
                (0., -0.60),
                (0.6, -0.54),
                (-0.39, -0.24),
                (0.39, -0.24),
                (0., -0.04),
            ][k]
        } else if self.shapes[team] == 442 {
            [
                (0., -0.96),
                (-0.76, -0.56),
                (-0.25, -0.62),
                (0.25, -0.62),
                (0.76, -0.56),
                (-0.82, -0.26),
                (-0.29, -0.31),
                (0.29, -0.31),
                (0.82, -0.26),
                (-0.24, -0.055),
                (0.24, -0.055),
            ][k]
        } else if self.n == 7 {
            [
                (0., -0.94),
                (-0.42, -0.52),
                (0.42, -0.52),
                (-0.76, -0.18),
                (0., -0.22),
                (0.76, -0.18),
                (0., -0.04),
            ][k]
        } else {
            [
                (0., -0.96),
                (-0.76, -0.56),
                (-0.25, -0.62),
                (0.25, -0.62),
                (0.76, -0.56),
                (-0.42, -0.27),
                (0., -0.38),
                (0.42, -0.27),
                (-0.76, -0.11),
                (0., -0.045),
                (0.76, -0.11),
            ][k]
        };
        V::X * x * self.x * self.dir(team).z + self.dir(team) * d * self.z
    }
    pub fn shape(self, i: usize, p: V, attacking: bool, style: Style) -> V {
        let team = i / self.n;
        let d = self.dir(team);
        let base = self.anchor(i);
        let depth = p.dot(d);
        let width = if attacking && style == Style::Wide {
            1.18
        } else if attacking {
            0.96
        } else if style == Style::Counter {
            0.62
        } else {
            0.74
        };
        let push = if attacking {
            if style == Style::Counter { 0.46 } else { 0.35 }
        } else if style == Style::Press {
            0.22
        } else if style == Style::Counter {
            -0.08
        } else {
            0.05
        };
        let mut z = base.dot(d) * 0.76 + depth * 0.72 + push * self.z;
        if !attacking && style == Style::Counter {
            // A narrow, short block: little room between or behind the lines.
            z = base.dot(d) * 0.5 + depth * 0.72 - 0.2 * self.z;
            // Hold the box instead of backing onto the goal line: nine metres
            // for the back line, more for the players in front of it.
            z = z.max((base.dot(d) + 0.56 * self.z).max(0.) * 0.5 + 9. - self.z);
            if base.dot(d) > -0.06 * self.z {
                // The strikers stay up as an outlet.
                z = z.max(-0.2 * self.z);
            }
        }
        let mut target = V::X * (base.x * width + p.x * 0.17) + d * z;
        if attacking
            && depth > self.z - 21.
            && p.x.abs() > self.x * 0.42
            && base.dot(d) > -self.z * 0.24
        {
            target = d * (self.z - 7. - base.x.abs() * 0.13) + V::X * base.x * 0.25;
        }
        self.clamp(target)
    }
    /// Side of the pitch (sign of x) when the ball is in an attacking wide area.
    pub fn flank(self, team: usize, p: V) -> Option<f32> {
        (p.dot(self.dir(team)) > self.z * 0.2 && p.x.abs() > self.x * 0.42).then_some(p.x.signum())
    }
    /// Level with the six-yard box and still outside the post: a poor shooting
    /// angle, but every teammate arriving behind the ball is onside.
    pub fn byline(self, team: usize, p: V) -> bool {
        self.z - p.dot(self.dir(team)) < 9. && p.x.abs() > 5.5
    }
    /// The corner of the goal the keeper covers least, seen from the ball.
    pub fn corner(self, team: usize, p: V, keeper: V) -> V {
        let goal = self.dir(team) * self.z;
        let post = V::X * if keeper.x > 0. { -1.9 } else { 1.9 };
        let open = |at: V| {
            let way = (at - p).normalize_or(self.dir(team));
            let gap = keeper - p;
            (gap - way * gap.dot(way)).length()
        };
        // The side the keeper leans away from, unless the other is clearly wider.
        if open(goal - post) > open(goal + post) + 0.3 {
            goal - post
        } else {
            goal + post
        }
    }
    /// Direction a carrier works the ball: forward, then along the goal line.
    pub fn heading(self, team: usize, p: V) -> V {
        let d = self.dir(team);
        if self.z - p.dot(d) < 5.5 && p.x.abs() > 5.5 {
            (-V::X * p.x.signum() + d * 0.12).normalize()
        } else {
            d
        }
    }
    /// Near post, far post and penalty spot for a ball on side `s`.
    pub fn zones(self, team: usize, s: f32) -> [(&'static str, V); 3] {
        let d = self.dir(team);
        [
            ("near", d * (self.z - 5.5) + V::X * s * 3.2),
            ("far", d * (self.z - 6.5) - V::X * s * 4.8),
            ("spot", d * (self.z - 12.) + V::X * s * 0.8),
        ]
    }
    /// Low ball pulled back from the byline to a teammate facing the goal.
    fn cutback(self, i: usize, p: V, players: &[Runner]) -> Option<Plan> {
        let team = i / self.n;
        let d = self.dir(team);
        self.ids(team)
            .skip(1)
            .filter(|&j| j != i)
            .filter_map(|j| {
                let r = players[j];
                let b = self.clamp(r.pos + r.vel * 0.35);
                let left = self.z - b.dot(d);
                if !(5.5..=19.).contains(&left)
                    || b.x.abs() > 11.
                    || b.dot(d) > p.dot(d) - 1.5
                    || p.distance(b) < 4.
                {
                    return None;
                }
                let open = self.lane(p, b, team, players);
                let space = self
                    .ids(1 - team)
                    .map(|k| players[k].pos.distance(b))
                    .fold(6., f32::min);
                (open > 0.).then_some((
                    open.min(3.) + space,
                    Plan {
                        kind: "cutback",
                        target: b,
                        receiver: Some(j),
                    },
                ))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    }
    pub fn lane(self, a: V, b: V, team: usize, players: &[Runner]) -> f32 {
        let delta = b - a;
        self.ids(1 - team)
            .map(|j| {
                let r = players[j];
                let t = ((r.pos - a).dot(delta) / delta.length_squared().max(0.01)).clamp(0., 1.);
                let dt = t * delta.length() / 15.;
                (r.pos + r.vel * dt.min(0.35)).distance(a + t * delta) - 2.4 * dt
            })
            .fold(12., f32::min)
    }
    /// Best ball into the space behind the defensive line. Only offered when
    /// the runner should reach it before every defender and the goalkeeper.
    fn through(
        self,
        i: usize,
        p: V,
        line: f32,
        illegal: u32,
        players: &[Runner],
    ) -> Option<(f32, Plan)> {
        let team = i / self.n;
        let d = self.dir(team);
        self.ids(team)
            .skip(1)
            .filter(|&j| j != i && illegal & (1 << j) == 0)
            .filter_map(|j| {
                let r = players[j];
                let depth = r.pos.dot(d);
                if depth < line - 7. || depth < p.dot(d) + 3. {
                    return None;
                }
                let ahead = (6. + r.vel.dot(d).max(0.) * 1.2).min(self.z - 9. - depth);
                if ahead < 5. {
                    return None;
                }
                let b = self.clamp(r.pos + d * ahead);
                let dist = p.distance(b);
                if !(9.0..=34.).contains(&dist) || b.dot(d) < line + 2. {
                    return None;
                }
                let arrive = |r: &Runner| ((b - r.pos - r.vel * 0.4).length()) / 6.8;
                let margin = self
                    .ids(1 - team)
                    .map(|k| arrive(&players[k]))
                    .fold(9., f32::min)
                    - arrive(&r);
                let open = self.lane(p, b, team, players);
                if margin < 0.25 || open < 0. {
                    return None;
                }
                let score = (b - p).dot(d) * 0.58 + open.min(4.) * 2.65 + margin * 5. - dist * 0.28;
                Some((
                    score,
                    Plan {
                        kind: "through",
                        target: b,
                        receiver: Some(j),
                    },
                ))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }
    /// Where a teammate should move to give a pressed carrier an open angle.
    pub fn show(self, i: usize, p: V, taken: Option<V>, players: &[Runner]) -> V {
        let team = i / self.n;
        let d = self.dir(team);
        let from = players[i].pos;
        let p = flat(p);
        (0..12)
            .map(|k| {
                let (sin, cos) = (k as f32 * std::f32::consts::TAU / 12.).sin_cos();
                self.clamp(p + (d * cos + side(d) * sin) * 9.)
            })
            .filter(|b| taken.is_none_or(|t| t.distance(*b) > 7.))
            .map(|b| {
                let score = self.lane(p, b, team, players).clamp(-3., 4.) * 2.
                    + (b - p).dot(d) * 0.12
                    - b.distance(from) * 0.45;
                (score, b)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(from, |x| x.1)
    }
    pub fn decide(
        self,
        i: usize,
        p: V,
        players: &[Runner],
        style: Style,
        restart: Option<&str>,
    ) -> Plan {
        let team = i / self.n;
        let d = self.dir(team);
        let p = flat(p);
        let left = self.z - p.dot(d);
        let goal = d * self.z;
        let keeper = players[(1 - team) * self.n].pos;
        let shot = Plan {
            kind: "shot",
            target: self.corner(team, p, keeper),
            receiver: None,
        };
        if restart.is_none() && !i.is_multiple_of(self.n) {
            if self.byline(team, p)
                && let Some(plan) = self.cutback(i, p, players)
            {
                return plan;
            }
            // Beat the full back on the outside while the way is clear.
            if self.flank(team, p).is_some()
                && (7.0..32.).contains(&left)
                && self.lane(p, p + d * 5., team, players) > 1.
            {
                return Plan {
                    kind: "carry",
                    target: p + d * 5.,
                    receiver: None,
                };
            }
        }
        // Through on goal: get closer before shooting.
        let through = restart.is_none()
            && !i.is_multiple_of(self.n)
            && (15.0..26.).contains(&left)
            && p.x.abs() < 14.
            && keeper.distance(p) > 9.
            && self.ids(1 - team).skip(1).all(|k| {
                let gap = players[k].pos - p;
                gap.length() > 3.5 && (gap.dot(d) < 0.5 || (gap - d * gap.dot(d)).length() > 7.)
            });
        if through {
            return Plan {
                kind: "carry",
                target: p + d * 5.,
                receiver: None,
            };
        }
        if restart == Some("penalty")
            || (left < 18.
                && p.x.abs() < 11.
                && !matches!(restart, Some("offside" | "throw" | "indirect" | "drop")))
        {
            return shot;
        }
        // From the edge of the box, shoot only through a visible gap.
        if restart.is_none()
            && !i.is_multiple_of(self.n)
            && left < 26.
            && p.x.abs() < 14.
            && self.lane(p, shot.target.lerp(p, 0.35), team, players) > 0.2
        {
            return shot;
        }
        let cross = restart == Some("corner")
            || (left < 20. && p.x.abs() > self.x * 0.42 && restart != Some("throw"));
        let illegal = if matches!(restart, Some("corner" | "throw" | "goal_kick")) {
            0
        } else {
            self.offside(team, p, players)
        };
        let line = self.line(team, p, players);
        // Direct play needs a moment to look up. Under pressure, keep the ball.
        let direct =
            style == Style::Counter && self.ids(1 - team).all(|k| players[k].pos.distance(p) > 3.);
        let mut best = None;
        let mut high = f32::NEG_INFINITY;
        for j in self.ids(team) {
            if j == i || j % self.n == 0 || illegal & (1 << j) != 0 {
                continue;
            }
            let r = players[j];
            let dist = p.distance(r.pos);
            if dist < 2. || dist > 42. {
                continue;
            }
            let mut b = self.clamp(r.pos + r.vel * (dist / 26.).min(0.44));
            if cross {
                b = b.lerp(goal - d * 7., 0.45);
            }
            let progress = (b - p).dot(d);
            let open = self.lane(p, b, team, players);
            let space = self
                .ids(1 - team)
                .map(|k| players[k].pos.distance(b))
                .fold(8., f32::min);
            let score = if cross {
                -b.distance(goal - d * 7.) + space * 0.4
            } else {
                progress * if direct { 0.89 } else { 0.58 }
                    + open.clamp(-3., 4.) * 2.65
                    + space * 0.65
                    - dist * 0.28
                    - (dist - 18.).max(0.) * 0.84
                    // Release a player who has gone past on the same wing.
                    + if self.flank(team, p) == Some(b.x.signum())
                        && b.x.abs() > self.x * 0.42
                        && progress > 3.
                    {
                        5.
                    } else {
                        0.
                    }
                    + if style == Style::Wide {
                        b.x.abs() * 0.23
                    } else {
                        0.
                    }
            };
            if score > high {
                high = score;
                let kind = if restart == Some("throw") {
                    "throw_in"
                } else if cross {
                    "cross"
                } else if dist > 23. || open < 0. && dist > 15. {
                    "long"
                } else {
                    "pass"
                };
                best = Some(Plan {
                    kind,
                    target: b,
                    receiver: Some(j),
                });
            }
        }
        if restart.is_none()
            && !cross
            && let Some((score, plan)) = self.through(i, p, line, illegal, players)
            && score > high
        {
            return plan;
        }
        let space = self.lane(p, p + d * 6., team, players);
        if restart.is_none() && !cross && !i.is_multiple_of(self.n) && space > 2. && high < 12. {
            return Plan {
                kind: "carry",
                target: p + d * 5.,
                receiver: None,
            };
        }
        best.unwrap_or(Plan {
            kind: if restart == Some("throw") {
                "throw_in"
            } else {
                "long"
            },
            target: p.lerp(V::ZERO, 0.5) + d * 9.,
            receiver: None,
        })
    }
}
