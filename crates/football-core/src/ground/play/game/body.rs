use super::*;
/// A ball taken on the chest or thigh, on its way down to the feet.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cushion {
    pub player: usize,
    /// Who played it before, so that a pass still counts as completed.
    pub from: usize,
    pub passed: bool,
}
impl Match {
    /// Whether a body contact is a controlled one rather than a block.
    pub(super) fn cushions(&self, i: usize, part: usize, v: V, p: V) -> bool {
        let r = self.players[i];
        let mate = self.last / self.field.n == i / self.field.n;
        let fast = (v - r.vel).length();
        (1..=2).contains(&part)
            && !i.is_multiple_of(self.field.n)
            && self.owner.is_none()
            && self.trial.is_none()
            && self.jump[i].is_none()
            // A shot or clearance from an opponent simply hits the body.
            && fast < if mate { 24. } else { 13. }
            && (self.pending == Some(i) || matches!(self.roles[i], "race" | "free"))
            // The ball has to arrive in front of the player.
            && flat(p - r.pos).dot(r.face) > 0.
    }
    /// Take the pace off and let the ball drop in front of the feet. The
    /// harder it arrives, the further it runs away.
    pub(super) fn cushioned(&self, i: usize, v: V) -> V {
        let r = self.players[i];
        let slip = 0.5 + 0.05 * (v - r.vel).length();
        r.vel * 0.8 + r.face * slip + UP * 0.3
    }
    /// Closed down with no way forward: keep the body between opponent and
    /// ball. Returns the direction in which the ball is moved.
    pub(super) fn shield(&self, i: usize, p: V, threat: V) -> Option<V> {
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let near = if self.roles[i] == "shield" { 2.5 } else { 1.9 };
        if i.is_multiple_of(f.n)
            || self.held
            || threat.length() > near
            // Opponent already behind: just run.
            || threat.normalize_or_zero().dot(d) > 0.45
            || f.byline(team, p)
            // In front of goal there are better things to do.
            || (f.z - p.dot(d) < 20. && p.x.abs() < 12.)
        {
            return None;
        }
        let away = threat.normalize_or(d);
        // Do not get trapped against the lines.
        let edge = |q: f32, limit: f32| -q.signum() * (q.abs() - limit + 4.).clamp(0., 4.) * 0.4;
        let field = V::new(edge(p.x, f.x), 0., edge(p.z, f.z));
        Some((away + d * 0.35 + field).normalize_or(d))
    }
}
