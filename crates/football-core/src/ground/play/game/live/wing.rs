//! Repeatable open-play delivery. Only the initial formation is set here.
//! From the first command the full match decides each run and contact.
use super::*;

#[derive(Clone, Copy, Debug)]
pub enum Wing {
    Left,
    Right,
}

/// The player on the ball.
pub(in super::super) const KICKER: usize = 8;
type Side = [(f32, f32); 11];
/// Across towards the ball and depth from the goal line, blue then red.
/// Keeper, back four, midfield, wide player, centre-forward, far runner.
pub(in super::super) const SHAPE: (Side, Side) = (
    [
        (0., 97.),
        (-22., 55.),
        (-8., 60.),
        (8., 59.),
        (20., 43.),
        (2., 32.),
        (-12., 23.),
        (1., 18.),
        (24., 13.),
        (4., 10.),
        (-5., 12.),
    ],
    [
        (0., 1.6),
        (19., 13.),
        (3.2, 8.7),
        (-4., 9.9),
        (-15., 14.),
        (-8., 21.),
        (7., 17.),
        (13., 28.),
        (-20., 38.),
        (3., 47.),
        (23., 37.),
    ],
);

impl Wing {
    pub(super) fn place(self, sim: &mut Sim) -> Result<(), &'static str> {
        if sim.c.size != 11 || sim.c.red_starts {
            return Err("wing start requires blue in 11v11");
        }
        let m = &mut sim.m;
        let f = m.field;
        let d = f.dir(0);
        let across = V::X
            * match self {
                Wing::Left => -1.,
                Wing::Right => 1.,
            };
        let spot = |x: f32, depth: f32| d * (f.z - depth) + across * x;
        let (blue, red) = SHAPE;
        let kicker = KICKER;
        let ball = spot(24., 13.) + UP * R;
        for (i, (x, depth)) in blue.into_iter().chain(red).enumerate() {
            let pos = spot(x, depth);
            let face = if i == kicker {
                (d * 0.4 - across).normalize()
            } else if i < f.n {
                d
            } else {
                (flat(ball) - pos).normalize()
            };
            let start = if i == kicker { pos - face * 0.31 } else { pos };
            m.players[i] = Runner::new(start, face, 0);
            m.roles[i] = "shape";
        }
        m.last = kicker;
        m.owner = Some(kicker);
        m.control = Some(0);
        let body = &mut sim.world.bodies[sim.id];
        body.set_translation(ball, true);
        body.set_linvel(V::ZERO, true);
        body.set_angvel(V::ZERO, true);
        m.log("drill", 0, Some(kicker), None, ball);
        m.advance_skeletons();
        m.capture(&mut sim.old);
        sim.next = None;
        sim.tick = 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Options {
        Options {
            size: 11,
            seconds: 8,
            blue: Style::Wide,
            red: Style::Balanced,
            ..Default::default()
        }
    }

    #[test]
    fn reject_non_wing_fixtures() {
        for c in [
            Options { size: 7, ..setup() },
            Options {
                red_starts: true,
                ..setup()
            },
        ] {
            assert!(Session::start(c, false, Some(Wing::Right)).is_err());
        }
    }

    fn cross(side: Wing, z: f32, power: f32, delay: usize) -> delivery::Delivery {
        let mut session = Session::start(setup(), false, Some(side)).unwrap();
        let state = session.state();
        let flank = state.frame.ball[0].signum();
        assert_eq!(state.selected, 8);
        assert_eq!(state.frame.owner, Some(8));
        assert_eq!(state.events[0].kind, "drill");
        for _ in 0..delay {
            session.step(Input::default()).unwrap();
        }
        session
            .step(Input {
                x: -flank,
                z,
                power,
                act: Act::Cross,
                ..Default::default()
            })
            .unwrap();
        // Releasing the stick or steering back after the command cannot
        // retarget the delivery between the plant and the boot contact.
        for _ in 0..30 {
            session
                .step(Input {
                    x: flank,
                    z: -z,
                    ..Default::default()
                })
                .unwrap();
            if let Some(&service) = session.sim.m.data.open_crosses.first() {
                return service;
            }
        }
        panic!("no delivery");
    }

    #[test]
    fn mirrored_live_crosses_lead_three_different_runners() {
        for (side, sign) in [(Wing::Right, 1.), (Wing::Left, -1.)] {
            let near = cross(side, -1., 0.35, 10);
            let far = cross(side, 0., 0.90, 10);
            let back = cross(side, 1., 0.40, 10);
            assert!(near.target[0] * sign > 2.5 && far.target[0] * sign < -3.);
            assert!(far.target[1] > near.target[1] && near.target[1] > 1.4);
            assert!(back.target[2] > -39. && back.target[1] < 0.7);
            assert_eq!((near.receiver, far.receiver, back.receiver), (9, 10, 7));
            assert_eq!(back.kind, CrossStyle::Driven);
            assert!(near.velocity[2] < 0. && back.velocity[2] > 0.);
        }
    }

    #[test]
    fn prebuffered_cross_keeps_the_release_angle() {
        let back = cross(Wing::Right, 1., 0.45, 0);
        assert!(back.tick >= 12);
        assert_eq!(back.kind, CrossStyle::Driven);
        assert_eq!(back.receiver, 7);
    }
}
