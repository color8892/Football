//! Orchestration shared by the native simulator, recorded games and Python.
//! Segment state is never advanced while sampling or rendering.
use super::*;

#[derive(Clone, Default, Debug, PartialEq, Serialize)]
pub struct Stats {
    pub limb_contacts: u32,
    pub self_contacts: u32,
    pub aerial_contacts: u32,
    pub slips: u32,
    pub plants: u32,
    pub saves_by_step: u32,
    pub rolls: u32,
    pub contested_jumps: u32,
    /// Pair impulses during overlapping jumps. Several can occur in one contest.
    #[serde(skip_serializing_if = "zero")]
    pub air_duels: u32,
    pub check_runs: u32,
    pub header_reads: u32,
    #[serde(skip_serializing_if = "zero")]
    pub challenge_leaps: u32,
    #[serde(skip_serializing_if = "zero")]
    pub keeper_tips: u32,
    #[serde(skip_serializing_if = "zero")]
    pub keeper_spills: u32,
    #[serde(skip_serializing_if = "zero")]
    pub keeper_pushes: u32,
    /// Glove contacts on high balls only (subset of all glove outcomes).
    #[serde(skip_serializing_if = "zero")]
    pub aerial_catches: u32,
    #[serde(skip_serializing_if = "zero")]
    pub aerial_punches: u32,
    #[serde(skip_serializing_if = "zero")]
    pub aerial_spills: u32,
}

fn zero(count: &u32) -> bool {
    *count == 0
}

#[derive(Serialize)]
pub(super) struct SampleSkeleton {
    player: usize,
    points: [[f32; 3]; 16],
}

impl Match {
    pub(super) fn reset_full(&mut self) {
        if self.full_physics {
            self.header_read = None;
            self.skeletons.fill(Default::default());
            self.feet.fill(Default::default());
            self.limb_state = Default::default();
        }
    }

    // Read the unconstrained target exactly once per integration. Feeding
    // last frame's corrected pose back as a target causes drift under load.
    pub(super) fn advance_skeletons(&mut self) {
        for i in 0..self.skeletons.len() {
            if i.is_multiple_of(self.field.n) || self.field.gone(i) {
                if self.skeletons[i].ready() {
                    self.skeletons[i] = Default::default();
                }
                continue;
            }
            let target = self.target_pose(i);
            let strength = (self.skills[i].grit
                * (1. - 0.38 * self.data.fitness[i].fatigue())
                * (0.65 + 0.35 * self.players[i].balance))
                .clamp(0.35, 1.15);
            let air = self.jump_height(i) > 0. || target.phase == "dive_header";
            let down = self.drives[i].down();
            self.skeletons[i].step(&target, active::mass(i), strength, air, down);
        }
    }

    pub(super) fn transmit_ball(&mut self, i: usize, part: usize, impulse: V) {
        if self.skeletons[i].ready() {
            let joint = [3, 1, 0, 12, 15, 6, 9][part];
            // Upper-body momentum is split with the gross torso drive.
            self.skeletons[i].impulse(joint, impulse);
        }
    }

    pub(super) fn skeleton_samples(&self) -> Vec<SampleSkeleton> {
        self.skeletons
            .iter()
            .enumerate()
            .filter(|(_, s)| s.ready())
            .map(|(player, s)| SampleSkeleton {
                player,
                points: s.points().map(|p| p.to_array()),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Options {
        Options {
            full_physics: true,
            size: 11,
            seconds: 8,
            seed: 15,
            ..Options::default()
        }
    }

    #[test]
    fn full_mode_is_explicit_and_includes_body_drives() {
        let sim = Sim::new(full()).unwrap();
        assert!(sim.c.active_body && sim.m.drives.len() == 22);
        assert!(
            Sim::new(Options {
                legacy_physics: true,
                ..full()
            })
            .is_err()
        );
        for size in [7, 11] {
            let base = Options {
                size,
                cross_style: Some(CrossStyle::Half),
                ..full()
            };
            assert!(
                Sim::new(Options {
                    full_physics: false,
                    ..base
                })
                .is_err()
            );
            assert_eq!(Sim::new(base).is_ok(), size == 11);
        }
        let fast = Match::new(Options {
            active_body: true,
            ..Options::default()
        });
        assert!(fast.skeletons.is_empty() && fast.feet.is_empty());
        assert!(fast.data.mechanics.full.is_none());
    }

    #[test]
    fn contact_reaches_the_skeleton_on_the_next_tick_and_resets_at_restart() {
        let mut m = Match::new(full());
        let i = 6;
        m.advance_skeletons();
        let pose = m.pose(i);
        assert!(m.skeletons[i].ready() && !m.skeletons[0].ready());
        m.transmit_ball(i, 0, V::X * 2.);
        assert_eq!(m.pose(i).points, pose.points);
        m.advance_skeletons();
        assert!(m.pose(i).points[0].distance(pose.points[0]) > 0.001);
        let (mut world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        m.restart(Restart::new("kickoff", 0, V::ZERO), &mut world.bodies[id]);
        assert!(m.skeleton_samples().is_empty());
        m.advance_skeletons();
        assert!(m.pose(i).points[0].distance(m.target_pose(i).points[0]) < 1e-5);
    }

    #[test]
    fn training_does_not_change_the_clock_or_the_result_when_recorded() {
        for (start, style) in [
            (env::Start::Header(4), None),
            (env::Start::Header(2), Some(CrossStyle::Lofted)),
            (env::Start::HeaderDive, None),
            (env::Start::Solo(1), None),
        ] {
            let run = |record| {
                let options = Options {
                    cross_style: style,
                    ..full()
                };
                let mut game = env::Env::new(options, start, record).unwrap();
                let mut signals = Vec::new();
                while !game.done() {
                    signals.push(game.step(&[None; 2 * env::TEAM]));
                }
                (game.finish(), signals)
            };
            let (bare, a) = run(false);
            let (recorded, b) = run(true);
            assert_eq!(a, b);
            assert_eq!(bare.outcome, recorded.outcome);
            assert!(bare.frames.is_empty());
            assert!(recorded.frames.iter().any(|s| s.skeletons.len() == 20));
            if let Some(style) = style {
                assert!(!bare.outcome.open_crosses.is_empty());
                assert!(bare.outcome.open_crosses.iter().all(|c| c.kind == style));
            }
        }
    }

    #[test]
    fn seven_a_side_has_no_keeper_or_stale_joint_packets() {
        let c = Options { size: 7, ..full() };
        let recorded = simulate(c, true).unwrap();
        assert_eq!(recorded.outcome, simulate(c, false).unwrap().outcome);
        assert!(recorded.frames.iter().any(|s| s.skeletons.len() == 12));
        for frame in recorded.frames {
            for packet in frame.skeletons {
                assert!(!packet.player.is_multiple_of(7));
                for joint in packet.points {
                    assert!(V::from_array(joint).is_finite() && joint[1] >= 0.);
                }
            }
        }
    }
}
