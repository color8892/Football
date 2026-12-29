//! Recorded running, frame by frame, with what a search compares.
use crate::vec::{V2, V3, dot, turn, wrap};
use std::{error::Error, f32::consts::TAU, ops::Range, path::Path};

pub const JOINTS: usize = 19;
pub const HZ: f32 = 30.;
const COLUMNS: usize = JOINTS * 3 + 5;
/// Frames ahead at which the way to go is compared.
pub const AHEAD: [usize; 3] = [8, 16, 28];
/// Within the current search interval a player can start, brake or pivot.
pub(crate) const NEAR: usize = 5;
/// Route, feet, support, beat, local velocities, short impulse and yaw.
pub const SIZE: usize = 12 + 12 + 2 + 2 + 6 + 4;
pub(crate) const STANCE: Range<usize> = 12..26;
/// Hips of a player standing upright, as in the physics.
pub const HIP: f32 = 0.935;

pub type Pose = [V3; JOINTS];
pub type Feature = [f32; SIZE];

#[derive(Clone)]
pub struct Frame {
    /// Joints around the smooth path of the body, facing +Z.
    pub pose: Pose,
    /// Smooth velocity as seen by the player.
    pub vel: V2,
    pub planted: [bool; 2],
    /// Place in the stride as an angle: 0 when the left foot is furthest ahead.
    pub phase: f32,
}
pub struct Clip {
    pub name: String,
    pub range: Range<usize>,
    /// Frames before this one have enough recording after them.
    pub last: usize,
    /// Height of the ankles and pitch of the feet flat on the ground.
    pub ankle: f32,
    pub pitch: f32,
}
pub struct Bank {
    pub frames: Vec<Frame>,
    pub clips: Vec<Clip>,
    pub features: Vec<Feature>,
    /// Frames a search may land on, and the clip of every frame.
    pub usable: Vec<u32>,
    pub clip_of: Vec<u16>,
}

/// The other foot, the other side.
fn mirrored(p: &Pose) -> Pose {
    std::array::from_fn(|i| {
        let from = match i {
            5..=7 => i + 3,
            8..=10 => i - 3,
            11..=14 => i + 4,
            15..=18 => i - 4,
            _ => i,
        };
        let [x, y, z] = p[from];
        [-x, y, z]
    })
}
fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.)
}
/// Way ahead and turn ahead, from the player's own point of view.
pub fn route(at: impl Fn(usize) -> (V2, f32)) -> [f32; 12] {
    let (here, facing) = at(0);
    let mut out = [0.; 12];
    for (k, &n) in AHEAD.iter().enumerate() {
        let (p, h) = at(n);
        let way = turn([p[0] - here[0], p[1] - here[1]], -facing);
        let pace = HZ / n as f32;
        out[2 * k] = way[0] * pace;
        out[2 * k + 1] = way[1] * pace;
        let h = wrap(h - facing);
        out[6 + 2 * k] = 0.8 * h.sin();
        out[7 + 2 * k] = 0.8 * h.cos();
    }
    out
}

/// A short sideways step into a turn and braking to a stop can have the
/// same average path. Compare velocity relative to the chest at each instant,
/// including the entry velocity before the first trajectory sample.
pub(crate) fn motion(phase: f32, now: V2, near: V2, next: V2, yaw: f32) -> [f32; 12] {
    let [c, s] = beat(phase, dot(now, now).sqrt());
    // Express both velocities in the entry frame. Turning the chest while
    // running straight changes local velocity, but is not a push sideways.
    let exit = turn(near, yaw);
    // Entry matters most for continuity. The three route samples already
    // carry a strong vote for the destination.
    [
        c,
        s,
        now[0] * 1.45,
        now[1] * 1.45,
        next[0] * 0.65,
        next[1] * 0.65,
        near[0] * 0.85,
        near[1] * 0.85,
        (exit[0] - now[0]) * 0.75,
        (exit[1] - now[1]) * 0.75,
        yaw.sin(),
        yaw.cos(),
    ]
}

