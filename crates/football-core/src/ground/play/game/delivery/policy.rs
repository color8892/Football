//! The trained winger and runner in live play (A202). They see what a player
//! on the pitch sees and answer with a `Serve` or a `Finish`, nothing else.
//! The features follow `training/winger.py` and `training/receiver.py`.
use super::super::env::{OBS, TEAM};
use super::receiver::Finish;
use super::winger::Serve;

const MAGIC: &[u8; 8] = b"FBPAIR01";
const STATE: usize = 69;
const CHOICE: usize = 21;
const FEEL: usize = 54;
const WISH: usize = 14;
/// Half of the pitch and the target inside a post (m).
const HALF: [f64; 2] = [34., 52.5];
const POST: f64 = 2.5;
const PACE: [f64; 6] = [23.5, 20.5, 18.8, 18., 14.3, 23.];
const HANG: [f64; 6] = [0.60, 0.78, 1.04, 1.10, 1.58, 0.58];
const SPOTS: [P; 3] = [[3.2, 5.5], [0., 9.], [-4.8, 6.5]];
const CUTBACKS: [P; 3] = [[4., 11.], [0., 14.], [-4., 12.]];

type P = [f64; 2];
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn ahead(a: P, v: P, t: f64) -> P {
    [a[0] + v[0] * t, a[1] + v[1] * t]
}
fn len(a: P) -> f64 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}

struct Body {
    at: P,
    vel: P,
    off: bool,
}

/// Seen from the side the ball is on: towards that wing and away from the goal
/// line, in metres. The same for both wings and both teams.
struct View<'a> {
    obs: &'a [f64],
    turn: P,
    me: P,
    mates: Vec<Body>,
    /// The keeper first.
    rivals: Vec<Body>,
}
impl<'a> View<'a> {
    fn new(obs: &'a [f64]) -> Self {
        let turn = [if obs[27] < 0. { -1. } else { 1. }, -1.];
        let me = [obs[0] * HALF[0] * turn[0], HALF[1] * (1. - obs[1])];
        let body = |r: &[f64]| Body {
            at: [me[0] + r[0] * 30. * turn[0], me[1] + r[1] * 30. * turn[1]],
            vel: [r[2] * 8. * turn[0], r[3] * 8. * turn[1]],
            off: r[4] > 0.5,
        };
        Self {
            obs,
            turn,
            me,
            mates: obs[42..102].chunks(6).map(body).collect(),
            rivals: obs[102..157].chunks(5).map(body).collect(),
        }
    }
    fn vel(&self) -> P {
        [
            self.obs[2] * 8. * self.turn[0],
            self.obs[3] * 8. * self.turn[1],
        ]
    }
    fn face(&self) -> P {
        [self.obs[4] * self.turn[0], self.obs[5] * self.turn[1]]
    }
    /// Where the ball comes down to head height.
    fn drop(&self) -> P {
        let at = [OBS - 3, OBS - 2].map(|k| self.obs[k]);
        [
            self.me[0] + at[0] * self.turn[0],
            self.me[1] + at[1] * self.turn[1],
        ]
    }
}

/// Indices of the smallest values, the first of equals first.
pub(super) fn order(n: usize, key: impl Fn(usize) -> f64) -> Vec<usize> {
    let mut all: Vec<_> = (0..n).collect();
    all.sort_by(|&a, &b| key(a).total_cmp(&key(b)));
    all
}

#[derive(Default)]
struct Row(Vec<f32>);
impl Row {
    fn put(&mut self, x: f64) {
        self.0.push(x.clamp(-4., 4.) as f32);
    }
    fn pair(&mut self, p: P, by: P) {
        self.put(p[0] / by[0]);
        self.put(p[1] / by[1]);
    }
    fn speeds(&mut self, all: &[Body], who: &[usize]) {
        for &i in who {
            self.pair(all[i].vel, [8.; 2]);
        }
    }
    fn places(&mut self, all: &[Body], who: &[usize], from: P, by: P) {
        for &i in who {
            self.pair(sub(all[i].at, from), by);
        }
    }
}

