//! Follows one player through a match with recorded movement.
use crate::{
    bank::{Bank, Feature, HZ, JOINTS, Pose, SIZE, beat, distance, pitch, route},
    replay::{At, Replay},
    vec::*,
};
use std::f32::consts::TAU;

/// Height of the boot marker of a foot on the ground, as in the physics, and
/// where the marker is seen from the ankle.
const FLOOR: f32 = 0.085;
const BOOT: [f32; 2] = [0.015, 0.11];
/// Half the distance between the hip joints, and a leg that is nearly straight.
const HIPS: f32 = 0.095;
const LEG: f32 = 0.893;
/// Frames between two searches.
const EVERY: usize = 5;
/// The recordings end at a run of about 4 m/s. Faster players take the same
/// steps, only longer and quicker.
const FASTEST: f32 = 3.9;

pub struct Shown {
    /// Joints around the hips on the ground, in the direction faced.
    pub pose: Pose,
    /// How far legs and trunk belong to the physics: 1 where the ball is met.
    pub legs: f32,
    pub trunk: f32,
    /// Recorded frame it is based on.
    pub source: u32,
}

/// Feet flat on the same ground, whatever the recording.
pub(crate) fn level(bank: &Bank, at: f32) -> Pose {
    let mut p = bank.pose(at);
    let clip = &bank.clips[bank.clip_of[at as usize] as usize];
    for j in 0..2 {
        let down = pitch(&p, j) - clip.pitch;
        let (a, t) = (p[13 + 4 * j], p[14 + 4 * j]);
        let ankle = [a[0], FLOOR - BOOT[0] + (a[1] - clip.ankle).max(0.), a[2]];
        let flat = [t[0] - a[0], t[2] - a[2]];
        let long = dot(flat, flat).sqrt().max(1e-4);
        p[13 + 4 * j] = ankle;
        p[14 + 4 * j] = add(
            ankle,
            [
                flat[0] / long * down.cos(),
                -down.sin(),
                flat[1] / long * down.cos(),
            ],
        );
    }
    p
}

/// Fades the jump between two recordings out without a visible kink.
struct Blend {
    off: Pose,
    vel: Pose,
}
impl Blend {
    fn new() -> Self {
        Blend {
            off: [[0.; 3]; JOINTS],
            vel: [[0.; 3]; JOINTS],
        }
    }
    fn jump(&mut self, bank: &Bank, from: f32, to: f32) {
        let (a, b) = (level(bank, from), level(bank, to));
        let before = |at: f32| {
            let first = bank.clips[bank.clip_of[at as usize] as usize].range.start as f32;
            level(bank, (at - 1.).max(first))
        };
        let (a0, b0) = (before(from), before(to));
        for k in 0..JOINTS {
            self.off[k] = add(self.off[k], sub(a[k], b[k]));
            let change = sub(sub(a[k], a0[k]), sub(b[k], b0[k]));
            self.vel[k] = add(self.vel[k], change);
        }
    }
    /// Critically damped, half gone after about four frames.
    fn step(&mut self) {
        let y = 2. * std::f32::consts::LN_2 / 4.;
        let e = (-y).exp();
        for k in 0..JOINTS {
            let j = add(self.vel[k], mul(self.off[k], y));
            self.off[k] = mul(add(self.off[k], j), e);
            self.vel[k] = mul(sub(self.vel[k], mul(j, y)), e);
        }
    }
}

/// Weighted average around every frame that never looks past a restart.
fn soften(v: &[V2], cuts: &[bool], width: f32) -> Vec<V2> {
    let reach = (3. * width) as usize;
    let weight: Vec<f32> = (0..=reach)
        .map(|k| (-0.5 * (k as f32 / width).powi(2)).exp())
        .collect();
    (0..v.len())
        .map(|f| {
            let (mut sum, mut total) = (v[f], 1.);
            // The same number of frames on both sides, or a runner would be
            // pulled back at the ends.
            for (k, w) in weight.iter().enumerate().skip(1) {
                if k > f || f + k >= v.len() || cuts[f + 1 - k] || cuts[f + k] {
                    break;
                }
                for c in 0..2 {
                    sum[c] += w * (v[f - k][c] + v[f + k][c]);
                }
                total += 2. * w;
            }
            [sum[0] / total, sum[1] / total]
        })
        .collect()
}

