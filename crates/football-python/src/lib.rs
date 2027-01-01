type Trial = (Option<u32>, Option<u32>, f32);
use football_core::ground::play::game::defence::Wall;
use football_core::ground::play::game::delivery::receiver::{CHAIN, Finish};
use football_core::ground::play::game::delivery::winger::{OUTCOMES, Serve};
use football_core::{Cross, evaluate};
use pyo3::{exceptions::PyValueError, prelude::*};

/// Evaluate a batch of (jump_ms, lift_m_s, spin_rad_s) actions on the CPU.
/// Return (header_tick, goal_tick, closest_center_distance_m) for each trial.
#[pyfunction]
fn crosses(py: Python<'_>, actions: Vec<(u32, f32, f32)>) -> PyResult<Vec<Trial>> {
    py.detach(move || {
        actions
            .into_iter()
            .map(|(jump_ms, lift, spin)| {
                let result = evaluate(Cross {
                    jump_ms,
                    lift,
                    spin,
                    ..Cross::default()
                })
                .map_err(PyValueError::new_err)?;
                Ok((result.header_tick, result.goal_tick, result.closest_m))
            })
            .collect()
    })
}

fn jump_ms(v: f32) -> PyResult<u32> {
    if (0.0..=1500.).contains(&v) && v.fract() == 0. {
        Ok(v as u32)
    } else {
        Err(PyValueError::new_err(
            "expected an integer jump time in 0..1500",
        ))
    }
}

fn apply<'a>(c: &mut Cross, values: impl Iterator<Item = (&'a str, f32)>) -> PyResult<()> {
    for (name, v) in values {
        match name {
            "jump_ms" => c.jump_ms = jump_ms(v)?,
            "lift" => c.lift = v,
            "speed" => c.speed = v,
            "angle" => c.angle = v,
            "spin" => c.spin = v,
            "backspin" => c.backspin = v,
            "jump_speed" => c.jump_speed = v,
            "run" => c.run = v,
            "offset" => c.offset = v,
            "power" => c.power = v,
            "yaw" => c.yaw = v,
            "press" => c.press = v,
            _ => return Err(PyValueError::new_err(format!("unknown action: {name}"))),
        }
    }

    Ok(())
}