fn state(w: &View) -> Vec<f32> {
    let mut x = Row::default();
    let near = order(11, |i| len(sub(w.rivals[i].at, w.me)));
    let front = order(10, |i| w.mates[i].at[1]);
    let back: Vec<_> = order(10, |i| w.rivals[i + 1].at[1])
        .into_iter()
        .map(|i| i + 1)
        .collect();
    x.pair(w.me, [34., 30.]);
    x.pair(w.vel(), [8.; 2]);
    x.pair(w.face(), [1.; 2]);
    x.pair([w.obs[6], w.obs[7]], [1.; 2]);
    x.places(&w.rivals, &near[..2], w.me, [10.; 2]);
    x.speeds(&w.rivals, &near[..2]);
    x.pair(w.rivals[0].at, [10.; 2]);
    x.pair(w.rivals[0].vel, [8.; 2]);
    x.places(&w.mates, &front[..5], [0.; 2], [20., 30.]);
    x.speeds(&w.mates, &front[..5]);
    for &i in &front[..5] {
        x.put(f64::from(u8::from(w.mates[i].off)));
    }
    x.places(&w.rivals, &back[..6], [0.; 2], [20., 30.]);
    x.speeds(&w.rivals, &back[..6]);
    debug_assert_eq!(x.0.len(), STATE);
    x.0
}

/// Delay, flight, area and pace. The first row leaves the ball to the usual play.
fn services() -> Vec<[f32; 4]> {
    let mut out = vec![];
    for delay in [0., 0.35, 0.7] {
        for flight in 0..6 {
            for area in 0..3 {
                for pace in [0.9, 1.1] {
                    out.push([delay, flight as f32, area as f32, pace]);
                }
            }
        }
    }
    out
}
/// When and where to, in the order of `Finish::new`.
fn finishes() -> Vec<[f32; 2]> {
    (0..18).map(|k| [(k / 6) as f32, (k % 6) as f32]).collect()
}
const USUAL: usize = 6;

/// How far an opponent stands beside a path, if between its ends.
fn beside(gap: P, way: P, span: f64) -> (f64, f64) {
    (
        (gap[0] * way[0] + gap[1] * way[1]) / span,
        (gap[0] * way[1] - gap[1] * way[0]).abs() / span,
    )
}

fn service(w: &View, delay: f64, flight: usize, area: usize, pace: f64) -> Vec<f32> {
    let mut spot = SPOTS[area];
    if flight == 5 {
        spot = [CUTBACKS[area][0], CUTBACKS[area][1].max(w.me[1] + 3.)];
    }
    let way = sub(spot, w.me);
    let span = len(way);
    let air = (span / (PACE[flight] * pace)).max(HANG[flight] / pace);
    let t = (delay + air).min(1.);
    let reach = |b: &Body| len(sub(ahead(b.at, b.vel, t), spot));
    let mut ours: Vec<_> = w
        .mates
        .iter()
        .map(|b| if b.off { 40. } else { reach(b) })
        .collect();
    ours.sort_by(f64::total_cmp);
    let theirs = w.rivals[1..].iter().map(reach).fold(f64::MAX, f64::min);
    let lane = w
        .rivals
        .iter()
        .map(|b| beside(sub(ahead(b.at, b.vel, delay), w.me), way, span))
        .filter(|&(along, _)| along > 0.3 && along < span * 0.85)
        .fold(9., |least: f64, (_, aside)| least.min(aside));
    let mut x = Row(vec![0.; 11]);
    x.0[0] = delay as f32;
    x.0[1 + flight] = 1.;
    x.0[7 + area] = 1.;
    x.0[10] = ((pace - 1.) * 10.) as f32;
    for v in [
        spot[0] / 10.,
        spot[1] / 20.,
        span / 30.,
        air,
        ours[0] / 5.,
        ours[1] / 5.,
        theirs / 5.,
        len(sub(w.rivals[0].at, spot)) / 10.,
        lane.min(3.) / 3.,
    ] {
        x.put(v);
    }
    x.0.push(0.);
    x.0
}