/// Full strength up to `full` frames from a marked one, nothing beyond `gone`.
fn spread(marks: &[bool], full: f32, gone: f32) -> Vec<f32> {
    let n = marks.len();
    let mut away = vec![99_f32; n];
    let mut last = 99.;
    for f in 0..n {
        last = if marks[f] { 0. } else { last + 1. };
        away[f] = last;
    }
    last = 99.;
    for f in (0..n).rev() {
        last = if marks[f] { 0. } else { last + 1. };
        away[f] = away[f].min(last);
    }
    away.iter().map(|d| 1. - step(full, gone, *d)).collect()
}

/// Where legs and trunk have to stay with the physics.
fn ties(replay: &Replay, i: usize) -> (Vec<f32>, Vec<f32>) {
    let track = &replay.players[i];
    let n = track.len();
    let (mut legs, mut trunk) = (vec![false; n], vec![false; n]);
    // Running with the ball the legs are only borrowed for the touch itself.
    let mut brief = vec![false; n];
    let fast = |f: usize| {
        let (a, b) = (f.saturating_sub(3), (f + 3).min(n - 1));
        let (p, q) = (track[a].points[2], track[b].points[2]);
        let pace = (q[0] - p[0]).hypot(q[2] - p[2]) * HZ / (b - a).max(1) as f32;
        (4.3..12.).contains(&pace)
    };
    for (f, p) in track.iter().enumerate() {
        let (hip, head, ball) = (p.points[2], p.points[0], replay.ball[f]);
        // Jumping, falling, or leaning into an opponent.
        let odd =
            !(0.80..0.97).contains(&hip[1]) || (head[0] - hip[0]).hypot(head[2] - hip[2]) > 0.32;
        trunk[f] = odd;
        let near = ball[1] < 0.8 && (ball[0] - hip[0]).hypot(ball[2] - hip[2]) < 1.35;
        legs[f] = odd || near && !fast(f);
    }
    for &(f, player, part) in &replay.touches {
        if player == i && f < n {
            for g in [f, (f + 1).min(n - 1)] {
                if fast(f) && part >= 3 {
                    brief[g] = true;
                } else {
                    legs[g] = true;
                }
                trunk[g] |= part < 3;
            }
        }
    }
    let legs = spread(&legs, 6., 14.);
    let brief = spread(&brief, 1., 5.);
    let legs = legs.iter().zip(brief).map(|(a, b)| a.max(b)).collect();
    (legs, spread(&trunk, 6., 14.))
}

/// How hard the player works to stop or turn, 0 to 1. It grows and fades over
/// a few frames, like the push itself.
fn effort(replay: &Replay, i: usize) -> Vec<f32> {
    let marks: Vec<bool> = replay.players[i]
        .iter()
        .enumerate()
        // Upright again once under way in the new direction.
        .map(|(f, p)| p.hard && !(f >= 14 && replay.players[i][f - 14].hard))
        .collect();
    let mut out = spread(&marks, 0., 6.);
    // Never across a restart.
    for (f, x) in out.iter_mut().enumerate() {
        let near = f.saturating_sub(6)..(f + 7).min(replay.cuts.len());
        if replay.cuts[near].contains(&true) {
            *x = 0.;
        }
    }
    out
}

