//! Resolve the boot's measured sweep before recoil, spin and the free-ball
//! possession trial. Nothing here moves the ball between contacts.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Boot {
    pub point: V,
    pub normal: V,
    pub speed: V,
    pub incoming: V,
    pub spin: V,
    pub fraction: f32,
}

impl Match {
    pub(super) fn settle_boot(&self, i: usize, action: &str, b: Boot, out: V) -> V {
        let r = self.players[i];
        let v = b.incoming;
        let n = b.normal;
        let relative = v - r.vel;
        // A kick, a header or a body contact breaks the sequence. An opposing
        // boot can squeeze the same ball before either leg has reloaded.
        let prior = self.data.contacts.last().filter(|c| {
            matches!(c.action, "trap" | "dribble" | "block")
                && (c.part == PARTS[3] || c.part == PARTS[4])
        });
        let elapsed = prior.map_or(f32::INFINITY, |c| {
            (self.tick.saturating_sub(c.tick) as f32 + b.fraction - c.fraction).max(0.) * DT
        });

        // A first interception still gets the usual receiving touch. On a
        // third alternating contact neither ankle has time to present a new
        // receiving surface. Resolve the squeeze instead of repeatedly
        // setting the ball to each runner's desired dribbling velocity.
        let jammed = elapsed < 0.045
            && matches!(action, "trap" | "block")
            && prior.is_some_and(|c| {
                c.player != i
                    && matches!(c.action, "trap" | "block")
                    && (action == "trap" || c.action == "trap")
                    && self.data.contacts.iter().rev().nth(1).is_some_and(|a| {
                        a.player == i
                            && c.tick.saturating_sub(a.tick) <= 5
                            && matches!(a.action, "trap" | "block" | "dribble")
                            && (a.part == PARTS[3] || a.part == PARTS[4])
                    })
            });

        if (action == "block" && elapsed < 0.12) || jammed {
            // A reaching toe can sweep very fast without the support of a
            // planted leg. Keep the actual collision normal and friction;
            // limit the closing speed that can load the compliant ankle.
            let ankle = b.speed - r.vel;
            let loaded = ankle.clamp_length_max(0.55 + 27. * elapsed);
            let surface = relative + b.spin.cross(-R * n) - loaded;
            let closing = (b.speed - v).dot(n).max(0.);
            // Even when the body is receding the toe still compresses the
            // ball. Never replace an approaching sweep with a missed hit.
            let compression = closing.min((-surface.dot(n)).max((0.18 * closing).min(0.75)));
            let slip = surface - n * surface.dot(n);
            let bounced = v + header::contact_impulse(slip - n * compression, n, 0.10, 4.) / MASS;
            // Two opposed boots pin the ball. Compression can do work along
            // the open side of their wedge instead of reflecting the ball
            // back into the other boot every physics step. On the turf the
            // ground blocks a downward escape. Spend only measured closing
            // speed not already transferred to the normal rebound.
            if elapsed < 0.045
                && let Some(c) = prior.filter(|c| c.player != i && (jammed || c.action == "block"))
            {
                let other = (V::from_array(c.ball) - V::from_array(c.center)).normalize_or_zero();
                let pinch = -n.dot(other);
                if pinch > 0.25 || (jammed && pinch > -0.4) {
                    let mut axis = n + other;
                    if b.point.y < R + 0.06 {
                        axis.y = axis.y.max(0.32);
                    }
                    let exit = axis.normalize_or_zero();
                    let available = (closing - compression).clamp(0., 6.);
                    let release = (available * pinch.max(0.25).sqrt()
                        - (bounced - r.vel).dot(exit).max(0.))
                    .max(0.);
                    return bounced + exit * release;
                }
            }
            return bounced;
        }

        if action == "trap" {
            // In a balanced low reception the boot gives with the pass.
            // Reduce slip relative to the moving runner, without gaining
            // extra impulse or pulling the ball back toward the foot.
            let reach = flat(b.point - r.pos).length();
            let control = ((0.74 - reach) / 0.24).clamp(0., 1.)
                * ((16. - relative.length()) / 5.).clamp(0., 1.)
                * ((0.34 - b.point.y) / 0.14).clamp(0., 1.)
                * self.technique(i);
            let lag = (out - r.vel).length();
            let mut settled = out;
            if control > 0. && lag > 0.85 && (out - v).dot(n) > 0. {
                let cushion = r.vel + (out - r.vel).clamp_length_max(0.85);
                let change = out.lerp(cushion, 0.65 * control) - v;
                if change.dot(n) > 0. {
                    settled = v + change.clamp_length_max((out - v).length());
                }
            }
            if self.composure && elapsed > 0.10 && control > 0. {
                return self.receive_under_pressure(i, b, settled, control);
            }
            return settled;
        }

        // A quick second graze is not another full dribble stroke. Keep
        // normal running strides and the initial receiving impulse intact.
        if action == "dribble" && elapsed < 0.06 && prior.is_some_and(|c| c.player == i) {
            return v + (out - v).clamp_length_max(0.45 + elapsed * 52.);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(last: usize, action: &'static str) -> (Match, Boot) {
        let mut m = Match::new(Options {
            size: 11,
            realism_pass: true,
            ..Default::default()
        });
        m.tick = 120;
        m.players[1] = Runner::new(V::ZERO, V::X, 0);
        let b = Boot {
            point: V::X * 0.42 + UP * R,
            normal: V::X,
            speed: V::X * 13.,
            incoming: -V::X * 3.,
            spin: V::ZERO,
            fraction: 0.75,
        };
        m.data.contacts.push(Contact {
            tick: m.tick - 2,
            fraction: 0.5,
            player: last,
            part: PARTS[4],
            action,
            ball: b.point.to_array(),
            center: V::ZERO.to_array(),
            before: V::ZERO.to_array(),
            after: b.incoming.to_array(),
            execution: None,
            heading: None,
        });
        (m, b)
    }

    #[test]
    fn both_own_and_opposing_boot_absorb_rapid_blocks_without_erasing_them() {
        for last in [1, 2, 12] {
            let (mut m, mut b) = scene(last, "block");
            let full = b.incoming
                + header::contact_impulse(b.incoming - b.speed, b.normal, 0.24, 8.) / MASS;
            let settled = m.settle_boot(1, "block", b, full);
            assert!(settled.x > 0. && settled.x < 2.);
            assert!(full.x > 15.);
            b.spin = UP * 22.;
            let angled = m.settle_boot(1, "block", b, full);
            assert_ne!(settled.z, angled.z);
            b.incoming = V::X * 6.;
            let nick = m.settle_boot(1, "block", b, full);
            assert!(nick.x > 6. && nick.x < 7.);
            m.tick += 15;
            assert_eq!(m.settle_boot(1, "block", b, full), full);
        }
    }

    #[test]
    fn opposed_boots_squeeze_the_ball_out_without_a_second_full_swing() {
        let (mut m, mut b) = scene(12, "block");
        let first = &mut m.data.contacts[0];
        first.center = (b.point + V::X * 0.17).to_array();
        let full = V::X * 16.;
        let pinched = m.settle_boot(1, "block", b, full);
        assert!(pinched.y > 0. && pinched.length() < 7.);
        // A passive, stationary toe has no unused swing to eject the ball.
        b.speed = V::ZERO;
        let stationary = m.settle_boot(1, "block", b, full);
        assert_eq!(stationary.y, 0.);
        b.speed = V::X * 13.;
        m.tick += 6;
        assert_eq!(m.settle_boot(1, "block", b, full).y, 0.);
    }

    #[test]
    fn a_first_interception_can_settle_but_a_pinned_return_cannot_repeat_it() {
        let (mut m, b) = scene(12, "trap");
        m.data.contacts[0].center = (b.point + V::X * 0.17).to_array();
        let guided = 0.6 * V::X;
        assert_eq!(m.settle_boot(1, "trap", b, guided), guided);
        let older = Contact {
            player: 1,
            tick: 116,
            ..m.data.contacts[0]
        };
        m.data.contacts.insert(0, older);
        let out = m.settle_boot(1, "trap", b, guided);
        assert!(out.is_finite() && out.y > 0.);
        m.data.contacts[0].action = "pass";
        assert_eq!(m.settle_boot(1, "trap", b, guided), guided);
        m.data.contacts[0].action = "trap";
        m.data.contacts[0].tick = 90;
        assert_eq!(m.settle_boot(1, "trap", b, guided), guided);
    }

    #[test]
    fn fresh_kick_is_not_a_reload_and_a_dribble_graze_still_transfers_momentum() {
        let (mut m, b) = scene(1, "pass");
        let full = V::X * 5.;
        assert_eq!(m.settle_boot(1, "block", b, full), full);
        assert_eq!(m.settle_boot(1, "dribble", b, full), full);
        m.data.contacts[0].action = "dribble";
        let result = m.settle_boot(1, "dribble", b, full);
        assert!(result.x > b.incoming.x && result.x < 0.);
        m.tick += 8;
        assert_eq!(m.settle_boot(1, "dribble", b, full), full);
    }

    #[test]
    fn a_low_pass_can_settle_in_stride_but_cannot_be_pulled_into_possession() {
        let (mut m, mut b) = scene(12, "pass");
        let runner = V::X * 5.;
        m.players[1].vel = runner;
        b.incoming = -V::X * 5.;
        let initial = V::X * 2.;
        // Retain the original impulse budget on a hard stop.
        assert_eq!(m.settle_boot(1, "trap", b, initial), initial);
        // A softer touch need not run away from a stationary receiver.
        m.players[1].vel = V::ZERO;
        let result = m.settle_boot(1, "trap", b, initial);
        assert!(result.x > 0. && result.x < initial.x);
        m.players[1].balance = 0.1;
        let tired = m.settle_boot(1, "trap", b, initial);
        assert!(tired.x > result.x);
        b.point.y = 0.35;
        assert_eq!(m.settle_boot(1, "trap", b, initial), initial);
        b.point.y = R;
        b.normal = -V::X;
        assert_eq!(m.settle_boot(1, "trap", b, initial), initial);
        assert_eq!(m.trial, None);
        assert_eq!(m.owner, None);
    }
}