fn feel(w: &View) -> Vec<f32> {
    let mut x = Row::default();
    let o = w.obs;
    let drop = w.drop();
    let ball = [
        w.me[0] + o[21] * 30. * w.turn[0],
        w.me[1] + o[22] * 30. * w.turn[1],
    ];
    let from = |p: P| {
        order(10, |i| len(sub(w.rivals[i + 1].at, p)))
            .into_iter()
            .map(|i| i + 1)
            .collect::<Vec<_>>()
    };
    let (near, race) = (from(w.me), from(drop));
    let mates = order(10, |i| {
        if w.mates[i].off {
            99.
        } else {
            len(sub(w.mates[i].at, drop))
        }
    });
    x.pair(w.me, [20.; 2]);
    x.pair(w.vel(), [8.; 2]);
    x.pair(w.face(), [1.; 2]);
    x.put(o[6]);
    x.pair(ball, [34., 30.]);
    x.put(o[23]);
    x.pair([o[24] * w.turn[0], o[26] * w.turn[1]], [1.; 2]);
    x.put(o[25]);
    x.pair(sub(drop, w.me), [5.; 2]);
    x.pair(drop, [10.; 2]);
    x.put(o[OBS - 1]);
    x.pair(w.rivals[0].at, [5.; 2]);
    x.pair(w.rivals[0].vel, [8.; 2]);
    x.places(&w.rivals, &near[..3], w.me, [5.; 2]);
    x.speeds(&w.rivals, &near[..3]);
    x.places(&w.rivals, &race[..2], drop, [5.; 2]);
    x.speeds(&w.rivals, &race[..2]);
    x.places(&w.mates, &mates[..3], drop, [10.; 2]);
    x.speeds(&w.mates, &mates[..3]);
    debug_assert_eq!(x.0.len(), FEEL);
    x.0
}

fn wish(w: &View, when: usize, goal: usize) -> Vec<f32> {
    let mut x = Row(vec![0.; 9]);
    x.0[when] = 1.;
    x.0[3 + goal] = 1.;
    if matches!(goal, 0 | 5) {
        x.0.resize(WISH, 0.);
        return x.0;
    }
    let drop = w.drop();
    let to = [if goal < 3 { POST } else { -POST }, 0.];
    let way = sub(to, drop);
    let span = len(way).max(0.1);
    let past: Vec<_> = w
        .rivals
        .iter()
        .map(|b| beside(sub(ahead(b.at, b.vel, 0.3), drop), way, span))
        .collect();
    let lane = past[1..]
        .iter()
        .filter(|&&(along, _)| along > 0.3 && along < span)
        .fold(3., |least: f64, &(_, aside)| least.min(aside));
    for v in [
        span / 10.,
        way[0] / span,
        past[0].1.min(4.) / 4.,
        lane / 3.,
        (w.rivals[0].at[0] - to[0]).abs() / 4.,
    ] {
        x.put(v);
    }
    x.0
}

/// Weights with one row per output.
pub(super) struct Layer {
    inputs: usize,
    weight: Vec<f32>,
    bias: Vec<f32>,
}
impl Layer {
    pub(super) fn apply(&self, x: &[f32], out: &mut Vec<f32>) {
        out.clear();
        for (row, b) in self.weight.chunks_exact(self.inputs).zip(&self.bias) {
            // Eight sums side by side, so that the compiler can use wide registers.
            let mut sum = [0.; 8];
            let ((a, w), (c, y)) = (row.as_chunks::<8>(), x.as_chunks::<8>());
            let rest: f32 = w.iter().zip(y).map(|(w, x)| w * x).sum();
            for (w, x) in a.iter().zip(c) {
                for k in 0..8 {
                    sum[k] += w[k] * x[k];
                }
            }
            out.push(sum.iter().sum::<f32>() + rest + b);
        }
    }
}
pub(super) fn silu(x: &mut [f32]) {
    for v in x {
        *v /= 1. + (-*v).exp();
    }
}

