//! First touches are impulses at an actual boot sweep. Pressure influences
//! the angle presented by the receiver, never the path after contact.
use super::*;

/// A blocked toe yields at the ankle before it can reach again. Keep the
/// normal toe speed and leg limits; don't mask repeated collisions.
pub(super) fn unload(hits: &[Contact], now: u32, i: usize, foot: usize, hip: V, aim: V) -> V {
    let last = hits
        .iter()
        .rev()
        .take_while(|c| {
            now.saturating_sub(c.tick) < 12 && matches!(c.action, "block" | "trap" | "dribble")
        })
        .find(|c| c.player == i && c.part == PARTS[3 + foot]);
    let Some(c) = last.filter(|c| c.action == "block") else {
        return aim;
    };
    let center = V::from_array(c.center);
    let normal = flat(V::from_array(c.ball) - center).normalize_or_zero();
    let flex = ((12. - now.saturating_sub(c.tick) as f32) / 6.).clamp(0., 1.);
    let withdrawn = hip
        + flat(center - hip - normal * 0.21).clamp_length_max(0.37)
        + UP * (aim.y + 0.045).min(0.22);
    aim.lerp(withdrawn, flex)
}

impl Match {
    pub(super) fn receive_under_pressure(
        &self,
        i: usize,
        b: settle::Boot,
        out: V,
        control: f32,
    ) -> V {
        let f = self.field;
        let r = self.players[i];
        if self.pilot[i].is_some()
            || i.is_multiple_of(f.n)
            || b.point.z.abs() > f.z - f.area()
            || self.jump[i].is_some()
        {
            return out;
        }
        let v = b.incoming;
        let n = b.normal;
        let impulse = out - v;
        let load = impulse.dot(n);
        if load <= 0. || (v - b.speed).dot(n) >= 0. {
            return out;
        }
        // Look one short stride ahead. Opponents arriving from both sides
        // cancel the lateral opening rather than arbitrarily choosing one.
        let pressure = f
            .ids(1 - i / f.n)
            .fold(V::ZERO, |sum, j| {
                let rival = self.players[j];
                let gap = flat(b.point) - rival.pos + (r.vel - rival.vel) * 0.12;
                let weight = ((3.2 - gap.length()) / 2.4).clamp(0., 1.);
                sum + gap.normalize_or_zero() * weight
            })
            .clamp_length_max(1.);
        if pressure == V::ZERO {
            return out;
        }
        let lateral = side(r.face);
        let open = lateral.dot(pressure);
        let speed = (v - r.vel).length();
        let soft = ((14. - speed) / 10.).clamp(0., 1.);
        // Firm passes need more give and leave less friction available
        // for steering. A soft pass can be rolled into the open lane.
        let guide = r.vel
            + (out - r.vel).clamp_length_max(0.55 + 0.65 * soft)
            + lateral * open * (0.45 + soft);
        let change = (guide - out) * control * pressure.length();
        let tangent = change - n * change.dot(n);
        let adjusted = impulse + tangent.clamp_length_max(load * 0.36);
        v + adjusted.clamp_length_max(impulse.length())
    }

    // A loose ball controlled in stride is playable sooner than a bouncing
    // one at full extension. The trial still fails at the usual thresholds.
    pub(super) fn recovery_ticks(&self, i: usize, p: V, v: V) -> u32 {
        if !self.composure || !self.loose || self.pilot[i].is_some() {
            return 22;
        }
        let r = self.players[i];
        let slip = ((v - r.vel).length() / 5.).min(1.);
        let stretch = ((flat(p).distance(r.pos) - 0.4) / 0.41).clamp(0., 1.);
        let height = ((p.y - R) / 0.31).clamp(0., 1.);
        let pressure = (1.6 - self.closest(i)).clamp(0., 1.);
        (17. + 7. * slip + 4. * stretch.max(height) + 4. * pressure).round() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> (Match, settle::Boot) {
        let mut m = Match::new(Options {
            size: 11,
            composure: true,
            ..Default::default()
        });
        for r in &mut m.players {
            *r = Runner::new(V::X * 10., -F, 0);
        }
        m.players[1] = Runner::new(V::ZERO, F, 0);
        let b = settle::Boot {
            point: F * 0.38 + UP * R,
            normal: F,
            speed: V::ZERO,
            incoming: -F * 4.,
            spin: V::ZERO,
            fraction: 0.5,
        };
        (m, b)
    }

    #[test]
    fn receiver_opens_away_from_pressure_without_adding_impulse() {
        let (mut m, mut b) = scene();
        let out = F * 0.65;
        assert_eq!(m.settle_boot(1, "trap", b, out), out);
        for wing in [-1., 1.] {
            m.players[12].pos = flat(b.point) + V::X * wing;
            let guided = m.settle_boot(1, "trap", b, out);
            assert!(guided.x * wing < -0.5);
            assert!((guided - b.incoming).length() <= (out - b.incoming).length() + 0.0001);
            assert!((guided - b.incoming).dot(b.normal) > 0.);
            b.incoming = -F * 13.;
            let firm = m.settle_boot(1, "trap", b, out);
            assert!(firm.x.abs() < guided.x.abs());
            b.incoming = -F * 4.;
        }
        m.pilot[1] = Some(Command::default());
        assert_eq!(m.settle_boot(1, "trap", b, out), out);
        m.pilot[1] = None;
        m.composure = false;
        assert_eq!(m.settle_boot(1, "trap", b, out), out);
    }

    #[test]
    fn only_the_blocked_boot_yields_and_a_new_kick_ends_the_recoil() {
        let (_, b) = scene();
        let aim = b.point;
        let c = Contact {
            tick: 100,
            fraction: 0.5,
            player: 1,
            part: PARTS[3],
            action: "block",
            ball: aim.to_array(),
            center: (aim - F * 0.17).to_array(),
            before: b.incoming.to_array(),
            after: F.to_array(),
            execution: None,
            heading: None,
        };
        let toe = |hits: &[Contact], tick, foot| unload(hits, tick, 1, foot, V::ZERO, aim);
        let short = toe(&[c], 102, 0);
        assert!(short.dot(F) < aim.dot(F) && short.y > aim.y);
        assert!(toe(&[c], 109, 0).dot(F) > short.dot(F));
        assert_eq!(toe(&[c], 112, 0), aim);
        assert_eq!(toe(&[c], 102, 1), aim);
        let kick = Contact {
            tick: 101,
            player: 12,
            action: "pass",
            ..c
        };
        assert_eq!(toe(&[c, kick], 102, 0), aim);
    }

    #[test]
    fn loose_ball_needs_more_time_when_fast_stretched_or_contested() {
        let (mut m, b) = scene();
        assert_eq!(m.recovery_ticks(1, b.point, V::ZERO), 22);
        m.loose = true;
        let easy = m.recovery_ticks(1, b.point, V::ZERO);
        let fast = m.recovery_ticks(1, b.point, b.incoming);
        assert_eq!(easy, 17);
        assert!(fast > easy);
        m.players[12].pos = V::X;
        let hard = m.recovery_ticks(1, b.point + F * 0.35, b.incoming);
        assert!(hard > fast && hard <= 32);
        assert!(m.owner.is_none());
        m.composure = false;
        assert_eq!(m.recovery_ticks(1, b.point, V::ZERO), 22);
    }
}
