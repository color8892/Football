//! Reading a live cross. The passer aims for space, then the receiver reads
//! the actual trajectory after boot contact (including spin and kick error).
use super::*;

pub(super) mod contest;
mod intercept;
mod lane;
mod shoulder;
pub(super) use shoulder::duel;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    Jump,
    Stand,
    Chest,
    Dive,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Attempt {
    pub player: usize,
    pub tick: u32,
    pub meet: u32,
    pub choice: Choice,
}

#[derive(Clone, Copy)]
pub(super) struct Approach {
    pub attempt: Attempt,
    hip: V,
    face: V,
    committed: bool,
    /// Changes of mind so far.
    turns: u8,
}

// Choose a reachable *side of the skull*, not an outgoing velocity. When
// the cross runs on towards the target, intercept high for a flick. When a
// runner has their back to the ball, avoid spinning through a half turn in
// the last stride. The sweep can still miss or hit a different part.
fn header_approach(r: Runner, incoming: V, wish: V) -> (V, V) {
    let bisector = (incoming + wish).normalize_or(wish);
    let face = if r.face.dot(bisector) < -0.65 {
        r.face.lerp(-bisector, 0.48).normalize_or(r.face)
    } else {
        bisector
    };
    let run_on = smooth((-incoming.dot(wish) - 0.65) / 0.30);
    let reach = bisector * 0.18 + face * 0.11;
    let over = incoming * 0.065 + face * 0.11;
    (face, reach.lerp(over, run_on))
}

impl Match {
    fn clear_run(&self, i: usize, end: V, time: f32) -> bool {
        let start = self.players[i].pos;
        let path = end - start;
        self.players.iter().enumerate().all(|(j, r)| {
            if j == i || self.field.gone(j) {
                return true;
            }
            // Closest simultaneous approach to a moving defender or teammate.
            let rel = r.pos - start;
            let delta = r.vel * time - path;
            let u = (-rel.dot(delta) / delta.length_squared().max(0.01)).clamp(0., 1.);
            (rel + delta * u).length() > 1.15
        })
    }

    pub(super) fn read_cross(&self, i: usize, p: V, v: V, w: V) -> Option<Approach> {
        let f = self.field;
        if f.gone(i)
            || i.is_multiple_of(f.n)
            || self.pilot[i].is_some()
            || self.jump[i].is_some()
            || self.recovery[i] > self.tick
            || self.offside & (1 << i) != 0
        {
            return None;
        }
        let r = self.players[i];
        let d = f.dir(i / f.n);
        let crowded = self.closest(i) < 2.4;
        if self.aerial(i / f.n, contest::FORECAST)
            && self.live_cross.is_none_or(|(k, _, _)| k / f.n != i / f.n)
            && let Some(plan) = self.contest_cross(i, p, v, w)
        {
            return Some(plan);
        }
        // Preserve a manual service through the automatic switch to the
        // receiver. Unrelated pilot commands do not disable AI runs.
        if self.match_tuning
            && !self.header_drill
            && self.live_cross.is_none_or(|(k, _, _)| k / f.n != i / f.n)
            && let Some(plan) = self.intercept_cross(i, p, v, w)
        {
            return Some(plan);
        }
        let incoming = -flat(v).normalize_or(d);
        let mut best = None;
        let mut score = f32::INFINITY;
        let capacity = self.data.fitness[i].capacity();
        let peak = (3.1 * capacity).powi(2) / 19.62;
        // Aim beyond the centre of the ball. First contact is on the leading
        // surface of the falling ball, before the centres would coincide.
        for (choice, height) in [
            (Choice::Jump, 1.49 + peak),
            (Choice::Stand, 1.49),
            (Choice::Chest, 1.15),
            (Choice::Dive, 0.74),
        ] {
            let shaped = self.full_physics && matches!(choice, Choice::Jump | Choice::Stand);
            // Track above the brow for a descending flick, using the actual
            // relative approach of the player rather than a fixed offset.
            let height = if shaped {
                let over = smooth((-incoming.dot(d) - 0.65) / 0.30);
                height + 0.10 + 0.15 * over
            } else {
                height
            };
            let Some((at, time)) = setpiece::drop_point(p, v, w, height) else {
                continue;
            };
            if time < 0.48 || at.x.abs() > f.x || at.z.abs() > f.z {
                continue;
            }
            let run = at - r.pos;
            let (face, offset) = match choice {
                Choice::Dive => {
                    if crowded
                        || r.balance < 0.8
                        || r.vel.dot(d) < 1.8
                        || run.dot(d) < 2.5 * time
                        || run.normalize_or_zero().dot(d) < 0.72
                        || f.z - at.dot(d) > 16.
                        || at.x.abs() > 13.
                        || !self.clear_run(i, at + d, time)
                    {
                        continue;
                    }
                    (run.normalize(), 0.67)
                }
                Choice::Chest => {
                    if (v - r.vel).length() > 25. {
                        continue;
                    }
                    (incoming, 0.08)
                }
                _ => ((incoming + d).normalize_or(d), 0.11),
            };
            let nod = match choice {
                Choice::Jump => 0.24,
                Choice::Stand => 0.18,
                Choice::Dive => 0.10,
                _ => 0.,
            };
            let (face, hip) = if shaped {
                let wish = flat(d * f.z - at).normalize_or(d);
                let (face, reach) =
                    header_approach(r, flat(r.vel - v).normalize_or(incoming), wish);
                (face, at - reach)
            } else {
                (face, at - face * offset - d * nod)
            };
            let error = hip.distance(r.pos + r.vel * time);
            if error > 4.8 * capacity * time * time || hip.distance(r.pos) > 7.35 * capacity * time
            {
                continue;
            }
            let cost = error
                + match choice {
                    Choice::Jump if crowded => -0.48,
                    Choice::Jump => 0.20,
                    Choice::Chest if crowded => 0.55,
                    _ => 0.,
                };
            if cost < score {
                score = cost;
                best = Some(Approach {
                    attempt: Attempt {
                        player: i,
                        tick: self.tick,
                        meet: self.tick + (time * HZ as f32).round() as u32,
                        choice,
                    },
                    hip,
                    face,
                    committed: false,
                    turns: 0,
                });
            }
        }
        best
    }