impl Bank {
    pub fn load(path: &Path) -> Result<Self, Box<dyn Error>> {
        Self::parse(&std::fs::read(path)?)
    }
    pub fn parse(raw: &[u8]) -> Result<Self, Box<dyn Error>> {
        if raw.len() < 16 || &raw[..8] != b"GAIT1\0\0\0" {
            return Err("not a gait library".into());
        }
        let word = |at: usize| u32::from_le_bytes(raw[at..at + 4].try_into().unwrap()) as usize;
        let (head, count) = (word(8), word(12));
        let body = 16 + head;
        if raw.len() != body + count * COLUMNS * 4 {
            return Err("gait library is cut short".into());
        }
        let list: Vec<serde_json::Value> = serde_json::from_slice(&raw[16..body])?;
        let values: Vec<f32> = raw[body..]
            .as_chunks()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        let mut bank = Bank {
            frames: vec![],
            clips: vec![],
            features: vec![],
            usable: vec![],
            clip_of: vec![],
        };
        for flip in [false, true] {
            for item in &list {
                let field = |k: &str| item[k].as_u64().ok_or("gait library: bad clip list");
                let (start, len) = (field("start")? as usize, field("len")? as usize);
                let last = field("use")? as usize;
                if start + len > count || last > len || len < 40 {
                    return Err("gait library: bad clip range".into());
                }
                let rows = &values[start * COLUMNS..(start + len) * COLUMNS];
                let name = item["name"].as_str().unwrap_or("").to_owned();
                bank.add(name, rows, last, flip);
            }
        }
        Ok(bank)
    }
    fn add(&mut self, name: String, rows: &[f32], last: usize, flip: bool) {
        let first = self.frames.len();
        // Both sources stand equally tall in the end.
        let scale = HIP
            / if name.starts_with("100STYLE") {
                0.924
            } else {
                0.975
            };
        let rows = rows.as_chunks::<COLUMNS>().0;
        let sign = if flip { -1. } else { 1. };
        let mut path = vec![];
        for r in rows {
            let pose: Pose = std::array::from_fn(|j| std::array::from_fn(|k| r[3 * j + k] * scale));
            let mut planted = [r[60] > 0.5, r[61] > 0.5];
            if flip {
                planted.swap(0, 1);
            }
            path.push(([r[57] * scale * sign, r[58] * scale], r[59] * sign));
            self.frames.push(Frame {
                pose: if flip { mirrored(&pose) } else { pose },
                vel: [0.; 2],
                planted,
                phase: 0.,
            });
        }
        let n = rows.len();
        let frames = &mut self.frames[first..];
        for i in 0..n {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(n - 1));
            let d = [path[b].0[0] - path[a].0[0], path[b].0[1] - path[a].0[1]];
            let k = HZ / (b - a) as f32;
            frames[i].vel = turn([d[0] * k, d[1] * k], -path[i].1);
        }
        phases(frames);
        let mut ankles = vec![];
        let mut pitches = vec![];
        for f in frames.iter() {
            for (j, down) in f.planted.iter().enumerate() {
                if *down {
                    ankles.push(f.pose[13 + 4 * j][1]);
                    pitches.push(pitch(&f.pose, j));
                }
            }
        }
        let id = self.clips.len() as u16;
        self.clips.push(Clip {
            name,
            range: first..first + n,
            last: first + last,
            ankle: median(ankles),
            pitch: median(pitches),
        });
        for i in 0..n {
            let mut f = [0.; SIZE];
            f[..12].copy_from_slice(&route(|k| path[(i + k).min(n - 1)]));
            let (a, b) = (i.max(1) - 1, (i.max(1)));
            f[12..24].copy_from_slice(&feet(
                &self.frames[first + i].pose,
                &self.frames[first + a].pose,
                &self.frames[first + b].pose,
            ));
            let here = &self.frames[first + i];
            // Prefer to keep the support foot, even if the two candidate
            // poses are close to one another at the end of a stride.
            f[24..26].copy_from_slice(&here.planted.map(|down| if down { 0.9 } else { 0. }));
            let next = &self.frames[first + (i + AHEAD[0]).min(n - 1)];
            let near = (i + NEAR).min(n - 1);
            f[STANCE.end..].copy_from_slice(&motion(
                here.phase,
                here.vel,
                self.frames[first + near].vel,
                next.vel,
                path[near].1 - path[i].1,
            ));
            self.features.push(f);
            self.clip_of.push(id);
            if i < last {
                self.usable.push((first + i) as u32);
            }
        }
    }
    /// Pose between two recorded frames of one clip.
    pub fn pose(&self, at: f32) -> Pose {
        let i = at as usize;
        let j = (i + 1).min(self.clips[self.clip_of[i] as usize].range.end - 1);
        let u = at - i as f32;
        let (a, b) = (&self.frames[i].pose, &self.frames[j].pose);
        std::array::from_fn(|k| std::array::from_fn(|c| a[k][c] + (b[k][c] - a[k][c]) * u))
    }
    /// Closest frame, and its distance. `best` is what it has to beat.
    /// Without `feet` any stance will do, as after everybody has been moved.
    pub fn search(&self, want: &Feature, mut best: f32, feet: bool) -> Option<usize> {
        let rest = if feet { STANCE.start } else { STANCE.end };
        let mut found = None;
        for &i in &self.usable {
            let f = &self.features[i as usize];
            // Reject most candidates on displacement alone before reading
            // future facing, stance and the extra velocity features.
            if distance(&want[..6], &f[..6]) >= best {
                continue;
            }
            // Preserve the summation order for close decisions at a tie.
            let mut cost = distance(&want[..12], &f[..12]);
            if cost < best {
                cost += distance(&want[rest..], &f[rest..]);
                if cost < best {
                    best = cost;
                    found = Some(i as usize);
                }
            }
        }
        found
    }
}
pub fn distance(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum()
}
/// How far a foot points down, in radians.
pub fn pitch(p: &Pose, side: usize) -> f32 {
    let (a, t) = (p[13 + 4 * side], p[14 + 4 * side]);
    (a[1] - t[1]).atan2((t[0] - a[0]).hypot(t[2] - a[2]))
}
/// Both feet under the hips and how fast they move.
pub fn feet(now: &Pose, a: &Pose, b: &Pose) -> [f32; 12] {
    let mut out = [0.; 12];
    for j in 0..2 {
        for c in 0..3 {
            out[3 * j + c] = 2.5 * now[13 + 4 * j][c];
            out[6 + 3 * j + c] = 0.12 * HZ * (b[13 + 4 * j][c] - a[13 + 4 * j][c]);
        }
    }
    out
}
/// Place in the stride. It means little for somebody who hardly moves.
pub fn beat(phase: f32, pace: f32) -> [f32; 2] {
    let k = 0.7 * ((pace - 0.3) / 0.7).clamp(0., 1.);
    [k * phase.cos(), k * phase.sin()]
}
/// Reads the stride off the distance between the feet along the run.
fn phases(frames: &mut [Frame]) {
    let n = frames.len();
    let apart: Vec<f32> = frames
        .iter()
        .map(|f| {
            let pace = dot(f.vel, f.vel).sqrt();
            let way = if pace > 0.15 {
                [f.vel[0] / pace, f.vel[1] / pace]
            } else {
                [0., 1.]
            };
            let (l, r) = (f.pose[14], f.pose[18]);
            // Sideways one foot always leads: only the change counts.
            dot([l[0] - r[0], l[2] - r[2]], way)
        })
        .collect();
    for i in 0..n {
        let near = &apart[i.saturating_sub(18)..(i + 19).min(n)];
        let low = near.iter().copied().fold(f32::MAX, f32::min);
        let high = near.iter().copied().fold(f32::MIN, f32::max);
        let half = ((high - low) / 2.).max(0.02);
        let level = ((apart[i] - (high + low) / 2.) / half).clamp(-1., 1.);
        let falling = apart[(i + 1).min(n - 1)] <= apart[i.saturating_sub(1)];
        let angle = level.acos();
        frames[i].phase = if falling { angle } else { TAU - angle };
    }
}

#[cfg(test)]
mod search_tests;
