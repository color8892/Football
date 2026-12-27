use football_motion::{animate, bank::Bank, encode, replay::Replay};
use std::{error::Error, path::PathBuf};

/// football-motion gait.bin replay.json... writes replay.json.pose next to each.
fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let bank = Bank::load(
        &args
            .next()
            .ok_or("usage: football-motion gait.bin replay.json...")?,
    )?;
    for path in args {
        let raw = std::fs::read(&path)?;
        let replay = Replay::parse(&raw)?;
        let track = animate(&replay, &bank);
        let mut out = path.clone().into_os_string();
        out.push(".pose");
        std::fs::write(&out, encode(&track, raw.len()))?;
        let total: usize = track.used.iter().map(|u| u.1).sum();
        let shares: Vec<String> = track
            .used
            .iter()
            .map(|(k, n)| format!("{k} {:.1}%", 100. * *n as f32 / total as f32))
            .collect();
        println!("{}: {}", PathBuf::from(out).display(), shares.join(", "));
    }
    Ok(())
}