    pub(super) fn update_approach(&mut self) {
        let Some(mut a) = self.approach else { return };
        let i = a.attempt.player;
        let left = a.left(self.tick);
        if a.committed {
            if left < -1.53 {
                self.approach = None;
            }
            return;
        }
        if self.jump[i].is_some() && a.attempt.choice == Choice::Jump && self.pilot[i].is_none() {
            return;
        }
        // Finish the follow-through after contact without chasing a rebound.
        if matches!(a.attempt.choice, Choice::Stand | Choice::Chest)
            && self.last == i
            && (-0.30..0.08).contains(&left)
            && self.pilot[i].is_none()
        {
            return;
        }
        if self.pending != Some(i)
            || self.owner.is_some()
            || self.trial.is_some()
            || self.last == i
            || self.pilot[i].is_some()
            || self.field.gone(i)
            || self.tick < self.recovery[i]
            || left < -0.30
        {
            self.approach = None;
        } else if a.attempt.choice == Choice::Dive && left <= 0.47 {
            let r = self.players[i];
            let target = a.hip + a.face * 1.7;
            if r.balance < 0.76 || r.vel.dot(a.face) < 1.8 || !self.clear_run(i, target, left + 0.2)
            {
                self.approach = None;
            } else {
                a.committed = true;
                self.approach = Some(a);
            }
        }
    }

    pub(super) fn approach_for(&self, i: usize) -> Option<Approach> {
        self.approach.filter(|a| a.attempt.player == i)
    }
}

