//! What matching needs from a match replay.
use crate::vec::{V2, V3};
use serde_json::Value;
use std::error::Error;

#[derive(Clone, Copy)]
pub struct At {
    pub face: V2,
    /// Head, chest, hips, boots, gloves in the world.
    pub points: [V3; 7],
    /// Strides since the last restart.
    pub strides: f32,
    /// Stopping hard or turning away with the ball.
    pub hard: bool,
    /// First stable support after a recorded A98 flight (left, right).
    pub touchdown: Option<[bool; 2]>,
}
pub struct Replay {
    pub players: Vec<Vec<At>>,
    pub ball: Vec<V3>,
    /// Frames at which everybody is put somewhere else.
    pub cuts: Vec<bool>,
    /// Frame, player and part of every touch.
    pub touches: Vec<(usize, usize, usize)>,
}
pub const PARTS: [&str; 7] = [
    "head",
    "chest",
    "hip",
    "left_boot",
    "right_boot",
    "left_glove",
    "right_glove",
];
const RESTARTS: [&str; 13] = [
    "kickoff",
    "halftime",
    "goal_kick",
    "corner",
    "drill",
    "solo",
    "throw",
    "penalty",
    "offside",
    "free_kick",
    "throw_in",
    "indirect",
    "drop",
];

fn number(v: &Value) -> Result<f32, Box<dyn Error>> {
    Ok(v.as_f64().ok_or("replay: expected a number")? as f32)
}
fn point(v: &Value) -> Result<V3, Box<dyn Error>> {
    Ok([number(&v[0])?, number(&v[1])?, number(&v[2])?])
}
fn list<'a>(v: &'a Value, what: &str) -> Result<&'a Vec<Value>, Box<dyn Error>> {
    v.as_array()
        .ok_or_else(|| format!("replay: no {what}").into())
}

impl Replay {
    pub fn parse(raw: &[u8]) -> Result<Self, Box<dyn Error>> {
        let data: Value = serde_json::from_slice(raw)?;
        let frames = list(&data["frames"], "frames")?;
        let count = frames
            .first()
            .map_or(Ok(0), |f| list(&f["players"], "players").map(Vec::len))?;
        if data["pitch"].is_null() || count == 0 {
            return Err("not a match replay".into());
        }
        let mut out = Replay {
            players: vec![Vec::with_capacity(frames.len()); count],
            ball: vec![],
            cuts: vec![false; frames.len()],
            touches: vec![],
        };
        for f in frames {
            out.ball.push(point(&f["ball"])?);
            let strides = list(&f["strides"], "strides; write it again with this version")?;
            let players = list(&f["players"], "players")?;
            if players.len() != count || strides.len() != count {
                return Err("replay: players come and go".into());
            }
            for (i, p) in players.iter().enumerate() {
                let face = point(&p["face"])?;
                let mut points = [[0.; 3]; 7];
                for (k, v) in points.iter_mut().enumerate() {
                    *v = point(&p["points"][k])?;
                }
                out.players[i].push(At {
                    face: [face[0], face[2]],
                    points,
                    strides: number(&strides[i])?,
                    touchdown: None,
                    hard: matches!(p["phase"].as_str(), Some("check" | "turn")),
                });
            }
        }
        let tick = |v: &Value| v["tick"].as_u64().ok_or("replay: event without a tick");
        for e in list(&data["outcome"]["events"], "events")? {
            // The first frame drawn after everybody has been moved.
            let t = tick(e)?;
            let at = t.div_ceil(4) as usize;
            let kind = e["kind"].as_str().unwrap_or_default();
            if RESTARTS.contains(&kind) && at < out.cuts.len() {
                out.cuts[at] = true;
                // Training can reset a drill after the frame at this exact
                // tick has already been recorded. Never blend across the warp.
                if matches!(kind, "drill" | "solo")
                    && t.is_multiple_of(4)
                    && at + 1 < out.cuts.len()
                    && out.players.iter().any(|track| {
                        let a = track[at].points[2];
                        let b = track[at + 1].points[2];
                        (b[0] - a[0]).hypot(b[2] - a[2]) > 2.
                    })
                {
                    out.cuts[at + 1] = true;
                }
            }
        }
        for c in list(&data["outcome"]["contacts"], "contacts")? {
            let part = c["part"]
                .as_str()
                .and_then(|p| PARTS.iter().position(|q| *q == p));
            let player = c["player"].as_u64();
            if let (Some(part), Some(player)) = (part, player) {
                out.touches
                    .push((tick(c)? as usize / 4, player as usize, part));
            }
        }
        if data["options"]["realistic_physics"] == true {
            out.mark_landings(frames);
        }
        Ok(out)
    }

    // An ordinary sprint has both boots airborne too. Only look after a
    // jump reported by the simulator, never across a restart or a foot hit.
    fn mark_landings(&mut self, frames: &[Value]) {
        // Search up to three frames (100 ms) after the last airborne sample.
        const WINDOW: u8 = 3;
        let mut pending = vec![0_u8; self.players.len()];
        for (f, frame) in frames.iter().enumerate() {
            if self.cuts[f] {
                pending.fill(0);
                continue;
            }
            for drive in frame["drives"].as_array().into_iter().flatten() {
                let Some(idx) = drive["player"].as_u64() else {
                    continue;
                };
                if let Some(delay) = pending.get_mut(idx as usize) {
                    match drive["state"].as_str() {
                        Some("air") => *delay = WINDOW + 1,
                        Some("fall" | "brace" | "rise") => *delay = 0,
                        _ => (),
                    }
                }
            }
            for (i, (track, delay)) in self.players.iter_mut().zip(&mut pending).enumerate() {
                if *delay == 0 {
                    continue;
                }
                *delay -= 1;
                if *delay == WINDOW || f + 1 == frames.len() || self.cuts[f + 1] {
                    continue;
                }
                if self.touches.iter().any(|&(t, player, part)| {
                    i == player && (3..=4).contains(&part) && t.abs_diff(f) <= 1
                }) {
                    *delay = 0;
                    continue;
                }
                let down = [3, 4].map(|j| {
                    let [x, y, z] = track[f].points[j];
                    let [a, b, c] = track[f + 1].points[j];
                    y.max(b) <= 0.097 && (x - a).hypot(z - c) < 0.025
                });
                if down.contains(&true) {
                    track[f].touchdown = Some(down);
                    *delay = 0;
                }
            }
        }
    }
}