/// Everything the search needs to know about the way of one player.
struct Way {
    path: Vec<V2>,
    heading: Vec<f32>,
    vel: Vec<V2>,
    push: Vec<V2>,
    /// First frame after the current stretch of play.
    end: Vec<usize>,
}
impl Way {
    fn new(track: &[At], cuts: &[bool]) -> Self {
        let n = track.len();
        let hips: Vec<V2> = track
            .iter()
            .map(|p| [p.points[2][0], p.points[2][2]])
            .collect();
        let path = soften(&hips, cuts, 2.);
        let mut end = vec![n; n];
        for f in (0..n.saturating_sub(1)).rev() {
            end[f] = if cuts[f + 1] { f + 1 } else { end[f + 1] };
        }
        let slope = |v: &[V2]| -> Vec<V2> {
            (0..n)
                .map(|f| {
                    let a = if f == 0 || cuts[f] { f } else { f - 1 };
                    let b = if f + 1 >= end[f] { f } else { f + 1 };
                    let k = HZ / (b - a).max(1) as f32;
                    [(v[b][0] - v[a][0]) * k, (v[b][1] - v[a][1]) * k]
                })
                .collect()
        };
        let vel = slope(&path);
        let push = slope(&soften(&vel, cuts, 4.));
        let mut heading: Vec<f32> = track.iter().map(|p| p.face[0].atan2(p.face[1])).collect();
        for f in 1..n {
            heading[f] = heading[f - 1] + wrap(heading[f] - heading[f - 1]);
        }
        Way {
            path,
            heading,
            vel,
            push,
            end,
        }
    }
    /// Position and heading some frames ahead. Nobody knows of a whistle in
    /// advance: up to it players run on.
    fn ahead(&self, f: usize, k: usize, slow: f32) -> (V2, f32) {
        let g = (f + k).min(self.end[f] - 1);
        let more = (f + k - g) as f32 / HZ;
        let p = [
            self.path[g][0] + self.vel[g][0] * more,
            self.path[g][1] + self.vel[g][1] * more,
        ];
        let here = self.path[f];
        (
            [
                here[0] + (p[0] - here[0]) * slow,
                here[1] + (p[1] - here[1]) * slow,
            ],
            self.heading[g],
        )
    }
    fn want(&self, f: usize, strides: f32) -> Feature {
        let (far, _) = self.ahead(f, 28, 1.);
        let mean = (far[0] - self.path[f][0]).hypot(far[1] - self.path[f][1]) * HZ / 28.;
        let now = dot(self.vel[f], self.vel[f]).sqrt();
        let slow = (FASTEST / mean.max(now).max(0.01)).min(1.);
        let mut want = [0.; SIZE];
        want[..12].copy_from_slice(&route(|k| self.ahead(f, k, slow)));
        want[24..].copy_from_slice(&beat(clock(strides), now));
        want
    }
}
/// Stride of the physics as the angle used by the library.
fn clock(strides: f32) -> f32 {
    TAU * (strides - 0.25)
}

#[derive(Clone, Copy, Default)]
struct Foot {
    /// Where the boot stands, and how far that is from the recording.
    held: Option<V2>,
    off: V2,
    /// Where the recording had it a frame ago.
    seen: Option<V2>,
}

