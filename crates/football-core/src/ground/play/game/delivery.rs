//! Open-play service. Only the kick is planned. From boot contact onwards
//! both attackers and defenders must read the actual spinning ball.
use super::*;
pub mod carrier;
mod manual;
#[cfg(test)]
mod placement;
pub mod policy;
pub mod receiver;
pub mod winger;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CrossStyle {
    Driven,
    Inswing,
    Outswing,
    Half,
    Lofted,
}

impl CrossStyle {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "inswing" => Ok(Self::Inswing),
            "outswing" => Ok(Self::Outswing),
            "driven" => Ok(Self::Driven),
            "half" => Ok(Self::Half),
            "lofted" => Ok(Self::Lofted),
            _ => Err(format!(
                "unknown cross style {s:?}, expected inswing, outswing, driven, half or lofted"
            )),
        }
    }

    // Average horizontal speed, minimum flight time, desired meeting
    // height, extra lead towards goal, topspin and inward curl in rad/s.
    fn profile(self, marked: bool) -> Profile {
        let (pace, hang, height, lead, top, curl) = match self {
            Self::Driven => (23.5, 0.60, 0.76, 0.72, 19., 0.),
            Self::Half => (20.5, 0.78, 1.16, 0.22, 7., 0.),
            Self::Inswing => (18.8, 1.04, if marked { 2.04 } else { 1.60 }, 0.48, -9., 35.),
            Self::Outswing => (
                18.0,
                1.10,
                if marked { 2.04 } else { 1.65 },
                -0.58,
                -13.,
                -33.,
            ),
            Self::Lofted => (14.3, 1.58, 2.10, 0.08, -26., 0.),
        };
        Profile {
            pace,
            hang,
            height,
            lead,
            top,
            curl,
        }
    }
}

struct Profile {
    pace: f32,
    hang: f32,
    height: f32,
    lead: f32,
    top: f32,
    curl: f32,
}

/// Target is a meeting point above ground. Landing is an uninterrupted
/// flight prediction from the *actual* post-contact velocity and spin.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Delivery {
    pub tick: u32,
    pub player: usize,
    pub receiver: usize,
    pub kind: CrossStyle,
    pub target: [f32; 3],
    pub time: f32,
    pub velocity: [f32; 3],
    pub spin: [f32; 3],
    pub landing: [f32; 3],
    pub flight_time: f32,
}

#[derive(Clone, Copy)]
pub(super) struct Service {
    pub velocity: V,
    // Legacy fixtures generate the spin along the final, noisy kick axis.
    pub spin: Option<V>,
    player: usize,
    receiver: usize,
    kind: CrossStyle,
    pub(super) target: V,
    time: f32,
}

impl Match {
    // Look for an interception in the low lane, excluding the marker on
    // the receiver. Estimate each defender at the instant the ball passes.
    fn low_lane_blocked(&self, from: V, receiver: usize) -> bool {
        let r = self.players[receiver];
        let from = flat(from);
        let time = (from.distance(r.pos) / 22.).clamp(0.6, 1.45);
        let path = r.pos + r.vel * time - from;
        let f = self.field;
        f.ids(1 - receiver / f.n).any(|j| {
            let opponent = self.players[j];
            let gap = opponent.pos - from;
            let approach = path - opponent.vel * time;
            let u = gap.dot(approach) / approach.length_squared().max(0.01);
            (0.06..0.87).contains(&u) && (gap - approach * u).length() < 0.52 + 0.75 * u
        })
    }

    fn choose_cross(&self, from: V, receiver: usize, marked: bool) -> CrossStyle {
        let f = self.field;
        let team = receiver / f.n;
        let d = f.dir(team);
        let r = self.players[receiver];
        let span = flat(from).distance(r.pos);
        let depth = f.z - r.pos.dot(d);
        if span > 29. || self.low_lane_blocked(from, receiver) {
            return CrossStyle::Lofted;
        }
        if !marked && span < 24. {
            if r.vel.dot(d) > 2.2 && (7.0..21.).contains(&depth) {
                return CrossStyle::Driven;
            }
            if depth > 16. || span < 15. {
                return CrossStyle::Half;
            }
        }
        let keeper = (1 - team) * f.n;
        let advanced = !f.gone(keeper) && f.z - self.players[keeper].pos.dot(d) > 4.5;
        if advanced || f.z - from.dot(d) < 8. {
            CrossStyle::Outswing
        } else {
            CrossStyle::Inswing
        }
    }

