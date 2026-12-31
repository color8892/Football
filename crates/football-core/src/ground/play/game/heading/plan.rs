//! An AI header chooses a target and a motor effort. The actual sweep,
//! steering limit and collision still determine the ball's release.
use super::*;

impl Match {
    // Physical contact has the same response for a given pose regardless
    // of who provided the input. Target choice is only for the built-in AI.
    pub(super) fn open_header(&self, i: usize) -> bool {
        self.composure
            && !self.header_drill
            && self.routine.is_none()
            && !i.is_multiple_of(self.field.n)
    }

    pub(in super::super) fn ai_heading(&self, i: usize) -> bool {
        self.open_header(i)
            && (!self.live_control || i >= self.field.n || self.finish_of(i).is_some())
            && self.pilot[i].is_none()
    }

    pub(in super::super) fn heading_plan(&self, i: usize, p: V) -> Option<(V, f32)> {
        if self.relayed[i].is_some() {
            return self.relayed[i];
        }
        if !self.ai_heading(i) || self.assisted_header(i).is_some() {
            return None;
        }
        let f = self.field;
        let r = self.players[i];
        let team = i / f.n;
        let d = f.dir(team);
        // During the wind-up the ball may still be several metres away.
        // Classify the play at the receiver, not at the crosser.
        let at = r.pos + flat(p - r.pos).clamp_length_max(0.48);
        let depth = at.dot(d);
        let goal = d * f.z;
        let range = at.distance(goal);
        let danger = f.z + depth < 18.;
        let pressed = self.closest(i) < 1.65 || self.contest(i) > 0.;
        let attacking = range < 15. && f.z - depth > 0.35 && at.x.abs() < 11.;
        let finish = || {
            if let Some(point) = self.placed[i] {
                return (point, 7.);
            }
            let keeper = self.players[(1 - team) * f.n].pos;
            let corner = if keeper.x > at.x * 0.2 { -1. } else { 1. };
            let width = if pressed { 1.65 } else { 2.35 };
            (goal + V::X * (corner * width) + UP * 0.77, 7.)
        };
        if attacking && (!pressed || range < 7.5 || self.finish_at_goal(i)) {
            return Some(finish());
        }
        // Do not try to cushion a contested cross inside the own box.
        if !danger || !pressed {
            let offside = f.offside(team, at, &self.players);
            let mut best = None;
            let mut score = f32::NEG_INFINITY;
            for j in f.ids(team) {
                if j == i || j.is_multiple_of(f.n) || offside & (1 << j) != 0 {
                    continue;
                }
                let q = self.players[j];
                let to = q.pos + q.vel * 0.38;
                let line = to - at;
                let distance = line.length();
                if !(2.2..10.).contains(&distance)
                    || line.dot(r.face) < -0.5 * distance
                    || (danger && line.dot(d) < 1.)
                {
                    continue;
                }
                let way = line / distance;
                let mut room = 4_f32;
                for k in f.ids(1 - team) {
                    let rival = self.players[k];
                    let delta = rival.pos - at;
                    let along = delta.dot(way).clamp(0., distance);
                    let closing = rival.vel * (along / 8.).min(0.45);
                    if along > 0.6 && (delta + closing - way * along).length() < 0.80 {
                        room = 0.;
                        break;
                    }
                    room = room.min((rival.pos + rival.vel * 0.45).distance(to));
                }
                let value = room - 0.18 * distance + 0.09 * line.dot(d);
                if room > 1.75 && value > score {
                    best = Some((to + UP * 0.32, 1.65));
                    score = value;
                }
            }
            if best.is_some() {
                return best;
            }
        }
        if danger {
            let wide = if at.x.abs() < 0.5 { d.z } else { at.x.signum() };
            return Some((at + d * 10. + V::X * (wide * 8.) + UP * 6., 7.));
        }
        attacking.then(finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(range: f32) -> (Match, V) {
        let mut m = Match::new(Options {
            size: 11,
            composure: true,
            ..Default::default()
        });
        m.line_up_away(0, 14., 20.);
        let at = F * (m.field.z - range);
        m.players[9] = Runner::new(at, F, 0);
        m.players[11] = Runner::new(F * (m.field.z - 1.) + V::X, -F, 0);
        m.players[8] = Runner::new(at + V::X * 5., F, 0);
        m.tick = 100;
        (m, at + UP * 1.8)
    }

    #[test]
    fn pressure_prefers_a_free_layoff_unless_close_to_goal() {
        let (mut m, p) = fixture(11.);
        let (finish, hard) = m.heading_plan(9, p).unwrap();
        assert!(finish.x < 0. && finish.dot(F) == m.field.z);
        m.players[12].pos = flat(p) - V::X;
        let (target, soft) = m.heading_plan(9, p).unwrap();
        assert_eq!(flat(target), m.players[8].pos);
        assert!(soft < hard && m.head_snap(9, p) == soft);
        m.players[13].pos = flat(p) + V::X * 2.;
        let (aim, effort) = m.heading_plan(9, p).unwrap();
        assert!(aim.x.abs() < finish.x.abs() && effort == hard);
        m.players[13].pos = V::ZERO;
        m.players[8].pos += F * 2.;
        assert_eq!(m.heading_plan(9, p).unwrap().1, hard);
        let (mut m, p) = fixture(6.);
        m.players[12].pos = flat(p) - V::X;
        assert_eq!(m.heading_plan(9, p).unwrap().1, hard);
    }

    #[test]
    fn a_contested_clearance_goes_up_and_away_from_own_goal() {
        let (mut m, p) = fixture(97.);
        m.players[8].pos += F * 2.;
        assert!(m.heading_plan(9, p).unwrap().1 < 2.);
        m.players[12].pos = flat(p) - V::X;
        let (target, effort) = m.heading_plan(9, p).unwrap();
        assert!(target.y > p.y && target.x.abs() > 6. && (target - p).dot(F) > 8.);
        assert_eq!(effort, 7.);
    }

    #[test]
    fn manual_headers_share_contact_physics_without_ai_aim() {
        let (mut m, p) = fixture(12.);
        let n = (F + V::X * 0.8).normalize();
        let v = -F * 12.;
        let hit =
            |m: &Match| m.drive_header(9, p, v, n, V::ZERO, Heading::measure(F, n, v, 0., 1.));
        m.composure = false;
        let reference = hit(&m);
        m.composure = true;
        m.header_drill = true;
        assert_eq!(hit(&m), reference);
        m.header_drill = false;
        m.live_control = true;
        assert!(m.ai_heading(12));
        assert!(m.heading_plan(9, p).is_none());
        let manual = hit(&m);
        assert_ne!(manual, reference);
        m.live_control = false;
        m.pilot[9] = Some(Command::default());
        assert!(m.heading_plan(9, p).is_none());
        assert_eq!(hit(&m), manual);
        m.pilot[9] = None;
        assert!(m.heading_plan(9, p).is_some());
    }
}