pub fn follow(replay: &Replay, i: usize, bank: &Bank) -> Vec<Shown> {
    let track = &replay.players[i];
    let way = Way::new(track, &replay.cuts);
    let (legs, trunk) = ties(replay, i);
    let hard = effort(replay, i);
    let mut out = Vec::with_capacity(track.len());
    let mut at = 0_f32;
    let mut blend = Blend::new();
    let mut feet = [Foot::default(); 2];
    let (mut rate, mut long, mut drop) = (1_f32, 1_f32, 0_f32);
    for f in 0..track.len() {
        let want = way.want(f, track[f].strides);
        let pace = dot(way.vel[f], way.vel[f]).sqrt();
        if f == 0 || replay.cuts[f] {
            at = bank.search(&want, f32::MAX, false).unwrap_or(0) as f32;
            blend = Blend::new();
            feet = Default::default();
            (rate, long, drop) = (1., 1., 0.);
        } else {
            at += rate;
            let clip = &bank.clips[bank.clip_of[(at - rate) as usize] as usize];
            let over = at >= clip.last as f32;
            at = at.min((clip.range.end - 1) as f32);
            if over || (f + i).is_multiple_of(EVERY) {
                let mut want = want;
                let here = &bank.features[at as usize];
                want[12..24].copy_from_slice(&here[12..24]);
                // Changing has to be worth it.
                let stay = if over {
                    f32::MAX
                } else {
                    0.8 * distance(&want, here) - 0.03
                };
                if let Some(to) = bank.search(&want, stay, true) {
                    blend.jump(bank, at, to as f32);
                    at = to as f32;
                }
            }
            blend.step();
        }
        let source = &bank.frames[at.round() as usize];
        let recorded = dot(source.vel, source.vel).sqrt();
        // Cover the ground of the match: quicker steps first, then longer.
        let k = if recorded > 0.3 { pace / recorded } else { 1. };
        let mut to = if pace > 0.3 {
            k.sqrt().clamp(0.75, 1.5)
        } else {
            1.
        };
        let far = (k / to).clamp(0.3, 1.9);
        // Keep the recorded stride together with the feet of the physics, so
        // that they can take over when the ball is near.
        let behind = wrap(clock(track[f].strides) - source.phase) / TAU;
        to += (0.8 * behind).clamp(-0.22, 0.22) * step(0.6, 1.4, pace);
        rate += 0.3 * (to - rate);
        long += 0.3 * (far - long);

        let mut p = level(bank, at);
        for (k, joint) in p.iter_mut().enumerate() {
            *joint = add(*joint, blend.off[k]);
        }
        // Lean into a start, a stop or a turn.
        let push = turn(way.push[f], -way.heading[f]);
        let size = dot(push, push).sqrt().max(0.01);
        let e = hard[f];
        let lean = (0.055 * (1. + e) * size).min(0.28 + 0.14 * e) / size;
        // Low over bent knees when it is done hard.
        for joint in &mut p[..=10] {
            joint[1] -= 0.07 * e;
        }
        let hip = p[0][1];
        for joint in &mut p[1..=10] {
            let up = joint[1] - hip;
            joint[0] += push[0] * lean * up;
            joint[2] += push[1] * lean * up;
        }
        let along = turn(way.vel[f], -way.heading[f]);
        let along = if pace > 0.2 {
            [along[0] / pace, along[1] / pace]
        } else {
            [0., 0.]
        };
        // The physics decides where the hips are.
        let root = [track[f].points[2][0], track[f].points[2][2]];
        let heading = track[f].face[0].atan2(track[f].face[1]);
        plant(
            &mut p,
            &mut feet,
            &mut drop,
            Ground {
                root,
                heading,
                along,
                long,
                down: source.planted,
            },
        );
        out.push(Shown {
            pose: p,
            legs: legs[f],
            trunk: trunk[f],
            source: at as u32,
        });
    }
    out
}

struct Ground {
    root: V2,
    heading: f32,
    along: V2,
    long: f32,
    down: [bool; 2],
}