    /// Ground projection of the intended meeting point before runner assistance.
    /// Receiver selection can preview it before a live order is committed.
    pub(super) fn manual_zone(&self, from: V, player: usize, stick: V, power: f32) -> Option<V> {
        self.wing_order(from, player, stick, power)
            .map(|order| order.zone)
    }

    fn full_service(&self, from: V, player: usize, receiver: usize) -> Service {
        let f = self.field;
        let d = f.dir(receiver / f.n);
        let r = self.players[receiver];
        let marked = self.closest(receiver) < 2.4;
        let manual = self
            .live_cross
            .filter(|&(id, _, _)| id == player)
            .and_then(|(_, stick, power)| self.wing_order(from, player, stick, power))
            .or_else(|| self.booked_order(from, player));
        let (kind, profile, zone) = if let Some(order) = manual {
            (order.kind, order.profile, Some(order.zone))
        } else {
            let kind = self
                .cross_style
                .unwrap_or_else(|| self.choose_cross(from, receiver, marked));
            (kind, kind.profile(marked), None)
        };
        let depth = f.z - r.pos.dot(d);
        let meet = |t: f32| {
            let lead = (r.vel.dot(d) * t + profile.lead).clamp(-2., (depth - 3.8).max(0.));
            let drift = V::X * (r.vel.x * t * 0.68).clamp(-6., 6.);
            let run = f.clamp(r.pos + d * lead + drift);
            // For a manually targeted cross, lead the runner only within
            // reach of the selected zone. An empty box can still be missed.
            let at = zone.map_or(run, |spot| spot + (run - spot).clamp_length_max(1.1));
            at + UP * profile.height
        };

        // Update the meeting time as the run changes the distance. Drag
        // makes a 28 m/s boot strike slower over a long crossing lane.
        // Never give that kick more power to force a pass to succeed.
        let mut time = profile.hang;
        for _ in 0..3 {
            let span = flat(meet(time) - from).length();
            let min_time = ((0.013 * span).exp() - 1.) / (0.013 * 27.7);
            time = (span / profile.pace)
                .max(min_time)
                .clamp(profile.hang, 2.75);
        }
        let time = (time * HZ as f32).round() * DT;
        let target = meet(time);
        let way = flat(target - from).normalize_or(d);
        let inward = way.cross(d).y.signum();
        let w = (side(way) * profile.top + UP * (inward * profile.curl)) * self.technique(player);
        Service {
            velocity: setpiece::launch(from, target, time, w),
            spin: Some(w),
            player,
            receiver,
            kind,
            target,
            time,
        }
    }

