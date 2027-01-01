//! Time that a body needs for what it does, in live matches only: the
//! backswing before a kick, getting up after a dive, and a ball held for a
//! throw-in. Training and replays keep their shorter timing.
use super::*;

/// From the landing of a diving save until the keeper is back on the feet.
const GET_UP: u32 = 156;
/// The thrower picks the ball up this long before the throw.
const PICK_UP: u32 = 150;
/// How long the ball takes from the grass to above the head.
const RAISE: u32 = 84;

impl Match {
    /// Ticks between the decision to kick and the earliest touch. A player
    /// under pressure hurries, and a push ahead needs no swing at all.
    pub(super) fn backswing(&self, i: usize, kind: &str) -> u32 {
        if !self.live_control || kind == "knock" {
            return 0;
        }
        let swing = if matches!(kind, "shot" | "long" | "cross") {
            30
        } else {
            22
        };
        if self.closest(i) < 1.3 { 14 } else { swing }
    }

    /// The leg is still on its way back. The ball may be nudged along, not struck.
    pub(super) fn winding(&self, i: usize) -> bool {
        self.strike
            .is_some_and(|(id, plan, t)| id == i && self.tick - t < self.backswing(i, plan.kind))
    }

    /// A save at full stretch ends on the ground. The gloves stay passive
    /// until the keeper has got up. A caught ball is held meanwhile.
    pub(super) fn ground_keeper(&mut self, i: usize, p: V) {
        let r = self.players[i];
        let aside = (p - r.pos).dot(side(r.face)).abs();
        if !self.live_control || !i.is_multiple_of(self.field.n) || self.held {
            return;
        }
        if aside > 0.48 && p.y < 1.7 && self.jump[i].is_none() {
            let k = &mut self.keepers[i / self.field.n];
            k.grounded = self.tick + GET_UP;
            k.recover = k.recover.max(k.grounded);
        }
    }

    pub(super) fn grounded(&self, i: usize) -> bool {
        i.is_multiple_of(self.field.n) && self.tick < self.keepers[i / self.field.n].grounded
    }

    /// The ball goes up with the hands, `left` ticks before the throw.
    pub(super) fn lift_throw(&self, s: Restart, left: u32, ball: &mut RigidBody) {
        if !self.live_control || s.kind != "throw" || left > PICK_UP {
            return;
        }
        let u = ((PICK_UP - left) as f32 / RAISE as f32).min(1.);
        let u = u * u * (3. - 2. * u);
        let r = self.players[self.last];
        // Up in front of the body, then back over the head.
        let ahead = 0.32 * (1. - u) + 0.34 * (u * (1. - u) * 4.) * 0.5;
        let at = r.pos + r.face * ahead + UP * (R + (1.94 - R) * u);
        ball.set_translation(at, true);
        ball.set_linvel(V::ZERO, true);
        ball.set_angvel(V::ZERO, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(live: bool) -> Match {
        let mut m = Match::new(Options {
            calibrated: true,
            size: 11,
            ..Options::default()
        });
        m.live_control = live;
        m.tick = 500;
        for (i, r) in m.players.iter_mut().enumerate() {
            r.pos = V::new(i as f32 * 3., 0., 0.);
        }
        m
    }

    #[test]
    fn a_kick_waits_for_its_backswing_only_in_live_matches() {
        let plan = |kind| Plan {
            kind,
            target: V::ZERO,
            receiver: None,
        };
        for (kind, ticks) in [("shot", 30), ("pass", 22), ("knock", 0)] {
            let mut m = setup(true);
            m.strike = Some((3, plan(kind), m.tick));
            assert_eq!(m.backswing(3, kind), ticks);
            assert_eq!(m.winding(3), ticks > 0);
            assert!(!m.winding(4));
            m.tick += ticks;
            assert!(!m.winding(3));
        }
        let mut m = setup(true);
        m.players[14].pos = m.players[3].pos + V::X;
        assert_eq!(m.backswing(3, "shot"), 14);
        assert_eq!(setup(false).backswing(3, "shot"), 0);
    }

    #[test]
    fn a_keeper_gets_up_after_a_save_at_full_stretch() {
        let mut m = setup(true);
        let r = m.players[0];
        m.ground_keeper(0, r.pos + side(r.face) * 0.2 + UP);
        assert!(!m.grounded(0));
        m.ground_keeper(0, r.pos + side(r.face) * 0.9 + UP * 0.4);
        assert!(m.grounded(0) && m.keepers[0].recover >= m.tick + GET_UP);
        m.tick += GET_UP;
        assert!(!m.grounded(0));
        let mut m = setup(false);
        m.ground_keeper(0, r.pos + side(r.face) * 0.9 + UP * 0.4);
        assert!(!m.grounded(0));
    }

    #[test]
    fn the_ball_rises_smoothly_for_a_throw() {
        let mut sim = Sim::new(Options {
            size: 11,
            seconds: 6,
            ..Options::default()
        })
        .unwrap();
        sim.m.live_control = true;
        sim.m.last = 5;
        let call = Restart::new("throw", 0, V::ZERO);
        let id = sim.id;
        let mut last: Option<V> = None;
        for left in (1..=PICK_UP).rev() {
            sim.m.lift_throw(call, left, &mut sim.world.bodies[id]);
            let p = sim.ball().translation();
            if let Some(q) = last {
                assert!(p.distance(q) < 0.05 && p.y >= q.y - 1e-5);
            }
            last = Some(p);
        }
        assert!((last.unwrap().y - 1.94).abs() < 1e-4);
    }
}