/// Longer steps, and feet that stay where they are put down.
fn plant(p: &mut Pose, feet: &mut [Foot; 2], drop: &mut f32, g: Ground) {
    let mut across = [p[11][0] - p[15][0], p[11][2] - p[15][2]];
    let wide = dot(across, across).sqrt().max(0.01);
    across = [across[0] / wide * HIPS, across[1] / wide * HIPS];
    let mut lower = 0_f32;
    let mut boots = [([0.; 3], [0.; 2], 0.); 2];
    for (j, foot) in feet.iter_mut().enumerate() {
        let sign = 1. - 2. * j as f32;
        let socket = [
            p[0][0] + across[0] * sign,
            p[0][1],
            p[0][2] + across[1] * sign,
        ];
        let mut ankle = p[13 + 4 * j];
        let to = sub(p[14 + 4 * j], ankle);
        let flat = to[0].hypot(to[2]).max(1e-4);
        let point = [to[0] / flat, to[2] / flat];
        let mut down = (-to[1]).atan2(flat).clamp(-0.6, 1.2);
        let reach = (ankle[0] - socket[0]) * g.along[0] + (ankle[2] - socket[2]) * g.along[1];
        let more = (reach * g.long).clamp(-0.52, 0.52) - reach;
        ankle[0] += g.along[0] * more;
        ankle[2] += g.along[1] * more;
        // The boot marker is what stands on the ground.
        let ahead = |down: f32| BOOT[1] * down.cos() - BOOT[0] * down.sin();
        let height = |down: f32| FLOOR + BOOT[1] * down.sin() - BOOT[0] * down.cos();
        let boot = [
            ankle[0] + point[0] * ahead(down),
            ankle[2] + point[1] * ahead(down),
        ];
        let seen = turn(boot, g.heading);
        let free = [g.root[0] + seen[0], g.root[1] + seen[1]];
        // Down where the recorded foot is, or where it comes to rest on the
        // grass. It stays until it clearly comes up again.
        let low = ankle[1] - height(down);
        let slow = foot
            .seen
            .is_some_and(|s| (s[0] - free[0]).hypot(s[1] - free[1]) * HZ < 1.2);
        foot.seen = Some(free);
        let stays = foot.held.is_some() && low < 0.03;
        if g.down[j] || stays || low < 0.012 && slow {
            let held = *foot
                .held
                .get_or_insert([free[0] + foot.off[0], free[1] + foot.off[1]]);
            foot.off = [held[0] - free[0], held[1] - free[1]];
            ankle[1] = ankle[1].min(height(down) + 0.008);
            if dot(foot.off, foot.off).sqrt() > 0.24 {
                foot.held = None;
            }
        } else {
            foot.held = None;
        }
        if foot.held.is_none() {
            // A foot on its way does not drag through the grass.
            ankle[1] = ankle[1].max(height(down) + 0.022);
        }
        if foot.held.is_none() {
            foot.off = [foot.off[0] * 0.78, foot.off[1] * 0.78];
        }
        let shift = turn(foot.off, -g.heading);
        let boot = [boot[0] + shift[0], boot[1] + shift[1]];
        let lift = (ankle[1] - height(down)).max(0.);
        let set = |down: f32| {
            let y = (height(down) + lift).max(FLOOR - BOOT[0]);
            [
                boot[0] - point[0] * ahead(down),
                y,
                boot[1] - point[1] * ahead(down),
            ]
        };
        // A leg too short for its step comes up onto the toes.
        while len(sub(set(down), socket)) > LEG && down < 0.9 {
            down += 0.05;
        }
        ankle = set(down);
        let side = (ankle[0] - socket[0]).hypot(ankle[2] - socket[2]);
        lower = lower.max(socket[1] - ankle[1] - (LEG * LEG - side * side).max(0.).sqrt());
        boots[j] = (ankle, point, down);
    }
    // Only then the hips give way, and they come up again slowly.
    *drop = lower.clamp(*drop * 0.85, *drop + 0.02).clamp(0., 0.12);
    for joint in &mut p[..=10] {
        joint[1] -= *drop;
    }
    for (j, (ankle, point, down)) in boots.into_iter().enumerate() {
        let sign = 1. - 2. * j as f32;
        let socket = [
            p[0][0] + across[0] * sign,
            p[0][1],
            p[0][2] + across[1] * sign,
        ];
        let leg = sub(ankle, socket);
        let ankle = if len(leg) > LEG {
            add(socket, mul(leg, LEG / len(leg)))
        } else {
            ankle
        };
        let old = p[13 + 4 * j];
        p[12 + 4 * j] = add(p[12 + 4 * j], mul(sub(ankle, old), 0.5));
        p[11 + 4 * j] = socket;
        p[13 + 4 * j] = ankle;
        let toe = [point[0] * down.cos(), -down.sin(), point[1] * down.cos()];
        p[14 + 4 * j] = add(ankle, mul(toe, 0.15));
    }
}
