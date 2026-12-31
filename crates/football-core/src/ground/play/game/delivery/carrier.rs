//! The trained carrier (A205): which way to lead the ball with an opponent
//! close, in the attacking half. It sees what a player on the pitch sees and
//! what this player had in mind, and answers with a direction for a second.
//! The features follow `training/carrier.py`.
use super::super::env::{IDEA, OBS, PERIOD, TEAM};
use super::super::*;
use super::policy::{Broken, Layer, Reader, best, order, silu, unseal};

const MAGIC: &[u8; 8] = b"FBCARRY1";
const VIEW: usize = 67;
const WIDE: usize = 96;
/// The built-in play first, then every direction at a jog and at a sprint.
pub const CHOICES: usize = 13;
/// Only with an opponent this close (m) and this far up the pitch, where 0 is
/// the halfway line and 1 the goal line.
const NEAR: f32 = 5.;
const DEEP: f32 = 0.33;
/// How long a direction is kept, and the time from one decision to the next.
const HOLD: u32 = 10 * PERIOD;
const PAUSE: u32 = 40 * PERIOD;

/// Across and ahead for the team of the carrier, and whether to sprint.
fn ways() -> [[f32; 3]; CHOICES - 1] {
    std::array::from_fn(|k| {
        let turn = [0_f64, 45., -45., 90., -90., 180.][k / 2].to_radians();
        [turn.sin() as f32, turn.cos() as f32, (k % 2) as f32]
    })
}

/// The view, mirrored so that the carrier is on the positive side.
fn see(obs: &[f64], idea: &[f32], side: f64) -> Vec<f32> {
    let mut x = Vec::with_capacity(VIEW + IDEA);
    let mut put = |v: f64| x.push(v.clamp(-4., 4.) as f32);
    for (k, &v) in obs[..6].iter().enumerate() {
        put(v * if k % 2 == 0 { side } else { 1. });
    }
    obs[6..10].iter().for_each(|&v| put(v));
    for (k, by) in [(35, side), (36, 1.), (24, side), (26, 1.)] {
        put(obs[k] * by * 2.);
    }
    obs[39..42].iter().for_each(|&v| put(v));
    let far = |r: &[f64]| (r[0] * r[0] + r[1] * r[1]).sqrt();
    let near = |all: &[&[f64]]| {
        let mut ids = order(all.len(), |i| far(all[i]));
        ids.truncate(5);
        ids
    };
    let rivals: Vec<_> = obs[102..157].chunks(5).collect();
    let mates: Vec<_> = obs[42..102].chunks(6).collect();
    for (all, by) in [(&rivals, 5.), (&mates, 2.)] {
        let ids = near(all);
        for (from, by) in [(0, by), (2, 1.)] {
            for &i in &ids {
                put(all[i][from] * side * by);
                put(all[i][from + 1] * by);
            }
        }
        for &i in &ids {
            put(if by == 5. {
                far(all[i]) * by
            } else {
                all[i][4]
            });
        }
    }
    debug_assert_eq!(x.len(), VIEW);
    x.extend(idea);
    for k in [12, 14] {
        x[VIEW + k] *= side as f32;
    }
    x
}

/// Several networks with the same task. Their forecasts are averaged.
pub struct Carrier {
    nets: Vec<[Layer; 3]>,
    margin: f32,
}
impl Carrier {
    /// Reads what `training/export_carrier.py` wrote.
    pub fn read(raw: &[u8]) -> Result<Self, &'static str> {
        let mut r = Reader(unseal(raw, MAGIC)?);
        let shape = [r.count()?, r.count()?];
        let nets = r.count()?;
        if shape != [VIEW + IDEA, CHOICES] || !(1..=8).contains(&nets) {
            return Err("the model belongs to other features");
        }
        let near = |(a, b): (&f32, &f32)| (a - b).abs() < 1e-6;
        let listed = r.numbers(3 * (CHOICES - 1))?;
        if !listed.iter().zip(ways().as_flattened()).all(near) {
            return Err("the model belongs to other choices");
        }
        let margin = r.numbers(1)?[0];
        let nets = (0..nets)
            .map(|_| {
                Ok([
                    r.layer(VIEW + IDEA + 4, WIDE)?,
                    r.layer(WIDE, WIDE)?,
                    r.layer(WIDE, 1)?,
                ])
            })
            .collect::<Result<_, &'static str>>()?;
        if !r.0.is_empty() {
            return Err("the model file is too long");
        }
        Ok(Self { nets, margin })
    }

    /// What each choice is worth, the built-in play first.
    pub fn values(&self, obs: &[f32], idea: &[f32]) -> Result<Vec<f32>, Broken> {
        if obs.len() != OBS || idea.len() != IDEA || obs.iter().chain(idea).any(|x| !x.is_finite())
        {
            return Err(Broken);
        }
        let obs: Vec<_> = obs.iter().map(|&x| f64::from(x)).collect();
        let side = if obs[0] < 0. { -1. } else { 1. };
        let mut row = see(&obs, idea, side);
        let mut out = vec![0.; CHOICES];
        let (mut a, mut b) = (vec![], vec![]);
        for (k, value) in out.iter_mut().enumerate() {
            row.truncate(VIEW + IDEA);
            row.extend(match k {
                0 => [0., 0., 0., 1.],
                _ => {
                    let [across, ahead, sprint] = ways()[k - 1];
                    [across * side as f32, ahead, sprint, 0.]
                }
            });
            for net in &self.nets {
                net[0].apply(&row, &mut a);
                silu(&mut a);
                net[1].apply(&a, &mut b);
                silu(&mut b);
                net[2].apply(&b, &mut a);
                *value += a[0] / self.nets.len() as f32;
            }
        }
        Ok(out)
    }

    /// Row in the list of ways, 0 for the built-in play.
    pub fn choose(&self, obs: &[f32], idea: &[f32]) -> Result<usize, Broken> {
        Ok(best(&self.values(obs, idea)?, 0, self.margin)?.unwrap_or(0))
    }
}

