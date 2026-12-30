//! Where in the goal a header should go. The choice uses what the player can
//! see before the contact: the flight of the ball, the goalkeeper, bodies in
//! the way, and how far the ball has to be turned. It is only a wish. The
//! neck, the contact and the goalkeeper decide the rest.
use super::*;

/// Distances of a target from the middle of the goal and its height (m).
/// Headers in a match stray by some 15 degrees, so the posts and the bar are
/// left some room.
const OUTER: f32 = 2.35;
const INNER: f32 = 1.0;
const HEIGHT: f32 = 1.0;
/// The usual pace of a header (m/s).
const PACE: f32 = 12.;
/// Weights fitted on seeds 20200 to 20217 only.
const ROOM: f32 = 0.60;
const BLOCKED: f32 = -0.48;
const TURN: f32 = 0.48;
const MIDDLE: f32 = -0.03;

impl Match {
    pub(super) fn place_headers(&mut self) {
        for i in 0..self.placed.len() {
            if !self.aerial(i / self.field.n, aerial::contest::PLACE) {
                continue;
            }
            match self.header_clock(i) {
                None => self.placed[i] = None,
                Some(t) if t < -aim::LOCK => self.placed[i] = self.place_header(i, -t),
                // The neck is on its way.
                Some(_) => {}
            }
        }
    }

    /// Best point of the goal for a contact `left` seconds from now.
    fn place_header(&self, i: usize, left: f32) -> Option<V> {
        if !self.open_header(i) {
            return None;
        }
        let f = self.field;
        let team = i / f.n;
        let d = f.dir(team);
        let (ball, v) = self.sight;
        let p = flat(ball + v * left);
        if p.distance(d * f.z) > 15. || f.z - p.dot(d) < 0.35 {
            return None;
        }
        let course = flat(v).normalize_or(-d);
        let score = |x: f32| {
            let line = d * f.z + V::X * x - p;
            let length = line.length();
            let way = line / length;
            // Distance along the shot and beside it.
            let beside = |j: usize, lead: f32| {
                let q = self.players[j].pos + self.players[j].vel * lead - p;
                let along = q.dot(way).clamp(0., length);
                (along, (q - way * along).length())
            };
            let keeper = (1 - team) * f.n;
            let (along, aside) = beside(keeper, 0.3);
            // The keeper covers about a metre for every second of flight.
            let room = (aside - along / PACE).clamp(0., 2.5) / 2.5;
            let blocked = f
                .ids(1 - team)
                .filter(|&j| j != keeper && !f.gone(j))
                .map(|j| beside(j, 0.2))
                .filter(|&(along, _)| along > 0.3 && along < length)
                .map(|(along, aside)| smooth((0.9 - aside) / 0.6) * (1. - 0.05 * along))
                .fold(0., f32::max);
            let turn = course.angle_between(way) / std::f32::consts::PI;
            let inner = f32::from(x.abs() < 0.5 * (INNER + OUTER));
            ROOM * room + BLOCKED * blocked + TURN * turn + MIDDLE * inner
        };
        [-OUTER, -INNER, INNER, OUTER]
            .into_iter()
            .map(|x| (score(x), x))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, x)| d * f.z + V::X * x + UP * HEIGHT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blue 9 goes up ten metres out for a cross from `flank`.
    fn fixture(flags: u16, flank: f32) -> Match {
        let mut m = Match::new(Options {
            size: 11,
            aerial_ai: flags,
            ..Default::default()
        });
        m.line_up_away(0, 14., 20.);
        let d = m.field.dir(0);
        let at = d * (m.field.z - 10.);
        m.players[9] = Runner::new(at, d, 0);
        m.players[11] = Runner::new(d * (m.field.z - 1.), -d, 0);
        m.tick = 100;
        m.jump[9] = Some(90);
        let v = V::X * (-12. * flank) - UP * 3.;
        m.sight = (at + UP * 2.3 - flat(v) * 0.22, v);
        m
    }

    fn choice(m: &mut Match) -> Option<V> {
        m.lock_aims();
        m.placed[9]
    }

    #[test]
    fn the_choice_mirrors_and_needs_the_flag() {
        assert_eq!(choice(&mut fixture(61, 1.)), None);
        let l = choice(&mut fixture(573, 1.)).unwrap();
        let r = choice(&mut fixture(573, -1.)).unwrap();
        assert!((l.x + r.x).abs() < 1e-4 && l.x.abs() > 2. && l.z == r.z);
        let mut m = fixture(573, 1.);
        m.header_drill = true;
        assert_eq!(choice(&mut m), None);
    }

    #[test]
    fn a_keeper_or_a_body_in_the_line_sends_it_elsewhere() {
        for flank in [-1., 1.] {
            let usual = choice(&mut fixture(573, flank)).unwrap();
            let mut m = fixture(573, flank);
            m.players[11].pos.x = usual.x;
            let other = choice(&mut m).unwrap();
            assert!(other.x * usual.x < 0.);
            let mut m = fixture(573, flank);
            m.players[15].pos = m.players[9].pos.lerp(flat(usual), 0.3);
            assert_ne!(choice(&mut m).unwrap(), usual);
        }
    }

    #[test]
    fn it_is_locked_before_the_contact_and_forgotten_after() {
        let mut m = fixture(573, 1.);
        let first = choice(&mut m).unwrap();
        m.tick = 90 + 26;
        m.players[11].pos.x = first.x;
        assert_eq!(choice(&mut m), Some(first));
        m.jump[9] = None;
        assert_eq!(choice(&mut m), None);
    }
}
