//! Human controls arrive every four physics ticks. Retain edges in match
//! time while a player closes on a ball. Success is still decided by the
//! ordinary foot/head contact path.
use super::*;

#[derive(Default)]
pub(super) struct Orders {
    player: Option<usize>,
    kick: Option<Buffered>,
    jump_until: Option<u32>,
    windup: Power,
}

#[derive(Clone, Copy)]
struct Buffered {
    act: Act,
    aim: V,
    // Header target, latched with the release like everything else.
    head: Option<Aim>,
    charge: f32,
    until: u32,
    pressed: u32,
    had_ball: bool,
}

pub(super) fn stick(x: f32, z: f32) -> V {
    let v = V::new(x.clamp(-1., 1.), 0., z.clamp(-1., 1.));
    if v.is_finite() && v.length_squared() > 0.12 * 0.12 {
        v.clamp_length_max(1.)
    } else {
        V::ZERO
    }
}

impl Buffered {
    fn power(self) -> Power {
        if self.charge < 0.33 {
            Power::Soft
        } else if self.charge < 0.72 {
            Power::Firm
        } else {
            Power::Hard
        }
    }

    fn spent(self, m: &Match, i: usize) -> bool {
        m.tick >= self.until
            || (self.had_ball && m.owner != Some(i))
            || m.data
                .contacts
                .iter()
                .rev()
                .take_while(|c| c.tick > self.pressed)
                .any(|c| {
                    c.player == i
                        && matches!(
                            c.action,
                            "header" | "pass" | "long" | "through" | "cross" | "shot" | "knock"
                        )
                })
    }

    /// Evaluate the actual receiver lead used by Match::order. The stick
    /// direction is latched on the button edge; the options are evaluated
    /// again when the incoming pass reaches the player.
    fn receiver(self, m: &Match, i: usize, ball: V) -> Option<usize> {
        let field = m.field;
        let dir = field.dir(0);
        let p = flat(ball);
        let illegal = field.offside(0, p, &m.players);
        let toward_box = dir * (field.z - 7.);
        let aim = self.aim.try_normalize();
        let zone = if self.act == Act::Cross {
            m.manual_zone(ball, i, self.aim, self.charge)
        } else {
            None
        };
        let distance = match self.act {
            Act::Through => 11. + 15. * self.charge,
            Act::Long => 20. + 22. * self.charge,
            Act::Cross => 14. + 14. * self.charge,
            _ => 4. + 12. * self.charge,
        };
        field
            .ids(0)
            .filter_map(|j| {
                if i == j
                    || illegal & (1 << j) != 0
                    || (j == 0 && self.act != Act::Pass)
                    || m.drives.get(j).is_some_and(active::Drive::down)
                {
                    return None;
                }
                let r = m.players[j];
                let gap = p.distance(r.pos);
                if gap < 0.5 {
                    return None;
                }
                let lead = r.pos + r.vel * (gap / 26.).min(0.44);
                if let Some(at) = zone {
                    // Point the receiver at the requested space. The angle of
                    // a cutback must not select a distant defender behind us.
                    return Some((j, -lead.distance(at)));
                }
                let target = match self.act {
                    Act::Through => lead + dir * (6. + r.vel.dot(dir).max(0.) * 0.8),
                    Act::Cross => lead.lerp(toward_box, 0.45),
                    _ => lead,
                };
                let target = field.clamp(target);
                let way = (target - p).normalize_or_zero();
                let facing = aim.map_or_else(|| way.dot(dir) * 0.9, |a| way.dot(a) * 6.);
                let range = ((distance - gap) / distance).abs().min(3.);
                let lane = field.lane(p, target, 0, &m.players).clamp(-1., 2.);
                let bonus = match self.act {
                    Act::Cross => -lead.distance(toward_box).min(40.) * 0.17,
                    Act::Through => r.vel.dot(dir).clamp(-4., 6.) * 0.17 + lane * 0.22,
                    Act::Long => way.dot(dir) * 0.4,
                    _ => lane * 0.36,
                };
                // The keeper is available for a deliberate back pass.
                let score = facing + bonus - 1.8 * range - if j == 0 { 1.2 } else { 0. };
                Some((j, score))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(j, _)| j)
    }
}

impl Orders {
    pub(super) fn cross(&self, i: usize, command: Option<Command>) -> Option<(usize, V, f32)> {
        let k = self.kick?;
        (self.player == Some(i) && command?.act == Act::Cross && k.act == Act::Cross)
            .then_some((i, k.aim, k.charge))
    }

