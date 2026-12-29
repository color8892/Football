//! Assign runs, not blocks. Contact between the moving ball and the chosen
//! defender still requires an actual body sweep.
use super::*;

impl Match {
    pub(super) fn guard_shot(
        &self,
        team: usize,
        ball: V,
        carrier: Option<usize>,
        out: &mut Defence,
    ) {
        let f = self.field;
        let toward = f.dir(1 - team);
        let goal = toward * f.z;
        let depth = (goal - ball).dot(toward);
        let (observed, velocity) = self.sight;
        // Preserve aerial contests and wide delivery duties. The regular
        // screen still owns the two most threatening passing options.
        if !(0.8..=21.).contains(&depth)
            || ball.x.abs() > 3.66 + depth * 0.65
            || observed.y > 1.0
            || self.challenge.is_some()
            || self.high_ball.is_some()
        {
            return;
        }
        let released = carrier.is_none() && self.trial.is_none();
        let start = if let Some(i) = carrier.or(self.trial.map(|t| t.0)) {
            ball + flat(self.players[i].vel).clamp_length_max(6.) * 0.15
        } else {
            ball
        };
        let k = team * f.n;
        let keeper = self.players[k];
        let set = keeper.pos + keeper.vel * 0.15;
        let here = (goal - set).dot(toward);
        // Measure the keeper relative to the ray to goal centre. The
        // opposite side is exposed even when both players are off-centre.
        let bias = set.x - ball.x * (here / depth).clamp(0., 1.);
        let exposed = self.tick < self.keepers[team].recover
            || here > 4.5
            || here >= depth
            || bias.abs() > 2.25;
        let side = if bias.abs() > 0.35 {
            -bias.signum()
        } else {
            0.
        };
        let x = if released {
            // After release follow an observed low shot only. No use of
            // the opponent's pending kick, aim or sampled execution error.
            let speed = velocity.dot(toward);
            if speed < 5. || velocity.y > 3. {
                return;
            }
            let hit = ball.x + velocity.x * depth / speed;
            if hit.abs() > 4.1 {
                return;
            }
            hit
        } else {
            side * 1.8
        };
        let aim = goal + V::X * x;
        let ready = f.ids(team).skip(1).filter(|&i| {
            Some(i) != out.ball
                && self.pilot[i].is_none()
                && self.tick >= self.recovery[i]
                && self.jump_height(i) == 0.
                && self.players[i].balance > 0.30
        });
        let cost = |i: usize, spot: V| {
            let r = self.players[i];
            let sticky = if matches!(self.roles[i], "cover" | "mark")
                && self.targets[i].distance(spot) < 1.6
            {
                0.85
            } else {
                0.
            };
            (r.pos + r.vel * 0.23).distance(spot) / self.data.fitness[i].capacity() - sticky
        };
        if exposed {
            // Keep a little depth in front of the line and leave the keeper
            // room to recover. Do not drag a distant midfielder into goal.
            let spot = f.clamp(aim.lerp(start, (0.92 / depth).min(0.42)));
            let reach = if released {
                0.7 + 6. * (depth - 0.92).max(0.) / velocity.dot(toward)
            } else {
                12.
            };
            out.cover = ready
                .clone()
                .filter(|&i| self.players[i].pos.distance(spot) < reach)
                .min_by(|&a, &b| cost(a, spot).total_cmp(&cost(b, spot)))
                .map(|i| (i, spot));
        }
        if depth < 3.5 {
            return;
        }
        let ray = aim - start;
        let length = ray.length();
        let axis = ray.normalize_or(toward);
        // Project each candidate onto the corridor. A defender already
        // screening the shot should close sideways, not run past the ball.
        let max_step = if released {
            length - 1.0
        } else {
            (length * 0.57).min(5.8)
        };
        let min_step = 1.85_f32.min(max_step);
        out.marks[2] = ready
            .filter(|&i| out.cover.is_none_or(|(j, _)| i != j))
            .filter_map(|i| {
                let r = self.players[i];
                let along = (r.pos - start).dot(axis).clamp(min_step, max_step);
                let spot = f.clamp(start + axis * along);
                let reach = r.pos.distance(spot);
                let horizon = if released {
                    along / velocity.dot(axis).max(1.)
                } else {
                    1.6
                };
                (reach < 0.7 + 6. * horizon && spot.distance(set) > 1.2).then_some((
                    i,
                    spot,
                    cost(i, spot),
                ))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(i, spot, _)| (i, spot));
    }
}