    // Lead the runner, with a lower, quicker delivery into an open channel.
    // The standard mode preserves the original three-way service selection.
    pub(super) fn delivery_plan(&self, from: V, player: usize, receiver: usize) -> Service {
        if self.full_physics {
            return self.full_service(from, player, receiver);
        }
        let f = self.field;
        let team = receiver / f.n;
        let d = f.dir(team);
        let r = self.players[receiver];
        let time = (flat(from).distance(r.pos) / 19.).clamp(0.94, 1.72);
        let run = r.vel.dot(d);
        let depth = f.z - r.pos.dot(d);
        let space = self.closest(receiver);
        let low = run > 2.2 && space > 2.4 && depth > 7. && depth < 21. && time < 1.42;
        let height = if low {
            0.80
        } else if space < 2.4 || time > 1.43 {
            2.08
        } else if depth > 17. {
            1.26
        } else {
            1.60
        };
        let time = if low { time } else { time.max(1.12) };
        let ahead = (run * time + if low { 0.68 } else { 0. }).clamp(-1., (depth - 4.).max(0.));
        let mut target = r.pos + d * ahead + V::X * r.vel.x * time * 0.65 + UP * height;

        // If a keeper is already coming out or the winger has reached the
        // byline, bend away from goal. Else bend in behind the defensive line.
        let keeper = (1 - team) * f.n;
        let advanced = !f.gone(keeper) && f.z - self.players[keeper].pos.dot(d) > 4.5;
        let (kind, lead, top, curl) = if low {
            (CrossStyle::Driven, 0., 14., 0.)
        } else if advanced || f.z - from.dot(d) < 8. {
            (CrossStyle::Outswing, -0.55, -14., -29.)
        } else {
            (
                CrossStyle::Inswing,
                0.42_f32.min((depth - ahead - 4.).max(0.)),
                -9.,
                32.,
            )
        };
        let quality = self.technique(player);
        if !self.legacy_physics {
            target += d * lead;
        }
        let way = flat(target - from).normalize_or(d);
        // side(way) produces topspin. way × d produces Magnus acceleration
        // towards goal on either flank, also after the change of ends.
        let bend = way.cross(d).y.signum();
        let w = if self.legacy_physics {
            side(way) * 9.
        } else {
            (side(way) * top + UP * (bend * curl)) * quality
        };
        Service {
            velocity: setpiece::launch(from, target, time, w),
            spin: (!self.legacy_physics).then_some(w),
            player,
            receiver,
            kind,
            target,
            time,
        }
    }