    /// A header ordered with a centred stick keeps the run and the timing of
    /// the built-in approach. Full control would cancel both.
    pub(super) fn kept_header(
        &self,
        m: &Match,
        i: usize,
        command: Option<Command>,
        input: Input,
    ) -> Option<Command> {
        command
            .filter(|c| matches!(c.act, Act::Shot | Act::Pass))
            .filter(|_| m.owner != Some(i) && stick(input.x, input.z) == V::ZERO)
            .map(|c| Command {
                across: 0.,
                ahead: 0.,
                sprint: false,
                ..c
            })
    }

    #[cfg(test)]
    pub(super) fn command(
        &mut self,
        m: &Match,
        ball: V,
        i: usize,
        input: Input,
    ) -> Option<Command> {
        self.aimed(m, ball, i, input, stick(input.x, input.z))
    }

    /// `aim` is the stick for a kick, which may say more than the run.
    pub(super) fn aimed(
        &mut self,
        m: &Match,
        ball: V,
        i: usize,
        input: Input,
        aim: V,
    ) -> Option<Command> {
        if i == 0 || i >= m.field.n || m.field.gone(i) || m.halt.is_some() || m.dead.is_some() {
            *self = Self::default();
            return None;
        }
        if self.player != Some(i) {
            *self = Self {
                player: Some(i),
                ..Self::default()
            };
        }
        let direction = stick(input.x, input.z);
        let owner = m.owner == Some(i);
        let winding = m.strike.is_some_and(|(id, _, _)| id == i);
        if winding || self.kick.is_some_and(|k| k.spent(m, i)) {
            self.kick = None;
        }
        if input.act != Act::Keep && !winding {
            let window = match input.act {
                Act::Shot | Act::Pass => 72, // enough to call for a header
                Act::Knock => 36,
                _ => 48,
            };
            self.kick = Some(Buffered {
                act: input.act,
                aim,
                head: input
                    .aim
                    .filter(|_| input.act == Act::Shot)
                    .and_then(|(x, y)| Aim::new(x * m.field.dir(0).z, y)),
                charge: if input.power.is_finite() {
                    input.power.clamp(0., 1.)
                } else {
                    0.5
                },
                until: m.tick + window,
                pressed: m.tick,
                had_ball: owner,
            });
        }
        if let Some(k) = &mut self.kick {
            k.had_ball |= owner;
        }
        if input.jump && m.jump[i].is_none() && !owner {
            self.jump_until = Some(m.tick + 24);
        }
        if owner || m.jump[i].is_some() || self.jump_until.is_some_and(|t| m.tick >= t) {
            self.jump_until = None;
        }
        let jumping = self.jump_until.is_some() && m.can_jump(i, ball);
        let kick = self
            .kick
            .filter(|k| owner || (matches!(k.act, Act::Shot | Act::Pass) && m.can_head(i, ball)));
        if !owner && !winding && !jumping && kick.is_none() && direction == V::ZERO {
            // Leaving the slot empty is important: a passive pilot would
            // cancel built-in crossing approaches, pressing and marking.
            return None;
        }

        let mut cmd = Command::default();
        // A knock requests a running touch. Begin the run while waiting
        // for the ordinary knock planner to find a winnable race.
        let run = kick.filter(|k| k.act == Act::Knock);
        let direction = if direction == V::ZERO
            && let Some(k) = run
        {
            k.aim.normalize_or(m.players[i].face)
        } else {
            direction
        };
        if direction != V::ZERO {
            // Command::way is relative to the attack, but the camera axes
            // remain fixed across half time.
            let local = direction * m.field.dir(0).z;
            cmd.across = local.x;
            cmd.ahead = local.z;
            cmd.sprint = input.sprint || run.is_some();
        } else if !owner {
            cmd = m.advice[i];
        }
        if jumping {
            cmd.jump = Jump::Now;
            self.jump_until = None;
        }
        if winding {
            // serve_order consumes the action before the boot reaches
            // the ball. Preserve its strength, never fire it twice.
            cmd.power = self.windup;
        } else if let Some(k) = kick {
            if matches!(k.act, Act::Pass | Act::Through | Act::Long | Act::Cross) {
                let Some(mate) = k.receiver(m, i, ball) else {
                    return Some(cmd);
                };
                cmd.mate = mate;
            }
            cmd.act = k.act;
            cmd.aim = k.head;
            cmd.power = k.power();
            self.windup = cmd.power;
        }
        Some(cmd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(n: usize) -> Match {
        let mut m = Match::new(Options {
            size: n,
            realistic_physics: true,
            ..Default::default()
        });
        m.tick = 100;
        m.live_control = true;
        m.players[0].pos = -F * (m.field.z - 1.);
        for j in n..2 * n {
            m.players[j].pos = F * (m.field.z - 1.);
        }
        m
    }

    fn press(act: Act) -> Input {
        Input {
            act,
            power: 0.5,
            ..Default::default()
        }
    }

    fn order(m: &Match, input: Input) -> Command {
        Orders::default().command(m, UP * R, 1, input).unwrap()
    }

    #[test]
    fn world_stick_is_fixed_across_halves_and_does_not_depend_on_proximity() {
        for n in [7, 11] {
            let mut m = fixture(n);
            m.players[1].pos = V::X * 16.;
            for half in [0, 1] {
                m.field.half = half;
                let input = Input {
                    x: 1.,
                    z: -1.,
                    sprint: true,
                    ..Default::default()
                };
                let cmd = order(&m, input);
                assert!(cmd.sprint);
                assert!(cmd.way(m.field.dir(0)).distance((V::X + F).normalize()) < 1e-5);
                m.pilot[1] = Some(cmd);
                let (role, target) = m.obey(1, "mark", V::ZERO, V::ZERO).unwrap();
                assert_eq!(role, "free");
                assert!(target.x > 16. && target.z < 0.);
            }
        }
    }

    #[test]
    fn a_header_target_is_latched_at_release_and_kept_apart_from_the_run() {
        for half in [0, 1] {
            let mut m = fixture(11);
            m.field.half = half;
            m.players[1].pos = V::ZERO;
            let ball = UP * 2.2;
            let mut orders = Orders::default();
            let release = Input {
                x: -1.,
                aim: Some((0.8, -0.5)),
                ..press(Act::Shot)
            };
            let cmd = orders.command(&m, ball, 1, release).unwrap();
            let side = m.field.dir(0).z;
            assert_eq!(cmd.aim, Aim::new(0.8 * side, -0.5));
            assert_eq!(cmd.across, -side);
            // Another run and another aim without a new release.
            m.tick += 4;
            let later = Input {
                x: 1.,
                aim: Some((-1., 1.)),
                ..Default::default()
            };
            let next = orders.command(&m, ball, 1, later).unwrap();
            assert_eq!((next.aim, next.across), (cmd.aim, side));
            // Only a centred stick leaves the run to the built-in approach.
            assert!(orders.kept_header(&m, 1, Some(next), later).is_none());
            let kept = orders.kept_header(&m, 1, Some(next), Input::default());
            let kept = kept.unwrap();
            assert_eq!((kept.across, kept.ahead, kept.aim), (0., 0., cmd.aim));
            // Without a target the usual choice remains, also from the run.
            let mut orders = Orders::default();
            let plain = orders.command(&m, ball, 1, press(Act::Shot));
            assert_eq!(plain.unwrap().aim, None);
            assert!(orders.kept_header(&m, 1, plain, Input::default()).is_some());
            // With the ball at the feet it is an ordinary shot.
            m.owner = Some(1);
            assert!(orders.kept_header(&m, 1, plain, Input::default()).is_none());
        }
    }

    #[test]
    fn a_lay_off_keeps_the_approach_and_its_teammate() {
        for half in [0, 1] {
            let mut m = fixture(11);
            m.field.half = half;
            m.players[1].pos = V::ZERO;
            m.players[3].pos = V::X * 6.;
            let mut orders = Orders::default();
            let cmd = orders.command(&m, UP * 2.2, 1, press(Act::Pass)).unwrap();
            let kept = orders.kept_header(&m, 1, Some(cmd), Input::default());
            let kept = kept.unwrap();
            assert_eq!((kept.act, kept.mate), (Act::Pass, cmd.mate));
            assert_eq!((kept.across, kept.ahead), (0., 0.));
            // A stick still takes over, and other keys always do.
            let run = Input {
                x: 1.,
                ..Default::default()
            };
            assert!(orders.kept_header(&m, 1, Some(cmd), run).is_none());
            let cross = Command {
                act: Act::Cross,
                ..cmd
            };
            assert!(
                orders
                    .kept_header(&m, 1, Some(cross), Input::default())
                    .is_none()
            );
        }
    }

    #[test]
    fn passive_defence_and_aerial_approaches_stay_autonomous() {
        let mut m = fixture(7);
        let mut orders = Orders::default();
        for owner in [Some(8), None] {
            m.owner = owner;
            m.pending = Some(1);
            assert!(
                orders
                    .command(
                        &m,
                        UP * 2.,
                        1,
                        Input {
                            x: 0.03,
                            ..Default::default()
                        }
                    )
                    .is_none()
            );
        }
        m.owner = Some(1);
        assert_eq!(order(&m, Input::default()), Command::default());
    }

    #[test]
    fn direction_selects_the_teammate_on_the_requested_side() {
        for n in [7, 11] {
            let mut m = fixture(n);
            m.owner = Some(1);
            m.players[2].pos = V::X * 8.;
            m.players[3].pos = -V::X * 8.;
            for (x, j) in [(-1., 3), (1., 2)] {
                let cmd = order(
                    &m,
                    Input {
                        x,
                        ..press(Act::Pass)
                    },
                );
                assert_eq!((cmd.act, cmd.mate), (Act::Pass, j));
            }
        }
    }

    #[test]
    fn range_prefers_short_support_or_a_distant_runner_on_the_same_line() {
        let mut m = fixture(11);
        m.owner = Some(1);
        m.players[2].pos = F * 9.;
        m.players[3].pos = F * 30.;
        assert_eq!(order(&m, press(Act::Pass)).mate, 2);
        assert_eq!(order(&m, press(Act::Long)).mate, 3);
        m.players[3].pos = F * 16.;
        assert_eq!(
            order(
                &m,
                Input {
                    power: 1.,
                    ..press(Act::Pass)
                }
            )
            .mate,
            3
        );
    }

    #[test]
    fn through_ball_follows_a_runner_cross_prefers_the_box() {
        let mut m = fixture(11);
        m.owner = Some(1);
        m.players[2].pos = F * 17. + V::X * 2.;
        m.players[3].pos = F * 17. - V::X * 2.;
        m.players[2].vel = F * 4.;
        assert_eq!(order(&m, press(Act::Through)).mate, 2);
        m.players[3].pos = F * 44.;
        m.players[1].pos = F * 31. + V::X * 21.;
        let cmd = Orders::default()
            .command(&m, m.players[1].pos, 1, press(Act::Cross))
            .unwrap();
        assert_eq!((cmd.act, cmd.mate), (Act::Cross, 3));
    }

    #[test]
    fn removed_and_offside_receivers_are_excluded_and_no_target_means_keep() {
        let mut m = fixture(7);
        m.owner = Some(1);
        m.players[2].pos = F * 10.;
        m.players[3].pos = F * 18.;
        m.players[4].pos = F * 15. + V::X * 4.;
        for rival in &mut m.players[7..14] {
            rival.pos = F * 16.;
        }
        m.field.out |= 1 << 2;
        assert_eq!(order(&m, press(Act::Long)).mate, 4);
        m.field.away |= 1 << 4;
        assert_eq!(order(&m, press(Act::Long)).act, Act::Keep);
    }

    #[test]
    fn one_press_during_reception_waits_for_control_and_keeps_the_original_aim() {
        let mut m = fixture(7);
        m.players[2].pos = V::X * 9.;
        m.players[3].pos = -V::X * 9.;
        let mut orders = Orders::default();
        m.trial = Some((1, m.tick));
        let tap = Input {
            x: -1.,
            ..press(Act::Pass)
        };
        assert_eq!(orders.command(&m, UP * R, 1, tap).unwrap().act, Act::Keep);
        m.trial = None;
        m.owner = Some(1);
        m.tick += 20;
        let cmd = orders
            .command(
                &m,
                UP * R,
                1,
                Input {
                    x: 1.,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!((cmd.act, cmd.mate), (Act::Pass, 3));
        assert!(cmd.way(F).x > 0.);
    }

    #[test]
    fn jump_waits_for_height_and_fires_only_once() {
        let mut m = fixture(7);
        let mut orders = Orders::default();
        let jump = Input {
            jump: true,
            ..Default::default()
        };
        assert!(orders.command(&m, UP * 1., 1, jump).is_none());
        m.tick += 12;
        assert_eq!(
            orders
                .command(&m, UP * 2., 1, Input::default())
                .unwrap()
                .jump,
            Jump::Now
        );
        m.tick += 4;
        assert!(orders.command(&m, UP * 2., 1, Input::default()).is_none());
        assert!(orders.command(&m, UP * 1., 1, jump).is_none());
        m.tick += 24;
        assert!(orders.command(&m, UP * 2., 1, Input::default()).is_none());
    }

    #[test]
    fn heading_can_be_ordered_early_without_firing_a_second_time_on_the_rebound() {
        let mut m = fixture(7);
        let mut orders = Orders::default();
        let shot = Input {
            power: 0.93,
            ..press(Act::Shot)
        };
        assert!(orders.command(&m, UP * 2. + F * 9., 1, shot).is_none());
        m.tick += 16;
        let cmd = orders.command(&m, UP * 2., 1, Input::default()).unwrap();
        assert_eq!((cmd.act, cmd.power), (Act::Shot, Power::Hard));
        m.data.contacts.push(Contact {
            tick: m.tick + 1,
            fraction: 0.5,
            player: 1,
            part: "head",
            action: "header",
            ball: [0.; 3],
            center: [0.; 3],
            before: [0.; 3],
            after: [0.; 3],
            execution: None,
            heading: None,
        });
        m.tick += 4;
        assert!(orders.command(&m, UP * 2., 1, Input::default()).is_none());
    }

    #[test]
    fn kick_expires_and_is_canceled_by_a_player_change_or_restart() {
        for mode in 0..3 {
            let mut m = fixture(7);
            let mut orders = Orders::default();
            orders.command(&m, UP * R, 1, press(Act::Shot));
            match mode {
                0 => m.tick += 72,
                1 => {
                    orders.command(&m, UP * R, 2, Input::default());
                }
                _ => {
                    m.dead = Some(Restart::new("throw", 0, V::ZERO));
                    orders.command(&m, UP * R, 1, Input::default());
                    m.dead = None;
                }
            }
            m.owner = Some(1);
            assert_eq!(
                orders.command(&m, UP * R, 1, Input::default()).unwrap().act,
                Act::Keep
            );
        }
    }

    #[test]
    fn knock_starts_a_run_but_cannot_force_the_ball_past_a_marker() {
        let mut m = fixture(7);
        let mut orders = Orders::default();
        m.owner = Some(1);
        let input = Input {
            x: 1.,
            ..press(Act::Knock)
        };
        m.pilot[1] = orders.command(&m, UP * R, 1, input);
        assert!(m.order(1, UP * R).is_none());
        m.tick += 8;
        let cmd = orders.command(&m, UP * R, 1, Input::default()).unwrap();
        assert!(cmd.sprint && cmd.way(F).x > 0.99);
        m.tick += 28;
        assert_eq!(
            orders.command(&m, UP * R, 1, Input::default()).unwrap(),
            Command::default()
        );
    }

    #[test]
    fn ground_shot_energy_tracks_the_latched_charge_beyond_button_release() {
        let [soft, firm, hard] = [0.15, 0.45, 0.92].map(|power| {
            let mut m = fixture(7);
            let mut orders = Orders::default();
            m.owner = Some(1);
            let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
            let ball = &mut world.bodies[id];
            ball.set_translation(UP * R, true);
            ball.set_linvel(V::ZERO, true);
            m.pilot[1] = orders.command(
                &m,
                UP * R,
                1,
                Input {
                    power,
                    ..press(Act::Shot)
                },
            );
            m.serve_order(ball, 1);
            let plan = m.strike.unwrap().1;
            m.tick += 8;
            m.pilot[1] = orders.command(&m, UP * R, 1, Input::default());
            m.kick(ball, 1, plan);
            assert_eq!(m.data.shots, [1, 0]);
            ball.linvel().length()
        });
        assert!(soft < firm && firm < hard, "{soft} {firm} {hard}");
    }

    #[test]
    fn losing_control_after_receipt_cancels_a_buffered_action() {
        let mut m = fixture(11);
        let mut orders = Orders::default();
        orders.command(&m, UP * R, 1, press(Act::Shot));
        m.tick += 8;
        m.owner = Some(1);
        assert_eq!(
            orders.command(&m, UP * R, 1, Input::default()).unwrap().act,
            Act::Shot
        );
        m.tick += 4;
        m.owner = Some(13);
        assert!(orders.command(&m, UP * R, 1, Input::default()).is_none());
        m.tick += 4;
        m.owner = Some(1);
        assert_eq!(
            orders.command(&m, UP * R, 1, Input::default()).unwrap().act,
            Act::Keep
        );
    }

    #[test]
    fn latest_edge_replaces_an_uncommitted_kick_but_cannot_repeat_a_windup() {
        let mut m = fixture(7);
        let mut orders = Orders::default();
        m.owner = Some(1);
        assert_eq!(
            orders
                .command(&m, UP * R, 1, press(Act::Knock))
                .unwrap()
                .act,
            Act::Knock
        );
        m.tick += 4;
        let input = Input {
            power: 0.2,
            ..press(Act::Shot)
        };
        m.pilot[1] = orders.command(&m, UP * R, 1, input);
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let ball = &mut world.bodies[id];
        ball.set_translation(UP * R, true);
        m.serve_order(ball, 1);
        assert_eq!(m.strike.unwrap().1.kind, "shot");
        m.tick += 4;
        let windup = orders.command(&m, UP * R, 1, press(Act::Long)).unwrap();
        assert_eq!((windup.act, windup.power), (Act::Keep, Power::Soft));
        m.strike = None;
        m.tick += 4;
        assert_eq!(
            orders.command(&m, UP * R, 1, Input::default()).unwrap().act,
            Act::Keep
        );
    }
}
