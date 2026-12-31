//! A request advances the match once. No simulation clock runs while paused.
use football_core::ground::play::game::{
    Act, Options,
    delivery::{carrier::Carrier, policy::Pair},
    live::{Dribble, Input, Learned, Session, Wing},
};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{self, BufRead, BufWriter, Write},
    path::{Path, PathBuf},
};

fn parse(line: &str) -> Result<Option<Input>, &'static str> {
    let v: Value = serde_json::from_str(line).map_err(|_| "invalid JSON")?;
    let o = v.as_object().ok_or("expected an input object")?;
    for k in o.keys() {
        if !matches!(
            k.as_str(),
            "x" | "z"
                | "sprint"
                | "jump"
                | "action"
                | "switch"
                | "power"
                | "quit"
                | "aim_x"
                | "aim_y"
        ) {
            return Err("unknown input field");
        }
    }
    let key = |name| {
        o.get(name)
            .map_or(Ok(false), |v| v.as_bool().ok_or("expected boolean"))
    };
    let num = |name, default: f32| {
        o.get(name).map_or(Ok(default), |v| {
            v.as_f64().map(|n| n as f32).ok_or("expected number")
        })
    };
    if key("quit")? {
        return Ok(None);
    }
    let act = match o.get("action").map_or(Some(""), Value::as_str) {
        Some("") => Act::Keep,
        Some("pass") => Act::Pass,
        Some("through") => Act::Through,
        Some("shot") => Act::Shot,
        Some("cross") => Act::Cross,
        Some("long") => Act::Long,
        Some("knock") => Act::Knock,
        _ => return Err("unknown action"),
    };
    Ok(Some(Input {
        x: num("x", 0.)?,
        z: num("z", 0.)?,
        sprint: key("sprint")?,
        jump: key("jump")?,
        switch: key("switch")?,
        act,
        power: num("power", 0.5)?,
        aim: if o.contains_key("aim_x") || o.contains_key("aim_y") {
            Some((num("aim_x", 0.)?, num("aim_y", 0.)?))
        } else {
            None
        },
    }))
}

pub fn run(
    c: Options,
    path: Option<PathBuf>,
    wing: Option<&str>,
    pair: Option<&Path>,
    dribble: Option<&Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    let side = match wing {
        Some("left") => Some(Wing::Left),
        Some("right") => Some(Wing::Right),
        None => None,
        _ => return Err("expected left or right wing".into()),
    };
    let mut session = Session::start(c, path.is_some(), side)?;
    // A bad file must not keep anybody from playing.
    let read =
        |file: &Path| std::fs::read(file).map_err(|_| "the model file is missing".to_string());
    if let Some(file) = pair {
        let model = read(file).and_then(|raw| Pair::read(&raw).map_err(str::to_string));
        session.learn(Learned::new(model));
    }
    if let Some(file) = dribble {
        let model = read(file).and_then(|raw| Carrier::read(&raw).map_err(str::to_string));
        session.dribble(Dribble::new(model));
    }
    let mut out = BufWriter::new(io::stdout().lock());
    let mut lines = io::stdin().lock().lines();
    let mut error = None;
    loop {
        if let Some(message) = error.take() {
            serde_json::to_writer(&mut out, &json!({"error":message}))?;
        } else {
            serde_json::to_writer(&mut out, &session.state())?;
        }
        if session.done() {
            if let Some(p) = path {
                let mut file = BufWriter::new(File::create(p)?);
                serde_json::to_writer(&mut file, &session.into_replay()?)?;
                file.flush()?;
            }
            writeln!(out)?;
            out.flush()?;
            return Ok(());
        }
        writeln!(out)?;
        out.flush()?;
        let Some(line) = lines.next() else {
            return Ok(());
        };
        match parse(&line?) {
            Ok(Some(input)) => error = session.step(input).err(),
            Ok(None) => return Ok(()),
            Err(e) => error = Some(e),
        }
    }
}