impl Approach {
    fn left(self, tick: u32) -> f32 {
        (self.attempt.meet as i64 - tick as i64) as f32 * DT
    }
    pub(super) fn diving(self) -> bool {
        self.committed
    }
    pub(super) fn launches(self, tick: u32) -> bool {
        self.committed && self.attempt.meet == tick + (0.27 * HZ as f32) as u32
    }
    pub(super) fn jump(self, tick: u32) -> bool {
        self.attempt.choice == Choice::Jump && self.attempt.meet == tick + 36
    }
    pub(super) fn steer(self, m: &mut Match, max: f32, capacity: f32) {
        let i = self.attempt.player;
        let left = self.left(m.tick);
        let hip = self.hip + m.contact_shift(i);
        let direct = ((hip - m.players[i].pos) / (left + DT).max(0.07)).clamp_length_max(max);
        let pace = if m.contact_physics
            && self.attempt.choice == Choice::Jump
            && m.jump[i].is_none()
            && m.last != i
            && left > 0.30
        {
            m.jump_lane(i, direct, m.sight.0, left).pace
        } else {
            direct
        };
        let pace = m.contest_pace(i, hip, left, max).unwrap_or(pace);
        let r = &mut m.players[i];
        let face = r.face;
        let air = 0.27 - left;
        if !self.committed && (m.jump[i].is_some() || m.last == i || left <= 0.) {
            r.steer(r.vel, 0.);
            r.face = face;
            return;
        }
        if self.committed && air >= 0. {
            if air > 0.36 {
                m.recovery[i] = self.attempt.meet + 184;
            }
            // No steering in flight. Arrest the slide only after landing.
            r.steer(if air < dive::LAND { r.vel } else { V::ZERO }, 9.5);
            r.face = face;
        } else {
            r.steer(pace, 10.5 * capacity);
            r.face = turn(face, self.face);
        }
    }
    pub(super) fn pose(self, tick: u32, r: Runner, d: V, rig: &mut Rig) {
        let t = -self.left(tick);
        if self.committed && t < 1.53 {
            dive::Dive::pose_at(r, t + 0.27, rig);
        } else if t >= -0.32 {
            match self.attempt.choice {
                Choice::Stand => {
                    rig.phase = "stand_header";
                    rig.points[0] += d * header::nod(t, 0.80) * 0.6 * window(t, -0.32, 0.30, 0.15);
                }
                Choice::Chest => {
                    rig.phase = "chest_receive";
                    let lean = self.face * 0.055 * window(t, -0.32, 0.10, 0.15);
                    rig.points[1] += lean;
                    rig.points[0] += lean;
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_flick_and_back_header_plan_different_skull_positions() {
        let r = Runner::new(V::ZERO, F, 0);
        let (face, drive) = header_approach(r, F, F);
        let (rear, back) = header_approach(r, -F, -F);
        let (_, flick) = header_approach(r, -F, F);
        assert!(face.dot(F) > 0.99 && rear.dot(F) > 0.99);
        assert!(drive.dot(F) > 0.25 && back.dot(F) < 0.);
        assert!(flick.length() < 0.10);
    }

    fn wide(seed: u32) -> Options {
        Options {
            size: 11,
            blue: Style::Wide,
            red: Style::Wide,
            seconds: 300,
            seed,
            ..Default::default()
        }
    }

    #[test]
    fn live_crosses_have_four_distinct_physical_responses() {
        for (seed, from, choice, phase, action) in [
            (177, 61, Choice::Stand, "stand_header", "header"),
            (326, 15, Choice::Jump, "rise", "header"),
            (299, 26, Choice::Chest, "chest_receive", "chest"),
            (562, 28, Choice::Dive, "dive_header", "header"),
        ] {
            let game = excerpt(wide(seed), from, 7, [None, None]).unwrap();
            let data = &game.outcome;
            let a = data.aerials[0];
            assert_eq!(a.choice, choice);
            assert!(
                data.contacts
                    .iter()
                    .any(|c| c.tick == a.tick && c.action == "cross")
            );
            let hit = data.contacts.iter().find(|c| c.tick > a.tick).unwrap();
            assert_eq!((hit.player, hit.action), (a.player, action));
            assert!(hit.tick.abs_diff(a.meet) < 6);
            assert!(
                game.frames
                    .iter()
                    .any(|f| f.players[a.player].phase == phase)
            );
            if choice == Choice::Dive {
                assert!(hit.ball[1] < 1.);
                assert!(
                    data.contacts
                        .iter()
                        .any(|c| c.tick > hit.tick && c.action == "parry")
                );
                assert!(
                    data.contacts
                        .iter()
                        .any(|c| c.tick > hit.tick && c.action == "trap" && c.player != a.player)
                );
                assert!(
                    !data.contacts.iter().any(|c| c.tick > hit.tick
                        && c.tick < a.meet + 184
                        && c.player == a.player)
                );
            }
            if choice == Choice::Chest {
                assert!(
                    V::from_array(hit.after).length() < V::from_array(hit.before).length() * 0.5
                );
            }
        }
    }

    fn cross_in_flight() -> Sim {
        let mut sim = Sim::new(wide(562)).unwrap();
        while sim.m.approach.is_none() && sim.tick < 33 * HZ {
            sim.advance();
        }
        assert_eq!(sim.m.approach.unwrap().attempt.choice, Choice::Dive);
        sim
    }

    #[test]
    fn pressure_and_manual_control_veto_the_dive_before_takeoff() {
        let mut sim = cross_in_flight();
        let m = &mut sim.m;
        let a = m.approach.unwrap();
        let i = a.attempt.player;
        let ball = &sim.world.bodies[sim.id];
        m.pilot[i] = Some(Command {
            jump: Jump::Stay,
            ..Default::default()
        });
        assert!(
            m.read_cross(i, ball.translation(), ball.linvel(), ball.angvel())
                .is_none()
        );
        m.update_approach();
        assert!(m.approach.is_none());
        m.pilot[i] = None;
        m.approach = Some(a);
        m.tick = a.attempt.meet - 56;
        m.players[12] = Runner::new(a.hip, -a.face, 0);
        m.update_approach();
        assert!(m.approach.is_none());
        assert_eq!(m.recovery[i], 0);
    }

    #[test]
    fn deflection_after_takeoff_can_miss_and_the_striker_still_recovers() {
        let mut sim = cross_in_flight();
        let a = sim.m.approach.unwrap().attempt;
        let i = a.player;
        while sim.tick < a.meet - 24 {
            sim.advance();
        }
        assert_eq!(sim.m.pose(i).phase, "dive_header");
        let before = sim.m.players[12].pos;
        let ball = &mut sim.world.bodies[sim.id];
        ball.set_linvel(ball.linvel() + UP * 7., true);
        while sim.tick < a.meet + 70 {
            sim.advance();
        }
        assert_eq!(sim.m.pose(i).phase, "dive_header");
        assert!(sim.m.pose(i).points[2].y < 0.35);
        assert!(sim.m.recovery[i] > sim.tick);
        assert!(sim.m.players[12].pos.distance(before) > 0.2);
        assert!(
            !sim.m
                .data
                .contacts
                .iter()
                .any(|c| c.tick > a.tick && c.player == i)
        );
        while sim.tick < a.meet + 190 {
            sim.advance();
        }
        assert!(sim.m.approach.is_none());
        assert!(sim.m.pose(i).points[0].y > 1.4);
        assert!(sim.m.recovery[i] <= sim.tick);
    }
}
