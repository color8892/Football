mod live;
use clap::Parser;
use football_core::{Cross, evaluate, replay};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
};

#[derive(Parser)]
#[command(
    about = "120 Hz headless ground, crossing & heading drills. Explicit parameters override the preset."
)]
struct Args {
    #[arg(long,default_value="standard",value_parser=["standard","low","driven","lofted","inswing","outswing"])]
    preset: String,
    /// Time from kick to takeoff, milliseconds
    #[arg(long)]
    jump_ms: Option<u32>,
    /// Vertical kick velocity in m/s
    #[arg(long)]
    lift: Option<f32>,
    /// Side spin in rad/s, positive bends towards goal
    #[arg(long, allow_negative_numbers = true)]
    spin: Option<f32>,
    /// Horizontal kick speed (m/s)
    #[arg(long)]
    speed: Option<f32>,
    /// Kick angle in degrees, positive towards goal
    #[arg(long, allow_negative_numbers = true)]
    angle: Option<f32>,
    /// Backspin in rad/s. Use negative values for topspin
    #[arg(long, allow_negative_numbers = true)]
    backspin: Option<f32>,
    /// Mirror the entire drill from the opposite wing
    #[arg(long)]
    right: bool,
    /// Vertical takeoff speed (m/s)
    #[arg(long)]
    jump_speed: Option<f32>,
    /// Approach speed towards goal (m/s)
    #[arg(long)]
    run: Option<f32>,
    /// Start jump further from goal by this distance (m)
    #[arg(long, allow_negative_numbers = true)]
    offset: Option<f32>,
    /// Nod intensity (0..1)
    #[arg(long)]
    power: Option<f32>,
    /// Head turn in degrees
    #[arg(long, allow_negative_numbers = true)]
    yaw: Option<f32>,
    /// Raise the contact surface to head down (degrees)
    #[arg(long, allow_negative_numbers = true)]
    press: Option<f32>,
    /// Disable the receiver to inspect the undisturbed trajectory
    #[arg(long)]
    no_header: bool,
    /// Two players contesting the cross. Omit for the original solo drill.
    #[arg(long,value_parser=["shield","intercept","race","aerial"])]
    duel: Option<String>,
    #[command(flatten)]
    players: Players,
    /// Ground ball drill: dribble, sprint, turn, trap or shield
    #[arg(long,conflicts_with_all=["duel","no_header","jump_ms","jump_speed","run","offset","speed","angle","lift","spin","backspin","power","yaw","press","preset"])]
    ground: Option<String>,
    #[arg(long, requires = "ground")]
    pace: Option<f32>,
    #[arg(long, requires = "ground")]
    turn_deg: Option<f32>,
    /// Precede a pass with an A4 trap, or set trap drill speed
    #[arg(long)]
    receive_speed: Option<f32>,
    #[arg(long)]
    cushion: Option<f32>,
    #[arg(long, requires = "ground")]
    brace: Option<f32>,
    /// Foot strike: short, long, cross, driven, lofted, inswing, outswing, cutback
    #[arg(long,conflicts_with_all=["ground","duel","no_header","jump_ms","jump_speed","run","offset","speed","angle","lift","spin","backspin","power","yaw","press","preset"])]
    pass: Option<String>,
    /// Continuous A7-A10 drill or A11 5v5 (box, wide, break, recycle)
    #[arg(long,conflicts_with_all=["pass","shot","ground","duel","no_header","jump_ms","jump_speed","run","speed","angle","lift","spin","backspin","yaw","press","preset","receive_speed","cushion"])]
    play: Option<String>,
    #[arg(long, requires = "play")]
    reaction_ms: Option<f32>,
    #[arg(long, requires = "play")]
    grip: Option<f32>,
    /// Finishing: place, power, curl, low, volley or halfvolley
    #[arg(long,conflicts_with_all=["pass","ground","duel","no_header","jump_ms","jump_speed","run","offset","speed","angle","lift","spin","backspin","power","yaw","press","preset","receive_speed","cushion"])]
    shot: Option<String>,
    #[arg(long, allow_negative_numbers = true)]
    timing_ms: Option<f32>,
    #[arg(long, requires = "shot")]
    balance: Option<f32>,
    #[arg(long, requires = "shot")]
    pressure: Option<f32>,
    /// Nominal swing speed (m/s)
    #[arg(long)]
    swing: Option<f32>,
    #[arg(long, allow_negative_numbers = true)]
    aim_deg: Option<f32>,
    /// Centre of the striking surface above turf (m)
    #[arg(long)]
    height: Option<f32>,
    #[arg(long, allow_negative_numbers = true)]
    brush: Option<f32>,
    /// Lateral support-foot error (m)
    #[arg(long, allow_negative_numbers = true)]
    plant: Option<f32>,
    /// Pass measurement distance or shot distance to goal (m)
    #[arg(long)]
    distance: Option<f32>,
    /// Full pitch, players per side including goalkeeper
    #[arg(long="match",conflicts_with_all=["ground","pass","play","shot","duel","right","preset","timing_ms","power","offset","speed","angle","lift","spin","backspin","jump_ms","jump_speed","run","yaw","press","no_header","receive_speed","cushion"])]
    size: Option<usize>,
    #[arg(long, requires = "size")]
    seconds: Option<u32>,
    /// Reproduce pre-A49 match seeds used by the old motion galleries.
    #[arg(long, requires = "size")]
    legacy_physics: bool,
    /// Run articulated outfield contacts, balance and neck drives at 120 Hz.
    #[arg(long, requires = "size", conflicts_with = "legacy_physics")]
    active_body: bool,
    /// Enable the articulated skeleton, foot grip, crossing and heading model.
    #[arg(long, requires = "size", conflicts_with = "legacy_physics")]
    full_physics: bool,
    /// Include dynamic support, shoulder duels, aerial challenges and glove deflections.
    #[arg(long, requires = "size", conflicts_with = "legacy_physics")]
    realistic_physics: bool,
    /// Add pressure-aware passing and tempo to realistic physics.
    #[arg(long, requires = "size", conflicts_with = "legacy_physics")]
    calibrated: bool,
    /// Use the contact and second-ball model in matches and live play. Implies --calibrated.
    #[arg(long, requires = "size", conflicts_with = "legacy_physics")]
    contact_physics: bool,
    /// Tune AI tempo, crossing, finishing and defending. Implies --contact-physics.
    #[arg(long, requires = "size", conflicts_with = "legacy_physics")]
    match_tuning: bool,
    /// Refine open-play physics, defending and tempo (A139). Implies --match-tuning.
    #[arg(long, requires = "size", conflicts_with = "legacy_physics")]
    realism_pass: bool,
    /// Refine possession, pressing, challenges and saves (A155). Implies --realism-pass.
    #[arg(long, requires = "size", conflicts_with = "legacy_physics")]
    composure: bool,
    /// Read contested crosses (A191). Implies --composure. Add 1 forecast,
    /// 2 decoy runs, 4 body position, 8 takeoff check, 16 defenders, 32 keeper,
    /// 64 shared marking, 128 trunk swing, 256 glancing stance, 512 placement,
    /// 1024 lay-offs, 2048 the own keeper covers a cross nobody meets.
    /// Other ways to defend: 4096 the keeper stays on the line, 8192 comes
    /// further out, 16384 fists, 32768 markers stand in the way of the cross.
    /// 317 by default.
    #[arg(long, requires = "size", conflicts_with = "legacy_physics", num_args = 0..=1,
          default_missing_value = "317", value_parser = clap::value_parser!(u16).range(1..))]
    aerial_ai: Option<u16>,
    /// Another --aerial-ai for red, 0 for none. Both teams share it otherwise.
    #[arg(long, requires = "size", conflicts_with = "legacy_physics",
          value_parser = clap::value_parser!(u16))]
    red_aerial_ai: Option<u16>,
    /// Defenders tell earlier who will head a cross and turn to the ball
    /// before they jump. For both teams, on top of --aerial-ai.
    #[arg(long, requires = "aerial_ai")]
    square_up: bool,
    /// Play as blue over stdin/stdout JSON lines (30 Hz). Implies --calibrated.
    #[arg(long, requires = "size", conflicts_with_all = ["legacy_physics","from","length","penalties","decide","stage","first_leg"])]
    live: bool,
    /// Begin in possession on the left or right wing (live 11v11).
    #[arg(long, requires = "live", conflicts_with = "red_starts", value_parser = ["left", "right"])]
    wing_start: Option<String>,
    /// Trained winger and runner for live play, from training/export_pair.py.
    /// Needs --composure. The built-in play goes on without a usable file.
    #[arg(long, requires = "live")]
    pair: Option<PathBuf>,
    /// Trained carrier for red in live play, from training/export_carrier.py.
    /// Needs --composure. The built-in play goes on without a usable file.
    #[arg(long, requires = "live")]
    dribble: Option<PathBuf>,
    /// Override open-play service in 11v11: inswing, outswing, driven, half, lofted.
    #[arg(long, requires = "size")]
    cross_style: Option<String>,
    /// balanced, press, counter or wide
    #[arg(long, requires = "size")]
    blue: Option<String>,
    #[arg(long, requires = "size")]
    red: Option<String>,
    #[arg(long, requires = "size")]
    red_starts: bool,
    /// 231 or 321 for 7, 433 or 442 for 11
    #[arg(long, requires = "size")]
    blue_shape: Option<u16>,
    #[arg(long, requires = "size")]
    red_shape: Option<u16>,
    /// Repeatable kick variation for batches. 0 (default) is noise-free
    #[arg(long, requires = "size")]
    seed: Option<u32>,
    /// Settle a draw with penalties. Matches of 45 minutes or more always do
    #[arg(long, requires = "size")]
    decide: bool,
    /// What a draw means: league (it stands), cup (extra time, then
    /// penalties) or auto
    #[arg(long, requires = "size")]
    stage: Option<String>,
    /// Goals of blue and red in the first leg, as 2-1
    #[arg(long, requires = "size")]
    first_leg: Option<String>,
    /// Shirts worn by squad players from the start, as 3,14. Red begins at 11
    #[arg(long, requires = "size", value_delimiter = ',')]
    benched: Vec<u32>,
    /// With --replay, start a match excerpt at this second
    #[arg(long, requires_all = ["size", "replay"])]
    from: Option<u32>,
    /// Duration of the excerpt in seconds (4 to 300, default 120)
    #[arg(long, requires = "from")]
    length: Option<u32>,
    /// Learned penalties for both teams, from training/penalties.py
    #[arg(long, requires = "size")]
    penalties: Option<PathBuf>,
    /// Write a replay for Godot
    #[arg(long)]
    replay: Option<PathBuf>,
}