/// Several networks with the same task. Their forecasts are averaged.
struct Model {
    nets: Vec<[Layer; 5]>,
    margin: f32,
    bonus: [f32; 2],
}
impl Model {
    /// Expected points of every choice.
    fn values(&self, seen: &[f32], choices: &[Vec<f32>]) -> Vec<f32> {
        let mut out = vec![0.; choices.len()];
        let (mut a, mut b) = (vec![], vec![]);
        for net in &self.nets {
            net[0].apply(seen, &mut a);
            silu(&mut a);
            net[1].apply(&a, &mut b);
            silu(&mut b);
            let body = b.clone();
            for (value, choice) in out.iter_mut().zip(choices) {
                a.clone_from(&body);
                a.extend(choice);
                net[2].apply(&a, &mut b);
                silu(&mut b);
                net[3].apply(&b, &mut a);
                silu(&mut a);
                net[4].apply(&a, &mut b);
                let p = |k: usize| b.get(k).map_or(0., |x: &f32| 1. / (1. + (-x).exp()));
                *value += (p(2) + p(3) - p(4) + self.bonus[0] * p(5) + self.bonus[1] * p(6))
                    / self.nets.len() as f32;
            }
        }
        out
    }
}
/// A view or a forecast with a number that is not finite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Broken;

/// The best choice if it beats the usual one by the margin.
pub(super) fn best(values: &[f32], usual: usize, margin: f32) -> Result<Option<usize>, Broken> {
    if values.iter().any(|v| !v.is_finite()) {
        return Err(Broken);
    }
    let first = |top: usize, k: usize| if values[k] > values[top] { k } else { top };
    let top = (0..values.len()).filter(|&k| k != usual).reduce(first);
    Ok(top.filter(|&top| values[top] > values[usual] + margin))
}

pub(super) struct Reader<'a>(pub(super) &'a [u8]);
impl Reader<'_> {
    fn word(&mut self) -> Result<[u8; 4], &'static str> {
        let (word, rest) = self.0.split_first_chunk().ok_or("the model file is cut")?;
        self.0 = rest;
        Ok(*word)
    }
    pub(super) fn count(&mut self) -> Result<usize, &'static str> {
        Ok(u32::from_le_bytes(self.word()?) as usize)
    }
    pub(super) fn numbers(&mut self, n: usize) -> Result<Vec<f32>, &'static str> {
        let out = (0..n)
            .map(|_| Ok(f32::from_le_bytes(self.word()?)))
            .collect::<Result<Vec<_>, &'static str>>()?;
        if out.iter().any(|x| !x.is_finite()) {
            return Err("the model holds broken numbers");
        }
        Ok(out)
    }
    pub(super) fn layer(&mut self, inputs: usize, outputs: usize) -> Result<Layer, &'static str> {
        Ok(Layer {
            inputs,
            weight: self.numbers(inputs * outputs)?,
            bias: self.numbers(outputs)?,
        })
    }
    fn model(
        &mut self,
        seen: usize,
        choice: usize,
        options: &[f32],
    ) -> Result<Model, &'static str> {
        let shape = [self.count()?, self.count()?];
        let (heads, nets, listed) = (self.count()?, self.count()?, self.count()?);
        if shape != [seen, choice] || !matches!(heads, 5 | 7) || !(1..=8).contains(&nets) {
            return Err("the model belongs to other features");
        }
        if listed != options.len() || self.numbers(listed)? != options {
            return Err("the model belongs to other choices");
        }
        let [margin, a, b] = self.numbers(3)?[..] else {
            unreachable!()
        };
        let sizes = [
            (seen, 128),
            (128, 128),
            (128 + choice, 128),
            (128, 64),
            (64, heads),
        ];
        let mut layer = |(inputs, outputs)| self.layer(inputs, outputs);
        let nets = (0..nets)
            .map(|_| {
                let [a, b, c, d, e] = sizes.map(&mut layer);
                Ok([a?, b?, c?, d?, e?])
            })
            .collect::<Result<_, &'static str>>()?;
        Ok(Model {
            nets,
            margin,
            bonus: [a, b],
        })
    }
}