/// How the carrier of one team is being led.
#[derive(Clone, Copy, Debug, Default)]
pub struct Leading {
    /// Player and choice in force.
    now: Option<(usize, usize)>,
    until: u32,
    ready: u32,
}
impl Leading {
    pub fn now(&self) -> Option<(usize, usize)> {
        self.now
    }
    /// Leave the ball to the built-in play at once.
    pub(in super::super) fn stop(&mut self) -> Option<(usize, usize)> {
        self.now.take()
    }
    /// Give the carrier of a team the order for the ticks to come. Any other
    /// order comes first, and so does a cross on its way. Returns a new
    /// decision, if one was taken.
    pub(in super::super) fn order(
        &mut self,
        model: &Carrier,
        sim: &mut Sim,
        team: usize,
        may_choose: bool,
    ) -> Result<Option<(usize, usize)>, Broken> {
        let tick = sim.m.tick;
        let owner = sim.m.owner.filter(|i| i / TEAM == team);
        if owner.is_some_and(|i| sim.m.booked_by(i)) {
            self.now = None;
            self.ready = tick + PAUSE;
            return Ok(None);
        }
        let mut fresh = None;
        if may_choose
            && tick >= self.ready
            && let Some(k) = sim
                .carrier(team)
                .filter(|k| sim.m.pilot[team * TEAM + k].is_none())
        {
            let i = team * TEAM + k;
            let mut obs = [0.; OBS];
            sim.observe(None, team, k, &mut obs);
            if obs[41] * 5. < NEAR && obs[1] >= DEEP {
                let idea = sim.carrier_idea(team).ok_or(Broken)?;
                self.ready = tick + PAUSE;
                self.until = tick + HOLD;
                let choice = model.choose(&obs, &idea)?;
                self.now = (choice > 0).then_some((i, choice));
                fresh = Some((i, choice));
            }
        }
        self.now = self
            .now
            .filter(|&(i, _)| tick < self.until && owner == Some(i));
        if let Some((i, k)) = self.now
            && sim.m.pilot[i].is_none()
        {
            let [across, ahead, sprint] = ways()[k - 1];
            sim.m.pilot[i] = Some(Command {
                across,
                ahead,
                sprint: sprint > 0.5,
                ..Command::default()
            });
        }
        Ok(fresh)
    }
}

#[cfg(test)]
pub(in super::super) mod tests {
    use super::super::policy::seal;
    use super::*;

    /// A model that always takes the same choice.
    pub(in super::super::super) fn file(choice: usize) -> Vec<u8> {
        let mut body = vec![];
        for n in [(VIEW + IDEA) as u32, CHOICES as u32, 1] {
            body.extend(n.to_le_bytes());
        }
        let mut numbers = ways().as_flattened().to_vec();
        numbers.push(0.);
        let mut first = vec![0.; (VIEW + IDEA + 4) * WIDE + WIDE];
        // The first neurons see only the choice, mirrored side left out.
        let from = VIEW + IDEA;
        if choice == 0 {
            first[from + 3] = 5.;
        } else {
            first[from + 1] = 5. * ways()[choice - 1][1];
            first[from + 2] = if ways()[choice - 1][2] > 0. { 5. } else { -5. };
        }
        numbers.extend(first);
        let mut second = vec![0.; WIDE * WIDE + WIDE];
        second[0] = 1.;
        numbers.extend(second);
        let mut last = vec![0.; WIDE + 1];
        last[0] = 1.;
        numbers.extend(last);
        body.extend(numbers.iter().flat_map(|x: &f32| x.to_le_bytes()));
        seal(&body, MAGIC)
    }

    #[test]
    fn only_a_whole_and_fitting_file_is_read() {
        let good = file(2);
        assert!(Carrier::read(&good).is_ok());
        let error = |raw: &[u8]| Carrier::read(raw).err().unwrap();
        assert_eq!(error(b"FBPAIR01"), "not a model file");
        let mut hurt = good.clone();
        hurt[900] ^= 1;
        assert_eq!(error(&hurt), "the model file is damaged");
        let body = &good[8..good.len() - 8];
        assert_eq!(
            error(&seal(&body[..body.len() - 4], MAGIC)),
            "the model file is cut"
        );
        assert_eq!(
            error(&seal(&[body, &[0; 4]].concat(), MAGIC)),
            "the model file is too long"
        );
        let mut other = body.to_vec();
        other[15] ^= 0x40;
        assert_eq!(
            error(&seal(&other, MAGIC)),
            "the model belongs to other choices"
        );
    }

    #[test]
    fn a_broken_view_gives_no_answer_and_the_choice_is_the_best_one() {
        let mut obs = [0.1; OBS];
        let idea = [0.; IDEA];
        for k in [0, 2] {
            let model = Carrier::read(&file(k)).unwrap();
            assert_eq!(model.choose(&obs, &idea), Ok(k));
            assert_eq!(model.choose(&obs, &idea[1..]), Err(Broken));
        }
        obs[80] = f32::NAN;
        let model = Carrier::read(&file(2)).unwrap();
        assert_eq!(model.choose(&obs, &idea), Err(Broken));
    }
}
