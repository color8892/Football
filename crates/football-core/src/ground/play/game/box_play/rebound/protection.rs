//! Keep a screen between a live rebound and goal, and pick up a separate
//! receiver. Reassign from visible positions at each planning step.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Protection {
    pub team: usize,
    pub screen: Option<(usize, V)>,
    pub marker: Option<(usize, V)>,
}

impl Match {
    pub(super) fn box_protection(&self, impact: V) -> Option<Protection> {
        if !self.match_tuning {
            return None;
        }
        let f = self.field;
        let team = usize::from(impact.dot(f.dir(0)) > 0.);
        let depth = f.z + impact.dot(f.dir(team));
        (depth <= f.area() + 4. && impact.x.abs() <= f.box_width() + 3.).then_some(Protection {
            team,
            screen: None,
            marker: None,
        })
    }

    // Let the last central defender clear an immediate threat, but don't
    // send them out of the middle after a ball drifting to the flank.
    pub(super) fn leaves_goal_open(&self, state: &Rebound, i: usize, at: V) -> bool {
        let Some(guard) = state.protection else {
            return false;
        };
        let f = self.field;
        let team = guard.team;
        let goal = -f.z * f.dir(team);
        let central = |j: usize| self.players[j].pos.distance_squared(goal) < 10. * 10.;
        i / f.n == team
            && central(i)
            && at.distance_squared(goal) > 13. * 13.
            && at.distance_squared(self.players[i].pos) > 4. * 4.
            && !f
                .ids(team)
                .skip(1)
                .any(|j| j != i && central(j) && self.ready_for_rebound(state, j))
    }

    pub(super) fn protect_rebound(
        &self,
        team: usize,
        state: &Rebound,
        p: V,
        runners: [Option<Run>; 2],
    ) -> Option<Protection> {
        let f = self.field;
        let d = f.dir(team);
        let goal = -d * f.z;
        let depth = f.z + p.dot(d);
        // Push up once a clearance has actually left the danger area.
        if depth > f.area() + 10. || p.x.abs() > f.box_width() + 8. {
            return None;
        }
        let ball = flat(p);
        let lead = runners[team].map_or(ball, |r| V::from_array(r.target));
        let pick = |role, spot: V, omit: Option<usize>| {
            let cost = |i| self.arrival(i, spot) - if self.roles[i] == role { 0.18 } else { 0. };
            f.ids(team)
                .skip(1)
                .filter(|&i| Some(i) != omit && runners[team].is_none_or(|r| i != r.player))
                .filter(|&i| self.players[i].pos.distance_squared(spot) < 18. * 18.)
                .filter(|&i| self.ready_for_rebound(state, i))
                .min_by(|&a, &b| cost(a).total_cmp(&cost(b)))
                .map(|i| (i, spot))
        };

        // Shade the near post, staying inside on a wide ball. For a scramble
        // right on the line, step off the chaser's shoulder toward midfield.
        let step = (depth * 0.48).clamp(2.4, 8.);
        let x = (p.x * step / depth.max(5.)).clamp(-3.5, 3.5);
        let mut spot = goal + d * step + V::X * x;
        if spot.distance_squared(lead) < 2. * 2. {
            spot = lead + d * 2.4;
        }
        let screen = pick("cover", spot, None);
        let threat = f
            .ids(1 - team)
            .skip(1)
            .filter(|&j| runners[1 - team].is_none_or(|r| j != r.player))
            .filter(|&j| self.offside & (1 << j) == 0)
            .map(|j| self.players[j].pos)
            .filter(|q| q.distance_squared(goal) < f.area().powi(2))
            .filter(|q| q.distance_squared(ball) > 2. * 2.)
            .map(|q| f.clamp(q + (goal - q).normalize_or(-d) * 1.1))
            .filter(|q| q.distance_squared(lead) > 4. && q.distance_squared(spot) > 4.)
            .min_by(|a, b| {
                a.distance_squared(goal)
                    .total_cmp(&b.distance_squared(goal))
            });
        let marker = threat.and_then(|q| pick("mark", q, screen.map(|s| s.0)));
        Some(Protection {
            team,
            screen,
            marker,
        })
    }
}