fn checksum(body: &[u8]) -> [u8; 8] {
    let hash = body.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    hash.to_le_bytes()
}
/// The numbers of an undamaged file that begins with these letters.
pub(super) fn unseal<'a>(raw: &'a [u8], magic: &[u8; 8]) -> Result<&'a [u8], &'static str> {
    let (body, sum) = raw.split_last_chunk::<8>().ok_or("not a model file")?;
    let body = body
        .strip_prefix(magic.as_slice())
        .ok_or("not a model file")?;
    if checksum(body) != *sum {
        return Err("the model file is damaged");
    }
    Ok(body)
}
#[cfg(test)]
pub(super) fn seal(body: &[u8], magic: &[u8; 8]) -> Vec<u8> {
    [&magic[..], body, &checksum(body)].concat()
}

/// Winger and runner that learnt to play together.
pub struct Pair {
    winger: Model,
    runner: Model,
}
impl Pair {
    /// Reads what `training/export_pair.py` wrote.
    pub fn read(raw: &[u8]) -> Result<Self, &'static str> {
        let mut r = Reader(unseal(raw, MAGIC)?);
        let winger = r.model(STATE, CHOICE, services().as_flattened())?;
        let runner = r.model(FEEL, WISH, finishes().as_flattened())?;
        if !r.0.is_empty() {
            return Err("the model file is too long");
        }
        Ok(Self { winger, runner })
    }

    fn sight(obs: &[f32]) -> Result<Vec<f64>, Broken> {
        (obs.len() == OBS && obs.iter().all(|x| x.is_finite()))
            .then(|| obs.iter().map(|&x| f64::from(x)).collect())
            .ok_or(Broken)
    }

    /// Expected points of leaving the ball alone, then of every service.
    pub fn serve_values(&self, obs: &[f32]) -> Result<Vec<f32>, Broken> {
        let obs = Self::sight(obs)?;
        let w = View::new(&obs);
        let mut choices = vec![vec![0.; CHOICE]];
        choices[0][CHOICE - 1] = 1.;
        for [delay, flight, area, pace] in services() {
            // As written in Python, not the nearest single number.
            let round = |x: f32| (f64::from(x) * 100.).round() / 100.;
            choices.push(service(
                &w,
                round(delay),
                flight as usize,
                area as usize,
                round(pace),
            ));
        }
        Ok(self.winger.values(&state(&w), &choices))
    }

    /// Expected points of every way to finish.
    pub fn finish_values(&self, obs: &[f32]) -> Result<Vec<f32>, Broken> {
        let obs = Self::sight(obs)?;
        let w = View::new(&obs);
        let choices: Vec<_> = (0..18).map(|k| wish(&w, k / 6, k % 6)).collect();
        Ok(self.runner.values(&feel(&w), &choices))
    }

    /// Index and order for the winger on the ball, or None to play on as usual.
    pub fn serve(&self, obs: &[f32]) -> Result<Option<(usize, Serve)>, Broken> {
        let best = best(&self.serve_values(obs)?, 0, self.winger.margin)?;
        Ok(best.and_then(|k| {
            let [delay, flight, area, pace] = services()[k - 1];
            let serve = Serve::new(delay, flight as usize, area as usize, pace)?;
            Some((k - 1, serve))
        }))
    }

    /// Index and order for the runner of a cross.
    pub fn finish(&self, obs: &[f32]) -> Result<(usize, Finish), Broken> {
        let k = best(&self.finish_values(obs)?, USUAL, self.runner.margin)?.unwrap_or(USUAL);
        Finish::new(k / 6, k % 6).map(|f| (k, f)).ok_or(Broken)
    }
}