type DuelResult = (Option<&'static str>, Trial, [f32; 2], [f32; 2], u32, u32);

/// First header, trial, jump heights, balance at takeoff, contact and airborne-contact ticks.
#[pyfunction]
#[pyo3(signature=(actions, *, scene="shield", preset="standard", right=false))]
fn duels(
    py: Python<'_>,
    actions: Vec<std::collections::HashMap<String, f32>>,
    scene: &str,
    preset: &str,
    right: bool,
) -> PyResult<Vec<DuelResult>> {
    use football_core::duel::{Duel, Role};
    let base = Cross::preset(preset).map_err(PyValueError::new_err)?;
    py.detach(move || {
        actions
            .into_iter()
            .map(|values| {
                let mut cross = Cross { right, ..base };
                let mut body = Vec::new();
                apply(
                    &mut cross,
                    values.iter().filter_map(|(k, v)| {
                        let entry = (k.as_str(), *v);
                        if k.starts_with("defender_") || k.starts_with("attacker_") {
                            body.push(entry);
                            None
                        } else {
                            Some(entry)
                        }
                    }),
                )?;
                let mut duel = Duel::new(scene, cross).map_err(PyValueError::new_err)?;
                let [a, d] = &mut duel.players;
                d.jump_ms = base.jump_ms;
                for (k, v) in body {
                    match k {
                        "attacker_mass" => a.mass = v,
                        "defender_mass" => d.mass = v,
                        "attacker_brace" => a.brace = v,
                        "defender_brace" => d.brace = v,
                        "attacker_height" => a.height = v,
                        "defender_height" => d.height = v,
                        "defender_jump_ms" => d.jump_ms = jump_ms(v)?,
                        "defender_jump_speed" => d.jump_speed = v,
                        "defender_power" => d.power = v,
                        "defender_run" => d.run = v,
                        _ => {
                            return Err(PyValueError::new_err(format!("unknown duel action: {k}")));
                        }
                    }
                }
                cross.duel = Some(duel);
                let r = evaluate(cross).map_err(PyValueError::new_err)?;
                let stats = r.duel.expect("duel requested");
                let first = stats.first_header.map(|who| match who {
                    Role::Attacker => "attacker",
                    Role::Defender => "defender",
                });
                Ok((
                    first,
                    (r.header_tick, r.goal_tick, r.closest_m),
                    stats.jumps.map(|j| j.peak_m),
                    stats.jumps.map(|j| j.takeoff_balance),
                    stats.contact_ticks,
                    stats.aerial_ticks,
                ))
            })
            .collect()
    })
}

type DrillResult = (Trial, Option<[f32; 3]>, Option<[f32; 3]>);

/// Each action is a dict of numeric overrides. Return the basic result,
/// outgoing header velocity and first bounce position (None if absent).
#[pyfunction]
#[pyo3(signature=(actions, *, preset="standard", right=false, no_header=false))]
fn drills(
    py: Python<'_>,
    actions: Vec<std::collections::HashMap<String, f32>>,
    preset: &str,
    right: bool,
    no_header: bool,
) -> PyResult<Vec<DrillResult>> {
    let base = Cross::preset(preset).map_err(PyValueError::new_err)?;
    py.detach(move || {
        actions
            .into_iter()
            .map(|values| {
                let mut c = Cross {
                    right,
                    no_header,
                    ..base
                };
                apply(&mut c, values.iter().map(|(k, v)| (k.as_str(), *v)))?;
                let r = evaluate(c).map_err(PyValueError::new_err)?;
                Ok((
                    (r.header_tick, r.goal_tick, r.closest_m),
                    r.impact.map(|i| i.outgoing),
                    r.first_bounce.map(|b| b.position),
                ))
            })
            .collect()
    })
}

type GroundResult = (usize, f32, f32, f32, u32, bool);

/// Batch of (pace, turn_deg, receive_speed, cushion, brace) actions.
/// Returns touch count, peak lead, final gap and speed, pressure ticks and defender contact.
#[pyfunction]
#[pyo3(signature=(drill,actions,*,right=false))]
fn ground(
    py: Python<'_>,
    drill: &str,
    actions: Vec<(f32, f32, f32, f32, f32)>,
    right: bool,
) -> PyResult<Vec<GroundResult>> {
    use football_core::ground::{Drill, Settings, simulate};
    let drill = Drill::parse(drill).map_err(PyValueError::new_err)?;
    py.detach(move || {
        actions
            .into_iter()
            .map(|(pace, turn_deg, receive_speed, cushion, brace)| {
                let s = Settings {
                    drill,
                    right,
                    pace,
                    turn_deg,
                    receive_speed,
                    cushion,
                    brace,
                };
                let r = simulate(s, false).map_err(PyValueError::new_err)?.outcome;
                Ok((
                    r.touches.len(),
                    r.max_lead,
                    r.end_distance,
                    r.end_speed,
                    r.pressure_ticks,
                    r.defender_touch,
                ))
            })
            .collect()
    })
}

type PassResult = (
    Option<[f32; 3]>,
    Option<[f32; 3]>,
    f32,
    Option<(f32, [f32; 3])>,
    Option<[f32; 3]>,
);

/// Per trial: outgoing velocity, launch spin, peak, gate (time, position), first bounce.
#[pyfunction]
#[pyo3(signature=(preset,actions,*,right=false))]
fn passes(
    py: Python<'_>,
    preset: &str,
    actions: Vec<std::collections::HashMap<String, f32>>,
    right: bool,
) -> PyResult<Vec<PassResult>> {
    use football_core::ground::pass::{Kick, simulate};
    let base = Kick::preset(preset).map_err(PyValueError::new_err)?;
    py.detach(move || {
        actions
            .into_iter()
            .map(|values| {
                let mut k = Kick { right, ..base };
                if values.contains_key("cushion") && !values.contains_key("receive_speed") {
                    return Err(PyValueError::new_err("pass cushion requires receive_speed"));
                }
                for (key, v) in values {
                    match key.as_str() {
                        "swing" => k.swing = v,
                        "height" => k.height = v,
                        "plant" => k.plant = v,
                        "brush" => k.brush = v,
                        "aim_deg" => k.aim_deg = v,
                        "distance" => k.distance = v,
                        "receive_speed" => k.receive_speed = Some(v),
                        "cushion" => k.cushion = v,
                        _ => {
                            return Err(PyValueError::new_err(format!(
                                "unknown pass option {key}"
                            )));
                        }
                    }
                }
                let r = simulate(k, false).map_err(PyValueError::new_err)?.outcome;
                Ok((
                    r.touches.first().map(|t| t.outgoing),
                    r.launch_spin,
                    r.peak_m,
                    r.arrival.map(|a| (a.time_s, a.position)),
                    r.first_bounce.map(|b| b.position),
                ))
            })
            .collect()
    })
}

type ShotResult = (
    Option<u32>,
    Option<u32>,
    Option<u32>,
    Option<[f32; 3]>,
    Option<[f32; 3]>,
    Option<[f32; 3]>,
    u32,
);

/// Strike, goal and woodwork ticks, outgoing velocity, spin, line crossing and pressure ticks.
#[pyfunction]
#[pyo3(signature=(preset,actions,*,right=false))]
fn shots(
    py: Python<'_>,
    preset: &str,
    actions: Vec<std::collections::HashMap<String, f32>>,
    right: bool,
) -> PyResult<Vec<ShotResult>> {
    use football_core::ground::shot::{Shot, simulate};
    let base = Shot::preset(preset).map_err(PyValueError::new_err)?;
    py.detach(move || {
        actions
            .into_iter()
            .map(|values| {
                let mut k = Shot { right, ..base };
                for (key, v) in values {
                    match key.as_str() {
                        "swing" => k.swing = v,
                        "height" => k.height = v,
                        "plant" => k.plant = v,
                        "brush" => k.brush = v,
                        "aim_deg" => k.aim_deg = v,
                        "distance" => k.distance = v,
                        "timing_ms" => k.timing_ms = v,
                        "balance" => k.balance = v,
                        "pressure" => k.pressure = v,
                        _ => {
                            return Err(PyValueError::new_err(format!(
                                "unknown shot option {key}"
                            )));
                        }
                    }
                }
                let r = simulate(k, false).map_err(PyValueError::new_err)?.outcome;
                let outgoing = r
                    .touches
                    .iter()
                    .find(|t| t.player == 0 && t.foot == usize::from(!right))
                    .map(|t| t.outgoing);
                Ok((
                    r.strike_tick,
                    r.goal_tick,
                    r.frame_tick,
                    outgoing,
                    r.launch_spin,
                    r.arrival.map(|a| a.position),
                    r.pressure_ticks,
                ))
            })
            .collect()
    })
}

type PlayResult = (
    Option<u32>,
    bool,
    Option<&'static str>,
    Option<u32>,
    Option<u32>,
    Vec<(u32, &'static str, &'static str, [f32; 3])>,
);

/// Full continuous drill with no replay allocations. Each event is
/// (tick, role, action, outgoing velocity), in physical contact order.
#[pyfunction]
#[pyo3(signature=(scene,actions,*,right=false))]
fn plays(
    py: Python<'_>,
    scene: &str,
    actions: Vec<std::collections::HashMap<String, f32>>,
    right: bool,
) -> PyResult<Vec<PlayResult>> {
    map_plays(py, scene, actions, right, |r| {
        Ok((
            r.goal_tick,
            r.held,
            r.second_ball,
            r.fall_tick,
            r.recovery_tick,
            r.events
                .into_iter()
                .map(|e| (e.tick, e.role, e.action, e.outgoing))
                .collect(),
        ))
    })
}

type TeamResult = (
    Option<u32>,
    Option<&'static str>,
    Option<&'static str>,
    Option<u32>,
    u32,
    Vec<(u32, &'static str, &'static str)>,
);
/// Goal, second touch, second control, counter exit, reversals, control history.
#[pyfunction]
#[pyo3(signature=(scene,actions,*,right=false))]
fn teams(
    py: Python<'_>,
    scene: &str,
    actions: Vec<std::collections::HashMap<String, f32>>,
    right: bool,
) -> PyResult<Vec<TeamResult>> {
    if !football_core::ground::play::Config::preset(scene)
        .map_err(PyValueError::new_err)?
        .team()
    {
        return Err(PyValueError::new_err(
            "expected box, break, recycle or wide",
        ));
    }
    map_plays(py, scene, actions, right, |r| {
        let stats = r.teams.expect("team scene");
        Ok((
            r.goal_tick,
            r.second_ball,
            stats.second_control,
            stats.exit_tick,
            stats.reversals,
            stats
                .controls
                .into_iter()
                .map(|c| (c.tick, c.side, c.role))
                .collect(),
        ))
    })
}

fn map_plays<T: Send>(
    py: Python<'_>,
    scene: &str,
    actions: Vec<std::collections::HashMap<String, f32>>,
    right: bool,
    project: impl Fn(football_core::ground::play::Report) -> PyResult<T> + Send,
) -> PyResult<Vec<T>> {
    use football_core::ground::play::{Config, simulate};
    let base = Config::preset(scene).map_err(PyValueError::new_err)?;
    py.detach(move || {
        actions
            .into_iter()
            .map(|values| {
                let mut c = Config { right, ..base };
                for (key, v) in values {
                    match key.as_str() {
                        "timing_ms" => c.timing_ms = v,
                        "reaction_ms" => c.reaction_ms = v,
                        "grip" => c.grip = v,
                        "power" => c.power = v,
                        "offset" => c.offset = v,
                        _ => {
                            return Err(PyValueError::new_err(format!(
                                "unknown play option {key}"
                            )));
                        }
                    }
                }
                let r = simulate(c, false).map_err(PyValueError::new_err)?.outcome;
                project(r)
            })
            .collect()
    })
}

#[pymodule]
fn football_sim(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Pitches>()?;
    m.add_class::<Trials>()?;
    m.add_class::<LivePair>()?;
    m.add_class::<LiveCarrier>()?;
    m.add_function(wrap_pyfunction!(record, m)?)?;
    m.add_function(wrap_pyfunction!(header_branches, m)?)?;
    m.add_function(wrap_pyfunction!(penalties, m)?)?;
    m.add_function(wrap_pyfunction!(shootout, m)?)?;
    m.add("SIGNALS", env::SIGNALS.to_vec())?;
    m.add("LED", env::LED.to_vec())?;
    m.add("OUTCOMES", OUTCOMES.to_vec())?;
    m.add("CHAIN", CHAIN.to_vec())?;
    m.add("SHAPE", (env::TEAM, env::OBS, env::MASK, env::ACTION))?;
    m.add_function(wrap_pyfunction!(plays, m)?)?;
    m.add_function(wrap_pyfunction!(teams, m)?)?;
    m.add_function(wrap_pyfunction!(matches, m)?)?;
    m.add_function(wrap_pyfunction!(shots, m)?)?;
    m.add_function(wrap_pyfunction!(passes, m)?)?;
    m.add_function(wrap_pyfunction!(ground, m)?)?;
    m.add_function(wrap_pyfunction!(duels, m)?)?;
    m.add_function(wrap_pyfunction!(drills, m)?)?;
    m.add_function(wrap_pyfunction!(crosses, m)?)
}

type MatchTrial = (usize, String, String, u16, u16, bool);
type MatchSummary = (
    [u32; 2],
    [u32; 2],
    [u32; 2],
    [u32; 2],
    [u32; 2],
    u32,
    Vec<(u32, &'static str, usize)>,
);
/// Batch of (size, blue tactics, red tactics, blue shape, red shape, red kickoff).
/// `seeds` gives one kick-variation seed per trial; omitted or 0 is noise-free.
#[pyfunction]
#[pyo3(signature=(trials,*,seconds=60,seeds=None))]
fn matches(
    py: Python<'_>,
    trials: Vec<MatchTrial>,
    seconds: u32,
    seeds: Option<Vec<u32>>,
) -> PyResult<Vec<MatchSummary>> {
    let seeds = seeds.unwrap_or_else(|| vec![0; trials.len()]);
    if seeds.len() != trials.len() {
        return Err(PyValueError::new_err("seeds must match trials"));
    }
    use football_core::ground::play::game::{Options, Style, simulate};
    py.detach(move || {
        trials
            .into_iter()
            .zip(seeds)
            .map(|((size, b, r, bs, rs, red_starts), seed)| {
                let options = Options {
                    size,
                    seconds,
                    blue: Style::parse(&b).map_err(PyValueError::new_err)?,
                    red: Style::parse(&r).map_err(PyValueError::new_err)?,
                    shapes: [bs, rs],
                    red_starts,
                    seed,
                    ..Options::default()
                };
                let result = simulate(options, false)
                    .map_err(PyValueError::new_err)?
                    .outcome;
                Ok((
                    result.score,
                    result.possession,
                    result.passes,
                    result.completed,
                    result.shots,
                    result.turnovers,
                    result
                        .events
                        .into_iter()
                        .map(|e| (e.tick, e.kind, e.team))
                        .collect(),
                ))
            })
            .collect()
    })
}

use football_core::ground::play::game::{
    Act, Aim, Command, CrossStyle, Jump, Options, Power, Style, env,
};
use pyo3::types::PyBytes;

fn numbers(b: &[u8]) -> Vec<f32> {
    let (all, _) = b.as_chunks();
    all.iter().map(|x| f32::from_ne_bytes(*x)).collect()
}
fn floats<'py>(py: Python<'py>, v: &[f32]) -> Bound<'py, PyBytes> {
    let bytes: Vec<u8> = v.iter().flat_map(|x| x.to_ne_bytes()).collect();
    PyBytes::new(py, &bytes)
}
/// The winger and runner exactly as a live match uses them (A202).
#[pyclass]
struct LivePair(football_core::ground::play::game::delivery::policy::Pair);
#[pymethods]
impl LivePair {
    #[new]
    fn new(raw: &[u8]) -> PyResult<Self> {
        football_core::ground::play::game::delivery::policy::Pair::read(raw)
            .map(Self)
            .map_err(PyValueError::new_err)
    }
    /// For every observation the value of each choice, the choice taken (-1
    /// for the usual play) and the seconds needed.
    fn choose<'py>(
        &self,
        py: Python<'py>,
        kind: &str,
        obs: &[u8],
    ) -> PyResult<(Bound<'py, PyBytes>, Vec<i32>, Vec<f64>)> {
        let numbers: Vec<f32> = obs
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_ne_bytes(*b))
            .collect();
        let broken = |_| PyValueError::new_err("broken view or forecast");
        let (mut values, mut taken, mut time) = (vec![], vec![], vec![]);
        for row in numbers.chunks(env::OBS) {
            let start = std::time::Instant::now();
            let k = match kind {
                "serve" => self
                    .0
                    .serve(row)
                    .map_err(broken)?
                    .map_or(-1, |x| x.0 as i32),
                "finish" => self.0.finish(row).map_err(broken)?.0 as i32,
                _ => return Err(PyValueError::new_err("expected serve or finish")),
            };
            time.push(start.elapsed().as_secs_f64());
            taken.push(k);
            values.extend(
                if kind == "serve" {
                    self.0.serve_values(row)
                } else {
                    self.0.finish_values(row)
                }
                .map_err(broken)?,
            );
        }
        Ok((floats(py, &values), taken, time))
    }
}
/// The carrier exactly as a live match uses it (A205).
#[pyclass]
struct LiveCarrier(std::sync::Arc<football_core::ground::play::game::delivery::carrier::Carrier>);
#[pymethods]
impl LiveCarrier {
    #[new]
    fn new(raw: &[u8]) -> PyResult<Self> {
        football_core::ground::play::game::delivery::carrier::Carrier::read(raw)
            .map(|c| Self(std::sync::Arc::new(c)))
            .map_err(PyValueError::new_err)
    }
    /// For one view and plan the value of each choice, and the choice taken.
    fn choose(&self, obs: Vec<f32>, idea: Vec<f32>) -> PyResult<(Vec<f32>, usize)> {
        let broken = |_| PyValueError::new_err("broken view or forecast");
        let values = self.0.values(&obs, &idea).map_err(broken)?;
        Ok((values, self.0.choose(&obs, &idea).map_err(broken)?))
    }
}
/// Several matches side by side. Blue always takes orders, red does when
/// `both` is set and otherwise plays by the built-in tactics. A finished
/// match restarts with the next seed.
#[pyclass]
struct Pitches {
    envs: Vec<env::Env>,
    options: Vec<Options>,
    starts: Vec<env::Start>,
    sides: usize,
    assist: bool,
    aim: bool,
    threads: usize,
}
struct Row<'a> {
    env: &'a mut env::Env,
    start: env::Start,
    assist: bool,
    width: usize,
    options: &'a mut Options,
    actions: &'a [f32],
    obs: &'a mut [f32],
    mask: &'a mut [f32],
    expert: &'a mut [f32],
    signals: &'a mut [f32],
    done: &'a mut f32,
    score: &'a mut [f32],
}
type ServeRow = (f32, usize, usize, f32);
fn service((delay, flight, area, pace): ServeRow) -> PyResult<Serve> {
    Serve::new(delay, flight, area, pace).ok_or_else(|| PyValueError::new_err("invalid service"))
}
fn wall(k: usize) -> PyResult<Wall> {
    Wall::new(k).ok_or_else(|| PyValueError::new_err("invalid way to set up"))
}
fn ending((when, goal): (usize, usize)) -> PyResult<Finish> {
    Finish::new(when, goal).ok_or_else(|| PyValueError::new_err("invalid finish"))
}
/// `f(0..n)` in order, worked out by several threads.
fn spread<T: Send>(threads: usize, n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut out = Vec::new();
        loop {
            let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if k >= n {
                return out;
            }
            out.push((k, f(k)));
        }
    };
    let mut found = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().expect("a copy failed"))
            .collect::<Vec<_>>()
    });
    found.sort_unstable_by_key(|x| x.0);
    found.into_iter().map(|x| x.1).collect()
}
/// Orders with a header target carry (on, x, y) after the usual fields.
fn order_width(aim: bool) -> usize {
    env::ACTION + if aim { 3 } else { 0 }
}
fn command(a: &[f32]) -> Option<Command> {
    // A negative act leaves the player to the built-in tactics.
    (a[3] >= 0.).then(|| Command {
        across: a[0],
        ahead: a[1],
        sprint: a[2] > 0.5,
        act: Act::ALL[(a[3] as usize).min(Act::ALL.len() - 1)],
        mate: (a[4].max(0.) as usize).min(env::TEAM - 1),
        jump: Jump::ALL[(a[5].max(0.) as usize).min(Jump::ALL.len() - 1)],
        power: Power::ALL[(a[6].max(0.) as usize).min(Power::ALL.len() - 1)],
        aim: a
            .get(7..10)
            .filter(|t| t[0] > 0.5)
            .and_then(|t| Aim::new(t[1], t[2])),
    })
}
#[pymethods]
impl Pitches {
    #[new]
    #[pyo3(signature=(count,*,seconds,start,blue,red,both=false,seed=1,stride=1,threads=1,decide=false,active_body=false,full_physics=false,realistic_physics=false,calibrated=false,contact_physics=false,match_tuning=false,realism_pass=false,composure=false,aerial_ai=0,square_up=false,assist=false,aim=false,cross_style=None,each=vec![],rivals=vec![]))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        count: usize,
        seconds: u32,
        start: &str,
        blue: &str,
        red: &str,
        both: bool,
        seed: u32,
        stride: u32,
        threads: usize,
        decide: bool,
        active_body: bool,
        full_physics: bool,
        realistic_physics: bool,
        calibrated: bool,
        contact_physics: bool,
        match_tuning: bool,
        realism_pass: bool,
        composure: bool,
        aerial_ai: u16,
        square_up: bool,
        assist: bool,
        aim: bool,
        cross_style: Option<&str>,
        each: Vec<u16>,
        rivals: Vec<u16>,
    ) -> PyResult<Self> {
        if [&each, &rivals]
            .iter()
            .any(|x| !x.is_empty() && x.len() != count)
        {
            return Err(PyValueError::new_err("one setting per match"));
        }
        if count == 0 || threads == 0 || stride == 0 {
            return Err(PyValueError::new_err(
                "count, stride and threads must be positive",
            ));
        }
        let kinds = start
            .split(',')
            .map(|x| env::Start::parse(x).map_err(PyValueError::new_err))
            .collect::<PyResult<Vec<_>>>()?;
        // Changes slower than the styles, so that every pairing occurs.
        let starts: Vec<_> = (0..count).map(|i| kinds[i / 4 % kinds.len()]).collect();
        let base = Options {
            active_body,
            full_physics,
            realistic_physics,
            calibrated,
            contact_physics,
            match_tuning,
            realism_pass,
            composure,
            aerial_ai,
            square_up,
            cross_style: cross_style
                .map(CrossStyle::parse)
                .transpose()
                .map_err(PyValueError::new_err)?,
            size: env::TEAM,
            seconds,
            decide,
            ..Options::default()
        };
        // One style, or several with commas between, dealt out in turn.
        let styles = |s: &str| {
            s.split(',')
                .map(|x| Style::parse(x).map_err(PyValueError::new_err))
                .collect::<PyResult<Vec<_>>>()
        };
        let (blue, red) = (styles(blue)?, styles(red)?);
        // Every match walks through seeds of its own.
        let options: Vec<_> = (0..count as u32)
            .map(|i| Options {
                seed: seed.wrapping_add(i * stride),
                blue: blue[i as usize % blue.len()],
                red: red[i as usize % red.len()],
                aerial_ai: each.get(i as usize).copied().unwrap_or(aerial_ai),
                aerial_ai_red: rivals.get(i as usize).copied(),
                ..base
            })
            .collect();
        let envs = options
            .iter()
            .zip(&starts)
            .map(|(&c, &start)| env::Env::new(c, start, false).map_err(PyValueError::new_err))
            .collect::<PyResult<_>>()?;
        Ok(Self {
            envs,
            options,
            starts,
            sides: 1 + usize::from(both),
            assist,
            aim,
            threads,
        })
    }
    /// Orders as float32 [match, side, player, (across, ahead, sprint, act,
    /// mate)]; None only looks. Returns observations, masks, the built-in
    /// tactics' own orders, signals, done flags and scores as float32 bytes.
    #[pyo3(signature=(actions=None))]
    #[allow(clippy::type_complexity)]
    fn step<'py>(
        &mut self,
        py: Python<'py>,
        actions: Option<&[u8]>,
    ) -> PyResult<[Bound<'py, PyBytes>; 6]> {
        use env::{ACTION, MASK, OBS, SIGNALS, TEAM};
        let (n, sides) = (self.envs.len(), self.sides);
        let wide = sides * TEAM;
        let width = order_width(self.aim);
        let orders: Option<Vec<f32>> = actions.map(numbers);
        if let Some(a) = &orders {
            if a.len() != n * wide * width {
                return Err(PyValueError::new_err("wrong number of orders"));
            }
            if a.iter().any(|x| !x.is_finite()) {
                return Err(PyValueError::new_err("orders must be finite"));
            }
        }
        let looking = orders.is_none();
        let orders = orders.unwrap_or_else(|| vec![0.; n * wide * width]);
        let mut obs = vec![0.; n * wide * OBS];
        let mut mask = vec![0.; n * wide * MASK];
        let mut expert = vec![0.; n * wide * ACTION];
        let mut signals = vec![0.; n * sides * SIGNALS.len()];
        let mut done = vec![0.; n];
        let mut score = vec![0.; n * 2];
        let threads = self.threads.min(n);
        let mut rows: Vec<Row> = Vec::with_capacity(n);
        let mut o = obs.chunks_mut(wide * OBS);
        let mut m = mask.chunks_mut(wide * MASK);
        let mut e = expert.chunks_mut(wide * ACTION);
        let mut g = signals.chunks_mut(sides * SIGNALS.len());
        let mut d = done.iter_mut();
        let mut s = score.chunks_mut(2);
        let actions = orders.chunks(wide * width);
        let envs = self.envs.iter_mut().zip(&self.starts);
        for (((env, &start), options), actions) in envs.zip(&mut self.options).zip(actions) {
            rows.push(Row {
                env,
                start,
                assist: self.assist,
                width,
                options,
                actions,
                obs: o.next().unwrap(),
                mask: m.next().unwrap(),
                expert: e.next().unwrap(),
                signals: g.next().unwrap(),
                done: d.next().unwrap(),
                score: s.next().unwrap(),
            });
        }
        py.detach(|| {
            let size = n.div_ceil(threads);
            std::thread::scope(|scope| {
                for part in rows.chunks_mut(size) {
                    scope.spawn(move || {
                        for row in part {
                            row.run(sides, n as u32, looking);
                        }
                    });
                }
            });
        });
        Ok([
            floats(py, &obs),
            floats(py, &mask),
            floats(py, &expert),
            floats(py, &signals),
            floats(py, &done),
            floats(py, &score),
        ])
    }
    /// Who may be given a service now, as [match, blue and red] with -1 for
    /// nobody, and the number of practised tries begun, as [match].
    fn servers(&self) -> (Vec<[i32; 2]>, Vec<u32>) {
        let who = |e: &env::Env| [0, 1].map(|t| e.server(t).map_or(-1, |k| k as i32));
        (
            self.envs.iter().map(who).collect(),
            self.envs.iter().map(env::Env::tries).collect(),
        )
    }
    /// Who has the ball at the feet and may lead it, as [match, side] with -1 for nobody.
    fn carriers(&self) -> Vec<[i32; 2]> {
        let who = |e: &env::Env| [0, 1].map(|t| e.carrier(t).map_or(-1, |k| k as i32));
        self.envs.iter().map(who).collect()
    }
    /// From now on this model leads the ball for a team, as (match, side).
    /// It ends with the match.
    fn lead_by(&mut self, model: &LiveCarrier, teams: Vec<(usize, usize)>) -> PyResult<()> {
        for (lane, side) in teams {
            let env = self.envs.get_mut(lane).filter(|_| side < 2);
            let env = env.ok_or_else(|| PyValueError::new_err("no such match or side"))?;
            env.lead_by(side, model.0.clone());
        }
        Ok(())
    }
    /// The built-in plan of the carrier, float32 [match, side, IDEA]; zeros for nobody.
    fn ideas<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        let of = |e: &env::Env| [0, 1].map(|t| e.carrier_idea(t).unwrap_or([0.; env::IDEA]));
        let all: Vec<_> = self.envs.iter().flat_map(of).collect();
        floats(py, &all.concat())
    }
    /// Lead the ball another way in copies of the match, as (match, None or
    /// (across, ahead, sprint, steps), shake). Returns float32 [try, len(LED)].
    fn try_leads<'py>(
        &self,
        py: Python<'py>,
        tries: Vec<(usize, Option<(f32, f32, bool, u32)>, u32)>,
        seconds: f32,
    ) -> PyResult<Bound<'py, PyBytes>> {
        if !(1.2..=30.).contains(&seconds) {
            return Err(PyValueError::new_err("1.2 to 30 seconds"));
        }
        let valid = |t: &(usize, Option<(f32, f32, bool, u32)>, u32)| {
            t.0 < self.envs.len() && t.1.is_none_or(|l| l.0.is_finite() && l.1.is_finite())
        };
        if !tries.iter().all(valid) {
            return Err(PyValueError::new_err("no such match or direction"));
        }
        let envs = &self.envs;
        let found = py.detach(|| {
            spread(self.threads, tries.len(), |k| {
                let (lane, lead, shake) = tries[k];
                let lead = lead.map(|(across, ahead, sprint, steps)| env::Lead {
                    across,
                    ahead,
                    sprint,
                    steps,
                });
                envs[lane].try_lead(lead, shake, seconds)
            })
        });
        let found: Option<Vec<_>> = found.into_iter().collect();
        let found = found.ok_or_else(|| PyValueError::new_err("nobody has the ball"))?;
        Ok(floats(py, &found.concat()))
    }
    /// Goals from crosses that no teammate touched, as [match, blue and red].
    fn direct_goals(&self) -> Vec<[usize; 2]> {
        let count = |e: &env::Env| [0, 1].map(|t| e.direct_goals(t));
        self.envs.iter().map(count).collect()
    }
    /// Order services as (match, side, (delay, flight, area, pace)). Returns
    /// whether each was accepted.
    fn serve(&mut self, orders: Vec<(usize, usize, ServeRow)>) -> PyResult<Vec<bool>> {
        orders
            .into_iter()
            .map(|(lane, side, row)| {
                let serve = service(row)?;
                let env = self.envs.get_mut(lane).filter(|_| side < 2);
                let env = env.ok_or_else(|| PyValueError::new_err("no such match or side"))?;
                Ok(env.serve(side, serve))
            })
            .collect()
    }
    /// Play every choice on from this very moment in copies of the match, for
    /// whoever has the ball. None is the built-in play. Returns float32
    /// [try, len(OUTCOMES)] in the given order. The matches do not move.
    fn try_serves<'py>(
        &self,
        py: Python<'py>,
        tries: Vec<(usize, Option<ServeRow>)>,
        seconds: f32,
    ) -> PyResult<Bound<'py, PyBytes>> {
        if !(0.1..=30.).contains(&seconds) {
            return Err(PyValueError::new_err("0.1 to 30 seconds"));
        }
        let jobs = tries
            .into_iter()
            .map(|(lane, row)| {
                if lane >= self.envs.len() {
                    return Err(PyValueError::new_err("no such match"));
                }
                Ok((lane, row.map(service).transpose()?))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let envs = &self.envs;
        let found = py.detach(|| {
            spread(self.threads, jobs.len(), |k| {
                let (lane, serve) = jobs[k];
                envs[lane].try_serves(&[serve], seconds)[0]
            })
        });
        let flat: Vec<f32> = found.into_iter().flatten().collect();
        Ok(floats(py, &flat))
    }
    /// Play a service on in copies, each up to the moment its runner has to
    /// decide what to do with the cross.
    fn begin(
        &self,
        py: Python<'_>,
        tries: Vec<(usize, Option<ServeRow>)>,
        seconds: f32,
    ) -> PyResult<Trials> {
        if !(0.1..=30.).contains(&seconds) {
            return Err(PyValueError::new_err("0.1 to 30 seconds"));
        }
        let jobs = tries
            .into_iter()
            .map(|(lane, row)| {
                if lane >= self.envs.len() {
                    return Err(PyValueError::new_err("no such match"));
                }
                Ok((lane, row.map(service).transpose()?))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let envs = &self.envs;
        let trials = py.detach(|| {
            spread(self.threads, jobs.len(), |k| {
                let (lane, serve) = jobs[k];
                envs[lane].begin(serve, seconds)
            })
        });
        let trials: Option<Vec<_>> = trials.into_iter().collect();
        Ok(Trials {
            trials: trials.ok_or_else(|| PyValueError::new_err("nobody has the ball"))?,
            threads: self.threads,
        })
    }
    /// As `begin` with (match, service, way to set up in the box), the last
    /// from 0 (usual) to 11.
    fn begin_against(
        &self,
        py: Python<'_>,
        tries: Vec<(usize, Option<ServeRow>, usize)>,
        seconds: f32,
    ) -> PyResult<Trials> {
        if !(0.1..=30.).contains(&seconds) {
            return Err(PyValueError::new_err("0.1 to 30 seconds"));
        }
        let jobs = tries
            .into_iter()
            .map(|(lane, row, k)| {
                if lane >= self.envs.len() {
                    return Err(PyValueError::new_err("no such match"));
                }
                Ok((lane, row.map(service).transpose()?, wall(k)?))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let envs = &self.envs;
        let trials = py.detach(|| {
            spread(self.threads, jobs.len(), |k| {
                let (lane, serve, wall) = jobs[k];
                envs[lane].begin_against(serve, seconds, Some(wall))
            })
        });
        let trials: Option<Vec<_>> = trials.into_iter().collect();
        Ok(Trials {
            trials: trials.ok_or_else(|| PyValueError::new_err("nobody has the ball"))?,
            threads: self.threads,
        })
    }
    /// Choose how teams set up against crosses from now on, as (match, side, 0 to 11).
    fn set_walls(&mut self, orders: Vec<(usize, usize, usize)>) -> PyResult<()> {
        for (lane, side, k) in orders {
            let env = self.envs.get_mut(lane).filter(|_| side < 2);
            let env = env.ok_or_else(|| PyValueError::new_err("no such match or side"))?;
            env.set_wall(side, wall(k)?);
        }
        Ok(())
    }
    /// Who may be told now how to meet a cross, as [match, blue and red].
    fn receivers(&self) -> Vec<[i32; 2]> {
        let who = |e: &env::Env| [0, 1].map(|t| e.receiver(t).map_or(-1, |k| k as i32));
        self.envs.iter().map(who).collect()
    }
    /// Choose how teams defend from now on, as (match, side, parts of
    /// `aerial_ai`). Only the parts about defending a cross may be given.
    fn defend(&mut self, orders: Vec<(usize, usize, u16)>) -> PyResult<()> {
        for (lane, side, stance) in orders {
            let env = self.envs.get_mut(lane);
            if !env.is_some_and(|e| e.defend(side, stance)) {
                return Err(PyValueError::new_err("no such match, side or defence"));
            }
        }
        Ok(())
    }
    /// Tell runners as (match, side, (when, goal)). Returns whether each
    /// order was accepted.
    fn finish(&mut self, orders: Vec<(usize, usize, (usize, usize))>) -> PyResult<Vec<bool>> {
        orders
            .into_iter()
            .map(|(lane, side, row)| {
                let choice = ending(row)?;
                let env = self.envs.get_mut(lane).filter(|_| side < 2);
                let env = env.ok_or_else(|| PyValueError::new_err("no such match or side"))?;
                Ok(env.finish_cross(side, choice))
            })
            .collect()
    }
}
/// Crosses on their way in copies of matches.
#[pyclass]
struct Trials {
    trials: Vec<env::Trial>,
    threads: usize,
}
#[pymethods]
impl Trials {
    /// The runner of each cross, or -1 if it never got to one.
    fn runners(&self) -> Vec<i32> {
        let who = |t: &env::Trial| t.runner().map_or(-1, |k| k as i32);
        self.trials.iter().map(who).collect()
    }
    /// What the runners see, float32 [trial, OBS]. Zeros without a runner.
    fn observe<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        let mut out = vec![0.; self.trials.len() * env::OBS];
        for (t, row) in self.trials.iter().zip(out.chunks_mut(env::OBS)) {
            t.observe(row);
        }
        floats(py, &out)
    }
    /// What the defending keepers see. Zeros without a runner.
    fn observe_keepers<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        let mut out = vec![0.; self.trials.len() * env::OBS];
        for (t, row) in self.trials.iter().zip(out.chunks_mut(env::OBS)) {
            t.observe_keeper(row);
        }
        floats(py, &out)
    }
    /// As `finish` with (trial, (when, goal), way to defend).
    fn finish_against<'py>(
        &self,
        py: Python<'py>,
        tries: Vec<(usize, Option<(usize, usize)>, u16)>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let jobs = tries
            .into_iter()
            .map(|(k, row, stance)| {
                if k >= self.trials.len() || !env::stance(stance) {
                    return Err(PyValueError::new_err("no such trial or defence"));
                }
                Ok((k, row.map(ending).transpose()?, stance))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let found = py.detach(|| {
            spread(self.threads, jobs.len(), |k| {
                let (at, finish, stance) = jobs[k];
                self.trials[at].finish_against(finish, Some(stance))
            })
        });
        let flat: Vec<f32> = found.into_iter().flatten().collect();
        Ok(floats(py, &flat))
    }
    /// Play (trial, (when, goal)) on to the end. None is the built-in play.
    /// Returns float32 [try, len(CHAIN)].
    fn finish<'py>(
        &self,
        py: Python<'py>,
        tries: Vec<(usize, Option<(usize, usize)>)>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let jobs = tries
            .into_iter()
            .map(|(k, row)| {
                if k >= self.trials.len() {
                    return Err(PyValueError::new_err("no such trial"));
                }
                Ok((k, row.map(ending).transpose()?))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let found = py.detach(|| {
            spread(self.threads, jobs.len(), |k| {
                self.trials[jobs[k].0].finish(jobs[k].1)
            })
        });
        let flat: Vec<f32> = found.into_iter().flatten().collect();
        Ok(floats(py, &flat))
    }
}
impl Row<'_> {
    fn run(&mut self, sides: usize, count: u32, looking: bool) {
        use env::{ACTION, MASK, OBS, SIGNALS, TEAM};
        if !looking {
            let mut orders = [None; 2 * TEAM];
            for (o, a) in orders.iter_mut().zip(self.actions.chunks(self.width)) {
                *o = command(a);
            }
            let signals = if self.assist {
                self.env.assist(&orders)
            } else {
                self.env.step(&orders)
            };
            for (out, s) in self.signals.chunks_mut(SIGNALS.len()).zip(signals) {
                out.copy_from_slice(&s);
            }
        }
        let score = self.env.score();
        self.score.copy_from_slice(&score.map(|x| x as f32));
        if self.env.done() {
            *self.done = 1.;
            self.options.seed = self.options.seed.wrapping_add(count);
            *self.env =
                env::Env::new(*self.options, self.start, false).expect("options were valid");
        }
        for side in 0..sides {
            for (k, c) in self.env.expert(side).into_iter().enumerate() {
                let at = (side * TEAM + k) * ACTION;
                self.expert[at..at + ACTION].copy_from_slice(&[
                    c.across,
                    c.ahead,
                    f32::from(c.sprint),
                    c.act as usize as f32,
                    c.mate as f32,
                    c.jump as usize as f32,
                    c.power as usize as f32,
                ]);
            }
        }
        for side in 0..sides {
            for k in 0..TEAM {
                let at = side * TEAM + k;
                self.env
                    .observe(side, k, &mut self.obs[at * OBS..(at + 1) * OBS]);
                self.env
                    .mask(side, k, &mut self.mask[at * MASK..(at + 1) * MASK]);
            }
        }
    }
}
/// Play one episode with a recorded replay. `policy` gets the observation and
/// mask bytes and returns the orders, as in `Pitches.step`. `server` and
/// `runner` get the observation of blue's winger on the ball, or of the runner
/// a cross is meant for, and return a service, a finish or None.
#[pyfunction]
#[pyo3(signature=(policy,*,seconds,start,blue,red,both=false,seed=1,active_body=false,full_physics=false,realistic_physics=false,calibrated=false,contact_physics=false,match_tuning=false,realism_pass=false,composure=false,aerial_ai=0,assist=false,aim=false,cross_style=None,server=None,runner=None))]
#[allow(clippy::too_many_arguments)]
fn record(
    py: Python<'_>,
    policy: Bound<'_, PyAny>,
    seconds: u32,
    start: &str,
    blue: &str,
    red: &str,
    both: bool,
    seed: u32,
    active_body: bool,
    full_physics: bool,
    realistic_physics: bool,
    calibrated: bool,
    contact_physics: bool,
    match_tuning: bool,
    realism_pass: bool,
    composure: bool,
    aerial_ai: u16,
    assist: bool,
    aim: bool,
    cross_style: Option<&str>,
    server: Option<Bound<'_, PyAny>>,
    runner: Option<Bound<'_, PyAny>>,
) -> PyResult<String> {
    use env::{MASK, OBS, TEAM};
    let c = Options {
        active_body,
        full_physics,
        realistic_physics,
        calibrated,
        contact_physics,
        match_tuning,
        realism_pass,
        composure,
        aerial_ai,
        cross_style: cross_style
            .map(CrossStyle::parse)
            .transpose()
            .map_err(PyValueError::new_err)?,
        size: TEAM,
        seconds,
        blue: Style::parse(blue).map_err(PyValueError::new_err)?,
        red: Style::parse(red).map_err(PyValueError::new_err)?,
        seed,
        ..Options::default()
    };
    let start = env::Start::parse(start).map_err(PyValueError::new_err)?;
    let mut e = env::Env::new(c, start, true).map_err(PyValueError::new_err)?;
    let wide = TEAM * (1 + usize::from(both));
    let width = order_width(aim);
    while !e.done() {
        let seen = |k: usize| {
            let mut obs = vec![0.; OBS];
            e.observe(0, k, &mut obs);
            floats(py, &obs)
        };
        if let Some((k, f)) = e.server(0).zip(server.as_ref()) {
            let row: Option<ServeRow> = f.call1((seen(k),))?.extract()?;
            if let Some(row) = row {
                e.serve(0, service(row)?);
            }
        } else if let Some((k, f)) = e.receiver(0).zip(runner.as_ref()) {
            let row: Option<(usize, usize)> = f.call1((seen(k),))?.extract()?;
            if let Some(row) = row {
                e.finish_cross(0, ending(row)?);
            }
        }
        let mut obs = vec![0.; wide * OBS];
        let mut mask = vec![0.; wide * MASK];
        for i in 0..wide {
            e.observe(i / TEAM, i % TEAM, &mut obs[i * OBS..(i + 1) * OBS]);
            e.mask(i / TEAM, i % TEAM, &mut mask[i * MASK..(i + 1) * MASK]);
        }
        let bytes: Vec<u8> = policy
            .call1((floats(py, &obs), floats(py, &mask)))?
            .extract()?;
        let a = numbers(&bytes);
        if a.len() != wide * width || a.iter().any(|x| !x.is_finite()) {
            return Err(PyValueError::new_err("wrong or non-finite orders"));
        }
        let mut orders = [None; 2 * TEAM];
        for (o, a) in orders.iter_mut().zip(a.chunks(width)) {
            *o = command(a);
        }
        if assist {
            e.assist(&orders);
        } else {
            e.step(&orders);
        }
    }
    Ok(serde_json::to_string(&e.finish()).expect("plain data"))
}

/// Headers at goal of one match, or of practice with `start`, each played on
/// from the same moment for every target. A target is None for the usual
/// choice or (across, height at the line). `mates` tries every teammate
/// instead. Returns JSON.
#[pyfunction]
#[pyo3(signature=(targets,*,seconds,blue,red,seed,aerial_ai,start=None,follow=3.,flags=vec![],mates=false))]
#[allow(clippy::too_many_arguments)]
fn header_branches(
    py: Python<'_>,
    targets: Vec<Option<(f32, f32)>>,
    seconds: u32,
    blue: &str,
    red: &str,
    seed: u32,
    aerial_ai: u16,
    start: Option<&str>,
    follow: f32,
    flags: Vec<u16>,
    mates: bool,
) -> PyResult<String> {
    use football_core::ground::play::game::branch::{Target, headers};
    let c = Options {
        aerial_ai,
        composure: true,
        size: env::TEAM,
        seconds,
        blue: Style::parse(blue).map_err(PyValueError::new_err)?,
        red: Style::parse(red).map_err(PyValueError::new_err)?,
        seed,
        ..Options::default()
    };
    let start = start
        .map(env::Start::parse)
        .transpose()
        .map_err(PyValueError::new_err)?;
    let targets: Vec<_> = targets
        .into_iter()
        .map(|t| t.map_or(Target::Usual, |(x, y)| Target::Point(x, y)))
        .collect();
    // Whole behaviours are compared from the delivery instead.
    let targets = if mates {
        vec![Target::Service]
    } else if flags.is_empty() {
        targets
    } else {
        flags.into_iter().map(Target::Flags).collect()
    };
    let found = py
        .detach(|| headers(c, start, &targets, follow))
        .map_err(PyValueError::new_err)?;
    Ok(serde_json::to_string(&found).expect("plain data"))
}

type ShotRow = (f32, f32, f32, bool, i8);
type DiveRow = (f32, u32, bool);
/// Single penalties as (shot, dive, seed). A shot is (x, y, seconds, look, run), a
/// dive (x, ticks early, wait); None leaves that side to its habits. Returns
/// one byte each: 0 wide, 1 saved, 2 goal.
#[pyfunction]
#[pyo3(signature=(trials,*,threads=1))]
fn penalties<'py>(
    py: Python<'py>,
    trials: Vec<(Option<ShotRow>, Option<DiveRow>, u32)>,
    threads: usize,
) -> PyResult<Bound<'py, PyBytes>> {
    use football_core::ground::play::game::penalty::{Dive, Shot, duel};
    let trials = trials
        .into_iter()
        .map(|(shot, dive, seed)| {
            let shot = shot.map(|(x, y, time, look, run)| Shot {
                x,
                y,
                time,
                look,
                run,
            });
            let dive = dive.map(|(x, lead, wait)| Dive { x, lead, wait });
            if shot.is_some_and(|s| !s.valid()) || dive.is_some_and(|d| !d.valid()) {
                return Err(PyValueError::new_err("impossible shot or dive"));
            }
            Ok((shot, dive, seed))
        })
        .collect::<PyResult<Vec<_>>>()?;
    let mut out = vec![0; trials.len()];
    let size = trials.len().div_ceil(threads.max(1)).max(1);
    py.detach(|| {
        std::thread::scope(|scope| {
            for (out, trials) in out.chunks_mut(size).zip(trials.chunks(size)) {
                scope.spawn(move || {
                    for (out, &(shot, dive, seed)) in out.iter_mut().zip(trials) {
                        *out = duel(shot, dive, seed) as u8;
                    }
                });
            }
        });
    });
    Ok(PyBytes::new(py, &out))
}
/// Penalties in turn with a replay. A side without a book keeps its habits.
#[pyfunction]
#[pyo3(signature=(blue,red,*,rounds=5,seed=1))]
fn shootout(blue: Option<&str>, red: Option<&str>, rounds: u32, seed: u32) -> PyResult<String> {
    use football_core::ground::play::game::penalty::{self, Book};
    let read = |text: Option<&str>| {
        text.map(|t| {
            serde_json::from_str::<Book>(t)
                .map_err(|e| PyValueError::new_err(e.to_string()))?
                .checked()
                .map_err(PyValueError::new_err)
        })
        .transpose()
    };
    let game = penalty::shootout([read(blue)?, read(red)?], rounds, seed)
        .map_err(PyValueError::new_err)?;
    Ok(serde_json::to_string(&game).expect("plain data"))
}
