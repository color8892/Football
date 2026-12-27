use super::*;
/// Who does what against a wide attack.
#[derive(Default)]
pub(super) struct Defence {
    /// Presses the ball instead of the nearest player.
    pub ball: Option<usize>,
    /// Follows the player overlapping the carrier.
    pub cover: Option<(usize, V)>,
    /// Near post, far post and penalty spot.
    pub marks: [Option<(usize, V)>; 3],
}
impl Match {
    pub(super) fn defend(&self, team: usize, p: V) -> Defence {
        let f = self.field;
        let rival = 1 - team;
        let dir = f.dir(rival);
        let ball = flat(p);
        let mut out = Defence::default();
        let carrier = self
            .owner
            .filter(|&o| o / f.n == rival && !self.held && o % f.n != 0);
        let flank = carrier
            .and_then(|_| f.flank(rival, ball))
            .or(self.crossing.filter(|_| self.last / f.n == rival));
        let Some(s) = flank else { return out };
        let free: Vec<_> = f
            .ids(team)
            .skip(1)
            .filter(|&i| self.tick >= self.recovery[i])
            .collect();
        // Staying in a job is worth a few metres, so jobs do not flicker.
        let keep = |i: usize, role: &str| if self.roles[i] == role { 2.5 } else { 0. };
        let past = carrier.and_then(|o| {
            f.ids(rival)
                .skip(1)
                .filter(|&j| j != o)
                .filter(|&j| {
                    let q = self.players[j].pos;
                    q.x * s > f.x * 0.3 && (q - ball).dot(dir) > -3. && q.distance(ball) < 28.
                })
                .min_by(|&a, &b| {
                    let gap = |j: usize| self.players[j].pos.distance_squared(ball);
                    gap(a).total_cmp(&gap(b))
                })
        });
        if let Some(j) = past {
            // Two defenders for two attackers, by the shortest total run. When
            // the runner goes past, the full back drops off with them and the
            // next player steps out to the ball.
            let r = self.players[j];
            let spot = r.pos + r.vel * 0.4 + dir * 1.6 - V::X * s * 0.7;
            let mut best = f32::MAX;
            for &h in &free {
                for &m in free.iter().filter(|&&m| m != h) {
                    let cost = self.players[h].pos.distance(ball)
                        + if self.winded[h] { 6. } else { 0. }
                        - keep(h, "press")
                        // The runner is at speed, so metres count for more here.
                        + self.players[m].pos.distance(spot) * 1.5
                        - keep(m, "cover");
                    if cost < best {
                        best = cost;
                        out.ball = Some(h);
                        out.cover = Some((m, spot));
                    }
                }
            }
        }
        if f.z - ball.dot(dir) > 24. && self.crossing.is_none() {
            return out;
        }
        let presser = out.ball.or_else(|| {
            free.iter().copied().min_by(|&a, &b| {
                let gap = |i: usize| self.players[i].pos.distance_squared(ball);
                gap(a).total_cmp(&gap(b))
            })
        });
        let mut taken = [None; 3];
        for (k, (_, zone)) in f.zones(rival, s).into_iter().enumerate() {
            // Take the attacker arriving there, or guard the space.
            let threat = f
                .ids(rival)
                .skip(1)
                .filter(|&j| Some(j) != carrier && Some(j) != past)
                .filter(|&j| !taken.contains(&Some(j)))
                .map(|j| (j, self.players[j].pos.distance(zone)))
                .filter(|x| x.1 < 7.)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            taken[k] = threat.map(|x| x.0);
            let at = threat.map_or(zone, |(j, _)| {
                let r = self.players[j];
                r.pos + r.vel * 0.3
            });
            // Goal side, half a step towards the ball.
            let goal = dir * f.z;
            let spot =
                at + (goal - at).normalize_or(dir) * 1. + (ball - at).normalize_or_zero() * 0.5;
            out.marks[k] = free
                .iter()
                .copied()
                .filter(|&i| Some(i) != presser && out.cover.is_none_or(|c| c.0 != i))
                .filter(|&i| out.marks.iter().flatten().all(|m| m.0 != i))
                .min_by(|&a, &b| {
                    let cost = |i: usize| self.players[i].pos.distance(spot) - keep(i, "mark");
                    cost(a).total_cmp(&cost(b))
                })
                .map(|i| (i, spot));
        }
        out
    }
}