    pub(super) fn record_delivery(&mut self, cross: Service, ball: &RigidBody) {
        if self.legacy_physics {
            return;
        }
        let velocity = ball.linvel();
        let spin = ball.angvel();
        let (landing, flight_time) = setpiece::landing(ball.translation(), velocity, spin);
        self.data.open_crosses.push(Delivery {
            tick: self.tick,
            player: cross.player,
            receiver: cross.receiver,
            kind: cross.kind,
            target: cross.target.to_array(),
            time: cross.time,
            velocity: velocity.to_array(),
            spin: spin.to_array(),
            landing: landing.to_array(),
            flight_time,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) const PASSER: usize = 7;
    pub(super) const RUNNER: usize = 9;
    fn wing(flank: f32, half: u8) -> (Match, V) {
        set_up(flank, half, false)
    }
    pub(super) fn set_up(flank: f32, half: u8, full_physics: bool) -> (Match, V) {
        let mut m = Match::new(Options {
            size: 11,
            full_physics,
            ..Default::default()
        });
        m.field.half = half;
        let d = m.field.dir(0);
        let goal = d * m.field.z;
        let from = goal - d * 14. + V::X * 21. * flank + UP * 0.15;
        m.players[PASSER].pos = flat(from);
        m.players[RUNNER].pos = goal - d * 12.;
        m.players[11].pos = goal - d * 2.;
        (m, from)
    }
    pub(super) fn kick(m: &mut Match, from: V) -> (PhysicsWorld, RigidBodyHandle) {
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        ball.set_translation(from, true);
        ball.set_linvel(V::ZERO, true);
        ball.set_angvel(V::ZERO, true);
        m.owner = Some(PASSER);
        m.kick(
            ball,
            PASSER,
            Plan {
                kind: "cross",
                receiver: Some(RUNNER),
                target: m.players[RUNNER].pos,
            },
        );
        (world, id)
    }

    #[test]
    fn keeper_position_reverses_the_magnus_force_on_both_wings_and_after_half_time() {
        for half in [0, 1] {
            for flank in [-1., 1.] {
                let (mut m, from) = wing(flank, half);
                let d = m.field.dir(0);
                kick(&mut m, from);
                m.players[11].pos -= d * 4.;
                kick(&mut m, from);
                let [inward, outward] = m.data.open_crosses[..] else {
                    panic!()
                };
                assert_eq!(
                    (inward.kind, outward.kind),
                    (CrossStyle::Inswing, CrossStyle::Outswing)
                );
                let curve = |c: Delivery| {
                    let v = V::from_array(c.velocity);
                    let w = V::from_array(c.spin);
                    (flight::acceleration(v, w) - flight::acceleration(v, V::ZERO)).dot(d)
                };
                assert!(curve(inward) > 1. && curve(outward) < -1.);
                let gap = |a, b| (V::from_array(a) - V::from_array(b)).dot(d);
                assert!(gap(inward.target, outward.target) > 0.9);
                assert!(gap(inward.landing, outward.landing) > 0.9);
            }
        }
    }

    #[test]
    fn driven_cross_leads_a_free_runner_but_a_marker_requires_more_height() {
        let (mut m, from) = wing(1., 0);
        let d = m.field.dir(0);
        m.players[RUNNER].vel = d * 3.;
        kick(&mut m, from);
        m.players[12].pos = m.players[RUNNER].pos - d;
        kick(&mut m, from);
        let [driven, high] = m.data.open_crosses[..] else {
            panic!()
        };
        assert_eq!(driven.kind, CrossStyle::Driven);
        assert_eq!(driven.spin[1], 0.);
        assert!(driven.target[1] < 1. && high.target[1] > 2.);
        assert!(driven.flight_time < high.flight_time);
        let lead = (V::from_array(driven.target) - m.players[RUNNER].pos).dot(d);
        assert!(lead > driven.time * 3.);
    }

    #[test]
    fn rapier_reaches_target_and_then_predicted_grass_without_steering() {
        for kind in [
            CrossStyle::Inswing,
            CrossStyle::Outswing,
            CrossStyle::Driven,
        ] {
            let (mut m, from) = wing(-1., 0);
            let d = m.field.dir(0);
            match kind {
                CrossStyle::Inswing => (),
                CrossStyle::Outswing => m.players[11].pos -= d * 4.,
                CrossStyle::Driven => m.players[RUNNER].vel = d * 3.,
                _ => unreachable!(),
            }
            let (mut world, id) = kick(&mut m, from);
            let c = m.data.open_crosses[0];
            assert_eq!(kind, c.kind);
            let reach = (c.time / DT) as u32;
            let land = (c.flight_time / DT) as u32;
            assert!(land > reach && land < 3 * HZ);
            assert!((c.landing[1] - R).abs() < 1e-5);
            for step in 1..=land {
                flight::prepare(&mut world.bodies[id]);
                world.step();
                let p = world.bodies[id].translation();
                if step == reach {
                    assert!(p.distance(V::from_array(c.target)) < 0.15, "{c:?} {p:?}");
                }
                if step == land {
                    assert!(p.distance(V::from_array(c.landing)) < 0.23, "{c:?} {p:?}");
                }
            }
        }
    }

    #[test]
    fn fatigue_reduces_curl_and_changes_actual_landing_without_moving_the_target() {
        let (mut m, from) = wing(1., 0);
        kick(&mut m, from);
        m.data.fitness[PASSER].energy = 0.55;
        m.data.fitness[PASSER].burst = 0.10;
        kick(&mut m, from);
        let [fresh, tired] = m.data.open_crosses[..] else {
            panic!()
        };
        assert_eq!(fresh.target, tired.target);
        assert!(fresh.spin[1].abs() > tired.spin[1].abs());
        assert!(fresh.landing[0] + 1. < tired.landing[0]);
    }

    #[test]
    fn explicit_and_legacy_crosses_keep_the_original_spin() {
        for legacy in [true, false] {
            let (mut m, from) = wing(-1., 0);
            m.legacy_physics = legacy;
            if !legacy {
                m.pilot[PASSER] = Some(Command::default());
            }
            let (world, id) = kick(&mut m, from);
            let ball = &world.bodies[id];
            let original = side(flat(ball.linvel()).normalize()) * 9.;
            assert!(ball.angvel().distance(original) < 1e-5);
            assert!(m.data.open_crosses.is_empty());
        }
    }
}

#[cfg(test)]
mod full_tests {
    use super::tests::{PASSER, RUNNER, kick, set_up};
    use super::*;

    // Same boot / receiver on both wings and after changing ends. Predict
    // spin direction from the force, and test the actual Rapier ball rather
    // than the planner's estimate of the meeting point.
    #[test]
    fn five_profiles_reach_their_planned_heights_without_guidance() {
        for half in [0, 1] {
            for flank in [-1., 1.] {
                let trial = |name| {
                    let (mut m, from) = set_up(flank, half, true);

                    let style = CrossStyle::parse(name).unwrap();
                    m.cross_style = Some(style);
                    let (mut world, id) = kick(&mut m, from);
                    let c = m.data.open_crosses[0];
                    assert_eq!(c.kind, style);
                    let v = V::from_array(c.velocity);
                    let w = V::from_array(c.spin);
                    let d = m.field.dir(0);
                    let bend =
                        (flight::acceleration(v, w) - flight::acceleration(v, V::ZERO)).dot(d);
                    match style {
                        CrossStyle::Inswing => assert!(bend > 1.),
                        CrossStyle::Outswing => assert!(bend < -1.),
                        _ => assert_eq!(w.y, 0.),
                    }
                    assert!(c.flight_time > c.time);
                    let mut apex = 0_f32;
                    for _ in 0..(c.time / DT) as u32 {
                        flight::prepare(&mut world.bodies[id]);
                        world.step();
                        apex = apex.max(world.bodies[id].translation().y);
                    }
                    let p = world.bodies[id].translation();
                    let error = p.distance(V::from_array(c.target));
                    assert!(error < 0.15, "{c:?} {p:?} miss={error}");
                    assert!(world.bodies[id].linvel().y < 0.);
                    if half == 0 && flank > 0. {
                        println!(
                            "{name} apex={apex:.3}m meet={:.3}m after {:.3}s miss={error:.3}m",
                            p.y, c.time
                        );
                    }
                    (apex, p.y, c.time)
                };
                let [fast, waist, inside, outside, loft] =
                    ["driven", "half", "inswing", "outswing", "lofted"].map(trial);
                assert!(fast.1 < 0.9 && (1.0..1.3).contains(&waist.1) && loft.1 > 1.95);
                for bend in [inside, outside] {
                    assert!(fast.0 < waist.0 && waist.0 < bend.0 && bend.0 < loft.0);
                    assert!(fast.2 < waist.2 && waist.2 < bend.2 && bend.2 < loft.2);
                }
            }
        }
        assert!(CrossStyle::parse("unknown").is_err());
    }

    #[test]
    fn projected_interception_and_approaching_keeper_change_automatic_service() {
        let (mut m, from) = set_up(-1., 0, true);

        let d = m.field.dir(0);
        for opponent in &mut m.players[12..] {
            opponent.pos = V::ZERO;
        }
        let choose = |m: &Match| m.delivery_plan(from, PASSER, RUNNER).kind;
        assert_eq!(choose(&m), CrossStyle::Inswing);
        m.players[11].pos -= d * 4.;
        assert_eq!(choose(&m), CrossStyle::Outswing);
        m.players[RUNNER].pos -= d * 5.;
        assert_eq!(choose(&m), CrossStyle::Half);
        m.players[RUNNER].vel = d * 3.;
        assert_eq!(choose(&m), CrossStyle::Driven);
        let middle = flat(from).lerp(m.players[RUNNER].pos, 0.5);
        m.players[13].pos = middle - d * 1.4;
        assert_eq!(choose(&m), CrossStyle::Driven);
        m.players[13].vel = d * 6.;
        assert_eq!(choose(&m), CrossStyle::Lofted);
    }

    #[test]
    fn explicit_profile_reaches_the_ordered_player_but_wont_compensate_for_fatigue() {
        let (mut m, from) = set_up(-1., 0, true);

        m.cross_style = Some(CrossStyle::Outswing);
        m.pilot[PASSER] = Some(Command {
            act: Act::Cross,
            mate: RUNNER,
            ..Command::default()
        });
        kick(&mut m, from);
        m.data.fitness[PASSER].energy = 0.55;
        m.data.fitness[PASSER].burst = 0.10;
        kick(&mut m, from);
        let [fresh, tired] = m.data.open_crosses[..] else {
            panic!("forced service should be recorded")
        };
        assert_eq!(fresh.receiver, RUNNER);
        assert_eq!(fresh.kind, CrossStyle::Outswing);
        assert_eq!(fresh.target, tired.target);
        assert!(fresh.spin[1].abs() > tired.spin[1].abs());
        assert!(V::from_array(fresh.landing).distance(V::from_array(tired.landing)) > 1.);
    }
}
