use super::*;

// Compare all moving proxies on the same sub-tick clock, including after a deflection.
pub(super) fn resolve(
    c: Config,
    tick: u32,
    start: V,
    ball: &mut RigidBody,
    old: &[Rig],
    now: &[Rig],
    r: &mut Report,
) {
    let mut p = start;
    let mut end = ball.translation();
    let mut elapsed = 0.;
    for _ in 0..16 {
        let mut first = None;
        let mut fraction = 2.;
        for (i, a) in now.iter().enumerate() {
            for index in 0..if a.role == "keeper" { 7 } else { 5 } {
                // An exact two-glove tie must resolve on the mirrored hand.
                let j = match (c.right, index) {
                    (true, 5 | 6) => 11 - index,
                    (true, 3 | 4) => 7 - index,
                    _ => index,
                };
                let from = old[i].points[j];
                let motion = a.points[j] - from;
                let origin = from + motion * elapsed;
                let (_, hit) = header::sweep_radius(
                    p - origin,
                    end - p - motion * (1. - elapsed),
                    R + a.radius(j),
                );
                if let Some(u) = hit
                    && u < fraction
                {
                    fraction = u;
                    first = Some((i, j, from, motion));
                }
            }
        }
        // Rapier already integrated the unperturbed step. A new downward
        // impulse can hit turf in the substep left after a save or block.
        if elapsed > 0. && end.y < R && p.y > end.y && ball.linvel().y < 0. {
            let u = ((p.y - R) / (p.y - end.y)).clamp(0., 1.);
            if u < fraction {
                p = p.lerp(end, u);
                p.y = R;
                elapsed += u * (1. - elapsed);
                let incoming = ball.linvel();
                let arm = -R * UP;
                let relative = incoming + ball.angvel().cross(arm);
                let impulse = header::contact_impulse(relative, UP, 0.565, f32::INFINITY);
                let outgoing = incoming + impulse / MASS;
                end = p + outgoing * ((1. - elapsed) * DT);
                ball.set_translation(end, true);
                ball.set_linvel(outgoing, true);
                ball.set_angvel(ball.angvel() + arm.cross(impulse) / flight::INERTIA, true);
                r.events.push(Event {
                    tick,
                    time_s: (tick as f32 - 1. + elapsed) * DT,
                    role: "pitch",
                    part: "turf",
                    action: "bounce",
                    ball: p.to_array(),
                    center: flat(p).to_array(),
                    radius: 0.,
                    incoming: incoming.to_array(),
                    outgoing: outgoing.to_array(),
                });
                continue;
            }
        }
        let Some((i, j, from, motion)) = first else {
            break;
        };
        let a = now[i];
        p = p.lerp(end, fraction);
        elapsed += fraction * (1. - elapsed);
        let center = from + motion * elapsed;
        let n = (p - center).normalize_or_zero();
        let arm = -R * n;
        let incoming = ball.linvel();
        let relative = incoming + ball.angvel().cross(arm) - motion / DT;
        let mut action = match (a.role, j) {
            (_, 3 | 4) if c.team() && a.phase != "strike" && a.role != "keeper" => match a.phase {
                "finish" => "follow_up",
                "press" => "tackle",
                "carry" => "dribble",
                "race" => "collect",
                _ => "deflection",
            },
            ("kicker", 3 | 4) => "strike",
            ("carrier", 3 | 4) => "dribble",
            ("marker", 0) => "clearance",
            ("forward", 0) => match c.scene {
                "dive" => "diving_header",
                "glance" => "glance",
                "layoff" => "layoff",
                "smash" => "downward",
                _ => "header",
            },
            ("defender", 3 | 4) => match c.scene {
                "slide" => "slide",
                "intercept" => "intercept",
                "block" => "block",
                _ => "poke",
            },
            ("support", 3 | 4) => "follow_up",
            ("keeper", 5 | 6) => keeper::handling(c, a, relative, n),
            ("keeper", _) => "body_save",
            _ => "block",
        };
        if action == "catch"
            && r.events
                .iter()
                .rev()
                .any(|e| e.role == "keeper" && tick - e.tick < 30)
        {
            action = "deflect";
        }
        let (e, mass, friction) = match action {
            "strike" | "follow_up" => (STRIKE.restitution, 7., 1.),
            "collect" => (0.12, 5., 0.85),
            "dribble" => (0.38, 7., 0.58),
            "layoff" => (0.24, 3.8, 0.85),
            "glance" => (0.37, 4., 0.55),
            "catch" | "spill" => (0.04, 9., 1.),
            "punch" => (0.68, 12., 1.),
            "parry" => (0.42, 9., 1.),
            "intercept" => (0.15, 8., 1.),
            _ => (0.32, 12., 1.),
        };
        let raw = if j == 0 && !matches!(action, "glance" | "layoff") {
            header::impulse(relative, n)
        } else {
            header::contact_impulse(relative, n, e, mass)
        };
        if raw.length_squared() < 1e-12 {
            break;
        }
        let dv = raw.lerp(n * raw.dot(n), 1. - friction) / MASS;
        let mut outgoing = incoming + dv;
        if action == "catch" {
            r.held = true;
            outgoing = motion / DT;
            ball.set_angvel(V::ZERO, true);
            end = p + outgoing * ((1. - elapsed) * DT);
        } else {
            // At simultaneous turf/body contact a downward-only impulse can
            // oscillate forever between the two surfaces. The turf supplies
            // the vertical reaction; satisfy separation along the remaining
            // horizontal normal in the same solve.
            if p.y <= R && n.y >= 0. && outgoing.y < 0. {
                // Rapier already has a resting turf constraint (with contact
                // slop). Don't teleport to y=R for a second, zero-time bounce.
                outgoing.y = 0.;
            } else if p.y <= R + 0.003
                && n.y < 0.
                && outgoing.y < 0.
                && flat(n).length_squared() > 1e-5
            {
                outgoing.y = 0.;
                let closing = (motion / DT - outgoing).dot(n).max(0.);
                // Bound squeeze response for an almost vertical normal.
                outgoing += (flat(n) * (closing / flat(n).length_squared()))
                    .clamp_length_max(relative.length());
            }
            end += (outgoing - incoming) * ((1. - elapsed) * DT);
            ball.set_angvel(
                ball.angvel() + arm.cross(raw) / flight::INERTIA * friction,
                true,
            );
        }
        if c.team() && action == "follow_up" && outgoing.z >= 0. {
            action = "miscue";
        }
        if a.role == "carrier" && a.phase != "dribble" {
            action = "deflection";
        }
        ball.set_translation(end, true);
        ball.set_linvel(outgoing, true);
        if !c.team()
            && matches!(a.role, "support" | "forward" | "marker" | "defender")
            && r.events
                .iter()
                .any(|e| e.role == "keeper" || e.part == "head")
        {
            r.second_ball.get_or_insert(a.role);
        }
        r.events.push(Event {
            tick,
            time_s: (tick as f32 - 1. + elapsed) * DT,
            role: a.role,
            part: PARTS[j],
            action,
            ball: p.to_array(),
            center: center.to_array(),
            radius: a.radius(j),
            incoming: incoming.to_array(),
            outgoing: outgoing.to_array(),
        });
        if r.held || elapsed >= 1. {
            break;
        }
    }
}