const _: () = assert!(TEAM == 11);

#[cfg(test)]
pub(in super::super) mod tests {
    use super::*;

    /// A file with small, repeatable weights.
    pub(in super::super::super) fn file(heads: u32, bend: impl Fn(&mut Vec<f32>)) -> Vec<u8> {
        let mut body = vec![];
        let mut seed = 1_u32;
        for (seen, choice, options) in [
            (STATE, CHOICE, services().as_flattened().to_vec()),
            (FEEL, WISH, finishes().as_flattened().to_vec()),
        ] {
            for n in [seen as u32, choice as u32, heads, 1, options.len() as u32] {
                body.extend(n.to_le_bytes());
            }
            let sizes = [
                (seen, 128),
                (128, 128),
                (128 + choice, 128),
                (128, 64),
                (64, heads as usize),
            ];
            let count: usize = sizes.iter().map(|(a, b)| (a + 1) * b).sum();
            let mut numbers = options;
            numbers.extend([0.; 3]);
            for _ in 0..count {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                numbers.push((seed >> 16) as f32 / 65536. * 0.4 - 0.2);
            }
            bend(&mut numbers);
            body.extend(numbers.iter().flat_map(|x| x.to_le_bytes()));
        }
        seal(&body)
    }
    fn seal(body: &[u8]) -> Vec<u8> {
        super::seal(body, MAGIC)
    }

    #[test]
    fn only_a_whole_and_fitting_file_is_read() {
        let good = file(5, |_| ());
        assert!(Pair::read(&good).is_ok() && Pair::read(&file(7, |_| ())).is_ok());
        let error = |raw: &[u8]| Pair::read(raw).err().unwrap();
        assert_eq!(error(b""), "not a model file");
        assert_eq!(error(&good[..good.len() - 1]), "the model file is damaged");
        let mut hurt = good.clone();
        hurt[5000] ^= 1;
        assert_eq!(error(&hurt), "the model file is damaged");
        assert_eq!(
            error(&file(6, |_| ())),
            "the model belongs to other features"
        );
        assert_eq!(
            error(&file(5, |x| x[0] = 9.)),
            "the model belongs to other choices"
        );
        assert_eq!(
            error(&file(5, |x| x[900] = f32::NAN)),
            "the model holds broken numbers"
        );
        let body = &good[8..good.len() - 8];
        assert_eq!(
            error(&seal(&body[..body.len() - 4])),
            "the model file is cut"
        );
        assert_eq!(
            error(&seal(&[body, &[0; 4]].concat())),
            "the model file is too long"
        );
    }

    #[test]
    fn a_broken_view_or_forecast_leaves_the_usual_play() {
        let pair = Pair::read(&file(5, |_| ())).unwrap();
        let mut obs = vec![0.1; OBS];
        assert_eq!(pair.serve_values(&obs).unwrap().len(), 109);
        assert_eq!(pair.finish_values(&obs).unwrap().len(), 18);
        obs[60] = f32::NAN;
        assert!(pair.serve(&obs).is_err() && pair.finish(&obs).is_err());
        assert!(pair.serve(&obs[1..]).is_err());
        assert_eq!(best(&[0., f32::NAN], 0, 0.), Err(Broken));
        assert_eq!(best(&[0.2, 0.3, 0.3], 0, 0.), Ok(Some(1)));
        assert_eq!(best(&[0.2, 0.3], 0, 0.2), Ok(None));
    }
}
