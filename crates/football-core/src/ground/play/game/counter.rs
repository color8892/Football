use super::*;
impl Match {
    /// The first seconds after a counter team wins the ball.
    pub(super) fn breaking(&self, team: usize) -> bool {
        self.styles[team] == Style::Counter
            && self.control == Some(team)
            && !self.held
            && self.won.is_some_and(|t| self.tick - t < 6 * HZ)
    }
    /// Early ball to a forward who stayed up, before the opponents recover.
    pub(super) fn launch(&self, i: usize, p: V) -> Option<Plan> {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        if !self.breaking(team) || p.dot(d) > 0.15 * f.z {
            return None;
        }
        let offside = f.offside(team, p, &self.players);
        f.ids(team)
            .skip(1)
            .filter(|&j| j != i && offside & (1 << j) == 0)
            .flat_map(|j| [6., 11., 17., 24.].map(|ahead| (j, ahead)))
            .filter_map(|(j, ahead)| {
                // Into the space in front of a runner, never to standing feet.
                let r = self.players[j];
                let target = f.clamp(r.pos + d * ahead);
                let dist = target.distance(p);
                let progress = (target - p).dot(d);
                if !(12.0..44.).contains(&dist) || progress < 10. || target.dot(d) > f.z - 9. {
                    return None;
                }
                let arrive = |k: usize| {
                    let q = self.players[k];
                    (target - q.pos - q.vel * 0.4).length() / (6.8 * self.skills[k].pace)
                };
                let rival = f.ids(1 - team).map(arrive).fold(9., f32::min);
                let own = arrive(j);
                let open = f.lane(p, target, team, &self.players);
                // A long ball clears the players in between.
                let kind = if dist > 22. { "long" } else { "through" };
                let travel = if kind == "long" { 1.5 } else { dist / 12. };
                (rival - own > if kind == "long" { 0.7 } else { 0.35 }
                    && own < travel + 1.6
                    && (kind == "long" || open > 0.3))
                    .then_some((
                        progress + (rival - own).min(2.) * 6. + open.min(3.),
                        Plan {
                            kind,
                            target,
                            receiver: Some(j),
                        },
                    ))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|x| x.1)
    }
}