#[derive(clap::Args)]
struct Players {
    /// Attacker mass (kg)
    #[arg(long, requires = "duel")]
    attacker_mass: Option<f32>,
    /// Attacker standing height (m)
    #[arg(long, requires = "duel")]
    attacker_height: Option<f32>,
    /// Ground bracing 0..1
    #[arg(long, requires = "duel")]
    attacker_brace: Option<f32>,
    #[arg(long, requires = "duel")]
    defender_mass: Option<f32>,
    #[arg(long, requires = "duel")]
    defender_height: Option<f32>,
    #[arg(long, requires = "duel")]
    defender_brace: Option<f32>,
    #[arg(long, requires = "duel")]
    defender_jump_ms: Option<u32>,
    #[arg(long, requires = "duel")]
    defender_jump_speed: Option<f32>,
    #[arg(long, requires = "duel")]
    defender_run: Option<f32>,
    #[arg(long, requires = "duel")]
    defender_power: Option<f32>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if args.pass.is_none()
        && args.shot.is_none()
        && [
            args.swing,
            args.height,
            args.aim_deg,
            args.brush,
            args.plant,
            args.distance,
        ]
        .iter()
        .any(Option::is_some)
    {
        return Err("strike options require --shot or --pass".into());
    }
    if let Some(size) = args.size {
        use football_core::ground::play::game::*;
        let book = match &args.penalties {
            Some(path) => {
                let book: penalty::Book = serde_json::from_slice(&std::fs::read(path)?)?;
                Some(book.checked()?)
            }
            None => None,
        };
        let aggregate = match &args.first_leg {
            Some(text) => {
                let (a, b) = text.split_once('-').ok_or("first leg as 2-1")?;
                [a.parse()?, b.parse()?]
            }
            None => [0; 2],
        };
        if args.benched.iter().any(|&i| i >= 2 * size as u32) {
            return Err("benched shirts are numbered from 0 through both teams".into());
        }
        let options = Options {
            size,
            legacy_physics: args.legacy_physics,
            active_body: args.active_body,
            full_physics: args.full_physics,
            realistic_physics: args.realistic_physics,
            calibrated: args.calibrated || args.live,
            contact_physics: args.contact_physics,
            match_tuning: args.match_tuning,
            realism_pass: args.realism_pass,
            composure: args.composure,
            aerial_ai: args.aerial_ai.unwrap_or_default(),
            aerial_ai_red: args.red_aerial_ai,
            square_up: args.square_up,
            cross_style: args
                .cross_style
                .as_deref()
                .map(CrossStyle::parse)
                .transpose()?,
            seconds: args.seconds.unwrap_or(60),
            blue: Style::parse(args.blue.as_deref().unwrap_or("wide"))?,
            red: Style::parse(args.red.as_deref().unwrap_or("press"))?,
            red_starts: args.red_starts,
            shapes: [
                args.blue_shape.unwrap_or_default(),
                args.red_shape.unwrap_or_default(),
            ],
            seed: args.seed.unwrap_or_default(),
            decide: args.decide,
            stage: Stage::parse(args.stage.as_deref().unwrap_or("auto"))?,
            aggregate,
            benched: args.benched.iter().fold(0, |mask, i| mask | 1 << i),
        };
        if args.live {
            return crate::live::run(
                options,
                args.replay,
                args.wing_start.as_deref(),
                args.pair.as_deref(),
                args.dribble.as_deref(),
            );
        }
        let books = [book.clone(), book];
        let game = match args.from {
            Some(from) => excerpt(options, from, args.length.unwrap_or(120), books)?,
            None => simulate_with(options, args.replay.is_some(), books)?,
        };
        if let Some(path) = args.replay {
            let mut w = BufWriter::new(File::create(path)?);
            serde_json::to_writer(&mut w, &game)?;
            w.flush()?;
        }
        println!("{}", serde_json::to_string(&game.outcome)?);
        return Ok(());
    }
    if let Some(name) = args.play {
        use football_core::ground::play::*;
        let mut c = Config::preset(&name)?;
        c.right = args.right;
        c.timing_ms = args.timing_ms.unwrap_or(c.timing_ms);
        c.reaction_ms = args.reaction_ms.unwrap_or(c.reaction_ms);
        c.grip = args.grip.unwrap_or(c.grip);
        c.power = args.power.unwrap_or(c.power);
        c.offset = args.offset.unwrap_or(c.offset);
        let clip = simulate(c, args.replay.is_some())?;
        if let Some(path) = args.replay {
            let mut writer = BufWriter::new(File::create(path)?);
            serde_json::to_writer(&mut writer, &clip)?;
            writer.flush()?;
        }
        println!("{}", serde_json::to_string(&clip.outcome)?);
        return Ok(());
    }
    if args.shot.is_none() && args.timing_ms.is_some() {
        return Err("timing-ms requires --play or --shot".into());
    }
    if let Some(name) = args.shot {
        use football_core::ground::shot::*;
        let mut k = Shot::preset(&name)?;
        k.right = args.right;
        k.swing = args.swing.unwrap_or(k.swing);
        k.height = args.height.unwrap_or(k.height);
        k.aim_deg = args.aim_deg.unwrap_or(k.aim_deg);
        k.brush = args.brush.unwrap_or(k.brush);
        k.plant = args.plant.unwrap_or(k.plant);
        k.distance = args.distance.unwrap_or(k.distance);
        k.timing_ms = args.timing_ms.unwrap_or(k.timing_ms);
        k.balance = args.balance.unwrap_or(k.balance);
        k.pressure = args.pressure.unwrap_or(k.pressure);
        let clip = simulate(k, args.replay.is_some())?;
        if let Some(path) = args.replay {
            let mut writer = BufWriter::new(File::create(path)?);
            serde_json::to_writer(&mut writer, &clip)?;
            writer.flush()?;
        }
        println!("{}", serde_json::to_string(&clip.outcome)?);
        return Ok(());
    }
    if args.ground.is_none()
        && args.pass.is_none()
        && (args.receive_speed.is_some() || args.cushion.is_some())
    {
        return Err("receive-speed and cushion require --ground or --pass".into());
    }
    if let Some(name) = args.pass {
        if args.cushion.is_some() && args.receive_speed.is_none() {
            return Err("pass cushion requires --receive-speed".into());
        }
        use football_core::ground::pass::*;
        let mut k = Kick::preset(&name)?;
        k.right = args.right;
        k.receive_speed = args.receive_speed;
        k.cushion = args.cushion.unwrap_or(k.cushion);
        k.swing = args.swing.unwrap_or(k.swing);
        k.height = args.height.unwrap_or(k.height);
        k.aim_deg = args.aim_deg.unwrap_or(k.aim_deg);
        k.brush = args.brush.unwrap_or(k.brush);
        k.plant = args.plant.unwrap_or(k.plant);
        k.distance = args.distance.unwrap_or(k.distance);
        let clip = simulate(k, args.replay.is_some())?;
        if let Some(path) = args.replay {
            let mut writer = BufWriter::new(File::create(path)?);
            serde_json::to_writer(&mut writer, &clip)?;
            writer.flush()?;
        }
        println!("{}", serde_json::to_string(&clip.outcome)?);
        return Ok(());
    }
    if let Some(name) = args.ground {
        use football_core::ground::*;
        let mut s = Settings::new(Drill::parse(&name)?);
        s.right = args.right;
        s.pace = args.pace.unwrap_or(s.pace);
        s.turn_deg = args.turn_deg.unwrap_or(s.turn_deg);
        s.receive_speed = args.receive_speed.unwrap_or(s.receive_speed);
        s.cushion = args.cushion.unwrap_or(s.cushion);
        s.brace = args.brace.unwrap_or(s.brace);
        let clip = simulate(s, args.replay.is_some())?;
        if let Some(path) = args.replay {
            let mut writer = BufWriter::new(File::create(path)?);
            serde_json::to_writer(&mut writer, &clip)?;
            writer.flush()?;
        }
        println!("{}", serde_json::to_string(&clip.outcome)?);
        return Ok(());
    }
    let preset = Cross::preset(&args.preset)?;
    let mut cross = Cross {
        jump_ms: args.jump_ms.unwrap_or(preset.jump_ms),
        lift: args.lift.unwrap_or(preset.lift),
        spin: args.spin.unwrap_or(preset.spin),
        speed: args.speed.unwrap_or(preset.speed),
        angle: args.angle.unwrap_or(preset.angle),
        backspin: args.backspin.unwrap_or(preset.backspin),
        jump_speed: args.jump_speed.unwrap_or(preset.jump_speed),
        run: args.run.unwrap_or(preset.run),
        offset: args.offset.unwrap_or(preset.offset),
        power: args.power.unwrap_or(preset.power),
        yaw: args.yaw.unwrap_or(preset.yaw),
        press: args.press.unwrap_or(preset.press),
        right: args.right,
        no_header: args.no_header,
        duel: None,
    };
    if let Some(name) = args.duel {
        let mut duel = football_core::duel::Duel::new(&name, cross)?;
        let [a, d] = &mut duel.players;
        let p = args.players;
        a.mass = p.attacker_mass.unwrap_or(a.mass);
        a.height = p.attacker_height.unwrap_or(a.height);
        a.brace = p.attacker_brace.unwrap_or(a.brace);
        d.mass = p.defender_mass.unwrap_or(d.mass);
        d.height = p.defender_height.unwrap_or(d.height);
        d.brace = p.defender_brace.unwrap_or(d.brace);
        d.jump_ms = p.defender_jump_ms.unwrap_or(preset.jump_ms);
        d.jump_speed = p.defender_jump_speed.unwrap_or(d.jump_speed);
        d.run = p.defender_run.unwrap_or(d.run);
        d.power = p.defender_power.unwrap_or(d.power);
        cross.duel = Some(duel);
    }
    let outcome = if let Some(path) = args.replay {
        let data = replay(cross)?;
        let mut writer = BufWriter::new(File::create(path)?);
        serde_json::to_writer(&mut writer, &data)?;
        writer.flush()?;
        data.outcome
    } else {
        evaluate(cross)?
    };
    println!("{}", serde_json::to_string(&outcome)?);
    Ok(())
}
