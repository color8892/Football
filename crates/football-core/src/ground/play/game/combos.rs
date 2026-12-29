use super::*;
/// A pass played by a wide player who then runs on for the return.
#[derive(Clone, Copy, Debug)]
pub(super) struct Wall {
    pub giver: usize,
    pub partner: usize,
    pub from: V,
    pub tick: u32,
}
impl Pitch {
    /// Diagonal from the wing towards the edge of the penalty area.
    pub fn diagonal(self, team: usize, p: V) -> V {
        (self.dir(team) * 0.6 - V::X * p.x.signum() * 0.8).normalize()
    }
    /// Direction in which a player in this role works the ball.
    pub fn course(self, team: usize, p: V, role: &str) -> V {
        if role == "cut" {
            self.diagonal(team, p)
        } else {
            self.heading(team, p)
        }
    }
    /// The full back shows the outside or blocks it: go inside instead.
    pub fn inside(self, i: usize, p: V, style: Style, cutting: bool, players: &[Runner]) -> bool {
        let team = i / self.n;
        let d = self.dir(team);
        let left = self.z - p.dot(d);
        if !(10.0..34.).contains(&left) {
            return false;
        }
        let open = self.lane(p, p + self.diagonal(team, p) * 5., team, players);
        if cutting {
            // Carry on until central or closed down.
            p.x.abs() > 8. && open > 0.6
        } else {
            self.flank(team, p).is_some()
                && self.lane(p, p + d * 5., team, players) <= 1.
                // Wide teams look for it; others need an obvious gap.
                && open > if style == Style::Wide { 1.2 } else { 2.4 }
        }
    }
}
impl Match {
    /// Where the player who gave the ball runs to: past the marker, onside.
    pub(super) fn wall_run(&self, i: usize, p: V) -> Option<V> {
        let w = self
            .wall
            .filter(|w| w.giver == i && self.owner != Some(i))?;
        let f = self.field;
        let d = f.dir(i / f.n);
        let r = self.players[i];
        let line = f.line(i / f.n, p, &self.players);
        let depth = (w.from.dot(d) + 14.).min(line - 0.5).min(f.z - 5.);
        Some(V::X * r.pos.x + d * depth)
    }
    /// Return ball into the path of the runner, if it is on.
    pub(super) fn wall_pass(&self, i: usize, p: V) -> Option<Plan> {
        let w = self.wall.filter(|w| w.partner == i)?;
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let r = self.players[w.giver];
        let gap = r.pos.distance(p);
        let target = f.clamp(r.pos + r.vel * (gap / 14.).min(1.) + d * 1.5);
        let ahead = (r.pos - w.from).dot(d) > 3.5;
        let onside = f.offside(team, p, &self.players) & (1 << w.giver) == 0;
        (ahead
            && onside
            && (3.0..24.).contains(&gap)
            && f.lane(p, target, team, &self.players) > 1.)
            .then_some(Plan {
                kind: "one_two",
                target,
                receiver: Some(w.giver),
            })
    }
}
