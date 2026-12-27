//! Motion matching for match replays: finds recorded running that goes where
//! each player went. It reads a finished replay, so it can look ahead, and it
//! never changes the match.
pub mod bank;
pub mod body;
pub mod replay;
#[cfg(test)]
mod tests;
mod vec;

use bank::Bank;
use replay::Replay;

/// One pose per player and frame, in the order of the replay.
pub struct Track {
    pub players: Vec<Vec<body::Shown>>,
    /// Names of the recordings in use, most used first, with their frames.
    pub used: Vec<(String, usize)>,
}

pub fn animate(replay: &Replay, bank: &Bank) -> Track {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let count = replay.players.len();
    let mut players: Vec<Vec<body::Shown>> = Vec::with_capacity(count);
    for group in (0..count)
        .collect::<Vec<_>>()
        .chunks(threads.min(count).max(1))
    {
        std::thread::scope(|s| {
            let jobs: Vec<_> = group
                .iter()
                .map(|&i| s.spawn(move || body::follow(replay, i, bank)))
                .collect();
            players.extend(jobs.into_iter().map(|j| j.join().expect("matching failed")));
        });
    }
    let mut uses = std::collections::BTreeMap::<&str, usize>::new();
    for shown in players.iter().flatten() {
        let clip = bank.clip_of[shown.source as usize] as usize;
        *uses.entry(&bank.clips[clip].name).or_default() += 1;
    }
    let mut used: Vec<_> = uses.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    used.sort_by_key(|u| std::cmp::Reverse(u.1));
    Track { players, used }
}

/// Bytes for the viewer: "POSE1", then players, frames, the size of the replay
/// file they belong to, and the length of the JSON list of recordings, that list, and for every frame and player the 19
/// joints in tenths of a millimetre followed by the two weights in 1/1000.
pub fn encode(track: &Track, size: usize) -> Vec<u8> {
    let names: Vec<&str> = track.used.iter().map(|u| u.0.as_str()).collect();
    let names = serde_json::to_vec(&names).expect("names are plain text");
    let frames = track.players.first().map_or(0, Vec::len);
    let mut out = b"POSE1\0\0\0".to_vec();
    for v in [track.players.len(), frames, size, names.len()] {
        out.extend((v as u32).to_le_bytes());
    }
    out.extend(names);
    for f in 0..frames {
        for p in &track.players {
            for v in p[f].pose.iter().flatten() {
                out.extend(((v * 1e4).round().clamp(-32767., 32767.) as i16).to_le_bytes());
            }
            for v in [p[f].legs, p[f].trunk] {
                out.extend(((v * 1000.).round() as i16).to_le_bytes());
            }
        }
    }
    out
}
