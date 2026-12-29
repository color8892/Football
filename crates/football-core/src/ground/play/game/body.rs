use super::*;

/// Kinematics at the swept sphere contact, in world coordinates.
pub(super) struct ChestContact {
    pub point: V,
    pub normal: V,
    pub face: V,
    pub torso: V,
    pub incoming: V,
    pub spin: V,
}

pub(super) struct Reception {
    pub velocity: V,
    pub controlled: bool,
}

/// A ball taken on the chest or thigh, on its way down to the feet.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cushion {
    pub player: usize,
    /// Who played it before, so that a pass still counts as completed.
    pub from: usize,
    pub passed: bool,
}
impl Match {
    /// The ball is free after impact. "Controlled" only means it is within
    /// a step of the receiver at the estimated time it reaches the grass.
    pub(super) fn chest_receive(&self, i: usize, hit: ChestContact) -> Option<Reception> {
        let r = self.players[i];
        // Rotation about the hips and the actual motion of the upper body
        // already include the withdrawal of the chest. Never add it twice.
        let motion = (hit.torso - r.vel).clamp_length_max(3.);
        let front = hit.normal.dot(hit.face);
        if front <= 0. || !self.cushions(i, 1, hit.incoming - motion, hit.point) {
            return None;
        }
        let rel = hit.incoming + hit.spin.cross(-R * hit.normal) - r.vel - motion;
        let closing = -rel.dot(hit.normal);
        if closing <= 0. {
            return None;
        }
        let slip = (rel + hit.normal * closing).length();
        // A square reception allows more give. A grazing, spinning or fast
        // ball exhausts that compliance. Tangential momentum is exchanged
        // only through friction, with spin updated by the shared solver.
        let load = closing.hypot(1.3 * slip);
        let give = smooth((front - 0.15) / 0.70)
            * smooth((r.balance - 0.2) / 0.7)
            * self.technique(i)
            * smooth((22. - load) / 9.);
        let impulse = header::contact_impulse(rel, hit.normal, 0.28 - 0.17 * give, 8.);
        let velocity = hit.incoming + impulse / MASS;
        let drop = (hit.point.y - R).max(0.);
        let time = (velocity.y + (velocity.y.powi(2) + 19.62 * drop).sqrt()) / 9.81;
        let landing = flat(hit.point - r.pos + (velocity - r.vel) * time);
        Some(Reception {
            velocity,
            controlled: give > 0.28 && landing.length() < 1.45 && landing.dot(hit.face) > -0.25,
        })
    }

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

#[cfg(test)]
mod tests;
